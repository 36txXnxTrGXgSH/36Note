//! FR-126 : images de la vue complète redimensionnées et déplacées à la souris (et au clavier).
//! Images inventées, sans fichier : la place se calcule d'après `ImageRef.width` / `height`.

use super::*;
use note36_core::modele::ImageRef;

const PRIMAIRE: egui::PointerButton = egui::PointerButton::Primary;

/// Image de 200 × 100 avec une taille de téléphone et une ancienne taille déjà posées.
fn image(id: &str) -> Block {
    Block {
        id: format!("bloc-{id}"),
        genre: BlockType::Image,
        image: Some(ImageRef {
            width: 200,
            height: 100,
            scale: 0.35,
            largeur_telephone: 0.15,
            ..ImageRef::nouvelle(id, "clé")
        }),
        ..Block::default()
    }
}

/// « avant », image, « après », « fin ».
fn page_d_essai() -> EditeurPage {
    page(
        "Photos",
        vec![
            texte("avant", BlockType::Text),
            image("a"),
            texte("après", BlockType::Text),
            texte("fin", BlockType::Text),
        ],
    )
}

fn bouton(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button: PRIMAIRE,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

fn avec(key: Key, modifiers: Modifiers) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }
}

fn ctrl_maj() -> Modifiers {
    Modifiers {
        ctrl: true,
        command: true,
        shift: true,
        ..Modifiers::NONE
    }
}

/// Rectangle de l'image du bloc `bloc` à la dernière image.
fn rect_de(p: &EditeurPage, bloc: &str) -> Rect {
    let Some(n) = p.redaction.ligne_du_bloc_image(bloc) else {
        panic!("image {bloc} absente")
    };
    match p.redaction.rects_images.get(&n) {
        Some(&r) => r,
        None => panic!("image {bloc} non peinte"),
    }
}

/// Laisse passer le délai d'un triple clic (egui avance d'1/60 s par image sans heure).
fn attendre(ctx: &Context, p: &mut EditeurPage) {
    for _ in 0..50 {
        evenements(ctx, p, vec![]);
    }
}

/// Clic simple (appui puis relâchement) en `pos`, puis le délai d'un double-clic.
fn cliquer(ctx: &Context, p: &mut EditeurPage, pos: Pos2) {
    evenements(ctx, p, vec![Event::PointerMoved(pos), bouton(pos, true)]);
    evenements(ctx, p, vec![bouton(pos, false)]);
    attendre(ctx, p);
}

fn ids(p: &EditeurPage) -> Vec<String> {
    p.blocs().iter().map(|b| b.id.clone()).collect()
}

fn ouverte(ctx: &Context) -> EditeurPage {
    let mut p = page_d_essai();
    evenements(ctx, &mut p, vec![]);
    evenements(ctx, &mut p, vec![]);
    p
}

fn plus_tard() -> Instant {
    Instant::now() + Duration::from_secs(10)
}

#[test]
fn un_clic_choisit_l_image_et_un_clic_ailleurs_la_quitte() {
    let ctx = Context::default();
    let mut p = ouverte(&ctx);
    let rect = rect_de(&p, "bloc-a");
    assert_eq!(rect.size(), vec2(200.0, 100.0));
    assert!(!p.redaction.image_choisie(1));
    cliquer(&ctx, &mut p, rect.center());
    assert!(p.redaction.image_choisie(1));
    // La ligne de l'image est sélectionnée : Ctrl+C la copierait comme image.
    assert_eq!(
        p.redaction.edition.selection(),
        Some((Position::new(1, 0), Position::new(2, 0)))
    );
    assert!(p.redaction.edition.copie().image_seule().is_some());
    assert!(!p.modifiee(), "choisir n'écrit rien");
    // Un clic dans le texte : l'image n'est plus choisie.
    cliquer(&ctx, &mut p, pos2(rect.min.x + 3.0, rect.max.y + 14.0));
    assert!(!p.redaction.image_choisie(1));
    assert_eq!(p.redaction.edition.selection(), None);
}

#[test]
fn poignee_apercu_en_direct_et_une_seule_ecriture() {
    let ctx = Context::default();
    let mut p = ouverte(&ctx);
    let rect = rect_de(&p, "bloc-a");
    cliquer(&ctx, &mut p, rect.center());
    let generation = p.redaction.edition.generation;
    // Coin bas droit tiré de (40, 20) : sur la diagonale d'une image 2:1, +40 de large.
    let coin = rect.right_bottom();
    evenements(&ctx, &mut p, vec![Event::PointerMoved(coin), bouton(coin, true)]);
    evenements(&ctx, &mut p, vec![Event::PointerMoved(coin + vec2(20.0, 10.0))]);
    evenements(&ctx, &mut p, vec![Event::PointerMoved(coin + vec2(40.0, 20.0))]);
    evenements(&ctx, &mut p, vec![]);
    // Aperçu : l'image est déjà plus grande, rien n'est changé ni écrit.
    let apercu = rect_de(&p, "bloc-a");
    assert_eq!(apercu.size(), vec2(240.0, 120.0));
    assert_eq!(images_de(&p.blocs())[0].largeur_pc, 0);
    assert_eq!(p.redaction.edition.generation, generation);
    assert!(p.a_ecrire(plus_tard(), false).is_none());
    // Relâchement : une seule étape, une seule écriture.
    evenements(&ctx, &mut p, vec![bouton(coin + vec2(40.0, 20.0), false)]);
    let apres = images_de(&p.blocs()).remove(0);
    assert_eq!(apres.largeur_pc, 240);
    assert_eq!(
        (apres.scale, apres.largeur_telephone),
        (0.35, 0.15),
        "jamais touchés"
    );
    assert_eq!(p.redaction.edition.generation, generation + 1);
    assert!(p.redaction.image_choisie(1), "toujours choisie");
    assert!(p.a_ecrire(plus_tard(), false).is_some());
    // Ctrl+Z : la taille d'avant, d'un coup.
    assert!(p.redaction.edition.annuler());
    assert_eq!(images_de(&p.blocs())[0].largeur_pc, 0);
    assert!(!p.redaction.edition.peut_annuler());
}

/// Une image ajoutée ailleurs pendant qu'on tire une poignée : c'est toujours l'image tirée qui
/// change de taille, et l'image choisie le reste.
#[test]
fn poignee_tiree_pendant_un_changement_fait_ailleurs() {
    let ctx = Context::default();
    let mut p = ouverte(&ctx);
    let rect = rect_de(&p, "bloc-a");
    cliquer(&ctx, &mut p, rect.center());
    let coin = rect.right_bottom();
    evenements(&ctx, &mut p, vec![Event::PointerMoved(coin), bouton(coin, true)]);
    evenements(&ctx, &mut p, vec![Event::PointerMoved(coin + vec2(40.0, 20.0))]);
    assert!(p.redaction.geste_image_en_cours());
    let mut blocs = p.blocs();
    blocs.insert(0, image("b"));
    let ailleurs = Item {
        title: "Photos".into(),
        blocks: blocs,
        updated_at: 5,
        ..Item::default()
    };
    p.changement_externe(&ailleurs, &Trousseau::nouveau());
    evenements(&ctx, &mut p, vec![]);
    evenements(&ctx, &mut p, vec![bouton(coin + vec2(40.0, 20.0), false)]);
    let largeurs: Vec<(String, i32)> = images_de(&p.blocs())
        .into_iter()
        .map(|i| (i.id, i.largeur_pc))
        .collect();
    assert_eq!(largeurs[0], ("b".into(), 0), "l'image arrivée n'est pas touchée");
    assert_eq!(largeurs[1].0, "a");
    assert_ne!(largeurs[1].1, 0, "l'image tirée a sa nouvelle taille");
    assert!(p.redaction.image_choisie(2));
}

#[test]
fn bornes_cote_gauche_et_echap() {
    let ctx = Context::default();
    let mut p = ouverte(&ctx);
    let rect = rect_de(&p, "bloc-a");
    cliquer(&ctx, &mut p, rect.center());
    // Côté gauche tiré loin vers la droite : 48 points au moins.
    let cote = rect.left_center();
    evenements(&ctx, &mut p, vec![Event::PointerMoved(cote), bouton(cote, true)]);
    evenements(&ctx, &mut p, vec![Event::PointerMoved(cote + vec2(20.0, 0.0))]);
    evenements(&ctx, &mut p, vec![Event::PointerMoved(cote + vec2(500.0, 0.0))]);
    evenements(&ctx, &mut p, vec![bouton(cote + vec2(500.0, 0.0), false)]);
    assert_eq!(images_de(&p.blocs())[0].largeur_pc, 48);
    // Côté droit tiré loin vers la droite : au plus 4 × la taille d'origine (800 pour 200), même
    // plus large que le texte de la page (FR-138).
    evenements(&ctx, &mut p, vec![]);
    let rect = rect_de(&p, "bloc-a");
    let page = p.redaction.gestes_image.largeur_max;
    assert!(page > 300.0 && page < 800.0, "{page}");
    let max = 800.0_f32;
    let cote = rect.right_center();
    evenements(&ctx, &mut p, vec![Event::PointerMoved(cote), bouton(cote, true)]);
    evenements(&ctx, &mut p, vec![Event::PointerMoved(cote + vec2(20.0, 0.0))]);
    evenements(&ctx, &mut p, vec![Event::PointerMoved(cote + vec2(3000.0, 0.0))]);
    evenements(&ctx, &mut p, vec![bouton(cote + vec2(3000.0, 0.0), false)]);
    assert_eq!(images_de(&p.blocs())[0].largeur_pc, max.round() as i32);
    // Plus large que la page : montrée telle quelle, la page défile de côté.
    evenements(&ctx, &mut p, vec![]);
    assert_eq!(rect_de(&p, "bloc-a").width(), max);
    assert!(
        p.redaction.largeur_images > page,
        "{}",
        p.redaction.largeur_images
    );
    // Échap pendant le glisser : rien n'est écrit.
    evenements(&ctx, &mut p, vec![]);
    let generation = p.redaction.edition.generation;
    let rect = rect_de(&p, "bloc-a");
    let coin = rect.right_bottom();
    evenements(&ctx, &mut p, vec![Event::PointerMoved(coin), bouton(coin, true)]);
    evenements(&ctx, &mut p, vec![Event::PointerMoved(coin + vec2(-60.0, -30.0))]);
    evenements(&ctx, &mut p, vec![Event::PointerMoved(coin + vec2(-80.0, -40.0))]);
    assert!(p.redaction.geste_image_en_cours());
    evenements(&ctx, &mut p, vec![touche(Key::Escape)]);
    evenements(&ctx, &mut p, vec![bouton(coin + vec2(-80.0, -40.0), false)]);
    assert!(!p.redaction.geste_image_en_cours());
    assert_eq!(images_de(&p.blocs())[0].largeur_pc, max.round() as i32);
    assert_eq!(p.redaction.edition.generation, generation);
}

#[test]
fn double_clic_sur_une_poignee_et_clavier() {
    let ctx = Context::default();
    let mut p = ouverte(&ctx);
    let rect = rect_de(&p, "bloc-a");
    cliquer(&ctx, &mut p, rect.center());
    // Double-clic : automatique → taille d'origine (200), puis → automatique.
    let coin = rect.left_top();
    for _ in 0..2 {
        evenements(&ctx, &mut p, vec![Event::PointerMoved(coin), bouton(coin, true)]);
        evenements(&ctx, &mut p, vec![bouton(coin, false)]);
    }
    assert_eq!(images_de(&p.blocs())[0].largeur_pc, 200);
    attendre(&ctx, &mut p);
    for _ in 0..2 {
        evenements(&ctx, &mut p, vec![Event::PointerMoved(coin), bouton(coin, true)]);
        evenements(&ctx, &mut p, vec![bouton(coin, false)]);
    }
    assert_eq!(images_de(&p.blocs())[0].largeur_pc, 0);
    // Clavier : Ctrl+Maj+→ agrandit de 10 %, Ctrl+Maj+← réduit ; une étape chacune.
    evenements(&ctx, &mut p, vec![]);
    assert!(p.redaction.image_choisie(1));
    evenements(&ctx, &mut p, vec![avec(Key::ArrowRight, ctrl_maj())]);
    assert_eq!(images_de(&p.blocs())[0].largeur_pc, 220);
    evenements(&ctx, &mut p, vec![]);
    evenements(&ctx, &mut p, vec![avec(Key::ArrowLeft, ctrl_maj())]);
    assert_eq!(images_de(&p.blocs())[0].largeur_pc, 200);
    assert!(p.redaction.edition.annuler());
    assert_eq!(images_de(&p.blocs())[0].largeur_pc, 220);
    // Alt+↓ : l'image passe après « après » ; Alt+↑ la remonte.
    evenements(&ctx, &mut p, vec![]);
    let rect = rect_de(&p, "bloc-a");
    cliquer(&ctx, &mut p, rect.center());
    let alt = Modifiers {
        alt: true,
        ..Modifiers::NONE
    };
    evenements(&ctx, &mut p, vec![avec(Key::ArrowDown, alt)]);
    assert_eq!(textes_de(&p.blocs()), ["avant", "après", "", "fin"]);
    assert!(p.redaction.image_choisie(2), "elle reste choisie");
    evenements(&ctx, &mut p, vec![avec(Key::ArrowUp, alt)]);
    evenements(&ctx, &mut p, vec![avec(Key::ArrowUp, alt)]);
    assert_eq!(textes_de(&p.blocs()), ["", "avant", "après", "fin"]);
    assert_eq!(images_de(&p.blocs())[0].largeur_telephone, 0.15);
}

/// Glisse l'image du bloc `bloc` de son centre jusqu'à `vers` (sans relâcher).
fn glisser_vers(ctx: &Context, p: &mut EditeurPage, bloc: &str, vers: Pos2) -> Pos2 {
    let depart = rect_de(p, bloc).center();
    evenements(ctx, p, vec![Event::PointerMoved(depart), bouton(depart, true)]);
    evenements(ctx, p, vec![Event::PointerMoved(depart + vec2(0.0, 12.0))]);
    assert!(p.redaction.geste_image_en_cours(), "glisser commencé");
    evenements(ctx, p, vec![Event::PointerMoved(vers)]);
    evenements(ctx, p, vec![]);
    vers
}

#[test]
fn glisser_deplace_l_image_entre_les_blocs_en_une_ecriture() {
    let ctx = Context::default();
    let mut p = ouverte(&ctx);
    let origine = ids(&p);
    let generation = p.redaction.edition.generation;
    let rect = rect_de(&p, "bloc-a");
    // Tout en bas : l'image passe en fin ; le texte remonte en direct.
    let vers = glisser_vers(&ctx, &mut p, "bloc-a", pos2(rect.center().x, 600.0));
    assert_eq!(textes_de(&p.blocs()), ["avant", "après", "fin", ""]);
    assert_eq!(p.redaction.edition.doc.blocs()[3].id, "bloc-a");
    // Pendant le glisser : ni étape d'annulation ni écriture, même après 400 ms de calme.
    assert!(!p.redaction.edition.peut_annuler());
    p.suivre_modifications(Instant::now());
    assert!(p.a_ecrire(plus_tard(), false).is_none());
    // Relâchement : une étape, une écriture ; l'image reste choisie à sa nouvelle place.
    evenements(&ctx, &mut p, vec![bouton(vers, false)]);
    assert!(!p.redaction.geste_image_en_cours());
    assert_eq!(textes_de(&p.blocs()), ["avant", "après", "fin", ""]);
    assert!(p.redaction.image_choisie(3));
    assert!(p.a_ecrire(plus_tard(), false).is_some());
    assert_ne!(p.redaction.edition.generation, generation);
    // Le bloc est intact (image, tailles).
    assert_eq!(p.blocs()[3], image("a"));
    // Ctrl+Z : tout revient d'un coup.
    assert!(p.redaction.edition.annuler());
    assert_eq!(ids(&p), origine);
    assert!(!p.redaction.edition.peut_annuler());
}

#[test]
fn glisser_en_tete_puis_echap_remet_tout() {
    let ctx = Context::default();
    let mut p = ouverte(&ctx);
    let origine = p.blocs();
    let generation = p.redaction.edition.generation;
    let rect = rect_de(&p, "bloc-a");
    // Au-dessus de la moitié de « avant » : en tête.
    let haut_avant = rect.min.y - 20.0;
    glisser_vers(&ctx, &mut p, "bloc-a", pos2(rect.center().x, haut_avant));
    assert_eq!(textes_de(&p.blocs()), ["", "avant", "après", "fin"]);
    // Échap : le document d'avant, sa génération ; rien à écrire.
    evenements(&ctx, &mut p, vec![touche(Key::Escape)]);
    assert!(!p.redaction.geste_image_en_cours());
    assert_eq!(p.blocs(), origine);
    assert_eq!(p.redaction.edition.generation, generation);
    assert!(!p.modifiee());
    // Le relâchement qui suit ne change rien.
    evenements(
        &ctx,
        &mut p,
        vec![bouton(pos2(rect.center().x, haut_avant), false)],
    );
    evenements(&ctx, &mut p, vec![]);
    assert_eq!(p.blocs(), origine);
    assert!(p.a_ecrire(plus_tard(), false).is_none());
    assert!(!p.redaction.edition.peut_annuler());
}

#[test]
fn glisser_au_milieu_d_un_paragraphe_et_revenir_a_sa_place() {
    let ctx = Context::default();
    let mut p = page(
        "Paragraphe",
        vec![image("a"), texte("une\ndeux\ntrois", BlockType::Text)],
    );
    evenements(&ctx, &mut p, vec![]);
    evenements(&ctx, &mut p, vec![]);
    let origine = p.blocs();
    let rect = rect_de(&p, "bloc-a");
    // La ligne « une », sous l'image : sous sa moitié → entre « une » et « deux ».
    let x = rect.center().x;
    let (h_image, h_une) = (p.redaction.hauteurs[0], p.redaction.hauteurs[1]);
    let sous_une = rect.min.y + h_image + 0.8 * h_une;
    let vers = glisser_vers(&ctx, &mut p, "bloc-a", pos2(x, sous_une));
    assert_eq!(textes_de(&p.blocs()), ["une", "", "deux\ntrois"]);
    // Retour tout en haut : à sa place, le paragraphe n'est plus coupé.
    evenements(
        &ctx,
        &mut p,
        vec![Event::PointerMoved(pos2(x, rect.min.y - 30.0))],
    );
    evenements(&ctx, &mut p, vec![]);
    assert_eq!(p.blocs(), origine);
    evenements(&ctx, &mut p, vec![bouton(vers, false)]);
    assert!(!p.modifiee(), "revenue à sa place : rien à écrire");
    assert!(!p.redaction.edition.peut_annuler());
}

#[test]
fn la_selection_de_texte_a_la_souris_traverse_toujours_l_image() {
    let ctx = Context::default();
    let mut p = ouverte(&ctx);
    let rect = rect_de(&p, "bloc-a");
    // Du début de « avant » jusque dans « fin », en passant sur l'image.
    let debut = pos2(rect.min.x + 1.0, rect.min.y - 12.0);
    let fin = pos2(rect.min.x + 60.0, rect.max.y + 40.0);
    evenements(
        &ctx,
        &mut p,
        vec![Event::PointerMoved(debut), bouton(debut, true)],
    );
    evenements(&ctx, &mut p, vec![Event::PointerMoved(rect.center())]);
    evenements(&ctx, &mut p, vec![Event::PointerMoved(fin)]);
    evenements(&ctx, &mut p, vec![bouton(fin, false)]);
    assert!(!p.redaction.geste_image_en_cours());
    let Some((a, b)) = p.redaction.edition.selection() else {
        panic!("sélection de texte")
    };
    assert_eq!(a, Position::new(0, 0));
    assert!(b.ligne >= 2, "{b:?}");
    assert_eq!(ids(&p)[1], "bloc-a", "l'image n'a pas bougé");
}

/// Aller-retour avec un vecteur au format d'Android : `scale` et `largeurTelephone` (des `Float`
/// Kotlin, écrits « 0.35 » et « 0.15 ») restent octet pour octet ; une image non touchée est
/// réécrite à l'identique et l'empreinte de synchronisation (FR-072) d'une note dont le geste a
/// été abandonné ne change pas.
#[test]
fn vecteur_android_scale_et_largeur_telephone_conserves() {
    let vecteur = r#"[
        {"id":"p1","type":"TEXT","text":"avant","spans":[]},
        {"id":"i1","type":"IMAGE","text":"","spans":[],"image":{"id":"img-1","key":"a2V5","mime":"image/png","width":1600,"height":1200,"scale":0.35,"version":2,"largeurTelephone":0.15,"largeurPc":0},"alignement":"CENTRE"},
        {"id":"i2","type":"IMAGE","text":"","spans":[],"image":{"id":"img-2","key":"a2V6","mime":"image/jpeg","width":800,"height":600,"scale":1.0,"version":0,"largeurTelephone":0.6,"largeurPc":250},"alignement":null},
        {"id":"p2","type":"TEXT","text":"après","spans":[]}
    ]"#;
    let blocs: Vec<Block> = serde_json::from_str(vecteur).unwrap();
    let json_de = |b: &Block| serde_json::to_string(b).unwrap();
    let avant_i2 = json_de(&blocs[2]);
    let item = |blocs: Vec<Block>| Item {
        id: "n".into(),
        title: "Vecteur".into(),
        blocks: blocs,
        created_at: 1_797_494_400_000,
        updated_at: 1_797_685_500_000,
        ..Item::default()
    };
    let empreinte_avant = note36_core::empreinte::empreinte(&item(blocs.clone()));
    let ctx = Context::default();
    let mut p = page("Vecteur", blocs.clone());
    evenements(&ctx, &mut p, vec![]);
    evenements(&ctx, &mut p, vec![]);
    // Un glisser abandonné : rien ne change, empreinte comprise.
    let rect = rect_de(&p, "i1");
    let vers = glisser_vers(&ctx, &mut p, "i1", pos2(rect.center().x, 650.0));
    evenements(&ctx, &mut p, vec![touche(Key::Escape)]);
    evenements(&ctx, &mut p, vec![bouton(vers, false)]);
    assert_eq!(p.blocs(), blocs);
    assert_eq!(
        note36_core::empreinte::empreinte(&item(p.blocs())),
        empreinte_avant
    );
    // La première image réduite (Ctrl+Maj+←) : seule `largeurPc` change.
    evenements(&ctx, &mut p, vec![]);
    let rect = rect_de(&p, "i1");
    cliquer(&ctx, &mut p, rect.center());
    evenements(&ctx, &mut p, vec![avec(Key::ArrowLeft, ctrl_maj())]);
    let apres = p.blocs();
    let i1 = json_de(&apres[1]);
    let attendue = (rect.width() / 1.1).round() as i32;
    assert!(i1.contains(r#""scale":0.35,"#), "{i1}");
    assert!(i1.contains(r#""largeurTelephone":0.15,"#), "{i1}");
    assert!(i1.contains(&format!(r#""largeurPc":{attendue}"#)), "{i1}");
    assert!(
        i1.contains(r#""version":2,"#) && i1.contains(r#""alignement":"CENTRE""#),
        "{i1}"
    );
    // La seconde, non touchée : identique.
    assert_eq!(json_de(&apres[2]), avant_i2);
    assert_eq!(apres[0], blocs[0]);
    assert_eq!(apres[3], blocs[3]);
}

/// Revue : la fenêtre perd le focus pendant un glisser (Alt+Tab, bouton gardé enfoncé : son
/// relâchement ira à une autre fenêtre) → tout est remis comme par Échap, rien à écrire ; de même
/// pendant un redimensionnement.
#[test]
fn perte_du_focus_pendant_un_glisser_annule() {
    let ctx = Context::default();
    let mut p = ouverte(&ctx);
    let origine = p.blocs();
    let generation = p.redaction.edition.generation;
    let x = rect_de(&p, "bloc-a").center().x;
    glisser_vers(&ctx, &mut p, "bloc-a", pos2(x, 600.0));
    assert_ne!(p.blocs(), origine, "aperçu montré");
    evenements(&ctx, &mut p, vec![Event::WindowFocused(false)]);
    assert!(!p.redaction.geste_image_en_cours());
    assert_eq!(p.blocs(), origine);
    assert_eq!(p.redaction.edition.generation, generation);
    assert!(!p.modifiee());
    // Retour dans la fenêtre, le pointeur bouge encore « enfoncé » : rien ne repart.
    evenements(
        &ctx,
        &mut p,
        vec![Event::WindowFocused(true), Event::PointerMoved(pos2(x, 650.0))],
    );
    evenements(&ctx, &mut p, vec![bouton(pos2(x, 650.0), false)]);
    evenements(&ctx, &mut p, vec![]);
    assert_eq!(p.blocs(), origine);
    assert!(p.a_ecrire(plus_tard(), false).is_none());
    // Redimensionnement : la largeur n'est pas écrite.
    attendre(&ctx, &mut p);
    let rect = rect_de(&p, "bloc-a");
    cliquer(&ctx, &mut p, rect.center());
    let coin = rect.right_bottom();
    evenements(&ctx, &mut p, vec![Event::PointerMoved(coin), bouton(coin, true)]);
    evenements(&ctx, &mut p, vec![Event::PointerMoved(coin + vec2(20.0, 10.0))]);
    evenements(&ctx, &mut p, vec![Event::PointerMoved(coin + vec2(40.0, 20.0))]);
    assert!(p.redaction.geste_image_en_cours());
    evenements(&ctx, &mut p, vec![Event::WindowFocused(false)]);
    assert!(!p.redaction.geste_image_en_cours());
    evenements(&ctx, &mut p, vec![bouton(coin + vec2(40.0, 20.0), false)]);
    assert_eq!(images_de(&p.blocs())[0].largeur_pc, 0);
    assert_eq!(p.redaction.edition.generation, generation);
}

/// Revue : une image lâchée hors de la fenêtre ne tombe nulle part — le déplacement est annulé.
#[test]
fn lacher_hors_de_la_fenetre_annule_le_deplacement() {
    let ctx = Context::default();
    let mut p = ouverte(&ctx);
    let origine = p.blocs();
    let generation = p.redaction.edition.generation;
    let x = rect_de(&p, "bloc-a").center().x;
    glisser_vers(&ctx, &mut p, "bloc-a", pos2(x, 600.0));
    // La fenêtre d'essai fait 1000 × 700 : relâché en dessous.
    evenements(&ctx, &mut p, vec![Event::PointerMoved(pos2(x, 900.0))]);
    evenements(&ctx, &mut p, vec![bouton(pos2(x, 900.0), false)]);
    evenements(&ctx, &mut p, vec![]);
    assert!(!p.redaction.geste_image_en_cours());
    assert_eq!(p.blocs(), origine);
    assert_eq!(p.redaction.edition.generation, generation);
    assert!(p.a_ecrire(plus_tard(), false).is_none());
}

/// Revue : pendant un glisser, la frappe, le collage et la coupe attendent (ils changeaient
/// l'aperçu et faisaient garder le déplacement sans relâchement).
#[test]
fn frappe_et_collage_attendent_la_fin_du_glisser() {
    let ctx = Context::default();
    let mut p = ouverte(&ctx);
    let origine = ids(&p);
    let x = rect_de(&p, "bloc-a").center().x;
    let vers = glisser_vers(&ctx, &mut p, "bloc-a", pos2(x, 600.0));
    evenements(
        &ctx,
        &mut p,
        vec![Event::Text("x".into()), Event::Paste("collé".into()), Event::Cut],
    );
    evenements(&ctx, &mut p, vec![]);
    assert!(p.redaction.geste_image_en_cours());
    assert_eq!(textes_de(&p.blocs()), ["avant", "après", "fin", ""]);
    evenements(&ctx, &mut p, vec![touche(Key::Escape)]);
    evenements(&ctx, &mut p, vec![bouton(vers, false)]);
    assert_eq!(ids(&p), origine);
    assert_eq!(textes_de(&p.blocs()), ["avant", "", "après", "fin"]);
    assert!(!p.modifiee());
}

/// Revue : une image posée au milieu d'un paragraphe le coupe ; Ctrl+Z le recolle tel qu'il
/// était (même bloc, même identifiant), à la souris comme au clavier (Alt+↑).
#[test]
fn paragraphe_coupe_puis_annule_est_recolle() {
    let ctx = Context::default();
    let mut p = page(
        "Paragraphe",
        vec![texte("une\ndeux\ntrois", BlockType::Text), image("a")],
    );
    evenements(&ctx, &mut p, vec![]);
    evenements(&ctx, &mut p, vec![]);
    let origine = p.blocs();
    // À la souris : au-dessus de la moitié de « deux » → entre « une » et « deux ».
    let rect = rect_de(&p, "bloc-a");
    let (h_une, h_deux) = (p.redaction.hauteurs[0], p.redaction.hauteurs[1]);
    let haut_trois = rect.min.y - p.redaction.hauteurs[2];
    let vers = pos2(rect.center().x, haut_trois - h_deux + 0.2 * h_deux);
    assert!(h_une > 0.0);
    glisser_vers(&ctx, &mut p, "bloc-a", vers);
    evenements(&ctx, &mut p, vec![bouton(vers, false)]);
    assert_eq!(textes_de(&p.blocs()), ["une", "", "deux\ntrois"]);
    assert!(p.redaction.edition.annuler());
    assert_eq!(p.blocs(), origine);
    // Au clavier : Alt+↑ la pose entre « deux » et « trois ».
    attendre(&ctx, &mut p);
    evenements(&ctx, &mut p, vec![]);
    let rect = rect_de(&p, "bloc-a");
    cliquer(&ctx, &mut p, rect.center());
    let alt = Modifiers {
        alt: true,
        ..Modifiers::NONE
    };
    evenements(&ctx, &mut p, vec![avec(Key::ArrowUp, alt)]);
    assert_eq!(textes_de(&p.blocs()), ["une\ndeux", "", "trois"]);
    assert!(p.redaction.edition.annuler());
    assert_eq!(p.blocs(), origine);
}
