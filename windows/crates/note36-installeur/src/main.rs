//! `36note-installeur` : installeur de 36Note en un seul exécutable (FR-130, D-056), publié
//! sous le nom `36Note-Setup-<version>.exe` et copié dans le dossier installé sous le nom
//! `desinstaller.exe`.
//!
//! - sans argument : fenêtre d'installation ; lancé depuis un dossier installé (le
//!   `desinstaller.exe`), fenêtre de désinstallation ;
//! - `--silencieux [--sans-bureau]` : installation sans fenêtre ;
//! - `--desinstaller [--silencieux]` : désinstallation du dossier de l'exécutable ;
//! - `--version`, `--aide`.
//!
//! Codes de sortie : 0 réussite, 1 échec (message sur la sortie d'erreur), 2 arguments
//! invalides. Essais : voir `cibles.rs` (profil factice, `NOTE36_ESSAI_PROFIL`).

// Pas de console noire derrière la fenêtre en version publiée.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

mod arguments;
mod charge;
mod chemins;
mod cibles;
mod fenetre;
mod installation;
mod raccourci;
mod registre;
mod theme;
mod verrous;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use arguments::{AIDE, Action};
use charge::Charge;
use cibles::Cibles;
use installation::{ErreurInstallation, Options};
use registre::RegistreWindows;

fn main() -> ExitCode {
    let action = match arguments::analyser(std::env::args_os().skip(1)) {
        Ok(action) => action,
        Err(message) => {
            eprintln!("{message}\n\n{AIDE}");
            return ExitCode::from(2);
        }
    };
    match action {
        Action::Version => {
            println!("36note-installeur {}", note36_core::VERSION);
            return ExitCode::SUCCESS;
        }
        Action::Aide => {
            println!("{AIDE}");
            return ExitCode::SUCCESS;
        }
        Action::Installer { .. } | Action::Desinstaller { .. } => {}
    }
    let exe_courant = match std::env::current_exe() {
        Ok(exe) => exe,
        Err(e) => return echec(&format!("chemin de ce programme introuvable : {e}")),
    };
    let cibles = Cibles::depuis_systeme().map_err(|e| e.to_string());
    if let Ok(c) = &cibles {
        installation::purger_temporaires(&c.temporaire);
        // Repli du désinstalleur quand le dossier temporaire est sur un autre disque.
        if let Some(voisinage) = c.programmes.parent() {
            installation::purger_temporaires(voisinage);
        }
    }
    let installe_ici = installation::installation_de(&exe_courant);

    match action {
        Action::Installer {
            silencieux: true,
            bureau,
        } => {
            if let Some(dossier) = installe_ici {
                return echec(&format!(
                    "ce programme est le désinstalleur de « {} » : pour mettre à jour, lancez le nouveau 36Note-Setup.exe",
                    dossier.display()
                ));
            }
            let cibles = match cibles {
                Ok(c) => c,
                Err(e) => return echec(&e),
            };
            installer_en_silence(&cibles, &exe_courant, bureau)
        }
        Action::Desinstaller { silencieux: true } => {
            let cibles = match cibles {
                Ok(c) => c,
                Err(e) => return echec(&e),
            };
            desinstaller_en_silence(&cibles, &exe_courant)
        }
        Action::Installer { .. } | Action::Desinstaller { .. } => {
            let demande = match (action, installe_ici) {
                (Action::Installer { .. }, None) => fenetre::Demande::Installer,
                (_, Some(dossier)) => fenetre::Demande::Desinstaller { dossier },
                (_, None) => fenetre::Demande::Desinstaller {
                    dossier: dossier_de(&exe_courant),
                },
            };
            let charge = cibles.as_ref().ok().and_then(|c| charge_pour(c, &exe_courant));
            if let fenetre::Demande::Desinstaller { dossier } = &demande
                && !dossier.join(installation::TEMOIN).is_file()
            {
                let message = ErreurInstallation::PasUneInstallation(dossier.clone()).to_string();
                return lancer_fenetre(demande, Err(message), charge, exe_courant);
            }
            lancer_fenetre(demande, cibles, charge, exe_courant)
        }
        Action::Version | Action::Aide => ExitCode::SUCCESS,
    }
}

fn lancer_fenetre(
    demande: fenetre::Demande,
    cibles: Result<Cibles, String>,
    charge: Option<Charge>,
    exe_courant: PathBuf,
) -> ExitCode {
    match fenetre::ouvrir(demande, cibles, charge, exe_courant) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => echec(&format!("fenêtre impossible à ouvrir : {e}")),
    }
}

fn dossier_de(exe: &Path) -> PathBuf {
    exe.parent().map(Path::to_path_buf).unwrap_or_default()
}

/// Les fichiers à installer : ceux du dossier d'essai, sinon les programmes embarqués.
fn charge_pour(cibles: &Cibles, exe_courant: &Path) -> Option<Charge> {
    match cibles.essai.as_ref().and_then(|e| e.charge.as_ref()) {
        Some(dossier) => Some(Charge::depuis_dossier(dossier, exe_courant)),
        None => Charge::embarquee(exe_courant),
    }
}

fn echec(message: &str) -> ExitCode {
    eprintln!("Échec : {message}.");
    ExitCode::FAILURE
}

fn installer_en_silence(cibles: &Cibles, exe_courant: &Path, bureau: bool) -> ExitCode {
    let Some(charge) = charge_pour(cibles, exe_courant) else {
        return echec(&format!(
            "installation impossible : {}",
            ErreurInstallation::ChargeAbsente
        ));
    };
    let options = Options {
        bureau,
        echec_avant_echange: cibles.essai.as_ref().is_some_and(|e| e.echec_avant_echange),
    };
    let registre = RegistreWindows::new(cibles.cle_registre.clone());
    match installation::installer(cibles, &registre, &charge, options) {
        Ok(bilan) => {
            for ligne in bilan.lignes().into_iter().chain(bilan.manque()) {
                println!("{ligne}");
            }
            ExitCode::SUCCESS
        }
        Err(e) => echec(&format!("installation impossible : {e}")),
    }
}

fn desinstaller_en_silence(cibles: &Cibles, exe_courant: &Path) -> ExitCode {
    let registre = RegistreWindows::new(cibles.cle_registre.clone());
    let dossier = dossier_de(exe_courant);
    match installation::desinstaller(cibles, &registre, &dossier, Some(exe_courant)) {
        Ok(bilan) => {
            for ligne in bilan.lignes() {
                println!("{ligne}");
            }
            ExitCode::SUCCESS
        }
        Err(e) => echec(&format!("désinstallation impossible : {e}")),
    }
}
