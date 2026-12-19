//! Barre d'état de la vue complète (FR-068, cahier § 1.1) : 28 px sur toute la largeur.
//!
//! « Portefeuille « Travail » · 4 sections · 27 pages » à gauche ; « Dernière synchro : … »
//! (« Aucune synchronisation » sans source) et « 142 mots » à droite.
//!
//! - Tout à droite, le réglage du zoom du texte (`zoom::curseur`, FR-123), le même qu'en mode
//!   rapide.
//! - Pages comptées : celles dont le nom est visible (rien de ce qui est rangé sous un coffre
//!   fermé, FR-111).
//! - Mots de la page ouverte : texte des blocs et des cellules de tableau ([`compter_mots`]),
//!   recalculé quand le document change (génération de l'édition), donc à la frappe.

use egui::{Align, Layout, RichText};
use note36_core::modele::Block;

use super::VueComplete;
use super::selection::pages_a_plat;
use crate::theme::Theme;

/// Hauteur de la barre.
pub const HAUTEUR: f32 = 28.0;
/// Texte quand aucune source de synchronisation n'a encore servi.
pub const AUCUNE_SYNCHRO: &str = "Aucune synchronisation";

/// Mots d'un texte, comme Word : séparés par les espaces et la ponctuation ; une apostrophe
/// (' ou ’) ou un trait d'union (-, ‐, ‑) entre deux lettres ou chiffres ne coupe pas
/// (« l'été », « porte-monnaie » = 1 mot). Lettres et chiffres de toutes les écritures ; les
/// accents combinants (U+0300 à U+036F) restent dans le mot.
pub fn compter_mots(texte: &str) -> usize {
    let lettres: Vec<char> = texte.chars().collect();
    let mut mots = 0;
    let mut dans_un_mot = false;
    for (i, &c) in lettres.iter().enumerate() {
        let du_mot = c.is_alphanumeric()
            || (dans_un_mot && est_accent_combinant(c))
            || (dans_un_mot && est_liaison(c) && lettres.get(i + 1).is_some_and(|s| s.is_alphanumeric()));
        if du_mot && !dans_un_mot {
            mots += 1;
        }
        dans_un_mot = du_mot;
    }
    mots
}

fn est_liaison(c: char) -> bool {
    matches!(c, '\'' | '’' | '-' | '\u{2010}' | '\u{2011}')
}

fn est_accent_combinant(c: char) -> bool {
    ('\u{0300}'..='\u{036f}').contains(&c)
}

/// Mots d'une page : texte des blocs et de chaque cellule de tableau.
pub fn mots_de_la_page(blocs: &[Block]) -> usize {
    blocs
        .iter()
        .map(|b| {
            compter_mots(&b.text)
                + b.table.as_ref().map_or(0, |t| {
                    t.rows.iter().flatten().map(|cellule| compter_mots(cellule)).sum()
                })
        })
        .sum()
}

/// « 1 page », « 27 pages », « 0 mot ».
pub fn quantite(n: usize, singulier: &str, pluriel: &str) -> String {
    format!("{n} {}", if n <= 1 { singulier } else { pluriel })
}

impl VueComplete {
    /// Texte de gauche : portefeuille, sections, pages.
    pub(crate) fn texte_etat(&self) -> String {
        let Some(p) = self.portefeuille() else {
            return String::new();
        };
        let pages = p
            .sections
            .iter()
            .flat_map(|s| pages_a_plat(&s.entrees))
            .filter(|page| !self.nom_masque(&page.id))
            .count();
        format!(
            "Portefeuille « {} » · {} · {}",
            p.titre,
            quantite(p.sections.len(), "section", "sections"),
            quantite(pages, "page", "pages")
        )
    }

    /// Mots de la page ouverte dans l'éditeur (recalculés seulement si le document a changé).
    pub(crate) fn mots(&mut self) -> Option<usize> {
        let id = self.choix.page.clone()?;
        let ed = self.editeur.as_mut().filter(|e| e.id() == id)?;
        let generation = ed.redaction_mut().edition.generation;
        if let Some((page, gen_compte, n)) = &self.compte_mots
            && *page == id
            && *gen_compte == generation
        {
            return Some(*n);
        }
        let n = mots_de_la_page(&ed.blocs());
        self.compte_mots = Some((id, generation, n));
        Some(n)
    }

    /// Dessine la barre en bas de la fenêtre (à appeler avant les colonnes : toute la largeur).
    pub(super) fn afficher_etat(&mut self, ctx: &egui::Context, theme: &Theme) {
        let gauche = self.texte_etat();
        let mots = self.mots();
        let synchro = if self.derniere_synchro.is_empty() {
            AUCUNE_SYNCHRO.to_owned()
        } else {
            self.derniere_synchro.clone()
        };
        dessiner_etat(ctx, theme, &gauche, mots, &synchro);
    }
}

/// Marge intérieure, à gauche et à droite.
const MARGE: f32 = 10.0;
/// Place en dessous de laquelle le texte de gauche de la barre d'état n'est pas posé.
const PLACE_GAUCHE_MIN: f32 = 24.0;

/// Barre d'état de la vue complète : `gauche` à gauche ; à droite la synchro, les mots de la
/// page et, tout à droite, le zoom. La droite est posée d'abord et la gauche prend la place qui
/// reste, tronquée : à 480 points de large, rien ne se chevauche.
pub(super) fn dessiner_etat(
    ctx: &egui::Context,
    theme: &Theme,
    gauche: &str,
    mots: Option<usize>,
    synchro: &str,
) {
    egui::TopBottomPanel::bottom("vc_etat")
        .exact_height(HAUTEUR)
        .show_separator_line(false)
        // Le trait du cadre est peint, pas porté par le cadre : egui ajoute ce trait à la hauteur
        // fixe du panneau (30 points au lieu de 28, bord bas hors de la fenêtre ; revue de
        // FR-127), comme pour la colonne repliée des portefeuilles.
        .frame(
            egui::Frame::NONE
                .fill(theme.fond_panneau)
                .inner_margin(egui::Margin::symmetric(MARGE as i8, 0)),
        )
        .show(ctx, |ui| {
            ui.painter().rect_stroke(
                ui.max_rect().expand2(egui::vec2(MARGE, 0.0)),
                egui::CornerRadius::ZERO,
                egui::Stroke::new(1.0_f32, theme.bordure),
                egui::StrokeKind::Inside,
            );
            let texte = |t: &str| RichText::new(t).size(12.0).color(theme.texte_secondaire);
            ui.horizontal_centered(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    // Réglage du zoom du texte, tout à droite (FR-123).
                    crate::zoom::curseur(ui, theme, 12.0, crate::zoom::LARGEUR_VUE_COMPLETE);
                    ui.add_space(16.0);
                    if let Some(n) = mots {
                        ui.add(egui::Label::new(texte(&quantite(n, "mot", "mots"))).selectable(false));
                        ui.add_space(16.0);
                    }
                    ui.add(egui::Label::new(texte(synchro)).truncate().selectable(false));
                    // Sans place (fenêtre étroite), ni l'espace ni la gauche ne sont posés : ils
                    // sortaient de la barre à gauche (FR-127).
                    if ui.available_width() >= 16.0 + PLACE_GAUCHE_MIN {
                        ui.add_space(16.0);
                        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                            ui.add(egui::Label::new(texte(gauche)).truncate().selectable(false));
                        });
                    }
                });
            });
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mots_comme_word() {
        for (texte, attendu) in [
            ("", 0),
            ("   \n\t", 0),
            ("Bonjour", 1),
            ("Bonjour, le monde !", 3),
            ("l'été", 1),
            ("aujourd’hui", 1),
            ("porte-monnaie", 1),
            ("porte\u{2011}clés", 1),
            ("« citation »", 1),
            ("fin- début", 2),
            ("-tiret seul", 2),
            ("l' espace", 2),
            ("12 000 euros", 3),
            ("e\u{301}te\u{301} chaud", 2),
            ("un.deux;trois", 3),
            ("Ωμέγα 東京", 2),
            ("😀", 0),
        ] {
            assert_eq!(compter_mots(texte), attendu, "« {texte} »");
        }
    }

    #[test]
    fn mots_des_blocs_et_des_cellules() {
        let bloc = |texte: &str| Block {
            text: texte.to_owned(),
            ..Block::default()
        };
        let mut tableau = bloc("");
        tableau.table = Some(note36_core::modele::TableData {
            rows: vec![
                vec!["Nom".into(), "Quantité".into()],
                vec!["pommes de terre".into(), "3".into()],
            ],
            ..Default::default()
        });
        assert_eq!(mots_de_la_page(&[bloc("Liste des courses"), tableau]), 3 + 6);
    }

    #[test]
    fn singulier_et_pluriel() {
        assert_eq!(quantite(0, "mot", "mots"), "0 mot");
        assert_eq!(quantite(1, "page", "pages"), "1 page");
        assert_eq!(quantite(27, "page", "pages"), "27 pages");
    }

    /// Revue de FR-127 : la barre mesure exactement [`HAUTEUR`] points et rien d'elle ne sort de
    /// la fenêtre. egui ajoute le trait du cadre d'un panneau à sa hauteur fixe : avec le trait
    /// porté par le cadre, la barre mesurait 30 points et son bord bas sortait de 2 points.
    #[test]
    fn hauteur_exacte_rien_ne_sort_en_bas() {
        use crate::mode::{Mode, TAILLE_MINIMALE};
        let theme = crate::theme::Prereglage::Sombre.theme(Mode::Complete);
        let ctx = egui::Context::default();
        for (zoom, largeur) in [(1.0, TAILLE_MINIMALE.x), (3.0, TAILLE_MINIMALE.x), (1.0, 1000.0)] {
            crate::redaction::definir_zoom(&ctx, zoom);
            let fenetre = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(largeur, 600.0));
            let attendu = egui::Rect::from_min_max(egui::pos2(0.0, 600.0 - HAUTEUR), fenetre.max);
            let mut reste = egui::Rect::NOTHING;
            let mut sortie = None;
            for _ in 0..2 {
                let entree = egui::RawInput {
                    screen_rect: Some(fenetre),
                    ..Default::default()
                };
                sortie = Some(ctx.run(entree, |ctx| {
                    dessiner_etat(ctx, &theme, "Portefeuille « Travail »", Some(42), AUCUNE_SYNCHRO);
                    reste = ctx.available_rect();
                }));
            }
            assert_eq!(
                reste.max.y, attendu.min.y,
                "{zoom} à {largeur} : place laissée au-dessus"
            );
            let mut formes: Vec<egui::Shape> = sortie
                .expect("deux images")
                .shapes
                .into_iter()
                .map(|c| c.shape)
                .collect();
            let (mut fonds, mut traits) = (Vec::new(), Vec::new());
            while let Some(f) = formes.pop() {
                if let egui::Shape::Vec(v) = f {
                    formes.extend(v);
                    continue;
                }
                if let egui::Shape::Rect(r) = &f {
                    if r.fill == theme.fond_panneau {
                        fonds.push(r.rect);
                    }
                    if r.stroke.color == theme.bordure && r.stroke.width > 0.0 {
                        traits.push(r.rect);
                    }
                }
                let bords = f.visual_bounding_rect();
                if bords.is_positive() {
                    assert!(
                        attendu.contains_rect(bords),
                        "{zoom} à {largeur} : {f:?} sort de la barre {attendu:?}"
                    );
                }
            }
            assert!(fonds.contains(&attendu), "{zoom} à {largeur} : fond {fonds:?}");
            assert!(traits.contains(&attendu), "{zoom} à {largeur} : cadre {traits:?}");
        }
        crate::redaction::definir_zoom(&ctx, 1.0);
    }

    #[test]
    fn largeur_minimale_le_zoom_ne_chevauche_rien() {
        use crate::mode::{Mode, TAILLE_MINIMALE};
        let theme = crate::theme::Prereglage::Sombre.theme(Mode::Complete);
        let ctx = egui::Context::default();
        let gauche = "Portefeuille « Travail en cours » · 12 sections · 345 pages";
        for (zoom, largeur) in [(1.0, TAILLE_MINIMALE.x), (3.0, TAILLE_MINIMALE.x), (1.0, 1000.0)] {
            crate::redaction::definir_zoom(&ctx, zoom);
            let mut sortie = None;
            for _ in 0..2 {
                let entree = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(largeur, TAILLE_MINIMALE.y),
                    )),
                    ..Default::default()
                };
                sortie = Some(ctx.run(entree, |ctx| {
                    dessiner_etat(ctx, &theme, gauche, Some(12_345), AUCUNE_SYNCHRO);
                }));
            }
            let sortie = sortie.expect("deux images");
            // À 480 points, la gauche cède la place ; plus large, elle est entière.
            let mut complets = vec!["12345 mots", AUCUNE_SYNCHRO];
            if largeur > 900.0 {
                complets.push(gauche);
            }
            // Intérieur : 10 points de marge (le trait d'un point du cadre est peint dedans).
            crate::zoom::verifier_barre_sans_chevauchement(
                &ctx,
                &sortie,
                largeur - 10.0,
                12.0,
                crate::zoom::LARGEUR_VUE_COMPLETE,
                &complets,
            );
        }
    }
}
