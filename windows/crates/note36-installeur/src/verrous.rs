//! 36Note ou son connecteur tourne-t-il depuis le dossier installé ?
//!
//! Windows refuse d'ouvrir en écriture un exécutable en cours d'exécution (violation de
//! partage) : c'est le témoin utilisé, sans lister les processus (ce qui demanderait une API
//! système hors de la bibliothèque standard). Rien n'est écrit : le fichier est ouvert puis
//! refermé aussitôt, sans être tronqué. Le témoin `36note.presence` de D-053 n'est pas employé :
//! il vit dans le dossier des notes, que l'installeur ne touche pas, et un autre 36Note (copie
//! portable, autre dossier) peut le tenir sans gêner la mise à jour.

use std::fs::OpenOptions;
use std::path::Path;

use crate::chemins;
use crate::installation::{EXE_APPLICATION, EXE_CONNECTEUR, EXE_DESINSTALLEUR};

/// Programmes du dossier installé qui empêchent de le remplacer s'ils tournent.
pub const SURVEILLES: [&str; 3] = [EXE_APPLICATION, EXE_CONNECTEUR, EXE_DESINSTALLEUR];

/// `ERROR_SHARING_VIOLATION`, `ERROR_LOCK_VIOLATION`.
const CODES_EN_SERVICE: [i32; 2] = [32, 33];

/// Noms des programmes de `dossier` en cours d'exécution, sauf `sauf` (le désinstalleur qui
/// tourne lui-même).
pub fn en_service(dossier: &Path, sauf: Option<&Path>) -> Vec<&'static str> {
    SURVEILLES
        .into_iter()
        .filter(|nom| {
            let chemin = dossier.join(nom);
            if sauf.is_some_and(|s| chemins::cle(s) == chemins::cle(&chemin)) {
                return false;
            }
            match OpenOptions::new().write(true).open(&chemin) {
                Ok(_) => false,
                Err(e) => e
                    .raw_os_error()
                    .is_some_and(|code| CODES_EN_SERVICE.contains(&code)),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn programme_en_cours_detecte() {
        let dossier = std::env::temp_dir().join(format!("36note-verrous-{}", std::process::id()));
        std::fs::create_dir_all(&dossier).unwrap();
        assert!(en_service(&dossier, None).is_empty(), "rien d'installé");
        let systeme = std::env::var_os("SystemRoot").unwrap();
        let ping = Path::new(&systeme).join("System32").join("PING.EXE");
        let exe = dossier.join(EXE_CONNECTEUR);
        std::fs::copy(&ping, &exe).unwrap();
        std::fs::write(dossier.join(EXE_APPLICATION), b"pas un programme").unwrap();
        assert!(en_service(&dossier, None).is_empty(), "rien ne tourne");
        let mut processus = std::process::Command::new(&exe)
            .args(["-n", "30", "127.0.0.1"])
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        std::thread::sleep(std::time::Duration::from_millis(300));
        assert_eq!(en_service(&dossier, None), vec![EXE_CONNECTEUR]);
        assert!(en_service(&dossier, Some(&exe)).is_empty(), "sauf lui-même");
        processus.kill().unwrap();
        processus.wait().unwrap();
        assert!(en_service(&dossier, None).is_empty());
        assert_eq!(
            std::fs::read(dossier.join(EXE_APPLICATION)).unwrap(),
            b"pas un programme",
            "jamais tronqué"
        );
        std::fs::remove_dir_all(&dossier).unwrap();
    }
}
