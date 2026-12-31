//! FR-118 : titre modifiable de la page, page supprimée ailleurs (D-046), fermeture qui attend
//! les images (revue 3), page protégée reverrouillée avec du texte non écrit (D-048).

use std::sync::Arc;
use std::time::{Duration, Instant};

use egui::epaint::{ClippedShape, Shape};
use note36_core::corbeille::Origine;
use note36_core::magasin::{Emplacement, Magasin};
use note36_core::modele::{Block, Item};
use note36_core::operations::Operations;
use note36_core::trousseau::Trousseau;

use super::*;
use crate::fermeture::{self, Decision};
use crate::mode::Mode;
use crate::redaction::ChoixSuppression;
use crate::theme::Prereglage;

const MOT_DE_PASSE: &str = "mot-de-passe-invente";

struct Dossier(std::path::PathBuf);

impl Drop for Dossier {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn magasin(nom: &str) -> (Dossier, Arc<Magasin>) {
    let chemin = std::env::temp_dir().join(format!("36note-test-vue-fr118-{nom}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&chemin);
    std::fs::create_dir_all(&chemin).unwrap();
    let (m, _) = Magasin::ouvrir(Emplacement::dans(&chemin)).unwrap();
    (Dossier(chemin), Arc::new(m))
}

fn blocs(texte: &str) -> Vec<Block> {
    vec![Block {
        text: texte.to_owned(),
        ..Block::default()
    }]
}

fn items(m: &Magasin) -> Vec<Item> {
    m.lire().unwrap().to_vec()
}

fn item(m: &Magasin, id: &str) -> Item {
    items(m).into_iter().find(|i| i.id == id).unwrap()
}

/// Portefeuille « Perso », section « Idées », pages « Recette » (« Bonjour ») et « Autre » ;
/// rend (section, page A, page B).
fn deux_pages(m: &Magasin, t: &Trousseau) -> (String, String, String) {
    let ops = Operations::new(m, t);
    let p = ops.creer_dossier(None, "Perso", 2).unwrap();
    let s = ops.creer_dossier(Some(&p), "Idées", 3).unwrap();
    let a = ops.creer_note(Some(&s), "Recette", 0, blocs("Bonjour")).unwrap();
    ops.definir_position(&a, 0).unwrap();
    let b = ops
        .creer_note(Some(&s), "Autre", 0, blocs("Autre texte"))
        .unwrap();
    ops.definir_position(&b, 1).unwrap();
    (s, a, b)
}

fn vue(m: &Arc<Magasin>, t: &Arc<Trousseau>) -> VueComplete {
    VueComplete::ouvrir(m, Arc::clone(t), || {})
}

fn ouvrir_page(v: &mut VueComplete, id: &str) {
    let section = v.item(id).and_then(|i| i.parent_id.clone()).unwrap();
    let portefeuille = v.item(&section).and_then(|i| i.parent_id.clone()).unwrap();
    v.appliquer(Action::ChoisirPortefeuille(portefeuille));
    v.appliquer(Action::ChoisirPage(id.to_owned()));
    v.suivre_editeur(Instant::now());
}

fn taper(v: &mut VueComplete, texte: &str) {
    let ed = v.editeur.as_mut().expect("éditeur ouvert");
    let edition = &mut ed.redaction_mut().edition;
    edition.fin(false, true);
    edition.inserer(texte);
    ed.suivre_modifications(Instant::now());
}

fn texte(t: &Trousseau, item: &Item) -> String {
    t.blocs_de(item)
        .expect("contenu lisible")
        .iter()
        .map(|b| b.text.as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

/// Tous les textes peints par une image de la vue.
fn textes_peints(v: &mut VueComplete, ctx: &egui::Context) -> String {
    let theme = Prereglage::Sombre.theme(Mode::Complete);
    let entree = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1400.0, 900.0),
        )),
        ..Default::default()
    };
    let sortie = ctx.run(entree, |ctx| v.afficher(ctx, &theme, &mut |_| {}));
    fn aplatir(forme: Shape, sortie: &mut String) {
        match forme {
            Shape::Vec(v) => v.into_iter().for_each(|f| aplatir(f, sortie)),
            Shape::Text(t) => {
                // Un titre de page (28 px) est marqué, pour le distinguer des autres textes.
                if t.galley
                    .job
                    .sections
                    .first()
                    .is_some_and(|s| s.format.font_id.size == crate::redaction::vue_page::TAILLE_TITRE)
                {
                    sortie.push_str("[titre de page] ");
                }
                sortie.push_str(&t.galley.job.text);
                sortie.push('\n');
            }
            _ => {}
        }
    }
    let mut textes = String::new();
    for ClippedShape { shape, .. } in sortie.shapes {
        aplatir(shape, &mut textes);
    }
    textes
}

/// Critère 1 : le titre validé dans l'en-tête part au fil d'écriture (`OperationVue::Renommer`)
/// et s'affiche aussitôt ; un titre vide est refusé.
#[test]
fn titre_valide_ecrit_par_le_fil() {
    let (_d, m) = magasin("titre");
    let t = Arc::new(Trousseau::nouveau());
    let (_, a, _) = deux_pages(&m, &t);
    let mut v = vue(&m, &t);
    ouvrir_page(&mut v, &a);
    let ctx = egui::Context::default();
    // Titre vide : refusé, rien n'est écrit.
    {
        let en_tete = v.editeur.as_mut().unwrap().redaction_mut().en_tete_mut().unwrap();
        en_tete.commencer_saisie();
        en_tete.saisie = Some("   ".into());
        assert_eq!(en_tete.finir_saisie(true), None);
        assert_eq!(en_tete.titre, "Recette");
    }
    let _ = textes_peints(&mut v, &ctx);
    v.attendre_ecritures();
    assert_eq!(item(&m, &a).title, "Recette");
    // Titre validé : écrit par le fil.
    {
        let en_tete = v.editeur.as_mut().unwrap().redaction_mut().en_tete_mut().unwrap();
        en_tete.commencer_saisie();
        en_tete.saisie = Some("Recette du gâteau".into());
        assert_eq!(en_tete.finir_saisie(true).as_deref(), Some("Recette du gâteau"));
    }
    let peints = textes_peints(&mut v, &ctx);
    assert!(peints.contains("Recette du gâteau"), "nouveau titre affiché");
    v.attendre_ecritures();
    assert_eq!(item(&m, &a).title, "Recette du gâteau");
    assert_eq!(v.editeur.as_ref().unwrap().titre(), "Recette du gâteau");
}

/// Critère 1 : page protégée, coffre fermé : ni en-tête (titre modifiable) ni texte ; rangée
/// dans une section fermée, son titre n'apparaît nulle part.
#[test]
fn page_protegee_fermee_rien_d_affiche() {
    let (_d, m) = magasin("titre-protege");
    let t = Arc::new(Trousseau::nouveau());
    let (s, a, _) = deux_pages(&m, &t);
    let ops = Operations::new(&m, &t);
    ops.renommer(&a, "Titre secret").unwrap();
    ops.proteger(&a, MOT_DE_PASSE, false).unwrap();
    ops.fermer(&a);
    let mut v = vue(&m, &t);
    ouvrir_page(&mut v, &a);
    let ctx = egui::Context::default();
    let peints = textes_peints(&mut v, &ctx);
    assert!(v.editeur.is_none());
    assert!(!peints.contains("[titre de page]"), "aucun en-tête : {peints}");
    assert!(!peints.contains("Bonjour"));
    // Ouverte : l'en-tête est bien peint (le marqueur du test fonctionne).
    ops.ouvrir(&a, MOT_DE_PASSE).unwrap();
    v.suivre_editeur(Instant::now());
    assert!(textes_peints(&mut v, &ctx).contains("[titre de page] Titre secret"));
    // Section protégée et fermée : le nom de la page est masqué partout.
    ops.fermer(&a);
    ops.proteger(&s, MOT_DE_PASSE, false).unwrap();
    ops.fermer(&s);
    v.rafraichir();
    v.suivre_editeur(Instant::now());
    let peints = textes_peints(&mut v, &ctx);
    assert!(!peints.contains("Titre secret"), "{peints}");
    assert!(!peints.contains("[titre de page]"));
}

/// Critère 2 (D-046) : page supprimée ailleurs avec du texte non écrit → plus aucune écriture,
/// bandeau au premier plan, fermeture qui demande ; « Recréer la page » la recrée dans la même
/// section avec le texte de l'éditeur, frappes faites pendant la recréation comprises.
#[test]
fn page_supprimee_ailleurs_puis_recreee() {
    let (_d, m) = magasin("supprimee");
    let t = Arc::new(Trousseau::nouveau());
    let (s, a, b) = deux_pages(&m, &t);
    let mut v = vue(&m, &t);
    ouvrir_page(&mut v, &a);
    taper(&mut v, " !");
    Operations::new(&m, &t)
        .supprimer(&a, Origine::Application)
        .unwrap();
    v.rafraichir();
    let ed = v.editeur.as_ref().unwrap();
    assert!(ed.supprimee() && ed.non_ecrite());
    // Fermeture : demander tout de suite, la page est nommée.
    assert!(v.en_attente() && v.bloquee());
    assert_eq!(
        fermeture::decider(v.en_attente(), v.bloquee(), Duration::ZERO),
        Decision::Demander
    );
    assert!(v.non_ecrites()[0].contains("Recette — supprimée ailleurs"));
    // Rien n'est écrit vers la page disparue.
    assert!(!v.tout_enregistrer());
    assert_eq!(v.ecrivain.en_vol(), 0);
    // Choisir une autre page : la page supprimée reste au premier plan.
    ouvrir_page(&mut v, &b);
    assert_eq!(v.editeur.as_ref().unwrap().id(), a);
    let ctx = egui::Context::default();
    assert!(textes_peints(&mut v, &ctx).contains("Cette page a été supprimée ailleurs"));
    // Recréer ; une frappe arrive avant la réponse du fil.
    v.editeur
        .as_mut()
        .unwrap()
        .choisir_suppression(ChoixSuppression::Recreer);
    v.relever_editeur();
    assert!(v.editeur.as_ref().unwrap().recreation_en_cours());
    taper(&mut v, " encore");
    v.attendre_ecritures();
    let nouvelle = v.editeur.as_ref().unwrap().id().to_owned();
    assert_ne!(nouvelle, a);
    let recreee = item(&m, &nouvelle);
    assert_eq!(recreee.parent_id.as_deref(), Some(s.as_str()), "même section");
    assert_eq!(recreee.title, "Recette");
    assert_eq!(texte(&t, &recreee), "Bonjour !");
    assert_eq!(
        v.choix.page.as_deref(),
        Some(nouvelle.as_str()),
        "la page recréée s'ouvre"
    );
    // La frappe faite pendant la recréation s'écrit ensuite.
    v.tout_enregistrer();
    v.attendre_ecritures();
    assert!(!v.en_attente());
    assert_eq!(texte(&t, &item(&m, &nouvelle)), "Bonjour ! encore");
}

/// Critère 2 : « Abandonner mes modifications » ferme l'éditeur sans rien écrire ; une page
/// supprimée sans texte en attente disparaît sans bandeau.
#[test]
fn page_supprimee_abandon() {
    let (_d, m) = magasin("abandon");
    let t = Arc::new(Trousseau::nouveau());
    let (_, a, b) = deux_pages(&m, &t);
    let mut v = vue(&m, &t);
    ouvrir_page(&mut v, &a);
    taper(&mut v, " !");
    let ops = Operations::new(&m, &t);
    ops.supprimer(&a, Origine::Application).unwrap();
    v.rafraichir();
    let avant = items(&m).len();
    v.editeur
        .as_mut()
        .unwrap()
        .choisir_suppression(ChoixSuppression::Abandonner);
    v.relever_editeur();
    v.attendre_ecritures();
    assert!(v.editeur.is_none() && !v.en_attente());
    assert_eq!(items(&m).len(), avant, "rien de recréé");
    // Sans texte en attente : pas de bandeau, la vue suit la page choisie.
    v.suivre_editeur(Instant::now());
    ouvrir_page(&mut v, &b);
    ops.supprimer(&b, Origine::Application).unwrap();
    v.rafraichir();
    v.suivre_editeur(Instant::now());
    assert!(v.editeur.as_ref().is_none_or(|e| !e.supprimee()));
    assert!(!v.en_attente());
}

/// Critère 2 : protection respectée (D-028). Dans une section protégée ouverte, la page est
/// recréée chiffrée ; une page qui portait sa propre protection n'est pas recréée en clair.
#[test]
fn page_supprimee_protegee() {
    let (_d, m) = magasin("supprimee-protegee");
    let t = Arc::new(Trousseau::nouveau());
    let (s, a, b) = deux_pages(&m, &t);
    let ops = Operations::new(&m, &t);
    // Page B : sa propre protection.
    ops.proteger(&b, MOT_DE_PASSE, false).unwrap();
    let mut v = vue(&m, &t);
    ouvrir_page(&mut v, &b);
    taper(&mut v, " secret");
    ops.supprimer(&b, Origine::Application).unwrap();
    v.rafraichir();
    v.editeur
        .as_mut()
        .unwrap()
        .choisir_suppression(ChoixSuppression::Recreer);
    v.relever_editeur();
    v.attendre_ecritures();
    let ed = v.editeur.as_ref().unwrap();
    assert!(ed.supprimee() && ed.non_ecrite(), "refus : le texte reste");
    assert!(
        !items(&m).iter().any(|i| i.title == "Autre"),
        "rien d'écrit en clair"
    );
    v.editeur.take();
    // Section protégée, ouverte : la page A est recréée dans le coffre, chiffrée.
    ops.proteger(&s, MOT_DE_PASSE, false).unwrap();
    v.rafraichir();
    ouvrir_page(&mut v, &a);
    taper(&mut v, " !");
    ops.supprimer(&a, Origine::Application).unwrap();
    v.rafraichir();
    v.editeur
        .as_mut()
        .unwrap()
        .choisir_suppression(ChoixSuppression::Recreer);
    v.relever_editeur();
    v.attendre_ecritures();
    let nouvelle = v.editeur.as_ref().unwrap().id().to_owned();
    let recreee = item(&m, &nouvelle);
    assert_eq!(recreee.lock_owner_id.as_deref(), Some(s.as_str()));
    assert!(
        recreee.encrypted.is_some() && recreee.blocks.is_empty(),
        "chiffrée"
    );
    assert_eq!(texte(&t, &recreee), "Bonjour !");
    // Coffre refermé alors que la page supprimée attend : rien de son texte n'est peint.
    taper(&mut v, " encore");
    ops.supprimer(&nouvelle, Origine::Application).unwrap();
    ops.fermer(&s);
    v.rafraichir();
    let ctx = egui::Context::default();
    let peints = textes_peints(&mut v, &ctx);
    assert!(v.editeur.as_ref().unwrap().supprimee());
    assert!(!peints.contains("Bonjour"), "texte protégé masqué : {peints}");
    assert!(peints.contains("Cette page a été supprimée ailleurs"));
}

/// Revue 3 : une image déposée puis la fermeture demandée aussitôt : la fenêtre attend (jamais
/// `(en_attente, bloquee) = (true, true)` avant que tout soit écrit) et peut se fermer seule.
#[test]
fn fermeture_attend_l_image_deposee() {
    let (d, m) = magasin("fermeture-image");
    let t = Arc::new(Trousseau::nouveau());
    let (_, a, _) = deux_pages(&m, &t);
    let mut v = vue(&m, &t);
    ouvrir_page(&mut v, &a);
    let png = d.0.join("deposee.png");
    image::RgbaImage::from_fn(8, 6, |x, y| image::Rgba([x as u8 * 30, y as u8 * 40, 90, 255]))
        .save_with_format(&png, image::ImageFormat::Png)
        .unwrap();
    let theme = Prereglage::Sombre.theme(Mode::Complete);
    let ctx = egui::Context::default();
    let image = |v: &mut VueComplete, deposes: Vec<egui::DroppedFile>| {
        let entree = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1200.0, 800.0),
            )),
            dropped_files: deposes,
            ..Default::default()
        };
        let _ = ctx.run(entree, |ctx| v.afficher(ctx, &theme, &mut |_| {}));
    };
    image(
        &mut v,
        vec![egui::DroppedFile {
            path: Some(png),
            ..Default::default()
        }],
    );
    let mut etats = Vec::new();
    let debut = Instant::now();
    loop {
        // Ce que fait l'application à chaque image pendant une fermeture.
        v.tout_enregistrer();
        let etat = (v.en_attente(), v.bloquee());
        etats.push(etat);
        if !etat.0 || debut.elapsed() > Duration::from_secs(20) {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
        image(&mut v, Vec::new());
    }
    assert!(!v.en_attente(), "image et page écrites");
    assert!(
        !etats.contains(&(true, true)),
        "jamais « écriture impossible » pendant l'image : {etats:?}"
    );
    assert!(etats.len() > 1, "il a fallu attendre");
}

/// D-048 : coffre refermé alors que du texte de la page n'est pas écrit : le formulaire recouvre
/// la page (rien de son texte n'est peint), le texte attend en mémoire et s'écrit chiffré au
/// déverrouillage.
#[test]
fn reverrouillee_avec_texte_non_ecrit() {
    let (_d, m) = magasin("d048");
    let t = Arc::new(Trousseau::nouveau());
    let (_, a, _) = deux_pages(&m, &t);
    let ops = Operations::new(&m, &t);
    ops.proteger(&a, MOT_DE_PASSE, false).unwrap();
    let mut v = vue(&m, &t);
    ouvrir_page(&mut v, &a);
    // Tapé mais pas encore écrit (rien n'a été envoyé au fil) quand le coffre se referme.
    taper(&mut v, " confidentiel");
    ops.fermer(&a);
    let ctx = egui::Context::default();
    let peints = textes_peints(&mut v, &ctx);
    assert!(v.editeur.is_some(), "le texte reste en mémoire");
    assert!(
        !peints.contains("confidentiel") && !peints.contains("Bonjour"),
        "{peints}"
    );
    // Déverrouillage : le texte s'écrit, chiffré.
    ops.ouvrir(&a, MOT_DE_PASSE).unwrap();
    v.reessayer_apres_deverrouillage();
    for _ in 0..10 {
        v.attendre_ecritures();
        if v.tout_enregistrer() {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    v.attendre_ecritures();
    assert!(!v.en_attente());
    let ecrit = item(&m, &a);
    assert!(ecrit.encrypted.is_some() && ecrit.blocks.is_empty());
    assert_eq!(texte(&t, &ecrit), "Bonjour confidentiel");
}

/// Revue de FR-118 : la page recréée cite les mêmes fichiers d'images que l'ancienne, partie à la
/// corbeille ; elle porte leurs `imageIds`, donc vider la corbeille ne les efface pas.
#[test]
fn recreee_garde_ses_images_apres_la_corbeille_videe() {
    let (d, m) = magasin("recreee-images");
    let t = Arc::new(Trousseau::nouveau());
    let (s, a, _) = deux_pages(&m, &t);
    let mut png = Vec::new();
    image::RgbaImage::from_fn(8, 6, |x, y| image::Rgba([x as u8 * 30, y as u8 * 40, 90, 255]))
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .unwrap();
    let reference = note36_core::images::enregistrer_octets(&d.0, &png, "image/png", 8, 6).unwrap();
    let ops = Operations::new(&m, &t);
    let mut contenu = blocs("Bonjour");
    contenu.push(Block {
        genre: note36_core::modele::BlockType::Image,
        image: Some(reference.clone()),
        ..Block::default()
    });
    ops.ecrire_blocs(&a, contenu).unwrap();
    assert_eq!(item(&m, &a).image_ids, std::slice::from_ref(&reference.id));
    let mut v = vue(&m, &t);
    ouvrir_page(&mut v, &a);
    taper(&mut v, " !");
    ops.supprimer(&a, Origine::Application).unwrap();
    v.rafraichir();
    v.editeur
        .as_mut()
        .unwrap()
        .choisir_suppression(ChoixSuppression::Recreer);
    v.relever_editeur();
    v.attendre_ecritures();
    let nouvelle = v.editeur.as_ref().unwrap().id().to_owned();
    assert_ne!(nouvelle, a);
    let recreee = item(&m, &nouvelle);
    assert_eq!(recreee.parent_id.as_deref(), Some(s.as_str()));
    assert_eq!(
        recreee.image_ids,
        std::slice::from_ref(&reference.id),
        "imageIds portés"
    );
    // Corbeille vidée : l'ancienne page part, ses images restent (citées par la recréée).
    assert!(ops.vider_tout().unwrap() >= 1);
    assert_eq!(
        note36_core::images::lire(&d.0, &reference).unwrap(),
        png,
        "image toujours lisible"
    );
    // La page recréée supprimée et la corbeille vidée à son tour : l'image part.
    ops.supprimer(&nouvelle, Origine::Application).unwrap();
    v.attendre_ecritures();
    ops.vider_tout().unwrap();
    assert!(note36_core::images::lire(&d.0, &reference).is_err());
}

/// Revue de FR-118 : un titre en cours de saisie quand on choisit une autre page dans la colonne
/// (le champ ne voit sa perte de focus qu'à l'image suivante, quand la page n'est plus affichée)
/// est validé et écrit, pas perdu.
#[test]
fn titre_en_saisie_valide_en_quittant_la_page() {
    let (_d, m) = magasin("titre-quitte");
    let t = Arc::new(Trousseau::nouveau());
    let (_, a, b) = deux_pages(&m, &t);
    let mut v = vue(&m, &t);
    ouvrir_page(&mut v, &a);
    let en_tete = v.editeur.as_mut().unwrap().redaction_mut().en_tete_mut().unwrap();
    en_tete.commencer_saisie();
    en_tete.saisie = Some("Recette du dimanche".to_owned());
    ouvrir_page(&mut v, &b);
    v.attendre_ecritures();
    assert_eq!(item(&m, &a).title, "Recette du dimanche");
}

/// Coffre refermé (inactivité, Verrouiller tout) pendant la saisie du titre : il est écrit.
#[test]
fn titre_en_saisie_garde_quand_le_coffre_se_referme() {
    let (_d, m) = magasin("titre-verrou");
    let t = Arc::new(Trousseau::nouveau());
    let (_, a, _) = deux_pages(&m, &t);
    Operations::new(&m, &t).proteger(&a, MOT_DE_PASSE, false).unwrap();
    let mut v = vue(&m, &t);
    ouvrir_page(&mut v, &a);
    let en_tete = v.editeur.as_mut().unwrap().redaction_mut().en_tete_mut().unwrap();
    en_tete.commencer_saisie();
    en_tete.saisie = Some("Recette du soir".to_owned());
    v.verrouiller(None);
    v.attendre_ecritures();
    v.noter_verrouillage();
    assert!(v.editeur.is_none(), "page reverrouillée");
    v.attendre_ecritures();
    assert_eq!(item(&m, &a).title, "Recette du soir");
}

/// Fenêtre fermée (Alt+F4) pendant la saisie du titre : il part à l'écriture, et la fermeture
/// attend (`en_attente`) qu'il soit écrit.
#[test]
fn titre_en_saisie_ecrit_a_la_fermeture() {
    let (_d, m) = magasin("titre-fermeture");
    let t = Arc::new(Trousseau::nouveau());
    let (_, a, _) = deux_pages(&m, &t);
    let mut v = vue(&m, &t);
    ouvrir_page(&mut v, &a);
    let en_tete = v.editeur.as_mut().unwrap().redaction_mut().en_tete_mut().unwrap();
    en_tete.commencer_saisie();
    en_tete.saisie = Some("Compte rendu du 12".to_owned());
    // Un enregistrement périodique ne ferme pas la saisie en cours.
    v.tout_enregistrer();
    let en_tete = v.editeur.as_mut().unwrap().redaction_mut().en_tete_mut().unwrap();
    assert!(en_tete.saisie.is_some());
    v.valider_titre();
    assert!(v.en_attente(), "la fermeture attend");
    v.attendre_ecritures();
    assert!(!v.en_attente());
    assert_eq!(item(&m, &a).title, "Compte rendu du 12");
}
