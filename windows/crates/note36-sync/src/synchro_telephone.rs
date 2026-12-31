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
//!   plus [`CORPS_MAX`] octets (marge sous les 32 Mio du pont), images comprises. Un élément
//!   que ses photos font dépasser part en plusieurs requêtes, répété avec chacune
//!   ([`Part::alleger`]) ; trop lourd même ainsi, il est refusé **pour lui seul**, avec la raison ;
//!   le reste part. Les suppressions partent par sous-arbres entiers, les enfants avant leur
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

use note36_core::empreinte::empreinte;
use note36_core::magasin::Magasin;
use note36_core::modele::Item;
use note36_core::trousseau::Trousseau;

use crate::groupes::meme_verrou;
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
    /// Joint à `demande` les dossiers protégés de ses notes chiffrées, comme pour les récrire à
    /// l'identique : le téléphone n'en fait rien. Si leur mot de passe vient d'y changer, il les refuse, et
    /// refuse avec eux ces notes, qu'il ne pourrait plus ouvrir (1.28). Rend leurs identifiants : leur propre
    /// refus ne dit rien de plus.
    fn joindre_temoins(&self, demande: &mut DemandeSync, envoi: &Envoi) -> BTreeSet<String> {
        let porteurs: BTreeSet<&str> = (demande.ecrire.iter())
            .filter_map(|e| synchro::porteur(&e.item))
            .collect();
        let joints: Vec<EcritureSync> = (envoi.temoins.iter())
            .map(|(temoin, _)| temoin)
            .filter(|t| porteurs.contains(t.id.as_str()))
            .filter(|t| demande.ecrire.iter().all(|e| e.item.id != t.id))
            .take(self.entrees_max.saturating_sub(demande.ecrire.len()))
            .map(|t| EcritureSync {
                item: t.clone(),
                // Jamais celle du téléphone : il l'écrirait.
                empreinte_attendue: Some(empreinte(t)),
            })
            .collect();
        let ids = joints.iter().map(|e| e.item.id.clone()).collect();
        demande.ecrire.extend(joints);
        ids
    }

    /// Sans les groupes dont un élément a changé sur le téléphone depuis l'analyse (la revue a pu
    /// durer) : il refuserait celui-là seul, et garderait les notes du dossier sans leur nouveau
    /// verrou, ou l'inverse. Rend aussi les dossiers témoins dont le mot de passe y a changé : un téléphone
    /// d'avant la 1.28 accepterait quand même leurs notes.
    fn encore_attendus(
        &self,
        mut groupes: Vec<Part>,
        envoi: &Envoi,
        retour: &mut Retour,
    ) -> Resultat<(Vec<Part>, BTreeSet<String>)> {
        if groupes.is_empty() && envoi.temoins.is_empty() {
            return Ok((groupes, BTreeSet::new()));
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
        // Changé n'est pas forcément rouvert avec un autre mot de passe : le dossier a pu être renommé,
        // là-bas ou par le choix précédent de la même synchro.
        let mut changes: BTreeSet<String> = (envoi.temoins.iter())
            .filter(|(t, attendue)| actuelles.get(t.id.as_str()).copied() != attendue.as_deref())
            .map(|(t, _)| t.id.clone())
            .collect();
        if !changes.is_empty() {
            let relus = self
                .client
                .lire_sync(&changes.iter().cloned().collect::<Vec<_>>())?
                .elements;
            changes.retain(|id| {
                let ici = envoi.temoins.iter().find(|(t, _)| &t.id == id);
                let la_bas = relus.iter().find(|i| &i.id == id);
                let verrou = |item: Option<&Item>| item.and_then(|i| i.lock.clone());
                !meme_verrou(verrou(ici.map(|(t, _)| t)).as_ref(), verrou(la_bas).as_ref())
            });
        }
        Ok((groupes, changes))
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
                part.octets += poids(&image, contenu);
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

    /// Rend ce qui tient dans une requête, puis les images de trop en d'autres parts, à envoyer
    /// après : chacune répète l'élément qui les cite (« déjà dans cet état » pour le téléphone, qui
    /// n'accepte une image qu'avec lui). `None` : ne tient pas, même ainsi.
    fn alleger(mut self, entrees_max: usize, corps_max: usize) -> Option<(Self, Vec<Part>)> {
        if self.tient(entrees_max, corps_max) {
            return Some((self, Vec::new()));
        }
        let images = std::mem::take(&mut self.images);
        self.octets -= images.iter().map(|(id, c)| poids(id, c)).sum::<usize>();
        let mut suites: Vec<Part> = Vec::new();
        for (id, contenu) in images {
            let octets = poids(&id, &contenu);
            let accueille = |part: &Part| {
                part.octets + octets + ENVELOPPE <= corps_max && part.images.len() < entrees_max
            };
            let porteur = (self.ecrire.iter()).find(|e| synchro::images_de(&e.item).contains(&id))?;
            let suite = |s: &&mut Part| s.ecrire[0].item.id == porteur.item.id && accueille(s);
            let part = if accueille(&self) {
                &mut self
            } else if suites.last_mut().as_ref().is_some_and(suite) {
                suites.last_mut()?
            } else {
                let deja = empreinte(&porteur.item);
                suites.push(Part::ecriture(&Envoi::default(), &porteur.item, Some(&deja)));
                suites.last_mut()?
            };
            part.octets += octets;
            part.images.insert(id, contenu);
        }
        let tiennent = |part: &Part| part.tient(entrees_max, corps_max);
        (tiennent(&self) && suites.iter().all(tiennent)).then_some((self, suites))
    }

    /// Tient-elle, seule, dans une requête ?
    fn tient(&self, entrees_max: usize, corps_max: usize) -> bool {
        self.octets + ENVELOPPE <= corps_max
            && self.ecrire.len() <= entrees_max
            && self.supprimer.len() <= entrees_max
            && self.images.len() <= entrees_max
    }
}

/// Octets d'une image dans le corps d'une requête.
fn poids(id: &str, contenu: &str) -> usize {
    id.len() + contenu.len() + 6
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

/// Refus de la règle des dossiers protégés du téléphone : écrits pour un développeur, avec des
/// identifiants.
const REGLE_DES_DOSSIERS: [&str; 3] = [
    "hors de tout dossier protégé",
    "Protection incohérente",
    "Verrou retiré ou changé",
];
const PROTECTION_DIFFERENTE: &str = "Son dossier n'est pas encore protégé de la même façon sur le téléphone : \
     synchronisez à nouveau pour savoir quoi faire";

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
            images_absentes: etat.images_absentes.map(|i| i.into_iter().collect()),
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
        let mut suites: Vec<Part> = Vec::new();
        let mut groupes: Vec<Part> = envoi.groupes.iter().map(|_| Part::default()).collect();
        let groupe_de = |id: &str| envoi.groupes.iter().position(|g| g.contains(id));
        for (item, attendue) in &envoi.ecrire {
            let part = Part::ecriture(envoi, item, attendue.as_ref());
            if let Some(groupe) = groupe_de(&item.id).and_then(|rang| groupes.get_mut(rang)) {
                groupe.joindre(part);
                continue;
            }
            let octets = part.octets;
            let Some((part, reste)) = part.alleger(self.entrees_max, self.corps_max) else {
                retour.refuses.insert(
                    item.id.clone(),
                    format!(
                        "trop volumineux pour le pont ({} Mio avec ses images, au plus {} Mio par envoi) : \
                         réduisez ou retirez ses images",
                        octets.div_ceil(1024 * 1024),
                        self.corps_max / (1024 * 1024)
                    ),
                );
                retour.non_envoyes.insert(item.id.clone());
                continue;
            };
            parts.push(part);
            suites.extend(reste);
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
        let (groupes, changes) = self.encore_attendus(groupes, envoi, &mut retour)?;
        parts.retain(|part| {
            let porteur = part.ecrire.first().and_then(|e| synchro::porteur(&e.item));
            let trop_tard = porteur.is_some_and(|p| changes.contains(p));
            if trop_tard {
                let raison = "Son dossier protégé vient de changer sur le téléphone";
                let ids = part.ecrire.iter().map(|e| e.item.id.clone());
                retour.refuses.extend(ids.map(|id| (id, raison.to_owned())));
            }
            !trop_tard
        });
        for groupe in groupes {
            let octets = groupe.octets;
            let ids: Vec<String> = (groupe.ecrire.iter().map(|e| &e.item.id))
                .chain(groupe.supprimer.iter().map(|s| &s.id))
                .cloned()
                .collect();
            if let Some((groupe, reste)) = groupe.alleger(self.entrees_max, self.corps_max) {
                parts.push(groupe);
                suites.extend(reste);
                continue;
            }
            for id in &ids {
                retour.refuses.insert(
                    id.clone(),
                    format!(
                        "dossier dont le mot de passe a changé : tout ce qu'il protège doit partir \
                         ensemble, et c'est trop pour un seul envoi ({} éléments, {} Mio avec les \
                         images ; au plus {} et {} Mio) : répartissez ses notes dans plusieurs dossiers",
                        ids.len(),
                        octets.div_ceil(1024 * 1024),
                        self.entrees_max,
                        self.corps_max / (1024 * 1024)
                    ),
                );
                retour.non_envoyes.insert(id.clone());
            }
        }

        parts.extend(suppressions);

        // Paquets remplis dans l'ordre sous les deux plafonds, témoins compris.
        let mut paquets: Vec<DemandeSync> = Vec::new();
        let mut courant = DemandeSync::default();
        let mut porteurs: BTreeSet<String> = BTreeSet::new();
        let mut octets = ENVELOPPE;
        for part in parts {
            porteurs
                .extend((part.ecrire.iter()).filter_map(|e| synchro::porteur(&e.item).map(str::to_owned)));
            let nouvelles: usize = part
                .images
                .iter()
                .filter(|(id, _)| !courant.images.contains_key(*id))
                .count();
            let deborde = courant.ecrire.len() + part.ecrire.len() + porteurs.len() > self.entrees_max
                || courant.supprimer.len() + part.supprimer.len() > self.entrees_max
                || courant.images.len() + nouvelles > self.entrees_max
                || octets + part.octets > self.corps_max;
            let vide = courant.ecrire.is_empty() && courant.supprimer.is_empty();
            if deborde && !vide {
                paquets.push(std::mem::take(&mut courant));
                porteurs = (part.ecrire.iter())
                    .filter_map(|e| synchro::porteur(&e.item).map(str::to_owned))
                    .collect();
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

        paquets.extend(suites.into_iter().map(|suite| DemandeSync {
            ecrire: suite.ecrire,
            images: suite.images,
            ..DemandeSync::default()
        }));
        for mut demande in paquets {
            // Élément refusé avec ses premières images : les suivantes n'ont plus lieu d'être.
            if matches!(&demande.ecrire[..], [seul] if retour.refuses.contains_key(&seul.item.id)) {
                continue;
            }
            let temoins = self.joindre_temoins(&mut demande, envoi);
            let mut reponse = self.client.appliquer_sync(&demande)?;
            reponse.ecrits.retain(|r| !temoins.contains(&r.id));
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
                    let raison = match &resultat.erreur {
                        Some(erreur) if REGLE_DES_DOSSIERS.iter().any(|r| erreur.contains(r)) => {
                            PROTECTION_DIFFERENTE.to_owned()
                        }
                        Some(erreur) => erreur.clone(),
                        None => format!("refusé par le téléphone ({})", resultat.statut),
                    };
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
