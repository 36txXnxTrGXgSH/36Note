//! Organisation dans la vue complète (FR-056) : tri des pages par section, épingler, couleurs
//! des pages, notes temporaires, recherche globale.
//!
//! - Tri : manuel (`Item.position`), alphabétique (collation française), récent
//!   (`derniere_activite`) ; épinglées en tête dans chaque tri (`selection::trier`, appliqué à
//!   chaque rafraîchissement) ; retenu par section dans `config.json` (`vueComplete.tris`). Le
//!   glisser pour réordonner n'existe qu'en tri manuel.
//! - Note temporaire : la fenêtre du mode rapide (`onglets::temporaires::EcranTemporaire`) ;
//!   l'échéance part au fil d'écriture de la vue ; ⏳ devant le titre dans la colonne des pages.
//! - Recherche globale (Ctrl+Maj+F, ☰ > Fichier) : toutes les notes (`recherche::rechercher`,
//!   FR-012), rien de ce qui est rangé sous un coffre fermé ; un clic ouvre la page.

use egui::{Align2, Frame, Id, Key, KeyboardShortcut, Modifiers, RichText, Vec2};
use note36_core::donnees_pc::TriPages;
use note36_core::recherche::{self, Resultat};

use super::ecriture::OperationVue;
use super::selection::{self, cle_portefeuille, cle_section};
use super::{Action, VueComplete, grille_couleurs, maintenant_ms};
use crate::onglets::temporaires::libelle_expiration;
use crate::theme::Theme;

/// Raccourci de la recherche globale.
pub const RACCOURCI_RECHERCHE: KeyboardShortcut =
    KeyboardShortcut::new(Modifiers::COMMAND.plus(Modifiers::SHIFT), Key::F);
/// Nombre maximal de résultats de la recherche globale.
const RESULTATS_GLOBAUX: usize = 200;

/// Fenêtre de la recherche globale.
#[derive(Debug, Default)]
pub(crate) struct RechercheGlobale {
    pub requete: String,
    faite: Option<String>,
    pub resultats: Vec<Resultat>,
    /// Le champ prend le clavier à l'ouverture.
    focus: bool,
}

impl VueComplete {
    /// Tri de la section ouverte.
    pub(crate) fn tri_actuel(&self) -> TriPages {
        self.section()
            .map(|s| selection::tri_de(&self.memoire, &cle_section(s)))
            .unwrap_or_default()
    }

    /// Retient le tri de la section `cle` (le manuel n'est pas écrit).
    pub(super) fn trier(&mut self, cle: String, tri: TriPages) {
        if tri == TriPages::Manuel {
            self.memoire.tris.remove(&cle);
        } else {
            self.memoire.tris.insert(cle, tri.nom().to_owned());
        }
    }

    /// Applique les tris retenus à l'arborescence qui vient d'être calculée.
    pub(super) fn appliquer_tris(&mut self) {
        let (items, index, memoire) = (&self.items, &self.index, &self.memoire);
        for p in &mut self.arbo.portefeuilles {
            for s in &mut p.sections {
                let tri = selection::tri_de(memoire, &cle_section(s));
                selection::trier(&mut s.entrees, tri, items, index);
            }
        }
    }

    /// Ouvre la fenêtre « Note temporaire » pour la page `id`.
    pub(super) fn demander_temporaire(&mut self, id: &str) {
        if let Some(item) = self.item(id) {
            let titre = crate::onglets::barre::libelle(&item.title, false).0;
            let expire = item.expires_at;
            self.temporaire.ouvrir(id, &titre, expire, maintenant_ms());
        }
    }

    /// Ouvre la page `id` où qu'elle soit (recherche globale) : son portefeuille, sa section.
    pub(super) fn ouvrir_page_partout(&mut self, id: &str) -> Result<(), String> {
        let portefeuille = self
            .arbo
            .portefeuilles
            .iter()
            .find(|p| {
                p.sections
                    .iter()
                    .any(|s| selection::contient_page(&s.entrees, id))
            })
            .map(cle_portefeuille)
            .ok_or_else(|| "Cette note n’est plus là.".to_owned())?;
        self.memoire.portefeuille = Some(portefeuille);
        self.choix = selection::choisir(&self.arbo, &self.memoire);
        self.recherche.clear();
        self.choisir_page(id.to_owned());
        self.globale = None;
        Ok(())
    }

    /// Résultats de la recherche globale, recalculés quand la requête change.
    pub(crate) fn chercher_partout(&mut self) {
        let Some(g) = self.globale.as_ref() else {
            return;
        };
        if g.faite.as_deref() == Some(g.requete.as_str()) {
            return;
        }
        let requete = g.requete.clone();
        let resultats = if requete.trim().is_empty() {
            Vec::new()
        } else {
            let options = recherche::Options {
                dans: None,
                limite: 0,
            };
            recherche::rechercher(&self.items, &self.trousseau, &requete, &options)
                .unwrap_or_default()
                .into_iter()
                // Rien de ce qui est rangé sous un coffre fermé (FR-111).
                .filter(|r| !self.nom_masque(&r.id))
                .take(RESULTATS_GLOBAUX)
                .collect()
        };
        if let Some(g) = self.globale.as_mut() {
            g.faite = Some(requete);
            g.resultats = resultats;
        }
    }

    /// Fenêtres de l'organisation : note temporaire, recherche globale.
    pub(super) fn afficher_organisation(&mut self, ctx: &egui::Context, theme: &Theme) {
        if self.temporaire.est_ouvert()
            && let Some((id, expiration)) = self.temporaire.afficher(ctx, theme, maintenant_ms())
        {
            self.ecrire(OperationVue::Expiration { id, expiration });
        }
        if ctx.input_mut(|i| i.consume_shortcut(&RACCOURCI_RECHERCHE)) {
            self.actions.push(Action::RechercheGlobale);
        }
        // « Rechercher « … » dans toutes les notes » du menu clic droit (FR-137).
        if let Some(requete) = crate::redaction::menu_contextuel::prendre_recherche_partout(ctx) {
            self.ouvrir_recherche_globale();
            if let Some(g) = self.globale.as_mut() {
                g.requete = requete;
            }
        }
        self.afficher_recherche_globale(ctx, theme);
    }

    fn afficher_recherche_globale(&mut self, ctx: &egui::Context, theme: &Theme) {
        if self.globale.is_none() {
            return;
        }
        self.chercher_partout();
        let mut ouverte = !ctx.input(|i| i.key_pressed(Key::Escape));
        let mut choisie = None;
        let Some(g) = self.globale.as_mut() else {
            return;
        };
        egui::Window::new("Rechercher dans toutes les notes")
            .id(Id::new("vc-recherche-globale"))
            .open(&mut ouverte)
            .collapsible(false)
            .resizable(true)
            .default_size(Vec2::new(520.0, 420.0))
            .anchor(Align2::CENTER_TOP, Vec2::new(0.0, 80.0))
            .frame(
                Frame::window(&ctx.style())
                    .fill(theme.fond_panneau)
                    .stroke(egui::Stroke::new(1.0_f32, theme.bordure)),
            )
            .show(ctx, |ui| {
                let champ = ui.add(
                    egui::TextEdit::singleline(&mut g.requete)
                        .id(Id::new("vc-recherche-globale-champ"))
                        .hint_text("Titre ou texte…")
                        .desired_width(f32::INFINITY),
                );
                if std::mem::take(&mut g.focus) {
                    champ.request_focus();
                }
                ui.add_space(6.0);
                if !g.requete.trim().is_empty() && g.resultats.is_empty() {
                    ui.label(RichText::new("Aucun résultat.").color(theme.texte_attenue));
                }
                egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                    for r in &g.resultats {
                        let mut titre = RichText::new(&r.titre).size(13.0).color(theme.texte);
                        if r.dans_titre {
                            titre = titre.strong();
                        }
                        let reponse = ui
                            .vertical(|ui| {
                                ui.add(egui::Label::new(titre).truncate().selectable(false));
                                if !r.chemin.is_empty() {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(r.chemin.join(" › "))
                                                .size(11.0)
                                                .color(theme.texte_secondaire),
                                        )
                                        .truncate()
                                        .selectable(false),
                                    );
                                }
                                if let Some(extrait) = &r.extrait {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(extrait).size(11.0).color(theme.texte_attenue),
                                        )
                                        .truncate()
                                        .selectable(false),
                                    );
                                }
                            })
                            .response
                            .interact(egui::Sense::click());
                        if reponse.hovered() {
                            ui.painter().rect_stroke(
                                reponse.rect.expand(2.0),
                                egui::CornerRadius::same(4),
                                egui::Stroke::new(1.0_f32, theme.accent),
                                egui::StrokeKind::Outside,
                            );
                        }
                        if reponse.clicked() {
                            choisie = Some(r.id.clone());
                        }
                        ui.add_space(4.0);
                    }
                });
            });
        if let Some(id) = choisie {
            self.actions.push(Action::OuvrirPage(id));
        } else if !ouverte {
            self.globale = None;
        }
    }

    /// Ouvre la recherche globale (champ au clavier).
    pub(super) fn ouvrir_recherche_globale(&mut self) {
        let g = self.globale.get_or_insert_with(RechercheGlobale::default);
        g.focus = true;
    }
}

/// Entrées du menu d'une page : épingler, couleur, note temporaire.
pub(super) fn menu_de_page(vue: &mut VueComplete, ui: &mut egui::Ui, id: &str) -> Option<Action> {
    let (epingle, couleur, expire) = vue
        .item(id)
        .map(|i| (i.pinned, i.color_index, i.expires_at))
        .unwrap_or_default();
    let mut action = None;
    let libelle = if epingle { "Désépingler" } else { "Épingler" };
    if ui.button(libelle).clicked() {
        action = Some(Action::Epingler {
            id: id.to_owned(),
            epingle: !epingle,
        });
    }
    ui.menu_button("Couleur", |ui| {
        if let Some(c) = grille_couleurs(ui, couleur) {
            action = Some(Action::Colorer {
                id: id.to_owned(),
                couleur: c,
            });
        }
    });
    let temporaire = ui.button("Note temporaire…");
    let temporaire = match expire {
        Some(e) => temporaire.on_hover_text(libelle_expiration(e)),
        None => temporaire,
    };
    if temporaire.clicked() {
        action = Some(Action::DemanderTemporaire(id.to_owned()));
    }
    action
}

/// Choix du tri, en tête de la colonne des pages.
pub(super) fn choix_du_tri(vue: &mut VueComplete, ui: &mut egui::Ui, theme: &Theme) {
    let Some(cle) = vue.section().map(cle_section) else {
        return;
    };
    let actuel = vue.tri_actuel();
    ui.menu_button(
        RichText::new(format!("Tri : {}", actuel.libelle()))
            .size(12.0)
            .color(theme.texte_secondaire),
        |ui| {
            for tri in TriPages::TOUS {
                if ui.radio(tri == actuel, tri.libelle()).clicked() {
                    vue.actions.push(Action::Trier {
                        section: cle.clone(),
                        tri,
                    });
                    ui.close();
                }
            }
            ui.separator();
            ui.label(
                RichText::new("Les pages épinglées restent en tête.")
                    .size(11.0)
                    .color(theme.texte_attenue),
            );
        },
    )
    .response
    .on_hover_text("Trier les pages de la section");
}
