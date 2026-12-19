//! État de l'application, indépendant de la fenêtre (testable sans affichage).

use std::time::{Duration, Instant};

use egui::ViewportInfo;

use crate::geometrie::{self, Geometrie, GeometriesParMode};
use crate::mode::Mode;

/// Au plus ce délai d'attente après une bascule pour que la fenêtre prenne la géométrie du mode
/// d'arrivée ; ensuite on note de nouveau ce que l'on voit (Windows a pu refuser la taille).
pub const DELAI_BASCULE: Duration = Duration::from_secs(1);

/// Bascule en cours : la fenêtre n'a pas encore pris la géométrie demandée.
#[derive(Clone, Copy, Debug)]
struct Transition {
    cible: Geometrie,
    depuis: Instant,
}

/// État d'une instance de 36Note. Les deux vues vivent dans le même état : basculer ne
/// détruit rien, on retrouve chaque vue telle qu'on l'a laissée.
#[derive(Clone, Debug)]
pub struct Etat {
    mode: Mode,
    lancement: Mode,
    /// Dernière taille / position connue de la fenêtre dans chaque mode.
    pub geometries: GeometriesParMode,
    transition: Option<Transition>,
}

impl Etat {
    /// État au lancement dans `mode` (`36note` ou `36note --rapide`).
    pub fn new(mode: Mode) -> Self {
        Etat {
            mode,
            lancement: mode,
            geometries: GeometriesParMode::default(),
            transition: None,
        }
    }

    /// Vue affichée.
    pub fn mode(&self) -> Mode {
        self.mode
    }

    /// Vue demandée au lancement : elle décide du fichier d'interface d'eframe.
    pub fn mode_lancement(&self) -> Mode {
        self.lancement
    }

    /// Passe à l'autre vue sans relancer le processus. Rend la géométrie à donner à la fenêtre :
    /// celle mémorisée pour le mode d'arrivée, sinon sa taille initiale (la vue rapide reste
    /// compacte, la vue complète reste grande). Jusqu'à ce que la fenêtre l'ait prise (ou
    /// [`DELAI_BASCULE`]), la géométrie n'est plus notée : la taille de l'ancienne vue ne doit
    /// pas écraser celle de la nouvelle.
    pub fn basculer(&mut self, maintenant: Instant) -> Geometrie {
        self.mode = self.mode.autre();
        let cible = self
            .geometries
            .de(self.mode)
            .unwrap_or_default()
            .avec_taille_par_defaut(self.mode);
        self.transition = Some(Transition {
            cible,
            depuis: maintenant,
        });
        cible
    }

    /// Une bascule attend encore que la fenêtre prenne sa nouvelle géométrie.
    pub fn bascule_en_cours(&self) -> bool {
        self.transition.is_some()
    }

    /// Note la géométrie actuelle de la fenêtre pour la vue affichée (à chaque image), sauf
    /// pendant une bascule.
    pub fn noter(&mut self, info: &ViewportInfo, pixels_par_point: f32, maintenant: Instant) {
        if let Some(t) = self.transition {
            let finie = geometrie::atteinte(&t.cible, info)
                || maintenant.saturating_duration_since(t.depuis) >= DELAI_BASCULE;
            if !finie {
                return;
            }
            self.transition = None;
        }
        self.geometries.noter(self.mode, info, pixels_par_point);
    }

    /// Titre de la fenêtre pour la vue affichée.
    pub fn titre(&self) -> &'static str {
        self.mode.titre_fenetre()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Pos2, Rect, Vec2};

    fn fenetre(l: f32, h: f32) -> ViewportInfo {
        let rect = Rect::from_min_size(Pos2::new(40.0, 30.0), Vec2::new(l, h));
        ViewportInfo {
            inner_rect: Some(rect),
            outer_rect: Some(rect),
            minimized: Some(false),
            maximized: Some(false),
            fullscreen: Some(false),
            ..Default::default()
        }
    }

    fn taille(etat: &Etat, mode: Mode) -> Option<Vec2> {
        etat.geometries.de(mode).and_then(|g| g.inner_size_points)
    }

    #[test]
    fn lancement_dans_chaque_mode() {
        for mode in Mode::TOUS {
            let etat = Etat::new(mode);
            assert_eq!(etat.mode(), mode);
            assert_eq!(etat.mode_lancement(), mode);
            assert_eq!(etat.titre(), mode.titre_fenetre());
        }
    }

    #[test]
    fn basculer_change_de_vue_et_de_titre() {
        let mut etat = Etat::new(Mode::Complete);
        let t = Instant::now();
        assert_eq!(etat.titre(), "36Note");
        etat.basculer(t);
        assert_eq!(etat.mode(), Mode::Rapide);
        assert_eq!(etat.titre(), "36Note Rapide");
        etat.basculer(t);
        assert_eq!(etat.mode(), Mode::Complete);
        assert_eq!(etat.titre(), "36Note");
        // Le mode de lancement ne bouge pas.
        assert_eq!(etat.mode_lancement(), Mode::Complete);
    }

    #[test]
    fn basculer_ne_perd_pas_l_etat() {
        let mut etat = Etat::new(Mode::Rapide);
        let g = Geometrie {
            inner_size_points: Some(Vec2::new(700.0, 500.0)),
            ..Default::default()
        };
        etat.geometries.fixer(Mode::Rapide, g);
        etat.basculer(Instant::now());
        etat.basculer(Instant::now());
        assert_eq!(etat.geometries.de(Mode::Rapide), Some(g));
    }

    #[test]
    fn bascule_prend_la_geometrie_du_mode_d_arrivee() {
        let t = Instant::now();
        let mut etat = Etat::new(Mode::Complete);
        etat.noter(&fenetre(1200.0, 760.0), 1.0, t);
        // Géométrie de la vue rapide relue dans son fichier d'interface.
        let rapide = Geometrie {
            outer_position_pixels: Some(Pos2::new(500.0, 200.0)),
            inner_size_points: Some(Vec2::new(640.0, 420.0)),
            ..Default::default()
        };
        etat.geometries.fixer_relue(Mode::Rapide, rapide);

        assert_eq!(etat.basculer(t), rapide);
        assert!(etat.bascule_en_cours());
        // La fenêtre n'a pas encore changé de taille : rien n'est noté, ni pour l'une ni pour
        // l'autre vue.
        etat.noter(&fenetre(1200.0, 760.0), 1.0, t + Duration::from_millis(16));
        assert_eq!(taille(&etat, Mode::Rapide), Some(Vec2::new(640.0, 420.0)));
        assert_eq!(taille(&etat, Mode::Complete), Some(Vec2::new(1200.0, 760.0)));
        // Elle l'a prise : la bascule est finie, on note de nouveau (ici, l'utilisateur agrandit
        // un peu la vue rapide).
        etat.noter(&fenetre(640.0, 420.0), 1.0, t + Duration::from_millis(50));
        assert!(!etat.bascule_en_cours());
        etat.noter(&fenetre(700.0, 450.0), 1.0, t + Duration::from_millis(80));
        assert_eq!(taille(&etat, Mode::Rapide), Some(Vec2::new(700.0, 450.0)));

        // Retour à la vue complète : elle retrouve sa grande taille.
        let cible = etat.basculer(t + Duration::from_millis(100));
        assert_eq!(cible.inner_size_points, Some(Vec2::new(1200.0, 760.0)));
    }

    #[test]
    fn bascule_sans_memoire_prend_la_taille_initiale() {
        let t = Instant::now();
        let mut etat = Etat::new(Mode::Complete);
        etat.noter(&fenetre(1200.0, 760.0), 1.0, t);
        let cible = etat.basculer(t);
        assert_eq!(cible.inner_size_points, Some(Mode::Rapide.taille_initiale()));
        assert_eq!(cible.outer_position_pixels, None);
    }

    #[test]
    fn bascule_refusee_par_windows_reprend_apres_le_delai() {
        let t = Instant::now();
        let mut etat = Etat::new(Mode::Complete);
        etat.basculer(t);
        etat.noter(&fenetre(900.0, 700.0), 1.0, t + Duration::from_millis(500));
        assert!(etat.bascule_en_cours());
        assert_eq!(taille(&etat, Mode::Rapide), None);
        etat.noter(&fenetre(900.0, 700.0), 1.0, t + DELAI_BASCULE);
        assert!(!etat.bascule_en_cours());
        assert_eq!(taille(&etat, Mode::Rapide), Some(Vec2::new(900.0, 700.0)));
    }
}
