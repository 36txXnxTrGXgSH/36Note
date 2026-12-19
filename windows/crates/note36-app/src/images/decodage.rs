//! Lecture, déchiffrement et décodage des images (FR-037), **hors du fil d'interface** : une
//! petite équipe de fils reçoit les demandes et rend des `ColorImage` prêtes à devenir des
//! textures. Le fil d'interface ne fait que poser la demande et relever les résultats.
//!
//! Seuls JPEG, PNG, GIF (première image) et WEBP sont décodés : le format est reconnu par sa
//! signature (`note36_core::images::type_conserve`) **avant** d'appeler le décodeur, auquel il
//! est imposé. La crate `image` peut compiler d'autres décodeurs (fonctionnalités unifiées par
//! Cargo avec eframe et arboard), ils ne sont jamais atteints d'ici.

use std::io::Cursor;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, PoisonError};

use egui::ColorImage;
use image::imageops::FilterType;
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits};
use note36_core::images::{self as stockage, ErreurImage};
use note36_core::modele::ImageRef;

use super::CleImage;

/// Mémoire au plus utilisée par un fil pour une image (FR-100) : tampon décodé, image réduite,
/// conversion RGBA et `ColorImage` comprises (voir [`memoire_estimee`]). Les dimensions sont
/// lues dans l'en-tête **avant** de décoder : une image qui dépasserait est refusée sans rien
/// allouer (garde aussi contre les « bombes » : quelques kilo-octets annonçant 100 000 × 100 000
/// pixels).
pub const MEMOIRE_MAX_PAR_FIL: u64 = 600 * 1024 * 1024;

/// Pixels au plus gardés par texture : au-delà, l'image est réduite (rapport gardé). Une photo
/// de 12 Mpx passe telle quelle (48 Mio) ; une de 50 Mpx est ramenée à 24 Mpx (96 Mio).
pub const PIXELS_MAX: u64 = 24_000_000;

/// Nombre de fils de décodage.
pub const FILS: usize = 2;

/// Pourquoi une image ne s'affiche pas. Aucune variante ne porte de clé ni d'octet d'image.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Echec {
    /// Fichier absent, identifiant invalide ou clé qui ne déchiffre pas.
    Introuvable,
    /// Format que 36Note pour Windows n'affiche pas (HEIC, BMP, AVIF…). Le fichier est gardé
    /// tel quel.
    Format,
    /// Format reconnu mais contenu abîmé, ou décodeur tombé en panique (FR-100).
    Illisible,
    /// Dimensions telles que le décodage dépasserait [`MEMOIRE_MAX_PAR_FIL`] (FR-100).
    TropGrande,
}

impl Echec {
    /// Texte du cadre affiché à la place de l'image.
    pub fn libelle(self) -> &'static str {
        match self {
            Echec::Introuvable => "Image introuvable",
            Echec::Format => "Image non affichable (format)",
            Echec::Illisible => "Image non affichable (contenu illisible)",
            Echec::TropGrande => "Image non affichable (trop grande)",
        }
    }
}

/// Format de décodage d'après la signature ; `None` pour tout autre format.
pub fn format_affichable(octets: &[u8]) -> Option<ImageFormat> {
    match stockage::type_conserve(octets)? {
        "image/jpeg" => Some(ImageFormat::Jpeg),
        "image/png" => Some(ImageFormat::Png),
        "image/gif" => Some(ImageFormat::Gif),
        "image/webp" => Some(ImageFormat::WebP),
        _ => None,
    }
}

/// Décode des octets en clair : première image d'un GIF ou d'un WEBP animé, réduite si elle
/// dépasse `cote_max` (côté de texture le plus grand que la carte graphique accepte) ou
/// [`PIXELS_MAX`].
pub fn decoder(octets: &[u8], cote_max: usize) -> Result<ColorImage, Echec> {
    let format = format_affichable(octets).ok_or(Echec::Format)?;
    let mut lecteur = ImageReader::with_format(Cursor::new(octets), format);
    let mut limites = Limits::default();
    limites.max_alloc = Some(MEMOIRE_MAX_PAR_FIL);
    lecteur.limits(limites);
    let decodeur = lecteur.into_decoder().map_err(|_| Echec::Illisible)?;
    // En-tête seulement : rien n'est encore décodé.
    let (largeur, hauteur) = decodeur.dimensions();
    let octets_par_pixel = u64::from(decodeur.color_type().bytes_per_pixel());
    if memoire_estimee(largeur, hauteur, octets_par_pixel, cote_max) > MEMOIRE_MAX_PAR_FIL {
        return Err(Echec::TropGrande);
    }
    let image = DynamicImage::from_decoder(decodeur).map_err(|_| Echec::Illisible)?;
    // Réduite d'abord, dans son format d'origine : la conversion RGBA ne porte que sur l'image
    // réduite.
    let image = reduire(image, cote_max);
    let rgba = image.into_rgba8();
    let taille = [rgba.width() as usize, rgba.height() as usize];
    Ok(ColorImage::from_rgba_unmultiplied(taille, rgba.as_raw()))
}

/// Dimensions bornées par `cote_max` et [`PIXELS_MAX`], rapport gardé ; `None` si l'image
/// tient déjà.
pub fn dimensions_reduites(largeur: u32, hauteur: u32, cote_max: usize) -> Option<(u32, u32)> {
    let cote_max = cote_max.max(1) as f64;
    let (l, h) = (f64::from(largeur.max(1)), f64::from(hauteur.max(1)));
    let echelle = (cote_max / l)
        .min(cote_max / h)
        .min((PIXELS_MAX as f64 / (l * h)).sqrt());
    if echelle >= 1.0 {
        return None;
    }
    let nl = ((l * echelle).floor() as u32).max(1);
    let nh = ((h * echelle).floor() as u32).max(1);
    Some((nl, nh))
}

/// Mémoire au plus utilisée pour décoder une image de `largeur` × `hauteur` à `octets_par_pixel`
/// (16 bits par canal : jusqu'à 8) : tampon décodé + image réduite dans le même format +
/// conversion RGBA + `ColorImage` (ces deux-là à 4 octets par pixel de l'image réduite). Borne
/// haute : les tampons ne sont pas tous vivants en même temps.
pub fn memoire_estimee(largeur: u32, hauteur: u32, octets_par_pixel: u64, cote_max: usize) -> u64 {
    let n = u64::from(largeur) * u64::from(hauteur);
    let m = match dimensions_reduites(largeur, hauteur, cote_max) {
        Some((l, h)) => u64::from(l) * u64::from(h),
        None => n,
    };
    let reduite = if m < n { m * octets_par_pixel } else { 0 };
    n * octets_par_pixel + reduite + 8 * m
}

fn reduire(image: DynamicImage, cote_max: usize) -> DynamicImage {
    match dimensions_reduites(image.width(), image.height(), cote_max) {
        Some((l, h)) => image.resize_exact(l, h, FilterType::Triangle),
        None => image,
    }
}

/// Lit, déchiffre (FR-006) et décode l'image d'une référence. Ne modifie rien : ni le fichier,
/// ni la référence.
pub fn lire_et_decoder(
    dossier_donnees: &Path,
    reference: &ImageRef,
    cote_max: usize,
) -> Result<ColorImage, Echec> {
    let octets = stockage::lire(dossier_donnees, reference).map_err(|e| match e {
        ErreurImage::PasUneImage => Echec::Format,
        _ => Echec::Introuvable,
    })?;
    decoder(&octets, cote_max)
}

/// Une demande de décodage.
pub struct Travail {
    pub cle: CleImage,
    pub dossier: PathBuf,
    pub reference: ImageRef,
    pub cote_max: usize,
    /// Réveille l'interface quand le résultat est prêt.
    pub reveil: egui::Context,
}

/// Un résultat de décodage.
pub struct Resultat {
    pub cle: CleImage,
    pub issue: Result<ColorImage, Echec>,
}

/// Fait le travail et le rend ; une panique du décodeur est rattrapée et donne
/// [`Echec::Illisible`] (FR-100). Le profil de publication garde `panic = "unwind"` (D-029)
/// pour que ce rattrapage fonctionne aussi dans la version publiée.
fn traiter(travail: Travail) -> Resultat {
    let issue = catch_unwind(AssertUnwindSafe(|| {
        #[cfg(test)]
        if travail.reference.id.starts_with("panique-") {
            panic!("panique d’essai du décodeur");
        }
        lire_et_decoder(&travail.dossier, &travail.reference, travail.cote_max)
    }))
    .unwrap_or(Err(Echec::Illisible));
    Resultat {
        cle: travail.cle,
        issue,
    }
}

/// L'équipe de fils de décodage. Les demandes attendent dans une file que l'équipe garde
/// elle-même : un fil tombé ne la perd pas, il est remplacé à la demande ou au relevé suivant.
/// Le décodage ne se fait **jamais** sur le fil d'interface. Les fils s'arrêtent d'eux-mêmes
/// quand l'équipe est détruite (file fermée).
pub struct Equipe {
    envoi: Sender<Travail>,
    reception: Arc<Mutex<Receiver<Travail>>>,
    retour_envoi: Sender<Resultat>,
    retour: Receiver<Resultat>,
    /// Fils en vie (décrémenté par chaque fil qui s'arrête, même en panique).
    vivants: Arc<AtomicUsize>,
    /// Numéro du prochain fil (nom du fil).
    prochain: usize,
}

impl Default for Equipe {
    fn default() -> Self {
        let (envoi, reception) = mpsc::channel();
        let (retour_envoi, retour) = mpsc::channel();
        Self {
            envoi,
            reception: Arc::new(Mutex::new(reception)),
            retour_envoi,
            retour,
            vivants: Arc::new(AtomicUsize::new(0)),
            prochain: 0,
        }
    }
}

/// Tenu par chaque fil : le compte des vivants baisse quand le fil s'arrête, panique comprise.
struct Vivant(Arc<AtomicUsize>);

impl Drop for Vivant {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

impl Equipe {
    /// Met un travail dans la file et s'assure que des fils la vident.
    pub fn confier(&mut self, travail: Travail) {
        // La file vit autant que l'équipe : l'envoi n'échoue pas.
        let _ = self.envoi.send(travail);
        self.assurer_fils();
    }

    /// Fils en vie.
    pub fn vivants(&self) -> usize {
        self.vivants.load(Ordering::Acquire)
    }

    /// Relance les fils manquants (jusqu'à [`FILS`]) ; un lancement refusé par le système est
    /// retenté à l'appel suivant, le travail attend dans la file.
    pub fn assurer_fils(&mut self) {
        while self.vivants() < FILS {
            let reception = Arc::clone(&self.reception);
            let retour = self.retour_envoi.clone();
            self.vivants.fetch_add(1, Ordering::AcqRel);
            let vivant = Vivant(Arc::clone(&self.vivants));
            let nom = format!("36note-images-{}", self.prochain);
            self.prochain += 1;
            let lance = std::thread::Builder::new().name(nom).spawn(move || {
                let _vivant = vivant;
                boucle(&reception, &retour);
            });
            if lance.is_err() {
                // La fermeture (et son `Vivant`) a été détruite : le compte est déjà rendu.
                break;
            }
        }
    }

    /// Résultats arrivés depuis le dernier relevé ; relance au passage les fils tombés.
    pub fn relever(&mut self) -> Vec<Resultat> {
        let resultats = self.retour.try_iter().collect();
        self.assurer_fils();
        resultats
    }
}

fn boucle(reception: &Mutex<Receiver<Travail>>, retour: &Sender<Resultat>) {
    loop {
        let travail = {
            let file = reception.lock().unwrap_or_else(PoisonError::into_inner);
            match file.recv() {
                Ok(t) => t,
                Err(_) => return,
            }
        };
        // Essai : un fil qui tombe hors du décodage (FR-100, relance).
        #[cfg(test)]
        if travail.reference.id.starts_with("mort-du-fil-") {
            panic!("fil de décodage tombé (essai)");
        }
        let reveil = travail.reveil.clone();
        if retour.send(traiter(travail)).is_err() {
            return;
        }
        reveil.request_repaint();
    }
}
