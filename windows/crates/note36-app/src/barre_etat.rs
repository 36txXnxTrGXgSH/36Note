//! Barre d'état du mode rapide (FR-040, cahier § 1.2) : 22 px, texte 11 px, couleurs du thème.
//!
//! `Ln 3, Col 14 · 245 car. (sél. 12)` à gauche ; `Notes rapides · 12 · Enregistré` à droite.
//!
//! - `Ln` et `Col` partent de 1, sur les lignes logiques du document (une par paragraphe ou par
//!   ligne d'un bloc, pas les rangées repliées) ; la colonne compte des caractères (un émoji
//!   simple = 1), comme le curseur de l'éditeur.
//! - `n car.` : caractères du texte de la note sans les sauts de ligne (lignes atomiques —
//!   tableau, image — non comptées) ; avec une sélection, « (sél. k) » en plus.
//! - État : « Enregistré », « Enregistrement… » (écriture partie au fil d'écriture),
//!   « Modifié » (texte en attente), « Erreur d'enregistrement », « Protégée — verrouillée ».
//! - Note active modifiée par l'IA (FR-047) : « modifiée par l'IA il y a 2 min » à gauche,
//!   cliquable vers la ligne du journal (`afficher` rend vrai au clic).
//! - Version portable (FR-131) : « portable » entre le zoom et l'état.
//! - Tout à droite, le réglage du zoom du texte (`zoom::curseur`, FR-123) : « − », curseur,
//!   « + », pourcentage (clic = 100 %).
//! - Historique d'annulation remis à zéro (texte remplacé de l'extérieur, FR-041) : « Historique
//!   d'annulation remis à zéro » pendant [`DUREE_MESSAGE`].

use egui::{Align, FontId, Layout, RichText, Stroke, UiBuilder};
use note36_core::lignes::{Document, Position};

use crate::theme::Theme;

/// Hauteur de la barre (maquette, 22 px), celle que la zone de rédaction réserve.
pub const HAUTEUR: f32 = crate::redaction::BARRE_ETAT;
/// Taille du texte.
pub const TAILLE_TEXTE: f32 = 11.0;
/// Durée d'affichage d'un message passager.
pub const DUREE_MESSAGE: std::time::Duration = std::time::Duration::from_secs(3);
/// Message quand l'historique d'annulation a été remis à zéro (FR-041).
pub const HISTORIQUE_EFFACE: &str = "Historique d’annulation remis à zéro";

/// État d'enregistrement montré à droite.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EtatNote {
    Enregistre,
    EnCours,
    Modifie,
    Erreur,
    Verrouillee,
}

impl EtatNote {
    pub fn libelle(self) -> &'static str {
        match self {
            EtatNote::Enregistre => "Enregistré",
            EtatNote::EnCours => "Enregistrement…",
            EtatNote::Modifie => "Modifié",
            EtatNote::Erreur => "Erreur d’enregistrement",
            EtatNote::Verrouillee => "Protégée — verrouillée",
        }
    }
}

/// Ce que la barre montre.
#[derive(Clone, Debug, PartialEq)]
pub struct Infos {
    /// Position et comptes de la note active (aucune si pas d'onglet ou note verrouillée).
    pub position: Option<Comptes>,
    /// Nom du dossier rapide.
    pub dossier: String,
    /// Nombre de notes rapides.
    pub nombre: usize,
    /// État de la note active (aucun sans onglet).
    pub etat: Option<EtatNote>,
    /// Message passager (historique d'annulation remis à zéro).
    pub message: Option<&'static str>,
    /// « modifiée par l'IA il y a 2 min » (FR-047), cliquable.
    pub ia: Option<String>,
}

/// Position du curseur et comptes de caractères.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Comptes {
    /// Ligne, à partir de 1.
    pub ligne: usize,
    /// Colonne, à partir de 1.
    pub colonne: usize,
    pub caracteres: usize,
    /// Caractères sélectionnés (sauts de ligne exclus), 0 sans sélection.
    pub selection: usize,
}

/// Nombre de caractères d'une ligne de texte (0 pour une ligne atomique ou absente).
fn longueur(doc: &Document, n: usize) -> usize {
    doc.texte(n).map_or(0, |(t, _)| t.chars().count())
}

/// Caractères du document sans les sauts de ligne.
pub fn nb_caracteres(doc: &Document) -> usize {
    (0..doc.nb_lignes()).map(|n| longueur(doc, n)).sum()
}

/// Caractères entre deux positions (dans n'importe quel ordre), sauts de ligne exclus.
pub fn nb_selection(doc: &Document, a: Position, b: Position) -> usize {
    let (debut, fin) = if a <= b { (a, b) } else { (b, a) };
    if debut.ligne == fin.ligne {
        return fin.colonne.saturating_sub(debut.colonne);
    }
    let premiere = longueur(doc, debut.ligne).saturating_sub(debut.colonne);
    let milieu: usize = (debut.ligne + 1..fin.ligne).map(|n| longueur(doc, n)).sum();
    premiere + milieu + fin.colonne.min(longueur(doc, fin.ligne))
}

/// Comptes d'un document pour ce curseur et cette ancre de sélection.
pub fn comptes(doc: &Document, curseur: Position, ancre: Option<Position>) -> Comptes {
    Comptes {
        ligne: curseur.ligne + 1,
        colonne: curseur.colonne + 1,
        caracteres: nb_caracteres(doc),
        selection: ancre.map_or(0, |a| nb_selection(doc, a, curseur)),
    }
}

/// Texte de gauche : « Ln 3, Col 14 · 245 car. (sél. 12) ».
pub fn texte_gauche(c: &Comptes) -> String {
    let mut t = format!("Ln {}, Col {} · {} car.", c.ligne, c.colonne, c.caracteres);
    if c.selection > 0 {
        t.push_str(&format!(" (sél. {})", c.selection));
    }
    t
}

/// Texte de droite : « Notes rapides · 12 · Enregistré ».
pub fn texte_droite(infos: &Infos) -> String {
    let mut t = format!("{} · {}", infos.dossier, infos.nombre);
    if let Some(etat) = infos.etat {
        t.push_str(" · ");
        t.push_str(etat.libelle());
    }
    t
}

/// Mention de la version portable (FR-131), affichée entre le zoom et l'état.
pub fn mention_portable(portable: bool) -> Option<&'static str> {
    portable.then_some(crate::portable::MENTION)
}

/// Dessine la barre en bas de la fenêtre ; rend vrai si la mention « modifiée par l'IA » a été
/// cliquée.
pub fn afficher(ctx: &egui::Context, theme: &Theme, infos: &Infos) -> bool {
    let mut ia_cliquee = false;
    egui::TopBottomPanel::bottom("barre_etat_rapide")
        .exact_height(HAUTEUR)
        .show_separator_line(false)
        .frame(egui::Frame::NONE.fill(theme.fond_barre_etat))
        .show(ctx, |ui| {
            let barre = ui.max_rect();
            ui.painter()
                .hline(barre.x_range(), barre.top(), Stroke::new(1.0_f32, theme.bordure));
            let police = FontId::proportional(TAILLE_TEXTE);
            let interieur = barre.shrink2(egui::vec2(10.0, 0.0));
            ui.scope_builder(
                UiBuilder::new()
                    .max_rect(interieur)
                    .layout(Layout::left_to_right(Align::Center)),
                |ui| {
                    // La droite d'abord (zoom tout à droite, puis l'état), la gauche ensuite dans
                    // la place qui reste, tronquée : à 480 points de large, rien ne se chevauche.
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        // Réglage du zoom du texte, tout à droite (FR-123).
                        crate::zoom::curseur(ui, theme, TAILLE_TEXTE, crate::zoom::LARGEUR_RAPIDE);
                        ui.add_space(12.0);
                        if let Some(mention) = mention_portable(crate::portable::ACTIF) {
                            ui.label(
                                RichText::new(mention)
                                    .font(police.clone())
                                    .color(theme.texte_attenue),
                            )
                            .on_hover_text(crate::portable::EXPLICATION);
                            ui.add_space(12.0);
                        }
                        let couleur = match infos.etat {
                            Some(EtatNote::Erreur) => theme.erreur,
                            _ => theme.texte_secondaire,
                        };
                        ui.label(
                            RichText::new(texte_droite(infos))
                                .font(police.clone())
                                .color(couleur),
                        );
                        ui.add_space(12.0);
                        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
                            if let Some(c) = &infos.position {
                                ui.label(
                                    RichText::new(texte_gauche(c))
                                        .font(police.clone())
                                        .color(theme.texte_secondaire),
                                );
                            }
                            if let Some(message) = infos.message {
                                ui.label(
                                    RichText::new(format!(" · {message}"))
                                        .font(police.clone())
                                        .color(theme.avertissement),
                                );
                            }
                            if let Some(ia) = &infos.ia {
                                ui.label(
                                    RichText::new(" · ")
                                        .font(police.clone())
                                        .color(theme.texte_secondaire),
                                );
                                ia_cliquee = ui
                                    .add(
                                        egui::Label::new(
                                            RichText::new(ia).font(police.clone()).color(theme.lien),
                                        )
                                        .sense(egui::Sense::click()),
                                    )
                                    .on_hover_text("Voir dans « Modifications par l’IA »")
                                    .clicked();
                            }
                        });
                    });
                },
            );
        });
    ia_cliquee
}

#[cfg(test)]
mod tests {
    use super::*;
    use note36_core::rapide::blocs_depuis_texte;

    #[test]
    fn mention_de_la_version_portable() {
        assert_eq!(mention_portable(true), Some("portable"));
        assert_eq!(mention_portable(false), None);
    }

    fn doc(texte: &str) -> Document {
        Document::depuis_blocs(blocs_depuis_texte(texte))
    }

    #[test]
    fn comptes_avec_accents_et_emojis() {
        let d = doc("Été 👍\nça va");
        assert_eq!(nb_caracteres(&d), 5 + 5, "sans les sauts de ligne, un émoji = 1");
        let c = comptes(&d, Position::new(0, 5), None);
        assert_eq!(
            (c.ligne, c.colonne),
            (1, 6),
            "à partir de 1, colonne en caractères"
        );
        assert_eq!(texte_gauche(&c), "Ln 1, Col 6 · 10 car.");
    }

    #[test]
    fn selection_sur_plusieurs_lignes() {
        let d = doc("abc\ndéf\nghij");
        // De « b » (ligne 1, col 1) à « gh| » (ligne 3, col 2) : « bc » + « déf » + « gh ».
        let n = nb_selection(&d, Position::new(0, 1), Position::new(2, 2));
        assert_eq!(n, 2 + 3 + 2);
        assert_eq!(
            nb_selection(&d, Position::new(2, 2), Position::new(0, 1)),
            n,
            "sens inverse"
        );
        assert_eq!(nb_selection(&d, Position::new(1, 1), Position::new(1, 3)), 2);
        let c = comptes(&d, Position::new(2, 2), Some(Position::new(0, 1)));
        assert_eq!(texte_gauche(&c), "Ln 3, Col 3 · 10 car. (sél. 7)");
    }

    #[test]
    fn etats_et_partie_droite() {
        let mut infos = Infos {
            position: None,
            dossier: "Notes rapides".into(),
            nombre: 12,
            etat: Some(EtatNote::Enregistre),
            message: None,
            ia: None,
        };
        assert_eq!(texte_droite(&infos), "Notes rapides · 12 · Enregistré");
        infos.etat = Some(EtatNote::Verrouillee);
        assert_eq!(
            texte_droite(&infos),
            "Notes rapides · 12 · Protégée — verrouillée"
        );
        infos.etat = None;
        assert_eq!(texte_droite(&infos), "Notes rapides · 12");
        let libelles: Vec<_> = [
            EtatNote::Enregistre,
            EtatNote::EnCours,
            EtatNote::Modifie,
            EtatNote::Erreur,
            EtatNote::Verrouillee,
        ]
        .map(EtatNote::libelle)
        .to_vec();
        assert_eq!(
            libelles,
            [
                "Enregistré",
                "Enregistrement…",
                "Modifié",
                "Erreur d’enregistrement",
                "Protégée — verrouillée"
            ]
        );
    }

    #[test]
    fn hauteur_22_et_texte_11() {
        assert_eq!(HAUTEUR, 22.0);
        assert_eq!(TAILLE_TEXTE, 11.0);
    }

    #[test]
    fn largeur_minimale_le_zoom_ne_chevauche_rien() {
        use crate::mode::{Mode, TAILLE_MINIMALE};
        let theme = crate::theme::Prereglage::Sombre.theme(Mode::Rapide);
        let infos = Infos {
            position: Some(Comptes {
                ligne: 1234,
                colonne: 567,
                caracteres: 123_456,
                selection: 7890,
            }),
            dossier: "Notes rapides".into(),
            nombre: 128,
            etat: Some(EtatNote::Enregistre),
            message: Some("Historique d'annulation remis à zéro"),
            ia: Some("modifiée par l'IA il y a 2 min".into()),
        };
        let ctx = egui::Context::default();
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
                    afficher(ctx, &theme, &infos);
                }));
            }
            let sortie = sortie.expect("deux images");
            // À 480 points, la gauche cède la place ; plus large, elle est entière.
            let mut complets = vec!["Notes rapides · 128 · Enregistré"];
            if largeur > 900.0 {
                complets.push("Ln 1234, Col 567 · 123456 car. (sél. 7890)");
            }
            crate::zoom::verifier_barre_sans_chevauchement(
                &ctx,
                &sortie,
                largeur - 10.0,
                TAILLE_TEXTE,
                crate::zoom::LARGEUR_RAPIDE,
                &complets,
            );
        }
    }
}
