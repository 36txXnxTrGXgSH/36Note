//! Fichiers posés dans le dossier des programmes : les deux programmes (embarqués par
//! `build.rs`, ou pris dans un dossier d'essai), le `LISEZ-MOI.txt` de l'installation et
//! l'installeur lui-même, copié en `desinstaller.exe`.

use std::borrow::Cow;
use std::path::{Path, PathBuf};

use crate::installation::{EXE_APPLICATION, EXE_CONNECTEUR, EXE_DESINSTALLEUR, LISEZ_MOI};

/// Texte du `LISEZ-MOI.txt` installé.
const TEXTE_LISEZ_MOI: &[u8] = include_bytes!("../ressources/LISEZ-MOI.txt");

/// D'où viennent les octets d'un fichier.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    Octets(Cow<'static, [u8]>),
    Fichier(PathBuf),
}

/// Un fichier à poser, sous son nom installé.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fichier {
    pub nom: &'static str,
    pub source: Source,
}

/// L'ensemble des fichiers à poser.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Charge {
    pub fichiers: Vec<Fichier>,
}

/// Programmes embarqués à la compilation (`NOTE36_BINAIRES`, voir `build.rs`).
#[cfg(binaires_embarques)]
fn programmes_embarques() -> Option<[&'static [u8]; 2]> {
    Some([
        include_bytes!(concat!(env!("OUT_DIR"), "/36note.exe")),
        include_bytes!(concat!(env!("OUT_DIR"), "/36note-mcp.exe")),
    ])
}

/// Construction de développement : aucun programme embarqué.
#[cfg(not(binaires_embarques))]
fn programmes_embarques() -> Option<[&'static [u8]; 2]> {
    None
}

impl Charge {
    /// Les programmes embarqués ; `None` dans une construction de développement.
    pub fn embarquee(installeur: &Path) -> Option<Self> {
        let [application, connecteur] = programmes_embarques()?;
        Some(Self::avec(
            Source::Octets(Cow::Borrowed(application)),
            Source::Octets(Cow::Borrowed(connecteur)),
            installeur,
        ))
    }

    /// Les programmes du dossier `dossier` (essais seulement).
    pub fn depuis_dossier(dossier: &Path, installeur: &Path) -> Self {
        Self::avec(
            Source::Fichier(dossier.join(EXE_APPLICATION)),
            Source::Fichier(dossier.join(EXE_CONNECTEUR)),
            installeur,
        )
    }

    fn avec(application: Source, connecteur: Source, installeur: &Path) -> Self {
        Self {
            fichiers: vec![
                Fichier {
                    nom: EXE_APPLICATION,
                    source: application,
                },
                Fichier {
                    nom: EXE_CONNECTEUR,
                    source: connecteur,
                },
                Fichier {
                    nom: LISEZ_MOI,
                    source: Source::Octets(Cow::Borrowed(TEXTE_LISEZ_MOI)),
                },
                Fichier {
                    nom: EXE_DESINSTALLEUR,
                    source: Source::Fichier(installeur.to_path_buf()),
                },
            ],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quatre_fichiers_dans_l_ordre() {
        let c = Charge::depuis_dossier(Path::new(r"C:\Essai"), Path::new(r"C:\Setup.exe"));
        let noms: Vec<_> = c.fichiers.iter().map(|f| f.nom).collect();
        assert_eq!(
            noms,
            vec![
                "36note.exe",
                "36note-mcp.exe",
                "LISEZ-MOI.txt",
                "desinstaller.exe"
            ]
        );
        assert_eq!(
            c.fichiers[3].source,
            Source::Fichier(PathBuf::from(r"C:\Setup.exe"))
        );
    }

    #[test]
    fn lisez_moi_sans_chemin_du_poste_et_qui_rassure_sur_les_notes() {
        let texte = String::from_utf8(TEXTE_LISEZ_MOI.to_vec()).unwrap();
        assert!(texte.contains("%APPDATA%\\36Note"));
        assert!(texte.contains("desinstaller.exe"));
        assert!(!texte.contains(":\\AI"), "aucun chemin du poste");
        assert!(!texte.contains("installer.ps1"), "plus de scripts");
    }

    #[cfg(not(binaires_embarques))]
    #[test]
    fn construction_de_developpement_sans_programmes() {
        assert_eq!(Charge::embarquee(Path::new("x.exe")), None);
    }
}
