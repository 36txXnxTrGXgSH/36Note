//! Petite fenêtre egui de l'installeur : dossier d'installation, case « Raccourci sur le
//! bureau » (cochée), « Installer », puis « Lancer 36Note » ; ou, lancée depuis un dossier
//! installé ou avec `--desinstaller`, la confirmation de la désinstallation. Le travail se fait
//! dans un fil à part (la fenêtre reste vivante) ; rien n'est mémorisé (ni taille, ni position).

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use egui::{Align, Button, Layout, RichText};

use crate::charge::Charge;
use crate::cibles::Cibles;
use crate::installation::{self, BilanDesinstallation, BilanInstallation, EXE_APPLICATION, Options, TEMOIN};
use crate::registre::RegistreWindows;
use crate::theme;

#[path = "../../note36-app/ressources/dessin_icones.rs"]
mod dessin_icones;

/// Côté de l'icône donnée à la fenêtre.
const COTE_ICONE: u32 = 64;

/// Ce que la fenêtre propose.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Demande {
    Installer,
    Desinstaller { dossier: PathBuf },
}

#[derive(Debug, Clone)]
enum Etat {
    Pret,
    EnCours,
    Installe(BilanInstallation),
    Desinstalle(BilanDesinstallation),
    Echec(String),
}

struct Fenetre {
    demande: Demande,
    cibles: Result<Cibles, String>,
    charge: Option<Charge>,
    exe_courant: PathBuf,
    bureau: bool,
    etat: Etat,
    resultat: Arc<Mutex<Option<Etat>>>,
}

/// Ouvre la fenêtre ; rend quand elle est fermée.
pub fn ouvrir(
    demande: Demande,
    cibles: Result<Cibles, String>,
    charge: Option<Charge>,
    exe_courant: PathBuf,
) -> Result<(), String> {
    let titre = match demande {
        Demande::Installer => "Installation de 36Note",
        Demande::Desinstaller { .. } => "Désinstallation de 36Note",
    };
    let icone = egui::IconData {
        rgba: dessin_icones::rgba(dessin_icones::Icone::Complete, COTE_ICONE),
        width: COTE_ICONE,
        height: COTE_ICONE,
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(titre)
            .with_inner_size([560.0, 380.0])
            .with_resizable(false)
            .with_maximize_button(false)
            .with_icon(Arc::new(icone)),
        centered: true,
        // Rien n'est mémorisé : pas de taille ni de position, pas de mémoire d'egui ; le
        // fichier indiqué n'est jamais écrit (rien n'y est rangé), il évite seulement qu'eframe
        // crée son dossier dans %APPDATA%.
        persist_window: false,
        persistence_path: Some(std::env::temp_dir().join("36note-installeur-sans-etat.ron")),
        ..eframe::NativeOptions::default()
    };
    let fenetre = Fenetre {
        demande,
        cibles,
        charge,
        exe_courant,
        bureau: true,
        etat: Etat::Pret,
        resultat: Arc::new(Mutex::new(None)),
    };
    eframe::run_native(
        titre,
        options,
        Box::new(|cc| {
            theme::appliquer(&cc.egui_ctx);
            Ok(Box::new(fenetre))
        }),
    )
    .map_err(|e| e.to_string())
}

fn bouton_principal(ui: &mut egui::Ui, texte: &str) -> bool {
    ui.add(Button::new(RichText::new(texte).color(theme::ACCENT_TEXTE).strong()).fill(theme::ACCENT))
        .clicked()
}

impl Fenetre {
    fn lancer_travail(&mut self, ctx: &egui::Context) {
        let Ok(cibles) = self.cibles.clone() else {
            return;
        };
        self.etat = Etat::EnCours;
        let resultat = Arc::clone(&self.resultat);
        let demande = self.demande.clone();
        let charge = self.charge.clone();
        let exe = self.exe_courant.clone();
        let bureau = self.bureau;
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let registre = RegistreWindows::new(cibles.cle_registre.clone());
            let fin = match demande {
                Demande::Installer => match charge {
                    None => Etat::Echec(installation::ErreurInstallation::ChargeAbsente.to_string()),
                    Some(charge) => {
                        let options = Options {
                            bureau,
                            echec_avant_echange: cibles.essai.as_ref().is_some_and(|e| e.echec_avant_echange),
                        };
                        match installation::installer(&cibles, &registre, &charge, options) {
                            Ok(bilan) => Etat::Installe(bilan),
                            Err(e) => Etat::Echec(format!("Installation impossible : {e}.")),
                        }
                    }
                },
                Demande::Desinstaller { dossier } => {
                    match installation::desinstaller(&cibles, &registre, &dossier, Some(&exe)) {
                        Ok(bilan) => Etat::Desinstalle(bilan),
                        Err(e) => Etat::Echec(format!("Désinstallation impossible : {e}.")),
                    }
                }
            };
            if let Ok(mut r) = resultat.lock() {
                *r = Some(fin);
            }
            ctx.request_repaint();
        });
    }

    fn contenu(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let cibles = match &self.cibles {
            Ok(c) => c.clone(),
            Err(e) => {
                ui.heading("36Note");
                ui.colored_label(theme::ERREUR, e);
                if ui.button("Fermer").clicked() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                return;
            }
        };
        match (&self.demande, self.etat.clone()) {
            (_, Etat::EnCours) => {
                ui.heading(format!("36Note {}", note36_core::VERSION));
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Un instant…");
                });
            }
            (Demande::Installer, Etat::Pret) => self.ecran_installation(ui, ctx, &cibles),
            (Demande::Desinstaller { dossier }, Etat::Pret) => {
                let dossier = dossier.clone();
                ui.heading("Désinstaller 36Note");
                ui.label("Dossier des programmes :");
                ui.label(RichText::new(dossier.display().to_string()).monospace().weak());
                ui.label(
                    "Les programmes, les raccourcis et l'entrée « Applications installées » seront retirés.",
                );
                ui.label(format!(
                    "Vos notes ne sont jamais touchées : elles restent dans {}.",
                    cibles.notes.actuel.display()
                ));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if bouton_principal(ui, "Désinstaller") {
                        self.lancer_travail(ctx);
                    }
                    if ui.button("Annuler").clicked() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                });
            }
            (_, Etat::Installe(bilan)) => {
                ui.heading("36Note est prêt");
                for ligne in bilan.lignes() {
                    ui.colored_label(theme::SUCCES, ligne);
                }
                if let Some(manque) = bilan.manque() {
                    ui.colored_label(theme::AVERTISSEMENT, manque);
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if bouton_principal(ui, "Lancer 36Note") {
                        let exe = bilan.dossier.join(EXE_APPLICATION);
                        let lance = std::process::Command::new(&exe)
                            .current_dir(&bilan.dossier)
                            .spawn();
                        match lance {
                            Ok(_) => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                            Err(e) => {
                                self.etat = Etat::Echec(format!("36Note n'a pas pu être lancé : {e}."));
                            }
                        }
                    }
                    if ui.button("Fermer").clicked() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                });
            }
            (_, Etat::Desinstalle(bilan)) => {
                ui.heading("36Note est désinstallé");
                for ligne in bilan.lignes() {
                    ui.label(ligne);
                }
                ui.add_space(8.0);
                if ui.button("Fermer").clicked() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
            (_, Etat::Echec(message)) => {
                ui.heading("36Note");
                ui.colored_label(theme::ERREUR, message);
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if bouton_principal(ui, "Réessayer") {
                        self.etat = Etat::Pret;
                    }
                    if ui.button("Fermer").clicked() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                });
            }
        }
    }

    fn ecran_installation(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, cibles: &Cibles) {
        ui.heading(format!("Installer 36Note {}", note36_core::VERSION));
        ui.label("Pour cet utilisateur, sans droits d'administrateur. Rien n'est téléchargé.");
        ui.label("Dossier d'installation :");
        ui.label(
            RichText::new(cibles.programmes.display().to_string())
                .monospace()
                .weak(),
        );
        if cibles.programmes.join(TEMOIN).is_file() {
            ui.colored_label(
                theme::AVERTISSEMENT,
                "36Note est déjà installé : il sera mis à jour (fermez-le d'abord).",
            );
        }
        ui.checkbox(&mut self.bureau, "Raccourci sur le bureau");
        ui.label(
            RichText::new(format!(
                "Vos notes ne sont pas touchées ({}).",
                cibles.notes.actuel.display()
            ))
            .weak(),
        );
        if self.charge.is_none() {
            ui.colored_label(
                theme::ERREUR,
                installation::ErreurInstallation::ChargeAbsente.to_string(),
            );
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if ui
                .add_enabled_ui(self.charge.is_some(), |ui| bouton_principal(ui, "Installer"))
                .inner
            {
                self.lancer_travail(ctx);
            }
            if ui.button("Annuler").clicked() {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        });
    }
}

impl eframe::App for Fenetre {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if let Some(fin) = self.resultat.lock().ok().and_then(|mut r| r.take()) {
            self.etat = fin;
        }
        // Fermer maintenant arrêterait le travail au milieu (dossier à moitié échangé, entrée de
        // « Applications installées » absente) : la fenêtre reste jusqu'à sa fin.
        if matches!(self.etat, Etat::EnCours) && ctx.input(|i| i.viewport().close_requested()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        }
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(theme::FOND).inner_margin(24.0))
            .show(ctx, |ui| {
                ui.with_layout(Layout::top_down(Align::Min), |ui| self.contenu(ui, ctx));
            });
    }

    fn persist_egui_memory(&self) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::cibles::DossiersDesNotes;

    fn cibles() -> Cibles {
        let racine = std::env::temp_dir().join("36note-fenetre-inexistant");
        Cibles {
            programmes: racine.join("Programs").join("36Note"),
            menu_demarrer: racine.join("Menu"),
            bureau: racine.join("Bureau"),
            temporaire: racine.join("Temp"),
            cle_registre: "inutilisée".to_owned(),
            notes: DossiersDesNotes {
                proteges: vec![racine.join("36Note")],
                actuel: racine.join("36Note"),
            },
            essai: None,
        }
    }

    /// Textes affichés par une image de la fenêtre (sans fenêtre réelle ni clic).
    fn rendre(fenetre: &mut Fenetre) -> String {
        let ctx = egui::Context::default();
        theme::appliquer(&ctx);
        let sortie = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| fenetre.contenu(ui, ctx));
        });
        let mut textes = String::new();
        for forme in sortie.shapes {
            if let egui::epaint::Shape::Text(t) = forme.shape {
                textes.push_str(t.galley.text());
                textes.push('\n');
            }
        }
        textes
    }

    fn fenetre(demande: Demande, etat: Etat, charge: bool) -> Fenetre {
        Fenetre {
            demande,
            cibles: Ok(cibles()),
            charge: charge.then(|| Charge::depuis_dossier(Path::new("x"), Path::new("y.exe"))),
            exe_courant: PathBuf::from("y.exe"),
            bureau: true,
            etat,
            resultat: Arc::new(Mutex::new(None)),
        }
    }

    #[test]
    fn ecran_d_installation() {
        let textes = rendre(&mut fenetre(Demande::Installer, Etat::Pret, true));
        for attendu in [
            "Installer 36Note",
            "Dossier d'installation",
            "Raccourci sur le bureau",
            "Installer",
        ] {
            assert!(textes.contains(attendu), "{attendu} dans {textes}");
        }
        assert!(textes.contains(&cibles().programmes.display().to_string()));
        let textes = rendre(&mut fenetre(Demande::Installer, Etat::Pret, false));
        assert!(textes.contains("construction de développement"));
    }

    #[test]
    fn ecrans_de_fin_et_de_desinstallation() {
        let c = cibles();
        let bilan = BilanInstallation {
            dossier: c.programmes.clone(),
            mise_a_jour: false,
            reparee: false,
            bureau: true,
            raccourcis_refuses: None,
            notes: c.notes.actuel.clone(),
        };
        let textes = rendre(&mut fenetre(Demande::Installer, Etat::Installe(bilan), true));
        assert!(textes.contains("Lancer 36Note"));
        let desinstaller = Demande::Desinstaller {
            dossier: c.programmes.clone(),
        };
        let textes = rendre(&mut fenetre(desinstaller.clone(), Etat::Pret, false));
        assert!(textes.contains("Désinstaller") && textes.contains("jamais touchées"));
        let bilan = BilanDesinstallation {
            dossier: c.programmes.clone(),
            restes: false,
            copie_temporaire: None,
            notes: c.notes.actuel.clone(),
        };
        let textes = rendre(&mut fenetre(
            desinstaller.clone(),
            Etat::Desinstalle(bilan),
            false,
        ));
        assert!(textes.contains("conservées"));
        let textes = rendre(&mut fenetre(desinstaller, Etat::Echec("raté".to_owned()), false));
        assert!(textes.contains("raté") && textes.contains("Réessayer"));
        let textes = rendre(&mut fenetre(Demande::Installer, Etat::EnCours, true));
        assert!(textes.contains("Un instant"));
    }

    /// Commandes envoyées à la fenêtre par une image où sa fermeture est demandée.
    fn fermer(fenetre: &mut Fenetre) -> Vec<egui::ViewportCommand> {
        let mut entree = egui::RawInput::default();
        entree
            .viewports
            .entry(egui::ViewportId::ROOT)
            .or_default()
            .events
            .push(egui::ViewportEvent::Close);
        let sortie = egui::Context::default().run(entree, |ctx| {
            eframe::App::update(fenetre, ctx, &mut eframe::Frame::_new_kittest());
        });
        sortie
            .viewport_output
            .get(&egui::ViewportId::ROOT)
            .map(|v| v.commands.clone())
            .unwrap_or_default()
    }

    /// Fermer pendant le travail couperait l'installation au milieu : refusé jusqu'à la fin.
    #[test]
    fn fermeture_refusee_pendant_le_travail() {
        let annule = egui::ViewportCommand::CancelClose;
        let commandes = fermer(&mut fenetre(Demande::Installer, Etat::EnCours, true));
        assert!(commandes.contains(&annule), "{commandes:?}");
        let commandes = fermer(&mut fenetre(Demande::Installer, Etat::Pret, true));
        assert!(!commandes.contains(&annule), "{commandes:?}");
    }
}
