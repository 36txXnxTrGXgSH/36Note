//! Essai de bout en bout de l'exécutable `36note-installeur` (construction de développement)
//! dans un **profil factice** : `LOCALAPPDATA`, `APPDATA`, `USERPROFILE` et `TEMP` redirigés
//! sous un dossier temporaire, `NOTE36_ESSAI_PROFIL` posé, clé de registre d'essai sous
//! `HKCU\Software\36Note-essais\<nom unique>` (retirée à la fin), programmes factices (copies de
//! `PING.EXE`) fournis par `NOTE36_ESSAI_CHARGE`. Rien de la vraie installation n'est touché.
//! L'essai de l'installeur publié (programmes embarqués) : `installation/essais/essais-installeur-exe.ps1`.

#![cfg(windows)]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};

use windows_registry::CURRENT_USER;

const EXE: &str = env!("CARGO_BIN_EXE_36note-installeur");
const CLE_ESSAIS: &str = r"Software\36Note-essais";

struct Profil {
    racine: PathBuf,
    nom_cle: String,
}

fn ping() -> PathBuf {
    Path::new(&std::env::var_os("SystemRoot").unwrap())
        .join("System32")
        .join("PING.EXE")
}

impl Profil {
    fn new(nom: &str) -> Self {
        let nom_cle = format!("integration-{nom}-{}", std::process::id());
        let racine = std::env::temp_dir().join(format!("36note-profil-factice-{nom}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&racine);
        for d in ["Local", "Roaming", "Utilisateur", "Temp", "charge"] {
            fs::create_dir_all(racine.join(d)).unwrap();
        }
        let notes = racine.join("Roaming").join("36Note");
        fs::create_dir_all(notes.join("images")).unwrap();
        fs::write(
            notes.join("36note.json"),
            r#"{"items":[{"id":"note-inventee","title":"Essai"}]}"#,
        )
        .unwrap();
        fs::write(notes.join("images").join("image-inventee.img"), "chiffre-invente").unwrap();
        for nom in ["36note.exe", "36note-mcp.exe"] {
            fs::copy(ping(), racine.join("charge").join(nom)).unwrap();
        }
        Self { racine, nom_cle }
    }

    fn commande(&self, exe: &Path) -> Command {
        let mut c = Command::new(exe);
        c.env("NOTE36_ESSAI_PROFIL", &self.racine)
            .env("LOCALAPPDATA", self.racine.join("Local"))
            .env("APPDATA", self.racine.join("Roaming"))
            .env("USERPROFILE", self.racine.join("Utilisateur"))
            .env("TEMP", self.racine.join("Temp"))
            .env("TMP", self.racine.join("Temp"))
            .env("NOTE36_ESSAI_REGISTRE", &self.nom_cle)
            .env("NOTE36_ESSAI_CHARGE", self.racine.join("charge"))
            .env_remove("NOTE36_DONNEES")
            .env_remove("NOTE36_ESSAI_ECHEC_AVANT_ECHANGE")
            .stdin(Stdio::null());
        c
    }

    fn lancer(&self, exe: &Path, arguments: &[&str]) -> Output {
        self.commande(exe).args(arguments).output().unwrap()
    }

    fn programmes(&self) -> PathBuf {
        self.racine.join("Local").join("Programs").join("36Note")
    }

    fn menu(&self) -> PathBuf {
        self.racine.join(r"Roaming\Microsoft\Windows\Start Menu\Programs")
    }

    fn bureau(&self) -> PathBuf {
        self.racine.join("Utilisateur").join("Desktop")
    }

    fn notes(&self) -> PathBuf {
        self.racine.join("Roaming").join("36Note")
    }

    fn cle(&self) -> String {
        format!(r"{CLE_ESSAIS}\{}\Uninstall\36Note", self.nom_cle)
    }
}

impl Drop for Profil {
    fn drop(&mut self) {
        let _ = CURRENT_USER.remove_tree(format!(r"{CLE_ESSAIS}\{}", self.nom_cle));
        if let Ok(racine) = CURRENT_USER.open(CLE_ESSAIS)
            && racine.keys().map(|k| k.count()).unwrap_or(1) == 0
        {
            drop(racine);
            let _ = CURRENT_USER.remove_tree(CLE_ESSAIS);
        }
        let _ = fs::remove_dir_all(&self.racine);
    }
}

fn empreinte(dossier: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    fn parcourir(base: &Path, dossier: &Path, sortie: &mut BTreeMap<PathBuf, Vec<u8>>) {
        for entree in fs::read_dir(dossier).unwrap() {
            let chemin = entree.unwrap().path();
            if chemin.is_dir() {
                parcourir(base, &chemin, sortie);
            } else {
                sortie.insert(
                    chemin.strip_prefix(base).unwrap().to_path_buf(),
                    fs::read(&chemin).unwrap(),
                );
            }
        }
    }
    let mut sortie = BTreeMap::new();
    parcourir(dossier, dossier, &mut sortie);
    sortie
}

fn texte(sortie: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&sortie.stdout),
        String::from_utf8_lossy(&sortie.stderr)
    )
}

fn arreter(mut p: Child) {
    let _ = p.kill();
    let _ = p.wait();
}

#[test]
fn installation_mise_a_jour_refus_et_desinstallation_dans_un_profil_factice() {
    let p = Profil::new("complet");
    let notes = empreinte(&p.notes());
    let exe = PathBuf::from(EXE);

    // --- Installation silencieuse.
    let r = p.lancer(&exe, &["--silencieux"]);
    assert!(r.status.success(), "installation : {}", texte(&r));
    assert!(texte(&r).contains("installé dans"));
    for nom in [
        "36note.exe",
        "36note-mcp.exe",
        "LISEZ-MOI.txt",
        "desinstaller.exe",
        ".36note-installation",
    ] {
        assert!(p.programmes().join(nom).is_file(), "installé : {nom}");
    }
    assert_eq!(
        fs::read(p.programmes().join("desinstaller.exe")).unwrap(),
        fs::read(&exe).unwrap(),
        "le désinstalleur est l'installeur lui-même"
    );
    for dossier in [p.menu(), p.bureau()] {
        for nom in ["36Note.lnk", "36Note Rapide.lnk"] {
            assert!(dossier.join(nom).is_file(), "{nom} dans {}", dossier.display());
        }
    }
    let cle = CURRENT_USER.open(p.cle()).unwrap();
    assert_eq!(cle.get_string("DisplayName").unwrap(), "36Note");
    assert_eq!(
        cle.get_string("DisplayVersion").unwrap(),
        env!("CARGO_PKG_VERSION")
    );
    assert_eq!(cle.get_string("Publisher").unwrap(), "36Note");
    assert_eq!(
        PathBuf::from(cle.get_string("InstallLocation").unwrap()),
        p.programmes()
    );
    assert!(cle.get_string("DisplayIcon").unwrap().ends_with(r"\36note.exe,0"));
    assert!(
        cle.get_string("UninstallString")
            .unwrap()
            .ends_with(r#"\desinstaller.exe" --desinstaller"#)
    );
    assert!(
        cle.get_string("QuietUninstallString")
            .unwrap()
            .ends_with("--desinstaller --silencieux")
    );
    assert_eq!(cle.get_u32("NoModify").unwrap(), 1);
    assert_eq!(cle.get_u32("NoRepair").unwrap(), 1);
    assert!(cle.get_u32("EstimatedSize").unwrap() > 0);
    drop(cle);
    assert_eq!(empreinte(&p.notes()), notes, "notes intactes après installation");

    // --- 36Note ouvert : mise à jour et désinstallation refusées, rien de changé.
    let avant = empreinte(&p.programmes());
    let ouvert = Command::new(p.programmes().join("36note.exe"))
        .args(["-n", "30", "127.0.0.1"])
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    std::thread::sleep(std::time::Duration::from_millis(300));
    let r = p.lancer(&exe, &["--silencieux"]);
    let r2 = p.lancer(
        &p.programmes().join("desinstaller.exe"),
        &["--desinstaller", "--silencieux"],
    );
    arreter(ouvert);
    assert_eq!(r.status.code(), Some(1), "{}", texte(&r));
    assert!(texte(&r).contains("ouvert"), "{}", texte(&r));
    assert_eq!(r2.status.code(), Some(1), "{}", texte(&r2));
    assert_eq!(empreinte(&p.programmes()), avant);

    // --- Échec simulé avant l'échange : rien de changé.
    let r = p
        .commande(&exe)
        .arg("--silencieux")
        .env("NOTE36_ESSAI_ECHEC_AVANT_ECHANGE", "1")
        .output()
        .unwrap();
    assert_eq!(r.status.code(), Some(1));
    assert!(texte(&r).contains("annulée"), "{}", texte(&r));
    assert_eq!(empreinte(&p.programmes()), avant);

    // --- Mise à jour par-dessus : programme abîmé remplacé, fichier de l'utilisateur gardé.
    fs::write(p.programmes().join("36note-mcp.exe"), b"abime").unwrap();
    fs::write(p.programmes().join("garde.txt"), "à moi").unwrap();
    let r = p.lancer(&exe, &["--silencieux", "--sans-bureau"]);
    assert!(r.status.success(), "mise à jour : {}", texte(&r));
    assert!(texte(&r).contains("mis à jour"));
    assert_eq!(
        fs::read(p.programmes().join("36note-mcp.exe")).unwrap(),
        fs::read(ping()).unwrap()
    );
    assert!(p.programmes().join("garde.txt").is_file());
    assert!(
        p.bureau().join("36Note.lnk").is_file(),
        "raccourcis du bureau gardés"
    );
    fs::remove_file(p.programmes().join("garde.txt")).unwrap();

    // --- Le désinstalleur ne sert pas à installer.
    let r = p.lancer(&p.programmes().join("desinstaller.exe"), &["--silencieux"]);
    assert_eq!(r.status.code(), Some(1));
    assert!(texte(&r).contains("désinstalleur"), "{}", texte(&r));

    // --- Désinstallation par le désinstalleur installé.
    let r = p.lancer(
        &p.programmes().join("desinstaller.exe"),
        &["--desinstaller", "--silencieux"],
    );
    assert!(r.status.success(), "désinstallation : {}", texte(&r));
    assert!(texte(&r).contains("conservées"));
    assert!(texte(&r).contains(&p.notes().display().to_string()));
    assert!(!p.programmes().exists(), "dossier des programmes retiré");
    for dossier in [p.menu(), p.bureau()] {
        assert_eq!(fs::read_dir(&dossier).unwrap().count(), 0, "raccourcis retirés");
    }
    assert!(CURRENT_USER.open(p.cle()).is_err(), "entrée retirée");
    assert_eq!(empreinte(&p.notes()), notes, "notes intactes à la fin");

    // --- Le désinstalleur déplacé dans le dossier temporaire est effacé au lancement suivant.
    std::thread::sleep(std::time::Duration::from_millis(300));
    let r = p.lancer(&exe, &["--version"]);
    assert!(r.status.success());
    let r = p.lancer(&exe, &["--desinstaller", "--silencieux"]);
    assert_eq!(
        r.status.code(),
        Some(1),
        "l'installeur hors d'une installation ne retire rien"
    );
    assert!(texte(&r).contains("rien n'est retiré"));
    let restes: Vec<_> = fs::read_dir(p.racine.join("Temp"))
        .unwrap()
        .flatten()
        .map(|e| e.file_name())
        .collect();
    assert!(restes.is_empty(), "dossier temporaire purgé : {restes:?}");
}

/// Variables d'essai sans `NOTE36_ESSAI_PROFIL` : refus avant tout.
#[test]
fn essai_sans_profil_refuse() {
    let p = Profil::new("sans-profil");
    let r = p
        .commande(Path::new(EXE))
        .arg("--silencieux")
        .env_remove("NOTE36_ESSAI_PROFIL")
        .output()
        .unwrap();
    assert_eq!(r.status.code(), Some(1));
    assert!(texte(&r).contains("NOTE36_ESSAI_PROFIL"), "{}", texte(&r));
    assert!(!p.programmes().exists());
    let r = p
        .commande(Path::new(EXE))
        .arg("--silencieux")
        .env("TEMP", std::env::temp_dir())
        .output()
        .unwrap();
    assert_eq!(r.status.code(), Some(1));
    assert!(texte(&r).contains("profil d'essai incohérent"), "{}", texte(&r));
    assert!(!p.programmes().exists());
}

#[test]
fn arguments_inconnus_refuses() {
    let r = Command::new(EXE).arg("--bureau").output().unwrap();
    assert_eq!(r.status.code(), Some(2));
    let r = Command::new(EXE).arg("--version").output().unwrap();
    assert_eq!(
        String::from_utf8_lossy(&r.stdout).trim(),
        format!("36note-installeur {}", env!("CARGO_PKG_VERSION"))
    );
}
