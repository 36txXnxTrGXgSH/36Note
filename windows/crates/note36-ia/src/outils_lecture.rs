//! Outils de lecture (FR-021) : `lister`, `lire_note`, `rechercher`.
//!
//! Le connecteur est un autre processus que l'application : il n'a **aucune clé**. Une note ou
//! un dossier protégé est donc toujours verrouillé pour lui, même ouvert dans l'application :
//! son titre peut apparaître (comme dans le pont Android `WebApi.arbre`), jamais son contenu ni
//! ses enfants. Aucun de ces outils n'écrit quoi que ce soit (ni données, ni journal de l'IA).

use std::collections::{HashMap, HashSet};

use note36_core::dates::{DateLocale, Fuseau};
use note36_core::markdown::{MiseEnForme, note_vers_markdown_en};
use note36_core::modele::{Block, Item};
use note36_core::recherche::{self, ErreurRecherche, Options};
use note36_core::trousseau::Trousseau;
use serde_json::{Map, Value, json};

use crate::contexte::Contexte;
use crate::outils::{ErreurOutil, Outil, ResultatOutil};

/// Profondeur de `lister` sans argument.
pub const PROFONDEUR_PAR_DEFAUT: u64 = 3;
/// Profondeur maximale de `lister`.
pub const PROFONDEUR_MAX: u64 = 20;
/// Nombre de résultats de `rechercher` sans argument.
pub const LIMITE_PAR_DEFAUT: u64 = 20;
/// Nombre maximal de résultats de `rechercher`.
pub const LIMITE_MAX: u64 = 100;
/// Longueur maximale d'un identifiant reçu.
const ID_MAX: u64 = 200;
/// Longueur maximale d'un texte recherché.
const TEXTE_MAX: u64 = 500;

/// Refus d'une note protégée : aucun contenu, aucun détail.
pub const REFUS_NOTE_PROTEGEE: &str = "Note protégée : son contenu n'est pas accessible au connecteur";
/// Refus d'un dossier protégé.
pub const REFUS_DOSSIER_PROTEGE: &str = "Dossier protégé : son contenu n'est pas accessible au connecteur";

/// Fuseau des dates données à l'IA dans le Markdown (celui de l'export Android).
pub(crate) const FUSEAU: Fuseau = Fuseau::EuropeCentrale;

fn interne(erreur: impl std::fmt::Display) -> ErreurOutil {
    ErreurOutil::Interne(erreur.to_string())
}

fn texte_arg<'a>(arguments: &'a Map<String, Value>, nom: &str) -> Option<&'a str> {
    arguments.get(nom).and_then(Value::as_str)
}

/// Les éléments, et les règles de visibilité du connecteur : sans clé ([`Vue::new`]), ou avec
/// les coffres ouverts par un `mot_de_passe` (FR-071, [`Vue::ouverte`]).
pub(crate) struct Vue<'a> {
    par_id: HashMap<&'a str, &'a Item>,
    enfants: HashMap<Option<&'a str>, Vec<&'a Item>>,
    /// Trousseau de la session (`Vue::ouverte`) ; sinon `ferme`, toujours vide.
    session: Option<&'a Trousseau>,
    ferme: Trousseau,
}

impl<'a> Vue<'a> {
    /// Vue avec les coffres ouverts de `trousseau` (celui de la session, FR-071) : un élément
    /// d'un coffre ouvert n'est plus « protégé » pour le connecteur.
    pub(crate) fn ouverte(items: &'a [Item], trousseau: &'a Trousseau) -> Self {
        Self {
            session: Some(trousseau),
            ..Self::new(items)
        }
    }

    /// Le trousseau de la vue.
    pub(crate) fn trousseau(&self) -> &Trousseau {
        self.session.unwrap_or(&self.ferme)
    }

    /// Vue sans clé : tout élément protégé l'est pour le connecteur.
    pub(crate) fn new(items: &'a [Item]) -> Self {
        let par_id: HashMap<&str, &Item> = items.iter().map(|i| (i.id.as_str(), i)).collect();
        let mut enfants: HashMap<Option<&str>, Vec<&Item>> = HashMap::new();
        for item in items {
            // Parent absent : rangé à la racine plutôt que perdu.
            let parent = item
                .parent_id
                .as_deref()
                .filter(|p| par_id.contains_key(p) && *p != item.id);
            enfants.entry(parent).or_default().push(item);
        }
        for liste in enfants.values_mut() {
            liste.sort_by_cached_key(|i| {
                (
                    !i.est_dossier(),
                    !i.pinned,
                    i.position,
                    i.title.to_lowercase(),
                    i.id.clone(),
                )
            });
        }
        Self {
            par_id,
            enfants,
            session: None,
            ferme: Trousseau::nouveau(),
        }
    }

    /// Règle de `WebApi.visible` : un élément protégé n'apparaît que s'il est lui-même le
    /// porteur du verrou (le coffre, ou la note protégée seule), ou si son coffre est ouvert
    /// (FR-071).
    pub(crate) fn visible(&self, item: &Item) -> bool {
        match item.lock_owner_id.as_deref() {
            None => true,
            Some(porteur) => porteur == item.id || self.trousseau().est_ouvert(porteur),
        }
    }

    /// Protégé pour le connecteur : sous un verrou (l'élément ou l'un de ses ancêtres en porte
    /// un) dont le coffre n'est pas ouvert, ou contenu chiffré ou renvoi `lockOwnerId` qu'aucun
    /// coffre ouvert ne couvre. Sans clé (`Vue::new`) : tout élément protégé.
    pub(crate) fn protege(&self, item: &Item) -> bool {
        let trousseau = self.trousseau();
        let ouvert = |porteur: &str| trousseau.est_ouvert(porteur);
        match self.porteur(item) {
            Some(porteur) => {
                !ouvert(porteur)
                    || item
                        .lock_owner_id
                        .as_deref()
                        .is_some_and(|designe| designe != porteur && !ouvert(designe))
            }
            // Aucun verrou au-dessus : données incohérentes si un renvoi ou un contenu chiffré
            // traîne sur l'élément ou un ancêtre ; protégé par prudence.
            None => self
                .ancetres(item)
                .any(|e| e.lock_owner_id.is_some() || e.encrypted.is_some()),
        }
    }

    /// L'élément puis ses ancêtres, sans boucler sur des données circulaires.
    fn ancetres(&self, item: &'a Item) -> impl Iterator<Item = &'a Item> + '_ {
        let mut vus = HashSet::new();
        std::iter::successors(Some(item), |element| {
            element
                .parent_id
                .as_deref()
                .and_then(|p| self.par_id.get(p).copied())
        })
        .take_while(move |element| vus.insert(element.id.as_str()))
    }

    /// Porteur de l'élément (D-028) : le plus proche lui-même ou ancêtre qui a un verrou.
    pub(crate) fn porteur(&self, item: &'a Item) -> Option<&'a str> {
        self.ancetres(item)
            .find(|e| e.lock.is_some())
            .map(|e| e.id.as_str())
    }

    /// Tous les verrous au-dessus de l'élément (lui compris), du plus proche au plus lointain.
    pub(crate) fn verrous(&self, item: &'a Item) -> Vec<&'a Item> {
        self.ancetres(item).filter(|e| e.lock.is_some()).collect()
    }

    /// L'élément `id`.
    pub(crate) fn element(&self, id: &str) -> Option<&'a Item> {
        self.par_id.get(id).copied()
    }

    fn enfants_visibles(&self, parent: Option<&str>) -> Vec<&'a Item> {
        self.enfants
            .get(&parent)
            .map(|liste| liste.iter().copied().filter(|i| self.visible(i)).collect())
            .unwrap_or_default()
    }

    fn noeud(&self, item: &'a Item, profondeur: u64, parcourus: &mut HashSet<&'a str>) -> Value {
        let protege = self.protege(item);
        let mut noeud = json!({
            "id": item.id,
            "type": if item.est_dossier() { "dossier" } else { "note" },
            "titre": item.title,
            "couleur": item.color_index,
            "epingle": item.pinned,
            "modifie": iso_8601(item.updated_at),
            "expire": item.expires_at.map(iso_8601),
            "protege": protege,
            "verrouille": protege,
        });
        if item.est_dossier()
            && let Some(objet) = noeud.as_object_mut()
        {
            if protege {
                // Contenu d'un dossier protégé : ni listé, ni compté.
                objet.insert("dossiers".into(), Value::Null);
                objet.insert("notes".into(), Value::Null);
            } else {
                let enfants = self.enfants_visibles(Some(&item.id));
                let dossiers = enfants.iter().filter(|e| e.est_dossier()).count();
                objet.insert("dossiers".into(), dossiers.into());
                objet.insert("notes".into(), (enfants.len() - dossiers).into());
                if profondeur > 1 && parcourus.insert(&item.id) {
                    let liste: Vec<Value> = enfants
                        .into_iter()
                        .map(|e| self.noeud(e, profondeur - 1, parcourus))
                        .collect();
                    objet.insert("enfants".into(), Value::Array(liste));
                }
            }
        }
        noeud
    }
}

/// `2026-12-17T09:30:00Z` (UTC) ; `0` ou moins → `null`.
pub(crate) fn iso_8601(epoch_ms: i64) -> Value {
    if epoch_ms <= 0 {
        return Value::Null;
    }
    let d = DateLocale::depuis_epoch_ms(epoch_ms, Fuseau::Utc);
    Value::String(format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
        d.annee, d.mois, d.jour, d.heure, d.minute, d.seconde
    ))
}

fn lire_items(contexte: &Contexte) -> Result<std::sync::Arc<Vec<Item>>, ErreurOutil> {
    Ok(contexte.magasin()?.lire()?)
}

// ---------------------------------------------------------------- lister

/// `lister {dossier?, profondeur?}` : l'arborescence.
pub struct Lister;

impl Outil for Lister {
    fn nom(&self) -> &'static str {
        "lister"
    }

    fn titre(&self) -> &'static str {
        "Lister les dossiers et les notes"
    }

    fn description(&self) -> &'static str {
        "Rend l'arborescence des dossiers et des notes de 36Note (depuis la racine, ou depuis \
         « dossier »), sur « profondeur » niveaux (3 par défaut, 20 au plus). Chaque élément \
         donne son id, son type (dossier ou note), son titre, sa couleur, s'il est épinglé, sa \
         date de modification (ISO 8601, UTC), son expiration, s'il est protégé et verrouillé, \
         et pour un dossier le nombre de dossiers et de notes qu'il contient. Le contenu d'un \
         dossier protégé n'est jamais listé."
    }

    fn schema(&self) -> Value {
        json!({
            "type": "object",
            "additionalProperties": false,
            "required": [],
            "properties": {
                "dossier": {
                    "type": "string", "minLength": 1, "maxLength": ID_MAX,
                    "description": "Id du dossier de départ (racine si absent)."
                },
                "profondeur": {
                    "type": "integer", "minimum": 1, "maximum": PROFONDEUR_MAX,
                    "description": "Nombre de niveaux rendus (3 par défaut)."
                }
            }
        })
    }

    fn appeler(
        &self,
        contexte: &Contexte,
        arguments: &Map<String, Value>,
    ) -> Result<ResultatOutil, ErreurOutil> {
        let items = lire_items(contexte)?;
        lister_dans(&items, contexte.trousseau(), arguments)
    }
}

/// `lister` sur `items` (le magasin, ou l'arbre du téléphone de FR-088), règles de [`Vue`].
pub(crate) fn lister_dans(
    items: &[Item],
    trousseau: &Trousseau,
    arguments: &Map<String, Value>,
) -> Result<ResultatOutil, ErreurOutil> {
    let profondeur = arguments
        .get("profondeur")
        .and_then(Value::as_u64)
        .unwrap_or(PROFONDEUR_PAR_DEFAUT)
        .clamp(1, PROFONDEUR_MAX);
    let vue = Vue::ouverte(items, trousseau);
    let mut parcourus = HashSet::new();
    let mut structure = Map::new();
    let depart = match texte_arg(arguments, "dossier") {
        None => None,
        Some(id) => {
            let dossier = vue
                .par_id
                .get(id)
                .copied()
                .filter(|d| vue.visible(d))
                .ok_or_else(|| ErreurOutil::Refus(format!("Dossier introuvable : {id}")))?;
            if !dossier.est_dossier() {
                return Err(ErreurOutil::Refus(format!(
                    "« {id} » est une note, pas un dossier : utiliser « lire_note »"
                )));
            }
            if vue.protege(dossier) {
                return Err(ErreurOutil::Refus(REFUS_DOSSIER_PROTEGE.into()));
            }
            parcourus.insert(dossier.id.as_str());
            structure.insert(
                "dossier".into(),
                json!({ "id": dossier.id, "titre": dossier.title }),
            );
            Some(dossier.id.as_str())
        }
    };
    let elements: Vec<Value> = vue
        .enfants_visibles(depart)
        .into_iter()
        .map(|e| vue.noeud(e, profondeur, &mut parcourus))
        .collect();
    structure.insert("profondeur".into(), profondeur.into());
    structure.insert("elements".into(), Value::Array(elements));
    Ok(ResultatOutil::structure(structure))
}

// ---------------------------------------------------------------- lire_note

/// Vérification d'accès **en lecture** (`lire_note`, `lire_tableau`) : la note `id` existe,
/// n'est ni protégée ni dans un coffre, et n'est pas un dossier. Protégée d'abord : même
/// l'existence d'un élément d'un coffre ne se devine pas autrement que par ce refus.
///
/// `trousseau` : celui de la session ([`Contexte::trousseau`]) ; une note d'un coffre qu'un
/// `mot_de_passe` a ouvert est lisible (FR-071), sinon toujours vide.
pub(crate) fn note_lisible<'a>(
    items: &'a [Item],
    id: &str,
    trousseau: &'a Trousseau,
) -> Result<&'a Item, ErreurOutil> {
    let vue = Vue::ouverte(items, trousseau);
    let note = vue
        .par_id
        .get(id)
        .copied()
        .ok_or_else(|| ErreurOutil::Refus(format!("Note introuvable : {id}")))?;
    if vue.protege(note) {
        return Err(ErreurOutil::Refus(REFUS_NOTE_PROTEGEE.into()));
    }
    if note.est_dossier() {
        return Err(ErreurOutil::Refus(format!(
            "« {id} » est un dossier, pas une note : utiliser « lister »"
        )));
    }
    Ok(note)
}

/// `lire_note {id, format?}` : le contenu d'une note non protégée.
pub struct LireNote;

impl Outil for LireNote {
    fn nom(&self) -> &'static str {
        "lire_note"
    }

    fn titre(&self) -> &'static str {
        "Lire une note"
    }

    fn description(&self) -> &'static str {
        "Rend le contenu d'une note, désignée par son id : en Markdown enrichi (par défaut ; \
         gras, italique, barré, listes, tableaux) ou en blocs JSON du modèle de 36Note \
         (« format »: « blocs »). Une note protégée par un mot de passe n'est jamais lisible \
         par ce connecteur."
    }

    fn schema(&self) -> Value {
        json!({
            "type": "object",
            "additionalProperties": false,
            "required": ["id"],
            "properties": {
                "id": {
                    "type": "string", "minLength": 1, "maxLength": ID_MAX,
                    "description": "Id de la note (donné par « lister » ou « rechercher »)."
                },
                "format": {
                    "type": "string", "enum": ["markdown", "blocs"],
                    "description": "« markdown » (défaut) ou « blocs »."
                }
            }
        })
    }

    fn appeler(
        &self,
        contexte: &Contexte,
        arguments: &Map<String, Value>,
    ) -> Result<ResultatOutil, ErreurOutil> {
        let id = texte_arg(arguments, "id").unwrap_or_default();
        let items = lire_items(contexte)?;
        let trousseau = contexte.trousseau();
        let note = note_lisible(&items, id, trousseau)?;
        // Contenu en clair : les blocs, ou ceux déchiffrés d'un coffre ouvert (FR-071).
        let blocs = trousseau
            .blocs_de(note)
            .ok_or_else(|| ErreurOutil::Refus(REFUS_NOTE_PROTEGEE.into()))?;
        rendre_note(note, &blocs, arguments)
    }
}

/// Réponse de `lire_note` pour `note` et ses blocs en clair (magasin, ou téléphone de FR-088).
pub(crate) fn rendre_note(
    note: &Item,
    blocs: &[Block],
    arguments: &Map<String, Value>,
) -> Result<ResultatOutil, ErreurOutil> {
    let mut structure = Map::new();
    structure.insert("id".into(), note.id.clone().into());
    structure.insert("titre".into(), note.title.clone().into());
    structure.insert("modifie".into(), iso_8601(note.updated_at));
    match texte_arg(arguments, "format") {
        Some("blocs") => {
            structure.insert("format".into(), "blocs".into());
            structure.insert("blocs".into(), serde_json::to_value(blocs).map_err(interne)?);
            Ok(ResultatOutil::structure(structure))
        }
        _ => {
            let markdown = note_vers_markdown_en(note, blocs, FUSEAU, MiseEnForme::Enrichie);
            structure.insert("format".into(), "markdown".into());
            structure.insert("contenu".into(), markdown.clone().into());
            Ok(ResultatOutil {
                texte: markdown,
                structure: Some(structure),
            })
        }
    }
}

// ---------------------------------------------------------------- rechercher

/// `rechercher {texte, dossier?, limite?}` : la recherche de FR-012.
pub struct Rechercher;

impl Outil for Rechercher {
    fn nom(&self) -> &'static str {
        "rechercher"
    }

    fn titre(&self) -> &'static str {
        "Rechercher dans les notes"
    }

    fn description(&self) -> &'static str {
        "Cherche un texte dans les titres et le contenu des notes, sans tenir compte des \
         majuscules ni des accents, éventuellement sous un « dossier ». Rend au plus « limite » \
         notes (20 par défaut, 100 au plus), titre correspondant d'abord : id, titre, chemin \
         des dossiers, extrait autour de la première occurrence, nombre d'occurrences. Les \
         notes protégées ne sont cherchées que par leur titre."
    }

    fn schema(&self) -> Value {
        json!({
            "type": "object",
            "additionalProperties": false,
            "required": ["texte"],
            "properties": {
                "texte": {
                    "type": "string", "minLength": 1, "maxLength": TEXTE_MAX,
                    "description": "Texte cherché."
                },
                "dossier": {
                    "type": "string", "minLength": 1, "maxLength": ID_MAX,
                    "description": "Id d'un dossier : ne chercher que dessous."
                },
                "limite": {
                    "type": "integer", "minimum": 1, "maximum": LIMITE_MAX,
                    "description": "Nombre maximal de résultats (20 par défaut)."
                }
            }
        })
    }

    fn appeler(
        &self,
        contexte: &Contexte,
        arguments: &Map<String, Value>,
    ) -> Result<ResultatOutil, ErreurOutil> {
        let texte = texte_arg(arguments, "texte").unwrap_or_default();
        let limite = arguments
            .get("limite")
            .and_then(Value::as_u64)
            .unwrap_or(LIMITE_PAR_DEFAUT)
            .clamp(1, LIMITE_MAX);
        let items = lire_items(contexte)?;
        let vue = Vue::ouverte(&items, contexte.trousseau());
        let dans = texte_arg(arguments, "dossier");
        if let Some(id) = dans {
            match vue.par_id.get(id) {
                Some(d) if d.est_dossier() && vue.protege(d) => {
                    return Err(ErreurOutil::Refus(REFUS_DOSSIER_PROTEGE.into()));
                }
                Some(d) if !d.est_dossier() => {
                    return Err(ErreurOutil::Refus(format!("« {id} » n'est pas un dossier")));
                }
                _ => {}
            }
        }
        let options = Options {
            dans: dans.map(str::to_owned),
            limite: usize::try_from(limite).unwrap_or(usize::MAX),
        };
        let resultats = recherche::rechercher(&items, vue.trousseau(), texte, &options).map_err(
            |erreur| match erreur {
                ErreurRecherche::RequeteVide => {
                    ErreurOutil::Refus("Texte recherché vide (blancs seulement)".into())
                }
                ErreurRecherche::DossierIntrouvable { id } => {
                    ErreurOutil::Refus(format!("Dossier introuvable : {id}"))
                }
            },
        )?;
        let liste: Vec<Value> = resultats
            .into_iter()
            // Défense en profondeur : d'une note protégée, seul le titre a pu correspondre ;
            // ni extrait ni compte qui viendraient d'un contenu (données incohérentes).
            .filter_map(|mut r| {
                if vue.par_id.get(r.id.as_str()).is_none_or(|i| vue.protege(i)) {
                    if !r.dans_titre {
                        return None;
                    }
                    r.extrait = None;
                    r.occurrences = 1;
                }
                Some(r)
            })
            .map(|r| {
                json!({
                    "id": r.id,
                    "titre": r.titre,
                    "chemin": r.chemin,
                    "extrait": r.extrait,
                    "occurrences": r.occurrences,
                    "dansTitre": r.dans_titre,
                })
            })
            .collect();
        let mut structure = Map::new();
        structure.insert("nombre".into(), liste.len().into());
        structure.insert("resultats".into(), Value::Array(liste));
        Ok(ResultatOutil::structure(structure))
    }
}

#[cfg(test)]
mod tests;
