//! Écran de synchronisation et de conflits (FR-084) : compteurs, une carte par conflit, les
//! quatre choix, « Déverrouiller et comparer », « Plus tard », « Appliquer la synchronisation »
//! et le résumé. L'analyse et l'application tournent sur un fil ([`execution`]).
//!
//! Aucun contenu protégé n'est affiché sans déverrouillage ([`modele`]). « Plus tard » n'écrit
//! rien. La case « Copier sans demander ce qui n'a changé que d'un côté » est mémorisée
//! (`sync/reglages.json`) : cochée, une synchronisation sans conflit ni suppression massive
//! s'applique sans passer par la revue.
//!
//! Notes en double (D-066) : créées des deux côtés avec le même nom, elles ont une carte comme les
//! autres conflits, avec les deux versions côte à côte. Une fusion laisse choisir passage par
//! passage. Celles qu'une ancienne synchronisation a déjà copiées de part et d'autre se trient à part
//! ([`Phase::Doubles`]) ; l'analyse repart ensuite et porte le résultat de l'autre côté.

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
use note36_core::traces;
use note36_sync::registre;

use crate::theme::Theme;
use execution::{Analysee, Connexion, Contexte, Travail};
use modele::{Carte, ChoixCarte, Colonne, Libelles, Modele, Resume};
use note36_core::doublons::Paire;

/// Où en est l'écran.
enum Phase {
    Fermee,
    Analyse(Travail<Analysee>),
    Revue {
        analysee: Box<Analysee>,
        modele: Box<Modele>,
    },
    /// Notes déjà en double sur ce PC, à trier avant une nouvelle analyse.
    Doubles {
        paires: Vec<Paire>,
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
    /// Notes déjà en double sur ce PC, vues à la dernière analyse ou application.
    doubles: usize,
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
            doubles: 0,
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

    /// Montre les notes déjà en double sur ce PC.
    fn voir_doubles(&mut self) {
        let Some(contexte) = &self.contexte else { return };
        let lus = execution::doubles(&contexte.magasin)
            .and_then(|paires| Ok((paires, contexte.magasin.lire()?.as_ref().clone())));
        self.phase = match lus {
            Err(erreur) => Phase::Erreur(erreur.to_string()),
            Ok((paires, items)) => Phase::Doubles {
                modele: Box::new(Modele::des_doubles(&items, &paires, &contexte.trousseau)),
                paires,
            },
        };
    }

    /// Applique les choix faits sur les notes en double de ce PC, puis analyse de nouveau : l'autre
    /// côté reçoit le résultat comme n'importe quel changement.
    fn trancher_doubles(&mut self, paires: Vec<Paire>, modele: &Modele, ctx: &egui::Context) {
        let (Some(contexte), Some(connexion)) = (self.contexte.clone(), self.connexion.take()) else {
            return;
        };
        let choix = modele.choix_moteur();
        let reveil = reveil(ctx);
        self.phase = Phase::Analyse(Travail::lancer(
            connexion,
            move |distant| {
                execution::trancher_doubles(&contexte.magasin, &contexte.trousseau, &paires, &choix)?;
                execution::analyser(&contexte.magasin, &contexte.source, distant)
            },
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
                        self.doubles = analysee.doubles;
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
                        self.doubles = resume.doubles;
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
                // D'anciennes versions en clair ont pu attendre cette clé dans la corbeille.
                if let Err(e) = traces::proteger_corbeille(&contexte.magasin, &contexte.trousseau) {
                    eprintln!("36note : corbeille non protégée : {e}");
                }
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
        // Trier demande une connexion : l'analyse repart juste après.
        let doubles = if self.connexion.is_some() { self.doubles } else { 0 };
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
                    if ligne_doubles(ui, doubles, true, theme) {
                        action = ActionEcran::VoirDoubles;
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
                        doubles,
                        &mut self.copier_sans_demander,
                        &mut self.deverrouillage,
                        theme,
                    );
                }
                Phase::Doubles { modele, .. } => action = doubles_ui(ui, modele, theme),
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
            ActionEcran::VoirDoubles => self.voir_doubles(),
            ActionEcran::Appliquer => match std::mem::replace(&mut self.phase, Phase::Fermee) {
                Phase::Revue { analysee, modele } if modele.peut_appliquer() => {
                    self.lancer_application(&analysee, &modele, ctx);
                }
                Phase::Doubles { paires, modele } => self.trancher_doubles(paires, &modele, ctx),
                autre => self.phase = autre,
            },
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
    VoirDoubles,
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
    doubles: usize,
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
    for message in &modele.dossiers_retenus {
        ui.label(RichText::new(message).color(theme.avertissement));
        ui.add_space(8.0);
    }
    let suppressions = modele.lignes_suppressions();
    if !suppressions.is_empty() {
        Frame::group(ui.style())
            .stroke(Stroke::new(1.0_f32, theme.avertissement))
            .show(ui, |ui| {
                let total = suppressions.len();
                ui.label(
                    RichText::new(format!(
                        "{total} suppressions prévues : confirmez la liste avant d’appliquer"
                    ))
                    .color(theme.avertissement),
                );
                for ligne in suppressions {
                    ui.label(ligne);
                }
                ui.checkbox(&mut modele.suppressions_confirmees, "Confirmer ces suppressions");
            });
        ui.add_space(8.0);
    }
    if modele.reunis > 0 {
        ui.label(
            RichText::new(format!(
                "{} dossier(s) ou note(s) identiques des deux côtés\u{a0}: réunis, sans copie en double.",
                modele.reunis
            ))
            .color(theme.texte_secondaire),
        );
        ui.add_space(8.0);
    }
    // Trier les doubles refait l'analyse : les choix déjà faits ici seraient perdus.
    if ligne_doubles(ui, doubles, modele.choix.is_empty(), theme) {
        action = ActionEcran::VoirDoubles;
    }
    let libelles = Libelles::synchro(&modele.nom_distant, telephone);
    if let Some(a) = cartes_ui(ui, modele, &libelles, deverrouillage, theme) {
        action = a;
    }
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

/// « n notes sont déjà en double sur ce PC » et le bouton pour les trier maintenant ; vrai au clic.
fn ligne_doubles(ui: &mut egui::Ui, doubles: usize, maintenant: bool, theme: &Theme) -> bool {
    if doubles == 0 {
        return false;
    }
    ui.add_space(4.0);
    let clic = ui
        .horizontal(|ui| {
            let texte = if doubles == 1 {
                "1 note est déjà en double sur ce PC (même nom, même dossier).".to_owned()
            } else {
                format!("{doubles} notes sont déjà en double sur ce PC (même nom, même dossier).")
            };
            ui.label(RichText::new(texte).color(theme.avertissement));
            if !maintenant {
                ui.label(RichText::new("À trier après cette synchronisation.").color(theme.texte_secondaire));
            }
            maintenant && ui.button("Choisir lesquelles garder").clicked()
        })
        .inner;
    ui.add_space(8.0);
    clic
}

/// Tri des notes déjà en double sur ce PC.
fn doubles_ui(ui: &mut egui::Ui, modele: &mut Modele, theme: &Theme) -> ActionEcran {
    let mut action = ActionEcran::Rien;
    ui.label(
        RichText::new("Notes en double sur ce PC")
            .strong()
            .size(16.0)
            .color(theme.texte),
    );
    ui.label(
        RichText::new(
            "Même nom et même dossier. Une note sans choix reste comme elle est\u{a0}; la synchronisation \
             reprend ensuite.",
        )
        .color(theme.texte_secondaire),
    );
    ui.add_space(8.0);
    // Aucune n'est protégée : rien à déverrouiller.
    cartes_ui(
        ui,
        modele,
        &Libelles::doubles(),
        &mut Deverrouillage::default(),
        theme,
    );
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        if ui.button("Plus tard").clicked() {
            action = ActionEcran::Reanalyser;
        }
        let faits = !modele.choix.is_empty() && modele.choix_valables();
        if ui
            .add_enabled(faits, egui::Button::new("Appliquer ces choix"))
            .clicked()
        {
            action = ActionEcran::Appliquer;
        }
    });
    action
}

const CHOIX: [ChoixCarte; 4] = [
    ChoixCarte::Fusionner,
    ChoixCarte::GarderDistant,
    ChoixCarte::GarderPc,
    ChoixCarte::GarderLesDeux,
];

fn texte_du_choix(choix: ChoixCarte, libelles: &Libelles) -> &str {
    match choix {
        ChoixCarte::Fusionner => "Fusionner",
        ChoixCarte::GarderDistant => &libelles.garder_distant,
        ChoixCarte::GarderPc => &libelles.garder_pc,
        ChoixCarte::GarderLesDeux => "Garder les deux",
    }
}

/// Les cartes, précédées du choix commun à toutes celles qui n'en ont pas encore.
fn cartes_ui(
    ui: &mut egui::Ui,
    modele: &mut Modele,
    libelles: &Libelles,
    deverrouillage: &mut Deverrouillage,
    theme: &Theme,
) -> Option<ActionEcran> {
    let mut action = None;
    if modele.cartes.len() > 1 {
        let restantes = modele.restantes();
        ui.horizontal_wrapped(|ui| {
            let texte = match restantes {
                0 => "Chaque note a son choix.".to_owned(),
                1 => "Pour la dernière sans choix\u{a0}:".to_owned(),
                n => format!("Pour les {n} sans choix\u{a0}:"),
            };
            ui.label(RichText::new(texte).color(theme.texte_secondaire));
            for choix in CHOIX {
                let bouton = egui::Button::new(texte_du_choix(choix, libelles)).small();
                if restantes > 0 && ui.add(bouton).clicked() {
                    modele.choisir_pour_le_reste(choix);
                }
            }
        });
        ui.add_space(8.0);
    }
    let mut choisis: Vec<(String, ChoixCarte)> = Vec::new();
    // Le titre, les compteurs et les boutons restent toujours à l'écran.
    let hauteur = (ui.ctx().screen_rect().height() - AUTOUR_DES_CARTES).max(120.0);
    ScrollArea::vertical().max_height(hauteur).show(ui, |ui| {
        for carte in &mut modele.cartes {
            let courant = modele.choix.get(&carte.id).copied();
            let (choisi, a) = ui
                .push_id(carte.id.clone(), |ui| {
                    carte_ui(ui, carte, courant, libelles, deverrouillage, theme)
                })
                .inner;
            choisis.extend(choisi.map(|choix| (carte.id.clone(), choix)));
            action = a.or(action);
            ui.add_space(8.0);
        }
    });
    for (id, choix) in choisis {
        modele.choisir(&id, choix);
    }
    action
}

/// Une carte ; rend le choix cliqué et l'action demandée.
fn carte_ui(
    ui: &mut egui::Ui,
    carte: &mut Carte,
    courant: Option<ChoixCarte>,
    libelles: &Libelles,
    deverrouillage: &mut Deverrouillage,
    theme: &Theme,
) -> (Option<ChoixCarte>, Option<ActionEcran>) {
    let mut action = None;
    let mut choisi = None;
    Frame::group(ui.style())
        .stroke(Stroke::new(1.0_f32, theme.bordure))
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                let titre = match carte.titre.trim() {
                    "" => "(sans titre)",
                    titre => titre,
                };
                let titre = if carte.protegee {
                    format!("🔒 {titre}")
                } else {
                    titre.to_owned()
                };
                ui.label(RichText::new(titre).strong().color(theme.texte));
                ui.label(
                    RichText::new(carte.pastille(&libelles.distant))
                        .background_color(theme.selection)
                        .color(theme.texte),
                );
                if !carte.dossier.is_empty() {
                    ui.label(RichText::new(format!("dans {}", carte.dossier)).color(theme.texte_attenue));
                }
            });
            if let Some(accord) = carte.dernier_accord {
                ui.label(
                    RichText::new(format!("Dernier accord\u{a0}: {}", date_courte(accord)))
                        .color(theme.texte_attenue),
                );
            }
            let visibles = if carte.deployee {
                usize::MAX
            } else {
                LIGNES_VISIBLES
            };
            ui.columns(2, |colonnes| {
                colonne_ui(
                    &mut colonnes[0],
                    &libelles.distant,
                    &carte.distant,
                    visibles,
                    theme,
                );
                colonne_ui(&mut colonnes[1], &libelles.pc, &carte.pc, visibles, theme);
            });
            let longue = |c: &Colonne| c.lignes.as_ref().is_some_and(|l| l.len() > LIGNES_VISIBLES);
            if longue(&carte.distant) || longue(&carte.pc) {
                let texte = if carte.deployee {
                    "Montrer moins"
                } else {
                    "Tout afficher"
                };
                if ui.small_button(texte).clicked() {
                    carte.deployee = !carte.deployee;
                }
            }
            if carte.a_deverrouiller.is_some() {
                ui.label(
                    RichText::new(
                        "Pour garder la version protégée, déverrouillez-la d’abord\u{a0}: l’autre sera \
                         protégée elle aussi avant d’aller dans la corbeille.",
                    )
                    .color(theme.texte_secondaire),
                );
            }
            if carte.verrouillee {
                if deverrouillage.carte.as_deref() == Some(carte.id.as_str()) {
                    ui.horizontal(|ui| {
                        ui.label("Mot de passe du dossier protégé\u{a0}:");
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
            }
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                let permis = carte.choix_permis();
                for choix in CHOIX {
                    if choix == ChoixCarte::Fusionner && carte.verrouillee {
                        continue;
                    }
                    let bouton =
                        egui::Button::new(texte_du_choix(choix, libelles)).selected(courant == Some(choix));
                    if ui.add_enabled(permis.contains(&choix), bouton).clicked() {
                        choisi = Some(choix);
                    }
                }
            });
            if let Some(choix) = courant {
                ui.label(RichText::new(carte.consequence(choix, libelles)).color(theme.texte_secondaire));
                if choix == ChoixCarte::Fusionner {
                    fusion_ui(ui, carte, libelles, theme);
                }
            }
        });
    (choisi, action)
}

/// Fusion choisie : les passages écrits différemment, puis le résultat.
fn fusion_ui(ui: &mut egui::Ui, carte: &mut Carte, libelles: &Libelles, theme: &Theme) {
    let passages = carte.passages_a_choisir(libelles);
    if !passages.is_empty() {
        ui.add_space(4.0);
        ui.label(
            RichText::new(format!(
                "{} passage(s) écrit(s) différemment\u{a0}: que garder\u{a0}?",
                passages.len()
            ))
            .strong()
            .color(theme.texte),
        );
    }
    for (rang, passage) in passages.iter().enumerate() {
        ui.label(
            RichText::new(format!(
                "{} — {}\u{a0}: «\u{a0}{}\u{a0}» · {}\u{a0}: «\u{a0}{}\u{a0}»",
                passage.quoi, libelles.distant, passage.distant, libelles.pc, passage.pc
            ))
            .color(theme.texte),
        );
        ui.horizontal_wrapped(|ui| {
            for (choix, texte) in &passage.options {
                let bouton = egui::Button::new(texte)
                    .small()
                    .selected(carte.passages.get(rang) == Some(choix));
                if ui.add(bouton).clicked() {
                    carte.choisir_passage(rang, *choix);
                }
            }
        });
    }
    let Some(lignes) = carte.apercu_fusion() else {
        return;
    };
    ui.add_space(4.0);
    let titre = carte.fusion.as_ref().map_or("", |f| f.titre.trim());
    ui.label(
        RichText::new(format!("Résultat\u{a0}: «\u{a0}{titre}\u{a0}»"))
            .strong()
            .color(theme.texte),
    );
    Frame::group(ui.style())
        .stroke(Stroke::new(1.0_f32, theme.accent))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let visibles = if carte.deployee {
                usize::MAX
            } else {
                2 * LIGNES_VISIBLES
            };
            for ligne in lignes.iter().take(visibles) {
                ui.label(RichText::new(if ligne.is_empty() { " " } else { ligne }).color(theme.texte));
            }
            if lignes.len() > visibles && ui.small_button(suite(lignes.len() - visibles)).clicked() {
                carte.deployee = true;
            }
        });
}

/// Hauteur de la fenêtre prise par autre chose que les cartes.
const AUTOUR_DES_CARTES: f32 = 360.0;

/// Lignes montrées de chaque version avant « Tout afficher ».
const LIGNES_VISIBLES: usize = 12;

fn suite(n: usize) -> String {
    format!("… {n} ligne(s) de plus")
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

fn colonne_ui(ui: &mut egui::Ui, nom: &str, colonne: &Colonne, visibles: usize, theme: &Theme) {
    ui.horizontal_wrapped(|ui| {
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
            for ligne in lignes.iter().take(visibles) {
                let mut texte =
                    RichText::new(if ligne.texte.is_empty() { " " } else { &ligne.texte }).color(theme.texte);
                if ligne.differente {
                    texte = texte.background_color(surlignage(theme));
                }
                ui.label(texte);
            }
            if lignes.len() > visibles {
                ui.label(RichText::new(suite(lignes.len() - visibles)).color(theme.texte_attenue));
            }
        }
    }
}

fn surlignage(theme: &Theme) -> Color32 {
    theme.avertissement.gamma_multiply(0.35)
}
