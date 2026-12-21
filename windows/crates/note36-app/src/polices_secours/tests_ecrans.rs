//! FR-135 : les vrais écrans (notes rapides et vue complète : éditeur, titres, onglets, liste,
//! recherche, barre d'état), dessinés hors écran avec des notes **inventées** en japonais,
//! chinois, coréen, grec, russe, symboles et émojis, à plusieurs zooms : aucun glyphe de
//! remplacement.
//!
//! Avec `NOTE36_APERCUS=<dossier>`, [`apercus_caracteres_png`] écrit aussi les captures PNG
//! (rastériseur logiciel de FR-134) ; sans la variable, il ne fait rien.

use std::path::PathBuf;
use std::sync::Arc;

use note36_core::magasin::{Emplacement, Magasin};
use note36_core::operations::Operations;
use note36_core::rapide::blocs_depuis_texte;
use note36_core::trousseau::Trousseau;

use super::tests::{TEXTES, polices_de_la_fiche, remplaces};
use super::*;
use crate::mode::Mode;
use crate::onglets::session::SessionRapide;
use crate::theme::tests_lisibilite::{Dossier, Rendu, Scene, dessiner, rasteriser, session};
use crate::theme::{Prereglage, ReglagesThemes};
use crate::vue_complete::VueComplete;

/// Magasin de test : notes rapides et vue complète aux titres et textes variés.
fn magasin(nom: &str) -> (Dossier, Arc<Magasin>, Vec<String>) {
    let chemin = std::env::temp_dir().join(format!("36note-test-caracteres-{nom}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&chemin);
    std::fs::create_dir_all(&chemin).unwrap();
    let (m, _) = Magasin::ouvrir(Emplacement::dans(&chemin)).unwrap();
    let m = Arc::new(m);
    let trousseau = Trousseau::nouveau();
    let ops = Operations::new(&m, &trousseau);
    let mut rapides = Vec::new();
    // La plus fournie en dernier : la plus récente, donc la page ouverte par la vue complète ;
    // et en premier onglet des notes rapides.
    for texte in [
        "メモ — Ελληνικά και Русский",
        "한국어 메모\n오늘 할 일",
        "中文笔记\n明天开会",
        "ジャン\nメモの二行目：買い物リスト\n中文笔记 — 简体字\n한국어 메모\nΕλληνικά, Русский\n✓ ★ ♪ → ∞ 😀 🎉\nSans liaison (limite connue) : עברית العربية हिन्दी ไทย",
    ] {
        rapides.push(ops.creer_note_rapide(texte).unwrap());
    }
    rapides.reverse();
    let p = ops.creer_dossier(None, "日本語の portefeuille", 3).unwrap();
    let s = ops.creer_dossier(Some(&p), "한국어 section", 5).unwrap();
    ops.creer_dossier(Some(&p), "Ελληνικά", 8).unwrap();
    ops.creer_note(
        Some(&s),
        "ジャン — 中文 ✓",
        0,
        blocs_depuis_texte(&format!(
            "Page de démonstration inventée.\n{}\nFin de la page ★",
            TEXTES.join("\n")
        )),
    )
    .unwrap();
    ops.creer_note(
        Some(&s),
        "Русский 한국어",
        0,
        blocs_depuis_texte("Заметка 메모 ♪"),
    )
    .unwrap();
    (Dossier(chemin), m, rapides)
}

/// Rendu comme l'application : secours branchés, puis Consolas.
fn rendu(dossier: PathBuf) -> Rendu {
    let r = Rendu::nouveau();
    installer_depuis(&r.ctx, Some(dossier), &CANDIDATS);
    let _ = polices::installer_depuis(&r.ctx, polices::dossier_systeme().as_deref());
    r
}

/// Les écrans essayés : nom, scène, réglage de l'écran.
#[derive(Clone, Copy)]
enum Ecran {
    Rapide,
    RapideListe,
    Complete,
    CompleteRecherche,
}

impl Ecran {
    const TOUS: [Ecran; 4] = [
        Ecran::Rapide,
        Ecran::RapideListe,
        Ecran::Complete,
        Ecran::CompleteRecherche,
    ];

    fn nom(self) -> &'static str {
        match self {
            Ecran::Rapide => "rapide",
            Ecran::RapideListe => "rapide-liste-recherche",
            Ecran::Complete => "complete",
            Ecran::CompleteRecherche => "complete-recherche",
        }
    }

    fn scene(self) -> Scene {
        match self {
            Ecran::Rapide | Ecran::RapideListe => Scene::Rapide,
            Ecran::Complete | Ecran::CompleteRecherche => Scene::Complete,
        }
    }

    fn preparer(self, rapide: &mut SessionRapide, vue: &mut VueComplete) {
        let liste = matches!(self, Ecran::RapideListe);
        rapide.barre.liste_ouverte = liste;
        rapide.barre.recherche = if liste {
            "ジャン".to_owned()
        } else {
            String::new()
        };
        vue.poser_recherche(if matches!(self, Ecran::CompleteRecherche) {
            "ジャン"
        } else {
            ""
        });
    }
}

#[test]
fn ecrans_sans_carre_de_remplacement_a_tous_les_zooms() {
    let Some(dossier) = polices_de_la_fiche() else {
        return;
    };
    let (_d, m, notes) = magasin("ecrans");
    let mut rapide = session(&m, &notes);
    let mut vue = VueComplete::ouvrir(&m, crate::coffres_ui::nouveau_trousseau(), || {});
    let mut r = rendu(dossier);
    let reglages = ReglagesThemes::default();
    for zoom in [0.5, 1.0, 3.0] {
        crate::redaction::definir_zoom(&r.ctx, zoom);
        for ecran in Ecran::TOUS {
            ecran.preparer(&mut rapide, &mut vue);
            let scene = ecran.scene();
            let theme = reglages.theme_effectif(scene.mode());
            let sortie = dessiner(&mut r, scene, &theme, &reglages, &m, &mut rapide, &mut vue);
            let carres = remplaces(&r.ctx, &sortie);
            assert!(carres.is_empty(), "{} à {zoom} : {carres:?}", ecran.nom());
            // Les textes inventés sont bien peints (titre d'onglet, page, recherche…).
            let peints: Vec<String> = sortie
                .shapes
                .iter()
                .filter_map(|c| match &c.shape {
                    egui::Shape::Text(t) => Some(t.galley.job.text.clone()),
                    _ => None,
                })
                .collect();
            let tout = peints.join("\n");
            assert!(tout.contains("ジャン"), "{} à {zoom} : {peints:?}", ecran.nom());
        }
    }
    eprintln!("polices de secours chargées : {:?}", chargees(&r.ctx));
}

/// Captures PNG pour un humain (variable `NOTE36_APERCUS`).
#[test]
fn apercus_caracteres_png() {
    let Some(sortie_dossier) = std::env::var_os("NOTE36_APERCUS").map(PathBuf::from) else {
        return;
    };
    let Some(dossier) = polices_de_la_fiche() else {
        return;
    };
    std::fs::create_dir_all(&sortie_dossier).unwrap();
    let (_d, m, notes) = magasin("apercus");
    let mut rapide = session(&m, &notes);
    let mut vue = VueComplete::ouvrir(&m, crate::coffres_ui::nouveau_trousseau(), || {});
    let mut r = rendu(dossier);
    for (prereglage, zoom) in [
        (Prereglage::Sombre, 1.0),
        (Prereglage::Clair, 1.0),
        (Prereglage::Sombre, 2.0),
    ] {
        let mut reglages = ReglagesThemes::default();
        for mode in Mode::TOUS {
            reglages.de_mut(mode).choisir(prereglage);
        }
        crate::redaction::definir_zoom(&r.ctx, zoom);
        for ecran in Ecran::TOUS {
            ecran.preparer(&mut rapide, &mut vue);
            let scene = ecran.scene();
            let theme = reglages.theme_effectif(scene.mode());
            let sortie = dessiner(&mut r, scene, &theme, &reglages, &m, &mut rapide, &mut vue);
            let nom = format!(
                "fr135-{}-{}-zoom{}.png",
                ecran.nom(),
                prereglage.cle(),
                (zoom * 100.0) as u32
            );
            rasteriser(&r, &sortie, theme.fond)
                .save(sortie_dossier.join(nom))
                .unwrap();
        }
    }
}

/// Mesures du démarrage (D-060) : prépare un dossier de données `NOTE36_MESURE_DONNEES`, avec
/// des notes inventées en français seulement, ou aussi en japonais, chinois et coréen
/// (`NOTE36_MESURE_CJK=1`). Lancé à la main : `cargo test … preparer_donnees_de_mesure --
/// --ignored`.
#[test]
#[ignore = "préparation des mesures, lancée à la main"]
fn preparer_donnees_de_mesure() {
    let Some(chemin) = std::env::var_os("NOTE36_MESURE_DONNEES").map(PathBuf::from) else {
        return;
    };
    let cjk = std::env::var_os("NOTE36_MESURE_CJK").is_some();
    std::fs::create_dir_all(&chemin).unwrap();
    let (m, _) = Magasin::ouvrir(Emplacement::dans(&chemin)).unwrap();
    let trousseau = Trousseau::nouveau();
    let ops = Operations::new(&m, &trousseau);
    let texte = if cjk {
        "ジャン\n中文笔记 — 简体字\n한국어 메모\nCourses du samedi"
    } else {
        "Courses du samedi\nFarine T55\nBeurre doux"
    };
    ops.creer_note_rapide(texte).unwrap();
    let p = ops.creer_dossier(None, "Travail", 3).unwrap();
    ops.creer_note(Some(&p), "Planning", 0, blocs_depuis_texte(texte))
        .unwrap();
}
