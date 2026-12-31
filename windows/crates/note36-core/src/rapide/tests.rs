use std::sync::{Arc, Barrier};

use super::*;
use crate::essais::DossierTemporaire;
use crate::magasin::{Emplacement, ErreurMagasin, Magasin};
use crate::trousseau::Trousseau;

struct Banc {
    _dossier: DossierTemporaire,
    magasin: Magasin,
    trousseau: Trousseau,
}

impl Banc {
    fn nouveau() -> Self {
        let dossier = DossierTemporaire::nouveau();
        let (magasin, _) = Magasin::ouvrir(Emplacement::dans(dossier.chemin())).unwrap();
        Self {
            _dossier: dossier,
            magasin,
            trousseau: Trousseau::nouveau(),
        }
    }

    fn ops(&self) -> Operations<'_> {
        Operations::new(&self.magasin, &self.trousseau)
    }

    fn config(&self) -> Config {
        self.magasin.lire_fichier::<Config>().unwrap().valeur
    }

    fn item(&self, id: &str) -> Item {
        self.magasin
            .lire()
            .unwrap()
            .iter()
            .find(|i| i.id == id)
            .unwrap()
            .clone()
    }

    fn dossiers(&self) -> Vec<Item> {
        self.magasin
            .lire()
            .unwrap()
            .iter()
            .filter(|i| i.est_dossier())
            .cloned()
            .collect()
    }
}

fn texte(blocs: &[Block]) -> Vec<&str> {
    blocs.iter().map(|b| b.text.as_str()).collect()
}

#[test]
fn titre_premiere_ligne() {
    assert_eq!(
        titre_depuis_texte("  Courses du samedi  \nlait\npain"),
        "Courses du samedi"
    );
    assert_eq!(titre_depuis_texte("Ligne\r\nsuite"), "Ligne");
    assert_eq!(titre_depuis_texte(""), "");
    assert_eq!(titre_depuis_texte("\nseconde ligne"), "");
    let long = "é".repeat(300);
    assert_eq!(titre_depuis_texte(&long).chars().count(), 200);
    // Un émoji compte deux unités UTF-16 et n'est jamais coupé.
    let emojis = "😀".repeat(150);
    assert_eq!(titre_depuis_texte(&emojis).chars().count(), 100);
}

#[test]
fn titre_depuis_les_blocs() {
    assert_eq!(titre_depuis_blocs(&blocs_depuis_texte("Idée\nreste")), "Idée");
    assert_eq!(titre_depuis_blocs(&[]), "");
    let image = Block {
        genre: BlockType::Image,
        text: "légende".into(),
        ..Block::default()
    };
    assert_eq!(titre_depuis_blocs(&[image]), "");
}

#[test]
fn dossier_cree_puis_retrouve_par_son_id() {
    let banc = Banc::nouveau();
    let id = banc.ops().dossier_rapide().unwrap();
    let dossier = banc.item(&id);
    assert!(dossier.est_dossier());
    assert_eq!(dossier.parent_id, None);
    assert_eq!(dossier.title, "Notes rapides");
    assert_eq!(banc.config().dossier_rapide_id.as_deref(), Some(id.as_str()));
    assert_eq!(banc.ops().dossier_rapide().unwrap(), id);
    assert_eq!(banc.dossiers().len(), 1);
}

#[test]
fn dossier_retrouve_par_son_nom_casse_ignoree() {
    let banc = Banc::nouveau();
    // Venu du téléphone : un dossier racine « NOTES RAPIDES », aucun id mémorisé.
    let existant = banc.ops().creer_dossier(None, "NOTES rapides", 0).unwrap();
    // Un sous-dossier du même nom n'est pas pris.
    let autre = banc.ops().creer_dossier(None, "Archives", 0).unwrap();
    banc.ops()
        .creer_dossier(Some(&autre), "Notes rapides", 0)
        .unwrap();
    assert_eq!(banc.ops().dossier_rapide().unwrap(), existant);
    assert_eq!(
        banc.config().dossier_rapide_id.as_deref(),
        Some(existant.as_str())
    );
}

#[test]
fn id_memorise_disparu_dossier_recree() {
    let banc = Banc::nouveau();
    banc.magasin
        .modifier_fichier(|c: &mut Config| {
            c.dossier_rapide_id = Some("disparu".into());
            c.nom_dossier_rapide = "Brouillons".into();
            Ok::<_, ErreurMagasin>(())
        })
        .unwrap();
    let id = banc.ops().dossier_rapide().unwrap();
    assert_ne!(id, "disparu");
    assert_eq!(banc.item(&id).title, "Brouillons");
    assert_eq!(banc.config().dossier_rapide_id.as_deref(), Some(id.as_str()));
}

/// Ouvre un magasin qui attend le verrou 60 s ; l'ouverture elle-même (attente de 5 s) est
/// réessayée sur `Occupe` dans la même borne (FR-110).
fn ouvrir_patient(chemin: &std::path::Path) -> Magasin {
    let patience = std::time::Duration::from_secs(60);
    let debut = std::time::Instant::now();
    loop {
        match Magasin::ouvrir(Emplacement::dans(chemin)) {
            Ok((magasin, _)) => return magasin.avec_attente_verrou(patience),
            Err(ErreurMagasin::Occupe { .. }) if debut.elapsed() < patience => {}
            Err(e) => panic!("{e}"),
        }
    }
}

#[test]
fn deux_processus_un_seul_dossier() {
    let dossier = DossierTemporaire::nouveau();
    let chemin = dossier.chemin().to_owned();
    let depart = Arc::new(Barrier::new(4));
    let fils: Vec<_> = (0..4)
        .map(|_| {
            let chemin = chemin.clone();
            let depart = Arc::clone(&depart);
            std::thread::spawn(move || {
                // Un magasin par fil : comme deux processus, seul le verrou de fichier les
                // départage. Attente du verrou large : sous charge, 5 s peuvent passer sans
                // aucun blocage réel (FR-110) ; un seul dossier créé reste prouvé.
                let magasin = ouvrir_patient(&chemin);
                let trousseau = Trousseau::nouveau();
                depart.wait();
                Operations::new(&magasin, &trousseau).dossier_rapide().unwrap()
            })
        })
        .collect();
    let ids: Vec<String> = fils.into_iter().map(|f| f.join().unwrap()).collect();
    assert!(ids.windows(2).all(|p| p[0] == p[1]), "{ids:?}");
    let (magasin, _) = Magasin::ouvrir(Emplacement::dans(&chemin)).unwrap();
    assert_eq!(
        magasin.lire().unwrap().iter().filter(|i| i.est_dossier()).count(),
        1
    );
}

#[test]
fn renommer_le_dossier() {
    let banc = Banc::nouveau();
    let id = banc.ops().dossier_rapide().unwrap();
    banc.ops().renommer_dossier_rapide("  Pense-bêtes ").unwrap();
    assert_eq!(banc.item(&id).title, "Pense-bêtes");
    assert_eq!(banc.config().nom_dossier_rapide, "Pense-bêtes");
    assert!(matches!(
        banc.ops().renommer_dossier_rapide(" \t "),
        Err(ErreurOperation::NomVide)
    ));
    assert_eq!(banc.item(&id).title, "Pense-bêtes");
    // Toujours le même dossier, retrouvé par son id.
    assert_eq!(banc.ops().dossier_rapide().unwrap(), id);
}

#[test]
fn creer_et_lister_les_notes_rapides() {
    let banc = Banc::nouveau();
    let premiere = banc.ops().creer_note_rapide("Première\nsuite").unwrap();
    let seconde = banc.ops().creer_note_rapide("Seconde").unwrap();
    let dossier = banc.ops().dossier_rapide().unwrap();
    // Un sous-dossier et une note ailleurs ne sont pas listés.
    let sous = banc.ops().creer_dossier(Some(&dossier), "Rangement", 0).unwrap();
    banc.ops()
        .creer_note(Some(&sous), "Dans le sous-dossier", 0, Vec::new())
        .unwrap();
    banc.ops().creer_note(None, "À la racine", 0, Vec::new()).unwrap();

    let note = banc.item(&premiere);
    assert_eq!(note.parent_id.as_deref(), Some(dossier.as_str()));
    assert_eq!(note.title, "Première");
    assert_eq!(
        texte(&note.blocks),
        ["suite"],
        "le titre n'est pas répété (D-001)"
    );

    // La plus récemment modifiée d'abord.
    banc.ops()
        .ecrire_note_rapide(&premiere, blocs_depuis_texte("Première, revue"))
        .unwrap();
    let liste: Vec<String> = banc
        .ops()
        .notes_rapides()
        .unwrap()
        .into_iter()
        .map(|n| n.id)
        .collect();
    assert_eq!(liste, [premiere.clone(), seconde]);
    assert_eq!(banc.item(&premiere).title, "Première, revue");
}

#[test]
fn le_titre_suit_la_premiere_ligne_a_chaque_enregistrement() {
    let banc = Banc::nouveau();
    let id = banc.ops().creer_note_rapide("").unwrap();
    assert_eq!(
        banc.item(&id).title,
        "",
        "pas de « Nouvelle note » pour une note rapide"
    );
    banc.ops()
        .ecrire_note_rapide(&id, blocs_depuis_texte("Titre\ncorps"))
        .unwrap();
    let note = banc.item(&id);
    assert_eq!(note.title, "Titre");
    assert_eq!(
        texte(&note.blocks),
        ["corps"],
        "le corps commence à la deuxième ligne (D-001)"
    );
    banc.ops()
        .ecrire_note_rapide(&id, blocs_depuis_texte(""))
        .unwrap();
    let note = banc.item(&id);
    assert_eq!(note.title, "");
    assert!(note.blocks.is_empty());
}

// --- D-001 / D-029 : titre et corps séparés ---

fn portion(start: i32, end: i32) -> crate::modele::StyleSpan {
    crate::modele::StyleSpan {
        bold: true,
        ..crate::modele::StyleSpan::nouvelle(start, end)
    }
}

#[test]
fn aller_retour_titre_et_corps() {
    let corps = vec![
        Block {
            text: "lait\npain".into(),
            spans: vec![portion(5, 9)],
            ..Block::default()
        },
        Block {
            genre: BlockType::Bullet,
            text: "œufs\nbeurre".into(),
            ..Block::default()
        },
    ];
    let affiches = blocs_affiches("Courses", corps.clone());
    assert_eq!(affiches.len(), 3);
    assert_eq!(affiches[0].text, "Courses");
    assert!(affiches[0].spans.is_empty());
    assert_eq!(separer_titre(affiches), ("Courses".to_owned(), corps));
    // Titre vide, corps vide.
    assert_eq!(
        separer_titre(blocs_affiches("", Vec::new())),
        (String::new(), Vec::new())
    );
    assert_eq!(separer_titre(Vec::new()), (String::new(), Vec::new()));
}

#[test]
fn premiere_ligne_d_un_paragraphe_de_plusieurs_lignes() {
    // L'éditeur a ajouté des lignes au paragraphe du titre : elles vont au corps, avec leurs
    // portions recalées (UTF-16 : l'émoji compte deux unités).
    let premier = Block {
        text: "Titre 😀\nsuite en gras\nfin".into(),
        spans: vec![portion(0, 5), portion(9, 14)],
        alignement: Some("CENTER".into()),
        ..Block::default()
    };
    let id = premier.id.clone();
    let apres = Block {
        text: "autre".into(),
        ..Block::default()
    };
    let (titre, corps) = separer_titre(vec![premier, apres.clone()]);
    assert_eq!(titre, "Titre 😀");
    assert_eq!(corps.len(), 2);
    assert_eq!(corps[0].text, "suite en gras\nfin");
    assert_eq!(corps[0].id, id);
    assert_eq!(corps[0].alignement.as_deref(), Some("CENTER"));
    assert_eq!(
        corps[0].spans,
        vec![portion(0, 5)],
        "la portion du titre n'est pas gardée"
    );
    assert_eq!(corps[1], apres);
}

#[test]
fn bloc_de_code_en_premiere_ligne_reste_du_code() {
    let code = Block {
        text: "titre\nlet a = 1;\nlet b = 2;".into(),
        style: Some(crate::modele::STYLE_CODE.to_owned()),
        ..Block::default()
    };
    let (titre, corps) = separer_titre(vec![code]);
    assert_eq!(titre, "titre");
    assert_eq!(texte(&corps), ["let a = 1;\nlet b = 2;"]);
    assert_eq!(corps[0].style.as_deref(), Some(crate::modele::STYLE_CODE));
}

#[test]
fn liste_ou_tableau_en_premiere_ligne() {
    let puces = Block {
        genre: BlockType::Bullet,
        text: "un\ndeux".into(),
        ..Block::default()
    };
    let (titre, corps) = separer_titre(vec![puces]);
    assert_eq!(titre, "un");
    assert_eq!(corps[0].genre, BlockType::Bullet);
    assert_eq!(texte(&corps), ["deux"]);
    // Un tableau ne peut pas être un titre : titre vide, tout reste dans le corps.
    let tableau = Block {
        genre: BlockType::Table,
        ..Block::default()
    };
    let suite = blocs_depuis_texte("après");
    let mut blocs = vec![tableau];
    blocs.extend(suite);
    let (titre, corps) = separer_titre(blocs.clone());
    assert_eq!((titre.as_str(), corps), ("", blocs.clone()));
    // Après un tour par l'affichage, la note est stable.
    let (titre, corps) = separer_titre(blocs_affiches("", blocs.clone()));
    assert_eq!((titre.as_str(), corps), ("", blocs));
}

#[test]
fn titre_trop_long_rien_n_est_perdu() {
    let ligne = format!("{}{}", "a".repeat(200), " suite au-delà ");
    let (titre, corps) = separer_titre(blocs_depuis_texte(&format!("{ligne}\ncorps")));
    assert_eq!(titre, "a".repeat(200));
    assert_eq!(texte(&corps), ["suite au-delà", "corps"]);
    // Blancs de bord : retirés du titre comme partout (Android en fait autant).
    let (titre, corps) = separer_titre(blocs_depuis_texte("  Idée  "));
    assert_eq!((titre.as_str(), corps.len()), ("Idée", 0));
}

#[test]
fn note_creee_sur_le_telephone_sans_doublon() {
    let banc = Banc::nouveau();
    let dossier = banc.ops().dossier_rapide().unwrap();
    // Le téléphone écrit un titre et un corps séparés.
    let id = banc
        .ops()
        .creer_note(
            Some(&dossier),
            "Recette",
            0,
            blocs_depuis_texte("200 g de farine\n3 œufs"),
        )
        .unwrap();
    let note = banc.item(&id);
    let affiches = blocs_affiches(&note.title, note.blocks.clone());
    assert_eq!(texte(&affiches), ["Recette", "200 g de farine", "3 œufs"]);
    // Réécrite telle quelle depuis le mode rapide : rien ne change.
    banc.ops().ecrire_note_rapide(&id, affiches).unwrap();
    let relue = banc.item(&id);
    assert_eq!(relue.title, "Recette");
    assert_eq!(relue.blocks, note.blocks);
}

#[test]
fn note_vide_creee_puis_ecrite() {
    let banc = Banc::nouveau();
    let id = banc.ops().creer_note_rapide("").unwrap();
    let note = banc.item(&id);
    assert_eq!(note.title, "");
    assert!(note.blocks.is_empty(), "aucune ligne vide ajoutée au corps");
    assert_eq!(
        blocs_affiches(&note.title, note.blocks).len(),
        1,
        "une seule ligne affichée"
    );
    banc.ops()
        .ecrire_note_rapide(&id, blocs_depuis_texte("Titre seul"))
        .unwrap();
    let note = banc.item(&id);
    assert_eq!((note.title.as_str(), note.blocks.len()), ("Titre seul", 0));
}

#[test]
fn les_notes_vides_sont_gardees() {
    let banc = Banc::nouveau();
    let vide = banc.ops().creer_note_rapide("").unwrap();
    let pleine = banc.ops().creer_note_rapide("Texte").unwrap();
    banc.ops()
        .ecrire_note_rapide(&pleine, blocs_depuis_texte(""))
        .unwrap();
    banc.ops().dossier_rapide().unwrap();
    banc.ops().renommer_dossier_rapide("Autre nom").unwrap();
    banc.ops().purger_expirees(maintenant_ms()).unwrap();
    let ids: Vec<String> = banc
        .ops()
        .notes_rapides()
        .unwrap()
        .into_iter()
        .map(|n| n.id)
        .collect();
    assert!(ids.contains(&vide) && ids.contains(&pleine), "{ids:?}");
}

#[test]
fn dossier_protege_titres_lisibles_contenu_verrouille() {
    let banc = Banc::nouveau();
    let dossier = banc.ops().dossier_rapide().unwrap();
    // Protégé depuis le téléphone : le dossier et sa note portent un coffre fermé ici.
    let note = banc
        .magasin
        .modifier(|base| {
            for i in base.iter_mut().filter(|i| i.id == dossier) {
                i.lock_owner_id = Some(dossier.clone());
            }
            let note = Item {
                parent_id: Some(dossier.clone()),
                title: "Code du portail".into(),
                lock_owner_id: Some(dossier.clone()),
                encrypted: Some("charge-chiffree-inventee".into()),
                updated_at: 1,
                ..crate::essais::note("x")
            };
            let id = note.id.clone();
            base.push(note);
            Ok::<_, ErreurMagasin>(id)
        })
        .unwrap();
    let liste = banc.ops().notes_rapides().unwrap();
    assert_eq!(liste.len(), 1);
    assert_eq!(liste[0].title, "Code du portail");
    assert!(banc.trousseau.est_verrouille(&liste[0]));
    assert_eq!(banc.trousseau.blocs_de(&liste[0]), None);
    assert!(matches!(
        banc.ops().ecrire_note_rapide(&note, blocs_depuis_texte("écrasé")),
        Err(ErreurOperation::Verrouille)
    ));
    assert_eq!(
        banc.item(&note).encrypted.as_deref(),
        Some("charge-chiffree-inventee")
    );
}

// --- FR-039 : enregistrement automatique sous le verrou, sans perte ---

fn version(banc: &Banc, id: &str) -> VersionRapide {
    VersionRapide::de(&banc.item(id), &banc.trousseau).unwrap()
}

#[test]
fn enregistrement_simple_puis_rien_a_reecrire() {
    let banc = Banc::nouveau();
    let id = banc.ops().creer_note_rapide("").unwrap();
    let origine = version(&banc, &id);
    let issue = banc
        .ops()
        .enregistrer_note_rapide(&id, blocs_depuis_texte("Titre\ncorps"), &origine, false)
        .unwrap();
    let Enregistrement::Ecrite(v) = issue else {
        panic!("{issue:?}")
    };
    let note = banc.item(&id);
    assert_eq!(
        (note.title.as_str(), texte(&note.blocks)),
        ("Titre", vec!["corps"])
    );
    assert_eq!(v.modifie_le, note.updated_at);
    assert!(note.updated_at > origine.modifie_le);
    // Même texte une seconde fois : rien n'est réécrit.
    let issue = banc
        .ops()
        .enregistrer_note_rapide(&id, v.affiches(), &v, false)
        .unwrap();
    assert_eq!(issue, Enregistrement::Ecrite(v.clone()));
    assert_eq!(banc.item(&id).updated_at, v.modifie_le);
}

#[test]
fn change_ailleurs_sans_chevauchement_fusion() {
    let banc = Banc::nouveau();
    let id = banc.ops().creer_note_rapide("Courses\nlait\npain").unwrap();
    let origine = version(&banc, &id);
    // L'IA ajoute un paragraphe à la fin pendant que l'utilisateur change le titre.
    banc.ops()
        .ajouter_blocs(&id, blocs_depuis_texte("beurre"), false)
        .unwrap();
    let mut local = origine.affiches();
    local[0].text = "Courses du samedi".into();
    let issue = banc
        .ops()
        .enregistrer_note_rapide(&id, local, &origine, false)
        .unwrap();
    let Enregistrement::Fusionnee(v) = issue else {
        panic!("{issue:?}")
    };
    let note = banc.item(&id);
    assert_eq!(note.title, "Courses du samedi");
    assert_eq!(texte(&note.blocks), ["lait", "pain", "beurre"]);
    assert_eq!(v.corps, note.blocks);
}

#[test]
fn conflit_rien_n_est_ecrase() {
    let banc = Banc::nouveau();
    let id = banc.ops().creer_note_rapide("Rendez-vous\nmardi 10 h").unwrap();
    let origine = version(&banc, &id);
    // Le téléphone change la même ligne.
    let mut ailleurs = origine.corps.clone();
    ailleurs[0].text = "mercredi 9 h".into();
    banc.ops().ecrire_blocs(&id, ailleurs.clone()).unwrap();
    let avant = banc.item(&id);
    let mut local = origine.affiches();
    local[1].text = "jeudi 14 h".into();
    let issue = banc
        .ops()
        .enregistrer_note_rapide(&id, local.clone(), &origine, false)
        .unwrap();
    let Enregistrement::Conflit { ailleurs: v } = issue else {
        panic!("{issue:?}")
    };
    assert_eq!(v.corps, ailleurs);
    assert_eq!(banc.item(&id), avant, "rien n'est écrit sans choix");
    // Une version encore plus récente arrive avant « Garder la mienne » : elle est montrée,
    // pas écrasée.
    let mut plus_recent = ailleurs.clone();
    plus_recent[0].text = "vendredi 8 h".into();
    banc.ops().ecrire_blocs(&id, plus_recent.clone()).unwrap();
    let avant = banc.item(&id);
    let issue = banc
        .ops()
        .enregistrer_note_rapide(&id, local.clone(), &v, true)
        .unwrap();
    let Enregistrement::Conflit { ailleurs: v } = issue else {
        panic!("{issue:?}")
    };
    assert_eq!(v.corps, plus_recent);
    assert_eq!(banc.item(&id), avant, "la version plus récente n'est pas écrasée");
    // « Garder la mienne » sur la version montrée : la version locale est écrite.
    let issue = banc.ops().enregistrer_note_rapide(&id, local, &v, true).unwrap();
    assert!(matches!(issue, Enregistrement::Ecrite(_)));
    assert_eq!(texte(&banc.item(&id).blocks), ["jeudi 14 h"]);
}

#[test]
fn coffre_pose_ailleurs_ferme_refus_ouvert_chiffre() {
    let banc = Banc::nouveau();
    let dossier = banc.ops().dossier_rapide().unwrap();
    let id = banc.ops().creer_note_rapide("Secret\nà garder").unwrap();
    let origine = version(&banc, &id);
    // Le téléphone protège le dossier rapide ; la note n'a pas encore été réécrite (D-028).
    let cle = crate::chiffrement::Cle::aleatoire();
    let jeton = crate::chiffrement::chiffrer_texte(&cle, crate::chiffrement::JETON_CONTROLE).unwrap();
    banc.magasin
        .modifier(|base| {
            let d = base.iter_mut().find(|i| i.id == dossier).unwrap();
            d.lock = Some(crate::modele::LockInfo {
                salt: "sel-invente".into(),
                check: jeton,
                biometric: None,
                auto_relock: false,
                iterations: 1,
                extra: Default::default(),
            });
            d.lock_owner_id = Some(dossier.clone());
            Ok::<_, ErreurMagasin>(())
        })
        .unwrap();
    let avant = banc.item(&id);
    let local = blocs_depuis_texte("Secret\nmodifié");
    assert!(matches!(
        banc.ops()
            .enregistrer_note_rapide(&id, local.clone(), &origine, false),
        Err(ErreurOperation::Verrouille)
    ));
    assert_eq!(banc.item(&id), avant, "coffre fermé : rien n'est écrit");
    // Coffre ouvert : la note est écrite chiffrée, jamais en clair dans le coffre.
    banc.trousseau.ouvrir(dossier.clone(), cle);
    banc.ops()
        .enregistrer_note_rapide(&id, local, &origine, false)
        .unwrap();
    let note = banc.item(&id);
    assert_eq!(note.lock_owner_id.as_deref(), Some(dossier.as_str()));
    assert!(note.blocks.is_empty() && note.encrypted.is_some());
    assert_eq!(texte(&banc.trousseau.blocs_de(&note).unwrap()), ["modifié"]);
}

#[test]
fn note_supprimee_ailleurs_recreee() {
    let banc = Banc::nouveau();
    let (id, v) = banc
        .ops()
        .recreer_note_rapide(blocs_depuis_texte("Gardée\nmalgré tout"))
        .unwrap();
    assert_eq!(v.titre, "Gardée");
    let note = banc.item(&id);
    assert_eq!(note.parent_id, Some(banc.ops().dossier_rapide().unwrap()));
    assert_eq!(texte(&note.blocks), ["malgré tout"]);
}

#[test]
fn page_enregistree_avec_son_titre() {
    let banc = Banc::nouveau();
    // Page commençant par une liste, au titre qui ne serait pas un « titre propre » de note
    // rapide (espaces) : ni le titre ni la liste ne bougent.
    let titre = "  Projet  ".to_owned();
    let liste = Block {
        genre: BlockType::Bullet,
        text: "un\ndeux".into(),
        ..Block::default()
    };
    let id = banc
        .ops()
        .creer(ItemType::Note, None, titre.clone(), 0, vec![liste.clone()])
        .unwrap();
    let origine = version(&banc, &id);
    let mut local = origine.corps.clone();
    local[0].text = "un\ndeux\ntrois".into();
    let issue = banc
        .ops()
        .enregistrer_page(&id, local.clone(), &origine, false)
        .unwrap();
    let Enregistrement::Ecrite(v) = issue else {
        panic!("{issue:?}")
    };
    let page = banc.item(&id);
    assert_eq!(page.title, titre);
    assert_eq!(page.blocks, local);
    assert_eq!(v.corps, local);
    // Renommée ailleurs pendant une modification locale : fusion, le nouveau titre reste.
    banc.ops().renommer(&id, "Projet 2027").unwrap();
    let mut encore = v.corps.clone();
    encore.push(Block {
        text: "fin".into(),
        ..Block::default()
    });
    let issue = banc
        .ops()
        .enregistrer_page(&id, encore.clone(), &v, false)
        .unwrap();
    assert!(matches!(issue, Enregistrement::Fusionnee(_)), "{issue:?}");
    let page = banc.item(&id);
    assert_eq!(page.title, "Projet 2027");
    assert_eq!(page.blocks, encore);
    // Même ligne changée des deux côtés : conflit, rien n'est écrit.
    let origine = version(&banc, &id);
    let mut ailleurs = origine.corps.clone();
    ailleurs[1].text = "fin ailleurs".into();
    banc.ops().ecrire_blocs(&id, ailleurs).unwrap();
    let avant = banc.item(&id);
    let mut local = origine.corps.clone();
    local[1].text = "fin ici".into();
    let issue = banc.ops().enregistrer_page(&id, local, &origine, false).unwrap();
    assert!(matches!(issue, Enregistrement::Conflit { .. }), "{issue:?}");
    assert_eq!(banc.item(&id), avant);
}
