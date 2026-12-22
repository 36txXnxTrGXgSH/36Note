//! Tests du menu clic droit (FR-137) : événements egui inventés (clic droit, Maj+F10, survol des
//! sous-menus, clic sur un élément), notes inventées. Le presse-papiers du poste n'est jamais
//! touché : la copie d'egui n'est qu'une commande de sortie, lue ici.

use egui::{
    CentralPanel, Context, Event, Frame, FullOutput, Key, Modifiers, OutputCommand, PointerButton, Pos2,
    RawInput, Rect, Shape, ViewportCommand, ViewportId, vec2,
};
use note36_core::lignes::{Document, Position};
use note36_core::modele::{Block, BlockType, ImageRef, TableData};

use super::super::image_vue::ActionImage;
use super::super::{Redaction, vue_page};
use super::prendre_recherche_partout;
use crate::mode::Mode;
use crate::theme::{Prereglage, Theme};

const LARGEUR: f32 = 900.0;
const HAUTEUR: f32 = 700.0;

fn bloc(texte: &str, genre: BlockType) -> Block {
    Block {
        text: texte.to_owned(),
        genre,
        ..Block::default()
    }
}

/// Une zone, son contexte et l'horloge simulée.
struct Banc {
    ctx: Context,
    r: Redaction,
    theme: Theme,
    temps: f64,
    /// Dernière sortie (formes et commandes).
    sortie: Option<FullOutput>,
}

impl Banc {
    fn rapide(blocs: Vec<Block>) -> Self {
        let mut b = Banc {
            ctx: Context::default(),
            r: Redaction::new(Document::depuis_blocs(blocs)),
            theme: Prereglage::Sombre.theme(Mode::Rapide),
            temps: 0.0,
            sortie: None,
        };
        b.image(vec![]);
        b.image(vec![]);
        b
    }

    fn page(blocs: Vec<Block>) -> Self {
        let mut b = Banc {
            ctx: Context::default(),
            r: Redaction::en_page(
                Document::depuis_blocs(blocs),
                vue_page::EnTete {
                    titre: "Page inventée".to_owned(),
                    info: "lundi 21 décembre 2026".to_owned(),
                    saisie: None,
                    valide: None,
                },
            ),
            theme: Prereglage::Sombre.theme(Mode::Complete),
            temps: 0.0,
            sortie: None,
        };
        b.image(vec![]);
        b.image(vec![]);
        b
    }

    fn image_avec(&mut self, events: Vec<Event>, modifiers: Modifiers) -> &FullOutput {
        self.temps += 0.1;
        let entree = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(LARGEUR, HAUTEUR))),
            events,
            modifiers,
            time: Some(self.temps),
            ..Default::default()
        };
        let (r, t) = (&mut self.r, &self.theme);
        let page = r.page.is_some();
        let sortie = self.ctx.run(entree, |ctx| {
            CentralPanel::default().frame(Frame::NONE).show(ctx, |ui| {
                if page {
                    r.afficher_page(ui, t, None);
                } else {
                    r.afficher(ui, t);
                }
            });
        });
        self.sortie.insert(sortie)
    }

    fn image(&mut self, events: Vec<Event>) -> &FullOutput {
        self.image_avec(events, Modifiers::NONE)
    }

    /// Textes peints à la dernière image, avec leur coin haut gauche.
    fn textes(&self) -> Vec<(String, Pos2)> {
        let mut sortie = Vec::new();
        fn aplatir(f: &Shape, sortie: &mut Vec<(String, Pos2)>) {
            match f {
                Shape::Vec(v) => v.iter().for_each(|f| aplatir(f, sortie)),
                Shape::Text(t) => sortie.push((t.galley.job.text.clone(), t.pos)),
                _ => {}
            }
        }
        if let Some(s) = &self.sortie {
            for c in &s.shapes {
                aplatir(&c.shape, &mut sortie);
            }
        }
        sortie
    }

    fn position(&self, texte: &str) -> Option<Pos2> {
        self.textes()
            .into_iter()
            .find(|(t, _)| t == texte)
            .map(|(_, p)| p + vec2(4.0, 6.0))
    }

    fn montre(&self, texte: &str) -> bool {
        self.position(texte).is_some()
    }

    /// Point dans la ligne `ligne` du texte, à `x` (rangées de 22 px sous 4 px de marge).
    fn point_ligne(&self, ligne: usize, x: f32) -> Pos2 {
        let haut = if self.r.page.is_some() {
            vue_page::hauteur_en_tete(1.0) + 12.0
        } else {
            4.0
        };
        Pos2::new(x, haut + 22.0 * ligne as f32 + 11.0)
    }

    fn bouton(pos: Pos2, button: PointerButton, pressed: bool) -> Event {
        Event::PointerButton {
            pos,
            button,
            pressed,
            modifiers: Modifiers::NONE,
        }
    }

    /// Clic droit en `pos` (appui puis relâchement), puis une image pour poser le menu.
    fn clic_droit(&mut self, pos: Pos2) {
        self.image(vec![
            Event::PointerMoved(pos),
            Self::bouton(pos, PointerButton::Secondary, true),
        ]);
        self.image(vec![Self::bouton(pos, PointerButton::Secondary, false)]);
        self.image(vec![]);
    }

    /// Survole l'élément `texte` (ouvre son sous-menu).
    fn survoler(&mut self, texte: &str) {
        let Some(p) = self.position(texte) else {
            panic!("« {texte} » absent : {:?}", self.textes())
        };
        self.image(vec![Event::PointerMoved(p)]);
        self.image(vec![Event::PointerMoved(p)]);
    }

    /// Clique l'élément `texte` du menu ; rend la sortie de l'image du clic.
    fn cliquer(&mut self, texte: &str) -> FullOutput {
        let Some(p) = self.position(texte) else {
            panic!("« {texte} » absent : {:?}", self.textes())
        };
        self.image(vec![Event::PointerMoved(p)]);
        self.image(vec![Self::bouton(p, PointerButton::Primary, true)]);
        let sortie = self
            .image(vec![Self::bouton(p, PointerButton::Primary, false)])
            .clone();
        self.image(vec![]);
        sortie
    }

    fn touche(&mut self, key: Key, modifiers: Modifiers) {
        self.image_avec(
            vec![Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers,
            }],
            modifiers,
        );
        self.image(vec![]);
    }

    fn annuler(&mut self) {
        self.touche(Key::Z, Modifiers::COMMAND);
    }

    fn lignes(&self) -> Vec<String> {
        (0..self.r.edition.nb_lignes())
            .map(|n| {
                self.r
                    .edition
                    .doc
                    .texte(n)
                    .map_or(String::new(), |(t, _)| t.to_owned())
            })
            .collect()
    }

    fn selectionner(&mut self, a: Position, b: Position) {
        self.r.edition.ancre = Some(a);
        self.r.edition.curseur = b;
    }
}

fn copies(sortie: &FullOutput) -> Vec<String> {
    sortie
        .platform_output
        .commands
        .iter()
        .filter_map(|c| match c {
            OutputCommand::CopyText(t) => Some(t.clone()),
            _ => None,
        })
        .collect()
}

fn commandes_fenetre(sortie: &FullOutput) -> Vec<ViewportCommand> {
    sortie
        .viewport_output
        .get(&ViewportId::ROOT)
        .map_or_else(Vec::new, |v| v.commands.clone())
}

fn note_de_courses() -> Banc {
    Banc::rapide(vec![bloc(
        "Courses\npoire\nabricot\nbonjour le monde\npomme",
        BlockType::Text,
    )])
}

/// Critère 1 : le menu s'ouvre au pointeur, sans perdre la sélection ; Échap le ferme.
#[test]
fn clic_droit_ouvre_le_menu_sans_perdre_la_selection() {
    let mut b = note_de_courses();
    b.selectionner(Position::new(3, 0), Position::new(3, 7));
    let ici = b.point_ligne(1, 300.0);
    b.clic_droit(ici);
    assert!(b.montre("Couper"), "menu ouvert : {:?}", b.textes());
    assert_eq!(
        b.r.edition.selection(),
        Some((Position::new(3, 0), Position::new(3, 7))),
        "sélection gardée"
    );
    // Au pointeur : le premier élément est juste sous lui.
    let annuler = b.position("Annuler").unwrap_or(Pos2::ZERO);
    assert!((annuler.x - ici.x).abs() < 40.0 && annuler.y > ici.y && annuler.y < ici.y + 40.0);
    for libelle in [
        "Annuler",
        "Rétablir",
        "Couper",
        "Copier",
        "Coller",
        "Coller sans mise en forme",
        "Supprimer",
        "Tout sélectionner",
        "Casse",
        "Lignes",
        "Insérer",
        "Rechercher «\u{a0}bonjour\u{a0}» dans toutes les notes",
        "Copier comme Markdown",
        "Copier en texte brut",
        "Sélection\u{a0}: 1 mot · 7 caractères",
        // Raccourcis à droite, ceux de `menus::TABLE`.
        "Ctrl+Z",
        "Ctrl+Y, Ctrl+Maj+Z",
        "Ctrl+X",
        "Ctrl+C",
        "Ctrl+V",
        "Ctrl+Maj+V",
        "Suppr",
        "Ctrl+A",
    ] {
        assert!(b.montre(libelle), "« {libelle} » absent : {:?}", b.textes());
    }
    assert!(!b.montre("Ouvrir le lien"), "pas de lien ici");
    b.touche(Key::Escape, Modifiers::NONE);
    assert!(!b.montre("Couper"), "Échap ferme le menu");
    assert!(b.r.edition.selection().is_some());
}

/// Sans sélection, le clic droit pose le curseur au point cliqué ; la frappe ne va pas au texte
/// tant que le menu est ouvert ; un clic ailleurs le ferme.
#[test]
fn sans_selection_le_curseur_va_au_point_clique() {
    let mut b = note_de_courses();
    b.clic_droit(b.point_ligne(2, 120.0));
    assert_eq!(b.r.edition.curseur.ligne, 2);
    assert!(b.r.edition.selection().is_none());
    assert!(b.montre("Copier comme Markdown"));
    b.image(vec![Event::Text("x".into())]);
    assert_eq!(b.lignes()[2], "abricot", "rien tapé sous le menu");
    let ailleurs = b.point_ligne(4, 600.0);
    b.image(vec![Event::PointerMoved(ailleurs)]);
    b.image(vec![Banc::bouton(ailleurs, PointerButton::Primary, true)]);
    b.image(vec![Banc::bouton(ailleurs, PointerButton::Primary, false)]);
    b.image(vec![]);
    assert!(!b.montre("Copier comme Markdown"), "fermé par un clic ailleurs");
}

/// Maj+F10 ouvre le menu au curseur (la touche Menu n'arrive pas jusqu'à egui).
#[test]
fn maj_f10_ouvre_le_menu_au_curseur() {
    let mut b = note_de_courses();
    b.r.edition.curseur = Position::new(1, 2);
    b.image(vec![]);
    b.touche(Key::F10, Modifiers::SHIFT);
    assert!(b.montre("Tout sélectionner"), "{:?}", b.textes());
    let annuler = b.position("Annuler").unwrap_or(Pos2::ZERO);
    assert!(annuler.y > b.point_ligne(1, 0.0).y, "sous le curseur");
    // F10 seul ou Ctrl+Maj+F10 : rien.
    b.touche(Key::Escape, Modifiers::NONE);
    b.touche(Key::F10, Modifiers::NONE);
    b.touche(Key::F10, Modifiers::SHIFT | Modifiers::COMMAND);
    assert!(!b.montre("Tout sélectionner"));
}

/// Annuler, Rétablir, Couper, Copier, Coller, Coller sans mise en forme, Supprimer, Tout
/// sélectionner.
#[test]
fn actions_classiques() {
    let mut b = note_de_courses();
    b.r.edition.curseur = Position::new(1, 5);
    b.image(vec![Event::Text("s".into())]);
    assert_eq!(b.lignes()[1], "poires");
    b.clic_droit(b.point_ligne(1, 300.0));
    b.cliquer("Annuler");
    assert_eq!(b.lignes()[1], "poire");
    b.clic_droit(b.point_ligne(1, 300.0));
    b.cliquer("Rétablir");
    assert_eq!(b.lignes()[1], "poires");

    // Couper / Copier / Coller passent par le presse-papiers du système (commande de fenêtre),
    // qui renvoie l'événement correspondant.
    b.selectionner(Position::new(3, 0), Position::new(3, 7));
    b.clic_droit(b.point_ligne(3, 400.0));
    let s = b.cliquer("Copier");
    assert!(commandes_fenetre(&s).contains(&ViewportCommand::RequestCopy));
    b.clic_droit(b.point_ligne(3, 400.0));
    let s = b.cliquer("Couper");
    assert!(commandes_fenetre(&s).contains(&ViewportCommand::RequestCut));
    let s = b.image(vec![Event::Cut]).clone();
    assert_eq!(copies(&s), ["bonjour"]);
    assert_eq!(b.lignes()[3], " le monde");
    // Sans sélection, le clic droit pose le curseur : au début de la ligne.
    b.clic_droit(b.point_ligne(3, 53.0));
    assert_eq!(b.r.edition.curseur, Position::new(3, 0));
    let s = b.cliquer("Coller");
    assert!(commandes_fenetre(&s).contains(&ViewportCommand::RequestPaste));
    b.image(vec![Event::Paste("salut".into())]);
    assert_eq!(b.lignes()[3], "salut le monde");
    b.clic_droit(b.point_ligne(3, 400.0));
    let s = b.cliquer("Coller sans mise en forme");
    assert!(commandes_fenetre(&s).contains(&ViewportCommand::RequestPaste));

    // Supprimer : la sélection seule, en une étape.
    b.selectionner(Position::new(3, 5), Position::new(3, 8));
    b.clic_droit(b.point_ligne(3, 400.0));
    b.cliquer("Supprimer");
    assert_eq!(b.lignes()[3], "salut monde");
    b.annuler();
    assert_eq!(b.lignes()[3], "salut le monde");

    b.r.edition.ancre = None;
    b.clic_droit(b.point_ligne(2, 400.0));
    b.cliquer("Tout sélectionner");
    assert_eq!(
        b.r.edition.selection(),
        Some((Position::new(0, 0), Position::new(4, 5)))
    );
}

/// Sans sélection : Couper, Copier et Supprimer grisés (un clic ne fait rien).
#[test]
fn elements_grises_sans_selection() {
    let mut b = note_de_courses();
    b.clic_droit(b.point_ligne(1, 300.0));
    let s = b.cliquer("Couper");
    assert!(!commandes_fenetre(&s).contains(&ViewportCommand::RequestCut));
    b.clic_droit(b.point_ligne(1, 300.0));
    b.cliquer("Supprimer");
    assert_eq!(b.lignes()[1], "poire");
    // Rien à annuler encore : Annuler grisé.
    b.clic_droit(b.point_ligne(1, 300.0));
    b.cliquer("Annuler");
    assert_eq!(b.lignes().len(), 5);
}

/// Casse › … : sur la sélection, sinon la ligne du curseur ; Ctrl+Z en une étape.
#[test]
fn casse_par_le_sous_menu() {
    let mut b = note_de_courses();
    b.selectionner(Position::new(3, 0), Position::new(3, 7));
    for (casse, attendu) in [
        ("MAJUSCULES", "BONJOUR le monde"),
        ("Chaque Mot En Capitale", "Bonjour le monde"),
        ("minuscules", "bonjour le monde"),
    ] {
        b.clic_droit(b.point_ligne(3, 400.0));
        b.survoler("Casse");
        b.cliquer(casse);
        assert_eq!(b.lignes()[3], attendu, "{casse}");
        assert!(b.r.edition.selection().is_some(), "sélection gardée");
    }
    b.annuler();
    assert_eq!(b.lignes()[3], "Bonjour le monde", "une étape par choix");
    // Sans sélection : toute la ligne du curseur.
    b.r.edition.ancre = None;
    b.clic_droit(b.point_ligne(3, 400.0));
    b.survoler("Casse");
    b.cliquer("Majuscule en début de phrase");
    assert_eq!(b.lignes()[3], "Bonjour le monde");
    b.clic_droit(b.point_ligne(2, 400.0));
    b.survoler("Casse");
    b.cliquer("MAJUSCULES");
    assert_eq!(b.lignes()[2], "ABRICOT");
    b.annuler();
    assert_eq!(b.lignes()[2], "abricot");
}

/// Lignes › … : dupliquer, monter, descendre, trier, doublons, lignes vides, inverser ; chaque
/// fois une étape d'annulation.
#[test]
fn lignes_par_le_sous_menu() {
    let mut b = Banc::rapide(vec![bloc(
        "Courses\npoire\n\nabricot\npoire\nÉté",
        BlockType::Text,
    )]);
    let avant = b.lignes();
    // Une seule ligne visée : le tri est grisé.
    b.clic_droit(b.point_ligne(1, 300.0));
    b.survoler("Lignes");
    b.cliquer("Trier de A à Z");
    assert_eq!(b.lignes(), avant);
    // Le titre ne se trie pas avec le corps.
    b.selectionner(Position::new(0, 0), Position::new(5, 3));
    for (choix, attendu) in [
        (
            "Trier de A à Z",
            vec!["Courses", "", "abricot", "Été", "poire", "poire"],
        ),
        (
            "Supprimer les lignes vides",
            vec!["Courses", "abricot", "Été", "poire", "poire"],
        ),
        (
            "Trier de Z à A",
            vec!["Courses", "poire", "poire", "Été", "abricot"],
        ),
        (
            "Supprimer les lignes en double",
            vec!["Courses", "poire", "Été", "abricot"],
        ),
        ("Inverser l’ordre", vec!["Courses", "abricot", "Été", "poire"]),
    ] {
        let avant = b.lignes();
        b.clic_droit(b.point_ligne(1, 300.0));
        b.survoler("Lignes");
        b.cliquer(choix);
        assert_eq!(b.lignes(), attendu, "{choix}");
        b.annuler();
        assert_eq!(b.lignes(), avant, "{choix} : annulé en une étape");
        b.touche(Key::Y, Modifiers::COMMAND);
        assert_eq!(b.lignes(), attendu, "{choix} : rétabli");
        // La sélection couvre les lignes restantes pour le choix suivant.
        let fin = b.lignes().len() - 1;
        b.selectionner(Position::new(0, 0), Position::new(fin, b.r.edition.longueur(fin)));
    }
    b.r.edition.ancre = None;
    b.r.edition.curseur = Position::new(2, 0);
    b.clic_droit(b.point_ligne(2, 300.0));
    b.survoler("Lignes");
    b.cliquer("Dupliquer la ligne");
    assert_eq!(b.lignes(), ["Courses", "abricot", "Été", "Été", "poire"]);
    b.clic_droit(b.point_ligne(3, 300.0));
    b.survoler("Lignes");
    b.cliquer("Descendre la ligne");
    assert_eq!(b.lignes(), ["Courses", "abricot", "Été", "poire", "Été"]);
    b.clic_droit(b.point_ligne(4, 300.0));
    b.survoler("Lignes");
    b.cliquer("Monter la ligne");
    assert_eq!(b.lignes(), ["Courses", "abricot", "Été", "Été", "poire"]);
    b.annuler();
    assert_eq!(b.lignes(), ["Courses", "abricot", "Été", "poire", "Été"]);
}

/// Insérer › Date et heure, Case à cocher (puis cocher, décocher), Ligne de séparation.
#[test]
fn inserer_par_le_sous_menu() {
    let mut b = Banc::rapide(vec![bloc("Courses\nlait", BlockType::Text)]);
    b.clic_droit(b.point_ligne(1, 300.0));
    b.survoler("Insérer");
    b.cliquer("Case à cocher");
    assert_eq!(b.lignes()[1], "\u{2610} lait");
    b.clic_droit(b.point_ligne(1, 300.0));
    b.survoler("Insérer");
    b.cliquer("Cocher la case");
    assert_eq!(b.lignes()[1], "\u{2611} lait");
    b.clic_droit(b.point_ligne(1, 300.0));
    b.survoler("Insérer");
    b.cliquer("Décocher la case");
    assert_eq!(b.lignes()[1], "\u{2610} lait");
    b.annuler();
    assert_eq!(b.lignes()[1], "\u{2611} lait", "une étape");

    b.clic_droit(b.point_ligne(1, 300.0));
    b.survoler("Insérer");
    b.cliquer("Ligne de séparation");
    let traits: String = std::iter::repeat_n('\u{2014}', 30).collect();
    assert_eq!(b.lignes()[2], traits);
    assert_eq!(b.lignes().len(), 4);
    b.annuler();
    assert_eq!(b.lignes().len(), 2, "une étape");

    b.r.edition.curseur = Position::new(1, 0);
    b.clic_droit(b.point_ligne(1, 5.0 + 40.0));
    b.survoler("Insérer");
    b.cliquer("Insérer la date et l’heure");
    let ligne = b.lignes()[1].clone();
    let date: Vec<char> = ligne.chars().take(16).collect();
    assert!(
        date.len() == 16 && date[2] == '/' && date[5] == '/' && date[13] == ':',
        "jj/MM/aaaa HH:mm attendu : {ligne}"
    );
    b.annuler();
    assert_eq!(b.lignes()[1], "\u{2611} lait");
}

/// Rechercher « … » dans toutes les notes, Copier comme Markdown, Copier en texte brut.
#[test]
fn recherche_et_copies() {
    let mut gras = bloc("Courses\npain complet\nlait", BlockType::Text);
    gras.spans = vec![note36_core::modele::StyleSpan {
        bold: true,
        ..note36_core::modele::StyleSpan::nouvelle(8, 12)
    }];
    let mut b = Banc::rapide(vec![gras]);
    b.selectionner(Position::new(1, 0), Position::new(1, 4));
    b.clic_droit(b.point_ligne(1, 300.0));
    b.cliquer("Rechercher «\u{a0}pain\u{a0}» dans toutes les notes");
    assert_eq!(prendre_recherche_partout(&b.ctx).as_deref(), Some("pain"));
    assert_eq!(prendre_recherche_partout(&b.ctx), None, "prise une fois");

    b.selectionner(Position::new(1, 0), Position::new(2, 4));
    b.clic_droit(b.point_ligne(1, 300.0));
    let s = b.cliquer("Copier comme Markdown");
    assert_eq!(copies(&s), ["**pain** complet\nlait"]);
    b.clic_droit(b.point_ligne(1, 300.0));
    let s = b.cliquer("Copier en texte brut");
    assert_eq!(copies(&s), ["pain complet\nlait"]);
    assert_eq!(b.lignes(), ["Courses", "pain complet", "lait"], "rien modifié");
    // Une recherche longue est coupée dans le libellé.
    assert_eq!(
        super::libelle_recherche(Some("une recherche bien trop longue pour le menu")),
        "Rechercher «\u{a0}une recherche bien trop…\u{a0}» dans toutes les notes"
    );
}

/// Sur un lien : Ouvrir le lien (navigateur du système), Copier l'adresse du lien.
#[test]
fn sur_un_lien() {
    let mut b = Banc::rapide(vec![bloc("Liens\nvoir https://exemple.fr ici", BlockType::Text)]);
    // Le lien commence à la colonne 5 : vers la colonne 10, à ~8 px par caractère.
    let lien = b
        .textes()
        .into_iter()
        .find(|(t, _)| t.contains("exemple.fr"))
        .map(|(_, p)| p)
        .unwrap_or(Pos2::ZERO);
    let sur_le_lien = lien + vec2(8.0 * 10.5, 8.0);
    b.clic_droit(sur_le_lien);
    assert!(b.montre("Ouvrir le lien"), "{:?}", b.textes());
    let s = b.cliquer("Ouvrir le lien");
    let ouverts: Vec<String> = s
        .platform_output
        .commands
        .iter()
        .filter_map(|c| match c {
            OutputCommand::OpenUrl(u) => Some(u.url.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(ouverts, ["https://exemple.fr"]);
    b.clic_droit(sur_le_lien);
    let s = b.cliquer("Copier l’adresse du lien");
    assert_eq!(copies(&s), ["https://exemple.fr"]);
    // Hors du lien : pas d'entrées de lien.
    b.clic_droit(b.point_ligne(0, 300.0));
    assert!(!b.montre("Ouvrir le lien"));
}

/// Une cellule de tableau garde son propre menu (FR-036).
#[test]
fn une_cellule_garde_le_menu_du_tableau() {
    let mut b = Banc::rapide(vec![
        bloc("Tableau", BlockType::Text),
        Block {
            genre: BlockType::Table,
            table: Some(TableData {
                rows: vec![
                    vec!["Nom".into(), "Prix".into()],
                    vec!["pain".into(), "1,20".into()],
                ],
                header_row: true,
                ..TableData::de_taille(2, 2, true)
            }),
            ..Block::default()
        },
    ]);
    let cellule = b.position("pain").unwrap_or(Pos2::ZERO);
    b.clic_droit(cellule);
    assert!(b.montre("Ligne d’en-tête"), "menu du tableau : {:?}", b.textes());
    assert!(!b.montre("Copier comme Markdown"));
}

/// Bloc IMAGE inventé de 320 × 200.
fn bloc_image(id: &str) -> Block {
    Block {
        genre: BlockType::Image,
        image: Some(ImageRef {
            width: 320,
            height: 200,
            ..ImageRef::nouvelle(id, "")
        }),
        ..Block::default()
    }
}

/// Note rapide « Photo » (titre), une image, deux lignes ; le menu de l'image s'ouvre par
/// Maj+F10, le curseur sur sa ligne (FR-146).
fn note_avec_image() -> Banc {
    let mut b = Banc::rapide(vec![
        bloc("Photo", BlockType::Text),
        bloc_image("img-inventee"),
        bloc("sous l’image\nfin", BlockType::Text),
    ]);
    b.r.lignes_images = vec![1];
    b
}

impl Banc {
    /// Ouvre le menu de l'image de la ligne `n` (Maj+F10, curseur sur sa ligne).
    fn menu_image(&mut self, n: usize) {
        self.r.lignes_images = (0..self.r.edition.nb_lignes())
            .filter(|&l| self.r.image_de(l).is_some())
            .collect();
        self.r.edition.ancre = None;
        self.r.edition.curseur = Position::new(n, 0);
        self.touche(Key::F10, Modifiers::SHIFT);
    }

    fn largeur(&self, n: usize) -> Option<i32> {
        self.r.image_de(n).map(|i| i.largeur_pc)
    }

    fn ligne_image(&self) -> Option<usize> {
        (0..self.r.edition.nb_lignes()).find(|&n| self.r.image_de(n).is_some())
    }
}

/// FR-146 : le menu de l'image remplace celui du texte ; Copier l'image et Enregistrer l'image
/// sous… passent par le propriétaire de l'onglet qui traite les gestes d'images (FR-136),
/// grisés sans lui ni dossier de données.
#[test]
fn sur_une_image_d_une_note_rapide() {
    use super::super::menu_image::*;
    let mut b = note_avec_image();
    assert_eq!(b.r.ligne_image(1), Some(1));
    b.menu_image(1);
    for libelle in [
        COUPER,
        COPIER,
        SUPPRIMER,
        ENREGISTRER,
        TAILLE,
        PIVOTER,
        ALIGNER,
        MONTER,
        DESCENDRE,
        REMPLACER,
    ] {
        assert!(b.montre(libelle), "« {libelle} » : {:?}", b.textes());
    }
    assert!(!b.montre("Copier comme Markdown"), "pas le menu du texte");
    // Pied : dimensions et format (pas de fichier : pas de poids).
    assert!(
        b.montre("320\u{a0}×\u{a0}200\u{a0}pixels · JPEG"),
        "{:?}",
        b.textes()
    );
    assert_eq!(b.r.edition.atomiques_pris(), [1], "Maj+F10 choisit l'image");
    // Sans dossier de données ni propriétaire : rien n'est copié ; Enregistrer est grisé.
    let s = b.cliquer(ENREGISTRER);
    assert!(copies(&s).is_empty());
    assert!(b.r.action_image.is_none());
    assert!(
        b.r.focus_zone,
        "un clic sur un élément grisé rend le clavier au texte"
    );
    // Taille › Taille d'origine, en une étape d'annulation.
    assert_eq!(b.largeur(1), Some(0));
    b.menu_image(1);
    b.survoler(TAILLE);
    b.cliquer(ORIGINE);
    assert_eq!(
        b.largeur(1),
        Some(320),
        "un pixel de l'image pour un pixel de l'écran"
    );
    // 50 %, 200 % de l'origine ; Ajuster à la largeur visible ; Taille automatique.
    for (libelle, voulue) in [(MOITIE, Some(160)), (DOUBLE, Some(640)), (AUTOMATIQUE, Some(0))] {
        b.menu_image(1);
        b.survoler(TAILLE);
        b.cliquer(libelle);
        assert_eq!(b.largeur(1), voulue, "{libelle}");
    }
    b.menu_image(1);
    b.survoler(TAILLE);
    b.cliquer(AJUSTER);
    let visible = b.r.largeur_visible_images().round() as i32;
    assert!(visible > 300, "{visible}");
    assert_eq!(b.largeur(1), Some(visible), "largeur du texte visible");
    // Chaque taille est une étape : Ctrl+Z revient à l'automatique, puis 640, 160, 320, 0.
    for voulue in [0, 640, 160, 320, 0] {
        b.annuler();
        assert_eq!(b.largeur(1), Some(voulue));
    }
    // Onglet de note rapide (FR-136) : son propriétaire traite les gestes d'images.
    b.r.brancher_gestes_d_images();
    let attendue = b.r.image_de(1).cloned().expect("image");
    for (libelle, voulue) in [
        (COPIER, ActionImage::Copier(attendue.clone())),
        (ENREGISTRER, ActionImage::Enregistrer(attendue.clone())),
        (REMPLACER, ActionImage::Remplacer(attendue.clone())),
    ] {
        b.menu_image(1);
        let s = b.cliquer(libelle);
        assert!(copies(&s).is_empty(), "rien n'est décodé sur le fil d'interface");
        assert_eq!(b.r.action_image.take(), Some(voulue), "{libelle}");
    }
    for (libelle, quarts) in [(PIVOTER_GAUCHE, -1), (PIVOTER_DROITE, 1)] {
        b.menu_image(1);
        b.survoler(PIVOTER);
        b.cliquer(libelle);
        assert_eq!(
            b.r.action_image.take(),
            Some(ActionImage::Pivoter(attendue.clone(), quarts)),
            "{libelle}"
        );
    }
}

/// FR-146 : Couper (copie comme image puis efface), Supprimer, Aligner, Monter, Descendre :
/// chacun une étape d'annulation ; le titre reste en tête.
#[test]
fn couper_supprimer_aligner_deplacer_une_image() {
    use super::super::menu_image::*;
    let mut b = note_avec_image();
    b.r.brancher_gestes_d_images();
    let reference = b.r.image_de(1).cloned().expect("image");
    // Couper : la copie part par le propriétaire, l'image quitte la note.
    b.menu_image(1);
    b.cliquer(COUPER);
    assert_eq!(
        b.r.action_image.take(),
        Some(ActionImage::Copier(reference.clone()))
    );
    assert_eq!(b.ligne_image(), None, "coupée");
    b.annuler();
    assert_eq!(b.ligne_image(), Some(1), "Ctrl+Z la rend");
    // Supprimer.
    b.menu_image(1);
    b.cliquer(SUPPRIMER);
    assert_eq!(b.ligne_image(), None);
    assert!(b.r.action_image.is_none(), "rien n'est copié");
    b.annuler();
    assert_eq!(b.ligne_image(), Some(1));
    // Aligner › Au centre, puis À droite : `Block.alignement`, partagé avec Android.
    let alignement = |b: &Banc| b.r.edition.doc.ligne(1).and_then(|v| v.bloc.alignement.clone());
    for (libelle, voulu) in [(ALIGNER_CENTRE, Some("CENTRE")), (ALIGNER_DROITE, Some("DROITE"))] {
        b.menu_image(1);
        b.survoler(ALIGNER);
        b.cliquer(libelle);
        assert_eq!(alignement(&b).as_deref(), voulu, "{libelle}");
    }
    b.menu_image(1);
    b.survoler(ALIGNER);
    b.cliquer(ALIGNER_GAUCHE);
    assert_eq!(alignement(&b), None);
    b.annuler();
    assert_eq!(alignement(&b).as_deref(), Some("DROITE"), "une étape par choix");
    // Monter : grisé sous le titre ; Descendre : sous « sous l'image », puis Monter la rend.
    b.menu_image(1);
    b.cliquer(MONTER);
    assert_eq!(b.ligne_image(), Some(1), "jamais au-dessus du titre");
    b.menu_image(1);
    b.cliquer(DESCENDRE);
    assert_eq!(b.ligne_image(), Some(2));
    assert_eq!(b.lignes()[1], "sous l’image");
    assert_eq!(b.r.edition.atomiques_pris(), [2], "l'image reste choisie");
    b.menu_image(2);
    b.cliquer(MONTER);
    assert_eq!(b.ligne_image(), Some(1));
    b.annuler();
    assert_eq!(b.ligne_image(), Some(2), "une étape");
    assert_eq!(b.lignes()[0], "Photo", "le titre n'a pas bougé");
}

/// Clic droit sur l'image d'une page : le même menu (FR-146), l'image choisie.
#[test]
fn le_menu_de_l_image_dans_une_page() {
    use super::super::menu_image::*;
    let mut b = Banc::page(vec![
        bloc("Une page inventée", BlockType::Text),
        bloc_image("img-page"),
    ]);
    b.menu_image(1);
    for libelle in [
        COUPER,
        COPIER,
        SUPPRIMER,
        ENREGISTRER,
        TAILLE,
        PIVOTER,
        ALIGNER,
        REMPLACER,
    ] {
        assert!(b.montre(libelle), "« {libelle} » : {:?}", b.textes());
    }
    b.survoler(PIVOTER);
    b.cliquer(PIVOTER_DROITE);
    assert!(matches!(
        b.r.action_image.take(),
        Some(ActionImage::Pivoter(_, 1))
    ));
}

/// Vue complète : le même menu, mêmes libellés.
#[test]
fn le_meme_menu_dans_une_page() {
    let mut b = Banc::page(vec![bloc("Une page inventée\npour le menu", BlockType::Text)]);
    b.selectionner(Position::new(0, 4), Position::new(0, 8));
    b.clic_droit(b.point_ligne(0, 120.0));
    for libelle in [
        "Annuler",
        "Couper",
        "Coller sans mise en forme",
        "Casse",
        "Lignes",
        "Insérer",
        "Rechercher «\u{a0}page\u{a0}» dans toutes les notes",
        "Copier comme Markdown",
        "Sélection\u{a0}: 1 mot · 4 caractères",
    ] {
        assert!(b.montre(libelle), "« {libelle} » : {:?}", b.textes());
    }
    assert_eq!(
        b.r.edition.selection(),
        Some((Position::new(0, 4), Position::new(0, 8)))
    );
    b.survoler("Casse");
    b.cliquer("MAJUSCULES");
    assert_eq!(b.lignes()[0], "Une PAGE inventée");
    b.annuler();
    assert_eq!(b.lignes()[0], "Une page inventée");
}

/// Magasin de test (dossier temporaire) avec des notes inventées.
fn magasin(
    nom: &str,
) -> (
    crate::theme::tests_lisibilite::Dossier,
    std::sync::Arc<note36_core::magasin::Magasin>,
    Vec<String>,
) {
    use note36_core::magasin::{Emplacement, Magasin};
    use note36_core::operations::Operations;
    let chemin = std::env::temp_dir().join(format!("36note-test-fr137-{nom}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&chemin);
    std::fs::create_dir_all(&chemin).unwrap();
    let (m, _) = Magasin::ouvrir(Emplacement::dans(&chemin)).unwrap();
    let m = std::sync::Arc::new(m);
    let trousseau = note36_core::trousseau::Trousseau::nouveau();
    let ops = Operations::new(&m, &trousseau);
    let notes = vec![
        ops.creer_note_rapide("Courses\npain complet\nlait").unwrap(),
        ops.creer_note_rapide("Garage\nappeler lundi").unwrap(),
    ];
    let p = ops.creer_dossier(None, "Maison", 3).unwrap();
    ops.creer_note(
        Some(&p),
        "Boulangerie",
        0,
        note36_core::rapide::blocs_depuis_texte("Le pain du dimanche"),
    )
    .unwrap();
    (crate::theme::tests_lisibilite::Dossier(chemin), m, notes)
}

/// La recherche demandée par le menu ouvre la liste ▾ des notes rapides, requête posée.
#[test]
fn la_recherche_ouvre_la_liste_des_notes_rapides() {
    let (_d, m, notes) = magasin("liste");
    let mut s = crate::theme::tests_lisibilite::session(&m, &notes);
    let ctx = Context::default();
    let theme = Prereglage::Sombre.theme(Mode::Rapide);
    ctx.data_mut(|d| d.insert_temp(egui::Id::new(super::ID_RECHERCHE), "pain".to_owned()));
    let _ = ctx.run(RawInput::default(), |ctx| {
        CentralPanel::default().show(ctx, |ui| s.afficher_onglets(ui, &m, &theme));
    });
    assert!(s.barre.liste_ouverte);
    assert_eq!(s.barre.recherche, "pain");
    assert_eq!(
        s.barre.resultats.as_deref(),
        Some(&notes[..1]),
        "la note des courses"
    );
    assert_eq!(prendre_recherche_partout(&ctx), None, "demande prise");
}

/// Dans la vue complète, elle ouvre la recherche globale.
#[test]
fn la_recherche_ouvre_la_recherche_globale() {
    let (_d, m, _) = magasin("globale");
    let mut vue = crate::vue_complete::VueComplete::ouvrir(&m, crate::coffres_ui::nouveau_trousseau(), || {});
    let theme = Prereglage::Sombre.theme(Mode::Complete);
    let ctx = Context::default();
    ctx.data_mut(|d| d.insert_temp(egui::Id::new(super::ID_RECHERCHE), "pain".to_owned()));
    let mut textes = Vec::new();
    for _ in 0..3 {
        let sortie = ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1100.0, 720.0))),
                ..Default::default()
            },
            |ctx| vue.afficher(ctx, &theme, &mut |_| {}),
        );
        textes.clear();
        for c in sortie.shapes {
            if let Shape::Text(t) = c.shape {
                textes.push(t.galley.job.text.clone());
            }
        }
    }
    assert!(
        textes.iter().any(|t| t == "Rechercher dans toutes les notes"),
        "{textes:?}"
    );
    assert!(textes.iter().any(|t| t == "pain"), "requête posée : {textes:?}");
    assert!(textes.iter().any(|t| t == "Boulangerie"), "résultat : {textes:?}");
}

/// Captures PNG du menu ouvert pour un humain (variable `NOTE36_APERCUS` : dossier de sortie) ;
/// sans la variable, ne fait rien. Rendu hors écran (rastériseur logiciel de FR-134).
#[test]
fn apercus_menu_png() {
    use crate::theme::tests_lisibilite::{Rendu, rasteriser};
    let Some(dossier) = std::env::var_os("NOTE36_APERCUS").map(std::path::PathBuf::from) else {
        return;
    };
    std::fs::create_dir_all(&dossier).unwrap();
    /// Fichier, préréglage, page de la vue complète ?, blocs, sélection (début, curseur).
    type ScenePng = (&'static str, Prereglage, bool, Vec<Block>, (Position, Position));
    let scenes: [ScenePng; 3] = [
        (
            "fr137-note-rapide-selection-sombre.png",
            Prereglage::Sombre,
            false,
            vec![bloc(
                "Courses du samedi\nFarine T55\nBeurre doux\nPommes golden\nVoir https://exemple.fr/tarte",
                BlockType::Text,
            )],
            (Position::new(1, 0), Position::new(3, 13)),
        ),
        (
            "fr137-note-rapide-lien-clair.png",
            Prereglage::Clair,
            false,
            vec![bloc(
                "Idées d’article\nLes thèmes de couleur\nVoir https://exemple.fr/lisibilite",
                BlockType::Text,
            )],
            (Position::new(2, 12), Position::new(2, 12)),
        ),
        (
            "fr137-vue-complete-page-sepia.png",
            Prereglage::Sepia,
            true,
            vec![bloc(
                "La livraison est avancée au 12 janvier.\nÀ commander : 3 cartons",
                BlockType::Text,
            )],
            (Position::new(0, 3), Position::new(0, 12)),
        ),
    ];
    for (nom, prereglage, page, blocs, (a, b)) in scenes {
        let mode = if page { Mode::Complete } else { Mode::Rapide };
        let theme = prereglage.theme(mode);
        let mut r = if page {
            Redaction::en_page(
                Document::depuis_blocs(blocs),
                vue_page::EnTete {
                    titre: "Planning de livraison".to_owned(),
                    info: "lundi 21 décembre 2026".to_owned(),
                    saisie: None,
                    valide: None,
                },
            )
        } else {
            Redaction::new(Document::depuis_blocs(blocs))
        };
        r.edition.ancre = (a != b).then_some(a);
        r.edition.curseur = b;
        let mut rendu = Rendu::nouveau();
        // Couleurs de l'application (menus compris), comme au démarrage.
        crate::theme::appliquer(&theme, &rendu.ctx);
        let zone = std::cell::Cell::new(egui::Id::NULL);
        let dessiner = |rendu: &mut Rendu, r: &mut Redaction| {
            rendu.image(|ctx| {
                CentralPanel::default().frame(Frame::NONE).show(ctx, |ui| {
                    ui.painter().rect_filled(ui.max_rect(), 0.0, theme.fond);
                    zone.set(Redaction::id(ui));
                    if page {
                        r.afficher_page(ui, &theme, None);
                    } else {
                        r.afficher(ui, &theme);
                    }
                });
            })
        };
        dessiner(&mut rendu, &mut r);
        // Le menu s'ouvre comme par Maj+F10 (au curseur) : l'horloge simulée n'a pas de souris.
        let id = super::id_menu(zone.get());
        let lien = (!page && a == b).then(|| "https://exemple.fr/lisibilite".to_owned());
        rendu.ctx.data_mut(|d| {
            d.insert_temp(
                id,
                super::Cible {
                    ou: Pos2::new(if page { 260.0 } else { 160.0 }, if page { 150.0 } else { 90.0 }),
                    lien,
                    ..Default::default()
                },
            )
        });
        egui::Popup::open_id(&rendu.ctx, id);
        let mut sortie = dessiner(&mut rendu, &mut r);
        for _ in 0..2 {
            sortie = dessiner(&mut rendu, &mut r);
        }
        assert!(
            sortie
                .shapes
                .iter()
                .any(|c| matches!(&c.shape, Shape::Text(t) if t.galley.job.text == "Copier comme Markdown")),
            "{nom} : menu absent"
        );
        rasteriser(&rendu, &sortie, theme.fond)
            .save(dossier.join(nom))
            .unwrap();
    }
}

/// Revue de FR-137 : dans une note protégée, « Enregistrer l'image sous… » prévient que le
/// fichier sera écrit en clair (infobulle du menu ; le titre de la boîte d'enregistrement aussi,
/// test de `page/insertion.rs`), comme l'export Markdown (FR-093).
#[test]
fn enregistrer_l_image_d_une_note_protegee_previent() {
    use super::super::image_vue::IMAGE_EN_CLAIR;
    let image = Block {
        genre: BlockType::Image,
        image: Some(ImageRef {
            width: 32,
            height: 20,
            ..ImageRef::nouvelle("img-protegee", "")
        }),
        ..Block::default()
    };
    for protegee in [false, true] {
        let mut b = Banc::rapide(vec![bloc("Secret", BlockType::Text), image.clone()]);
        b.r.lignes_images = vec![1];
        b.r.brancher_gestes_d_images();
        b.r.signaler_note_protegee(protegee);
        b.r.edition.curseur = Position::new(1, 0);
        b.touche(Key::F10, Modifiers::SHIFT);
        let p = b.position("Enregistrer l’image sous…").expect("élément montré");
        // Infobulle : le pointeur reste immobile sur l'élément au-delà du délai d'egui.
        b.image(vec![Event::PointerMoved(p)]);
        for _ in 0..12 {
            b.image(vec![]);
        }
        assert_eq!(b.montre(IMAGE_EN_CLAIR), protegee, "{:?}", b.textes());
    }
}

/// L'onglet d'une note rapide dit à sa zone si la note est protégée (avertissement ci-dessus).
#[test]
fn l_onglet_signale_la_protection_a_la_zone() {
    let (_d, m, notes) = magasin("protection");
    let mut s = crate::theme::tests_lisibilite::session(&m, &notes);
    let theme = Prereglage::Sombre.theme(Mode::Rapide);
    let ctx = Context::default();
    for protege in [true, false] {
        if let Some(o) = s.onglets.actif_mut() {
            o.protege = protege;
        }
        let _ = ctx.run(RawInput::default(), |ctx| {
            CentralPanel::default().show(ctx, |ui| s.afficher_contenu(ui, &m, &theme));
        });
        let zone = s.onglets.actif().map(|o| o.contenu.redaction.note_protegee());
        assert_eq!(zone, Some(protege));
    }
}
