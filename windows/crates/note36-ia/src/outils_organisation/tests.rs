//! Outils d'organisation sur des données inventées, par le serveur complet (`tools/call`).

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use note36_core::corbeille::Corbeille;
use note36_core::journal_ia::{JournalIa, Ligne};
use note36_core::magasin::{Emplacement, ErreurMagasin, Magasin};
use note36_core::modele::{Block, BlockType, ItemType, LockInfo, TableData};

use super::*;
use crate::outils::Registre;
use crate::serveur::Serveur;

struct Dossier(PathBuf);

impl Dossier {
    fn nouveau() -> Self {
        static RANG: AtomicUsize = AtomicUsize::new(0);
        let chemin = std::env::temp_dir().join(format!(
            "note36-ia-organisation-{}-{}",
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

fn paragraphe(texte: &str) -> Block {
    Block {
        text: texte.into(),
        ..Block::default()
    }
}

/// A (dossier) ─ B (dossier) ─ n1 ; n2 à la racine (paragraphe + tableau) ; coffre c ─ s.
fn donnees() -> Vec<Item> {
    let verrou = LockInfo {
        salt: "c2VsLWludmVudGU=".into(),
        check: "Y29udHJvbGUtaW52ZW50ZQ==".into(),
        biometric: None,
        auto_relock: false,
        iterations: 1,
        extra: Default::default(),
    };
    vec![
        item("A", None, ItemType::Folder, "Alpha"),
        item("B", Some("A"), ItemType::Folder, "Bêta"),
        Item {
            blocks: vec![paragraphe("note un")],
            ..item("n1", Some("B"), ItemType::Note, "Note un")
        },
        Item {
            blocks: vec![
                paragraphe("Le chat dort. Le Chat mange."),
                Block {
                    genre: BlockType::Table,
                    table: Some(TableData {
                        rows: vec![vec!["chat".into(), "chien".into()]],
                        ..TableData::default()
                    }),
                    ..Block::default()
                },
            ],
            ..item("n2", None, ItemType::Note, "Animaux")
        },
        Item {
            lock_owner_id: Some("c".into()),
            lock: Some(verrou),
            ..item("c", None, ItemType::Folder, "Coffre")
        },
        Item {
            lock_owner_id: Some("c".into()),
            encrypted: Some("AAAAAAAAAAAAAAAAAAAAAAAAAAAA".into()),
            ..item("s", Some("c"), ItemType::Note, "Secret")
        },
    ]
}

struct Banc {
    dossier: Dossier,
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
        serveur
            .traiter_ligne(
                br#"{"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-06-18","clientInfo":{"name":"essai","version":"1"}}}"#,
            )
            .unwrap();
        Self { dossier, serveur }
    }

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

    /// Les refus communs : élément protégé, inconnu, champ en trop.
    fn refus_communs(&mut self, outil: &str, arguments: Value) {
        let avec = |id: &str| {
            let mut a = arguments.clone();
            a["id"] = id.into();
            a
        };
        assert_eq!(self.refuser(outil, avec("c")), REFUS_ELEMENT_PROTEGE, "{outil}");
        // Un élément d'un coffre fermé n'existe pas pour le connecteur.
        assert!(self.refuser(outil, avec("s")).contains("introuvable"), "{outil}");
        assert!(self.refuser(outil, avec("x")).contains("introuvable"), "{outil}");
        let mut en_trop = avec("n1");
        en_trop["en_trop"] = true.into();
        assert!(
            self.refuser(outil, en_trop)
                .starts_with("Arguments non conformes"),
            "{outil}"
        );
    }
}

// ---------------------------------------------------------------- creer_dossier

#[test]
fn creer_un_dossier() {
    let mut banc = Banc::nouveau();
    let cree = banc.reussir(
        "creer_dossier",
        json!({ "titre": "Projets", "parent": "A", "couleur": 5 }),
    );
    let id = cree["id"].as_str().unwrap();
    let dossier = banc.element(id).unwrap();
    assert!(dossier.est_dossier());
    assert_eq!(
        (dossier.parent_id.as_deref(), dossier.color_index),
        (Some("A"), 5)
    );
    let lignes = banc.journal();
    assert_eq!(
        (lignes[0].outil.as_str(), lignes[0].cible.as_str()),
        ("creer_dossier", id)
    );
    assert!(lignes[0].avant.is_none());

    assert_eq!(
        banc.refuser("creer_dossier", json!({ "titre": "x", "parent": "c" })),
        REFUS_DOSSIER_PROTEGE
    );
    assert!(
        banc.refuser("creer_dossier", json!({ "titre": "x", "parent": "n1" }))
            .contains("pas un dossier")
    );
    assert!(
        banc.refuser("creer_dossier", json!({ "titre": "x", "parent": "s" }))
            .contains("introuvable")
    );
    for arguments in [
        json!({ "titre": "x", "couleur": 29 }),
        json!({ "titre": "x", "couleur": -1 }),
        json!({}),
    ] {
        assert!(
            banc.refuser("creer_dossier", arguments)
                .starts_with("Arguments non conformes")
        );
    }
    assert_eq!(banc.journal().len(), 1);
}

// ---------------------------------------------------------------- renommer, colorer, epingler

#[test]
fn renommer_colorer_epingler() {
    let mut banc = Banc::nouveau();
    let avant = banc.element("n1").unwrap();
    banc.reussir("renommer", json!({ "id": "n1", "titre": "  Nouveau titre\n" }));
    let renomme = banc.element("n1").unwrap();
    assert_eq!(renomme.title, "Nouveau titre");
    let ligne = &banc.journal()[0];
    assert_eq!(
        (ligne.avant.as_ref(), ligne.apres.as_ref()),
        (Some(&avant), Some(&renomme))
    );

    banc.reussir("colorer", json!({ "id": "A", "couleur": 28 }));
    assert_eq!(banc.element("A").unwrap().color_index, 28);

    assert_eq!(
        banc.reussir("epingler", json!({ "id": "n2", "valeur": true }))["change"],
        true
    );
    assert!(banc.element("n2").unwrap().pinned);
    // Idempotent : rien d'écrit, rien de journalisé.
    let lignes = banc.journal().len();
    assert_eq!(
        banc.reussir("epingler", json!({ "id": "n2", "valeur": true }))["change"],
        false
    );
    assert_eq!(banc.journal().len(), lignes);
    banc.reussir("epingler", json!({ "id": "n2", "valeur": false }));
    assert!(!banc.element("n2").unwrap().pinned);
    assert_eq!(banc.journal().len(), lignes + 1);

    banc.refus_communs("renommer", json!({ "titre": "x" }));
    banc.refus_communs("colorer", json!({ "couleur": 1 }));
    banc.refus_communs("epingler", json!({ "valeur": true }));
    assert!(
        banc.refuser("colorer", json!({ "id": "A", "couleur": 29 }))
            .starts_with("Arguments non conformes")
    );
    assert!(
        banc.refuser("epingler", json!({ "id": "A", "valeur": "oui" }))
            .starts_with("Arguments non conformes")
    );
}

// ---------------------------------------------------------------- deplacer

#[test]
fn deplacer_et_ses_refus() {
    let mut banc = Banc::nouveau();
    banc.reussir("deplacer", json!({ "id": "n1", "dossier": "A" }));
    assert_eq!(banc.element("n1").unwrap().parent_id.as_deref(), Some("A"));
    banc.reussir("deplacer", json!({ "id": "B", "dossier": null }));
    assert_eq!(banc.element("B").unwrap().parent_id, None);
    assert!(banc.journal()[0].resume.contains("racine"));

    banc.reussir("deplacer", json!({ "id": "B", "dossier": "A" }));
    for cible in ["A", "B"] {
        assert_eq!(
            banc.refuser("deplacer", json!({ "id": "A", "dossier": cible })),
            REFUS_CYCLE
        );
    }
    assert_eq!(
        banc.refuser("deplacer", json!({ "id": "c", "dossier": "A" })),
        REFUS_DEPLACER_PROTEGE
    );
    assert_eq!(
        banc.refuser("deplacer", json!({ "id": "n2", "dossier": "c" })),
        REFUS_DOSSIER_PROTEGE
    );
    assert!(
        banc.refuser("deplacer", json!({ "id": "n2", "dossier": "n1" }))
            .contains("pas un dossier")
    );
    assert!(
        banc.refuser("deplacer", json!({ "id": "x", "dossier": null }))
            .contains("introuvable")
    );
    assert!(
        banc.refuser("deplacer", json!({ "id": "n2" }))
            .starts_with("Arguments non conformes")
    );
    assert!(
        banc.refuser("deplacer", json!({ "id": "n2", "dossier": 3 }))
            .starts_with("Arguments non conformes")
    );
    assert_eq!(banc.element("n2").unwrap().parent_id, None, "rien n'a bougé");
}

// ---------------------------------------------------------------- supprimer

#[test]
fn supprimer_envoie_a_la_corbeille() {
    let mut banc = Banc::nouveau();
    let avant = banc.element("A").unwrap();
    let (erreur, texte, structure) = banc.appeler("supprimer", json!({ "id": "A" }));
    assert!(!erreur);
    assert_eq!(texte, REPONSE_CORBEILLE);
    assert!(banc.element("A").is_none() && banc.element("n1").is_none());
    let corbeille = banc.application().lire_fichier::<Corbeille>().unwrap().valeur;
    assert_eq!(corbeille.entrees.len(), 1);
    assert_eq!(corbeille.entrees[0].origine, Origine::Ia);
    assert_eq!(
        structure["entreeCorbeille"],
        corbeille.entrees[0].id_entree.as_str()
    );
    let ligne = &banc.journal()[0];
    assert_eq!(ligne.avant.as_ref(), Some(&avant));
    assert!(ligne.apres.is_none());
    assert_eq!(
        ligne.id_entree_corbeille.as_deref(),
        Some(corbeille.entrees[0].id_entree.as_str())
    );

    // L'application annule : tout revient.
    let application = banc.application();
    let trousseau = Trousseau::nouveau();
    Operations::new(&application, &trousseau)
        .annuler(&ligne.id)
        .unwrap();
    // Restauré, il est un changement pour la synchronisation : sa date avance.
    let attendu = Item {
        updated_at: avant.updated_at + 1,
        ..avant
    };
    assert_eq!(banc.element("A").unwrap(), attendu);
    assert!(banc.element("n1").is_some());

    banc.refus_communs("supprimer", json!({}));
    assert!(banc.element("c").is_some());
}

// ---------------------------------------------------------------- remplacer_texte

#[test]
fn remplacer_du_texte() {
    let mut banc = Banc::nouveau();
    let tout = banc.reussir(
        "remplacer_texte",
        json!({ "id": "n2", "chercher": "chat", "remplacer": "loup" }),
    );
    assert_eq!(tout["remplacements"], 2, "casse respectée : « Chat » reste");
    let note = banc.element("n2").unwrap();
    assert_eq!(note.blocks[0].text, "Le loup dort. Le Chat mange.");
    assert_eq!(
        note.blocks[1].table.as_ref().unwrap().rows[0][0],
        "loup",
        "cellules comprises"
    );
    let ligne = &banc.journal()[0];
    assert!(ligne.resume.contains("2 remplacements") && !ligne.resume.contains("loup"));

    let un = banc.reussir(
        "remplacer_texte",
        json!({ "id": "n2", "chercher": "LE", "remplacer": "Un", "tout": false, "casse": false }),
    );
    assert_eq!(un["remplacements"], 1);
    assert_eq!(
        banc.element("n2").unwrap().blocks[0].text,
        "Un loup dort. Le Chat mange."
    );

    // Aucune occurrence : pas une erreur, rien de journalisé.
    let lignes = banc.journal().len();
    assert_eq!(
        banc.reussir(
            "remplacer_texte",
            json!({ "id": "n2", "chercher": "girafe", "remplacer": "x" })
        )["remplacements"],
        0
    );
    assert_eq!(banc.journal().len(), lignes);

    assert!(
        banc.refuser(
            "remplacer_texte",
            json!({ "id": "A", "chercher": "a", "remplacer": "b" })
        )
        .contains("dossier")
    );
    banc.refus_communs("remplacer_texte", json!({ "chercher": "a", "remplacer": "b" }));
    assert!(
        banc.refuser(
            "remplacer_texte",
            json!({ "id": "n2", "chercher": "", "remplacer": "b" })
        )
        .starts_with("Arguments non conformes")
    );
}

#[test]
fn outils_d_organisation_enregistres() {
    let registre = Registre::standard().unwrap();
    for nom in [
        "creer_dossier",
        "renommer",
        "colorer",
        "epingler",
        "deplacer",
        "supprimer",
        "remplacer_texte",
    ] {
        let outil = registre.chercher(nom).unwrap();
        let schema = outil.schema().to_string().to_lowercase();
        assert!(!schema.contains("passe") && !schema.contains("password"), "{nom}");
    }
}
