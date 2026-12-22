//! Empreinte canonique d'un élément (FR-072) : SHA-256 de son JSON canonique, sans `openedAt`.
//!
//! La synchronisation décide par empreinte de contenu, jamais par date (cahier des charges, § 3).
//! Android calcule la même empreinte (D-005, FR-073) : la forme canonique est donc définie au
//! caractère près dans `docs/ARCHITECTURE.md` (section « Empreinte canonique ») et des vecteurs
//! communs sont dans `tests/vecteurs/rust/empreintes.json`.
//!
//! Résumé de la règle (inspirée de RFC 8785, sauf pour les nombres) :
//! - l'élément tel qu'écrit dans `36note.json` (tous les champs connus, valeurs par défaut
//!   comprises, plus les champs inconnus `extra`), **sans le champ `openedAt`** de l'élément ;
//! - clés d'objet triées par points de code Unicode, à tous les niveaux ; aucun espace ;
//! - chaînes : `"` et `\` échappés ; `\b \f \n \r \t` ; autres caractères < U+0020 en
//!   `\u00xx` (hexadécimal minuscule) ; tout le reste tel quel, en UTF-8 ;
//! - entiers en décimal ; `scale` et `largeurTelephone` des images (des `Float` Kotlin) — celle
//!   d'un bloc comme celles des cellules d'un tableau (`table.cellImages`, FR-141, D-064) — selon
//!   D-023 : valeur exacte arrondie (HALF_EVEN) à n = 1, 2… chiffres significatifs, premier n qui
//!   se relit en le même `f32`, sans exposant, sans zéro final ni point final ; tout autre nombre
//!   non entier (champs inconnus) de même, pour un `f64` ;
//! - empreinte : SHA-256 des octets UTF-8 de la forme canonique, en hexadécimal minuscule.
//!
//! Les octets des images ne comptent pas : `ImageRef.version` change à chaque rotation, et la clé
//! `ImageRef.key` change avec le contenu.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use serde_json::{Number, Value};
use sha2::{Digest, Sha256};

use crate::modele::{ImageRef, Item};

/// Champ de l'élément retiré de la forme canonique : il change à chaque ouverture de la note
/// sans en changer le contenu.
pub const CHAMP_IGNORE: &str = "openedAt";

/// Empreinte d'un élément : SHA-256 de [`forme_canonique`], en hexadécimal minuscule (64
/// caractères).
pub fn empreinte(item: &Item) -> String {
    empreinte_texte(&forme_canonique(item))
}

/// SHA-256 des octets UTF-8 de `texte`, en hexadécimal minuscule.
pub fn empreinte_texte(texte: &str) -> String {
    let condensat = Sha256::digest(texte.as_bytes());
    let mut hexa = String::with_capacity(64);
    for octet in condensat {
        // Écrire dans une `String` ne peut pas échouer.
        let _ = write!(hexa, "{octet:02x}");
    }
    hexa
}

/// Forme canonique d'un élément (voir le module).
pub fn forme_canonique(item: &Item) -> String {
    // La sérialisation d'un `Item` vers un `Value` ne peut pas échouer : toutes les clés de ses
    // tables sont des chaînes et aucun champ n'a de sérialisation faillible. Le cas est traité
    // quand même, sans panique : l'élément vaudrait alors `null`.
    let valeur = serde_json::to_value(item).unwrap_or(Value::Null);
    let mut arbre = Canon::depuis(&valeur);
    if let Canon::Objet(champs) = &mut arbre {
        champs.remove(CHAMP_IGNORE);
        if let Some(Canon::Liste(blocs)) = champs.get_mut("blocks") {
            for (bloc, original) in blocs.iter_mut().zip(&item.blocks) {
                let Canon::Objet(bloc) = bloc else {
                    continue;
                };
                if let Some(image) = &original.image
                    && let Some(Canon::Objet(champs)) = bloc.get_mut("image")
                {
                    corriger_flottants(champs, image);
                }
                // Images des cellules (D-064) : la même règle que l'image d'un bloc.
                if let Some(table) = &original.table
                    && let Some(Canon::Objet(table_canon)) = bloc.get_mut("table")
                    && let Some(Canon::Objet(cellules)) = table_canon.get_mut("cellImages")
                {
                    for (cle, images) in &table.cell_images {
                        if let Some(Canon::Liste(liste)) = cellules.get_mut(cle) {
                            for (canon, image) in liste.iter_mut().zip(images) {
                                if let Canon::Objet(champs) = canon {
                                    corriger_flottants(champs, image);
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    let mut sortie = String::new();
    arbre.ecrire(&mut sortie);
    sortie
}

/// Forme canonique d'une valeur JSON quelconque, avec la règle des nombres des champs inconnus
/// (`f64`). Sert à vérifier les vecteurs à champs inconnus, que l'`Item` d'Android ne garde pas.
pub fn forme_canonique_valeur(valeur: &Value) -> String {
    let mut sortie = String::new();
    Canon::depuis(valeur).ecrire(&mut sortie);
    sortie
}

/// Remplace `scale` et `largeurTelephone` d'un objet image (celle d'un bloc ou d'une cellule)
/// par l'écriture `f32`.
fn corriger_flottants(champs: &mut BTreeMap<String, Canon>, image: &ImageRef) {
    champs.insert("scale".into(), Canon::Litteral(ecrire_f32(image.scale)));
    champs.insert(
        "largeurTelephone".into(),
        Canon::Litteral(ecrire_f32(image.largeur_telephone)),
    );
}

/// Arbre JSON prêt à écrire : objets déjà triés (`BTreeMap<String, _>` trie par octets UTF-8,
/// c'est-à-dire par points de code), nombres déjà écrits.
enum Canon {
    /// `null`, `true`, `false` ou un nombre, déjà écrit.
    Litteral(String),
    Texte(String),
    Liste(Vec<Canon>),
    Objet(BTreeMap<String, Canon>),
}

impl Canon {
    fn depuis(valeur: &Value) -> Self {
        match valeur {
            Value::Null => Canon::Litteral("null".into()),
            Value::Bool(b) => Canon::Litteral(if *b { "true" } else { "false" }.into()),
            Value::Number(n) => Canon::Litteral(ecrire_nombre(n)),
            Value::String(s) => Canon::Texte(s.clone()),
            Value::Array(elements) => Canon::Liste(elements.iter().map(Canon::depuis).collect()),
            Value::Object(champs) => Canon::Objet(
                champs
                    .iter()
                    .map(|(cle, v)| (cle.clone(), Canon::depuis(v)))
                    .collect(),
            ),
        }
    }

    fn ecrire(&self, sortie: &mut String) {
        match self {
            Canon::Litteral(texte) => sortie.push_str(texte),
            Canon::Texte(texte) => ecrire_chaine(texte, sortie),
            Canon::Liste(elements) => {
                sortie.push('[');
                for (indice, element) in elements.iter().enumerate() {
                    if indice > 0 {
                        sortie.push(',');
                    }
                    element.ecrire(sortie);
                }
                sortie.push(']');
            }
            Canon::Objet(champs) => {
                sortie.push('{');
                for (indice, (cle, valeur)) in champs.iter().enumerate() {
                    if indice > 0 {
                        sortie.push(',');
                    }
                    ecrire_chaine(cle, sortie);
                    sortie.push(':');
                    valeur.ecrire(sortie);
                }
                sortie.push('}');
            }
        }
    }
}

/// Chaîne JSON canonique.
fn ecrire_chaine(texte: &str, sortie: &mut String) {
    sortie.push('"');
    for c in texte.chars() {
        match c {
            '"' => sortie.push_str("\\\""),
            '\\' => sortie.push_str("\\\\"),
            '\u{08}' => sortie.push_str("\\b"),
            '\u{0C}' => sortie.push_str("\\f"),
            '\n' => sortie.push_str("\\n"),
            '\r' => sortie.push_str("\\r"),
            '\t' => sortie.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(sortie, "\\u{:04x}", c as u32);
            }
            c => sortie.push(c),
        }
    }
    sortie.push('"');
}

/// Nombre JSON : entier en décimal ; sinon la règle des `f64` (voir [`ecrire_f64`]).
fn ecrire_nombre(nombre: &Number) -> String {
    if let Some(entier) = nombre.as_i64() {
        entier.to_string()
    } else if let Some(entier) = nombre.as_u64() {
        entier.to_string()
    } else {
        nombre.as_f64().map_or_else(|| "null".into(), ecrire_f64)
    }
}

/// Écriture canonique d'un `f32` (D-023) : pour n = 1 à 9, la valeur binaire **exacte** arrondie à
/// n chiffres significatifs au plus proche, égalité au pair (HALF_EVEN) ; on retient le premier n
/// dont l'écriture se relit en le même `f32`. Résultat en notation positionnelle, sans exposant,
/// sans zéro final ni point final ; `-0` s'écrit `0` ; une valeur non finie (impossible en JSON)
/// s'écrit `null`.
///
/// On ne s'en remet pas à `Display` (« une » plus courte écriture) : à longueur minimale,
/// plusieurs suites se relisent souvent en la même valeur, et Android doit retrouver la même au
/// caractère près. L'arrondi de la valeur exacte désigne une seule suite pour chaque n.
pub fn ecrire_f32(valeur: f32) -> String {
    if !valeur.is_finite() {
        return "null".into();
    }
    if valeur == 0.0 {
        return "0".into();
    }
    for chiffres in 1..=9 {
        // `{:.Ne}` arrondit la valeur exacte au plus proche, égalité au pair.
        let ecrit = format!("{valeur:.*e}", chiffres - 1);
        if ecrit.parse::<f32>() == Ok(valeur) {
            return positionnelle(&ecrit);
        }
    }
    // 9 chiffres suffisent toujours pour un f32 ; filet de sécurité seulement.
    positionnelle(&format!("{valeur:.8e}"))
}

/// Comme [`ecrire_f32`], pour un `f64` (n de 1 à 17).
pub fn ecrire_f64(valeur: f64) -> String {
    if !valeur.is_finite() {
        return "null".into();
    }
    if valeur == 0.0 {
        return "0".into();
    }
    for chiffres in 1..=17 {
        let ecrit = format!("{valeur:.*e}", chiffres - 1);
        if ecrit.parse::<f64>() == Ok(valeur) {
            return positionnelle(&ecrit);
        }
    }
    positionnelle(&format!("{valeur:.16e}"))
}

/// `-d.ddde-x` (sortie de `{:e}`) en notation positionnelle sans zéro inutile.
fn positionnelle(scientifique: &str) -> String {
    let (mantisse, exposant) = scientifique.split_once('e').unwrap_or((scientifique, "0"));
    let exposant: i64 = exposant.parse().unwrap_or(0);
    let (signe, mantisse) = match mantisse.strip_prefix('-') {
        Some(reste) => ("-", reste),
        None => ("", mantisse),
    };
    let chiffres: String = mantisse.chars().filter(char::is_ascii_digit).collect();
    let chiffres = chiffres.trim_end_matches('0');
    if chiffres.is_empty() {
        return "0".into();
    }
    // Valeur = 0.chiffres × 10^(exposant + 1).
    let point = exposant + 1;
    let longueur = chiffres.len() as i64;
    let mut sortie = String::from(signe);
    if point <= 0 {
        sortie.push_str("0.");
        sortie.extend(std::iter::repeat_n('0', point.unsigned_abs() as usize));
        sortie.push_str(chiffres);
    } else if point >= longueur {
        sortie.push_str(chiffres);
        sortie.extend(std::iter::repeat_n('0', (point - longueur) as usize));
    } else {
        let (entiere, fraction) = chiffres.split_at(point as usize);
        sortie.push_str(entiere);
        sortie.push('.');
        sortie.push_str(fraction);
    }
    sortie
}

#[cfg(test)]
mod tests;
