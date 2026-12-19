//! FR-115 (D-040) : champs inconnus des portions et des blocs coupés, côté PC.
//!
//! Une version future (téléphone ou PC) pose sur une portion un attribut que celle-ci ne connaît
//! pas (`"police":"Mono"`) : ni une frappe, ni une mise en forme, ni « Effacer la mise en forme »
//! ne doivent le perdre ou l'étendre à une autre portion. Mêmes règles qu'Android : le vecteur
//! commun `tests/vecteurs/communs/portions-inconnus.json` est vérifié ici et par
//! `PortionsInconnusVecteurTest` (dépôt Android, copie dans `app/src/test/resources/vecteurs-communs/`).
//!
//! Les fonctions du cœur visées sont celles qu'appellent la barre rapide, le ruban et l'éditeur
//! de la vue complète ([`Document`]), les cellules ([`TableData::definir_cellule`]) et l'algèbre
//! des portions ([`styles`]). L'outil IA `mettre_en_forme` est vérifié dans `note36-ia`.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::PathBuf;

use note36_core::lignes::{self, Document, Position};
use note36_core::modele::{Block, BlockType, ChampsInconnus, StyleSpan, TableData};
use note36_core::styles::{self, Attribut, Changement};
use serde_json::{Value, json};

fn vecteur() -> Value {
    let chemin =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/vecteurs/communs/portions-inconnus.json");
    let texte = std::fs::read_to_string(&chemin).expect("vecteur portions-inconnus.json lisible");
    serde_json::from_str(&texte).expect("vecteur JSON valide")
}

fn portions(v: &Value) -> Vec<StyleSpan> {
    serde_json::from_value(v.clone()).expect("liste de portions")
}

fn entier(cas: &Value, cle: &str) -> i32 {
    cas[cle]
        .as_i64()
        .and_then(|n| i32::try_from(n).ok())
        .unwrap_or_else(|| panic!("« {cle} » entier attendu"))
}

fn indice(cas: &Value, cle: &str) -> usize {
    usize::try_from(entier(cas, cle)).expect("indice positif")
}

fn texte<'a>(cas: &'a Value, cle: &str) -> &'a str {
    cas[cle]
        .as_str()
        .unwrap_or_else(|| panic!("« {cle} » texte attendu"))
}

fn changement(v: &Value) -> Changement {
    let n = |cle: &str| {
        v.get(cle)
            .and_then(Value::as_i64)
            .and_then(|n| i32::try_from(n).ok())
    };
    Changement {
        couleur: n("couleur"),
        cran: n("cran"),
        surligneur: n("surligneur"),
        taille_pt: n("taillePt"),
        ..Changement::default()
    }
}

fn bloc_ou_rien(v: &Value) -> Option<Block> {
    (!v.is_null()).then(|| serde_json::from_value(v.clone()).expect("bloc"))
}

/// Champs inconnus d'une portion, d'après un objet JSON.
fn inconnus(v: Value) -> ChampsInconnus {
    match v {
        Value::Object(m) => m,
        _ => panic!("objet attendu"),
    }
}

fn police() -> ChampsInconnus {
    inconnus(json!({ "police": "Mono" }))
}

fn autre_police() -> ChampsInconnus {
    inconnus(json!({ "police": "Serif" }))
}

fn avec(extra: &ChampsInconnus, mut s: StyleSpan) -> StyleSpan {
    s.extra = extra.clone();
    s
}

fn p(start: i32, end: i32) -> StyleSpan {
    StyleSpan::nouvelle(start, end)
}

fn gras(start: i32, end: i32) -> StyleSpan {
    StyleSpan {
        bold: true,
        ..p(start, end)
    }
}

fn paragraphe(texte: &str, spans: Vec<StyleSpan>) -> Block {
    Block {
        id: "b".into(),
        text: texte.into(),
        spans,
        ..Block::default()
    }
}

// ------------------------------------------------------------------ vecteur commun

#[test]
fn vecteur_commun_avec_android() {
    let vecteur = vecteur();
    let cas = vecteur["cas"].as_array().expect("cas[]");
    assert!(cas.len() >= 20, "vecteur incomplet : {} cas", cas.len());
    for c in cas {
        let nom = texte(c, "nom");
        match texte(c, "operation") {
            "remap" => {
                let obtenu =
                    styles::recaler(&portions(&c["portions"]), texte(c, "ancien"), texte(c, "nouveau"));
                assert_eq!(obtenu, portions(&c["attendu"]), "{nom}");
            }
            "normalize" => {
                let obtenu = styles::normaliser(portions(&c["portions"]));
                assert_eq!(obtenu, portions(&c["attendu"]), "{nom}");
            }
            "basculer" => {
                let attribut = Attribut::depuis(texte(c, "attribut")).expect("attribut connu");
                let obtenu = styles::basculer(
                    &portions(&c["portions"]),
                    entier(c, "debut"),
                    entier(c, "fin"),
                    attribut,
                );
                assert_eq!(obtenu, portions(&c["attendu"]), "{nom}");
            }
            "apply" => {
                let obtenu = styles::appliquer(
                    &portions(&c["portions"]),
                    entier(c, "debut"),
                    entier(c, "fin"),
                    &changement(&c["changement"]),
                );
                assert_eq!(obtenu, portions(&c["attendu"]), "{nom}");
            }
            "clear" => {
                let obtenu = styles::effacer(&portions(&c["portions"]), entier(c, "debut"), entier(c, "fin"));
                assert_eq!(obtenu, portions(&c["attendu"]), "{nom}");
            }
            "setCell" => {
                let mut table: TableData = serde_json::from_value(c["table"].clone()).expect("tableau");
                let (l, col) = (indice(c, "ligne"), indice(c, "colonne"));
                table.definir_cellule(l, col, texte(c, "valeur"));
                assert_eq!(
                    table.portions_a(l, col),
                    portions(&c["attendu"]).as_slice(),
                    "{nom}"
                );
                assert_eq!(table.rows[l][col], texte(c, "valeur"), "{nom}");
            }
            "couper" => {
                let bloc: Block = serde_json::from_value(c["bloc"].clone()).expect("bloc");
                let id = bloc.id.clone();
                let (avant, apres) = lignes::couper(bloc, indice(c, "ligne"));
                assert_eq!(avant, bloc_ou_rien(&c["avant"]), "{nom} : première moitié");
                let attendu = bloc_ou_rien(&c["apres"]);
                let id_neuf = c["apresIdNeuf"].as_bool().expect("apresIdNeuf");
                match (apres, attendu) {
                    (None, None) => {}
                    (Some(mut obtenu), Some(mut attendu)) => {
                        if id_neuf {
                            assert_ne!(obtenu.id, id, "{nom} : la seconde moitié a un nouvel id");
                            obtenu.id.clear();
                            attendu.id.clear();
                        }
                        assert_eq!(obtenu, attendu, "{nom} : seconde moitié");
                    }
                    (obtenu, attendu) => panic!("{nom} : seconde moitié {obtenu:?}, attendu {attendu:?}"),
                }
            }
            autre => panic!("{nom} : opération inconnue {autre}"),
        }
    }
}

// ------------------------------------------------------------------ StyleSpan

#[test]
fn portion_a_champ_inconnu_seul_n_est_pas_vide() {
    assert!(!avec(&police(), p(0, 3)).est_vide());
    assert!(
        avec(&police(), p(3, 3)).est_vide(),
        "sans largeur, elle reste vide"
    );
    assert!(p(0, 3).est_vide());
}

#[test]
fn fusion_seulement_si_champs_inconnus_egaux_ordre_indifferent() {
    let a = inconnus(json!({ "futur": { "x": 1, "y": [2, { "z": null }] }, "autre": true }));
    let b = inconnus(json!({ "autre": true, "futur": { "y": [2, { "z": null }], "x": 1 } }));
    // L'ordre d'arrivée est gardé (réécriture fidèle), mais ne compte pas pour la comparaison.
    assert_ne!(a.keys().collect::<Vec<_>>(), b.keys().collect::<Vec<_>>());
    assert!(avec(&a, gras(0, 3)).meme_style_que(&avec(&b, gras(3, 6))));
    assert!(!avec(&police(), gras(0, 3)).meme_style_que(&gras(3, 6)));
    assert!(!avec(&police(), gras(0, 3)).meme_style_que(&avec(&autre_police(), gras(3, 6))));
    // Un tableau dans un autre ordre est une autre valeur.
    let c = inconnus(json!({ "autre": true, "futur": { "x": 1, "y": [{ "z": null }, 2] } }));
    assert!(!avec(&a, gras(0, 3)).meme_style_que(&avec(&c, gras(3, 6))));
    assert_eq!(
        styles::normaliser(vec![avec(&a, gras(0, 3)), avec(&b, gras(3, 6))]),
        vec![avec(&a, gras(0, 6))]
    );
}

// ------------------------------------------------------------------ mise en forme (Document)

/// Barre rapide et ruban (mode rapide comme vue complète) passent par ces trois méthodes de
/// [`Document`] : `basculer_attribut` (Gras…), `appliquer_changement` (couleur, surligneur,
/// tailles) et `effacer_mise_en_forme`.
#[test]
fn mise_en_forme_par_le_document_garde_les_champs_inconnus() {
    let mut doc = Document::depuis_blocs(vec![paragraphe("abcdef", vec![avec(&police(), p(0, 6))])]);
    let (debut, fin) = (Position::new(0, 0), Position::new(0, 6));

    assert!(doc.basculer_attribut(debut, fin, Attribut::Gras));
    assert_eq!(doc.blocs()[0].spans, vec![avec(&police(), gras(0, 6))]);

    assert!(doc.appliquer_changement(Position::new(0, 2), Position::new(0, 4), &Changement::couleur(5)));
    let spans = &doc.blocs()[0].spans;
    assert_eq!(spans.len(), 3, "{spans:?}");
    assert!(spans.iter().all(|s| s.extra == police() && s.bold), "{spans:?}");
    assert_eq!(spans[1].color_index, Some(5));

    let surligneur = Changement {
        surligneur: Some(4),
        ..Changement::default()
    };
    assert!(doc.appliquer_changement(debut, fin, &surligneur));
    assert!(doc.appliquer_changement(debut, fin, &Changement::taille_pt(14)));
    assert!(doc.blocs()[0].spans.iter().all(|s| s.extra == police()));

    // « Effacer la mise en forme » : tout ce qui se voit part, le champ inconnu reste, et les
    // morceaux redevenus identiques fusionnent.
    assert!(doc.effacer_mise_en_forme(debut, fin));
    assert_eq!(doc.blocs()[0].spans, vec![avec(&police(), p(0, 6))]);
}

#[test]
fn mise_en_forme_ne_donne_pas_de_champ_inconnu_au_texte_voisin() {
    let mut doc = Document::depuis_blocs(vec![paragraphe("abcdef", vec![avec(&police(), p(0, 3))])]);
    assert!(doc.basculer_attribut(Position::new(0, 0), Position::new(0, 6), Attribut::Gras));
    assert_eq!(
        doc.blocs()[0].spans,
        vec![avec(&police(), gras(0, 3)), gras(3, 6)]
    );
    assert!(doc.effacer_mise_en_forme(Position::new(0, 0), Position::new(0, 6)));
    assert_eq!(doc.blocs()[0].spans, vec![avec(&police(), p(0, 3))]);
}

/// Niveau de titre posé puis retiré : le paragraphe garde les champs inconnus de ses portions.
#[test]
fn niveau_de_titre_garde_les_champs_inconnus() {
    let mut doc = Document::depuis_blocs(vec![paragraphe("Titre", vec![avec(&police(), p(0, 5))])]);
    doc.definir_niveau_titre(0, Some(2));
    assert_eq!(lignes::niveau_titre(&doc.blocs()[0]), Some(2));
    assert!(doc.blocs()[0].spans.iter().all(|s| s.extra == police()));
    doc.definir_niveau_titre(0, None);
    assert_eq!(doc.blocs()[0].spans, vec![avec(&police(), p(0, 5))]);
}

// ------------------------------------------------------------------ frappe

/// Frappe dans un paragraphe (rapide et vue complète : `Document::inserer`, `supprimer`,
/// `retour_arriere`).
#[test]
fn frappe_dans_un_paragraphe_garde_les_champs_inconnus() {
    let spans = vec![avec(&police(), gras(0, 2)), gras(4, 6)];
    let mut doc = Document::depuis_blocs(vec![paragraphe("abcdef", spans)]);

    // Une portion qui ne porte qu'un champ inconnu n'est pas jetée à la frappe.
    let mut seul = Document::depuis_blocs(vec![paragraphe("abcdef", vec![avec(&police(), p(0, 3))])]);
    seul.inserer(Position::new(0, 6), "g");
    assert_eq!(seul.blocs()[0].spans, vec![avec(&police(), p(0, 3))]);
    // Le texte tapé juste après la portion en hérite, champ inconnu compris.
    seul.inserer(Position::new(0, 3), "X");
    assert_eq!(seul.blocs()[0].spans, vec![avec(&police(), p(0, 4))]);

    // « cd » effacé : les deux portions se touchent sans fusionner.
    doc.supprimer(Position::new(0, 2), Position::new(0, 4));
    assert_eq!(doc.blocs()[0].text, "abef");
    assert_eq!(
        doc.blocs()[0].spans,
        vec![avec(&police(), gras(0, 2)), gras(2, 4)]
    );
    // Retour arrière dans la seconde : rien ne s'étend.
    doc.retour_arriere(Position::new(0, 3));
    assert_eq!(
        doc.blocs()[0].spans,
        vec![avec(&police(), gras(0, 2)), gras(2, 3)]
    );
}

/// Deux paragraphes recollés (Retour arrière en tête du second) : les portions de chacun gardent
/// leurs champs inconnus et ne fusionnent pas s'ils diffèrent.
#[test]
fn paragraphes_recolles_gardent_les_champs_inconnus_des_portions() {
    let mut second = paragraphe("cd", vec![avec(&autre_police(), gras(0, 2))]);
    second.id = "c".into();
    let mut doc = Document::depuis_blocs(vec![paragraphe("ab", vec![avec(&police(), gras(0, 2))]), second]);
    doc.retour_arriere(Position::new(1, 0));
    assert_eq!(doc.blocs().len(), 1);
    assert_eq!(
        doc.blocs()[0].spans,
        vec![avec(&police(), gras(0, 2)), avec(&autre_police(), gras(2, 4))]
    );
}

/// Frappe dans une cellule (rapide comme vue complète : `TableData::definir_cellule`, appelée
/// par `Document::tableau_mut`).
#[test]
fn frappe_dans_une_cellule_garde_les_champs_inconnus() {
    let mut table = TableData {
        rows: vec![vec!["abcdef".into(), "x".into()]],
        ..TableData::default()
    };
    table.definir_portions_cellule(
        0,
        0,
        vec![avec(&police(), p(0, 3)), avec(&autre_police(), gras(3, 6))],
    );
    let bloc = Block {
        id: "t".into(),
        genre: BlockType::Table,
        table: Some(table),
        ..Block::default()
    };
    let mut doc = Document::depuis_blocs(vec![bloc]);
    let t = doc.tableau_mut(0).expect("tableau");
    t.definir_cellule(0, 0, "abcdefg");
    assert_eq!(
        t.portions_a(0, 0),
        &[avec(&police(), p(0, 3)), avec(&autre_police(), gras(3, 7))]
    );
    // « cd » effacé : pas de fusion entre deux champs inconnus différents.
    t.definir_cellule(0, 0, "abefg");
    assert_eq!(
        t.portions_a(0, 0),
        &[avec(&police(), p(0, 2)), avec(&autre_police(), gras(2, 5))]
    );
}

// ------------------------------------------------------------------ bloc coupé

fn champ_bloc() -> ChampsInconnus {
    inconnus(json!({ "champFutur": "bloc" }))
}

/// Entrée au milieu d'un titre coupe le bloc : la première moitié garde les champs inconnus du
/// bloc, la seconde non ; les portions gardent les leurs.
#[test]
fn entree_dans_un_titre_premiere_moitie_garde_les_champs_du_bloc() {
    let titre = StyleSpan {
        taille_pt: Some(lignes::TAILLES_TITRE[0]),
        ..avec(&police(), gras(0, 6))
    };
    let mut bloc = paragraphe("abcdef", vec![titre.clone()]);
    bloc.extra = champ_bloc();
    let mut doc = Document::depuis_blocs(vec![bloc]);
    assert_eq!(lignes::niveau_titre(&doc.blocs()[0]), Some(1));
    doc.entree(Position::new(0, 3));
    let blocs = doc.blocs();
    assert_eq!(blocs.len(), 2, "{blocs:?}");
    assert_eq!((blocs[0].id.as_str(), blocs[0].text.as_str()), ("b", "abc"));
    assert_eq!(blocs[0].extra, champ_bloc());
    assert_ne!(blocs[1].id, "b");
    assert_eq!(blocs[1].text, "def");
    assert!(blocs[1].extra.is_empty());
    assert_eq!(
        blocs[0].spans,
        vec![StyleSpan {
            end: 3,
            ..titre.clone()
        }]
    );
    assert_eq!(
        blocs[1].spans,
        vec![StyleSpan {
            start: 0,
            end: 3,
            ..titre
        }]
    );
}

/// Tableau inséré au milieu d'un paragraphe : même règle.
#[test]
fn tableau_insere_au_milieu_premiere_moitie_garde_les_champs_du_bloc() {
    let mut bloc = paragraphe("abcdef", vec![avec(&police(), p(0, 6))]);
    bloc.extra = champ_bloc();
    let mut doc = Document::depuis_blocs(vec![bloc]);
    let ligne = doc.inserer_tableau(Position::new(0, 3), TableData::default());
    let blocs = doc.blocs();
    assert_eq!(ligne, 1);
    assert_eq!(blocs.len(), 3, "{blocs:?}");
    assert_eq!((blocs[0].id.as_str(), blocs[0].text.as_str()), ("b", "abc"));
    assert_eq!(blocs[0].extra, champ_bloc());
    assert_eq!(blocs[0].spans, vec![avec(&police(), p(0, 3))]);
    assert_eq!(blocs[1].genre, BlockType::Table);
    assert_eq!(blocs[2].text, "def");
    assert!(blocs[2].extra.is_empty());
    assert_eq!(blocs[2].spans, vec![avec(&police(), p(0, 3))]);
}

/// Réécriture JSON après une frappe : le champ inconnu de la portion est écrit tel quel.
#[test]
fn portion_a_champ_inconnu_reecrite_apres_une_frappe() {
    let bloc: Block = serde_json::from_str(
        r#"{"id":"b","type":"TEXT","text":"abcdef","spans":[{"start":0,"end":3,"police":"Mono"}]}"#,
    )
    .expect("bloc");
    let mut doc = Document::depuis_blocs(vec![bloc]);
    doc.inserer(Position::new(0, 6), "g");
    let ecrit = serde_json::to_string(&doc.blocs()[0]).expect("écriture");
    assert!(ecrit.contains(r#""police":"Mono""#), "{ecrit}");
}
