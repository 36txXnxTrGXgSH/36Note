//! FR-136 : coller, déposer, choisir, effacer, annuler et copier une image dans une note
//! rapide. Presse-papiers simulé (`redaction::simuler_presse_papiers`), jamais le vrai ; images
//! inventées ; magasin dans un dossier temporaire.

use std::sync::Arc;
use std::time::{Duration, Instant};

use egui::{Context, Event, Key, Modifiers, Pos2, RawInput, Rect, pos2, vec2};
use note36_core::lignes::Position;
use note36_core::magasin::{Emplacement, Magasin};
use note36_core::modele::{BlockType, ImageRef, Item};
use note36_core::operations::Operations;
use note36_core::trousseau::Trousseau;
use zeroize::Zeroizing;

use crate::onglets::session::SessionRapide;
use crate::redaction::{PressePapiers, simuler_presse_papiers};
use crate::theme::Prereglage;

const MOT_DE_PASSE: &str = "mot-de-passe-invente";

struct Dossier(std::path::PathBuf);

impl Drop for Dossier {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn magasin(nom: &str) -> (Dossier, Arc<Magasin>) {
    let chemin =
        std::env::temp_dir().join(format!("36note-test-images-rapides-{nom}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&chemin);
    std::fs::create_dir_all(&chemin).unwrap();
    let (m, _) = Magasin::ouvrir(Emplacement::dans(&chemin)).unwrap();
    (Dossier(chemin), Arc::new(m))
}

/// Ouvre la session (réessaie tant que le verrou est pris par un essai voisin).
fn lancer(m: &Arc<Magasin>) -> SessionRapide {
    let debut = Instant::now();
    loop {
        match SessionRapide::ouvrir(m, || {}) {
            Ok(s) => return s,
            Err(_) if debut.elapsed() < Duration::from_secs(60) => {}
            Err(e) => panic!("ouverture impossible : {e}"),
        }
    }
}

/// Fait tourner la session jusqu'à la fin des écritures (et d'un déverrouillage).
fn attendre(s: &mut SessionRapide, m: &Magasin) {
    let fin = Instant::now() + Duration::from_secs(20);
    while s.deverrouillage.en_cours() {
        assert!(Instant::now() < fin, "dérivation sans réponse");
        std::thread::sleep(Duration::from_millis(10));
        s.enregistrer_notes_si_du(m, Instant::now(), None);
    }
    for _ in 0..3 {
        s.enregistrer_notes_si_du(m, Instant::now(), None);
        assert!(
            s.attendre_ecritures(m, Duration::from_secs(10)),
            "écritures sans réponse"
        );
    }
}

/// Une image egui de la session (fenêtre de 900 × 600 points).
fn image(ctx: &Context, s: &mut SessionRapide, m: &Magasin, events: Vec<Event>) -> egui::FullOutput {
    let theme = Prereglage::Sombre.theme(crate::mode::Mode::Rapide);
    let entree = RawInput {
        screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(900.0, 600.0))),
        events,
        ..Default::default()
    };
    ctx.run(entree, |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| s.afficher_contenu(ui, m, &theme));
    })
}

fn ctrl_v_relache() -> Event {
    Event::Key {
        key: Key::V,
        physical_key: None,
        pressed: false,
        repeat: false,
        modifiers: Modifiers::COMMAND,
    }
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

fn clic(p: Pos2) -> Vec<Event> {
    vec![
        Event::PointerMoved(p),
        Event::PointerButton {
            pos: p,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::NONE,
        },
        Event::PointerButton {
            pos: p,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Modifiers::NONE,
        },
    ]
}

/// PNG inventé de `l × h` (un dégradé opaque).
fn png(l: u32, h: u32) -> Vec<u8> {
    let img = image::RgbaImage::from_fn(l, h, |x, y| image::Rgba([(x * 3) as u8, (y * 5) as u8, 90, 255]));
    let mut sortie = Vec::new();
    image::DynamicImage::ImageRgba8(img)
        .write_to(&mut std::io::Cursor::new(&mut sortie), image::ImageFormat::Png)
        .unwrap();
    sortie
}

fn item(m: &Magasin, id: &str) -> Item {
    m.lire().unwrap().iter().find(|i| i.id == id).cloned().unwrap()
}

fn images_de_l_onglet(s: &SessionRapide) -> Vec<(usize, ImageRef)> {
    let doc = &s.onglets.actif().unwrap().contenu.redaction.edition.doc;
    (0..doc.nb_lignes())
        .filter_map(|n| {
            let v = doc.ligne(n)?;
            (v.bloc.genre == BlockType::Image)
                .then(|| v.bloc.image.clone())
                .flatten()
                .map(|i| (n, i))
        })
        .collect()
}

/// Note « Courses / lait / œufs » ouverte, curseur sur « lait », zone avec le focus.
fn note_ouverte(nom: &str) -> (Dossier, Arc<Magasin>, SessionRapide, String, Context) {
    let (d, m) = magasin(nom);
    let t = Trousseau::nouveau();
    let id = Operations::new(&m, &t)
        .creer_note_rapide("Courses\nlait\nœufs")
        .unwrap();
    let mut s = lancer(&m);
    s.ouvrir_note(&m, &id);
    let ctx = Context::default();
    image(&ctx, &mut s, &m, vec![]);
    image(&ctx, &mut s, &m, vec![]);
    let edition = &mut s.onglets.actif_mut().unwrap().contenu.redaction.edition;
    edition.aller(Position::new(1, 2), false);
    (d, m, s, id, ctx)
}

#[test]
fn ctrl_v_d_une_capture_ecrite_puis_posee_a_la_ligne_du_curseur() {
    let (d, m, mut s, id, ctx) = note_ouverte("ctrl-v");
    let capture = png(120, 80);
    simuler_presse_papiers(Some(PressePapiers::Image(Ok(capture.clone()))));
    image(&ctx, &mut s, &m, vec![ctrl_v_relache()]);
    // Préparée, pas encore posée : le bloc attend son fichier.
    assert!(images_de_l_onglet(&s).is_empty(), "jamais de bloc sans fichier");
    attendre(&mut s, &m);
    let images = images_de_l_onglet(&s);
    assert_eq!(images.len(), 1);
    let (ligne, reference) = images[0].clone();
    assert_eq!(ligne, 2, "après « lait », la ligne du curseur");
    assert_eq!(
        (reference.width, reference.height, reference.mime.as_str()),
        (120, 80, "image/png")
    );
    // FR-138 : à sa taille d'origine (écran à 100 %).
    assert_eq!(reference.largeur_pc, 120);
    // Fichier chiffré écrit : il se relit octet pour octet.
    assert_eq!(note36_core::images::lire(&d.0, &reference).unwrap(), capture);

    // La note est enregistrée avec le bloc IMAGE (format partagé avec Android).
    s.tout_enregistrer();
    attendre(&mut s, &m);
    let disque = item(&m, &id);
    let bloc = disque
        .blocks
        .iter()
        .find(|b| b.genre == BlockType::Image)
        .expect("bloc IMAGE enregistré");
    assert_eq!(bloc.image.as_ref(), Some(&reference));
    let json = serde_json::to_value(bloc).unwrap();
    assert_eq!(json["type"], "IMAGE", "{json}");
    let textes: Vec<&str> = disque.blocks.iter().map(|b| b.text.as_str()).collect();
    assert_eq!(
        textes,
        ["lait", "", "œufs"],
        "titre à part, image entre les lignes"
    );

    // Affichée entre les lignes, à 120 × 80 points, sans bandeau « vue complète ».
    let sortie = image(&ctx, &mut s, &m, vec![]);
    let redaction = &s.onglets.actif().unwrap().contenu.redaction;
    let rect = redaction.rect_image(2).expect("image peinte");
    assert_eq!(rect.size(), vec2(120.0, 80.0));
    let textes_peints: Vec<String> = sortie
        .shapes
        .iter()
        .filter_map(|f| match &f.shape {
            egui::epaint::Shape::Text(t) => Some(t.galley.text().to_owned()),
            _ => None,
        })
        .collect();
    assert!(
        !textes_peints.iter().any(|t| t.contains("vue complète")),
        "une image seule ne propose plus la vue complète : {textes_peints:?}"
    );

    // Ctrl+Z : l'image part d'un coup ; Ctrl+Y : elle revient.
    image(&ctx, &mut s, &m, vec![touche(Key::Z, Modifiers::COMMAND)]);
    assert!(images_de_l_onglet(&s).is_empty());
    image(&ctx, &mut s, &m, vec![touche(Key::Y, Modifiers::COMMAND)]);
    assert_eq!(images_de_l_onglet(&s).len(), 1);
}

#[test]
fn clic_choisit_l_image_suppr_l_efface_ctrl_z_la_rend_ctrl_c_la_copie() {
    let (_d, m, mut s, _id, ctx) = note_ouverte("choisir");
    simuler_presse_papiers(Some(PressePapiers::Image(Ok(png(60, 40)))));
    image(&ctx, &mut s, &m, vec![ctrl_v_relache()]);
    attendre(&mut s, &m);
    image(&ctx, &mut s, &m, vec![]);
    let rect = s
        .onglets
        .actif()
        .unwrap()
        .contenu
        .redaction
        .rect_image(2)
        .expect("image peinte");
    // Un clic la choisit : sa ligne est sélectionnée.
    image(&ctx, &mut s, &m, clic(rect.center()));
    let edition = &s.onglets.actif().unwrap().contenu.redaction.edition;
    assert_eq!(edition.atomiques_pris(), [2], "l'image est choisie");

    // Ctrl+C : copiée comme image (lue et décodée hors du fil d'interface).
    let sortie = image(&ctx, &mut s, &m, vec![Event::Copy]);
    let copiee = sortie
        .platform_output
        .commands
        .iter()
        .any(|c| matches!(c, egui::OutputCommand::CopyImage(i) if i.size == [60, 40]));
    assert!(copiee, "{:?}", sortie.platform_output.commands.len());

    // Suppr : effacée en une étape ; Ctrl+Z la rend.
    image(&ctx, &mut s, &m, vec![touche(Key::Delete, Modifiers::NONE)]);
    assert!(images_de_l_onglet(&s).is_empty(), "effacée");
    let lignes = s
        .onglets
        .actif()
        .unwrap()
        .contenu
        .redaction
        .edition
        .doc
        .nb_lignes();
    assert_eq!(lignes, 3, "Courses, lait, œufs");
    image(&ctx, &mut s, &m, vec![touche(Key::Z, Modifiers::COMMAND)]);
    assert_eq!(images_de_l_onglet(&s).len(), 1, "rendue");

    // Retour arrière sur l'image choisie : effacée aussi.
    image(&ctx, &mut s, &m, vec![]);
    let rect = s
        .onglets
        .actif()
        .unwrap()
        .contenu
        .redaction
        .rect_image(2)
        .unwrap();
    image(&ctx, &mut s, &m, clic(rect.center()));
    image(&ctx, &mut s, &m, vec![touche(Key::Backspace, Modifiers::NONE)]);
    assert!(images_de_l_onglet(&s).is_empty());

    // Ctrl+X de l'image seule : copiée comme image, puis effacée.
    image(&ctx, &mut s, &m, vec![touche(Key::Z, Modifiers::COMMAND)]);
    image(&ctx, &mut s, &m, vec![]);
    let rect = s
        .onglets
        .actif()
        .unwrap()
        .contenu
        .redaction
        .rect_image(2)
        .unwrap();
    image(&ctx, &mut s, &m, clic(rect.center()));
    let sortie = image(&ctx, &mut s, &m, vec![Event::Cut]);
    assert!(
        sortie
            .platform_output
            .commands
            .iter()
            .any(|c| matches!(c, egui::OutputCommand::CopyImage(_))),
        "coupée comme image"
    );
    assert!(images_de_l_onglet(&s).is_empty(), "coupée");
}

#[test]
fn deposer_coller_des_fichiers_et_coller_du_menu() {
    let (d, m, mut s, _id, ctx) = note_ouverte("deposer");
    let source = d.0.join("source");
    std::fs::create_dir_all(&source).unwrap();
    let chemin = source.join("photo.png");
    std::fs::write(&chemin, png(30, 20)).unwrap();
    // Fichier déposé sur la zone.
    let theme = Prereglage::Sombre.theme(crate::mode::Mode::Rapide);
    let entree = RawInput {
        screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(900.0, 600.0))),
        dropped_files: vec![egui::DroppedFile {
            path: Some(chemin.clone()),
            ..Default::default()
        }],
        ..Default::default()
    };
    let _ = ctx.run(entree, |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| s.afficher_contenu(ui, &m, &theme));
    });
    attendre(&mut s, &m);
    assert_eq!(images_de_l_onglet(&s).len(), 1, "déposée");
    // Fichier copié dans l'Explorateur, collé par Ctrl+V.
    simuler_presse_papiers(Some(PressePapiers::Fichiers(vec![chemin.clone()])));
    image(&ctx, &mut s, &m, vec![ctrl_v_relache()]);
    attendre(&mut s, &m);
    assert_eq!(images_de_l_onglet(&s).len(), 2, "fichier collé");
    // « Coller » d'un menu (FR-137) : même chemin.
    simuler_presse_papiers(Some(PressePapiers::Image(Ok(png(10, 10)))));
    s.onglets
        .actif_mut()
        .unwrap()
        .contenu
        .redaction
        .demander_collage_image();
    image(&ctx, &mut s, &m, vec![]);
    attendre(&mut s, &m);
    assert_eq!(images_de_l_onglet(&s).len(), 3, "« Coller » du menu");
    // Un fichier qui n'est pas une image : refusé, bandeau, rien de posé.
    let texte = source.join("liste.txt");
    std::fs::write(&texte, "pas une image").unwrap();
    simuler_presse_papiers(Some(PressePapiers::Fichiers(vec![texte])));
    image(&ctx, &mut s, &m, vec![ctrl_v_relache()]);
    attendre(&mut s, &m);
    assert_eq!(images_de_l_onglet(&s).len(), 3);
    let sortie = image(&ctx, &mut s, &m, vec![]);
    let bandeau = sortie.shapes.iter().any(|f| {
        matches!(&f.shape, egui::epaint::Shape::Text(t) if t.galley.text().starts_with("Image : Ce fichier"))
    });
    assert!(bandeau, "l'utilisateur est prévenu");
    // Presse-papiers vide (ou du texte) : rien.
    image(&ctx, &mut s, &m, vec![ctrl_v_relache()]);
    attendre(&mut s, &m);
    assert_eq!(images_de_l_onglet(&s).len(), 3);
}

#[test]
fn note_protegee_cle_de_l_image_jamais_en_clair() {
    let (d, m) = magasin("protegee");
    let t = Trousseau::nouveau();
    let ops = Operations::new(&m, &t);
    let id = ops.creer_note_rapide("Secret\nligne").unwrap();
    ops.proteger(&id, MOT_DE_PASSE, false).unwrap();
    let mut s = lancer(&m);
    s.ouvrir_note(&m, &id);
    assert!(s.deverrouiller(&m, &id, Zeroizing::new(MOT_DE_PASSE.to_owned())));
    attendre(&mut s, &m);
    assert!(!s.onglets.actif().unwrap().contenu.verrouille, "déverrouillée");
    let ctx = Context::default();
    image(&ctx, &mut s, &m, vec![]);
    image(&ctx, &mut s, &m, vec![]);
    simuler_presse_papiers(Some(PressePapiers::Image(Ok(png(16, 16)))));
    image(&ctx, &mut s, &m, vec![ctrl_v_relache()]);
    attendre(&mut s, &m);
    let (_, reference) = images_de_l_onglet(&s).remove(0);
    assert!(!reference.key.is_empty());
    s.tout_enregistrer();
    attendre(&mut s, &m);
    let disque = std::fs::read_to_string(d.0.join("36note.json")).unwrap();
    assert!(disque.contains(&id), "36note.json lu");
    assert!(
        !disque.contains(&reference.key),
        "la clé de l'image n'apparaît pas en clair"
    );
    assert!(item(&m, &id).encrypted.is_some(), "contenu chiffré");
    // Relue avec le mot de passe : l'image est là.
    let t = Trousseau::nouveau();
    Operations::new(&m, &t).ouvrir(&id, MOT_DE_PASSE).unwrap();
    let blocs = t.blocs_de(&item(&m, &id)).unwrap();
    assert!(blocs.iter().any(|b| b.image.as_ref() == Some(&reference)));
}

/// Revue de FR-136 : Ctrl+Maj+X (Barré) arrive aussi en `Cut` (egui-winit) ; sur une image
/// choisie seule, il ne doit ni la couper ni l'effacer, comme en vue complète.
#[test]
fn ctrl_maj_x_sur_une_image_choisie_ne_la_coupe_pas() {
    let (_d, m, mut s, _id, ctx) = note_ouverte("barre");
    simuler_presse_papiers(Some(PressePapiers::Image(Ok(png(60, 40)))));
    image(&ctx, &mut s, &m, vec![ctrl_v_relache()]);
    attendre(&mut s, &m);
    image(&ctx, &mut s, &m, vec![]);
    let rect = s
        .onglets
        .actif()
        .unwrap()
        .contenu
        .redaction
        .rect_image(2)
        .expect("image peinte");
    image(&ctx, &mut s, &m, clic(rect.center()));
    assert_eq!(
        s.onglets
            .actif()
            .unwrap()
            .contenu
            .redaction
            .edition
            .atomiques_pris(),
        [2],
        "l'image est choisie"
    );
    let theme = Prereglage::Sombre.theme(crate::mode::Mode::Rapide);
    let maj_ctrl = Modifiers::COMMAND | Modifiers::SHIFT;
    let entree = RawInput {
        screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(900.0, 600.0))),
        modifiers: maj_ctrl,
        events: vec![touche(Key::X, maj_ctrl), Event::Cut],
        ..Default::default()
    };
    let sortie = ctx.run(entree, |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| s.afficher_contenu(ui, &m, &theme));
    });
    assert_eq!(images_de_l_onglet(&s).len(), 1, "l'image reste");
    assert!(
        !sortie
            .platform_output
            .commands
            .iter()
            .any(|c| matches!(c, egui::OutputCommand::CopyImage(_))),
        "rien n'est copié"
    );
}
