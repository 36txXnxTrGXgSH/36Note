//! Clavier entre les panneaux de la vue complète (FR-119) : F6 passe au panneau suivant
//! (portefeuilles → sections → pages → page, puis on recommence), Maj+F6 au précédent, comme
//! dans OneNote et l'Explorateur de fichiers.
//!
//! - Pendant l'image, chaque panneau note son rectangle et sa **cible** : le widget qui reçoit
//!   le focus quand on y arrive (portefeuille ouvert, onglet de la section ouverte, page ouverte
//!   ou champ de recherche, zone d'écriture de la page). Dans un panneau, les flèches passent
//!   d'une ligne à l'autre et Entrée ouvre (navigation au clavier d'egui).
//! - Le panneau courant est celui dont le rectangle contient le widget qui a le focus ; sans
//!   focus, F6 va au premier panneau et Maj+F6 au dernier.
//! - Une fenêtre (renommage, suppression, recherche globale) garde le clavier : F6 n'y fait rien.
//! - Repère du focus (FR-121) : le widget qui a le focus clavier (élément d'une colonne, onglet,
//!   bouton du ruban…) est entouré d'un contour à la couleur d'accent du thème ; pas les zones de
//!   saisie (champ, zone d'écriture de la page), dont le curseur montre déjà le focus.

use egui::{Color32, Id, Key, KeyboardShortcut, Modifiers, Rect, Stroke, StrokeKind};

use super::VueComplete;
use crate::menus::consommer_exact;

/// Un panneau de la vue complète, dans l'ordre de F6.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Panneau {
    Portefeuilles,
    Sections,
    Pages,
    Page,
}

/// Ordre de F6.
pub const ORDRE: [Panneau; 4] = [
    Panneau::Portefeuilles,
    Panneau::Sections,
    Panneau::Pages,
    Panneau::Page,
];

impl Panneau {
    fn rang(self) -> usize {
        ORDRE.iter().position(|p| *p == self).unwrap_or(0)
    }
}

/// Panneau où aller depuis `actuel` (F6 : suivant ; Maj+F6, `arriere` : précédent) parmi les
/// panneaux `presents`, en recommençant au début après le dernier. Sans panneau courant : le
/// premier (ou le dernier en arrière). `None` si aucun panneau n'est affiché.
pub fn voisin(actuel: Option<Panneau>, arriere: bool, presents: &[Panneau]) -> Option<Panneau> {
    let mut tries: Vec<Panneau> = ORDRE.iter().copied().filter(|p| presents.contains(p)).collect();
    if arriere {
        tries.reverse();
    }
    let Some(actuel) = actuel else {
        return tries.first().copied();
    };
    // Le suivant dans l'ordre (ou le précédent en arrière), même si `actuel` n'est plus affiché.
    let apres = |p: &Panneau| {
        if arriere {
            p.rang() < actuel.rang()
        } else {
            p.rang() > actuel.rang()
        }
    };
    tries
        .iter()
        .copied()
        .find(apres)
        .or_else(|| tries.first().copied())
}

/// Ce que les panneaux ont noté pendant l'image (refait à chaque image).
#[derive(Debug, Default)]
pub struct Reperes {
    rects: Vec<(Panneau, Rect)>,
    /// Cible de chaque panneau : (widget, prioritaire). Une cible prioritaire (l'élément ouvert)
    /// remplace une cible de repli (le premier élément, le champ de recherche).
    cibles: Vec<(Panneau, Id, bool)>,
}

impl Reperes {
    /// Début d'une image : on oublie les rectangles et les cibles.
    pub fn commencer(&mut self) {
        self.rects.clear();
        self.cibles.clear();
    }

    pub fn noter_rect(&mut self, panneau: Panneau, rect: Rect) {
        self.rects.retain(|(p, _)| *p != panneau);
        self.rects.push((panneau, rect));
    }

    pub fn noter_cible(&mut self, panneau: Panneau, id: Id, prioritaire: bool) {
        match self.cibles.iter_mut().find(|(p, _, _)| *p == panneau) {
            Some(c) if prioritaire && !c.2 => *c = (panneau, id, true),
            Some(_) => {}
            None => self.cibles.push((panneau, id, prioritaire)),
        }
    }

    pub fn cible(&self, panneau: Panneau) -> Option<Id> {
        self.cibles
            .iter()
            .find(|(p, _, _)| *p == panneau)
            .map(|(_, id, _)| *id)
    }

    /// Rectangle noté d'un panneau à cette image.
    #[cfg(test)]
    pub fn rect(&self, panneau: Panneau) -> Option<Rect> {
        self.rects.iter().find(|(p, _)| *p == panneau).map(|(_, r)| *r)
    }

    /// Panneaux affichés à cette image.
    pub fn presents(&self) -> Vec<Panneau> {
        self.rects.iter().map(|(p, _)| *p).collect()
    }

    /// Panneau qui contient ce point (le centre du widget qui a le focus).
    pub fn panneau_en(&self, point: egui::Pos2) -> Option<Panneau> {
        self.rects
            .iter()
            .find(|(_, r)| r.contains(point))
            .map(|(p, _)| *p)
    }
}

/// Épaisseur du contour du repère du focus.
pub const EPAISSEUR_REPERE: f32 = 2.0;

/// Peint le repère du focus clavier autour du widget qui l'a, à la couleur `couleur` ; rend son
/// rectangle. Rien pour un champ de saisie (il a un état `TextEdit`) ni quand `saisie` dit que la
/// zone d'écriture de la page a le clavier : leur curseur le montre.
pub fn peindre_repere_du_focus(ctx: &egui::Context, couleur: Color32, saisie: bool) -> Option<Rect> {
    if saisie {
        return None;
    }
    let id = ctx.memory(|m| m.focused())?;
    if egui::text_edit::TextEditState::load(ctx, id).is_some() {
        return None;
    }
    let reponse = ctx.read_response(id)?;
    // Partie visible du widget (une ligne à demi cachée par le défilement n'en déborde pas).
    let rect = reponse.interact_rect;
    if !rect.is_positive() {
        return None;
    }
    ctx.layer_painter(reponse.layer_id).rect_stroke(
        rect.shrink(1.0),
        3.0,
        Stroke::new(EPAISSEUR_REPERE, couleur),
        StrokeKind::Inside,
    );
    Some(rect)
}

impl VueComplete {
    /// Repère du focus de la vue complète (FR-121), à la fin de l'image.
    pub(super) fn reperer_le_focus(&mut self, ctx: &egui::Context, couleur: Color32) {
        let saisie = self
            .editeur
            .as_mut()
            .is_some_and(|e| e.redaction_mut().a_le_focus());
        peindre_repere_du_focus(ctx, couleur, saisie);
    }

    /// F6 / Maj+F6 (fin d'image : les panneaux ont noté leurs rectangles et leurs cibles).
    pub(super) fn passer_de_panneau(&mut self, ctx: &egui::Context) {
        if self.dialogue.is_some() || self.globale.is_some() {
            return;
        }
        // Touches de modification exactes (FR-120, règle du mode rapide) : Alt+F6 ou Ctrl+F6
        // ne valent pas F6.
        let (arriere, avant) = ctx.input_mut(|i| {
            let arriere = consommer_exact(i, &KeyboardShortcut::new(Modifiers::SHIFT, Key::F6));
            let avant = consommer_exact(i, &KeyboardShortcut::new(Modifiers::NONE, Key::F6));
            (arriere, avant)
        });
        if !arriere && !avant {
            return;
        }
        let actuel = ctx
            .memory(|m| m.focused())
            .and_then(|id| ctx.read_response(id))
            .and_then(|r| self.reperes.panneau_en(r.rect.center()));
        let Some(suivant) = voisin(actuel, arriere, &self.reperes.presents()) else {
            return;
        };
        match suivant {
            // L'éditeur prend le focus lui-même en se dessinant, à l'image suivante.
            Panneau::Page => {
                if let Some(ed) = self.editeur.as_mut() {
                    ed.redaction_mut().demander_focus();
                }
            }
            autre => {
                if let Some(id) = self.reperes.cible(autre) {
                    ctx.memory_mut(|m| m.request_focus(id));
                }
            }
        }
        ctx.request_repaint();
    }
}
