//! Boîtes de dialogue natives (`rfd`) rattachées à la fenêtre de 36Note (FR-093).
//!
//! Sans fenêtre parente, la boîte « Enregistrer sous » ou « Ouvrir » de Windows est une fenêtre
//! indépendante : elle peut passer derrière 36Note, et la fenêtre principale reste cliquable
//! pendant qu'elle est ouverte. Le modèle [`boite`] porte la fenêtre principale comme parente :
//! la boîte reste devant elle et la rend inactive le temps du choix, comme dans toute
//! application Windows. Le modèle est noté une fois, à la création de l'application
//! (`CreationContext` donne la fenêtre ; une seule fenêtre pour les deux modes). `FileDialog`
//! est `Send` : la boîte peut toujours s'ouvrir sur un fil à part (l'interface continue de se
//! dessiner). Dans les tests, aucune fenêtre n'est notée : boîte sans parente.

use std::sync::Mutex;

/// Boîte sans réglage, rattachée à la fenêtre principale une fois notée.
static MODELE: Mutex<Option<rfd::FileDialog>> = Mutex::new(None);

/// Note la fenêtre principale comme parente de toutes les boîtes à venir.
pub fn noter_fenetre(cc: &eframe::CreationContext<'_>) {
    let modele = rfd::FileDialog::new().set_parent(cc);
    if let Ok(mut m) = MODELE.lock() {
        *m = Some(modele);
    }
}

/// Nouvelle boîte de dialogue, rattachée à la fenêtre principale si elle est connue.
pub fn boite() -> rfd::FileDialog {
    MODELE.lock().ok().and_then(|m| m.clone()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sans_fenetre_notee_boite_sans_parente() {
        let texte = format!("{:?}", boite());
        assert!(texte.contains("parent: None"), "{texte}");
    }

    /// Toutes les boîtes de l'application passent par [`boite`] : aucune n'est créée sans
    /// parente.
    #[test]
    fn aucune_boite_creee_sans_parente() {
        for (nom, source) in [
            ("onglets/echanges.rs", include_str!("onglets/echanges.rs")),
            ("synchro/sources.rs", include_str!("synchro/sources.rs")),
            ("dossier_notes.rs", include_str!("dossier_notes.rs")),
            (
                "redaction/page/insertion.rs",
                include_str!("redaction/page/insertion.rs"),
            ),
        ] {
            assert!(!source.contains("rfd::FileDialog::new()"), "{nom}");
            assert!(source.contains("dialogues::boite()"), "{nom}");
        }
    }
}
