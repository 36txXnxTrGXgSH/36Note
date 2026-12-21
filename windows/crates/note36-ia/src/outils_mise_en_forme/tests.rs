//! `mettre_en_forme` : la logique pure, puis le serveur complet sur des données inventées.

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use note36_core::journal_ia::JournalIa;
use note36_core::magasin::{Emplacement, ErreurMagasin, Magasin};
use note36_core::modele::{BlockType, Item, ItemType, LockInfo};

use super::*;
use crate::outils::Registre;
use crate::serveur::Serveur;

fn paragraphe(id: &str, texte: &str) -> Block {
    Block {
        id: id.into(),
        text: texte.into(),
        ..Block::default()
    }
}

fn tableau(id: &str) -> Block {
    Block {
        id: id.into(),
        genre: BlockType::Table,
        table: Some(TableData {
            rows: vec![
                vec!["Ville".into(), "Prix".into()],
                vec!["Lyon".into(), "12 €".into()],
            ],
            ..TableData::default()
        }),
        ..Block::default()
    }
}

/// Le nombre d'intervalles, ou `None` sur refus.
fn faire(blocs: &mut [Block], demande_: &Demande) -> Option<usize> {
    appliquer_demande(blocs, demande_).ok()
}

fn demande_texte(texte: &str, occurrence: Occurrence, changements: Vec<Changement>) -> Demande {
    Demande {
        bloc: None,
        cellule: None,
        cible: Cible::Texte {
            texte: texte.into(),
            occurrence,
        },
        changements,
        alignement: None,
        style: None,
    }
}

#[test]
fn texte_cherche_occurrences_et_algebre() {
    let mut blocs = vec![paragraphe("a", "un chat et un chat"), paragraphe("b", "le chat")];
    let gras = vec![Changement::attribut(Attribut::Gras, true)];
    // La deuxième occurrence, tous blocs confondus, dans l'ordre.
    assert_eq!(
        faire(
            &mut blocs,
            &demande_texte("chat", Occurrence::Rang(2), gras.clone())
        ),
        Some(1)
    );
    assert_eq!(blocs[0].spans.len(), 1);
    assert_eq!(
        (
            blocs[0].spans[0].start,
            blocs[0].spans[0].end,
            blocs[0].spans[0].bold
        ),
        (14, 18, true)
    );
    // Toutes : trois intervalles ; même résultat que l'algèbre appliquée à la main.
    let mut tous = vec![paragraphe("a", "un chat et un chat"), paragraphe("b", "le chat")];
    assert_eq!(
        faire(
            &mut tous,
            &demande_texte("chat", Occurrence::Toutes, gras.clone())
        ),
        Some(3)
    );
    let attendu = styles::appliquer(&styles::appliquer(&[], 3, 7, &gras[0]), 14, 18, &gras[0]);
    assert_eq!(tous[0].spans, attendu);
    assert_eq!((tous[1].spans[0].start, tous[1].spans[0].end), (3, 7));

    // Introuvable, occurrence absente, rien demandé.
    let refus = |d: Demande| {
        let mut b = vec![paragraphe("a", "un chat")];
        match appliquer_demande(&mut b, &d) {
            Err(ErreurOperation::Demande { raison }) => raison,
            autre => panic!("{autre:?}"),
        }
    };
    assert!(refus(demande_texte("chien", Occurrence::Rang(1), gras.clone())).contains("introuvable"));
    assert!(refus(demande_texte("chat", Occurrence::Rang(2), gras.clone())).contains("Occurrence 2 absente"));
    assert!(refus(demande_texte("chat", Occurrence::Rang(1), Vec::new())).contains("Aucun attribut"));
}

#[test]
fn plage_en_caracteres_unicode() {
    // « é » et « 🐈 » : 1 caractère chacun, 1 et 2 unités UTF-16.
    let mut blocs = vec![paragraphe("a", "é🐈chat")];
    let demande_ = Demande {
        bloc: Some("a".into()),
        cellule: None,
        cible: Cible::Plage { debut: 2, fin: 6 },
        changements: vec![Changement::couleur(5)],
        alignement: Some(Some("CENTRE".into())),
        style: None,
    };
    assert_eq!(faire(&mut blocs, &demande_), Some(1));
    let portion = &blocs[0].spans[0];
    assert_eq!((portion.start, portion.end, portion.color_index), (3, 7, Some(5)));
    assert_eq!(blocs[0].alignement.as_deref(), Some("CENTRE"));

    let hors = Demande {
        cible: Cible::Plage { debut: 2, fin: 7 },
        ..demande_.clone()
    };
    assert!(
        matches!(appliquer_demande(&mut blocs, &hors), Err(ErreurOperation::Demande { raison }) if raison.contains("6 caractères"))
    );
    let sans_bloc = Demande {
        bloc: None,
        ..demande_.clone()
    };
    assert!(appliquer_demande(&mut blocs, &sans_bloc).is_err());
}

#[test]
fn cellule_de_tableau() {
    let mut blocs = vec![paragraphe("p", "Lyon"), tableau("t")];
    let demande_ = Demande {
        bloc: Some("t".into()),
        cellule: Some((1, 0)),
        cible: Cible::Texte {
            texte: "Lyon".into(),
            occurrence: Occurrence::Rang(1),
        },
        changements: vec![Changement::attribut(Attribut::Italique, true)],
        alignement: None,
        style: None,
    };
    assert_eq!(faire(&mut blocs, &demande_), Some(1));
    let table = blocs[1].table.as_ref().unwrap();
    assert!(table.cell_spans[&TableData::cle_cellule(1, 0)][0].italic);
    assert!(blocs[0].spans.is_empty(), "le paragraphe n'est pas touché");

    for (cellule, bloc) in [
        (Some((5, 0)), Some("t")),
        (Some((0, 0)), Some("p")),
        (Some((0, 0)), None),
    ] {
        let d = Demande {
            cellule,
            bloc: bloc.map(Into::into),
            ..demande_.clone()
        };
        assert!(appliquer_demande(&mut blocs, &d).is_err(), "{cellule:?} {bloc:?}");
    }
    let alignee = Demande {
        alignement: Some(None),
        ..demande_.clone()
    };
    assert!(appliquer_demande(&mut blocs, &alignee).is_err());
}

#[test]
fn lecture_des_arguments() {
    let lire = |v: Value| lire_demande(v.as_object().unwrap());
    let d = lire(
        json!({ "id": "n", "cible": { "texte": "x", "occurrence": "toutes" },
                         "attributs": { "gras": true, "couleur": null, "surligneur": 3, "taillePt": 0,
                                        "alignement": "GAUCHE" } }),
    )
    .unwrap();
    assert_eq!(
        d.cible,
        Cible::Texte {
            texte: "x".into(),
            occurrence: Occurrence::Toutes
        }
    );
    assert_eq!(d.changements.len(), 4);
    assert!(d.changements[1].effacer_couleur);
    assert_eq!(d.alignement, Some(None), "GAUCHE retire l'alignement");
    for mauvais in [
        json!({ "cible": {}, "attributs": {} }),
        json!({ "cible": { "texte": "x", "debut": 0, "fin": 1 }, "attributs": {} }),
        json!({ "cible": { "texte": "x", "occurrence": "deux" }, "attributs": {} }),
        json!({ "cible": { "debut": 0, "fin": 1, "occurrence": 1 }, "attributs": {} }),
        json!({ "cible": { "texte": "x" }, "attributs": { "taille": 1, "taillePt": 12 } }),
    ] {
        assert!(lire(mauvais.clone()).is_err(), "{mauvais}");
    }
}

// ---------------------------------------------------------------- serveur complet

struct Dossier(PathBuf);

impl Dossier {
    fn nouveau() -> Self {
        static RANG: AtomicUsize = AtomicUsize::new(0);
        let chemin = std::env::temp_dir().join(format!(
            "note36-ia-forme-{}-{}",
            std::process::id(),
            RANG.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&chemin);
        std::fs::create_dir_all(&chemin).unwrap();
        Self(chemin)
    }
}

impl Drop for Dossier {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn appeler(serveur: &mut Serveur, outil: &str, arguments: Value) -> (bool, String, Value) {
    let requete = json!({
        "jsonrpc": "2.0", "id": 1, "method": "tools/call",
        "params": { "name": outil, "arguments": arguments },
    });
    let reponse = serveur.traiter_ligne(requete.to_string().as_bytes()).unwrap();
    let reponse: Value = serde_json::from_str(&reponse).unwrap();
    let resultat = &reponse["result"];
    (
        resultat["isError"].as_bool().unwrap(),
        resultat["content"][0]["text"].as_str().unwrap().to_owned(),
        resultat["structuredContent"].clone(),
    )
}

#[test]
fn par_le_serveur_verifie_avec_lire_note() {
    let dossier = Dossier::nouveau();
    let (magasin, _) = Magasin::ouvrir(Emplacement::dans(&dossier.0)).unwrap();
    magasin
        .modifier(|base| {
            base.push(Item {
                id: "n".into(),
                genre: ItemType::Note,
                title: "Note inventée".into(),
                blocks: vec![paragraphe("a", "Rendez-vous à Lyon demain"), tableau("t")],
                ..Item::default()
            });
            base.push(Item {
                id: "p".into(),
                genre: ItemType::Note,
                title: "Protégée".into(),
                lock_owner_id: Some("p".into()),
                lock: Some(LockInfo {
                    salt: "c2Vs".into(),
                    check: "Y29udHJvbGU=".into(),
                    biometric: None,
                    auto_relock: false,
                    iterations: 1,
                    extra: Default::default(),
                }),
                encrypted: Some("AAAAAAAAAAAAAAAA".into()),
                ..Item::default()
            });
            Ok::<_, ErreurMagasin>(())
        })
        .unwrap();
    let mut serveur = Serveur::new(
        Registre::standard().unwrap(),
        Contexte::new(Emplacement::dans(&dossier.0)),
    );
    serveur
        .traiter_ligne(
            br#"{"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}"#,
        )
        .unwrap();

    let (erreur, texte, structure) = appeler(
        &mut serveur,
        "mettre_en_forme",
        json!({ "id": "n", "cible": { "texte": "Lyon", "occurrence": "toutes" },
                "attributs": { "gras": true, "surligneur": 4 } }),
    );
    assert!(!erreur, "{texte}");
    assert_eq!(
        structure["portions"], 1,
        "le paragraphe seulement, pas la cellule"
    );
    appeler(
        &mut serveur,
        "mettre_en_forme",
        json!({ "id": "n", "bloc": "t", "cellule": { "ligne": 1, "colonne": 1 },
                "cible": { "debut": 0, "fin": 2 }, "attributs": { "couleur": 7 } }),
    );

    let (_, _, lue) = appeler(&mut serveur, "lire_note", json!({ "id": "n", "format": "blocs" }));
    let blocs = &lue["blocs"];
    let portion = &blocs[0]["spans"][0];
    assert_eq!(
        (portion["start"].as_i64(), portion["end"].as_i64()),
        (Some(14), Some(18))
    );
    assert_eq!(
        (portion["bold"].as_bool(), portion["highlight"].as_i64()),
        (Some(true), Some(4))
    );
    let cellule = &blocs[1]["table"]["cellSpans"]["1:1"][0];
    assert_eq!(
        (cellule["end"].as_i64(), cellule["colorIndex"].as_i64()),
        (Some(2), Some(7))
    );

    let journal = JournalIa::new(&magasin).lister(0, None).unwrap();
    assert_eq!(journal.len(), 2);
    assert!(
        journal
            .iter()
            .all(|l| l.outil == "mettre_en_forme" && !l.resume.contains("Lyon"))
    );

    // Refus : introuvable, protégée, schéma.
    let fichier = std::fs::read(Emplacement::dans(&dossier.0).donnees()).unwrap();
    for (arguments, attendu) in [
        (
            json!({ "id": "n", "cible": { "texte": "Paris" }, "attributs": { "gras": true } }),
            "introuvable",
        ),
        (
            json!({ "id": "p", "cible": { "texte": "x" }, "attributs": { "gras": true } }),
            "protégée",
        ),
        (
            json!({ "id": "n", "cible": { "texte": "Lyon" }, "attributs": { "couleur": 29 } }),
            "Arguments non conformes",
        ),
        (
            json!({ "id": "n", "cible": { "texte": "Lyon" }, "attributs": { "taillePt": 13 } }),
            "Arguments non conformes",
        ),
        (
            json!({ "id": "n", "cible": { "debut": 0, "fin": 3 }, "attributs": { "gras": true } }),
            "bloc",
        ),
    ] {
        let (erreur, texte, _) = appeler(&mut serveur, "mettre_en_forme", arguments.clone());
        assert!(erreur && texte.contains(attendu), "{arguments} → {texte}");
    }
    assert_eq!(
        std::fs::read(Emplacement::dans(&dossier.0).donnees()).unwrap(),
        fichier,
        "rien d'écrit"
    );
}

/// Revue de FR-069 : une demande déjà satisfaite ne réécrit pas `36note.json`, n'avance pas
/// `updatedAt`, ne journalise rien et répond un succès ; sans `bloc`, ni image ni bloc inconnu.
#[test]
fn demande_sans_effet_rien_d_ecrit_ni_journalise() {
    let dossier = Dossier::nouveau();
    let (magasin, _) = Magasin::ouvrir(Emplacement::dans(&dossier.0)).unwrap();
    magasin
        .modifier(|base| {
            base.push(Item {
                id: "n".into(),
                genre: ItemType::Note,
                title: "Note inventée".into(),
                updated_at: 1_765_000_000_000,
                blocks: vec![
                    paragraphe("a", "Intro à Lyon"),
                    Block {
                        id: "i".into(),
                        genre: BlockType::Image,
                        text: "Lyon, légende inventée".into(),
                        ..Block::default()
                    },
                    Block {
                        id: "x".into(),
                        genre: BlockType::Inconnu("DESSIN".into()),
                        text: "Lyon, bloc d'une version future".into(),
                        ..Block::default()
                    },
                ],
                ..Item::default()
            });
            Ok::<_, ErreurMagasin>(())
        })
        .unwrap();
    let mut serveur = Serveur::new(
        Registre::standard().unwrap(),
        Contexte::new(Emplacement::dans(&dossier.0)),
    );
    serveur
        .traiter_ligne(
            br#"{"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}"#,
        )
        .unwrap();
    let demande_gras = json!({ "id": "n", "cible": { "texte": "Lyon", "occurrence": "toutes" },
                               "attributs": { "gras": true } });

    let (erreur, texte, structure) = appeler(&mut serveur, "mettre_en_forme", demande_gras.clone());
    assert!(!erreur, "{texte}");
    assert_eq!(
        structure["portions"], 1,
        "ni la légende de l'image, ni le bloc inconnu"
    );
    assert_eq!(structure["inchange"], false);
    let apres = magasin.lire().unwrap()[0].clone();
    assert!(apres.blocks[1].spans.is_empty() && apres.blocks[2].spans.is_empty());

    let fichier = std::fs::read(Emplacement::dans(&dossier.0).donnees()).unwrap();
    let (erreur, texte, structure) = appeler(&mut serveur, "mettre_en_forme", demande_gras);
    assert!(!erreur, "{texte}");
    assert_eq!(structure["inchange"], true);
    // Alignement déjà absent, couleur retirée sans couleur : sans effet aussi.
    for sans_effet in [
        json!({ "id": "n", "bloc": "a", "cible": { "texte": "Intro" }, "attributs": { "couleur": null } }),
        json!({ "id": "n", "bloc": "a", "cible": { "texte": "Intro" }, "attributs": { "alignement": "GAUCHE" } }),
    ] {
        let (erreur, texte, structure) = appeler(&mut serveur, "mettre_en_forme", sans_effet.clone());
        assert!(!erreur && structure["inchange"] == true, "{sans_effet} → {texte}");
    }
    assert_eq!(
        std::fs::read(Emplacement::dans(&dossier.0).donnees()).unwrap(),
        fichier
    );
    assert_eq!(magasin.lire().unwrap()[0].updated_at, apres.updated_at);
    assert_eq!(JournalIa::new(&magasin).lister(0, None).unwrap().len(), 1);

    // Par `bloc`, une image ou un bloc inconnu est refusé.
    for bloc in ["i", "x"] {
        let (erreur, texte, _) = appeler(
            &mut serveur,
            "mettre_en_forme",
            json!({ "id": "n", "bloc": bloc, "cible": { "texte": "Lyon" }, "attributs": { "gras": true } }),
        );
        assert!(erreur && texte.contains("ni un paragraphe"), "{bloc} → {texte}");
    }
    assert_eq!(
        std::fs::read(Emplacement::dans(&dossier.0).donnees()).unwrap(),
        fichier
    );
}

/// FR-139 (D-061) : code en ligne, machine à écrire, majuscules et style de paragraphe, puis
/// relus par `lire_note` au format `blocs`.
#[test]
fn styles_du_menu_par_le_serveur() {
    let lire = |v: Value| lire_demande(v.as_object().unwrap());
    let d = lire(json!({ "id": "n", "cible": { "texte": "x" },
                         "attributs": { "code": true, "mono": false, "majuscules": true, "style": "code" } }))
    .unwrap();
    assert_eq!(d.changements.len(), 3);
    assert_eq!(d.style, Some(Some("code".into())));
    let d = lire(json!({ "id": "n", "cible": { "texte": "x" }, "attributs": { "style": null } })).unwrap();
    assert_eq!(d.style, Some(None));
    assert!(
        lire(json!({ "id": "n", "cible": { "texte": "x" }, "attributs": { "style": "titre" } })).is_err()
    );

    // Le style de paragraphe ne va pas à une cellule ; une liste devenue bloc de code est du texte.
    let mut blocs = vec![
        Block {
            genre: BlockType::Bullet,
            ..paragraphe("l", "cargo build")
        },
        tableau("t"),
    ];
    let style = Demande {
        bloc: Some("t".into()),
        cellule: Some((1, 0)),
        cible: Cible::Texte {
            texte: "Lyon".into(),
            occurrence: Occurrence::Rang(1),
        },
        changements: Vec::new(),
        alignement: None,
        style: Some(Some("code".into())),
    };
    assert!(appliquer_demande(&mut blocs, &style).is_err());
    let style = Demande {
        bloc: Some("l".into()),
        cellule: None,
        cible: Cible::Texte {
            texte: "cargo".into(),
            occurrence: Occurrence::Rang(1),
        },
        ..style
    };
    assert_eq!(faire(&mut blocs, &style), Some(1));
    assert!(blocs[0].est_code());

    let dossier = Dossier::nouveau();
    let (magasin, _) = Magasin::ouvrir(Emplacement::dans(&dossier.0)).unwrap();
    magasin
        .modifier(|base| {
            base.push(Item {
                id: "n".into(),
                genre: ItemType::Note,
                title: "Mémo inventé".into(),
                blocks: vec![
                    paragraphe("a", "Lancer make puis relire"),
                    paragraphe("b", "Introduction"),
                ],
                ..Item::default()
            });
            Ok::<_, ErreurMagasin>(())
        })
        .unwrap();
    let mut serveur = Serveur::new(
        Registre::standard().unwrap(),
        Contexte::new(Emplacement::dans(&dossier.0)),
    );
    serveur
        .traiter_ligne(
            br#"{"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}"#,
        )
        .unwrap();
    for arguments in [
        json!({ "id": "n", "cible": { "texte": "make" }, "attributs": { "code": true } }),
        json!({ "id": "n", "cible": { "texte": "relire" }, "attributs": { "majuscules": true, "mono": true } }),
        json!({ "id": "n", "bloc": "b", "cible": { "debut": 0, "fin": 1 }, "attributs": { "style": "chapeau" } }),
    ] {
        let (erreur, texte, _) = appeler(&mut serveur, "mettre_en_forme", arguments.clone());
        assert!(!erreur, "{arguments} → {texte}");
    }
    let (erreur, texte, _) = appeler(
        &mut serveur,
        "mettre_en_forme",
        json!({ "id": "n", "cible": { "texte": "make" }, "attributs": { "style": "encadre" } }),
    );
    assert!(erreur && texte.contains("Arguments non conformes"), "{texte}");

    let (_, _, lue) = appeler(&mut serveur, "lire_note", json!({ "id": "n", "format": "blocs" }));
    let blocs = &lue["blocs"];
    let spans = blocs[0]["spans"].as_array().unwrap();
    let code = spans.iter().find(|s| s["code"] == true).unwrap();
    assert_eq!(
        (code["start"].as_i64(), code["end"].as_i64()),
        (Some(7), Some(11))
    );
    assert!(code.get("mono").is_none(), "faux : non écrit");
    let relire = spans.iter().find(|s| s["majuscules"] == true).unwrap();
    assert_eq!(relire["mono"], true);
    assert_eq!(blocs[1]["style"], "chapeau");
    assert!(blocs[0].get("style").is_none());
    // Le Markdown enrichi montre le code en ligne ; le texte enregistré n'est pas en capitales.
    let (_, texte, _) = appeler(&mut serveur, "lire_note", json!({ "id": "n" }));
    assert!(texte.contains("`make`") && texte.contains("relire"), "{texte}");
}
