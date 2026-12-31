//! Ce que les outils reçoivent : le dossier des données et le magasin de `note36-core`
//! (FR-007/FR-008), **ouvert à la demande**. Une session qui ne fait que `initialize`,
//! `tools/list` ou `ping` ne touche donc pas au disque.
//!
//! Dossier des notes au choix (D-051, FR-124) : sans `--donnees`, la règle (variable, repère,
//! dossier par défaut) est **relue à l'ouverture** du magasin, et un repère vers un dossier
//! introuvable fait refuser l'outil (rien n'est écrit ailleurs) ; une fois ouvert, le magasin
//! est accompagné de la présence du connecteur dans le dossier (un changement de dossier est
//! alors refusé par l'application tant que le connecteur tourne).

use std::collections::HashMap;
use std::ffi::OsString;
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::time::{Duration, Instant};

use note36_core::chiffrement::Cle;
use note36_core::magasin::{Chargement, Emplacement, ErreurMagasin, Magasin, Presence};
use note36_core::trousseau::Trousseau;

/// Délai sans usage après lequel une clé ouverte par un `mot_de_passe` est oubliée (FR-071).
pub const OUBLI_DES_CLES: Duration = Duration::from_secs(15 * 60);

/// Coffres ouverts par l'IA (FR-071) : le trousseau de la session et le dernier usage de chaque
/// clé. Sans `--autoriser-mot-de-passe`, rien n'y entre jamais : le trousseau reste vide.
#[derive(Debug, Default)]
struct Coffres {
    trousseau: Trousseau,
    usages: Mutex<HashMap<String, Instant>>,
}

impl Coffres {
    fn usages(&self) -> MutexGuard<'_, HashMap<String, Instant>> {
        self.usages
            .lock()
            .unwrap_or_else(|empoisonne| empoisonne.into_inner())
    }

    /// Oublie les clés sans usage depuis `delai` (et toute clé sans usage noté).
    fn purger(&self, delai: Duration) {
        let maintenant = Instant::now();
        let mut usages = self.usages();
        usages.retain(|_, dernier| maintenant.duration_since(*dernier) < delai);
        for porteur in self.trousseau.ids_ouverts() {
            if !usages.contains_key(&porteur) {
                self.trousseau.fermer(&porteur);
            }
        }
    }
}

/// Contexte d'exécution des outils.
#[derive(Debug)]
pub struct Contexte {
    emplacement: Emplacement,
    /// Valeurs de `NOTE36_DONNEES` et `APPDATA` quand le dossier suit la règle de D-051 (sans
    /// `--donnees`) ; `None` : dossier fixé.
    suivi: Option<(Option<OsString>, Option<OsString>)>,
    magasin: Mutex<Option<Arc<Magasin>>>,
    /// Présence du connecteur dans le dossier ouvert (D-051), gardée avec le magasin.
    presence: Mutex<Option<Presence>>,
    /// Nom annoncé par le client dans `initialize` (`clientInfo.name`), pour le journal de l'IA.
    client: Mutex<Option<String>>,
    /// Coffres ouverts par un `mot_de_passe` (FR-071).
    coffres: Arc<Coffres>,
    /// `--autoriser-mot-de-passe` : délai d'oubli des clés ; `None` = option absente.
    oubli: Option<Duration>,
    /// Cible téléphone (FR-088) : les outils parlent au pont ; le magasin local ne sert
    /// qu'au journal de l'IA.
    telephone: bool,
    /// Attente maximale du verrou des données (FR-113) ; `None` : celle du magasin (5 s).
    attente_verrou: Option<Duration>,
}

impl Contexte {
    /// Contexte sur les données de `emplacement` (rien n'est encore ouvert).
    pub fn new(emplacement: Emplacement) -> Self {
        Self {
            emplacement,
            suivi: None,
            magasin: Mutex::new(None),
            presence: Mutex::new(None),
            client: Mutex::new(None),
            coffres: Arc::default(),
            oubli: None,
            telephone: false,
            attente_verrou: None,
        }
    }

    /// Sans `--donnees` (D-051) : le dossier suit la règle (`NOTE36_DONNEES`, repère, dossier par
    /// défaut), relue à l'ouverture du magasin avec ces valeurs des variables.
    pub fn suivre_le_repere(mut self, note36_donnees: Option<OsString>, appdata: Option<OsString>) -> Self {
        self.suivi = Some((note36_donnees, appdata));
        self
    }

    /// Dossier des données à ouvrir maintenant : fixé, ou la règle de D-051 relue (refus si le
    /// repère désigne un dossier introuvable ou ne se lit pas).
    fn dossier_a_ouvrir(&self) -> Result<Emplacement, ErreurMagasin> {
        let Some((note36_donnees, appdata)) = &self.suivi else {
            return Ok(self.emplacement.clone());
        };
        let resolution = Emplacement::resoudre(note36_donnees.clone(), appdata.clone())?;
        match resolution.alerte {
            Some(alerte) => Err(ErreurMagasin::DossierDesNotes(alerte)),
            None => Ok(resolution.emplacement),
        }
    }

    /// Règle l'attente maximale du verrou des données (FR-113, `--attente-verrou`) : au-delà,
    /// un outil répond « occupé, réessayez » sans rien écrire.
    pub fn avec_attente_verrou(mut self, attente: Duration) -> Self {
        self.attente_verrou = Some(attente);
        self
    }

    /// Contexte de la cible téléphone (FR-088) : `emplacement` ne sert qu'au journal de l'IA.
    pub fn pour_telephone(emplacement: Emplacement) -> Self {
        Self {
            telephone: true,
            ..Self::new(emplacement)
        }
    }

    /// Cible téléphone ?
    pub fn est_telephone(&self) -> bool {
        self.telephone
    }

    /// Contexte de `--autoriser-mot-de-passe` (FR-071) : une note ou un dossier protégé peut être
    /// ouvert par son mot de passe ; la clé reste en mémoire du processus et est oubliée après
    /// `oubli` sans usage ([`OUBLI_DES_CLES`] en service). Un fil de veille fait l'oubli même
    /// quand aucune requête n'arrive ; il s'arrête avec le contexte.
    pub fn avec_mots_de_passe(emplacement: Emplacement, oubli: Duration) -> Self {
        let contexte = Self {
            oubli: Some(oubli),
            ..Self::new(emplacement)
        };
        let coffres: Weak<Coffres> = Arc::downgrade(&contexte.coffres);
        let pas = (oubli / 4).clamp(Duration::from_millis(10), Duration::from_secs(30));
        let veille = std::thread::Builder::new()
            .name("36note-oubli-des-cles".into())
            .spawn(move || {
                while let Some(coffres) = coffres.upgrade() {
                    coffres.purger(oubli);
                    drop(coffres);
                    std::thread::sleep(pas);
                }
            });
        if veille.is_err() {
            // Sans le fil, l'oubli se fait encore à chaque requête.
            journal!("fil d'oubli des clés non lancé : les clés seront oubliées à la requête suivante");
        }
        contexte
    }

    /// `--autoriser-mot-de-passe` est-il actif ?
    pub fn mots_de_passe_autorises(&self) -> bool {
        self.oubli.is_some()
    }

    /// Le trousseau de la session, après oubli des clés trop vieilles et de celles dont le mot de
    /// passe a changé depuis (dans l'application, par une synchronisation) : le coffre redevient
    /// protégé pour l'IA. Toujours vide sans `--autoriser-mot-de-passe`.
    pub fn trousseau(&self) -> &Trousseau {
        self.purger();
        let trousseau = &self.coffres.trousseau;
        if !trousseau.ids_ouverts().is_empty()
            && let Some(Ok(items)) = self.magasin_deja_ouvert().map(|m| m.lire())
        {
            trousseau.fermer_perimes(&items);
        }
        trousseau
    }

    /// Oublie les clés restées sans usage au-delà du délai.
    pub fn purger(&self) {
        if let Some(oubli) = self.oubli {
            self.coffres.purger(oubli);
        }
    }

    /// Ouvre le coffre de `porteur` avec `cle` (vérifiée par l'appelant) ; refusé sans
    /// `--autoriser-mot-de-passe`.
    pub(crate) fn ouvrir_coffre(&self, porteur: &str, cle: Cle) -> bool {
        if self.oubli.is_none() {
            return false;
        }
        self.coffres.usages().insert(porteur.to_owned(), Instant::now());
        self.coffres.trousseau.ouvrir(porteur, cle);
        true
    }

    /// Note un usage du coffre de `porteur` s'il est ouvert (repousse l'oubli).
    pub(crate) fn utiliser_coffre(&self, porteur: &str) {
        if self.coffres.trousseau.est_ouvert(porteur) {
            self.coffres.usages().insert(porteur.to_owned(), Instant::now());
        }
    }

    /// Retient le nom du client MCP (`initialize`).
    pub fn definir_client(&self, nom: &str) {
        *self
            .client
            .lock()
            .unwrap_or_else(|empoisonne| empoisonne.into_inner()) = Some(nom.to_owned());
    }

    /// Nom du client MCP, `inconnu` s'il ne s'est pas nommé (nettoyé par le journal de l'IA).
    pub fn client(&self) -> String {
        self.client
            .lock()
            .unwrap_or_else(|empoisonne| empoisonne.into_inner())
            .clone()
            .unwrap_or_else(|| "inconnu".to_owned())
    }

    /// Dossier des données connu au démarrage (le magasin, lui, est ouvert sur le dossier
    /// suivi au moment de son ouverture).
    pub fn emplacement(&self) -> &Emplacement {
        &self.emplacement
    }

    /// Le magasin, ouvert au premier appel puis gardé. Toute écriture des outils passe par
    /// [`Magasin::modifier`] (règle de `docs/ARCHITECTURE.md`).
    pub fn magasin(&self) -> Result<Arc<Magasin>, ErreurMagasin> {
        let mut garde = self
            .magasin
            .lock()
            .unwrap_or_else(|empoisonne| empoisonne.into_inner());
        if let Some(magasin) = garde.as_ref() {
            return Ok(Arc::clone(magasin));
        }
        // Le dossier, puis la présence ; si le dossier a changé entre-temps (changement achevé
        // par l'application), on recommence sur le nouveau.
        let mut essais = 0;
        let (magasin, chargement, presence) = loop {
            let emplacement = self.dossier_a_ouvrir()?;
            let (magasin, chargement) = Magasin::ouvrir(emplacement.clone())?;
            let presence = Presence::annoncer(&emplacement)?;
            essais += 1;
            if essais >= 3 || self.dossier_a_ouvrir()? == emplacement {
                break (magasin, chargement, presence);
            }
        };
        *self
            .presence
            .lock()
            .unwrap_or_else(|empoisonne| empoisonne.into_inner()) = Some(presence);
        if let Chargement::DepuisSecours { .. } = chargement {
            journal!("36note.json illisible : données lues dans la copie de secours");
        }
        let magasin = match self.attente_verrou {
            Some(attente) => magasin.avec_attente_verrou(attente),
            None => magasin,
        };
        let magasin = Arc::new(magasin);
        *garde = Some(Arc::clone(&magasin));
        Ok(magasin)
    }

    /// Le magasin a-t-il été ouvert ?
    pub fn magasin_ouvert(&self) -> bool {
        self.magasin_deja_ouvert().is_some()
    }

    fn magasin_deja_ouvert(&self) -> Option<Arc<Magasin>> {
        self.magasin
            .lock()
            .unwrap_or_else(|empoisonne| empoisonne.into_inner())
            .clone()
    }
}
