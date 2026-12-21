//! Taille d'affichage d'une image (FR-037, FR-138), calculée **avant** le décodage d'après les
//! dimensions rangées dans l'`ImageRef` : la place est réservée dès la première image, rien ne
//! saute quand les pixels arrivent.
//!
//! - **Taille d'origine** (FR-138, D-062) : un pixel de l'image pour un pixel de l'écran, comme
//!   `ImageRef.largeurOrigine(densite)` d'Android et une visionneuse de photos à 100 %. Sur un
//!   écran à 200 %, une capture de 1 920 pixels fait donc 960 points : elle se revoit exactement
//!   à la taille qu'elle avait à l'écran.
//! - `largeurPc` (D-054) reste en points (pixels CSS) : c'est la largeur choisie, gardée telle
//!   quelle, **même plus large que la page** (la zone défile alors de côté).

use egui::{Vec2, vec2};
use note36_core::modele::ImageRef;

use crate::mode::Mode;

/// Plus petite `largeurPc` (comme `ImageBlock.kt` et `WebApi.taillerImage`).
pub const LARGEUR_PC_MIN: i32 = 48;
/// Plus grande `largeurPc` du PC (D-062 : 4 000 → 8 000, pour agrandir au-delà de la page).
pub const LARGEUR_PC_MAX: i32 = 8000;
/// Les poignées agrandissent jusqu'à ce multiple de la taille d'origine (au moins la page).
pub const AGRANDISSEMENT_MAX: f32 = 4.0;

/// Part de la hauteur de la zone qu'une image automatique ne dépasse pas.
pub const PART_AUTOMATIQUE: f32 = 0.75;

/// Part de la hauteur de la zone qu'une image automatique ne dépasse pas en mode rapide.
pub const PART_RAPIDE: f32 = 0.5;

/// Place réservée quand l'`ImageRef` ne donne pas ses dimensions (fichier ancien).
pub const TAILLE_INCONNUE: Vec2 = vec2(240.0, 135.0);

/// La zone qui reçoit l'image.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Zone {
    /// Interface : en mode rapide, une image automatique est limitée à [`PART_RAPIDE`] de la
    /// hauteur de la zone.
    pub mode: Mode,
    /// Largeur disponible pour l'image, en points (borne de l'automatique seulement). Infinie
    /// ou nulle : pas de borne.
    pub largeur: f32,
    /// Hauteur visible de la zone de texte, en points (pas celle du contenu défilant).
    /// Infinie ou nulle : pas de borne.
    pub hauteur: f32,
    /// Pixels d'écran par point (`Context::pixels_per_point`, échelle de Windows) : la taille
    /// d'origine en dépend. Invalide (nul, infini) : 1.
    pub pixels_par_point: f32,
}

/// Borne utilisable (finie et positive) ?
fn borne(valeur: f32) -> Option<f32> {
    (valeur.is_finite() && valeur > 0.0).then_some(valeur)
}

/// Pixels par point utilisables.
fn ppp(pixels_par_point: f32) -> f32 {
    borne(pixels_par_point).unwrap_or(1.0)
}

/// Largeur d'origine, en points, d'une image de `largeur_px` pixels : un pixel de l'image pour
/// un pixel de l'écran.
pub fn largeur_origine(largeur_px: f32, pixels_par_point: f32) -> f32 {
    largeur_px / ppp(pixels_par_point)
}

/// `largeurPc` qui montre `image` à sa taille d'origine sur un écran à `pixels_par_point`
/// (« Taille d'origine », double-clic, image insérée sur le PC). 0 (automatique) quand les
/// dimensions sont inconnues ou que l'origine fait moins de [`LARGEUR_PC_MIN`] points :
/// l'automatique, jamais agrandi, la montre alors à sa taille d'origine.
pub fn taille_origine(image: &ImageRef, pixels_par_point: f32) -> i32 {
    if image.width <= 0 || image.height <= 0 {
        return 0;
    }
    let largeur = largeur_origine(image.width as f32, pixels_par_point).round();
    if largeur < LARGEUR_PC_MIN as f32 {
        0
    } else {
        (largeur as i32).min(LARGEUR_PC_MAX)
    }
}

/// L'image est-elle montrée à sa taille d'origine (au point près) ? Une petite image (origine
/// sous [`LARGEUR_PC_MIN`] points) en automatique l'est déjà : « Taille d'origine » n'y
/// changerait rien (revue de FR-138 : l'entrée de menu restait active sans effet).
pub fn a_la_taille_d_origine(image: &ImageRef, pixels_par_point: f32) -> bool {
    if image.width <= 0 || image.height <= 0 {
        return false;
    }
    image.largeur_pc == taille_origine(image, pixels_par_point)
}

/// Double-clic sur l'image ou sur une poignée (FR-126, FR-138) : une image à sa taille
/// d'origine passe en automatique (adaptée à la page), toute autre revient à sa taille
/// d'origine. Origine inconnue ou minuscule : l'automatique.
pub fn bascule_double_clic(image: &ImageRef, pixels_par_point: f32) -> i32 {
    if a_la_taille_d_origine(image, pixels_par_point) {
        0
    } else {
        taille_origine(image, pixels_par_point)
    }
}

/// Largeur la plus grande que les poignées et « Agrandir » permettent pour `image` dans une page
/// de `page` points : [`AGRANDISSEMENT_MAX`] × la taille d'origine, au moins la page, au plus
/// [`LARGEUR_PC_MAX`]. Origine inconnue : la page (ou [`LARGEUR_PC_MAX`] sans page).
pub fn largeur_max_agrandie(image: &ImageRef, pixels_par_point: f32, page: f32) -> f32 {
    let page = borne(page);
    let origine = (image.width > 0 && image.height > 0)
        .then(|| AGRANDISSEMENT_MAX * largeur_origine(image.width as f32, pixels_par_point));
    let max = match (origine, page) {
        (Some(o), Some(p)) => o.max(p),
        (Some(o), None) => o,
        (None, Some(p)) => p,
        (None, None) => LARGEUR_PC_MAX as f32,
    };
    max.clamp(LARGEUR_PC_MIN as f32, LARGEUR_PC_MAX as f32)
}

/// Taille affichée d'une image de dimensions d'origine `origine` (pixels) :
///
/// - `largeur_pc > 0` : cette largeur en points, **même plus large que la place** (FR-138 : la
///   zone défile de côté), en mode rapide comme en vue complète ; à moins d'un point de la
///   taille d'origine, la taille d'origine exacte (pixel pour pixel : pas d'image floue pour un
///   arrondi) ;
/// - `largeur_pc == 0` (automatique) : min(largeur disponible, taille d'origine, 75 % de la
///   hauteur de la zone × rapport — 50 % en mode rapide) : jamais agrandie au-delà de l'origine,
///   comme `ImageRef.largeurSurTelephone` d'Android.
///
/// Le rapport largeur / hauteur est toujours gardé ; la taille tombe sur des pixels d'écran
/// entiers et fait au moins un pixel. Dimensions d'origine inconnues (nulles ou négatives) :
/// [`TAILLE_INCONNUE`], bornée à la largeur disponible.
pub fn taille_affichee(largeur_pc: i32, origine: Vec2, zone: &Zone) -> Vec2 {
    if !(origine.x > 0.0 && origine.y > 0.0 && origine.x.is_finite() && origine.y.is_finite()) {
        let largeur = borne(zone.largeur).map_or(TAILLE_INCONNUE.x, |l| l.min(TAILLE_INCONNUE.x));
        return vec2(largeur.max(1.0), TAILLE_INCONNUE.y);
    }
    let ppp = ppp(zone.pixels_par_point);
    let rapport = origine.x / origine.y;
    let a_l_origine = origine.x / ppp;
    let largeur = if largeur_pc > 0 {
        let choisie = largeur_pc.min(LARGEUR_PC_MAX) as f32;
        if (choisie - a_l_origine).abs() < 1.0 {
            a_l_origine
        } else {
            choisie
        }
    } else {
        let mut l = a_l_origine;
        if let Some(h) = borne(zone.hauteur) {
            let part = if zone.mode == Mode::Rapide {
                PART_RAPIDE
            } else {
                PART_AUTOMATIQUE
            };
            l = l.min(part * h * rapport);
        }
        if let Some(place) = borne(zone.largeur) {
            l = l.min(place);
        }
        l
    };
    // Des pixels d'écran entiers : une image posée entre deux pixels serait floue.
    let pixels = (largeur * ppp + 1e-3).floor().max(1.0);
    let hauteur = (pixels / rapport).round().max(1.0);
    vec2(pixels / ppp, hauteur / ppp)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn zone(mode: Mode, largeur: f32, hauteur: f32) -> Zone {
        Zone {
            mode,
            largeur,
            hauteur,
            pixels_par_point: 1.0,
        }
    }

    fn image(l: i32, h: i32, largeur_pc: i32) -> ImageRef {
        ImageRef {
            width: l,
            height: h,
            largeur_pc,
            ..ImageRef::nouvelle("i", "k")
        }
    }

    /// Pixels d'écran couverts (à 1 % de pixel près).
    fn pixels(t: Vec2, ppp: f32) -> (f32, f32) {
        (
            (t.x * ppp * 100.0).round() / 100.0,
            (t.y * ppp * 100.0).round() / 100.0,
        )
    }

    #[test]
    fn largeur_pc_choisie_meme_plus_large_que_la_place() {
        let z = zone(Mode::Complete, 1000.0, 2000.0);
        assert_eq!(taille_affichee(400, vec2(1600.0, 1200.0), &z), vec2(400.0, 300.0));
        // FR-138 : plus large que la zone, gardée (la zone défile de côté), rapport gardé.
        let z = zone(Mode::Complete, 300.0, 2000.0);
        assert_eq!(taille_affichee(400, vec2(1600.0, 1200.0), &z), vec2(400.0, 300.0));
        // Au-delà de LARGEUR_PC_MAX (valeur venue d'ailleurs) : bornée.
        assert_eq!(
            taille_affichee(20_000, vec2(16_000.0, 1600.0), &z),
            vec2(LARGEUR_PC_MAX as f32, 800.0)
        );
    }

    #[test]
    fn automatique_jamais_agrandie() {
        let z = zone(Mode::Complete, 1000.0, 2000.0);
        assert_eq!(taille_affichee(0, vec2(200.0, 100.0), &z), vec2(200.0, 100.0));
        // À 200 %, la taille d'origine fait la moitié en points : 200 pixels = 100 points.
        let z = Zone {
            pixels_par_point: 2.0,
            ..z
        };
        assert_eq!(taille_affichee(0, vec2(200.0, 100.0), &z), vec2(100.0, 50.0));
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
    fn mode_rapide_meme_regle_pour_une_largeur_choisie() {
        // Automatique : 50 % de 400 → 200 de haut.
        let z = zone(Mode::Rapide, 5000.0, 400.0);
        assert_eq!(taille_affichee(0, vec2(2000.0, 1000.0), &z), vec2(400.0, 200.0));
        // FR-138 : une largeur choisie (taille d'origine d'une capture collée) est gardée en mode
        // rapide comme en vue complète.
        assert_eq!(
            taille_affichee(1800, vec2(2000.0, 1000.0), &z),
            vec2(1800.0, 900.0)
        );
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
    fn jamais_moins_d_un_pixel() {
        let z = zone(Mode::Complete, 1000.0, 1000.0);
        let t = taille_affichee(0, vec2(10_000.0, 1.0), &z);
        assert!(t.x >= 1.0 && t.y >= 1.0, "{t:?}");
        let z = zone(Mode::Rapide, 0.5, 0.5);
        let t = taille_affichee(0, vec2(100.0, 100.0), &z);
        assert_eq!(t, vec2(1.0, 1.0));
    }

    /// Mesures de l'enquête de FR-138 : poste à 219 %, fenêtre de 1 571 × 657 points (écran de
    /// 3 440 × 1 440), page de 780 points, zone de texte d'environ 560 points de haut.
    #[test]
    fn captures_a_219_pour_cent_a_leur_taille_d_origine() {
        let ppp = 2.19;
        let page = Zone {
            mode: Mode::Complete,
            largeur: 780.0,
            hauteur: 560.0,
            pixels_par_point: ppp,
        };
        let rapide = Zone {
            mode: Mode::Rapide,
            largeur: 1500.0,
            ..page
        };
        // Avant FR-138 (automatique, un pixel = un point) : 1 920 × 1 080 montrée sur
        // 746 × 420 points (75 % de la hauteur), soit 1 634 pixels d'écran, et 497 × 280 points
        // en mode rapide (50 %) : réduite.
        let avant = |zone: &Zone| Zone {
            pixels_par_point: 1.0,
            ..*zone
        };
        assert_eq!(
            taille_affichee(0, vec2(1920.0, 1080.0), &avant(&page)),
            vec2(746.0, 420.0)
        );
        assert_eq!(
            taille_affichee(0, vec2(1920.0, 1080.0), &avant(&rapide)),
            vec2(497.0, 280.0)
        );
        for (l, h) in [(1920, 1080), (3440, 1440)] {
            // Désormais la largeur posée à l'insertion est la taille d'origine : pixel pour
            // pixel, en vue complète comme en mode rapide, même plus large que la page.
            let largeur_pc = taille_origine(&image(l, h, 0), ppp);
            for zone in [page, rapide] {
                let t = taille_affichee(largeur_pc, vec2(l as f32, h as f32), &zone);
                assert_eq!(
                    pixels(t, ppp),
                    (l as f32, h as f32),
                    "{l} × {h} ({:?})",
                    zone.mode
                );
            }
        }
        // 3 440 de large à 219 % : 1 571 points, deux fois la page de 780 : gardée.
        assert_eq!(taille_origine(&image(3440, 1440, 0), ppp), 1571);
        assert_eq!(taille_origine(&image(1920, 1080, 0), ppp), 877);
    }

    #[test]
    fn taille_d_origine_et_borne_des_poignees() {
        assert_eq!(taille_origine(&image(1920, 1080, 0), 1.0), 1920);
        assert_eq!(taille_origine(&image(1920, 1080, 0), 2.0), 960);
        // Petite image ou dimensions inconnues : l'automatique (qui la montre à l'origine).
        assert_eq!(taille_origine(&image(60, 60, 0), 2.0), 0);
        assert_eq!(taille_origine(&image(0, 0, 0), 1.0), 0);
        // Très grande : bornée.
        assert_eq!(taille_origine(&image(12_000, 100, 0), 1.0), LARGEUR_PC_MAX);
        // Poignées : 4 × l'origine, au moins la page, au plus LARGEUR_PC_MAX.
        assert_eq!(largeur_max_agrandie(&image(400, 300, 0), 1.0, 780.0), 1600.0);
        assert_eq!(largeur_max_agrandie(&image(100, 100, 0), 1.0, 780.0), 780.0);
        assert_eq!(
            largeur_max_agrandie(&image(3440, 1440, 0), 1.0, 780.0),
            LARGEUR_PC_MAX as f32
        );
        assert_eq!(largeur_max_agrandie(&image(0, 0, 0), 1.0, 780.0), 780.0);
        assert_eq!(
            largeur_max_agrandie(&image(0, 0, 0), 1.0, f32::INFINITY),
            LARGEUR_PC_MAX as f32
        );
    }

    #[test]
    fn double_clic_origine_et_automatique() {
        // Automatique ou largeur choisie → taille d'origine ; à l'origine → automatique.
        assert_eq!(bascule_double_clic(&image(800, 600, 0), 2.0), 400);
        assert_eq!(bascule_double_clic(&image(800, 600, 300), 2.0), 400);
        assert_eq!(bascule_double_clic(&image(800, 600, 400), 2.0), 0);
        // Même image sur un écran à 100 % : 400 n'est plus l'origine.
        assert_eq!(bascule_double_clic(&image(800, 600, 400), 1.0), 800);
        assert_eq!(bascule_double_clic(&image(0, 0, 300), 1.0), 0, "origine inconnue");
    }

    #[test]
    fn petite_image_automatique_deja_a_la_taille_d_origine() {
        // 60 pixels à 200 % : 30 points, sous LARGEUR_PC_MIN ; l'automatique la montre à
        // l'origine, « Taille d'origine » est donc grisée.
        assert!(a_la_taille_d_origine(&image(60, 60, 0), 2.0));
        assert!(!a_la_taille_d_origine(&image(60, 60, 200), 2.0), "agrandie");
        assert!(!a_la_taille_d_origine(&image(0, 0, 0), 1.0), "origine inconnue");
        assert!(
            !a_la_taille_d_origine(&image(800, 600, 0), 1.0),
            "automatique, grande"
        );
        assert!(a_la_taille_d_origine(&image(800, 600, 800), 1.0));
        // Le double-clic d'une petite image à l'origine reste en automatique.
        assert_eq!(bascule_double_clic(&image(60, 60, 0), 2.0), 0);
        assert_eq!(bascule_double_clic(&image(60, 60, 200), 2.0), 0);
    }

    #[test]
    fn largeur_choisie_proche_de_l_origine_tombe_pixel_pour_pixel() {
        // 1 920 / 2,19 = 876,7 points ; `largeurPc` entière (877) : montrée sur 1 920 pixels
        // exactement, pas 1 920,6.
        let z = Zone {
            mode: Mode::Complete,
            largeur: 780.0,
            hauteur: 560.0,
            pixels_par_point: 2.19,
        };
        assert_eq!(
            pixels(taille_affichee(877, vec2(1920.0, 1080.0), &z), 2.19),
            (1920.0, 1080.0)
        );
        // Loin de l'origine : la largeur choisie (à un pixel près).
        let t = taille_affichee(500, vec2(1920.0, 1080.0), &z);
        assert!((t.x - 500.0).abs() < 0.5, "{t:?}");
    }
}
