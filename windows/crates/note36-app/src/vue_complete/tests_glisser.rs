//! FR-133 : glisser flottant des onglets de sections (vue complète), par événements egui
//! simulés : l'ordre ne change qu'au lâcher, Échap et un lâcher hors du bandeau annulent, « + »
//! suit le dernier onglet. Notes inventées.

use std::sync::Arc;

use egui::{Event, Key, Modifiers, PointerButton, Pos2, Rect, pos2, vec2};
use note36_core::magasin::{Emplacement, Magasin};
use note36_core::operations::Operations;
use note36_core::trousseau::Trousseau;

use super::panneaux::Panneau;
use super::*;
use crate::mode::Mode;
use crate::theme::Prereglage;

struct Dossier(std::path::PathBuf);

impl Drop for Dossier {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const SECTIONS: [&str; 3] = ["Courses", "Travaux", "Voyages"];

/// Portefeuille « Maison » et ses trois sections, ouvert dans une vue.
fn maison(nom: &str) -> (Dossier, VueComplete) {
    let chemin = std::env::temp_dir().join(format!("36note-test-glisser-{nom}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&chemin);
    std::fs::create_dir_all(&chemin).unwrap();
    let (m, _) = Magasin::ouvrir(Emplacement::dans(&chemin)).unwrap();
    let m = Arc::new(m);
    let t = Arc::new(Trousseau::default());
    let ops = Operations::new(&m, &t);
    let p = ops.creer_dossier(None, "Maison", 2).unwrap();
    for (rang, titre) in SECTIONS.iter().enumerate() {
        let s = ops.creer_dossier(Some(&p), titre, 3).unwrap();
        ops.definir_position(&s, i32::try_from(rang).unwrap()).unwrap();
    }
    let mut v = VueComplete::ouvrir(&m, t, || {});
    v.appliquer(Action::ChoisirPortefeuille(p));
    v.rafraichir();
    (Dossier(chemin), v)
}

/// Une image de la vue : textes peints dans le bandeau des sections (texte, coin haut gauche).
struct Banc {
    ctx: egui::Context,
    theme: Theme,
    temps: f64,
}

impl Banc {
    fn new() -> Self {
        Banc {
            ctx: egui::Context::default(),
            theme: Prereglage::Sombre.theme(Mode::Complete),
            temps: 0.0,
        }
    }

    fn image(&mut self, v: &mut VueComplete, events: Vec<Event>) -> Vec<(String, Pos2)> {
        self.temps += 0.05;
        let entree = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 700.0))),
            time: Some(self.temps),
            events,
            ..egui::RawInput::default()
        };
        let theme = &self.theme;
        let sortie = self.ctx.run(entree, |ctx| v.afficher(ctx, theme, &mut |_| {}));
        let bandeau = v.reperes.rect(Panneau::Sections).unwrap_or(Rect::NOTHING);
        let mut textes = Vec::new();
        for forme in sortie.shapes {
            if let egui::Shape::Text(t) = forme.shape
                && bandeau.expand(4.0).contains(t.pos)
            {
                textes.push((t.galley.text().to_owned(), t.pos));
            }
        }
        textes
    }

    /// Une image sans événement : vrai si egui ne redemande aucune image ensuite.
    fn repos(&mut self, v: &mut VueComplete) -> bool {
        self.temps += 0.05;
        let entree = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 700.0))),
            time: Some(self.temps),
            ..egui::RawInput::default()
        };
        let theme = &self.theme;
        let sortie = self.ctx.run(entree, |ctx| v.afficher(ctx, theme, &mut |_| {}));
        sortie
            .viewport_output
            .get(&egui::ViewportId::ROOT)
            .is_none_or(|o| o.repaint_delay == std::time::Duration::MAX)
    }

    fn calme(&mut self, v: &mut VueComplete) -> Vec<(String, Pos2)> {
        for _ in 0..6 {
            self.image(v, vec![]);
        }
        self.image(v, vec![])
    }
}

fn position(textes: &[(String, Pos2)], cherche: &str) -> Pos2 {
    textes
        .iter()
        .find(|(t, _)| t == cherche)
        .map(|(_, p)| *p)
        .unwrap_or_else(|| panic!("« {cherche} » n'est pas peint : {textes:?}"))
}

fn ordre(v: &VueComplete) -> Vec<String> {
    v.portefeuille()
        .map(|p| p.sections.iter().map(|s| s.titre.clone()).collect())
        .unwrap_or_default()
}

fn bouton(p: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos: p,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

/// Saisit la section `titre` (sur son texte) et la glisse de `dx` points ; rend le point final.
fn glisser(banc: &mut Banc, v: &mut VueComplete, titre: &str, dx: f32) -> Pos2 {
    let textes = banc.calme(v);
    let depart = position(&textes, titre) + vec2(4.0, 6.0);
    banc.image(v, vec![Event::PointerMoved(depart), bouton(depart, true)]);
    let pas = (dx.abs() / 10.0).ceil() as usize;
    let mut p = depart;
    for k in 1..=pas {
        p = pos2(depart.x + dx * k as f32 / pas as f32, depart.y);
        banc.image(v, vec![Event::PointerMoved(p)]);
    }
    p
}

/// La section saisie flotte, les autres s'écartent ; l'ordre n'est écrit qu'au lâcher.
#[test]
fn glisser_une_section_puis_lacher() {
    let (_d, mut v) = maison("lacher");
    let mut banc = Banc::new();
    assert_eq!(ordre(&v), SECTIONS);
    let avant = banc.calme(&mut v);
    let x_voyages = position(&avant, "Voyages").x;
    let x_courses = position(&avant, "Courses").x;
    let dx = x_voyages - x_courses + 30.0;
    let fin = glisser(&mut banc, &mut v, "Courses", dx);
    assert_eq!(
        sections::glisser_en_cours(&banc.ctx),
        Some((0, 2)),
        "place visée : la dernière"
    );
    // Pendant : ordre enregistré inchangé, les autres onglets ont glissé vers la gauche.
    let pendant = banc.calme(&mut v);
    assert_eq!(ordre(&v), SECTIONS, "rien n'est écrit pendant le glisser");
    assert!(position(&pendant, "Travaux").x < position(&avant, "Travaux").x - 10.0);
    assert!(position(&pendant, "Voyages").x < x_voyages - 10.0);
    // L'onglet flottant suit le pointeur.
    assert!((position(&pendant, "Courses").x - (x_courses + dx)).abs() < 2.0);

    banc.image(&mut v, vec![bouton(fin, false)]);
    assert_eq!(sections::glisser_en_cours(&banc.ctx), None);
    v.attendre_ecritures();
    banc.calme(&mut v);
    v.rafraichir();
    let apres = banc.calme(&mut v);
    assert_eq!(ordre(&v), ["Travaux", "Voyages", "Courses"]);
    // Posé à la fin, « + » juste après lui.
    let x_pose = position(&apres, "Courses").x;
    assert!(x_pose > position(&apres, "Voyages").x);
    let plus = position(&apres, "+").x;
    assert!(
        plus > x_pose && plus < x_pose + 120.0,
        "+ à {plus}, dernier onglet à {x_pose}"
    );
}

/// Échap pendant le glisser : rien ne change, les onglets reviennent.
#[test]
fn echap_annule_le_glisser_d_une_section() {
    let (_d, mut v) = maison("echap");
    let mut banc = Banc::new();
    let avant = banc.calme(&mut v);
    let fin = glisser(&mut banc, &mut v, "Courses", 200.0);
    assert!(sections::glisser_en_cours(&banc.ctx).is_some());
    let echap = Event::Key {
        key: Key::Escape,
        physical_key: Some(Key::Escape),
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    };
    banc.image(&mut v, vec![echap]);
    assert_eq!(sections::glisser_en_cours(&banc.ctx), None);
    banc.image(&mut v, vec![bouton(fin, false)]);
    v.attendre_ecritures();
    let apres = banc.calme(&mut v);
    assert_eq!(ordre(&v), SECTIONS);
    for titre in SECTIONS {
        assert!(
            (position(&apres, titre).x - position(&avant, titre).x).abs() < 0.5,
            "{titre} revenu"
        );
    }
}

/// Lâcher loin sous le bandeau : annulé.
#[test]
fn lacher_hors_du_bandeau_annule() {
    let (_d, mut v) = maison("dehors");
    let mut banc = Banc::new();
    let fin = glisser(&mut banc, &mut v, "Courses", 200.0);
    let dehors = pos2(fin.x, 600.0);
    banc.image(&mut v, vec![Event::PointerMoved(dehors)]);
    banc.image(&mut v, vec![bouton(dehors, false)]);
    assert_eq!(sections::glisser_en_cours(&banc.ctx), None);
    v.attendre_ecritures();
    banc.calme(&mut v);
    assert_eq!(ordre(&v), SECTIONS);
}

// --- Revue de FR-133 : robustesse du glisser des sections ---

fn bouton_de(button: PointerButton, p: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos: p,
        button,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

/// Alt+Tab pendant le glisser : annulé (le relâchement irait à une autre fenêtre).
#[test]
fn perte_de_focus_annule_le_glisser_d_une_section() {
    let (_d, mut v) = maison("focus");
    let mut banc = Banc::new();
    let avant = banc.calme(&mut v);
    let fin = glisser(&mut banc, &mut v, "Courses", 200.0);
    assert!(sections::glisser_en_cours(&banc.ctx).is_some());
    banc.image(&mut v, vec![Event::WindowFocused(false)]);
    assert_eq!(sections::glisser_en_cours(&banc.ctx), None);
    banc.image(&mut v, vec![Event::WindowFocused(true)]);
    banc.image(&mut v, vec![Event::PointerMoved(fin)]);
    assert_eq!(
        sections::glisser_en_cours(&banc.ctx),
        None,
        "ne reprend pas tout seul"
    );
    banc.image(&mut v, vec![bouton(fin, false)]);
    v.attendre_ecritures();
    let apres = banc.calme(&mut v);
    assert_eq!(ordre(&v), SECTIONS);
    for titre in SECTIONS {
        assert!(
            (position(&apres, titre).x - position(&avant, titre).x).abs() < 0.5,
            "{titre} revenu"
        );
    }
}

/// Clic droit pendant le glisser : ni lâcher, ni menu contextuel ; le bouton principal pose.
#[test]
fn clic_droit_pendant_le_glisser_d_une_section() {
    let (_d, mut v) = maison("droit");
    let mut banc = Banc::new();
    let avant = banc.calme(&mut v);
    let dx = position(&avant, "Voyages").x - position(&avant, "Courses").x + 30.0;
    let fin = glisser(&mut banc, &mut v, "Courses", dx);
    banc.image(&mut v, vec![bouton_de(PointerButton::Secondary, fin, true)]);
    banc.image(&mut v, vec![bouton_de(PointerButton::Secondary, fin, false)]);
    assert_eq!(
        sections::glisser_en_cours(&banc.ctx),
        Some((0, 2)),
        "glisser continué"
    );
    assert!(!egui::Popup::is_any_open(&banc.ctx), "aucun menu ouvert");
    v.attendre_ecritures();
    assert_eq!(ordre(&v), SECTIONS, "rien d'écrit au clic droit");
    banc.image(&mut v, vec![bouton(fin, false)]);
    v.attendre_ecritures();
    banc.calme(&mut v);
    v.rafraichir();
    banc.calme(&mut v);
    assert_eq!(ordre(&v), ["Travaux", "Voyages", "Courses"]);
}

/// Après la pose et après une annulation, plus aucune image n'est redemandée.
#[test]
fn aucune_image_redemandee_apres_le_glisser_d_une_section() {
    let (_d, mut v) = maison("repos");
    let mut banc = Banc::new();
    let fin = glisser(&mut banc, &mut v, "Courses", 200.0);
    banc.image(&mut v, vec![bouton(fin, false)]);
    v.attendre_ecritures();
    v.rafraichir();
    banc.image(&mut v, vec![Event::PointerGone]);
    banc.calme(&mut v);
    assert!(banc.repos(&mut v), "repos après la pose");
}
