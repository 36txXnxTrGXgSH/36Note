//! Couleurs de la fenêtre : le thème « Sombre » de la vue complète de 36Note
//! (`note36-app/src/theme/prereglages.rs`, maquette du cahier § 6), reporté sur les `Visuals`
//! d'egui comme le fait `note36-app/src/theme/appliquer.rs`. L'installeur ne lit pas les
//! réglages de l'utilisateur (ils sont dans le dossier des notes, qu'il ne touche pas).

use egui::{Color32, FontFamily, FontId, Stroke, TextStyle, Visuals};

const fn c(rgb: u32) -> Color32 {
    let [_, r, g, b] = rgb.to_be_bytes();
    Color32::from_rgb(r, g, b)
}

pub const FOND: Color32 = c(0x15171c);
pub const FOND_PANNEAU: Color32 = c(0x12141a);
pub const TEXTE: Color32 = c(0xe8eaf0);
pub const TEXTE_ATTENUE: Color32 = c(0x8b92a3);
pub const ACCENT: Color32 = c(0xaab8ff);
pub const ACCENT_TEXTE: Color32 = c(0x1b1d21);
pub const SELECTION: Color32 = c(0x2a3a55);
pub const BORDURE: Color32 = c(0x2b303b);
pub const SURVOL: Color32 = c(0x383e4d);
pub const SUCCES: Color32 = c(0x81c784);
pub const AVERTISSEMENT: Color32 = c(0xffb74d);
pub const ERREUR: Color32 = c(0xef9a9a);

/// `Visuals` d'egui aux couleurs de 36Note.
pub fn visuals() -> Visuals {
    let mut v = Visuals::dark();
    v.override_text_color = Some(TEXTE);
    v.weak_text_color = Some(TEXTE_ATTENUE);
    v.panel_fill = FOND;
    v.window_fill = FOND_PANNEAU;
    v.extreme_bg_color = FOND_PANNEAU;
    v.window_stroke = Stroke::new(1.0_f32, BORDURE);
    v.warn_fg_color = AVERTISSEMENT;
    v.error_fg_color = ERREUR;
    v.selection.bg_fill = SELECTION;
    v.selection.stroke = Stroke::new(1.0_f32, TEXTE);
    let w = &mut v.widgets;
    w.noninteractive.bg_fill = FOND;
    w.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDURE);
    w.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXTE);
    w.inactive.bg_fill = FOND_PANNEAU;
    w.inactive.weak_bg_fill = FOND_PANNEAU;
    w.inactive.bg_stroke = Stroke::new(1.0_f32, BORDURE);
    w.inactive.fg_stroke = Stroke::new(1.0_f32, TEXTE);
    w.hovered.bg_fill = SURVOL;
    w.hovered.weak_bg_fill = SURVOL;
    w.hovered.bg_stroke = Stroke::new(1.0_f32, BORDURE);
    w.hovered.fg_stroke = Stroke::new(1.5_f32, TEXTE);
    w.active.bg_fill = SELECTION;
    w.active.weak_bg_fill = SELECTION;
    w.active.bg_stroke = Stroke::new(1.0_f32, ACCENT);
    w.active.fg_stroke = Stroke::new(2.0_f32, TEXTE);
    v
}

/// Applique les couleurs et un texte de 14 px (cahier § 1.2).
pub fn appliquer(ctx: &egui::Context) {
    ctx.set_visuals(visuals());
    ctx.style_mut(|style| {
        style
            .text_styles
            .insert(TextStyle::Body, FontId::new(14.0, FontFamily::Proportional));
        style
            .text_styles
            .insert(TextStyle::Button, FontId::new(14.0, FontFamily::Proportional));
        style
            .text_styles
            .insert(TextStyle::Heading, FontId::new(20.0, FontFamily::Proportional));
        style.spacing.button_padding = egui::vec2(12.0, 6.0);
        style.spacing.item_spacing = egui::vec2(8.0, 10.0);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn couleurs_de_la_maquette() {
        let v = visuals();
        assert_eq!(v.panel_fill, Color32::from_rgb(0x15, 0x17, 0x1c));
        assert_eq!(v.override_text_color, Some(Color32::from_rgb(0xe8, 0xea, 0xf0)));
        assert!(v.dark_mode);
    }
}
