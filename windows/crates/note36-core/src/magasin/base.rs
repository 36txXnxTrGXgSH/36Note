//! Le magasin : verrou entre processus et transactions sur `36note.json` (FR-008).
//!
//! **Toute écriture des données passe par [`Magasin::modifier`]** (ou, pour les autres fichiers
//! du dossier, par une transaction prise sous [`Magasin::verrouiller`]). L'application (une ou
//! deux fenêtres), le connecteur IA et la synchronisation peuvent ainsi écrire en même temps sans
//! qu'une modification en efface une autre : chaque transaction prend le verrou, relit le
//! fichier s'il a changé, applique sa modification et écrit avant de relâcher le verrou.

use std::cell::RefCell;
use std::collections::HashMap;
use std::io;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, SystemTime};

use sha2::{Digest, Sha256};

use super::ErreurMagasin;
use super::donnees::{Chargement, Enveloppe, charger_brut, decoder, decoder_document, encoder};
use super::emplacement::Emplacement;
use super::fichiers::{
    Secours, date_fiable, ecrire_atomique, ecrire_atomique_avec_secours, lire_avec_reprises,
};
use super::surveillance::{Changement, EcrituresConnues};
use super::verrou::{Garde, Verrou};
use crate::modele::Item;

/// Attente maximale du verrou avant [`ErreurMagasin::Occupe`].
pub const ATTENTE_VERROU: Duration = Duration::from_secs(5);

/// Écriture à faire **dans la même transaction** que celle de `36note.json` (D-041 : la ligne
/// du journal de l'IA). Installée pour le fil courant par [`avec_suite`] ; [`Magasin::modifier`]
/// l'appelle sous le verrou, une fois la modification faite et encodée, **avant** d'écrire le
/// fichier des données : si elle échoue, rien n'est écrit. Une opération qui écrit d'autres
/// fichiers dans sa transaction (corbeille) l'appelle plus tôt par
/// [`Magasin::suite_en_avance`], avant eux.
pub(crate) trait SuiteTransaction {
    /// Sous le verrou, avant les écritures de la transaction (`avant` : état relu, `apres` :
    /// état qui va être écrit, `entree_corbeille` : l'entrée créée par une suppression). Une
    /// erreur abandonne la transaction. Peut être appelée deux fois pour une même transaction
    /// (en avance, puis par `modifier`) : la seconde ne fait rien.
    fn avant_ecriture(
        &mut self,
        magasin: &Magasin,
        avant: &[Item],
        apres: &[Item],
        entree_corbeille: Option<&str>,
    ) -> Result<(), ErreurMagasin>;

    /// Fin de la transaction, réussie ou non (toujours sous le verrou) : sur un échec, défaire
    /// ce qui peut l'être.
    fn terminer(&mut self, magasin: &Magasin, reussie: bool);

    /// Début d'une transaction, sous le verrou, avant toute écriture (FR-116) : oublier ce
    /// qu'une transaction précédente interrompue aurait laissé (sans rien défaire sur le disque :
    /// c'est le rôle de [`Self::terminer`]).
    fn debut(&mut self) {}
}

/// Garde de [`Magasin::modifier`] : si la transaction s'interrompt sans conclure — erreur, ou
/// panique même rattrapée plus haut par l'appelant (FR-116) —, la suite est terminée en échec
/// (sa ligne écrite en avance est retirée). Déclarée **après** la garde du verrou, elle est
/// lâchée avant lui : tout se passe encore sous le verrou.
struct FinSuite<'m> {
    magasin: &'m Magasin,
    conclue: bool,
}

impl FinSuite<'_> {
    fn conclure(mut self, reussie: bool) {
        self.conclue = true;
        self.magasin.terminer_suite(reussie);
    }
}

impl Drop for FinSuite<'_> {
    fn drop(&mut self) {
        if !self.conclue {
            self.magasin.terminer_suite(false);
        }
    }
}

thread_local! {
    /// Suites installées sur ce fil, par magasin (adresse).
    static SUITES: RefCell<Vec<(usize, Box<dyn SuiteTransaction>)>> = const { RefCell::new(Vec::new()) };
}

fn cle(magasin: &Magasin) -> usize {
    std::ptr::from_ref(magasin) as usize
}

/// Exécute `operation` avec `suite` installée pour les transactions de `magasin` faites par ce
/// fil (et par lui seul), puis la retire, même si `operation` panique. La suite garde son état
/// dans ce qu'elle partage avec l'appelant (`Rc`).
pub(crate) fn avec_suite<R>(
    magasin: &Magasin,
    suite: Box<dyn SuiteTransaction>,
    operation: impl FnOnce() -> R,
) -> R {
    struct Retrait(usize);
    impl Drop for Retrait {
        fn drop(&mut self) {
            let _ = SUITES.try_with(|suites| {
                if let Ok(mut suites) = suites.try_borrow_mut()
                    && let Some(rang) = suites.iter().rposition(|(c, _)| *c == self.0)
                {
                    suites.remove(rang);
                }
            });
        }
    }
    let cle = cle(magasin);
    SUITES.with(|suites| suites.borrow_mut().push((cle, suite)));
    let _retrait = Retrait(cle);
    operation()
}

/// Sort la suite de `magasin` (pour l'appeler sans tenir l'emprunt), à remettre par [`remettre`].
fn prendre_suite(magasin: &Magasin) -> Option<Box<dyn SuiteTransaction>> {
    let cle = cle(magasin);
    SUITES.with(|suites| {
        let mut suites = suites.borrow_mut();
        let rang = suites.iter().rposition(|(c, _)| *c == cle)?;
        Some(suites.remove(rang).1)
    })
}

fn remettre(magasin: &Magasin, suite: Option<Box<dyn SuiteTransaction>>) {
    if let Some(suite) = suite {
        SUITES.with(|suites| suites.borrow_mut().push((cle(magasin), suite)));
    }
}

/// Empreinte d'un fichier lu : s'il n'a pas changé, inutile de le décoder à nouveau.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Empreinte {
    taille: u64,
    /// `None` : inconnue, ou trop fraîche pour s'y fier ([`date_fiable`]).
    date: Option<SystemTime>,
    sha256: [u8; 32],
}

impl Empreinte {
    /// Taille et date du fichier identiques à celles de l'empreinte (date connue) : le contenu
    /// n'a pas à être relu. Toute écriture passe par un renommage, qui change la date.
    fn meme_apparence(&self, chemin: &Path) -> bool {
        self.date.is_some()
            && std::fs::metadata(chemin)
                .is_ok_and(|m| m.len() == self.taille && m.modified().ok() == self.date)
    }

    /// `date` : relevée **avant** la lecture ([`date_de`]). Prise après, ce pourrait être celle
    /// d'une écriture arrivée entre-temps, dont le contenu ne serait alors jamais lu.
    fn de(octets: &[u8], date: Option<SystemTime>) -> Self {
        Self {
            taille: octets.len() as u64,
            date,
            sha256: Sha256::digest(octets).into(),
        }
    }
}

/// Date du fichier, si elle est fiable.
fn date_de(chemin: &Path) -> Option<SystemTime> {
    std::fs::metadata(chemin).ok().and_then(|m| date_fiable(&m))
}

/// Dernier état connu du fichier de données.
#[derive(Debug, Clone)]
struct Instantane {
    /// Racine du fichier lu, hors notes : réécrite telle quelle.
    enveloppe: Enveloppe,
    /// `None` : fichier absent.
    empreinte: Option<Empreinte>,
    items: Arc<Vec<Item>>,
    /// Le fichier principal s'est décodé (faux s'il a fallu passer par la copie de secours) :
    /// lui seul peut devenir la nouvelle copie de secours.
    principal_sain: bool,
}

/// Point d'accès unique aux données d'un [`Emplacement`]. Partageable entre fils (`Arc<Magasin>`).
#[derive(Debug)]
pub struct Magasin {
    emplacement: Emplacement,
    attente_verrou: Duration,
    cache: Mutex<Option<Instantane>>,
    /// Empreintes de nos propres écritures, pour que la surveillance (FR-009) ne les signale pas.
    ecritures: EcrituresConnues,
    verrou: Verrou,
    /// Abonnés aux alertes du magasin (lecture depuis la copie de secours).
    abonnes: Mutex<Vec<Sender<Changement>>>,
    /// Dernier chargement passé par la copie de secours, tant que l'utilisateur ne le sait pas.
    reprise: Mutex<Option<Chargement>>,
    /// Ancien identifiant → nouveau, des éléments réunis à leur double ([`crate::doublons`]) depuis
    /// l'ouverture : ce qui en est ouvert à l'écran les suit.
    reunis: Mutex<HashMap<String, String>>,
    /// Lectures complètes du fichier de données par `lire` (tests).
    relectures: AtomicUsize,
}

impl Magasin {
    /// Ouvre le magasin et charge les données (voir [`super::charger`]) ; le [`Chargement`] dit
    /// d'où elles viennent (à signaler à l'utilisateur s'il s'agit de la copie de secours).
    pub fn ouvrir(emplacement: Emplacement) -> Result<(Self, Chargement), ErreurMagasin> {
        let magasin = Self {
            emplacement,
            attente_verrou: ATTENTE_VERROU,
            cache: Mutex::new(None),
            ecritures: EcrituresConnues::default(),
            verrou: Verrou::default(),
            abonnes: Mutex::new(Vec::new()),
            reprise: Mutex::new(None),
            reunis: Mutex::new(HashMap::new()),
            relectures: AtomicUsize::new(0),
        };
        let chargement = {
            let _garde = magasin.verrouiller()?;
            magasin.charger_et_memoriser()?
        };
        Ok((magasin, chargement))
    }

    pub(crate) fn noter_reunis(&self, faites: &HashMap<String, String>) {
        let mut reunis = self.reunis.lock().unwrap_or_else(PoisonError::into_inner);
        reunis.extend(
            faites
                .iter()
                .map(|(ancien, nouveau)| (ancien.clone(), nouveau.clone())),
        );
    }

    /// Identifiant actuel d'un élément réuni à son double depuis l'ouverture ; `None` sinon.
    pub fn identifiant_actuel(&self, id: &str) -> Option<String> {
        let reunis = self.reunis.lock().unwrap_or_else(PoisonError::into_inner);
        let mut actuel = reunis.get(id)?;
        // Réuni de nouveau avec une autre source ; borné, sans boucle possible.
        for _ in 0..reunis.len() {
            match reunis.get(actuel) {
                Some(suivant) => actuel = suivant,
                None => break,
            }
        }
        Some(actuel.clone())
    }

    /// Change l'attente maximale du verrou (défaut : [`ATTENTE_VERROU`]).
    pub fn avec_attente_verrou(mut self, attente: Duration) -> Self {
        self.attente_verrou = attente;
        self
    }

    /// Dossier des données.
    pub fn emplacement(&self) -> &Emplacement {
        &self.emplacement
    }

    /// Prend le verrou exclusif entre processus (attente au plus 5 s, sinon
    /// [`ErreurMagasin::Occupe`]). Les transactions sur les autres fichiers du dossier
    /// (`meta-pc.json`, `config.json`, `corbeille.json`, `ia-journal.jsonl`) se font sous ce même
    /// verrou.
    ///
    /// Pas de réentrance : depuis un fil qui tient déjà le verrou de ce magasin, l'appel échoue
    /// aussitôt en [`ErreurMagasin::Occupe`] (voir `verrou.rs`).
    pub fn verrouiller(&self) -> Result<Garde, ErreurMagasin> {
        self.emplacement.preparer()?;
        self.verrou
            .prendre(&self.emplacement.verrou(), self.attente_verrou)
    }

    /// Instantané des éléments, sans verrou exclusif : le renommage atomique garantit que le
    /// fichier lu est complet. Relit le fichier s'il a changé depuis la dernière lecture.
    pub fn lire(&self) -> Result<Arc<Vec<Item>>, ErreurMagasin> {
        let chemin = self.emplacement.donnees();
        if let Some(instantane) = self.instantane()
            && instantane
                .empreinte
                .as_ref()
                .is_some_and(|e| e.meme_apparence(&chemin))
        {
            return Ok(instantane.items);
        }
        self.relectures.fetch_add(1, Ordering::Relaxed);
        let date = date_de(&chemin);
        let octets = match lire_avec_reprises(&chemin) {
            Ok(octets) => Some(octets),
            Err(e) if e.kind() == io::ErrorKind::NotFound => None,
            Err(e) => return Err(ErreurMagasin::io("lire", &chemin, e)),
        };
        let empreinte = octets.as_deref().map(|o| Empreinte::de(o, date));
        if let Some(instantane) = self.instantane()
            && instantane.empreinte == empreinte
        {
            return Ok(instantane.items);
        }
        if let Some(octets) = &octets
            && let Ok((items, enveloppe)) = decoder_document(octets)
        {
            let items = Arc::new(items);
            self.memoriser(Instantane {
                enveloppe,
                empreinte,
                items: Arc::clone(&items),
                principal_sain: true,
            });
            return Ok(items);
        }
        // Fichier absent ou illisible : chargement complet (copie de secours, copie de
        // l'illisible), sous verrou puisqu'il peut écrire des copies.
        let _garde = self.verrouiller()?;
        self.recharger()?;
        Ok(self.instantane().map(|i| i.items).unwrap_or_default())
    }

    /// Transaction : prend le verrou, relit le fichier s'il a changé (taille, date, SHA-256),
    /// applique `modification`, écrit atomiquement, relâche le verrou. Si `modification` échoue,
    /// rien n'est écrit. Écrit toujours avant de rendre la main : regrouper les frappes est
    /// l'affaire de l'appelant.
    ///
    /// L'erreur de l'appelant doit savoir porter une [`ErreurMagasin`] (`E` peut être
    /// `ErreurMagasin` elle-même).
    pub fn modifier<R, E>(&self, modification: impl FnOnce(&mut Vec<Item>) -> Result<R, E>) -> Result<R, E>
    where
        E: From<ErreurMagasin>,
    {
        let _garde = self.verrouiller()?;
        self.debuter_suite();
        // Toute sortie sans `conclure` (erreur `?`, panique) termine la suite en échec.
        let fin = FinSuite {
            magasin: self,
            conclue: false,
        };
        let avant = self.relire_sous_verrou()?;
        let mut base = (*avant.items).clone();
        let resultat = modification(&mut base)?;
        let octets = encoder(&base, &avant.enveloppe)?;
        // D-041 : l'écriture qui doit accompagner celle-ci (journal de l'IA), sous le même
        // verrou et avant elle ; si elle échoue, rien n'est écrit.
        self.suite_en_avance(&avant.items, &base, None)?;
        // Notée avant l'écriture : la surveillance peut voir le fichier dès le renommage.
        self.noter_ecriture(Changement::Notes, &octets);
        let (donnees, secours) = (self.emplacement.donnees(), self.emplacement.secours());
        let principal_sain = avant.principal_sain;
        let sain = move |_: &[u8]| principal_sain;
        let ecrit = ecrire_atomique_avec_secours(
            &donnees,
            &octets,
            Some(Secours {
                chemin: &secours,
                sain: &sain,
            }),
        );
        fin.conclure(ecrit.is_ok());
        ecrit?;
        let empreinte = Empreinte::de(&octets, date_de(&self.emplacement.donnees()));
        self.memoriser(Instantane {
            enveloppe: avant.enveloppe,
            empreinte: Some(empreinte),
            items: Arc::new(base),
            principal_sain: true,
        });
        Ok(resultat)
    }

    /// Remplace la copie de secours par le fichier actuel (s'il se décode) quand l'un de ses
    /// éléments répond à `condition` : elle garderait sinon jusqu'à l'écriture suivante le texte
    /// en clair d'une note qui vient d'être protégée.
    pub(crate) fn rafraichir_secours_si(
        &self,
        condition: &dyn Fn(&Item) -> bool,
    ) -> Result<(), ErreurMagasin> {
        let _garde = self.verrouiller()?;
        let secours = self.emplacement.secours();
        let ancien = match lire_avec_reprises(&secours) {
            Ok(octets) => octets,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(ErreurMagasin::io("lire", &secours, e)),
        };
        if !decoder(&ancien).is_ok_and(|items| items.iter().any(condition)) {
            return Ok(());
        }
        let donnees = self.emplacement.donnees();
        let actuel = lire_avec_reprises(&donnees).map_err(|e| ErreurMagasin::io("lire", &donnees, e))?;
        if decoder(&actuel).is_ok() {
            ecrire_atomique(&secours, &actuel)?;
        }
        Ok(())
    }

    /// Une suite de transaction ([`avec_suite`]) est-elle installée pour ce magasin sur ce fil ?
    pub(crate) fn suite_installee(&self) -> bool {
        let cle = cle(self);
        SUITES.with(|suites| suites.borrow().iter().any(|(c, _)| *c == cle))
    }

    /// Appelle la suite de transaction installée (s'il y en a une) : par `modifier` juste avant
    /// d'écrire `36note.json`, ou plus tôt, **sous le verrou et dans la modification**, par une
    /// opération qui écrit d'autres fichiers avant lui (corbeille). Une erreur doit abandonner la
    /// transaction.
    pub(crate) fn suite_en_avance(
        &self,
        avant: &[Item],
        apres: &[Item],
        entree_corbeille: Option<&str>,
    ) -> Result<(), ErreurMagasin> {
        let mut suite = prendre_suite(self);
        let resultat = match suite.as_mut() {
            Some(suite) => suite.avant_ecriture(self, avant, apres, entree_corbeille),
            None => Ok(()),
        };
        remettre(self, suite);
        resultat
    }

    fn debuter_suite(&self) {
        let mut suite = prendre_suite(self);
        if let Some(suite) = suite.as_mut() {
            suite.debut();
        }
        remettre(self, suite);
    }

    fn terminer_suite(&self, reussie: bool) {
        let mut suite = prendre_suite(self);
        if let Some(suite) = suite.as_mut() {
            suite.terminer(self, reussie);
        }
        remettre(self, suite);
    }

    /// Sous verrou : l'instantané à jour du fichier.
    fn relire_sous_verrou(&self) -> Result<Instantane, ErreurMagasin> {
        let chemin = self.emplacement.donnees();
        let date = date_de(&chemin);
        let octets = match lire_avec_reprises(&chemin) {
            Ok(octets) => Some(octets),
            Err(e) if e.kind() == io::ErrorKind::NotFound => None,
            Err(e) => return Err(ErreurMagasin::io("lire", &chemin, e)),
        };
        let empreinte = octets.as_deref().map(|o| Empreinte::de(o, date));
        if let Some(instantane) = self.instantane()
            && instantane.empreinte == empreinte
        {
            return Ok(instantane);
        }
        self.recharger()?;
        self.instantane()
            .ok_or(ErreurMagasin::DonneesIllisibles { copies: Vec::new() })
    }

    /// Chargement complet (avec secours), mémorisé. À appeler sous verrou.
    fn charger_et_memoriser(&self) -> Result<Chargement, ErreurMagasin> {
        let date = date_de(&self.emplacement.donnees());
        let brute = charger_brut(&self.emplacement)?;
        let empreinte = brute.octets_principal.as_deref().map(|o| Empreinte::de(o, date));
        let principal_sain = brute.lecture.chargement == Chargement::Principal;
        self.memoriser(Instantane {
            enveloppe: brute.enveloppe,
            empreinte,
            items: Arc::new(brute.lecture.items),
            principal_sain,
        });
        if matches!(brute.lecture.chargement, Chargement::DepuisSecours { .. }) {
            *self.reprise.lock().unwrap_or_else(PoisonError::into_inner) =
                Some(brute.lecture.chargement.clone());
        }
        Ok(brute.lecture.chargement)
    }

    /// Les données viennent de la copie de secours (à l'ouverture ou lors d'une relecture) et
    /// [`Self::noter_reprise_signalee`] n'a pas été appelée depuis : l'utilisateur ne sait pas
    /// encore que ses dernières modifications peuvent manquer.
    pub fn reprise_du_secours(&self) -> Option<Chargement> {
        self.reprise
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// L'utilisateur a été prévenu de la reprise depuis la copie de secours.
    pub fn noter_reprise_signalee(&self) {
        *self.reprise.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }

    /// Rechargement en cours d'usage (`lire`, `modifier`) : un passage par la copie de secours
    /// est signalé aux abonnés, jamais silencieux.
    fn recharger(&self) -> Result<Chargement, ErreurMagasin> {
        let chargement = self.charger_et_memoriser()?;
        if matches!(chargement, Chargement::DepuisSecours { .. }) {
            verrouiller_abonnes(&self.abonnes)
                .retain(|abonne| abonne.send(Changement::DonneesDepuisSecours).is_ok());
        }
        Ok(chargement)
    }

    /// Inscrit un abonné aux alertes du magasin (utilisé par la surveillance).
    pub(crate) fn abonner(&self, abonne: Sender<Changement>) {
        verrouiller_abonnes(&self.abonnes).push(abonne);
    }

    /// Nombre de lectures complètes faites par `lire` (tests).
    #[cfg(test)]
    pub(crate) fn relectures(&self) -> usize {
        self.relectures.load(Ordering::Relaxed)
    }

    /// Le verrou, pour les tests.
    #[cfg(test)]
    pub(crate) fn verrou_interne(&self) -> &Verrou {
        &self.verrou
    }

    /// Signale une écriture faite par ce magasin (contenu complet du fichier), que la
    /// surveillance ne doit pas rapporter comme un changement venu d'ailleurs. À appeler
    /// **avant** d'écrire, par les modules qui écrivent sous [`Magasin::verrouiller`]
    /// (corbeille, journal de l'IA).
    pub fn noter_ecriture(&self, fichier: Changement, octets: &[u8]) {
        self.ecritures.noter(fichier, octets);
    }

    pub(crate) fn ecritures(&self) -> &EcrituresConnues {
        &self.ecritures
    }

    fn instantane(&self) -> Option<Instantane> {
        self.cache.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    fn memoriser(&self, instantane: Instantane) {
        *self.cache.lock().unwrap_or_else(PoisonError::into_inner) = Some(instantane);
    }
}

fn verrouiller_abonnes(
    abonnes: &Mutex<Vec<Sender<Changement>>>,
) -> std::sync::MutexGuard<'_, Vec<Sender<Changement>>> {
    abonnes.lock().unwrap_or_else(PoisonError::into_inner)
}
