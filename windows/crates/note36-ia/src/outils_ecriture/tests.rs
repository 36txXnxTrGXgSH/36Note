//! Outils d'écriture sur des données inventées, par le serveur complet (`tools/call`).

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use note36_core::corbeille::Corbeille;
use note36_core::journal_ia::JournalIa;
use note36_core::magasin::{Changement, Emplacement, ErreurMagasin, Magasin};
use note36_core::modele::{ItemType, LockInfo};
use note36_core::trousseau::Trousseau;

use super::*;
use crate::outils::Registre;
use crate::serveur::Serveur;

/// Borne d'attente d'un résultat certain dont l'instant dépend de la charge de la machine
/// (FR-110) : la latence elle-même (≤ 1 s) est prouvée par `note36-core`
/// (`tests/magasin_processus.rs`) ; ici, on prouve que l'application **voit** l'écriture.
const PATIENCE: Duration = Duration::from_secs(60);

/// Dossier temporaire effacé à la fin de l'essai.
struct Dossier(PathBuf);

impl Dossier {
    fn nouveau() -> Self {
        static RANG: AtomicUsize = AtomicUsize::new(0);
        let chemin = std::env::temp_dir().join(format!(
            "note36-ia-ecriture-{}-{}",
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

/// Dossier « Projets » (d), note « Liste » (n, un paragraphe), coffre (c) avec une note (s).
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
        item("d", None, ItemType::Folder, "Projets"),
        Item {
            blocks: vec![paragraphe("Premier paragraphe.")],
            ..item("n", Some("d"), ItemType::Note, "Liste")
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
        Self::avec_contexte(Contexte::new)
    }

    /// Banc dont le connecteur attend le verrou au plus `attente` (FR-113).
    fn avec_attente(attente: Duration) -> Self {
        Self::avec_contexte(move |emplacement| Contexte::new(emplacement).avec_attente_verrou(attente))
    }

    fn avec_contexte(contexte: impl FnOnce(Emplacement) -> Contexte) -> Self {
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
            contexte(Emplacement::dans(&dossier.0)),
        );
        serveur
            .traiter_ligne(
                r#"{"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-06-18","clientInfo":{"name":"Client\ninventé","version":"1"}}}"#
                    .as_bytes(),
            )
            .unwrap();
        Self { dossier, serveur }
    }

    /// Un autre magasin sur le même dossier : l'application.
    fn application(&self) -> Magasin {
        Magasin::ouvrir(Emplacement::dans(&self.dossier.0)).unwrap().0
    }

    /// La réponse JSON-RPC complète.
    fn appeler_brut(&mut self, outil: &str, arguments: Value) -> Value {
        let requete = json!({
            "jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": { "name": outil, "arguments": arguments },
        });
        let reponse = self
            .serveur
            .traiter_ligne(requete.to_string().as_bytes())
            .unwrap();
        serde_json::from_str(&reponse).unwrap()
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

    fn note(&self, id: &str) -> Item {
        let items = self.application().lire().unwrap();
        items.iter().find(|i| i.id == id).unwrap().clone()
    }

    fn lignes_du_journal(&self) -> usize {
        let magasin = self.application();
        JournalIa::new(&magasin).lister(0, None).unwrap().len()
    }
}

fn genres_et_textes(blocs: &[Block]) -> Vec<(BlockType, String)> {
    blocs.iter().map(|b| (b.genre.clone(), b.text.clone())).collect()
}

// ---------------------------------------------------------------- découpage

#[test]
fn decoupage_en_blocs() {
    let texte = "Premier paragraphe\nsur deux lignes.\n\n- un\n* deux\n  - trois\n\
                 1. premier\n2. second\n\r\n\n\nFin.\n10. dixième";
    assert_eq!(
        genres_et_textes(&decouper(texte, FormatTexte::Lettre)),
        [
            (BlockType::Text, "Premier paragraphe\nsur deux lignes.".to_owned()),
            (BlockType::Bullet, "un\ndeux\ntrois".to_owned()),
            (BlockType::Numbered, "premier\nsecond".to_owned()),
            (BlockType::Text, "Fin.".to_owned()),
            (BlockType::Numbered, "dixième".to_owned()),
        ]
    );
    assert!(decouper("", FormatTexte::Lettre).is_empty());
    assert!(decouper("\n  \n\t\n", FormatTexte::Lettre).is_empty());
    // « -mot », « 1.5 » : du texte.
    assert_eq!(
        genres_et_textes(&decouper("-mot\n1.5 litre", FormatTexte::Lettre)),
        [(BlockType::Text, "-mot\n1.5 litre".to_owned())]
    );
    // Sur demande (`format: "markdown"`, FR-067, FR-122) : tableau, titre de tête gardé en tête
    // en titre T1, sous-titre en T2, emphase en portions.
    let blocs = decouper(
        "# Bilan\n\n**Total** : 3\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\n## Suite\n- *vite*",
        FormatTexte::Markdown,
    );
    assert_eq!(
        genres_et_textes(&blocs[..2]),
        [
            (BlockType::Text, "Bilan".to_owned()),
            (BlockType::Text, "Total : 3".to_owned()),
        ]
    );
    assert_eq!(note36_core::lignes::niveau_titre(&blocs[0]), Some(1));
    assert!(
        blocs[1]
            .spans
            .iter()
            .any(|s| s.bold && (s.start, s.end) == (0, 5))
    );
    assert_eq!(blocs[3].text, "Suite");
    assert_eq!(note36_core::lignes::niveau_titre(&blocs[3]), Some(2));
    assert_eq!(
        (blocs[4].genre.clone(), blocs[4].text.as_str()),
        (BlockType::Bullet, "vite")
    );
    assert!(
        blocs[4]
            .spans
            .iter()
            .any(|s| s.italic && (s.start, s.end) == (0, 4))
    );
    let tableau = blocs[2].table.as_ref().unwrap();
    assert_eq!(
        tableau.rows,
        [["a", "b"], ["1", "2"]].map(|l| l.map(String::from).to_vec())
    );
}

/// D-034 : par défaut, rien n'est retiré ni interprété au-delà des paragraphes et des listes.
#[test]
fn texte_pris_a_la_lettre_par_defaut() {
    let code = "def __init__(self):\n    return **kwargs\n# commentaire, pas un titre\n\tfin";
    assert_eq!(
        genres_et_textes(&decouper(code, FormatTexte::Lettre)),
        [(BlockType::Text, code.to_owned())]
    );
    assert_eq!(
        genres_et_textes(&decouper(
            "__init__ et **gras** et | a | b |",
            FormatTexte::Lettre
        )),
        [(BlockType::Text, "__init__ et **gras** et | a | b |".to_owned())]
    );
    // Le même texte, interprété comme du Markdown sur demande, perd ses marques.
    let markdown = decouper("__init__ et **gras**", FormatTexte::Markdown);
    assert_eq!(markdown[0].text, "init et gras");
}

// ---------------------------------------------------------------- creer_note

#[test]
fn creer_une_note_journalisee() {
    let mut banc = Banc::nouveau();
    let cree = banc.reussir(
        "creer_note",
        json!({ "titre": "Courses", "contenu": "À acheter :\n\n- pain\n- lait", "dossier": "d" }),
    );
    let id = cree["id"].as_str().unwrap().to_owned();
    assert!(cree["modifie"].as_str().unwrap().ends_with('Z'));
    let note = banc.note(&id);
    assert_eq!(
        (note.title.as_str(), note.parent_id.as_deref()),
        ("Courses", Some("d"))
    );
    assert_eq!(
        genres_et_textes(&note.blocks),
        [
            (BlockType::Text, "À acheter :".to_owned()),
            (BlockType::Bullet, "pain\nlait".to_owned()),
        ]
    );

    let magasin = banc.application();
    let lignes = JournalIa::new(&magasin).lister(0, None).unwrap();
    assert_eq!(lignes.len(), 1);
    let ligne = &lignes[0];
    assert_eq!(
        ligne.client, "Client inventé",
        "nom reçu dans initialize, nettoyé"
    );
    assert_eq!(
        (ligne.outil.as_str(), ligne.cible.as_str()),
        ("creer_note", id.as_str())
    );
    assert!(ligne.avant.is_none());
    assert_eq!(ligne.apres.as_ref(), Some(&note));
    assert!(ligne.resume.contains("Courses") && !ligne.resume.contains("pain"));

    // À la racine, sans contenu : un paragraphe vide.
    let racine = banc.reussir("creer_note", json!({ "titre": "" }));
    let vide = banc.note(racine["id"].as_str().unwrap());
    assert_eq!(
        (vide.title.as_str(), vide.parent_id.clone()),
        ("Nouvelle note", None)
    );
    assert_eq!(vide.blocks.len(), 1);
}

#[test]
fn creer_et_ajouter_a_la_lettre_ou_en_markdown() {
    let mut banc = Banc::nouveau();
    let code = "class A:\n    def __init__(self):\n        self.x = **opts";
    let cree = banc.reussir("creer_note", json!({ "titre": "Code", "contenu": code }));
    let id = cree["id"].as_str().unwrap().to_owned();
    assert_eq!(
        genres_et_textes(&banc.note(&id).blocks),
        [(BlockType::Text, code.to_owned())]
    );
    banc.reussir(
        "ajouter_a_la_note",
        json!({ "id": id, "texte": "# pas un titre __ici__" }),
    );
    assert_eq!(banc.note(&id).blocks[1].text, "# pas un titre __ici__");
    banc.reussir(
        "ajouter_a_la_note",
        json!({ "id": id, "texte": "**Total** : 3", "format": "markdown" }),
    );
    assert_eq!(banc.note(&id).blocks[2].text, "Total : 3");
    let md = banc.reussir(
        "creer_note",
        json!({ "titre": "Bilan", "contenu": "| a | b |\n|---|---|\n| 1 | 2 |", "format": "markdown" }),
    );
    assert!(banc.note(md["id"].as_str().unwrap()).blocks[0].table.is_some());
    assert!(
        banc.refuser("creer_note", json!({ "titre": "x", "format": "html" }))
            .starts_with("Arguments non conformes")
    );
}

#[test]
fn creer_note_refuse() {
    let mut banc = Banc::nouveau();
    assert_eq!(
        banc.refuser("creer_note", json!({ "titre": "x", "dossier": "c" })),
        REFUS_DOSSIER_PROTEGE
    );
    assert!(
        banc.refuser("creer_note", json!({ "titre": "x", "dossier": "inconnu" }))
            .contains("introuvable")
    );
    // Un élément d'un coffre fermé n'existe pas pour le connecteur.
    assert!(
        banc.refuser("creer_note", json!({ "titre": "x", "dossier": "s" }))
            .contains("introuvable")
    );
    assert!(
        banc.refuser("creer_note", json!({ "titre": "x", "dossier": "n" }))
            .contains("pas un dossier")
    );
    for arguments in [
        json!({}),
        json!({ "titre": "x", "couleur": 2 }),
        json!({ "titre": 3 }),
    ] {
        assert!(
            banc.refuser("creer_note", arguments)
                .starts_with("Arguments non conformes")
        );
    }
    // Bornes de FR-011 : un bloc de plus de 200 000 caractères.
    let enorme = "a".repeat(200_001);
    assert!(
        banc.refuser("creer_note", json!({ "titre": "x", "contenu": enorme }))
            .contains("refusée")
    );
    assert_eq!(banc.lignes_du_journal(), 0, "rien n'est journalisé d'un refus");
    assert_eq!(banc.application().lire().unwrap().len(), 4, "rien n'est créé");
}

// ---------------------------------------------------------------- ajouter_a_la_note

#[test]
fn ajouter_a_la_fin_et_au_debut() {
    let mut banc = Banc::nouveau();
    let avant = banc.note("n");
    let ajout = banc.reussir(
        "ajouter_a_la_note",
        json!({ "id": "n", "texte": "Suite.\n\n- a\n- b" }),
    );
    assert_eq!(ajout["blocsAjoutes"], 2);
    banc.reussir(
        "ajouter_a_la_note",
        json!({ "id": "n", "texte": "Tête.", "position": "debut" }),
    );
    let note = banc.note("n");
    assert_eq!(
        genres_et_textes(&note.blocks),
        [
            (BlockType::Text, "Tête.".to_owned()),
            (BlockType::Text, "Premier paragraphe.".to_owned()),
            (BlockType::Text, "Suite.".to_owned()),
            (BlockType::Bullet, "a\nb".to_owned()),
        ]
    );
    let magasin = banc.application();
    let lignes = JournalIa::new(&magasin).lister(0, None).unwrap();
    assert_eq!(lignes.len(), 2);
    assert_eq!(lignes[1].avant.as_ref(), Some(&avant), "avant tel que stocké");
    assert_eq!(lignes[0].apres.as_ref(), Some(&note));
    assert!(lignes[0].resume.contains("au début") && !lignes[0].resume.contains("Tête"));
}

#[test]
fn ajouter_refuse() {
    let mut banc = Banc::nouveau();
    assert_eq!(
        banc.refuser("ajouter_a_la_note", json!({ "id": "s", "texte": "x" })),
        REFUS_NOTE_PROTEGEE
    );
    assert_eq!(
        banc.refuser("ajouter_a_la_note", json!({ "id": "c", "texte": "x" })),
        REFUS_NOTE_PROTEGEE
    );
    assert!(
        banc.refuser("ajouter_a_la_note", json!({ "id": "d", "texte": "x" }))
            .contains("dossier")
    );
    assert!(
        banc.refuser("ajouter_a_la_note", json!({ "id": "x", "texte": "x" }))
            .contains("introuvable")
    );
    assert!(
        banc.refuser("ajouter_a_la_note", json!({ "id": "n", "texte": "\n \n" }))
            .contains("vide")
    );
    for arguments in [
        json!({ "id": "n" }),
        json!({ "id": "n", "texte": "" }),
        json!({ "id": "n", "texte": "x", "position": "milieu" }),
        json!({ "id": "n", "texte": "x", "en_trop": true }),
    ] {
        assert!(
            banc.refuser("ajouter_a_la_note", arguments)
                .starts_with("Arguments non conformes")
        );
    }
    assert_eq!(banc.lignes_du_journal(), 0);
    assert_eq!(banc.note("n").blocks.len(), 1);
}

// ---------------------------------------------------------------- avec l'application

#[test]
fn l_application_voit_l_ecriture() {
    let mut banc = Banc::nouveau();
    let application = banc.application();
    let surveillance = application.surveiller().unwrap();
    // Le magasin du connecteur est ouvert avant de mesurer.
    banc.serveur.contexte().magasin().unwrap();
    while surveillance.try_recv().is_ok() {}

    let debut = Instant::now();
    banc.reussir(
        "ajouter_a_la_note",
        json!({ "id": "n", "texte": "Vu en direct ?" }),
    );
    let mut vu = false;
    while debut.elapsed() < PATIENCE {
        if let Ok(Changement::Notes) = surveillance.recv_timeout(Duration::from_millis(50)) {
            vu = true;
            break;
        }
    }
    assert!(vu, "aucun événement Notes");
    eprintln!(
        "écriture du connecteur vue par l'application en {:?}",
        debut.elapsed()
    );
    assert_eq!(application.lire().unwrap()[1].blocks.len(), 2);
}

#[test]
fn annuler_une_creation_l_envoie_a_la_corbeille() {
    let mut banc = Banc::nouveau();
    let id = banc.reussir("creer_note", json!({ "titre": "À annuler" }))["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let application = banc.application();
    let trousseau = Trousseau::nouveau();
    let ligne = JournalIa::new(&application).lister(1, None).unwrap().remove(0);
    Operations::new(&application, &trousseau)
        .annuler(&ligne.id)
        .unwrap();
    assert!(application.lire().unwrap().iter().all(|i| i.id != id));
    let corbeille = application.lire_fichier::<Corbeille>().unwrap().valeur;
    assert_eq!(corbeille.entrees.len(), 1);
    assert_eq!(corbeille.entrees[0].racine, id);
}

#[test]
fn cinquante_ajouts_pendant_que_l_application_ecrit() {
    // FR-113 : l'attente du verrou du connecteur est réglable (`--attente-verrou`) ; ici 60 s,
    // comme l'application, pour que la charge de la machine (builds en parallèle) ne puisse pas
    // faire échouer l'essai. Sous charge, le connecteur pouvait aussi être affamé par
    // l'application qui reprenait le verrou aussitôt rendu (FR-110) : elle laisse donc, après
    // chaque écriture, trois fois la durée mesurée de celle-ci (30 ms au moins).
    let mut banc = Banc::avec_attente(PATIENCE);
    let dossier = banc.dossier.0.clone();
    let application = std::thread::spawn(move || {
        let (magasin, _) = Magasin::ouvrir(Emplacement::dans(&dossier)).unwrap();
        let magasin = magasin.avec_attente_verrou(PATIENCE);
        for i in 0..50 {
            let debut = Instant::now();
            magasin
                .modifier(|base| {
                    let note = base.iter_mut().find(|n| n.id == "n").unwrap();
                    note.blocks.push(paragraphe(&format!("application {i}")));
                    Ok::<_, ErreurMagasin>(())
                })
                .unwrap();
            std::thread::sleep((debut.elapsed() * 3).max(Duration::from_millis(30)));
        }
    });
    for i in 0..50 {
        banc.reussir(
            "ajouter_a_la_note",
            json!({ "id": "n", "texte": format!("connecteur {i}") }),
        );
    }
    application.join().unwrap();

    let textes: Vec<String> = banc.note("n").blocks.into_iter().map(|b| b.text).collect();
    assert_eq!(textes.len(), 101, "aucune écriture perdue");
    for i in 0..50 {
        assert!(textes.contains(&format!("application {i}")), "application {i}");
        assert!(textes.contains(&format!("connecteur {i}")), "connecteur {i}");
    }
    // Les ajouts du connecteur restent dans leur ordre.
    let connecteur: Vec<&String> = textes.iter().filter(|t| t.starts_with("connecteur")).collect();
    let attendu: Vec<String> = (0..50).map(|i| format!("connecteur {i}")).collect();
    assert_eq!(connecteur, attendu.iter().collect::<Vec<_>>());
    assert_eq!(banc.lignes_du_journal(), 50);
    // D-041 : chaque ligne décrit l'écriture exacte de sa transaction : l'après est l'avant
    // plus le seul bloc du connecteur, aucune écriture de l'application ne s'y glisse.
    let application = banc.application();
    let lignes = JournalIa::new(&application).lister(0, None).unwrap();
    for ligne in &lignes {
        let (avant, apres) = (ligne.avant.as_ref().unwrap(), ligne.apres.as_ref().unwrap());
        assert_eq!(apres.blocks.len(), avant.blocks.len() + 1);
        assert_eq!(apres.blocks[..avant.blocks.len()], avant.blocks[..]);
        assert!(apres.blocks.last().unwrap().text.starts_with("connecteur"));
    }
}

// ---------------------------------------------------------------- FR-113 : journal atomique, occupé

#[test]
fn journal_impossible_aucun_outil_n_ecrit() {
    let mut banc = Banc::nouveau();
    let application = banc.application();
    let donnees = std::fs::read(application.emplacement().donnees()).unwrap();
    // Le journal est un dossier : aucune ligne ne peut s'y écrire.
    std::fs::create_dir_all(application.emplacement().journal_ia()).unwrap();
    for (outil, arguments) in [
        ("creer_note", json!({ "titre": "Jamais" })),
        ("ajouter_a_la_note", json!({ "id": "n", "texte": "jamais" })),
        ("creer_dossier", json!({ "titre": "Jamais" })),
        ("renommer", json!({ "id": "n", "titre": "Jamais" })),
        ("colorer", json!({ "id": "n", "couleur": 3 })),
        ("epingler", json!({ "id": "n", "valeur": true })),
        ("deplacer", json!({ "id": "n", "dossier": null })),
        (
            "remplacer_texte",
            json!({ "id": "n", "chercher": "Premier", "remplacer": "Dernier" }),
        ),
        (
            "mettre_en_forme",
            json!({ "id": "n", "cible": { "texte": "Premier" }, "attributs": { "gras": true } }),
        ),
        (
            "inserer_tableau",
            json!({ "id": "n", "lignes": [["a", "b"], ["1", "2"]] }),
        ),
        ("note_rapide_creer", json!({ "texte": "Jamais" })),
        ("note_rapide_ajouter", json!({ "id": "n", "texte": "jamais" })),
        ("supprimer", json!({ "id": "n" })),
    ] {
        let reponse = banc.appeler_brut(outil, arguments);
        assert_eq!(
            reponse["error"]["code"],
            crate::jsonrpc::ERREUR_INTERNE,
            "{outil} : {reponse}"
        );
        assert_eq!(
            std::fs::read(application.emplacement().donnees()).unwrap(),
            donnees,
            "{outil} n'a rien écrit"
        );
    }
    assert!(
        !application.emplacement().corbeille().exists(),
        "corbeille intacte"
    );
}

#[test]
fn magasin_occupe_erreur_dediee_rien_d_ecrit() {
    let mut banc = Banc::avec_attente(Duration::from_millis(200));
    banc.serveur.contexte().magasin().unwrap();
    let application = banc.application();
    let donnees = std::fs::read(application.emplacement().donnees()).unwrap();
    let garde = application.verrouiller().unwrap();
    for (outil, arguments) in [
        ("creer_note", json!({ "titre": "Plus tard" })),
        ("ajouter_a_la_note", json!({ "id": "n", "texte": "plus tard" })),
        ("renommer", json!({ "id": "n", "titre": "Plus tard" })),
        ("supprimer", json!({ "id": "n" })),
    ] {
        let reponse = banc.appeler_brut(outil, arguments);
        assert_eq!(
            reponse["error"]["code"],
            crate::jsonrpc::DONNEES_OCCUPEES,
            "{outil} : {reponse}"
        );
        assert_ne!(reponse["error"]["code"], crate::jsonrpc::ERREUR_INTERNE);
        assert!(
            reponse["error"]["message"]
                .as_str()
                .unwrap()
                .contains("réessayez dans un instant")
        );
    }
    drop(garde);
    assert_eq!(
        std::fs::read(application.emplacement().donnees()).unwrap(),
        donnees
    );
    assert_eq!(banc.lignes_du_journal(), 0);
    // Le verrou rendu, le même appel réussit.
    banc.reussir("renommer", json!({ "id": "n", "titre": "Enfin" }));
    assert_eq!(banc.note("n").title, "Enfin");
    assert_eq!(banc.lignes_du_journal(), 1);
}
