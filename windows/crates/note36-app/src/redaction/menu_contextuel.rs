//! Menu clic droit de la zone de rédaction (FR-137), commun aux notes rapides et aux pages de la
//! vue complète (même widget, mêmes libellés ; « Coller sans mise en forme » et la copie suivent
//! la page : HTML ignoré, texte brut seul).
//!
//! - **Ouverture** : clic droit sur le texte, au pointeur ; Maj+F10, au curseur. Une sélection
//!   n'est jamais perdue par le clic droit ; sans sélection, le curseur va au point cliqué (les
//!   actions « à la ligne » visent alors cette ligne). Une cellule de tableau garde son propre
//!   menu (FR-036), une image de la vue complète aussi (FR-064). Échap ou un clic ailleurs le
//!   ferme. La touche Menu du clavier n'arrive pas jusqu'à egui (egui-winit 0.32 ne traduit pas
//!   `NamedKey::ContextMenu`) : voir la fiche FR-137.
//! - **Contenu** (décidé dans la fiche) : Annuler, Rétablir · Couper, Copier, Coller, Coller sans
//!   mise en forme, Supprimer · Tout sélectionner · Casse ›, Lignes ›, Insérer › · Rechercher
//!   « … » dans toutes les notes · Copier comme Markdown, Copier en texte brut · sur un lien :
//!   Ouvrir le lien, Copier l'adresse · sur une image : Copier l'image, Enregistrer l'image sous…,
//!   Taille d'origine · pied : mots et caractères. Grisé quand inapplicable ; raccourcis de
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
use super::image_vue::{ActionImage, IMAGE_EN_CLAIR};
use super::mesures::INTERIEUR_GAUCHE;
use super::{Affichee, COTE_COPIE, Cadre, Plan, Redaction, lire_et_decoder};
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
/// « Enregistrer l'image sous… » sans propriétaire qui traite les gestes d'images.
const SANS_ENREGISTREMENT: &str = "Indisponible ici";

/// Ce qui était sous le pointeur (ou le curseur) à l'ouverture, et où le menu s'ouvre.
#[derive(Clone, Debug, Default, PartialEq)]
struct Cible {
    /// Coin du menu : le pointeur au clic droit, le bas du curseur pour Maj+F10.
    ou: Pos2,
    /// Adresse du lien.
    lien: Option<String>,
    /// Ligne de l'image.
    image: Option<usize>,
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
    CopierImage(usize),
    EnregistrerImage(usize),
    TailleOrigine(usize),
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
    /// Au moins deux lignes de texte sélectionnées (menu « Lignes »).
    lignes: bool,
    case: Option<EtatCase>,
    recherche: Option<String>,
    cible: Cible,
    /// Copier l'image possible (dossier des données connu).
    image_copiable: bool,
    /// Un propriétaire traite les gestes d'images (`InsertionImages::gestes`, FR-136) : page de
    /// la vue complète ou onglet de note rapide.
    gestes_images: bool,
    /// L'image visée n'est pas déjà à sa taille d'origine (dimensions connues).
    origine_possible: bool,
    /// Note protégée : « Enregistrer l'image sous… » prévient que le fichier sera en clair.
    protegee: bool,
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
    if let Some(n) = e.cible.image {
        ui.separator();
        si(
            element(ui, e.image_copiable, "Copier l’image", ""),
            Choix::CopierImage(n),
        );
        // Boîte de dialogue et lecture hors du fil d'interface (`InsertionImages::gestes`).
        let r = ui.add_enabled(e.gestes_images, egui::Button::new("Enregistrer l’image sous…"));
        let r = if !e.gestes_images {
            r.on_disabled_hover_text(SANS_ENREGISTREMENT)
        } else if e.protegee {
            r.on_hover_text(IMAGE_EN_CLAIR)
        } else {
            r
        };
        si(r.clicked(), Choix::EnregistrerImage(n));
        // Fonction exposée par FR-138 (`Redaction::image_a_la_taille_d_origine`).
        si(
            element(ui, e.origine_possible, "Taille d’origine", ""),
            Choix::TailleOrigine(n),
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
    /// Page de la vue complète ou zone dont le propriétaire traite les gestes d'images.
    fn gestes_images(&self) -> bool {
        self.page.is_some() || self.gestes_d_images_branches()
    }

    fn etat_menu(&self, cible: Cible, dossier: Option<&Path>) -> Etat {
        let e = &self.edition;
        let selection = e.selection().is_some();
        let (mots, caracteres) = e.comptes_vises();
        Etat {
            annuler: e.peut_annuler(),
            retablir: e.peut_retablir(),
            selection,
            texte: e.lien_possible(),
            ligne: !e.est_atomique(e.curseur.ligne),
            lignes: e.lignes_operables().is_some(),
            case: e.etat_case(),
            recherche: e.recherche_visee(),
            image_copiable: dossier.is_some() || self.gestes_images(),
            gestes_images: self.gestes_images(),
            origine_possible: cible.image.and_then(|n| self.image_de(n)).is_some_and(|image| {
                let ppp = self.pixels_par_point();
                crate::images::taille_origine(image, ppp) > 0
                    && !crate::images::a_la_taille_d_origine(image, ppp)
            }),
            protegee: self.note_protegee(),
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
        // Une cellule de tableau a son propre menu (`souris_tableaux` vient de la viser).
        if reponse.secondary_clicked()
            && self.menu_tableau.is_none()
            && let Some(p) = reponse.interact_pointer_pos()
        {
            let point = p - origine;
            let cible = Cible {
                ou: p,
                lien: (!cadre.numeros || point.x >= cadre.marge)
                    .then(|| self.lien_au_point(ui, plan, galleys, theme, point, x_texte))
                    .flatten(),
                image: self.ligne_image(plan.ligne_a(point.y)),
            };
            ouvrir(&ctx, cadre.id, cible);
        }
        if cadre.a_le_focus && maj_f10(ui) {
            let cible = Cible {
                ou: barre.left_bottom(),
                lien: self.lien_au_curseur(galleys),
                image: self.ligne_image(self.edition.curseur.ligne),
            };
            ouvrir(&ctx, cadre.id, cible);
        }
        let id = id_menu(cadre.id);
        if !Popup::is_id_open(&ctx, id) {
            return;
        }
        let cible = ctx.data(|d| d.get_temp::<Cible>(id)).unwrap_or_default();
        let ou = cible.ou;
        let etat = self.etat_menu(cible, dossier);
        let choix = Popup::new(id, ctx.clone(), PopupAnchor::Position(ou), reponse.layer_id)
            .kind(PopupKind::Menu)
            .layout(Layout::top_down_justified(Align::Min))
            .style(menu_style)
            .gap(0.0)
            .open_memory(None)
            .show(|ui| afficher(ui, &etat, theme));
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
            Choix::CopierImage(n) => {
                if let Some(image) = self.image_de(n).cloned() {
                    if self.gestes_images() {
                        // Lecture et décodage sur le fil du propriétaire (FR-117, FR-136).
                        self.action_image = Some(ActionImage::Copier(image));
                    } else if let Some(dossier) = dossier
                        && let Ok(pixels) = lire_et_decoder(dossier, &image, COTE_COPIE)
                    {
                        ctx.copy_image(pixels);
                    }
                }
            }
            Choix::TailleOrigine(n) => {
                self.image_a_la_taille_d_origine(n, (maintenant.max(0.0) * 1000.0) as u64);
            }
            Choix::EnregistrerImage(n) => {
                if self.gestes_images()
                    && let Some(image) = self.image_de(n).cloned()
                {
                    self.action_image = Some(ActionImage::Enregistrer(image));
                }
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
