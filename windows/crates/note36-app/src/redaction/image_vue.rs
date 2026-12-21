//! Gestes sur les images de la vue complète (FR-064, FR-126, D-025), par-dessus `peindre_image` :
//!
//! - **choisir** : un clic sur l'image la sélectionne (la ligne de l'image, comme une sélection
//!   au clavier : Ctrl+C la copie comme image, Suppr demande confirmation) ; un cadre à la
//!   couleur d'accent et six poignées (quatre coins, deux côtés) la montrent ;
//! - **taille** (`ImageRef.largeurPc`, comme le navigateur d'Android : `app.js`,
//!   `poigneesDAngle`) : tirer une poignée garde les proportions, bornée entre 48 points et
//!   4 × la taille d'origine (au moins la page, au plus 8 000 : FR-138, D-062), même plus large
//!   que la page ; l'image change de taille **pendant** le glisser (aperçu en mémoire seulement)
//!   et la largeur s'écrit **au relâchement**, en une étape d'annulation ; double-clic sur
//!   l'image ou sur une poignée : taille d'origine (un pixel de l'image pour un pixel de
//!   l'écran), et de là l'automatique (`images::bascule_double_clic`) ; Échap abandonne ; image choisie + Ctrl+Maj+→ / ← : ±10 % ; menu « Taille de l'image »
//!   (raccourcis « Ctrl+Maj+Droite / Gauche » : les flèches manquent aux polices d'egui).
//!   `largeurTelephone` (taille propre au téléphone) et `scale` (ancienne taille, plus lue
//!   depuis Android 1.22) ne sont **jamais** touchés : chaque écran garde la sienne ;
//! - **déplacer** : glisser l'image (hors des poignées) la fait passer entre deux lignes ; le
//!   texte se réarrange en direct (aperçu par `Edition::montrer_deplacement`, rien d'écrit),
//!   un trait d'accent marque l'endroit, la page défile près des bords ; au relâchement, une
//!   seule étape d'annulation et une seule écriture ; Échap, la perte du focus (fenêtre
//!   quittée) ou un lâcher hors de la fenêtre remettent tout ; frappe et presse-papiers
//!   attendent la fin du glisser (taille : Échap et perte du focus abandonnent). Image choisie +
//!   Alt+↑ / Alt+↓ : d'une ligne ;
//! - **menu contextuel** : Copier l'image, Enregistrer l'image sous…, Pivoter à gauche / à
//!   droite, Aligner à gauche / Centrer / Aligner à droite (`Block.alignement`), Taille de
//!   l'image, Supprimer l'image.
//!
//! Ce qui demande le dossier des données ou le fil d'écriture (copie, enregistrement, rotation)
//! est rendu à l'éditeur de page par [`Redaction::prendre_action_image`].

use egui::{
    CursorIcon, Event, FontId, Id, Key, PointerButton, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2, pos2,
    vec2,
};
use note36_core::lignes::Position;
use note36_core::modele::{Alignement, ImageRef};

use super::{Plan, Redaction};
use crate::theme::Theme;

/// Bornes de `largeurPc` (D-054, D-062), rangées avec la règle de taille (`images::taille`).
pub use crate::images::{LARGEUR_PC_MAX, LARGEUR_PC_MIN};
/// Côté d'une poignée dessinée, en points.
const POIGNEE: f32 = 8.0;
/// Côté de la zone sensible d'une poignée, en points.
const ZONE_POIGNEE: f32 = 14.0;
/// Bande près du haut et du bas de la page où un glisser fait défiler.
const BORD_DEFILEMENT: f32 = 40.0;
/// Pas du clavier et du menu : 10 % de la largeur.
const PAS_CLAVIER: f32 = 1.1;
/// Raccourcis montrés dans le menu « Taille de l'image » : « Droite » / « Gauche » comme
/// « Alt+Haut » de `menus::texte`, les flèches « → » et « ← » manquent aux polices d'egui
/// (elles s'afficheraient en carrés, D-052, FR-127).
const RACCOURCI_AGRANDIR: &str = "Ctrl+Maj+Droite";
const RACCOURCI_REDUIRE: &str = "Ctrl+Maj+Gauche";
const TAILLE_D_ORIGINE: &str = "Taille d’origine (100\u{a0}%)";
/// « Enregistrer l'image sous… » d'une note protégée (revue de FR-137, comme l'export Markdown
/// de FR-093) : le fichier écrit n'est pas chiffré.
pub const IMAGE_EN_CLAIR: &str =
    "Note protégée\u{a0}: le fichier image sera écrit en clair, lisible sans mot de passe.";
/// Infobulle d'une image non choisie.
const AIDE_IMAGE: &str =
    "Cliquer pour choisir l’image (poignées\u{a0}: taille)\u{a0}; glisser pour la déplacer";

/// Bulle du pourcentage pendant un redimensionnement (espace insécable, FR-119).
fn pourcentage(valeur: f32) -> String {
    format!("{}\u{a0}%", valeur.round())
}

/// Geste sur une image à finir par l'éditeur de page.
#[derive(Clone, Debug, PartialEq)]
pub enum ActionImage {
    Copier(ImageRef),
    Enregistrer(ImageRef),
    /// Quarts de tour, positif dans le sens des aiguilles d'une montre.
    Pivoter(ImageRef, i32),
}

/// `largeurPc` d'une largeur affichée.
pub fn largeur_pc(largeur: f32) -> i32 {
    (largeur.round() as i32).clamp(LARGEUR_PC_MIN, LARGEUR_PC_MAX)
}

/// Poignée de redimensionnement.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Poignee {
    HautGauche,
    HautDroite,
    BasGauche,
    BasDroite,
    Gauche,
    Droite,
}

impl Poignee {
    pub const TOUTES: [Poignee; 6] = [
        Poignee::HautGauche,
        Poignee::HautDroite,
        Poignee::BasGauche,
        Poignee::BasDroite,
        Poignee::Gauche,
        Poignee::Droite,
    ];

    /// Centre de la poignée sur le cadre `r`.
    pub fn point(self, r: Rect) -> Pos2 {
        match self {
            Poignee::HautGauche => r.left_top(),
            Poignee::HautDroite => r.right_top(),
            Poignee::BasGauche => r.left_bottom(),
            Poignee::BasDroite => r.right_bottom(),
            Poignee::Gauche => r.left_center(),
            Poignee::Droite => r.right_center(),
        }
    }

    /// Sens où tirer agrandit : x (−1 à gauche, +1 à droite), y (−1 en haut, +1 en bas, 0 sur
    /// un côté).
    fn sens(self) -> (f32, f32) {
        match self {
            Poignee::HautGauche => (-1.0, -1.0),
            Poignee::HautDroite => (1.0, -1.0),
            Poignee::BasGauche => (-1.0, 1.0),
            Poignee::BasDroite => (1.0, 1.0),
            Poignee::Gauche => (-1.0, 0.0),
            Poignee::Droite => (1.0, 0.0),
        }
    }

    fn curseur(self) -> CursorIcon {
        match self {
            Poignee::HautGauche | Poignee::BasDroite => CursorIcon::ResizeNwSe,
            Poignee::HautDroite | Poignee::BasGauche => CursorIcon::ResizeNeSw,
            Poignee::Gauche | Poignee::Droite => CursorIcon::ResizeHorizontal,
        }
    }
}

/// Largeur d'une image de taille `depart` dont la poignée a été tirée de `d` depuis l'appui.
///
/// Tirer vers l'extérieur agrandit. Un coin suit la diagonale de l'image (projection du
/// déplacement sur elle : les proportions sont gardées quel que soit le geste) ; un côté, la
/// seule horizontale. Une image centrée grandit des deux côtés : le déplacement compte double
/// pour que la poignée reste sous le pointeur. Résultat borné à [min(48, `max`), `max`].
pub fn largeur_tiree(poignee: Poignee, depart: Vec2, d: Vec2, centree: bool, max: f32) -> f32 {
    let (sx, sy) = poignee.sens();
    let facteur = if centree { 2.0 } else { 1.0 };
    let gx = sx * d.x * facteur;
    let (l, h) = (depart.x.max(1.0), depart.y.max(1.0));
    let croissance = if sy == 0.0 {
        gx
    } else {
        let gy = sy * d.y;
        (gx * l + gy * h) * l / (l * l + h * h)
    };
    borner(l + croissance, max)
}

/// Largeur bornée à [min(48, `max`), `max`] (`max` non fini ou nul : [`LARGEUR_PC_MAX`]).
fn borner(largeur: f32, max: f32) -> f32 {
    let max = if max.is_finite() && max > 0.0 {
        max.min(LARGEUR_PC_MAX as f32)
    } else {
        LARGEUR_PC_MAX as f32
    };
    largeur.clamp((LARGEUR_PC_MIN as f32).min(max), max)
}

/// Ligne d'arrivée, dans le document d'avant le glisser, d'une image partie de sa ligne
/// `depart` et montrée à la ligne `montree` du document actuel, quand le pointeur désigne la
/// frontière `frontiere` du document actuel (avant sa ligne `frontiere`). Le résultat se donne
/// à `Document::deplacer_atomique` : `depart` ou `depart + 1` = à sa place.
pub fn ligne_d_arrivee(depart: usize, montree: usize, frontiere: usize) -> usize {
    // Rang parmi les lignes autres que l'image, puis numéro dans le document d'avant.
    let parmi_les_autres = frontiere - usize::from(montree < frontiere);
    if parmi_les_autres < depart {
        parmi_les_autres
    } else {
        parmi_les_autres + 1
    }
}

/// Redimensionnement en cours.
#[derive(Clone, Debug, PartialEq)]
struct Redim {
    bloc: String,
    ligne: usize,
    poignee: Poignee,
    appui: Pos2,
    depart: Vec2,
    centree: bool,
    max: f32,
    largeur: f32,
}

/// Déplacement en cours.
#[derive(Clone, Debug, PartialEq)]
struct Glisse {
    bloc: String,
    /// Ligne de départ, dans le document d'avant.
    depart: usize,
    /// Ligne où l'image est montrée.
    montree: usize,
}

/// Image choisie : la sélection posée par le clic, tant qu'elle n'a pas changé.
#[derive(Clone, Debug, PartialEq)]
struct Choisie {
    bloc: String,
    curseur: Position,
    ancre: Option<Position>,
}

/// État des gestes sur les images d'une page.
#[derive(Clone, Debug, Default)]
pub struct GestesImage {
    choisie: Option<Choisie>,
    redim: Option<Redim>,
    glisse: Option<Glisse>,
    /// Largeur du texte de la page à la dernière image (la borne haute de la taille en dépend,
    /// voir `images::largeur_max_agrandie`).
    pub(super) largeur_max: f32,
    /// Pixels d'écran par point à la dernière image (taille d'origine, FR-138).
    pub(super) pixels_par_point: f32,
    /// « Coller » demandé par un menu de la zone (FR-136, FR-137) : le propriétaire colle une
    /// image du presse-papiers s'il y en a une.
    collage_demande: bool,
    /// Un propriétaire traite les gestes d'images de la zone (`InsertionImages::gestes`) :
    /// copie hors du fil d'interface, enregistrement, rotation.
    gestes_branches: bool,
    /// La zone montre une note protégée : « Enregistrer l'image sous… » prévient que le fichier
    /// sera en clair ([`IMAGE_EN_CLAIR`]).
    note_protegee: bool,
}

impl GestesImage {
    /// Largeur montrée pendant un redimensionnement de l'image de la ligne `n`.
    pub fn largeur_apercu(&self, n: usize) -> Option<i32> {
        self.redim
            .as_ref()
            .filter(|r| r.ligne == n)
            .map(|r| r.largeur.round() as i32)
    }

    /// Référence à montrer pour l'image de la ligne `n` (taille de l'aperçu pendant un
    /// redimensionnement ; rien n'est écrit).
    pub fn montree(&self, n: usize, mut reference: ImageRef) -> ImageRef {
        if let Some(l) = self.largeur_apercu(n) {
            reference.largeur_pc = l;
        }
        reference
    }

    /// Un geste (taille ou déplacement) est-il en cours ? La page n'écrit rien pendant ce temps.
    pub fn en_cours(&self) -> bool {
        self.redim.is_some() || self.glisse.is_some()
    }
}

impl Redaction {
    /// « Coller » d'un menu (FR-137) : en plus du texte (`ViewportCommand::RequestPaste`), le
    /// propriétaire de la zone colle l'image ou les fichiers image du presse-papiers, s'il n'y
    /// a pas de texte (FR-136). Pris à l'image egui suivante.
    pub fn demander_collage_image(&mut self) {
        self.gestes_image.collage_demande = true;
    }

    /// « Coller » demandé par [`Redaction::demander_collage_image`], pris une seule fois.
    pub fn prendre_collage_image(&mut self) -> bool {
        std::mem::take(&mut self.gestes_image.collage_demande)
    }

    /// Le propriétaire de la zone traite ses gestes d'images (appelé à chaque image egui).
    pub fn brancher_gestes_d_images(&mut self) {
        self.gestes_image.gestes_branches = true;
    }

    /// La zone montre une note protégée (posé par son propriétaire : onglet ou page).
    pub fn signaler_note_protegee(&mut self, protegee: bool) {
        self.gestes_image.note_protegee = protegee;
    }

    /// La zone montre-t-elle une note protégée ?
    pub fn note_protegee(&self) -> bool {
        self.gestes_image.note_protegee
    }

    /// Un propriétaire traite-t-il les gestes d'images (copie, enregistrement, rotation) ?
    /// Sinon, en note rapide, Ctrl+C décode l'image sur place.
    pub fn gestes_d_images_branches(&self) -> bool {
        self.gestes_image.gestes_branches
    }

    /// Rectangle (repère de l'écran) où l'image de la ligne `n` a été peinte à la dernière image.
    #[cfg(test)]
    pub fn rect_image(&self, n: usize) -> Option<Rect> {
        self.rects_images.get(&n).copied()
    }

    /// Geste sur une image en attente (copie, enregistrement, rotation), pris une seule fois.
    pub fn prendre_action_image(&mut self) -> Option<ActionImage> {
        self.action_image.take()
    }

    /// La zone d'écriture avait-elle le focus à la dernière image ?
    pub fn a_le_focus(&self) -> bool {
        self.focus_zone
    }

    /// Un glisser d'image (taille ou déplacement) est-il en cours ?
    pub fn geste_image_en_cours(&self) -> bool {
        self.gestes_image.en_cours()
    }

    /// Identifiant du bloc de la ligne `n`.
    fn bloc_de(&self, n: usize) -> Option<String> {
        self.edition.doc.ligne(n).map(|v| v.bloc.id.clone())
    }

    /// Ligne de l'image du bloc `id`.
    pub(super) fn ligne_du_bloc_image(&self, id: &str) -> Option<usize> {
        (0..self.edition.doc.nb_lignes()).find(|&n| {
            self.image_de(n).is_some() && self.edition.doc.ligne(n).is_some_and(|v| v.bloc.id == id)
        })
    }

    /// Choisit l'image de la ligne `n` : sa ligne est sélectionnée (Ctrl+C, Suppr…), le cadre et
    /// les poignées la montrent.
    pub(super) fn choisir_image(&mut self, n: usize) {
        let Some(bloc) = self.bloc_de(n) else {
            return;
        };
        self.edition.selectionner_ligne(n, false);
        self.gestes_image.choisie = Some(Choisie {
            bloc,
            curseur: self.edition.curseur,
            ancre: self.edition.ancre,
        });
        self.x_voulu = None;
        self.focus_demande = true;
    }

    /// L'image de la ligne `n` est-elle choisie ? (sa sélection n'a pas bougé depuis le clic)
    pub(super) fn image_choisie(&self, n: usize) -> bool {
        self.gestes_image.choisie.as_ref().is_some_and(|c| {
            c.curseur == self.edition.curseur
                && c.ancre == self.edition.ancre
                && self.edition.doc.ligne(n).is_some_and(|v| v.bloc.id == c.bloc)
        })
    }

    /// Ligne de l'image choisie, s'il y en a une.
    fn ligne_choisie(&self) -> Option<usize> {
        let c = self.gestes_image.choisie.as_ref()?;
        let n = self.ligne_du_bloc_image(&c.bloc)?;
        self.image_choisie(n).then_some(n)
    }

    /// Pixels d'écran par point de la dernière image affichée (1 avant la première).
    pub fn pixels_par_point(&self) -> f32 {
        let ppp = self.gestes_image.pixels_par_point;
        if ppp.is_finite() && ppp > 0.0 { ppp } else { 1.0 }
    }

    /// Plus grande largeur permise à l'image de la ligne `n` (poignées, « Agrandir »).
    fn largeur_max_de(&self, n: usize) -> f32 {
        self.image_de(n).map_or(self.gestes_image.largeur_max, |image| {
            crate::images::largeur_max_agrandie(image, self.pixels_par_point(), self.gestes_image.largeur_max)
        })
    }

    /// « Taille d'origine » (menu de l'image, FR-138) : l'image de la ligne `n` montrée un pixel
    /// pour un pixel de l'écran, en une étape d'annulation. Faux si la ligne n'est pas une image.
    /// Appelable par le menu clic droit des notes rapides (FR-137).
    pub fn image_a_la_taille_d_origine(&mut self, n: usize, ms: u64) -> bool {
        let Some(image) = self.image_de(n) else {
            return false;
        };
        let largeur = crate::images::taille_origine(image, self.pixels_par_point());
        self.ecrire_largeur(n, largeur, ms);
        true
    }

    /// Pose une image neuve (collée, déposée ou choisie sur le PC) après le bloc du curseur,
    /// **à sa taille d'origine** pour l'écran actuel (FR-138, D-062) ; l'étape d'annulation est
    /// à enregistrer par l'appelant. Une largeur déjà choisie est gardée. Rend la ligne posée.
    pub fn poser_image_neuve(&mut self, mut reference: ImageRef) -> usize {
        if reference.largeur_pc == 0 {
            reference.largeur_pc = crate::images::taille_origine(&reference, self.pixels_par_point());
        }
        self.edition.inserer_image(reference)
    }

    /// Change la largeur de l'image de la ligne `n` (une étape d'annulation) ; choisie, elle le
    /// reste.
    fn ecrire_largeur(&mut self, n: usize, largeur_pc: i32, ms: u64) {
        let choisie = self.image_choisie(n);
        if self.edition.modifier_image(n, |i| i.largeur_pc = largeur_pc) {
            self.edition.enregistrer(ms, false);
        }
        if choisie {
            self.choisir_image(n);
        }
    }

    /// Gestes sur l'image de la ligne `n` posée dans `rect` (page seulement) : choisir, menu
    /// contextuel, déplacer, poignées. `largeur_max` : largeur du texte de la page.
    pub(super) fn gestes_sur_l_image(
        &mut self,
        ui: &mut Ui,
        n: usize,
        rect: Rect,
        largeur_max: f32,
        theme: &Theme,
    ) {
        if self.page.is_none() {
            self.choisir_image_rapide(ui, n, rect, theme);
            return;
        }
        self.rects_images.insert(n, rect);
        self.gestes_image.largeur_max = largeur_max;
        self.gestes_image.pixels_par_point = ui.ctx().pixels_per_point();
        let ppp = self.pixels_par_point();
        let Some(bloc) = self.bloc_de(n) else {
            return;
        };
        let corps = ui.interact(rect, Id::new(("36note-image", &bloc)), Sense::click_and_drag());
        if corps.secondary_clicked() {
            self.menu_image = Some(n);
        }
        corps.context_menu(|ui| self.menu_de_l_image(ui, n));
        if !self.gestes_image.en_cours() {
            if corps.double_clicked() {
                // FR-138 : double-clic sur l'image = taille d'origine (et de là l'automatique).
                self.choisir_image(n);
                if let Some(image) = self.image_de(n).cloned() {
                    let ms = (ui.input(|i| i.time).max(0.0) * 1000.0) as u64;
                    self.ecrire_largeur(n, crate::images::bascule_double_clic(&image, ppp), ms);
                }
            } else if corps.clicked() || corps.secondary_clicked() {
                self.choisir_image(n);
            } else if corps.drag_started_by(PointerButton::Primary) {
                self.choisir_image(n);
                self.edition.commencer_apercu();
                self.gestes_image.glisse = Some(Glisse {
                    bloc: bloc.clone(),
                    depart: n,
                    montree: n,
                });
            }
        }
        if self.gestes_image.glisse.as_ref().is_some_and(|g| g.bloc == bloc) {
            // Image en cours de déplacement : estompée, cadre d'accent.
            let peintre = ui.painter();
            peintre.rect_filled(rect, 0.0, theme.fond_edition.gamma_multiply(0.45));
            peintre.rect_stroke(rect, 0.0, Stroke::new(2.0_f32, theme.accent), StrokeKind::Outside);
            return;
        }
        let redim = self.gestes_image.redim.as_ref().is_some_and(|r| r.bloc == bloc);
        if !self.image_choisie(n) && !redim {
            if corps.hovered() && !self.gestes_image.en_cours() {
                ui.ctx().set_cursor_icon(CursorIcon::Grab);
                ui.painter().rect_stroke(
                    rect,
                    0.0,
                    Stroke::new(1.0_f32, theme.accent.gamma_multiply(0.6)),
                    StrokeKind::Outside,
                );
                let _ = corps.on_hover_text(AIDE_IMAGE);
            }
            return;
        }
        if corps.hovered() && !self.gestes_image.en_cours() {
            ui.ctx().set_cursor_icon(CursorIcon::Grab);
        }
        // Image choisie : cadre, poignées et, pendant un redimensionnement, le pourcentage.
        ui.painter()
            .rect_stroke(rect, 0.0, Stroke::new(1.5_f32, theme.accent), StrokeKind::Outside);
        let ms = (ui.input(|i| i.time).max(0.0) * 1000.0) as u64;
        let centree = self
            .edition
            .doc
            .ligne(n)
            .and_then(|v| v.bloc.alignement.as_deref().and_then(Alignement::depuis))
            == Some(Alignement::Centre);
        for poignee in Poignee::TOUTES {
            let centre = poignee.point(rect);
            let zone = Rect::from_center_size(centre, Vec2::splat(ZONE_POIGNEE));
            let reponse = ui
                .interact(
                    zone,
                    Id::new(("36note-poignee-image", &bloc, poignee)),
                    Sense::click_and_drag(),
                )
                .on_hover_cursor(poignee.curseur());
            if reponse.double_clicked() {
                self.gestes_image.redim = None;
                if let Some(image) = self.image_de(n).cloned() {
                    self.ecrire_largeur(n, crate::images::bascule_double_clic(&image, ppp), ms);
                }
            } else if !self.gestes_image.en_cours()
                && reponse.drag_started_by(PointerButton::Primary)
                && let Some(appui) = ui
                    .input(|i| i.pointer.press_origin())
                    .or(reponse.interact_pointer_pos())
            {
                self.gestes_image.redim = Some(Redim {
                    bloc: bloc.clone(),
                    ligne: n,
                    poignee,
                    appui,
                    depart: rect.size(),
                    centree,
                    max: self.largeur_max_de(n),
                    largeur: rect.width(),
                });
            }
            let carre = Rect::from_center_size(centre, Vec2::splat(POIGNEE));
            let peintre = ui.painter();
            peintre.rect_filled(carre, 1.0, theme.fond_edition);
            peintre.rect_stroke(carre, 1.0, Stroke::new(1.5_f32, theme.accent), StrokeKind::Inside);
        }
        if redim && let Some(origine) = self.image_de(n).map(|i| i.width).filter(|&w| w > 0) {
            // En pourcentage de la taille d'origine (pixels d'écran), comme Android (bulle aux
            // couleurs du texte inversées).
            let texte = pourcentage(rect.width() * ppp / origine as f32 * 100.0);
            let galley =
                ui.fonts(|f| f.layout_no_wrap(texte, FontId::proportional(12.0), theme.fond_edition));
            let fond = Rect::from_min_size(
                pos2(rect.center().x - galley.size().x / 2.0 - 6.0, rect.min.y + 8.0),
                galley.size() + vec2(12.0, 4.0),
            );
            let peintre = ui.painter();
            peintre.rect_filled(fond, 6.0, theme.texte.gamma_multiply(0.75));
            peintre.galley(fond.min + vec2(6.0, 2.0), galley, theme.fond_edition);
        }
    }

    /// Notes rapides (FR-136) : un clic sur l'image la choisit — sa ligne est sélectionnée :
    /// Ctrl+C la copie comme image, Retour arrière et Suppr l'effacent, Ctrl+Z la rend — et un
    /// cadre d'accent la montre. Ni poignées ni glisser ici. Le clic est lu sans widget : le
    /// clic droit reste à la zone (menu de FR-137).
    fn choisir_image_rapide(&mut self, ui: &mut Ui, n: usize, rect: Rect, theme: &Theme) {
        self.rects_images.insert(n, rect);
        let clic = ui.input(|i| {
            i.pointer
                .primary_clicked()
                .then(|| i.pointer.interact_pos())
                .flatten()
        });
        if let Some(p) = clic
            && rect.contains(p)
            && ui.ctx().layer_id_at(p) == Some(ui.layer_id())
        {
            self.choisir_image(n);
        }
        if self.image_choisie(n) {
            ui.painter()
                .rect_stroke(rect, 0.0, Stroke::new(1.5_f32, theme.accent), StrokeKind::Outside);
        }
    }

    /// Suite des gestes en cours, après la peinture des lignes (le pointeur est suivi même si
    /// l'image sort de la vue) : largeur de l'aperçu ou place de l'image, défilement près des
    /// bords, trait d'insertion ; au relâchement, une seule écriture ; Échap abandonne.
    pub(super) fn suivre_gestes_image(
        &mut self,
        ui: &mut Ui,
        plan: &Plan,
        origine: Pos2,
        visible: Rect,
        texte_x: (f32, f32),
        theme: &Theme,
    ) {
        if !self.gestes_image.en_cours() {
            return;
        }
        let (pointeur, enfonce, echap, quittee, ecran) = ui.input(|i| {
            (
                i.pointer.latest_pos(),
                i.pointer.primary_down(),
                i.key_pressed(Key::Escape),
                // Fenêtre quittée (Alt+Tab…) bouton enfoncé : son relâchement ira à une autre
                // fenêtre, egui le croirait enfoncé jusqu'au prochain clic. Comme Échap.
                !i.focused || i.events.iter().any(|e| matches!(e, Event::WindowFocused(false))),
                i.screen_rect(),
            )
        });
        let ms = (ui.input(|i| i.time).max(0.0) * 1000.0) as u64;
        ui.ctx().request_repaint();
        if let Some(redim) = self.gestes_image.redim.clone() {
            if echap || quittee {
                self.gestes_image.redim = None;
                self.focus_demande = true;
            } else if !enfonce {
                self.gestes_image.redim = None;
                let ecrite = self.image_de(redim.ligne).map(|i| i.largeur_pc);
                let nouvelle = largeur_pc(redim.largeur);
                let tiree = (redim.largeur - redim.depart.x).abs() >= 0.5 || ecrite == Some(0);
                if tiree && ecrite.is_some() && ecrite != Some(nouvelle) {
                    self.ecrire_largeur(redim.ligne, nouvelle, ms);
                }
            } else if let (Some(p), Some(r)) = (pointeur, self.gestes_image.redim.as_mut()) {
                r.largeur = largeur_tiree(r.poignee, r.depart, p - r.appui, r.centree, r.max);
                ui.ctx().set_cursor_icon(r.poignee.curseur());
            }
        }
        let Some(glisse) = self.gestes_image.glisse.clone() else {
            return;
        };
        if !self.edition.apercu_en_cours() {
            // Document remplacé pendant le glisser (changement fait ailleurs) : il fait foi.
            self.edition.finir_apercu(false, ms);
            self.gestes_image.glisse = None;
            return;
        }
        if echap || quittee || !enfonce {
            // Lâchée hors de la fenêtre, l'image ne tombe nulle part : comme Échap.
            let dehors = pointeur.is_none_or(|p| !ecran.contains(p));
            self.edition.finir_apercu(!(echap || quittee || dehors), ms);
            self.gestes_image.glisse = None;
            if let Some(n) = self.ligne_du_bloc_image(&glisse.bloc) {
                self.choisir_image(n);
            }
            return;
        }
        ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
        let Some(p) = pointeur else {
            return;
        };
        // Place désignée : au-dessus ou au-dessous de la ligne survolée, selon sa moitié.
        let y = p.y - origine.y;
        let survolee = plan.ligne_a(y);
        if survolee != glisse.montree {
            let milieu = (plan.haut(survolee) + plan.bas(survolee)) / 2.0;
            let frontiere = if y < milieu { survolee } else { survolee + 1 };
            let avant = ligne_d_arrivee(glisse.depart, glisse.montree, frontiere);
            if let Some(montree) = self.edition.montrer_deplacement(glisse.depart, avant)
                && let Some(g) = self.gestes_image.glisse.as_mut()
            {
                g.montree = montree;
            }
        }
        // Défilement près des bords (plus vite au plus près).
        let haut = BORD_DEFILEMENT - (p.y - visible.min.y);
        let bas = BORD_DEFILEMENT - (visible.max.y - p.y);
        if haut > 0.0 {
            ui.scroll_with_delta(vec2(0.0, haut.min(BORD_DEFILEMENT) * 0.5));
        } else if bas > 0.0 {
            ui.scroll_with_delta(vec2(0.0, -bas.min(BORD_DEFILEMENT) * 0.5));
        }
        // Trait d'insertion au-dessus de l'image, à sa place actuelle.
        let montree = self
            .gestes_image
            .glisse
            .as_ref()
            .map_or(glisse.montree, |g| g.montree);
        let y_trait = origine.y + plan.haut(montree) - 2.0;
        ui.painter().with_clip_rect(visible).line_segment(
            [pos2(texte_x.0, y_trait), pos2(texte_x.1, y_trait)],
            Stroke::new(2.0_f32, theme.accent),
        );
    }

    /// Touches de l'image choisie (vue complète) : Ctrl+Maj+→ / ← (taille ±10 %), Alt+↑ / ↓
    /// (une ligne plus haut / plus bas). `Some(modifié)` si la touche est prise.
    pub(super) fn touche_image(&mut self, ui: &Ui, evenement: &Event) -> Option<bool> {
        if self.gestes_image.en_cours() {
            // Pendant un glisser, clavier, frappe et presse-papiers attendent : ils changeraient
            // l'aperçu et feraient garder le déplacement sans relâchement (Échap est lu par le
            // geste).
            return Some(false);
        }
        let Event::Key {
            key,
            pressed: true,
            modifiers: m,
            ..
        } = evenement
        else {
            return None;
        };
        let n = self.ligne_choisie()?;
        let ms = (ui.input(|i| i.time).max(0.0) * 1000.0) as u64;
        match key {
            Key::ArrowRight | Key::ArrowLeft if m.command && m.shift && !m.alt => {
                self.changer_de_taille(n, *key == Key::ArrowRight, ms);
                Some(true)
            }
            Key::ArrowUp | Key::ArrowDown if m.alt && !m.command && !m.shift => {
                let bloc = self.bloc_de(n)?;
                if self.edition.deplacer_atomique(n, *key == Key::ArrowUp)
                    && let Some(ligne) = self.ligne_du_bloc_image(&bloc)
                {
                    self.choisir_image(ligne);
                }
                Some(true)
            }
            _ => None,
        }
    }

    /// Agrandit (ou réduit) l'image de la ligne `n` de 10 %, dans les bornes.
    fn changer_de_taille(&mut self, n: usize, agrandir: bool, ms: u64) {
        let Some(image) = self.image_de(n) else {
            return;
        };
        let base = match self.rects_images.get(&n).map(|r| r.width()) {
            Some(l) if l > 0.0 => l,
            _ if image.largeur_pc > 0 => image.largeur_pc as f32,
            _ => crate::images::largeur_origine(
                image.width.max(LARGEUR_PC_MIN) as f32,
                self.pixels_par_point(),
            ),
        };
        let largeur = if agrandir {
            base * PAS_CLAVIER
        } else {
            base / PAS_CLAVIER
        };
        let largeur = largeur_pc(borner(largeur, self.largeur_max_de(n)));
        self.ecrire_largeur(n, largeur, ms);
    }

    /// Menu contextuel de l'image de la ligne `n`.
    pub(super) fn menu_de_l_image(&mut self, ui: &mut Ui, n: usize) {
        let Some(reference) = self.image_de(n).cloned() else {
            ui.close();
            return;
        };
        let ms = (ui.input(|i| i.time).max(0.0) * 1000.0) as u64;
        if ui.button("Copier l’image").clicked() {
            self.action_image = Some(ActionImage::Copier(reference.clone()));
            ui.close();
        }
        let enregistrer = ui.button("Enregistrer l’image sous…");
        let enregistrer = if self.note_protegee() {
            enregistrer.on_hover_text(IMAGE_EN_CLAIR)
        } else {
            enregistrer
        };
        if enregistrer.clicked() {
            self.action_image = Some(ActionImage::Enregistrer(reference.clone()));
            ui.close();
        }
        ui.separator();
        if ui.button("Pivoter à gauche").clicked() {
            self.action_image = Some(ActionImage::Pivoter(reference.clone(), -1));
            ui.close();
        }
        if ui.button("Pivoter à droite").clicked() {
            self.action_image = Some(ActionImage::Pivoter(reference.clone(), 1));
            ui.close();
        }
        ui.separator();
        let actuel = self
            .edition
            .doc
            .ligne(n)
            .and_then(|v| v.bloc.alignement.as_deref().and_then(Alignement::depuis));
        for (libelle, alignement) in [
            ("Aligner à gauche", None),
            ("Centrer", Some(Alignement::Centre)),
            ("Aligner à droite", Some(Alignement::Droite)),
        ] {
            let choisi = actuel == alignement;
            if ui.radio(choisi, libelle).clicked() {
                self.aligner_image(n, alignement, ms);
                ui.close();
            }
        }
        ui.menu_button("Taille de l’image", |ui| {
            if ui
                .add(egui::Button::new("Agrandir").shortcut_text(RACCOURCI_AGRANDIR))
                .clicked()
            {
                self.changer_de_taille(n, true, ms);
                ui.close();
            }
            if ui
                .add(egui::Button::new("Réduire").shortcut_text(RACCOURCI_REDUIRE))
                .clicked()
            {
                self.changer_de_taille(n, false, ms);
                ui.close();
            }
            let a_l_origine = crate::images::a_la_taille_d_origine(&reference, self.pixels_par_point());
            if ui
                .add_enabled(
                    reference.width > 0 && !a_l_origine,
                    egui::Button::new(TAILLE_D_ORIGINE),
                )
                .clicked()
            {
                self.image_a_la_taille_d_origine(n, ms);
                ui.close();
            }
            if ui
                .add_enabled(reference.largeur_pc != 0, egui::Button::new("Taille automatique"))
                .clicked()
            {
                self.ecrire_largeur(n, 0, ms);
                ui.close();
            }
        });
        ui.separator();
        if ui.button("Supprimer l’image").clicked() {
            if self.edition.supprimer_image(n) {
                self.edition.enregistrer(ms, false);
            }
            self.focus_demande = true;
            ui.close();
        }
    }

    /// Aligne l'image de la ligne `n` (`Block.alignement`).
    pub(super) fn aligner_image(&mut self, n: usize, alignement: Option<Alignement>, ms: u64) {
        self.edition.ancre = None;
        self.edition.curseur = note36_core::lignes::Position::new(n, 0);
        self.edition.aligner(alignement);
        self.edition.enregistrer(ms, false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn poignees_proportions_et_bornes() {
        let depart = vec2(400.0, 200.0);
        // Coin bas droit tiré sur la diagonale : +100 de large, proportions gardées.
        let l = largeur_tiree(Poignee::BasDroite, depart, vec2(100.0, 50.0), false, 780.0);
        assert!((l - 500.0).abs() < 0.01, "{l}");
        // Seulement à l'horizontale : la projection sur la diagonale.
        let l = largeur_tiree(Poignee::BasDroite, depart, vec2(100.0, 0.0), false, 780.0);
        assert!((l - 480.0).abs() < 0.01, "{l}");
        // Coin haut gauche tiré vers le haut et la gauche : agrandit aussi.
        let l = largeur_tiree(Poignee::HautGauche, depart, vec2(-100.0, -50.0), false, 780.0);
        assert!((l - 500.0).abs() < 0.01, "{l}");
        // Vers l'intérieur : rétrécit.
        let l = largeur_tiree(Poignee::HautDroite, depart, vec2(-100.0, 50.0), false, 780.0);
        assert!((l - 300.0).abs() < 0.01, "{l}");
        // Côté gauche : l'horizontale seule ; centrée, le déplacement compte double.
        assert_eq!(
            largeur_tiree(Poignee::Gauche, depart, vec2(-30.0, 99.0), false, 780.0),
            430.0
        );
        assert_eq!(
            largeur_tiree(Poignee::Droite, depart, vec2(30.0, 0.0), true, 780.0),
            460.0
        );
        // Bornes : 48 points au moins, la largeur du texte au plus.
        assert_eq!(
            largeur_tiree(Poignee::Droite, depart, vec2(-1000.0, 0.0), false, 780.0),
            48.0
        );
        assert_eq!(
            largeur_tiree(Poignee::Droite, depart, vec2(1000.0, 0.0), false, 780.0),
            780.0
        );
        // Page plus étroite que 48 : la page.
        assert_eq!(
            largeur_tiree(Poignee::Droite, depart, vec2(-1000.0, 0.0), false, 30.0),
            30.0
        );
        assert_eq!(largeur_pc(10.0), 48);
        assert_eq!(largeur_pc(9000.0), 8000);
    }

    #[test]
    fn double_clic_taille_d_origine_puis_automatique() {
        use crate::images::bascule_double_clic;
        let mut image = ImageRef {
            width: 1600,
            height: 1200,
            ..ImageRef::nouvelle("i", "k")
        };
        assert_eq!(
            bascule_double_clic(&image, 1.0),
            1600,
            "automatique → taille d'origine"
        );
        // FR-138 : une largeur choisie revient aussi à la taille d'origine…
        image.largeur_pc = 300;
        assert_eq!(
            bascule_double_clic(&image, 1.0),
            1600,
            "choisie → taille d'origine"
        );
        // … et de la taille d'origine on passe à l'automatique.
        image.largeur_pc = 1600;
        assert_eq!(bascule_double_clic(&image, 1.0), 0, "origine → automatique");
        image.largeur_pc = 0;
        image.width = 9000;
        assert_eq!(bascule_double_clic(&image, 1.0), 8000);
        image.width = 0;
        assert_eq!(bascule_double_clic(&image, 1.0), 0, "origine inconnue");
    }

    #[test]
    fn ligne_d_arrivee_depuis_le_document_montre() {
        // Image partie de la ligne 2, encore là : au-dessus de la ligne 1 → avant la ligne 1.
        assert_eq!(ligne_d_arrivee(2, 2, 1), 1);
        // Sous la ligne 3 (frontière 4) → avant la ligne 4 d'origine.
        assert_eq!(ligne_d_arrivee(2, 2, 4), 4);
        // Frontières qui l'entourent : à sa place (2 ou 3).
        assert_eq!(ligne_d_arrivee(2, 2, 2), 3);
        assert_eq!(ligne_d_arrivee(2, 2, 3), 3);
        // Montrée en 4 : la frontière 1 reste avant la ligne 1 d'origine.
        assert_eq!(ligne_d_arrivee(2, 4, 1), 1);
        // Montrée en 4, frontière 6 (fin d'un document de 6 lignes) → en fin (6).
        assert_eq!(ligne_d_arrivee(2, 4, 6), 6);
        // Montrée en 0, frontière 3 (avant la ligne 3 d'origine) → revenue à sa place.
        assert_eq!(ligne_d_arrivee(2, 0, 3), 3);
    }

    /// Revue : la police de l'interface dessine tout ce que les gestes affichent (raccourcis du
    /// menu sans flèche, espace insécable du pourcentage) ; typographie de FR-119.
    #[test]
    fn glyphes_du_menu_et_de_la_bulle() {
        let ctx = egui::Context::default();
        let _ = ctx.run(egui::RawInput::default(), |_| {});
        let police = FontId::proportional(12.0);
        let bulle = pourcentage(120.4);
        assert_eq!(bulle, "120\u{a0}%");
        for texte in [
            RACCOURCI_AGRANDIR,
            RACCOURCI_REDUIRE,
            TAILLE_D_ORIGINE,
            AIDE_IMAGE,
            &bulle,
        ] {
            assert!(ctx.fonts(|f| f.has_glyphs(&police, texte)), "{texte:?}");
            assert!(crate::typographie::defauts(texte).is_empty(), "{texte:?}");
        }
    }
}
