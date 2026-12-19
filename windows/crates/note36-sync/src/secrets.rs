//! Secrets de synchronisation (D-011) : jeton du pont et phrase du dossier partagé, gardés dans le
//! **Gestionnaire d'identification de Windows** (crate `keyring`), jamais dans un fichier ;
//! effaçables depuis les paramètres ([`effacer_source`]).
//!
//! Le stockage passe par le trait [`Secrets`] : [`GestionnaireWindows`] pour l'application,
//! [`SecretsEnMemoire`] pour les tests (qui ne touchent jamais le vrai gestionnaire).
//! Entrées : service « 36Note », utilisateur `pont:<id de source>` ou `dossier:<id de source>`.

use std::collections::BTreeMap;
use std::sync::Mutex;

use zeroize::Zeroizing;

/// Nom du service sous lequel les entrées apparaissent dans le Gestionnaire d'identification.
pub const SERVICE: &str = "36Note";

#[derive(Debug, thiserror::Error)]
pub enum ErreurSecrets {
    #[error("Gestionnaire d'identification de Windows : {0}")]
    Gestionnaire(String),
}

/// Un coffre de secrets clé → valeur.
pub trait Secrets {
    fn lire(&self, cle: &str) -> Result<Option<Zeroizing<String>>, ErreurSecrets>;
    fn ecrire(&self, cle: &str, valeur: &str) -> Result<(), ErreurSecrets>;
    /// Efface ; une clé absente n'est pas une erreur.
    fn effacer(&self, cle: &str) -> Result<(), ErreurSecrets>;
}

/// Clé du jeton du pont d'une source « téléphone ».
pub fn cle_jeton(source: &str) -> String {
    format!("pont:{source}")
}

/// Clé de la phrase d'une source « dossier ».
pub fn cle_phrase(source: &str) -> String {
    format!("dossier:{source}")
}

/// Efface les secrets d'une source (retrait de la source, ou bouton des paramètres).
pub fn effacer_source(secrets: &dyn Secrets, source: &str) -> Result<(), ErreurSecrets> {
    secrets.effacer(&cle_jeton(source))?;
    secrets.effacer(&cle_phrase(source))
}

/// Le Gestionnaire d'identification de Windows.
#[derive(Debug, Default, Clone, Copy)]
pub struct GestionnaireWindows;

impl GestionnaireWindows {
    fn entree(cle: &str) -> Result<keyring::Entry, ErreurSecrets> {
        keyring::Entry::new(SERVICE, cle).map_err(|e| ErreurSecrets::Gestionnaire(e.to_string()))
    }
}

impl Secrets for GestionnaireWindows {
    fn lire(&self, cle: &str) -> Result<Option<Zeroizing<String>>, ErreurSecrets> {
        match Self::entree(cle)?.get_password() {
            Ok(valeur) => Ok(Some(Zeroizing::new(valeur))),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(ErreurSecrets::Gestionnaire(e.to_string())),
        }
    }

    fn ecrire(&self, cle: &str, valeur: &str) -> Result<(), ErreurSecrets> {
        Self::entree(cle)?
            .set_password(valeur)
            .map_err(|e| ErreurSecrets::Gestionnaire(e.to_string()))
    }

    fn effacer(&self, cle: &str) -> Result<(), ErreurSecrets> {
        match Self::entree(cle)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(ErreurSecrets::Gestionnaire(e.to_string())),
        }
    }
}

/// Coffre en mémoire (tests, ou absence de gestionnaire).
#[derive(Debug, Default)]
pub struct SecretsEnMemoire {
    valeurs: Mutex<BTreeMap<String, Zeroizing<String>>>,
}

impl Secrets for SecretsEnMemoire {
    fn lire(&self, cle: &str) -> Result<Option<Zeroizing<String>>, ErreurSecrets> {
        let valeurs = self.valeurs.lock().unwrap_or_else(|e| e.into_inner());
        Ok(valeurs.get(cle).cloned())
    }

    fn ecrire(&self, cle: &str, valeur: &str) -> Result<(), ErreurSecrets> {
        let mut valeurs = self.valeurs.lock().unwrap_or_else(|e| e.into_inner());
        valeurs.insert(cle.to_owned(), Zeroizing::new(valeur.to_owned()));
        Ok(())
    }

    fn effacer(&self, cle: &str) -> Result<(), ErreurSecrets> {
        let mut valeurs = self.valeurs.lock().unwrap_or_else(|e| e.into_inner());
        valeurs.remove(cle);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ecrire_lire_effacer_une_source() {
        let secrets = SecretsEnMemoire::default();
        secrets.ecrire(&cle_jeton("s1"), "jeton").unwrap();
        secrets.ecrire(&cle_phrase("s1"), "phrase").unwrap();
        secrets.ecrire(&cle_jeton("s2"), "autre").unwrap();
        assert_eq!(secrets.lire(&cle_jeton("s1")).unwrap().unwrap().as_str(), "jeton");
        effacer_source(&secrets, "s1").unwrap();
        assert!(secrets.lire(&cle_jeton("s1")).unwrap().is_none());
        assert!(secrets.lire(&cle_phrase("s1")).unwrap().is_none());
        assert_eq!(secrets.lire(&cle_jeton("s2")).unwrap().unwrap().as_str(), "autre");
        // Effacer ce qui n'existe pas n'est pas une erreur.
        effacer_source(&secrets, "s1").unwrap();
    }

    /// Vrai Gestionnaire d'identification : écrit puis efface une entrée de test.
    /// À lancer à la main : `cargo test -p note36-sync -- --ignored gestionnaire_windows`.
    #[test]
    #[ignore = "touche le Gestionnaire d'identification de la session"]
    fn gestionnaire_windows_aller_retour() {
        let cle = format!("test:{}", note36_core::modele::nouvel_id());
        let gestionnaire = GestionnaireWindows;
        assert!(gestionnaire.lire(&cle).unwrap().is_none());
        gestionnaire.ecrire(&cle, "valeur de test").unwrap();
        assert_eq!(
            gestionnaire.lire(&cle).unwrap().unwrap().as_str(),
            "valeur de test"
        );
        gestionnaire.effacer(&cle).unwrap();
        assert!(gestionnaire.lire(&cle).unwrap().is_none());
        gestionnaire.effacer(&cle).unwrap();
    }
}
