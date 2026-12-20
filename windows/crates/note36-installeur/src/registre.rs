//! Entrée « Applications installées » (clé `Uninstall\36Note` de `HKCU`), derrière le trait
//! [`Registre`] : la vraie clé, une clé d'essai sous `HKCU\Software\36Note-essais`, ou une
//! mémoire (tests unitaires). Accès au registre par `windows-registry` (API sûre de Microsoft).

use std::path::{Path, PathBuf};

use crate::installation::EXE_DESINSTALLEUR;

/// Valeurs de l'entrée, comme `installer.ps1` les écrivait (D-012), la commande de
/// désinstallation visant désormais `desinstaller.exe`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entree {
    pub nom: String,
    pub version: String,
    pub editeur: String,
    pub emplacement: PathBuf,
    pub icone: String,
    pub desinstaller: String,
    pub desinstaller_silencieux: String,
    /// Taille des fichiers installés, en Kio (arrondie au-dessus).
    pub taille_kio: u32,
}

impl Entree {
    /// Entrée d'une installation dans `dossier`.
    pub fn pour(dossier: &Path, version: &str, taille_octets: u64) -> Self {
        let exe = dossier.join(crate::installation::EXE_APPLICATION);
        let desinstalleur = dossier.join(EXE_DESINSTALLEUR);
        let commande = format!("\"{}\" --desinstaller", desinstalleur.display());
        Self {
            nom: "36Note".to_owned(),
            version: version.to_owned(),
            editeur: "36Note".to_owned(),
            emplacement: dossier.to_path_buf(),
            icone: format!("{},0", exe.display()),
            desinstaller_silencieux: format!("{commande} --silencieux"),
            desinstaller: commande,
            taille_kio: u32::try_from(taille_octets.div_ceil(1024)).unwrap_or(u32::MAX),
        }
    }
}

/// Lieu où l'entrée est écrite.
pub trait Registre: Send + Sync {
    /// Crée ou remplace l'entrée.
    fn ecrire(&self, entree: &Entree) -> Result<(), String>;
    /// `InstallLocation` de l'entrée existante ; `Ok(None)` s'il n'y a pas d'entrée.
    fn emplacement(&self) -> Result<Option<PathBuf>, String>;
    /// Retire l'entrée (rien à faire si elle n'existe pas).
    fn supprimer(&self) -> Result<(), String>;
}

/// Une clé sous `HKCU`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegistreWindows {
    cle: String,
}

impl RegistreWindows {
    /// Clé `cle`, relative à `HKCU` (vraie clé ou clé d'essai, voir `Cibles::cle_registre`).
    pub fn new(cle: impl Into<String>) -> Self {
        Self { cle: cle.into() }
    }
}

#[cfg(windows)]
mod windows {
    use std::path::PathBuf;

    use windows_registry::CURRENT_USER;

    use super::{Entree, Registre, RegistreWindows};

    /// `HRESULT` de `ERROR_FILE_NOT_FOUND` : clé ou valeur absente.
    const ABSENT: i32 = 0x8007_0002_u32 as i32;

    impl Registre for RegistreWindows {
        fn ecrire(&self, e: &Entree) -> Result<(), String> {
            let cle = CURRENT_USER.create(&self.cle).map_err(|x| x.to_string())?;
            let chaines = [
                ("DisplayName", e.nom.clone()),
                ("DisplayVersion", e.version.clone()),
                ("Publisher", e.editeur.clone()),
                ("InstallLocation", e.emplacement.display().to_string()),
                ("DisplayIcon", e.icone.clone()),
                ("UninstallString", e.desinstaller.clone()),
                ("QuietUninstallString", e.desinstaller_silencieux.clone()),
            ];
            for (nom, valeur) in chaines {
                cle.set_string(nom, valeur).map_err(|x| x.to_string())?;
            }
            for (nom, valeur) in [("NoModify", 1), ("NoRepair", 1), ("EstimatedSize", e.taille_kio)] {
                cle.set_u32(nom, valeur).map_err(|x| x.to_string())?;
            }
            Ok(())
        }

        fn emplacement(&self) -> Result<Option<PathBuf>, String> {
            let cle = match CURRENT_USER.open(&self.cle) {
                Ok(cle) => cle,
                Err(e) if e.code().0 == ABSENT => return Ok(None),
                Err(e) => return Err(e.to_string()),
            };
            match cle.get_string("InstallLocation") {
                Ok(v) => Ok(Some(PathBuf::from(v))),
                Err(e) if e.code().0 == ABSENT => Ok(Some(PathBuf::new())),
                Err(e) => Err(e.to_string()),
            }
        }

        fn supprimer(&self) -> Result<(), String> {
            match CURRENT_USER.remove_tree(&self.cle) {
                Ok(()) => Ok(()),
                Err(e) if e.code().0 == ABSENT => Ok(()),
                Err(e) => Err(e.to_string()),
            }
        }
    }

    /// Valeur brute (non développée) d'un dossier de `User Shell Folders` ; lecture seule.
    pub fn lire_dossier_shell(nom: &str) -> Option<String> {
        CURRENT_USER
            .open(crate::cibles::CLE_DOSSIERS_SHELL)
            .ok()?
            .get_string(nom)
            .ok()
    }
}

#[cfg(windows)]
pub use windows::lire_dossier_shell;

/// Hors de Windows : aucun registre (la crate ne sert que sous Windows).
#[cfg(not(windows))]
pub fn lire_dossier_shell(_nom: &str) -> Option<String> {
    None
}

#[cfg(not(windows))]
impl Registre for RegistreWindows {
    fn ecrire(&self, _: &Entree) -> Result<(), String> {
        Err("registre de Windows absent".to_owned())
    }
    fn emplacement(&self) -> Result<Option<PathBuf>, String> {
        Ok(None)
    }
    fn supprimer(&self) -> Result<(), String> {
        Ok(())
    }
}

/// Registre en mémoire, pour les tests unitaires.
#[cfg(test)]
#[derive(Debug, Default)]
pub struct RegistreMemoire(pub std::sync::Mutex<Option<Entree>>);

#[cfg(test)]
impl Registre for RegistreMemoire {
    fn ecrire(&self, entree: &Entree) -> Result<(), String> {
        *self.0.lock().map_err(|e| e.to_string())? = Some(entree.clone());
        Ok(())
    }
    fn emplacement(&self) -> Result<Option<PathBuf>, String> {
        Ok(self
            .0
            .lock()
            .map_err(|e| e.to_string())?
            .as_ref()
            .map(|e| e.emplacement.clone()))
    }
    fn supprimer(&self) -> Result<(), String> {
        *self.0.lock().map_err(|e| e.to_string())? = None;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valeurs_de_l_entree() {
        let dossier = PathBuf::from(r"C:\Profil\AppData\Local\Programs\36Note");
        let e = Entree::pour(&dossier, "0.1.0", 2049);
        assert_eq!(e.nom, "36Note");
        assert_eq!(e.version, "0.1.0");
        assert_eq!(e.icone, format!(r"{}\36note.exe,0", dossier.display()));
        assert_eq!(
            e.desinstaller,
            format!(r#""{}\desinstaller.exe" --desinstaller"#, dossier.display())
        );
        assert_eq!(
            e.desinstaller_silencieux,
            format!("{} --silencieux", e.desinstaller)
        );
        assert_eq!(e.taille_kio, 3);
    }

    /// Écriture, lecture et suppression dans une clé d'essai de `HKCU` (jamais la vraie).
    #[cfg(windows)]
    #[test]
    fn cle_d_essai_ecrite_lue_supprimee() {
        use windows_registry::CURRENT_USER;
        let nom = format!(
            r"{}\tests-unitaires-{}",
            crate::cibles::CLE_ESSAIS,
            std::process::id()
        );
        let registre = RegistreWindows::new(format!(r"{nom}\Uninstall\36Note"));
        assert_eq!(registre.emplacement(), Ok(None));
        let dossier = PathBuf::from(r"C:\Essai inventé\36Note");
        let entree = Entree::pour(&dossier, "9.9.9", 10_000);
        registre.ecrire(&entree).unwrap();
        assert_eq!(registre.emplacement(), Ok(Some(dossier)));
        let cle = CURRENT_USER.open(&registre.cle).unwrap();
        assert_eq!(cle.get_string("DisplayName").unwrap(), "36Note");
        assert_eq!(cle.get_string("DisplayVersion").unwrap(), "9.9.9");
        assert_eq!(cle.get_u32("EstimatedSize").unwrap(), 10);
        assert_eq!(cle.get_u32("NoModify").unwrap(), 1);
        drop(cle);
        registre.supprimer().unwrap();
        assert_eq!(registre.emplacement(), Ok(None));
        registre.supprimer().unwrap();
        CURRENT_USER.remove_tree(&nom).unwrap();
        // La racine des essais n'est retirée que vide (d'autres essais peuvent tourner).
        if let Ok(racine) = CURRENT_USER.open(crate::cibles::CLE_ESSAIS)
            && racine.keys().map(|k| k.count()).unwrap_or(1) == 0
        {
            drop(racine);
            let _ = CURRENT_USER.remove_tree(crate::cibles::CLE_ESSAIS);
        }
    }
}
