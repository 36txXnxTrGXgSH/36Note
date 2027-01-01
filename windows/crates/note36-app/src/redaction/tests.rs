//! Tests de la zone de rédaction, sans fenêtre : un contexte egui nourri d'événements inventés.

use std::time::Instant;

use egui::epaint::{RectShape, TextShape};
use egui::{CentralPanel, Context, Event, Frame, FullOutput, Key, Modifiers, PointerButton, RawInput, Shape};
use note36_core::modele::{Block, BlockType, ImageRef, StyleSpan, TableData};
use note36_core::styles::Attribut;

use super::*;
use crate::mode::Mode;
use crate::redaction::mesures::HAUTEUR_LIGNE;
use crate::theme::Prereglage;

fn theme() -> Theme {
    Prereglage::Sombre.theme(Mode::Rapide)
}

fn bloc(texte: &str, genre: BlockType) -> Block {
    Block {
        text: texte.to_owned(),
        genre,
        ..Block::default()
    }
}

fn zone(blocs: Vec<Block>) -> Redaction {
    Redaction::new(Document::depuis_blocs(blocs))
}

/// Rangées de 22 px de chaque ligne (hauteurs mesurées ramenées aux rangées).
fn rangees(r: &Redaction) -> Vec<usize> {
    r.hauteurs
        .iter()
        .map(|h| (h / HAUTEUR_LIGNE).round() as usize)
        .collect()
}

fn lignes(r: &Redaction) -> Vec<String> {
    (0..r.edition.nb_lignes())
        .map(|n| {
            r.edition
                .doc
                .texte(n)
                .map_or(String::new(), |(t, _)| t.to_owned())
        })
        .collect()
}

/// Une image de `largeur` × `hauteur` avec ces événements ; rend les formes peintes.
fn image(ctx: &Context, r: &mut Redaction, largeur: f32, hauteur: f32, events: Vec<Event>) -> Vec<Shape> {
    let sortie = image_complete(ctx, r, largeur, hauteur, events);
    let mut formes = Vec::new();
    for c in sortie.shapes {
        aplatir(c.shape, &mut formes);
    }
    formes
}

/// Une image, avec toute la sortie d'egui.
fn image_complete(
    ctx: &Context,
    r: &mut Redaction,
    largeur: f32,
    hauteur: f32,
    events: Vec<Event>,
) -> FullOutput {
    image_modifiee(ctx, r, largeur, hauteur, events, Modifiers::NONE)
}

/// Une image avec des touches de modification tenues (Ctrl, Maj…).
fn image_modifiee(
    ctx: &Context,
    r: &mut Redaction,
    largeur: f32,
    hauteur: f32,
    events: Vec<Event>,
    modifiers: Modifiers,
) -> FullOutput {
    let entree = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(largeur, hauteur))),
        events,
        modifiers,
        ..Default::default()
    };
    let t = theme();
    ctx.run(entree, |ctx| {
        CentralPanel::default()
            .frame(Frame::NONE)
            .show(ctx, |ui| r.afficher(ui, &t));
    })
}

fn aplatir(forme: Shape, sortie: &mut Vec<Shape>) {
    match forme {
        Shape::Vec(v) => v.into_iter().for_each(|f| aplatir(f, sortie)),
        autre => sortie.push(autre),
    }
}

fn textes(formes: &[Shape]) -> Vec<&TextShape> {
    formes
        .iter()
        .filter_map(|f| if let Shape::Text(t) = f { Some(t) } else { None })
        .collect()
}

fn rectangles(formes: &[Shape]) -> Vec<&RectShape> {
    formes
        .iter()
        .filter_map(|f| if let Shape::Rect(r) = f { Some(r) } else { None })
        .collect()
}

/// Numéros de la marge (texte à chasse fixe en 12 px), de haut en bas.
fn numeros(formes: &[Shape]) -> Vec<(String, f32)> {
    let mut n: Vec<(String, f32)> = textes(formes)
        .into_iter()
        .filter(|t| {
            t.galley.job.sections.first().is_some_and(|s| {
                s.format.font_id.size == mesures::TAILLE_NUMEROS
                    && s.format.font_id.family != egui::FontFamily::Proportional
            })
        })
        .map(|t| (t.galley.job.text.clone(), t.pos.y))
        .collect();
    n.sort_by(|a, b| a.1.total_cmp(&b.1));
    n
}

fn touche(key: Key, modifiers: Modifiers) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }
}

fn texte(t: &str) -> Event {
    Event::Text(t.to_owned())
}

#[test]
fn hauteur_de_ligne_mesuree_22_px() {
    let ctx = Context::default();
    let mut r = zone(vec![bloc("été ŒUVRE 🎉 Ünïcode", BlockType::Text)]);
    image(&ctx, &mut r, 600.0, 300.0, vec![]);
    let t = theme();
    let doc = &r.edition.doc;
    let vue = doc.ligne(0);
    let une = ctx.fonts(|f| {
        f.layout_job(mise_en_forme::mettre_en_forme(vue.as_ref(), &t, None, 8.0, Polices::Hack).job)
    });
    assert_eq!(une.rows.len(), 1);
    let h = une.rows[0].rect().height();
    assert!((h - 22.0).abs() <= 0.5, "hauteur de rangée mesurée : {h}");
    // Repliée sur plusieurs rangées : 22 px chacune.
    let repliee = ctx.fonts(|f| {
        f.layout_job(mise_en_forme::mettre_en_forme(vue.as_ref(), &t, Some(60.0), 8.0, Polices::Hack).job)
    });
    assert!(repliee.rows.len() >= 3);
    let par_rangee = repliee.size().y / repliee.rows.len() as f32;
    assert!(
        (par_rangee - 22.0).abs() <= 0.5,
        "hauteur par rangée repliée : {par_rangee}"
    );
}

#[test]
fn police_a_chasse_fixe_14_px() {
    let ctx = Context::default();
    let mut r = zone(vec![]);
    image(&ctx, &mut r, 400.0, 200.0, vec![]);
    let police = rendu::police(Polices::Hack);
    assert_eq!(police.size, 14.0);
    let (i, m, e) = ctx.fonts(|f| {
        (
            f.glyph_width(&police, 'i'),
            f.glyph_width(&police, 'M'),
            f.glyph_width(&police, 'é'),
        )
    });
    assert_eq!(i, m, "chasse fixe");
    assert_eq!(i, e);
}

#[test]
fn saisie_francaise_et_collage() {
    let ctx = Context::default();
    let mut r = zone(vec![]);
    let altgr = Modifiers {
        alt: true,
        ctrl: true,
        command: true,
        ..Modifiers::NONE
    };
    image(
        &ctx,
        &mut r,
        400.0,
        200.0,
        vec![
            texte("à"),
            texte("é"),
            // AltGr+E (€) : le texte arrive avec Ctrl+Alt, la touche ne doit rien faire de plus.
            touche(Key::E, altgr),
            texte("€"),
            // Touche morte : ^ puis e arrive déjà composé.
            texte("ê"),
            touche(Key::Enter, Modifiers::NONE),
            // Les caractères de contrôle ne sont pas du texte.
            texte("\u{8}"),
            Event::Paste("deux\r\ntrois\rquatre".to_owned()),
        ],
    );
    assert_eq!(lignes(&r), ["àé€ê", "deux", "trois", "quatre"]);
    assert_eq!(r.edition.curseur, Position::new(3, 6));
}

#[test]
fn composition_ime() {
    let ctx = Context::default();
    let mut r = zone(vec![bloc("ab", BlockType::Text)]);
    image(
        &ctx,
        &mut r,
        400.0,
        200.0,
        vec![touche(Key::End, Modifiers::NONE)],
    );
    let sortie = image_complete(
        &ctx,
        &mut r,
        400.0,
        200.0,
        vec![
            Event::Ime(ImeEvent::Enabled),
            Event::Ime(ImeEvent::Preedit("かん".to_owned())),
            // Pendant la composition, Retour arrière appartient à l'IME.
            touche(Key::Backspace, Modifiers::NONE),
        ],
    );
    assert_eq!(lignes(&r), ["ab"]);
    assert_eq!(r.preedition, "かん");
    let ime = sortie.platform_output.ime.map(|i| i.cursor_rect);
    assert!(
        ime.is_some_and(|c| c.min.x > mesures::MARGE_MIN + INTERIEUR_GAUCHE),
        "position du curseur transmise à l'IME : {ime:?}"
    );
    image(
        &ctx,
        &mut r,
        400.0,
        200.0,
        vec![Event::Ime(ImeEvent::Commit("漢".to_owned()))],
    );
    assert_eq!(lignes(&r), ["ab漢"]);
    assert!(r.preedition.is_empty());
}

#[test]
fn touches_d_edition_et_de_deplacement() {
    let ctx = Context::default();
    let mut r = zone(vec![bloc("un deux\ntrois", BlockType::Text)]);
    let ctrl = Modifiers::COMMAND;
    image(
        &ctx,
        &mut r,
        400.0,
        200.0,
        vec![
            touche(Key::ArrowRight, ctrl),
            touche(Key::ArrowDown, Modifiers::NONE),
            touche(Key::Backspace, Modifiers::NONE),
        ],
    );
    assert_eq!(lignes(&r), ["un deux", "tois"]);
    image(
        &ctx,
        &mut r,
        400.0,
        200.0,
        vec![
            touche(Key::ArrowUp, Modifiers::NONE),
            touche(Key::Delete, Modifiers::NONE),
        ],
    );
    assert_eq!(lignes(&r), ["u deux", "tois"]);
    image(&ctx, &mut r, 400.0, 200.0, vec![touche(Key::A, ctrl), texte("x")]);
    assert_eq!(lignes(&r), ["x"]);
}

#[test]
fn fleches_verticales_dans_une_ligne_repliee() {
    let ctx = Context::default();
    let long = "mot ".repeat(40);
    let mut r = zone(vec![bloc(&long, BlockType::Text), bloc("fin", BlockType::Text)]);
    image(&ctx, &mut r, 300.0, 400.0, vec![]);
    assert!(rangees(&r)[0] > 1, "la longue ligne est repliée");
    image(
        &ctx,
        &mut r,
        300.0,
        400.0,
        vec![touche(Key::ArrowDown, Modifiers::NONE)],
    );
    assert_eq!(
        r.edition.curseur.ligne, 0,
        "↓ descend d'une rangée, pas d'une ligne logique"
    );
    assert!(r.edition.curseur.colonne > 0);
    let rangees = rangees(&r)[0];
    for _ in 0..rangees {
        image(
            &ctx,
            &mut r,
            300.0,
            400.0,
            vec![touche(Key::ArrowDown, Modifiers::NONE)],
        );
    }
    assert_eq!(r.edition.curseur.ligne, 1);
}

#[test]
fn numerotation_des_lignes_logiques() {
    let ctx = Context::default();
    let table = TableData::de_taille(2, 3, true);
    let mut r = zone(vec![
        bloc(&"repliée ".repeat(30), BlockType::Text),
        Block {
            genre: BlockType::Table,
            table: Some(table),
            ..Block::default()
        },
        bloc("après", BlockType::Text),
    ]);
    image(&ctx, &mut r, 320.0, 600.0, vec![]);
    let formes = image(&ctx, &mut r, 320.0, 600.0, vec![]);
    assert!(rangees(&r)[0] >= 3);
    let n = numeros(&formes);
    let etiquettes: Vec<&str> = n.iter().map(|(t, _)| t.as_str()).collect();
    assert_eq!(
        etiquettes,
        ["1", "2", "3"],
        "une ligne repliée garde un seul numéro ; le tableau en porte un"
    );
    // Le numéro 2 est sous toutes les rangées de la ligne 1.
    assert!(n[1].1 - n[0].1 >= rangees(&r)[0] as f32 * HAUTEUR_LIGNE - 1.0);
    // Le tableau est une grille (FR-036), plus une étiquette.
    assert!(r.grilles.contains_key(&1));
    assert!(
        !textes(&formes)
            .iter()
            .any(|t| t.galley.job.text.starts_with("[Tableau"))
    );
}

#[test]
fn marge_et_ligne_courante() {
    let ctx = Context::default();
    let mut r = zone(vec![bloc("un\ndeux\ntrois", BlockType::Text)]);
    let t = theme();
    image(
        &ctx,
        &mut r,
        500.0,
        300.0,
        vec![touche(Key::ArrowDown, Modifiers::NONE)],
    );
    let formes = image(&ctx, &mut r, 500.0, 300.0, vec![]);
    let rects = rectangles(&formes);
    let marge = rects.iter().find(|s| s.fill == t.marge_fond).map(|s| s.rect);
    let marge = marge.unwrap_or(Rect::NOTHING);
    assert_eq!(marge.min.x, 0.0);
    assert_eq!(
        marge.width(),
        mesures::MARGE_MIN,
        "40 px pour moins de 1 000 lignes"
    );
    // Ligne courante : la 2e, sur toute la largeur (texte et marge).
    let courantes: Vec<Rect> = rects
        .iter()
        .filter(|s| s.fill == t.ligne_courante)
        .map(|s| s.rect)
        .collect();
    assert!(
        courantes
            .iter()
            .any(|c| c.min.x == 0.0 && c.width() >= 450.0 - 1.0 - 20.0)
    );
    for c in &courantes {
        assert_eq!(c.min.y, INTERIEUR_HAUT + HAUTEUR_LIGNE);
        assert_eq!(c.height(), HAUTEUR_LIGNE);
    }
    // Numéro de la ligne courante dans sa couleur.
    let deux = textes(&formes).into_iter().find(|s| s.galley.job.text == "2");
    let couleur = deux.and_then(|s| s.galley.job.sections.first().map(|x| x.format.color));
    assert_eq!(couleur, Some(t.marge_texte_courant));
    // Texte à 12 px de la marge et 6 px du haut.
    let premier = textes(&formes)
        .into_iter()
        .find(|s| s.galley.job.text == "un")
        .map(|s| s.pos);
    assert_eq!(
        premier,
        Some(pos2(mesures::MARGE_MIN + INTERIEUR_GAUCHE, INTERIEUR_HAUT))
    );
}

#[test]
fn marge_elargie_a_1000_lignes() {
    let ctx = Context::default();
    let texte_long = (1..=1000).map(|n| n.to_string()).collect::<Vec<_>>().join("\n");
    let mut r = zone(vec![bloc(&texte_long, BlockType::Text)]);
    let formes = image(&ctx, &mut r, 500.0, 300.0, vec![]);
    let t = theme();
    let marge = rectangles(&formes)
        .into_iter()
        .find(|s| s.fill == t.marge_fond)
        .map_or(0.0, |s| s.rect.width());
    assert!(marge > mesures::MARGE_MIN, "marge de {marge} px pour 4 chiffres");
}

#[test]
fn sans_retour_a_la_ligne() {
    let ctx = Context::default();
    let mut r = zone(vec![bloc(&"x".repeat(300), BlockType::Text)]);
    r.retour_ligne = false;
    image(&ctx, &mut r, 300.0, 200.0, vec![]);
    image(
        &ctx,
        &mut r,
        300.0,
        200.0,
        vec![touche(Key::End, Modifiers::NONE)],
    );
    assert_eq!(rangees(&r), [1]);
    // Le curseur en fin de ligne a fait défiler la vue en largeur : le début est sous la marge.
    let formes = image(&ctx, &mut r, 300.0, 200.0, vec![]);
    let ligne = textes(&formes)
        .into_iter()
        .find(|s| s.galley.job.text.starts_with('x'))
        .map(|s| s.pos.x);
    assert!(
        ligne.is_some_and(|x| x < 0.0),
        "texte décalé vers la gauche : {ligne:?}"
    );
}

#[test]
fn clics_double_clic_et_marge() {
    let ctx = Context::default();
    let mut r = zone(vec![bloc("bonjour le monde\nfin", BlockType::Text)]);
    image(&ctx, &mut r, 500.0, 300.0, vec![]);
    let chasse = ctx.fonts(|f| rendu::avance(f, &rendu::police(Polices::Hack)));
    let x = mesures::MARGE_MIN + INTERIEUR_GAUCHE + 11.2 * chasse;
    let y = INTERIEUR_HAUT + 11.0;
    let p = pos2(x, y);
    let clic = |pressed| Event::PointerButton {
        pos: p,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    image(
        &ctx,
        &mut r,
        500.0,
        300.0,
        vec![Event::PointerMoved(p), clic(true)],
    );
    image(&ctx, &mut r, 500.0, 300.0, vec![clic(false)]);
    assert_eq!(r.edition.curseur, Position::new(0, 11));
    image(&ctx, &mut r, 500.0, 300.0, vec![clic(true)]);
    image(&ctx, &mut r, 500.0, 300.0, vec![clic(false)]);
    assert_eq!(r.edition.texte_selection(), "monde", "double-clic : le mot");
    // Clic dans la marge, sur la 2e ligne : toute la ligne.
    let m = pos2(10.0, INTERIEUR_HAUT + HAUTEUR_LIGNE + 11.0);
    let clic_marge = |pressed| Event::PointerButton {
        pos: m,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    image(
        &ctx,
        &mut r,
        500.0,
        300.0,
        vec![Event::PointerMoved(m), clic_marge(true)],
    );
    image(&ctx, &mut r, 500.0, 300.0, vec![clic_marge(false)]);
    assert_eq!(r.edition.texte_selection(), "fin");
}

#[test]
fn note_de_5000_lignes_seules_les_visibles() {
    let ctx = Context::default();
    let contenu = (1..=5000)
        .map(|n| format!("Ligne {n} d'une note inventée"))
        .collect::<Vec<_>>()
        .join("\n");
    let mut r = zone(vec![bloc(&contenu, BlockType::Text)]);
    image(&ctx, &mut r, 800.0, 600.0, vec![]);
    // Image complète : mise en page, peinture et découpage en triangles.
    let debut = Instant::now();
    let sortie = image_complete(&ctx, &mut r, 800.0, 600.0, vec![]);
    let triangles = ctx.tessellate(sortie.shapes.clone(), sortie.pixels_per_point);
    let duree = debut.elapsed();
    assert!(!triangles.is_empty());
    let mut formes = Vec::new();
    for c in sortie.shapes {
        aplatir(c.shape, &mut formes);
    }
    let (premiere, derniere) = r.lignes_affichees;
    assert_eq!(premiere, 0);
    assert!(
        derniere - premiere <= 600 / 22 + 2,
        "lignes mises en page : {premiere}..={derniere}"
    );
    assert_eq!(numeros(&formes).len(), derniere - premiere + 1);
    // Mesure en debug (la mesure en release est faite au paquetage) : notée au journal.
    eprintln!(
        "note de 5 000 lignes : une image en {:.2} ms (debug)",
        duree.as_secs_f64() * 1000.0
    );
    assert!(duree.as_millis() < 500, "image trop lente : {duree:?}");

    // Ctrl+Fin : la vue suit le curseur jusqu'à la dernière ligne.
    image(
        &ctx,
        &mut r,
        800.0,
        600.0,
        vec![touche(Key::End, Modifiers::COMMAND)],
    );
    let debut = Instant::now();
    let formes = image(&ctx, &mut r, 800.0, 600.0, vec![texte("!")]);
    eprintln!(
        "frappe en fin de note de 5 000 lignes : {:.2} ms (debug)",
        debut.elapsed().as_secs_f64() * 1000.0
    );
    image(&ctx, &mut r, 800.0, 600.0, vec![]);
    assert_eq!(r.lignes_affichees.1, 4999);
    assert!(numeros(&formes).iter().any(|(t, _)| t == "5000"));
    assert_eq!(
        lignes(&r).last().map(String::as_str),
        Some("Ligne 5000 d'une note inventée!")
    );
}

// --- FR-033 : mises en forme, puces, numéros, liens ---

/// Adresse demandée au système par cette image.
fn url_ouverte(sortie: &FullOutput) -> Option<String> {
    sortie.platform_output.commands.iter().find_map(|c| match c {
        egui::OutputCommand::OpenUrl(o) => Some(o.url.clone()),
        _ => None,
    })
}

fn gras(start: i32, end: i32) -> StyleSpan {
    StyleSpan {
        bold: true,
        ..StyleSpan::nouvelle(start, end)
    }
}

#[test]
fn taper_un_mot_devant_un_mot_en_gras() {
    let ctx = Context::default();
    let mut r = zone(vec![Block {
        text: "monde".to_owned(),
        spans: vec![gras(0, 5)],
        ..Block::default()
    }]);
    // Ligne 0 = titre en gras (D-001) : ici seules les portions comptent.
    r.titre_en_gras = false;
    image(&ctx, &mut r, 500.0, 300.0, vec![]);
    image(
        &ctx,
        &mut r,
        500.0,
        300.0,
        vec![texte("b"), texte("e"), texte("a"), texte("u"), texte(" ")],
    );
    assert_eq!(lignes(&r), ["beau monde"]);
    let t = theme();
    let vue = r.edition.doc.ligne(0);
    let portions = vue.as_ref().map(|v| v.portions.clone()).unwrap_or_default();
    let d = mise_en_forme::morceaux("beau monde", &portions, &[], &t);
    let vus: Vec<(&str, bool)> = d
        .iter()
        .map(|(a, b, e)| (&"beau monde"[*a..*b], e.gras))
        .collect();
    assert_eq!(
        vus,
        [("beau ", false), ("monde", true)],
        "le mot en gras le reste, le nouveau est normal"
    );
    // À l'écran : le second passage n'épaissit que « monde ».
    let formes = image(&ctx, &mut r, 500.0, 300.0, vec![]);
    let passage = textes(&formes).into_iter().find(|s| {
        s.galley.job.text == "beau monde"
            && s.galley
                .job
                .sections
                .iter()
                .any(|x| x.format.color == egui::Color32::TRANSPARENT)
    });
    let sections = passage.map(|s| {
        s.galley
            .job
            .sections
            .iter()
            .map(|x| x.format.color != egui::Color32::TRANSPARENT)
            .collect::<Vec<_>>()
    });
    assert_eq!(sections, Some(vec![false, true]));
}

#[test]
fn puces_et_numeros_en_tete_de_ligne() {
    let ctx = Context::default();
    let mut r = zone(vec![
        bloc("lait\npain", BlockType::Bullet),
        bloc("un\ndeux", BlockType::Numbered),
        bloc("entre", BlockType::Text),
        bloc("trois", BlockType::Numbered),
    ]);
    image(&ctx, &mut r, 500.0, 300.0, vec![]);
    let formes = image(&ctx, &mut r, 500.0, 300.0, vec![]);
    let tous = textes(&formes);
    let marques: Vec<&str> = tous
        .iter()
        .map(|s| s.galley.job.text.as_str())
        .filter(|t| t.ends_with(". ") || t.starts_with('•'))
        .collect();
    assert_eq!(
        marques,
        ["• ", "• ", "1. ", "2. ", "3. "],
        "numérotation continue"
    );
    let avance = ctx.fonts(|f| rendu::avance(f, &rendu::police(Polices::Hack)));
    let x = |texte: &str| tous.iter().find(|s| s.galley.job.text == texte).map(|s| s.pos.x);
    let debut = mesures::MARGE_MIN + INTERIEUR_GAUCHE;
    assert_eq!(x("• "), Some(debut));
    assert_eq!(
        x("lait"),
        Some(debut + 2.0 * avance),
        "le texte commence après la puce"
    );
    assert_eq!(x("entre"), Some(debut));
    assert_eq!(x("trois"), Some(debut + 3.0 * avance));
    // La puce n'est pas dans le texte : Début ramène avant « lait », pas avant « • ».
    image(
        &ctx,
        &mut r,
        500.0,
        300.0,
        vec![
            touche(Key::End, Modifiers::NONE),
            touche(Key::Home, Modifiers::NONE),
        ],
    );
    assert_eq!(r.edition.curseur, Position::new(0, 0));
}

#[test]
fn ctrl_clic_ouvre_le_lien() {
    let ctx = Context::default();
    let mut r = zone(vec![bloc("voir www.exemple.fr ici", BlockType::Text)]);
    image(&ctx, &mut r, 500.0, 300.0, vec![]);
    let avance = ctx.fonts(|f| rendu::avance(f, &rendu::police(Polices::Hack)));
    let p = pos2(
        mesures::MARGE_MIN + INTERIEUR_GAUCHE + 8.5 * avance,
        INTERIEUR_HAUT + 11.0,
    );
    let clic = |pressed, modifiers| Event::PointerButton {
        pos: p,
        button: PointerButton::Primary,
        pressed,
        modifiers,
    };
    // Sans Ctrl : un clic ordinaire place le curseur.
    image(
        &ctx,
        &mut r,
        500.0,
        300.0,
        vec![Event::PointerMoved(p), clic(true, Modifiers::NONE)],
    );
    let sortie = image(&ctx, &mut r, 500.0, 300.0, vec![clic(false, Modifiers::NONE)]);
    let _ = sortie;
    assert_eq!(r.edition.curseur, Position::new(0, 8));
    image(
        &ctx,
        &mut r,
        500.0,
        300.0,
        vec![touche(Key::Home, Modifiers::NONE)],
    );
    // Avec Ctrl : l'adresse part au navigateur du système, le curseur ne bouge pas.
    let ctrl = Modifiers::COMMAND;
    let sortie = image_modifiee(&ctx, &mut r, 500.0, 300.0, vec![clic(true, ctrl)], ctrl);
    image_modifiee(&ctx, &mut r, 500.0, 300.0, vec![clic(false, ctrl)], ctrl);
    let ouverte = url_ouverte(&sortie);
    assert_eq!(ouverte.as_deref(), Some("https://www.exemple.fr"));
    assert_eq!(r.edition.curseur, Position::new(0, 0));
    // Ctrl+clic hors d'un lien : rien n'est ouvert.
    let ailleurs = pos2(
        mesures::MARGE_MIN + INTERIEUR_GAUCHE + 1.5 * avance,
        INTERIEUR_HAUT + 11.0,
    );
    let appui = Event::PointerButton {
        pos: ailleurs,
        button: PointerButton::Primary,
        pressed: true,
        modifiers: ctrl,
    };
    let sortie = image_modifiee(
        &ctx,
        &mut r,
        500.0,
        300.0,
        vec![Event::PointerMoved(ailleurs), appui],
        ctrl,
    );
    assert!(url_ouverte(&sortie).is_none());
}

/// Traits horizontaux de cette couleur (souligné peint par la zone au survol d'un lien).
fn traits_de(formes: &[Shape], couleur: egui::Color32) -> Vec<[Pos2; 2]> {
    formes
        .iter()
        .filter_map(|f| match f {
            Shape::LineSegment { points, stroke }
                if stroke.color == couleur && points[0].y == points[1].y =>
            {
                Some(*points)
            }
            _ => None,
        })
        .collect()
}

/// FR-144 : un lien est en couleur `lien`, sans souligné ; souligné au survol seulement (dans la
/// même image), et toujours s'il a été souligné par l'utilisateur.
#[test]
fn lien_en_couleur_lien_souligne_au_survol_seulement() {
    let ctx = Context::default();
    let mut r = zone(vec![
        bloc("écrire à a@b.fr", BlockType::Text),
        bloc("voir www.exemple.fr", BlockType::Text),
    ]);
    // Le second lien est souligné par l'utilisateur (Ctrl+U).
    r.edition
        .selectionner_plage(Position::new(1, 5), Position::new(1, 19));
    r.edition.basculer(Attribut::Souligne);
    r.edition.ancre = None;
    image(&ctx, &mut r, 500.0, 300.0, vec![]);
    let formes = image(&ctx, &mut r, 500.0, 300.0, vec![]);
    let t = theme();
    let section = |formes: &[Shape], texte: &str| {
        textes(formes)
            .into_iter()
            .find(|s| s.galley.job.text == texte)
            .and_then(|s| {
                s.galley
                    .job
                    .sections
                    .last()
                    .map(|x| (x.format.color, x.format.underline))
            })
    };
    assert_eq!(section(&formes, "écrire à a@b.fr"), Some((t.lien, Stroke::NONE)));
    assert_eq!(
        section(&formes, "voir www.exemple.fr"),
        Some((t.lien, Stroke::new(1.0_f32, t.lien))),
        "souligné par l'utilisateur : il le reste"
    );
    assert!(traits_de(&formes, t.lien).is_empty(), "aucun survol");
    // Pointeur sur « b.fr » : souligné sous le lien seulement, dans cette même image.
    let Some(ligne) = textes(&formes)
        .into_iter()
        .find(|s| s.galley.job.text == "écrire à a@b.fr")
        .map(|s| s.visual_bounding_rect())
    else {
        panic!("ligne absente")
    };
    let p = pos2(ligne.right() - 3.0, ligne.center().y);
    let formes = image(&ctx, &mut r, 500.0, 300.0, vec![Event::PointerMoved(p)]);
    let traits = traits_de(&formes, t.lien);
    assert_eq!(traits.len(), 1, "{traits:?}");
    let [a, b] = traits[0];
    let avance = (ligne.width() / 15.0).round();
    assert!(
        (b.x - ligne.right()).abs() <= 2.0,
        "jusqu'au bout du lien : {b:?} / {ligne:?}"
    );
    assert!(
        (b.x - a.x - 6.0 * avance).abs() <= 2.0,
        "les 6 caractères de « a@b.fr » : {a:?}–{b:?}"
    );
    assert!(
        a.y > ligne.center().y && a.y <= ligne.bottom() + 4.0,
        "sous le texte : {a:?}"
    );
    // Pointeur ailleurs : plus rien.
    let formes = image(
        &ctx,
        &mut r,
        500.0,
        300.0,
        vec![Event::PointerMoved(pos2(400.0, 250.0))],
    );
    assert!(traits_de(&formes, t.lien).is_empty());
}

#[test]
fn consolas_vrais_gras_et_italique() {
    let Some(dossier) = polices::dossier_systeme().filter(|d| polices::lire(d).is_some()) else {
        eprintln!("Consolas absente de ce poste");
        return;
    };
    let ctx = Context::default();
    assert_eq!(polices::installer_depuis(&ctx, Some(&dossier)), Polices::Consolas);
    let gras_italique = StyleSpan {
        italic: true,
        ..gras(5, 9)
    };
    let mut r = zone(vec![Block {
        text: "tout gras".to_owned(),
        spans: vec![gras_italique],
        ..Block::default()
    }]);
    // Ligne 0 = titre en gras (D-001) : ici seules les portions comptent.
    r.titre_en_gras = false;
    image(&ctx, &mut r, 500.0, 300.0, vec![]);
    let formes = image(&ctx, &mut r, 500.0, 300.0, vec![]);
    let lignes: Vec<_> = textes(&formes)
        .into_iter()
        .filter(|s| s.galley.job.text == "tout gras")
        .collect();
    assert_eq!(
        lignes.len(),
        1,
        "pas de second passage : le gras est un vrai gras"
    );
    let familles: Vec<String> = lignes[0]
        .galley
        .job
        .sections
        .iter()
        .map(|x| x.format.font_id.family.to_string())
        .collect();
    assert_eq!(familles, ["36note-consolas", "36note-consolas-gras-italique"]);
    assert!(
        lignes[0].galley.job.sections.iter().all(|x| !x.format.italics),
        "pas d'inclinaison synthétique"
    );
    let h = lignes[0].galley.rows[0].rect().height();
    assert!((h - 22.0).abs() <= 0.5, "rangée : {h}");
}

// --- FR-038 : contenu de la vue complète, intact et affiché ---

/// Une image de la zone pour la note `id`, avec ses images (dossier inexistant : les images
/// finissent en « introuvable », leur place est réservée d'après l'`ImageRef`).
fn image_note(
    ctx: &Context,
    r: &mut Redaction,
    images: &mut Images,
    id: &str,
    events: Vec<Event>,
) -> FullOutput {
    let dossier = std::env::temp_dir().join("36note-essai-sans-images");
    image_note_dans(ctx, r, images, id, &dossier, events)
}

/// Comme `image_note`, avec ce dossier des données.
fn image_note_dans(
    ctx: &Context,
    r: &mut Redaction,
    images: &mut Images,
    id: &str,
    dossier: &std::path::Path,
    events: Vec<Event>,
) -> FullOutput {
    let entree = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(600.0, 300.0))),
        events,
        ..Default::default()
    };
    let t = theme();
    ctx.run(entree, |ctx| {
        CentralPanel::default().frame(Frame::NONE).show(ctx, |ui| {
            let note = Note {
                id,
                images,
                proprietaire: Id::new(("essai", id)),
                dossier,
            };
            r.afficher_note(ui, &t, Some(note));
        });
    })
}

fn formes(sortie: FullOutput) -> Vec<Shape> {
    let mut formes = Vec::new();
    for c in sortie.shapes {
        aplatir(c.shape, &mut formes);
    }
    formes
}

fn texte_copie(sortie: &FullOutput) -> Option<String> {
    sortie.platform_output.commands.iter().find_map(|c| match c {
        egui::OutputCommand::CopyText(t) => Some(t.clone()),
        _ => None,
    })
}

fn bloc_image(largeur: i32, hauteur: i32) -> Block {
    let mut image = ImageRef::nouvelle("img-essai", "clé-inventée");
    image.width = largeur;
    image.height = hauteur;
    Block {
        genre: BlockType::Image,
        image: Some(image),
        ..Block::default()
    }
}

fn clic_sur(ctx: &Context, r: &mut Redaction, images: &mut Images, id: &str, p: Pos2) -> FullOutput {
    let bouton = |pressed| Event::PointerButton {
        pos: p,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    image_note(ctx, r, images, id, vec![Event::PointerMoved(p)]);
    image_note(ctx, r, images, id, vec![bouton(true)]);
    image_note(ctx, r, images, id, vec![bouton(false)])
}

#[test]
fn image_sur_ses_rangees_et_le_curseur_la_saute() {
    let ctx = Context::default();
    let mut images = Images::nouvelles(std::env::temp_dir().join("36note-essai-sans-images"));
    let mut r = zone(vec![
        bloc("avant", BlockType::Text),
        bloc_image(400, 300),
        bloc("après", BlockType::Text),
    ]);
    image_note(&ctx, &mut r, &mut images, "n1", vec![]);
    let f = formes(image_note(&ctx, &mut r, &mut images, "n1", vec![]));
    let n = numeros(&f);
    assert_eq!(
        n.iter().map(|(t, _)| t.as_str()).collect::<Vec<_>>(),
        ["1", "2", "3"]
    );
    // Mode rapide : au plus la moitié des 300 px de la zone, soit 150 px → 7 rangées de 22 px.
    assert_eq!(n[2].1 - n[1].1, 7.0 * HAUTEUR_LIGNE);
    assert_eq!(n[1].1 - n[0].1, HAUTEUR_LIGNE);
    // Flèche bas depuis « avant » : le curseur saute l'image.
    image_note(
        &ctx,
        &mut r,
        &mut images,
        "n1",
        vec![
            touche(Key::Home, Modifiers::NONE),
            touche(Key::ArrowDown, Modifiers::NONE),
        ],
    );
    assert_eq!(r.edition.curseur.ligne, 2);
    image_note(
        &ctx,
        &mut r,
        &mut images,
        "n1",
        vec![touche(Key::ArrowUp, Modifiers::NONE)],
    );
    assert_eq!(r.edition.curseur.ligne, 0);
    // Sans note (zone seule), l'image reste un libellé d'une rangée.
    let mut seule = zone(vec![bloc("avant", BlockType::Text), bloc_image(400, 300)]);
    let f = image(&ctx, &mut seule, 600.0, 300.0, vec![]);
    assert!(textes(&f).iter().any(|t| t.galley.job.text == "[Image]"));
}

#[test]
fn bloc_d_une_version_plus_recente() {
    let ctx = Context::default();
    let mut r = zone(vec![
        bloc("x", BlockType::Text),
        bloc("formule", BlockType::Inconnu("FORMULE".into())),
    ]);
    let f = image(&ctx, &mut r, 600.0, 300.0, vec![]);
    assert!(
        textes(&f)
            .iter()
            .any(|t| t.galley.job.text == "[Contenu d’une version plus récente de 36Note]")
    );
}

fn trouver_texte<'a>(f: &'a [Shape], cherche: &str) -> Option<&'a TextShape> {
    textes(f).into_iter().find(|t| t.galley.job.text == cherche)
}

#[test]
fn bandeau_de_la_vue_complete() {
    const MESSAGE: &str = "Cette note contient des mises en forme de la vue complète.";
    let ctx = Context::default();
    let mut images = Images::nouvelles(std::env::temp_dir().join("36note-essai-sans-images"));
    // Note ordinaire (gras, liste) : pas de bandeau.
    let mut simple = zone(vec![{
        let mut b = bloc("gras", BlockType::Text);
        b.spans = vec![gras(0, 4)];
        b
    }]);
    let f = formes(image_note(&ctx, &mut simple, &mut images, "simple", vec![]));
    assert!(trouver_texte(&f, MESSAGE).is_none());
    // Une taille (« Grand », de la vue complète) : bandeau de 22 px en tête, le texte commence
    // dessous. Couleur, surligneur et souligné n'en sont plus (FR-143).
    let colore = || {
        let mut b = bloc("grand", BlockType::Text);
        b.spans = vec![StyleSpan {
            size_step: 2,
            ..StyleSpan::nouvelle(0, 5)
        }];
        zone(vec![b])
    };
    let mut r = colore();
    image_note(&ctx, &mut r, &mut images, "n2", vec![]);
    let f = formes(image_note(&ctx, &mut r, &mut images, "n2", vec![]));
    assert!(trouver_texte(&f, MESSAGE).is_some());
    let sans_bandeau = numeros(&formes(image_note(
        &ctx,
        &mut simple,
        &mut images,
        "simple",
        vec![],
    )))[0]
        .1;
    assert_eq!(numeros(&f)[0].1 - sans_bandeau, BANDEAU);
    // « Ouvrir dans la vue complète » : demande transmise avec l'id de la note.
    let bouton = trouver_texte(&f, "Ouvrir dans la vue complète").map(|t| t.visual_bounding_rect().center());
    let Some(bouton) = bouton else {
        panic!("bouton absent")
    };
    clic_sur(&ctx, &mut r, &mut images, "n2", bouton);
    assert_eq!(prendre_demande_vue_complete(&ctx).as_deref(), Some("n2"));
    assert_eq!(prendre_demande_vue_complete(&ctx), None, "prise une seule fois");
    assert_eq!(note_pour_vue_complete(&ctx).as_deref(), Some("n2"));
    // Croix (peinte, FR-125) : masqué pour cette note pendant la session, même rouverte dans
    // un autre onglet.
    let f = formes(image_note(&ctx, &mut r, &mut images, "n2", vec![]));
    assert!(trouver_texte(&f, "\u{2715}").is_none(), "jamais le glyphe");
    let Some(&croix) = crate::icones::tests::centres_des_croix(&f).first() else {
        panic!("croix absente")
    };
    clic_sur(&ctx, &mut r, &mut images, "n2", croix);
    let mut rouverte = colore();
    image_note(&ctx, &mut rouverte, &mut images, "n2", vec![]);
    let f = formes(image_note(&ctx, &mut rouverte, &mut images, "n2", vec![]));
    assert!(trouver_texte(&f, MESSAGE).is_none());
    assert_eq!(numeros(&f)[0].1, sans_bandeau);
    // Une autre note colorée garde le sien.
    let mut autre = colore();
    image_note(&ctx, &mut autre, &mut images, "n3", vec![]);
    let f = formes(image_note(&ctx, &mut autre, &mut images, "n3", vec![]));
    assert!(trouver_texte(&f, MESSAGE).is_some());
}

#[test]
fn copier_un_tableau_en_tsv_couper_refuse_suppr_l_efface() {
    let ctx = Context::default();
    let mut images = Images::nouvelles(std::env::temp_dir().join("36note-essai-sans-images"));
    let mut tableau = TableData::de_taille(2, 2, true);
    tableau.rows = vec![vec!["A".into(), "B".into()], vec!["1".into(), "2".into()]];
    let mut r = zone(vec![
        bloc("avant", BlockType::Text),
        Block {
            genre: BlockType::Table,
            table: Some(tableau),
            ..Block::default()
        },
        bloc("après", BlockType::Text),
    ]);
    image_note(&ctx, &mut r, &mut images, "n4", vec![]);
    r.edition.selectionner_ligne(0, false);
    r.edition.selectionner_ligne(1, true);
    let sortie = image_note(&ctx, &mut r, &mut images, "n4", vec![Event::Copy]);
    assert_eq!(texte_copie(&sortie).as_deref(), Some("avant\nA\tB\n1\t2\n"));
    let avant = r.edition.doc.vers_blocs();
    let sortie = image_note(&ctx, &mut r, &mut images, "n4", vec![Event::Cut]);
    assert_eq!(texte_copie(&sortie), None, "couper refusé : rien copié");
    assert_eq!(r.edition.doc.vers_blocs(), avant, "couper refusé : rien supprimé");
    // Suppr sur la même sélection : le texte et le tableau partent, sans confirmation (FR-147) ;
    // Ctrl+Z rend tout.
    image_note(
        &ctx,
        &mut r,
        &mut images,
        "n4",
        vec![touche(Key::Delete, Modifiers::NONE)],
    );
    let apres = r.edition.doc.vers_blocs();
    assert_eq!(apres.iter().filter(|b| b.genre == BlockType::Table).count(), 0);
    assert!(r.edition.annuler());
    assert_eq!(
        r.edition.doc.vers_blocs(),
        avant,
        "Ctrl+Z rend le texte et le tableau"
    );
}

/// Critère de non-perte (FR-038) : chaque note du document Android des vecteurs est ouverte,
/// du texte est tapé dans un bloc, la note est enregistrée → les autres blocs sont identiques
/// en JSON, et dans le bloc modifié seules les bornes des portions ont bougé.
#[test]
fn document_android_sans_perte_apres_une_saisie() {
    use note36_core::modele::Note36Document;
    let chemin = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/vecteurs/android/document.json");
    let Ok(contenu) = std::fs::read_to_string(&chemin) else {
        eprintln!("document Android absent (FR-002) : test sauté");
        return;
    };
    let vecteur: serde_json::Value = serde_json::from_str(contenu.trim_start_matches('\u{feff}')).unwrap();
    let document: Note36Document = serde_json::from_str(vecteur["note36Texte"].as_str().unwrap()).unwrap();
    let json = |b: &Block| serde_json::to_value(b).unwrap();
    let mut notes_modifiees = 0;
    for item in &document.items {
        let mut r = Redaction::new(Document::depuis_blocs(item.blocks.clone()));
        // Une ligne de texte non vide, au milieu de son bloc si possible.
        let Some(ligne) =
            (0..r.edition.nb_lignes()).find(|&n| !r.edition.est_atomique(n) && r.edition.longueur(n) > 1)
        else {
            continue;
        };
        let colonne = r.edition.longueur(ligne) / 2;
        let (bloc_vise, _) = r.edition.doc.bloc_de_ligne(ligne).unwrap();
        r.edition.aller(Position::new(ligne, colonne), false);
        r.edition.inserer("é");
        let apres = r.edition.doc.vers_blocs();
        assert_eq!(apres.len(), item.blocks.len(), "note {}", item.id);
        for (i, (avant, maintenant)) in item.blocks.iter().zip(&apres).enumerate() {
            if i != bloc_vise {
                assert_eq!(json(maintenant), json(avant), "note {}, bloc {i}", item.id);
                continue;
            }
            // Le bloc modifié : tout pareil hors texte et bornes des portions.
            let mut recale = maintenant.clone();
            recale.text = avant.text.clone();
            assert_eq!(recale.spans.len(), avant.spans.len(), "note {}", item.id);
            for (s, a) in recale.spans.iter_mut().zip(&avant.spans) {
                s.start = a.start;
                s.end = a.end;
            }
            assert_eq!(json(&recale), json(avant), "note {}, bloc modifié", item.id);
            assert_eq!(maintenant.text.chars().count(), avant.text.chars().count() + 1);
        }
        notes_modifiees += 1;
    }
    assert!(notes_modifiees > 0);
}

#[test]
fn copier_une_image_seule_la_met_en_image() {
    // Dossier des données jetable, nom unique (processus + instant).
    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let dossier = std::env::temp_dir().join(format!("36note-essai-copie-{}-{unique}", std::process::id()));
    std::fs::create_dir_all(&dossier).unwrap();
    let pixels = image::RgbaImage::from_fn(3, 2, |x, y| image::Rgba([x as u8 * 80, y as u8 * 120, 7, 255]));
    let mut png = std::io::Cursor::new(Vec::new());
    pixels.write_to(&mut png, image::ImageFormat::Png).unwrap();
    let reference =
        note36_core::images::enregistrer_octets(&dossier, png.get_ref(), "image/png", 3, 2).unwrap();
    let mut images = Images::nouvelles(dossier.clone());
    let ctx = Context::default();
    let mut r = zone(vec![
        bloc("avant", BlockType::Text),
        Block {
            genre: BlockType::Image,
            image: Some(reference),
            ..Block::default()
        },
        bloc("après", BlockType::Text),
    ]);
    image_note_dans(&ctx, &mut r, &mut images, "n5", &dossier, vec![]);
    r.edition.selectionner_ligne(1, false);
    let sortie = image_note_dans(&ctx, &mut r, &mut images, "n5", &dossier, vec![Event::Copy]);
    let copiee = sortie.platform_output.commands.iter().find_map(|c| match c {
        egui::OutputCommand::CopyImage(i) => Some(i.size),
        _ => None,
    });
    assert_eq!(copiee, Some([3, 2]));
    assert_eq!(texte_copie(&sortie), None);
    // Couper l'image seule (FR-136) : copiée comme image, effacée ; Ctrl+Z la rend.
    let avant = r.edition.doc.vers_blocs();
    let sortie = image_note_dans(&ctx, &mut r, &mut images, "n5", &dossier, vec![Event::Cut]);
    assert!(
        sortie
            .platform_output
            .commands
            .iter()
            .any(|c| matches!(c, egui::OutputCommand::CopyImage(i) if i.size == [3, 2]))
    );
    assert_eq!(r.edition.doc.nb_lignes(), 2, "avant, après");
    r.edition.annuler();
    assert_eq!(r.edition.doc.vers_blocs(), avant);
    // Mêlée à du texte, elle ne part pas avec Couper (seul le texte se copierait).
    r.edition.tout_selectionner();
    image_note_dans(&ctx, &mut r, &mut images, "n5", &dossier, vec![Event::Cut]);
    assert!(
        r.edition
            .doc
            .vers_blocs()
            .iter()
            .any(|b| b.genre == BlockType::Image),
        "l'image reste"
    );
    drop(images);
    let _ = std::fs::remove_dir_all(&dossier);
}

// --- FR-034 : barre de mise en forme minimale ---

/// Une image avec la barre (panneau du haut, 28 px) au-dessus de la zone.
fn image_avec_barre(
    ctx: &Context,
    r: &mut Redaction,
    events: Vec<Event>,
    modifiers: Modifiers,
) -> Vec<Shape> {
    let entree = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800.0, 300.0))),
        events,
        modifiers,
        ..Default::default()
    };
    let t = theme();
    formes(ctx.run(entree, |ctx| {
        egui::TopBottomPanel::top("barre-essai")
            .exact_height(28.0)
            .show(ctx, |ui| barre::afficher(ui, ui.max_rect(), &t));
        CentralPanel::default()
            .frame(Frame::NONE)
            .show(ctx, |ui| r.afficher(ui, &t));
    }))
}

fn porte(r: &Redaction, attribut: Attribut) -> bool {
    r.edition.doc.blocs()[0].spans.iter().any(|s| s.a(attribut))
}

#[test]
fn raccourcis_de_mise_en_forme() {
    let ctx = Context::default();
    let mut r = zone(vec![bloc("pain lait", BlockType::Text)]);
    // Zone sans titre (la ligne 0 n'est pas le titre simple d'une note rapide).
    r.titre_en_gras = false;
    image(&ctx, &mut r, 600.0, 300.0, vec![]);
    r.edition.aller(Position::new(0, 2), false);
    image(
        &ctx,
        &mut r,
        600.0,
        300.0,
        vec![touche(Key::B, Modifiers::COMMAND)],
    );
    assert!(porte(&r, Attribut::Gras));
    let s = &r.edition.doc.blocs()[0].spans[0];
    assert_eq!((s.start, s.end), (0, 4), "le mot sous le curseur");
    image(
        &ctx,
        &mut r,
        600.0,
        300.0,
        vec![touche(Key::I, Modifiers::COMMAND)],
    );
    assert!(porte(&r, Attribut::Italique));
    // Ctrl+Maj+X arrive en `Cut` (egui-winit) : barré, rien de coupé.
    let ctrl_maj = Modifiers::COMMAND | Modifiers::SHIFT;
    image_modifiee(&ctx, &mut r, 600.0, 300.0, vec![Event::Cut], ctrl_maj);
    assert!(porte(&r, Attribut::Barre));
    assert_eq!(lignes(&r), ["pain lait"]);
    // AltGr (Ctrl+Alt) + B n'est pas Gras.
    let generation = r.edition.generation;
    image(
        &ctx,
        &mut r,
        600.0,
        300.0,
        vec![touche(Key::B, Modifiers::COMMAND | Modifiers::ALT)],
    );
    assert_eq!(r.edition.generation, generation);
    // Ctrl+K : fenêtre « Lien », l'adresse tapée puis Entrée.
    r.edition.fin(false, true);
    image(
        &ctx,
        &mut r,
        600.0,
        300.0,
        vec![touche(Key::K, Modifiers::COMMAND)],
    );
    image(&ctx, &mut r, 600.0, 300.0, vec![]);
    let f = image(&ctx, &mut r, 600.0, 300.0, vec![texte(" exemple.fr")]);
    assert!(textes(&f).iter().any(|t| t.galley.job.text == "Adresse"));
    image(
        &ctx,
        &mut r,
        600.0,
        300.0,
        vec![touche(Key::Enter, Modifiers::NONE)],
    );
    image(&ctx, &mut r, 600.0, 300.0, vec![]);
    assert_eq!(lignes(&r), ["pain laithttps://exemple.fr"]);
    // Échap ferme sans rien insérer.
    image(
        &ctx,
        &mut r,
        600.0,
        300.0,
        vec![touche(Key::K, Modifiers::COMMAND)],
    );
    image(&ctx, &mut r, 600.0, 300.0, vec![texte("x.fr")]);
    image(
        &ctx,
        &mut r,
        600.0,
        300.0,
        vec![touche(Key::Escape, Modifiers::NONE)],
    );
    image(&ctx, &mut r, 600.0, 300.0, vec![]);
    assert_eq!(lignes(&r), ["pain laithttps://exemple.fr"]);
}

/// Centre du bouton dessiné avec cette lettre (15 px) dans la barre.
fn bouton_lettre(f: &[Shape], lettre: &str) -> Option<Pos2> {
    textes(f)
        .into_iter()
        .find(|t| t.galley.job.text == lettre && t.galley.job.sections[0].format.font_id.size == 15.0)
        .map(|t| t.visual_bounding_rect().center())
}

fn cliquer_barre(ctx: &Context, r: &mut Redaction, p: Pos2) {
    let bouton = |pressed| Event::PointerButton {
        pos: p,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    image_avec_barre(ctx, r, vec![Event::PointerMoved(p)], Modifiers::NONE);
    image_avec_barre(ctx, r, vec![bouton(true)], Modifiers::NONE);
    image_avec_barre(ctx, r, vec![bouton(false)], Modifiers::NONE);
}

#[test]
fn la_barre_montre_l_etat_et_agit() {
    let ctx = Context::default();
    let mut tableau = TableData::de_taille(1, 2, false);
    tableau.rows = vec![vec!["a".into(), "b".into()]];
    let mut r = zone(vec![
        bloc("Été chaud", BlockType::Text),
        Block {
            genre: BlockType::Table,
            table: Some(tableau),
            ..Block::default()
        },
    ]);
    r.titre_en_gras = false;
    image_avec_barre(&ctx, &mut r, vec![], Modifiers::NONE);
    let f = image_avec_barre(&ctx, &mut r, vec![], Modifiers::NONE);
    assert!(
        textes(&f)
            .iter()
            .any(|t| t.galley.job.text == barre::SANS_SYNCHRO)
    );
    let etat = barre::etat(&ctx).unwrap_or_default();
    assert!(etat.possible && !etat.gras);
    // « G » : le mot sous le curseur passe en gras, le bouton s'enfonce.
    r.edition.aller(Position::new(0, 1), false);
    let Some(g) = bouton_lettre(&f, "G") else {
        panic!("bouton G absent")
    };
    // Tout tient dans la barre de 28 px, à gauche de l'état de synchro.
    let synchro = textes(&f)
        .into_iter()
        .find(|t| t.galley.job.text == barre::SANS_SYNCHRO)
        .map(|t| t.visual_bounding_rect());
    let Some(synchro) = synchro else {
        panic!("état de synchro absent")
    };
    for lettre in ["G", "I", "S"] {
        let Some(p) = bouton_lettre(&f, lettre) else {
            panic!("bouton {lettre} absent")
        };
        assert!(
            p.y > 3.0 && p.y < 25.0 && p.x < synchro.left(),
            "{lettre} : {p:?}"
        );
    }
    assert!(synchro.right() <= 800.0 - 30.0 && synchro.top() >= 0.0 && synchro.bottom() <= 28.0);
    cliquer_barre(&ctx, &mut r, g);
    assert!(porte(&r, Attribut::Gras));
    image_avec_barre(&ctx, &mut r, vec![], Modifiers::NONE);
    assert!(barre::etat(&ctx).is_some_and(|e| e.gras));
    // Re-clic : retiré.
    cliquer_barre(&ctx, &mut r, g);
    assert!(!porte(&r, Attribut::Gras));
    // Niveau de titre et puces (actions de la barre).
    barre::demander(&ctx, barre::Action::Titre(Some(2)));
    image_avec_barre(&ctx, &mut r, vec![], Modifiers::NONE);
    image_avec_barre(&ctx, &mut r, vec![], Modifiers::NONE);
    assert_eq!(barre::etat(&ctx).and_then(|e| e.titre), Some(2));
    barre::demander(&ctx, barre::Action::Titre(None));
    barre::demander(&ctx, barre::Action::Puces);
    image_avec_barre(&ctx, &mut r, vec![], Modifiers::NONE);
    image_avec_barre(&ctx, &mut r, vec![], Modifiers::NONE);
    assert!(barre::etat(&ctx).is_some_and(|e| e.liste));
    // Sélection sur le tableau seul : tout est grisé et sans effet.
    r.edition.selectionner_ligne(1, false);
    image_avec_barre(&ctx, &mut r, vec![], Modifiers::NONE);
    assert!(barre::etat(&ctx).is_some_and(|e| !e.possible));
    let avant = r.edition.doc.vers_blocs();
    barre::demander(&ctx, barre::Action::Basculer(Attribut::Gras));
    image_avec_barre(&ctx, &mut r, vec![], Modifiers::NONE);
    assert_eq!(r.edition.doc.vers_blocs(), avant);
    // Sans zone affichée (note verrouillée…), plus d'état : la barre grise tout.
    let entree = RawInput::default();
    let t = theme();
    let _ = ctx.run(entree.clone(), |ctx| {
        egui::TopBottomPanel::top("barre-essai").show(ctx, |ui| barre::afficher(ui, ui.max_rect(), &t));
    });
    let _ = ctx.run(entree, |_| {});
    assert_eq!(barre::etat(&ctx), None);
}

// --- FR-041 : annuler / rétablir ---

/// Une image à l'instant `t` (secondes), pour l'horloge de l'historique.
fn image_a(ctx: &Context, r: &mut Redaction, t: f64, events: Vec<Event>, modifiers: Modifiers) {
    let entree = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(600.0, 300.0))),
        events,
        modifiers,
        time: Some(t),
        ..Default::default()
    };
    let th = theme();
    let _ = ctx.run(entree, |ctx| {
        CentralPanel::default()
            .frame(Frame::NONE)
            .show(ctx, |ui| r.afficher(ui, &th));
    });
}

const CTRL: Modifiers = Modifiers::COMMAND;

#[test]
fn frappes_regroupees_puis_annulees_et_retablies() {
    let ctx = Context::default();
    let mut r = zone(vec![bloc("", BlockType::Text)]);
    image_a(&ctx, &mut r, 1.0, vec![], Modifiers::NONE);
    let mut t = 2.0;
    for c in "Bonjour".chars() {
        image_a(&ctx, &mut r, t, vec![texte(&c.to_string())], Modifiers::NONE);
        t += 0.2;
    }
    // Pause de 2 s : nouvelle étape.
    t += 2.0;
    image_a(&ctx, &mut r, t, vec![texte(" monde")], Modifiers::NONE);
    assert_eq!(lignes(&r), ["Bonjour monde"]);
    t += 0.1;
    image_a(&ctx, &mut r, t, vec![touche(Key::Z, CTRL)], CTRL);
    assert_eq!(lignes(&r), ["Bonjour"]);
    assert_eq!(
        r.edition.curseur,
        Position::new(0, 7),
        "le curseur revient à l'étape"
    );
    image_a(&ctx, &mut r, t, vec![touche(Key::Z, CTRL)], CTRL);
    assert_eq!(lignes(&r), [""]);
    image_a(&ctx, &mut r, t, vec![touche(Key::Z, CTRL)], CTRL);
    assert_eq!(lignes(&r), [""], "rien de plus à annuler");
    image_a(&ctx, &mut r, t, vec![touche(Key::Y, CTRL)], CTRL);
    assert_eq!(lignes(&r), ["Bonjour"]);
    let ctrl_maj = CTRL | Modifiers::SHIFT;
    image_a(&ctx, &mut r, t, vec![touche(Key::Z, ctrl_maj)], ctrl_maj);
    assert_eq!(lignes(&r), ["Bonjour monde"]);
    // Après une annulation, taper efface ce qui restait à rétablir.
    image_a(&ctx, &mut r, t, vec![touche(Key::Z, CTRL)], CTRL);
    image_a(&ctx, &mut r, t + 0.1, vec![texte("!")], Modifiers::NONE);
    image_a(&ctx, &mut r, t + 0.2, vec![touche(Key::Y, CTRL)], CTRL);
    assert_eq!(lignes(&r), ["Bonjour!"]);
}

#[test]
fn mise_en_forme_et_collage_une_etape_chacun() {
    let ctx = Context::default();
    let mut r = zone(vec![bloc("", BlockType::Text)]);
    r.titre_en_gras = false;
    image_a(&ctx, &mut r, 1.0, vec![], Modifiers::NONE);
    image_a(&ctx, &mut r, 1.1, vec![texte("pain")], Modifiers::NONE);
    image_a(
        &ctx,
        &mut r,
        1.2,
        vec![touche(Key::A, CTRL), touche(Key::B, CTRL)],
        CTRL,
    );
    let gras = r.edition.doc.vers_blocs();
    assert!(gras[0].spans[0].bold);
    image_a(
        &ctx,
        &mut r,
        1.3,
        vec![touche(Key::End, Modifiers::NONE)],
        Modifiers::NONE,
    );
    image_a(
        &ctx,
        &mut r,
        1.4,
        vec![Event::Paste(" et lait".into())],
        Modifiers::NONE,
    );
    assert_eq!(lignes(&r), ["pain et lait"]);
    // Annuler le collage, puis le gras : le texte reste, seules les portions changent.
    image_a(&ctx, &mut r, 1.5, vec![touche(Key::Z, CTRL)], CTRL);
    assert_eq!(r.edition.doc.vers_blocs(), gras);
    image_a(&ctx, &mut r, 1.6, vec![touche(Key::Z, CTRL)], CTRL);
    assert_eq!(lignes(&r), ["pain"]);
    assert!(r.edition.doc.blocs()[0].spans.is_empty());
    // Aller-retour : les portions reviennent à l'identique.
    image_a(&ctx, &mut r, 1.7, vec![touche(Key::Y, CTRL)], CTRL);
    assert_eq!(r.edition.doc.vers_blocs(), gras);
}

#[test]
fn texte_recharge_de_l_exterieur_historique_remis_a_zero() {
    let ctx = Context::default();
    let mut r = zone(vec![bloc("", BlockType::Text)]);
    image_a(&ctx, &mut r, 1.0, vec![texte("local")], Modifiers::NONE);
    // Comme `Contenu::recharger` (FR-039) : le document est remplacé directement.
    r.edition.doc = Document::depuis_blocs(vec![bloc("venu du téléphone", BlockType::Text)]);
    r.edition.generation += 1;
    image_a(&ctx, &mut r, 3.0, vec![touche(Key::Z, CTRL)], CTRL);
    assert_eq!(lignes(&r), ["venu du téléphone"]);
    assert!(r.edition.historique_efface);
    assert!(!r.edition.peut_annuler());
}

#[test]
fn historique_garde_quand_l_onglet_est_ferme_puis_rouvert() {
    let ctx = Context::default();
    let mut images = Images::nouvelles(std::env::temp_dir().join("36note-essai-sans-images"));
    let mut r = zone(vec![bloc("", BlockType::Text)]);
    image_note(&ctx, &mut r, &mut images, "n7", vec![]);
    image_note(&ctx, &mut r, &mut images, "n7", vec![texte("gardé")]);
    let blocs = r.edition.doc.vers_blocs();
    drop(r);
    // Rouvert avec le même texte : on peut annuler la frappe d'avant la fermeture.
    let mut rouvert = zone(blocs.clone());
    image_note(&ctx, &mut rouvert, &mut images, "n7", vec![]);
    assert!(rouvert.edition.peut_annuler());
    image_note(&ctx, &mut rouvert, &mut images, "n7", vec![touche(Key::Z, CTRL)]);
    assert_eq!(lignes(&rouvert), [""]);
    drop(rouvert);
    // Rouvert alors que le texte a changé ailleurs : historique neuf.
    let mut change = zone(vec![bloc("autre texte", BlockType::Text)]);
    image_note(&ctx, &mut change, &mut images, "n7", vec![]);
    assert!(!change.edition.peut_annuler());
}

/// Note protégée refermée ou reverrouillée : son texte ne reste pas dans la mémoire d'egui.
#[test]
fn historique_d_une_note_protegee_oublie_a_la_fermeture() {
    let ctx = Context::default();
    let mut images = Images::nouvelles(std::env::temp_dir().join("36note-essai-sans-images"));
    for protegee in [false, true] {
        let mut r = zone(vec![bloc("", BlockType::Text)]);
        r.signaler_note_protegee(protegee);
        image_note(&ctx, &mut r, &mut images, "n8", vec![]);
        image_note(&ctx, &mut r, &mut images, "n8", vec![texte("code du portail")]);
        drop(r);
        let garde = ctx.data_mut(|d| {
            d.remove_temp::<Option<Arc<note36_core::historique::Historique>>>(id_historique("n8"))
        });
        assert_eq!(garde.flatten().is_some(), !protegee, "protégée : {protegee}");
    }
}

#[test]
fn annuler_et_retablir_par_la_barre() {
    let ctx = Context::default();
    let mut r = zone(vec![bloc("", BlockType::Text)]);
    image_a(&ctx, &mut r, 1.0, vec![texte("menu")], Modifiers::NONE);
    image_a(&ctx, &mut r, 1.1, vec![], Modifiers::NONE);
    assert!(barre::etat(&ctx).is_some_and(|e| e.annuler && !e.retablir));
    barre::demander_action(&ctx, barre::Action::Annuler);
    image_a(&ctx, &mut r, 1.2, vec![], Modifiers::NONE);
    assert_eq!(lignes(&r), [""]);
    assert!(barre::etat(&ctx).is_some_and(|e| !e.annuler && e.retablir));
    barre::demander_action(&ctx, barre::Action::Retablir);
    image_a(&ctx, &mut r, 1.3, vec![], Modifiers::NONE);
    assert_eq!(lignes(&r), ["menu"]);
}

/// D-001 / D-030 : la première ligne (titre de la note) est en gras à l'écran, sans portion
/// enregistrée.
#[test]
fn titre_en_gras_sans_portion_enregistree() {
    let ctx = Context::default();
    let mut r = zone(vec![bloc("Courses\npain", BlockType::Text)]);
    let f = image(&ctx, &mut r, 600.0, 300.0, vec![]);
    // Avec Hack, le gras est un second passage du même texte : la ligne 0 est peinte deux fois.
    assert_eq!(
        textes(&f)
            .iter()
            .filter(|t| t.galley.job.text == "Courses")
            .count(),
        2
    );
    assert_eq!(
        textes(&f).iter().filter(|t| t.galley.job.text == "pain").count(),
        1
    );
    assert!(r.edition.doc.blocs()[0].spans.is_empty());
}

// --- FR-035 (partie édition, D-030) : lignes, presse-papiers, zoom ---

#[test]
fn dupliquer_supprimer_et_deplacer_la_ligne_au_clavier() {
    let ctx = Context::default();
    let mut r = zone(vec![bloc("titre\nun\ndeux", BlockType::Text)]);
    image_a(&ctx, &mut r, 1.0, vec![], Modifiers::NONE);
    r.edition.aller(Position::new(1, 1), false);
    image_a(&ctx, &mut r, 1.1, vec![touche(Key::D, CTRL)], CTRL);
    assert_eq!(lignes(&r), ["titre", "un", "un", "deux"]);
    assert_eq!(r.edition.curseur, Position::new(2, 1));
    let alt = Modifiers::ALT;
    image_a(&ctx, &mut r, 1.2, vec![touche(Key::ArrowDown, alt)], alt);
    assert_eq!(lignes(&r), ["titre", "un", "deux", "un"]);
    assert_eq!(r.edition.curseur, Position::new(3, 1));
    image_a(&ctx, &mut r, 1.3, vec![touche(Key::ArrowUp, alt)], alt);
    assert_eq!(lignes(&r), ["titre", "un", "un", "deux"]);
    let ctrl_maj = CTRL | Modifiers::SHIFT;
    image_a(&ctx, &mut r, 1.4, vec![touche(Key::L, ctrl_maj)], ctrl_maj);
    assert_eq!(lignes(&r), ["titre", "un", "deux"]);
    // Chaque action est une étape d'annulation.
    image_a(&ctx, &mut r, 1.5, vec![touche(Key::Z, CTRL)], CTRL);
    assert_eq!(lignes(&r), ["titre", "un", "un", "deux"]);
    // Par la barre (menus de l'application).
    barre::demander_action(&ctx, barre::Action::DupliquerLigne);
    image_a(&ctx, &mut r, 1.6, vec![], Modifiers::NONE);
    assert_eq!(lignes(&r).len(), 5);
    barre::demander_action(&ctx, barre::Action::SupprimerLigne);
    image_a(&ctx, &mut r, 1.7, vec![], Modifiers::NONE);
    assert_eq!(lignes(&r).len(), 4);
}

#[test]
fn couper_copier_coller_passent_par_le_systeme() {
    let ctx = Context::default();
    let mut r = zone(vec![bloc("abc", BlockType::Text)]);
    image_a(&ctx, &mut r, 1.0, vec![], Modifiers::NONE);
    let mut commandes = |action| {
        barre::demander_action(&ctx, action);
        let entree = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(600.0, 300.0))),
            ..Default::default()
        };
        let t = theme();
        let sortie = ctx.run(entree, |ctx| {
            CentralPanel::default()
                .frame(Frame::NONE)
                .show(ctx, |ui| r.afficher(ui, &t));
        });
        sortie
            .viewport_output
            .values()
            .flat_map(|v| v.commands.clone())
            .collect::<Vec<_>>()
    };
    assert!(commandes(barre::Action::Couper).contains(&egui::ViewportCommand::RequestCut));
    assert!(commandes(barre::Action::Copier).contains(&egui::ViewportCommand::RequestCopy));
    assert!(commandes(barre::Action::Coller).contains(&egui::ViewportCommand::RequestPaste));
}

#[test]
fn zoom_du_texte_seul() {
    let ctx = Context::default();
    let mut r = zone(vec![bloc("titre\nun", BlockType::Text)]);
    let f = image(&ctx, &mut r, 600.0, 300.0, vec![]);
    // Écart entre les rangées des lignes 1 et 2 (haut des textes « titre » et « un »).
    let ecart = |f: &[Shape]| {
        let centre = |texte: &str| {
            textes(f)
                .iter()
                .find(|t| t.galley.job.text == texte)
                .map_or(0.0, |t| t.pos.y)
        };
        (centre("un") - centre("titre")).round()
    };
    assert_eq!(ecart(&f), 22.0);
    // Ctrl++ deux fois : 120 %, rangées de 26 px (22 × 1,2 arrondi), texte 16,8 px.
    image(
        &ctx,
        &mut r,
        600.0,
        300.0,
        vec![touche(Key::Plus, CTRL), touche(Key::Equals, CTRL)],
    );
    assert_eq!(zoom(&ctx), 1.2);
    let f = image(&ctx, &mut r, 600.0, 300.0, vec![]);
    assert_eq!(ecart(&f), 26.0);
    assert!(
        textes(&f).iter().any(|t| t.galley.job.text == "un"
            && (t.galley.job.sections[0].format.font_id.size - 16.8).abs() < 0.01)
    );
    // Le zoom de toute l'interface d'egui n'a pas bougé.
    assert_eq!(ctx.zoom_factor(), 1.0);
    // Bornes 50 et 300 %, Ctrl+0 → 100 %.
    for _ in 0..30 {
        image(&ctx, &mut r, 600.0, 300.0, vec![touche(Key::Minus, CTRL)]);
    }
    assert_eq!(zoom(&ctx), 0.5);
    barre::demander_action(&ctx, barre::Action::ZoomAvant);
    image(&ctx, &mut r, 600.0, 300.0, vec![]);
    assert_eq!(zoom(&ctx), 0.6);
    definir_zoom(&ctx, 9.0);
    assert_eq!(zoom(&ctx), 3.0);
    image(&ctx, &mut r, 600.0, 300.0, vec![touche(Key::Num0, CTRL)]);
    assert_eq!(zoom(&ctx), 1.0);
}

// --- FR-123 : un cran de molette = un cran de zoom ---

/// Fait tourner la zone `secondes` à `images_par_s`, avec ces crans de molette (Ctrl tenu,
/// `LineDelta` de winit sous Windows) envoyés aux images indiquées ; rend le zoom après chaque
/// image et vérifie qu'aucune ne fait défiler la page.
fn molette_ctrl(images_par_s: f64, secondes: f64, crans: &[(usize, f32)]) -> Vec<f32> {
    let ctx = Context::default();
    let mut r = zone(vec![bloc(&"ligne\n".repeat(200), BlockType::Text)]);
    let t = theme();
    let dt = 1.0 / images_par_s;
    let mut zooms = Vec::new();
    for n in 0..(secondes * images_par_s) as usize {
        let mut events = vec![Event::PointerMoved(Pos2::new(300.0, 150.0))];
        for &(image, lignes) in crans {
            if image == n {
                events.push(Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Line,
                    delta: vec2(0.0, lignes),
                    modifiers: CTRL,
                });
            }
        }
        let entree = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(600.0, 300.0))),
            time: Some(n as f64 * dt),
            predicted_dt: dt as f32,
            modifiers: CTRL,
            events,
            ..Default::default()
        };
        let _ = ctx.run(entree, |ctx| {
            assert_eq!(
                ctx.input(|i| i.smooth_scroll_delta),
                egui::Vec2::ZERO,
                "Ctrl+molette ne fait pas défiler"
            );
            CentralPanel::default()
                .frame(Frame::NONE)
                .show(ctx, |ui| r.afficher(ui, &t));
        });
        zooms.push(zoom(&ctx));
    }
    zooms
}

#[test]
fn un_cran_de_molette_un_cran_de_zoom_a_30_et_144_images() {
    for images_par_s in [30.0, 60.0, 144.0] {
        let zooms = molette_ctrl(images_par_s, 1.0, &[(2, 1.0)]);
        assert_eq!(
            zooms.last().copied(),
            Some(1.1),
            "{images_par_s} images/s : un cran"
        );
        let zooms = molette_ctrl(images_par_s, 1.0, &[(2, -1.0)]);
        assert_eq!(
            zooms.last().copied(),
            Some(0.9),
            "{images_par_s} images/s : en arrière"
        );
        // Trois crans d'affilée, plus vite que le lissage : trois crans, un par image au plus.
        let zooms = molette_ctrl(images_par_s, 1.0, &[(2, 1.0), (3, 1.0), (4, 1.0)]);
        assert_eq!(
            zooms.last().copied(),
            Some(1.3),
            "{images_par_s} images/s : trois crans"
        );
        assert!(
            zooms.windows(2).all(|w| crate::zoom::cran_suivant(w[0]) >= w[1]),
            "jamais deux crans à la même image"
        );
    }
    // Pavé tactile ou molette libre : trente dixièmes de cran = trois crans, progressivement.
    let dixiemes: Vec<(usize, f32)> = (0..30).map(|n| (2 + n, 0.1)).collect();
    let zooms = molette_ctrl(144.0, 1.0, &dixiemes);
    assert_eq!(zooms.last().copied(), Some(1.3));
    assert!(zooms.windows(2).all(|w| crate::zoom::cran_suivant(w[0]) >= w[1]));
    // Crans aux bornes : 300 % reste 300 %.
    let vingt: Vec<(usize, f32)> = (0..20).map(|n| (2 + 10 * n, 1.0)).collect();
    assert_eq!(molette_ctrl(60.0, 4.0, &vingt).last().copied(), Some(3.0));
}

// --- FR-036 : tableau dans les notes rapides ---

fn table_de(r: &Redaction, n: usize) -> TableData {
    r.edition.tableau(n).cloned().unwrap_or_default()
}

fn bloc_tableau(rows: &[&[&str]]) -> Block {
    Block {
        genre: BlockType::Table,
        table: Some(TableData {
            rows: rows
                .iter()
                .map(|l| l.iter().map(|c| (*c).to_owned()).collect())
                .collect(),
            header_row: true,
            ..TableData::default()
        }),
        ..Block::default()
    }
}

#[test]
fn bouton_tableau_puis_saisie_au_clavier() {
    let ctx = Context::default();
    let mut r = zone(vec![bloc("titre\navant après", BlockType::Text)]);
    image_a(&ctx, &mut r, 1.0, vec![], Modifiers::NONE);
    r.edition.aller(Position::new(1, 6), false);
    assert!(r.etat_barre().tableau, "bouton actif sur une ligne de texte");
    barre::demander_action(
        &ctx,
        barre::Action::TableauDe {
            lignes: 2,
            colonnes: 2,
            entete: true,
        },
    );
    image_a(&ctx, &mut r, 1.1, vec![], Modifiers::NONE);
    // Le bloc de texte est coupé au curseur, le tableau 2 × 2 avec en-tête entre les deux.
    assert_eq!(lignes(&r)[1], "avant ");
    assert_eq!(lignes(&r)[3], "après");
    assert_eq!(table_de(&r, 2), TableData::de_taille(2, 2, true));
    assert_eq!(r.cellule.as_ref().map(|c| (c.ligne, c.l, c.c)), Some((2, 0, 0)));
    // Saisie dans la cellule (le champ prend le focus à l'image suivante).
    image_a(&ctx, &mut r, 1.2, vec![], Modifiers::NONE);
    image_a(&ctx, &mut r, 1.3, vec![texte("Nom")], Modifiers::NONE);
    let maj = Modifiers::SHIFT;
    let mut t = 1.4;
    let mut frappe = |r: &mut Redaction, e: Event, m: Modifiers| {
        image_a(&ctx, r, t, vec![e], m);
        image_a(&ctx, r, t + 0.05, vec![], Modifiers::NONE);
        t += 0.1;
    };
    frappe(&mut r, touche(Key::Tab, Modifiers::NONE), Modifiers::NONE);
    frappe(&mut r, texte("Âge"), Modifiers::NONE);
    frappe(&mut r, touche(Key::Tab, maj), maj);
    assert_eq!(
        r.cellule.as_ref().map(|c| (c.l, c.c)),
        Some((0, 0)),
        "Maj+Tab : précédente"
    );
    frappe(&mut r, touche(Key::Enter, Modifiers::NONE), Modifiers::NONE);
    frappe(&mut r, texte("Léa"), Modifiers::NONE);
    frappe(&mut r, touche(Key::Tab, Modifiers::NONE), Modifiers::NONE);
    frappe(&mut r, texte("7"), Modifiers::NONE);
    // Tab sur la dernière cellule : nouvelle ligne.
    frappe(&mut r, touche(Key::Tab, Modifiers::NONE), Modifiers::NONE);
    let table = table_de(&r, 2);
    assert_eq!(table.rows, [["Nom", "Âge"], ["Léa", "7"], ["", ""]]);
    assert_eq!(r.cellule.as_ref().map(|c| (c.l, c.c)), Some((2, 0)));
    // Échap : sortie sous le tableau, la zone reprend la saisie.
    frappe(&mut r, touche(Key::Escape, Modifiers::NONE), Modifiers::NONE);
    assert!(r.cellule.is_none());
    assert_eq!(r.edition.curseur, Position::new(3, 0));
    frappe(&mut r, texte("x"), Modifiers::NONE);
    assert_eq!(lignes(&r)[3], "xaprès");
    assert_eq!(r.edition.doc.blocs().len(), 3, "texte, tableau, texte");
}

#[test]
fn insertion_du_tableau_annulee_en_une_etape() {
    let ctx = Context::default();
    let mut r = zone(vec![bloc("titre\nfin", BlockType::Text)]);
    image_a(&ctx, &mut r, 1.0, vec![], Modifiers::NONE);
    r.edition.aller(Position::new(1, 3), false);
    barre::demander_action(
        &ctx,
        barre::Action::TableauDe {
            lignes: 2,
            colonnes: 2,
            entete: true,
        },
    );
    image_a(&ctx, &mut r, 5.0, vec![], Modifiers::NONE);
    image_a(&ctx, &mut r, 5.1, vec![], Modifiers::NONE);
    image_a(
        &ctx,
        &mut r,
        5.2,
        vec![touche(Key::Escape, Modifiers::NONE)],
        Modifiers::NONE,
    );
    image_a(&ctx, &mut r, 5.3, vec![], Modifiers::NONE);
    assert!(r.edition.tableau(2).is_some());
    image_a(&ctx, &mut r, 9.0, vec![touche(Key::Z, CTRL)], CTRL);
    assert_eq!(lignes(&r), ["titre", "fin"]);
    assert!(r.edition.doc.blocs().iter().all(|b| b.genre != BlockType::Table));
}

#[test]
fn grille_compacte_et_clic_dans_une_cellule() {
    let ctx = Context::default();
    let mut r = zone(vec![
        bloc("titre", BlockType::Text),
        bloc_tableau(&[&["Nom", "Ville"], &["Léa", "Dole"], &["Paul", "Gex"]]),
        bloc("fin", BlockType::Text),
    ]);
    let f = image(&ctx, &mut r, 600.0, 400.0, vec![]);
    let cellule = |f: &[Shape], t: &str| {
        textes(f)
            .into_iter()
            .find(|s| s.galley.job.text == t)
            .map(|s| (s.pos, s.galley.job.sections[0].format.font_id.size))
    };
    let (nom, taille) = cellule(&f, "Nom").unwrap_or_default();
    let (lea, _) = cellule(&f, "Léa").unwrap_or_default();
    let (paul, _) = cellule(&f, "Paul").unwrap_or_default();
    assert_eq!(taille, 13.0);
    assert_eq!((lea.y - nom.y).round(), 20.0, "rangées de 20 px");
    assert_eq!((paul.y - lea.y).round(), 20.0);
    // Ligne numérotée : 3 numéros (titre, tableau, fin), « 3 » sous la grille (61 px → 3 rangées).
    let n = numeros(&f);
    assert_eq!(
        n.iter().map(|(t, _)| t.as_str()).collect::<Vec<_>>(),
        ["1", "2", "3"]
    );
    assert_eq!(n[2].1 - n[1].1, 3.0 * HAUTEUR_LIGNE);
    // Clic dans « Dole » : saisie dans cette cellule.
    let p = pos2(
        paul.x + 120.0_f32.min(r.grilles[&1].bords[1] + 10.0 - (paul.x - lea.x)),
        lea.y + 8.0,
    );
    let clic = |pressed| Event::PointerButton {
        pos: p,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    image(
        &ctx,
        &mut r,
        600.0,
        400.0,
        vec![Event::PointerMoved(p), clic(true)],
    );
    image(&ctx, &mut r, 600.0, 400.0, vec![clic(false)]);
    assert_eq!(r.cellule.as_ref().map(|c| (c.ligne, c.l, c.c)), Some((1, 1, 1)));
    image(&ctx, &mut r, 600.0, 400.0, vec![]);
    image(
        &ctx,
        &mut r,
        600.0,
        400.0,
        vec![touche(Key::End, Modifiers::NONE), texte("-Sud")],
    );
    assert_eq!(table_de(&r, 1).rows[1][1], "Dole-Sud");
    assert_eq!(lignes(&r)[0], "titre", "le texte de la note n'a pas bougé");
}

#[test]
fn couleurs_des_cellules_gardees_a_la_saisie_et_au_menu() {
    let ctx = Context::default();
    let mut tableau = bloc_tableau(&[&["Fruit"], &["pomme"], &["abricot"]]);
    let couleur = StyleSpan {
        color_index: Some(3),
        ..StyleSpan::nouvelle(0, 5)
    };
    if let Some(t) = tableau.table.as_mut() {
        t.definir_portions_cellule(1, 0, vec![couleur.clone()]);
    }
    let mut r = zone(vec![bloc("titre", BlockType::Text), tableau]);
    image(&ctx, &mut r, 600.0, 300.0, vec![]);
    // Couleur affichée.
    let f = image(&ctx, &mut r, 600.0, 300.0, vec![]);
    let pomme = textes(&f)
        .into_iter()
        .find(|s| s.galley.job.text == "pomme")
        .map(|s| s.galley.job.sections[0].format.color);
    assert_ne!(pomme, Some(theme().texte));
    // Saisie devant le mot : la couleur suit le texte.
    r.ouvrir_cellule(1, 1, 0);
    image(&ctx, &mut r, 600.0, 300.0, vec![]);
    image(
        &ctx,
        &mut r,
        600.0,
        300.0,
        vec![touche(Key::Home, Modifiers::NONE), texte("la ")],
    );
    let t = table_de(&r, 1);
    assert_eq!(t.rows[1][0], "la pomme");
    assert_eq!((t.portions_a(1, 0)[0].start, t.portions_a(1, 0)[0].end), (3, 8));
    assert_eq!(t.portions_a(1, 0)[0].color_index, Some(3));
    // Tri Z → A puis insertion d'une colonne : la couleur suit sa cellule.
    let ui_ctx = Context::default();
    let _ = ui_ctx.run(RawInput::default(), |ctx| {
        CentralPanel::default().show(ctx, |ui| {
            r.appliquer_au_tableau(ui, 1, |t| t.trier_par_colonne(0, true));
            r.appliquer_au_tableau(ui, 1, |t| t.inserer_colonne(0));
        });
    });
    let t = table_de(&r, 1);
    assert_eq!(t.rows, [["", "Fruit"], ["", "abricot"], ["", "la pomme"]]);
    assert_eq!(t.portions_a(2, 1)[0].color_index, Some(3));
    assert!(r.cellule.is_none(), "la saisie sur ce tableau se ferme");
}

/// Revue FR-122 : le champ d'une cellule est devenu multiligne (repli du texte) ; un texte de
/// plusieurs lignes sans tabulation collé dedans ne doit pas y laisser de saut de ligne (le champ
/// d'une ligne d'avant les changeait en espaces).
#[test]
fn collage_multiligne_dans_une_cellule_sans_saut_de_ligne() {
    let ctx = Context::default();
    let mut r = zone(vec![
        bloc("titre", BlockType::Text),
        bloc_tableau(&[&["Fruit"], &["pomme"]]),
    ]);
    image(&ctx, &mut r, 600.0, 300.0, vec![]);
    r.ouvrir_cellule(1, 1, 0);
    image(&ctx, &mut r, 600.0, 300.0, vec![]);
    image(
        &ctx,
        &mut r,
        600.0,
        300.0,
        vec![
            touche(Key::End, Modifiers::NONE),
            Event::Paste(" verte\r\net\nmûre".into()),
        ],
    );
    image(&ctx, &mut r, 600.0, 300.0, vec![]);
    assert_eq!(table_de(&r, 1).rows[1][0], "pomme verte  et mûre");
}

#[test]
fn menu_contextuel_du_tableau() {
    let ctx = Context::default();
    let mut r = zone(vec![
        bloc("titre", BlockType::Text),
        bloc_tableau(&[&["A", "B"], &["1", "2"]]),
    ]);
    let f = image(&ctx, &mut r, 600.0, 400.0, vec![]);
    let un = textes(&f)
        .into_iter()
        .find(|s| s.galley.job.text == "1")
        .map_or(Pos2::ZERO, |s| s.pos);
    let p = un + vec2(3.0, 6.0);
    let bouton = |pressed, button| Event::PointerButton {
        pos: p,
        button,
        pressed,
        modifiers: Modifiers::NONE,
    };
    image(
        &ctx,
        &mut r,
        600.0,
        400.0,
        vec![Event::PointerMoved(p), bouton(true, PointerButton::Secondary)],
    );
    image(
        &ctx,
        &mut r,
        600.0,
        400.0,
        vec![bouton(false, PointerButton::Secondary)],
    );
    assert_eq!(r.menu_tableau, Some((1, 1, 0)));
    let f = image(&ctx, &mut r, 600.0, 400.0, vec![]);
    let libelles: Vec<String> = textes(&f).iter().map(|t| t.galley.job.text.clone()).collect();
    for l in [
        "Insérer une ligne au-dessus",
        "Insérer une ligne au-dessous",
        "Insérer une colonne à gauche",
        "Insérer une colonne à droite",
        "Supprimer la ligne",
        "Supprimer la colonne",
        "Trier la colonne de A à Z",
        "Trier la colonne de Z à A",
    ] {
        assert!(libelles.iter().any(|t| t == l), "{l} absent du menu");
    }
    // Clic sur « Insérer une ligne au-dessous ».
    let ou = textes(&f)
        .into_iter()
        .find(|t| t.galley.job.text == "Insérer une ligne au-dessous")
        .map_or(Pos2::ZERO, |t| t.pos + vec2(10.0, 5.0));
    let clic = |pressed| Event::PointerButton {
        pos: ou,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    image(&ctx, &mut r, 600.0, 400.0, vec![Event::PointerMoved(ou)]);
    image(&ctx, &mut r, 600.0, 400.0, vec![clic(true)]);
    image(&ctx, &mut r, 600.0, 400.0, vec![clic(false)]);
    assert_eq!(table_de(&r, 1).rows, [["A", "B"], ["1", "2"], ["", ""]]);
    // Au-dessus de l'en-tête : refusé (entrée grisée).
    assert!(!TableData::de_taille(2, 2, true).peut_inserer_au_dessus(0));
}

/// FR-093 (revue de FR-061) : la case « Ligne d'en-tête » du menu contextuel bascule
/// `header_row`, en une étape d'annulation.
#[test]
fn case_ligne_d_en_tete_du_menu() {
    let ctx = Context::default();
    let mut r = zone(vec![
        bloc("titre", BlockType::Text),
        bloc_tableau(&[&["Nom", "Prix"], &["pain", "1,20"]]),
    ]);
    assert!(table_de(&r, 1).header_row);
    let f = image(&ctx, &mut r, 600.0, 400.0, vec![]);
    let cellule = textes(&f)
        .into_iter()
        .find(|s| s.galley.job.text == "pain")
        .map_or(Pos2::ZERO, |s| s.pos)
        + vec2(3.0, 6.0);
    let bouton = |pos, pressed, button| Event::PointerButton {
        pos,
        button,
        pressed,
        modifiers: Modifiers::NONE,
    };
    let ouvrir_menu = |r: &mut Redaction| {
        image(
            &ctx,
            r,
            600.0,
            400.0,
            vec![
                Event::PointerMoved(cellule),
                bouton(cellule, true, PointerButton::Secondary),
            ],
        );
        image(
            &ctx,
            r,
            600.0,
            400.0,
            vec![bouton(cellule, false, PointerButton::Secondary)],
        );
        let f = image(&ctx, r, 600.0, 400.0, vec![]);
        textes(&f)
            .into_iter()
            .find(|t| t.galley.job.text == "Ligne d’en-tête")
            .map(|t| t.pos + vec2(4.0, 5.0))
    };
    let Some(case) = ouvrir_menu(&mut r) else {
        panic!("case « Ligne d’en-tête » absente du menu")
    };
    image(&ctx, &mut r, 600.0, 400.0, vec![Event::PointerMoved(case)]);
    image(
        &ctx,
        &mut r,
        600.0,
        400.0,
        vec![bouton(case, true, PointerButton::Primary)],
    );
    image(
        &ctx,
        &mut r,
        600.0,
        400.0,
        vec![bouton(case, false, PointerButton::Primary)],
    );
    assert!(
        !table_de(&r, 1).header_row,
        "case décochée : plus de ligne d'en-tête"
    );
    assert_eq!(table_de(&r, 1).rows[0], ["Nom", "Prix"], "cellules inchangées");
    r.edition.annuler();
    assert!(table_de(&r, 1).header_row, "une étape d'annulation");
}

#[test]
fn bornes_du_tableau() {
    let ctx = Context::default();
    let mut grand = TableData::de_taille(tableau::LIGNES_MAX, 1, true);
    grand.rows[0][0] = "En-tête".into();
    let mut r = zone(vec![
        bloc("titre", BlockType::Text),
        Block {
            genre: BlockType::Table,
            table: Some(grand),
            ..Block::default()
        },
    ]);
    image_a(&ctx, &mut r, 1.0, vec![], Modifiers::NONE);
    r.ouvrir_cellule(1, tableau::LIGNES_MAX - 1, 0);
    image_a(&ctx, &mut r, 1.1, vec![], Modifiers::NONE);
    let debut = Instant::now();
    image_a(
        &ctx,
        &mut r,
        1.2,
        vec![touche(Key::Tab, Modifiers::NONE)],
        Modifiers::NONE,
    );
    assert_eq!(
        table_de(&r, 1).nb_lignes(),
        tableau::LIGNES_MAX,
        "pas de ligne au-delà"
    );
    assert!(r.avis.is_some(), "message affiché");
    assert!(debut.elapsed().as_secs_f32() < 5.0);
}

// --- FR-034 (retour de revue) : le titre d'une note rapide reste en texte simple (D-001) ---

#[test]
fn aucune_mise_en_forme_sur_le_titre_d_une_note_rapide() {
    let ctx = Context::default();
    let mut r = zone(vec![bloc("Courses\npain\nlait", BlockType::Text)]);
    image_avec_barre(&ctx, &mut r, vec![], Modifiers::NONE);
    let avant = r.edition.doc.vers_blocs();
    // Curseur sur le titre : boutons grisés (sauf Lien), raccourcis et actions sans effet.
    r.edition.aller(Position::new(0, 3), false);
    image_avec_barre(&ctx, &mut r, vec![], Modifiers::NONE);
    let etat = barre::etat(&ctx).unwrap_or_default();
    assert!(!etat.possible, "mise en forme grisée sur le titre");
    assert!(etat.lien, "Lien reste permis");
    assert!(!etat.tableau);
    for e in [touche(Key::B, CTRL), touche(Key::I, CTRL)] {
        image_avec_barre(&ctx, &mut r, vec![e], CTRL);
    }
    for action in [
        barre::Action::Titre(Some(1)),
        barre::Action::Puces,
        barre::Action::Basculer(Attribut::Barre),
        barre::Action::TableauDe {
            lignes: 2,
            colonnes: 2,
            entete: true,
        },
    ] {
        barre::demander_action(&ctx, action);
        image_avec_barre(&ctx, &mut r, vec![], Modifiers::NONE);
    }
    assert_eq!(r.edition.doc.vers_blocs(), avant, "blocs inchangés");
    // Sélection des lignes 0 à 2 + Gras : seul le corps est mis en gras.
    r.edition.aller(Position::new(0, 0), false);
    r.edition.aller(Position::new(2, 4), true);
    image_avec_barre(&ctx, &mut r, vec![], Modifiers::NONE);
    assert!(barre::etat(&ctx).unwrap_or_default().possible);
    image_avec_barre(&ctx, &mut r, vec![touche(Key::B, CTRL)], CTRL);
    let spans = &r.edition.doc.blocs()[0].spans;
    assert!(!spans.is_empty());
    assert!(
        spans.iter().all(|s| s.start >= 8),
        "rien sur « Courses » : {spans:?}"
    );
    // Puces et Titre 1 sur la même sélection : lignes 1 et 2 seulement.
    barre::demander_action(&ctx, barre::Action::Puces);
    image_avec_barre(&ctx, &mut r, vec![], Modifiers::NONE);
    let genres: Vec<GenreLigne> = (0..3)
        .filter_map(|n| r.edition.doc.ligne(n).map(|v| v.genre))
        .collect();
    assert_eq!(genres, [GenreLigne::Texte, GenreLigne::Puce, GenreLigne::Puce]);
    // Titre et corps séparés sans perte : le titre reste « Courses » en texte simple.
    let (titre, corps) = note36_core::rapide::separer_titre(r.edition.doc.vers_blocs());
    assert_eq!(titre, "Courses");
    let textes_corps: Vec<&str> = corps.iter().map(|b| b.text.as_str()).collect();
    assert_eq!(textes_corps.join("\n"), "pain\nlait");
    assert!(corps.iter().all(|b| b.genre == BlockType::Bullet));
    assert!(
        corps.iter().any(|b| b.spans.iter().any(|s| s.bold)),
        "le gras du corps est gardé"
    );
    // Lien sur le titre : la fenêtre s'ouvre.
    r.edition.aller(Position::new(0, 7), false);
    barre::demander_action(&ctx, barre::Action::Lien);
    image_avec_barre(&ctx, &mut r, vec![], Modifiers::NONE);
    assert!(r.lien.is_some());
}

// --- FR-108 : actions des menus encore grisées ---

#[test]
fn atteindre_la_ligne_avec_bornes() {
    let ctx = Context::default();
    let texte_note: String = (1..=30).map(|n| format!("ligne {n}\n")).collect();
    let mut r = zone(vec![bloc(texte_note.trim_end(), BlockType::Text)]);
    image_a(&ctx, &mut r, 1.0, vec![], Modifiers::NONE);
    image_a(&ctx, &mut r, 1.1, vec![touche(Key::G, CTRL)], CTRL);
    assert_eq!(r.atteindre.as_ref().map(|(s, _)| s.as_str()), Some("1"));
    // Hors bornes : la fenêtre reste ouverte, le curseur ne bouge pas.
    r.atteindre = Some(("99".into(), false));
    image_a(&ctx, &mut r, 1.2, vec![], Modifiers::NONE);
    let f = image(&ctx, &mut r, 600.0, 300.0, vec![]);
    assert!(
        textes(&f)
            .iter()
            .any(|t| t.galley.job.text == "Entrez un nombre entre 1 et 30.")
    );
    // Entrée sur « 25 » : curseur au début de la ligne 25.
    r.atteindre = Some(("25".into(), true));
    image_a(&ctx, &mut r, 1.3, vec![], Modifiers::NONE);
    image_a(
        &ctx,
        &mut r,
        1.4,
        vec![touche(Key::Enter, Modifiers::NONE)],
        Modifiers::NONE,
    );
    assert!(r.atteindre.is_none());
    assert_eq!(r.edition.curseur, Position::new(24, 0));
    // Échap ferme sans bouger.
    barre::demander_action(&ctx, barre::Action::AtteindreLigne);
    image_a(&ctx, &mut r, 1.5, vec![], Modifiers::NONE);
    image_a(
        &ctx,
        &mut r,
        1.6,
        vec![touche(Key::Escape, Modifiers::NONE)],
        Modifiers::NONE,
    );
    assert!(r.atteindre.is_none());
    assert_eq!(r.edition.curseur, Position::new(24, 0));
}

#[test]
fn f5_insere_la_date_et_l_heure() {
    // 19/12/2026 13:05 UTC = 14:05 à Paris (heure d'hiver) ; 1/7/2026 10:00 UTC = 12:00.
    assert_eq!(date_et_heure(1_797_685_500_000), "19/12/2026 14:05");
    assert_eq!(date_et_heure(1_782_900_000_000), "01/07/2026 12:00");
    let ctx = Context::default();
    let mut r = zone(vec![bloc("titre\nNoté le ", BlockType::Text)]);
    image_a(&ctx, &mut r, 1.0, vec![], Modifiers::NONE);
    r.edition.aller(Position::new(1, 8), false);
    image_a(
        &ctx,
        &mut r,
        1.1,
        vec![touche(Key::F5, Modifiers::NONE)],
        Modifiers::NONE,
    );
    let ligne = lignes(&r)[1].clone();
    let date = ligne.trim_start_matches("Noté le ");
    assert_eq!(date.len(), "19/12/2026 14:05".len(), "{ligne}");
    assert_eq!(&date[2..3], "/");
    assert_eq!(&date[13..14], ":");
    // Maj+F5 ne fait rien ; une étape d'annulation.
    image_a(
        &ctx,
        &mut r,
        1.2,
        vec![touche(Key::F5, Modifiers::SHIFT)],
        Modifiers::SHIFT,
    );
    assert_eq!(lignes(&r)[1], ligne);
    image_a(&ctx, &mut r, 5.0, vec![touche(Key::Z, CTRL)], CTRL);
    assert_eq!(lignes(&r)[1], "Noté le ");
}

#[test]
fn retour_a_la_ligne_commun_et_coller_sans_mise_en_forme() {
    let ctx = Context::default();
    let mut a = zone(vec![bloc(&"mot ".repeat(60), BlockType::Text)]);
    let mut b = zone(vec![bloc("autre", BlockType::Text)]);
    image(&ctx, &mut a, 400.0, 300.0, vec![]);
    assert!(a.retour_ligne && retour_ligne(&ctx));
    assert!(barre::etat(&ctx).is_some_and(|e| e.retour_ligne));
    barre::demander_action(&ctx, barre::Action::RetourLigne);
    image(&ctx, &mut a, 400.0, 300.0, vec![]);
    image(&ctx, &mut a, 400.0, 300.0, vec![]);
    assert!(!retour_ligne(&ctx));
    assert!(!a.retour_ligne);
    assert_eq!(rangees(&a)[0], 1, "plus de repli");
    assert!(barre::etat(&ctx).is_some_and(|e| !e.retour_ligne));
    // L'autre onglet suit.
    image(&ctx, &mut b, 400.0, 300.0, vec![]);
    assert!(!b.retour_ligne);
    definir_retour_ligne(&ctx, true);
    image(&ctx, &mut a, 400.0, 300.0, vec![]);
    assert!(a.retour_ligne);
    // Coller sans mise en forme : le collage du système (toujours du texte brut ici).
    barre::demander_action(&ctx, barre::Action::CollerSansMiseEnForme);
    let sortie = image_complete(&ctx, &mut a, 400.0, 300.0, vec![]);
    let commandes: Vec<_> = sortie
        .viewport_output
        .values()
        .flat_map(|v| v.commands.clone())
        .collect();
    assert!(commandes.contains(&egui::ViewportCommand::RequestPaste));
}

// --- FR-042 : rechercher, remplacer ---

#[test]
fn rechercher_surligner_et_naviguer() {
    let ctx = Context::default();
    let mut r = zone(vec![bloc(
        "Courses\nune École\nl'ecole du coin\nécoles",
        BlockType::Text,
    )]);
    image_a(&ctx, &mut r, 1.0, vec![], Modifiers::NONE);
    image_a(&ctx, &mut r, 1.1, vec![touche(Key::F, CTRL)], CTRL);
    assert!(r.recherche.is_some());
    image_a(&ctx, &mut r, 1.2, vec![], Modifiers::NONE);
    image_a(&ctx, &mut r, 1.3, vec![texte("ecole")], Modifiers::NONE);
    assert_eq!(r.recherche.as_ref().map(|s| s.requete.as_str()), Some("ecole"));
    // Accents ignorés par défaut : 3 occurrences, surlignées.
    let f = image(&ctx, &mut r, 600.0, 300.0, vec![]);
    assert!(textes(&f).iter().any(|t| t.galley.job.text == "– / 3"));
    let surlignage = theme().accent.gamma_multiply(0.35);
    assert_eq!(
        rectangles(&f).iter().filter(|x| x.fill == surlignage).count(),
        3,
        "occurrences surlignées"
    );
    // Entrée dans le champ : suivante ; F3 / Maj+F3.
    image_a(
        &ctx,
        &mut r,
        1.4,
        vec![touche(Key::Enter, Modifiers::NONE)],
        Modifiers::NONE,
    );
    assert_eq!(
        r.edition.selection(),
        Some((Position::new(1, 4), Position::new(1, 9)))
    );
    let f = image(&ctx, &mut r, 600.0, 300.0, vec![touche(Key::F3, Modifiers::NONE)]);
    assert_eq!(
        r.edition.selection(),
        Some((Position::new(2, 2), Position::new(2, 7)))
    );
    let _ = f;
    let f = image(&ctx, &mut r, 600.0, 300.0, vec![]);
    assert!(textes(&f).iter().any(|t| t.galley.job.text == "2 / 3"));
    image(
        &ctx,
        &mut r,
        600.0,
        300.0,
        vec![touche(Key::F3, Modifiers::SHIFT)],
    );
    assert_eq!(r.edition.selection().map(|(a, _)| a), Some(Position::new(1, 4)));
    // Boucle : précédente depuis la première → la dernière.
    image(
        &ctx,
        &mut r,
        600.0,
        300.0,
        vec![touche(Key::F3, Modifiers::SHIFT)],
    );
    assert_eq!(r.edition.selection().map(|(a, _)| a), Some(Position::new(3, 0)));
    // Mot entier : « écoles » ne compte plus.
    if let Some(s) = r.recherche.as_mut() {
        s.options.mot_entier = true;
    }
    let f = image(&ctx, &mut r, 600.0, 300.0, vec![]);
    assert!(textes(&f).iter().any(|t| t.galley.job.text == "– / 2"));
    // Respecter les accents : « ecole » seulement.
    if let Some(s) = r.recherche.as_mut() {
        s.options.ignorer_accents = false;
    }
    let f = image(&ctx, &mut r, 600.0, 300.0, vec![]);
    assert!(textes(&f).iter().any(|t| t.galley.job.text == "– / 1"));
    // Échap ferme la barre et rend le focus à la note.
    image(
        &ctx,
        &mut r,
        600.0,
        300.0,
        vec![touche(Key::Escape, Modifiers::NONE)],
    );
    assert!(r.recherche.is_none());
}

#[test]
fn remplacer_et_tout_remplacer_en_une_etape() {
    let ctx = Context::default();
    let mut tableau = TableData::de_taille(2, 1, true);
    tableau.rows = vec![vec!["Fruit".into()], vec!["pomme".into()]];
    let mut r = zone(vec![
        bloc("Courses\npomme, Pomme et pommes", BlockType::Text),
        Block {
            genre: BlockType::Table,
            table: Some(tableau),
            ..Block::default()
        },
        bloc("une pomme", BlockType::Text),
    ]);
    image_a(&ctx, &mut r, 1.0, vec![], Modifiers::NONE);
    barre::demander_action(&ctx, barre::Action::Remplacer);
    image_a(&ctx, &mut r, 1.1, vec![], Modifiers::NONE);
    if let Some(s) = r.recherche.as_mut() {
        s.requete = "pomme".into();
        s.remplacement = "prune".into();
        s.options.mot_entier = true;
    }
    let f = image(&ctx, &mut r, 800.0, 300.0, vec![]);
    assert!(
        textes(&f)
            .iter()
            .any(|t| t.galley.job.text == "– / 3 (+1 dans les tableaux)"),
        "compteur avec les tableaux"
    );
    assert!(
        textes(&f)
            .iter()
            .any(|t| t.galley.job.text == recherche::BOUTON_TOUT)
    );
    // « Remplacer » hors d'une occurrence : va seulement à la suivante ; puis la remplace.
    r.edition.aller(Position::new(1, 0), false);
    r.agir_recherche(&ctx, recherche::Demande::Remplacer);
    assert_eq!(lignes(&r)[1], "pomme, Pomme et pommes");
    r.agir_recherche(&ctx, recherche::Demande::Remplacer);
    assert_eq!(lignes(&r)[1], "pomme, prune et pommes");
    // Tout remplacer : texte et cellule, une seule étape d'annulation.
    r.agir_recherche(&ctx, recherche::Demande::ToutRemplacer);
    assert_eq!(lignes(&r)[1], "prune, prune et pommes");
    assert_eq!(
        r.edition.tableau(2).map(|t| t.rows[1][0].clone()),
        Some("prune".into())
    );
    assert_eq!(lignes(&r)[3], "une prune");
    assert_eq!(
        r.recherche.as_ref().and_then(|s| s.bilan.clone()).as_deref(),
        Some("3 remplacements")
    );
    // (Ctrl+Z irait au champ de la barre, qui a le focus : annulation de la zone directement.)
    r.edition.annuler();
    assert_eq!(lignes(&r)[1], "pomme, prune et pommes");
    assert_eq!(
        r.edition.tableau(2).map(|t| t.rows[1][0].clone()),
        Some("pomme".into())
    );
}
