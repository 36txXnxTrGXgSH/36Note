//! FR-138 : une capture collée dans une page garde sa résolution (fichier) et s'affiche à sa
//! taille d'origine, pixel pour pixel, même plus large que la page (défilement de côté).
//! Captures inventées (dégradés), presse-papiers simulé.

use super::*;
use crate::images::{decoder, memoire_estimee, taille_origine};
use crate::redaction::image_page::png_de_rgba;
use note36_core::modele::ImageRef;

/// Échelle de l'écran de l'utilisateur (≈ 219 %).
const ECHELLE: f32 = 2.19;

/// Capture inventée de `l × h`, opaque.
fn capture(l: usize, h: usize) -> Vec<u8> {
    let mut rgba = Vec::with_capacity(l * h * 4);
    for y in 0..h {
        for x in 0..l {
            rgba.extend_from_slice(&[(x % 256) as u8, (y % 256) as u8, ((x + y) % 256) as u8, 255]);
        }
    }
    rgba
}

/// Une image de la page sur un écran à [`ECHELLE`] (fenêtre de 1 000 × 700 points, comme
/// `evenements`) ; rend le rectangle de la première image.
fn montrer(ctx: &Context, p: &mut EditeurPage, events: Vec<Event>) -> Option<Rect> {
    let dossier = dossier_jetable();
    let mut images = Images::nouvelles(dossier.clone());
    let t = theme();
    let mut entree = RawInput {
        screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1000.0, 700.0))),
        events,
        ..Default::default()
    };
    entree
        .viewports
        .entry(egui::ViewportId::ROOT)
        .or_default()
        .native_pixels_per_point = Some(ECHELLE);
    let _ = ctx.run(entree, |ctx| {
        assert_eq!(ctx.pixels_per_point(), ECHELLE);
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ctx, |ui| p.afficher(ui, &t, &mut images, &dossier));
    });
    p.redaction.rects_images.values().next().copied()
}

#[test]
fn capture_collee_a_219_pour_cent_pixel_pour_pixel() {
    for (l, h) in [(1920usize, 1080usize), (3440, 1440)] {
        let ctx = Context::default();
        let dossier = dossier_jetable();
        let mut p = page("Captures", vec![texte("début", BlockType::Text)]);
        p.autoriser_images(true);
        montrer(&ctx, &mut p, vec![]);
        montrer(&ctx, &mut p, vec![]);
        let rgba = capture(l, h);
        let png = png_de_rgba(l, h, &rgba).unwrap();
        insertion::FAUX_PRESSE_IMAGE
            .with(|f| *f.borrow_mut() = Some(insertion::PressePapiers::Image(Ok(png.clone()))));
        p.coller_image(&ctx);
        assert!(p.poser_images_sur_place(&dossier));
        let image = images_de(&p.blocs()).remove(0);

        // Fichier enregistré : les octets du PNG collé, donc chaque pixel, à pleine résolution.
        assert_eq!((image.width, image.height), (l as i32, h as i32));
        let lus = note36_core::images::lire(&dossier, &image).unwrap();
        assert_eq!(lus, png, "{l} × {h} : aucun réencodage");
        let relue = image::load_from_memory(&lus).unwrap().to_rgba8();
        assert_eq!(relue.dimensions(), (l as u32, h as u32));
        assert!(relue.into_raw() == rgba, "{l} × {h} : pixel pour pixel");

        // Posée à sa taille d'origine pour cet écran ; l'échelle des autres tailles est intacte.
        assert_eq!(image.largeur_pc, taille_origine(&image, ECHELLE));
        assert_eq!(
            (image.scale, image.largeur_telephone),
            (ImageRef::nouvelle("x", "y").scale, 0.0)
        );

        // Affichée pixel pour pixel, sur un pixel entier, même plus large que la page.
        let Some(rect) = montrer(&ctx, &mut p, vec![]) else {
            panic!("image non peinte")
        };
        assert!(
            (rect.width() * ECHELLE - l as f32).abs() < 0.05,
            "{l} : {}",
            rect.width() * ECHELLE
        );
        assert!(
            (rect.height() * ECHELLE - h as f32).abs() < 0.05,
            "{h} : {}",
            rect.height() * ECHELLE
        );
        let x = rect.min.x * ECHELLE;
        assert!((x - x.round()).abs() < 0.05, "coin sur un pixel entier : {x}");
        // 877 et 1 571 points pour une page de 780 au plus : plus larges que la page.
        let page_texte = p.redaction.gestes_image.largeur_max;
        assert!(rect.width() > page_texte, "{} pour {page_texte}", rect.width());
        // Plus large que la fenêtre de 1 000 points (3 440 pixels) : la page défile de côté.
        assert_eq!(rect.max.x > 1000.0, l == 3440, "{l} : {rect:?}");
        if rect.max.x > 1000.0 {
            let debut = rect.min.x;
            let dessus = rect.center();
            for _ in 0..40 {
                montrer(
                    &ctx,
                    &mut p,
                    vec![
                        Event::PointerMoved(dessus),
                        Event::MouseWheel {
                            unit: egui::MouseWheelUnit::Point,
                            delta: vec2(-40.0, 0.0),
                            modifiers: Modifiers::NONE,
                        },
                    ],
                );
            }
            let Some(rect) = montrer(&ctx, &mut p, vec![]) else {
                panic!("image non peinte")
            };
            assert!(
                rect.min.x < debut - 100.0,
                "défilée de côté : {} → {}",
                debut,
                rect.min.x
            );
        }
        let _ = std::fs::remove_dir_all(&dossier);
    }
}

/// La texture garde toute la définition d'une capture de 3 440 × 1 440, et la mémoire du
/// décodage reste bornée.
#[test]
fn texture_a_pleine_definition_memoire_bornee() {
    let (l, h) = (3440usize, 1440usize);
    let png = png_de_rgba(l, h, &capture(l, h)).unwrap();
    let pixels = decoder(&png, 16_384).unwrap();
    assert_eq!(pixels.size, [l, h], "pas décodée plus petite");
    // RGB 8 bits : 3 octets lus par pixel, plus RGBA et ColorImage (8 par pixel) : 54 Mio,
    // bien sous les 600 Mio d'un fil de décodage ; la texture fait 19,8 Mo.
    let memoire = memoire_estimee(l as u32, h as u32, 3, 16_384);
    assert_eq!(memoire, (l * h * 11) as u64);
    assert!(memoire < crate::images::MEMOIRE_MAX_PAR_FIL);
}
