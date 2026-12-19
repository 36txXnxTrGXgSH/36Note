use std::path::{Path, PathBuf};

use egui::Color32;
use note36_core::donnees_pc::Config;
use note36_core::magasin::{Emplacement, Magasin};
use serde_json::json;

use super::*;
use crate::mode::Mode;

fn hex(texte: &str) -> Color32 {
    couleur_depuis_hex(texte).unwrap()
}

#[test]
fn liste_des_jetons_figee() {
    let cles: Vec<_> = Jeton::TOUS.iter().map(|j| j.cle()).collect();
    assert_eq!(
        cles,
        [
            "fond",
            "fondPanneau",
            "fondEdition",
            "fondColonne",
            "fondRuban",
            "fondBarreTitre",
            "fondBarreEtat",
            "texte",
            "texteSecondaire",
            "texteAttenue",
            "accent",
            "accentTexte",
            "selection",
            "ligneCourante",
            "margeFond",
            "margeTexte",
            "margeTexteCourant",
            "bordure",
            "survol",
            "ongletActif",
            "ongletInactifTexte",
            "lien",
            "succes",
            "avertissement",
            "erreur",
        ]
    );
    for j in Jeton::TOUS {
        assert_eq!(Jeton::depuis_cle(j.cle()), Some(j));
        assert!(!j.libelle().is_empty());
    }
    assert_eq!(Jeton::depuis_cle("inconnu"), None);
}

#[test]
fn indexation_coherente_avec_les_champs() {
    // Chaque jeton désigne un champ distinct : en écrire un ne touche pas les autres.
    let base = Prereglage::Sombre.theme(Mode::Rapide);
    for j in Jeton::TOUS {
        let mut t = base;
        t[j] = Color32::from_rgb(1, 2, 3);
        for autre in Jeton::TOUS {
            if autre == j {
                assert_eq!(t[autre], Color32::from_rgb(1, 2, 3));
            } else {
                assert_eq!(t[autre], base[autre], "{j:?} a changé {autre:?}");
            }
        }
    }
}

#[test]
fn hexadecimal() {
    assert_eq!(
        couleur_depuis_hex("#1c1f26"),
        Some(Color32::from_rgb(0x1c, 0x1f, 0x26))
    );
    assert_eq!(
        couleur_depuis_hex("#AAB8FF"),
        Some(Color32::from_rgb(0xaa, 0xb8, 0xff))
    );
    for mauvais in ["1c1f26", "#1c1f2", "#1c1f266", "#1c1f2g", "", "#", "#+1c1f2"] {
        assert_eq!(couleur_depuis_hex(mauvais), None, "{mauvais}");
    }
    assert_eq!(couleur_en_hex(Color32::from_rgb(0xaa, 0xb8, 0xff)), "#aab8ff");
}

#[test]
fn sombre_reprend_la_maquette() {
    let rapide = Prereglage::Sombre.theme(Mode::Rapide);
    let complete = Prereglage::Sombre.theme(Mode::Complete);
    assert_eq!(rapide.fond, hex("#1c1f26"));
    assert_eq!(complete.fond, hex("#15171c"));
    assert_eq!(rapide.accent, hex("#f2c96b"));
    assert_eq!(complete.accent, hex("#aab8ff"));
    assert_eq!(complete.fond_panneau, hex("#12141a"));
    assert_eq!(rapide.fond_panneau, hex("#1a1d24"));
    for t in [rapide, complete] {
        assert_eq!(t.fond_barre_titre, hex("#101217"));
        assert_eq!(t.marge_fond, hex("#181b21"));
        assert_eq!(t.bordure, hex("#2b303b"));
        assert_eq!(t.texte, hex("#e8eaf0"));
        assert_eq!(t.texte_secondaire, hex("#a7adbb"));
        assert_eq!(t.ligne_courante, hex("#232836"));
        assert_eq!(t.marge_texte, hex("#7f8798"));
        assert_eq!(t.lien, hex("#90caf9"));
        assert_eq!(t.succes, hex("#81c784"));
    }
}

/// D-019 : surfaces de la vue complète d'après la maquette, texte atténué `#8b92a3`.
#[test]
fn surfaces_de_la_vue_complete_d_019() {
    let complete = Prereglage::Sombre.theme(Mode::Complete);
    assert_eq!(complete.fond, hex("#15171c"));
    assert_eq!(complete.fond_edition, hex("#1c1f26"));
    assert_eq!(complete.fond_colonne, hex("#1a1d24"));
    // D-052 : le ruban `#191c22` de D-019 se confondait avec la page ; voir
    // `trois_bandes_distinctes_dans_les_deux_interfaces`.
    assert_eq!(complete.fond_ruban, hex("#2a2f3a"));
    assert_eq!(complete.fond_panneau, hex("#12141a"));
    let rapide = Prereglage::Sombre.theme(Mode::Rapide);
    assert_eq!(rapide.fond_edition, rapide.fond);
    for t in [complete, rapide] {
        assert_eq!(t.texte_attenue, hex("#8b92a3"));
        assert_eq!(t.texte_secondaire, hex("#a7adbb"));
    }
    assert_eq!(Jeton::TexteAttenue.libelle(), "Texte atténué");
    // Les nouvelles surfaces sont surveillées comme les autres.
    for jeton in [Jeton::FondEdition, Jeton::FondColonne, Jeton::FondRuban] {
        assert!(PAIRES_VERIFIEES.contains(&(Jeton::Texte, jeton)), "{jeton:?}");
    }
    let mut t = complete;
    t.fond_ruban = t.texte;
    let a = avertissements(&t);
    assert_eq!(a.len(), 1);
    assert_eq!((a[0].texte, a[0].fond), (Jeton::Texte, Jeton::FondRuban));
}

/// Un `config.json` écrit avant FR-097 (sans les trois jetons) prend les valeurs du préréglage
/// pour eux, et garde ses surcharges pour les autres ; une surcharge des nouveaux jetons est
/// lue et réécrite comme les autres.
#[test]
fn ancien_config_sans_les_nouveaux_jetons() {
    let ancien = json!({
        "complete": { "prereglage": "nuitBleue", "surcharges": { "fond": "#000000" } }
    });
    let (reglages, avertissements) = ReglagesThemes::depuis_valeur(&ancien);
    assert!(avertissements.is_empty());
    let t = reglages.theme_effectif(Mode::Complete);
    let p = Prereglage::NuitBleue.theme(Mode::Complete);
    assert_eq!(t.fond, Color32::BLACK);
    assert_eq!(
        (t.fond_edition, t.fond_colonne, t.fond_ruban),
        (p.fond_edition, p.fond_colonne, p.fond_ruban)
    );

    let mut reglages = reglages;
    reglages.complete.surcharger(Jeton::FondColonne, hex("#101010"));
    let valeur = reglages.en_valeur();
    assert_eq!(valeur["complete"]["surcharges"]["fondColonne"], "#101010");
    let relu = ReglagesThemes::depuis_valeur(&valeur).0;
    assert_eq!(relu.theme_effectif(Mode::Complete).fond_colonne, hex("#101010"));
}

#[test]
fn prereglages_cles_et_noms() {
    for p in Prereglage::TOUS {
        assert_eq!(Prereglage::depuis_cle(p.cle()), Some(p));
    }
    assert_eq!(Prereglage::NuitBleue.cle(), "nuitBleue");
    assert_eq!(Prereglage::Sepia.nom(), "Sépia");
    assert_eq!(Prereglage::depuis_cle("violet"), None);
}

#[test]
fn contraste_wcag() {
    assert!((contraste(Color32::BLACK, Color32::WHITE) - 21.0).abs() < 0.01);
    assert!((contraste(Color32::WHITE, Color32::BLACK) - 21.0).abs() < 0.01);
    assert!((contraste(hex("#777777"), Color32::WHITE) - 4.48).abs() < 0.01);
    assert!((contraste(hex("#1c1f26"), hex("#1c1f26")) - 1.0).abs() < 1e-6);
}

#[test]
fn aucun_avertissement_dans_les_prereglages() {
    for p in Prereglage::TOUS {
        for mode in Mode::TOUS {
            let t = p.theme(mode);
            let a = avertissements(&t);
            assert!(a.is_empty(), "{p:?} / {mode:?} : {a:?}");
            // Au-delà des paires imposées : l'accent et le texte atténué restent lisibles.
            assert!(
                contraste(t.texte_attenue, t.fond) >= MINIMUM_CONSEILLE,
                "{p:?} {mode:?}"
            );
            assert!(
                contraste(t.accent_texte, t.accent) >= MINIMUM_CONSEILLE,
                "{p:?} {mode:?}"
            );
            assert!(
                contraste(t.onglet_inactif_texte, t.fond_barre_titre) >= MINIMUM_CONSEILLE,
                "{p:?} {mode:?}"
            );
        }
    }
}

/// FR-125 (notes rapides) et D-052 / FR-127 (vue complète) : barre de titre, ruban et zone
/// d'édition se distinguent (écart de clarté CIE L* d'au moins `ECART_BANDES_MIN` entre bandes
/// voisines) dans les quatre préréglages des deux interfaces ; le survol se voit sur le ruban ;
/// dans les notes rapides, l'onglet actif prolonge le ruban.
#[test]
fn trois_bandes_distinctes_dans_les_deux_interfaces() {
    assert!((clarte(Color32::BLACK)).abs() < 1e-9);
    assert!((clarte(Color32::WHITE) - 100.0).abs() < 1e-6);
    for mode in [Mode::Rapide, Mode::Complete] {
        for p in Prereglage::TOUS {
            let t = p.theme(mode);
            let (titre, ruban, edition) = (
                clarte(t.fond_barre_titre),
                clarte(t.fond_ruban),
                clarte(t.fond_edition),
            );
            assert!(
                (titre - ruban).abs() >= ECART_BANDES_MIN,
                "{mode:?} {p:?} : titre {titre:.1} / ruban {ruban:.1}"
            );
            assert!(
                (ruban - edition).abs() >= ECART_BANDES_MIN,
                "{mode:?} {p:?} : ruban {ruban:.1} / édition {edition:.1}"
            );
            let survol = clarte(t.survol);
            assert!(
                (survol - ruban).abs() >= ECART_SURVOL_MIN,
                "{mode:?} {p:?} : survol {survol:.1}"
            );
            if mode == Mode::Rapide {
                assert_eq!(t.onglet_actif, t.fond_ruban, "{p:?}");
            }
        }
    }
}

/// D-052 : une couleur de ruban personnalisée dans la vue complète (ici, l'ancien `#191c22`)
/// reste telle quelle ; les couleurs non personnalisées prennent les nouvelles valeurs.
#[test]
fn ruban_complet_personnalise_intact() {
    let enregistre = json!({
        "complete": { "prereglage": "sombre", "surcharges": { "fondRuban": "#191c22" } }
    });
    let (reglages, avertissements) = ReglagesThemes::depuis_valeur(&enregistre);
    assert!(avertissements.is_empty());
    let t = reglages.theme_effectif(Mode::Complete);
    let p = Prereglage::Sombre.theme(Mode::Complete);
    assert_eq!(t.fond_ruban, hex("#191c22"));
    assert_eq!(t.survol, p.survol);
    assert_eq!(
        reglages.en_valeur()["complete"]["surcharges"]["fondRuban"],
        "#191c22"
    );
}

/// FR-125 : les couleurs personnalisées sont des surcharges par-dessus le préréglage ; une
/// personnalisation déjà enregistrée (ici, l'ancien ruban de Sombre) reste telle quelle, et
/// seules les couleurs non personnalisées prennent les nouvelles valeurs.
#[test]
fn nouvelles_valeurs_sans_ecraser_les_couleurs_personnalisees() {
    let enregistre = json!({
        "rapide": { "prereglage": "sombre", "surcharges": { "fondRuban": "#1c1f26", "texte": "#ffffff" } }
    });
    let (reglages, avertissements) = ReglagesThemes::depuis_valeur(&enregistre);
    assert!(avertissements.is_empty());
    let t = reglages.theme_effectif(Mode::Rapide);
    let p = Prereglage::Sombre.theme(Mode::Rapide);
    assert_eq!(t.fond_ruban, hex("#1c1f26"));
    assert_eq!(t.texte, Color32::WHITE);
    assert_eq!((t.onglet_actif, t.survol), (p.onglet_actif, p.survol));
    // Réécrit tel quel.
    let valeur = reglages.en_valeur();
    assert_eq!(valeur["rapide"]["surcharges"]["fondRuban"], "#1c1f26");
    assert_eq!(
        valeur["rapide"]["surcharges"].as_object().map(|o| o.len()),
        Some(2)
    );
}

#[test]
fn clair_et_sepia_sont_clairs() {
    assert!(est_sombre(&Prereglage::Sombre.theme(Mode::Rapide)));
    assert!(est_sombre(&Prereglage::NuitBleue.theme(Mode::Complete)));
    assert!(!est_sombre(&Prereglage::Clair.theme(Mode::Rapide)));
    assert!(!est_sombre(&Prereglage::Sepia.theme(Mode::Complete)));
}

#[test]
fn avertissement_signale_la_paire() {
    let mut t = Prereglage::Clair.theme(Mode::Rapide);
    t.texte_secondaire = hex("#aaaaaa");
    let a = avertissements(&t);
    // Sur le fond et sur la colonne des pages.
    assert_eq!(a.len(), 2);
    assert_eq!((a[0].texte, a[0].fond), (Jeton::TexteSecondaire, Jeton::Fond));
    assert_eq!(
        (a[1].texte, a[1].fond),
        (Jeton::TexteSecondaire, Jeton::FondColonne)
    );
    let message = a[0].to_string();
    assert!(
        message.starts_with("⚠ Contraste 2,3:1 — sous le minimum conseillé de 4,5:1"),
        "{message}"
    );
}

#[test]
fn configuration_par_interface() {
    let valeur = json!({
        "complete": { "prereglage": "clair", "surcharges": { "accent": "#123456" } },
        "rapide": {
            "prereglage": "sepia",
            "surcharges": { "fond": "#FFFFFF", "jetonDuFutur": "#010203", "texte": "rouge" },
            "optionFuture": true
        },
        "autreChamp": [1, 2]
    });
    let (reglages, avertissements) = ReglagesThemes::depuis_valeur(&valeur);
    assert!(avertissements.is_empty());

    let complete = reglages.theme_effectif(Mode::Complete);
    let mut attendu = Prereglage::Clair.theme(Mode::Complete);
    attendu.accent = hex("#123456");
    assert_eq!(complete, attendu);

    let (rapide, avertissements) = reglages.rapide.effectif(Mode::Rapide);
    let mut attendu = Prereglage::Sepia.theme(Mode::Rapide);
    attendu.fond = Color32::WHITE;
    // « rouge » est mal formé : ignoré (le texte reste celui du préréglage) avec avertissement ;
    // le jeton inconnu est ignoré sans bruit.
    assert_eq!(rapide, attendu);
    assert_eq!(avertissements.len(), 1, "{avertissements:?}");
    assert!(avertissements[0].contains("rouge") && avertissements[0].contains("Texte"));

    // Tout est réécrit : jeton inconnu, valeur mal formée, champs inconnus.
    let reecrit = reglages.en_valeur();
    assert_eq!(reecrit["rapide"]["surcharges"]["jetonDuFutur"], "#010203");
    assert_eq!(reecrit["rapide"]["surcharges"]["texte"], "rouge");
    assert_eq!(reecrit["rapide"]["optionFuture"], true);
    assert_eq!(reecrit["autreChamp"], json!([1, 2]));
    assert_eq!(ReglagesThemes::depuis_valeur(&reecrit).0, reglages);
}

#[test]
fn configuration_absente_ou_illisible() {
    // `{}` (valeur par défaut de Config) : Sombre partout, sans avertissement.
    let (reglages, avertissements) = ReglagesThemes::depuis_valeur(&json!({}));
    assert!(avertissements.is_empty());
    for mode in Mode::TOUS {
        assert_eq!(reglages.theme_effectif(mode), Prereglage::Sombre.theme(mode));
    }
    let (reglages, avertissements) = ReglagesThemes::depuis_valeur(&json!("pas un objet"));
    assert_eq!(reglages, ReglagesThemes::default());
    assert_eq!(avertissements.len(), 1);
    // Préréglage inconnu : Sombre, avec avertissement.
    let (reglages, _) = ReglagesThemes::depuis_valeur(&json!({ "complete": { "prereglage": "violet" } }));
    let (theme, avertissements) = reglages.complete.effectif(Mode::Complete);
    assert_eq!(theme, Prereglage::Sombre.theme(Mode::Complete));
    assert_eq!(avertissements.len(), 1);
}

#[test]
fn surcharger_ecrit_en_hexadecimal() {
    let mut r = ReglageTheme::default();
    r.surcharger(Jeton::Selection, Color32::from_rgb(0x12, 0xab, 0xff));
    assert_eq!(r.surcharges["selection"], "#12abff");
    assert_eq!(r.effectif(Mode::Rapide).0.selection, hex("#12abff"));
}

fn dossier_de_test(nom: &str) -> PathBuf {
    let dossier = std::env::temp_dir().join(format!("36note-test-theme-{}-{}", nom, std::process::id()));
    let _ = std::fs::remove_dir_all(&dossier);
    dossier
}

#[test]
fn persistance_dans_config_json() {
    let dossier = dossier_de_test("config");
    let (magasin, _) = Magasin::ouvrir(Emplacement::dans(&dossier)).unwrap();
    // Un réglage étranger aux thèmes doit survivre.
    magasin
        .modifier_fichier(|c: &mut Config| {
            c.corbeille_jours = 7;
            Ok::<_, note36_core::magasin::ErreurMagasin>(())
        })
        .unwrap();

    let mut reglages = ReglagesThemes::default();
    reglages.de_mut(Mode::Rapide).prereglage = Prereglage::NuitBleue.cle().to_owned();
    reglages
        .de_mut(Mode::Complete)
        .surcharger(Jeton::Fond, hex("#202020"));
    enregistrer(&magasin, &reglages).unwrap();

    let (relu, avertissements) = charger(&magasin).unwrap();
    assert!(avertissements.is_empty());
    assert_eq!(relu, reglages);
    assert_eq!(
        relu.theme_effectif(Mode::Rapide),
        Prereglage::NuitBleue.theme(Mode::Rapide)
    );
    assert_eq!(relu.theme_effectif(Mode::Complete).fond, hex("#202020"));
    let config = magasin.lire_fichier::<Config>().unwrap().valeur;
    assert_eq!(config.corbeille_jours, 7);
    assert_eq!(config.themes["rapide"]["prereglage"], "nuitBleue");
    drop(magasin);
    let _ = std::fs::remove_dir_all(&dossier);
}

#[test]
fn appliquer_change_les_visuals_a_l_image_suivante() {
    let ctx = egui::Context::default();
    let sombre = Prereglage::Sombre.theme(Mode::Rapide);
    appliquer(&sombre, &ctx);
    let _ = ctx.run(egui::RawInput::default(), |_| {});
    let v = ctx.style().visuals.clone();
    assert!(v.dark_mode);
    assert_eq!(v.panel_fill, sombre.fond);
    assert_eq!(v.selection.bg_fill, sombre.selection);
    assert_eq!(v.hyperlink_color, sombre.lien);
    assert_eq!(v.override_text_color, Some(sombre.texte));
    assert_eq!(v.widgets.hovered.bg_fill, sombre.survol);

    let sepia = Prereglage::Sepia.theme(Mode::Rapide);
    appliquer(&sepia, &ctx);
    let _ = ctx.run(egui::RawInput::default(), |_| {});
    let v = ctx.style().visuals.clone();
    assert!(!v.dark_mode);
    assert_eq!(v.panel_fill, sepia.fond);
    assert_eq!(v.window_fill, sepia.fond_panneau);
    assert_eq!(ctx.style().text_styles[&egui::TextStyle::Body].size, 14.0);
}

#[test]
fn palette_des_29_couleurs() {
    assert_eq!(PALETTE.len(), 29);
    assert_eq!(palette(0), hex("#8e93a3"));
    assert_eq!(palette(1), hex("#e57373"));
    assert_eq!(palette(13), hex("#90a4ae"));
    assert_eq!(palette(14), hex("#ff1744"));
    assert_eq!(palette(27), hex("#ff4081"));
    assert_eq!(palette(28), Color32::WHITE);
    for hors_bornes in [29, 100, -1, i32::MIN, i32::MAX] {
        assert_eq!(palette(hors_bornes), palette(0));
    }
}

/// Fichiers `.rs` de `dossier`, récursivement.
fn sources(dossier: &Path, resultat: &mut Vec<PathBuf>) {
    for entree in std::fs::read_dir(dossier).unwrap() {
        let chemin = entree.unwrap().path();
        if chemin.is_dir() {
            sources(&chemin, resultat);
        } else if chemin.extension().is_some_and(|e| e == "rs") {
            resultat.push(chemin);
        }
    }
}

/// Hors du module `theme`, aucune couleur littérale : tout vient du thème (seule exception
/// admise : `Color32::TRANSPARENT`, qui n'est pas une couleur).
#[test]
fn aucune_couleur_litterale_hors_du_theme() {
    let racine = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let dossier_theme = racine.join("theme");
    let mut fichiers = Vec::new();
    sources(&racine, &mut fichiers);
    assert!(fichiers.len() > 5);
    let mut fautes = Vec::new();
    for fichier in fichiers.iter().filter(|f| !f.starts_with(&dossier_theme)) {
        let texte = std::fs::read_to_string(fichier).unwrap();
        for (n, ligne) in texte.lines().enumerate() {
            // Conversion des pixels d'une image décodée (FR-037) : des données, pas une couleur.
            let ligne = ligne.replace("ColorImage::from_rgba_unmultiplied", "");
            let ligne = ligne.as_str();
            let mut reste = ligne;
            while let Some(i) = reste.find("Color32::") {
                reste = &reste[i + "Color32::".len()..];
                let nom: String = reste
                    .chars()
                    .take_while(|c| c.is_alphanumeric() || *c == '_')
                    .collect();
                if nom != "TRANSPARENT" {
                    fautes.push(format!("{}:{} Color32::{nom}", fichier.display(), n + 1));
                }
            }
            for interdit in [
                "Rgba::",
                "Hsva",
                "from_hex",
                "from_rgb",
                "from_gray",
                "from_white_alpha",
            ] {
                if ligne.contains(interdit) {
                    fautes.push(format!("{}:{} {interdit}", fichier.display(), n + 1));
                }
            }
        }
    }
    assert!(
        fautes.is_empty(),
        "couleurs littérales hors du thème :\n{}",
        fautes.join("\n")
    );
}
