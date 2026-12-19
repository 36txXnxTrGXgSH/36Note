//! Outils d'écriture minimaux (FR-022) : `creer_note` et `ajouter_a_la_note`.
//!
//! Texte reçu pris à la lettre par défaut (D-034, [`FormatTexte`]) ; l'import Markdown de
//! FR-067 seulement sur `format: "markdown"`.
//!
//! Chaque écriture passe par [`Operations`] (donc par `Magasin::modifier`, sous le verrou commun,
//! avec les bornes du pont Android) et est inscrite au journal de l'IA (FR-014) avec le nom du
//! client reçu dans `initialize`, **dans la même transaction** ([`ecrire_journalise`], D-041) :
//! une écriture faite est toujours annulable, et si sa ligne ne peut pas s'écrire, rien n'est
//! écrit. L'application la voit aussitôt (surveillance FR-009). Le connecteur n'a aucune clé :
//! rien ne s'écrit dans un élément protégé.
//!
//! Cohérence des coffres (D-028) : le connecteur refuse toute destination protégée (élément ou
//! ancêtre verrouillé, contenu chiffré) avant d'écrire, et `Operations` hérite le porteur du
//! parent ; l'invariant tient donc déjà. Quand `note36_core::coffres` sera commité (agent cœur),
//! sa vérification sera appelée dans la transaction de `Operations::creer` et
//! `Operations::ajouter_blocs`, que ces deux outils empruntent.

use note36_core::journal_ia::{Ecriture, JournalIa, Ligne, Transaction};
use note36_core::magasin::Magasin;
use note36_core::markdown;
use note36_core::modele::{Block, BlockType, Item};
use note36_core::operations::{ErreurOperation, Operations, TOTAL_MAX};
use serde_json::{Map, Value, json};

use crate::contexte::Contexte;
use crate::outils::{ErreurOutil, Outil, ResultatOutil};
use crate::outils_lecture::{REFUS_DOSSIER_PROTEGE, REFUS_NOTE_PROTEGEE, Vue, iso_8601};

/// Longueur maximale d'un identifiant reçu.
const ID_MAX: u64 = 200;
/// Longueur maximale d'un titre reçu (le titre est ensuite nettoyé et borné à 200 unités UTF-16).
const TITRE_RECU_MAX: u64 = 1000;

pub(crate) fn interne(erreur: impl std::fmt::Display) -> ErreurOutil {
    ErreurOutil::Interne(erreur.to_string())
}

/// Erreur d'une opération : refus expliqué à l'IA, ou panne.
pub(crate) fn refus_operation(erreur: ErreurOperation) -> ErreurOutil {
    match erreur {
        ErreurOperation::Magasin(panne) => panne.into(),
        ErreurOperation::Verrouille | ErreurOperation::Protege => {
            ErreurOutil::Refus(REFUS_NOTE_PROTEGEE.into())
        }
        ErreurOperation::DossierVerrouille
        | ErreurOperation::SourceVerrouillee
        | ErreurOperation::CibleVerrouillee => ErreurOutil::Refus(REFUS_DOSSIER_PROTEGE.into()),
        autre => ErreurOutil::Refus(format!("Écriture refusée : {autre}")),
    }
}

/// Comment lire le texte envoyé par l'IA (D-034).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormatTexte {
    /// Par défaut : **à la lettre**. Seuls les paragraphes (ligne vide) et les listes « - » /
    /// « * » / « 1. » sont reconnus ; `**`, `__`, `#`, l'indentation restent tels quels.
    Lettre,
    /// `format: "markdown"` : import Markdown de FR-067 et FR-122 (titres, gras, italique,
    /// tableaux…).
    Markdown,
}

impl FormatTexte {
    /// Le paramètre `format` des outils : `"markdown"`, sinon à la lettre.
    pub fn depuis(arguments: &Map<String, Value>) -> Self {
        match arguments.get("format").and_then(Value::as_str) {
            Some("markdown") => Self::Markdown,
            _ => Self::Lettre,
        }
    }
}

/// Schéma du paramètre `format` (D-034).
pub(crate) fn schema_format() -> Value {
    json!({
        "type": "string", "enum": ["texte", "markdown"],
        "description": "« texte » (défaut) : pris à la lettre, seuls paragraphes et listes « - » / \
                        « 1. » sont reconnus, rien n'est retiré. « markdown » : titres # ## ###, \
                        gras ** __, italique * _, barré ~~, listes et tableaux sont interprétés \
                        (les marques disparaissent, la mise en forme reste)."
    })
}

/// Découpe un texte en blocs selon `format` (D-034).
pub fn decouper(texte: &str, format: FormatTexte) -> Vec<Block> {
    match format {
        FormatTexte::Lettre => decouper_a_la_lettre(texte),
        FormatTexte::Markdown => decouper_markdown(texte),
    }
}

/// Texte pris à la lettre (FR-022, D-034) : paragraphes séparés par une ligne vide → TEXT ;
/// lignes « - » ou « * » consécutives → un bloc BULLET ; lignes « 1. » (un nombre, un point)
/// consécutives → un bloc NUMBERED, un élément par ligne. Rien d'autre n'est interprété : le
/// texte d'un paragraphe (indentation, `**`, `__init__`, `#`) est gardé tel quel.
fn decouper_a_la_lettre(texte: &str) -> Vec<Block> {
    let mut blocs = Vec::new();
    let mut courant: Option<(BlockType, Vec<&str>)> = None;
    let fermer = |courant: &mut Option<(BlockType, Vec<&str>)>, blocs: &mut Vec<Block>| {
        if let Some((genre, lignes)) = courant.take() {
            blocs.push(Block {
                genre,
                text: lignes.join("\n"),
                ..Block::default()
            });
        }
    };
    for ligne in texte.split('\n') {
        let ligne = ligne.strip_suffix('\r').unwrap_or(ligne);
        if ligne.trim().is_empty() {
            fermer(&mut courant, &mut blocs);
            continue;
        }
        let (genre, contenu) = if let Some(element) = element_puce(ligne) {
            (BlockType::Bullet, element)
        } else if let Some(element) = element_numerote(ligne) {
            (BlockType::Numbered, element)
        } else {
            (BlockType::Text, ligne)
        };
        match &mut courant {
            Some((g, lignes)) if *g == genre => lignes.push(contenu),
            _ => {
                fermer(&mut courant, &mut blocs);
                courant = Some((genre, vec![contenu]));
            }
        }
    }
    fermer(&mut courant, &mut blocs);
    blocs
}

/// `- élément` ou `* élément` (blancs de tête permis).
fn element_puce(ligne: &str) -> Option<&str> {
    let reste = ligne.trim_start();
    let reste = reste.strip_prefix("- ").or_else(|| reste.strip_prefix("* "))?;
    Some(reste.trim_start())
}

/// `1. élément` : des chiffres (9 au plus), un point, un blanc.
fn element_numerote(ligne: &str) -> Option<&str> {
    let reste = ligne.trim_start();
    let chiffres = reste.len() - reste.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    if chiffres == 0 || chiffres > 9 {
        return None;
    }
    let reste = reste[chiffres..].strip_prefix(". ")?;
    Some(reste.trim_start())
}

/// Import Markdown de FR-067 ([`note36_core::markdown::importer_markdown`], portage de
/// `MarkdownImporter.kt` enrichi par FR-122), seulement sur demande explicite
/// (`format: "markdown"`, D-034) : paragraphes, puces, numéros, tableaux ; emphase `**`, `__`,
/// `*`, `_`, `***`, `~~` en portions gras, italique, barré ; sous-titres `#`, `##`, `###` en
/// titres T1, T2, T3 (D-002). Un titre `# …` de tête reste en tête de la note, en titre T1 : ici
/// le titre de la note est donné à part.
fn decouper_markdown(texte: &str) -> Vec<Block> {
    let lue = markdown::importer_markdown(texte);
    match lue.titre {
        Some(titre) if !titre.is_empty() => std::iter::once(markdown::bloc_de_titre(1, &titre))
            .chain(lue.blocs)
            .collect(),
        _ => lue.blocs,
    }
}

/// Ce que vise une écriture journalisée par [`ecrire_journalise`].
#[derive(Debug, Clone)]
pub(crate) enum Visee {
    /// Un élément existant (modifié, déplacé, ou envoyé à la corbeille).
    Element(String),
    /// L'élément que l'écriture crée.
    Creation,
    /// La note que l'écriture crée (le dossier rapide créé avant elle, dans une transaction à
    /// part, n'est pas journalisé à sa place).
    NoteCreee,
}

/// D-041 : exécute `operation` et inscrit au journal de l'IA, **dans la même transaction**,
/// l'écriture qu'elle fait sur `visee` : l'avant et l'après sont ceux de la transaction (aucune
/// écriture concurrente ne s'y glisse), `resume(avant, apres)` en donne le résumé (le titre,
/// jamais le contenu). Si la ligne ne peut pas s'écrire, la transaction est abandonnée et
/// l'erreur du magasin remonte par `operation` : rien n'est écrit. Une transaction qui ne
/// change pas l'élément visé n'est pas journalisée.
///
/// Rend le résultat d'`operation` et les lignes écrites (aucune si rien n'a changé ; deux pour
/// une note rapide dont le dossier a dû être créé).
pub(crate) fn ecrire_journalise<R, E>(
    contexte: &Contexte,
    magasin: &Magasin,
    outil: &str,
    visee: Visee,
    resume: impl Fn(Option<&Item>, Option<&Item>) -> String + 'static,
    operation: impl FnOnce() -> Result<R, E>,
) -> Result<(R, Vec<Ligne>), E> {
    let (resultat, lignes) = ecrire_journalise_detaille(contexte, magasin, outil, visee, resume, operation);
    resultat.map(|r| (r, lignes))
}

/// [`ecrire_journalise`], qui rend aussi les lignes écrites quand l'opération échoue : une
/// opération en plusieurs transactions peut avoir écrit (et journalisé) les premières
/// (FR-116 : le dossier rapide créé, pas la note).
pub(crate) fn ecrire_journalise_detaille<R, E>(
    contexte: &Contexte,
    magasin: &Magasin,
    outil: &str,
    visee: Visee,
    resume: impl Fn(Option<&Item>, Option<&Item>) -> String + 'static,
    operation: impl FnOnce() -> Result<R, E>,
) -> (Result<R, E>, Vec<Ligne>) {
    let client = contexte.client();
    let outil = outil.to_owned();
    let decrire = move |transaction: &Transaction<'_>| {
        let (cible, avant, apres) = match &visee {
            Visee::Element(id) => {
                if !transaction.modifie(id) {
                    return None;
                }
                (
                    id.clone(),
                    transaction.avant(id).cloned(),
                    transaction.apres(id).cloned(),
                )
            }
            Visee::Creation => {
                let cree = transaction.cree()?;
                (cree.id.clone(), None, Some(cree.clone()))
            }
            Visee::NoteCreee => {
                let crees = transaction.crees();
                match crees.iter().find(|i| i.est_note()) {
                    Some(note) => (note.id.clone(), None, Some((*note).clone())),
                    // Transaction du dossier rapide, créé avant la note : sa propre ligne.
                    None => {
                        let dossier = transaction.cree()?;
                        return Some(Ecriture {
                            client: client.clone(),
                            outil: outil.clone(),
                            cible: dossier.id.clone(),
                            resume: format!("création du dossier « {} »", dossier.title),
                            avant: None,
                            apres: Some(dossier.clone()),
                            id_entree_corbeille: None,
                        });
                    }
                }
            }
        };
        let id_entree_corbeille = match (&avant, &apres) {
            (Some(_), None) => transaction.entree_corbeille().map(str::to_owned),
            _ => None,
        };
        Some(Ecriture {
            client: client.clone(),
            outil: outil.clone(),
            cible,
            resume: resume(avant.as_ref(), apres.as_ref()),
            avant,
            apres,
            id_entree_corbeille,
        })
    };
    JournalIa::new(magasin).noter_pendant(decrire, operation)
}

/// Titre de l'élément après l'écriture (ou avant, pour une suppression).
pub(crate) fn titre_de(avant: Option<&Item>, apres: Option<&Item>) -> String {
    apres.or(avant).map(|i| i.title.clone()).unwrap_or_default()
}

pub(crate) fn element(items: &[Item], id: &str) -> Option<Item> {
    items.iter().find(|i| i.id == id).cloned()
}

// ---------------------------------------------------------------- creer_note

/// `creer_note {titre, contenu?, dossier?}` → `{id, modifie}`.
pub struct CreerNote;

impl Outil for CreerNote {
    fn nom(&self) -> &'static str {
        "creer_note"
    }

    fn titre(&self) -> &'static str {
        "Créer une note"
    }

    fn description(&self) -> &'static str {
        "Crée une note dans 36Note, à la racine ou dans « dossier » (un id donné par « lister »). \
         « contenu » est pris à la lettre : les paragraphes sont séparés par une ligne vide ; des \
         lignes commençant par « - » ou « * » forment une liste à puces, des lignes « 1. », \
         « 2. »… une liste numérotée ; rien d'autre n'est interprété ni retiré. Avec « format »: \
         « markdown », titres, gras et tableaux Markdown sont interprétés. Rend l'id de la note et sa date de modification. Impossible dans un \
         dossier protégé. L'écriture est journalisée et peut être annulée depuis l'application."
    }

    fn schema(&self) -> Value {
        json!({
            "type": "object",
            "additionalProperties": false,
            "required": ["titre"],
            "properties": {
                "titre": {
                    "type": "string", "maxLength": TITRE_RECU_MAX,
                    "description": "Titre de la note (« Nouvelle note » si vide)."
                },
                "contenu": {
                    "type": "string", "maxLength": TOTAL_MAX,
                    "description": "Texte de la note."
                },
                "dossier": {
                    "type": "string", "minLength": 1, "maxLength": ID_MAX,
                    "description": "Id du dossier où créer la note (racine si absent)."
                },
                "format": schema_format()
            }
        })
    }

    fn appeler(
        &self,
        contexte: &Contexte,
        arguments: &Map<String, Value>,
    ) -> Result<ResultatOutil, ErreurOutil> {
        let titre = arguments.get("titre").and_then(Value::as_str).unwrap_or_default();
        let contenu = arguments
            .get("contenu")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let dossier = arguments.get("dossier").and_then(Value::as_str);
        let magasin = contexte.magasin()?;
        if let Some(id) = dossier {
            let items = magasin.lire()?;
            let vue = Vue::ouverte(&items, contexte.trousseau());
            let parent = vue
                .element(id)
                .filter(|d| vue.visible(d))
                .ok_or_else(|| ErreurOutil::Refus(format!("Dossier introuvable : {id}")))?;
            if !parent.est_dossier() {
                return Err(ErreurOutil::Refus(format!(
                    "« {id} » est une note, pas un dossier"
                )));
            }
            if vue.protege(parent) {
                return Err(ErreurOutil::Refus(REFUS_DOSSIER_PROTEGE.into()));
            }
        }
        // Trousseau de la session : dans un coffre ouvert par un mot de passe (FR-071), la note
        // naît chiffrée ; sinon vide.
        let operations = Operations::new(&magasin, contexte.trousseau());
        let blocs = decouper(contenu, FormatTexte::depuis(arguments));
        // L'après est rendu par la transaction même : aucune écriture concurrente ne s'y glisse.
        let (note, _) = ecrire_journalise(
            contexte,
            &magasin,
            self.nom(),
            Visee::Creation,
            |avant, apres| format!("création de la note « {} »", titre_de(avant, apres)),
            || operations.creer_note_rendue(dossier, titre, 0, blocs),
        )
        .map_err(refus_operation)?;
        let id = note.id.clone();
        let modifie = iso_8601(note.updated_at);
        let mut structure = Map::new();
        structure.insert("id".into(), id.into());
        structure.insert("modifie".into(), modifie);
        Ok(ResultatOutil::structure(structure))
    }
}

// ---------------------------------------------------------------- ajouter_a_la_note

/// `ajouter_a_la_note {id, texte, position?}` → `{id, modifie, blocsAjoutes}`.
pub struct AjouterALaNote;

impl Outil for AjouterALaNote {
    fn nom(&self) -> &'static str {
        "ajouter_a_la_note"
    }

    fn titre(&self) -> &'static str {
        "Ajouter à une note"
    }

    fn description(&self) -> &'static str {
        "Ajoute du texte à la fin (par défaut) ou au début (« position »: « debut ») d'une note \
         existante, découpé comme pour « creer_note » (à la lettre : paragraphes, listes à puces, \
         listes numérotées ; « format »: « markdown » pour interpréter le Markdown). Impossible pour une note protégée. L'écriture est journalisée et peut être \
         annulée depuis l'application."
    }

    fn schema(&self) -> Value {
        json!({
            "type": "object",
            "additionalProperties": false,
            "required": ["id", "texte"],
            "properties": {
                "id": {
                    "type": "string", "minLength": 1, "maxLength": ID_MAX,
                    "description": "Id de la note."
                },
                "texte": {
                    "type": "string", "minLength": 1, "maxLength": TOTAL_MAX,
                    "description": "Texte à ajouter."
                },
                "position": {
                    "type": "string", "enum": ["fin", "debut"],
                    "description": "« fin » (défaut) ou « debut »."
                },
                "format": schema_format()
            }
        })
    }

    fn appeler(
        &self,
        contexte: &Contexte,
        arguments: &Map<String, Value>,
    ) -> Result<ResultatOutil, ErreurOutil> {
        let id = arguments.get("id").and_then(Value::as_str).unwrap_or_default();
        let texte = arguments.get("texte").and_then(Value::as_str).unwrap_or_default();
        let au_debut = arguments.get("position").and_then(Value::as_str) == Some("debut");
        let blocs = decouper(texte, FormatTexte::depuis(arguments));
        if blocs.is_empty() {
            return Err(ErreurOutil::Refus("Rien à ajouter : le texte est vide".into()));
        }
        let magasin = contexte.magasin()?;
        {
            let items = magasin.lire()?;
            let vue = Vue::ouverte(&items, contexte.trousseau());
            let note = vue
                .element(id)
                .ok_or_else(|| ErreurOutil::Refus(format!("Note introuvable : {id}")))?;
            if vue.protege(note) {
                return Err(ErreurOutil::Refus(REFUS_NOTE_PROTEGEE.into()));
            }
            if note.est_dossier() {
                return Err(ErreurOutil::Refus(format!(
                    "« {id} » est un dossier, pas une note"
                )));
            }
        }
        let nombre = blocs.len();
        let operations = Operations::new(&magasin, contexte.trousseau());
        let (modification, _) = ecrire_journalise(
            contexte,
            &magasin,
            self.nom(),
            Visee::Element(id.to_owned()),
            move |avant, apres| {
                format!(
                    "ajout de {nombre} bloc{} {} de la note « {} »",
                    if nombre > 1 { "s" } else { "" },
                    if au_debut { "au début" } else { "à la fin" },
                    titre_de(avant, apres)
                )
            },
            || operations.ajouter_blocs(id, blocs, au_debut),
        )
        .map_err(refus_operation)?;
        let modifie = iso_8601(modification.apres.updated_at);
        let mut structure = Map::new();
        structure.insert("id".into(), id.into());
        structure.insert("modifie".into(), modifie);
        structure.insert("blocsAjoutes".into(), nombre.into());
        Ok(ResultatOutil::structure(structure))
    }
}

#[cfg(test)]
mod tests;
