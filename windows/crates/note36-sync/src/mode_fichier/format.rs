//! Contenu des fichiers du dossier de synchronisation (FR-079). Tous gardent les champs qu'ils
//! ne connaissent pas (`extra`) : une version future peut en ajouter sans que celle-ci les perde.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// Version du format du dossier.
pub const FORMAT: i64 = 1;

/// En-tête en clair `36note-sync.json` : de quoi dériver la clé et vérifier la phrase.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnTete {
    pub format: i64,
    /// Sel PBKDF2, base64 de 16 octets.
    pub sel: String,
    pub iterations: u32,
    /// Chiffré de [`super::JETON_CONTROLE_SYNC`].
    pub check: String,
    /// Création du dossier (epoch ms).
    pub cree_le: i64,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Un avis de suppression : tel élément a été supprimé sur cet appareil à telle date.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AvisSuppression {
    pub id: String,
    /// Date de la suppression (epoch ms).
    pub supprime_le: i64,
    /// Version supprimée. Absente des avis d'avant la 0.1.8.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub empreinte: Option<String>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl AvisSuppression {
    pub fn nouveau(id: impl Into<String>, supprime_le: i64) -> Self {
        Self {
            id: id.into(),
            supprime_le,
            empreinte: None,
            extra: Map::new(),
        }
    }
}

fn format_par_defaut() -> i64 {
    FORMAT
}

/// `suppressions/<appareil>.36e` : avis de suppression publiés par un appareil.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AvisDeSuppression {
    #[serde(default = "format_par_defaut")]
    pub format: i64,
    /// Appareil qui a publié ces avis, inscrit à l'écriture et vérifié à la lecture (FR-076,
    /// remarque de revue de FR-101) ; vide dans les fichiers plus anciens.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub appareil: String,
    #[serde(default)]
    pub avis: Vec<AvisSuppression>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// `appareils/<appareil>.36e` : registre d'un appareil.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RegistreAppareil {
    #[serde(default = "format_par_defaut")]
    pub format: i64,
    /// Appareil de ce registre, inscrit à l'écriture et vérifié à la lecture (FR-076, remarque
    /// de revue de FR-101) ; vide dans les fichiers plus anciens.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub appareil: String,
    /// Nom lisible de l'appareil (« PC du salon »).
    pub nom: String,
    /// Dernière synchronisation réussie de cet appareil avec le dossier (epoch ms).
    pub derniere_synchro: i64,
    /// Empreintes (FR-072) des éléments tels que cet appareil les a vus à sa dernière synchro,
    /// par identifiant.
    pub empreintes: BTreeMap<String, String>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Default for AvisDeSuppression {
    fn default() -> Self {
        Self {
            format: FORMAT,
            appareil: String::new(),
            avis: Vec::new(),
            extra: Map::new(),
        }
    }
}

impl Default for RegistreAppareil {
    fn default() -> Self {
        Self {
            format: FORMAT,
            appareil: String::new(),
            nom: String::new(),
            derniere_synchro: 0,
            empreintes: BTreeMap::new(),
            extra: Map::new(),
        }
    }
}

/// `manifeste.36e` : liste complète des éléments du dossier (D-032). Écrit « en cours »
/// (`precedent` présent) avant toute écriture d'une synchro, puis final.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ManifesteDossier {
    #[serde(default = "format_par_defaut")]
    pub format: i64,
    /// Appareil qui l'a écrit.
    pub appareil: String,
    pub ecrit_le: i64,
    /// Nombre d'éléments et empreinte de la liste (`synchro::empreinte_liste`).
    pub nombre: usize,
    pub empreinte_liste: String,
    /// Empreinte de chaque élément, par identifiant (état visé).
    pub elements: BTreeMap<String, String>,
    /// Synchro en cours : la liste d'avant ses écritures. Absent une fois la synchro finie.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub precedent: Option<BTreeMap<String, String>>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Default for ManifesteDossier {
    fn default() -> Self {
        Self {
            format: FORMAT,
            appareil: String::new(),
            ecrit_le: 0,
            nombre: 0,
            empreinte_liste: String::new(),
            elements: BTreeMap::new(),
            precedent: None,
            extra: Map::new(),
        }
    }
}
