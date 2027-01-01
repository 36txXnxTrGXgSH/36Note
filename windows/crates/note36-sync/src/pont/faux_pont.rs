//! Faux pont pour les tests : un `TcpListener` sur `127.0.0.1:0`, un fil qui lit chaque requête
//! HTTP et la confie à un gestionnaire. Les requêtes reçues sont gardées pour vérification.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::thread;

/// Une requête reçue par le faux pont.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RequeteRecue {
    pub methode: String,
    pub chemin: String,
    pub en_tetes: Vec<(String, String)>,
    pub corps: Vec<u8>,
}

impl RequeteRecue {
    pub fn en_tete(&self, nom: &str) -> Option<&str> {
        self.en_tetes
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(nom))
            .map(|(_, v)| v.as_str())
    }

    pub fn json(&self) -> serde_json::Value {
        serde_json::from_slice(&self.corps).unwrap_or(serde_json::Value::Null)
    }
}

/// Réponse brute : octets écrits tels quels sur la connexion.
pub(crate) struct ReponseBrute(pub Vec<u8>);

impl ReponseBrute {
    pub fn json(statut: u16, corps: &serde_json::Value) -> Self {
        Self::octets(statut, "application/json", corps.to_string().as_bytes())
    }

    pub fn erreur(statut: u16, message: &str) -> Self {
        Self::json(statut, &serde_json::json!({ "erreur": message }))
    }

    pub fn octets(statut: u16, type_contenu: &str, corps: &[u8]) -> Self {
        let mut brut = format!(
            "HTTP/1.1 {statut} X\r\nContent-Type: {type_contenu}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            corps.len()
        )
        .into_bytes();
        brut.extend_from_slice(corps);
        Self(brut)
    }
}

/// Le pont sans réseau : `Err` simule une liaison coupée.
pub(crate) type Direct = Arc<dyn Fn(&RequeteRecue) -> Result<ReponseBrute, super::ErreurPont> + Send + Sync>;

type Gestionnaire = dyn Fn(&RequeteRecue) -> ReponseBrute + Send + Sync;

pub(crate) struct FauxPont {
    pub port: u16,
    pub recues: Arc<Mutex<Vec<RequeteRecue>>>,
}

impl FauxPont {
    pub fn lancer(gestionnaire: impl Fn(&RequeteRecue) -> ReponseBrute + Send + Sync + 'static) -> Self {
        let ecoute = TcpListener::bind("127.0.0.1:0").expect("port local");
        let port = ecoute.local_addr().expect("adresse locale").port();
        let recues = Arc::new(Mutex::new(Vec::new()));
        let journal = Arc::clone(&recues);
        let gestionnaire: Arc<Gestionnaire> = Arc::new(gestionnaire);
        thread::spawn(move || {
            for flux in ecoute.incoming() {
                let Ok(flux) = flux else { break };
                let journal = Arc::clone(&journal);
                let gestionnaire = Arc::clone(&gestionnaire);
                thread::spawn(move || servir(flux, &journal, gestionnaire.as_ref()));
            }
        });
        Self { port, recues }
    }

    pub fn adresse(&self) -> super::AdressePont {
        super::AdressePont::analyser(&format!("127.0.0.1:{}", self.port)).expect("adresse")
    }

    pub fn recues(&self) -> Vec<RequeteRecue> {
        self.recues.lock().expect("journal").clone()
    }
}

fn servir(mut flux: TcpStream, journal: &Mutex<Vec<RequeteRecue>>, gestionnaire: &Gestionnaire) {
    let mut tampon = Vec::new();
    let mut morceau = [0u8; 8192];
    let fin = loop {
        if let Some(p) = tampon.windows(4).position(|f| f == b"\r\n\r\n") {
            break p;
        }
        match flux.read(&mut morceau) {
            Ok(0) | Err(_) => return,
            Ok(n) => tampon.extend_from_slice(&morceau[..n]),
        }
    };
    let tete = String::from_utf8_lossy(&tampon[..fin]).into_owned();
    let mut lignes = tete.split("\r\n");
    let premiere: Vec<&str> = lignes.next().unwrap_or("").split(' ').collect();
    let en_tetes: Vec<(String, String)> = lignes
        .filter_map(|l| l.split_once(':'))
        .map(|(n, v)| (n.trim().to_owned(), v.trim().to_owned()))
        .collect();
    let longueur: usize = en_tetes
        .iter()
        .find(|(n, _)| n.eq_ignore_ascii_case("content-length"))
        .and_then(|(_, v)| v.parse().ok())
        .unwrap_or(0);
    let mut corps = tampon[fin + 4..].to_vec();
    while corps.len() < longueur {
        match flux.read(&mut morceau) {
            Ok(0) | Err(_) => return,
            Ok(n) => corps.extend_from_slice(&morceau[..n]),
        }
    }
    let requete = RequeteRecue {
        methode: premiere.first().copied().unwrap_or("").to_owned(),
        chemin: premiere.get(1).copied().unwrap_or("").to_owned(),
        en_tetes,
        corps,
    };
    let reponse = gestionnaire(&requete);
    journal.lock().expect("journal").push(requete);
    let _ = flux.write_all(&reponse.0);
    let _ = flux.flush();
}
