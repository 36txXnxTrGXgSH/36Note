//! Images des cellules (FR-141, D-064) : format, ordre des identifiants, empreinte, opérations
//! sur les lignes et les colonnes, fusion, note protégée. Données inventées.

use crate::chiffrement::Cle;
use crate::empreinte::{empreinte, forme_canonique};
use crate::fusion::fusionner;
use crate::images;
use crate::modele::{Block, BlockType, ImageRef, Item, TableData};
use crate::trousseau::Trousseau;

/// Note « Inventaire » telle que l'écrit Android 1.27 (vecteur de `ImagesCellulesTest`) : deux
/// images dans la cellule 1:1 (la seconde avec un champ inconnu), une dans 2:1.
const NOTE_ANDROID: &str = concat!(
    r#"{"id":"d064-note","parentId":null,"type":"NOTE","title":"Inventaire","colorIndex":3,"#,
    r#""createdAt":1766400000000,"updatedAt":1766400001000,"expiresAt":null,"blocks":[{"id":"t1","type":"TABLE","#,
    r#""text":"","table":{"rows":[["Objet","Photo"],["Lampe",""],["Vase","bleu"]],"headerRow":true,"cellSpans":{},"#,
    r#""cellImages":{"1:1":[{"id":"11111111-2222-4333-8444-555555555555","key":"AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8=","#,
    r#""mime":"image/png","width":1200,"height":900,"scale":1.0,"version":2,"largeurTelephone":0.4,"largeurPc":320},"#,
    r#"{"id":"66666666-7777-4888-8999-aaaaaaaaaaaa","key":"HyAhIiMkJSYnKCkqKywtLi8wMTIzNDU2Nzg5Ojs8PT4=","mime":"image/jpeg","#,
    r#""width":300,"height":200,"scale":1.0,"version":0,"largeurTelephone":0.0,"largeurPc":0,"alignement":"CENTRE"}],"#,
    r#""2:1":[{"id":"bbbbbbbb-cccc-4ddd-8eee-ffffffffffff","key":"PwBAQUJDREVGR0hJSktMTU5PUFFSU1RVVldYWVpbXF0=","mime":"image/webp","#,
    r#""width":80,"height":80,"scale":1.0,"version":0,"largeurTelephone":0.33333334,"largeurPc":0}]}},"spans":[],"#,
    r#""image":null,"alignement":null}],"encrypted":null,"lockOwnerId":null,"lock":null,"pinned":false,"openedAt":0,"#,
    r#""position":0,"imageIds":["11111111-2222-4333-8444-555555555555","66666666-7777-4888-8999-aaaaaaaaaaaa","#,
    r#""bbbbbbbb-cccc-4ddd-8eee-ffffffffffff"]}"#
);

fn image(id: &str) -> ImageRef {
    let mut i = ImageRef::nouvelle(id, Cle::aleatoire().en_base64());
    i.mime = "image/png".into();
    i.width = 40;
    i.height = 20;
    i
}

fn table(lignes: &[&[&str]]) -> TableData {
    TableData {
        rows: lignes
            .iter()
            .map(|l| l.iter().map(|c| (*c).to_owned()).collect())
            .collect(),
        ..TableData::default()
    }
}

fn ids(t: &TableData) -> Vec<(String, Vec<String>)> {
    t.cell_images
        .iter()
        .map(|(k, v)| (k.clone(), v.iter().map(|i| i.id.clone()).collect()))
        .collect()
}

fn paire(cle: &str, liste: &[&str]) -> (String, Vec<String>) {
    (cle.to_owned(), liste.iter().map(|s| (*s).to_owned()).collect())
}

#[test]
fn la_note_d_android_se_relit_et_se_reecrit_a_l_octet_pres() {
    let item: Item = serde_json::from_str(NOTE_ANDROID).unwrap();
    let t = item.blocks[0].table.as_ref().unwrap();
    assert_eq!(t.images_a(1, 1).len(), 2);
    assert_eq!(t.images_a(1, 1)[0].largeur_pc, 320);
    assert!(
        t.images_a(1, 1)[1].extra.contains_key("alignement"),
        "champ inconnu gardé"
    );
    assert_eq!(serde_json::to_string(&item).unwrap(), NOTE_ANDROID);
    // Même liste d'identifiants qu'Android : lignes, colonnes, ordre de la cellule.
    assert_eq!(images::referencees(&item.blocks), item.image_ids);
    let relu: Item = serde_json::from_str(&serde_json::to_string(&item).unwrap()).unwrap();
    assert_eq!(empreinte(&item), empreinte(&relu));
}

#[test]
fn sans_image_de_cellule_rien_n_est_ecrit() {
    let mut t = table(&[&["a", "b"], &["c", "d"]]);
    let avant = serde_json::to_string(&t).unwrap();
    assert!(!avant.contains("cellImages"));
    assert!(t.ajouter_image_cellule(1, 0, image("x")));
    assert!(
        serde_json::to_string(&t)
            .unwrap()
            .contains(r#""cellImages":{"1:0":[{"id":"x""#)
    );
    t.definir_images_cellule(1, 0, Vec::new());
    assert!(t.cell_images.is_empty(), "jamais de liste vide");
    assert_eq!(serde_json::to_string(&t).unwrap(), avant);
    // Hors du tableau : refusé.
    assert!(!t.ajouter_image_cellule(5, 0, image("y")));
    assert!(t.cell_images.is_empty());
}

#[test]
fn identifiants_dans_l_ordre_de_la_note_puis_par_ligne_et_colonne() {
    let mut t = table(&[
        &["a", "b"],
        &["c", "d"],
        &["e", "f"],
        &["g", "h"],
        &["i", "j"],
        &["k", "l"],
        &["m", "n"],
        &["o", "p"],
        &["q", "r"],
        &["s", "t"],
        &["u", "v"],
    ]);
    // « 10:0 » avant « 2:1 » en ordre de chaînes ; l'ordre de D-064 est numérique.
    t.ajouter_image_cellule(10, 0, image("c-10-0"));
    t.ajouter_image_cellule(2, 1, image("c-2-1-a"));
    t.ajouter_image_cellule(2, 1, image("c-2-1-b"));
    t.ajouter_image_cellule(2, 0, image("c-2-0"));
    t.cell_images.insert("illisible".into(), vec![image("perdue")]);
    let blocs = vec![
        Block {
            id: "t".into(),
            genre: BlockType::Table,
            table: Some(t),
            ..Block::default()
        },
        Block {
            id: "i".into(),
            genre: BlockType::Image,
            image: Some(image("bloc")),
            ..Block::default()
        },
    ];
    // Ordre de la note, comme `idsDesImages` d'Android 1.27 : le tableau (premier bloc) avant
    // l'image du bloc suivant.
    assert_eq!(
        images::referencees(&blocs),
        ["c-2-0", "c-2-1-a", "c-2-1-b", "c-10-0", "bloc"]
    );
    // Et une image placée avant le tableau passe devant ses cellules.
    let inverse: Vec<Block> = blocs.iter().rev().cloned().collect();
    assert_eq!(
        images::referencees(&inverse),
        ["bloc", "c-2-0", "c-2-1-a", "c-2-1-b", "c-10-0"]
    );
}

#[test]
fn les_images_suivent_leur_cellule() {
    let mut t = table(&[&["titre", "photo"], &["b", "2"], &["a", "1"]]);
    t.ajouter_image_cellule(1, 1, image("deux"));
    t.ajouter_image_cellule(2, 0, image("a"));
    t.inserer_ligne(1);
    assert_eq!(ids(&t), [paire("2:1", &["deux"]), paire("3:0", &["a"])]);
    t.inserer_colonne(0);
    assert_eq!(ids(&t), [paire("2:2", &["deux"]), paire("3:1", &["a"])]);
    t.supprimer_colonne(0);
    t.supprimer_ligne(1);
    assert_eq!(ids(&t), [paire("1:1", &["deux"]), paire("2:0", &["a"])]);
    // Tri sur la première colonne : « a » monte, son image avec lui.
    t.trier_par_colonne(0, true);
    assert_eq!(t.rows[1][0], "a");
    assert_eq!(ids(&t), [paire("1:0", &["a"]), paire("2:1", &["deux"])]);
    // Ligne supprimée : ses images partent avec elle.
    t.supprimer_ligne(1);
    assert_eq!(ids(&t), [paire("1:1", &["deux"])]);
}

#[test]
fn empreinte_des_images_de_cellule_comme_celle_d_un_bloc() {
    let mut i = image("img");
    i.largeur_telephone = 0.15;
    i.scale = 0.35;
    let mut t = table(&[&["a"]]);
    t.ajouter_image_cellule(0, 0, i.clone());
    let note = |blocs| Item {
        id: "n".into(),
        blocks: blocs,
        ..Item::default()
    };
    let item = note(vec![Block {
        id: "t".into(),
        genre: BlockType::Table,
        table: Some(t),
        ..Block::default()
    }]);
    let forme = forme_canonique(&item);
    // `f32` : 0.15 et 0.35, jamais leur écriture `f64` (0.15000000596046448).
    assert!(forme.contains(r#""largeurTelephone":0.15"#), "{forme}");
    assert!(forme.contains(r#""scale":0.35"#), "{forme}");
    assert!(!forme.contains("0.1500000"), "{forme}");
    let bloc_image = note(vec![Block {
        id: "i".into(),
        genre: BlockType::Image,
        image: Some(i),
        ..Block::default()
    }]);
    assert!(forme_canonique(&bloc_image).contains(r#""largeurTelephone":0.15"#));
}

fn note_tableau(t: TableData) -> Item {
    Item {
        id: "n".into(),
        title: "Inventaire".into(),
        blocks: vec![Block {
            id: "t".into(),
            genre: BlockType::Table,
            table: Some(t),
            ..Block::default()
        }],
        ..Item::default()
    }
}

#[test]
fn fusion_cellule_par_cellule() {
    let base = table(&[&["Objet", "Photo"], &["Lampe", ""], &["Vase", ""]]);
    // Le téléphone met une image dans la lampe ; le PC dans le vase, et change le texte de la
    // lampe : rien ne se perd.
    let mut tel = base.clone();
    tel.ajouter_image_cellule(1, 1, image("lampe"));
    let mut pc = base.clone();
    pc.ajouter_image_cellule(2, 1, image("vase"));
    pc.definir_cellule(1, 0, "Lampe de bureau");
    let f = fusionner(
        Some(&note_tableau(base.clone())),
        &note_tableau(tel.clone()),
        &note_tableau(pc),
    );
    assert!(f.est_complete(), "{:?}", f.points_bloquants);
    let t = f.blocs[0].table.as_ref().unwrap();
    assert_eq!(t.rows[1][0], "Lampe de bureau");
    assert_eq!(ids(t), [paire("1:1", &["lampe"]), paire("2:1", &["vase"])]);
    // Les deux côtés posent une image différente dans la même cellule : conflit de cellule.
    let mut pc = base.clone();
    pc.ajouter_image_cellule(1, 1, image("autre"));
    let f = fusionner(Some(&note_tableau(base)), &note_tableau(tel), &note_tableau(pc));
    assert!(!f.est_complete());
}

#[test]
fn note_protegee_la_cle_d_une_image_de_cellule_reste_chiffree() {
    let trousseau = Trousseau::nouveau();
    let cle = Cle::aleatoire();
    trousseau.ouvrir("coffre", cle.clone());
    let porteuse = Item {
        id: "note".into(),
        lock_owner_id: Some("coffre".into()),
        encrypted: Some(crate::trousseau::encoder_blocs(&cle, &[]).unwrap()),
        ..Item::default()
    };
    let mut t = table(&[&["secret"]]);
    let i = image("img-cellule");
    let cle_image = i.key.clone();
    t.ajouter_image_cellule(0, 0, i);
    let blocs = vec![Block {
        id: "t".into(),
        genre: BlockType::Table,
        table: Some(t),
        ..Block::default()
    }];
    let ecrit = trousseau.preparer_ecriture(&porteuse, blocs.clone()).unwrap();
    let json = serde_json::to_string(&ecrit).unwrap();
    assert!(!json.contains(&cle_image), "clé d'image en clair");
    assert!(!json.contains("cellImages"));
    assert_eq!(ecrit.image_ids, ["img-cellule"]);
    assert_eq!(trousseau.blocs_de(&ecrit).unwrap(), blocs);
}

/// Le vecteur croisé `images-de-cellule` d'`empreintes.json` (vérifié par Android) : ses
/// `imageIds` sont ceux que Rust calcule.
#[test]
fn vecteur_croise_images_de_cellule() {
    let vecteur = crate::chiffrement::vecteurs::lire("rust", "empreintes.json");
    let cas = vecteur["cas"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["nom"] == "images-de-cellule")
        .unwrap();
    let item: Item = serde_json::from_str(cas["entreeTexte"].as_str().unwrap()).unwrap();
    assert_eq!(images::referencees(&item.blocks), item.image_ids);
    assert_eq!(empreinte(&item), cas["empreinte"].as_str().unwrap());
}

#[test]
fn exports_markdown_et_html_marquent_les_images() {
    let mut t = table(&[&["Objet", "Photo"], &["Lampe", ""]]);
    t.ajouter_image_cellule(1, 1, image("a"));
    t.ajouter_image_cellule(1, 0, image("b"));
    let blocs = vec![Block {
        id: "t".into(),
        genre: BlockType::Table,
        table: Some(t.clone()),
        ..Block::default()
    }];
    let md = crate::markdown::blocs_vers_markdown(&blocs);
    assert!(
        md.contains("| Lampe *(image : Image)* | *(image : Image)* |"),
        "{md}"
    );
    let html = crate::copie_tableau::vers_html(&t, |_| String::new());
    assert!(
        html.contains("<td>Lampe <em>[image]</em></td><td><em>[image]</em></td>"),
        "{html}"
    );
    // Sans image : rien ne change.
    let sans = table(&[&["a"]]);
    assert!(!crate::copie_tableau::vers_html(&sans, |_| String::new()).contains("image"));
}

/// Copie interne de cellules (revue de FR-141, `collerTableau` d'Android 1.27) : l'extrait garde
/// les images, le collage les pose avec texte et portions, les cases écrasées perdent les leurs.
#[test]
fn extraire_et_coller_des_cellules_avec_leurs_images() {
    use crate::copie_tableau::{Rectangle, coller, coller_tableau, extraire};
    let mut t = table(&[&["a", "b"], &["c", "d"]]);
    t.ajouter_image_cellule(0, 1, image("source"));
    t.ajouter_image_cellule(1, 1, image("cible"));
    let sous = extraire(&t, Rectangle::entre((0, 1), (0, 1)));
    assert_eq!(ids(&sous), [paire("0:0", &["source"])]);
    let mut copie = sous.clone();
    copie.cell_images.get_mut("0:0").unwrap()[0].id = "copie".into();
    coller_tableau(&mut t, 1, 1, &copie).unwrap();
    assert_eq!(t.rows[1][1], "b");
    assert_eq!(
        ids(&t),
        [paire("0:1", &["source"]), paire("1:1", &["copie"])],
        "« cible » écrasée, l'original reste"
    );
    // Au-delà du tableau : il s'agrandit, l'image suit.
    coller_tableau(&mut t, 2, 2, &copie).unwrap();
    assert_eq!(t.images_a(2, 2)[0].id, "copie");
    // Le collage de texte ordinaire ne touche pas aux images des cases.
    coller(
        &mut t,
        0,
        1,
        &[vec![crate::copie_tableau::CelluleCollee::texte("x")]],
    )
    .unwrap();
    assert_eq!(t.rows[0][1], "x");
    assert_eq!(t.images_a(0, 1)[0].id, "source");
}
