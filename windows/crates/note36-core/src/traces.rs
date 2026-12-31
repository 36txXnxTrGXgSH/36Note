//! Restes en clair d'une note protégée après coup, ou supprimée pour de bon.
//!
//! Protéger une note chiffre son contenu dans `36note.json`, mais son ancien texte se lisait
//! encore, sans mot de passe, ailleurs dans le dossier des données : lignes du journal de l'IA
//! d'avant la protection, copie de secours, base du dernier accord d'une source de
//! synchronisation. [`effacer`] les retire. À appeler **après** la transaction qui protège, hors
//! du verrou.
//!
//! Le nettoyage regarde toutes les notes protégées, pas seulement celles qui viennent de l'être :
//! ce qu'un fichier tenu par un autre programme a empêché d'effacer l'est la fois suivante.

#[cfg(test)]
mod tests;

use std::collections::HashSet;
use std::fs;

use crate::journal_ia::JournalIa;
use crate::magasin::{ErreurMagasin, Magasin};
use crate::modele::Item;

/// Retire le texte en clair des notes aujourd'hui protégées : du journal de l'IA et de ses
/// archives, de la copie de secours (remplacée par l'état protégé) et des bases de synchronisation
/// (`sync/<source>/base/<id>.json` ; la synchronisation suivante se passe d'ancêtre commun).
///
/// ⚠️ Pas depuis une transaction en cours (pas de réentrance du verrou).
pub fn effacer(magasin: &Magasin) -> Result<(), ErreurMagasin> {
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

/// [`effacer`] à la suite d'une protection déjà écrite : un échec ne la remet pas en cause (la
/// note **est** protégée), il est signalé et le nettoyage reprendra à la protection suivante.
pub fn effacer_ou_signaler(magasin: &Magasin) {
    if let Err(erreur) = effacer(magasin) {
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
