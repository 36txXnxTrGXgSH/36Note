//! Fenêtre « Paramètres » du mode rapide (FR-045, bouton ⚙ de la barre d'outils) : les réglages
//! du quotidien, rangés dans `config.json`.
//!
//! - Nom du dossier des notes rapides (renomme le dossier, FR-028 ; vide refusé ; 200 caractères
//!   au plus) ; préréglage de thème **par interface** (Vue complète, Notes rapides ; aperçu
//!   immédiat) ; retour à la ligne par défaut ; conservation de la corbeille (7 / 30 / 90 jours) ;
//!   reverrouillage automatique (5 / 15 / 60 minutes / jamais = 0).
//! - « Thème et couleurs… » (grille des thèmes, teinte et couleurs, FR-090, FR-134), « Nouveautés » (FR-023), version.
//! - L'écran ne fait que dessiner des [`ValeursParametres`] (relues à chaque image, donc à jour
//!   quand l'autre fenêtre change `config.json`) et rendre des [`ActionParametres`] ; l'application
//!   les applique tout de suite et la session les écrit par le fil d'écriture
//!   (`Demande::Reglage`, `Demande::RenommerDossierRapide`).

use egui::{Align2, ComboBox, Frame, Id, Key, RichText, Vec2};
use note36_core::magasin::Magasin;

use super::ecrivain::{Demande, Reglage};
use super::session::LockDossier;
use crate::mode::Mode;
use crate::theme::{Categorie, Prereglage, Theme};

/// Longueur maximale du nom du dossier rapide, en caractères.
pub const NOM_MAX: usize = 200;
/// Durées de conservation proposées pour la corbeille, en jours.
pub const DUREES_CORBEILLE: [u32; 3] = [7, 30, 90];
/// Délais de reverrouillage proposés, en minutes (0 = jamais).
pub const DELAIS_REVERROUILLAGE: [u32; 4] = [5, 15, 60, 0];

/// Ce que l'écran montre.
#[derive(Clone, Debug, PartialEq)]
pub struct ValeursParametres {
    pub nom_dossier: String,
    pub prereglage_complete: Prereglage,
    pub prereglage_rapide: Prereglage,
    pub retour_ligne: bool,
    pub corbeille_jours: u32,
    pub reverrouillage_minutes: u32,
    /// Protection du dossier des notes rapides (FR-066).
    pub protection: ProtectionDossier,
}

/// Protection du dossier des notes rapides.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ProtectionDossier {
    #[default]
    Aucune,
    /// Son propre mot de passe, coffre ouvert ou fermé.
    Propre { ouvert: bool },
    /// Protégé par un dossier parent : rien à faire d'ici.
    Heritee,
}

/// Ce que l'utilisateur a changé.
#[derive(Clone, Debug, PartialEq)]
pub enum ActionParametres {
    /// Nouveau nom du dossier rapide, déjà vérifié ([`verifier_nom`]).
    RenommerDossier(String),
    Theme(Mode, Prereglage),
    RetourLigne(bool),
    CorbeilleJours(u32),
    ReverrouillageMinutes(u32),
    Couleurs,
    Nouveautes,
    /// Poser, changer ou retirer le mot de passe du dossier rapide (FR-066).
    Coffre(super::coffre::Genre),
}

/// Nom du dossier rapide accepté (blancs de bord retirés), ou la raison du refus. Comme
/// `operations::nettoyer_titre` (et Android), la longueur se compte en unités UTF-16 et les
/// blancs sont ceux de Kotlin : un émoji compte pour deux (FR-093).
pub fn verifier_nom(nom: &str) -> Result<String, &'static str> {
    let nom = nom.trim_matches(note36_core::operations::blanc_kotlin);
    if nom.is_empty() {
        Err("Le nom ne peut pas être vide.")
    } else if nom.encode_utf16().count() > NOM_MAX {
        Err("Le nom fait 200 caractères au plus.")
    } else {
        Ok(nom.to_owned())
    }
}

/// « 5 minutes », « 1 heure », « Jamais ».
pub fn libelle_reverrouillage(minutes: u32) -> String {
    match minutes {
        0 => "Jamais".to_owned(),
        60 => "1 heure".to_owned(),
        m => format!("{m} minutes"),
    }
}

/// État de la fenêtre.
#[derive(Debug, Default)]
pub struct EcranParametres {
    ouvert: bool,
    /// Nom en cours de saisie (`None` : pas modifié, le nom actuel est montré).
    nom: Option<String>,
    /// Refus du nom, ou échec d'une écriture.
    pub erreur: Option<String>,
}

impl EcranParametres {
    pub fn ouvrir(&mut self) {
        *self = Self {
            ouvert: true,
            ..Self::default()
        };
    }

    pub fn est_ouvert(&self) -> bool {
        self.ouvert
    }

    /// Dessine la fenêtre ; rend les changements.
    pub fn afficher(
        &mut self,
        ctx: &egui::Context,
        theme: &Theme,
        valeurs: &ValeursParametres,
    ) -> Vec<ActionParametres> {
        let mut actions = Vec::new();
        if !self.ouvert {
            return actions;
        }
        let mut ouverte = !ctx.input(|i| i.key_pressed(Key::Escape));
        egui::Window::new("Paramètres")
            .id(Id::new("parametres"))
            .open(&mut ouverte)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .default_width(420.0)
            .frame(
                Frame::window(&ctx.style())
                    .fill(theme.fond_panneau)
                    .stroke(egui::Stroke::new(1.0_f32, theme.bordure)),
            )
            .show(ctx, |ui| {
                ui.set_width(420.0);
                let titre = |ui: &mut egui::Ui, texte: &str| {
                    ui.add_space(6.0);
                    ui.label(RichText::new(texte).strong().color(theme.texte));
                };
                titre(ui, "Dossier des notes rapides");
                ui.horizontal(|ui| {
                    let nom = self.nom.get_or_insert_with(|| valeurs.nom_dossier.clone());
                    let champ = ui.add(
                        egui::TextEdit::singleline(nom)
                            .desired_width(260.0)
                            .char_limit(NOM_MAX + 50),
                    );
                    let entree = champ.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                    let change = nom.trim() != valeurs.nom_dossier;
                    if (ui.add_enabled(change, egui::Button::new("Renommer")).clicked() || (entree && change))
                        && let Some(nom) = self.nom.clone()
                    {
                        match verifier_nom(&nom) {
                            Ok(nom) => {
                                self.erreur = None;
                                self.nom = None;
                                actions.push(ActionParametres::RenommerDossier(nom));
                            }
                            Err(raison) => self.erreur = Some(raison.to_owned()),
                        }
                    }
                });
                if let Some(e) = &self.erreur {
                    ui.label(RichText::new(e).color(theme.erreur));
                }

                titre(ui, "Thème");
                for (mode, actuel) in [
                    (Mode::Complete, valeurs.prereglage_complete),
                    (Mode::Rapide, valeurs.prereglage_rapide),
                ] {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(mode.nom()).color(theme.texte_secondaire));
                        // Les thèmes rangés par catégorie (FR-134) ; la teinte se règle dans
                        // l'écran « Thème et couleurs ».
                        ComboBox::from_id_salt(("parametres-theme", mode.nom()))
                            .selected_text(actuel.nom())
                            .height(420.0)
                            .show_ui(ui, |ui| {
                                for categorie in Categorie::TOUTES {
                                    ui.label(
                                        RichText::new(categorie.nom()).small().color(theme.texte_attenue),
                                    );
                                    for p in categorie.themes() {
                                        if ui.selectable_label(p == actuel, p.nom()).clicked() && p != actuel
                                        {
                                            actions.push(ActionParametres::Theme(mode, p));
                                        }
                                    }
                                }
                            });
                    });
                }
                if ui.link("Thème et couleurs…").clicked() {
                    actions.push(ActionParametres::Couleurs);
                }

                titre(ui, "Édition");
                let mut retour = valeurs.retour_ligne;
                if ui
                    .checkbox(&mut retour, "Retour à la ligne automatique")
                    .changed()
                {
                    actions.push(ActionParametres::RetourLigne(retour));
                }

                titre(ui, "Corbeille");
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Conserver").color(theme.texte_secondaire));
                    for jours in DUREES_CORBEILLE {
                        if ui
                            .selectable_label(valeurs.corbeille_jours == jours, format!("{jours} jours"))
                            .clicked()
                            && valeurs.corbeille_jours != jours
                        {
                            actions.push(ActionParametres::CorbeilleJours(jours));
                        }
                    }
                });

                titre(ui, "Notes protégées");
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Reverrouiller après").color(theme.texte_secondaire));
                    for minutes in DELAIS_REVERROUILLAGE {
                        if ui
                            .selectable_label(
                                valeurs.reverrouillage_minutes == minutes,
                                libelle_reverrouillage(minutes),
                            )
                            .clicked()
                            && valeurs.reverrouillage_minutes != minutes
                        {
                            actions.push(ActionParametres::ReverrouillageMinutes(minutes));
                        }
                    }
                });
                ui.horizontal(|ui| {
                    use super::coffre::Genre;
                    match valeurs.protection {
                        ProtectionDossier::Aucune => {
                            ui.label(
                                RichText::new("Dossier sans mot de passe").color(theme.texte_secondaire),
                            );
                            if ui.button("Protéger par mot de passe…").clicked() {
                                actions.push(ActionParametres::Coffre(Genre::Proteger));
                            }
                        }
                        ProtectionDossier::Propre { ouvert } => {
                            let etat = if ouvert {
                                "🔓 Dossier protégé, ouvert"
                            } else {
                                "🔒 Dossier protégé"
                            };
                            ui.label(RichText::new(etat).color(theme.texte_secondaire));
                            if ui.button("Changer le mot de passe…").clicked() {
                                actions.push(ActionParametres::Coffre(Genre::Changer));
                            }
                            if ui.button("Retirer la protection…").clicked() {
                                actions.push(ActionParametres::Coffre(Genre::Retirer));
                            }
                        }
                        ProtectionDossier::Heritee => {
                            ui.label(
                                RichText::new("🔒 Dossier rangé dans un dossier protégé")
                                    .color(theme.texte_secondaire),
                            );
                        }
                    }
                });

                ui.add_space(10.0);
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.link("Nouveautés").clicked() {
                        actions.push(ActionParametres::Nouveautes);
                    }
                    ui.label(
                        RichText::new(crate::portable::libelle_version(crate::portable::ACTIF))
                            .color(theme.texte_attenue),
                    );
                });
            });
        if !ouverte {
            *self = Self::default();
        }
        actions
    }
}

impl super::session::SessionRapide {
    /// Valeurs de la session montrées par l'écran (thèmes : complétés par l'application).
    pub fn valeurs_parametres(
        &self,
        prereglage_complete: Prereglage,
        prereglage_rapide: Prereglage,
    ) -> ValeursParametres {
        ValeursParametres {
            nom_dossier: self.nom_dossier.clone(),
            prereglage_complete,
            prereglage_rapide,
            retour_ligne: self.retour_ligne,
            corbeille_jours: self.corbeille_jours,
            reverrouillage_minutes: self.reverrouillage_minutes,
            protection: match self.lock_dossier {
                LockDossier::Aucun => ProtectionDossier::Aucune,
                LockDossier::Propre => ProtectionDossier::Propre {
                    ouvert: self.trousseau.est_ouvert(&self.dossier),
                },
                LockDossier::Herite => ProtectionDossier::Heritee,
            },
        }
    }

    /// Applique et écrit un réglage de `config.json` (par le fil d'écriture).
    pub fn regler(&mut self, reglage: Reglage) {
        match &reglage {
            Reglage::RetourLigne(b) => self.retour_ligne = *b,
            Reglage::CorbeilleJours(n) => self.corbeille_jours = *n,
            Reglage::ReverrouillageMinutes(n) => self.reverrouillage_minutes = *n,
            Reglage::Themes(_) => {}
        }
        self.reglages_en_vol += 1;
        self.ecrivain.envoyer(Demande::Reglage(reglage));
    }

    /// Un réglage part ou attend sa réponse : une relecture de `config.json` serait périmée.
    pub fn reglages_en_attente(&self) -> bool {
        self.reglages_en_vol > 0
    }

    /// Renomme le dossier rapide (nom déjà vérifié) par le fil d'écriture.
    pub fn renommer_dossier_rapide(&mut self, nom: String) {
        self.ecrivain.envoyer(Demande::RenommerDossierRapide { nom });
    }

    /// Retour à la ligne changé ailleurs (menu Affichage, FR-108) : mémorisé dans `config.json`.
    pub fn suivre_retour_ligne(&mut self, actif: bool) {
        if actif != self.retour_ligne {
            self.regler(Reglage::RetourLigne(actif));
        }
    }

    /// `config.json` changé (l'autre fenêtre) : les réglages de la session sont relus.
    pub fn relire_reglages(&mut self, config: &note36_core::donnees_pc::Config) {
        self.retour_ligne = config.retour_ligne;
        self.corbeille_jours = config.corbeille_jours;
        self.reverrouillage_minutes = config.reverrouillage_minutes;
    }

    /// Réponse du fil : dossier renommé (relu) ou refus montré dans l'écran.
    pub(super) fn noter_renommage(&mut self, magasin: &Magasin, issue: Result<(), String>) {
        match issue {
            Ok(()) => self.rafraichir(magasin),
            Err(raison) => self.parametres.erreur = Some(format!("Renommage impossible : {raison}")),
        }
    }

    /// Réponse du fil : réglage écrit ou non.
    pub(super) fn noter_reglage(&mut self, issue: Result<(), String>) {
        self.reglages_en_vol = self.reglages_en_vol.saturating_sub(1);
        if let Err(raison) = issue {
            self.parametres.erreur = Some(format!("Réglage non enregistré : {raison}"));
        }
    }
}
