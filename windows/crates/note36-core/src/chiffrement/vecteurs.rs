//! Lecture des vecteurs croisés (`tests/vecteurs/`), pour les tests de la crate.
//!
//! ⚠️ Les fichiers sont toujours **analysés** en JSON, jamais comparés octet pour octet : git
//! peut les extraire avec des fins de ligne CRLF.

use std::path::PathBuf;

use serde::de::DeserializeOwned;
use serde_json::Value;

use super::depuis_base64;

/// Dossier `tests/vecteurs/<origine>/` du dépôt (`android` ou `rust`).
pub fn dossier(origine: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/vecteurs")
        .join(origine)
}

/// Un fichier de vecteurs, analysé. Le fichier doit exister : les vecteurs sont versionnés.
pub fn lire(origine: &str, nom: &str) -> Value {
    let chemin = dossier(origine).join(nom);
    let texte = std::fs::read_to_string(&chemin)
        .unwrap_or_else(|e| panic!("vecteur {} illisible : {e}", chemin.display()));
    let vecteur: Value = serde_json::from_str(texte.trim_start_matches('\u{feff}'))
        .unwrap_or_else(|e| panic!("vecteur {} : JSON invalide : {e}", chemin.display()));
    assert_eq!(vecteur["format"], 1, "format du vecteur {}", chemin.display());
    vecteur
}

/// Champ texte obligatoire.
pub fn texte<'a>(valeur: &'a Value, champ: &str) -> &'a str {
    valeur[champ]
        .as_str()
        .unwrap_or_else(|| panic!("champ texte « {champ} » absent"))
}

/// Champ base64 obligatoire, décodé.
pub fn octets(valeur: &Value, champ: &str) -> Vec<u8> {
    depuis_base64(texte(valeur, champ)).unwrap_or_else(|e| panic!("champ « {champ} » : {e}"))
}

/// Champ JSON écrit en texte (`…Texte`), analysé.
pub fn json_du_texte(valeur: &Value, champ: &str) -> Value {
    serde_json::from_str(texte(valeur, champ)).unwrap_or_else(|e| panic!("champ « {champ} » : {e}"))
}

/// Convertit une valeur en structure du modèle.
pub fn en<T: DeserializeOwned>(valeur: &Value) -> T {
    serde_json::from_value(valeur.clone()).unwrap_or_else(|e| panic!("structure illisible : {e}"))
}
