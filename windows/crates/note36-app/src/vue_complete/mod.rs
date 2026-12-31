//! Vue complète façon OneNote (jalon M3, D-009, D-019) : colonne des portefeuilles (FR-053),
//! bandeau des onglets de sections (FR-054), colonne des pages et sous-pages avec recherche dans
//! le portefeuille (FR-055), fil d'Ariane et menu ☰ dans la barre de titre (FR-053).
//!
//! - L'arborescence vient de `note36_core::arborescence` (FR-052) ; elle est recalculée quand
//!   `36note.json` ou `meta-pc.json` change (veilles propres à la vue) et après chaque action.
//! - Ce qui est ouvert (portefeuille, section et page par portefeuille, largeur et repli de la
//!   colonne) est retenu dans `config.json` (`vueComplete`), écrit seulement s'il change.
//! - Les actions de l'interface sont rassemblées pendant l'image puis appliquées ensemble
//!   ([`Action`]) : l'affichage ne tient jamais d'emprunt sur les données qu'il modifie.
//! - **Aucune écriture sur le fil d'interface** (D-042) : les actions qui modifient les données,
//!   la mémoire de la vue et le texte de la page partent au fil d'écriture de la vue
//!   ([`ecriture`], `onglets::ecrivain`) ; leurs réponses sont lues au début de chaque image.
//! - La page choisie s'ouvre dans l'éditeur de la vue complète ([`edition`], `EditeurPage`) ;
//!   une page protégée fermée montre le ruban grisé et le formulaire de déverrouillage (le
//!   trousseau est celui du processus, partagé avec le mode rapide : `coffres_ui`).
//! - Les groupes de sections de FR-054 n'existent pas dans D-009 : un dossier rangé dans une
//!   section est un **groupe de pages**, repliable dans la colonne des pages.

pub mod ecriture;
mod edition;
// `compter_mots` sert aussi au pied du menu clic droit (FR-137).
pub(crate) mod etat;
mod organisation;
mod pages;
mod panneaux;
mod portefeuilles;
mod protection;
mod sections;
pub mod selection;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_clavier;
#[cfg(test)]
mod tests_ecriture;
#[cfg(test)]
mod tests_glisser;
#[cfg(test)]
mod tests_organisation;
#[cfg(test)]
mod tests_protection;
#[cfg(test)]
mod tests_saisie;
#[cfg(test)]
mod tests_suppression;

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use egui::{Align, Color32, CornerRadius, Layout, Painter, Rect, RichText, Sense, Ui, Vec2, pos2, vec2};
use note36_core::arborescence::{Arborescence, Portefeuille, Section};
use note36_core::donnees_pc::{Config, MemoireVueComplete, MetaPc};
use note36_core::magasin::Magasin;
use note36_core::modele::Item;
use note36_core::recherche::{self, Resultat};
use note36_core::trousseau::Trousseau;

use crate::coffres_ui::deverrouillage::Deverrouillage;
use crate::coffres_ui::fenetre::EcranCoffre;
use crate::images::Images;
use crate::onglets::ecrivain::Ecrivain;
use crate::redaction::EditeurPage;
use crate::theme::{PALETTE, Theme};
use crate::veille::Veille;
use ecriture::OperationVue;
use selection::{Choix, cle_portefeuille, cle_section};

/// Largeurs permises de la colonne des portefeuilles (FR-053).
pub const LARGEUR_PORTEFEUILLES: std::ops::RangeInclusive<f32> = 210.0..=230.0;
/// Largeurs permises de la colonne des pages (FR-055).
pub const LARGEUR_PAGES: std::ops::RangeInclusive<f32> = 230.0..=260.0;
/// Largeur de la colonne des portefeuilles repliée.
pub const LARGEUR_REPLIEE: f32 = 34.0;
/// Pastille d'un portefeuille (FR-053).
pub const PASTILLE: Vec2 = vec2(22.0, 26.0);
/// Retrait d'une sous-page par niveau (FR-055).
pub const RETRAIT_SOUS_PAGE: f32 = 16.0;
/// Bordure haute d'un onglet de section (FR-054).
pub const BORDURE_ONGLET: f32 = 3.0;
/// Sous-menus du menu ☰ et les raccourcis Alt+lettre qui les ouvrent (ceux du mode rapide pour
/// Fichier, Modifier, Affichage ; « Aid**e** » pour Aide, A étant pris) (FR-119).
pub const MENUS: [(&str, egui::KeyboardShortcut); 4] = [
    (
        "Fichier",
        egui::KeyboardShortcut::new(egui::Modifiers::ALT, egui::Key::F),
    ),
    (
        "Modifier",
        egui::KeyboardShortcut::new(egui::Modifiers::ALT, egui::Key::M),
    ),
    (
        "Affichage",
        egui::KeyboardShortcut::new(egui::Modifiers::ALT, egui::Key::A),
    ),
    (
        "Aide",
        egui::KeyboardShortcut::new(egui::Modifiers::ALT, egui::Key::E),
    ),
];
/// Infobulle du bouton ☰ : ses raccourcis.
pub const INFOBULLE_MENU: &str = "Menu (Alt+F, Alt+M, Alt+A, Alt+E)";
/// Nombre maximal de résultats de la recherche dans un portefeuille.
const RESULTATS_MAX: usize = 200;
/// Attente avant un nouvel essai d'écriture de la mémoire de la vue après un échec.
const NOUVEL_ESSAI_MEMOIRE: Duration = Duration::from_secs(1);

/// Réveil de l'interface, partagé avec les fils (écriture, déverrouillage, veilles).
pub type Reveil = Arc<dyn Fn() + Send + Sync>;

/// Ce que l'utilisateur a demandé pendant une image ; appliqué après l'affichage.
#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    ChoisirPortefeuille(String),
    ChoisirSection(String),
    ChoisirPage(String),
    ReplierPortefeuilles(bool),
    DemanderNouveauPortefeuille,
    CreerPortefeuille {
        titre: String,
        couleur: i32,
    },
    NouvelleSection,
    /// Nouveau groupe de pages dans cette section ou ce groupe (FR-149).
    NouveauGroupe(String),
    NouvellePage,
    NouvelleSousPage(String),
    DemanderRenommage {
        id: String,
        titre: String,
    },
    Renommer {
        id: String,
        titre: String,
    },
    Colorer {
        id: String,
        couleur: i32,
    },
    DemanderSuppression {
        id: String,
        titre: String,
    },
    Supprimer(String),
    FaireSousPage(String),
    Promouvoir(String),
    Deplacer {
        id: String,
        parent: Option<String>,
    },
    /// [`Action::Deplacer`] hors d'un coffre, une fois confirmé.
    SortirDuCoffre {
        id: String,
        parent: Option<String>,
    },
    /// Nouvel ordre (positions 0, 1, 2…) de ces éléments frères.
    Reordonner(Vec<String>),
    /// Protéger / Changer / Retirer le mot de passe de l'élément (FR-111).
    Coffre {
        genre: crate::coffres_ui::fenetre::Genre,
        id: String,
    },
    /// Tri des pages de la section de clé `section` (FR-056).
    Trier {
        section: String,
        tri: note36_core::donnees_pc::TriPages,
    },
    Epingler {
        id: String,
        epingle: bool,
    },
    /// Fenêtre « Note temporaire » pour cette page.
    DemanderTemporaire(String),
    /// Ouvre la recherche globale (Ctrl+Maj+F).
    RechercheGlobale,
    /// Ouvre la page, où qu'elle soit (résultat de la recherche globale).
    OuvrirPage(String),
}

/// Fenêtre de dialogue ouverte.
#[derive(Debug, Clone, PartialEq)]
enum Dialogue {
    NouveauPortefeuille {
        titre: String,
        couleur: i32,
    },
    Renommer {
        id: String,
        titre: String,
    },
    Supprimer {
        id: String,
        titre: String,
    },
    /// Déplacement qui ferait perdre à l'élément le mot de passe de son dossier.
    SortirDuCoffre {
        id: String,
        parent: Option<String>,
        titre: String,
    },
}

/// Ce que le menu ☰ demande à l'application.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SortieBarre {
    pub nouveautes: bool,
    pub couleurs: bool,
    pub quitter: bool,
    /// Fichier > Verrouiller tout (les deux modes partagent le trousseau).
    pub verrouiller_tout: bool,
    /// « Synchroniser » de la barre de titre (FR-111) : l'analyse de la seule source connectée,
    /// sinon l'écran des sources (FR-128).
    pub synchroniser: bool,
    /// Fichier > « Dossier des notes… » (FR-124).
    pub dossier_notes: bool,
}

/// Élément glissé (glisser-déposer des onglets de sections et des pages).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Glisse {
    Section(String),
    Page(String),
}

/// État de la vue complète.
pub struct VueComplete {
    magasin: Arc<Magasin>,
    /// Trousseau unique du processus (D-042), partagé avec le mode rapide et les fils.
    trousseau: Arc<Trousseau>,
    reveil: Reveil,
    /// Fil d'écriture de la vue (D-042).
    ecrivain: Ecrivain,
    prochain_jeton: u64,
    /// Mémoire envoyée au fil, sans réponse encore (jeton, valeur).
    memoire_en_vol: Option<(u64, MemoireVueComplete)>,
    /// Après un échec d'écriture de la mémoire : pas de nouvel essai avant cet instant.
    essai_memoire: Option<Instant>,
    /// Zoom du texte rangé dans `config.json` (`zoomRapide`) : écrit par la vue complète quand
    /// le mode rapide n'est pas ouvert dans ce processus (FR-123, zoom commun aux deux vues).
    pub suivi_zoom: crate::zoom::SuiviZoom,
    /// Page ouverte dans l'éditeur.
    editeur: Option<EditeurPage>,
    /// Pages quittées dont le texte n'est pas encore écrit (écriture pressée, conflit ou échec
    /// à résoudre) : gardées jusqu'à ce que tout soit écrit, jamais de texte perdu.
    quittees: Vec<EditeurPage>,
    /// Recréations de pages supprimées ailleurs envoyées au fil : (jeton, ancienne page) (D-046).
    recreations: Vec<(u64, String)>,
    /// Cache des images des pages.
    images: Images,
    /// Fenêtre de protection (FR-066, commune aux deux modes).
    pub coffre: EcranCoffre,
    /// Formulaire de déverrouillage d'une page protégée (FR-043).
    pub deverrouillage: Deverrouillage,
    /// `config.reverrouillageMinutes` (0 = jamais).
    pub reverrouillage_minutes: u32,
    derniere_activite: Instant,
    /// Page ouverte à l'image précédente (reverrouillage `autoRelock` en la quittant).
    page_precedente: Option<String>,
    items: Arc<Vec<Item>>,
    index: HashMap<String, usize>,
    /// `meta-pc.json` à sa dernière lecture.
    meta: MetaPc,
    arbo: Arborescence,
    choix: Choix,
    memoire: MemoireVueComplete,
    memoire_ecrite: MemoireVueComplete,
    veilles: Vec<Veille>,
    recherche: String,
    recherche_faite: String,
    resultats: Vec<Resultat>,
    dialogue: Option<Dialogue>,
    erreur: Option<String>,
    /// Information passagère (« Protection posée : « Idées ». »).
    message: Option<String>,
    /// Fenêtre « Note temporaire » (FR-056, celle de FR-044).
    temporaire: crate::onglets::temporaires::EcranTemporaire,
    /// Recherche globale ouverte (FR-056).
    globale: Option<organisation::RechercheGlobale>,
    /// Mots de la page ouverte : (page, génération de l'édition, nombre) (FR-068).
    compte_mots: Option<(String, u64, usize)>,
    /// « Dernière synchro : … » donné par l'application ; vide : aucune source (FR-068).
    pub derniere_synchro: String,
    /// Rectangles et cibles des panneaux pour F6 / Maj+F6 (FR-119).
    reperes: panneaux::Reperes,
    /// Sous-menu du menu ☰ à ouvrir (Alt+F, Alt+M, Alt+A, Alt+E ; rang dans [`MENUS`]).
    sous_menu_a_ouvrir: Option<usize>,
    /// Fenêtre de dialogue déjà affichée (son champ a choisi tout son texte) (FR-121).
    dialogue_vu: Option<String>,
    actions: Vec<Action>,
}

impl VueComplete {
    /// Ouvre la vue sur `magasin` ; `reveil` redemande une image quand les données changent
    /// ailleurs.
    /// `trousseau` : celui du processus, partagé avec le mode rapide (D-042).
    pub fn ouvrir(
        magasin: &Arc<Magasin>,
        trousseau: Arc<Trousseau>,
        reveil: impl Fn() + Send + Sync + 'static,
    ) -> Self {
        let reveil: Reveil = Arc::new(reveil);
        let emplacement = magasin.emplacement();
        let reveiller = || {
            let r = Arc::clone(&reveil);
            move || r()
        };
        let veilles = vec![
            Veille::lancer(emplacement.donnees(), reveiller()),
            Veille::lancer(emplacement.meta_pc(), reveiller()),
        ];
        let config = magasin
            .lire_fichier::<Config>()
            .map(|lu| lu.valeur)
            .unwrap_or_default();
        let memoire = config.vue_complete.clone();
        let ecrivain = Ecrivain::lancer(Arc::clone(magasin), Arc::clone(&trousseau), reveiller());
        let mut vue = Self {
            magasin: Arc::clone(magasin),
            trousseau,
            reveil,
            ecrivain,
            prochain_jeton: 1,
            memoire_en_vol: None,
            essai_memoire: None,
            suivi_zoom: crate::zoom::SuiviZoom::nouveau(config.zoom_rapide.unwrap_or(1.0)),
            editeur: None,
            quittees: Vec::new(),
            recreations: Vec::new(),
            images: Images::nouvelles(magasin.emplacement().racine().to_owned()),
            coffre: EcranCoffre::default(),
            deverrouillage: Deverrouillage::default(),
            reverrouillage_minutes: config.reverrouillage_minutes,
            derniere_activite: Instant::now(),
            page_precedente: None,
            items: Arc::new(Vec::new()),
            index: HashMap::new(),
            meta: MetaPc::default(),
            arbo: Arborescence::default(),
            choix: Choix::default(),
            memoire_ecrite: memoire.clone(),
            memoire,
            veilles,
            recherche: String::new(),
            recherche_faite: String::new(),
            resultats: Vec::new(),
            dialogue: None,
            erreur: None,
            message: None,
            temporaire: Default::default(),
            globale: None,
            compte_mots: None,
            derniere_synchro: String::new(),
            reperes: panneaux::Reperes::default(),
            sous_menu_a_ouvrir: None,
            dialogue_vu: None,
            actions: Vec::new(),
        };
        vue.rafraichir();
        vue
    }

    /// Essais : texte du champ de recherche de la colonne des pages.
    #[cfg(test)]
    pub(crate) fn poser_recherche(&mut self, texte: &str) {
        self.recherche = texte.to_owned();
    }

    /// Relit les données et recalcule l'arborescence et ce qui est ouvert.
    pub fn rafraichir(&mut self) {
        match self.magasin.lire() {
            Ok(items) => {
                self.trousseau.fermer_perimes(&items);
                self.items = items;
            }
            Err(e) => self.erreur = Some(e.to_string()),
        }
        // Sans attendre le verrou : la synchronisation ou le connecteur IA peut le tenir
        // plusieurs secondes, et l'écran se figerait.
        if let Some(meta) = self.magasin.lire_fichier_sans_attendre::<MetaPc>() {
            self.meta = meta;
        }
        self.index = self
            .items
            .iter()
            .enumerate()
            .map(|(i, item)| (item.id.clone(), i))
            .collect();
        self.suivre_les_reunions();
        self.arbo = Arborescence::calculer(&self.items, &self.meta);
        self.appliquer_tris();
        self.choix = selection::choisir(&self.arbo, &self.memoire);
        self.recherche_faite.clear();
        self.suivre_changements_externes();
    }

    /// Un dossier ou une page réuni à son double par la synchronisation (D-066) : ce qui en est
    /// ouvert le reste, sous le nouvel identifiant.
    fn suivre_les_reunions(&mut self) {
        let (index, magasin) = (&self.index, &self.magasin);
        let nouveau = |id: &str| {
            (!index.contains_key(id))
                .then(|| magasin.identifiant_actuel(id))
                .flatten()
        };
        self.memoire.suivre(&|id: &mut String| {
            if let Some(actuel) = nouveau(id) {
                *id = actuel;
            }
        });
        for ed in self.editeur.iter_mut().chain(self.quittees.iter_mut()) {
            if let Some(id) = nouveau(ed.id()) {
                self.images.liberer(ed.proprietaire());
                ed.reunie(id);
            }
        }
        if let Some(page) = self.page_precedente.as_mut()
            && let Some(id) = nouveau(page)
        {
            *page = id;
        }
    }

    /// Une réponse du fil désigne la page par l'identifiant qu'elle avait à l'envoi.
    fn identifiant_de(&self, page: &str) -> String {
        self.magasin
            .identifiant_actuel(page)
            .unwrap_or_else(|| page.to_owned())
    }

    /// Réglages relus dans `config.json` (changés par l'autre mode ou une autre fenêtre).
    pub fn relire_reglages(&mut self, config: &Config) {
        self.reverrouillage_minutes = config.reverrouillage_minutes;
    }

    fn item(&self, id: &str) -> Option<&Item> {
        self.index.get(id).and_then(|&i| self.items.get(i))
    }

    /// Élément fermé à clé : protégé et son coffre n'est pas ouvert.
    fn verrouille(&self, id: &str) -> bool {
        self.item(id).is_some_and(|item| {
            item.est_protege()
                && item
                    .lock_owner_id
                    .as_deref()
                    .is_none_or(|porteur| !self.trousseau.est_ouvert(porteur))
        })
    }

    fn portefeuille(&self) -> Option<&Portefeuille> {
        self.choix
            .portefeuille
            .and_then(|i| self.arbo.portefeuilles.get(i))
    }

    fn section(&self) -> Option<&Section> {
        let p = self.portefeuille()?;
        self.choix.section.and_then(|i| p.sections.get(i))
    }

    /// « Portefeuille › Section › Page » (fil d'Ariane de la barre de titre).
    pub fn fil_d_ariane(&self) -> String {
        let mut parties: Vec<&str> = Vec::new();
        if let Some(p) = self.portefeuille() {
            parties.push(&p.titre);
        }
        if let Some(s) = self.section() {
            let masque = s.id.as_deref().is_some_and(|id| self.nom_masque(id));
            parties.push(if masque { protection::NOM_MASQUE } else { &s.titre });
        }
        if let Some(page) = self.choix.page.as_deref().and_then(|id| self.item(id)) {
            parties.push(if self.nom_masque(&page.id) {
                protection::NOM_MASQUE
            } else {
                &page.title
            });
        }
        parties.join(" › ")
    }

    /// Zone centrale de la barre de titre : fil d'Ariane, « Synchroniser » et menu ☰.
    pub fn barre_titre(&mut self, ui: &mut Ui, theme: &Theme) -> SortieBarre {
        let mut sortie = SortieBarre::default();
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.style_mut().visuals.override_text_color = Some(theme.texte);
            let reponse = ui
                .menu_button(RichText::new("☰").size(16.0).color(theme.texte), |ui| {
                    self.menu(ui, &mut sortie);
                })
                .response
                .on_hover_text(INFOBULLE_MENU);
            // Alt+lettre (comme les menus du mode rapide) : le menu ☰ s'ouvre sur ce sous-menu.
            // Touches de modification exactes (FR-120) : Alt+Maj+F n'ouvre pas Fichier.
            for (rang, (_, raccourci)) in MENUS.iter().enumerate() {
                if ui.input_mut(|i| crate::menus::consommer_exact(i, raccourci)) {
                    egui::Popup::open_id(ui.ctx(), egui::Popup::default_response_id(&reponse));
                    self.sous_menu_a_ouvrir = Some(rang);
                    ui.ctx().request_repaint();
                }
            }
            sortie.synchroniser = ui
                .button("Synchroniser")
                .on_hover_text("Synchroniser maintenant avec les sources")
                .clicked();
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.add(
                    egui::Label::new(
                        RichText::new(self.fil_d_ariane())
                            .size(13.0)
                            .color(theme.texte_secondaire),
                    )
                    .truncate()
                    .selectable(false),
                );
            });
        });
        sortie
    }

    fn menu(&mut self, ui: &mut Ui, sortie: &mut SortieBarre) {
        let page = self.choix.page.clone();
        let titre_page = page
            .as_deref()
            .and_then(|id| self.item(id))
            .map(|i| i.title.clone());
        let sections_possibles = self.portefeuille().is_some_and(|p| p.id.is_some());
        let sous_menu = ui.menu_button(MENUS[0].0, |ui| {
            if ui
                .add_enabled(self.section().is_some(), egui::Button::new("Nouvelle page"))
                .clicked()
            {
                self.actions.push(Action::NouvellePage);
            }
            if ui
                .add_enabled(sections_possibles, egui::Button::new("Nouvelle section"))
                .clicked()
            {
                self.actions.push(Action::NouvelleSection);
            }
            if ui.button("Nouveau portefeuille…").clicked() {
                self.actions.push(Action::DemanderNouveauPortefeuille);
            }
            ui.separator();
            if ui
                .add(egui::Button::new("Rechercher partout…").shortcut_text("Ctrl+Maj+F"))
                .clicked()
            {
                self.actions.push(Action::RechercheGlobale);
            }
            ui.separator();
            if ui
                .add_enabled(
                    !self.trousseau.ids_ouverts().is_empty(),
                    egui::Button::new("Verrouiller tout"),
                )
                .clicked()
            {
                sortie.verrouiller_tout = true;
            }
            ui.separator();
            if ui.button("Dossier des notes…").clicked() {
                sortie.dossier_notes = true;
            }
            ui.separator();
            sortie.quitter = ui.button("Quitter").clicked();
        });
        self.ouvrir_sous_menu(ui, 0, &sous_menu.response);
        let sous_menu = ui.menu_button(MENUS[1].0, |ui| {
            let (renommer, supprimer) = match (&page, &titre_page) {
                (Some(id), Some(titre)) => (
                    Some(Action::DemanderRenommage {
                        id: id.clone(),
                        titre: titre.clone(),
                    }),
                    Some(Action::DemanderSuppression {
                        id: id.clone(),
                        titre: titre.clone(),
                    }),
                ),
                _ => (None, None),
            };
            if ui
                .add_enabled(renommer.is_some(), egui::Button::new("Renommer la page…"))
                .clicked()
                && let Some(a) = renommer
            {
                self.actions.push(a);
            }
            if ui
                .add_enabled(supprimer.is_some(), egui::Button::new("Supprimer la page…"))
                .clicked()
                && let Some(a) = supprimer
            {
                self.actions.push(a);
            }
        });
        self.ouvrir_sous_menu(ui, 1, &sous_menu.response);
        let sous_menu = ui.menu_button(MENUS[2].0, |ui| {
            let replie = self.memoire.portefeuilles_replies;
            let libelle = if replie {
                "Déplier les portefeuilles"
            } else {
                "Replier les portefeuilles"
            };
            if ui.button(libelle).clicked() {
                self.actions.push(Action::ReplierPortefeuilles(!replie));
            }
            sortie.couleurs = ui.button("Couleurs…").clicked();
        });
        self.ouvrir_sous_menu(ui, 2, &sous_menu.response);
        let sous_menu = ui.menu_button(MENUS[3].0, |ui| {
            sortie.nouveautes = ui.button("Nouveautés").clicked();
        });
        self.ouvrir_sous_menu(ui, 3, &sous_menu.response);
    }

    /// Ouvre le sous-menu `rang` du menu ☰ s'il a été demandé au clavier (Alt+lettre).
    fn ouvrir_sous_menu(&mut self, ui: &Ui, rang: usize, bouton: &egui::Response) {
        if self.sous_menu_a_ouvrir == Some(rang) {
            self.sous_menu_a_ouvrir = None;
            let id = egui::containers::menu::SubMenu::id_from_widget_id(bouton.id);
            egui::containers::menu::MenuState::from_ui(ui, |etat, _| etat.open_item = Some(id));
            ui.ctx().request_repaint();
        }
    }

    /// Affiche la vue sous la barre de titre et applique les actions de l'image ; `sources`
    /// dessine l'état des sources de synchronisation en bas de la colonne des portefeuilles.
    pub fn afficher(&mut self, ctx: &egui::Context, theme: &Theme, sources: &mut dyn FnMut(&mut Ui)) {
        let maintenant = Instant::now();
        let mut relire = self.recevoir(maintenant);
        relire |= self.veilles.iter().any(Veille::a_change);
        if self.deverrouillage.suivre() {
            relire = true;
            self.reessayer_apres_deverrouillage();
        }
        if relire {
            self.rafraichir();
        }
        // Délai déjà dépassé (réveil du PC) : ce geste ne le fait pas repartir, `suivre_protection`
        // referme d'abord les coffres.
        if ctx.input(|i| !i.events.is_empty()) && !self.reverrouillage_du(maintenant) {
            self.derniere_activite = maintenant;
        }
        self.suivre_protection(maintenant, ctx);
        self.suivre_editeur(maintenant);
        self.reperes.commencer();
        // Avant l'éditeur : Ctrl+Maj+F ne doit pas lui parvenir.
        self.afficher_organisation(ctx, theme);
        // Barre d'état d'abord : elle prend toute la largeur sous les colonnes.
        self.afficher_etat(ctx, theme);
        portefeuilles::afficher(self, ctx, theme, sources);
        sections::afficher(self, ctx, theme);
        pages::afficher(self, ctx, theme);
        self.afficher_page(ctx, theme);
        self.afficher_dialogue(ctx, theme);
        if let Some(operation) = self.coffre.afficher(ctx, theme) {
            self.envoyer_coffre(operation);
        }
        self.passer_de_panneau(ctx);
        self.reperer_le_focus(ctx, theme.accent);
        self.clavier(ctx);
        let actions = std::mem::take(&mut self.actions);
        if !actions.is_empty() {
            for action in actions {
                self.appliquer(action);
            }
            self.rafraichir();
        }
        self.ecrire_pages(Instant::now(), ctx);
        self.retenir(ctx);
    }

    /// À chaque image où le mode rapide est affiché : les réponses du fil d'écriture sont lues et
    /// le texte en attente part, comme si la vue était à l'écran. Sans cela, une écriture finie
    /// restait « en cours » : fermeture retardée par une fausse alerte, changement de dossier
    /// refusé.
    pub fn suivre_en_fond(&mut self, ctx: &egui::Context) {
        let maintenant = Instant::now();
        // L'inactivité est alors l'affaire du mode rapide, qui partage le trousseau.
        if ctx.input(|i| !i.events.is_empty()) {
            self.derniere_activite = maintenant;
        }
        if self.recevoir(maintenant) {
            self.rafraichir();
        }
        self.ecrire_pages(maintenant, ctx);
    }

    /// Tab / Maj+Tab sur la page choisie : sous-page de la précédente / promotion (FR-055).
    fn clavier(&mut self, ctx: &egui::Context) {
        if self.dialogue.is_some() || ctx.wants_keyboard_input() {
            return;
        }
        let Some(page) = self.choix.page.clone() else {
            return;
        };
        let (tab, maj_tab) = ctx.input_mut(|i| {
            let maj_tab = i.consume_key(egui::Modifiers::SHIFT, egui::Key::Tab);
            (i.consume_key(egui::Modifiers::NONE, egui::Key::Tab), maj_tab)
        });
        if tab {
            self.actions.push(Action::FaireSousPage(page));
        } else if maj_tab {
            self.actions.push(Action::Promouvoir(page));
        }
    }

    /// Applique une action ; une erreur s'affiche dans la vue, rien n'est perdu.
    fn appliquer(&mut self, action: Action) {
        let resultat: Result<(), String> = match action {
            Action::ChoisirPortefeuille(cle) => {
                self.memoire.portefeuille = Some(cle);
                self.recherche.clear();
                Ok(())
            }
            Action::ChoisirSection(cle) => {
                if let Some(p) = self.portefeuille() {
                    let cle_p = cle_portefeuille(p);
                    self.memoire.sections.insert(cle_p, cle);
                }
                Ok(())
            }
            Action::ChoisirPage(id) => {
                self.choisir_page(id);
                Ok(())
            }
            Action::ReplierPortefeuilles(replie) => {
                self.memoire.portefeuilles_replies = replie;
                Ok(())
            }
            Action::DemanderNouveauPortefeuille => {
                self.dialogue = Some(Dialogue::NouveauPortefeuille {
                    titre: String::new(),
                    couleur: prochaine_couleur(self.arbo.portefeuilles.len()),
                });
                Ok(())
            }
            Action::CreerPortefeuille { titre, couleur } => {
                self.ecrire(OperationVue::CreerPortefeuille { titre, couleur });
                Ok(())
            }
            Action::NouvelleSection => self.nouvelle_section(),
            Action::NouveauGroupe(parent) => self.nouveau_groupe(parent),
            Action::NouvellePage => self.nouvelle_page(None),
            Action::NouvelleSousPage(mere) => self.nouvelle_page(Some(mere)),
            Action::DemanderRenommage { id, titre } => {
                self.dialogue = Some(Dialogue::Renommer { id, titre });
                Ok(())
            }
            Action::Renommer { id, titre } => {
                self.ecrire(OperationVue::Renommer { id, titre });
                Ok(())
            }
            Action::Colorer { id, couleur } => {
                self.ecrire(OperationVue::Colorer { id, couleur });
                Ok(())
            }
            Action::DemanderSuppression { id, titre } => {
                self.dialogue = Some(Dialogue::Supprimer { id, titre });
                Ok(())
            }
            Action::Supprimer(id) => {
                self.ecrire(OperationVue::Supprimer { id });
                Ok(())
            }
            Action::FaireSousPage(id) => self.faire_sous_page(&id),
            Action::Promouvoir(page) => {
                self.ecrire(OperationVue::Promouvoir { page });
                Ok(())
            }
            Action::Deplacer { id, parent } => self.deplacer(&id, parent.as_deref(), false),
            Action::SortirDuCoffre { id, parent } => self.deplacer(&id, parent.as_deref(), true),
            Action::Reordonner(ids) => self.reordonner(&ids),
            Action::Coffre { genre, id } => {
                self.demander_coffre(genre, &id);
                Ok(())
            }
            Action::Trier { section, tri } => {
                self.trier(section, tri);
                Ok(())
            }
            Action::Epingler { id, epingle } => {
                self.ecrire(OperationVue::Epingler { id, epingle });
                Ok(())
            }
            Action::DemanderTemporaire(id) => {
                self.demander_temporaire(&id);
                Ok(())
            }
            Action::RechercheGlobale => {
                self.ouvrir_recherche_globale();
                Ok(())
            }
            Action::OuvrirPage(id) => self.ouvrir_page_partout(&id),
        };
        if let Err(message) = resultat {
            self.erreur = Some(message);
        }
        // Ce qui est choisi peut avoir changé : recalculé au rafraîchissement qui suit.
        self.choix = selection::choisir(&self.arbo, &self.memoire);
    }

    fn choisir_page(&mut self, id: String) {
        let Some(p) = self.portefeuille() else { return };
        let cle_p = cle_portefeuille(p);
        // Une page trouvée par la recherche peut être dans une autre section.
        let section = p
            .sections
            .iter()
            .find(|s| selection::contient_page(&s.entrees, &id))
            .map(cle_section);
        if let Some(cle_s) = section {
            self.memoire.sections.insert(cle_p.clone(), cle_s);
        }
        self.memoire.pages.insert(cle_p, id);
    }

    fn nouvelle_section(&mut self) -> Result<(), String> {
        let Some(p) = self.portefeuille() else {
            return Ok(());
        };
        let Some(parent) = p.id.clone() else {
            return Ok(());
        };
        let (cle_p, couleur) = (cle_portefeuille(p), prochaine_couleur(p.sections.len()));
        // La section créée s'ouvre, proposée au renommage, à la réponse du fil.
        self.ecrire(OperationVue::CreerSection {
            portefeuille: parent,
            cle_portefeuille: cle_p,
            titre: NOUVELLE_SECTION.to_owned(),
            couleur,
        });
        Ok(())
    }

    fn nouveau_groupe(&mut self, parent: String) -> Result<(), String> {
        if self.verrouille(&parent) {
            return Err("Ce dossier est protégé et verrouillé. Déverrouillez-le d’abord.".to_owned());
        }
        self.ecrire(OperationVue::CreerGroupe {
            parent,
            titre: NOUVEAU_GROUPE.to_owned(),
        });
        Ok(())
    }

    fn nouvelle_page(&mut self, mere: Option<String>) -> Result<(), String> {
        let (Some(p), Some(s)) = (self.portefeuille(), self.section()) else {
            return Ok(());
        };
        // Une sous-page naît dans le dossier de sa mère.
        let parent = match &mere {
            Some(m) => self.item(m).and_then(|i| i.parent_id.clone()),
            None => selection::parent_des_pages(p, s),
        };
        // La page créée s'ouvre, proposée au renommage, à la réponse du fil.
        self.ecrire(OperationVue::CreerPage {
            parent,
            mere,
            titre: NOUVELLE_PAGE.to_owned(),
        });
        Ok(())
    }

    fn faire_sous_page(&mut self, id: &str) -> Result<(), String> {
        let Some(s) = self.section() else {
            return Ok(());
        };
        match selection::soeur_precedente(&s.entrees, id).map(|p| p.id.clone()) {
            Some(mere) => {
                self.ecrire(OperationVue::FaireSousPage {
                    page: id.to_owned(),
                    mere,
                });
                Ok(())
            }
            None => Err("Aucune page au-dessus pour en faire la sous-page.".to_owned()),
        }
    }

    /// Déplace un élément ; une page emmène ses sous-pages (même dossier que leur mère, la
    /// relation de `meta-pc.json` reste donc valable), dans la même transaction (FR-056). Hors du
    /// coffre où il est rangé, il serait enregistré sans chiffrement : demandé d'abord, sauf
    /// `confirme`.
    fn deplacer(&mut self, id: &str, parent: Option<&str>, confirme: bool) -> Result<(), String> {
        let sous_pages: Vec<String> = self
            .arbo
            .portefeuilles
            .iter()
            .flat_map(|p| &p.sections)
            .flat_map(|s| selection::pages_a_plat(&s.entrees))
            .find(|page| page.id == id)
            .map(|page| {
                page.sous_pages
                    .iter()
                    .flat_map(|sous| {
                        let mut ids = vec![sous.id.clone()];
                        ids.extend(sous.sous_pages.iter().map(|p| p.id.clone()));
                        ids
                    })
                    .collect()
            })
            .unwrap_or_default();
        let ids: Vec<String> = std::iter::once(id.to_owned()).chain(sous_pages).collect();
        self.deplacement_permis(&ids, parent)?;
        if !confirme && self.perd_sa_protection(id, parent) {
            self.dialogue = Some(Dialogue::SortirDuCoffre {
                id: id.to_owned(),
                parent: parent.map(str::to_owned),
                titre: self.item(id).map(|i| i.title.clone()).unwrap_or_default(),
            });
            return Ok(());
        }
        self.ecrire(OperationVue::Deplacer {
            ids,
            parent: parent.map(str::to_owned),
        });
        Ok(())
    }

    fn reordonner(&mut self, ids: &[String]) -> Result<(), String> {
        let positions: Vec<(String, i32)> = ids
            .iter()
            .enumerate()
            .map(|(rang, id)| (id.clone(), i32::try_from(rang).unwrap_or(i32::MAX)))
            .filter(|(id, position)| self.item(id).is_some_and(|i| i.position != *position))
            .collect();
        if !positions.is_empty() {
            self.ecrire(OperationVue::Positions(positions));
        }
        Ok(())
    }

    /// Envoie la mémoire au fil d'écriture si elle a changé (jamais pendant un glisser, une
    /// seule écriture à la fois ; après un échec, nouvel essai une seconde plus tard).
    fn retenir(&mut self, ctx: &egui::Context) {
        if self.memoire == self.memoire_ecrite
            || self.memoire_en_vol.is_some()
            || ctx.input(|i| i.pointer.any_down())
        {
            return;
        }
        if let Some(essai) = self.essai_memoire {
            let maintenant = Instant::now();
            if maintenant < essai {
                ctx.request_repaint_after(essai - maintenant);
                return;
            }
        }
        let memoire = self.memoire.clone();
        let jeton = self.ecrire(OperationVue::Memoire(memoire.clone()));
        self.memoire_en_vol = Some((jeton, memoire));
    }

    /// Zoom du texte affiché : envoyé à `config.json` une demi-seconde après son dernier
    /// changement (même règle que le mode rapide). Rend vrai s'il a envoyé.
    pub fn suivre_zoom(&mut self, zoom: f32, maintenant: Instant, ctx: Option<&egui::Context>) -> bool {
        let Some(zoom) = self.suivi_zoom.suivre(zoom, maintenant, ctx) else {
            return false;
        };
        self.ecrivain
            .envoyer(crate::onglets::ecrivain::Demande::Zoom { zoom });
        true
    }

    /// Note la largeur de la colonne des portefeuilles (arrondie au point).
    fn noter_largeur(&mut self, largeur: f32) {
        let largeur = largeur.round();
        let actuelle = self
            .memoire
            .largeur_portefeuilles
            .unwrap_or(defaut_portefeuilles());
        if (largeur - actuelle).abs() >= 1.0 {
            self.memoire.largeur_portefeuilles = Some(largeur);
        }
    }

    /// Résultats de la recherche dans le portefeuille ouvert (recalculés si la requête change).
    fn resultats(&mut self) -> &[Resultat] {
        if self.recherche != self.recherche_faite {
            self.recherche_faite = self.recherche.clone();
            self.resultats = match self.portefeuille() {
                Some(p) if !self.recherche.trim().is_empty() => {
                    let ids: std::collections::HashSet<&str> = p
                        .sections
                        .iter()
                        .flat_map(|s| selection::pages_a_plat(&s.entrees))
                        .map(|page| page.id.as_str())
                        .collect();
                    let options = recherche::Options {
                        dans: p.id.clone(),
                        limite: 0,
                    };
                    recherche::rechercher(&self.items, &self.trousseau, &self.recherche, &options)
                        .unwrap_or_default()
                        .into_iter()
                        .filter(|r| ids.contains(r.id.as_str()))
                        // Rien de ce qui est rangé sous un coffre fermé (FR-111).
                        .filter(|r| !self.nom_masque(&r.id))
                        .take(RESULTATS_MAX)
                        .collect()
                }
                _ => Vec::new(),
            };
        }
        &self.resultats
    }

    fn afficher_dialogue(&mut self, ctx: &egui::Context, theme: &Theme) {
        let Some(dialogue) = self.dialogue.as_mut() else {
            self.dialogue_vu = None;
            return;
        };
        // Fenêtre qui s'ouvre (ou en remplace une autre) : son champ choisit tout son texte.
        let cle = match dialogue {
            Dialogue::NouveauPortefeuille { .. } => "portefeuille".to_owned(),
            Dialogue::Renommer { id, .. } => format!("renommer {id}"),
            Dialogue::Supprimer { id, .. } => format!("supprimer {id}"),
            Dialogue::SortirDuCoffre { id, .. } => format!("sortir {id}"),
        };
        let premier = self.dialogue_vu.as_deref() != Some(cle.as_str());
        // Le champ n'a son état qu'après sa première image : son texte est choisi à la suivante.
        let mut vu = matches!(
            dialogue,
            Dialogue::Supprimer { .. } | Dialogue::SortirDuCoffre { .. }
        );
        let (mut valider, mut annuler) = (false, false);
        egui::Modal::new(egui::Id::new("vue-complete-dialogue")).show(ctx, |ui| {
            ui.set_width(340.0);
            match dialogue {
                Dialogue::NouveauPortefeuille { titre, couleur } => {
                    ui.label(RichText::new("Nouveau portefeuille").strong().color(theme.texte));
                    ui.add_space(6.0);
                    let (entree, choisi) = champ_du_dialogue(ui, titre, Some("Nom du portefeuille"), premier);
                    valider |= entree;
                    vu |= choisi;
                    ui.add_space(6.0);
                    if let Some(c) = grille_couleurs(ui, *couleur) {
                        *couleur = c;
                    }
                }
                Dialogue::Renommer { titre, .. } => {
                    ui.label(RichText::new("Renommer").strong().color(theme.texte));
                    ui.add_space(6.0);
                    let (entree, choisi) = champ_du_dialogue(ui, titre, None, premier);
                    valider |= entree;
                    vu |= choisi;
                }
                Dialogue::Supprimer { titre, .. } => {
                    ui.label(
                        RichText::new(format!("Supprimer « {titre} » ?"))
                            .strong()
                            .color(theme.texte),
                    );
                    ui.label(
                        RichText::new("Il ira dans la corbeille, avec tout ce qu’il contient.")
                            .color(theme.texte_secondaire),
                    );
                }
                Dialogue::SortirDuCoffre { titre, .. } => {
                    ui.label(
                        RichText::new(format!("Sortir « {titre} » de son dossier protégé ?"))
                            .strong()
                            .color(theme.texte),
                    );
                    ui.label(
                        RichText::new(
                            "À son nouvel emplacement, il ne sera plus protégé par un mot de passe : \
                             son contenu sera enregistré sans chiffrement.",
                        )
                        .color(theme.avertissement),
                    );
                }
            }
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                let libelle = match dialogue {
                    Dialogue::NouveauPortefeuille { .. } => "Créer",
                    Dialogue::Renommer { .. } => "Renommer",
                    Dialogue::Supprimer { .. } => "Supprimer",
                    Dialogue::SortirDuCoffre { .. } => "Déplacer",
                };
                valider |= ui.button(libelle).clicked();
                annuler = ui.button("Annuler").clicked();
            });
        });
        if premier && vu {
            self.dialogue_vu = Some(cle);
        }
        let ferme = if valider {
            let ferme = self.dialogue.take();
            let action = match ferme.clone() {
                Some(Dialogue::NouveauPortefeuille { titre, couleur }) => {
                    Some(Action::CreerPortefeuille { titre, couleur })
                }
                Some(Dialogue::Renommer { id, titre }) => Some(Action::Renommer { id, titre }),
                Some(Dialogue::Supprimer { id, .. }) => Some(Action::Supprimer(id)),
                Some(Dialogue::SortirDuCoffre { id, parent, .. }) => {
                    Some(Action::SortirDuCoffre { id, parent })
                }
                None => None,
            };
            self.actions.extend(action);
            ferme
        } else if annuler || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.dialogue.take()
        } else {
            None
        };
        let Some(ferme) = ferme else { return };
        self.dialogue_vu = None;
        // Page renommée (dont la page neuve proposée au renommage, validée ou non) : le clavier
        // revient à son texte, on y écrit sans cliquer (FR-121).
        if let Dialogue::Renommer { id, .. } = &ferme
            && let Some(ed) = self.editeur.as_mut().filter(|e| e.id() == id)
        {
            ed.redaction_mut().demander_focus();
        }
    }
}

/// Le champ unique d'une petite fenêtre (nouveau portefeuille, renommer) ; rend (Entrée l'a
/// validé, son texte vient d'être choisi) (FR-121). Il garde le clavier (un clic sur une couleur
/// ne le lui prend pas) ; à l'ouverture (`premier`), tout son texte est choisi, comme le
/// renommage de l'Explorateur : on tape directement le nouveau nom.
fn champ_du_dialogue(ui: &mut Ui, texte: &mut String, aide: Option<&str>, premier: bool) -> (bool, bool) {
    let id = egui::Id::new("vue-complete-dialogue-champ");
    let mut champ = egui::TextEdit::singleline(texte).id(id);
    if let Some(aide) = aide {
        champ = champ.hint_text(aide);
    }
    let reponse = ui.add(champ);
    // egui retire le clavier au champ à l'appui sur Entrée : `lost_focus` doit être lu **avant**
    // de lui rendre le clavier, sinon Entrée ne valide jamais.
    let entree = reponse.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
    let mut choisi = false;
    if premier && let Some(mut etat) = egui::text_edit::TextEditState::load(ui.ctx(), id) {
        let tout = egui::text::CCursorRange::two(
            egui::text::CCursor::new(0),
            egui::text::CCursor::new(texte.chars().count()),
        );
        etat.cursor.set_char_range(Some(tout));
        etat.store(ui.ctx(), id);
        choisi = true;
    }
    if !entree && !reponse.has_focus() {
        reponse.request_focus();
    }
    (entree, choisi)
}

/// Titre d'une section créée (proposée au renommage).
pub(super) const NOUVELLE_SECTION: &str = "Nouvelle section";
/// Titre d'un groupe de pages créé (proposé au renommage, FR-149).
pub(super) const NOUVEAU_GROUPE: &str = "Nouveau groupe";
/// Titre d'une page créée (proposée au renommage).
pub(super) const NOUVELLE_PAGE: &str = "Nouvelle page";

/// Largeur par défaut de la colonne des portefeuilles.
fn defaut_portefeuilles() -> f32 {
    (LARGEUR_PORTEFEUILLES.start() + LARGEUR_PORTEFEUILLES.end()) / 2.0
}

/// Couleur proposée pour le n-ième élément créé : on parcourt la palette sans la couleur 0
/// (neutre).
pub fn prochaine_couleur(deja: usize) -> i32 {
    i32::try_from(deja % (PALETTE.len() - 1) + 1).unwrap_or(1)
}

/// Grille des 29 couleurs ; rend la couleur cliquée.
pub(crate) fn grille_couleurs(ui: &mut Ui, actuelle: i32) -> Option<i32> {
    let mut choisie = None;
    let cote = 18.0;
    egui::Grid::new(ui.next_auto_id())
        .spacing(vec2(4.0, 4.0))
        .show(ui, |ui| {
            for (i, couleur) in PALETTE.iter().enumerate() {
                let index = i32::try_from(i).unwrap_or(0);
                let (rect, reponse) = ui.allocate_exact_size(vec2(cote, cote), Sense::click());
                // Infobulle : le nom de la teinte, comme les pastilles du ruban (FR-119).
                let reponse = match crate::redaction::ruban::NOMS_TEINTES.get(i) {
                    Some(nom) => reponse.on_hover_text(*nom),
                    None => reponse,
                };
                ui.painter().rect_filled(rect, CornerRadius::same(3), *couleur);
                // Le blanc est bordé pour rester visible sur un fond clair (comme Android).
                if couleur.r() > 0xf0 && couleur.g() > 0xf0 && couleur.b() > 0xf0 {
                    ui.painter().rect_stroke(
                        rect,
                        CornerRadius::same(3),
                        egui::Stroke::new(1.0_f32, ui.visuals().weak_text_color()),
                        egui::StrokeKind::Inside,
                    );
                }
                if index == actuelle {
                    ui.painter().rect_stroke(
                        rect.expand(1.5),
                        CornerRadius::same(4),
                        egui::Stroke::new(2.0_f32, ui.visuals().strong_text_color()),
                        egui::StrokeKind::Outside,
                    );
                }
                if reponse.clicked() {
                    choisie = Some(index);
                }
                if (i + 1) % 10 == 0 {
                    ui.end_row();
                }
            }
        });
    choisie
}

/// Texte aligné à gauche et centré verticalement dans `zone` (tronqué s'il déborde).
pub(crate) fn etiquette(ui: &mut Ui, zone: Rect, texte: egui::Label) {
    let constructeur = egui::UiBuilder::new()
        .max_rect(zone)
        .layout(Layout::left_to_right(Align::Center));
    ui.scope_builder(constructeur, |ui| {
        ui.add(texte);
    });
}

/// Triangle d'un groupe repliable, centré sur `centre` : pointe à droite (fermé) ou en bas
/// (ouvert).
pub(crate) fn triangle(peintre: &Painter, centre: egui::Pos2, ouvert: bool, couleur: Color32) {
    let points = if ouvert {
        vec![
            pos2(centre.x - 4.0, centre.y - 2.0),
            pos2(centre.x + 4.0, centre.y - 2.0),
            pos2(centre.x, centre.y + 3.0),
        ]
    } else {
        vec![
            pos2(centre.x - 2.0, centre.y - 4.0),
            pos2(centre.x + 3.0, centre.y),
            pos2(centre.x - 2.0, centre.y + 4.0),
        ]
    };
    peintre.add(egui::Shape::convex_polygon(points, couleur, egui::Stroke::NONE));
}

/// Cadenas dessiné dans `rect` (élément protégé).
pub(crate) fn cadenas(peintre: &Painter, rect: Rect, couleur: Color32) {
    let c = rect.center();
    let corps = Rect::from_center_size(pos2(c.x, c.y + 2.0), vec2(9.0, 7.0));
    peintre.rect_filled(corps, CornerRadius::same(1), couleur);
    let anse = Rect::from_min_max(pos2(c.x - 3.0, c.y - 5.0), pos2(c.x + 3.0, c.y - 1.0));
    peintre.rect_stroke(
        anse,
        CornerRadius {
            nw: 3,
            ne: 3,
            sw: 0,
            se: 0,
        },
        egui::Stroke::new(1.5_f32, couleur),
        egui::StrokeKind::Middle,
    );
}

/// Instant présent (epoch ms), pour les dates relatives.
pub(crate) fn maintenant_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}
