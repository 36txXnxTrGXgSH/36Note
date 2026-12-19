//! Notes temporaires du mode rapide (FR-044).
//!
//! - Purge : `Operations::purger_expirees` par le fil d'écriture, au lancement puis toutes les
//!   [`INTERVALLE_PURGE`] ; définitive, sans corbeille (D-010). Les onglets des éléments retirés
//!   se ferment (sans « Rouvrir ») et un bandeau dit « 2 notes temporaires ont expiré ». Un
//!   onglet dont la note est échue n'écrit plus rien dès la demande de purge (sinon son texte
//!   en attente recréerait la note, FR-039).
//! - Fichier > Note temporaire… : 1 heure, 1 jour, 1 semaine, 1 mois (même jour du mois
//!   suivant), date et heure choisies (`jj/mm/aaaa hh:mm`), « Rendre permanente ».
//! - Onglet d'une note temporaire : ⏳, infobulle « Expire le 14/12/2026 à 09:00 » ; bandeau
//!   [`AVERTISSEMENT_MS`] avant l'échéance d'une note ouverte.
//! - Dates à l'heure du poste, comme F5 (`crate::fuseau`, FR-093).

use std::time::{Duration, Instant};

use egui::{Align2, Frame, Id, Key, RichText, Vec2};
use note36_core::dates::{DateLocale, Fuseau, date_civile, jours_depuis_civil};
use note36_core::magasin::Magasin;

use super::ecrivain::Demande;
use super::enregistrement::bandeau;
use super::session::SessionRapide;
use crate::theme::Theme;

/// Intervalle entre deux purges.
pub const INTERVALLE_PURGE: Duration = Duration::from_secs(60);
/// Avance du bandeau d'avertissement sur l'échéance d'une note ouverte.
pub const AVERTISSEMENT_MS: i64 = 5 * 60_000;

const MS_PAR_MINUTE: i64 = 60_000;
const MS_PAR_HEURE: i64 = 3_600_000;
const MS_PAR_JOUR: i64 = 86_400_000;

/// Fuseau des échéances : celui du poste (FR-093).
fn fuseau() -> Fuseau {
    crate::fuseau::du_poste()
}

/// Durées proposées.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Duree {
    Heure,
    Jour,
    Semaine,
    Mois,
}

impl Duree {
    pub const TOUTES: [Duree; 4] = [Duree::Heure, Duree::Jour, Duree::Semaine, Duree::Mois];

    pub fn nom(self) -> &'static str {
        match self {
            Duree::Heure => "1 heure",
            Duree::Jour => "1 jour",
            Duree::Semaine => "1 semaine",
            Duree::Mois => "1 mois",
        }
    }

    /// Échéance à partir de `maintenant` (epoch ms).
    pub fn echeance(self, maintenant: i64) -> i64 {
        match self {
            Duree::Heure => maintenant + MS_PAR_HEURE,
            Duree::Jour => maintenant + MS_PAR_JOUR,
            Duree::Semaine => maintenant + 7 * MS_PAR_JOUR,
            Duree::Mois => un_mois_plus_tard(maintenant),
        }
    }
}

/// Même jour et même heure locale le mois suivant ; le 31 janvier donne le 28 (ou 29) février.
pub fn un_mois_plus_tard(ms: i64) -> i64 {
    let d = DateLocale::depuis_epoch_ms(ms, fuseau());
    let (annee, mois) = if d.mois == 12 {
        (d.annee + 1, 1)
    } else {
        (d.annee, d.mois + 1)
    };
    let (annee_suivante, mois_suivant) = if mois == 12 {
        (annee + 1, 1)
    } else {
        (annee, mois + 1)
    };
    let jours_du_mois =
        jours_depuis_civil(annee_suivante, mois_suivant, 1) - jours_depuis_civil(annee, mois, 1);
    let jour = i64::from(d.jour).min(jours_du_mois);
    depuis_locale(annee, mois, u32::try_from(jour).unwrap_or(28), d.heure, d.minute)
        + ms.rem_euclid(MS_PAR_MINUTE)
}

/// Instant (epoch ms) d'une date et heure locales du poste.
fn depuis_locale(annee: i64, mois: u32, jour: u32, heure: u32, minute: u32) -> i64 {
    let local = jours_depuis_civil(annee, mois, jour) * MS_PAR_JOUR
        + i64::from(heure) * MS_PAR_HEURE
        + i64::from(minute) * MS_PAR_MINUTE;
    // Le décalage dépend de l'instant cherché : un premier essai à l'heure d'hiver suffit à le
    // trouver (le changement d'heure a lieu la nuit).
    local - fuseau().decalage_ms(local - MS_PAR_HEURE)
}

/// Lit `jj/mm/aaaa hh:mm` (heure du poste) ; `None` si la date n'existe pas.
pub fn lire_date_heure(texte: &str) -> Option<i64> {
    let (date, heure) = texte.trim().split_once(char::is_whitespace)?;
    let mut d = date.split('/').map(|p| p.trim().parse::<u32>().ok());
    let (jour, mois, annee) = (d.next()??, d.next()??, d.next()??);
    if d.next().is_some() {
        return None;
    }
    let (h, m) = heure.trim().split_once(':')?;
    let (h, m) = (h.trim().parse::<u32>().ok()?, m.trim().parse::<u32>().ok()?);
    if !(1..=12).contains(&mois) || jour == 0 || h > 23 || m > 59 || !(1970..=9999).contains(&annee) {
        return None;
    }
    let annee = i64::from(annee);
    // Jour hors du mois (31/02) : refusé plutôt que reporté.
    if date_civile(jours_depuis_civil(annee, mois, jour)) != (annee, mois, jour) {
        return None;
    }
    Some(depuis_locale(annee, mois, jour, h, m))
}

/// `jj/mm/aaaa hh:mm` d'un instant.
pub fn date_heure(ms: i64) -> String {
    DateLocale::depuis_epoch_ms(ms, fuseau()).jour_et_heure()
}

/// « Expire le 14/12/2026 à 09:00 ».
pub fn libelle_expiration(ms: i64) -> String {
    let d = DateLocale::depuis_epoch_ms(ms, fuseau());
    format!(
        "Expire le {:02}/{:02}/{:04} à {:02}:{:02}",
        d.jour, d.mois, d.annee, d.heure, d.minute
    )
}

/// « 1 note temporaire a expiré. », « 2 notes temporaires ont expiré. »
pub fn avis_expirees(n: usize) -> String {
    if n == 1 {
        "1 note temporaire a expiré.".to_owned()
    } else {
        format!("{n} notes temporaires ont expiré.")
    }
}

/// Fenêtre « Note temporaire ».
#[derive(Debug, Default)]
pub struct EcranTemporaire {
    /// Note visée : id, titre affiché, échéance actuelle.
    note: Option<(String, String, Option<i64>)>,
    saisie: String,
    erreur: Option<String>,
}

impl EcranTemporaire {
    pub fn ouvrir(&mut self, id: &str, titre: &str, actuelle: Option<i64>, maintenant: i64) {
        *self = Self {
            note: Some((id.to_owned(), titre.to_owned(), actuelle)),
            saisie: date_heure(actuelle.unwrap_or_else(|| Duree::Jour.echeance(maintenant))),
            erreur: None,
        };
    }

    pub fn est_ouvert(&self) -> bool {
        self.note.is_some()
    }

    /// Dessine la fenêtre ; rend la note et sa nouvelle échéance (`None` : permanente).
    pub fn afficher(
        &mut self,
        ctx: &egui::Context,
        theme: &Theme,
        maintenant: i64,
    ) -> Option<(String, Option<i64>)> {
        let (id, titre, actuelle) = self.note.clone()?;
        let mut choix: Option<Option<i64>> = None;
        let mut ouverte = !ctx.input(|i| i.key_pressed(Key::Escape));
        egui::Window::new("Note temporaire")
            .id(Id::new("note-temporaire"))
            .open(&mut ouverte)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .frame(
                Frame::window(&ctx.style())
                    .fill(theme.fond_panneau)
                    .stroke(egui::Stroke::new(1.0_f32, theme.bordure)),
            )
            .show(ctx, |ui| {
                ui.label(RichText::new(format!("« {titre} »")).strong().color(theme.texte));
                ui.label(
                    RichText::new(match actuelle {
                        Some(e) => libelle_expiration(e),
                        None => "Note permanente".to_owned(),
                    })
                    .color(theme.texte_secondaire),
                );
                ui.add_space(6.0);
                ui.label(
                    RichText::new("À l’échéance, la note est supprimée définitivement.")
                        .color(theme.texte_attenue),
                );
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    for duree in Duree::TOUTES {
                        if ui.button(duree.nom()).clicked() {
                            choix = Some(Some(duree.echeance(maintenant)));
                        }
                    }
                });
                ui.horizontal(|ui| {
                    let champ = ui.add(
                        egui::TextEdit::singleline(&mut self.saisie)
                            .hint_text("jj/mm/aaaa hh:mm")
                            .desired_width(140.0),
                    );
                    let entree = champ.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                    if ui.button("Choisir cette date").clicked() || entree {
                        match lire_date_heure(&self.saisie) {
                            Some(e) if e > maintenant => choix = Some(Some(e)),
                            Some(_) => self.erreur = Some("Choisissez une date à venir.".to_owned()),
                            None => {
                                self.erreur =
                                    Some("Date attendue sous la forme jj/mm/aaaa hh:mm.".to_owned());
                            }
                        }
                    }
                });
                if let Some(e) = &self.erreur {
                    ui.label(RichText::new(e).color(theme.erreur));
                }
                ui.add_space(6.0);
                if ui
                    .add_enabled(actuelle.is_some(), egui::Button::new("Rendre permanente"))
                    .clicked()
                {
                    choix = Some(None);
                }
            });
        if choix.is_some() || !ouverte {
            *self = Self::default();
        }
        choix.map(|e| (id, e))
    }
}

impl SessionRapide {
    /// Fichier > Note temporaire… sur la note active.
    pub fn ouvrir_note_temporaire(&mut self, maintenant: i64) {
        if let Some(o) = self.onglets.actif() {
            let titre = super::barre::libelle(&o.contenu.titre(&o.titre), false).0;
            let (id, expire) = (o.id.clone(), o.expire);
            self.temporaire.ouvrir(&id, &titre, expire, maintenant);
        }
    }

    /// Dessine la fenêtre « Note temporaire » et envoie l'échéance choisie au fil d'écriture.
    pub fn afficher_note_temporaire(&mut self, ctx: &egui::Context, theme: &Theme, maintenant: i64) {
        if !self.temporaire.est_ouvert() {
            return;
        }
        if let Some((id, expiration)) = self.temporaire.afficher(ctx, theme, maintenant) {
            self.definir_expiration(id, expiration);
        }
    }

    /// Rend la note temporaire (`Some`) ou permanente (`None`), par le fil d'écriture.
    pub fn definir_expiration(&mut self, id: String, expiration: Option<i64>) {
        self.ecrivain.envoyer(Demande::Expiration { id, expiration });
    }

    /// Purge au lancement puis toutes les minutes. Les onglets des notes échues n'écrivent plus.
    pub fn suivre_temporaires(&mut self, maintenant: Instant, maintenant_ms: i64) {
        if self
            .derniere_purge
            .is_some_and(|d| maintenant.saturating_duration_since(d) < INTERVALLE_PURGE)
        {
            return;
        }
        self.derniere_purge = Some(maintenant);
        for onglet in self.onglets.tous_mut() {
            if onglet.expire.is_some_and(|e| e <= maintenant_ms) && !onglet.contenu.supprimee {
                onglet.contenu.supprimee = true;
                self.marquees_echues.push(onglet.id.clone());
            }
        }
        self.ecrivain.envoyer(Demande::PurgerExpirees {
            maintenant: maintenant_ms,
        });
    }

    /// Temps avant la prochaine purge (réveil de l'interface).
    pub fn reste_avant_purge(&self, maintenant: Instant) -> Duration {
        self.derniere_purge.map_or(Duration::ZERO, |d| {
            INTERVALLE_PURGE.saturating_sub(maintenant.saturating_duration_since(d))
        })
    }

    /// Réponse de la purge : onglets des éléments retirés fermés, bandeau.
    pub(super) fn noter_purge(&mut self, magasin: &Magasin, issue: Result<(Vec<String>, usize), String>) {
        let retires = match issue {
            Ok((ids, notes)) => {
                if notes > 0 {
                    self.avis_expiration = Some(avis_expirees(notes));
                }
                ids
            }
            Err(raison) => {
                eprintln!("36note : notes temporaires non purgées : {raison}");
                Vec::new()
            }
        };
        for id in &retires {
            if let Some(i) = self.onglets.position(id)
                && let Some(onglet) = self.onglets.fermer(i)
            {
                self.images
                    .liberer(super::session::proprietaire_images(&onglet.id));
            }
        }
        // Une note marquée échue mais restée (échéance repoussée ailleurs entre-temps, purge
        // impossible) écrit de nouveau.
        for id in std::mem::take(&mut self.marquees_echues) {
            if let Some(i) = self.onglets.position(&id) {
                self.onglets.tous_mut()[i].contenu.supprimee = false;
            }
        }
        if !retires.is_empty() {
            self.rafraichir(magasin);
        }
    }

    /// Réponse du fil : échéance changée (relue) ou refus montré.
    pub(super) fn noter_expiration(&mut self, magasin: &Magasin, id: &str, issue: Result<(), String>) {
        match issue {
            Ok(()) => {
                self.rafraichir(magasin);
                if let Some(p) = self.marquees_echues.iter().position(|m| m == id)
                    && let Some(i) = self.onglets.position(id)
                {
                    self.marquees_echues.remove(p);
                    self.onglets.tous_mut()[i].contenu.supprimee = false;
                }
            }
            Err(raison) => self.erreur = Some(format!("Échéance non enregistrée : {raison}")),
        }
    }

    /// Bandeaux : notes expirées (jusqu'à « OK »), échéance proche d'une note ouverte.
    pub(super) fn bandeaux_temporaires(&mut self, ui: &mut egui::Ui, theme: &Theme, maintenant: i64) {
        if let Some(avis) = self.avis_expiration.clone() {
            let mut fermer = false;
            bandeau(ui, theme.fond_barre_etat, |ui| {
                ui.label(RichText::new(avis).color(theme.texte));
                fermer = ui.button("OK").clicked();
            });
            if fermer {
                self.avis_expiration = None;
            }
        }
        for onglet in self.onglets.tous() {
            if let Some(e) = onglet.expire
                && e > maintenant
                && e - maintenant <= AVERTISSEMENT_MS
            {
                let titre = super::barre::libelle(&onglet.contenu.titre(&onglet.titre), false).0;
                let minutes = (e - maintenant + MS_PAR_MINUTE - 1) / MS_PAR_MINUTE;
                bandeau(ui, theme.fond_barre_etat, |ui| {
                    ui.label(
                        RichText::new(format!(
                            "⏳ « {titre} » expire dans {minutes} min et sera supprimée définitivement."
                        ))
                        .color(theme.texte),
                    );
                });
            }
        }
    }

    /// Bandeau « notes temporaires expirées » en cours (tests).
    #[cfg(test)]
    pub fn avis_expiration(&self) -> Option<&str> {
        self.avis_expiration.as_deref()
    }
}
