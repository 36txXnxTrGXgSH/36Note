//! Bases de la mise en page de la zone de rédaction : police, format, retour à la ligne,
//! libellé des lignes atomiques (la mise en forme elle-même est dans `mise_en_forme`).

use egui::text::{TextFormat, TextWrapping};
use egui::{Align, FontId};

use note36_core::lignes::LigneVue;
use note36_core::modele::BlockType;

use super::mesures::{HAUTEUR_LIGNE, TAILLE_NUMEROS, TAILLE_TEXTE};
use super::polices::{self, Polices};
use crate::theme::Theme;

/// Zoom le plus petit et le plus grand (Affichage → Zoom, FR-035).
pub const ZOOM_MIN: f32 = 0.5;
pub const ZOOM_MAX: f32 = 3.0;

/// Polices et zoom de la zone : tailles du texte, des rangées et des numéros.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gabarit {
    pub polices: Polices,
    /// 1 = 100 % (texte 14 px, rangées 22 px), de 0,5 à 3.
    pub zoom: f32,
}

impl Gabarit {
    pub fn nouveau(polices: Polices, zoom: f32) -> Self {
        Self {
            polices,
            zoom: zoom.clamp(ZOOM_MIN, ZOOM_MAX),
        }
    }

    /// Taille du texte.
    pub fn taille(&self) -> f32 {
        TAILLE_TEXTE * self.zoom
    }

    /// Hauteur d'une rangée, en points entiers (une rangée entre deux pixels serait floue).
    pub fn hauteur(&self) -> f32 {
        (HAUTEUR_LIGNE * self.zoom).round()
    }

    /// Taille des numéros de la marge.
    pub fn taille_numeros(&self) -> f32 {
        TAILLE_NUMEROS * self.zoom
    }
}

impl From<Polices> for Gabarit {
    fn from(polices: Polices) -> Self {
        Self { polices, zoom: 1.0 }
    }
}

/// Police du texte, style normal : chasse fixe, 14 px à 100 % (Consolas, ou Hack à défaut :
/// D-027).
pub fn police(g: impl Into<Gabarit>) -> FontId {
    police_style(g, false, false)
}

/// Police du texte dans un style (Hack : toujours la même, le style est synthétique).
pub fn police_style(g: impl Into<Gabarit>, gras: bool, italique: bool) -> FontId {
    let g = g.into();
    FontId::new(g.taille(), polices::famille(g.polices, gras, italique))
}

/// Avance d'un caractère de la police à chasse fixe, mesurée sur une mise en page réelle
/// (`glyph_width` ne tient pas compte de l'arrondi des positions au pixel).
pub fn avance(polices: &egui::epaint::Fonts, police: &FontId) -> f32 {
    const N: usize = 64;
    let galley = polices.layout_no_wrap("0".repeat(N), police.clone(), egui::Color32::TRANSPARENT);
    galley.size().x / N as f32
}

/// Format de base d'un caractère : police à chasse fixe, rangée de 22 px, glyphe centré.
pub fn format_de_base(theme: &Theme, g: impl Into<Gabarit>) -> TextFormat {
    let g = g.into();
    TextFormat {
        font_id: police(g),
        line_height: Some(g.hauteur()),
        color: theme.texte,
        valign: Align::Center,
        ..Default::default()
    }
}

/// Réglage du retour à la ligne : largeur disponible, ou aucune (défilement horizontal).
pub fn retour(largeur: Option<f32>) -> TextWrapping {
    match largeur {
        Some(l) => TextWrapping {
            max_width: l.max(1.0),
            ..Default::default()
        },
        None => TextWrapping::no_max_width(),
    }
}

/// Texte affiché pour une ligne atomique, en attendant le rendu des tableaux (FR-036) et des
/// images (FR-037).
pub fn libelle_atomique(vue: &LigneVue<'_>) -> String {
    let bloc = vue.bloc;
    match &bloc.genre {
        BlockType::Table => {
            let (l, c) = bloc
                .table
                .as_ref()
                .map_or((0, 0), |t| (t.nb_lignes(), t.nb_colonnes()));
            format!("[Tableau {l} × {c}]")
        }
        BlockType::Image if bloc.text.is_empty() => "[Image]".to_owned(),
        BlockType::Image => format!("[Image : {}]", bloc.text),
        _ => "[Contenu d’une version plus récente de 36Note]".to_owned(),
    }
}
