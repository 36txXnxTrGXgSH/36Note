//! Tests de la règle de cohérence des coffres (D-028). Notes et clés inventées.

use super::*;
use crate::chiffrement::{JETON_CONTROLE, chiffrer_texte};
use crate::modele::ItemType;

/// Verrou et clé sans dérivation lente : seul compte que la clé ouvre le verrou.
fn verrou(sel: &str) -> (LockInfo, Cle) {
    let cle = Cle::aleatoire();
    let verrou = LockInfo {
        salt: sel.into(),
        check: chiffrer_texte(&cle, JETON_CONTROLE).unwrap(),
        biometric: None,
        auto_relock: false,
        iterations: 210_000,
        extra: Default::default(),
    };
    (verrou, cle)
}

fn dossier(id: &str, parent: Option<&str>) -> Item {
    Item {
        id: id.into(),
        parent_id: parent.map(str::to_owned),
        genre: ItemType::Folder,
        title: format!("Dossier {id}"),
        ..Item::default()
    }
}

fn coffre(id: &str, parent: Option<&str>, verrou: &LockInfo) -> Item {
    Item {
        lock: Some(verrou.clone()),
        lock_owner_id: Some(id.into()),
        ..dossier(id, parent)
    }
}

fn note(id: &str, parent: Option<&str>, texte: &str) -> Item {
    Item {
        id: id.into(),
        parent_id: parent.map(str::to_owned),
        genre: ItemType::Note,
        title: format!("Note {id}"),
        blocks: vec![Block {
            id: format!("{id}-b"),
            text: texte.into(),
            ..Block::default()
        }],
        ..Item::default()
    }
}

/// Note chiffrée avec `cle`, rattachée à `porteur`.
fn note_chiffree(id: &str, parent: Option<&str>, texte: &str, porteur: &str, cle: &Cle) -> Item {
    let claire = note(id, parent, texte);
    Item {
        encrypted: Some(encoder_blocs(cle, &claire.blocks).unwrap()),
        blocks: Vec::new(),
        lock_owner_id: Some(porteur.into()),
        ..claire
    }
}

fn trouver<'a>(items: &'a [Item], id: &str) -> &'a Item {
    items.iter().find(|i| i.id == id).unwrap()
}

fn texte_lu(trousseau: &Trousseau, item: &Item) -> String {
    trousseau.blocs_de(item).unwrap()[0].text.clone()
}

fn ids(liste: &[&str]) -> BTreeSet<String> {
    liste.iter().map(|id| (*id).to_owned()).collect()
}

#[test]
fn porteur_le_plus_proche_ancetre_verrouille() {
    let (v1, _) = verrou("c2VsMQ==");
    let (v2, _) = verrou("c2VsMg==");
    let mut boucle_a = dossier("a", Some("b"));
    boucle_a.lock_owner_id = None;
    let items = vec![
        coffre("C", None, &v1),
        dossier("D", Some("C")),
        note("n", Some("D"), "x"),
        coffre("C2", Some("D"), &v2),
        note("m", Some("C2"), "y"),
        note("libre", None, "z"),
        boucle_a,
        dossier("b", Some("a")),
    ];
    assert_eq!(porteur_de(&items, "n"), Some("C"));
    assert_eq!(porteur_de(&items, "D"), Some("C"));
    assert_eq!(porteur_de(&items, "C"), Some("C"), "le porteur se porte lui-même");
    assert_eq!(
        porteur_de(&items, "m"),
        Some("C2"),
        "le coffre imbriqué l'emporte"
    );
    assert_eq!(porteur_de(&items, "libre"), None);
    assert_eq!(porteur_de(&items, "absent"), None);
    assert_eq!(
        porteur_de(&items, "a"),
        None,
        "un cycle de parents n'a pas de porteur"
    );
}

/// Le scénario de la revue, coffre ouvert : la note en clair y est chiffrée avec sa clé.
#[test]
fn note_en_clair_dans_un_coffre_ouvert_y_est_chiffree() {
    let (v, cle) = verrou("c2Vs");
    let avant = vec![coffre("C", None, &v)];
    let releve = Releve::de(&avant);
    let mut items = avant.clone();
    items.push(note("n", Some("C"), "en clair"));
    let trousseau = Trousseau::nouveau();
    trousseau.ouvrir("C", cle);

    let bilan = faire_respecter(&releve, &mut items, ["n"], &trousseau).unwrap();
    assert_eq!(bilan.chiffres, ids(&["n"]));
    assert!(bilan.rattaches.is_empty() && bilan.verrous_changes.is_empty());
    let n = trouver(&items, "n");
    assert!(n.blocks.is_empty(), "rien en clair");
    assert_eq!(n.lock_owner_id.as_deref(), Some("C"));
    assert_eq!(texte_lu(&trousseau, n), "en clair");
}

/// Le scénario de la revue, coffre fermé : refus, rien de modifié.
#[test]
fn note_en_clair_dans_un_coffre_ferme_refusee() {
    let (v, _) = verrou("c2Vs");
    let avant = vec![coffre("C", None, &v)];
    let releve = Releve::de(&avant);
    let mut items = avant.clone();
    items.push(note("n", Some("C"), "en clair"));
    let intact = items.clone();

    let erreur = faire_respecter(&releve, &mut items, ["n"], &Trousseau::nouveau()).unwrap_err();
    assert_eq!(
        erreur,
        ErreurCoffre::CoffreFerme {
            porteur: "C".into(),
            element: "n".into()
        }
    );
    assert_eq!(items, intact);
}

/// Une clé ouverte avant un changement de mot de passe ne sert pas à chiffrer.
#[test]
fn cle_perimee_comptee_comme_coffre_ferme() {
    let (ancien, ancienne_cle) = verrou("YW5jaWVu");
    let (nouveau, _) = verrou("bm91dmVhdQ==");
    let releve = Releve::de(&[coffre("C", None, &ancien)]);
    let mut items = vec![coffre("C", None, &nouveau), note("n", Some("C"), "secret")];
    let trousseau = Trousseau::nouveau();
    trousseau.ouvrir("C", ancienne_cle);

    assert!(matches!(
        faire_respecter(&releve, &mut items, ["C", "n"], &trousseau),
        Err(ErreurCoffre::CoffreFerme { porteur, .. }) if porteur == "C"
    ));
}

/// Contenu chiffré à l'instant avec une clé que le verrou n'accepte plus : aucun mot de passe ne
/// l'ouvrirait. Coffre fermé (ou contenu fait avec une clé inconnue) : admis, faute de pouvoir
/// le vérifier.
#[test]
fn contenu_chiffre_avec_une_cle_perimee_refuse() {
    let (_, ancienne_cle) = verrou("YW5jaWVu");
    let (nouveau, nouvelle_cle) = verrou("bm91dmVhdQ==");
    let releve = Releve::de(&[coffre("C", None, &nouveau)]);
    let trousseau = Trousseau::nouveau();
    trousseau.ouvrir("C", ancienne_cle.clone());

    let mut items = vec![
        coffre("C", None, &nouveau),
        note_chiffree("n", Some("C"), "secret", "C", &ancienne_cle),
    ];
    let refus = faire_respecter(&releve, &mut items, ["n"], &trousseau);
    assert!(
        matches!(&refus, Err(ErreurCoffre::CoffreFerme { porteur, .. }) if porteur == "C"),
        "{refus:?}"
    );
    // La synchronisation, elle, apporte du contenu fait avec la nouvelle clé.
    items[1] = note_chiffree("n", Some("C"), "secret", "C", &nouvelle_cle);
    assert!(faire_respecter(&releve, &mut items, ["n"], &trousseau).is_ok());
}

/// Un dossier n'a pas de contenu : son renvoi se corrige même coffre fermé.
#[test]
fn dossier_rattache_sans_cle() {
    let (v, _) = verrou("c2Vs");
    let releve = Releve::de(&[coffre("C", None, &v)]);
    let mut items = vec![coffre("C", None, &v), dossier("d", Some("C"))];

    let bilan = faire_respecter(&releve, &mut items, ["d"], &Trousseau::nouveau()).unwrap();
    assert_eq!(bilan.rattaches, ids(&["d"]));
    assert_eq!(trouver(&items, "d").lock_owner_id.as_deref(), Some("C"));
}

/// Hors coffre : un renvoi en trop est retiré ; un contenu chiffré est refusé.
#[test]
fn hors_coffre() {
    let (_, cle) = verrou("c2Vs");
    let mut renvoi_en_trop = note("n", None, "clair");
    renvoi_en_trop.lock_owner_id = Some("ailleurs".into());
    let mut items = vec![renvoi_en_trop];
    let bilan = faire_respecter(&Releve::default(), &mut items, ["n"], &Trousseau::nouveau()).unwrap();
    assert_eq!(bilan.rattaches, ids(&["n"]));
    assert_eq!(items[0].lock_owner_id, None);

    let mut items = vec![note_chiffree("x", None, "secret", "ailleurs", &cle)];
    assert_eq!(
        faire_respecter(&Releve::default(), &mut items, ["x"], &Trousseau::nouveau()),
        Err(ErreurCoffre::CoffreIncoherent {
            element: "x".into(),
            raison: Incoherence::ChiffreHorsCoffre
        })
    );
}

#[test]
fn clair_et_chiffre_refuse() {
    let (v, cle) = verrou("c2Vs");
    let mut double = note_chiffree("n", Some("C"), "secret", "C", &cle);
    double.blocks = note("n", None, "fuite").blocks;
    let mut items = vec![coffre("C", None, &v), double];
    let trousseau = Trousseau::nouveau();
    trousseau.ouvrir("C", cle);
    let releve = Releve::de(&items);
    assert!(matches!(
        faire_respecter(&releve, &mut items, ["n"], &trousseau),
        Err(ErreurCoffre::CoffreIncoherent {
            raison: Incoherence::ClairEtChiffre,
            ..
        })
    ));
}

/// Chiffrée pour un autre porteur de même mot de passe : simplement rattachée, sans clé.
#[test]
fn autre_porteur_meme_mot_de_passe_rattache() {
    let (v, cle) = verrou("c2Vs");
    let mut items = vec![
        coffre("C", None, &v),
        coffre("Q", None, &v),
        note_chiffree("n", Some("C"), "secret", "Q", &cle),
    ];
    let releve = Releve::de(&items);
    let bilan = faire_respecter(&releve, &mut items, ["n"], &Trousseau::nouveau()).unwrap();
    assert_eq!(bilan.rattaches, ids(&["n"]));
    assert_eq!(trouver(&items, "n").lock_owner_id.as_deref(), Some("C"));
}

/// Chiffrée pour un autre mot de passe : rechiffrée si les deux coffres sont ouverts, refusée
/// sinon.
#[test]
fn autre_porteur_autre_mot_de_passe() {
    let (v, cle) = verrou("c2Vs");
    let (vq, cle_q) = verrou("cXVldQ==");
    let base = vec![
        coffre("C", None, &v),
        coffre("Q", None, &vq),
        note_chiffree("n", Some("C"), "secret", "Q", &cle_q),
    ];
    let releve = Releve::de(&base);

    let trousseau = Trousseau::nouveau();
    trousseau.ouvrir("C", cle.clone());
    let mut items = base.clone();
    assert!(matches!(
        faire_respecter(&releve, &mut items, ["n"], &trousseau),
        Err(ErreurCoffre::CoffreFerme { porteur, .. }) if porteur == "Q"
    ));
    assert_eq!(items, base);

    trousseau.ouvrir("Q", cle_q);
    let bilan = faire_respecter(&releve, &mut items, ["n"], &trousseau).unwrap();
    assert_eq!(bilan.chiffres, ids(&["n"]));
    let n = trouver(&items, "n");
    assert_eq!(n.lock_owner_id.as_deref(), Some("C"));
    assert_eq!(texte_lu(&trousseau, n), "secret");
}

/// Règle 4 : un mot de passe changé exige que les notes qu'il protège soient réécrites.
#[test]
fn verrou_change_sans_reecrire_ses_notes_refuse() {
    let (ancien, ancienne_cle) = verrou("YW5jaWVu");
    let (nouveau, nouvelle_cle) = verrou("bm91dmVhdQ==");
    let avant = vec![
        coffre("C", None, &ancien),
        note_chiffree("n", Some("C"), "secret", "C", &ancienne_cle),
    ];
    let releve = Releve::de(&avant);
    let trousseau = Trousseau::nouveau();
    trousseau.ouvrir("C", ancienne_cle);

    let mut items = vec![coffre("C", None, &nouveau), avant[1].clone()];
    assert_eq!(
        faire_respecter(&releve, &mut items, ["C"], &trousseau),
        Err(ErreurCoffre::CoffreIncoherent {
            element: "n".into(),
            raison: Incoherence::VerrouChange
        })
    );

    // Réécrite avec le nouveau mot de passe dans la même opération : admis.
    let mut items = vec![
        coffre("C", None, &nouveau),
        note_chiffree("n", Some("C"), "secret", "C", &nouvelle_cle),
    ];
    let bilan = faire_respecter(&releve, &mut items, ["C", "n"], &trousseau).unwrap();
    assert_eq!(bilan.verrous_changes, ids(&["C"]));
    assert!(bilan.modifies().next().is_none());
}

/// Règle 4 : un verrou retiré exige que ses notes ressortent en clair, réécrites.
#[test]
fn verrou_retire() {
    let (v, cle) = verrou("c2Vs");
    let avant = vec![
        coffre("C", None, &v),
        note_chiffree("n", Some("C"), "secret", "C", &cle),
    ];
    let releve = Releve::de(&avant);

    let mut items = vec![dossier("C", None), avant[1].clone()];
    assert!(matches!(
        faire_respecter(&releve, &mut items, ["C"], &Trousseau::nouveau()),
        Err(ErreurCoffre::CoffreIncoherent {
            raison: Incoherence::ChiffreHorsCoffre,
            ..
        })
    ));

    let mut items = vec![dossier("C", None), note("n", Some("C"), "secret")];
    let bilan = faire_respecter(&releve, &mut items, ["C", "n"], &Trousseau::nouveau()).unwrap();
    assert_eq!(bilan.verrous_changes, ids(&["C"]));
}

/// Un dossier déplacé dans un coffre y entraîne ses descendants ; une incohérence ancienne
/// ailleurs dans la base n'est pas examinée.
#[test]
fn dossier_deplace_dans_un_coffre_entraine_ses_descendants() {
    let (v, cle) = verrou("c2Vs");
    let mut ancienne = note("vieille", Some("C"), "déjà là");
    ancienne.lock_owner_id = Some("C".into());
    let avant = vec![
        coffre("C", None, &v),
        dossier("D", None),
        note("m", Some("D"), "dedans"),
        ancienne,
    ];
    let releve = Releve::de(&avant);
    let mut items = avant.clone();
    items[1].parent_id = Some("C".into());

    let trousseau = Trousseau::nouveau();
    assert!(matches!(
        faire_respecter(&releve, &mut items, ["D"], &trousseau),
        Err(ErreurCoffre::CoffreFerme { element, .. }) if element == "m"
    ));

    trousseau.ouvrir("C", cle);
    let bilan = faire_respecter(&releve, &mut items, ["D"], &trousseau).unwrap();
    assert_eq!(bilan.chiffres, ids(&["m"]));
    assert_eq!(bilan.rattaches, ids(&["D"]));
    assert_eq!(texte_lu(&trousseau, trouver(&items, "m")), "dedans");
    assert_eq!(
        trouver(&items, "vieille").blocks.len(),
        1,
        "hors de l'opération : pas touchée"
    );
}

/// D-032 point 4 : une note arrivée déjà chiffrée pour son porteur doit se déchiffrer avec sa
/// clé quand le coffre est ouvert ; coffre fermé, elle est admise telle quelle.
#[test]
fn charge_entrante_verifiee_coffre_ouvert() {
    let (v, cle) = verrou("c2Vs");
    let etrangere = Cle::aleatoire();
    let releve = Releve::de(&[coffre("C", None, &v), coffre("Q", None, &v)]);
    let base = |note: Item| vec![coffre("C", None, &v), coffre("Q", None, &v), note];
    let ouvert = Trousseau::nouveau();
    ouvert.ouvrir("C", cle.clone());

    // Bonne clé : admise, rien à réparer.
    let mut items = base(note_chiffree("n", Some("C"), "secret", "C", &cle));
    let bilan = faire_respecter(&releve, &mut items, ["n"], &ouvert).unwrap();
    assert!(bilan.modifies().next().is_none());

    // Mauvaise clé, coffre ouvert : refus typé, sans contenu, rien de modifié.
    let mut items = base(note_chiffree("n", Some("C"), "secret", "C", &etrangere));
    let intact = items.clone();
    let erreur = faire_respecter(&releve, &mut items, ["n"], &ouvert).unwrap_err();
    assert_eq!(
        erreur,
        ErreurCoffre::CoffreIncoherent {
            element: "n".into(),
            raison: Incoherence::Indechiffrable
        }
    );
    assert!(!erreur.to_string().contains("secret"));
    assert_eq!(items, intact);

    // Même chose pour une note rattachée depuis un porteur de même mot de passe.
    let mut items = base(note_chiffree("n", Some("C"), "secret", "Q", &etrangere));
    assert!(matches!(
        faire_respecter(&releve, &mut items, ["n"], &ouvert),
        Err(ErreurCoffre::CoffreIncoherent {
            raison: Incoherence::Indechiffrable,
            ..
        })
    ));

    // Coffre fermé : vérification impossible, admise telle quelle.
    let mut items = base(note_chiffree("n", Some("C"), "secret", "C", &etrangere));
    let bilan = faire_respecter(&releve, &mut items, ["n"], &Trousseau::nouveau()).unwrap();
    assert!(bilan.modifies().next().is_none());

    // Une note déjà là, que l'opération ne touche pas, n'est pas examinée.
    let mut items = base(note_chiffree("vieille", Some("C"), "ancien", "C", &etrangere));
    items.push(note("m", Some("C"), "nouvelle"));
    let bilan = faire_respecter(&releve, &mut items, ["m"], &ouvert).unwrap();
    assert_eq!(bilan.chiffres, ids(&["m"]));
}
