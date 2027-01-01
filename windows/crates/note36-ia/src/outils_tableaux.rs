//! Outils des tableaux (FR-070) : `inserer_tableau`, `lire_tableau`, `modifier_cellule`.
//!
//! - Indices : `position` (index de bloc), `ligne` et `colonne` se comptent **depuis 0** ;
//!   `index` de `lire_tableau` (n-ième tableau de la note) depuis 1.
//! - Bornes du pont Android (FR-011) : 5 000 lignes × 100 colonnes, 10 000 caractères par
//!   cellule, vérifiées par le schéma puis par `Operations` (`verifier_bornes`).
//! - Écritures par [`Operations::modifier_contenu`] (une transaction, D-028), journalisées ;
//!   `lire_tableau` n'écrit rien. Note protégée : refus, sans contenu.

use note36_core::modele::{Block, BlockType, Item, TableData};
use note36_core::operations::{
    CELLULE_MAX, COLONNES_MAX, ErreurOperation, IssueContenu, LIGNES_MAX, Modification, Operations,
};
use note36_core::styles;
use serde_json::{Map, Value, json};

use crate::contexte::Contexte;
use crate::outils::{ErreurOutil, Outil, ResultatOutil};
use crate::outils_ecriture::{Visee, ecrire_journalise, element, interne, refus_operation};
use crate::outils_lecture::{REFUS_NOTE_PROTEGEE, iso_8601, note_lisible};
use crate::outils_organisation::element_accessible;

/// Longueur maximale d'un identifiant reçu.
const ID_MAX: u64 = 200;
/// Indices reçus : au plus ce nombre.
const INDICE_MAX: u64 = 1_000_000;

fn demande(raison: impl Into<String>) -> ErreurOperation {
    ErreurOperation::Demande {
        raison: raison.into(),
    }
}

fn texte<'a>(arguments: &'a Map<String, Value>, nom: &str) -> &'a str {
    arguments.get(nom).and_then(Value::as_str).unwrap_or_default()
}

fn indice(arguments: &Map<String, Value>, nom: &str) -> Option<usize> {
    arguments
        .get(nom)
        .and_then(Value::as_u64)
        .and_then(|n| usize::try_from(n).ok())
}

fn schema_id(description: &str) -> Value {
    json!({ "type": "string", "minLength": 1, "maxLength": ID_MAX, "description": description })
}

fn schema_indice(description: &str) -> Value {
    json!({ "type": "integer", "minimum": 0, "maximum": INDICE_MAX, "description": description })
}

/// La note `id`, modifiable par le connecteur.
fn note_modifiable(contexte: &Contexte, id: &str) -> Result<(), ErreurOutil> {
    let magasin = contexte.magasin()?;
    let item = element_accessible(contexte, &magasin, id, REFUS_NOTE_PROTEGEE)?;
    if item.est_dossier() {
        return Err(ErreurOutil::Refus(format!(
            "« {id} » est un dossier, pas une note"
        )));
    }
    Ok(())
}

/// Écrit par `modifier_contenu` et journalise dans la même transaction (D-041), rend le
/// résultat, l'après et `true` si la note a changé. Demande déjà satisfaite (blocs identiques) :
/// rien n'est écrit ni journalisé, l'élément rendu est celui en place et le booléen est faux.
fn ecrire<R>(
    contexte: &Contexte,
    outil: &str,
    id: &str,
    resume: impl Fn(&Item) -> String + 'static,
    transformation: impl FnOnce(&mut Vec<Block>) -> Result<Option<R>, ErreurOperation>,
) -> Result<(R, Item, bool), ErreurOutil> {
    let magasin = contexte.magasin()?;
    let operations = Operations::new(&magasin, contexte.trousseau());
    let (issue, _) = ecrire_journalise(
        contexte,
        &magasin,
        outil,
        Visee::Element(id.to_owned()),
        move |avant, apres| apres.or(avant).map(&resume).unwrap_or_default(),
        || operations.modifier_contenu(id, transformation),
    )
    .map_err(|e| match e {
        ErreurOperation::Demande { raison } => ErreurOutil::Refus(raison),
        autre => refus_operation(autre),
    })?;
    match issue {
        IssueContenu::Ecrit(resultat, modification) => {
            let Modification { apres, .. } = *modification;
            Ok((resultat, apres, true))
        }
        IssueContenu::Inchange(resultat) => {
            let en_place =
                element(&magasin.lire()?, id).ok_or_else(|| interne(format!("élément {id} disparu")))?;
            Ok((resultat, en_place, false))
        }
        IssueContenu::RienAFaire => Err(interne("écriture sans résultat")),
    }
}

fn resultat(champs: Value) -> ResultatOutil {
    match champs {
        Value::Object(structure) => ResultatOutil::structure(structure),
        autre => ResultatOutil::texte(autre.to_string()),
    }
}

// ---------------------------------------------------------------- inserer_tableau

/// Où insérer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Position {
    Fin,
    /// Avant le bloc d'indice donné (depuis 0) ; égal au nombre de blocs = à la fin.
    Index(usize),
}

/// Le bloc tableau : lignes complétées par des cellules vides jusqu'à la plus longue.
pub fn bloc_tableau(lignes: &[Vec<String>], entete: bool) -> Block {
    let largeur = lignes.iter().map(Vec::len).max().unwrap_or(0).max(1);
    let mut rows: Vec<Vec<String>> = lignes
        .iter()
        .map(|ligne| {
            let mut ligne = ligne.clone();
            ligne.resize(largeur, String::new());
            ligne
        })
        .collect();
    if rows.is_empty() {
        rows.push(vec![String::new(); largeur]);
    }
    Block {
        genre: BlockType::Table,
        table: Some(TableData {
            rows,
            header_row: entete,
            ..TableData::default()
        }),
        ..Block::default()
    }
}

/// `inserer_tableau {id, lignes, entete?, position?}` → `{bloc}`.
pub struct InsererTableau;

impl Outil for InsererTableau {
    fn nom(&self) -> &'static str {
        "inserer_tableau"
    }
    fn titre(&self) -> &'static str {
        "Insérer un tableau"
    }
    fn description(&self) -> &'static str {
        "Insère un tableau dans une note : « lignes » est la liste des lignes, chacune une liste \
         de cellules (les lignes plus courtes sont complétées par des cellules vides). « entete » \
         (vrai par défaut) : la première ligne est l'en-tête. « position » : \"fin\" (défaut) ou \
         l'index, compté depuis 0, du bloc avant lequel insérer. Au plus 5 000 lignes, 100 \
         colonnes, 10 000 caractères par cellule. Rend l'id du bloc créé."
    }
    fn schema(&self) -> Value {
        json!({
            "type": "object", "additionalProperties": false, "required": ["id", "lignes"],
            "properties": {
                "id": schema_id("Id de la note."),
                "lignes": {
                    "type": "array", "minItems": 1, "maxItems": LIGNES_MAX,
                    "items": {
                        "type": "array", "maxItems": COLONNES_MAX,
                        "items": { "type": "string", "maxLength": CELLULE_MAX },
                    },
                },
                "entete": { "type": "boolean", "description": "Première ligne en en-tête (défaut vrai)." },
                "position": { "type": ["string", "integer"], "minimum": 0, "maximum": INDICE_MAX,
                              "maxLength": 3, "description": "\"fin\" (défaut) ou index de bloc depuis 0." },
            }
        })
    }
    fn appeler(
        &self,
        contexte: &Contexte,
        arguments: &Map<String, Value>,
    ) -> Result<ResultatOutil, ErreurOutil> {
        let id = texte(arguments, "id");
        let (position, modele) = demande_tableau(arguments)?;
        note_modifiable(contexte, id)?;
        let (bloc, apres, _) = ecrire(
            contexte,
            self.nom(),
            id,
            |apres| format!("tableau inséré dans la note « {} »", apres.title),
            |blocs| inserer_bloc(blocs, position, modele).map(Some),
        )?;
        Ok(resultat(
            json!({ "id": id, "bloc": bloc, "modifie": iso_8601(apres.updated_at) }),
        ))
    }
}

/// Position et bloc tableau d'une demande `inserer_tableau` (cible PC ou téléphone).
pub(crate) fn demande_tableau(arguments: &Map<String, Value>) -> Result<(Position, Block), ErreurOutil> {
    let position = match arguments.get("position") {
        None => Position::Fin,
        Some(Value::String(s)) if s == "fin" => Position::Fin,
        Some(v) => match v.as_u64().and_then(|n| usize::try_from(n).ok()) {
            Some(n) => Position::Index(n),
            None => {
                return Err(ErreurOutil::Refus(
                    "« position » : \"fin\" ou un index de bloc".into(),
                ));
            }
        },
    };
    let lignes: Vec<Vec<String>> = arguments
        .get("lignes")
        .and_then(Value::as_array)
        .map(|lignes| {
            lignes
                .iter()
                .map(|ligne| {
                    ligne
                        .as_array()
                        .map(|cellules| {
                            cellules
                                .iter()
                                .map(|c| c.as_str().unwrap_or_default().to_owned())
                                .collect()
                        })
                        .unwrap_or_default()
                })
                .collect()
        })
        .unwrap_or_default();
    let entete = arguments.get("entete").and_then(Value::as_bool).unwrap_or(true);
    Ok((position, bloc_tableau(&lignes, entete)))
}

/// Insère `modele` à `position` ; rend l'id du bloc.
pub(crate) fn inserer_bloc(
    blocs: &mut Vec<Block>,
    position: Position,
    modele: Block,
) -> Result<String, ErreurOperation> {
    let index = match position {
        Position::Fin => blocs.len(),
        Position::Index(n) if n <= blocs.len() => n,
        Position::Index(n) => {
            return Err(demande(format!(
                "Position {n} hors de la note ({} blocs)",
                blocs.len()
            )));
        }
    };
    let id_bloc = modele.id.clone();
    blocs.insert(index, modele);
    Ok(id_bloc)
}

// ---------------------------------------------------------------- lire_tableau

/// `lire_tableau {id, bloc?, index?}` → `{bloc, entete, lignes, misesEnForme, images}` ;
/// `images` : nombre d'images par cellule « ligne:colonne » (FR-141), jamais leurs clés.
pub struct LireTableau;

impl Outil for LireTableau {
    fn nom(&self) -> &'static str {
        "lire_tableau"
    }
    fn titre(&self) -> &'static str {
        "Lire un tableau"
    }
    fn description(&self) -> &'static str {
        "Lit un tableau d'une note : par l'id de son bloc (« bloc »), ou le n-ième tableau de la \
         note (« index », compté depuis 1, 1 par défaut). Rend l'id du bloc, l'en-tête, les lignes \
         les mises en forme des cellules (clés \"ligne:colonne\", positions en unités UTF-16) et \
         le nombre d'images des cellules qui en ont (« images », mêmes clés). Impossible pour une \
         note protégée."
    }
    fn schema(&self) -> Value {
        json!({
            "type": "object", "additionalProperties": false, "required": ["id"],
            "properties": {
                "id": schema_id("Id de la note."),
                "bloc": schema_id("Id du bloc tableau."),
                "index": { "type": "integer", "minimum": 1, "maximum": INDICE_MAX,
                           "description": "n-ième tableau de la note, depuis 1 (défaut 1)." },
            }
        })
    }
    fn appeler(
        &self,
        contexte: &Contexte,
        arguments: &Map<String, Value>,
    ) -> Result<ResultatOutil, ErreurOutil> {
        let id = texte(arguments, "id");
        let magasin = contexte.magasin()?;
        let items = magasin.lire()?;
        // Vérification d'accès en lecture, la même que `lire_note`.
        let trousseau = contexte.trousseau();
        let note = note_lisible(&items, id, trousseau)?;
        // Contenu en clair : les blocs, ou ceux déchiffrés d'un coffre ouvert (FR-071).
        let blocs = trousseau
            .blocs_de(note)
            .ok_or_else(|| ErreurOutil::Refus(REFUS_NOTE_PROTEGEE.into()))?;
        rendre_tableau(id, &blocs, arguments)
    }
}

/// Réponse de `lire_tableau` sur les blocs en clair de la note `id` (PC ou téléphone).
pub(crate) fn rendre_tableau(
    id: &str,
    blocs: &[Block],
    arguments: &Map<String, Value>,
) -> Result<ResultatOutil, ErreurOutil> {
    let tableaux: Vec<&Block> = blocs.iter().filter(|b| b.table.is_some()).collect();
    let bloc = match arguments.get("bloc").and_then(Value::as_str) {
        Some(bloc) => blocs
            .iter()
            .find(|b| b.id == bloc)
            .ok_or_else(|| ErreurOutil::Refus(format!("Bloc introuvable : {bloc}")))?,
        None => {
            let n = indice(arguments, "index").unwrap_or(1);
            n.checked_sub(1)
                .and_then(|i| tableaux.get(i))
                .copied()
                .ok_or_else(|| {
                    ErreurOutil::Refus(format!(
                        "Tableau {n} absent ({} tableau(x) dans la note)",
                        tableaux.len()
                    ))
                })?
        }
    };
    let table = bloc
        .table
        .as_ref()
        .ok_or_else(|| ErreurOutil::Refus(format!("Le bloc {} n'est pas un tableau", bloc.id)))?;
    Ok(resultat(json!({
        "id": id,
        "bloc": bloc.id,
        "entete": table.header_row,
        "lignes": table.rows,
        "misesEnForme": serde_json::to_value(&table.cell_spans).map_err(interne)?,
        "images": table
            .cell_images
            .iter()
            .map(|(cle, liste)| (cle.clone(), json!(liste.len())))
            .collect::<serde_json::Map<_, _>>(),
    })))
}

// ---------------------------------------------------------------- modifier_cellule

/// Change le texte d'une cellule ; ses portions sont recalées (`styles::recaler`). Hors du
/// tableau : refus, ou tableau agrandi (cellules vides) si `agrandir`.
pub fn modifier_cellule(
    blocs: &mut [Block],
    bloc: &str,
    ligne: usize,
    colonne: usize,
    nouveau: &str,
    agrandir: bool,
) -> Result<(), ErreurOperation> {
    let cible = blocs
        .iter_mut()
        .find(|b| b.id == bloc)
        .ok_or_else(|| demande(format!("Bloc introuvable : {bloc}")))?;
    let table = cible
        .table
        .as_mut()
        .ok_or_else(|| demande(format!("Le bloc {bloc} n'est pas un tableau")))?;
    let largeur = table.rows.iter().map(Vec::len).max().unwrap_or(0);
    if ligne >= table.rows.len() || colonne >= largeur {
        if !agrandir {
            return Err(demande(format!(
                "Cellule ({ligne}, {colonne}) hors du tableau de {} ligne(s) × {largeur} colonne(s) \
                 (depuis 0) ; « agrandir » l'étend",
                table.rows.len()
            )));
        }
        if ligne >= LIGNES_MAX || colonne >= COLONNES_MAX {
            return Err(demande(format!(
                "Au plus {LIGNES_MAX} lignes et {COLONNES_MAX} colonnes"
            )));
        }
        let largeur = largeur.max(colonne + 1);
        table.rows.resize_with(table.rows.len().max(ligne + 1), Vec::new);
        for cellules in &mut table.rows {
            cellules.resize(largeur, String::new());
        }
    }
    // Lignes inégales (autre version, fichier retouché) : la cellule voulue peut manquer.
    let cellules = &mut table.rows[ligne];
    if cellules.len() <= colonne {
        cellules.resize(colonne + 1, String::new());
    }
    let cle = TableData::cle_cellule(ligne, colonne);
    let ancien = table.rows[ligne][colonne].clone();
    if let Some(portions) = table.cell_spans.get(&cle) {
        let recalees = styles::recaler(portions, &ancien, nouveau);
        if recalees.is_empty() {
            table.cell_spans.remove(&cle);
        } else {
            table.cell_spans.insert(cle, recalees);
        }
    }
    table.rows[ligne][colonne] = nouveau.to_owned();
    Ok(())
}

/// `modifier_cellule {id, bloc, ligne, colonne, texte, agrandir?}`.
pub struct ModifierCellule;

impl Outil for ModifierCellule {
    fn nom(&self) -> &'static str {
        "modifier_cellule"
    }
    fn titre(&self) -> &'static str {
        "Modifier une cellule de tableau"
    }
    fn description(&self) -> &'static str {
        "Remplace le texte d'une cellule du tableau « bloc » (ligne et colonne comptées depuis 0) ; \
         la mise en forme de la cellule suit le texte. Hors du tableau : erreur, sauf avec \
         « agrandir » (le tableau est étendu de cellules vides). Impossible pour une note protégée."
    }
    fn schema(&self) -> Value {
        json!({
            "type": "object", "additionalProperties": false,
            "required": ["id", "bloc", "ligne", "colonne", "texte"],
            "properties": {
                "id": schema_id("Id de la note."),
                "bloc": schema_id("Id du bloc tableau (voir lire_tableau)."),
                "ligne": schema_indice("Ligne, depuis 0."),
                "colonne": schema_indice("Colonne, depuis 0."),
                "texte": { "type": "string", "maxLength": CELLULE_MAX, "description": "Nouveau texte." },
                "agrandir": { "type": "boolean", "description": "Étendre le tableau si besoin (défaut faux)." },
            }
        })
    }
    fn appeler(
        &self,
        contexte: &Contexte,
        arguments: &Map<String, Value>,
    ) -> Result<ResultatOutil, ErreurOutil> {
        let id = texte(arguments, "id");
        let bloc = texte(arguments, "bloc");
        let (Some(ligne), Some(colonne)) = (indice(arguments, "ligne"), indice(arguments, "colonne")) else {
            return Err(ErreurOutil::Refus(
                "« ligne » et « colonne » : des entiers depuis 0".into(),
            ));
        };
        let nouveau = texte(arguments, "texte");
        let agrandir = arguments
            .get("agrandir")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        note_modifiable(contexte, id)?;
        let ((), apres, change) = ecrire(
            contexte,
            self.nom(),
            id,
            move |apres| {
                format!(
                    "cellule ({ligne}, {colonne}) modifiée dans la note « {} »",
                    apres.title
                )
            },
            |blocs| modifier_cellule(blocs, bloc, ligne, colonne, nouveau, agrandir).map(Some),
        )?;
        Ok(resultat(json!({
            "id": id, "bloc": bloc, "ligne": ligne, "colonne": colonne,
            "modifie": iso_8601(apres.updated_at), "inchange": !change,
        })))
    }
}

#[cfg(test)]
mod tests;
