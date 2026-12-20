//! Les thèmes fournis, déclinés par interface : les quatre thèmes d'origine (couleurs écrites)
//! et les ambiances calculées de FR-134 (voir [`super::ambiances`]), rangés par [`Categorie`].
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
use super::ambiances::{self, Ambiance, Fond};
use crate::mode::Mode;

/// Couleur `0xRRGGBB` opaque.
const fn c(rgb: u32) -> Color32 {
    let [_, r, g, b] = rgb.to_be_bytes();
    Color32::from_rgb(r, g, b)
}

/// Les familles de thèmes, dans l'ordre de l'écran « Thème et couleurs ». Une catégorie ne
/// décide d'aucune couleur : elle range.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Categorie {
    Classiques,
    Sombres,
    Clairs,
    Pastels,
    Neons,
    Nature,
    ContrasteEleve,
    NoirPur,
}

impl Categorie {
    /// Toutes les catégories, dans l'ordre de l'écran.
    pub const TOUTES: [Categorie; 8] = [
        Categorie::Classiques,
        Categorie::Sombres,
        Categorie::Clairs,
        Categorie::Pastels,
        Categorie::Neons,
        Categorie::Nature,
        Categorie::ContrasteEleve,
        Categorie::NoirPur,
    ];

    /// Nom affiché.
    pub fn nom(self) -> &'static str {
        match self {
            Categorie::Classiques => "Classiques",
            Categorie::Sombres => "Sombres",
            Categorie::Clairs => "Clairs",
            Categorie::Pastels => "Pastels",
            Categorie::Neons => "Néons",
            Categorie::Nature => "Nature",
            Categorie::ContrasteEleve => "Contraste élevé",
            Categorie::NoirPur => "Noir pur (AMOLED)",
        }
    }

    /// Une ligne sous le nom.
    pub fn description(self) -> &'static str {
        match self {
            Categorie::Classiques => "Les quatre thèmes d’origine, couleurs fixes",
            Categorie::Sombres => "Fonds profonds, accent retenu",
            Categorie::Clairs => "Fonds lumineux, à peine teintés",
            Categorie::Pastels => "Couleurs poudrées, rien qui accroche l’œil",
            Categorie::Neons => "Accents électriques sur fonds colorés",
            Categorie::Nature => "Végétal, minéral, marin",
            Categorie::ContrasteEleve => "Lisibilité maximale, bordures nettes",
            Categorie::NoirPur => "Fonds noirs absolus pour les écrans OLED",
        }
    }

    /// Thèmes de la catégorie, dans l'ordre de [`Prereglage::TOUS`].
    pub fn themes(self) -> impl Iterator<Item = Prereglage> {
        Prereglage::TOUS
            .into_iter()
            .filter(move |p| p.categorie() == self)
    }
}

/// Un thème fourni : l'un des quatre thèmes d'origine (couleurs écrites, inchangées) ou une
/// ambiance calculée (FR-134), qui accepte une teinte.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Prereglage {
    /// Thème par défaut, celui de la maquette.
    Sombre,
    Clair,
    NuitBleue,
    Sepia,
    Graphite,
    Minuit,
    Gothique,
    Expresso,
    Papier,
    Ciel,
    Lin,
    Pastel,
    Dragee,
    Lavande,
    Menthe,
    Neon,
    Cyberpunk,
    Retro80,
    Electrique,
    Foret,
    Ocean,
    Sable,
    Prairie,
    ContrasteSombre,
    ContrasteClair,
    NoirPur,
    NoirPurVif,
}

/// Les thèmes d'origine, aux couleurs écrites.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Classique {
    Sombre,
    Clair,
    NuitBleue,
    Sepia,
}

/// Ce qu'est un préréglage : couleurs écrites ou ambiance calculée.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Genre {
    Classique(Classique),
    Calcule(Ambiance),
}

/// Ambiance : famille de fonds, saturation de l'accent, des fonds, décalage de clarté de
/// l'accent (L\*), écart du second accent (degrés), teinte par défaut (degrés).
const fn amb(fond: Fond, sa: f64, sf: f64, clarte: f64, ecart: f64, teinte: u16) -> Genre {
    Genre::Calcule(Ambiance {
        fond,
        saturation_accent: sa,
        saturation_fond: sf,
        clarte_accent: clarte,
        ecart_secondaire: ecart,
        teinte_par_defaut: teinte,
    })
}

impl Prereglage {
    /// Tous les préréglages, dans l'ordre de l'écran de réglage (par catégorie).
    pub const TOUS: [Prereglage; 27] = [
        Prereglage::Sombre,
        Prereglage::Clair,
        Prereglage::NuitBleue,
        Prereglage::Sepia,
        Prereglage::Graphite,
        Prereglage::Minuit,
        Prereglage::Gothique,
        Prereglage::Expresso,
        Prereglage::Papier,
        Prereglage::Ciel,
        Prereglage::Lin,
        Prereglage::Pastel,
        Prereglage::Dragee,
        Prereglage::Lavande,
        Prereglage::Menthe,
        Prereglage::Neon,
        Prereglage::Cyberpunk,
        Prereglage::Retro80,
        Prereglage::Electrique,
        Prereglage::Foret,
        Prereglage::Ocean,
        Prereglage::Sable,
        Prereglage::Prairie,
        Prereglage::ContrasteSombre,
        Prereglage::ContrasteClair,
        Prereglage::NoirPur,
        Prereglage::NoirPurVif,
    ];

    /// Les quatre thèmes d'origine (couleurs écrites, sans teinte).
    pub const CLASSIQUES: [Prereglage; 4] = [
        Prereglage::Sombre,
        Prereglage::Clair,
        Prereglage::NuitBleue,
        Prereglage::Sepia,
    ];

    fn genre(self) -> Genre {
        use Fond::{Clair, ContrasteClair, ContrasteSombre, NoirPur, Sombre};
        match self {
            Prereglage::Sombre => Genre::Classique(Classique::Sombre),
            Prereglage::Clair => Genre::Classique(Classique::Clair),
            Prereglage::NuitBleue => Genre::Classique(Classique::NuitBleue),
            Prereglage::Sepia => Genre::Classique(Classique::Sepia),
            Prereglage::Graphite => amb(Sombre, 0.35, 0.03, 0.0, 30.0, 210),
            Prereglage::Minuit => amb(Sombre, 0.62, 0.25, 0.0, 40.0, 228),
            Prereglage::Gothique => amb(Sombre, 0.60, 0.20, -6.0, 20.0, 350),
            Prereglage::Expresso => amb(Sombre, 0.55, 0.18, -2.0, 25.0, 28),
            Prereglage::Papier => amb(Clair, 0.45, 0.05, 0.0, 30.0, 40),
            Prereglage::Ciel => amb(Clair, 0.75, 0.22, 0.0, 40.0, 205),
            Prereglage::Lin => amb(Clair, 0.50, 0.25, -2.0, 25.0, 35),
            Prereglage::Pastel => amb(Clair, 0.50, 0.40, 3.0, 55.0, 200),
            Prereglage::Dragee => amb(Clair, 0.55, 0.45, 3.0, 40.0, 330),
            Prereglage::Lavande => amb(Clair, 0.50, 0.40, 3.0, 50.0, 265),
            Prereglage::Menthe => amb(Clair, 0.50, 0.40, 3.0, 45.0, 155),
            Prereglage::Neon => amb(Sombre, 1.00, 0.38, 6.0, 135.0, 185),
            Prereglage::Cyberpunk => amb(Sombre, 1.00, 0.40, 6.0, 160.0, 300),
            Prereglage::Retro80 => amb(Sombre, 0.92, 0.35, 4.0, 150.0, 315),
            Prereglage::Electrique => amb(Sombre, 0.95, 0.35, 5.0, 60.0, 250),
            Prereglage::Foret => amb(Sombre, 0.50, 0.22, -2.0, 40.0, 140),
            Prereglage::Ocean => amb(Sombre, 0.65, 0.25, 0.0, 35.0, 195),
            Prereglage::Sable => amb(Clair, 0.45, 0.30, -2.0, 30.0, 42),
            Prereglage::Prairie => amb(Clair, 0.55, 0.28, 0.0, 45.0, 95),
            Prereglage::ContrasteSombre => amb(ContrasteSombre, 1.00, 0.0, 0.0, 180.0, 55),
            Prereglage::ContrasteClair => amb(ContrasteClair, 1.00, 0.0, 0.0, 180.0, 230),
            Prereglage::NoirPur => amb(NoirPur, 0.60, 0.15, 0.0, 40.0, 210),
            Prereglage::NoirPurVif => amb(NoirPur, 0.95, 0.20, 4.0, 150.0, 330),
        }
    }

    /// Nom dans `config.json` (`themes.<interface>.prereglage`).
    pub fn cle(self) -> &'static str {
        match self {
            Prereglage::Sombre => "sombre",
            Prereglage::Clair => "clair",
            Prereglage::NuitBleue => "nuitBleue",
            Prereglage::Sepia => "sepia",
            Prereglage::Graphite => "graphite",
            Prereglage::Minuit => "minuit",
            Prereglage::Gothique => "gothique",
            Prereglage::Expresso => "expresso",
            Prereglage::Papier => "papier",
            Prereglage::Ciel => "ciel",
            Prereglage::Lin => "lin",
            Prereglage::Pastel => "pastel",
            Prereglage::Dragee => "dragee",
            Prereglage::Lavande => "lavande",
            Prereglage::Menthe => "menthe",
            Prereglage::Neon => "neon",
            Prereglage::Cyberpunk => "cyberpunk",
            Prereglage::Retro80 => "retro80",
            Prereglage::Electrique => "electrique",
            Prereglage::Foret => "foret",
            Prereglage::Ocean => "ocean",
            Prereglage::Sable => "sable",
            Prereglage::Prairie => "prairie",
            Prereglage::ContrasteSombre => "contrasteSombre",
            Prereglage::ContrasteClair => "contrasteClair",
            Prereglage::NoirPur => "noirPur",
            Prereglage::NoirPurVif => "noirPurVif",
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
            Prereglage::Graphite => "Graphite",
            Prereglage::Minuit => "Minuit",
            Prereglage::Gothique => "Gothique",
            Prereglage::Expresso => "Expresso",
            Prereglage::Papier => "Papier",
            Prereglage::Ciel => "Ciel",
            Prereglage::Lin => "Lin",
            Prereglage::Pastel => "Pastel",
            Prereglage::Dragee => "Dragée",
            Prereglage::Lavande => "Lavande",
            Prereglage::Menthe => "Menthe",
            Prereglage::Neon => "Néon",
            Prereglage::Cyberpunk => "Cyberpunk",
            Prereglage::Retro80 => "Rétro 80",
            Prereglage::Electrique => "Électrique",
            Prereglage::Foret => "Forêt",
            Prereglage::Ocean => "Océan",
            Prereglage::Sable => "Sable",
            Prereglage::Prairie => "Prairie",
            Prereglage::ContrasteSombre => "Contraste sombre",
            Prereglage::ContrasteClair => "Contraste clair",
            Prereglage::NoirPur => "Noir pur",
            Prereglage::NoirPurVif => "Noir pur vif",
        }
    }

    /// Une ligne de description (infobulle de la vignette).
    pub fn description(self) -> &'static str {
        match self {
            Prereglage::Sombre => "Gris anthracite, celui de la maquette",
            Prereglage::Clair => "Blanc et gris très clairs",
            Prereglage::NuitBleue => "Bleu marine profond",
            Prereglage::Sepia => "Papier ancien, encre brune",
            Prereglage::Graphite => "Gris neutres, accent discret",
            Prereglage::Minuit => "Bleu nuit, accent vif",
            Prereglage::Gothique => "Rouge sourd sur noir",
            Prereglage::Expresso => "Brun chaud, crème et caramel",
            Prereglage::Papier => "Blanc cassé, accent sobre",
            Prereglage::Ciel => "Bleu clair et lumineux",
            Prereglage::Lin => "Toile naturelle, tons chauds",
            Prereglage::Pastel => "Couleurs poudrées",
            Prereglage::Dragee => "Rose tendre",
            Prereglage::Lavande => "Mauve apaisant",
            Prereglage::Menthe => "Vert d’eau",
            Prereglage::Neon => "Accents électriques sur fond coloré",
            Prereglage::Cyberpunk => "Enseignes dans la nuit",
            Prereglage::Retro80 => "Magenta et cyan des cassettes",
            Prereglage::Electrique => "Bleus et violets sous tension",
            Prereglage::Foret => "Verts profonds et mousse",
            Prereglage::Ocean => "Du turquoise au bleu profond",
            Prereglage::Sable => "Dunes et coquillages",
            Prereglage::Prairie => "Herbe tendre au soleil",
            Prereglage::ContrasteSombre => "Blanc sur noir, accent jaune",
            Prereglage::ContrasteClair => "Noir sur blanc, accent bleu",
            Prereglage::NoirPur => "Fonds noirs, accent sobre",
            Prereglage::NoirPurVif => "Fonds noirs, accents néon",
        }
    }

    /// Catégorie de l'écran de réglage.
    pub fn categorie(self) -> Categorie {
        use Prereglage as P;
        match self {
            P::Sombre | P::Clair | P::NuitBleue | P::Sepia => Categorie::Classiques,
            P::Graphite | P::Minuit | P::Gothique | P::Expresso => Categorie::Sombres,
            P::Papier | P::Ciel | P::Lin => Categorie::Clairs,
            P::Pastel | P::Dragee | P::Lavande | P::Menthe => Categorie::Pastels,
            P::Neon | P::Cyberpunk | P::Retro80 | P::Electrique => Categorie::Neons,
            P::Foret | P::Ocean | P::Sable | P::Prairie => Categorie::Nature,
            P::ContrasteSombre | P::ContrasteClair => Categorie::ContrasteEleve,
            P::NoirPur | P::NoirPurVif => Categorie::NoirPur,
        }
    }

    /// Ambiance d'un thème calculé (`None` : thème d'origine, couleurs écrites).
    pub fn ambiance(self) -> Option<Ambiance> {
        match self.genre() {
            Genre::Classique(_) => None,
            Genre::Calcule(a) => Some(a),
        }
    }

    /// Teinte proposée d'emblée (`None` : le thème n'a pas de teinte réglable).
    pub fn teinte_par_defaut(self) -> Option<u16> {
        self.ambiance().map(|a| a.teinte_par_defaut)
    }

    /// Couleurs du préréglage pour une interface, à sa teinte par défaut.
    pub fn theme(self, interface: Mode) -> Theme {
        self.theme_teinte(interface, None)
    }

    /// Couleurs pour une interface et une teinte (en degrés ; `None` : teinte par défaut).
    /// Les thèmes d'origine ignorent la teinte.
    pub fn theme_teinte(self, interface: Mode, teinte: Option<u16>) -> Theme {
        match self.genre() {
            Genre::Classique(c) => c.theme(interface),
            Genre::Calcule(a) => {
                ambiances::construire(&a, f64::from(teinte.unwrap_or(a.teinte_par_defaut)), interface)
            }
        }
    }
}

impl Classique {
    /// Couleurs pour une interface : la vue complète et les notes rapides
    /// diffèrent par le fond, les panneaux et l'accent (bleu lavande / ambre dans Sombre).
    fn theme(self, interface: Mode) -> Theme {
        let rapide = interface == Mode::Rapide;
        match self {
            Classique::Sombre => Theme {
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
            Classique::Clair => Theme {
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
            Classique::NuitBleue => Theme {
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
            Classique::Sepia => Theme {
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
