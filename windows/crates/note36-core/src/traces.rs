//! Restes en clair d'une note protégée après coup, ou supprimée pour de bon.
//!
//! Protéger une note chiffre son contenu dans `36note.json`, mais son ancien texte se lisait
//! encore, sans mot de passe, ailleurs dans le dossier des données : lignes du journal de l'IA
//! d'avant la protection, copie de secours, base du dernier accord d'une source de
//! synchronisation. [`effacer`] les retire. À appeler **après** la transaction qui protège, hors
//! du verrou.
//!
//! La corbeille garde aussi, depuis D-066, d'anciennes versions de notes toujours là : celles-ci ne
//! sont pas retirées mais chiffrées à leur tour ([`proteger_corbeille`]).
//!
//! Le nettoyage regarde toutes les notes protégées, pas seulement celles qui viennent de l'être :
//! ce qu'un fichier tenu par un autre programme a empêché d'effacer l'est la fois suivante.

#[cfg(test)]
mod tests;

use std::collections::HashSet;
use std::fs;

use crate::corbeille::{Corbeille, Entree};
use crate::journal_ia::JournalIa;
use crate::magasin::{ErreurMagasin, Magasin};
use crate::modele::{Item, nouvel_id};
use crate::trousseau::Trousseau;

/// Retire le texte en clair des notes aujourd'hui protégées : du journal de l'IA et de ses
/// archives, de la copie de secours (remplacée par l'état protégé) et des bases de synchronisation
/// (`sync/<source>/base/<id>.json` ; la synchronisation suivante se passe d'ancêtre commun).
///
/// ⚠️ Pas depuis une transaction en cours (pas de réentrance du verrou).
pub fn effacer(magasin: &Magasin, trousseau: &Trousseau) -> Result<(), ErreurMagasin> {
    let proteges: HashSet<String> = magasin
        .lire()?
        .iter()
        .filter(|i| i.est_note() && i.encrypted.is_some())
        .map(|i| i.id.clone())
        .collect();
    if proteges.is_empty() {
        return Ok(());
    }
    JournalIa::new(magasin).oublier_proteges(&proteges)?;
    proteger_corbeille(magasin, trousseau)?;
    let en_clair = |item: &Item| proteges.contains(&item.id) && !item.blocks.is_empty();
    magasin.rafraichir_secours_si(&en_clair)?;

    let _garde = magasin.verrouiller()?;
    let sync = magasin.emplacement().sync();
    for source in fs::read_dir(&sync).into_iter().flatten().flatten() {
        for id in &proteges {
            let base = source.path().join("base").join(format!("{id}.json"));
            let lue = fs::read(&base)
                .ok()
                .and_then(|octets| serde_json::from_slice::<Item>(&octets).ok());
            if lue.is_some_and(|item| en_clair(&item)) {
                fs::remove_file(&base).map_err(|e| ErreurMagasin::io("effacer", &base, e))?;
            }
        }
    }
    Ok(())
}

/// Chiffre dans la corbeille les versions écartées en clair d'une note aujourd'hui protégée, avec la
/// clé de son dossier. Dossier fermé : elles attendent, à refaire à son ouverture.
///
/// Une note supprimée avec son dossier, puis revenue, a sa propre entrée : le dossier de l'entrée n'a
/// pas ce mot de passe, elle n'y serait plus lisible.
pub fn proteger_corbeille(magasin: &Magasin, trousseau: &Trousseau) -> Result<(), ErreurMagasin> {
    let base = magasin.lire()?;
    let chiffree = |ancienne: &Item| -> Option<Item> {
        let note = (base.iter()).find(|i| i.id == ancienne.id && i.encrypted.is_some())?;
        let en_clair = ancienne.encrypted.is_none() && !ancienne.blocks.is_empty();
        en_clair.then(|| trousseau.proteger_comme(note, ancienne))?
    };
    let corbeille = magasin.lire_fichier::<Corbeille>()?.valeur;
    if (corbeille.entrees.iter().flat_map(|e| &e.items)).all(|i| chiffree(i).is_none()) {
        return Ok(());
    }
    let verrou = |item: &Item| {
        let porteur = item.lock_owner_id.as_ref().filter(|p| **p != item.id)?;
        base.iter().find(|i| &i.id == porteur)?.lock.clone()
    };
    magasin.modifier_fichier(|corbeille: &mut Corbeille| {
        let mut sorties = Vec::new();
        for entree in &mut corbeille.entrees {
            if let [seule] = entree.items.as_mut_slice() {
                if let Some(item) = chiffree(seule) {
                    entree.verrou_porteur = verrou(&item);
                    *seule = item;
                }
                continue;
            }
            for item in std::mem::take(&mut entree.items) {
                match chiffree(&item) {
                    Some(item) => sorties.push(Entree {
                        id_entree: nouvel_id(),
                        racine: item.id.clone(),
                        parent_id_origine: item.parent_id.clone(),
                        verrou_porteur: verrou(&item),
                        items: vec![item],
                        restauration: None,
                        ..entree.clone()
                    }),
                    None => entree.items.push(item),
                }
            }
        }
        corbeille.entrees.extend(sorties);
        Ok::<_, ErreurMagasin>(())
    })?;
    Ok(())
}

/// [`effacer`] à la suite d'une protection déjà écrite : un échec ne la remet pas en cause (la
/// note **est** protégée), il est signalé et le nettoyage reprendra à la protection suivante.
pub fn effacer_ou_signaler(magasin: &Magasin, trousseau: &Trousseau) {
    if let Err(erreur) = effacer(magasin, trousseau) {
        signaler(&erreur);
    }
}

/// Retire du journal de l'IA le contenu d'éléments supprimés définitivement.
pub(crate) fn oublier_supprimes(magasin: &Magasin, ids: &HashSet<String>) {
    if let Err(erreur) = JournalIa::new(magasin).oublier_contenus(ids) {
        signaler(&erreur);
    }
}

fn signaler(erreur: &ErreurMagasin) {
    eprintln!("36note : un ancien texte n'a pas pu être effacé : {erreur}");
}
