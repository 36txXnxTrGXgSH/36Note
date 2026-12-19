//! JSON-RPC 2.0, écrit à la main (cahier des charges, § 4) : analyse d'une ligne reçue et
//! écriture des réponses.
//!
//! Règles appliquées :
//! - JSON illisible → -32700, identifiant `null` ;
//! - lot (tableau), valeur qui n'est pas un objet, identifiant invalide → -32600, identifiant
//!   `null` ;
//! - `jsonrpc` absent ou différent de `"2.0"`, `method` absente ou pas un texte, `params` qui
//!   n'est ni un objet ni un tableau → -32600 avec l'identifiant de la requête ;
//! - une **notification** (objet sans `id`, avec une `method`) ne reçoit jamais de réponse, même
//!   mal formée ;
//! - une réponse envoyée par le client (`result` ou `error` sans `method`) est ignorée : le
//!   serveur n'envoie aucune requête.
//!
//! Comme le demande MCP, un identifiant est un texte ou un nombre entier (`null` est refusé).

use serde_json::{Map, Value, json};

/// Version de JSON-RPC.
pub const VERSION_JSONRPC: &str = "2.0";

/// JSON illisible.
pub const ERREUR_ANALYSE: i64 = -32700;
/// Requête invalide.
pub const REQUETE_INVALIDE: i64 = -32600;
/// Méthode inconnue.
pub const METHODE_INCONNUE: i64 = -32601;
/// Paramètres invalides.
pub const PARAMETRES_INVALIDES: i64 = -32602;
/// Erreur interne.
pub const ERREUR_INTERNE: i64 = -32603;
/// Données occupées (FR-113, plage « erreur du serveur » de JSON-RPC) : rien n'a été écrit,
/// l'appel peut être refait dans un instant.
pub const DONNEES_OCCUPEES: i64 = -32001;
/// Message de [`DONNEES_OCCUPEES`].
pub const MESSAGE_OCCUPE: &str = "Les données de 36Note sont occupées par un autre programme : rien n'a été écrit, réessayez dans un instant";

/// Erreur JSON-RPC renvoyée au client (`error: {code, message}`). Le message est en français et
/// ne contient jamais de détail sensible (chemin, contenu de note).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ErreurRpc {
    pub code: i64,
    pub message: String,
}

impl ErreurRpc {
    /// -32700.
    pub fn analyse() -> Self {
        Self {
            code: ERREUR_ANALYSE,
            message: "JSON illisible".to_owned(),
        }
    }

    /// -32600.
    pub fn requete_invalide(message: impl Into<String>) -> Self {
        Self {
            code: REQUETE_INVALIDE,
            message: message.into(),
        }
    }

    /// -32601.
    pub fn methode_inconnue(methode: &str) -> Self {
        Self {
            code: METHODE_INCONNUE,
            message: format!("Méthode inconnue : {methode}"),
        }
    }

    /// -32602.
    pub fn parametres_invalides(message: impl Into<String>) -> Self {
        Self {
            code: PARAMETRES_INVALIDES,
            message: message.into(),
        }
    }

    /// [`DONNEES_OCCUPEES`] : magasin occupé, réessayer (FR-113).
    pub fn occupe() -> Self {
        Self {
            code: DONNEES_OCCUPEES,
            message: MESSAGE_OCCUPE.to_owned(),
        }
    }

    /// -32603, sans détail (le détail va sur la sortie d'erreur).
    pub fn interne() -> Self {
        Self {
            code: ERREUR_INTERNE,
            message: "Erreur interne du connecteur".to_owned(),
        }
    }
}

/// Message reçu, une fois analysé.
#[derive(Debug, Clone, PartialEq)]
pub enum Message {
    /// Requête : elle attend une réponse portant `id`.
    Requete {
        id: Value,
        methode: String,
        /// `None` si `params` est absent ou `null` ; sinon un objet ou un tableau.
        params: Option<Value>,
    },
    /// Notification : jamais de réponse.
    Notification { methode: String, params: Option<Value> },
    /// Message à ignorer sans réponse (notification mal formée, réponse du client) ; la raison
    /// est pour le journal.
    Ignore(&'static str),
}

/// Requête refusée avant d'être traitée : la réponse d'erreur et l'identifiant qu'elle porte.
#[derive(Debug, Clone, PartialEq)]
pub struct Refus {
    pub id: Value,
    pub erreur: ErreurRpc,
}

impl Refus {
    fn sans_id(erreur: ErreurRpc) -> Self {
        Self {
            id: Value::Null,
            erreur,
        }
    }
}

/// Analyse une ligne reçue (sans le `\n`).
pub fn analyser(ligne: &[u8]) -> Result<Message, Refus> {
    let valeur: Value = serde_json::from_slice(ligne).map_err(|_| Refus::sans_id(ErreurRpc::analyse()))?;
    let objet = match valeur {
        Value::Object(objet) => objet,
        Value::Array(_) => {
            return Err(Refus::sans_id(ErreurRpc::requete_invalide(
                "Les lots (tableaux de messages) ne sont pas pris en charge",
            )));
        }
        _ => {
            return Err(Refus::sans_id(ErreurRpc::requete_invalide(
                "Un message JSON-RPC doit être un objet",
            )));
        }
    };

    let version_correcte = objet.get("jsonrpc").and_then(Value::as_str) == Some(VERSION_JSONRPC);
    let methode = objet.get("method");

    let Some(id) = objet.get("id") else {
        return sans_identifiant(&objet, methode, version_correcte);
    };
    if methode.is_none() && (objet.contains_key("result") || objet.contains_key("error")) {
        return Ok(Message::Ignore(
            "réponse du client alors qu'aucune requête n'a été envoyée",
        ));
    }
    if !identifiant_valide(id) {
        return Err(Refus::sans_id(ErreurRpc::requete_invalide(
            "L'identifiant « id » doit être un texte ou un nombre entier",
        )));
    }
    let refus = |message: &str| Refus {
        id: id.clone(),
        erreur: ErreurRpc::requete_invalide(message),
    };
    if !version_correcte {
        return Err(refus("Le champ « jsonrpc » doit valoir \"2.0\""));
    }
    let Some(Value::String(methode)) = methode else {
        return Err(refus("Le champ « method » doit être un texte"));
    };
    let params = parametres(&objet)
        .ok_or_else(|| refus("Le champ « params », s'il est présent, doit être un objet ou un tableau"))?;
    Ok(Message::Requete {
        id: id.clone(),
        methode: methode.clone(),
        params,
    })
}

/// Objet sans `id` : notification, réponse du client sans identifiant, ou requête invalide.
fn sans_identifiant(
    objet: &Map<String, Value>,
    methode: Option<&Value>,
    version_correcte: bool,
) -> Result<Message, Refus> {
    match methode {
        Some(Value::String(methode)) => {
            if !version_correcte {
                return Ok(Message::Ignore("notification sans « jsonrpc » valant \"2.0\""));
            }
            Ok(match parametres(objet) {
                Some(params) => Message::Notification {
                    methode: methode.clone(),
                    params,
                },
                None => Message::Ignore("notification aux paramètres invalides"),
            })
        }
        None if objet.contains_key("result") || objet.contains_key("error") => {
            Ok(Message::Ignore("réponse du client sans identifiant"))
        }
        // Ni requête, ni notification, ni réponse : JSON-RPC demande une erreur -32600
        // d'identifiant `null`.
        _ => Err(Refus::sans_id(ErreurRpc::requete_invalide(
            "Requête invalide : « method » manquant ou n'est pas un texte",
        ))),
    }
}

/// `params` : `Some(None)` absent ou `null`, `Some(Some(v))` objet ou tableau, `None` invalide.
fn parametres(objet: &Map<String, Value>) -> Option<Option<Value>> {
    match objet.get("params") {
        None | Some(Value::Null) => Some(None),
        Some(valeur @ (Value::Object(_) | Value::Array(_))) => Some(Some(valeur.clone())),
        Some(_) => None,
    }
}

/// Un identifiant MCP : texte ou nombre entier.
fn identifiant_valide(id: &Value) -> bool {
    match id {
        Value::String(_) => true,
        Value::Number(nombre) => nombre.is_i64() || nombre.is_u64(),
        _ => false,
    }
}

/// Ligne de réponse réussie (sans `\n`).
pub fn reponse(id: &Value, resultat: Value) -> String {
    json!({ "jsonrpc": VERSION_JSONRPC, "id": id, "result": resultat }).to_string()
}

/// Ligne de réponse d'erreur (sans `\n`).
pub fn reponse_erreur(id: &Value, erreur: &ErreurRpc) -> String {
    json!({
        "jsonrpc": VERSION_JSONRPC,
        "id": id,
        "error": { "code": erreur.code, "message": erreur.message },
    })
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn refus(ligne: &str) -> Refus {
        analyser(ligne.as_bytes()).unwrap_err()
    }

    #[test]
    fn requete_valide() {
        let message = analyser(br#"{"jsonrpc":"2.0","id":7,"method":"ping","params":{}}"#).unwrap();
        assert_eq!(
            message,
            Message::Requete {
                id: json!(7),
                methode: "ping".into(),
                params: Some(json!({})),
            }
        );
        let message = analyser(br#"{"jsonrpc":"2.0","id":"a-1","method":"ping","params":null}"#).unwrap();
        assert_eq!(
            message,
            Message::Requete {
                id: json!("a-1"),
                methode: "ping".into(),
                params: None,
            }
        );
    }

    #[test]
    fn json_illisible() {
        for ligne in ["{", "", "nimporte", "{\"jsonrpc\":\"2.0\",}"] {
            assert_eq!(refus(ligne), Refus::sans_id(ErreurRpc::analyse()), "{ligne}");
        }
        // UTF-8 invalide.
        assert_eq!(
            analyser(b"{\"a\":\"\xff\"}").unwrap_err().erreur.code,
            ERREUR_ANALYSE
        );
    }

    #[test]
    fn lots_et_valeurs_non_objets() {
        for ligne in [
            "[]",
            r#"[{"jsonrpc":"2.0","id":1,"method":"ping"}]"#,
            "1",
            "\"x\"",
            "null",
        ] {
            let r = refus(ligne);
            assert_eq!(r.id, Value::Null, "{ligne}");
            assert_eq!(r.erreur.code, REQUETE_INVALIDE, "{ligne}");
        }
    }

    #[test]
    fn identifiants_invalides() {
        for id in ["null", "1.5", "true", "{}", "[1]"] {
            let r = refus(&format!(r#"{{"jsonrpc":"2.0","id":{id},"method":"ping"}}"#));
            assert_eq!(r.id, Value::Null, "{id}");
            assert_eq!(r.erreur.code, REQUETE_INVALIDE, "{id}");
        }
    }

    #[test]
    fn champs_invalides_avec_identifiant() {
        for ligne in [
            r#"{"id":3,"method":"ping"}"#,
            r#"{"jsonrpc":"1.0","id":3,"method":"ping"}"#,
            r#"{"jsonrpc":"2.0","id":3}"#,
            r#"{"jsonrpc":"2.0","id":3,"method":12}"#,
            r#"{"jsonrpc":"2.0","id":3,"method":"ping","params":"x"}"#,
            r#"{"jsonrpc":"2.0","id":3,"method":"ping","params":4}"#,
        ] {
            let r = refus(ligne);
            assert_eq!(r.id, json!(3), "{ligne}");
            assert_eq!(r.erreur.code, REQUETE_INVALIDE, "{ligne}");
        }
    }

    #[test]
    fn objet_sans_method_ni_id() {
        let r = refus(r#"{"jsonrpc":"2.0","foo":"bar"}"#);
        assert_eq!(r.id, Value::Null);
        assert_eq!(r.erreur.code, REQUETE_INVALIDE);
    }

    #[test]
    fn notifications_jamais_refusees() {
        assert_eq!(
            analyser(br#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#).unwrap(),
            Message::Notification {
                methode: "notifications/initialized".into(),
                params: None,
            }
        );
        // Mal formées : ignorées, sans réponse.
        for ligne in [
            r#"{"method":"notifications/initialized"}"#,
            r#"{"jsonrpc":"2.0","method":"x","params":3}"#,
        ] {
            assert!(
                matches!(analyser(ligne.as_bytes()).unwrap(), Message::Ignore(_)),
                "{ligne}"
            );
        }
    }

    #[test]
    fn reponses_du_client_ignorees() {
        for ligne in [
            r#"{"jsonrpc":"2.0","id":1,"result":{}}"#,
            r#"{"jsonrpc":"2.0","id":1,"error":{"code":1,"message":"x"}}"#,
            r#"{"jsonrpc":"2.0","result":{}}"#,
        ] {
            assert!(
                matches!(analyser(ligne.as_bytes()).unwrap(), Message::Ignore(_)),
                "{ligne}"
            );
        }
    }

    #[test]
    fn ecriture_des_reponses() {
        assert_eq!(
            reponse(&json!(1), json!({})),
            r#"{"jsonrpc":"2.0","id":1,"result":{}}"#
        );
        assert_eq!(
            reponse_erreur(&Value::Null, &ErreurRpc::analyse()),
            r#"{"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":"JSON illisible"}}"#
        );
        // Un saut de ligne dans un texte est échappé : une réponse tient toujours sur une ligne.
        assert!(!reponse(&json!("a"), json!({"t": "un\ndeux"})).contains('\n'));
    }
}
