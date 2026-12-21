//! Mise en forme minimale de la barre unique du mode rapide (FR-034) : après les menus
//! (`crate::menus`, dessinés à sa gauche par `barre_outils_rapide`, FR-035), « Niveau de titre », Liste à puces, Gras, Italique, Barré, Lien, Tableau
//! (FR-036), le menu « Styles » (FR-139), et à droite l'état de la synchronisation.
//!
//! La barre est dessinée **avant** la zone de rédaction (panneau du haut). Elle ne touche pas
//! au document : elle lit l'état publié par la zone affichée à l'image précédente
//! ([`EtatBarre`]) et dépose l'action cliquée dans le contexte egui ; la zone la prend et
//! l'applique dans la même image ([`prendre_action`]). Sans zone affichée (note verrouillée,
//! aucun onglet), rien n'est publié : les boutons sont grisés.

use egui::text::LayoutJob;
use egui::{
    Align, Context, CornerRadius, FontId, Id, Layout, Pos2, Rect, Response, Sense, Stroke, TextFormat, Ui,
    UiBuilder, pos2, vec2,
};
use note36_core::styles::Attribut;

use super::menu_styles::{self, EtatStyles, Style};
use super::polices::{self, Polices};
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
    pub barre: bool,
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
    Tableau,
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

/// Dessine la partie gauche (menus et mise en forme) et l'état de synchro dans `barre`, en
/// laissant la place du bouton Paramètres à droite.
pub fn afficher(ui: &mut Ui, barre: Rect, theme: &Theme) {
    let etat = etat(ui.ctx());
    let possible = etat.is_some_and(|e| e.possible);
    let e = etat.unwrap_or_default();
    let police = polices::courantes(ui.ctx());
    let droite = barre.right() - PLACE_PARAMETRES;
    let synchro = synchro(ui, pos2(droite, barre.center().y), theme);
    let gauche = Rect::from_min_max(
        pos2(barre.left() + 6.0, barre.top()),
        pos2(synchro.left() - 8.0, barre.bottom()),
    );
    ui.scope_builder(
        UiBuilder::new()
            .max_rect(gauche)
            .layout(Layout::left_to_right(Align::Center)),
        |ui| {
            ui.spacing_mut().item_spacing = vec2(2.0, 0.0);
            ui.spacing_mut().button_padding = vec2(6.0, 1.0);
            ui.style_mut().visuals.widgets.inactive.weak_bg_fill = egui::Color32::TRANSPARENT;
            separateur(ui, theme);
            ui.add_enabled_ui(possible, |ui| {
                egui::ComboBox::from_id_salt("36note-niveau-titre")
                    .selected_text(libelle_titre(e.titre))
                    .width(76.0)
                    .show_ui(ui, |ui| {
                        for niveau in [Some(1), Some(2), Some(3), None] {
                            if ui
                                .selectable_label(e.titre == niveau, libelle_titre(niveau))
                                .clicked()
                            {
                                demander(ui.ctx(), Action::Titre(niveau));
                            }
                        }
                    })
                    .response
                    .on_hover_text(AIDE_TITRE)
                    .on_disabled_hover_text(AIDE_TITRE);
            });
            let boutons: [(Action, &str, bool, Icone); 6] = [
                (Action::Puces, AIDE_PUCES, e.liste, Icone::Puces),
                (Action::Basculer(Attribut::Gras), AIDE_GRAS, e.gras, Icone::Gras),
                (
                    Action::Basculer(Attribut::Italique),
                    AIDE_ITALIQUE,
                    e.italique,
                    Icone::Italique,
                ),
                (
                    Action::Basculer(Attribut::Barre),
                    AIDE_BARRE,
                    e.barre,
                    Icone::Barre,
                ),
                (Action::Lien, AIDE_LIEN, false, Icone::Lien),
                (Action::Tableau, AIDE_TABLEAU, false, Icone::Tableau),
            ];
            for (action, aide, enfonce, icone) in boutons {
                let actif = match action {
                    Action::Tableau => possible && e.tableau,
                    Action::Lien => e.lien,
                    _ => possible,
                };
                let reponse = bouton(ui, theme, police, icone, actif, enfonce, aide);
                if reponse.clicked() {
                    demander(ui.ctx(), action);
                }
            }
            separateur(ui, theme);
            if let Some(style) = menu_styles::bouton(ui, theme, &e.styles, possible) {
                demander(ui.ctx(), Action::Style(style));
            }
        },
    );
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
fn synchro(ui: &mut Ui, droite: Pos2, theme: &Theme) -> Rect {
    let indicateur = crate::synchro::indicateur::lire(ui.ctx());
    let (pastille, texte, infobulle) = match &indicateur {
        Some(i) => (i.pastille, i.texte.clone(), i.infobulle.as_str()),
        None => (theme.texte_attenue, SANS_SYNCHRO.to_owned(), "Synchronisation"),
    };
    let galley = ui
        .painter()
        .layout_no_wrap(texte, FontId::proportional(12.0), theme.texte_secondaire);
    let largeur = 8.0 + 6.0 + galley.size().x;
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
    ui.painter().galley(
        pos2(rect.left() + 14.0, droite.y - galley.size().y / 2.0),
        galley,
        theme.texte_secondaire,
    );
    if reponse.clicked() {
        crate::synchro::indicateur::cliquer(ui.ctx());
    }
    rect
}

#[derive(Clone, Copy)]
enum Icone {
    Puces,
    Gras,
    Italique,
    Barre,
    Lien,
    Tableau,
}

fn bouton(
    ui: &mut Ui,
    theme: &Theme,
    police: Polices,
    icone: Icone,
    actif: bool,
    enfonce: bool,
    aide: &str,
) -> Response {
    let sens = if actif { Sense::click() } else { Sense::hover() };
    let (rect, reponse) = ui.allocate_exact_size(BOUTON, sens);
    let reponse = if actif {
        reponse.on_hover_text(aide)
    } else {
        reponse.on_hover_text(format!("{aide} — indisponible ici"))
    };
    let fond = if actif && enfonce {
        Some(theme.selection)
    } else if actif && reponse.hovered() {
        Some(theme.survol)
    } else {
        None
    };
    if let Some(fond) = fond {
        ui.painter().rect_filled(rect, CornerRadius::same(4), fond);
    }
    let couleur = if !actif {
        theme.texte_attenue
    } else if enfonce || reponse.hovered() {
        theme.texte
    } else {
        theme.texte_secondaire
    };
    peindre_icone(ui, rect, icone, couleur, police);
    reponse
}

fn peindre_icone(ui: &Ui, rect: Rect, icone: Icone, couleur: egui::Color32, police: Polices) {
    let p = ui.painter();
    let c = rect.center();
    let trait_ = Stroke::new(1.4_f32, couleur);
    let lettre = |gras: bool, italique: bool, barre: bool, texte: &str| {
        let format = TextFormat {
            font_id: FontId::new(15.0, polices::famille(police, gras, italique)),
            color: couleur,
            italics: italique && police == Polices::Hack,
            strikethrough: if barre {
                Stroke::new(1.4_f32, couleur)
            } else {
                Stroke::NONE
            },
            ..Default::default()
        };
        let mut job = LayoutJob::default();
        job.append(texte, 0.0, format);
        let galley = ui.fonts(|f| f.layout_job(job));
        let coin = c - galley.size() / 2.0;
        p.galley(coin, galley.clone(), couleur);
        if gras && police == Polices::Hack {
            // Hack n'a pas de gras ici : second passage décalé, comme dans le texte.
            p.galley(coin + vec2(0.7, 0.0), galley, couleur);
        }
    };
    match icone {
        // « G » comme dans les traitements de texte français.
        Icone::Gras => lettre(true, false, false, "G"),
        Icone::Italique => lettre(false, true, false, "I"),
        Icone::Barre => lettre(false, false, true, "S"),
        Icone::Puces => {
            for (i, dy) in [-5.0_f32, 0.0, 5.0].into_iter().enumerate() {
                let y = c.y + dy;
                p.circle_filled(pos2(c.x - 6.0, y), 1.6, couleur);
                let fin = if i == 2 { 4.0 } else { 7.0 };
                p.line_segment([pos2(c.x - 2.0, y), pos2(c.x + fin, y)], trait_);
            }
        }
        Icone::Lien => {
            // Deux maillons qui se chevauchent.
            for dx in [-3.5_f32, 3.5] {
                let maillon = Rect::from_center_size(pos2(c.x + dx, c.y), vec2(9.0, 6.0));
                p.rect_stroke(maillon, CornerRadius::same(3), trait_, egui::StrokeKind::Middle);
            }
        }
        Icone::Tableau => {
            let cadre = Rect::from_center_size(c, vec2(14.0, 11.0));
            p.rect_stroke(cadre, CornerRadius::same(1), trait_, egui::StrokeKind::Middle);
            p.hline(cadre.x_range(), cadre.top() + 4.0, trait_);
            p.vline(c.x, cadre.y_range(), trait_);
        }
    }
}
