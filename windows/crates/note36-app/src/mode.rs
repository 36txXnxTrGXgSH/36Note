//! Les deux vues de 36Note : la vue complète « portefeuilles » et les notes rapides.
//!
//! Le mode est une simple valeur de l'état : basculer de l'un à l'autre ne relance pas le
//! processus (voir [`crate::etat::Etat::basculer`]).

use egui::Vec2;

/// Vue affichée par la fenêtre.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Mode {
    /// Vue complète façon OneNote : portefeuilles, sections, pages.
    Complete,
    /// Notes rapides façon Bloc-notes : onglets, une seule barre, numéros de ligne.
    Rapide,
}

impl Mode {
    /// Les deux modes, dans un ordre fixe (utile pour parcourir les réglages par mode).
    pub const TOUS: [Mode; 2] = [Mode::Complete, Mode::Rapide];

    /// Titre de la fenêtre Windows (barre des tâches, Alt+Tab).
    pub fn titre_fenetre(self) -> &'static str {
        match self {
            Mode::Complete => "36Note",
            Mode::Rapide => "36Note Rapide",
        }
    }

    /// Nom de la vue tel qu'affiché dans l'interface.
    pub fn nom(self) -> &'static str {
        match self {
            Mode::Complete => "Vue complète",
            Mode::Rapide => "Notes rapides",
        }
    }

    /// L'autre mode : celui vers lequel on bascule.
    pub fn autre(self) -> Mode {
        match self {
            Mode::Complete => Mode::Rapide,
            Mode::Rapide => Mode::Complete,
        }
    }

    /// Clé stable (sans accent ni espace) pour les noms de fichiers et les réglages.
    pub fn cle(self) -> &'static str {
        match self {
            Mode::Complete => "complete",
            Mode::Rapide => "rapide",
        }
    }

    /// Indice dans [`Mode::TOUS`], pour ranger une valeur par mode dans un tableau.
    pub fn indice(self) -> usize {
        match self {
            Mode::Complete => 0,
            Mode::Rapide => 1,
        }
    }

    /// Taille de la fenêtre au tout premier lancement (points egui), avant toute mémorisation.
    pub fn taille_initiale(self) -> Vec2 {
        match self {
            Mode::Complete => Vec2::new(1200.0, 760.0),
            Mode::Rapide => Vec2::new(760.0, 520.0),
        }
    }
}

/// Taille minimale de la fenêtre, dans les deux modes (points egui).
pub const TAILLE_MINIMALE: Vec2 = Vec2::new(480.0, 320.0);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titre_selon_le_mode() {
        assert_eq!(Mode::Complete.titre_fenetre(), "36Note");
        assert_eq!(Mode::Rapide.titre_fenetre(), "36Note Rapide");
    }

    #[test]
    fn autre_est_une_involution() {
        for mode in Mode::TOUS {
            assert_ne!(mode.autre(), mode);
            assert_eq!(mode.autre().autre(), mode);
        }
    }

    #[test]
    fn cles_et_indices_distincts() {
        assert_ne!(Mode::Complete.cle(), Mode::Rapide.cle());
        for (i, mode) in Mode::TOUS.iter().enumerate() {
            assert_eq!(mode.indice(), i);
        }
    }

    #[test]
    fn taille_initiale_au_moins_la_minimale() {
        for mode in Mode::TOUS {
            let taille = mode.taille_initiale();
            assert!(taille.x >= TAILLE_MINIMALE.x && taille.y >= TAILLE_MINIMALE.y);
        }
    }
}
