//! Importer et exporter depuis le mode rapide (FR-048, menu Fichier).
//!
//! - Boîtes de dialogue natives Windows par `rfd` (D-013, D-036), ouvertes sur un fil à part :
//!   l'interface continue de se dessiner ; le chemin choisi part au fil d'écriture.
//! - Exporter : la note active en Markdown (`.md`, contenu en clair, refusé si elle est
//!   verrouillée), la note active ou tout le dossier rapide en `.36note` (contenu protégé gardé
//!   chiffré). Nom proposé par `echange::nom_de_fichier_sur`, écriture atomique
//!   (`magasin::ecrire_atomique`) **sur le fil d'écriture**, après les écritures en attente ;
//!   échec signalé « Exportation impossible : … ».
//! - Importer : fichier lu par `echange::lire_fichier` (vide, binaire ou > 16 Mio refusés).
//!   `.36note` → `fusion::importer_sauvegarde` vers le dossier rapide (une sauvegarde complète
//!   garde ses dossiers, depuis l'accueil) ; s'il y a des conflits, fenêtre des trois stratégies
//!   (libellés et détails d'Android) avec la destination, puis résumé « n ajoutés, n remplacés,
//!   n ignorés, n conflits ». `.md`, `.txt` (et tout autre texte) →
//!   `markdown::note_depuis_texte`, nouvelle note du dossier rapide, ouverte en onglet. Les refus
//!   de coffre (D-028) sont montrés tels quels, préfixés « Importation impossible : ».

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};

use egui::{Align2, Frame, Id, Key, RichText, Vec2};
use note36_core::echange::fusion::{self, ErreurImport, Issue, Strategie};
use note36_core::echange::{self, ErreurEchange};
use note36_core::magasin::{Magasin, ecrire_atomique};
use note36_core::markdown;
use note36_core::operations::Operations;
use note36_core::trousseau::Trousseau;

use super::ecrivain::Demande;
use super::session::SessionRapide;
use crate::theme::Theme;

/// Ce qu'on exporte.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CibleExport {
    /// Une note en Markdown, en clair.
    NoteMarkdown { id: String },
    /// Une note en `.36note`.
    Note36 { id: String },
    /// Tout le dossier des notes rapides en `.36note`.
    DossierRapide,
}

impl CibleExport {
    fn extension(&self) -> &'static str {
        match self {
            CibleExport::NoteMarkdown { .. } => "md",
            _ => echange::EXTENSION,
        }
    }
}

/// Issue d'un import réussi (ou en attente du choix d'une stratégie).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum IssueImport {
    /// Texte importé : la nouvelle note rapide.
    Note { id: String },
    /// Sauvegarde dont des notes existent déjà : rien n'est écrit, une stratégie est demandée.
    ChoixRequis {
        conflits: usize,
        nouveaux: usize,
        destination: String,
    },
    /// Sauvegarde fusionnée.
    Sauvegarde {
        ajoutes: usize,
        remplaces: usize,
        ignores: usize,
        conflits: usize,
        images_refusees: usize,
    },
}

/// « 2 ajoutés, 1 remplacés, 0 ignorés, 1 conflits » (et les images refusées s'il y en a).
pub fn resume_import(issue: &IssueImport) -> String {
    match issue {
        IssueImport::Note { .. } => "Note importée.".to_owned(),
        IssueImport::ChoixRequis {
            conflits, nouveaux, ..
        } => {
            format!("{conflits} notes existent déjà, {nouveaux} sont nouvelles.")
        }
        IssueImport::Sauvegarde {
            ajoutes,
            remplaces,
            ignores,
            conflits,
            images_refusees,
        } => {
            let mut texte = format!(
                "Importation terminée : {ajoutes} ajoutés, {remplaces} remplacés, {ignores} ignorés, {conflits} conflits."
            );
            if *images_refusees > 0 {
                texte.push_str(&format!(" {images_refusees} images n’ont pas pu être posées."));
            }
            texte
        }
    }
}

/// Avertissement de l'export Markdown d'une note protégée déverrouillée (FR-093) : le fichier
/// `.md` n'est pas chiffré.
pub const MARKDOWN_EN_CLAIR: &str =
    "Note protégée : le fichier Markdown sera écrit en clair, lisible sans mot de passe.";

/// Avertissement à montrer sous « La note active en Markdown » : seulement pour une note
/// protégée ouverte (verrouillée, l'export est refusé).
pub fn avertissement_markdown(protegee: bool, verrouillee: bool) -> Option<&'static str> {
    (protegee && !verrouillee).then_some(MARKDOWN_EN_CLAIR)
}

/// Raison d'un refus de lecture, en clair.
fn raison_lecture(erreur: &ErreurEchange) -> String {
    match erreur {
        ErreurEchange::TropGros => "le fichier dépasse 16 Mio".to_owned(),
        ErreurEchange::PasUneNote => "ce fichier n’est pas une note (contenu binaire)".to_owned(),
        autre => autre.to_string(),
    }
}

/// Exporte `cible` dans `chemin` (sur le fil d'écriture) ; rend le nom du fichier écrit.
pub fn exporter_vers(
    magasin: &Magasin,
    trousseau: &Trousseau,
    cible: &CibleExport,
    chemin: &Path,
) -> Result<String, String> {
    let base = magasin.lire().map_err(|e| e.to_string())?;
    let trouver = |id: &str| {
        base.iter()
            .find(|i| i.id == id)
            .ok_or_else(|| "la note n’existe plus".to_owned())
    };
    let texte = match cible {
        CibleExport::NoteMarkdown { id } => {
            let item = trouver(id)?;
            let blocs = trousseau.blocs_de(item).ok_or_else(|| {
                "la note est protégée et verrouillée : déverrouillez-la, puis relancez".to_owned()
            })?;
            markdown::note_vers_markdown(item, &blocs, crate::fuseau::du_poste())
        }
        CibleExport::Note36 { id } => {
            let items = echange::sous_arbre(trouver(id)?, &base);
            echange::exporter(magasin.emplacement().racine(), &items).map_err(|e| e.to_string())?
        }
        CibleExport::DossierRapide => {
            let dossier = Operations::new(magasin, trousseau)
                .dossier_rapide()
                .map_err(|e| e.to_string())?;
            let items = echange::sous_arbre(trouver(&dossier)?, &base);
            echange::exporter(magasin.emplacement().racine(), &items).map_err(|e| e.to_string())?
        }
    };
    ecrire_atomique(chemin, texte.as_bytes()).map_err(|e| e.to_string())?;
    Ok(chemin.file_name().map_or_else(
        || chemin.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    ))
}

/// Une sauvegarde `.36note` d'après son extension.
fn est_sauvegarde(chemin: &Path) -> bool {
    chemin
        .extension()
        .is_some_and(|e| e.to_string_lossy().eq_ignore_ascii_case(echange::EXTENSION))
}

/// Importe `chemin` (sur le fil d'écriture) dans le dossier rapide.
pub fn importer_depuis(
    magasin: &Magasin,
    trousseau: &Trousseau,
    chemin: &Path,
    strategie: Option<Strategie>,
) -> Result<IssueImport, String> {
    let contenu = echange::lire_fichier(chemin).map_err(|e| raison_lecture(&e))?;
    let ops = Operations::new(magasin, trousseau);
    let dossier = ops.dossier_rapide().map_err(|e| e.to_string())?;
    if !est_sauvegarde(chemin) {
        let nom = chemin.file_name().map(|n| n.to_string_lossy().into_owned());
        let lue = markdown::note_depuis_texte(&contenu, nom.as_deref())
            .ok_or_else(|| "le fichier est vide".to_owned())?;
        let titre = lue.titre.unwrap_or_default();
        let id = ops
            .creer_note(Some(&dossier), &titre, 0, lue.blocs)
            .map_err(|e| e.to_string())?;
        return Ok(IssueImport::Note { id });
    }
    match fusion::importer_sauvegarde(magasin, trousseau, &contenu, Some(&dossier), strategie) {
        Ok(Issue::ChoixRequis { conflits, nouveaux }) => {
            let base = magasin.lire().map_err(|e| e.to_string())?;
            let importes = echange::lire_document(&contenu)
                .map(|d| echange::renumeroter(&d.items, None))
                .map_err(|e| e.to_string())?;
            let destination = match fusion::destination_d_import(&importes, Some(&dossier), &base) {
                Ok(Some(_)) => "le dossier des notes rapides".to_owned(),
                _ => "l’accueil (la sauvegarde garde ses dossiers)".to_owned(),
            };
            Ok(IssueImport::ChoixRequis {
                conflits,
                nouveaux,
                destination,
            })
        }
        Ok(Issue::Appliquee { resultat, images, .. }) => Ok(IssueImport::Sauvegarde {
            ajoutes: resultat.inseres.len(),
            remplaces: resultat.remplaces.len(),
            ignores: resultat.ignores,
            conflits: resultat.conflits,
            images_refusees: images.refusees.len(),
        }),
        Err(ErreurImport::Echange(e)) => Err(raison_lecture(&e)),
        Err(e) => Err(e.to_string()),
    }
}

/// Chemin choisi dans une boîte de dialogue.
#[derive(Debug)]
pub enum ChoixFichier {
    Export(CibleExport, Option<PathBuf>),
    Import(Option<PathBuf>),
}

/// Import en attente du choix d'une stratégie.
#[derive(Clone, Debug, PartialEq, Eq)]
struct ImportEnAttente {
    chemin: PathBuf,
    conflits: usize,
    nouveaux: usize,
    destination: String,
    choix: Strategie,
}

/// Fenêtres « Exporter » et « Importer une sauvegarde ».
#[derive(Debug, Default)]
pub struct EcranEchanges {
    export_ouvert: bool,
    import: Option<ImportEnAttente>,
    /// Boîte de dialogue ouverte sur son fil.
    dialogue: Option<Receiver<ChoixFichier>>,
}

impl EcranEchanges {
    /// Une boîte de dialogue est-elle ouverte ?
    pub fn dialogue_ouvert(&self) -> bool {
        self.dialogue.is_some()
    }

    /// Un import attend le choix d'une stratégie (tests).
    #[cfg(test)]
    pub fn import_en_attente(&self) -> Option<(usize, usize, &str)> {
        self.import
            .as_ref()
            .map(|i| (i.conflits, i.nouveaux, i.destination.as_str()))
    }
}

/// Ouvre une boîte de dialogue sur un fil à part ; `reveil` réveille l'interface à la réponse.
fn en_fond(
    reveil: super::modifications_ia::Reveil,
    f: impl FnOnce() -> ChoixFichier + Send + 'static,
) -> Receiver<ChoixFichier> {
    let (emetteur, recepteur) = channel();
    let lance = std::thread::Builder::new()
        .name("36note-dialogue-fichier".to_owned())
        .spawn(move || {
            let _ = emetteur.send(f());
            if let Ok(r) = reveil.lock() {
                r();
            }
        });
    if let Err(erreur) = lance {
        eprintln!("36note : boîte de dialogue impossible : {erreur}");
    }
    recepteur
}

impl SessionRapide {
    /// Fichier > Exporter…
    pub fn ouvrir_export(&mut self) {
        self.echanges.export_ouvert = true;
    }

    /// Fichier > Importer… : boîte de dialogue d'ouverture.
    pub fn lancer_import(&mut self) {
        if self.echanges.dialogue_ouvert() {
            return;
        }
        self.echanges.dialogue = Some(en_fond(self.reveil.clone(), || {
            ChoixFichier::Import(
                crate::dialogues::boite()
                    .set_title("Importer dans les notes rapides")
                    .add_filter(
                        "Notes 36Note, Markdown, texte",
                        &["36note", "md", "markdown", "txt"],
                    )
                    .add_filter("Tous les fichiers", &["*"])
                    .pick_file(),
            )
        }));
    }

    /// Boîte de dialogue d'enregistrement pour `cible`, nom proposé d'après son titre. Le texte
    /// en attente part d'abord à l'écriture.
    pub fn lancer_export(&mut self, cible: CibleExport) {
        if self.echanges.dialogue_ouvert() {
            return;
        }
        self.tout_enregistrer();
        let titre = match &cible {
            CibleExport::NoteMarkdown { id } | CibleExport::Note36 { id } => self
                .onglets
                .position(id)
                .map(|i| {
                    let o = &self.onglets.tous()[i];
                    o.contenu.titre(&o.titre)
                })
                .unwrap_or_default(),
            CibleExport::DossierRapide => self.nom_dossier.clone(),
        };
        let extension = cible.extension();
        let nom = echange::nom_de_fichier_sur(&titre, extension);
        self.echanges.dialogue = Some(en_fond(self.reveil.clone(), move || {
            let filtre = if extension == "md" {
                "Markdown"
            } else {
                "Sauvegarde 36Note"
            };
            let chemin = crate::dialogues::boite()
                .set_title("Exporter")
                .set_file_name(nom)
                .add_filter(filtre, &[extension])
                .save_file();
            ChoixFichier::Export(cible, chemin)
        }));
    }

    /// Envoie au fil d'écriture l'export vers `chemin`.
    pub fn exporter(&mut self, cible: CibleExport, chemin: PathBuf) {
        self.ecrivain.envoyer(Demande::Exporter { cible, chemin });
    }

    /// Envoie au fil d'écriture l'import de `chemin`.
    pub fn importer(&mut self, chemin: PathBuf, strategie: Option<Strategie>) {
        self.ecrivain.envoyer(Demande::Importer { chemin, strategie });
    }

    /// Chemin choisi dans une boîte de dialogue : la demande part au fil d'écriture.
    pub(super) fn suivre_echanges(&mut self) {
        let Some(recepteur) = &self.echanges.dialogue else {
            return;
        };
        let choix = match recepteur.try_recv() {
            Ok(choix) => choix,
            Err(std::sync::mpsc::TryRecvError::Empty) => return,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.echanges.dialogue = None;
                return;
            }
        };
        self.echanges.dialogue = None;
        match choix {
            ChoixFichier::Export(cible, Some(chemin)) => self.exporter(cible, chemin),
            ChoixFichier::Import(Some(chemin)) => self.importer(chemin, None),
            _ => {}
        }
    }

    /// Réponse du fil : fichier exporté, ou l'échec.
    pub(super) fn noter_export(&mut self, issue: Result<String, String>) {
        self.erreur = Some(match issue {
            Ok(nom) => format!("Exporté : {nom}"),
            Err(raison) => format!("Exportation impossible : {raison}"),
        });
    }

    /// Réponse du fil : note ouverte, stratégie demandée, résumé ou refus.
    pub(super) fn noter_import(
        &mut self,
        magasin: &Magasin,
        chemin: PathBuf,
        issue: Result<IssueImport, String>,
    ) {
        match issue {
            Ok(IssueImport::Note { id }) => {
                self.rafraichir(magasin);
                self.ouvrir_note(magasin, &id);
            }
            Ok(IssueImport::ChoixRequis {
                conflits,
                nouveaux,
                destination,
            }) => {
                self.echanges.import = Some(ImportEnAttente {
                    chemin,
                    conflits,
                    nouveaux,
                    destination,
                    choix: Strategie::PlusRecente,
                });
            }
            Ok(issue) => {
                self.erreur = Some(resume_import(&issue));
                self.rafraichir(magasin);
            }
            Err(raison) => self.erreur = Some(format!("Importation impossible : {raison}")),
        }
    }

    /// Dessine les fenêtres « Exporter » et « Importer une sauvegarde ».
    pub fn afficher_echanges(&mut self, ctx: &egui::Context, theme: &Theme) {
        let echap = ctx.input(|i| i.key_pressed(Key::Escape));
        let fenetre = |titre: &'static str| {
            egui::Window::new(titre)
                .id(Id::new(("echanges", titre)))
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .frame(
                    Frame::window(&ctx.style())
                        .fill(theme.fond_panneau)
                        .stroke(egui::Stroke::new(1.0_f32, theme.bordure)),
                )
        };
        if self.echanges.export_ouvert {
            let actif = self
                .onglets
                .actif()
                .filter(|o| !o.contenu.supprimee)
                .map(|o| (o.id.clone(), o.contenu.verrouille, o.protege));
            let mut choix = None;
            let mut ouverte = !echap;
            fenetre("Exporter").open(&mut ouverte).show(ctx, |ui| {
                ui.label(RichText::new("Que voulez-vous exporter ?").color(theme.texte));
                ui.add_space(6.0);
                let (id, verrouillee, protegee) = actif.clone().unwrap_or_default();
                if ui
                    .add_enabled(
                        actif.is_some() && !verrouillee,
                        egui::Button::new("La note active en Markdown (.md)"),
                    )
                    .on_disabled_hover_text("Ouvrez (et déverrouillez) une note.")
                    .clicked()
                {
                    choix = Some(CibleExport::NoteMarkdown { id: id.clone() });
                }
                if let Some(avertissement) = avertissement_markdown(protegee, verrouillee) {
                    ui.label(RichText::new(avertissement).color(theme.avertissement));
                }
                if ui
                    .add_enabled(actif.is_some(), egui::Button::new("La note active (.36note)"))
                    .clicked()
                {
                    choix = Some(CibleExport::Note36 { id });
                }
                if ui.button("Tout le dossier des notes rapides (.36note)").clicked() {
                    choix = Some(CibleExport::DossierRapide);
                }
                ui.add_space(4.0);
                ui.label(
                    RichText::new("Dans un .36note, le contenu protégé reste chiffré.")
                        .color(theme.texte_attenue),
                );
            });
            if let Some(cible) = choix {
                self.echanges.export_ouvert = false;
                self.lancer_export(cible);
            } else if !ouverte {
                self.echanges.export_ouvert = false;
            }
        }
        let Some(mut attente) = self.echanges.import.take() else {
            return;
        };
        let (mut importer, mut annuler, mut ouverte) = (false, false, !echap);
        fenetre("Importer une sauvegarde")
            .open(&mut ouverte)
            .show(ctx, |ui| {
                ui.label(
                    RichText::new(format!(
                        "{} notes de ce fichier existent déjà, {} sont nouvelles.",
                        attente.conflits, attente.nouveaux
                    ))
                    .color(theme.texte),
                );
                ui.label(
                    RichText::new(format!("Destination : {}", attente.destination))
                        .color(theme.texte_secondaire),
                );
                ui.add_space(6.0);
                for strategie in Strategie::TOUTES {
                    ui.radio_value(&mut attente.choix, strategie, strategie.libelle());
                    ui.label(RichText::new(strategie.detail()).color(theme.texte_attenue));
                }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    importer = ui.button("Importer").clicked();
                    annuler = ui.button("Annuler").clicked();
                });
            });
        if importer {
            self.importer(attente.chemin, Some(attente.choix));
        } else if ouverte && !annuler {
            self.echanges.import = Some(attente);
        }
    }
}
