//! FR-134 : thèmes calculés (ambiance + teinte), catégories, teinte dans `config.json`, et le
//! garde-fou des contrastes sur tout le tour du cercle des teintes.

use std::collections::BTreeSet;

use egui::Color32;
use serde_json::json;

use super::ambiances::{construire, luminance_de_clarte, nuance, teinter};
use super::contraste::luminance;
use super::*;
use crate::mode::Mode;

/// Les douze teintes mesurées : de 30 en 30 degrés.
const TEINTES: [u16; 12] = [0, 30, 60, 90, 120, 150, 180, 210, 240, 270, 300, 330];

/// Couleurs des quatre thèmes d'origine **avant** FR-134, jeton par jeton (ordre de
/// `Jeton::TOUS`) : elles ne doivent pas bouger d'un octet.
const CLASSIQUES_AVANT: [(Prereglage, Mode, &str); 8] = [
    (
        Prereglage::Sombre,
        Mode::Rapide,
        "1c1f26 1a1d24 1c1f26 1a1d24 2a2f3a 101217 181b21 e8eaf0 a7adbb 8b92a3 f2c96b 1b1d21 2a3a55 232836 181b21 7f8798 e8eaf0 2b303b 383e4d 2a2f3a b4bac6 90caf9 81c784 ffb74d ef9a9a",
    ),
    (
        Prereglage::Sombre,
        Mode::Complete,
        "15171c 12141a 1c1f26 1a1d24 2a2f3a 101217 101217 e8eaf0 a7adbb 8b92a3 aab8ff 1b1d21 2a3a55 232836 181b21 7f8798 e8eaf0 2b303b 383e4d 1c1f26 a7adbb 90caf9 81c784 ffb74d ef9a9a",
    ),
    (
        Prereglage::Clair,
        Mode::Rapide,
        "ffffff f3f4f7 ffffff f3f4f7 eceff3 dadee6 f3f4f7 1b1d23 4a5160 646b78 8a5a00 ffffff cfe0ff f1f4fa f3f4f7 646b78 1b1d23 d5d9e0 dfe3ea eceff3 4a5160 0b57d0 2e7d32 9a5b00 b3261e",
    ),
    (
        Prereglage::Clair,
        Mode::Complete,
        "f6f7f9 eceef2 ffffff f1f2f5 eceff3 dadee6 e4e7ec 1b1d23 4a5160 5f6673 3949ab ffffff cfe0ff e9edf5 eceef2 5f6673 1b1d23 d5d9e0 dfe3ea ffffff 4a5160 0b57d0 2e7d32 9a5b00 b3261e",
    ),
    (
        Prereglage::NuitBleue,
        Mode::Rapide,
        "0f1a2e 13203a 0f1a2e 13203a 1a2a48 08101d 0c1627 e3ebff a9b8d6 8a9cc0 ffd479 0b1424 27477a 182a48 0c1627 8193b8 e3ebff 22355a 283d64 1a2a48 a9b8d6 8fd0ff 7fd8a6 ffc46b ff9e9e",
    ),
    (
        Prereglage::NuitBleue,
        Mode::Complete,
        "0b1424 091120 0f1a2e 0d1729 1a2a48 08101d 08101d e3ebff a9b8d6 8a9cc0 82b1ff 0b1424 27477a 182a48 0c1627 8193b8 e3ebff 22355a 283d64 0f1a2e a9b8d6 8fd0ff 7fd8a6 ffc46b ff9e9e",
    ),
    (
        Prereglage::Sepia,
        Mode::Rapide,
        "f4ecd8 ece2c9 f4ecd8 ece2c9 e8dcc0 d6c7a3 ebe0c4 3b2f20 5e4b33 6b5739 7a4f00 fffaf0 e2cf9c ece1c4 ebe0c4 6b5739 3b2f20 d2c19c dccdab e8dcc0 5e4b33 245a87 3f6e2a 8a5300 a1301f",
    ),
    (
        Prereglage::Sepia,
        Mode::Complete,
        "efe6cf e7dcc0 f4ecd8 ece2c9 e8dcc0 d6c7a3 e3d6b8 3b2f20 5e4b33 68553a 7a3e1c fffaf0 e2cf9c ece1c4 e7dcc0 68553a 3b2f20 d2c19c dccdab f4ecd8 5e4b33 245a87 3f6e2a 8a5300 a1301f",
    ),
];

fn en_hex(theme: &Theme) -> String {
    Jeton::TOUS
        .iter()
        .map(|j| couleur_en_hex(theme[*j])[1..].to_owned())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Mélange `couleur` × `opacite` (comme `gamma_multiply`) posé sur `fond` opaque.
fn pose(couleur: Color32, opacite: f32, fond: Color32) -> Color32 {
    let c = couleur.gamma_multiply(opacite);
    let a = 1.0 - f32::from(c.a()) / 255.0;
    let canal = |x: u8, y: u8| (f32::from(x) + f32::from(y) * a).round().clamp(0.0, 255.0) as u8;
    Color32::from_rgb(
        canal(c.r(), fond.r()),
        canal(c.g(), fond.g()),
        canal(c.b(), fond.b()),
    )
}

/// Tous les contrôles de lisibilité d'un thème ; rend les défauts (vide : lisible).
pub(super) fn defauts_de_lisibilite(t: &Theme, interface: Mode) -> Vec<String> {
    let mut defauts = Vec::new();
    let mut exiger = |nom: &str, a: Color32, b: Color32, seuil: f32| {
        let rapport = contraste(a, b);
        if rapport < seuil {
            defauts.push(format!("{nom} : {rapport:.2} < {seuil}"));
        }
    };
    // Texte : 4,5:1 (WCAG AA) sur chaque surface où il se pose.
    for (texte, fond) in PAIRES_VERIFIEES {
        exiger(
            &format!("{} / {}", texte.libelle(), fond.libelle()),
            t[texte],
            t[fond],
            MINIMUM_CONSEILLE,
        );
    }
    let texte_sur = [
        ("texte / survol", t.texte, t.survol),
        ("texte / ligne courante", t.texte, t.ligne_courante),
        ("texte / onglet actif", t.texte, t.onglet_actif),
        ("texte / barre d’état", t.texte, t.fond_barre_etat),
        ("texte / barre de titre", t.texte, t.fond_barre_titre),
        ("texte atténué / fond", t.texte_attenue, t.fond),
        ("texte atténué / édition", t.texte_attenue, t.fond_edition),
        ("texte atténué / panneaux", t.texte_attenue, t.fond_panneau),
        ("texte secondaire / édition", t.texte_secondaire, t.fond_edition),
        ("texte secondaire / panneaux", t.texte_secondaire, t.fond_panneau),
        ("texte secondaire / ruban", t.texte_secondaire, t.fond_ruban),
        (
            "texte secondaire / barre d’état",
            t.texte_secondaire,
            t.fond_barre_etat,
        ),
        ("numéro courant / marge", t.marge_texte_courant, t.marge_fond),
        (
            "numéro courant / ligne courante",
            t.marge_texte_courant,
            t.ligne_courante,
        ),
        (
            "onglets inactifs / barre de titre",
            t.onglet_inactif_texte,
            t.fond_barre_titre,
        ),
        ("texte sur l’accent", t.accent_texte, t.accent),
        ("liens / édition", t.lien, t.fond_edition),
        ("succès / fond", t.succes, t.fond),
        ("succès / édition", t.succes, t.fond_edition),
        ("avertissement / fond", t.avertissement, t.fond),
        ("avertissement / édition", t.avertissement, t.fond_edition),
        ("erreur / fond", t.erreur, t.fond),
        ("erreur / édition", t.erreur, t.fond_edition),
        // Surlignage de la recherche (accent à 35 %) et sélection à 50 % (zone de rédaction).
        (
            "texte / surlignage de recherche",
            t.texte,
            pose(t.accent, 0.35, t.fond_edition),
        ),
        (
            "texte / sélection estompée",
            t.texte,
            pose(t.selection, 0.5, t.fond_edition),
        ),
        (
            "texte / bandeau d’avertissement",
            t.texte,
            pose(t.avertissement, 0.35, t.fond_panneau),
        ),
    ];
    for (nom, a, b) in texte_sur {
        exiger(nom, a, b, MINIMUM_CONSEILLE);
    }
    // Texte secondaire, icônes et pastilles : 3:1.
    let icones = [
        ("icônes / barre de titre", t.texte_secondaire, t.fond_barre_titre),
        ("icônes / survol", t.texte_secondaire, t.survol),
        ("icônes / ruban", t.texte_attenue, t.fond_ruban),
        ("dates / sélection", t.texte_attenue, t.selection),
        ("texte secondaire / sélection", t.texte_secondaire, t.selection),
        ("accent / fond", t.accent, t.fond),
        ("accent / édition", t.accent, t.fond_edition),
        ("accent / ruban", t.accent, t.fond_ruban),
        ("accent / panneaux", t.accent, t.fond_panneau),
        ("accent / barre de titre", t.accent, t.fond_barre_titre),
        (
            "accent / mode actif",
            t.accent,
            pose(t.accent, 0.22, t.fond_barre_titre),
        ),
        ("succès / panneaux", t.succes, t.fond_panneau),
        ("succès / barre d’état", t.succes, t.fond_barre_etat),
        ("avertissement / panneaux", t.avertissement, t.fond_panneau),
        ("avertissement / barre d’état", t.avertissement, t.fond_barre_etat),
        ("erreur / panneaux", t.erreur, t.fond_panneau),
        ("erreur / barre d’état", t.erreur, t.fond_barre_etat),
    ];
    for (nom, a, b) in icones {
        exiger(nom, a, b, 3.0);
    }
    // Bandes (D-052) : barre de titre, ruban, zone d'édition ; survol visible sur le ruban.
    let ecart = |a: Color32, b: Color32| (clarte(a) - clarte(b)).abs();
    if ecart(t.fond_barre_titre, t.fond_ruban) < ECART_BANDES_MIN {
        defauts.push("bandes titre / ruban trop proches".into());
    }
    if ecart(t.fond_ruban, t.fond_edition) < ECART_BANDES_MIN {
        defauts.push("bandes ruban / édition trop proches".into());
    }
    if ecart(t.survol, t.fond_ruban) < ECART_SURVOL_MIN {
        defauts.push("survol invisible sur le ruban".into());
    }
    // La sélection se voit sur la page.
    if ecart(t.selection, t.fond_edition) < 8.0 {
        defauts.push("sélection trop proche de la page".into());
    }
    if interface == Mode::Rapide && t.onglet_actif != t.fond_ruban {
        defauts.push("onglet actif des notes rapides ≠ ruban".into());
    }
    defauts
}

#[test]
fn les_quatre_themes_d_origine_restent_identiques() {
    for (p, mode, attendu) in CLASSIQUES_AVANT {
        assert_eq!(en_hex(&p.theme(mode)), attendu, "{p:?} / {mode:?}");
        // La teinte ne les touche pas.
        for t in TEINTES {
            assert_eq!(p.theme_teinte(mode, Some(t)), p.theme(mode), "{p:?} {t}°");
        }
        assert_eq!(p.teinte_par_defaut(), None);
        assert_eq!(p.categorie(), Categorie::Classiques);
    }
    assert_eq!(
        Prereglage::CLASSIQUES.to_vec(),
        Categorie::Classiques.themes().collect::<Vec<_>>()
    );
}

/// Un réglage enregistré avant FR-134 (préréglage d'origine, surcharges) est repris tel quel.
#[test]
fn reglages_d_avant_repris_sans_changement() {
    let avant = json!({
        "complete": { "prereglage": "sepia", "surcharges": { "accent": "#123456" } },
        "rapide": { "prereglage": "nuitBleue", "surcharges": {} }
    });
    let (reglages, avertissements) = ReglagesThemes::depuis_valeur(&avant);
    assert!(avertissements.is_empty());
    let mut attendu = Prereglage::Sepia.theme(Mode::Complete);
    attendu.accent = couleur_depuis_hex("#123456").unwrap();
    assert_eq!(reglages.theme_effectif(Mode::Complete), attendu);
    assert_eq!(
        reglages.theme_effectif(Mode::Rapide),
        Prereglage::NuitBleue.theme(Mode::Rapide)
    );
    // Réécrit à l'identique : pas de teinte ajoutée.
    assert_eq!(reglages.en_valeur(), avant);
}

#[test]
fn une_quinzaine_de_nouveaux_themes_ranges_en_categories() {
    let calcules: Vec<_> = Prereglage::TOUS
        .into_iter()
        .filter(|p| p.ambiance().is_some())
        .collect();
    assert!(calcules.len() >= 15, "{} thèmes calculés", calcules.len());
    let cles: BTreeSet<_> = Prereglage::TOUS.iter().map(|p| p.cle()).collect();
    let noms: BTreeSet<_> = Prereglage::TOUS.iter().map(|p| p.nom()).collect();
    assert_eq!(cles.len(), Prereglage::TOUS.len(), "clés uniques");
    assert_eq!(noms.len(), Prereglage::TOUS.len(), "noms uniques");
    for p in Prereglage::TOUS {
        assert_eq!(Prereglage::depuis_cle(p.cle()), Some(p));
        assert!(!p.nom().is_empty() && !p.description().is_empty(), "{p:?}");
        assert!(
            p.cle().chars().all(|c| c.is_ascii_alphanumeric()),
            "clé JSON simple : {}",
            p.cle()
        );
        assert_eq!(p.teinte_par_defaut().is_some(), p.ambiance().is_some());
    }
    // L'ordre de l'écran suit les catégories ; chaque catégorie a au moins deux thèmes.
    let ordre: Vec<_> = Categorie::TOUTES.iter().flat_map(|c| c.themes()).collect();
    assert_eq!(ordre, Prereglage::TOUS.to_vec());
    for c in Categorie::TOUTES {
        assert!(c.themes().count() >= 2, "{c:?}");
        assert!(!c.nom().is_empty() && !c.description().is_empty());
    }
    for p in Prereglage::TOUS {
        let Some(ambiance) = p.ambiance() else { continue };
        for mode in Mode::TOUS {
            assert_eq!(est_sombre(&p.theme(mode)), ambiance.fond.est_sombre(), "{p:?}");
        }
    }
    assert!(est_sombre(&Prereglage::ContrasteSombre.theme(Mode::Rapide)));
    assert!(!est_sombre(&Prereglage::ContrasteClair.theme(Mode::Rapide)));
    assert!(
        Categorie::Pastels
            .themes()
            .all(|p| !est_sombre(&p.theme(Mode::Complete)))
    );
    assert!(
        Categorie::Neons
            .themes()
            .all(|p| est_sombre(&p.theme(Mode::Complete)))
    );
    // Noir pur : fonds noirs absolus.
    for p in Categorie::NoirPur.themes() {
        for mode in Mode::TOUS {
            let t = p.theme(mode);
            for fond in [
                t.fond,
                t.fond_edition,
                t.fond_panneau,
                t.fond_colonne,
                t.fond_barre_titre,
            ] {
                assert_eq!(fond, Color32::BLACK, "{p:?} {mode:?}");
            }
        }
    }
}

/// La couleur calculée vise une luminance relative, pas une clarté TSL : un jaune et un bleu
/// à la même clarté visée ont la même luminance (donc les mêmes contrastes).
#[test]
fn couleurs_calculees_par_luminance_visee() {
    for visee in [0.01, 0.05, 0.18, 0.4, 0.8] {
        for teinte in [0.0, 60.0, 120.0, 240.0, 300.0] {
            let c = teinter(teinte, 0.9, visee);
            let ecart = (luminance(c) - visee).abs();
            assert!(
                ecart <= visee * 0.03 + 0.001,
                "{teinte}° {visee} : {}",
                luminance(c)
            );
        }
    }
    let jaune = nuance(60.0, 1.0, 50.0);
    let bleu = nuance(240.0, 1.0, 50.0);
    assert!((clarte(jaune) - 50.0).abs() < 0.6 && (clarte(bleu) - 50.0).abs() < 0.6);
    assert!((luminance_de_clarte(100.0) - 1.0).abs() < 1e-9);
    assert!(luminance_de_clarte(0.0).abs() < 1e-12);
}

/// Le garde-fou : chaque thème, à chacune des douze teintes, dans les deux interfaces, passe
/// tous les contrôles de lisibilité (texte ≥ 4,5:1, texte secondaire et icônes ≥ 3:1,
/// sélection et surlignage lisibles, bandes distinctes).
#[test]
fn contraste_de_chaque_theme_sur_douze_teintes() {
    let mut defauts = Vec::new();
    let mut mesures = 0;
    for p in Prereglage::TOUS {
        for mode in Mode::TOUS {
            for teinte in TEINTES {
                let t = p.theme_teinte(mode, Some(teinte));
                for d in defauts_de_lisibilite(&t, mode) {
                    defauts.push(format!("{} {teinte}° {mode:?} : {d}", p.nom()));
                }
                mesures += 1;
            }
        }
    }
    assert_eq!(mesures, Prereglage::TOUS.len() * 2 * 12);
    assert!(
        defauts.is_empty(),
        "{} défauts :\n{}",
        defauts.len(),
        defauts.join("\n")
    );
}

/// La teinte change bien l'accent des thèmes calculés ; la vue complète et les notes rapides
/// ont chacune le leur (teinte et teinte secondaire).
#[test]
fn la_teinte_change_l_accent() {
    let a = Prereglage::Neon.theme_teinte(Mode::Complete, Some(0));
    let b = Prereglage::Neon.theme_teinte(Mode::Complete, Some(120));
    assert_ne!(a.accent, b.accent);
    assert_ne!(a.fond, b.fond, "fonds teintés");
    let rapide = Prereglage::Neon.theme_teinte(Mode::Rapide, Some(0));
    assert_ne!(
        rapide.accent, a.accent,
        "accent secondaire dans les notes rapides"
    );
    // Teinte par défaut = `theme`.
    assert_eq!(
        Prereglage::Ocean.theme(Mode::Complete),
        Prereglage::Ocean.theme_teinte(Mode::Complete, Prereglage::Ocean.teinte_par_defaut())
    );
    // La barre des teintes peint l'accent réellement obtenu.
    let ambiance = Prereglage::Neon.ambiance().unwrap();
    assert_eq!(accent_ambiance(&ambiance, 120.0, Mode::Complete), b.accent);
    assert_eq!(accent_ambiance(&ambiance, 0.0, Mode::Rapide), rapide.accent);
}

#[test]
fn teinte_lue_et_ecrite_dans_config_json() {
    let valeur = json!({
        "complete": { "prereglage": "ocean", "teinte": 120, "surcharges": {} },
        "rapide": { "prereglage": "neon", "teinte": "rouge", "surcharges": { "texte": "#ffffff" } }
    });
    let (mut reglages, avertissements) = ReglagesThemes::depuis_valeur(&valeur);
    assert!(avertissements.is_empty(), "{avertissements:?}");
    assert_eq!(reglages.complete.teinte(), Some(120));
    assert_eq!(
        reglages.theme_effectif(Mode::Complete),
        Prereglage::Ocean.theme_teinte(Mode::Complete, Some(120))
    );
    // Teinte mal formée : ignorée (teinte par défaut), le reste est lu, et elle est réécrite.
    assert_eq!(reglages.rapide.teinte(), None);
    let mut attendu = Prereglage::Neon.theme(Mode::Rapide);
    attendu.texte = Color32::WHITE;
    assert_eq!(reglages.theme_effectif(Mode::Rapide), attendu);
    assert_eq!(reglages.en_valeur(), valeur);
    // Hors du cercle : ignorée aussi.
    reglages.rapide.extra.insert(CLE_TEINTE.into(), json!(400));
    assert_eq!(reglages.rapide.teinte(), None);

    reglages.rapide.fixer_teinte(Some(42));
    assert_eq!(reglages.en_valeur()["rapide"]["teinte"], 42);
    // Changer de préréglage oublie la teinte de l'ancien ; les surcharges restent.
    reglages.rapide.choisir(Prereglage::Pastel);
    assert_eq!(reglages.rapide.teinte(), None);
    assert!(reglages.en_valeur()["rapide"].get("teinte").is_none());
    assert_eq!(reglages.rapide.surcharges.len(), 1);
    reglages.rapide.fixer_teinte(Some(10));
    reglages.rapide.choisir(Prereglage::Pastel);
    assert_eq!(
        reglages.rapide.teinte(),
        Some(10),
        "même préréglage : rien ne change"
    );
}

/// Revue FR-134 : le garde-fou sur **tout** le cercle, degré par degré (360 teintes, et non
/// 12), dans les deux interfaces, et durci : le texte secondaire et les liens d'un thème
/// calculé tiennent 4,5:1 (comme du texte) sur chaque surface où ils se posent ; le texte
/// atténué 3:1 sur le survol ; le curseur (couleur du texte) sur la ligne courante.
#[test]
fn contraste_de_chaque_theme_calcule_sur_360_teintes() {
    let mut defauts = Vec::new();
    let mut mesures = 0;
    for p in Prereglage::TOUS {
        if p.ambiance().is_none() {
            continue;
        }
        for mode in Mode::TOUS {
            for teinte in 0..360_u16 {
                let t = p.theme_teinte(mode, Some(teinte));
                let mut d = defauts_de_lisibilite(&t, mode);
                let surfaces = [
                    ("fond", t.fond),
                    ("panneaux", t.fond_panneau),
                    ("colonne", t.fond_colonne),
                    ("édition", t.fond_edition),
                    ("ruban", t.fond_ruban),
                    ("barre de titre", t.fond_barre_titre),
                    ("barre d’état", t.fond_barre_etat),
                    ("survol", t.survol),
                    ("sélection", t.selection),
                    ("ligne courante", t.ligne_courante),
                ];
                for (nom, fond) in surfaces {
                    for (quoi, couleur) in [("texte secondaire", t.texte_secondaire), ("lien", t.lien)] {
                        let r = contraste(couleur, fond);
                        if r < MINIMUM_CONSEILLE {
                            d.push(format!("{quoi} / {nom} : {r:.2}"));
                        }
                    }
                }
                for (nom, a, b, seuil) in [
                    ("texte atténué / survol", t.texte_attenue, t.survol, 3.0),
                    (
                        "curseur / ligne courante",
                        t.texte,
                        t.ligne_courante,
                        MINIMUM_CONSEILLE,
                    ),
                    ("curseur / édition", t.texte, t.fond_edition, MINIMUM_CONSEILLE),
                ] {
                    let r = contraste(a, b);
                    if r < seuil {
                        d.push(format!("{nom} : {r:.2}"));
                    }
                }
                for x in d {
                    defauts.push(format!("{} {teinte}° {mode:?} : {x}", p.nom()));
                }
                mesures += 1;
            }
        }
    }
    assert_eq!(mesures, 23 * 2 * 360);
    assert!(
        defauts.is_empty(),
        "{} défauts :\n{}",
        defauts.len(),
        defauts.join("\n")
    );
}

/// Revue FR-134 : la dichotomie atteint la clarté visée pour toute teinte (pas de 1°, et des
/// demi-degrés), toute saturation et toute clarté, à l'arrondi des octets près ; elle est
/// bornée (40 pas) et ne rend jamais de couleur aberrante.
#[test]
fn luminance_visee_atteinte_sur_tout_le_cercle() {
    let mut pire = 0.0_f64;
    for dixieme in (0..3600).step_by(5) {
        let teinte = f64::from(dixieme) / 10.0;
        for saturation in [0.0, 0.2, 0.5, 0.8, 1.0] {
            for visee in [
                0.0, 3.0, 6.0, 12.0, 20.0, 35.0, 50.0, 64.0, 76.0, 88.0, 93.0, 100.0,
            ] {
                let c = nuance(teinte, saturation, visee);
                let ecart = (clarte(c) - visee).abs();
                pire = pire.max(ecart);
                assert!(ecart < 1.0, "{teinte}° s={saturation} L*={visee} : {}", clarte(c));
            }
        }
    }
    assert!(pire < 1.0, "pire écart {pire}");
}

/// Revue FR-134 : valeurs absurdes (NaN, infinis, hors du cercle, saturation ou clarté hors
/// bornes) : aucune panique, et une teinte non finie vaut 0°.
#[test]
fn teintes_et_valeurs_absurdes_sans_panique() {
    let neon = Prereglage::Neon.ambiance().unwrap();
    for mode in Mode::TOUS {
        let zero = construire(&neon, 0.0, mode);
        for h in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(construire(&neon, h, mode), zero, "{h}");
            assert_eq!(accent_ambiance(&neon, h, mode), zero.accent, "{h}");
        }
        for (h, equivalente) in [(-30.0, 330.0), (720.0, 0.0), (365.0, 5.0), (-725.0, 355.0)] {
            assert_eq!(
                construire(&neon, h, mode),
                construire(&neon, equivalente, mode),
                "{h}"
            );
        }
        // Très grande teinte : ramenée dans le cercle, rien ne casse.
        let _ = construire(&neon, 1.0e300, mode);
    }
    for (s, l) in [
        (f64::NAN, 50.0),
        (-1.0, 50.0),
        (2.0, 50.0),
        (0.5, f64::NAN),
        (0.5, -10.0),
        (0.5, 250.0),
        (f64::INFINITY, f64::NEG_INFINITY),
    ] {
        let _ = nuance(120.0, s, l);
        let _ = teinter(120.0, s, l / 100.0);
    }
    assert_eq!(nuance(120.0, 0.5, -10.0), nuance(120.0, 0.5, 0.0));
    assert_eq!(nuance(120.0, 0.5, 250.0), Color32::WHITE);
}

/// Revue FR-134 : une teinte mal formée dans `config.json` (non entière, négative, hors du
/// cercle, trop grande, d'un autre type) est ignorée : thème à sa teinte par défaut, aucun
/// avertissement, et réécrite telle quelle.
#[test]
fn teinte_mal_formee_dans_config_json() {
    let defaut = Prereglage::Ocean.theme(Mode::Complete);
    for teinte in [
        json!(185.5),
        json!(-1),
        json!(360),
        json!(65_536),
        json!(u64::MAX),
        json!(1.0e300),
        json!(true),
        json!(null),
        json!("185"),
        json!([185]),
        json!({ "degres": 185 }),
    ] {
        let valeur = json!({ "complete": { "prereglage": "ocean", "teinte": teinte, "surcharges": {} } });
        let (reglages, avertissements) = ReglagesThemes::depuis_valeur(&valeur);
        assert!(avertissements.is_empty(), "{teinte} : {avertissements:?}");
        assert_eq!(reglages.complete.teinte(), None, "{teinte}");
        assert_eq!(reglages.theme_effectif(Mode::Complete), defaut, "{teinte}");
        assert_eq!(reglages.en_valeur()["complete"], valeur["complete"], "{teinte}");
    }
}

/// Revue FR-134 : ce que fait une version qui ne connaît pas un thème (la 0.1.1 devant
/// `"neon"` et sa teinte, ou celle-ci devant un thème à venir) : Sombre avec un avertissement,
/// sans rien perdre — le nom du thème et la teinte sont réécrits tels quels (même code de
/// lecture qu'en 0.1.1 : `prereglage` gardé brut, champs inconnus dans `extra`).
#[test]
fn theme_inconnu_et_sa_teinte_gardes_tels_quels() {
    let valeur = json!({
        "complete": { "prereglage": "aurore", "teinte": 77, "surcharges": { "accent": "#123456" }, "plusTard": 1 },
        "rapide": { "prereglage": "neon", "teinte": 200, "surcharges": {} }
    });
    let (reglages, avertissements) = ReglagesThemes::depuis_valeur(&valeur);
    assert_eq!(avertissements.len(), 0, "lecture du JSON");
    let (theme, avertissements) = reglages.complete.effectif(Mode::Complete);
    assert_eq!(avertissements.len(), 1, "{avertissements:?}");
    let mut attendu = Prereglage::Sombre.theme(Mode::Complete);
    attendu.accent = couleur_depuis_hex("#123456").unwrap();
    assert_eq!(theme, attendu);
    assert_eq!(reglages.en_valeur(), valeur);
}
