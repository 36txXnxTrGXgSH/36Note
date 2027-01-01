//! Images des cellules de tableau (FR-141, D-064), dans les notes rapides comme dans la vue
//! complète.
//!
//! - **Format** : `TableData.cellImages` (voir `note36_core::tableaux`) ; une image posée dans une
//!   cellule part en taille automatique (`largeurPc` 0 : sa taille d'origine bornée à une
//!   colonne, `tableau::taille_image_cellule`), sous le texte de la cellule.
//! - **Arrivée** : Ctrl+V d'une image (cellule en saisie, image de cellule choisie, cellules
//!   choisies de la vue complète), « Coller l'image » du menu du tableau, fichier déposé sur une
//!   cellule : [`Redaction::destination_image`] et [`Redaction::cellule_a_l_ecran`] disent la
//!   cellule au propriétaire (`page::insertion`), qui écrit le fichier puis appelle
//!   [`Redaction::poser_image_cellule`].
//! - **Gestes** : un clic choisit l'image (cadre et poignées) ; les poignées des coins changent
//!   sa largeur en gardant ses proportions (Échap abandonne) ; Suppr ou Retour arrière la
//!   retire, Ctrl+C la copie, Ctrl+X la coupe, Ctrl+Maj+→ / ← l'agrandit ou la réduit de 10 % ;
//!   clic droit ou Maj+F10 : le menu de l'image (FR-146) sans « Ajuster », « Aligner » ni
//!   « Monter / Descendre ». Chaque changement fait une étape d'annulation (Ctrl+Z).

use std::path::Path;

use egui::{Event, Key, Pos2, Rect, Stroke, StrokeKind, Ui, Vec2, pos2, vec2};
use note36_core::modele::{ImageRef, TableData};

use super::image_vue::{self, ActionImage, POIGNEE, Poignee, ZONE_POIGNEE};
use super::menu_image::{ChoixImage, EtatImage, Taille};
use super::{Note, Redaction, appui_sur};
use crate::images::LARGEUR_PC_MIN;
use crate::theme::Theme;

/// Entrée du menu d'un tableau : l'image du presse-papiers dans la cellule visée.
pub const COLLER_IMAGE: &str = "Coller l’image";

/// Les quatre coins : une image de cellule est toujours à gauche de sa cellule.
const COINS: [Poignee; 4] = [
    Poignee::HautGauche,
    Poignee::HautDroite,
    Poignee::BasGauche,
    Poignee::BasDroite,
];

/// Une image de cellule : ligne du tableau dans le document, cellule, rang dans la cellule.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ImageCellule {
    pub ligne: usize,
    pub l: usize,
    pub c: usize,
    pub k: usize,
}

/// Glisser d'une poignée d'une image de cellule.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GesteCellule {
    pub(super) image: ImageCellule,
    poignee: Poignee,
    appui: Pos2,
    depart: Vec2,
    max: f32,
    /// Largeur montrée (écran).
    largeur: f32,
}

impl Redaction {
    /// Référence de l'image de cellule `p`, si elle existe encore.
    pub(super) fn reference_cellule(&self, p: ImageCellule) -> Option<&ImageRef> {
        self.edition.tableau(p.ligne)?.images_a(p.l, p.c).get(p.k)
    }

    /// Rectangle (écran) de l'image de cellule `p` à la dernière image peinte.
    pub(super) fn rect_image_cellule_ecran(&self, p: ImageCellule) -> Option<Rect> {
        let grille = self.grilles.get(&p.ligne)?;
        let coin = self.coins_tableaux.get(&p.ligne)?;
        Some(grille.rect_image(p.l, p.c, p.k)?.translate(coin.to_vec2()))
    }

    /// Image de cellule sous le point `p` (écran).
    fn image_cellule_a(&self, p: Pos2) -> Option<ImageCellule> {
        self.coins_tableaux.iter().find_map(|(&ligne, coin)| {
            let grille = self.grilles.get(&ligne)?;
            let (l, c, k) = grille.image_au_point(pos2(p.x - coin.x, p.y - coin.y))?;
            Some(ImageCellule { ligne, l, c, k })
        })
    }

    /// Cellule (bloc du tableau, ligne, colonne) sous le point `p` (écran) : un fichier déposé
    /// sur une cellule y va.
    pub fn cellule_a_l_ecran(&self, p: Pos2) -> Option<(String, usize, usize)> {
        self.coins_tableaux.iter().find_map(|(&ligne, coin)| {
            let grille = self.grilles.get(&ligne)?;
            let (l, c) = grille.cellule_au_point(p - *coin)?;
            Some((self.edition.doc.ligne(ligne)?.bloc.id.clone(), l, c))
        })
    }

    /// Le champ de la cellule en saisie a-t-il le clavier ? (Ctrl+V d'une image y va.)
    pub fn cellule_a_le_focus(&self) -> bool {
        self.cellule.is_some() && self.focus_cellule
    }

    /// Cellule où va une image collée (bloc du tableau, ligne, colonne) : celle de « Coller
    /// l'image » du menu du tableau, sinon la cellule en saisie, celle de l'image de cellule
    /// choisie, ou la première des cellules choisies (vue complète) ; `None` : au curseur.
    pub fn destination_image(&mut self) -> Option<(String, usize, usize)> {
        let (ligne, l, c) = if let Some(visee) = self.collage_cellule.take() {
            visee
        } else if let Some(cel) = &self.cellule {
            (cel.ligne, cel.l, cel.c)
        } else if let Some(p) = self
            .image_cellule
            .filter(|&p| self.reference_cellule(p).is_some())
        {
            (p.ligne, p.l, p.c)
        } else {
            let s = self.cellules.filter(|_| self.page.is_some())?;
            let r = s.rectangle();
            (s.ligne, r.l0, r.c0)
        };
        self.edition.tableau(ligne)?;
        Some((self.edition.doc.ligne(ligne)?.bloc.id.clone(), l, c))
    }

    /// Pose l'image écrite `reference` à la fin de la cellule (`l`, `c`) du tableau `bloc`, en
    /// taille automatique, et la choisit ; faux si le tableau ou la cellule ont disparu. Le
    /// propriétaire enregistre l'étape d'annulation.
    pub fn poser_image_cellule(&mut self, bloc: &str, l: usize, c: usize, mut reference: ImageRef) -> bool {
        let Some(ligne) = self.edition.ligne_du_bloc_id(bloc) else {
            return false;
        };
        let Some(k) = self.edition.tableau(ligne).map(|t| t.images_a(l, c).len()) else {
            return false;
        };
        reference.largeur_pc = 0;
        let mut posee = false;
        self.edition
            .modifier_tableau(ligne, |t| posee = t.ajouter_image_cellule(l, c, reference));
        if posee {
            self.cellule = None;
            self.image_cellule = Some(ImageCellule { ligne, l, c, k });
            self.focus_demande = true;
        }
        posee
    }

    /// « Remplacer l'image… » sur une image de cellule : même place, taille gardée.
    pub(super) fn remplacer_image_cellule(&mut self, id: &str, mut nouvelle: ImageRef) -> bool {
        let Some((ligne, l, c, k, ancienne)) = self.edition.image_de_cellule(id) else {
            return false;
        };
        nouvelle.largeur_pc = ancienne.largeur_pc;
        self.edition
            .modifier_tableau(ligne, |t| modifier(t, l, c, k, |i| *i = nouvelle))
    }

    /// Change l'image de cellule `p` par `f` (une étape d'annulation) ; vrai si elle a changé.
    fn changer_image_cellule(&mut self, p: ImageCellule, ms: u64, f: impl FnOnce(&mut ImageRef)) -> bool {
        let change = self
            .edition
            .modifier_tableau(p.ligne, |t| modifier(t, p.l, p.c, p.k, f));
        if change {
            self.edition.enregistrer(ms, false);
        }
        change
    }

    /// Retire l'image de cellule `p` (une étape d'annulation ; le fichier reste pour Ctrl+Z).
    fn supprimer_image_cellule(&mut self, p: ImageCellule, ms: u64) -> bool {
        let change = self.edition.modifier_tableau(p.ligne, |t| {
            let mut liste = t.images_a(p.l, p.c).to_vec();
            if p.k < liste.len() {
                liste.remove(p.k);
            }
            t.definir_images_cellule(p.l, p.c, liste);
        });
        if change {
            self.edition.enregistrer(ms, false);
        }
        self.image_cellule = None;
        self.focus_demande = true;
        change
    }

    /// Copie l'image de cellule `p` : par le propriétaire (lecture hors du fil d'interface),
    /// sinon directement depuis `dossier`.
    fn copier_image_cellule(&mut self, ctx: &egui::Context, p: ImageCellule, dossier: Option<&Path>) {
        let Some(reference) = self.reference_cellule(p).cloned() else {
            return;
        };
        if self.page.is_some() || self.gestes_d_images_branches() {
            self.action_image = Some(ActionImage::Copier(reference));
        } else if let Some(dossier) = dossier
            && let Ok(pixels) = super::lire_et_decoder(dossier, &reference, super::COTE_COPIE)
        {
            ctx.copy_image(pixels);
        }
    }

    /// Largeur la plus grande des poignées : 4 × l'origine, au moins la largeur du texte (D-062).
    fn largeur_max_cellule(&self, reference: &ImageRef) -> f32 {
        crate::images::largeur_max_agrandie(reference, self.pixels_par_point(), self.gestes_image.largeur_max)
            * self.zoom
    }

    /// Choix, poignées et clic droit sur les images des cellules ; vrai si le pointeur est pris
    /// (le tableau et le texte ne le voient pas).
    pub(super) fn souris_images_cellules(&mut self, ui: &Ui, reponse: &egui::Response) -> bool {
        let pointeur = ui.input(|i| i.pointer.interact_pos());
        if let Some(mut geste) = self.geste_cellule {
            if ui.input(|i| i.pointer.primary_down()) {
                if let Some(p) = pointeur {
                    geste.largeur = image_vue::largeur_tiree(
                        geste.poignee,
                        geste.depart,
                        p - geste.appui,
                        false,
                        geste.max,
                    );
                    self.geste_cellule = Some(geste);
                    ui.ctx().set_cursor_icon(geste.poignee.curseur());
                }
                return true;
            }
            self.geste_cellule = None;
            let ms = (ui.input(|i| i.time).max(0.0) * 1000.0) as u64;
            if (geste.largeur - geste.depart.x).abs() >= 0.5 {
                let largeur = image_vue::largeur_pc(geste.largeur / self.zoom.max(0.01));
                self.changer_image_cellule(geste.image, ms, |i| i.largeur_pc = largeur);
            }
            return true;
        }
        let appui = ui.input(|i| i.pointer.primary_pressed()) && appui_sur(reponse);
        if appui && let Some(p) = pointeur {
            if let Some(choisie) = self.image_cellule
                && let Some(rect) = self.rect_image_cellule_ecran(choisie)
                && let Some(reference) = self.reference_cellule(choisie)
            {
                let max = self.largeur_max_cellule(reference);
                for poignee in COINS {
                    if Rect::from_center_size(poignee.point(rect), Vec2::splat(ZONE_POIGNEE)).contains(p) {
                        self.geste_cellule = Some(GesteCellule {
                            image: choisie,
                            poignee,
                            appui: p,
                            depart: rect.size(),
                            max,
                            largeur: rect.width(),
                        });
                        self.appui_tableau = true;
                        return true;
                    }
                }
            }
            if let Some(image) = self.image_cellule_a(p) {
                self.choisir_image_cellule(image);
                self.appui_tableau = true;
                return true;
            }
            self.image_cellule = None;
        }
        if reponse.secondary_clicked()
            && let Some(p) = reponse.interact_pointer_pos()
            && let Some(image) = self.image_cellule_a(p)
        {
            self.choisir_image_cellule(image);
            self.menu_tableau = None;
            self.menu_cellule_demande = Some((image, p));
            return true;
        }
        if let Some(p) = ui.input(|i| i.pointer.hover_pos())
            && self.image_cellule.is_some_and(|choisie| {
                self.rect_image_cellule_ecran(choisie).is_some_and(|rect| {
                    COINS
                        .iter()
                        .any(|c| Rect::from_center_size(c.point(rect), Vec2::splat(ZONE_POIGNEE)).contains(p))
                })
            })
        {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeNwSe);
        }
        false
    }

    /// Choisit l'image de cellule `p` : la saisie de la cellule et les cellules choisies se
    /// ferment, le clavier va à la zone (Suppr, Ctrl+C…).
    fn choisir_image_cellule(&mut self, p: ImageCellule) {
        self.image_cellule = Some(p);
        self.cellule = None;
        self.cellules = None;
        self.focus_demande = true;
    }

    /// Clavier quand une image de cellule est choisie, ou pendant le glisser d'une poignée :
    /// `Some` si l'événement est pris (vrai : la note a changé).
    pub(super) fn touche_image_cellule(
        &mut self,
        ui: &Ui,
        evenement: &Event,
        note: Option<&Note<'_>>,
    ) -> Option<bool> {
        if self.geste_cellule.is_some() {
            if matches!(
                evenement,
                Event::Key {
                    key: Key::Escape,
                    pressed: true,
                    ..
                }
            ) {
                self.geste_cellule = None;
            }
            return Some(false);
        }
        let p = self.image_cellule?;
        if self.reference_cellule(p).is_none() {
            self.image_cellule = None;
            return None;
        }
        let ms = (ui.input(|i| i.time).max(0.0) * 1000.0) as u64;
        let dossier = note.map(|n| n.dossier);
        match evenement {
            Event::Copy => {
                self.copier_image_cellule(ui.ctx(), p, dossier);
                Some(false)
            }
            Event::Cut => {
                self.copier_image_cellule(ui.ctx(), p, dossier);
                Some(self.supprimer_image_cellule(p, ms))
            }
            Event::Key {
                key,
                pressed: true,
                modifiers: m,
                ..
            } => match key {
                Key::Delete | Key::Backspace if !m.command && !m.alt => {
                    Some(self.supprimer_image_cellule(p, ms))
                }
                Key::Escape => {
                    self.image_cellule = None;
                    Some(false)
                }
                Key::ArrowRight | Key::ArrowLeft if m.command && m.shift && !m.alt => {
                    self.tailler_image_cellule(
                        p,
                        if *key == Key::ArrowRight {
                            Taille::Agrandir
                        } else {
                            Taille::Reduire
                        },
                        ms,
                    );
                    Some(true)
                }
                // Maj+F10 : le menu de l'image, ouvert par `menu_contextuel`.
                Key::F10 if m.shift => None,
                Key::Z | Key::Y if m.command => {
                    self.image_cellule = None;
                    None
                }
                _ => {
                    self.image_cellule = None;
                    None
                }
            },
            Event::Text(_) | Event::Paste(_) => {
                self.image_cellule = None;
                None
            }
            _ => None,
        }
    }

    /// Peint les images des cellules du tableau de la ligne `n` (coin `coin`, coupées à
    /// `coupe`), le cadre et les poignées de l'image choisie.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn peindre_images_cellules(
        &mut self,
        ui: &Ui,
        mut note: Option<&mut Note<'_>>,
        n: usize,
        coin: Pos2,
        grille: &super::tableau::Grille,
        theme: &Theme,
        coupe: Rect,
    ) {
        let Some(table) = self.edition.tableau(n) else {
            return;
        };
        if table.cell_images.is_empty() {
            return;
        }
        let geste = self.geste_cellule.filter(|g| g.image.ligne == n);
        let mut a_peindre: Vec<(ImageCellule, ImageRef, Rect)> = Vec::new();
        for (&(l, c), rects) in &grille.images {
            for (k, rect) in rects.iter().enumerate() {
                let Some(reference) = table.images_a(l, c).get(k) else {
                    continue;
                };
                let p = ImageCellule { ligne: n, l, c, k };
                let mut r = rect.translate(coin.to_vec2());
                if let Some(g) = geste.filter(|g| g.image == p) {
                    let h = g.largeur * r.height() / r.width().max(1.0);
                    r = Rect::from_min_size(r.min, vec2(g.largeur, h));
                }
                a_peindre.push((p, reference.clone(), r));
            }
        }
        let peintre = ui.painter_at(coupe);
        for (p, reference, rect) in &a_peindre {
            match note.as_deref_mut() {
                Some(note) => note
                    .images
                    .peindre_a(ui, reference, *rect, coupe, note.proprietaire, theme),
                None => {
                    peintre.rect_filled(*rect, 2.0, theme.fond_panneau);
                }
            }
            if self.image_cellule == Some(*p) {
                peintre.rect_stroke(
                    *rect,
                    0.0,
                    Stroke::new(1.5_f32, theme.accent),
                    StrokeKind::Outside,
                );
                for poignee in COINS {
                    let carre = Rect::from_center_size(poignee.point(*rect), Vec2::splat(POIGNEE));
                    peintre.rect_filled(carre, 1.0, theme.fond_edition);
                    peintre.rect_stroke(carre, 1.0, Stroke::new(1.5_f32, theme.accent), StrokeKind::Inside);
                }
            }
        }
    }

    /// Ce que montre le menu de l'image de cellule `p` ; `None` si elle a disparu.
    pub(super) fn etat_menu_image_cellule(
        &self,
        p: ImageCellule,
        pied: &str,
        dossier: Option<&Path>,
    ) -> Option<EtatImage> {
        let reference = self.reference_cellule(p)?.clone();
        let ppp = self.pixels_par_point();
        let gestes = self.page.is_some() || self.gestes_d_images_branches();
        Some(EtatImage {
            copiable: gestes || dossier.is_some(),
            gestes,
            protegee: self.note_protegee(),
            origine_possible: crate::images::taille_origine(&reference, ppp) > 0
                && !crate::images::a_la_taille_d_origine(&reference, ppp),
            dimensions: reference.width > 0 && reference.height > 0,
            alignement: None,
            monter: false,
            descendre: false,
            pied: pied.to_owned(),
            reference,
            cellule: true,
        })
    }

    /// Applique un choix du menu de l'image de cellule `p` (une étape d'annulation).
    pub(super) fn appliquer_choix_image_cellule(
        &mut self,
        ctx: &egui::Context,
        p: ImageCellule,
        choix: ChoixImage,
        ms: u64,
        dossier: Option<&Path>,
    ) {
        let Some(reference) = self.reference_cellule(p).cloned() else {
            return;
        };
        let gestes = self.page.is_some() || self.gestes_d_images_branches();
        match choix {
            ChoixImage::Couper => {
                self.copier_image_cellule(ctx, p, dossier);
                self.supprimer_image_cellule(p, ms);
            }
            ChoixImage::Copier => self.copier_image_cellule(ctx, p, dossier),
            ChoixImage::Supprimer => {
                self.supprimer_image_cellule(p, ms);
            }
            ChoixImage::Enregistrer if gestes => {
                self.action_image = Some(ActionImage::Enregistrer(reference));
            }
            ChoixImage::Pivoter(quarts) if gestes => {
                self.action_image = Some(ActionImage::Pivoter(reference, quarts));
            }
            ChoixImage::Remplacer if gestes => {
                self.action_image = Some(ActionImage::Remplacer(reference));
            }
            ChoixImage::Taille(taille) => self.tailler_image_cellule(p, taille, ms),
            ChoixImage::Enregistrer
            | ChoixImage::Pivoter(_)
            | ChoixImage::Remplacer
            | ChoixImage::Aligner(_)
            | ChoixImage::Monter
            | ChoixImage::Descendre => {}
        }
    }

    /// Choix du sous-menu « Taille » (et Ctrl+Maj+→ / ←) pour l'image de cellule `p`.
    fn tailler_image_cellule(&mut self, p: ImageCellule, taille: Taille, ms: u64) {
        let Some(reference) = self.reference_cellule(p).cloned() else {
            return;
        };
        let ppp = self.pixels_par_point();
        let zoom = self.zoom.max(0.01);
        let max = self.largeur_max_cellule(&reference) / zoom;
        let borner = |l: f32| image_vue::largeur_pc(l.clamp((LARGEUR_PC_MIN as f32).min(max), max));
        let origine = crate::images::largeur_origine(reference.width.max(1) as f32, ppp);
        let montree = self
            .rect_image_cellule_ecran(p)
            .map(|r| r.width() / zoom)
            .filter(|l| *l > 0.0)
            .unwrap_or(if reference.largeur_pc > 0 {
                reference.largeur_pc as f32
            } else {
                origine
            });
        let largeur = match taille {
            Taille::Origine => crate::images::taille_origine(&reference, ppp),
            Taille::Pourcent(pc) if reference.width > 0 => borner(origine * pc as f32 / 100.0),
            Taille::Agrandir => borner(montree * image_vue::PAS_CLAVIER),
            Taille::Reduire => borner(montree / image_vue::PAS_CLAVIER),
            Taille::Automatique | Taille::Largeur => 0,
            Taille::Pourcent(_) => return,
        };
        self.changer_image_cellule(p, ms, |i| i.largeur_pc = largeur);
        self.image_cellule = Some(p);
    }
}

#[cfg(test)]
impl Redaction {
    /// Rectangle (écran) de la cellule (`l`, `c`) du tableau de la ligne `n` peint.
    pub fn rect_cellule_ecran(&self, n: usize, l: usize, c: usize) -> Option<Rect> {
        let coin = self.coins_tableaux.get(&n)?;
        Some(self.grilles.get(&n)?.cellule(l, c).translate(coin.to_vec2()))
    }

    /// Rectangle (écran) de l'image `k` de la cellule (`l`, `c`) du tableau de la ligne `n`.
    pub fn rect_image_cellule(&self, n: usize, l: usize, c: usize, k: usize) -> Option<Rect> {
        self.rect_image_cellule_ecran(ImageCellule { ligne: n, l, c, k })
    }

    /// Image de cellule choisie (ligne, cellule, rang).
    pub fn image_cellule_choisie(&self) -> Option<(usize, usize, usize, usize)> {
        self.image_cellule.map(|p| (p.ligne, p.l, p.c, p.k))
    }
}

/// Applique `f` à l'image `k` de la cellule (`l`, `c`) de `t`.
fn modifier(t: &mut TableData, l: usize, c: usize, k: usize, f: impl FnOnce(&mut ImageRef)) {
    if let Some(image) = t
        .cell_images
        .get_mut(&TableData::cle_cellule(l, c))
        .and_then(|liste| liste.get_mut(k))
    {
        f(image);
    }
}
