//! FR-133 : glisser flottant des onglets des notes rapides et place du « + », par événements
//! egui simulés dans la vraie barre de titre (`barre_titre::afficher` + `barre::afficher`).
//! Titres inventés.

use egui::{Event, Key, Modifiers, PointerButton, Pos2, Rect, pos2, vec2};

use super::barre::{self, ActionOnglet, BOUTON, ESPACE_DEPLACEMENT, EtatBarre, LARGEUR};
use super::{EtatEnregistrement, Onglets};
use crate::barre_titre::{self, Action};
use crate::mode::Mode;
use crate::theme::{Prereglage, Theme};

const TITRES: [&str; 4] = ["Alpha", "Bravo", "Charlie", "Delta"];

/// Ce qu'une image a rendu : actions de la barre de titre et des onglets, zone des onglets,
/// textes peints (texte, coin haut gauche).
struct Image {
    fenetre: Vec<Action>,
    onglets: Vec<ActionOnglet>,
    zone: Rect,
    textes: Vec<(String, Pos2)>,
    /// egui ne redemande aucune image après celle-ci (rien n'anime).
    repos: bool,
}

impl Image {
    /// Abscisse du titre `cherche` dans la barre (le plus à gauche s'il est peint deux fois :
    /// gras simulé ; l'infobulle, sous la barre, est ignorée).
    fn x(&self, cherche: &str) -> f32 {
        self.textes
            .iter()
            .filter(|(t, p)| t == cherche && p.y < self.zone.bottom())
            .map(|(_, p)| p.x)
            .fold(f32::INFINITY, f32::min)
    }
}

/// Une fenêtre rapide simulée : onglets, état de la barre, horloge (50 ms par image).
struct Banc {
    ctx: egui::Context,
    theme: Theme,
    largeur: f32,
    temps: f64,
    onglets: Onglets<()>,
    etat: EtatBarre,
}

impl Banc {
    fn new(largeur: f32, n: usize) -> Self {
        let mut onglets = Onglets::default();
        for i in 0..n {
            let titre = TITRES
                .get(i)
                .map_or_else(|| format!("Note {i}"), |t| (*t).to_owned());
            onglets.ouvrir(&format!("id-{i}"), &titre, false, || ());
        }
        onglets.activer(0);
        let mut banc = Banc {
            ctx: egui::Context::default(),
            theme: Prereglage::Sombre.theme(Mode::Rapide),
            largeur,
            temps: 0.0,
            onglets,
            etat: EtatBarre::default(),
        };
        banc.image(vec![]);
        banc
    }

    /// Une image ; les actions d'onglets sont appliquées comme le fait la session.
    fn image(&mut self, evenements: Vec<Event>) -> Image {
        self.temps += 0.05;
        let entree = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(self.largeur, 400.0))),
            time: Some(self.temps),
            events: evenements,
            ..Default::default()
        };
        let mut onglets_actions = Vec::new();
        let mut zone = Rect::NOTHING;
        let mut fenetre = Vec::new();
        let (theme, liste, etat) = (&self.theme, &self.onglets, &mut self.etat);
        let sortie = self.ctx.run(entree, |ctx| {
            fenetre = barre_titre::afficher(ctx, Mode::Rapide, false, theme, |ui| {
                zone = ui.max_rect();
                onglets_actions =
                    barre::afficher(ui, liste.tous(), liste.index_actif(), &[], etat, theme, &|_| {
                        EtatEnregistrement::Enregistre
                    });
            });
        });
        for action in &onglets_actions {
            match action {
                ActionOnglet::Activer(i) => self.onglets.activer(*i),
                ActionOnglet::Deplacer { de, vers } => self.onglets.deplacer(*de, *vers),
                _ => {}
            }
        }
        let repos = sortie
            .viewport_output
            .get(&egui::ViewportId::ROOT)
            .is_none_or(|v| v.repaint_delay == std::time::Duration::MAX);
        let mut textes = Vec::new();
        for forme in sortie.shapes {
            if let egui::Shape::Text(t) = forme.shape {
                textes.push((t.galley.text().to_owned(), t.pos));
            }
        }
        Image {
            fenetre,
            onglets: onglets_actions,
            zone,
            textes,
            repos,
        }
    }

    /// Quelques images sans événement (animations finies : 0,3 s).
    fn calme(&mut self) -> Image {
        for _ in 0..5 {
            self.image(vec![]);
        }
        self.image(vec![])
    }

    fn ordre(&self) -> Vec<String> {
        self.onglets.tous().iter().map(|o| o.titre.clone()).collect()
    }
}

fn bouton(p: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos: p,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

/// Centre du `rang`-ième onglet (onglets de 140 points à partir du bord gauche de la zone).
fn centre_onglet(zone: Rect, rang: usize) -> Pos2 {
    pos2(
        zone.left() + rang as f32 * (LARGEUR + 1.0) + LARGEUR / 2.0,
        zone.bottom() - barre::HAUTEUR / 2.0,
    )
}

/// Saisit l'onglet au rang `rang` et le glisse de `dx` points (pas de 10 points).
fn saisir_et_glisser(banc: &mut Banc, zone: Rect, rang: usize, dx: f32) -> Vec<Image> {
    let depart = centre_onglet(zone, rang);
    let mut images = vec![banc.image(vec![Event::PointerMoved(depart), bouton(depart, true)])];
    let pas = (dx.abs() / 10.0).ceil() as usize;
    for k in 1..=pas {
        let p = pos2(depart.x + dx * k as f32 / pas as f32, depart.y);
        images.push(banc.image(vec![Event::PointerMoved(p)]));
    }
    images
}

/// L'onglet saisi flotte sous la souris, les autres glissent pour lui faire place ; l'ordre
/// enregistré ne change qu'au lâcher, où il se pose avec une transition.
#[test]
fn glisser_flottant_puis_lacher() {
    let mut banc = Banc::new(900.0, 4);
    let zone = banc.calme().zone;
    let x_depart = banc.calme().x("Alpha");
    let images = saisir_et_glisser(&mut banc, zone, 0, 300.0);
    // Pendant : rien n'est déplacé dans l'ordre enregistré, ni la fenêtre.
    assert!(
        images.iter().all(|i| i.onglets.is_empty()),
        "aucune action pendant le glisser"
    );
    assert!(
        images.iter().all(|i| !i.fenetre.contains(&Action::Deplacer)),
        "la fenêtre ne bouge pas"
    );
    assert_eq!(
        banc.ordre(),
        TITRES,
        "ordre enregistré inchangé pendant le glisser"
    );
    assert_eq!(banc.etat.glisser_en_cours(), Some((0, 2)), "place visée : rang 2");
    // L'onglet saisi suit le pointeur (même écart qu'à la saisie).
    let flottant = images.last().map(|i| i.x("Alpha")).unwrap_or_default();
    assert!(
        (flottant - (x_depart + 300.0)).abs() < 1.0,
        "{flottant} vs {}",
        x_depart + 300.0
    );
    // Les autres glissent en douceur : à mi-chemin d'abord, puis à leur nouvelle place.
    let image = banc.calme();
    let pas = LARGEUR + 1.0;
    assert!((image.x("Bravo") - (x_depart)).abs() < 1.0, "Bravo au rang 0");
    assert!(
        (image.x("Charlie") - (x_depart + pas)).abs() < 1.0,
        "Charlie au rang 1"
    );
    assert!(
        (image.x("Delta") - (x_depart + 3.0 * pas)).abs() < 1.0,
        "Delta reste au rang 3"
    );

    // Lâcher : l'ordre change maintenant, et une seule fois.
    let lache = pos2(centre_onglet(zone, 0).x + 300.0, centre_onglet(zone, 0).y);
    let image = banc.image(vec![bouton(lache, false)]);
    assert_eq!(image.onglets, vec![ActionOnglet::Deplacer { de: 0, vers: 2 }]);
    assert_eq!(banc.ordre(), ["Bravo", "Charlie", "Alpha", "Delta"]);
    assert_eq!(banc.etat.glisser_en_cours(), None);
    // Transition de pose : entre le point du lâcher et sa place, puis à sa place.
    let pendant = banc.image(vec![]).x("Alpha");
    let place = x_depart + 2.0 * pas;
    assert!(
        (pendant - place).abs() > 0.5 && (pendant - place).abs() < 300.0 - 2.0 * pas + 1.0,
        "en transition : {pendant}, place {place}"
    );
    let pose = banc.calme().x("Alpha");
    assert!((pose - place).abs() < 0.5, "posé à sa place : {pose} vs {place}");
}

/// Glisser vers la gauche, puis revenir : la place suit, sans oscillation.
#[test]
fn glisser_vers_la_gauche_et_revenir() {
    let mut banc = Banc::new(900.0, 4);
    let zone = banc.calme().zone;
    saisir_et_glisser(&mut banc, zone, 3, -2.6 * (LARGEUR + 1.0));
    assert_eq!(banc.etat.glisser_en_cours(), Some((3, 0)));
    let retour = centre_onglet(zone, 2);
    for _ in 0..4 {
        banc.image(vec![Event::PointerMoved(retour)]);
    }
    assert_eq!(banc.etat.glisser_en_cours(), Some((3, 2)), "stable au rang 2");
    let image = banc.image(vec![bouton(retour, false)]);
    assert_eq!(image.onglets, vec![ActionOnglet::Deplacer { de: 3, vers: 2 }]);
    assert_eq!(banc.ordre(), ["Alpha", "Bravo", "Delta", "Charlie"]);
}

/// Échap pendant le glisser : annulé, l'onglet revient à sa place, le lâcher ne fait rien.
#[test]
fn echap_annule_le_glisser() {
    let mut banc = Banc::new(900.0, 4);
    let zone = banc.calme().zone;
    let x_depart = banc.calme().x("Alpha");
    saisir_et_glisser(&mut banc, zone, 0, 300.0);
    assert!(banc.etat.glisser_en_cours().is_some());
    let echap = Event::Key {
        key: Key::Escape,
        physical_key: Some(Key::Escape),
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    };
    banc.image(vec![echap]);
    assert_eq!(banc.etat.glisser_en_cours(), None, "annulé par Échap");
    let lache = pos2(centre_onglet(zone, 0).x + 300.0, centre_onglet(zone, 0).y);
    let image = banc.image(vec![bouton(lache, false)]);
    assert!(image.onglets.is_empty(), "{:?}", image.onglets);
    assert_eq!(banc.ordre(), TITRES);
    let image = banc.calme();
    assert!((image.x("Alpha") - x_depart).abs() < 0.5, "revenu à sa place");
    assert!((image.x("Bravo") - (x_depart + LARGEUR + 1.0)).abs() < 0.5);
}

/// Lâcher hors de la barre (sous la barre de titre) : annulé.
#[test]
fn lacher_hors_de_la_barre_annule() {
    let mut banc = Banc::new(900.0, 4);
    let zone = banc.calme().zone;
    saisir_et_glisser(&mut banc, zone, 0, 300.0);
    let dehors = pos2(centre_onglet(zone, 0).x + 300.0, 250.0);
    banc.image(vec![Event::PointerMoved(dehors)]);
    assert!(
        banc.etat.glisser_en_cours().is_some(),
        "l'onglet flotte toujours dans la barre"
    );
    let image = banc.image(vec![bouton(dehors, false)]);
    assert!(image.onglets.is_empty(), "{:?}", image.onglets);
    assert_eq!(banc.ordre(), TITRES);
    assert_eq!(banc.etat.glisser_en_cours(), None);
}

/// Un clic bref active toujours l'onglet (pas de glisser).
#[test]
fn clic_bref_active() {
    let mut banc = Banc::new(900.0, 3);
    let zone = banc.calme().zone;
    let p = centre_onglet(zone, 2);
    banc.image(vec![Event::PointerMoved(p), bouton(p, true)]);
    let image = banc.image(vec![bouton(p, false)]);
    assert_eq!(image.onglets, vec![ActionOnglet::Activer(2)]);
    assert_eq!(banc.etat.glisser_en_cours(), None);
}

/// « + » juste après le dernier onglet, « ▾ » au bout, et du vide entre les deux, à plusieurs
/// largeurs et quand les onglets débordent.
#[test]
fn plus_apres_le_dernier_onglet() {
    for largeur in [420.0, 600.0, 900.0, 1400.0, 2400.0] {
        for n in [0, 1, 3, 8, 30] {
            let zone = Rect::from_min_max(pos2(76.0, 0.0), pos2(largeur - 126.0, 32.0));
            let d = barre::disposition(n, zone);
            let ou = format!("largeur {largeur}, {n} onglets");
            assert!((d.liste.right() - zone.right()).abs() < 0.01, "{ou} : ▾ au bout");
            assert!(
                d.liste.left() - d.plus.right() >= ESPACE_DEPLACEMENT - 0.01,
                "{ou} : vide pour déplacer la fenêtre"
            );
            assert!(d.plus.left() >= zone.left(), "{ou}");
            match d.fleches {
                None => {
                    assert!(!d.defile);
                    let fin = zone.left() + n as f32 * (d.largeur + 1.0) - if n > 0 { 1.0 } else { 0.0 };
                    assert!(
                        (d.plus.left() - (fin + 2.0)).abs() < 0.01,
                        "{ou} : + collé au dernier"
                    );
                }
                Some((gauche, droite)) => {
                    assert!(d.defile, "{ou}");
                    assert!(n as f32 * (d.largeur + 1.0) > d.visible.width(), "{ou} : déborde");
                    assert!(
                        (d.plus.left() - (droite.right() + 2.0)).abs() < 0.01,
                        "{ou} : + après ›"
                    );
                    assert!(gauche.right() <= d.visible.left() && d.visible.right() <= droite.left());
                }
            }
        }
    }
    // Peint : « + » juste à droite du dernier onglet.
    let mut banc = Banc::new(900.0, 2);
    let image = banc.calme();
    let plus = image.x("+");
    let fin_bravo = image.zone.left() + 2.0 * (LARGEUR + 1.0) - 1.0;
    assert!(
        plus > fin_bravo && plus < fin_bravo + BOUTON,
        "+ à {plus}, onglets jusqu'à {fin_bravo}"
    );
    // Débordement : « + » reste visible, avant le bout de la barre.
    let mut banc = Banc::new(700.0, 12);
    let image = banc.calme();
    let plus = image.x("+");
    assert!(
        plus.is_finite() && plus < image.zone.right() - BOUTON - ESPACE_DEPLACEMENT,
        "{plus}"
    );
}

/// Le vide entre « + » et « ▾ » déplace la fenêtre et l'agrandit d'un double-clic.
#[test]
fn vide_entre_plus_et_liste_deplace_la_fenetre() {
    let mut banc = Banc::new(900.0, 2);
    let zone = banc.calme().zone;
    let d = barre::disposition(2, zone);
    let vide = pos2((d.plus.right() + d.liste.left()) / 2.0, zone.center().y);
    let mut fenetre = banc
        .image(vec![Event::PointerMoved(vide), bouton(vide, true)])
        .fenetre;
    fenetre.extend(banc.image(vec![bouton(vide, false)]).fenetre);
    fenetre.extend(banc.image(vec![bouton(vide, true)]).fenetre);
    fenetre.extend(banc.image(vec![bouton(vide, false)]).fenetre);
    assert_eq!(fenetre, vec![Action::AgrandirRestaurer], "double-clic");
    for _ in 0..20 {
        banc.image(vec![]);
    }
    let mut fenetre = banc.image(vec![bouton(vide, true)]).fenetre;
    for k in 1..6 {
        fenetre.extend(
            banc.image(vec![Event::PointerMoved(pos2(vide.x + 4.0 * k as f32, vide.y))])
                .fenetre,
        );
    }
    fenetre.extend(banc.image(vec![bouton(vide, false)]).fenetre);
    assert_eq!(fenetre, vec![Action::Deplacer], "glisser");
}

// --- Revue de FR-133 : robustesse du glisser ---

fn bouton_de(button: PointerButton, p: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos: p,
        button,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

/// Point de la barre à `dx` du centre du premier onglet.
fn dans_la_barre(zone: Rect, dx: f32) -> Pos2 {
    let c = centre_onglet(zone, 0);
    pos2(c.x + dx, c.y)
}

/// Alt+Tab pendant le glisser : le relâchement ira à une autre fenêtre et egui croirait le
/// bouton enfoncé jusqu'au prochain clic. Le glisser est annulé, comme par Échap.
#[test]
fn perte_de_focus_annule_le_glisser() {
    let mut banc = Banc::new(900.0, 4);
    let zone = banc.calme().zone;
    let x_depart = banc.calme().x("Alpha");
    saisir_et_glisser(&mut banc, zone, 0, 300.0);
    assert!(banc.etat.glisser_en_cours().is_some());
    banc.image(vec![Event::WindowFocused(false)]);
    assert_eq!(banc.etat.glisser_en_cours(), None, "annulé par la perte du focus");
    // Retour dans la fenêtre : la souris bouge (egui croit encore le bouton enfoncé).
    banc.image(vec![Event::WindowFocused(true)]);
    let p = dans_la_barre(zone, 150.0);
    banc.image(vec![Event::PointerMoved(p)]);
    assert_eq!(banc.etat.glisser_en_cours(), None, "ne reprend pas tout seul");
    let image = banc.image(vec![bouton(p, false)]);
    assert!(image.onglets.is_empty(), "{:?}", image.onglets);
    assert_eq!(banc.ordre(), TITRES);
    assert!(
        (banc.calme().x("Alpha") - x_depart).abs() < 0.5,
        "revenu à sa place"
    );
}

/// Clic droit puis clic du milieu pendant le glisser : ignorés (ni lâcher, ni fermeture) ;
/// seul le relâchement du bouton principal pose l'onglet.
#[test]
fn autres_boutons_pendant_le_glisser() {
    let mut banc = Banc::new(900.0, 4);
    let zone = banc.calme().zone;
    saisir_et_glisser(&mut banc, zone, 0, 300.0);
    let p = dans_la_barre(zone, 300.0);
    for b in [PointerButton::Secondary, PointerButton::Middle] {
        let mut actions = banc.image(vec![bouton_de(b, p, true)]).onglets;
        actions.extend(banc.image(vec![bouton_de(b, p, false)]).onglets);
        assert!(actions.is_empty(), "{b:?} : {actions:?}");
        assert_eq!(
            banc.etat.glisser_en_cours(),
            Some((0, 2)),
            "{b:?} : glisser continué"
        );
        assert_eq!(banc.ordre(), TITRES);
    }
    let image = banc.image(vec![bouton(p, false)]);
    assert_eq!(image.onglets, vec![ActionOnglet::Deplacer { de: 0, vers: 2 }]);
}

/// Un seul onglet : il flotte, mais rien ne change ; deux onglets : ils s'échangent.
#[test]
fn un_puis_deux_onglets() {
    let mut banc = Banc::new(900.0, 1);
    let zone = banc.calme().zone;
    saisir_et_glisser(&mut banc, zone, 0, 300.0);
    assert_eq!(banc.etat.glisser_en_cours(), Some((0, 0)));
    let image = banc.image(vec![bouton(dans_la_barre(zone, 300.0), false)]);
    assert!(image.onglets.is_empty(), "{:?}", image.onglets);
    assert_eq!(banc.ordre(), ["Alpha"]);

    let mut banc = Banc::new(900.0, 2);
    let zone = banc.calme().zone;
    saisir_et_glisser(&mut banc, zone, 0, 200.0);
    assert_eq!(banc.etat.glisser_en_cours(), Some((0, 1)));
    let image = banc.image(vec![bouton(dans_la_barre(zone, 200.0), false)]);
    assert_eq!(image.onglets, vec![ActionOnglet::Deplacer { de: 0, vers: 1 }]);
    assert_eq!(banc.ordre(), ["Bravo", "Alpha"]);
}

/// Glisser très rapide (un seul mouvement) loin au-delà des deux bords : la place reste bornée.
#[test]
fn glisser_tres_rapide_au_dela_des_bords() {
    let mut banc = Banc::new(900.0, 4);
    let zone = banc.calme().zone;
    let depart = centre_onglet(zone, 1);
    banc.image(vec![Event::PointerMoved(depart), bouton(depart, true)]);
    banc.image(vec![Event::PointerMoved(pos2(depart.x + 20.0, depart.y))]);
    banc.image(vec![Event::PointerMoved(pos2(5000.0, depart.y))]);
    assert_eq!(banc.etat.glisser_en_cours(), Some((1, 3)));
    banc.image(vec![Event::PointerMoved(pos2(-3000.0, depart.y))]);
    assert_eq!(banc.etat.glisser_en_cours(), Some((1, 0)));
    banc.image(vec![Event::PointerMoved(pos2(5000.0, depart.y))]);
    let fin = pos2(zone.right() - 1.0, depart.y);
    banc.image(vec![Event::PointerMoved(fin)]);
    let image = banc.image(vec![bouton(fin, false)]);
    assert_eq!(image.onglets, vec![ActionOnglet::Deplacer { de: 1, vers: 3 }]);
    assert_eq!(banc.ordre(), ["Alpha", "Charlie", "Delta", "Bravo"]);
}

/// Fenêtre rétrécie puis élargie pendant le glisser : pas de panique, place toujours bornée,
/// et le lâcher donne un ordre complet.
#[test]
fn fenetre_redimensionnee_pendant_le_glisser() {
    let mut banc = Banc::new(900.0, 4);
    let zone = banc.calme().zone;
    saisir_et_glisser(&mut banc, zone, 0, 300.0);
    let p = dans_la_barre(zone, 300.0);
    for largeur in [420.0, 300.0, 1400.0] {
        banc.largeur = largeur;
        for _ in 0..3 {
            banc.image(vec![Event::PointerMoved(p)]);
        }
        let (de, vers) = banc.etat.glisser_en_cours().expect("glisser continué");
        assert_eq!(de, 0);
        assert!(vers < 4, "{largeur} : {vers}");
    }
    banc.image(vec![bouton(p, false)]);
    let mut ordre = banc.ordre();
    ordre.sort();
    assert_eq!(ordre, TITRES, "aucun onglet perdu ni doublé");
}

/// Une fois l'onglet posé (ou revenu après Échap), plus aucune image n'est redemandée.
#[test]
fn aucune_image_redemandee_au_repos() {
    let mut banc = Banc::new(900.0, 4);
    let zone = banc.calme().zone;
    banc.image(vec![Event::PointerGone]);
    assert!(banc.calme().repos, "repos avant le glisser");
    saisir_et_glisser(&mut banc, zone, 0, 300.0);
    banc.image(vec![bouton(dans_la_barre(zone, 300.0), false)]);
    banc.image(vec![Event::PointerGone]);
    assert!(banc.calme().repos, "repos après la pose");
}
