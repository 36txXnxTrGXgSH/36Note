//! D-042 : fil d'écriture de la vue complète, éditeur de page branché, trousseau partagé.

use std::sync::Arc;
use std::time::{Duration, Instant};

use note36_core::donnees_pc::Config;
use note36_core::magasin::{Emplacement, Magasin};
use note36_core::modele::{Block, Item};
use note36_core::operations::Operations;
use note36_core::trousseau::Trousseau;

use super::*;
use crate::mode::Mode;
use crate::theme::Prereglage;

const MOT_DE_PASSE: &str = "mot-de-passe-invente";

struct Dossier(std::path::PathBuf);

impl Drop for Dossier {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn magasin(nom: &str) -> (Dossier, Arc<Magasin>) {
    let chemin = std::env::temp_dir().join(format!("36note-test-vue-ecriture-{nom}-{}", std::process::id()));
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

fn item(m: &Magasin, id: &str) -> Item {
    m.lire().unwrap().iter().find(|i| i.id == id).cloned().unwrap()
}

/// Portefeuille « Perso », section « Idées », pages A (« Bonjour ») et B ; rend (A, B).
fn deux_pages(m: &Magasin, t: &Trousseau) -> (String, String) {
    let ops = Operations::new(m, t);
    let p = ops.creer_dossier(None, "Perso", 2).unwrap();
    let s = ops.creer_dossier(Some(&p), "Idées", 3).unwrap();
    let a = ops.creer_note(Some(&s), "A", 0, blocs("Bonjour")).unwrap();
    ops.definir_position(&a, 0).unwrap();
    let b = ops.creer_note(Some(&s), "B", 0, blocs("Autre")).unwrap();
    ops.definir_position(&b, 1).unwrap();
    (a, b)
}

fn vue(m: &Arc<Magasin>, t: &Arc<Trousseau>) -> VueComplete {
    VueComplete::ouvrir(m, Arc::clone(t), || {})
}

/// Choisit la page `id` et ouvre son éditeur (comme une image).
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

fn texte(m: &Magasin, t: &Trousseau, id: &str) -> String {
    t.blocs_de(&item(m, id))
        .expect("contenu lisible")
        .iter()
        .map(|b| b.text.as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

fn duree(f: impl FnOnce()) -> Duration {
    let t = Instant::now();
    f();
    t.elapsed()
}

/// Critère D-042 : rien n'est écrit sur le fil d'interface. Un autre processus tient le verrou
/// du magasin ; les actions, la mémoire de la vue et le texte de la page partent quand même sans
/// attendre, et rien n'est écrit tant que le verrou est tenu. Le verrou rendu, tout s'écrit.
#[test]
fn aucune_ecriture_sur_le_fil_d_interface() {
    let (d, m) = magasin("fluide");
    let t = Arc::new(Trousseau::nouveau());
    let (a, _) = deux_pages(&m, &t);
    let mut v = vue(&m, &t);
    ouvrir_page(&mut v, &a);
    let (autre, _) = Magasin::ouvrir(Emplacement::dans(&d.0)).unwrap();
    let garde = autre.verrouiller().unwrap();
    let tenu_depuis = Instant::now();
    let avant = m.lire().unwrap();
    let ctx = egui::Context::default();
    let mut pire = Duration::ZERO;
    pire = pire.max(duree(|| {
        v.appliquer(Action::CreerPortefeuille {
            titre: "Travail".into(),
            couleur: 4,
        })
    }));
    pire = pire.max(duree(|| {
        v.appliquer(Action::Renommer {
            id: a.clone(),
            titre: "A bis".into(),
        })
    }));
    v.memoire.portefeuilles_replies = true;
    pire = pire.max(duree(|| v.retenir(&ctx)));
    taper(&mut v, " le monde");
    pire = pire.max(duree(|| {
        v.tout_enregistrer();
    }));
    assert!(v.en_attente(), "écritures en cours, rien de perdu");
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(
        *m.lire().unwrap(),
        *avant,
        "rien d'écrit tant que le verrou est tenu"
    );
    let tenu = tenu_depuis.elapsed();
    assert!(
        pire * 4 < tenu,
        "action la plus lente : {pire:?} pour un verrou tenu {tenu:?}"
    );
    drop(garde);
    // Le fil attend le verrou au plus 5 s : ce qui a échoué entre-temps repart.
    for _ in 0..5 {
        v.attendre_ecritures();
        v.retenir(&ctx);
        if v.tout_enregistrer() {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    v.attendre_ecritures();
    assert!(!v.en_attente());
    let base = m.lire().unwrap();
    assert!(base.iter().any(|i| i.title == "Travail"));
    assert_eq!(item(&m, &a).title, "A bis");
    assert_eq!(texte(&m, &t, &a), "Bonjour le monde");
    let config = m.lire_fichier::<Config>().unwrap().valeur;
    assert!(config.vue_complete.portefeuilles_replies);
}

/// L'éditeur remplace l'aperçu : la page choisie est éditable, écrite par le fil, et une page
/// quittée avant d'être écrite est gardée jusqu'à ce que son texte le soit.
#[test]
fn page_editee_puis_quittee_sans_perte() {
    let (d, m) = magasin("editeur");
    let t = Arc::new(Trousseau::nouveau());
    let (a, b) = deux_pages(&m, &t);
    let mut v = vue(&m, &t);
    ouvrir_page(&mut v, &a);
    assert_eq!(v.editeur.as_ref().map(|e| e.id()), Some(a.as_str()));
    // Rien à écrire tant que rien n'est tapé.
    assert!(!v.en_attente());
    // Verrou tenu : l'écriture de A ne peut pas aboutir ; on passe à B.
    let (autre, _) = Magasin::ouvrir(Emplacement::dans(&d.0)).unwrap();
    let garde = autre.verrouiller().unwrap();
    taper(&mut v, " !");
    ouvrir_page(&mut v, &b);
    assert_eq!(v.editeur.as_ref().map(|e| e.id()), Some(b.as_str()));
    assert_eq!(v.quittees.len(), 1, "A gardée, texte non écrit");
    assert_eq!(v.non_ecrites().len(), 1);
    v.tout_enregistrer();
    drop(garde);
    for _ in 0..5 {
        v.attendre_ecritures();
        if v.tout_enregistrer() {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(v.quittees.is_empty(), "A écrite puis libérée");
    assert_eq!(texte(&m, &t, &a), "Bonjour !");
    // Revenir sur A : l'éditeur repart de la version écrite.
    ouvrir_page(&mut v, &a);
    assert_eq!(v.editeur.as_ref().unwrap().blocs()[0].text, "Bonjour !");
}

/// Un changement fait ailleurs recharge la page quand rien n'attend ici.
#[test]
fn changement_externe_recharge_la_page() {
    let (_d, m) = magasin("externe");
    let t = Arc::new(Trousseau::nouveau());
    let (a, _) = deux_pages(&m, &t);
    let mut v = vue(&m, &t);
    ouvrir_page(&mut v, &a);
    Operations::new(&m, &t)
        .ecrire_blocs(&a, blocs("Changé ailleurs"))
        .unwrap();
    v.rafraichir();
    assert_eq!(v.editeur.as_ref().unwrap().blocs()[0].text, "Changé ailleurs");
    assert!(!v.en_attente());
}

/// Page protégée : rien n'est lu ni affiché avant le déverrouillage ; ouverte, elle s'écrit
/// chiffrée ; « Verrouiller tout » la referme, pour les deux modes (un seul trousseau).
#[test]
fn page_protegee_et_trousseau_partage() {
    let (_d, m) = magasin("protegee");
    let t = Arc::new(Trousseau::nouveau());
    let (a, _) = deux_pages(&m, &t);
    let ops = Operations::new(&m, &t);
    ops.proteger(&a, MOT_DE_PASSE, false).unwrap();
    ops.fermer(&a);
    let mut v = vue(&m, &t);
    ouvrir_page(&mut v, &a);
    assert!(v.editeur.is_none(), "coffre fermé : pas d'éditeur");
    assert!(v.verrouille(&a));
    // Une image complète : formulaire de déverrouillage, ruban grisé, sans panique.
    let theme = Prereglage::Sombre.theme(Mode::Complete);
    let ctx = egui::Context::default();
    let _ = ctx.run(egui::RawInput::default(), |ctx| {
        v.afficher(ctx, &theme, &mut |_| {});
    });
    // Le mode rapide ouvre le coffre avec le même trousseau : la vue complète en profite.
    let mut session = crate::onglets::session::SessionRapide::ouvrir_avec(&m, Arc::clone(&t), || {}).unwrap();
    ops.ouvrir(&a, MOT_DE_PASSE).unwrap();
    v.suivre_editeur(Instant::now());
    assert_eq!(v.editeur.as_ref().map(|e| e.id()), Some(a.as_str()));
    taper(&mut v, " secret");
    v.tout_enregistrer();
    v.attendre_ecritures();
    let ecrit = item(&m, &a);
    assert!(
        ecrit.encrypted.is_some() && ecrit.blocks.is_empty(),
        "écrit chiffré"
    );
    assert_eq!(texte(&m, &t, &a), "Bonjour secret");
    // Verrouiller tout depuis la vue : fermé pour la session rapide aussi.
    v.verrouiller(None);
    v.attendre_ecritures();
    assert!(t.ids_ouverts().is_empty());
    assert!(!session.coffre_ouvert());
    v.noter_verrouillage();
    assert_eq!(v.choix.page.as_deref(), Some(a.as_str()));
    assert!(
        v.editeur.is_none(),
        "page de nouveau verrouillée : {:?} {:?} {}",
        v.editeur.as_ref().map(|e| e.etat()),
        v.verrouille(&a),
        v.choix.page.as_deref() == Some(a.as_str())
    );
    session.tout_enregistrer();
}

/// FR-056 (revue 7) : un échec d'écriture de `config.json` est vraiment réessayé.
#[test]
fn memoire_reessayee_apres_un_echec() {
    let (d, m) = magasin("memoire");
    let t = Arc::new(Trousseau::nouveau());
    deux_pages(&m, &t);
    let mut v = vue(&m, &t);
    let ctx = egui::Context::default();
    // `config.json` illisible (un dossier à sa place) : l'écriture échoue.
    let config = d.0.join("config.json");
    let _ = std::fs::remove_file(&config);
    std::fs::create_dir_all(&config).unwrap();
    v.memoire.portefeuilles_replies = true;
    v.retenir(&ctx);
    v.attendre_ecritures();
    assert!(v.erreur.take().is_some(), "échec montré");
    assert!(v.essai_memoire.is_some(), "nouvel essai prévu");
    assert_ne!(v.memoire, v.memoire_ecrite, "la mémoire n'est pas réputée écrite");
    // Avant l'heure : rien ne part.
    v.retenir(&ctx);
    assert!(v.memoire_en_vol.is_none());
    std::fs::remove_dir_all(&config).unwrap();
    v.essai_memoire = Some(Instant::now());
    v.retenir(&ctx);
    v.attendre_ecritures();
    assert_eq!(v.memoire, v.memoire_ecrite);
    assert!(
        m.lire_fichier::<Config>()
            .unwrap()
            .valeur
            .vue_complete
            .portefeuilles_replies
    );
}

/// FR-063 branché : un fichier déposé sur la page est préparé, son fichier chiffré écrit par le
/// fil de la vue, puis le bloc IMAGE posé et la page enregistrée ; dans une page protégée, la clé
/// de l'image n'apparaît qu'à l'intérieur du contenu chiffré.
#[test]
fn image_deposee_ecrite_par_le_fil() {
    let (d, m) = magasin("image");
    let t = Arc::new(Trousseau::nouveau());
    let (a, _) = deux_pages(&m, &t);
    let ops = Operations::new(&m, &t);
    ops.proteger(&a, MOT_DE_PASSE, false).unwrap();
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
    let debut = Instant::now();
    loop {
        v.attendre_ecritures();
        image(&mut v, Vec::new());
        v.tout_enregistrer();
        v.attendre_ecritures();
        if !v.en_attente() || debut.elapsed() > Duration::from_secs(20) {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(!v.en_attente(), "image et page écrites");
    let ecrit = item(&m, &a);
    assert!(
        ecrit.encrypted.is_some() && ecrit.blocks.is_empty(),
        "page chiffrée"
    );
    let blocs = t.blocs_de(&ecrit).unwrap();
    let reference = blocs
        .iter()
        .find_map(|b| b.image.clone())
        .expect("bloc IMAGE posé");
    let brut = std::fs::read_to_string(m.emplacement().donnees()).unwrap();
    assert!(!brut.contains(&reference.key), "clé de l'image jamais en clair");
    assert!(
        std::fs::read_dir(d.0.join("images")).unwrap().count() >= 1,
        "fichier de l'image écrit"
    );
}

/// FR-123 : lancée sans le mode rapide, la vue complète relit et range elle-même le zoom du
/// texte (`zoomRapide`, commun aux deux vues).
#[test]
fn zoom_range_par_la_vue_complete() {
    let (_d, m) = magasin("zoom");
    let t = Arc::new(Trousseau::nouveau());
    // 160 % rangé par une version qui allait de 10 en 10.
    m.modifier_fichier::<Config, _, note36_core::magasin::ErreurMagasin>(|c| {
        c.zoom_rapide = Some(1.6);
        Ok(())
    })
    .unwrap();
    let mut v = vue(&m, &t);
    assert_eq!(v.suivi_zoom.range, 1.6, "relu à l'ouverture");
    let ctx = egui::Context::default();
    crate::redaction::definir_zoom(&ctx, v.suivi_zoom.range);
    assert_eq!(crate::redaction::zoom(&ctx), 1.5, "ramené au cran le plus proche");
    let t0 = Instant::now();
    assert!(
        !v.suivre_zoom(1.5, t0, None),
        "pas avant une demi-seconde de calme"
    );
    assert!(v.suivre_zoom(1.5, t0 + Duration::from_millis(600), None));
    v.attendre_ecritures();
    assert_eq!(v.suivi_zoom.range, 1.5);
    assert_eq!(m.lire_fichier::<Config>().unwrap().valeur.zoom_rapide, Some(1.5));
}
