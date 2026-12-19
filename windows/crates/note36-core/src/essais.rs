//! Outils communs aux tests de la crate : dossier temporaire, notes inventées.

use std::path::{Path, PathBuf};

use crate::modele::{Block, Item};

/// Dossier temporaire unique, supprimé à la fin du test. Jamais le vrai dossier des données.
pub struct DossierTemporaire {
    chemin: PathBuf,
}

impl DossierTemporaire {
    pub fn nouveau() -> Self {
        let chemin = std::env::temp_dir().join(format!("note36-essai-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&chemin).unwrap();
        Self { chemin }
    }

    pub fn chemin(&self) -> &Path {
        &self.chemin
    }
}

impl Drop for DossierTemporaire {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.chemin);
    }
}

/// Note inventée, avec un paragraphe.
pub fn note(titre: &str) -> Item {
    Item {
        title: titre.to_owned(),
        created_at: 1_765_000_000_000,
        updated_at: 1_765_000_000_000,
        blocks: vec![Block {
            text: format!("Texte de « {titre} »."),
            ..Block::default()
        }],
        ..Item::default()
    }
}

/// Fichiers du dossier dont le nom commence par `prefixe`.
pub fn fichiers_commencant_par(dossier: &Path, prefixe: &str) -> Vec<PathBuf> {
    let mut trouves: Vec<PathBuf> = std::fs::read_dir(dossier)
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with(prefixe))
        .map(|e| e.path())
        .collect();
    trouves.sort();
    trouves
}
