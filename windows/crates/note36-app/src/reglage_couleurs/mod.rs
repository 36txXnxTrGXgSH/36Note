//! Écran « Thème et couleurs » (FR-090, FR-134, cahier § 1.3, D-021) : thème de chaque
//! interface choisi dans une **grille de vignettes** rangée par catégorie, **teinte** des thèmes
//! calculés (barre des teintes, essayée en direct, enregistrée seulement à la validation),
//! chaque couleur modifiable par-dessus, aperçu en direct, avertissements de contraste,
//! « Rétablir le préréglage ».
//!
//! Il s'ouvre dans **sa propre fenêtre** (viewport secondaire d'egui ; fenêtre interne si le
//! système n'en offre pas), par le bouton Paramètres de la barre d'outils des notes rapides ou
//! par **Ctrl+Maj+K** dans les deux vues. FR-045 l'intégrera aux Paramètres.
//!
//! Chaque changement s'applique tout de suite à la fenêtre principale et s'enregistre dans
//! `config.json` après [`DELAI_ENREGISTREMENT`] sans autre changement (un glisser du sélecteur
//! n'écrit pas cent fois le fichier) ; l'autre fenêtre ouverte le relit alors en moins d'une
//! seconde (veille de FR-025).

mod apercu;

#[cfg(test)]
mod tests;

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use egui::color_picker::{Alpha, color_edit_button_srgba};
use egui::{
    Align, Color32, Key, KeyboardShortcut, Layout, Modifiers, RichText, ScrollArea, TextEdit,
    ViewportBuilder, ViewportClass, ViewportId,
};

use crate::mode::Mode;
use crate::theme::{
    Categorie, Jeton, MINIMUM_CONSEILLE, PAIRES_VERIFIEES, Prereglage, ReglagesThemes, Theme, contraste,
    couleur_depuis_hex, couleur_en_hex, opaque,
};

/// Raccourci d'ouverture, dans les deux vues.
pub const RACCOURCI: KeyboardShortcut =
    KeyboardShortcut::new(Modifiers::COMMAND.plus(Modifiers::SHIFT), Key::K);

/// Texte du raccourci pour les infobulles.
pub const RACCOURCI_TEXTE: &str = "Ctrl+Maj+K";

/// Calme demandé avant d'écrire `config.json` (voir le module).
pub const DELAI_ENREGISTREMENT: Duration = Duration::from_millis(300);

/// Titre de la fenêtre.
pub const TITRE: &str = "Thème et couleurs — 36Note";

/// Ce que l'écran demande à l'application après une image.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sortie {
    /// Les réglages ont changé : recalculer les thèmes (aperçu en direct dans la fenêtre).
    pub modifie: bool,
    /// Écrire les réglages dans `config.json`.
    pub enregistrer: bool,
}

/// Changement de préréglage qui effacerait des couleurs personnalisées : il attend une
/// confirmation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Confirmation {
    Prereglage(Prereglage),
    Retablir,
}

/// État de l'écran « Thème et couleurs ».
#[derive(Clone, Debug)]
pub struct EcranCouleurs {
    ouvert: bool,
    interface: Mode,
    reglages: ReglagesThemes,
    /// Saisies `#rrggbb` en cours (le texte tapé reste tel quel tant qu'il est mal formé).
    saisies: BTreeMap<Jeton, String>,
    confirmation: Option<Confirmation>,
    /// Dernier changement pas encore écrit.
    modifie_le: Option<Instant>,
    /// Affiché dans une fenêtre interne (pas de fenêtre système) à cette image.
    integre: bool,
    /// Zone du bouton « Fermer » à la dernière image (sert aux tests de clic).
    rect_fermer: Option<egui::Rect>,
    /// Teinte à l'essai (FR-134) : montrée partout, écrite seulement à la validation.
    essai: Option<u16>,
    /// L'aperçu a changé sans rien à écrire (teinte essayée, abandonnée).
    apercu_change: bool,
    /// Vignettes de la dernière image (sert aux tests de clic).
    rects_vignettes: Vec<(Prereglage, egui::Rect)>,
    /// Barre des teintes à la dernière image (sert aux tests de clic).
    rect_teintes: Option<egui::Rect>,
    /// Thèmes des vignettes à leur teinte par défaut (ordre de [`Prereglage::TOUS`]), pour une
    /// interface : calculer les 23 thèmes à teinte coûte ~2 ms, à ne pas refaire à chaque
    /// image (revue FR-134).
    vignettes: Option<(Mode, Vec<Theme>)>,
}

impl Default for EcranCouleurs {
    fn default() -> Self {
        EcranCouleurs {
            ouvert: false,
            interface: Mode::Complete,
            reglages: ReglagesThemes::default(),
            saisies: BTreeMap::new(),
            confirmation: None,
            modifie_le: None,
            integre: false,
            rect_fermer: None,
            essai: None,
            apercu_change: false,
            rects_vignettes: Vec::new(),
            rect_teintes: None,
            vignettes: None,
        }
    }
}

impl EcranCouleurs {
    /// Ouvre l'écran sur l'interface affichée, avec les réglages en vigueur.
    pub fn ouvrir(&mut self, interface: Mode, reglages: &ReglagesThemes) {
        if !self.ouvert {
            self.reglages = reglages.clone();
            self.saisies.clear();
            self.confirmation = None;
            self.essai = None;
        }
        self.ouvert = true;
        self.interface = interface;
    }

    /// Ferme l'écran ; rend vrai s'il reste un changement à écrire. Une teinte à l'essai, non
    /// validée, est abandonnée.
    pub fn fermer(&mut self) -> bool {
        self.ouvert = false;
        self.confirmation = None;
        self.annuler_teinte();
        self.modifie_le.take().is_some()
    }

    pub fn est_ouvert(&self) -> bool {
        self.ouvert
    }

    /// Choisit l'interface réglée (onglets « Vue complète » / « Notes rapides »).
    pub fn choisir_interface(&mut self, interface: Mode) {
        if interface != self.interface {
            self.annuler_teinte();
            self.interface = interface;
            self.saisies.clear();
            self.confirmation = None;
        }
    }

    /// Réglages en cours d'édition, à enregistrer (sans la teinte à l'essai).
    pub fn reglages(&self) -> &ReglagesThemes {
        &self.reglages
    }

    /// Réglages à montrer : ceux en cours d'édition, teinte à l'essai comprise (aperçu en
    /// direct dans la fenêtre principale).
    pub fn reglages_apercu(&self) -> ReglagesThemes {
        let mut r = self.reglages.clone();
        if let Some(t) = self.essai {
            r.de_mut(self.interface).fixer_teinte(Some(t));
        }
        r
    }

    /// Teinte montrée pour l'interface réglée : à l'essai, sinon choisie, sinon celle par défaut
    /// du thème (`None` : thème sans teinte).
    pub fn teinte(&self) -> Option<u16> {
        let defaut = self.prereglage().teinte_par_defaut()?;
        Some(
            self.essai
                .or_else(|| self.reglages.de(self.interface).teinte())
                .unwrap_or(defaut),
        )
    }

    /// Vrai si une teinte est à l'essai (pas encore validée).
    pub fn teinte_a_l_essai(&self) -> bool {
        self.essai.is_some()
    }

    /// Essaie une teinte (degrés) : montrée partout tout de suite, rien n'est écrit. Sans effet
    /// sur un thème sans teinte.
    pub fn essayer_teinte(&mut self, teinte: u16) {
        if self.prereglage().teinte_par_defaut().is_some() && self.teinte() != Some(teinte % 360) {
            self.essai = Some(teinte % 360);
            self.apercu_change = true;
        }
    }

    /// Valide la teinte à l'essai : elle est enregistrée (après le moment de calme habituel).
    pub fn valider_teinte(&mut self, maintenant: Instant) {
        if let Some(t) = self.essai.take() {
            self.reglages.de_mut(self.interface).fixer_teinte(Some(t));
            self.marquer(maintenant);
        }
    }

    /// Abandonne la teinte à l'essai : l'aperçu reprend la teinte enregistrée.
    pub fn annuler_teinte(&mut self) {
        if self.essai.take().is_some() {
            self.apercu_change = true;
        }
    }

    /// `config.json` changé par ailleurs (autre fenêtre) : repris, sauf si un changement fait
    /// ici n'est pas encore écrit (il l'emporte).
    /// Une teinte à l'essai visait le thème d'alors : si le thème de l'interface réglée a changé
    /// ailleurs, elle est abandonnée (sinon « Valider » l'écrirait pour le nouveau thème).
    pub fn recharger(&mut self, reglages: &ReglagesThemes) {
        if self.modifie_le.is_none() {
            if reglages.de(self.interface).prereglage != self.reglages.de(self.interface).prereglage {
                self.annuler_teinte();
            }
            self.reglages = reglages.clone();
            self.saisies.clear();
        }
    }

    /// Réglages que la fenêtre principale doit montrer, `lus` venant de `config.json` : ceux de
    /// l'écran, teinte à l'essai comprise, tant qu'il est ouvert (une relecture de
    /// `config.json` n'efface pas l'aperçu) ; `lus` sinon.
    pub fn reglages_a_montrer(&self, lus: &ReglagesThemes) -> ReglagesThemes {
        if self.ouvert {
            self.reglages_apercu()
        } else {
            lus.clone()
        }
    }

    /// Thème de l'interface réglée, tel qu'il s'affichera (teinte à l'essai comprise).
    pub fn theme(&self) -> Theme {
        self.reglages_apercu().theme_effectif(self.interface)
    }

    /// Préréglage de l'interface réglée.
    pub fn prereglage(&self) -> Prereglage {
        self.reglages.de(self.interface).prereglage()
    }

    /// Nombre de couleurs personnalisées (connues) de l'interface réglée.
    pub fn nombre_personnalisees(&self) -> usize {
        Jeton::TOUS.iter().filter(|j| self.est_personnalisee(**j)).count()
    }

    /// Vrai si le jeton a une surcharge dans l'interface réglée.
    pub fn est_personnalisee(&self, jeton: Jeton) -> bool {
        self.reglages
            .de(self.interface)
            .surcharges
            .contains_key(jeton.cle())
    }

    fn marquer(&mut self, maintenant: Instant) {
        self.modifie_le = Some(maintenant);
    }

    /// Donne une couleur à un jeton de l'interface réglée.
    pub fn fixer_couleur(&mut self, jeton: Jeton, couleur: Color32, maintenant: Instant) {
        let couleur = opaque(couleur);
        if self.theme()[jeton] == couleur && self.est_personnalisee(jeton) {
            return;
        }
        self.reglages.de_mut(self.interface).surcharger(jeton, couleur);
        self.marquer(maintenant);
    }

    /// Rend à un jeton la couleur du préréglage.
    pub fn retablir_couleur(&mut self, jeton: Jeton, maintenant: Instant) {
        if self
            .reglages
            .de_mut(self.interface)
            .surcharges
            .remove(jeton.cle())
            .is_some()
        {
            self.saisies.remove(&jeton);
            self.marquer(maintenant);
        }
    }

    /// « Rétablir le préréglage » : efface toutes les surcharges de l'interface réglée (après
    /// confirmation dans l'écran). Les jetons inconnus (version plus récente) partent aussi.
    pub fn retablir_prereglage(&mut self, maintenant: Instant) {
        let reglage = self.reglages.de_mut(self.interface);
        if !reglage.surcharges.is_empty() {
            reglage.surcharges.clear();
            self.saisies.clear();
            self.marquer(maintenant);
        }
    }

    /// Choisit le préréglage de l'interface réglée ; les couleurs personnalisées sont effacées
    /// (elles ont été choisies pour l'ancien préréglage) — l'écran demande confirmation avant.
    /// La teinte choisie pour l'ancien thème part aussi (FR-134).
    pub fn choisir_prereglage(&mut self, prereglage: Prereglage, maintenant: Instant) {
        if self.reglages.de(self.interface).prereglage == prereglage.cle() {
            return;
        }
        self.annuler_teinte();
        let reglage = self.reglages.de_mut(self.interface);
        reglage.choisir(prereglage);
        reglage.surcharges.clear();
        self.saisies.clear();
        self.marquer(maintenant);
    }

    /// Vrai (une fois) quand le dernier changement attend depuis [`DELAI_ENREGISTREMENT`].
    pub fn a_enregistrer(&mut self, maintenant: Instant) -> bool {
        match self.modifie_le {
            Some(t) if maintenant.saturating_duration_since(t) >= DELAI_ENREGISTREMENT => {
                self.modifie_le = None;
                true
            }
            _ => false,
        }
    }

    /// Avertissements de contraste qui concernent ce jeton (comme texte ou comme fond).
    pub fn avertissements_de(&self, jeton: Jeton) -> Vec<String> {
        avertissements_jeton(&self.theme(), jeton)
    }

    /// Affiche l'écran s'il est ouvert, dans sa propre fenêtre.
    pub fn afficher(&mut self, ctx: &egui::Context, maintenant: Instant) -> Sortie {
        if !self.ouvert {
            return Sortie::default();
        }
        let mut sortie = Sortie::default();
        let constructeur = ViewportBuilder::default()
            .with_title(TITRE)
            .with_inner_size([600.0, 720.0])
            .with_min_inner_size([460.0, 420.0]);
        ctx.show_viewport_immediate(
            ViewportId::from_hash_of("36note-couleurs"),
            constructeur,
            |ctx, classe| {
                self.integre = classe == ViewportClass::Embedded;
                if self.integre {
                    // Pas de fenêtre système possible : fenêtre interne.
                    let mut ouvert = true;
                    egui::Window::new(TITRE)
                        .open(&mut ouvert)
                        .default_size([560.0, 600.0])
                        .collapsible(false)
                        .show(ctx, |ui| self.contenu(ui, maintenant, &mut sortie));
                    if !ouvert {
                        self.ouvert = false;
                    }
                } else {
                    egui::CentralPanel::default().show(ctx, |ui| self.contenu(ui, maintenant, &mut sortie));
                    if ctx.input(|i| i.viewport().close_requested()) {
                        self.ouvert = false;
                    }
                }
            },
        );
        if self.modifie_le == Some(maintenant) {
            sortie.modifie = true;
        }
        if !self.ouvert {
            // Fermée : ce qui restait à écrire l'est tout de suite (pas la teinte à l'essai).
            sortie.enregistrer |= self.fermer();
        } else if self.a_enregistrer(maintenant) {
            sortie.enregistrer = true;
        } else if self.modifie_le.is_some() {
            ctx.request_repaint_after(DELAI_ENREGISTREMENT);
        }
        if std::mem::take(&mut self.apercu_change) {
            sortie.modifie = true;
        }
        sortie
    }

    fn contenu(&mut self, ui: &mut egui::Ui, maintenant: Instant, sortie: &mut Sortie) {
        let avant = self.modifie_le;
        // Interface réglée.
        ui.horizontal(|ui| {
            for mode in Mode::TOUS {
                if ui.selectable_label(self.interface == mode, mode.nom()).clicked() {
                    self.choisir_interface(mode);
                }
            }
        });
        ui.separator();

        // Pied : boutons, toujours visibles.
        egui::TopBottomPanel::bottom("couleurs-pied")
            .show_separator_line(true)
            .show_inside(ui, |ui| {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    let n = self.nombre_personnalisees();
                    if ui
                        .add_enabled(n > 0, egui::Button::new("Rétablir le préréglage"))
                        .on_hover_text("Efface les couleurs personnalisées de cette interface")
                        .clicked()
                    {
                        self.confirmation = Some(Confirmation::Retablir);
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let fermer = ui.button("Fermer");
                        self.rect_fermer = Some(fermer.rect);
                        if fermer.clicked() {
                            self.ouvert = false;
                        }
                    });
                });
            });

        let hauteur = if self.integre {
            420.0
        } else {
            ui.available_height()
        };
        ScrollArea::vertical()
            .auto_shrink([false, false])
            .max_height(hauteur)
            .show(ui, |ui| {
                // Grille des thèmes, par catégorie (FR-134).
                self.grille(ui, maintenant);
                self.afficher_confirmation(ui, maintenant);
                self.reglage_teinte(ui, maintenant);

                // Aperçu en direct.
                ui.add_space(6.0);
                apercu::dessiner(ui, &self.theme(), self.interface);
                ui.add_space(6.0);

                let total: usize = crate::theme::avertissements(&self.theme()).len();
                if total > 0 {
                    ui.label(
                        RichText::new(format!(
                            "⚠ {total} paire{} de couleurs sous le contraste conseillé ({}:1) : voir ci-dessous. \
                             L’enregistrement reste permis.",
                            if total > 1 { "s" } else { "" },
                            decimal(MINIMUM_CONSEILLE)
                        ))
                        .color(ui.visuals().warn_fg_color),
                    );
                }

                // Les couleurs, une par ligne, posées par-dessus le thème.
                let n = self.nombre_personnalisees();
                egui::CollapsingHeader::new(if n == 0 {
                    "Couleurs une par une".to_owned()
                } else {
                    format!("Couleurs une par une ({n} personnalisée{})", pluriel(n))
                })
                .id_salt("couleurs-une-par-une")
                .default_open(true)
                .show(ui, |ui| {
                    let theme = self.theme();
                    for jeton in Jeton::TOUS {
                        self.ligne_jeton(ui, jeton, &theme, maintenant);
                    }
                });
            });
        if self.modifie_le != avant {
            sortie.modifie = true;
        }
    }

    /// Grille des vignettes : une rangée par catégorie, chaque vignette peinte avec son thème
    /// dans l'interface réglée (le thème choisi à la teinte montrée, les autres à leur teinte
    /// par défaut). Un clic choisit le thème (confirmation s'il efface des couleurs
    /// personnalisées).
    fn grille(&mut self, ui: &mut egui::Ui, maintenant: Instant) {
        let actuel = self.prereglage();
        let teinte = self.teinte();
        let cadre = ui.visuals().widgets.active.bg_stroke.color;
        let interface = self.interface;
        if self.vignettes.as_ref().is_none_or(|(m, _)| *m != interface) {
            let themes = Prereglage::TOUS.iter().map(|p| p.theme(interface)).collect();
            self.vignettes = Some((interface, themes));
        }
        self.rects_vignettes.clear();
        for categorie in Categorie::TOUTES {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new(categorie.nom()).strong());
                ui.label(RichText::new(categorie.description()).small().weak());
            });
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(10.0, 8.0);
                for p in categorie.themes() {
                    let choisi = p == actuel;
                    let en_cache = Prereglage::TOUS
                        .iter()
                        .position(|q| *q == p)
                        .and_then(|i| self.vignettes.as_ref().and_then(|(_, v)| v.get(i)).copied());
                    let theme = match en_cache {
                        Some(t) if !choisi => t,
                        _ => p.theme_teinte(self.interface, teinte),
                    };
                    let reponse =
                        apercu::vignette(ui, &theme, p.nom(), choisi, cadre).on_hover_text(p.description());
                    self.rects_vignettes.push((p, reponse.rect));
                    if reponse.clicked() && !choisi {
                        if self.nombre_personnalisees() > 0 {
                            self.confirmation = Some(Confirmation::Prereglage(p));
                        } else {
                            self.choisir_prereglage(p, maintenant);
                        }
                    }
                }
            });
        }
        ui.add_space(4.0);
    }

    /// Teinte du thème calculé choisi : barre des teintes et valeur en degrés, essayées en
    /// direct ; « Valider la teinte » l'enregistre, « Annuler » rend la teinte enregistrée.
    fn reglage_teinte(&mut self, ui: &mut egui::Ui, maintenant: Instant) {
        self.rect_teintes = None;
        let (Some(ambiance), Some(teinte)) = (self.prereglage().ambiance(), self.teinte()) else {
            return;
        };
        ui.separator();
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("Teinte de « {} »", self.prereglage().nom())).strong());
            let mut valeur = teinte;
            if ui
                .add(egui::DragValue::new(&mut valeur).range(0..=359).suffix("°"))
                .on_hover_text("Teinte en degrés, de 0 à 359")
                .changed()
            {
                self.essayer_teinte(valeur);
            }
        });
        let repere = ui.visuals().text_color();
        let (reponse, visee) = apercu::barre_teintes(ui, &ambiance, self.interface, teinte, repere);
        self.rect_teintes = Some(reponse.rect);
        if let Some(t) = visee {
            self.essayer_teinte(t);
        }
        ui.horizontal(|ui| {
            let essai = self.teinte_a_l_essai();
            if ui
                .add_enabled(essai, egui::Button::new("Valider la teinte"))
                .on_hover_text("Enregistre la teinte essayée")
                .clicked()
            {
                self.valider_teinte(maintenant);
            }
            if ui
                .add_enabled(essai, egui::Button::new("Annuler"))
                .on_hover_text("Reprend la teinte enregistrée")
                .clicked()
            {
                self.annuler_teinte();
            }
            if essai {
                ui.label(
                    RichText::new("Teinte à l’essai, pas encore enregistrée")
                        .small()
                        .color(ui.visuals().warn_fg_color),
                );
            }
        });
    }

    fn afficher_confirmation(&mut self, ui: &mut egui::Ui, maintenant: Instant) {
        let Some(confirmation) = self.confirmation else {
            return;
        };
        let n = self.nombre_personnalisees();
        let message = match confirmation {
            Confirmation::Prereglage(p) => format!(
                "Passer au préréglage « {} » efface {n} couleur{} personnalisée{} de « {} ».",
                p.nom(),
                pluriel(n),
                pluriel(n),
                self.interface.nom()
            ),
            Confirmation::Retablir => format!(
                "Rétablir le préréglage « {} » efface {n} couleur{} personnalisée{} de « {} ».",
                self.prereglage().nom(),
                pluriel(n),
                pluriel(n),
                self.interface.nom()
            ),
        };
        ui.group(|ui| {
            ui.label(RichText::new(message).color(ui.visuals().warn_fg_color));
            ui.horizontal(|ui| {
                if ui.button("Confirmer").clicked() {
                    match confirmation {
                        Confirmation::Prereglage(p) => self.choisir_prereglage(p, maintenant),
                        Confirmation::Retablir => self.retablir_prereglage(maintenant),
                    }
                    self.confirmation = None;
                }
                if ui.button("Annuler").clicked() {
                    self.confirmation = None;
                }
            });
        });
    }

    fn ligne_jeton(&mut self, ui: &mut egui::Ui, jeton: Jeton, theme: &Theme, maintenant: Instant) {
        ui.horizontal(|ui| {
            let mut couleur = theme[jeton];
            if color_edit_button_srgba(ui, &mut couleur, Alpha::Opaque)
                .on_hover_text("Choisir la couleur")
                .changed()
            {
                self.fixer_couleur(jeton, couleur, maintenant);
                self.saisies.remove(&jeton);
            }
            let personnalisee = self.est_personnalisee(jeton);
            let libelle = RichText::new(jeton.libelle());
            ui.add_sized(
                [190.0, 20.0],
                egui::Label::new(if personnalisee { libelle.strong() } else { libelle }),
            );
            let saisie = self
                .saisies
                .entry(jeton)
                .or_insert_with(|| couleur_en_hex(theme[jeton]));
            let champ = ui.add(TextEdit::singleline(saisie).desired_width(72.0).char_limit(7));
            if champ.changed()
                && let Some(c) = couleur_depuis_hex(saisie.trim())
            {
                self.fixer_couleur(jeton, c, maintenant);
            }
            if champ.lost_focus() {
                // Une saisie mal formée est abandonnée : le champ reprend la couleur en vigueur.
                self.saisies.remove(&jeton);
            }
            if personnalisee
                && ui
                    .small_button("↺")
                    .on_hover_text("Reprendre la couleur du préréglage")
                    .clicked()
            {
                self.retablir_couleur(jeton, maintenant);
            }
        });
        for message in self.avertissements_de(jeton) {
            ui.label(RichText::new(message).small().color(ui.visuals().warn_fg_color));
        }
    }
}

fn pluriel(n: usize) -> &'static str {
    if n > 1 { "s" } else { "" }
}

fn decimal(valeur: f32) -> String {
    format!("{valeur:.1}").replace('.', ",")
}

/// « ⚠ Contraste 3,2:1 — sous le minimum conseillé de 4,5:1 (avec Fond) » pour chaque paire
/// surveillée qui contient `jeton` et passe sous le minimum.
pub fn avertissements_jeton(theme: &Theme, jeton: Jeton) -> Vec<String> {
    PAIRES_VERIFIEES
        .iter()
        .filter(|(texte, fond)| *texte == jeton || *fond == jeton)
        .filter_map(|&(texte, fond)| {
            let rapport = contraste(theme[texte], theme[fond]);
            let autre = if texte == jeton { fond } else { texte };
            (rapport < MINIMUM_CONSEILLE).then(|| {
                format!(
                    "⚠ Contraste {}:1 — sous le minimum conseillé de {}:1 (avec « {} »)",
                    decimal(rapport),
                    decimal(MINIMUM_CONSEILLE),
                    autre.libelle()
                )
            })
        })
        .collect()
}
