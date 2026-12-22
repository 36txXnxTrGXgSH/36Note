//! Vecteurs d'empreintes canoniques **produits par Rust** (FR-072), que 36Note Android reproduit
//! (FR-073).
//!
//! ```text
//! cargo run -p note36-core --example empreintes
//! ```
//!
//! Écrit `tests/vecteurs/rust/empreintes.json` (format décrit dans `tests/vecteurs/LISEZ-MOI.md`).
//! Toutes les données sont inventées ; la sortie est déterministe (aucun tirage au hasard).

use std::error::Error;
use std::path::PathBuf;

use note36_core::empreinte::{empreinte, forme_canonique};
use note36_core::modele::{Item, ItemType};
use serde::Serialize;
use serde_json::{Map, Value, json};

type Resultat<T> = Result<T, Box<dyn Error>>;

/// Un cas : l'entrée telle que reçue (texte JSON), et ce qu'en dit la fiche.
struct Cas {
    nom: &'static str,
    description: &'static str,
    entree: String,
    /// L'entrée porte des champs ou des valeurs d'énumération que l'`Item` d'Android ne garde pas.
    champs_inconnus: bool,
    /// Nom d'un cas précédent qui doit avoir la même empreinte.
    meme_que: Option<&'static str>,
}

fn cas(nom: &'static str, description: &'static str, entree: impl Into<String>) -> Cas {
    Cas {
        nom,
        description,
        entree: entree.into(),
        champs_inconnus: false,
        meme_que: None,
    }
}

/// Entrée complète : l'élément tel que Rust l'écrit (tous les champs), plus `extra` au niveau de
/// l'élément.
fn complet(item: &Item) -> Resultat<Value> {
    Ok(serde_json::to_value(item)?)
}

fn texte(valeur: &Value) -> String {
    valeur.to_string()
}

fn main() -> Resultat<()> {
    let liste = les_cas()?;
    let mut sortie = Vec::new();
    for (indice, c) in liste.iter().enumerate() {
        let item: Item =
            serde_json::from_str(&c.entree).map_err(|e| format!("cas {} : entrée illisible : {e}", c.nom))?;
        let valeur: Value = serde_json::from_str(&c.entree)?;
        let mut objet = Map::new();
        objet.insert("nom".into(), json!(c.nom));
        objet.insert("description".into(), json!(c.description));
        objet.insert("entreeTexte".into(), json!(c.entree));
        objet.insert("entreeComplete".into(), json!(est_complete(&valeur)));
        objet.insert("champsInconnus".into(), json!(c.champs_inconnus));
        if let Some(autre) = c.meme_que {
            let precedent = liste[..indice]
                .iter()
                .find(|p| p.nom == autre)
                .ok_or_else(|| format!("cas {} : {autre} inconnu", c.nom))?;
            let item_precedent: Item = serde_json::from_str(&precedent.entree)?;
            if empreinte(&item_precedent) != empreinte(&item) {
                return Err(format!("cas {} : empreinte différente de {autre}", c.nom).into());
            }
            objet.insert("memeEmpreinteQue".into(), json!(autre));
        }
        objet.insert("formeCanonique".into(), json!(forme_canonique(&item)));
        objet.insert("empreinte".into(), json!(empreinte(&item)));
        sortie.push(Value::Object(objet));
    }

    let mut document = Map::new();
    document.insert("format".into(), json!(1));
    document.insert("producteur".into(), json!("36Note Windows"));
    document.insert("versionWindows".into(), json!(note36_core::VERSION));
    document.insert(
        "description".into(),
        json!(
            "Empreintes canoniques d'éléments (FR-072) : SHA-256 en hexadécimal minuscule du \
             JSON canonique de l'élément sans openedAt. Règle complète : docs/ARCHITECTURE.md, \
             section « Empreinte canonique »."
        ),
    );
    document.insert("cas".into(), Value::Array(sortie));

    let chemin = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/vecteurs/rust/empreintes.json");
    let mut tampon = Vec::new();
    let formateur = serde_json::ser::PrettyFormatter::with_indent(b"    ");
    let mut serialiseur = serde_json::Serializer::with_formatter(&mut tampon, formateur);
    Value::Object(document).serialize(&mut serialiseur)?;
    let mut texte = String::from_utf8(tampon)?;
    texte.push('\n');
    std::fs::write(&chemin, texte)?;
    println!(
        "{} cas écrits dans tests/vecteurs/rust/empreintes.json",
        liste.len()
    );
    Ok(())
}

/// L'entrée porte-t-elle tous les champs, à tous les niveaux (la forme canonique se calcule
/// alors sur l'arbre JSON lui-même, sans passer par un `Item`) ? Vrai quand la relire puis la
/// réécrire n'ajoute aucun champ.
fn est_complete(valeur: &Value) -> bool {
    texte_complet(valeur)
}

fn texte_complet(valeur: &Value) -> bool {
    serde_json::from_value::<Item>(valeur.clone())
        .ok()
        .and_then(|item| serde_json::to_value(&item).ok())
        .is_some_and(|relu| sans_extra_egal(&relu, valeur))
}

fn sans_extra_egal(relu: &Value, entree: &Value) -> bool {
    match (relu, entree) {
        (Value::Object(a), Value::Object(b)) => {
            a.keys().all(|k| b.contains_key(k))
                && a.iter()
                    .all(|(k, v)| b.get(k).is_some_and(|w| sans_extra_egal(v, w)))
        }
        (Value::Array(a), Value::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(v, w)| sans_extra_egal(v, w))
        }
        _ => true,
    }
}

// ---------------------------------------------------------------- les cas

fn les_cas() -> Resultat<Vec<Cas>> {
    let mut liste = Vec::new();

    liste.push(cas(
        "note-minimale",
        "Seul l'identifiant est donné : toutes les valeurs par défaut sont écrites.",
        r#"{"id":"note-minimale"}"#,
    ));

    let mut dossier = Item {
        id: "dossier-racine".into(),
        genre: ItemType::Folder,
        title: "Carnet de voyage".into(),
        color_index: 3,
        created_at: 1_765_000_000_000,
        updated_at: 1_765_000_100_000,
        opened_at: 1_765_000_200_000,
        position: 2,
        ..Item::default()
    };
    liste.push(cas(
        "dossier-racine",
        "Dossier racine (parentId null), entrée complète écrite par Rust.",
        texte(&complet(&dossier)?),
    ));

    dossier.opened_at = 1_799_999_999_999;
    let mut c = cas(
        "dossier-racine-ouvert-plus-tard",
        "Même dossier, openedAt différent : même empreinte (openedAt est retiré).",
        texte(&complet(&dossier)?),
    );
    c.meme_que = Some("dossier-racine");
    liste.push(c);

    liste.push(cas(
        "accents",
        "Titre et texte accentués, ligatures et espaces insécables : écrits tels quels en UTF-8.",
        json!({
            "id": "accents", "parentId": "dossier-racine",
            "title": "Été à Noël — çà et là, cœur, Ærø, straße",
            "blocks": [{ "id": "b1", "type": "TEXT",
                         "text": "Crème brûlée\u{00A0}: 200\u{202F}g de sucre « roux »." }]
        })
        .to_string(),
    ));

    // Mêmes valeurs, clés écrites dans l'ordre inverse (`json!` garde l'ordre d'écriture).
    let mut c = cas(
        "accents-ordre-melange",
        "Les mêmes champs que « accents », dans un autre ordre : même empreinte.",
        json!({
            "blocks": [{ "text": "Crème brûlée\u{00A0}: 200\u{202F}g de sucre « roux ».",
                         "type": "TEXT", "id": "b1" }],
            "title": "Été à Noël — çà et là, cœur, Ærø, straße",
            "parentId": "dossier-racine", "id": "accents"
        })
        .to_string(),
    );
    c.meme_que = Some("accents");
    liste.push(c);

    liste.push(cas(
        "emojis",
        "Émojis hors BMP, séquence ZWJ et drapeau ; portions en indices UTF-16 derrière eux.",
        json!({
            "id": "emojis", "title": "😀 Fête 🎉",
            "blocks": [{ "id": "b1", "type": "TEXT",
                         "text": "👨‍👩‍👧 famille 🇫🇷 drapeau",
                         "spans": [{ "start": 9, "end": 16, "bold": true },
                                   { "start": 22, "end": 29, "italic": true, "colorIndex": 5 }] }]
        })
        .to_string(),
    ));

    liste.push(cas(
        "echappements",
        "Guillemets et barres obliques inverses échappés ; la barre oblique « / » ne l'est pas.",
        json!({
            "id": "echappements",
            "title": "Il a dit : \"chemin C:\\dossier\\fichier\" et a/b",
            "blocks": [{ "id": "b1", "type": "TEXT", "text": "\\\"\\\\ fin" }]
        })
        .to_string(),
    ));

    liste.push(cas(
        "controles",
        "Caractères de contrôle : \\b \\f \\n \\r \\t abrégés, les autres en \\u00xx minuscule ; \
         U+007F, U+2028 et U+FEFF tels quels.",
        json!({
            "id": "controles",
            "title": "nul\u{0000}un\u{0001}échap\u{001B}fin\u{001F}",
            "blocks": [{ "id": "b1", "type": "TEXT",
                         "text": "a\u{0008}b\u{000C}c\nd\re\tf\u{000B}g\u{007F}h\u{2028}i\u{FEFF}j" }]
        })
        .to_string(),
    ));

    for (nom, description, scale, largeur) in [
        (
            "image-defauts",
            "Image sans scale ni largeurTelephone : 1 et 0 par défaut.",
            None,
            None,
        ),
        (
            "image-0-15",
            "largeurTelephone 0.15 (FRACTION_MIN).",
            Some("1"),
            Some("0.15"),
        ),
        (
            "image-0-35",
            "scale 0.35 : pas 0.3499999940395355.",
            Some("0.35"),
            Some("0.5"),
        ),
        (
            "image-1-5",
            "scale 1.5, largeurTelephone 1.",
            Some("1.5"),
            Some("1"),
        ),
        (
            "image-ecritures-longues",
            "scale écrit 1.0 et largeurTelephone 0.350 : canonisés en 1 et 0.35.",
            Some("1.0"),
            Some("0.350"),
        ),
        (
            "image-petite-fraction",
            "largeurTelephone 0.00001 (Kotlin écrirait 1.0E-5) : sans exposant.",
            Some("1"),
            Some("1.0E-5"),
        ),
        (
            "image-zero-negatif",
            "scale -0.0 : s'écrit 0.",
            Some("-0.0"),
            Some("0.0"),
        ),
        // D-023 : flottants « quelconques » dont l'écriture la plus courte n'est pas unique ;
        // l'entrée en donne exprès une autre que la canonique.
        (
            "image-fraction-quelconque",
            "scale = f32 0x3F0973B4, écrit 0.53692171 : six écritures de 8 chiffres se relisent \
             en ce f32 (0.53692171 … 0.53692176) ; D-023 donne 0.53692174. largeurTelephone = \
             611/1080 (0x3F10D463), écrit en double : 0.56574076.",
            Some("0.53692171"),
            Some("0.5657407641410828"),
        ),
        (
            "image-fractions-ecran",
            "scale = 907/1080 (0x3F56FE1B) écrit 0.83981482 → 0.83981484 ; largeurTelephone = \
             1013/1920 (0x3F071111) écrit 0.52760418 → 0.52760416 (écritures non uniques).",
            Some("0.83981482"),
            Some("0.52760418"),
        ),
        (
            "image-neuf-chiffres",
            "scale = f32 0x3DCCCCD3 : 9 chiffres significatifs, 0.100000046 ; largeurTelephone = \
             287/1080 (0x3E880F2C) écrit 0.26574076 → 0.26574075.",
            Some("0.1000000461935997"),
            Some("0.26574076"),
        ),
        (
            "image-egalite-au-pair",
            "Valeurs exactes 0.345703125 (0x3EB10000) et 0.126953125 (0x3E020000) : à 8 chiffres, \
             égalité parfaite entre deux écritures qui se relisent toutes deux ; HALF_EVEN donne \
             0.34570312 et 0.12695312 (Display de Rust et un arrondi « au-dessus » donneraient \
             0.34570313 et 0.12695313).",
            Some("0.345703125"),
            Some("0.126953125"),
        ),
    ] {
        let mut image = format!(
            r#"{{"id":"img-{nom}","key":"QUJDREVGR0hJSktMTU5PUFFSU1RVVldYWVphYmNkZWY=","mime":"image/png","width":640,"height":480,"version":2,"largeurPc":320"#
        );
        if let Some(scale) = scale {
            image.push_str(&format!(r#","scale":{scale}"#));
        }
        if let Some(largeur) = largeur {
            image.push_str(&format!(r#","largeurTelephone":{largeur}"#));
        }
        image.push('}');
        liste.push(cas(
            nom,
            description,
            format!(
                r#"{{"id":"{nom}","title":"Photo","imageIds":["img-{nom}"],"blocks":[{{"id":"b1","type":"IMAGE","text":"Légende","image":{image}}}]}}"#
            ),
        ));
    }

    liste.push(cas(
        "rotation-image",
        "Comme image-0-35 mais version 3 (une rotation) : empreinte différente ; les octets de \
         l'image n'entrent pas dans l'empreinte.",
        r#"{"id":"image-0-35","title":"Photo","imageIds":["img-image-0-35"],"blocks":[{"id":"b1","type":"IMAGE","text":"Légende","image":{"id":"img-image-0-35","key":"QUJDREVGR0hJSktMTU5PUFFSU1RVVldYWVphYmNkZWY=","mime":"image/png","width":640,"height":480,"version":3,"largeurPc":320,"scale":0.35,"largeurTelephone":0.5}}]}"#,
    ));

    liste.push(cas(
        "images-de-cellule",
        "Images dans les cellules d'un tableau (FR-141, D-064) : table.cellImages, clé « ligne:colonne » \
         → liste d'ImageRef dans l'ordre d'affichage ; scale et largeurTelephone selon la règle \
         Float, comme l'image d'un bloc. imageIds dans l'ordre de la note : les images des cellules \
         du tableau (premier bloc) par ligne (10 après 2), colonne et ordre dans la cellule, puis \
         l'image du bloc suivant.",
        concat!(
            r#"{"id":"images-de-cellule","title":"Inventaire","imageIds":["img-2-1-a","img-2-1-b","img-10-0","img-bloc"],"blocks":["#,
            r#"{"id":"t1","type":"TABLE","text":"","table":{"rows":[["Objet","Photo"],["Lampe",""],["Vase","bleu"],["",""],["",""],["",""],["",""],["",""],["",""],["",""],["Table",""]],"headerRow":true,"cellSpans":{},"#,
            r#""cellImages":{"10:0":[{"id":"img-10-0","key":"QUJDREVGR0hJSktMTU5PUFFSU1RVVldYWVphYmNkZWY=","mime":"image/webp","width":80,"height":80,"scale":1.0,"version":0,"largeurTelephone":0.33333334,"largeurPc":0}],"#,
            r#""2:1":[{"id":"img-2-1-a","key":"QUJDREVGR0hJSktMTU5PUFFSU1RVVldYWVphYmNkZWY=","mime":"image/png","width":1200,"height":900,"scale":0.35,"version":2,"largeurTelephone":0.15,"largeurPc":320},"#,
            r#"{"id":"img-2-1-b","key":"QUJDREVGR0hJSktMTU5PUFFSU1RVVldYWVphYmNkZWY=","mime":"image/jpeg","width":300,"height":200,"scale":1.0,"version":0,"largeurTelephone":0.0,"largeurPc":0}]}}},"#,
            r#"{"id":"b2","type":"IMAGE","text":"Légende","image":{"id":"img-bloc","key":"QUJDREVGR0hJSktMTU5PUFFSU1RVVldYWVphYmNkZWY=","mime":"image/png","width":640,"height":480,"version":0,"largeurPc":0,"scale":1.0,"largeurTelephone":0.0}}]}"#
        ),
    ));

    liste.push(cas(
        "nulls-explicites",
        "Valeurs nulles écrites explicitement (parentId, expiresAt, colorIndex et highlight des \
         portions, table, image, alignement).",
        json!({
            "id": "nulls", "parentId": null, "expiresAt": null, "encrypted": null,
            "lock": null, "lockOwnerId": null,
            "blocks": [{ "id": "b1", "type": "TEXT", "text": "x", "table": null, "image": null,
                         "alignement": null,
                         "spans": [{ "start": 0, "end": 1, "colorIndex": null, "highlight": null,
                                     "taillePt": null }] }]
        })
        .to_string(),
    ));

    liste.push(cas(
        "epinglee-temporaire",
        "Note épinglée, temporaire (expiresAt), couleur 28, position négative, dates en ms.",
        json!({
            "id": "temporaire", "parentId": "dossier-racine", "title": "Code du portail",
            "colorIndex": 28, "createdAt": 1_765_432_100_123_i64,
            "updatedAt": 1_765_432_199_999_i64, "expiresAt": 1_766_036_900_123_i64,
            "pinned": true, "position": -4, "openedAt": 1_765_432_200_000_i64,
            "blocks": [{ "id": "b1", "type": "TEXT", "text": "Penser au pain." }]
        })
        .to_string(),
    ));

    liste.push(cas(
        "mise-en-forme-complete",
        "Portion portant tous les attributs ; alignements CENTRE, DROITE, JUSTIFIE.",
        json!({
            "id": "mise-en-forme",
            "blocks": [
                { "id": "b1", "type": "TEXT", "text": "Titre centré", "alignement": "CENTRE",
                  "spans": [{ "start": 0, "end": 5, "colorIndex": 7, "sizeStep": 2,
                              "bold": true, "italic": true, "underline": true, "strike": true,
                              "highlight": 12, "position": 1, "taillePt": 20 },
                            { "start": 6, "end": 12, "position": -1 }] },
                { "id": "b2", "type": "TEXT", "text": "À droite", "alignement": "DROITE" },
                { "id": "b3", "type": "TEXT", "text": "Justifié", "alignement": "JUSTIFIE" }
            ]
        })
        .to_string(),
    ));

    liste.push(cas(
        "listes",
        "Blocs à puces et numérotés.",
        json!({
            "id": "listes", "title": "Courses",
            "blocks": [
                { "id": "b1", "type": "BULLET", "text": "Farine" },
                { "id": "b2", "type": "BULLET", "text": "Œufs" },
                { "id": "b3", "type": "NUMBERED", "text": "Mélanger" },
                { "id": "b4", "type": "NUMBERED", "text": "Cuire 20 min" }
            ]
        })
        .to_string(),
    ));

    liste.push(cas(
        "tableau",
        "Tableau sans ligne d'en-tête, cellules vides, cellSpans aux clés « 0,1 », « 1,0 », « 10,0 » \
         (ordre des points de code : 0,1 < 1,0 < 10,0).",
        json!({
            "id": "tableau",
            "blocks": [{ "id": "b1", "type": "TABLE", "text": "",
                         "table": { "headerRow": false,
                                    "rows": [["Jour", "Menu"], ["Lundi", ""], ["", "Soupe"]],
                                    "cellSpans": { "10,0": [{ "start": 0, "end": 1, "bold": true }],
                                                   "0,1": [{ "start": 0, "end": 4, "italic": true }],
                                                   "1,0": [{ "start": 0, "end": 5, "underline": true }] } } }]
        })
        .to_string(),
    ));

    liste.push(cas(
        "tableau-cles-android",
        "Clés cellSpans au vrai format d'Android « ligne:colonne » (TableData.parseKey) : « 0:1 », \
         « 10:0 », « 1:0 » dans l'ordre des points de code (« : » vient après les chiffres).",
        json!({
            "id": "tableau-cles-android", "title": "Planning",
            "blocks": [{ "id": "b1", "type": "TABLE", "text": "",
                         "table": { "rows": [["Jour", "Tâche"], ["Lundi", "Courses"], ["Mardi", ""],
                                             ["", ""], ["", ""], ["", ""], ["", ""], ["", ""],
                                             ["", ""], ["", ""], ["Jeudi", "Bilan"]],
                                    "cellSpans": { "1:0": [{ "start": 0, "end": 5, "bold": true }],
                                                   "10:0": [{ "start": 0, "end": 5, "colorIndex": 3 }],
                                                   "0:1": [{ "start": 0, "end": 5, "italic": true }] } } }]
        })
        .to_string(),
    ));

    liste.push(cas(
        "dossier-protege",
        "Dossier porteur d'un verrou (sel, contrôle, biométrie factice, 210 000 itérations).",
        json!({
            "id": "coffre", "type": "FOLDER", "title": "Zèbre (coffre)",
            "lockOwnerId": "coffre",
            "lock": { "salt": "c2VsLWludmVudGUtMTIzNA==",
                      "check": "Y29udHJvbGUtaW52ZW50ZS1wYXMtdW4tdnJhaS1jaGlmZnJlbWVudA==",
                      "biometric": "YmlvbWV0cmllLWZhY3RpY2U=", "autoRelock": true,
                      "iterations": 210_000 }
        })
        .to_string(),
    ));

    liste.push(cas(
        "verrou-ancien",
        "Verrou d'avant l'enregistrement des itérations : iterations absent vaut 120 000.",
        json!({
            "id": "ancien", "type": "FOLDER", "title": "Ancien coffre", "lockOwnerId": "ancien",
            "lock": { "salt": "YW5jaWVuLXNlbA==", "check": "YW5jaWVuLWNvbnRyb2xl" }
        })
        .to_string(),
    ));

    liste.push(cas(
        "note-chiffree",
        "Note chiffrée : blocks vide, encrypted = charge base64 (inventée), lockOwnerId = le \
         dossier protégé, une image référencée.",
        json!({
            "id": "secrete", "parentId": "coffre", "title": "Codes", "lockOwnerId": "coffre",
            "encrypted": "AAECAwQFBgcICQoLZmF1c3NlLWNoYXJnZS1pbnZlbnRlZS1wb3VyLWxlcy10ZXN0cw==",
            "blocks": [], "imageIds": ["img-coffre-1"]
        })
        .to_string(),
    ));

    let mut inconnus = complet(&Item {
        id: "champs-inconnus".into(),
        title: "Venue d'une version future".into(),
        ..Item::default()
    })?;
    if let Value::Object(objet) = &mut inconnus {
        objet.insert(
            "champFutur".into(),
            json!({ "zeta": [3, 2.50, 1e2, -0.0, 0.1], "alpha": null, "Beta": true,
                    "grand": 9_007_199_254_740_993_u64, "tresGrand": 18_446_744_073_709_551_615_u64,
                    "negatif": -42 }),
        );
        objet.insert("étiquettes".into(), json!(["été", "\u{0007}cloche"]));
        objet.insert(
            "triCles".into(),
            json!({ "zèbre": 1, "zebra": 2, "Zoo": 3, "é": 4, "😀": 5, "\u{FF61}": 6, "": 7 }),
        );
    }
    let mut c = cas(
        "champs-inconnus",
        "Champs inconnus au niveau de l'élément (gardés par le PC, perdus par Android) : objets \
         imbriqués, nombres 2.50 → 2.5, 1e2 → 100, -0.0 → 0, entiers au-delà de 2^53, clés \
         triées par points de code (U+FF61 avant U+1F600, contrairement à l'ordre UTF-16).",
        texte(&inconnus),
    );
    c.champs_inconnus = true;
    liste.push(c);

    let flottants = complet(&Item {
        id: "champs-inconnus-f64".into(),
        title: "Mesures d'une version future".into(),
        ..Item::default()
    })?;
    // Champ ajouté au texte (et non à l'arbre, que serde_json réécrirait) : les littéraux restent
    // tels quels, chacun une autre écriture de 17 chiffres que la canonique.
    let flottants = texte(&flottants);
    let flottants = format!(
        "{},\"mesures\":[0.30000000000000003,0.38461538461538461,0.14285714285714284,\
         1125899906842624.25]}}",
        flottants.strip_suffix('}').ok_or("objet attendu")?
    );
    let mut c = cas(
        "champs-inconnus-f64",
        "Champ inconnu à nombres f64 « quelconques » (D-023) : 0.30000000000000003 → \
         0.30000000000000004, 0.38461538461538461 → 0.38461538461538464 (six écritures de 17 \
         chiffres possibles), 0.14285714285714284 → 0.14285714285714285, et 1125899906842624.25 \
         (valeur exacte) → 1125899906842624.2 : égalité au pair à 17 chiffres (Display écrirait \
         …624.3).",
        flottants,
    );
    c.champs_inconnus = true;
    liste.push(c);

    let mut c = cas(
        "champs-inconnus-imbriques",
        "Champs inconnus dans un bloc, une portion, un tableau, une image et un verrou ; types \
         d'élément et de bloc inconnus (CARTE, CROQUIS) gardés tels quels.",
        json!({
            "id": "imbriques", "type": "CARTE", "lockOwnerId": "imbriques",
            "lock": { "salt": "c2Vs", "check": "Y2hr", "nouveauKdf": "argon2id" },
            "blocks": [
                { "id": "b1", "type": "CROQUIS", "text": "", "traits": [[0, 0], [1.25, 2]] },
                { "id": "b2", "type": "TEXT", "text": "abc", "retrait": 2,
                  "spans": [{ "start": 0, "end": 3, "police": "Serif" }] },
                { "id": "b3", "type": "TABLE",
                  "table": { "rows": [["a"]], "largeurs": [0.5] } },
                { "id": "b4", "type": "IMAGE",
                  "image": { "id": "i", "key": "a2V5", "filtre": "sépia", "scale": 0.75 } }
            ]
        })
        .to_string(),
    );
    // Entrée complétée par Rust (tous les champs écrits) : Android, qui ne garde pas les champs
    // inconnus dans son `Item`, peut la vérifier sur l'arbre JSON.
    let item: Item = serde_json::from_str(&c.entree)?;
    c.entree = texte(&complet(&item)?);
    c.champs_inconnus = true;
    liste.push(c);

    Ok(liste)
}
