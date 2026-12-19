//! Ligne de commande de `36note-mcp`.
//!
//! Contrairement à l'application, une option inconnue est une **erreur** (code de sortie 2) : le
//! connecteur est lancé par un client MCP réglé à la main, et une faute de frappe dans ce réglage
//! doit se voir au lieu de servir silencieusement d'autres données.

use std::ffi::OsString;
use std::path::PathBuf;
use std::time::Duration;

/// Bornes de `--attente-verrou`, en secondes.
pub const ATTENTE_VERROU_MAX_S: u64 = 600;
/// Variable d'environnement équivalente à `--attente-verrou` (lue par le binaire).
pub const VARIABLE_ATTENTE_VERROU: &str = "NOTE36_ATTENTE_VERROU";

/// Données servies.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cible {
    /// Les données de l'application Windows (défaut).
    Pc,
    /// 36Note Android par son pont (FR-088). `code` : code d'appairage affiché sur le
    /// téléphone (`--code`, sinon la variable `NOTE36_CODE`, lue par le binaire).
    Telephone {
        adresse: Option<String>,
        code: Option<String>,
    },
}

/// Ce que demande la ligne de commande.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Commande {
    /// Servir une session MCP sur l'entrée/sortie standard.
    Servir {
        cible: Cible,
        /// `--donnees` ; sinon `NOTE36_DONNEES`, sinon le dossier des notes choisi dans
        /// l'application (repère `%APPDATA%\36Note\emplacement.json`, D-051), sinon
        /// `%APPDATA%\36Note`.
        donnees: Option<PathBuf>,
        /// `--autoriser-mot-de-passe` (FR-071) : les outils de lecture et d'écriture acceptent
        /// un `mot_de_passe` pour une note ou un dossier protégé. Faux par défaut.
        autoriser_mot_de_passe: bool,
        /// `--attente-verrou <secondes>` (FR-113) : attente maximale des données occupées par
        /// un autre programme avant l'erreur « occupé, réessayez » ; `None` = la variable
        /// `NOTE36_ATTENTE_VERROU`, sinon 5 s.
        attente_verrou: Option<Duration>,
    },
    /// `--version`.
    Version,
    /// `--aide`.
    Aide,
}

/// Erreur de ligne de commande (code de sortie 2).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ErreurOptions {
    #[error("option inconnue : {0}")]
    OptionInconnue(String),
    #[error("l'option {0} attend une valeur")]
    ValeurManquante(&'static str),
    #[error("l'option {0} est donnée deux fois")]
    OptionRepetee(&'static str),
    #[error("cible inconnue : {0} (valeurs permises : pc, telephone)")]
    CibleInconnue(String),
    #[error("l'option --adresse ne sert qu'avec --cible telephone")]
    AdresseSansTelephone,
    #[error("l'option --code ne sert qu'avec --cible telephone")]
    CodeSansTelephone,
    #[error(
        "l'option --autoriser-mot-de-passe n'existe pas en cible telephone (le pont ne transporte aucun mot de passe)"
    )]
    MotDePasseSurTelephone,
    #[error("--attente-verrou attend un nombre de secondes de 1 à {ATTENTE_VERROU_MAX_S} : {0}")]
    AttenteInvalide(String),
}

/// `--attente-verrou` ou `NOTE36_ATTENTE_VERROU` : des secondes entières, de 1 à
/// [`ATTENTE_VERROU_MAX_S`].
pub fn attente_verrou(texte: &str) -> Result<Duration, ErreurOptions> {
    match texte.trim().parse::<u64>() {
        Ok(s) if (1..=ATTENTE_VERROU_MAX_S).contains(&s) => Ok(Duration::from_secs(s)),
        _ => Err(ErreurOptions::AttenteInvalide(texte.to_owned())),
    }
}

/// Texte de `--aide`.
pub const AIDE: &str = "\
36note-mcp — connecteur MCP de 36Note pour IA locales

Sert les notes de 36Note à une IA locale (LM Studio, Ollama avec un client MCP, Claude
Desktop…) par le Model Context Protocol, sur l'entrée et la sortie standard. Le client MCP
lance ce programme lui-même ; il ne s'utilise pas à la main.

Utilisation :
  36note-mcp [--cible pc] [--donnees <dossier>] [--autoriser-mot-de-passe]
             [--attente-verrou <secondes>]
  36note-mcp --cible telephone [--adresse <hôte:port>] [--code <code>] [--donnees <dossier>]
  36note-mcp --version
  36note-mcp --aide

Options :
  --cible pc|telephone   données servies : celles de ce PC (défaut) ou celles du téléphone
                         par son pont (36Note Android, pont ouvert)
  --adresse <hôte:port>  adresse IP du pont du téléphone, ou localhost (câble USB avec
                         adb forward) ; localhost:8037 par défaut
  --code <code>          code d'appairage à 6 chiffres affiché sur le téléphone (ou la
                         variable NOTE36_CODE) ; le jeton obtenu est gardé dans le
                         Gestionnaire d'identification de Windows pour les fois suivantes
  --donnees <dossier>    dossier des données de 36Note (en cible telephone : celui du
                         journal de l'IA) ; par défaut la variable NOTE36_DONNEES, sinon
                         le dossier des notes choisi dans 36Note (Fichier > Dossier des
                         notes), sinon %APPDATA%\\36Note
  --autoriser-mot-de-passe
                         permet à l'IA d'ouvrir une note ou un dossier protégé en donnant
                         son mot de passe (paramètre « mot_de_passe » de certains outils).
                         RISQUÉ : le mot de passe passe par l'IA et par son client, et peut
                         rester dans leur historique. Désactivé par défaut.
  --attente-verrou <secondes>
                         attente maximale (1 à 600 s, 5 par défaut, ou la variable
                         NOTE36_ATTENTE_VERROU) quand les données sont occupées par
                         36Note ou la synchronisation ; au-delà, l'outil répond « occupé,
                         réessayez dans un instant » (code -32001) sans rien écrire
  --version              affiche la version et quitte
  --aide                 affiche cette aide et quitte

Sans --autoriser-mot-de-passe, les notes protégées par un mot de passe restent illisibles et
non modifiables par le connecteur ; en cible telephone, toujours. Sur le téléphone, la
suppression n'est pas proposée (elle y est définitive). Les messages de diagnostic vont sur la sortie d'erreur.
";

/// Analyse les arguments **sans** le nom du programme.
pub fn analyser<I, S>(arguments: I) -> Result<Commande, ErreurOptions>
where
    I: IntoIterator<Item = S>,
    S: Into<OsString>,
{
    let arguments: Vec<OsString> = arguments.into_iter().map(Into::into).collect();
    // `--aide` l'emporte sur tout le reste, même sur une erreur.
    if arguments
        .iter()
        .any(|a| matches!(a.to_str(), Some("--aide" | "--help" | "-h" | "/?")))
    {
        return Ok(Commande::Aide);
    }

    let mut version = false;
    let mut autoriser_mot_de_passe = false;
    let mut cible: Option<String> = None;
    let mut adresse: Option<String> = None;
    let mut code: Option<String> = None;
    let mut donnees: Option<PathBuf> = None;
    let mut attente: Option<Duration> = None;

    let mut suite = arguments.into_iter();
    while let Some(argument) = suite.next() {
        let texte = argument.to_string_lossy().into_owned();
        let (nom, valeur_collee) = match texte.split_once('=') {
            Some((nom, valeur)) if nom.starts_with("--") => (nom.to_owned(), Some(valeur)),
            _ => (texte.clone(), None),
        };
        match nom.as_str() {
            "--version" => version = true,
            "--autoriser-mot-de-passe" => {
                if valeur_collee.is_some() {
                    return Err(ErreurOptions::OptionInconnue(texte));
                }
                if std::mem::replace(&mut autoriser_mot_de_passe, true) {
                    return Err(ErreurOptions::OptionRepetee("--autoriser-mot-de-passe"));
                }
            }
            "--cible" => {
                let valeur = valeur(&mut suite, valeur_collee, "--cible")?;
                remplir(&mut cible, valeur.to_string_lossy().into_owned(), "--cible")?;
            }
            "--adresse" => {
                let valeur = valeur(&mut suite, valeur_collee, "--adresse")?;
                remplir(&mut adresse, valeur.to_string_lossy().into_owned(), "--adresse")?;
            }
            "--code" => {
                let valeur = valeur(&mut suite, valeur_collee, "--code")?;
                remplir(&mut code, valeur.to_string_lossy().into_owned(), "--code")?;
            }
            "--donnees" => {
                // Donné en argument séparé, le chemin est gardé tel quel (OsString), même s'il
                // n'est pas en UTF-8.
                let valeur = valeur(&mut suite, valeur_collee, "--donnees")?;
                remplir(&mut donnees, PathBuf::from(valeur), "--donnees")?;
            }
            "--attente-verrou" => {
                let valeur = valeur(&mut suite, valeur_collee, "--attente-verrou")?;
                let duree = attente_verrou(&valeur.to_string_lossy())?;
                remplir(&mut attente, duree, "--attente-verrou")?;
            }
            _ => return Err(ErreurOptions::OptionInconnue(texte)),
        }
    }

    if version {
        return Ok(Commande::Version);
    }
    let cible = match cible.as_deref() {
        None | Some("pc") => {
            if adresse.is_some() {
                return Err(ErreurOptions::AdresseSansTelephone);
            }
            if code.is_some() {
                return Err(ErreurOptions::CodeSansTelephone);
            }
            Cible::Pc
        }
        Some("telephone" | "téléphone") => {
            if autoriser_mot_de_passe {
                return Err(ErreurOptions::MotDePasseSurTelephone);
            }
            Cible::Telephone { adresse, code }
        }
        Some(autre) => return Err(ErreurOptions::CibleInconnue(autre.to_owned())),
    };
    Ok(Commande::Servir {
        cible,
        donnees,
        autoriser_mot_de_passe,
        attente_verrou: attente,
    })
}

/// Valeur d'une option : collée (`--cible=pc`) ou argument suivant. Une valeur vide, ou qui
/// ressemble à une option, compte comme manquante.
fn valeur(
    suite: &mut impl Iterator<Item = OsString>,
    collee: Option<&str>,
    option: &'static str,
) -> Result<OsString, ErreurOptions> {
    let valeur = match collee {
        Some(collee) => Some(OsString::from(collee)),
        None => suite.next(),
    };
    match valeur {
        Some(v) if !v.is_empty() && !v.to_string_lossy().starts_with("--") => Ok(v),
        _ => Err(ErreurOptions::ValeurManquante(option)),
    }
}

fn remplir<T>(case: &mut Option<T>, valeur: T, option: &'static str) -> Result<(), ErreurOptions> {
    if case.is_some() {
        return Err(ErreurOptions::OptionRepetee(option));
    }
    *case = Some(valeur);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn analyse(arguments: &[&str]) -> Result<Commande, ErreurOptions> {
        analyser(arguments.iter().copied())
    }

    #[test]
    fn par_defaut_cible_pc() {
        assert_eq!(
            analyse(&[]),
            Ok(Commande::Servir {
                cible: Cible::Pc,
                donnees: None,
                autoriser_mot_de_passe: false,
                attente_verrou: None
            })
        );
        assert_eq!(
            analyse(&["--cible", "pc", "--donnees", "E:\\essai"]),
            Ok(Commande::Servir {
                cible: Cible::Pc,
                donnees: Some(PathBuf::from("E:\\essai")),
                autoriser_mot_de_passe: false,
                attente_verrou: None
            })
        );
        assert_eq!(
            analyse(&["--cible=pc", "--donnees=essai"]),
            Ok(Commande::Servir {
                cible: Cible::Pc,
                donnees: Some(PathBuf::from("essai")),
                autoriser_mot_de_passe: false,
                attente_verrou: None
            })
        );
    }

    #[test]
    fn cible_telephone() {
        assert_eq!(
            analyse(&["--cible", "telephone", "--adresse", "127.0.0.1:8037"]),
            Ok(Commande::Servir {
                cible: Cible::Telephone {
                    adresse: Some("127.0.0.1:8037".into()),
                    code: None
                },
                donnees: None,
                autoriser_mot_de_passe: false,
                attente_verrou: None
            })
        );
        assert_eq!(
            analyse(&["--cible", "téléphone"]),
            Ok(Commande::Servir {
                cible: Cible::Telephone {
                    adresse: None,
                    code: None
                },
                donnees: None,
                autoriser_mot_de_passe: false,
                attente_verrou: None
            })
        );
        assert_eq!(
            analyse(&["--cible=telephone", "--code", "123456", "--donnees", "essai"]),
            Ok(Commande::Servir {
                cible: Cible::Telephone {
                    adresse: None,
                    code: Some("123456".into())
                },
                donnees: Some(PathBuf::from("essai")),
                autoriser_mot_de_passe: false,
                attente_verrou: None
            })
        );
        assert_eq!(
            analyse(&["--code", "123456"]),
            Err(ErreurOptions::CodeSansTelephone)
        );
        assert_eq!(
            analyse(&["--cible", "telephone", "--autoriser-mot-de-passe"]),
            Err(ErreurOptions::MotDePasseSurTelephone)
        );
        assert_eq!(
            analyse(&["--cible", "telephone", "--code", "1", "--code", "2"]),
            Err(ErreurOptions::OptionRepetee("--code"))
        );
    }

    #[test]
    fn version_et_aide() {
        assert_eq!(analyse(&["--version"]), Ok(Commande::Version));
        assert_eq!(analyse(&["--donnees", "x", "--version"]), Ok(Commande::Version));
        assert_eq!(analyse(&["--aide"]), Ok(Commande::Aide));
        assert_eq!(analyse(&["--version", "--aide"]), Ok(Commande::Aide));
        assert_eq!(analyse(&["--inconnue", "--help"]), Ok(Commande::Aide));
        assert!(AIDE.contains("--donnees"));
    }

    #[test]
    fn erreurs() {
        assert_eq!(
            analyse(&["--rapide"]),
            Err(ErreurOptions::OptionInconnue("--rapide".into()))
        );
        assert_eq!(
            analyse(&["--donnees"]),
            Err(ErreurOptions::ValeurManquante("--donnees"))
        );
        assert_eq!(
            analyse(&["--donnees="]),
            Err(ErreurOptions::ValeurManquante("--donnees"))
        );
        assert_eq!(
            analyse(&["--donnees", "--version"]),
            Err(ErreurOptions::ValeurManquante("--donnees"))
        );
        assert_eq!(
            analyse(&["--cible", "pc", "--cible", "pc"]),
            Err(ErreurOptions::OptionRepetee("--cible"))
        );
        assert_eq!(
            analyse(&["--cible", "tablette"]),
            Err(ErreurOptions::CibleInconnue("tablette".into()))
        );
        assert_eq!(
            analyse(&["--adresse", "127.0.0.1:8037"]),
            Err(ErreurOptions::AdresseSansTelephone)
        );
    }

    #[test]
    fn autoriser_mot_de_passe_explicite() {
        assert_eq!(
            analyse(&["--autoriser-mot-de-passe", "--donnees", "essai"]),
            Ok(Commande::Servir {
                cible: Cible::Pc,
                donnees: Some(PathBuf::from("essai")),
                autoriser_mot_de_passe: true,
                attente_verrou: None
            })
        );
        assert_eq!(
            analyse(&["--autoriser-mot-de-passe", "--autoriser-mot-de-passe"]),
            Err(ErreurOptions::OptionRepetee("--autoriser-mot-de-passe"))
        );
        // Aucune valeur : ni collée, ni abrégée.
        assert_eq!(
            analyse(&["--autoriser-mot-de-passe=oui"]),
            Err(ErreurOptions::OptionInconnue(
                "--autoriser-mot-de-passe=oui".into()
            ))
        );
        assert_eq!(
            analyse(&["--autoriser"]),
            Err(ErreurOptions::OptionInconnue("--autoriser".into()))
        );
        assert!(AIDE.contains("--autoriser-mot-de-passe"));
    }

    #[test]
    fn attente_du_verrou_reglable() {
        assert_eq!(
            analyse(&["--attente-verrou", "30"]),
            Ok(Commande::Servir {
                cible: Cible::Pc,
                donnees: None,
                autoriser_mot_de_passe: false,
                attente_verrou: Some(Duration::from_secs(30))
            })
        );
        assert!(matches!(
            analyse(&["--attente-verrou=600"]),
            Ok(Commande::Servir { attente_verrou: Some(d), .. }) if d == Duration::from_secs(600)
        ));
        for refusee in ["0", "601", "-3", "2.5", "beaucoup"] {
            assert_eq!(
                analyse(&["--attente-verrou", refusee]),
                Err(ErreurOptions::AttenteInvalide(refusee.into())),
                "{refusee}"
            );
        }
        assert_eq!(
            analyse(&["--attente-verrou", "5", "--attente-verrou", "6"]),
            Err(ErreurOptions::OptionRepetee("--attente-verrou"))
        );
        assert_eq!(attente_verrou(" 12 "), Ok(Duration::from_secs(12)));
        assert!(AIDE.contains("--attente-verrou"));
    }
}
