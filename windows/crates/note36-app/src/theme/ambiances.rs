//! Thèmes calculés (FR-134), sur le modèle de 36Music (`docs/APPARENCE.md` de 36Music).
//!
//! Une [`Ambiance`] ne porte **aucune couleur** : seulement un caractère (famille de fonds,
//! saturation des accents et des fonds, lumière de l'accent, écart du second accent). Elle se
//! combine à une **teinte** libre (0 à 359°) : chaque ambiance a ainsi tout le cercle des
//! teintes au lieu de quelques variantes écrites à la main.
//!
//! Toutes les couleurs sont calculées par [`nuance`] en visant une **clarté CIE L\*** —
//! autrement dit une **luminance relative**, celle du calcul de contraste WCAG — et non une
//! clarté TSL fixe : à clarté TSL égale, un jaune éclaire deux fois plus qu'un bleu. Les clartés
//! visées ([`Cibles`]) décident seules des contrastes et des écarts entre bandes (D-052) : un
//! « Néon » jaune et un « Néon » bleu ont les mêmes, par construction. Les tests mesurent toutes
//! les ambiances sur douze teintes, dans les deux interfaces.
//!
//! La vue complète prend l'accent sur la teinte choisie ; les notes rapides le prennent sur la
//! teinte **secondaire** (teinte + écart), comme Sombre distingue déjà les deux vues (lavande /
//! ambre).

use egui::Color32;

use super::Theme;
use super::contraste::{contraste, luminance};
use crate::mode::Mode;

/// Famille de fonds d'une ambiance : décide des clartés visées.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fond {
    /// Fonds sombres teintés.
    Sombre,
    /// Fonds clairs teintés.
    Clair,
    /// Fonds noirs absolus (écrans OLED) ; seuls le ruban et les éléments interactifs s'en
    /// détachent.
    NoirPur,
    /// Blanc sur noir, bordures nettes.
    ContrasteSombre,
    /// Noir sur blanc, bordures nettes.
    ContrasteClair,
}

/// Le caractère d'un thème calculé, sans sa teinte.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ambiance {
    pub fond: Fond,
    /// Saturation des accents (0 à 1).
    pub saturation_accent: f64,
    /// Saturation des fonds (0 à 1) : au-delà de quelques pour cent, le gris devient couleur.
    pub saturation_fond: f64,
    /// Décalage de la clarté de l'accent, en unités de L\* (positif : plus lumineux). Borné par
    /// la famille de fonds : trop clair, le texte posé dessus ne passe plus ; trop sombre,
    /// l'accent disparaît dans le fond.
    pub clarte_accent: f64,
    /// Écart, en degrés, entre la teinte choisie et celle de l'accent des notes rapides.
    pub ecart_secondaire: f64,
    /// Teinte proposée tant que l'utilisateur n'en a pas choisi.
    pub teinte_par_defaut: u16,
}

/// Clartés CIE L\* visées pour une famille de fonds. `_c` : vue complète ; `_r` : notes rapides.
#[derive(Clone, Copy, Debug)]
struct Cibles {
    titre: f64,
    ruban: f64,
    edition: f64,
    fond_c: f64,
    fond_r: f64,
    panneau_c: f64,
    panneau_r: f64,
    colonne: f64,
    etat_c: f64,
    etat_r: f64,
    survol: f64,
    bordure: f64,
    selection: f64,
    ligne: f64,
    marge_fond: f64,
    marge_texte: f64,
    texte: f64,
    secondaire: f64,
    attenue: f64,
    inactif: f64,
    accent: f64,
    accent_min: f64,
    accent_max: f64,
    lien: f64,
    etats: f64,
}

/// Fonds sombres : les clartés de Sombre (maquette), mesurées.
const SOMBRE: Cibles = Cibles {
    titre: 5.5,
    ruban: 19.5,
    edition: 12.0,
    fond_c: 8.0,
    fond_r: 12.0,
    panneau_c: 7.0,
    panneau_r: 11.0,
    colonne: 11.0,
    etat_c: 5.5,
    etat_r: 10.0,
    survol: 26.0,
    bordure: 20.0,
    selection: 27.0,
    ligne: 16.5,
    marge_fond: 10.0,
    marge_texte: 58.0,
    texte: 93.0,
    secondaire: 72.0,
    attenue: 62.0,
    inactif: 74.0,
    accent: 76.0,
    accent_min: 64.0,
    accent_max: 84.0,
    lien: 80.0,
    etats: 78.0,
};

/// Fonds clairs : les clartés de Clair, mesurées.
const CLAIR: Cibles = Cibles {
    titre: 85.5,
    ruban: 92.0,
    edition: 98.5,
    fond_c: 96.0,
    fond_r: 98.5,
    panneau_c: 93.0,
    panneau_r: 95.5,
    colonne: 95.5,
    etat_c: 90.0,
    etat_r: 95.5,
    survol: 86.5,
    bordure: 83.0,
    selection: 86.0,
    ligne: 94.5,
    marge_fond: 95.0,
    marge_texte: 42.0,
    texte: 12.0,
    secondaire: 35.0,
    attenue: 42.0,
    inactif: 35.0,
    accent: 38.0,
    accent_min: 28.0,
    accent_max: 45.0,
    lien: 36.0,
    etats: 36.0,
};

/// Noir pur : les fonds à 0, le ruban, le survol et la sélection s'en détachent.
const NOIR_PUR: Cibles = Cibles {
    titre: 0.0,
    ruban: 12.0,
    edition: 0.0,
    fond_c: 0.0,
    fond_r: 0.0,
    panneau_c: 0.0,
    panneau_r: 0.0,
    colonne: 0.0,
    etat_c: 0.0,
    etat_r: 0.0,
    survol: 19.0,
    bordure: 17.0,
    selection: 22.0,
    ligne: 7.0,
    marge_fond: 0.0,
    ..SOMBRE
};

/// Contraste élevé, blanc sur noir.
const CONTRASTE_SOMBRE: Cibles = Cibles {
    titre: 0.0,
    ruban: 16.0,
    edition: 0.0,
    fond_c: 0.0,
    fond_r: 0.0,
    panneau_c: 0.0,
    panneau_r: 0.0,
    colonne: 0.0,
    etat_c: 0.0,
    etat_r: 0.0,
    survol: 30.0,
    bordure: 62.0,
    selection: 34.0,
    ligne: 10.0,
    marge_fond: 0.0,
    marge_texte: 80.0,
    texte: 100.0,
    secondaire: 88.0,
    attenue: 80.0,
    inactif: 88.0,
    accent: 86.0,
    accent_min: 82.0,
    accent_max: 88.0,
    lien: 88.0,
    etats: 84.0,
};

/// Contraste élevé, noir sur blanc.
const CONTRASTE_CLAIR: Cibles = Cibles {
    titre: 80.0,
    ruban: 90.0,
    edition: 100.0,
    fond_c: 100.0,
    fond_r: 100.0,
    panneau_c: 97.0,
    panneau_r: 97.0,
    colonne: 97.0,
    etat_c: 92.0,
    etat_r: 97.0,
    survol: 83.0,
    bordure: 35.0,
    selection: 78.0,
    ligne: 94.0,
    marge_fond: 97.0,
    marge_texte: 25.0,
    texte: 0.0,
    secondaire: 18.0,
    attenue: 25.0,
    inactif: 18.0,
    accent: 26.0,
    accent_min: 18.0,
    accent_max: 30.0,
    lien: 24.0,
    etats: 28.0,
};

impl Fond {
    fn cibles(self) -> &'static Cibles {
        match self {
            Fond::Sombre => &SOMBRE,
            Fond::Clair => &CLAIR,
            Fond::NoirPur => &NOIR_PUR,
            Fond::ContrasteSombre => &CONTRASTE_SOMBRE,
            Fond::ContrasteClair => &CONTRASTE_CLAIR,
        }
    }

    /// Vrai pour les familles à fond sombre.
    pub fn est_sombre(self) -> bool {
        matches!(self, Fond::Sombre | Fond::NoirPur | Fond::ContrasteSombre)
    }
}

/// Teinte ramenée dans [0, 360) ; une teinte non finie (NaN, infini) vaut 0° au lieu de
/// donner des couleurs noires (revue FR-134).
pub fn normaliser(teinte: f64) -> f64 {
    if teinte.is_finite() {
        teinte.rem_euclid(360.0)
    } else {
        0.0
    }
}

/// Teinte / saturation / clarté (TSL) vers RVB, composantes de 0 à 1.
fn tsl_vers_rvb(teinte: f64, saturation: f64, clarte: f64) -> [f64; 3] {
    let h = normaliser(teinte) / 60.0;
    let s = saturation.clamp(0.0, 1.0);
    let c = (1.0 - (2.0 * clarte - 1.0).abs()) * s;
    let x = c * (1.0 - (h % 2.0 - 1.0).abs());
    let m = clarte - c / 2.0;
    let (r, v, b) = match h as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    [r + m, v + m, b + m].map(|k| k.clamp(0.0, 1.0))
}

fn octet(k: f64) -> u8 {
    // Borné à [0, 255] avant la conversion : aucune troncature possible.
    (k * 255.0).round().clamp(0.0, 255.0) as u8
}

fn couleur(rvb: [f64; 3]) -> Color32 {
    Color32::from_rgb(octet(rvb[0]), octet(rvb[1]), octet(rvb[2]))
}

/// Luminance relative visée pour une clarté CIE L\* (inverse de [`super::clarte`]).
pub fn luminance_de_clarte(l: f64) -> f64 {
    let l = l.clamp(0.0, 100.0);
    if l > 8.0 {
        ((l + 16.0) / 116.0).powi(3)
    } else {
        l * 27.0 / 24389.0
    }
}

/// Couleur de teinte et de saturation données, ramenée à la **luminance relative** visée :
/// la clarté TSL est cherchée par dichotomie (la luminance croît avec elle).
pub fn teinter(teinte: f64, saturation: f64, luminance_visee: f64) -> Color32 {
    let (mut bas, mut haut) = (0.0_f64, 1.0_f64);
    for _ in 0..40 {
        let milieu = (bas + haut) / 2.0;
        if luminance(couleur(tsl_vers_rvb(teinte, saturation, milieu))) < luminance_visee {
            bas = milieu;
        } else {
            haut = milieu;
        }
    }
    // La plus proche des deux bornes, une fois arrondie aux octets.
    let [a, b] = [bas, haut].map(|l| couleur(tsl_vers_rvb(teinte, saturation, l)));
    if (luminance(a) - luminance_visee).abs() <= (luminance(b) - luminance_visee).abs() {
        a
    } else {
        b
    }
}

/// [`teinter`] à la clarté CIE L\* visée.
pub fn nuance(teinte: f64, saturation: f64, clarte: f64) -> Color32 {
    teinter(teinte, saturation, luminance_de_clarte(clarte))
}

/// Teintes des couleurs d'état, fixes (elles gardent leur sens quelle que soit la teinte).
const TEINTE_SUCCES: f64 = 130.0;
const TEINTE_AVERTISSEMENT: f64 = 38.0;
const TEINTE_ERREUR: f64 = 4.0;

/// Clarté de l'accent d'une ambiance, bornée par sa famille de fonds.
fn clarte_accent(ambiance: &Ambiance) -> f64 {
    let c = ambiance.fond.cibles();
    (c.accent + ambiance.clarte_accent).clamp(c.accent_min, c.accent_max)
}

/// Couleur de l'accent d'une ambiance pour une teinte et une interface (sert aussi à peindre
/// la barre des teintes : ses bandes montrent l'accent réellement obtenu).
pub fn accent(ambiance: &Ambiance, teinte: f64, interface: Mode) -> Color32 {
    let h = teinte_accent(ambiance, teinte, interface);
    nuance(h, ambiance.saturation_accent, clarte_accent(ambiance))
}

fn teinte_accent(ambiance: &Ambiance, teinte: f64, interface: Mode) -> f64 {
    // Normalisée d'abord : une teinte non finie donne l'accent de 0°, écart compris.
    let h = normaliser(teinte);
    match interface {
        Mode::Complete => h,
        Mode::Rapide => normaliser(h + ambiance.ecart_secondaire),
    }
}

/// Construit le thème d'une ambiance, pour une teinte (en degrés) et une interface.
pub fn construire(ambiance: &Ambiance, teinte: f64, interface: Mode) -> Theme {
    let c = ambiance.fond.cibles();
    let rapide = interface == Mode::Rapide;
    let h = normaliser(teinte);
    let h_accent = teinte_accent(ambiance, teinte, interface);
    let (sa, sf) = (ambiance.saturation_accent, ambiance.saturation_fond);
    let sombre = ambiance.fond.est_sombre();
    // Les fonds clairs sont plus pâles que les bandes qui les entourent : la page reste
    // lumineuse, le ruban et la barre de titre portent la couleur.
    let s_page = if sombre { sf } else { sf * 0.6 };
    let fond = |l: f64| nuance(h, sf, l);
    let page = |l: f64| nuance(h, s_page, l);

    let accent = nuance(h_accent, sa, clarte_accent(ambiance));
    // Le texte posé sur l'accent suit la lumière de l'accent, jamais celle du thème.
    let accent_texte = [nuance(h_accent, sa * 0.6, 6.0), nuance(h_accent, sa * 0.15, 99.0)]
        .into_iter()
        .max_by(|a, b| contraste(*a, accent).total_cmp(&contraste(*b, accent)))
        .unwrap_or(accent);
    let texte = nuance(h, sf * 0.5, c.texte);
    // Liens : la teinte choisie, toujours assez saturée pour se distinguer du texte.
    let s_lien = sa.max(0.6);
    let s_etat = 0.65;
    let edition = page(c.edition);
    let ruban = fond(c.ruban);
    Theme {
        fond: page(if rapide { c.fond_r } else { c.fond_c }),
        fond_panneau: page(if rapide { c.panneau_r } else { c.panneau_c }),
        fond_edition: edition,
        fond_colonne: page(c.colonne),
        fond_ruban: ruban,
        fond_barre_titre: fond(c.titre),
        fond_barre_etat: fond(if rapide { c.etat_r } else { c.etat_c }),
        texte,
        texte_secondaire: nuance(h, sf * 0.7, c.secondaire),
        texte_attenue: nuance(h, sf * 0.7, c.attenue),
        accent,
        accent_texte,
        selection: nuance(h_accent, (sa * 0.7).max(sf), c.selection),
        ligne_courante: page(c.ligne),
        marge_fond: page(c.marge_fond),
        marge_texte: nuance(h, sf * 0.7, c.marge_texte),
        marge_texte_courant: texte,
        bordure: nuance(h, sf * 0.9, c.bordure),
        survol: fond(c.survol),
        onglet_actif: if rapide { ruban } else { edition },
        onglet_inactif_texte: nuance(h, sf * 0.7, c.inactif),
        lien: nuance(h, s_lien, c.lien),
        succes: nuance(TEINTE_SUCCES, s_etat, c.etats),
        avertissement: nuance(TEINTE_AVERTISSEMENT, s_etat, c.etats),
        erreur: nuance(TEINTE_ERREUR, s_etat, c.etats),
    }
}
