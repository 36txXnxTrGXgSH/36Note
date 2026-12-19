//! Magasin : le seul point d'écriture des données (docs/ARCHITECTURE.md, « Règles »).
//!
//! - [`Emplacement`] : où vivent les fichiers (`%APPDATA%\36Note` par défaut, ou le dossier
//!   du repère `emplacement.json`, D-051 : [`Emplacement::resoudre`]).
//! - [`Presence`] / [`exclusivite`] : quels processus utilisent le dossier (changement de
//!   dossier, FR-124).
//! - [`charger`] / [`enregistrer`] : `36note.json` avec copie de secours, écriture atomique.
//! - [`ecrire_atomique`] : la même écriture pour tous les autres fichiers.
//! - [`Magasin`] : verrou entre processus (`36note.lock`) et transactions ; **toute écriture
//!   des données passe par [`Magasin::modifier`]**.
//! - [`FichierJson`] : `Magasin::lire_fichier` / `Magasin::modifier_fichier` pour les petits
//!   fichiers JSON du PC (`meta-pc.json`, `config.json`), sous le même verrou.
//! - [`Magasin::surveiller`] : changements faits par un autre processus (FR-009).

mod base;
mod donnees;
mod emplacement;
mod fichier_json;
mod fichiers;
mod presence;
mod repere;
mod surveillance;
mod verrou;

#[cfg(test)]
mod tests;

use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub use base::{ATTENTE_VERROU, Magasin};
pub(crate) use base::{SuiteTransaction, avec_suite};
pub use donnees::{Chargement, Lecture, charger, enregistrer};
pub use emplacement::{Emplacement, FICHIER_DONNEES, VARIABLE_DONNEES};
pub use fichier_json::{Avertissement, FichierJson, Lu};
pub(crate) use fichiers::avec_reprises;
pub use fichiers::{AGE_TEMPORAIRE_ORPHELIN, REPRISES_MS, ecrire_atomique, maintenant_ms};
pub use presence::{Exclusivite, FICHIER_PRESENCE, Presence, exclusivite};
pub use repere::{
    Alerte, FICHIER_REPERE, NOM_DOSSIER_PAR_DEFAUT, Origine, Resolution, SUFFIXE_REPERE_EN_COURS,
    SUFFIXE_RETOUR, avec_suffixe, cle_de_comparaison, ecrire_repere, lire_repere, meme_dossier,
    retirer_repere,
};
pub use surveillance::{Changement, Surveillance};
pub use verrou::Garde;

/// Erreurs du magasin.
#[derive(Debug, thiserror::Error)]
pub enum ErreurMagasin {
    /// Ni `NOTE36_DONNEES` ni `APPDATA` : impossible de situer les données.
    #[error(
        "la variable d'environnement APPDATA est absente : impossible de situer le dossier des \
         données (la variable NOTE36_DONNEES permet de l'indiquer)"
    )]
    AppDataAbsente,

    /// Opération sur un fichier refusée par le système.
    #[error("impossible de {action} « {} » : {source}", chemin.display())]
    Io {
        action: &'static str,
        chemin: PathBuf,
        #[source]
        source: io::Error,
    },

    /// `36note.json` et sa copie de secours sont illisibles ; ils ont été gardés dans `copies`.
    #[error("les données sont illisibles ; copies gardées : {}", liste_chemins(.copies))]
    DonneesIllisibles { copies: Vec<PathBuf> },

    /// Un autre programme (ou fil) tient le verrou des données depuis trop longtemps.
    #[error(
        "les données sont occupées par un autre programme depuis plus de {} s ; réessayer",
        attente.as_secs_f32()
    )]
    Occupe { attente: Duration },

    /// Un changement du dossier des notes est en cours (D-051) : un autre processus tient
    /// l'exclusivité du dossier.
    #[error("36Note est en train de changer de dossier des notes ; réessayer dans un instant")]
    ChangementEnCours,

    /// Le repère désigne un dossier introuvable ou ne se lit pas (D-051) : rien n'est écrit.
    #[error("{0}")]
    DossierDesNotes(Alerte),

    /// Les données n'ont pas pu être mises en JSON.
    #[error("mise en JSON impossible : {0}")]
    Serialisation(#[source] serde_json::Error),
}

impl ErreurMagasin {
    pub(crate) fn io(action: &'static str, chemin: &Path, source: io::Error) -> Self {
        Self::Io {
            action,
            chemin: chemin.to_path_buf(),
            source,
        }
    }
}

fn liste_chemins(chemins: &[PathBuf]) -> String {
    chemins
        .iter()
        .map(|c| format!("« {} »", c.display()))
        .collect::<Vec<_>>()
        .join(", ")
}
