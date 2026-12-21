//! FR-135 : caractères larges (japonais, chinois, coréen) dans la zone de rédaction à chasse
//! fixe des notes rapides — curseur, sélection, numéros de ligne — et saisie par l'IME
//! japonais (événements `Ime` simulés). Notes inventées ; polices de Windows lues sur place.

use egui::{CentralPanel, Context, Event, Frame, FullOutput, Key, Modifiers, RawInput, Shape};
use note36_core::modele::{Block, BlockType};
use note36_core::styles::Attribut;

use super::*;
use crate::mode::Mode;
use crate::polices_secours::tests::{polices_de_la_fiche, remplaces};
use crate::redaction::mesures::HAUTEUR_LIGNE;
use crate::theme::Prereglage;

fn theme() -> Theme {
    Prereglage::Sombre.theme(Mode::Rapide)
}

fn zone(lignes: &[&str]) -> Redaction {
    Redaction::new(Document::depuis_blocs(
        lignes
            .iter()
            .map(|t| Block {
                text: (*t).to_owned(),
                genre: BlockType::Text,
                ..Block::default()
            })
            .collect(),
    ))
}

/// Contexte de l'application : polices de secours, puis Consolas (ou Hack).
fn contexte() -> Option<Context> {
    let dossier = polices_de_la_fiche()?;
    let ctx = Context::default();
    crate::polices_secours::installer_depuis(&ctx, Some(dossier), &crate::polices_secours::CANDIDATS);
    let _ = polices::installer_depuis(&ctx, polices::dossier_systeme().as_deref());
    Some(ctx)
}

fn image(ctx: &Context, r: &mut Redaction, events: Vec<Event>, modifiers: Modifiers) -> FullOutput {
    let entree = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(700.0, 300.0))),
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

fn touche(key: Key, modifiers: Modifiers) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }
}

fn aplatir(forme: &Shape, sortie: &mut Vec<Shape>) {
    match forme {
        Shape::Vec(v) => v.iter().for_each(|f| aplatir(f, sortie)),
        autre => sortie.push(autre.clone()),
    }
}

fn formes(sortie: &FullOutput) -> Vec<Shape> {
    let mut v = Vec::new();
    for c in &sortie.shapes {
        aplatir(&c.shape, &mut v);
    }
    v
}

/// Texte peint `texte` : position et galley.
fn texte_peint(formes: &[Shape], texte: &str) -> Option<(Pos2, Arc<Galley>)> {
    formes.iter().find_map(|f| match f {
        Shape::Text(t) if t.galley.job.text == texte => Some((t.pos, t.galley.clone())),
        _ => None,
    })
}

/// Numéros de la marge, de haut en bas.
fn numeros(formes: &[Shape]) -> Vec<(String, f32)> {
    let mut n: Vec<(String, f32)> = formes
        .iter()
        .filter_map(|f| match f {
            Shape::Text(t)
                if t.galley.job.sections.first().is_some_and(|s| {
                    s.format.font_id.size == mesures::TAILLE_NUMEROS
                        && s.format.font_id.family != egui::FontFamily::Proportional
                }) =>
            {
                Some((t.galley.job.text.clone(), t.pos.y))
            }
            _ => None,
        })
        .collect();
    n.sort_by(|a, b| a.1.total_cmp(&b.1));
    n
}

#[test]
fn caracteres_larges_curseur_selection_numeros() {
    let Some(ctx) = contexte() else { return };
    let ligne1 = "ジャン abc 中文";
    let mut r = zone(&[ligne1, "한국어", "fin"]);
    let _ = image(&ctx, &mut r, vec![], Modifiers::NONE);
    let sortie = image(
        &ctx,
        &mut r,
        vec![touche(Key::End, Modifiers::NONE)],
        Modifiers::NONE,
    );
    let f = formes(&sortie);
    assert!(
        remplaces(&ctx, &sortie).is_empty(),
        "{:?}",
        remplaces(&ctx, &sortie)
    );

    // Rangées de 22 px et numéros alignés, comme sans caractères larges.
    let n = numeros(&f);
    assert_eq!(
        n.iter().map(|(t, _)| t.as_str()).collect::<Vec<_>>(),
        ["1", "2", "3"]
    );
    for w in n.windows(2) {
        assert!((w[1].1 - w[0].1 - HAUTEUR_LIGNE).abs() < 0.5, "{n:?}");
    }

    // Les caractères larges avancent plus qu'une lettre latine, et les positions croissent.
    let (coin, galley) = texte_peint(&f, ligne1).expect("ligne 1 peinte");
    assert_eq!(galley.rows.len(), 1);
    let glyphes = &galley.rows[0].row.glyphs;
    let avance = |c: char| {
        glyphes
            .iter()
            .find(|g| g.chr == c)
            .map(|g| g.advance_width)
            .unwrap()
    };
    assert!(
        avance('ジ') > avance('a') * 1.4,
        "{} / {}",
        avance('ジ'),
        avance('a')
    );
    assert!(glyphes.windows(2).all(|w| w[1].pos.x > w[0].pos.x));
    for g in glyphes.iter() {
        assert!(
            g.line_height <= HAUTEUR_LIGNE + 0.5,
            "{:?} : {}",
            g.chr,
            g.line_height
        );
    }

    // Curseur en fin de ligne 1 : juste après « 文 », à la position calculée par la galley.
    assert_eq!(
        (r.edition.curseur.ligne, r.edition.curseur.colonne),
        (0, ligne1.chars().count())
    );
    let barre = sortie
        .platform_output
        .ime
        .map(|i| i.cursor_rect)
        .expect("curseur");
    assert!(
        (barre.min.x - (coin.x + galley.size().x)).abs() < 1.0,
        "{barre:?} / {coin:?} {:?}",
        galley.size()
    );

    // Maj+Début : la sélection couvre exactement les caractères de la ligne.
    let sortie = image(
        &ctx,
        &mut r,
        vec![touche(Key::Home, Modifiers::SHIFT)],
        Modifiers::SHIFT,
    );
    let f = formes(&sortie);
    let (coin, galley) = texte_peint(&f, ligne1).unwrap();
    let selection: Vec<Rect> = f
        .iter()
        .filter_map(|s| match s {
            Shape::Rect(rc) if rc.fill == theme().selection => Some(rc.rect),
            _ => None,
        })
        .collect();
    assert_eq!(selection.len(), 1, "{selection:?}");
    assert!((selection[0].min.x - coin.x).abs() < 1.0, "{selection:?}");
    assert!(
        (selection[0].max.x - (coin.x + galley.size().x)).abs() < 1.0,
        "{selection:?}"
    );
    assert_eq!(r.edition.texte_selection(), ligne1);

    // Flèche à droite depuis le début : un caractère large à la fois.
    let _ = image(
        &ctx,
        &mut r,
        vec![touche(Key::Home, Modifiers::NONE)],
        Modifiers::NONE,
    );
    let _ = image(
        &ctx,
        &mut r,
        vec![touche(Key::ArrowRight, Modifiers::NONE)],
        Modifiers::NONE,
    );
    assert_eq!(r.edition.curseur.colonne, 1);
    let sortie = image(&ctx, &mut r, vec![], Modifiers::NONE);
    let barre = sortie.platform_output.ime.map(|i| i.cursor_rect).unwrap();
    let (coin, _) = texte_peint(&formes(&sortie), ligne1).unwrap();
    assert!((barre.min.x - (coin.x + avance('ジ'))).abs() < 1.0, "{barre:?}");
}

/// Composition par l'IME japonais : le texte composé s'affiche (sans carré), puis s'insère.
#[test]
fn composition_ime_japonaise_affichee() {
    let Some(ctx) = contexte() else { return };
    let mut r = zone(&["Note : "]);
    let _ = image(
        &ctx,
        &mut r,
        vec![touche(Key::End, Modifiers::NONE)],
        Modifiers::NONE,
    );
    let evenements = vec![
        Event::Ime(egui::ImeEvent::Enabled),
        Event::Ime(egui::ImeEvent::Preedit("じゃん".to_owned())),
    ];
    let _ = image(&ctx, &mut r, evenements, Modifiers::NONE);
    // Image suivante : la police japonaise est chargée et la composition toujours là.
    let sortie = image(&ctx, &mut r, vec![], Modifiers::NONE);
    assert_eq!(r.preedition, "じゃん");
    let f = formes(&sortie);
    assert!(texte_peint(&f, "じゃん").is_some(), "composition peinte");
    assert!(
        remplaces(&ctx, &sortie).is_empty(),
        "{:?}",
        remplaces(&ctx, &sortie)
    );
    // Conversion puis validation.
    let _ = image(
        &ctx,
        &mut r,
        vec![Event::Ime(egui::ImeEvent::Preedit("ジャン".to_owned()))],
        Modifiers::NONE,
    );
    let _ = image(
        &ctx,
        &mut r,
        vec![Event::Ime(egui::ImeEvent::Commit("ジャン".to_owned()))],
        Modifiers::NONE,
    );
    let sortie = image(&ctx, &mut r, vec![], Modifiers::NONE);
    assert!(r.preedition.is_empty());
    assert_eq!(
        r.edition.doc.texte(0).map(|(t, _)| t.to_owned()).as_deref(),
        Some("Note : ジャン")
    );
    assert!(texte_peint(&formes(&sortie), "Note : ジャン").is_some());
    assert!(remplaces(&ctx, &sortie).is_empty());
    assert_eq!(r.edition.curseur.colonne, "Note : ジャン".chars().count());
}

/// Collage d'un texte coréen : affiché dès l'image suivante, sans carré.
#[test]
fn collage_affiche_sans_carre() {
    let Some(ctx) = contexte() else { return };
    let mut r = zone(&[""]);
    let _ = image(&ctx, &mut r, vec![], Modifiers::NONE);
    let _ = image(
        &ctx,
        &mut r,
        vec![Event::Paste("한국어 메모".to_owned())],
        Modifiers::NONE,
    );
    let sortie = image(&ctx, &mut r, vec![], Modifiers::NONE);
    assert!(texte_peint(&formes(&sortie), "한국어 메모").is_some());
    assert!(remplaces(&ctx, &sortie).is_empty());
}

/// Revue FR-135 : double-clic sur un mot japonais (le mot entier), Ctrl+flèches de mot en mot.
#[test]
fn double_clic_et_ctrl_fleches_sur_du_japonais() {
    let Some(ctx) = contexte() else { return };
    let ligne = "ジャン abc 中文";
    let mut r = zone(&[ligne]);
    let _ = image(&ctx, &mut r, vec![], Modifiers::NONE);
    let sortie = image(&ctx, &mut r, vec![], Modifiers::NONE);
    let (coin, galley) = texte_peint(&formes(&sortie), ligne).expect("ligne peinte");
    let point = |c: char| {
        let g = galley.rows[0].row.glyphs.iter().find(|g| g.chr == c).unwrap();
        coin + vec2(g.pos.x + g.advance_width / 2.0, galley.size().y / 2.0)
    };
    for (c, mot) in [('ャ', "ジャン"), ('文', "中文"), ('b', "abc")] {
        let p = point(c);
        let clic = |pressed| Event::PointerButton {
            pos: p,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        let _ = image(
            &ctx,
            &mut r,
            vec![Event::PointerMoved(p), clic(true)],
            Modifiers::NONE,
        );
        let _ = image(&ctx, &mut r, vec![clic(false)], Modifiers::NONE);
        let _ = image(&ctx, &mut r, vec![clic(true)], Modifiers::NONE);
        let _ = image(&ctx, &mut r, vec![clic(false)], Modifiers::NONE);
        assert_eq!(r.edition.texte_selection(), mot, "double-clic sur {c:?}");
        // Laisser passer le délai du triple-clic avant le mot suivant.
        for _ in 0..40 {
            let _ = image(&ctx, &mut r, vec![], Modifiers::NONE);
        }
    }
    let _ = image(
        &ctx,
        &mut r,
        vec![touche(Key::Home, Modifiers::NONE)],
        Modifiers::NONE,
    );
    let mut colonnes = Vec::new();
    for _ in 0..3 {
        let _ = image(
            &ctx,
            &mut r,
            vec![touche(Key::ArrowRight, Modifiers::COMMAND)],
            Modifiers::COMMAND,
        );
        colonnes.push(r.edition.curseur.colonne);
    }
    let _ = image(
        &ctx,
        &mut r,
        vec![touche(Key::ArrowLeft, Modifiers::COMMAND)],
        Modifiers::COMMAND,
    );
    colonnes.push(r.edition.curseur.colonne);
    assert_eq!(colonnes, [3, 7, 10, 8]);
}

/// Revue FR-135 : composition annulée puis validée, gras et italique sur du japonais, dans
/// les notes rapides (chasse fixe) et dans l'éditeur des pages de la vue complète.
#[test]
fn composition_annulee_validee_et_styles_dans_les_deux_editeurs() {
    let Some(ctx) = contexte() else { return };
    for page in [false, true] {
        let doc = Document::depuis_blocs(vec![Block {
            text: "Note : ".to_owned(),
            genre: BlockType::Text,
            ..Block::default()
        }]);
        let mut r = if page {
            Redaction::en_page(
                doc,
                vue_page::EnTete {
                    titre: "メモ".to_owned(),
                    info: String::new(),
                    saisie: None,
                    valide: None,
                },
            )
        } else {
            let mut r = Redaction::new(doc);
            // Ligne 0 hors titre simple : la mise en forme s'y applique.
            r.titre_en_gras = false;
            r
        };
        let _ = image(&ctx, &mut r, vec![], Modifiers::NONE);
        let _ = image(
            &ctx,
            &mut r,
            vec![touche(Key::End, Modifiers::NONE)],
            Modifiers::NONE,
        );
        let debut = vec![
            Event::Ime(egui::ImeEvent::Enabled),
            Event::Ime(egui::ImeEvent::Preedit("にほんご".to_owned())),
        ];
        let _ = image(&ctx, &mut r, debut, Modifiers::NONE);
        let sortie = image(&ctx, &mut r, vec![], Modifiers::NONE);
        assert_eq!(r.preedition, "にほんご", "page : {page}");
        assert!(
            remplaces(&ctx, &sortie).is_empty(),
            "page : {page} : {:?}",
            remplaces(&ctx, &sortie)
        );
        // Annulation (Échap dans la fenêtre de composition) : rien d'inséré.
        let annuler = vec![
            Event::Ime(egui::ImeEvent::Preedit(String::new())),
            Event::Ime(egui::ImeEvent::Disabled),
        ];
        let _ = image(&ctx, &mut r, annuler, Modifiers::NONE);
        assert!(r.preedition.is_empty());
        assert_eq!(
            r.edition.doc.texte(0).map(|(t, _)| t.to_owned()).as_deref(),
            Some("Note : ")
        );
        // Composition validée.
        let valider = vec![
            Event::Ime(egui::ImeEvent::Enabled),
            Event::Ime(egui::ImeEvent::Preedit("かんじ".to_owned())),
            Event::Ime(egui::ImeEvent::Preedit("漢字".to_owned())),
            Event::Ime(egui::ImeEvent::Commit("漢字".to_owned())),
        ];
        let _ = image(&ctx, &mut r, valider, Modifiers::NONE);
        assert_eq!(
            r.edition.doc.texte(0).map(|(t, _)| t.to_owned()).as_deref(),
            Some("Note : 漢字")
        );
        // Gras puis italique sur toute la ligne, japonais compris : rendu sans carré.
        let _ = image(
            &ctx,
            &mut r,
            vec![touche(Key::Home, Modifiers::SHIFT)],
            Modifiers::SHIFT,
        );
        let _ = image(
            &ctx,
            &mut r,
            vec![touche(Key::B, Modifiers::COMMAND)],
            Modifiers::COMMAND,
        );
        let _ = image(
            &ctx,
            &mut r,
            vec![touche(Key::I, Modifiers::COMMAND)],
            Modifiers::COMMAND,
        );
        let _ = image(
            &ctx,
            &mut r,
            vec![touche(Key::End, Modifiers::NONE)],
            Modifiers::NONE,
        );
        let sortie = image(&ctx, &mut r, vec![], Modifiers::NONE);
        let spans = &r.edition.doc.blocs()[0].spans;
        for attribut in [Attribut::Gras, Attribut::Italique] {
            assert!(
                spans.iter().any(|s| s.a(attribut)),
                "page : {page} : {attribut:?} posé"
            );
        }
        assert!(
            remplaces(&ctx, &sortie).is_empty(),
            "page : {page} : {:?}",
            remplaces(&ctx, &sortie)
        );
        assert_eq!(r.edition.curseur.colonne, "Note : 漢字".chars().count());
    }
}
