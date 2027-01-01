//! Tests de l'export et de l'import `.36note` (FR-016). Notes et mots de passe inventés.

use std::collections::HashMap;

use serde_json::Value;
use zeroize::Zeroizing;

use super::*;
use crate::chiffrement::vecteurs::{lire as lire_vecteur, texte};
use crate::essais::{DossierTemporaire, note};
use crate::modele::{Block, ItemType, LockInfo};
use crate::trousseau::Trousseau;

fn dossier(titre: &str) -> Item {
    Item {
        genre: ItemType::Folder,
        blocks: Vec::new(),
        ..note(titre)
    }
}

fn dans(mut item: Item, parent: &Item) -> Item {
    item.parent_id = Some(parent.id.clone());
    item
}

fn titres(items: &[Item]) -> Vec<&str> {
    items.iter().map(|i| i.title.as_str()).collect()
}

/// Les éléments avec des identifiants remplacés par leur rang : deux listes égales à la
/// numérotation près deviennent égales.
fn sans_ids(items: &[Item]) -> Vec<Item> {
    let rang: HashMap<&str, String> = items
        .iter()
        .enumerate()
        .map(|(n, i)| (i.id.as_str(), format!("e{n}")))
        .collect();
    let renvoi = |id: &Option<String>| {
        id.as_deref()
            .map(|id| rang.get(id).cloned().unwrap_or_else(|| format!("hors:{id}")))
    };
    items
        .iter()
        .map(|i| Item {
            id: rang[i.id.as_str()].clone(),
            parent_id: renvoi(&i.parent_id),
            lock_owner_id: renvoi(&i.lock_owner_id),
            ..i.clone()
        })
        .collect()
}

// ---------------------------------------------------------------- sous_arbre

#[test]
fn sous_arbre_comme_android() {
    let racine = dossier("Racine");
    let carnet = dans(dossier("Carnet"), &racine);
    let a = dans(note("A"), &carnet);
    let sous = dans(dossier("Sous-dossier"), &carnet);
    let b = dans(note("B"), &sous);
    let c = dans(note("C"), &carnet);
    let ailleurs = dans(note("Ailleurs"), &racine);
    let tous = vec![
        racine.clone(),
        b.clone(),
        carnet.clone(),
        a.clone(),
        sous.clone(),
        c.clone(),
        ailleurs.clone(),
    ];

    let export = sous_arbre(&carnet, &tous);
    // L'élément détaché, puis en largeur et dans l'ordre de `tous` : A, Sous-dossier, C, puis B.
    assert_eq!(titres(&export), ["Carnet", "A", "Sous-dossier", "C", "B"]);
    assert_eq!(export[0].parent_id, None);
    assert_eq!(export[1].parent_id.as_deref(), Some(carnet.id.as_str()));
    assert_eq!(export[4].parent_id.as_deref(), Some(sous.id.as_str()));

    // Une note seule : détachée, rien d'autre.
    let seule = sous_arbre(&a, &tous);
    assert_eq!(titres(&seule), ["A"]);
    assert_eq!(seule[0].parent_id, None);
    assert_eq!(
        Item {
            parent_id: a.parent_id.clone(),
            ..seule[0].clone()
        },
        a
    );
}

#[test]
fn sous_arbre_emporte_le_porteur_de_la_protection() {
    let racine = dossier("Racine");
    let mut coffre = dans(dossier("Coffre"), &racine);
    coffre.lock = Some(LockInfo {
        salt: "c2VsIGludmVudMOp".into(),
        check: "amV0b24gaW52ZW50w6k=".into(),
        biometric: None,
        auto_relock: false,
        iterations: 210_000,
        extra: Default::default(),
    });
    coffre.lock_owner_id = Some(coffre.id.clone());
    let mut interieur = dans(dossier("Intérieur"), &coffre);
    interieur.lock_owner_id = Some(coffre.id.clone());
    let mut secrete = dans(note("Secrète"), &interieur);
    secrete.lock_owner_id = Some(coffre.id.clone());
    let tous = vec![racine, coffre.clone(), interieur.clone(), secrete.clone()];

    // La note protégée par un dossier : le porteur vient avec, détaché, et la note y est rangée.
    let export = sous_arbre(&secrete, &tous);
    assert_eq!(titres(&export), ["Coffre", "Secrète"]);
    assert_eq!(export[0].parent_id, None);
    assert_eq!(export[1].parent_id.as_deref(), Some(coffre.id.as_str()));

    // Un dossier protégé par son parent : porteur, dossier, puis ses descendants.
    let export = sous_arbre(&interieur, &tous);
    assert_eq!(titres(&export), ["Coffre", "Intérieur", "Secrète"]);
    assert_eq!(export[1].parent_id.as_deref(), Some(coffre.id.as_str()));

    // Le porteur lui-même : il porte son verrou, rien de plus à emporter.
    let export = sous_arbre(&coffre, &tous);
    assert_eq!(titres(&export), ["Coffre", "Intérieur", "Secrète"]);
    assert_eq!(export[0].parent_id, None);

    // Porteur introuvable : l'élément seul, détaché.
    let mut orpheline = note("Orpheline");
    orpheline.lock_owner_id = Some("porteur-disparu".into());
    assert_eq!(titres(&sous_arbre(&orpheline, &tous)), ["Orpheline"]);
}

// ---------------------------------------------------------------- export

#[test]
fn exporter_emporte_les_images_chiffrees_presentes() {
    let donnees = DossierTemporaire::nouveau();
    let racine = donnees.chemin();
    let mut avec_images = note("Avec images");
    avec_images.image_ids = vec!["image-a".into(), "image-absente".into(), "image-a".into()];
    let mut autre = note("Autre");
    autre.image_ids = vec!["image-b".into(), "../dehors".into()];
    images::reposer_chiffre(racine, "image-a", "Y2hpZmZyw6kgQQ==").unwrap();
    images::reposer_chiffre(racine, "image-b", "Y2hpZmZyw6kgQg==").unwrap();
    images::reposer_chiffre(racine, "image-c", "bm9uIGV4cG9ydMOp").unwrap();
    let items = vec![avec_images, autre];

    let avant = maintenant_ms();
    let texte = exporter(racine, &items).unwrap();
    assert!(texte.starts_with("{\n    \"app\": \"36Note\",\n    \"version\": 1,\n    \"exportedAt\": "));
    assert!(
        texte.contains("\n        {\n            \"id\": "),
        "indentation de 4 espaces"
    );
    assert!(
        !texte.ends_with('\n'),
        "pas de fin de ligne finale, comme kotlinx"
    );
    let document = lire_document(&texte).unwrap();
    assert!(document.exported_at >= avant && document.exported_at <= maintenant_ms());
    assert_eq!(document.items, items, "éléments tels quels, sans renumérotation");
    assert_eq!(
        document.images,
        BTreeMap::from([
            ("image-a".to_owned(), "Y2hpZmZyw6kgQQ==".to_owned()),
            ("image-b".to_owned(), "Y2hpZmZyw6kgQg==".to_owned()),
        ]),
        "contenus chiffrés tels quels ; absente et invalide ignorées, image d'un autre élément exclue"
    );
}

/// « Au fichier près » : le `.36note` d'Android, relu puis réécrit par Rust avec la même date,
/// redonne le même texte — mêmes lignes (ordre des champs, indentation, échappements,
/// flottants) ; seul peut changer l'ordre des clés de `cellSpans` et `images`, écrites triées
/// (`BTreeMap`, D-017) quand Android garde l'ordre d'insertion.
#[test]
fn reecriture_identique_au_fichier_android() {
    let vecteur = lire_vecteur("android", "document.json");
    let original = texte(&vecteur, "note36Texte");
    let document = lire_document(original).unwrap();
    assert!(document.extra.is_empty());
    let reecrit = document_36note(&document.items, &document.images, document.exported_at).unwrap();
    assert_eq!(reecrit.len(), original.len());
    let valeur = |texte: &str| serde_json::from_str::<Value>(texte).unwrap();
    assert_eq!(valeur(&reecrit), valeur(original));
    let lignes = |texte: &str| {
        let mut lignes: Vec<String> = texte.lines().map(str::to_owned).collect();
        lignes.sort();
        lignes
    };
    assert_eq!(
        lignes(&reecrit),
        lignes(original),
        "mêmes lignes, à l'ordre des clés près"
    );
    // Hors de `cellSpans`, l'ordre aussi est le même : les 9 700 premiers caractères (tout
    // jusqu'au premier tableau à portions) sont identiques.
    let commun = reecrit
        .bytes()
        .zip(original.bytes())
        .take_while(|(a, b)| a == b)
        .count();
    assert!(
        original[..commun].contains("\"cellSpans\""),
        "écart seulement dans cellSpans"
    );
}

// ---------------------------------------------------------------- lecture d'un fichier reçu

#[test]
fn lecture_refusee_vide_trop_gros_ou_binaire() {
    assert!(matches!(texte_importe(b""), Err(ErreurEchange::Vide)));
    assert!(matches!(
        texte_importe(&vec![b' '; OCTETS_MAX_IMPORT + 1]),
        Err(ErreurEchange::TropGros)
    ));
    assert!(
        texte_importe(&vec![b' '; OCTETS_MAX_IMPORT]).is_ok(),
        "16 Mio tout juste : accepté"
    );
    assert!(matches!(
        texte_importe(b"{\"app\":\0}"),
        Err(ErreurEchange::PasUneNote)
    ));
    let mut nul_a_la_limite = vec![b' '; SONDE_BINAIRE];
    nul_a_la_limite[SONDE_BINAIRE - 1] = 0;
    assert!(matches!(
        texte_importe(&nul_a_la_limite),
        Err(ErreurEchange::PasUneNote)
    ));
    let mut nul_apres = vec![b' '; SONDE_BINAIRE + 1];
    nul_apres[SONDE_BINAIRE] = 0;
    assert!(
        texte_importe(&nul_apres).is_ok(),
        "seuls les premiers Kio sont sondés"
    );
    // Marque d'ordre d'octets retirée, UTF-8 invalide remplacé.
    assert_eq!(texte_importe(b"\xEF\xBB\xBF{}").unwrap(), "{}");
    assert_eq!(texte_importe(b"a\xFFb").unwrap(), "a\u{FFFD}b");

    let dossier = DossierTemporaire::nouveau();
    let vide = dossier.chemin().join("vide.36note");
    std::fs::write(&vide, b"").unwrap();
    assert!(matches!(lire_fichier(&vide), Err(ErreurEchange::Vide)));
    let gros = dossier.chemin().join("gros.md");
    std::fs::write(&gros, vec![b' '; OCTETS_MAX_IMPORT + 10]).unwrap();
    assert!(matches!(lire_fichier(&gros), Err(ErreurEchange::TropGros)));
    let image = dossier.chemin().join("photo.36note");
    std::fs::write(&image, b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR").unwrap();
    assert!(matches!(lire_fichier(&image), Err(ErreurEchange::PasUneNote)));
    assert!(matches!(
        lire_fichier(&dossier.chemin().join("absent.36note")),
        Err(ErreurEchange::Lecture { .. })
    ));
    assert!(matches!(
        analyser_36note("ce n'est pas du JSON", None),
        Err(ErreurEchange::Illisible(_))
    ));
}

// ---------------------------------------------------------------- import

#[test]
fn renumerotation_comme_parse_note36() {
    let carnet = dossier("Carnet");
    let a = dans(note("A"), &carnet);
    let mut perdu = note("Parent hors du fichier");
    perdu.parent_id = Some("parent-absent".into());
    let mut porteur_absent = note("Porteur hors du fichier");
    porteur_absent.lock_owner_id = Some("porteur-absent".into());
    let mut protegee = dans(note("Protégée par le carnet"), &carnet);
    protegee.lock_owner_id = Some(carnet.id.clone());
    protegee.expires_at = Some(1_800_000_000_000);
    protegee.opened_at = 1_765_000_100_000;
    protegee
        .extra
        .insert("champFuturPc".into(), Value::String("gardé".into()));
    let originaux = vec![carnet.clone(), a, perdu, porteur_absent, protegee];
    let texte = document_36note(&originaux, &BTreeMap::new(), 1).unwrap();

    let importes = analyser_36note(&texte, Some("dossier-cible")).unwrap();
    assert_eq!(importes.len(), originaux.len());
    let ids: HashSet<&str> = importes.iter().map(|i| i.id.as_str()).collect();
    assert_eq!(ids.len(), importes.len(), "identifiants tous distincts");
    for (importe, original) in importes.iter().zip(&originaux) {
        assert_ne!(importe.id, original.id, "renuméroté");
        assert!(uuid::Uuid::try_parse(&importe.id).is_ok());
        assert_eq!(importe.created_at, original.created_at);
        assert_eq!(
            importe.updated_at, original.updated_at,
            "date de modification gardée"
        );
        assert_eq!(importe.blocks, original.blocks);
        assert_eq!(importe.extra, original.extra);
    }
    let [carnet_i, a_i, perdu_i, porteur_absent_i, protegee_i] = importes.as_slice() else {
        panic!("cinq éléments");
    };
    assert_eq!(
        carnet_i.parent_id.as_deref(),
        Some("dossier-cible"),
        "racine du fichier → cible"
    );
    assert_eq!(a_i.parent_id.as_deref(), Some(carnet_i.id.as_str()));
    assert_eq!(
        perdu_i.parent_id.as_deref(),
        Some("dossier-cible"),
        "parent absent → cible"
    );
    assert_eq!(
        porteur_absent_i.lock_owner_id.as_deref(),
        Some(porteur_absent_i.id.as_str()),
        "porteur absent → l'élément lui-même"
    );
    assert_eq!(protegee_i.lock_owner_id.as_deref(), Some(carnet_i.id.as_str()));
    assert_eq!(protegee_i.expires_at, Some(1_800_000_000_000));
    assert_eq!(protegee_i.opened_at, 1_765_000_100_000);
    // À la racine : pas de parent.
    let a_la_racine = analyser_36note(&texte, None).unwrap();
    assert_eq!(a_la_racine[0].parent_id, None);
    assert_eq!(a_la_racine[2].parent_id, None);
    // Deux imports du même fichier : deux jeux d'identifiants différents.
    assert!(a_la_racine.iter().all(|i| !ids.contains(i.id.as_str())));
}

#[test]
fn installer_images_n_ecrase_jamais() {
    let donnees = DossierTemporaire::nouveau();
    let racine = donnees.chemin();
    images::reposer_chiffre(racine, "deja-la", "b3JpZ2luYWw=").unwrap();
    let document = Note36Document {
        images: BTreeMap::from([
            ("deja-la".to_owned(), "cmVtcGxhY2VtZW50".to_owned()),
            ("nouvelle".to_owned(), "bm91dmVsbGU=".to_owned()),
            ("../dehors".to_owned(), "aW50cnVzZQ==".to_owned()),
            ("NUL".to_owned(), "cMOpcmlwaMOpcmlxdWU=".to_owned()),
        ]),
        ..Note36Document::default()
    };
    let bilan = installer_images(racine, &document);
    assert_eq!(
        bilan,
        ImagesInstallees {
            posees: 1,
            deja_presentes: 1,
            refusees: vec!["../dehors".into(), "NUL".into()],
        }
    );
    assert_eq!(
        images::lire_chiffre(racine, "deja-la").unwrap().unwrap(),
        "b3JpZ2luYWw="
    );
    assert_eq!(
        images::lire_chiffre(racine, "nouvelle").unwrap().unwrap(),
        "bm91dmVsbGU="
    );
    assert!(!racine.join("dehors.img").exists());
    // Réinstaller : rien de neuf.
    let bilan = installer_images(racine, &document);
    assert_eq!((bilan.posees, bilan.deja_presentes), (0, 2));
}

/// Le `.36note` d'Android importé : la note du coffre se déchiffre avec le mot de passe des
/// vecteurs, ses images sont lisibles.
#[test]
fn vecteur_android_importe() {
    verifier_import("android", "document.json");
}

/// Le `.36note` produit par l'export Rust (`examples/vecteurs.rs`), relu de même.
#[test]
fn vecteur_rust_export_importe() {
    verifier_import("rust", "export.json");
}

fn verifier_import(origine: &str, nom: &str) {
    let vecteur = lire_vecteur(origine, nom);
    let contenu = texte(&vecteur, "note36Texte");
    let original = lire_document(contenu).unwrap();
    let donnees = DossierTemporaire::nouveau();
    let racine = donnees.chemin();

    let importes = analyser_36note(contenu, None).unwrap();
    let bilan = installer_images(racine, &lire_document(contenu).unwrap());
    assert_eq!(bilan.posees, original.images.len());
    assert!(bilan.posees >= 2 && bilan.refusees.is_empty());
    assert_eq!(
        sans_ids(&importes),
        sans_ids(&original.items),
        "contenu identique hors ids"
    );

    let nouvel = |ancien: &str| -> &Item {
        let rang = original.items.iter().position(|i| i.id == ancien).unwrap();
        &importes[rang]
    };
    let trousseau = Trousseau::nouveau();
    for (ancien, mot) in vecteur["motsDePasse"].as_object().unwrap() {
        let porteur = nouvel(ancien);
        assert_ne!(porteur.id, *ancien);
        trousseau
            .deverrouiller(porteur, Zeroizing::new(mot.as_str().unwrap().to_owned()))
            .unwrap();
    }
    let mut images_lues = 0;
    for (ancien, attendus) in vecteur["blocsEnClair"].as_object().unwrap() {
        let note = nouvel(ancien);
        assert!(note.encrypted.is_some(), "toujours chiffrée après l'import");
        let blocs = trousseau.blocs_de(note).expect("déchiffrée avec le mot de passe");
        assert_eq!(serde_json::to_value(&blocs).unwrap(), *attendus);
        for image in blocs.iter().filter_map(|b: &Block| b.image.as_ref()) {
            let octets = images::lire(racine, image).unwrap();
            assert!(images::ressemble_a_une_image(&octets));
            images_lues += 1;
        }
    }
    assert!(images_lues >= 1, "au moins une image de note protégée lue");
    for image in importes
        .iter()
        .flat_map(|i| &i.blocks)
        .filter_map(|b| b.image.as_ref())
    {
        assert!(images::ressemble_a_une_image(
            &images::lire(racine, image).unwrap()
        ));
    }
}

/// Export Rust → import Rust : même contenu hors identifiants, images comprises.
#[test]
fn aller_retour_rust() {
    let vecteur = lire_vecteur("android", "document.json");
    let android = lire_document(texte(&vecteur, "note36Texte")).unwrap();
    let source = DossierTemporaire::nouveau();
    installer_images(source.chemin(), &android);

    let export = exporter(source.chemin(), &android.items).unwrap();
    let cible = DossierTemporaire::nouveau();
    let document = lire_document(&export).unwrap();
    assert_eq!(document.images, android.images);
    let importes = analyser_36note(&export, None).unwrap();
    assert_eq!(
        installer_images(cible.chemin(), &document).posees,
        android.images.len()
    );
    assert_eq!(sans_ids(&importes), sans_ids(&android.items));
    for id in android.images.keys() {
        assert_eq!(
            images::lire_chiffre(cible.chemin(), id).unwrap(),
            images::lire_chiffre(source.chemin(), id).unwrap()
        );
    }
}

// ---------------------------------------------------------------- nom de fichier

#[test]
fn nom_de_fichier_comme_safe_file_name() {
    for (titre, attendu) in [
        ("Liste de courses", "Liste_de_courses.36note"),
        ("", "note.36note"),
        ("   ", "note.36note"),
        ("!!!", "note.36note"),
        ("  ¿Qué? ** ", "Qué.36note"),
        ("Été 2026 — bilan", "Été_2026__bilan.36note"),
        ("a/b\\c:d*e", "abcde.36note"),
        ("Rendez-vous_du 3", "Rendez-vous_du_3.36note"),
        ("Courses 🛒 du samedi", "Courses__du_samedi.36note"),
        ("东京 ノート", "东京_ノート.36note"),
        ("CON", "CON_.36note"),
        ("nul", "nul_.36note"),
        ("COM10", "COM10.36note"),
    ] {
        assert_eq!(nom_de_fichier_sur(titre, EXTENSION), attendu, "{titre:?}");
    }
    assert_eq!(nom_de_fichier_sur("Recette", "md"), "Recette.md");
    let long = "x".repeat(80);
    assert_eq!(nom_de_fichier_sur(&long, "md"), format!("{}.md", "x".repeat(60)));
    // 60 unités UTF-16 : 30 lettres hors du plan de base, jamais coupées en deux.
    let hors_bmp = "𝐀".repeat(40);
    assert_eq!(
        nom_de_fichier_sur(&hors_bmp, "md"),
        format!("{}.md", "𝐀".repeat(30))
    );
    let impair = format!("a{}", "𝐀".repeat(40));
    assert_eq!(
        nom_de_fichier_sur(&impair, "md"),
        format!("a{}.md", "𝐀".repeat(29))
    );
}

// ---------------------------------------------------------------- sauvegardes lourdes d'images

/// Une seule photo de 13 Mio donne un fichier de plus de 16 Mio (images chiffrées, en base64) :
/// la sauvegarde se relit quand même, image comprise.
#[test]
fn sauvegarde_de_plus_de_16_mio_relue() {
    let source = DossierTemporaire::nouveau();
    let mut photo = b"\x89PNG\r\n\x1a\n".to_vec();
    photo.resize(13 * 1024 * 1024, 7);
    let image = images::enregistrer_octets(source.chemin(), &photo, "image/png", 4000, 3000).unwrap();
    let mut note = note("Photo inventée");
    note.image_ids = vec![image.id.clone()];
    let chemin = source.chemin().join("photos.36Note");
    std::fs::write(&chemin, exporter(source.chemin(), &[note]).unwrap()).unwrap();
    assert!(std::fs::metadata(&chemin).unwrap().len() > OCTETS_MAX_IMPORT as u64);

    let document = lire_document(&lire_fichier(&chemin).unwrap()).unwrap();
    let cible = DossierTemporaire::nouveau();
    assert_eq!(installer_images(cible.chemin(), &document).posees, 1);
    assert!(images::lire(cible.chemin(), &image).unwrap() == photo);
}

/// Au-delà du plafond : refus exact à la lecture, et l'export n'écrit pas un fichier qu'on ne
/// saurait pas relire.
#[test]
fn sauvegarde_trop_grosse_refusee_dans_les_deux_sens() {
    let dossier = DossierTemporaire::nouveau();
    let enorme = dossier.chemin().join("enorme.36note");
    let fichier = File::create(&enorme).unwrap();
    fichier.set_len(OCTETS_MAX_SAUVEGARDE as u64 + 1).unwrap();
    let refus = lire_fichier(&enorme).unwrap_err();
    assert_eq!(
        refus.to_string(),
        "la sauvegarde est trop grosse (plus de 128 Mio)"
    );

    let items = [note("Une note")];
    let taille = exporter(dossier.chemin(), &items).unwrap().len();
    assert!(exporter_au_plus(dossier.chemin(), &items, taille).is_ok());
    let refus = exporter_au_plus(dossier.chemin(), &items, taille - 1).unwrap_err();
    assert!(refus.to_string().contains("trop grosse"), "{refus}");
}
