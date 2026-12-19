//! Dessin des icônes de 36Note (FR-091), sans aucune image tierce : tout est décrit ici par des
//! formes géométriques et rendu par ce code.
//!
//! Ce fichier sert deux fois : au script de compilation (`build.rs`), qui en tire les `.ico`
//! intégrés à `36note.exe`, et à l'application (`src/icone_fenetre.rs`), qui en tire l'icône de
//! la fenêtre. Il n'utilise que la bibliothèque standard.
//!
//! - 36Note (vue complète) : un **carnet** bleu `#aab8ff`, dos plus sombre, trois lignes.
//! - 36Note Rapide : un **éclair** jaune `#f2c96b`.
//!
//! Chaque forme est décrite par sa distance signée (négative à l'intérieur) ; chaque pixel est
//! échantillonné 6 × 6 fois pour lisser les bords.

#![allow(dead_code)]

/// Tailles des images d'un `.ico`, en pixels.
pub const TAILLES: [u32; 5] = [16, 24, 32, 48, 256];

/// Les deux icônes du projet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icone {
    /// 36Note, vue complète : le carnet.
    Complete,
    /// 36Note Rapide : l'éclair.
    Rapide,
}

/// Couleur RGBA, composantes de 0 à 1, alpha non prémultiplié.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Couleur(f32, f32, f32, f32);

const fn hex(rgb: u32, alpha: f32) -> Couleur {
    Couleur(
        ((rgb >> 16) & 0xff) as f32 / 255.0,
        ((rgb >> 8) & 0xff) as f32 / 255.0,
        (rgb & 0xff) as f32 / 255.0,
        alpha,
    )
}

const BLEU: Couleur = hex(0xaab8ff, 1.0);
const BLEU_DOS: Couleur = hex(0x7d8ee8, 1.0);
const JAUNE: Couleur = hex(0xf2c96b, 1.0);
const CONTOUR: Couleur = hex(0x2b303b, 1.0);
const LIGNE: Couleur = hex(0x1c1f26, 0.6);

/// Forme décrite par sa distance signée, dans le carré unité (y vers le bas).
enum Forme {
    /// Rectangle arrondi : coins (x0, y0), (x1, y1), rayon.
    Rectangle {
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        rayon: f32,
    },
    /// Polygone simple (sommets dans l'ordre).
    Polygone(Vec<(f32, f32)>),
    /// La forme élargie de `marge` (contour).
    Elargie(Box<Forme>, f32),
    /// Intersection de deux formes.
    Inter(Box<Forme>, Box<Forme>),
}

impl Forme {
    fn distance(&self, x: f32, y: f32) -> f32 {
        match self {
            Forme::Rectangle {
                x0,
                y0,
                x1,
                y1,
                rayon,
            } => {
                let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
                let (hx, hy) = ((x1 - x0) / 2.0 - rayon, (y1 - y0) / 2.0 - rayon);
                let (qx, qy) = ((x - cx).abs() - hx, (y - cy).abs() - hy);
                let dehors = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
                dehors + qx.max(qy).min(0.0) - rayon
            }
            Forme::Polygone(sommets) => distance_polygone(sommets, x, y),
            Forme::Elargie(forme, marge) => forme.distance(x, y) - marge,
            Forme::Inter(a, b) => a.distance(x, y).max(b.distance(x, y)),
        }
    }
}

fn distance_polygone(sommets: &[(f32, f32)], x: f32, y: f32) -> f32 {
    let mut minimum = f32::MAX;
    let mut dedans = false;
    for i in 0..sommets.len() {
        let (ax, ay) = sommets[i];
        let (bx, by) = sommets[(i + 1) % sommets.len()];
        let (ex, ey) = (bx - ax, by - ay);
        let (wx, wy) = (x - ax, y - ay);
        let t = ((wx * ex + wy * ey) / (ex * ex + ey * ey)).clamp(0.0, 1.0);
        let (dx, dy) = (wx - ex * t, wy - ey * t);
        minimum = minimum.min(dx * dx + dy * dy);
        if (ay > y) != (by > y) && x < ax + (y - ay) * ex / ey {
            dedans = !dedans;
        }
    }
    let distance = minimum.sqrt();
    if dedans { -distance } else { distance }
}

fn calques(icone: Icone) -> Vec<(Forme, Couleur)> {
    match icone {
        Icone::Complete => {
            let corps = || Forme::Rectangle {
                x0: 0.20,
                y0: 0.10,
                x1: 0.80,
                y1: 0.90,
                rayon: 0.08,
            };
            let mut calques = vec![
                (Forme::Elargie(Box::new(corps()), 0.035), CONTOUR),
                (corps(), BLEU),
                (
                    Forme::Inter(
                        Box::new(corps()),
                        Box::new(Forme::Rectangle {
                            x0: 0.0,
                            y0: 0.0,
                            x1: 0.34,
                            y1: 1.0,
                            rayon: 0.0,
                        }),
                    ),
                    BLEU_DOS,
                ),
            ];
            for y in [0.33, 0.48, 0.63] {
                calques.push((
                    Forme::Rectangle {
                        x0: 0.43,
                        y0: y,
                        x1: 0.71,
                        y1: y + 0.065,
                        rayon: 0.03,
                    },
                    LIGNE,
                ));
            }
            calques
        }
        Icone::Rapide => {
            let eclair = || {
                Forme::Polygone(vec![
                    (0.60, 0.05),
                    (0.22, 0.56),
                    (0.47, 0.56),
                    (0.37, 0.95),
                    (0.79, 0.41),
                    (0.54, 0.41),
                    (0.71, 0.05),
                ])
            };
            vec![
                (Forme::Elargie(Box::new(eclair()), 0.035), CONTOUR),
                (eclair(), JAUNE),
            ]
        }
    }
}

/// Image RGBA (alpha non prémultiplié, lignes de haut en bas) de `taille` × `taille` pixels.
pub fn rgba(icone: Icone, taille: u32) -> Vec<u8> {
    const N: u32 = 6;
    let calques = calques(icone);
    let mut image = Vec::with_capacity((taille * taille * 4) as usize);
    for py in 0..taille {
        for px in 0..taille {
            // Moyenne prémultipliée des échantillons.
            let mut somme = [0.0f32; 4];
            for sy in 0..N {
                for sx in 0..N {
                    let x = (px as f32 + (sx as f32 + 0.5) / N as f32) / taille as f32;
                    let y = (py as f32 + (sy as f32 + 0.5) / N as f32) / taille as f32;
                    let mut c = [0.0f32; 4];
                    for (forme, couleur) in &calques {
                        if forme.distance(x, y) <= 0.0 {
                            let a = couleur.3;
                            c = [
                                couleur.0 * a + c[0] * (1.0 - a),
                                couleur.1 * a + c[1] * (1.0 - a),
                                couleur.2 * a + c[2] * (1.0 - a),
                                a + c[3] * (1.0 - a),
                            ];
                        }
                    }
                    for k in 0..4 {
                        somme[k] += c[k];
                    }
                }
            }
            let n = (N * N) as f32;
            let alpha = somme[3] / n;
            let octet = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
            if alpha <= 0.0 {
                image.extend_from_slice(&[0, 0, 0, 0]);
            } else {
                image.extend_from_slice(&[
                    octet(somme[0] / n / alpha),
                    octet(somme[1] / n / alpha),
                    octet(somme[2] / n / alpha),
                    octet(alpha),
                ]);
            }
        }
    }
    image
}

/// Fichier `.ico` : une image BMP 32 bits (BGRA, alpha) par taille de [`TAILLES`].
pub fn ico(icone: Icone) -> Vec<u8> {
    let images: Vec<(u32, Vec<u8>)> = TAILLES
        .iter()
        .map(|&t| (t, bmp_ico(&rgba(icone, t), t)))
        .collect();
    let mut fichier = Vec::new();
    fichier.extend_from_slice(&0u16.to_le_bytes()); // réservé
    fichier.extend_from_slice(&1u16.to_le_bytes()); // type : icône
    fichier.extend_from_slice(&(images.len() as u16).to_le_bytes());
    let mut decalage = 6 + 16 * images.len() as u32;
    for (taille, donnees) in &images {
        let cote = if *taille >= 256 { 0 } else { *taille as u8 };
        fichier.extend_from_slice(&[cote, cote, 0, 0]);
        fichier.extend_from_slice(&1u16.to_le_bytes()); // plans
        fichier.extend_from_slice(&32u16.to_le_bytes()); // bits par pixel
        fichier.extend_from_slice(&(donnees.len() as u32).to_le_bytes());
        fichier.extend_from_slice(&decalage.to_le_bytes());
        decalage += donnees.len() as u32;
    }
    for (_, donnees) in &images {
        fichier.extend_from_slice(donnees);
    }
    fichier
}

/// Image d'icône au format DIB : en-tête, pixels BGRA de bas en haut, masque ET (vide : la
/// transparence vient de l'alpha).
fn bmp_ico(rgba: &[u8], taille: u32) -> Vec<u8> {
    let ligne_masque = taille.div_ceil(32) * 4;
    let taille_pixels = taille * taille * 4;
    let taille_masque = ligne_masque * taille;
    let mut d = Vec::with_capacity((40 + taille_pixels + taille_masque) as usize);
    d.extend_from_slice(&40u32.to_le_bytes());
    d.extend_from_slice(&(taille as i32).to_le_bytes());
    d.extend_from_slice(&(2 * taille as i32).to_le_bytes()); // image + masque
    d.extend_from_slice(&1u16.to_le_bytes());
    d.extend_from_slice(&32u16.to_le_bytes());
    d.extend_from_slice(&0u32.to_le_bytes()); // BI_RGB
    d.extend_from_slice(&(taille_pixels + taille_masque).to_le_bytes());
    d.extend_from_slice(&[0; 16]); // résolutions, couleurs
    for y in (0..taille).rev() {
        for x in 0..taille {
            let i = ((y * taille + x) * 4) as usize;
            d.extend_from_slice(&[rgba[i + 2], rgba[i + 1], rgba[i], rgba[i + 3]]);
        }
    }
    d.resize(d.len() + taille_masque as usize, 0);
    d
}
