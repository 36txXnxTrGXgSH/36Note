//! Les 29 couleurs des dossiers et des notes, **mêmes index** qu'Android
//! (`ui/theme/Theme.kt`, `Palette.accents`) : `Item.colorIndex` voyage tel quel entre les deux.

use egui::Color32;

/// Palette d'Android, dans le même ordre (les ajouts se font toujours en fin de liste).
pub const PALETTE: [Color32; 29] = [
    Color32::from_rgb(0x8e, 0x93, 0xa3), // 0 — par défaut (neutre)
    Color32::from_rgb(0xe5, 0x73, 0x73), // rouge
    Color32::from_rgb(0xf0, 0x62, 0x92), // rose
    Color32::from_rgb(0xba, 0x68, 0xc8), // violet
    Color32::from_rgb(0x79, 0x86, 0xcb), // indigo
    Color32::from_rgb(0x64, 0xb5, 0xf6), // bleu
    Color32::from_rgb(0x4d, 0xd0, 0xe1), // cyan
    Color32::from_rgb(0x4d, 0xb6, 0xac), // turquoise
    Color32::from_rgb(0x81, 0xc7, 0x84), // vert
    Color32::from_rgb(0xdc, 0xe7, 0x75), // citron
    Color32::from_rgb(0xff, 0xd5, 0x4f), // jaune
    Color32::from_rgb(0xff, 0xb7, 0x4d), // orange
    Color32::from_rgb(0xa1, 0x88, 0x7f), // brun
    Color32::from_rgb(0x90, 0xa4, 0xae), // ardoise
    Color32::from_rgb(0xff, 0x17, 0x44), // rouge néon
    Color32::from_rgb(0xff, 0x00, 0xa8), // magenta électrique
    Color32::from_rgb(0xd5, 0x00, 0xf9), // violet néon
    Color32::from_rgb(0x7c, 0x4d, 0xff), // indigo électrique
    Color32::from_rgb(0x29, 0x79, 0xff), // bleu électrique
    Color32::from_rgb(0x00, 0xe5, 0xff), // cyan néon
    Color32::from_rgb(0x1d, 0xe9, 0xb6), // turquoise néon
    Color32::from_rgb(0x00, 0xe6, 0x76), // vert acidulé
    Color32::from_rgb(0x76, 0xff, 0x03), // vert lime
    Color32::from_rgb(0xc6, 0xff, 0x00), // citron électrique
    Color32::from_rgb(0xff, 0xea, 0x00), // jaune néon
    Color32::from_rgb(0xff, 0x91, 0x00), // orange vif
    Color32::from_rgb(0xff, 0x6d, 0x00), // orange incandescent
    Color32::from_rgb(0xff, 0x40, 0x81), // rose flashy
    Color32::from_rgb(0xff, 0xff, 0xff), // blanc (ajouté en 1.2 sur Android)
];

/// Couleur d'index `index` (`Item.colorIndex`) ; hors bornes → couleur 0, comme
/// `Palette.accent` d'Android (`getOrElse { accents[0] }`).
pub fn palette(index: i32) -> Color32 {
    usize::try_from(index)
        .ok()
        .and_then(|i| PALETTE.get(i).copied())
        .unwrap_or(PALETTE[0])
}
