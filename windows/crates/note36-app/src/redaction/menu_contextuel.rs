//! Menu clic droit de la zone de rédaction (FR-137), commun aux notes rapides et aux pages de la
//! vue complète (même widget, mêmes libellés ; « Coller sans mise en forme » et la copie suivent
//! la page : HTML ignoré, texte brut seul).
//!
//! - **Ouverture** : clic droit sur le texte, au pointeur ; Maj+F10, au curseur. Une sélection
//!   n'est jamais perdue par le clic droit ; sans sélection, le curseur va au point cliqué (les
//!   actions « à la ligne » visent alors cette ligne). Une cellule de tableau garde son propre
//!   menu (FR-036). Échap ou un clic ailleurs le
//!   ferme. La touche Menu du clavier n'arrive pas jusqu'à egui (egui-winit 0.32 ne traduit pas
//!   `NamedKey::ContextMenu`) : voir la fiche FR-137.
//! - **Contenu** (décidé dans la fiche) : Annuler, Rétablir · Couper, Copier, Coller, Coller sans
//!   mise en forme, Supprimer · Tout sélectionner · Effacer la mise en forme (FR-143), Casse ›,
//!   Lignes ›, Insérer › · Rechercher
//!   « … » dans toutes les notes · Copier comme Markdown, Copier en texte brut · sur un lien :
//!   Ouvrir le lien, Copier l'adresse · pied : mots et caractères. Sur une image (clic droit
//!   sur elle, ou Maj+F10 le curseur sur sa ligne), le même `Popup` montre le menu de l'image
//!   (`menu_image.rs`, FR-146). Grisé quand inapplicable ; raccourcis de
//!   `menus::TABLE` à droite. Rien n'envoie quoi que ce soit sur internet (« Ouvrir le lien » le
//!   confie au navigateur du système, comme Ctrl+clic).
//! - **Annulation** : chaque choix qui modifie le texte est une seule étape (Ctrl+Z).
//! - Rien du texte (note protégée comprise) ne sort de la mémoire, sauf vers le presse-papiers
//!   quand on le demande, comme Ctrl+C ; la recherche reçoit son texte par le contexte egui.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use egui::containers::menu::menu_style;
use egui::{
    Align, Context, Event, Id, Key, Layout, Modifiers, Popup, PopupAnchor, PopupKind, Pos2, Rect, RichText,
    Ui,
};

use super::barre::Action;
use super::edition::EtatCase;
use super::edition::textes::{self, Casse, OperationLignes};
use super::images_cellules::ImageCellule;
use super::menu_image::{self, ChoixImage};
use super::mesures::INTERIEUR_GAUCHE;
use super::ruban;
use super::{Affichee, Cadre, Plan, Redaction};
use crate::menus::{Commande, texte_de};
use crate::theme::Theme;

/// Demande « Rechercher dans toutes les notes », prise par la liste ▾ des notes rapides ou par
/// la recherche globale de la vue complète.
const ID_RECHERCHE: &str = "36note-recherche-partout";
/// Caractères de la recherche montrés dans le libellé, au plus.
const LONGUEUR_LIBELLE: usize = 24;
/// Largeur minimale du menu.
const LARGEUR: f32 = 300.0;
/// Raccourci de Supprimer (la touche s'appelle « Suppr » sur un clavier français).
const SUPPR: &str = "Suppr";

/// Ce qui était sous le pointeur (ou le curseur) à l'ouverture, et où le menu s'ouvre.
#[derive(Clone, Debug, Default, PartialEq)]
struct Cible {
    /// Coin du menu : le pointeur au clic droit, le bas du curseur pour Maj+F10.
    ou: Pos2,
    /// Adresse du lien.
    lien: Option<String>,
    /// Ligne de l'image : le menu de l'image (FR-146) remplace celui du texte.
    image: Option<usize>,
    /// Pied du menu de l'image (dimensions, format, poids), lu à l'ouverture.
    infos: String,
    /// Image d'une cellule de tableau (FR-141) : son menu remplace celui du tableau.
    image_cellule: Option<ImageCellule>,
}

/// Un choix du menu.
#[derive(Clone, Debug, PartialEq)]
enum Choix {
    /// Action déjà connue de la zone (`Redaction::agir`).
    Action(Action),
    Supprimer,
    Casse(Casse),
    Lignes(OperationLignes),
    Case,
    Separateur,
    RechercherPartout(String),
    CopierMarkdown,
    CopierTexteBrut,
    OuvrirLien(String),
    CopierAdresse(String),
    /// Choix du menu de l'image de la ligne donnée (FR-146).
    Image(usize, ChoixImage),
    /// Choix du menu d'une image de cellule (FR-141).
    ImageCellule(ImageCellule, ChoixImage),
}

/// Ce que le menu montre, lu à chaque image où il est ouvert.
struct Etat {
    annuler: bool,
    retablir: bool,
    selection: bool,
    /// La plage visée a du texte (pas seulement des lignes atomiques).
    texte: bool,
    /// La ligne du curseur est une ligne de texte.
    ligne: bool,
    /// Une mise en forme est à effacer (même règle que le bouton A₀, FR-143).
    effacer: bool,
    /// Au moins deux lignes de texte sélectionnées (menu « Lignes »).
    lignes: bool,
    case: Option<EtatCase>,
    recherche: Option<String>,
    cible: Cible,
    pied: String,
}

/// La recherche demandée par le menu, prise une seule fois.
pub(crate) fn prendre_recherche_partout(ctx: &Context) -> Option<String> {
    ctx.data_mut(|d| d.remove_temp::<String>(Id::new(ID_RECHERCHE)))
}

/// Identifiant du menu de la zone `id`.
fn id_menu(id: Id) -> Id {
    id.with("menu-texte")
}

/// Le menu de la zone `id` est-il ouvert ? (la frappe ne va pas alors au texte).
pub(super) fn ouvert(ctx: &Context, id: Id) -> bool {
    Popup::is_id_open(ctx, id_menu(id))
}

fn ouvrir(ctx: &Context, id: Id, cible: Cible) {
    let id = id_menu(id);
    ctx.data_mut(|d| d.insert_temp(id, cible));
    Popup::open_id(ctx, id);
    ctx.request_repaint();
}

/// Maj+F10 pressé cette image (exactement Maj, rien d'autre).
fn maj_f10(ui: &Ui) -> bool {
    ui.input(|i| {
        i.events.iter().any(|e| {
            matches!(e, Event::Key { key: Key::F10, pressed: true, modifiers, .. }
                if modifiers.matches_exact(Modifiers::SHIFT))
        })
    })
}

/// « Rechercher « abc » dans toutes les notes », la recherche coupée au-delà de
/// [`LONGUEUR_LIBELLE`] caractères.
fn libelle_recherche(recherche: Option<&str>) -> String {
    match recherche {
        Some(r) if r.chars().count() > LONGUEUR_LIBELLE => {
            let debut: String = r.chars().take(LONGUEUR_LIBELLE - 1).collect();
            format!("Rechercher «\u{a0}{debut}…\u{a0}» dans toutes les notes")
        }
        Some(r) => format!("Rechercher «\u{a0}{r}\u{a0}» dans toutes les notes"),
        None => "Rechercher dans toutes les notes".to_owned(),
    }
}

/// Un élément du menu ; vrai s'il est cliqué.
fn element(ui: &mut Ui, actif: bool, libelle: &str, raccourci: &str) -> bool {
    let mut bouton = egui::Button::new(libelle);
    if !raccourci.is_empty() {
        bouton = bouton.shortcut_text(raccourci);
    }
    ui.add_enabled(actif, bouton).clicked()
}

/// Élément d'une commande de `menus::TABLE` (libellé et raccourci de la table).
fn commande(ui: &mut Ui, actif: bool, c: Commande) -> bool {
    let libelle = crate::menus::entree(c).map_or("", |e| e.libelle);
    element(ui, actif, libelle, &texte_de(c))
}

/// Dessine le menu ; rend le choix cliqué.
fn afficher(ui: &mut Ui, e: &Etat, theme: &Theme) -> Option<Choix> {
    let mut choix = None;
    let mut si = |cond: bool, c: Choix| {
        if cond {
            choix = Some(c);
        }
    };
    ui.set_min_width(LARGEUR);
    si(
        commande(ui, e.annuler, Commande::Annuler),
        Choix::Action(Action::Annuler),
    );
    si(
        commande(ui, e.retablir, Commande::Retablir),
        Choix::Action(Action::Retablir),
    );
    ui.separator();
    si(
        commande(ui, e.selection, Commande::Couper),
        Choix::Action(Action::Couper),
    );
    si(
        commande(ui, e.selection, Commande::Copier),
        Choix::Action(Action::Copier),
    );
    // Comme Ctrl+V : texte, sinon image du presse-papiers (`Redaction::agir`, FR-136).
    si(
        commande(ui, true, Commande::Coller),
        Choix::Action(Action::Coller),
    );
    si(
        commande(ui, true, Commande::CollerSansMiseEnForme),
        Choix::Action(Action::CollerSansMiseEnForme),
    );
    si(element(ui, e.selection, "Supprimer", SUPPR), Choix::Supprimer);
    ui.separator();
    si(
        commande(ui, true, Commande::ToutSelectionner),
        Choix::Action(Action::ToutSelectionner),
    );
    ui.separator();
    si(
        element(ui, e.effacer, ruban::LIBELLE_EFFACER, ""),
        Choix::Action(Action::EffacerMiseEnForme),
    );
    ui.add_enabled_ui(e.texte, |ui| {
        ui.menu_button("Casse", |ui| {
            for casse in Casse::TOUTES {
                si(element(ui, true, casse.libelle(), ""), Choix::Casse(casse));
            }
        });
    });
    ui.menu_button("Lignes", |ui| {
        si(
            commande(ui, e.ligne, Commande::DupliquerLigne),
            Choix::Action(Action::DupliquerLigne),
        );
        si(
            commande(ui, e.ligne, Commande::MonterLigne),
            Choix::Action(Action::MonterLigne),
        );
        si(
            commande(ui, e.ligne, Commande::DescendreLigne),
            Choix::Action(Action::DescendreLigne),
        );
        ui.separator();
        for operation in OperationLignes::TOUTES {
            let r = ui
                .add_enabled(e.lignes, egui::Button::new(operation.libelle()))
                .on_disabled_hover_text("Sélectionnez au moins deux lignes");
            si(r.clicked(), Choix::Lignes(operation));
        }
    });
    ui.menu_button("Insérer", |ui| {
        si(
            commande(ui, true, Commande::InsererDateHeure),
            Choix::Action(Action::InsererDateHeure),
        );
        let case = match e.case {
            Some(EtatCase::Vide) => "Cocher la case",
            Some(EtatCase::Cochee) => "Décocher la case",
            _ => "Case à cocher",
        };
        si(element(ui, e.case.is_some(), case, ""), Choix::Case);
        si(element(ui, true, "Ligne de séparation", ""), Choix::Separateur);
    });
    ui.separator();
    let recherche = libelle_recherche(e.recherche.as_deref());
    if element(ui, e.recherche.is_some(), &recherche, "")
        && let Some(r) = &e.recherche
    {
        choix = Some(Choix::RechercherPartout(r.clone()));
    }
    let mut si = |cond: bool, c: Choix| {
        if cond {
            choix = Some(c);
        }
    };
    si(
        element(ui, e.texte, "Copier comme Markdown", ""),
        Choix::CopierMarkdown,
    );
    si(
        element(ui, e.texte, "Copier en texte brut", ""),
        Choix::CopierTexteBrut,
    );
    if let Some(adresse) = &e.cible.lien {
        ui.separator();
        si(
            element(ui, true, "Ouvrir le lien", ""),
            Choix::OuvrirLien(adresse.clone()),
        );
        si(
            element(ui, true, "Copier l’adresse du lien", ""),
            Choix::CopierAdresse(adresse.clone()),
        );
    }
    ui.separator();
    ui.add(egui::Label::new(RichText::new(&e.pied).size(11.0).color(theme.texte_attenue)).selectable(false));
    choix
}

impl Redaction {
    /// Ligne `n` si elle porte une image affichée.
    fn ligne_image(&self, n: usize) -> Option<usize> {
        (self.lignes_images.binary_search(&n).is_ok() && self.image_de(n).is_some()).then_some(n)
    }

    /// Adresse du lien sous le curseur (Maj+F10).
    fn lien_au_curseur(&self, galleys: &HashMap<usize, Arc<Affichee>>) -> Option<String> {
        let c = self.edition.curseur;
        let liens = match galleys.get(&c.ligne) {
            Some(a) => a.liens.clone(),
            None => super::liens::trouver(self.edition.doc.texte(c.ligne)?.0),
        };
        liens
            .iter()
            .find(|l| {
                l.colonnes.contains(&c.colonne) || (c.colonne > 0 && l.colonnes.contains(&(c.colonne - 1)))
            })
            .map(super::liens::Lien::adresse)
    }

    /// Ce que le menu montre.
    fn etat_menu(&self, cible: Cible) -> Etat {
        let e = &self.edition;
        let selection = e.selection().is_some();
        let (mots, caracteres) = e.comptes_vises();
        Etat {
            annuler: e.peut_annuler(),
            retablir: e.peut_retablir(),
            selection,
            texte: e.lien_possible(),
            ligne: !e.est_atomique(e.curseur.ligne),
            // Titre simple d'une note rapide exclu (D-001), comme le bouton.
            effacer: e.effacement_possible(),
            lignes: e.lignes_operables().is_some(),
            case: e.etat_case(),
            recherche: e.recherche_visee(),
            cible,
            pied: textes::pied(mots, caracteres, selection),
        }
    }

    /// Ouvre le menu (clic droit au pointeur, Maj+F10 au curseur), le dessine et applique le
    /// choix. Appelé à la fin de `dessiner` ; `barre` : le curseur à l'écran ; `dossier` : celui
    /// des données (copie d'une image).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn menu_contextuel(
        &mut self,
        ui: &mut Ui,
        reponse: &egui::Response,
        plan: &Plan,
        galleys: &HashMap<usize, Arc<Affichee>>,
        theme: &Theme,
        origine: Pos2,
        cadre: &Cadre,
        barre: Rect,
        dossier: Option<&Path>,
    ) {
        let ctx = ui.ctx().clone();
        let x_texte = cadre.marge + INTERIEUR_GAUCHE;
        let infos = |r: &Redaction, n: Option<usize>| {
            n.and_then(|n| r.image_de(n))
                .map(|i| menu_image::pied(i, dossier.and_then(|d| menu_image::poids_du_fichier(d, i))))
                .unwrap_or_default()
        };
        let infos_cellule = |r: &Redaction, p: ImageCellule| {
            r.reference_cellule(p)
                .map(|i| menu_image::pied(i, dossier.and_then(|d| menu_image::poids_du_fichier(d, i))))
                .unwrap_or_default()
        };
        // Clic droit sur une image (FR-146) : elle vient d'être choisie par ses gestes.
        if let Some((n, ou)) = self.menu_image_demande.take() {
            let cible = Cible {
                ou,
                image: Some(n),
                infos: infos(self, Some(n)),
                ..Default::default()
            };
            ouvrir(&ctx, cadre.id, cible);
        }
        // Clic droit sur l'image d'une cellule (FR-141) : elle vient d'être choisie.
        let demande_cellule = self.menu_cellule_demande.take();
        if let Some((p, ou)) = demande_cellule {
            let cible = Cible {
                ou,
                infos: infos_cellule(self, p),
                image_cellule: Some(p),
                ..Default::default()
            };
            ouvrir(&ctx, cadre.id, cible);
        }
        // Une cellule de tableau a son propre menu (`souris_tableaux` vient de la viser).
        if reponse.secondary_clicked()
            && self.menu_tableau.is_none()
            && demande_cellule.is_none()
            && let Some(p) = reponse.interact_pointer_pos()
        {
            let point = p - origine;
            let image = self.ligne_image(plan.ligne_a(point.y));
            let cible = Cible {
                ou: p,
                lien: (!cadre.numeros || point.x >= cadre.marge)
                    .then(|| self.lien_au_point(ui, plan, galleys, theme, point, x_texte))
                    .flatten(),
                image,
                infos: infos(self, image),
                ..Default::default()
            };
            ouvrir(&ctx, cadre.id, cible);
        }
        if cadre.a_le_focus
            && let Some(p) = self.image_cellule
            && maj_f10(ui)
        {
            // Image de cellule choisie (FR-141) : son menu, au bas de l'image.
            let ou = self
                .rect_image_cellule_ecran(p)
                .map_or(barre.left_bottom(), |r| r.left_bottom());
            let cible = Cible {
                ou,
                infos: infos_cellule(self, p),
                image_cellule: Some(p),
                ..Default::default()
            };
            ouvrir(&ctx, cadre.id, cible);
        }
        if cadre.a_le_focus && maj_f10(ui) {
            let image = self.ligne_image(self.edition.curseur.ligne);
            if let Some(n) = image {
                self.choisir_image(n);
            }
            let cible = Cible {
                ou: barre.left_bottom(),
                lien: self.lien_au_curseur(galleys),
                image,
                infos: infos(self, image),
                ..Default::default()
            };
            ouvrir(&ctx, cadre.id, cible);
        }
        let id = id_menu(cadre.id);
        self.menu_image = None;
        if !Popup::is_id_open(&ctx, id) {
            return;
        }
        let cible = ctx.data(|d| d.get_temp::<Cible>(id)).unwrap_or_default();
        let ou = cible.ou;
        // Menu de l'image (FR-146), tant que la ligne porte encore une image.
        let image = cible
            .image
            .and_then(|n| Some((n, self.etat_menu_image(n, &cible.infos, dossier)?)));
        self.menu_image = image.as_ref().map(|(n, _)| *n);
        let image_cellule = cible
            .image_cellule
            .filter(|_| image.is_none())
            .and_then(|p| Some((p, self.etat_menu_image_cellule(p, &cible.infos, dossier)?)));
        let etat = self.etat_menu(cible);
        let choix = Popup::new(id, ctx.clone(), PopupAnchor::Position(ou), reponse.layer_id)
            .kind(PopupKind::Menu)
            .layout(Layout::top_down_justified(Align::Min))
            .style(menu_style)
            .gap(0.0)
            .open_memory(None)
            .show(|ui| match (&image, &image_cellule) {
                (Some((n, e)), _) => menu_image::afficher(ui, e, theme).map(|c| Choix::Image(*n, c)),
                (None, Some((p, e))) => {
                    menu_image::afficher(ui, e, theme).map(|c| Choix::ImageCellule(*p, c))
                }
                (None, None) => afficher(ui, &etat, theme),
            });
        let Some(montre) = choix else {
            return;
        };
        if let Some(choix) = montre.inner {
            Popup::close_id(&ctx, id);
            self.appliquer_choix(&ctx, choix, ui.input(|i| i.time), dossier);
        } else if !Popup::is_id_open(&ctx, id)
            && ctx
                .input(|i| i.pointer.interact_pos())
                .is_some_and(|p| montre.response.rect.contains(p))
        {
            // Fermé par un clic dans le menu (élément grisé, séparateur, pied) : le clavier
            // revient au texte. Un clic ailleurs le laisse à ce qui a été cliqué.
            self.focus_demande = true;
        }
    }

    /// Applique un choix du menu ; ce qui modifie le texte fait une seule étape d'annulation.
    fn appliquer_choix(&mut self, ctx: &Context, choix: Choix, maintenant: f64, dossier: Option<&Path>) {
        let e = &mut self.edition;
        match choix {
            // `agir` enregistre déjà l'étape et rend le clavier à la zone.
            Choix::Action(action) => return self.agir(ctx, action, maintenant),
            Choix::Supprimer => {
                // Vue complète : effacer un tableau ou une image se confirme (FR-058) ; en mode
                // rapide, ils ne s'effacent jamais (FR-038).
                if self.page.is_some() && e.selection_atomique() {
                    self.confirmation = Some(Event::Key {
                        key: Key::Delete,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers: Modifiers::NONE,
                    });
                    return;
                }
                e.supprimer_apres();
            }
            Choix::Casse(casse) => {
                e.changer_casse(casse);
            }
            Choix::Lignes(operation) => {
                e.operer_lignes(operation);
            }
            Choix::Case => {
                e.basculer_case();
            }
            Choix::Separateur => e.inserer_separateur(),
            Choix::RechercherPartout(texte) => {
                ctx.data_mut(|d| d.insert_temp(Id::new(ID_RECHERCHE), texte));
            }
            Choix::CopierMarkdown => {
                let md = e.markdown_vise();
                if !md.is_empty() {
                    ctx.copy_text(md);
                }
            }
            Choix::CopierTexteBrut => {
                let texte = e.texte_vise();
                if !texte.is_empty() {
                    ctx.copy_text(texte);
                }
            }
            Choix::OuvrirLien(adresse) => ctx.open_url(egui::OpenUrl::new_tab(adresse)),
            Choix::CopierAdresse(adresse) => ctx.copy_text(adresse),
            Choix::Image(n, choix) => {
                let ms = (maintenant.max(0.0) * 1000.0) as u64;
                self.appliquer_choix_image(ctx, n, choix, ms, dossier);
            }
            Choix::ImageCellule(p, choix) => {
                let ms = (maintenant.max(0.0) * 1000.0) as u64;
                self.appliquer_choix_image_cellule(ctx, p, choix, ms, dossier);
            }
        }
        self.edition
            .enregistrer((maintenant.max(0.0) * 1000.0) as u64, false);
        self.derniere_action = maintenant;
        self.x_voulu = None;
        self.focus_demande = true;
    }
}

#[cfg(test)]
mod tests;
