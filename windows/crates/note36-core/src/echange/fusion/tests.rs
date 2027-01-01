//! Tests de la fusion d'une sauvegarde (FR-017), portés de `BackupRoundTripTest.kt`,
//! `MergeAndSortTest.kt` et `ui/ImportFlowTest.kt`. Notes et mots de passe inventés.

use std::sync::OnceLock;

use zeroize::Zeroizing;

use super::*;
use crate::chiffrement::{Cle, creer_verrou};
use crate::echange::{analyser_36note, document_36note, exporter, renumeroter, sous_arbre};
use crate::essais::DossierTemporaire;
use crate::images;
use crate::magasin::Emplacement;
use crate::modele::{Block, ItemType, LockInfo};
use crate::trousseau::encoder_blocs;

const MAINTENANT: i64 = 1_765_000_000_000;

fn ids_successifs() -> impl FnMut() -> String {
    let mut compteur = 0;
    move || {
        compteur += 1;
        format!("new-{compteur}")
    }
}

fn fusion(
    importes: &[Item],
    existants: &[Item],
    destination: Option<&str>,
    porteur: Option<&str>,
    strategie: Strategie,
) -> Resultat {
    fusionner_avec(
        importes,
        existants,
        destination,
        porteur,
        strategie,
        MAINTENANT,
        &mut ids_successifs(),
    )
}

fn plus_recente(importes: &[Item], existants: &[Item]) -> Resultat {
    fusion(importes, existants, None, None, Strategie::PlusRecente)
}

fn note(id: &str, titre: &str, parent: Option<&str>, modifiee: i64, texte: &str) -> Item {
    Item {
        id: id.into(),
        parent_id: parent.map(str::to_owned),
        genre: ItemType::Note,
        title: titre.into(),
        updated_at: modifiee,
        blocks: vec![Block {
            id: format!("{id}-b"),
            text: texte.into(),
            ..Block::default()
        }],
        ..Item::default()
    }
}

fn dossier(id: &str, titre: &str, parent: Option<&str>) -> Item {
    Item {
        id: id.into(),
        parent_id: parent.map(str::to_owned),
        genre: ItemType::Folder,
        title: titre.into(),
        ..Item::default()
    }
}

fn verrou_factice(sel: &str) -> LockInfo {
    LockInfo {
        salt: sel.into(),
        check: "Y2hlY2s=".into(),
        biometric: None,
        auto_relock: false,
        iterations: 210_000,
        extra: Default::default(),
    }
}

/// Base d'exemple de `BackupRoundTripTest` : un dossier ordinaire et un dossier protégé.
fn base_exemple() -> Vec<Item> {
    let verrou = verrou_factice("c2VsMTIz");
    vec![
        Item {
            updated_at: 1_000,
            ..dossier("f1", "Travail", None)
        },
        note("n1", "Réunion", Some("f1"), 2_000, "ordre du jour"),
        Item {
            updated_at: 3_000,
            lock: Some(verrou),
            lock_owner_id: Some("f2".into()),
            ..dossier("f2", "Privé", None)
        },
        // Protégée par le dossier : pas de verrou propre.
        Item {
            blocks: Vec::new(),
            encrypted: Some("Y2hpZmZyZQ==".into()),
            lock_owner_id: Some("f2".into()),
            ..note("n2", "Codes", Some("f2"), 4_000, "")
        },
        note("n3", "Idées", None, 5_000, ""),
    ]
}

/// Le parcours réel : exporter la base, relire le fichier (renumérotation), fusionner.
fn reimporter(base: &[Item]) -> Resultat {
    let fichier = document_36note(base, &BTreeMap::new(), MAINTENANT).unwrap();
    let relus = analyser_36note(&fichier, None).unwrap();
    plus_recente(&relus, base)
}

fn appliquer(base: &[Item], resultat: &Resultat) -> Vec<Item> {
    base.iter()
        .map(|i| resultat.remplaces.get(&i.id).unwrap_or(i).clone())
        .chain(resultat.inseres.iter().cloned())
        .collect()
}

fn titres(items: &[Item]) -> Vec<String> {
    let mut titres: Vec<String> = items.iter().map(|i| i.title.clone()).collect();
    titres.sort();
    titres
}

// ---------------------------------------------------------------- stratégies

#[test]
fn strategies_et_libelles_comme_android() {
    assert_eq!(
        Strategie::TOUTES.map(Strategie::libelle),
        [
            "Garder la version la plus récente",
            "Remplacer par le fichier importé",
            "Garder mes notes actuelles"
        ]
    );
    assert_eq!(
        Strategie::TOUTES.map(Strategie::detail),
        [
            "Compare les dates de modification, élément par élément.",
            "La sauvegarde écrase les versions présentes sur cet appareil.",
            "Seuls les éléments absents de cet appareil sont ajoutés."
        ]
    );
}

#[test]
fn nom_normalise_retire_les_suffixes() {
    assert_eq!(nom_normalise("  Réunion  "), "réunion");
    assert_eq!(nom_normalise("Réunion (importé)"), "réunion");
    assert_eq!(nom_normalise("Réunion (IMPORTÉ) (importé) "), "réunion");
    assert_eq!(
        nom_normalise("(importé)"),
        "(importé)",
        "le suffixe exige l'espace qui le précède"
    );
    assert_eq!(
        nom_normalise(" (importé)"),
        "(importé)",
        "bords retirés d'abord, comme Android"
    );
    assert_eq!(nom_normalise("x (importé)"), "x");
    assert_eq!(nom_normalise("Réunion (importée)"), "réunion (importée)");
    assert_eq!(nom_normalise("ÉTÉ 😀"), "été 😀");
}

/// Une note modifiée des deux côtés : chaque stratégie décide comme Android.
#[test]
fn chaque_strategie_sur_une_note_modifiee_des_deux_cotes() {
    let existants = vec![Item {
        pinned: true,
        position: 7,
        ..note("n1", "Journal", None, 5_000, "version de l'appareil")
    }];
    let plus_vieille = vec![note("N", "Journal", None, 2_000, "version du fichier")];
    let plus_neuve = vec![note("N", "Journal", None, 9_000, "version du fichier")];

    let r = fusion(&plus_neuve, &existants, None, None, Strategie::PlusRecente);
    assert_eq!(r.remplaces["n1"].blocks[0].text, "version du fichier");
    assert_eq!((r.inseres.len(), r.ignores, r.conflits), (0, 0, 1));
    let r = fusion(&plus_vieille, &existants, None, None, Strategie::PlusRecente);
    assert!(r.remplaces.is_empty() && r.inseres.is_empty());
    assert_eq!((r.ignores, r.conflits), (1, 1));

    for importes in [&plus_vieille, &plus_neuve] {
        let r = fusion(importes, &existants, None, None, Strategie::Remplacer);
        let remplacee = &r.remplaces["n1"];
        assert_eq!(remplacee.blocks[0].text, "version du fichier");
        assert_eq!(remplacee.id, "n1", "même identifiant");
        assert!(
            remplacee.pinned && remplacee.position == 7,
            "épingle et place de l'appareil"
        );
        assert_eq!(r.conflits, 1);

        let r = fusion(importes, &existants, None, None, Strategie::GarderLesMiennes);
        assert!(r.remplaces.is_empty() && r.inseres.is_empty());
        assert_eq!((r.ignores, r.conflits), (1, 1));
    }
}

// ---------------------------------------------------------------- BackupRoundTripTest

#[test]
fn reimporter_sa_propre_sauvegarde_ne_cree_aucun_doublon() {
    let base = base_exemple();
    let r = reimporter(&base);
    assert!(r.inseres.is_empty(), "dupliqués : {:?}", titres(&r.inseres));
    assert!(r.remplaces.is_empty());
    assert!(!r.inseres.iter().any(|i| i.title.starts_with("Codes")));
}

#[test]
fn deux_imports_successifs_restent_stables() {
    let base = base_exemple();
    assert!(reimporter(&base).inseres.is_empty());
    assert!(reimporter(&base).inseres.is_empty());
}

#[test]
fn importer_dans_un_dossier_protege_ne_duplique_pas() {
    let verrou = verrou_factice("c2VsMTIz");
    let coffre = Item {
        lock: Some(verrou),
        lock_owner_id: Some("coffre".into()),
        ..dossier("coffre", "Coffre", None)
    };
    // Déjà adoptée par le coffre (chiffrée avec sa clé).
    let adoptee = Item {
        blocks: Vec::new(),
        encrypted: Some("Y2hpZmZyZQ==".into()),
        lock_owner_id: Some("coffre".into()),
        ..note("n1", "Courses", Some("coffre"), 1_000, "")
    };
    let mut base = vec![coffre, adoptee];
    // La même note dans le fichier, en clair (exportée avant protection).
    let fichier = vec![note("N", "Courses", None, 1_000, "lait")];
    for tour in 0..3 {
        let texte = document_36note(&fichier, &BTreeMap::new(), MAINTENANT).unwrap();
        let relus = analyser_36note(&texte, Some("coffre")).unwrap();
        let r = fusion(
            &relus,
            &base,
            Some("coffre"),
            Some("coffre"),
            Strategie::PlusRecente,
        );
        assert!(
            r.inseres.is_empty(),
            "doublon au tour {tour} : {:?}",
            titres(&r.inseres)
        );
        base = appliquer(&base, &r);
    }
    assert_eq!(base.len(), 2);
}

#[test]
fn une_echeance_deja_passee_n_est_pas_reprise() {
    let base = vec![note("n1", "Projet", None, 1_000, "")];
    let fichier = vec![Item {
        expires_at: Some(MAINTENANT - 60_000),
        ..note("N", "Projet", None, 9_000, "")
    }];
    let r = plus_recente(&fichier, &base);
    assert_eq!(
        r.remplaces["n1"].expires_at, None,
        "sinon la note serait effacée dans la minute"
    );
    // Une échéance à venir, elle, est reprise.
    let fichier = vec![Item {
        expires_at: Some(MAINTENANT + 60_000),
        ..note("N", "Projet", None, 9_000, "")
    }];
    assert_eq!(
        plus_recente(&fichier, &base).remplaces["n1"].expires_at,
        Some(MAINTENANT + 60_000)
    );
}

#[test]
fn rejoindre_un_dossier_existant_n_est_pas_un_conflit() {
    let base = vec![Item {
        updated_at: 1_000,
        ..dossier("f1", "Archives", None)
    }];
    let fichier = vec![
        Item {
            updated_at: 1_000,
            ..dossier("F", "Archives", None)
        },
        note("N", "Tout neuf", Some("F"), 2_000, ""),
    ];
    let r = plus_recente(&fichier, &base);
    assert_eq!(r.inseres.len(), 1);
    assert_eq!(r.inseres[0].parent_id.as_deref(), Some("f1"));
    assert_eq!((r.conflits, r.rejoints), (0, 1));
}

#[test]
fn une_sauvegarde_plus_recente_met_a_jour_sans_dupliquer() {
    let base = base_exemple();
    let plus_neuve: Vec<Item> = base
        .iter()
        .map(|i| {
            if i.id == "n3" {
                note("n3", "Idées", None, 99_000, "à jour")
            } else {
                i.clone()
            }
        })
        .collect();
    let texte = document_36note(&plus_neuve, &BTreeMap::new(), MAINTENANT).unwrap();
    let r = plus_recente(&analyser_36note(&texte, None).unwrap(), &base);
    assert!(r.inseres.is_empty());
    assert_eq!(r.remplaces.len(), 1);
    assert_eq!(r.remplaces["n3"].blocks[0].text, "à jour");
}

// ---------------------------------------------------------------- MergeAndSortTest

#[test]
fn une_note_plus_recente_remplace_celle_du_meme_chemin() {
    let existants = vec![
        dossier("f1", "Travail", None),
        note("n1", "Réunion", Some("f1"), 1_000, "ancienne version"),
    ];
    let importes = vec![
        dossier("F", "Travail", None),
        note("N", "Réunion", Some("F"), 5_000, "nouvelle version"),
    ];
    let r = plus_recente(&importes, &existants);
    assert!(r.inseres.is_empty());
    assert_eq!(r.remplaces.len(), 1);
    assert_eq!(r.remplaces["n1"].blocks[0].text, "nouvelle version");
    assert_eq!(r.remplaces["n1"].parent_id.as_deref(), Some("f1"));
}

#[test]
fn le_chemin_complet_distingue_deux_notes_de_meme_nom() {
    let existants = vec![
        dossier("f1", "Travail", None),
        dossier("f2", "Perso", None),
        note("n1", "Budget", Some("f1"), 1_000, "budget travail"),
    ];
    let importes = vec![
        dossier("F", "Perso", None),
        note("N", "Budget", Some("F"), 500, "budget perso"),
    ];
    let r = plus_recente(&importes, &existants);
    assert_eq!(r.inseres.len(), 1);
    assert_eq!(r.inseres[0].parent_id.as_deref(), Some("f2"));
    assert_eq!(r.inseres[0].blocks[0].text, "budget perso");
}

#[test]
fn les_dossiers_de_meme_chemin_fusionnent() {
    let existants = vec![
        dossier("f1", "Recettes", None),
        note("n1", "Tarte", Some("f1"), 1_000, ""),
    ];
    let importes = vec![
        dossier("F", "recettes (importé)", None),
        note("N2", "Gâteau", Some("F"), 3_000, ""),
    ];
    let r = plus_recente(&importes, &existants);
    assert_eq!(r.inseres.len(), 1);
    assert_eq!(r.inseres[0].title, "Gâteau");
    assert_eq!(r.inseres[0].parent_id.as_deref(), Some("f1"));
}

#[test]
fn un_element_protege_n_est_jamais_ecrase() {
    let existants = vec![Item {
        lock: Some(verrou_factice("c2Vs")),
        lock_owner_id: Some("n1".into()),
        ..note("n1", "Secret", None, 1_000, "")
    }];
    let importes = vec![note("N", "Secret", None, 9_000, "remplaçant")];
    for strategie in Strategie::TOUTES {
        let r = fusion(&importes, &existants, None, None, strategie);
        assert!(r.remplaces.is_empty());
        assert_eq!(r.inseres.len(), 1);
        assert_eq!(
            r.inseres[0].title, "Secret (importé)",
            "copie à côté, jamais perdue"
        );
        assert_eq!(r.conflits, 0);
    }
}

/// Contenu protégé non interchangeable (autre mot de passe : autre sel) → copie « (importé) » ;
/// même sel et même jeton → la même note.
#[test]
fn contenu_protege_non_interchangeable_copie_importee() {
    let existants = vec![Item {
        lock: Some(verrou_factice("c2VsLWFwcGFyZWls")),
        lock_owner_id: Some("n1".into()),
        encrypted: Some("YXBwYXJlaWw=".into()),
        blocks: Vec::new(),
        ..note("n1", "Coffre", None, 1_000, "")
    }];
    let autre_mot_de_passe = vec![Item {
        lock: Some(verrou_factice("c2VsLWZpY2hpZXI=")),
        lock_owner_id: Some("N".into()),
        encrypted: Some("ZmljaGllcg==".into()),
        blocks: Vec::new(),
        ..note("N", "Coffre", None, 9_000, "")
    }];
    let r = plus_recente(&autre_mot_de_passe, &existants);
    assert!(r.remplaces.is_empty());
    assert_eq!(r.inseres.len(), 1);
    assert_eq!(r.inseres[0].title, "Coffre (importé)");
    assert_eq!(
        r.inseres[0].lock_owner_id.as_deref(),
        Some(r.inseres[0].id.as_str())
    );
    assert_eq!(r.inseres[0].encrypted.as_deref(), Some("ZmljaGllcg=="));

    let meme_mot_de_passe = vec![Item {
        lock: Some(verrou_factice("c2VsLWFwcGFyZWls")),
        ..autre_mot_de_passe[0].clone()
    }];
    let r = plus_recente(&meme_mot_de_passe, &existants);
    assert!(r.inseres.is_empty());
    assert_eq!(r.remplaces["n1"].encrypted.as_deref(), Some("ZmljaGllcg=="));
    assert_eq!(r.remplaces["n1"].lock_owner_id.as_deref(), Some("n1"));
}

#[test]
fn import_dans_un_dossier_de_destination() {
    let existants = vec![dossier("dest", "Archives", None)];
    let importes = vec![note("N", "Compte rendu", None, 1_000, "")];
    let r = fusion(&importes, &existants, Some("dest"), None, Strategie::PlusRecente);
    assert_eq!(r.inseres.len(), 1);
    assert_eq!(r.inseres[0].parent_id.as_deref(), Some("dest"));
}

#[test]
fn un_dossier_protege_importe_reste_dechiffrable() {
    let importes = vec![
        Item {
            lock: Some(verrou_factice("c2Vs")),
            lock_owner_id: Some("F".into()),
            ..dossier("F", "Privé", None)
        },
        Item {
            encrypted: Some("eA==".into()),
            lock_owner_id: Some("F".into()),
            blocks: Vec::new(),
            ..note("N", "Secret", Some("F"), 0, "")
        },
    ];
    let r = plus_recente(&importes, &[]);
    let coffre = r.inseres.iter().find(|i| i.est_dossier()).unwrap();
    let secret = r.inseres.iter().find(|i| i.est_note()).unwrap();
    assert_eq!(secret.lock_owner_id.as_deref(), Some(coffre.id.as_str()));
    assert_eq!(coffre.lock_owner_id.as_deref(), Some(coffre.id.as_str()));
    assert_eq!(secret.parent_id.as_deref(), Some(coffre.id.as_str()));
}

#[test]
fn deux_elements_de_meme_nom_dans_le_fichier_ne_se_perdent_pas() {
    let importes = vec![
        note("A", "Doublon", None, 1_000, "ancien"),
        note("B", "Doublon", None, 5_000, "récent"),
    ];
    let r = plus_recente(&importes, &[]);
    assert_eq!(textes(&r.inseres), ["ancien", "récent"]);
    assert!(r.remplaces.is_empty());
}

fn textes(items: &[Item]) -> Vec<&str> {
    let mut textes: Vec<&str> = items.iter().map(|i| i.blocks[0].text.as_str()).collect();
    textes.sort();
    textes
}

/// Deux notes « Sans titre » du même dossier : réimporter sa propre sauvegarde ne met jamais
/// l'une à la place de l'autre, identifiants gardés ou non.
#[test]
fn deux_notes_de_meme_titre_ne_se_remplacent_jamais() {
    let base = vec![
        note("A", "Sans titre", None, 2_000, "x"),
        note("B", "Sans titre", None, 1_000, "y"),
    ];
    let renumerotes = renumeroter(&base, None);
    for importes in [&base, &renumerotes] {
        for strategie in Strategie::TOUTES {
            let r = fusion(importes, &base, None, None, strategie);
            assert!(r.inseres.is_empty(), "{strategie:?} : {:?}", titres(&r.inseres));
            assert_eq!(textes(&appliquer(&base, &r)), ["x", "y"], "{strategie:?}");
        }
    }
}

/// Homonymes sans identifiant commun : reconnues à leur contenu, puis à leur date de création ;
/// celle que rien ne désigne est ajoutée.
#[test]
fn homonymes_reconnues_au_contenu_ou_a_la_creation_sinon_ajoutees() {
    let creee = |creation: i64, note: Item| Item {
        created_at: creation,
        ..note
    };
    let base = vec![
        creee(100, note("a", "Liste", None, 1_000, "pain")),
        creee(200, note("b", "Liste", None, 1_000, "clous")),
    ];
    let fichier = vec![
        creee(999, note("X", "Liste", None, 5_000, "clous")),
        creee(100, note("Y", "Liste", None, 5_000, "pain et beurre")),
        creee(300, note("Z", "Liste", None, 5_000, "timbres")),
    ];
    let r = fusion(&fichier, &base, None, None, Strategie::Remplacer);
    assert_eq!(r.remplaces["b"].blocks[0].text, "clous");
    assert_eq!(r.remplaces["a"].blocks[0].text, "pain et beurre");
    assert_eq!(textes(&r.inseres), ["timbres"]);

    // Une date inconnue (0) ne désigne personne.
    let base = vec![
        note("a", "Liste", None, 1_000, "pain"),
        note("b", "Liste", None, 1_000, "clous"),
    ];
    let r = fusion(
        &[note("X", "Liste", None, 5_000, "timbres")],
        &base,
        None,
        None,
        Strategie::Remplacer,
    );
    assert!(r.remplaces.is_empty());
    assert_eq!(textes(&r.inseres), ["timbres"]);
}

/// Une note renommée et rangée ailleurs depuis la sauvegarde est la même note : mise à jour à sa
/// place, sans copie à l'ancien endroit.
#[test]
fn une_note_deplacee_depuis_la_sauvegarde_est_reconnue_et_reste_a_sa_place() {
    let base = vec![
        dossier("f1", "Travail", None),
        note("n1", "Réunion de mars", Some("f1"), 1_000, "avant"),
    ];
    let fichier = vec![note("n1", "Réunion", None, 5_000, "après")];
    let r = plus_recente(&fichier, &base);
    assert!(r.inseres.is_empty());
    assert_eq!(r.remplaces["n1"].blocks[0].text, "après");
    assert_eq!(r.remplaces["n1"].parent_id.as_deref(), Some("f1"));
}

/// Un dossier renommé et déplacé depuis la sauvegarde est le même dossier : il garde le nom et la
/// place qu'il a ici, ses notes sont reconnues, et une note absente y revient.
#[test]
fn un_dossier_renomme_ou_deplace_est_reconnu_et_reste_a_sa_place() {
    let importes = [
        Item {
            updated_at: 9_000,
            color_index: 5,
            ..dossier("f1", "Travail", None)
        },
        dossier("f1b", "Archives", Some("f1")),
        note("n1", "Réunion", Some("f1"), 2_000, "ordre du jour"),
        note("n2", "Absente", Some("f1b"), 2_000, "à restituer"),
    ];
    let base = [
        dossier("ailleurs", "Projets", None),
        dossier("f1", "Boulot", Some("ailleurs")),
        dossier("f1b", "Vieilleries", None),
        note("n1", "Réunion", Some("f1"), 2_000, "ordre du jour"),
        // Un autre dossier porte aujourd'hui l'ancien nom, au même endroit.
        dossier("f9", "Travail", None),
    ];
    for strategie in Strategie::TOUTES {
        let resultat = fusion(&importes, &base, None, None, strategie);
        let fin = appliquer(&base, &resultat);
        assert_eq!(fin.len(), base.len() + 1, "{strategie:?} : {:?}", titres(&fin));
        let element = |id: &str| fin.iter().find(|i| i.id == id).unwrap();
        assert_eq!(element("f1").title, "Boulot");
        assert_eq!(element("f1").parent_id.as_deref(), Some("ailleurs"));
        assert_eq!(element("f1b").parent_id, None);
        let absente = fin.iter().find(|i| i.title == "Absente").unwrap();
        assert_eq!(absente.parent_id.as_deref(), Some("f1b"));
        let couleur = if strategie == Strategie::GarderLesMiennes {
            0
        } else {
            5
        };
        assert_eq!(element("f1").color_index, couleur);
    }
}

/// Dossier protégé renommé, même mot de passe : ses notes sont reconnues, pas doublées en
/// « (importé) ». Mot de passe changé depuis : le dossier du fichier entre à côté, avec les siennes.
#[test]
fn un_dossier_protege_renomme_garde_ses_notes_sans_les_doubler() {
    let mut base = base_exemple();
    let importes = base.clone();
    base.iter_mut().find(|i| i.id == "f2").unwrap().title = "Confidentiel".into();
    let resultat = plus_recente(&importes, &base);
    assert_eq!(resultat.nombre_de_changements(), 0, "{resultat:?}");

    let place = base.iter_mut().find(|i| i.id == "f2").unwrap();
    place.lock = Some(verrou_factice("YXV0cmU="));
    let resultat = plus_recente(&importes, &base);
    let mut entres = titres(&resultat.inseres);
    entres.sort();
    assert_eq!(entres, ["Codes (importé)", "Privé"]);
    let dossier = resultat.inseres.iter().find(|i| i.est_dossier()).unwrap();
    let codes = resultat.inseres.iter().find(|i| i.est_note()).unwrap();
    assert_eq!(codes.lock_owner_id.as_ref(), Some(&dossier.id));
    assert_eq!(codes.parent_id.as_ref(), Some(&dossier.id));
}

/// Ouvrir une vieille version ne la rend pas plus récente que celle modifiée depuis.
#[test]
fn la_plus_recente_est_la_derniere_modifiee_pas_la_derniere_ouverte() {
    let base = vec![Item {
        opened_at: 9_000,
        ..note("n1", "Journal", None, 1_000, "ancien")
    }];
    let r = plus_recente(&[note("n1", "Journal", None, 5_000, "à jour")], &base);
    assert_eq!(r.remplaces["n1"].blocks[0].text, "à jour");
    let base = vec![note("n1", "Journal", None, 5_000, "à jour")];
    let ouverte = Item {
        opened_at: 9_000,
        ..note("n1", "Journal", None, 1_000, "ancien")
    };
    assert!(plus_recente(&[ouverte], &base).remplaces.is_empty());
}

/// Ajoutée avec son échéance passée, une note temporaire serait effacée dans la minute.
#[test]
fn une_note_temporaire_echue_est_ajoutee_sans_echeance() {
    let echeant = |e| Item {
        expires_at: Some(e),
        ..note("N", "Code du portail", None, 1_000, "")
    };
    let r = plus_recente(&[echeant(MAINTENANT - 60_000)], &[]);
    assert_eq!(r.inseres[0].expires_at, None);
    let r = plus_recente(&[echeant(MAINTENANT + 60_000)], &[]);
    assert_eq!(r.inseres[0].expires_at, Some(MAINTENANT + 60_000));
}

#[test]
fn reimporter_le_meme_fichier_protege_ne_cree_pas_de_copies() {
    let importes = vec![Item {
        encrypted: Some("eA==".into()),
        lock: Some(verrou_factice("c2Vs")),
        lock_owner_id: Some("N".into()),
        blocks: Vec::new(),
        ..note("N", "Coffre", None, 0, "")
    }];
    let premier = plus_recente(&importes, &[]);
    assert!(plus_recente(&importes, &premier.inseres).inseres.is_empty());
    assert!(plus_recente(&importes, &premier.inseres).inseres.is_empty());
}

/// Un dossier protégé par son parent : les enfants suivent les parents (même donnés dans le
/// désordre), et le verrou de l'appareil est conservé.
#[test]
fn parents_avant_enfants_et_verrou_de_l_appareil_garde() {
    let mut verrou_appareil = verrou_factice("c2Vs");
    verrou_appareil.biometric = Some("ZW1wcmVpbnRl".into());
    verrou_appareil.auto_relock = true;
    let existants = vec![
        Item {
            lock: Some(verrou_appareil.clone()),
            lock_owner_id: Some("n1".into()),
            encrypted: Some("YW5jaWVu".into()),
            blocks: Vec::new(),
            ..note("n1", "Coffre", Some("f1"), 1_000, "")
        },
        dossier("f1", "Classeur", None),
    ];
    let importes = vec![
        Item {
            lock: Some(verrou_factice("c2Vs")),
            lock_owner_id: Some("N".into()),
            encrypted: Some("bm91dmVhdQ==".into()),
            blocks: Vec::new(),
            ..note("N", "Coffre", Some("F"), 9_000, "")
        },
        dossier("F", "Classeur", None),
    ];
    let r = plus_recente(&importes, &existants);
    assert!(r.inseres.is_empty(), "{:?}", titres(&r.inseres));
    let coffre = &r.remplaces["n1"];
    assert_eq!(coffre.encrypted.as_deref(), Some("bm91dmVhdQ=="));
    assert_eq!(
        coffre.lock.as_ref(),
        Some(&verrou_appareil),
        "biométrie et reverrouillage de l'appareil"
    );
    assert_eq!(coffre.parent_id.as_deref(), Some("f1"));
}

// ---------------------------------------------------------------- application (ImportFlowTest)

fn mot_de_passe() -> &'static (LockInfo, Cle) {
    static VERROU: OnceLock<(LockInfo, Cle)> = OnceLock::new();
    VERROU.get_or_init(|| creer_verrou("cheval-agrafe-pile").unwrap())
}

/// Base de `ImportFlowTest` : un dossier, deux notes dedans, une note à la racine.
fn magasin_exemple(dossier: &DossierTemporaire) -> Magasin {
    let (magasin, _) = Magasin::ouvrir(Emplacement::dans(dossier.chemin())).unwrap();
    magasin
        .modifier(|items| {
            items.extend([
                Item {
                    updated_at: 1_000,
                    ..dossier_("f1", "Travail")
                },
                note("n1", "Réunion", Some("f1"), 2_000, "ordre du jour"),
                note("n2", "Budget", Some("f1"), 3_000, "chiffres"),
                note("n3", "Idées", None, 4_000, "en vrac"),
            ]);
            Ok::<_, ErreurMagasin>(())
        })
        .unwrap();
    magasin
}

fn dossier_(id: &str, titre: &str) -> Item {
    dossier(id, titre, None)
}

fn titres_du(magasin: &Magasin) -> Vec<String> {
    titres(&magasin.lire().unwrap())
}

fn sauvegarde(magasin: &Magasin) -> String {
    exporter(magasin.emplacement().racine(), &magasin.lire().unwrap()).unwrap()
}

#[test]
fn reimporter_la_sauvegarde_complete_demande_puis_ne_duplique_rien() {
    let donnees = DossierTemporaire::nouveau();
    let magasin = magasin_exemple(&donnees);
    let trousseau = Trousseau::nouveau();
    let avant = titres_du(&magasin);
    let copie = sauvegarde(&magasin);
    let fichier_avant = std::fs::read(magasin.emplacement().donnees()).unwrap();

    let issue = importer_sauvegarde(&magasin, &trousseau, &copie, None, None).unwrap();
    assert!(
        matches!(
            issue,
            Issue::ChoixRequis {
                conflits: 3,
                nouveaux: 0,
                ..
            }
        ),
        "{issue:?}"
    );
    assert_eq!(
        std::fs::read(magasin.emplacement().donnees()).unwrap(),
        fichier_avant,
        "rien d'écrit tant que l'utilisateur n'a pas choisi"
    );

    for strategie in Strategie::TOUTES {
        for tour in 0..3 {
            let issue = importer_sauvegarde(&magasin, &trousseau, &copie, None, Some(strategie)).unwrap();
            let Issue::Appliquee { resultat, .. } = issue else {
                panic!("appliquée");
            };
            assert!(resultat.inseres.is_empty(), "{strategie:?}, tour {tour}");
            assert_eq!(titres_du(&magasin), avant, "{strategie:?}, tour {tour}");
        }
    }
}

#[test]
fn une_note_absente_est_restituee_en_une_transaction() {
    let donnees = DossierTemporaire::nouveau();
    let magasin = magasin_exemple(&donnees);
    let trousseau = Trousseau::nouveau();
    let copie = sauvegarde(&magasin);
    magasin
        .modifier(|items| {
            items.retain(|i| i.title != "Idées");
            Ok::<_, ErreurMagasin>(())
        })
        .unwrap();

    let issue =
        importer_sauvegarde(&magasin, &trousseau, &copie, None, Some(Strategie::PlusRecente)).unwrap();
    assert!(
        matches!(issue, Issue::Appliquee { changements: 1, .. }),
        "{issue:?}"
    );
    let items = magasin.lire().unwrap();
    assert_eq!(items.len(), 4);
    assert_eq!(items.iter().filter(|i| i.title == "Idées").count(), 1);
    // Rien à changer : aucun fichier réécrit.
    let fichier = std::fs::read(magasin.emplacement().donnees()).unwrap();
    let issue =
        importer_sauvegarde(&magasin, &trousseau, &copie, None, Some(Strategie::PlusRecente)).unwrap();
    assert!(matches!(issue, Issue::Appliquee { changements: 0, .. }));
    assert_eq!(std::fs::read(magasin.emplacement().donnees()).unwrap(), fichier);
}

/// Restaurer sur une base vide garde les identifiants : sinon la synchronisation suivante
/// prendrait toutes les notes pour des nouvelles et les doublerait des deux côtés. L'avis de
/// suppression d'une note revenue tombe.
#[test]
fn restaurer_garde_les_identifiants_libres() {
    let (dossier_id, note_id, prise) = (nouvel_id(), nouvel_id(), nouvel_id());
    let fichier = document_36note(
        &[
            dossier(&dossier_id, "Travail", None),
            note(&note_id, "Réunion", Some(&dossier_id), 1_000, "ordre du jour"),
            note("pas-un-uuid", "Idées", None, 1_000, "en vrac"),
            // Identifiant déjà pris ici par un dossier.
            note(&prise, "Budget", None, 1_000, "chiffres"),
        ],
        &BTreeMap::new(),
        MAINTENANT,
    )
    .unwrap();
    let donnees = DossierTemporaire::nouveau();
    let (magasin, _) = Magasin::ouvrir(Emplacement::dans(donnees.chemin())).unwrap();
    magasin
        .modifier(|items| {
            items.push(dossier(&prise, "Autre", None));
            crate::suppressions::noter_sous_verrou(
                magasin.emplacement(),
                [&note_id, &"ailleurs".to_owned()],
                crate::suppressions::ORIGINE_PC,
                MAINTENANT,
            )
        })
        .unwrap();

    importer_sauvegarde(&magasin, &Trousseau::nouveau(), &fichier, None, None).unwrap();
    let items = magasin.lire().unwrap();
    let id_de = |titre: &str| items.iter().find(|i| i.title == titre).unwrap().id.clone();
    assert_eq!(id_de("Travail"), dossier_id);
    assert_eq!(id_de("Réunion"), note_id);
    assert!(uuid::Uuid::try_parse(&id_de("Idées")).is_ok());
    assert!(uuid::Uuid::try_parse(&id_de("Budget")).is_ok() && id_de("Budget") != prise);
    let reunion = items.iter().find(|i| i.title == "Réunion").unwrap();
    assert_eq!(reunion.parent_id.as_deref(), Some(dossier_id.as_str()));
    let avis = crate::suppressions::lire(&magasin).unwrap();
    assert_eq!(
        avis.iter().map(|a| a.id.as_str()).collect::<Vec<_>>(),
        ["ailleurs"]
    );
}

/// Un identifiant en double dans le fichier (fichier retouché) ne fait perdre aucune note.
#[test]
fn identifiant_en_double_dans_le_fichier() {
    let id = nouvel_id();
    let fichier = document_36note(
        &[
            note(&id, "Une", None, 1_000, "a"),
            note(&id, "Deux", None, 1_000, "b"),
        ],
        &BTreeMap::new(),
        MAINTENANT,
    )
    .unwrap();
    let donnees = DossierTemporaire::nouveau();
    let (magasin, _) = Magasin::ouvrir(Emplacement::dans(donnees.chemin())).unwrap();
    importer_sauvegarde(&magasin, &Trousseau::nouveau(), &fichier, None, None).unwrap();
    assert_eq!(titres_du(&magasin), ["Deux", "Une"]);
}

#[test]
fn importer_une_sauvegarde_depuis_un_dossier_ne_duplique_pas() {
    let donnees = DossierTemporaire::nouveau();
    let magasin = magasin_exemple(&donnees);
    let trousseau = Trousseau::nouveau();
    let avant = titres_du(&magasin);
    let copie = sauvegarde(&magasin);
    importer_sauvegarde(
        &magasin,
        &trousseau,
        &copie,
        Some("f1"),
        Some(Strategie::PlusRecente),
    )
    .unwrap();
    assert_eq!(titres_du(&magasin), avant);
}

#[test]
fn une_note_partagee_seule_rejoint_le_dossier_ouvert() {
    let donnees = DossierTemporaire::nouveau();
    let magasin = magasin_exemple(&donnees);
    let trousseau = Trousseau::nouveau();
    let items = magasin.lire().unwrap();
    let reunion = items.iter().find(|i| i.title == "Réunion").unwrap();
    let partage = exporter(magasin.emplacement().racine(), &sous_arbre(reunion, &items)).unwrap();

    importer_sauvegarde(
        &magasin,
        &trousseau,
        &partage,
        Some("f1"),
        Some(Strategie::PlusRecente),
    )
    .unwrap();
    let items = magasin.lire().unwrap();
    let reunions: Vec<&Item> = items.iter().filter(|i| i.title == "Réunion").collect();
    assert_eq!(reunions.len(), 1, "sans copie à la racine");
    assert_eq!(reunions[0].parent_id.as_deref(), Some("f1"));
}

/// Une note importée dans un coffre ouvert y est chiffrée ; coffre fermé → refus ; une
/// sauvegarde complète lancée depuis un coffre → refus.
#[test]
fn import_dans_un_dossier_protege() {
    let donnees = DossierTemporaire::nouveau();
    let magasin = magasin_exemple(&donnees);
    let trousseau = Trousseau::nouveau();
    let (verrou, _) = mot_de_passe();
    let coffre = Item {
        lock: Some(verrou.clone()),
        lock_owner_id: Some("coffre".into()),
        ..dossier("coffre", "Coffre", None)
    };
    magasin
        .modifier(|items| {
            items.push(coffre.clone());
            Ok::<_, ErreurMagasin>(())
        })
        .unwrap();
    let une_note = document_36note(
        &[note("N", "Codes", None, 1_000, "1234")],
        &BTreeMap::new(),
        MAINTENANT,
    )
    .unwrap();

    assert!(matches!(
        importer_sauvegarde(&magasin, &trousseau, &une_note, Some("coffre"), None),
        Err(ErreurImport::DossierVerrouille)
    ));
    let copie = sauvegarde(&magasin);
    assert!(matches!(
        importer_sauvegarde(&magasin, &trousseau, &copie, Some("coffre"), None),
        Err(ErreurImport::SauvegardeDansDossierProtege)
    ));

    trousseau
        .deverrouiller(&coffre, Zeroizing::new("cheval-agrafe-pile".to_owned()))
        .unwrap();
    for _ in 0..3 {
        importer_sauvegarde(
            &magasin,
            &trousseau,
            &une_note,
            Some("coffre"),
            Some(Strategie::PlusRecente),
        )
        .unwrap();
    }
    let items = magasin.lire().unwrap();
    let codes: Vec<&Item> = items.iter().filter(|i| i.title == "Codes").collect();
    assert_eq!(codes.len(), 1, "adoptée par le coffre, jamais dupliquée");
    assert!(codes[0].blocks.is_empty(), "rien en clair dans le fichier");
    assert_eq!(codes[0].lock_owner_id.as_deref(), Some("coffre"));
    let blocs = trousseau.blocs_de(codes[0]).unwrap();
    assert_eq!(blocs[0].text, "1234");
}

/// Les images de la sauvegarde sont posées, et lisibles par la note fusionnée.
#[test]
fn les_images_suivent_la_sauvegarde() {
    let source = DossierTemporaire::nouveau();
    let racine = source.chemin();
    let png = crate::chiffrement::vecteurs::octets(
        &crate::chiffrement::vecteurs::lire("android", "image.json"),
        "png",
    );
    let image = images::enregistrer_octets(racine, &png, "image/png", 2, 2).unwrap();
    let mut avec_image = note("N", "Photo", None, 1_000, "");
    avec_image.blocks.push(Block {
        genre: crate::modele::BlockType::Image,
        image: Some(image.clone()),
        ..Block::default()
    });
    avec_image.image_ids = vec![image.id.clone()];
    let copie = exporter(racine, &[avec_image]).unwrap();

    let donnees = DossierTemporaire::nouveau();
    let magasin = magasin_exemple(&donnees);
    let issue = importer_sauvegarde(&magasin, &Trousseau::nouveau(), &copie, None, None).unwrap();
    let Issue::Appliquee {
        images: bilan,
        changements: 1,
        ..
    } = issue
    else {
        panic!("{issue:?}");
    };
    assert_eq!(bilan.posees, 1);
    let items = magasin.lire().unwrap();
    let photo = items.iter().find(|i| i.title == "Photo").unwrap();
    let reference = photo.blocks[1].image.as_ref().unwrap();
    assert_eq!(
        images::lire(magasin.emplacement().racine(), reference).unwrap(),
        png
    );
}

// ---------------------------------------------------------------- règle des coffres (D-028)

/// Magasin d'exemple plus un coffre fermé « Coffre » (mot de passe de [`mot_de_passe`]) qui
/// contient la note chiffrée « Codes ».
fn magasin_avec_coffre(dossier: &DossierTemporaire) -> (Magasin, Item) {
    let magasin = magasin_exemple(dossier);
    let (verrou, cle) = mot_de_passe();
    let coffre = Item {
        lock: Some(verrou.clone()),
        lock_owner_id: Some("coffre".into()),
        updated_at: 1_000,
        ..dossier_("coffre", "Coffre")
    };
    let claire = note("codes", "Codes", Some("coffre"), 1_000, "1234");
    let codes = Item {
        encrypted: Some(encoder_blocs(cle, &claire.blocks).unwrap()),
        blocks: Vec::new(),
        lock_owner_id: Some("coffre".into()),
        ..claire
    };
    magasin
        .modifier(|items| {
            items.extend([coffre.clone(), codes]);
            Ok::<_, ErreurMagasin>(())
        })
        .unwrap();
    (magasin, coffre)
}

/// Ancienne sauvegarde du même coffre (même chemin, même `LockInfo`) contenant `contenu`.
fn sauvegarde_du_coffre(coffre: &Item, contenu: Vec<Item>) -> String {
    let mut items = vec![Item {
        id: "v".into(),
        lock_owner_id: Some("v".into()),
        ..coffre.clone()
    }];
    items.extend(contenu);
    document_36note(&items, &BTreeMap::new(), MAINTENANT).unwrap()
}

fn ouvrir_coffre(trousseau: &Trousseau, coffre: &Item) {
    trousseau
        .deverrouiller(coffre, Zeroizing::new("cheval-agrafe-pile".to_owned()))
        .unwrap();
}

/// Le scénario de la revue : une note en clair rejoint un coffre par le chemin de son dossier.
/// Coffre fermé → tout l'import est refusé, rien d'écrit ; coffre ouvert → elle y est chiffrée.
#[test]
fn note_en_clair_rejoignant_un_coffre() {
    let donnees = DossierTemporaire::nouveau();
    let (magasin, coffre) = magasin_avec_coffre(&donnees);
    let fichier = sauvegarde_du_coffre(
        &coffre,
        vec![
            note("n", "Intruse", Some("v"), 9_000, "en clair"),
            note("autre", "Ailleurs", None, 9_000, "sans rapport"),
        ],
    );
    let trousseau = Trousseau::nouveau();
    let avant = std::fs::read(magasin.emplacement().donnees()).unwrap();

    let refus = importer_sauvegarde(&magasin, &trousseau, &fichier, None, Some(Strategie::PlusRecente));
    assert!(
        matches!(
            &refus,
            Err(ErreurImport::Coffre(ErreurCoffre::CoffreFerme { porteur, .. })) if porteur == "coffre"
        ),
        "{refus:?}"
    );
    assert_eq!(
        std::fs::read(magasin.emplacement().donnees()).unwrap(),
        avant,
        "toute l'opération refusée, la note sans rapport comprise"
    );

    ouvrir_coffre(&trousseau, &coffre);
    importer_sauvegarde(&magasin, &trousseau, &fichier, None, Some(Strategie::PlusRecente)).unwrap();
    let items = magasin.lire().unwrap();
    let intruse = items.iter().find(|i| i.title == "Intruse").unwrap();
    assert_eq!(intruse.parent_id.as_deref(), Some("coffre"));
    assert_eq!(intruse.lock_owner_id.as_deref(), Some("coffre"));
    assert!(
        intruse.blocks.is_empty() && intruse.encrypted.is_some(),
        "rien en clair dans le fichier"
    );
    assert_eq!(trousseau.blocs_de(intruse).unwrap()[0].text, "en clair");
    assert!(items.iter().any(|i| i.title == "Ailleurs"));
}

/// Une note du coffre remplacée par sa version en clair d'une sauvegarde : refus coffre fermé,
/// rechiffrée coffre ouvert.
#[test]
fn note_remplacee_en_clair_dans_un_coffre() {
    let donnees = DossierTemporaire::nouveau();
    let (magasin, coffre) = magasin_avec_coffre(&donnees);
    let fuite = Item {
        lock_owner_id: Some("v".into()),
        ..note("x", "Codes", Some("v"), 9_000, "5678")
    };
    let fichier = sauvegarde_du_coffre(&coffre, vec![fuite]);
    let trousseau = Trousseau::nouveau();
    let avant = std::fs::read(magasin.emplacement().donnees()).unwrap();

    assert!(matches!(
        importer_sauvegarde(&magasin, &trousseau, &fichier, None, Some(Strategie::Remplacer)),
        Err(ErreurImport::Coffre(ErreurCoffre::CoffreFerme { .. }))
    ));
    assert_eq!(std::fs::read(magasin.emplacement().donnees()).unwrap(), avant);

    ouvrir_coffre(&trousseau, &coffre);
    let issue =
        importer_sauvegarde(&magasin, &trousseau, &fichier, None, Some(Strategie::Remplacer)).unwrap();
    let Issue::Appliquee { resultat, .. } = issue else {
        panic!("{issue:?}");
    };
    assert!(
        resultat.remplaces["codes"].blocks.is_empty(),
        "le résultat rendu est celui qui est écrit"
    );
    let items = magasin.lire().unwrap();
    let codes: Vec<&Item> = items.iter().filter(|i| i.title == "Codes").collect();
    assert_eq!(codes.len(), 1, "remplacée, pas dupliquée");
    assert!(codes[0].blocks.is_empty());
    assert_eq!(codes[0].lock_owner_id.as_deref(), Some("coffre"));
    assert_eq!(trousseau.blocs_de(codes[0]).unwrap()[0].text, "5678");
}

/// Le coffre de la sauvegarde a un autre mot de passe : il entre à côté, « (importé) », avec
/// ses notes chiffrées pour lui ; le coffre en place garde son verrou et ses notes. Une note en
/// clair sous ce verrou inconnu fait refuser l'import.
#[test]
fn coffre_au_mot_de_passe_change() {
    let donnees = DossierTemporaire::nouveau();
    let (magasin, coffre) = magasin_avec_coffre(&donnees);
    let cle_autre = Cle::aleatoire();
    let autre_verrou = LockInfo {
        salt: "YXV0cmU=".into(),
        check: crate::chiffrement::chiffrer_texte(&cle_autre, crate::chiffrement::JETON_CONTROLE).unwrap(),
        ..mot_de_passe().0.clone()
    };
    let coffre_change = Item {
        lock: Some(autre_verrou),
        ..coffre.clone()
    };
    let claire = note("x", "Codes", Some("v"), 9_000, "neuf");
    let chiffree = Item {
        encrypted: Some(encoder_blocs(&cle_autre, &claire.blocks).unwrap()),
        blocks: Vec::new(),
        lock_owner_id: Some("v".into()),
        ..claire.clone()
    };
    let avant = magasin.lire().unwrap();

    let en_clair = sauvegarde_du_coffre(
        &coffre_change,
        vec![Item {
            lock_owner_id: Some("v".into()),
            ..claire
        }],
    );
    assert!(matches!(
        importer_sauvegarde(
            &magasin,
            &Trousseau::nouveau(),
            &en_clair,
            None,
            Some(Strategie::Remplacer)
        ),
        Err(ErreurImport::Coffre(ErreurCoffre::CoffreFerme { .. }))
    ));

    let fichier = sauvegarde_du_coffre(&coffre_change, vec![chiffree]);
    importer_sauvegarde(
        &magasin,
        &Trousseau::nouveau(),
        &fichier,
        None,
        Some(Strategie::Remplacer),
    )
    .unwrap();
    let items = magasin.lire().unwrap();
    for id in ["coffre", "codes"] {
        assert_eq!(
            items.iter().find(|i| i.id == id),
            avant.iter().find(|i| i.id == id),
            "{id} intact"
        );
    }
    let copie = items.iter().find(|i| i.title == "Coffre (importé)").unwrap();
    assert_eq!(copie.lock.as_ref().unwrap().salt, "YXV0cmU=");
    let dedans: Vec<&Item> = items
        .iter()
        .filter(|i| i.parent_id.as_deref() == Some(&copie.id))
        .collect();
    assert_eq!(dedans.len(), 1);
    assert_eq!(dedans[0].lock_owner_id.as_deref(), Some(copie.id.as_str()));
    assert!(dedans[0].blocks.is_empty());
}

/// Aucune image ne reste sans note : rien n'est posé tant que l'utilisateur n'a pas choisi, ni
/// quand l'import est refusé.
#[test]
fn images_posees_seulement_si_l_import_est_admis() {
    let source = DossierTemporaire::nouveau();
    let png = crate::chiffrement::vecteurs::octets(
        &crate::chiffrement::vecteurs::lire("android", "image.json"),
        "png",
    );
    let image = images::enregistrer_octets(source.chemin(), &png, "image/png", 2, 2).unwrap();
    let photo = |parent: Option<&str>| {
        let mut photo = note("p", "Photo", parent, 9_000, "");
        photo.blocks.push(Block {
            genre: crate::modele::BlockType::Image,
            image: Some(image.clone()),
            ..Block::default()
        });
        photo.image_ids = vec![image.id.clone()];
        photo
    };

    let donnees = DossierTemporaire::nouveau();
    let (magasin, coffre) = magasin_avec_coffre(&donnees);
    let racine = magasin.emplacement().racine();
    let fichier_image = images::fichier(racine, &image.id).unwrap();

    // Choix requis : la sauvegarde complète, plus la photo.
    let mut complete = magasin.lire().unwrap().to_vec();
    complete.push(photo(None));
    let fichier = exporter(source.chemin(), &complete).unwrap();
    let issue = importer_sauvegarde(&magasin, &Trousseau::nouveau(), &fichier, None, None).unwrap();
    assert!(matches!(issue, Issue::ChoixRequis { .. }), "{issue:?}");
    assert!(!fichier_image.exists(), "rien de posé avant le choix");

    // Refus : la photo en clair entrerait dans le coffre fermé.
    let mut dans_le_coffre = vec![Item {
        id: "v".into(),
        lock_owner_id: Some("v".into()),
        ..coffre.clone()
    }];
    dans_le_coffre.push(photo(Some("v")));
    let fichier = exporter(source.chemin(), &dans_le_coffre).unwrap();
    assert!(
        importer_sauvegarde(
            &magasin,
            &Trousseau::nouveau(),
            &fichier,
            None,
            Some(Strategie::PlusRecente)
        )
        .is_err()
    );
    assert!(!fichier_image.exists(), "rien de posé quand l'import est refusé");

    // Admis : posée.
    let fichier = exporter(source.chemin(), &[photo(None)]).unwrap();
    let issue = importer_sauvegarde(&magasin, &Trousseau::nouveau(), &fichier, None, None).unwrap();
    assert!(
        matches!(issue, Issue::Appliquee { ref images, .. } if images.posees == 1),
        "{issue:?}"
    );
    assert!(fichier_image.exists());
}
