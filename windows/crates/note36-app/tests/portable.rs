//! Version portable (FR-131, D-056) : le vrai exécutable, copié dans un dossier « clé USB »
//! temporaire et lancé avec un **profil factice** (`APPDATA`, `LOCALAPPDATA`, `USERPROFILE`
//! redirigés), se ferme seul après quelques secondes ; on liste ensuite les fichiers créés.
//!
//! Seulement avec la fonction `portable` (`cargo test --features portable`). Une fenêtre
//! s'ouvre brièvement à chaque essai.

#![cfg(all(windows, feature = "portable"))]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, SystemTime};

/// Un banc : `<temp>\36note-fr131-…\{Cle-USB, Profil\{Roaming, Local, Utilisateur}}`.
struct Banc {
    racine: PathBuf,
}

impl Banc {
    fn nouveau(nom: &str) -> Self {
        let unique = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let racine = std::env::temp_dir().join(format!("36note-fr131-{nom}-{}-{unique}", std::process::id()));
        for d in ["Cle-USB", "Profil/Roaming", "Profil/Local", "Profil/Utilisateur"] {
            std::fs::create_dir_all(racine.join(d)).unwrap();
        }
        let banc = Self { racine };
        std::fs::copy(env!("CARGO_BIN_EXE_36note"), banc.exe()).unwrap();
        banc
    }

    fn cle(&self) -> PathBuf {
        self.racine.join("Cle-USB")
    }

    fn exe(&self) -> PathBuf {
        self.cle().join("36Note-Portable-0.1.0.exe")
    }

    fn profil(&self) -> PathBuf {
        self.racine.join("Profil")
    }

    /// Lance l'exe portable (profil factice, fermeture automatique) et attend sa fin.
    fn lancer(&self, arguments: &[&str]) {
        let profil = self.profil();
        let mut enfant = Command::new(self.exe())
            .args(arguments)
            .current_dir(self.cle())
            .env("APPDATA", profil.join("Roaming"))
            .env("LOCALAPPDATA", profil.join("Local"))
            .env("USERPROFILE", profil.join("Utilisateur"))
            .env_remove("NOTE36_DONNEES")
            .env_remove("NOTE36_BILAN_DOSSIER")
            .env("NOTE36_FERMER_APRES", "2")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let debut = Instant::now();
        loop {
            if let Some(statut) = enfant.try_wait().unwrap() {
                assert!(statut.success(), "36Note portable : {statut}");
                return;
            }
            if debut.elapsed() > Duration::from_secs(90) {
                // Seulement le processus lancé par ce test.
                let _ = enfant.kill();
                let _ = enfant.wait();
                panic!("36Note portable ne s'est pas fermé seul");
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}

impl Drop for Banc {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.racine);
    }
}

/// Tous les fichiers et dossiers sous `racine`, chemins relatifs (`/`) triés.
fn fichiers(racine: &Path) -> Vec<String> {
    let mut liste = Vec::new();
    let mut pile = vec![racine.to_path_buf()];
    while let Some(d) = pile.pop() {
        for entree in std::fs::read_dir(&d).unwrap().flatten() {
            let chemin = entree.path();
            let relatif = chemin
                .strip_prefix(racine)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            if chemin.is_dir() {
                liste.push(format!("{relatif}/"));
                pile.push(chemin);
            } else {
                liste.push(relatif);
            }
        }
    }
    liste.sort();
    liste
}

/// Le dossier par défaut d'eframe (`%APPDATA%\36Note\data`, trouvé par Windows et non par la
/// variable) : seulement regardé (existence, date), jamais ouvert ni modifié.
fn etat_eframe_par_defaut() -> Option<SystemTime> {
    let roaming = std::env::var_os("APPDATA")?;
    std::fs::metadata(Path::new(&roaming).join("36Note").join("data"))
        .and_then(|m| m.modified())
        .ok()
}

fn verifier_rien_hors_de_36note_donnees(banc: &Banc) {
    assert_eq!(
        fichiers(&banc.profil()),
        vec!["Local/", "Roaming/", "Utilisateur/"]
    );
    let a_cote: Vec<String> = fichiers(&banc.cle())
        .into_iter()
        .filter(|f| f == "36Note-donnees/" || !f.starts_with("36Note-donnees/"))
        .collect();
    assert_eq!(a_cote, vec!["36Note-Portable-0.1.0.exe", "36Note-donnees/"]);
}

#[test]
fn vue_complete_puis_rapide_tout_dans_36note_donnees() {
    let avant = etat_eframe_par_defaut();
    let banc = Banc::nouveau("deux-vues");
    banc.lancer(&[]);
    banc.lancer(&["--rapide"]);

    verifier_rien_hors_de_36note_donnees(&banc);
    let donnees = fichiers(&banc.cle().join("36Note-donnees"));
    eprintln!("36Note-donnees : {donnees:?}");
    // État et taille des fenêtres d'eframe, une par vue, et présence (D-053).
    for attendu in [
        "interface/complete.ron",
        "interface/rapide.ron",
        "36note.presence",
    ] {
        assert!(
            donnees.iter().any(|f| f == attendu),
            "{attendu} absent de {donnees:?}"
        );
    }
    assert_eq!(
        etat_eframe_par_defaut(),
        avant,
        "eframe a écrit dans son dossier par défaut"
    );
}

#[test]
fn dossier_en_lecture_seule_rien_n_est_ecrit_ailleurs() {
    let avant = etat_eframe_par_defaut();
    let banc = Banc::nouveau("lecture-seule");
    // Un fichier occupe la place du dossier : il ne peut être ni créé ni écrit.
    std::fs::write(banc.cle().join("36Note-donnees"), b"").unwrap();
    banc.lancer(&["--rapide"]);
    assert_eq!(
        fichiers(&banc.profil()),
        vec!["Local/", "Roaming/", "Utilisateur/"]
    );
    assert_eq!(
        fichiers(&banc.cle()),
        vec!["36Note-Portable-0.1.0.exe", "36Note-donnees"]
    );
    assert_eq!(
        etat_eframe_par_defaut(),
        avant,
        "eframe a écrit dans son dossier par défaut"
    );
}

#[test]
fn version_annonce_portable() {
    let sortie = Command::new(env!("CARGO_BIN_EXE_36note"))
        .arg("--version")
        .output()
        .unwrap();
    let texte = String::from_utf8_lossy(&sortie.stdout);
    assert_eq!(
        texte.trim(),
        format!("36note {} portable", env!("CARGO_PKG_VERSION"))
    );
}
