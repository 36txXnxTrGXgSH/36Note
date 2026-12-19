//! Fermeture de la fenêtre sans jamais perdre de texte en silence (FR-039 corrigée, FR-105).
//!
//! Croix, Alt+F4, Ctrl+Q, `NOTE36_FERMER_APRES` : la demande de fermeture envoie au fil
//! d'écriture tout ce qui est en attente. S'il reste du texte non écrit, la fermeture est
//! **annulée** (`ViewportCommand::CancelClose`) et la fenêtre attend les écritures, au plus
//! [`BORNE`] ; elle se ferme seule dès que tout est écrit. Après la borne, ou tout de suite si
//! attendre ne sert à rien (écriture en échec, note modifiée ailleurs qui attend un choix),
//! l'onglet concerné passe au premier plan et une fenêtre demande : « Réessayer », « Fermer sans
//! enregistrer » (avec confirmation) ou « Annuler ».
//!
//! **Fin de session Windows** (vérifiée dans les sources) : winit 0.30 ne traite ni
//! `WM_QUERYENDSESSION` ni `WM_ENDSESSION` (aucune occurrence) ; Windows n'envoie pas `WM_CLOSE`
//! à la déconnexion, donc `close_requested` n'est **pas** levé et rien de ce module ne s'exécute.
//! La seule protection est l'écriture 400 ms après la dernière frappe, sur le fil d'écriture, qui
//! continue de tourner tant que Windows n'a pas terminé le processus. S'abonner à ces messages
//! demanderait de sous-classer la fenêtre (`SetWindowSubclass`), donc du code `unsafe`, interdit
//! dans le dépôt (`unsafe_code = "forbid"`) : décision demandée dans FR-105.

use std::time::{Duration, Instant};

use egui::{Id, RichText};

use crate::theme::Theme;

/// Attente maximale des écritures avant de demander à l'utilisateur.
pub const BORNE: Duration = Duration::from_secs(10);

/// Que faire d'une fermeture en attente ?
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decision {
    /// Tout est écrit : la fenêtre peut se fermer.
    Fermer,
    /// Des écritures sont en cours : attendre.
    Attendre,
    /// Il reste du texte non écrit et attendre ne suffit pas (ou plus) : demander.
    Demander,
}

/// `en_attente` : du texte ou des onglets restent à écrire ; `bloquee` : plus rien n'est en
/// cours et ce qui reste a échoué ou attend un choix ; `ecoule` : depuis la demande.
pub fn decider(en_attente: bool, bloquee: bool, ecoule: Duration) -> Decision {
    if !en_attente {
        Decision::Fermer
    } else if bloquee || ecoule >= BORNE {
        Decision::Demander
    } else {
        Decision::Attendre
    }
}

/// Réunit l'état de plusieurs parties (mode rapide, vue complète : chacune son fil
/// d'écriture, D-042) : `(en_attente, bloquee)` de chacune → celui de l'ensemble. Attendre ne
/// sert à rien quand **toutes** les parties qui ont encore quelque chose à écrire sont
/// bloquées.
pub fn combiner(parties: &[(bool, bool)]) -> (bool, bool) {
    let en_attente = parties.iter().any(|&(attente, _)| attente);
    let bloquee = en_attente && parties.iter().all(|&(attente, bloquee)| !attente || bloquee);
    (en_attente, bloquee)
}

/// Choix fait dans la fenêtre de fermeture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choix {
    /// Renvoyer les écritures et attendre de nouveau.
    Reessayer,
    /// Fermer sans enregistrer, confirmé.
    Abandonner,
    /// Revenir à l'édition (résoudre le conflit, attendre…).
    Annuler,
}

/// Une fermeture demandée et pas encore faite.
#[derive(Debug)]
pub struct Fermeture {
    debut: Instant,
    /// La fenêtre de demande est montrée.
    pub demandee: bool,
    /// « Fermer sans enregistrer » cliqué : la confirmation est montrée.
    confirmer: bool,
}

impl Fermeture {
    pub fn new(debut: Instant) -> Self {
        Self {
            debut,
            demandee: false,
            confirmer: false,
        }
    }

    /// Temps écoulé depuis la demande (ou le dernier « Réessayer »).
    pub fn ecoule(&self, maintenant: Instant) -> Duration {
        maintenant.saturating_duration_since(self.debut)
    }

    /// « Réessayer » : l'attente repart de zéro.
    pub fn repartir(&mut self, maintenant: Instant) {
        *self = Self::new(maintenant);
    }

    /// Fenêtre de demande ; rend le choix fait à cette image.
    pub fn afficher(
        &mut self,
        ctx: &egui::Context,
        theme: &Theme,
        notes: &[String],
        raison: Option<&str>,
    ) -> Option<Choix> {
        let mut choix = None;
        egui::Modal::new(Id::new("fermeture-texte-non-ecrit")).show(ctx, |ui| {
            ui.set_max_width(440.0);
            ui.label(
                RichText::new("Des notes ne sont pas encore enregistrées")
                    .strong()
                    .color(theme.texte),
            );
            ui.add_space(6.0);
            for note in notes {
                ui.label(RichText::new(format!("• {note}")).color(theme.texte));
            }
            if let Some(raison) = raison {
                ui.add_space(4.0);
                ui.label(RichText::new(format!("Raison : {raison}.")).color(theme.texte_secondaire));
            }
            ui.add_space(10.0);
            if self.confirmer {
                ui.label(
                    RichText::new("Le texte non enregistré sera perdu. Fermer quand même ?")
                        .color(theme.erreur),
                );
                ui.horizontal(|ui| {
                    if ui.button("Fermer sans enregistrer").clicked() {
                        choix = Some(Choix::Abandonner);
                    }
                    if ui.button("Annuler").clicked() {
                        self.confirmer = false;
                    }
                });
            } else {
                ui.horizontal(|ui| {
                    if ui.button("Réessayer").clicked() {
                        choix = Some(Choix::Reessayer);
                    }
                    if ui.button("Fermer sans enregistrer…").clicked() {
                        self.confirmer = true;
                    }
                    if ui.button("Annuler").clicked() {
                        choix = Some(Choix::Annuler);
                    }
                });
            }
        });
        choix
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tout_ecrit_la_fenetre_se_ferme() {
        assert_eq!(decider(false, false, Duration::ZERO), Decision::Fermer);
        assert_eq!(decider(false, false, BORNE * 2), Decision::Fermer);
    }

    #[test]
    fn ecritures_en_cours_attendre_au_plus_la_borne() {
        assert_eq!(decider(true, false, Duration::from_secs(1)), Decision::Attendre);
        assert_eq!(decider(true, false, BORNE), Decision::Demander);
    }

    #[test]
    fn echec_ou_conflit_demander_tout_de_suite() {
        assert_eq!(decider(true, true, Duration::ZERO), Decision::Demander);
    }

    #[test]
    fn deux_parties_reunies() {
        // Rien nulle part : fermer.
        assert_eq!(combiner(&[(false, false), (false, false)]), (false, false));
        // Une partie bloquée, l'autre écrit encore : attendre.
        assert_eq!(combiner(&[(true, true), (true, false)]), (true, false));
        // La seule partie en attente est bloquée : demander.
        assert_eq!(combiner(&[(true, true), (false, false)]), (true, true));
        let (attente, bloquee) = combiner(&[(false, false), (true, true)]);
        assert_eq!(decider(attente, bloquee, Duration::ZERO), Decision::Demander);
    }

    #[test]
    fn reessayer_fait_repartir_l_attente() {
        let t0 = Instant::now();
        let mut f = Fermeture::new(t0);
        f.demandee = true;
        assert_eq!(f.ecoule(t0 + BORNE), BORNE);
        f.repartir(t0 + BORNE);
        assert!(!f.demandee);
        assert_eq!(f.ecoule(t0 + BORNE), Duration::ZERO);
    }
}
