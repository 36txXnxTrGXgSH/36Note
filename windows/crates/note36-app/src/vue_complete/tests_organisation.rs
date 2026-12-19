//! FR-056 : tri, épingler, couleurs, notes temporaires, recherche globale.

use std::sync::Arc;

use note36_core::arborescence::Entree;
use note36_core::donnees_pc::{Config, TriPages};
use note36_core::magasin::{Emplacement, Magasin};
use note36_core::modele::{Block, Item};
use note36_core::operations::Operations;
use note36_core::trousseau::Trousseau;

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
    let chemin = std::env::temp_dir().join(format!(
        "36note-test-vue-organisation-{nom}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&chemin);
    std::fs::create_dir_all(&chemin).unwrap();
    let (m, _) = Magasin::ouvrir(Emplacement::dans(&chemin)).unwrap();
    (Dossier(chemin), Arc::new(m))
}

fn item(m: &Magasin, id: &str) -> Item {
    m.lire().unwrap().iter().find(|i| i.id == id).cloned().unwrap()
}

fn bloc(texte: &str) -> Vec<Block> {
    vec![Block {
        text: texte.to_owned(),
        ..Block::default()
    }]
}

fn vue(m: &Arc<Magasin>, t: &Arc<Trousseau>) -> VueComplete {
    VueComplete::ouvrir(m, Arc::clone(t), || {})
}

/// Titres de la section ouverte, dans l'ordre affiché.
fn titres(v: &VueComplete) -> Vec<String> {
    v.section()
        .map(|s| {
            s.entrees
                .iter()
                .map(|e| match e {
                    Entree::Page(p) => p.titre.clone(),
                    Entree::Groupe(g) => g.titre.clone(),
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Section « Idées » : « Banane » (manuel 0, activité moyenne), « abricot » (1, la plus
/// récente), « Cerise » (2, la plus ancienne), « Écorce » (3) ; rend (section, ids).
fn section_de_quatre(m: &Magasin, t: &Trousseau) -> (String, Vec<String>) {
    let ops = Operations::new(m, t);
    let p = ops.creer_dossier(None, "Perso", 2).unwrap();
    let s = ops.creer_dossier(Some(&p), "Idées", 3).unwrap();
    let mut ids = Vec::new();
    for (rang, titre) in ["Banane", "abricot", "Cerise", "Écorce"].iter().enumerate() {
        let id = ops.creer_note(Some(&s), titre, 0, bloc(titre)).unwrap();
        ops.definir_position(&id, i32::try_from(rang).unwrap()).unwrap();
        ids.push(id);
    }
    m.modifier(|base| {
        for (id, activite) in [
            (&ids[0], 2_000),
            (&ids[1], 3_000),
            (&ids[2], 1_000),
            (&ids[3], 1_500),
        ] {
            let i = base.iter_mut().find(|i| &i.id == id).unwrap();
            i.updated_at = activite;
            i.opened_at = 0;
            i.created_at = 0;
        }
        Ok::<_, note36_core::magasin::ErreurMagasin>(())
    })
    .unwrap();
    (s, ids)
}

/// Critère 1 : manuel, alphabétique (à la française), récent ; épinglées en tête ; retenu par
/// section dans `config.json`.
#[test]
fn tri_des_pages_epinglees_en_tete() {
    let (_d, m) = magasin("tri");
    let t = Arc::new(Trousseau::nouveau());
    let (s, ids) = section_de_quatre(&m, &t);
    let mut v = vue(&m, &t);
    assert_eq!(v.tri_actuel(), TriPages::Manuel);
    assert_eq!(titres(&v), ["Banane", "abricot", "Cerise", "Écorce"]);
    v.appliquer(Action::Trier {
        section: s.clone(),
        tri: TriPages::Alphabetique,
    });
    v.rafraichir();
    assert_eq!(titres(&v), ["abricot", "Banane", "Cerise", "Écorce"]);
    v.appliquer(Action::Trier {
        section: s.clone(),
        tri: TriPages::Recent,
    });
    v.rafraichir();
    assert_eq!(titres(&v), ["abricot", "Banane", "Écorce", "Cerise"]);
    // Épinglée : en tête dans chaque tri.
    v.appliquer(Action::Epingler {
        id: ids[2].clone(),
        epingle: true,
    });
    v.attendre_ecritures();
    assert!(item(&m, &ids[2]).pinned);
    assert_eq!(titres(&v), ["Cerise", "abricot", "Banane", "Écorce"]);
    for (tri, attendu) in [
        (TriPages::Alphabetique, ["Cerise", "abricot", "Banane", "Écorce"]),
        (TriPages::Manuel, ["Cerise", "Banane", "abricot", "Écorce"]),
    ] {
        v.appliquer(Action::Trier {
            section: s.clone(),
            tri,
        });
        v.rafraichir();
        assert_eq!(titres(&v), attendu, "{tri:?}");
    }
    // Retenu par section : le manuel n'est pas écrit, les autres le sont.
    v.appliquer(Action::Trier {
        section: s.clone(),
        tri: TriPages::Recent,
    });
    let ctx = egui::Context::default();
    v.retenir(&ctx);
    v.attendre_ecritures();
    let config = m.lire_fichier::<Config>().unwrap().valeur;
    assert_eq!(
        config.vue_complete.tris.get(&s).map(String::as_str),
        Some("recent")
    );
    let v2 = vue(&m, &t);
    assert_eq!(v2.tri_actuel(), TriPages::Recent);
    assert_eq!(titres(&v2)[0], "Cerise");
}

/// Critères 2 et 3 : épingler, couleur d'une page, note temporaire ; 📌 et ⏳ dans la liste
/// (glyphes présents dans les polices de l'application).
#[test]
fn epingler_colorer_temporaire() {
    let (_d, m) = magasin("marques");
    let t = Arc::new(Trousseau::nouveau());
    let (_, ids) = section_de_quatre(&m, &t);
    let mut v = vue(&m, &t);
    v.appliquer(Action::Epingler {
        id: ids[0].clone(),
        epingle: true,
    });
    v.appliquer(Action::Colorer {
        id: ids[0].clone(),
        couleur: 28,
    });
    v.appliquer(Action::DemanderTemporaire(ids[1].clone()));
    assert!(v.temporaire.est_ouvert(), "fenêtre de FR-044 ouverte");
    let echeance = maintenant_ms() + 3_600_000;
    v.ecrire(ecriture::OperationVue::Expiration {
        id: ids[1].clone(),
        expiration: Some(echeance),
    });
    v.attendre_ecritures();
    let a = item(&m, &ids[0]);
    assert!(a.pinned);
    assert_eq!(a.color_index, 28);
    assert_eq!(item(&m, &ids[1]).expires_at, Some(echeance));
    let theme = Prereglage::Sombre.theme(Mode::Complete);
    let ctx = egui::Context::default();
    let sortie = ctx.run(egui::RawInput::default(), |ctx| {
        v.afficher(ctx, &theme, &mut |_| {})
    });
    let mut tout = String::new();
    for forme in &sortie.shapes {
        if let egui::Shape::Text(texte) = &forme.shape {
            tout.push_str(texte.galley.text());
            tout.push('\n');
        }
    }
    assert!(tout.contains("📌 Banane"), "{tout}");
    assert!(tout.contains("⏳ abricot"), "{tout}");
    assert!(tout.contains("Tri : Manuel"), "{tout}");
    let police = egui::FontId::proportional(13.0);
    assert!(
        ctx.fonts(|f| f.has_glyphs(&police, "📌⏳")),
        "glyphes dessinables"
    );
    // Désépingler.
    v.appliquer(Action::Epingler {
        id: ids[0].clone(),
        epingle: false,
    });
    v.attendre_ecritures();
    assert!(!item(&m, &ids[0]).pinned);
}

/// Critère 5 : recherche globale (Ctrl+Maj+F) sur toutes les notes, clic = ouvrir la page,
/// même dans un autre portefeuille ; rien de ce qui est sous un coffre fermé.
#[test]
fn recherche_globale_ouvre_la_page() {
    let (_d, m) = magasin("globale");
    let t = Arc::new(Trousseau::nouveau());
    section_de_quatre(&m, &t);
    let ops = Operations::new(&m, &t);
    let travail = ops.creer_dossier(None, "Travail", 5).unwrap();
    let projets = ops.creer_dossier(Some(&travail), "Projets", 6).unwrap();
    let cible = ops
        .creer_note(Some(&projets), "Compte rendu", 0, bloc("Réunion du lundi"))
        .unwrap();
    let coffre = ops.creer_dossier(None, "Coffre", 7).unwrap();
    let cachee = ops.creer_dossier(Some(&coffre), "Cachée", 8).unwrap();
    ops.creer_note(Some(&cachee), "Réunion secrète", 0, bloc("Réunion"))
        .unwrap();
    ops.proteger(&coffre, "mot-de-passe-invente", false).unwrap();
    ops.fermer(&coffre);
    let mut v = vue(&m, &t);
    // Ctrl+Maj+F ouvre la fenêtre.
    let theme = Prereglage::Sombre.theme(Mode::Complete);
    let ctx = egui::Context::default();
    let entree = egui::RawInput {
        events: vec![egui::Event::Key {
            key: egui::Key::F,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
        }],
        modifiers: egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
        ..egui::RawInput::default()
    };
    let _ = ctx.run(entree, |ctx| v.afficher(ctx, &theme, &mut |_| {}));
    assert!(v.globale.is_some(), "Ctrl+Maj+F ouvre la recherche globale");
    v.globale.as_mut().unwrap().requete = "Réunion".to_owned();
    v.chercher_partout();
    let resultats: Vec<String> = v
        .globale
        .as_ref()
        .unwrap()
        .resultats
        .iter()
        .map(|r| r.titre.clone())
        .collect();
    assert_eq!(resultats, ["Compte rendu"], "rien sous le coffre fermé");
    assert_ne!(v.choix.page.as_deref(), Some(cible.as_str()));
    v.appliquer(Action::OuvrirPage(cible.clone()));
    v.rafraichir();
    assert_eq!(v.choix.page.as_deref(), Some(cible.as_str()));
    assert_eq!(v.fil_d_ariane(), "Travail › Projets › Compte rendu");
    assert!(v.globale.is_none(), "fenêtre fermée");
}

/// Exigence : rendu des seules zones visibles. 300 pages, fenêtre de 600 points : seules les
/// lignes visibles de la colonne des pages sont dessinées.
#[test]
fn colonne_des_pages_dessine_le_visible() {
    let (_d, m) = magasin("visible");
    let t = Arc::new(Trousseau::nouveau());
    let ops = Operations::new(&m, &t);
    let p = ops.creer_dossier(None, "Perso", 2).unwrap();
    let s = ops.creer_dossier(Some(&p), "Beaucoup", 3).unwrap();
    for n in 0..300 {
        let id = ops
            .creer_note(Some(&s), &format!("Page n°{n:03}"), 0, Vec::new())
            .unwrap();
        ops.definir_position(&id, n).unwrap();
    }
    let mut v = vue(&m, &t);
    let theme = Prereglage::Sombre.theme(Mode::Complete);
    let ctx = egui::Context::default();
    let entree = || egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1200.0, 600.0),
        )),
        ..egui::RawInput::default()
    };
    let mut dessinees = 0;
    for _ in 0..2 {
        let sortie = ctx.run(entree(), |ctx| v.afficher(ctx, &theme, &mut |_| {}));
        dessinees = sortie
            .shapes
            .iter()
            .filter(|f| matches!(&f.shape, egui::Shape::Text(t) if t.galley.text().starts_with("Page n°")))
            .count();
    }
    assert!(dessinees > 5, "les premières lignes sont dessinées ({dessinees})");
    assert!(dessinees < 30, "{dessinees} lignes dessinées sur 300");
}

/// FR-068 : barre d'état — portefeuille, sections, pages, synchro, mots mis à jour à la frappe.
#[test]
fn barre_d_etat_et_mots_a_la_frappe() {
    let (_d, m) = magasin("etat");
    let t = Arc::new(Trousseau::nouveau());
    let ops = Operations::new(&m, &t);
    let p = ops.creer_dossier(None, "Travail", 2).unwrap();
    let s = ops.creer_dossier(Some(&p), "Projets", 3).unwrap();
    ops.creer_dossier(Some(&p), "Archives", 4).unwrap();
    let page = ops
        .creer_note(Some(&s), "Compte rendu", 0, bloc("l'été du porte-monnaie"))
        .unwrap();
    ops.creer_note(Some(&s), "Autre", 0, Vec::new()).unwrap();
    let mut v = vue(&m, &t);
    v.appliquer(Action::ChoisirPage(page.clone()));
    v.suivre_editeur(std::time::Instant::now());
    let theme = Prereglage::Sombre.theme(Mode::Complete);
    let ctx = egui::Context::default();
    let ecran = |v: &mut VueComplete| {
        let sortie = ctx.run(egui::RawInput::default(), |ctx| {
            v.afficher(ctx, &theme, &mut |_| {})
        });
        let mut tout = String::new();
        for forme in &sortie.shapes {
            if let egui::Shape::Text(texte) = &forme.shape {
                tout.push_str(texte.galley.text());
                tout.push('\n');
            }
        }
        tout
    };
    let tout = ecran(&mut v);
    assert!(
        tout.contains("Portefeuille « Travail » · 2 sections · 2 pages"),
        "{tout}"
    );
    assert!(tout.contains("Aucune synchronisation"), "{tout}");
    assert!(tout.contains("3 mots"), "{tout}");
    // Frappe : le compte suit.
    let ed = v.editeur.as_mut().expect("éditeur ouvert");
    let edition = &mut ed.redaction_mut().edition;
    edition.fin(false, true);
    edition.inserer(" et deux mots");
    ed.suivre_modifications(std::time::Instant::now());
    v.derniere_synchro = "Dernière synchro : téléphone 09:40".to_owned();
    let tout = ecran(&mut v);
    assert!(tout.contains("6 mots"), "{tout}");
    assert!(tout.contains("Dernière synchro : téléphone 09:40"), "{tout}");
    v.tout_enregistrer();
    v.attendre_ecritures();
}
