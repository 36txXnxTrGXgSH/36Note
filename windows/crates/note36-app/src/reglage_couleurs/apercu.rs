//! Miniature de l'interface réglée, dessinée avec le thème en cours d'édition (aperçu en
//! direct) : chaque jeton y a sa place, pour qu'on voie ce qu'il colore. Aussi : les vignettes
//! de la grille des thèmes et la barre des teintes (FR-134).

use egui::{Align2, CornerRadius, FontId, Painter, Rect, Response, Sense, Stroke, Ui, pos2, vec2};

use crate::mode::Mode;
use crate::theme::{Ambiance, Theme, accent_ambiance, palette};

/// Taille d'une vignette de la grille des thèmes (sans son nom).
pub const VIGNETTE: egui::Vec2 = egui::Vec2::new(96.0, 58.0);

/// Hauteur de la barre des teintes.
pub const HAUTEUR_TEINTES: f32 = 22.0;

/// Largeur d'une bande de la barre des teintes, en degrés.
pub const PAS_TEINTES: u16 = 5;

/// Vignette d'un thème : barre de titre (avec l'accent du sélecteur de mode), ruban, page avec
/// texte, texte secondaire et un bouton à l'accent ; son nom dessous. `choisi` l'encadre de
/// `cadre`. Rend la réponse (clic, survol) de toute la vignette.
pub fn vignette(ui: &mut Ui, t: &Theme, nom: &str, choisi: bool, cadre: egui::Color32) -> Response {
    let (rect, reponse) = ui.allocate_exact_size(VIGNETTE + vec2(0.0, 16.0), Sense::click());
    let image = Rect::from_min_size(rect.min, VIGNETTE);
    let p = ui.painter_at(rect.expand(2.0));
    p.rect_filled(image, CornerRadius::same(4), t.fond_edition);
    let titre = Rect::from_min_size(image.min, vec2(image.width(), 10.0));
    p.rect_filled(
        titre,
        CornerRadius {
            nw: 4,
            ne: 4,
            sw: 0,
            se: 0,
        },
        t.fond_barre_titre,
    );
    p.circle_filled(pos2(titre.left() + 7.0, titre.center().y), 2.5, t.accent);
    let ruban = Rect::from_min_size(pos2(image.left(), titre.bottom()), vec2(image.width(), 10.0));
    p.rect_filled(ruban, CornerRadius::ZERO, t.fond_ruban);
    for i in 0..3 {
        let x = ruban.left() + 6.0 + i as f32 * 8.0;
        p.rect_filled(
            Rect::from_min_size(pos2(x, ruban.top() + 3.0), vec2(5.0, 4.0)),
            CornerRadius::ZERO,
            t.texte_secondaire,
        );
    }
    let haut = ruban.bottom() + 9.0;
    texte(
        &p,
        image.left() + 6.0,
        haut,
        "Aa",
        FontId::proportional(12.0),
        t.texte,
    );
    p.rect_filled(
        Rect::from_min_size(pos2(image.left() + 26.0, haut - 1.5), vec2(36.0, 3.0)),
        CornerRadius::ZERO,
        t.texte_secondaire,
    );
    p.rect_filled(
        Rect::from_min_size(pos2(image.left() + 6.0, haut + 10.0), vec2(44.0, 3.0)),
        CornerRadius::ZERO,
        t.texte_attenue,
    );
    let bouton = Rect::from_min_size(pos2(image.right() - 30.0, image.bottom() - 13.0), vec2(24.0, 9.0));
    p.rect_filled(bouton, CornerRadius::same(2), t.accent);
    p.rect_filled(
        Rect::from_center_size(bouton.center(), vec2(12.0, 2.0)),
        CornerRadius::ZERO,
        t.accent_texte,
    );
    let (largeur, couleur) = if choisi {
        (2.0_f32, cadre)
    } else if reponse.hovered() {
        (1.5_f32, ui.visuals().widgets.hovered.fg_stroke.color)
    } else {
        (1.0_f32, t.bordure)
    };
    p.rect_stroke(
        image,
        CornerRadius::same(4),
        Stroke::new(largeur, couleur),
        egui::StrokeKind::Outside,
    );
    let mut libelle = egui::RichText::new(nom).size(11.5);
    if choisi {
        libelle = libelle.strong();
    }
    let galee = egui::WidgetText::from(libelle).into_galley(
        ui,
        Some(egui::TextWrapMode::Truncate),
        VIGNETTE.x,
        egui::TextStyle::Body,
    );
    let pos = pos2(rect.center().x - galee.size().x / 2.0, image.bottom() + 2.0);
    p.galley(pos, galee, ui.visuals().text_color());
    reponse
}

/// Teinte (degrés, 0 à 359) sous l'abscisse `x` de la barre `rect`.
pub fn teinte_sous(rect: Rect, x: f32) -> u16 {
    let fraction = ((x - rect.left()) / rect.width()).clamp(0.0, 0.999);
    (fraction * 360.0) as u16
}

/// Barre des teintes d'une ambiance : chaque bande est peinte avec l'accent **réellement
/// calculé** pour sa teinte dans l'interface réglée (une ambiance peu saturée donne une barre
/// presque grise : c'est ce qu'on obtiendra). Rend la teinte visée par un clic ou un glisser.
pub fn barre_teintes(
    ui: &mut Ui,
    ambiance: &Ambiance,
    interface: Mode,
    teinte: u16,
    repere: egui::Color32,
) -> (Response, Option<u16>) {
    let largeur = ui.available_width().clamp(240.0, 480.0);
    let (rect, reponse) = ui.allocate_exact_size(vec2(largeur, HAUTEUR_TEINTES), Sense::click_and_drag());
    let p = ui.painter_at(rect.expand(3.0));
    let bandes = 360 / PAS_TEINTES;
    let pas = rect.width() / f32::from(bandes);
    for i in 0..bandes {
        let h = f64::from(i * PAS_TEINTES);
        let bande = Rect::from_min_size(
            pos2(rect.left() + f32::from(i) * pas, rect.top()),
            vec2(pas + 0.5, rect.height()),
        );
        p.rect_filled(bande, CornerRadius::ZERO, accent_ambiance(ambiance, h, interface));
    }
    let x = rect.left() + (f32::from(teinte % 360) + 0.5) / 360.0 * rect.width();
    let curseur = Rect::from_center_size(pos2(x, rect.center().y), vec2(6.0, rect.height() + 4.0));
    p.rect_stroke(
        curseur,
        CornerRadius::same(2),
        Stroke::new(2.0_f32, repere),
        egui::StrokeKind::Middle,
    );
    let visee = if reponse.clicked() || reponse.dragged() {
        reponse.interact_pointer_pos().map(|pos| teinte_sous(rect, pos.x))
    } else {
        None
    };
    (reponse, visee)
}

/// Hauteur de la miniature (points).
pub const HAUTEUR: f32 = 190.0;

/// Dessine la miniature sur toute la largeur disponible.
pub fn dessiner(ui: &mut Ui, theme: &Theme, interface: Mode) {
    let largeur = ui.available_width().clamp(300.0, 640.0);
    let (rect, _) = ui.allocate_exact_size(vec2(largeur, HAUTEUR), Sense::hover());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, CornerRadius::same(4), theme.fond);
    match interface {
        Mode::Rapide => rapide(&p, rect, theme),
        Mode::Complete => complete(&p, rect, theme),
    }
    p.rect_stroke(
        rect,
        CornerRadius::same(4),
        Stroke::new(1.0_f32, theme.bordure),
        egui::StrokeKind::Inside,
    );
}

fn petit() -> FontId {
    FontId::proportional(10.5)
}

fn chasse_fixe() -> FontId {
    FontId::monospace(10.5)
}

fn texte(p: &Painter, x: f32, y: f32, mot: &str, police: FontId, couleur: egui::Color32) -> Rect {
    p.text(pos2(x, y), Align2::LEFT_CENTER, mot, police, couleur)
}

fn ligne_h(p: &Painter, rect: Rect, y: f32, theme: &Theme) {
    p.line_segment(
        [pos2(rect.left(), y), pos2(rect.right(), y)],
        Stroke::new(1.0_f32, theme.bordure),
    );
}

/// Barre de titre commune : sélecteur de mode (accent) et boutons de fenêtre.
fn barre_titre(p: &Painter, rect: Rect, theme: &Theme, h: f32) -> Rect {
    let barre = Rect::from_min_size(rect.min, vec2(rect.width(), h));
    p.rect_filled(barre, CornerRadius::ZERO, theme.fond_barre_titre);
    let actif = Rect::from_min_size(barre.min + vec2(6.0, 3.0), vec2(16.0, h - 6.0));
    p.rect_filled(actif, CornerRadius::same(3), theme.accent.gamma_multiply(0.22));
    p.circle_filled(actif.center(), 2.5, theme.accent);
    for i in 0..3 {
        let x = barre.right() - 10.0 - i as f32 * 16.0;
        p.line_segment(
            [pos2(x - 3.0, barre.center().y), pos2(x + 3.0, barre.center().y)],
            Stroke::new(1.0_f32, theme.texte_secondaire),
        );
    }
    barre
}

fn rapide(p: &Painter, rect: Rect, t: &Theme) {
    let titre = barre_titre(p, rect, t, 18.0);
    // Onglets dans la barre de titre.
    let actif = Rect::from_min_size(pos2(titre.left() + 30.0, titre.top() + 3.0), vec2(86.0, 15.0));
    p.rect_filled(
        actif,
        CornerRadius {
            nw: 4,
            ne: 4,
            sw: 0,
            se: 0,
        },
        t.onglet_actif,
    );
    texte(
        p,
        actif.left() + 6.0,
        actif.center().y,
        "Courses",
        petit(),
        t.texte,
    );
    texte(
        p,
        actif.right() + 8.0,
        actif.center().y,
        "Idées d’article",
        petit(),
        t.onglet_inactif_texte,
    );

    // Barre d'outils.
    let outils = Rect::from_min_size(pos2(rect.left(), titre.bottom()), vec2(rect.width(), 16.0));
    p.rect_filled(outils, CornerRadius::ZERO, t.fond_ruban);
    texte(
        p,
        outils.left() + 6.0,
        outils.center().y,
        "Fichier  Modifier  Affichage   G  I  S",
        petit(),
        t.texte,
    );
    crate::icones::peindre_pastille(p, pos2(outils.right() - 66.0, outils.center().y), t.succes);
    texte(
        p,
        outils.right() - 58.0,
        outils.center().y,
        "Synchronisé",
        petit(),
        t.succes,
    );
    ligne_h(p, rect, outils.bottom(), t);

    // Zone de rédaction : marge des numéros, ligne courante, sélection, lien.
    let etat_h = 14.0;
    let zone = Rect::from_min_max(
        pos2(rect.left(), outils.bottom()),
        pos2(rect.right(), rect.bottom() - etat_h),
    );
    p.rect_filled(zone, CornerRadius::ZERO, t.fond_edition);
    let marge = Rect::from_min_size(zone.min, vec2(24.0, zone.height()));
    p.rect_filled(marge, CornerRadius::ZERO, t.marge_fond);
    p.line_segment(
        [marge.right_top(), marge.right_bottom()],
        Stroke::new(1.0_f32, t.bordure),
    );
    let lignes = [
        "Courses du samedi",
        "• Pommes (pour la tarte)",
        "• Farine T55",
        "• Œufs ×12",
        "Recette : https://exemple.fr/tarte",
        "Pharmacie avant 19 h",
    ];
    let hauteur_ligne = 15.0;
    for (i, ligne) in lignes.iter().enumerate() {
        let y = zone.top() + 4.0 + hauteur_ligne * (i as f32 + 0.5);
        if y > zone.bottom() - 4.0 {
            break;
        }
        let courante = i == 3;
        if courante {
            let bande = Rect::from_min_max(pos2(marge.right() + 1.0, y - 7.5), pos2(zone.right(), y + 7.5));
            p.rect_filled(bande, CornerRadius::ZERO, t.ligne_courante);
        }
        let numero = if courante {
            t.marge_texte_courant
        } else {
            t.marge_texte
        };
        p.text(
            pos2(marge.right() - 4.0, y),
            Align2::RIGHT_CENTER,
            (i + 1).to_string(),
            petit(),
            numero,
        );
        let x = marge.right() + 6.0;
        match i {
            2 => {
                // « Farine » sélectionné.
                let r = texte(p, x, y, "• ", chasse_fixe(), t.texte);
                let mot = Rect::from_min_size(pos2(r.right(), y - 6.5), vec2(38.0, 13.0));
                p.rect_filled(mot, CornerRadius::ZERO, t.selection);
                texte(p, r.right(), y, "Farine T55", chasse_fixe(), t.texte);
            }
            4 => {
                let r = texte(p, x, y, "Recette : ", chasse_fixe(), t.texte);
                texte(p, r.right(), y, "https://exemple.fr/tarte", chasse_fixe(), t.lien);
            }
            5 => {
                texte(p, x, y, ligne, chasse_fixe(), t.texte_attenue);
            }
            _ => {
                texte(p, x, y, ligne, chasse_fixe(), t.texte);
            }
        }
    }

    barre_etat(
        p,
        rect,
        t,
        etat_h,
        "Ln 4, Col 11 · 214 car. · Notes rapides · 5 · Enregistré",
    );
}

fn complete(p: &Painter, rect: Rect, t: &Theme) {
    let titre = barre_titre(p, rect, t, 20.0);
    texte(
        p,
        titre.left() + 28.0,
        titre.center().y,
        "Travail › Réunions",
        petit(),
        t.texte_secondaire,
    );
    let etat_h = 14.0;
    let bas = rect.bottom() - etat_h;

    // Colonne des portefeuilles.
    let portefeuilles = Rect::from_min_max(pos2(rect.left(), titre.bottom()), pos2(rect.left() + 92.0, bas));
    p.rect_filled(portefeuilles, CornerRadius::ZERO, t.fond_panneau);
    for (i, (nom, couleur)) in [("Personnel", 1), ("Travail", 5), ("Maison", 8)]
        .iter()
        .enumerate()
    {
        let y = portefeuilles.top() + 14.0 + i as f32 * 18.0;
        if i == 1 {
            let r = Rect::from_min_max(
                pos2(portefeuilles.left() + 3.0, y - 8.0),
                pos2(portefeuilles.right() - 3.0, y + 8.0),
            );
            p.rect_filled(r, CornerRadius::same(3), t.survol);
        }
        p.rect_filled(
            Rect::from_center_size(pos2(portefeuilles.left() + 11.0, y), vec2(8.0, 11.0)),
            CornerRadius::same(1),
            palette(*couleur),
        );
        texte(p, portefeuilles.left() + 20.0, y, nom, petit(), t.texte);
    }
    p.line_segment(
        [portefeuilles.right_top(), portefeuilles.right_bottom()],
        Stroke::new(1.0_f32, t.bordure),
    );

    // Onglets de sections.
    let onglets = Rect::from_min_max(
        pos2(portefeuilles.right(), titre.bottom()),
        pos2(rect.right(), titre.bottom() + 18.0),
    );
    let actif = Rect::from_min_size(onglets.min + vec2(6.0, 3.0), vec2(58.0, 15.0));
    p.rect_filled(
        actif,
        CornerRadius {
            nw: 4,
            ne: 4,
            sw: 0,
            se: 0,
        },
        t.onglet_actif,
    );
    p.line_segment(
        [actif.left_top(), actif.right_top()],
        Stroke::new(2.0_f32, palette(5)),
    );
    texte(
        p,
        actif.left() + 6.0,
        actif.center().y,
        "Réunions",
        petit(),
        t.texte,
    );
    texte(
        p,
        actif.right() + 8.0,
        actif.center().y,
        "Clients",
        petit(),
        t.onglet_inactif_texte,
    );
    ligne_h(
        p,
        Rect::from_min_max(onglets.left_bottom(), onglets.right_bottom()),
        onglets.bottom(),
        t,
    );

    // Colonne des pages.
    let pages = Rect::from_min_max(
        pos2(onglets.left(), onglets.bottom()),
        pos2(onglets.left() + 110.0, bas),
    );
    p.rect_filled(pages, CornerRadius::ZERO, t.fond_colonne);
    for (i, (nom, date)) in [("Réunion du lundi", "Aujourd’hui"), ("Point budget", "Hier")]
        .iter()
        .enumerate()
    {
        let y = pages.top() + 12.0 + i as f32 * 28.0;
        if i == 0 {
            let r = Rect::from_min_max(
                pos2(pages.left() + 3.0, y - 8.0),
                pos2(pages.right() - 3.0, y + 20.0),
            );
            p.rect_filled(r, CornerRadius::same(3), t.selection);
        }
        texte(p, pages.left() + 8.0, y, nom, petit(), t.texte);
        texte(p, pages.left() + 8.0, y + 12.0, date, petit(), t.texte_secondaire);
    }
    p.line_segment(
        [pages.right_top(), pages.right_bottom()],
        Stroke::new(1.0_f32, t.bordure),
    );

    // Ruban puis page.
    let ruban = Rect::from_min_max(
        pos2(pages.right(), onglets.bottom()),
        pos2(rect.right(), onglets.bottom() + 18.0),
    );
    p.rect_filled(ruban, CornerRadius::ZERO, t.fond_ruban);
    texte(
        p,
        ruban.left() + 6.0,
        ruban.center().y,
        "Coller   G  I  S   Tableau  Image",
        petit(),
        t.texte,
    );
    ligne_h(
        p,
        Rect::from_min_max(ruban.left_bottom(), ruban.right_bottom()),
        ruban.bottom(),
        t,
    );
    let page = Rect::from_min_max(pos2(pages.right(), ruban.bottom()), pos2(rect.right(), bas));
    p.rect_filled(page, CornerRadius::ZERO, t.fond_edition);
    let x = page.left() + 10.0;
    texte(
        p,
        x,
        page.top() + 12.0,
        "Réunion du lundi",
        FontId::proportional(13.0),
        t.texte,
    );
    texte(
        p,
        x,
        page.top() + 27.0,
        "modifiée à 09:42 · à jour",
        petit(),
        t.texte_attenue,
    );
    let r = texte(
        p,
        x,
        page.top() + 44.0,
        "La livraison est avancée ",
        petit(),
        t.texte,
    );
    let mot = Rect::from_min_size(pos2(r.right(), r.top()), vec2(54.0, r.height()));
    p.rect_filled(mot, CornerRadius::ZERO, t.selection);
    texte(
        p,
        r.right(),
        page.top() + 44.0,
        "au 12 janvier.",
        petit(),
        t.texte,
    );
    texte(
        p,
        x,
        page.top() + 60.0,
        "Voir https://exemple.fr/planning",
        petit(),
        t.lien,
    );
    texte(p, x, page.top() + 76.0, "Livré", petit(), t.succes);
    texte(
        p,
        x + 40.0,
        page.top() + 76.0,
        "En cours",
        petit(),
        t.avertissement,
    );
    texte(p, x + 92.0, page.top() + 76.0, "À commander", petit(), t.erreur);

    barre_etat(
        p,
        rect,
        t,
        etat_h,
        "Portefeuille « Travail » · 4 sections · 27 pages · 142 mots",
    );
}

fn barre_etat(p: &Painter, rect: Rect, t: &Theme, h: f32, contenu: &str) {
    let barre = Rect::from_min_max(pos2(rect.left(), rect.bottom() - h), rect.max);
    p.rect_filled(
        barre,
        CornerRadius {
            nw: 0,
            ne: 0,
            sw: 4,
            se: 4,
        },
        t.fond_barre_etat,
    );
    ligne_h(p, rect, barre.top(), t);
    texte(
        p,
        barre.left() + 6.0,
        barre.center().y,
        contenu,
        petit(),
        t.texte_secondaire,
    );
    // Texte sur l'accent (bouton principal).
    let bouton = Rect::from_min_size(pos2(barre.right() - 52.0, barre.top() + 1.5), vec2(48.0, h - 3.0));
    p.rect_filled(bouton, CornerRadius::same(3), t.accent);
    p.text(
        bouton.center(),
        Align2::CENTER_CENTER,
        "Accent",
        petit(),
        t.accent_texte,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// FR-093 : « Synchronisé » précédé d'un disque peint, pas du caractère rond U+25CF.
    #[test]
    fn pastille_peinte_dans_l_apercu() {
        let theme = crate::theme::Prereglage::Sombre.theme(Mode::Rapide);
        let (textes, disques) = crate::icones::tests::formes(|ui| dessiner(ui, &theme, Mode::Rapide));
        assert!(textes.iter().any(|t| t == "Synchronisé"));
        assert!(disques.contains(&theme.succes));
        assert!(!textes.iter().any(|t| t.contains('\u{25CF}')));
    }
}
