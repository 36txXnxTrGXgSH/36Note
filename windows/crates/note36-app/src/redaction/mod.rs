//! Zone de rédaction des notes rapides (FR-032), façon Notepad++ : marge des numéros de ligne,
//! ligne du curseur surlignée, police à chasse fixe, lignes de 22 px.
//!
//! Widget propre plutôt que `TextEdit` d'egui (décision consignée dans `docs/ARCHITECTURE.md`) :
//! le texte édité est un [`Document`] (blocs Android projetés en lignes, FR-029), avec des
//! lignes atomiques (tableaux, images) que `TextEdit` ne sait pas représenter, et une marge de
//! numéros qui doit suivre les lignes **logiques** même quand le retour automatique les replie.
//!
//! Chaque ligne logique est mise en page à part (un `Galley` egui par ligne). Seules les lignes
//! visibles sont mises en page à chaque image ; les autres sont placées d'après le nombre de
//! rangées déjà mesuré pour le même texte, ou à défaut d'après une estimation (chasse fixe).
//!
//! Mises en forme, puces, numéros et liens : voir [`mise_en_forme`] et [`liens`] (FR-033).
//! Ce que le mode rapide ne modifie pas (couleurs, images, blocs inconnus…) reste intact et
//! affiché, avec le bandeau « Ouvrir dans la vue complète » : voir [`hors_rapide`] (FR-038).
//! Tableaux (grille, saisie par cellule, menu contextuel) : voir [`tableau`] (FR-036).

pub mod barre;
mod centrage;
mod edition;
mod hors_rapide;
mod html;
mod image_page;
mod image_vue;
mod images_cellules;
mod liens;
pub(crate) mod menu_contextuel;
mod menu_image;
pub(crate) mod menu_styles;
mod mesures;
mod mise_en_forme;
mod page;
pub(crate) mod polices;
mod rechargement;
mod recherche;
mod rendu;
pub mod ruban;
mod styles_texte;
mod tableau;
mod tableau_page;
pub mod vue_page;

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use egui::output::IMEOutput;
use egui::text::CCursor;
use egui::{
    Align, Align2, Context, CursorIcon, Event, EventFilter, FontId, Galley, Id, ImeEvent, Key, Layout,
    Modifiers, Pos2, Rect, RichText, Sense, Stroke, Ui, UiBuilder, Vec2, pos2, vec2,
};

use note36_core::lignes::{Document, GenreLigne, Position};
use note36_core::modele::{BlockType, ImageRef};
use note36_core::styles::Attribut;

pub use edition::Edition;
pub use mesures::BARRE_ETAT;
pub use polices::{Polices, installer as installer_polices};

// Branché dans la vue complète par la colonne des pages (FR-055).
#[allow(unused_imports)]
pub use image_page::RefusImage;
pub use page::{
    ChoixSuppression, DemandeEcriture, DemandeImage, EditeurPage, EtatPage, InsertionImages, Recreation,
};
#[cfg(test)]
pub use page::{PressePapiers, simuler_fichiers_choisis, simuler_presse_papiers};

use crate::images::{Etat, Images, Proprietaire, Zone, lire_et_decoder, taille_affichee};
use crate::mode::Mode;
use crate::theme::Theme;
use mesures::{
    INTERIEUR_DROITE, INTERIEUR_GAUCHE, INTERIEUR_HAUT, MARGE_BORDURE, MARGE_NUMEROS_BORD, largeur_marge,
    rangees_estimees,
};

/// Retrait du curseur en haut et en bas de sa rangée de 22 px.
const RETRAIT_CURSEUR: f32 = 3.0;
/// Épaisseur du curseur.
const LARGEUR_CURSEUR: f32 = 1.5;
/// Hauteur du bandeau « mises en forme de la vue complète » (FR-038).
pub const BANDEAU: f32 = 22.0;
/// Taille minimale du cadre d'une image non affichable (celle du module `images`).
const CADRE_ECHEC: Vec2 = vec2(200.0, 40.0);
/// Une opération du menu contextuel sur un tableau (FR-036).
type OperationTableau = Box<dyn FnOnce(&mut note36_core::modele::TableData)>;

/// Durée d'un avis (geste refusé), en secondes.
const DUREE_AVIS: f64 = 4.0;
/// Couper refusé en note rapide : la sélection prend un tableau, ou une image avec du texte.
const COUPER_REFUSE: &str = "Rien n’est coupé\u{a0}: le tableau ou l’image serait perdu au collage.";
/// Couper en vue complète une sélection qui ne se recollerait pas telle quelle.
const COPIE_SANS_COUPER: &str =
    "Copié, mais rien n’est retiré\u{a0}: le tableau ou l’image serait perdu au collage.";
/// Côté maximal d'une image copiée dans le presse-papiers.
const COTE_COPIE: usize = 4096;

/// Ce que la zone de rédaction doit savoir de la note affichée : son id (bandeau, bascule vers
/// la vue complète) et de quoi montrer ses images (FR-037 / FR-038).
pub struct Note<'a> {
    pub id: &'a str,
    pub images: &'a mut Images,
    pub proprietaire: Proprietaire,
    /// Dossier des données (`Emplacement::racine()`), pour copier une image.
    pub dossier: &'a Path,
}

const ID_RETOUR_LIGNE: &str = "36note-retour-ligne";

/// Retour à la ligne automatique des zones de rédaction (vrai par défaut), commun aux onglets
/// (FR-108). L'application le range dans sa configuration et le rend au démarrage par
/// [`definir_retour_ligne`].
// Lu par l'application quand elle mémorisera le réglage (FR-108, voir la fiche).
pub fn retour_ligne(ctx: &Context) -> bool {
    ctx.data(|d| d.get_temp::<bool>(Id::new(ID_RETOUR_LIGNE)))
        .unwrap_or(true)
}

/// Fixe le retour à la ligne automatique de toutes les zones.
pub fn definir_retour_ligne(ctx: &Context, actif: bool) {
    ctx.data_mut(|d| d.insert_temp(Id::new(ID_RETOUR_LIGNE), actif));
}

/// Date et heure insérées par F5 : `jj/MM/aaaa HH:mm`, à l'heure du poste (FR-093).
pub fn date_et_heure(epoch_ms: i64) -> String {
    use note36_core::dates::DateLocale;
    DateLocale::depuis_epoch_ms(epoch_ms, crate::fuseau::du_poste()).jour_et_heure()
}

fn maintenant_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(0))
}

const ID_ZOOM: &str = "36note-zoom";

/// Zoom du texte des zones de rédaction (1 = 100 %), commun à tous les onglets. L'application
/// le range dans sa configuration et le rend au démarrage par [`definir_zoom`].
pub fn zoom(ctx: &Context) -> f32 {
    ctx.data(|d| d.get_temp::<f32>(Id::new(ID_ZOOM))).unwrap_or(1.0)
}

/// Fixe le zoom, ramené au cran le plus proche (`zoom::CRANS`, 50 à 300 %, FR-123).
pub fn definir_zoom(ctx: &Context, zoom: f32) {
    let z = crate::zoom::cran_proche(zoom).clamp(rendu::ZOOM_MIN, rendu::ZOOM_MAX);
    ctx.data_mut(|d| d.insert_temp(Id::new(ID_ZOOM), z));
}

const DEMANDE_VUE_COMPLETE: &str = "36note-demande-vue-complete";
const NOTE_VUE_COMPLETE: &str = "36note-note-vue-complete";

fn id_bandeau_masque(id_note: &str) -> Id {
    Id::new(("36note-bandeau-vue-complete-masque", id_note))
}

/// « Ouvrir dans la vue complète » a été cliqué depuis la dernière image : rend l'id de la
/// note (vide sans note) et l'oublie ; l'application bascule alors de vue (FR-018).
pub fn prendre_demande_vue_complete(ctx: &Context) -> Option<String> {
    ctx.data_mut(|d| d.remove_temp::<String>(Id::new(DEMANDE_VUE_COMPLETE)))
}

/// Dernière note demandée en vue complète, pour la vue complète (M3) qui l'ouvrira.
#[cfg_attr(not(test), allow(dead_code))]
pub fn note_pour_vue_complete(ctx: &Context) -> Option<String> {
    ctx.data(|d| d.get_temp::<String>(Id::new(NOTE_VUE_COMPLETE)))
}

/// Curseur egui d'une colonne : à la jonction de deux rangées repliées, sur la rangée suivante
/// (là où la frappe continue), comme `TextEdit`.
fn curseur_galley(colonne: usize) -> CCursor {
    CCursor {
        index: colonne,
        prefer_next_row: true,
    }
}

/// Galeries d'une ligne (texte et second passage du gras), le texte centré verticalement dans
/// ses rangées (FR-140).
fn mettre_en_galeries(
    ui: &Ui,
    job: egui::text::LayoutJob,
    gras: Option<egui::text::LayoutJob>,
) -> (Arc<Galley>, Option<Arc<Galley>>) {
    let (galley, gras) = ui.fonts(|f| (f.layout_job(job), gras.map(|j| f.layout_job(j))));
    let ctx = ui.ctx();
    (
        centrage::centree(ctx, galley),
        gras.map(|g| centrage::centree(ctx, g)),
    )
}

/// Une ligne mise en page pour l'image en cours.
struct Affichee {
    galley: Arc<Galley>,
    /// Second passage du texte gras (voir `mise_en_forme`).
    gras: Option<Arc<Galley>>,
    /// Puce ou numéro, dessiné devant le texte.
    marque: Option<String>,
    /// Largeur réservée à la marque : le texte commence après.
    retrait: f32,
    liens: Vec<liens::Lien>,
    /// Menu « Styles » (FR-139) : fonds du code, bande d'un bloc de code, chapeau.
    decor: styles_texte::Decor,
}

/// Clé des grilles des tableaux : génération du document, largeur du texte, zoom, mesures des
/// cellules, pixels par point et cellule à images en saisie (sa bande de texte, FR-141).
type CleGrilles = (
    u64,
    Option<u32>,
    u32,
    u32,
    u32,
    u32,
    Option<(usize, usize, usize)>,
);

/// La zone de rédaction : état d'édition et mesures en cache.
pub struct Redaction {
    pub edition: Edition,
    /// Retour automatique à la ligne (`config.retourLigne`, Affichage — FR-035).
    pub retour_ligne: bool,
    /// Première ligne en gras : c'est le titre de la note rapide (D-001, D-030).
    pub titre_en_gras: bool,
    /// Hauteur affichée de chaque ligne logique, en pixels (mesurée ou estimée) : un nombre
    /// entier de rangées de 22 px en mode rapide, la hauteur du texte mis en forme en page.
    hauteurs: Vec<f32>,
    /// Rangées mesurées, par empreinte du texte d'une ligne, pour la largeur `largeur_mesures`.
    mesurees: HashMap<u64, f32>,
    largeur_mesures: Option<u32>,
    /// Largeur estimée de la plus longue ligne (sans retour à la ligne).
    largeur_max: f32,
    /// Génération du document et largeur de texte pour lesquelles `hauteurs` vaut.
    cle_cache: Option<(u64, Option<u32>)>,
    /// Abscisse visée par les flèches haut / bas successives (depuis le début de la ligne,
    /// marque comprise).
    x_voulu: Option<f32>,
    /// Avance d'un caractère de la police à chasse fixe (mesurée à chaque image).
    avance: f32,
    /// Polices installées au démarrage (D-027), relues à chaque image.
    polices: Polices,
    /// Zoom du texte (commun à toutes les zones, relu à chaque image).
    zoom: f32,
    /// Curseur et génération à la dernière image (défilement jusqu'au curseur quand il bouge).
    curseur_vu: Option<(Position, u64)>,
    /// Instant de la dernière action (le curseur ne clignote pas pendant la frappe).
    derniere_action: f64,
    /// Texte en cours de composition par l'éditeur de méthode de saisie (IME).
    preedition: String,
    focus_demande: bool,
    /// Lignes mises en page à la dernière image (première, dernière) : seules celles-ci le sont.
    pub(crate) lignes_affichees: (usize, usize),
    /// Lignes des images (recalculées avec le cache des rangées).
    lignes_images: Vec<usize>,
    /// Largeur de la plus large image montrée (points) : plus large que le texte, la zone défile
    /// de côté (FR-138).
    largeur_images: f32,
    /// Lignes des tableaux, leurs grilles et la clé de ces grilles (FR-036).
    lignes_tableaux: Vec<usize>,
    grilles: HashMap<usize, tableau::Grille>,
    cle_grilles: Option<CleGrilles>,
    /// Avance d'un caractère et hauteur d'une ligne de texte dans une cellule (13 px à 100 %).
    mesures_cellule: tableau::MesuresCellule,
    /// Cellule en cours de saisie.
    cellule: Option<tableau::CelluleEnCours>,
    /// Numéro de cette zone, unique dans le programme : il distingue les champs de cellule de
    /// deux notes (voir [`Redaction::id_cellule`]).
    instance: u64,
    /// Champ de cellule dont egui garde l'état (curseur, annulation), et son contexte.
    champ_cellule: Option<(Context, Id)>,
    /// Appui commencé sur une cellule (le glisser qui suit ne sélectionne pas le texte).
    appui_tableau: bool,
    /// Cellule du menu contextuel (ligne, rangée, colonne).
    menu_tableau: Option<(usize, usize, usize)>,
    /// Geste refusé (borne d'un tableau, collage impossible, Couper) : instant et raison, affichée
    /// quelques secondes.
    avis: Option<(f64, &'static str)>,
    /// Vue complète (FR-061) : cellules choisies, glisser commencé sur une cellule (ligne,
    /// rangée, colonne), dernier tri (ligne, colonne, croissant), défilement horizontal des
    /// tableaux larges et largeur visible de la page.
    cellules: Option<tableau_page::SelectionCellules>,
    /// Curseur à droite du tableau de cette ligne, hors de lui (FR-148).
    apres_tableau: Option<usize>,
    glisse: Option<(usize, usize, usize)>,
    tri: Option<(usize, usize, bool)>,
    defilement_x: HashMap<usize, f32>,
    largeur_tableaux: Option<f32>,
    /// Vue complète (FR-064) : rectangles des images peintes (ligne → écran), image du menu
    /// contextuel, image choisie et glisser en cours (taille, déplacement, FR-126), geste à finir
    /// par la page, et focus de la zone à la dernière image.
    rects_images: HashMap<usize, Rect>,
    /// Image du menu clic droit ouvert (FR-146) et clic droit sur une image à ouvrir à la fin de
    /// l'image egui (ligne, pointeur).
    menu_image: Option<usize>,
    menu_image_demande: Option<(usize, Pos2)>,
    /// Images des cellules (FR-141) : image choisie, glisser d'une poignée, menu clic droit à
    /// ouvrir, coin de chaque tableau peint (écran), cellule visée par « Coller l'image » du menu
    /// du tableau, focus du champ de la cellule en saisie.
    image_cellule: Option<images_cellules::ImageCellule>,
    geste_cellule: Option<images_cellules::GesteCellule>,
    menu_cellule_demande: Option<(images_cellules::ImageCellule, Pos2)>,
    coins_tableaux: HashMap<usize, Pos2>,
    collage_cellule: Option<(usize, usize, usize)>,
    focus_cellule: bool,
    gestes_image: image_vue::GestesImage,
    action_image: Option<image_vue::ActionImage>,
    focus_zone: bool,
    /// La note porte-t-elle une mise en forme de la vue complète ? (génération, réponse)
    hors_rapide: Option<(u64, bool)>,
    /// Bandeau masqué (zone sans note ; sinon, par note dans le contexte egui).
    bandeau_masque: bool,
    /// Fenêtre « Lien » ouverte (FR-034) : adresse en cours de saisie, focus à donner.
    lien: Option<(String, bool)>,
    /// Barre « Rechercher / Remplacer » ouverte (FR-042).
    recherche: Option<recherche::Recherche>,
    /// Occurrences en cache : (génération, requête, options) → occurrences du texte et nombre
    /// dans les tableaux.
    trouvees: Option<Trouvees>,
    /// Fenêtre « Atteindre la ligne » ouverte (FR-108) : numéro saisi, focus à donner.
    atteindre: Option<(String, bool)>,
    /// Note affichée et son contexte egui : à la fermeture de l'onglet, l'historique y est
    /// gardé pour la session (FR-041).
    note_affichee: Option<(Context, String)>,
    /// Page de la vue complète (FR-057) : en-tête et rendu façon Word ; `None` en mode rapide.
    page: Option<vue_page::EnTete>,
    /// « Coller sans mise en forme » demandé (vue complète, FR-059) : le prochain collage
    /// ignore le HTML du presse-papiers.
    coller_brut: bool,
}

fn id_historique(id_note: &str) -> Id {
    Id::new(("36note-historique", id_note))
}

/// L'historique d'une note fermée est-il gardé dans le contexte egui ?
#[cfg(test)]
pub fn historique_garde(ctx: &Context, id_note: &str) -> bool {
    ctx.data(|d| d.get_temp::<Option<Arc<note36_core::historique::Historique>>>(id_historique(id_note)))
        .flatten()
        .is_some()
}

/// Numéro de la prochaine zone de rédaction ([`Redaction::instance`]).
static INSTANCES: AtomicU64 = AtomicU64::new(0);

impl Drop for Redaction {
    /// Onglet fermé (ou contenu remplacé) : l'historique reste dans le contexte egui pour la
    /// session ; il ne sera repris que si la note rouverte a le même texte. Celui d'une note
    /// protégée part avec elle : son texte ne reste pas en mémoire une fois le coffre refermé.
    fn drop(&mut self) {
        self.oublier_champ_cellule();
        if let Some((ctx, id)) = self.note_affichee.take()
            && !self.note_protegee()
        {
            let historique = Arc::new(self.edition.prendre_historique());
            ctx.data_mut(|d| d.insert_temp(id_historique(&id), Some(historique)));
        }
    }
}

/// Occurrences de la recherche en cache (FR-042), valables pour une génération du texte, une
/// requête et des options.
struct Trouvees {
    generation: u64,
    requete: String,
    options: note36_core::remplacement::Options,
    /// Occurrences dans les lignes de texte.
    texte: Vec<(Position, Position)>,
    /// Nombre d'occurrences dans les cellules des tableaux.
    tableaux: usize,
}

/// Géométrie d'une image : où commence chaque ligne.
struct Plan {
    /// Ordonnée (dans le contenu) du haut de chaque ligne, plus la fin.
    hauts: Vec<f32>,
    largeur_texte: Option<f32>,
    /// Hauteur d'une rangée (22 px à 100 %).
    hauteur: f32,
}

impl Plan {
    /// Ligne logique à l'ordonnée `y` du contenu (bornée aux lignes existantes).
    fn ligne_a(&self, y: f32) -> usize {
        let nb = self.hauts.len().saturating_sub(1);
        self.hauts
            .partition_point(|&h| h <= y)
            .saturating_sub(1)
            .min(nb.saturating_sub(1))
    }

    fn haut(&self, ligne: usize) -> f32 {
        self.hauts.get(ligne).copied().unwrap_or(INTERIEUR_HAUT)
    }

    fn bas(&self, ligne: usize) -> f32 {
        self.hauts
            .get(ligne + 1)
            .copied()
            .unwrap_or_else(|| self.haut(ligne) + self.hauteur)
    }
}

/// Réglages communs d'une image.
struct Cadre {
    id: Id,
    marge: f32,
    largeur_texte: Option<f32>,
    police_numeros: FontId,
    a_le_focus: bool,
    /// Marge des numéros de ligne (mode rapide) ; en page, `marge` n'est que le retrait fixe de
    /// la page collée à gauche (FR-125).
    numeros: bool,
}

/// Un bouton de la souris a-t-il été enfoncé sur `reponse` pendant cette image ? Un clic bref
/// (appui et relâchement dans la même image : clic rapide, image lente, `SendInput`) n'a plus
/// `is_pointer_button_down_on` à la fin de l'image, mais il est cliqué (FR-121) : sans cela, un
/// clic dans une page neuve ne donnait ni curseur ni clavier.
fn appui_sur(reponse: &egui::Response) -> bool {
    reponse.is_pointer_button_down_on()
        || reponse.clicked_by(egui::PointerButton::Primary)
        || reponse.clicked_by(egui::PointerButton::Secondary)
        || reponse.clicked_by(egui::PointerButton::Middle)
}

/// Empreinte d'une ligne pour le cache des rangées mesurées.
fn empreinte(texte: &str, genre: GenreLigne) -> u64 {
    let mut h = DefaultHasher::new();
    texte.hash(&mut h);
    (genre == GenreLigne::Atomique).hash(&mut h);
    h.finish()
}

impl Redaction {
    /// Zone de rédaction d'un document.
    pub fn new(doc: Document) -> Self {
        Redaction {
            edition: Edition::new(doc),
            retour_ligne: true,
            titre_en_gras: true,
            hauteurs: Vec::new(),
            mesurees: HashMap::new(),
            largeur_mesures: None,
            largeur_max: 0.0,
            cle_cache: None,
            x_voulu: None,
            avance: 8.0,
            polices: Polices::Hack,
            zoom: 1.0,
            curseur_vu: None,
            derniere_action: 0.0,
            preedition: String::new(),
            focus_demande: true,
            lignes_affichees: (0, 0),
            lignes_images: Vec::new(),
            largeur_images: 0.0,
            lignes_tableaux: Vec::new(),
            grilles: HashMap::new(),
            cle_grilles: None,
            mesures_cellule: tableau::MesuresCellule {
                avance: 7.0,
                interligne: 15.0,
            },
            cellule: None,
            instance: INSTANCES.fetch_add(1, Ordering::Relaxed),
            champ_cellule: None,
            appui_tableau: false,
            menu_tableau: None,
            avis: None,
            cellules: None,
            glisse: None,
            tri: None,
            defilement_x: HashMap::new(),
            largeur_tableaux: None,
            rects_images: HashMap::new(),
            menu_image: None,
            menu_image_demande: None,
            image_cellule: None,
            geste_cellule: None,
            menu_cellule_demande: None,
            coins_tableaux: HashMap::new(),
            collage_cellule: None,
            focus_cellule: false,
            gestes_image: image_vue::GestesImage::default(),
            action_image: None,
            focus_zone: false,
            hors_rapide: None,
            bandeau_masque: false,
            lien: None,
            atteindre: None,
            recherche: None,
            trouvees: None,
            note_affichee: None,
            page: None,
            coller_brut: false,
            apres_tableau: None,
        }
    }

    /// Zone de rédaction d'une page de la vue complète (FR-057) : police proportionnelle,
    /// tailles, alignements, page collée à gauche sous son en-tête, sans marge de numéros.
    pub fn en_page(doc: Document, en_tete: vue_page::EnTete) -> Self {
        let mut r = Self::new(doc);
        r.titre_en_gras = false;
        r.page = Some(en_tete);
        r
    }

    /// En-tête de la page (titre, ligne d'information), en vue complète.
    pub fn en_tete_mut(&mut self) -> Option<&mut vue_page::EnTete> {
        self.page.as_mut()
    }

    /// Ordonnée du haut de la première ligne : sous l'en-tête en page.
    fn haut_contenu(&self) -> f32 {
        if self.page.is_some() {
            vue_page::hauteur_en_tete(self.zoom)
        } else {
            INTERIEUR_HAUT
        }
    }

    /// Hauteur réservée à une image ou un tableau de hauteur `h` : un nombre entier de rangées
    /// en mode rapide (la grille des lignes est gardée), la hauteur exacte plus l'espace entre
    /// paragraphes en page.
    fn hauteur_atomique(&self, h: f32) -> f32 {
        if self.page.is_some() {
            h + vue_page::ESPACE_PARAGRAPHE * self.zoom
        } else {
            let rangee = self.hauteur();
            (h / rangee).ceil().max(1.0) * rangee
        }
    }

    /// Polices et zoom en cours.
    fn gabarit(&self) -> rendu::Gabarit {
        rendu::Gabarit::nouveau(self.polices, self.zoom)
    }

    /// Hauteur d'une rangée (22 px à 100 % ; en page, celle du texte normal).
    fn hauteur(&self) -> f32 {
        if self.page.is_some() {
            vue_page::hauteur_normale(self.zoom)
        } else {
            self.gabarit().hauteur()
        }
    }

    /// Ctrl+molette sur la zone (un cran de molette = un cran de zoom, FR-123), Ctrl++ /
    /// Ctrl+− / Ctrl+0 (pris avant le zoom de toute l'interface d'egui) : zoom du texte seul
    /// (FR-035).
    fn zoomer(&mut self, ui: &mut Ui) {
        use egui::KeyboardShortcut as R;
        let ctx = ui.ctx().clone();
        let mut pas = 0;
        let mut cent = false;
        let mut exposant = 0;
        let page = self.page.is_some();
        ui.input_mut(|i| {
            // Ctrl+Maj+= (« + » sur la plupart des claviers) : exposant en page, pris avant que
            // Ctrl++ ne zoome (FR-059).
            if page {
                for touche in [Key::Plus, Key::Equals] {
                    while i.consume_shortcut(&R::new(Modifiers::COMMAND | Modifiers::SHIFT, touche)) {
                        exposant += 1;
                    }
                }
            }
            // En page, Ctrl+= est l'indice (FR-059) : seul Ctrl++ y zoome.
            let touches: &[(Key, i32)] = if self.page.is_some() {
                &[(Key::Plus, 1), (Key::Minus, -1)]
            } else {
                &[(Key::Plus, 1), (Key::Equals, 1), (Key::Minus, -1)]
            };
            for &(touche, sens) in touches {
                while i.consume_shortcut(&R::new(Modifiers::COMMAND, touche)) {
                    pas += sens;
                }
            }
            while i.consume_shortcut(&R::new(Modifiers::COMMAND, Key::Num0)) {
                cent = true;
            }
        });
        let maintenant = ui.input(|i| i.time);
        for _ in 0..exposant {
            self.agir(&ctx, barre::Action::Basculer(Attribut::Exposant), maintenant);
        }
        let survol = ui.rect_contains_pointer(ui.max_rect());
        pas += crate::zoom::suivre_molette(&ctx, survol);
        if cent {
            definir_zoom(&ctx, 1.0);
        }
        if pas != 0 {
            definir_zoom(&ctx, crate::zoom::crans_plus_loin(zoom(&ctx), pas));
        }
    }

    /// Identifiant egui de la zone (focus clavier) dans `ui`.
    pub fn id(ui: &Ui) -> Id {
        ui.id().with("redaction")
    }

    /// Donne le focus clavier à la zone quand elle se dessinera (F6 de la vue complète, FR-119).
    pub fn demander_focus(&mut self) {
        self.focus_demande = true;
    }

    /// Met une ligne en page (largeur de texte `None` : sans retour à la ligne).
    fn mettre_en_page(&self, ui: &Ui, ligne: usize, theme: &Theme, largeur: Option<f32>) -> Arc<Affichee> {
        let mut vue = self.edition.doc.ligne(ligne);
        if self.page.is_some() {
            let largeur = largeur.unwrap_or(vue_page::LARGEUR_TEXTE_MAX);
            let mise = vue_page::mettre_en_forme_page(vue.as_ref(), theme, largeur, self.zoom);
            let (galley, gras) = mettre_en_galeries(ui, mise.job, mise.gras);
            return Arc::new(Affichee {
                galley,
                gras,
                marque: mise.marque,
                // Un bloc de code défile de côté (FR-139) : son texte part de plus à gauche.
                retrait: mise.retrait - self.decalage_code(ui, ligne),
                liens: mise.liens,
                decor: mise.decor,
            });
        }
        if ligne == 0
            && self.titre_en_gras
            && let Some(v) = vue.as_mut()
            && v.genre != GenreLigne::Atomique
        {
            // La première ligne est le titre de la note (D-001, D-030) : en gras à l'écran,
            // sans portion enregistrée (le titre reste du texte simple).
            let longueur = v.texte.encode_utf16().count() as i32;
            v.portions.insert(
                0,
                note36_core::modele::StyleSpan {
                    bold: true,
                    ..note36_core::modele::StyleSpan::nouvelle(0, longueur)
                },
            );
        }
        let mise = mise_en_forme::mettre_en_forme(vue.as_ref(), theme, largeur, self.avance, self.gabarit());
        let (galley, gras) = mettre_en_galeries(ui, mise.job, mise.gras);
        Arc::new(Affichee {
            galley,
            gras,
            marque: mise.marque,
            retrait: mise.retrait,
            liens: mise.liens,
            decor: mise.decor,
        })
    }

    /// Recalcule les rangées si le texte ou la largeur ont changé : mesure déjà connue pour le
    /// même texte, sinon estimation.
    fn rafraichir_cache(&mut self, largeur_caractere: f32, largeur_texte: Option<f32>) {
        let largeur = largeur_texte.map(f32::to_bits);
        let cle = (self.edition.generation, largeur);
        if self.cle_cache == Some(cle) && self.hauteurs.len() == self.edition.nb_lignes() {
            return;
        }
        if self.largeur_mesures != largeur {
            self.mesurees.clear();
            self.largeur_mesures = largeur;
        }
        let nb = self.edition.nb_lignes();
        let mut plus_longue = 0;
        let mut hauteurs = Vec::with_capacity(nb);
        let rangee = self.hauteur();
        let espace = if self.page.is_some() {
            vue_page::ESPACE_PARAGRAPHE * self.zoom
        } else {
            0.0
        };
        self.lignes_images.clear();
        self.lignes_tableaux.clear();
        for n in 0..nb {
            let (texte, genre) = self.edition.doc.texte(n).unwrap_or(("", GenreLigne::Texte));
            if genre == GenreLigne::Atomique && self.image_de(n).is_some() {
                self.lignes_images.push(n);
            }
            if genre == GenreLigne::Atomique && self.edition.tableau(n).is_some() {
                self.lignes_tableaux.push(n);
            }
            let caracteres = texte.chars().count();
            plus_longue = plus_longue.max(caracteres);
            let mesure = self.mesurees.get(&self.cle_mesure(n, texte, genre)).copied();
            hauteurs.push(mesure.unwrap_or_else(|| {
                rangees_estimees(caracteres, largeur_caractere, largeur_texte) as f32 * rangee + espace
            }));
        }
        self.hauteurs = hauteurs;
        self.largeur_max = plus_longue as f32 * largeur_caractere;
        self.cle_cache = Some(cle);
    }

    /// L'image de la ligne `n`, si c'en est une.
    fn image_de(&self, n: usize) -> Option<&ImageRef> {
        self.edition.doc.ligne(n).and_then(|v| {
            (v.bloc.genre == BlockType::Image)
                .then_some(v.bloc.image.as_ref())
                .flatten()
        })
    }

    /// Taille affichée de l'image de la ligne `n` (celle que réserve `Images::afficher`).
    fn taille_image(&self, n: usize, images: &Images, zone: &Zone) -> Option<Vec2> {
        let reference = self.image_de(n)?;
        let connu = images.etat(reference);
        let origine = match connu {
            Some(Etat::Prete([l, h])) if reference.width <= 0 || reference.height <= 0 => {
                vec2(l as f32, h as f32)
            }
            _ => vec2(reference.width as f32, reference.height as f32),
        };
        // Pendant un redimensionnement, la largeur de l'aperçu (FR-126).
        let largeur_pc = self
            .gestes_image
            .largeur_apercu(n)
            .unwrap_or(reference.largeur_pc);
        let mut taille = taille_affichee(largeur_pc, origine, zone);
        if let Some(Etat::Echec(_)) = connu {
            taille = taille.max(CADRE_ECHEC.min(vec2(zone.largeur.max(1.0), CADRE_ECHEC.y)));
        }
        Some(taille)
    }

    /// Rangées de 22 px occupées par chaque image (une image a sa hauteur, en rangées
    /// entières, pour garder la grille des lignes).
    fn placer_images(&mut self, images: &Images, zone: &Zone) {
        for i in 0..self.lignes_images.len() {
            let n = self.lignes_images[i];
            if let Some(taille) = self.taille_image(n, images, zone) {
                self.largeur_images = self.largeur_images.max(taille.x);
                let reservee = self.hauteur_atomique(taille.y + self.hauteur_legende(n));
                if let Some(h) = self.hauteurs.get_mut(n) {
                    *h = reservee;
                }
            }
        }
    }

    /// Grilles des tableaux (refaites quand le texte, la largeur ou le zoom changent) et leurs
    /// rangées de la zone : un tableau garde la grille des lignes en occupant des rangées
    /// entières, comme une image.
    fn placer_tableaux(&mut self, largeur_texte: Option<f32>) {
        let cle = (
            self.edition.generation,
            largeur_texte.map(f32::to_bits),
            self.zoom.to_bits(),
            self.mesures_cellule.avance.to_bits(),
            self.mesures_cellule.interligne.to_bits(),
            self.pixels_par_point().to_bits(),
            self.saisie_a_images(),
        );
        // En page, les colonnes gardent leur largeur naturelle : un tableau plus large que la
        // page défile seul (FR-061).
        self.largeur_tableaux = if self.page.is_some() { largeur_texte } else { None };
        let largeur_max = if self.page.is_some() { None } else { largeur_texte };
        if self.cle_grilles != Some(cle) {
            self.grilles.clear();
            let rangee = tableau::gabarit_cellule(self.polices, self.zoom).hauteur();
            for &n in &self.lignes_tableaux {
                if let Some(t) = self.edition.tableau(n) {
                    let grille = tableau::Grille::avec_images(
                        t,
                        self.mesures_cellule,
                        self.zoom,
                        rangee,
                        largeur_max,
                        self.pixels_par_point(),
                        self.cellule
                            .as_ref()
                            .filter(|cel| cel.ligne == n)
                            .map(|cel| (cel.l, cel.c)),
                    );
                    self.grilles.insert(n, grille);
                }
            }
            self.cle_grilles = Some(cle);
        }
        let espace = tableau::ESPACE_SOUS * self.zoom;
        let barre = tableau_page::HAUTEUR_BARRE * self.zoom;
        let reservees: Vec<(usize, f32)> = self
            .grilles
            .iter()
            .map(|(&n, grille)| {
                let defilement = if self.tableau_large(grille) { barre } else { 0.0 };
                (n, self.hauteur_atomique(grille.hauteur() + espace + defilement))
            })
            .collect();
        for (n, reservee) in reservees {
            if let Some(h) = self.hauteurs.get_mut(n) {
                *h = reservee;
            }
        }
    }

    /// Cellule en saisie (ligne du tableau, ligne, colonne) si elle a des images : sa bande de
    /// texte n'existe qu'en saisie quand elle est vide (FR-141), les grilles en dépendent.
    fn saisie_a_images(&self) -> Option<(usize, usize, usize)> {
        let cel = self.cellule.as_ref()?;
        let t = self.edition.tableau(cel.ligne)?;
        (!t.images_a(cel.l, cel.c).is_empty()).then_some((cel.ligne, cel.l, cel.c))
    }

    /// Décalage vertical de la grille dans sa première rangée (l'en-tête face au numéro).
    fn decalage_grille(&self, grille: &tableau::Grille) -> f32 {
        ((self.hauteur() - grille.rangee) / 2.0).max(0.0).round()
    }

    /// Cellule (ligne, rangée, colonne) sous un point du contenu.
    fn cellule_au_point(&self, plan: &Plan, point: Vec2, x_texte: f32) -> Option<(usize, usize, usize)> {
        self.cellule_au_point_local(plan, point, x_texte)
            .map(|(n, l, c, _)| (n, l, c))
    }

    /// Comme [`Redaction::cellule_au_point`], avec le point dans le repère du tableau (défilement
    /// horizontal d'un tableau large compris ; hors de la page, rien).
    fn cellule_au_point_local(
        &self,
        plan: &Plan,
        point: Vec2,
        x_texte: f32,
    ) -> Option<(usize, usize, usize, Vec2)> {
        let n = plan.ligne_a(point.y);
        let grille = self.grilles.get(&n)?;
        if self.tableau_large(grille) {
            let visible = self.largeur_tableaux?;
            if point.x < x_texte || point.x > x_texte + visible {
                return None;
            }
        }
        let local = point
            - vec2(
                x_texte - self.decalage_x(n, grille),
                plan.haut(n) + self.decalage_grille(grille),
            );
        grille.cellule_au_point(local).map(|(l, c)| (n, l, c, local))
    }

    /// Ligne du tableau dont `point` (repère du contenu) est à droite, à hauteur du tableau
    /// (FR-148 : un clic y pose le curseur hors du tableau).
    fn a_droite_d_un_tableau(&self, plan: &Plan, point: Vec2, x_texte: f32) -> Option<usize> {
        let n = plan.ligne_a(point.y);
        let grille = self.grilles.get(&n)?;
        let largeur = self
            .largeur_tableaux
            .map_or(grille.largeur(), |l| l.min(grille.largeur()));
        let haut = plan.haut(n) + self.decalage_grille(grille);
        (point.x >= x_texte + largeur && (haut..=haut + grille.hauteur()).contains(&point.y)).then_some(n)
    }

    /// Identifiant egui du champ de saisie d'une cellule. egui range sous cet identifiant le
    /// curseur du champ et ses étapes d'annulation, texte compris : deux notes dont les tableaux
    /// sont à la même place ne doivent jamais partager le même.
    fn id_cellule(&self, cel: &tableau::CelluleEnCours) -> Id {
        let bloc = self.edition.doc.ligne(cel.ligne).map(|v| v.bloc.id.as_str());
        Id::new(("36note-cellule", self.instance, bloc, cel.l, cel.c))
    }

    /// Retire d'egui l'état du dernier champ de cellule : son texte ne survit pas à la saisie, et
    /// la cellule rouverte plus tard l'est avec le curseur à la fin, sans annulation périmée.
    fn oublier_champ_cellule(&mut self) {
        if let Some((ctx, id)) = self.champ_cellule.take() {
            ctx.data_mut(|d| d.remove::<egui::text_edit::TextEditState>(id));
        }
    }

    /// Suit le champ de la cellule en saisie : il change ou se ferme, l'ancien est oublié.
    fn suivre_champ_cellule(&mut self, ctx: &Context) {
        let id = self.cellule.as_ref().map(|c| self.id_cellule(c));
        if self.champ_cellule.as_ref().map(|(_, i)| *i) != id {
            self.oublier_champ_cellule();
            self.champ_cellule = id.map(|i| (ctx.clone(), i));
        }
    }

    /// Ouvre la saisie de la cellule (`l`, `c`) du tableau de la ligne `n`.
    fn ouvrir_cellule(&mut self, n: usize, l: usize, c: usize) {
        self.oublier_champ_cellule();
        self.cellule = Some(tableau::CelluleEnCours {
            ligne: n,
            l,
            c,
            texte: String::new(),
            focus: true,
        });
    }

    /// Hauteur d'une ligne mise en page : ses rangées de 22 px (mode rapide) ; en page, la
    /// hauteur du texte mis en forme, plus l'espace entre paragraphes après un bloc.
    fn hauteur_mesuree(&self, n: usize, affichee: &Affichee) -> f32 {
        if self.page.is_some() {
            let espace = if self.fin_de_bloc(n) {
                vue_page::ESPACE_PARAGRAPHE * self.zoom
            } else {
                0.0
            };
            affichee.galley.rect.height().max(1.0).ceil() + espace
        } else {
            affichee.galley.rows.len().max(1) as f32 * self.hauteur_rangee(affichee)
        }
    }

    /// La ligne `n` est-elle la dernière de son bloc ?
    fn fin_de_bloc(&self, n: usize) -> bool {
        self.edition
            .doc
            .ligne(n)
            .is_none_or(|v| vue_page::fin_de_bloc(&v))
    }

    /// Clé du cache des hauteurs mesurées pour la ligne `n` : en page, la mise en forme compte
    /// (tailles, alignement, liste) en plus du texte.
    fn cle_mesure(&self, n: usize, texte: &str, genre: GenreLigne) -> u64 {
        match self.page {
            Some(_) => self
                .edition
                .doc
                .ligne(n)
                .map_or_else(|| empreinte(texte, genre), |v| vue_page::empreinte(&v)),
            None => self.cle_rapide(n, empreinte(texte, genre)),
        }
    }

    /// Hauteur de la légende d'une image (affichée en page seulement).
    fn hauteur_legende(&self, n: usize) -> f32 {
        match (&self.page, self.edition.doc.ligne(n)) {
            (Some(_), Some(v)) if !v.bloc.text.trim().is_empty() => vue_page::hauteur_legende(self.zoom),
            _ => 0.0,
        }
    }

    fn plan(&self, largeur_texte: Option<f32>) -> Plan {
        let mut hauts = Vec::with_capacity(self.hauteurs.len() + 1);
        let mut y = self.haut_contenu();
        for &h in &self.hauteurs {
            hauts.push(y);
            y += h;
        }
        hauts.push(y);
        Plan {
            hauts,
            largeur_texte,
            hauteur: self.hauteur(),
        }
    }

    /// Affiche la zone dans tout l'espace restant de `ui` et traite la saisie (sans note : ni
    /// images, ni id pour la vue complète).
    pub fn afficher(&mut self, ui: &mut Ui, theme: &Theme) {
        self.afficher_note(ui, theme, None);
    }

    /// Bandeau « Cette note contient des mises en forme de la vue complète. » (FR-038), en tête
    /// de la zone, masquable par note pour la session.
    fn bandeau(&mut self, ui: &mut Ui, theme: &Theme, id_note: Option<&str>) {
        let generation = self.edition.generation;
        let porte = match self.hors_rapide {
            Some((g, v)) if g == generation => v,
            _ => {
                let v = hors_rapide::contient_formes_hors_rapide(self.edition.doc.blocs());
                self.hors_rapide = Some((generation, v));
                v
            }
        };
        let masque = match id_note {
            Some(id) => ui
                .ctx()
                .data(|d| d.get_temp::<bool>(id_bandeau_masque(id)))
                .unwrap_or(false),
            None => self.bandeau_masque,
        };
        if !porte || masque {
            return;
        }
        // Collé à la zone : 22 px tout juste, sans l'espacement d'egui entre deux éléments.
        let espacement = ui.spacing().item_spacing.y;
        ui.spacing_mut().item_spacing.y = 0.0;
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), BANDEAU), Sense::hover());
        ui.painter().rect_filled(rect, 0.0, theme.fond_panneau);
        ui.painter().hline(
            rect.x_range(),
            rect.max.y - 0.5,
            Stroke::new(1.0_f32, theme.bordure),
        );
        let interieur = rect.shrink2(vec2(INTERIEUR_GAUCHE, 0.0));
        let mut ouvrir = false;
        let mut masquer = false;
        ui.scope_builder(
            UiBuilder::new()
                .max_rect(interieur)
                .layout(Layout::left_to_right(Align::Center)),
            |ui| {
                ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
                ui.spacing_mut().button_padding = vec2(6.0, 1.0);
                ui.label(
                    RichText::new("Cette note contient des mises en forme de la vue complète.")
                        .size(12.0)
                        .color(theme.texte_secondaire),
                );
                ouvrir = ui
                    .add(egui::Button::new(
                        RichText::new("Ouvrir dans la vue complète")
                            .size(12.0)
                            .color(theme.accent),
                    ))
                    .clicked();
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    masquer = crate::icones::bouton_croix(ui, theme, "Masquer pour cette session").clicked();
                });
            },
        );
        ui.spacing_mut().item_spacing.y = espacement;
        if ouvrir {
            let id = id_note.unwrap_or_default().to_owned();
            ui.ctx().data_mut(|d| {
                d.insert_temp(Id::new(DEMANDE_VUE_COMPLETE), id.clone());
                d.insert_temp(Id::new(NOTE_VUE_COMPLETE), id);
            });
        }
        if masquer {
            match id_note {
                Some(id) => ui.ctx().data_mut(|d| d.insert_temp(id_bandeau_masque(id), true)),
                None => self.bandeau_masque = true,
            }
        }
    }

    /// Comme [`Redaction::afficher`], pour la note `note` : ses images sont affichées (FR-038)
    /// et « Ouvrir dans la vue complète » transmet son id.
    pub fn afficher_note(&mut self, ui: &mut Ui, theme: &Theme, note: Option<Note<'_>>) {
        if let Some(n) = &note
            && self.note_affichee.as_ref().is_none_or(|(_, id)| id != n.id)
        {
            self.reprendre_historique(ui.ctx(), n.id);
        }
        self.edition.suivre_historique();
        self.edition.titre_simple = self.titre_en_gras;
        if let Some(action) = barre::prendre_action(ui.ctx()) {
            self.agir(ui.ctx(), action, ui.input(|i| i.time));
        }
        // La touche qui ferme la fenêtre « Lien » (Entrée, Échap) n'est pas aussi tapée ici.
        let lien_ferme = self.fenetre_lien(ui.ctx()) | self.fenetre_atteindre(ui.ctx());
        if let Some(actif) = ui.ctx().data(|d| d.get_temp::<bool>(Id::new(ID_RETOUR_LIGNE))) {
            self.retour_ligne = actif;
        }
        self.bandeau(ui, theme, note.as_ref().map(|n| n.id));
        self.barre_de_recherche(ui, theme);
        self.afficher_contenu(ui, theme, note, lien_ferme);
        barre::publier(ui.ctx(), self.etat_barre());
    }

    /// Affiche une page de la vue complète (FR-057) dans tout l'espace restant de `ui` et
    /// traite la saisie : mêmes gestes que la zone rapide, sans bandeau ni barre d'outils.
    pub fn afficher_page(&mut self, ui: &mut Ui, theme: &Theme, note: Option<Note<'_>>) {
        self.edition.suivre_historique();
        self.edition.titre_simple = false;
        let lien_ferme = self.fenetre_lien(ui.ctx()) | self.fenetre_atteindre(ui.ctx());
        self.barre_de_recherche(ui, theme);
        self.afficher_contenu(ui, theme, note, lien_ferme);
    }

    /// Le texte défilant, la saisie et la souris (commun aux notes rapides et aux pages).
    fn afficher_contenu(&mut self, ui: &mut Ui, theme: &Theme, mut note: Option<Note<'_>>, lien_ferme: bool) {
        let id = Self::id(ui);
        let polices = polices::courantes(ui.ctx());
        self.zoomer(ui);
        let zoom = zoom(ui.ctx());
        if polices != self.polices || zoom != self.zoom {
            // Autre police ou autre zoom, autres mesures.
            self.polices = polices;
            self.zoom = zoom;
            self.mesurees.clear();
            self.cle_cache = None;
        }
        let gabarit = self.gabarit();
        let police_numeros = FontId::new(gabarit.taille_numeros(), polices::famille(polices, false, false));
        let police_cellule = rendu::police(tableau::gabarit_cellule(polices, zoom));
        let (largeur_caractere, largeur_chiffre, mesures_cellule) = ui.fonts(|f| {
            (
                rendu::avance(f, &rendu::police(gabarit)),
                rendu::avance(f, &police_numeros),
                tableau::MesuresCellule {
                    avance: rendu::avance(f, &police_cellule),
                    interligne: f.row_height(&police_cellule),
                },
            )
        });
        self.avance = largeur_caractere;
        self.mesures_cellule = mesures_cellule;
        let barre = ui.spacing().scroll.allocated_width();
        let (marge, largeur_texte, largeur_caractere) = if self.page.is_some() {
            // Page collée à gauche (FR-125), texte d'au plus 780 px (zoom compris), toujours
            // replié à sa largeur.
            let (gauche, largeur) = vue_page::cadre_page(ui.available_width() - barre, zoom);
            (
                gauche - INTERIEUR_GAUCHE,
                Some(largeur),
                vue_page::TAILLE_BASE * zoom * vue_page::CHASSE_MOYENNE,
            )
        } else {
            let marge = largeur_marge(self.edition.nb_lignes(), largeur_chiffre);
            let largeur = self.retour_ligne.then(|| {
                (ui.available_width() - marge - INTERIEUR_GAUCHE - INTERIEUR_DROITE - barre).max(40.0)
            });
            (marge, largeur, largeur_caractere)
        };

        // Derrière une fenêtre modale (et pendant l'image qui suit sa fermeture : egui la compte
        // encore), egui reprendrait aussitôt le clavier à la zone : la demande attend qu'elle soit
        // partie. Une page neuve proposée au renommage a ainsi le clavier dès la fenêtre fermée
        // (FR-121).
        if self.focus_demande && ui.memory(|m| m.allows_interaction(ui.layer_id())) {
            ui.memory_mut(|m| m.request_focus(id));
            self.focus_demande = false;
        }
        let a_le_focus = ui.memory(|m| m.has_focus(id));
        self.focus_zone = a_le_focus;
        // Menu clic droit ouvert (FR-137) : la frappe ne va pas au texte.
        let menu_ouvert = menu_contextuel::ouvert(ui.ctx(), id);
        if (a_le_focus || self.cellule_attend_le_clavier(ui)) && !lien_ferme && !menu_ouvert {
            ui.memory_mut(|m| {
                m.set_focus_lock_filter(
                    id,
                    EventFilter {
                        tab: true,
                        horizontal_arrows: true,
                        vertical_arrows: true,
                        escape: false,
                    },
                )
            });
            let evenements = ui.input(|i| i.events.clone());
            let page = (ui.available_height() / self.hauteur()).floor().max(1.0) as usize;
            for evenement in &evenements {
                if self.traiter(ui, evenement, theme, largeur_texte, page, note.as_ref()) {
                    self.derniere_action = ui.input(|i| i.time);
                }
                // Chaque événement est une action pour l'historique : les frappes se regroupent,
                // le reste (collage, coupe, mise en forme…) fait une étape à lui seul.
                self.edition
                    .enregistrer(Self::millisecondes(ui), est_une_frappe(evenement));
            }
        }
        self.rafraichir_cache(largeur_caractere, largeur_texte);
        let zone = Zone {
            mode: if self.page.is_some() {
                Mode::Complete
            } else {
                Mode::Rapide
            },
            largeur: largeur_texte.unwrap_or(f32::INFINITY),
            hauteur: ui.available_height(),
            pixels_par_point: ui.ctx().pixels_per_point(),
        };
        self.gestes_image.pixels_par_point = zone.pixels_par_point;
        // « Ajuster à la largeur » (menu de l'image, FR-146) : le texte visible.
        self.gestes_image.largeur_visible = largeur_texte
            .unwrap_or(ui.available_width() - marge - INTERIEUR_GAUCHE - INTERIEUR_DROITE - barre)
            .max(1.0);
        self.largeur_images = 0.0;
        if let Some(n) = &note {
            self.placer_images(n.images, &zone);
        }
        // Une image plus large que le texte (taille d'origine, FR-138) : défilement de côté.
        let deborde = largeur_texte.is_some_and(|l| self.largeur_images > l + 0.5);
        self.placer_tableaux(largeur_texte);

        let cadre = Cadre {
            id,
            marge,
            largeur_texte,
            police_numeros,
            a_le_focus,
            numeros: self.page.is_none(),
        };
        egui::ScrollArea::new([largeur_texte.is_none() || deborde, true])
            .id_salt("redaction")
            .auto_shrink([false, false])
            // Suivre le curseur sans animation, comme un éditeur de texte.
            .animated(false)
            .show_viewport(ui, |ui, vue| {
                self.dessiner(ui, vue, theme, &cadre, &zone, note.as_mut())
            });
    }

    /// Première image de la note `id` : reprend l'historique gardé à la fermeture de son onglet
    /// pendant cette session, s'il finit sur le même texte.
    fn reprendre_historique(&mut self, ctx: &Context, id: &str) {
        let garde = ctx.data_mut(|d| {
            d.remove_temp::<Option<Arc<note36_core::historique::Historique>>>(id_historique(id))
        });
        if let Some(historique) = garde.flatten() {
            let historique = Arc::try_unwrap(historique).unwrap_or_else(|a| (*a).clone());
            self.edition.reprendre_historique(historique);
        }
        self.note_affichee = Some((ctx.clone(), id.to_owned()));
    }

    /// Instant egui en millisecondes (horloge de l'historique).
    fn millisecondes(ui: &Ui) -> u64 {
        (ui.input(|i| i.time).max(0.0) * 1000.0) as u64
    }

    /// Ce que la barre de mise en forme montre (FR-034).
    fn etat_barre(&self) -> barre::EtatBarre {
        let e = &self.edition;
        let possible = e.mise_en_forme_possible();
        let portion = possible.then(|| e.portion_courante()).flatten();
        barre::EtatBarre {
            gras: possible && e.porte(Attribut::Gras),
            italique: possible && e.porte(Attribut::Italique),
            souligne: possible && e.porte(Attribut::Souligne),
            barre: possible && e.porte(Attribut::Barre),
            exposant: possible && e.porte(Attribut::Exposant),
            indice: possible && e.porte(Attribut::Indice),
            couleur: portion.as_ref().and_then(|p| p.color_index),
            surligneur: portion.as_ref().and_then(|p| p.highlight),
            effacer: e.effacement_possible(),
            liste: possible && e.en_liste(),
            titre: e.niveau_titre(),
            tableau: possible,
            lien: e.lien_possible(),
            retour_ligne: self.retour_ligne,
            annuler: e.peut_annuler(),
            retablir: e.peut_retablir(),
            styles: e.etat_styles(self.page.is_none()),
            ..barre::EtatBarre::nouveau(possible)
        }
    }

    /// Une action de la barre ou d'un raccourci (FR-034) ; rien sur une ligne atomique.
    fn agir(&mut self, ctx: &Context, action: barre::Action, maintenant: f64) {
        use barre::Action as A;
        let mise_en_forme = matches!(
            action,
            A::Titre(_) | A::Puces | A::Basculer(_) | A::Lien | A::Style(_)
        );
        self.edition.titre_simple = self.titre_en_gras;
        // Couleur, surligneur, effacement et grille des tableaux de la barre des notes rapides
        // (FR-142, FR-143) : ceux du ruban, mêmes règles (cellules visées, une étape).
        let du_ruban = match action {
            A::Couleur(c) => Some(ruban::ActionRuban::Couleur(c)),
            A::Surligneur(s) => Some(ruban::ActionRuban::Surligneur(s)),
            A::EffacerMiseEnForme => Some(ruban::ActionRuban::EffacerMiseEnForme),
            A::TableauDe {
                lignes,
                colonnes,
                entete,
            } => Some(ruban::ActionRuban::Tableau {
                lignes,
                colonnes,
                entete,
            }),
            _ => None,
        };
        if let Some(r) = du_ruban {
            self.agir_ruban(ctx, r, maintenant);
            return;
        }
        // Cellules choisies ou en saisie (vue complète) : la mise en forme va aux cellules.
        if let A::Basculer(a) = action
            && self.styler_cellules_visees(&note36_core::copie_tableau::StyleCellules::Basculer(a))
        {
            self.edition
                .enregistrer((maintenant.max(0.0) * 1000.0) as u64, false);
            self.derniere_action = maintenant;
            if self.cellule.is_none() {
                self.focus_demande = true;
            }
            return;
        }
        let permis = match action {
            A::Lien => self.edition.lien_possible(),
            _ => self.edition.mise_en_forme_possible(),
        };
        if mise_en_forme && !permis {
            return;
        }
        match action {
            A::Couper => ctx.send_viewport_cmd(egui::ViewportCommand::RequestCut),
            A::Copier => ctx.send_viewport_cmd(egui::ViewportCommand::RequestCopy),
            A::Coller => {
                ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaste);
                // Comme Ctrl+V : une image du presse-papiers, s'il n'y a pas de texte (FR-136).
                self.demander_collage_image();
            }
            A::ToutSelectionner => self.edition.tout_selectionner(),
            A::DupliquerLigne => self.edition.dupliquer_ligne(),
            A::SupprimerLigne => self.edition.supprimer_ligne(),
            A::MonterLigne => self.edition.deplacer_ligne(true),
            A::DescendreLigne => self.edition.deplacer_ligne(false),
            A::ZoomAvant => definir_zoom(ctx, crate::zoom::cran_suivant(zoom(ctx))),
            A::ZoomArriere => definir_zoom(ctx, crate::zoom::cran_precedent(zoom(ctx))),
            A::Zoom100 => definir_zoom(ctx, 1.0),
            A::Rechercher | A::Remplacer => self.ouvrir_recherche(action == A::Remplacer),
            A::CollerSansMiseEnForme => {
                // En page, le HTML du presse-papiers est alors ignoré (FR-059).
                self.coller_brut = self.page.is_some();
                ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaste);
            }
            A::AtteindreLigne => {
                self.atteindre = Some(((self.edition.curseur.ligne + 1).to_string(), true));
            }
            A::InsererDateHeure => self.edition.inserer(&date_et_heure(maintenant_ms())),
            A::RetourLigne => definir_retour_ligne(ctx, !self.retour_ligne),
            barre::Action::Annuler => {
                self.edition.annuler();
            }
            barre::Action::Retablir => {
                self.edition.retablir();
            }
            barre::Action::Titre(niveau) => self.edition.definir_titre(niveau),
            barre::Action::Style(style) => {
                self.edition.appliquer_style(style);
            }
            barre::Action::Puces => self.edition.basculer_puces(),
            barre::Action::Basculer(attribut) => {
                self.edition.basculer(attribut);
            }
            barre::Action::Lien => self.lien = Some((String::new(), true)),
            // Passées au ruban plus haut.
            A::TableauDe { .. } | A::Couleur(_) | A::Surligneur(_) | A::EffacerMiseEnForme => return,
        }
        // Une mise en forme = une étape d'annulation.
        self.edition
            .enregistrer((maintenant.max(0.0) * 1000.0) as u64, false);
        self.derniere_action = maintenant;
        let recherche_ouverte = matches!(action, A::Rechercher | A::Remplacer);
        if self.lien.is_none() && self.cellule.is_none() && self.atteindre.is_none() && !recherche_ouverte {
            self.focus_demande = true;
        }
    }

    /// Ctrl+F / Ctrl+H : ouvre la barre (la sélection d'une ligne devient la recherche) et donne
    /// le focus à son champ.
    fn ouvrir_recherche(&mut self, remplacer: bool) {
        let selection = self.edition.texte_selection();
        let r = self.recherche.get_or_insert_with(recherche::Recherche::default);
        if !selection.is_empty() && !selection.contains('\n') {
            r.requete = selection;
        }
        r.remplacer |= remplacer;
        r.focus = true;
        r.bilan = None;
    }

    /// Occurrences de la recherche ouverte (en cache tant que le texte et la requête ne
    /// changent pas) et nombre dans les tableaux.
    fn occurrences(&mut self) -> (Vec<(Position, Position)>, usize) {
        let Some(r) = &self.recherche else {
            return (Vec::new(), 0);
        };
        let cle_valide = self.trouvees.as_ref().is_some_and(|t| {
            t.generation == self.edition.generation && t.requete == r.requete && t.options == r.options
        });
        if !cle_valide {
            let texte = self.edition.occurrences(&r.requete, r.options);
            let tableaux: usize = self
                .edition
                .doc
                .blocs()
                .iter()
                .filter(|b| b.genre == BlockType::Table)
                .map(|b| note36_core::remplacement::compter(std::slice::from_ref(b), &r.requete, r.options))
                .sum();
            self.trouvees = Some(Trouvees {
                generation: self.edition.generation,
                requete: r.requete.clone(),
                options: r.options,
                texte,
                tableaux,
            });
        }
        self.trouvees
            .as_ref()
            .map(|t| (t.texte.clone(), t.tableaux))
            .unwrap_or_default()
    }

    /// Indice de l'occurrence sélectionnée, s'il y en a une.
    fn occurrence_courante(&self, trouvees: &[(Position, Position)]) -> Option<usize> {
        let (a, b) = self.edition.selection()?;
        trouvees.iter().position(|&o| o == (a, b))
    }

    /// Va à l'occurrence suivante (ou précédente) depuis le curseur, en bouclant.
    fn aller_occurrence(&mut self, suivante: bool) {
        let (trouvees, _) = self.occurrences();
        if trouvees.is_empty() {
            return;
        }
        let depuis = self.edition.selection().map_or(self.edition.curseur, |(a, _)| a);
        let i = if suivante {
            trouvees.iter().position(|(a, _)| *a > depuis).unwrap_or(0)
        } else {
            trouvees
                .iter()
                .rposition(|(a, _)| *a < depuis)
                .unwrap_or(trouvees.len() - 1)
        };
        let (a, b) = trouvees[i];
        self.edition.selectionner_plage(a, b);
        self.x_voulu = None;
    }

    /// La barre de recherche : F3 / Maj+F3 / Échap, puis ses demandes.
    fn barre_de_recherche(&mut self, ui: &mut Ui, theme: &Theme) {
        if self.recherche.is_none() {
            return;
        }
        let (f3, maj_f3, echap) = ui.input_mut(|i| {
            // Maj+F3 d'abord : `consume_key` sans Maj prendrait aussi Maj+F3.
            let maj_f3 = i.consume_key(Modifiers::SHIFT, Key::F3);
            let f3 = i.consume_key(Modifiers::NONE, Key::F3);
            let echap = self.cellule.is_none()
                && self.lien.is_none()
                && self.atteindre.is_none()
                && i.key_pressed(Key::Escape);
            (f3, maj_f3, echap)
        });
        let (trouvees, tableaux) = self.occurrences();
        let texte = recherche::compteur(self.occurrence_courante(&trouvees), trouvees.len(), tableaux);
        let coin = ui.max_rect().right_top();
        let mut demandes = match self.recherche.as_mut() {
            Some(r) => recherche::afficher(ui.ctx(), r, coin, &texte, theme),
            None => Vec::new(),
        };
        if maj_f3 {
            demandes.push(recherche::Demande::Precedente);
        } else if f3 {
            demandes.push(recherche::Demande::Suivante);
        }
        if echap {
            demandes.push(recherche::Demande::Fermer);
        }
        for demande in demandes {
            self.agir_recherche(ui.ctx(), demande);
        }
    }

    /// Une demande de la barre de recherche (aussi pour les tests).
    fn agir_recherche(&mut self, ctx: &Context, demande: recherche::Demande) {
        let ms = (ctx.input(|i| i.time).max(0.0) * 1000.0) as u64;
        {
            match demande {
                recherche::Demande::Suivante => self.aller_occurrence(true),
                recherche::Demande::Precedente => self.aller_occurrence(false),
                recherche::Demande::Remplacer => {
                    let (trouvees, _) = self.occurrences();
                    if self.occurrence_courante(&trouvees).is_some() {
                        let par = self
                            .recherche
                            .as_ref()
                            .map(|r| r.remplacement.clone())
                            .unwrap_or_default();
                        self.edition.inserer(&par);
                        self.edition.enregistrer(ms, false);
                        // La suivante peut commencer juste après le texte remplacé.
                        let ici = self.edition.curseur;
                        let (trouvees, _) = self.occurrences();
                        let suivante = trouvees.iter().find(|(a, _)| *a >= ici);
                        if let Some(&(a, b)) = suivante.or(trouvees.first()) {
                            self.edition.selectionner_plage(a, b);
                        }
                        self.x_voulu = None;
                    } else {
                        self.aller_occurrence(true);
                    }
                }
                recherche::Demande::ToutRemplacer => {
                    if let Some(r) = self.recherche.clone() {
                        let n = self
                            .edition
                            .remplacer_tout(&r.requete, &r.remplacement, r.options);
                        self.edition.enregistrer(ms, false);
                        let bilan = match n {
                            0 => "Aucun remplacement".to_owned(),
                            1 => "1 remplacement".to_owned(),
                            n => format!("{n} remplacements"),
                        };
                        if let Some(r) = self.recherche.as_mut() {
                            r.bilan = Some(bilan);
                        }
                    }
                }
                recherche::Demande::Fermer => {
                    self.recherche = None;
                    self.focus_demande = true;
                }
            }
        }
    }

    /// Petite fenêtre « Atteindre la ligne » (Ctrl+G, FR-108) : numéro de 1 au nombre de
    /// lignes ; hors bornes ou illisible, un message, la fenêtre reste ouverte. Vrai si elle
    /// vient de se fermer.
    fn fenetre_atteindre(&mut self, ctx: &Context) -> bool {
        let nb = self.edition.nb_lignes();
        let Some((saisie, premier)) = &mut self.atteindre else {
            return false;
        };
        let (mut aller, mut fermer) = (false, false);
        let cible = saisie
            .trim()
            .parse::<usize>()
            .ok()
            .filter(|n| (1..=nb).contains(n));
        egui::Window::new("Atteindre la ligne")
            .id(Id::new("36note-fenetre-atteindre"))
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_TOP, vec2(0.0, 72.0))
            .show(ctx, |ui| {
                ui.label(format!("Numéro de ligne (1 à {nb})"));
                let champ = ui.add(egui::TextEdit::singleline(saisie).desired_width(120.0));
                if *premier {
                    champ.request_focus();
                    *premier = false;
                }
                if champ.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                    aller = true;
                }
                if cible.is_none() {
                    ui.label(
                        RichText::new(format!("Entrez un nombre entre 1 et {nb}."))
                            .size(12.0)
                            .color(ui.visuals().warn_fg_color),
                    );
                }
                ui.horizontal(|ui| {
                    aller |= ui
                        .add_enabled(cible.is_some(), egui::Button::new("Atteindre"))
                        .clicked();
                    fermer |= ui.button("Annuler").clicked();
                });
                fermer |= ui.input(|i| i.key_pressed(Key::Escape));
            });
        let aller = aller && cible.is_some();
        if let (true, Some(n)) = (aller, cible) {
            let p = self.edition.hors_atomique(Position::new(n - 1, 0), true);
            self.edition.aller(p, false);
            self.x_voulu = None;
        }
        if aller || fermer {
            self.atteindre = None;
            self.focus_demande = true;
        }
        aller || fermer
    }

    /// Petite fenêtre « Lien » : l'adresse est insérée en clair (D-003). Vrai si elle vient
    /// de se fermer.
    fn fenetre_lien(&mut self, ctx: &Context) -> bool {
        let Some((adresse, premier)) = &mut self.lien else {
            return false;
        };
        let (mut inserer, mut fermer) = (false, false);
        egui::Window::new("Lien")
            .id(Id::new("36note-fenetre-lien"))
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_TOP, vec2(0.0, 72.0))
            .show(ctx, |ui| {
                ui.label("Adresse");
                let champ = ui.add(
                    egui::TextEdit::singleline(adresse)
                        .hint_text("https://…")
                        .desired_width(280.0),
                );
                if *premier {
                    champ.request_focus();
                    *premier = false;
                }
                if champ.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                    inserer = true;
                }
                ui.horizontal(|ui| {
                    inserer |= ui.button("Insérer").clicked();
                    fermer |= ui.button("Annuler").clicked();
                });
                fermer |= ui.input(|i| i.key_pressed(Key::Escape));
            });
        if inserer {
            let adresse = std::mem::take(adresse);
            self.edition.inserer_lien(&adresse);
            let maintenant = ctx.input(|i| i.time).max(0.0);
            self.edition.enregistrer((maintenant * 1000.0) as u64, false);
        }
        if inserer || fermer {
            self.lien = None;
            self.focus_demande = true;
        }
        inserer || fermer
    }

    /// Fait un geste qui efface une sélection prenant des tableaux ou des images, sans
    /// confirmation (FR-147) : ils sont retirés, puis le geste lui-même agit sur le texte qui
    /// reste sélectionné. L'appelant en fait une seule étape d'annulation.
    fn effacer_avec_atomiques(
        &mut self,
        ctx: &Context,
        geste: &Event,
        dossier: Option<&Path>,
        theme: &Theme,
    ) {
        if matches!(geste, Event::Cut) {
            self.copier(ctx, dossier, theme);
        }
        self.edition.retirer_atomiques_de_selection();
        match geste {
            Event::Text(texte) => self.edition.inserer(texte),
            Event::Ime(ImeEvent::Commit(texte)) => {
                self.preedition.clear();
                self.edition.inserer(texte);
            }
            Event::Key { key: Key::Enter, .. } => self.edition.entree(),
            Event::Key { key: Key::Tab, .. } => self.edition.inserer("\t"),
            // Retour arrière, Suppr, Couper : la sélection restante seulement.
            _ => {
                if self.edition.selection().is_some() {
                    self.edition.retour_arriere();
                }
            }
        }
        self.x_voulu = None;
    }

    /// Met en page les lignes visibles ; leurs rangées mesurées remplacent l'estimation (le plan
    /// est refait tant qu'une correction déplace les lignes visibles).
    fn lignes_visibles(
        &mut self,
        ui: &Ui,
        vue: Rect,
        theme: &Theme,
        largeur_texte: Option<f32>,
        avec_images: bool,
    ) -> (Plan, usize, usize, HashMap<usize, Arc<Affichee>>) {
        let mut galleys: HashMap<usize, Arc<Affichee>> = HashMap::new();
        let mut plan = self.plan(largeur_texte);
        for _ in 0..3 {
            let (premiere, derniere) = (plan.ligne_a(vue.min.y), plan.ligne_a(vue.max.y));
            let mut corrige = false;
            for n in premiere..=derniere {
                if galleys.contains_key(&n) {
                    continue;
                }
                let affichee = self.mettre_en_page(ui, n, theme, largeur_texte);
                if (avec_images && self.lignes_images.binary_search(&n).is_ok())
                    || self.grilles.contains_key(&n)
                {
                    // Hauteur de l'image ou du tableau, déjà placée.
                    galleys.insert(n, affichee);
                    continue;
                }
                let mesure = self.hauteur_mesuree(n, &affichee);
                if let Some((texte, genre)) = self.edition.doc.texte(n) {
                    let cle = self.cle_mesure(n, texte, genre);
                    self.mesurees.insert(cle, mesure);
                }
                if let Some(h) = self.hauteurs.get_mut(n)
                    && (*h - mesure).abs() > 0.25
                {
                    *h = mesure;
                    corrige = true;
                }
                galleys.insert(n, affichee);
            }
            if !corrige {
                return (plan, premiere, derniere, galleys);
            }
            plan = self.plan(largeur_texte);
        }
        let (premiere, derniere) = (plan.ligne_a(vue.min.y), plan.ligne_a(vue.max.y));
        for n in premiere..=derniere {
            galleys
                .entry(n)
                .or_insert_with(|| self.mettre_en_page(ui, n, theme, largeur_texte));
        }
        (plan, premiere, derniere, galleys)
    }

    fn dessiner(
        &mut self,
        ui: &mut Ui,
        vue: Rect,
        theme: &Theme,
        cadre: &Cadre,
        zone: &Zone,
        mut note: Option<&mut Note<'_>>,
    ) {
        let (plan, premiere, derniere, galleys) =
            self.lignes_visibles(ui, vue, theme, cadre.largeur_texte, note.is_some());
        self.lignes_affichees = (premiere, derniere);

        let largeur_images = cadre.marge + INTERIEUR_GAUCHE + self.largeur_images + INTERIEUR_DROITE;
        let largeur_contenu = match cadre.largeur_texte {
            Some(_) => ui.available_width().max(largeur_images),
            None => (cadre.marge + INTERIEUR_GAUCHE + self.largeur_max + INTERIEUR_DROITE + LARGEUR_CURSEUR)
                .max(largeur_images)
                .max(ui.available_width()),
        };
        let hauteur_contenu = plan.hauts.last().copied().unwrap_or(0.0) + INTERIEUR_HAUT;
        let (_, rect) = ui.allocate_space(vec2(largeur_contenu, hauteur_contenu.max(vue.height())));
        let reponse = ui.interact(rect, cadre.id, Sense::click_and_drag());
        let origine = rect.min;
        let visible = vue.translate(origine.to_vec2());
        let x_texte = cadre.marge + INTERIEUR_GAUCHE;

        self.souris_tableaux(ui, &reponse, &plan, origine, x_texte);
        self.suivre_champ_cellule(ui.ctx());
        if self.appui_tableau {
            liens::poser_survol(ui.ctx(), cadre.id, None);
        } else {
            self.souris(ui, &reponse, &plan, &galleys, theme, origine, visible, cadre);
        }
        let lien_survole = liens::survol(ui.ctx(), cadre.id);

        let peintre = ui.painter_at(visible);
        peintre.rect_filled(visible, 0.0, theme.fond_edition);
        let curseur = self.edition.curseur;
        let selection = self.edition.selection();

        if cadre.numeros {
            // Ligne du curseur surlignée sur toute la largeur, marge comprise.
            let ligne_courante = Rect::from_min_max(
                pos2(visible.min.x, origine.y + plan.haut(curseur.ligne)),
                pos2(visible.max.x, origine.y + plan.bas(curseur.ligne)),
            );
            peintre.rect_filled(ligne_courante, 0.0, theme.ligne_courante);
        }
        let zoom_page = self.zoom;
        if let Some(en_tete) = &mut self.page {
            // Titre modifiable sur place (FR-118).
            vue_page::afficher_en_tete(
                ui,
                &peintre,
                en_tete,
                pos2(origine.x + x_texte, origine.y),
                cadre.largeur_texte.unwrap_or(vue_page::LARGEUR_PAGE),
                zoom_page,
                theme,
                cadre.id.with("titre-page"),
            );
        }

        // Occurrences de la recherche ouverte (FR-042), surlignées sous le texte.
        let surlignees: Vec<(Position, Position)> = if self.recherche.is_some() {
            let (trouvees, _) = self.occurrences();
            trouvees
                .into_iter()
                .filter(|(a, _)| (premiere..=derniere).contains(&a.ligne))
                .collect()
        } else {
            Vec::new()
        };
        let surlignage = theme.accent.gamma_multiply(0.35);
        let mut barre = None;
        let mut barre_apres = None;
        self.rects_images.clear();
        self.coins_tableaux.clear();
        for n in premiere..=derniere {
            let Some(ligne) = galleys.get(&n) else { continue };
            let debut_ligne = pos2(origine.x + x_texte, origine.y + plan.haut(n));
            if let Some(note) = note.as_deref_mut()
                && self.lignes_images.binary_search(&n).is_ok()
                && let (Some(reference), Some(taille)) = (
                    self.image_de(n).map(|r| self.gestes_image.montree(n, r.clone())),
                    self.taille_image(n, note.images, zone),
                )
            {
                self.peindre_image(
                    ui,
                    note,
                    &reference,
                    taille,
                    debut_ligne,
                    &plan,
                    n,
                    cadre,
                    zone,
                    &selection,
                    theme,
                );
                continue;
            }
            if let Some(grille) = self.grilles.get(&n).cloned() {
                self.suivre_cellule(n, &grille);
                let haut = debut_ligne.y + self.decalage_grille(&grille);
                let largeur_vue = self
                    .largeur_tableaux
                    .map_or(grille.largeur(), |l| l.min(grille.largeur()));
                let cadre_tableau =
                    Rect::from_min_size(pos2(debut_ligne.x, haut), vec2(largeur_vue, grille.hauteur()));
                self.defiler_tableau(ui, n, &grille, cadre_tableau);
                let coin = pos2(debut_ligne.x - self.decalage_x(n, &grille), haut);
                let peintre_tableau = if self.tableau_large(&grille) {
                    peintre.with_clip_rect(
                        cadre_tableau
                            .expand2(vec2(1.0, 1.0))
                            .intersect(peintre.clip_rect()),
                    )
                } else {
                    peintre.clone()
                };
                self.peindre_tableau(ui, &peintre_tableau, n, coin, &grille, theme, visible, &selection);
                // Images des cellules (FR-141), coupées au cadre d'un tableau large.
                self.coins_tableaux.insert(n, coin);
                let coupe = if self.tableau_large(&grille) {
                    cadre_tableau
                } else {
                    visible
                };
                self.peindre_images_cellules(ui, note.as_deref_mut(), n, coin, &grille, theme, coupe);
                self.barre_tableau(ui, n, &grille, debut_ligne.x, haut + grille.hauteur(), theme);
                if self.apres_tableau == Some(n) {
                    // Curseur à droite du tableau, à hauteur de sa dernière rangée (FR-148).
                    let derniere = grille
                        .cellule(grille.lignes.saturating_sub(1), 0)
                        .translate(coin.to_vec2());
                    let x = cadre_tableau.right() + 3.0;
                    barre_apres = Some(Rect::from_min_max(
                        pos2(x, derniere.min.y + RETRAIT_CURSEUR),
                        pos2(x + LARGEUR_CURSEUR, derniere.max.y - RETRAIT_CURSEUR),
                    ));
                }
                continue;
            }
            let coin = debut_ligne + vec2(ligne.retrait, 0.0);
            let galley = &ligne.galley;
            // Menu « Styles » (FR-139) : bande du bloc de code et fonds du code sous le texte ;
            // le texte d'un bloc de code en page est coupé à sa bande.
            let peintre = self.peindre_styles(
                ui,
                &peintre,
                n,
                ligne,
                debut_ligne,
                coin,
                origine.y + plan.bas(n),
                cadre.largeur_texte,
                visible,
                theme,
            );
            if let Some(marque) = &ligne.marque {
                let (milieu, police) = match self.page {
                    // En page : au milieu de la première rangée, quelle que soit sa taille.
                    Some(_) => (
                        ligne
                            .galley
                            .rows
                            .first()
                            .map_or(self.hauteur() / 2.0, |r| r.rect().center().y),
                        vue_page::police_marque(self.zoom),
                    ),
                    None => (self.hauteur() / 2.0, rendu::police(self.gabarit())),
                };
                // Sur la ligne de base du texte (FR-140) ; ligne vide : au milieu de la rangée.
                let puce = peintre.layout_no_wrap(marque.clone(), police, theme.texte);
                let y = match (centrage::ligne_de_base(galley), centrage::ligne_de_base(&puce)) {
                    (Some(base), Some(base_puce)) => base - base_puce,
                    _ => milieu - puce.size().y / 2.0,
                };
                peintre.galley(debut_ligne + vec2(0.0, y), puce, theme.texte);
            }
            for &(a, b) in surlignees.iter().filter(|(a, _)| a.ligne == n) {
                peindre_plage(&peintre, galley, coin, a.colonne, b.colonne, false, surlignage);
            }
            if let Some((a, b)) = selection
                && a.ligne <= n
                && n <= b.ligne
            {
                let debut = if n == a.ligne { a.colonne } else { 0 };
                let fin = if n == b.ligne {
                    b.colonne
                } else {
                    self.edition.longueur(n)
                };
                peindre_selection(&peintre, galley, coin, debut, fin, n != b.ligne, theme);
            }
            peintre.galley(coin, galley.clone(), theme.texte);
            if let Some(gras) = &ligne.gras {
                peintre.galley(
                    coin + vec2(mise_en_forme::DECALAGE_GRAS, 0.0),
                    gras.clone(),
                    theme.texte,
                );
            }
            if let Some((_, colonnes)) = lien_survole.as_ref().filter(|(l, _)| *l == n) {
                liens::souligner(&peintre, galley, coin, colonnes.clone(), theme.lien);
            }
            if n == curseur.ligne {
                let colonne = if self.edition.est_atomique(n) {
                    0
                } else {
                    curseur.colonne
                };
                let r = galley
                    .pos_from_cursor(curseur_galley(colonne))
                    .translate(coin.to_vec2());
                barre = Some(Rect::from_min_max(
                    pos2(r.min.x, r.min.y + RETRAIT_CURSEUR),
                    pos2(r.min.x + LARGEUR_CURSEUR, r.max.y - RETRAIT_CURSEUR),
                ));
            }
        }
        // Glisser d'une image en cours (FR-126) : suivi du pointeur, même image hors de la vue.
        self.suivre_gestes_image(
            ui,
            &plan,
            origine,
            visible,
            (
                origine.x + x_texte,
                origine.x + x_texte + cadre.largeur_texte.unwrap_or(vue_page::LARGEUR_PAGE),
            ),
            theme,
        );
        // Curseur hors de la vue (Page suivante, Ctrl+Fin…) : position d'après le plan.
        let barre = barre_apres.or(barre).unwrap_or_else(|| {
            Rect::from_min_size(
                pos2(
                    origine.x + x_texte,
                    origine.y + plan.haut(curseur.ligne) + RETRAIT_CURSEUR,
                ),
                vec2(LARGEUR_CURSEUR, self.hauteur() - 2.0 * RETRAIT_CURSEUR),
            )
        });
        // Menu clic droit (FR-137).
        let dossier = note.as_deref().map(|n| n.dossier);
        self.menu_contextuel(
            ui, &reponse, &plan, &galleys, theme, origine, cadre, barre, dossier,
        );

        if cadre.a_le_focus {
            if self.curseur_visible(ui) {
                peintre.rect_filled(barre, 0.0, theme.texte);
            }
            if !self.preedition.is_empty() {
                let pre = ui.fonts(|f| {
                    f.layout_no_wrap(
                        self.preedition.clone(),
                        rendu::police(self.gabarit()),
                        theme.texte,
                    )
                });
                let ou = pos2(barre.max.x + 1.0, barre.center().y - pre.size().y / 2.0);
                let fond = Rect::from_min_size(ou, pre.size());
                peintre.rect_filled(fond, 0.0, theme.fond_edition);
                peintre.galley(ou, pre, theme.texte);
                peintre.hline(fond.x_range(), fond.max.y, Stroke::new(1.0_f32, theme.texte));
            }
            ui.ctx().output_mut(|o| {
                o.ime = Some(IMEOutput {
                    rect: visible,
                    cursor_rect: barre,
                })
            });
        }
        let vu = (curseur, self.edition.generation);
        self.montrer_cellule(ui, &plan, origine, x_texte, visible);
        // Saisie dans un tableau : le modifier ne ramène pas la vue au curseur du texte, resté
        // ailleurs ; seul un déplacement de ce curseur (recherche) le fait.
        if self.cellule.is_some() || self.cellules.is_some() {
            self.curseur_vu = self.curseur_vu.map(|(p, _)| (p, self.edition.generation));
        }
        if self.curseur_vu != Some(vu) {
            // Le curseur ne doit pas finir sous la marge fixe quand le texte défile en largeur.
            let cible = Rect::from_min_max(
                pos2(
                    barre.min.x - cadre.marge - INTERIEUR_GAUCHE,
                    barre.min.y - RETRAIT_CURSEUR,
                ),
                pos2(barre.max.x + INTERIEUR_DROITE, barre.max.y + RETRAIT_CURSEUR),
            );
            ui.scroll_to_rect(cible, None);
            self.curseur_vu = Some(vu);
        }

        if cadre.numeros {
            self.peindre_marge(
                &peintre, &plan, premiere, derniere, &galleys, origine, visible, theme, cadre,
            );
        }
        self.peindre_avis(ui, &peintre, visible, theme);
    }

    /// Grille d'un tableau, sa sélection et, s'il y en a une, la cellule en cours de saisie.
    #[allow(clippy::too_many_arguments)]
    fn peindre_tableau(
        &mut self,
        ui: &mut Ui,
        peintre: &egui::Painter,
        n: usize,
        coin: Pos2,
        grille: &tableau::Grille,
        theme: &Theme,
        visible: Rect,
        selection: &Option<(Position, Position)>,
    ) {
        let gabarit = tableau::gabarit_cellule(self.polices, self.zoom);
        let sauf = self.cellule.as_ref().filter(|c| c.ligne == n).map(|c| (c.l, c.c));
        if let Some(table) = self.edition.tableau(n) {
            tableau::peindre(peintre, ui, coin, grille, table, theme, gabarit, visible, sauf);
        }
        if let Some((a, b)) = selection
            && a.ligne <= n
            && n < b.ligne
        {
            let rect = Rect::from_min_size(coin, vec2(grille.largeur(), grille.hauteur()));
            peintre.rect_filled(rect, 0.0, theme.selection.gamma_multiply(0.5));
        }
        self.peindre_cellules(peintre, n, coin, grille, theme);
        if sauf.is_some() {
            self.editer_cellule(ui, coin, grille, theme, gabarit);
        }
    }

    /// Champ de saisie posé sur la cellule en cours : Tab / Maj+Tab, Entrée, ↑ / ↓ et Échap
    /// déplacent la saisie (voir [`tableau::suivante`]) ; chaque modification est recopiée
    /// dans le tableau par `definir_cellule` (portions recalées).
    fn editer_cellule(
        &mut self,
        ui: &mut Ui,
        coin: Pos2,
        grille: &tableau::Grille,
        theme: &Theme,
        gabarit: rendu::Gabarit,
    ) {
        let Some(mut cel) = self.cellule.clone() else {
            return;
        };
        let Some(table) = self.edition.tableau(cel.ligne) else {
            self.cellule = None;
            return;
        };
        let (nb_l, nb_c) = (table.nb_lignes(), table.nb_colonnes());
        let Some(stocke) = table.rows.get(cel.l).and_then(|r| r.get(cel.c)).cloned() else {
            self.cellule = None;
            return;
        };
        let portions = table.portions_a(cel.l, cel.c).to_vec();
        let entete = table.header_row && cel.l == 0;
        let id = self.id_cellule(&cel);
        let mut suite = None;
        // Échap : egui retire le focus du champ avant qu'on le voie ; la saisie déjà ouverte
        // en sort quand même sous le tableau.
        if !cel.focus && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            suite = Some(tableau::Suite::Dessous);
        }
        if suite.is_none() && ui.memory(|m| m.has_focus(id)) && self.page.is_some() {
            // Vue complète (FR-061, FR-062) : Maj+flèches choisissent des cellules, Ctrl+B / I /
            // U mettent la cellule en forme, une grille collée se pose depuis cette cellule.
            if let Some(touche) = self.maj_fleche_en_saisie(ui, id, &stocke) {
                self.etendre_depuis_saisie(ui.ctx(), cel.ligne, cel.l, cel.c, touche);
                return;
            }
            let mut attribut = None;
            ui.input_mut(|i| {
                for (touche, a) in [
                    (Key::B, Attribut::Gras),
                    (Key::I, Attribut::Italique),
                    (Key::U, Attribut::Souligne),
                ] {
                    if attribut.is_none() && i.consume_key(Modifiers::COMMAND, touche) {
                        attribut = Some(a);
                    }
                }
            });
            if let Some(a) = attribut {
                self.styler_cellules_visees(&note36_core::copie_tableau::StyleCellules::Basculer(a));
                self.edition.enregistrer(Self::millisecondes(ui), false);
                return;
            }
            let grille = ui.input_mut(|i| {
                let k = i.events.iter().position(|e| {
                    matches!(e, Event::Paste(t)
                            if t.contains('\t') || tableau_page::copie_avec_images(t))
                })?;
                match i.events.remove(k) {
                    Event::Paste(t) => Some(t),
                    _ => None,
                }
            });
            // Cellules copiées ici avec leurs images (D-064) : collées depuis cette cellule par
            // le propriétaire, qui en copie d'abord les fichiers.
            if let Some(texte) = &grille
                && self.page.is_some()
                && self.coller_copie_avec_images(ui, cel.ligne, cel.l, cel.c, texte)
            {
                self.cellule = None;
                return;
            }
            if let Some(texte) = grille {
                self.coller_dans_tableau(ui, cel.ligne, cel.l, cel.c, &texte);
                self.edition.enregistrer(Self::millisecondes(ui), false);
                return;
            }
        }
        // → au bout du texte de la dernière cellule : curseur à droite du tableau (FR-148).
        if suite.is_none()
            && ui.memory(|m| m.has_focus(id))
            && (cel.l + 1, cel.c + 1) == (nb_l, nb_c)
            && egui::TextEdit::load_state(ui.ctx(), id)
                .and_then(|e| e.cursor.char_range())
                .is_some_and(|r| r.is_empty() && r.primary.index >= stocke.chars().count())
            && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::ArrowRight))
        {
            suite = Some(tableau::Suite::Droite);
        }
        if suite.is_none() && ui.memory(|m| m.has_focus(id)) {
            ui.input_mut(|i| {
                for (touche, maj) in [
                    (Key::Tab, true),
                    (Key::Tab, false),
                    (Key::Enter, false),
                    (Key::ArrowDown, false),
                    (Key::ArrowUp, false),
                    (Key::Escape, false),
                ] {
                    let m = if maj { Modifiers::SHIFT } else { Modifiers::NONE };
                    if suite.is_none() && i.consume_key(m, touche) {
                        suite = Some(tableau::suivante(cel.l, cel.c, nb_l, nb_c, touche, maj));
                    }
                }
            });
        }
        // Un texte de plusieurs lignes collé dans la cellule y entre sur une seule. Seul le texte
        // collé est touché : la cellule peut déjà porter des retours à la ligne (Excel, téléphone),
        // qui font partie de la note et restent.
        if ui.memory(|m| m.has_focus(id)) {
            ui.input_mut(|i| {
                for e in &mut i.events {
                    if let Event::Paste(t) = e
                        && t.contains(['\r', '\n'])
                    {
                        *t = t.replace(['\r', '\n'], " ");
                    }
                }
            });
        }
        let rect = grille
            .bande_texte(cel.l, cel.c)
            .translate(coin.to_vec2())
            .shrink(1.0);
        let largeur_texte = grille.largeur_texte(cel.c);
        ui.painter().rect_filled(rect, 0.0, theme.fond_edition);
        let mut texte = stocke.clone();
        let mut mise_en_page = |ui: &Ui, tampon: &dyn egui::TextBuffer, _largeur: f32| {
            let t = tampon.as_str();
            let recalees;
            let p = if t == stocke {
                portions.as_slice()
            } else {
                recalees = note36_core::styles::recaler(&portions, &stocke, t);
                recalees.as_slice()
            };
            let job = tableau::job_cellule(t, p, entete, theme, gabarit, largeur_texte);
            ui.fonts(|f| f.layout_job(job))
        };
        // Champ multiligne pour que le texte s'y replie comme dans la cellule peinte (FR-122) ;
        // aucune touche n'y insère de saut de ligne (Entrée passe à la cellule du dessous).
        let reponse = ui.put(
            rect,
            egui::TextEdit::multiline(&mut texte)
                .id(id)
                .frame(false)
                .margin(vec2((grille.marge - 1.0).max(0.0), 0.0))
                .desired_width(rect.width())
                .desired_rows(1)
                .min_size(rect.size())
                .vertical_align(egui::Align::Center)
                .return_key(None)
                .text_color(theme.texte)
                .layouter(&mut mise_en_page),
        );
        // Ctrl+V d'une image dans la cellule en saisie (FR-141) : le champ a le focus.
        self.focus_cellule = reponse.has_focus() || cel.focus;
        if cel.focus {
            reponse.request_focus();
            cel.focus = false;
        } else if suite.is_none() && !reponse.has_focus() {
            // Clic ailleurs : la saisie se ferme. En page, un clic hors de la zone d'écriture
            // (le ruban) laisse la cellule choisie, pour que le bouton la mette en forme.
            let hors_zone = ui
                .input(|i| i.pointer.press_origin())
                .is_some_and(|p| !ui.clip_rect().contains(p));
            if self.page.is_some() && hors_zone {
                self.cellules = Some(tableau_page::SelectionCellules {
                    ligne: cel.ligne,
                    ancre: (cel.l, cel.c),
                    fin: (cel.l, cel.c),
                });
            }
            self.cellule = None;
            return;
        }
        let ms = Self::millisecondes(ui);
        if texte != stocke {
            let (l, c) = (cel.l, cel.c);
            self.edition
                .modifier_tableau(cel.ligne, |t| t.definir_cellule(l, c, &texte));
            self.edition.enregistrer(ms, true);
        }
        match suite {
            None => self.cellule = Some(cel),
            Some(suite) => self.quitter_cellule(ui, cel, suite),
        }
    }

    /// Va où mène une touche de navigation tapée dans la cellule `cel`.
    fn quitter_cellule(&mut self, ui: &Ui, mut cel: tableau::CelluleEnCours, suite: tableau::Suite) {
        let ms = Self::millisecondes(ui);
        let nb_l = self.edition.tableau(cel.ligne).map_or(0, |t| t.nb_lignes());
        match suite {
            tableau::Suite::Cellule { l, c, ajouter } => {
                if ajouter && nb_l >= tableau::LIGNES_MAX {
                    self.avis = Some((ui.input(|i| i.time), tableau::AVIS_BORNES));
                } else {
                    if ajouter {
                        self.edition.modifier_tableau(cel.ligne, |t| t.inserer_ligne(l));
                        self.edition.enregistrer(ms, false);
                    }
                    cel.l = l;
                    cel.c = c;
                }
                cel.focus = true;
                self.cellule = Some(cel);
            }
            tableau::Suite::Droite => {
                self.cellule = None;
                self.apres_tableau = Some(cel.ligne);
                self.focus_demande = true;
                self.derniere_action = ui.input(|i| i.time);
            }
            sortie => {
                let n = cel.ligne;
                self.cellule = None;
                if sortie == tableau::Suite::Dessous
                    && (n + 1 >= self.edition.nb_lignes() || self.edition.est_atomique(n + 1))
                {
                    // Rien à écrire dessous (tableau en fin de note, ou suivi d'une image) : un
                    // paragraphe s'ouvre (FR-148).
                    self.edition.ouvrir_paragraphe_apres(n);
                    self.edition.enregistrer(ms, false);
                } else {
                    let cible = if sortie == tableau::Suite::Dessous {
                        Position::new(n + 1, 0)
                    } else {
                        let l = n.saturating_sub(1);
                        Position::new(l, self.edition.longueur(l))
                    };
                    self.edition.aller(cible, false);
                }
                self.focus_demande = true;
                self.derniere_action = ui.input(|i| i.time);
            }
        }
    }

    /// Une cellule est ouverte, mais son champ n'a pas encore le clavier : il le prend en se
    /// dessinant, à la fin de l'image. Ce qui est tapé ou collé d'ici là est pour elle, à la fin de
    /// son texte et avec les touches de son champ ; le reste (Suppr, Ctrl+D, F5…) est ignoré. Rien
    /// ne va au texte de la note. `None` : pas de telle cellule, ou événement sans saisie.
    fn taper_avant_le_champ(&mut self, ui: &Ui, evenement: &Event) -> Option<bool> {
        let cel = self.cellule.clone().filter(|c| c.focus)?;
        let (n, l, c) = (cel.ligne, cel.l, cel.c);
        let Some((mut texte, nb_l, nb_c)) = self
            .edition
            .tableau(n)
            .and_then(|t| Some((t.rows.get(l)?.get(c)?.clone(), t.nb_lignes(), t.nb_colonnes())))
        else {
            // Tableau ou cellule disparus : plus de saisie.
            self.cellule = None;
            return None;
        };
        match evenement {
            Event::Text(t) | Event::Ime(ImeEvent::Commit(t)) if !t.chars().any(char::is_control) => {
                self.preedition.clear();
                texte.push_str(t);
            }
            Event::Paste(t) => {
                self.coller_brut = false;
                if self.page.is_some() && (t.contains('\t') || tableau_page::copie_avec_images(t)) {
                    if self.coller_copie_avec_images(ui, n, l, c, t) {
                        self.cellule = None;
                    } else {
                        self.coller_dans_tableau(ui, n, l, c, t);
                    }
                    return Some(true);
                }
                texte.push_str(&t.replace(['\r', '\n'], " "));
            }
            Event::Key {
                key,
                pressed: true,
                modifiers: m,
                ..
            } => {
                let fleche = matches!(key, Key::ArrowUp | Key::ArrowDown);
                match key {
                    // Pendant une composition IME, les touches appartiennent à l'IME.
                    _ if !self.preedition.is_empty() => return Some(false),
                    _ if m.command || m.alt || (m.shift && fleche) => return Some(false),
                    Key::Backspace => {
                        texte.pop();
                    }
                    Key::Tab | Key::Enter | Key::ArrowUp | Key::ArrowDown | Key::Escape => {
                        self.quitter_cellule(ui, cel, tableau::suivante(l, c, nb_l, nb_c, *key, m.shift));
                        return Some(true);
                    }
                    _ => return Some(false),
                }
            }
            Event::Ime(_) => {
                // La composition continue dans le champ : rien au curseur du texte.
                self.preedition.clear();
                return Some(false);
            }
            Event::Text(_) | Event::Copy | Event::Cut => return Some(false),
            _ => return None,
        }
        Some(
            self.edition
                .modifier_tableau(n, |t| t.definir_cellule(l, c, &texte)),
        )
    }

    /// La cellule ouverte attend-elle le clavier alors que la zone ne l'a pas ? Tab ou Entrée
    /// viennent de l'ouvrir (le clavier est encore au champ de la précédente), ou la page a défilé
    /// loin d'elle : son champ, qui n'était plus dessiné, a perdu le clavier, et la frappe l'y
    /// ramène.
    fn cellule_attend_le_clavier(&mut self, ui: &Ui) -> bool {
        let Some(cel) = &self.cellule else {
            return false;
        };
        let id = self.id_cellule(cel);
        let precedent = self.champ_cellule.as_ref().map(|(_, i)| *i);
        let (libre, a_un_autre) = ui.memory(|m| {
            let clavier = m.focused();
            (
                clavier.is_none() && m.allows_interaction(ui.layer_id()),
                clavier.is_some() && clavier == precedent && clavier != Some(id),
            )
        });
        if cel.focus {
            return libre || a_un_autre;
        }
        let (premiere, derniere) = self.lignes_affichees;
        let hors_de_l_ecran = !(premiere..=derniere).contains(&cel.ligne);
        let tape = |e: &Event| match e {
            Event::Key { pressed: false, .. } => false,
            e => matches!(e, Event::Paste(_)) || est_une_frappe(e),
        };
        if !(libre && hors_de_l_ecran && ui.input(|i| i.events.iter().any(tape))) {
            return false;
        }
        // La saisie reprend à la fin du texte.
        self.oublier_champ_cellule();
        if let Some(cel) = &mut self.cellule {
            cel.focus = true;
        }
        true
    }

    /// Ramène à l'écran la cellule ouverte : hors de la vue, son champ ne serait pas dessiné et
    /// n'aurait jamais le clavier.
    fn montrer_cellule(&self, ui: &Ui, plan: &Plan, origine: Pos2, x_texte: f32, visible: Rect) {
        let Some(cel) = self.cellule.as_ref().filter(|c| c.focus) else {
            return;
        };
        let Some(grille) = self.grilles.get(&cel.ligne) else {
            return;
        };
        let coin = origine
            + vec2(
                x_texte - self.decalage_x(cel.ligne, grille),
                plan.haut(cel.ligne) + self.decalage_grille(grille),
            );
        let rect = grille.cellule(cel.l, cel.c).translate(coin.to_vec2());
        if !visible.y_range().intersects(rect.y_range()) {
            ui.scroll_to_rect(rect, None);
        }
    }

    /// Clic dans une cellule : saisie ; clic droit : menu du tableau (FR-036).
    fn souris_tableaux(
        &mut self,
        ui: &mut Ui,
        reponse: &egui::Response,
        plan: &Plan,
        origine: Pos2,
        x_texte: f32,
    ) {
        if !ui.input(|i| i.pointer.any_down()) {
            self.appui_tableau = false;
        }
        // Images des cellules (FR-141) : choix, poignées, clic droit.
        if self.souris_images_cellules(ui, reponse) {
            return;
        }
        let appui = ui.input(|i| i.pointer.primary_pressed()) && appui_sur(reponse);
        if appui && let Some(p) = reponse.interact_pointer_pos() {
            match self.cellule_au_point_local(plan, p - origine, x_texte) {
                Some((n, l, c, local)) => {
                    let tri = self
                        .grilles
                        .get(&n)
                        .is_some_and(|g| self.sur_le_tri(n, l, c, local, g));
                    if tri {
                        self.trier(ui, n, c);
                    } else if !self.appui_cellule(ui, reponse.id, n, l, c) {
                        self.ouvrir_cellule(n, l, c);
                    }
                    self.appui_tableau = true;
                    self.apres_tableau = None;
                }
                None => {
                    self.cellules = None;
                    self.apres_tableau = self.a_droite_d_un_tableau(plan, p - origine, x_texte);
                    if self.apres_tableau.is_some() {
                        self.cellule = None;
                        self.appui_tableau = true;
                        self.focus_demande = true;
                        self.derniere_action = ui.input(|i| i.time);
                    }
                }
            }
        }
        if self.glisse.is_some() {
            let sous = reponse
                .interact_pointer_pos()
                .and_then(|p| self.cellule_au_point(plan, p - origine, x_texte));
            self.glisser_cellules(ui, reponse.id, sous);
        }
        if reponse.secondary_clicked() {
            self.menu_tableau = reponse
                .interact_pointer_pos()
                .and_then(|p| self.cellule_au_point(plan, p - origine, x_texte));
        }
        if let Some((n, l, c)) = self.menu_tableau {
            reponse.context_menu(|ui| self.menu_du_tableau(ui, n, l, c));
        }
    }

    /// Menu contextuel d'une cellule : lignes, colonnes, tri (bornes : 5 000 × 100).
    fn menu_du_tableau(&mut self, ui: &mut Ui, n: usize, l: usize, c: usize) {
        let Some(table) = self.edition.tableau(n) else {
            ui.close();
            return;
        };
        let (nb_l, nb_c) = (table.nb_lignes(), table.nb_colonnes());
        let mut entete = table.header_row;
        let dessus = table.peut_inserer_au_dessus(l);
        let lignes_ok = nb_l < tableau::LIGNES_MAX;
        let colonnes_ok = nb_c < tableau::COLONNES_MAX;
        let mut choix: Option<OperationTableau> = None;
        let entree = |ui: &mut Ui, libelle: &str, permis: bool, raison: &str| {
            ui.add_enabled(permis, egui::Button::new(libelle))
                .on_disabled_hover_text(raison)
                .clicked()
        };
        // Image du presse-papiers dans cette cellule (FR-141), prise par le propriétaire.
        if ui.button(images_cellules::COLLER_IMAGE).clicked() {
            self.collage_cellule = Some((n, l, c));
            self.demander_collage_image();
            ui.close();
            return;
        }
        ui.separator();
        if entree(
            ui,
            "Insérer une ligne au-dessus",
            dessus && lignes_ok,
            if dessus {
                tableau::AVIS_BORNES
            } else {
                "Pas au-dessus de l’en-tête"
            },
        ) {
            choix = Some(Box::new(move |t| t.inserer_ligne(l)));
        }
        if entree(
            ui,
            "Insérer une ligne au-dessous",
            lignes_ok,
            tableau::AVIS_BORNES,
        ) {
            choix = Some(Box::new(move |t| t.inserer_ligne(l + 1)));
        }
        if entree(
            ui,
            "Insérer une colonne à gauche",
            colonnes_ok,
            tableau::AVIS_BORNES,
        ) {
            choix = Some(Box::new(move |t| t.inserer_colonne(c)));
        }
        if entree(
            ui,
            "Insérer une colonne à droite",
            colonnes_ok,
            tableau::AVIS_BORNES,
        ) {
            choix = Some(Box::new(move |t| t.inserer_colonne(c + 1)));
        }
        ui.separator();
        if entree(
            ui,
            "Supprimer la ligne",
            nb_l > 1,
            "Un tableau garde au moins une ligne",
        ) {
            choix = Some(Box::new(move |t| t.supprimer_ligne(l)));
        }
        if entree(
            ui,
            "Supprimer la colonne",
            nb_c > 1,
            "Un tableau garde au moins une colonne",
        ) {
            choix = Some(Box::new(move |t| t.supprimer_colonne(c)));
        }
        ui.separator();
        if entree(ui, "Trier la colonne de A à Z", true, "") {
            choix = Some(Box::new(move |t| t.trier_par_colonne(c, true)));
        }
        if entree(ui, "Trier la colonne de Z à A", true, "") {
            choix = Some(Box::new(move |t| t.trier_par_colonne(c, false)));
        }
        ui.separator();
        if ui.checkbox(&mut entete, "Ligne d’en-tête").changed() {
            choix = Some(Box::new(move |t| t.header_row = entete));
        }
        if let Some(f) = choix {
            self.appliquer_au_tableau(ui, n, f);
            ui.close();
        }
    }

    /// Une opération du menu sur le tableau de la ligne `n` : une étape d'annulation ; la
    /// saisie en cours sur ce tableau se ferme (ses cellules ont pu bouger).
    fn appliquer_au_tableau(
        &mut self,
        ui: &Ui,
        n: usize,
        f: impl FnOnce(&mut note36_core::modele::TableData),
    ) {
        if self.cellule.as_ref().is_some_and(|c| c.ligne == n) {
            self.cellule = None;
        }
        if self.edition.modifier_tableau(n, f) {
            self.edition.enregistrer(Self::millisecondes(ui), false);
            self.derniere_action = ui.input(|i| i.time);
        }
    }

    /// Message des bornes d'un tableau, quelques secondes en bas de la zone.
    fn peindre_avis(&mut self, ui: &Ui, peintre: &egui::Painter, visible: Rect, theme: &Theme) {
        let Some((depuis, raison)) = self.avis else {
            return;
        };
        let maintenant = ui.input(|i| i.time);
        if maintenant - depuis > DUREE_AVIS {
            self.avis = None;
            return;
        }
        let galley =
            ui.fonts(|f| f.layout_no_wrap(raison.to_owned(), FontId::proportional(12.0), theme.texte));
        let coin = visible.right_bottom() - galley.size() - vec2(12.0, 10.0);
        let fond = Rect::from_min_size(coin, galley.size()).expand2(vec2(8.0, 4.0));
        peintre.rect_filled(fond, 4.0, theme.fond_panneau);
        peintre.rect_stroke(
            fond,
            4.0,
            Stroke::new(1.0_f32, theme.bordure),
            egui::StrokeKind::Inside,
        );
        peintre.galley(coin, galley, theme.texte);
        ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(
            DUREE_AVIS - (maintenant - depuis),
        ));
    }

    /// Image d'une ligne atomique, par `Images::afficher` (FR-037), posée selon son alignement
    /// sur ses rangées ; sélectionnée, elle est recouverte de la couleur de sélection.
    #[allow(clippy::too_many_arguments)]
    fn peindre_image(
        &mut self,
        ui: &mut Ui,
        note: &mut Note<'_>,
        reference: &ImageRef,
        taille: Vec2,
        debut_ligne: Pos2,
        plan: &Plan,
        n: usize,
        cadre: &Cadre,
        zone: &Zone,
        selection: &Option<(Position, Position)>,
        theme: &Theme,
    ) {
        let largeur = cadre.largeur_texte.unwrap_or(taille.x).max(taille.x);
        let decalage = match self
            .edition
            .doc
            .ligne(n)
            .and_then(|v| v.bloc.alignement.clone())
            .as_deref()
        {
            Some("CENTRE") => (largeur - taille.x) / 2.0,
            Some("DROITE") => largeur - taille.x,
            _ => 0.0,
        };
        let legende = self.hauteur_legende(n);
        let hauteur = plan.bas(n) - plan.haut(n);
        let coin = if self.page.is_some() {
            debut_ligne + vec2(decalage.max(0.0), 0.0)
        } else {
            debut_ligne + vec2(decalage.max(0.0), ((hauteur - taille.y) / 2.0).max(0.0))
        };
        // Posée sur un pixel d'écran entier : à sa taille d'origine, l'image est nette, pixel pour
        // pixel (FR-138).
        let coin = egui::emath::GuiRounding::round_to_pixels(coin, ui.ctx().pixels_per_point());
        let rect = Rect::from_min_size(coin, taille);
        // Les clics et glissers sont pris par les gestes de l'image, posés par-dessus (FR-126).
        ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| {
            note.images
                .afficher(ui, reference, zone, note.proprietaire, theme)
        });
        self.gestes_sur_l_image(ui, n, rect, zone.largeur, theme);
        if legende > 0.0
            && let Some(v) = self.edition.doc.ligne(n)
        {
            // Légende sous l'image, centrée sur elle (vue complète).
            let texte_x = (
                debut_ligne.x,
                debut_ligne.x + cadre.largeur_texte.unwrap_or(largeur),
            );
            vue_page::peindre_legende(ui, v.bloc.text.trim(), rect, texte_x, self.zoom, theme);
        }
        if let Some((a, b)) = selection
            && a.ligne <= n
            && n < b.ligne
            && !self.image_choisie(n)
        {
            ui.painter()
                .rect_filled(rect, 0.0, theme.selection.gamma_multiply(0.5));
        }
    }

    /// Marge des numéros : fixée à gauche de la vue, peinte par-dessus le texte qui défile
    /// dessous ; un numéro par ligne **logique**, sur sa première rangée.
    #[allow(clippy::too_many_arguments)]
    fn peindre_marge(
        &self,
        peintre: &egui::Painter,
        plan: &Plan,
        premiere: usize,
        derniere: usize,
        galleys: &HashMap<usize, Arc<Affichee>>,
        origine: Pos2,
        visible: Rect,
        theme: &Theme,
        cadre: &Cadre,
    ) {
        let marge = Rect::from_min_max(visible.min, pos2(visible.min.x + cadre.marge, visible.max.y));
        peintre.rect_filled(marge, 0.0, theme.marge_fond);
        let courante = self.edition.curseur.ligne;
        let ligne = Rect::from_min_max(
            pos2(marge.min.x, origine.y + plan.haut(courante)),
            pos2(marge.max.x, origine.y + plan.bas(courante)),
        );
        peintre.rect_filled(ligne, 0.0, theme.ligne_courante);
        peintre.vline(
            marge.max.x - MARGE_BORDURE / 2.0,
            marge.y_range(),
            Stroke::new(MARGE_BORDURE, theme.bordure),
        );
        for n in premiere..=derniere {
            let couleur = if n == courante {
                theme.marge_texte_courant
            } else {
                theme.marge_texte
            };
            // Sur la ligne de base du texte de sa ligne (FR-140).
            let numero = peintre.layout_no_wrap((n + 1).to_string(), cadre.police_numeros.clone(), couleur);
            let base = self.ligne_de_base(peintre, n, galleys.get(&n).map(|a| &**a));
            let base_numero = centrage::ligne_de_base(&numero).unwrap_or(numero.size().y / 2.0);
            peintre.galley(
                pos2(
                    marge.max.x - MARGE_NUMEROS_BORD - numero.size().x,
                    origine.y + plan.haut(n) + base - base_numero,
                ),
                numero,
                couleur,
            );
        }
    }

    /// Le curseur clignote comme celui d'egui, mais reste allumé pendant la frappe.
    fn curseur_visible(&self, ui: &Ui) -> bool {
        let style = ui.visuals().text_cursor.clone();
        if !style.blink {
            return true;
        }
        let periode = (style.on_duration + style.off_duration) as f64;
        let ecoule = ui.input(|i| i.time) - self.derniere_action;
        let phase = ecoule % periode;
        let allume = phase < style.on_duration as f64;
        let prochain = if allume {
            style.on_duration as f64 - phase
        } else {
            periode - phase
        };
        ui.ctx().request_repaint_after_secs(prochain as f32);
        allume
    }

    /// Clic (Maj : étend la sélection), glisser, double-clic (mot), triple-clic et clic dans la
    /// marge (ligne entière).
    #[allow(clippy::too_many_arguments)]
    fn souris(
        &mut self,
        ui: &Ui,
        reponse: &egui::Response,
        plan: &Plan,
        galleys: &HashMap<usize, Arc<Affichee>>,
        theme: &Theme,
        origine: Pos2,
        visible: Rect,
        cadre: &Cadre,
    ) {
        let dans_marge = |p: Pos2| cadre.numeros && p.x < visible.min.x + cadre.marge;
        let x_texte = cadre.marge + INTERIEUR_GAUCHE;
        let ctrl = ui.input(|i| i.modifiers.command && !i.modifiers.alt);
        let mut survole = None;
        if let Some(p) = reponse.hover_pos() {
            let lien = (!dans_marge(p))
                .then(|| self.lien_sous_le_point(ui, plan, galleys, theme, p - origine, x_texte))
                .flatten();
            // Souligné au survol seulement (FR-144).
            survole = lien.as_ref().map(|(n, l)| (*n, l.colonnes.clone()));
            let icone = match (dans_marge(p), &lien) {
                (true, _) => CursorIcon::Default,
                (false, Some(_)) if ctrl => CursorIcon::PointingHand,
                _ => CursorIcon::Text,
            };
            ui.ctx().set_cursor_icon(icone);
            if lien.is_some() {
                reponse.clone().on_hover_ui_at_pointer(|ui| {
                    ui.label("Ctrl+clic pour ouvrir");
                });
            }
        }
        liens::poser_survol(ui.ctx(), cadre.id, survole);
        let Some(pointeur) = reponse.interact_pointer_pos() else {
            return;
        };
        let point = pointeur - origine;
        let (appui, shift) = ui.input(|i| (i.pointer.any_pressed(), i.modifiers.shift));
        // Appui sur la zone pendant cette image, clic bref compris (FR-121).
        let appui = appui && appui_sur(reponse);
        // Clic droit (FR-137) : une sélection reste telle quelle pour le menu ; sans sélection, le
        // curseur va au point cliqué. Jamais de sélection au glisser du bouton droit.
        let droit = reponse.clicked_by(egui::PointerButton::Secondary)
            || ui.input(|i| {
                !i.pointer.primary_down()
                    && (i.pointer.button_pressed(egui::PointerButton::Secondary)
                        || i.pointer.button_down(egui::PointerButton::Secondary))
            });
        if droit {
            if appui {
                if self.edition.selection().is_none() && !dans_marge(pointeur) {
                    let position = self.position_au_point(ui, plan, galleys, theme, point, x_texte);
                    self.edition.aller(position, false);
                }
                ui.memory_mut(|m| m.request_focus(cadre.id));
                self.x_voulu = None;
            }
            return;
        }
        // Ctrl+clic sur un lien : ouvert par le navigateur (ou la messagerie) du système ;
        // l'application elle-même ne se connecte à rien. Le relâchement (et un éventuel
        // double-clic) ne touche pas non plus au curseur.
        if ctrl
            && !dans_marge(pointeur)
            && let Some(adresse) = self.lien_au_point(ui, plan, galleys, theme, point, x_texte)
        {
            if appui {
                ui.ctx().open_url(egui::OpenUrl::new_tab(adresse));
            }
            return;
        }
        if dans_marge(pointeur) {
            let ligne = plan.ligne_a(point.y);
            if appui {
                self.edition.selectionner_ligne(ligne, shift);
            } else if reponse.dragged() {
                self.edition.selectionner_ligne(ligne, true);
            }
        } else {
            let position = self.position_au_point(ui, plan, galleys, theme, point, x_texte);
            if appui {
                self.edition.aller(position, shift);
            } else if reponse.dragged() {
                self.edition.aller(position, true);
            }
            if reponse.triple_clicked() {
                self.edition.selectionner_ligne(position.ligne, false);
            } else if reponse.double_clicked() {
                self.edition.selectionner_mot(position);
            }
        }
        if appui {
            ui.memory_mut(|m| m.request_focus(cadre.id));
            self.x_voulu = None;
            self.derniere_action = ui.input(|i| i.time);
        }
    }

    /// Position du texte sous un point (coordonnées du contenu).
    fn position_au_point(
        &self,
        ui: &Ui,
        plan: &Plan,
        galleys: &HashMap<usize, Arc<Affichee>>,
        theme: &Theme,
        point: Vec2,
        x_texte: f32,
    ) -> Position {
        let ligne = plan.ligne_a(point.y);
        if self.edition.est_atomique(ligne) {
            return Position::new(ligne, 0);
        }
        let affichee = match galleys.get(&ligne) {
            Some(g) => g.clone(),
            None => self.mettre_en_page(ui, ligne, theme, plan.largeur_texte),
        };
        let local = vec2(point.x - x_texte - affichee.retrait, point.y - plan.haut(ligne));
        Position::new(ligne, affichee.galley.cursor_from_pos(local).index)
    }

    /// Adresse du lien sous un point (coordonnées du contenu), s'il y en a un.
    fn lien_au_point(
        &self,
        ui: &Ui,
        plan: &Plan,
        galleys: &HashMap<usize, Arc<Affichee>>,
        theme: &Theme,
        point: Vec2,
        x_texte: f32,
    ) -> Option<String> {
        self.lien_sous_le_point(ui, plan, galleys, theme, point, x_texte)
            .map(|(_, l)| l.adresse())
    }

    /// Lien sous un point (coordonnées du contenu) et sa ligne, s'il y en a un.
    fn lien_sous_le_point(
        &self,
        ui: &Ui,
        plan: &Plan,
        galleys: &HashMap<usize, Arc<Affichee>>,
        theme: &Theme,
        point: Vec2,
        x_texte: f32,
    ) -> Option<(usize, liens::Lien)> {
        let ligne = plan.ligne_a(point.y);
        let affichee = match galleys.get(&ligne) {
            Some(g) => g.clone(),
            None => self.mettre_en_page(ui, ligne, theme, plan.largeur_texte),
        };
        if affichee.liens.is_empty() {
            return None;
        }
        let local = vec2(point.x - x_texte - affichee.retrait, point.y - plan.haut(ligne));
        let galley = &affichee.galley;
        // Caractère sous le pointeur (et non le bord le plus proche).
        let bord = galley.cursor_from_pos(local).index;
        let gauche = galley.pos_from_cursor(curseur_galley(bord)).min.x;
        let caractere = if local.x < gauche {
            bord.checked_sub(1)?
        } else {
            bord
        };
        let case = galley.pos_from_cursor(curseur_galley(caractere));
        let dedans =
            case.min.x <= local.x && local.x < case.min.x + self.avance && case.y_range().contains(local.y);
        dedans
            .then(|| affichee.liens.iter().find(|l| l.colonnes.contains(&caractere)))
            .flatten()
            .map(|l| (ligne, l.clone()))
    }

    /// Une rangée plus haut (`haut`) ou plus bas, en suivant les rangées affichées.
    fn rangee_voisine(&mut self, ui: &Ui, theme: &Theme, largeur: Option<f32>, haut: bool) -> Position {
        let p = self.edition.curseur;
        let atomique = self.edition.est_atomique(p.ligne);
        let ici = self.mettre_en_page(ui, p.ligne, theme, largeur);
        let galley = &ici.galley;
        let cc = curseur_galley(if atomique { 0 } else { p.colonne });
        let x = *self
            .x_voulu
            .get_or_insert_with(|| galley.pos_from_cursor(cc).min.x + ici.retrait);
        let (nouveau, reste) = if haut {
            galley.cursor_up_one_row(&cc, Some(x - ici.retrait))
        } else {
            galley.cursor_down_one_row(&cc, Some(x - ici.retrait))
        };
        if reste.is_some() && !atomique {
            return Position::new(p.ligne, nouveau.index);
        }
        // Changement de ligne logique.
        let cible = if haut {
            match p.ligne.checked_sub(1) {
                Some(l) => l,
                None => return Position::new(0, 0),
            }
        } else if p.ligne + 1 < self.edition.nb_lignes() {
            p.ligne + 1
        } else {
            return Position::new(p.ligne, self.edition.longueur(p.ligne));
        };
        if self.edition.est_atomique(cible) {
            return Position::new(cible, 0);
        }
        let voisin = self.mettre_en_page(ui, cible, theme, largeur);
        let rangee = if haut {
            voisin.galley.rows.last()
        } else {
            voisin.galley.rows.first()
        };
        let y = rangee.map_or(0.0, |r| r.rect().center().y);
        Position::new(
            cible,
            voisin.galley.cursor_from_pos(vec2(x - voisin.retrait, y)).index,
        )
    }

    /// Ctrl+C : le texte (tableaux en TSV) ; une image sélectionnée seule est copiée comme
    /// image quand le dossier des données est connu et qu'elle se lit.
    /// En vue complète, le texte brut part avec sa version HTML (CF_HTML, FR-059) : Word ou un
    /// courriel collent alors la mise en forme.
    fn copier(&mut self, ctx: &Context, dossier: Option<&Path>, theme: &Theme) {
        let copie = self.edition.copie();
        // Image seule sélectionnée, en vue complète : même chemin que « Copier l'image » (lecture,
        // déchiffrement et décodage sur un fil à part, FR-117 ; FR-093), jamais sur le fil
        // d'interface. Note rapide dont l'onglet traite les gestes d'images (FR-136) : de même ;
        // sinon décodage sur place, borné à `COTE_COPIE`.
        if let (Some(image), Some(dossier)) = (copie.image_seule(), dossier) {
            if self.page.is_some() || self.gestes_d_images_branches() {
                self.action_image = Some(image_vue::ActionImage::Copier(image.clone()));
                return;
            }
            if let Ok(pixels) = lire_et_decoder(dossier, image, COTE_COPIE) {
                ctx.copy_image(pixels);
                return;
            }
        }
        if copie.texte.is_empty() {
            return;
        }
        let html = self
            .html_de_la_selection(theme)
            .filter(|h| html::ecrire_presse_papiers(h, &copie.texte));
        let Some(html) = html else {
            ctx.copy_text(copie.texte);
            return;
        };
        // Ni ce texte ni ce HTML ne redonnent un tableau à l'identique : il est aussi gardé ici.
        if let Some(t) = self.tableau_recollable() {
            tableau_page::garder_tableau(html, &copie.texte, t.clone());
        }
    }

    /// Le tableau que prend la sélection s'il l'est seul et se recolle tel quel dans une page : sans
    /// images dans ses cellules (deux tableaux citeraient le même fichier).
    fn tableau_recollable(&self) -> Option<&note36_core::modele::TableData> {
        self.page.as_ref()?;
        self.edition.tableau_seul().filter(|t| t.cell_images.is_empty())
    }

    /// La sélection, qui prend un tableau ou une image, se recolle-t-elle telle quelle ? Une image
    /// seule, ou (vue complète) un tableau seul ; mêlés à du texte, il ne resterait que leur texte.
    fn selection_recollable(&self) -> bool {
        self.edition.copie().image_seule().is_some() || self.tableau_recollable().is_some()
    }

    /// HTML de la sélection, en vue complète seulement.
    fn html_de_la_selection(&self, theme: &Theme) -> Option<String> {
        let (a, b) = self.edition.selection()?;
        self.page.as_ref()?;
        Some(html::exporter(&self.edition.doc, a, b, theme))
    }

    /// Traite un événement ; vrai s'il a changé le texte ou le curseur.
    fn traiter(
        &mut self,
        ui: &Ui,
        evenement: &Event,
        theme: &Theme,
        largeur: Option<f32>,
        page: usize,
        note: Option<&Note<'_>>,
    ) -> bool {
        // Curseur à droite d'un tableau (FR-148).
        if let Some(modifie) = self.touche_apres_tableau(ui, evenement) {
            return modifie;
        }
        // Image de cellule choisie ou glisser de sa poignée (FR-141).
        if let Some(modifie) = self.touche_image_cellule(ui, evenement, note) {
            return modifie;
        }
        // Image choisie ou glisser d'image en cours (vue complète, FR-126 ; notes rapides, FR-145).
        if let Some(modifie) = self.touche_image(ui, evenement) {
            return modifie;
        }
        // Cellules choisies (vue complète, FR-061) : flèches, copier / coller, Suppr, frappe.
        if self.page.is_some()
            && let Some(modifie) = self.traiter_cellules(ui, evenement, theme)
        {
            return modifie;
        }
        // Cellule ouverte dont le champ n'a pas encore le clavier.
        if let Some(modifie) = self.taper_avant_le_champ(ui, evenement) {
            return modifie;
        }
        // Ctrl+Maj+X (Barré) arrive aussi en `Cut` : il n'efface rien.
        let couper =
            matches!(evenement, Event::Cut) && !ui.input(|i| i.modifiers.command && i.modifiers.shift);
        // Couper n'emporte un tableau ou une image que s'il se recolle tel quel : une image seule
        // et, en vue complète, un tableau seul. Sinon rien n'est retiré, et un avis le dit.
        if couper && self.edition.selection_atomique() && !self.selection_recollable() {
            let raison = if self.page.is_some() {
                self.copier(ui.ctx(), note.map(|n| n.dossier), theme);
                COPIE_SANS_COUPER
            } else {
                COUPER_REFUSE
            };
            self.avis = Some((ui.input(|i| i.time), raison));
            return false;
        }
        // Effacer une sélection qui prend des tableaux ou des images les retire avec le texte, en
        // une étape (Ctrl+Z rend tout), sans confirmation, dans les deux modes (FR-147).
        if efface_la_selection(evenement, self.preedition.is_empty())
            && (couper || !matches!(evenement, Event::Cut))
            && self.edition.selection_atomique()
        {
            self.edition.enregistrer(Self::millisecondes(ui), false);
            if matches!(evenement, Event::Paste(_)) {
                // Le collage continue plus bas, sur le texte resté sélectionné : il garde sa mise
                // en forme ou sa grille.
                self.edition.retirer_atomiques_de_selection();
            } else {
                self.effacer_avec_atomiques(ui.ctx(), evenement, note.map(|n| n.dossier), theme);
                self.edition.enregistrer(Self::millisecondes(ui), false);
                return true;
            }
        }
        match evenement {
            // Lettres, accents, AltGr et touches mortes arrivent ici déjà composés.
            Event::Text(texte) if !texte.chars().any(char::is_control) => {
                self.edition.inserer(texte);
            }
            Event::Paste(texte) => {
                // Vue complète : le HTML de Word ou d'une page web garde sa mise en forme
                // (FR-059), sauf Ctrl+Maj+V / « Coller sans mise en forme ».
                // Dans un bloc de code, tout collage est du texte brut (FR-139).
                let brut = std::mem::take(&mut self.coller_brut)
                    || ui.input(|i| i.modifiers.shift)
                    || self.edition.dans_le_code();
                // Une grille (texte tabulé) collée hors d'un tableau devient un tableau (FR-062).
                if !brut && self.coller_un_tableau(texte) {
                    self.x_voulu = None;
                    return true;
                }
                match (self.page.is_some() && !brut)
                    .then(|| html::collage_systeme(texte))
                    .flatten()
                {
                    Some(collage) => self.edition.inserer_mis_en_forme(&collage),
                    None => self.edition.inserer(texte),
                }
            }
            // Ctrl+Maj+C (Bloc de code, FR-139) arrive en `Copy` : egui-winit prend tout Ctrl+C
            // pour copier.
            Event::Copy if ui.input(|i| i.modifiers.command && i.modifiers.shift) => {
                self.agir(
                    ui.ctx(),
                    barre::Action::Style(menu_styles::Style::BlocDeCode),
                    ui.input(|i| i.time),
                );
            }
            Event::Copy => {
                self.copier(ui.ctx(), note.map(|n| n.dossier), theme);
                return false;
            }
            // Ctrl+Maj+X (Barré) arrive aussi en `Cut` : egui-winit prend tout Ctrl+X pour couper.
            Event::Cut if ui.input(|i| i.modifiers.command && i.modifiers.shift) => {
                self.agir(
                    ui.ctx(),
                    barre::Action::Basculer(Attribut::Barre),
                    ui.input(|i| i.time),
                );
            }
            Event::Cut => {
                let html = self.html_de_la_selection(theme);
                match self.edition.couper() {
                    Some(texte) if !texte.is_empty() => {
                        if !html.is_some_and(|h| html::ecrire_presse_papiers(&h, &texte)) {
                            ui.ctx().copy_text(texte);
                        }
                    }
                    Some(_) => {}
                    None => return false,
                }
            }
            Event::Ime(ImeEvent::Preedit(texte)) => {
                self.preedition = texte.clone();
                return false;
            }
            Event::Ime(ImeEvent::Commit(texte)) => {
                self.preedition.clear();
                self.edition.inserer(texte);
            }
            Event::Ime(ImeEvent::Disabled) => {
                self.preedition.clear();
                return false;
            }
            Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } => {
                // Pendant une composition IME, les touches appartiennent à l'IME.
                if !self.preedition.is_empty() {
                    return false;
                }
                return self.touche(ui, *key, *modifiers, theme, largeur, page);
            }
            _ => return false,
        }
        self.x_voulu = None;
        true
    }

    /// Touches d'édition et de déplacement ; vrai si la touche a été prise.
    fn touche(
        &mut self,
        ui: &Ui,
        touche: Key,
        m: Modifiers,
        theme: &Theme,
        largeur: Option<f32>,
        page: usize,
    ) -> bool {
        // Ctrl seul (AltGr arrive en Ctrl+Alt et produit du texte).
        let ctrl = m.command && !m.alt;
        let vertical = matches!(
            touche,
            Key::ArrowUp | Key::ArrowDown | Key::PageUp | Key::PageDown
        );
        if !vertical {
            self.x_voulu = None;
        }
        let e = &mut self.edition;
        match touche {
            Key::Enter => e.entree(),
            Key::Backspace => e.retour_arriere(),
            Key::Delete => e.supprimer_apres(),
            // Dans un bloc de code, Tab met quatre espaces (FR-139).
            Key::Tab if !m.ctrl && e.dans_le_code() => e.inserer("    "),
            Key::Tab if !m.ctrl => e.inserer("\t"),
            Key::ArrowLeft => e.gauche(m.shift, ctrl),
            Key::ArrowRight => e.droite(m.shift, ctrl),
            Key::Home => e.debut(m.shift, ctrl),
            Key::End => e.fin(m.shift, ctrl),
            Key::A if ctrl => e.tout_selectionner(),
            Key::D if ctrl && !m.shift => e.dupliquer_ligne(),
            Key::L if ctrl && m.shift => e.supprimer_ligne(),
            Key::ArrowUp if m.alt && !m.command && !m.shift => e.deplacer_ligne(true),
            Key::ArrowDown if m.alt && !m.command && !m.shift => e.deplacer_ligne(false),
            Key::Z if ctrl && !m.shift => {
                e.annuler();
            }
            Key::Y if ctrl && !m.shift => {
                e.retablir();
            }
            Key::Z if ctrl && m.shift => {
                e.retablir();
            }
            Key::B if ctrl && !m.shift => self.agir(
                ui.ctx(),
                barre::Action::Basculer(Attribut::Gras),
                ui.input(|i| i.time),
            ),
            Key::I if ctrl && !m.shift => self.agir(
                ui.ctx(),
                barre::Action::Basculer(Attribut::Italique),
                ui.input(|i| i.time),
            ),
            Key::X if ctrl && m.shift => self.agir(
                ui.ctx(),
                barre::Action::Basculer(Attribut::Barre),
                ui.input(|i| i.time),
            ),
            Key::K if ctrl && !m.shift => self.agir(ui.ctx(), barre::Action::Lien, ui.input(|i| i.time)),
            // Souligné (Ctrl+U, aussi en note rapide depuis FR-143) ; vue complète (FR-059,
            // FR-060) : Indice (Ctrl+= ; l'exposant, Ctrl+Maj+=, est pris avant le zoom),
            // alignements de Word.
            Key::U if ctrl && !m.shift => self.agir(
                ui.ctx(),
                barre::Action::Basculer(Attribut::Souligne),
                ui.input(|i| i.time),
            ),
            Key::Equals if ctrl && !m.shift && self.page.is_some() => self.agir(
                ui.ctx(),
                barre::Action::Basculer(Attribut::Indice),
                ui.input(|i| i.time),
            ),
            Key::L | Key::E | Key::R | Key::J if ctrl && !m.shift && self.page.is_some() => {
                let alignement = match touche {
                    Key::E => Some(note36_core::modele::Alignement::Centre),
                    Key::R => Some(note36_core::modele::Alignement::Droite),
                    Key::J => Some(note36_core::modele::Alignement::Justifie),
                    _ => None,
                };
                self.agir_ruban(
                    ui.ctx(),
                    ruban::ActionRuban::Aligner(alignement),
                    ui.input(|i| i.time),
                );
            }
            Key::F if ctrl && !m.shift => {
                self.agir(ui.ctx(), barre::Action::Rechercher, ui.input(|i| i.time))
            }
            // Menu « Styles » (FR-139).
            _ if menu_styles::raccourci(touche, m).is_some() => {
                if let Some(style) = menu_styles::raccourci(touche, m) {
                    self.agir(ui.ctx(), barre::Action::Style(style), ui.input(|i| i.time));
                }
            }
            Key::H if ctrl && !m.shift => self.agir(ui.ctx(), barre::Action::Remplacer, ui.input(|i| i.time)),
            Key::G if ctrl && !m.shift => {
                self.agir(ui.ctx(), barre::Action::AtteindreLigne, ui.input(|i| i.time))
            }
            Key::F5 if !m.command && !m.shift && !m.alt => {
                self.agir(ui.ctx(), barre::Action::InsererDateHeure, ui.input(|i| i.time))
            }
            Key::ArrowUp | Key::ArrowDown | Key::PageUp | Key::PageDown => {
                let haut = matches!(touche, Key::ArrowUp | Key::PageUp);
                let fois = if matches!(touche, Key::PageUp | Key::PageDown) {
                    page
                } else {
                    1
                };
                for _ in 0..fois {
                    let cible = self.rangee_voisine(ui, theme, largeur, haut);
                    self.edition.aller(cible, m.shift);
                }
            }
            _ => return false,
        }
        true
    }
}

/// Le geste effacerait-il la sélection ? (frappe, collage, couper, Entrée, Tab, effacements ;
/// `sans_composition` : aucune saisie IME en cours)
fn efface_la_selection(evenement: &Event, sans_composition: bool) -> bool {
    match evenement {
        Event::Text(texte) => !texte.chars().any(char::is_control),
        Event::Paste(_) | Event::Cut | Event::Ime(ImeEvent::Commit(_)) => true,
        Event::Key {
            key: Key::Backspace | Key::Delete | Key::Enter,
            pressed: true,
            ..
        } => sans_composition,
        Event::Key {
            key: Key::Tab,
            pressed: true,
            modifiers,
            ..
        } => sans_composition && !modifiers.ctrl,
        _ => false,
    }
}

/// Les frappes (texte, saisie composée, Entrée, Tab, effacements) se regroupent dans
/// l'historique ; tout autre événement y fait une étape à lui seul (FR-041).
fn est_une_frappe(evenement: &Event) -> bool {
    match evenement {
        Event::Text(_) | Event::Ime(ImeEvent::Commit(_)) => true,
        Event::Key {
            key: Key::Backspace | Key::Delete | Key::Enter | Key::Tab,
            modifiers,
            ..
        } => !modifiers.command,
        _ => false,
    }
}

/// Fond de la sélection sur une ligne, de `debut` à `fin` (caractères) ; `jusqu_au_bout` : la
/// sélection continue sur la ligne suivante (le retour à la ligne est sélectionné).
fn peindre_selection(
    peintre: &egui::Painter,
    galley: &Galley,
    coin: Pos2,
    debut: usize,
    fin: usize,
    jusqu_au_bout: bool,
    theme: &Theme,
) {
    peindre_plage(peintre, galley, coin, debut, fin, jusqu_au_bout, theme.selection);
}

/// Fond de couleur `couleur` sous les caractères `debut..fin` d'une ligne (sélection,
/// occurrences de la recherche).
fn peindre_plage(
    peintre: &egui::Painter,
    galley: &Galley,
    coin: Pos2,
    debut: usize,
    fin: usize,
    jusqu_au_bout: bool,
    couleur: egui::Color32,
) {
    let a = galley.pos_from_cursor(curseur_galley(debut));
    let b = galley.pos_from_cursor(curseur_galley(fin));
    // Largeur d'un retour à la ligne sélectionné (Notepad++ en montre un petit bout).
    let fin_de_ligne = if jusqu_au_bout { 6.0 } else { 0.0 };
    for rangee in &galley.rows {
        let r = rangee.rect();
        if r.max.y <= a.min.y + 0.5 || r.min.y >= b.max.y - 0.5 {
            continue;
        }
        let gauche = if (r.min.y - a.min.y).abs() < 0.5 {
            a.min.x
        } else {
            r.min.x
        };
        let droite = if (r.min.y - b.min.y).abs() < 0.5 {
            b.min.x + fin_de_ligne
        } else {
            r.max.x
        };
        let zone = Rect::from_min_max(pos2(gauche, r.min.y), pos2(droite.max(gauche), r.max.y));
        peintre.rect_filled(zone.translate(coin.to_vec2()), 0.0, couleur);
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_barre_rapide;
#[cfg(test)]
mod tests_caracteres;
#[cfg(test)]
mod tests_centrage;
#[cfg(test)]
mod tests_saisie;
#[cfg(test)]
mod tests_sans_perte;
#[cfg(test)]
mod tests_styles;
