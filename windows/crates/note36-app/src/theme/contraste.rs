//! Contraste selon WCAG 2.1 (rapport des luminances relatives) et paires à surveiller.

use std::fmt;

use egui::Color32;

use super::{Jeton, Theme};

/// Contraste minimal conseillé pour du texte (WCAG 2.1, niveau AA) : en dessous, l'écran de
/// réglage avertit, sans interdire (cahier § 1.3).
pub const MINIMUM_CONSEILLE: f32 = 4.5;

/// Paires (texte, fond) vérifiées par [`avertissements`].
pub const PAIRES_VERIFIEES: [(Jeton, Jeton); 10] = [
    (Jeton::Texte, Jeton::Fond),
    (Jeton::TexteSecondaire, Jeton::Fond),
    (Jeton::Texte, Jeton::Selection),
    (Jeton::MargeTexte, Jeton::MargeFond),
    (Jeton::Lien, Jeton::Fond),
    (Jeton::Texte, Jeton::FondPanneau),
    (Jeton::Texte, Jeton::FondEdition),
    (Jeton::Texte, Jeton::FondColonne),
    (Jeton::TexteSecondaire, Jeton::FondColonne),
    (Jeton::Texte, Jeton::FondRuban),
];

/// Composante sRGB (0–255) vers lumière linéaire.
fn lineaire(composante: u8) -> f64 {
    let c = f64::from(composante) / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// Luminance relative WCAG 2.1 (0 = noir, 1 = blanc) ; l'opacité est ignorée.
pub fn luminance(couleur: Color32) -> f64 {
    0.2126 * lineaire(couleur.r()) + 0.7152 * lineaire(couleur.g()) + 0.0722 * lineaire(couleur.b())
}

/// Écart minimal de clarté ([`clarte`]) entre deux bandes voisines des notes rapides : barre de
/// titre et ruban, ruban et zone d'édition (FR-125). 5 unités de L\* se voient nettement sans
/// faire de bandes criardes ; avant FR-125, le ruban et la zone d'édition avaient la même
/// couleur (écart nul) et la barre de titre s'en écartait d'environ 6 dans Sombre.
pub const ECART_BANDES_MIN: f64 = 5.0;

/// Écart minimal de clarté entre le survol et le ruban : un bouton survolé du ruban doit se voir.
pub const ECART_SURVOL_MIN: f64 = 4.0;

/// Clarté perceptive CIE L\* (0 = noir, 100 = blanc) d'après la luminance relative : contrairement
/// au rapport de contraste WCAG, un même écart se perçoit pareil dans les sombres et les clairs.
pub fn clarte(couleur: Color32) -> f64 {
    let y = luminance(couleur);
    if y <= 216.0 / 24389.0 {
        y * 24389.0 / 27.0
    } else {
        116.0 * y.cbrt() - 16.0
    }
}

/// Rapport de contraste entre deux couleurs, de 1 (identiques) à 21 (noir sur blanc). L'ordre
/// des deux couleurs est indifférent.
pub fn contraste(a: Color32, b: Color32) -> f32 {
    let (la, lb) = (luminance(a), luminance(b));
    let (clair, sombre) = if la >= lb { (la, lb) } else { (lb, la) };
    ((clair + 0.05) / (sombre + 0.05)) as f32
}

/// Une paire de couleurs du thème sous le minimum conseillé.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AvertissementContraste {
    pub texte: Jeton,
    pub fond: Jeton,
    pub rapport: f32,
}

impl fmt::Display for AvertissementContraste {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "⚠ Contraste {}:1 — sous le minimum conseillé de {}:1 ({} sur {})",
            decimal_francais(self.rapport),
            decimal_francais(MINIMUM_CONSEILLE),
            self.texte.libelle(),
            self.fond.libelle().to_lowercase()
        )
    }
}

/// Une décimale, virgule française : 3,2 ; 4,5.
fn decimal_francais(valeur: f32) -> String {
    format!("{valeur:.1}").replace('.', ",")
}

/// Paires de [`PAIRES_VERIFIEES`] dont le contraste est sous [`MINIMUM_CONSEILLE`].
pub fn avertissements(theme: &Theme) -> Vec<AvertissementContraste> {
    PAIRES_VERIFIEES
        .iter()
        .filter_map(|&(texte, fond)| {
            let rapport = contraste(theme[texte], theme[fond]);
            (rapport < MINIMUM_CONSEILLE).then_some(AvertissementContraste { texte, fond, rapport })
        })
        .collect()
}
