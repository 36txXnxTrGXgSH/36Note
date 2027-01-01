//! Protection dans la vue complète (FR-111) : Protéger / Changer / Retirer depuis les menus
//! des colonnes, noms masqués dans un dossier protégé fermé, déplacements refusés vers ou
//! depuis un coffre fermé (D-028).
//!
//! - La fenêtre et l'opération sont celles du mode rapide (`coffres_ui::fenetre`, D-042) ;
//!   l'opération part au fil d'écriture de la vue (`envoyer_coffre`).
//! - Un élément rangé dans un dossier verrouillé (protégé, coffre fermé) n'a pas de nom à
//!   l'écran : onglet de section « • • • », fil d'Ariane, résultats de recherche et menus
//!   n'en montrent rien tant que le coffre n'est pas ouvert, comme sur Android.

use egui::Ui;

use super::{Action, VueComplete};
use crate::coffres_ui::deverrouillage;
use crate::coffres_ui::fenetre::{EcranCoffre, Genre};

/// Ce qu'on montre à la place du nom d'un élément rangé dans un dossier verrouillé.
pub const NOM_MASQUE: &str = "• • •";

/// Protection d'un élément, pour ses menus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Protection {
    /// Aucun mot de passe : « Protéger… ».
    Aucune,
    /// Verrou propre : « Changer… » et « Retirer… ».
    Propre,
    /// Rangé dans un élément protégé : rien à poser ici.
    Heritee,
}

impl VueComplete {
    /// Protection de l'élément `id` (absent : aucune).
    pub(crate) fn protection(&self, id: &str) -> Protection {
        match self.item(id) {
            Some(item) if item.lock.is_some() => Protection::Propre,
            Some(item) if item.est_protege() => Protection::Heritee,
            _ => Protection::Aucune,
        }
    }

    /// Le nom de l'élément est-il caché : il est rangé dans un dossier verrouillé.
    pub(crate) fn nom_masque(&self, id: &str) -> bool {
        self.item(id)
            .and_then(|item| item.parent_id.as_deref())
            .is_some_and(|parent| self.verrouille(parent))
    }

    /// Ouvre la fenêtre de protection pour l'élément `id`.
    pub(super) fn demander_coffre(&mut self, genre: Genre, id: &str) {
        let ouvert = self.trousseau.est_ouvert(id);
        if let Some(ecran) = EcranCoffre::pour(&self.items, genre, id, ouvert) {
            self.coffre = ecran;
        }
    }

    /// Un déplacement de `ids` vers `parent` touche-t-il un coffre fermé : message clair, et
    /// rien n'est envoyé au fil (le cœur le refuserait aussi, D-028).
    pub(super) fn deplacement_permis(&self, ids: &[String], parent: Option<&str>) -> Result<(), String> {
        let ferme = |id: &str| {
            deverrouillage::porteur_dans(&self.items, id).is_some_and(|p| !self.trousseau.est_ouvert(&p.id))
        };
        if parent.is_some_and(ferme) {
            return Err(
                "Déplacement impossible : le dossier d’arrivée est protégé et verrouillé. \
                        Déverrouillez-le d’abord."
                    .to_owned(),
            );
        }
        let depuis_ferme = ids.iter().any(|id| {
            self.item(id)
                .and_then(|item| item.parent_id.as_deref())
                .is_some_and(ferme)
        });
        if depuis_ferme {
            return Err(
                "Déplacement impossible : l’élément est dans un dossier protégé et verrouillé. \
                        Déverrouillez-le d’abord."
                    .to_owned(),
            );
        }
        Ok(())
    }

    /// `id` est rangé dans un coffre (il n'a pas de mot de passe à lui) et `parent` n'est dans
    /// aucun : déplacé là, il ne serait plus protégé.
    pub(super) fn perd_sa_protection(&self, id: &str, parent: Option<&str>) -> bool {
        deverrouillage::porteur_dans(&self.items, id).is_some_and(|p| p.id != id)
            && parent
                .and_then(|p| deverrouillage::porteur_dans(&self.items, p))
                .is_none()
    }
}

/// Entrées Protéger / Changer / Retirer d'un menu contextuel (portefeuille, section, page).
pub(super) fn menu(vue: &mut VueComplete, ui: &mut Ui, id: &str) {
    let mut genre = None;
    match vue.protection(id) {
        Protection::Aucune => {
            if ui.button("Protéger par mot de passe…").clicked() {
                genre = Some(Genre::Proteger);
            }
        }
        Protection::Propre => {
            if ui.button("Changer le mot de passe…").clicked() {
                genre = Some(Genre::Changer);
            }
            if ui.button("Retirer la protection…").clicked() {
                genre = Some(Genre::Retirer);
            }
        }
        Protection::Heritee => {
            ui.add_enabled(false, egui::Button::new("Protéger par mot de passe…"))
                .on_disabled_hover_text("Déjà rangé dans un dossier protégé");
        }
    }
    if let Some(genre) = genre {
        vue.actions.push(Action::Coffre {
            genre,
            id: id.to_owned(),
        });
        ui.close();
    }
}
