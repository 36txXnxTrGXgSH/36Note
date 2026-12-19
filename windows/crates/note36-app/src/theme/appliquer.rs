//! Report d'un [`Theme`] sur les `Visuals` d'egui : les widgets ordinaires d'egui (boutons,
//! champs, menus, infobulles) prennent ainsi les couleurs du thème sans code propre.

use egui::{FontFamily, FontId, Stroke, TextStyle, Visuals};

use super::Theme;
use super::contraste::luminance;

/// Vrai si le thème est sombre (fond peu lumineux) : egui choisit alors ses ombres et ses
/// contrastes de base en conséquence.
pub fn est_sombre(theme: &Theme) -> bool {
    luminance(theme.fond) < 0.18
}

/// `Visuals` d'egui d'après le thème.
pub fn visuals(theme: &Theme) -> Visuals {
    let sombre = est_sombre(theme);
    let mut v = if sombre { Visuals::dark() } else { Visuals::light() };
    v.dark_mode = sombre;
    v.override_text_color = Some(theme.texte);
    v.weak_text_color = Some(theme.texte_attenue);
    v.hyperlink_color = theme.lien;
    v.faint_bg_color = theme.ligne_courante;
    v.extreme_bg_color = theme.fond_panneau;
    v.text_edit_bg_color = Some(theme.fond);
    v.code_bg_color = theme.fond_panneau;
    v.warn_fg_color = theme.avertissement;
    v.error_fg_color = theme.erreur;
    v.panel_fill = theme.fond;
    v.window_fill = theme.fond_panneau;
    v.window_stroke = Stroke::new(1.0_f32, theme.bordure);
    v.selection.bg_fill = theme.selection;
    v.selection.stroke = Stroke::new(1.0_f32, theme.texte);

    let w = &mut v.widgets;
    w.noninteractive.bg_fill = theme.fond;
    w.noninteractive.weak_bg_fill = theme.fond;
    w.noninteractive.bg_stroke = Stroke::new(1.0_f32, theme.bordure);
    w.noninteractive.fg_stroke = Stroke::new(1.0_f32, theme.texte);
    w.inactive.bg_fill = theme.fond_panneau;
    w.inactive.weak_bg_fill = theme.fond_panneau;
    w.inactive.bg_stroke = Stroke::new(1.0_f32, theme.bordure);
    w.inactive.fg_stroke = Stroke::new(1.0_f32, theme.texte);
    w.hovered.bg_fill = theme.survol;
    w.hovered.weak_bg_fill = theme.survol;
    w.hovered.bg_stroke = Stroke::new(1.0_f32, theme.bordure);
    w.hovered.fg_stroke = Stroke::new(1.5_f32, theme.texte);
    w.active.bg_fill = theme.selection;
    w.active.weak_bg_fill = theme.selection;
    w.active.bg_stroke = Stroke::new(1.0_f32, theme.accent);
    w.active.fg_stroke = Stroke::new(2.0_f32, theme.texte);
    w.open.bg_fill = theme.survol;
    w.open.weak_bg_fill = theme.survol;
    w.open.bg_stroke = Stroke::new(1.0_f32, theme.bordure);
    w.open.fg_stroke = Stroke::new(1.0_f32, theme.texte);
    v
}

/// Applique le thème au contexte egui : couleurs, puis texte de 14 px (cahier § 1.2). Prend
/// effet à l'image suivante, sans redémarrage.
pub fn appliquer(theme: &Theme, ctx: &egui::Context) {
    let v = visuals(theme);
    let preference = if v.dark_mode {
        egui::Theme::Dark
    } else {
        egui::Theme::Light
    };
    ctx.set_theme(preference);
    ctx.set_visuals_of(preference, v);
    ctx.style_mut_of(preference, |style| {
        style
            .text_styles
            .insert(TextStyle::Body, FontId::new(14.0, FontFamily::Proportional));
        style
            .text_styles
            .insert(TextStyle::Button, FontId::new(14.0, FontFamily::Proportional));
        style
            .text_styles
            .insert(TextStyle::Monospace, FontId::new(14.0, FontFamily::Monospace));
    });
}
