//! Écran « Couleurs » (FR-090, cahier § 1.3, D-021) : thème de chaque interface, préréglage et
//! chaque couleur modifiable, aperçu en direct, avertissements de contraste, « Rétablir le
//! préréglage ».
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
    Jeton, MINIMUM_CONSEILLE, PAIRES_VERIFIEES, Prereglage, ReglagesThemes, Theme, contraste,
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
pub const TITRE: &str = "Couleurs — 36Note";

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

/// État de l'écran « Couleurs ».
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
        }
        self.ouvert = true;
        self.interface = interface;
    }

    /// Ferme l'écran ; rend vrai s'il reste un changement à écrire.
    pub fn fermer(&mut self) -> bool {
        self.ouvert = false;
        self.confirmation = None;
        self.modifie_le.take().is_some()
    }

    pub fn est_ouvert(&self) -> bool {
        self.ouvert
    }

    /// Choisit l'interface réglée (onglets « Vue complète » / « Notes rapides »).
    pub fn choisir_interface(&mut self, interface: Mode) {
        if interface != self.interface {
            self.interface = interface;
            self.saisies.clear();
            self.confirmation = None;
        }
    }

    /// Réglages en cours d'édition (à appliquer et à enregistrer).
    pub fn reglages(&self) -> &ReglagesThemes {
        &self.reglages
    }

    /// `config.json` changé par ailleurs (autre fenêtre) : repris, sauf si un changement fait
    /// ici n'est pas encore écrit (il l'emporte).
    pub fn recharger(&mut self, reglages: &ReglagesThemes) {
        if self.modifie_le.is_none() {
            self.reglages = reglages.clone();
            self.saisies.clear();
        }
    }

    /// Thème de l'interface réglée, tel qu'il s'affichera.
    pub fn theme(&self) -> Theme {
        self.reglages.theme_effectif(self.interface)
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
    pub fn choisir_prereglage(&mut self, prereglage: Prereglage, maintenant: Instant) {
        let reglage = self.reglages.de_mut(self.interface);
        if reglage.prereglage == prereglage.cle() {
            return;
        }
        reglage.prereglage = prereglage.cle().to_owned();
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
            // Fermée : ce qui restait à écrire l'est tout de suite.
            sortie.enregistrer |= self.fermer();
        } else if self.a_enregistrer(maintenant) {
            sortie.enregistrer = true;
        } else if self.modifie_le.is_some() {
            ctx.request_repaint_after(DELAI_ENREGISTREMENT);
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

        // Préréglage.
        ui.horizontal_wrapped(|ui| {
            ui.label("Préréglage :");
            let actuel = self.prereglage();
            for p in Prereglage::TOUS {
                if ui.selectable_label(actuel == p, p.nom()).clicked() && p != actuel {
                    if self.nombre_personnalisees() > 0 {
                        self.confirmation = Some(Confirmation::Prereglage(p));
                    } else {
                        self.choisir_prereglage(p, maintenant);
                    }
                }
            }
        });
        self.afficher_confirmation(ui, maintenant);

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

        // Les couleurs, une par ligne.
        let hauteur = if self.integre {
            320.0
        } else {
            ui.available_height()
        };
        ScrollArea::vertical()
            .auto_shrink([false, false])
            .max_height(hauteur)
            .show(ui, |ui| {
                let theme = self.theme();
                for jeton in Jeton::TOUS {
                    self.ligne_jeton(ui, jeton, &theme, maintenant);
                }
            });
        if self.modifie_le != avant {
            sortie.modifie = true;
        }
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
