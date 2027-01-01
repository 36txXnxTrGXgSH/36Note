//! Fenêtre « Modifications par l'IA » (FR-047, Affichage > Modifications par l'IA…) : le
//! journal des écritures de l'IA (`ia-journal.jsonl`, FR-014), consultable et annulable.
//!
//! - Liste antéchronologique (date, client, outil, élément, résumé), filtre « cette note
//!   seulement » (note active), détail d'une ligne.
//! - **Aucun contenu protégé en clair** : le fil d'écriture résume chaque ligne
//!   ([`resumer`]) avant de la donner à l'interface ; un élément protégé, dans la ligne ou
//!   aujourd'hui (note protégée après l'écriture), n'a que son titre, jamais d'extrait.
//! - « Annuler » par ligne, ou sélection multiple et « Annuler la sélection » : de la plus récente
//!   à la plus ancienne, arrêt à la première impossible, raison affichée
//!   ([`raison_annulation`] : modifiée depuis, déjà annulée, coffre fermé…). L'annulation
//!   passe par le fil d'écriture (`Demande::AnnulerIa`).
//! - Rafraîchie en direct : la session veille `ia-journal.jsonl` et relit le journal à chaque
//!   changement, sur un fil à part ([`lire_journal`] : sans le verrou du magasin, ni attente
//!   derrière une écriture) ; la barre d'état montre « modifiée par l'IA il y a 2 min » pour la note
//!   active ([`mention_ia`]), cliquable vers sa ligne.

use std::collections::BTreeSet;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::{Arc, Mutex};

use egui::{Align2, Frame, Id, Key, RichText, ScrollArea, Vec2};
use note36_core::coffres::ErreurCoffre;
use note36_core::corbeille::ErreurCorbeille;
use note36_core::dates::DateLocale;
use note36_core::journal_ia::{CLIENT_APPLICATION, ErreurJournal, JournalIa, Ligne, OUTIL_ANNULER};
use note36_core::magasin::Magasin;
use note36_core::modele::Item;

use super::barre::libelle;
use super::ecrivain::Demande;
use crate::theme::Theme;
use crate::veille::Veille;

/// Lignes du journal lues au plus (les plus récentes).
pub const LIGNES_MAX: usize = 500;
/// Longueur d'un extrait de contenu, en caractères.
const EXTRAIT_MAX: usize = 300;
/// Refus quand l'élément a changé depuis l'écriture (texte de la fiche FR-047).
pub const MODIFIEE_DEPUIS: &str =
    "Cette note a été modifiée depuis : annulation impossible sans perdre ces changements";

/// Ce que l'interface sait d'une ligne du journal : jamais de contenu protégé.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResumeLigne {
    pub id: String,
    pub horodatage: i64,
    pub client: String,
    pub outil: String,
    /// Id de l'élément concerné.
    pub cible: String,
    pub resume: String,
    /// Titre de l'élément (après l'écriture, sinon avant).
    pub titre: String,
    /// Élément protégé (avant, après ou aujourd'hui) : aucun extrait.
    pub protege: bool,
    /// Début du texte avant / après l'écriture (élément en clair seulement).
    pub extrait_avant: Option<String>,
    pub extrait_apres: Option<String>,
    /// Une ligne plus récente l'a annulée.
    pub annulee: bool,
    /// C'est elle-même une annulation.
    pub annulation: bool,
    /// Écrite par l'application (annulation), pas par une IA.
    pub par_application: bool,
}

/// Extrait du texte d'un élément en clair ; `None` s'il est protégé ou sans texte.
fn extrait(item: Option<&Item>) -> Option<String> {
    let item = item?;
    if item.est_protege() || item.encrypted.is_some() {
        return None;
    }
    let texte: Vec<&str> = item
        .blocks
        .iter()
        .map(|b| b.text.trim())
        .filter(|t| !t.is_empty())
        .collect();
    if texte.is_empty() {
        return None;
    }
    let complet = texte.join(" / ");
    let mut court: String = complet.chars().take(EXTRAIT_MAX).collect();
    if court.len() < complet.len() {
        court.push('…');
    }
    Some(court)
}

/// Résume les lignes lues (les plus récentes d'abord) pour l'interface ; le contenu des
/// éléments protégés n'en sort jamais. `proteges` : ceux qui le sont aujourd'hui, une ligne
/// d'avant leur protection portant encore leur texte en clair.
pub fn resumer(lignes: Vec<Ligne>, proteges: &BTreeSet<String>) -> Vec<ResumeLigne> {
    let annulees: BTreeSet<String> = lignes.iter().filter_map(|l| l.annule.clone()).collect();
    lignes
        .into_iter()
        .map(|l| {
            let protege = proteges.contains(&l.cible)
                || [&l.avant, &l.apres]
                    .into_iter()
                    .flatten()
                    .any(|i| i.est_protege() || i.encrypted.is_some());
            let titre = l
                .apres
                .as_ref()
                .or(l.avant.as_ref())
                .map(|i| i.title.clone())
                .unwrap_or_default();
            ResumeLigne {
                annulee: annulees.contains(&l.id),
                annulation: l.outil == OUTIL_ANNULER || l.annule.is_some(),
                par_application: l.client == CLIENT_APPLICATION,
                extrait_avant: if protege { None } else { extrait(l.avant.as_ref()) },
                extrait_apres: if protege { None } else { extrait(l.apres.as_ref()) },
                protege,
                titre,
                id: l.id,
                horodatage: l.horodatage,
                client: l.client,
                outil: l.outil,
                cible: l.cible,
                resume: l.resume,
            }
        })
        .collect()
}

/// Raison d'un refus d'annulation, en clair.
pub fn raison_annulation(erreur: &ErreurJournal) -> String {
    let coffre_ferme = "Le dossier protégé concerné est verrouillé : déverrouillez-le, puis réessayez.";
    match erreur {
        ErreurJournal::ModifieDepuis { .. } => MODIFIEE_DEPUIS.to_owned(),
        ErreurJournal::DejaAnnulee { .. } => "Cette modification a déjà été annulée.".to_owned(),
        ErreurJournal::PasAnnulable { .. } => "Cette modification ne peut pas être annulée.".to_owned(),
        ErreurJournal::LigneIntrouvable { .. } => "Cette ligne n’est plus dans le journal.".to_owned(),
        ErreurJournal::Coffre(ErreurCoffre::CoffreFerme { .. })
        | ErreurJournal::Corbeille(ErreurCorbeille::Coffre(ErreurCoffre::CoffreFerme { .. })) => {
            coffre_ferme.to_owned()
        }
        ErreurJournal::Corbeille(e @ ErreurCorbeille::PorteurAbsent { .. }) => e.to_string(),
        autre => format!("Annulation impossible : {autre}"),
    }
}

/// « à l'instant », « il y a 2 min », « il y a 3 h », sinon « le 14/11/2023 ».
pub fn il_y_a(horodatage: i64, maintenant: i64) -> String {
    let minutes = maintenant.saturating_sub(horodatage).max(0) / 60_000;
    match minutes {
        0 => "à l’instant".to_owned(),
        1..=59 => format!("il y a {minutes} min"),
        60..=1439 => format!("il y a {} h", minutes / 60),
        _ => {
            let d = DateLocale::depuis_epoch_ms(horodatage, crate::fuseau::du_poste());
            format!("le {:02}/{:02}/{}", d.jour, d.mois, d.annee)
        }
    }
}

/// Mention de la barre d'état pour la note `id` (dernier état connu `modifie_le`) : la ligne la
/// plus récente qui la concerne est une écriture d'une IA, non annulée, et rien n'a été écrit
/// depuis. Rend le texte et l'id de la ligne.
pub fn mention_ia(
    lignes: &[ResumeLigne],
    id: &str,
    modifie_le: i64,
    maintenant: i64,
) -> Option<(String, String)> {
    let derniere = lignes.iter().find(|l| l.cible == id)?;
    if derniere.par_application || derniere.annulation || derniere.annulee {
        return None;
    }
    // Tolérance : l'écriture de l'IA et `updatedAt` de la note ne tombent pas à la même ms.
    const TOLERANCE_MS: i64 = 2_000;
    if derniere.horodatage + TOLERANCE_MS < modifie_le {
        return None;
    }
    Some((
        format!("modifiée par l’IA {}", il_y_a(derniere.horodatage, maintenant)),
        derniere.id.clone(),
    ))
}

/// Lignes à annuler pour une sélection : annulables seulement, de la plus récente à la plus
/// ancienne.
pub fn ordre_annulation(lignes: &[ResumeLigne], selection: &BTreeSet<String>) -> Vec<String> {
    let mut choisies: Vec<&ResumeLigne> = lignes
        .iter()
        .filter(|l| selection.contains(&l.id) && !l.annulee)
        .collect();
    choisies.sort_by_key(|l| std::cmp::Reverse(l.horodatage));
    choisies.into_iter().map(|l| l.id.clone()).collect()
}

/// État de la fenêtre (la liste elle-même est dans la session, tenue à jour en direct).
#[derive(Debug, Default)]
pub struct EcranModificationsIa {
    ouvert: bool,
    /// « Cette note seulement ».
    pub filtre_note: bool,
    pub selection: BTreeSet<String>,
    /// Ligne dont le détail est montré.
    pub detail: Option<String>,
    /// Dernier refus, en rouge.
    pub erreur: Option<String>,
    /// Dernière annulation réussie.
    pub message: Option<String>,
    /// Annulations envoyées sans réponse : boutons grisés.
    pub en_cours: usize,
    /// Ouverte à l'instant : le focus lui est donné à la prochaine image.
    focus_a_donner: bool,
    /// La fenêtre avait le focus à la fin de l'image précédente.
    focus: bool,
}

/// Identifiant de la fenêtre « Modifications par l'IA ».
pub fn id_fenetre() -> Id {
    Id::new("modifications-ia")
}

impl EcranModificationsIa {
    /// Ouvre la fenêtre ; `detail` : ligne à montrer (clic dans la barre d'état, filtre posé).
    pub fn ouvrir(&mut self, detail: Option<String>) {
        *self = Self {
            ouvert: true,
            filtre_note: detail.is_some(),
            detail,
            focus_a_donner: true,
            ..Self::default()
        };
    }

    pub fn fermer(&mut self) {
        *self = Self::default();
    }

    #[cfg(test)]
    pub fn est_ouvert(&self) -> bool {
        self.ouvert
    }

    /// Dessine la fenêtre ; rend les lignes à annuler (dans l'ordre), s'il y en a.
    pub fn afficher(
        &mut self,
        ctx: &egui::Context,
        theme: &Theme,
        lignes: &[ResumeLigne],
        note_active: Option<&str>,
        maintenant: i64,
    ) -> Option<Vec<String>> {
        if !self.ouvert {
            return None;
        }
        if std::mem::take(&mut self.focus_a_donner) {
            super::corbeille::donner_le_focus(ctx, id_fenetre());
        }
        // Échap seulement quand la fenêtre avait le focus (FR-093).
        let mut ouverte = !(self.focus && ctx.input(|i| i.key_pressed(Key::Escape)));
        let libre = self.en_cours == 0;
        let mut annuler: Option<Vec<String>> = None;
        let filtre = self.filtre_note && note_active.is_some();
        let visibles: Vec<&ResumeLigne> = lignes
            .iter()
            .filter(|l| !filtre || Some(l.cible.as_str()) == note_active)
            .collect();
        egui::Window::new("Modifications par l’IA")
            .id(id_fenetre())
            .open(&mut ouverte)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .default_width(560.0)
            .frame(
                Frame::window(&ctx.style())
                    .fill(theme.fond_panneau)
                    .stroke(egui::Stroke::new(1.0_f32, theme.bordure)),
            )
            .show(ctx, |ui| {
                ui.set_width(560.0);
                ui.horizontal(|ui| {
                    ui.add_enabled(
                        note_active.is_some(),
                        egui::Checkbox::new(&mut self.filtre_note, "Cette note seulement"),
                    );
                    let ordre = ordre_annulation(lignes, &self.selection);
                    if ui
                        .add_enabled(
                            libre && !ordre.is_empty(),
                            egui::Button::new("Annuler la sélection"),
                        )
                        .clicked()
                    {
                        annuler = Some(ordre);
                    }
                });
                if let Some(e) = &self.erreur {
                    ui.label(RichText::new(e).color(theme.erreur).strong());
                }
                if let Some(m) = &self.message {
                    ui.label(RichText::new(m).color(theme.succes));
                }
                if visibles.is_empty() {
                    ui.label(RichText::new("Aucune modification par l’IA.").color(theme.texte_secondaire));
                }
                ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                    for ligne in &visibles {
                        ui.horizontal(|ui| {
                            let mut coche = self.selection.contains(&ligne.id);
                            if ui
                                .add_enabled(!ligne.annulee, egui::Checkbox::without_text(&mut coche))
                                .changed()
                            {
                                if coche {
                                    self.selection.insert(ligne.id.clone());
                                } else {
                                    self.selection.remove(&ligne.id);
                                }
                            }
                            let couleur = if ligne.annulee {
                                theme.texte_attenue
                            } else {
                                theme.texte
                            };
                            let reponse = ui
                                .vertical(|ui| {
                                    ui.set_width(400.0);
                                    let entete = format!(
                                        "{} · {} · {} · {}",
                                        DateLocale::depuis_epoch_ms(
                                            ligne.horodatage,
                                            crate::fuseau::du_poste()
                                        )
                                        .jour_et_heure(),
                                        ligne.client,
                                        ligne.outil,
                                        libelle(&ligne.titre, ligne.protege).0
                                    );
                                    ui.add(egui::Label::new(RichText::new(entete).color(couleur)).truncate());
                                    let mut resume = ligne.resume.clone();
                                    if ligne.annulee {
                                        resume.push_str(" (annulée)");
                                    }
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(resume).color(theme.texte_secondaire).small(),
                                        )
                                        .truncate(),
                                    );
                                })
                                .response
                                .interact(egui::Sense::click());
                            if reponse.clicked() {
                                self.detail = if self.detail.as_deref() == Some(ligne.id.as_str()) {
                                    None
                                } else {
                                    Some(ligne.id.clone())
                                };
                            }
                            if ui
                                .add_enabled(libre && !ligne.annulee, egui::Button::new("Annuler"))
                                .clicked()
                            {
                                annuler = Some(vec![ligne.id.clone()]);
                            }
                        });
                        ui.separator();
                    }
                });
                if let Some(ligne) = self
                    .detail
                    .as_deref()
                    .and_then(|id| lignes.iter().find(|l| l.id == id))
                {
                    ui.add_space(6.0);
                    afficher_detail(ui, theme, ligne, maintenant);
                }
            });
        self.focus = super::corbeille::fenetre_a_le_focus(ctx, id_fenetre());
        if !ouverte {
            self.fermer();
        }
        annuler
    }
}

/// Détail d'une ligne : champs du journal et extraits (jamais pour un élément protégé).
fn afficher_detail(ui: &mut egui::Ui, theme: &Theme, ligne: &ResumeLigne, maintenant: i64) {
    let champ = |ui: &mut egui::Ui, nom: &str, valeur: &str| {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(nom).color(theme.texte_secondaire));
            ui.label(RichText::new(valeur).color(theme.texte));
        });
    };
    champ(
        ui,
        "Date :",
        &format!(
            "{} ({})",
            DateLocale::depuis_epoch_ms(ligne.horodatage, crate::fuseau::du_poste()).jour_et_heure(),
            il_y_a(ligne.horodatage, maintenant)
        ),
    );
    champ(ui, "Client :", &ligne.client);
    champ(ui, "Outil :", &ligne.outil);
    champ(ui, "Élément :", &libelle(&ligne.titre, ligne.protege).0);
    champ(ui, "Résumé :", &ligne.resume);
    if ligne.protege {
        champ(ui, "Contenu :", "protégé, non affiché");
    } else {
        champ(ui, "Avant :", ligne.extrait_avant.as_deref().unwrap_or("—"));
        champ(ui, "Après :", ligne.extrait_apres.as_deref().unwrap_or("—"));
    }
}

/// Fonction de réveil de l'interface, partagée avec les fils de lecture.
pub type Reveil = Arc<Mutex<Box<dyn Fn() + Send>>>;

/// Lecture du journal en cours, hors du fil de l'interface et hors du fil d'écriture : le
/// journal se lit sans le verrou du magasin, une lecture longue ne retarde aucune écriture.
#[derive(Debug, Default)]
pub struct LectureIa {
    reponse: Option<Receiver<Result<Vec<ResumeLigne>, String>>>,
    /// Le journal a encore changé pendant la lecture : relire à son retour.
    relire: bool,
}

/// Lit et résume le journal (les [`LIGNES_MAX`] lignes les plus récentes).
pub fn lire_journal(magasin: &Magasin) -> Result<Vec<ResumeLigne>, String> {
    let lignes = JournalIa::new(magasin)
        .lister(LIGNES_MAX, None)
        .map_err(|e| e.to_string())?;
    // Les notes après le journal : une protection posée entre les deux lectures compte.
    let proteges = magasin
        .lire()
        .map_err(|e| e.to_string())?
        .iter()
        .filter(|i| i.est_protege() || i.encrypted.is_some())
        .map(|i| i.id.clone())
        .collect();
    Ok(resumer(lignes, &proteges))
}

impl super::session::SessionRapide {
    /// Affichage > Modifications par l'IA… (ou clic sur la mention de la barre d'état, avec la
    /// ligne à montrer) : ouvre la fenêtre et relit le journal.
    pub fn ouvrir_modifications_ia(&mut self, detail: Option<String>) {
        self.modifications_ia.ouvrir(detail);
        self.relire_journal_ia();
    }

    /// Lance la lecture du journal sur un fil à part (une seule à la fois ; un changement
    /// pendant la lecture en relance une à son retour).
    pub fn relire_journal_ia(&mut self) {
        if self.lecture_ia.reponse.is_some() {
            self.lecture_ia.relire = true;
            return;
        }
        let (envoi, reponse) = mpsc::channel();
        let magasin = Arc::clone(&self.magasin);
        let reveil = Arc::clone(&self.reveil);
        let lance = std::thread::Builder::new()
            .name("36note-lecture-journal".to_owned())
            .spawn(move || {
                let _ = envoi.send(lire_journal(&magasin));
                if let Ok(reveil) = reveil.lock() {
                    reveil();
                }
            });
        match lance {
            Ok(_) => {
                self.lecture_ia = LectureIa {
                    reponse: Some(reponse),
                    relire: false,
                }
            }
            Err(e) => self.modifications_ia.erreur = Some(format!("Journal non lu : {e}")),
        }
    }

    /// À chaque image : lecture arrivée, journal changé sur le disque (veille).
    pub(super) fn suivre_journal_ia(&mut self) {
        let arrivee = match &self.lecture_ia.reponse {
            Some(r) => match r.try_recv() {
                Ok(lignes) => Some(lignes),
                Err(TryRecvError::Empty) => None,
                Err(TryRecvError::Disconnected) => Some(Err("lecture interrompue".to_owned())),
            },
            None => None,
        };
        if let Some(lignes) = arrivee {
            let relire = self.lecture_ia.relire;
            self.lecture_ia = LectureIa::default();
            match lignes {
                Ok(lignes) => self.journal_ia = lignes,
                Err(raison) => self.modifications_ia.erreur = Some(format!("Journal illisible : {raison}")),
            }
            if relire {
                self.relire_journal_ia();
            }
        }
        if self.veille_journal_ia.as_ref().is_some_and(Veille::a_change) {
            self.relire_journal_ia();
        }
    }

    /// Attend la fin des lectures du journal (tests).
    #[cfg(test)]
    pub fn attendre_journal_ia(&mut self) {
        let fin = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while self.lecture_ia.reponse.is_some() {
            assert!(std::time::Instant::now() < fin, "journal non lu");
            std::thread::sleep(std::time::Duration::from_millis(5));
            self.suivre_journal_ia();
        }
    }

    /// Réponse du fil d'écriture : `faites` annulations réussies (dans l'ordre), et la raison de
    /// l'arrêt s'il y en a une. Les notes ouvertes sans texte en attente sont relues.
    pub(super) fn noter_annulations_ia(&mut self, magasin: &Magasin, faites: usize, arret: Option<String>) {
        let ecran = &mut self.modifications_ia;
        ecran.en_cours = ecran.en_cours.saturating_sub(1);
        ecran.selection.clear();
        ecran.message = match faites {
            0 => None,
            1 => Some("1 modification annulée.".to_owned()),
            n => Some(format!("{n} modifications annulées.")),
        };
        ecran.erreur = arret.map(|raison| {
            if faites > 0 {
                format!("Arrêt : {raison}")
            } else {
                raison
            }
        });
        self.rafraichir(magasin);
        self.relire_journal_ia();
    }

    /// Dessine la fenêtre si elle est ouverte et envoie les annulations demandées.
    pub fn afficher_modifications_ia(&mut self, ctx: &egui::Context, theme: &Theme, maintenant: i64) {
        let note = self.onglets.id_actif().map(str::to_owned);
        if let Some(ids) =
            self.modifications_ia
                .afficher(ctx, theme, &self.journal_ia, note.as_deref(), maintenant)
        {
            self.annuler_ia(ids);
        }
    }

    /// Envoie au fil d'écriture l'annulation de ces lignes, dans cet ordre.
    pub fn annuler_ia(&mut self, ids: Vec<String>) {
        let ecran = &mut self.modifications_ia;
        ecran.erreur = None;
        ecran.message = None;
        ecran.en_cours += 1;
        self.ecrivain.envoyer(Demande::AnnulerIa { ids });
    }

    /// Mention de la barre d'état pour la note active (texte, id de la ligne).
    pub fn mention_ia(&self, maintenant: i64) -> Option<(String, String)> {
        let onglet = self.onglets.actif()?;
        mention_ia(
            &self.journal_ia,
            &onglet.id,
            onglet.contenu.modifie_le,
            maintenant,
        )
    }
}
