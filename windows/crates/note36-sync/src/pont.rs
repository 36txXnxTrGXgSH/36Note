//! Client du pont de 36Note Android (FR-082) : HTTP/1.1 minimal écrit à la main sur
//! `TcpStream`, vers **une seule** adresse choisie par l'utilisateur (cahier § 5 : « Réseau :
//! uniquement le pont du téléphone »).
//!
//! - Adresse : IPv4 ou IPv6 **littérale**, ou `localhost` (câble USB avec `adb forward`, connexion
//!   à `127.0.0.1` sans aucune résolution de nom) ; port 8037 par défaut. Toute autre forme (nom
//!   d'hôte, URL, chemin) est refusée avant la moindre connexion : aucune requête DNS.
//! - Chaque requête : une connexion, `Host` = adresse:port, `Connection: close`, `X-36-Jeton`
//!   une fois appairé, `Content-Type: application/json` et `Content-Length` pour un corps ;
//!   connexion, lecture et écriture limitées à 15 s ; réponse de plus de 32 Mio refusée.
//! - Erreurs typées ([`ErreurPont`]) ; le message du pont (`{"erreur": …}`) est relayé tel quel
//!   (« Code incorrect », « Trop de codes erronés… »).
//! - Jeton : gardé dans le Gestionnaire d'identification de Windows (D-011, [`crate::secrets`]),
//!   jamais dans un fichier.
//! - `adb forward tcp:8037 tcp:8037` : lancé **seulement sur un clic** de l'utilisateur, si
//!   `adb.exe` est trouvé (D-011, [`trouver_adb`], [`lancer_adb_forward`]).

#[cfg(test)]
pub(crate) mod faux_pont;
#[cfg(test)]
mod tests;

use std::io::{self, Read, Write};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::Duration;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use zeroize::Zeroizing;

use note36_core::modele::Item;

/// Port du pont (câble USB : `adb forward tcp:8037 tcp:8037`).
pub const PORT_PAR_DEFAUT: u16 = 8037;
/// Délai de connexion, de lecture et d'écriture.
pub const DELAI: Duration = Duration::from_secs(15);
/// Taille maximale d'une réponse.
pub const REPONSE_MAX: usize = 32 * 1024 * 1024;
/// Nom annoncé au téléphone à l'appairage.
pub const NOM_CLIENT: &str = "36Note Windows";
/// Identifiants par requête `/api/sync/lire` (borne du pont).
pub const LECTURE_MAX: usize = 500;
/// Taille maximale des en-têtes d'une réponse.
const EN_TETES_MAX: usize = 64 * 1024;

/// Erreurs du client. Aucune ne contient le jeton ni un contenu de note.
#[derive(Debug, thiserror::Error)]
pub enum ErreurPont {
    /// Forme refusée avant connexion (nom d'hôte, URL, port invalide…).
    #[error(
        "adresse du téléphone invalide : {0:?} (une adresse IP, ou localhost, suivie au besoin de :port)"
    )]
    AdresseInvalide(String),
    /// Connexion impossible, délai dépassé, liaison coupée.
    #[error("téléphone injoignable : {0}")]
    Injoignable(String),
    /// La demande (`POST`) est partie en entier et sa réponse n'est pas arrivée, ou est illisible :
    /// le téléphone l'a peut-être exécutée.
    #[error("le téléphone n'a pas répondu ({0}) : la demande a peut-être été exécutée")]
    ReponsePerdue(String),
    /// Pas encore appairé.
    #[error("téléphone non appairé : saisissez le code affiché sur le téléphone")]
    NonAppaire,
    /// 401 : jeton refusé (le pont a été rouvert) : réappairer.
    #[error("le jeton n'est plus valable : appairez de nouveau le téléphone")]
    JetonExpire,
    /// 403 : refus du pont (code incorrect, synchronisation réservée au câble…).
    #[error("{0}")]
    Refuse(String),
    #[error("adresse inconnue du pont : {0}")]
    Introuvable(String),
    /// 409 : l'état du téléphone a changé.
    #[error("{0}")]
    Conflit(String),
    #[error("requête trop volumineuse pour le pont : {0}")]
    TropGros(String),
    #[error("type de contenu refusé par le pont : {0}")]
    TypeRefuse(String),
    /// 423 : élément verrouillé sur le téléphone.
    #[error("{0}")]
    Verrouille(String),
    #[error("le pont a répondu {statut} : {message}")]
    Statut { statut: u16, message: String },
    #[error("réponse du pont illisible")]
    ReponseIllisible,
    #[error("réponse du pont trop volumineuse")]
    ReponseTropGrande,
}

impl ErreurPont {
    fn depuis_statut(statut: u16, corps: &[u8]) -> Self {
        let message = serde_json::from_slice::<Value>(corps)
            .ok()
            .and_then(|v| v.get("erreur").and_then(Value::as_str).map(str::to_owned))
            .unwrap_or_else(|| format!("statut {statut}"));
        match statut {
            401 => Self::JetonExpire,
            403 => Self::Refuse(message),
            404 => Self::Introuvable(message),
            409 => Self::Conflit(message),
            413 => Self::TropGros(message),
            415 => Self::TypeRefuse(message),
            423 => Self::Verrouille(message),
            _ => Self::Statut { statut, message },
        }
    }
}

/// Adresse du pont, déjà vérifiée.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdressePont {
    ip: IpAddr,
    port: u16,
    hote: String,
}

impl AdressePont {
    /// `192.168.1.5`, `192.168.1.5:8037`, `::1`, `[fe80::1]:8037`, `localhost`, `localhost:8037`.
    pub fn analyser(texte: &str) -> Result<Self, ErreurPont> {
        let refus = || ErreurPont::AdresseInvalide(texte.to_owned());
        let texte_net = texte.trim();
        let port = |p: &str| p.parse::<u16>().ok().filter(|p| *p != 0).ok_or_else(refus);
        let (ip, port, localhost) = if let Some(reste) = texte_net.strip_prefix('[') {
            let (ip, apres) = reste.split_once(']').ok_or_else(refus)?;
            let ip: Ipv6Addr = ip.parse().map_err(|_| refus())?;
            let port = match apres {
                "" => PORT_PAR_DEFAUT,
                _ => port(apres.strip_prefix(':').ok_or_else(refus)?)?,
            };
            (IpAddr::V6(ip), port, false)
        } else if let Ok(ip) = texte_net.parse::<Ipv6Addr>() {
            (IpAddr::V6(ip), PORT_PAR_DEFAUT, false)
        } else {
            let (hote, port) = match texte_net.split_once(':') {
                Some((hote, p)) => (hote, port(p)?),
                None => (texte_net, PORT_PAR_DEFAUT),
            };
            if hote.eq_ignore_ascii_case("localhost") {
                (IpAddr::V4(Ipv4Addr::LOCALHOST), port, true)
            } else {
                // Quatre nombres décimaux seulement : « 1.2.3 » ou « 0x7f.1 » ne passent pas.
                let ip: Ipv4Addr = hote.parse().map_err(|_| refus())?;
                (IpAddr::V4(ip), port, false)
            }
        };
        let hote = match (localhost, ip) {
            (true, _) => format!("localhost:{port}"),
            (false, IpAddr::V6(ip)) => format!("[{ip}]:{port}"),
            (false, IpAddr::V4(ip)) => format!("{ip}:{port}"),
        };
        Ok(Self { ip, port, hote })
    }

    pub fn socket(&self) -> SocketAddr {
        SocketAddr::new(self.ip, self.port)
    }

    /// Valeur de l'en-tête `Host`.
    pub fn hote(&self) -> &str {
        &self.hote
    }
}

/// Un élément du manifeste `/api/sync/etat`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ElementManifeste {
    pub id: String,
    pub empreinte: String,
    #[serde(default)]
    pub modifie: i64,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Un avis de suppression du téléphone.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AvisTelephone {
    pub id: String,
    #[serde(default)]
    pub supprime_le: i64,
    #[serde(default)]
    pub origine: String,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// `GET /api/sync/etat`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EtatSync {
    pub api: i64,
    #[serde(default)]
    pub appareil: String,
    #[serde(default)]
    pub version: String,
    /// D-032 : nombre d'éléments et empreinte de la liste, déclarés par le téléphone.
    #[serde(default)]
    pub nombre: Option<usize>,
    #[serde(default)]
    pub empreinte_liste: Option<String>,
    #[serde(default)]
    pub elements: Vec<ElementManifeste>,
    #[serde(default)]
    pub suppressions: Vec<AvisTelephone>,
    /// Images citées par une note et dont le fichier manque ; pas dit avant la 1.28.
    #[serde(default)]
    pub images_absentes: Option<Vec<String>>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// `POST /api/sync/lire`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LectureSync {
    #[serde(default)]
    pub elements: Vec<Item>,
    #[serde(default)]
    pub absents: Vec<String>,
}

/// Une écriture de `/api/sync/appliquer`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EcritureSync {
    pub item: Item,
    pub empreinte_attendue: Option<String>,
}

/// Une suppression de `/api/sync/appliquer`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SuppressionSync {
    pub id: String,
    pub empreinte_attendue: String,
}

/// Corps de `/api/sync/appliquer`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DemandeSync {
    pub ecrire: Vec<EcritureSync>,
    pub supprimer: Vec<SuppressionSync>,
    pub images: std::collections::BTreeMap<String, String>,
}

/// Résultat d'un élément de `/api/sync/appliquer`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResultatSync {
    pub id: String,
    pub statut: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub empreinte: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub erreur: Option<String>,
}

/// Réponse de `/api/sync/appliquer`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReponseSync {
    #[serde(default)]
    pub ecrits: Vec<ResultatSync>,
    #[serde(default)]
    pub supprimes: Vec<ResultatSync>,
    #[serde(default)]
    pub images: Vec<ResultatSync>,
}

/// Identifiant transmis dans une adresse : celui des éléments du pont.
fn identifiant_pont(id: &str) -> bool {
    (1..=64).contains(&id.len()) && id.bytes().all(|o| o.is_ascii_alphanumeric() || o == b'-')
}

/// Le client d'un pont.
pub struct ClientPont {
    adresse: AdressePont,
    jeton: Option<Zeroizing<String>>,
    delai: Duration,
    /// Tests : répond à la place du réseau (des milliers de synchronisations, sans connexion).
    #[cfg(test)]
    direct: Option<faux_pont::Direct>,
}

impl std::fmt::Debug for ClientPont {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ClientPont")
            .field("adresse", &self.adresse.hote)
            .field("appaire", &self.jeton.is_some())
            .finish()
    }
}

impl ClientPont {
    pub fn new(adresse: AdressePont) -> Self {
        Self {
            adresse,
            jeton: None,
            delai: DELAI,
            #[cfg(test)]
            direct: None,
        }
    }

    /// Client déjà appairé (jeton relu du Gestionnaire d'identification).
    pub fn avec_jeton(adresse: AdressePont, jeton: &str) -> Self {
        Self {
            jeton: Some(Zeroizing::new(jeton.to_owned())),
            ..Self::new(adresse)
        }
    }

    #[cfg(test)]
    pub(crate) fn avec_delai(mut self, delai: Duration) -> Self {
        self.delai = delai;
        self
    }

    #[cfg(test)]
    pub(crate) fn avec_direct(mut self, direct: faux_pont::Direct) -> Self {
        self.direct = Some(direct);
        self
    }

    pub fn adresse(&self) -> &AdressePont {
        &self.adresse
    }

    /// Jeton obtenu à l'appairage, à confier au Gestionnaire d'identification.
    pub fn jeton(&self) -> Option<&str> {
        self.jeton.as_ref().map(|j| j.as_str())
    }

    /// `POST /api/appairer {code, nom}` : échange le code à six chiffres affiché sur le téléphone
    /// contre un jeton, gardé par ce client.
    pub fn appairer(&mut self, code: &str) -> Result<(), ErreurPont> {
        #[derive(Deserialize)]
        struct Reponse {
            jeton: String,
        }
        let corps = serde_json::json!({ "code": code, "nom": NOM_CLIENT });
        let reponse: Reponse = self.json("POST", "/api/appairer", Some(&corps), false)?;
        if reponse.jeton.is_empty() {
            return Err(ErreurPont::ReponseIllisible);
        }
        self.jeton = Some(Zeroizing::new(reponse.jeton));
        Ok(())
    }

    /// `GET /api/sync/etat`.
    pub fn etat_sync(&self) -> Result<EtatSync, ErreurPont> {
        self.json("GET", "/api/sync/etat", None::<&Value>, true)
    }

    /// `POST /api/sync/lire`, par paquets de [`LECTURE_MAX`]. Le téléphone ne borne pas sa réponse :
    /// un paquet qui dépasse [`REPONSE_MAX`], ou sa propre mémoire (500), est redemandé en deux
    /// moitiés.
    pub fn lire_sync(&self, ids: &[String]) -> Result<LectureSync, ErreurPont> {
        let mut lecture = LectureSync::default();
        let mut paquets: Vec<&[String]> = ids.chunks(LECTURE_MAX).rev().collect();
        while let Some(paquet) = paquets.pop() {
            let demande = serde_json::json!({ "ids": paquet });
            match self.json::<LectureSync, _>("POST", "/api/sync/lire", Some(&demande), true) {
                Ok(partie) => {
                    lecture.elements.extend(partie.elements);
                    lecture.absents.extend(partie.absents);
                }
                Err(ErreurPont::ReponseTropGrande | ErreurPont::Statut { statut: 500, .. })
                    if paquet.len() > 1 =>
                {
                    let (debut, fin) = paquet.split_at(paquet.len() / 2);
                    paquets.extend([fin, debut]);
                }
                Err(e) => return Err(e),
            }
        }
        Ok(lecture)
    }

    /// `GET /api/sync/image?id=` : contenu `.img` chiffré, `None` si absent (404).
    pub fn image_sync(&self, id: &str) -> Result<Option<String>, ErreurPont> {
        if !identifiant_pont(id) {
            return Err(ErreurPont::AdresseInvalide(id.to_owned()));
        }
        match self.requete("GET", &format!("/api/sync/image?id={id}"), None, true) {
            Ok(octets) => String::from_utf8(octets)
                .map(Some)
                .map_err(|_| ErreurPont::ReponseIllisible),
            Err(ErreurPont::Introuvable(_)) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// `POST /api/sync/appliquer`.
    pub fn appliquer_sync(&self, demande: &DemandeSync) -> Result<ReponseSync, ErreurPont> {
        self.json("POST", "/api/sync/appliquer", Some(demande), true)
    }

    /// `GET` d'une adresse JSON du pont (`/api/etat`, `/api/arbre`, `/api/note?id=`…), pour le
    /// connecteur (FR-087).
    pub fn obtenir_json(&self, chemin: &str) -> Result<Value, ErreurPont> {
        self.json("GET", chemin, None::<&Value>, true)
    }

    /// `POST` JSON vers une adresse du pont (`/api/creer`, `/api/renommer`…).
    pub fn envoyer_json(&self, chemin: &str, corps: &Value) -> Result<Value, ErreurPont> {
        self.json("POST", chemin, Some(corps), true).map_err(|e| match e {
            ErreurPont::ReponseIllisible => ErreurPont::ReponsePerdue(e.to_string()),
            autre => autre,
        })
    }

    fn json<T: DeserializeOwned, C: Serialize + ?Sized>(
        &self,
        methode: &str,
        chemin: &str,
        corps: Option<&C>,
        jeton: bool,
    ) -> Result<T, ErreurPont> {
        let corps = corps
            .map(|c| serde_json::to_vec(c).map_err(|_| ErreurPont::ReponseIllisible))
            .transpose()?;
        let octets = self.requete(methode, chemin, corps.as_deref(), jeton)?;
        serde_json::from_slice(&octets).map_err(|_| ErreurPont::ReponseIllisible)
    }

    /// Une requête, une connexion. Rend le corps d'une réponse 2xx.
    fn requete(
        &self,
        methode: &str,
        chemin: &str,
        corps: Option<&[u8]>,
        jeton: bool,
    ) -> Result<Vec<u8>, ErreurPont> {
        if !chemin.starts_with('/') || chemin.bytes().any(|o| o <= b' ' || o == 0x7f) {
            return Err(ErreurPont::AdresseInvalide(chemin.to_owned()));
        }
        let jeton = if jeton {
            Some(self.jeton.as_ref().ok_or(ErreurPont::NonAppaire)?)
        } else {
            None
        };
        #[cfg(test)]
        if let Some(direct) = &self.direct {
            let requete = faux_pont::RequeteRecue {
                methode: methode.to_owned(),
                chemin: chemin.to_owned(),
                en_tetes: (jeton.iter())
                    .map(|j| ("X-36-Jeton".to_owned(), j.to_string()))
                    .collect(),
                corps: corps.unwrap_or_default().to_vec(),
            };
            let reponse = direct(&requete)?;
            return corps_accepte(methode, chemin, &mut reponse.0.as_slice());
        }
        let injoignable = |e: io::Error| ErreurPont::Injoignable(e.to_string());
        let mut flux = TcpStream::connect_timeout(&self.adresse.socket(), self.delai).map_err(injoignable)?;
        flux.set_read_timeout(Some(self.delai)).map_err(injoignable)?;
        flux.set_write_timeout(Some(self.delai)).map_err(injoignable)?;

        let mut tete = Zeroizing::new(format!(
            "{methode} {chemin} HTTP/1.1\r\nHost: {}\r\nConnection: close\r\nAccept: application/json\r\n",
            self.adresse.hote
        ));
        if let Some(jeton) = jeton {
            tete.push_str("X-36-Jeton: ");
            tete.push_str(jeton);
            tete.push_str("\r\n");
        }
        if let Some(corps) = corps {
            tete.push_str(&format!(
                "Content-Type: application/json\r\nContent-Length: {}\r\n",
                corps.len()
            ));
        }
        tete.push_str("\r\n");
        flux.write_all(tete.as_bytes()).map_err(injoignable)?;
        if let Some(corps) = corps {
            flux.write_all(corps).map_err(injoignable)?;
        }
        flux.flush().map_err(injoignable)?;
        corps_accepte(methode, chemin, &mut flux)
    }
}

/// Corps d'une réponse 2xx ; toute autre est une erreur.
fn corps_accepte(methode: &str, chemin: &str, flux: &mut impl Read) -> Result<Vec<u8>, ErreurPont> {
    // Une lecture et un appairage n'ont rien changé aux notes, même demandés par `POST`.
    let sans_effet = methode != "POST" || matches!(chemin, "/api/sync/lire" | "/api/appairer");
    let (statut, corps) = lire_reponse(flux).map_err(|e| match sans_effet {
        false => ErreurPont::ReponsePerdue(e.to_string()),
        true => e,
    })?;
    if (200..300).contains(&statut) {
        Ok(corps)
    } else {
        Err(ErreurPont::depuis_statut(statut, &corps))
    }
}

/// Lit une réponse HTTP/1.1 : statut et corps (`Content-Length`, `chunked`, ou jusqu'à la
/// fermeture), plafonnée à [`REPONSE_MAX`].
fn lire_reponse(flux: &mut impl Read) -> Result<(u16, Vec<u8>), ErreurPont> {
    let injoignable = |e: io::Error| ErreurPont::Injoignable(e.to_string());
    let mut tampon = Vec::new();
    let mut morceau = [0u8; 8192];
    let fin_tete = loop {
        if let Some(position) = tampon.windows(4).position(|f| f == b"\r\n\r\n") {
            break position;
        }
        if tampon.len() > EN_TETES_MAX {
            return Err(ErreurPont::ReponseIllisible);
        }
        let n = flux.read(&mut morceau).map_err(injoignable)?;
        if n == 0 && tampon.is_empty() {
            // Le câble (`adb`) accepte la connexion même quand rien n'écoute sur le téléphone.
            return Err(ErreurPont::Injoignable(
                "« Serveur 36Note » est-il ouvert sur le téléphone ?".into(),
            ));
        }
        if n == 0 {
            return Err(ErreurPont::ReponseIllisible);
        }
        tampon.extend_from_slice(&morceau[..n]);
    };
    let tete = std::str::from_utf8(&tampon[..fin_tete]).map_err(|_| ErreurPont::ReponseIllisible)?;
    let mut lignes = tete.split("\r\n");
    let statut: u16 = lignes
        .next()
        .and_then(|l| l.strip_prefix("HTTP/1."))
        .and_then(|l| l.get(2..5))
        .and_then(|s| s.parse().ok())
        .ok_or(ErreurPont::ReponseIllisible)?;
    let mut longueur: Option<usize> = None;
    let mut morcele = false;
    for ligne in lignes {
        let Some((nom, valeur)) = ligne.split_once(':') else {
            continue;
        };
        let valeur = valeur.trim();
        if nom.eq_ignore_ascii_case("content-length") {
            longueur = Some(valeur.parse().map_err(|_| ErreurPont::ReponseIllisible)?);
        } else if nom.eq_ignore_ascii_case("transfer-encoding") && valeur.eq_ignore_ascii_case("chunked") {
            morcele = true;
        }
    }
    let mut corps = tampon[fin_tete + 4..].to_vec();
    if let Some(longueur) = longueur.filter(|_| !morcele) {
        if longueur > REPONSE_MAX {
            return Err(ErreurPont::ReponseTropGrande);
        }
        while corps.len() < longueur {
            let n = flux.read(&mut morceau).map_err(injoignable)?;
            if n == 0 {
                return Err(ErreurPont::Injoignable(
                    "liaison coupée pendant la réponse".into(),
                ));
            }
            corps.extend_from_slice(&morceau[..n]);
        }
        corps.truncate(longueur);
    } else {
        loop {
            if corps.len() > REPONSE_MAX + 64 * 1024 {
                return Err(ErreurPont::ReponseTropGrande);
            }
            let n = flux.read(&mut morceau).map_err(injoignable)?;
            if n == 0 {
                break;
            }
            corps.extend_from_slice(&morceau[..n]);
        }
        if morcele {
            corps = demorceler(&corps)?;
        }
    }
    if corps.len() > REPONSE_MAX {
        return Err(ErreurPont::ReponseTropGrande);
    }
    Ok((statut, corps))
}

/// Décode un corps `Transfer-Encoding: chunked` complet.
fn demorceler(brut: &[u8]) -> Result<Vec<u8>, ErreurPont> {
    let mut sortie = Vec::new();
    let mut reste = brut;
    loop {
        let fin = reste
            .windows(2)
            .position(|f| f == b"\r\n")
            .ok_or(ErreurPont::ReponseIllisible)?;
        let taille_hex = std::str::from_utf8(&reste[..fin]).map_err(|_| ErreurPont::ReponseIllisible)?;
        let taille = usize::from_str_radix(taille_hex.split(';').next().unwrap_or("").trim(), 16)
            .map_err(|_| ErreurPont::ReponseIllisible)?;
        reste = &reste[fin + 2..];
        if taille == 0 {
            return Ok(sortie);
        }
        if reste.len() < taille + 2 {
            return Err(ErreurPont::ReponseIllisible);
        }
        sortie.extend_from_slice(&reste[..taille]);
        if sortie.len() > REPONSE_MAX {
            return Err(ErreurPont::ReponseTropGrande);
        }
        reste = &reste[taille + 2..];
    }
}

/// Cherche `adb.exe` : le chemin réglé par l'utilisateur s'il existe, sinon le `PATH`.
pub fn trouver_adb(chemin_regle: Option<&Path>) -> Option<PathBuf> {
    if let Some(chemin) = chemin_regle {
        return chemin.is_file().then(|| chemin.to_path_buf());
    }
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|dossier| dossier.join("adb.exe"))
        .find(|candidat| candidat.is_file())
}

/// `adb forward tcp:<port> tcp:<port>` — **seulement** sur un clic de l'utilisateur (D-011),
/// jamais automatiquement. Aucun interpréteur de commandes : arguments passés tels quels.
pub fn lancer_adb_forward(adb: &Path, port: u16) -> io::Result<Output> {
    let regle = format!("tcp:{port}");
    Command::new(adb).args(["forward", &regle, &regle]).output()
}
