//! Fenêtre « Corbeille » (FR-046, Fichier > Corbeille…) : ce que l'utilisateur, l'IA ou la
//! synchronisation ont supprimé, visible et réversible.
//!
//! - Liste antéchronologique : titre, date, origine (« Vous », « IA », « Synchronisation »),
//!   nombre d'éléments. Un élément protégé ne montre que son titre (🔒), jamais de contenu.
//! - « Restaurer », « Supprimer définitivement » (confirmation « Cette action est
//!   définitive. »), « Vider la corbeille » (confirmation avec le nombre d'éléments).
//! - Les opérations partent au fil d'écriture (`ecrivain`, FR-105) : cet écran ne fait que
//!   dessiner l'état et rendre des [`ActionCorbeille`]. La session (`session.rs`) applique les
//!   réponses : un refus (D-031 : « Restaurez d'abord le dossier protégé d'origine ») ou un
//!   avertissement (corbeille illisible remise à zéro, FR-099) s'affiche dans la fenêtre.
//! - Rafraîchie en direct : une veille de `corbeille.json` relance la lecture quand l'IA ou
//!   l'autre fenêtre supprime pendant qu'elle est ouverte.

use egui::{Align2, Frame, Id, Key, LayerId, Order, RichText, ScrollArea, Vec2};
use note36_core::corbeille::{Origine, ResumeEntree};
use note36_core::dates::DateLocale;
use note36_core::magasin::Magasin;

use super::barre::libelle;
use super::ecrivain::Demande;
use crate::theme::Theme;
use crate::veille::Veille;

/// Texte de la confirmation d'une suppression définitive.
pub const DEFINITIVE: &str = "Cette action est définitive.";

/// Ce que l'utilisateur a demandé dans la fenêtre (déjà confirmé quand il le fallait).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ActionCorbeille {
    Restaurer(String),
    /// Supprimer définitivement une entrée.
    Vider(String),
    /// Vider toute la corbeille.
    ViderTout,
}

/// Confirmation en attente.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Confirmation {
    Entree { id_entree: String, titre: String },
    Tout { nombre: usize },
}

/// Libellé de l'origine d'une suppression.
pub fn libelle_origine(origine: Origine) -> &'static str {
    match origine {
        Origine::Application => "Vous",
        Origine::Ia => "IA",
        Origine::Synchro => "Synchronisation",
    }
}

/// « 1 élément », « 4 éléments ».
pub fn nombre_elements(n: usize) -> String {
    if n > 1 {
        format!("{n} éléments")
    } else {
        format!("{n} élément")
    }
}

/// Question de « Vider la corbeille ».
pub fn question_vider_tout(nombre: usize) -> String {
    format!("Vider la corbeille ({}) ?", nombre_elements(nombre))
}

/// Ligne secondaire d'une entrée : date, origine, nombre d'éléments.
pub fn details(entree: &ResumeEntree) -> String {
    format!(
        "{} · {} · {}",
        DateLocale::depuis_epoch_ms(entree.supprime_le, crate::fuseau::du_poste()).jour_et_heure(),
        libelle_origine(entree.origine),
        nombre_elements(entree.nombre)
    )
}

/// La fenêtre egui d'identifiant `id` a-t-elle le focus ? Elle est au premier plan des
/// fenêtres, et aucun champ d'une autre couche (la note en cours de frappe…) n'a le clavier.
///
/// À noter en **fin** d'image et à lire à l'image suivante (FR-093 : Échap ne ferme la fenêtre
/// que si elle a le focus) : egui retire le clavier au champ qui l'a dès le début de l'image où
/// Échap est pressé, l'état de cette image-là ne dit donc plus qui l'avait.
pub fn fenetre_a_le_focus(ctx: &egui::Context, id: Id) -> bool {
    let couche = LayerId::new(Order::Middle, id);
    ctx.top_layer_id() == Some(couche)
        && ctx
            .memory(|m| m.focused())
            .is_none_or(|f| ctx.read_response(f).is_none_or(|r| r.layer_id == couche))
}

/// À l'ouverture d'une fenêtre : premier plan et clavier pour elle (la note le rend), pour
/// qu'Échap la ferme tout de suite.
pub fn donner_le_focus(ctx: &egui::Context, id: Id) {
    ctx.move_to_top(LayerId::new(Order::Middle, id));
    ctx.memory_mut(|m| m.stop_text_input());
}

/// Identifiant de la fenêtre « Corbeille ».
pub fn id_fenetre() -> Id {
    Id::new("corbeille")
}

/// État de la fenêtre.
#[derive(Debug, Default)]
pub struct EcranCorbeille {
    ouvert: bool,
    /// Entrées lues (`None` : lecture en cours).
    entrees: Option<Vec<ResumeEntree>>,
    /// Dernier refus ou échec, montré en rouge jusqu'à la prochaine action.
    pub erreur: Option<String>,
    /// Avertissement (corbeille illisible remise à zéro, copie gardée).
    pub avertissement: Option<String>,
    /// Dernière opération réussie (« « Courses » restaurée »).
    pub message: Option<String>,
    confirmation: Option<Confirmation>,
    /// Opérations envoyées au fil d'écriture sans réponse : boutons grisés.
    pub en_cours: usize,
    veille: Option<Veille>,
    /// Ouverte à l'instant : le focus lui est donné à la prochaine image.
    focus_a_donner: bool,
    /// La fenêtre avait le focus à la fin de l'image précédente ([`fenetre_a_le_focus`]).
    focus: bool,
}

impl EcranCorbeille {
    /// Ouvre la fenêtre ; `veille` suit `corbeille.json` tant qu'elle reste ouverte.
    /// L'avertissement reçu fenêtre fermée (corbeille illisible remise à zéro lors d'une
    /// suppression, FR-099) reste affiché (FR-093).
    pub fn ouvrir(&mut self, veille: Option<Veille>) {
        let avertissement = self.avertissement.take();
        *self = Self {
            ouvert: true,
            veille,
            avertissement,
            focus_a_donner: true,
            ..Self::default()
        };
    }

    pub fn est_ouvert(&self) -> bool {
        self.ouvert
    }

    pub fn fermer(&mut self) {
        *self = Self::default();
    }

    /// `corbeille.json` a-t-il changé depuis la dernière question (fenêtre ouverte) ?
    pub fn a_change(&self) -> bool {
        self.ouvert && self.veille.as_ref().is_some_and(Veille::a_change)
    }

    /// Liste relue par le fil d'écriture.
    pub fn recevoir(&mut self, liste: Result<Vec<ResumeEntree>, String>) {
        match liste {
            Ok(entrees) => self.entrees = Some(entrees),
            Err(raison) => {
                self.entrees.get_or_insert_with(Vec::new);
                self.erreur = Some(format!("Corbeille illisible : {raison}"));
            }
        }
    }

    /// Entrées affichées (vide pendant la lecture).
    pub fn entrees(&self) -> &[ResumeEntree] {
        self.entrees.as_deref().unwrap_or_default()
    }

    /// Titre affiché d'une entrée (🔒 devant un élément protégé).
    fn titre(entree: &ResumeEntree) -> (String, bool) {
        libelle(&entree.titre, entree.protege)
    }

    /// Dessine la fenêtre ; rend les actions confirmées.
    pub fn afficher(&mut self, ctx: &egui::Context, theme: &Theme) -> Vec<ActionCorbeille> {
        let mut actions = Vec::new();
        if !self.ouvert {
            return actions;
        }
        let mut ouverte = true;
        if std::mem::take(&mut self.focus_a_donner) {
            donner_le_focus(ctx, id_fenetre());
        }
        // Avec une confirmation ouverte (fenêtre modale), Échap l'annule ; sinon, il ne ferme la
        // fenêtre que si elle avait le focus (Échap tapé dans la note ne la ferme pas).
        let echap = ctx.input(|i| i.key_pressed(Key::Escape)) && (self.confirmation.is_some() || self.focus);
        if let Some(confirmation) = self.confirmation.clone() {
            self.confirmer(ctx, theme, &confirmation, echap, &mut actions);
        } else if echap {
            ouverte = false;
        }
        let libre = self.en_cours == 0;
        let mut demande = None;
        egui::Window::new("Corbeille")
            .id(id_fenetre())
            .open(&mut ouverte)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .default_width(480.0)
            .frame(
                Frame::window(&ctx.style())
                    .fill(theme.fond_panneau)
                    .stroke(egui::Stroke::new(1.0_f32, theme.bordure)),
            )
            .show(ctx, |ui| {
                ui.set_width(480.0);
                if let Some(a) = &self.avertissement {
                    ui.label(RichText::new(a).color(theme.avertissement));
                }
                if let Some(e) = &self.erreur {
                    ui.label(RichText::new(e).color(theme.erreur).strong());
                }
                if let Some(m) = &self.message {
                    ui.label(RichText::new(m).color(theme.succes));
                }
                match &self.entrees {
                    None => {
                        ui.label(RichText::new("Lecture de la corbeille…").color(theme.texte_secondaire));
                    }
                    Some(entrees) if entrees.is_empty() => {
                        ui.label(RichText::new("La corbeille est vide.").color(theme.texte_secondaire));
                    }
                    Some(entrees) => {
                        ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                            for entree in entrees {
                                ui.horizontal(|ui| {
                                    ui.vertical(|ui| {
                                        ui.set_width(300.0);
                                        let (titre, italique) = Self::titre(entree);
                                        let mut texte = RichText::new(titre).color(theme.texte).strong();
                                        if italique {
                                            texte = texte.italics();
                                        }
                                        ui.add(egui::Label::new(texte).truncate());
                                        ui.label(
                                            RichText::new(details(entree))
                                                .color(theme.texte_secondaire)
                                                .small(),
                                        );
                                    });
                                    if ui.add_enabled(libre, egui::Button::new("Restaurer")).clicked() {
                                        demande = Some(ActionCorbeille::Restaurer(entree.id_entree.clone()));
                                    }
                                    if ui
                                        .add_enabled(libre, egui::Button::new("🗑"))
                                        .on_hover_text("Supprimer définitivement")
                                        .clicked()
                                    {
                                        self.confirmation = Some(Confirmation::Entree {
                                            id_entree: entree.id_entree.clone(),
                                            titre: Self::titre(entree).0,
                                        });
                                    }
                                });
                                ui.separator();
                            }
                        });
                        ui.add_space(6.0);
                        if ui
                            .add_enabled(libre, egui::Button::new("Vider la corbeille"))
                            .clicked()
                        {
                            self.confirmation = Some(Confirmation::Tout {
                                // Une ligne peut être un dossier entier.
                                nombre: entrees.iter().map(|e| e.nombre).sum(),
                            });
                        }
                    }
                }
            });
        if let Some(action) = demande {
            actions.push(action);
        }
        self.focus = fenetre_a_le_focus(ctx, id_fenetre());
        if !ouverte {
            self.fermer();
        }
        actions
    }

    /// Fenêtre de confirmation d'une suppression définitive.
    fn confirmer(
        &mut self,
        ctx: &egui::Context,
        theme: &Theme,
        confirmation: &Confirmation,
        echap: bool,
        actions: &mut Vec<ActionCorbeille>,
    ) {
        let (mut oui, mut non) = (false, false);
        let question = match confirmation {
            Confirmation::Entree { titre, .. } => format!("Supprimer définitivement « {titre} » ?"),
            Confirmation::Tout { nombre } => question_vider_tout(*nombre),
        };
        egui::Modal::new(Id::new("corbeille-confirmer")).show(ctx, |ui| {
            ui.set_max_width(400.0);
            ui.label(RichText::new(question).strong().color(theme.texte));
            ui.label(RichText::new(DEFINITIVE).color(theme.erreur));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                oui = ui.button("Supprimer définitivement").clicked();
                non = ui.button("Annuler").clicked();
            });
        });
        if oui {
            actions.push(match confirmation {
                Confirmation::Entree { id_entree, .. } => ActionCorbeille::Vider(id_entree.clone()),
                Confirmation::Tout { .. } => ActionCorbeille::ViderTout,
            });
            self.confirmation = None;
        } else if non || echap {
            self.confirmation = None;
        }
    }
}

impl super::session::SessionRapide {
    /// Fichier > Corbeille… : ouvre la fenêtre et demande la liste au fil d'écriture ; `reveil`
    /// est appelé quand `corbeille.json` change (en pratique `Context::request_repaint`).
    pub fn ouvrir_corbeille(&mut self, magasin: &Magasin, reveil: impl Fn() + Send + 'static) {
        let veille = Veille::lancer(magasin.emplacement().corbeille(), reveil);
        self.corbeille.ouvrir(Some(veille));
        self.ecrivain.envoyer(Demande::ListerCorbeille);
    }

    /// Dessine la fenêtre « Corbeille » si elle est ouverte, relit la liste si
    /// `corbeille.json` a changé et envoie les actions au fil d'écriture.
    pub fn afficher_corbeille(&mut self, ctx: &egui::Context, theme: &Theme) {
        if self.corbeille.a_change() {
            self.ecrivain.envoyer(Demande::ListerCorbeille);
        }
        for action in self.corbeille.afficher(ctx, theme) {
            self.agir_corbeille(action);
        }
    }

    /// Envoie une action confirmée de la fenêtre au fil d'écriture.
    pub fn agir_corbeille(&mut self, action: ActionCorbeille) {
        let ecran = &mut self.corbeille;
        ecran.erreur = None;
        ecran.message = None;
        ecran.en_cours += 1;
        self.ecrivain.envoyer(match action {
            ActionCorbeille::Restaurer(id_entree) => Demande::Restaurer { id_entree },
            ActionCorbeille::Vider(id) => Demande::Vider { id_entree: Some(id) },
            ActionCorbeille::ViderTout => Demande::Vider { id_entree: None },
        });
    }

    /// Réponse du fil : restauration faite (les notes rapides revenues s'ouvrent en onglet) ou
    /// refusée (raison montrée dans la fenêtre, l'entrée reste).
    pub(super) fn noter_restauration(
        &mut self,
        magasin: &Magasin,
        id_entree: &str,
        issue: Result<Vec<String>, String>,
    ) {
        self.corbeille.en_cours = self.corbeille.en_cours.saturating_sub(1);
        match issue {
            Ok(ids) => {
                let titre = self
                    .corbeille
                    .entrees()
                    .iter()
                    .find(|e| e.id_entree == id_entree)
                    .map(|e| EcranCorbeille::titre(e).0);
                self.corbeille.message = Some(match titre {
                    Some(t) => format!("Restauré : « {t} »"),
                    None => "Restauré.".to_owned(),
                });
                self.rafraichir(magasin);
                self.rouvrir_restaurees(magasin, &ids);
            }
            Err(raison) => self.corbeille.erreur = Some(raison),
        }
        self.relire_corbeille();
    }

    /// Réponse du fil : suppression définitive faite ou refusée.
    pub(super) fn noter_vidage(&mut self, issue: Result<usize, String>) {
        self.corbeille.en_cours = self.corbeille.en_cours.saturating_sub(1);
        match issue {
            Ok(0) => {}
            Ok(n) => {
                self.corbeille.message = Some(format!("Supprimé définitivement ({}).", nombre_elements(n)));
            }
            Err(raison) => self.corbeille.erreur = Some(format!("Suppression impossible : {raison}")),
        }
        self.relire_corbeille();
    }

    /// Redemande la liste si la fenêtre est ouverte.
    pub(super) fn relire_corbeille(&mut self) {
        if self.corbeille.est_ouvert() {
            self.ecrivain.envoyer(Demande::ListerCorbeille);
        }
    }

    /// Ouvre en onglet les notes rapides parmi les éléments restaurés.
    fn rouvrir_restaurees(&mut self, magasin: &Magasin, ids: &[String]) {
        let Ok(base) = magasin.lire() else { return };
        let rapides: Vec<String> = ids
            .iter()
            .filter(|id| {
                base.iter().any(|i| {
                    &i.id == *id && i.est_note() && i.parent_id.as_deref() == Some(self.dossier.as_str())
                })
            })
            .cloned()
            .collect();
        for id in rapides {
            self.ouvrir_note(magasin, &id);
        }
    }
}
