//! Images de la vue complète : préparation à l'insertion (FR-063) et rotation (FR-064), avec
//! les règles de `data/ImageStore.kt` d'Android (`preparer`, `reencoder`, `redressement`,
//! `echantillon`, `pivoter`).
//!
//! - La **signature** est vérifiée (`ressemble_a_une_image`, FR-006) avant tout décodeur ; seul
//!   le décodeur du format reconnu est appelé (JPEG, PNG, GIF, WEBP, BMP). HEIC et AVIF n'ont pas
//!   de décodeur ici : refusés avec un message.
//! - JPEG, PNG, GIF, WEBP de 16 Mio au plus **sans orientation EXIF** : le fichier d'origine est
//!   gardé tel quel (JPEG débarrassé de ses métadonnées, `sans_metadonnees_jpeg`).
//! - Sinon (orientation EXIF ≠ 1, BMP, fichier > 16 Mio) : décodé, **redressé**, réencodé en
//!   JPEG qualité 92 à pleine résolution ; seul un côté de plus de 8 192 px est réduit.
//! - Le décodage est borné (mémoire estimée d'après l'en-tête avant d'allouer, FR-100) et
//!   protégé contre une panique du décodeur.
//!
//! Le chiffrement et l'écriture (`note36_core::images`) se font sur le fil d'écriture : voir
//! [`enregistrer`] et [`reecrire_pivotee`].

use std::io::Cursor;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;

use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::PngEncoder;
use image::imageops::FilterType;
use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits};
use note36_core::chiffrement::{self, Cle};
use note36_core::images::{self as stockage, OCTETS_MAX};
use note36_core::modele::ImageRef;

/// Côté au-delà duquel une image réencodée est réduite (`ImageStore.COTE_SECURITE`).
pub const COTE_SECURITE: u32 = 8192;
/// Qualité JPEG des réencodages (`ImageStore.QUALITE`).
pub const QUALITE: u8 = 92;
/// Plus gros fichier lu pour une insertion (au-delà de 16 Mio il est réencodé).
pub const FICHIER_MAX: u64 = 200 * 1024 * 1024;
/// Mémoire au plus utilisée, **en tout**, pour préparer ou tourner une image : fichier lu,
/// décodage, redressement, réduction et réencodage (FR-117, voir [`memoire_preparation`]).
pub const MEMOIRE_MAX: u64 = 1536 * 1024 * 1024;

/// Image prête à être chiffrée : octets à garder, type, dimensions.
#[derive(Clone, PartialEq, Eq)]
pub struct ImagePreparee {
    pub octets: Vec<u8>,
    pub mime: &'static str,
    pub largeur: u32,
    pub hauteur: u32,
}

impl std::fmt::Debug for ImagePreparee {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Jamais les octets d'une image dans un journal.
        f.debug_struct("ImagePreparee")
            .field("octets", &self.octets.len())
            .field("mime", &self.mime)
            .field("largeur", &self.largeur)
            .field("hauteur", &self.hauteur)
            .finish()
    }
}

/// Pourquoi une image n'a pas pu être insérée ou tournée (message montré tel quel).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RefusImage {
    PasUneImage,
    FormatNonPrisEnCharge,
    Illisible,
    TropGrande,
    Fichier(String),
    Stockage(String),
    /// Écriture d'image impossible ici (aucun fil d'écriture pour les images).
    Indisponible,
}

impl RefusImage {
    pub fn message(&self) -> String {
        match self {
            RefusImage::PasUneImage => "Ce fichier n’est pas une image reconnue.".into(),
            RefusImage::FormatNonPrisEnCharge => {
                "Ce format d’image n’est pas pris en charge (JPEG, PNG, GIF, WEBP ou BMP).".into()
            }
            RefusImage::Illisible => "Cette image est illisible.".into(),
            RefusImage::TropGrande => "Cette image est trop grande pour être insérée.".into(),
            RefusImage::Fichier(raison) => format!("Lecture du fichier impossible : {raison}."),
            RefusImage::Stockage(raison) => format!("Enregistrement de l’image impossible : {raison}."),
            RefusImage::Indisponible => "Cette action sur l’image n’est pas disponible ici.".into(),
        }
    }
}

/// Format d'après la signature, parmi ceux qu'on sait décoder.
fn format_de(octets: &[u8]) -> Option<ImageFormat> {
    match stockage::type_conserve(octets) {
        Some("image/jpeg") => Some(ImageFormat::Jpeg),
        Some("image/png") => Some(ImageFormat::Png),
        Some("image/gif") => Some(ImageFormat::Gif),
        Some("image/webp") => Some(ImageFormat::WebP),
        _ if octets.starts_with(b"BM") => Some(ImageFormat::Bmp),
        _ => None,
    }
}

/// Décodeur du format imposé, avec des limites (aucune allocation au-delà de [`MEMOIRE_MAX`]).
fn decodeur(octets: &[u8], format: ImageFormat) -> Result<impl ImageDecoder + '_, RefusImage> {
    let mut lecteur = ImageReader::with_format(Cursor::new(octets), format);
    let mut limites = Limits::default();
    limites.max_alloc = Some(MEMOIRE_MAX);
    lecteur.limits(limites);
    lecteur.into_decoder().map_err(|_| RefusImage::Illisible)
}

/// Ce que la préparation fera de l'image décodée (pour [`memoire_preparation`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Traitement {
    /// Quart de tour (redressement EXIF ou rotation) : une seconde image entière le temps de
    /// la copie.
    pub quart_de_tour: bool,
    /// Réencodage en PNG (sinon JPEG, par une copie RGB).
    pub png: bool,
    /// Plus grand côté ramené à [`COTE_SECURITE`] (préparation ; une rotation ne réduit pas).
    pub reduction: bool,
}

/// Mémoire au plus utilisée (octets) pour préparer ou tourner une image de `largeur × hauteur`
/// décodée en `octets_par_pixel`, lue d'un fichier de `octets_lus` octets gardé tout du long
/// (FR-117). Le pic est le plus grand de ces moments :
///
/// - décodage : fichier + image décodée, comptée deux fois (tampons internes du décodeur) ;
/// - quart de tour : fichier + deux images entières (`rotate90` copie) ;
/// - réduction au-delà de [`COTE_SECURITE`] : fichier + image + tampon flottant RGBA
///   (`largeur × nouvelle hauteur × 16`, passe verticale de `imageops::resize`) + image réduite ;
/// - réencodage : fichier + image finale + copie RGB (JPEG) + sortie (bornée à 4 octets par
///   pixel).
pub fn memoire_preparation(
    octets_lus: u64,
    largeur: u32,
    hauteur: u32,
    octets_par_pixel: u64,
    traitement: Traitement,
) -> u64 {
    let (l, h) = (u64::from(largeur), u64::from(hauteur));
    let image = l.saturating_mul(h).saturating_mul(octets_par_pixel);
    let mut pic = image.saturating_mul(2);
    // Côtés après redressement : un quart de tour les échange.
    let (l, h) = if traitement.quart_de_tour { (h, l) } else { (l, h) };
    let (l2, h2) = if traitement.reduction && l.max(h) > u64::from(COTE_SECURITE) {
        let cote = u64::from(COTE_SECURITE);
        if l >= h {
            (cote, (h * cote).div_ceil(l).max(1))
        } else {
            ((l * cote).div_ceil(h).max(1), cote)
        }
    } else {
        (l, h)
    };
    let finale = l2.saturating_mul(h2).saturating_mul(octets_par_pixel);
    if (l2, h2) != (l, h) {
        let flottant = l.saturating_mul(h2).saturating_mul(16);
        pic = pic.max(image.saturating_add(flottant).saturating_add(finale));
    }
    let rgb = if traitement.png {
        0
    } else {
        l2.saturating_mul(h2).saturating_mul(3)
    };
    let sortie = l2.saturating_mul(h2).saturating_mul(4);
    pic = pic.max(finale.saturating_add(rgb).saturating_add(sortie));
    octets_lus.saturating_add(pic)
}

/// Refus si la préparation dépasserait [`MEMOIRE_MAX`] : jamais d'allocation qui échoue (et
/// arrête le processus) au milieu.
fn dans_le_budget(
    octets_lus: usize,
    d: &impl ImageDecoder,
    traitement: Traitement,
) -> Result<(), RefusImage> {
    let (largeur, hauteur) = d.dimensions();
    let par_pixel = u64::from(d.color_type().bytes_per_pixel());
    let memoire = memoire_preparation(octets_lus as u64, largeur, hauteur, par_pixel, traitement);
    if memoire > MEMOIRE_MAX {
        Err(RefusImage::TropGrande)
    } else {
        Ok(())
    }
}

/// Exécute `f` en rendant « illisible » si le décodeur panique (FR-100).
fn garde<T>(f: impl FnOnce() -> Result<T, RefusImage>) -> Result<T, RefusImage> {
    catch_unwind(AssertUnwindSafe(f)).unwrap_or(Err(RefusImage::Illisible))
}

/// Prépare des octets à insérer (`ImageStore.preparer`).
pub fn preparer(brut: &[u8]) -> Result<ImagePreparee, RefusImage> {
    garde(|| preparer_sans_garde(brut))
}

fn preparer_sans_garde(brut: &[u8]) -> Result<ImagePreparee, RefusImage> {
    if !stockage::ressemble_a_une_image(brut) {
        return Err(RefusImage::PasUneImage);
    }
    let format = format_de(brut).ok_or(RefusImage::FormatNonPrisEnCharge)?;
    let mut d = decodeur(brut, format)?;
    let (largeur, hauteur) = d.dimensions();
    if largeur == 0 || hauteur == 0 {
        return Err(RefusImage::Illisible);
    }
    let orientation = d.orientation().unwrap_or(Orientation::NoTransforms);
    if let Some(mime) = stockage::type_conserve(brut)
        && brut.len() <= OCTETS_MAX
        && orientation == Orientation::NoTransforms
    {
        let octets = if mime == "image/jpeg" {
            stockage::sans_metadonnees_jpeg(brut)
        } else {
            brut.to_vec()
        };
        return Ok(ImagePreparee {
            octets,
            mime,
            largeur,
            hauteur,
        });
    }
    let quart_de_tour = matches!(
        orientation,
        Orientation::Rotate90
            | Orientation::Rotate270
            | Orientation::Rotate90FlipH
            | Orientation::Rotate270FlipH
    );
    dans_le_budget(
        brut.len(),
        &d,
        Traitement {
            quart_de_tour,
            png: false,
            reduction: true,
        },
    )?;
    let mut image = DynamicImage::from_decoder(d).map_err(|_| RefusImage::Illisible)?;
    image.apply_orientation(orientation);
    let image = reduire(image);
    encoder(&image, false)
}

/// Ramène le plus grand côté à [`COTE_SECURITE`] au plus (rapport gardé).
fn reduire(image: DynamicImage) -> DynamicImage {
    if image.width().max(image.height()) > COTE_SECURITE {
        image.resize(COTE_SECURITE, COTE_SECURITE, FilterType::Triangle)
    } else {
        image
    }
}

/// Encode en PNG (`png`) ou en JPEG qualité 92 (transparence perdue).
fn encoder(image: &DynamicImage, png: bool) -> Result<ImagePreparee, RefusImage> {
    let mut sortie = Vec::new();
    let resultat = if png {
        image.write_with_encoder(PngEncoder::new(&mut sortie))
    } else {
        DynamicImage::ImageRgb8(image.to_rgb8())
            .write_with_encoder(JpegEncoder::new_with_quality(&mut sortie, QUALITE))
    };
    resultat.map_err(|_| RefusImage::Illisible)?;
    Ok(ImagePreparee {
        octets: sortie,
        mime: if png { "image/png" } else { "image/jpeg" },
        largeur: image.width(),
        hauteur: image.height(),
    })
}

/// Pixels RGBA (presse-papiers) en PNG, sans perte et à pleine résolution (FR-138). Une image
/// entièrement opaque (capture d'écran) est écrite en RGB : un quart d'octets en moins, donc
/// moins souvent au-delà des 16 Mio qui obligeraient à la réencoder en JPEG (`preparer`).
pub fn png_de_rgba(largeur: usize, hauteur: usize, rgba: &[u8]) -> Result<Vec<u8>, RefusImage> {
    let (l, h) = (
        u32::try_from(largeur).map_err(|_| RefusImage::TropGrande)?,
        u32::try_from(hauteur).map_err(|_| RefusImage::TropGrande)?,
    );
    // Pixels reçus + leur copie + copie RGB d'une image opaque + sortie PNG (bornée à 4 octets
    // par pixel).
    if (largeur as u64).saturating_mul(hauteur as u64).saturating_mul(15) > MEMOIRE_MAX {
        return Err(RefusImage::TropGrande);
    }
    let image = image::RgbaImage::from_raw(l, h, rgba.to_vec()).ok_or(RefusImage::Illisible)?;
    let image = if image.pixels().all(|p| p[3] == u8::MAX) {
        DynamicImage::ImageRgb8(DynamicImage::ImageRgba8(image).to_rgb8())
    } else {
        DynamicImage::ImageRgba8(image)
    };
    Ok(encoder(&image, true)?.octets)
}

/// Lit un fichier à insérer (au plus [`FICHIER_MAX`]) puis le prépare.
pub fn preparer_fichier(chemin: &Path) -> Result<ImagePreparee, RefusImage> {
    let taille = std::fs::metadata(chemin)
        .map_err(|e| RefusImage::Fichier(e.kind().to_string()))?
        .len();
    if taille > FICHIER_MAX {
        return Err(RefusImage::TropGrande);
    }
    let octets = std::fs::read(chemin).map_err(|e| RefusImage::Fichier(e.kind().to_string()))?;
    preparer(&octets)
}

/// Fait tourner l'image d'un quart de tour par unité de `quarts` (positif : sens des aiguilles
/// d'une montre) ; un PNG reste PNG, le reste devient JPEG 92 (`ImageStore.pivoter`).
pub fn pivoter(octets: &[u8], mime: &str, quarts: i32) -> Result<ImagePreparee, RefusImage> {
    garde(|| {
        let format = format_de(octets).ok_or(RefusImage::FormatNonPrisEnCharge)?;
        let d = decodeur(octets, format)?;
        dans_le_budget(
            octets.len(),
            &d,
            Traitement {
                quart_de_tour: true,
                png: mime == "image/png",
                reduction: false,
            },
        )?;
        let image = DynamicImage::from_decoder(d).map_err(|_| RefusImage::Illisible)?;
        let tournee = match quarts.rem_euclid(4) {
            1 => image.rotate90(),
            2 => image.rotate180(),
            3 => image.rotate270(),
            _ => image,
        };
        encoder(&tournee, mime == "image/png")
    })
}

/// Chiffre et écrit une image préparée sous une clé et un identifiant neufs (sur le fil
/// d'écriture) ; rend la référence complète (`mime`, `width`, `height`).
pub fn enregistrer(dossier: &Path, image: &ImagePreparee) -> Result<ImageRef, RefusImage> {
    let largeur = i32::try_from(image.largeur).map_err(|_| RefusImage::TropGrande)?;
    let hauteur = i32::try_from(image.hauteur).map_err(|_| RefusImage::TropGrande)?;
    stockage::enregistrer_octets(dossier, &image.octets, image.mime, largeur, hauteur)
        .map_err(|e| RefusImage::Stockage(e.to_string()))
}

/// Copie d'une image pour des cellules copiées puis collées dans 36Note (D-064,
/// `ImageStore.dupliquer` d'Android 1.27) : **un nouveau fichier, sous une clé et un identifiant
/// neufs** — jamais deux références au même fichier, effacer l'une détruirait l'autre. Les octets
/// déchiffrés sont recopiés tels quels (aucun réencodage : la résolution reste celle de
/// l'original, D-062) ; tailles et champs inconnus gardés, `version` remise à 0.
pub fn dupliquer(dossier: &Path, reference: &ImageRef) -> Result<ImageRef, RefusImage> {
    let octets = stockage::lire(dossier, reference).map_err(|e| RefusImage::Stockage(e.to_string()))?;
    let neuve = stockage::enregistrer_octets(
        dossier,
        &octets,
        &reference.mime,
        reference.width,
        reference.height,
    )
    .map_err(|e| RefusImage::Stockage(e.to_string()))?;
    Ok(ImageRef {
        id: neuve.id,
        key: neuve.key,
        version: 0,
        ..reference.clone()
    })
}

/// Tourne l'image de `reference` et réécrit son fichier **sous le même identifiant et avec la
/// même clé** ; rend la référence avec largeur et hauteur à jour, le type et `version` + 1.
/// `largeur_pc` et `largeur_telephone` ne changent pas.
pub fn reecrire_pivotee(dossier: &Path, reference: &ImageRef, quarts: i32) -> Result<ImageRef, RefusImage> {
    let octets = stockage::lire(dossier, reference).map_err(|e| RefusImage::Stockage(e.to_string()))?;
    let tournee = pivoter(&octets, &reference.mime, quarts)?;
    let cle = Cle::depuis_base64(&reference.key).map_err(|e| RefusImage::Stockage(e.to_string()))?;
    let contenu =
        chiffrement::chiffrer(&cle, &tournee.octets).map_err(|e| RefusImage::Stockage(e.to_string()))?;
    stockage::remplacer_chiffre(dossier, &reference.id, &contenu)
        .map_err(|e| RefusImage::Stockage(e.to_string()))?;
    let mut nouvelle = reference.clone();
    nouvelle.width = i32::try_from(tournee.largeur).map_err(|_| RefusImage::TropGrande)?;
    nouvelle.height = i32::try_from(tournee.hauteur).map_err(|_| RefusImage::TropGrande)?;
    nouvelle.mime = tournee.mime.to_owned();
    nouvelle.version += 1;
    Ok(nouvelle)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgb, RgbImage, Rgba, RgbaImage};

    /// JPEG inventé de `l × h`, coin haut gauche rouge.
    fn jpeg(l: u32, h: u32) -> Vec<u8> {
        let mut img = RgbImage::from_pixel(l, h, Rgb([0, 0, 255]));
        img.put_pixel(0, 0, Rgb([255, 0, 0]));
        let mut sortie = Vec::new();
        DynamicImage::ImageRgb8(img)
            .write_with_encoder(JpegEncoder::new_with_quality(&mut sortie, 90))
            .unwrap();
        sortie
    }

    fn png(l: u32, h: u32) -> Vec<u8> {
        let img = RgbaImage::from_pixel(l, h, Rgba([10, 200, 30, 128]));
        let mut sortie = Vec::new();
        DynamicImage::ImageRgba8(img)
            .write_with_encoder(PngEncoder::new(&mut sortie))
            .unwrap();
        sortie
    }

    /// Insère un segment APP1 EXIF minimal (TIFF petit-boutiste, une entrée Orientation) juste
    /// après SOI.
    fn avec_exif(jpeg: &[u8], orientation: u16) -> Vec<u8> {
        let mut tiff = vec![b'I', b'I', 42, 0, 8, 0, 0, 0, 1, 0];
        tiff.extend_from_slice(&0x0112u16.to_le_bytes());
        tiff.extend_from_slice(&3u16.to_le_bytes());
        tiff.extend_from_slice(&1u32.to_le_bytes());
        tiff.extend_from_slice(&orientation.to_le_bytes());
        tiff.extend_from_slice(&[0, 0, 0, 0, 0, 0]);
        let mut charge = b"Exif\0\0".to_vec();
        charge.extend_from_slice(&tiff);
        let longueur = u16::try_from(charge.len() + 2).unwrap();
        let mut sortie = jpeg[..2].to_vec();
        sortie.extend_from_slice(&[0xFF, 0xE1]);
        sortie.extend_from_slice(&longueur.to_be_bytes());
        sortie.extend_from_slice(&charge);
        sortie.extend_from_slice(&jpeg[2..]);
        sortie
    }

    #[test]
    fn origine_gardee_ou_redressee() {
        // PNG sans orientation : octets identiques.
        let p = png(30, 20);
        let preparee = preparer(&p).unwrap();
        assert_eq!(preparee.octets, p);
        assert_eq!(
            (preparee.mime, preparee.largeur, preparee.hauteur),
            ("image/png", 30, 20)
        );
        // JPEG avec EXIF orientation 1 : gardé, métadonnées retirées.
        let j = avec_exif(&jpeg(40, 10), 1);
        let preparee = preparer(&j).unwrap();
        assert_eq!(preparee.octets, stockage::sans_metadonnees_jpeg(&j));
        assert!(preparee.octets.len() < j.len());
        assert_eq!((preparee.largeur, preparee.hauteur), (40, 10));
        // Orientation 6 (90° horaire) : redressée, réencodée en JPEG, dimensions échangées.
        let tourne = avec_exif(&jpeg(40, 10), 6);
        let preparee = preparer(&tourne).unwrap();
        assert_eq!(
            (preparee.mime, preparee.largeur, preparee.hauteur),
            ("image/jpeg", 10, 40)
        );
        assert_ne!(preparee.octets, stockage::sans_metadonnees_jpeg(&tourne));
        // Le coin rouge est passé en haut à droite.
        let relue = image::load_from_memory(&preparee.octets).unwrap().to_rgb8();
        let coin = relue.get_pixel(9, 0);
        assert!(coin[0] > 150 && coin[2] < 120, "{coin:?}");
    }

    #[test]
    fn bmp_reencode_et_refus() {
        let img = RgbImage::from_pixel(12, 7, Rgb([1, 2, 3]));
        let mut bmp = Vec::new();
        DynamicImage::ImageRgb8(img)
            .write_to(&mut Cursor::new(&mut bmp), ImageFormat::Bmp)
            .unwrap();
        let preparee = preparer(&bmp).unwrap();
        assert_eq!(
            (preparee.mime, preparee.largeur, preparee.hauteur),
            ("image/jpeg", 12, 7)
        );
        assert!(preparee.octets.starts_with(&[0xFF, 0xD8, 0xFF]));
        assert_eq!(preparer(b"bonjour, pas une image"), Err(RefusImage::PasUneImage));
        // Conteneur HEIC : reconnu comme image, mais pas de décodeur.
        let heic = b"\0\0\0\x18ftypheic\0\0\0\0mif1heic";
        assert_eq!(preparer(heic), Err(RefusImage::FormatNonPrisEnCharge));
        // Signature PNG suivie de n'importe quoi : illisible, sans panique.
        let mut faux = png(4, 4);
        faux.truncate(20);
        faux.extend_from_slice(&[0xAB; 40]);
        assert_eq!(preparer(&faux).err(), Some(RefusImage::Illisible));
    }

    #[test]
    fn cote_reduit_au_dela_de_8192() {
        // Un BMP 9000 × 2 (réencodé) est ramené à 8192 de large.
        let img = RgbImage::from_pixel(9000, 2, Rgb([9, 9, 9]));
        let mut bmp = Vec::new();
        DynamicImage::ImageRgb8(img)
            .write_to(&mut Cursor::new(&mut bmp), ImageFormat::Bmp)
            .unwrap();
        let preparee = preparer(&bmp).unwrap();
        assert_eq!(preparee.largeur, COTE_SECURITE);
        assert!(preparee.hauteur >= 1);
    }

    #[test]
    fn rotation_meme_id_meme_cle() {
        let dossier = std::env::temp_dir().join(format!("36note-image-page-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dossier);
        let png = png(30, 20);
        let reference = enregistrer(&dossier, &preparer(&png).unwrap()).unwrap();
        assert_eq!((reference.width, reference.height), (30, 20));
        let mut avec_largeurs = reference.clone();
        avec_largeurs.largeur_pc = 300;
        avec_largeurs.largeur_telephone = 0.5;
        let tournee = reecrire_pivotee(&dossier, &avec_largeurs, 1).unwrap();
        assert_eq!(
            (tournee.id.as_str(), tournee.key.as_str()),
            (reference.id.as_str(), reference.key.as_str())
        );
        assert_eq!((tournee.width, tournee.height, tournee.version), (20, 30, 1));
        assert_eq!(tournee.mime, "image/png", "un PNG reste PNG");
        assert_eq!((tournee.largeur_pc, tournee.largeur_telephone), (300, 0.5));
        let relue = stockage::lire(&dossier, &tournee).unwrap();
        assert!(relue.starts_with(&[0x89, b'P', b'N', b'G']));
        // Un JPEG tourné à gauche reste JPEG.
        let j = enregistrer(&dossier, &preparer(&jpeg(8, 4)).unwrap()).unwrap();
        let g = reecrire_pivotee(&dossier, &j, -1).unwrap();
        assert_eq!((g.width, g.height, g.mime.as_str()), (4, 8, "image/jpeg"));
        let _ = std::fs::remove_dir_all(&dossier);
    }

    /// En-tête BMP 24 bits de `l × h` sans aucun pixel : les dimensions sont lues, rien n'est
    /// décodé.
    fn entete_bmp(l: i32, h: i32) -> Vec<u8> {
        let mut bmp = b"BM".to_vec();
        bmp.extend_from_slice(&54u32.to_le_bytes());
        bmp.extend_from_slice(&[0; 4]);
        bmp.extend_from_slice(&54u32.to_le_bytes());
        bmp.extend_from_slice(&40u32.to_le_bytes());
        bmp.extend_from_slice(&l.to_le_bytes());
        bmp.extend_from_slice(&h.to_le_bytes());
        bmp.extend_from_slice(&1u16.to_le_bytes());
        bmp.extend_from_slice(&24u16.to_le_bytes());
        bmp.extend_from_slice(&[0; 24]);
        bmp
    }

    #[test]
    fn budget_total_de_la_preparation() {
        const JPEG: Traitement = Traitement {
            quart_de_tour: false,
            png: false,
            reduction: true,
        };
        // Photo de 48 Mpx redressée : bien en deçà.
        let redressee = Traitement {
            quart_de_tour: true,
            ..JPEG
        };
        assert!(memoire_preparation(20 << 20, 8000, 6000, 3, redressee) < MEMOIRE_MAX / 2);
        // 20 000 × 9 000 : décodage et copie tenaient dans l'ancienne estimation (8 octets par
        // pixel), mais la réduction (tampon flottant) dépasse le budget total.
        assert!(u64::from(20_000u32) * 9_000 * 8 <= MEMOIRE_MAX);
        assert!(memoire_preparation(54, 20_000, 9_000, 3, JPEG) > MEMOIRE_MAX);
        // Le fichier lu, gardé tout du long, compte en entier.
        let sans = memoire_preparation(0, 8000, 6000, 3, redressee);
        assert_eq!(
            memoire_preparation(FICHIER_MAX, 8000, 6000, 3, redressee),
            sans + FICHIER_MAX
        );
        // Rotation d'un PNG RGBA de 8 192² : acceptée ; en RGBA 16 bits de 11 000², refusée.
        let rotation_png = Traitement {
            quart_de_tour: true,
            png: true,
            reduction: false,
        };
        assert!(memoire_preparation(0, 8192, 8192, 4, rotation_png) <= MEMOIRE_MAX);
        assert!(memoire_preparation(0, 11_000, 11_000, 8, rotation_png) > MEMOIRE_MAX);
        // Aucun débordement sur des dimensions absurdes.
        assert_eq!(memoire_preparation(1, u32::MAX, u32::MAX, 16, JPEG), u64::MAX);

        // Par les vrais chemins : refus avant toute allocation, sans arrêter le processus.
        assert_eq!(preparer(&entete_bmp(20_000, 9_000)), Err(RefusImage::TropGrande));
        assert_eq!(png_de_rgba(20_000, 20_000, &[]), Err(RefusImage::TropGrande));
        // Un en-tête raisonnable sans pixels reste « illisible » (pas « trop grande »).
        assert_eq!(preparer(&entete_bmp(64, 64)), Err(RefusImage::Illisible));
    }

    #[test]
    fn presse_papiers_en_png() {
        let rgba = vec![255u8; 3 * 2 * 4];
        let octets = png_de_rgba(3, 2, &rgba).unwrap();
        let preparee = preparer(&octets).unwrap();
        assert_eq!(
            (preparee.mime, preparee.largeur, preparee.hauteur),
            ("image/png", 3, 2)
        );
        assert_eq!(png_de_rgba(3, 3, &rgba), Err(RefusImage::Illisible));
    }

    /// FR-138 : une capture collée garde sa résolution et ses pixels (PNG sans perte) ; opaque,
    /// elle est écrite en RGB, avec transparence en RGBA.
    #[test]
    fn presse_papiers_sans_perte_ni_reduction() {
        let (l, h) = (1920usize, 1080usize);
        let mut rgba = Vec::with_capacity(l * h * 4);
        for y in 0..h {
            for x in 0..l {
                rgba.extend_from_slice(&[(x % 251) as u8, (y % 241) as u8, ((x * y) % 239) as u8, 255]);
            }
        }
        let octets = png_de_rgba(l, h, &rgba).unwrap();
        let preparee = preparer(&octets).unwrap();
        assert_eq!(preparee.octets, octets, "gardé tel quel, pas réencodé");
        assert_eq!((preparee.largeur, preparee.hauteur), (1920, 1080));
        let relue = image::load_from_memory(&octets).unwrap();
        assert_eq!(relue.color(), image::ColorType::Rgb8, "opaque : RGB");
        assert_eq!(relue.to_rgba8().into_raw(), rgba, "pixel pour pixel");
        // Avec de la transparence : RGBA, pixels gardés.
        rgba[3] = 7;
        let relue = image::load_from_memory(&png_de_rgba(l, h, &rgba).unwrap()).unwrap();
        assert_eq!(relue.color(), image::ColorType::Rgba8);
        assert_eq!(relue.to_rgba8().into_raw(), rgba);
    }
}
