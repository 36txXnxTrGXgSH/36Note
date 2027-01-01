//! Faux téléphone pour les tests de la cible téléphone : un `TcpListener` sur `127.0.0.1:0` qui
//! imite les adresses de l'API d'automatisation de 36Note Android (`docs/API-AUTOMATISATION.md`
//! du dépôt Android) utilisées par le connecteur, sur un arbre en mémoire de données inventées.
//! Chaque requête reçue est gardée pour vérification.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::thread;

use note36_core::modele::Block;
use serde_json::{Value, json};

/// Une requête reçue.
#[derive(Debug, Clone)]
pub(super) struct Recue {
    pub methode: String,
    pub chemin: String,
    pub jeton: Option<String>,
    pub corps: Value,
}

/// Un élément du faux téléphone.
#[derive(Debug, Clone, Default)]
pub(super) struct Element {
    pub id: String,
    pub parent: Option<String>,
    pub dossier: bool,
    pub titre: String,
    pub couleur: i64,
    pub epingle: bool,
    pub position: i64,
    pub modifie: i64,
    pub protege: bool,
    pub verrouille: bool,
    pub blocs: Vec<Block>,
}

impl Element {
    pub fn note(id: &str, parent: Option<&str>, titre: &str, blocs: Vec<Block>) -> Self {
        Self {
            id: id.into(),
            parent: parent.map(str::to_owned),
            titre: titre.into(),
            modifie: 1_000,
            blocs,
            ..Self::default()
        }
    }

    pub fn dossier(id: &str, parent: Option<&str>, titre: &str) -> Self {
        Self {
            dossier: true,
            ..Self::note(id, parent, titre, Vec::new())
        }
    }

    pub fn protege(mut self, verrouille: bool) -> Self {
        self.protege = true;
        self.verrouille = verrouille;
        self
    }
}

/// État du faux téléphone, modifiable par les tests.
#[derive(Debug, Default)]
pub(super) struct Etat {
    pub elements: Vec<Element>,
    pub code: String,
    /// Jeton délivré ; `None` = pont rouvert, tout jeton est refusé (401).
    pub jeton: Option<String>,
    pub horloge: i64,
    /// Réglage « modification depuis le navigateur » du téléphone.
    pub modifiable: bool,
    /// Le téléphone écrit dans cette note juste avant la prochaine écriture du connecteur.
    pub ecrire_avant: Option<String>,
    /// Les écritures sont faites, mais leur réponse se perd (câble débranché).
    pub sans_reponse: bool,
    /// Les écritures sont faites en mémoire, mais pas dans le fichier du téléphone, qui n'a plus de
    /// place : 507, avec le corps habituel et `erreur` (`WebApi.ecriture`).
    pub plein: bool,
}

pub(super) struct FauxTelephone {
    pub port: u16,
    pub etat: Arc<Mutex<Etat>>,
    recues: Arc<Mutex<Vec<Recue>>>,
}

pub(super) const CODE: &str = "246810";
pub(super) const JETON: &str = "jeton-invente-pour-les-essais-0123456789abcdef";

impl FauxTelephone {
    pub fn lancer(elements: Vec<Element>) -> Self {
        let etat = Arc::new(Mutex::new(Etat {
            elements,
            code: CODE.into(),
            jeton: Some(JETON.into()),
            horloge: 10_000,
            modifiable: true,
            ecrire_avant: None,
            sans_reponse: false,
            plein: false,
        }));
        let ecoute = TcpListener::bind("127.0.0.1:0").expect("port local");
        let port = ecoute.local_addr().expect("adresse locale").port();
        let recues = Arc::new(Mutex::new(Vec::new()));
        let (e, r) = (Arc::clone(&etat), Arc::clone(&recues));
        thread::spawn(move || {
            for flux in ecoute.incoming() {
                let Ok(flux) = flux else { break };
                let (e, r) = (Arc::clone(&e), Arc::clone(&r));
                thread::spawn(move || servir(flux, &e, &r));
            }
        });
        Self { port, etat, recues }
    }

    pub fn adresse(&self) -> String {
        format!("127.0.0.1:{}", self.port)
    }

    pub fn recues(&self) -> Vec<Recue> {
        self.recues.lock().unwrap().clone()
    }

    pub fn oublier_recues(&self) {
        self.recues.lock().unwrap().clear();
    }

    pub fn element(&self, id: &str) -> Option<Element> {
        self.etat
            .lock()
            .unwrap()
            .elements
            .iter()
            .find(|e| e.id == id)
            .cloned()
    }

    pub fn elements(&self) -> Vec<Element> {
        self.etat.lock().unwrap().elements.clone()
    }
}

fn servir(mut flux: TcpStream, etat: &Mutex<Etat>, recues: &Mutex<Vec<Recue>>) {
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
        .map(|(n, v)| (n.trim().to_ascii_lowercase(), v.trim().to_owned()))
        .collect();
    let en_tete = |nom: &str| en_tetes.iter().find(|(n, _)| n == nom).map(|(_, v)| v.clone());
    let longueur: usize = en_tete("content-length")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    let mut corps = tampon[fin + 4..].to_vec();
    while corps.len() < longueur {
        match flux.read(&mut morceau) {
            Ok(0) | Err(_) => return,
            Ok(n) => corps.extend_from_slice(&morceau[..n]),
        }
    }
    let recue = Recue {
        methode: premiere.first().copied().unwrap_or("").to_owned(),
        chemin: premiere.get(1).copied().unwrap_or("").to_owned(),
        jeton: en_tete("x-36-jeton"),
        corps: serde_json::from_slice(&corps).unwrap_or(Value::Null),
    };
    let perdue = recue.methode == "POST" && etat.lock().unwrap().sans_reponse;
    let (mut statut, mut reponse) = repondre(&mut etat.lock().unwrap(), &recue);
    if statut == 200 && recue.methode == "POST" && etat.lock().unwrap().plein {
        statut = 507;
        reponse["erreur"] = json!("Le téléphone n'a plus de place");
    }
    recues.lock().unwrap().push(recue);
    if perdue {
        return;
    }
    let texte = reponse.to_string();
    let brut = format!(
        "HTTP/1.1 {statut} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{texte}",
        texte.len()
    );
    let _ = flux.write_all(brut.as_bytes());
    let _ = flux.flush();
}

fn erreur(statut: u16, message: &str) -> (u16, Value) {
    (statut, json!({ "erreur": message }))
}

fn decoder(valeur: &str) -> String {
    let octets = valeur.as_bytes();
    let mut sortie = Vec::new();
    let mut i = 0;
    while i < octets.len() {
        if octets[i] == b'%'
            && i + 2 < octets.len()
            && let Ok(o) = u8::from_str_radix(&valeur[i + 1..i + 3], 16)
        {
            sortie.push(o);
            i += 3;
            continue;
        }
        sortie.push(if octets[i] == b'+' { b' ' } else { octets[i] });
        i += 1;
    }
    String::from_utf8_lossy(&sortie).into_owned()
}

fn requete_param(chemin: &str, nom: &str) -> Option<String> {
    let (_, requete) = chemin.split_once('?')?;
    requete
        .split('&')
        .filter_map(|p| p.split_once('='))
        .find(|(n, _)| *n == nom)
        .map(|(_, v)| decoder(v))
}

fn texte_de(blocs: &[Block]) -> String {
    blocs
        .iter()
        .map(|b| b.text.as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

fn repondre(etat: &mut Etat, r: &Recue) -> (u16, Value) {
    let adresse = r.chemin.split('?').next().unwrap_or("");
    if adresse == "/api/appairer" {
        return if r.corps.get("code").and_then(Value::as_str) == Some(etat.code.as_str()) {
            etat.jeton = Some(JETON.into());
            (200, json!({ "jeton": JETON }))
        } else {
            erreur(403, "Code incorrect")
        };
    }
    if etat.jeton.is_none() || r.jeton != etat.jeton {
        return erreur(401, "Jeton refusé");
    }
    let corps = &r.corps;
    let champ = |nom: &str| corps.get(nom).and_then(Value::as_str).unwrap_or("").to_owned();
    if r.methode == "POST" {
        if !etat.modifiable {
            return erreur(403, "Modification désactivée dans les réglages du téléphone");
        }
        if let Some(id) = etat.ecrire_avant.take()
            && let Some(e) = etat.elements.iter_mut().find(|e| e.id == id)
        {
            e.modifie += 1;
        }
        etat.horloge += 1;
    }
    let horloge = etat.horloge;
    let trouver = |etat: &Etat, id: &str| etat.elements.iter().position(|e| e.id == id);
    match (r.methode.as_str(), adresse) {
        ("GET", "/api/arbre") => {
            let items: Vec<Value> = etat
                .elements
                .iter()
                .map(|e| {
                    json!({
                        "id": e.id, "parent": e.parent,
                        "type": if e.dossier { "dossier" } else { "note" },
                        "titre": e.titre, "couleur": e.couleur, "epingle": e.epingle,
                        "position": e.position,
                        // Comme le téléphone : la dernière activité, pas la date de modification.
                        "modifie": e.modifie + 7, "expire": null,
                        "protege": e.protege, "verrouille": e.verrouille,
                        "dossiers": 0, "notes": 0,
                    })
                })
                .collect();
            (200, json!({ "items": items }))
        }
        ("GET", "/api/note") => {
            let id = requete_param(&r.chemin, "id").unwrap_or_default();
            let Some(i) = trouver(etat, &id) else {
                return erreur(404, "Note introuvable");
            };
            let e = &etat.elements[i];
            if e.dossier {
                return erreur(400, "Cet élément est un dossier");
            }
            if e.verrouille {
                return erreur(
                    423,
                    "Note protégée : ouvrez-la sur le téléphone pour la rendre lisible ici",
                );
            }
            (
                200,
                json!({
                    "id": e.id, "titre": e.titre, "couleur": e.couleur, "protege": e.protege,
                    "modifiable": true, "modifie": e.modifie, "blocs": e.blocs,
                }),
            )
        }
        ("GET", "/api/rechercher") => {
            let cherche = requete_param(&r.chemin, "texte")
                .unwrap_or_default()
                .to_lowercase();
            let resultats: Vec<Value> = etat
                .elements
                .iter()
                .filter(|e| !e.dossier)
                .filter_map(|e| {
                    let dans_titre = e.titre.to_lowercase().contains(&cherche);
                    let contenu = if e.verrouille {
                        String::new()
                    } else {
                        texte_de(&e.blocs)
                    };
                    let occurrences = contenu.to_lowercase().matches(&cherche).count();
                    (dans_titre || occurrences > 0).then(|| {
                        json!({
                            "id": e.id, "titre": e.titre, "parent": e.parent,
                            "dansTitre": dans_titre, "occurrences": occurrences,
                            "extrait": if occurrences > 0 { Value::from(contenu) } else { Value::Null },
                        })
                    })
                })
                .collect();
            (200, json!({ "total": resultats.len(), "resultats": resultats }))
        }
        ("POST", "/api/note") => {
            let Some(i) = trouver(etat, &champ("id")) else {
                return erreur(404, "Note introuvable");
            };
            let e = &mut etat.elements[i];
            if e.verrouille {
                return erreur(423, "Note verrouillée");
            }
            let base = corps.get("base").and_then(Value::as_i64).unwrap_or(0);
            if base > 0 && e.modifie > base {
                return erreur(
                    409,
                    "Cette note a été modifiée sur le téléphone : rechargez-la avant d'enregistrer",
                );
            }
            let Ok(blocs) = serde_json::from_value::<Vec<Block>>(corps["blocs"].clone()) else {
                return erreur(400, "Contenu illisible");
            };
            e.blocs = blocs;
            e.modifie = horloge;
            (200, json!({ "ok": true, "modifie": horloge }))
        }
        ("POST", "/api/creer") => {
            let id = format!("cree-{horloge}");
            let blocs = serde_json::from_value::<Vec<Block>>(corps["blocs"].clone()).unwrap_or_default();
            let parent = corps.get("parent").and_then(Value::as_str).map(str::to_owned);
            etat.elements.push(Element {
                id: id.clone(),
                parent,
                dossier: champ("type") == "dossier",
                titre: champ("titre"),
                couleur: corps.get("couleur").and_then(Value::as_i64).unwrap_or(0),
                modifie: horloge,
                blocs,
                ..Element::default()
            });
            (200, json!({ "id": id }))
        }
        ("POST", "/api/ajouter") => {
            let Some(i) = trouver(etat, &champ("id")) else {
                return erreur(404, "Note introuvable");
            };
            let Ok(blocs) = serde_json::from_value::<Vec<Block>>(corps["blocs"].clone()) else {
                return erreur(400, "Contenu illisible");
            };
            let e = &mut etat.elements[i];
            let n = blocs.len();
            if champ("position") == "debut" {
                e.blocs.splice(0..0, blocs);
            } else {
                e.blocs.extend(blocs);
            }
            e.modifie = horloge;
            (200, json!({ "ok": true, "ajoutes": n, "modifie": horloge }))
        }
        ("POST", "/api/renommer" | "/api/couleur" | "/api/epingler" | "/api/deplacer") => {
            let Some(i) = trouver(etat, &champ("id")) else {
                return erreur(404, "Élément introuvable");
            };
            let e = &mut etat.elements[i];
            match adresse {
                "/api/renommer" => e.titre = champ("titre"),
                "/api/couleur" => e.couleur = corps.get("couleur").and_then(Value::as_i64).unwrap_or(0),
                "/api/epingler" => {
                    e.epingle = corps.get("valeur").and_then(Value::as_bool).unwrap_or(!e.epingle);
                }
                _ => {
                    if e.protege {
                        return erreur(
                            403,
                            "Un élément protégé se déplace depuis le téléphone : la clé doit changer",
                        );
                    }
                    let parent = champ("parent");
                    e.parent = (!parent.is_empty()).then_some(parent);
                }
            }
            e.modifie = horloge;
            (200, json!({ "ok": true }))
        }
        ("POST", "/api/supprimer") => erreur(500, "le connecteur ne doit jamais supprimer"),
        _ => erreur(404, "Point d'entrée inconnu"),
    }
}
