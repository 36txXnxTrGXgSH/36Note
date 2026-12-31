//! FR-111 : protection dans la vue complète.

use std::sync::Arc;

use note36_core::magasin::{Emplacement, Magasin};
use note36_core::modele::{Block, Item};
use note36_core::operations::Operations;
use note36_core::trousseau::Trousseau;

use super::protection::{NOM_MASQUE, Protection};
use super::*;
use crate::coffres_ui::fenetre::Genre;
use crate::mode::Mode;
use crate::theme::Prereglage;

const MOT_DE_PASSE: &str = "mot-de-passe-invente";
const AUTRE: &str = "autre-mot-de-passe-invente";

struct Dossier(std::path::PathBuf);

impl Drop for Dossier {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn magasin(nom: &str) -> (Dossier, Arc<Magasin>) {
    let chemin =
        std::env::temp_dir().join(format!("36note-test-vue-protection-{nom}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&chemin);
    std::fs::create_dir_all(&chemin).unwrap();
    let (m, _) = Magasin::ouvrir(Emplacement::dans(&chemin)).unwrap();
    (Dossier(chemin), Arc::new(m))
}

fn item(m: &Magasin, id: &str) -> Item {
    m.lire().unwrap().iter().find(|i| i.id == id).cloned().unwrap()
}

/// Ids du jeu d'essai.
struct Jeu {
    portefeuille: String,
    idees: String,
    autre: String,
    page: String,
    voyage: String,
}

/// Portefeuille « Carnet », sections « Idées-secrètes » (page « Page-cachée ») et « Autre »
/// (page « Voyage »).
fn jeu(m: &Magasin, t: &Trousseau) -> Jeu {
    let ops = Operations::new(m, t);
    let portefeuille = ops.creer_dossier(None, "Carnet", 2).unwrap();
    let idees = ops
        .creer_dossier(Some(&portefeuille), "Idées-secrètes", 3)
        .unwrap();
    ops.definir_position(&idees, 0).unwrap();
    let autre = ops.creer_dossier(Some(&portefeuille), "Autre", 4).unwrap();
    ops.definir_position(&autre, 1).unwrap();
    let bloc = |texte: &str| {
        vec![Block {
            text: texte.to_owned(),
            ..Block::default()
        }]
    };
    let page = ops
        .creer_note(Some(&idees), "Page-cachée", 0, bloc("Bonjour"))
        .unwrap();
    let voyage = ops.creer_note(Some(&autre), "Voyage", 0, bloc("Valise")).unwrap();
    Jeu {
        portefeuille,
        idees,
        autre,
        page,
        voyage,
    }
}

fn vue(m: &Arc<Magasin>, t: &Arc<Trousseau>) -> VueComplete {
    VueComplete::ouvrir(m, Arc::clone(t), || {})
}

/// Tout le texte dessiné pendant une image de la vue.
fn textes(v: &mut VueComplete, ctx: &egui::Context) -> String {
    let theme = Prereglage::Sombre.theme(Mode::Complete);
    let sortie = ctx.run(egui::RawInput::default(), |ctx| {
        egui::TopBottomPanel::top("barre").show(ctx, |ui| {
            v.barre_titre(ui, &theme);
        });
        v.afficher(ctx, &theme, &mut |_| {});
    });
    let mut tout = String::new();
    for forme in &sortie.shapes {
        collecter(&forme.shape, &mut tout);
    }
    tout
}

fn collecter(forme: &egui::Shape, tout: &mut String) {
    match forme {
        egui::Shape::Text(t) => {
            tout.push_str(t.galley.text());
            tout.push('\n');
        }
        egui::Shape::Vec(formes) => formes.iter().for_each(|f| collecter(f, tout)),
        _ => {}
    }
}

/// Valide la fenêtre de protection ouverte et attend la réponse du fil.
fn valider(v: &mut VueComplete, ancien: &str, nouveau: &str) {
    v.coffre.saisir(ancien, nouveau, nouveau);
    let operation = v.coffre.valider(None).expect("saisies valables");
    v.envoyer_coffre(operation);
    v.attendre_ecritures();
}

/// Critère 1 : Protéger / Changer / Retirer depuis les menus des colonnes (portefeuille,
/// section, page), par la fenêtre commune aux deux modes.
#[test]
fn proteger_changer_retirer_depuis_les_colonnes() {
    let (_d, m) = magasin("menus");
    let t = Arc::new(Trousseau::nouveau());
    let j = jeu(&m, &t);
    let mut v = vue(&m, &t);
    for id in [&j.portefeuille, &j.idees, &j.page] {
        assert_eq!(v.protection(id), Protection::Aucune);
    }
    // Section protégée : ses pages héritent, rien à poser sur elles.
    v.appliquer(Action::Coffre {
        genre: Genre::Proteger,
        id: j.idees.clone(),
    });
    assert!(v.coffre.est_ouvert(), "fenêtre de protection ouverte");
    valider(&mut v, "", MOT_DE_PASSE);
    assert!(!v.coffre.est_ouvert(), "fenêtre fermée à la réponse");
    assert!(item(&m, &j.idees).lock.is_some());
    assert_eq!(v.protection(&j.idees), Protection::Propre);
    assert_eq!(v.protection(&j.page), Protection::Heritee);
    assert!(
        v.message
            .as_deref()
            .is_some_and(|m| m.contains("Protection posée"))
    );
    let page = item(&m, &j.page);
    assert!(
        page.encrypted.is_some() && page.blocks.is_empty(),
        "page chiffrée"
    );
    // Changer le mot de passe : l'ancien ne vaut plus.
    v.appliquer(Action::Coffre {
        genre: Genre::Changer,
        id: j.idees.clone(),
    });
    valider(&mut v, MOT_DE_PASSE, AUTRE);
    let ops = Operations::new(&m, &t);
    ops.fermer(&j.idees);
    assert!(ops.ouvrir(&j.idees, MOT_DE_PASSE).is_err());
    ops.ouvrir(&j.idees, AUTRE).unwrap();
    // Retirer la protection (coffre ouvert : sans mot de passe).
    v.appliquer(Action::Coffre {
        genre: Genre::Retirer,
        id: j.idees.clone(),
    });
    v.coffre.saisir("", "", "");
    let operation = v.coffre.valider(None).expect("coffre ouvert");
    v.envoyer_coffre(operation);
    v.attendre_ecritures();
    assert!(item(&m, &j.idees).lock.is_none());
    assert_eq!(v.protection(&j.page), Protection::Aucune);
    assert_eq!(item(&m, &j.page).blocks[0].text, "Bonjour");
    // Une page se protège aussi depuis la colonne des pages.
    v.appliquer(Action::Coffre {
        genre: Genre::Proteger,
        id: j.voyage.clone(),
    });
    valider(&mut v, "", MOT_DE_PASSE);
    assert_eq!(v.protection(&j.voyage), Protection::Propre);
}

/// Critère 2 et revue 7 : dans un portefeuille protégé fermé, ni noms de sections ni pages à
/// l'écran (onglets, fil d'Ariane, recherche) ; le formulaire du coffre à la place ; tout
/// revient au déverrouillage.
#[test]
fn noms_masques_dans_un_portefeuille_ferme() {
    let (_d, m) = magasin("masques");
    let t = Arc::new(Trousseau::nouveau());
    let j = jeu(&m, &t);
    let ops = Operations::new(&m, &t);
    ops.proteger(&j.portefeuille, MOT_DE_PASSE, false).unwrap();
    ops.fermer(&j.portefeuille);
    let mut v = vue(&m, &t);
    v.appliquer(Action::ChoisirPortefeuille(j.portefeuille.clone()));
    v.rafraichir();
    let ctx = egui::Context::default();
    let ecran = textes(&mut v, &ctx);
    assert!(ecran.contains("Carnet"), "le nom du portefeuille reste : {ecran}");
    for cache in ["Idées-secrètes", "Autre", "Page-cachée", "Voyage", "Bonjour"] {
        assert!(!ecran.contains(cache), "« {cache} » visible : {ecran}");
    }
    assert!(ecran.contains(NOM_MASQUE), "onglets masqués : {ecran}");
    assert!(
        ecran.contains("dossier protégé « Carnet »"),
        "formulaire : {ecran}"
    );
    assert!(v.nom_masque(&j.idees) && v.nom_masque(&j.page));
    assert!(!v.fil_d_ariane().contains("Idées") && !v.fil_d_ariane().contains("Page-cachée"));
    assert!(v.editeur.is_none());
    // Recherche dans le portefeuille : rien de ce qui est sous le coffre fermé.
    v.recherche = "Page".to_owned();
    assert!(v.resultats().is_empty());
    v.recherche.clear();
    // Déverrouillé (par l'un ou l'autre mode : même trousseau) : tout réapparaît.
    ops.ouvrir(&j.portefeuille, MOT_DE_PASSE).unwrap();
    let ecran = textes(&mut v, &ctx);
    assert!(
        ecran.contains("Idées-secrètes") && ecran.contains("Autre"),
        "{ecran}"
    );
    assert!(!ecran.contains(NOM_MASQUE), "{ecran}");
    assert!(v.fil_d_ariane().contains("Idées-secrètes"));
}

/// Critère 2 : section protégée fermée : cadenas sur l'onglet, colonne des pages vide, le
/// formulaire de son coffre dans la page.
#[test]
fn section_fermee_sans_ses_pages() {
    let (_d, m) = magasin("section");
    let t = Arc::new(Trousseau::nouveau());
    let j = jeu(&m, &t);
    let ops = Operations::new(&m, &t);
    ops.proteger(&j.idees, MOT_DE_PASSE, false).unwrap();
    ops.fermer(&j.idees);
    let mut v = vue(&m, &t);
    v.appliquer(Action::ChoisirSection(j.idees.clone()));
    v.rafraichir();
    let ctx = egui::Context::default();
    let ecran = textes(&mut v, &ctx);
    assert!(
        ecran.contains("Idées-secrètes"),
        "nom de la section propre visible : {ecran}"
    );
    assert!(ecran.contains("Section protégée"), "{ecran}");
    assert!(
        ecran.contains("« Idées-secrètes » est protégée"),
        "formulaire : {ecran}"
    );
    assert!(
        !ecran.contains("Page-cachée") && !ecran.contains("Bonjour"),
        "{ecran}"
    );
    assert!(!v.fil_d_ariane().contains("Page-cachée"));
}

/// Critère 3 : déplacement vers ou depuis un coffre fermé : message clair, rien d'écrit.
#[test]
fn deplacement_et_coffre_ferme() {
    let (d, m) = magasin("deplacement");
    let t = Arc::new(Trousseau::nouveau());
    let j = jeu(&m, &t);
    let ops = Operations::new(&m, &t);
    ops.proteger(&j.idees, MOT_DE_PASSE, false).unwrap();
    ops.fermer(&j.idees);
    let mut v = vue(&m, &t);
    let disque = || std::fs::read(d.0.join("36note.json")).unwrap();
    let avant = disque();
    // Vers la section fermée.
    v.appliquer(Action::Deplacer {
        id: j.voyage.clone(),
        parent: Some(j.idees.clone()),
    });
    assert_eq!(v.ecrivain.en_vol(), 0, "rien n'est envoyé au fil");
    assert!(
        v.erreur
            .as_deref()
            .is_some_and(|e| e.contains("verrouillé") && e.contains("Déverrouillez")),
        "{:?}",
        v.erreur
    );
    // Depuis la section fermée.
    v.erreur = None;
    v.appliquer(Action::Deplacer {
        id: j.page.clone(),
        parent: Some(j.autre.clone()),
    });
    assert_eq!(v.ecrivain.en_vol(), 0);
    assert!(v.erreur.as_deref().is_some_and(|e| e.contains("verrouillé")));
    v.attendre_ecritures();
    assert_eq!(disque(), avant, "rien d'écrit");
    // Coffre ouvert : le déplacement se fait.
    ops.ouvrir(&j.idees, MOT_DE_PASSE).unwrap();
    v.erreur = None;
    v.appliquer(Action::Deplacer {
        id: j.voyage.clone(),
        parent: Some(j.idees.clone()),
    });
    v.attendre_ecritures();
    assert_eq!(v.erreur, None);
    assert_eq!(item(&m, &j.voyage).parent_id.as_deref(), Some(j.idees.as_str()));
}

/// Revue 7 : « Synchroniser » de la barre de titre est actif et le demande à l'application.
#[test]
fn synchroniser_actif() {
    let (_d, m) = magasin("synchro");
    let t = Arc::new(Trousseau::nouveau());
    jeu(&m, &t);
    let mut v = vue(&m, &t);
    let theme = Prereglage::Sombre.theme(Mode::Complete);
    let ctx = egui::Context::default();
    let ecran = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200.0, 800.0));
    let mut image = |evenements: Vec<egui::Event>| {
        let entree = egui::RawInput {
            screen_rect: Some(ecran),
            events: evenements,
            ..egui::RawInput::default()
        };
        let mut sortie = SortieBarre::default();
        let mut bouton = None;
        let rendu = ctx.run(entree, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                sortie = v.barre_titre(ui, &theme);
            });
        });
        for forme in &rendu.shapes {
            if let egui::Shape::Text(texte) = &forme.shape
                && texte.galley.text() == "Synchroniser"
            {
                bouton = Some(texte.visual_bounding_rect().center());
            }
        }
        (sortie, bouton)
    };
    let (_, bouton) = image(Vec::new());
    let centre = bouton.expect("bouton « Synchroniser » dessiné");
    let appui = |pressed| egui::Event::PointerButton {
        pos: centre,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    image(vec![egui::Event::PointerMoved(centre)]);
    image(vec![appui(true)]);
    let (sortie, _) = image(vec![appui(false)]);
    assert!(sortie.synchroniser, "clic sur « Synchroniser » transmis");
}

/// Le geste du réveil ne compte pas comme une activité (même règle qu'en mode rapide).
#[test]
fn le_geste_du_reveil_n_annule_pas_le_reverrouillage() {
    let (_d, m) = magasin("reveil");
    let t = Arc::new(Trousseau::nouveau());
    let j = jeu(&m, &t);
    Operations::new(&m, &t)
        .proteger(&j.idees, MOT_DE_PASSE, false)
        .unwrap();
    let mut v = vue(&m, &t);
    v.attendre_ecritures();
    assert!(!t.ids_ouverts().is_empty());
    v.reverrouillage_minutes = 1;
    v.derniere_activite = Instant::now()
        .checked_sub(std::time::Duration::from_secs(3600))
        .expect("poste allumé depuis plus d'une heure");
    let ctx = egui::Context::default();
    let theme = Prereglage::Sombre.theme(Mode::Complete);
    let geste = egui::RawInput {
        events: vec![egui::Event::PointerMoved(egui::pos2(5.0, 5.0))],
        ..egui::RawInput::default()
    };
    let _ = ctx.run(geste, |ctx| v.afficher(ctx, &theme, &mut |_| {}));
    v.attendre_ecritures();
    assert!(
        t.ids_ouverts().is_empty(),
        "encore ouvert après une heure d'absence"
    );
}

/// Sortir une page d'un coffre l'écrit sans chiffrement : l'écran le dit et attend un oui.
#[test]
fn sortir_d_un_coffre_se_confirme() {
    let (_d, m) = magasin("sortir");
    let t = Arc::new(Trousseau::nouveau());
    let j = jeu(&m, &t);
    Operations::new(&m, &t)
        .proteger(&j.idees, MOT_DE_PASSE, false)
        .unwrap();
    let mut v = vue(&m, &t);
    v.attendre_ecritures();
    v.appliquer(Action::Deplacer {
        id: j.page.clone(),
        parent: Some(j.autre.clone()),
    });
    assert_eq!(v.ecrivain.en_vol(), 0, "écrite en clair sans le demander");
    assert_eq!(item(&m, &j.page).parent_id.as_deref(), Some(j.idees.as_str()));
    let ctx = egui::Context::default();
    textes(&mut v, &ctx);
    let tout = textes(&mut v, &ctx);
    assert!(tout.contains("ne sera plus protégé"), "{tout}");
    // Confirmé : déplacée.
    v.dialogue = None;
    v.appliquer(Action::SortirDuCoffre {
        id: j.page.clone(),
        parent: Some(j.autre.clone()),
    });
    v.attendre_ecritures();
    assert_eq!(item(&m, &j.page).parent_id.as_deref(), Some(j.autre.as_str()));
    // Vers un coffre, ou d'un dossier sans mot de passe à un autre : rien à confirmer.
    v.appliquer(Action::Deplacer {
        id: j.voyage.clone(),
        parent: Some(j.idees.clone()),
    });
    assert_eq!(v.dialogue, None);
    v.attendre_ecritures();
    assert_eq!(item(&m, &j.voyage).parent_id.as_deref(), Some(j.idees.as_str()));
}

/// Même règle qu'en mode rapide : un mot de passe changé ailleurs referme le coffre à la relecture.
#[test]
fn mot_de_passe_change_ailleurs_le_coffre_se_referme() {
    let (_d, m) = magasin("change-ailleurs");
    let t = Arc::new(Trousseau::nouveau());
    let j = jeu(&m, &t);
    Operations::new(&m, &t)
        .proteger(&j.idees, MOT_DE_PASSE, false)
        .unwrap();
    let mut v = vue(&m, &t);
    v.rafraichir();
    assert!(t.est_ouvert(&j.idees), "rien n'a changé");
    Operations::new(&m, &Trousseau::nouveau())
        .changer_mot_de_passe(&j.idees, MOT_DE_PASSE, AUTRE)
        .unwrap();
    v.rafraichir();
    assert!(!t.est_ouvert(&j.idees), "encore ouvert avec l'ancienne clé");
}
