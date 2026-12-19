//! Tests du mode fichier (FR-079). Données inventées, dossier temporaire.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::json;

use super::*;
use note36_core::modele::{Block, BlockType, ImageRef, ItemType, TableData};

/// Itérations réduites pour la vitesse des tests (le minimum accepté à l'ouverture).
const ITERATIONS_ESSAI: u32 = 1_000;
const PHRASE: &str = "cheval agrafe batterie correcte 🐴";

struct DossierTemporaire(PathBuf);

impl DossierTemporaire {
    fn nouveau() -> Self {
        let chemin =
            std::env::temp_dir().join(format!("note36-sync-essai-{}", note36_core::modele::nouvel_id()));
        fs::create_dir_all(&chemin).unwrap();
        Self(chemin)
    }
}

impl Drop for DossierTemporaire {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn creer(dossier: &DossierTemporaire) -> DossierSync {
    DossierSync::creer_avec(dossier.0.clone(), PHRASE, PHRASE, ITERATIONS_ESSAI).unwrap()
}

/// Tous les fichiers du dossier (chemin relatif → octets).
fn contenu(racine: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut fichiers = BTreeMap::new();
    let mut a_voir = vec![racine.to_path_buf()];
    while let Some(dossier) = a_voir.pop() {
        for entree in fs::read_dir(&dossier).unwrap().flatten() {
            let chemin = entree.path();
            if chemin.is_dir() {
                a_voir.push(chemin);
            } else {
                let relatif = chemin
                    .strip_prefix(racine)
                    .unwrap()
                    .to_string_lossy()
                    .into_owned();
                fichiers.insert(relatif, fs::read(&chemin).unwrap());
            }
        }
    }
    fichiers
}

fn note(id: &str, titre: &str, texte: &str) -> Item {
    Item {
        id: id.into(),
        title: titre.into(),
        blocks: vec![Block {
            text: texte.into(),
            ..Block::default()
        }],
        ..Item::default()
    }
}

#[test]
fn creation_du_dossier() {
    let dossier = DossierTemporaire::nouveau();
    let racine = dossier.0.join("Synchro 36Note");
    let avant = note36_core::magasin::maintenant_ms();
    let sync = DossierSync::creer(&racine, PHRASE, PHRASE).unwrap();

    let en_tete: serde_json::Value =
        serde_json::from_slice(&fs::read(racine.join(FICHIER_EN_TETE)).unwrap()).unwrap();
    let cles: Vec<&str> = en_tete.as_object().unwrap().keys().map(String::as_str).collect();
    assert_eq!(cles, ["format", "sel", "iterations", "check", "creeLe"]);
    assert_eq!(en_tete["format"], 1);
    assert_eq!(en_tete["iterations"], 210_000);
    let sel = chiffrement::depuis_base64(en_tete["sel"].as_str().unwrap()).unwrap();
    assert_eq!(sel.len(), 16);
    let cle = deriver_cle(PHRASE, &sel, 210_000);
    assert_eq!(
        chiffrement::dechiffrer_texte(&cle, en_tete["check"].as_str().unwrap()).unwrap(),
        "36note-sync-check-v1"
    );
    assert!(en_tete["creeLe"].as_i64().unwrap() >= avant);
    for sous_dossier in ["elements", "images", "suppressions", "appareils"] {
        assert!(racine.join(sous_dossier).is_dir(), "{sous_dossier}");
    }
    assert_eq!(sync.en_tete().iterations, 210_000);
    // Rouvert avec la même phrase.
    assert!(DossierSync::ouvrir(&racine, PHRASE).is_ok());
}

#[test]
fn creation_refusee_sans_rien_ecrire() {
    let dossier = DossierTemporaire::nouveau();
    let racine = dossier.0.join("neuf");
    assert!(matches!(
        DossierSync::creer(&racine, PHRASE, "cheval agrafe batterie correcte"),
        Err(ErreurSync::PhrasesDifferentes)
    ));
    assert!(matches!(
        DossierSync::creer(&racine, "  ", "  "),
        Err(ErreurSync::PhraseVide)
    ));
    assert!(!racine.exists(), "rien n'est écrit");

    creer(&dossier);
    let avant = contenu(&dossier.0);
    assert!(matches!(
        DossierSync::creer_avec(dossier.0.clone(), "autre", "autre", ITERATIONS_ESSAI),
        Err(ErreurSync::DejaInitialise)
    ));
    assert_eq!(contenu(&dossier.0), avant);
}

#[test]
fn mauvaise_phrase_rien_n_est_ecrit() {
    let dossier = DossierTemporaire::nouveau();
    let sync = creer(&dossier);
    sync.ecrire_element(&note("n1", "Liste", "Pain")).unwrap();
    let avant = contenu(&dossier.0);

    let erreur = DossierSync::ouvrir(&dossier.0, "cheval agrafe batterie").unwrap_err();
    assert!(matches!(erreur, ErreurSync::PhraseIncorrecte), "{erreur}");
    assert!(
        !erreur.to_string().contains("cheval"),
        "l'erreur ne cite pas la phrase"
    );
    assert!(!phrase_correcte(&dossier.0, ""));
    assert!(phrase_correcte(&dossier.0, PHRASE));
    assert_eq!(contenu(&dossier.0), avant, "aucun octet du dossier n'a changé");
}

#[test]
fn en_tetes_refuses() {
    let dossier = DossierTemporaire::nouveau();
    assert!(matches!(
        DossierSync::ouvrir(&dossier.0, PHRASE),
        Err(ErreurSync::PasUnDossierSync)
    ));
    let sync = creer(&dossier);
    let chemin = dossier.0.join(FICHIER_EN_TETE);
    let original: serde_json::Value = serde_json::from_slice(&fs::read(&chemin).unwrap()).unwrap();

    let mut futur = original.clone();
    futur["format"] = json!(2);
    fs::write(&chemin, serde_json::to_vec(&futur).unwrap()).unwrap();
    assert!(matches!(
        DossierSync::ouvrir(&dossier.0, PHRASE),
        Err(ErreurSync::EnTete(_))
    ));

    let mut lent = original.clone();
    lent["iterations"] = json!(4_000_000_000_u32);
    fs::write(&chemin, serde_json::to_vec(&lent).unwrap()).unwrap();
    assert!(matches!(
        DossierSync::ouvrir(&dossier.0, PHRASE),
        Err(ErreurSync::EnTete(_))
    ));

    fs::write(&chemin, b"{pas du json").unwrap();
    assert!(matches!(
        DossierSync::ouvrir(&dossier.0, PHRASE),
        Err(ErreurSync::EnTete(_))
    ));

    // Un champ ajouté par une version future est toléré.
    let mut enrichi = original;
    enrichi["compression"] = json!("aucune");
    fs::write(&chemin, serde_json::to_vec(&enrichi).unwrap()).unwrap();
    let rouvert = DossierSync::ouvrir(&dossier.0, PHRASE).unwrap();
    assert_eq!(rouvert.en_tete().extra["compression"], "aucune");
    drop(sync);
}

#[test]
fn elements_aller_retour() {
    let dossier = DossierTemporaire::nouveau();
    let sync = creer(&dossier);
    let mut note_riche = note("e0000000-0000-4000-8000-000000000001", "Recette", "Farine 250 g");
    note_riche
        .extra
        .insert("champFutur".into(), json!({"a": [1, 2.5, "é"]}));
    let dossier_item = Item {
        id: "d1".into(),
        genre: ItemType::Folder,
        title: "Cuisine".into(),
        ..Item::default()
    };
    let protegee = Item {
        id: "n_protegee".into(),
        title: "Coffre".into(),
        encrypted: Some("AAECAwQFBgcICQoLZmF1eA==".into()),
        lock_owner_id: Some("d1".into()),
        ..Item::default()
    };
    for item in [&note_riche, &dossier_item, &protegee] {
        sync.ecrire_element(item).unwrap();
    }
    assert_eq!(sync.lire_element(&note_riche.id).unwrap().unwrap(), note_riche);
    assert_eq!(sync.lire_element("d1").unwrap().unwrap(), dossier_item);
    let relue = sync.lire_element("n_protegee").unwrap().unwrap();
    assert_eq!(
        relue.encrypted, protegee.encrypted,
        "la forme chiffrée voyage telle quelle"
    );
    assert_eq!(
        sync.ids_elements().unwrap(),
        ["d1", "e0000000-0000-4000-8000-000000000001", "n_protegee"]
    );

    // Réécriture d'un élément : remplacé, sans temporaire laissé.
    let modifiee = Item {
        title: "Recette (modifiée)".into(),
        ..note_riche.clone()
    };
    sync.ecrire_element(&modifiee).unwrap();
    assert_eq!(
        sync.lire_element(&note_riche.id).unwrap().unwrap().title,
        "Recette (modifiée)"
    );
    assert!(
        contenu(&dossier.0).keys().all(|nom| !nom.ends_with(".tmp")),
        "aucun temporaire"
    );

    assert!(sync.retirer_element("d1").unwrap());
    assert!(!sync.retirer_element("d1").unwrap());
    assert_eq!(sync.lire_element("d1").unwrap(), None);
    assert_eq!(sync.ids_elements().unwrap().len(), 2);

    // Rouvert par un autre appareil avec la même phrase : mêmes éléments.
    let autre = DossierSync::ouvrir(&dossier.0, PHRASE).unwrap();
    assert_eq!(autre.lire_element(&note_riche.id).unwrap().unwrap(), modifiee);
}

#[test]
fn images_registres_et_suppressions() {
    let dossier = DossierTemporaire::nouveau();
    let sync = creer(&dossier);
    let img = b"Y2hpZmZyZS1wYXItbGEtY2xlLWRlLWwnaW1hZ2U=".to_vec();
    sync.ecrire_image("img-1", &img).unwrap();
    assert_eq!(sync.lire_image("img-1").unwrap().unwrap(), img);
    assert_eq!(sync.lire_image("img-2").unwrap(), None);
    assert_eq!(sync.ids_images().unwrap(), ["img-1"]);
    assert!(sync.retirer_image("img-1").unwrap());

    let registre = RegistreAppareil {
        nom: "PC du salon".into(),
        derniere_synchro: 1_765_000_000_000,
        empreintes: BTreeMap::from([("n1".into(), "ab".repeat(32))]),
        ..RegistreAppareil::default()
    };
    sync.ecrire_registre("pc-7f3a", &registre).unwrap();
    let inscrit = RegistreAppareil {
        appareil: "pc-7f3a".into(),
        ..registre.clone()
    };
    assert_eq!(sync.lire_registre("pc-7f3a").unwrap().unwrap(), inscrit);
    assert_eq!(sync.lire_registre("telephone").unwrap(), None);
    assert_eq!(sync.appareils().unwrap(), ["pc-7f3a"]);

    let avis = AvisDeSuppression {
        avis: vec![AvisSuppression::nouveau("n1", 1_765_000_100_000)],
        ..AvisDeSuppression::default()
    };
    sync.ecrire_suppressions("pc-7f3a", &avis).unwrap();
    assert_eq!(
        sync.lire_suppressions("pc-7f3a").unwrap(),
        AvisDeSuppression {
            appareil: "pc-7f3a".into(),
            ..avis.clone()
        }
    );
    assert_eq!(
        sync.lire_suppressions("telephone").unwrap(),
        AvisDeSuppression::default()
    );
    assert_eq!(sync.appareils_avec_suppressions().unwrap(), ["pc-7f3a"]);
    assert_eq!(AvisDeSuppression::default().format, 1);
    assert_eq!(RegistreAppareil::default().format, 1);
}

#[test]
fn identifiants_invalides_refuses() {
    let dossier = DossierTemporaire::nouveau();
    let sync = creer(&dossier);
    let avant = contenu(&dossier.0);
    let long = "a".repeat(101);
    for id in [
        "",
        "../evasion",
        "a/b",
        "a\\b",
        "c:",
        "é",
        "note 1",
        long.as_str(),
    ] {
        assert!(
            matches!(
                sync.ecrire_element(&note(id, "x", "y")),
                Err(ErreurSync::IdentifiantInvalide(_))
            ),
            "{id:?}"
        );
        assert!(matches!(
            sync.ecrire_image(id, b"x"),
            Err(ErreurSync::IdentifiantInvalide(_))
        ));
        assert!(matches!(
            sync.ecrire_registre(id, &RegistreAppareil::default()),
            Err(ErreurSync::IdentifiantInvalide(_))
        ));
        assert!(matches!(
            sync.lire_element(id),
            Err(ErreurSync::IdentifiantInvalide(_))
        ));
    }
    assert_eq!(contenu(&dossier.0), avant);
    assert!(identifiant_valide("e0000000-0000-4000-8000-000000000001"));
    assert!(identifiant_valide(&"a".repeat(100)));
}

#[test]
fn fichier_d_un_autre_dossier_illisible() {
    let premier = DossierTemporaire::nouveau();
    let second = DossierTemporaire::nouveau();
    let a = creer(&premier);
    let b =
        DossierSync::creer_avec(second.0.clone(), "autre phrase", "autre phrase", ITERATIONS_ESSAI).unwrap();
    a.ecrire_element(&note("n1", "Secret", "Texte")).unwrap();
    fs::copy(
        premier.0.join("elements/n1.36e"),
        second.0.join("elements/n1.36e"),
    )
    .unwrap();
    assert!(matches!(
        b.lire_element("n1"),
        Err(ErreurSync::FichierIllisible(_))
    ));
    fs::write(second.0.join("elements/n2.36e"), b"\xff\xfe pas du base64").unwrap();
    assert!(matches!(
        b.lire_element("n2"),
        Err(ErreurSync::FichierIllisible(_))
    ));
}

/// Ni titre, ni texte, ni phrase en clair : ni dans les noms de fichiers, ni dans leurs octets.
#[test]
fn aucun_clair_dans_le_dossier() {
    let dossier = DossierTemporaire::nouveau();
    let sync = creer(&dossier);
    let tableau = TableData {
        rows: vec![
            vec!["Ingrédient".into(), "Quantité".into()],
            vec!["Cardamome verte".into(), "3 gousses".into()],
        ],
        ..TableData::default()
    };
    let notes = vec![
        Item {
            id: "n1".into(),
            title: "Projet Zéphyr confidentiel".into(),
            blocks: vec![
                Block {
                    text: "Rendez-vous chez Mireille Tournesol".into(),
                    ..Block::default()
                },
                Block {
                    genre: BlockType::Table,
                    table: Some(tableau),
                    ..Block::default()
                },
                Block {
                    genre: BlockType::Image,
                    text: "Plan du jardin suspendu".into(),
                    image: Some(ImageRef::nouvelle("img-9", "Q2xlRGVsSW1hZ2VJbnZlbnRlZQ==")),
                    ..Block::default()
                },
            ],
            ..Item::default()
        },
        Item {
            id: "d1".into(),
            genre: ItemType::Folder,
            title: "Carnet Albatros".into(),
            ..Item::default()
        },
    ];
    for item in &notes {
        sync.ecrire_element(item).unwrap();
    }
    sync.ecrire_image("img-9", b"contenu-img-invente-ParapluieMauve")
        .unwrap();
    sync.ecrire_registre(
        "pc-1",
        &RegistreAppareil {
            nom: "Ordinateur de Gaspard".into(),
            ..RegistreAppareil::default()
        },
    )
    .unwrap();
    sync.ecrire_suppressions(
        "pc-1",
        &AvisDeSuppression {
            avis: vec![AvisSuppression::nouveau("n-supprimee", 1)],
            ..AvisDeSuppression::default()
        },
    )
    .unwrap();

    let secrets = [
        "Projet Zéphyr confidentiel",
        "Zéphyr",
        "Mireille Tournesol",
        "Cardamome verte",
        "3 gousses",
        "Ingrédient",
        "Plan du jardin suspendu",
        "Q2xlRGVsSW1hZ2VJbnZlbnRlZQ==",
        "Carnet Albatros",
        "ParapluieMauve",
        "Ordinateur de Gaspard",
        "n-supprimee",
        PHRASE,
        "cheval",
    ];
    let fichiers = contenu(&dossier.0);
    assert!(fichiers.len() >= 6);
    for (nom, octets) in &fichiers {
        for secret in secrets {
            assert!(!nom.contains(secret), "« {secret} » dans le nom {nom}");
            let aiguille = secret.as_bytes();
            assert!(
                !octets.windows(aiguille.len()).any(|f| f == aiguille),
                "« {secret} » en clair dans {nom}"
            );
        }
    }
}

// ---------------------------------------------------------------- FR-101

/// Un fichier recopié sous le nom d'un autre élément n'est jamais pris pour celui-ci.
#[test]
fn element_lu_sous_un_autre_nom_refuse() {
    let dossier = DossierTemporaire::nouveau();
    let sync = creer(&dossier);
    sync.ecrire_element(&note("n1", "Original", "Texte")).unwrap();
    fs::copy(
        dossier.0.join("elements/n1.36e"),
        dossier.0.join("elements/n2.36e"),
    )
    .unwrap();
    match sync.lire_element("n2") {
        Err(ErreurSync::IdentiteIncorrecte { chemin, attendu, lu }) => {
            assert_eq!(chemin, dossier.0.join("elements").join("n2.36e"));
            assert_eq!((attendu.as_str(), lu.as_str()), ("n2", "n1"));
        }
        autre => panic!("{autre:?}"),
    }
    assert_eq!(sync.lire_element("n1").unwrap().unwrap().title, "Original");
    assert_eq!(
        sync.ids_elements().unwrap(),
        ["n1", "n2"],
        "listé, mais jamais lu comme n2"
    );
}

fn vieillir(chemin: &Path, age: std::time::Duration) {
    fs::File::options()
        .write(true)
        .open(chemin)
        .unwrap()
        .set_modified(std::time::SystemTime::now() - age)
        .unwrap();
}

/// Temporaires d'écritures interrompues : supprimés après 24 h, jamais avant (un autre appareil
/// peut être en train d'écrire), et rien d'autre n'est touché.
#[test]
fn temporaires_de_plus_de_24_heures_nettoyes() {
    let dossier = DossierTemporaire::nouveau();
    let sync = creer(&dossier);
    sync.ecrire_element(&note("n1", "Gardée", "Texte")).unwrap();
    sync.ecrire_image("i1", b"contenu-img").unwrap();
    let uuid = || note36_core::modele::nouvel_id();
    let heure = std::time::Duration::from_secs(3600);
    let vieux = [
        dossier.0.join(format!("36note-sync-{}.tmp", uuid())),
        dossier.0.join(format!("elements/n1-{}.tmp", uuid())),
        dossier.0.join(format!("images/i1-{}.tmp", uuid())),
        dossier.0.join(format!("suppressions/pc-{}.tmp", uuid())),
        dossier.0.join(format!("appareils/pc-{}.tmp", uuid())),
    ];
    let recents = [
        dossier.0.join(format!("elements/n2-{}.tmp", uuid())),
        dossier.0.join(format!("36note-sync-{}.tmp", uuid())),
    ];
    let etrangers = [
        dossier.0.join("elements/notes.tmp"),
        dossier.0.join("elements/n1-pas-un-uuid.tmp"),
        dossier.0.join(format!("elements/{}.tmp", uuid())),
        dossier.0.join("elements/n3.36e"),
        dossier.0.join("LISEZ-MOI.txt"),
    ];
    for chemin in vieux.iter().chain(&recents).chain(&etrangers) {
        fs::create_dir_all(chemin.parent().unwrap()).unwrap();
        fs::write(chemin, b"ecriture interrompue").unwrap();
    }
    for chemin in vieux.iter().chain(&etrangers) {
        vieillir(chemin, 25 * heure);
    }
    // 23 h : peut-être un appareil lent ou un service qui livre en retard.
    vieillir(&recents[0], 23 * heure);
    let element = dossier.0.join("elements/n1.36e");
    vieillir(&element, 48 * heure);

    // Mauvaise phrase : rien n'est touché.
    assert!(matches!(
        DossierSync::ouvrir(dossier.0.clone(), "mauvaise phrase"),
        Err(ErreurSync::PhraseIncorrecte)
    ));
    assert!(vieux.iter().all(|c| c.exists()));

    let rouvert = DossierSync::ouvrir(dossier.0.clone(), PHRASE).unwrap();
    for chemin in &vieux {
        assert!(!chemin.exists(), "supprimé : {}", chemin.display());
    }
    for chemin in recents.iter().chain(&etrangers) {
        assert!(chemin.exists(), "gardé : {}", chemin.display());
    }
    assert!(
        element.exists(),
        "un fichier d'élément n'est jamais un temporaire, même vieux"
    );
    assert_eq!(rouvert.lire_element("n1").unwrap().unwrap().title, "Gardée");
    assert_eq!(rouvert.lire_image("i1").unwrap().unwrap(), b"contenu-img");
    assert_eq!(rouvert.nettoyer_temporaires(AGE_TEMPORAIRE_PARTAGE), 0);
    assert_eq!(
        rouvert.nettoyer_temporaires(std::time::Duration::ZERO),
        2,
        "les récents, à âge nul"
    );
}

#[test]
fn reconnait_les_temporaires() {
    assert!(est_temporaire("n1-0b1c6a0e-8c53-4d7e-9f0a-2a7e1c5b9d11.tmp"));
    assert!(est_temporaire(
        "36note-sync-0B1C6A0E-8C53-4D7E-9F0A-2A7E1C5B9D11.tmp"
    ));
    assert!(
        !est_temporaire("0b1c6a0e-8c53-4d7e-9f0a-2a7e1c5b9d11.tmp"),
        "sans nom"
    );
    assert!(
        !est_temporaire("-0b1c6a0e-8c53-4d7e-9f0a-2a7e1c5b9d11.tmp"),
        "nom vide"
    );
    assert!(!est_temporaire("n1-0b1c6a0e-8c53-4d7e-9f0a-2a7e1c5b9d1z.tmp"));
    assert!(!est_temporaire("n1-0b1c6a0e08c53-4d7e-9f0a-2a7e1c5b9d11.tmp"));
    assert!(!est_temporaire("n1-0b1c6a0e-8c53-4d7e-9f0a-2a7e1c5b9d11.36e"));
    assert!(!est_temporaire("é.tmp"));
}

/// Remarque de revue de FR-101 : le registre ou les avis d'un appareil recopiés sous le nom d'un
/// autre (ou remis en arrière par le service de stockage) ne sont jamais pris pour les siens.
#[test]
fn registre_et_avis_d_un_autre_appareil_refuses() {
    let dossier = DossierTemporaire::nouveau();
    let sync = creer(&dossier);
    sync.ecrire_registre(
        "pc-1",
        &RegistreAppareil {
            nom: "Bureau".into(),
            ..RegistreAppareil::default()
        },
    )
    .unwrap();
    sync.ecrire_suppressions(
        "pc-1",
        &AvisDeSuppression {
            avis: vec![AvisSuppression::nouveau("n1", 5)],
            ..AvisDeSuppression::default()
        },
    )
    .unwrap();
    let racine = &dossier.0;
    fs::copy(
        racine.join("appareils").join("pc-1.36e"),
        racine.join("appareils").join("telephone.36e"),
    )
    .unwrap();
    fs::copy(
        racine.join("suppressions").join("pc-1.36e"),
        racine.join("suppressions").join("telephone.36e"),
    )
    .unwrap();
    assert!(matches!(
        sync.lire_registre("telephone"),
        Err(ErreurSync::IdentiteIncorrecte { ref attendu, ref lu, .. }) if attendu == "telephone" && lu == "pc-1"
    ));
    assert!(matches!(
        sync.lire_suppressions("telephone"),
        Err(ErreurSync::IdentiteIncorrecte { .. })
    ));
    assert_eq!(sync.lire_registre("pc-1").unwrap().unwrap().appareil, "pc-1");

    // Fichier ancien, sans appareil inscrit : accepté.
    let ancien =
        serde_json::to_vec(&json!({"format": 1, "nom": "Ancien", "derniereSynchro": 0, "empreintes": {}}))
            .unwrap();
    sync.ecrire_chiffre(&racine.join("appareils").join("ancien.36e"), &ancien)
        .unwrap();
    assert_eq!(sync.lire_registre("ancien").unwrap().unwrap().nom, "Ancien");
}
