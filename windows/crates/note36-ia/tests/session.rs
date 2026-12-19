//! Le binaire `36note-mcp` lancé pour de vrai : une session scriptée sur son entrée standard,
//! réponses lues sur sa sortie standard (FR-020).

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};

const BINAIRE: &str = env!("CARGO_BIN_EXE_36note-mcp");
const VERSION: &str = env!("CARGO_PKG_VERSION");

struct Sortie {
    statut: ExitStatus,
    stdout: String,
    stderr: String,
}

impl Sortie {
    /// Les lignes de la sortie standard, chacune un JSON.
    fn messages(&self) -> Vec<Value> {
        assert!(
            self.stdout.is_empty() || self.stdout.ends_with('\n'),
            "{:?}",
            self.stdout
        );
        self.stdout
            .lines()
            .map(|ligne| {
                serde_json::from_str(ligne)
                    .unwrap_or_else(|e| panic!("ligne non JSON sur stdout ({e}) : {ligne}"))
            })
            .collect()
    }
}

/// Lance le binaire avec `arguments`, écrit `entree` sur son entrée standard puis la ferme.
fn lancer(arguments: &[&str], variables: &[(&str, &Path)], entree: Vec<u8>) -> Sortie {
    let mut commande = Command::new(BINAIRE);
    commande
        .args(arguments)
        .env_remove("NOTE36_DONNEES")
        .env_remove("NOTE36_CODE")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (nom, valeur) in variables {
        commande.env(nom, valeur);
    }
    let mut enfant = commande.spawn().unwrap();
    let mut stdin = enfant.stdin.take().unwrap();
    // Écriture dans un fil : le serveur répond pendant qu'on écrit.
    let ecrivain = std::thread::spawn(move || {
        // Le serveur peut avoir quitté sans lire (option refusée) : pas une faute.
        let _ = stdin.write_all(&entree);
    });
    let mut stdout = String::new();
    enfant.stdout.take().unwrap().read_to_string(&mut stdout).unwrap();
    let mut stderr = String::new();
    enfant.stderr.take().unwrap().read_to_string(&mut stderr).unwrap();
    let statut = enfant.wait().unwrap();
    ecrivain.join().unwrap();
    Sortie {
        statut,
        stdout,
        stderr,
    }
}

/// Lignes JSON terminées par `\n`.
fn script(messages: &[Value]) -> Vec<u8> {
    let mut octets = Vec::new();
    for message in messages {
        octets.extend_from_slice(message.to_string().as_bytes());
        octets.push(b'\n');
    }
    octets
}

/// Dossier de données qui n'existe pas (et ne doit pas être créé).
fn dossier_absent(nom: &str) -> PathBuf {
    let instant = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    std::env::temp_dir().join(format!("note36-ia-{nom}-{}-{instant}", std::process::id()))
}

fn initialize(id: i64, version: &str) -> Value {
    json!({
        "jsonrpc": "2.0", "id": id, "method": "initialize",
        "params": {
            "protocolVersion": version,
            "capabilities": {},
            "clientInfo": { "name": "client-essai", "version": "0.0.1" }
        }
    })
}

fn erreur(id: Value, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

#[test]
fn session_scriptee() {
    let dossier = dossier_absent("session");
    let mut entree = script(&[
        json!({ "jsonrpc": "2.0", "id": "avant", "method": "tools/list" }),
        json!({ "jsonrpc": "2.0", "id": "p0", "method": "ping" }),
        initialize(1, "2025-06-18"),
        json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
        json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }),
        json!({ "jsonrpc": "2.0", "id": 3, "method": "ping" }),
        json!({ "jsonrpc": "2.0", "id": 4, "method": "prompts/list" }),
        json!({ "jsonrpc": "2.0", "id": 5, "method": "tools/call",
                "params": { "name": "inexistant", "arguments": {} } }),
        json!({ "jsonrpc": "2.0", "id": 6, "method": "tools/list", "params": [] }),
        json!({ "jsonrpc": "2.0", "method": "notifications/inconnue" }),
        json!({ "jsonrpc": "2.0", "id": 1.5, "method": "ping" }),
        json!({ "jsonrpc": "1.0", "id": 7, "method": "ping" }),
        json!([{ "jsonrpc": "2.0", "id": 8, "method": "ping" }]),
    ]);
    entree.extend_from_slice(b"{pas du json\n");
    entree.extend_from_slice(b"\n");
    // Dernière ligne en CRLF, puis fin de l'entrée sans `\n` final.
    entree.extend_from_slice(br#"{"jsonrpc":"2.0","id":9,"method":"ping"}"#);
    entree.extend_from_slice(b"\r\n");
    entree.extend_from_slice(br#"{"jsonrpc":"2.0","id":10,"method":"ping"}"#);

    let sortie = lancer(&["--donnees", dossier.to_str().unwrap()], &[], entree);
    assert!(sortie.statut.success(), "{:?} {}", sortie.statut, sortie.stderr);
    assert_eq!(
        sortie.messages(),
        vec![
            erreur(json!("avant"), -32600, "Session non initialisée"),
            json!({ "jsonrpc": "2.0", "id": "p0", "result": {} }),
            json!({
                "jsonrpc": "2.0", "id": 1,
                "result": {
                    "protocolVersion": "2025-06-18",
                    "capabilities": {
                    "tools": { "listChanged": false },
                    "resources": { "subscribe": false, "listChanged": false },
                },
                    "serverInfo": { "name": "36note-mcp", "version": VERSION },
                    "instructions": note36_ia::serveur::INSTRUCTIONS,
                }
            }),
            json!({
                "jsonrpc": "2.0", "id": 2,
                "result": { "tools": note36_ia::outils::Registre::standard().unwrap().descriptions() }
            }),
            json!({ "jsonrpc": "2.0", "id": 3, "result": {} }),
            erreur(json!(4), -32601, "Méthode inconnue : prompts/list"),
            erreur(json!(5), -32602, "Outil inconnu : inexistant"),
            erreur(json!(6), -32602, "« params » doit être un objet"),
            erreur(
                Value::Null,
                -32600,
                "L'identifiant « id » doit être un texte ou un nombre entier"
            ),
            erreur(json!(7), -32600, "Le champ « jsonrpc » doit valoir \"2.0\""),
            erreur(
                Value::Null,
                -32600,
                "Les lots (tableaux de messages) ne sont pas pris en charge"
            ),
            erreur(Value::Null, -32700, "JSON illisible"),
            json!({ "jsonrpc": "2.0", "id": 9, "result": {} }),
            json!({ "jsonrpc": "2.0", "id": 10, "result": {} }),
        ]
    );
    // Les diagnostics vont sur la sortie d'erreur.
    assert!(sortie.stderr.contains("36note-mcp : "), "{}", sortie.stderr);
    // Une session sans outil appelé ne touche pas au disque.
    assert!(!dossier.exists());
}

#[test]
fn versions_anciennes_et_inconnues() {
    for (demandee, attendue) in [
        ("2025-03-26", "2025-03-26"),
        ("2024-11-05", "2024-11-05"),
        ("2030-01-01", "2025-06-18"),
    ] {
        let dossier = dossier_absent("versions");
        let sortie = lancer(
            &["--donnees", dossier.to_str().unwrap()],
            &[],
            script(&[initialize(1, demandee)]),
        );
        assert!(sortie.statut.success());
        let messages = sortie.messages();
        assert_eq!(messages.len(), 1);
        assert_eq!(
            messages[0]["result"]["protocolVersion"],
            json!(attendue),
            "{demandee}"
        );
    }
}

#[test]
fn ligne_de_plus_de_10_mio_ignoree() {
    let dossier = dossier_absent("longue");
    let mut entree = script(&[initialize(1, "2025-06-18")]);
    // Un texte JSON valide de 10 Mio + 1 octet.
    entree.push(b'"');
    entree.extend(std::iter::repeat_n(b'x', 10 * 1024 * 1024 - 1));
    entree.push(b'"');
    entree.push(b'\n');
    entree.extend(script(&[json!({ "jsonrpc": "2.0", "id": 2, "method": "ping" })]));
    let sortie = lancer(&["--donnees", dossier.to_str().unwrap()], &[], entree);
    assert!(sortie.statut.success(), "{}", sortie.stderr);
    let messages = sortie.messages();
    assert_eq!(messages.len(), 3);
    assert_eq!(
        messages[1],
        erreur(Value::Null, -32600, "Message trop long (plus de 10 Mio) : ignoré")
    );
    assert_eq!(messages[2], json!({ "jsonrpc": "2.0", "id": 2, "result": {} }));
}

#[test]
fn fin_de_l_entree_sortie_propre() {
    let dossier = dossier_absent("vide");
    let sortie = lancer(&["--donnees", dossier.to_str().unwrap()], &[], Vec::new());
    assert_eq!(sortie.statut.code(), Some(0));
    assert_eq!(sortie.stdout, "");
    assert!(!dossier.exists());
}

#[test]
fn version() {
    let sortie = lancer(&["--version"], &[], Vec::new());
    assert_eq!(sortie.statut.code(), Some(0));
    assert_eq!(sortie.stdout, format!("36note-mcp {VERSION}\n"));
}

#[test]
fn aide_en_francais() {
    let sortie = lancer(&["--aide"], &[], Vec::new());
    assert_eq!(sortie.statut.code(), Some(0));
    assert!(sortie.stdout.contains("Utilisation"));
    assert!(sortie.stdout.contains("--cible pc|telephone"));
    assert!(sortie.stdout.contains("--donnees <dossier>"));
    assert_eq!(sortie.stderr, "");
}

/// FR-088 : cible téléphone sans appairage. Aucune connexion au pont, aucun dossier de données
/// créé, pas de ressources ni de `supprimer` ; chaque outil demande l'appairage.
#[test]
fn cible_telephone_sans_appairage() {
    let ecoute = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    ecoute.set_nonblocking(true).unwrap();
    let adresse = ecoute.local_addr().unwrap().to_string();
    let donnees = dossier_absent("telephone");
    let donnees_texte = donnees.to_string_lossy().into_owned();
    let sortie = lancer(
        &[
            "--cible",
            "telephone",
            "--adresse",
            &adresse,
            "--donnees",
            &donnees_texte,
        ],
        &[],
        script(&[
            initialize(1, "2025-06-18"),
            json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
            json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }),
            json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/call",
                    "params": { "name": "lister", "arguments": {} } }),
            json!({ "jsonrpc": "2.0", "id": 4, "method": "resources/list" }),
        ]),
    );
    assert_eq!(sortie.statut.code(), Some(0), "{}", sortie.stderr);
    let messages = sortie.messages();
    assert!(messages[0]["result"]["capabilities"].get("resources").is_none());
    let noms: Vec<&str> = messages[1]["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o["name"].as_str().unwrap())
        .collect();
    assert!(
        noms.contains(&"lister") && !noms.contains(&"supprimer"),
        "{noms:?}"
    );
    assert_eq!(messages[2]["result"]["isError"], true);
    assert_eq!(
        messages[2]["result"]["content"][0]["text"],
        "Appairage requis : relancez avec --code (affiché sur le téléphone)"
    );
    assert_eq!(messages[3]["error"]["code"], -32601);
    assert!(sortie.stderr.contains("non appairé"), "{}", sortie.stderr);
    assert!(ecoute.accept().is_err(), "aucune connexion au pont sans jeton");
    assert!(!donnees.exists());
}

/// Le code d'appairage n'apparaît jamais dans le journal, même quand l'appairage échoue.
#[test]
fn code_d_appairage_jamais_ecrit() {
    let libre = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .to_string();
    let donnees = dossier_absent("telephone-code");
    let donnees_texte = donnees.to_string_lossy().into_owned();
    let sortie = lancer(
        &[
            "--cible",
            "telephone",
            "--adresse",
            &libre,
            "--code",
            "135791",
            "--donnees",
            &donnees_texte,
        ],
        &[],
        script(&[
            initialize(1, "2025-06-18"),
            json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/call",
                    "params": { "name": "lister", "arguments": {} } }),
        ]),
    );
    assert_eq!(sortie.statut.code(), Some(0), "{}", sortie.stderr);
    assert!(sortie.stderr.contains("appairage refusé"), "{}", sortie.stderr);
    assert!(!sortie.stderr.contains("135791") && !sortie.stdout.contains("135791"));
    let messages = sortie.messages();
    let texte = messages[1]["result"]["content"][0]["text"].as_str().unwrap();
    assert!(texte.starts_with("Appairage refusé par le téléphone"), "{texte}");
}

#[test]
fn cible_telephone_adresse_refusee() {
    let sortie = lancer(
        &["--cible", "telephone", "--adresse", "telephone.example"],
        &[],
        script(&[initialize(1, "2025-06-18")]),
    );
    assert_eq!(sortie.statut.code(), Some(2));
    assert_eq!(sortie.stdout, "");
    assert!(
        sortie.stderr.contains("adresse du téléphone invalide"),
        "{}",
        sortie.stderr
    );
}

#[test]
fn option_inconnue_refusee() {
    let sortie = lancer(&["--rapide"], &[], Vec::new());
    assert_eq!(sortie.statut.code(), Some(2));
    assert_eq!(sortie.stdout, "");
    assert!(
        sortie.stderr.contains("option inconnue : --rapide"),
        "{}",
        sortie.stderr
    );
}

#[test]
fn dossier_des_donnees_option_puis_variable() {
    let par_variable = dossier_absent("variable");
    let par_option = dossier_absent("option");
    // Variable seule.
    let sortie = lancer(&[], &[("NOTE36_DONNEES", &par_variable)], Vec::new());
    assert!(sortie.statut.success());
    assert!(
        sortie.stderr.contains(&par_variable.display().to_string()),
        "{}",
        sortie.stderr
    );
    // L'option l'emporte sur la variable.
    let sortie = lancer(
        &["--donnees", par_option.to_str().unwrap()],
        &[("NOTE36_DONNEES", &par_variable)],
        Vec::new(),
    );
    assert!(sortie.statut.success());
    assert!(
        sortie.stderr.contains(&par_option.display().to_string()),
        "{}",
        sortie.stderr
    );
    assert!(!sortie.stderr.contains(&par_variable.display().to_string()));
}

/// FR-071 : avec `--autoriser-mot-de-passe`, un avertissement au démarrage ; le mot de passe,
/// juste ou faux, n'apparaît ni sur la sortie d'erreur, ni dans les réponses, ni sur le disque.
#[test]
fn mot_de_passe_jamais_ecrit() {
    use note36_core::magasin::{Emplacement, ErreurMagasin, Magasin};
    use note36_core::modele::{Block, Item, ItemType};
    use note36_core::operations::Operations;
    use note36_core::trousseau::Trousseau;

    const JUSTE: &str = "juste-invente-71";
    const FAUX: &str = "faux-invente-71";
    let dossier = dossier_absent("mot-de-passe");
    {
        let (magasin, _) = Magasin::ouvrir(Emplacement::dans(&dossier)).unwrap();
        magasin
            .modifier(|base| {
                base.push(Item {
                    id: "p".into(),
                    genre: ItemType::Note,
                    title: "Protégée".into(),
                    blocks: vec![Block {
                        text: "Contenu inventé".into(),
                        ..Block::default()
                    }],
                    ..Item::default()
                });
                Ok::<_, ErreurMagasin>(())
            })
            .unwrap();
        let trousseau = Trousseau::nouveau();
        Operations::new(&magasin, &trousseau)
            .proteger("p", JUSTE, false)
            .unwrap();
    }
    let appel = |id: i64, outil: &str, arguments: Value| {
        json!({ "jsonrpc": "2.0", "id": id, "method": "tools/call",
                "params": { "name": outil, "arguments": arguments } })
    };
    let entree = script(&[
        initialize(1, "2025-06-18"),
        json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
        appel(2, "lire_note", json!({ "id": "p", "mot_de_passe": FAUX })),
        appel(3, "lire_note", json!({ "id": "p", "mot_de_passe": JUSTE })),
        appel(
            4,
            "ajouter_a_la_note",
            json!({ "id": "p", "texte": "Ajout inventé", "mot_de_passe": JUSTE }),
        ),
        // Longueur hors bornes : le message de validation ne cite pas la valeur.
        appel(
            5,
            "lire_note",
            json!({ "id": "p", "mot_de_passe": FAUX.repeat(80) }),
        ),
    ]);
    let sortie = lancer(
        &["--autoriser-mot-de-passe", "--donnees", dossier.to_str().unwrap()],
        &[],
        entree,
    );
    assert!(sortie.statut.success(), "{:?} {}", sortie.statut, sortie.stderr);
    assert!(
        sortie.stderr.contains("--autoriser-mot-de-passe est actif"),
        "{}",
        sortie.stderr
    );
    let messages = sortie.messages();
    let resultat = |id: i64| {
        messages
            .iter()
            .find(|m| m["id"] == id)
            .map(|m| m["result"].clone())
            .unwrap()
    };
    assert!(
        resultat(1)["instructions"]
            .as_str()
            .unwrap()
            .contains("mot_de_passe")
    );
    assert_eq!(resultat(2)["isError"], true);
    assert_eq!(resultat(3)["isError"], false);
    assert!(
        resultat(3)["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("Contenu inventé")
    );
    assert_eq!(resultat(4)["isError"], false);
    assert_eq!(resultat(5)["isError"], true);
    let mut disque = String::new();
    for entree in std::fs::read_dir(&dossier).unwrap().flatten() {
        if entree.path().is_file() {
            disque.push_str(&String::from_utf8_lossy(&std::fs::read(entree.path()).unwrap()));
        }
    }
    assert!(disque.contains("\"encrypted\""));
    for (lieu, texte) in [
        ("stderr", &sortie.stderr),
        ("stdout", &sortie.stdout),
        ("disque", &disque),
    ] {
        assert!(
            !texte.contains(JUSTE) && !texte.contains(FAUX),
            "mot de passe dans {lieu}"
        );
    }
    assert!(!disque.contains("Ajout inventé") && !disque.contains("Contenu inventé"));
    let _ = std::fs::remove_dir_all(&dossier);
}

/// FR-124 (D-051) : sans `--donnees`, le connecteur suit le dossier des notes choisi dans
/// l'application (repère `%APPDATA%\36Note\emplacement.json`). `APPDATA` est simulé pour le
/// seul processus lancé, jamais changé pour de vrai.
#[test]
fn sans_donnees_suit_le_repere() {
    use note36_core::magasin::{Emplacement, ErreurMagasin, Magasin, ecrire_repere};
    use note36_core::modele::{Item, ItemType};

    let racine = dossier_absent("repere");
    let appdata = racine.join("AppData");
    let disque = racine.join("Disque-E").join("Notes");
    {
        let (magasin, _) = Magasin::ouvrir(Emplacement::dans(&disque)).unwrap();
        magasin
            .modifier(|base| {
                base.push(Item {
                    id: "n".into(),
                    genre: ItemType::Note,
                    title: "Note du disque E".into(),
                    ..Item::default()
                });
                Ok::<_, ErreurMagasin>(())
            })
            .unwrap();
    }
    let defaut = appdata.join("36Note");
    ecrire_repere(&defaut, &disque).unwrap();
    let entree = || {
        script(&[
            initialize(1, "2025-06-18"),
            json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
            json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/call",
                    "params": { "name": "lister", "arguments": {} } }),
        ])
    };
    let sortie = lancer(&[], &[("APPDATA", &appdata)], entree());
    assert!(sortie.statut.success(), "{}", sortie.stderr);
    assert!(
        sortie.stderr.contains(&disque.display().to_string()),
        "{}",
        sortie.stderr
    );
    let messages = sortie.messages();
    assert!(
        messages[1].to_string().contains("Note du disque E"),
        "{}",
        messages[1]
    );
    assert!(
        !defaut.join("36note.json").exists(),
        "rien dans le dossier par défaut"
    );

    // Disque débranché : l'outil refuse, rien n'est créé ni écrit ailleurs.
    let absent = racine.join("Disque-F").join("Notes");
    ecrire_repere(&defaut, &absent).unwrap();
    let sortie = lancer(&[], &[("APPDATA", &appdata)], entree());
    assert!(sortie.statut.success(), "{}", sortie.stderr);
    assert!(sortie.stderr.contains("ATTENTION"), "{}", sortie.stderr);
    let messages = sortie.messages();
    assert_eq!(messages[1]["result"]["isError"], true, "{}", messages[1]);
    let texte = messages[1]["result"]["content"][0]["text"].as_str().unwrap();
    assert!(texte.contains("introuvable"), "{texte}");
    assert!(!absent.exists() && !absent.parent().unwrap().exists());
    assert!(!defaut.join("36note.json").exists());
    let _ = std::fs::remove_dir_all(&racine);
}
