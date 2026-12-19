//! Icône de la fenêtre et de la barre des tâches selon le mode (FR-091) : le carnet pour la vue
//! complète, l'éclair pour les notes rapides. Les mêmes dessins que les icônes de `36note.exe`
//! (`ressources/dessin_icones.rs`, utilisé aussi par `build.rs`).

use std::sync::Arc;

use egui::IconData;

use crate::mode::Mode;

#[path = "../ressources/dessin_icones.rs"]
mod dessin_icones;

use dessin_icones::Icone;

/// Côté de l'image donnée à la fenêtre ; Windows la réduit pour la barre de titre et la barre
/// des tâches.
const COTE: u32 = 64;

fn icone(mode: Mode) -> Icone {
    match mode {
        Mode::Complete => Icone::Complete,
        Mode::Rapide => Icone::Rapide,
    }
}

/// Icône de la fenêtre pour `mode`.
pub fn pour(mode: Mode) -> Arc<IconData> {
    Arc::new(IconData {
        rgba: dessin_icones::rgba(icone(mode), COTE),
        width: COTE,
        height: COTE,
    })
}

#[cfg(test)]
mod tests {
    use super::dessin_icones::{TAILLES, ico, rgba};
    use super::*;

    fn pixel(image: &[u8], cote: u32, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * cote + x) * 4) as usize;
        [image[i], image[i + 1], image[i + 2], image[i + 3]]
    }

    #[test]
    fn icones_de_fenetre() {
        let complete = pour(Mode::Complete);
        let rapide = pour(Mode::Rapide);
        assert_eq!((complete.width, complete.height), (COTE, COTE));
        assert_eq!(complete.rgba.len(), (COTE * COTE * 4) as usize);
        assert_ne!(complete.rgba, rapide.rgba, "une icône par mode");
    }

    #[test]
    fn couleurs_de_la_maquette_et_fond_transparent() {
        for taille in TAILLES {
            let carnet = rgba(Icone::Complete, taille);
            let eclair = rgba(Icone::Rapide, taille);
            assert_eq!(
                pixel(&carnet, taille, 0, 0)[3],
                0,
                "coin transparent ({taille} px)"
            );
            assert_eq!(pixel(&eclair, taille, 0, 0)[3], 0);
            // Le corps du carnet, à droite du dos et entre deux lignes : #aab8ff opaque.
            let corps = pixel(&carnet, taille, taille * 76 / 100, taille * 80 / 100);
            if taille >= 32 {
                assert_eq!(corps, [0xaa, 0xb8, 0xff, 0xff], "carnet ({taille} px)");
            }
        }
        // Le cœur de l'éclair : #f2c96b opaque.
        let eclair = rgba(Icone::Rapide, 256);
        assert_eq!(pixel(&eclair, 256, 128, 125), [0xf2, 0xc9, 0x6b, 0xff]);
    }

    fn lire_u16(octets: &[u8], i: usize) -> u16 {
        u16::from_le_bytes([octets[i], octets[i + 1]])
    }

    fn lire_u32(octets: &[u8], i: usize) -> u32 {
        u32::from_le_bytes([octets[i], octets[i + 1], octets[i + 2], octets[i + 3]])
    }

    /// Structure du `.ico` : cinq images BMP 32 bits aux tailles demandées, bien placées.
    #[test]
    fn fichier_ico_bien_forme() {
        for icone in [Icone::Complete, Icone::Rapide] {
            let fichier = ico(icone);
            assert_eq!(lire_u16(&fichier, 0), 0);
            assert_eq!(lire_u16(&fichier, 2), 1);
            assert_eq!(lire_u16(&fichier, 4) as usize, TAILLES.len());
            let mut fin = 6 + 16 * TAILLES.len();
            for (rang, taille) in TAILLES.iter().enumerate() {
                let entree = 6 + 16 * rang;
                let cote = if *taille == 256 { 0 } else { *taille as u8 };
                assert_eq!(fichier[entree], cote);
                assert_eq!(fichier[entree + 1], cote);
                assert_eq!(lire_u16(&fichier, entree + 6), 32);
                let longueur = lire_u32(&fichier, entree + 8) as usize;
                let debut = lire_u32(&fichier, entree + 12) as usize;
                assert_eq!(debut, fin, "images contiguës");
                assert_eq!(lire_u32(&fichier, debut), 40, "BITMAPINFOHEADER");
                assert_eq!(lire_u32(&fichier, debut + 4), *taille);
                assert_eq!(lire_u32(&fichier, debut + 8), 2 * taille);
                let masque = taille.div_ceil(32) * 4 * taille;
                assert_eq!(longueur as u32, 40 + taille * taille * 4 + masque);
                fin = debut + longueur;
            }
            assert_eq!(fin, fichier.len());
        }
    }
}
