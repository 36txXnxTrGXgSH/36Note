use std::collections::HashMap;

use rand::{Rng, RngCore};
use serde_json::Value;
use zeroize::{Zeroize, ZeroizeOnDrop};

use super::vecteurs::{en, json_du_texte, lire, octets, texte};
use super::*;
use crate::modele::{Block, ImageRef, Item, LockInfo, Note36Document};

/// Clé fixe des tests unitaires (aucune dérivation : rapide).
fn cle_essai() -> Cle {
    Cle::depuis_octets(&[7u8; TAILLE_CLE]).unwrap()
}

/// Charge décodée, modifiable.
fn brut(charge: &str) -> Vec<u8> {
    depuis_base64(charge).unwrap()
}

// ---------------------------------------------------------------- clé

#[test]
fn cle_muette_dans_debug() {
    let cle = Cle::depuis_octets(&[0xAB; TAILLE_CLE]).unwrap();
    assert_eq!(format!("{cle:?}"), "Cle(***)");
    assert_eq!(format!("{:?}", Some(cle.clone())), "Some(Cle(***))");
    assert_eq!(format!("{cle:#?}"), "Cle(***)");
}

#[test]
fn cle_effacee() {
    fn efface_a_la_destruction<T: ZeroizeOnDrop>(_: &T) {}
    let mut cle = Cle::aleatoire();
    efface_a_la_destruction(&cle);
    assert_ne!(
        cle.octets(),
        &[0; TAILLE_CLE],
        "une clé aléatoire n'est pas nulle"
    );
    // `Drop` appelle exactement cette méthode.
    cle.zeroize();
    assert_eq!(cle.octets(), &[0; TAILLE_CLE]);
}

#[test]
fn cle_brute_de_32_octets_seulement() {
    for longueur in [0, 16, 24, 31, 33] {
        let erreur = Cle::depuis_octets(&vec![1; longueur]).unwrap_err();
        assert_eq!(erreur, ErreurChiffrement::LongueurCle { longueur });
    }
    let cle = Cle::depuis_octets(&[9; TAILLE_CLE]).unwrap();
    assert_eq!(cle.octets(), &[9; TAILLE_CLE]);
    let relue = Cle::depuis_base64(&cle.en_base64()).unwrap();
    assert_eq!(relue.octets(), cle.octets());
    assert_eq!(
        Cle::depuis_base64("pas du base64 !").unwrap_err(),
        ErreurChiffrement::Base64
    );
}

#[test]
fn cles_aleatoires_differentes() {
    assert_ne!(Cle::aleatoire().octets(), Cle::aleatoire().octets());
}

// ---------------------------------------------------------------- base64

#[test]
fn base64_standard_avec_remplissage_sans_retour() {
    let octets: Vec<u8> = (0..=255).collect();
    let texte = en_base64(&octets);
    assert!(!texte.contains('\n') && !texte.contains('\r'));
    assert!(texte.ends_with('='), "remplissage écrit");
    assert!(texte.contains('+') || texte.contains('/'), "alphabet standard");
    assert_eq!(en_base64(&[0xFB, 0xFF]), "+/8=");
    assert_eq!(depuis_base64(&texte).unwrap(), octets);
}

#[test]
fn base64_tolere_blancs_et_remplissage_absent() {
    assert_eq!(depuis_base64(" +/8=\r\n").unwrap(), [0xFB, 0xFF]);
    assert_eq!(depuis_base64("+/\t8").unwrap(), [0xFB, 0xFF]);
    assert_eq!(depuis_base64("").unwrap(), Vec::<u8>::new());
    for invalide in ["-_8=", "+/8=+", "é", "+/8=\u{a0}"] {
        assert_eq!(
            depuis_base64(invalide).unwrap_err(),
            ErreurChiffrement::Base64,
            "{invalide:?}"
        );
    }
}

// ---------------------------------------------------------------- chiffrer / déchiffrer

#[test]
fn format_de_la_charge() {
    let cle = cle_essai();
    for longueur in [0usize, 1, 15, 16, 17, 1000] {
        let clair = vec![0x5A; longueur];
        let charge = chiffrer(&cle, &clair).unwrap();
        assert!(!charge.contains(['\n', '\r', ' ']));
        assert_eq!(brut(&charge).len(), TAILLE_IV + longueur + TAILLE_ETIQUETTE);
        assert_eq!(dechiffrer(&cle, &charge).unwrap(), clair);
    }
}

#[test]
fn iv_tire_a_chaque_chiffrement() {
    let cle = cle_essai();
    let a = brut(&chiffrer_texte(&cle, "même texte").unwrap());
    let b = brut(&chiffrer_texte(&cle, "même texte").unwrap());
    assert_ne!(a[..TAILLE_IV], b[..TAILLE_IV]);
    assert_ne!(a, b);
}

#[test]
fn texte_utf8() {
    let cle = cle_essai();
    let clair = "Été 😀🔐 — ligne\nsuivante\u{0}";
    let charge = chiffrer_texte(&cle, clair).unwrap();
    assert_eq!(dechiffrer_texte(&cle, &charge).unwrap(), clair);
    assert_eq!(dechiffrer(&cle, &charge).unwrap(), clair.as_bytes());

    let pas_utf8 = chiffrer(&cle, &[0xC3, 0x28, 0xFF]).unwrap();
    assert_eq!(
        dechiffrer_texte(&cle, &pas_utf8).unwrap_err(),
        ErreurChiffrement::Utf8
    );
}

#[test]
fn charge_avec_blancs_acceptee() {
    let cle = cle_essai();
    let charge = chiffrer_texte(&cle, "texte inventé").unwrap();
    let (debut, fin) = charge.split_at(10);
    let aeree = format!("  {debut}\r\n{fin}\n\t");
    assert_eq!(dechiffrer_texte(&cle, &aeree).unwrap(), "texte inventé");
}

#[test]
fn erreurs_typees() {
    let cle = cle_essai();
    assert_eq!(dechiffrer(&cle, "%%%").unwrap_err(), ErreurChiffrement::Base64);
    assert_eq!(
        dechiffrer(&cle, &en_base64(&[0; CHARGE_MIN - 1])).unwrap_err(),
        ErreurChiffrement::ChargeTropCourte { longueur: 27 }
    );
    assert_eq!(
        dechiffrer(&cle, "").unwrap_err(),
        ErreurChiffrement::ChargeTropCourte { longueur: 0 }
    );
    // 28 octets quelconques : bonne longueur, mauvaise étiquette.
    assert_eq!(
        dechiffrer(&cle, &en_base64(&[0; CHARGE_MIN])).unwrap_err(),
        ErreurChiffrement::Authentification
    );
    let charge = chiffrer_texte(&cle, "secret inventé").unwrap();
    let autre = Cle::depuis_octets(&[8; TAILLE_CLE]).unwrap();
    assert_eq!(
        dechiffrer(&autre, &charge).unwrap_err(),
        ErreurChiffrement::Authentification
    );
}

#[test]
fn un_bit_altere_est_refuse() {
    let cle = cle_essai();
    let charge = chiffrer(&cle, b"contenu invente de quarante octets ou pres").unwrap();
    let origine = brut(&charge);
    // Chaque bit de l'IV, du chiffré et de l'étiquette.
    for bit in 0..origine.len() * 8 {
        let mut altere = origine.clone();
        altere[bit / 8] ^= 1 << (bit % 8);
        assert_eq!(
            dechiffrer(&cle, &en_base64(&altere)).unwrap_err(),
            ErreurChiffrement::Authentification,
            "bit {bit}"
        );
    }
    // Tronquée ou rallongée.
    let tronquee = &origine[..origine.len() - 1];
    assert!(dechiffrer(&cle, &en_base64(tronquee)).is_err());
    let mut rallongee = origine.clone();
    rallongee.push(0);
    assert!(dechiffrer(&cle, &en_base64(&rallongee)).is_err());
}

#[test]
fn aller_retour_mille_clairs_aleatoires() {
    let mut hasard = rand::thread_rng();
    let cle = Cle::aleatoire();
    for i in 0..1000 {
        // Les tailles extrêmes d'abord, puis au hasard jusqu'à 64 Kio.
        let longueur = match i {
            0 => 0,
            1 => 64 * 1024,
            _ => hasard.gen_range(0..=64 * 1024),
        };
        let mut clair = vec![0u8; longueur];
        hasard.fill_bytes(&mut clair);
        let charge = chiffrer(&cle, &clair).unwrap();
        assert_eq!(
            dechiffrer(&cle, &charge).unwrap(),
            clair,
            "clair n° {i} ({longueur} octets)"
        );
    }
}

#[test]
fn derivation_conforme_a_la_rfc() {
    // PBKDF2-HMAC-SHA256, vecteur publié (RFC 7914, § 11) : « passwd », sel « salt », 1 tour.
    let cle = deriver_cle("passwd", b"salt", 1);
    assert_eq!(
        cle.octets()[..],
        [
            0x55, 0xac, 0x04, 0x6e, 0x56, 0xe3, 0x08, 0x9f, 0xec, 0x16, 0x91, 0xc2, 0x25, 0x44, 0xb6, 0x05,
            0xf9, 0x41, 0x85, 0x21, 0x6d, 0xde, 0x04, 0x65, 0xe6, 0x8b, 0x9d, 0x57, 0xc2, 0x0d, 0xac, 0xbc,
        ]
    );
    // Zéro itération compte pour une.
    assert_eq!(deriver_cle("passwd", b"salt", 0).octets(), cle.octets());
}

#[test]
fn messages_sans_secret() {
    let mot_de_passe = "mot-de-passe-invente-42";
    let cle = cle_essai();
    let clair = "clair-invente-secret";
    let charge = chiffrer_texte(&cle, clair).unwrap();
    let mut erreurs = vec![
        dechiffrer(&Cle::depuis_octets(&[1; TAILLE_CLE]).unwrap(), &charge).unwrap_err(),
        dechiffrer(&cle, "%").unwrap_err(),
        dechiffrer(&cle, "AAAA").unwrap_err(),
        dechiffrer_texte(&cle, &chiffrer(&cle, &[0xFF; 4]).unwrap()).unwrap_err(),
        Cle::depuis_octets(clair.as_bytes()).unwrap_err(),
    ];
    erreurs.push(ErreurChiffrement::TropLong);
    for erreur in erreurs {
        for texte in [erreur.to_string(), format!("{erreur:?}")] {
            for secret in [mot_de_passe, clair, &cle.en_base64(), &charge] {
                assert!(!texte.contains(secret), "« {texte} » contient un secret");
            }
        }
    }
}

// ---------------------------------------------------------------- verrous

#[test]
fn creer_puis_verifier_un_verrou() {
    let (verrou, cle) = creer_verrou("coffre inventé ✅").unwrap();
    assert_eq!(verrou.iterations, 210_000);
    assert_eq!(verrou.biometric, None);
    assert!(!verrou.auto_relock);
    assert!(verrou.extra.is_empty());
    assert_eq!(depuis_base64(&verrou.salt).unwrap().len(), TAILLE_SEL);
    assert_eq!(dechiffrer_texte(&cle, &verrou.check).unwrap(), JETON_CONTROLE);

    let ouverte = verifier(&verrou, "coffre inventé ✅").expect("bon mot de passe");
    assert_eq!(ouverte.octets(), cle.octets());
    assert!(verifier(&verrou, "coffre inventé").is_none());
    assert!(verifier(&verrou, "").is_none());

    assert_eq!(
        verifier_cle_brute(&verrou, cle.octets()).unwrap().octets(),
        cle.octets()
    );
    assert!(verifier_cle_brute(&verrou, &[0; TAILLE_CLE]).is_none());
    assert!(verifier_cle_brute(&verrou, &cle.octets()[..16]).is_none());

    // Écrit comme Android : tous les champs, `biometric` nul compris.
    let ecrit = serde_json::to_value(&verrou).unwrap();
    let champs: Vec<&String> = ecrit.as_object().unwrap().keys().collect();
    assert_eq!(champs, ["salt", "check", "biometric", "autoRelock", "iterations"]);
}

#[test]
fn deux_verrous_deux_sels() {
    let a = creer_verrou("même").unwrap().0;
    let b = creer_verrou("même").unwrap().0;
    assert_ne!(a.salt, b.salt);
    assert_ne!(a.check, b.check);
}

#[test]
fn verrou_abime_refuse_sans_panique() {
    let cle = cle_essai();
    let mut verrou = LockInfo {
        salt: en_base64(&[3; TAILLE_SEL]),
        check: chiffrer_texte(&cle, JETON_CONTROLE).unwrap(),
        biometric: None,
        auto_relock: false,
        iterations: 1,
        extra: Default::default(),
    };
    for iterations in [0, -1, i32::MIN] {
        verrou.iterations = iterations;
        assert!(verifier(&verrou, "x").is_none());
    }
    verrou.iterations = 1;
    verrou.salt = "%%".to_owned();
    assert!(verifier(&verrou, "x").is_none());
    verrou.salt = en_base64(&[3; TAILLE_SEL]);
    verrou.check = "court".to_owned();
    assert!(verifier(&verrou, "x").is_none());
    assert!(verifier_cle_brute(&verrou, cle.octets()).is_none());
    // Un contrôle qui se déchiffre mais ne vaut pas le jeton.
    verrou.check = chiffrer_texte(&cle, "autre jeton").unwrap();
    assert!(verifier_cle_brute(&verrou, cle.octets()).is_none());
}

#[test]
fn constantes_d_android() {
    assert_eq!(JETON_CONTROLE, "36note-unlock-check-v1");
    assert_eq!(ITERATIONS, 210_000);
    assert_eq!(ITERATIONS_ANCIEN_VERROU, 120_000);
    assert_eq!(
        (TAILLE_CLE, TAILLE_SEL, TAILLE_IV, TAILLE_ETIQUETTE, CHARGE_MIN),
        (32, 16, 12, 16, 28)
    );
}

// ---------------------------------------------------------------- vecteurs croisés

/// `chiffrement.json` : même clé dérivée, même clair, et Rust relit ce qu'il chiffre avec elle.
fn verifier_chiffrement(origine: &str) {
    let vecteur = lire(origine, "chiffrement.json");
    let cas = vecteur["cas"].as_array().unwrap();
    assert_eq!(cas.len(), 12, "nombre de cas de {origine}/chiffrement.json");
    // Les dérivations sont lentes : une par fil.
    std::thread::scope(|portee| {
        for un_cas in cas {
            portee.spawn(move || {
                let nom = texte(un_cas, "nom");
                let sel = octets(un_cas, "sel");
                assert_eq!(sel.len(), TAILLE_SEL, "{nom}");
                let iterations = u32::try_from(un_cas["iterations"].as_u64().unwrap()).unwrap();
                let cle = deriver_cle(texte(un_cas, "motDePasse"), &sel, iterations);
                assert_eq!(
                    cle.octets()[..],
                    octets(un_cas, "cleDerivee"),
                    "clé dérivée : {nom}"
                );

                let clair = octets(un_cas, "clair");
                let charge = texte(un_cas, "charge");
                assert_eq!(dechiffrer(&cle, charge).unwrap(), clair, "clair : {nom}");
                if let Some(clair_texte) = un_cas["clairTexte"].as_str() {
                    assert_eq!(
                        dechiffrer_texte(&cle, charge).unwrap(),
                        clair_texte,
                        "texte : {nom}"
                    );
                }
                let rechiffre = chiffrer(&cle, &clair).unwrap();
                assert_eq!(
                    dechiffrer(&cle, &rechiffre).unwrap(),
                    clair,
                    "aller-retour : {nom}"
                );
            });
        }
    });
}

#[test]
fn vecteurs_android_chiffrement() {
    verifier_chiffrement("android");
}

#[test]
fn vecteurs_android_chiffrement_couvrent_nfd_et_nfc() {
    // Deux mots de passe qui s'affichent pareil (NFC et NFD) donnent deux clés : pas de
    // normalisation, comme Android.
    let vecteur = lire("android", "chiffrement.json");
    let mots: Vec<&str> = vecteur["cas"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| texte(c, "motDePasse"))
        .collect();
    assert!(
        mots.iter().any(|m| m.starts_with("\u{c9}l\u{e9}phant")),
        "forme composée"
    );
    assert!(
        mots.iter().any(|m| m.starts_with("E\u{301}le\u{301}phant")),
        "forme décomposée"
    );
}

/// `verrou.json` : bon mot de passe → la clé, mauvais → rien ; le verrou se relit et se réécrit.
fn verifier_verrous(origine: &str) {
    let vecteur = lire(origine, "verrou.json");
    assert_eq!(texte(&vecteur, "jetonControle"), JETON_CONTROLE);
    let verrous = vecteur["verrous"].as_array().unwrap();
    assert_eq!(verrous.len(), 4, "nombre de verrous de {origine}/verrou.json");
    std::thread::scope(|portee| {
        for un in verrous {
            portee.spawn(move || {
                let nom = texte(un, "nom");
                let lock_texte = json_du_texte(un, "lockTexte");
                assert_eq!(lock_texte, un["lock"], "les deux formes concordent : {nom}");
                let verrou: LockInfo = en(&lock_texte);

                let cle = verifier(&verrou, texte(un, "motDePasse")).expect(nom);
                assert_eq!(cle.octets()[..], octets(un, "cleDerivee"), "clé : {nom}");
                assert!(
                    verifier(&verrou, texte(un, "mauvaisMotDePasse")).is_none(),
                    "{nom}"
                );
                assert!(verifier_cle_brute(&verrou, cle.octets()).is_some(), "{nom}");

                // Relecture et réécriture sans perte ; un ancien verrou gagne le champ manquant.
                let mut attendu = lock_texte.clone();
                if lock_texte.get("iterations").is_none() {
                    assert_eq!(verrou.iterations, 120_000, "défaut des anciens verrous : {nom}");
                    attendu["iterations"] = Value::from(120_000);
                }
                assert_eq!(
                    serde_json::to_value(&verrou).unwrap(),
                    attendu,
                    "réécriture : {nom}"
                );
            });
        }
    });
    assert!(
        verrous
            .iter()
            .any(|v| json_du_texte(v, "lockTexte").get("iterations").is_none()),
        "un verrou ancien, sans itérations"
    );
}

#[test]
fn vecteurs_android_verrous() {
    verifier_verrous("android");
}

/// `note-protegee.json` : le contenu chiffré redonne exactement le JSON des blocs.
fn verifier_note_protegee(origine: &str) {
    let vecteur = lire(origine, "note-protegee.json");
    assert_eq!(json_du_texte(&vecteur, "itemTexte"), vecteur["item"]);
    let item: Item = en(&vecteur["item"]);
    assert_eq!(
        item.lock_owner_id.as_deref(),
        Some(item.id.as_str()),
        "porteur de son verrou"
    );
    assert!(item.blocks.is_empty());
    let verrou = item.lock.as_ref().unwrap();
    let cle = verifier(verrou, texte(&vecteur, "motDePasse")).expect("mot de passe de la note");
    assert_eq!(cle.octets()[..], octets(&vecteur, "cleDerivee"));

    let clair = dechiffrer_texte(&cle, item.encrypted.as_deref().unwrap()).unwrap();
    assert_eq!(
        clair,
        texte(&vecteur, "blocsEnClairTexte"),
        "JSON des blocs, à l'octet près"
    );
    assert_eq!(
        json_du_texte(&vecteur, "blocsEnClairTexte"),
        vecteur["blocsEnClair"]
    );
    let blocs: Vec<Block> = serde_json::from_str(&clair).unwrap();
    let attendus: Vec<Block> = en(&vecteur["blocsEnClair"]);
    assert_eq!(blocs, attendus);
    assert!(!blocs.is_empty());
}

#[test]
fn vecteurs_android_note_protegee() {
    verifier_note_protegee("android");
}

/// `image.json` : le fichier `.img` redonne le PNG, octet pour octet.
fn verifier_image(origine: &str) {
    let vecteur = lire(origine, "image.json");
    assert_eq!(json_du_texte(&vecteur, "imageRefTexte"), vecteur["imageRef"]);
    let reference: ImageRef = en(&vecteur["imageRef"]);
    assert_eq!(texte(&vecteur, "nomFichier"), format!("{}.img", reference.id));
    assert_eq!(reference.mime, "image/png");
    let cle = Cle::depuis_base64(&reference.key).unwrap();
    let png = octets(&vecteur, "png");
    assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));
    assert_eq!(
        dechiffrer(&cle, texte(&vecteur, "contenuFichierImg")).unwrap(),
        png
    );
}

#[test]
fn vecteurs_android_image() {
    verifier_image("android");
}

/// Les images d'un bloc : signature PNG ou JPEG.
fn est_png_ou_jpeg(octets: &[u8]) -> bool {
    octets.starts_with(b"\x89PNG") || octets.starts_with(&[0xFF, 0xD8, 0xFF])
}

/// `document.json` : le coffre s'ouvre avec son mot de passe, la note chiffrée redonne ses
/// blocs, et chaque image se déchiffre avec la clé de son bloc.
fn verifier_coffre_du_document(origine: &str) -> Note36Document {
    let vecteur = lire(origine, "document.json");
    let note36_texte = texte(&vecteur, "note36Texte");
    assert_eq!(json_du_texte(&vecteur, "note36Texte"), vecteur["note36"]);
    let document: Note36Document = serde_json::from_str(note36_texte).unwrap();
    let element = |id: &str| -> &Item {
        document
            .items
            .iter()
            .find(|i| i.id == id)
            .unwrap_or_else(|| panic!("élément {id} absent"))
    };

    let mots_de_passe = vecteur["motsDePasse"].as_object().unwrap();
    assert!(!mots_de_passe.is_empty());
    let cles: HashMap<String, Cle> = std::thread::scope(|portee| {
        let fils: Vec<_> = mots_de_passe
            .iter()
            .map(|(id, mot)| {
                let porteur = element(id);
                portee.spawn(move || {
                    let verrou = porteur.lock.as_ref().expect("verrou du porteur");
                    let mot = mot.as_str().unwrap();
                    assert!(verifier(verrou, &format!("{mot}x")).is_none());
                    (
                        porteur.id.clone(),
                        verifier(verrou, mot).expect("mot de passe du coffre"),
                    )
                })
            })
            .collect();
        fils.into_iter().map(|f| f.join().unwrap()).collect()
    });

    let mut references: Vec<ImageRef> = Vec::new();
    let blocs_attendus = vecteur["blocsEnClair"].as_object().unwrap();
    assert!(!blocs_attendus.is_empty());
    for (id, attendus) in blocs_attendus {
        let note = element(id);
        assert!(note.blocks.is_empty(), "note chiffrée sans blocs en clair : {id}");
        let cle = &cles[note.lock_owner_id.as_deref().unwrap()];
        let clair = dechiffrer_texte(cle, note.encrypted.as_deref().unwrap()).unwrap();
        let valeur: Value = serde_json::from_str(&clair).unwrap();
        assert_eq!(&valeur, attendus, "blocs de {id}");
        let blocs: Vec<Block> = serde_json::from_str(&clair).unwrap();
        references.extend(blocs.into_iter().filter_map(|b| b.image));
    }
    for item in &document.items {
        references.extend(item.blocks.iter().filter_map(|b| b.image.clone()));
    }

    assert!(document.images.len() >= 2);
    for (id, contenu) in &document.images {
        let reference = references
            .iter()
            .find(|r| &r.id == id)
            .unwrap_or_else(|| panic!("aucun bloc ne porte l'image {id}"));
        let octets = dechiffrer(&Cle::depuis_base64(&reference.key).unwrap(), contenu).unwrap();
        assert!(est_png_ou_jpeg(&octets), "image {id}");
    }
    document
}

#[test]
fn vecteurs_android_document_coffre() {
    let document = verifier_coffre_du_document("android");
    // Le coffre garde sa clé biométrique factice telle quelle.
    let coffre = document
        .items
        .iter()
        .find(|i| i.lock.is_some() && i.est_dossier())
        .unwrap();
    assert!(coffre.lock.as_ref().unwrap().biometric.is_some());
}

// ---------------------------------------------------------------- vecteurs produits par Rust

// `tests/vecteurs/rust/` est écrit par `cargo run -p note36-core --example vecteurs` et vérifié
// par Android (FR-004) : Rust le relit ici avec les mêmes contrôles que les vecteurs Android.

#[test]
fn vecteurs_rust_chiffrement() {
    verifier_chiffrement("rust");
    // Mêmes mots de passe, sels et itérations que les cas Android : mêmes clés.
    let android = lire("android", "chiffrement.json");
    let rust = lire("rust", "chiffrement.json");
    for (a, r) in android["cas"]
        .as_array()
        .unwrap()
        .iter()
        .zip(rust["cas"].as_array().unwrap())
    {
        assert_eq!(a["cleDerivee"], r["cleDerivee"], "{}", texte(a, "nom"));
        assert_eq!(a["clair"], r["clair"], "{}", texte(a, "nom"));
        assert_ne!(a["charge"], r["charge"], "IV neuf : {}", texte(a, "nom"));
    }
}

#[test]
fn vecteurs_rust_verrous() {
    verifier_verrous("rust");
}

#[test]
fn vecteurs_rust_note_protegee() {
    verifier_note_protegee("rust");
}

#[test]
fn vecteurs_rust_image() {
    verifier_image("rust");
}

#[test]
fn vecteurs_rust_document() {
    let document = verifier_coffre_du_document("rust");
    let vecteur = lire("rust", "document.json");
    // Champs inconnus ajoutés par le PC, gardés à la relecture.
    assert!(document.extra.contains_key("champFuturPc"));
    assert!(document.items[0].extra.contains_key("champFuturPc"));
    assert!(
        document
            .items
            .iter()
            .flat_map(|i| &i.blocks)
            .any(|b| b.extra.contains_key("champFuturPc"))
    );
    assert!(
        document
            .items
            .iter()
            .filter_map(|i| i.lock.as_ref())
            .any(|l| l.extra.contains_key("champFuturPc"))
    );
    assert_eq!(serde_json::to_value(&document).unwrap(), vecteur["note36"]);

    // Sans ses champs inconnus, c'est le document d'Android.
    let mut sans_ajouts = document;
    sans_ajouts.extra.clear();
    for item in &mut sans_ajouts.items {
        item.extra.clear();
        item.blocks.iter_mut().for_each(|b| b.extra.clear());
        if let Some(verrou) = item.lock.as_mut() {
            verrou.extra.clear();
        }
    }
    let android = lire("android", "document.json");
    let origine: Note36Document = serde_json::from_str(texte(&android, "note36Texte")).unwrap();
    assert_eq!(sans_ajouts, origine);
}
