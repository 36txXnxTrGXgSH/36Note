use super::*;
use crate::chiffrement::depuis_base64;
use crate::chiffrement::vecteurs::{en, lire as lire_vecteur, octets, texte};
use crate::essais::DossierTemporaire;

/// PNG 2 × 2 RVB fabriqué à la main (celui des vecteurs Android).
fn png() -> Vec<u8> {
    octets(&lire_vecteur("android", "image.json"), "png")
}

/// Signature suivie de quoi faire 16 octets.
fn avec_signature(debut: &[u8]) -> Vec<u8> {
    let mut octets = debut.to_vec();
    octets.resize(16, 0);
    octets
}

// ---------------------------------------------------------------- identifiants et chemins

#[test]
fn fichier_dans_images_avec_extension_img() {
    let racine = Path::new("donnees");
    let id = "8cd64ea3-93b6-4fa5-aa15-8f9014227bcc";
    assert_eq!(
        fichier(racine, id).unwrap(),
        racine.join("images").join(format!("{id}.img"))
    );
    assert_eq!(dossier(racine), racine.join("images"));
}

#[test]
fn identifiants_dangereux_refuses() {
    let racine = Path::new("donnees");
    let trop_long = "a".repeat(LONGUEUR_ID_MAX + 1);
    for id in [
        "../x",
        "a\\b",
        "a/b",
        "",
        ".",
        "..",
        "a b",
        "é",
        "a.img",
        "C:",
        "a\0",
        trop_long.as_str(),
    ] {
        assert!(!id_valide(id), "{id:?}");
        assert!(
            matches!(fichier(racine, id), Err(ErreurImage::IdInvalide { .. })),
            "{id:?}"
        );
    }
    let (long, uuid) = ("z".repeat(LONGUEUR_ID_MAX), nouvel_id());
    for id in ["a", "A-9", long.as_str(), uuid.as_str()] {
        assert!(id_valide(id), "{id:?}");
    }
}

/// FR-098 : `NUL.img`, `com1.img`… désignent des périphériques sous Windows, pas des fichiers.
#[test]
fn noms_reserves_de_windows_refuses() {
    let dossier = DossierTemporaire::nouveau();
    let racine = dossier.chemin();
    for id in [
        "CON", "con", "PRN", "Aux", "NUL", "nul", "COM1", "com5", "COM9", "LPT1", "lpt9", "Lpt3",
    ] {
        assert!(nom_reserve_windows(id), "{id:?}");
        assert!(!id_valide(id), "{id:?}");
        assert!(
            matches!(fichier(racine, id), Err(ErreurImage::IdInvalide { .. })),
            "{id:?}"
        );
        assert!(
            matches!(
                reposer_chiffre(racine, id, "AAAA"),
                Err(ErreurImage::IdInvalide { .. })
            ),
            "{id:?}"
        );
        let reference = ImageRef::nouvelle(id, Cle::aleatoire().en_base64());
        assert!(matches!(
            lire(racine, &reference),
            Err(ErreurImage::IdInvalide { .. })
        ));
    }
    // Voisins acceptés : ce ne sont pas des périphériques.
    for id in [
        "COM0", "COM10", "LPT0", "CONS", "NULL", "AUX1", "COM", "LPT", "PRN-1", "nul-a",
    ] {
        assert!(!nom_reserve_windows(id), "{id:?}");
        assert!(id_valide(id), "{id:?}");
    }
    assert!(reposer_chiffre(racine, "COM10", "AAAA").unwrap());
    assert!(fichier(racine, "COM10").unwrap().exists());
}

#[test]
fn identifiant_invalide_refuse_partout() {
    let dossier = DossierTemporaire::nouveau();
    let racine = dossier.chemin();
    assert!(matches!(
        lire_chiffre(racine, "../x"),
        Err(ErreurImage::IdInvalide { .. })
    ));
    assert!(matches!(
        reposer_chiffre(racine, "../x", "AAAA"),
        Err(ErreurImage::IdInvalide { .. })
    ));
    assert!(matches!(
        remplacer_chiffre(racine, "a\\b", "AAAA"),
        Err(ErreurImage::IdInvalide { .. })
    ));
    let mut reference = ImageRef::nouvelle("../x", Cle::aleatoire().en_base64());
    assert!(matches!(
        lire(racine, &reference),
        Err(ErreurImage::IdInvalide { .. })
    ));
    reference.id = "..".into();
    assert!(matches!(
        lire(racine, &reference),
        Err(ErreurImage::IdInvalide { .. })
    ));
    assert_eq!(effacer(racine, ["../x", "a\\b"]), 0);
    assert!(!racine.join("x.img").exists());
}

// ---------------------------------------------------------------- signatures

#[test]
fn signatures_reconnues() {
    let cas: [(&[u8], Option<&str>); 6] = [
        (&[0xFF, 0xD8, 0xFF, 0xE0], Some("image/jpeg")),
        (b"\x89PNG\r\n\x1a\n", Some("image/png")),
        (b"GIF89a", Some("image/gif")),
        (b"RIFF\x10\0\0\0WEBPVP8 ", Some("image/webp")),
        (b"BM", None),
        (b"\0\0\0\x18ftypheic", None),
    ];
    for (debut, conserve) in cas {
        let octets = avec_signature(debut);
        assert!(ressemble_a_une_image(&octets), "{debut:?}");
        assert_eq!(type_conserve(&octets), conserve, "{debut:?}");
    }
    assert!(ressemble_a_une_image(&avec_signature(b"GIF87a")));
    assert!(ressemble_a_une_image(&avec_signature(b"\0\0\0\x1cftypavif")));
    assert!(ressemble_a_une_image(&png()));
}

#[test]
fn contre_exemples() {
    // Moins de 12 octets : jamais, même avec une bonne signature.
    for court in [
        &[0xFF, 0xD8, 0xFF][..],
        b"\x89PNG\r\n\x1a\n",
        b"GIF89a",
        b"BM",
        b"\0\0\0\x18ftyp",
    ] {
        assert!(!ressemble_a_une_image(court), "{court:?}");
        assert_eq!(type_conserve(court), None);
    }
    let onze = &avec_signature(&[0xFF, 0xD8, 0xFF])[..11];
    assert!(!ressemble_a_une_image(onze));
    assert!(ressemble_a_une_image(&avec_signature(&[0xFF, 0xD8, 0xFF])[..12]));

    for faux in [
        &b"\xFF\xD8\x00"[..], // JPEG sans troisième FF
        b"\x88PNG",           // mauvais premier octet
        b"\x89PNH",
        b"GIF7",
        b"RIFF\0\0\0\0WAVE", // RIFF qui n'est pas du WEBP
        b"WEBPRIFF",
        b"B",
        b"\0\0\0ftyp", // ftyp décalé
        b"%PDF-1.7",
        b"PK\x03\x04",
        b"",
    ] {
        let octets = avec_signature(faux);
        assert!(!ressemble_a_une_image(&octets), "{faux:?}");
        assert_eq!(type_conserve(&octets), None, "{faux:?}");
    }
    assert!(!ressemble_a_une_image(&[0u8; 100]));
}

// ---------------------------------------------------------------- enregistrer et lire

#[test]
fn enregistrer_puis_lire() {
    let dossier = DossierTemporaire::nouveau();
    let racine = dossier.chemin();
    let png = png();
    let reference = enregistrer_octets(racine, &png, "image/png", 2, 2).unwrap();
    assert!(id_valide(&reference.id));
    assert!(uuid::Uuid::parse_str(&reference.id).is_ok(), "UUID");
    assert_eq!(depuis_base64(&reference.key).unwrap().len(), 32);
    assert_eq!(
        (reference.mime.as_str(), reference.width, reference.height),
        ("image/png", 2, 2)
    );
    assert_eq!(
        (reference.scale, reference.version, reference.largeur_pc),
        (1.0, 0, 0)
    );

    // Le fichier est le texte base64 du chiffré, jamais l'image en clair.
    let chemin = fichier(racine, &reference.id).unwrap();
    let contenu = fs::read_to_string(&chemin).unwrap();
    assert!(!contenu.contains(['\n', '\r']));
    assert_eq!(depuis_base64(&contenu).unwrap().len(), 12 + png.len() + 16);
    assert_eq!(
        lire_chiffre(racine, &reference.id).unwrap().as_deref(),
        Some(contenu.as_str())
    );
    assert_eq!(lire(racine, &reference).unwrap(), png);
    let cle = Cle::depuis_base64(&reference.key).unwrap();
    assert_eq!(chiffrement::dechiffrer(&cle, &contenu).unwrap(), png);
    // Aucun temporaire laissé.
    assert_eq!(fs::read_dir(super::dossier(racine)).unwrap().count(), 1);

    let autre = enregistrer_octets(racine, &png, "image/png", 2, 2).unwrap();
    assert_ne!(autre.id, reference.id);
    assert_ne!(autre.key, reference.key, "une clé par image");
}

#[test]
fn octets_gardes_tels_quels() {
    let dossier = DossierTemporaire::nouveau();
    // Un JPEG avec EXIF : enregistrer_octets ne le retouche pas (c'est à l'appelant).
    let jpeg = jpeg_complet();
    let reference = enregistrer_octets(dossier.chemin(), &jpeg, "image/jpeg", 1, 1).unwrap();
    assert_eq!(lire(dossier.chemin(), &reference).unwrap(), jpeg);
}

#[test]
fn refus_trop_grande_ou_pas_une_image() {
    let dossier = DossierTemporaire::nouveau();
    let racine = dossier.chemin();
    let mut enorme = png();
    enorme.resize(OCTETS_MAX + 1, 0);
    assert!(matches!(
        enregistrer_octets(racine, &enorme, "image/png", 2, 2),
        Err(ErreurImage::TropGrande { octets }) if octets == OCTETS_MAX + 1
    ));
    enorme.truncate(OCTETS_MAX);
    let juste = enregistrer_octets(racine, &enorme, "image/png", 2, 2).unwrap();
    assert_eq!(lire(racine, &juste).unwrap().len(), OCTETS_MAX);

    assert!(matches!(
        enregistrer_octets(racine, b"%PDF-1.7 pas une image", "image/png", 1, 1),
        Err(ErreurImage::PasUneImage)
    ));
    assert_eq!(
        fs::read_dir(super::dossier(racine)).unwrap().count(),
        1,
        "rien d'autre écrit"
    );
}

#[test]
fn lire_une_image_absente_ou_abimee() {
    let dossier = DossierTemporaire::nouveau();
    let racine = dossier.chemin();
    let reference = ImageRef::nouvelle(nouvel_id(), Cle::aleatoire().en_base64());
    assert_eq!(lire_chiffre(racine, &reference.id).unwrap(), None);
    assert!(matches!(
        lire(racine, &reference),
        Err(ErreurImage::Absente { .. })
    ));

    let vraie = enregistrer_octets(racine, &png(), "image/png", 2, 2).unwrap();
    let mauvaise_cle = ImageRef {
        key: Cle::aleatoire().en_base64(),
        ..vraie.clone()
    };
    assert!(matches!(
        lire(racine, &mauvaise_cle),
        Err(ErreurImage::Chiffrement(ErreurChiffrement::Authentification))
    ));
    let cle_illisible = ImageRef {
        key: "AAAA".into(),
        ..vraie
    };
    assert!(matches!(
        lire(racine, &cle_illisible),
        Err(ErreurImage::Chiffrement(ErreurChiffrement::LongueurCle {
            longueur: 3
        }))
    ));
}

#[test]
fn reposer_n_ecrase_jamais() {
    let dossier = DossierTemporaire::nouveau();
    let racine = dossier.chemin();
    let id = nouvel_id();
    assert!(reposer_chiffre(racine, &id, "contenu-original").unwrap(), "écrit");
    assert!(
        !reposer_chiffre(racine, &id, "contenu-tronque").unwrap(),
        "déjà là"
    );
    assert_eq!(
        lire_chiffre(racine, &id).unwrap().as_deref(),
        Some("contenu-original")
    );

    remplacer_chiffre(racine, &id, "contenu-pivote").unwrap();
    assert_eq!(
        lire_chiffre(racine, &id).unwrap().as_deref(),
        Some("contenu-pivote")
    );
    let neuf = nouvel_id();
    remplacer_chiffre(racine, &neuf, "nouveau").unwrap();
    assert_eq!(lire_chiffre(racine, &neuf).unwrap().as_deref(), Some("nouveau"));
}

#[test]
fn effacer_des_images() {
    let dossier = DossierTemporaire::nouveau();
    let racine = dossier.chemin();
    let a = enregistrer_octets(racine, &png(), "image/png", 2, 2).unwrap();
    let b = enregistrer_octets(racine, &png(), "image/png", 2, 2).unwrap();
    let c = enregistrer_octets(racine, &png(), "image/png", 2, 2).unwrap();
    assert_eq!(
        effacer(racine, [&a.id, &b.id, &nouvel_id()]),
        2,
        "l'absente est ignorée"
    );
    assert_eq!(lire_chiffre(racine, &a.id).unwrap(), None);
    assert_eq!(lire_chiffre(racine, &b.id).unwrap(), None);
    assert_eq!(lire(racine, &c).unwrap(), png());
    assert_eq!(effacer(racine, Vec::<String>::new()), 0);
}

#[test]
fn images_referencees_par_des_blocs() {
    let image = |id: &str| Block {
        image: Some(ImageRef::nouvelle(id, "")),
        ..Block::default()
    };
    let blocs = vec![image("i-2"), Block::default(), image("i-1")];
    assert_eq!(referencees(&blocs), ["i-2", "i-1"]);
    assert!(referencees(&[]).is_empty());
}

#[test]
fn vecteur_android_image() {
    let vecteur = lire_vecteur("android", "image.json");
    let reference: ImageRef = en(&vecteur["imageRef"]);
    let dossier = DossierTemporaire::nouveau();
    let racine = dossier.chemin();
    // Réinstallée telle quelle, comme depuis un `.36note`.
    assert!(reposer_chiffre(racine, &reference.id, texte(&vecteur, "contenuFichierImg")).unwrap());
    let chemin = fichier(racine, &reference.id).unwrap();
    assert_eq!(
        chemin.file_name().unwrap().to_str(),
        Some(texte(&vecteur, "nomFichier"))
    );
    let lu = lire(racine, &reference).unwrap();
    assert_eq!(lu, octets(&vecteur, "png"), "octets du PNG identiques");
    assert_eq!(type_conserve(&lu), Some(reference.mime.as_str()));
}

#[test]
fn vecteur_rust_image() {
    // Écrit par l'exemple `vecteurs` au moyen d'`enregistrer_octets`.
    let vecteur = lire_vecteur("rust", "image.json");
    let reference: ImageRef = en(&vecteur["imageRef"]);
    let dossier = DossierTemporaire::nouveau();
    reposer_chiffre(
        dossier.chemin(),
        &reference.id,
        texte(&vecteur, "contenuFichierImg"),
    )
    .unwrap();
    assert_eq!(
        lire(dossier.chemin(), &reference).unwrap(),
        octets(&vecteur, "png")
    );
}

// ---------------------------------------------------------------- JPEG sans métadonnées

/// Segment JPEG `FF <marqueur> <longueur sur 2 octets> <charge>`.
fn segment(marqueur: u8, charge: &[u8]) -> Vec<u8> {
    let longueur = u16::try_from(charge.len() + 2).unwrap();
    let mut octets = vec![0xFF, marqueur];
    octets.extend_from_slice(&longueur.to_be_bytes());
    octets.extend_from_slice(charge);
    octets
}

const SOI: [u8; 2] = [0xFF, 0xD8];

/// Début des données (SOS) suivi de « pixels » et de la fin d'image.
fn donnees_image() -> Vec<u8> {
    let mut octets = segment(0xDA, &[0x01, 0x01, 0x00, 0x00, 0x3F, 0x00]);
    // Des FF dans les données compressées (bourrés de 00) et un marqueur de reprise.
    octets.extend_from_slice(&[0x12, 0xFF, 0x00, 0x34, 0xFF, 0xD0, 0x56, 0xFF, 0xE1, 0x00]);
    octets.extend_from_slice(&[0xFF, 0xD9]);
    octets
}

fn app0() -> Vec<u8> {
    segment(0xE0, b"JFIF\0\x01\x01\0\0\x01\0\x01\0\0")
}
fn app1() -> Vec<u8> {
    segment(0xE1, b"Exif\0\0GPS 48.85N 2.35E appareil invente")
}
fn app2() -> Vec<u8> {
    segment(0xE2, b"ICC_PROFILE\0\x01\x01profil")
}
fn app13() -> Vec<u8> {
    segment(0xED, b"Photoshop 3.0\0IPTC auteur invente")
}
fn dqt() -> Vec<u8> {
    segment(0xDB, &[0x00; 65])
}

fn concat(morceaux: &[&[u8]]) -> Vec<u8> {
    morceaux.concat()
}

fn jpeg_complet() -> Vec<u8> {
    concat(&[
        &SOI,
        &app0(),
        &app1(),
        &app2(),
        &app13(),
        &dqt(),
        &donnees_image(),
    ])
}

#[test]
fn jpeg_app1_et_app13_retires_app2_garde() {
    let attendu = concat(&[&SOI, &app0(), &app2(), &dqt(), &donnees_image()]);
    let nettoye = sans_metadonnees_jpeg(&jpeg_complet());
    assert_eq!(nettoye, attendu);
    // Les données d'image (FF E1 compris, qui n'est pas un segment) sont intactes.
    assert!(nettoye.ends_with(&donnees_image()));
    // Déjà propre : inchangé.
    assert_eq!(sans_metadonnees_jpeg(&attendu), attendu);
}

#[test]
fn jpeg_plusieurs_app1_et_remplissage() {
    let jpeg = concat(&[
        &SOI,
        &app1(),
        &[0xFF, 0xFF, 0xFF],
        &app1(),
        &dqt(),
        &[0xFF],
        &app13(),
        &donnees_image(),
    ]);
    // Les octets de remplissage ne sont pas recopiés (comme Android).
    let attendu = concat(&[&SOI, &dqt(), &donnees_image()]);
    assert_eq!(sans_metadonnees_jpeg(&jpeg), attendu);
}

#[test]
fn jpeg_marqueurs_sans_longueur_recopies() {
    let jpeg = concat(&[&SOI, &[0xFF, 0xD3], &[0xFF, 0x01], &app1(), &donnees_image()]);
    let attendu = concat(&[&SOI, &[0xFF, 0xD3], &[0xFF, 0x01], &donnees_image()]);
    assert_eq!(sans_metadonnees_jpeg(&jpeg), attendu);
}

#[test]
fn jpeg_mal_forme_rendu_intact() {
    let mut longueur_trop_courte = concat(&[&SOI, &app1()]);
    longueur_trop_courte.extend_from_slice(&[0xFF, 0xE0, 0x00, 0x01, 0xAA, 0xBB]);
    longueur_trop_courte.extend_from_slice(&donnees_image());

    let mut depasse = concat(&[&SOI, &app1()]);
    depasse.extend_from_slice(&[0xFF, 0xE2, 0x7F, 0xFF, 0x00, 0x00]);

    let mut pas_un_marqueur = concat(&[&SOI, &app1()]);
    pas_un_marqueur.extend_from_slice(&[0x00, 0xE0, 0x00, 0x04, 0x00, 0x00]);
    pas_un_marqueur.extend_from_slice(&donnees_image());

    let sans_debut_des_donnees = concat(&[&SOI, &app1(), &dqt()]);

    for (nom, jpeg) in [
        ("longueur < 2", longueur_trop_courte),
        ("segment au-delà de la fin", depasse),
        ("octet qui n'est pas FF", pas_un_marqueur),
        ("pas de SOS", sans_debut_des_donnees),
        ("pas un JPEG", png()),
        ("trop court", vec![0xFF, 0xD8, 0xFF]),
        ("vide", Vec::new()),
        ("SOI seul", SOI.to_vec()),
    ] {
        assert_eq!(sans_metadonnees_jpeg(&jpeg), jpeg, "{nom}");
    }
}
