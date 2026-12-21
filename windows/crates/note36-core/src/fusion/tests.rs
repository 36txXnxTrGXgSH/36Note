//! Tests de la fusion paragraphe par paragraphe.

use super::*;
use crate::modele::ImageRef;

fn bloc(id: &str, genre: BlockType, texte: &str) -> Block {
    Block {
        id: id.to_owned(),
        genre,
        text: texte.to_owned(),
        ..Block::default()
    }
}

fn texte(id: &str, t: &str) -> Block {
    bloc(id, BlockType::Text, t)
}

fn note(titre: &str, blocs: Vec<Block>) -> Item {
    Item {
        id: "note".to_owned(),
        title: titre.to_owned(),
        blocks: blocs,
        ..Item::default()
    }
}

fn gras(start: i32, end: i32) -> StyleSpan {
    StyleSpan {
        bold: true,
        ..StyleSpan::nouvelle(start, end)
    }
}

fn tableau(id: &str, lignes: &[&[&str]]) -> Block {
    let table = TableData {
        rows: lignes
            .iter()
            .map(|l| l.iter().map(|c| (*c).to_owned()).collect())
            .collect(),
        ..TableData::default()
    };
    Block {
        table: Some(table),
        ..bloc(id, BlockType::Table, "")
    }
}

fn lignes(fusion: &Fusion, i: usize) -> Vec<&str> {
    fusion.blocs[i].text.split('\n').collect()
}

// ------------------------------------------------------------------ maquette

/// Maquette de l'écran de conflits : la liste de courses, un seul bloc à puces.
#[test]
fn maquette_liste_de_courses() {
    let liste = |t: &str| bloc("courses", BlockType::Bullet, t);
    let base = note("Courses", vec![liste("Pommes\nFarine\nBeurre doux\nSucre")]);
    let telephone = note(
        "Courses",
        vec![liste("Pommes\nFarine\nŒufs (×12)\nBeurre doux\nLevure\nSucre")],
    );
    let pc = note("Courses", vec![liste("Pommes\nFarine\nBeurre doux\nCannelle")]);
    let fusion = fusionner(Some(&base), &telephone, &pc);
    assert!(fusion.est_complete(), "{:?}", fusion.points_bloquants);
    assert_eq!(
        lignes(&fusion, 0),
        [
            "Pommes",
            "Farine",
            "Œufs (×12)",
            "Beurre doux",
            "Levure",
            "Cannelle"
        ]
    );
    assert_eq!(fusion.blocs[0].id, "courses");
    assert_eq!(fusion.blocs[0].genre, BlockType::Bullet);
    assert_eq!(fusion.titre, "Courses");
}

/// La même, un paragraphe par ingrédient : la fusion se fait alors par identifiant de bloc.
#[test]
fn maquette_un_bloc_par_ingredient() {
    let base = note(
        "Courses",
        vec![
            texte("p", "Pommes"),
            texte("f", "Farine"),
            texte("b", "Beurre doux"),
            texte("s", "Sucre"),
        ],
    );
    let telephone = note(
        "Courses",
        vec![
            texte("p", "Pommes"),
            texte("f", "Farine"),
            texte("o", "Œufs (×12)"),
            texte("b", "Beurre doux"),
            texte("l", "Levure"),
            texte("s", "Sucre"),
        ],
    );
    let pc = note(
        "Courses",
        vec![
            texte("p", "Pommes"),
            texte("f", "Farine"),
            texte("b", "Beurre doux"),
            texte("c", "Cannelle"),
        ],
    );
    let fusion = fusionner(Some(&base), &telephone, &pc);
    assert!(fusion.est_complete());
    let textes: Vec<&str> = fusion.blocs.iter().map(|b| b.text.as_str()).collect();
    assert_eq!(
        textes,
        [
            "Pommes",
            "Farine",
            "Œufs (×12)",
            "Beurre doux",
            "Levure",
            "Cannelle"
        ]
    );
}

// ------------------------------------------------------------------ lignes

#[test]
fn modifications_disjointes_d_un_meme_bloc() {
    let base = note("N", vec![texte("a", "un\ndeux\ntrois\nquatre")]);
    let telephone = note("N", vec![texte("a", "UN\ndeux\ntrois\nquatre")]);
    let pc = note("N", vec![texte("a", "un\ndeux\ntrois\nQUATRE\ncinq")]);
    let fusion = fusionner(Some(&base), &telephone, &pc);
    assert!(fusion.est_complete());
    assert_eq!(lignes(&fusion, 0), ["UN", "deux", "trois", "QUATRE", "cinq"]);
}

#[test]
fn modifications_qui_se_chevauchent() {
    let base = note("N", vec![texte("a", "début\nmilieu\nfin")]);
    let telephone = note("N", vec![texte("a", "début\nmilieu du téléphone\nfin")]);
    let pc = note("N", vec![texte("a", "début\nmilieu du PC\nencore\nfin")]);
    let fusion = fusionner(Some(&base), &telephone, &pc);
    assert_eq!(
        fusion.points_bloquants,
        vec![PointBloquant::Lignes {
            bloc_id: "a".to_owned(),
            ligne: 1,
            nb_lignes: 2,
            base: vec!["milieu".to_owned()],
            telephone: vec!["milieu du téléphone".to_owned()],
            pc: vec!["milieu du PC".to_owned(), "encore".to_owned()],
        }]
    );
    // Version provisoire : celle du PC.
    assert_eq!(lignes(&fusion, 0), ["début", "milieu du PC", "encore", "fin"]);
}

#[test]
fn meme_changement_des_deux_cotes() {
    let base = note("N", vec![texte("a", "un\ndeux")]);
    let pareil = note("N", vec![texte("a", "un\n2\ntrois")]);
    let pc = note("N", vec![texte("a", "un\n2\ntrois"), texte("b", "en plus")]);
    let fusion = fusionner(Some(&base), &pareil, &pc);
    assert!(fusion.est_complete());
    assert_eq!(lignes(&fusion, 0), ["un", "2", "trois"]);
    assert_eq!(fusion.blocs[1].text, "en plus");
}

#[test]
fn deux_insertions_au_meme_endroit_sont_un_point_bloquant() {
    let base = note("N", vec![texte("a", "un\ndeux")]);
    let telephone = note("N", vec![texte("a", "un\nT\ndeux")]);
    let pc = note("N", vec![texte("a", "un\nP\ndeux")]);
    let fusion = fusionner(Some(&base), &telephone, &pc);
    assert_eq!(fusion.points_bloquants.len(), 1);
    assert_eq!(lignes(&fusion, 0), ["un", "P", "deux"]);
}

#[test]
fn les_portions_suivent_le_texte_fusionne() {
    // Le téléphone met « deux » en gras, le PC insère une ligne au-dessus.
    let base = note("N", vec![texte("a", "un\ndeux")]);
    let mut gras_tel = texte("a", "un\ndeux");
    gras_tel.spans = vec![gras(3, 7)];
    let telephone = note("N", vec![gras_tel]);
    let pc = note("N", vec![texte("a", "😀 nouveau\nun\ndeux")]);
    let fusion = fusionner(Some(&base), &telephone, &pc);
    assert!(fusion.est_complete());
    assert_eq!(fusion.blocs[0].text, "😀 nouveau\nun\ndeux");
    // « 😀 nouveau\n » = 2 + 8 + 1 unités, « un\n » = 3 : « deux » commence en 14.
    assert_eq!(fusion.blocs[0].spans, vec![gras(14, 18)]);
}

#[test]
fn mise_en_forme_et_texte_de_la_meme_ligne_se_chevauchent() {
    let base = note("N", vec![texte("a", "mot")]);
    let mut gras_tel = texte("a", "mot");
    gras_tel.spans = vec![gras(0, 3)];
    let fusion = fusionner(
        Some(&base),
        &note("N", vec![gras_tel]),
        &note("N", vec![texte("a", "mots")]),
    );
    assert_eq!(fusion.points_bloquants.len(), 1);
}

// ------------------------------------------------------------------ blocs

#[test]
fn suppression_contre_modification() {
    let base = note("N", vec![texte("a", "garde"), texte("b", "à discuter")]);
    // Le téléphone supprime « b », le PC le modifie.
    let telephone = note("N", vec![texte("a", "garde")]);
    let pc = note("N", vec![texte("a", "garde"), texte("b", "à discuter, modifié")]);
    let fusion = fusionner(Some(&base), &telephone, &pc);
    assert_eq!(
        fusion.points_bloquants,
        vec![PointBloquant::Bloc {
            bloc_id: "b".to_owned(),
            raison: RaisonBloc::SupprimeContreModifie(Cote::Telephone),
            telephone: None,
            pc: Some(Box::new(texte("b", "à discuter, modifié"))),
        }]
    );
    assert_eq!(
        fusion.blocs.len(),
        2,
        "le bloc modifié est gardé en attendant la décision"
    );
}

#[test]
fn suppression_d_un_bloc_que_l_autre_n_a_pas_touche() {
    let base = note("N", vec![texte("a", "un"), texte("b", "deux")]);
    let telephone = note("N", vec![texte("a", "un, modifié"), texte("b", "deux")]);
    let pc = note("N", vec![texte("a", "un")]);
    let fusion = fusionner(Some(&base), &telephone, &pc);
    assert!(fusion.est_complete());
    assert_eq!(fusion.blocs, vec![texte("a", "un, modifié")]);
}

#[test]
fn ajouts_de_blocs_des_deux_cotes() {
    let base = note("N", vec![texte("a", "A"), texte("z", "Z")]);
    let telephone = note(
        "N",
        vec![texte("a", "A"), texte("t", "du téléphone"), texte("z", "Z")],
    );
    let pc = note("N", vec![texte("p", "du PC"), texte("a", "A"), texte("z", "Z")]);
    let fusion = fusionner(Some(&base), &telephone, &pc);
    let ids: Vec<&str> = fusion.blocs.iter().map(|b| b.id.as_str()).collect();
    assert_eq!(ids, ["p", "a", "t", "z"]);
}

#[test]
fn images_par_bloc_entier() {
    let image = |largeur: i32| Block {
        image: Some(ImageRef {
            largeur_pc: largeur,
            ..ImageRef::nouvelle("i", "clé")
        }),
        ..bloc("img", BlockType::Image, "")
    };
    let base = note("N", vec![image(0)]);
    // Un seul côté : pris.
    let fusion = fusionner(
        Some(&base),
        &note("N", vec![image(0)]),
        &note("N", vec![image(640)]),
    );
    assert!(fusion.est_complete());
    assert_eq!(fusion.blocs, vec![image(640)]);
    // Les deux côtés : point bloquant.
    let fusion = fusionner(
        Some(&base),
        &note("N", vec![image(320)]),
        &note("N", vec![image(640)]),
    );
    assert!(matches!(
        fusion.points_bloquants.as_slice(),
        [PointBloquant::Bloc {
            raison: RaisonBloc::ModifieDesDeuxCotes,
            ..
        }]
    ));
}

#[test]
fn proprietes_et_type() {
    let base = note("N", vec![texte("a", "un\ndeux")]);
    // Le téléphone centre et passe en liste, le PC modifie le texte : tout fusionne.
    let telephone = note(
        "N",
        vec![Block {
            alignement: Some("CENTRE".to_owned()),
            ..bloc("a", BlockType::Bullet, "un\ndeux")
        }],
    );
    let pc = note("N", vec![texte("a", "un\ndeux\ntrois")]);
    let fusion = fusionner(Some(&base), &telephone, &pc);
    assert!(fusion.est_complete());
    assert_eq!(fusion.blocs[0].genre, BlockType::Bullet);
    assert_eq!(fusion.blocs[0].alignement.as_deref(), Some("CENTRE"));
    assert_eq!(fusion.blocs[0].text, "un\ndeux\ntrois");
    // Deux alignements différents : point bloquant sur le bloc.
    let droite = note(
        "N",
        vec![Block {
            alignement: Some("DROITE".to_owned()),
            ..texte("a", "un\ndeux")
        }],
    );
    let fusion = fusionner(Some(&base), &telephone, &droite);
    assert!(matches!(
        fusion.points_bloquants.as_slice(),
        [PointBloquant::Bloc {
            raison: RaisonBloc::Proprietes,
            ..
        }]
    ));
}

/// FR-139 (D-061) : le style de paragraphe et les styles en ligne du menu « Styles » se
/// fusionnent comme l'alignement et la mise en forme. Côté téléphone, Android 1.26 les garde en
/// champs inconnus : le PC les relit dans `style`, `code`, `mono`, `majuscules`.
#[test]
fn styles_du_menu_styles() {
    let code = |b: Block| Block {
        style: Some(crate::modele::STYLE_CODE.to_owned()),
        ..b
    };
    let base = note("N", vec![texte("a", "fn main() {\n}")]);
    // Le téléphone change le texte, le PC pose le bloc de code : les deux restent.
    let telephone = note("N", vec![texte("a", "fn main() {\n    run();\n}")]);
    let pc = note("N", vec![code(texte("a", "fn main() {\n}"))]);
    let fusion = fusionner(Some(&base), &telephone, &pc);
    assert!(fusion.est_complete());
    assert!(fusion.blocs[0].est_code(), "{:?}", fusion.blocs[0]);
    assert_eq!(fusion.blocs[0].text, "fn main() {\n    run();\n}");
    // Écrit par Android 1.26 (champ inconnu) puis relu par le PC : même résultat.
    let mut json = serde_json::to_value(&telephone).unwrap();
    json["blocks"][0]["style"] = serde_json::json!("code");
    let telephone_code: Item = serde_json::from_value(json).unwrap();
    assert!(telephone_code.blocks[0].est_code());
    let fusion = fusionner(Some(&base), &telephone_code, &pc);
    assert!(fusion.est_complete() && fusion.blocs[0].est_code());
    // Deux styles différents : point bloquant sur le bloc.
    let chapeau = note(
        "N",
        vec![Block {
            style: Some(crate::modele::STYLE_CHAPEAU.to_owned()),
            ..texte("a", "fn main() {\n}")
        }],
    );
    let fusion = fusionner(Some(&base), &chapeau, &pc);
    assert!(matches!(
        fusion.points_bloquants.as_slice(),
        [PointBloquant::Bloc {
            raison: RaisonBloc::Proprietes,
            ..
        }]
    ));
    // Versions qui ne diffèrent que par des styles en ligne, sur des lignes différentes.
    let base = note("N", vec![texte("b", "lancer cargo\nPUIS tester")]);
    let mut tel = texte("b", "lancer cargo\nPUIS tester");
    tel.spans = vec![StyleSpan {
        code: true,
        ..StyleSpan::nouvelle(7, 12)
    }];
    let mut pc = texte("b", "lancer cargo\nPUIS tester");
    pc.spans = vec![StyleSpan {
        majuscules: true,
        mono: true,
        ..StyleSpan::nouvelle(13, 17)
    }];
    let fusion = fusionner(Some(&base), &note("N", vec![tel]), &note("N", vec![pc]));
    assert!(fusion.est_complete());
    let portions: Vec<(i32, i32, bool, bool, bool)> = fusion.blocs[0]
        .spans
        .iter()
        .map(|s| (s.start, s.end, s.code, s.mono, s.majuscules))
        .collect();
    assert_eq!(
        portions,
        [(7, 12, true, false, false), (13, 17, false, true, true)]
    );
}

// ------------------------------------------------------------------ tableaux

#[test]
fn tableaux_cellule_par_cellule() {
    let base = note(
        "N",
        vec![tableau(
            "t",
            &[&["Produit", "Prix"], &["Vis", "3"], &["Clou", "2"]],
        )],
    );
    let telephone = note(
        "N",
        vec![tableau(
            "t",
            &[&["Produit", "Prix"], &["Vis", "4"], &["Clou", "2"]],
        )],
    );
    let pc = note(
        "N",
        vec![tableau(
            "t",
            &[
                &["Produit", "Prix"],
                &["Vis inox", "3"],
                &["Clou", "2"],
                &["Écrou", "1"],
            ],
        )],
    );
    let fusion = fusionner(Some(&base), &telephone, &pc);
    assert!(fusion.est_complete(), "{:?}", fusion.points_bloquants);
    let table = fusion.blocs[0].table.as_ref().unwrap();
    assert_eq!(
        table.rows,
        vec![
            vec!["Produit", "Prix"],
            vec!["Vis inox", "4"],
            vec!["Clou", "2"],
            vec!["Écrou", "1"]
        ]
    );
}

#[test]
fn meme_cellule_modifiee_des_deux_cotes() {
    let base = note("N", vec![tableau("t", &[&["a", "b"], &["c", "d"]])]);
    let telephone = note("N", vec![tableau("t", &[&["a", "b"], &["C tél", "d"]])]);
    let pc = note("N", vec![tableau("t", &[&["a", "b"], &["C pc", "D"]])]);
    let fusion = fusionner(Some(&base), &telephone, &pc);
    assert_eq!(
        fusion.points_bloquants,
        vec![PointBloquant::Cellule {
            bloc_id: "t".to_owned(),
            ligne: 1,
            colonne: 0,
            base: Some("c".to_owned()),
            telephone: "C tél".to_owned(),
            pc: "C pc".to_owned(),
        }]
    );
    assert_eq!(fusion.blocs[0].table.as_ref().unwrap().rows[1], vec!["C pc", "D"]);
}

#[test]
fn les_portions_des_cellules_suivent_les_lignes() {
    let base = note("N", vec![tableau("t", &[&["a"], &["b"]])]);
    let mut colore = tableau("t", &[&["a"], &["b"]]);
    colore
        .table
        .as_mut()
        .unwrap()
        .definir_portions_cellule(1, 0, vec![gras(0, 1)]);
    let telephone = note("N", vec![colore]);
    let pc = note("N", vec![tableau("t", &[&["a"], &["nouvelle"], &["b"]])]);
    let fusion = fusionner(Some(&base), &telephone, &pc);
    assert!(fusion.est_complete());
    let table = fusion.blocs[0].table.as_ref().unwrap();
    assert_eq!(table.rows, vec![vec!["a"], vec!["nouvelle"], vec!["b"]]);
    assert_eq!(table.portions_a(2, 0), [gras(0, 1)]);
    assert_eq!(table.cell_spans.len(), 1);
}

#[test]
fn colonnes_changees_d_un_cote_et_cellule_de_l_autre() {
    let base = note("N", vec![tableau("t", &[&["a", "b"]])]);
    let telephone = note("N", vec![tableau("t", &[&["a", "b", "c"]])]);
    let pc = note("N", vec![tableau("t", &[&["A", "b"]])]);
    let fusion = fusionner(Some(&base), &telephone, &pc);
    assert!(matches!(
        fusion.points_bloquants.as_slice(),
        [PointBloquant::Bloc {
            raison: RaisonBloc::Tableau,
            ..
        }]
    ));
    assert_eq!(fusion.blocs[0], tableau("t", &[&["A", "b"]]));
}

// ------------------------------------------------------------------ titre

#[test]
fn titre() {
    let base = note("Courses", vec![]);
    let fusion = fusionner(
        Some(&base),
        &note("Courses du samedi", vec![]),
        &note("Courses", vec![]),
    );
    assert_eq!(fusion.titre, "Courses du samedi");
    assert!(fusion.est_complete());
    let fusion = fusionner(Some(&base), &note("Samedi", vec![]), &note("Dimanche", vec![]));
    assert_eq!(fusion.titre, "Dimanche");
    assert_eq!(
        fusion.points_bloquants,
        vec![PointBloquant::Titre {
            base: Some("Courses".to_owned()),
            telephone: "Samedi".to_owned(),
            pc: "Dimanche".to_owned()
        }]
    );
}

// ------------------------------------------------------------------ sans ancêtre

#[test]
fn sans_ancetre_union_des_ajouts() {
    let telephone = note(
        "N",
        vec![texte("a", "un\ntél\ndeux"), texte("t", "bloc du téléphone")],
    );
    let pc = note("N", vec![texte("a", "un\ndeux\npc")]);
    let fusion = fusionner(None, &telephone, &pc);
    assert!(fusion.est_complete());
    assert_eq!(lignes(&fusion, 0), ["un", "tél", "deux", "pc"]);
    assert_eq!(
        fusion.blocs[1].id, "t",
        "sans ancêtre, rien ne passe pour une suppression"
    );
}

#[test]
fn sans_ancetre_lignes_differentes_au_meme_endroit() {
    let telephone = note("N", vec![texte("a", "un\nA\ndeux")]);
    let pc = note("N", vec![texte("a", "un\nB\ndeux")]);
    let fusion = fusionner(None, &telephone, &pc);
    assert_eq!(fusion.points_bloquants.len(), 1);
    let fusion = fusionner(None, &note("T", vec![]), &note("P", vec![]));
    assert_eq!(fusion.points_bloquants.len(), 1, "titres différents sans ancêtre");
}

// ------------------------------------------------------------------ diff3

#[test]
fn diff3_sur_des_caracteres() {
    let c = |s: &str| s.chars().collect::<Vec<char>>();
    let r = fusion3(Some(&c("abcdef")), &c("aXbcdef"), &c("abcdeY"));
    assert_eq!(r, vec![Region::Resolue(c("aXbcdeY"))]);
    let r = fusion3(Some(&c("abc")), &c("aXc"), &c("aYc"));
    assert_eq!(
        r,
        vec![
            Region::Resolue(c("a")),
            Region::Conflit {
                base: c("b"),
                telephone: c("X"),
                pc: c("Y")
            },
            Region::Resolue(c("c"))
        ]
    );
    // Suppression d'un côté, insertion juste après de l'autre.
    let r = fusion3(Some(&c("abc")), &c("ac"), &c("abZc"));
    assert_eq!(r, vec![Region::Resolue(c("aZc"))]);
    assert_eq!(fusion3::<char>(Some(&[][..]), &[], &[]), vec![]);
}

#[test]
fn paires_communes_simples() {
    let a: Vec<char> = "abcde".chars().collect();
    let b: Vec<char> = "xbdy".chars().collect();
    assert_eq!(paires_communes(&a, &b), vec![(1, 1), (3, 2)]);
    assert_eq!(
        paires_communes(&a, &a),
        (0..5).map(|i| (i, i)).collect::<Vec<_>>()
    );
}
