//! Images des notes rapides (FR-136) : collées (Ctrl+V, « Coller » d'un menu), déposées,
//! copiées, enregistrées ou tournées comme dans une page de la vue complète, par le même
//! `redaction::InsertionImages` (`redaction/page/insertion.rs`).
//!
//! - Chaque onglet garde son insertion (`Contenu::images`). À chaque image egui, autour de la
//!   zone : sources (Ctrl+V relâché, « Coller », fichiers déposés), puis gestes (Ctrl+C d'une
//!   image choisie, menus) ; la préparation se fait sur un fil à part.
//! - L'écriture du fichier (chiffré sous une clé neuve, `images/<id>.img`) passe par le fil
//!   d'écriture de la session (`Demande::Image`) ; à la réponse, l'onglet pose le bloc IMAGE
//!   après la ligne du curseur, à sa taille d'origine (FR-138), en une étape d'annulation, et
//!   l'enregistrement de la note suit (FR-039). Le bloc n'est jamais posé avant son fichier.
//! - Note protégée : comme en vue complète, la clé de l'image n'existe que dans le bloc, donc
//!   dans le contenu chiffré. Format partagé avec Android (bloc `IMAGE`, `ImageRef`) inchangé.

use egui::Ui;
use note36_core::modele::ImageRef;

use super::session::{Contenu, SessionRapide};
use crate::redaction::{Note, RefusImage};
use crate::theme::Theme;

/// Réveil tant qu'une image est en préparation ou à écrire.
const REVEIL: std::time::Duration = std::time::Duration::from_millis(100);

/// Affiche la note de l'onglet avec ses images : bandeau d'une image refusée, sources, zone de
/// rédaction, gestes ; cadre d'accent pendant que des fichiers sont survolés.
pub fn afficher(contenu: &mut Contenu, ui: &mut Ui, theme: &Theme, note: Note<'_>) {
    if let Some(message) = contenu.images.avis() {
        let texte = format!("Image : {message}");
        super::enregistrement::bandeau(ui, theme.erreur, |ui| {
            ui.label(egui::RichText::new(texte).color(theme.accent_texte));
        });
    }
    let cadre = ui.max_rect();
    let dossier = note.dossier.to_path_buf();
    let survoles = contenu.images.sources(ui, cadre, &mut contenu.redaction);
    contenu.redaction.afficher_note(ui, theme, Some(note));
    contenu
        .images
        .gestes(ui.ctx(), &dossier, &mut contenu.redaction, true);
    if survoles {
        ui.painter().rect_stroke(
            cadre.shrink(2.0),
            4.0,
            egui::Stroke::new(2.0_f32, theme.accent),
            egui::StrokeKind::Inside,
        );
    }
    if contenu.images.en_attente() {
        ui.ctx().request_repaint_after(REVEIL);
    }
}

impl SessionRapide {
    /// Envoie au fil d'écriture les écritures d'images dues (une à la fois par onglet).
    pub(super) fn envoyer_images(&mut self) {
        for onglet in self.onglets.tous_mut() {
            let contenu = &mut onglet.contenu;
            if let Some(demande) = contenu.images.a_poser(&onglet.id, &contenu.redaction) {
                self.ecrivain.envoyer(super::ecrivain::Demande::Image(demande));
            }
        }
    }

    /// Fichier d'image écrit (ou refusé) : rendu à l'onglet de la note `id`, qui pose le bloc.
    /// Onglet fermé ou note reverrouillée entre-temps : rien n'est posé (le fichier, orphelin,
    /// ne désigne aucune note).
    pub(super) fn noter_image(&mut self, id: &str, issue: Result<ImageRef, RefusImage>) {
        let actuel = self.magasin.identifiant_actuel(id);
        let Some(onglet) =
            (self.onglets.tous_mut().iter_mut()).find(|o| o.id == id || Some(&o.id) == actuel.as_ref())
        else {
            return;
        };
        let contenu = &mut onglet.contenu;
        let issue = if contenu.verrouille || contenu.supprimee {
            Err(RefusImage::Indisponible)
        } else {
            issue
        };
        contenu.images.faite(&mut contenu.redaction, issue);
    }
}

#[cfg(test)]
mod tests;
