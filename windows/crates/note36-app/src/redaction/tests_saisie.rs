//! FR-121 : saisie dans une note rapide comme egui-winit l'envoie sous Windows — clic bref
//! (appui et relâchement dans la même image), AltGr (touche sans modificateur puis caractère),
//! Ctrl+Alt gauches (touche seule, sans texte). Notes inventées.

use egui::{CentralPanel, Context, Event, Frame, Key, Modifiers, PointerButton, RawInput};
use note36_core::modele::{Block, BlockType};

use super::*;
use crate::mode::Mode;
use crate::theme::Prereglage;

fn zone(texte: &str) -> Redaction {
    Redaction::new(Document::depuis_blocs(vec![Block {
        text: texte.to_owned(),
        genre: BlockType::Text,
        ..Block::default()
    }]))
}

fn image(ctx: &Context, r: &mut Redaction, events: Vec<Event>, modifiers: Modifiers) {
    let entree = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(600.0, 400.0))),
        events,
        modifiers,
        ..Default::default()
    };
    let t = Prereglage::Sombre.theme(Mode::Rapide);
    let _ = ctx.run(entree, |ctx| {
        CentralPanel::default()
            .frame(Frame::NONE)
            .show(ctx, |ui| r.afficher(ui, &t));
    });
}

fn texte(r: &Redaction) -> String {
    r.edition
        .doc
        .blocs()
        .iter()
        .map(|b| b.text.as_str())
        .collect::<Vec<_>>()
        .join("\n")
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

/// Un clic bref (appui et relâchement dans la même image) place le curseur et donne le
/// clavier à la zone, comme un clic lent.
#[test]
fn clic_bref_place_le_curseur_et_donne_le_clavier() {
    let ctx = Context::default();
    let mut r = zone("bonjour le monde\nfin");
    image(&ctx, &mut r, vec![], Modifiers::NONE);
    ctx.memory_mut(|m| {
        if let Some(id) = m.focused() {
            m.surrender_focus(id);
        }
    });
    image(&ctx, &mut r, vec![], Modifiers::NONE);
    assert!(!r.a_le_focus());
    // Deuxième ligne (« fin »), loin à droite : curseur en fin de ligne.
    let p = pos2(500.0, INTERIEUR_HAUT + mesures::HAUTEUR_LIGNE * 1.5);
    let bouton = |pressed| Event::PointerButton {
        pos: p,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    image(
        &ctx,
        &mut r,
        vec![Event::PointerMoved(p), bouton(true), bouton(false)],
        Modifiers::NONE,
    );
    image(&ctx, &mut r, vec![], Modifiers::NONE);
    assert!(r.a_le_focus(), "le clic bref donne le clavier");
    assert_eq!(r.edition.curseur, Position::new(1, 3));
    image(&ctx, &mut r, vec![Event::Text("al".into())], Modifiers::NONE);
    assert_eq!(texte(&r), "bonjour le monde\nfinal");
}

/// AltGr+E, AltGr+à, AltGr+", AltGr+' (clavier français) écrivent € @ # { ; Ctrl+Alt+E gauches
/// n'écrivent rien (egui-winit ne transmet pas de texte quand Ctrl est enfoncé).
#[test]
fn altgr_dans_une_note_rapide() {
    let ctx = Context::default();
    let mut r = zone("prix");
    image(&ctx, &mut r, vec![], Modifiers::NONE);
    r.edition.fin(false, true);
    for (logique, physique, caractere) in [
        (Key::E, Key::E, "€"),
        (Key::Num0, Key::Num0, "@"),
        (Key::Num3, Key::Num3, "#"),
        (Key::OpenCurlyBracket, Key::Num4, "{"),
    ] {
        image(
            &ctx,
            &mut r,
            vec![
                touche(logique, physique, Modifiers::NONE),
                Event::Text(caractere.into()),
            ],
            Modifiers::NONE,
        );
    }
    assert_eq!(texte(&r), "prix€@#{");
    let ctrl_alt = Modifiers::CTRL.plus(Modifiers::ALT);
    image(&ctx, &mut r, vec![touche(Key::E, Key::E, ctrl_alt)], ctrl_alt);
    assert_eq!(texte(&r), "prix€@#{");
}
