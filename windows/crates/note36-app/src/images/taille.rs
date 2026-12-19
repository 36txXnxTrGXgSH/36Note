//! Taille d'affichage d'une image (FR-037), calculée **avant** le décodage d'après les
//! dimensions rangées dans l'`ImageRef` : la place est réservée dès la première image, rien ne
//! saute quand les pixels arrivent.
//!
//! Un pixel de l'image vaut un point logique d'egui (comme un pixel CSS dans un navigateur) :
//! une image de 800 pixels est montrée sur 800 points, soit 1 200 pixels d'écran à 150 %.

use egui::{Vec2, vec2};

use crate::mode::Mode;

/// Part de la hauteur de la zone qu'une image automatique ne dépasse pas.
pub const PART_AUTOMATIQUE: f32 = 0.75;

/// Part de la hauteur de la zone qu'une image ne dépasse jamais en mode rapide.
pub const PART_RAPIDE: f32 = 0.5;

/// Place réservée quand l'`ImageRef` ne donne pas ses dimensions (fichier ancien).
pub const TAILLE_INCONNUE: Vec2 = vec2(240.0, 135.0);

/// La zone qui reçoit l'image.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Zone {
    /// Interface : en mode rapide, la hauteur est limitée à [`PART_RAPIDE`] de la zone.
    pub mode: Mode,
    /// Largeur disponible pour l'image, en points. Infinie ou nulle : pas de borne.
    pub largeur: f32,
    /// Hauteur visible de la zone de texte, en points (pas celle du contenu défilant).
    /// Infinie ou nulle : pas de borne.
    pub hauteur: f32,
}

/// Borne utilisable (finie et positive) ?
fn borne(valeur: f32) -> Option<f32> {
    (valeur.is_finite() && valeur > 0.0).then_some(valeur)
}

/// Taille affichée d'une image de dimensions d'origine `origine` (pixels) :
///
/// - `largeur_pc > 0` : cette largeur en points, bornée à la largeur disponible ;
/// - `largeur_pc == 0` (automatique) : min(largeur disponible, largeur d'origine, 75 % de la
///   hauteur de la zone × rapport) — jamais agrandie au-delà de l'origine, comme
///   `ImageRef.largeurSurTelephone` d'Android ;
/// - mode rapide : en plus, hauteur au plus 50 % de la zone.
///
/// Le rapport largeur / hauteur est toujours gardé ; le résultat fait au moins 1 × 1 point.
/// Dimensions d'origine inconnues (nulles ou négatives) : [`TAILLE_INCONNUE`], bornée à la
/// largeur disponible.
pub fn taille_affichee(largeur_pc: i32, origine: Vec2, zone: &Zone) -> Vec2 {
    if !(origine.x > 0.0 && origine.y > 0.0 && origine.x.is_finite() && origine.y.is_finite()) {
        let largeur = borne(zone.largeur).map_or(TAILLE_INCONNUE.x, |l| l.min(TAILLE_INCONNUE.x));
        return vec2(largeur.max(1.0), TAILLE_INCONNUE.y);
    }
    let rapport = origine.x / origine.y;
    let mut largeur = if largeur_pc > 0 {
        largeur_pc as f32
    } else {
        let mut l = origine.x;
        if let Some(h) = borne(zone.hauteur) {
            l = l.min(PART_AUTOMATIQUE * h * rapport);
        }
        l
    };
    if let Some(l) = borne(zone.largeur) {
        largeur = largeur.min(l);
    }
    if zone.mode == Mode::Rapide
        && let Some(h) = borne(zone.hauteur)
    {
        largeur = largeur.min(PART_RAPIDE * h * rapport);
    }
    // Des points entiers : une image posée entre deux pixels serait floue.
    let largeur = largeur.floor().max(1.0);
    let hauteur = (largeur / rapport).round().max(1.0);
    vec2(largeur, hauteur)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn zone(mode: Mode, largeur: f32, hauteur: f32) -> Zone {
        Zone {
            mode,
            largeur,
            hauteur,
        }
    }

    #[test]
    fn largeur_pc_choisie_bornee_a_la_place() {
        let z = zone(Mode::Complete, 1000.0, 2000.0);
        assert_eq!(taille_affichee(400, vec2(1600.0, 1200.0), &z), vec2(400.0, 300.0));
        // Plus large que la zone : bornée, rapport gardé.
        let z = zone(Mode::Complete, 300.0, 2000.0);
        assert_eq!(taille_affichee(400, vec2(1600.0, 1200.0), &z), vec2(300.0, 225.0));
    }

    #[test]
    fn automatique_jamais_agrandie() {
        let z = zone(Mode::Complete, 1000.0, 2000.0);
        assert_eq!(taille_affichee(0, vec2(200.0, 100.0), &z), vec2(200.0, 100.0));
    }

    #[test]
    fn automatique_bornee_par_la_largeur() {
        let z = zone(Mode::Complete, 500.0, 4000.0);
        assert_eq!(taille_affichee(0, vec2(4000.0, 3000.0), &z), vec2(500.0, 375.0));
    }

    #[test]
    fn automatique_bornee_aux_trois_quarts_de_la_hauteur() {
        // 75 % de 400 = 300 de haut ; rapport 2 → 600 de large.
        let z = zone(Mode::Complete, 5000.0, 400.0);
        assert_eq!(taille_affichee(0, vec2(2000.0, 1000.0), &z), vec2(600.0, 300.0));
    }

    #[test]
    fn mode_rapide_moitie_de_la_zone() {
        // Automatique : 75 % puis 50 % de 400 → 200 de haut.
        let z = zone(Mode::Rapide, 5000.0, 400.0);
        assert_eq!(taille_affichee(0, vec2(2000.0, 1000.0), &z), vec2(400.0, 200.0));
        // Même une largeur choisie ne dépasse pas la moitié de la zone en hauteur.
        assert_eq!(
            taille_affichee(1800, vec2(2000.0, 1000.0), &z),
            vec2(400.0, 200.0)
        );
        // La vue complète, elle, garde la largeur choisie.
        let z = zone(Mode::Complete, 5000.0, 400.0);
        assert_eq!(
            taille_affichee(1800, vec2(2000.0, 1000.0), &z),
            vec2(1800.0, 900.0)
        );
    }

    #[test]
    fn zone_sans_borne() {
        let z = zone(Mode::Rapide, f32::INFINITY, f32::INFINITY);
        assert_eq!(taille_affichee(0, vec2(640.0, 480.0), &z), vec2(640.0, 480.0));
        let z = zone(Mode::Complete, 0.0, 0.0);
        assert_eq!(taille_affichee(0, vec2(640.0, 480.0), &z), vec2(640.0, 480.0));
    }

    #[test]
    fn dimensions_inconnues() {
        let z = zone(Mode::Complete, 1000.0, 1000.0);
        assert_eq!(taille_affichee(0, vec2(0.0, 0.0), &z), TAILLE_INCONNUE);
        assert_eq!(taille_affichee(0, vec2(-3.0, 10.0), &z), TAILLE_INCONNUE);
        let z = zone(Mode::Complete, 100.0, 1000.0);
        assert_eq!(
            taille_affichee(500, vec2(0.0, 0.0), &z),
            vec2(100.0, TAILLE_INCONNUE.y)
        );
    }

    #[test]
    fn jamais_moins_d_un_point() {
        let z = zone(Mode::Complete, 1000.0, 1000.0);
        let t = taille_affichee(0, vec2(10_000.0, 1.0), &z);
        assert!(t.x >= 1.0 && t.y >= 1.0, "{t:?}");
        let z = zone(Mode::Rapide, 0.5, 0.5);
        let t = taille_affichee(0, vec2(100.0, 100.0), &z);
        assert_eq!(t, vec2(1.0, 1.0));
    }
}
