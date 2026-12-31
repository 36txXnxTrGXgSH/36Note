//! Client du pont (FR-082) contre un faux pont local.

use std::io::Write as _;
use std::net::TcpListener;
use std::thread;

use super::faux_pont::{FauxPont, ReponseBrute};
use super::*;

const JETON: &str = "jeton-de-test-0123456789";

#[test]
fn adresses_acceptees() {
    let cas = [
        ("192.168.1.5", "192.168.1.5:8037", "192.168.1.5:8037"),
        (" 10.0.0.2:9000 ", "10.0.0.2:9000", "10.0.0.2:9000"),
        ("localhost", "127.0.0.1:8037", "localhost:8037"),
        ("LOCALHOST:8040", "127.0.0.1:8040", "localhost:8040"),
        ("::1", "[::1]:8037", "[::1]:8037"),
        ("[fe80::1]:8038", "[fe80::1]:8038", "[fe80::1]:8038"),
    ];
    for (texte, socket, hote) in cas {
        let adresse = AdressePont::analyser(texte).unwrap();
        assert_eq!(adresse.socket().to_string(), socket, "{texte}");
        assert_eq!(adresse.hote(), hote, "{texte}");
    }
}

#[test]
fn autres_formes_refusees_avant_connexion() {
    for texte in [
        "",
        "telephone.local",
        "exemple.com:8037",
        "http://192.168.1.5:8037",
        "192.168.1.5/api",
        "192.168.1",
        "0x7f.0.0.1",
        "192.168.1.256",
        "192.168.1.5:0",
        "192.168.1.5:99999",
        "192.168.1.5:",
        "[::1",
        "[::1]8037",
        "[exemple]:8037",
        "localhost.exemple.com",
        "user@192.168.1.5",
    ] {
        assert!(
            matches!(AdressePont::analyser(texte), Err(ErreurPont::AdresseInvalide(_))),
            "{texte:?} aurait dû être refusée"
        );
    }
}

#[test]
fn appairage_puis_requete_avec_jeton_et_en_tetes() {
    let pont = FauxPont::lancer(|requete| match requete.chemin.as_str() {
        "/api/appairer" => {
            let corps = requete.json();
            if corps["code"] == "123456" && corps["nom"] == NOM_CLIENT {
                ReponseBrute::json(200, &serde_json::json!({ "jeton": JETON }))
            } else {
                ReponseBrute::erreur(403, "Code incorrect")
            }
        }
        "/api/sync/etat" if requete.en_tete("X-36-Jeton") == Some(JETON) => ReponseBrute::json(
            200,
            &serde_json::json!({
                "api": 1, "appareil": "tel-1", "version": "1.26",
                "elements": [{"id": "n1", "empreinte": "a".repeat(64), "modifie": 5}],
                "suppressions": [{"id": "n9", "supprimeLe": 7, "origine": "application"}],
            }),
        ),
        _ => ReponseBrute::erreur(401, "Jeton absent ou invalide"),
    });
    let mut client = ClientPont::new(pont.adresse());
    assert!(matches!(client.etat_sync(), Err(ErreurPont::NonAppaire)));
    match client.appairer("000000") {
        Err(ErreurPont::Refuse(message)) => assert_eq!(message, "Code incorrect"),
        autre => panic!("{autre:?}"),
    }
    client.appairer("123456").unwrap();
    assert_eq!(client.jeton(), Some(JETON));
    let etat = client.etat_sync().unwrap();
    assert_eq!(etat.appareil, "tel-1");
    assert_eq!(etat.elements[0].id, "n1");
    assert_eq!(etat.suppressions[0].supprime_le, 7);

    let recues = pont.recues();
    let appairage = &recues[1];
    assert_eq!(appairage.methode, "POST");
    assert_eq!(appairage.en_tete("Host"), Some(pont.adresse().hote()));
    assert_eq!(appairage.en_tete("Content-Type"), Some("application/json"));
    assert_eq!(
        appairage.en_tete("Content-Length"),
        Some(appairage.corps.len().to_string().as_str())
    );
    assert_eq!(appairage.en_tete("X-36-Jeton"), None);
    let etat = &recues[2];
    assert_eq!(etat.methode, "GET");
    assert_eq!(etat.en_tete("X-36-Jeton"), Some(JETON));
    assert_eq!(etat.en_tete("Content-Length"), None);
    // Le jeton n'apparaît pas dans le Debug du client.
    assert!(!format!("{client:?}").contains(JETON));
}

#[test]
fn erreurs_typees_par_statut() {
    let pont = FauxPont::lancer(|requete| {
        let statut: u16 = requete
            .chemin
            .trim_start_matches("/api/statut/")
            .parse()
            .unwrap_or(500);
        ReponseBrute::erreur(statut, &format!("message {statut}"))
    });
    let client = ClientPont::avec_jeton(pont.adresse(), JETON);
    let erreur = |statut: u16| client.obtenir_json(&format!("/api/statut/{statut}")).unwrap_err();
    assert!(matches!(erreur(401), ErreurPont::JetonExpire));
    assert!(matches!(erreur(403), ErreurPont::Refuse(m) if m == "message 403"));
    assert!(matches!(erreur(404), ErreurPont::Introuvable(_)));
    assert!(matches!(erreur(409), ErreurPont::Conflit(m) if m == "message 409"));
    assert!(matches!(erreur(413), ErreurPont::TropGros(_)));
    assert!(matches!(erreur(415), ErreurPont::TypeRefuse(_)));
    assert!(matches!(erreur(423), ErreurPont::Verrouille(_)));
    assert!(matches!(erreur(500), ErreurPont::Statut { statut: 500, .. }));
}

#[test]
fn injoignable_et_reponses_illisibles() {
    // Port fermé : le port 1, où rien n'écoute. (Un port réservé puis libéré pouvait être
    // repris aussitôt par le faux pont d'un autre test lancé en parallèle : échec intermittent
    // vu à la revue de FR-131.)
    let client = ClientPont::avec_jeton(AdressePont::analyser("127.0.0.1:1").unwrap(), JETON);
    assert!(matches!(client.etat_sync(), Err(ErreurPont::Injoignable(_))));

    let pont = FauxPont::lancer(|requete| match requete.chemin.as_str() {
        "/api/sync/etat" => ReponseBrute::octets(200, "application/json", b"pas du json"),
        _ => ReponseBrute(b"n'importe quoi\r\n\r\n".to_vec()),
    });
    let client = ClientPont::avec_jeton(pont.adresse(), JETON);
    assert!(matches!(client.etat_sync(), Err(ErreurPont::ReponseIllisible)));
    assert!(matches!(
        client.obtenir_json("/api/autre"),
        Err(ErreurPont::ReponseIllisible)
    ));
}

/// Par le câble, `adb` accepte la connexion même quand « Serveur 36Note » est fermé sur le téléphone,
/// puis la coupe : ce n'est pas une réponse illisible, il n'y a personne.
#[test]
fn liaison_fermee_sans_reponse_injoignable() {
    let pont = FauxPont::lancer(|_| ReponseBrute(Vec::new()));
    let mut client = ClientPont::avec_jeton(pont.adresse(), JETON);
    assert!(matches!(client.etat_sync(), Err(ErreurPont::Injoignable(_))));
    assert!(matches!(
        client.lire_sync(&["n1".into()]),
        Err(ErreurPont::Injoignable(_))
    ));
    assert!(matches!(
        client.appairer("123456"),
        Err(ErreurPont::Injoignable(_))
    ));
    let envoi = client.appliquer_sync(&DemandeSync::default());
    assert!(
        matches!(envoi, Err(ErreurPont::ReponsePerdue(_))),
        "peut-être exécuté"
    );
}

#[test]
fn reponse_trop_grande_refusee_sans_tout_lire() {
    let pont = FauxPont::lancer(|_| {
        ReponseBrute(format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{{", REPONSE_MAX + 1).into_bytes())
    });
    let client = ClientPont::avec_jeton(pont.adresse(), JETON);
    assert!(matches!(client.etat_sync(), Err(ErreurPont::ReponseTropGrande)));
}

/// Le téléphone ne borne pas la taille de ce qu'on lui demande de lire : de grosses notes, demandées
/// ensemble, dépassent la réponse admise. Elles sont alors relues en plusieurs fois.
#[test]
fn lecture_trop_grande_reprise_en_plusieurs_fois() {
    let pont = FauxPont::lancer(|requete| {
        let ids = requete.json()["ids"].as_array().cloned().unwrap_or_default();
        if ids.len() > 3 || ids.iter().any(|id| id == "enorme") {
            let tete = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{{", REPONSE_MAX + 1);
            return ReponseBrute(tete.into_bytes());
        }
        let elements: Vec<_> = (ids.iter())
            .map(|id| serde_json::json!({"id": id, "type": "NOTE", "title": "T", "blocks": []}))
            .collect();
        ReponseBrute::json(200, &serde_json::json!({"elements": elements, "absents": []}))
    });
    let client = ClientPont::avec_jeton(pont.adresse(), JETON);
    let ids: Vec<String> = (0..10).map(|n| format!("n{n}")).collect();
    let lus: Vec<String> = (client.lire_sync(&ids).unwrap().elements.into_iter())
        .map(|i| i.id)
        .collect();
    assert_eq!(lus, ids, "toutes, une seule fois, dans l'ordre");
    assert!(matches!(
        client.lire_sync(&["n1".to_owned(), "enorme".to_owned()]),
        Err(ErreurPont::ReponseTropGrande)
    ));
}

#[test]
fn lecture_refusee_faute_de_memoire_reprise_en_plusieurs_fois() {
    let pont = FauxPont::lancer(|requete| {
        let ids = requete.json()["ids"].as_array().cloned().unwrap_or_default();
        if ids.len() > 3 || ids.iter().any(|id| id == "illisible") {
            return ReponseBrute::json(500, &serde_json::json!({"erreur": "Erreur interne"}));
        }
        let elements: Vec<_> = (ids.iter())
            .map(|id| serde_json::json!({"id": id, "type": "NOTE", "title": "T", "blocks": []}))
            .collect();
        ReponseBrute::json(200, &serde_json::json!({"elements": elements, "absents": []}))
    });
    let client = ClientPont::avec_jeton(pont.adresse(), JETON);
    let ids: Vec<String> = (0..10).map(|n| format!("n{n}")).collect();
    let lus: Vec<String> = (client.lire_sync(&ids).unwrap().elements.into_iter())
        .map(|i| i.id)
        .collect();
    assert_eq!(lus, ids, "toutes, une seule fois, dans l'ordre");
    assert!(
        client
            .lire_sync(&["n1".to_owned(), "illisible".to_owned()])
            .is_err()
    );
}

#[test]
fn delai_depasse_injoignable() {
    let ecoute = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = ecoute.local_addr().unwrap().port();
    // Accepte et ne répond jamais.
    thread::spawn(move || {
        let _gardees: Vec<_> = ecoute.incoming().take(1).collect();
        thread::sleep(Duration::from_secs(5));
    });
    let client = ClientPont::avec_jeton(
        AdressePont::analyser(&format!("127.0.0.1:{port}")).unwrap(),
        JETON,
    )
    .avec_delai(Duration::from_millis(300));
    assert!(matches!(client.etat_sync(), Err(ErreurPont::Injoignable(_))));
}

#[test]
fn reponse_morcelee_et_sans_longueur() {
    let pont = FauxPont::lancer(|requete| match requete.chemin.as_str() {
        "/api/sync/etat" => ReponseBrute(
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n6\r\n{\"api\"\r\n3\r\n:1}\r\n0\r\n\r\n"
                .to_vec(),
        ),
        _ => ReponseBrute(b"HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n{\"ok\":true}".to_vec()),
    });
    let client = ClientPont::avec_jeton(pont.adresse(), JETON);
    assert_eq!(client.etat_sync().unwrap().api, 1);
    assert_eq!(client.obtenir_json("/api/etat").unwrap()["ok"], true);
}

#[test]
fn lire_appliquer_et_image() {
    let pont = FauxPont::lancer(|requete| match requete.chemin.as_str() {
        "/api/sync/lire" => {
            let ids = requete.json()["ids"].as_array().cloned().unwrap_or_default();
            let elements: Vec<_> = ids
                .iter()
                .filter(|id| *id != "absent")
                .map(|id| serde_json::json!({"id": id, "type": "note", "title": "T", "blocks": []}))
                .collect();
            ReponseBrute::json(
                200,
                &serde_json::json!({"elements": elements, "absents": ["absent"]}),
            )
        }
        "/api/sync/image?id=img-1" => ReponseBrute::octets(200, "text/plain", b"Y2hpZmZyZQ=="),
        "/api/sync/image?id=img-2" => ReponseBrute::erreur(404, "Image absente"),
        "/api/sync/appliquer" => {
            let corps = requete.json();
            assert_eq!(corps["ecrire"][0]["empreinteAttendue"], serde_json::Value::Null);
            assert_eq!(corps["supprimer"][0]["empreinteAttendue"], "b".repeat(64));
            assert_eq!(corps["images"]["img-1"], "Y2hpZmZyZQ==");
            ReponseBrute::json(
                200,
                &serde_json::json!({
                    "ecrits": [{"id": "n1", "statut": 200, "empreinte": "c".repeat(64)}],
                    "supprimes": [{"id": "n2", "statut": 409, "erreur": "Élément modifié sur le téléphone"}],
                    "images": [{"id": "img-1", "statut": 200}],
                }),
            )
        }
        _ => ReponseBrute::erreur(404, "Adresse inconnue"),
    });
    let client = ClientPont::avec_jeton(pont.adresse(), JETON);
    let ids: Vec<String> = (0..LECTURE_MAX + 3)
        .map(|n| format!("n{n}"))
        .chain(["absent".to_owned()])
        .collect();
    let lecture = client.lire_sync(&ids).unwrap();
    assert_eq!(lecture.elements.len(), LECTURE_MAX + 3);
    assert_eq!(lecture.absents, ["absent", "absent"]);
    assert_eq!(pont.recues().len(), 2, "deux paquets");

    assert_eq!(
        client.image_sync("img-1").unwrap().as_deref(),
        Some("Y2hpZmZyZQ==")
    );
    assert_eq!(client.image_sync("img-2").unwrap(), None);
    assert!(matches!(
        client.image_sync("../x"),
        Err(ErreurPont::AdresseInvalide(_))
    ));

    let demande = DemandeSync {
        ecrire: vec![EcritureSync {
            item: Item {
                id: "n1".into(),
                ..Item::default()
            },
            empreinte_attendue: None,
        }],
        supprimer: vec![SuppressionSync {
            id: "n2".into(),
            empreinte_attendue: "b".repeat(64),
        }],
        images: [("img-1".to_owned(), "Y2hpZmZyZQ==".to_owned())].into(),
    };
    let reponse = client.appliquer_sync(&demande).unwrap();
    assert_eq!(reponse.ecrits[0].statut, 200);
    assert_eq!(reponse.supprimes[0].statut, 409);
}

#[test]
fn chemins_douteux_refuses() {
    let client = ClientPont::avec_jeton(AdressePont::analyser("127.0.0.1:1").unwrap(), JETON);
    for chemin in ["api/etat", "/api/etat HTTP/1.1\r\nX: y", "/api/\u{7f}"] {
        assert!(matches!(
            client.obtenir_json(chemin),
            Err(ErreurPont::AdresseInvalide(_))
        ));
    }
}

#[test]
fn adb_cherche_dans_le_chemin_regle_puis_le_path() {
    let dossier = std::env::temp_dir().join(format!("note36-adb-{}", note36_core::modele::nouvel_id()));
    std::fs::create_dir_all(&dossier).unwrap();
    let adb = dossier.join("adb.exe");
    assert_eq!(trouver_adb(Some(&adb)), None, "chemin réglé absent");
    std::fs::File::create(&adb).unwrap().write_all(b"").unwrap();
    assert_eq!(trouver_adb(Some(&adb)), Some(adb.clone()));
    let _ = std::fs::remove_dir_all(&dossier);
}
