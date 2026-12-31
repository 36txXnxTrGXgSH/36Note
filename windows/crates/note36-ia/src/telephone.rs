//! Cible téléphone (FR-088) : `36note-mcp --cible telephone` sert les notes de 36Note Android
//! par son pont, avec **les mêmes outils et les mêmes schémas** que la cible PC (sauf
//! `supprimer`, non exposé : D-038).
//!
//! - Liaison : le client du pont de `note36-sync` ([`ClientPont`]) — une adresse IP littérale ou
//!   `localhost`, aucune résolution de nom, jeton en en-tête `X-36-Jeton`.
//! - Appairage : au démarrage avec `--code` (ou `NOTE36_CODE`) ; le jeton est gardé dans le
//!   Gestionnaire d'identification de Windows (clé `pont:mcp-<adresse>`), relu aux lancements
//!   suivants. Sans jeton, chaque outil répond [`APPAIRAGE_REQUIS`] ; un 401 efface le jeton
//!   gardé et redemande l'appairage.
//! - Notes protégées : **jamais lues en clair**, même ouvertes sur le téléphone. L'arbre du pont
//!   est converti en éléments du modèle (sans contenu) où chaque élément protégé porte un renvoi
//!   de coffre ([`items_depuis_arbre`]) : les règles de [`Vue`] (sans clé) s'appliquent alors
//!   telles quelles, et le contenu d'une note n'est demandé au pont qu'après ce contrôle.
//! - Écritures de contenu : relire la note (`/api/note`), appliquer **la même transformation**
//!   que la cible PC sur ses blocs, ne rien écrire si rien ne change, sinon renvoyer les blocs
//!   avec `base` (409 si le téléphone a écrit entre-temps) ; ajout par `/api/ajouter`, création
//!   par `/api/creer`, recherche par `/api/rechercher`.
//! - Journal : chaque écriture est inscrite au journal local de l'IA avec `appareil:
//!   "telephone"`, sans `avant` ni `apres` : elle ne s'annule pas depuis l'application.

#[cfg(test)]
mod faux_pont;
mod outils;
#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};

use note36_core::journal_ia::{Ecriture, JournalIa};
use note36_core::modele::{Block, ChampsInconnus, Item, ItemType, LockInfo};
use note36_sync::pont::{AdressePont, ClientPont, ErreurPont};
use note36_sync::secrets::{self, Secrets};
use serde_json::{Value, json};

use crate::contexte::Contexte;
use crate::outils::{ErreurOutil, ErreurRegistre, Registre};
use crate::outils_ecriture::interne;
use crate::outils_lecture::{REFUS_NOTE_PROTEGEE, Vue};

pub use outils::NON_EXPOSES;

/// Réponse de tout outil tant que le connecteur n'est pas appairé.
pub const APPAIRAGE_REQUIS: &str = "Appairage requis : relancez avec --code (affiché sur le téléphone)";
/// Réponse après un 401 : le téléphone ne reconnaît plus le jeton.
pub const REAPPAIRAGE_REQUIS: &str = "Le téléphone ne reconnaît plus ce connecteur (pont rouvert ou \
     navigateurs révoqués). Appairage requis : relancez avec --code (affiché sur le téléphone)";
/// 409.
pub const REFUS_CONFLIT: &str =
    "La note a changé sur le téléphone pendant l'opération : relisez-la puis recommencez";
/// Titre du dossier racine des notes rapides sur le téléphone.
pub const DOSSIER_RAPIDE: &str = "Notes rapides";

/// Le téléphone servi, et l'état de l'appairage.
pub struct Telephone {
    adresse: AdressePont,
    secrets: Arc<dyn Secrets + Send + Sync>,
    client: Mutex<Option<ClientPont>>,
    /// Message rendu par les outils tant qu'il n'y a pas de client appairé.
    raison: Mutex<String>,
    /// Avertissements de l'appel en cours (écriture faite mais non journalisée, FR-113), joints
    /// à son résultat.
    avertissements: Mutex<Vec<String>>,
}

impl std::fmt::Debug for Telephone {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Telephone")
            .field("adresse", &self.adresse.hote())
            .finish_non_exhaustive()
    }
}

/// Une note lue sur le téléphone : l'élément (titre, date) et ses blocs en clair.
pub(crate) struct NoteTelephone {
    pub item: Item,
    pub blocs: Vec<Block>,
}

fn verrou<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Telephone {
    /// Clé du jeton dans le Gestionnaire d'identification, propre à l'adresse.
    pub fn cle_jeton(adresse: &AdressePont) -> String {
        secrets::cle_jeton(&format!("mcp-{}", adresse.hote()))
    }

    /// Démarrage : avec `code`, appairage (le jeton est gardé dans `secrets`) ; sans, le jeton
    /// gardé d'une fois précédente. Rend le téléphone et un message pour la sortie d'erreur
    /// (jamais le code ni le jeton).
    pub fn demarrer(
        adresse: AdressePont,
        code: Option<&str>,
        secrets: Arc<dyn Secrets + Send + Sync>,
    ) -> (Self, String) {
        let cle = Self::cle_jeton(&adresse);
        let mut raison = APPAIRAGE_REQUIS.to_owned();
        let mut message = format!("cible téléphone {} : ", adresse.hote());
        let client = match code {
            Some(code) => {
                let mut client = ClientPont::new(adresse.clone());
                match client.appairer(code) {
                    Ok(()) => {
                        if let Some(jeton) = client.jeton()
                            && let Err(e) = secrets.ecrire(&cle, jeton)
                        {
                            message.push_str(&format!("jeton non gardé ({e}), "));
                        }
                        message.push_str("appairé");
                        Some(client)
                    }
                    Err(e) => {
                        raison = format!(
                            "Appairage refusé par le téléphone ({e}). Relancez avec --code (affiché sur le téléphone)"
                        );
                        message.push_str(&format!("appairage refusé : {e}"));
                        None
                    }
                }
            }
            None => match secrets.lire(&cle) {
                Ok(Some(jeton)) => {
                    message.push_str("jeton gardé repris");
                    Some(ClientPont::avec_jeton(adresse.clone(), &jeton))
                }
                Ok(None) => {
                    message.push_str("non appairé (relancer avec --code)");
                    None
                }
                Err(e) => {
                    message.push_str(&format!("jeton illisible ({e}) : relancer avec --code"));
                    None
                }
            },
        };
        let telephone = Self {
            adresse,
            secrets,
            client: Mutex::new(client),
            raison: Mutex::new(raison),
            avertissements: Mutex::new(Vec::new()),
        };
        (telephone, message)
    }

    /// Traduit une erreur du pont pour l'IA. 401 : oublie le jeton (mémoire et gestionnaire).
    fn traduire(&self, erreur: ErreurPont) -> ErreurOutil {
        match erreur {
            ErreurPont::NonAppaire => ErreurOutil::Refus(verrou(&self.raison).clone()),
            ErreurPont::JetonExpire => {
                *verrou(&self.client) = None;
                *verrou(&self.raison) = REAPPAIRAGE_REQUIS.to_owned();
                if let Err(e) = self.secrets.effacer(&Self::cle_jeton(&self.adresse)) {
                    journal!("jeton expiré non effacé du Gestionnaire d'identification : {e}");
                }
                ErreurOutil::Refus(REAPPAIRAGE_REQUIS.into())
            }
            ErreurPont::Refuse(m) => ErreurOutil::Refus(format!("Refusé par le téléphone : {m}")),
            ErreurPont::Conflit(_) => ErreurOutil::Refus(REFUS_CONFLIT.into()),
            ErreurPont::Verrouille(_) => ErreurOutil::Refus(REFUS_NOTE_PROTEGEE.into()),
            ErreurPont::Introuvable(m) if m.contains("Point d'entrée inconnu") => ErreurOutil::Refus(
                "Le téléphone ne connaît pas cette fonction : mettez à jour 36Note Android".into(),
            ),
            ErreurPont::Introuvable(m) => ErreurOutil::Refus(m),
            ErreurPont::TropGros(m) => ErreurOutil::Refus(format!("Trop volumineux pour le téléphone : {m}")),
            ErreurPont::Injoignable(m) => ErreurOutil::Refus(format!(
                "Téléphone injoignable ({m}) : ouvrez le pont dans 36Note Android et vérifiez l'adresse"
            )),
            ErreurPont::ReponsePerdue(_) => ErreurOutil::Refus(REFUS_REPONSE_PERDUE.into()),
            ErreurPont::Statut { statut: 400, message } => ErreurOutil::Refus(message),
            ErreurPont::Statut { statut: 507, .. } => ErreurOutil::Refus(REFUS_TELEPHONE_PLEIN.into()),
            autre => interne(autre),
        }
    }

    fn avec_client<T>(
        &self,
        action: impl FnOnce(&ClientPont) -> Result<T, ErreurPont>,
    ) -> Result<T, ErreurOutil> {
        let resultat = {
            let client = verrou(&self.client);
            let Some(client) = client.as_ref() else {
                return Err(ErreurOutil::Refus(verrou(&self.raison).clone()));
            };
            action(client)
        };
        resultat.map_err(|e| self.traduire(e))
    }

    pub(crate) fn obtenir(&self, chemin: &str) -> Result<Value, ErreurOutil> {
        self.avec_client(|c| c.obtenir_json(chemin))
    }

    pub(crate) fn envoyer(&self, chemin: &str, corps: &Value) -> Result<Value, ErreurOutil> {
        self.avec_client(|c| c.envoyer_json(chemin, corps))
    }

    /// L'arbre du téléphone, en éléments du modèle sans contenu (voir [`items_depuis_arbre`]).
    pub(crate) fn items(&self) -> Result<Vec<Item>, ErreurOutil> {
        let arbre = self.obtenir("/api/arbre")?;
        Ok(items_depuis_arbre(&arbre))
    }

    /// La note `id` en clair, **après** contrôle sur l'arbre : visible, non protégée, note.
    pub(crate) fn note(&self, id: &str) -> Result<NoteTelephone, ErreurOutil> {
        let items = self.items()?;
        self.note_dans(&items, id)
    }

    /// Comme [`Self::note`], contrôlée sur un arbre déjà lu (`notes_rapides_lister` : une seule
    /// lecture de l'arbre pour toute la liste).
    pub(crate) fn note_dans(&self, items: &[Item], id: &str) -> Result<NoteTelephone, ErreurOutil> {
        let vue = Vue::new(items);
        let item = vue
            .element(id)
            .filter(|i| vue.visible(i))
            .ok_or_else(|| ErreurOutil::Refus(format!("Note introuvable : {id}")))?;
        if vue.protege(item) {
            return Err(ErreurOutil::Refus(REFUS_NOTE_PROTEGEE.into()));
        }
        if item.est_dossier() {
            return Err(ErreurOutil::Refus(format!(
                "« {id} » est un dossier, pas une note"
            )));
        }
        let mut item = item.clone();
        let reponse = self.obtenir(&format!("/api/note?id={}", encoder(id)))?;
        // Défense en profondeur : une note devenue protégée entre les deux requêtes.
        if reponse.get("protege").and_then(Value::as_bool) != Some(false) {
            return Err(ErreurOutil::Refus(REFUS_NOTE_PROTEGEE.into()));
        }
        let blocs: Vec<Block> = reponse
            .get("blocs")
            .cloned()
            .map(serde_json::from_value)
            .transpose()
            .map_err(interne)?
            .unwrap_or_default();
        if let Some(titre) = reponse.get("titre").and_then(Value::as_str) {
            item.title = titre.to_owned();
        }
        item.updated_at = reponse.get("modifie").and_then(Value::as_i64).unwrap_or(0);
        Ok(NoteTelephone { item, blocs })
    }

    /// Réécrit les blocs de `note` (`POST /api/note`, `base` = sa date lue : 409 si le
    /// téléphone a écrit depuis). Rend la nouvelle date de modification.
    pub(crate) fn ecrire_blocs(&self, note: &Item, blocs: &[Block]) -> Result<i64, ErreurOutil> {
        let reponse = self.envoyer(
            "/api/note",
            &json!({
                "id": note.id,
                "blocs": serde_json::to_value(blocs).map_err(interne)?,
                "base": note.updated_at,
                "portionsAJour": true,
            }),
        )?;
        Ok(reponse.get("modifie").and_then(Value::as_i64).unwrap_or(0))
    }

    /// Inscrit une écriture faite sur le téléphone au journal local de l'IA (non annulable).
    ///
    /// L'écriture est **déjà faite** sur le téléphone : si le journal local ne peut pas s'écrire
    /// (FR-113, revue 7), l'outil réussit quand même, avec l'avertissement « écrit, non
    /// journalisé » joint à son résultat — jamais -32603 après une écriture faite, qui pousserait
    /// le client à la refaire (doublon).
    pub(crate) fn journaliser(
        &self,
        contexte: &Contexte,
        outil: &str,
        cible: &str,
        resume: String,
    ) -> Result<(), ErreurOutil> {
        let mut extra = ChampsInconnus::new();
        extra.insert("appareil".into(), "telephone".into());
        extra.insert("adresse".into(), self.adresse.hote().into());
        let note = contexte.magasin().map_err(|e| e.to_string()).and_then(|magasin| {
            JournalIa::new(&magasin)
                .noter_avec(
                    Ecriture {
                        client: contexte.client(),
                        outil: outil.into(),
                        cible: cible.into(),
                        resume: format!("téléphone : {resume}"),
                        ..Ecriture::default()
                    },
                    extra,
                )
                .map(drop)
                .map_err(|e| e.to_string())
        });
        if let Err(e) = note {
            journal!("écriture {outil} sur le téléphone faite mais non journalisée : {e}");
            self.avertissements()
                .push(format!("{AVERTISSEMENT_NON_JOURNALISE} ({outil})"));
        }
        Ok(())
    }

    fn avertissements(&self) -> std::sync::MutexGuard<'_, Vec<String>> {
        self.avertissements
            .lock()
            .unwrap_or_else(|empoisonne| empoisonne.into_inner())
    }

    /// Avertissements de l'appel qui se termine (vidés).
    pub(crate) fn prendre_avertissements(&self) -> Vec<String> {
        std::mem::take(&mut *self.avertissements())
    }
}

/// Refus rendu quand l'écriture est partie et que la réponse n'est pas arrivée : recommencer à
/// l'aveugle ferait un doublon.
pub const REFUS_REPONSE_PERDUE: &str = "Le téléphone n'a pas répondu : l'écriture a peut-être été \
     faite. Vérifiez avec lire_note ou lister avant de recommencer";

/// Refus rendu quand le téléphone n'a plus de place : l'écriture est dans sa mémoire, et il réessaie
/// seul de l'écrire dans son fichier. Recommencer l'ajouterait une fois de plus.
pub const REFUS_TELEPHONE_PLEIN: &str = "Le téléphone n'a plus de place : l'écriture est dans sa \
     mémoire, mais pas encore dans son fichier. Ne recommencez pas : libérez de la place sur le \
     téléphone, puis vérifiez avec lire_note ou lister";

/// Avertissement joint au résultat d'une écriture faite sur le téléphone dont la ligne du
/// journal local n'a pas pu s'écrire.
pub const AVERTISSEMENT_NON_JOURNALISE: &str =
    "Écrit sur le téléphone, mais non journalisé sur ce PC : ne pas refaire l'appel";

/// Verrou factice : marque un porteur de coffre dans les éléments tirés de l'arbre (aucune clé
/// ne s'y rapporte ; il ne sert qu'aux règles de [`Vue`]).
fn verrou_factice() -> LockInfo {
    LockInfo {
        salt: String::new(),
        check: String::new(),
        biometric: None,
        auto_relock: false,
        iterations: 0,
        extra: ChampsInconnus::new(),
    }
}

/// Éléments du modèle tirés de `/api/arbre` (sans contenu). Un élément `protege` dont le parent
/// ne l'est pas est un porteur de coffre (verrou factice, renvoi vers lui-même) ; un élément
/// protégé plus bas renvoie à ce porteur : [`Vue::new`] le cache et refuse son contenu, quel que
/// soit l'état du coffre sur le téléphone.
pub(crate) fn items_depuis_arbre(arbre: &Value) -> Vec<Item> {
    let fiches: Vec<&Value> = arbre
        .get("items")
        .and_then(Value::as_array)
        .map(|l| l.iter().collect())
        .unwrap_or_default();
    let texte = |f: &Value, champ: &str| f.get(champ).and_then(Value::as_str).map(str::to_owned);
    let par_id: HashMap<String, &Value> = fiches
        .iter()
        .filter_map(|f| texte(f, "id").map(|id| (id, *f)))
        .collect();
    let protege = |f: &Value| f.get("protege").and_then(Value::as_bool).unwrap_or(false);
    // Porteur : en remontant tant que le parent est protégé (au plus autant de pas que de fiches).
    let porteur = |id: &str| -> String {
        let mut courant = id.to_owned();
        for _ in 0..par_id.len() {
            match par_id
                .get(&courant)
                .and_then(|f| texte(f, "parent"))
                .filter(|p| par_id.get(p).is_some_and(|f| protege(f)))
            {
                Some(parent) => courant = parent,
                None => break,
            }
        }
        courant
    };
    fiches
        .iter()
        .filter_map(|f| {
            let id = texte(f, "id")?;
            let (lock_owner_id, lock) = if protege(f) {
                let p = porteur(&id);
                let lock = (p == id).then(verrou_factice);
                (Some(p), lock)
            } else {
                (None, None)
            };
            Some(Item {
                parent_id: texte(f, "parent"),
                genre: if texte(f, "type").as_deref() == Some("dossier") {
                    ItemType::Folder
                } else {
                    ItemType::Note
                },
                title: texte(f, "titre").unwrap_or_default(),
                color_index: f
                    .get("couleur")
                    .and_then(Value::as_i64)
                    .and_then(|c| i32::try_from(c).ok())
                    .unwrap_or(0),
                updated_at: f.get("modifie").and_then(Value::as_i64).unwrap_or(0),
                expires_at: f.get("expire").and_then(Value::as_i64),
                pinned: f.get("epingle").and_then(Value::as_bool).unwrap_or(false),
                position: f
                    .get("position")
                    .and_then(Value::as_i64)
                    .and_then(|p| i32::try_from(p).ok())
                    .unwrap_or(0),
                lock_owner_id,
                lock,
                id,
                ..Item::default()
            })
        })
        .collect()
}

/// Encodage d'une valeur d'URL (tout sauf `A-Z a-z 0-9 - . _ ~`).
pub(crate) fn encoder(valeur: &str) -> String {
    let mut sortie = String::with_capacity(valeur.len());
    for octet in valeur.bytes() {
        if octet.is_ascii_alphanumeric() || matches!(octet, b'-' | b'.' | b'_' | b'~') {
            sortie.push(char::from(octet));
        } else {
            sortie.push_str(&format!("%{octet:02X}"));
        }
    }
    sortie
}

/// Registre de la cible téléphone (voir [`outils::registre`]).
pub fn registre_telephone(telephone: Arc<Telephone>) -> Result<Registre, ErreurRegistre> {
    outils::registre(telephone)
}
