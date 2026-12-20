//! Version portable (D-056, FR-131) : un seul `.exe`, construit avec la fonction de compilation
//! `portable` (jamais deviné d'après le nom du fichier), qu'on pose où on veut (clé USB) et qui
//! garde tout à côté de lui, dans `36Note-donnees\`.
//!
//! - Dossier des données : `NOTE36_DONNEES` s'il est renseigné (essais, priorité gardée), sinon
//!   `<dossier de l'exe>\36Note-donnees`, créé au premier lancement. Le repère
//!   `emplacement.json` de D-051 n'est **ni lu ni écrit**, `APPDATA` n'est pas consulté.
//! - Notes, réglages, thème, journaux, présence (D-053) et état des fenêtres d'eframe y vivent :
//!   l'état d'eframe est toujours dirigé vers ce dossier, même inutilisable, pour qu'eframe ne se
//!   rabatte jamais sur son dossier par défaut (`%APPDATA%\36Note\data`).
//! - Dossier à côté de l'exe en lecture seule (CD, dossier protégé) : message clair au
//!   lancement, l'application s'ouvre sans enregistrer et **rien n'est écrit ailleurs**.
//! - Secrets de la synchronisation (jeton du pont, phrase du dossier partagé) : gardés en
//!   mémoire pour la séance seulement, jamais dans le Gestionnaire d'identification de Windows
//!   (D-011 interdit le fichier, D-056 interdit d'écrire hors de `36Note-donnees`). D-057 : la
//!   fenêtre « Sources » le dit ([`AVIS_SECRETS`]) ; au lancement suivant, chaque source reste
//!   déclarée (registre et bases gardés) et demande seulement son code ou sa phrase
//!   (`synchro::sources::ressaisir`).

use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// Vrai dans la version portable (fonction de compilation `portable`).
pub const ACTIF: bool = cfg!(feature = "portable");

/// Dossier des données, à côté de l'exécutable.
pub const NOM_DOSSIER: &str = "36Note-donnees";

/// Ce que Fichier > « Dossier des notes… » affiche à la place du changement de dossier.
pub const EXPLICATION: &str = "Version portable : les notes sont dans 36Note-donnees à côté du programme.";

/// Conseil montré sous l'explication.
pub const CONSEIL: &str = "Pour emporter vos notes, copiez le programme avec son dossier 36Note-donnees.";

/// Mention ajoutée au numéro de version (paramètres, barre d'état, `--version`).
pub const MENTION: &str = "portable";

/// Avis de la fenêtre « Sources » de la version portable (D-057).
pub const AVIS_SECRETS: &str = "Version portable : le jeton du téléphone et la phrase du dossier \
     partagé ne sont gardés que jusqu’à la fermeture de 36Note, jamais écrits (ni à côté du \
     programme, ni sur ce PC). À chaque lancement, saisissez de nouveau le code à 6 chiffres \
     affiché par le téléphone ou la phrase du dossier ; les sources restent déclarées.";

/// « 36Note 0.1.0 », ou « 36Note 0.1.0 portable » dans la version portable.
pub fn libelle_version(actif: bool) -> String {
    let base = format!("36Note {}", env!("CARGO_PKG_VERSION"));
    if actif { format!("{base} {MENTION}") } else { base }
}

/// Où vivent les données de la version portable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resolution {
    /// Dossier des données retenu. Même inutilisable, c'est là (et seulement là) que l'état
    /// des fenêtres est dirigé.
    pub dossier: PathBuf,
    /// Dossier imposé par `NOTE36_DONNEES`.
    pub variable: bool,
    /// Le dossier n'est pas utilisable : message pour l'utilisateur.
    pub erreur: Option<String>,
}

impl Resolution {
    /// Le dossier des données est-il utilisable ?
    pub fn utilisable(&self) -> bool {
        self.erreur.is_none()
    }
}

/// Règle de la version portable, à partir de la valeur de `NOTE36_DONNEES` (vide = absente)
/// et du chemin de l'exécutable. Crée `36Note-donnees` à côté de l'exe et vérifie qu'on peut y
/// écrire ; n'écrit jamais ailleurs.
pub fn resoudre(note36_donnees: Option<OsString>, exe: Option<&Path>) -> Resolution {
    if let Some(dossier) = note36_donnees.filter(|v| !v.is_empty()) {
        return Resolution {
            dossier: PathBuf::from(dossier),
            variable: true,
            erreur: None,
        };
    }
    let Some(dossier) = exe.and_then(Path::parent).map(|p| p.join(NOM_DOSSIER)) else {
        // Ne devrait pas arriver : l'état des fenêtres va alors dans le dossier temporaire
        // (permis par D-056), jamais dans le profil.
        return Resolution {
            dossier: std::env::temp_dir().join(NOM_DOSSIER),
            variable: false,
            erreur: Some(
                "La version portable ne trouve pas l’emplacement du programme : les notes de \
                 cette séance ne seront pas enregistrées."
                    .to_owned(),
            ),
        };
    };
    let erreur = preparer(&dossier)
        .err()
        .map(|raison| message_lecture_seule(&dossier, &raison));
    Resolution {
        dossier,
        variable: false,
        erreur,
    }
}

/// Crée le dossier s'il manque, puis y écrit et efface un petit fichier d'essai.
fn preparer(dossier: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dossier)?;
    let essai = dossier.join(format!(".essai-ecriture-{}", std::process::id()));
    std::fs::write(&essai, b"36Note")?;
    std::fs::remove_file(&essai)
}

/// Message du dossier où l'on ne peut pas écrire.
fn message_lecture_seule(dossier: &Path, raison: &std::io::Error) -> String {
    format!(
        "La version portable range vos notes à côté du programme, dans « {} », mais ce \
         dossier n’est pas accessible en écriture ({raison}). Copiez le programme dans un \
         dossier où vous pouvez écrire (clé USB, Documents…). Rien n’a été écrit ailleurs ; \
         les notes de cette séance ne seront pas enregistrées.",
        dossier.display()
    )
}

/// Secrets de la synchronisation : le Gestionnaire d'identification de Windows, ou la mémoire
/// de la séance dans la version portable.
pub fn secrets(actif: bool) -> crate::synchro::sources::SecretsPartages {
    if actif {
        std::sync::Arc::new(note36_sync::secrets::SecretsEnMemoire::default())
    } else {
        std::sync::Arc::new(note36_sync::secrets::GestionnaireWindows)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dossier_essai(nom: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("36note-test-portable-{nom}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// Tous les fichiers sous `racine`, chemins relatifs triés.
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

    #[test]
    fn dossier_a_cote_de_l_exe_cree_au_premier_lancement() {
        let d = dossier_essai("cote");
        let exe = d.join("36Note-Portable-0.1.0.exe");
        let r = resoudre(None, Some(&exe));
        assert_eq!(r.dossier, d.join("36Note-donnees"));
        assert!(!r.variable);
        assert!(r.utilisable(), "{:?}", r.erreur);
        assert!(r.dossier.is_dir());
        // Le fichier d'essai d'écriture ne reste pas.
        assert_eq!(fichiers(&d), vec!["36Note-donnees/".to_owned()]);
        // Deuxième lancement : même dossier, rien de plus.
        assert_eq!(resoudre(None, Some(&exe)), r);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn la_variable_garde_la_priorite_et_rien_n_est_cree_a_cote() {
        let d = dossier_essai("variable");
        let exe = d.join("36Note-Portable.exe");
        let r = resoudre(Some(d.join("essai").into_os_string()), Some(&exe));
        assert_eq!(r.dossier, d.join("essai"));
        assert!(r.variable && r.utilisable());
        assert!(fichiers(&d).is_empty());
        // Une valeur vide compte comme absente (même règle que le cœur).
        let r = resoudre(Some(OsString::new()), Some(&exe));
        assert_eq!(r.dossier, d.join("36Note-donnees"));
        assert!(!r.variable);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn dossier_inutilisable_message_clair_et_rien_ailleurs() {
        // Un fichier porte déjà le nom du dossier : il ne peut être ni créé ni écrit (même
        // effet qu'un CD ou un dossier protégé, sans droits à retirer).
        let d = dossier_essai("lecture-seule");
        std::fs::write(d.join("36Note-donnees"), b"").unwrap();
        let exe = d.join("36Note-Portable.exe");
        let r = resoudre(None, Some(&exe));
        assert_eq!(r.dossier, d.join("36Note-donnees"));
        let message = r.erreur.as_deref().unwrap();
        assert!(message.contains("pas accessible en écriture"), "{message}");
        assert!(message.contains("Rien n’a été écrit ailleurs"), "{message}");
        assert!(message.contains(&d.join("36Note-donnees").display().to_string()));
        assert_eq!(fichiers(&d), vec!["36Note-donnees".to_owned()]);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn sans_emplacement_du_programme_le_dossier_temporaire_seulement() {
        let r = resoudre(None, None);
        assert!(!r.utilisable());
        assert!(r.dossier.starts_with(std::env::temp_dir()));
    }

    #[test]
    fn libelle_de_la_version() {
        let normale = libelle_version(false);
        assert_eq!(normale, format!("36Note {}", env!("CARGO_PKG_VERSION")));
        assert_eq!(libelle_version(true), format!("{normale} portable"));
        assert_eq!(ACTIF, cfg!(feature = "portable"));
    }

    #[test]
    fn secrets_jamais_dans_le_gestionnaire_en_portable() {
        // En mémoire : ce qui est écrit se relit, sans toucher au vrai gestionnaire.
        let s = secrets(true);
        s.ecrire("pont:essai-portable", "jeton-invente").unwrap();
        assert_eq!(
            s.lire("pont:essai-portable")
                .unwrap()
                .as_deref()
                .map(String::as_str),
            Some("jeton-invente")
        );
        // Une deuxième séance ne le retrouve pas.
        assert!(secrets(true).lire("pont:essai-portable").unwrap().is_none());
    }
}
