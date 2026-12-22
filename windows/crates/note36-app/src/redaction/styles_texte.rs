//! Rendu des styles du menu « Styles » (FR-139, D-061) dans la zone de rédaction : fond du code
//! en ligne, bande d'un bloc de code, chapeau, majuscules affichées.
//!
//! - **Couleur du code** : aucun jeton de thème en plus ; le fond du code est le fond d'édition
//!   teinté vers la couleur du texte ([`fond_code`]), assez peu pour que le texte y garde un
//!   contraste d'au moins 4,5:1 (D-059), vérifié sur les 27 thèmes des deux modes.
//! - **Majuscules** : seulement à l'affichage, caractère pour caractère (« ß » reste « ß » : sa
//!   majuscule fait deux lettres et décalerait le curseur) ; le texte enregistré, copié et
//!   exporté reste celui d'origine.
//! - **Mode rapide** : le code en ligne n'a que son fond (tout y est déjà à chasse fixe), le
//!   chapeau a des rangées plus hautes ([`hauteur_rangee`]) et le numéro de la marge reste sur
//!   la ligne de base de sa première rangée (FR-140), un bloc de code est une bande continue sur
//!   ses lignes.
//! - **Vue complète** : fond arrondi du code en ligne, bande arrondie du bloc de code, qui ne va
//!   pas à la ligne et défile de côté (molette avec Maj, ou suivi du curseur ; décalage gardé
//!   par bloc dans la mémoire d'egui).

use std::ops::Range;

use egui::{Color32, CornerRadius, Id, Painter, Pos2, Rect, Ui, pos2, vec2};

use super::rendu::Gabarit;
use crate::theme::Theme;
use crate::theme::contraste;

/// Contraste minimal du texte sur le fond du code (D-059).
pub const CONTRASTE_CODE: f32 = 4.5;
/// Part de la couleur du texte mêlée au fond d'édition pour le fond du code, au plus.
const TEINTE_CODE: f32 = 0.12;
/// Chapeau en mode rapide : texte de 16 px et rangées de 28 px à 100 %.
pub const TAILLE_CHAPEAU_RAPIDE: f32 = 16.0;
pub const HAUTEUR_CHAPEAU_RAPIDE: f32 = 28.0;
/// Chapeau en page : 14 pt (12 pt + 2 pt).
pub const POINTS_CHAPEAU: i32 = 14;
/// Code en page : 14 px à 100 % (la chasse fixe paraît plus grande que la proportionnelle).
pub const TAILLE_CODE_PAGE: f32 = 14.0;
/// Marge intérieure de la bande d'un bloc de code en page, à gauche et à droite du texte.
pub const MARGE_CODE: f32 = 10.0;
/// Arrondi des fonds de code en page.
const ARRONDI_PAGE: u8 = 4;
/// Arrondi du fond du code en ligne en mode rapide (petit : la grille reste nette).
const ARRONDI_RAPIDE: u8 = 2;

/// Fond du code (en ligne et bloc) d'un thème : le fond d'édition teinté vers le texte, assez
/// peu pour que le texte y reste lisible (contraste d'au moins [`CONTRASTE_CODE`] s'il l'était
/// sur le fond d'édition).
pub fn fond_code(theme: &Theme) -> Color32 {
    let fond = theme.fond_edition.to_opaque();
    let mut t = TEINTE_CODE;
    loop {
        let c = fond.lerp_to_gamma(theme.texte.to_opaque(), t);
        if t <= 0.02 || contraste(theme.texte, c) >= CONTRASTE_CODE {
            return c;
        }
        t -= 0.01;
    }
}

/// Texte en majuscules pour l'affichage, caractère pour caractère : un caractère dont la
/// majuscule fait plusieurs lettres reste tel quel (les colonnes du curseur ne bougent pas).
pub fn majuscules_affichees(texte: &str) -> String {
    texte
        .chars()
        .map(|c| {
            let mut m = c.to_uppercase();
            match (m.next(), m.next()) {
                (Some(u), None) => u,
                _ => c,
            }
        })
        .collect()
}

/// Hauteur d'une rangée en mode rapide : plus haute pour un chapeau.
pub fn hauteur_rangee(g: Gabarit, chapeau: bool) -> f32 {
    if chapeau {
        (HAUTEUR_CHAPEAU_RAPIDE * g.zoom).round()
    } else {
        g.hauteur()
    }
}

/// Ce qu'une ligne mise en forme demande de peindre en plus de son texte.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Decor {
    /// Caractères du code en ligne (fond sous le texte).
    pub codes: Vec<Range<usize>>,
    /// La ligne est dans un bloc de code : (première ligne du bloc, dernière ligne du bloc).
    pub bloc_code: Option<(bool, bool)>,
    /// Identifiant du bloc de code (défilement de côté en page).
    pub id_bloc: Option<String>,
    /// La ligne est un chapeau (rangées plus hautes en mode rapide).
    pub chapeau: bool,
}

/// Peint le fond du code en ligne d'une ligne posée en `coin` : un rectangle (arrondi en page)
/// par suite de caractères de code sur une même rangée.
pub fn peindre_codes(
    peintre: &Painter,
    galley: &egui::Galley,
    coin: Pos2,
    decor: &Decor,
    theme: &Theme,
    page: bool,
) {
    if decor.codes.is_empty() {
        return;
    }
    let couleur = fond_code(theme);
    let arrondi = CornerRadius::same(if page { ARRONDI_PAGE } else { ARRONDI_RAPIDE });
    let dans_le_code = |i: usize| decor.codes.iter().any(|r| r.contains(&i));
    let mut index = 0;
    for rangee in &galley.rows {
        let haut = coin.y + rangee.pos.y;
        let bas = haut + rangee.row.size.y;
        let mut suite: Option<(f32, f32)> = None;
        let poser = |suite: &mut Option<(f32, f32)>| {
            if let Some((a, b)) = suite.take() {
                let rect = Rect::from_min_max(pos2(a - 1.0, haut + 1.0), pos2(b + 1.0, bas - 1.0));
                peintre.rect_filled(rect, arrondi, couleur);
            }
        };
        for g in &rangee.row.glyphs {
            let x = coin.x + rangee.pos.x + g.pos.x;
            if dans_le_code(index) {
                suite = Some(match suite {
                    Some((a, _)) => (a, x + g.advance_width),
                    None => (x, x + g.advance_width),
                });
            } else {
                poser(&mut suite);
            }
            index += 1;
        }
        poser(&mut suite);
        if rangee.row.ends_with_newline {
            index += 1;
        }
    }
}

/// Bande d'un bloc de code : de `gauche` à `droite`, sur la hauteur `haut..bas` de la ligne ;
/// arrondie en haut sur la première ligne du bloc et en bas sur la dernière (en page).
pub fn peindre_bande(
    peintre: &Painter,
    rect: Rect,
    (premiere, derniere): (bool, bool),
    theme: &Theme,
    page: bool,
) {
    let r = if page { ARRONDI_PAGE } else { 0 };
    let arrondi = CornerRadius {
        nw: if premiere { r } else { 0 },
        ne: if premiere { r } else { 0 },
        sw: if derniere { r } else { 0 },
        se: if derniere { r } else { 0 },
    };
    peintre.rect_filled(rect, arrondi, fond_code(theme));
}

/// Identifiant du décalage horizontal d'un bloc de code (page).
fn id_defilement(bloc: &str) -> Id {
    Id::new(("36note-defilement-code", bloc))
}

/// Décalage horizontal (points) d'un bloc de code en page.
pub fn decalage(ui: &Ui, bloc: &str) -> f32 {
    ui.data(|d| d.get_temp::<f32>(id_defilement(bloc))).unwrap_or(0.0)
}

/// Range le décalage d'un bloc de code, borné à `0..=max`.
fn definir_decalage(ui: &Ui, bloc: &str, valeur: f32, max: f32) {
    let v = valeur.clamp(0.0, max.max(0.0));
    ui.data_mut(|d| d.insert_temp(id_defilement(bloc), v));
}

/// Défilement de côté d'une ligne de bloc de code en page : la molette avec Maj au-dessus de
/// la bande, et le suivi du curseur (`curseur_x` : abscisse du curseur dans le galley, s'il est
/// sur cette ligne). Rend vrai si le décalage a changé (une nouvelle image est demandée).
pub fn defiler(
    ui: &Ui,
    bloc: &str,
    bande: Rect,
    largeur_texte: f32,
    marge: f32,
    curseur_x: Option<f32>,
) -> bool {
    let visible = (bande.width() - 2.0 * marge).max(1.0);
    let max = (largeur_texte - visible).max(0.0);
    let avant = decalage(ui, bloc);
    let mut voulu = avant.min(max);
    let survol = ui.rect_contains_pointer(bande);
    if survol {
        let dx = ui.input(|i| i.smooth_scroll_delta.x);
        if dx != 0.0 && max > 0.0 {
            voulu -= dx;
        }
    }
    if let Some(x) = curseur_x {
        if x < voulu {
            voulu = x;
        } else if x > voulu + visible - 2.0 {
            voulu = x - visible + 2.0;
        }
    }
    definir_decalage(ui, bloc, voulu, max);
    let apres = decalage(ui, bloc);
    if (apres - avant).abs() > 0.1 {
        ui.ctx().request_repaint();
        return true;
    }
    false
}

/// Petit indicateur de défilement sous un bloc de code plus large que sa bande.
pub fn peindre_indicateur(
    peintre: &Painter,
    bande: Rect,
    largeur_texte: f32,
    marge: f32,
    decalage: f32,
    theme: &Theme,
) {
    let visible = (bande.width() - 2.0 * marge).max(1.0);
    if largeur_texte <= visible + 0.5 {
        return;
    }
    let part = (visible / largeur_texte).clamp(0.1, 1.0);
    let course = bande.width() - 2.0 * marge;
    let longueur = course * part;
    let debut =
        bande.min.x + marge + (course - longueur) * (decalage / (largeur_texte - visible)).clamp(0.0, 1.0);
    let rect = Rect::from_min_size(pos2(debut, bande.max.y - 4.0), vec2(longueur, 2.5));
    peintre.rect_filled(
        rect,
        CornerRadius::same(1),
        theme.texte_attenue.gamma_multiply(0.7),
    );
}

// ---------------------------------------------------------------- dans la zone

impl super::Redaction {
    /// Hauteur d'une rangée de la ligne mise en page `affichee` (mode rapide : plus haute pour un
    /// chapeau).
    pub(super) fn hauteur_rangee(&self, affichee: &super::Affichee) -> f32 {
        hauteur_rangee(self.gabarit(), affichee.decor.chapeau)
    }

    /// Clé du cache des rangées mesurées en mode rapide : le texte, le genre et le style de
    /// paragraphe (un chapeau a des rangées plus hautes).
    pub(super) fn cle_rapide(&self, n: usize, empreinte: u64) -> u64 {
        match self.edition.doc.style_de_ligne(n) {
            Some(style) => {
                use std::hash::{Hash, Hasher};
                let mut h = std::collections::hash_map::DefaultHasher::new();
                (empreinte, style).hash(&mut h);
                h.finish()
            }
            None => empreinte,
        }
    }

    /// Ligne de base du texte de la ligne `n`, depuis le haut de la ligne : celle de sa première
    /// rangée mise en page (`affichee`), sinon (ligne vide) celle d'un texte normal, ou de
    /// chapeau, centré dans une rangée (FR-140). Le numéro de la marge s'y pose.
    pub(super) fn ligne_de_base(
        &self,
        peintre: &Painter,
        n: usize,
        affichee: Option<&super::Affichee>,
    ) -> f32 {
        if let Some(base) = affichee.and_then(|a| super::centrage::ligne_de_base(&a.galley)) {
            return base;
        }
        let chapeau = self.page.is_none()
            && self.edition.doc.style_de_ligne(n) == Some(note36_core::modele::STYLE_CHAPEAU);
        let g = self.gabarit();
        let mut police = super::rendu::police(g);
        if chapeau {
            police.size = TAILLE_CHAPEAU_RAPIDE * g.zoom;
        }
        let hauteur = hauteur_rangee(g, chapeau);
        let job = egui::text::LayoutJob::single_section(
            "0".to_owned(),
            egui::TextFormat {
                font_id: police,
                line_height: Some(hauteur),
                valign: egui::Align::Center,
                ..Default::default()
            },
        );
        let galley = super::centrage::centree(peintre.ctx(), peintre.layout_job(job));
        super::centrage::ligne_de_base(&galley).unwrap_or(hauteur / 2.0)
    }

    /// Décalage horizontal de la ligne `n` si c'est une ligne de bloc de code en page.
    pub(super) fn decalage_code(&self, ui: &Ui, n: usize) -> f32 {
        if self.page.is_none() {
            return 0.0;
        }
        match self.edition.doc.ligne(n) {
            Some(v) if v.bloc.est_code() => decalage(ui, &v.bloc.id),
            _ => 0.0,
        }
    }

    /// Peint, sous le texte de la ligne `n`, la bande d'un bloc de code et les fonds du code en
    /// ligne ; fait défiler de côté un bloc de code en page. Rend le peintre du texte de la
    /// ligne : coupé à la bande pour un bloc de code en page.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn peindre_styles(
        &self,
        ui: &Ui,
        peintre: &Painter,
        n: usize,
        ligne: &super::Affichee,
        debut_ligne: Pos2,
        coin: Pos2,
        bas: f32,
        largeur_texte: Option<f32>,
        visible: Rect,
        theme: &Theme,
    ) -> Painter {
        let page = self.page.is_some();
        let decor = &ligne.decor;
        let mut peintre_texte = peintre.clone();
        if let Some(bords) = decor.bloc_code {
            let bas = if page && bords.1 {
                bas - super::vue_page::ESPACE_PARAGRAPHE * self.zoom
            } else {
                bas
            };
            let bande = if page {
                let largeur = largeur_texte.unwrap_or(super::vue_page::LARGEUR_TEXTE_MAX * self.zoom);
                Rect::from_min_max(debut_ligne, pos2(debut_ligne.x + largeur, bas))
            } else {
                Rect::from_min_max(
                    pos2(
                        debut_ligne.x - super::mesures::INTERIEUR_GAUCHE / 2.0,
                        debut_ligne.y,
                    ),
                    pos2(visible.max.x, bas),
                )
            };
            peindre_bande(peintre, bande, bords, theme, page);
            if page && let Some(id) = &decor.id_bloc {
                let marge = MARGE_CODE * self.zoom;
                let largeur_galley = ligne.galley.size().x;
                let curseur = self.edition.curseur;
                let curseur_x = (curseur.ligne == n).then(|| {
                    ligne
                        .galley
                        .pos_from_cursor(super::curseur_galley(curseur.colonne))
                        .min
                        .x
                });
                defiler(ui, id, bande, largeur_galley, marge, curseur_x);
                if bords.1 {
                    peindre_indicateur(peintre, bande, largeur_galley, marge, decalage(ui, id), theme);
                }
                let clip = bande
                    .shrink2(vec2(marge / 2.0, 0.0))
                    .intersect(peintre.clip_rect());
                peintre_texte = peintre.with_clip_rect(clip);
            }
        }
        peindre_codes(&peintre_texte, &ligne.galley, coin, decor, theme, page);
        peintre_texte
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mode::Mode;
    use crate::theme::Prereglage;

    #[test]
    fn le_texte_du_code_reste_lisible_dans_tous_les_themes() {
        let mut vus = 0;
        for prereglage in Prereglage::TOUS {
            for mode in Mode::TOUS {
                let theme = prereglage.theme(mode);
                let fond = fond_code(&theme);
                assert_ne!(
                    fond,
                    theme.fond_edition.to_opaque(),
                    "{prereglage:?} {mode:?} : fond visible"
                );
                // Texte du code sur son fond, et texte secondaire (chapeau) sur le fond
                // d'édition comme sur celui du code : 4,5:1 partout (D-059).
                for (nom, texte, sur) in [
                    ("code", theme.texte, fond),
                    ("chapeau", theme.texte_secondaire, theme.fond_edition.to_opaque()),
                    ("secondaire sur le code", theme.texte_secondaire, fond),
                ] {
                    let c = contraste(texte, sur);
                    assert!(c >= CONTRASTE_CODE, "{prereglage:?} {mode:?} {nom} : {c:.2}:1");
                }
                vus += 1;
            }
        }
        assert_eq!(vus, 27 * Mode::TOUS.len());
    }

    #[test]
    fn majuscules_caractere_pour_caractere() {
        assert_eq!(majuscules_affichees("été à Noël"), "ÉTÉ À NOËL");
        // « ß » → « SS » ferait deux colonnes : il reste tel quel.
        assert_eq!(majuscules_affichees("straße"), "STRAßE");
        assert_eq!(majuscules_affichees("ﬁn"), "ﬁN");
        for t in ["été à Noël", "straße", "ﬁn", "日本語 abc"] {
            assert_eq!(majuscules_affichees(t).chars().count(), t.chars().count());
        }
    }

    #[test]
    fn rangees_du_chapeau() {
        let g = Gabarit::nouveau(super::super::polices::Polices::Hack, 1.0);
        assert_eq!(hauteur_rangee(g, false), 22.0);
        assert_eq!(hauteur_rangee(g, true), 28.0);
        let g = Gabarit::nouveau(super::super::polices::Polices::Hack, 1.5);
        assert_eq!(hauteur_rangee(g, true), 42.0);
    }
}
