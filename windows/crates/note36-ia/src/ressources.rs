//! Ressources MCP (FR-051) : chaque note lisible est une ressource `note://<id>` en Markdown
//! enrichi (FR-015), que le client peut joindre au contexte sans appel d'outil.
//!
//! - `resources/list` : les notes non protégées, triées par id (ordre stable d'une page à
//!   l'autre), 100 par page. Le curseur est l'id de la dernière note de la page : une note créée
//!   ou supprimée entre deux pages ne décale pas les suivantes.
//! - `resources/templates/list` : le modèle `note://{id}`.
//! - `resources/read {uri}` : le Markdown de la note. Uri mal formée, inconnue, ou qui désigne
//!   un dossier → -32002 « Ressource introuvable » ; note protégée → -32002 avec le refus de
//!   `lire_note`, sans contenu.

use std::sync::Arc;

use note36_core::markdown::{MiseEnForme, note_vers_markdown_en};
use note36_core::modele::Item;
use serde_json::{Map, Value, json};

use crate::contexte::Contexte;
use crate::jsonrpc::ErreurRpc;
use crate::outils_lecture::{FUSEAU, REFUS_NOTE_PROTEGEE, Vue};

/// Préfixe des adresses de ressources.
pub const SCHEMA_URI: &str = "note://";
/// Type des contenus.
pub const TYPE_MARKDOWN: &str = "text/markdown";
/// Notes par page de `resources/list`.
pub const PAR_PAGE: usize = 100;
/// Code MCP « ressource introuvable ».
pub const RESSOURCE_INTROUVABLE: i64 = -32002;
/// Message de -32002.
pub const MESSAGE_INTROUVABLE: &str = "Ressource introuvable";

fn introuvable(message: &str) -> ErreurRpc {
    ErreurRpc {
        code: RESSOURCE_INTROUVABLE,
        message: message.to_owned(),
    }
}

fn items(contexte: &Contexte) -> Result<Arc<Vec<Item>>, ErreurRpc> {
    let magasin = contexte.magasin().map_err(|e| {
        journal!("ressources : magasin inaccessible : {e}");
        ErreurRpc::interne()
    })?;
    magasin.lire().map_err(|e| {
        journal!("ressources : lecture impossible : {e}");
        ErreurRpc::interne()
    })
}

/// `resources/list` ; `curseur` : l'id de la dernière note de la page précédente.
pub fn lister(contexte: &Contexte, curseur: Option<&str>) -> Result<Value, ErreurRpc> {
    let items = items(contexte)?;
    let vue = Vue::new(&items);
    let mut notes: Vec<&Item> = items
        .iter()
        .filter(|i| i.est_note() && vue.visible(i) && !vue.protege(i))
        .filter(|i| curseur.is_none_or(|c| i.id.as_str() > c))
        .collect();
    notes.sort_by(|a, b| a.id.cmp(&b.id));
    let suite = notes.len() > PAR_PAGE;
    notes.truncate(PAR_PAGE);
    let ressources: Vec<Value> = notes
        .iter()
        .map(|n| {
            json!({
                "uri": format!("{SCHEMA_URI}{}", n.id),
                "name": n.title,
                "mimeType": TYPE_MARKDOWN,
            })
        })
        .collect();
    let mut resultat = Map::new();
    resultat.insert("resources".into(), Value::Array(ressources));
    if suite && let Some(derniere) = notes.last() {
        resultat.insert("nextCursor".into(), derniere.id.clone().into());
    }
    Ok(Value::Object(resultat))
}

/// `resources/templates/list`.
pub fn modeles() -> Value {
    json!({
        "resourceTemplates": [{
            "uriTemplate": format!("{SCHEMA_URI}{{id}}"),
            "name": "Note de 36Note",
            "description": "Une note de 36Note en Markdown, par son id (voir l'outil « lister »). \
                            Les notes protégées ne sont pas lisibles.",
            "mimeType": TYPE_MARKDOWN,
        }]
    })
}

/// `resources/read {uri}`.
pub fn lire(contexte: &Contexte, uri: &str) -> Result<Value, ErreurRpc> {
    let id = uri
        .strip_prefix(SCHEMA_URI)
        .filter(|id| !id.is_empty() && !id.contains(['/', '?', '#']))
        .ok_or_else(|| introuvable(MESSAGE_INTROUVABLE))?;
    let items = items(contexte)?;
    let vue = Vue::new(&items);
    let note = vue.element(id).ok_or_else(|| introuvable(MESSAGE_INTROUVABLE))?;
    // Comme `lire_note` : protégée d'abord, avant même de dire si c'est un dossier.
    if vue.protege(note) {
        return Err(introuvable(REFUS_NOTE_PROTEGEE));
    }
    if !note.est_note() {
        return Err(introuvable(MESSAGE_INTROUVABLE));
    }
    let texte = note_vers_markdown_en(note, &note.blocks, FUSEAU, MiseEnForme::Enrichie);
    Ok(json!({
        "contents": [{ "uri": uri, "mimeType": TYPE_MARKDOWN, "text": texte }]
    }))
}

#[cfg(test)]
mod tests;
