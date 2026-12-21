//! Moteur de thème (FR-025, cahier des charges § 1.3).
//!
//! Chaque interface (vue complète, notes rapides) a son thème : un préréglage (les quatre
//! d'origine — Sombre, Clair, Nuit bleue, Sépia — ou l'une des ambiances calculées de FR-134,
//! avec sa teinte) et des surcharges couleur par couleur, enregistrés dans `config.json`
//! (`themes.complete`, `themes.rapide`). Les écrans prennent **toutes** leurs couleurs d'ici :
//! hors de ce module, aucune couleur littérale (vérifié par un test qui parcourt les sources).
//!
//! - [`Jeton`] : les couleurs nommées d'un thème (liste figée, libellés français pour l'écran
//!   de réglage FR-090) ; [`Theme`] : une couleur par jeton.
//! - [`Prereglage`] : les thèmes fournis, déclinés par interface, rangés par [`Categorie`] ;
//!   [`ambiances`] : le calcul des thèmes à teinte (luminance visée, voir `docs/APPARENCE.md`).
//! - [`ReglagesThemes`] : ce que `config.json` contient ; [`ReglagesThemes::theme_effectif`] =
//!   préréglage + surcharges.
//! - [`appliquer`] : règle les `Visuals` d'egui d'après un thème.
//! - [`contraste`], [`avertissements`] : contraste WCAG 2.1 et paires de couleurs sous 4,5:1.
//! - [`palette`] : les 29 couleurs des notes, mêmes index qu'Android.

// Ce module est l'API des couleurs de tous les écrans : la palette (FR-053, FR-036), le
// contraste et le réglage couleur par couleur (FR-090) ne sont pas encore tous raccordés.
// Les tests l'exercent en entier.
#![cfg_attr(not(test), allow(dead_code, unused_imports))]

mod ambiances;
mod appliquer;
mod contraste;
mod courant;
mod jetons;
mod palette;
mod prereglages;
mod reglages;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_ambiances;
#[cfg(test)]
pub(crate) mod tests_lisibilite;

pub use ambiances::{Ambiance, accent as accent_ambiance};
pub use appliquer::{appliquer, est_sombre};
pub use contraste::{
    ECART_BANDES_MIN, ECART_SURVOL_MIN, MINIMUM_CONSEILLE, PAIRES_VERIFIEES, avertissements, clarte,
    contraste,
};
pub use courant::Themes;
pub use jetons::{Jeton, Theme, couleur_depuis_hex, couleur_en_hex, opaque};
pub use palette::{PALETTE, palette};
pub use prereglages::{Categorie, Prereglage};
pub use reglages::{CLE_TEINTE, ReglageTheme, ReglagesThemes, charger, enregistrer};

use egui::Color32;

/// Fond du bouton Fermer survolé : convention de Windows, identique dans tous les thèmes.
pub const FERMER_SURVOL: Color32 = Color32::from_rgb(0xc4, 0x2b, 0x1c);

/// Glyphe du bouton Fermer survolé (blanc sur le rouge de Windows).
pub const FERMER_SURVOL_TEXTE: Color32 = Color32::WHITE;

/// Teinte neutre pour peindre une image telle quelle (egui multiplie chaque pixel par la
/// teinte : le blanc ne change rien). Ce n'est pas une couleur de l'interface (FR-037).
pub const TEINTE_NEUTRE: Color32 = Color32::WHITE;

/// Texte surligné sans couleur de texte choisie : sombre (#1B1D21), comme Android
/// (`TextStyleUi.kt`) ; un texte clair sur un surligneur vif serait illisible (FR-033).
pub const TEXTE_SURLIGNE: Color32 = Color32::from_rgb(0x1b, 0x1d, 0x21);
