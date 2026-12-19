//! Outils des notes rapides (FR-050) : `notes_rapides_lister`, `note_rapide_creer`,
//! `note_rapide_ajouter`. L'IA prend des notes dans le même dossier que l'utilisateur (FR-028),
//! visibles aussitôt dans les onglets de l'application (surveillance du magasin, FR-009).
//!
//! - D-001 : la première ligne d'une note rapide **est** `Item.title`, le corps est `blocks` ;
//!   la création passe par la même règle que l'application ([`rapide::separer_titre`]).
//! - Lister n'écrit rien : si le dossier rapide n'existe pas encore, la liste est vide (il est
//!   créé par la première `note_rapide_creer`, comme dans l'application).
//! - Écritures : contrôle de protection, `Operations` (verrou, bornes, coffres D-028), puis une
//!   ligne au journal de l'IA, comme les autres outils d'écriture.

use note36_core::donnees_pc::Config;
use note36_core::magasin::Magasin;
use note36_core::modele::{BlockType, Item};
use note36_core::operations::{Operations, TOTAL_MAX};
use note36_core::rapide;
use note36_core::trousseau::Trousseau;
use serde_json::{Map, Value, json};

use crate::contexte::Contexte;
use crate::outils::{ErreurOutil, Outil, ResultatOutil};
use crate::outils_ecriture::{
    Visee, ecrire_journalise, ecrire_journalise_detaille, refus_operation, titre_de,
};
use crate::outils_lecture::{REFUS_NOTE_PROTEGEE, Vue, iso_8601};
use crate::outils_organisation::element_modifiable;

/// Longueur maximale d'un identifiant reçu.
const ID_MAX: u64 = 200;
/// Nombre de notes rendues par défaut, et au plus.
const LIMITE_DEFAUT: usize = 50;
const LIMITE_MAX: u64 = 200;
/// Longueur de l'extrait, en caractères.
pub const EXTRAIT_MAX: usize = 80;
/// Refus de `note_rapide_ajouter` sans note rapide.
pub const REFUS_AUCUNE_NOTE: &str = "Aucune note rapide : en créer une avec « note_rapide_creer »";

fn resultat(champs: Value) -> ResultatOutil {
    match champs {
        Value::Object(structure) => ResultatOutil::structure(structure),
        autre => ResultatOutil::texte(autre.to_string()),
    }
}

/// Le dossier rapide **existant** (sans le créer) : celui de `config.dossierRapideId`, sinon un
/// dossier racine du nom configuré (casse ignorée, le plus ancien) — même recherche que
/// `Operations::dossier_rapide`, sans écriture.
fn dossier_rapide_existant(magasin: &Magasin, items: &[Item]) -> Result<Option<String>, ErreurOutil> {
    let config = magasin.lire_fichier::<Config>()?.valeur;
    if let Some(id) = config.dossier_rapide_id.as_deref()
        && items.iter().any(|i| i.id == id && i.est_dossier())
    {
        return Ok(Some(id.to_owned()));
    }
    let nom = config.nom_dossier_rapide.trim().to_lowercase();
    Ok(items
        .iter()
        .filter(|i| i.est_dossier() && i.parent_id.is_none() && i.title.trim().to_lowercase() == nom)
        .min_by_key(|i| i.created_at)
        .map(|i| i.id.clone()))
}

/// Les notes rapides (enfants directs du dossier rapide), la plus récemment modifiée d'abord.
fn notes_rapides(magasin: &Magasin, items: &[Item]) -> Result<Vec<Item>, ErreurOutil> {
    let Some(dossier) = dossier_rapide_existant(magasin, items)? else {
        return Ok(Vec::new());
    };
    let mut notes: Vec<Item> = items
        .iter()
        .filter(|i| i.est_note() && i.parent_id.as_deref() == Some(dossier.as_str()))
        .cloned()
        .collect();
    notes.sort_by(|a, b| b.updated_at.cmp(&a.updated_at).then_with(|| a.id.cmp(&b.id)));
    Ok(notes)
}

/// Les premiers caractères du corps (paragraphes, listes, cellules), blancs resserrés.
pub(crate) fn extrait(item: &Item) -> String {
    let mut morceaux: Vec<&str> = Vec::new();
    for bloc in &item.blocks {
        if matches!(
            bloc.genre,
            BlockType::Text | BlockType::Bullet | BlockType::Numbered
        ) {
            morceaux.push(&bloc.text);
        }
        if let Some(table) = &bloc.table {
            morceaux.extend(table.rows.iter().flatten().map(String::as_str));
        }
    }
    let texte = morceaux
        .join(" ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    texte.chars().take(EXTRAIT_MAX).collect()
}

// ---------------------------------------------------------------- notes_rapides_lister

/// `notes_rapides_lister {limite?}`.
pub struct NotesRapidesLister;

impl Outil for NotesRapidesLister {
    fn nom(&self) -> &'static str {
        "notes_rapides_lister"
    }
    fn titre(&self) -> &'static str {
        "Lister les notes rapides"
    }
    fn description(&self) -> &'static str {
        "Liste les notes rapides de 36Note (le dossier des notes prises au vol), la plus \
         récemment modifiée d'abord : id, titre (première ligne), date de modification et un \
         extrait de 80 caractères. Une note protégée n'est donnée que par son titre."
    }
    fn schema(&self) -> Value {
        json!({
            "type": "object", "additionalProperties": false, "required": [],
            "properties": {
                "limite": { "type": "integer", "minimum": 1, "maximum": LIMITE_MAX,
                            "description": "Nombre de notes au plus (50 par défaut, 200 au plus)." },
            }
        })
    }
    fn appeler(
        &self,
        contexte: &Contexte,
        arguments: &Map<String, Value>,
    ) -> Result<ResultatOutil, ErreurOutil> {
        let limite = arguments
            .get("limite")
            .and_then(Value::as_u64)
            .and_then(|l| usize::try_from(l).ok())
            .unwrap_or(LIMITE_DEFAUT);
        let magasin = contexte.magasin()?;
        let items = magasin.lire()?;
        let vue = Vue::new(&items);
        // Seules les notes visibles comptent : une note cachée sous un coffre fermé ne se devine
        // pas, pas même par le total.
        let notes: Vec<Item> = notes_rapides(&magasin, &items)?
            .into_iter()
            .filter(|n| vue.visible(n))
            .collect();
        let total = notes.len();
        let liste: Vec<Value> = notes
            .iter()
            .take(limite)
            .map(|n| {
                let protegee = vue.protege(n);
                let titre = if n.title.is_empty() && !protegee {
                    rapide::titre_depuis_blocs(&n.blocks)
                } else {
                    n.title.clone()
                };
                let mut entree = json!({
                    "id": n.id,
                    "titre": titre,
                    "modifie": iso_8601(n.updated_at),
                    "protegee": protegee,
                });
                if !protegee && let Some(objet) = entree.as_object_mut() {
                    objet.insert("extrait".into(), extrait(n).into());
                }
                entree
            })
            .collect();
        Ok(resultat(json!({ "notes": liste, "total": total })))
    }
}

// ---------------------------------------------------------------- note_rapide_creer

/// `note_rapide_creer {texte}` → `{id, titre}`.
pub struct NoteRapideCreer;

impl Outil for NoteRapideCreer {
    fn nom(&self) -> &'static str {
        "note_rapide_creer"
    }
    fn titre(&self) -> &'static str {
        "Créer une note rapide"
    }
    fn description(&self) -> &'static str {
        "Crée une note rapide dans le dossier des notes rapides de 36Note (créé s'il n'existe \
         pas) : la première ligne du texte devient le titre, les suivantes le contenu. La note \
         apparaît aussitôt dans les onglets de l'application. Rend l'id et le titre."
    }
    fn schema(&self) -> Value {
        json!({
            "type": "object", "additionalProperties": false, "required": ["texte"],
            "properties": {
                "texte": { "type": "string", "maxLength": TOTAL_MAX,
                           "description": "Texte de la note : titre sur la première ligne." },
            }
        })
    }
    fn appeler(
        &self,
        contexte: &Contexte,
        arguments: &Map<String, Value>,
    ) -> Result<ResultatOutil, ErreurOutil> {
        let texte = arguments.get("texte").and_then(Value::as_str).unwrap_or_default();
        let magasin = contexte.magasin()?;
        let trousseau = Trousseau::nouveau();
        let operations = Operations::new(&magasin, &trousseau);
        let (ecrit, lignes) = ecrire_journalise_detaille(
            contexte,
            &magasin,
            self.nom(),
            Visee::NoteCreee,
            |avant, apres| format!("création de la note rapide « {} »", titre_de(avant, apres)),
            || operations.creer_note_rapide_rendue(texte),
        );
        let note = ecrit.map_err(|e| echec_apres_dossier(refus_operation(e), &lignes))?;
        let id = note.id.clone();
        let titre = note.title.clone();
        Ok(resultat(json!({ "id": id, "titre": titre })))
    }
}

// ---------------------------------------------------------------- note_rapide_ajouter

/// `note_rapide_ajouter {id?, texte}`.
pub struct NoteRapideAjouter;

impl Outil for NoteRapideAjouter {
    fn nom(&self) -> &'static str {
        "note_rapide_ajouter"
    }
    fn titre(&self) -> &'static str {
        "Ajouter à une note rapide"
    }
    fn description(&self) -> &'static str {
        "Ajoute du texte à la fin d'une note : celle d'id « id », ou sans « id » la note rapide \
         modifiée le plus récemment. Le texte prolonge le dernier paragraphe par de nouvelles \
         lignes, ou forme un nouveau paragraphe. Impossible pour une note protégée."
    }
    fn schema(&self) -> Value {
        json!({
            "type": "object", "additionalProperties": false, "required": ["texte"],
            "properties": {
                "id": { "type": "string", "minLength": 1, "maxLength": ID_MAX,
                        "description": "Id de la note ; par défaut la note rapide la plus récente." },
                "texte": { "type": "string", "minLength": 1, "maxLength": TOTAL_MAX,
                           "description": "Texte à ajouter (plusieurs lignes possibles)." },
            }
        })
    }
    fn appeler(
        &self,
        contexte: &Contexte,
        arguments: &Map<String, Value>,
    ) -> Result<ResultatOutil, ErreurOutil> {
        let texte = arguments.get("texte").and_then(Value::as_str).unwrap_or_default();
        let magasin = contexte.magasin()?;
        let id = match arguments.get("id").and_then(Value::as_str) {
            Some(id) => id.to_owned(),
            None => {
                let items = magasin.lire()?;
                let vue = Vue::new(&items);
                notes_rapides(&magasin, &items)?
                    .into_iter()
                    .find(|n| vue.visible(n))
                    .map(|n| n.id)
                    .ok_or_else(|| ErreurOutil::Refus(REFUS_AUCUNE_NOTE.into()))?
            }
        };
        let item = element_modifiable(&magasin, &id, REFUS_NOTE_PROTEGEE)?;
        if item.est_dossier() {
            return Err(ErreurOutil::Refus(format!(
                "« {id} » est un dossier, pas une note"
            )));
        }
        let trousseau = Trousseau::nouveau();
        let operations = Operations::new(&magasin, &trousseau);
        let (modification, _) = ecrire_journalise(
            contexte,
            &magasin,
            self.nom(),
            Visee::Element(id.clone()),
            |avant, apres| format!("ajout à la note « {} »", titre_de(avant, apres)),
            || operations.ajouter_lignes(&id, texte),
        )
        .map_err(refus_operation)?;
        let titre = modification.apres.title.clone();
        let modifie = iso_8601(modification.apres.updated_at);
        Ok(resultat(json!({ "id": id, "titre": titre, "modifie": modifie })))
    }
}

#[cfg(test)]
mod tests;

/// FR-116 : `note_rapide_creer` a échoué ; si le dossier des notes rapides a été créé (et
/// journalisé) dans une transaction précédente, le message le dit exactement au lieu du
/// « rien n'a été écrit » générique (occupé, journal impossible…). Sinon l'erreur telle quelle.
fn echec_apres_dossier(erreur: ErreurOutil, lignes: &[note36_core::journal_ia::Ligne]) -> ErreurOutil {
    let Some(dossier) = lignes.iter().find_map(|l| l.apres.as_ref()) else {
        return erreur;
    };
    let cause = match &erreur {
        ErreurOutil::Occupe => "les données sont occupées par un autre programme".to_owned(),
        ErreurOutil::Refus(raison) => raison.clone(),
        ErreurOutil::Interne(detail) => {
            crate::journal!("note_rapide_creer : dossier créé, note non écrite : {detail}");
            "son écriture a échoué".to_owned()
        }
    };
    ErreurOutil::Refus(format!(
        "Le dossier des notes rapides « {} » a été créé (modification journalisée), mais pas la \
         note : {cause}. Réessayez dans un instant : le dossier sera réutilisé.",
        dossier.title
    ))
}
