//! Barre « Rechercher / Remplacer » de la zone de rédaction (FR-042) : compacte, en haut à
//! droite de la zone ; occurrences surlignées, F3 / Maj+F3, compteur « 3 / 12 », options
//! « Respecter la casse », « Ignorer les accents » (cochée par défaut), « Mot entier ».
//!
//! Le modèle (occurrences, remplacer tout avec les portions, cellules des tableaux) est dans
//! `note36_core::remplacement` ; la barre ne fait que dire ce que l'utilisateur demande.

use egui::{Align2, Context, Id, Key, Modifiers, Pos2, RichText, vec2};
use note36_core::remplacement::Options;

use crate::icones::Sens;
use crate::theme::Theme;

/// Libellés (aussi utilisés par les tests).
pub const RECHERCHER: &str = "Rechercher";
pub const REMPLACER_PAR: &str = "Remplacer par";
pub const CASSE: &str = "Respecter la casse";
pub const ACCENTS: &str = "Ignorer les accents";
pub const MOT_ENTIER: &str = "Mot entier";
pub const BOUTON_REMPLACER: &str = "Remplacer";
pub const BOUTON_TOUT: &str = "Tout remplacer";
pub const AUCUN: &str = "Aucun résultat";

/// Largeur de la barre.
const LARGEUR: f32 = 330.0;

/// État de la barre.
#[derive(Clone, Debug, Default)]
pub struct Recherche {
    pub requete: String,
    pub remplacement: String,
    pub options: Options,
    /// Ligne « Remplacer par » montrée (Ctrl+H).
    pub remplacer: bool,
    /// Le champ de recherche doit prendre le focus.
    pub focus: bool,
    /// Bilan du dernier « Tout remplacer ».
    pub bilan: Option<String>,
}

/// Ce que l'utilisateur demande depuis la barre.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Demande {
    Suivante,
    Precedente,
    Remplacer,
    ToutRemplacer,
    Fermer,
}

/// Compteur : « 3 / 12 », « – / 12 » hors d'une occurrence, « Aucun résultat » ; les
/// occurrences des tableaux (remplacées par « Tout remplacer », pas surlignées) à part.
pub fn compteur(courante: Option<usize>, nombre: usize, dans_tableaux: usize) -> String {
    let base = match (nombre, courante) {
        (0, _) if dans_tableaux == 0 => return AUCUN.to_owned(),
        (0, _) => "0".to_owned(),
        (n, Some(i)) => format!("{} / {n}", i + 1),
        (n, None) => format!("– / {n}"),
    };
    if dans_tableaux > 0 {
        format!("{base} (+{dans_tableaux} dans les tableaux)")
    } else {
        base
    }
}

/// Dessine la barre à `coin_haut_droit` (coin de la zone) et rend les demandes de l'image.
pub fn afficher(
    ctx: &Context,
    r: &mut Recherche,
    coin_haut_droit: Pos2,
    texte_compteur: &str,
    theme: &Theme,
) -> Vec<Demande> {
    let mut demandes = Vec::new();
    let id_champ = Id::new("36note-recherche-champ");
    let champ_a_focus = ctx.memory(|m| m.has_focus(id_champ));
    if champ_a_focus {
        // Entrée / Maj+Entrée : suivante / précédente, sans quitter le champ.
        ctx.input_mut(|i| {
            if i.consume_key(Modifiers::SHIFT, Key::Enter) {
                demandes.push(Demande::Precedente);
            }
            if i.consume_key(Modifiers::NONE, Key::Enter) {
                demandes.push(Demande::Suivante);
            }
        });
    }
    egui::Area::new(Id::new("36note-recherche"))
        .order(egui::Order::Foreground)
        .pivot(Align2::RIGHT_TOP)
        .fixed_pos(coin_haut_droit + vec2(-18.0, 4.0))
        .show(ctx, |ui| {
            egui::Frame::popup(ui.style())
                .fill(theme.fond_panneau)
                .inner_margin(6.0)
                .show(ui, |ui| {
                    ui.set_width(LARGEUR);
                    ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
                    ui.horizontal(|ui| {
                        let champ = ui.add(
                            egui::TextEdit::singleline(&mut r.requete)
                                .id(id_champ)
                                .hint_text(RECHERCHER)
                                .desired_width(150.0),
                        );
                        if r.focus {
                            champ.request_focus();
                            r.focus = false;
                        }
                        if champ.changed() {
                            r.bilan = None;
                        }
                        ui.label(
                            RichText::new(texte_compteur)
                                .size(12.0)
                                .color(theme.texte_secondaire),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if crate::icones::bouton_croix(ui, theme, "Fermer (Échap)").clicked() {
                                demandes.push(Demande::Fermer);
                            }
                            // Flèches peintes (FR-127) : « ▲ » et « ▼ » manquent à la police.
                            if crate::icones::bouton_fleche(ui, theme, Sens::Bas, "Suivante (F3)").clicked() {
                                demandes.push(Demande::Suivante);
                            }
                            if crate::icones::bouton_fleche(ui, theme, Sens::Haut, "Précédente (Maj+F3)")
                                .clicked()
                            {
                                demandes.push(Demande::Precedente);
                            }
                        });
                    });
                    ui.horizontal(|ui| {
                        let o = &mut r.options;
                        let avant = *o;
                        ui.checkbox(&mut o.respecter_casse, RichText::new(CASSE).size(12.0));
                        ui.checkbox(&mut o.ignorer_accents, RichText::new(ACCENTS).size(12.0));
                        ui.checkbox(&mut o.mot_entier, RichText::new(MOT_ENTIER).size(12.0));
                        if *o != avant {
                            r.bilan = None;
                        }
                    });
                    if r.remplacer {
                        ui.horizontal(|ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut r.remplacement)
                                    .id(Id::new("36note-recherche-remplacement"))
                                    .hint_text(REMPLACER_PAR)
                                    .desired_width(150.0),
                            );
                            if ui.button(BOUTON_REMPLACER).clicked() {
                                demandes.push(Demande::Remplacer);
                            }
                            if ui
                                .button(BOUTON_TOUT)
                                .on_hover_text("Une seule étape d’annulation")
                                .clicked()
                            {
                                demandes.push(Demande::ToutRemplacer);
                            }
                        });
                    }
                    if let Some(bilan) = &r.bilan {
                        ui.label(RichText::new(bilan).size(12.0).color(theme.texte_secondaire));
                    }
                });
        });
    demandes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texte_du_compteur() {
        assert_eq!(compteur(Some(2), 12, 0), "3 / 12");
        assert_eq!(compteur(None, 12, 0), "– / 12");
        assert_eq!(compteur(None, 0, 0), AUCUN);
        assert_eq!(compteur(None, 0, 2), "0 (+2 dans les tableaux)");
        assert_eq!(compteur(Some(0), 1, 3), "1 / 1 (+3 dans les tableaux)");
    }

    /// Formes aplaties d'une image de la barre, après `evenements`.
    fn image(
        ctx: &Context,
        r: &mut Recherche,
        evenements: Vec<egui::Event>,
    ) -> (Vec<egui::Shape>, Vec<Demande>) {
        let theme = crate::theme::Prereglage::Sombre.theme(crate::mode::Mode::Complete);
        let entree = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, vec2(800.0, 400.0))),
            events: evenements,
            ..Default::default()
        };
        let mut demandes = Vec::new();
        let sortie = ctx.run(entree, |ctx| {
            demandes = afficher(ctx, r, egui::pos2(800.0, 0.0), "1 / 3", &theme);
        });
        let mut formes = Vec::new();
        let mut pile: Vec<egui::Shape> = sortie.shapes.into_iter().map(|c| c.shape).collect();
        while let Some(f) = pile.pop() {
            match f {
                egui::Shape::Vec(v) => pile.extend(v),
                f => formes.push(f),
            }
        }
        (formes, demandes)
    }

    /// FR-127 : « Précédente » et « Suivante » sont des flèches peintes (« ▲ » et « ▼ »
    /// manquent à la police et s'affichaient en carrés) ; un clic sur la flèche du bas demande
    /// l'occurrence suivante, sur celle du haut la précédente.
    #[test]
    fn fleches_peintes_precedente_suivante() {
        let ctx = Context::default();
        let mut r = Recherche::default();
        let _ = image(&ctx, &mut r, Vec::new());
        let (formes, _) = image(&ctx, &mut r, Vec::new());
        for f in &formes {
            if let egui::Shape::Text(t) = f {
                let texte = t.galley.text();
                assert!(
                    !texte.contains(['\u{25B2}', '\u{25BC}']),
                    "glyphe écrit : {texte}"
                );
            }
        }
        let fleches = crate::icones::tests::fleches(&formes);
        assert_eq!(fleches.len(), 2, "deux flèches");
        let centre = |p: &[Pos2]| egui::pos2(p[2].x, (p[0].y + p[2].y) / 2.0);
        for (points, demande) in fleches.iter().map(|(p, _)| {
            let demande = if p[2].y > p[0].y {
                Demande::Suivante
            } else {
                Demande::Precedente
            };
            (p.clone(), demande)
        }) {
            let c = centre(&points);
            let bouton = |appui| egui::Event::PointerButton {
                pos: c,
                button: egui::PointerButton::Primary,
                pressed: appui,
                modifiers: Modifiers::NONE,
            };
            let _ = image(&ctx, &mut r, vec![egui::Event::PointerMoved(c)]);
            let _ = image(&ctx, &mut r, vec![bouton(true)]);
            let (_, demandes) = image(&ctx, &mut r, vec![bouton(false)]);
            assert_eq!(demandes, [demande]);
        }
    }
}
