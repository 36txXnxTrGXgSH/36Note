//! FR-139 (D-061) : format du menu « Styles » dans le cœur.
//!
//! - Portions : `code`, `mono`, `majuscules`, écrits seulement s'ils sont vrais ; blocs : `style`
//!   (`chapeau`, `code`, valeur future gardée), écrit seulement s'il est présent.
//! - Une note sans ces styles est réécrite à l'octet près ; Android 1.26, qui ne les connaît pas,
//!   les garde comme champs inconnus (D-040) : aller-retour simulé ici avec l'algèbre commune.
//! - Saisie : Entrée dans un bloc de code, sortie par une ligne vide finale ; chapeau coupé comme
//!   un titre ; style de paragraphe sur des lignes visées.
//! - Markdown : export (`` `code` ``, ```` ``` ````, chapeau = paragraphe, majuscules non
//!   écrites) et import ; recherche dans un bloc de code.
//!
//! Notes inventées.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use note36_core::lignes::{Document, Position};
use note36_core::markdown::{MiseEnForme, blocs_vers_markdown, blocs_vers_markdown_en, importer_markdown};
use note36_core::modele::{Block, BlockType, ChampsInconnus, Item, STYLE_CHAPEAU, STYLE_CODE, StyleSpan};
use note36_core::recherche::{Options, rechercher};
use note36_core::styles::{self, Attribut, Changement};
use note36_core::trousseau::Trousseau;
use serde_json::{Value, json};

fn paragraphe(id: &str, texte: &str) -> Block {
    Block {
        id: id.to_owned(),
        text: texte.to_owned(),
        ..Block::default()
    }
}

fn portion(start: i32, end: i32, f: impl FnOnce(&mut StyleSpan)) -> StyleSpan {
    let mut s = StyleSpan::nouvelle(start, end);
    f(&mut s);
    s
}

fn textes(doc: &Document) -> Vec<String> {
    (0..doc.nb_lignes())
        .map(|n| doc.texte(n).map(|(t, _)| t.to_owned()).unwrap_or_default())
        .collect()
}

// ---------------------------------------------------------------- format

#[test]
fn sans_ces_styles_rien_n_est_ecrit_de_plus() {
    let gras = portion(0, 4, |s| s.bold = true);
    let texte = serde_json::to_string(&gras).unwrap();
    for cle in ["\"code\"", "\"mono\"", "\"majuscules\""] {
        assert!(!texte.contains(cle), "{texte}");
    }
    let bloc = paragraphe("b1", "Liste des courses");
    let texte = serde_json::to_string(&bloc).unwrap();
    assert!(!texte.contains("\"style\""), "{texte}");
    // Lu puis réécrit : identique à l'octet (note d'avant D-061).
    let android = r#"{"id":"b1","type":"TEXT","text":"Bonjour","table":null,"spans":[{"start":0,"end":3,"colorIndex":null,"sizeStep":0,"bold":true,"italic":false,"underline":false,"strike":false,"highlight":null,"position":0,"taillePt":null}],"image":null,"alignement":null}"#;
    let lu: Block = serde_json::from_str(android).unwrap();
    assert_eq!(serde_json::to_string(&lu).unwrap(), android);
}

#[test]
fn styles_ecrits_quand_presents_et_valeur_future_gardee() {
    let bloc = Block {
        style: Some(STYLE_CODE.to_owned()),
        spans: vec![portion(0, 3, |s| {
            s.code = true;
            s.majuscules = true;
        })],
        ..paragraphe("b2", "let x = 1;")
    };
    let valeur = serde_json::to_value(&bloc).unwrap();
    assert_eq!(valeur["style"], "code");
    assert_eq!(valeur["spans"][0]["code"], true);
    assert_eq!(valeur["spans"][0]["majuscules"], true);
    assert!(valeur["spans"][0].get("mono").is_none());
    let relu: Block = serde_json::from_value(valeur).unwrap();
    assert_eq!(relu, bloc);
    assert!(relu.est_code());

    // Style d'une version future : gardé, réécrit tel quel, rendu comme un paragraphe.
    let futur: Block =
        serde_json::from_value(json!({ "id": "b3", "type": "TEXT", "text": "x", "style": "encadre" }))
            .unwrap();
    assert_eq!(futur.style.as_deref(), Some("encadre"));
    assert!(!futur.est_code() && !futur.est_chapeau());
    assert_eq!(serde_json::to_value(&futur).unwrap()["style"], "encadre");
}

/// Ce que voit Android 1.26 d'une portion : les attributs du menu « Styles » sont des champs
/// inconnus (`extra`).
fn vue_android(s: &StyleSpan) -> StyleSpan {
    let mut extra = s.extra.clone();
    for (cle, oui) in [("code", s.code), ("mono", s.mono), ("majuscules", s.majuscules)] {
        if oui {
            extra.insert(cle.to_owned(), Value::Bool(true));
        }
    }
    StyleSpan {
        code: false,
        mono: false,
        majuscules: false,
        extra,
        ..s.clone()
    }
}

/// Ce que relit le PC d'une portion écrite par Android 1.26.
fn relu_par_le_pc(s: &StyleSpan) -> StyleSpan {
    serde_json::from_value(serde_json::to_value(s).unwrap()).unwrap()
}

#[test]
fn aller_retour_par_android_1_26() {
    // Le PC pose du code sur « print » et des majuscules sur « titre ».
    let pc = [
        portion(0, 5, |s| s.code = true),
        portion(6, 11, |s| s.majuscules = true),
    ];
    // Android lit (champs inconnus), met « int » en gras puis efface la mise en forme de « titre » :
    // D-040, les champs inconnus restent, la mise en forme n'est pas étendue.
    let android: Vec<StyleSpan> = pc.iter().map(vue_android).collect();
    assert!(android.iter().all(|s| !s.extra.is_empty()));
    let android = styles::appliquer(&android, 2, 5, &Changement::attribut(Attribut::Gras, true));
    let android = styles::effacer(&android, 6, 11);
    // Le PC relit : le code et les majuscules sont revenus.
    let relu: Vec<StyleSpan> = android.iter().map(relu_par_le_pc).collect();
    let code: Vec<(i32, i32, bool)> = relu
        .iter()
        .filter(|s| s.code)
        .map(|s| (s.start, s.end, s.bold))
        .collect();
    assert_eq!(code, [(0, 2, false), (2, 5, true)]);
    assert!(relu.iter().any(|s| s.majuscules && (s.start, s.end) == (6, 11)));
    assert!(
        relu.iter().all(|s| s.extra.is_empty()),
        "plus de champ inconnu côté PC"
    );

    // Bloc : `style` inconnu d'Android, gardé, relu par le PC.
    let bloc = Block {
        style: Some(STYLE_CHAPEAU.to_owned()),
        ..paragraphe("b4", "Introduction")
    };
    let mut objet = serde_json::to_value(&bloc).unwrap();
    let style = objet.as_object_mut().unwrap().remove("style").unwrap();
    let mut inconnus = ChampsInconnus::new();
    inconnus.insert("style".into(), style);
    let vu_par_android = Block {
        style: None,
        extra: inconnus,
        ..bloc.clone()
    };
    let relu: Block = serde_json::from_value(serde_json::to_value(&vu_par_android).unwrap()).unwrap();
    assert_eq!(relu, bloc);
}

// ---------------------------------------------------------------- algèbre

#[test]
fn basculer_et_effacer_les_styles_en_ligne() {
    for a in Attribut::STYLES {
        assert_eq!(Attribut::depuis(a.cle()), Some(a));
        let posees = styles::basculer(&[], 2, 6, a);
        assert!(styles::entierement_en(&posees, 2, 6, a), "{a:?}");
        let retirees = styles::basculer(&posees, 2, 6, a);
        assert!(retirees.is_empty(), "{a:?} : second appui = retiré");
    }
    // Deux portions de code qui se touchent fusionnent ; un code et un non-code non.
    let a = portion(0, 3, |s| s.code = true);
    let b = portion(3, 6, |s| s.code = true);
    assert_eq!(styles::normaliser(vec![a.clone(), b]).len(), 1);
    let c = portion(3, 6, |s| s.mono = true);
    assert_eq!(styles::normaliser(vec![a, c]).len(), 2);
    // « Effacer » retire les styles du menu, garde les champs inconnus (D-040).
    let mut s = portion(0, 6, |s| {
        s.code = true;
        s.mono = true;
        s.majuscules = true;
        s.bold = true;
    });
    s.extra.insert("police".into(), json!("Mono"));
    let effacees = styles::effacer(&[s], 0, 6);
    assert_eq!(effacees.len(), 1);
    assert!(!effacees[0].code && !effacees[0].mono && !effacees[0].majuscules && !effacees[0].bold);
    assert_eq!(effacees[0].extra["police"], "Mono");
    // Le texte tapé après un code en ligne en hérite (règle `recaler` existante).
    let code = vec![portion(0, 4, |s| s.code = true)];
    let apres = styles::recaler(&code, "main", "main()");
    assert_eq!((apres[0].start, apres[0].end), (0, 6));
}

// ---------------------------------------------------------------- styles de paragraphe

#[test]
fn style_de_paragraphe_sur_les_lignes_visees() {
    let mut doc = Document::depuis_blocs(vec![paragraphe("p", "Avant\nfn main() {}\nAprès")]);
    doc.definir_style(1, 1, Some(STYLE_CODE));
    let blocs = doc.blocs();
    assert_eq!(blocs.len(), 3);
    assert_eq!(blocs[1].text, "fn main() {}");
    assert!(blocs[1].est_code());
    assert!(blocs[0].style.is_none() && blocs[2].style.is_none());
    assert_eq!(textes(&doc), ["Avant", "fn main() {}", "Après"]);
    assert_eq!(doc.style_de_ligne(1), Some(STYLE_CODE));
    assert!(doc.dans_le_code(1) && !doc.dans_le_code(0));

    // La ligne suivante rejoint le bloc de code voisin : un seul bloc.
    doc.definir_style(2, 2, Some(STYLE_CODE));
    assert_eq!(doc.blocs().len(), 2);
    assert_eq!(doc.blocs()[1].text, "fn main() {}\nAprès");
    // Retirer le style d'une ligne du milieu coupe le bloc ; le reste garde le code.
    doc.definir_style(1, 1, None);
    assert_eq!(doc.blocs().len(), 3);
    assert!(!doc.dans_le_code(1) && doc.dans_le_code(2));

    // Une liste visée par « Bloc de code » redevient du texte ; le chapeau garde la liste.
    let mut doc = Document::depuis_blocs(vec![Block {
        genre: BlockType::Bullet,
        ..paragraphe("l", "un\ndeux")
    }]);
    doc.definir_style(0, 1, Some(STYLE_CODE));
    assert_eq!(doc.blocs()[0].genre, BlockType::Text);
    assert!(doc.blocs()[0].est_code());
    let mut doc = Document::depuis_blocs(vec![Block {
        genre: BlockType::Bullet,
        ..paragraphe("l", "un")
    }]);
    doc.definir_style(0, 0, Some(STYLE_CHAPEAU));
    assert_eq!(doc.blocs()[0].genre, BlockType::Bullet);
    assert!(doc.blocs()[0].est_chapeau());
    // Une liste faite d'un bloc de code perd ce style.
    let mut doc = Document::depuis_blocs(vec![Block {
        style: Some(STYLE_CODE.into()),
        ..paragraphe("c", "a")
    }]);
    doc.basculer_liste(0, 0, BlockType::Bullet);
    assert_eq!(doc.blocs()[0].genre, BlockType::Bullet);
    assert!(doc.blocs()[0].style.is_none());
}

#[test]
fn entree_dans_un_bloc_de_code() {
    let code = Block {
        style: Some(STYLE_CODE.to_owned()),
        ..paragraphe("c", "let a = 1;")
    };
    let mut doc = Document::depuis_blocs(vec![code, paragraphe("p", "Suite")]);
    // Entrée : on reste dans le bloc.
    let p = doc.entree(Position::new(0, 10));
    assert_eq!(p, Position::new(1, 0));
    assert_eq!(doc.blocs()[0].text, "let a = 1;\n");
    assert!(doc.dans_le_code(1));
    // Entrée sur la ligne vide finale : on sort, la ligne devient un paragraphe normal.
    let p = doc.entree(p);
    assert_eq!(p, Position::new(1, 0));
    assert_eq!(doc.blocs()[0].text, "let a = 1;");
    assert!(doc.blocs()[1].style.is_none() && doc.blocs()[1].text.is_empty());
    assert_eq!(textes(&doc), ["let a = 1;", "", "Suite"]);
    // Une ligne vide au milieu du bloc ne fait pas sortir.
    let mut doc = Document::depuis_blocs(vec![Block {
        style: Some(STYLE_CODE.to_owned()),
        ..paragraphe("c", "a\n\nb")
    }]);
    let p = doc.entree(Position::new(1, 0));
    assert_eq!(p, Position::new(2, 0));
    assert_eq!(doc.blocs()[0].text, "a\n\n\nb");
    // Un bloc fait d'une seule ligne vide redevient un paragraphe.
    let mut doc = Document::depuis_blocs(vec![Block {
        style: Some(STYLE_CODE.to_owned()),
        ..paragraphe("c", "")
    }]);
    assert_eq!(doc.entree(Position::new(0, 0)), Position::new(0, 0));
    assert!(doc.blocs()[0].style.is_none());
    // Un collage de plusieurs lignes reste dans le bloc (insertion directe).
    let mut doc = Document::depuis_blocs(vec![Block {
        style: Some(STYLE_CODE.to_owned()),
        ..paragraphe("c", "x")
    }]);
    doc.inserer(Position::new(0, 1), "\n\n  y\n");
    assert_eq!(doc.blocs().len(), 1);
    assert_eq!(doc.blocs()[0].text, "x\n\n  y\n");
}

#[test]
fn entree_dans_un_chapeau() {
    let chapeau = || Block {
        style: Some(STYLE_CHAPEAU.to_owned()),
        ..paragraphe("h", "Une introduction")
    };
    // En fin de ligne : la suite est un paragraphe normal.
    let mut doc = Document::depuis_blocs(vec![chapeau()]);
    let p = doc.entree(Position::new(0, 16));
    assert_eq!(p, Position::new(1, 0));
    assert_eq!(doc.blocs().len(), 2);
    assert!(doc.blocs()[0].est_chapeau());
    assert!(doc.blocs()[1].style.is_none());
    // Au milieu : les deux moitiés restent chapeau.
    let mut doc = Document::depuis_blocs(vec![chapeau()]);
    doc.entree(Position::new(0, 4));
    assert_eq!(textes(&doc), ["Une ", "introduction"]);
    assert!(doc.blocs().iter().all(Block::est_chapeau));
}

#[test]
fn couper_garde_le_style() {
    let bloc = Block {
        style: Some(STYLE_CODE.to_owned()),
        ..paragraphe("c", "a\nb")
    };
    let (avant, apres) = note36_core::lignes::couper(bloc, 1);
    assert!(avant.unwrap().est_code());
    let apres = apres.unwrap();
    assert!(apres.est_code());
    assert_ne!(apres.id, "c");
}

#[test]
fn ligne_de_code_qui_franchit_un_tableau_reste_du_code() {
    let code = Block {
        style: Some(STYLE_CODE.to_owned()),
        ..paragraphe("c", "let a = 1;\nlet b = 2;")
    };
    let tableau = Block {
        id: "t".to_owned(),
        genre: BlockType::Table,
        table: Some(Default::default()),
        ..Block::default()
    };
    let mut doc = Document::depuis_blocs(vec![code, tableau, paragraphe("p", "fin")]);
    // Alt+↓ sur la dernière ligne du bloc de code : elle passe sous le tableau.
    assert_eq!(doc.deplacer_ligne(1, false), Some(2));
    let blocs = doc.vers_blocs();
    assert_eq!(blocs[0].text, "let a = 1;");
    assert!(blocs[0].est_code());
    assert_eq!(blocs[1].genre, BlockType::Table);
    assert_eq!(blocs[2].text, "let b = 2;");
    assert!(blocs[2].est_code(), "{:?}", blocs[2]);
}

// ---------------------------------------------------------------- Markdown et recherche

fn blocs_de_demo() -> Vec<Block> {
    vec![
        Block {
            style: Some(STYLE_CHAPEAU.to_owned()),
            ..paragraphe("h", "Le chapeau de la page.")
        },
        Block {
            spans: vec![
                portion(7, 15, |s| s.code = true),
                portion(16, 20, |s| s.majuscules = true),
                portion(21, 29, |s| s.mono = true),
            ],
            ..paragraphe("p", "Lancer cargo -q puis attendre la fin.")
        },
        Block {
            style: Some(STYLE_CODE.to_owned()),
            spans: vec![portion(0, 2, |s| s.bold = true)],
            ..paragraphe("c", "fn main() {\n    println!(\"**pas de gras**\");\n}")
        },
    ]
}

#[test]
fn export_markdown_des_styles() {
    let md = blocs_vers_markdown(&blocs_de_demo());
    assert_eq!(
        md,
        "Le chapeau de la page.\n\nLancer `cargo -q` puis attendre la fin.\n\n```\nfn main() {\n    println!(\"**pas de gras**\");\n}\n```\n"
    );
    // Enrichi : même chose, gras à part ; le bloc de code reste à la lettre.
    let mut blocs = blocs_de_demo();
    blocs[1].spans.push(portion(0, 6, |s| s.bold = true));
    let md = blocs_vers_markdown_en(&blocs, MiseEnForme::Enrichie);
    assert!(md.contains("**Lancer** `cargo -q`"), "{md}");
    assert!(md.contains("```\nfn main() {"), "{md}");
    // Un accent grave dans le code : clôture plus longue.
    let b = Block {
        spans: vec![portion(0, 3, |s| s.code = true)],
        ..paragraphe("x", "a`b")
    };
    assert_eq!(blocs_vers_markdown(&[b]), "``a`b``\n");
    let b = Block {
        style: Some(STYLE_CODE.to_owned()),
        ..paragraphe("x", "```\nimbriqué\n```")
    };
    assert_eq!(blocs_vers_markdown(&[b]), "````\n```\nimbriqué\n```\n````\n");
}

#[test]
fn import_markdown_des_styles() {
    let lue = importer_markdown(
        "# Titre\n\nUn `code *brut*` ici et ``a`b``.\n\n```rust\nfn main() {\n\n    // **rien**\n}\n```\nAprès",
    );
    assert_eq!(lue.titre.as_deref(), Some("Titre"));
    let p = &lue.blocs[0];
    assert_eq!(p.text, "Un code *brut* ici et a`b.");
    let codes: Vec<&str> = p
        .spans
        .iter()
        .filter(|s| s.code)
        .map(|s| &p.text[s.start as usize..s.end as usize])
        .collect();
    assert_eq!(codes, ["code *brut*", "a`b"]);
    assert!(
        p.spans.iter().all(|s| !s.italic),
        "rien d'interprété dans le code"
    );
    let c = &lue.blocs[1];
    assert!(c.est_code());
    assert_eq!(c.text, "fn main() {\n\n    // **rien**\n}");
    assert!(c.spans.is_empty());
    assert_eq!(lue.blocs[2].text, "Après");
    // Bloc jamais refermé : jusqu'à la fin ; accent grave seul : reste écrit.
    let lue = importer_markdown("```\nreste");
    assert_eq!(lue.blocs[0].text, "reste");
    assert!(lue.blocs[0].est_code());
    let lue = importer_markdown("un ` seul");
    assert_eq!(lue.blocs[0].text, "un ` seul");
    assert!(lue.blocs[0].spans.is_empty());
    // Aller-retour export → import.
    let md = blocs_vers_markdown(&blocs_de_demo());
    let relu = importer_markdown(&md);
    assert!(relu.blocs[2].est_code());
    assert_eq!(relu.blocs[2].text, blocs_de_demo()[2].text);
    assert!(relu.blocs[1].spans.iter().any(|s| s.code));
}

#[test]
fn la_recherche_trouve_le_texte_des_blocs_de_code() {
    let note = Item {
        id: "n".into(),
        title: "Script".into(),
        blocks: blocs_de_demo(),
        ..Item::default()
    };
    let trouves = rechercher(&[note], &Trousseau::nouveau(), "println", &Options::default()).unwrap();
    assert_eq!(trouves.len(), 1);
    assert!(trouves[0].extrait.as_deref().unwrap_or("").contains("println"));
    // Les majuscules ne sont qu'un affichage : on cherche le texte d'origine.
    let note = Item {
        id: "n".into(),
        title: "x".into(),
        blocks: blocs_de_demo(),
        ..Item::default()
    };
    let trouves = rechercher(&[note], &Trousseau::nouveau(), "attendre", &Options::default()).unwrap();
    assert_eq!(trouves.len(), 1);
}
