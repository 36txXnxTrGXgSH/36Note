//! D-039 : les valeurs énumérées partagées sont figées à celles d'Android 1.26. Le PC n'en écrit
//! jamais d'autre : une valeur inconnue d'Android rendrait l'élément illisible sur le téléphone
//! (kotlinx.serialization refuse une valeur d'énumération inconnue).
//!
//! - Les variantes connues de `ItemType`, `BlockType` et `Alignement` ont exactement les noms
//!   d'Android 1.26 ; les `match` sans joker ci-dessous cassent la compilation si une variante
//!   est ajoutée, ce qui oblige à revoir D-039.
//! - Le code (hors tests) ne fabrique jamais une valeur `Inconnu` ni un alignement hors de
//!   l'ensemble : `Inconnu` ne sert qu'à réécrire tel quel ce qui a été lu.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs;
use std::path::{Path, PathBuf};

use note36_core::modele::{Alignement, BlockType, ItemType};

/// `enum class ItemType` d'Android 1.26 (`data/Models.kt`).
const ITEM_TYPE_ANDROID: [&str; 2] = ["FOLDER", "NOTE"];
/// `enum class BlockType` d'Android 1.26.
const BLOCK_TYPE_ANDROID: [&str; 5] = ["TEXT", "BULLET", "NUMBERED", "TABLE", "IMAGE"];
/// `enum class Alignement` d'Android 1.26 (absent = à gauche).
const ALIGNEMENT_ANDROID: [&str; 3] = ["CENTRE", "DROITE", "JUSTIFIE"];

/// Variantes connues ; sans joker : une variante ajoutée ne compile plus (D-039).
fn item_type_connu(t: &ItemType) -> bool {
    match t {
        ItemType::Folder | ItemType::Note => true,
        ItemType::Inconnu(_) => false,
    }
}

fn block_type_connu(t: &BlockType) -> bool {
    match t {
        BlockType::Text | BlockType::Bullet | BlockType::Numbered | BlockType::Table | BlockType::Image => {
            true
        }
        BlockType::Inconnu(_) => false,
    }
}

fn alignements() -> Vec<Alignement> {
    let tous = [Alignement::Centre, Alignement::Droite, Alignement::Justifie];
    for a in tous {
        match a {
            Alignement::Centre | Alignement::Droite | Alignement::Justifie => {}
        }
    }
    tous.to_vec()
}

#[test]
fn variantes_connues_egales_a_android_1_26() {
    let items = [ItemType::Folder, ItemType::Note];
    assert!(items.iter().all(item_type_connu));
    let noms: Vec<&str> = items.iter().map(ItemType::nom).collect();
    assert_eq!(noms, ITEM_TYPE_ANDROID);

    let blocs = [
        BlockType::Text,
        BlockType::Bullet,
        BlockType::Numbered,
        BlockType::Table,
        BlockType::Image,
    ];
    assert!(blocs.iter().all(block_type_connu));
    let noms: Vec<&str> = blocs.iter().map(BlockType::nom).collect();
    assert_eq!(noms, BLOCK_TYPE_ANDROID);

    let noms: Vec<&str> = alignements().into_iter().map(Alignement::nom).collect();
    assert_eq!(noms, ALIGNEMENT_ANDROID);
    // Tout autre alignement est lu « à gauche » : jamais réécrit sous une autre forme.
    assert_eq!(Alignement::depuis("GAUCHE"), None);
}

#[test]
fn chaque_nom_android_se_relit_en_variante_connue() {
    for nom in ITEM_TYPE_ANDROID {
        let t = ItemType::depuis_nom(nom);
        assert!(item_type_connu(&t), "{nom}");
        assert_eq!(t.nom(), nom);
    }
    for nom in BLOCK_TYPE_ANDROID {
        let t = BlockType::depuis_nom(nom);
        assert!(block_type_connu(&t), "{nom}");
        assert_eq!(t.nom(), nom);
    }
    for nom in ALIGNEMENT_ANDROID {
        assert_eq!(Alignement::depuis(nom).map(Alignement::nom), Some(nom));
    }
}

/// Fichiers `.rs` hors tests de `dossier`.
fn sources(dossier: &Path, sortie: &mut Vec<PathBuf>) {
    let Ok(entrees) = fs::read_dir(dossier) else {
        return;
    };
    for entree in entrees.flatten() {
        let chemin = entree.path();
        let nom = entree.file_name().to_string_lossy().into_owned();
        if chemin.is_dir() {
            if nom != "tests" && nom != "target" {
                sources(&chemin, sortie);
            }
        } else if nom.ends_with(".rs") && !nom.starts_with("tests") && nom != "faux_pont.rs" {
            sortie.push(chemin);
        }
    }
}

/// Texte d'un fichier sans son module de tests (`#[cfg(test)]` puis `mod`, en fin de fichier
/// par convention du dépôt).
fn hors_tests(texte: &str) -> &str {
    let mut debut = 0;
    while let Some(i) = texte[debut..].find("#[cfg(test)]") {
        let apres = texte[debut + i + "#[cfg(test)]".len()..].trim_start();
        if apres.starts_with("mod ") {
            return &texte[..debut + i];
        }
        debut += i + 1;
    }
    texte
}

#[test]
fn aucun_code_ne_fabrique_une_valeur_hors_de_l_ensemble_android() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_path_buf();
    let mut fichiers = Vec::new();
    for entree in fs::read_dir(&crates).unwrap().flatten() {
        sources(&entree.path().join("src"), &mut fichiers);
    }
    assert!(fichiers.len() > 50, "sources introuvables : {}", fichiers.len());
    let mut fautes = Vec::new();
    for fichier in &fichiers {
        // La macro qui lit un nom inconnu (pour le réécrire tel quel) est le seul producteur.
        if fichier.ends_with("enumerations.rs") {
            continue;
        }
        let texte = fs::read_to_string(fichier).unwrap();
        let code = hors_tests(&texte);
        for (n, ligne) in code.lines().enumerate() {
            let ligne = ligne.split("//").next().unwrap_or_default();
            for genre in ["ItemType::Inconnu(", "BlockType::Inconnu("] {
                if let Some(i) = ligne.find(genre) {
                    let argument = ligne[i + genre.len()..].trim_start();
                    // Un motif (`Inconnu(_)`, `Inconnu(nom)` dans un `match`) n'écrit rien ;
                    // une construction à partir d'un littéral ou d'un texte fabriqué, si.
                    if argument.starts_with('"')
                        || argument.starts_with("format!")
                        || argument.contains(".into()")
                    {
                        fautes.push(format!("{}:{} : {}", fichier.display(), n + 1, ligne.trim()));
                    }
                }
            }
            for motif in ["alignement: Some(\"", "alignement = Some(\""] {
                if let Some(i) = ligne.find(motif) {
                    let valeur: String = ligne[i + motif.len()..]
                        .chars()
                        .take_while(|c| *c != '"')
                        .collect();
                    if !ALIGNEMENT_ANDROID.contains(&valeur.as_str()) {
                        fautes.push(format!("{}:{} : {}", fichier.display(), n + 1, ligne.trim()));
                    }
                }
            }
        }
    }
    assert!(
        fautes.is_empty(),
        "valeurs hors d'Android 1.26 (D-039) :\n{}",
        fautes.join("\n")
    );
}
