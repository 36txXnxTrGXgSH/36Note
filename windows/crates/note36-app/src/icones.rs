//! Icônes dessinées au pinceau (aucune image embarquée) : sélecteur de mode et boutons de
//! fenêtre. Tailles en points, centrées dans le rectangle donné.

use egui::epaint::PathShape;
use egui::{Color32, CornerRadius, Painter, Pos2, Rect, Stroke, StrokeKind, Vec2, pos2, vec2};

/// Épaisseur des traits des glyphes de fenêtre (comme les boutons de Windows 11).
const TRAIT: f32 = 1.0;

/// Diamètre d'une pastille d'état, en points.
pub const PASTILLE: f32 = 8.0;

/// Pastille d'état (synchronisation…) : un disque peint, centré en `centre` (FR-093). Le
/// caractère « ● » n'existe pas dans toutes les polices et s'affichait en carré.
pub fn peindre_pastille(peintre: &Painter, centre: Pos2, couleur: Color32) {
    peintre.circle_filled(centre, PASTILLE / 2.0, couleur);
}

/// Pastille placée dans la mise en page, à la hauteur d'une ligne de texte.
pub fn pastille(ui: &mut egui::Ui, couleur: Color32) -> egui::Response {
    let hauteur = ui.text_style_height(&egui::TextStyle::Body);
    let (rect, reponse) = ui.allocate_exact_size(vec2(PASTILLE, hauteur), egui::Sense::hover());
    peindre_pastille(ui.painter(), rect.center(), couleur);
    reponse
}

/// Pastille suivie d'un texte, cliquable comme un tout.
pub fn pastille_et_texte(ui: &mut egui::Ui, couleur: Color32, texte: egui::RichText) -> egui::Response {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        pastille(ui, couleur);
        ui.add(egui::Label::new(texte).selectable(false));
    })
    .response
    .interact(egui::Sense::click())
}

/// Cahier (vue complète « portefeuilles ») : couverture, dos et deux anneaux.
pub fn cahier(peintre: &Painter, rect: Rect, couleur: Color32) {
    let c = rect.center();
    let couverture = Rect::from_center_size(c, vec2(11.0, 14.0));
    let trait_ = Stroke::new(1.3_f32, couleur);
    peintre.rect_stroke(couverture, CornerRadius::same(2), trait_, StrokeKind::Inside);
    let x_dos = couverture.left() + 3.5;
    peintre.line_segment(
        [pos2(x_dos, couverture.top()), pos2(x_dos, couverture.bottom())],
        trait_,
    );
    for dy in [-3.0, 3.0] {
        let y = c.y + dy;
        peintre.line_segment([pos2(couverture.left() - 1.5, y), pos2(x_dos, y)], trait_);
    }
}

/// Éclair (notes rapides).
pub fn eclair(peintre: &Painter, rect: Rect, couleur: Color32) {
    let c = rect.center();
    let points: [Pos2; 6] = [
        vec2(1.5, -7.5),
        vec2(-4.5, 1.0),
        vec2(-0.5, 1.0),
        vec2(-1.5, 7.5),
        vec2(4.5, -1.0),
        vec2(0.5, -1.0),
    ]
    .map(|v| c + v);
    // Le contour n'est pas convexe : on le remplit en deux quadrilatères convexes, puis on trace
    // le contour pour lisser la jointure.
    let [a, b, c2, d, e, f] = points;
    peintre.add(PathShape::convex_polygon(
        vec![a, b, c2, f],
        couleur,
        Stroke::NONE,
    ));
    peintre.add(PathShape::convex_polygon(
        vec![f, c2, d, e],
        couleur,
        Stroke::NONE,
    ));
    peintre.add(PathShape::closed_line(
        points.to_vec(),
        Stroke::new(0.8_f32, couleur),
    ));
}

/// Réduire : un trait horizontal.
pub fn reduire(peintre: &Painter, rect: Rect, couleur: Color32) {
    let c = rect.center();
    peintre.line_segment(
        [c + vec2(-5.0, 0.0), c + vec2(5.0, 0.0)],
        Stroke::new(TRAIT, couleur),
    );
}

/// Agrandir : un carré.
pub fn agrandir(peintre: &Painter, rect: Rect, couleur: Color32) {
    let carre = Rect::from_center_size(rect.center(), Vec2::splat(10.0));
    peintre.rect_stroke(
        carre,
        CornerRadius::same(1),
        Stroke::new(TRAIT, couleur),
        StrokeKind::Inside,
    );
}

/// Restaurer : deux carrés décalés.
pub fn restaurer(peintre: &Painter, rect: Rect, couleur: Color32) {
    let c = rect.center();
    let trait_ = Stroke::new(TRAIT, couleur);
    let devant = Rect::from_center_size(c + vec2(-1.0, 1.0), Vec2::splat(8.0));
    peintre.rect_stroke(devant, CornerRadius::same(1), trait_, StrokeKind::Inside);
    // Carré de derrière : seulement ses bords haut et droit, visibles au-dessus du premier.
    let haut = devant.top() - 2.0;
    let droite = devant.right() + 2.0;
    peintre.line_segment([pos2(devant.left() + 2.0, haut), pos2(droite, haut)], trait_);
    peintre.line_segment([pos2(droite, haut), pos2(droite, devant.bottom() - 2.0)], trait_);
}

/// Fermer : une croix.
pub fn fermer(peintre: &Painter, rect: Rect, couleur: Color32) {
    let c = rect.center();
    let trait_ = Stroke::new(TRAIT, couleur);
    peintre.line_segment([c + vec2(-5.0, -5.0), c + vec2(5.0, 5.0)], trait_);
    peintre.line_segment([c + vec2(-5.0, 5.0), c + vec2(5.0, -5.0)], trait_);
}

/// Côté d'un bouton de fermeture ([`bouton_croix`]), en points.
pub const COTE_CROIX: f32 = 16.0;

/// Demi-longueur d'une branche de la croix de fermeture, en points.
const BRANCHE_CROIX: f32 = 3.5;

/// Croix de fermeture peinte (FR-125) : deux traits diagonaux, jamais un glyphe. Le caractère
/// « ✕ » manque aux polices de l'interface (Ubuntu-Light et les émojis d'egui) et s'affichait
/// en carré. Le centre est posé au milieu d'un pixel physique et le trait fait un nombre entier
/// de pixels (au moins 1) : la croix reste nette à 100, 150 et 200 %.
pub fn croix(peintre: &Painter, centre: Pos2, couleur: Color32) {
    let ppp = peintre.pixels_per_point();
    let c = egui::emath::GuiRounding::round_to_pixel_center(centre, ppp);
    let epaisseur = (1.3 * ppp).round().max(1.0) / ppp;
    let trait_ = Stroke::new(epaisseur, couleur);
    let b = BRANCHE_CROIX;
    peintre.line_segment([c + vec2(-b, -b), c + vec2(b, b)], trait_);
    peintre.line_segment([c + vec2(-b, b), c + vec2(b, -b)], trait_);
}

/// Bouton de fermeture déjà placé dans `rect` : fond de survol, puis la croix (couleur
/// secondaire, couleur du texte au survol).
pub fn peindre_bouton_croix(peintre: &Painter, rect: Rect, survole: bool, theme: &crate::theme::Theme) {
    let couleur = if survole {
        peintre.rect_filled(rect, CornerRadius::same(3), theme.survol);
        theme.texte
    } else {
        theme.texte_secondaire
    };
    croix(peintre, rect.center(), couleur);
}

/// Bouton de fermeture placé dans la mise en page : un carré de [`COTE_CROIX`] points,
/// cliquable, avec son infobulle. Même dessin que la croix des onglets rapides.
pub fn bouton_croix(ui: &mut egui::Ui, theme: &crate::theme::Theme, infobulle: &str) -> egui::Response {
    let (rect, reponse) = ui.allocate_exact_size(Vec2::splat(COTE_CROIX), egui::Sense::click());
    peindre_bouton_croix(ui.painter(), rect, reponse.hovered(), theme);
    reponse.on_hover_text(infobulle)
}

/// Sens d'une flèche peinte ([`fleche`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sens {
    Haut,
    Bas,
}

/// Demi-largeur de la base d'une flèche peinte, en points.
const DEMI_BASE_FLECHE: f32 = 4.0;
/// Demi-hauteur d'une flèche peinte, en points.
const DEMI_HAUTEUR_FLECHE: f32 = 2.5;

/// Flèche pleine peinte (FR-127) : un triangle, jamais un glyphe. Les caractères « ▲ », « ▼ »
/// et « ▾ » manquent aux polices de l'interface (Ubuntu-Light et les émojis d'egui) et
/// s'affichaient en carrés. Le centre est posé au milieu d'un pixel physique et la base sur une
/// ordonnée de pixel entière : la flèche reste nette à 100, 150 et 200 %.
pub fn fleche(peintre: &Painter, centre: Pos2, sens: Sens, couleur: Color32) {
    let ppp = peintre.pixels_per_point();
    let c = egui::emath::GuiRounding::round_to_pixel_center(centre, ppp);
    let vers = match sens {
        Sens::Haut => -1.0,
        Sens::Bas => 1.0,
    };
    let base = ((c.y - vers * DEMI_HAUTEUR_FLECHE) * ppp).round() / ppp;
    let pointe = ((c.y + vers * DEMI_HAUTEUR_FLECHE) * ppp).round() / ppp;
    let points = vec![
        pos2(c.x - DEMI_BASE_FLECHE, base),
        pos2(c.x + DEMI_BASE_FLECHE, base),
        pos2(c.x, pointe),
    ];
    peintre.add(PathShape::convex_polygon(points, couleur, Stroke::NONE));
}

/// Bouton à flèche déjà placé dans `rect` : fond de survol, puis la flèche (couleur
/// secondaire, couleur du texte au survol), comme [`peindre_bouton_croix`].
pub fn peindre_bouton_fleche(
    peintre: &Painter,
    rect: Rect,
    sens: Sens,
    survole: bool,
    theme: &crate::theme::Theme,
) {
    let couleur = if survole {
        peintre.rect_filled(rect, CornerRadius::same(3), theme.survol);
        theme.texte
    } else {
        theme.texte_secondaire
    };
    fleche(peintre, rect.center(), sens, couleur);
}

/// Bouton à flèche placé dans la mise en page : un carré de [`COTE_CROIX`] points, cliquable,
/// avec son infobulle (Précédente / Suivante de la barre de recherche).
pub fn bouton_fleche(
    ui: &mut egui::Ui,
    theme: &crate::theme::Theme,
    sens: Sens,
    infobulle: &str,
) -> egui::Response {
    let (rect, reponse) = ui.allocate_exact_size(Vec2::splat(COTE_CROIX), egui::Sense::click());
    peindre_bouton_fleche(ui.painter(), rect, sens, reponse.hovered(), theme);
    reponse.on_hover_text(infobulle)
}

/// Engrenage (Paramètres) : couronne de huit dents et moyeu.
pub fn engrenage(peintre: &Painter, rect: Rect, couleur: Color32) {
    let c = rect.center();
    let trait_ = Stroke::new(1.3_f32, couleur);
    peintre.circle_stroke(c, 4.0, trait_);
    peintre.circle_stroke(c, 1.6, trait_);
    for i in 0..8 {
        let angle = i as f32 * std::f32::consts::FRAC_PI_4;
        let direction = vec2(angle.cos(), angle.sin());
        peintre.line_segment(
            [c + direction * 4.0, c + direction * 6.5],
            Stroke::new(2.0_f32, couleur),
        );
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Textes et disques peints d'une image.
    pub(crate) fn formes(dessin: impl FnMut(&mut egui::Ui)) -> (Vec<String>, Vec<Color32>) {
        let ctx = egui::Context::default();
        let mut dessin = dessin;
        let sortie = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| dessin(ui));
        });
        let mut textes = Vec::new();
        let mut disques = Vec::new();
        for forme in &sortie.shapes {
            match &forme.shape {
                egui::Shape::Text(t) => textes.push(t.galley.text().to_owned()),
                egui::Shape::Circle(c) => disques.push(c.fill),
                _ => {}
            }
        }
        (textes, disques)
    }

    /// FR-093 : les pastilles d'état sont des disques peints, jamais le caractère « ● ».
    #[test]
    fn pastilles_peintes_sans_glyphe() {
        let vert = crate::theme::Prereglage::Sombre
            .theme(crate::mode::Mode::Rapide)
            .succes;
        let (textes, disques) = formes(|ui| {
            let r = pastille_et_texte(ui, vert, egui::RichText::new("Téléphone"));
            assert!(r.sense.senses_click(), "cliquable comme un tout");
        });
        assert_eq!(textes, ["Téléphone"]);
        assert_eq!(disques, [vert]);
    }

    /// Centres des croix peintes ([`croix`]) parmi des formes aplaties : deux segments de même
    /// milieu, l'un descendant, l'autre montant.
    pub(crate) fn centres_des_croix(formes: &[egui::Shape]) -> Vec<Pos2> {
        let segments: Vec<[Pos2; 2]> = formes
            .iter()
            .filter_map(|f| match f {
                egui::Shape::LineSegment { points, .. } => Some(*points),
                _ => None,
            })
            .collect();
        let milieu = |s: &[Pos2; 2]| pos2((s[0].x + s[1].x) / 2.0, (s[0].y + s[1].y) / 2.0);
        let pente = |s: &[Pos2; 2]| (s[1].y - s[0].y) * (s[1].x - s[0].x);
        let mut centres = Vec::new();
        for (i, a) in segments.iter().enumerate() {
            for b in &segments[i + 1..] {
                if milieu(a).distance(milieu(b)) < 0.01 && pente(a) * pente(b) < 0.0 {
                    centres.push(milieu(a));
                }
            }
        }
        centres
    }

    /// Formes aplaties d'une image egui, à `ppp` pixels par point.
    fn formes_a(ppp: f32, dessin: impl FnOnce(&mut egui::Ui)) -> Vec<egui::Shape> {
        let ctx = egui::Context::default();
        ctx.set_pixels_per_point(ppp);
        let entree = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(300.0, 200.0))),
            ..Default::default()
        };
        // Première image : l'échelle demandée prend effet.
        let _ = ctx.run(entree.clone(), |_| {});
        let mut dessin = Some(dessin);
        let sortie = ctx.run(entree, |ctx| {
            if let Some(dessin) = dessin.take() {
                egui::CentralPanel::default().show(ctx, dessin);
            }
        });
        let mut formes = Vec::new();
        let mut pile: Vec<egui::Shape> = sortie.shapes.into_iter().map(|c| c.shape).collect();
        while let Some(f) = pile.pop() {
            match f {
                egui::Shape::Vec(v) => pile.extend(v),
                f => formes.push(f),
            }
        }
        formes
    }

    /// FR-125 : le glyphe « ✕ » manque aux polices de l'interface (il s'affichait en carré) ;
    /// la croix de fermeture est donc peinte, jamais écrite.
    #[test]
    fn le_glyphe_croix_manque_a_la_police() {
        let ctx = egui::Context::default();
        let _ = ctx.run(egui::RawInput::default(), |_| {});
        let present = ctx.fonts(|f| f.has_glyph(&egui::FontId::proportional(12.0), '\u{2715}'));
        assert!(
            !present,
            "si la police l’a désormais, la croix peinte reste juste"
        );
    }

    /// FR-125 : la croix est deux traits peints, nets (centre au milieu d'un pixel physique,
    /// épaisseur d'un nombre entier de pixels) à 100, 150 et 200 % ; couleur secondaire au
    /// repos, couleur du texte et fond de survol quand la souris est dessus.
    #[test]
    fn croix_peinte_nette_a_chaque_echelle() {
        let theme = crate::theme::Prereglage::Sombre.theme(crate::mode::Mode::Rapide);
        for ppp in [1.0_f32, 1.5, 2.0] {
            for survole in [false, true] {
                let rect = Rect::from_min_size(pos2(40.3, 20.7), Vec2::splat(COTE_CROIX));
                let formes = formes_a(ppp, |ui| {
                    peindre_bouton_croix(ui.painter(), rect, survole, &theme)
                });
                let centres = centres_des_croix(&formes);
                assert_eq!(centres.len(), 1, "{ppp}, une croix");
                let c = centres[0];
                for v in [c.x, c.y] {
                    let pixels = v * ppp;
                    assert!((pixels - pixels.floor() - 0.5).abs() < 1e-3, "{ppp}, centre {v}");
                }
                let traits = formes.iter().filter_map(|f| match f {
                    egui::Shape::LineSegment { stroke, .. } => Some(*stroke),
                    _ => None,
                });
                let attendu = if survole {
                    theme.texte
                } else {
                    theme.texte_secondaire
                };
                for s in traits {
                    assert_eq!(s.color, attendu);
                    let pixels = s.width * ppp;
                    assert!(pixels >= 1.0 && (pixels - pixels.round()).abs() < 1e-3, "{ppp}");
                }
                let fond = formes
                    .iter()
                    .any(|f| matches!(f, egui::Shape::Rect(r) if r.fill == theme.survol));
                assert_eq!(fond, survole, "{ppp}, fond de survol");
            }
        }
    }

    /// Triangles peints ([`fleche`]) parmi des formes aplaties : (sommets, couleur).
    pub(crate) fn fleches(formes: &[egui::Shape]) -> Vec<(Vec<Pos2>, Color32)> {
        formes
            .iter()
            .filter_map(|f| match f {
                egui::Shape::Path(p) if p.points.len() == 3 && p.closed => Some((p.points.clone(), p.fill)),
                _ => None,
            })
            .collect()
    }

    /// FR-127 : la flèche est un triangle peint, pointe en haut ou en bas, net (centre au milieu
    /// d'un pixel physique, base et pointe sur des bords de pixels) à 100, 150 et 200 % ; couleur
    /// secondaire au repos, couleur du texte et fond de survol quand la souris est dessus.
    #[test]
    fn fleche_peinte_nette_a_chaque_echelle() {
        let theme = crate::theme::Prereglage::Sombre.theme(crate::mode::Mode::Rapide);
        for ppp in [1.0_f32, 1.5, 2.0] {
            for sens in [Sens::Haut, Sens::Bas] {
                for survole in [false, true] {
                    let rect = Rect::from_min_size(pos2(40.3, 20.7), Vec2::splat(COTE_CROIX));
                    let formes = formes_a(ppp, |ui| {
                        peindre_bouton_fleche(ui.painter(), rect, sens, survole, &theme)
                    });
                    let f = fleches(&formes);
                    assert_eq!(f.len(), 1, "{ppp}, une flèche");
                    let (points, couleur) = &f[0];
                    let attendu = if survole {
                        theme.texte
                    } else {
                        theme.texte_secondaire
                    };
                    assert_eq!(*couleur, attendu);
                    let (base, pointe) = (points[0].y, points[2].y);
                    assert_eq!(points[0].y, points[1].y, "base horizontale");
                    match sens {
                        Sens::Haut => assert!(pointe < base, "{ppp}, pointe en haut"),
                        Sens::Bas => assert!(pointe > base, "{ppp}, pointe en bas"),
                    }
                    for y in [base, pointe] {
                        let pixels = y * ppp;
                        assert!((pixels - pixels.round()).abs() < 1e-3, "{ppp}, bord {y}");
                    }
                    let pixels = points[2].x * ppp;
                    assert!((pixels - pixels.floor() - 0.5).abs() < 1e-3, "{ppp}, centre");
                    assert!(rect.contains(points[0]) && rect.contains(points[1]) && rect.contains(points[2]));
                    let fond = formes
                        .iter()
                        .any(|f| matches!(f, egui::Shape::Rect(r) if r.fill == theme.survol));
                    assert_eq!(fond, survole, "{ppp}, fond de survol");
                }
            }
        }
    }

    /// FR-125 : plus aucun « ✕ » écrit dans l'application ; partout la croix peinte.
    #[test]
    fn aucune_croix_ecrite_dans_l_application() {
        for (nom, source) in [
            ("onglets/barre.rs", include_str!("onglets/barre.rs")),
            ("redaction/mod.rs", include_str!("redaction/mod.rs")),
            ("redaction/recherche.rs", include_str!("redaction/recherche.rs")),
            ("vue_complete/edition.rs", include_str!("vue_complete/edition.rs")),
        ] {
            assert!(!source.contains('\u{2715}'), "{nom}");
            assert!(source.contains("icones::"), "{nom}, croix peinte");
        }
    }

    #[test]
    fn aucun_glyphe_de_pastille_dans_les_ecrans_de_synchro() {
        for source in [
            include_str!("synchro/sources.rs"),
            include_str!("synchro/mod.rs"),
            include_str!("reglage_couleurs/apercu.rs"),
            include_str!("barre_etat.rs"),
        ] {
            assert!(!source.contains('\u{25CF}'));
        }
    }
}
