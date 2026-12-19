//! FR-121 : page neuve où l'on écrit, Alt+lettre sans lettre tapée, AltGr, Entrée et Échap des
//! petites fenêtres, repère du focus clavier. Les événements sont ceux qu'egui-winit envoie sous
//! Windows : un clic bref (appui et relâchement dans la même image, comme `SendInput` ou une
//! image lente), Alt+F = `Key { F, Alt }` puis `Text("f")`, AltGr+E = `Key { E }` puis
//! `Text("€")` sans touche de modification (winit retire Ctrl et Alt quand AltGr est enfoncée).
//! Notes inventées.

use std::sync::Arc;

use egui::{Event, Key, Modifiers, PointerButton, Pos2, Rect, pos2};
use note36_core::corbeille::Origine;
use note36_core::magasin::{Emplacement, ErreurMagasin, Magasin};
use note36_core::modele::{Block, Item};
use note36_core::operations::Operations;
use note36_core::trousseau::Trousseau;

use super::*;
use crate::mode::Mode;
use crate::redaction::ChoixSuppression;
use crate::theme::Prereglage;

struct Dossier(std::path::PathBuf);

impl Drop for Dossier {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn magasin(nom: &str) -> (Dossier, Arc<Magasin>) {
    let chemin = std::env::temp_dir().join(format!("36note-test-vue-saisie-{nom}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&chemin);
    std::fs::create_dir_all(&chemin).unwrap();
    let (m, _) = Magasin::ouvrir(Emplacement::dans(&chemin)).unwrap();
    (Dossier(chemin), Arc::new(m))
}

fn item(m: &Magasin, id: &str) -> Item {
    m.lire().unwrap().iter().find(|i| i.id == id).cloned().unwrap()
}

fn texte_du_disque(m: &Magasin, t: &Trousseau, id: &str) -> String {
    let blocs = t.blocs_de(&item(m, id)).expect("contenu lisible");
    blocs
        .iter()
        .map(|b| b.text.as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

fn texte_de_la_page(v: &VueComplete) -> String {
    v.editeur
        .as_ref()
        .map(|e| {
            e.blocs()
                .iter()
                .map(|b| b.text.clone())
                .collect::<Vec<_>>()
                .join("\n")
        })
        .unwrap_or_default()
}

fn touche(key: Key, physique: Key, modifiers: Modifiers) -> Event {
    Event::Key {
        key,
        physical_key: Some(physique),
        pressed: true,
        repeat: false,
        modifiers,
    }
}

/// Clic bref au point `p` : appui et relâchement dans la même image.
fn clic_bref(p: Pos2) -> Vec<Event> {
    let bouton = |pressed| Event::PointerButton {
        pos: p,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    vec![Event::PointerMoved(p), bouton(true), bouton(false)]
}

/// Ce qu'une image a peint : textes (et leur rectangle), rectangles à contour.
#[derive(Default)]
struct Peint {
    textes: Vec<(String, Rect)>,
    contours: Vec<(Rect, egui::Stroke)>,
}

impl Peint {
    fn noter(&mut self, forme: egui::Shape) {
        match forme {
            egui::Shape::Vec(v) => v.into_iter().for_each(|f| self.noter(f)),
            egui::Shape::Text(t) => self
                .textes
                .push((t.galley.text().to_owned(), t.visual_bounding_rect())),
            egui::Shape::Rect(r) if r.stroke.width > 0.0 => self.contours.push((r.rect, r.stroke)),
            _ => {}
        }
    }

    /// Centre du texte `cherche` (le plus bas s'il y en a plusieurs : le bouton sous le titre).
    fn centre(&self, cherche: &str) -> Pos2 {
        self.textes
            .iter()
            .filter(|(t, _)| t == cherche)
            .map(|(_, r)| r.center())
            .reduce(|a, b| if b.y > a.y { b } else { a })
            .unwrap_or_else(|| panic!("« {cherche} » n'est pas peint"))
    }

    fn contient(&self, cherche: &str) -> bool {
        self.textes.iter().any(|(t, _)| t.contains(cherche))
    }
}

/// Contexte egui et thème ; une image = la barre de titre puis la vue (comme `app.rs`).
struct Banc {
    ctx: egui::Context,
    theme: Theme,
}

impl Banc {
    fn new() -> Self {
        Banc {
            ctx: egui::Context::default(),
            theme: Prereglage::Sombre.theme(Mode::Complete),
        }
    }

    fn image_modifiee(&self, v: &mut VueComplete, events: Vec<Event>, modifiers: Modifiers) -> Peint {
        let theme = &self.theme;
        let entree = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(1200.0, 700.0))),
            events,
            modifiers,
            ..egui::RawInput::default()
        };
        let sortie = self.ctx.run(entree, |ctx| {
            egui::TopBottomPanel::top("barre").show(ctx, |ui| {
                ui.horizontal(|ui| v.barre_titre(ui, theme));
            });
            v.afficher(ctx, theme, &mut |_| {});
        });
        let mut peint = Peint::default();
        for forme in sortie.shapes {
            peint.noter(forme.shape);
        }
        peint
    }

    fn image(&self, v: &mut VueComplete, events: Vec<Event>) -> Peint {
        self.image_modifiee(v, events, Modifiers::NONE)
    }

    /// Quelques images sans événement (réponses du fil lues, focus demandé appliqué).
    fn calme(&self, v: &mut VueComplete) -> Peint {
        self.image(v, vec![]);
        self.image(v, vec![]);
        self.image(v, vec![])
    }

    fn page_a_le_clavier(&self, v: &mut VueComplete) -> bool {
        v.editeur.as_mut().is_some_and(|e| e.redaction_mut().a_le_focus())
    }

    /// Plus aucun widget n'a le clavier.
    fn lacher_le_clavier(&self) {
        self.ctx.memory_mut(|mem| {
            if let Some(id) = mem.focused() {
                mem.surrender_focus(id);
            }
        });
    }
}

/// Portefeuille « Maison », section « Travaux » ; `pages` : (titre, texte) créées dedans, la
/// première ouverte.
fn maison(m: &Arc<Magasin>, t: &Arc<Trousseau>, pages: &[(&str, &str)]) -> (VueComplete, Vec<String>) {
    let ops = Operations::new(m, t);
    let p = ops.creer_dossier(None, "Maison", 2).unwrap();
    let s = ops.creer_dossier(Some(&p), "Travaux", 3).unwrap();
    let mut ids = Vec::new();
    for (rang, (titre, texte)) in pages.iter().enumerate() {
        let blocs = vec![Block {
            text: (*texte).to_owned(),
            ..Block::default()
        }];
        let id = ops.creer_note(Some(&s), titre, 0, blocs).unwrap();
        ops.definir_position(&id, i32::try_from(rang).unwrap()).unwrap();
        ids.push(id);
    }
    let mut v = VueComplete::ouvrir(m, Arc::clone(t), || {});
    v.appliquer(Action::ChoisirPortefeuille(p));
    if let Some(premiere) = ids.first() {
        v.appliquer(Action::ChoisirPage(premiere.clone()));
    }
    v.rafraichir();
    (v, ids)
}

/// Attend les écritures envoyées au fil, puis quelques images.
fn attendre(banc: &Banc, v: &mut VueComplete) -> Peint {
    v.attendre_ecritures();
    banc.calme(v)
}

// ------------------------------------------------------------------ défaut 1 : page neuve

/// « + Nouvelle page », « Renommer » cliqué, puis un clic bref dans la page : le curseur y est,
/// la frappe et le collage s'écrivent, et la page s'enregistre.
#[test]
fn page_neuve_clic_frappe_collage_et_enregistrement() {
    let (_d, m) = magasin("page-neuve");
    let t = Arc::new(Trousseau::nouveau());
    let (mut v, _) = maison(&m, &t, &[("Cuisine", "Carrelage")]);
    let banc = Banc::new();
    let peint = banc.calme(&mut v);
    banc.image(&mut v, clic_bref(peint.centre("+  Nouvelle page")));
    let peint = attendre(&banc, &mut v);
    assert!(
        matches!(v.dialogue, Some(Dialogue::Renommer { .. })),
        "proposée au renommage"
    );
    let page = v.choix.page.clone().unwrap();
    assert_eq!(v.editeur.as_ref().map(EditeurPage::id), Some(page.as_str()));
    banc.image(&mut v, clic_bref(peint.centre("Renommer")));
    attendre(&banc, &mut v);
    assert!(v.dialogue.is_none());
    // Le clavier est ailleurs ; on revient dans la page par un clic bref sous l'en-tête.
    banc.lacher_le_clavier();
    banc.calme(&mut v);
    assert!(!banc.page_a_le_clavier(&mut v));
    banc.image(&mut v, clic_bref(pos2(800.0, 420.0)));
    banc.image(&mut v, vec![]);
    assert!(
        banc.page_a_le_clavier(&mut v),
        "le clic donne le clavier à la page"
    );
    banc.image(&mut v, vec![Event::Text("Bonjour".into())]);
    banc.image(&mut v, vec![Event::Paste(" et collé".into())]);
    assert_eq!(texte_de_la_page(&v), "Bonjour et collé");
    v.tout_enregistrer();
    v.attendre_ecritures();
    assert_eq!(texte_du_disque(&m, &t, &page), "Bonjour et collé");
}

/// Fenêtre « Renommer » fermée (bouton, Échap) : le clavier revient à la page neuve, on y tape
/// sans cliquer. Même chose pour une sous-page.
#[test]
fn page_neuve_et_sous_page_prennent_le_clavier_apres_le_renommage() {
    let (_d, m) = magasin("page-neuve-clavier");
    let t = Arc::new(Trousseau::nouveau());
    let (mut v, ids) = maison(&m, &t, &[("Cuisine", "Carrelage")]);
    let banc = Banc::new();
    banc.calme(&mut v);
    v.appliquer(Action::NouvellePage);
    let peint = attendre(&banc, &mut v);
    banc.image(&mut v, clic_bref(peint.centre("Renommer")));
    banc.calme(&mut v);
    assert!(banc.page_a_le_clavier(&mut v));
    banc.image(&mut v, vec![Event::Text("Plinthes".into())]);
    assert_eq!(texte_de_la_page(&v), "Plinthes");

    v.appliquer(Action::NouvelleSousPage(ids[0].clone()));
    attendre(&banc, &mut v);
    assert!(matches!(v.dialogue, Some(Dialogue::Renommer { .. })));
    let sous_page = v.choix.page.clone().unwrap();
    banc.image(&mut v, vec![touche(Key::Escape, Key::Escape, Modifiers::NONE)]);
    banc.calme(&mut v);
    assert!(v.dialogue.is_none());
    assert_eq!(v.editeur.as_ref().map(EditeurPage::id), Some(sous_page.as_str()));
    assert!(banc.page_a_le_clavier(&mut v));
    banc.image(&mut v, vec![Event::Text("Faïence".into())]);
    assert_eq!(texte_de_la_page(&v), "Faïence");
    v.tout_enregistrer();
    v.attendre_ecritures();
    assert_eq!(texte_du_disque(&m, &t, &sous_page), "Faïence");
}

/// Page sans aucun bloc (créée vide par l'IA, venue d'ailleurs) : un paragraphe vide où écrire,
/// rien d'écrit tant qu'on n'y a pas tapé.
#[test]
fn page_sans_bloc_offre_un_paragraphe_vide() {
    let (_d, m) = magasin("page-sans-bloc");
    let t = Arc::new(Trousseau::nouveau());
    let (mut v, ids) = maison(&m, &t, &[("Vide", "")]);
    m.modifier::<_, ErreurMagasin>(|base| {
        if let Some(page) = base.iter_mut().find(|i| i.id == ids[0]) {
            page.blocks.clear();
        }
        Ok(())
    })
    .unwrap();
    v.rafraichir();
    let banc = Banc::new();
    banc.calme(&mut v);
    let ed = v.editeur.as_ref().unwrap();
    let blocs = ed.blocs();
    assert_eq!(blocs.len(), 1, "un paragraphe vide : {blocs:?}");
    assert!(blocs[0].text.is_empty());
    assert_eq!(blocs[0].genre, note36_core::modele::BlockType::Text);
    assert!(!ed.non_ecrite(), "rien à écrire sans frappe");
    banc.image(&mut v, vec![Event::Text("Idée".into())]);
    v.tout_enregistrer();
    v.attendre_ecritures();
    assert_eq!(texte_du_disque(&m, &t, &ids[0]), "Idée");
}

/// Page supprimée ailleurs puis recréée (D-046) : le bouton « Recréer la page » a pris le
/// clavier ; il revient au texte de la page recréée.
#[test]
fn page_recreee_reprend_le_clavier() {
    let (_d, m) = magasin("page-recreee");
    let t = Arc::new(Trousseau::nouveau());
    let (mut v, ids) = maison(&m, &t, &[("Recette", "Bonjour")]);
    let banc = Banc::new();
    banc.calme(&mut v);
    banc.image(&mut v, vec![Event::Text(" !".into())]);
    Operations::new(&m, &t)
        .supprimer(&ids[0], Origine::Application)
        .unwrap();
    v.rafraichir();
    banc.lacher_le_clavier();
    banc.calme(&mut v);
    v.editeur
        .as_mut()
        .unwrap()
        .choisir_suppression(ChoixSuppression::Recreer);
    v.relever_editeur();
    attendre(&banc, &mut v);
    assert_ne!(v.editeur.as_ref().unwrap().id(), ids[0]);
    assert!(banc.page_a_le_clavier(&mut v));
}

// ------------------------------------------------------------------ défauts 2 et 3 : clavier

/// Page « Cuisine » ouverte, clavier dans la page, curseur en fin de texte.
fn page_au_clavier(nom: &str) -> (Dossier, VueComplete, Banc) {
    let (d, m) = magasin(nom);
    let t = Arc::new(Trousseau::nouveau());
    let (mut v, _) = maison(&m, &t, &[("Cuisine", "Carrelage")]);
    let banc = Banc::new();
    banc.calme(&mut v);
    assert!(banc.page_a_le_clavier(&mut v));
    if let Some(ed) = v.editeur.as_mut() {
        ed.redaction_mut().edition.fin(false, true);
    }
    (d, v, banc)
}

/// Alt+F, Alt+M, Alt+A, Alt+E ouvrent le menu ☰ sans taper la lettre dans la page.
#[test]
fn alt_lettre_ouvre_le_menu_sans_ecrire_la_lettre() {
    let (_d, mut v, banc) = page_au_clavier("alt-lettre");
    let cas = [
        (Key::F, "f", "Rechercher partout…"),
        (Key::M, "m", "Renommer la page…"),
        (Key::A, "a", "Couleurs…"),
        (Key::E, "e", "Nouveautés"),
    ];
    for (lettre, texte, element) in cas {
        banc.image_modifiee(
            &mut v,
            vec![touche(lettre, lettre, Modifiers::ALT), Event::Text(texte.into())],
            Modifiers::ALT,
        );
        // Le menu s'ouvre en quelques images (mesure, puis sous-menu).
        let peint = banc.calme(&mut v);
        assert!(peint.contient(element), "Alt+{lettre:?} ouvre son menu");
        assert_eq!(
            texte_de_la_page(&v),
            "Carrelage",
            "Alt+{lettre:?} n'écrit pas « {texte} »"
        );
        // Échap referme le menu ; le clavier revient à la page.
        banc.image(&mut v, vec![touche(Key::Escape, Key::Escape, Modifiers::NONE)]);
        banc.calme(&mut v);
        if let Some(ed) = v.editeur.as_mut() {
            ed.redaction_mut().demander_focus();
        }
        banc.calme(&mut v);
    }
}

/// AltGr (clavier français) : winit retire Ctrl et Alt quand AltGr est enfoncée ; egui-winit
/// envoie la touche sans modificateur puis le caractère : tout s'écrit dans la page, aucun menu
/// ne s'ouvre. Ctrl+Alt gauches (sans AltGr) : egui-winit ne transmet aucun texte (il l'écarte
/// dès que Ctrl est enfoncé) ; rien ne s'écrit ni ne s'ouvre.
#[test]
fn altgr_ecrit_euro_arobase_diese_accolade() {
    let (_d, mut v, banc) = page_au_clavier("altgr");
    let frappes = [
        (Key::E, Key::E, "€"),
        (Key::Num0, Key::Num0, "@"),
        (Key::Num3, Key::Num3, "#"),
        (Key::OpenCurlyBracket, Key::Num4, "{"),
    ];
    for (logique, physique, texte) in frappes {
        banc.image(
            &mut v,
            vec![
                touche(logique, physique, Modifiers::NONE),
                Event::Text(texte.into()),
            ],
        );
    }
    let peint = banc.image(&mut v, vec![]);
    assert_eq!(texte_de_la_page(&v), "Carrelage€@#{");
    assert!(!peint.contient("Nouveautés"), "aucun menu ouvert");
    let ctrl_alt = Modifiers::CTRL.plus(Modifiers::ALT);
    banc.image_modifiee(&mut v, vec![touche(Key::E, Key::E, ctrl_alt)], ctrl_alt);
    let peint = banc.image(&mut v, vec![]);
    assert!(!peint.contient("Nouveautés"), "Ctrl+Alt+E n'ouvre pas Aide");
    assert_eq!(texte_de_la_page(&v), "Carrelage€@#{");
}

// ------------------------------------------------------------------ défaut 4 : Entrée, Échap

fn titres_des_portefeuilles(m: &Magasin) -> Vec<String> {
    let mut titres: Vec<String> = m
        .lire()
        .unwrap()
        .iter()
        .filter(|i| i.parent_id.is_none() && i.est_dossier())
        .map(|i| i.title.clone())
        .collect();
    titres.sort();
    titres
}

fn taper_puis(banc: &Banc, v: &mut VueComplete, texte: &str, fin: Key) {
    banc.image(v, vec![Event::Text(texte.into())]);
    banc.image(v, vec![touche(fin, fin, Modifiers::NONE)]);
}

/// Nouveau portefeuille, renommer la page, nouvelle section : Entrée valide, Échap annule ; à
/// l'ouverture tout le texte est choisi (le nom tapé remplace l'ancien).
#[test]
fn entree_valide_et_echap_annule_les_petites_fenetres() {
    let (_d, m) = magasin("fenetres");
    let t = Arc::new(Trousseau::nouveau());
    let (mut v, ids) = maison(&m, &t, &[("Cuisine", "Carrelage")]);
    let banc = Banc::new();
    banc.calme(&mut v);

    // Renommer la page : Échap ne change rien ; Entrée écrit le nom tapé à la place de l'ancien.
    let renommer = |v: &mut VueComplete| {
        v.appliquer(Action::DemanderRenommage {
            id: ids[0].clone(),
            titre: "Cuisine".into(),
        });
        banc.calme(v);
    };
    renommer(&mut v);
    taper_puis(&banc, &mut v, "Salle de bains", Key::Escape);
    attendre(&banc, &mut v);
    assert_eq!(item(&m, &ids[0]).title, "Cuisine");
    renommer(&mut v);
    taper_puis(&banc, &mut v, "Salle de bains", Key::Enter);
    attendre(&banc, &mut v);
    assert_eq!(item(&m, &ids[0]).title, "Salle de bains");
    // Le clavier revient à la page renommée.
    assert!(banc.page_a_le_clavier(&mut v));

    // Nouvelle section : proposée au renommage, Entrée valide.
    v.appliquer(Action::NouvelleSection);
    attendre(&banc, &mut v);
    let Some(Dialogue::Renommer { id: section, .. }) = v.dialogue.clone() else {
        panic!("section proposée au renommage")
    };
    taper_puis(&banc, &mut v, "Peinture", Key::Enter);
    attendre(&banc, &mut v);
    assert!(v.dialogue.is_none());
    assert_eq!(item(&m, &section).title, "Peinture");
    // Nouveau portefeuille : Échap annule, Entrée crée.
    v.appliquer(Action::DemanderNouveauPortefeuille);
    banc.calme(&mut v);
    taper_puis(&banc, &mut v, "Jardin", Key::Escape);
    assert!(v.dialogue.is_none(), "Échap ferme la fenêtre");
    attendre(&banc, &mut v);
    assert_eq!(titres_des_portefeuilles(&m), ["Maison"]);
    v.appliquer(Action::DemanderNouveauPortefeuille);
    banc.calme(&mut v);
    taper_puis(&banc, &mut v, "Jardin", Key::Enter);
    assert!(v.dialogue.is_none(), "Entrée valide");
    attendre(&banc, &mut v);
    assert_eq!(titres_des_portefeuilles(&m), ["Jardin", "Maison"]);
    v.tout_enregistrer();
    v.attendre_ecritures();
}

// ------------------------------------------------------------------ défaut 6 : repère du focus

/// Après F6, l'élément qui a le focus clavier dans une colonne est entouré à la couleur
/// d'accent ; rien autour de la zone d'écriture de la page (son curseur suffit).
#[test]
fn repere_du_focus_apres_f6() {
    let (_d, mut v, banc) = page_au_clavier("repere");
    let accent = banc.theme.accent;
    let reperes = |peint: &Peint| -> Vec<Rect> {
        peint
            .contours
            .iter()
            .filter(|(_, s)| s.color == accent && s.width == panneaux::EPAISSEUR_REPERE)
            .map(|(r, _)| *r)
            .collect()
    };
    let peint = banc.calme(&mut v);
    assert!(reperes(&peint).is_empty(), "zone d'écriture : pas de repère");
    // F6 depuis la page : portefeuilles, puis onglets des sections, puis colonne des pages ; le
    // repère suit l'élément qui a le focus.
    for _ in 0..3 {
        banc.image(&mut v, vec![touche(Key::F6, Key::F6, Modifiers::NONE)]);
        let peint = banc.calme(&mut v);
        let focus = banc
            .ctx
            .memory(|mem| mem.focused())
            .and_then(|id| banc.ctx.read_response(id))
            .map(|r| r.interact_rect)
            .unwrap();
        let trouves = reperes(&peint);
        assert_eq!(trouves.len(), 1, "un repère : {trouves:?}");
        assert!(
            focus.expand(1.0).contains_rect(trouves[0]) && trouves[0].width() > focus.width() - 4.0,
            "autour de l'élément : {focus:?} / {:?}",
            trouves[0]
        );
    }
}

/// Un bouton (ruban, barre) qui a le focus a son repère ; un champ de saisie n'en a pas.
#[test]
fn repere_sur_un_bouton_pas_sur_un_champ() {
    let ctx = egui::Context::default();
    let accent = Prereglage::Sombre.theme(Mode::Complete).accent;
    let mut texte = String::from("Titre");
    // Une image : un bouton et un champ ; rend (repère peint, id du bouton, id du champ).
    let mut image = |focus: Option<egui::Id>| {
        if let Some(id) = focus {
            ctx.memory_mut(|m| m.request_focus(id));
        }
        let (mut rendu, mut bouton, mut champ) = (None, egui::Id::NULL, egui::Id::NULL);
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                bouton = ui.button("Gras").id;
                champ = ui.text_edit_singleline(&mut texte).id;
            });
            rendu = panneaux::peindre_repere_du_focus(ctx, accent, false);
        });
        (rendu, bouton, champ)
    };
    let (rendu, bouton, champ) = image(None);
    assert_eq!(rendu, None);
    assert!(
        image(Some(bouton)).0.is_some_and(|r| r.is_positive()),
        "bouton : repère"
    );
    assert_eq!(image(Some(champ)).0, None, "champ : pas de repère");
}

// ------------------------------------------------------------------ FR-127 : fenêtre étroite

/// Bords géométriques d'une forme (sans l'épaisseur des traits).
fn bords(forme: &egui::Shape) -> Option<Rect> {
    let r = match forme {
        egui::Shape::Rect(r) => r.rect,
        egui::Shape::LineSegment { points, .. } => Rect::from_two_pos(points[0], points[1]),
        egui::Shape::Path(p) => Rect::from_points(&p.points),
        egui::Shape::Circle(c) => Rect::from_center_size(c.center, egui::Vec2::splat(2.0 * c.radius)),
        egui::Shape::Text(t) => t.visual_bounding_rect(),
        egui::Shape::Mesh(m) => m.calc_bounds(),
        autre => autre.visual_bounding_rect(),
    };
    r.is_finite().then_some(r)
}

/// Formes d'une image de la vue complète à `largeur` × 320 points, chacune avec son rectangle
/// de découpe.
fn formes_a_largeur(banc: &Banc, v: &mut VueComplete, largeur: f32) -> Vec<(egui::Shape, Rect)> {
    let mut formes = Vec::new();
    for _ in 0..4 {
        let entree = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(largeur, 320.0))),
            ..egui::RawInput::default()
        };
        let theme = banc.theme;
        let sortie = banc.ctx.run(entree, |ctx| {
            egui::TopBottomPanel::top("barre").show(ctx, |ui| {
                ui.horizontal(|ui| v.barre_titre(ui, &theme));
            });
            v.afficher(ctx, &theme, &mut |_| {});
        });
        formes.clear();
        for c in sortie.shapes {
            let mut pile = vec![c.shape];
            while let Some(f) = pile.pop() {
                match f {
                    egui::Shape::Vec(v) => pile.extend(v),
                    f => formes.push((f, c.clip_rect)),
                }
            }
        }
    }
    formes
}

/// FR-127 : à la largeur minimale de la fenêtre (480 points) et un peu au-delà, aucune zone de
/// la vue complète ne dépasse : ni de la fenêtre, ni du panneau qui la porte (rien de coupé à
/// droite ou à gauche). La colonne des portefeuilles se replie d'elle-même faute de place (le
/// choix enregistré ne change pas, elle revient dans une fenêtre large) et la page garde au
/// moins `LARGEUR_PAGE_MIN` points. Avant FR-127, il restait 15 points à la page à 480 de large,
/// et son contenu sortait de son panneau.
#[test]
fn fenetre_etroite_aucune_zone_ne_depasse() {
    let (_d, m) = magasin("fenetre-etroite");
    let t = Arc::new(Trousseau::nouveau());
    let (mut v, _) = maison(
        &m,
        &t,
        &[(
            "Cuisine",
            "Carrelage et peinture des murs de la cuisine avant l’hiver",
        )],
    );
    let banc = Banc::new();
    assert!(!v.memoire.portefeuilles_replies);
    for zoom in [1.0_f32, 3.0] {
        crate::redaction::definir_zoom(&banc.ctx, zoom);
        for largeur in [crate::mode::TAILLE_MINIMALE.x, 500.0, 520.0, 700.0, 1200.0] {
            let formes = formes_a_largeur(&banc, &mut v, largeur);
            for (f, decoupe) in &formes {
                let Some(r) = bords(f) else { continue };
                // Hors de sa zone verticalement (texte défilé hors de la vue) : pas regardé.
                if r.height() <= 0.0 || r.max.y <= decoupe.min.y || r.min.y >= decoupe.max.y {
                    continue;
                }
                assert!(
                    r.min.x >= decoupe.min.x.max(0.0) - 1e-3 && r.max.x <= decoupe.max.x.min(largeur) + 1e-3,
                    "{zoom} à {largeur} : {f:?} ({r:?}) sort de {decoupe:?}"
                );
            }
            let largeur_de = |p: panneaux::Panneau| {
                let r = v
                    .reperes
                    .rect(p)
                    .unwrap_or_else(|| panic!("{largeur} : {p:?} absent"));
                assert!(
                    r.min.x >= 0.0 && r.max.x <= largeur,
                    "{largeur} : {p:?} hors de la fenêtre"
                );
                r.width()
            };
            let page = largeur_de(panneaux::Panneau::Page);
            assert!(
                page >= pages::LARGEUR_PAGE_MIN,
                "{zoom} à {largeur} : page de {page} points"
            );
            let portefeuilles = largeur_de(panneaux::Panneau::Portefeuilles);
            if largeur < 700.0 {
                assert_eq!(portefeuilles, LARGEUR_REPLIEE, "{largeur} : repliée");
            } else {
                assert!(
                    LARGEUR_PORTEFEUILLES.contains(&portefeuilles),
                    "{largeur} : dépliée ({portefeuilles})"
                );
            }
        }
    }
    crate::redaction::definir_zoom(&banc.ctx, 1.0);
    assert!(
        !v.memoire.portefeuilles_replies,
        "le choix enregistré n’a pas changé"
    );
}

/// FR-127 : le repli imposé dépend de la place, pas du choix enregistré ; la colonne des pages
/// se resserre pour laisser `LARGEUR_PAGE_MIN` à la page, sans descendre sous son minimum.
#[test]
fn repli_et_resserrement_selon_la_place() {
    use portefeuilles::repli_impose;
    assert!(repli_impose(480.0, 220.0));
    assert!(repli_impose(640.0, 220.0));
    assert!(!repli_impose(700.0, 220.0));
    assert!(!repli_impose(700.0, 1000.0), "largeur enregistrée bornée à 230");
    assert_eq!(pages::largeurs_permises(446.0), 230.0..=246.0);
    assert_eq!(pages::largeurs_permises(300.0), 230.0..=230.0);
    assert_eq!(pages::largeurs_permises(2000.0), LARGEUR_PAGES);
}
