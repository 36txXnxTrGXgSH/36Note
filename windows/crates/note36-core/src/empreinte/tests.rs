//! Tests de l'empreinte canonique (FR-072) et vérification des vecteurs
//! `tests/vecteurs/rust/empreintes.json`.

use super::*;
use crate::chiffrement::vecteurs;
use crate::modele::{Block, BlockType};
use serde_json::json;

fn item(texte: &str) -> Item {
    serde_json::from_str(texte).unwrap()
}

/// Forme canonique attendue d'une note dont seul l'identifiant est donné, écrite à la main.
const MINIMALE: &str = concat!(
    r#"{"blocks":[],"colorIndex":0,"createdAt":0,"encrypted":null,"expiresAt":null,"#,
    r#""id":"n1","imageIds":[],"lock":null,"lockOwnerId":null,"parentId":null,"#,
    r#""pinned":false,"position":0,"title":"","type":"NOTE","updatedAt":0}"#
);

#[test]
fn forme_canonique_ecrite_a_la_main() {
    assert_eq!(forme_canonique(&item(r#"{"id":"n1"}"#)), MINIMALE);
    assert_eq!(empreinte(&item(r#"{"id":"n1"}"#)), empreinte_texte(MINIMALE));
}

#[test]
fn sha256_connus() {
    assert_eq!(
        empreinte_texte(""),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(
        empreinte_texte("abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    let e = empreinte(&item(r#"{"id":"n1"}"#));
    assert_eq!(e.len(), 64);
    assert!(
        e.bytes()
            .all(|o| o.is_ascii_digit() || (b'a'..=b'f').contains(&o))
    );
}

#[test]
fn opened_at_sans_effet() {
    let a = item(r#"{"id":"n1","openedAt":1}"#);
    let b = item(r#"{"id":"n1","openedAt":1799999999999}"#);
    assert_eq!(empreinte(&a), empreinte(&b));
    assert!(!forme_canonique(&a).contains("openedAt"));
    // Un autre champ change l'empreinte.
    let c = item(r#"{"id":"n1","updatedAt":1}"#);
    assert_ne!(empreinte(&a), empreinte(&c));
}

#[test]
fn ordre_des_champs_sans_effet() {
    let a = item(
        r#"{"id":"n","title":"T","pinned":true,"blocks":[{"id":"b","type":"TEXT","text":"x","spans":[{"start":0,"end":1,"bold":true}]}],"zz":{"b":1,"a":2}}"#,
    );
    let b = item(
        r#"{"zz":{"a":2,"b":1},"blocks":[{"spans":[{"bold":true,"end":1,"start":0}],"text":"x","type":"TEXT","id":"b"}],"pinned":true,"title":"T","id":"n"}"#,
    );
    assert_eq!(forme_canonique(&a), forme_canonique(&b));
    assert_eq!(empreinte(&a), empreinte(&b));
}

#[test]
fn ordre_des_elements_d_une_liste_compte() {
    let a = item(r#"{"id":"n","imageIds":["a","b"]}"#);
    let b = item(r#"{"id":"n","imageIds":["b","a"]}"#);
    assert_ne!(empreinte(&a), empreinte(&b));
}

#[test]
fn echappement_des_chaines() {
    let cas = [
        ("simple", r#""simple""#),
        ("\"", r#""\"""#),
        ("\\", r#""\\""#),
        ("/", r#""/""#),
        ("\u{08}\u{0C}\n\r\t", r#""\b\f\n\r\t""#),
        (
            "\u{00}\u{01}\u{0B}\u{1B}\u{1F}",
            r#""\u0000\u0001\u000b\u001b\u001f""#,
        ),
        ("\u{7F}\u{80}\u{2028}\u{FEFF}", "\"\u{7F}\u{80}\u{2028}\u{FEFF}\""),
        ("été 😀 👨‍👩‍👧", "\"été 😀 👨‍👩‍👧\""),
    ];
    for (texte, attendu) in cas {
        assert_eq!(forme_canonique_valeur(&json!(texte)), attendu, "{texte:?}");
    }
}

#[test]
fn cles_triees_par_points_de_code() {
    let valeur = json!({ "😀": 1, "\u{FF61}": 2, "é": 3, "zèbre": 4, "zebra": 5, "Zoo": 6,
                         "": 7, "a": { "y": 1, "x": [ { "d": 1, "c": 2 } ] } });
    assert_eq!(
        forme_canonique_valeur(&valeur),
        "{\"\":7,\"Zoo\":6,\"a\":{\"x\":[{\"c\":2,\"d\":1}],\"y\":1},\"zebra\":5,\"zèbre\":4,\
         \"é\":3,\"\u{FF61}\":2,\"😀\":1}"
    );
}

#[test]
fn nombres_f32() {
    for (valeur, attendu) in [
        (0.0_f32, "0"),
        (-0.0, "0"),
        (0.15, "0.15"),
        (0.35, "0.35"),
        (1.0, "1"),
        (1.5, "1.5"),
        (0.1, "0.1"),
        (0.00001, "0.00001"),
        (123_456_790.0, "123456790"),
        (f32::NAN, "null"),
    ] {
        assert_eq!(ecrire_f32(valeur), attendu, "{valeur}");
    }
    // Relecture : l'écriture canonique redonne le même f32.
    for valeur in [0.15_f32, 0.35, 1.0 / 3.0, f32::MIN_POSITIVE, f32::MAX] {
        assert_eq!(ecrire_f32(valeur).parse::<f32>().unwrap(), valeur);
        assert!(!ecrire_f32(valeur).contains('e'));
    }
}

/// D-023 : valeur exacte arrondie HALF_EVEN à n chiffres, premier n qui se relit.
#[test]
fn ecrire_f32_selon_d023() {
    for (bits, attendu) in [
        // Six écritures de 8 chiffres se relisent (0.53692171 … 0.53692176) : la plus proche.
        (0x3F09_73B4_u32, "0.53692174"),
        // Fractions largeur / largeur d'écran à écriture la plus courte non unique.
        (0x3F10_D463, "0.56574076"),  // 611 / 1080
        (0x3F56_FE1B, "0.83981484"),  // 907 / 1080
        (0x3F07_1111, "0.52760416"),  // 1013 / 1920
        (0x3E88_0F2C, "0.26574075"),  // 287 / 1080
        (0x3DCC_CCD3, "0.100000046"), // 9 chiffres significatifs
        // Égalité parfaite à 8 chiffres : chiffre final pair (Display écrit …313).
        (0x3EB1_0000, "0.34570312"),  // 0.345703125 exactement
        (0x3E02_0000, "0.12695312"),  // 0.126953125 exactement
        (0x3D04_0000, "0.032226562"), // 0.0322265625 exactement
        (0x0000_0001, "0.000000000000000000000000000000000000000000001"),
        (0x7F7F_FFFF, "340282350000000000000000000000000000000"),
        (0xBF09_73B4, "-0.53692174"),
    ] {
        let valeur = f32::from_bits(bits);
        assert_eq!(ecrire_f32(valeur), attendu, "{bits:#010x}");
        assert_eq!(attendu.parse::<f32>().unwrap(), valeur, "{bits:#010x}");
    }
    // 611/1080 calculé comme le ferait un redimensionnement au doigt.
    assert_eq!(ecrire_f32(611.0 / 1080.0), "0.56574076");
    // Les littéraux d'entrée des vecteurs (autres écritures que la canonique) donnent bien ces
    // f32, en passant par le f64 de serde_json comme en lecture directe.
    for (litteral, bits) in [
        ("0.53692171", 0x3F09_73B4_u32),
        ("0.83981482", 0x3F56_FE1B),
        ("0.52760418", 0x3F07_1111),
        ("0.26574076", 0x3E88_0F2C),
        ("0.345703125", 0x3EB1_0000),
    ] {
        let lu: f32 = serde_json::from_str(litteral).unwrap();
        assert_eq!(lu.to_bits(), bits, "{litteral}");
        assert_eq!(litteral.parse::<f32>().unwrap().to_bits(), bits, "{litteral}");
    }
}

#[test]
fn ecrire_f64_selon_d023() {
    for (litteral, attendu) in [
        ("0.30000000000000003", "0.30000000000000004"),
        ("0.38461538461538461", "0.38461538461538464"),
        ("0.14285714285714284", "0.14285714285714285"),
        // 1125899906842624.25 exactement : égalité à 17 chiffres, chiffre final pair.
        ("1125899906842624.25", "1125899906842624.2"),
        ("1125899906842624.75", "1125899906842624.8"),
        ("-2.5", "-2.5"),
    ] {
        let valeur: f64 = litteral.parse().unwrap();
        assert_eq!(ecrire_f64(valeur), attendu, "{litteral}");
        let lu: Value = serde_json::from_str(litteral).unwrap();
        assert_eq!(forme_canonique_valeur(&lu), attendu, "{litteral}");
    }
    // Plus petit f64 (sous-normal) : un seul chiffre, sans exposant.
    assert_eq!(ecrire_f64(f64::from_bits(1)), format!("0.{}5", "0".repeat(323)));
}

#[test]
fn nombres_f64_et_entiers() {
    for (valeur, attendu) in [
        (json!(0), "0"),
        (json!(-42), "-42"),
        (json!(9_007_199_254_740_993_u64), "9007199254740993"),
        (json!(u64::MAX), "18446744073709551615"),
        (json!(2.5), "2.5"),
        (json!(100.0), "100"),
        (json!(-0.0), "0"),
        (json!(0.1 + 0.2), "0.30000000000000004"),
        (json!(1e21), "1000000000000000000000"),
        (json!(1e-7), "0.0000001"),
        (json!(null), "null"),
        (json!(true), "true"),
        (json!(false), "false"),
    ] {
        assert_eq!(forme_canonique_valeur(&valeur), attendu, "{valeur}");
    }
    // Écritures différentes d'une même valeur.
    let lu: Value = serde_json::from_str("[1e2, 100.0, 2.50, 0.10]").unwrap();
    assert_eq!(forme_canonique_valeur(&lu), "[100,100,2.5,0.1]");
}

#[test]
fn flottants_des_images_en_f32() {
    let note = item(
        r#"{"id":"n","blocks":[{"id":"b","type":"IMAGE","image":{"id":"i","key":"k","scale":0.35,"largeurTelephone":0.15}}]}"#,
    );
    let forme = forme_canonique(&note);
    assert!(forme.contains(r#""largeurTelephone":0.15,"#), "{forme}");
    assert!(forme.contains(r#""scale":0.35,"#), "{forme}");
    // Valeurs par défaut écrites.
    let note = item(r#"{"id":"n","blocks":[{"id":"b","type":"IMAGE","image":{"id":"i","key":"k"}}]}"#);
    let forme = forme_canonique(&note);
    assert!(
        forme.contains(
            r#""image":{"height":0,"id":"i","key":"k","largeurPc":0,"largeurTelephone":0,"mime":"image/jpeg","scale":1,"version":0,"width":0}"#
        ),
        "{forme}"
    );
}

#[test]
fn rotation_d_image_change_l_empreinte() {
    let mut note =
        item(r#"{"id":"n","blocks":[{"id":"b","type":"IMAGE","image":{"id":"i","key":"k","version":1}}]}"#);
    let avant = empreinte(&note);
    if let Some(image) = note.blocks[0].image.as_mut() {
        image.version += 1;
    }
    assert_ne!(empreinte(&note), avant);
}

#[test]
fn champs_inconnus_compris() {
    let sans = item(r#"{"id":"n"}"#);
    let avec = item(r#"{"id":"n","champFutur":{"b":[1.0,null],"a":"x"}}"#);
    assert_ne!(empreinte(&sans), empreinte(&avec));
    assert!(forme_canonique(&avec).starts_with(r#"{"blocks":[],"champFutur":{"a":"x","b":[1,null]},"#));
}

#[test]
fn bloc_construit_en_rust() {
    // Un élément construit en mémoire (sans passer par le JSON) a la même empreinte que relu.
    let mut note = Item {
        id: "n".into(),
        title: "Liste".into(),
        ..Item::default()
    };
    note.blocks.push(Block {
        id: "b".into(),
        genre: BlockType::Bullet,
        text: "un".into(),
        ..Block::default()
    });
    let relu: Item = serde_json::from_str(&serde_json::to_string(&note).unwrap()).unwrap();
    assert_eq!(empreinte(&note), empreinte(&relu));
}

/// Les vecteurs `tests/vecteurs/rust/empreintes.json`, écrits par
/// `cargo run -p note36-core --example empreintes`, sont toujours d'accord avec le code.
#[test]
fn vecteurs_rust() {
    let vecteur = vecteurs::lire("rust", "empreintes.json");
    let cas = vecteur["cas"].as_array().unwrap();
    assert!(cas.len() >= 20, "{} cas seulement", cas.len());
    let mut par_nom = std::collections::HashMap::new();
    let mut completes = 0;
    for c in cas {
        let nom = c["nom"].as_str().unwrap();
        let entree = c["entreeTexte"].as_str().unwrap();
        let forme = c["formeCanonique"].as_str().unwrap();
        let attendue = c["empreinte"].as_str().unwrap();
        let note: Item = serde_json::from_str(entree).unwrap();
        assert_eq!(forme_canonique(&note), forme, "forme canonique du cas {nom}");
        assert_eq!(empreinte(&note), attendue, "empreinte du cas {nom}");
        assert_eq!(empreinte_texte(forme), attendue, "SHA-256 du cas {nom}");
        // La forme canonique est un JSON valide qui se relit en le même élément (hors openedAt).
        let relu: Item = serde_json::from_str(forme).unwrap();
        assert_eq!(empreinte(&relu), attendue, "relecture du cas {nom}");
        // Entrée complète : le même résultat sur l'arbre JSON, sans passer par un `Item` (ce que
        // fera Android pour les champs qu'il ne connaît pas).
        if c["entreeComplete"] == json!(true) {
            completes += 1;
            let mut arbre: Value = serde_json::from_str(entree).unwrap();
            if let Value::Object(champs) = &mut arbre {
                champs.remove(CHAMP_IGNORE);
            }
            assert_eq!(forme_canonique_valeur(&arbre), forme, "arbre du cas {nom}");
        }
        if c["champsInconnus"] == json!(true) {
            assert_eq!(c["entreeComplete"], json!(true), "cas {nom} : entrée à compléter");
        }
        if let Some(autre) = c.get("memeEmpreinteQue").and_then(Value::as_str) {
            assert_eq!(par_nom.get(autre), Some(&attendue.to_owned()), "cas {nom}");
        }
        assert!(
            par_nom.insert(nom.to_owned(), attendue.to_owned()).is_none(),
            "{nom} en double"
        );
    }
    assert!(completes >= 3);
}
