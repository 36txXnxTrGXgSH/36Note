//! FR-119 : F6 / Maj+F6 entre les panneaux, Alt+lettre pour les menus, infobulles des boutons à
//! icône. FR-120 : aucune touche de modification en trop. Notes inventées.

use std::sync::Arc;

use egui::{Key, Modifiers};
use note36_core::magasin::{Emplacement, Magasin};
use note36_core::operations::Operations;
use note36_core::trousseau::Trousseau;

use super::panneaux::{Panneau, voisin};
use super::*;
use crate::mode::Mode;
use crate::theme::Prereglage;

struct Dossier(std::path::PathBuf);

impl Drop for Dossier {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn magasin(nom: &str) -> (Dossier, Arc<Magasin>) {
    let chemin = std::env::temp_dir().join(format!("36note-test-vue-clavier-{nom}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&chemin);
    std::fs::create_dir_all(&chemin).unwrap();
    let (m, _) = Magasin::ouvrir(Emplacement::dans(&chemin)).unwrap();
    (Dossier(chemin), Arc::new(m))
}

/// Portefeuille « Voyages », sections « Italie » et « Japon », deux pages ouvertes dans la
/// première ; la page « Rome » est ouverte dans l'éditeur.
fn vue_ouverte(m: &Arc<Magasin>, t: &Arc<Trousseau>) -> VueComplete {
    let ops = Operations::new(m, t);
    let p = ops.creer_dossier(None, "Voyages", 2).unwrap();
    let s = ops.creer_dossier(Some(&p), "Italie", 3).unwrap();
    ops.creer_dossier(Some(&p), "Japon", 4).unwrap();
    let rome = ops.creer_note(Some(&s), "Rome", 0, Vec::new()).unwrap();
    ops.creer_note(Some(&s), "Naples", 0, Vec::new()).unwrap();
    let mut v = VueComplete::ouvrir(m, Arc::clone(t), || {});
    v.appliquer(Action::ChoisirPortefeuille(p));
    v.appliquer(Action::ChoisirPage(rome));
    v.rafraichir();
    v.suivre_editeur(std::time::Instant::now());
    v
}

fn touche(key: Key, modifiers: Modifiers) -> egui::Event {
    egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }
}

fn entree(events: Vec<egui::Event>, modifiers: Modifiers) -> egui::RawInput {
    egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1200.0, 700.0),
        )),
        events,
        modifiers,
        ..egui::RawInput::default()
    }
}

/// Panneau qui a le focus après l'image (d'après les rectangles notés par les panneaux).
fn panneau_du_focus(v: &mut VueComplete, ctx: &egui::Context) -> Option<Panneau> {
    if v.editeur.as_mut().is_some_and(|e| e.redaction_mut().a_le_focus()) {
        return Some(Panneau::Page);
    }
    ctx.memory(|m| m.focused())
        .and_then(|id| ctx.read_response(id))
        .and_then(|r| v.reperes.panneau_en(r.rect.center()))
}

#[test]
fn voisins_dans_l_ordre_des_panneaux() {
    use Panneau::*;
    let tous = [Portefeuilles, Sections, Pages, Page];
    assert_eq!(voisin(None, false, &tous), Some(Portefeuilles));
    assert_eq!(voisin(None, true, &tous), Some(Page));
    assert_eq!(voisin(Some(Portefeuilles), false, &tous), Some(Sections));
    assert_eq!(voisin(Some(Sections), false, &tous), Some(Pages));
    assert_eq!(voisin(Some(Pages), false, &tous), Some(Page));
    assert_eq!(
        voisin(Some(Page), false, &tous),
        Some(Portefeuilles),
        "on recommence"
    );
    assert_eq!(voisin(Some(Portefeuilles), true, &tous), Some(Page));
    assert_eq!(voisin(Some(Page), true, &tous), Some(Pages));
    // Panneaux absents (aucune page ouverte, aucun portefeuille) : sautés.
    let sans_page = [Pages, Portefeuilles, Sections];
    assert_eq!(voisin(Some(Pages), false, &sans_page), Some(Portefeuilles));
    assert_eq!(voisin(Some(Page), false, &sans_page), Some(Portefeuilles));
    assert_eq!(voisin(Some(Page), true, &sans_page), Some(Pages));
    assert_eq!(
        voisin(Some(Sections), false, &[Portefeuilles]),
        Some(Portefeuilles)
    );
    assert_eq!(voisin(Some(Sections), false, &[]), None);
}

/// F6 fait le tour portefeuilles → sections → pages → page → portefeuilles ; Maj+F6 en sens
/// inverse ; chaque panneau reçoit le focus sur l'élément ouvert.
#[test]
fn f6_et_maj_f6_passent_d_un_panneau_a_l_autre() {
    let (_d, m) = magasin("f6");
    let t = Arc::new(Trousseau::nouveau());
    let mut v = vue_ouverte(&m, &t);
    let theme = Prereglage::Sombre.theme(Mode::Complete);
    let ctx = egui::Context::default();
    let image = |v: &mut VueComplete, events: Vec<egui::Event>, modifiers: Modifiers| {
        let _ = ctx.run(entree(events, modifiers), |ctx| {
            v.afficher(ctx, &theme, &mut |_| {})
        });
    };
    image(&mut v, vec![], Modifiers::NONE);
    // L'éditeur prend le focus à l'ouverture de la page ; on part d'aucun focus.
    ctx.memory_mut(|mem| {
        if let Some(id) = mem.focused() {
            mem.surrender_focus(id);
        }
    });
    image(&mut v, vec![], Modifiers::NONE);
    let f6 = |v: &mut VueComplete, modifiers: Modifiers| {
        image(v, vec![touche(Key::F6, modifiers)], modifiers);
        // Une image de plus : le focus demandé s'applique, l'éditeur le prend en se dessinant.
        image(v, vec![], Modifiers::NONE);
        image(v, vec![], Modifiers::NONE);
        panneau_du_focus(v, &ctx)
    };
    let attendus = [
        Panneau::Portefeuilles,
        Panneau::Sections,
        Panneau::Pages,
        Panneau::Page,
        Panneau::Portefeuilles,
    ];
    for attendu in attendus {
        assert_eq!(f6(&mut v, Modifiers::NONE), Some(attendu));
    }
    for attendu in [Panneau::Page, Panneau::Pages, Panneau::Sections] {
        assert_eq!(f6(&mut v, Modifiers::SHIFT), Some(attendu));
    }
    // Sur l'onglet de la section ouverte : celui d'« Italie », pas celui de « Japon ».
    let onglet = ctx
        .memory(|mem| mem.focused())
        .and_then(|id| ctx.read_response(id))
        .map(|r| r.rect)
        .unwrap();
    let premier = v.reperes.cible(Panneau::Sections).unwrap();
    assert_eq!(ctx.read_response(premier).map(|r| r.rect), Some(onglet));
    // Une fenêtre ouverte garde le clavier : F6 ne change rien.
    v.appliquer(Action::DemanderNouveauPortefeuille);
    image(&mut v, vec![touche(Key::F6, Modifiers::NONE)], Modifiers::NONE);
    assert!(v.dialogue.is_some());
    v.tout_enregistrer();
    v.attendre_ecritures();
}

/// Textes peints pendant une image de la barre de titre de la vue complète.
fn textes_de_la_barre(
    v: &mut VueComplete,
    ctx: &egui::Context,
    events: Vec<egui::Event>,
    modifiers: Modifiers,
) -> String {
    let theme = Prereglage::Sombre.theme(Mode::Complete);
    let sortie = ctx.run(entree(events, modifiers), |ctx| {
        egui::TopBottomPanel::top("barre").show(ctx, |ui| {
            ui.horizontal(|ui| v.barre_titre(ui, &theme));
        });
    });
    let mut tout = String::new();
    for forme in &sortie.shapes {
        if let egui::Shape::Text(texte) = &forme.shape {
            tout.push_str(texte.galley.text());
            tout.push('\n');
        }
    }
    tout
}

/// Alt+F, Alt+M, Alt+A, Alt+E ouvrent le menu ☰ sur Fichier, Modifier, Affichage, Aide.
#[test]
fn alt_lettre_ouvre_les_menus_de_la_vue_complete() {
    let (_d, m) = magasin("alt");
    let t = Arc::new(Trousseau::nouveau());
    let mut v = vue_ouverte(&m, &t);
    // Un élément propre à chaque sous-menu.
    let cas = [
        (Key::F, "Rechercher partout…"),
        (Key::M, "Renommer la page…"),
        (Key::A, "Couleurs…"),
        (Key::E, "Nouveautés"),
    ];
    for (rang, (lettre, element)) in cas.into_iter().enumerate() {
        assert_eq!(MENUS[rang].1.logical_key, lettre);
        let ctx = egui::Context::default();
        let rien = textes_de_la_barre(&mut v, &ctx, vec![], Modifiers::NONE);
        assert!(!rien.contains(element), "{rien}");
        textes_de_la_barre(&mut v, &ctx, vec![touche(lettre, Modifiers::ALT)], Modifiers::ALT);
        let mut tout = String::new();
        for _ in 0..3 {
            tout = textes_de_la_barre(&mut v, &ctx, vec![], Modifiers::NONE);
        }
        assert!(tout.contains(element), "Alt+{lettre:?} : {tout}");
        for (autre, (_, absent)) in cas.iter().enumerate() {
            if autre != rang {
                assert!(
                    !tout.contains(absent),
                    "Alt+{lettre:?} n'ouvre qu'un sous-menu : {tout}"
                );
            }
        }
    }
    // AltGr (Ctrl+Alt sur un clavier français) n'ouvre rien : AltGr+E écrit « € ».
    let ctx = egui::Context::default();
    let altgr = Modifiers::CTRL.plus(Modifiers::ALT);
    textes_de_la_barre(&mut v, &ctx, vec![touche(Key::E, altgr)], altgr);
    let tout = textes_de_la_barre(&mut v, &ctx, vec![], Modifiers::NONE);
    assert!(!tout.contains("Nouveautés"), "{tout}");
    assert!(INFOBULLE_MENU.contains("Alt+F") && INFOBULLE_MENU.contains("Alt+E"));
}

/// FR-120 : Alt+Maj+lettre n'ouvre aucun menu (règle exacte du mode rapide, FR-108).
#[test]
fn alt_maj_lettre_n_ouvre_aucun_menu() {
    let (_d, m) = magasin("alt-maj");
    let t = Arc::new(Trousseau::nouveau());
    let mut v = vue_ouverte(&m, &t);
    let alt_maj = Modifiers::ALT.plus(Modifiers::SHIFT);
    for (lettre, element) in [(Key::F, "Rechercher partout…"), (Key::E, "Nouveautés")] {
        let ctx = egui::Context::default();
        textes_de_la_barre(&mut v, &ctx, vec![touche(lettre, alt_maj)], alt_maj);
        let mut tout = String::new();
        for _ in 0..3 {
            tout = textes_de_la_barre(&mut v, &ctx, vec![], Modifiers::NONE);
        }
        assert!(!tout.contains(element), "Alt+Maj+{lettre:?} : {tout}");
        assert!(v.sous_menu_a_ouvrir.is_none());
    }
}

/// FR-120 : Alt+F6, Ctrl+F6 et Alt+Maj+F6 ne changent pas de panneau ; F6 seul, oui.
#[test]
fn f6_avec_une_touche_en_trop_ne_change_pas_de_panneau() {
    let (_d, m) = magasin("f6-exact");
    let t = Arc::new(Trousseau::nouveau());
    let mut v = vue_ouverte(&m, &t);
    let theme = Prereglage::Sombre.theme(Mode::Complete);
    let ctx = egui::Context::default();
    let image = |v: &mut VueComplete, events: Vec<egui::Event>, modifiers: Modifiers| {
        let _ = ctx.run(entree(events, modifiers), |ctx| {
            v.afficher(ctx, &theme, &mut |_| {})
        });
    };
    image(&mut v, vec![], Modifiers::NONE);
    ctx.memory_mut(|mem| {
        if let Some(id) = mem.focused() {
            mem.surrender_focus(id);
        }
    });
    image(&mut v, vec![], Modifiers::NONE);
    let f6 = |v: &mut VueComplete, modifiers: Modifiers| {
        image(v, vec![touche(Key::F6, modifiers)], modifiers);
        image(v, vec![], Modifiers::NONE);
        image(v, vec![], Modifiers::NONE);
        panneau_du_focus(v, &ctx)
    };
    for en_trop in [
        Modifiers::ALT,
        Modifiers::CTRL,
        Modifiers::ALT.plus(Modifiers::SHIFT),
        Modifiers::CTRL.plus(Modifiers::SHIFT),
    ] {
        assert_eq!(f6(&mut v, en_trop), None, "{en_trop:?}+F6");
    }
    assert_eq!(f6(&mut v, Modifiers::NONE), Some(Panneau::Portefeuilles));
    // Depuis un panneau : Ctrl+Maj+F6 ne vaut pas Maj+F6.
    assert_eq!(
        f6(&mut v, Modifiers::CTRL.plus(Modifiers::SHIFT)),
        Some(Panneau::Portefeuilles)
    );
    v.tout_enregistrer();
    v.attendre_ecritures();
}

/// Chaque bouton à icône de la vue complète (glyphe sans lettre : ☰, «, », + ; croix peinte
/// `icones::bouton_croix`, dont l'infobulle est un paramètre obligatoire, FR-125) a une
/// infobulle, et les pastilles de couleur portent le nom de leur teinte.
#[test]
fn infobulle_sur_chaque_bouton_a_icone() {
    let sources = [
        ("mod.rs", include_str!("mod.rs")),
        ("edition.rs", include_str!("edition.rs")),
        ("organisation.rs", include_str!("organisation.rs")),
        ("pages.rs", include_str!("pages.rs")),
        ("portefeuilles.rs", include_str!("portefeuilles.rs")),
        ("protection.rs", include_str!("protection.rs")),
        ("sections.rs", include_str!("sections.rs")),
        ("etat.rs", include_str!("etat.rs")),
    ];
    let debuts = [
        "Button::new(RichText::new(\"",
        "small_button(\"",
        "menu_button(RichText::new(\"",
    ];
    let mut vus = 0;
    for (nom, source) in sources {
        vus += source.matches("icones::bouton_croix(").count();
        for debut in debuts {
            let mut reste = source;
            while let Some(i) = reste.find(debut) {
                let apres = &reste[i + debut.len()..];
                let texte = apres.split('"').next().unwrap_or_default();
                reste = apres;
                if texte.chars().any(char::is_alphanumeric) {
                    continue;
                }
                vus += 1;
                // L'infobulle suit dans la même instruction ou la suivante.
                let suite: String = apres.chars().take(700).collect();
                assert!(
                    suite.contains("hover_text("),
                    "{nom} : bouton « {texte} » sans infobulle"
                );
            }
        }
    }
    assert!(vus >= 5, "boutons à icône trouvés : {vus}");
    let grille = include_str!("mod.rs");
    let grille = &grille[grille.find("fn grille_couleurs").unwrap()..];
    assert!(grille[..1200].contains("NOMS_TEINTES"));
    assert_eq!(crate::redaction::ruban::NOMS_TEINTES.len(), PALETTE.len());
}
