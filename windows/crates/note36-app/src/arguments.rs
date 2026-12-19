//! Analyse de la ligne de commande de `36note`.
//!
//! - `36note` : vue complète ;
//! - `36note --rapide` : notes rapides (second raccourci Windows) ;
//! - `36note --version` : affiche `36note <version>` et quitte sans fenêtre.
//!
//! Un argument inconnu est ignoré (Windows ou un raccourci mal réglé ne doivent pas empêcher
//! l'ouverture) ; il est seulement signalé sur la sortie d'erreur en debug.

use std::ffi::OsString;
use std::time::Duration;

use crate::mode::Mode;

/// Résultat de l'analyse des arguments.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Arguments {
    /// Vue ouverte au lancement.
    pub mode: Mode,
    /// `--version` demandé : afficher la version et quitter.
    pub version: bool,
    /// Arguments non reconnus, gardés pour le message de debug.
    pub inconnus: Vec<String>,
}

impl Arguments {
    /// Analyse les arguments **sans** le nom du programme (`std::env::args_os().skip(1)`).
    pub fn analyser<I, S>(arguments: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<OsString>,
    {
        let mut resultat = Arguments {
            mode: Mode::Complete,
            version: false,
            inconnus: Vec::new(),
        };
        for argument in arguments {
            let argument: OsString = argument.into();
            match argument.to_str() {
                Some("--rapide") => resultat.mode = Mode::Rapide,
                Some("--version") => resultat.version = true,
                _ => resultat.inconnus.push(argument.to_string_lossy().into_owned()),
            }
        }
        resultat
    }
}

/// Variable d'environnement de test : la fenêtre se ferme seule après ce nombre de secondes.
pub const VARIABLE_FERMER_APRES: &str = "NOTE36_FERMER_APRES";

/// Variable d'environnement de mesure : écrit sur la sortie d'erreur le temps jusqu'à la
/// première image.
pub const VARIABLE_MESURE: &str = "NOTE36_MESURE";

/// Lit la durée de fermeture automatique (secondes, décimales permises). Une valeur absente,
/// illisible, négative ou nulle ne ferme rien.
pub fn duree_fermeture(valeur: Option<&str>) -> Option<Duration> {
    let secondes: f64 = valeur?.trim().parse().ok()?;
    if secondes.is_finite() && secondes > 0.0 {
        Some(Duration::from_secs_f64(secondes))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sans_argument_vue_complete() {
        let a = Arguments::analyser(Vec::<String>::new());
        assert_eq!(
            a,
            Arguments {
                mode: Mode::Complete,
                version: false,
                inconnus: vec![]
            }
        );
    }

    #[test]
    fn rapide() {
        let a = Arguments::analyser(["--rapide"]);
        assert_eq!(a.mode, Mode::Rapide);
        assert!(!a.version);
        assert!(a.inconnus.is_empty());
    }

    #[test]
    fn version() {
        let a = Arguments::analyser(["--version"]);
        assert!(a.version);
        let a = Arguments::analyser(["--rapide", "--version"]);
        assert!(a.version);
        assert_eq!(a.mode, Mode::Rapide);
    }

    #[test]
    fn inconnus_ignores() {
        let a = Arguments::analyser(["--bizarre", "--rapide", "fichier.txt"]);
        assert_eq!(a.mode, Mode::Rapide);
        assert!(!a.version);
        assert_eq!(a.inconnus, vec!["--bizarre".to_owned(), "fichier.txt".to_owned()]);
    }

    #[test]
    fn la_casse_compte() {
        // Comme les autres outils en ligne de commande : « --RAPIDE » n'est pas reconnu.
        let a = Arguments::analyser(["--RAPIDE"]);
        assert_eq!(a.mode, Mode::Complete);
        assert_eq!(a.inconnus.len(), 1);
    }

    #[test]
    fn fermeture_automatique() {
        assert_eq!(duree_fermeture(None), None);
        assert_eq!(duree_fermeture(Some("")), None);
        assert_eq!(duree_fermeture(Some("abc")), None);
        assert_eq!(duree_fermeture(Some("0")), None);
        assert_eq!(duree_fermeture(Some("-3")), None);
        assert_eq!(duree_fermeture(Some("inf")), None);
        assert_eq!(duree_fermeture(Some("2")), Some(Duration::from_secs(2)));
        assert_eq!(duree_fermeture(Some(" 1.5 ")), Some(Duration::from_millis(1500)));
    }
}
