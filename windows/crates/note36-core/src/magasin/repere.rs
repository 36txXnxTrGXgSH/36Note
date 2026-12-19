//! Dossier des notes choisi par l'utilisateur (D-051, FR-124) : le **repère**
//! `%APPDATA%\36Note\emplacement.json` (`{"dossier": "<chemin absolu>"}`) et la règle qui dit
//! où sont les données.
//!
//! Ordre (D-051) : `NOTE36_DONNEES` (essais), puis le repère, puis `%APPDATA%\36Note`.
//!
//! - Un repère **illisible**, ou qui désigne un dossier **introuvable** (disque débranché,
//!   lettre de lecteur changée…), donne le dossier par défaut **avec une alerte** : l'appelant
//!   la montre (l'application demande quoi faire, le connecteur IA refuse d'écrire). Rien n'est
//!   jamais créé à la place du dossier introuvable.
//! - Changement interrompu (voir `crate::deplacement`) : quand `%APPDATA%\36Note` manque et
//!   qu'il reste `36Note.repere` (repère prêt) ou `36Note.retour` (copie vérifiée des notes),
//!   le changement est achevé ici par un simple renommage, avant toute lecture.
//! - Les fonctions prennent les valeurs des variables en paramètres : les essais simulent
//!   `APPDATA` sans jamais toucher à la vraie variable.

use std::ffi::OsString;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::ErreurMagasin;
use super::emplacement::{Emplacement, VARIABLE_DONNEES};
use super::fichiers::{creer_dossier, ecrire_atomique};

/// Nom du repère, dans `%APPDATA%\36Note`.
pub const FICHIER_REPERE: &str = "emplacement.json";
/// Nom du dossier des données par défaut, dans `%APPDATA%`.
pub const NOM_DOSSIER_PAR_DEFAUT: &str = "36Note";
/// Suffixe du dossier qui porte le nouveau repère pendant un changement (`36Note.repere`).
pub const SUFFIXE_REPERE_EN_COURS: &str = ".repere";
/// Suffixe de la copie vérifiée des notes qui revient au dossier par défaut (`36Note.retour`).
pub const SUFFIXE_RETOUR: &str = ".retour";

/// Contenu du repère.
#[derive(Debug, Serialize, Deserialize)]
struct Repere {
    dossier: String,
}

/// D'où vient le dossier des données.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origine {
    /// `NOTE36_DONNEES` (essais, installation portable) : le repère est ignoré.
    Variable,
    /// Le repère `emplacement.json`.
    Repere,
    /// `%APPDATA%\36Note`.
    ParDefaut,
}

/// Le repère n'a pas pu être suivi : le dossier par défaut est utilisé à sa place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Alerte {
    /// Le fichier repère ne se lit pas (contenu abîmé, chemin relatif, accès refusé…).
    RepereIllisible { repere: PathBuf, raison: String },
    /// Le dossier désigné par le repère n'existe pas (ou n'est pas un dossier).
    DossierIntrouvable { dossier: PathBuf },
}

impl fmt::Display for Alerte {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::RepereIllisible { repere, raison } => write!(
                f,
                "le fichier qui indique le dossier des notes (« {} ») est illisible : {raison}",
                repere.display()
            ),
            Self::DossierIntrouvable { dossier } => write!(
                f,
                "le dossier des notes « {} » est introuvable (disque débranché, lettre de lecteur \
                 changée ou dossier renommé ?) ; rien n'a été créé à sa place",
                dossier.display()
            ),
        }
    }
}

/// Résultat de la règle : le dossier des données, son origine, et l'alerte éventuelle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resolution {
    pub emplacement: Emplacement,
    pub origine: Origine,
    pub alerte: Option<Alerte>,
    /// `%APPDATA%\36Note` (`None` si `APPDATA` est absente) : là où vit le repère.
    pub dossier_par_defaut: Option<PathBuf>,
}

/// Valeur d'une variable, une valeur vide comptant comme absente.
fn renseignee(valeur: Option<OsString>) -> Option<OsString> {
    valeur.filter(|v| !v.is_empty())
}

impl Emplacement {
    /// La règle complète de D-051 sur les vraies variables d'environnement (application,
    /// connecteur IA). Les essais appellent [`Emplacement::resoudre`] avec des valeurs simulées.
    pub fn resolution_par_defaut() -> Result<Resolution, ErreurMagasin> {
        Self::resoudre(std::env::var_os(VARIABLE_DONNEES), std::env::var_os("APPDATA"))
    }

    /// Règle de D-051 à partir des valeurs de `NOTE36_DONNEES` et de `APPDATA`.
    pub fn resoudre(
        note36_donnees: Option<OsString>,
        appdata: Option<OsString>,
    ) -> Result<Resolution, ErreurMagasin> {
        let dossier_par_defaut = renseignee(appdata).map(|a| PathBuf::from(a).join(NOM_DOSSIER_PAR_DEFAUT));
        if let Some(dossier) = renseignee(note36_donnees) {
            return Ok(Resolution {
                emplacement: Self::dans(dossier),
                origine: Origine::Variable,
                alerte: None,
                dossier_par_defaut,
            });
        }
        let Some(defaut) = dossier_par_defaut else {
            return Err(ErreurMagasin::AppDataAbsente);
        };
        let (donnees_par_defaut, fichier_repere) = achever_changement_interrompu(&defaut);
        let par_defaut = |alerte| Resolution {
            emplacement: Self::dans(&donnees_par_defaut),
            origine: Origine::ParDefaut,
            alerte,
            dossier_par_defaut: Some(defaut.clone()),
        };
        Ok(match lire_repere(&fichier_repere) {
            Ok(None) => par_defaut(None),
            Ok(Some(dossier)) if meme_dossier(&dossier, &defaut) => par_defaut(None),
            Ok(Some(dossier)) => match fs::metadata(&dossier) {
                Ok(m) if m.is_dir() => Resolution {
                    emplacement: Self::dans(dossier),
                    origine: Origine::Repere,
                    alerte: None,
                    dossier_par_defaut: Some(defaut.clone()),
                },
                _ => par_defaut(Some(Alerte::DossierIntrouvable { dossier })),
            },
            Err(raison) => par_defaut(Some(Alerte::RepereIllisible {
                repere: fichier_repere,
                raison,
            })),
        })
    }
}

/// Achève un changement de dossier interrompu entre deux renommages (voir
/// `crate::deplacement::Bascule`). Rend le dossier des données par défaut et le chemin du
/// repère à lire : normalement `defaut` et `defaut\emplacement.json` ; si le renommage
/// d'achèvement échoue, le dossier de transition lui-même (lu tel quel, rien n'est perdu).
fn achever_changement_interrompu(defaut: &Path) -> (PathBuf, PathBuf) {
    let repere = defaut.join(FICHIER_REPERE);
    if defaut.exists() {
        return (defaut.to_path_buf(), repere);
    }
    let en_cours = avec_suffixe(defaut, SUFFIXE_REPERE_EN_COURS);
    if en_cours.join(FICHIER_REPERE).is_file() {
        if fs::rename(&en_cours, defaut).is_ok() || defaut.exists() {
            return (defaut.to_path_buf(), repere);
        }
        return (defaut.to_path_buf(), en_cours.join(FICHIER_REPERE));
    }
    let retour = avec_suffixe(defaut, SUFFIXE_RETOUR);
    if retour.is_dir() {
        if fs::rename(&retour, defaut).is_ok() || defaut.exists() {
            return (defaut.to_path_buf(), repere);
        }
        return (retour.clone(), retour.join(FICHIER_REPERE));
    }
    (defaut.to_path_buf(), repere)
}

/// `dossier` suivi de `suffixe` dans son nom (`…\36Note` → `…\36Note.retour`).
pub fn avec_suffixe(dossier: &Path, suffixe: &str) -> PathBuf {
    let mut nom = dossier.file_name().map(OsString::from).unwrap_or_default();
    nom.push(suffixe);
    dossier.with_file_name(nom)
}

/// Lit le repère : `Ok(None)` s'il n'existe pas ; `Err(raison)` s'il ne se lit pas ou ne donne
/// pas un chemin absolu.
pub fn lire_repere(fichier: &Path) -> Result<Option<PathBuf>, String> {
    let octets = match fs::read(fichier) {
        Ok(o) => o,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.to_string()),
    };
    let octets = super::fichiers::sans_bom(&octets);
    let repere: Repere = serde_json::from_slice(octets)
        .map_err(|_| "contenu JSON attendu : {\"dossier\": \"…\"}".to_owned())?;
    let dossier = PathBuf::from(repere.dossier.trim());
    if dossier.as_os_str().is_empty() {
        return Err("aucun dossier indiqué".to_owned());
    }
    if !dossier.is_absolute() {
        return Err(format!("« {} » n'est pas un chemin complet", dossier.display()));
    }
    Ok(Some(dossier))
}

/// Écrit (atomiquement) le repère `defaut\emplacement.json` vers `dossier`, en créant `defaut`
/// au besoin.
pub fn ecrire_repere(defaut: &Path, dossier: &Path) -> Result<(), ErreurMagasin> {
    creer_dossier(defaut)?;
    let repere = Repere {
        dossier: dossier.to_string_lossy().into_owned(),
    };
    let octets = serde_json::to_vec_pretty(&repere).map_err(ErreurMagasin::Serialisation)?;
    ecrire_atomique(&defaut.join(FICHIER_REPERE), &octets)
}

/// Retire le repère de `defaut` (absent : rien à faire).
pub fn retirer_repere(defaut: &Path) -> Result<(), ErreurMagasin> {
    let fichier = defaut.join(FICHIER_REPERE);
    match fs::remove_file(&fichier) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(ErreurMagasin::io("retirer", &fichier, e)),
    }
}

/// Deux chemins désignent-ils le même dossier ? Comparaison des formes canoniques quand elles
/// existent, sinon des chemins eux-mêmes, sans tenir compte de la casse (Windows).
pub fn meme_dossier(a: &Path, b: &Path) -> bool {
    cle_de_comparaison(a) == cle_de_comparaison(b)
}

/// Chemin canonique (s'il existe) en minuscules, sans le préfixe `\\?\`, sans `\` final.
pub fn cle_de_comparaison(chemin: &Path) -> String {
    let complet = fs::canonicalize(chemin).unwrap_or_else(|_| chemin.to_path_buf());
    let texte = complet.to_string_lossy().to_lowercase();
    let texte = texte.strip_prefix(r"\\?\unc\").map_or_else(
        || texte.strip_prefix(r"\\?\").unwrap_or(&texte).to_owned(),
        |reste| format!(r"\\{reste}"),
    );
    texte.trim_end_matches(['\\', '/']).replace('/', "\\")
}
