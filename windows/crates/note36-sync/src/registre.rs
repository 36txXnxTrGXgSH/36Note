//! Sources et registre de synchronisation (FR-076) : ce que le PC sait de chaque source au
//! dernier accord.
//!
//! ```text
//! <données>/sync/sources.json              liste des sources [{id, type, nom, adresse|chemin, portee}]
//! <données>/sync/<source>/registre.json    {format, elements: {id: {empreinte, accordLe}}, enRoute}
//! <données>/sync/<source>/base/<id>.json   l'Item tel qu'au dernier accord (chiffré s'il est protégé)
//! ```
//!
//! - L'**empreinte** (FR-072) de chaque élément au dernier accord dit, à la synchro suivante, de
//!   quel côté il a changé (FR-077) ; la **base** est l'ancêtre commun de la fusion paragraphe
//!   par paragraphe (FR-078).
//! - [`enregistrer_accord`] n'est appelé qu'**après** une synchro entièrement réussie. Le point
//!   de validation est l'écriture atomique de `registre.json`, faite en dernier : interrompue
//!   avant, la synchro laisse l'ancien registre intact. Les bases sont écrites avant lui (chacune
//!   atomiquement) ; une base qui ne correspond plus au registre (synchro interrompue entre les
//!   deux) n'est jamais servie : [`lire_base`] vérifie son empreinte et rend `None`, la fusion se
//!   fait alors sans ancêtre commun (conflit montré), jamais sur une base fausse.
//! - Avant d'envoyer, [`noter_en_route`] note les versions qui partent : si la synchro est coupée
//!   avant l'accord, la suivante ([`reprendre_en_route`]) reconnaît de l'autre côté ce qui vient de
//!   ce PC, au lieu d'y voir le changement d'un autre.
//! - Ce qui vient d'arriver est accordé avant l'envoi ([`accorder_recus`]) : une coupure n'y change rien.
//! - Tout se fait sous le verrou commun du magasin ; les identifiants servent de noms de fichiers
//!   ([`crate::mode_fichier::identifiant_valide`]).
//! - Portée : toute la base (D-006) ; le champ `portee` est gardé pour l'avenir.
//! - [`retirer_source`] efface `sync/<source>/` puis retire la source de la liste.

#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use note36_core::empreinte::empreinte;
use note36_core::magasin::{ErreurMagasin, Magasin, ecrire_atomique, maintenant_ms};
use note36_core::modele::Item;

use crate::mode_fichier::identifiant_valide;

/// Nom de la liste des sources, dans le dossier `sync/` des données.
pub const FICHIER_SOURCES: &str = "sources.json";
/// Nom du registre, dans le dossier de la source.
pub const FICHIER_REGISTRE: &str = "registre.json";
/// Sous-dossier des bases, dans le dossier de la source.
pub const DOSSIER_BASES: &str = "base";
/// Le téléphone, par le pont (FR-081).
pub const TYPE_TELEPHONE: &str = "telephone";
/// Un dossier partagé (mode fichier, FR-079).
pub const TYPE_DOSSIER: &str = "dossier";
/// Toute la base (D-006), seule portée actuelle.
pub const PORTEE_BASE: &str = "base";
/// Version du format du registre.
pub const FORMAT_REGISTRE: i64 = 1;

/// Erreurs du registre. Aucune ne cite un contenu de note.
#[derive(Debug, thiserror::Error)]
pub enum ErreurRegistre {
    #[error(transparent)]
    Magasin(#[from] ErreurMagasin),

    #[error("impossible de {action} « {} » : {source}", chemin.display())]
    Io {
        action: &'static str,
        chemin: PathBuf,
        #[source]
        source: io::Error,
    },

    /// `sources.json` ou un registre ne se lit pas : rien n'est écrit par-dessus.
    #[error("fichier de synchronisation illisible : « {} »", .0.display())]
    Illisible(PathBuf),

    #[error("identifiant invalide pour la synchronisation : {0:?}")]
    IdentifiantInvalide(String),

    /// D-032 : la base ne reçoit que la forme stockée ; un élément protégé en clair est refusé.
    #[error("élément protégé {0:?} en clair : registre non modifié")]
    FormeEnClair(String),

    #[error("type de source inconnu : {0:?}")]
    TypeInconnu(String),

    #[error("source de synchronisation inconnue : {0}")]
    SourceInconnue(String),

    #[error("source de synchronisation déjà déclarée : {0}")]
    SourceExistante(String),

    #[error("mise en JSON impossible")]
    Serialisation,
}

pub type Resultat<T> = Result<T, ErreurRegistre>;

fn io<'a>(action: &'static str, chemin: &'a Path) -> impl FnOnce(io::Error) -> ErreurRegistre + 'a {
    move |source| ErreurRegistre::Io {
        action,
        chemin: chemin.to_path_buf(),
        source,
    }
}

fn portee_par_defaut() -> String {
    PORTEE_BASE.to_owned()
}

fn format_par_defaut() -> i64 {
    FORMAT_REGISTRE
}

/// Une source de synchronisation déclarée (FR-085 l'ajoute depuis l'interface).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Source {
    /// UUID, qui sert aussi de nom au dossier `sync/<id>/`.
    pub id: String,
    /// [`TYPE_TELEPHONE`] ou [`TYPE_DOSSIER`].
    #[serde(rename = "type")]
    pub genre: String,
    /// Nom affiché (« Téléphone · câble USB », « OneDrive »).
    pub nom: String,
    /// Téléphone : `hôte:port` du pont.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub adresse: Option<String>,
    /// Dossier : chemin du dossier partagé.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chemin: Option<String>,
    #[serde(default = "portee_par_defaut")]
    pub portee: String,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Source {
    /// Nouvelle source d'identifiant neuf, portée « toute la base ».
    pub fn nouvelle(genre: &str, nom: impl Into<String>) -> Self {
        Self {
            id: note36_core::modele::nouvel_id(),
            genre: genre.to_owned(),
            nom: nom.into(),
            adresse: None,
            chemin: None,
            portee: portee_par_defaut(),
            extra: Map::new(),
        }
    }
}

/// Ce qui était convenu pour un élément au dernier accord.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Accord {
    /// Empreinte (FR-072) de l'élément tel qu'il était des deux côtés.
    pub empreinte: String,
    /// Date (epoch ms) à laquelle les deux côtés sont tombés d'accord sur cette empreinte.
    pub accord_le: i64,
    /// Empreintes des accords d'avant, du plus ancien au plus récent ([`ACCORDS_D_AVANT`] au plus) :
    /// un manifeste du dossier partagé qui en cite une ne connaît pas encore le changement suivant.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub avant: Vec<String>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Nombre d'accords passés dont l'empreinte est gardée, par élément.
const ACCORDS_D_AVANT: usize = 8;

/// `sync/<source>/registre.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Registre {
    #[serde(default = "format_par_defaut")]
    pub format: i64,
    #[serde(default)]
    pub elements: BTreeMap<String, Accord>,
    /// Identifiant de l'appareil de l'autre côté lors de l'accord (téléphone, D-037) : s'il
    /// change (réinstallation, autre téléphone), ce registre ne vaut plus pour lui.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub appareil: Option<String>,
    /// Empreintes envoyées ou reçues par une synchro dont l'accord n'est pas encore noté.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub en_route: BTreeMap<String, BTreeSet<String>>,
    /// Notes de l'autre côté qu'un mot de passe ouvert ici n'a pas pu lire.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub illisibles: BTreeMap<String, Illisible>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Version `empreinte` d'une note, que n'ouvre pas le verrou (sel `sel`) de son `dossier` : écrite sur
/// un PC avec l'ancien mot de passe, pendant qu'il changeait sur un autre.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Illisible {
    pub empreinte: String,
    pub dossier: String,
    pub sel: String,
}

impl Default for Registre {
    fn default() -> Self {
        Self {
            format: FORMAT_REGISTRE,
            elements: BTreeMap::new(),
            appareil: None,
            en_route: BTreeMap::new(),
            illisibles: BTreeMap::new(),
            extra: Map::new(),
        }
    }
}

fn verifier_identifiant(id: &str) -> Resultat<()> {
    if identifiant_valide(id) {
        Ok(())
    } else {
        Err(ErreurRegistre::IdentifiantInvalide(id.to_owned()))
    }
}

fn chemin_sources(magasin: &Magasin) -> PathBuf {
    magasin.emplacement().sync().join(FICHIER_SOURCES)
}

fn dossier_source(magasin: &Magasin, source: &str) -> Resultat<PathBuf> {
    verifier_identifiant(source)?;
    Ok(magasin.emplacement().sync().join(source))
}

fn chemin_base(dossier: &Path, id: &str) -> Resultat<PathBuf> {
    verifier_identifiant(id)?;
    Ok(dossier.join(DOSSIER_BASES).join(format!("{id}.json")))
}

/// Lit un JSON ; `None` si le fichier n'existe pas, [`ErreurRegistre::Illisible`] s'il ne se
/// décode pas.
fn lire_json<T: serde::de::DeserializeOwned>(chemin: &Path) -> Resultat<Option<T>> {
    let octets = match fs::read(chemin) {
        Ok(octets) => octets,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(io("lire", chemin)(e)),
    };
    let octets = octets.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&octets);
    serde_json::from_slice(octets)
        .map(Some)
        .map_err(|_| ErreurRegistre::Illisible(chemin.to_path_buf()))
}

fn ecrire_json<T: Serialize>(chemin: &Path, valeur: &T) -> Resultat<()> {
    if let Some(dossier) = chemin.parent() {
        fs::create_dir_all(dossier).map_err(io("créer le dossier", dossier))?;
    }
    let octets = serde_json::to_vec_pretty(valeur).map_err(|_| ErreurRegistre::Serialisation)?;
    ecrire_atomique(chemin, &octets)?;
    Ok(())
}

fn lire_sources_sans_verrou(magasin: &Magasin) -> Resultat<Vec<Source>> {
    Ok(lire_json(&chemin_sources(magasin))?.unwrap_or_default())
}

fn lire_registre_sans_verrou(dossier: &Path) -> Resultat<Registre> {
    Ok(lire_json(&dossier.join(FICHIER_REGISTRE))?.unwrap_or_default())
}

/// Nom du fichier qui garde l'identifiant de ce PC auprès des sources, dans `sync/`.
pub const FICHIER_APPAREIL: &str = "appareil.json";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Appareil {
    id: String,
    #[serde(flatten)]
    extra: Map<String, Value>,
}

/// Identifiant stable de ce PC (de ce dossier de données) auprès des sources : nom de ses
/// fichiers dans un dossier partagé (`appareils/<id>.36e`, `suppressions/<id>.36e`). Créé au
/// premier appel (`sync/appareil.json`).
pub fn identifiant_appareil(magasin: &Magasin) -> Resultat<String> {
    let chemin = magasin.emplacement().sync().join(FICHIER_APPAREIL);
    let _garde = magasin.verrouiller()?;
    if let Some(appareil) = lire_json::<Appareil>(&chemin)? {
        verifier_identifiant(&appareil.id)?;
        return Ok(appareil.id);
    }
    let appareil = Appareil {
        id: note36_core::modele::nouvel_id(),
        extra: Map::new(),
    };
    ecrire_json(&chemin, &appareil)?;
    Ok(appareil.id)
}

/// Réglages de la synchronisation, partagés par les sources (`sync/reglages.json`).
pub const FICHIER_REGLAGES: &str = "reglages.json";

/// Intervalle de la synchronisation en tâche de fond, en minutes.
pub const INTERVALLE_PAR_DEFAUT: u32 = 5;

fn intervalle_par_defaut() -> u32 {
    INTERVALLE_PAR_DEFAUT
}

/// Réglages mémorisés de la synchronisation (FR-084, FR-085, FR-109).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ReglagesSynchro {
    /// « Copier sans demander ce qui n'a changé que d'un côté ».
    pub copier_sans_demander: bool,
    /// Dernière synchronisation réussie, par source (epoch ms).
    pub dernieres: BTreeMap<String, i64>,
    /// Synchronisation en tâche de fond toutes les N minutes (0 : seulement au lancement et à
    /// la demande) ; 5 par défaut (FR-109).
    #[serde(default = "intervalle_par_defaut")]
    pub intervalle_minutes: u32,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Default for ReglagesSynchro {
    fn default() -> Self {
        Self {
            copier_sans_demander: false,
            dernieres: BTreeMap::new(),
            intervalle_minutes: INTERVALLE_PAR_DEFAUT,
            extra: Map::new(),
        }
    }
}

/// Réglages de la synchronisation (valeurs par défaut s'il n'y en a pas encore).
pub fn lire_reglages(magasin: &Magasin) -> Resultat<ReglagesSynchro> {
    let _garde = magasin.verrouiller()?;
    Ok(lire_json(&magasin.emplacement().sync().join(FICHIER_REGLAGES))?.unwrap_or_default())
}

/// Modifie les réglages sous le verrou (lecture, changement, écriture atomique).
pub fn modifier_reglages(
    magasin: &Magasin,
    changer: impl FnOnce(&mut ReglagesSynchro),
) -> Resultat<ReglagesSynchro> {
    let chemin = magasin.emplacement().sync().join(FICHIER_REGLAGES);
    let _garde = magasin.verrouiller()?;
    let mut reglages: ReglagesSynchro = lire_json(&chemin)?.unwrap_or_default();
    changer(&mut reglages);
    ecrire_json(&chemin, &reglages)?;
    Ok(reglages)
}

/// Inscrit l'identifiant de l'appareil de l'autre côté dans le registre de la source (D-037),
/// après un accord.
pub fn enregistrer_appareil(magasin: &Magasin, source: &str, appareil: &str) -> Resultat<()> {
    let dossier = dossier_source(magasin, source)?;
    let _garde = magasin.verrouiller()?;
    let mut registre = lire_registre_sans_verrou(&dossier)?;
    if registre.appareil.as_deref() == Some(appareil) {
        return Ok(());
    }
    registre.appareil = Some(appareil.to_owned());
    ecrire_json(&dossier.join(FICHIER_REGISTRE), &registre)
}

/// Sources déclarées, dans l'ordre de déclaration.
pub fn lire_sources(magasin: &Magasin) -> Resultat<Vec<Source>> {
    let _garde = magasin.verrouiller()?;
    lire_sources_sans_verrou(magasin)
}

/// Déclare une source. Identifiant et type vérifiés ; un identifiant déjà pris est refusé.
pub fn ajouter_source(magasin: &Magasin, source: Source) -> Resultat<()> {
    verifier_identifiant(&source.id)?;
    if source.genre != TYPE_TELEPHONE && source.genre != TYPE_DOSSIER {
        return Err(ErreurRegistre::TypeInconnu(source.genre));
    }
    let _garde = magasin.verrouiller()?;
    let mut sources = lire_sources_sans_verrou(magasin)?;
    if sources.iter().any(|s| s.id == source.id) {
        return Err(ErreurRegistre::SourceExistante(source.id));
    }
    sources.push(source);
    ecrire_json(&chemin_sources(magasin), &sources)
}

/// Renomme une source (revue de FR-128) : seul son nom change dans la liste ; adresse, chemin,
/// champs inconnus, registre (appareil compris) et secrets restent tels quels. Le nom est rangé
/// tel quel : l'interface le nettoie et le borne. `false` si elle n'est pas déclarée.
pub fn renommer_source(magasin: &Magasin, id: &str, nom: &str) -> Resultat<bool> {
    verifier_identifiant(id)?;
    let _garde = magasin.verrouiller()?;
    let mut sources = lire_sources_sans_verrou(magasin)?;
    let Some(source) = sources.iter_mut().find(|s| s.id == id) else {
        return Ok(false);
    };
    if source.nom == nom {
        return Ok(true);
    }
    source.nom = nom.to_owned();
    ecrire_json(&chemin_sources(magasin), &sources)?;
    Ok(true)
}

/// Retire une source : son dossier `sync/<source>/` (registre et bases) est effacé, puis elle
/// quitte la liste. `false` si elle n'était pas déclarée (le dossier éventuel est effacé quand
/// même). Si l'effacement échoue, la source reste déclarée : on peut réessayer.
pub fn retirer_source(magasin: &Magasin, id: &str) -> Resultat<bool> {
    let dossier = dossier_source(magasin, id)?;
    let _garde = magasin.verrouiller()?;
    match fs::remove_dir_all(&dossier) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(io("effacer", &dossier)(e)),
    }
    let mut sources = lire_sources_sans_verrou(magasin)?;
    let avant = sources.len();
    sources.retain(|s| s.id != id);
    if sources.len() == avant {
        return Ok(false);
    }
    ecrire_json(&chemin_sources(magasin), &sources)?;
    Ok(true)
}

/// Registre de la source (vide avant la première synchro réussie).
pub fn lire_registre(magasin: &Magasin, source: &str) -> Resultat<Registre> {
    let dossier = dossier_source(magasin, source)?;
    let _garde = magasin.verrouiller()?;
    lire_registre_sans_verrou(&dossier)
}

/// Base de l'élément `id` au dernier accord avec la source, ou `None` : pas d'accord, base
/// absente, ou base qui ne correspond pas au registre (identifiant ou empreinte différents —
/// synchro interrompue entre l'écriture des bases et celle du registre).
pub fn lire_base(magasin: &Magasin, source: &str, id: &str) -> Resultat<Option<Item>> {
    let dossier = dossier_source(magasin, source)?;
    let chemin = chemin_base(&dossier, id)?;
    let _garde = magasin.verrouiller()?;
    let Some(accord) = lire_registre_sans_verrou(&dossier)?.elements.remove(id) else {
        return Ok(None);
    };
    let base = match lire_json::<Item>(&chemin) {
        Ok(base) => base,
        // Une base abîmée n'empêche pas la synchro : elle se fait sans ancêtre commun.
        Err(ErreurRegistre::Illisible(_)) => None,
        Err(e) => return Err(e),
    };
    Ok(base.filter(|item| item.id == id && empreinte(item) == accord.empreinte))
}

/// [`lire_base`] pour plusieurs éléments, en une seule lecture du registre ; ceux sans base
/// utilisable sont omis.
pub fn lire_bases(
    magasin: &Magasin,
    source: &str,
    ids: &BTreeSet<String>,
) -> Resultat<BTreeMap<String, Item>> {
    let dossier = dossier_source(magasin, source)?;
    let _garde = magasin.verrouiller()?;
    let registre = lire_registre_sans_verrou(&dossier)?;
    let mut bases = BTreeMap::new();
    for id in ids {
        let Some(accord) = registre.elements.get(id) else {
            continue;
        };
        let base = match lire_json::<Item>(&chemin_base(&dossier, id)?) {
            Ok(base) => base,
            Err(ErreurRegistre::Illisible(_)) => None,
            Err(e) => return Err(e),
        };
        if let Some(base) = base.filter(|item| &item.id == id && empreinte(item) == accord.empreinte) {
            bases.insert(id.clone(), base);
        }
    }
    Ok(bases)
}

/// Enregistre l'accord atteint avec la source, **après** une synchro entièrement réussie.
///
/// `accordes` est l'état convenu complet : chaque élément tel qu'il est maintenant des deux
/// côtés (forme stockée, chiffrée s'il est protégé). Le registre est remplacé : un élément
/// absent de `accordes` le quitte, avec sa base. `accordLe` garde sa date si l'empreinte n'a pas
/// changé, sinon prend `maintenant`.
///
/// Ordre : bases (chacune atomique), puis `registre.json` (atomique, point de validation), puis
/// ménage des bases devenues inutiles. Interrompu avant le registre, l'ancien registre reste.
pub fn enregistrer_accord(
    magasin: &Magasin,
    source: &str,
    accordes: &[Item],
    maintenant: i64,
) -> Resultat<()> {
    enregistrer_accord_partiel(magasin, source, accordes, &BTreeSet::new(), maintenant)
}

fn accord_suivant(precedent: Option<&Accord>, valeur: &str, maintenant: i64) -> Accord {
    if let Some(precedent) = precedent.filter(|p| p.empreinte == valeur) {
        return precedent.clone();
    }
    let mut avant = precedent.map_or_else(Vec::new, |p| {
        let passes = p.avant.iter().chain([&p.empreinte]);
        passes.filter(|e| *e != valeur).cloned().collect()
    });
    avant.drain(..avant.len().saturating_sub(ACCORDS_D_AVANT));
    Accord {
        empreinte: valeur.to_owned(),
        accord_le: maintenant,
        avant,
        extra: Map::new(),
    }
}

/// Note les versions (identifiant, empreinte) que l'autre côté va recevoir, ou vient de donner.
/// À appeler avant d'envoyer ; [`enregistrer_accord_partiel`] les oublie.
pub fn noter_en_route(
    magasin: &Magasin,
    source: &str,
    versions: impl IntoIterator<Item = (String, String)>,
) -> Resultat<()> {
    let dossier = dossier_source(magasin, source)?;
    let _garde = magasin.verrouiller()?;
    let mut registre = lire_registre_sans_verrou(&dossier)?;
    let mut nouvelle = false;
    for (id, empreinte) in versions {
        nouvelle |= registre.en_route.entry(id).or_default().insert(empreinte);
    }
    if nouvelle {
        ecrire_json(&dossier.join(FICHIER_REGISTRE), &registre)?;
    }
    Ok(())
}

/// Accords des éléments `recus`, écrits ici tels que l'autre côté (`appareil`) les a : les deux côtés
/// ont cette version, même si la synchro est coupée ensuite. Sans cela, l'autre côté revenu à la
/// version d'avant (mot de passe mis, puis retiré) passerait pour inchangé, et le PC la lui rendrait.
pub fn accorder_recus(
    magasin: &Magasin,
    source: &str,
    appareil: Option<&str>,
    recus: &[&Item],
    maintenant: i64,
) -> Resultat<()> {
    if recus.is_empty() {
        return Ok(());
    }
    let dossier = dossier_source(magasin, source)?;
    let _garde = magasin.verrouiller()?;
    let mut registre = lire_registre_sans_verrou(&dossier)?;
    for item in recus {
        let valeur = empreinte(item);
        ecrire_base(&chemin_base(&dossier, &item.id)?, item, &valeur)?;
        let accord = accord_suivant(registre.elements.get(&item.id), &valeur, maintenant);
        registre.elements.insert(item.id.clone(), accord);
    }
    // Ces accords ne valent que pour lui (D-037).
    registre.appareil = appareil.map(str::to_owned).or(registre.appareil);
    ecrire_json(&dossier.join(FICHIER_REGISTRE), &registre)
}

/// Une base déjà juste n'est pas réécrite ; une note protégée n'y va jamais en clair.
fn ecrire_base(chemin: &Path, item: &Item, valeur: &str) -> Resultat<()> {
    if item.lock_owner_id.is_some() && !item.blocks.is_empty() {
        return Err(ErreurRegistre::FormeEnClair(item.id.clone()));
    }
    match lire_json::<Item>(chemin) {
        Ok(Some(base)) if base.id == item.id && empreinte(&base) == valeur => Ok(()),
        _ => ecrire_json(chemin, item),
    }
}

/// Remplace les notes de l'autre côté connues pour illisibles ([`Registre::illisibles`]).
pub fn noter_illisibles(
    magasin: &Magasin,
    source: &str,
    illisibles: BTreeMap<String, Illisible>,
) -> Resultat<()> {
    let dossier = dossier_source(magasin, source)?;
    let _garde = magasin.verrouiller()?;
    let mut registre = lire_registre_sans_verrou(&dossier)?;
    if registre.illisibles != illisibles {
        registre.illisibles = illisibles;
        ecrire_json(&dossier.join(FICHIER_REGISTRE), &registre)?;
    }
    Ok(())
}

/// Registre de la source, après une synchro peut-être coupée : une version notée en route et
/// présente de l'autre côté (`la_bas`, ses empreintes) est un accord, ce PC l'avait aussi. Elle
/// reste notée jusqu'au prochain enregistrement : ses images, elles, ont pu ne pas partir.
pub fn reprendre_en_route(
    magasin: &Magasin,
    source: &str,
    la_bas: &BTreeMap<String, String>,
) -> Resultat<Registre> {
    let dossier = dossier_source(magasin, source)?;
    let _garde = magasin.verrouiller()?;
    let mut registre = lire_registre_sans_verrou(&dossier)?;
    let arrivees: Vec<(String, String)> = (registre.en_route.iter())
        .filter_map(|(id, versions)| Some((id, la_bas.get(id).filter(|e| versions.contains(*e))?)))
        .filter(|(id, e)| registre.elements.get(*id).is_none_or(|a| &a.empreinte != *e))
        .map(|(id, empreinte)| (id.clone(), empreinte.clone()))
        .collect();
    if arrivees.is_empty() {
        return Ok(registre);
    }
    for (id, empreinte) in arrivees {
        let accord = accord_suivant(registre.elements.get(&id), &empreinte, maintenant_ms());
        registre.elements.insert(id, accord);
    }
    ecrire_json(&dossier.join(FICHIER_REGISTRE), &registre)?;
    Ok(registre)
}

/// [`enregistrer_accord`], en gardant tels quels l'accord et la base des éléments `conserves`
/// (conflits laissés à l'utilisateur, changements à passer en revue) : leur ancêtre commun
/// reste celui du dernier accord. Un identifiant à la fois accordé et conservé est accordé.
pub fn enregistrer_accord_partiel(
    magasin: &Magasin,
    source: &str,
    accordes: &[Item],
    conserves: &BTreeSet<String>,
    maintenant: i64,
) -> Resultat<()> {
    let dossier = dossier_source(magasin, source)?;
    let mut chemins = BTreeMap::new();
    for item in accordes {
        if item.lock_owner_id.is_some() && !item.blocks.is_empty() {
            return Err(ErreurRegistre::FormeEnClair(item.id.clone()));
        }
        chemins.insert(item.id.as_str(), (chemin_base(&dossier, &item.id)?, item));
    }
    let _garde = magasin.verrouiller()?;
    if !lire_sources_sans_verrou(magasin)?.iter().any(|s| s.id == source) {
        return Err(ErreurRegistre::SourceInconnue(source.to_owned()));
    }
    let ancien = lire_registre_sans_verrou(&dossier)?;

    let mut nouveau = Registre {
        appareil: ancien.appareil.clone(),
        en_route: ancien.en_route.clone(),
        illisibles: ancien.illisibles.clone(),
        extra: ancien.extra.clone(),
        ..Registre::default()
    };
    (nouveau.en_route).retain(|id, _| conserves.contains(id) && !chemins.contains_key(id.as_str()));
    for (id, (chemin, item)) in &chemins {
        let valeur = empreinte(item);
        let accord = accord_suivant(ancien.elements.get(*id), &valeur, maintenant);
        ecrire_base(chemin, item, &valeur)?;
        nouveau.elements.insert((*id).to_owned(), accord);
    }
    for id in conserves {
        if let Some(precedent) = ancien.elements.get(id) {
            nouveau
                .elements
                .entry(id.clone())
                .or_insert_with(|| precedent.clone());
        }
    }
    ecrire_json(&dossier.join(FICHIER_REGISTRE), &nouveau)?;

    // Ménage, après validation : un échec ici ne remet pas l'accord en cause.
    let gardes: BTreeSet<String> = nouveau.elements.keys().map(|id| format!("{id}.json")).collect();
    if let Ok(entrees) = fs::read_dir(dossier.join(DOSSIER_BASES)) {
        for entree in entrees.flatten() {
            let nom = entree.file_name().to_string_lossy().into_owned();
            if nom.ends_with(".json") && !gardes.contains(&nom) {
                let _ = fs::remove_file(entree.path());
            }
        }
    }
    Ok(())
}
