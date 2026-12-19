//! Tests du modèle : valeurs par défaut, champs inconnus, énumérations, aides, aller-retour.
//! Toutes les données sont inventées.

use std::path::PathBuf;

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use super::*;

fn lire<T: DeserializeOwned>(texte: &str) -> T {
    serde_json::from_str(texte).unwrap()
}

/// Lecture puis réécriture, comparées en `Value`.
fn aller_retour<T: DeserializeOwned + Serialize>(entree: &Value) -> Value {
    let lu: T = serde_json::from_value(entree.clone()).unwrap();
    serde_json::to_value(&lu).unwrap()
}

fn est_uuid(texte: &str) -> bool {
    uuid::Uuid::parse_str(texte).is_ok_and(|u| u.get_version_num() == 4)
}

// ------------------------------------------------------------------ valeurs par défaut

#[test]
fn item_vide_prend_les_valeurs_kotlin() {
    let item: Item = lire("{}");
    assert!(est_uuid(&item.id));
    assert_eq!(item.parent_id, None);
    assert_eq!(item.genre, ItemType::Note);
    assert_eq!(item.title, "");
    assert_eq!(item.color_index, 0);
    assert_eq!(item.created_at, 0);
    assert_eq!(item.updated_at, 0);
    assert_eq!(item.expires_at, None);
    assert!(item.blocks.is_empty());
    assert_eq!(item.encrypted, None);
    assert_eq!(item.lock_owner_id, None);
    assert_eq!(item.lock, None);
    assert!(!item.pinned);
    assert_eq!(item.opened_at, 0);
    assert_eq!(item.position, 0);
    assert!(item.image_ids.is_empty());
    assert!(item.extra.is_empty());
    // Deux éléments lus sans identifiant n'ont pas le même.
    let autre: Item = lire("{}");
    assert_ne!(item.id, autre.id);
}

#[test]
fn bloc_vide_prend_les_valeurs_kotlin() {
    let bloc: Block = lire("{}");
    assert!(est_uuid(&bloc.id));
    assert_eq!(bloc.genre, BlockType::Text);
    assert_eq!(bloc.text, "");
    assert_eq!(bloc.table, None);
    assert!(bloc.spans.is_empty());
    assert_eq!(bloc.image, None);
    assert_eq!(bloc.alignement, None);
    assert!(bloc.extra.is_empty());
}

#[test]
fn portion_minimale_prend_les_valeurs_kotlin() {
    let portion: StyleSpan = lire(r#"{"start":2,"end":5}"#);
    assert_eq!(portion, StyleSpan::nouvelle(2, 5));
    assert_eq!(portion.start, 2);
    assert_eq!(portion.end, 5);
    assert_eq!(portion.color_index, None);
    assert_eq!(portion.size_step, 0);
    assert!(!portion.bold && !portion.italic && !portion.underline && !portion.strike);
    assert_eq!(portion.highlight, None);
    assert_eq!(portion.position, 0);
    assert_eq!(portion.taille_pt, None);
    // start et end sont obligatoires, comme en Kotlin.
    assert!(serde_json::from_str::<StyleSpan>("{}").is_err());
}

#[test]
fn tableau_vide_prend_les_valeurs_kotlin() {
    let tableau: TableData = lire("{}");
    assert_eq!(tableau.rows, vec![vec!["", ""], vec!["", ""]]);
    assert!(tableau.header_row);
    assert!(tableau.cell_spans.is_empty());
    assert_eq!(tableau, TableData::default());
}

#[test]
fn image_minimale_prend_les_valeurs_kotlin() {
    let image: ImageRef = lire(r#"{"id":"img-1","key":"Y2xlZg=="}"#);
    assert_eq!(image, ImageRef::nouvelle("img-1", "Y2xlZg=="));
    assert_eq!(image.mime, "image/jpeg");
    assert_eq!(image.width, 0);
    assert_eq!(image.height, 0);
    assert_eq!(image.scale, 1.0);
    assert_eq!(image.version, 0);
    assert_eq!(image.largeur_telephone, 0.0);
    assert_eq!(image.largeur_pc, 0);
    assert!(serde_json::from_str::<ImageRef>(r#"{"id":"img-1"}"#).is_err());
}

#[test]
fn verrou_minimal_prend_les_valeurs_kotlin() {
    let verrou: LockInfo = lire(r#"{"salt":"c2Vs","check":"dmVyaWY="}"#);
    assert_eq!(verrou.salt, "c2Vs");
    assert_eq!(verrou.check, "dmVyaWY=");
    assert_eq!(verrou.biometric, None);
    assert!(!verrou.auto_relock);
    assert_eq!(verrou.iterations, 120_000);
    assert!(serde_json::from_str::<LockInfo>(r#"{"salt":"c2Vs"}"#).is_err());
}

#[test]
fn document_vide_prend_les_valeurs_kotlin() {
    let document: Note36Document = lire("{}");
    assert_eq!(document.app, "36Note");
    assert_eq!(document.version, 1);
    assert_eq!(document.exported_at, 0);
    assert!(document.items.is_empty());
    assert!(document.images.is_empty());
    assert_eq!(document, Note36Document::default());
}

// ------------------------------------------------------------------ écriture

#[test]
fn ecriture_de_tous_les_champs_nuls_compris_dans_l_ordre_kotlin() {
    let item = Item {
        id: "n1".into(),
        ..Item::default()
    };
    let texte = serde_json::to_string(&item).unwrap();
    assert_eq!(
        texte,
        r#"{"id":"n1","parentId":null,"type":"NOTE","title":"","colorIndex":0,"createdAt":0,"updatedAt":0,"expiresAt":null,"blocks":[],"encrypted":null,"lockOwnerId":null,"lock":null,"pinned":false,"openedAt":0,"position":0,"imageIds":[]}"#
    );

    let bloc = Block {
        id: "b1".into(),
        ..Block::default()
    };
    assert_eq!(
        serde_json::to_string(&bloc).unwrap(),
        r#"{"id":"b1","type":"TEXT","text":"","table":null,"spans":[],"image":null,"alignement":null}"#
    );
    assert_eq!(
        serde_json::to_string(&StyleSpan::nouvelle(0, 3)).unwrap(),
        r#"{"start":0,"end":3,"colorIndex":null,"sizeStep":0,"bold":false,"italic":false,"underline":false,"strike":false,"highlight":null,"position":0,"taillePt":null}"#
    );
    assert_eq!(
        serde_json::to_string(&TableData::default()).unwrap(),
        r#"{"rows":[["",""],["",""]],"headerRow":true,"cellSpans":{}}"#
    );
    assert_eq!(
        serde_json::to_string(&ImageRef::nouvelle("i", "k")).unwrap(),
        r#"{"id":"i","key":"k","mime":"image/jpeg","width":0,"height":0,"scale":1.0,"version":0,"largeurTelephone":0.0,"largeurPc":0}"#
    );
    let verrou: LockInfo = lire(r#"{"salt":"s","check":"c"}"#);
    assert_eq!(
        serde_json::to_string(&verrou).unwrap(),
        r#"{"salt":"s","check":"c","biometric":null,"autoRelock":false,"iterations":120000}"#
    );
    assert_eq!(
        serde_json::to_string(&Note36Document::default()).unwrap(),
        r#"{"app":"36Note","version":1,"exportedAt":0,"items":[],"images":{}}"#
    );
}

// ------------------------------------------------------------------ champs inconnus

fn avec_champ_futur(mut objet: Value) -> Value {
    if let Value::Object(champs) = &mut objet {
        champs.insert("champFutur".into(), json!({"a": [1, 2.5, "é"]}));
    }
    objet
}

fn verifier_champ_futur<T: DeserializeOwned + Serialize>(minimum: Value) {
    let entree = avec_champ_futur(minimum);
    let sortie = aller_retour::<T>(&entree);
    assert_eq!(sortie["champFutur"], json!({"a": [1, 2.5, "é"]}));
    // Relu une seconde fois : toujours là, toujours identique.
    let encore = aller_retour::<T>(&sortie);
    assert_eq!(encore, sortie);
}

#[test]
fn champs_inconnus_conserves_dans_chaque_structure() {
    verifier_champ_futur::<Item>(json!({"id": "n1"}));
    verifier_champ_futur::<Block>(json!({"id": "b1"}));
    verifier_champ_futur::<StyleSpan>(json!({"start": 0, "end": 1}));
    verifier_champ_futur::<TableData>(json!({}));
    verifier_champ_futur::<ImageRef>(json!({"id": "i", "key": "k"}));
    verifier_champ_futur::<LockInfo>(json!({"salt": "s", "check": "c"}));
    verifier_champ_futur::<Note36Document>(json!({}));
    // ItemType et BlockType, des chaînes, ne peuvent pas porter de champ : ils gardent leur
    // valeur inconnue (test suivant).
}

#[test]
fn champs_inconnus_imbriques_conserves() {
    let entree = json!({
        "items": [{
            "id": "n1",
            "blocks": [{
                "id": "b1",
                "type": "TABLE",
                "table": {"rows": [["x"]], "cellSpans": {"0:0": [{"start": 0, "end": 1, "ombre": 3}]}, "bordure": "fine"},
                "image": {"id": "i", "key": "k", "filtre": "sepia"},
                "calque": null
            }],
            "lock": {"salt": "s", "check": "c", "materiel": true},
            "etiquettes": ["a", "b"]
        }],
        "appareil": {"modele": "inventé"}
    });
    let sortie = aller_retour::<Note36Document>(&entree);
    assert_eq!(sortie["appareil"], json!({"modele": "inventé"}));
    let item = &sortie["items"][0];
    assert_eq!(item["etiquettes"], json!(["a", "b"]));
    assert_eq!(item["lock"]["materiel"], json!(true));
    let bloc = &item["blocks"][0];
    assert_eq!(bloc["calque"], Value::Null);
    assert!(bloc.as_object().unwrap().contains_key("calque"));
    assert_eq!(bloc["table"]["bordure"], json!("fine"));
    assert_eq!(bloc["table"]["cellSpans"]["0:0"][0]["ombre"], json!(3));
    assert_eq!(bloc["image"]["filtre"], json!("sepia"));
}

// ------------------------------------------------------------------ énumérations

#[test]
fn enumerations_en_majuscules() {
    for (genre, nom) in [(ItemType::Folder, "FOLDER"), (ItemType::Note, "NOTE")] {
        assert_eq!(serde_json::to_value(&genre).unwrap(), json!(nom));
        assert_eq!(serde_json::from_value::<ItemType>(json!(nom)).unwrap(), genre);
    }
    for (genre, nom) in [
        (BlockType::Text, "TEXT"),
        (BlockType::Bullet, "BULLET"),
        (BlockType::Numbered, "NUMBERED"),
        (BlockType::Table, "TABLE"),
        (BlockType::Image, "IMAGE"),
    ] {
        assert_eq!(serde_json::to_value(&genre).unwrap(), json!(nom));
        assert_eq!(serde_json::from_value::<BlockType>(json!(nom)).unwrap(), genre);
    }
}

#[test]
fn valeur_d_enumeration_inconnue_conservee() {
    let entree = json!({"id": "n1", "type": "CLASSEUR", "blocks": [{"id": "b1", "type": "DESSIN"}]});
    let item: Item = serde_json::from_value(entree.clone()).unwrap();
    assert_eq!(item.genre, ItemType::Inconnu("CLASSEUR".into()));
    assert!(!item.est_dossier() && !item.est_note());
    assert_eq!(item.blocks[0].genre, BlockType::Inconnu("DESSIN".into()));
    let sortie = serde_json::to_value(&item).unwrap();
    assert_eq!(sortie["type"], json!("CLASSEUR"));
    assert_eq!(sortie["blocks"][0]["type"], json!("DESSIN"));
}

#[test]
fn alignement_reconnu_ou_conserve() {
    assert_eq!(Alignement::depuis("CENTRE"), Some(Alignement::Centre));
    assert_eq!(Alignement::depuis("DROITE"), Some(Alignement::Droite));
    assert_eq!(Alignement::depuis("JUSTIFIE"), Some(Alignement::Justifie));
    assert_eq!(Alignement::depuis("GAUCHE"), None);
    assert_eq!(Alignement::depuis("centre"), None);
    for a in [Alignement::Centre, Alignement::Droite, Alignement::Justifie] {
        assert_eq!(Alignement::depuis(a.nom()), Some(a));
    }
    let entree = json!({"id": "b1", "alignement": "DIAGONALE"});
    let sortie = aller_retour::<Block>(&entree);
    assert_eq!(sortie["alignement"], json!("DIAGONALE"));
}

// ------------------------------------------------------------------ types numériques

#[test]
fn flottants_sans_perte() {
    let entree = json!({"id": "i", "key": "k", "scale": 0.35, "largeurTelephone": 0.15});
    let image: ImageRef = serde_json::from_value(entree.clone()).unwrap();
    assert_eq!(image.scale, 0.35_f32);
    assert_eq!(image.largeur_telephone, 0.15_f32);
    let texte = serde_json::to_string(&image).unwrap();
    assert!(texte.contains(r#""scale":0.35,"#), "{texte}");
    assert!(texte.contains(r#""largeurTelephone":0.15,"#), "{texte}");
    // Aussi en `Value` (comparaisons, empreintes) : pas de 0.3499999940395355.
    let valeur = serde_json::to_value(&image).unwrap();
    assert_eq!(valeur["scale"], json!(0.35));
    assert_eq!(valeur["largeurTelephone"], json!(0.15));
    assert_eq!(
        serde_json::to_value(ImageRef::nouvelle("i", "k")).unwrap()["scale"],
        json!(1.0)
    );

    // Même chose à travers les tampons de `flatten` de plusieurs niveaux.
    let document = json!({"items": [{"blocks": [{"type": "IMAGE", "image": entree}]}]});
    let texte = serde_json::to_string(&serde_json::from_value::<Note36Document>(document).unwrap()).unwrap();
    assert!(texte.contains(r#""scale":0.35,"#), "{texte}");
    assert!(texte.contains(r#""largeurTelephone":0.15,"#), "{texte}");
}

#[test]
fn dates_sur_64_bits() {
    let item: Item = lire(r#"{"createdAt":1765000000000,"updatedAt":-1,"expiresAt":9007199254740993}"#);
    assert_eq!(item.created_at, 1_765_000_000_000);
    assert_eq!(item.updated_at, -1);
    assert_eq!(item.expires_at, Some(9_007_199_254_740_993));
    let sortie = serde_json::to_string(&item).unwrap();
    assert!(sortie.contains(r#""expiresAt":9007199254740993,"#));
}

// ------------------------------------------------------------------ aides

#[test]
fn aides_d_element() {
    let dossier = Item {
        genre: ItemType::Folder,
        ..Item::default()
    };
    assert!(dossier.est_dossier() && !dossier.est_note() && !dossier.est_protege());
    let note = Item::default();
    assert!(note.est_note() && !note.est_dossier());

    let verrouille = Item {
        lock: Some(lire(r#"{"salt":"s","check":"c"}"#)),
        ..Item::default()
    };
    assert!(verrouille.est_protege());
    let sous_verrou = Item {
        lock_owner_id: Some("d1".into()),
        ..Item::default()
    };
    assert!(sous_verrou.est_protege());

    let mut dates = Item {
        created_at: 30,
        updated_at: 10,
        opened_at: 20,
        ..Item::default()
    };
    assert_eq!(dates.derniere_activite(), 30);
    dates.updated_at = 50;
    assert_eq!(dates.derniere_activite(), 50);
    dates.opened_at = 70;
    assert_eq!(dates.derniere_activite(), 70);
}

#[test]
fn aides_de_tableau() {
    let tableau: TableData = lire(r#"{"rows":[["a","b","c"],["d","e","f"],["g","h","i"],["j","k","l"]]}"#);
    assert_eq!(tableau.nb_lignes(), 4);
    assert_eq!(tableau.nb_colonnes(), 3);
    let vide = TableData {
        rows: Vec::new(),
        ..TableData::default()
    };
    assert_eq!(vide.nb_lignes(), 0);
    assert_eq!(vide.nb_colonnes(), 0);

    assert_eq!(TableData::cle_cellule(3, 1), "3:1");
    assert_eq!(TableData::analyser_cle("3:1"), Some((3, 1)));
    assert_eq!(TableData::analyser_cle("0:12"), Some((0, 12)));
    assert_eq!(TableData::analyser_cle("x:1"), None);
    assert_eq!(TableData::analyser_cle("3:"), None);
    assert_eq!(TableData::analyser_cle("3"), None);
    assert_eq!(TableData::analyser_cle(""), None);
    assert_eq!(TableData::analyser_cle("-1:0"), None);
    // Comme `parseKey` : la suite est ignorée.
    assert_eq!(TableData::analyser_cle("2:4:9"), Some((2, 4)));
}

#[test]
fn indices_utf16() {
    // « é » : 1 unité, 2 octets.
    assert_eq!(longueur_utf16("é"), 1);
    assert_eq!(utf16_vers_octet("aéb", 0), 0);
    assert_eq!(utf16_vers_octet("aéb", 1), 1);
    assert_eq!(utf16_vers_octet("aéb", 2), 3);
    assert_eq!(utf16_vers_octet("aéb", 3), 4);
    assert_eq!(octet_vers_utf16("aéb", 3), 2);
    assert_eq!(
        octet_vers_utf16("aéb", 2),
        1,
        "au milieu de « é » : début du caractère"
    );

    // « œ » : 1 unité, 2 octets.
    assert_eq!(longueur_utf16("cœur"), 4);
    assert_eq!(utf16_vers_octet("cœur", 2), 3);
    assert_eq!(octet_vers_utf16("cœur", 3), 2);

    // « 😀 » : 2 unités (paire de substitution), 4 octets.
    let texte = "a😀b";
    assert_eq!(longueur_utf16(texte), 4);
    assert_eq!(utf16_vers_octet(texte, 1), 1);
    assert_eq!(
        utf16_vers_octet(texte, 2),
        1,
        "au milieu de la paire : début du caractère"
    );
    assert_eq!(utf16_vers_octet(texte, 3), 5);
    assert_eq!(utf16_vers_octet(texte, 4), 6);
    assert_eq!(utf16_vers_octet(texte, 99), 6, "au-delà : fin du texte");
    assert_eq!(octet_vers_utf16(texte, 1), 1);
    assert_eq!(
        octet_vers_utf16(texte, 3),
        1,
        "au milieu de l'émoji : début du caractère"
    );
    assert_eq!(octet_vers_utf16(texte, 5), 3);
    assert_eq!(octet_vers_utf16(texte, 6), 4);
    assert_eq!(octet_vers_utf16(texte, 99), 4);
    assert_eq!(
        &texte[utf16_vers_octet(texte, 1)..utf16_vers_octet(texte, 3)],
        "😀"
    );

    // Aller-retour sur toutes les frontières de caractères.
    let melange = "Été 😀 cœur 👍🏽 fin";
    for (octet, _) in melange.char_indices() {
        assert_eq!(utf16_vers_octet(melange, octet_vers_utf16(melange, octet)), octet);
    }
    assert_eq!(longueur_utf16(melange), melange.encode_utf16().count());
    assert_eq!(longueur_utf16(""), 0);
    assert_eq!(utf16_vers_octet("", 3), 0);
}

#[test]
fn constantes() {
    assert_eq!(PALETTE_TAILLE, 29);
    assert_eq!(
        TAILLES_POINTS,
        [8, 9, 10, 11, 12, 14, 16, 18, 20, 24, 28, 36, 48, 72]
    );
    assert_eq!(LARGEUR_PC_MAX, 4000);
    assert_eq!(FRACTION_MIN, 0.15);
}

// ------------------------------------------------------------------ document complet

/// Document inventé couvrant tous les types, écrit dans l'ordre de déclaration Kotlin.
fn document_exemple() -> Value {
    serde_json::from_str(
        r#"{
        "app": "36Note",
        "version": 1,
        "exportedAt": 1765612800000,
        "items": [
            {
                "id": "d-maison", "parentId": null, "type": "FOLDER", "title": "Maison",
                "colorIndex": 4, "createdAt": 1765000000000, "updatedAt": 1765000100000,
                "expiresAt": null, "blocks": [], "encrypted": null, "lockOwnerId": null,
                "lock": null, "pinned": true, "openedAt": 1765000200000, "position": 0,
                "imageIds": []
            },
            {
                "id": "d-jardin", "parentId": "d-maison", "type": "FOLDER", "title": "Jardin",
                "colorIndex": 12, "createdAt": 1765000000001, "updatedAt": 1765000000001,
                "expiresAt": null, "blocks": [], "encrypted": null, "lockOwnerId": null,
                "lock": null, "pinned": false, "openedAt": 0, "position": 1, "imageIds": []
            },
            {
                "id": "n-semis", "parentId": "d-jardin", "type": "NOTE", "title": "Semis de printemps",
                "colorIndex": 0, "createdAt": 1765000000002, "updatedAt": 1765000300000,
                "expiresAt": null,
                "blocks": [
                    {
                        "id": "b-texte", "type": "TEXT", "text": "Radis 😀 et carottes, côté sud.",
                        "table": null,
                        "spans": [
                            {"start": 0, "end": 5, "colorIndex": 3, "sizeStep": 2, "bold": true,
                             "italic": true, "underline": true, "strike": true, "highlight": 7,
                             "position": 1, "taillePt": 18},
                            {"start": 6, "end": 8, "colorIndex": null, "sizeStep": -1, "bold": false,
                             "italic": false, "underline": false, "strike": false, "highlight": null,
                             "position": -1, "taillePt": null}
                        ],
                        "image": null, "alignement": "JUSTIFIE"
                    },
                    {
                        "id": "b-puce", "type": "BULLET", "text": "Arroser le soir", "table": null,
                        "spans": [], "image": null, "alignement": null
                    },
                    {
                        "id": "b-num", "type": "NUMBERED", "text": "Pailler en mai", "table": null,
                        "spans": [], "image": null, "alignement": "CENTRE"
                    },
                    {
                        "id": "b-tableau", "type": "TABLE", "text": "",
                        "table": {
                            "rows": [["Légume", "Rang"], ["Radis", "3"], ["Fève", "12"]],
                            "headerRow": true,
                            "cellSpans": {
                                "0:0": [{"start": 0, "end": 6, "colorIndex": null, "sizeStep": 0,
                                         "bold": true, "italic": false, "underline": false,
                                         "strike": false, "highlight": null, "position": 0,
                                         "taillePt": null}],
                                "2:1": [{"start": 0, "end": 2, "colorIndex": 9, "sizeStep": 0,
                                         "bold": false, "italic": false, "underline": false,
                                         "strike": false, "highlight": 2, "position": 0,
                                         "taillePt": 12}]
                            }
                        },
                        "spans": [], "image": null, "alignement": null
                    },
                    {
                        "id": "b-image", "type": "IMAGE", "text": "Plan du potager", "table": null,
                        "spans": [],
                        "image": {"id": "img-potager", "key": "QUJDREVGR0hJSktMTU5PUFFSU1RVVldYWVo0NTY3ODk=",
                                  "mime": "image/png", "width": 1600, "height": 1200, "scale": 0.35,
                                  "version": 2, "largeurTelephone": 0.15, "largeurPc": 640},
                        "alignement": "DROITE"
                    }
                ],
                "encrypted": null, "lockOwnerId": null, "lock": null, "pinned": false,
                "openedAt": 1765000400000, "position": 0, "imageIds": ["img-potager"]
            },
            {
                "id": "n-coffre", "parentId": "d-maison", "type": "NOTE", "title": "Codes du portail",
                "colorIndex": 21, "createdAt": 1765000000003, "updatedAt": 1765000000003,
                "expiresAt": null, "blocks": [],
                "encrypted": "AAECAwQFBgcICQoLZmF1eCBjb250ZW51IGNoaWZmcsOp",
                "lockOwnerId": "n-coffre",
                "lock": {"salt": "c2VsLWludmVudGUtMTY=", "check": "dmVyaWYtaW52ZW50ZWU=",
                         "biometric": "YmlvLWludmVudGVl", "autoRelock": true, "iterations": 210000},
                "pinned": false, "openedAt": 0, "position": 2, "imageIds": ["img-cache"]
            },
            {
                "id": "n-courses", "parentId": null, "type": "NOTE", "title": "Courses de samedi",
                "colorIndex": 28, "createdAt": 1765000000004, "updatedAt": 1765000000004,
                "expiresAt": 1765100000000,
                "blocks": [{"id": "b-c1", "type": "BULLET", "text": "Pain", "table": null, "spans": [],
                            "image": null, "alignement": null}],
                "encrypted": null, "lockOwnerId": null, "lock": null, "pinned": true,
                "openedAt": 0, "position": 3, "imageIds": []
            }
        ],
        "images": {"img-potager": "b2N0ZXRzLWNoaWZmcmVzLWludmVudGVz"}
    }"#,
    )
    .unwrap()
}

#[test]
fn aller_retour_document_complet() {
    let entree = document_exemple();
    let document: Note36Document = serde_json::from_value(entree.clone()).unwrap();
    assert_eq!(document.items.len(), 5);
    assert!(document.items[0].est_dossier());
    assert!(document.items[3].est_protege());
    assert!(
        document.items.iter().all(|i| i.extra.is_empty()),
        "aucun champ inconnu ici"
    );
    let sortie = serde_json::to_value(&document).unwrap();
    assert_eq!(sortie, entree);

    // Écrit en texte compact, puis relu : même document.
    let texte = serde_json::to_string(&document).unwrap();
    let relu: Note36Document = serde_json::from_str(&texte).unwrap();
    assert_eq!(relu, document);
    // L'ordre des champs suit la déclaration Kotlin.
    let attendu = serde_json::to_string(&entree).unwrap();
    assert_eq!(texte, attendu);
}

/// Document produit par le code Kotlin d'Android (FR-002) : activé dès que le fichier existe.
#[test]
fn document_android_relu_a_l_identique() {
    let chemin = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/vecteurs/android/document.json");
    let Ok(texte) = std::fs::read_to_string(&chemin) else {
        eprintln!("document Android absent (FR-002) : test sauté");
        return;
    };
    let vecteur: Value = serde_json::from_str(texte.trim_start_matches('\u{feff}')).unwrap();
    // `note36Texte` : texte exact d'un `.36note` écrit par Android ; `note36` : le même, analysé.
    let note36_texte = vecteur["note36Texte"].as_str().expect("champ note36Texte");
    let entree: Value = serde_json::from_str(note36_texte).unwrap();
    assert_eq!(entree, vecteur["note36"], "les deux formes du vecteur concordent");

    let document: Note36Document = serde_json::from_str(note36_texte).unwrap();
    assert!(!document.items.is_empty());
    assert!(!document.images.is_empty(), "le vecteur porte au moins une image");
    let sortie: Value = serde_json::from_str(&serde_json::to_string(&document).unwrap()).unwrap();
    assert_eq!(sortie, entree);
    // Aucun champ inconnu : Android 1.25 et ce modèle connaissent les mêmes champs.
    for item in &document.items {
        assert!(
            item.extra.is_empty(),
            "champ inconnu dans {} : {:?}",
            item.id,
            item.extra
        );
        for bloc in &item.blocks {
            assert!(
                bloc.extra.is_empty(),
                "champ inconnu dans le bloc {} : {:?}",
                bloc.id,
                bloc.extra
            );
        }
    }
}
