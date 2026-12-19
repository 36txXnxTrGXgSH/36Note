//! État de la synchronisation publié pour la barre d'outils du mode rapide (FR-109) : la barre
//! (`redaction::barre`) le lit dans le contexte egui et y dépose le clic, comme pour
//! `EtatBarre`, sans dépendre de l'écran de synchronisation.

use egui::{Color32, Context, Id};

/// Ce que montre la barre : pastille, texte, infobulle.
#[derive(Clone, Debug, PartialEq)]
pub struct Indicateur {
    pub pastille: Color32,
    pub texte: String,
    pub infobulle: String,
}

fn id() -> Id {
    Id::new("36note-indicateur-synchro")
}

fn id_clic() -> Id {
    Id::new("36note-indicateur-synchro-clic")
}

/// Publie l'état pour l'image en cours.
pub fn publier(ctx: &Context, indicateur: Indicateur) {
    ctx.data_mut(|d| d.insert_temp(id(), indicateur));
}

/// L'état publié, s'il y en a un.
pub fn lire(ctx: &Context) -> Option<Indicateur> {
    ctx.data(|d| d.get_temp::<Indicateur>(id()))
}

/// La barre signale un clic sur l'état.
pub fn cliquer(ctx: &Context) {
    ctx.data_mut(|d| d.insert_temp(id_clic(), true));
}

/// Prend le clic déposé par la barre (une seule fois).
pub fn prendre_clic(ctx: &Context) -> bool {
    ctx.data_mut(|d| d.remove_temp::<bool>(id_clic()))
        .unwrap_or(false)
}
