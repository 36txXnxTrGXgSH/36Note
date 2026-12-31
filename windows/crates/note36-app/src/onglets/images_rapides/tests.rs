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

thread_local! {
    /// Horloge simulée : chaque image egui avance d'1/60 s (double-clic, glisser).
    static HORLOGE: std::cell::Cell<f64> = const { std::cell::Cell::new(0.0) };
}

/// Une image egui de la session (fenêtre de 900 × 600 points).
fn image(ctx: &Context, s: &mut SessionRapide, m: &Magasin, events: Vec<Event>) -> egui::FullOutput {
    let theme = Prereglage::Sombre.theme(crate::mode::Mode::Rapide);
    let temps = HORLOGE.with(|h| {
        h.set(h.get() + 1.0 / 60.0);
        h.get()
    });
    let entree = RawInput {
        screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(900.0, 600.0))),
        events,
        time: Some(temps),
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

// ---------------------------------------------------------------------------------------------
// FR-145 : poignées, double-clic et déplacement d'une image en note rapide (même composant que
// la vue complète, FR-126).

/// Note rapide avec une capture de 200 × 100 posée à la ligne 2, peinte.
fn note_avec_image(nom: &str) -> (Dossier, Arc<Magasin>, SessionRapide, String, Context, Rect) {
    let (d, m, mut s, id, ctx) = note_ouverte(nom);
    simuler_presse_papiers(Some(PressePapiers::Image(Ok(png(200, 100)))));
    image(&ctx, &mut s, &m, vec![ctrl_v_relache()]);
    attendre(&mut s, &m);
    s.tout_enregistrer();
    attendre(&mut s, &m);
    image(&ctx, &mut s, &m, vec![]);
    let rect = rect_de_l_image(&s, 2);
    (d, m, s, id, ctx, rect)
}

/// Laisse passer le délai du triple clic d'egui (0,6 s) : le clic suivant est un clic simple.
fn attendre_double_clic(ctx: &Context, s: &mut SessionRapide, m: &Magasin) {
    for _ in 0..45 {
        image(ctx, s, m, vec![]);
    }
}

fn rect_de_l_image(s: &SessionRapide, n: usize) -> Rect {
    s.onglets
        .actif()
        .unwrap()
        .contenu
        .redaction
        .rect_image(n)
        .expect("image peinte")
}

fn redaction(s: &SessionRapide) -> &crate::redaction::Redaction {
    &s.onglets.actif().unwrap().contenu.redaction
}

fn appui(p: Pos2, presse: bool) -> Event {
    Event::PointerButton {
        pos: p,
        button: egui::PointerButton::Primary,
        pressed: presse,
        modifiers: Modifiers::NONE,
    }
}

/// Glisse le bouton gauche de `de` à `a`, en plusieurs images ; `pendant` est appelé avant le
/// relâchement (le geste est alors en cours).
fn glisser(
    ctx: &Context,
    s: &mut SessionRapide,
    m: &Magasin,
    de: Pos2,
    a: Pos2,
    mut pendant: impl FnMut(&mut SessionRapide),
) {
    image(ctx, s, m, vec![Event::PointerMoved(de), appui(de, true)]);
    for i in 1..=6 {
        let p = de + (a - de) * (i as f32 / 6.0);
        image(ctx, s, m, vec![Event::PointerMoved(p)]);
    }
    pendant(s);
    image(ctx, s, m, vec![appui(a, false)]);
    image(ctx, s, m, vec![]);
}

#[test]
fn poignee_d_angle_agrandit_en_gardant_les_proportions_une_etape() {
    let (_d, m, mut s, id, ctx, rect) = note_avec_image("poignee");
    assert_eq!(rect.size(), vec2(200.0, 100.0), "taille d'origine");
    // Un clic la choisit : cadre et poignées.
    image(&ctx, &mut s, &m, clic(rect.center()));
    assert_eq!(redaction(&s).edition.atomiques_pris(), [2]);
    image(&ctx, &mut s, &m, vec![]);
    // Coin bas droit tiré de +100 sur la diagonale : 300 × 150.
    let coin = rect.right_bottom();
    glisser(&ctx, &mut s, &m, coin, coin + vec2(100.0, 50.0), |s| {
        assert!(redaction(s).geste_image_en_cours(), "redimensionnement en cours");
        // Rien n'est écrit pendant le glisser.
        s.enregistrer_notes_si_du(&m, Instant::now() + Duration::from_secs(5), None);
        assert!(!s.en_attente() || redaction(s).geste_image_en_cours());
    });
    assert!(!redaction(&s).geste_image_en_cours());
    let (_, reference) = images_de_l_onglet(&s).remove(0);
    assert_eq!(reference.largeur_pc, 300, "largeurPc écrite au relâchement");
    assert_eq!((reference.width, reference.height), (200, 100), "fichier intact");
    assert_eq!(
        reference.largeur_telephone, 0.0,
        "taille du téléphone jamais touchée"
    );
    image(&ctx, &mut s, &m, vec![]);
    assert_eq!(rect_de_l_image(&s, 2).size(), vec2(300.0, 150.0));
    // Enregistrée dans la note.
    s.tout_enregistrer();
    attendre(&mut s, &m);
    let disque = item(&m, &id);
    let bloc = disque
        .blocks
        .iter()
        .find(|b| b.genre == BlockType::Image)
        .unwrap();
    assert_eq!(bloc.image.as_ref().map(|i| i.largeur_pc), Some(300));
    // Une seule étape d'annulation.
    image(&ctx, &mut s, &m, vec![touche(Key::Z, Modifiers::COMMAND)]);
    assert_eq!(images_de_l_onglet(&s)[0].1.largeur_pc, 200);
    image(&ctx, &mut s, &m, vec![touche(Key::Z, Modifiers::COMMAND)]);
    assert!(images_de_l_onglet(&s).is_empty(), "l'étape d'avant : le collage");
}

#[test]
fn poignee_bornee_a_quatre_fois_l_origine_et_double_clic() {
    let (_d, m, mut s, _id, ctx, rect) = note_avec_image("bornes");
    image(&ctx, &mut s, &m, clic(rect.center()));
    image(&ctx, &mut s, &m, vec![]);
    let droite = rect.right_center();
    glisser(&ctx, &mut s, &m, droite, droite + vec2(2000.0, 0.0), |_| {});
    // 4 × la taille d'origine, au moins la largeur du texte (D-062).
    let largeur = images_de_l_onglet(&s)[0].1.largeur_pc;
    let texte = redaction(&s).largeur_texte_vue();
    assert_eq!(
        largeur,
        (800.0_f32).max(texte).round() as i32,
        "{largeur} {texte}"
    );
    // Défilement de côté : la zone est plus large que la vue.
    image(&ctx, &mut s, &m, vec![]);
    assert!(rect_de_l_image(&s, 2).width() > 700.0);
    // Double-clic sur l'image : taille d'origine, puis automatique.
    let centre = rect_de_l_image(&s, 2).center();
    let mut double = clic(centre);
    double.extend(clic(centre));
    image(&ctx, &mut s, &m, double.clone());
    assert_eq!(images_de_l_onglet(&s)[0].1.largeur_pc, 200, "taille d'origine");
    attendre_double_clic(&ctx, &mut s, &m);
    let centre = rect_de_l_image(&s, 2).center();
    image(&ctx, &mut s, &m, clic(centre));
    image(&ctx, &mut s, &m, clic(centre));
    assert_eq!(images_de_l_onglet(&s)[0].1.largeur_pc, 0, "automatique");
}

#[test]
fn echap_abandonne_et_le_texte_autour_reste_cliquable() {
    let (_d, m, mut s, _id, ctx, rect) = note_avec_image("echap");
    image(&ctx, &mut s, &m, clic(rect.center()));
    image(&ctx, &mut s, &m, vec![]);
    let coin = rect.right_bottom();
    glisser(&ctx, &mut s, &m, coin, coin + vec2(60.0, 30.0), |s| {
        let _ = s;
    });
    let apres = images_de_l_onglet(&s)[0].1.largeur_pc;
    assert!(apres > 200);
    // Échap pendant un glisser : rien n'est écrit.
    attendre_double_clic(&ctx, &mut s, &m);
    let centre = rect_de_l_image(&s, 2).center();
    image(&ctx, &mut s, &m, clic(centre));
    image(&ctx, &mut s, &m, vec![]);
    let coin = rect_de_l_image(&s, 2).right_bottom();
    image(
        &ctx,
        &mut s,
        &m,
        vec![Event::PointerMoved(coin), appui(coin, true)],
    );
    for i in 1..=4 {
        image(
            &ctx,
            &mut s,
            &m,
            vec![Event::PointerMoved(coin + vec2(-20.0 * i as f32, 0.0))],
        );
    }
    image(&ctx, &mut s, &m, vec![touche(Key::Escape, Modifiers::NONE)]);
    image(&ctx, &mut s, &m, vec![appui(coin, false)]);
    assert_eq!(images_de_l_onglet(&s)[0].1.largeur_pc, apres, "Échap abandonne");
    // Un clic sur le texte de la ligne 1 (sous la ligne du titre) y pose le curseur.
    attendre_double_clic(&ctx, &mut s, &m);
    let texte = pos2(rect.min.x + 30.0, rect.min.y - 11.0);
    image(&ctx, &mut s, &m, clic(texte));
    let e = &redaction(&s).edition;
    assert_eq!(e.curseur.ligne, 1, "curseur dans « lait »");
    assert!(
        e.ancre.is_none() || e.ancre == Some(e.curseur),
        "aucune sélection"
    );
}

#[test]
fn alt_haut_ne_passe_jamais_au_dessus_du_titre() {
    let (_d, m, mut s, _id, ctx, rect) = note_avec_image("titre");
    image(&ctx, &mut s, &m, clic(rect.center()));
    image(&ctx, &mut s, &m, vec![touche(Key::ArrowUp, Modifiers::ALT)]);
    assert_eq!(images_de_l_onglet(&s)[0].0, 1, "au-dessus de « lait »");
    image(&ctx, &mut s, &m, vec![touche(Key::ArrowUp, Modifiers::ALT)]);
    assert_eq!(images_de_l_onglet(&s)[0].0, 1, "le titre reste la première ligne");
    let doc = &redaction(&s).edition.doc;
    assert_eq!(doc.texte(0).map(|t| t.0), Some("Courses"));
    // Glisser l'image tout en haut : elle s'arrête sous le titre.
    image(&ctx, &mut s, &m, vec![]);
    let r = rect_de_l_image(&s, 1);
    glisser(&ctx, &mut s, &m, r.center(), pos2(r.center().x, 2.0), |_| {});
    let doc = &redaction(&s).edition.doc;
    assert_eq!(doc.texte(0).map(|t| t.0), Some("Courses"));
    assert_eq!(images_de_l_onglet(&s)[0].0, 1);
}

/// La cause de FR-146 : le clic droit sur l'image elle-même était pris par le widget de l'image
/// (`Images::afficher`, `Sense::click`), posé par-dessus la zone ; il n'arrivait jamais au menu.
#[test]
fn clic_droit_sur_l_image_ouvre_un_menu() {
    let (_d, m, mut s, _id, ctx, rect) = note_avec_image("clic-droit");
    let p = rect.center();
    let sortie = image(
        &ctx,
        &mut s,
        &m,
        vec![
            Event::PointerMoved(p),
            Event::PointerButton {
                pos: p,
                button: egui::PointerButton::Secondary,
                pressed: true,
                modifiers: Modifiers::NONE,
            },
            Event::PointerButton {
                pos: p,
                button: egui::PointerButton::Secondary,
                pressed: false,
                modifiers: Modifiers::NONE,
            },
        ],
    );
    let _ = sortie;
    let sortie = image(&ctx, &mut s, &m, vec![]);
    let textes: Vec<String> = sortie
        .shapes
        .iter()
        .filter_map(|f| match &f.shape {
            egui::epaint::Shape::Text(t) => Some(t.galley.text().to_owned()),
            _ => None,
        })
        .collect();
    assert!(
        textes.iter().any(|t| t == "Copier l’image"),
        "menu de l'image : {textes:?}"
    );
    assert_eq!(
        redaction(&s).edition.atomiques_pris(),
        [2],
        "et l'image est choisie"
    );
}

// ---------------------------------------------------------------------------------------------
// FR-146 : menu clic droit de l'image en note rapide, de bout en bout (fichiers réels dans un
// dossier temporaire, sélecteur simulé).

fn clic_droit(p: Pos2) -> Vec<Event> {
    let bouton = |pressed| Event::PointerButton {
        pos: p,
        button: egui::PointerButton::Secondary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    vec![Event::PointerMoved(p), bouton(true), bouton(false)]
}

/// Textes peints et leur position.
fn textes_peints(sortie: &egui::FullOutput) -> Vec<(String, Pos2)> {
    fn aplatir(f: &egui::epaint::Shape, sortie: &mut Vec<(String, Pos2)>) {
        match f {
            egui::epaint::Shape::Vec(v) => v.iter().for_each(|f| aplatir(f, sortie)),
            egui::epaint::Shape::Text(t) => sortie.push((t.galley.text().to_owned(), t.pos)),
            _ => {}
        }
    }
    let mut v = Vec::new();
    for f in &sortie.shapes {
        aplatir(&f.shape, &mut v);
    }
    v
}

/// Clique l'élément `libelle` du menu ouvert (survole d'abord `sous_menu` s'il y en a un).
fn choisir_dans_le_menu(
    ctx: &Context,
    s: &mut SessionRapide,
    m: &Magasin,
    sous_menu: Option<&str>,
    libelle: &str,
) {
    let position = |sortie: &egui::FullOutput, texte: &str| {
        textes_peints(sortie)
            .into_iter()
            .find(|(t, _)| t == texte)
            .map(|(_, p)| p + vec2(4.0, 6.0))
            .unwrap_or_else(|| panic!("« {texte} » absent : {:?}", textes_peints(sortie)))
    };
    let mut sortie = image(ctx, s, m, vec![]);
    if let Some(sous) = sous_menu {
        let p = position(&sortie, sous);
        image(ctx, s, m, vec![Event::PointerMoved(p)]);
        sortie = image(ctx, s, m, vec![Event::PointerMoved(p)]);
    }
    let p = position(&sortie, libelle);
    image(ctx, s, m, vec![Event::PointerMoved(p)]);
    image(ctx, s, m, vec![appui(p, true)]);
    image(ctx, s, m, vec![appui(p, false)]);
    image(ctx, s, m, vec![]);
}

#[test]
fn clic_droit_pied_avec_le_poids_du_fichier() {
    let (_d, m, mut s, _id, ctx, rect) = note_avec_image("pied");
    image(&ctx, &mut s, &m, clic_droit(rect.center()));
    let sortie = image(&ctx, &mut s, &m, vec![]);
    let pied = textes_peints(&sortie)
        .into_iter()
        .map(|(t, _)| t)
        .find(|t| t.contains("pixels"))
        .expect("pied du menu");
    assert!(
        pied.starts_with("200\u{a0}×\u{a0}100\u{a0}pixels · PNG · "),
        "{pied}"
    );
    assert!(pied.ends_with("octets") || pied.ends_with("Ko"), "{pied}");
}

#[test]
fn remplacer_l_image_par_un_fichier_choisi() {
    let (d, m, mut s, id, ctx, rect) = note_avec_image("remplacer");
    // Centrée d'abord (Aligner › Au centre) : le bloc garde son alignement après le remplacement.
    image(&ctx, &mut s, &m, clic_droit(rect.center()));
    choisir_dans_le_menu(&ctx, &mut s, &m, Some("Aligner"), "Au centre");
    let (ligne, ancienne) = images_de_l_onglet(&s).remove(0);
    let bloc = redaction(&s).edition.doc.ligne(ligne).map(|v| v.bloc.id.clone());
    let source = d.0.join("source");
    std::fs::create_dir_all(&source).unwrap();
    let chemin = source.join("nouvelle.png");
    std::fs::write(&chemin, png(64, 48)).unwrap();
    crate::redaction::simuler_fichiers_choisis(vec![chemin]);
    image(&ctx, &mut s, &m, vec![]);
    let r = rect_de_l_image(&s, ligne);
    image(&ctx, &mut s, &m, clic_droit(r.center()));
    choisir_dans_le_menu(&ctx, &mut s, &m, None, "Remplacer l’image…");
    attendre(&mut s, &m);
    let (ligne2, nouvelle) = images_de_l_onglet(&s).remove(0);
    assert_eq!(ligne2, ligne, "à la même place");
    assert_ne!(nouvelle.id, ancienne.id, "nouveau fichier");
    assert_eq!(
        (nouvelle.width, nouvelle.height, nouvelle.largeur_pc),
        (64, 48, 64)
    );
    let v = redaction(&s).edition.doc.ligne(ligne).unwrap();
    assert_eq!(Some(v.bloc.id.clone()), bloc, "même bloc");
    assert_eq!(v.bloc.alignement.as_deref(), Some("CENTRE"), "alignement gardé");
    // Enregistrée ; Ctrl+Z rend l'ancienne (son fichier est toujours là).
    s.tout_enregistrer();
    attendre(&mut s, &m);
    assert!(item(&m, &id).image_ids.contains(&nouvelle.id));
    image(&ctx, &mut s, &m, vec![touche(Key::Z, Modifiers::COMMAND)]);
    let (_, rendue) = images_de_l_onglet(&s).remove(0);
    assert_eq!(rendue.id, ancienne.id);
    assert!(note36_core::images::lire(&d.0, &ancienne).is_ok());
}

#[test]
fn faire_pivoter_depuis_le_menu_d_une_note_rapide() {
    let (d, m, mut s, _id, ctx, rect) = note_avec_image("pivoter");
    let (_, avant) = images_de_l_onglet(&s).remove(0);
    image(&ctx, &mut s, &m, clic_droit(rect.center()));
    choisir_dans_le_menu(&ctx, &mut s, &m, Some("Faire pivoter"), "À droite");
    attendre(&mut s, &m);
    let (_, apres) = images_de_l_onglet(&s).remove(0);
    assert_eq!(apres.id, avant.id, "même fichier");
    assert_eq!(apres.key, avant.key, "même clé");
    assert_eq!((apres.width, apres.height), (100, 200), "dimensions échangées");
    assert_eq!(apres.version, avant.version + 1);
    assert!(note36_core::images::lire(&d.0, &apres).is_ok());
}

// ---------------------------------------------------------------- FR-141 : images des cellules

/// Note « Courses / lait / œufs » avec un tableau 2 × 2 après « lait » (ligne 2), peint.
fn note_avec_tableau(nom: &str) -> (Dossier, Arc<Magasin>, SessionRapide, String, Context) {
    let (d, m, mut s, id, ctx) = note_ouverte(nom);
    {
        let r = &mut s.onglets.actif_mut().unwrap().contenu.redaction;
        r.edition.aller(Position::new(1, 4), false);
        let n = r.edition.inserer_tableau_de(2, 2, true);
        assert_eq!(n, 2);
        r.edition.enregistrer(1, false);
    }
    image(&ctx, &mut s, &m, vec![]);
    image(&ctx, &mut s, &m, vec![]);
    (d, m, s, id, ctx)
}

fn table_de_l_onglet(s: &SessionRapide) -> note36_core::modele::TableData {
    redaction(s).edition.tableau(2).cloned().expect("tableau ligne 2")
}

fn rect_cellule(s: &SessionRapide, l: usize, c: usize) -> Rect {
    redaction(s).rect_cellule_ecran(2, l, c).expect("cellule peinte")
}

/// Clic dans la cellule (1, 1) (saisie ouverte), image 120 × 80 collée par Ctrl+V.
fn image_collee_dans_une_cellule(
    nom: &str,
) -> (Dossier, Arc<Magasin>, SessionRapide, String, Context, Vec<u8>) {
    let (d, m, mut s, id, ctx) = note_avec_tableau(nom);
    let cellule = rect_cellule(&s, 1, 1);
    image(&ctx, &mut s, &m, clic(cellule.center()));
    image(&ctx, &mut s, &m, vec![]);
    assert!(redaction(&s).cellule_a_le_focus(), "saisie de la cellule ouverte");
    let capture = png(120, 80);
    simuler_presse_papiers(Some(PressePapiers::Image(Ok(capture.clone()))));
    image(&ctx, &mut s, &m, vec![ctrl_v_relache()]);
    attendre(&mut s, &m);
    image(&ctx, &mut s, &m, vec![]);
    image(&ctx, &mut s, &m, vec![]);
    (d, m, s, id, ctx, capture)
}

#[test]
fn ctrl_v_dans_une_cellule_en_saisie_y_pose_l_image() {
    let (d, m, mut s, id, ctx, capture) = image_collee_dans_une_cellule("cellule-ctrl-v");
    assert!(
        images_de_l_onglet(&s).is_empty(),
        "aucun bloc IMAGE : l'image est dans la cellule"
    );
    let table = table_de_l_onglet(&s);
    let images = table.images_a(1, 1);
    assert_eq!(images.len(), 1);
    let reference = images[0].clone();
    assert_eq!(reference.largeur_pc, 0, "taille automatique");
    assert_eq!((reference.width, reference.height), (120, 80));
    assert_eq!(note36_core::images::lire(&d.0, &reference).unwrap(), capture);
    // Affichée sous le texte de la cellule, à sa taille d'origine (plus petite qu'une colonne),
    // la colonne élargie pour elle ; choisie.
    let rect = redaction(&s)
        .rect_image_cellule(2, 1, 1, 0)
        .expect("image peinte");
    assert_eq!(rect.size(), vec2(120.0, 80.0));
    let cellule = rect_cellule(&s, 1, 1);
    assert!(cellule.contains_rect(rect), "{cellule:?} {rect:?}");
    // Revue : la cellule n'a pas de texte et n'est plus en saisie, aucune bande vide au-dessus.
    assert!(rect.min.y - cellule.min.y <= 7.0, "{cellule:?} {rect:?}");
    assert_eq!(redaction(&s).image_cellule_choisie(), Some((2, 1, 1, 0)));
    // Enregistrée au format D-064, son identifiant dans `imageIds`.
    s.tout_enregistrer();
    attendre(&mut s, &m);
    let disque = item(&m, &id);
    assert_eq!(disque.image_ids, std::slice::from_ref(&reference.id));
    let bloc = disque
        .blocks
        .iter()
        .find(|b| b.genre == BlockType::Table)
        .unwrap();
    let json = serde_json::to_value(bloc).unwrap();
    assert_eq!(
        json["table"]["cellImages"]["1:1"][0]["id"],
        reference.id.as_str(),
        "{json}"
    );
    // Ctrl+Z : partie d'un coup.
    image(&ctx, &mut s, &m, vec![touche(Key::Z, Modifiers::COMMAND)]);
    assert!(table_de_l_onglet(&s).cell_images.is_empty());
}

#[test]
fn image_de_cellule_choisie_copiee_supprimee_et_rendue() {
    let (_d, m, mut s, _id, ctx, _) = image_collee_dans_une_cellule("cellule-choisir");
    // Un clic ailleurs la quitte ; un clic sur elle la choisit (sans ouvrir la saisie).
    image(&ctx, &mut s, &m, clic(pos2(600.0, 500.0)));
    assert_eq!(redaction(&s).image_cellule_choisie(), None);
    attendre_double_clic(&ctx, &mut s, &m);
    let rect = redaction(&s).rect_image_cellule(2, 1, 1, 0).unwrap();
    image(&ctx, &mut s, &m, clic(rect.center()));
    assert_eq!(redaction(&s).image_cellule_choisie(), Some((2, 1, 1, 0)));
    assert!(!redaction(&s).cellule_a_le_focus());
    image(&ctx, &mut s, &m, vec![]);
    // Ctrl+C : copiée comme image.
    let sortie = image(&ctx, &mut s, &m, vec![Event::Copy]);
    let sortie2 = image(&ctx, &mut s, &m, vec![]);
    let copiee = |o: &egui::FullOutput| {
        o.platform_output
            .commands
            .iter()
            .any(|c| matches!(c, egui::OutputCommand::CopyImage(i) if i.size == [120, 80]))
    };
    assert!(copiee(&sortie) || copiee(&sortie2), "copiée comme image");
    // Suppr : retirée en une étape ; Ctrl+Z la rend.
    image(&ctx, &mut s, &m, vec![touche(Key::Delete, Modifiers::NONE)]);
    assert!(table_de_l_onglet(&s).cell_images.is_empty(), "retirée");
    image(&ctx, &mut s, &m, vec![touche(Key::Z, Modifiers::COMMAND)]);
    assert_eq!(table_de_l_onglet(&s).images_a(1, 1).len(), 1, "rendue");
    // Retour arrière aussi.
    image(&ctx, &mut s, &m, vec![]);
    attendre_double_clic(&ctx, &mut s, &m);
    let rect = redaction(&s).rect_image_cellule(2, 1, 1, 0).unwrap();
    image(&ctx, &mut s, &m, clic(rect.center()));
    image(&ctx, &mut s, &m, vec![touche(Key::Backspace, Modifiers::NONE)]);
    assert!(table_de_l_onglet(&s).cell_images.is_empty());
}

#[test]
fn poignee_et_menu_d_une_image_de_cellule() {
    let (_d, m, mut s, _id, ctx, _) = image_collee_dans_une_cellule("cellule-poignee");
    let rect = redaction(&s).rect_image_cellule(2, 1, 1, 0).unwrap();
    // Coin bas droit tiré de +60 : 180 × 120, la colonne s'élargit (taille choisie).
    let coin = rect.right_bottom();
    glisser(&ctx, &mut s, &m, coin, coin + vec2(60.0, 40.0), |_| {});
    let table = table_de_l_onglet(&s);
    assert_eq!(table.images_a(1, 1)[0].largeur_pc, 180);
    image(&ctx, &mut s, &m, vec![]);
    let rect = redaction(&s).rect_image_cellule(2, 1, 1, 0).unwrap();
    assert_eq!(rect.size(), vec2(180.0, 120.0));
    assert!(rect_cellule(&s, 1, 1).width() >= 180.0);
    // Une étape d'annulation.
    image(&ctx, &mut s, &m, vec![touche(Key::Z, Modifiers::COMMAND)]);
    assert_eq!(table_de_l_onglet(&s).images_a(1, 1)[0].largeur_pc, 0);
    // Clic droit : le menu de l'image (FR-146), sans ce qui n'a pas de sens dans une cellule.
    image(&ctx, &mut s, &m, vec![]);
    attendre_double_clic(&ctx, &mut s, &m);
    let rect = redaction(&s).rect_image_cellule(2, 1, 1, 0).unwrap();
    image(&ctx, &mut s, &m, clic_droit(rect.center()));
    let sortie = image(&ctx, &mut s, &m, vec![]);
    let textes: Vec<String> = textes_peints(&sortie).into_iter().map(|(t, _)| t).collect();
    for attendu in [
        "Couper l’image",
        "Copier l’image",
        "Supprimer l’image",
        "Taille",
        "Faire pivoter",
    ] {
        assert!(textes.iter().any(|t| t == attendu), "{attendu} : {textes:?}");
    }
    for absent in [
        "Aligner",
        "Monter d’une ligne",
        "Ajuster à la largeur",
        "Insérer une ligne au-dessus",
    ] {
        assert!(!textes.iter().any(|t| t == absent), "{absent} : {textes:?}");
    }
    assert!(
        textes
            .iter()
            .any(|t| t.contains("120\u{a0}×\u{a0}80\u{a0}pixels")),
        "{textes:?}"
    );
    choisir_dans_le_menu(&ctx, &mut s, &m, None, "Supprimer l’image");
    assert!(table_de_l_onglet(&s).cell_images.is_empty(), "supprimée du menu");
}

#[test]
fn deposer_un_fichier_sur_une_cellule_et_coller_du_menu_du_tableau() {
    let (d, m, mut s, _id, ctx) = note_avec_tableau("cellule-deposer");
    let source = d.0.join("source");
    std::fs::create_dir_all(&source).unwrap();
    let chemin = source.join("photo.png");
    std::fs::write(&chemin, png(30, 20)).unwrap();
    let cible = rect_cellule(&s, 1, 0).center();
    let theme = Prereglage::Sombre.theme(crate::mode::Mode::Rapide);
    let entree = RawInput {
        screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(900.0, 600.0))),
        events: vec![Event::PointerMoved(cible)],
        time: Some(HORLOGE.with(|h| {
            h.set(h.get() + 1.0 / 60.0);
            h.get()
        })),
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
    assert!(images_de_l_onglet(&s).is_empty());
    assert_eq!(
        table_de_l_onglet(&s).images_a(1, 0).len(),
        1,
        "déposée dans la cellule"
    );
    // « Coller l'image » du menu du tableau sur la cellule (0, 1).
    image(&ctx, &mut s, &m, vec![]);
    attendre_double_clic(&ctx, &mut s, &m);
    simuler_presse_papiers(Some(PressePapiers::Image(Ok(png(10, 10)))));
    let entete = rect_cellule(&s, 0, 1).center();
    image(&ctx, &mut s, &m, clic_droit(entete));
    choisir_dans_le_menu(&ctx, &mut s, &m, None, "Coller l’image");
    image(&ctx, &mut s, &m, vec![]);
    attendre(&mut s, &m);
    let table = table_de_l_onglet(&s);
    assert_eq!(table.images_a(0, 1).len(), 1, "collée du menu du tableau");
    // Une ligne insérée au-dessus de la ligne 1 : l'image déposée descend avec sa cellule.
    let r = &mut s.onglets.actif_mut().unwrap().contenu.redaction;
    r.edition.modifier_tableau(2, |t| t.inserer_ligne(1));
    let table = table_de_l_onglet(&s);
    assert!(table.images_a(1, 0).is_empty());
    assert_eq!(table.images_a(2, 0).len(), 1);
}

/// Photo inventée : un dégradé avec un disque clair (pour les captures).
fn photo(l: u32, h: u32, teinte: [u8; 3]) -> Vec<u8> {
    let (cx, cy, rayon) = (l as f32 * 0.55, h as f32 * 0.45, l.min(h) as f32 * 0.28);
    let img = image::RgbaImage::from_fn(l, h, |x, y| {
        let (fx, fy) = (x as f32 / l as f32, y as f32 / h as f32);
        let d = ((x as f32 - cx).powi(2) + (y as f32 - cy).powi(2)).sqrt();
        if d < rayon {
            image::Rgba([250, 236, 190, 255])
        } else {
            let k = 0.55 + 0.45 * (1.0 - fy);
            image::Rgba([
                (f32::from(teinte[0]) * k + 30.0 * fx) as u8,
                (f32::from(teinte[1]) * k) as u8,
                (f32::from(teinte[2]) * k + 20.0 * fx) as u8,
                255,
            ])
        }
    });
    let mut sortie = Vec::new();
    image::DynamicImage::ImageRgba8(img)
        .write_to(&mut std::io::Cursor::new(&mut sortie), image::ImageFormat::Png)
        .unwrap();
    sortie
}

/// Captures PNG pour un humain (variable `NOTE36_APERCUS` : dossier de sortie) : images dans
/// les cellules d'un tableau de note rapide (FR-141) ; sans la variable, ne fait rien. Rendu
/// hors écran (rastériseur logiciel de FR-134), magasin temporaire, note inventée.
#[test]
fn apercus_images_cellules_png() {
    use crate::theme::tests_lisibilite::{Rendu, rasteriser};
    let Some(dossier) = std::env::var_os("NOTE36_APERCUS").map(std::path::PathBuf::from) else {
        return;
    };
    std::fs::create_dir_all(&dossier).unwrap();
    let scenes = [
        ("fr141-note-rapide-cellules-sombre.png", Prereglage::Sombre),
        ("fr141-menu-image-cellule-clair.png", Prereglage::Clair),
        ("fr141-image-agrandie-sepia.png", Prereglage::Sepia),
    ];
    for (rang, (nom, prereglage)) in scenes.into_iter().enumerate() {
        let (d, m) = magasin(&format!("apercu-{rang}"));
        let t = Trousseau::nouveau();
        let id = Operations::new(&m, &t)
            .creer_note_rapide("Inventaire du grenier\nÀ trier avant le printemps")
            .unwrap();
        let mut s = lancer(&m);
        s.ouvrir_note(&m, &id);
        let theme = prereglage.theme(crate::mode::Mode::Rapide);
        let mut rendu = Rendu::nouveau();
        crate::theme::appliquer(&theme, &rendu.ctx);
        let dessiner = |rendu: &mut Rendu, s: &mut SessionRapide, events: Vec<Event>| {
            rendu.image_avec(events, |ctx| {
                egui::CentralPanel::default()
                    .frame(egui::Frame::NONE.fill(theme.fond_edition))
                    .show(ctx, |ui| s.afficher_contenu(ui, &m, &theme));
            })
        };
        dessiner(&mut rendu, &mut s, vec![]);
        let lampe = note36_core::images::enregistrer_octets(
            &d.0,
            &photo(180, 120, [150, 90, 40]),
            "image/png",
            180,
            120,
        )
        .unwrap();
        let vase =
            note36_core::images::enregistrer_octets(&d.0, &photo(96, 96, [40, 80, 170]), "image/png", 96, 96)
                .unwrap();
        {
            let r = &mut s.onglets.actif_mut().unwrap().contenu.redaction;
            r.edition.aller(Position::new(1, 26), false);
            let n = r.edition.inserer_tableau_de(3, 3, true);
            r.edition.modifier_tableau(n, |t| {
                for (l, c, texte) in [
                    (0, 0, "Objet"),
                    (0, 1, "Photo"),
                    (0, 2, "Remarque"),
                    (1, 0, "Lampe à pétrole"),
                    (1, 2, "Mèche à changer"),
                    (2, 0, "Vase bleu"),
                    (2, 1, "Côté fêlé :"),
                    (2, 2, "À recoller"),
                ] {
                    t.definir_cellule(l, c, texte);
                }
                t.ajouter_image_cellule(1, 1, lampe.clone());
                t.ajouter_image_cellule(2, 1, vase.clone());
                if rang == 2 {
                    t.cell_images.get_mut("1:1").unwrap()[0].largeur_pc = 300;
                }
            });
            r.edition.enregistrer(1, false);
        }
        // Les images se décodent sur un fil à part.
        for _ in 0..40 {
            dessiner(&mut rendu, &mut s, vec![]);
            std::thread::sleep(Duration::from_millis(15));
        }
        let rect = redaction(&s)
            .rect_image_cellule(2, 1, 1, 0)
            .expect("image peinte");
        let mut sortie = match rang {
            0 => dessiner(&mut rendu, &mut s, clic(rect.center())),
            1 => dessiner(&mut rendu, &mut s, clic_droit(rect.center())),
            _ => dessiner(&mut rendu, &mut s, vec![]),
        };
        for _ in 0..3 {
            sortie = dessiner(&mut rendu, &mut s, vec![]);
        }
        rasteriser(&rendu, &sortie, theme.fond_edition)
            .save(dossier.join(nom))
            .unwrap();
    }
}

// ---------------------------------------------------------------- FR-147 : effacer un tableau

#[test]
fn effacer_une_selection_de_mots_et_de_tableau_en_note_rapide() {
    let (_d, m, mut s, _id, ctx) = note_avec_tableau("effacer-tableau");
    // De « la|it » au début de « œufs » : le tableau (ligne 2) est pris.
    {
        let e = &mut s.onglets.actif_mut().unwrap().contenu.redaction.edition;
        e.aller(Position::new(1, 2), false);
        e.aller(Position::new(3, 0), true);
        assert_eq!(e.atomiques_pris(), [2]);
    }
    image(&ctx, &mut s, &m, vec![touche(Key::Backspace, Modifiers::NONE)]);
    let e = &redaction(&s).edition;
    assert_eq!(e.doc.nb_lignes(), 2, "Courses, laœufs : le tableau est parti");
    assert!((0..e.doc.nb_lignes()).all(|n| e.tableau(n).is_none()));
    // Ctrl+Z rend le texte et le tableau en une fois.
    image(&ctx, &mut s, &m, vec![touche(Key::Z, Modifiers::COMMAND)]);
    assert!(redaction(&s).edition.tableau(2).is_some(), "tableau rendu");
    assert_eq!(redaction(&s).edition.doc.nb_lignes(), 4);
    // Suppr fait de même.
    {
        let e = &mut s.onglets.actif_mut().unwrap().contenu.redaction.edition;
        e.aller(Position::new(1, 2), false);
        e.aller(Position::new(3, 0), true);
    }
    image(&ctx, &mut s, &m, vec![touche(Key::Delete, Modifiers::NONE)]);
    assert_eq!(redaction(&s).edition.doc.nb_lignes(), 2);
}

/// Onglet fermé juste après Ctrl+V, avant que l'image soit prête : il attend qu'elle soit posée
/// et la note écrite, puis se ferme.
#[test]
fn onglet_ferme_aussitot_apres_un_collage_l_image_est_gardee() {
    let (d, m, mut s, id, ctx) = note_ouverte("fermee-aussitot");
    let capture = png(120, 80);
    simuler_presse_papiers(Some(PressePapiers::Image(Ok(capture.clone()))));
    image(&ctx, &mut s, &m, vec![ctrl_v_relache()]);
    s.fermer(0);
    attendre(&mut s, &m);
    let disque = item(&m, &id);
    let reference = disque
        .blocks
        .iter()
        .find_map(|b| b.image.clone())
        .expect("image dans la note enregistrée");
    assert_eq!(note36_core::images::lire(&d.0, &reference).unwrap(), capture);
    assert!(s.onglets.position(&id).is_none(), "puis l'onglet se ferme");
}

/// Coffre refermé juste après Ctrl+V : l'onglet garde l'image, écrite au déverrouillage.
#[test]
fn coffre_referme_pendant_un_collage_l_image_est_gardee() {
    let (_d, m, mut s, id, ctx) = note_ouverte("coffre-aussitot");
    let t = Trousseau::nouveau();
    Operations::new(&m, &t)
        .proteger(&id, MOT_DE_PASSE, false)
        .unwrap();
    s.rafraichir(&m);
    assert!(s.deverrouiller(&m, &id, Zeroizing::new(MOT_DE_PASSE.to_owned())));
    attendre(&mut s, &m);
    image(&ctx, &mut s, &m, vec![]);
    s.onglets
        .actif_mut()
        .unwrap()
        .contenu
        .redaction
        .demander_collage_image();
    simuler_presse_papiers(Some(PressePapiers::Image(Ok(png(60, 40)))));
    image(&ctx, &mut s, &m, vec![]);
    s.verrouiller(None);
    attendre(&mut s, &m);
    assert_eq!(images_de_l_onglet(&s).len(), 1, "image gardée dans l'onglet");
    assert!(s.en_attente(), "la fenêtre ne se ferme pas sans prévenir");
    assert!(s.deverrouiller(&m, &id, Zeroizing::new(MOT_DE_PASSE.to_owned())));
    attendre(&mut s, &m);
    s.tout_enregistrer();
    attendre(&mut s, &m);
    assert_eq!(
        item(&m, &id).image_ids.len(),
        1,
        "écrite une fois le coffre rouvert"
    );
}

/// Image refusée dès sa préparation (illisible, trop grande) et onglet fermé aussitôt : l'onglet
/// reste, avec son message.
#[test]
fn onglet_ferme_pendant_une_image_refusee_montre_le_refus() {
    let (_d, m, mut s, id, ctx) = note_ouverte("refusee-aussitot");
    simuler_presse_papiers(Some(PressePapiers::Image(Ok(b"pas une image".to_vec()))));
    // Préparée hors du fil de l'interface : le refus n'est pas encore lu quand l'onglet se ferme.
    s.onglets.actif_mut().unwrap().contenu.images.coller(&ctx);
    s.fermer(0);
    attendre(&mut s, &m);
    assert!(s.onglets.position(&id).is_some(), "fermé sans rien dire");
    let textes: String = textes_peints(&image(&ctx, &mut s, &m, vec![]))
        .into_iter()
        .map(|(t, _)| t)
        .collect();
    assert!(textes.contains("Image\u{a0}: "), "{textes}");
    // Le message vu, l'onglet se ferme normalement.
    s.fermer(0);
    attendre(&mut s, &m);
    assert!(s.onglets.position(&id).is_none());
}

/// Coffre refermé pendant qu'une image se prépare, puis image refusée (ou « Enregistrer sous »
/// abandonné) : rien n'est à écrire, la note se referme et son texte quitte la mémoire.
#[test]
fn coffre_referme_puis_image_refusee_la_note_se_referme() {
    let (_d, m, mut s, id, ctx) = note_ouverte("coffre-refus");
    Operations::new(&m, &Trousseau::nouveau())
        .proteger(&id, MOT_DE_PASSE, false)
        .unwrap();
    s.rafraichir(&m);
    assert!(s.deverrouiller(&m, &id, Zeroizing::new(MOT_DE_PASSE.to_owned())));
    attendre(&mut s, &m);
    image(&ctx, &mut s, &m, vec![]);
    simuler_presse_papiers(Some(PressePapiers::Image(Ok(b"pas une image".to_vec()))));
    s.onglets.actif_mut().unwrap().contenu.images.coller(&ctx);
    s.verrouiller(None);
    // Le coffre se referme alors que l'image est encore en préparation.
    assert!(s.attendre_ecritures(&m, Duration::from_secs(10)));
    assert!(!s.coffre_ouvert());
    assert!(
        !s.onglets.actif().unwrap().contenu.verrouille,
        "l'image pouvait encore aboutir"
    );
    attendre(&mut s, &m);
    let contenu = &s.onglets.actif().unwrap().contenu;
    let lignes = contenu.redaction.edition.doc.nb_lignes();
    assert!(contenu.verrouille, "texte encore en mémoire : {lignes} lignes");
    assert_eq!(
        s.infos_barre_etat(Instant::now()).etat,
        Some(crate::barre_etat::EtatNote::Verrouillee)
    );
}

/// Image collée, encore en cours d'écriture quand la note est réunie à son double du téléphone.
#[test]
fn image_en_cours_d_ecriture_pendant_la_reunion() {
    let (_d, m) = magasin("reunion");
    let t = Trousseau::nouveau();
    let ops = Operations::new(&m, &t);
    let id = ops.creer_note_rapide("Courses\npain").unwrap();
    let mut s = lancer(&m);
    s.ouvrir_note(&m, &id);
    let ctx = Context::default();
    image(&ctx, &mut s, &m, vec![]);
    simuler_presse_papiers(Some(PressePapiers::Image(Ok(png(20, 10)))));
    let debut = Instant::now();
    image(&ctx, &mut s, &m, vec![ctrl_v_relache()]);
    // Jusqu'à l'envoi de l'écriture de l'image au fil.
    while s.ecrivain.en_vol() == 0 {
        assert!(debut.elapsed() < Duration::from_secs(20));
        std::thread::sleep(Duration::from_millis(5));
        s.envoyer_images();
    }
    // Pendant ce temps, la note est réunie à son double.
    let ici = item(&m, &id);
    let reunion = note36_core::doublons::Reunion {
        ici: id.clone(),
        empreinte: note36_core::empreinte::empreinte(&ici),
        la_bas: Item {
            id: "tel".into(),
            ..ici
        },
    };
    assert_eq!(ops.reunir(&[reunion]).unwrap(), [id]);
    s.rafraichir(&m);
    assert_eq!(s.onglets.actif().unwrap().id, "tel");
    attendre(&mut s, &m);
    let c = &s.onglets.actif().unwrap().contenu;
    let blocs = c.redaction.edition.doc.vers_blocs();
    assert!(blocs.iter().any(|b| b.image.is_some()));
    assert!(!c.images.en_attente());
}
