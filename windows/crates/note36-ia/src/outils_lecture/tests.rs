//! Outils de lecture sur des données inventées, par le serveur complet (`tools/call`).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use note36_core::magasin::{Emplacement, ErreurMagasin, Magasin};
use note36_core::modele::{Block, BlockType, ItemType, LockInfo};

use super::*;
use crate::outils::Registre;
use crate::serveur::Serveur;

/// Texte rangé (à tort, en clair) dans des notes protégées : ne doit jamais sortir.
const FUITE: &str = "texte-qui-ne-doit-jamais-sortir";

/// Dossier temporaire effacé à la fin de l'essai.
struct Dossier(PathBuf);

impl Dossier {
    fn nouveau() -> Self {
        static RANG: AtomicUsize = AtomicUsize::new(0);
        let chemin = std::env::temp_dir().join(format!(
            "note36-ia-lecture-{}-{}",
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

fn verrou() -> Option<LockInfo> {
    Some(LockInfo {
        salt: "c2VsLWludmVudGU=".into(),
        check: "Y29udHJvbGUtaW52ZW50ZQ==".into(),
        biometric: None,
        auto_relock: false,
        iterations: 1,
        extra: Default::default(),
    })
}

fn texte(t: &str) -> Block {
    Block {
        text: t.into(),
        ..Block::default()
    }
}

fn item(id: &str, parent: Option<&str>, genre: ItemType, titre: &str) -> Item {
    Item {
        id: id.into(),
        parent_id: parent.map(Into::into),
        genre,
        title: titre.into(),
        updated_at: 1_800_000_000_000,
        ..Item::default()
    }
}

/// Travail ─ Archives ─ Vieille note ; Travail ─ Compte rendu ; Coffre (protégé) ─ Secret ;
/// Idées (épinglée, expirante) ; Note protégée (seule).
fn donnees() -> Vec<Item> {
    use ItemType::{Folder, Note};
    vec![
        item("d1", None, Folder, "Travail"),
        Item {
            blocks: vec![
                texte("Réunion de lundi : budget validé."),
                Block {
                    genre: BlockType::Bullet,
                    text: "premier point\nsecond point".into(),
                    ..Block::default()
                },
            ],
            ..item("n1", Some("d1"), Note, "Compte rendu")
        },
        item("d2", Some("d1"), Folder, "Archives"),
        Item {
            blocks: vec![texte("Ancien budget.")],
            ..item("n2", Some("d2"), Note, "Vieille note")
        },
        Item {
            lock_owner_id: Some("c".into()),
            lock: verrou(),
            ..item("c", None, Folder, "Coffre")
        },
        Item {
            lock_owner_id: Some("c".into()),
            encrypted: Some("AAAAAAAAAAAAAAAAAAAAAAAAAAAA".into()),
            blocks: vec![texte(FUITE)],
            ..item("s", Some("c"), Note, "Secret budget")
        },
        Item {
            pinned: true,
            color_index: 3,
            expires_at: Some(1_900_000_000_000),
            blocks: vec![texte("Une idée de budget.")],
            ..item("n3", None, Note, "Idées")
        },
        Item {
            lock_owner_id: Some("p".into()),
            lock: verrou(),
            encrypted: Some("AAAAAAAAAAAAAAAAAAAAAAAAAAAA".into()),
            blocks: vec![texte(FUITE)],
            ..item("p", None, Note, "Note protégée budget")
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
        let reponse = serveur
            .traiter_ligne(
                br#"{"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-06-18","clientInfo":{"name":"essai","version":"1"}}}"#,
            )
            .unwrap();
        assert!(reponse.contains("protocolVersion"));
        Self { dossier, serveur }
    }

    /// `tools/call` ; rend (isError, texte, structuredContent).
    fn appeler(&mut self, outil: &str, arguments: Value) -> (bool, String, Value) {
        let requete = json!({
            "jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": { "name": outil, "arguments": arguments },
        });
        let reponse = self
            .serveur
            .traiter_ligne(requete.to_string().as_bytes())
            .unwrap();
        assert!(!reponse.contains(FUITE), "fuite dans {reponse}");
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
}

/// `[titre, [enfants…]]` d'un arbre rendu par `lister`.
fn titres(elements: &Value) -> Vec<Value> {
    elements
        .as_array()
        .unwrap()
        .iter()
        .map(|e| match e.get("enfants") {
            Some(enfants) => json!([e["titre"], titres(enfants)]),
            None => e["titre"].clone(),
        })
        .collect()
}

/// Contenu de chaque fichier du dossier (le fichier de verrou mis à part).
fn empreintes(dossier: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut resultat = BTreeMap::new();
    let mut a_voir = vec![dossier.to_path_buf()];
    while let Some(courant) = a_voir.pop() {
        for entree in std::fs::read_dir(&courant).unwrap().flatten() {
            let chemin = entree.path();
            if chemin.is_dir() {
                a_voir.push(chemin);
            // Verrou et présence (FR-124) : fichiers vides, sans aucune donnée.
            } else if chemin
                .file_name()
                .is_some_and(|n| n != "36note.lock" && n != "36note.presence")
            {
                let octets = std::fs::read(&chemin).unwrap();
                resultat.insert(chemin, octets);
            }
        }
    }
    resultat
}

// ---------------------------------------------------------------- lister

#[test]
fn lister_l_arborescence() {
    let mut banc = Banc::nouveau();
    let arbre = banc.reussir("lister", json!({}));
    assert_eq!(arbre["profondeur"], 3);
    assert_eq!(
        titres(&arbre["elements"]),
        [
            json!("Coffre"),
            json!(["Travail", [["Archives", ["Vieille note"]], "Compte rendu"]]),
            json!("Idées"),
            json!("Note protégée budget"),
        ]
    );
    let elements = arbre["elements"].as_array().unwrap();
    assert_eq!(
        elements[0],
        json!({
            "id": "c", "type": "dossier", "titre": "Coffre", "couleur": 0, "epingle": false,
            "modifie": "2027-01-15T08:00:00Z", "expire": null, "protege": true,
            "verrouille": true, "dossiers": null, "notes": null,
        }),
        "contenu du coffre ni listé ni compté"
    );
    let travail = &elements[1];
    assert_eq!(
        (travail["dossiers"].clone(), travail["notes"].clone()),
        (json!(1), json!(1))
    );
    assert_eq!(
        elements[2],
        json!({
            "id": "n3", "type": "note", "titre": "Idées", "couleur": 3, "epingle": true,
            "modifie": "2027-01-15T08:00:00Z", "expire": "2030-03-17T17:46:40Z",
            "protege": false, "verrouille": false,
        })
    );
    assert_eq!(elements[3]["protege"], true);
    assert!(!arbre.to_string().contains("Secret"), "rien d'un coffre fermé");

    // Profondeur 1 : les comptes, pas les enfants.
    let court = banc.reussir("lister", json!({ "profondeur": 1 }));
    assert_eq!(court["elements"][1]["notes"], 1);
    assert!(court["elements"][1].get("enfants").is_none());

    // Depuis un dossier.
    let sous = banc.reussir("lister", json!({ "dossier": "d1", "profondeur": 2 }));
    assert_eq!(sous["dossier"], json!({ "id": "d1", "titre": "Travail" }));
    assert_eq!(
        titres(&sous["elements"]),
        [json!(["Archives", ["Vieille note"]]), json!("Compte rendu")]
    );
}

#[test]
fn lister_refuse() {
    let mut banc = Banc::nouveau();
    assert_eq!(
        banc.refuser("lister", json!({ "dossier": "c" })),
        REFUS_DOSSIER_PROTEGE
    );
    assert!(
        banc.refuser("lister", json!({ "dossier": "inconnu" }))
            .contains("introuvable")
    );
    // Un élément d'un coffre fermé ne se distingue pas d'un inconnu.
    assert!(
        banc.refuser("lister", json!({ "dossier": "s" }))
            .contains("introuvable")
    );
    assert!(
        banc.refuser("lister", json!({ "dossier": "n1" }))
            .contains("lire_note")
    );
    for arguments in [
        json!({ "profondeur": 0 }),
        json!({ "profondeur": 21 }),
        json!({ "en_trop": true }),
        json!({ "dossier": 3 }),
    ] {
        assert!(
            banc.refuser("lister", arguments)
                .starts_with("Arguments non conformes")
        );
    }
}

// ---------------------------------------------------------------- lire_note

#[test]
fn lire_une_note_en_markdown_et_en_blocs() {
    let mut banc = Banc::nouveau();
    let (erreur, texte, structure) = banc.appeler("lire_note", json!({ "id": "n1" }));
    assert!(!erreur);
    assert_eq!(
        texte,
        "# Compte rendu\n\n_36Note — 15/01/2027 09:00_\n\nRéunion de lundi : budget validé.\n\n\
         - premier point\n- second point\n"
    );
    assert_eq!(structure["contenu"], texte);
    assert_eq!(structure["format"], "markdown");

    let blocs = banc.reussir("lire_note", json!({ "id": "n1", "format": "blocs" }));
    assert_eq!(blocs["format"], "blocs");
    assert_eq!(blocs["blocs"][1]["type"], "BULLET");
    assert_eq!(blocs["blocs"][0]["text"], "Réunion de lundi : budget validé.");
}

#[test]
fn lire_note_refuse_protegees_dossiers_inconnues() {
    let mut banc = Banc::nouveau();
    for id in ["s", "p", "c"] {
        for format in ["markdown", "blocs"] {
            assert_eq!(
                banc.refuser("lire_note", json!({ "id": id, "format": format })),
                REFUS_NOTE_PROTEGEE,
                "{id}"
            );
        }
    }
    assert!(
        banc.refuser("lire_note", json!({ "id": "d1" }))
            .contains("lister")
    );
    assert!(
        banc.refuser("lire_note", json!({ "id": "x" }))
            .contains("introuvable")
    );
    for arguments in [
        json!({}),
        json!({ "id": "n1", "format": "html" }),
        json!({ "id": "n1", "mot_de_passe": "x" }),
    ] {
        assert!(
            banc.refuser("lire_note", arguments)
                .starts_with("Arguments non conformes")
        );
    }
}

// ---------------------------------------------------------------- rechercher

#[test]
fn rechercher_dans_les_notes() {
    let mut banc = Banc::nouveau();
    let trouve = banc.reussir("rechercher", json!({ "texte": "BUDGET" }));
    let ids: Vec<&str> = trouve["resultats"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["id"].as_str().unwrap())
        .collect();
    // La note protégée seule : par son titre, sans extrait ; celle du coffre fermé : jamais.
    assert!(ids.contains(&"p") && !ids.contains(&"s"), "{ids:?}");
    assert_eq!(ids[0], "p", "titre correspondant d'abord");
    let protegee = &trouve["resultats"][0];
    assert_eq!(
        (protegee["extrait"].clone(), protegee["occurrences"].clone()),
        (Value::Null, json!(1))
    );
    let compte = trouve["resultats"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"] == "n1")
        .unwrap();
    assert_eq!(compte["chemin"], json!(["Travail"]));
    assert!(compte["extrait"].as_str().unwrap().contains("budget validé"));
    assert_eq!(trouve["nombre"], ids.len());

    let sous = banc.reussir("rechercher", json!({ "texte": "budget", "dossier": "d2" }));
    assert_eq!(sous["resultats"][0]["id"], "n2");
    assert_eq!(sous["nombre"], 1);
    let un = banc.reussir("rechercher", json!({ "texte": "budget", "limite": 1 }));
    assert_eq!(un["nombre"], 1);
    let rien = banc.reussir("rechercher", json!({ "texte": FUITE }));
    assert_eq!(rien["nombre"], 0);

    assert_eq!(
        banc.refuser("rechercher", json!({ "texte": "budget", "dossier": "c" })),
        REFUS_DOSSIER_PROTEGE
    );
    assert!(
        banc.refuser("rechercher", json!({ "texte": "a", "dossier": "x" }))
            .contains("introuvable")
    );
    assert!(
        banc.refuser("rechercher", json!({ "texte": "   " }))
            .contains("vide")
    );
    for arguments in [
        json!({ "texte": "" }),
        json!({ "texte": "a", "limite": 101 }),
        json!({ "texte": "a", "limite": 0 }),
        json!({ "texte": "a", "en_trop": 1 }),
    ] {
        assert!(
            banc.refuser("rechercher", arguments)
                .starts_with("Arguments non conformes")
        );
    }
}

// ---------------------------------------------------------------- rien n'est écrit

#[test]
fn aucun_outil_de_lecture_n_ecrit() {
    let mut banc = Banc::nouveau();
    let avant = empreintes(&banc.dossier.0);
    assert!(!avant.is_empty());
    banc.reussir("lister", json!({ "profondeur": 20 }));
    banc.reussir("lire_note", json!({ "id": "n1" }));
    banc.reussir("lire_note", json!({ "id": "n1", "format": "blocs" }));
    banc.refuser("lire_note", json!({ "id": "s" }));
    banc.reussir("rechercher", json!({ "texte": "budget" }));
    assert_eq!(empreintes(&banc.dossier.0), avant);
    assert!(!banc.dossier.0.join("ia-journal.jsonl").exists());
}

#[test]
fn schemas_sans_mot_de_passe() {
    let registre = Registre::standard().unwrap();
    for nom in ["lister", "lire_note", "rechercher"] {
        let outil = registre.chercher(nom).unwrap();
        let schema = outil.schema().to_string().to_lowercase();
        assert!(!schema.contains("passe") && !schema.contains("password"), "{nom}");
    }
}
