//! Ligne de commande de l'installeur.
//!
//! - sans argument : fenêtre d'installation (ou de désinstallation, lancé depuis un dossier
//!   installé) ;
//! - `--silencieux [--sans-bureau]` : installation sans fenêtre (essais automatiques) ;
//! - `--desinstaller [--silencieux]` : désinstallation du dossier où se trouve l'exécutable ;
//! - `--version`, `--aide`.
//!
//! Un argument inconnu est refusé (code 2) : un essai mal écrit ne doit jamais lancer une
//! installation par défaut.

use std::ffi::OsString;

/// Ce que l'utilisateur demande.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Installer ou mettre à jour.
    Installer { silencieux: bool, bureau: bool },
    /// Désinstaller le dossier de l'exécutable.
    Desinstaller { silencieux: bool },
    /// Afficher la version.
    Version,
    /// Afficher l'aide.
    Aide,
}

/// Texte de `--aide`.
pub const AIDE: &str = "\
Installation de 36Note pour l'utilisateur courant, sans droits d'administrateur.

  (sans argument)            fenêtre d'installation
  --silencieux               installe sans fenêtre (raccourcis du menu Démarrer et du bureau)
  --silencieux --sans-bureau installe sans fenêtre, sans raccourci sur le bureau
  --desinstaller             désinstalle le 36Note du dossier de ce programme
  --desinstaller --silencieux  idem, sans fenêtre
  --version                  affiche la version
  --aide                     affiche cette aide

Les notes ne sont jamais touchées, ni à l'installation, ni à la désinstallation.";

/// Analyse les arguments **sans** le nom du programme.
pub fn analyser<I, S>(arguments: I) -> Result<Action, String>
where
    I: IntoIterator<Item = S>,
    S: Into<OsString>,
{
    let mut silencieux = false;
    let mut sans_bureau = false;
    let mut desinstaller = false;
    let mut version = false;
    let mut aide = false;
    for argument in arguments {
        let argument: OsString = argument.into();
        match argument.to_str() {
            Some("--silencieux") => silencieux = true,
            Some("--sans-bureau") => sans_bureau = true,
            Some("--desinstaller") => desinstaller = true,
            Some("--version") => version = true,
            Some("--aide" | "-h" | "--help" | "/?") => aide = true,
            _ => {
                return Err(format!("argument inconnu : « {} »", argument.to_string_lossy()));
            }
        }
    }
    if aide {
        return Ok(Action::Aide);
    }
    if version {
        return Ok(Action::Version);
    }
    if desinstaller {
        if sans_bureau {
            return Err("--sans-bureau ne s'emploie qu'à l'installation".to_owned());
        }
        return Ok(Action::Desinstaller { silencieux });
    }
    Ok(Action::Installer {
        silencieux,
        bureau: !sans_bureau,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a(arguments: &[&str]) -> Result<Action, String> {
        analyser(arguments.iter().copied())
    }

    #[test]
    fn installation_par_defaut_avec_bureau() {
        assert_eq!(
            a(&[]),
            Ok(Action::Installer {
                silencieux: false,
                bureau: true
            })
        );
        assert_eq!(
            a(&["--silencieux"]),
            Ok(Action::Installer {
                silencieux: true,
                bureau: true
            })
        );
        assert_eq!(
            a(&["--silencieux", "--sans-bureau"]),
            Ok(Action::Installer {
                silencieux: true,
                bureau: false
            })
        );
    }

    #[test]
    fn desinstallation() {
        assert_eq!(
            a(&["--desinstaller"]),
            Ok(Action::Desinstaller { silencieux: false })
        );
        assert_eq!(
            a(&["--silencieux", "--desinstaller"]),
            Ok(Action::Desinstaller { silencieux: true })
        );
        assert!(a(&["--desinstaller", "--sans-bureau"]).is_err());
    }

    #[test]
    fn inconnu_refuse_aide_et_version() {
        assert!(a(&["--bureau"]).unwrap_err().contains("--bureau"));
        assert_eq!(a(&["--version"]), Ok(Action::Version));
        assert_eq!(a(&["--aide", "--silencieux"]), Ok(Action::Aide));
    }
}
