//! Les quatre thèmes fournis, déclinés par interface.
//!
//! Sombre reprend la maquette (cahier § 6). Clair, Nuit bleue et Sépia sont des propositions de
//! Dépile ; leurs contrastes sont vérifiés par les tests (aucune paire de
//! [`super::PAIRES_VERIFIEES`] sous 4,5:1).
//!
//! Les deux interfaces (FR-125 pour les notes rapides, D-052 et FR-127 pour la vue complète) :
//! la barre de titre, le ruban et la zone d'édition sont trois bandes qu'on distingue. Le ruban
//! n'a donc plus la couleur de la zone d'édition : plus clair qu'elle dans les thèmes sombres,
//! plus foncé dans les clairs (la barre de titre, plus foncée encore, dans Clair et Sépia). Écart
//! mesuré entre deux bandes voisines : au moins [`super::ECART_BANDES_MIN`] de clarté CIE L\* ;
//! le survol s'écarte du ruban pour rester visible sur ses boutons. Ruban, barre de titre et
//! survol sont les mêmes dans les deux interfaces (le `#191c22` de D-019 est remplacé par
//! D-052). Dans les notes rapides, l'onglet actif prend la couleur du ruban qu'il prolonge ; dans
//! la vue complète, l'onglet de section actif garde celle de la page qu'il ouvre. Les couleurs
//! personnalisées sont des surcharges posées par-dessus le préréglage : elles ne changent pas.

use egui::Color32;

use super::Theme;
use crate::mode::Mode;

/// Couleur `0xRRGGBB` opaque.
const fn c(rgb: u32) -> Color32 {
    let [_, r, g, b] = rgb.to_be_bytes();
    Color32::from_rgb(r, g, b)
}

/// Un thème fourni.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Prereglage {
    /// Thème par défaut, celui de la maquette.
    Sombre,
    Clair,
    NuitBleue,
    Sepia,
}

impl Prereglage {
    /// Les quatre préréglages, dans l'ordre de l'écran de réglage.
    pub const TOUS: [Prereglage; 4] = [
        Prereglage::Sombre,
        Prereglage::Clair,
        Prereglage::NuitBleue,
        Prereglage::Sepia,
    ];

    /// Nom dans `config.json` (`themes.<interface>.prereglage`).
    pub fn cle(self) -> &'static str {
        match self {
            Prereglage::Sombre => "sombre",
            Prereglage::Clair => "clair",
            Prereglage::NuitBleue => "nuitBleue",
            Prereglage::Sepia => "sepia",
        }
    }

    /// Préréglage d'après son nom dans `config.json`.
    pub fn depuis_cle(cle: &str) -> Option<Prereglage> {
        Prereglage::TOUS.into_iter().find(|p| p.cle() == cle)
    }

    /// Nom affiché.
    pub fn nom(self) -> &'static str {
        match self {
            Prereglage::Sombre => "Sombre",
            Prereglage::Clair => "Clair",
            Prereglage::NuitBleue => "Nuit bleue",
            Prereglage::Sepia => "Sépia",
        }
    }

    /// Couleurs du préréglage pour une interface : la vue complète et les notes rapides
    /// diffèrent par le fond, les panneaux et l'accent (bleu lavande / ambre dans Sombre).
    pub fn theme(self, interface: Mode) -> Theme {
        let rapide = interface == Mode::Rapide;
        match self {
            Prereglage::Sombre => Theme {
                fond: c(if rapide { 0x1c1f26 } else { 0x15171c }),
                fond_panneau: c(if rapide { 0x1a1d24 } else { 0x12141a }),
                fond_edition: c(0x1c1f26),
                fond_colonne: c(0x1a1d24),
                fond_ruban: c(0x2a2f3a),
                fond_barre_titre: c(0x101217),
                fond_barre_etat: c(if rapide { 0x181b21 } else { 0x101217 }),
                texte: c(0xe8eaf0),
                texte_secondaire: c(0xa7adbb),
                texte_attenue: c(0x8b92a3),
                accent: c(if rapide { 0xf2c96b } else { 0xaab8ff }),
                accent_texte: c(0x1b1d21),
                selection: c(0x2a3a55),
                ligne_courante: c(0x232836),
                marge_fond: c(0x181b21),
                marge_texte: c(0x7f8798),
                marge_texte_courant: c(0xe8eaf0),
                bordure: c(0x2b303b),
                survol: c(0x383e4d),
                onglet_actif: c(if rapide { 0x2a2f3a } else { 0x1c1f26 }),
                onglet_inactif_texte: c(if rapide { 0xb4bac6 } else { 0xa7adbb }),
                lien: c(0x90caf9),
                succes: c(0x81c784),
                avertissement: c(0xffb74d),
                erreur: c(0xef9a9a),
            },
            Prereglage::Clair => Theme {
                fond: c(if rapide { 0xffffff } else { 0xf6f7f9 }),
                fond_panneau: c(if rapide { 0xf3f4f7 } else { 0xeceef2 }),
                fond_edition: c(0xffffff),
                fond_colonne: c(if rapide { 0xf3f4f7 } else { 0xf1f2f5 }),
                fond_ruban: c(0xeceff3),
                fond_barre_titre: c(0xdadee6),
                fond_barre_etat: c(if rapide { 0xf3f4f7 } else { 0xe4e7ec }),
                texte: c(0x1b1d23),
                texte_secondaire: c(0x4a5160),
                texte_attenue: c(if rapide { 0x646b78 } else { 0x5f6673 }),
                accent: c(if rapide { 0x8a5a00 } else { 0x3949ab }),
                accent_texte: c(0xffffff),
                selection: c(0xcfe0ff),
                ligne_courante: c(if rapide { 0xf1f4fa } else { 0xe9edf5 }),
                marge_fond: c(if rapide { 0xf3f4f7 } else { 0xeceef2 }),
                marge_texte: c(if rapide { 0x646b78 } else { 0x5f6673 }),
                marge_texte_courant: c(0x1b1d23),
                bordure: c(0xd5d9e0),
                survol: c(0xdfe3ea),
                onglet_actif: c(if rapide { 0xeceff3 } else { 0xffffff }),
                onglet_inactif_texte: c(0x4a5160),
                lien: c(0x0b57d0),
                succes: c(0x2e7d32),
                avertissement: c(0x9a5b00),
                erreur: c(0xb3261e),
            },
            Prereglage::NuitBleue => Theme {
                fond: c(if rapide { 0x0f1a2e } else { 0x0b1424 }),
                fond_panneau: c(if rapide { 0x13203a } else { 0x091120 }),
                fond_edition: c(0x0f1a2e),
                fond_colonne: c(if rapide { 0x13203a } else { 0x0d1729 }),
                fond_ruban: c(0x1a2a48),
                fond_barre_titre: c(0x08101d),
                fond_barre_etat: c(if rapide { 0x0c1627 } else { 0x08101d }),
                texte: c(0xe3ebff),
                texte_secondaire: c(0xa9b8d6),
                texte_attenue: c(0x8a9cc0),
                accent: c(if rapide { 0xffd479 } else { 0x82b1ff }),
                accent_texte: c(0x0b1424),
                selection: c(0x27477a),
                ligne_courante: c(0x182a48),
                marge_fond: c(0x0c1627),
                marge_texte: c(0x8193b8),
                marge_texte_courant: c(0xe3ebff),
                bordure: c(0x22355a),
                survol: c(0x283d64),
                onglet_actif: c(if rapide { 0x1a2a48 } else { 0x0f1a2e }),
                onglet_inactif_texte: c(0xa9b8d6),
                lien: c(0x8fd0ff),
                succes: c(0x7fd8a6),
                avertissement: c(0xffc46b),
                erreur: c(0xff9e9e),
            },
            Prereglage::Sepia => Theme {
                fond: c(if rapide { 0xf4ecd8 } else { 0xefe6cf }),
                fond_panneau: c(if rapide { 0xece2c9 } else { 0xe7dcc0 }),
                fond_edition: c(0xf4ecd8),
                fond_colonne: c(0xece2c9),
                fond_ruban: c(0xe8dcc0),
                fond_barre_titre: c(0xd6c7a3),
                fond_barre_etat: c(if rapide { 0xebe0c4 } else { 0xe3d6b8 }),
                texte: c(0x3b2f20),
                texte_secondaire: c(0x5e4b33),
                texte_attenue: c(if rapide { 0x6b5739 } else { 0x68553a }),
                accent: c(if rapide { 0x7a4f00 } else { 0x7a3e1c }),
                accent_texte: c(0xfffaf0),
                selection: c(0xe2cf9c),
                ligne_courante: c(0xece1c4),
                marge_fond: c(if rapide { 0xebe0c4 } else { 0xe7dcc0 }),
                marge_texte: c(if rapide { 0x6b5739 } else { 0x68553a }),
                marge_texte_courant: c(0x3b2f20),
                bordure: c(0xd2c19c),
                survol: c(0xdccdab),
                onglet_actif: c(if rapide { 0xe8dcc0 } else { 0xf4ecd8 }),
                onglet_inactif_texte: c(0x5e4b33),
                lien: c(0x245a87),
                succes: c(0x3f6e2a),
                avertissement: c(0x8a5300),
                erreur: c(0xa1301f),
            },
        }
    }
}
