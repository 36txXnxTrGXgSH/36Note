use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use egui::{Pos2, RawInput, Rect, vec2};
use image::{Frame, ImageFormat, Rgba, RgbaImage};
use note36_core::chiffrement::Cle;
use note36_core::empreinte::{empreinte, empreinte_texte};
use note36_core::images as stockage;
use note36_core::modele::{Block, BlockType, ImageRef, Item};

use super::*;
use crate::mode::Mode;
use crate::theme::{Prereglage, Theme};

/// Dossier de données jetable, effacé à la fin du test.
struct Dossier(PathBuf);

impl Dossier {
    fn nouveau(nom: &str) -> Self {
        let chemin = std::env::temp_dir().join(format!("36note-test-images-{nom}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&chemin);
        std::fs::create_dir_all(&chemin).unwrap();
        Self(chemin)
    }

    fn chemin(&self) -> &Path {
        &self.0
    }
}

impl Drop for Dossier {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Image inventée : dégradé, pour que chaque format ait quelque chose à compresser.
fn degrade(largeur: u32, hauteur: u32) -> RgbaImage {
    RgbaImage::from_fn(largeur, hauteur, |x, y| {
        Rgba([(x % 256) as u8, (y % 256) as u8, ((x + y) % 256) as u8, 255])
    })
}

fn encoder(image: &RgbaImage, format: ImageFormat) -> Vec<u8> {
    let mut sortie = Cursor::new(Vec::new());
    match format {
        // Le JPEG n'a pas de canal alpha.
        ImageFormat::Jpeg => image::DynamicImage::ImageRgba8(image.clone())
            .into_rgb8()
            .write_to(&mut sortie, format)
            .unwrap(),
        _ => image.write_to(&mut sortie, format).unwrap(),
    }
    sortie.into_inner()
}

fn mime(format: ImageFormat) -> &'static str {
    format.to_mime_type()
}

fn enregistrer(dossier: &Dossier, image: &RgbaImage, format: ImageFormat) -> ImageRef {
    let octets = encoder(image, format);
    stockage::enregistrer_octets(
        dossier.chemin(),
        &octets,
        mime(format),
        image.width() as i32,
        image.height() as i32,
    )
    .unwrap()
}

fn theme() -> Theme {
    Prereglage::Sombre.theme(Mode::Rapide)
}

fn zone() -> Zone {
    Zone {
        mode: Mode::Complete,
        largeur: 1000.0,
        hauteur: 800.0,
        pixels_par_point: 1.0,
    }
}

fn entree_ecran() -> RawInput {
    RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 900.0))),
        ..RawInput::default()
    }
}

/// Une image d'egui qui montre ces références ; rend les rectangles réservés.
fn montrer(
    ctx: &egui::Context,
    images: &mut Images,
    references: &[&ImageRef],
    proprietaire: Proprietaire,
) -> Vec<Rect> {
    let mut rects = Vec::new();
    let theme = theme();
    let _ = ctx.run(entree_ecran(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            for r in references {
                rects.push(images.afficher(ui, r, &zone(), proprietaire, &theme).rect);
            }
        });
    });
    rects
}

/// Montre l'image jusqu'à ce qu'elle ne soit plus en attente (10 s au plus).
fn attendre(
    ctx: &egui::Context,
    images: &mut Images,
    reference: &ImageRef,
    proprietaire: Proprietaire,
) -> Etat {
    let debut = Instant::now();
    loop {
        montrer(ctx, images, &[reference], proprietaire);
        match images.etat(reference) {
            Some(Etat::EnAttente) | None if debut.elapsed() < Duration::from_secs(10) => {
                std::thread::sleep(Duration::from_millis(5));
            }
            Some(etat) => return etat,
            None => panic!("image absente du cache"),
        }
    }
}

fn onglet(n: u32) -> Proprietaire {
    Id::new(("onglet", n))
}

// --- Décodage ---

#[test]
fn quatre_formats_decodes() {
    let image = degrade(48, 20);
    for format in [
        ImageFormat::Png,
        ImageFormat::Jpeg,
        ImageFormat::Gif,
        ImageFormat::WebP,
    ] {
        let octets = encoder(&image, format);
        let decodee = decoder(&octets, 4096).unwrap_or_else(|e| panic!("{format:?} : {e:?}"));
        assert_eq!(decodee.size, [48, 20], "{format:?}");
    }
}

#[test]
fn gif_anime_premiere_image() {
    let rouge = RgbaImage::from_pixel(8, 8, Rgba([255, 0, 0, 255]));
    let bleu = RgbaImage::from_pixel(8, 8, Rgba([0, 0, 255, 255]));
    let mut octets = Vec::new();
    {
        let mut gif = image::codecs::gif::GifEncoder::new(&mut octets);
        gif.encode_frames([Frame::new(rouge), Frame::new(bleu)]).unwrap();
    }
    let decodee = decoder(&octets, 4096).unwrap();
    let p = decodee.pixels[0];
    assert!(p.r() > 200 && p.b() < 50, "première image rouge attendue : {p:?}");
}

#[test]
fn autres_formats_non_affichables() {
    // BMP et HEIC (conteneur ftyp) sont des images, mais pas affichées ici.
    let mut bmp = b"BM".to_vec();
    bmp.resize(64, 0);
    assert!(stockage::ressemble_a_une_image(&bmp));
    assert_eq!(decoder(&bmp, 4096).unwrap_err(), Echec::Format);
    let mut heic = vec![0, 0, 0, 24];
    heic.extend_from_slice(b"ftypheic");
    heic.resize(64, 0);
    assert_eq!(decoder(&heic, 4096).unwrap_err(), Echec::Format);
    assert_eq!(decoder(b"texte", 4096).unwrap_err(), Echec::Format);
}

#[test]
fn contenu_abime_illisible() {
    let mut octets = encoder(&degrade(32, 32), ImageFormat::Png);
    octets.truncate(40);
    assert_eq!(decoder(&octets, 4096).unwrap_err(), Echec::Illisible);
}

/// CRC-32 des blocs PNG (polynôme 0xEDB88320).
fn crc32(octets: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &o in octets {
        crc ^= u32::from(o);
        for _ in 0..8 {
            crc = if crc & 1 == 1 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

#[test]
fn bombe_refusee() {
    // En-tête PNG annonçant 100 000 × 100 000 pixels : le décodeur refuse, sans allouer 40 Go.
    let mut png = encoder(&degrade(1, 1), ImageFormat::Png);
    png[16..20].copy_from_slice(&100_000u32.to_be_bytes());
    png[20..24].copy_from_slice(&100_000u32.to_be_bytes());
    // CRC de l'en-tête recalculé : c'est bien la taille annoncée qui est refusée.
    let crc = crc32(&png[12..29]);
    png[29..33].copy_from_slice(&crc.to_be_bytes());
    // Refusée d'après l'en-tête, avant tout décodage (FR-100).
    assert_eq!(decoder(&png, 4096).unwrap_err(), Echec::TropGrande);
}

#[test]
fn reduction_aux_limites() {
    assert_eq!(dimensions_reduites(4000, 3000, 8192), None, "12 Mpx gardés");
    assert_eq!(dimensions_reduites(4000, 3000, 2048), Some((2048, 1536)));
    let (l, h) = dimensions_reduites(8160, 6120, 16384).unwrap();
    assert!(u64::from(l) * u64::from(h) <= decodage::PIXELS_MAX, "{l} × {h}");
    assert!((f64::from(l) / f64::from(h) - 8160.0 / 6120.0).abs() < 0.01);
    let decodee = decoder(&encoder(&degrade(300, 100), ImageFormat::Png), 150).unwrap();
    assert_eq!(decodee.size, [150, 50]);
}

#[test]
fn introuvable_si_fichier_absent_ou_cle_invalide() {
    let dossier = Dossier::nouveau("introuvable");
    let bonne = enregistrer(&dossier, &degrade(16, 16), ImageFormat::Png);
    assert!(lire_et_decoder(dossier.chemin(), &bonne, 4096).is_ok());

    let mut autre_cle = bonne.clone();
    autre_cle.key = Cle::aleatoire().en_base64();
    assert_eq!(
        lire_et_decoder(dossier.chemin(), &autre_cle, 4096).unwrap_err(),
        Echec::Introuvable
    );

    let mut cle_illisible = bonne.clone();
    cle_illisible.key = "pas une clé".to_owned();
    assert_eq!(
        lire_et_decoder(dossier.chemin(), &cle_illisible, 4096).unwrap_err(),
        Echec::Introuvable
    );

    let absente = ImageRef::nouvelle("0f0e0d0c-0000-4000-8000-000000000000", bonne.key.clone());
    assert_eq!(
        lire_et_decoder(dossier.chemin(), &absente, 4096).unwrap_err(),
        Echec::Introuvable
    );

    let id_dangereux = ImageRef::nouvelle("../config", bonne.key.clone());
    assert_eq!(
        lire_et_decoder(dossier.chemin(), &id_dangereux, 4096).unwrap_err(),
        Echec::Introuvable
    );
}

#[test]
fn libelles_des_cadres() {
    assert_eq!(Echec::Introuvable.libelle(), "Image introuvable");
    assert_eq!(Echec::Format.libelle(), "Image non affichable (format)");
}

// --- Widget et cache ---

#[test]
fn place_reservee_avant_decodage_sans_sursaut() {
    let dossier = Dossier::nouveau("place");
    let reference = enregistrer(&dossier, &degrade(320, 180), ImageFormat::Png);
    let ctx = egui::Context::default();
    let mut images = Images::nouvelles(dossier.chemin().to_owned());
    let avant = montrer(&ctx, &mut images, &[&reference], onglet(1))[0];
    assert_eq!(images.etat(&reference), Some(Etat::EnAttente));
    assert_eq!(avant.size(), vec2(320.0, 180.0));
    assert_eq!(
        attendre(&ctx, &mut images, &reference, onglet(1)),
        Etat::Prete([320, 180])
    );
    let apres = montrer(&ctx, &mut images, &[&reference], onglet(1))[0];
    assert_eq!(apres, avant, "aucun sursaut quand les pixels arrivent");
    assert_eq!(images.octets(), 320 * 180 * 4);
}

#[test]
fn photo_de_12_mpx_ne_fige_pas_l_interface() {
    let dossier = Dossier::nouveau("12mpx");
    let reference = enregistrer(&dossier, &degrade(4000, 3000), ImageFormat::Jpeg);
    let ctx = egui::Context::default();
    let mut images = Images::nouvelles(dossier.chemin().to_owned());
    // Première image à vide : la construction des polices n'est pas comptée.
    montrer(&ctx, &mut images, &[], onglet(1));
    let debut = Instant::now();
    montrer(&ctx, &mut images, &[&reference], onglet(1));
    let duree = debut.elapsed();
    // Lire, déchiffrer et décoder 12 Mpx est fait par un autre fil : l'image d'interface rend la
    // main avant (structurel), et en bien moins de temps que le décodage, mesuré ici même — non
    // une borne absolue de 150 ms qu'une machine chargée dépasse sans rien figer (FR-103).
    assert_eq!(images.etat(&reference), Some(Etat::EnAttente));
    let pret = loop {
        montrer(&ctx, &mut images, &[&reference], onglet(1));
        if images.etat(&reference) != Some(Etat::EnAttente) {
            break debut.elapsed();
        }
        assert!(debut.elapsed() < Duration::from_secs(60), "jamais décodée");
        std::thread::sleep(Duration::from_millis(5));
    };
    assert!(
        duree * 4 < pret,
        "image d'interface de {duree:?} pour un décodage de {pret:?}"
    );
    // Le contexte d'essai annonce des textures de 2 048 au plus : l'image est réduite.
    assert_eq!(images.etat(&reference), Some(Etat::Prete([2048, 1536])));
}

#[test]
fn image_absente_cadre_introuvable() {
    let dossier = Dossier::nouveau("absente");
    let reference = ImageRef {
        width: 50,
        height: 10,
        ..ImageRef::nouvelle(
            "0f0e0d0c-0000-4000-8000-000000000001",
            Cle::aleatoire().en_base64(),
        )
    };
    let ctx = egui::Context::default();
    let mut images = Images::nouvelles(dossier.chemin().to_owned());
    assert_eq!(
        attendre(&ctx, &mut images, &reference, onglet(1)),
        Etat::Echec(Echec::Introuvable)
    );
    let rect = montrer(&ctx, &mut images, &[&reference], onglet(1))[0];
    assert!(
        rect.width() >= 200.0 && rect.height() >= 40.0,
        "cadre lisible : {rect:?}"
    );
    assert_eq!(images.octets(), 0);
}

#[test]
fn format_non_affichable_garde_le_fichier() {
    let dossier = Dossier::nouveau("bmp");
    let mut bmp = b"BM".to_vec();
    bmp.resize(128, 7);
    let reference = stockage::enregistrer_octets(dossier.chemin(), &bmp, "image/bmp", 4, 4).unwrap();
    let avant = stockage::lire_chiffre(dossier.chemin(), &reference.id).unwrap();
    let ctx = egui::Context::default();
    let mut images = Images::nouvelles(dossier.chemin().to_owned());
    assert_eq!(
        attendre(&ctx, &mut images, &reference, onglet(1)),
        Etat::Echec(Echec::Format)
    );
    assert_eq!(
        stockage::lire_chiffre(dossier.chemin(), &reference.id).unwrap(),
        avant
    );
    assert_eq!(
        stockage::lire(dossier.chemin(), &reference).unwrap(),
        bmp,
        "aucune perte"
    );
}

#[test]
fn afficher_ne_modifie_ni_le_fichier_ni_la_reference() {
    let dossier = Dossier::nouveau("intact");
    let reference = enregistrer(&dossier, &degrade(64, 40), ImageFormat::WebP);
    let note = Item {
        title: "Note avec une image".to_owned(),
        blocks: vec![Block {
            genre: BlockType::Image,
            text: "Légende inventée".to_owned(),
            image: Some(reference.clone()),
            ..Block::default()
        }],
        ..Item::default()
    };
    let empreinte_note = empreinte(&note);
    let fichier = stockage::fichier(dossier.chemin(), &reference.id).unwrap();
    let contenu = std::fs::read_to_string(&fichier).unwrap();
    let empreinte_fichier = empreinte_texte(&contenu);
    let date = std::fs::metadata(&fichier).unwrap().modified().unwrap();

    let ctx = egui::Context::default();
    let mut images = Images::nouvelles(dossier.chemin().to_owned());
    let bloc = &note.blocks[0];
    let image_du_bloc = bloc.image.as_ref().unwrap();
    assert_eq!(
        attendre(&ctx, &mut images, image_du_bloc, onglet(1)),
        Etat::Prete([64, 40])
    );
    for _ in 0..3 {
        montrer(&ctx, &mut images, &[image_du_bloc], onglet(1));
    }

    assert_eq!(empreinte(&note), empreinte_note);
    assert_eq!(
        empreinte_texte(&std::fs::read_to_string(&fichier).unwrap()),
        empreinte_fichier
    );
    assert_eq!(std::fs::metadata(&fichier).unwrap().modified().unwrap(), date);
    assert_eq!(
        std::fs::read_dir(stockage::dossier(dossier.chemin()))
            .unwrap()
            .count(),
        1
    );
}

#[test]
fn cache_plafonne_rend_la_moins_recente() {
    let dossier = Dossier::nouveau("plafond");
    let refs: Vec<ImageRef> = (0..3)
        .map(|_| enregistrer(&dossier, &degrade(100, 100), ImageFormat::Png))
        .collect();
    let ctx = egui::Context::default();
    // Place pour deux images de 100 × 100.
    let mut images = Images::avec_budget(dossier.chemin().to_owned(), 2 * 100 * 100 * 4);
    for r in &refs {
        assert_eq!(attendre(&ctx, &mut images, r, onglet(1)), Etat::Prete([100, 100]));
    }
    montrer(&ctx, &mut images, &[], onglet(1));
    assert!(images.octets() <= 2 * 100 * 100 * 4);
    assert_eq!(
        images.etat(&refs[0]),
        None,
        "la moins récemment montrée est rendue"
    );
    assert_eq!(images.etat(&refs[1]), Some(Etat::Prete([100, 100])));
    assert_eq!(images.etat(&refs[2]), Some(Etat::Prete([100, 100])));
}

#[test]
fn image_montree_jamais_rendue() {
    let dossier = Dossier::nouveau("montree");
    let a = enregistrer(&dossier, &degrade(100, 100), ImageFormat::Png);
    let b = enregistrer(&dossier, &degrade(100, 100), ImageFormat::Png);
    let ctx = egui::Context::default();
    // Plafond plus petit qu'une seule image : les deux montrées ensemble restent.
    let mut images = Images::avec_budget(dossier.chemin().to_owned(), 1000);
    let debut = Instant::now();
    while debut.elapsed() < Duration::from_secs(10)
        && !(images.etat(&a) == Some(Etat::Prete([100, 100]))
            && images.etat(&b) == Some(Etat::Prete([100, 100])))
    {
        montrer(&ctx, &mut images, &[&a, &b], onglet(1));
        std::thread::sleep(Duration::from_millis(5));
    }
    montrer(&ctx, &mut images, &[&a, &b], onglet(1));
    assert_eq!(images.etat(&a), Some(Etat::Prete([100, 100])));
    assert_eq!(images.etat(&b), Some(Etat::Prete([100, 100])));
    // Plus montrées : rendues à l'image suivante.
    montrer(&ctx, &mut images, &[], onglet(1));
    images.relever(&ctx);
    assert_eq!(images.octets(), 0);
}

#[test]
fn liberee_a_la_fermeture_des_onglets() {
    let dossier = Dossier::nouveau("onglets");
    let commune = enregistrer(&dossier, &degrade(30, 30), ImageFormat::Png);
    let seule = enregistrer(&dossier, &degrade(20, 20), ImageFormat::Gif);
    let ctx = egui::Context::default();
    let mut images = Images::nouvelles(dossier.chemin().to_owned());
    attendre(&ctx, &mut images, &commune, onglet(1));
    attendre(&ctx, &mut images, &seule, onglet(1));
    attendre(&ctx, &mut images, &commune, onglet(2));
    assert_eq!(images.nombre(), 2);

    images.liberer(onglet(1));
    assert_eq!(images.etat(&seule), None);
    assert_eq!(
        images.etat(&commune),
        Some(Etat::Prete([30, 30])),
        "encore ouverte dans l'onglet 2"
    );
    assert_eq!(images.octets(), 30 * 30 * 4);

    images.liberer(onglet(2));
    assert_eq!(images.nombre(), 0);
    assert_eq!(images.octets(), 0);
}

#[test]
fn une_rotation_change_de_texture() {
    let dossier = Dossier::nouveau("rotation");
    let reference = enregistrer(&dossier, &degrade(40, 20), ImageFormat::Png);
    let ctx = egui::Context::default();
    let mut images = Images::nouvelles(dossier.chemin().to_owned());
    attendre(&ctx, &mut images, &reference, onglet(1));
    let mut tournee = reference.clone();
    tournee.version += 1;
    attendre(&ctx, &mut images, &tournee, onglet(1));
    assert_eq!(images.nombre(), 1, "l'ancienne version est rendue");
    assert_eq!(images.etat(&reference), None);
    assert_eq!(images.octets(), 40 * 20 * 4);
}

#[test]
fn hors_ecran_ni_decodee_ni_demandee() {
    let dossier = Dossier::nouveau("hors-ecran");
    let reference = enregistrer(&dossier, &degrade(50, 50), ImageFormat::Png);
    let ctx = egui::Context::default();
    let mut images = Images::nouvelles(dossier.chemin().to_owned());
    let theme = theme();
    let _ = ctx.run(entree_ecran(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            // Une grande place vide pousse l'image sous le bas de la fenêtre.
            ui.allocate_space(vec2(10.0, 5000.0));
            images.afficher(ui, &reference, &zone(), onglet(1), &theme);
        });
    });
    assert_eq!(images.etat(&reference), None);
}

// --- FR-100 : robustesse ---

#[test]
fn memoire_bornee_par_fil() {
    const MIO: u64 = 1024 * 1024;
    // Photo de 12 Mpx en RGB : décodée telle quelle, bien sous le plafond.
    assert!(memoire_estimee(4000, 3000, 3, 8192) < 200 * MIO);
    // 100 Mpx en RGB : décodée puis réduite à 24 Mpx, sous le plafond.
    assert!(memoire_estimee(10_000, 10_000, 3, 16384) <= MEMOIRE_MAX_PAR_FIL);
    // 100 Mpx en RGBA 16 bits : refusée.
    assert!(memoire_estimee(10_000, 10_000, 8, 16384) > MEMOIRE_MAX_PAR_FIL);
    // PNG RGBA 16 bits de 10 000 × 10 000 annoncé dans l'en-tête : refusé sans être décodé.
    let pixel = image::ImageBuffer::<Rgba<u16>, Vec<u16>>::from_pixel(1, 1, Rgba([0, 0, 0, 65535]));
    let mut sortie = Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba16(pixel)
        .write_to(&mut sortie, ImageFormat::Png)
        .unwrap();
    let mut png = sortie.into_inner();
    png[16..20].copy_from_slice(&10_000u32.to_be_bytes());
    png[20..24].copy_from_slice(&10_000u32.to_be_bytes());
    let crc = crc32(&png[12..29]);
    png[29..33].copy_from_slice(&crc.to_be_bytes());
    let debut = Instant::now();
    assert_eq!(decoder(&png, 16384).unwrap_err(), Echec::TropGrande);
    // Refus sur l'en-tête : `TropGrande` n'est rendu qu'avant tout décodage (les pixels réels
    // ne font qu'un point). Le temps n'est qu'une seconde preuve, à borne large (FR-103) :
    // décoder 10 000 × 10 000 en 16 bits prendrait bien plus et allouerait 800 Mo.
    assert!(debut.elapsed() < Duration::from_secs(1), "refus immédiat");
}

#[test]
fn panique_du_decodeur_rattrapee() {
    let dossier = Dossier::nouveau("panique");
    let normale = enregistrer(&dossier, &degrade(30, 20), ImageFormat::Png);
    let piegee = ImageRef {
        width: 30,
        height: 20,
        ..ImageRef::nouvelle("panique-0000", normale.key.clone())
    };
    let ctx = egui::Context::default();
    let mut images = Images::nouvelles(dossier.chemin().to_owned());
    assert_eq!(
        attendre(&ctx, &mut images, &piegee, onglet(1)),
        Etat::Echec(Echec::Illisible)
    );
    // L'application continue : l'image suivante est décodée, l'équipe est complète.
    assert_eq!(
        attendre(&ctx, &mut images, &normale, onglet(1)),
        Etat::Prete([30, 20])
    );
    assert_eq!(images.fils_vivants(), decodage::FILS);
}

#[test]
fn fil_tombe_remplace() {
    let dossier = Dossier::nouveau("fil-tombe");
    let ctx = egui::Context::default();
    let mut images = Images::nouvelles(dossier.chemin().to_owned());
    let normale = enregistrer(&dossier, &degrade(16, 16), ImageFormat::Png);
    let tueuse = ImageRef::nouvelle("mort-du-fil-0001", normale.key.clone());
    // Le travail « mort-du-fil » fait tomber le fil qui le prend.
    montrer(&ctx, &mut images, &[&tueuse], onglet(1));
    let debut = Instant::now();
    while images.fils_vivants() == decodage::FILS && debut.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(images.fils_vivants() < decodage::FILS, "un fil est tombé");
    // Relancé au relevé suivant ; le décodage continue, jamais sur le fil d'interface.
    assert_eq!(
        attendre(&ctx, &mut images, &normale, onglet(1)),
        Etat::Prete([16, 16])
    );
    assert_eq!(images.fils_vivants(), decodage::FILS);
}

#[test]
fn libelle_trop_grande() {
    assert_eq!(Echec::TropGrande.libelle(), "Image non affichable (trop grande)");
}
