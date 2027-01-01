//! Trousseau de session : clés ouvertes et contenu déchiffré des notes protégées, **uniquement
//! en mémoire** (`data/NoteAccess.kt`).
//!
//! Toute lecture ou écriture du contenu d'une note passe par ici : l'application, le connecteur
//! IA et la synchronisation voient le même contenu déchiffré, et refermer un coffre le retire
//! partout à la fois. Le fichier de données ne contient que la forme chiffrée.
//!
//! - Une clé est rangée sous l'identifiant de l'élément **porteur** du verrou (`lock`) ; une note
//!   protégée la trouve par son `lockOwnerId`.
//! - Le contenu déchiffré est gardé en cache par note, avec la charge dont il provient : si la
//!   charge change (synchronisation, import), le cache est ignoré et la note redéchiffrée.
//! - Le chiffrement différé d'Android (`pendingEncrypt`) n'existe pas ici : l'application
//!   regroupe elle-même ses écritures (FR-039). [`Trousseau::preparer_ecriture`] chiffre aussitôt.
//!
//! Les clés sont des [`Cle`] (effacées à leur destruction) ; le texte en cache est effacé quand il
//! quitte le trousseau. `Debug` n'affiche que des nombres.

#[cfg(test)]
mod tests;

use std::collections::{BTreeSet, HashMap};
use std::fmt;
use std::sync::{Mutex, MutexGuard, PoisonError};

use zeroize::{Zeroize, Zeroizing};

use crate::chiffrement::{self, Cle, ErreurChiffrement};
use crate::images;
use crate::magasin::maintenant_ms;
use crate::modele::{Block, Item};

/// Erreurs d'accès au contenu protégé. Aucune ne cite un mot de passe, une clé ou un clair.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ErreurAcces {
    /// Le mot de passe n'ouvre pas ce verrou.
    #[error("mot de passe incorrect")]
    MotDePasseIncorrect,

    /// L'élément ne porte pas de verrou : il n'y a rien à déverrouiller.
    #[error("cet élément n'est pas protégé par un mot de passe")]
    PasDeVerrou,

    /// La note est protégée et son coffre est fermé.
    #[error("la note est verrouillée : déverrouiller d'abord son coffre")]
    Verrouille,

    /// Le chiffrement a échoué.
    #[error(transparent)]
    Chiffrement(#[from] ErreurChiffrement),

    /// Les blocs n'ont pas pu être mis en JSON.
    #[error("mise en JSON du contenu impossible")]
    Serialisation,
}

/// Contenu déchiffré d'une note, avec ce qui permet de savoir s'il est encore valable.
struct Contenu {
    /// Porteur du verrou dont la clé l'a déchiffré.
    porteur: String,
    /// Charge chiffrée dont il provient (`Item.encrypted`).
    charge: String,
    blocs: Vec<Block>,
}

impl Drop for Contenu {
    fn drop(&mut self) {
        effacer_blocs(&mut self.blocs);
    }
}

/// Efface le texte des blocs (texte, cellules, légendes, clés d'images) avant de les libérer.
/// Les copies déjà rendues à l'appelant ne sont pas concernées.
fn effacer_blocs(blocs: &mut [Block]) {
    for bloc in blocs {
        bloc.text.zeroize();
        if let Some(tableau) = bloc.table.as_mut() {
            tableau.rows.iter_mut().flatten().for_each(Zeroize::zeroize);
            // Clés des images de cellule (FR-141).
            for image in tableau.cell_images.values_mut().flatten() {
                image.key.zeroize();
            }
        }
        if let Some(image) = bloc.image.as_mut() {
            image.key.zeroize();
        }
    }
}

#[derive(Default)]
struct Etat {
    /// Clé ouverte, par identifiant de porteur.
    cles: HashMap<String, Cle>,
    /// Contenu déchiffré, par identifiant de note.
    contenus: HashMap<String, Contenu>,
}

/// Clés ouvertes et contenu déchiffré de la session. Partageable entre fils (`Arc<Trousseau>`) :
/// toutes les méthodes prennent `&self`, l'état est derrière un seul verrou, jamais tenu pendant
/// une dérivation de clé ou un déchiffrement.
#[derive(Default)]
pub struct Trousseau {
    etat: Mutex<Etat>,
}

impl fmt::Debug for Trousseau {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let etat = self.etat();
        f.debug_struct("Trousseau")
            .field("ouverts", &etat.cles.len())
            .field("contenus", &etat.contenus.len())
            .finish()
    }
}

/// Chiffre une liste de blocs avec la clé d'un coffre (`NoteAccess.encodeBlocks`) : JSON compact,
/// tous les champs écrits (comme le `json` de `NotesRepository`).
pub fn encoder_blocs(cle: &Cle, blocs: &[Block]) -> Result<String, ErreurAcces> {
    let json = Zeroizing::new(serde_json::to_string(blocs).map_err(|_| ErreurAcces::Serialisation)?);
    Ok(chiffrement::chiffrer_texte(cle, &json)?)
}

/// Déchiffre la liste de blocs d'une note protégée. `None` si la clé ne convient pas ou si le
/// contenu n'est pas une liste de blocs.
fn decoder_blocs(cle: &Cle, charge: &str) -> Option<Vec<Block>> {
    let json = Zeroizing::new(chiffrement::dechiffrer_texte(cle, charge).ok()?);
    serde_json::from_str(&json).ok()
}

impl Trousseau {
    /// Trousseau vide : tout est verrouillé.
    pub fn nouveau() -> Self {
        Self::default()
    }

    /// L'état, même si un fil a paniqué en le tenant (il ne reste jamais à moitié modifié).
    fn etat(&self) -> MutexGuard<'_, Etat> {
        self.etat.lock().unwrap_or_else(PoisonError::into_inner)
    }

    // ---------------------------------------------------------------- clés

    /// Range la clé ouverte d'un porteur pour la session (`open`).
    pub fn ouvrir(&self, id_porteur: impl Into<String>, cle: Cle) {
        self.etat().cles.insert(id_porteur.into(), cle);
    }

    /// Vérifie le mot de passe du porteur et, s'il est bon, ouvre son coffre. Le mot de passe est
    /// effacé de la mémoire au retour ; un mauvais mot de passe ne laisse aucune clé.
    pub fn deverrouiller(&self, porteur: &Item, mot_de_passe: Zeroizing<String>) -> Result<(), ErreurAcces> {
        let verrou = porteur.lock.as_ref().ok_or(ErreurAcces::PasDeVerrou)?;
        // Dérivation lente (PBKDF2) : hors du verrou du trousseau.
        let cle = chiffrement::verifier(verrou, &mot_de_passe).ok_or(ErreurAcces::MotDePasseIncorrect)?;
        drop(mot_de_passe);
        self.ouvrir(porteur.id.clone(), cle);
        Ok(())
    }

    /// Referme un porteur (`close`) : sa clé et le contenu de toutes les notes qu'il protège
    /// quittent la mémoire.
    pub fn fermer(&self, id_porteur: &str) {
        let mut etat = self.etat();
        etat.cles.remove(id_porteur);
        etat.contenus.retain(|_, contenu| contenu.porteur != id_porteur);
    }

    /// Referme les porteurs dont la clé ouverte n'ouvre plus le verrou de `items` : mot de passe
    /// changé ou retiré ailleurs (synchronisation, autre fenêtre). Une telle clé ne lit plus rien,
    /// et ce qu'on chiffrerait avec elle serait perdu : aucun mot de passe ne la redonne. Les
    /// porteurs absents de `items` ne sont pas touchés. Rend les coffres refermés.
    pub fn fermer_perimes(&self, items: &[Item]) -> Vec<String> {
        let ouverts: Vec<(String, Cle)> = {
            let etat = self.etat();
            etat.cles
                .iter()
                .map(|(id, cle)| (id.clone(), cle.clone()))
                .collect()
        };
        let mut perimes = Vec::new();
        for (id, cle) in ouverts {
            let Some(porteur) = items.iter().find(|i| i.id == id) else {
                continue;
            };
            let bonne = porteur
                .lock
                .as_ref()
                .is_some_and(|v| chiffrement::verifier_cle_brute(v, cle.octets()).is_some());
            if !bonne {
                self.fermer(&id);
                perimes.push(id);
            }
        }
        perimes
    }

    /// Referme tout (`closeAll`). `false` s'il n'y avait rien d'ouvert.
    pub fn tout_fermer(&self) -> bool {
        let mut etat = self.etat();
        let ouvert = !etat.cles.is_empty();
        etat.cles.clear();
        etat.contenus.clear();
        ouvert
    }

    /// Oublie tout ce qui concerne des éléments supprimés (`forget`) : leur clé s'ils étaient
    /// porteurs, leur contenu s'ils étaient des notes, et le contenu des notes qu'ils protégeaient.
    pub fn oublier<I, S>(&self, ids: I)
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let ids: BTreeSet<String> = ids.into_iter().map(|id| id.as_ref().to_owned()).collect();
        let mut etat = self.etat();
        etat.cles.retain(|id, _| !ids.contains(id));
        etat.contenus
            .retain(|id, contenu| !ids.contains(id) && !ids.contains(&contenu.porteur));
    }

    /// Oublie le contenu déchiffré de ces notes, sans toucher aux clés (`forgetContent`).
    pub fn oublier_contenu<I, S>(&self, ids: I)
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let mut etat = self.etat();
        for id in ids {
            etat.contenus.remove(id.as_ref());
        }
    }

    /// Le coffre de ce porteur est-il ouvert ?
    pub fn est_ouvert(&self, id_porteur: &str) -> bool {
        self.etat().cles.contains_key(id_porteur)
    }

    /// L'élément est-il protégé et encore fermé (`isLocked`) ?
    pub fn est_verrouille(&self, item: &Item) -> bool {
        item.lock_owner_id
            .as_deref()
            .is_some_and(|porteur| !self.est_ouvert(porteur))
    }

    /// Clé du coffre qui protège l'élément (`keyFor`), s'il est ouvert.
    pub fn cle_pour(&self, item: &Item) -> Option<Cle> {
        item.lock_owner_id
            .as_deref()
            .and_then(|porteur| self.cle_de(porteur))
    }

    /// Clé ouverte d'un porteur (`keyOf`).
    pub fn cle_de(&self, id_porteur: &str) -> Option<Cle> {
        self.etat().cles.get(id_porteur).cloned()
    }

    /// Porteurs ouverts (`unlockedIds`).
    pub fn ids_ouverts(&self) -> BTreeSet<String> {
        self.etat().cles.keys().cloned().collect()
    }

    // ---------------------------------------------------------------- contenu

    /// Contenu d'une note (`blocksOf`) : ses blocs si elle est en clair ; si elle est chiffrée,
    /// ses blocs déchiffrés (gardés en cache) quand son coffre est ouvert, `None` sinon — ou si
    /// la charge ne se déchiffre pas.
    pub fn blocs_de(&self, item: &Item) -> Option<Vec<Block>> {
        let Some(charge) = item.encrypted.as_deref() else {
            return Some(item.blocks.clone());
        };
        let porteur = item.lock_owner_id.as_deref()?;
        let cle = {
            let etat = self.etat();
            let cle = etat.cles.get(porteur)?;
            if let Some(contenu) = etat.contenus.get(&item.id)
                && contenu.porteur == porteur
                && contenu.charge == charge
            {
                return Some(contenu.blocs.clone());
            }
            cle.clone()
        };
        // Déchiffrement hors du verrou : les autres fils lisent pendant ce temps.
        let blocs = decoder_blocs(&cle, charge)?;
        let mut etat = self.etat();
        // Le coffre a pu être refermé entre-temps : ne rien remettre en cache dans ce cas.
        if etat.cles.contains_key(porteur) {
            etat.contenus.insert(
                item.id.clone(),
                Contenu {
                    porteur: porteur.to_owned(),
                    charge: charge.to_owned(),
                    blocs: blocs.clone(),
                },
            );
        }
        Some(blocs)
    }

    /// L'élément à enregistrer avec ce nouveau contenu (`stageBlocks` + `flushPendingEncrypt`) :
    ///
    /// - note en clair : `blocks` remplacés, `encrypted` nul ;
    /// - note protégée et ouverte : `blocks` vide, `encrypted` = nouvelle charge (le cache suit) ;
    /// - dans les deux cas `imageIds` est recalculé depuis les blocs, et `updatedAt` = maintenant
    ///   (comme `NotesRepository.updateItem`) ;
    /// - note protégée et fermée : [`ErreurAcces::Verrouille`], rien n'est touché.
    pub fn preparer_ecriture(&self, item: &Item, blocs: Vec<Block>) -> Result<Item, ErreurAcces> {
        let ids_images = images::referencees(&blocs);
        let Some(porteur) = item.lock_owner_id.as_deref() else {
            self.etat().contenus.remove(&item.id);
            return Ok(Item {
                blocks: blocs,
                encrypted: None,
                image_ids: ids_images.clone(),
                updated_at: maintenant_ms(),
                ..item.clone()
            });
        };
        let cle = self.cle_de(porteur).ok_or(ErreurAcces::Verrouille)?;
        let charge = encoder_blocs(&cle, &blocs)?;
        let mut etat = self.etat();
        if !etat.cles.contains_key(porteur) {
            // Refermé pendant le chiffrement : l'écriture n'a plus lieu d'être.
            return Err(ErreurAcces::Verrouille);
        }
        etat.contenus.insert(
            item.id.clone(),
            Contenu {
                porteur: porteur.to_owned(),
                charge: charge.clone(),
                blocs,
            },
        );
        drop(etat);
        Ok(Item {
            blocks: Vec::new(),
            encrypted: Some(charge),
            image_ids: ids_images,
            updated_at: maintenant_ms(),
            ..item.clone()
        })
    }

    /// `item`, ancienne version en clair d'une note aujourd'hui protégée comme `protegee` : la même,
    /// chiffrée avec la clé de son dossier. `None` si celui-ci est fermé, ou si la clé ouverte ici est celle
    /// d'un mot de passe changé depuis : rangée avec le nouveau verrou, plus rien n'ouvrirait `item`.
    pub fn proteger_comme(&self, protegee: &Item, item: &Item) -> Option<Item> {
        let cle = self.cle_pour(protegee)?;
        if let Some(charge) = &protegee.encrypted {
            chiffrement::dechiffrer_texte(&cle, charge).ok()?;
        }
        Some(Item {
            encrypted: Some(encoder_blocs(&cle, &item.blocks).ok()?),
            blocks: Vec::new(),
            lock: protegee.lock.clone(),
            lock_owner_id: protegee.lock_owner_id.clone(),
            ..item.clone()
        })
    }

    /// Nombre de notes dont le contenu déchiffré est en cache (tests).
    #[cfg(test)]
    fn nb_contenus(&self) -> usize {
        self.etat().contenus.len()
    }
}
