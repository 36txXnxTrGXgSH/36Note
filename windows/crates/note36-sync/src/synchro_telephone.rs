//! Synchronisation avec le téléphone (FR-083) : le pont de 36Note Android vu comme un
//! [`Distant`] du moteur commun ([`crate::synchro`]).
//!
//! - **État** : `GET /api/sync/etat` donne les empreintes, les avis de suppression, et (D-032) le
//!   nombre d'éléments et l'empreinte de la liste ; un identifiant en double rend la liste
//!   incomplète.
//! - **Lecture** : `POST /api/sync/lire` pour les seuls éléments à copier ou à comparer ; une
//!   note protégée arrive **chiffrée** (le téléphone ne déchiffre jamais pour la synchro).
//! - **Envoi** : `POST /api/sync/appliquer`, découpé sous les **deux** plafonds du pont (D-037) :
//!   au plus [`PAQUET_MAX`] entrées par liste (écritures, suppressions, images) et un corps d'au
//!   plus [`CORPS_MAX`] octets (marge sous les 32 Mio du pont), images comprises. Un élément qui
//!   dépasse seul le plafond (photo énorme) est refusé **pour lui seul**, avec la raison ; le
//!   reste part. Les suppressions partent par sous-arbres entiers, les enfants avant leur
//!   dossier ([`Envoi::parents`]). Un dossier dont le mot de passe change part avec tout ce qu'il
//!   protège dans une seule requête ([`Envoi::groupes`]) : le téléphone refuse l'un sans l'autre.
//!   Trop gros pour une requête, il est refusé en entier et rien n'en part. Un statut autre que 200 pour un élément (409 : modifié sur le
//!   téléphone entre-temps) est un refus : nouvelle analyse proposée, registre inchangé. Un
//!   élément trop volumineux, lui, n'est pas parti ([`Retour::non_envoyes`]) : l'accord des
//!   autres est enregistré (FR-112).
//! - **Appareil** : l'identifiant du téléphone (`appareil` de l'état) est rendu au moteur, qui
//!   l'inscrit dans le registre et ignore un registre d'un autre appareil (D-037).
//! - Aucune conclusion particulière : les avis de suppression du PC n'ont pas à être publiés, le
//!   téléphone voit l'élément disparaître par la suppression envoyée.

#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, BTreeSet};

use note36_core::magasin::Magasin;
use note36_core::modele::Item;
use note36_core::trousseau::Trousseau;

use crate::pont::{ClientPont, DemandeSync, EcritureSync, SuppressionSync};
use crate::registre;
use crate::synchro::{
    self, Analyse, Distant, Envoi, ErreurSynchro, EtatDistant, ListeDeclaree, Rapport, Resultat, Retour,
};

/// Entrées par liste et par requête `/api/sync/appliquer` (borne du pont, `SyncApi.LISTE_MAX`).
pub const PAQUET_MAX: usize = 500;

/// Corps d'une requête `/api/sync/appliquer` : 24 Mio, marge sous les 32 Mio du pont
/// (`HttpServer.CORPS_MAX_SYNC`), D-037.
pub const CORPS_MAX: usize = 24 * 1024 * 1024;

/// Place réservée à l'enveloppe JSON d'une requête (clés, crochets).
const ENVELOPPE: usize = 256;

/// Le téléphone, côté « distant » du moteur.
pub struct DistantTelephone<'a> {
    client: &'a ClientPont,
    /// Identifiant du téléphone, lu dans `/api/sync/etat` (D-037).
    pub appareil: Option<String>,
    /// Entrées par liste et par requête ([`PAQUET_MAX`] ; réglable pour les tests).
    pub entrees_max: usize,
    /// Octets par requête ([`CORPS_MAX`] ; réglable pour les tests).
    pub corps_max: usize,
}

impl<'a> DistantTelephone<'a> {
    pub fn new(client: &'a ClientPont) -> Self {
        Self {
            client,
            appareil: None,
            entrees_max: PAQUET_MAX,
            corps_max: CORPS_MAX,
        }
    }
}

impl DistantTelephone<'_> {
    /// Sans les groupes dont un élément a changé sur le téléphone depuis l'analyse (la revue a pu
    /// durer) : il refuserait celui-là seul, et garderait les notes du dossier sans leur nouveau
    /// verrou, ou l'inverse.
    fn encore_attendus(&self, mut groupes: Vec<Part>, retour: &mut Retour) -> Resultat<Vec<Part>> {
        if groupes.is_empty() {
            return Ok(groupes);
        }
        let etat = self.client.etat_sync()?;
        let actuelles: BTreeMap<&str, &str> = (etat.elements.iter())
            .map(|e| (e.id.as_str(), e.empreinte.as_str()))
            .collect();
        groupes.retain(|groupe| {
            let attendus = || {
                let ecrits = (groupe.ecrire.iter()).map(|e| (&e.item.id, e.empreinte_attendue.as_deref()));
                let supprimes =
                    (groupe.supprimer.iter()).map(|s| (&s.id, Some(s.empreinte_attendue.as_str())));
                ecrits.chain(supprimes)
            };
            let change = attendus().any(|(id, attendue)| actuelles.get(id.as_str()).copied() != attendue);
            if change {
                let raison = "Un élément de ce dossier protégé vient de changer sur le téléphone";
                (retour.refuses).extend(attendus().map(|(id, _)| (id.clone(), raison.to_owned())));
            }
            !change
        });
        Ok(groupes)
    }
}

/// Une part d'envoi indivisible : une écriture avec ses images, un sous-arbre de suppressions, ou
/// un dossier dont le verrou change avec tout ce qu'il protège.
#[derive(Default)]
struct Part {
    ecrire: Vec<EcritureSync>,
    supprimer: Vec<SuppressionSync>,
    images: BTreeMap<String, String>,
    octets: usize,
}

impl Part {
    fn ecriture(envoi: &Envoi, item: &Item, attendue: Option<&String>) -> Self {
        let ecriture = EcritureSync {
            item: item.clone(),
            empreinte_attendue: attendue.cloned(),
        };
        let mut part = Part {
            octets: taille(&ecriture),
            ecrire: vec![ecriture],
            ..Part::default()
        };
        for image in synchro::images_de(item) {
            if let Some(contenu) = envoi.images.get(&image) {
                part.octets += image.len() + contenu.len() + 6;
                part.images.insert(image, contenu.clone());
            }
        }
        part
    }

    fn suppressions(liste: &[Suppression]) -> Self {
        let supprimer: Vec<SuppressionSync> = liste
            .iter()
            .map(|(id, attendue)| SuppressionSync {
                id: id.clone(),
                empreinte_attendue: attendue.clone(),
            })
            .collect();
        Part {
            octets: taille(&supprimer),
            supprimer,
            ..Part::default()
        }
    }

    fn joindre(&mut self, autre: Part) {
        self.octets += autre.octets;
        self.ecrire.extend(autre.ecrire);
        self.supprimer.extend(autre.supprimer);
        self.images.extend(autre.images);
    }

    /// Tient-elle, seule, dans une requête ?
    fn tient(&self, entrees_max: usize, corps_max: usize) -> bool {
        self.octets + ENVELOPPE <= corps_max
            && self.ecrire.len() <= entrees_max
            && self.supprimer.len() <= entrees_max
            && self.images.len() <= entrees_max
    }
}

/// Taille JSON d'une valeur (borne haute utile du corps).
fn taille<T: serde::Serialize>(valeur: &T) -> usize {
    serde_json::to_vec(valeur).map_or(usize::MAX / 4, |o| o.len()) + 1
}

/// Suppression à envoyer : identifiant et empreinte attendue.
type Suppression = (String, String);

/// Suppressions groupées par sous-arbre (racine de chaque groupe : son parent n'est pas
/// supprimé), chaque groupe ordonné des enfants vers le dossier.
fn sous_arbres(envoi: &Envoi) -> Vec<Vec<Suppression>> {
    let supprimes: BTreeSet<&str> = envoi.supprimer.iter().map(|(id, _)| id.as_str()).collect();
    let parent = |id: &str| -> Option<&str> {
        envoi
            .parents
            .get(id)
            .and_then(|p| p.as_deref())
            .filter(|p| supprimes.contains(p))
    };
    // Racine et profondeur dans l'ensemble supprimé (bornées contre une boucle).
    let racine_et_profondeur = |id: &str| {
        let (mut courant, mut profondeur) = (id, 0usize);
        while let Some(p) = parent(courant) {
            courant = p;
            profondeur += 1;
            if profondeur > supprimes.len() {
                break;
            }
        }
        (courant.to_owned(), profondeur)
    };
    let mut groupes: BTreeMap<String, Vec<(usize, Suppression)>> = BTreeMap::new();
    for entree in &envoi.supprimer {
        let (racine, profondeur) = racine_et_profondeur(&entree.0);
        groupes
            .entry(racine)
            .or_default()
            .push((profondeur, entree.clone()));
    }
    groupes
        .into_values()
        .map(|mut groupe| {
            groupe.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.0.cmp(&b.1.0)));
            groupe.into_iter().map(|(_, e)| e).collect()
        })
        .collect()
}

impl Distant for DistantTelephone<'_> {
    fn etat(&mut self) -> Resultat<EtatDistant> {
        let etat = self.client.etat_sync()?;
        self.appareil = Some(etat.appareil.clone()).filter(|a| !a.is_empty());
        let mut empreintes = std::collections::BTreeMap::new();
        for element in &etat.elements {
            if empreintes
                .insert(element.id.clone(), element.empreinte.clone())
                .is_some()
            {
                return Err(ErreurSynchro::ListeIncomplete(format!(
                    "identifiant {} en double",
                    element.id
                )));
            }
        }
        let liste = match (etat.nombre, etat.empreinte_liste) {
            (Some(nombre), Some(empreinte)) => Some(ListeDeclaree { nombre, empreinte }),
            _ => None,
        };
        Ok(EtatDistant {
            empreintes,
            avis: etat.suppressions.into_iter().map(|a| a.id).collect(),
            liste,
            appareil: self.appareil.clone(),
            ..EtatDistant::default()
        })
    }

    fn lire(&mut self, ids: &[String]) -> Resultat<Vec<Item>> {
        Ok(self.client.lire_sync(ids)?.elements)
    }

    fn lire_image(&mut self, id: &str) -> Resultat<Option<String>> {
        Ok(self.client.image_sync(id)?)
    }

    fn sous_dossiers_exiges(&self) -> bool {
        true
    }

    fn appliquer(&mut self, envoi: &Envoi) -> Resultat<Retour> {
        let mut retour = Retour::default();
        let mut parts: Vec<Part> = Vec::new();
        let mut groupes: Vec<Part> = envoi.groupes.iter().map(|_| Part::default()).collect();
        let groupe_de = |id: &str| envoi.groupes.iter().position(|g| g.contains(id));
        for (item, attendue) in &envoi.ecrire {
            let part = Part::ecriture(envoi, item, attendue.as_ref());
            if let Some(groupe) = groupe_de(&item.id).and_then(|rang| groupes.get_mut(rang)) {
                groupe.joindre(part);
                continue;
            }
            if !part.tient(self.entrees_max, self.corps_max) {
                retour.refuses.insert(
                    item.id.clone(),
                    format!(
                        "trop volumineux pour le pont ({} Mio avec ses images, au plus {} Mio par envoi) : \
                         réduisez ou retirez ses images",
                        part.octets.div_ceil(1024 * 1024),
                        self.corps_max / (1024 * 1024)
                    ),
                );
                retour.non_envoyes.insert(item.id.clone());
                continue;
            }
            parts.push(part);
        }
        // Après les groupes : un dossier supprimé a pu y perdre ce qu'il contenait.
        let mut suppressions: Vec<Part> = Vec::new();
        for arbre in sous_arbres(envoi) {
            let rang = arbre.iter().find_map(|(id, _)| groupe_de(id));
            if let Some(groupe) = rang.and_then(|rang| groupes.get_mut(rang)) {
                groupe.joindre(Part::suppressions(&arbre));
                continue;
            }
            // Un sous-arbre plus grand qu'une requête est coupé, les enfants partant d'abord.
            for tranche in arbre.chunks(self.entrees_max.max(1)) {
                suppressions.push(Part::suppressions(tranche));
            }
        }
        for groupe in self.encore_attendus(groupes, &mut retour)? {
            if groupe.tient(self.entrees_max, self.corps_max) {
                parts.push(groupe);
                continue;
            }
            let ids = groupe.ecrire.iter().map(|e| &e.item.id);
            for id in ids.chain(groupe.supprimer.iter().map(|s| &s.id)) {
                retour.refuses.insert(
                    id.clone(),
                    format!(
                        "dossier dont le mot de passe a changé : tout ce qu'il protège doit partir \
                         ensemble, et c'est trop pour un seul envoi ({} éléments, {} Mio avec les \
                         images ; au plus {} et {} Mio) : répartissez ses notes dans plusieurs dossiers",
                        groupe.ecrire.len() + groupe.supprimer.len(),
                        groupe.octets.div_ceil(1024 * 1024),
                        self.entrees_max,
                        self.corps_max / (1024 * 1024)
                    ),
                );
                retour.non_envoyes.insert(id.clone());
            }
        }

        parts.extend(suppressions);

        // Paquets remplis dans l'ordre sous les deux plafonds.
        let mut paquets: Vec<DemandeSync> = Vec::new();
        let mut courant = DemandeSync::default();
        let mut octets = ENVELOPPE;
        for part in parts {
            let nouvelles: usize = part
                .images
                .iter()
                .filter(|(id, _)| !courant.images.contains_key(*id))
                .count();
            let deborde = courant.ecrire.len() + part.ecrire.len() > self.entrees_max
                || courant.supprimer.len() + part.supprimer.len() > self.entrees_max
                || courant.images.len() + nouvelles > self.entrees_max
                || octets + part.octets > self.corps_max;
            let vide = courant.ecrire.is_empty() && courant.supprimer.is_empty();
            if deborde && !vide {
                paquets.push(std::mem::take(&mut courant));
                octets = ENVELOPPE;
            }
            octets += part.octets;
            courant.ecrire.extend(part.ecrire);
            courant.supprimer.extend(part.supprimer);
            courant.images.extend(part.images);
        }
        if !courant.ecrire.is_empty() || !courant.supprimer.is_empty() {
            paquets.push(courant);
        }

        for demande in &paquets {
            let reponse = self.client.appliquer_sync(demande)?;
            // 400 : c'est l'élément lui-même que le téléphone n'accepte pas (titre trop long…).
            // Rien n'a changé là-bas : l'accord des autres éléments reste bon.
            let inacceptables = reponse.ecrits.iter().filter(|r| r.statut == 400);
            retour.non_envoyes.extend(inacceptables.map(|r| r.id.clone()));
            for resultat in reponse
                .ecrits
                .iter()
                .chain(&reponse.supprimes)
                .chain(&reponse.images)
            {
                if resultat.statut != 200 {
                    let raison = resultat
                        .erreur
                        .clone()
                        .unwrap_or_else(|| format!("refusé par le téléphone ({})", resultat.statut));
                    retour.refuses.insert(resultat.id.clone(), raison);
                }
            }
        }
        Ok(retour)
    }
}

/// Synchronise le PC avec le téléphone de la source `source` (copies automatiques selon
/// `copier_sans_demander` ; conflits et suppressions massives laissés à trancher).
pub fn synchroniser_telephone(
    magasin: &Magasin,
    trousseau: &Trousseau,
    source: &str,
    client: &ClientPont,
    copier_sans_demander: bool,
    maintenant: i64,
) -> Resultat<(Analyse, Rapport)> {
    // La source doit exister : une erreur claire plutôt qu'un registre orphelin.
    if !registre::lire_sources(magasin)?.iter().any(|s| s.id == source) {
        return Err(registre::ErreurRegistre::SourceInconnue(source.to_owned()).into());
    }
    let mut distant = DistantTelephone::new(client);
    synchro::synchroniser(
        magasin,
        trousseau,
        source,
        &mut distant,
        copier_sans_demander,
        maintenant,
    )
}
