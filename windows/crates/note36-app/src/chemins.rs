//! Dossier de données de l'application : celui du magasin de `note36-core` (FR-007), pour que
//! l'application, le connecteur IA et la synchronisation lisent et écrivent au même endroit.
//!
//! Règle de D-051 : `NOTE36_DONNEES` (la seule variable, D-017), sinon le dossier choisi par
//! l'utilisateur (repère `%APPDATA%\36Note\emplacement.json`, Fichier > « Dossier des
//! notes… »), sinon `%APPDATA%\36Note`. La règle elle-même est dans le cœur
//! (`Emplacement::resoudre`) ; l'application lui passe les valeurs des variables.

use std::ffi::OsString;

/// Valeurs de `NOTE36_DONNEES` et de `APPDATA`, lues une fois au lancement.
pub fn variables() -> (Option<OsString>, Option<OsString>) {
    (
        std::env::var_os(note36_core::magasin::VARIABLE_DONNEES),
        std::env::var_os("APPDATA"),
    )
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use note36_core::magasin::{Emplacement, VARIABLE_DONNEES};

    #[test]
    fn une_seule_variable_celle_du_magasin() {
        assert_eq!(VARIABLE_DONNEES, "NOTE36_DONNEES");
        // L'ancienne variable propre à l'application n'est plus lue nulle part.
        let ancienne = ["NOTE36", "_DOSSIER"].concat();
        let sources = [
            include_str!("main.rs"),
            include_str!("app.rs"),
            include_str!("arguments.rs"),
            include_str!("chemins.rs"),
        ];
        assert!(sources.iter().all(|s| !s.contains(&ancienne)));
    }

    #[test]
    fn regle_du_coeur() {
        let e = Emplacement::depuis_variables(Some("essai".into()), Some("roaming".into())).unwrap();
        assert_eq!(e.racine(), Path::new("essai"));
        let e = Emplacement::depuis_variables(Some("".into()), Some("roaming".into())).unwrap();
        assert_eq!(e.racine(), Path::new("roaming").join("36Note"));
        assert!(Emplacement::depuis_variables(None, None).is_err());
    }
}
