//! Où vivent les données : `%APPDATA%\36Note` par défaut (cahier des charges, § 2), ou le
//! dossier choisi par l'utilisateur (repère, D-051 : voir `repere.rs`).

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use super::ErreurMagasin;
use super::fichiers::creer_dossier;

/// Variable d'environnement qui remplace le dossier des données (essais, installation portable).
pub const VARIABLE_DONNEES: &str = "NOTE36_DONNEES";

/// Nom du fichier principal, identique à Android.
pub const FICHIER_DONNEES: &str = "36note.json";

/// Dossier des données de 36Note et chemins de ses fichiers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Emplacement {
    racine: PathBuf,
}

impl Emplacement {
    /// Règle de D-051 : `%NOTE36_DONNEES%` s'il est renseigné, sinon le dossier du repère
    /// `%APPDATA%\36Note\emplacement.json`, sinon `%APPDATA%\36Note`. Un repère illisible ou
    /// vers un dossier introuvable donne `%APPDATA%\36Note` : pour l'alerte à montrer, voir
    /// [`Emplacement::resolution_par_defaut`].
    pub fn par_defaut() -> Result<Self, ErreurMagasin> {
        Self::resolution_par_defaut().map(|r| r.emplacement)
    }

    /// Règle de [`Emplacement::par_defaut`], à partir des valeurs des deux variables (une valeur
    /// vide compte comme absente).
    pub fn depuis_variables(
        note36_donnees: Option<OsString>,
        appdata: Option<OsString>,
    ) -> Result<Self, ErreurMagasin> {
        Self::resoudre(note36_donnees, appdata).map(|r| r.emplacement)
    }

    /// Données rangées dans `dossier` (les tests utilisent un dossier temporaire).
    pub fn dans(dossier: impl Into<PathBuf>) -> Self {
        Self {
            racine: dossier.into(),
        }
    }

    /// Dossier des données.
    pub fn racine(&self) -> &Path {
        &self.racine
    }

    /// `36note.json` : un `Note36Document` (D-015).
    pub fn donnees(&self) -> PathBuf {
        self.racine.join(FICHIER_DONNEES)
    }

    /// `36note.json.bak` : l'avant-dernière version écrite.
    pub fn secours(&self) -> PathBuf {
        self.racine.join(format!("{FICHIER_DONNEES}.bak"))
    }

    /// `36note.lock` : verrou entre processus (jamais posé sur le fichier de données).
    pub fn verrou(&self) -> PathBuf {
        self.racine.join("36note.lock")
    }

    /// `36note.presence` : présence des processus qui utilisent ce dossier (verrou partagé tenu
    /// tant qu'ils tournent ; un changement de dossier demande l'exclusivité, D-051).
    pub fn presence(&self) -> PathBuf {
        self.racine.join(super::presence::FICHIER_PRESENCE)
    }

    /// `images\` : un fichier `<id>.img` par image, chiffré.
    pub fn images(&self) -> PathBuf {
        self.racine.join("images")
    }

    /// `sync\` : état de la synchronisation.
    pub fn sync(&self) -> PathBuf {
        self.racine.join("sync")
    }

    /// `meta-pc.json` : ce qu'Android ne sait pas représenter.
    pub fn meta_pc(&self) -> PathBuf {
        self.racine.join("meta-pc.json")
    }

    /// `config.json` : réglages du PC.
    pub fn config(&self) -> PathBuf {
        self.racine.join("config.json")
    }

    /// `corbeille.json`.
    pub fn corbeille(&self) -> PathBuf {
        self.racine.join("corbeille.json")
    }

    /// `ia-journal.jsonl` : écritures du connecteur IA.
    pub fn journal_ia(&self) -> PathBuf {
        self.racine.join("ia-journal.jsonl")
    }

    /// Crée au besoin le dossier des données, `images\` et `sync\`.
    pub fn preparer(&self) -> Result<(), ErreurMagasin> {
        creer_dossier(&self.images())?;
        creer_dossier(&self.sync())
    }
}
