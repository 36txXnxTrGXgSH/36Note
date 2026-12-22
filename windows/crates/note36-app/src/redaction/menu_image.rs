//! Menu clic droit d'une image (FR-146) : le même dans les notes rapides et les pages de la vue
//! complète (même widget, même `Popup` que le menu du texte, FR-137).
//!
//! - **Ouverture** : clic droit sur l'image (elle est choisie, puis le menu s'ouvre au
//!   pointeur) ; Maj+F10 quand le curseur est sur sa ligne (image choisie), au curseur.
//! - **Contenu** (décidé dans la fiche) : Couper · Copier l'image · Supprimer — Enregistrer
//!   l'image sous… (note protégée : le fichier sera en clair, FR-137) — Taille › Taille
//!   d'origine, Ajuster à la largeur, 50 %, 200 %, puis Agrandir, Réduire, Taille automatique
//!   (l'existant de la vue complète, FR-126) — Faire pivoter › à gauche, à droite (le fichier est
//!   tourné sous le même id et la même clé, `version` + 1, comme `ImageStore.pivoter`
//!   d'Android : tous les formats affichables s'y prêtent, un GIF n'en garde que sa première
//!   image et repart en JPEG, comme sur Android) — Aligner › à gauche, au centre, à droite
//!   (`Block.alignement`, partagé avec Android) — Monter, Descendre (d'une ligne, jamais
//!   au-dessus du titre d'une note rapide) — Remplacer l'image… — pied : dimensions en pixels,
//!   format, poids du fichier.
//! - Chaque choix qui change la note est **une** étape d'annulation. Ce qui demande le disque
//!   (copie décodée, enregistrement, rotation, remplacement) passe par le propriétaire de la
//!   zone (`InsertionImages::gestes`) ; sans lui, ces entrées sont grisées.
//! - Les tailles « 50 % » et « 200 % » se comptent sur la taille d'origine (un pixel de l'image
//!   pour un pixel de l'écran, D-062) ; « Ajuster à la largeur » prend la largeur visible du
//!   texte. Toutes restent dans les bornes des poignées (48 points, 4 × l'origine, D-062).

use std::path::Path;

use egui::{RichText, Ui};
use note36_core::modele::{Alignement, ImageRef};

use super::Redaction;
use super::image_vue::{ActionImage, IMAGE_EN_CLAIR, LARGEUR_PC_MIN};
use crate::menus::{Commande, texte_de};
use crate::theme::Theme;

/// Libellés et raccourcis du menu (vérifiés par le test des glyphes : les flèches manquent aux
/// polices d'egui, d'où « Alt+Haut », comme `menus::texte`).
pub const COUPER: &str = "Couper l’image";
pub const COPIER: &str = "Copier l’image";
pub const SUPPRIMER: &str = "Supprimer l’image";
pub const ENREGISTRER: &str = "Enregistrer l’image sous…";
pub const TAILLE: &str = "Taille";
pub const ORIGINE: &str = "Taille d’origine (100\u{a0}%)";
pub const AJUSTER: &str = "Ajuster à la largeur";
pub const MOITIE: &str = "50\u{a0}%";
pub const DOUBLE: &str = "200\u{a0}%";
pub const AGRANDIR: &str = "Agrandir";
pub const REDUIRE: &str = "Réduire";
pub const AUTOMATIQUE: &str = "Taille automatique";
pub const PIVOTER: &str = "Faire pivoter";
pub const PIVOTER_GAUCHE: &str = "À gauche";
pub const PIVOTER_DROITE: &str = "À droite";
pub const ALIGNER: &str = "Aligner";
pub const ALIGNER_GAUCHE: &str = "À gauche";
pub const ALIGNER_CENTRE: &str = "Au centre";
pub const ALIGNER_DROITE: &str = "À droite";
pub const MONTER: &str = "Monter d’une ligne";
pub const DESCENDRE: &str = "Descendre d’une ligne";
pub const REMPLACER: &str = "Remplacer l’image…";
const RACCOURCI_AGRANDIR: &str = "Ctrl+Maj+Droite";
const RACCOURCI_REDUIRE: &str = "Ctrl+Maj+Gauche";
const RACCOURCI_MONTER: &str = "Alt+Haut";
const RACCOURCI_DESCENDRE: &str = "Alt+Bas";
const SUPPR: &str = "Suppr";
/// Entrée grisée faute de propriétaire qui traite les gestes d'images.
const INDISPONIBLE: &str = "Indisponible ici";
/// Largeur minimale du menu.
const LARGEUR: f32 = 260.0;

/// Une taille du sous-menu « Taille ».
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Taille {
    Origine,
    Largeur,
    /// Pourcentage de la taille d'origine.
    Pourcent(u32),
    Agrandir,
    Reduire,
    Automatique,
}

/// Un choix du menu de l'image.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ChoixImage {
    Couper,
    Copier,
    Supprimer,
    Enregistrer,
    Taille(Taille),
    /// Quarts de tour, positif dans le sens des aiguilles d'une montre.
    Pivoter(i32),
    Aligner(Option<Alignement>),
    Monter,
    Descendre,
    Remplacer,
}

/// Ce que le menu de l'image montre, lu à chaque image où il est ouvert.
#[derive(Clone, Debug)]
pub struct EtatImage {
    pub reference: ImageRef,
    /// Copier possible (propriétaire branché, ou dossier des données connu).
    pub copiable: bool,
    /// Un propriétaire traite les gestes d'images (enregistrement, rotation, remplacement).
    pub gestes: bool,
    pub protegee: bool,
    pub origine_possible: bool,
    /// Dimensions connues : 50 %, 200 % et l'ajustement se calculent.
    pub dimensions: bool,
    /// Alignement actuel (`None` : à gauche).
    pub alignement: Option<Alignement>,
    pub monter: bool,
    pub descendre: bool,
    pub pied: String,
    /// Image d'une cellule de tableau (FR-141) : ni « Ajuster à la largeur », ni « Aligner », ni
    /// « Monter / Descendre » (l'image suit sa cellule ; `ImageRef` n'a pas d'alignement).
    pub cellule: bool,
}

/// Nombre entier avec l'espace insécable des milliers (« 1 920 »).
fn milliers(n: u64) -> String {
    let chiffres = n.to_string();
    let mut sortie = String::new();
    for (i, c) in chiffres.chars().enumerate() {
        if i > 0 && (chiffres.len() - i).is_multiple_of(3) {
            sortie.push('\u{a0}');
        }
        sortie.push(c);
    }
    sortie
}

/// Poids d'un fichier : « 512 octets », « 245 Ko », « 3,4 Mo » (multiples de 1 024, comme
/// l'Explorateur de Windows).
pub fn poids(octets: u64) -> String {
    const KO: f64 = 1024.0;
    let o = octets as f64;
    if octets < 1024 {
        format!("{octets}\u{a0}octet{}", if octets > 1 { "s" } else { "" })
    } else if o < KO * KO {
        format!("{}\u{a0}Ko", milliers((o / KO).round() as u64))
    } else {
        format!("{:.1}\u{a0}Mo", o / (KO * KO)).replace('.', ",")
    }
}

/// Nom court du format d'après le type MIME (« JPEG », « PNG »…).
pub fn format(mime: &str) -> String {
    match mime {
        "image/jpeg" | "image/jpg" => "JPEG".to_owned(),
        _ => mime
            .strip_prefix("image/")
            .filter(|s| !s.is_empty())
            .map_or_else(|| "Format inconnu".to_owned(), str::to_uppercase),
    }
}

/// Octets de l'image d'après la taille de son fichier chiffré : texte base64 de
/// `iv (12) ‖ chiffré ‖ étiquette (16)` (`note36_core::images`), à quelques octets près (le
/// remplissage base64 n'est pas lu).
pub fn octets_d_apres_le_fichier(taille_fichier: u64) -> u64 {
    (taille_fichier / 4 * 3).saturating_sub(12 + 16)
}

/// Poids de l'image `reference` dans le dossier des données (taille du fichier, sans le lire
/// ni le déchiffrer) ; `None` si le fichier manque.
pub fn poids_du_fichier(dossier: &Path, reference: &ImageRef) -> Option<u64> {
    let chemin = note36_core::images::fichier(dossier, &reference.id).ok()?;
    let taille = std::fs::metadata(chemin).ok()?.len();
    Some(octets_d_apres_le_fichier(taille))
}

/// Pied du menu : « 1 920 × 1 080 pixels · PNG · 245 Ko ».
pub fn pied(reference: &ImageRef, octets: Option<u64>) -> String {
    let mut parties = Vec::new();
    if reference.width > 0 && reference.height > 0 {
        parties.push(format!(
            "{}\u{a0}×\u{a0}{}\u{a0}pixels",
            milliers(reference.width as u64),
            milliers(reference.height as u64)
        ));
    } else {
        parties.push("Dimensions inconnues".to_owned());
    }
    parties.push(format(&reference.mime));
    if let Some(o) = octets {
        parties.push(poids(o));
    }
    parties.join(" · ")
}

/// Un élément ; vrai s'il est cliqué. Grisé sans propriétaire : infobulle « Indisponible ici ».
fn element(ui: &mut Ui, actif: bool, libelle: &str, raccourci: &str) -> bool {
    let mut bouton = egui::Button::new(libelle);
    if !raccourci.is_empty() {
        bouton = bouton.shortcut_text(raccourci);
    }
    ui.add_enabled(actif, bouton).clicked()
}

/// Élément qui demande le propriétaire des gestes d'images.
fn element_du_proprietaire(ui: &mut Ui, e: &EtatImage, libelle: &str) -> egui::Response {
    let r = ui.add_enabled(e.gestes, egui::Button::new(libelle));
    if e.gestes {
        r
    } else {
        r.on_disabled_hover_text(INDISPONIBLE)
    }
}

/// Dessine le menu de l'image ; rend le choix cliqué.
pub fn afficher(ui: &mut Ui, e: &EtatImage, theme: &Theme) -> Option<ChoixImage> {
    let mut choix = None;
    ui.set_min_width(LARGEUR);
    if element(ui, e.copiable, COUPER, &texte_de(Commande::Couper)) {
        choix = Some(ChoixImage::Couper);
    }
    if element(ui, e.copiable, COPIER, &texte_de(Commande::Copier)) {
        choix = Some(ChoixImage::Copier);
    }
    if element(ui, true, SUPPRIMER, SUPPR) {
        choix = Some(ChoixImage::Supprimer);
    }
    ui.separator();
    let r = element_du_proprietaire(ui, e, ENREGISTRER);
    let r = if e.gestes && e.protegee {
        r.on_hover_text(IMAGE_EN_CLAIR)
    } else {
        r
    };
    if r.clicked() {
        choix = Some(ChoixImage::Enregistrer);
    }
    ui.separator();
    ui.menu_button(TAILLE, |ui| {
        let mut si = |cond: bool, t: Taille| {
            if cond {
                choix = Some(ChoixImage::Taille(t));
            }
        };
        si(element(ui, e.origine_possible, ORIGINE, ""), Taille::Origine);
        if !e.cellule {
            si(element(ui, e.dimensions, AJUSTER, ""), Taille::Largeur);
        }
        si(element(ui, e.dimensions, MOITIE, ""), Taille::Pourcent(50));
        si(element(ui, e.dimensions, DOUBLE, ""), Taille::Pourcent(200));
        ui.separator();
        si(element(ui, true, AGRANDIR, RACCOURCI_AGRANDIR), Taille::Agrandir);
        si(element(ui, true, REDUIRE, RACCOURCI_REDUIRE), Taille::Reduire);
        si(
            element(ui, e.reference.largeur_pc != 0, AUTOMATIQUE, ""),
            Taille::Automatique,
        );
    });
    ui.menu_button(PIVOTER, |ui| {
        if element_du_proprietaire(ui, e, PIVOTER_GAUCHE).clicked() {
            choix = Some(ChoixImage::Pivoter(-1));
        }
        if element_du_proprietaire(ui, e, PIVOTER_DROITE).clicked() {
            choix = Some(ChoixImage::Pivoter(1));
        }
    });
    if !e.cellule {
        ui.menu_button(ALIGNER, |ui| {
            for (libelle, alignement) in [
                (ALIGNER_GAUCHE, None),
                (ALIGNER_CENTRE, Some(Alignement::Centre)),
                (ALIGNER_DROITE, Some(Alignement::Droite)),
            ] {
                if ui.radio(e.alignement == alignement, libelle).clicked() {
                    choix = Some(ChoixImage::Aligner(alignement));
                }
            }
        });
        if element(ui, e.monter, MONTER, RACCOURCI_MONTER) {
            choix = Some(ChoixImage::Monter);
        }
        if element(ui, e.descendre, DESCENDRE, RACCOURCI_DESCENDRE) {
            choix = Some(ChoixImage::Descendre);
        }
    }
    ui.separator();
    if element_du_proprietaire(ui, e, REMPLACER).clicked() {
        choix = Some(ChoixImage::Remplacer);
    }
    ui.separator();
    ui.add(egui::Label::new(RichText::new(&e.pied).size(11.0).color(theme.texte_attenue)).selectable(false));
    choix
}

impl Redaction {
    /// Ce que montre le menu de l'image de la ligne `n` ; `None` si ce n'est plus une image.
    pub(super) fn etat_menu_image(&self, n: usize, pied: &str, dossier: Option<&Path>) -> Option<EtatImage> {
        let reference = self.image_de(n)?.clone();
        let ppp = self.pixels_par_point();
        let gestes = self.page.is_some() || self.gestes_d_images_branches();
        let alignement = self
            .edition
            .doc
            .ligne(n)
            .and_then(|v| v.bloc.alignement.as_deref().and_then(Alignement::depuis));
        let premiere = usize::from(self.edition.titre_simple);
        Some(EtatImage {
            copiable: gestes || dossier.is_some(),
            gestes,
            protegee: self.note_protegee(),
            origine_possible: crate::images::taille_origine(&reference, ppp) > 0
                && !crate::images::a_la_taille_d_origine(&reference, ppp),
            dimensions: reference.width > 0 && reference.height > 0,
            alignement,
            monter: n > premiere,
            descendre: n + 1 < self.edition.doc.nb_lignes(),
            pied: pied.to_owned(),
            reference,
            cellule: false,
        })
    }

    /// Applique un choix du menu de l'image de la ligne `n` ; ce qui change la note fait une
    /// seule étape d'annulation. `dossier` : celui des données (copie sans propriétaire).
    pub(super) fn appliquer_choix_image(
        &mut self,
        ctx: &egui::Context,
        n: usize,
        choix: ChoixImage,
        ms: u64,
        dossier: Option<&Path>,
    ) {
        let Some(reference) = self.image_de(n).cloned() else {
            return;
        };
        let gestes = self.page.is_some() || self.gestes_d_images_branches();
        match choix {
            ChoixImage::Couper | ChoixImage::Copier => {
                if gestes {
                    // Lecture et décodage sur le fil du propriétaire (FR-117, FR-136) ; le fichier
                    // reste sur le disque après la suppression du bloc (Ctrl+Z le rend).
                    self.action_image = Some(ActionImage::Copier(reference));
                } else if let Some(dossier) = dossier
                    && let Ok(pixels) = super::lire_et_decoder(dossier, &reference, super::COTE_COPIE)
                {
                    ctx.copy_image(pixels);
                }
                if choix == ChoixImage::Couper && self.edition.supprimer_image(n) {
                    self.edition.enregistrer(ms, false);
                }
            }
            ChoixImage::Supprimer => {
                if self.edition.supprimer_image(n) {
                    self.edition.enregistrer(ms, false);
                }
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
            ChoixImage::Enregistrer | ChoixImage::Pivoter(_) | ChoixImage::Remplacer => {}
            ChoixImage::Taille(taille) => self.tailler_image(n, &reference, taille, ms),
            ChoixImage::Aligner(alignement) => {
                self.aligner_image(n, alignement, ms);
                self.choisir_image(n);
            }
            ChoixImage::Monter | ChoixImage::Descendre => {
                let bloc = self.edition.doc.ligne(n).map(|v| v.bloc.id.clone());
                if self.edition.deplacer_atomique(n, choix == ChoixImage::Monter) {
                    self.edition.enregistrer(ms, false);
                    if let Some(ligne) = bloc.and_then(|b| self.ligne_du_bloc_image(&b)) {
                        self.choisir_image(ligne);
                    }
                }
            }
        }
    }

    /// Choix du sous-menu « Taille » pour l'image de la ligne `n`.
    fn tailler_image(&mut self, n: usize, reference: &ImageRef, taille: Taille, ms: u64) {
        let ppp = self.pixels_par_point();
        let origine = crate::images::largeur_origine(reference.width.max(1) as f32, ppp);
        let max = self.largeur_max_de(n);
        let borner = |l: f32| super::image_vue::largeur_pc(l.clamp((LARGEUR_PC_MIN as f32).min(max), max));
        match taille {
            Taille::Origine => {
                self.image_a_la_taille_d_origine(n, ms);
            }
            Taille::Largeur if reference.width > 0 => {
                let largeur = self.largeur_visible_images();
                self.ecrire_largeur(n, borner(largeur), ms);
            }
            Taille::Pourcent(p) if reference.width > 0 => {
                self.ecrire_largeur(n, borner(origine * p as f32 / 100.0), ms);
            }
            Taille::Largeur | Taille::Pourcent(_) => {}
            Taille::Agrandir => self.changer_de_taille(n, true, ms),
            Taille::Reduire => self.changer_de_taille(n, false, ms),
            Taille::Automatique => self.ecrire_largeur(n, 0, ms),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pied_dimensions_format_poids() {
        let reference = ImageRef {
            width: 1920,
            height: 1080,
            mime: "image/png".to_owned(),
            ..ImageRef::nouvelle("i", "k")
        };
        assert_eq!(
            pied(&reference, Some(250_880)),
            "1\u{a0}920\u{a0}×\u{a0}1\u{a0}080\u{a0}pixels · PNG · 245\u{a0}Ko"
        );
        let inconnue = ImageRef::nouvelle("i", "k");
        assert_eq!(pied(&inconnue, None), "Dimensions inconnues · JPEG");
        assert_eq!(poids(1), "1\u{a0}octet");
        assert_eq!(poids(900), "900\u{a0}octets");
        assert_eq!(poids(3_565_158), "3,4\u{a0}Mo");
        assert_eq!(poids(1_000 * 1024), "1\u{a0}000\u{a0}Ko");
        assert_eq!(format("image/webp"), "WEBP");
        assert_eq!(format(""), "Format inconnu");
        // Fichier chiffré : base64 de iv ‖ chiffré ‖ étiquette.
        let clair = 3000_u64;
        let fichier = (clair + 28).div_ceil(3) * 4;
        let estime = octets_d_apres_le_fichier(fichier);
        assert!(estime.abs_diff(clair) <= 2, "{estime}");
    }

    /// D-052 : la police de l'interface dessine tous les libellés ; typographie de FR-119.
    #[test]
    fn glyphes_et_typographie_du_menu() {
        let ctx = egui::Context::default();
        let _ = ctx.run(egui::RawInput::default(), |_| {});
        let police = egui::FontId::proportional(14.0);
        let reference = ImageRef {
            width: 12_345,
            height: 80,
            mime: "image/gif".to_owned(),
            ..ImageRef::nouvelle("i", "k")
        };
        let bas_de_menu = pied(&reference, Some(5_000_000));
        for texte in [
            COUPER,
            COPIER,
            SUPPRIMER,
            ENREGISTRER,
            TAILLE,
            ORIGINE,
            AJUSTER,
            MOITIE,
            DOUBLE,
            AGRANDIR,
            REDUIRE,
            AUTOMATIQUE,
            PIVOTER,
            PIVOTER_GAUCHE,
            PIVOTER_DROITE,
            ALIGNER,
            ALIGNER_GAUCHE,
            ALIGNER_CENTRE,
            ALIGNER_DROITE,
            MONTER,
            DESCENDRE,
            REMPLACER,
            RACCOURCI_AGRANDIR,
            RACCOURCI_REDUIRE,
            RACCOURCI_MONTER,
            RACCOURCI_DESCENDRE,
            INDISPONIBLE,
            IMAGE_EN_CLAIR,
            &bas_de_menu,
        ] {
            assert!(ctx.fonts(|f| f.has_glyphs(&police, texte)), "{texte:?}");
            assert!(crate::typographie::defauts(texte).is_empty(), "{texte:?}");
        }
    }
}
