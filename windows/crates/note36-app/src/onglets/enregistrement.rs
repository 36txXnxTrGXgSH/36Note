//! Enregistrement automatique des notes rapides et changements faits ailleurs (FR-039), hors du
//! fil de l'interface (FR-105).
//!
//! - Chaque frappe repousse l'écriture de [`DELAI_FRAPPE`] (400 ms, comme Android) ; le point de
//!   l'onglet reste montré tant que le texte n'est pas écrit.
//! - L'écriture est **envoyée au fil d'écriture** ([`super::ecrivain`]) qui appelle
//!   `Operations::enregistrer_note_rapide` sous le verrou du magasin : l'interface ne l'attend
//!   jamais, même si un autre processus garde le verrou 5 s. Une seule écriture par note à la
//!   fois ([`Contenu::en_vol`]) : l'ordre est garanti et chaque écriture part de la version
//!   rendue par la précédente.
//! - Frappes pendant une écriture : elles restent dans l'éditeur, la note reste « modifiée » et
//!   repart à l'écriture après la réponse. Si la réponse est une fusion (la note avait changé
//!   ailleurs), le texte envoyé devient l'origine de la prochaine écriture, qui fusionne de
//!   nouveau : ni les frappes récentes ni le changement d'ailleurs ne sont perdus.
//! - Si la note a changé ailleurs depuis la version d'où partent les modifications locales, les
//!   deux versions fusionnent (FR-078) ; s'il reste un point à décider, rien n'est écrit et le
//!   bandeau « Cette note a été modifiée ailleurs » propose « Recharger » (après confirmation)
//!   ou « Garder la mienne » (qui n'écrase que la version montrée : une version encore plus
//!   récente est montrée à son tour). Rien n'est écrasé sans choix.
//! - Échec d'écriture (disque plein, verrou occupé, coffre fermé) : bandeau rouge
//!   « Enregistrement impossible : … », nouvel essai toutes les [`DELAI_NOUVEL_ESSAI`], texte
//!   gardé en mémoire, point maintenu.
//! - Une note supprimée ailleurs alors qu'elle avait des modifications locales est recréée dans
//!   le dossier rapide avec le texte local (par le fil d'écriture) : rien n'est perdu.
//! - [`SessionRapide::tout_enregistrer`] envoie sans attendre ce qui est en attente (Ctrl+S,
//!   bascule de mode, fermeture de la fenêtre) ; [`SessionRapide::en_attente`] dit s'il reste
//!   du texte ou des onglets non écrits : la fenêtre ne se ferme pas sans prévenir tant que
//!   c'est vrai (`app.rs`, FR-105).

use std::time::{Duration, Instant};

use egui::{Color32, RichText, Ui};
use note36_core::lignes::Document;
use note36_core::magasin::Magasin;
use note36_core::modele::Block;
use note36_core::operations::ErreurOperation;
use note36_core::rapide::{Enregistrement, VersionRapide, separer_titre};

use super::ecrivain::{Demande, IssueNote, Reponse};
use super::session::{Contenu, SessionRapide, proprietaire_images};
use super::{EtatEnregistrement, Onglets};
use crate::theme::Theme;

/// Calme après la dernière frappe avant d'écrire (comme Android).
pub const DELAI_FRAPPE: Duration = Duration::from_millis(400);
/// Attente avant un nouvel essai après un échec d'écriture.
pub const DELAI_NOUVEL_ESSAI: Duration = Duration::from_secs(5);

/// Écriture d'une note envoyée au fil d'écriture, en attente de sa réponse.
#[derive(Debug, Clone)]
pub struct EnVol {
    pub jeton: u64,
    /// Génération du document envoyée.
    pub generation: u64,
    /// Texte affiché envoyé (origine de la prochaine écriture après une fusion).
    pub affiches: Vec<Block>,
}

impl Contenu {
    /// Remplace le texte par cette version (relue ou fusionnée), curseur, sélection et cellule en
    /// saisie gardés sur leur texte ; le document est de nouveau « enregistré ».
    pub fn recharger(&mut self, version: VersionRapide) {
        self.redaction
            .remplacer_document(Document::depuis_blocs(version.affiches()));
        self.generation_enregistree = self.redaction.edition.generation;
        self.generation_vue = self.generation_enregistree;
        self.modifie_le = version.modifie_le;
        self.origine = Some(version);
        self.conflit = None;
        self.confirmer_rechargement = false;
        self.echec = None;
        self.presse = false;
    }

    /// État du point de l'onglet.
    pub fn etat(&self) -> EtatEnregistrement {
        if self.en_vol.is_some() {
            EtatEnregistrement::EnCours
        } else if self.modifie() {
            EtatEnregistrement::EnAttente
        } else {
            EtatEnregistrement::Enregistre
        }
    }

    /// Instant où l'écriture est due ; `None` : rien à écrire automatiquement (rien de
    /// modifié, note verrouillée, conflit en attente du choix de l'utilisateur, ou écriture
    /// déjà en cours).
    fn echeance(&self, maintenant: Instant) -> Option<Instant> {
        if !self.modifie()
            || self.verrouille
            || self.conflit.is_some()
            || self.en_vol.is_some()
            || self.supprimee
        {
            return None;
        }
        if self.presse || self.fermeture {
            return Some(maintenant);
        }
        // Glisser d'une image en cours (poignée ou déplacement, FR-145) : une seule écriture, au
        // relâchement, comme dans une page (FR-126).
        if self.redaction.geste_image_en_cours() {
            return None;
        }
        let apres_frappe = self.derniere_frappe.map(|t| t + DELAI_FRAPPE);
        let apres_echec = self.echec.map(|t| t + DELAI_NOUVEL_ESSAI);
        match (apres_frappe, apres_echec) {
            (Some(a), Some(b)) => Some(a.max(b)),
            (a, b) => a.or(b).or(Some(maintenant)),
        }
    }

    /// Texte pas encore écrit (note verrouillée : jamais, elle ne se modifie pas).
    pub fn non_ecrit(&self) -> bool {
        !self.verrouille && !self.supprimee && (self.modifie() || self.en_vol.is_some())
    }

    /// Texte ou image encore en route : une image collée n'est dans la note qu'une fois son
    /// fichier écrit. L'onglet ne se ferme pas et ne se reverrouille pas avant.
    pub fn occupe(&self) -> bool {
        self.non_ecrit() || (!self.verrouille && !self.supprimee && self.images.en_attente())
    }
}

/// État du point de l'onglet de la note `id` (rien en attente si elle n'est pas ouverte).
pub fn etat_enregistrement(onglets: &Onglets<Contenu>, id: &str) -> EtatEnregistrement {
    onglets.position(id).map_or(EtatEnregistrement::Enregistre, |i| {
        onglets.tous()[i].contenu.etat()
    })
}

impl SessionRapide {
    /// État du point d'un onglet.
    #[cfg(test)]
    pub fn etat_enregistrement(&self, id: &str) -> EtatEnregistrement {
        etat_enregistrement(&self.onglets, id)
    }

    /// Lit les réponses du fil d'écriture, note les frappes, envoie les notes dont le délai est
    /// écoulé et ferme les onglets écrits dont la fermeture était demandée ; sinon demande à
    /// `ctx` de revenir à temps. À appeler à chaque image, dans les deux modes. Ne bloque
    /// jamais.
    pub fn enregistrer_notes_si_du(
        &mut self,
        magasin: &Magasin,
        maintenant: Instant,
        ctx: Option<&egui::Context>,
    ) {
        self.recevoir_reponses(magasin, maintenant);
        // Images collées ou déposées (FR-136) : leur fichier s'écrit avant que le bloc soit posé.
        self.envoyer_images();
        self.suivre_journal_ia();
        self.suivre_protection(magasin, maintenant);
        self.suivre_echanges();
        let mut prochaine: Option<Instant> = None;
        for i in 0..self.onglets.len() {
            let contenu = &mut self.onglets.tous_mut()[i].contenu;
            let generation = contenu.redaction.edition.generation;
            if generation != contenu.generation_vue {
                contenu.generation_vue = generation;
                contenu.derniere_frappe = Some(maintenant);
            }
            let Some(echeance) = contenu.echeance(maintenant) else {
                continue;
            };
            if echeance <= maintenant {
                self.envoyer_onglet(i, false);
            } else {
                prochaine = Some(prochaine.map_or(echeance, |p| p.min(echeance)));
            }
        }
        self.fermer_les_onglets_ecrits();
        if let (Some(ctx), Some(p)) = (ctx, prochaine) {
            ctx.request_repaint_after(p.saturating_duration_since(maintenant));
        }
    }

    /// Envoie tout de suite au fil d'écriture tout ce qui est en attente (hors conflits en
    /// attente du choix et notes verrouillées), onglets de `config.json` compris ; une note déjà
    /// en cours d'écriture repartira dès la réponse. Ne bloque jamais. Rend vrai si tout est
    /// déjà écrit.
    pub fn tout_enregistrer(&mut self) -> bool {
        for i in 0..self.onglets.len() {
            let contenu = &mut self.onglets.tous_mut()[i].contenu;
            if contenu.modifie() && !contenu.verrouille && contenu.conflit.is_none() && !contenu.supprimee {
                if contenu.en_vol.is_some() {
                    contenu.presse = true;
                } else {
                    self.envoyer_onglet(i, false);
                }
            }
        }
        self.enregistrer_maintenant();
        !self.en_attente()
    }

    /// Reste-t-il du texte ou des onglets pas encore écrits (y compris en cours d'écriture ou
    /// en conflit) ? La fenêtre ne se ferme pas sans prévenir tant que c'est vrai.
    pub fn en_attente(&self) -> bool {
        self.ecrivain.en_vol() > 0
            || self.onglets.tous().iter().any(|o| o.contenu.non_ecrit())
            || self.onglets.tous().iter().any(|o| o.contenu.images.en_attente())
            || self.onglets_a_ranger()
    }

    /// Titres des notes dont le texte n'est pas écrit, avec la raison (message de fermeture).
    pub fn non_ecrites(&self) -> Vec<String> {
        self.onglets
            .tous()
            .iter()
            .filter(|o| o.contenu.non_ecrit())
            .map(|o| {
                let titre = super::barre::libelle(&o.contenu.titre(&o.titre), o.protege).0;
                if o.contenu.conflit.is_some() {
                    format!("{titre} — modifiée ailleurs : choisir la version à garder")
                } else if o.contenu.echec.is_some() {
                    format!("{titre} — écriture impossible pour l’instant")
                } else {
                    titre
                }
            })
            .collect()
    }

    /// Met au premier plan le premier onglet dont le texte n'est pas écrit et qui demande
    /// l'attention (conflit, sinon échec, sinon n'importe lequel).
    pub fn montrer_non_ecrite(&mut self) {
        let tous = self.onglets.tous();
        let cherche =
            |f: &dyn Fn(&Contenu) -> bool| tous.iter().position(|o| o.contenu.non_ecrit() && f(&o.contenu));
        let index = cherche(&|c| c.conflit.is_some())
            .or_else(|| cherche(&|c| c.echec.is_some()))
            .or_else(|| cherche(&|_| true));
        if let Some(i) = index {
            self.onglets.activer(i);
        }
    }

    /// Attendre ne servira à rien : plus aucune écriture en cours et ce qui reste attend un
    /// choix (conflit) ou a échoué.
    pub fn bloquee(&self) -> bool {
        self.ecrivain.en_vol() == 0
            && self
                .onglets
                .tous()
                .iter()
                .any(|o| o.contenu.non_ecrit() && (o.contenu.conflit.is_some() || o.contenu.echec.is_some()))
    }

    /// « Fermer sans enregistrer » confirmé : les écritures encore en file sont abandonnées.
    pub fn abandonner_ecritures(&mut self) {
        self.ecrivain.abandonner();
    }

    /// Envoie l'onglet `index` au fil d'écriture ; `forcer` : « Garder la mienne » (n'écrase
    /// que la version d'ailleurs montrée). Rien si une écriture de cette note est déjà en cours
    /// ou si elle est verrouillée. Rend vrai si envoyé.
    pub fn envoyer_onglet(&mut self, index: usize, forcer: bool) -> bool {
        let Some(onglet) = self.onglets.tous_mut().get_mut(index) else {
            return false;
        };
        let contenu = &mut onglet.contenu;
        if contenu.verrouille || contenu.en_vol.is_some() {
            return false;
        }
        let origine = match (&contenu.conflit, &contenu.origine) {
            (Some(ailleurs), _) if forcer => ailleurs.clone(),
            (_, Some(origine)) => origine.clone(),
            (_, None) => return false,
        };
        let affiches = contenu.redaction.edition.doc.vers_blocs();
        self.prochain_jeton += 1;
        let jeton = self.prochain_jeton;
        contenu.en_vol = Some(EnVol {
            jeton,
            generation: contenu.redaction.edition.generation,
            affiches: affiches.clone(),
        });
        contenu.presse = false;
        self.ecrivain.envoyer(Demande::Note {
            jeton,
            id: onglet.id.clone(),
            affiches,
            origine,
            forcer,
            protege: onglet.protege,
        });
        true
    }

    /// Lit les réponses arrivées du fil d'écriture et les applique.
    pub fn recevoir_reponses(&mut self, magasin: &Magasin, maintenant: Instant) {
        for reponse in self.ecrivain.recevoir() {
            self.appliquer(magasin, reponse, maintenant);
        }
    }

    /// Attend (au plus `borne`) que toutes les écritures envoyées aient répondu, en les
    /// appliquant, puis ferme les onglets écrits. Jamais sur le fil de l'interface : tests.
    #[cfg(test)]
    pub fn attendre_ecritures(&mut self, magasin: &Magasin, borne: Duration) -> bool {
        let fin = Instant::now() + borne;
        while self.ecrivain.en_vol() > 0 {
            let reste = fin.saturating_duration_since(Instant::now());
            if reste.is_zero() {
                return false;
            }
            if let Some(reponse) = self.ecrivain.attendre(reste) {
                self.appliquer(magasin, reponse, Instant::now());
            }
        }
        self.fermer_les_onglets_ecrits();
        true
    }

    /// Applique une réponse du fil d'écriture.
    fn appliquer(&mut self, magasin: &Magasin, reponse: Reponse, maintenant: Instant) {
        match reponse {
            Reponse::Note { jeton, issue, .. } => self.appliquer_note(jeton, issue, maintenant),
            Reponse::Onglets { ids, actif, issue } => match issue {
                Ok(()) => self.noter_onglets_ranges(ids, actif),
                Err(erreur) => {
                    eprintln!("36note : onglets non enregistrés : {erreur}");
                    self.relancer_onglets(maintenant);
                }
            },
            Reponse::Creee(Ok(id)) => {
                self.rafraichir(magasin);
                self.ouvrir_note(magasin, &id);
            }
            Reponse::Creee(Err(erreur)) => self.erreur = Some(erreur),
            Reponse::Zoom { zoom, issue } => {
                if let Err(erreur) = &issue {
                    eprintln!("36note : zoom non enregistré : {erreur}");
                }
                self.noter_zoom(zoom, issue.is_ok());
            }
            Reponse::Supprimee { id, issue } => {
                let index = self.onglets.position(&id);
                match issue {
                    Ok(avertissement) => {
                        if let Some(a) = avertissement {
                            // Corbeille illisible remise à zéro, copie gardée (FR-099).
                            self.erreur = Some(format!("Corbeille : {a}"));
                            self.corbeille.avertissement = Some(a);
                        }
                        if let Some(i) = index
                            && let Some(onglet) = self.onglets.fermer(i)
                        {
                            self.images.liberer(proprietaire_images(&onglet.id));
                        }
                        self.rafraichir(magasin);
                    }
                    Err(erreur) => {
                        if let Some(i) = index {
                            self.onglets.tous_mut()[i].contenu.supprimee = false;
                        }
                        self.erreur = Some(format!("Suppression impossible : {erreur}"));
                    }
                }
            }
            Reponse::Corbeille(liste) => self.corbeille.recevoir(liste),
            Reponse::Restauree { id_entree, issue } => self.noter_restauration(magasin, &id_entree, issue),
            Reponse::Videe { issue } => self.noter_vidage(issue),
            Reponse::AnnuleesIa { faites, arret } => self.noter_annulations_ia(magasin, faites, arret),
            Reponse::Verrouillee => self.noter_verrouillage(magasin),
            Reponse::Reglage(issue) => self.noter_reglage(issue),
            Reponse::DossierRenomme(issue) => self.noter_renommage(magasin, issue),
            Reponse::Purgees(issue) => self.noter_purge(magasin, issue),
            Reponse::Expiration { id, issue } => self.noter_expiration(magasin, &id, issue),
            Reponse::Exportee(issue) => self.noter_export(issue),
            Reponse::Coffre { genre, issue } => self.noter_coffre(magasin, genre, issue),
            Reponse::Importee { chemin, issue } => self.noter_import(magasin, chemin, issue),
            // Fichier d'une image collée dans une note rapide (FR-136).
            Reponse::Image { page, issue } => self.noter_image(&page, issue),
            // Réservées au fil de la vue complète (D-042) : jamais demandées par la session.
            Reponse::Vue { .. } | Reponse::Page { .. } => {}
        }
    }

    /// Applique la réponse de l'écriture `jeton`.
    fn appliquer_note(&mut self, jeton: u64, issue: IssueNote, maintenant: Instant) {
        let Some(index) = self
            .onglets
            .tous()
            .iter()
            // Le jeton suffit : l'identifiant a pu changer entre-temps (note réunie à son double).
            .position(|o| o.contenu.en_vol.as_ref().is_some_and(|e| e.jeton == jeton))
        else {
            return;
        };
        let onglet = &mut self.onglets.tous_mut()[index];
        let contenu = &mut onglet.contenu;
        let Some(envoi) = contenu.en_vol.take() else {
            return;
        };
        contenu.protection_perdue = false;
        let frappe_depuis = contenu.redaction.edition.generation != envoi.generation;
        let mut garder_ouvert = false;
        match issue {
            IssueNote::Enregistrement(Enregistrement::Ecrite(version)) => {
                contenu.modifie_le = version.modifie_le;
                contenu.origine = Some(version);
                contenu.generation_enregistree = envoi.generation;
                contenu.conflit = None;
                contenu.confirmer_rechargement = false;
                contenu.echec = None;
            }
            IssueNote::Enregistrement(Enregistrement::Fusionnee(version)) if !frappe_depuis => {
                contenu.recharger(version);
            }
            IssueNote::Enregistrement(Enregistrement::Fusionnee(version)) => {
                // Frappes pendant l'écriture : elles restent affichées ; le texte envoyé devient
                // l'origine, la prochaine écriture fusionne de nouveau avec le disque.
                let (titre, corps) = separer_titre(envoi.affiches);
                contenu.modifie_le = version.modifie_le;
                contenu.origine = Some(VersionRapide {
                    titre,
                    corps,
                    modifie_le: version.modifie_le,
                });
                contenu.generation_enregistree = envoi.generation;
                contenu.conflit = None;
                contenu.confirmer_rechargement = false;
                contenu.echec = None;
                contenu.presse = true;
            }
            IssueNote::Enregistrement(Enregistrement::Conflit { ailleurs }) => {
                contenu.conflit = Some(ailleurs);
                contenu.confirmer_rechargement = false;
                contenu.echec = None;
                garder_ouvert = true;
            }
            IssueNote::Recreee { id, version } => {
                onglet.id = id;
                contenu.modifie_le = version.modifie_le;
                contenu.origine = Some(version);
                contenu.generation_enregistree = envoi.generation;
                contenu.conflit = None;
                contenu.echec = None;
                self.erreur = Some(
                    "Cette note a été supprimée ailleurs : votre texte a été gardé dans une nouvelle note."
                        .to_owned(),
                );
            }
            IssueNote::Erreur(erreur) => {
                contenu.echec = Some(maintenant);
                self.echec_ecriture = Some(raison(&erreur));
                garder_ouvert = true;
            }
            IssueNote::ProtectionPerdue => {
                contenu.echec = Some(maintenant);
                contenu.protection_perdue = true;
                garder_ouvert = true;
            }
            IssueNote::Panique => {
                contenu.echec = Some(maintenant);
                self.echec_ecriture = Some(super::ecrivain::RAISON_PANIQUE.to_owned());
                garder_ouvert = true;
            }
        }
        // Suppression demandée pendant l'écriture : elle n'attendait que cette réponse. Texte non
        // écrit (conflit, échec) : la note reste, sinon il serait perdu.
        let a_supprimer = std::mem::take(&mut contenu.a_supprimer);
        if a_supprimer && garder_ouvert {
            self.erreur = Some(NON_SUPPRIMEE.to_owned());
        }
        if garder_ouvert && contenu.fermeture {
            // Fermeture impossible sans perte : l'onglet reste, au premier plan.
            contenu.fermeture = false;
            self.onglets.activer(index);
        }
        if self.onglets.tous().iter().all(|o| o.contenu.echec.is_none()) {
            self.echec_ecriture = None;
        }
        if a_supprimer && !garder_ouvert {
            self.supprimer_note(index);
        }
    }

    /// Ferme les onglets dont la fermeture était demandée et dont le texte et les images sont
    /// écrits.
    pub(super) fn fermer_les_onglets_ecrits(&mut self) {
        let mut i = 0;
        while i < self.onglets.len() {
            let contenu = &mut self.onglets.tous_mut()[i].contenu;
            if contenu.images.prendre_refus() && contenu.fermeture {
                // Image refusée entre-temps : l'onglet reste, au premier plan, avec son message.
                contenu.fermeture = false;
                self.onglets.activer(i);
            }
            let contenu = &self.onglets.tous()[i].contenu;
            if contenu.fermeture && !contenu.occupe() && !contenu.supprimee {
                self.retirer_onglet(i);
            } else {
                i += 1;
            }
        }
    }

    /// Bandeaux au-dessus de la note active : erreur d'écriture (rouge), note modifiée ailleurs
    /// (choix), message d'information.
    pub fn afficher_bandeaux(&mut self, ui: &mut Ui, theme: &Theme) {
        self.bandeaux_temporaires(ui, theme, note36_core::magasin::maintenant_ms());
        if let Some(raison) = &self.echec_ecriture {
            bandeau(ui, theme.erreur, |ui| {
                ui.label(
                    RichText::new(format!(
                        "Enregistrement impossible : {raison}. Nouvel essai dans quelques secondes."
                    ))
                    .color(theme.accent_texte),
                );
            });
        }
        if let Some(message) = self.erreur.clone() {
            let mut fermer = false;
            bandeau(ui, theme.fond_barre_etat, |ui| {
                ui.label(RichText::new(message).color(theme.texte));
                fermer = ui.button("OK").clicked();
            });
            if fermer {
                self.erreur = None;
            }
        }
        let Some(index) = self.onglets.index_actif() else {
            return;
        };
        let contenu = &self.onglets.tous()[index].contenu;
        if contenu.protection_perdue && contenu.non_ecrit() {
            let mut abandonner = false;
            bandeau(ui, theme.erreur, |ui| {
                ui.label(RichText::new(PROTECTION_PERDUE).color(theme.accent_texte));
                abandonner = ui.button("Abandonner ce texte").clicked();
            });
            if abandonner {
                self.retirer_onglet(index);
            }
            return;
        }
        if contenu.conflit.is_none() {
            return;
        }
        let confirmer = contenu.confirmer_rechargement;
        // Une écriture forcée déjà partie : les boutons attendent sa réponse.
        let libre = contenu.en_vol.is_none();
        let (mut recharger, mut garder, mut demander, mut annuler) = (false, false, false, false);
        bandeau(ui, theme.fond_barre_etat, |ui| {
            if confirmer {
                ui.label(
                    RichText::new("Abandonner vos modifications et recharger la note ?").color(theme.texte),
                );
                recharger = ui.add_enabled(libre, egui::Button::new("Recharger")).clicked();
                annuler = ui.button("Annuler").clicked();
            } else {
                ui.label(RichText::new("Cette note a été modifiée ailleurs.").color(theme.texte));
                demander = ui.add_enabled(libre, egui::Button::new("Recharger")).clicked();
                garder = ui
                    .add_enabled(libre, egui::Button::new("Garder la mienne"))
                    .clicked();
            }
        });
        if recharger {
            self.recharger_conflit(index);
        } else if garder {
            self.envoyer_onglet(index, true);
        } else if demander || annuler {
            self.onglets.tous_mut()[index].contenu.confirmer_rechargement = demander;
        }
    }

    /// « Recharger » confirmé : la version d'ailleurs remplace le texte local.
    pub fn recharger_conflit(&mut self, index: usize) {
        if let Some(onglet) = self.onglets.tous_mut().get_mut(index)
            && onglet.contenu.en_vol.is_none()
            && let Some(ailleurs) = onglet.contenu.conflit.take()
        {
            onglet.contenu.recharger(ailleurs);
        }
    }
}

/// Suppression abandonnée : le texte non écrit serait perdu.
pub(super) const NON_SUPPRIMEE: &str = "Note non supprimée : son dernier texte n’a pas pu être écrit.";

/// Note protégée supprimée ailleurs, son texte n'est pas écrit.
const PROTECTION_PERDUE: &str = "Cette note protégée a été supprimée ailleurs : la recréer ici \
l’écrirait sans mot de passe. Restaurez-la depuis la corbeille, ou copiez son texte avant de l’abandonner.";

/// Raison d'un échec d'écriture, en clair.
fn raison(erreur: &ErreurOperation) -> String {
    match erreur {
        ErreurOperation::Verrouille | ErreurOperation::DossierVerrouille => {
            "la note est protégée et verrouillée (protégée ailleurs ?)".to_owned()
        }
        autre => autre.to_string(),
    }
}

/// Bandeau sur toute la largeur.
pub(super) fn bandeau(ui: &mut Ui, fond: Color32, contenu: impl FnOnce(&mut Ui)) {
    egui::Frame::NONE
        .fill(fond)
        .inner_margin(egui::Margin::symmetric(10, 4))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(contenu);
        });
}
