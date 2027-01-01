//! Notes protégées en mode rapide (FR-043) : déverrouiller pour la session, reverrouiller.
//!
//! - Onglet d'une note verrouillée : le formulaire commun aux deux modes
//!   ([`crate::coffres_ui::deverrouillage`], D-042) ; la clé va dans le trousseau unique du
//!   processus (partagé avec le fil d'écriture, qui chiffre donc les écritures de la note) ;
//!   rien n'est jamais écrit du verrou (`LockInfo.biometric` et le reste sont intacts).
//! - Reverrouillage : « Verrouiller tout » (Fichier, sans raccourci, D-030) ; après
//!   `config.reverrouillageMinutes` sans activité (0 = jamais) ; dès qu'on quitte l'onglet si le
//!   verrou a `autoRelock` ; à la fermeture de l'application (rien n'est gardé). Le texte en
//!   attente part d'abord au fil d'écriture : la fermeture du coffre passe **après** dans la même
//!   file (`Demande::Verrouiller`), jamais de texte perdu.

use std::time::Instant;

use egui::Ui;
use note36_core::magasin::Magasin;
use note36_core::rapide::VersionRapide;
use zeroize::{Zeroize, Zeroizing};

#[cfg(test)]
pub use crate::coffres_ui::deverrouillage::MOT_DE_PASSE_INCORRECT;
pub use crate::coffres_ui::deverrouillage::{Deverrouillage, porteur_de};
use crate::coffres_ui::{self, deverrouillage};

use super::Onglet;
use super::ecrivain::Demande;
use super::session::{Contenu, SessionRapide};
use crate::theme::Theme;

impl SessionRapide {
    /// Lance la vérification de `mot_de_passe` pour la note `id` (son porteur) sur un fil à part.
    /// Rend faux si la note n'est pas protégée ou si une vérification est déjà en cours.
    pub fn deverrouiller(&mut self, magasin: &Magasin, id: &str, mot_de_passe: Zeroizing<String>) -> bool {
        if self.deverrouillage.en_cours() {
            return false;
        }
        let Ok(base) = magasin.lire() else { return false };
        let Some(porteur) = deverrouillage::porteur_dans(&base, id).cloned() else {
            return false;
        };
        let reveil = std::sync::Arc::clone(&self.reveil);
        self.deverrouillage
            .lancer(&self.magasin, &self.trousseau, porteur, mot_de_passe, move || {
                if let Ok(reveil) = reveil.lock() {
                    reveil();
                }
            })
    }

    /// À chaque image : résultat de la dérivation, reverrouillage en quittant un onglet
    /// (`autoRelock`) ou après l'inactivité réglée.
    pub(super) fn suivre_protection(&mut self, magasin: &Magasin, maintenant: Instant) {
        if self.deverrouillage.suivre() {
            self.recharger_deverrouillees(magasin);
        }
        // `autoRelock` : le coffre de la note quittée se referme.
        let actif = self.onglets.id_actif().map(str::to_owned);
        if actif != self.onglet_precedent {
            if let Some(quitte) = self.onglet_precedent.take()
                && let Ok(base) = magasin.lire()
                && let Some(p) = base.iter().find(|i| i.id == quitte).and_then(porteur_de)
                && base
                    .iter()
                    .find(|i| i.id == p)
                    .and_then(|i| i.lock.as_ref())
                    .is_some_and(|l| l.auto_relock)
                && self.trousseau.est_ouvert(p)
            {
                self.verrouiller(Some(p.to_owned()));
            }
            self.onglet_precedent = actif;
            self.deverrouillage.changer_d_element();
        }
        // Inactivité.
        if self.reverrouillage_du(maintenant) {
            self.derniere_activite = maintenant;
            self.verrouiller(None);
        }
        // Onglet encore occupé quand son coffre s'est refermé, et qui n'a finalement rien à écrire
        // (image refusée, « Enregistrer sous » abandonné) : il se reverrouille maintenant.
        if self.onglets.tous().iter().any(|o| {
            o.protege && !o.contenu.verrouille && !o.contenu.occupe() && self.coffre_ferme(&o.contenu)
        }) {
            self.noter_verrouillage(magasin);
        }
    }

    /// Temps restant avant le reverrouillage pour inactivité (rien d'ouvert ou jamais : `None`).
    pub fn reste_avant_reverrouillage(&self, maintenant: Instant) -> Option<std::time::Duration> {
        coffres_ui::reste_avant_reverrouillage(
            self.reverrouillage_minutes,
            self.derniere_activite,
            maintenant,
            &self.trousseau,
        )
    }

    /// Le délai d'inactivité est-il dépassé, avec un coffre encore ouvert ?
    fn reverrouillage_du(&self, maintenant: Instant) -> bool {
        coffres_ui::reverrouillage_du(
            self.reverrouillage_minutes,
            self.derniere_activite,
            maintenant,
            &self.trousseau,
        )
    }

    /// Une action de l'utilisateur (clavier, souris) : le délai d'inactivité repart, sauf s'il est
    /// déjà dépassé (geste qui réveille le PC) : [`Self::suivre_protection`] referme d'abord les
    /// coffres.
    pub fn noter_activite(&mut self, maintenant: Instant) {
        if !self.reverrouillage_du(maintenant) {
            self.derniere_activite = maintenant;
        }
    }

    /// Fichier > Verrouiller tout (`None`) ou un seul coffre : le texte en attente part d'abord
    /// à l'écriture, puis la fermeture, dans la même file.
    pub fn verrouiller(&mut self, porteur: Option<String>) {
        self.tout_enregistrer();
        self.ecrivain.envoyer(Demande::Verrouiller { porteur });
    }

    /// Y a-t-il un coffre ouvert ?
    #[cfg(test)]
    pub fn coffre_ouvert(&self) -> bool {
        !self.trousseau.ids_ouverts().is_empty()
    }

    /// Réponse du fil : coffres refermés. Les onglets de notes protégées dont tout le texte est
    /// écrit redeviennent verrouillés ; un onglet avec du texte encore à écrire le garde (son
    /// écriture échouera et le signalera : déverrouiller de nouveau pour l'enregistrer).
    pub(crate) fn noter_verrouillage(&mut self, magasin: &Magasin) {
        let Ok(base) = magasin.lire() else { return };
        for onglet in self.onglets.tous_mut() {
            if onglet.contenu.verrouille || onglet.contenu.occupe() {
                continue;
            }
            if let Some(item) = base.iter().find(|i| i.id == onglet.id)
                && item.est_protege()
                && self.trousseau.est_verrouille(item)
            {
                let ancien = std::mem::replace(&mut onglet.contenu, Contenu::depuis(item, &self.trousseau));
                effacer_texte(ancien);
            }
        }
    }

    /// D-048 : la note de l'onglet est protégée et son coffre s'est refermé — l'onglet, qui garde du
    /// texte non écrit en mémoire, est recouvert par le formulaire de déverrouillage. Note supprimée
    /// ailleurs, ou notes illisibles pour l'instant (clé USB retirée) : d'après le dernier coffre
    /// connu de l'onglet.
    pub(super) fn recouverte(&self, magasin: &Magasin, onglet: &Onglet<Contenu>) -> bool {
        let base = magasin.lire().ok();
        match base.as_ref().and_then(|b| b.iter().find(|i| i.id == onglet.id)) {
            Some(i) => i.est_protege() && self.trousseau.est_verrouille(i),
            None => self.coffre_ferme(&onglet.contenu),
        }
    }

    /// Le dernier coffre connu de la note est-il fermé ?
    fn coffre_ferme(&self, contenu: &Contenu) -> bool {
        contenu
            .porteur
            .as_deref()
            .is_some_and(|p| !self.trousseau.est_ouvert(p))
    }

    /// Après un déverrouillage : les onglets verrouillés dont le coffre est maintenant ouvert
    /// sont relus, éditables ; le texte resté non écrit pendant le verrouillage (D-048) part
    /// tout de suite, chiffré.
    pub(super) fn recharger_deverrouillees(&mut self, magasin: &Magasin) {
        let Ok(base) = magasin.lire() else { return };
        for onglet in self.onglets.tous_mut() {
            if !onglet.contenu.verrouille {
                // Nouvel essai sans attendre les 5 s qui suivent un échec.
                onglet.contenu.echec = None;
                continue;
            }
            if let Some(item) = base.iter().find(|i| i.id == onglet.id)
                && VersionRapide::de(item, &self.trousseau).is_some()
            {
                onglet.contenu = Contenu::depuis(item, &self.trousseau);
            }
        }
        self.deverrouillage.effacer_saisie();
    }

    /// Dessine le formulaire de déverrouillage de l'onglet actif (note verrouillée).
    pub(super) fn afficher_deverrouillage(&mut self, ui: &mut Ui, magasin: &Magasin, theme: &Theme) {
        let Some(onglet) = self.onglets.actif() else {
            return;
        };
        let mut id = onglet.id.clone();
        let phrase = match magasin.lire() {
            Ok(base) => {
                // Note supprimée ailleurs : le formulaire de son dossier protégé ; son propre
                // coffre est parti avec elle, seul le bandeau reste.
                if !base.iter().any(|i| i.id == id) {
                    match &onglet.contenu.porteur {
                        Some(p) if base.iter().any(|i| &i.id == p) => id = p.clone(),
                        _ => return,
                    }
                }
                deverrouillage::phrase(&base, &id, "note")
            }
            Err(_) => "Note protégée par un mot de passe.".to_owned(),
        };
        if let Some(mot_de_passe) = self.deverrouillage.formulaire(ui, theme, &id, &phrase) {
            self.deverrouiller(magasin, &id, mot_de_passe);
        }
    }
}

/// Met à zéro, au mieux, le texte déchiffré d'un onglet qui se reverrouille : les blocs du
/// document sont repris et leur texte écrasé avant d'être libérés. Restent hors d'atteinte sans
/// `unsafe` : l'historique d'annulation de la zone (privé à `redaction`, qui ne le range pas pour
/// une note protégée) et les mises en page gardées en cache par egui, libérés sans mise à zéro.
pub(super) fn effacer_texte(mut contenu: Contenu) {
    contenu.redaction.signaler_note_protegee(true);
    let doc = std::mem::replace(
        &mut contenu.redaction.edition.doc,
        note36_core::lignes::Document::depuis_blocs(Vec::new()),
    );
    for mut bloc in doc.en_blocs() {
        bloc.text.zeroize();
    }
}
