//! Barre d'outils des notes rapides (28 px, cahier § 1.2) : à gauche les menus Fichier /
//! Modifier / Affichage (`menus`, FR-035) puis la mise en forme minimale, à droite l'état de synchronisation (`redaction::barre`, FR-034), puis le
//! bouton Paramètres (engrenage), qui ouvre la fenêtre « Paramètres » (FR-045 ; elle mène à
//! l'écran « Couleurs », FR-090, D-021).

use egui::{Align, CornerRadius, Frame, Id, Layout, Rect, Sense, Ui, UiBuilder, pos2, vec2};

use crate::icones;
use crate::menus::{self, Commande};
use crate::reglage_couleurs::RACCOURCI_TEXTE;
use crate::theme::Theme;

/// Hauteur de la barre (maquette).
pub const HAUTEUR: f32 = 28.0;

/// Marge à gauche des menus, avant la marge intérieure du premier titre (FR-121).
const MARGE_MENUS: f32 = 6.0;
/// Marge intérieure de chaque titre de menu (Fichier, Modifier, Affichage) : le titre garde sa
/// marge même sans cadre (FR-121 : sans elle, les titres étaient collés entre eux et au bord).
const MARGE_TITRE_MENU: egui::Vec2 = vec2(8.0, 2.0);
/// Écart entre deux titres de menu.
const ECART_MENUS: f32 = 4.0;

/// Taille du bouton Paramètres.
const BOUTON: egui::Vec2 = vec2(24.0, 22.0);

/// Infobulle du bouton Paramètres (Ctrl+Maj+K ouvre directement l'écran Couleurs).
pub fn infobulle_parametres() -> String {
    format!("Paramètres (couleurs : {RACCOURCI_TEXTE})")
}

/// Ce qui a été choisi dans la barre.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sortie {
    /// Bouton Paramètres cliqué.
    pub parametres: bool,
    /// Commande de l'application choisie dans un menu.
    pub commande: Option<Commande>,
}

/// Dessine la barre ; `possible` dit si une commande de l'application est possible maintenant.
pub fn afficher(ctx: &egui::Context, theme: &Theme, possible: &dyn Fn(Commande) -> bool) -> Sortie {
    let mut sortie = Sortie::default();
    egui::TopBottomPanel::top("barre_outils_rapide")
        .exact_height(HAUTEUR)
        .show_separator_line(false)
        .frame(Frame::NONE.fill(theme.fond_ruban))
        .show(ctx, |ui| {
            let barre = ui.max_rect();
            let rect = Rect::from_min_size(
                pos2(barre.right() - 6.0 - BOUTON.x, barre.center().y - BOUTON.y / 2.0),
                BOUTON,
            );
            let zone_menus = Rect::from_min_max(pos2(barre.left() + MARGE_MENUS, barre.top()), barre.max);
            let menus = ui.scope_builder(
                UiBuilder::new()
                    .max_rect(zone_menus)
                    .layout(Layout::left_to_right(Align::Center)),
                |ui| {
                    ui.spacing_mut().item_spacing = vec2(ECART_MENUS, 0.0);
                    ui.spacing_mut().button_padding = MARGE_TITRE_MENU;
                    menus::afficher(ui, theme, possible)
                },
            );
            sortie.commande = menus.inner;
            let reste = Rect::from_min_max(pos2(menus.response.rect.right(), barre.top()), barre.max);
            crate::redaction::barre::afficher(ui, reste, theme);
            sortie.parametres = bouton_parametres(ui, rect, theme);
            ui.painter().line_segment(
                [barre.left_bottom(), barre.right_bottom()],
                egui::Stroke::new(1.0_f32, theme.bordure),
            );
        });
    sortie
}

fn bouton_parametres(ui: &mut Ui, rect: Rect, theme: &Theme) -> bool {
    let reponse = ui
        .interact(rect, Id::new("barre_outils_parametres"), Sense::click())
        .on_hover_text(infobulle_parametres());
    let (fond, couleur) = if reponse.hovered() {
        (theme.survol, theme.texte)
    } else {
        (egui::Color32::TRANSPARENT, theme.texte_secondaire)
    };
    ui.painter().rect_filled(rect, CornerRadius::same(4), fond);
    icones::engrenage(ui.painter(), rect, couleur);
    reponse.clicked()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mode::Mode;
    use crate::theme::Prereglage;

    #[test]
    fn clic_sur_l_engrenage() {
        let ctx = egui::Context::default();
        let theme = Prereglage::Sombre.theme(Mode::Rapide);
        let ecran = Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 600.0));
        let image = |evenements: Vec<egui::Event>| {
            let entree = egui::RawInput {
                screen_rect: Some(ecran),
                events: evenements,
                ..Default::default()
            };
            let mut clic = false;
            let _ = ctx.run(entree, |ctx| clic = afficher(ctx, &theme, &|_| true).parametres);
            clic
        };
        assert!(!image(vec![]));
        let p = pos2(800.0 - 6.0 - BOUTON.x / 2.0, HAUTEUR / 2.0);
        let bouton = |pressed| egui::Event::PointerButton {
            pos: p,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        assert!(image(vec![
            egui::Event::PointerMoved(p),
            bouton(true),
            bouton(false)
        ]));
        assert!(infobulle_parametres().contains("Ctrl+Maj+K"));
    }

    /// Textes peints par une image de la barre, avec une note rapide dessous ; rend (texte peint,
    /// rectangle).
    fn image_avec_note(
        ctx: &egui::Context,
        note: &mut crate::redaction::Redaction,
        events: Vec<egui::Event>,
        modifiers: egui::Modifiers,
    ) -> Vec<(String, Rect)> {
        let theme = Prereglage::Sombre.theme(Mode::Rapide);
        let entree = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 600.0))),
            events,
            modifiers,
            ..Default::default()
        };
        let sortie = ctx.run(entree, |ctx| {
            afficher(ctx, &theme, &|_| true);
            egui::CentralPanel::default().show(ctx, |ui| note.afficher(ui, &theme));
        });
        fn noter(forme: egui::Shape, textes: &mut Vec<(String, Rect)>) {
            match forme {
                egui::Shape::Vec(v) => v.into_iter().for_each(|f| noter(f, textes)),
                egui::Shape::Text(t) => textes.push((t.galley.text().to_owned(), t.visual_bounding_rect())),
                _ => {}
            }
        }
        let mut textes = Vec::new();
        for forme in sortie.shapes {
            noter(forme.shape, &mut textes);
        }
        textes
    }

    fn note(texte: &str) -> crate::redaction::Redaction {
        crate::redaction::Redaction::new(note36_core::lignes::Document::depuis_blocs(vec![
            note36_core::modele::Block {
                text: texte.to_owned(),
                ..Default::default()
            },
        ]))
    }

    fn texte_de(note: &crate::redaction::Redaction) -> String {
        note.edition.doc.blocs().iter().map(|b| b.text.clone()).collect()
    }

    /// FR-121 : Fichier, Modifier, Affichage espacés et décollés du bord gauche.
    #[test]
    fn titres_des_menus_espaces() {
        let ctx = egui::Context::default();
        let mut n = note("Idée cadeau");
        let textes = image_avec_note(&ctx, &mut n, vec![], egui::Modifiers::NONE);
        let rect = |nom: &str| {
            textes
                .iter()
                .find(|(t, _)| t == nom)
                .map(|(_, r)| *r)
                .unwrap_or_else(|| panic!("{nom} peint"))
        };
        let (fichier, modifier, affichage) = (rect("Fichier"), rect("Modifier"), rect("Affichage"));
        assert!(fichier.left() >= 12.0, "Fichier à {} px du bord", fichier.left());
        for (a, b) in [(fichier, modifier), (modifier, affichage)] {
            assert!(
                b.left() - a.right() >= 16.0,
                "écart de {} px",
                b.left() - a.right()
            );
        }
    }

    /// FR-121 : Alt+F, Alt+M, Alt+A (Key puis Text, comme egui-winit sous Windows) ouvrent le
    /// menu sans taper la lettre dans la note.
    #[test]
    fn alt_lettre_n_ecrit_pas_dans_la_note() {
        for (lettre, texte, element) in [
            (egui::Key::F, "f", "Nouvelle note"),
            (egui::Key::M, "m", "Annuler"),
            (egui::Key::A, "a", "Zoom avant"),
        ] {
            let ctx = egui::Context::default();
            let mut n = note("Idée");
            image_avec_note(&ctx, &mut n, vec![], egui::Modifiers::NONE);
            n.edition.fin(false, true);
            let appui = egui::Event::Key {
                key: lettre,
                physical_key: Some(lettre),
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::ALT,
            };
            image_avec_note(
                &ctx,
                &mut n,
                vec![appui, egui::Event::Text(texte.into())],
                egui::Modifiers::ALT,
            );
            let mut textes = Vec::new();
            for _ in 0..3 {
                textes = image_avec_note(&ctx, &mut n, vec![], egui::Modifiers::NONE);
            }
            assert!(
                textes.iter().any(|(t, _)| t.contains(element)),
                "Alt+{lettre:?} ouvre son menu"
            );
            assert_eq!(texte_de(&n), "Idée", "Alt+{lettre:?} n'écrit pas « {texte} »");
        }
    }
}
