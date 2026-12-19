//! Coffres (notes et dossiers protégés) côté interface, communs aux deux modes (D-042).
//!
//! - **Un seul trousseau par processus** ([`Trousseau`] dans un `Arc`), créé par l'application
//!   et donné au mode rapide comme à la vue complète : un coffre ouvert dans un mode l'est dans
//!   l'autre, et « Verrouiller tout » les referme pour les deux.
//! - [`fenetre`] : poser, changer, retirer un mot de passe (FR-066).
//! - [`deverrouillage`] : déverrouiller pour la session (FR-043).
//! - Reverrouillage après `config.reverrouillageMinutes` sans activité ([`reverrouillage_du`],
//!   [`reste_avant_reverrouillage`]) ; chaque mode envoie la fermeture à **son** fil d'écriture,
//!   après ses écritures en attente (`Demande::Verrouiller`), jamais de texte perdu.

pub mod deverrouillage;
pub mod fenetre;

use std::sync::Arc;
use std::time::{Duration, Instant};

use note36_core::trousseau::Trousseau;

/// Le trousseau de la session : un seul par processus, partagé par les deux modes.
pub fn nouveau_trousseau() -> Arc<Trousseau> {
    Arc::new(Trousseau::nouveau())
}

/// Délai d'inactivité réglé (`None` : jamais).
fn delai(minutes: u32) -> Option<Duration> {
    (minutes > 0).then(|| Duration::from_secs(u64::from(minutes) * 60))
}

/// Faut-il tout reverrouiller pour inactivité ? (`minutes` = 0 : jamais ; rien d'ouvert : non)
pub fn reverrouillage_du(
    minutes: u32,
    derniere_activite: Instant,
    maintenant: Instant,
    trousseau: &Trousseau,
) -> bool {
    delai(minutes).is_some_and(|d| {
        !trousseau.ids_ouverts().is_empty() && maintenant.saturating_duration_since(derniere_activite) >= d
    })
}

/// Temps restant avant le reverrouillage pour inactivité (rien d'ouvert ou jamais : `None`).
pub fn reste_avant_reverrouillage(
    minutes: u32,
    derniere_activite: Instant,
    maintenant: Instant,
    trousseau: &Trousseau,
) -> Option<Duration> {
    let d = delai(minutes)?;
    if trousseau.ids_ouverts().is_empty() {
        return None;
    }
    Some(d.saturating_sub(maintenant.saturating_duration_since(derniere_activite)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reverrouillage_selon_le_reglage() {
        let t = Trousseau::nouveau();
        let debut = Instant::now();
        let apres = debut + Duration::from_secs(61);
        // Rien d'ouvert : jamais dû.
        assert!(!reverrouillage_du(1, debut, apres, &t));
        assert_eq!(reste_avant_reverrouillage(1, debut, apres, &t), None);
        t.ouvrir("coffre", note36_core::chiffrement::Cle::aleatoire());
        assert!(reverrouillage_du(1, debut, apres, &t));
        assert!(!reverrouillage_du(0, debut, apres, &t), "0 = jamais");
        assert!(!reverrouillage_du(2, debut, apres, &t));
        assert_eq!(
            reste_avant_reverrouillage(2, debut, apres, &t),
            Some(Duration::from_secs(59))
        );
    }
}
