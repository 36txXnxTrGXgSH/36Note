use std::sync::Arc;

use super::*;
use crate::chiffrement::vecteurs::{en, lire, octets, texte};
use crate::chiffrement::{JETON_CONTROLE, TAILLE_SEL, dechiffrer_texte, en_base64};
use crate::modele::{BlockType, ImageRef, LockInfo, TableData};

const MOT_DE_PASSE: &str = "coffre-essai-invente";

fn mdp(texte: &str) -> Zeroizing<String> {
    Zeroizing::new(texte.to_owned())
}

/// Verrou à un seul tour (rapide) et sa clé ; `verifier` lit les itérations du verrou.
fn verrou_rapide(mot_de_passe: &str) -> (LockInfo, Cle) {
    let sel = [5u8; TAILLE_SEL];
    let cle = chiffrement::deriver_cle(mot_de_passe, &sel, 1);
    let verrou = LockInfo {
        salt: en_base64(&sel),
        check: chiffrement::chiffrer_texte(&cle, JETON_CONTROLE).unwrap(),
        biometric: None,
        auto_relock: false,
        iterations: 1,
        extra: Default::default(),
    };
    (verrou, cle)
}

/// Dossier porteur d'un verrou.
fn coffre(id: &str) -> (Item, Cle) {
    let (verrou, cle) = verrou_rapide(MOT_DE_PASSE);
    let item = Item {
        id: id.to_owned(),
        genre: crate::modele::ItemType::Folder,
        title: "Coffre inventé".into(),
        lock_owner_id: Some(id.to_owned()),
        lock: Some(verrou),
        ..Item::default()
    };
    (item, cle)
}

fn blocs(texte: &str) -> Vec<Block> {
    let mut image = ImageRef::nouvelle("img-1", Cle::aleatoire().en_base64());
    image.mime = "image/png".into();
    vec![
        Block {
            id: "b-1".into(),
            text: texte.to_owned(),
            ..Block::default()
        },
        Block {
            id: "b-2".into(),
            genre: BlockType::Table,
            table: Some(TableData::default()),
            ..Block::default()
        },
        Block {
            id: "b-3".into(),
            genre: BlockType::Image,
            image: Some(image),
            ..Block::default()
        },
    ]
}

/// Note chiffrée par la clé du porteur.
fn note_chiffree(id: &str, porteur: &str, cle: &Cle, texte: &str) -> Item {
    let contenu = blocs(texte);
    Item {
        id: id.to_owned(),
        parent_id: Some(porteur.to_owned()),
        title: format!("Note {id}"),
        encrypted: Some(encoder_blocs(cle, &contenu).unwrap()),
        lock_owner_id: Some(porteur.to_owned()),
        image_ids: images::referencees(&contenu),
        ..Item::default()
    }
}

fn note_claire(texte: &str) -> Item {
    Item {
        title: "Note claire".into(),
        blocks: blocs(texte),
        ..Item::default()
    }
}

// ---------------------------------------------------------------- clés

#[test]
fn partageable_entre_fils() {
    fn partageable<T: Send + Sync>() {}
    partageable::<Trousseau>();
    partageable::<Arc<Trousseau>>();
}

#[test]
fn ouvrir_fermer_et_etat_des_cles() {
    let trousseau = Trousseau::nouveau();
    let (dossier, cle) = coffre("coffre-a");
    let note = note_chiffree("note-1", "coffre-a", &cle, "x");
    assert!(trousseau.est_verrouille(&note));
    assert!(trousseau.est_verrouille(&dossier));
    assert!(trousseau.cle_pour(&note).is_none());
    assert!(
        !trousseau.est_verrouille(&note_claire("y")),
        "une note en clair n'est jamais fermée"
    );
    assert!(trousseau.cle_pour(&note_claire("y")).is_none());

    trousseau.ouvrir("coffre-a", cle.clone());
    assert!(!trousseau.est_verrouille(&note));
    assert_eq!(trousseau.cle_pour(&note).unwrap().octets(), cle.octets());
    assert_eq!(trousseau.cle_de("coffre-a").unwrap().octets(), cle.octets());
    assert_eq!(trousseau.ids_ouverts(), BTreeSet::from(["coffre-a".to_owned()]));

    trousseau.fermer("coffre-a");
    assert!(trousseau.est_verrouille(&note));
    assert!(trousseau.ids_ouverts().is_empty());
    trousseau.fermer("inconnu");
}

#[test]
fn tout_fermer_dit_s_il_y_avait_quelque_chose() {
    let trousseau = Trousseau::nouveau();
    assert!(!trousseau.tout_fermer());
    let (_, cle) = coffre("a");
    trousseau.ouvrir("a", cle.clone());
    trousseau.ouvrir("b", cle.clone());
    let note = note_chiffree("n", "a", &cle, "secret");
    assert!(trousseau.blocs_de(&note).is_some());
    assert!(trousseau.tout_fermer());
    assert!(trousseau.ids_ouverts().is_empty());
    assert_eq!(trousseau.nb_contenus(), 0);
    assert!(trousseau.blocs_de(&note).is_none());
    assert!(!trousseau.tout_fermer());
}

#[test]
fn deverrouiller_bon_et_mauvais_mot_de_passe() {
    let trousseau = Trousseau::nouveau();
    let (dossier, cle) = coffre("coffre-a");
    assert_eq!(
        trousseau.deverrouiller(&dossier, mdp("mauvais")),
        Err(ErreurAcces::MotDePasseIncorrect)
    );
    assert!(trousseau.ids_ouverts().is_empty(), "aucune clé conservée");

    trousseau.deverrouiller(&dossier, mdp(MOT_DE_PASSE)).unwrap();
    assert_eq!(trousseau.cle_de("coffre-a").unwrap().octets(), cle.octets());

    let sans_verrou = note_claire("z");
    assert_eq!(
        trousseau.deverrouiller(&sans_verrou, mdp(MOT_DE_PASSE)),
        Err(ErreurAcces::PasDeVerrou)
    );
}

#[test]
fn oublier_des_elements_supprimes() {
    let trousseau = Trousseau::nouveau();
    let (_, cle) = coffre("a");
    trousseau.ouvrir("a", cle.clone());
    trousseau.ouvrir("b", cle.clone());
    let de_a = note_chiffree("n-a", "a", &cle, "1");
    let de_b = note_chiffree("n-b", "b", &cle, "2");
    let autre_de_b = note_chiffree("n-b2", "b", &cle, "3");
    for note in [&de_a, &de_b, &autre_de_b] {
        trousseau.blocs_de(note).unwrap();
    }
    assert_eq!(trousseau.nb_contenus(), 3);

    // Porteur « a » supprimé : sa clé et le contenu de ses notes partent.
    trousseau.oublier(["a"]);
    assert!(!trousseau.est_ouvert("a"));
    assert_eq!(trousseau.nb_contenus(), 2);
    // Note supprimée : seul son contenu part.
    trousseau.oublier(vec!["n-b".to_owned()]);
    assert!(trousseau.est_ouvert("b"));
    assert_eq!(trousseau.nb_contenus(), 1);
    trousseau.oublier_contenu(["n-b2"]);
    assert_eq!(trousseau.nb_contenus(), 0);
    assert!(trousseau.est_ouvert("b"));
}

// ---------------------------------------------------------------- lecture

#[test]
fn blocs_d_une_note_en_clair() {
    let trousseau = Trousseau::nouveau();
    let note = note_claire("visible");
    assert_eq!(trousseau.blocs_de(&note).unwrap(), note.blocks);
    assert_eq!(trousseau.nb_contenus(), 0, "rien en cache pour une note en clair");
}

#[test]
fn blocs_d_une_note_chiffree() {
    let trousseau = Trousseau::nouveau();
    let (_, cle) = coffre("coffre-a");
    let note = note_chiffree("note-1", "coffre-a", &cle, "secret inventé");
    assert!(trousseau.blocs_de(&note).is_none(), "sans clé");

    trousseau.ouvrir("coffre-a", cle.clone());
    let lus = trousseau.blocs_de(&note).unwrap();
    assert_eq!(lus[0].text, "secret inventé");
    assert_eq!(lus.len(), 3);
    assert_eq!(trousseau.nb_contenus(), 1, "mis en cache");
    assert_eq!(trousseau.blocs_de(&note).unwrap(), lus, "lu depuis le cache");

    // Une autre charge (synchro, import) n'est pas masquée par le cache.
    let remplacee = Item {
        encrypted: note_chiffree("note-1", "coffre-a", &cle, "nouveau texte").encrypted,
        ..note.clone()
    };
    assert_eq!(trousseau.blocs_de(&remplacee).unwrap()[0].text, "nouveau texte");

    // Une charge qui ne se déchiffre pas : rien, sans panique.
    let abimee = Item {
        id: "note-2".into(),
        encrypted: Some("pas une charge".into()),
        ..note.clone()
    };
    assert!(trousseau.blocs_de(&abimee).is_none());
    let pas_des_blocs = Item {
        id: "note-3".into(),
        encrypted: Some(chiffrement::chiffrer_texte(&cle, "{\"pas\":\"une liste\"}").unwrap()),
        ..note.clone()
    };
    assert!(trousseau.blocs_de(&pas_des_blocs).is_none());
    // Chiffrée mais sans porteur : illisible.
    let orpheline = Item {
        lock_owner_id: None,
        ..note
    };
    assert!(trousseau.blocs_de(&orpheline).is_none());
}

#[test]
fn fermer_efface_le_contenu_de_toutes_les_notes_du_porteur() {
    let trousseau = Trousseau::nouveau();
    let (_, cle_a) = coffre("a");
    let cle_b = Cle::aleatoire();
    trousseau.ouvrir("a", cle_a.clone());
    trousseau.ouvrir("b", cle_b.clone());
    let a1 = note_chiffree("a1", "a", &cle_a, "un");
    let a2 = note_chiffree("a2", "a", &cle_a, "deux");
    let b1 = note_chiffree("b1", "b", &cle_b, "trois");
    for note in [&a1, &a2, &b1] {
        assert!(trousseau.blocs_de(note).is_some());
    }
    assert_eq!(trousseau.nb_contenus(), 3);

    trousseau.fermer("a");
    assert_eq!(trousseau.nb_contenus(), 1, "seul le contenu de « b » reste");
    assert!(trousseau.blocs_de(&a1).is_none());
    assert!(trousseau.blocs_de(&a2).is_none());
    assert_eq!(trousseau.blocs_de(&b1).unwrap()[0].text, "trois");
}

#[test]
fn vecteur_android_note_protegee() {
    let vecteur = lire("android", "note-protegee.json");
    let item: Item = en(&vecteur["item"]);
    let trousseau = Trousseau::nouveau();
    assert!(trousseau.est_verrouille(&item));
    assert!(trousseau.blocs_de(&item).is_none());
    assert_eq!(
        trousseau.deverrouiller(&item, mdp("note-protegee-fictive")),
        Err(ErreurAcces::MotDePasseIncorrect)
    );
    trousseau
        .deverrouiller(&item, mdp(texte(&vecteur, "motDePasse")))
        .unwrap();
    assert_eq!(
        trousseau.cle_pour(&item).unwrap().octets()[..],
        octets(&vecteur, "cleDerivee")
    );

    let blocs = trousseau.blocs_de(&item).unwrap();
    let attendus: Vec<Block> = en(&vecteur["blocsEnClair"]);
    assert_eq!(blocs, attendus);
    // Réécrits par Rust, ces blocs donnent exactement le JSON chiffré par Android.
    assert_eq!(
        serde_json::to_string(&blocs).unwrap(),
        texte(&vecteur, "blocsEnClairTexte")
    );

    // Réécriture par le PC, relue par une clé fraîche (comme Android le ferait).
    let ecrit = trousseau.preparer_ecriture(&item, blocs.clone()).unwrap();
    let cle = chiffrement::verifier(item.lock.as_ref().unwrap(), texte(&vecteur, "motDePasse")).unwrap();
    let clair = dechiffrer_texte(&cle, ecrit.encrypted.as_deref().unwrap()).unwrap();
    assert_eq!(clair, texte(&vecteur, "blocsEnClairTexte"));
}

// ---------------------------------------------------------------- écriture

#[test]
fn ecrire_une_note_en_clair() {
    let trousseau = Trousseau::nouveau();
    let ancienne = Item {
        encrypted: Some("reste d'une ancienne protection".into()),
        image_ids: vec!["perimee".into()],
        ..note_claire("avant")
    };
    let nouveaux = blocs("après");
    let ecrit = trousseau.preparer_ecriture(&ancienne, nouveaux.clone()).unwrap();
    assert_eq!(ecrit.blocks, nouveaux);
    assert_eq!(ecrit.encrypted, None);
    assert_eq!(ecrit.image_ids, ["img-1"]);
    assert!(ecrit.updated_at > 0);
    assert_eq!(
        (ecrit.id.as_str(), ecrit.title.as_str()),
        (ancienne.id.as_str(), "Note claire")
    );
}

#[test]
fn ecrire_une_note_protegee_ouverte() {
    let trousseau = Trousseau::nouveau();
    let (_, cle) = coffre("coffre-a");
    trousseau.ouvrir("coffre-a", cle.clone());
    let note = note_chiffree("note-1", "coffre-a", &cle, "avant");
    let mut nouveaux = blocs("après 😀");
    nouveaux[2].image.as_mut().unwrap().id = "img-2".into();

    let ecrit = trousseau.preparer_ecriture(&note, nouveaux.clone()).unwrap();
    assert!(ecrit.blocks.is_empty());
    assert_ne!(ecrit.encrypted, note.encrypted);
    assert_eq!(ecrit.image_ids, ["img-2"]);
    assert_eq!(ecrit.lock_owner_id.as_deref(), Some("coffre-a"));

    // JSON compact, tous champs écrits (nuls et valeurs par défaut compris).
    let clair = dechiffrer_texte(&cle, ecrit.encrypted.as_deref().unwrap()).unwrap();
    assert_eq!(clair, serde_json::to_string(&nouveaux).unwrap());
    assert!(!clair.contains('\n') && !clair.contains(": "));
    for champ in [
        "\"table\":null",
        "\"spans\":[]",
        "\"alignement\":null",
        "\"largeurPc\":0",
    ] {
        assert!(clair.contains(champ), "{champ} écrit");
    }
    // Le cache suit : relire la note écrite ne la redéchiffre pas et donne le nouveau contenu.
    assert_eq!(trousseau.blocs_de(&ecrit).unwrap(), nouveaux);
    assert_eq!(trousseau.nb_contenus(), 1);
}

#[test]
fn ecrire_une_note_verrouillee_est_refuse() {
    let trousseau = Trousseau::nouveau();
    let (_, cle) = coffre("coffre-a");
    let note = note_chiffree("note-1", "coffre-a", &cle, "avant");
    let copie = note.clone();
    assert_eq!(
        trousseau.preparer_ecriture(&note, blocs("tentative")),
        Err(ErreurAcces::Verrouille)
    );
    assert_eq!(note, copie, "élément intact");
    assert_eq!(trousseau.nb_contenus(), 0, "rien en cache");
}

// ---------------------------------------------------------------- fils et secrets

#[test]
fn lectures_concurrentes_sans_panique_ni_interblocage() {
    let trousseau = Arc::new(Trousseau::nouveau());
    let (_, cle) = coffre("coffre-a");
    trousseau.ouvrir("coffre-a", cle.clone());
    let notes: Arc<Vec<Item>> = Arc::new(
        (0..8)
            .map(|i| note_chiffree(&format!("note-{i}"), "coffre-a", &cle, &format!("texte {i}")))
            .collect(),
    );
    let fils: Vec<_> = (0..4)
        .map(|fil| {
            let trousseau = Arc::clone(&trousseau);
            let notes = Arc::clone(&notes);
            let cle = cle.clone();
            std::thread::spawn(move || {
                for tour in 0..1000 {
                    let i = (fil + tour) % notes.len();
                    // Le fil 0 referme et rouvre de temps en temps, et écrit.
                    if fil == 0 && tour % 100 == 50 {
                        trousseau.fermer("coffre-a");
                        assert!(trousseau.blocs_de(&notes[i]).is_none(), "refermé");
                        trousseau.ouvrir("coffre-a", cle.clone());
                    }
                    if fil == 1 && tour % 100 == 0 {
                        let _ = trousseau.preparer_ecriture(&notes[i], blocs(&format!("texte {i}")));
                    }
                    if let Some(lus) = trousseau.blocs_de(&notes[i]) {
                        assert_eq!(lus[0].text, format!("texte {i}"));
                    }
                }
            })
        })
        .collect();
    for fil in fils {
        fil.join().expect("aucun fil ne panique");
    }
    assert!(trousseau.est_ouvert("coffre-a"));
}

#[test]
fn debug_et_erreurs_sans_secret() {
    let trousseau = Trousseau::nouveau();
    let (_, cle) = coffre("coffre-a");
    trousseau.ouvrir("coffre-a", cle.clone());
    let note = note_chiffree("note-1", "coffre-a", &cle, "clair-secret-invente");
    trousseau.blocs_de(&note).unwrap();

    let debug = format!("{trousseau:?} {trousseau:#?}");
    assert_eq!(format!("{trousseau:?}"), "Trousseau { ouverts: 1, contenus: 1 }");
    let erreurs = [
        ErreurAcces::MotDePasseIncorrect,
        ErreurAcces::PasDeVerrou,
        ErreurAcces::Verrouille,
        ErreurAcces::Serialisation,
        ErreurAcces::Chiffrement(ErreurChiffrement::Authentification),
    ];
    let mut textes = vec![debug];
    for erreur in erreurs {
        textes.push(erreur.to_string());
        textes.push(format!("{erreur:?}"));
    }
    let cle_b64 = cle.en_base64();
    for texte in textes {
        for secret in [MOT_DE_PASSE, "clair-secret-invente", cle_b64.as_str(), "coffre-a"] {
            assert!(!texte.contains(secret), "« {texte} » contient « {secret} »");
        }
    }
}

#[test]
fn effacement_des_blocs_en_cache() {
    let mut contenu = blocs("à effacer");
    contenu[1].table.as_mut().unwrap().rows[0][0] = "cellule".into();
    effacer_blocs(&mut contenu);
    assert!(contenu[0].text.is_empty());
    assert!(
        contenu[1]
            .table
            .as_ref()
            .unwrap()
            .rows
            .iter()
            .flatten()
            .all(String::is_empty)
    );
    assert!(contenu[2].image.as_ref().unwrap().key.is_empty());
}
