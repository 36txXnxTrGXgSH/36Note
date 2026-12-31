//! Journal des écritures de l'IA et annulation (FR-014, cahier § 4 : « toute écriture est
//! journalisée et annulable depuis l'application »).
//!
//! `ia-journal.jsonl`, dans le dossier des données : une ligne JSON par écriture
//! (`{id, horodatage, client, outil, cible, resume, avant, apres}`). `avant` et `apres` sont
//! l'`Item` **tel que stocké** dans `36note.json` : une note protégée y est chiffrée. Protégée
//! après coup, ses lignes d'avant la contiennent en clair : [`JournalIa::oublier_contenus`] en
//! retire alors le texte (elles ne s'annulent plus). Le journal est local : ni synchronisé, ni
//! exporté.
//!
//! - [`JournalIa::noter`] : ajout d'une ligne complète sous le verrou commun, puis `flush` et
//!   `sync_data`.
//! - [`JournalIa::noter_pendant`] (D-041) : la ligne est écrite **dans la transaction** de
//!   l'écriture qu'elle décrit, sous le même verrou, juste avant `36note.json` : si elle ne
//!   peut pas s'écrire, rien n'est écrit ; si `36note.json` ne peut pas s'écrire ensuite, elle
//!   est retirée. Une ligne illisible (la dernière, tronquée par un plantage) est ignorée à la
//!   lecture ; l'ajout suivant commence sur une ligne neuve.
//! - Au-delà de [`TAILLE_ROTATION`], le fichier devient `ia-journal-<date>.jsonl` ;
//!   [`ARCHIVES_MAX`] archives au plus (les plus anciennes sont effacées).
//! - [`Operations::annuler`] : restaure `avant` si l'élément est toujours tel que `apres`
//!   (`openedAt` mis à part), sinon [`ErreurJournal::ModifieDepuis`] sans rien changer.

#[cfg(test)]
mod tests;

use std::cell::RefCell;
use std::collections::{BTreeMap, HashSet};
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::coffres::{self, ErreurCoffre, Releve};
use crate::corbeille::{ErreurCorbeille, Origine};
use crate::dates::date_civile;
use crate::empreinte::empreinte_texte;
use crate::magasin::{
    Changement, ErreurMagasin, Magasin, SuiteTransaction, avec_suite, ecrire_atomique, maintenant_ms,
};
use crate::modele::{ChampsInconnus, Item, nouvel_id};
use crate::operations::Operations;

/// Longueur maximale du résumé, en caractères.
pub const RESUME_MAX: usize = 200;
/// Longueur maximale du nom du client MCP, en caractères.
pub const CLIENT_MAX: usize = 40;
/// Taille au-delà de laquelle le journal est archivé (20 Mio).
pub const TAILLE_ROTATION: u64 = 20 * 1024 * 1024;
/// Nombre d'archives gardées.
pub const ARCHIVES_MAX: usize = 3;
/// Client inscrit pour les annulations faites depuis l'application.
pub const CLIENT_APPLICATION: &str = "36Note";
/// Outil inscrit pour une annulation.
pub const OUTIL_ANNULER: &str = "annuler";

#[cfg(test)]
thread_local! {
    /// Lignes décodées par [`JournalIa::oublier_contenus`].
    pub(crate) static LIGNES_DECODEES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Champ ajouté à une ligne dont le texte a été retiré ([`JournalIa::oublier_contenus`]).
pub const CONTENU_EFFACE: &str = "contenuEfface";

const PREFIXE_ARCHIVE: &str = "ia-journal-";
const FICHIER_NETTOYEES: &str = "ia-journal-nettoye.json";
const SUFFIXE: &str = ".jsonl";

/// Une ligne du journal.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Ligne {
    pub id: String,
    /// Date de l'écriture (epoch ms).
    pub horodatage: i64,
    /// Nom annoncé par le client MCP (nettoyé, [`CLIENT_MAX`] caractères au plus).
    pub client: String,
    /// Outil MCP appelé (`creer_note`, `supprimer`…, ou [`OUTIL_ANNULER`]).
    pub outil: String,
    /// Id de l'élément concerné.
    pub cible: String,
    /// Résumé lisible ([`RESUME_MAX`] caractères au plus), sans le contenu de la note.
    pub resume: String,
    /// L'élément avant l'écriture, tel que stocké (`null` pour une création).
    #[serde(default)]
    pub avant: Option<Item>,
    /// L'élément après l'écriture, tel que stocké (`null` pour une suppression).
    #[serde(default)]
    pub apres: Option<Item>,
    /// Entrée de la corbeille d'une suppression.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id_entree_corbeille: Option<String>,
    /// Pour une annulation : l'id de la ligne annulée.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub annule: Option<String>,
    #[serde(flatten)]
    pub extra: ChampsInconnus,
}

/// Ce que l'appelant journalise ; l'id et l'horodatage sont donnés par [`JournalIa::noter`].
#[derive(Debug, Clone, Default)]
pub struct Ecriture {
    pub client: String,
    pub outil: String,
    pub cible: String,
    /// Résumé : le titre et la nature de l'écriture, **jamais le contenu** de la note.
    pub resume: String,
    pub avant: Option<Item>,
    pub apres: Option<Item>,
    pub id_entree_corbeille: Option<String>,
}

/// Erreurs du journal et de l'annulation.
#[derive(Debug, thiserror::Error)]
pub enum ErreurJournal {
    #[error("ligne du journal introuvable : {id}")]
    LigneIntrouvable { id: String },

    #[error("cette écriture a déjà été annulée")]
    DejaAnnulee { id: String },

    /// L'élément a changé depuis l'écriture : l'annuler écraserait ce changement.
    #[error("l'élément a été modifié depuis cette écriture : rien n'est annulé")]
    ModifieDepuis { id: String },

    /// Ligne sans `avant` ni `apres` : rien à restaurer.
    #[error("cette ligne du journal ne peut pas être annulée")]
    PasAnnulable { id: String },

    #[error(transparent)]
    Corbeille(#[from] ErreurCorbeille),

    /// Remettre l'état « avant » violerait la règle des coffres (D-028) : rien n'est annulé.
    #[error(transparent)]
    Coffre(#[from] ErreurCoffre),

    #[error(transparent)]
    Magasin(#[from] ErreurMagasin),
}

/// Le journal de l'IA d'un magasin.
#[derive(Debug, Clone, Copy)]
pub struct JournalIa<'a> {
    magasin: &'a Magasin,
    rotation: u64,
}

impl<'a> JournalIa<'a> {
    pub fn new(magasin: &'a Magasin) -> Self {
        Self {
            magasin,
            rotation: TAILLE_ROTATION,
        }
    }

    /// Taille de rotation réduite, pour les essais.
    #[cfg(test)]
    pub(crate) fn avec_rotation(magasin: &'a Magasin, rotation: u64) -> Self {
        Self { magasin, rotation }
    }

    fn chemin(&self) -> PathBuf {
        self.magasin.emplacement().journal_ia()
    }

    /// Ajoute une ligne et la rend.
    pub fn noter(&self, ecriture: Ecriture) -> Result<Ligne, ErreurJournal> {
        self.noter_avec(ecriture, ChampsInconnus::new())
    }

    /// Comme [`Self::noter`], avec des champs en plus sur la ligne (FR-088 : `appareil:
    /// "telephone"` pour une écriture faite sur le téléphone, sans `avant` ni `apres` donc non
    /// annulable).
    pub fn noter_avec(&self, ecriture: Ecriture, extra: ChampsInconnus) -> Result<Ligne, ErreurJournal> {
        let ligne = ligne_de(ecriture, extra);
        self.ajouter(&ligne)?;
        Ok(ligne)
    }

    /// D-041 : exécute `operation` (qui écrit par [`Magasin::modifier`]) et inscrit au journal,
    /// **dans la même transaction**, l'écriture que `decrire` reconnaît dans l'état avant et
    /// après. La ligne est écrite sous le verrou, juste avant `36note.json` :
    /// - si elle ne peut pas s'écrire, la transaction est abandonnée (l'erreur du magasin
    ///   remonte par `operation`) et rien n'est écrit ;
    /// - si `36note.json` ne peut pas s'écrire ensuite, elle est retirée.
    ///
    /// `decrire` est appelée pour chaque transaction de ce magasin faite par ce fil pendant
    /// `operation` ; elle rend `None` quand la transaction ne la concerne pas (rien de changé).
    /// Une opération en plusieurs transactions (le dossier rapide créé avant la note) a donc une
    /// ligne par transaction, chacune écrite avec la sienne. Rend le résultat d'`operation` et
    /// les lignes écrites.
    pub fn noter_pendant<R>(
        &self,
        decrire: impl FnMut(&Transaction<'_>) -> Option<Ecriture> + 'static,
        operation: impl FnOnce() -> R,
    ) -> (R, Vec<Ligne>) {
        self.noter_pendant_avec(Box::new(decrire), None, operation)
    }

    /// [`Self::noter_pendant`] ; `annule` : l'id de la ligne qu'annulent les lignes écrites
    /// ([`Operations::annuler`], FR-116).
    fn noter_pendant_avec<R>(
        &self,
        decrire: Decrire,
        annule: Option<String>,
        operation: impl FnOnce() -> R,
    ) -> (R, Vec<Ligne>) {
        let etat = Rc::new(RefCell::new(EtatSuite::default()));
        let suite = SuiteJournal {
            rotation: self.rotation,
            decrire,
            annule,
            etat: Rc::clone(&etat),
        };
        let resultat = avec_suite(self.magasin, Box::new(suite), operation);
        let lignes = std::mem::take(&mut etat.borrow_mut().lignes);
        (resultat, lignes)
    }

    fn ajouter(&self, ligne: &Ligne) -> Result<(), ErreurJournal> {
        let _garde = self.magasin.verrouiller()?;
        ajouter_sous_verrou(self.magasin, self.rotation, ligne)?;
        Ok(())
    }

    /// Toutes les lignes lisibles, archives comprises, dans l'ordre d'écriture.
    fn toutes(&self) -> Result<Vec<Ligne>, ErreurJournal> {
        let chemin = self.chemin();
        let mut fichiers = archives(&chemin);
        fichiers.push(chemin);
        let mut lignes = Vec::new();
        for fichier in fichiers {
            let octets = lire_brut(&fichier)?;
            let octets = octets.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&octets);
            lignes.extend(
                octets
                    .split(|&o| o == b'\n')
                    .filter(|l| !l.iter().all(u8::is_ascii_whitespace))
                    .filter_map(|l| serde_json::from_slice::<Ligne>(l).ok()),
            );
        }
        Ok(lignes)
    }

    /// Les lignes les plus récentes d'abord ; `avant` : seulement celles d'avant cet horodatage
    /// (page suivante) ; `limite` 0 = sans limite.
    pub fn lister(&self, limite: usize, avant: Option<i64>) -> Result<Vec<Ligne>, ErreurJournal> {
        let mut lignes = self.toutes()?;
        lignes.reverse();
        // Tri stable : à horodatage égal, l'ordre d'écriture inverse est gardé.
        lignes.sort_by_key(|l| std::cmp::Reverse(l.horodatage));
        if let Some(borne) = avant {
            lignes.retain(|l| l.horodatage < borne);
        }
        if limite > 0 {
            lignes.truncate(limite);
        }
        Ok(lignes)
    }

    /// Retire le texte des lignes, archives comprises, qui portent en clair l'un de ces éléments :
    /// protégés ou supprimés pour de bon depuis. Elles restent au journal (date, client, titre,
    /// résumé), marquées [`CONTENU_EFFACE`] : [`Operations::annuler`] les refuse, elles
    /// remettraient une note vide. Chaque fichier est réécrit d'un bloc, ses autres lignes à
    /// l'octet près, même illisibles.
    pub fn oublier_contenus(&self, ids: &HashSet<String>) -> Result<(), ErreurMagasin> {
        if ids.is_empty() {
            return Ok(());
        }
        let _garde = self.magasin.verrouiller()?;
        self.oublier_sous_verrou(ids, &HashSet::new())
    }

    /// [`Self::oublier_contenus`] pour les notes protégées, refait à chaque lancement : une archive ne
    /// change plus, elle n'est relue que si les notes protégées ne sont plus les mêmes, ou elle. Ce
    /// qui a été nettoyé est retenu dans `ia-journal-nettoye.json` : une empreinte des identifiants,
    /// le nom et la taille des archives.
    pub(crate) fn oublier_proteges(&self, ids: &HashSet<String>) -> Result<(), ErreurMagasin> {
        if ids.is_empty() {
            return Ok(());
        }
        let _garde = self.magasin.verrouiller()?;
        let courant = self.chemin();
        let mut tries: Vec<&str> = ids.iter().map(String::as_str).collect();
        tries.sort_unstable();
        let etat = || Nettoyees {
            notes: empreinte_texte(&tries.join("\n")),
            archives: (archives(&courant).iter())
                .filter_map(|a| Some((a.file_name()?.to_str()?.to_owned(), a.metadata().ok()?.len())))
                .collect(),
        };
        let memoire = courant.with_file_name(FICHIER_NETTOYEES);
        let lues: Nettoyees = (fs::read(&memoire).ok())
            .and_then(|octets| serde_json::from_slice(&octets).ok())
            .unwrap_or_default();
        let actuelles = etat();
        let deja: HashSet<&String> = (actuelles.archives.iter())
            .filter(|(nom, taille)| lues.notes == actuelles.notes && lues.archives.get(*nom) == Some(*taille))
            .map(|(nom, _)| nom)
            .collect();
        self.oublier_sous_verrou(ids, &deja)?;
        let nettoyees = etat();
        if nettoyees != lues && !nettoyees.archives.is_empty() {
            let octets = serde_json::to_vec(&nettoyees).map_err(ErreurMagasin::Serialisation)?;
            ecrire_atomique(&memoire, &octets)?;
        }
        Ok(())
    }

    /// Le verrou étant tenu ; `deja` : noms des archives à ne pas relire.
    fn oublier_sous_verrou(
        &self,
        ids: &HashSet<String>,
        deja: &HashSet<&String>,
    ) -> Result<(), ErreurMagasin> {
        let en_clair = |cote: &&mut Item| !cote.blocks.is_empty() && ids.contains(&cote.id);
        let courant = self.chemin();
        let mut fichiers = archives(&courant);
        fichiers.retain(|a| {
            !deja
                .iter()
                .any(|nom| a.file_name().is_some_and(|n| n == nom.as_str()))
        });
        fichiers.push(courant);
        for chemin in fichiers {
            let octets = lire_brut(&chemin)?;
            let mut nouveau = Vec::with_capacity(octets.len());
            let mut change = false;
            for brute in octets.split_inclusive(|&o| o == b'\n') {
                let sans_bom = brute.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(brute);
                let mut efface = false;
                if cite_un_id(sans_bom, ids)
                    && let Ok(mut ligne) = serde_json::from_slice::<Ligne>(sans_bom)
                {
                    #[cfg(test)]
                    LIGNES_DECODEES.set(LIGNES_DECODEES.get() + 1);
                    for cote in [&mut ligne.avant, &mut ligne.apres].into_iter().flatten() {
                        if en_clair(&cote) {
                            cote.blocks.clear();
                            efface = true;
                        }
                    }
                    if efface {
                        ligne.extra.insert(CONTENU_EFFACE.to_owned(), Value::Bool(true));
                        serde_json::to_writer(&mut nouveau, &ligne).map_err(ErreurMagasin::Serialisation)?;
                        if brute.ends_with(b"\n") {
                            nouveau.push(b'\n');
                        }
                        change = true;
                    }
                }
                if !efface {
                    nouveau.extend_from_slice(brute);
                }
            }
            if change {
                // Sans `noter_ecriture` : la fenêtre du journal doit se relire.
                ecrire_atomique(&chemin, &nouveau)?;
            }
        }
        Ok(())
    }

    /// La ligne `id`.
    pub fn trouver(&self, id: &str) -> Result<Option<Ligne>, ErreurJournal> {
        Ok(self.toutes()?.into_iter().find(|l| l.id == id))
    }
}

/// Archives déjà nettoyées ([`JournalIa::oublier_proteges`]).
#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
struct Nettoyees {
    /// Empreinte des identifiants des notes protégées d'alors.
    notes: String,
    /// Taille de chaque archive, par nom.
    archives: BTreeMap<String, u64>,
}

/// La ligne cite-t-elle, entre guillemets, l'un de ces identifiants ? Évite de décoder toutes les
/// autres. Un identifiant que JSON écrit autrement (guillemet, barre oblique inverse, caractère de
/// contrôle, jamais tiré par 36Note) fait tout décoder.
fn cite_un_id(ligne: &[u8], ids: &HashSet<String>) -> bool {
    let special = |c: char| c.is_control() || matches!(c, '"' | '\\');
    if ids.iter().any(|id| id.contains(special)) {
        return true;
    }
    (ligne.split(|&o| o == b'"')).any(|morceau| std::str::from_utf8(morceau).is_ok_and(|m| ids.contains(m)))
}

/// Ligne complète d'une écriture : id, horodatage, textes nettoyés.
fn ligne_de(ecriture: Ecriture, extra: ChampsInconnus) -> Ligne {
    Ligne {
        id: nouvel_id(),
        horodatage: maintenant_ms(),
        client: nettoyer(&ecriture.client, CLIENT_MAX, "inconnu"),
        outil: nettoyer(&ecriture.outil, CLIENT_MAX, "inconnu"),
        cible: ecriture.cible,
        resume: nettoyer(&ecriture.resume, RESUME_MAX, ""),
        avant: ecriture.avant,
        apres: ecriture.apres,
        id_entree_corbeille: ecriture.id_entree_corbeille,
        annule: None,
        extra,
    }
}

/// Ajoute `ligne` au journal ; à appeler **sous le verrou**. Rend la longueur qu'avait le
/// fichier avant l'ajout (0 après une rotation), pour pouvoir la retirer.
fn ajouter_sous_verrou(magasin: &Magasin, rotation: u64, ligne: &Ligne) -> Result<u64, ErreurMagasin> {
    let mut nouvelle = serde_json::to_vec(ligne).map_err(ErreurMagasin::Serialisation)?;
    nouvelle.push(b'\n');

    let chemin = magasin.emplacement().journal_ia();
    let mut actuel = lire_brut(&chemin)?;
    if !actuel.is_empty() && (actuel.len() + nouvelle.len()) as u64 > rotation {
        archiver(&chemin)?;
        actuel.clear();
    }
    let longueur_avant = actuel.len() as u64;
    // Une dernière ligne tronquée (plantage) n'avale pas la nouvelle.
    if !actuel.is_empty() && !actuel.ends_with(b"\n") {
        nouvelle.insert(0, b'\n');
    }
    actuel.extend_from_slice(&nouvelle);
    magasin.noter_ecriture(Changement::JournalIa, &actuel);

    let erreur = |e| ErreurMagasin::io("écrire dans", &chemin, e);
    let mut fichier = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&chemin)
        .map_err(erreur)?;
    let ecrit = fichier
        .write_all(&nouvelle)
        .and_then(|()| fichier.flush())
        .and_then(|()| fichier.sync_data());
    if let Err(e) = ecrit {
        // Une ligne à moitié écrite serait ignorée à la lecture ; elle est retirée quand même.
        drop(fichier);
        let _ = tronquer(magasin, &chemin, longueur_avant);
        return Err(erreur(e));
    }
    Ok(longueur_avant)
}

/// Ramène le journal à `longueur` octets (retrait d'une ligne ajoutée sous le même verrou).
fn tronquer(magasin: &Magasin, chemin: &Path, longueur: u64) -> Result<(), ErreurMagasin> {
    let mut contenu = lire_brut(chemin)?;
    if contenu.len() as u64 <= longueur {
        return Ok(());
    }
    contenu.truncate(usize::try_from(longueur).unwrap_or(usize::MAX));
    magasin.noter_ecriture(Changement::JournalIa, &contenu);
    let fichier = OpenOptions::new()
        .write(true)
        .open(chemin)
        .map_err(|e| ErreurMagasin::io("ouvrir", chemin, e))?;
    fichier
        .set_len(longueur)
        .and_then(|()| fichier.sync_data())
        .map_err(|e| ErreurMagasin::io("raccourcir", chemin, e))
}

/// Ce que voit la description d'une écriture journalisée par [`JournalIa::noter_pendant`] : les
/// éléments tels que stockés avant et après la transaction (une note protégée y est chiffrée).
#[derive(Debug, Clone, Copy)]
pub struct Transaction<'a> {
    avant: &'a [Item],
    apres: &'a [Item],
    entree_corbeille: Option<&'a str>,
}

impl<'a> Transaction<'a> {
    /// L'élément `id` avant la transaction.
    pub fn avant(&self, id: &str) -> Option<&'a Item> {
        self.avant.iter().find(|i| i.id == id)
    }

    /// L'élément `id` après la transaction.
    pub fn apres(&self, id: &str) -> Option<&'a Item> {
        self.apres.iter().find(|i| i.id == id)
    }

    /// L'élément `id` a-t-il changé (créé, supprimé ou modifié ; `openedAt` mis à part) ?
    pub fn modifie(&self, id: &str) -> bool {
        match (self.avant(id), self.apres(id)) {
            (Some(a), Some(b)) => !egaux(a, b),
            (None, None) => false,
            _ => true,
        }
    }

    /// L'élément créé par la transaction : le premier nouveau dont le parent n'est pas nouveau.
    pub fn cree(&self) -> Option<&'a Item> {
        let crees = self.crees();
        let ids: HashSet<&str> = crees.iter().map(|i| i.id.as_str()).collect();
        crees
            .into_iter()
            .find(|i| i.parent_id.as_deref().is_none_or(|p| !ids.contains(p)))
    }

    /// Les éléments créés par la transaction, dans l'ordre du fichier.
    pub fn crees(&self) -> Vec<&'a Item> {
        let anciens: HashSet<&str> = self.avant.iter().map(|i| i.id.as_str()).collect();
        self.apres
            .iter()
            .filter(|i| !anciens.contains(i.id.as_str()))
            .collect()
    }

    /// L'entrée de la corbeille créée par la transaction (suppression).
    pub fn entree_corbeille(&self) -> Option<&'a str> {
        self.entree_corbeille
    }
}

/// État partagé entre [`JournalIa::noter_pendant`] et sa suite.
#[derive(Debug, Default)]
struct EtatSuite {
    /// Lignes écrites, une par transaction réussie.
    lignes: Vec<Ligne>,
    /// Ligne de la transaction en cours (pas encore terminée) : longueur du journal avant elle,
    /// pour la retirer si la transaction échoue.
    en_cours: Option<u64>,
}

/// Ce qui reconnaît, dans une transaction, l'écriture à journaliser.
type Decrire = Box<dyn FnMut(&Transaction<'_>) -> Option<Ecriture>>;

/// La suite de transaction qui écrit la ligne du journal (D-041).
struct SuiteJournal {
    rotation: u64,
    decrire: Decrire,
    /// Pour une annulation : l'id de la ligne annulée, porté par la ligne écrite.
    annule: Option<String>,
    etat: Rc<RefCell<EtatSuite>>,
}

impl SuiteTransaction for SuiteJournal {
    fn avant_ecriture(
        &mut self,
        magasin: &Magasin,
        avant: &[Item],
        apres: &[Item],
        entree_corbeille: Option<&str>,
    ) -> Result<(), ErreurMagasin> {
        // Déjà écrite pour cette transaction (appel en avance de la corbeille).
        if self.etat.borrow().en_cours.is_some() {
            return Ok(());
        }
        let transaction = Transaction {
            avant,
            apres,
            entree_corbeille,
        };
        let Some(ecriture) = (self.decrire)(&transaction) else {
            return Ok(());
        };
        let mut ligne = ligne_de(ecriture, ChampsInconnus::new());
        ligne.annule.clone_from(&self.annule);
        let longueur_avant = ajouter_sous_verrou(magasin, self.rotation, &ligne)?;
        let mut etat = self.etat.borrow_mut();
        etat.lignes.push(ligne);
        etat.en_cours = Some(longueur_avant);
        Ok(())
    }

    /// FR-116 : chaque transaction repart sans ligne « en cours ». Une transaction interrompue
    /// est terminée en échec par `modifier` (sa ligne retirée) ; si elle ne l'a pas été, sa
    /// ligne n'empêche pas au moins la suivante d'être journalisée.
    fn debut(&mut self) {
        self.etat.borrow_mut().en_cours = None;
    }

    fn terminer(&mut self, magasin: &Magasin, reussie: bool) {
        let mut etat = self.etat.borrow_mut();
        let Some(longueur_avant) = etat.en_cours.take() else {
            return;
        };
        if reussie {
            return;
        }
        etat.lignes.pop();
        // Si le retrait échoue aussi, la ligne décrit une écriture qui n'a pas eu lieu :
        // l'annuler répondra « modifié depuis » sans rien toucher.
        let _ = tronquer(magasin, &magasin.emplacement().journal_ia(), longueur_avant);
    }
}

impl Operations<'_> {
    /// Annule l'écriture `id_ligne` du journal de l'IA et journalise l'annulation (rendue).
    ///
    /// - modification (`avant` et `apres`) : l'élément redevient `avant` ;
    /// - création (`apres` seul) : l'élément (et ce qu'il contient) part à la corbeille ;
    /// - suppression (`avant` seul) : l'entrée de corbeille est restaurée.
    ///
    /// Seulement si l'état actuel est l'« après » enregistré (FR-116) : l'élément toujours tel
    /// que `apres` (`openedAt` mis à part) ; pour une suppression, l'élément toujours **absent**
    /// et son entrée toujours dans la corbeille. Sinon [`ErreurJournal::ModifieDepuis`] et rien
    /// ne change : une ligne fantôme (écrite pour une écriture qui n'a pas eu lieu) ne restaure
    /// donc rien en double.
    ///
    /// Une seule transaction (FR-116) : la ligne d'annulation est écrite sous le même verrou que
    /// la remise en état, avant `36note.json` (et avant la corbeille quand elle change) ; si
    /// l'une ne peut pas s'écrire, rien n'est écrit. Une annulation s'annule de même.
    pub fn annuler(&self, id_ligne: &str) -> Result<Ligne, ErreurJournal> {
        let journal = JournalIa::new(self.magasin);
        let lignes = journal.toutes()?;
        let ligne = lignes.iter().find(|l| l.id == id_ligne).cloned().ok_or_else(|| {
            ErreurJournal::LigneIntrouvable {
                id: id_ligne.to_owned(),
            }
        })?;
        if lignes.iter().any(|l| l.annule.as_deref() == Some(id_ligne)) {
            return Err(ErreurJournal::DejaAnnulee {
                id: id_ligne.to_owned(),
            });
        }
        let modifie = || ErreurJournal::ModifieDepuis {
            id: id_ligne.to_owned(),
        };
        // Protégé ou supprimé pour de bon depuis : son texte n'est plus là pour être remis.
        if ligne.extra.contains_key(CONTENU_EFFACE) {
            return Err(modifie());
        }

        // La ligne d'annulation, reconnue dans la transaction qui remet l'état : son « avant »
        // est l'« après » enregistré, son « après » l'état réellement écrit.
        let decrire = {
            let resume = nettoyer(&format!("annulation : {}", ligne.resume), RESUME_MAX, "");
            let (avant_ligne, apres_ligne) = (ligne.avant.clone(), ligne.apres.clone());
            move |t: &Transaction<'_>| -> Option<Ecriture> {
                let ecriture = |cible: String, apres: Option<Item>, id_entree: Option<String>| Ecriture {
                    client: CLIENT_APPLICATION.to_owned(),
                    outil: OUTIL_ANNULER.to_owned(),
                    cible,
                    resume: resume.clone(),
                    avant: apres_ligne.clone(),
                    apres,
                    id_entree_corbeille: id_entree,
                };
                match (&avant_ligne, &apres_ligne) {
                    (Some(_), Some(apres)) => t
                        .modifie(&apres.id)
                        .then(|| ecriture(apres.id.clone(), t.apres(&apres.id).cloned(), None)),
                    (None, Some(apres)) => t
                        .modifie(&apres.id)
                        .then(|| ecriture(apres.id.clone(), None, t.entree_corbeille().map(str::to_owned))),
                    // L'élément visé : celui des restaurés dont le parent n'est pas restauré.
                    (Some(_), None) => {
                        let racine = t.cree()?;
                        Some(ecriture(racine.id.clone(), Some(racine.clone()), None))
                    }
                    (None, None) => None,
                }
            }
        };

        let remettre = || -> Result<(), ErreurJournal> {
            match (&ligne.avant, &ligne.apres) {
                (Some(avant), Some(apres)) => {
                    self.magasin.modifier(|base| {
                        let releve = Releve::de(base);
                        let existants: HashSet<String> = base.iter().map(|i| i.id.clone()).collect();
                        let actuel = base
                            .iter_mut()
                            .find(|i| i.id == apres.id)
                            .filter(|i| egaux(i, apres))
                            .ok_or_else(modifie)?;
                        let mut remis = avant.clone();
                        // Parent disparu entre-temps : à la racine plutôt qu'orphelin.
                        if remis.parent_id.as_ref().is_some_and(|p| !existants.contains(p)) {
                            remis.parent_id = None;
                        }
                        *actuel = remis;
                        // D-028 : l'état remis peut ne plus convenir (coffre créé, changé ou
                        // fermé depuis) ; réparé si le coffre est ouvert, refusé sinon.
                        coffres::faire_respecter(&releve, base, [apres.id.as_str()], self.trousseau)?;
                        Ok::<_, ErreurJournal>(())
                    })?;
                }
                (None, Some(apres)) => {
                    self.supprimer_si(&apres.id, Origine::Application, &|partants| {
                        partants.first().is_some_and(|actuel| egaux(actuel, apres))
                    })
                    .map_err(|e| match e {
                        ErreurCorbeille::Introuvable { .. } => modifie(),
                        autre => autre.into(),
                    })?
                    .ok_or_else(modifie)?;
                }
                (Some(avant), None) => {
                    let id_entree = ligne.id_entree_corbeille.as_deref().ok_or_else(modifie)?;
                    // FR-116 : l'« après » d'une suppression, c'est l'élément absent.
                    let absent = |base: &[Item]| !base.iter().any(|i| i.id == avant.id);
                    self.restaurer_si(id_entree, &absent)
                        .map_err(|e| match e {
                            ErreurCorbeille::EntreeIntrouvable { .. } => modifie(),
                            autre => autre.into(),
                        })?
                        .ok_or_else(modifie)?;
                }
                (None, None) => {
                    return Err(ErreurJournal::PasAnnulable {
                        id: id_ligne.to_owned(),
                    });
                }
            }
            Ok(())
        };

        let (resultat, ecrites) =
            journal.noter_pendant_avec(Box::new(decrire), Some(id_ligne.to_owned()), remettre);
        resultat?;
        // Rien n'a changé (restauration déjà faite par la corbeille) : rien n'est annulé ici.
        ecrites.into_iter().next().ok_or_else(modifie)
    }
}

/// Égalité de deux éléments tels que stockés, `openedAt` mis à part (ouvrir une note n'est pas
/// la modifier).
fn egaux(a: &Item, b: &Item) -> bool {
    let sans_ouverture = |item: &Item| {
        let mut valeur = serde_json::to_value(item).unwrap_or(Value::Null);
        if let Some(objet) = valeur.as_object_mut() {
            objet.remove("openedAt");
        }
        valeur
    };
    sans_ouverture(a) == sans_ouverture(b)
}

/// Une seule ligne, sans caractère de contrôle ni espaces répétés, `max` caractères au plus ;
/// `defaut` si rien ne reste.
fn nettoyer(brut: &str, max: usize, defaut: &str) -> String {
    let propre: String = brut
        .split(|c: char| c.is_whitespace() || c.is_control())
        .filter(|mot| !mot.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .filter(|c| !c.is_control())
        .take(max)
        .collect();
    let propre = propre.trim_end().to_owned();
    if propre.is_empty() {
        defaut.to_owned()
    } else {
        propre
    }
}

fn lire_brut(chemin: &Path) -> Result<Vec<u8>, ErreurMagasin> {
    match fs::read(chemin) {
        Ok(octets) => Ok(octets),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(ErreurMagasin::io("lire", chemin, e)),
    }
}

/// Archives `ia-journal-<date>.jsonl` à côté de `chemin`, les plus anciennes d'abord.
fn archives(chemin: &Path) -> Vec<PathBuf> {
    let Some(dossier) = chemin.parent() else {
        return Vec::new();
    };
    let mut trouvees: Vec<PathBuf> = fs::read_dir(dossier)
        .map(|entrees| {
            entrees
                .flatten()
                .filter(|e| {
                    let nom = e.file_name().to_string_lossy().into_owned();
                    nom.starts_with(PREFIXE_ARCHIVE) && nom.ends_with(SUFFIXE)
                })
                .map(|e| e.path())
                .collect()
        })
        .unwrap_or_default();
    trouvees.sort_by_key(|chemin| ordre_archive(chemin));
    trouvees
}

/// Clé de tri d'une archive : sa date, puis son rang (`…-2.jsonl` après `….jsonl`).
fn ordre_archive(chemin: &Path) -> (String, u32) {
    let nom = chemin
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let milieu = nom
        .strip_prefix(PREFIXE_ARCHIVE)
        .and_then(|n| n.strip_suffix(SUFFIXE))
        .unwrap_or(&nom);
    match milieu.rsplit_once('-') {
        Some((date, rang)) if date.contains('-') => (date.to_owned(), rang.parse().unwrap_or(u32::MAX)),
        _ => (milieu.to_owned(), 1),
    }
}

/// `AAAAMMJJ-HHMMSS` (UTC) : triable.
fn date_du_nom(ms: i64) -> String {
    let secondes = ms.div_euclid(1000);
    let (annee, mois, jour) = date_civile(secondes.div_euclid(86_400));
    let reste = secondes.rem_euclid(86_400);
    format!(
        "{annee:04}{mois:02}{jour:02}-{:02}{:02}{:02}",
        reste / 3600,
        (reste % 3600) / 60,
        reste % 60
    )
}

/// Range le journal en archive, puis efface les archives en trop (sous verrou).
fn archiver(chemin: &Path) -> Result<(), ErreurMagasin> {
    let dossier = chemin.parent().unwrap_or_else(|| Path::new("."));
    let date = date_du_nom(maintenant_ms());
    // Toujours après les archives existantes, même d'une seconde déjà prise (une archive
    // effacée ne rend pas son nom : il trierait avant les autres).
    let rang = archives(chemin)
        .iter()
        .map(|a| ordre_archive(a))
        .filter(|(d, _)| *d == date)
        .map(|(_, rang)| rang)
        .max();
    let nom = match rang {
        None => format!("{PREFIXE_ARCHIVE}{date}{SUFFIXE}"),
        Some(rang) => format!("{PREFIXE_ARCHIVE}{date}-{}{SUFFIXE}", rang.saturating_add(1)),
    };
    let archive = dossier.join(nom);
    // Un lecteur (surveillance, antivirus) peut tenir le fichier un instant.
    let mut essai = 0;
    loop {
        match fs::rename(chemin, &archive) {
            Ok(()) => break,
            Err(e) if essai < 10 && e.kind() != io::ErrorKind::NotFound => {
                essai += 1;
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(e) => return Err(ErreurMagasin::io("archiver", chemin, e)),
        }
    }
    let toutes = archives(chemin);
    let en_trop = toutes.len().saturating_sub(ARCHIVES_MAX);
    for vieille in &toutes[..en_trop] {
        // Une archive qui ne s'efface pas sera retentée à la prochaine rotation.
        let _ = fs::remove_file(vieille);
    }
    Ok(())
}
