//! Déverrouiller un coffre pour la session (FR-043), commun aux deux modes (D-042).
//!
//! - Formulaire : cadenas, phrase qui nomme le **porteur** du verrou (l'élément lui-même ou son
//!   dossier), champ mot de passe masqué, « Déverrouiller » (ou Entrée). La dérivation (PBKDF2,
//!   compatible Android : `Trousseau::deverrouiller`) tourne sur un fil à part, avec un
//!   indicateur d'attente ; mauvais mot de passe → « Mot de passe incorrect ».
//! - Le mot de passe saisi vit dans un `Zeroizing<String>` : effacé dès qu'il part au fil de
//!   dérivation (qui l'efface après usage), à chaque changement d'élément ou de formulaire ;
//!   l'état interne du champ egui (historique d'annulation) est retiré. Jamais écrit ni
//!   journalisé.
//! - La clé reste **en mémoire seulement**, dans le trousseau unique du processus, partagé par
//!   les deux modes et leurs fils d'écriture.

use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, TryRecvError};

use egui::{Id, Key, RichText, Ui};
use note36_core::magasin::Magasin;
use note36_core::modele::Item;
use note36_core::traces;
use note36_core::trousseau::{ErreurAcces, Trousseau};
use zeroize::{Zeroize, Zeroizing};

use crate::theme::Theme;

/// Message d'un mauvais mot de passe.
pub const MOT_DE_PASSE_INCORRECT: &str = "Mot de passe incorrect";

/// Porteur du verrou d'un élément : lui-même s'il porte un `lock`, sinon son `lockOwnerId`.
pub fn porteur_de(item: &Item) -> Option<&str> {
    if item.lock.is_some() {
        Some(item.id.as_str())
    } else {
        item.lock_owner_id.as_deref()
    }
}

/// Le porteur de l'élément `id` dans `base` (l'élément entier).
pub fn porteur_dans<'a>(base: &'a [Item], id: &str) -> Option<&'a Item> {
    let p = base.iter().find(|i| i.id == id).and_then(porteur_de)?;
    base.iter().find(|i| i.id == p)
}

/// Formulaire de déverrouillage (un seul à la fois : celui de l'élément montré).
#[derive(Default)]
pub struct Deverrouillage {
    /// Mot de passe en cours de saisie, effacé de la mémoire à chaque remise à zéro.
    pub(crate) saisie: Zeroizing<String>,
    /// Élément pour lequel le formulaire est affiché.
    pub(crate) note: Option<String>,
    /// Dérivation en cours sur un fil à part.
    pub(crate) en_cours: Option<Receiver<Result<(), ErreurAcces>>>,
    pub erreur: Option<String>,
}

impl std::fmt::Debug for Deverrouillage {
    /// Jamais le mot de passe.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Deverrouillage")
            .field("note", &self.note)
            .field("en_cours", &self.en_cours.is_some())
            .field("erreur", &self.erreur)
            .finish_non_exhaustive()
    }
}

/// Identifiant egui du champ mot de passe (son état est retiré après usage).
fn id_champ(note: &str) -> Id {
    Id::new(("mot-de-passe", note))
}

impl Deverrouillage {
    /// Efface la saisie (le contenu est mis à zéro avant d'être libéré).
    pub fn effacer_saisie(&mut self) {
        self.saisie.zeroize();
        self.saisie = Zeroizing::new(String::new());
    }

    /// Dérivation en cours ?
    pub fn en_cours(&self) -> bool {
        self.en_cours.is_some()
    }

    /// La saisie est-elle vide (tests : effacée après usage) ?
    #[cfg(test)]
    pub fn saisie_vide(&self) -> bool {
        self.saisie.is_empty()
    }

    /// Lance la dérivation pour `porteur` sur un fil à part ; `reveil` est appelé quand elle a
    /// répondu. Faux si une dérivation est déjà en cours ou si le fil n'a pas pu partir.
    pub fn lancer(
        &mut self,
        magasin: &Arc<Magasin>,
        trousseau: &Arc<Trousseau>,
        porteur: Item,
        mot_de_passe: Zeroizing<String>,
        reveil: impl FnOnce() + Send + 'static,
    ) -> bool {
        if self.en_cours() {
            return false;
        }
        let (envoi, reponse) = mpsc::channel();
        let (magasin, trousseau) = (Arc::clone(magasin), Arc::clone(trousseau));
        let lance = std::thread::Builder::new()
            .name("36note-deverrouillage".to_owned())
            .spawn(move || {
                // `deverrouiller` efface le mot de passe après la dérivation.
                let issue = trousseau.deverrouiller(&porteur, mot_de_passe);
                let ouvert = issue.is_ok();
                let _ = envoi.send(issue);
                reveil();
                // D'anciennes versions en clair ont pu attendre cette clé dans la corbeille.
                if ouvert && let Err(e) = traces::proteger_corbeille(&magasin, &trousseau) {
                    eprintln!("36note : corbeille non protégée : {e}");
                }
            });
        self.erreur = None;
        match lance {
            Ok(_) => {
                self.en_cours = Some(reponse);
                true
            }
            Err(e) => {
                self.erreur = Some(format!("Déverrouillage impossible : {e}"));
                false
            }
        }
    }

    /// Issue de la dérivation, une seule fois : vrai si le coffre vient de s'ouvrir (saisie
    /// effacée) ; un refus est rangé dans `erreur`.
    pub fn suivre(&mut self) -> bool {
        let resultat = match &self.en_cours {
            Some(r) => match r.try_recv() {
                Ok(resultat) => resultat,
                Err(TryRecvError::Empty) => return false,
                Err(TryRecvError::Disconnected) => Err(ErreurAcces::Verrouille),
            },
            None => return false,
        };
        self.en_cours = None;
        match resultat {
            Ok(()) => {
                self.erreur = None;
                self.effacer_saisie();
                true
            }
            Err(ErreurAcces::MotDePasseIncorrect) => {
                self.erreur = Some(MOT_DE_PASSE_INCORRECT.to_owned());
                false
            }
            Err(e) => {
                self.erreur = Some(format!("Déverrouillage impossible : {e}"));
                false
            }
        }
    }

    /// Le formulaire change d'élément : saisie et message effacés.
    pub fn changer_d_element(&mut self) {
        self.effacer_saisie();
        self.erreur = None;
    }

    /// Dessine le formulaire de l'élément `id` avec `phrase` (« « Idées » est protégée par un
    /// mot de passe. ») ; rend le mot de passe validé (saisie vidée, état du champ retiré).
    pub fn formulaire(
        &mut self,
        ui: &mut Ui,
        theme: &Theme,
        id: &str,
        phrase: &str,
    ) -> Option<Zeroizing<String>> {
        if self.note.as_deref() != Some(id) {
            self.effacer_saisie();
            self.note = Some(id.to_owned());
        }
        let attente = self.en_cours();
        let mut valider = false;
        ui.vertical_centered(|ui| {
            ui.add_space(64.0);
            ui.label(RichText::new("🔒").size(32.0).color(theme.texte_secondaire));
            ui.label(RichText::new(phrase).color(theme.texte));
            ui.add_space(8.0);
            let champ = ui.add_enabled(
                !attente,
                egui::TextEdit::singleline(&mut *self.saisie)
                    .id(id_champ(id))
                    .password(true)
                    .hint_text("Mot de passe")
                    .desired_width(240.0),
            );
            if champ.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                valider = true;
            }
            ui.add_space(6.0);
            if attente {
                ui.horizontal(|ui| {
                    ui.add(egui::Spinner::new());
                    ui.label(RichText::new("Vérification…").color(theme.texte_secondaire));
                });
            } else if ui.button("Déverrouiller").clicked() {
                valider = true;
            }
            if let Some(e) = &self.erreur {
                ui.label(RichText::new(e).color(theme.erreur));
            }
        });
        if valider && !attente && !self.saisie.is_empty() {
            let mot_de_passe = std::mem::take(&mut self.saisie);
            // L'état du champ (historique d'annulation) ne garde pas de copie.
            ui.ctx()
                .data_mut(|d| d.remove::<egui::text_edit::TextEditState>(id_champ(id)));
            return Some(mot_de_passe);
        }
        None
    }
}

/// Phrase du formulaire : le porteur est l'élément lui-même, ou le dossier qui le contient.
pub fn phrase(base: &[Item], id: &str, nature: &str) -> String {
    let nom = |titre: &str| crate::onglets::barre::libelle(titre, false).0;
    match porteur_dans(base, id) {
        Some(p) if p.id == id => format!("« {} » est protégée par un mot de passe.", nom(&p.title)),
        Some(p) => format!(
            "Cette {nature} est dans le dossier protégé « {} ».",
            nom(&p.title)
        ),
        None => format!("{} protégée par un mot de passe.", majuscule(nature)),
    }
}

fn majuscule(mot: &str) -> String {
    let mut c = mot.chars();
    match c.next() {
        Some(p) => p.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}
