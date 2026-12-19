//! FR-115 (D-040) : l'outil IA `mettre_en_forme` garde les champs inconnus des portions, dans un
//! paragraphe comme dans une cellule de tableau (même algèbre que la barre rapide et le ruban).

#![allow(clippy::unwrap_used, clippy::expect_used)]

use note36_core::modele::{Block, BlockType, ChampsInconnus, StyleSpan, TableData};
use note36_ia::outils_mise_en_forme::{appliquer_demande, lire_demande};
use serde_json::{Value, json};

fn police() -> ChampsInconnus {
    match json!({ "police": "Mono" }) {
        Value::Object(m) => m,
        _ => unreachable!(),
    }
}

fn avec_police(start: i32, end: i32) -> StyleSpan {
    StyleSpan {
        extra: police(),
        ..StyleSpan::nouvelle(start, end)
    }
}

fn mettre_en_forme(blocs: &mut [Block], arguments: Value) {
    let Value::Object(arguments) = arguments else {
        panic!("objet attendu");
    };
    let demande = lire_demande(&arguments).expect("demande valide");
    appliquer_demande(blocs, &demande).expect("mise en forme appliquée");
}

#[test]
fn mettre_en_forme_garde_les_champs_inconnus_d_un_paragraphe() {
    let mut blocs = vec![Block {
        id: "b".into(),
        text: "abcdef".into(),
        spans: vec![avec_police(0, 4)],
        ..Block::default()
    }];
    mettre_en_forme(
        &mut blocs,
        json!({ "bloc": "b", "cible": { "debut": 2, "fin": 6 }, "attributs": { "gras": true, "couleur": 5 } }),
    );
    let spans = &blocs[0].spans;
    assert_eq!(spans.len(), 3, "{spans:?}");
    assert_eq!(spans[0], avec_police(0, 2));
    assert_eq!(
        spans[1],
        StyleSpan {
            bold: true,
            color_index: Some(5),
            ..avec_police(2, 4)
        }
    );
    // Le texte qui ne portait pas de champ inconnu n'en reçoit pas.
    assert!(spans[2].extra.is_empty());
    assert!(spans[2].bold);

    // Tout retirer : le champ inconnu reste, les morceaux redevenus égaux fusionnent.
    mettre_en_forme(
        &mut blocs,
        json!({ "bloc": "b", "cible": { "texte": "abcd" }, "attributs": { "gras": false, "couleur": null } }),
    );
    assert_eq!(blocs[0].spans[0], avec_police(0, 4));
}

#[test]
fn mettre_en_forme_garde_les_champs_inconnus_d_une_cellule() {
    let mut table = TableData {
        rows: vec![vec!["abcdef".into(), "x".into()]],
        ..TableData::default()
    };
    table.definir_portions_cellule(0, 0, vec![avec_police(0, 6)]);
    let mut blocs = vec![Block {
        id: "t".into(),
        genre: BlockType::Table,
        table: Some(table),
        ..Block::default()
    }];
    mettre_en_forme(
        &mut blocs,
        json!({ "bloc": "t", "cellule": { "ligne": 0, "colonne": 0 }, "cible": { "debut": 0, "fin": 3 },
                "attributs": { "italique": true, "taillePt": 14 } }),
    );
    let portions = blocs[0].table.as_ref().expect("tableau").portions_a(0, 0);
    assert_eq!(portions.len(), 2, "{portions:?}");
    assert!(portions.iter().all(|s| s.extra == police()), "{portions:?}");
    assert!(portions[0].italic && portions[0].taille_pt == Some(14));
    assert_eq!(portions[1], avec_police(3, 6));
}
