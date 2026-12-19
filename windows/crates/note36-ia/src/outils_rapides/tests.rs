//! Outils des notes rapides sur des données inventées, par le serveur complet (`tools/call`).

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use note36_core::journal_ia::{JournalIa, Ligne};
use note36_core::magasin::{Changement, Emplacement, ErreurMagasin};
use note36_core::modele::{ItemType, LockInfo};

use super::*;
use crate::outils::Registre;
use crate::serveur::Serveur;

struct Dossier(PathBuf);

impl Dossier {
    fn nouveau() -> Self {
        static RANG: AtomicUsize = AtomicUsize::new(0);
        let chemin = std::env::temp_dir().join(format!(
            "note36-ia-rapides-{}-{}",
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

struct Banc {
    dossier: Dossier,
    serveur: Serveur,
}

impl Banc {
    fn nouveau() -> Self {
        let dossier = Dossier::nouveau();
        let mut serveur = Serveur::new(
            Registre::standard().unwrap(),
            Contexte::new(Emplacement::dans(&dossier.0)),
        );
        serveur
            .traiter_ligne(
                br#"{"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-06-18","clientInfo":{"name":"essai","version":"1"}}}"#,
            )
            .unwrap();
        Self { dossier, serveur }
    }

    /// Le magasin de l'application, distinct de celui du connecteur.
    fn application(&self) -> Magasin {
        Magasin::ouvrir(Emplacement::dans(&self.dossier.0)).unwrap().0
    }

    fn appeler(&mut self, outil: &str, arguments: Value) -> (bool, String, Value) {
        let requete = json!({
            "jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": { "name": outil, "arguments": arguments },
        });
        let reponse = self
            .serveur
            .traiter_ligne(requete.to_string().as_bytes())
            .unwrap();
        let reponse: Value = serde_json::from_str(&reponse).unwrap();
        let resultat = &reponse["result"];
        assert!(resultat.is_object(), "{reponse}");
        (
            resultat["isError"].as_bool().unwrap(),
            resultat["content"][0]["text"].as_str().unwrap().to_owned(),
            resultat["structuredContent"].clone(),
        )
    }

    fn reussir(&mut self, outil: &str, arguments: Value) -> Value {
        let (erreur, texte, structure) = self.appeler(outil, arguments);
        assert!(!erreur, "{texte}");
        structure
    }

    fn refuser(&mut self, outil: &str, arguments: Value) -> String {
        let (erreur, texte, _) = self.appeler(outil, arguments);
        assert!(erreur, "{texte}");
        texte
    }

    fn element(&self, id: &str) -> Option<Item> {
        self.application()
            .lire()
            .unwrap()
            .iter()
            .find(|i| i.id == id)
            .cloned()
    }

    fn journal(&self) -> Vec<Ligne> {
        let magasin = self.application();
        JournalIa::new(&magasin).lister(0, None).unwrap()
    }
}

#[test]
fn lister_sans_dossier_rapide_n_ecrit_rien() {
    let mut banc = Banc::nouveau();
    let liste = banc.reussir("notes_rapides_lister", json!({}));
    assert_eq!(liste, json!({ "notes": [], "total": 0 }));
    assert!(
        banc.application().lire().unwrap().is_empty(),
        "aucun dossier créé"
    );
}

#[test]
fn creer_puis_lister_puis_ajouter() {
    let mut banc = Banc::nouveau();
    let cree = banc.reussir(
        "note_rapide_creer",
        json!({ "texte": "Courses inventées\npain\nlait" }),
    );
    let id = cree["id"].as_str().unwrap().to_owned();
    assert_eq!(cree["titre"], "Courses inventées");
    // D-001 : le titre n'est pas répété dans les blocs.
    let note = banc.element(&id).unwrap();
    assert_eq!(note.title, "Courses inventées");
    assert!(note.blocks.iter().all(|b| !b.text.contains("Courses")));
    let dossier = banc
        .application()
        .lire_fichier::<Config>()
        .unwrap()
        .valeur
        .dossier_rapide_id;
    assert_eq!(note.parent_id, dossier);
    let ligne = &banc.journal()[0];
    assert_eq!(
        (ligne.outil.as_str(), ligne.avant.is_none()),
        ("note_rapide_creer", true)
    );
    assert_eq!(ligne.apres.as_ref(), Some(&note));

    std::thread::sleep(Duration::from_millis(5));
    let autre = banc.reussir(
        "note_rapide_creer",
        json!({ "texte": "Idée\nune phrase un peu longue ".repeat(5) }),
    );
    let liste = banc.reussir("notes_rapides_lister", json!({ "limite": 1 }));
    assert_eq!(liste["total"], 2);
    let notes = liste["notes"].as_array().unwrap();
    assert_eq!(notes.len(), 1);
    assert_eq!(notes[0]["id"], autre["id"], "la plus récente d'abord");
    assert!(notes[0]["extrait"].as_str().unwrap().chars().count() <= EXTRAIT_MAX);

    // Sans id : la plus récente.
    banc.reussir("note_rapide_ajouter", json!({ "texte": "ajout inventé" }));
    let derniere = banc.element(autre["id"].as_str().unwrap()).unwrap();
    assert!(derniere.blocks.last().unwrap().text.ends_with("ajout inventé"));
    // Avec id.
    banc.reussir("note_rapide_ajouter", json!({ "id": id, "texte": "beurre" }));
    let note = banc.element(&id).unwrap();
    assert_eq!(note.blocks.last().unwrap().text, "lait\nbeurre");
    let ligne = &banc.journal()[0];
    assert_eq!(ligne.outil, "note_rapide_ajouter");
    assert!(!ligne.resume.contains("beurre"), "résumé sans contenu");
}

#[test]
fn notes_protegees_et_refus() {
    let mut banc = Banc::nouveau();
    banc.reussir("note_rapide_creer", json!({ "texte": "Libre" }));
    let application = banc.application();
    let dossier = application
        .lire_fichier::<Config>()
        .unwrap()
        .valeur
        .dossier_rapide_id
        .unwrap();
    application
        .modifier(|base| {
            base.push(Item {
                id: "p".into(),
                parent_id: Some(dossier.clone()),
                genre: ItemType::Note,
                title: "Protégée".into(),
                updated_at: i64::MAX / 2,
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
    let liste = banc.reussir("notes_rapides_lister", json!({}));
    let protegee = &liste["notes"][0];
    assert_eq!(
        (protegee["id"].as_str(), protegee["protegee"].as_bool()),
        (Some("p"), Some(true))
    );
    assert!(protegee.get("extrait").is_none(), "titre seulement");

    // La plus récente est protégée : refus, rien d'écrit.
    assert_eq!(
        banc.refuser("note_rapide_ajouter", json!({ "texte": "x" })),
        REFUS_NOTE_PROTEGEE
    );
    assert_eq!(
        banc.refuser("note_rapide_ajouter", json!({ "id": "p", "texte": "x" })),
        REFUS_NOTE_PROTEGEE
    );
    assert!(
        banc.refuser("note_rapide_ajouter", json!({ "id": "x", "texte": "y" }))
            .contains("introuvable")
    );
    assert!(
        banc.refuser("note_rapide_ajouter", json!({ "id": dossier, "texte": "y" }))
            .contains("dossier")
    );
    for (outil, arguments) in [
        ("note_rapide_ajouter", json!({ "texte": "" })),
        ("note_rapide_creer", json!({})),
        ("notes_rapides_lister", json!({ "limite": 0 })),
        ("notes_rapides_lister", json!({ "limite": 201 })),
    ] {
        assert!(
            banc.refuser(outil, arguments)
                .starts_with("Arguments non conformes"),
            "{outil}"
        );
    }
    // Seule la création est journalisée : celle du dossier rapide (sa propre transaction, D-041)
    // puis celle de la note.
    let resumes: Vec<String> = banc.journal().into_iter().map(|l| l.resume).collect();
    assert_eq!(resumes.len(), 2, "{resumes:?}");
    assert!(
        resumes.iter().any(|r| r.starts_with("création du dossier")),
        "{resumes:?}"
    );
}

#[test]
fn ajouter_sans_aucune_note_rapide() {
    let mut banc = Banc::nouveau();
    assert_eq!(
        banc.refuser("note_rapide_ajouter", json!({ "texte": "x" })),
        REFUS_AUCUNE_NOTE
    );
    // Dossier rapide vide (créé par l'application) : même refus.
    let application = banc.application();
    Operations::new(&application, &Trousseau::nouveau())
        .dossier_rapide()
        .unwrap();
    assert_eq!(
        banc.refuser("note_rapide_ajouter", json!({ "texte": "x" })),
        REFUS_AUCUNE_NOTE
    );
}

/// La latence elle-même (≤ 1 s) est prouvée par `note36-core` (`tests/magasin_processus.rs`) ;
/// ici, que l'application voit la note, avec une borne large sous charge (FR-110).
#[test]
fn l_application_voit_la_note() {
    let mut banc = Banc::nouveau();
    let application = banc.application();
    let surveillance = application.surveiller().unwrap();
    let debut = Instant::now();
    let cree = banc.reussir("note_rapide_creer", json!({ "texte": "Vue aussitôt" }));
    let limite = debut + Duration::from_secs(60);
    let mut vue = false;
    while let Some(reste) = limite.checked_duration_since(Instant::now()) {
        match surveillance.recv_timeout(reste) {
            Ok(Changement::Notes) => {
                vue = true;
                break;
            }
            Ok(_) => {}
            Err(_) => break,
        }
    }
    assert!(vue, "changement des notes signalé");
    eprintln!(
        "note du connecteur vue par l'application en {:?}",
        debut.elapsed()
    );
    let id = cree["id"].as_str().unwrap();
    assert!(application.lire().unwrap().iter().any(|i| i.id == id));
}

/// Revue de FR-050 : `total` ne compte que les notes visibles ; celles d'un dossier rapide
/// devenu coffre (fermé) ne se devinent pas, pas même par le nombre.
#[test]
fn le_total_ne_compte_pas_les_notes_cachees() {
    let mut banc = Banc::nouveau();
    banc.reussir("note_rapide_creer", json!({ "texte": "Libre" }));
    banc.reussir("note_rapide_creer", json!({ "texte": "Autre" }));
    assert_eq!(banc.reussir("notes_rapides_lister", json!({}))["total"], 2);
    let application = banc.application();
    let dossier = application
        .lire_fichier::<Config>()
        .unwrap()
        .valeur
        .dossier_rapide_id
        .unwrap();
    application
        .modifier(|base| {
            for item in base.iter_mut() {
                if item.id == dossier {
                    item.lock_owner_id = Some(dossier.clone());
                    item.lock = Some(LockInfo {
                        salt: "c2Vs".into(),
                        check: "Y29udHJvbGU=".into(),
                        biometric: None,
                        auto_relock: false,
                        iterations: 1,
                        extra: Default::default(),
                    });
                } else if item.parent_id.as_deref() == Some(dossier.as_str()) {
                    item.lock_owner_id = Some(dossier.clone());
                    item.blocks.clear();
                    item.encrypted = Some("AAAAAAAAAAAAAAAA".into());
                }
            }
            Ok::<_, ErreurMagasin>(())
        })
        .unwrap();
    let liste = banc.reussir("notes_rapides_lister", json!({}));
    assert_eq!(liste["total"], 0);
    assert_eq!(liste["notes"], json!([]));
}

// ---------------------------------------------------------------- FR-116

#[test]
fn dossier_cree_mais_pas_la_note_message_exact() {
    // Le dossier rapide est créé (et journalisé) dans sa propre transaction ; la note, trop
    // grande (plus de BLOCS_MAX paragraphes), est refusée ensuite : le message le dit.
    let mut banc = Banc::nouveau();
    let trop = vec!["ligne inventée"; note36_core::operations::BLOCS_MAX + 2].join("\n");
    let message = banc.refuser("note_rapide_creer", json!({ "texte": trop }));
    assert!(
        message.starts_with("Le dossier des notes rapides « "),
        "{message}"
    );
    assert!(message.contains("a été créé"), "{message}");
    assert!(message.contains("mais pas la note"), "{message}");
    assert!(!message.contains("rien n'a été écrit"), "{message}");
    let journal = JournalIa::new(&banc.application()).lister(0, None).unwrap();
    assert_eq!(journal.len(), 1, "seul le dossier est journalisé");
    let dossier = journal[0].apres.clone().unwrap();
    assert_eq!(dossier.genre, ItemType::Folder);
    assert!(banc.element(&dossier.id).is_some());
    assert!(message.contains(&dossier.title), "{message}");

    // Le dossier existe déjà : le refus suivant est l'erreur telle quelle.
    let message = banc.refuser("note_rapide_creer", json!({ "texte": trop }));
    assert!(message.starts_with("Écriture refusée"), "{message}");
    // Et une note normale réutilise le dossier.
    let note = banc.reussir("note_rapide_creer", json!({ "texte": "Titre inventé\ncorps" }));
    let note = banc.element(note["id"].as_str().unwrap()).unwrap();
    assert_eq!(note.parent_id.as_deref(), Some(dossier.id.as_str()));
}

#[test]
fn echec_apres_dossier_selon_la_cause() {
    let dossier = Item {
        genre: ItemType::Folder,
        title: "Notes rapides".into(),
        ..Item::default()
    };
    let ligne: Ligne = serde_json::from_value(json!({
        "id": "l1", "horodatage": 1, "client": "essai", "outil": "note_rapide_creer",
        "cible": dossier.id, "resume": "création du dossier", "apres": dossier,
    }))
    .unwrap();
    // Aucune ligne : l'erreur telle quelle (rien n'a été écrit).
    assert_eq!(echec_apres_dossier(ErreurOutil::Occupe, &[]), ErreurOutil::Occupe);
    for (erreur, cause) in [
        (ErreurOutil::Occupe, "occupées par un autre programme"),
        (
            ErreurOutil::Interne("disque inventé".into()),
            "son écriture a échoué",
        ),
        (ErreurOutil::Refus("refus inventé".into()), "refus inventé"),
    ] {
        let ErreurOutil::Refus(message) = echec_apres_dossier(erreur, std::slice::from_ref(&ligne)) else {
            panic!("refus attendu");
        };
        assert!(message.contains("« Notes rapides » a été créé"), "{message}");
        assert!(message.contains(cause), "{message}");
        assert!(
            !message.contains("disque inventé"),
            "aucun détail interne : {message}"
        );
    }
}
