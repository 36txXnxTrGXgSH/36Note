//! Où l'installeur écrit : dossier des programmes, raccourcis, clé de registre, dossier
//! temporaire — et les dossiers des notes, qu'il ne touche jamais.
//!
//! Tout passe par [`Cibles`], construit une seule fois au démarrage d'après l'environnement.
//! Deux façons :
//!
//! - **réelle** : `%LOCALAPPDATA%\Programs\36Note`, le menu Démarrer et le bureau lus dans
//!   `User Shell Folders` (dossiers déplacés, OneDrive), la clé
//!   `HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\36Note` ;
//! - **profil d'essai** (`NOTE36_ESSAI_PROFIL=<racine>`) : tout est tiré des variables
//!   `LOCALAPPDATA`, `APPDATA`, `USERPROFILE` et `TEMP`, qui doivent **toutes** désigner un
//!   dossier sous la racine (sinon refus) ; menu Démarrer et bureau à leur place par défaut dans
//!   ce profil ; clé de registre sous `HKCU\Software\36Note-essais\<NOTE36_ESSAI_REGISTRE>`.
//!   Rien du vrai profil n'est lu ni écrit (ni `User Shell Folders`, ni la vraie clé).
//!   Une racine qui contient un vrai profil Windows (un dossier portant `NTUSER.DAT` entre la
//!   racine et l'une de ces variables, racine comprise) est refusée : une racine mal réglée
//!   (`%USERPROFILE%`, `C:\`) laisserait sinon `LOCALAPPDATA` désigner la vraie installation.
//!
//! Les variables d'essai sans `NOTE36_ESSAI_PROFIL` sont refusées : un essai mal réglé ne doit
//! jamais retomber sur la vraie installation.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use note36_core::magasin::{FICHIER_REPERE, NOM_DOSSIER_PAR_DEFAUT, VARIABLE_DONNEES, lire_repere};

use crate::chemins;

/// Racine du profil factice des essais.
pub const VARIABLE_PROFIL_ESSAI: &str = "NOTE36_ESSAI_PROFIL";
/// Nom de la clé d'essai sous [`CLE_ESSAIS`] (lettres, chiffres, `-`, `_`).
pub const VARIABLE_REGISTRE_ESSAI: &str = "NOTE36_ESSAI_REGISTRE";
/// Dossier contenant `36note.exe` et `36note-mcp.exe` à installer à la place des programmes
/// embarqués (essais avec une construction de développement).
pub const VARIABLE_CHARGE_ESSAI: &str = "NOTE36_ESSAI_CHARGE";
/// `1` : la mise à jour échoue juste avant l'échange des dossiers (retour arrière vérifié).
pub const VARIABLE_ECHEC_ESSAI: &str = "NOTE36_ESSAI_ECHEC_AVANT_ECHANGE";

/// Ruche du registre de l'utilisateur, présente à la racine de tout vrai profil Windows.
pub const RUCHE_DU_PROFIL: &str = "NTUSER.DAT";

/// Racine des clés d'essai, sous `HKCU`.
pub const CLE_ESSAIS: &str = r"Software\36Note-essais";
/// La vraie clé de « Applications installées », sous `HKCU`.
pub const CLE_DESINSTALLATION: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\36Note";
/// Dossiers du shell de l'utilisateur (valeurs `REG_EXPAND_SZ`), sous `HKCU`.
pub const CLE_DOSSIERS_SHELL: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\User Shell Folders";

/// Réglages propres aux essais.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Essai {
    /// Programmes à installer à la place des programmes embarqués.
    pub charge: Option<PathBuf>,
    /// Échec simulé juste avant l'échange des dossiers.
    pub echec_avant_echange: bool,
}

/// Dossiers des notes : jamais lus (hors repère), déplacés ni modifiés.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DossiersDesNotes {
    /// `%APPDATA%\36Note`, `NOTE36_DONNEES` et le dossier choisi (repère de D-051) : un
    /// dossier des programmes qui en contient un ou s'y trouve est refusé.
    pub proteges: Vec<PathBuf>,
    /// Le dossier des notes en service (règle de D-051), cité dans les messages.
    pub actuel: PathBuf,
}

/// Tout ce que l'installeur touche, et ce qu'il ne doit pas toucher.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cibles {
    /// Dossier des programmes (`%LOCALAPPDATA%\Programs\36Note`).
    pub programmes: PathBuf,
    /// Dossier « Programmes » du menu Démarrer de l'utilisateur.
    pub menu_demarrer: PathBuf,
    /// Bureau de l'utilisateur.
    pub bureau: PathBuf,
    /// Dossier temporaire (désinstalleur qui ne peut pas s'effacer lui-même).
    pub temporaire: PathBuf,
    /// Clé de l'entrée « Applications installées », sous `HKCU`.
    pub cle_registre: String,
    /// Dossiers des notes.
    pub notes: DossiersDesNotes,
    /// `Some` dans un profil d'essai.
    pub essai: Option<Essai>,
}

/// Configuration refusée.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum ErreurCibles {
    #[error("variable d'environnement {0} absente : impossible de savoir où installer")]
    VariableAbsente(&'static str),
    #[error("profil d'essai incohérent : {variable} (« {valeur} ») n'est pas sous {racine}")]
    HorsDuProfil {
        variable: &'static str,
        valeur: String,
        racine: String,
    },
    #[error(
        "profil d'essai refusé : {variable} (« {valeur} ») passe par un vrai profil Windows (« {profil} » contient {RUCHE_DU_PROFIL})"
    )]
    VraiProfil {
        variable: &'static str,
        valeur: String,
        profil: String,
    },
    #[error("{0} sans {VARIABLE_PROFIL_ESSAI} : refusé (un essai ne touche jamais la vraie installation)")]
    EssaiSansProfil(&'static str),
    #[error("{VARIABLE_REGISTRE_ESSAI} invalide (lettres, chiffres, « - » et « _ » seulement) : « {0} »")]
    NomDeCleInvalide(String),
}

/// Lecture d'une variable d'environnement (remplaçable dans les tests).
pub type LireVariable<'a> = &'a dyn Fn(&str) -> Option<OsString>;
/// Lecture d'un dossier du shell dans `User Shell Folders` (valeur brute, non développée).
pub type LireDossierShell<'a> = &'a dyn Fn(&str) -> Option<String>;

fn renseignee(lire: LireVariable<'_>, nom: &str) -> Option<OsString> {
    lire(nom).filter(|v| !v.is_empty())
}

fn requise(lire: LireVariable<'_>, nom: &'static str) -> Result<PathBuf, ErreurCibles> {
    renseignee(lire, nom)
        .map(PathBuf::from)
        .ok_or(ErreurCibles::VariableAbsente(nom))
}

/// Développe les `%VARIABLE%` d'une valeur `REG_EXPAND_SZ` ; une variable inconnue est laissée
/// telle quelle.
pub fn developper(valeur: &str, lire: LireVariable<'_>) -> String {
    let mut resultat = String::new();
    let mut reste = valeur;
    while let Some(debut) = reste.find('%') {
        resultat.push_str(&reste[..debut]);
        let apres = &reste[debut + 1..];
        match apres.find('%') {
            Some(fin) => {
                let nom = &apres[..fin];
                match renseignee(lire, nom) {
                    Some(v) if !nom.is_empty() => resultat.push_str(&v.to_string_lossy()),
                    _ => {
                        resultat.push('%');
                        resultat.push_str(nom);
                        resultat.push('%');
                    }
                }
                reste = &apres[fin + 1..];
            }
            None => {
                resultat.push_str(&reste[debut..]);
                reste = "";
            }
        }
    }
    resultat.push_str(reste);
    resultat
}

impl Cibles {
    /// Cibles d'après les vraies variables d'environnement (et, hors essai, le registre).
    pub fn depuis_systeme() -> Result<Self, ErreurCibles> {
        let lire = |nom: &str| std::env::var_os(nom);
        Self::depuis(&lire, &crate::registre::lire_dossier_shell)
    }

    /// Cibles d'après `lire` (variables) et `dossier_shell` (lu seulement hors essai).
    pub fn depuis(lire: LireVariable<'_>, dossier_shell: LireDossierShell<'_>) -> Result<Self, ErreurCibles> {
        let Some(racine) = renseignee(lire, VARIABLE_PROFIL_ESSAI).map(PathBuf::from) else {
            for variable in [
                VARIABLE_REGISTRE_ESSAI,
                VARIABLE_CHARGE_ESSAI,
                VARIABLE_ECHEC_ESSAI,
            ] {
                if renseignee(lire, variable).is_some() {
                    return Err(ErreurCibles::EssaiSansProfil(variable));
                }
            }
            return Self::reelles(lire, dossier_shell);
        };
        Self::essai(lire, &racine)
    }

    fn reelles(lire: LireVariable<'_>, dossier_shell: LireDossierShell<'_>) -> Result<Self, ErreurCibles> {
        let local = requise(lire, "LOCALAPPDATA")?;
        let appdata = requise(lire, "APPDATA")?;
        let dossier = |nom: &str, defaut: PathBuf| {
            dossier_shell(nom)
                .map(|v| developper(&v, lire))
                .filter(|v| !v.is_empty() && !v.contains('%') && Path::new(v).is_absolute())
                .map_or(defaut, PathBuf::from)
        };
        let menu_demarrer = dossier("Programs", menu_par_defaut(&appdata));
        let profil = renseignee(lire, "USERPROFILE").map(PathBuf::from);
        let bureau_defaut = profil.map_or_else(
            || appdata.join("..").join("..").join("Desktop"),
            |p| p.join("Desktop"),
        );
        let bureau = dossier("Desktop", bureau_defaut);
        let temporaire = renseignee(lire, "TEMP")
            .or_else(|| renseignee(lire, "TMP"))
            .map_or_else(|| local.join("Temp"), PathBuf::from);
        Ok(Self {
            programmes: programmes(&local),
            menu_demarrer,
            bureau,
            temporaire,
            cle_registre: CLE_DESINSTALLATION.to_owned(),
            notes: dossiers_des_notes(lire, &appdata),
            essai: None,
        })
    }

    fn essai(lire: LireVariable<'_>, racine: &Path) -> Result<Self, ErreurCibles> {
        let sous_racine = |variable: &'static str| -> Result<PathBuf, ErreurCibles> {
            let valeur = requise(lire, variable)?;
            if valeur.is_absolute() && chemins::dedans(&valeur, racine) && valeur != racine {
                // Du dossier jusqu'à la racine comprise : aucun ne doit être un vrai profil.
                let profil = valeur
                    .ancestors()
                    .take_while(|d| chemins::dedans(d, racine))
                    .find(|d| d.join(RUCHE_DU_PROFIL).exists());
                if let Some(profil) = profil {
                    return Err(ErreurCibles::VraiProfil {
                        variable,
                        valeur: valeur.display().to_string(),
                        profil: profil.display().to_string(),
                    });
                }
                Ok(valeur)
            } else {
                Err(ErreurCibles::HorsDuProfil {
                    variable,
                    valeur: valeur.display().to_string(),
                    racine: racine.display().to_string(),
                })
            }
        };
        let local = sous_racine("LOCALAPPDATA")?;
        let appdata = sous_racine("APPDATA")?;
        let profil = sous_racine("USERPROFILE")?;
        let temporaire = sous_racine("TEMP")?;
        let nom = renseignee(lire, VARIABLE_REGISTRE_ESSAI)
            .map_or_else(|| "essai".to_owned(), |v| v.to_string_lossy().into_owned());
        if nom.is_empty()
            || !nom
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            return Err(ErreurCibles::NomDeCleInvalide(nom));
        }
        Ok(Self {
            programmes: programmes(&local),
            menu_demarrer: menu_par_defaut(&appdata),
            bureau: profil.join("Desktop"),
            temporaire,
            cle_registre: format!(r"{CLE_ESSAIS}\{nom}\Uninstall\36Note"),
            notes: dossiers_des_notes(lire, &appdata),
            essai: Some(Essai {
                charge: renseignee(lire, VARIABLE_CHARGE_ESSAI).map(PathBuf::from),
                echec_avant_echange: renseignee(lire, VARIABLE_ECHEC_ESSAI).is_some_and(|v| v == "1"),
            }),
        })
    }
}

fn programmes(local: &Path) -> PathBuf {
    local.join("Programs").join("36Note")
}

fn menu_par_defaut(appdata: &Path) -> PathBuf {
    appdata
        .join("Microsoft")
        .join("Windows")
        .join("Start Menu")
        .join("Programs")
}

/// Dossiers des notes d'après D-051, **sans rien modifier** : le repère est seulement lu (la
/// règle complète du cœur, `Emplacement::resoudre`, peut achever un changement de dossier
/// interrompu par un renommage : l'installeur ne doit pas le faire).
fn dossiers_des_notes(lire: LireVariable<'_>, appdata: &Path) -> DossiersDesNotes {
    let defaut = appdata.join(NOM_DOSSIER_PAR_DEFAUT);
    let variable = renseignee(lire, VARIABLE_DONNEES).map(PathBuf::from);
    let choisi = lire_repere(&defaut.join(FICHIER_REPERE)).ok().flatten();
    let actuel = variable
        .clone()
        .or_else(|| choisi.clone())
        .unwrap_or_else(|| defaut.clone());
    let mut proteges = vec![defaut];
    proteges.extend(variable);
    proteges.extend(choisi);
    DossiersDesNotes { proteges, actuel }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    fn variables(paires: &[(&str, &str)]) -> HashMap<String, OsString> {
        paires
            .iter()
            .map(|(n, v)| ((*n).to_owned(), OsString::from(*v)))
            .collect()
    }

    fn sans_shell(_: &str) -> Option<String> {
        None
    }

    #[test]
    fn reelles_par_defaut() {
        let v = variables(&[
            ("LOCALAPPDATA", r"C:\Profil\AppData\Local"),
            ("APPDATA", r"C:\Profil\AppData\Roaming"),
            ("USERPROFILE", r"C:\Profil"),
            ("TEMP", r"C:\Profil\AppData\Local\Temp"),
        ]);
        let lire = |n: &str| v.get(n).cloned();
        let c = Cibles::depuis(&lire, &sans_shell).unwrap();
        assert_eq!(
            c.programmes,
            PathBuf::from(r"C:\Profil\AppData\Local\Programs\36Note")
        );
        assert_eq!(
            c.menu_demarrer,
            PathBuf::from(r"C:\Profil\AppData\Roaming\Microsoft\Windows\Start Menu\Programs")
        );
        assert_eq!(c.bureau, PathBuf::from(r"C:\Profil\Desktop"));
        assert_eq!(c.cle_registre, CLE_DESINSTALLATION);
        assert_eq!(c.notes.actuel, PathBuf::from(r"C:\Profil\AppData\Roaming\36Note"));
        assert!(c.essai.is_none());
    }

    #[test]
    fn reelles_dossiers_du_shell_developpes() {
        let v = variables(&[
            ("LOCALAPPDATA", r"C:\Profil\AppData\Local"),
            ("APPDATA", r"C:\Profil\AppData\Roaming"),
            ("USERPROFILE", r"C:\Profil"),
            ("NOTE36_DONNEES", r"E:\Notes inventées"),
        ]);
        let lire = |n: &str| v.get(n).cloned();
        let shell = |n: &str| match n {
            "Desktop" => Some(r"%USERPROFILE%\OneDrive\Bureau".to_owned()),
            "Programs" => Some(r"%INCONNUE%\Menu".to_owned()),
            _ => None,
        };
        let c = Cibles::depuis(&lire, &shell).unwrap();
        assert_eq!(c.bureau, PathBuf::from(r"C:\Profil\OneDrive\Bureau"));
        // Variable inconnue : valeur écartée, dossier par défaut.
        assert!(c.menu_demarrer.ends_with(r"Start Menu\Programs"));
        assert_eq!(c.notes.actuel, PathBuf::from(r"E:\Notes inventées"));
        assert_eq!(c.notes.proteges.len(), 2);
    }

    #[test]
    fn profil_d_essai_complet() {
        let v = variables(&[
            (VARIABLE_PROFIL_ESSAI, r"C:\Essai"),
            ("LOCALAPPDATA", r"C:\Essai\Local"),
            ("APPDATA", r"C:\Essai\Roaming"),
            ("USERPROFILE", r"C:\Essai\Profil"),
            ("TEMP", r"C:\Essai\Temp"),
            (VARIABLE_REGISTRE_ESSAI, "fr130-1"),
            (VARIABLE_ECHEC_ESSAI, "1"),
        ]);
        let lire = |n: &str| v.get(n).cloned();
        let shell = |_: &str| -> Option<String> { panic!("le vrai registre ne doit pas être lu") };
        let c = Cibles::depuis(&lire, &shell).unwrap();
        assert_eq!(c.programmes, PathBuf::from(r"C:\Essai\Local\Programs\36Note"));
        assert_eq!(c.bureau, PathBuf::from(r"C:\Essai\Profil\Desktop"));
        assert_eq!(c.cle_registre, r"Software\36Note-essais\fr130-1\Uninstall\36Note");
        assert!(c.essai.unwrap().echec_avant_echange);
    }

    #[test]
    fn profil_d_essai_incoherent_refuse() {
        let base = [
            (VARIABLE_PROFIL_ESSAI, r"C:\Essai"),
            ("LOCALAPPDATA", r"C:\Essai\Local"),
            ("APPDATA", r"C:\Essai\Roaming"),
            ("USERPROFILE", r"C:\Essai\Profil"),
            ("TEMP", r"C:\Essai\Temp"),
        ];
        for (rang, variable) in ["LOCALAPPDATA", "APPDATA", "USERPROFILE", "TEMP"]
            .iter()
            .enumerate()
        {
            let mut paires = base.to_vec();
            paires[rang + 1] = (variable, r"C:\Profils\Vrai\AppData");
            let v = variables(&paires);
            let lire = |n: &str| v.get(n).cloned();
            assert!(
                matches!(
                    Cibles::depuis(&lire, &sans_shell),
                    Err(ErreurCibles::HorsDuProfil { .. })
                ),
                "{variable} hors du profil"
            );
            let mut paires = base.to_vec();
            paires.remove(rang + 1);
            let v = variables(&paires);
            let lire = |n: &str| v.get(n).cloned();
            assert!(Cibles::depuis(&lire, &sans_shell).is_err(), "{variable} absente");
        }
        let mut paires = base.to_vec();
        paires.push((VARIABLE_REGISTRE_ESSAI, r"..\..\Microsoft"));
        let v = variables(&paires);
        let lire = |n: &str| v.get(n).cloned();
        assert!(matches!(
            Cibles::depuis(&lire, &sans_shell),
            Err(ErreurCibles::NomDeCleInvalide(_))
        ));
    }

    /// Racine d'essai qui contient un vrai profil (dossier portant `NTUSER.DAT`) : refus, que la
    /// ruche soit dans la racine elle-même ou dans un dossier entre la racine et une variable.
    #[test]
    fn racine_contenant_un_vrai_profil_refusee() {
        let racine = std::env::temp_dir().join(format!("36note-cibles-ruche-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&racine);
        let profil = racine.join("Profil inventé");
        for d in ["Local", "Roaming", "Temp"] {
            std::fs::create_dir_all(profil.join(d)).unwrap();
        }
        let chaine = |p: PathBuf| p.to_string_lossy().into_owned();
        let v = variables(&[
            (VARIABLE_PROFIL_ESSAI, &chaine(racine.clone())),
            ("LOCALAPPDATA", &chaine(profil.join("Local"))),
            ("APPDATA", &chaine(profil.join("Roaming"))),
            ("USERPROFILE", &chaine(profil.clone())),
            ("TEMP", &chaine(profil.join("Temp"))),
        ]);
        let lire = |n: &str| v.get(n).cloned();
        assert!(Cibles::depuis(&lire, &sans_shell).is_ok(), "sans ruche : accepté");
        for ruche in [profil.join(RUCHE_DU_PROFIL), racine.join(RUCHE_DU_PROFIL)] {
            std::fs::write(&ruche, b"ruche inventee").unwrap();
            let erreur = Cibles::depuis(&lire, &sans_shell).unwrap_err();
            assert!(matches!(erreur, ErreurCibles::VraiProfil { .. }), "{erreur}");
            assert!(erreur.to_string().contains(RUCHE_DU_PROFIL));
            std::fs::remove_file(&ruche).unwrap();
        }
        std::fs::remove_dir_all(&racine).unwrap();
    }

    #[test]
    fn variables_d_essai_sans_profil_refusees() {
        for variable in [
            VARIABLE_REGISTRE_ESSAI,
            VARIABLE_CHARGE_ESSAI,
            VARIABLE_ECHEC_ESSAI,
        ] {
            let v = variables(&[
                ("LOCALAPPDATA", r"C:\Profil\Local"),
                ("APPDATA", r"C:\Profil\Roaming"),
                (variable, "1"),
            ]);
            let lire = |n: &str| v.get(n).cloned();
            assert_eq!(
                Cibles::depuis(&lire, &sans_shell),
                Err(ErreurCibles::EssaiSansProfil(variable))
            );
        }
    }

    #[test]
    fn developpement_des_variables() {
        let v = variables(&[("A", "x")]);
        let lire = |n: &str| v.get(n).cloned();
        assert_eq!(developper(r"%A%\b", &lire), r"x\b");
        assert_eq!(developper("%B%-%A%", &lire), "%B%-x");
        assert_eq!(developper("50%", &lire), "50%");
        assert_eq!(developper("%%", &lire), "%%");
    }

    #[test]
    fn repere_lu_sans_rien_modifier() {
        let racine = std::env::temp_dir().join(format!("36note-cibles-{}", std::process::id()));
        let appdata = racine.join("Roaming");
        let defaut = appdata.join("36Note");
        let choisi = racine.join("Mes notes inventées");
        std::fs::create_dir_all(&defaut).unwrap();
        std::fs::create_dir_all(&choisi).unwrap();
        let repere = format!(
            "{{\"dossier\": {}}}",
            serde_json_chaine(&choisi.to_string_lossy())
        );
        std::fs::write(defaut.join(FICHIER_REPERE), &repere).unwrap();
        let lire = |_: &str| None;
        let notes = dossiers_des_notes(&lire, &appdata);
        assert_eq!(notes.actuel, choisi);
        assert_eq!(notes.proteges, vec![defaut.clone(), choisi.clone()]);
        assert_eq!(
            std::fs::read_to_string(defaut.join(FICHIER_REPERE)).unwrap(),
            repere
        );
        std::fs::remove_dir_all(&racine).unwrap();
    }

    /// Chaîne JSON d'un chemin Windows (barres obliques inverses doublées).
    fn serde_json_chaine(texte: &str) -> String {
        format!("\"{}\"", texte.replace('\\', "\\\\"))
    }
}
