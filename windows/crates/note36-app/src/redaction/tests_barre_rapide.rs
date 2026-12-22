//! FR-142, FR-143, FR-144 : barre des notes rapides par de vrais événements egui (clics sur les
//! boutons, palette, grille des tableaux au pointeur et au clavier), rendu du souligné, des
//! couleurs, du surlignage, de l'exposant et de l'indice dans les 27 thèmes, liens. Captures PNG
//! pour un humain avec la variable `NOTE36_APERCUS`. Notes inventées.

use egui::epaint::{RectShape, TextShape};
use egui::{CentralPanel, Color32, Context, Event, Frame, Key, Modifiers, PointerButton, RawInput, Shape};
use note36_core::modele::{Block, BlockType, StyleSpan};

use super::*;
use crate::mode::Mode;
use crate::theme::tests_lisibilite::poser;
use crate::theme::{PALETTE, Prereglage, TEXTE_SURLIGNE, Theme, contraste};

const LARGEUR: f32 = 820.0;
const HAUTEUR: f32 = 420.0;
/// Pas entre deux boutons de la barre (24 px + 2 px d'écart).
const PAS: f32 = 26.0;

fn bloc(texte: &str) -> Block {
    Block {
        text: texte.to_owned(),
        genre: BlockType::Text,
        ..Block::default()
    }
}

fn aplatir(forme: Shape, sortie: &mut Vec<Shape>) {
    match forme {
        Shape::Vec(v) => v.into_iter().for_each(|f| aplatir(f, sortie)),
        f => sortie.push(f),
    }
}

/// La barre (panneau du haut, 28 px) au-dessus d'une zone de note rapide.
struct Banc {
    ctx: Context,
    r: Redaction,
    theme: Theme,
    temps: f64,
    formes: Vec<Shape>,
    largeur: f32,
}

impl Banc {
    fn nouveau(blocs: Vec<Block>, titre: bool) -> Self {
        Self::de_largeur(blocs, titre, LARGEUR)
    }

    /// Une fenêtre de `largeur` points (barre de mise en forme seule, sans les menus).
    fn de_largeur(blocs: Vec<Block>, titre: bool, largeur: f32) -> Self {
        let mut r = Redaction::new(Document::depuis_blocs(blocs));
        r.titre_en_gras = titre;
        let mut b = Banc {
            ctx: Context::default(),
            r,
            theme: Prereglage::Sombre.theme(Mode::Rapide),
            temps: 1.0,
            formes: Vec::new(),
            largeur,
        };
        b.image(vec![]);
        b.image(vec![]);
        b
    }

    fn image_avec(&mut self, events: Vec<Event>, modifiers: Modifiers) {
        self.temps += 0.1;
        let entree = RawInput {
            screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, vec2(self.largeur, HAUTEUR))),
            events,
            modifiers,
            time: Some(self.temps),
            ..Default::default()
        };
        let (r, t) = (&mut self.r, &self.theme);
        let sortie = self.ctx.run(entree, |ctx| {
            egui::TopBottomPanel::top("barre-essai")
                .exact_height(28.0)
                .show(ctx, |ui| barre::afficher(ui, ui.max_rect(), t));
            CentralPanel::default()
                .frame(Frame::NONE)
                .show(ctx, |ui| r.afficher(ui, t));
        });
        self.formes.clear();
        for c in sortie.shapes {
            aplatir(c.shape, &mut self.formes);
        }
    }

    fn image(&mut self, events: Vec<Event>) {
        self.image_avec(events, Modifiers::NONE);
    }

    fn clic(&mut self, p: Pos2) {
        let bouton = |pressed| Event::PointerButton {
            pos: p,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        self.image(vec![Event::PointerMoved(p)]);
        self.image(vec![bouton(true)]);
        self.image(vec![bouton(false)]);
        self.image(vec![]);
    }

    fn touche(&mut self, key: Key, modifiers: Modifiers) {
        let e = Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        };
        self.image_avec(vec![e], modifiers);
        self.image(vec![]);
    }

    fn textes(&self) -> Vec<&TextShape> {
        self.formes
            .iter()
            .filter_map(|f| if let Shape::Text(t) = f { Some(t) } else { None })
            .collect()
    }

    fn montre(&self, texte: &str) -> bool {
        self.textes().iter().any(|t| t.galley.job.text == texte)
    }

    fn rects(&self) -> Vec<&RectShape> {
        self.formes
            .iter()
            .filter_map(|f| if let Shape::Rect(r) = f { Some(r) } else { None })
            .collect()
    }

    /// Centre du `k`-ième bouton du groupe « Police » (0 : Gras … 8 : Effacer), d'après le « G ».
    fn police(&self, k: usize) -> Pos2 {
        let g = self
            .textes()
            .into_iter()
            .find(|t| t.galley.job.text == "G" && t.galley.job.sections[0].format.font_id.size == 15.0)
            .map(|t| t.visual_bounding_rect().center());
        let Some(g) = g else { panic!("bouton G absent") };
        pos2(g.x + PAS * k as f32, 14.0)
    }

    /// Bouton Lien, puis Tableau : après Effacer et un séparateur de 9 px.
    fn lien(&self) -> Pos2 {
        self.police(8) + vec2(12.0 + 2.0 + 9.0 + 2.0 + 12.0, 0.0)
    }

    fn tableau(&self) -> Pos2 {
        self.lien() + vec2(PAS, 0.0)
    }

    /// Centre de la pastille de la palette de cette teinte (fenêtre ouverte).
    fn pastille(&self, teinte: Color32) -> Option<Pos2> {
        self.rects()
            .into_iter()
            .find(|r| r.fill == teinte && (r.rect.width() - 18.0).abs() < 0.1)
            .map(|r| r.rect.center())
    }

    fn texte_de(&self, texte: &str) -> Option<Pos2> {
        self.textes()
            .into_iter()
            .find(|t| t.galley.job.text == texte)
            .map(|t| t.visual_bounding_rect().center())
    }

    fn spans(&self, bloc: usize) -> Vec<StyleSpan> {
        self.r.edition.doc.blocs()[bloc].spans.clone()
    }

    fn etat(&self) -> barre::EtatBarre {
        barre::etat(&self.ctx).unwrap_or_default()
    }
}

fn mot(b: &mut Banc, ligne: usize, de: usize, a: usize) {
    b.r.edition
        .selectionner_plage(Position::new(ligne, de), Position::new(ligne, a));
    b.image(vec![]);
}

/// FR-143 : les boutons du groupe Police du ruban, dans la barre, au clic ; une étape
/// d'annulation par action.
#[test]
fn souligne_exposant_indice_au_clic_une_etape_chacun() {
    let mut b = Banc::nouveau(vec![bloc("Liste du marché\npain lait œufs")], true);
    // Les icônes du ruban : S souligné, « ab » barré, x², x₂, A, A₀.
    for lettre in ["G", "I", "S", "ab", "x", "2", "A"] {
        assert!(b.montre(lettre), "« {lettre} » absent");
    }
    let s = b
        .textes()
        .into_iter()
        .find(|t| t.galley.job.text == "S")
        .map(|t| t.galley.job.sections[0].format.clone());
    assert!(s.is_some_and(|f| f.underline.width > 0.0 && f.strikethrough.width == 0.0));
    let s = b.texte_de("S").unwrap_or_default();
    assert!((s.x - b.police(2).x).abs() < 4.0, "S au 3e bouton : {s:?}");
    mot(&mut b, 1, 0, 4);
    b.clic(b.police(2));
    assert_eq!(b.spans(0).iter().filter(|s| s.underline).count(), 1);
    assert!(b.etat().souligne, "bouton enfoncé");
    b.clic(b.police(4));
    b.clic(b.police(5));
    let position = |b: &Banc| b.spans(0).iter().find(|s| s.position != 0).map(|s| s.position);
    assert_eq!(position(&b), Some(-1), "l'indice remplace l'exposant");
    assert!(b.etat().indice && !b.etat().exposant);
    // Une étape par action : indice, exposant, souligné.
    let ctrl = Modifiers::COMMAND;
    b.touche(Key::Z, ctrl);
    assert_eq!(position(&b), Some(1));
    b.touche(Key::Z, ctrl);
    assert_eq!(position(&b), None);
    assert!(b.spans(0).iter().any(|s| s.underline));
    b.touche(Key::Z, ctrl);
    assert!(b.spans(0).is_empty());
    // Ctrl+U en note rapide (FR-143) ; Ctrl+Maj+U reste « Majuscules » (FR-139).
    mot(&mut b, 1, 5, 9);
    b.touche(Key::U, ctrl);
    assert!(
        b.spans(0)
            .iter()
            .any(|s| s.underline && s.start == 21 && s.end == 25)
    );
    // Titre simple (D-001) : tout est grisé, rien ne change.
    b.r.edition.ancre = None;
    b.r.edition.curseur = Position::new(0, 3);
    b.image(vec![]);
    let e = b.etat();
    assert!(!e.possible && !e.effacer);
    let avant = b.r.edition.doc.vers_blocs();
    for k in [2, 4, 5, 8] {
        b.clic(b.police(k));
    }
    b.touche(Key::U, ctrl);
    assert_eq!(b.r.edition.doc.vers_blocs(), avant);
}

/// FR-143 : couleur du texte et surligneur par la palette du ruban (29 teintes, « Automatique » /
/// « Aucun »), barre de couleur du bouton d'après la portion au curseur.
#[test]
fn couleur_et_surligneur_par_la_palette() {
    let mut b = Banc::nouveau(vec![bloc("courses\nacheter du pain")], true);
    mot(&mut b, 1, 0, 7);
    // Couleur : la palette s'ouvre sous le bouton ; un clic sur « Bleu ».
    b.clic(b.police(6));
    assert!(b.montre("Automatique"), "palette ouverte");
    let Some(bleu) = b.pastille(PALETTE[5]) else {
        panic!("pastille bleue absente")
    };
    b.clic(bleu);
    assert!(!b.montre("Automatique"), "palette fermée");
    assert_eq!(b.spans(0).iter().find_map(|s| s.color_index), Some(5));
    assert_eq!(b.etat().couleur, Some(5));
    // La barre du « A » prend la teinte choisie.
    let barre_a = b
        .rects()
        .into_iter()
        .any(|r| r.fill == PALETTE[5] && (r.rect.height() - 3.0).abs() < 0.1);
    assert!(barre_a, "barre bleue sous le A");
    // Surligneur jaune, puis « Aucun ».
    b.clic(b.police(7));
    assert!(b.montre("Aucun"));
    let Some(jaune) = b.pastille(PALETTE[10]) else {
        panic!("pastille jaune absente")
    };
    b.clic(jaune);
    assert_eq!(b.spans(0).iter().find_map(|s| s.highlight), Some(10));
    b.clic(b.police(7));
    let Some(aucun) = b.texte_de("Aucun") else {
        panic!("« Aucun » absent")
    };
    b.clic(aucun);
    assert_eq!(b.spans(0).iter().find_map(|s| s.highlight), None);
    assert_eq!(b.spans(0).iter().find_map(|s| s.color_index), Some(5));
    // « Automatique » retire la couleur.
    b.clic(b.police(6));
    let Some(auto) = b.texte_de("Automatique") else {
        panic!("« Automatique » absent")
    };
    b.clic(auto);
    assert!(b.spans(0).is_empty(), "{:?}", b.spans(0));
    // Chaque choix est une étape.
    b.touche(Key::Z, Modifiers::COMMAND);
    assert_eq!(b.spans(0).iter().find_map(|s| s.color_index), Some(5));
}

/// FR-143 : A₀ retire gras, italique, souligné, barré, couleur, surlignage, tailles, exposant /
/// indice et styles en ligne (D-061) de la sélection ; les champs inconnus restent (D-040).
#[test]
fn effacer_la_mise_en_forme_de_la_selection() {
    let mut tout = StyleSpan {
        bold: true,
        italic: true,
        underline: true,
        strike: true,
        color_index: Some(3),
        highlight: Some(10),
        size_step: -1,
        position: 1,
        code: true,
        majuscules: true,
        ..StyleSpan::nouvelle(0, 10)
    };
    tout.extra
        .insert("futur".to_owned(), serde_json::Value::Bool(true));
    let mut garde = StyleSpan::nouvelle(11, 15);
    garde.bold = true;
    let mut b = Banc::nouveau(
        vec![
            bloc("titre"),
            Block {
                spans: vec![tout, garde],
                ..bloc("tout mis en forme gras")
            },
        ],
        true,
    );
    b.r.edition.ancre = None;
    b.r.edition.curseur = Position::new(1, 22);
    b.image(vec![]);
    assert!(!b.etat().effacer, "rien sous le curseur : A₀ grisé");
    mot(&mut b, 1, 0, 10);
    assert!(b.etat().effacer);
    b.clic(b.police(8));
    let s = b.spans(1);
    assert_eq!(s.len(), 2, "{s:?}");
    let inconnu = &s[0];
    assert_eq!((inconnu.start, inconnu.end), (0, 10));
    assert_eq!(
        inconnu.extra.get("futur"),
        Some(&serde_json::Value::Bool(true)),
        "D-040"
    );
    assert_eq!(
        StyleSpan {
            extra: Default::default(),
            ..inconnu.clone()
        },
        StyleSpan::nouvelle(0, 10),
        "plus rien de visible"
    );
    assert!(s[1].bold, "hors de la sélection : gardé");
    b.touche(Key::Z, Modifiers::COMMAND);
    assert!(b.spans(1)[0].code && b.spans(1)[0].underline, "une étape");
}

/// FR-143 : « Effacer la mise en forme » aussi dans le menu clic droit (FR-137).
#[test]
fn effacer_dans_le_menu_clic_droit() {
    let mut gras = StyleSpan::nouvelle(0, 4);
    gras.bold = true;
    gras.color_index = Some(1);
    let mut b = Banc::nouveau(
        vec![
            bloc("titre"),
            Block {
                spans: vec![gras],
                ..bloc("pain lait")
            },
        ],
        true,
    );
    mot(&mut b, 1, 0, 4);
    let Some(ligne) = b.texte_de("pain lait") else {
        panic!("ligne absente")
    };
    let droit = |pressed| Event::PointerButton {
        pos: ligne,
        button: PointerButton::Secondary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    b.image(vec![Event::PointerMoved(ligne)]);
    b.image(vec![droit(true)]);
    b.image(vec![droit(false)]);
    b.image(vec![]);
    let Some(effacer) = b.texte_de(ruban::LIBELLE_EFFACER) else {
        panic!("entrée absente du menu")
    };
    b.clic(effacer);
    assert!(b.spans(1).is_empty(), "{:?}", b.spans(1));
}

/// FR-142 : le bouton Tableau ouvre la grille du ruban : survol = « Tableau de L × C », clic =
/// insertion à la ligne du curseur, case « Ligne d'en-tête », une étape, curseur dans la
/// première cellule.
#[test]
fn grille_du_ruban_au_pointeur() {
    let mut b = Banc::nouveau(vec![bloc("Inventaire\navant après")], true);
    b.r.edition.aller(Position::new(1, 6), false);
    b.image(vec![]);
    b.clic(b.tableau());
    assert!(
        b.montre("Taille du tableau"),
        "grille ouverte : {:?}",
        b.textes().len()
    );
    let cases: Vec<egui::Rect> = b
        .rects()
        .into_iter()
        .filter(|r| (r.rect.width() - 16.0).abs() < 0.1 && (r.rect.height() - 16.0).abs() < 0.1)
        .map(|r| r.rect)
        .collect();
    assert_eq!(cases.len(), ruban::GRILLE_MAX * ruban::GRILLE_MAX, "10 × 10");
    let origine = cases
        .iter()
        .map(|r| r.min)
        .fold(pos2(f32::INFINITY, f32::INFINITY), |a, p| {
            pos2(a.x.min(p.x), a.y.min(p.y))
        });
    let case = |l: usize, c: usize| origine + vec2(c as f32 * 18.0 + 8.0, l as f32 * 18.0 + 8.0);
    b.image(vec![Event::PointerMoved(case(2, 3))]);
    b.image(vec![]);
    assert!(b.montre("Tableau de 3 × 4"));
    // Sans ligne d'en-tête.
    let Some(entete) = b.texte_de("Ligne d’en-tête") else {
        panic!("case absente")
    };
    b.clic(entete);
    b.clic(case(2, 3));
    assert!(!b.montre("Tableau de 3 × 4"), "grille fermée");
    let blocs = b.r.edition.doc.blocs();
    assert_eq!(blocs.len(), 3, "texte coupé, tableau, texte");
    let table = blocs[1].table.clone().unwrap_or_default();
    assert_eq!(
        (table.nb_lignes(), table.nb_colonnes(), table.header_row),
        (3, 4, false)
    );
    assert_eq!(b.r.cellule.as_ref().map(|c| (c.ligne, c.l, c.c)), Some((2, 0, 0)));
    // Une étape d'annulation.
    b.touche(Key::Escape, Modifiers::NONE);
    b.touche(Key::Z, Modifiers::COMMAND);
    assert_eq!(b.r.edition.doc.blocs().len(), 1);
    assert_eq!(b.r.edition.doc.blocs()[0].text, "Inventaire\navant après");
    // Rouverte : la case garde son dernier état (comme dans le ruban).
    b.clic(b.tableau());
    b.clic(case(0, 0));
    let table = b.r.edition.doc.blocs()[1].table.clone().unwrap_or_default();
    assert_eq!(
        (table.nb_lignes(), table.nb_colonnes(), table.header_row),
        (1, 1, false)
    );
}

/// FR-142 : au clavier, flèches puis Entrée ; les touches ne vont pas au texte ; limites 10 × 10.
#[test]
fn grille_au_clavier() {
    let mut b = Banc::nouveau(vec![bloc("Inventaire\nligne")], true);
    b.r.edition.aller(Position::new(1, 5), false);
    b.image(vec![]);
    b.clic(b.tableau());
    // Première flèche : 1 × 1 ; puis la taille suit.
    for (touche, attendu) in [
        (Key::ArrowRight, "Tableau de 1 × 1"),
        (Key::ArrowRight, "Tableau de 1 × 2"),
        (Key::ArrowDown, "Tableau de 2 × 2"),
        (Key::ArrowDown, "Tableau de 3 × 2"),
        (Key::ArrowLeft, "Tableau de 3 × 1"),
        (Key::ArrowLeft, "Tableau de 3 × 1"),
    ] {
        b.touche(touche, Modifiers::NONE);
        assert!(b.montre(attendu), "{attendu}");
    }
    for _ in 0..12 {
        b.touche(Key::ArrowRight, Modifiers::NONE);
    }
    assert!(b.montre("Tableau de 3 × 10"), "borné à 10 colonnes");
    assert_eq!(b.r.edition.curseur, Position::new(1, 5), "le texte n'a rien reçu");
    b.touche(Key::Enter, Modifiers::NONE);
    let table = b.r.edition.doc.blocs()[1].table.clone().unwrap_or_default();
    assert_eq!((table.nb_lignes(), table.nb_colonnes()), (3, 10));
    assert_eq!(
        b.r.edition.doc.blocs()[0].text,
        "Inventaire\nligne",
        "Entrée n'a rien coupé"
    );
    // Échap ferme la grille sans rien insérer.
    b.touche(Key::Escape, Modifiers::NONE);
    b.r.edition.aller(Position::new(0, 3), false);
    b.r.titre_en_gras = false;
    b.image(vec![]);
    b.clic(b.tableau());
    assert!(b.montre("Taille du tableau"), "rouverte sans la taille d'avant");
    assert!(b.montre("Taille du tableau"));
    b.touche(Key::Escape, Modifiers::NONE);
    assert!(!b.montre("Taille du tableau"));
    assert_eq!(b.r.edition.doc.blocs().len(), 3);
}

/// Note de démonstration : souligné, couleur, surlignage, exposant, indice, lien.
fn note_mise_en_forme() -> Vec<Block> {
    let portion = |de, a, f: &dyn Fn(&mut StyleSpan)| {
        let mut s = StyleSpan::nouvelle(de, a);
        f(&mut s);
        s
    };
    vec![
        bloc("Réunion de chantier"),
        Block {
            spans: vec![
                portion(0, 8, &|s| s.underline = true),
                portion(10, 15, &|s| s.color_index = Some(1)),
                portion(17, 34, &|s| s.highlight = Some(10)),
            ],
            ..bloc("Souligné, rouge, surligné en jaune")
        },
        Block {
            spans: vec![
                portion(11, 12, &|s| s.position = 1),
                portion(23, 24, &|s| s.position = -1),
            ],
            ..bloc("Surface 2 m2, formule H2O.")
        },
        bloc("Plan sur www.exemple.fr demain"),
        bloc("Fin."),
    ]
}

/// FR-143 : rendu en note rapide dans les 27 thèmes — souligné de la couleur du texte, couleur de
/// la palette (comme la vue complète), texte surligné lisible (D-059 : 4,5:1 sur le surligneur
/// jaune par défaut, celui du menu « Styles » ; les 29 teintes, choisies par l'utilisateur, sont
/// mesurées), numéros de la marge et rangées de 22 px inchangés (FR-140).
#[test]
fn rendu_lisible_dans_les_27_themes() {
    let simple = || {
        note_mise_en_forme()
            .into_iter()
            .map(|b| Block { spans: vec![], ..b })
            .collect::<Vec<_>>()
    };
    for p in Prereglage::TOUS {
        let theme = p.theme(Mode::Rapide);
        let mut b = Banc::nouveau(note_mise_en_forme(), true);
        b.theme = theme;
        b.image(vec![]);
        b.image(vec![]);
        let ligne = |b: &Banc, texte: &str| {
            b.textes()
                .into_iter()
                .find(|t| t.galley.job.text == texte)
                .map(|t| {
                    (
                        t.galley.job.sections.clone(),
                        t.galley.rows.len(),
                        t.galley.size().y,
                    )
                })
        };
        let Some((sections, rangees, hauteur)) = ligne(&b, "Souligné, rouge, surligné en jaune") else {
            panic!("{p:?} : ligne absente")
        };
        assert_eq!((rangees, hauteur), (1, 22.0), "{p:?}");
        let souligne = &sections[0].format;
        assert_eq!(souligne.underline.color, souligne.color, "{p:?}");
        assert_eq!(souligne.color, theme.texte);
        let rouge = sections.iter().find(|s| s.format.color == PALETTE[1]);
        assert!(rouge.is_some(), "{p:?} : couleur de la palette");
        let surligne = sections
            .iter()
            .find(|s| s.format.background != Color32::TRANSPARENT);
        let Some(surligne) = surligne else {
            panic!("{p:?} : surligné absent")
        };
        let fond = poser(surligne.format.background, theme.fond_edition);
        let r = contraste(surligne.format.color, fond);
        assert!(r >= 4.5, "{p:?} : surligné jaune {r:.2}");
        for (i, teinte) in PALETTE.iter().enumerate() {
            let fond = poser(teinte.gamma_multiply(0.85), theme.fond_edition);
            let r = contraste(TEXTE_SURLIGNE, fond);
            // Teintes choisies par l'utilisateur, hors seuil (D-059) : texte sombre comme la vue
            // complète et Android ; au plus bas 2,7:1 (indigo électrique sur Noir pur).
            assert!(r >= 2.5, "{p:?} : surligneur {i} {r:.2}");
        }
        let Some((_, rangees, hauteur)) = ligne(&b, "Surface 2 m2, formule H2O.") else {
            panic!("{p:?} : exposant absent")
        };
        assert_eq!(
            (rangees, hauteur),
            (1, 22.0),
            "{p:?} : exposant et indice sur la rangée"
        );
        // Numéros de la marge aux mêmes hauteurs que sans mise en forme.
        let numeros = |b: &Banc| {
            let mut n: Vec<f32> = b
                .textes()
                .into_iter()
                .filter(|t| {
                    t.galley.job.sections[0].format.font_id.size == mesures::TAILLE_NUMEROS
                        && t.galley.job.text.chars().all(|c| c.is_ascii_digit())
                })
                .map(|t| t.pos.y)
                .collect();
            n.sort_by(f32::total_cmp);
            n
        };
        let mut nu = Banc::nouveau(simple(), true);
        nu.theme = theme;
        nu.image(vec![]);
        nu.image(vec![]);
        assert_eq!(numeros(&b), numeros(&nu), "{p:?}");
        assert_eq!(numeros(&b).len(), 5);
    }
}

/// FR-143 : exposant en haut de la boîte du texte, indice plus bas, tous deux plus petits ; le
/// reste de la ligne reste centré (FR-140).
#[test]
fn exposant_et_indice_peints_sur_la_rangee() {
    let mut b = Banc::nouveau(note_mise_en_forme(), true);
    b.image(vec![]);
    let galley = b
        .textes()
        .into_iter()
        .find(|t| t.galley.job.text == "Surface 2 m2, formule H2O.")
        .map(|t| t.galley.clone());
    let Some(galley) = galley else {
        panic!("ligne absente")
    };
    let glyphes = &galley.rows[0].glyphs;
    let boite = |i: usize| {
        let g = &glyphes[i];
        (
            g.pos.y - g.font_ascent,
            g.pos.y - g.font_ascent + g.font_height,
            g.font_height,
        )
    };
    let (haut_s, bas_s, h_s) = boite(0); // « S »
    let (haut_e, _, h_e) = boite(11); // « 2 » de m2, en exposant
    let (_, bas_i, h_i) = boite(23); // « 2 » de H2O, en indice
    let (_, bas_o, _) = boite(24); // « O »
    assert!(
        h_e < 0.8 * h_s && h_i < 0.8 * h_s,
        "plus petits : {h_e} {h_i} / {h_s}"
    );
    assert!(
        (haut_e - haut_s).abs() <= 1.0,
        "exposant en haut : {haut_e} / {haut_s}"
    );
    assert!(bas_i > bas_o - 1.0, "indice en bas : {bas_i} / {bas_o}");
    assert!(haut_s >= 0.0 && bas_s <= 22.0);
    // Le numéro de la ligne reste sur la ligne de base du texte, pas sur celle de l'indice.
    let ligne = b
        .textes()
        .into_iter()
        .find(|t| t.galley.job.text == "Surface 2 m2, formule H2O.")
        .map(|t| t.pos.y + glyphes[0].pos.y);
    let numero = b
        .textes()
        .into_iter()
        .find(|t| t.galley.job.text == "3")
        .and_then(|t| Some(t.pos.y + centrage::ligne_de_base(&t.galley)?));
    assert!(
        ligne.zip(numero).is_some_and(|(l, n)| (l - n).abs() <= 1.0),
        "numéro sur la ligne du texte : {ligne:?} / {numero:?}"
    );
    // Comme une ligne sans exposant ni indice : texte centré à un pixel près.
    let normale = b
        .textes()
        .into_iter()
        .find(|t| t.galley.job.text == "Fin.")
        .map(|t| t.galley.rows[0].glyphs[0].pos.y);
    assert!(
        normale.is_some_and(|y| (y - glyphes[0].pos.y).abs() <= 1.0),
        "{normale:?}"
    );
}

/// FR-144 : dans une page de la vue complète aussi, le lien n'est souligné qu'au survol.
#[test]
fn lien_souligne_au_survol_dans_une_page() {
    let ctx = Context::default();
    let theme = Prereglage::Sombre.theme(Mode::Complete);
    let mut r = Redaction::en_page(
        Document::depuis_blocs(vec![bloc("Voir https://exemple.fr ce soir")]),
        vue_page::EnTete {
            titre: "Page inventée".to_owned(),
            info: "lundi 21 décembre 2026".to_owned(),
            saisie: None,
            valide: None,
        },
    );
    let dessiner = |r: &mut Redaction, events: Vec<Event>| {
        let sortie = ctx.run(
            RawInput {
                screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, vec2(900.0, 500.0))),
                events,
                ..Default::default()
            },
            |ctx| {
                CentralPanel::default()
                    .frame(Frame::NONE)
                    .show(ctx, |ui| r.afficher_page(ui, &theme, None));
            },
        );
        let mut formes = Vec::new();
        for c in sortie.shapes {
            aplatir(c.shape, &mut formes);
        }
        formes
    };
    dessiner(&mut r, vec![]);
    let formes = dessiner(&mut r, vec![]);
    let ligne = formes.iter().find_map(|f| match f {
        Shape::Text(t) if t.galley.job.text == "Voir https://exemple.fr ce soir" => Some(t.clone()),
        _ => None,
    });
    let Some(ligne) = ligne else {
        panic!("ligne absente")
    };
    let lien = ligne
        .galley
        .job
        .sections
        .iter()
        .find(|s| s.format.color == theme.lien)
        .map(|s| s.format.underline);
    assert_eq!(lien, Some(egui::Stroke::NONE), "pas de souligné par défaut");
    let traits = |formes: &[Shape]| {
        formes
            .iter()
            .filter(|f| matches!(f, Shape::LineSegment { stroke, .. } if stroke.color == theme.lien))
            .count()
    };
    assert_eq!(traits(&formes), 0);
    // Pointeur sur « exemple » (vers le milieu du lien).
    let x = ligne.pos.x
        + ligne
            .galley
            .pos_from_cursor(egui::text::CCursor::new(15))
            .center()
            .x;
    let p = pos2(x, ligne.visual_bounding_rect().center().y);
    let formes = dessiner(&mut r, vec![Event::PointerMoved(p)]);
    assert_eq!(traits(&formes), 1, "souligné au survol");
}

/// Captures PNG pour un humain (variable `NOTE36_APERCUS` : dossier de sortie) ; sans la
/// variable, ne fait rien : la barre avec une note mise en forme (Sombre, Clair), la palette du
/// surligneur ouverte, la grille des tableaux ouverte.
#[test]
fn apercus_barre_png() {
    use crate::theme::tests_lisibilite::{Rendu, rasteriser};
    let Some(dossier) = std::env::var_os("NOTE36_APERCUS").map(std::path::PathBuf::from) else {
        return;
    };
    std::fs::create_dir_all(&dossier).unwrap();
    // Ouverture d'une fenêtre : 0 rien, 1 couleur, 2 surligneur, 3 grille survolée.
    let scenes = [
        ("fr143-barre-sombre.png", Prereglage::Sombre, 0),
        ("fr143-barre-clair-surligneur.png", Prereglage::Clair, 2),
        ("fr142-grille-sombre.png", Prereglage::Sombre, 3),
    ];
    for (nom, prereglage, ouverte) in scenes {
        let theme = prereglage.theme(Mode::Rapide);
        // Positions des boutons, prises sur un banc identique.
        let mut banc = Banc::nouveau(note_mise_en_forme(), true);
        banc.theme = theme;
        banc.image(vec![]);
        let cible = match ouverte {
            1 => Some(banc.police(6)),
            2 => Some(banc.police(7)),
            3 => Some(banc.tableau()),
            _ => None,
        };
        let mut r = Redaction::new(Document::depuis_blocs(note_mise_en_forme()));
        // Curseur dans le surligné : les barres de couleur des boutons le montrent.
        r.edition.curseur = Position::new(1, 20);
        let mut rendu = Rendu::nouveau();
        crate::theme::appliquer(&theme, &rendu.ctx);
        let mut evenements: Vec<Vec<Event>> = vec![vec![], vec![]];
        if let Some(p) = cible {
            let bouton = |pressed| Event::PointerButton {
                pos: p,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            };
            // Une image de plus : egui mesure une fenêtre avant de la montrer.
            evenements.extend([
                vec![Event::PointerMoved(p)],
                vec![bouton(true)],
                vec![bouton(false)],
                vec![],
            ]);
        }
        let mut sortie = None;
        let mut grille: Option<Pos2> = None;
        for passe in 0..2 {
            let liste = if passe == 0 {
                std::mem::take(&mut evenements)
            } else {
                // Grille : survol de la case 3 × 4, puis deux images de repos.
                let survol = grille.map(|o| o + vec2(3.0 * 18.0 + 8.0, 2.0 * 18.0 + 8.0));
                vec![
                    survol.map(Event::PointerMoved).into_iter().collect(),
                    vec![],
                    vec![],
                ]
            };
            for events in liste {
                let s = rendu.image_avec(events, |ctx| {
                    egui::TopBottomPanel::top("barre_outils_rapide")
                        .exact_height(28.0)
                        .show_separator_line(false)
                        .frame(Frame::NONE.fill(theme.fond_ruban))
                        .show(ctx, |ui| barre::afficher(ui, ui.max_rect(), &theme));
                    CentralPanel::default()
                        .frame(Frame::NONE.fill(theme.fond_edition))
                        .show(ctx, |ui| r.afficher(ui, &theme));
                });
                if ouverte == 3 && grille.is_none() {
                    let mut formes = Vec::new();
                    for c in s.shapes.clone() {
                        aplatir(c.shape, &mut formes);
                    }
                    grille = formes
                        .iter()
                        .filter_map(|f| match f {
                            Shape::Rect(r)
                                if (r.rect.width() - 16.0).abs() < 0.1
                                    && (r.rect.height() - 16.0).abs() < 0.1 =>
                            {
                                Some(r.rect.min)
                            }
                            _ => None,
                        })
                        .reduce(|a, p| pos2(a.x.min(p.x), a.y.min(p.y)));
                }
                sortie = Some(s);
            }
        }
        let Some(sortie) = sortie else { continue };
        rasteriser(&rendu, &sortie, theme.fond)
            .save(dossier.join(nom))
            .unwrap();
    }
}

/// La vraie barre (menus, mise en forme, synchro, engrenage) dans une fenêtre de `largeur` points,
/// à l'échelle `ppp` (pixels par point).
struct BarreReelle {
    ctx: Context,
    r: Redaction,
    theme: Theme,
    largeur: f32,
    temps: f64,
    /// Textes peints : texte, rectangle visible (coupé à leur zone), rectangle entier.
    textes: Vec<(String, egui::Rect, egui::Rect)>,
}

impl BarreReelle {
    fn nouvelle(largeur: f32, ppp: f32) -> Self {
        let ctx = Context::default();
        ctx.set_pixels_per_point(ppp);
        let mut b = BarreReelle {
            ctx,
            r: Redaction::new(Document::depuis_blocs(vec![bloc("Une note\ndu texte")])),
            theme: Prereglage::Sombre.theme(Mode::Rapide),
            largeur,
            temps: 1.0,
            textes: Vec::new(),
        };
        for _ in 0..3 {
            b.image(vec![]);
        }
        b
    }

    fn image(&mut self, events: Vec<Event>) {
        self.temps += 0.1;
        let (r, theme) = (&mut self.r, &self.theme);
        let sortie = self.ctx.run(
            RawInput {
                screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, vec2(self.largeur, 400.0))),
                events,
                time: Some(self.temps),
                ..Default::default()
            },
            |ctx| {
                let _ = crate::barre_outils_rapide::afficher(ctx, theme, &|_| true);
                CentralPanel::default()
                    .frame(Frame::NONE)
                    .show(ctx, |ui| r.afficher(ui, theme));
            },
        );
        self.textes.clear();
        for c in sortie.shapes {
            let mut formes = Vec::new();
            aplatir(c.shape, &mut formes);
            for f in formes {
                if let Shape::Text(t) = f {
                    let entier = t.visual_bounding_rect();
                    let visible = entier.intersect(c.clip_rect);
                    if visible.is_positive() {
                        self.textes.push((t.galley.job.text.clone(), visible, entier));
                    }
                }
            }
        }
    }

    fn clic(&mut self, p: Pos2) {
        let bouton = |pressed| Event::PointerButton {
            pos: p,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        self.image(vec![Event::PointerMoved(p)]);
        self.image(vec![bouton(true)]);
        self.image(vec![bouton(false)]);
        self.image(vec![]);
    }

    fn rect(&self, texte: &str) -> Option<egui::Rect> {
        self.textes
            .iter()
            .find(|(t, _, _)| t == texte)
            .map(|(_, r, _)| *r)
    }
}

/// FR-143 (revue) : la fenêtre des notes rapides est souvent étroite. Rien n'est coupé : à 400,
/// 600, 760 et 1200 points, et à l'échelle 219 %, ce qui ne tient plus passe, depuis la fin, dans
/// le menu « » » ; tout ce qui est montré l'est en entier, avant la synchro et l'engrenage, et le
/// menu « » » montre tous les autres éléments, dans l'ordre.
#[test]
fn la_barre_deborde_dans_un_menu_sans_rien_perdre() {
    let tous = barre::Element::TOUS;
    for ppp in [1.0_f32, 2.19] {
        let mut precedent = 0;
        for largeur in [400.0_f32, 600.0, 760.0, 1200.0] {
            let mut b = BarreReelle::nouvelle(largeur, ppp);
            let (n, debordement) = barre::disposition(&b.ctx);
            let cas = format!("{largeur} points à {ppp}");
            assert!(n >= precedent, "{cas} : {n} < {precedent}");
            precedent = n;
            assert_eq!(debordement.is_some(), n < tous.len(), "{cas} : « » » si besoin");
            match largeur {
                1200.0 => assert_eq!(n, tous.len(), "{cas} : tout tient"),
                400.0 | 600.0 => assert!(n < tous.len(), "{cas} : {n}"),
                _ => {}
            }
            // Texte de la synchro seulement si tout tient.
            let synchro = b.rect(barre::SANS_SYNCHRO);
            assert_eq!(synchro.is_some() && n == tous.len(), synchro.is_some(), "{cas}");
            // Tout ce qui est montré l'est en entier, avant la pastille et l'engrenage.
            let limite = synchro.map_or(largeur - 36.0 - 16.0, |s| s.left() - 4.0);
            for (texte, visible, entier) in b.textes.iter().filter(|(_, r, _)| r.bottom() <= 28.0) {
                if texte == barre::SANS_SYNCHRO {
                    continue;
                }
                assert!(
                    (visible.width() - entier.width()).abs() < 0.5,
                    "{cas} : « {texte} » coupé ({visible:?} / {entier:?})"
                );
                assert!(visible.right() <= limite, "{cas} : « {texte} » sur la synchro");
            }
            assert_eq!(
                b.rect(menu_styles::LIBELLE).is_some(),
                n == tous.len(),
                "{cas} : « Styles »"
            );
            if let Some(d) = debordement {
                assert!(d.right() <= largeur - 36.0 - 16.0 + 0.5, "{cas} : « » » {d:?}");
                // Le menu « » » montre les éléments cachés, dans l'ordre, dans la fenêtre.
                b.clic(d.center());
                let mut y = 0.0;
                for el in &tous[n..] {
                    let libelle = match el {
                        barre::Element::Titre => format!("{}\u{a0}: Texte", barre::AIDE_TITRE),
                        autre => autre.libelle().to_owned(),
                    };
                    let r = b
                        .textes
                        .iter()
                        .find(|(t, r, _)| *t == libelle && r.top() >= 22.0)
                        .map(|(_, r, entier)| (*r, *entier));
                    let Some((r, entier)) = r else {
                        panic!("{cas} : « {libelle} » absent du menu « » » : {:?}", b.textes)
                    };
                    assert!(r.top() > y, "{cas} : « {libelle} » dans l'ordre");
                    y = r.top();
                    assert!(
                        (r.width() - entier.width()).abs() < 0.5 && r.right() <= largeur,
                        "{cas} : « {libelle} » coupé"
                    );
                }
                b.image(vec![Event::Key {
                    key: Key::Escape,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: Modifiers::NONE,
                }]);
                b.image(vec![]);
                assert!(b.textes.iter().all(|(_, r, _)| r.top() < 28.0 || r.top() > 30.0));
            }
        }
    }
}

/// Le menu « » » d'une fenêtre étroite : centre de l'entrée de ce libellé.
fn entree_du_menu(b: &Banc, libelle: &str) -> Pos2 {
    let Some(p) = b
        .textes()
        .into_iter()
        .find(|t| t.galley.job.text == libelle && t.visual_bounding_rect().top() >= 22.0)
        .map(|t| t.visual_bounding_rect().center())
    else {
        panic!(
            "« {libelle} » absent du menu « » » : {:?}",
            b.textes()
                .iter()
                .map(|t| (t.galley.job.text.clone(), t.visual_bounding_rect().top()))
                .collect::<Vec<_>>()
        )
    };
    p
}

fn ouvrir_debordement(b: &mut Banc) {
    let (_, d) = barre::disposition(&b.ctx);
    let Some(d) = d else { panic!("pas de « » »") };
    b.clic(d.center());
}

/// Survole une entrée à sous-menu du menu « » » (il s'ouvre au survol, comme les menus d'egui).
fn survoler(b: &mut Banc, libelle: &str) {
    let p = entree_du_menu(b, libelle);
    b.image(vec![Event::PointerMoved(p)]);
    b.image(vec![]);
    b.image(vec![]);
}

/// FR-143 (revue) : depuis le menu « » », chaque élément fait la même chose qu'à la barre : une
/// étape d'annulation par action, palettes, grille (pointeur, case « Ligne d'en-tête », clavier),
/// Styles et Niveau de titre en sous-menus ; grisés là où la barre l'est.
#[test]
fn le_menu_de_debordement_agit_comme_la_barre() {
    let mut b = Banc::de_largeur(vec![bloc("Courses\npain lait œufs\nfin")], true, 150.0);
    let (n, _) = barre::disposition(&b.ctx);
    assert_eq!(n, 0, "tout dans « » »");
    let ctrl = Modifiers::COMMAND;
    // Souligné, puis Exposant : une étape chacun, le menu se ferme.
    mot(&mut b, 1, 0, 4);
    ouvrir_debordement(&mut b);
    assert!(b.montre("Ctrl+U"), "raccourci montré");
    b.clic(entree_du_menu(&b, "Souligné"));
    assert!(!b.montre("Ctrl+U"), "menu fermé");
    assert!(
        b.spans(0)
            .iter()
            .any(|s| s.underline && s.start == 8 && s.end == 12)
    );
    ouvrir_debordement(&mut b);
    b.clic(entree_du_menu(&b, barre::AIDE_EXPOSANT_RAPIDE));
    assert!(b.spans(0).iter().any(|s| s.position == 1));
    b.touche(Key::Z, ctrl);
    assert!(b.spans(0).iter().all(|s| s.position == 0) && b.spans(0).iter().any(|s| s.underline));
    // Couleur du texte : sous-menu de la palette.
    ouvrir_debordement(&mut b);
    survoler(&mut b, ruban::AIDE_COULEUR);
    assert!(b.montre("Automatique"), "palette en sous-menu");
    let Some(bleu) = b.pastille(PALETTE[5]) else {
        panic!("pastille bleue absente")
    };
    b.clic(bleu);
    assert!(!b.montre("Automatique"), "menu fermé");
    assert_eq!(b.spans(0).iter().find_map(|s| s.color_index), Some(5));
    // Surligneur.
    ouvrir_debordement(&mut b);
    survoler(&mut b, ruban::AIDE_SURLIGNEUR);
    let Some(jaune) = b.pastille(PALETTE[10]) else {
        panic!("pastille jaune absente")
    };
    b.clic(jaune);
    assert_eq!(b.spans(0).iter().find_map(|s| s.highlight), Some(10));
    // Effacer la mise en forme : une étape.
    ouvrir_debordement(&mut b);
    b.clic(entree_du_menu(&b, ruban::LIBELLE_EFFACER));
    assert!(b.spans(0).is_empty(), "{:?}", b.spans(0));
    b.touche(Key::Z, ctrl);
    assert_eq!(b.spans(0).iter().find_map(|s| s.highlight), Some(10));
    // Styles : « Petit ».
    ouvrir_debordement(&mut b);
    survoler(&mut b, menu_styles::LIBELLE);
    b.clic(entree_du_menu(&b, "Petit"));
    assert!(b.spans(0).iter().any(|s| s.size_step == menu_styles::CRAN_PETIT));
    // Niveau de titre.
    b.r.edition.ancre = None;
    b.r.edition.curseur = Position::new(2, 1);
    b.image(vec![]);
    ouvrir_debordement(&mut b);
    survoler(&mut b, &format!("{}\u{a0}: Texte", barre::AIDE_TITRE));
    b.clic(entree_du_menu(&b, "Titre 1"));
    assert_eq!(b.etat().titre, Some(1));
    b.touche(Key::Z, ctrl);
    assert_eq!(b.etat().titre, None);
    // Tableau : la grille en sous-menu ; la case « Ligne d'en-tête » ne ferme rien.
    b.r.edition.aller(Position::new(2, 3), false);
    b.image(vec![]);
    ouvrir_debordement(&mut b);
    survoler(&mut b, barre::AIDE_TABLEAU);
    assert!(b.montre("Taille du tableau"), "grille en sous-menu");
    let Some(entete) = b.texte_de("Ligne d’en-tête") else {
        panic!("case absente")
    };
    b.clic(entete);
    assert!(b.montre("Taille du tableau"), "toujours ouverte");
    // Au clavier : deux flèches, Entrée.
    b.touche(Key::ArrowRight, Modifiers::NONE);
    b.touche(Key::ArrowRight, Modifiers::NONE);
    assert!(b.montre("Tableau de 1 × 2"));
    b.touche(Key::Enter, Modifiers::NONE);
    assert!(!b.montre("Taille du tableau"), "menu fermé");
    let blocs = b.r.edition.doc.blocs();
    let table = blocs.iter().find_map(|bl| bl.table.clone()).unwrap_or_default();
    assert_eq!(
        (table.nb_lignes(), table.nb_colonnes(), table.header_row),
        (1, 2, false)
    );
    assert!(b.r.cellule.is_some(), "curseur dans la première cellule");
    b.touche(Key::Escape, Modifiers::NONE);
    b.touche(Key::Z, ctrl);
    assert!(
        b.r.edition.doc.blocs().iter().all(|bl| bl.table.is_none()),
        "une étape"
    );
    // Titre simple (D-001) : entrées grisées, rien ne change.
    b.r.edition.ancre = None;
    b.r.edition.curseur = Position::new(0, 3);
    b.image(vec![]);
    let avant = b.r.edition.doc.vers_blocs();
    ouvrir_debordement(&mut b);
    b.clic(entree_du_menu(&b, "Souligné"));
    ouvrir_debordement(&mut b);
    survoler(&mut b, ruban::AIDE_COULEUR);
    assert!(!b.montre("Automatique"), "pas de palette sur une entrée grisée");
    assert_eq!(b.r.edition.doc.vers_blocs(), avant);
}

/// Captures PNG de la revue (variable `NOTE36_APERCUS`) : la vraie barre (menus, mise en forme,
/// synchro, engrenage) à 400, 600, 760 et 1200 points ; le menu « » » ouvert à 400, et à 600
/// avec la grille des tableaux en sous-menu.
#[test]
fn apercus_debordement_png() {
    use crate::theme::tests_lisibilite::{Rendu, rasteriser};
    let Some(dossier) = std::env::var_os("NOTE36_APERCUS").map(std::path::PathBuf::from) else {
        return;
    };
    std::fs::create_dir_all(&dossier).unwrap();
    let theme = Prereglage::Sombre.theme(Mode::Rapide);
    for (largeur, ouvrir, sous_menu) in [
        (400.0_f32, true, None),
        (600.0, true, Some(barre::AIDE_TABLEAU)),
        (760.0, false, None),
        (1200.0, false, None),
    ] {
        let mut r = Redaction::new(Document::depuis_blocs(note_mise_en_forme()));
        r.edition.curseur = Position::new(1, 20);
        let mut rendu = Rendu::nouveau();
        rendu.ecran = vec2(largeur, 480.0);
        crate::theme::appliquer(&theme, &rendu.ctx);
        let mut sortie = None;
        let mut image = |rendu: &mut Rendu, r: &mut Redaction, events: Vec<Event>| {
            let s = rendu.image_avec(events, |ctx| {
                let _ = crate::barre_outils_rapide::afficher(ctx, &theme, &|_| true);
                CentralPanel::default()
                    .frame(Frame::NONE.fill(theme.fond_edition))
                    .show(ctx, |ui| r.afficher(ui, &theme));
            });
            let textes: Vec<(String, egui::Rect)> = s
                .shapes
                .iter()
                .flat_map(|c| {
                    let mut formes = Vec::new();
                    aplatir(c.shape.clone(), &mut formes);
                    formes
                })
                .filter_map(|f| match f {
                    Shape::Text(t) => Some((t.galley.job.text.clone(), t.visual_bounding_rect())),
                    _ => None,
                })
                .collect();
            sortie = Some(s);
            textes
        };
        for _ in 0..3 {
            image(&mut rendu, &mut r, vec![]);
        }
        if ouvrir && let (_, Some(d)) = barre::disposition(&rendu.ctx) {
            let p = d.center();
            let bouton = |pressed| Event::PointerButton {
                pos: p,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            };
            image(&mut rendu, &mut r, vec![Event::PointerMoved(p)]);
            image(&mut rendu, &mut r, vec![bouton(true)]);
            let mut textes = image(&mut rendu, &mut r, vec![bouton(false)]);
            textes = image(&mut rendu, &mut r, vec![])
                .into_iter()
                .chain(textes)
                .collect();
            if let Some(libelle) = sous_menu
                && let Some((_, rect)) = textes.iter().find(|(t, r)| t == libelle && r.top() > 22.0)
            {
                let q = rect.center();
                image(&mut rendu, &mut r, vec![Event::PointerMoved(q)]);
                image(&mut rendu, &mut r, vec![]);
            }
            image(&mut rendu, &mut r, vec![]);
        }
        let Some(s) = sortie else { continue };
        let complet = rasteriser(&rendu, &s, theme.fond);
        let vue = image::imageops::crop_imm(&complet, 0, 0, largeur as u32, 480).to_image();
        vue.save(dossier.join(format!("revue-barre-{largeur}.png")))
            .unwrap();
    }
}
