//! Tests de l'export Markdown : vecteurs produits par Android (FR-002) et variante enrichie.
//! Données inventées.

use std::collections::HashMap;
use std::path::PathBuf;

use serde_json::Value;

use super::*;
use crate::dates::Fuseau;
use crate::modele::{Block, BlockType, ImageRef, Item, ItemType, StyleSpan, TableData};

fn vecteur(nom: &str) -> Option<Value> {
    let chemin = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/vecteurs/android")
        .join(nom);
    let texte = std::fs::read_to_string(chemin).ok()?;
    Some(serde_json::from_str(texte.trim_start_matches('\u{feff}')).unwrap())
}

/// Éléments de `document.json` et blocs en clair de la note chiffrée.
/// Blocs en clair des notes chiffrées, par identifiant.
type BlocsEnClair = HashMap<String, Vec<Block>>;

fn document_android() -> Option<(Vec<Item>, BlocsEnClair)> {
    let document = vecteur("document.json")?;
    let items: Vec<Item> = serde_json::from_value(document["note36"]["items"].clone()).unwrap();
    let en_clair: BlocsEnClair = serde_json::from_value(document["blocsEnClair"].clone()).unwrap();
    Some((items, en_clair))
}

#[test]
fn notes_identiques_a_android() {
    let (Some(markdown), Some((items, en_clair))) = (vecteur("markdown.json"), document_android()) else {
        eprintln!("vecteurs Android absents (FR-002) : test sauté");
        return;
    };
    assert_eq!(markdown["fuseau"], "Europe/Paris");
    let notes = markdown["notes"].as_array().unwrap();
    assert!(!notes.is_empty());
    for attendu in notes {
        let id = attendu["id"].as_str().unwrap();
        let item = items.iter().find(|i| i.id == id).unwrap();
        let blocs = en_clair.get(id).cloned().unwrap_or_else(|| item.blocks.clone());
        let obtenu = note_vers_markdown(item, &blocs, Fuseau::EuropeCentrale);
        assert_eq!(obtenu, attendu["markdown"].as_str().unwrap(), "note {id}");
    }
}

#[test]
fn dossiers_identiques_a_android() {
    let (Some(markdown), Some((items, en_clair))) = (vecteur("markdown.json"), document_android()) else {
        eprintln!("vecteurs Android absents (FR-002) : test sauté");
        return;
    };
    let dossiers = markdown["dossiers"].as_array().unwrap();
    assert!(!dossiers.is_empty());
    for attendu in dossiers {
        let id = attendu["id"].as_str().unwrap();
        let dossier = items.iter().find(|i| i.id == id).unwrap();
        let verrouille = dossier_vers_markdown(dossier, &items, |note| {
            if note.encrypted.is_some() {
                None
            } else {
                Some(note.blocks.clone())
            }
        });
        assert_eq!(
            verrouille,
            attendu["markdownVerrouille"].as_str().unwrap(),
            "dossier {id} fermé"
        );
        let ouvert = dossier_vers_markdown(dossier, &items, |note| {
            Some(
                en_clair
                    .get(&note.id)
                    .cloned()
                    .unwrap_or_else(|| note.blocks.clone()),
            )
        });
        assert_eq!(
            ouvert,
            attendu["markdownDeverrouille"].as_str().unwrap(),
            "dossier {id} ouvert"
        );
    }
}

fn bloc(genre: BlockType, texte: &str) -> Block {
    Block {
        genre,
        text: texte.into(),
        ..Block::default()
    }
}

#[test]
fn chaque_type_de_bloc() {
    let tableau = TableData {
        rows: vec![vec!["Nom".into(), "a|b".into()], vec!["".into(), "  ".into()]],
        ..TableData::default()
    };
    let image = Block {
        image: Some(ImageRef::nouvelle("i", "k")),
        ..bloc(BlockType::Image, "  ")
    };
    let blocs = vec![
        bloc(BlockType::Text, "Bonjour"),
        bloc(BlockType::Bullet, "un\ndeux"),
        bloc(BlockType::Numbered, "premier\nsecond"),
        bloc(BlockType::Numbered, "repart"),
        Block {
            table: Some(tableau),
            ..bloc(BlockType::Table, "")
        },
        Block {
            table: None,
            ..bloc(BlockType::Table, "")
        },
        image,
        bloc(BlockType::Image, " Plan "),
        bloc(BlockType::Text, "fin   \n\n"),
    ];
    assert_eq!(
        blocs_vers_markdown(&blocs),
        "Bonjour\n\n- un\n- deux\n\n1. premier\n2. second\n\n1. repart\n\n| Nom | a\\|b |\n| --- | --- |\n\
         |   |   |\n\n*(image : Image)*\n\n*(image : Plan)*\n\nfin\n"
    );
    assert_eq!(blocs_vers_markdown(&[]), "\n");
}

#[test]
fn en_tete_de_note() {
    let note = Item {
        updated_at: 1_752_570_000_000,
        ..Item::default()
    };
    let md = note_vers_markdown(&note, &[bloc(BlockType::Text, "Corps")], Fuseau::EuropeCentrale);
    assert_eq!(md, "# Note sans titre\n\n_36Note — 15/07/2025 11:00_\n\nCorps\n");
    let md = note_vers_markdown(
        &Item {
            title: "Hiver".into(),
            updated_at: 1_736_946_000_000,
            ..note
        },
        &[],
        Fuseau::Utc,
    );
    assert_eq!(md, "# Hiver\n\n_36Note — 15/01/2025 13:00_\n\n\n");
}

#[test]
fn dossier_tri_niveaux_et_cycle() {
    let dossier = |id: &str, parent: &str, titre: &str| Item {
        id: id.into(),
        parent_id: Some(parent.into()),
        genre: ItemType::Folder,
        title: titre.into(),
        ..Item::default()
    };
    let note = |id: &str, parent: &str, titre: &str| Item {
        id: id.into(),
        parent_id: Some(parent.into()),
        title: titre.into(),
        blocks: vec![bloc(BlockType::Text, "x")],
        ..Item::default()
    };
    let racine = Item {
        id: "r".into(),
        genre: ItemType::Folder,
        title: " ".into(),
        ..Item::default()
    };
    let mut items = vec![
        racine.clone(),
        note("n1", "r", "zèbre"),
        note("n2", "r", "Abricot"),
        dossier("d1", "r", "Vrac"),
    ];
    // Six niveaux de dossiers imbriqués : les titres plafonnent à « ###### ».
    let mut parent = "d1".to_owned();
    for niveau in 0..6 {
        let id = format!("p{niveau}");
        items.push(dossier(&id, &parent, &format!("Niveau {niveau}")));
        parent = id;
    }
    items.push(note("profonde", &parent, ""));
    // Cycle bricolé : ne boucle pas.
    items.push(dossier("c1", "c2", "C1"));
    items.push(dossier("c2", "c1", "C2"));

    let md = dossier_vers_markdown(&racine, &items, |n| Some(n.blocks.clone()));
    let titres: Vec<&str> = md.lines().filter(|l| l.starts_with('#')).collect();
    assert_eq!(
        titres,
        [
            "# Dossier",
            "## 📁 Vrac",
            "### 📁 Niveau 0",
            "#### 📁 Niveau 1",
            "##### 📁 Niveau 2",
            "###### 📁 Niveau 3",
            "###### 📁 Niveau 4",
            "###### 📁 Niveau 5",
            "###### Sans titre",
            "## Abricot",
            "## zèbre",
        ]
    );
    let cycle = items.iter().find(|i| i.id == "c1").unwrap();
    let md = dossier_vers_markdown(cycle, &items, |_| None);
    assert_eq!(
        md, "# C1\n\n## 📁 C2\n\n### 📁 C1\n",
        "C1 nommé une fois de plus, sans être reparcouru"
    );
}

fn portion(start: i32, end: i32, regler: impl FnOnce(&mut StyleSpan)) -> StyleSpan {
    let mut p = StyleSpan::nouvelle(start, end);
    regler(&mut p);
    p
}

#[test]
fn enrichi_gras_italique_barre() {
    let texte = "Un mot gras et 😀 italique barré.";
    // Bornes UTF-16 : l'émoji compte pour deux unités.
    let portions = vec![
        portion(3, 11, |p| p.bold = true),          // « mot gras »
        portion(15, 26, |p| p.italic = true),       // « 😀 italique »
        portion(18, 32, |p| p.strike = true),       // « italique barré »
        portion(0, 2, |p| p.color_index = Some(3)), // couleur : ignorée
    ];
    let bloc = Block {
        spans: portions,
        ..bloc(BlockType::Text, texte)
    };
    assert_eq!(
        blocs_vers_markdown(std::slice::from_ref(&bloc)),
        format!("{texte}\n"),
        "Android : texte brut"
    );
    assert_eq!(
        blocs_vers_markdown_en(&[bloc], MiseEnForme::Enrichie),
        "Un **mot gras** et *😀* ~~*italique*~~ ~~barré~~.\n"
    );
}

#[test]
fn enrichi_ne_franchit_ni_les_lignes_ni_les_espaces() {
    let liste = Block {
        spans: vec![portion(0, 13, |p| p.bold = true)],
        ..bloc(BlockType::Bullet, " un\ndeux  \ntrois")
    };
    assert_eq!(
        blocs_vers_markdown_en(&[liste], MiseEnForme::Enrichie),
        "-  **un**\n- **deux**  \n- **tr**ois\n"
    );
    let tous = Block {
        spans: vec![portion(0, 3, |p| {
            p.bold = true;
            p.italic = true;
            p.strike = true;
        })],
        ..bloc(BlockType::Text, "abc")
    };
    assert_eq!(
        blocs_vers_markdown_en(&[tous], MiseEnForme::Enrichie),
        "~~***abc***~~\n"
    );
    let bornes_folles = Block {
        spans: vec![portion(-4, 99, |p| p.italic = true)],
        ..bloc(BlockType::Text, "é")
    };
    assert_eq!(
        blocs_vers_markdown_en(&[bornes_folles], MiseEnForme::Enrichie),
        "*é*\n"
    );
}

#[test]
fn enrichi_dans_les_cellules() {
    let mut tableau = TableData {
        rows: vec![vec!["Total".into(), "a|b".into()]],
        ..TableData::default()
    };
    tableau
        .cell_spans
        .insert("0:0".into(), vec![portion(0, 5, |p| p.bold = true)]);
    tableau
        .cell_spans
        .insert("0:1".into(), vec![portion(0, 3, |p| p.strike = true)]);
    let bloc = Block {
        table: Some(tableau),
        ..bloc(BlockType::Table, "")
    };
    assert_eq!(
        blocs_vers_markdown(std::slice::from_ref(&bloc)),
        "| Total | a\\|b |\n| --- | --- |\n"
    );
    assert_eq!(
        blocs_vers_markdown_en(&[bloc], MiseEnForme::Enrichie),
        "| **Total** | ~~a\\|b~~ |\n| --- | --- |\n"
    );
}
