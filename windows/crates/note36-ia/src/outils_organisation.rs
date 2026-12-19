//! Outils d'organisation (FR-049) : `creer_dossier`, `renommer`, `colorer`, `epingler`,
//! `deplacer`, `supprimer`, `remplacer_texte`.
//!
//! Même chemin que les écritures de FR-022 : contrôle de protection avant d'écrire (le connecteur
//! n'a aucune clé), [`Operations`] (verrou commun, bornes) et une ligne au journal de l'IA avec
//! l'élément avant et après, tel que stocké, dans la même transaction (D-041). `supprimer` envoie à la corbeille avec l'origine
//! « ia » : rien n'est jamais détruit par l'IA.
//!
//! - D-007 : en cible téléphone, `supprimer` sera refusé ; cette cible n'existe pas encore
//!   (refusée par la ligne de commande jusqu'à FR-088).
//! - D-028 : aucune écriture n'entre dans un coffre ni n'en sort (destination et élément
//!   protégés refusés) ; la vérification de `note36_core::coffres` sera appelée par
//!   `Operations` quand le module sera commité.

use note36_core::corbeille::{ErreurCorbeille, Origine};
use note36_core::magasin::Magasin;
use note36_core::modele::{Item, PALETTE_TAILLE};
use note36_core::operations::{
    ErreurOperation, IssueContenu, Operations, descendants_dans, remplacer_dans_blocs,
};
use note36_core::trousseau::Trousseau;
use serde_json::{Map, Value, json};

use crate::contexte::Contexte;
use crate::outils::{ErreurOutil, Outil, ResultatOutil};
use crate::outils_ecriture::{Visee, ecrire_journalise, element, interne, refus_operation};
use crate::outils_lecture::{REFUS_DOSSIER_PROTEGE, Vue, iso_8601};

/// Longueur maximale d'un identifiant reçu.
const ID_MAX: u64 = 200;
/// Longueur maximale d'un titre reçu (nettoyé ensuite à 200 unités UTF-16).
const TITRE_RECU_MAX: u64 = 1000;
/// Longueur maximale d'un texte cherché ou remplaçant.
const REMPLACEMENT_MAX: u64 = 10_000;

/// Refus d'un élément protégé (renommer, colorer, supprimer…).
pub const REFUS_ELEMENT_PROTEGE: &str =
    "Élément protégé : il n'est ni lisible ni modifiable par le connecteur";
/// Refus du déplacement d'un élément protégé (fiche FR-049).
pub const REFUS_DEPLACER_PROTEGE: &str = "Un élément protégé se déplace depuis 36Note";
/// Refus d'un déplacement en boucle.
pub const REFUS_CYCLE: &str =
    "Déplacement impossible : un dossier ne peut pas aller dans lui-même ni dans l'un de ses sous-dossiers";
/// Réponse de `supprimer`.
pub const REPONSE_CORBEILLE: &str = "Envoyé à la corbeille de 36Note, restaurable";

fn texte<'a>(arguments: &'a Map<String, Value>, nom: &str) -> &'a str {
    arguments.get(nom).and_then(Value::as_str).unwrap_or_default()
}

fn couleur(arguments: &Map<String, Value>) -> i32 {
    arguments
        .get("couleur")
        .and_then(Value::as_i64)
        .and_then(|c| i32::try_from(c).ok())
        .unwrap_or(0)
}

fn schema_id() -> Value {
    json!({ "type": "string", "minLength": 1, "maxLength": ID_MAX, "description": "Id de l'élément." })
}

fn schema_couleur() -> Value {
    json!({
        "type": "integer", "minimum": 0, "maximum": PALETTE_TAILLE - 1,
        "description": "Couleur de la palette de 36Note, de 0 (aucune) à 28."
    })
}

/// L'élément `id`, visible et non protégé pour le connecteur ; sinon le refus à rendre.
pub(crate) fn element_modifiable(
    magasin: &Magasin,
    id: &str,
    refus_protege: &str,
) -> Result<Item, ErreurOutil> {
    let items = magasin.lire()?;
    let vue = Vue::new(&items);
    let item = vue
        .element(id)
        .filter(|i| vue.visible(i))
        .ok_or_else(|| ErreurOutil::Refus(format!("Élément introuvable : {id}")))?;
    if vue.protege(item) {
        return Err(ErreurOutil::Refus(refus_protege.into()));
    }
    Ok(item.clone())
}

/// Comme [`element_modifiable`], mais un élément d'un coffre ouvert par un `mot_de_passe`
/// (trousseau de la session, FR-071) est accessible. Sans `--autoriser-mot-de-passe` le
/// trousseau est vide : même effet. Réservé aux outils de contenu de
/// [`OUTILS_AVEC_MOT_DE_PASSE`](crate::acces_proteges::OUTILS_AVEC_MOT_DE_PASSE).
pub(crate) fn element_accessible(
    contexte: &Contexte,
    magasin: &Magasin,
    id: &str,
    refus_protege: &str,
) -> Result<Item, ErreurOutil> {
    let items = magasin.lire()?;
    let vue = Vue::ouverte(&items, contexte.trousseau());
    let item = vue
        .element(id)
        .filter(|i| vue.visible(i))
        .ok_or_else(|| ErreurOutil::Refus(format!("Élément introuvable : {id}")))?;
    if vue.protege(item) {
        return Err(ErreurOutil::Refus(refus_protege.into()));
    }
    Ok(item.clone())
}

/// Le dossier de destination `id` (`None` = racine) : existant, dossier, non protégé.
fn dossier_destination(magasin: &Magasin, id: Option<&str>) -> Result<(), ErreurOutil> {
    let Some(id) = id else {
        return Ok(());
    };
    let items = magasin.lire()?;
    let vue = Vue::new(&items);
    let dossier = vue
        .element(id)
        .filter(|d| vue.visible(d))
        .ok_or_else(|| ErreurOutil::Refus(format!("Dossier introuvable : {id}")))?;
    if !dossier.est_dossier() {
        return Err(ErreurOutil::Refus(format!(
            "« {id} » est une note, pas un dossier"
        )));
    }
    if vue.protege(dossier) {
        return Err(ErreurOutil::Refus(REFUS_DOSSIER_PROTEGE.into()));
    }
    Ok(())
}

/// Écriture simple sur un élément existant : contrôle, puis opération et ligne du journal dans
/// la même transaction (D-041). Rend l'élément après, tel que la transaction l'a écrit.
fn modifier_element(
    contexte: &Contexte,
    outil: &str,
    id: &str,
    resume: impl Fn(&Item) -> String + 'static,
    operation: impl FnOnce(&Operations<'_>) -> Result<(), ErreurOperation>,
) -> Result<Item, ErreurOutil> {
    let magasin = contexte.magasin()?;
    element_modifiable(&magasin, id, REFUS_ELEMENT_PROTEGE)?;
    let trousseau = Trousseau::nouveau();
    let operations = Operations::new(&magasin, &trousseau);
    let ((), mut ligne) = ecrire_journalise(
        contexte,
        &magasin,
        outil,
        Visee::Element(id.to_owned()),
        move |avant, apres| apres.or(avant).map(&resume).unwrap_or_default(),
        || operation(&operations),
    )
    .map_err(refus_operation)?;
    match ligne.pop().and_then(|l| l.apres) {
        Some(apres) => Ok(apres),
        // Rien n'a changé : l'élément tel qu'il est.
        None => element(&magasin.lire()?, id)
            .ok_or_else(|| interne(format!("élément {id} disparu après l'écriture"))),
    }
}

fn resultat(champs: Value) -> ResultatOutil {
    match champs {
        Value::Object(structure) => ResultatOutil::structure(structure),
        autre => ResultatOutil::texte(autre.to_string()),
    }
}

fn genre(item: &Item) -> &'static str {
    if item.est_dossier() {
        "le dossier"
    } else {
        "la note"
    }
}

// ---------------------------------------------------------------- creer_dossier

/// `creer_dossier {titre, parent?, couleur?}` → `{id}`.
pub struct CreerDossier;

impl Outil for CreerDossier {
    fn nom(&self) -> &'static str {
        "creer_dossier"
    }
    fn titre(&self) -> &'static str {
        "Créer un dossier"
    }
    fn description(&self) -> &'static str {
        "Crée un dossier, à la racine ou dans « parent » (id d'un dossier), avec une couleur \
         facultative (0 à 28). Impossible dans un dossier protégé. Rend l'id du dossier."
    }
    fn schema(&self) -> Value {
        json!({
            "type": "object", "additionalProperties": false, "required": ["titre"],
            "properties": {
                "titre": { "type": "string", "maxLength": TITRE_RECU_MAX,
                           "description": "Titre (« Nouveau dossier » si vide)." },
                "parent": schema_id(),
                "couleur": schema_couleur(),
            }
        })
    }
    fn appeler(
        &self,
        contexte: &Contexte,
        arguments: &Map<String, Value>,
    ) -> Result<ResultatOutil, ErreurOutil> {
        let parent = arguments.get("parent").and_then(Value::as_str);
        let magasin = contexte.magasin()?;
        dossier_destination(&magasin, parent)?;
        let trousseau = Trousseau::nouveau();
        let operations = Operations::new(&magasin, &trousseau);
        let (dossier, _) = ecrire_journalise(
            contexte,
            &magasin,
            self.nom(),
            Visee::Creation,
            |_, apres| {
                format!(
                    "création du dossier « {} »",
                    apres.map(|d| d.title.as_str()).unwrap_or_default()
                )
            },
            || operations.creer_dossier_rendu(parent, texte(arguments, "titre"), couleur(arguments)),
        )
        .map_err(refus_operation)?;
        let id = dossier.id.clone();
        let titre = dossier.title.clone();
        Ok(resultat(json!({ "id": id, "titre": titre })))
    }
}

// ---------------------------------------------------------------- renommer, colorer, epingler

/// `renommer {id, titre}`.
pub struct Renommer;

impl Outil for Renommer {
    fn nom(&self) -> &'static str {
        "renommer"
    }
    fn titre(&self) -> &'static str {
        "Renommer"
    }
    fn description(&self) -> &'static str {
        "Change le titre d'une note ou d'un dossier. Impossible pour un élément protégé."
    }
    fn schema(&self) -> Value {
        json!({
            "type": "object", "additionalProperties": false, "required": ["id", "titre"],
            "properties": {
                "id": schema_id(),
                "titre": { "type": "string", "maxLength": TITRE_RECU_MAX, "description": "Nouveau titre." },
            }
        })
    }
    fn appeler(
        &self,
        contexte: &Contexte,
        arguments: &Map<String, Value>,
    ) -> Result<ResultatOutil, ErreurOutil> {
        let id = texte(arguments, "id");
        let titre = texte(arguments, "titre");
        let apres = modifier_element(
            contexte,
            self.nom(),
            id,
            |i| {
                format!(
                    "{} renommé{} en « {} »",
                    genre(i),
                    if i.est_dossier() { "" } else { "e" },
                    i.title
                )
            },
            |ops| ops.renommer(id, titre),
        )?;
        Ok(resultat(
            json!({ "id": id, "titre": apres.title, "modifie": iso_8601(apres.updated_at) }),
        ))
    }
}

/// `colorer {id, couleur}`.
pub struct Colorer;

impl Outil for Colorer {
    fn nom(&self) -> &'static str {
        "colorer"
    }
    fn titre(&self) -> &'static str {
        "Changer la couleur"
    }
    fn description(&self) -> &'static str {
        "Change la couleur d'une note ou d'un dossier (0 = aucune, jusqu'à 28). Impossible pour \
         un élément protégé."
    }
    fn schema(&self) -> Value {
        json!({
            "type": "object", "additionalProperties": false, "required": ["id", "couleur"],
            "properties": { "id": schema_id(), "couleur": schema_couleur() }
        })
    }
    fn appeler(
        &self,
        contexte: &Contexte,
        arguments: &Map<String, Value>,
    ) -> Result<ResultatOutil, ErreurOutil> {
        let id = texte(arguments, "id");
        let valeur = couleur(arguments);
        let apres = modifier_element(
            contexte,
            self.nom(),
            id,
            move |i| format!("couleur {valeur} pour {} « {} »", genre(i), i.title),
            |ops| ops.colorer(id, valeur),
        )?;
        Ok(resultat(json!({ "id": id, "couleur": apres.color_index })))
    }
}

/// `epingler {id, valeur}` (idempotent : rien n'est écrit si l'élément est déjà dans cet état).
pub struct Epingler;

impl Outil for Epingler {
    fn nom(&self) -> &'static str {
        "epingler"
    }
    fn titre(&self) -> &'static str {
        "Épingler ou désépingler"
    }
    fn description(&self) -> &'static str {
        "Épingle (« valeur »: true) ou désépingle (false) une note ou un dossier ; un élément \
         épinglé reste en tête de liste. Sans effet s'il est déjà dans cet état. Impossible pour \
         un élément protégé."
    }
    fn schema(&self) -> Value {
        json!({
            "type": "object", "additionalProperties": false, "required": ["id", "valeur"],
            "properties": {
                "id": schema_id(),
                "valeur": { "type": "boolean", "description": "true pour épingler, false pour désépingler." },
            }
        })
    }
    fn appeler(
        &self,
        contexte: &Contexte,
        arguments: &Map<String, Value>,
    ) -> Result<ResultatOutil, ErreurOutil> {
        let id = texte(arguments, "id");
        let valeur = arguments.get("valeur").and_then(Value::as_bool).unwrap_or(true);
        let magasin = contexte.magasin()?;
        let actuel = element_modifiable(&magasin, id, REFUS_ELEMENT_PROTEGE)?;
        if actuel.pinned == valeur {
            return Ok(resultat(json!({ "id": id, "epingle": valeur, "change": false })));
        }
        modifier_element(
            contexte,
            self.nom(),
            id,
            move |i| {
                format!(
                    "{} « {} » {}",
                    genre(i),
                    i.title,
                    if valeur {
                        "épinglé(e)"
                    } else {
                        "désépinglé(e)"
                    }
                )
            },
            |ops| ops.epingler(id, valeur),
        )?;
        Ok(resultat(json!({ "id": id, "epingle": valeur, "change": true })))
    }
}

// ---------------------------------------------------------------- deplacer

/// `deplacer {id, dossier}` (`null` = racine).
pub struct Deplacer;

impl Outil for Deplacer {
    fn nom(&self) -> &'static str {
        "deplacer"
    }
    fn titre(&self) -> &'static str {
        "Déplacer"
    }
    fn description(&self) -> &'static str {
        "Range une note ou un dossier dans « dossier » (id d'un dossier), ou à la racine \
         (« dossier »: null). Un dossier ne peut pas aller dans lui-même ni dans l'un de ses \
         sous-dossiers. Les éléments protégés, et les dossiers protégés comme destination, \
         sont refusés : ils se déplacent depuis 36Note."
    }
    fn schema(&self) -> Value {
        json!({
            "type": "object", "additionalProperties": false, "required": ["id", "dossier"],
            "properties": {
                "id": schema_id(),
                "dossier": { "type": ["string", "null"], "minLength": 1, "maxLength": ID_MAX,
                             "description": "Id du dossier de destination, ou null pour la racine." },
            }
        })
    }
    fn appeler(
        &self,
        contexte: &Contexte,
        arguments: &Map<String, Value>,
    ) -> Result<ResultatOutil, ErreurOutil> {
        let id = texte(arguments, "id");
        let dossier = arguments.get("dossier").and_then(Value::as_str);
        let magasin = contexte.magasin()?;
        element_modifiable(&magasin, id, REFUS_DEPLACER_PROTEGE)?;
        dossier_destination(&magasin, dossier)?;
        let destination = match dossier {
            None => None,
            Some(cible) => {
                let items = magasin.lire()?;
                if cible == id || descendants_dans(&items, id).iter().any(|d| d.id == cible) {
                    return Err(ErreurOutil::Refus(REFUS_CYCLE.into()));
                }
                element(&items, cible).map(|d| d.title)
            }
        };
        modifier_element(
            contexte,
            self.nom(),
            id,
            move |i| match &destination {
                Some(titre) => format!("{} « {} » rangé(e) dans « {titre} »", genre(i), i.title),
                None => format!("{} « {} » rangé(e) à la racine", genre(i), i.title),
            },
            |ops| ops.deplacer(id, dossier).map(drop),
        )?;
        Ok(resultat(json!({ "id": id, "dossier": dossier })))
    }
}

// ---------------------------------------------------------------- supprimer

/// `supprimer {id}` : vers la corbeille, origine « ia ».
pub struct Supprimer;

impl Outil for Supprimer {
    fn nom(&self) -> &'static str {
        "supprimer"
    }
    fn titre(&self) -> &'static str {
        "Envoyer à la corbeille"
    }
    fn description(&self) -> &'static str {
        "Envoie une note ou un dossier (avec tout son contenu) dans la corbeille de 36Note. Rien \
         n'est détruit : l'utilisateur peut le restaurer depuis l'application. Impossible pour un \
         élément protégé."
    }
    fn schema(&self) -> Value {
        json!({
            "type": "object", "additionalProperties": false, "required": ["id"],
            "properties": { "id": schema_id() }
        })
    }
    fn appeler(
        &self,
        contexte: &Contexte,
        arguments: &Map<String, Value>,
    ) -> Result<ResultatOutil, ErreurOutil> {
        let id = texte(arguments, "id");
        let magasin = contexte.magasin()?;
        element_modifiable(&magasin, id, REFUS_ELEMENT_PROTEGE)?;
        let trousseau = Trousseau::nouveau();
        let operations = Operations::new(&magasin, &trousseau);
        // La corbeille, les avis de suppression et la ligne du journal s'écrivent dans la
        // transaction de `36note.json` (D-041).
        let (suppression, _) = ecrire_journalise(
            contexte,
            &magasin,
            self.nom(),
            Visee::Element(id.to_owned()),
            |avant, apres| match apres.or(avant) {
                Some(item) => format!("{} « {} » envoyé(e) à la corbeille", genre(item), item.title),
                None => "élément envoyé à la corbeille".to_owned(),
            },
            || operations.supprimer(id, Origine::Ia),
        )
        .map_err(|e| match e {
            ErreurCorbeille::Introuvable { .. } => ErreurOutil::Refus(format!("Élément introuvable : {id}")),
            ErreurCorbeille::Verrouille => ErreurOutil::Refus(REFUS_ELEMENT_PROTEGE.into()),
            ErreurCorbeille::Magasin(panne) => panne.into(),
            autre => interne(autre),
        })?;
        if let Some(avertissement) = &suppression.avertissement {
            journal!("{avertissement}");
        }
        let mut structure = Map::new();
        structure.insert("id".into(), id.into());
        structure.insert("entreeCorbeille".into(), suppression.id_entree.into());
        structure.insert("message".into(), REPONSE_CORBEILLE.into());
        Ok(ResultatOutil {
            texte: REPONSE_CORBEILLE.into(),
            structure: Some(structure),
        })
    }
}

// ---------------------------------------------------------------- remplacer_texte

/// `remplacer_texte {id, chercher, remplacer, tout?, casse?}` → nombre de remplacements.
pub struct RemplacerTexte;

impl Outil for RemplacerTexte {
    fn nom(&self) -> &'static str {
        "remplacer_texte"
    }
    fn titre(&self) -> &'static str {
        "Remplacer du texte dans une note"
    }
    fn description(&self) -> &'static str {
        "Remplace « chercher » par « remplacer » dans le contenu d'une note (paragraphes, listes, \
         légendes et cellules de tableaux), en gardant la mise en forme autour. « tout » (vrai \
         par défaut) : toutes les occurrences, sinon la première ; « casse » (vrai par défaut) : \
         respecter les majuscules. Rend le nombre de remplacements (0 si le texte est absent). \
         Impossible pour une note protégée."
    }
    fn schema(&self) -> Value {
        json!({
            "type": "object", "additionalProperties": false,
            "required": ["id", "chercher", "remplacer"],
            "properties": {
                "id": schema_id(),
                "chercher": { "type": "string", "minLength": 1, "maxLength": REMPLACEMENT_MAX,
                              "description": "Texte cherché." },
                "remplacer": { "type": "string", "maxLength": REMPLACEMENT_MAX,
                               "description": "Texte mis à la place (vide pour effacer)." },
                "tout": { "type": "boolean", "description": "Toutes les occurrences (défaut vrai)." },
                "casse": { "type": "boolean", "description": "Respecter les majuscules (défaut vrai)." },
            }
        })
    }
    fn appeler(
        &self,
        contexte: &Contexte,
        arguments: &Map<String, Value>,
    ) -> Result<ResultatOutil, ErreurOutil> {
        let id = texte(arguments, "id");
        let tout = arguments.get("tout").and_then(Value::as_bool).unwrap_or(true);
        let casse = arguments.get("casse").and_then(Value::as_bool).unwrap_or(true);
        let magasin = contexte.magasin()?;
        let item = element_accessible(contexte, &magasin, id, REFUS_ELEMENT_PROTEGE)?;
        if item.est_dossier() {
            return Err(ErreurOutil::Refus(format!(
                "« {id} » est un dossier, pas une note"
            )));
        }
        let compte = std::rc::Rc::new(std::cell::Cell::new(0_usize));
        let compte_resume = std::rc::Rc::clone(&compte);
        let operations = Operations::new(&magasin, contexte.trousseau());
        let (issue, _) = ecrire_journalise(
            contexte,
            &magasin,
            self.nom(),
            Visee::Element(id.to_owned()),
            move |avant, apres| {
                let nombre = compte_resume.get();
                format!(
                    "{nombre} remplacement{} dans la note « {} »",
                    if nombre > 1 { "s" } else { "" },
                    apres.or(avant).map(|i| i.title.as_str()).unwrap_or_default()
                )
            },
            || {
                let (chercher, remplacer) = (texte(arguments, "chercher"), texte(arguments, "remplacer"));
                let limite = if tout { usize::MAX } else { 1 };
                // Comme `Operations::remplacer_texte`, le compte en plus pour le résumé.
                operations.modifier_contenu(id, |blocs| {
                    let nombre = remplacer_dans_blocs(blocs, chercher, remplacer, limite, casse);
                    compte.set(nombre);
                    Ok((nombre > 0).then_some(nombre))
                })
            },
        )
        .map_err(refus_operation)?;
        let nombre = match issue {
            IssueContenu::RienAFaire => 0,
            // Remplacé par lui-même (« a » par « a ») : rien d'écrit.
            IssueContenu::Inchange(nombre) | IssueContenu::Ecrit(nombre, _) => nombre,
        };
        Ok(resultat(json!({ "id": id, "remplacements": nombre })))
    }
}

#[cfg(test)]
mod tests;
