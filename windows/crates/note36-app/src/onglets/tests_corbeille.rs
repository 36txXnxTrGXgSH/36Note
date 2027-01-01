//! Tests de la fenêtre « Corbeille » (FR-046) et de ses demandes au fil d'écriture.

use std::sync::Arc;
use std::time::Duration;

use note36_core::chiffrement::creer_verrou;
use note36_core::corbeille::{Corbeille, Origine, ResumeEntree};
use note36_core::donnees_pc::MetaPc;
use note36_core::magasin::{Emplacement, ErreurMagasin, Magasin};
use note36_core::modele::{Item, ItemType};
use note36_core::operations::Operations;
use note36_core::trousseau::Trousseau;

use super::corbeille::{
    ActionCorbeille, DEFINITIVE, EcranCorbeille, details, libelle_origine, nombre_elements,
    question_vider_tout,
};
use super::ecrivain::{Demande, Reponse, executer};
use super::session::SessionRapide;

struct Dossier(std::path::PathBuf);

impl Drop for Dossier {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn magasin(nom: &str) -> (Dossier, Arc<Magasin>) {
    let chemin = std::env::temp_dir().join(format!("36note-test-corbeille-app-{nom}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&chemin);
    std::fs::create_dir_all(&chemin).unwrap();
    let (m, _) = Magasin::ouvrir(Emplacement::dans(&chemin)).unwrap();
    (Dossier(chemin), Arc::new(m))
}

fn attendre(s: &mut SessionRapide, m: &Magasin) {
    assert!(
        s.attendre_ecritures(m, Duration::from_secs(10)),
        "écritures sans réponse"
    );
}

fn resume(id: &str, titre: &str, protege: bool) -> ResumeEntree {
    ResumeEntree {
        id_entree: id.into(),
        titre: titre.into(),
        supprime_le: 1_700_000_000_000,
        origine: Origine::Ia,
        nombre: 3,
        protege,
    }
}

#[test]
fn libelles_de_la_liste() {
    assert_eq!(libelle_origine(Origine::Application), "Vous");
    assert_eq!(libelle_origine(Origine::Ia), "IA");
    assert_eq!(libelle_origine(Origine::Synchro), "Synchronisation");
    assert_eq!(nombre_elements(1), "1 élément");
    assert_eq!(nombre_elements(4), "4 éléments");
    assert_eq!(question_vider_tout(2), "Vider la corbeille (2 éléments) ?");
    assert_eq!(DEFINITIVE, "Cette action est définitive.");
    // 1 700 000 000 000 ms = 14/11/2023 22:13 UTC, 23:13 à Paris.
    assert_eq!(
        details(&resume("e", "x", false)),
        "14/11/2023 23:13 · IA · 3 éléments"
    );
}

#[test]
fn ecran_ouvert_ferme_et_liste_recue() {
    let mut ecran = EcranCorbeille::default();
    assert!(!ecran.est_ouvert());
    ecran.ouvrir(None);
    assert!(ecran.est_ouvert());
    assert!(ecran.entrees().is_empty(), "lecture en cours");
    ecran.recevoir(Ok(vec![
        resume("a", "Courses", false),
        resume("b", "Coffre", true),
    ]));
    assert_eq!(ecran.entrees().len(), 2);
    ecran.recevoir(Err("illisible".into()));
    assert_eq!(ecran.entrees().len(), 2, "la liste connue reste");
    assert!(ecran.erreur.as_deref().unwrap().contains("illisible"));
    ecran.fermer();
    assert!(!ecran.est_ouvert());
    assert!(ecran.erreur.is_none());
}

/// Une fenêtre rendue sans clic ne demande rien.
#[test]
fn affichage_sans_clic_ne_rend_aucune_action() {
    let ctx = egui::Context::default();
    let mut ecran = EcranCorbeille::default();
    ecran.ouvrir(None);
    ecran.recevoir(Ok(vec![resume("a", "Courses", false)]));
    let theme = crate::theme::Prereglage::Sombre.theme(crate::mode::Mode::Rapide);
    let mut actions = Vec::new();
    let _ = ctx.run(egui::RawInput::default(), |ctx| {
        actions = ecran.afficher(ctx, &theme);
    });
    assert!(actions.is_empty());
    assert!(ecran.est_ouvert());
}

fn note(id: &str) -> Item {
    Item {
        id: id.into(),
        title: format!("Note {id}"),
        ..Item::default()
    }
}

fn poser(m: &Magasin, items: Vec<Item>) {
    m.modifier(|base| {
        base.extend(items);
        Ok::<_, ErreurMagasin>(())
    })
    .unwrap();
}

/// Restaurer passe par le fil d'écriture et oublie les métadonnées PC des éléments revenus
/// (D-024) ; supprimer nettoie `meta-pc.json`.
#[test]
fn restaurer_oublie_meta_pc_et_supprimer_le_nettoie() {
    let (_d, m) = magasin("meta");
    let t = Trousseau::nouveau();
    poser(&m, vec![note("p1"), note("p2")]);
    m.modifier_fichier(|meta: &mut MetaPc| {
        meta.pages_meres.insert("p2".into(), "p1".into());
        Ok::<_, ErreurMagasin>(())
    })
    .unwrap();
    let Reponse::Supprimee { issue, .. } = executer(&m, &t, Demande::Supprimer { id: "p1".into() }) else {
        panic!("réponse inattendue");
    };
    assert_eq!(issue, Ok(None));
    assert!(
        m.lire_fichier::<MetaPc>().unwrap().valeur.pages_meres.is_empty(),
        "relation vers un élément parti retirée"
    );
    // Une relation réapparue (autre fenêtre) qui cite l'élément restauré est oubliée.
    m.modifier_fichier(|meta: &mut MetaPc| {
        meta.pages_meres.insert("p1".into(), "p2".into());
        Ok::<_, ErreurMagasin>(())
    })
    .unwrap();
    let Reponse::Corbeille(Ok(liste)) = executer(&m, &t, Demande::ListerCorbeille) else {
        panic!("liste attendue");
    };
    assert_eq!(liste.len(), 1);
    assert_eq!(liste[0].origine, Origine::Application);
    let id_entree = liste[0].id_entree.clone();
    let Reponse::Restauree { issue, .. } = executer(&m, &t, Demande::Restaurer { id_entree }) else {
        panic!("réponse inattendue");
    };
    assert_eq!(issue, Ok(vec!["p1".to_owned()]));
    assert!(m.lire().unwrap().iter().any(|i| i.id == "p1"));
    assert!(m.lire_fichier::<MetaPc>().unwrap().valeur.pages_meres.is_empty());
}

/// D-031 : un élément d'un coffre disparu n'est pas restauré, la raison est claire et l'entrée
/// reste.
#[test]
fn restauration_refusee_sans_le_dossier_protege_d_origine() {
    let (_d, m) = magasin("d031");
    let t = Trousseau::nouveau();
    let (verrou, cle) = creer_verrou("mot-de-passe-invente").unwrap();
    let coffre = Item {
        id: "coffre".into(),
        title: "Coffre".into(),
        genre: ItemType::Folder,
        lock: Some(verrou),
        ..Item::default()
    };
    poser(&m, vec![coffre]);
    t.ouvrir("coffre", cle);
    let ops = Operations::new(&m, &t);
    let id = ops.creer_note(Some("coffre"), "Secret", 0, Vec::new()).unwrap();
    ops.supprimer(&id, Origine::Application).unwrap();
    ops.supprimer("coffre", Origine::Application).unwrap();
    let entree_note = ops
        .lister_corbeille()
        .unwrap()
        .into_iter()
        .find(|e| e.titre == "Secret")
        .unwrap();
    assert!(entree_note.protege, "titre seulement");
    let Reponse::Restauree { issue, .. } = executer(
        &m,
        &t,
        Demande::Restaurer {
            id_entree: entree_note.id_entree.clone(),
        },
    ) else {
        panic!("réponse inattendue");
    };
    assert_eq!(
        issue,
        Err("Restaurez d'abord le dossier protégé d'origine".to_owned())
    );
    assert_eq!(m.lire_fichier::<Corbeille>().unwrap().valeur.entrees.len(), 2);
}

#[test]
fn vider_une_entree_puis_tout() {
    let (_d, m) = magasin("vider");
    let t = Trousseau::nouveau();
    poser(&m, vec![note("a"), note("b"), note("c")]);
    let ops = Operations::new(&m, &t);
    let premiere = ops.supprimer("a", Origine::Application).unwrap().id_entree;
    ops.supprimer("b", Origine::Ia).unwrap();
    ops.supprimer("c", Origine::Synchro).unwrap();
    let Reponse::Videe { issue } = executer(
        &m,
        &t,
        Demande::Vider {
            id_entree: Some(premiere),
        },
    ) else {
        panic!("réponse inattendue");
    };
    assert_eq!(issue, Ok(1));
    let Reponse::Videe { issue } = executer(&m, &t, Demande::Vider { id_entree: None }) else {
        panic!("réponse inattendue");
    };
    assert_eq!(issue, Ok(2));
    assert!(ops.lister_corbeille().unwrap().is_empty());
}

/// Restaurer une note rapide la rouvre en onglet ; la liste est relue.
#[test]
fn restaurer_une_note_rapide_la_rouvre_en_onglet() {
    let (_d, m) = magasin("rouvrir");
    let mut s = SessionRapide::ouvrir(&m, || {}).unwrap();
    let id = s.onglets.id_actif().unwrap().to_owned();
    s.supprimer_note(0);
    attendre(&mut s, &m);
    assert!(s.onglets.is_empty());
    s.ouvrir_corbeille(&m, || {});
    attendre(&mut s, &m);
    assert_eq!(s.corbeille.entrees().len(), 1);
    let id_entree = s.corbeille.entrees()[0].id_entree.clone();
    s.agir_corbeille(ActionCorbeille::Restaurer(id_entree));
    attendre(&mut s, &m);
    assert_eq!(
        s.onglets.id_actif(),
        Some(id.as_str()),
        "rouverte au premier plan"
    );
    assert!(s.corbeille.erreur.is_none());
    assert!(s.corbeille.message.is_some());
    assert!(s.corbeille.entrees().is_empty(), "liste relue");
    assert_eq!(s.corbeille.en_cours, 0);
}

/// Une suppression faite ailleurs (l'IA) pendant que la fenêtre est ouverte est vue par la
/// veille de `corbeille.json`.
#[test]
fn liste_rafraichie_si_l_ia_supprime() {
    let (_d, m) = magasin("direct");
    let t = Trousseau::nouveau();
    poser(&m, vec![note("x")]);
    let mut s = SessionRapide::ouvrir(&m, || {}).unwrap();
    s.ouvrir_corbeille(&m, || {});
    attendre(&mut s, &m);
    let avant = s.corbeille.entrees().len();
    let (autre, _) = Magasin::ouvrir(m.emplacement().clone()).unwrap();
    Operations::new(&autre, &t).supprimer("x", Origine::Ia).unwrap();
    let debut = std::time::Instant::now();
    while !s.corbeille.a_change() {
        assert!(debut.elapsed() < Duration::from_secs(2), "changement non vu");
        std::thread::sleep(Duration::from_millis(20));
    }
    let ctx = egui::Context::default();
    let theme = crate::theme::Prereglage::Sombre.theme(crate::mode::Mode::Rapide);
    // `a_change` a déjà consommé le drapeau : on relit comme le ferait l'image suivante.
    s.relire_corbeille();
    let _ = ctx.run(egui::RawInput::default(), |ctx| s.afficher_corbeille(ctx, &theme));
    attendre(&mut s, &m);
    assert_eq!(s.corbeille.entrees().len(), avant + 1);
    assert_eq!(s.corbeille.entrees()[0].origine, Origine::Ia);
}

// --- FR-093 : avertissement gardé, Échap seulement avec le focus ---

/// L'avertissement reçu fenêtre fermée (corbeille illisible remise à zéro lors d'une
/// suppression) est encore là quand la fenêtre s'ouvre.
#[test]
fn avertissement_garde_a_l_ouverture() {
    let mut ecran = EcranCorbeille::default();
    ecran.avertissement = Some("corbeille illisible, recommencée (copie gardée)".into());
    ecran.ouvrir(None);
    assert!(ecran.est_ouvert());
    assert_eq!(
        ecran.avertissement.as_deref(),
        Some("corbeille illisible, recommencée (copie gardée)")
    );
    ecran.fermer();
    ecran.ouvrir(None);
    assert!(ecran.avertissement.is_none(), "vu une fois, puis oublié");
}

/// Une image : la fenêtre et, derrière elle, un champ « note » qui peut prendre le clavier.
pub(super) fn image_avec_note(
    ctx: &egui::Context,
    evenements: Vec<egui::Event>,
    focus_note: bool,
    fenetre: &mut dyn FnMut(&egui::Context),
) {
    let entree = egui::RawInput {
        events: evenements,
        ..egui::RawInput::default()
    };
    let _ = ctx.run(entree, |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            let id = egui::Id::new("note-inventee");
            let rect = egui::Rect::from_min_size(ui.min_rect().min, egui::vec2(200.0, 100.0));
            let _ = ui.interact(rect, id, egui::Sense::click());
            if focus_note {
                ui.memory_mut(|m| m.request_focus(id));
            }
        });
        fenetre(ctx);
    });
}

pub(super) fn echap() -> egui::Event {
    egui::Event::Key {
        key: egui::Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    }
}

#[test]
fn echap_ferme_la_corbeille_seulement_avec_le_focus() {
    let theme = crate::theme::Prereglage::Sombre.theme(crate::mode::Mode::Rapide);
    // Ouverte : le focus lui est donné, Échap la ferme.
    let ctx = egui::Context::default();
    let mut ecran = EcranCorbeille::default();
    ecran.ouvrir(None);
    ecran.recevoir(Ok(vec![resume("a", "Courses", false)]));
    let mut dessiner = |ctx: &egui::Context| {
        let _ = ecran.afficher(ctx, &theme);
    };
    image_avec_note(&ctx, vec![], false, &mut dessiner);
    image_avec_note(&ctx, vec![], false, &mut dessiner);
    image_avec_note(&ctx, vec![echap()], false, &mut dessiner);
    assert!(!ecran.est_ouvert(), "fermée par Échap");

    // La note a repris le clavier : Échap ne ferme pas la fenêtre.
    let ctx = egui::Context::default();
    let mut ecran = EcranCorbeille::default();
    ecran.ouvrir(None);
    let mut dessiner = |ctx: &egui::Context| {
        let _ = ecran.afficher(ctx, &theme);
    };
    image_avec_note(&ctx, vec![], false, &mut dessiner);
    image_avec_note(&ctx, vec![], true, &mut dessiner);
    image_avec_note(&ctx, vec![], false, &mut dessiner);
    image_avec_note(&ctx, vec![echap()], false, &mut dessiner);
    assert!(ecran.est_ouvert(), "Échap tapé dans la note");
}

#[test]
fn echap_ferme_les_modifications_ia_seulement_avec_le_focus() {
    use super::modifications_ia::EcranModificationsIa;
    let theme = crate::theme::Prereglage::Sombre.theme(crate::mode::Mode::Rapide);
    for (note_au_clavier, reste_ouverte) in [(false, false), (true, true)] {
        let ctx = egui::Context::default();
        let mut ecran = EcranModificationsIa::default();
        ecran.ouvrir(None);
        let mut dessiner = |ctx: &egui::Context| {
            let _ = ecran.afficher(ctx, &theme, &[], None, 0);
        };
        image_avec_note(&ctx, vec![], false, &mut dessiner);
        image_avec_note(&ctx, vec![], note_au_clavier, &mut dessiner);
        image_avec_note(&ctx, vec![], false, &mut dessiner);
        image_avec_note(&ctx, vec![echap()], false, &mut dessiner);
        assert_eq!(
            ecran.est_ouvert(),
            reste_ouverte,
            "note au clavier : {note_au_clavier}"
        );
    }
}

/// « Vider la corbeille » annonce les éléments effacés pour de bon, pas les lignes de la liste :
/// un dossier de notes n'est qu'une ligne.
#[test]
fn vider_la_corbeille_compte_les_elements() {
    let ctx = egui::Context::default();
    let mut ecran = EcranCorbeille::default();
    ecran.ouvrir(None);
    ecran.recevoir(Ok(vec![
        resume("a", "Dossier", false),
        resume("b", "Note", false),
    ]));
    let theme = crate::theme::Prereglage::Sombre.theme(crate::mode::Mode::Rapide);
    let mut image = |evenements: Vec<egui::Event>| {
        let entree = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(900.0, 700.0),
            )),
            events: evenements,
            ..egui::RawInput::default()
        };
        let rendu = ctx.run(entree, |ctx| {
            ecran.afficher(ctx, &theme);
        });
        rendu
            .shapes
            .iter()
            .filter_map(|forme| match &forme.shape {
                egui::Shape::Text(t) => Some((t.galley.text().to_owned(), t.visual_bounding_rect().center())),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    for _ in 0..3 {
        image(Vec::new());
    }
    let centre = image(Vec::new())
        .into_iter()
        .find(|(t, _)| t == "Vider la corbeille")
        .expect("bouton « Vider la corbeille »")
        .1;
    let appui = |pressed| egui::Event::PointerButton {
        pos: centre,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    image(vec![egui::Event::PointerMoved(centre)]);
    image(vec![appui(true)]);
    image(vec![appui(false)]);
    image(Vec::new());
    let textes: Vec<String> = image(Vec::new()).into_iter().map(|(t, _)| t).collect();
    assert!(textes.contains(&question_vider_tout(6)), "question : {textes:?}");
}
