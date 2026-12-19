//! Vecteurs de test croisés **produits par Rust**, que 36Note Android vérifie (FR-003, FR-004).
//!
//! ```text
//! cargo run -p note36-core --example vecteurs                  (tous les fichiers)
//! cargo run -p note36-core --example vecteurs -- image.json    (seulement ceux nommés)
//! ```
//!
//! Écrit `tests/vecteurs/rust/` au format des vecteurs Android (`tests/vecteurs/LISEZ-MOI.md`) :
//! `chiffrement.json`, `verrou.json`, `note-protegee.json`, `image.json`, `document.json`,
//! `export.json` (FR-016 : un vrai export `echange::exporter`, images lues sur le disque),
//! `coffre.json` (FR-065 : coffres faits par les opérations de protection de Rust). Les
//! sels des verrous, les IV, les clés et identifiants d'images sont tirés au hasard : deux
//! générations diffèrent, chacune est valable. Toutes les données sont inventées.

use std::error::Error;
use std::path::{Path, PathBuf};

use note36_core::chiffrement::{
    self, Cle, ITERATIONS, ITERATIONS_ANCIEN_VERROU, JETON_CONTROLE, depuis_base64, en_base64,
};
use note36_core::echange;
use note36_core::images;
use note36_core::modele::{
    Block, BlockType, ImageRef, Item, ItemType, LockInfo, Note36Document, StyleSpan, TableData,
};
use note36_core::trousseau::Trousseau;
use serde::Serialize;
use serde_json::{Map, Value, json};

type Resultat<T> = Result<T, Box<dyn Error>>;

fn main() -> Resultat<()> {
    let racine = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/vecteurs");
    let android = racine.join("android");
    let sortie = racine.join("rust");
    std::fs::create_dir_all(&sortie)?;

    // Sans argument : tous les fichiers ; sinon seulement ceux nommés (`-- image.json`).
    let demandes: Vec<String> = std::env::args().skip(1).collect();
    let voulu = |nom: &str| demandes.is_empty() || demandes.iter().any(|d| d == nom);
    if voulu("chiffrement.json") {
        ecrire(&sortie, "chiffrement.json", &chiffrement(&android)?)?;
    }
    if voulu("verrou.json") {
        ecrire(&sortie, "verrou.json", &verrous()?)?;
    }
    if voulu("note-protegee.json") {
        ecrire(&sortie, "note-protegee.json", &note_protegee()?)?;
    }
    if voulu("image.json") {
        ecrire(&sortie, "image.json", &image(&android)?)?;
    }
    if voulu("document.json") {
        ecrire(&sortie, "document.json", &document(&android)?)?;
    }
    if voulu("export.json") {
        ecrire(&sortie, "export.json", &export(&android)?)?;
    }
    if voulu("coffre.json") {
        ecrire(&sortie, "coffre.json", &coffre()?)?;
    }
    println!("vecteurs écrits dans tests/vecteurs/rust/");
    Ok(())
}

// ---------------------------------------------------------------- outils

/// Entête commune, comme celle des vecteurs Android.
fn entete(description: &str) -> Map<String, Value> {
    let mut entete = Map::new();
    entete.insert("format".into(), json!(1));
    entete.insert("producteur".into(), json!("36Note Windows"));
    entete.insert("versionWindows".into(), json!(note36_core::VERSION));
    entete.insert("description".into(), json!(description));
    entete.insert(
        "bibliotheques".into(),
        json!({
            "pbkdf2": "pbkdf2 0.12 + sha2 0.10 (RustCrypto)",
            "aesGcm": "aes-gcm 0.10 (RustCrypto)"
        }),
    );
    entete
}

/// JSON mis en page avec 4 espaces, comme les vecteurs Android, fin de ligne finale.
fn mis_en_page<T: Serialize>(valeur: &T) -> Resultat<String> {
    let mut tampon = Vec::new();
    let formateur = serde_json::ser::PrettyFormatter::with_indent(b"    ");
    let mut serialiseur = serde_json::Serializer::with_formatter(&mut tampon, formateur);
    valeur.serialize(&mut serialiseur)?;
    Ok(String::from_utf8(tampon)?)
}

fn ecrire(dossier: &Path, nom: &str, valeur: &Map<String, Value>) -> Resultat<()> {
    let mut texte = mis_en_page(valeur)?;
    texte.push('\n');
    std::fs::write(dossier.join(nom), texte)?;
    Ok(())
}

fn lire_android(dossier: &Path, nom: &str) -> Resultat<Value> {
    let texte = std::fs::read_to_string(dossier.join(nom))?;
    Ok(serde_json::from_str(texte.trim_start_matches('\u{feff}'))?)
}

fn champ<'a>(valeur: &'a Value, nom: &str) -> Resultat<&'a str> {
    valeur[nom]
        .as_str()
        .ok_or_else(|| format!("champ « {nom} » absent").into())
}

// ---------------------------------------------------------------- chiffrement.json

/// Les mêmes mots de passe, sels, itérations et clairs que les cas Android, rechiffrés par Rust
/// (IV neufs) : la clé dérivée doit être la même des deux côtés.
fn chiffrement(android: &Path) -> Resultat<Map<String, Value>> {
    let vecteur = lire_android(android, "chiffrement.json")?;
    let mut cas = Vec::new();
    for un in vecteur["cas"].as_array().ok_or("cas absents")? {
        let mot_de_passe = champ(un, "motDePasse")?;
        let sel = depuis_base64(champ(un, "sel")?)?;
        let iterations = u32::try_from(un["iterations"].as_u64().ok_or("itérations absentes")?)?;
        let clair = depuis_base64(champ(un, "clair")?)?;
        let cle = chiffrement::deriver_cle(mot_de_passe, &sel, iterations);

        let mut sortie = Map::new();
        sortie.insert("nom".into(), json!(champ(un, "nom")?));
        sortie.insert("motDePasse".into(), json!(mot_de_passe));
        sortie.insert("sel".into(), json!(en_base64(&sel)));
        sortie.insert("iterations".into(), json!(iterations));
        sortie.insert("cleDerivee".into(), json!(cle.en_base64()));
        sortie.insert("clair".into(), json!(en_base64(&clair)));
        if let Some(texte) = un["clairTexte"].as_str() {
            sortie.insert("clairTexte".into(), json!(texte));
        }
        sortie.insert("charge".into(), json!(chiffrement::chiffrer(&cle, &clair)?));
        cas.push(Value::Object(sortie));
    }
    let mut fichier = entete(
        "chiffrement::deriver_cle (PBKDF2-HMAC-SHA256, 256 bits) puis chiffrement::chiffrer \
         (AES-256-GCM, IV aléatoire de 12 octets), sur les mots de passe, sels et clairs des cas \
         Android.",
    );
    fichier.insert("cas".into(), Value::Array(cas));
    Ok(fichier)
}

// ---------------------------------------------------------------- verrou.json

fn verrous() -> Resultat<Map<String, Value>> {
    let mut verrous = Vec::new();
    for (nom, bon, mauvais) in [
        ("verrou-ascii", "coffre-pc-fictif-2026", "coffre-pc-fictif-2025"),
        (
            "verrou-accentue",
            "Clé du grenier à l'été",
            "Cle du grenier a l'ete",
        ),
        ("verrou-emoji", "🔐 coffre du PC 😀", "🔐 coffre du PC"),
    ] {
        let (verrou, cle) = chiffrement::creer_verrou(bon)?;
        verrous.push(un_verrou(
            nom,
            bon,
            mauvais,
            &cle,
            serde_json::to_value(&verrou)?,
        )?);
    }

    // Verrou ancien : 120 000 itérations, champ `iterations` absent du texte.
    let (bon, mauvais) = ("ancien-coffre-pc-fictif", "ancien-coffre-pc-fictif!");
    let sel: [u8; 16] = rand::random();
    let cle = chiffrement::deriver_cle(bon, &sel, ITERATIONS_ANCIEN_VERROU);
    let verrou = LockInfo {
        salt: en_base64(&sel),
        check: chiffrement::chiffrer_texte(&cle, JETON_CONTROLE)?,
        biometric: None,
        auto_relock: false,
        iterations: i32::try_from(ITERATIONS_ANCIEN_VERROU)?,
        extra: Map::new(),
    };
    let mut ancien = serde_json::to_value(&verrou)?;
    ancien.as_object_mut().ok_or("verrou")?.remove("iterations");
    verrous.push(un_verrou(
        "verrou-ancien-sans-iterations",
        bon,
        mauvais,
        &cle,
        ancien,
    )?);

    let mut fichier = entete(&format!(
        "chiffrement::creer_verrou : sel aléatoire, {ITERATIONS} itérations, check = chiffré de \
         « {JETON_CONTROLE} » ; le dernier verrou, ancien, n'écrit pas ses itérations (120 000)."
    ));
    fichier.insert("jetonControle".into(), json!(JETON_CONTROLE));
    fichier.insert("verrous".into(), Value::Array(verrous));
    Ok(fichier)
}

fn un_verrou(nom: &str, bon: &str, mauvais: &str, cle: &Cle, lock: Value) -> Resultat<Value> {
    Ok(json!({
        "nom": nom,
        "motDePasse": bon,
        "mauvaisMotDePasse": mauvais,
        "cleDerivee": cle.en_base64(),
        "lockTexte": serde_json::to_string(&lock)?,
        "lock": lock,
    }))
}

// ---------------------------------------------------------------- note-protegee.json

/// Blocs inventés : mise en forme derrière des émojis (indices UTF-16), listes, tableau, image.
fn blocs_inventes() -> Vec<Block> {
    let mut gras = StyleSpan::nouvelle(3, 9);
    gras.bold = true;
    let mut couleur = StyleSpan::nouvelle(0, 2);
    couleur.color_index = Some(5);
    couleur.taille_pt = Some(14);
    let mut tableau = TableData {
        rows: vec![
            vec!["Pièce".into(), "Code".into()],
            vec!["Grenier 🔑".into(), "0000".into()],
        ],
        header_row: true,
        ..TableData::default()
    };
    let mut italique = StyleSpan::nouvelle(0, 7);
    italique.italic = true;
    tableau
        .cell_spans
        .insert(TableData::cle_cellule(1, 0), vec![italique]);
    let mut image = ImageRef::nouvelle(
        "f1000000-0000-4000-8000-000000000001",
        Cle::aleatoire().en_base64(),
    );
    image.mime = "image/png".into();
    image.width = 2;
    image.height = 2;

    vec![
        Block {
            id: "b1000000-0000-4000-8000-000000000001".into(),
            text: "😀 Coffre du PC : code inventé 4321".into(),
            spans: vec![gras],
            alignement: Some("CENTRE".into()),
            ..Block::default()
        },
        Block {
            id: "b1000000-0000-4000-8000-000000000002".into(),
            genre: BlockType::Bullet,
            text: "Été : arroser les plantes".into(),
            spans: vec![couleur],
            ..Block::default()
        },
        Block {
            id: "b1000000-0000-4000-8000-000000000003".into(),
            genre: BlockType::Numbered,
            text: "Deuxième étape".into(),
            ..Block::default()
        },
        Block {
            id: "b1000000-0000-4000-8000-000000000004".into(),
            genre: BlockType::Table,
            table: Some(tableau),
            ..Block::default()
        },
        Block {
            id: "b1000000-0000-4000-8000-000000000005".into(),
            genre: BlockType::Image,
            text: "Légende inventée".into(),
            image: Some(image),
            ..Block::default()
        },
    ]
}

fn note_protegee() -> Resultat<Map<String, Value>> {
    let mot_de_passe = "note-protegee-pc-fictive-🔐";
    let (verrou, cle) = chiffrement::creer_verrou(mot_de_passe)?;
    let blocs = blocs_inventes();
    let blocs_texte = serde_json::to_string(&blocs)?;
    let id = "a1000000-0000-4000-8000-0000000000a1";
    let porteur = Item {
        id: id.into(),
        genre: ItemType::Note,
        title: "Note protégée inventée sur le PC".into(),
        color_index: 4,
        created_at: 1_767_225_600_000,
        lock_owner_id: Some(id.into()),
        lock: Some(verrou),
        ..Item::default()
    };
    // Écriture par le trousseau, comme dans l'application (`encrypted`, `imageIds`).
    let trousseau = Trousseau::nouveau();
    trousseau.ouvrir(id, cle.clone());
    let item = Item {
        updated_at: 1_767_312_000_000,
        ..trousseau.preparer_ecriture(&porteur, blocs.clone())?
    };

    let mut fichier = entete(
        "Item protégé par son propre verrou ; encrypted = chiffré du JSON compact de la liste de \
         blocs (tous les champs écrits, comme le json de NotesRepository).",
    );
    fichier.insert("motDePasse".into(), json!(mot_de_passe));
    fichier.insert("cleDerivee".into(), json!(cle.en_base64()));
    fichier.insert("item".into(), serde_json::to_value(&item)?);
    fichier.insert("itemTexte".into(), json!(serde_json::to_string(&item)?));
    fichier.insert("blocsEnClair".into(), serde_json::to_value(&blocs)?);
    fichier.insert("blocsEnClairTexte".into(), json!(blocs_texte));
    Ok(fichier)
}

// ---------------------------------------------------------------- image.json

/// Le PNG 2 × 2 des vecteurs Android, enregistré par `images::enregistrer_octets` (clé et
/// identifiant neufs) dans un dossier temporaire, dont on relit le fichier `.img`.
fn image(android: &Path) -> Resultat<Map<String, Value>> {
    let vecteur = lire_android(android, "image.json")?;
    let png = depuis_base64(champ(&vecteur, "png")?)?;
    let temporaire =
        std::env::temp_dir().join(format!("note36-vecteurs-{}", note36_core::modele::nouvel_id()));
    let enregistre = images::enregistrer_octets(&temporaire, &png, "image/png", 2, 2).and_then(|reference| {
        let contenu = images::lire_chiffre(&temporaire, &reference.id)?;
        Ok((reference, contenu))
    });
    let _ = std::fs::remove_dir_all(&temporaire);
    let (reference, contenu) = enregistre?;
    let contenu = contenu.ok_or("fichier .img absent")?;

    let mut fichier = entete(
        "Image enregistrée par Rust : clé de 32 octets aléatoire (ImageRef.key), fichier \
         images/<id>.img = texte base64 de iv ‖ chiffré ‖ étiquette.",
    );
    fichier.insert("png".into(), json!(en_base64(&png)));
    fichier.insert("imageRef".into(), serde_json::to_value(&reference)?);
    fichier.insert("imageRefTexte".into(), json!(serde_json::to_string(&reference)?));
    fichier.insert("nomFichier".into(), json!(format!("{}.img", reference.id)));
    fichier.insert("contenuFichierImg".into(), json!(contenu));
    Ok(fichier)
}

// ---------------------------------------------------------------- document.json

/// Champ inconnu ajouté par le PC : Android doit l'ignorer sans rien perdre d'autre.
fn champ_futur(ou: &str) -> Value {
    json!({ "origine": "36Note Windows", "ou": ou, "nombre": 1.5, "liste": [1, "deux", null] })
}

/// Le document Android relu puis réécrit par Rust, avec des champs inconnus ajoutés.
fn document(android: &Path) -> Resultat<Map<String, Value>> {
    let vecteur = lire_android(android, "document.json")?;
    let mut document: Note36Document = serde_json::from_str(champ(&vecteur, "note36Texte")?)?;

    let mut ajouts = Vec::new();
    document
        .extra
        .insert("champFuturPc".into(), champ_futur("document"));
    ajouts.push("document".to_owned());
    if let Some(item) = document.items.first_mut() {
        item.extra.insert("champFuturPc".into(), champ_futur("item"));
        ajouts.push(format!("items[{}]", item.id));
    }
    if let Some(bloc) = document.items.iter_mut().flat_map(|i| i.blocks.iter_mut()).next() {
        bloc.extra.insert("champFuturPc".into(), champ_futur("bloc"));
        ajouts.push(format!("blocks[{}]", bloc.id));
    }
    if let Some(verrou) = document.items.iter_mut().find_map(|i| i.lock.as_mut()) {
        verrou.extra.insert("champFuturPc".into(), champ_futur("lock"));
        ajouts.push("lock du coffre".to_owned());
    }

    let mut fichier = entete(
        "Le .36note de document.json d'Android, relu puis réécrit par Rust, avec un champ inconnu \
         « champFuturPc » ajouté au document, au premier élément, au premier bloc et au verrou du \
         coffre. Lu avec ignoreUnknownKeys, ses items doivent être égaux à ceux d'Android.",
    );
    fichier.insert("note36Texte".into(), json!(mis_en_page(&document)?));
    fichier.insert("note36".into(), serde_json::to_value(&document)?);
    fichier.insert("champsInconnusAjoutes".into(), json!(ajouts));
    fichier.insert("motsDePasse".into(), vecteur["motsDePasse"].clone());
    fichier.insert("blocsEnClair".into(), vecteur["blocsEnClair"].clone());
    Ok(fichier)
}

// ---------------------------------------------------------------- export.json

/// Un vrai export `.36note` par Rust (FR-016) : les éléments du document Android, leurs images
/// posées dans un dossier de données temporaire puis relues par `echange::exporter`.
fn export(android: &Path) -> Resultat<Map<String, Value>> {
    let vecteur = lire_android(android, "document.json")?;
    let document = echange::lire_document(champ(&vecteur, "note36Texte")?)?;
    let donnees = std::env::temp_dir().join(format!("36note-vecteurs-{}", note36_core::modele::nouvel_id()));
    let bilan = echange::installer_images(&donnees, &document);
    let texte = echange::exporter(&donnees, &document.items);
    std::fs::remove_dir_all(&donnees)?;
    if !bilan.refusees.is_empty() {
        return Err(format!("images refusées : {:?}", bilan.refusees).into());
    }
    let texte = texte?;

    let mut fichier = entete(
        "echange::exporter sur les éléments du document.json d'Android, images posées dans un \
         dossier de données puis relues sur le disque (chiffrées) : contenu exact d'un fichier \
         .36note écrit par 36Note Windows.",
    );
    fichier.insert("note36Texte".into(), json!(texte));
    fichier.insert("note36".into(), serde_json::from_str::<Value>(&texte)?);
    fichier.insert("motsDePasse".into(), vecteur["motsDePasse"].clone());
    fichier.insert("blocsEnClair".into(), vecteur["blocsEnClair"].clone());
    Ok(fichier)
}

// ---------------------------------------------------------------- coffre.json

/// Coffres faits par les **opérations de protection** de Rust (FR-065), sur un vrai magasin
/// temporaire, puis exportés en `.36note` : un dossier protégé (`proteger`, 210 000 itérations)
/// avec un sous-dossier, une note entrée dans le coffre après coup (`deplacer` : chiffrée avec
/// sa clé), une note porteuse de son propre verrou rangée dedans (verrou gardé), puis le mot de
/// passe du dossier changé (`changer_mot_de_passe` : tout rechiffré) ; une note en clair à côté.
fn coffre() -> Resultat<Map<String, Value>> {
    use note36_core::magasin::{Emplacement, Magasin};
    use note36_core::operations::Operations;

    const MOT_DE_PASSE_INITIAL: &str = "coffre-pc-initial-invente";
    const MOT_DE_PASSE_DOSSIER: &str = "coffre-pc-change-invente-é🔐";
    const MOT_DE_PASSE_NOTE: &str = "note-a-elle-inventee";

    let donnees = std::env::temp_dir().join(format!("36note-vecteurs-{}", note36_core::modele::nouvel_id()));
    std::fs::create_dir_all(&donnees)?;
    let resultat = (|| -> Resultat<Map<String, Value>> {
        let (magasin, _) = Magasin::ouvrir(Emplacement::dans(&donnees))?;
        let trousseau = Trousseau::nouveau();
        let ops = Operations::new(&magasin, &trousseau);
        let paragraphe = |texte: &str| Block {
            text: texte.into(),
            ..Block::default()
        };
        let mut gras = StyleSpan::nouvelle(0, 6);
        gras.bold = true;
        let dossier = ops.creer_dossier(None, "Coffre inventé du PC", 3)?;
        let sous_dossier = ops.creer_dossier(Some(&dossier), "Sous-dossier inventé", 0)?;
        let a = ops.creer_note(
            Some(&dossier),
            "Note du coffre",
            0,
            vec![
                Block {
                    spans: vec![gras],
                    ..paragraphe("Secret inventé, derrière un émoji 🦊.")
                },
                Block {
                    genre: BlockType::Bullet,
                    ..paragraphe("un\ndeux")
                },
            ],
        )?;
        let b = ops.creer_note(
            Some(&sous_dossier),
            "Note du sous-dossier",
            0,
            vec![Block {
                genre: BlockType::Table,
                table: Some(TableData {
                    rows: vec![
                        vec!["Ville".into(), "Prix".into()],
                        vec!["Lyon".into(), "12 €".into()],
                    ],
                    header_row: true,
                    ..TableData::default()
                }),
                ..Block::default()
            }],
        )?;
        let entree = ops.creer_note(None, "Entrée après coup", 0, vec![paragraphe("Rangée ensuite.")])?;
        let porteuse = ops.creer_note(
            None,
            "Note à son propre mot de passe",
            6,
            vec![paragraphe("À elle seule.")],
        )?;
        ops.creer_note(None, "Note en clair", 0, vec![paragraphe("Lisible par tous.")])?;

        ops.proteger(&dossier, MOT_DE_PASSE_INITIAL, false)?;
        ops.proteger(&porteuse, MOT_DE_PASSE_NOTE, true)?;
        ops.deplacer(&entree, Some(&sous_dossier))?;
        ops.deplacer(&porteuse, Some(&dossier))?;
        ops.changer_mot_de_passe(&dossier, MOT_DE_PASSE_INITIAL, MOT_DE_PASSE_DOSSIER)?;

        let items = magasin.lire()?;
        let mut en_clair = Map::new();
        for id in [&a, &b, &entree, &porteuse] {
            let item = items.iter().find(|i| &i.id == id).ok_or("note absente")?;
            let blocs = trousseau.blocs_de(item).ok_or("note illisible")?;
            en_clair.insert(id.clone(), serde_json::to_value(blocs)?);
        }
        let texte = echange::exporter(&donnees, &items)?;
        let mut fichier = entete(
            "Coffres faits par les opérations de protection de 36Note Windows (FR-065) : \
             Operations::proteger (dossier et note, 210000 itérations), deplacer (une note entre \
             dans le coffre et y est chiffrée ; une note porteuse de son verrou y est rangée telle \
             quelle), changer_mot_de_passe (tout le dossier rechiffré), puis echange::exporter.",
        );
        fichier.insert("note36Texte".into(), json!(texte));
        fichier.insert("note36".into(), serde_json::from_str::<Value>(&texte)?);
        fichier.insert(
            "motsDePasse".into(),
            json!({ dossier: MOT_DE_PASSE_DOSSIER, porteuse: MOT_DE_PASSE_NOTE }),
        );
        fichier.insert("blocsEnClair".into(), Value::Object(en_clair));
        Ok(fichier)
    })();
    std::fs::remove_dir_all(&donnees)?;
    resultat
}
