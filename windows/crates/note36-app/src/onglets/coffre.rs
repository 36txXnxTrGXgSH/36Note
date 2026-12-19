//! Poser, changer ou retirer un mot de passe en mode rapide (FR-066) : la fenêtre et
//! l'opération sont communes aux deux modes ([`crate::coffres_ui::fenetre`], D-042) ; ici, leur
//! branchement sur la session (trousseau partagé, fil d'écriture, onglets relus).

use note36_core::magasin::Magasin;

pub use crate::coffres_ui::fenetre::*;

use super::ecrivain::Demande;
use super::session::{Contenu, SessionRapide};
use crate::theme::Theme;

impl SessionRapide {
    /// Ouvre la fenêtre de protection pour l'élément `id` (note ou dossier).
    pub fn demander_coffre(&mut self, magasin: &Magasin, genre: Genre, id: &str) {
        let Ok(base) = magasin.lire() else { return };
        if let Some(ecran) = EcranCoffre::pour(&base, genre, id, self.trousseau.est_ouvert(id)) {
            self.coffre = ecran;
        }
    }

    /// Envoie l'opération au fil d'écriture, après les écritures en attente.
    pub fn envoyer_coffre(&mut self, operation: OperationCoffre) {
        self.tout_enregistrer();
        self.ecrivain.envoyer(Demande::Coffre(operation));
    }

    /// Dessine la fenêtre de protection et envoie l'opération validée.
    pub fn afficher_coffre(&mut self, ctx: &egui::Context, theme: &Theme) {
        if !self.coffre.est_ouvert() {
            return;
        }
        if let Some(operation) = self.coffre.afficher(ctx, theme) {
            self.envoyer_coffre(operation);
        }
    }

    /// Réponse du fil : fenêtre fermée et onglets relus (protégés ou en clair), ou refus montré.
    pub(super) fn noter_coffre(&mut self, magasin: &Magasin, genre: Genre, issue: Result<(), String>) {
        if let Some(message) = self.coffre.noter_reponse(genre, issue) {
            self.erreur = Some(message);
            self.rafraichir(magasin);
            // Les onglets sans texte en attente repartent de la version écrite.
            if let Ok(base) = magasin.lire() {
                for onglet in self.onglets.tous_mut() {
                    if !onglet.contenu.non_ecrit()
                        && let Some(item) = base.iter().find(|i| i.id == onglet.id)
                    {
                        onglet.contenu = Contenu::depuis(item, &self.trousseau);
                    }
                }
            }
        }
    }
}
