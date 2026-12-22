//! Mise en forme de la barre unique du mode rapide (FR-034) : après les menus (`crate::menus`,
//! dessinés à sa gauche par `barre_outils_rapide`, FR-035), « Niveau de titre », Liste à puces,
//! puis comme le groupe Police du ruban de la vue complète (FR-143) Gras, Italique, Souligné,
//! Barré, Exposant, Indice, Couleur du texte, Surligneur et Effacer la mise en forme, puis Lien,
//! Tableau (grille du ruban, FR-142), le menu « Styles » (FR-139), et à droite l'état de la
//! synchronisation. Boutons, icônes, palette des 29 teintes et grille sont ceux du ruban
//! (`super::ruban`), à la hauteur de la barre.
//!
//! Fenêtre étroite (la fenêtre des notes rapides l'est souvent) : la pastille de synchronisation
//! perd d'abord son texte (infobulle), puis les éléments de la fin qui ne tiennent plus passent,
//! dans l'ordre, dans le menu « » » posé en fin de barre ([`Element`]) : mêmes actions, mêmes
//! palettes, même grille et même menu « Styles » (en sous-menus), rien n'est perdu.
//!
//! Exposant et indice n'ont pas de raccourci ici : en note rapide, Ctrl+= et Ctrl++ (Maj+= d'un
//! clavier français) zooment le texte (FR-035).
//!
//! La barre est dessinée **avant** la zone de rédaction (panneau du haut). Elle ne touche pas
//! au document : elle lit l'état publié par la zone affichée à l'image précédente
//! ([`EtatBarre`]) et dépose l'action cliquée dans le contexte egui ; la zone la prend et
//! l'applique dans la même image ([`prendre_action`]). Sans zone affichée (note verrouillée,
//! aucun onglet), rien n'est publié : les boutons sont grisés.

use egui::{
    Align, Context, CornerRadius, FontId, Id, Layout, Pos2, Rect, Sense, Stroke, Ui, UiBuilder, pos2, vec2,
};
use note36_core::styles::Attribut;

use super::menu_styles::{self, EtatStyles, Style};
use super::ruban::{self, Icone};
use crate::theme::Theme;

/// Taille d'un bouton (celle de l'engrenage).
const BOUTON: egui::Vec2 = vec2(24.0, 22.0);
/// Place laissée à droite pour le bouton Paramètres de `barre_outils_rapide`.
const PLACE_PARAMETRES: f32 = 36.0;
/// Texte de l'état de synchronisation tant que la synchro n'existe pas (M4).
pub const SANS_SYNCHRO: &str = "Pas de synchronisation";

/// Infobulles (avec le raccourci).
pub const AIDE_GRAS: &str = "Gras (Ctrl+B)";
pub const AIDE_ITALIQUE: &str = "Italique (Ctrl+I)";
pub const AIDE_BARRE: &str = "Barré (Ctrl+Maj+X)";
pub const AIDE_LIEN: &str = "Lien (Ctrl+K)";
pub const AIDE_PUCES: &str = "Liste à puces";
pub const AIDE_TITRE: &str = "Niveau de titre";
pub const AIDE_TABLEAU: &str = "Tableau";
/// Exposant et indice en note rapide : sans raccourci (Ctrl+= zoome ici).
pub const AIDE_EXPOSANT_RAPIDE: &str = "Exposant";
pub const AIDE_INDICE_RAPIDE: &str = "Indice";
/// Infobulle d'un élément pas encore livré (menus de `crate::menus`, FR-035).
pub const BIENTOT: &str = "Bientôt disponible";

const ID_ETAT: &str = "36note-barre-etat";
const ID_ACTION: &str = "36note-barre-action";

/// Ce que la zone de rédaction affichée dit d'elle à la barre.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EtatBarre {
    /// Mise en forme possible (ni sur une ligne atomique, ni sur le seul titre d'une note
    /// rapide, D-001).
    pub possible: bool,
    pub gras: bool,
    pub italique: bool,
    pub souligne: bool,
    pub barre: bool,
    pub exposant: bool,
    pub indice: bool,
    /// Couleur et surligneur de la portion au curseur (barre de couleur des boutons, FR-143).
    pub couleur: Option<i32>,
    pub surligneur: Option<i32>,
    /// Une mise en forme est à effacer (A₀, FR-143).
    pub effacer: bool,
    pub liste: bool,
    pub titre: Option<u8>,
    /// Insertion d'un tableau possible (FR-036).
    pub tableau: bool,
    /// Lien possible : aussi sur le titre d'une note rapide, où `possible` est faux (FR-034).
    pub lien: bool,
    /// Retour à la ligne automatique actif (case cochée du menu Affichage, FR-108).
    pub retour_ligne: bool,
    /// Annuler / Rétablir possibles (FR-041), pour le menu Modifier (FR-035).
    pub annuler: bool,
    pub retablir: bool,
    /// Entrées du menu « Styles » (FR-139).
    pub styles: EtatStyles,
    /// Image où l'état a été publié.
    pub(super) image: u64,
}

impl EtatBarre {
    pub fn nouveau(possible: bool) -> Self {
        Self {
            possible,
            ..Self::default()
        }
    }
}

/// Action demandée par un bouton de la barre.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Titre(Option<u8>),
    Puces,
    Basculer(Attribut),
    Lien,
    /// Tableau choisi dans la grille du ruban (FR-142, FR-060), à la ligne du curseur.
    TableauDe {
        lignes: usize,
        colonnes: usize,
        entete: bool,
    },
    /// Couleur du texte ; `None` : « Automatique » (FR-143).
    Couleur(Option<i32>),
    /// Surligneur ; `None` : « Aucun ».
    Surligneur(Option<i32>),
    /// Retire toute la mise en forme de caractère de la sélection, ou de la portion sous le
    /// curseur (règle D-040 pour les champs inconnus).
    EffacerMiseEnForme,
    /// Un style du menu « Styles » (FR-139), posé ou retiré.
    Style(Style),
    /// Ctrl+Z / Ctrl+Y (FR-041), pour le menu Modifier (FR-035, branché par l'agent
    /// application).
    Annuler,
    Retablir,
    /// Édition (FR-035, D-030) : actions des menus Modifier et Affichage, branchées par
    /// l'agent application. Couper / Copier / Coller passent par
    /// `ViewportCommand::RequestCut / RequestCopy / RequestPaste` (presse-papiers du système).
    Couper,
    Copier,
    Coller,
    ToutSelectionner,
    /// Ctrl+D.
    DupliquerLigne,
    /// Ctrl+Maj+L (D-029).
    SupprimerLigne,
    /// Alt+↑ / Alt+↓.
    MonterLigne,
    DescendreLigne,
    /// Ctrl+F / Ctrl+H (FR-042) : barre « Rechercher / Remplacer » de la zone.
    Rechercher,
    Remplacer,
    /// Ctrl+Maj+V (FR-108) : en mode rapide, tout collage est déjà du texte brut.
    CollerSansMiseEnForme,
    /// Ctrl+G : petite fenêtre « Atteindre la ligne ».
    AtteindreLigne,
    /// F5 : date et heure (« 19/12/2026 14:05 », heure du poste).
    InsererDateHeure,
    /// Bascule du retour à la ligne automatique, commun aux onglets.
    RetourLigne,
    /// Ctrl++ / Ctrl+− / Ctrl+0 (50 à 300 %).
    ZoomAvant,
    ZoomArriere,
    Zoom100,
}

/// Demande une action à la zone de rédaction affichée (menus de l'application, FR-035) : elle
/// l'applique à sa prochaine image.
#[cfg_attr(not(test), allow(dead_code))]
pub fn demander_action(ctx: &Context, action: Action) {
    demander(ctx, action);
}

/// Publié par la zone affichée, à chaque image.
pub(super) fn publier(ctx: &Context, mut etat: EtatBarre) {
    etat.image = ctx.cumulative_frame_nr();
    ctx.data_mut(|d| d.insert_temp(Id::new(ID_ETAT), etat));
}

/// État publié à l'image précédente (ou à celle-ci) ; sinon aucun : tout est grisé.
pub fn etat(ctx: &Context) -> Option<EtatBarre> {
    let etat = ctx.data(|d| d.get_temp::<EtatBarre>(Id::new(ID_ETAT)))?;
    (etat.image + 1 >= ctx.cumulative_frame_nr()).then_some(etat)
}

pub(super) fn demander(ctx: &Context, action: Action) {
    ctx.data_mut(|d| d.insert_temp(Id::new(ID_ACTION), Some(action)));
}

/// L'action cliquée dans la barre, prise une seule fois.
pub(super) fn prendre_action(ctx: &Context) -> Option<Action> {
    ctx.data_mut(|d| d.remove_temp::<Option<Action>>(Id::new(ID_ACTION)))
        .flatten()
}

/// Libellé d'un niveau de titre.
pub fn libelle_titre(niveau: Option<u8>) -> &'static str {
    match niveau {
        Some(1) => "Titre 1",
        Some(2) => "Titre 2",
        Some(3) => "Titre 3",
        _ => "Texte",
    }
}

/// Un élément de mise en forme de la barre, dans l'ordre d'affichage. Fenêtre trop étroite : ceux
/// de la fin qui ne tiennent plus passent dans le menu « » » (débordement, en fin de barre), avec
/// les mêmes actions, palettes, grille et menu « Styles » (sous-menus) : rien ne se perd.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Element {
    Titre,
    Puces,
    Gras,
    Italique,
    Souligne,
    Barre,
    Exposant,
    Indice,
    Couleur,
    Surligneur,
    Effacer,
    Lien,
    Tableau,
    Styles,
}

impl Element {
    pub const TOUS: [Element; 14] = [
        Element::Titre,
        Element::Puces,
        Element::Gras,
        Element::Italique,
        Element::Souligne,
        Element::Barre,
        Element::Exposant,
        Element::Indice,
        Element::Couleur,
        Element::Surligneur,
        Element::Effacer,
        Element::Lien,
        Element::Tableau,
        Element::Styles,
    ];

    /// Premier élément d'un groupe : un séparateur le précède.
    fn groupe(self) -> bool {
        matches!(
            self,
            Element::Titre | Element::Gras | Element::Lien | Element::Styles
        )
    }

    /// Libellé dans le menu « » ».
    pub fn libelle(self) -> &'static str {
        match self {
            Element::Titre => AIDE_TITRE,
            Element::Puces => AIDE_PUCES,
            Element::Gras => "Gras",
            Element::Italique => "Italique",
            Element::Souligne => "Souligné",
            Element::Barre => "Barré",
            Element::Exposant => AIDE_EXPOSANT_RAPIDE,
            Element::Indice => AIDE_INDICE_RAPIDE,
            Element::Couleur => ruban::AIDE_COULEUR,
            Element::Surligneur => ruban::AIDE_SURLIGNEUR,
            Element::Effacer => ruban::LIBELLE_EFFACER,
            Element::Lien => "Lien",
            Element::Tableau => AIDE_TABLEAU,
            Element::Styles => menu_styles::LIBELLE,
        }
    }

    /// Raccourci montré dans le menu « » » (ceux de la barre, `menus::TABLE`).
    fn raccourci(self) -> &'static str {
        match self {
            Element::Gras => "Ctrl+B",
            Element::Italique => "Ctrl+I",
            Element::Souligne => "Ctrl+U",
            Element::Barre => "Ctrl+Maj+X",
            Element::Lien => "Ctrl+K",
            _ => "",
        }
    }

    fn aide(self) -> &'static str {
        match self {
            Element::Gras => AIDE_GRAS,
            Element::Italique => AIDE_ITALIQUE,
            Element::Souligne => ruban::AIDE_SOULIGNE,
            Element::Barre => AIDE_BARRE,
            Element::Lien => AIDE_LIEN,
            Element::Effacer => ruban::AIDE_EFFACER,
            autre => autre.libelle(),
        }
    }

    fn attribut(self) -> Option<Attribut> {
        match self {
            Element::Gras => Some(Attribut::Gras),
            Element::Italique => Some(Attribut::Italique),
            Element::Souligne => Some(Attribut::Souligne),
            Element::Barre => Some(Attribut::Barre),
            Element::Exposant => Some(Attribut::Exposant),
            Element::Indice => Some(Attribut::Indice),
            _ => None,
        }
    }

    fn icone(self, e: &EtatBarre, theme: &Theme) -> Option<Icone> {
        Some(match self {
            Element::Puces => Icone::Puces,
            Element::Gras => Icone::Gras,
            Element::Italique => Icone::Italique,
            Element::Souligne => Icone::Souligne,
            Element::Barre => Icone::Barre,
            Element::Exposant => Icone::Exposant,
            Element::Indice => Icone::Indice,
            Element::Couleur => Icone::Couleur(ruban::teinte(e.couleur, theme.texte)),
            Element::Surligneur => Icone::Surligneur(ruban::teinte(e.surligneur, theme.texte_attenue)),
            Element::Effacer => Icone::Effacer,
            Element::Lien => Icone::Lien,
            Element::Tableau => Icone::Tableau,
            Element::Titre | Element::Styles => return None,
        })
    }

    fn actif(self, e: &EtatBarre, possible: bool) -> bool {
        match self {
            Element::Lien => e.lien,
            Element::Tableau => possible && e.tableau,
            Element::Effacer => e.effacer,
            _ => possible,
        }
    }

    fn enfonce(self, e: &EtatBarre) -> bool {
        match self {
            Element::Puces => e.liste,
            Element::Gras => e.gras,
            Element::Italique => e.italique,
            Element::Souligne => e.souligne,
            Element::Barre => e.barre,
            Element::Exposant => e.exposant,
            Element::Indice => e.indice,
            _ => false,
        }
    }

    /// Action d'un simple clic (bouton ou entrée du menu « » »).
    fn action(self) -> Option<Action> {
        match self {
            Element::Puces => Some(Action::Puces),
            Element::Effacer => Some(Action::EffacerMiseEnForme),
            Element::Lien => Some(Action::Lien),
            autre => autre.attribut().map(Action::Basculer),
        }
    }

    /// Place prise dans la barre (séparateur et écarts compris), au gabarit de `ui`.
    fn largeur(self, ui: &Ui, e: &EtatBarre) -> f32 {
        let avant = if self.groupe() {
            LARGEUR_SEPARATEUR + ECART
        } else {
            0.0
        };
        let propre = match self {
            Element::Titre => ruban::largeur_liste(ui, libelle_titre(e.titre), LARGEUR_TITRE),
            Element::Styles => {
                ui.fonts(|f| {
                    f.layout_no_wrap(
                        menu_styles::LIBELLE.to_owned(),
                        FontId::proportional(13.0),
                        egui::Color32::TRANSPARENT,
                    )
                })
                .size()
                .x + 2.0 * ui.spacing().button_padding.x
            }
            _ => BOUTON.x,
        };
        avant + propre + ECART
    }
}

/// Infobulle du bouton « » ».
pub const AIDE_DEBORDEMENT: &str = "Autres mises en forme";
/// Écart entre deux éléments de la barre.
const ECART: f32 = 2.0;
const LARGEUR_SEPARATEUR: f32 = 9.0;
/// Largeur (au moins) de la liste « Niveau de titre ».
const LARGEUR_TITRE: f32 = 76.0;
/// Disposition de la dernière image : nombre d'éléments montrés dans la barre (le reste est
/// dans « » ») et place du bouton « » ».
const ID_DISPOSITION: &str = "36note-barre-disposition";

/// Combien d'éléments (depuis le début) tiennent dans `place` points, sachant ceux de `largeurs` ;
/// s'il en manque, la place du bouton « » » est réservée.
fn repartir(largeurs: &[f32], place: f32) -> usize {
    if largeurs.iter().sum::<f32>() <= place {
        return largeurs.len();
    }
    let place = place - (BOUTON.x + ECART);
    let mut cumul = 0.0;
    largeurs
        .iter()
        .take_while(|w| {
            cumul += **w;
            cumul <= place
        })
        .count()
}

/// Nombre d'éléments de [`Element::TOUS`] montrés dans la barre à la dernière image (les autres
/// sont dans le menu « » ») et place du bouton « » » s'il y en a un (essais).
#[cfg(test)]
pub fn disposition(ctx: &Context) -> (usize, Option<Rect>) {
    ctx.data(|d| d.get_temp::<(usize, Option<Rect>)>(Id::new(ID_DISPOSITION)))
        .unwrap_or((Element::TOUS.len(), None))
}

/// Dessine la partie gauche (menus et mise en forme) et l'état de synchro dans `barre`, en
/// laissant la place du bouton Paramètres à droite. Ce qui ne tient pas passe dans « » ».
pub fn afficher(ui: &mut Ui, barre: Rect, theme: &Theme) {
    let etat = etat(ui.ctx());
    let possible = etat.is_some_and(|e| e.possible);
    let e = etat.unwrap_or_default();
    let droite = barre.right() - PLACE_PARAMETRES;
    let debut = barre.left() + 6.0;
    let largeurs = ui.scope(|ui| {
        gabarit(ui);
        Element::TOUS.map(|el| el.largeur(ui, &e))
    });
    let total: f32 = largeurs.inner.iter().sum();
    let synchro = synchro(ui, pos2(droite, barre.center().y), theme, |largeur| {
        // Sans la place du texte, seule la pastille reste (texte dans l'infobulle).
        droite - largeur - 8.0 >= debut + total
    });
    let gauche = Rect::from_min_max(
        pos2(debut, barre.top()),
        pos2(synchro.left() - 8.0, barre.bottom()),
    );
    let visibles = repartir(&largeurs.inner, gauche.width());
    let fin = ui.scope_builder(
        UiBuilder::new()
            .max_rect(gauche)
            .layout(Layout::left_to_right(Align::Center)),
        |ui| {
            // Jamais posée sur la synchro, même si une estimation de largeur était courte.
            ui.set_clip_rect(gauche.intersect(ui.clip_rect()));
            gabarit(ui);
            for el in &Element::TOUS[..visibles] {
                dessiner(ui, theme, &e, possible, *el);
            }
            (visibles < Element::TOUS.len())
                .then(|| debordement(ui, theme, &e, possible, &Element::TOUS[visibles..]))
        },
    );
    ui.data_mut(|d| d.insert_temp(Id::new(ID_DISPOSITION), (visibles, fin.inner)));
}

/// Écarts et marges des éléments de la barre.
fn gabarit(ui: &mut Ui) {
    ui.spacing_mut().item_spacing = vec2(ECART, 0.0);
    ui.spacing_mut().button_padding = vec2(6.0, 1.0);
    ui.style_mut().visuals.widgets.inactive.weak_bg_fill = egui::Color32::TRANSPARENT;
}

/// Un élément dans la barre : boutons et icônes du ruban (FR-143), grille du ruban (FR-142),
/// menu « Styles » (FR-139).
fn dessiner(ui: &mut Ui, theme: &Theme, e: &EtatBarre, possible: bool, el: Element) {
    if el.groupe() {
        separateur(ui, theme);
    }
    let actif = el.actif(e, possible);
    match el {
        Element::Titre => {
            ui.add_enabled_ui(possible, |ui| {
                egui::ComboBox::from_id_salt("36note-niveau-titre")
                    .selected_text(libelle_titre(e.titre))
                    .width(LARGEUR_TITRE)
                    .show_ui(ui, |ui| niveaux_de_titre(ui, e))
                    .response
                    .on_hover_text(AIDE_TITRE)
                    .on_disabled_hover_text(AIDE_TITRE);
            });
        }
        Element::Styles => {
            if let Some(style) = menu_styles::bouton(ui, theme, &e.styles, possible) {
                demander(ui.ctx(), Action::Style(style));
            }
        }
        _ => {
            let Some(icone) = el.icone(e, theme) else { return };
            let reponse = bouton(ui, theme, icone, actif, el.enfonce(e), el.aide());
            match el {
                Element::Couleur => {
                    if let Some(choix) = ruban::palette(&reponse, theme, e.couleur, "Automatique") {
                        demander(ui.ctx(), Action::Couleur(choix));
                    }
                }
                Element::Surligneur => {
                    if let Some(choix) = ruban::palette(&reponse, theme, e.surligneur, "Aucun") {
                        demander(ui.ctx(), Action::Surligneur(choix));
                    }
                }
                // Même grille que le ruban (FR-142) : survol = taille, clic ou Entrée = insertion.
                Element::Tableau => {
                    if let Some((lignes, colonnes, entete)) = ruban::grille(&reponse, theme) {
                        demander(
                            ui.ctx(),
                            Action::TableauDe {
                                lignes,
                                colonnes,
                                entete,
                            },
                        );
                    }
                }
                _ => {
                    if reponse.clicked()
                        && let Some(action) = el.action()
                    {
                        demander(ui.ctx(), action);
                    }
                }
            }
        }
    }
}

/// Titre 1 à 3, Texte (liste « Niveau de titre » et son sous-menu dans « » »).
fn niveaux_de_titre(ui: &mut Ui, e: &EtatBarre) {
    for niveau in [Some(1), Some(2), Some(3), None] {
        if ui
            .selectable_label(e.titre == niveau, libelle_titre(niveau))
            .clicked()
        {
            demander(ui.ctx(), Action::Titre(niveau));
            ui.close();
        }
    }
}

/// Bouton « » » et son menu : les éléments `caches`, dans l'ordre, avec leurs sous-menus.
fn debordement(ui: &mut Ui, theme: &Theme, e: &EtatBarre, possible: bool, caches: &[Element]) -> Rect {
    let reponse = bouton(ui, theme, Icone::Debordement, true, false, AIDE_DEBORDEMENT);
    if reponse.clicked() {
        ruban::oublier_taille_grille(ui.ctx());
    }
    // Fenêtre basse : le menu défile au lieu de remonter sur la barre (il couvrirait « » »).
    let hauteur = (ui.ctx().screen_rect().bottom() - reponse.rect.bottom() - 16.0).max(3.0 * BOUTON.y);
    egui::Popup::menu(&reponse).show(|ui| {
        ui.set_min_width(LARGEUR_MENU);
        egui::ScrollArea::vertical().max_height(hauteur).show(ui, |ui| {
            for (k, el) in caches.iter().enumerate() {
                if k > 0 && el.groupe() {
                    ui.separator();
                }
                entree_cachee(ui, theme, e, possible, *el);
            }
        });
    });
    reponse.rect
}

/// Largeur du menu « » ».
const LARGEUR_MENU: f32 = 230.0;

fn entree_cachee(ui: &mut Ui, theme: &Theme, e: &EtatBarre, possible: bool, el: Element) {
    use egui::containers::menu::{MenuConfig, SubMenu};
    let actif = el.actif(e, possible);
    let sous_menu = matches!(
        el,
        Element::Titre | Element::Couleur | Element::Surligneur | Element::Tableau | Element::Styles
    );
    let libelle = match el {
        Element::Titre => format!("{}\u{a0}: {}", AIDE_TITRE, libelle_titre(e.titre)),
        autre => autre.libelle().to_owned(),
    };
    let reponse = entree(
        ui,
        theme,
        el.icone(e, theme),
        &libelle,
        el.raccourci(),
        actif,
        el.enfonce(e),
        sous_menu,
    );
    let reponse = if actif {
        reponse.on_hover_text(el.aide())
    } else {
        reponse.on_hover_text(format!("{} — indisponible ici", el.aide()))
    };
    if !sous_menu {
        if reponse.clicked()
            && let Some(action) = el.action()
        {
            demander(ui.ctx(), action);
            ui.close();
        }
        return;
    }
    if !actif {
        return;
    }
    // La case « Ligne d'en-tête » de la grille ne ferme pas le menu (comme au ruban).
    let menu = match el {
        Element::Tableau => SubMenu::new()
            .config(MenuConfig::new().close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)),
        _ => SubMenu::new(),
    };
    menu.show(ui, &reponse, |ui| match el {
        Element::Titre => niveaux_de_titre(ui, e),
        Element::Couleur => {
            if let Some(choix) = ruban::contenu_palette(ui, theme, e.couleur, "Automatique") {
                demander(ui.ctx(), Action::Couleur(choix));
                ui.close();
            }
        }
        Element::Surligneur => {
            if let Some(choix) = ruban::contenu_palette(ui, theme, e.surligneur, "Aucun") {
                demander(ui.ctx(), Action::Surligneur(choix));
                ui.close();
            }
        }
        Element::Tableau => {
            if let Some((lignes, colonnes, entete)) = ruban::contenu_grille(ui, theme) {
                demander(
                    ui.ctx(),
                    Action::TableauDe {
                        lignes,
                        colonnes,
                        entete,
                    },
                );
            }
        }
        _ => {
            if let Some(style) = menu_styles::liste(ui, theme, &e.styles) {
                demander(ui.ctx(), Action::Style(style));
            }
        }
    });
}

/// Une entrée du menu « » » : icône du ruban (ou rien), libellé, raccourci ou flèche de
/// sous-menu ; fond enfoncé si l'attribut est porté.
#[allow(clippy::too_many_arguments)]
fn entree(
    ui: &mut Ui,
    theme: &Theme,
    icone: Option<Icone>,
    libelle: &str,
    raccourci: &str,
    actif: bool,
    enfonce: bool,
    sous_menu: bool,
) -> egui::Response {
    let sens = if actif { Sense::click() } else { Sense::hover() };
    let largeur = ui.available_width().max(LARGEUR_MENU);
    let (rect, reponse) = ui.allocate_exact_size(vec2(largeur, BOUTON.y + 2.0), sens);
    let survol = actif && reponse.hovered();
    if actif && enfonce {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(4), theme.selection);
    } else if survol {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(4), theme.survol);
    }
    let couleur = if !actif {
        theme.texte_attenue
    } else if enfonce || survol {
        theme.texte
    } else {
        theme.texte_secondaire
    };
    let place = Rect::from_min_size(pos2(rect.left() + 2.0, rect.center().y - BOUTON.y / 2.0), BOUTON);
    if let Some(icone) = icone {
        ruban::peindre(ui, place, icone, couleur, actif);
    }
    let texte = ui
        .painter()
        .layout_no_wrap(libelle.to_owned(), FontId::proportional(13.0), couleur);
    ui.painter().galley(
        pos2(place.right() + 8.0, rect.center().y - texte.size().y / 2.0),
        texte,
        couleur,
    );
    if sous_menu {
        // Flèche peinte (D-052).
        let x = rect.right() - 10.0;
        let y = rect.center().y;
        ui.painter().add(egui::Shape::convex_polygon(
            vec![pos2(x - 3.0, y - 4.0), pos2(x + 2.0, y), pos2(x - 3.0, y + 4.0)],
            couleur,
            Stroke::NONE,
        ));
    } else if !raccourci.is_empty() {
        let r = ui.painter().layout_no_wrap(
            raccourci.to_owned(),
            FontId::proportional(12.0),
            theme.texte_attenue,
        );
        ui.painter().galley(
            pos2(
                rect.right() - 8.0 - r.size().x,
                rect.center().y - r.size().y / 2.0,
            ),
            r,
            theme.texte_attenue,
        );
    }
    reponse
}

/// Bouton du ruban à la hauteur de la barre.
fn bouton(
    ui: &mut Ui,
    theme: &Theme,
    icone: Icone,
    actif: bool,
    enfonce: bool,
    aide: &str,
) -> egui::Response {
    ruban::bouton_icone(ui, theme, BOUTON, icone, actif, enfonce, aide)
}

fn separateur(ui: &mut Ui, theme: &Theme) {
    let (rect, _) = ui.allocate_exact_size(vec2(9.0, 16.0), Sense::hover());
    ui.painter().vline(
        rect.center().x,
        rect.y_range(),
        Stroke::new(1.0_f32, theme.bordure),
    );
}

/// Pastille et état de la synchronisation, alignés à droite sur `droite` ; rend leur place.
/// L'état est publié par `crate::synchro::indicateur` (FR-109) ; un clic ouvre l'écran des
/// sources, ou celui des conflits s'il y en a.
/// `avec_texte(largeur)` dit si le texte, de cette largeur, a sa place (sinon la pastille seule).
fn synchro(ui: &mut Ui, droite: Pos2, theme: &Theme, avec_texte: impl FnOnce(f32) -> bool) -> Rect {
    let indicateur = crate::synchro::indicateur::lire(ui.ctx());
    let (pastille, texte, infobulle) = match &indicateur {
        Some(i) => (i.pastille, i.texte.clone(), i.infobulle.as_str()),
        None => (theme.texte_attenue, SANS_SYNCHRO.to_owned(), "Synchronisation"),
    };
    let galley =
        ui.painter()
            .layout_no_wrap(texte.clone(), FontId::proportional(12.0), theme.texte_secondaire);
    let complet = avec_texte(8.0 + 6.0 + galley.size().x);
    let largeur = if complet { 8.0 + 6.0 + galley.size().x } else { 8.0 };
    let infobulle = if complet {
        infobulle.to_owned()
    } else {
        format!("{texte} — {infobulle}")
    };
    let rect = Rect::from_min_size(
        pos2(droite.x - largeur, droite.y - BOUTON.y / 2.0),
        vec2(largeur, BOUTON.y),
    );
    let reponse = ui
        .interact(rect, Id::new("36note-etat-synchro"), Sense::click())
        .on_hover_text(infobulle);
    if reponse.hovered() {
        ui.painter()
            .rect_filled(rect.expand2(vec2(4.0, 0.0)), CornerRadius::same(4), theme.survol);
    }
    ui.painter()
        .circle_filled(pos2(rect.left() + 4.0, droite.y), 4.0, pastille);
    if complet {
        ui.painter().galley(
            pos2(rect.left() + 14.0, droite.y - galley.size().y / 2.0),
            galley,
            theme.texte_secondaire,
        );
    }
    if reponse.clicked() {
        crate::synchro::indicateur::cliquer(ui.ctx());
    }
    rect
}
