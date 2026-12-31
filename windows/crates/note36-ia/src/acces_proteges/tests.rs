//! `--autoriser-mot-de-passe` sur des données inventées, par le serveur complet (`tools/call`).

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use note36_core::magasin::{Emplacement, ErreurMagasin, Magasin};
use note36_core::modele::{Block, Item, ItemType};
use note36_core::operations::Operations;
use note36_core::trousseau::Trousseau;
use serde_json::json;

use super::*;
use crate::outils::Registre;
use crate::outils_lecture::REFUS_NOTE_PROTEGEE;
use crate::serveur::Serveur;

/// Mots de passe inventés pour l'essai.
const MDP_COFFRE: &str = "coffre-invente-71";
const MDP_NOTE: &str = "note-seule-inventee-71";
const SECRET: &str = "Texte secret inventé";

/// Dossier temporaire effacé à la fin de l'essai.
struct Dossier(PathBuf);

impl Dossier {
    fn nouveau() -> Self {
        static RANG: AtomicUsize = AtomicUsize::new(0);
        let chemin = std::env::temp_dir().join(format!(
            "note36-ia-proteges-{}-{}",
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

fn item(id: &str, parent: Option<&str>, genre: ItemType, titre: &str, texte: &str) -> Item {
    Item {
        id: id.into(),
        parent_id: parent.map(Into::into),
        genre,
        title: titre.into(),
        blocks: if texte.is_empty() {
            Vec::new()
        } else {
            vec![Block {
                text: texte.into(),
                ..Block::default()
            }]
        },
        ..Item::default()
    }
}

/// Note libre (n) ; coffre (c) avec une note (s) ; note protégée seule (p).
fn preparer(dossier: &Path) {
    let (magasin, _) = Magasin::ouvrir(Emplacement::dans(dossier)).unwrap();
    magasin
        .modifier(|base| {
            base.extend([
                item("n", None, ItemType::Note, "Libre", "Rien de caché."),
                item("c", None, ItemType::Folder, "Coffre", ""),
                item("s", Some("c"), ItemType::Note, "Secret", SECRET),
                item("p", None, ItemType::Note, "Seule", "Autre secret inventé"),
            ]);
            Ok::<_, ErreurMagasin>(())
        })
        .unwrap();
    let trousseau = Trousseau::nouveau();
    let operations = Operations::new(&magasin, &trousseau);
    operations.proteger("c", MDP_COFFRE, false).unwrap();
    operations.proteger("p", MDP_NOTE, false).unwrap();
}

struct Banc {
    dossier: Dossier,
    serveur: Serveur,
}

impl Banc {
    /// Avec l'option (`Some(délai d'oubli)`) ou sans (`None`).
    fn nouveau(oubli: Option<Duration>) -> Self {
        let dossier = Dossier::nouveau();
        preparer(&dossier.0);
        let emplacement = Emplacement::dans(&dossier.0);
        let (registre, contexte) = match oubli {
            Some(oubli) => (
                Registre::standard_avec_mots_de_passe().unwrap(),
                Contexte::avec_mots_de_passe(emplacement, oubli),
            ),
            None => (Registre::standard().unwrap(), Contexte::new(emplacement)),
        };
        let mut serveur = Serveur::new(registre, contexte);
        serveur
            .traiter_ligne(
                r#"{"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-06-18","clientInfo":{"name":"client-essai","version":"1"}}}"#
                    .as_bytes(),
            )
            .unwrap();
        Self { dossier, serveur }
    }

    /// `(isError, texte, réponse JSON complète)`.
    fn appeler(&mut self, outil: &str, arguments: Value) -> (bool, String, String) {
        let requete = json!({
            "jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": { "name": outil, "arguments": arguments },
        });
        let brute = self
            .serveur
            .traiter_ligne(requete.to_string().as_bytes())
            .unwrap();
        let reponse: Value = serde_json::from_str(&brute).unwrap();
        let resultat = &reponse["result"];
        assert!(resultat.is_object(), "{reponse}");
        (
            resultat["isError"].as_bool().unwrap(),
            resultat["content"][0]["text"].as_str().unwrap().to_owned(),
            brute,
        )
    }

    fn reussir(&mut self, outil: &str, arguments: Value) -> String {
        let (erreur, texte, brute) = self.appeler(outil, arguments);
        assert!(!erreur, "{texte}");
        brute
    }

    fn refuser(&mut self, outil: &str, arguments: Value) -> String {
        let (erreur, texte, brute) = self.appeler(outil, arguments);
        assert!(erreur, "{brute}");
        assert!(
            !brute.contains(MDP_COFFRE) && !brute.contains(MDP_NOTE),
            "{brute}"
        );
        texte
    }

    fn items(&self) -> Vec<Item> {
        let (magasin, _) = Magasin::ouvrir(Emplacement::dans(&self.dossier.0)).unwrap();
        magasin.lire().unwrap().as_ref().clone()
    }

    /// Tous les fichiers du dossier des données, mis bout à bout (36note.json, journal de l'IA…).
    fn tout_le_disque(&self) -> String {
        fn parcourir(chemin: &Path, texte: &mut String) {
            for entree in std::fs::read_dir(chemin).unwrap().flatten() {
                let chemin = entree.path();
                if chemin.is_dir() {
                    parcourir(&chemin, texte);
                } else {
                    texte.push_str(&String::from_utf8_lossy(&std::fs::read(&chemin).unwrap()));
                }
            }
        }
        let mut texte = String::new();
        parcourir(&self.dossier.0, &mut texte);
        texte
    }
}

/// Le contenu en clair de la note `id`, déchiffré à part avec `mot_de_passe`.
fn en_clair(items: &[Item], porteur: &str, id: &str, mot_de_passe: &str) -> String {
    let verrou = items
        .iter()
        .find(|i| i.id == porteur)
        .unwrap()
        .lock
        .clone()
        .unwrap();
    let trousseau = Trousseau::nouveau();
    trousseau.ouvrir(
        porteur,
        note36_core::chiffrement::verifier(&verrou, mot_de_passe).unwrap(),
    );
    let note = items.iter().find(|i| i.id == id).unwrap();
    trousseau
        .blocs_de(note)
        .unwrap()
        .iter()
        .map(|b| b.text.as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn sans_l_option_aucun_schema_ni_appel_avec_mot_de_passe() {
    for outil in Registre::standard().unwrap().outils() {
        assert!(
            outil.schema()["properties"].get(CHAMP_MOT_DE_PASSE).is_none(),
            "{}",
            outil.nom()
        );
    }
    let mut banc = Banc::nouveau(None);
    assert!(!banc.serveur.contexte().mots_de_passe_autorises());
    let texte = banc.refuser("lire_note", json!({ "id": "s", "mot_de_passe": MDP_COFFRE }));
    assert!(texte.contains("champ inconnu"), "{texte}");
    // Rien n'a été ouvert : la note reste refusée.
    let texte = banc.refuser("lire_note", json!({ "id": "s" }));
    assert_eq!(texte, REFUS_NOTE_PROTEGEE);
}

#[test]
fn avec_l_option_seuls_les_outils_de_contenu_acceptent_le_mot_de_passe() {
    let registre = Registre::standard_avec_mots_de_passe().unwrap();
    let mut noms = Vec::new();
    for outil in registre.outils() {
        let accepte = outil.schema()["properties"].get(CHAMP_MOT_DE_PASSE).is_some();
        assert_eq!(
            accepte,
            OUTILS_AVEC_MOT_DE_PASSE.contains(&outil.nom()),
            "{}",
            outil.nom()
        );
        noms.push(outil.nom());
        // Jamais obligatoire.
        let obligatoires = outil.schema()["required"].clone();
        assert!(
            !obligatoires
                .as_array()
                .unwrap()
                .contains(&json!(CHAMP_MOT_DE_PASSE))
        );
    }
    // Même liste, même ordre que sans l'option ; chaque nom de la liste existe.
    let standard: Vec<_> = Registre::standard().unwrap().outils().map(|o| o.nom()).collect();
    assert_eq!(noms, standard);
    assert!(OUTILS_AVEC_MOT_DE_PASSE.iter().all(|n| standard.contains(n)));
}

#[test]
fn lire_chercher_et_ecrire_avec_le_mot_de_passe() {
    let mut banc = Banc::nouveau(Some(Duration::from_secs(60)));
    assert_eq!(
        banc.refuser("lire_note", json!({ "id": "s" })),
        REFUS_NOTE_PROTEGEE
    );
    // Mauvais mot de passe : refus sans écho (le mot de passe de l'autre note n'ouvre rien).
    let texte = banc.refuser("lire_note", json!({ "id": "s", "mot_de_passe": MDP_NOTE }));
    assert_eq!(texte, REFUS_MOT_DE_PASSE);
    let texte = banc.refuser("lire_note", json!({ "id": "s", "mot_de_passe": "faux-invente" }));
    assert_eq!(texte, REFUS_MOT_DE_PASSE);
    assert!(!texte.contains("faux-invente"));

    let lu = banc.reussir("lire_note", json!({ "id": "s", "mot_de_passe": MDP_COFFRE }));
    assert!(lu.contains(SECRET), "{lu}");
    // La clé reste en mémoire : plus besoin du mot de passe.
    let lu = banc.reussir("lire_note", json!({ "id": "s", "format": "blocs" }));
    assert!(lu.contains(SECRET), "{lu}");
    let liste = banc.reussir("lister", json!({ "dossier": "c" }));
    assert!(liste.contains("\"s\""), "{liste}");
    let trouve = banc.reussir("rechercher", json!({ "texte": "secret invente" }));
    assert!(trouve.contains("\"s\"") && trouve.contains("extrait"), "{trouve}");
    // L'autre coffre reste fermé.
    assert_eq!(
        banc.refuser("lire_note", json!({ "id": "p" })),
        REFUS_NOTE_PROTEGEE
    );
    assert!(!trouve.contains("Autre secret"));

    // Écritures : chiffrées sur le disque.
    banc.reussir(
        "ajouter_a_la_note",
        json!({ "id": "s", "texte": "Ajout confidentiel" }),
    );
    let cree = banc.reussir(
        "creer_note",
        json!({ "titre": "Neuve", "contenu": "Contenu neuf confidentiel", "dossier": "c" }),
    );
    banc.reussir(
        "remplacer_texte",
        json!({ "id": "s", "chercher": "Ajout", "remplacer": "Complément" }),
    );
    banc.reussir(
        "mettre_en_forme",
        json!({ "id": "s", "cible": { "texte": "secret" }, "attributs": { "gras": true } }),
    );
    banc.reussir(
        "inserer_tableau",
        json!({ "id": "s", "lignes": [["Case confidentielle"]] }),
    );
    let items = banc.items();
    let id_neuve = items.iter().find(|i| i.title == "Neuve").unwrap().id.clone();
    assert!(cree.contains(&id_neuve));
    for id in ["s", id_neuve.as_str()] {
        let note = items.iter().find(|i| i.id == id).unwrap();
        assert!(
            note.encrypted.is_some() && note.blocks.is_empty(),
            "{id} en clair"
        );
        assert_eq!(note.lock_owner_id.as_deref(), Some("c"));
    }
    let s = en_clair(&items, "c", "s", MDP_COFFRE);
    assert!(s.contains(SECRET) && s.contains("Complément confidentiel"), "{s}");
    assert!(en_clair(&items, "c", &id_neuve, MDP_COFFRE).contains("Contenu neuf confidentiel"));
    let disque = banc.tout_le_disque();
    for cache in [
        MDP_COFFRE,
        MDP_NOTE,
        "faux-invente",
        SECRET,
        "confidentiel",
        "Case confidentielle",
    ] {
        assert!(
            !disque.contains(cache),
            "« {cache} » écrit en clair sur le disque"
        );
    }
    let tableau = banc.reussir("lire_tableau", json!({ "id": "s" }));
    assert!(tableau.contains("Case confidentielle"), "{tableau}");
}

#[test]
fn note_protegee_seule_et_outils_d_organisation() {
    let mut banc = Banc::nouveau(Some(Duration::from_secs(60)));
    // Le mot de passe du coffre n'ouvre pas la note seule, et inversement.
    assert_eq!(
        banc.refuser("lire_note", json!({ "id": "p", "mot_de_passe": MDP_COFFRE })),
        REFUS_MOT_DE_PASSE
    );
    let lu = banc.reussir("lire_note", json!({ "id": "p", "mot_de_passe": MDP_NOTE }));
    assert!(lu.contains("Autre secret inventé"), "{lu}");
    assert_eq!(
        banc.refuser("lire_note", json!({ "id": "s" })),
        REFUS_NOTE_PROTEGEE
    );
    // Renommer, déplacer, supprimer : jamais sur un élément protégé, même ouvert.
    banc.refuser("renommer", json!({ "id": "p", "titre": "Autre" }));
    banc.refuser("supprimer", json!({ "id": "p" }));
    // Sur une note libre, le mot de passe est sans effet.
    let lu = banc.reussir(
        "lire_note",
        json!({ "id": "n", "mot_de_passe": "quelconque-invente" }),
    );
    assert!(lu.contains("Rien de caché."));
}

#[test]
fn cle_oubliee_apres_le_delai_sans_usage() {
    let mut banc = Banc::nouveau(Some(Duration::from_millis(1500)));
    banc.reussir("lire_note", json!({ "id": "s", "mot_de_passe": MDP_COFFRE }));
    // Chaque usage repousse l'oubli : 2 s après l'ouverture, encore lisible.
    for _ in 0..2 {
        std::thread::sleep(Duration::from_millis(1000));
        banc.reussir("lire_note", json!({ "id": "s" }));
    }
    // Puis sans usage au-delà du délai : oubliée (par le fil de veille).
    std::thread::sleep(Duration::from_millis(2500));
    assert!(banc.serveur.contexte().trousseau().ids_ouverts().is_empty());
    assert_eq!(
        banc.refuser("lire_note", json!({ "id": "s" })),
        REFUS_NOTE_PROTEGEE
    );
}

/// L'utilisateur change le mot de passe du coffre dans l'application pendant que le connecteur
/// tient encore l'ancienne clé : le coffre est de nouveau protégé pour l'IA, qui n'y crée pas de
/// note que plus personne ne pourrait lire.
#[test]
fn mot_de_passe_change_dans_l_application() {
    const NOUVEAU: &str = "coffre-change-invente-71";
    let mut banc = Banc::nouveau(Some(Duration::from_secs(60)));
    banc.reussir("lire_note", json!({ "id": "s", "mot_de_passe": MDP_COFFRE }));
    {
        let (magasin, _) = Magasin::ouvrir(Emplacement::dans(&banc.dossier.0)).unwrap();
        Operations::new(&magasin, &Trousseau::nouveau())
            .changer_mot_de_passe("c", MDP_COFFRE, NOUVEAU)
            .unwrap();
    }
    let avant = banc.items();
    let liste = banc.reussir("lister", json!({ "profondeur": 3 }));
    assert!(
        !liste.contains("Secret"),
        "titres du coffre encore montrés : {liste}"
    );
    assert_eq!(
        banc.refuser("lire_note", json!({ "id": "s" })),
        REFUS_NOTE_PROTEGEE
    );
    assert_eq!(
        banc.refuser(
            "creer_note",
            json!({ "titre": "Perdue", "contenu": "texte", "dossier": "c" })
        ),
        crate::outils_lecture::REFUS_DOSSIER_PROTEGE
    );
    assert_eq!(banc.items(), avant);
    let lu = banc.reussir("lire_note", json!({ "id": "s", "mot_de_passe": NOUVEAU }));
    assert!(lu.contains(SECRET), "{lu}");
}
