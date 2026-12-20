use std::time::{Duration, Instant};

use egui::{Event, Modifiers, PointerButton, Pos2, RawInput, Rect, vec2};
use serde_json::json;

use super::*;
use crate::theme::{ReglagesThemes, couleur_depuis_hex};

fn hex(texte: &str) -> Color32 {
    couleur_depuis_hex(texte).unwrap()
}

fn ouvert(interface: Mode) -> EcranCouleurs {
    let mut ecran = EcranCouleurs::default();
    ecran.ouvrir(interface, &ReglagesThemes::default());
    ecran
}

#[test]
fn ouvrir_sur_l_interface_affichee() {
    let mut ecran = EcranCouleurs::default();
    assert!(!ecran.est_ouvert());
    let (reglages, _) = ReglagesThemes::depuis_valeur(&json!({ "rapide": { "prereglage": "sepia" } }));
    ecran.ouvrir(Mode::Rapide, &reglages);
    assert!(ecran.est_ouvert());
    assert_eq!(ecran.interface, Mode::Rapide);
    assert_eq!(ecran.prereglage(), Prereglage::Sepia);
    assert_eq!(ecran.theme(), Prereglage::Sepia.theme(Mode::Rapide));
    ecran.choisir_interface(Mode::Complete);
    assert_eq!(ecran.prereglage(), Prereglage::Sombre);
}

#[test]
fn changer_une_couleur_puis_la_retablir() {
    let t = Instant::now();
    let mut ecran = ouvert(Mode::Rapide);
    ecran.fixer_couleur(Jeton::Fond, hex("#202830"), t);
    assert!(ecran.est_personnalisee(Jeton::Fond));
    assert_eq!(ecran.theme().fond, hex("#202830"));
    assert_eq!(ecran.reglages().rapide.surcharges["fond"], "#202830");
    // L'autre interface n'est pas touchée.
    assert!(ecran.reglages().complete.surcharges.is_empty());
    // Une couleur translucide arrive opaque.
    ecran.fixer_couleur(Jeton::Accent, hex("#0a141e").gamma_multiply(0.5), t);
    assert!(ecran.theme().accent.is_opaque());
    assert_eq!(ecran.nombre_personnalisees(), 2);

    ecran.retablir_couleur(Jeton::Fond, t);
    assert!(!ecran.est_personnalisee(Jeton::Fond));
    assert_eq!(ecran.theme().fond, Prereglage::Sombre.theme(Mode::Rapide).fond);
}

#[test]
fn retablir_le_prereglage_efface_les_surcharges_de_cette_interface() {
    let t = Instant::now();
    let mut ecran = ouvert(Mode::Complete);
    ecran.fixer_couleur(Jeton::Texte, hex("#ffffff"), t);
    ecran.choisir_interface(Mode::Rapide);
    ecran.fixer_couleur(Jeton::Texte, hex("#eeeeee"), t);
    ecran.retablir_prereglage(t);
    assert_eq!(ecran.nombre_personnalisees(), 0);
    assert_eq!(ecran.theme(), Prereglage::Sombre.theme(Mode::Rapide));
    // La vue complète garde la sienne.
    assert_eq!(ecran.reglages().complete.surcharges["texte"], "#ffffff");
}

#[test]
fn changer_de_prereglage() {
    let t = Instant::now();
    let mut ecran = ouvert(Mode::Rapide);
    ecran.fixer_couleur(Jeton::Fond, hex("#000000"), t);
    ecran.choisir_prereglage(Prereglage::Clair, t);
    assert_eq!(ecran.prereglage(), Prereglage::Clair);
    assert_eq!(
        ecran.nombre_personnalisees(),
        0,
        "les couleurs de l'ancien préréglage partent"
    );
    assert_eq!(ecran.theme(), Prereglage::Clair.theme(Mode::Rapide));
    assert_eq!(ecran.reglages().rapide.prereglage, "clair");
}

#[test]
fn enregistrement_apres_un_moment_de_calme() {
    let t = Instant::now();
    let mut ecran = ouvert(Mode::Rapide);
    assert!(!ecran.a_enregistrer(t + Duration::from_secs(5)), "rien à écrire");
    ecran.fixer_couleur(Jeton::Fond, hex("#111111"), t);
    ecran.fixer_couleur(Jeton::Fond, hex("#121212"), t + Duration::from_millis(100));
    assert!(!ecran.a_enregistrer(t + Duration::from_millis(300)));
    assert!(ecran.a_enregistrer(t + Duration::from_millis(400)));
    assert!(
        !ecran.a_enregistrer(t + Duration::from_millis(900)),
        "une seule écriture"
    );
    // Fermer écrit ce qui restait.
    ecran.fixer_couleur(Jeton::Fond, hex("#131313"), t + Duration::from_secs(1));
    assert!(ecran.fermer());
    assert!(!ecran.est_ouvert());
}

#[test]
fn rechargement_exterieur_sauf_changement_en_attente() {
    let t = Instant::now();
    let mut ecran = ouvert(Mode::Rapide);
    let (autre, _) = ReglagesThemes::depuis_valeur(&json!({ "rapide": { "prereglage": "nuitBleue" } }));
    ecran.recharger(&autre);
    assert_eq!(ecran.prereglage(), Prereglage::NuitBleue);
    ecran.fixer_couleur(Jeton::Fond, hex("#010101"), t);
    ecran.recharger(&ReglagesThemes::default());
    assert_eq!(
        ecran.theme().fond,
        hex("#010101"),
        "le changement local l'emporte"
    );
}

#[test]
fn avertissements_a_cote_de_chaque_couleur_en_cause() {
    let t = Instant::now();
    let mut ecran = ouvert(Mode::Rapide);
    for j in Jeton::TOUS {
        assert!(ecran.avertissements_de(j).is_empty(), "{j:?}");
    }
    // Texte secondaire presque comme le fond : signalé sur la ligne du texte secondaire et sur
    // celles des fonds concernés, pas ailleurs.
    ecran.fixer_couleur(Jeton::TexteSecondaire, hex("#2a2e38"), t);
    let a = ecran.avertissements_de(Jeton::TexteSecondaire);
    assert_eq!(a.len(), 2, "{a:?}");
    assert!(a[0].starts_with("⚠ Contraste 1,"), "{}", a[0]);
    assert!(a[0].contains("sous le minimum conseillé de 4,5:1"));
    assert!(a[0].contains("« Fond »"));
    assert_eq!(ecran.avertissements_de(Jeton::Fond).len(), 1);
    assert_eq!(ecran.avertissements_de(Jeton::FondColonne).len(), 1);
    assert!(ecran.avertissements_de(Jeton::Accent).is_empty());
    // L'enregistrement reste permis.
    assert!(ecran.a_enregistrer(t + DELAI_ENREGISTREMENT));
}

fn image(
    ctx: &egui::Context,
    ecran: &mut EcranCouleurs,
    evenements: Vec<Event>,
    maintenant: Instant,
) -> Sortie {
    let entree = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 900.0))),
        events: evenements,
        ..Default::default()
    };
    let mut sortie = Sortie::default();
    let _ = ctx.run(entree, |ctx| sortie = ecran.afficher(ctx, maintenant));
    sortie
}

/// Rendu dans un contexte egui sans fenêtre système (fenêtre interne) : les deux interfaces,
/// avec une couleur en défaut, sans panique ; la fermeture par le bouton « Fermer » écrit ce qui
/// restait.
#[test]
fn rendu_et_fermeture() {
    let ctx = egui::Context::default();
    ctx.set_embed_viewports(true);
    crate::theme::appliquer(&Prereglage::Sombre.theme(Mode::Rapide), &ctx);
    let t = Instant::now();
    let mut ecran = EcranCouleurs::default();
    assert_eq!(
        image(&ctx, &mut ecran, vec![], t),
        Sortie::default(),
        "fermé : rien"
    );

    ecran.ouvrir(Mode::Complete, &ReglagesThemes::default());
    image(&ctx, &mut ecran, vec![], t);
    ecran.choisir_interface(Mode::Rapide);
    ecran.fixer_couleur(Jeton::MargeTexte, hex("#1b1e24"), t);
    let sortie = image(&ctx, &mut ecran, vec![], t);
    assert!(sortie.modifie && !sortie.enregistrer);
    let sortie = image(&ctx, &mut ecran, vec![], t + DELAI_ENREGISTREMENT);
    assert!(sortie.enregistrer);

    // Le bouton « Fermer » de l'écran.
    ecran.fixer_couleur(Jeton::MargeTexte, hex("#1c1f25"), t + Duration::from_secs(2));
    for _ in 0..3 {
        image(&ctx, &mut ecran, vec![], t + Duration::from_secs(2));
    }
    let p = ecran.rect_fermer.expect("bouton Fermer").center();
    let clic = vec![
        Event::PointerMoved(p),
        Event::PointerButton {
            pos: p,
            button: PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::NONE,
        },
        Event::PointerButton {
            pos: p,
            button: PointerButton::Primary,
            pressed: false,
            modifiers: Modifiers::NONE,
        },
    ];
    let sortie = image(&ctx, &mut ecran, clic, t + Duration::from_secs(2));
    assert!(!ecran.est_ouvert());
    assert!(sortie.enregistrer, "la fermeture écrit le changement en attente");
}

#[test]
fn raccourci_ctrl_maj_k() {
    assert_eq!(RACCOURCI.logical_key, Key::K);
    assert_eq!(RACCOURCI.modifiers, Modifiers::COMMAND | Modifiers::SHIFT);
    assert_eq!(RACCOURCI_TEXTE, "Ctrl+Maj+K");
}

#[test]
fn apercu_des_deux_interfaces() {
    // La miniature se dessine pour chaque préréglage et chaque interface.
    let ctx = egui::Context::default();
    for p in Prereglage::TOUS {
        for mode in Mode::TOUS {
            let _ = ctx.run(RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| apercu::dessiner(ui, &p.theme(mode), mode));
            });
        }
    }
}

fn clic(p: Pos2) -> Vec<Event> {
    vec![
        Event::PointerMoved(p),
        Event::PointerButton {
            pos: p,
            button: PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::NONE,
        },
        Event::PointerButton {
            pos: p,
            button: PointerButton::Primary,
            pressed: false,
            modifiers: Modifiers::NONE,
        },
    ]
}

/// FR-134 : la teinte essayée se voit tout de suite (thème de l'écran et aperçu de la fenêtre
/// principale) mais n'est enregistrée qu'à la validation ; « Annuler » rend l'ancienne.
#[test]
fn teinte_essayee_enregistree_seulement_a_la_validation() {
    let t = Instant::now();
    let mut ecran = ouvert(Mode::Complete);
    ecran.choisir_prereglage(Prereglage::Ocean, t);
    assert!(ecran.a_enregistrer(t + DELAI_ENREGISTREMENT));
    assert_eq!(ecran.teinte(), Prereglage::Ocean.teinte_par_defaut());

    ecran.essayer_teinte(120);
    assert!(ecran.teinte_a_l_essai());
    assert_eq!(ecran.teinte(), Some(120));
    assert_eq!(
        ecran.theme(),
        Prereglage::Ocean.theme_teinte(Mode::Complete, Some(120)),
        "aperçu en direct"
    );
    assert_eq!(ecran.reglages_apercu().complete.teinte(), Some(120));
    assert_eq!(ecran.reglages().complete.teinte(), None, "rien d'enregistré");
    assert!(!ecran.a_enregistrer(t + Duration::from_secs(10)), "rien à écrire");

    ecran.annuler_teinte();
    assert_eq!(ecran.teinte(), Prereglage::Ocean.teinte_par_defaut());
    assert_eq!(ecran.theme(), Prereglage::Ocean.theme(Mode::Complete));

    ecran.essayer_teinte(300);
    let v = t + Duration::from_secs(20);
    ecran.valider_teinte(v);
    assert!(!ecran.teinte_a_l_essai());
    assert_eq!(ecran.reglages().complete.teinte(), Some(300));
    assert_eq!(ecran.reglages().en_valeur()["complete"]["teinte"], 300);
    assert!(
        ecran.a_enregistrer(v + DELAI_ENREGISTREMENT),
        "écrite après validation"
    );
    // Les couleurs personnalisées restent applicables par-dessus.
    ecran.fixer_couleur(Jeton::Texte, hex("#ffffff"), v);
    let theme = ecran.theme();
    assert_eq!(theme.texte, hex("#ffffff"));
    assert_eq!(
        theme.accent,
        Prereglage::Ocean.theme_teinte(Mode::Complete, Some(300)).accent
    );
}

/// Fermer l'écran ou changer d'interface abandonne la teinte à l'essai ; la fenêtre principale
/// est prévenue (aperçu à rétablir) sans rien écrire.
#[test]
fn teinte_a_l_essai_abandonnee_a_la_fermeture() {
    let ctx = egui::Context::default();
    ctx.set_embed_viewports(true);
    let t = Instant::now();
    let (reglages, _) = ReglagesThemes::depuis_valeur(&json!({ "rapide": { "prereglage": "neon" } }));
    let mut ecran = EcranCouleurs::default();
    ecran.ouvrir(Mode::Rapide, &reglages);
    image(&ctx, &mut ecran, vec![], t);
    ecran.essayer_teinte(42);
    let sortie = image(&ctx, &mut ecran, vec![], t);
    assert!(
        sortie.modifie && !sortie.enregistrer,
        "aperçu changé, rien à écrire"
    );
    ecran.choisir_interface(Mode::Complete);
    assert!(!ecran.teinte_a_l_essai());
    ecran.choisir_interface(Mode::Rapide);
    ecran.essayer_teinte(42);
    assert!(!ecran.fermer(), "rien à écrire");
    assert!(!ecran.teinte_a_l_essai());
    assert_eq!(ecran.reglages().rapide.teinte(), None);
    // Un thème d'origine n'a pas de teinte.
    ecran.ouvrir(Mode::Rapide, &ReglagesThemes::default());
    ecran.essayer_teinte(42);
    assert!(!ecran.teinte_a_l_essai());
    assert_eq!(ecran.teinte(), None);
}

/// Changer de thème oublie la teinte choisie pour l'ancien.
#[test]
fn changer_de_theme_oublie_la_teinte() {
    let t = Instant::now();
    let mut ecran = ouvert(Mode::Rapide);
    ecran.choisir_prereglage(Prereglage::Neon, t);
    ecran.essayer_teinte(10);
    ecran.valider_teinte(t);
    assert_eq!(ecran.reglages().rapide.teinte(), Some(10));
    ecran.essayer_teinte(20);
    ecran.choisir_prereglage(Prereglage::Pastel, t);
    assert_eq!(ecran.reglages().rapide.teinte(), None);
    assert!(!ecran.teinte_a_l_essai());
    assert_eq!(ecran.theme(), Prereglage::Pastel.theme(Mode::Rapide));
}

/// La grille montre une vignette par thème, dans l'ordre des catégories, et un clic sur une
/// vignette choisit le thème.
#[test]
fn grille_des_vignettes_et_clic() {
    let ctx = egui::Context::default();
    ctx.set_embed_viewports(true);
    crate::theme::appliquer(&Prereglage::Sombre.theme(Mode::Complete), &ctx);
    let t = Instant::now();
    for mode in Mode::TOUS {
        let mut ecran = EcranCouleurs::default();
        ecran.ouvrir(mode, &ReglagesThemes::default());
        for _ in 0..3 {
            image(&ctx, &mut ecran, vec![], t);
        }
        let ordre: Vec<_> = ecran.rects_vignettes.iter().map(|(p, _)| *p).collect();
        assert_eq!(ordre, Prereglage::TOUS.to_vec(), "{mode:?}");
        let (_, rect) = ecran.rects_vignettes[4];
        assert_eq!(ecran.rects_vignettes[4].0, Prereglage::Graphite);
        let sortie = image(&ctx, &mut ecran, clic(rect.center()), t);
        assert_eq!(ecran.prereglage(), Prereglage::Graphite, "{mode:?}");
        assert!(sortie.modifie);
    }
}

/// La barre des teintes : un clic au tiers vise 120°, et ses bandes sont peintes avec l'accent
/// réellement calculé.
#[test]
fn barre_des_teintes() {
    let ctx = egui::Context::default();
    let ambiance = Prereglage::Neon.ambiance().unwrap();
    let cadre = |evenements: Vec<Event>| {
        let entree = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800.0, 200.0))),
            events: evenements,
            ..Default::default()
        };
        let (mut rect, mut visee) = (None, None);
        let sortie = ctx.run(entree, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let (r, v) = apercu::barre_teintes(ui, &ambiance, Mode::Complete, 0, hex("#ffffff"));
                rect = Some(r.rect);
                visee = v;
            });
        });
        (sortie, rect.unwrap(), visee)
    };
    let (sortie, r, _) = cadre(vec![]);
    let couleurs: std::collections::HashSet<_> = sortie
        .shapes
        .iter()
        .filter_map(|f| match &f.shape {
            egui::Shape::Rect(rs) => Some(rs.fill),
            _ => None,
        })
        .collect();
    for h in [0.0, 120.0, 240.0] {
        assert!(
            couleurs.contains(&crate::theme::accent_ambiance(&ambiance, h, Mode::Complete)),
            "bande {h}°"
        );
    }
    let (_, _, visee) = cadre(clic(egui::pos2(r.left() + r.width() / 3.0 + 1.0, r.center().y)));
    assert_eq!(visee, Some(120));
    assert_eq!(apercu::teinte_sous(r, r.right() + 50.0), 359);
    assert_eq!(apercu::teinte_sous(r, r.left() - 50.0), 0);
}

/// Revue FR-134 : `config.json` relu pendant qu'une teinte est à l'essai (écriture de l'autre
/// fenêtre, ou de cet écran après une couleur changée) : la fenêtre principale continue de
/// montrer l'essai ; si le thème de l'interface a changé ailleurs, l'essai est abandonné (il
/// visait l'ancien thème) au lieu d'être validé plus tard sur le nouveau.
#[test]
fn teinte_a_l_essai_et_config_relue() {
    let (neon, _) = ReglagesThemes::depuis_valeur(&json!({ "rapide": { "prereglage": "neon" } }));
    let mut ecran = EcranCouleurs::default();
    // Fermé : la fenêtre principale montre ce qui est lu.
    assert_eq!(ecran.reglages_a_montrer(&neon), neon);
    ecran.ouvrir(Mode::Rapide, &neon);
    ecran.essayer_teinte(42);
    assert_eq!(ecran.reglages_a_montrer(&neon).rapide.teinte(), Some(42));

    // Relu, même thème (la vue complète a changé ailleurs) : l'essai reste montré.
    let (mut relus, _) = ReglagesThemes::depuis_valeur(&json!({
        "complete": { "prereglage": "clair" },
        "rapide": { "prereglage": "neon" }
    }));
    ecran.recharger(&relus);
    assert!(ecran.teinte_a_l_essai());
    let montres = ecran.reglages_a_montrer(&relus);
    assert_eq!(montres.rapide.teinte(), Some(42));
    assert_eq!(montres.complete.prereglage(), Prereglage::Clair);

    // Relu, thème des notes rapides changé ailleurs : l'essai part.
    relus.rapide.choisir(Prereglage::Ocean);
    ecran.recharger(&relus);
    assert!(!ecran.teinte_a_l_essai());
    assert_eq!(ecran.teinte(), Prereglage::Ocean.teinte_par_defaut());
    assert_eq!(ecran.reglages_a_montrer(&relus), relus);
    ecran.valider_teinte(Instant::now());
    assert_eq!(ecran.reglages().rapide.teinte(), None, "rien à valider");
}
