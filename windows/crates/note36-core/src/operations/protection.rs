//! Protection par mot de passe (FR-065, portage de `setLock`, `removeLock`, `moveItem`,
//! `unlock` et `relock` de `ui/NotesViewModel.kt`) : poser, retirer ou changer le mot de passe
//! d'une note ou d'un dossier, l'ouvrir et le fermer, déplacer un élément entre coffres.
//!
//! - Chaque opération est **une** transaction de [`Magasin::modifier`](crate::magasin::Magasin):
//!   tout le sous-arbre est converti sur une copie, puis vérifié par
//!   [`coffres::faire_respecter`] (D-028) ; au moindre échec (contenu indéchiffrable, coffre
//!   fermé, chiffrement en panne) rien n'est écrit, aucune note n'est à moitié convertie.
//! - Le trousseau n'est touché qu'après l'écriture réussie : la clé d'un nouveau verrou n'y entre
//!   qu'une fois le contenu chiffré enregistré.
//! - Les verrous neufs sont ceux de `Crypto.createLock` ([`chiffrement::creer_verrou`] :
//!   210 000 itérations, sel aléatoire) ; la dérivation lente se fait hors du verrou du magasin.
//! - `LockInfo.biometric` est recopié tel quel par toutes les opérations, sauf le changement de
//!   mot de passe qui l'efface : il chiffre l'ancienne clé, qui n'ouvrirait plus rien.
//! - Comme Android, aucune de ces opérations ne change `updatedAt`, sauf le déplacement pour
//!   l'élément déplacé (FR-011) et le réglage « reverrouiller en quittant » (`updateItem`
//!   d'Android) : la synchronisation décide par empreinte, jamais par date.

#[cfg(test)]
mod tests;

use std::collections::HashSet;

use zeroize::Zeroizing;

use super::{ErreurOperation, Operations, descendants_dans, index_de};
use crate::chiffrement::{self, Cle};
use crate::coffres::{self, ErreurCoffre, Incoherence, Releve};
use crate::magasin::maintenant_ms;
use crate::modele::{Block, Item, LockInfo};
use crate::traces;
use crate::trousseau::{ErreurAcces, encoder_blocs};

/// Issue d'un déplacement admis (`MoveResult.OK` / `SAME_PLACE`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Deplacement {
    /// L'élément a changé de dossier (et de coffre s'il le fallait).
    Fait,
    /// Il y était déjà : rien n'a été écrit.
    MemeEndroit,
}

impl Operations<'_> {
    // ---------------------------------------------------------------- ouvrir / fermer

    /// Ouvre le coffre porté par `id` pour la session (`unlock`). Élément sans verrou :
    /// `PasProtege` ; mauvais mot de passe : `Acces(MotDePasseIncorrect)`.
    pub fn ouvrir(&self, id: &str, mot_de_passe: &str) -> Result<(), ErreurOperation> {
        let base = self.magasin.lire()?;
        let item = &base[index_de(&base, id)?];
        let verrou = item.lock.as_ref().ok_or(ErreurOperation::PasProtege)?;
        // Dérivation lente : hors de tout verrou.
        let cle = chiffrement::verifier(verrou, mot_de_passe).ok_or(ErreurAcces::MotDePasseIncorrect)?;
        self.trousseau.ouvrir(id, cle);
        Ok(())
    }

    /// Referme le coffre porté par `id` (`relock`) : sa clé et le contenu déchiffré de ses notes
    /// quittent la mémoire. Sans effet s'il n'était pas ouvert.
    pub fn fermer(&self, id: &str) {
        self.trousseau.fermer(id);
    }

    /// Change le réglage « reverrouiller en quittant » d'un élément protégé (`setAutoRelock`) ;
    /// sans verrou : `PasProtege`. Le contenu n'est pas touché.
    pub fn definir_reverrouillage_auto(&self, id: &str, auto: bool) -> Result<(), ErreurOperation> {
        self.magasin.modifier(|base| {
            let index = index_de(base, id)?;
            let verrou = base[index].lock.as_mut().ok_or(ErreurOperation::PasProtege)?;
            verrou.auto_relock = auto;
            base[index].updated_at = maintenant_ms();
            Ok(())
        })
    }

    // ---------------------------------------------------------------- poser

    /// Protège une note ou un dossier entier par un mot de passe (`setLock`).
    ///
    /// Une note est chiffrée ; un dossier devient porteur : ses descendants qui ne sont pas déjà
    /// dans un coffre reçoivent `lockOwnerId = id` et leurs notes sont chiffrées, ceux protégés
    /// par leur propre verrou (et tout ce qu'ils contiennent) restent intacts. Refus : élément
    /// déjà protégé ou dans un coffre (`Protege`), mot de passe vide (`MotDePasseVide`). Le
    /// coffre est ouvert dans le trousseau une fois l'écriture faite.
    pub fn proteger(
        &self,
        id: &str,
        mot_de_passe: &str,
        reverrouillage_auto: bool,
    ) -> Result<(), ErreurOperation> {
        if mot_de_passe.is_empty() {
            return Err(ErreurOperation::MotDePasseVide);
        }
        self.refuser_si_protege(id)?;
        let (verrou, cle) = chiffrement::creer_verrou(mot_de_passe).map_err(ErreurAcces::from)?;
        self.proteger_avec(
            id,
            LockInfo {
                auto_relock: reverrouillage_auto,
                ..verrou
            },
            cle,
        )
    }

    /// Refus anticipé, avant la dérivation lente (revérifié dans la transaction).
    fn refuser_si_protege(&self, id: &str) -> Result<(), ErreurOperation> {
        let base = self.magasin.lire()?;
        let item = &base[index_de(&base, id)?];
        if item.est_protege() || coffres::porteur_de(&base, id).is_some() {
            return Err(ErreurOperation::Protege);
        }
        Ok(())
    }

    /// [`Self::proteger`] avec un verrou et sa clé déjà faits.
    pub(crate) fn proteger_avec(&self, id: &str, verrou: LockInfo, cle: Cle) -> Result<(), ErreurOperation> {
        self.magasin.modifier(|base| {
            let releve = Releve::de(base);
            let index = index_de(base, id)?;
            if base[index].est_protege() || coffres::porteur_de(base, id).is_some() {
                return Err(ErreurOperation::Protege);
            }
            // Ceux qui n'ont encore aucun porteur : l'élément et, pour un dossier, ses
            // descendants hors de tout coffre (`lockOwnerId == null` chez Android).
            let mut cibles: Vec<String> = vec![id.to_owned()];
            if base[index].est_dossier() {
                cibles.extend(
                    descendants_dans(base, id)
                        .into_iter()
                        .filter(|d| d.lock_owner_id.is_none() && d.lock.is_none())
                        .map(|d| d.id.clone()),
                );
            }
            let cibles_set: HashSet<&str> = cibles.iter().map(String::as_str).collect();
            for item in base.iter_mut().filter(|i| cibles_set.contains(i.id.as_str())) {
                if item.encrypted.is_some() {
                    return Err(incoherent(item, Incoherence::ChiffreHorsCoffre));
                }
                if item.est_note() {
                    item.encrypted = Some(encoder_blocs(&cle, &item.blocks)?);
                    item.blocks.clear();
                }
                item.lock_owner_id = Some(id.to_owned());
            }
            base[index].lock = Some(verrou);
            coffres::faire_respecter(&releve, base, &cibles, self.trousseau)?;
            Ok::<_, ErreurOperation>(())
        })?;
        self.trousseau.ouvrir(id, cle);
        traces::effacer_ou_signaler(self.magasin, self.trousseau);
        Ok(())
    }

    // ---------------------------------------------------------------- retirer

    /// Retire la protection portée par `id` (`removeLock`) : tout ce que porte ce verrou
    /// redevient en clair. Le coffre doit être ouvert (`Verrouille` / `DossierVerrouille`
    /// sinon) ; sans verrou : `PasProtege`. Si l'élément est lui-même rangé dans un autre coffre,
    /// son contenu y est rechiffré avec la clé de celui-ci (D-028 : il doit être ouvert). Le
    /// trousseau oublie ensuite la clé et le contenu en cache.
    pub fn retirer_protection(&self, id: &str) -> Result<(), ErreurOperation> {
        let portes = self.magasin.modifier(|base| {
            let releve = Releve::de(base);
            let cle = self.cle_du_porteur(base, id)?;
            let portes = convertir_portes(base, id, &cle, None)?;
            let index = index_de(base, id)?;
            base[index].lock = None;
            coffres::faire_respecter(&releve, base, &portes, self.trousseau)?;
            Ok::<_, ErreurOperation>(portes)
        })?;
        self.trousseau
            .oublier(portes.iter().map(String::as_str).chain([id]));
        Ok(())
    }

    // ---------------------------------------------------------------- changer

    /// Change le mot de passe du coffre porté par `id` : nouveau verrou (210 000 itérations,
    /// sel neuf), toutes les notes qu'il porte rechiffrées avec la nouvelle clé dans la même
    /// transaction (règle 4 de D-028). `ancien` doit ouvrir le verrou en place
    /// (`Acces(MotDePasseIncorrect)` sinon) ; nouveau vide : `MotDePasseVide`. Le réglage
    /// « reverrouiller en quittant » et les champs inconnus du verrou sont gardés ; `biometric`
    /// est effacé (il chiffre l'ancienne clé). Le coffre reste ouvert, avec la nouvelle clé.
    pub fn changer_mot_de_passe(&self, id: &str, ancien: &str, nouveau: &str) -> Result<(), ErreurOperation> {
        if nouveau.is_empty() {
            return Err(ErreurOperation::MotDePasseVide);
        }
        let verrou = {
            let base = self.magasin.lire()?;
            base[index_de(&base, id)?]
                .lock
                .clone()
                .ok_or(ErreurOperation::PasProtege)?
        };
        // Les deux dérivations lentes, hors du verrou du magasin.
        let ancienne_cle = chiffrement::verifier(&verrou, ancien).ok_or(ErreurAcces::MotDePasseIncorrect)?;
        let (neuf, nouvelle_cle) = chiffrement::creer_verrou(nouveau).map_err(ErreurAcces::from)?;
        self.changer_verrou(id, &ancienne_cle, neuf, nouvelle_cle)
    }

    /// [`Self::changer_mot_de_passe`] avec l'ancienne clé et le nouveau verrou déjà faits.
    pub(crate) fn changer_verrou(
        &self,
        id: &str,
        ancienne_cle: &Cle,
        neuf: LockInfo,
        nouvelle_cle: Cle,
    ) -> Result<(), ErreurOperation> {
        self.magasin.modifier(|base| {
            let releve = Releve::de(base);
            let index = index_de(base, id)?;
            let en_place = base[index].lock.clone().ok_or(ErreurOperation::PasProtege)?;
            // Le verrou a pu changer depuis la vérification (synchronisation) : revérifié ici.
            chiffrement::verifier_cle_brute(&en_place, ancienne_cle.octets())
                .ok_or(ErreurAcces::MotDePasseIncorrect)?;
            let portes = convertir_portes(base, id, ancienne_cle, Some(&nouvelle_cle))?;
            base[index].lock = Some(LockInfo {
                auto_relock: en_place.auto_relock,
                biometric: None,
                extra: en_place.extra,
                ..neuf
            });
            coffres::faire_respecter(&releve, base, &portes, self.trousseau)?;
            Ok::<_, ErreurOperation>(())
        })?;
        self.trousseau.fermer(id);
        self.trousseau.ouvrir(id, nouvelle_cle);
        Ok(())
    }

    // ---------------------------------------------------------------- déplacer

    /// Déplace un élément (note, ou dossier avec tout son contenu) vers un dossier, ou à la
    /// racine (`None`) (`moveItem`). Le chiffrement suit : ce qui sort d'un coffre redevient en
    /// clair, ce qui entre dans un coffre est chiffré avec sa clé, ce qui change de coffre est
    /// rechiffré ; un élément porteur de son propre verrou est déplacé tel quel avec tout ce
    /// qu'il porte.
    ///
    /// Refus : élément ou cible inconnus (`Introuvable`), cible qui n'est pas un dossier
    /// (`PasUnDossier`), l'élément lui-même ou l'un de ses descendants (`CibleInvalide`), coffre
    /// d'origine fermé (`SourceVerrouillee`, y compris pour un élément porteur rangé dans un
    /// coffre fermé), coffre d'arrivée fermé (`CibleVerrouillee`). Déjà là : `MemeEndroit`, rien
    /// n'est écrit.
    pub fn deplacer(&self, id: &str, parent: Option<&str>) -> Result<Deplacement, ErreurOperation> {
        let deplaces = self
            .magasin
            .modifier(|base| self.deplacer_dans(base, id, parent))?;
        match deplaces {
            None => Ok(Deplacement::MemeEndroit),
            Some(deplaces) => {
                self.apres_deplacement(&deplaces);
                Ok(Deplacement::Fait)
            }
        }
    }

    /// Déplace plusieurs éléments vers le même dossier **en une seule transaction** (une page
    /// et ses sous-pages, FR-056) : mêmes règles que [`Operations::deplacer`] pour chacun ; au
    /// premier refus, rien n'est écrit. `MemeEndroit` si aucun n'a bougé.
    pub fn deplacer_ensemble(
        &self,
        ids: &[String],
        parent: Option<&str>,
    ) -> Result<Deplacement, ErreurOperation> {
        let deplaces = self.magasin.modifier(|base| {
            let mut bouge = false;
            let mut convertis = Vec::new();
            for id in ids {
                if let Some(d) = self.deplacer_dans(base, id, parent)? {
                    bouge = true;
                    convertis.extend(d);
                }
            }
            Ok::<_, ErreurOperation>(bouge.then_some(convertis))
        })?;
        match deplaces {
            None => Ok(Deplacement::MemeEndroit),
            Some(deplaces) => {
                self.apres_deplacement(&deplaces);
                Ok(Deplacement::Fait)
            }
        }
    }

    /// Après un déplacement écrit : `deplaces` ont changé de coffre (ou y sont entrés).
    fn apres_deplacement(&self, deplaces: &[String]) {
        if !deplaces.is_empty() {
            // Leur contenu en cache désigne l'ancien coffre : inutile désormais.
            self.trousseau.oublier_contenu(deplaces);
            traces::effacer_ou_signaler(self.magasin, self.trousseau);
        }
    }

    /// Un déplacement dans `base` (sous le verrou) : `None` si l'élément y était déjà, sinon
    /// les éléments qui ont changé de coffre.
    fn deplacer_dans(
        &self,
        base: &mut [Item],
        id: &str,
        parent: Option<&str>,
    ) -> Result<Option<Vec<String>>, ErreurOperation> {
        let index = index_de(base, id)?;
        if parent == Some(id) {
            return Err(ErreurOperation::CibleInvalide);
        }
        if base[index].parent_id.as_deref() == parent {
            return Ok(None);
        }
        if let Some(cible) = parent {
            let dossier = &base[index_de(base, cible)?];
            if !dossier.est_dossier() {
                return Err(ErreurOperation::PasUnDossier { id: cible.to_owned() });
            }
            if descendants_dans(base, id).iter().any(|d| d.id == cible) {
                return Err(ErreurOperation::CibleInvalide);
            }
        }

        // Coffre d'origine : celui du dossier qui le contient (pour un élément sans verrou
        // propre, c'est aussi le sien) ; coffre d'arrivée : celui du dossier cible.
        let source = base[index]
            .parent_id
            .as_deref()
            .and_then(|p| coffres::porteur_de(base, p))
            .map(str::to_owned);
        let arrivee = parent
            .and_then(|p| coffres::porteur_de(base, p))
            .map(str::to_owned);
        let cle_source = match &source {
            Some(p) => Some(
                self.cle_ouverte(base, p)
                    .ok_or(ErreurOperation::SourceVerrouillee)?,
            ),
            None => None,
        };
        let cle_arrivee = match &arrivee {
            Some(p) => Some(
                self.cle_ouverte(base, p)
                    .ok_or(ErreurOperation::CibleVerrouillee)?,
            ),
            None => None,
        };

        let releve = Releve::de(base);
        // Ce qui change de coffre : l'élément et ses descendants qui suivent le même
        // porteur que lui ; rien pour un élément porteur de son propre verrou.
        let mut deplaces: Vec<String> = Vec::new();
        if base[index].lock.is_none() && source != arrivee {
            deplaces.push(id.to_owned());
            deplaces.extend(
                descendants_dans(base, id)
                    .into_iter()
                    .filter(|d| d.lock.is_none() && d.lock_owner_id == source)
                    .map(|d| d.id.clone()),
            );
        }
        let a_convertir: HashSet<&str> = deplaces.iter().map(String::as_str).collect();
        for item in base.iter_mut().filter(|i| a_convertir.contains(i.id.as_str())) {
            if item.est_note() {
                let blocs = contenu_clair(item, cle_source.as_ref())?;
                match &cle_arrivee {
                    Some(cle) => {
                        item.encrypted = Some(encoder_blocs(cle, &blocs)?);
                        item.blocks = Vec::new();
                    }
                    None => {
                        item.encrypted = None;
                        item.blocks = blocs;
                    }
                }
            }
            item.lock_owner_id = arrivee.clone();
        }
        let item = &mut base[index];
        item.parent_id = parent.map(str::to_owned);
        item.updated_at = maintenant_ms();
        let ecrits: Vec<String> = std::iter::once(id.to_owned())
            .chain(deplaces.iter().cloned())
            .collect();
        coffres::faire_respecter(&releve, base, &ecrits, self.trousseau)?;
        Ok(Some(deplaces))
    }

    // ---------------------------------------------------------------- clés

    /// Clé ouverte de `porteur` **qui ouvre bien son verrou actuel** : une clé restée d'avant un
    /// changement de mot de passe (synchronisation) compte comme un coffre fermé.
    fn cle_ouverte(&self, base: &[Item], porteur: &str) -> Option<Cle> {
        let verrou = base.iter().find(|i| i.id == porteur)?.lock.as_ref()?;
        let cle = self.trousseau.cle_de(porteur)?;
        chiffrement::verifier_cle_brute(verrou, cle.octets())
    }

    /// Clé du verrou porté par `id`, coffre ouvert exigé.
    fn cle_du_porteur(&self, base: &[Item], id: &str) -> Result<Cle, ErreurOperation> {
        let item = &base[index_de(base, id)?];
        if item.lock.is_none() {
            return Err(ErreurOperation::PasProtege);
        }
        self.cle_ouverte(base, id).ok_or(if item.est_dossier() {
            ErreurOperation::DossierVerrouille
        } else {
            ErreurOperation::Verrouille
        })
    }
}

/// Convertit tout ce que porte `porteur` (`lockOwnerId == porteur`, comme Android) : le
/// contenu de chaque note est déchiffré avec `cle`, puis rechiffré avec `nouvelle` (le renvoi
/// au porteur reste) ou laissé en clair si `nouvelle` est `None` (renvoi retiré). Rend les ids
/// convertis. Un contenu indéchiffrable fait refuser toute l'opération.
fn convertir_portes(
    base: &mut [Item],
    porteur: &str,
    cle: &Cle,
    nouvelle: Option<&Cle>,
) -> Result<Vec<String>, ErreurOperation> {
    let mut portes = Vec::new();
    for item in base
        .iter_mut()
        .filter(|i| i.lock_owner_id.as_deref() == Some(porteur))
    {
        if item.est_note() {
            let blocs = contenu_clair(item, Some(cle))?;
            match nouvelle {
                Some(nouvelle) => {
                    item.encrypted = Some(encoder_blocs(nouvelle, &blocs)?);
                    item.blocks = Vec::new();
                }
                None => {
                    item.encrypted = None;
                    item.blocks = blocs;
                }
            }
        }
        if nouvelle.is_none() {
            item.lock_owner_id = None;
        }
        portes.push(item.id.clone());
    }
    Ok(portes)
}

/// Contenu en clair d'une note : ses blocs, ou sa charge déchiffrée avec `cle`.
fn contenu_clair(item: &Item, cle: Option<&Cle>) -> Result<Vec<Block>, ErreurOperation> {
    let Some(charge) = item.encrypted.as_deref() else {
        return Ok(item.blocks.clone());
    };
    if !item.blocks.is_empty() {
        return Err(incoherent(item, Incoherence::ClairEtChiffre));
    }
    cle.and_then(|cle| decoder(cle, charge))
        .ok_or_else(|| incoherent(item, Incoherence::Indechiffrable))
}

fn decoder(cle: &Cle, charge: &str) -> Option<Vec<Block>> {
    let json = Zeroizing::new(chiffrement::dechiffrer_texte(cle, charge).ok()?);
    serde_json::from_str(&json).ok()
}

fn incoherent(item: &Item, raison: Incoherence) -> ErreurOperation {
    ErreurOperation::Coffre(ErreurCoffre::CoffreIncoherent {
        element: item.id.clone(),
        raison,
    })
}
