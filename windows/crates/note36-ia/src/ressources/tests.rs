//! Ressources `note://<id>` sur des données inventées, par le serveur complet.

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use note36_core::magasin::{Emplacement, ErreurMagasin, Magasin};
use note36_core::modele::{Block, ItemType, LockInfo};

use super::*;
use crate::outils::Registre;
use crate::serveur::Serveur;

struct Dossier(PathBuf);

impl Dossier {
    fn nouveau() -> Self {
        static RANG: AtomicUsize = AtomicUsize::new(0);
        let chemin = std::env::temp_dir().join(format!(
            "note36-ia-ressources-{}-{}",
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

fn item(id: &str, parent: Option<&str>, genre: ItemType, titre: &str) -> Item {
    Item {
        id: id.into(),
        parent_id: parent.map(Into::into),
        genre,
        title: titre.into(),
        ..Item::default()
    }
}

/// 250 notes `note-000` … `note-249`, un dossier, un coffre `c` avec une note chiffrée `s`, et
/// une note protégée seule `p`.
fn donnees() -> Vec<Item> {
    let verrou = || LockInfo {
        salt: "c2VsLWludmVudGU=".into(),
        check: "Y29udHJvbGUtaW52ZW50ZQ==".into(),
        biometric: None,
        auto_relock: false,
        iterations: 1,
        extra: Default::default(),
    };
    let mut items: Vec<Item> = (0..250)
        .rev()
        .map(|i| Item {
            blocks: vec![Block {
                text: format!("Contenu inventé numéro {i}"),
                ..Block::default()
            }],
            ..item(
                &format!("note-{i:03}"),
                Some("d"),
                ItemType::Note,
                &format!("Note {i}"),
            )
        })
        .collect();
    items.push(item("d", None, ItemType::Folder, "Dossier"));
    items.push(Item {
        lock_owner_id: Some("c".into()),
        lock: Some(verrou()),
        ..item("c", None, ItemType::Folder, "Coffre")
    });
    items.push(Item {
        lock_owner_id: Some("c".into()),
        encrypted: Some("AAAAAAAAAAAAAAAAAAAAAAAA".into()),
        ..item("s", Some("c"), ItemType::Note, "Secret")
    });
    items.push(Item {
        lock_owner_id: Some("p".into()),
        lock: Some(verrou()),
        encrypted: Some("AAAAAAAAAAAAAAAAAAAAAAAA".into()),
        ..item("p", None, ItemType::Note, "Protégée seule")
    });
    items
}

struct Banc {
    _dossier: Dossier,
    serveur: Serveur,
}

impl Banc {
    fn nouveau() -> Self {
        let dossier = Dossier::nouveau();
        let (magasin, _) = Magasin::ouvrir(Emplacement::dans(&dossier.0)).unwrap();
        magasin
            .modifier(|base| {
                base.extend(donnees());
                Ok::<_, ErreurMagasin>(())
            })
            .unwrap();
        drop(magasin);
        let mut serveur = Serveur::new(
            Registre::standard().unwrap(),
            Contexte::new(Emplacement::dans(&dossier.0)),
        );
        let reponse = serveur
            .traiter_ligne(
                br#"{"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}"#,
            )
            .unwrap();
        let reponse: Value = serde_json::from_str(&reponse).unwrap();
        assert_eq!(
            reponse["result"]["capabilities"]["resources"],
            json!({ "subscribe": false, "listChanged": false })
        );
        Self {
            _dossier: dossier,
            serveur,
        }
    }

    fn envoyer(&mut self, methode: &str, params: Value) -> Value {
        let requete = json!({ "jsonrpc": "2.0", "id": 1, "method": methode, "params": params });
        let reponse = self
            .serveur
            .traiter_ligne(requete.to_string().as_bytes())
            .unwrap();
        serde_json::from_str(&reponse).unwrap()
    }

    fn erreur(&mut self, methode: &str, params: Value) -> (i64, String) {
        let reponse = self.envoyer(methode, params);
        assert!(reponse.get("result").is_none(), "{reponse}");
        (
            reponse["error"]["code"].as_i64().unwrap(),
            reponse["error"]["message"].as_str().unwrap().to_owned(),
        )
    }
}

#[test]
fn liste_paginee_sur_250_notes() {
    let mut banc = Banc::nouveau();
    let mut uris = Vec::new();
    let mut curseur = Value::Null;
    let mut pages = 0;
    loop {
        let reponse = banc.envoyer("resources/list", json!({ "cursor": curseur }));
        let resultat = &reponse["result"];
        let ressources = resultat["resources"].as_array().unwrap();
        pages += 1;
        assert!(ressources.len() <= PAR_PAGE);
        for r in ressources {
            assert_eq!(r["mimeType"], TYPE_MARKDOWN);
            let uri = r["uri"].as_str().unwrap();
            let numero: usize = uri.trim_start_matches("note://note-").parse().unwrap();
            assert_eq!(r["name"], format!("Note {numero}"));
            uris.push(uri.to_owned());
        }
        match resultat.get("nextCursor") {
            Some(suivant) => curseur = suivant.clone(),
            None => break,
        }
    }
    assert_eq!(pages, 3);
    let attendues: Vec<String> = (0..250).map(|i| format!("note://note-{i:03}")).collect();
    assert_eq!(
        uris, attendues,
        "toutes, une seule fois, triées ; ni dossier ni note protégée"
    );

    // Pas de curseur, ou params absents : première page.
    let premiere = banc.envoyer("resources/list", json!({}));
    assert_eq!(
        premiere["result"]["resources"].as_array().unwrap().len(),
        PAR_PAGE
    );
    // Curseur au-delà de la dernière note : page vide, sans suite.
    let vide = banc.envoyer("resources/list", json!({ "cursor": "zzz" }));
    assert_eq!(vide["result"], json!({ "resources": [] }));
    assert_eq!(banc.erreur("resources/list", json!({ "cursor": 3 })).0, -32602);
}

#[test]
fn modele_et_lecture() {
    let mut banc = Banc::nouveau();
    let modeles = banc.envoyer("resources/templates/list", json!({}));
    assert_eq!(
        modeles["result"]["resourceTemplates"][0]["uriTemplate"],
        "note://{id}"
    );

    let lu = banc.envoyer("resources/read", json!({ "uri": "note://note-042" }));
    let contenu = &lu["result"]["contents"][0];
    assert_eq!(contenu["uri"], "note://note-042");
    assert_eq!(contenu["mimeType"], TYPE_MARKDOWN);
    let texte = contenu["text"].as_str().unwrap();
    assert!(
        texte.contains("Note 42") && texte.contains("Contenu inventé numéro 42"),
        "{texte}"
    );
}

#[test]
fn refus_de_lecture() {
    let mut banc = Banc::nouveau();
    for uri in [
        "note://inconnue",
        "note://",
        "note://note-001/x",
        "fichier://note-001",
        "note-001",
        "note://d",
    ] {
        assert_eq!(
            banc.erreur("resources/read", json!({ "uri": uri })),
            (RESSOURCE_INTROUVABLE, MESSAGE_INTROUVABLE.to_owned()),
            "{uri}"
        );
    }
    for uri in ["note://s", "note://p", "note://c"] {
        let reponse = banc.envoyer("resources/read", json!({ "uri": uri }));
        assert_eq!(reponse["error"]["code"], RESSOURCE_INTROUVABLE, "{uri}");
        assert_eq!(reponse["error"]["message"], REFUS_NOTE_PROTEGEE, "{uri}");
        assert!(!reponse.to_string().contains("AAAA"), "aucun contenu");
    }
    assert_eq!(banc.erreur("resources/read", json!({})).0, -32602);
    assert_eq!(banc.erreur("resources/read", json!({ "uri": 5 })).0, -32602);
}
