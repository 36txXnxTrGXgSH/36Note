//! Cible téléphone contre un faux téléphone (données inventées), outil par outil.

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use note36_core::journal_ia::{ErreurJournal, JournalIa};
use note36_core::magasin::{Emplacement, Magasin};
use note36_core::modele::{Block, BlockType};
use note36_core::operations::Operations;
use note36_core::trousseau::Trousseau;
use note36_sync::secrets::SecretsEnMemoire;
use serde_json::{Map, Value, json};

use super::faux_pont::{CODE, Element, FauxTelephone, JETON};
use super::*;
use crate::outils::{Registre, ResultatOutil};
use crate::outils_lecture::REFUS_DOSSIER_PROTEGE;
use crate::outils_organisation::REFUS_ELEMENT_PROTEGE;
use crate::serveur::Serveur;

struct Dossier(PathBuf);

impl Dossier {
    fn nouveau() -> Self {
        static RANG: AtomicUsize = AtomicUsize::new(0);
        let chemin = std::env::temp_dir().join(format!(
            "note36-ia-telephone-{}-{}",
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

fn paragraphe(texte: &str) -> Block {
    Block {
        genre: BlockType::Text,
        text: texte.into(),
        ..Block::default()
    }
}

/// Un arbre inventé : une note ordinaire, un dossier ordinaire et sa note, un coffre ouvert sur
/// le téléphone (dossier protégé non verrouillé) et sa note, une note protégée verrouillée et
/// une note protégée ouverte sur le téléphone.
fn arbre() -> Vec<Element> {
    vec![
        Element::note(
            "n-courses",
            None,
            "Courses",
            vec![paragraphe("pommes"), paragraphe("poires")],
        ),
        Element::dossier("d-travail", None, "Travail"),
        Element::note(
            "n-reunion",
            Some("d-travail"),
            "Réunion",
            vec![paragraphe("ordre du jour : budget")],
        ),
        Element::dossier("d-coffre", None, "Coffre").protege(false),
        Element::note(
            "n-secret",
            Some("d-coffre"),
            "Budget secret",
            vec![paragraphe("budget caché")],
        )
        .protege(false),
        Element::note(
            "n-verrou",
            None,
            "Journal intime",
            vec![paragraphe("budget verrouillé")],
        )
        .protege(true),
        Element::note("n-ouverte", None, "Carnet", vec![paragraphe("budget ouvert")]).protege(false),
    ]
}

struct Banc {
    dossier: Dossier,
    faux: FauxTelephone,
    secrets: Arc<SecretsEnMemoire>,
    telephone: Arc<Telephone>,
    registre: Registre,
    contexte: Contexte,
}

impl Banc {
    fn avec(elements: Vec<Element>, code: Option<&str>) -> Self {
        let faux = FauxTelephone::lancer(elements);
        let secrets = Arc::new(SecretsEnMemoire::default());
        Self::sur(faux, code, secrets)
    }

    fn sur(faux: FauxTelephone, code: Option<&str>, secrets: Arc<SecretsEnMemoire>) -> Self {
        let dossier = Dossier::nouveau();
        let adresse = AdressePont::analyser(&faux.adresse()).unwrap();
        let (telephone, _) = Telephone::demarrer(adresse, code, secrets.clone());
        let telephone = Arc::new(telephone);
        let registre = registre_telephone(Arc::clone(&telephone)).unwrap();
        let contexte = Contexte::pour_telephone(Emplacement::dans(&dossier.0));
        contexte.definir_client("Client MCP inventé");
        Self {
            dossier,
            faux,
            secrets,
            telephone,
            registre,
            contexte,
        }
    }

    fn nouveau() -> Self {
        Self::avec(arbre(), Some(CODE))
    }

    fn appeler(&self, nom: &str, arguments: Value) -> Result<ResultatOutil, ErreurOutil> {
        let outil = self
            .registre
            .chercher(nom)
            .unwrap_or_else(|| panic!("outil {nom}"));
        let mut arguments = arguments;
        crate::schema::valider(&outil.schema(), &mut arguments).unwrap();
        let Value::Object(arguments) = arguments else {
            panic!("objet")
        };
        outil.appeler(&self.contexte, &arguments)
    }

    fn structure(&self, nom: &str, arguments: Value) -> Map<String, Value> {
        self.appeler(nom, arguments)
            .unwrap_or_else(|e| panic!("{nom} : {e}"))
            .structure
            .unwrap()
    }

    fn refus(&self, nom: &str, arguments: Value) -> String {
        match self.appeler(nom, arguments) {
            Err(ErreurOutil::Refus(m)) => m,
            autre => panic!("{nom} : refus attendu, obtenu {autre:?}"),
        }
    }

    fn journal(&self) -> Vec<note36_core::journal_ia::Ligne> {
        let (magasin, _) = Magasin::ouvrir(Emplacement::dans(&self.dossier.0)).unwrap();
        JournalIa::new(&magasin).lister(100, None).unwrap()
    }

    /// Les chemins demandés au pont, sans l'appairage.
    fn chemins(&self) -> Vec<String> {
        self.faux
            .recues()
            .into_iter()
            .filter(|r| r.chemin != "/api/appairer")
            .map(|r| format!("{} {}", r.methode, r.chemin))
            .collect()
    }

    fn ecritures(&self) -> Vec<(String, Value)> {
        self.faux
            .recues()
            .into_iter()
            .filter(|r| r.methode == "POST" && r.chemin != "/api/appairer")
            .map(|r| (r.chemin, r.corps))
            .collect()
    }
}

// ---------------------------------------------------------------- appairage et erreurs

#[test]
fn appairage_par_code_garde_le_jeton_et_l_envoie() {
    let banc = Banc::nouveau();
    let cle = Telephone::cle_jeton(&AdressePont::analyser(&banc.faux.adresse()).unwrap());
    assert!(cle.starts_with("pont:mcp-127.0.0.1:"));
    assert_eq!(
        banc.secrets.lire(&cle).unwrap().as_deref().map(String::as_str),
        Some(JETON)
    );
    banc.structure("lister", json!({}));
    let recues = banc.faux.recues();
    assert_eq!(recues[0].chemin, "/api/appairer");
    assert_eq!(recues[0].corps["code"], CODE);
    assert!(recues[1..].iter().all(|r| r.jeton.as_deref() == Some(JETON)));
}

#[test]
fn sans_code_ni_jeton_garde_chaque_outil_demande_l_appairage_sans_rien_envoyer() {
    let banc = Banc::avec(arbre(), None);
    for (nom, arguments) in [
        ("lister", json!({})),
        ("lire_note", json!({ "id": "n-courses" })),
        ("creer_note", json!({ "titre": "Essai" })),
        ("note_rapide_creer", json!({ "texte": "Essai" })),
    ] {
        assert_eq!(banc.refus(nom, arguments), APPAIRAGE_REQUIS);
    }
    assert!(banc.faux.recues().is_empty());
}

#[test]
fn jeton_garde_d_une_fois_precedente_repris_sans_code() {
    let premier = Banc::nouveau();
    let Banc { faux, secrets, .. } = premier;
    faux.oublier_recues();
    let banc = Banc::sur(faux, None, secrets);
    banc.structure("lister", json!({}));
    assert!(banc.faux.recues().iter().all(|r| r.chemin != "/api/appairer"));
}

#[test]
fn code_refuse_rend_un_message_clair() {
    let banc = Banc::avec(arbre(), Some("000000"));
    let message = banc.refus("lister", json!({}));
    assert!(
        message.starts_with("Appairage refusé par le téléphone"),
        "{message}"
    );
    assert!(message.contains("--code"));
}

#[test]
fn jeton_refuse_401_efface_le_jeton_garde_et_redemande_l_appairage() {
    let banc = Banc::nouveau();
    let cle = Telephone::cle_jeton(&AdressePont::analyser(&banc.faux.adresse()).unwrap());
    banc.faux.etat.lock().unwrap().jeton = None; // pont rouvert sur le téléphone
    assert_eq!(banc.refus("lister", json!({})), REAPPAIRAGE_REQUIS);
    assert!(banc.secrets.lire(&cle).unwrap().is_none());
    let avant = banc.faux.recues().len();
    assert_eq!(
        banc.refus("lire_note", json!({ "id": "n-courses" })),
        REAPPAIRAGE_REQUIS
    );
    assert_eq!(banc.faux.recues().len(), avant, "plus aucune requête sans jeton");
}

#[test]
fn modification_desactivee_403_traduite() {
    let banc = Banc::nouveau();
    banc.faux.etat.lock().unwrap().modifiable = false;
    let message = banc.refus("renommer", json!({ "id": "n-courses", "titre": "Marché" }));
    assert_eq!(
        message,
        "Refusé par le téléphone : Modification désactivée dans les réglages du téléphone"
    );
    assert!(banc.journal().is_empty());
}

#[test]
fn telephone_injoignable_explique() {
    let faux = FauxTelephone::lancer(arbre());
    // Un port fermé : on prend celui d'un écouteur aussitôt relâché.
    let libre = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let adresse = AdressePont::analyser(&format!("127.0.0.1:{libre}")).unwrap();
    let secrets = Arc::new(SecretsEnMemoire::default());
    secrets.ecrire(&Telephone::cle_jeton(&adresse), JETON).unwrap();
    let (telephone, _) = Telephone::demarrer(adresse, None, secrets);
    let registre = registre_telephone(Arc::new(telephone)).unwrap();
    let dossier = Dossier::nouveau();
    let contexte = Contexte::pour_telephone(Emplacement::dans(&dossier.0));
    let erreur = registre
        .chercher("lister")
        .unwrap()
        .appeler(&contexte, &Map::new());
    match erreur {
        Err(ErreurOutil::Refus(m)) => {
            assert!(m.starts_with("Téléphone injoignable"), "{m}");
            assert!(m.contains("ouvrez le pont"));
        }
        autre => panic!("{autre:?}"),
    }
    drop(faux);
}

// ---------------------------------------------------------------- registre

#[test]
fn memes_outils_et_schemas_que_la_cible_pc_sans_supprimer() {
    let banc = Banc::nouveau();
    let pc = Registre::standard().unwrap();
    let attendus: Vec<&str> = pc
        .outils()
        .map(|o| o.nom())
        .filter(|n| *n != "supprimer")
        .collect();
    let obtenus: Vec<&str> = banc.registre.outils().map(|o| o.nom()).collect();
    assert_eq!(obtenus, attendus);
    assert!(banc.registre.chercher("supprimer").is_none());
    assert_eq!(NON_EXPOSES, ["supprimer"]);
    for outil in banc.registre.outils() {
        let modele = pc.chercher(outil.nom()).unwrap();
        assert_eq!(outil.schema(), modele.schema(), "{}", outil.nom());
        assert_eq!(outil.description(), modele.description());
        assert_eq!(outil.titre(), modele.titre());
    }
}

// ---------------------------------------------------------------- lecture

#[test]
fn lister_cache_le_contenu_des_coffres_meme_ouverts_sur_le_telephone() {
    let banc = Banc::nouveau();
    let structure = banc.structure("lister", json!({}));
    let texte = Value::Object(structure.clone()).to_string();
    assert!(
        !texte.contains("n-secret") && !texte.contains("Budget secret"),
        "{texte}"
    );
    let elements = structure["elements"].as_array().unwrap();
    let coffre = elements.iter().find(|e| e["id"] == "d-coffre").unwrap();
    assert_eq!(coffre["protege"], true);
    assert_eq!(coffre["notes"], Value::Null);
    let verrou = elements.iter().find(|e| e["id"] == "n-verrou").unwrap();
    assert_eq!(verrou["protege"], true);
    let travail = elements.iter().find(|e| e["id"] == "d-travail").unwrap();
    assert_eq!(travail["notes"], 1);
    assert_eq!(
        banc.refus("lister", json!({ "dossier": "d-coffre" })),
        REFUS_DOSSIER_PROTEGE
    );
}

#[test]
fn lire_note_en_markdown_et_en_blocs() {
    let banc = Banc::nouveau();
    let markdown = banc.structure("lire_note", json!({ "id": "n-courses" }));
    assert_eq!(markdown["titre"], "Courses");
    let contenu = markdown["contenu"].as_str().unwrap();
    assert!(
        contenu.contains("pommes") && contenu.contains("poires"),
        "{contenu}"
    );
    let blocs = banc.structure("lire_note", json!({ "id": "n-courses", "format": "blocs" }));
    assert_eq!(blocs["blocs"].as_array().unwrap().len(), 2);
}

#[test]
fn note_protegee_jamais_demandee_au_pont() {
    let banc = Banc::nouveau();
    // Une note protégée en tête de liste est refusée ; une note dans un coffre n'existe pas pour
    // le connecteur (comme en cible PC), même ouverte sur le téléphone.
    for (id, attendu) in [
        ("n-verrou", REFUS_NOTE_PROTEGEE.to_owned()),
        ("n-ouverte", REFUS_NOTE_PROTEGEE.to_owned()),
        ("n-secret", "Note introuvable : n-secret".to_owned()),
    ] {
        assert_eq!(banc.refus("lire_note", json!({ "id": id })), attendu);
        assert_eq!(banc.refus("lire_tableau", json!({ "id": id })), attendu);
        assert_eq!(
            banc.refus(
                "remplacer_texte",
                json!({ "id": id, "chercher": "budget", "remplacer": "x" })
            ),
            attendu
        );
        assert_eq!(
            banc.refus("ajouter_a_la_note", json!({ "id": id, "texte": "ajout" })),
            attendu
        );
    }
    assert!(
        banc.chemins().iter().all(|c| c == "GET /api/arbre"),
        "{:?}",
        banc.chemins()
    );
    assert_eq!(
        banc.refus("renommer", json!({ "id": "n-verrou", "titre": "x" })),
        REFUS_ELEMENT_PROTEGE
    );
    assert!(banc.ecritures().is_empty());
}

#[test]
fn rechercher_ne_rend_jamais_le_contenu_d_une_note_protegee() {
    let banc = Banc::nouveau();
    let structure = banc.structure("rechercher", json!({ "texte": "budget" }));
    let texte = Value::Object(structure.clone()).to_string();
    assert!(
        !texte.contains("caché") && !texte.contains("verrouillé") && !texte.contains("ouvert"),
        "{texte}"
    );
    let ids: Vec<&str> = structure["resultats"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["id"].as_str().unwrap())
        .collect();
    // « Budget secret » (dans un coffre ouvert sur le téléphone) et « Journal intime »
    // (protégé) : rien par leur contenu.
    assert_eq!(ids, ["n-reunion"]);
    // Une note protégée visible se trouve par son titre, sans extrait.
    let intime = banc.structure("rechercher", json!({ "texte": "intime" }));
    assert_eq!(intime["nombre"], 1);
    assert_eq!(intime["resultats"][0]["id"], "n-verrou");
    assert_eq!(intime["resultats"][0]["extrait"], Value::Null);
    // Le titre d'une note dans un coffre ne sort pas non plus.
    assert_eq!(
        banc.structure("rechercher", json!({ "texte": "secret" }))["nombre"],
        0
    );
    // Filtre par dossier.
    let travail = banc.structure("rechercher", json!({ "texte": "budget", "dossier": "d-travail" }));
    assert_eq!(travail["nombre"], 1);
    assert_eq!(travail["resultats"][0]["chemin"], json!(["Travail"]));
    assert_eq!(
        banc.refus("rechercher", json!({ "texte": "budget", "dossier": "d-coffre" })),
        REFUS_DOSSIER_PROTEGE
    );
}

// ---------------------------------------------------------------- écriture

#[test]
fn creer_note_et_dossier_journalises_sans_annulation() {
    let banc = Banc::nouveau();
    let dossier = banc.structure("creer_dossier", json!({ "titre": "Projets", "couleur": 3 }));
    let id_dossier = dossier["id"].as_str().unwrap().to_owned();
    let note = banc.structure(
        "creer_note",
        json!({ "titre": "Idées", "contenu": "première\n\nseconde", "dossier": id_dossier }),
    );
    let id = note["id"].as_str().unwrap();
    let creee = banc.faux.element(id).unwrap();
    assert_eq!(creee.parent.as_deref(), Some(id_dossier.as_str()));
    assert_eq!(creee.titre, "Idées");
    assert!(creee.blocs.iter().any(|b| b.text.contains("première")));
    assert_eq!(banc.faux.element(&id_dossier).unwrap().couleur, 3);

    let journal = banc.journal();
    assert_eq!(journal.len(), 2);
    let (magasin, _) = Magasin::ouvrir(Emplacement::dans(&banc.dossier.0)).unwrap();
    for ligne in &journal {
        assert_eq!(
            ligne.extra.get("appareil").and_then(Value::as_str),
            Some("telephone")
        );
        assert_eq!(ligne.client, "Client MCP inventé");
        assert!(ligne.resume.starts_with("téléphone : "), "{}", ligne.resume);
        assert!(ligne.avant.is_none() && ligne.apres.is_none());
        assert!(matches!(
            Operations::new(&magasin, &Trousseau::nouveau()).annuler(&ligne.id),
            Err(ErreurJournal::PasAnnulable { .. })
        ));
    }
    // Rien d'autre n'est écrit dans les données locales.
    assert!(magasin.lire().unwrap().is_empty());
}

#[test]
fn creer_dans_un_dossier_protege_refuse_localement() {
    let banc = Banc::nouveau();
    assert_eq!(
        banc.refus("creer_note", json!({ "titre": "x", "dossier": "d-coffre" })),
        REFUS_DOSSIER_PROTEGE
    );
    assert_eq!(
        banc.refus("creer_dossier", json!({ "titre": "x", "parent": "d-coffre" })),
        REFUS_DOSSIER_PROTEGE
    );
    assert!(banc.ecritures().is_empty());
}

#[test]
fn ajouter_a_la_note_par_api_ajouter() {
    let banc = Banc::nouveau();
    let r = banc.structure(
        "ajouter_a_la_note",
        json!({ "id": "n-courses", "texte": "cerises" }),
    );
    assert_eq!(r["blocsAjoutes"], 1);
    let ecritures = banc.ecritures();
    assert_eq!(ecritures.len(), 1);
    assert_eq!(ecritures[0].0, "/api/ajouter");
    assert_eq!(ecritures[0].1["position"], "fin");
    let blocs = banc.faux.element("n-courses").unwrap().blocs;
    assert_eq!(blocs.last().unwrap().text, "cerises");
    assert_eq!(banc.journal().len(), 1);
}

#[test]
fn remplacer_texte_relit_ecrit_avec_base_et_n_ecrit_rien_sans_changement() {
    let banc = Banc::nouveau();
    let r = banc.structure(
        "remplacer_texte",
        json!({ "id": "n-courses", "chercher": "poires", "remplacer": "prunes" }),
    );
    assert_eq!(r["remplacements"], 1);
    let ecritures = banc.ecritures();
    assert_eq!(ecritures.len(), 1);
    assert_eq!(ecritures[0].0, "/api/note");
    // `base` : la date de /api/note (1000), pas la « dernière activité » de l'arbre.
    assert_eq!(ecritures[0].1["base"], 1_000);
    assert_eq!(ecritures[0].1["portionsAJour"], true);
    assert_eq!(banc.faux.element("n-courses").unwrap().blocs[1].text, "prunes");

    let r = banc.structure(
        "remplacer_texte",
        json!({ "id": "n-courses", "chercher": "absent", "remplacer": "x" }),
    );
    assert_eq!(r["remplacements"], 0);
    assert_eq!(banc.ecritures().len(), 1, "rien d'écrit sans changement");
    assert_eq!(banc.journal().len(), 1);
}

#[test]
fn conflit_409_traduit_et_rien_au_journal() {
    let banc = Banc::nouveau();
    banc.faux.etat.lock().unwrap().ecrire_avant = Some("n-courses".into());
    let message = banc.refus(
        "remplacer_texte",
        json!({ "id": "n-courses", "chercher": "poires", "remplacer": "prunes" }),
    );
    assert_eq!(message, REFUS_CONFLIT);
    assert_eq!(banc.faux.element("n-courses").unwrap().blocs[1].text, "poires");
    assert!(banc.journal().is_empty());
}

#[test]
fn verrouille_entre_deux_423_traduit() {
    let banc = Banc::nouveau();
    // Le téléphone verrouille la note après la lecture de l'arbre : le pont répond 423.
    {
        let mut etat = banc.faux.etat.lock().unwrap();
        let e = etat.elements.iter_mut().find(|e| e.id == "n-courses").unwrap();
        e.verrouille = true;
    }
    assert_eq!(
        banc.refus("lire_note", json!({ "id": "n-courses" })),
        REFUS_NOTE_PROTEGEE
    );
}

#[test]
fn mettre_en_forme_et_tableaux_sur_le_telephone() {
    let banc = Banc::nouveau();
    let r = banc.structure(
        "mettre_en_forme",
        json!({ "id": "n-courses", "cible": { "texte": "pommes" }, "attributs": { "gras": true } }),
    );
    assert_eq!(r["inchange"], false);
    let blocs = banc.faux.element("n-courses").unwrap().blocs;
    assert!(!blocs[0].spans.is_empty(), "{blocs:?}");
    // Deuxième fois : déjà ainsi, rien d'écrit.
    let avant = banc.ecritures().len();
    let r = banc.structure(
        "mettre_en_forme",
        json!({ "id": "n-courses", "cible": { "texte": "pommes" }, "attributs": { "gras": true } }),
    );
    assert_eq!(r["inchange"], true);
    assert_eq!(banc.ecritures().len(), avant);

    let r = banc.structure(
        "inserer_tableau",
        json!({ "id": "n-reunion", "lignes": [["Sujet", "Durée"], ["Budget", "10 min"]] }),
    );
    let bloc = r["bloc"].as_str().unwrap().to_owned();
    let lu = banc.structure("lire_tableau", json!({ "id": "n-reunion" }));
    assert!(Value::Object(lu).to_string().contains("10 min"));
    banc.structure(
        "modifier_cellule",
        json!({ "id": "n-reunion", "bloc": bloc, "ligne": 1, "colonne": 1, "texte": "15 min" }),
    );
    let note = banc.faux.element("n-reunion").unwrap();
    let table = note.blocs.iter().find_map(|b| b.table.as_ref()).unwrap();
    assert_eq!(table.rows[1][1], "15 min");
    assert_eq!(banc.journal().len(), 3);
}

// ---------------------------------------------------------------- organisation

#[test]
fn renommer_colorer_epingler_deplacer() {
    let banc = Banc::nouveau();
    banc.structure("renommer", json!({ "id": "n-courses", "titre": "Marché" }));
    banc.structure("colorer", json!({ "id": "n-courses", "couleur": 2 }));
    let r = banc.structure("epingler", json!({ "id": "n-courses", "valeur": true }));
    assert_eq!(r["change"], true);
    let r = banc.structure("epingler", json!({ "id": "n-courses", "valeur": true }));
    assert_eq!(r["change"], false);
    banc.structure("deplacer", json!({ "id": "n-courses", "dossier": "d-travail" }));
    let e = banc.faux.element("n-courses").unwrap();
    assert_eq!((e.titre.as_str(), e.couleur, e.epingle), ("Marché", 2, true));
    assert_eq!(e.parent.as_deref(), Some("d-travail"));
    banc.structure("deplacer", json!({ "id": "n-courses", "dossier": null }));
    assert_eq!(banc.faux.element("n-courses").unwrap().parent, None);
    let chemins: Vec<String> = banc.ecritures().into_iter().map(|(c, _)| c).collect();
    assert_eq!(
        chemins,
        [
            "/api/renommer",
            "/api/couleur",
            "/api/epingler",
            "/api/deplacer",
            "/api/deplacer"
        ]
    );
    assert_eq!(banc.ecritures()[4].1["parent"], "");
    assert_eq!(banc.journal().len(), 5);
}

#[test]
fn deplacer_refuse_les_coffres_et_les_boucles() {
    let banc = Banc::nouveau();
    assert_eq!(
        banc.refus("deplacer", json!({ "id": "n-courses", "dossier": "d-coffre" })),
        REFUS_DOSSIER_PROTEGE
    );
    assert_eq!(
        banc.refus("deplacer", json!({ "id": "d-coffre", "dossier": null })),
        REFUS_ELEMENT_PROTEGE
    );
    let message = banc.refus("deplacer", json!({ "id": "d-travail", "dossier": "d-travail" }));
    assert!(message.contains("lui-même"), "{message}");
    assert!(banc.ecritures().is_empty());
}

// ---------------------------------------------------------------- notes rapides

#[test]
fn notes_rapides_dans_le_dossier_racine_du_telephone() {
    let banc = Banc::nouveau();
    assert_eq!(banc.structure("notes_rapides_lister", json!({}))["total"], 0);
    assert_eq!(
        banc.refus("note_rapide_ajouter", json!({ "texte": "x" })),
        crate::outils_rapides::REFUS_AUCUNE_NOTE
    );
    let premiere = banc.structure(
        "note_rapide_creer",
        json!({ "texte": "Appeler le garage\ndemain matin" }),
    );
    assert_eq!(premiere["titre"], "Appeler le garage");
    let dossiers: Vec<Element> = banc
        .faux
        .elements()
        .into_iter()
        .filter(|e| e.dossier && e.titre == DOSSIER_RAPIDE)
        .collect();
    assert_eq!(dossiers.len(), 1);
    assert_eq!(dossiers[0].parent, None);
    banc.structure("note_rapide_creer", json!({ "texte": "Acheter du pain" }));
    assert_eq!(
        banc.faux
            .elements()
            .iter()
            .filter(|e| e.dossier && e.titre == DOSSIER_RAPIDE)
            .count(),
        1,
        "le dossier est réutilisé"
    );
    // Sans id : la plus récente.
    let r = banc.structure("note_rapide_ajouter", json!({ "texte": "complet" }));
    let id = r["id"].as_str().unwrap();
    let note = banc.faux.element(id).unwrap();
    assert_eq!(note.titre, "Acheter du pain");
    assert!(
        note.blocs.last().unwrap().text.ends_with("\ncomplet")
            || note.blocs.last().unwrap().text == "complet"
    );
    let liste = banc.structure("notes_rapides_lister", json!({}));
    assert_eq!(liste["total"], 2);
    assert_eq!(liste["notes"][0]["id"], id);
    // Dossier + 2 notes + 1 ajout.
    assert_eq!(banc.journal().len(), 4);
}

// ---------------------------------------------------------------- serveur

#[test]
fn session_complete_sans_ressources_ni_suppression() {
    let banc = Banc::nouveau();
    let Banc {
        registre,
        dossier,
        faux,
        telephone,
        ..
    } = banc;
    let mut serveur = Serveur::new(registre, Contexte::pour_telephone(Emplacement::dans(&dossier.0)));
    let reponse = |serveur: &mut Serveur, ligne: &str| -> Value {
        let sortie = serveur.traiter_ligne(ligne.as_bytes()).unwrap();
        serde_json::from_str(&sortie).unwrap()
    };
    let init = reponse(
        &mut serveur,
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","clientInfo":{"name":"essai","version":"1"}}}"#,
    );
    assert!(init["result"]["capabilities"].get("resources").is_none());
    assert_eq!(
        init["result"]["instructions"],
        crate::serveur::INSTRUCTIONS_TELEPHONE
    );
    let liste = reponse(
        &mut serveur,
        r#"{"jsonrpc":"2.0","id":2,"method":"resources/list"}"#,
    );
    assert_eq!(liste["error"]["code"], -32601);
    let outils = reponse(&mut serveur, r#"{"jsonrpc":"2.0","id":3,"method":"tools/list"}"#);
    let noms: Vec<&str> = outils["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o["name"].as_str().unwrap())
        .collect();
    assert!(!noms.contains(&"supprimer") && noms.contains(&"lister"));
    let appel = reponse(
        &mut serveur,
        r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"supprimer","arguments":{"id":"n-courses"}}}"#,
    );
    assert!(
        appel.get("error").is_some() || appel["result"]["isError"] == true,
        "{appel}"
    );
    assert!(faux.recues().iter().all(|r| r.chemin != "/api/supprimer"));
    assert!(faux.element("n-courses").is_some());
    drop(telephone);
}

#[test]
fn arbre_converti_porteurs_et_renvois() {
    let items = items_depuis_arbre(&json!({ "items": [
        { "id": "a", "parent": null, "type": "dossier", "titre": "A", "protege": true },
        { "id": "b", "parent": "a", "type": "dossier", "titre": "B", "protege": true },
        { "id": "c", "parent": "b", "type": "note", "titre": "C", "protege": true },
        { "id": "d", "parent": null, "type": "note", "titre": "D", "protege": false, "couleur": 4, "epingle": true },
    ]}));
    let par = |id: &str| items.iter().find(|i| i.id == id).unwrap();
    assert!(par("a").lock.is_some());
    assert_eq!(par("a").lock_owner_id.as_deref(), Some("a"));
    assert!(par("b").lock.is_none());
    assert_eq!(par("b").lock_owner_id.as_deref(), Some("a"));
    assert_eq!(par("c").lock_owner_id.as_deref(), Some("a"));
    assert!(par("d").lock.is_none() && par("d").lock_owner_id.is_none());
    assert_eq!((par("d").color_index, par("d").pinned), (4, true));
    let vue = Vue::new(&items);
    assert!(vue.protege(par("c")));
    assert!(!vue.protege(par("d")));
    assert_eq!(encoder("é è/?&"), "%C3%A9%20%C3%A8%2F%3F%26");
}

// ---------------------------------------------------------------- FR-113 (revue 7)

#[test]
fn ecrit_sur_le_telephone_journal_impossible_succes_averti() {
    let banc = Banc::nouveau();
    // Le journal local est un dossier : aucune ligne ne peut s'y écrire.
    std::fs::create_dir_all(Emplacement::dans(&banc.dossier.0).journal_ia()).unwrap();
    let r = banc
        .appeler(
            "ajouter_a_la_note",
            json!({ "id": "n-courses", "texte": "cerises" }),
        )
        .expect("l'écriture faite n'est jamais rendue en erreur");
    let structure = r.structure.unwrap();
    assert!(
        structure["avertissement"]
            .as_str()
            .unwrap()
            .starts_with(super::AVERTISSEMENT_NON_JOURNALISE)
    );
    assert!(r.texte.contains("non journalisé"));
    // L'écriture est bien faite, une seule fois.
    let note = banc.faux.element("n-courses").unwrap();
    assert_eq!(note.blocs.iter().filter(|b| b.text == "cerises").count(), 1);
    // L'appel suivant ne traîne pas l'avertissement d'avant.
    let lu = banc.structure("lire_note", json!({ "id": "n-courses" }));
    assert!(lu.get("avertissement").is_none());
}

#[test]
fn notes_rapides_lister_une_seule_lecture_de_l_arbre() {
    let banc = Banc::nouveau();
    banc.structure("note_rapide_creer", json!({ "texte": "Première\ncorps un" }));
    banc.structure("note_rapide_creer", json!({ "texte": "Seconde\ncorps deux" }));
    let avant = banc.chemins().len();
    let liste = banc.structure("notes_rapides_lister", json!({}));
    assert_eq!(liste["total"], 2);
    let chemins = banc.chemins()[avant..].to_vec();
    assert_eq!(
        chemins.iter().filter(|c| *c == "GET /api/arbre").count(),
        1,
        "{chemins:?}"
    );
    assert_eq!(
        chemins.len(),
        3,
        "l'arbre puis une lecture par note : {chemins:?}"
    );
}

/// Écriture faite sur le téléphone, réponse perdue : l'IA apprend qu'elle a peut-être eu lieu (et
/// ne la refait pas à l'aveugle), et le journal en garde la trace.
#[test]
fn reponse_perdue_apres_une_ecriture_dite_et_journalisee() {
    let banc = Banc::nouveau();
    banc.faux.etat.lock().unwrap().sans_reponse = true;
    let ecritures = [
        (
            "ajouter_a_la_note",
            json!({ "id": "n-courses", "texte": "beurre" }),
        ),
        ("creer_note", json!({ "titre": "Neuve", "contenu": "texte" })),
    ];
    for (outil, arguments) in ecritures {
        let refus = banc.refus(outil, arguments);
        assert!(refus.contains("peut-être été faite"), "{outil} : {refus}");
        assert!(refus.contains("lire_note"), "{outil} : {refus}");
    }
    let journal = banc.journal();
    assert_eq!(journal.len(), 2, "{journal:?}");
    assert!(
        journal.iter().all(|l| l.resume.contains("issue inconnue")),
        "{journal:?}"
    );
    assert!(
        journal
            .iter()
            .any(|l| l.cible == "n-courses" && l.outil == "ajouter_a_la_note")
    );

    // Lecture : rien n'a pu être écrit, message habituel.
    banc.faux.etat.lock().unwrap().sans_reponse = false;
    banc.structure("lire_note", json!({ "id": "n-courses" }));
    assert_eq!(banc.journal().len(), 2);
}

/// Téléphone plein (507) : l'écriture est dans sa mémoire, pas dans son fichier. L'IA l'apprend et ne
/// recommence pas (chaque essai ajouterait le même bloc), et le journal en garde la trace.
#[test]
fn telephone_plein_507_dit_de_ne_pas_recommencer_et_journalise() {
    let banc = Banc::nouveau();
    banc.faux.etat.lock().unwrap().plein = true;
    let ecritures = [
        (
            "ajouter_a_la_note",
            json!({ "id": "n-courses", "texte": "beurre" }),
        ),
        ("creer_note", json!({ "titre": "Neuve", "contenu": "texte" })),
        ("renommer", json!({ "id": "n-courses", "titre": "Marché" })),
    ];
    for (outil, arguments) in ecritures {
        let refus = banc.refus(outil, arguments);
        assert!(refus.contains("plus de place"), "{outil} : {refus}");
        assert!(refus.contains("Ne recommencez pas"), "{outil} : {refus}");
    }
    let journal = banc.journal();
    assert_eq!(journal.len(), 3, "{journal:?}");
    assert!(journal.iter().all(|l| l.resume.contains("plus de place")));
    assert!(
        journal
            .iter()
            .any(|l| l.cible == "n-courses" && l.outil == "renommer")
    );
}
