//! Barre de titre dessinée par l'application (fenêtre sans cadre système, D-014).
//!
//! De gauche à droite : sélecteur de mode à deux icônes (cahier, éclair), zone centrale réservée
//! (onglets en mode rapide — FR-030, fil d'Ariane en vue complète — FR-053), puis Réduire,
//! Agrandir / Restaurer et Fermer. Le fond de la barre se glisse pour déplacer la fenêtre
//! (`ViewportCommand::StartDrag`, glisser natif de Windows qui garde l'aimantation) ; un
//! double-clic l'agrandit ou la restaure.

use egui::{
    Color32, CornerRadius, Frame, Id, PointerButton, Rect, Sense, Ui, UiBuilder, Vec2, ViewportCommand, pos2,
    vec2,
};

use crate::icones;
use crate::mode::Mode;
use crate::theme::{self, Theme};

/// Mesures de la barre pour un mode (points), d'après la maquette.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dimensions {
    /// Hauteur de la barre.
    pub hauteur: f32,
    /// Taille d'un bouton de fenêtre (Réduire, Agrandir, Fermer).
    pub bouton: Vec2,
    /// Taille d'un bouton du sélecteur de mode.
    pub selecteur: Vec2,
}

/// Mesures de la barre de titre selon le mode.
pub fn dimensions(mode: Mode) -> Dimensions {
    match mode {
        Mode::Rapide => Dimensions {
            hauteur: 32.0,
            bouton: vec2(40.0, 32.0),
            selecteur: vec2(30.0, 24.0),
        },
        Mode::Complete => Dimensions {
            hauteur: 40.0,
            bouton: vec2(46.0, 40.0),
            selecteur: vec2(34.0, 30.0),
        },
    }
}

/// Zone des trois boutons de fenêtre (en haut à droite de `ecran`), où la bande de
/// redimensionnement s'efface.
pub fn zone_boutons(mode: Mode, ecran: Rect) -> Rect {
    let d = dimensions(mode);
    Rect::from_min_max(
        pos2(ecran.right() - 3.0 * d.bouton.x, ecran.top()),
        pos2(ecran.right(), ecran.top() + d.bouton.y),
    )
}

/// Ce que l'utilisateur a demandé à la barre pendant cette image.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// Afficher ce mode (sélecteur).
    Basculer(Mode),
    /// Réduire la fenêtre.
    Reduire,
    /// Agrandir si elle est restaurée, restaurer si elle est agrandie (bouton ou double-clic).
    AgrandirRestaurer,
    /// Fermer la fenêtre.
    Fermer,
    /// Commencer à déplacer la fenêtre (glisser la barre).
    Deplacer,
}

impl Action {
    /// Commande de fenêtre correspondante (`None` pour une bascule, traitée par l'état).
    pub fn commande(self, agrandie: bool) -> Option<ViewportCommand> {
        match self {
            Action::Basculer(_) => None,
            Action::Reduire => Some(ViewportCommand::Minimized(true)),
            Action::AgrandirRestaurer => Some(ViewportCommand::Maximized(!agrandie)),
            Action::Fermer => Some(ViewportCommand::Close),
            Action::Deplacer => Some(ViewportCommand::StartDrag),
        }
    }
}

/// Infobulle du bouton du milieu, selon l'état de la fenêtre.
pub fn infobulle_agrandir(agrandie: bool) -> &'static str {
    if agrandie { "Restaurer" } else { "Agrandir" }
}

/// Infobulle d'un bouton du sélecteur de mode.
pub fn infobulle_mode(mode: Mode) -> &'static str {
    match mode {
        Mode::Complete => "Vue complète (portefeuilles)",
        Mode::Rapide => "Notes rapides",
    }
}

#[derive(Clone, Copy)]
enum Glyphe {
    Reduire,
    Agrandir,
    Restaurer,
    Fermer,
}

/// Dessine la barre de titre en haut de la fenêtre, aux couleurs de `theme` (celui de
/// l'interface affichée), et renvoie les actions demandées. `zone_centrale` remplit l'espace
/// réservé entre le sélecteur et les boutons.
pub fn afficher(
    ctx: &egui::Context,
    mode: Mode,
    agrandie: bool,
    theme: &Theme,
    zone_centrale: impl FnOnce(&mut Ui),
) -> Vec<Action> {
    let d = dimensions(mode);
    let mut actions = Vec::new();
    egui::TopBottomPanel::top("barre_titre")
        .exact_height(d.hauteur)
        .show_separator_line(false)
        .frame(Frame::NONE.fill(theme.fond_barre_titre))
        .show(ctx, |ui| {
            let barre = ui.max_rect();
            // Le fond d'abord : les boutons, ajoutés ensuite, passent devant lui.
            let fond = ui.interact(barre, Id::new("barre_titre_fond"), Sense::click_and_drag());
            if fond.double_clicked() {
                actions.push(Action::AgrandirRestaurer);
            } else if fond.drag_started_by(PointerButton::Primary) {
                actions.push(Action::Deplacer);
            }

            // Sélecteur de mode, à gauche.
            let marge = (d.hauteur - d.selecteur.y) / 2.0;
            let mut x = barre.left() + marge + 2.0;
            for m in Mode::TOUS {
                let rect = Rect::from_min_size(pos2(x, barre.top() + marge), d.selecteur);
                if bouton_mode(ui, rect, m, m == mode, theme) {
                    actions.push(Action::Basculer(m));
                }
                x += d.selecteur.x + 2.0;
            }

            // Boutons de fenêtre, à droite.
            let mut droite = barre.right();
            let boutons = [
                (Glyphe::Fermer, "Fermer", Action::Fermer),
                (
                    if agrandie {
                        Glyphe::Restaurer
                    } else {
                        Glyphe::Agrandir
                    },
                    infobulle_agrandir(agrandie),
                    Action::AgrandirRestaurer,
                ),
                (Glyphe::Reduire, "Réduire", Action::Reduire),
            ];
            for (glyphe, infobulle, action) in boutons {
                let rect = Rect::from_min_size(pos2(droite - d.bouton.x, barre.top()), d.bouton);
                if bouton_fenetre(ui, rect, glyphe, infobulle, theme) {
                    actions.push(action);
                }
                droite -= d.bouton.x;
            }

            // Zone centrale réservée (vide pour l'instant) ; ses widgets passent devant le fond.
            let centre = Rect::from_min_max(pos2(x + 6.0, barre.top()), pos2(droite - 6.0, barre.bottom()));
            if centre.width() > 0.0 {
                ui.scope_builder(UiBuilder::new().max_rect(centre), zone_centrale);
            }
        });
    actions
}

fn bouton_mode(ui: &mut Ui, rect: Rect, mode: Mode, actif: bool, theme: &Theme) -> bool {
    let reponse = ui
        .interact(rect, Id::new(("barre_titre_mode", mode.cle())), Sense::click())
        .on_hover_text(infobulle_mode(mode));
    let peintre = ui.painter();
    // Le thème est celui de l'interface affichée : son accent marque le mode actif.
    let (fond, couleur) = if actif {
        (theme.accent.gamma_multiply(0.22), theme.accent)
    } else if reponse.hovered() {
        (theme.survol, theme.texte)
    } else {
        (Color32::TRANSPARENT, theme.texte_secondaire)
    };
    peintre.rect_filled(rect, CornerRadius::same(5), fond);
    match mode {
        Mode::Complete => icones::cahier(peintre, rect, couleur),
        Mode::Rapide => icones::eclair(peintre, rect, couleur),
    }
    reponse.clicked() && !actif
}

fn bouton_fenetre(ui: &mut Ui, rect: Rect, glyphe: Glyphe, infobulle: &str, theme: &Theme) -> bool {
    let id = Id::new(("barre_titre_bouton", infobulle));
    let reponse = ui.interact(rect, id, Sense::click()).on_hover_text(infobulle);
    let fermer = matches!(glyphe, Glyphe::Fermer);
    let enfonce = reponse.is_pointer_button_down_on();
    let (fond, couleur) = match (reponse.hovered(), fermer) {
        (true, true) => (
            if enfonce {
                theme::FERMER_SURVOL.gamma_multiply(0.8)
            } else {
                theme::FERMER_SURVOL
            },
            theme::FERMER_SURVOL_TEXTE,
        ),
        (true, false) => (if enfonce { theme.selection } else { theme.survol }, theme.texte),
        (false, _) => (Color32::TRANSPARENT, theme.texte_secondaire),
    };
    let peintre = ui.painter();
    peintre.rect_filled(rect, CornerRadius::ZERO, fond);
    match glyphe {
        Glyphe::Reduire => icones::reduire(peintre, rect, couleur),
        Glyphe::Agrandir => icones::agrandir(peintre, rect, couleur),
        Glyphe::Restaurer => icones::restaurer(peintre, rect, couleur),
        Glyphe::Fermer => icones::fermer(peintre, rect, couleur),
    }
    reponse.clicked()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn theme_de_test(mode: Mode) -> Theme {
        theme::Prereglage::Sombre.theme(mode)
    }

    #[test]
    fn mesures_de_la_maquette() {
        let rapide = dimensions(Mode::Rapide);
        assert_eq!(rapide.hauteur, 32.0);
        assert_eq!(rapide.bouton, vec2(40.0, 32.0));
        let complete = dimensions(Mode::Complete);
        assert_eq!(complete.hauteur, 40.0);
        assert_eq!(complete.bouton, vec2(46.0, 40.0));
        for mode in Mode::TOUS {
            let d = dimensions(mode);
            assert!(d.selecteur.y < d.hauteur);
            assert_eq!(d.bouton.y, d.hauteur);
        }
    }

    #[test]
    fn infobulles() {
        assert_eq!(infobulle_agrandir(false), "Agrandir");
        assert_eq!(infobulle_agrandir(true), "Restaurer");
        assert_eq!(infobulle_mode(Mode::Complete), "Vue complète (portefeuilles)");
        assert_eq!(infobulle_mode(Mode::Rapide), "Notes rapides");
    }

    #[test]
    fn commandes_de_fenetre() {
        assert_eq!(
            Action::Reduire.commande(false),
            Some(ViewportCommand::Minimized(true))
        );
        assert_eq!(
            Action::AgrandirRestaurer.commande(false),
            Some(ViewportCommand::Maximized(true))
        );
        assert_eq!(
            Action::AgrandirRestaurer.commande(true),
            Some(ViewportCommand::Maximized(false))
        );
        assert_eq!(Action::Fermer.commande(false), Some(ViewportCommand::Close));
        assert_eq!(Action::Deplacer.commande(false), Some(ViewportCommand::StartDrag));
        assert_eq!(Action::Basculer(Mode::Rapide).commande(false), None);
    }

    /// Dessine la barre dans un contexte egui sans fenêtre et vérifie qu'un clic sur l'éclair
    /// demande la bascule, et qu'un clic sur Fermer ferme.
    #[test]
    fn clics_simules() {
        let ctx = egui::Context::default();
        let ecran = Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 600.0));
        let image = |evenements: Vec<egui::Event>| {
            let entree = egui::RawInput {
                screen_rect: Some(ecran),
                events: evenements,
                ..Default::default()
            };
            let mut actions = Vec::new();
            let _ = ctx.run(entree, |ctx| {
                actions = afficher(ctx, Mode::Complete, false, &theme_de_test(Mode::Complete), |_| {})
            });
            actions
        };
        let clic = |p: egui::Pos2| {
            vec![
                egui::Event::PointerMoved(p),
                egui::Event::PointerButton {
                    pos: p,
                    button: PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
                egui::Event::PointerButton {
                    pos: p,
                    button: PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                },
            ]
        };
        let d = dimensions(Mode::Complete);
        image(vec![]);
        // Second bouton du sélecteur : l'éclair.
        let marge = (d.hauteur - d.selecteur.y) / 2.0;
        let eclair = pos2(
            marge + 2.0 + d.selecteur.x + 2.0 + d.selecteur.x / 2.0,
            d.hauteur / 2.0,
        );
        assert_eq!(image(clic(eclair)), vec![Action::Basculer(Mode::Rapide)]);
        image(vec![]);
        // Le cahier, déjà actif, ne demande rien.
        let cahier = pos2(marge + 2.0 + d.selecteur.x / 2.0, d.hauteur / 2.0);
        assert!(image(clic(cahier)).is_empty());
        image(vec![]);
        let fermer = pos2(800.0 - d.bouton.x / 2.0, d.hauteur / 2.0);
        assert_eq!(image(clic(fermer)), vec![Action::Fermer]);
        image(vec![]);
        let reduire = pos2(800.0 - 2.5 * d.bouton.x, d.hauteur / 2.0);
        assert_eq!(image(clic(reduire)), vec![Action::Reduire]);
    }

    /// Gestes sur le fond de la barre (ajouté par Review) : un double-clic demande d'agrandir,
    /// un glisser demande le déplacement natif ; le bouton du milieu agrandit aussi.
    #[test]
    fn double_clic_et_glisser_sur_le_fond() {
        let ctx = egui::Context::default();
        let ecran = Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 600.0));
        let mut temps = 0.0;
        let mut image = |evenements: Vec<egui::Event>| {
            temps += 0.05;
            let entree = egui::RawInput {
                screen_rect: Some(ecran),
                time: Some(temps),
                events: evenements,
                ..Default::default()
            };
            let mut actions = Vec::new();
            let _ = ctx.run(entree, |ctx| {
                actions = afficher(ctx, Mode::Rapide, false, &theme_de_test(Mode::Rapide), |_| {})
            });
            actions
        };
        let bouton = |p: egui::Pos2, pressed: bool| egui::Event::PointerButton {
            pos: p,
            button: PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let d = dimensions(Mode::Rapide);
        let fond = pos2(400.0, d.hauteur / 2.0);
        image(vec![]);
        let mut actions = image(vec![egui::Event::PointerMoved(fond), bouton(fond, true)]);
        actions.extend(image(vec![bouton(fond, false)]));
        actions.extend(image(vec![bouton(fond, true)]));
        actions.extend(image(vec![bouton(fond, false)]));
        assert_eq!(actions, vec![Action::AgrandirRestaurer], "double-clic");

        // Au-delà du délai d'un double-clic : appui puis déplacement.
        for _ in 0..20 {
            image(vec![]);
        }
        let mut actions = image(vec![bouton(fond, true)]);
        for k in 1..6 {
            let p = pos2(fond.x + 4.0 * k as f32, fond.y);
            actions.extend(image(vec![egui::Event::PointerMoved(p)]));
        }
        actions.extend(image(vec![bouton(fond, false)]));
        assert_eq!(actions, vec![Action::Deplacer], "glisser");

        for _ in 0..20 {
            image(vec![]);
        }
        let agrandir = pos2(800.0 - 1.5 * d.bouton.x, d.hauteur / 2.0);
        let mut actions = image(vec![egui::Event::PointerMoved(agrandir), bouton(agrandir, true)]);
        actions.extend(image(vec![bouton(agrandir, false)]));
        assert_eq!(actions, vec![Action::AgrandirRestaurer], "bouton Agrandir");
    }

    /// Un appui tout en haut de Fermer (dans la bande de 5 points) ferme la fenêtre au lieu de
    /// la redimensionner : la bande est filtrée comme dans `App::raw_input_hook`.
    #[test]
    fn appui_tout_en_haut_de_fermer() {
        use crate::bordures::Redimensionnement;
        for mode in Mode::TOUS {
            let ctx = egui::Context::default();
            let ecran = Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 600.0));
            let mut r = Redimensionnement::default();
            r.boutons = Some(zone_boutons(mode, ecran));
            let d = dimensions(mode);
            let p = pos2(800.0 - d.bouton.x / 2.0, 1.0);
            let mut actions = Vec::new();
            for evenements in [
                vec![],
                vec![
                    egui::Event::PointerMoved(p),
                    egui::Event::PointerButton {
                        pos: p,
                        button: PointerButton::Primary,
                        pressed: true,
                        modifiers: egui::Modifiers::NONE,
                    },
                    egui::Event::PointerButton {
                        pos: p,
                        button: PointerButton::Primary,
                        pressed: false,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
            ] {
                let mut entree = egui::RawInput {
                    screen_rect: Some(ecran),
                    events: evenements,
                    ..Default::default()
                };
                r.filtrer(&mut entree, ecran, true);
                let _ = ctx.run(entree, |ctx| {
                    actions = afficher(ctx, mode, false, &theme_de_test(mode), |_| {})
                });
            }
            assert_eq!(actions, vec![Action::Fermer], "{mode:?}");
            assert_eq!(r.prendre(), None);
        }
    }
}
