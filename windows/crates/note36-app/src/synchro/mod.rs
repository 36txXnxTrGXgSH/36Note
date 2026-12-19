//! Écran de synchronisation et de conflits (FR-084) : compteurs, une carte par conflit, les
//! quatre choix, « Déverrouiller et comparer », « Plus tard », « Appliquer la synchronisation »
//! et le résumé. L'analyse et l'application tournent sur un fil ([`execution`]).
//!
//! Aucun contenu protégé n'est affiché sans déverrouillage ([`modele`]). « Plus tard » n'écrit
//! rien. La case « Copier sans demander ce qui n'a changé que d'un côté » est mémorisée
//! (`sync/reglages.json`) : cochée, une synchronisation sans conflit ni suppression massive
//! s'applique sans passer par la revue.

pub mod execution;
pub mod fond;
pub mod indicateur;
pub mod modele;
pub mod sources;
#[cfg(test)]
mod tests;

use egui::{Align2, Color32, Frame, RichText, ScrollArea, Stroke, Vec2};
use zeroize::Zeroizing;

use note36_core::dates::DateLocale;
use note36_core::magasin::maintenant_ms;
use note36_sync::registre;

use crate::theme::Theme;
use execution::{Analysee, Connexion, Contexte, Travail};
use modele::{Carte, ChoixCarte, Colonne, Modele, Resume};

/// Où en est l'écran.
enum Phase {
    Fermee,
    Analyse(Travail<Analysee>),
    Revue {
        analysee: Box<Analysee>,
        modele: Box<Modele>,
    },
    Application(Travail<Resume>),
    Resume(Resume),
    Erreur(String),
}

/// Déverrouillage en cours de saisie sur une carte.
#[derive(Default)]
struct Deverrouillage {
    carte: Option<String>,
    mot_de_passe: Zeroizing<String>,
    erreur: Option<String>,
}

/// Images pendant lesquelles la fenêtre qui s'ouvre demande à passer devant (revue de FR-128).
const PREMIER_PLAN: u8 = 3;

/// La fenêtre de synchronisation.
pub struct EcranSynchro {
    phase: Phase,
    contexte: Option<Contexte>,
    connexion: Option<Connexion>,
    nom_distant: String,
    /// L'autre côté est un téléphone (« Garder le téléphone »), sinon un dossier partagé.
    telephone: bool,
    copier_sans_demander: bool,
    deverrouillage: Deverrouillage,
    terminee: bool,
    /// Images restantes pendant lesquelles la fenêtre demande à passer devant les autres
    /// fenêtres, à son ouverture seulement (revue de FR-128).
    premier_plan: u8,
}

impl Default for EcranSynchro {
    fn default() -> Self {
        EcranSynchro {
            phase: Phase::Fermee,
            contexte: None,
            connexion: None,
            nom_distant: String::new(),
            telephone: true,
            copier_sans_demander: false,
            deverrouillage: Deverrouillage::default(),
            terminee: false,
            premier_plan: 0,
        }
    }
}

impl EcranSynchro {
    pub fn ouverte(&self) -> bool {
        !matches!(self.phase, Phase::Fermee)
    }

    /// Ouvre l'écran et lance l'analyse avec cette connexion déjà ouverte (tests).
    #[cfg(test)]
    pub fn ouvrir(
        &mut self,
        contexte: Contexte,
        connexion: Connexion,
        nom_distant: &str,
        ctx: &egui::Context,
    ) {
        self.copier_sans_demander = registre::lire_reglages(&contexte.magasin)
            .map(|r| r.copier_sans_demander)
            .unwrap_or(false);
        self.nom_distant = nom_distant.to_owned();
        self.telephone = true;
        self.deverrouillage = Deverrouillage::default();
        self.contexte = Some(contexte);
        self.connexion = Some(connexion);
        self.premier_plan = PREMIER_PLAN;
        self.lancer_analyse(ctx);
    }

    /// Ouvre l'écran pour une source déclarée : la connexion s'ouvre sur le fil de l'analyse.
    /// `nom_distant` : nom de la source ; `telephone` : c'est un téléphone (sinon un dossier).
    pub fn ouvrir_source(
        &mut self,
        contexte: Contexte,
        ouvrir: impl FnOnce() -> Result<Connexion, String> + Send + 'static,
        nom_distant: &str,
        telephone: bool,
        ctx: &egui::Context,
    ) {
        self.copier_sans_demander = registre::lire_reglages(&contexte.magasin)
            .map(|r| r.copier_sans_demander)
            .unwrap_or(false);
        self.nom_distant = nom_distant.to_owned();
        self.telephone = telephone;
        self.deverrouillage = Deverrouillage::default();
        self.connexion = None;
        self.contexte = Some(contexte.clone());
        self.premier_plan = PREMIER_PLAN;
        let reveil = reveil(ctx);
        self.phase = Phase::Analyse(Travail::ouvrir_puis(
            ouvrir,
            move |distant| execution::analyser(&contexte.magasin, &contexte.source, distant),
            reveil,
        ));
    }

    fn lancer_analyse(&mut self, ctx: &egui::Context) {
        let (Some(contexte), Some(connexion)) = (self.contexte.clone(), self.connexion.take()) else {
            return;
        };
        let reveil = reveil(ctx);
        self.phase = Phase::Analyse(Travail::lancer(
            connexion,
            move |distant| execution::analyser(&contexte.magasin, &contexte.source, distant),
            reveil,
        ));
    }

    /// Source de l'écran (la dernière ouverte).
    pub fn source(&self) -> Option<String> {
        self.contexte.as_ref().map(|c| c.source.clone())
    }

    /// Une synchronisation s'est terminée depuis le dernier appel (pour rafraîchir les sources).
    pub fn vient_de_finir(&mut self) -> bool {
        std::mem::take(&mut self.terminee)
    }

    /// Mémorise l'instant de cette synchronisation réussie pour la source.
    fn noter_derniere_synchro(&self) {
        if let Some(contexte) = &self.contexte {
            let source = contexte.source.clone();
            let maintenant = maintenant_ms();
            if let Err(erreur) = registre::modifier_reglages(&contexte.magasin, |r| {
                r.dernieres.insert(source, maintenant);
            }) {
                eprintln!("36note : date de synchronisation non enregistrée : {erreur}");
            }
        }
    }

    fn lancer_application(&mut self, analysee: &Analysee, modele: &Modele, ctx: &egui::Context) {
        let (Some(contexte), Some(connexion)) = (self.contexte.clone(), self.connexion.take()) else {
            return;
        };
        let analyse = analysee.analyse.clone();
        let choix = modele.choix_moteur();
        let confirmees = modele.suppressions_confirmees;
        let reveil = reveil(ctx);
        self.phase = Phase::Application(Travail::lancer(
            connexion,
            move |distant| {
                execution::appliquer(
                    &contexte.magasin,
                    &contexte.trousseau,
                    &analyse,
                    &choix,
                    confirmees,
                    distant,
                )
            },
            reveil,
        ));
    }

    /// Relève les travaux finis : analyse → revue (ou application directe), application → résumé.
    fn relever(&mut self, ctx: &egui::Context) {
        match &self.phase {
            Phase::Analyse(travail) => {
                let Some((connexion, resultat)) = travail.resultat() else {
                    return;
                };
                self.connexion = connexion;
                match resultat {
                    Err(erreur) => self.phase = Phase::Erreur(erreur),
                    Ok(analysee) => {
                        let Some(contexte) = &self.contexte else { return };
                        let modele = Modele::construire(
                            &analysee.analyse,
                            &analysee.local,
                            &analysee.accords,
                            &analysee.bases,
                            &contexte.trousseau,
                            &self.nom_distant,
                            analysee.analyse_le,
                        );
                        // Autre téléphone que celui du registre (D-037) : toujours la revue, qui
                        // le signale, même avec « Copier sans demander ».
                        let direct = self.copier_sans_demander
                            && modele.cartes.is_empty()
                            && modele.suppressions_massives.is_none()
                            && !modele.appareil_change;
                        if direct {
                            self.lancer_application(&analysee, &modele, ctx);
                        } else {
                            self.phase = Phase::Revue {
                                analysee: Box::new(analysee),
                                modele: Box::new(modele),
                            };
                        }
                    }
                }
            }
            Phase::Application(travail) => {
                let Some((connexion, resultat)) = travail.resultat() else {
                    return;
                };
                self.connexion = connexion;
                self.phase = match resultat {
                    Ok(resume) => {
                        self.noter_derniere_synchro();
                        self.terminee = true;
                        Phase::Resume(resume)
                    }
                    Err(erreur) => Phase::Erreur(erreur),
                };
            }
            _ => {}
        }
    }

    /// Ferme sans rien écrire.
    pub fn fermer(&mut self) {
        self.phase = Phase::Fermee;
        self.connexion = None;
        // Le contexte tient le trousseau de l'écran (clés des coffres ouverts) : oublié (D-037).
        self.contexte = None;
        self.deverrouillage = Deverrouillage::default();
    }

    /// Mémorise la case « Copier sans demander ».
    fn memoriser_copier(&self) {
        if let Some(contexte) = &self.contexte {
            let valeur = self.copier_sans_demander;
            if let Err(erreur) =
                registre::modifier_reglages(&contexte.magasin, |r| r.copier_sans_demander = valeur)
            {
                eprintln!("36note : réglage de synchronisation non enregistré : {erreur}");
            }
        }
    }

    /// Ouvre le coffre d'une carte avec le mot de passe saisi, puis la recompose.
    fn deverrouiller(&mut self) {
        let Some(contexte) = self.contexte.clone() else {
            return;
        };
        let Phase::Revue { analysee, modele } = &mut self.phase else {
            return;
        };
        let Some(id) = self.deverrouillage.carte.clone() else {
            return;
        };
        let Some(carte) = modele.cartes.iter().find(|c| c.id == id).cloned() else {
            return;
        };
        let porteur = carte
            .porteur
            .as_deref()
            .and_then(|p| analysee.local.iter().find(|i| i.id == p));
        let Some(porteur) = porteur else {
            self.deverrouillage.erreur = Some("Dossier protégé introuvable sur ce PC".into());
            return;
        };
        let mot_de_passe = std::mem::take(&mut self.deverrouillage.mot_de_passe);
        match contexte.trousseau.deverrouiller(porteur, mot_de_passe) {
            Err(_) => self.deverrouillage.erreur = Some("Mot de passe incorrect".into()),
            Ok(()) => {
                let pc = analysee.local.iter().find(|i| i.id == id);
                let distant = analysee.analyse.distants.get(&id);
                let nouvelle = modele::carte(
                    &id,
                    carte.conflit,
                    pc,
                    distant,
                    carte.dernier_accord,
                    analysee.bases.get(&id),
                    &contexte.trousseau,
                );
                modele.remplacer_carte(nouvelle);
                self.deverrouillage = Deverrouillage::default();
            }
        }
    }

    /// À l'ouverture, la fenêtre passe devant les autres fenêtres (FR-128) : egui range celles
    /// qui veulent être dessus dans la même image selon leur ordre mémorisé, si bien qu'ouverte
    /// par un appui sur la fenêtre des sources, elle restait dessous. La demande est répétée aux
    /// images suivantes tant qu'elle n'est pas dessus (au plus [`PREMIER_PLAN`] images), puis
    /// cesse : ce qui s'ouvre ensuite (déverrouillage, boîte modale, menu) passe devant elle.
    fn passer_devant(&mut self, ctx: &egui::Context) {
        if self.premier_plan == 0 {
            return;
        }
        let couche = egui::LayerId::new(egui::Order::Middle, egui::Id::new("synchronisation"));
        if ctx.memory(|m| m.areas().top_layer_id(egui::Order::Middle)) == Some(couche) {
            self.premier_plan = 0;
            return;
        }
        self.premier_plan -= 1;
        ctx.move_to_top(couche);
        ctx.request_repaint();
    }

    /// Dessine la fenêtre si elle est ouverte.
    pub fn afficher(&mut self, ctx: &egui::Context, theme: &Theme) {
        if !self.ouverte() {
            return;
        }
        self.relever(ctx);
        let mut ouverte = true;
        let mut action = ActionEcran::Rien;
        let nom_distant = self.nom_distant.clone();
        let telephone = self.telephone;
        // Ordre normal des fenêtres (revue de FR-128) : en `Order::Foreground`, elle masquait ce
        // qui s'ouvre après elle (déverrouillage d'un coffre, centré comme elle). Le passage
        // devant les sources est demandé à l'ouverture seulement, ci-dessous.
        egui::Window::new("Synchronisation")
            .id(egui::Id::new("synchronisation"))
            .open(&mut ouverte)
            .collapsible(false)
            .resizable(true)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .default_width(760.0)
            .frame(
                Frame::window(&ctx.style())
                    .fill(theme.fond_panneau)
                    .stroke(Stroke::new(1.0_f32, theme.bordure)),
            )
            .show(ctx, |ui| match &mut self.phase {
                Phase::Fermee => {}
                Phase::Analyse(_) => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(format!("Analyse de {}…", nom_distant.to_lowercase()));
                    });
                }
                Phase::Application(_) => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label("Application de la synchronisation…");
                    });
                }
                Phase::Erreur(erreur) => {
                    ui.label(RichText::new(erreur.as_str()).color(theme.erreur));
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if self.connexion.is_some() && ui.button("Réessayer").clicked() {
                            action = ActionEcran::Reanalyser;
                        }
                        if ui.button("Fermer").clicked() {
                            action = ActionEcran::Fermer;
                        }
                    });
                }
                Phase::Resume(resume) => {
                    ui.label(
                        RichText::new("Synchronisation terminée")
                            .strong()
                            .color(theme.succes),
                    );
                    ui.add_space(6.0);
                    for ligne in resume.lignes(&nom_distant) {
                        ui.label(RichText::new(ligne).color(theme.texte));
                    }
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if resume.a_relancer() && ui.button("Relancer l’analyse").clicked() {
                            action = ActionEcran::Reanalyser;
                        }
                        if ui.button("Fermer").clicked() {
                            action = ActionEcran::Fermer;
                        }
                    });
                }
                Phase::Revue { modele, .. } => {
                    action = revue(
                        ui,
                        modele,
                        telephone,
                        &mut self.copier_sans_demander,
                        &mut self.deverrouillage,
                        theme,
                    );
                }
            });
        self.passer_devant(ctx);
        if !ouverte {
            action = ActionEcran::Fermer;
        }
        match action {
            ActionEcran::Rien => {}
            ActionEcran::Fermer => self.fermer(),
            ActionEcran::Reanalyser => self.lancer_analyse(ctx),
            ActionEcran::CopierChange => self.memoriser_copier(),
            ActionEcran::Deverrouiller => self.deverrouiller(),
            ActionEcran::Appliquer => {
                if let Phase::Revue { analysee, modele } = std::mem::replace(&mut self.phase, Phase::Fermee) {
                    if modele.peut_appliquer() {
                        self.lancer_application(&analysee, &modele, ctx);
                    } else {
                        self.phase = Phase::Revue { analysee, modele };
                    }
                }
            }
        }
    }
}

/// Ce que l'utilisateur a demandé à cette image.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ActionEcran {
    Rien,
    Fermer,
    Reanalyser,
    Appliquer,
    CopierChange,
    Deverrouiller,
}

fn reveil(ctx: &egui::Context) -> impl Fn() + Send + 'static {
    let ctx = ctx.clone();
    move || ctx.request_repaint()
}

/// « analysé à l'instant », « analysé il y a 3 min ».
pub fn depuis_l_analyse(analyse_le: i64, maintenant: i64) -> String {
    let minutes = (maintenant - analyse_le).max(0) / 60_000;
    if minutes == 0 {
        "analysé à l’instant".into()
    } else {
        format!("analysé il y a {minutes} min")
    }
}

/// Date et heure locales : « 17/12/2026 09:40 ».
pub fn date_courte(ms: i64) -> String {
    DateLocale::depuis_epoch_ms(ms, crate::fuseau::du_poste()).jour_et_heure()
}

fn revue(
    ui: &mut egui::Ui,
    modele: &mut Modele,
    telephone: bool,
    copier: &mut bool,
    deverrouillage: &mut Deverrouillage,
    theme: &Theme,
) -> ActionEcran {
    let mut action = ActionEcran::Rien;
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(modele.en_tete())
                .strong()
                .size(16.0)
                .color(theme.texte),
        );
        ui.label(
            RichText::new(depuis_l_analyse(modele.analyse_le, maintenant_ms())).color(theme.texte_attenue),
        );
    });
    ui.add_space(8.0);
    let c = modele.compteurs;
    ui.horizontal(|ui| {
        compteur(ui, c.vers_pc, "copiées vers le PC", theme);
        compteur(
            ui,
            c.vers_source,
            &format!("copiées vers {}", modele.nom_distant.to_lowercase()),
            theme,
        );
        compteur(ui, c.supprimees, "supprimées", theme);
        compteur(ui, c.conflits, "conflits à résoudre", theme);
    });
    ui.add_space(8.0);
    if modele.appareil_change {
        Frame::group(ui.style())
            .stroke(Stroke::new(1.0_f32, theme.avertissement))
            .show(ui, |ui| {
                ui.label(
                    RichText::new(
                        "Ce n’est plus le même téléphone (réinstallation ou autre appareil) : la dernière \
                         synchronisation ne compte pas, rien n’est supprimé, seules des copies sont proposées.",
                    )
                    .color(theme.avertissement),
                );
            });
        ui.add_space(8.0);
    }
    if let Some(massives) = &modele.suppressions_massives {
        Frame::group(ui.style())
            .stroke(Stroke::new(1.0_f32, theme.avertissement))
            .show(ui, |ui| {
                let total = massives.locales.len() + massives.distantes.len();
                ui.label(
                    RichText::new(format!(
                        "{total} suppressions prévues : confirmez la liste avant d’appliquer"
                    ))
                    .color(theme.avertissement),
                );
                for id in massives.locales.iter() {
                    ui.label(format!("• sur ce PC : {id}"));
                }
                for id in massives.distantes.iter() {
                    ui.label(format!("• sur {} : {id}", modele.nom_distant.to_lowercase()));
                }
                ui.checkbox(&mut modele.suppressions_confirmees, "Confirmer ces suppressions");
            });
        ui.add_space(8.0);
    }
    ScrollArea::vertical().max_height(460.0).show(ui, |ui| {
        let cartes = modele.cartes.clone();
        for carte in &cartes {
            if let Some(a) = carte_ui(ui, modele, telephone, carte, deverrouillage, theme) {
                action = a;
            }
            ui.add_space(8.0);
        }
    });
    ui.add_space(8.0);
    if ui
        .checkbox(copier, "Copier sans demander ce qui n’a changé que d’un côté")
        .changed()
    {
        action = ActionEcran::CopierChange;
    }
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        if ui.button("Plus tard").clicked() {
            action = ActionEcran::Fermer;
        }
        if ui
            .add_enabled(
                modele.peut_appliquer(),
                egui::Button::new("Appliquer la synchronisation"),
            )
            .clicked()
        {
            action = ActionEcran::Appliquer;
        }
    });
    action
}

fn compteur(ui: &mut egui::Ui, n: usize, libelle: &str, theme: &Theme) {
    Frame::group(ui.style())
        .stroke(Stroke::new(1.0_f32, theme.bordure))
        .show(ui, |ui| {
            ui.set_min_width(150.0);
            ui.vertical(|ui| {
                ui.label(
                    RichText::new(n.to_string())
                        .size(22.0)
                        .strong()
                        .color(theme.accent),
                );
                ui.label(RichText::new(libelle).color(theme.texte_secondaire));
            });
        });
}

fn carte_ui(
    ui: &mut egui::Ui,
    modele: &mut Modele,
    telephone: bool,
    carte: &Carte,
    deverrouillage: &mut Deverrouillage,
    theme: &Theme,
) -> Option<ActionEcran> {
    let mut action = None;
    Frame::group(ui.style())
        .stroke(Stroke::new(1.0_f32, theme.bordure))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let titre = if carte.protegee {
                    format!("🔒 {}", carte.titre)
                } else {
                    carte.titre.clone()
                };
                ui.label(RichText::new(titre).strong().color(theme.texte));
                ui.label(
                    RichText::new(carte.pastille(&modele.nom_distant))
                        .background_color(theme.selection)
                        .color(theme.texte),
                );
            });
            if let Some(accord) = carte.dernier_accord {
                ui.label(
                    RichText::new(format!("Dernier accord : {}", date_courte(accord)))
                        .color(theme.texte_attenue),
                );
            }
            ui.columns(2, |colonnes| {
                colonne_ui(&mut colonnes[0], &modele.nom_distant, &carte.distant, theme);
                colonne_ui(&mut colonnes[1], "Ce PC", &carte.pc, theme);
            });
            if carte.verrouillee {
                if deverrouillage.carte.as_deref() == Some(carte.id.as_str()) {
                    ui.horizontal(|ui| {
                        ui.label("Mot de passe du dossier protégé :");
                        let champ = ui.add(
                            egui::TextEdit::singleline(&mut *deverrouillage.mot_de_passe).password(true),
                        );
                        let entree = champ.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                        if ui.button("Comparer").clicked() || entree {
                            action = Some(ActionEcran::Deverrouiller);
                        }
                    });
                    if let Some(erreur) = &deverrouillage.erreur {
                        ui.label(RichText::new(erreur.as_str()).color(theme.erreur));
                    }
                } else if ui.button("Déverrouiller et comparer").clicked() {
                    *deverrouillage = Deverrouillage {
                        carte: Some(carte.id.clone()),
                        ..Deverrouillage::default()
                    };
                }
            } else if let Some(apercu) = carte.apercu_fusion()
                && carte.fusion_possible()
            {
                ui.label(RichText::new(format!("Fusion proposée : {apercu}")).color(theme.texte_secondaire));
            } else if !carte.points_bloquants().is_empty() {
                ui.label(
                    RichText::new(format!(
                        "Fusion impossible : {} point(s) à trancher (modifiés différemment des deux côtés)",
                        carte.points_bloquants().len()
                    ))
                    .color(theme.avertissement),
                );
            }
            ui.horizontal(|ui| {
                let courant = modele.choix.get(&carte.id).copied();
                let permis = carte.choix_permis();
                let boutons = [
                    (ChoixCarte::Fusionner, "Fusionner".to_owned()),
                    (
                        ChoixCarte::GarderDistant,
                        format!("Garder {}", libelle_distant(telephone)),
                    ),
                    (ChoixCarte::GarderPc, "Garder le PC".to_owned()),
                    (ChoixCarte::GarderLesDeux, "Garder les deux".to_owned()),
                ];
                for (choix, texte) in boutons {
                    if choix == ChoixCarte::Fusionner && carte.verrouillee {
                        continue;
                    }
                    let reponse = ui.add_enabled(
                        permis.contains(&choix),
                        egui::Button::new(texte).selected(courant == Some(choix)),
                    );
                    if reponse.clicked() {
                        modele.choisir(&carte.id, choix);
                    }
                }
            });
        });
    action
}

/// « le téléphone » (quel que soit le nom donné à la source), ou « le dossier » pour un dossier
/// partagé.
pub fn libelle_distant(telephone: bool) -> String {
    if telephone {
        "le téléphone".into()
    } else {
        "le dossier".into()
    }
}

fn colonne_ui(ui: &mut egui::Ui, nom: &str, colonne: &Colonne, theme: &Theme) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(nom).strong().color(theme.texte));
        if let Some(date) = colonne.modifiee_le {
            ui.label(RichText::new(date_courte(date)).color(theme.texte_attenue));
        }
        if colonne.plus_recente {
            ui.label(RichText::new("plus récent").color(theme.accent));
        }
    });
    if !colonne.presente {
        ui.label(RichText::new("Supprimée").italics().color(theme.texte_attenue));
        return;
    }
    match &colonne.lignes {
        None => {
            ui.label(
                RichText::new("Contenu protégé")
                    .italics()
                    .color(theme.texte_attenue),
            );
        }
        Some(lignes) => {
            for ligne in lignes.iter().take(12) {
                let mut texte =
                    RichText::new(if ligne.texte.is_empty() { " " } else { &ligne.texte }).color(theme.texte);
                if ligne.differente {
                    texte = texte.background_color(surlignage(theme));
                }
                ui.label(texte);
            }
            if lignes.len() > 12 {
                ui.label(
                    RichText::new(format!("… {} ligne(s) de plus", lignes.len() - 12))
                        .color(theme.texte_attenue),
                );
            }
        }
    }
}

fn surlignage(theme: &Theme) -> Color32 {
    theme.avertissement.gamma_multiply(0.35)
}
