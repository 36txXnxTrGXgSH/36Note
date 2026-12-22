//! Ruban de la vue complète (FR-059, FR-060), au-dessus de la page, sur le fond `fondRuban`
//! (D-019) : groupes **Presse-papiers** (Coller, Couper, Copier, Annuler, Rétablir), **Police**
//! (police fixe, taille, Gras, Italique, Souligné, Barré, Exposant, Indice, couleur du texte,
//! surligneur, Effacer la mise en forme), **Paragraphe** (puces, numérotation, alignements,
//! niveau de titre) et **Insertion** (Tableau, Image, Lien, Date et heure).
//!
//! Le ruban ne touche pas au document : il dessine l'état lu sur la zone ([`EtatRuban`]) et rend
//! l'action cliquée ([`ActionRuban`]), que l'éditeur de page applique dans la même image
//! ([`Redaction::agir_ruban`]). Sur une page verrouillée (ou sans page), tout est grisé.

use egui::text::LayoutJob;
use egui::{
    Color32, Context, CornerRadius, FontFamily, FontId, Id, Key, Margin, Modifiers, Pos2, Rect, Response,
    Sense, Stroke, StrokeKind, TextFormat, Ui, pos2, vec2,
};
use note36_core::copie_tableau::StyleCellules;
use note36_core::modele::{Alignement, TAILLES_POINTS};
use note36_core::styles::{Attribut, Changement};

use super::Redaction;
use super::barre::{self, Action};
use crate::theme::{PALETTE, Theme};

/// Police des pages : fixe, le modèle d'Android n'enregistre pas de nom de police.
pub const NOM_POLICE: &str = "Ubuntu";
/// Infobulle de la police.
pub const AIDE_POLICE: &str =
    "Police des pages : fixe (le téléphone n’enregistre pas de police, seulement des tailles)";

/// Taille d'un bouton à icône.
const BOUTON: egui::Vec2 = vec2(28.0, 26.0);
/// Côté d'une pastille de couleur et d'une case de la grille des tableaux.
const PASTILLE: f32 = 18.0;
const CASE: f32 = 16.0;
/// Taille maximale proposée par la grille des tableaux.
pub const GRILLE_MAX: usize = 10;

/// Infobulles, avec le raccourci quand il y en a un.
pub const AIDE_COLLER: &str = "Coller (Ctrl+V)";
pub const AIDE_COUPER: &str = "Couper (Ctrl+X)";
pub const AIDE_COPIER: &str = "Copier (Ctrl+C)";
pub const AIDE_ANNULER: &str = "Annuler (Ctrl+Z)";
pub const AIDE_RETABLIR: &str = "Rétablir (Ctrl+Y)";
pub const AIDE_TAILLE: &str = "Taille de police";
pub const AIDE_SOULIGNE: &str = "Souligné (Ctrl+U)";
pub const AIDE_EXPOSANT: &str = "Exposant (Ctrl+Maj+=)";
pub const AIDE_INDICE: &str = "Indice (Ctrl+=)";
pub const AIDE_COULEUR: &str = "Couleur du texte";
pub const AIDE_SURLIGNEUR: &str = "Surligneur";
/// Libellé d'« Effacer la mise en forme » (menu clic droit, FR-143).
pub const LIBELLE_EFFACER: &str = "Effacer la mise en forme";
pub const AIDE_EFFACER: &str = "Effacer la mise en forme (sans sélection : la mise en forme sous le curseur)";
pub const AIDE_NUMEROS: &str = "Numérotation";
pub const AIDE_GAUCHE: &str = "Aligner à gauche (Ctrl+L)";
pub const AIDE_CENTRE: &str = "Centrer (Ctrl+E)";
pub const AIDE_DROITE: &str = "Aligner à droite (Ctrl+R)";
pub const AIDE_JUSTIFIE: &str = "Justifier (Ctrl+J)";
pub const AIDE_TABLEAU: &str = "Insérer un tableau";
pub const AIDE_IMAGE: &str = "Insérer une image";
pub const AIDE_LIEN: &str = "Insérer un lien (Ctrl+K)";
pub const AIDE_DATE: &str = "Date et heure (F5)";

/// Noms des 29 teintes de la palette, dans son ordre (infobulles des pastilles).
pub const NOMS_TEINTES: [&str; 29] = [
    "Gris",
    "Rouge",
    "Rose",
    "Violet",
    "Indigo",
    "Bleu",
    "Cyan",
    "Turquoise",
    "Vert",
    "Citron",
    "Jaune",
    "Orange",
    "Brun",
    "Ardoise",
    "Rouge néon",
    "Magenta électrique",
    "Violet néon",
    "Indigo électrique",
    "Bleu électrique",
    "Cyan néon",
    "Turquoise néon",
    "Vert acidulé",
    "Vert lime",
    "Citron électrique",
    "Jaune néon",
    "Orange vif",
    "Orange incandescent",
    "Rose flashy",
    "Blanc",
];

/// Ce que la zone dit d'elle au ruban.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EtatRuban {
    /// Une page déverrouillée est ouverte ; sinon tout est grisé.
    pub actif: bool,
    /// Mise en forme de caractère et de paragraphe possible (pas sur un tableau ni une image).
    pub mise_en_forme: bool,
    /// Du texte est sélectionné (Couper, Copier).
    pub selection: bool,
    pub annuler: bool,
    pub retablir: bool,
    pub gras: bool,
    pub italique: bool,
    pub souligne: bool,
    pub barre: bool,
    pub exposant: bool,
    pub indice: bool,
    /// Taille en points sous le curseur (`None` : « Automatique »).
    pub taille: Option<i32>,
    pub couleur: Option<i32>,
    pub surligneur: Option<i32>,
    /// Une mise en forme est à effacer.
    pub effacer: bool,
    pub puces: bool,
    pub numeros: bool,
    pub alignement: Option<Alignement>,
    pub titre: Option<u8>,
    pub lien: bool,
    pub tableau: bool,
    /// L'insertion d'images est branchée (FR-063).
    pub image: bool,
    /// Entrées du menu « Styles » (FR-139).
    pub styles: super::menu_styles::EtatStyles,
}

/// Action demandée par le ruban.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ActionRuban {
    /// Action commune avec la barre du mode rapide (presse-papiers, annuler, gras, puces,
    /// titres, lien, date…).
    Commune(Action),
    /// Taille en points ; `None` : « Automatique ».
    Taille(Option<i32>),
    /// Couleur du texte ; `None` : « Automatique ».
    Couleur(Option<i32>),
    /// Surligneur ; `None` : « Aucun ».
    Surligneur(Option<i32>),
    EffacerMiseEnForme,
    Numeros,
    /// `None` : à gauche.
    Aligner(Option<Alignement>),
    Tableau {
        lignes: usize,
        colonnes: usize,
        entete: bool,
    },
    /// Insertion d'une image : prise par l'éditeur de page (FR-063).
    Image,
}

impl Redaction {
    /// Ce que le ruban montre (FR-059, FR-060).
    pub fn etat_ruban(&self) -> EtatRuban {
        let e = &self.edition;
        let possible = e.mise_en_forme_possible();
        let porte = |a: Attribut| possible && e.porte(a);
        let portion = e.portion_courante();
        let mut etat = EtatRuban {
            actif: true,
            mise_en_forme: possible,
            selection: e.selection().is_some(),
            annuler: e.peut_annuler(),
            retablir: e.peut_retablir(),
            gras: porte(Attribut::Gras),
            italique: porte(Attribut::Italique),
            souligne: porte(Attribut::Souligne),
            barre: porte(Attribut::Barre),
            exposant: porte(Attribut::Exposant),
            indice: porte(Attribut::Indice),
            taille: portion.as_ref().and_then(|p| p.taille_pt),
            couleur: portion.as_ref().and_then(|p| p.color_index),
            surligneur: portion.as_ref().and_then(|p| p.highlight),
            effacer: e.effacement_possible(),
            puces: possible && e.en_liste(),
            numeros: possible && e.en_numeros(),
            alignement: e.alignement(),
            titre: e.niveau_titre(),
            lien: e.lien_possible(),
            tableau: possible,
            image: false,
            styles: e.etat_styles(false),
        };
        self.etat_cellules(&mut etat);
        etat
    }

    /// Applique une action du ruban (ou un raccourci de la vue complète) ; rien quand elle
    /// n'est pas possible ici (ligne atomique…). Une action = une étape d'annulation.
    pub fn agir_ruban(&mut self, ctx: &Context, action: ActionRuban, maintenant: f64) {
        use ActionRuban as R;
        // Cellules choisies ou en saisie : taille, couleur, surligneur, effacement (FR-061).
        let pour_cellules = match action {
            R::Taille(t) => Some(StyleCellules::Changer(Changement::taille_pt(t.unwrap_or(0)))),
            R::Couleur(Some(i)) => Some(StyleCellules::Changer(Changement::couleur(i))),
            R::Couleur(None) => Some(StyleCellules::Changer(Changement {
                effacer_couleur: true,
                ..Changement::default()
            })),
            R::Surligneur(s) => Some(StyleCellules::Changer(Changement {
                surligneur: s,
                retirer_surligneur: s.is_none(),
                ..Changement::default()
            })),
            R::EffacerMiseEnForme => Some(StyleCellules::Effacer),
            _ => None,
        };
        if let Some(style) = pour_cellules
            && self.styler_cellules_visees(&style)
        {
            self.edition
                .enregistrer((maintenant.max(0.0) * 1000.0) as u64, false);
            self.derniere_action = maintenant;
            if self.cellule.is_none() {
                self.focus_demande = true;
            }
            return;
        }
        let e = &mut self.edition;
        match action {
            R::Commune(a) => {
                self.agir(ctx, a, maintenant);
                return;
            }
            R::Image => return,
            R::EffacerMiseEnForme => {
                e.effacer_mise_en_forme();
            }
            R::Aligner(a) => e.aligner(a),
            _ if !e.mise_en_forme_possible() => return,
            R::Taille(t) => {
                e.appliquer_changement(&Changement::taille_pt(t.unwrap_or(0)));
            }
            R::Couleur(c) => {
                let changement = match c {
                    Some(i) => Changement::couleur(i),
                    None => Changement {
                        effacer_couleur: true,
                        ..Changement::default()
                    },
                };
                e.appliquer_changement(&changement);
            }
            R::Surligneur(s) => {
                let changement = Changement {
                    surligneur: s,
                    retirer_surligneur: s.is_none(),
                    ..Changement::default()
                };
                e.appliquer_changement(&changement);
            }
            R::Numeros => e.basculer_numeros(),
            R::Tableau {
                lignes,
                colonnes,
                entete,
            } => {
                let n = e.inserer_tableau_de(lignes, colonnes, entete);
                self.ouvrir_cellule(n, 0, 0);
            }
        }
        self.edition
            .enregistrer((maintenant.max(0.0) * 1000.0) as u64, false);
        self.derniere_action = maintenant;
        if self.cellule.is_none() {
            self.focus_demande = true;
        }
    }
}

/// Dessine le ruban sur toute la largeur de `ui` ; rend l'action cliquée.
pub fn afficher(ui: &mut Ui, theme: &Theme, etat: &EtatRuban) -> Option<ActionRuban> {
    let mut action = None;
    let cadre = egui::Frame::NONE
        .fill(theme.fond_ruban)
        .inner_margin(Margin::symmetric(14, 6))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(2.0, 4.0);
                ui.spacing_mut().button_padding = vec2(8.0, 3.0);
                ui.style_mut().visuals.widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
                presse_papiers(ui, theme, etat, &mut action);
                separateur(ui, theme);
                police(ui, theme, etat, &mut action);
                separateur(ui, theme);
                paragraphe(ui, theme, etat, &mut action);
                separateur(ui, theme);
                // Menu « Styles » (FR-139).
                if let Some(style) =
                    super::menu_styles::bouton(ui, theme, &etat.styles, etat.actif && etat.mise_en_forme)
                {
                    action = Some(ActionRuban::Commune(Action::Style(style)));
                }
                separateur(ui, theme);
                insertion(ui, theme, etat, &mut action);
            });
        });
    let r = cadre.response.rect;
    ui.painter()
        .hline(r.x_range(), r.bottom() - 0.5, Stroke::new(1.0_f32, theme.bordure));
    action
}

/// Ruban entièrement grisé : page verrouillée (écran de déverrouillage, FR-043) ou aucune page.
// Branché par la colonne des pages (FR-055, agent cœur).
#[cfg_attr(not(test), allow(dead_code))]
pub fn afficher_grise(ui: &mut Ui, theme: &Theme) {
    afficher(ui, theme, &EtatRuban::default());
}

fn presse_papiers(ui: &mut Ui, theme: &Theme, e: &EtatRuban, action: &mut Option<ActionRuban>) {
    if bouton_texte(ui, theme, Some(Icone::Coller), "Coller", e.actif, AIDE_COLLER).clicked() {
        *action = Some(ActionRuban::Commune(Action::Coller));
    }
    let boutons = [
        (Icone::Couper, Action::Couper, e.selection, AIDE_COUPER),
        (Icone::Copier, Action::Copier, e.selection, AIDE_COPIER),
        (Icone::Annuler, Action::Annuler, e.annuler, AIDE_ANNULER),
        (Icone::Retablir, Action::Retablir, e.retablir, AIDE_RETABLIR),
    ];
    for (icone, a, possible, aide) in boutons {
        if bouton(ui, theme, icone, e.actif && possible, false, aide).clicked() {
            *action = Some(ActionRuban::Commune(a));
        }
    }
}

/// Libellé de la taille.
pub fn libelle_taille(taille: Option<i32>) -> String {
    match taille {
        Some(t) => format!("{t} pt"),
        None => "Automatique".to_owned(),
    }
}

fn police(ui: &mut Ui, theme: &Theme, e: &EtatRuban, action: &mut Option<ActionRuban>) {
    let actif = e.actif && e.mise_en_forme;
    // Police fixe : indiquée, non choisie.
    let (rect, reponse) = ui.allocate_exact_size(vec2(64.0, BOUTON.y), Sense::hover());
    reponse.on_hover_text(AIDE_POLICE);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(5),
        Stroke::new(1.0_f32, theme.bordure),
        StrokeKind::Inside,
    );
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        NOM_POLICE,
        FontId::proportional(13.0),
        if e.actif {
            theme.texte_secondaire
        } else {
            theme.texte_attenue
        },
    );
    place_pour_liste(ui, &libelle_taille(e.taille), LARGEUR_TAILLE);
    ui.add_enabled_ui(actif, |ui| {
        egui::ComboBox::from_id_salt("36note-ruban-taille")
            .selected_text(libelle_taille(e.taille))
            .width(LARGEUR_TAILLE)
            .height(320.0)
            .show_ui(ui, |ui| {
                for t in std::iter::once(None).chain(TAILLES_POINTS.iter().map(|&t| Some(t))) {
                    if ui.selectable_label(e.taille == t, libelle_taille(t)).clicked() {
                        *action = Some(ActionRuban::Taille(t));
                    }
                }
            })
            .response
            .on_hover_text(AIDE_TAILLE)
            .on_disabled_hover_text(AIDE_TAILLE);
    });
    let attributs = [
        (Attribut::Gras, e.gras, barre::AIDE_GRAS, Icone::Gras),
        (
            Attribut::Italique,
            e.italique,
            barre::AIDE_ITALIQUE,
            Icone::Italique,
        ),
        (Attribut::Souligne, e.souligne, AIDE_SOULIGNE, Icone::Souligne),
        (Attribut::Barre, e.barre, barre::AIDE_BARRE, Icone::Barre),
        (Attribut::Exposant, e.exposant, AIDE_EXPOSANT, Icone::Exposant),
        (Attribut::Indice, e.indice, AIDE_INDICE, Icone::Indice),
    ];
    for (attribut, enfonce, aide, icone) in attributs {
        if bouton(ui, theme, icone, actif, enfonce, aide).clicked() {
            *action = Some(ActionRuban::Commune(Action::Basculer(attribut)));
        }
    }
    // Couleur du texte et surligneur : pastilles de la palette.
    let couleur = teinte(e.couleur, theme.texte);
    let reponse = bouton(ui, theme, Icone::Couleur(couleur), actif, false, AIDE_COULEUR);
    if let Some(choix) = palette(&reponse, theme, e.couleur, "Automatique") {
        *action = Some(ActionRuban::Couleur(choix));
    }
    let fond = teinte(e.surligneur, theme.texte_attenue);
    let reponse = bouton(ui, theme, Icone::Surligneur(fond), actif, false, AIDE_SURLIGNEUR);
    if let Some(choix) = palette(&reponse, theme, e.surligneur, "Aucun") {
        *action = Some(ActionRuban::Surligneur(choix));
    }
    if bouton(
        ui,
        theme,
        Icone::Effacer,
        e.actif && e.effacer,
        false,
        AIDE_EFFACER,
    )
    .clicked()
    {
        *action = Some(ActionRuban::EffacerMiseEnForme);
    }
}

/// Teinte de la palette d'index `i`, sinon `defaut` (barre de couleur des boutons Couleur du
/// texte et Surligneur).
pub(super) fn teinte(i: Option<i32>, defaut: Color32) -> Color32 {
    i.and_then(|i| usize::try_from(i).ok())
        .and_then(|i| PALETTE.get(i).copied())
        .unwrap_or(defaut)
}

/// Fenêtre des 29 teintes sous le bouton `reponse` ; `Some(None)` pour « Automatique » ou
/// « Aucun ». Partagée avec la barre des notes rapides (FR-143).
pub(super) fn palette(
    reponse: &Response,
    theme: &Theme,
    actuelle: Option<i32>,
    neutre: &str,
) -> Option<Option<i32>> {
    egui::Popup::menu(reponse)
        .show(|ui| contenu_palette(ui, theme, actuelle, neutre))
        .and_then(|r| r.inner)
}

/// Contenu de la fenêtre des teintes, dans un menu déjà ouvert (sous-menu du débordement de la
/// barre des notes rapides, FR-143).
pub(super) fn contenu_palette(
    ui: &mut Ui,
    theme: &Theme,
    actuelle: Option<i32>,
    neutre: &str,
) -> Option<Option<i32>> {
    let mut choix = None;
    ui.set_min_width(10.0 * (PASTILLE + 4.0));
    if ui.selectable_label(actuelle.is_none(), neutre).clicked() {
        choix = Some(None);
    }
    ui.add_space(4.0);
    for rangee in PALETTE.chunks(10).enumerate() {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
            for (k, teinte) in rangee.1.iter().enumerate() {
                let i = rangee.0 * 10 + k;
                let (rect, r) = ui.allocate_exact_size(vec2(PASTILLE, PASTILLE), Sense::click());
                let r = r.on_hover_text(NOMS_TEINTES[i]);
                ui.painter().rect_filled(rect, CornerRadius::same(3), *teinte);
                let choisie = actuelle.and_then(|a| usize::try_from(a).ok()) == Some(i);
                if choisie || r.hovered() {
                    ui.painter().rect_stroke(
                        rect.expand(1.5),
                        CornerRadius::same(4),
                        Stroke::new(1.5_f32, theme.texte),
                        StrokeKind::Outside,
                    );
                }
                if r.clicked() {
                    choix = Some(i32::try_from(i).ok());
                }
            }
        });
    }
    choix
}

fn paragraphe(ui: &mut Ui, theme: &Theme, e: &EtatRuban, action: &mut Option<ActionRuban>) {
    let actif = e.actif && e.mise_en_forme;
    if bouton(ui, theme, Icone::Puces, actif, e.puces, barre::AIDE_PUCES).clicked() {
        *action = Some(ActionRuban::Commune(Action::Puces));
    }
    if bouton(ui, theme, Icone::Numeros, actif, e.numeros, AIDE_NUMEROS).clicked() {
        *action = Some(ActionRuban::Numeros);
    }
    let alignements = [
        (None, AIDE_GAUCHE),
        (Some(Alignement::Centre), AIDE_CENTRE),
        (Some(Alignement::Droite), AIDE_DROITE),
        (Some(Alignement::Justifie), AIDE_JUSTIFIE),
    ];
    for (a, aide) in alignements {
        if bouton(ui, theme, Icone::Aligner(a), e.actif, e.alignement == a, aide).clicked() {
            *action = Some(ActionRuban::Aligner(a));
        }
    }
    place_pour_liste(ui, barre::libelle_titre(e.titre), LARGEUR_TITRE);
    ui.add_enabled_ui(actif, |ui| {
        egui::ComboBox::from_id_salt("36note-ruban-titre")
            .selected_text(barre::libelle_titre(e.titre))
            .width(LARGEUR_TITRE)
            .show_ui(ui, |ui| {
                for niveau in [Some(1), Some(2), Some(3), None] {
                    if ui
                        .selectable_label(e.titre == niveau, barre::libelle_titre(niveau))
                        .clicked()
                    {
                        *action = Some(ActionRuban::Commune(Action::Titre(niveau)));
                    }
                }
            })
            .response
            .on_hover_text(barre::AIDE_TITRE)
            .on_disabled_hover_text(barre::AIDE_TITRE);
    });
}

fn insertion(ui: &mut Ui, theme: &Theme, e: &EtatRuban, action: &mut Option<ActionRuban>) {
    let reponse = bouton_texte(
        ui,
        theme,
        Some(Icone::Tableau),
        "Tableau",
        e.actif && e.tableau,
        AIDE_TABLEAU,
    );
    if let Some((lignes, colonnes, entete)) = grille(&reponse, theme) {
        *action = Some(ActionRuban::Tableau {
            lignes,
            colonnes,
            entete,
        });
    }
    let image = if e.image {
        AIDE_IMAGE.to_owned()
    } else {
        format!("{AIDE_IMAGE} — {}", barre::BIENTOT.to_lowercase())
    };
    if bouton_texte(ui, theme, Some(Icone::Image), "Image", e.actif && e.image, &image).clicked() {
        *action = Some(ActionRuban::Image);
    }
    if bouton_texte(ui, theme, Some(Icone::Lien), "Lien", e.actif && e.lien, AIDE_LIEN).clicked() {
        *action = Some(ActionRuban::Commune(Action::Lien));
    }
    let date = e.actif && e.mise_en_forme;
    if bouton_texte(ui, theme, Some(Icone::Date), "Date et heure", date, AIDE_DATE).clicked() {
        *action = Some(ActionRuban::Commune(Action::InsererDateHeure));
    }
}

fn id_entete() -> Id {
    Id::new("36note-ruban-ligne-d-en-tete")
}

/// Déplacement demandé au clavier dans la grille ouverte : flèches (taille choisie, à partir de
/// 1 × 1), Entrée (insérer). Les touches sont prises : elles ne vont pas au texte.
fn clavier_grille(ui: &mut Ui) -> ((i32, i32), bool) {
    ui.input_mut(|i| {
        let mut d = (0, 0);
        for (touche, dl, dc) in [
            (Key::ArrowDown, 1, 0),
            (Key::ArrowUp, -1, 0),
            (Key::ArrowRight, 0, 1),
            (Key::ArrowLeft, 0, -1),
        ] {
            while i.consume_key(Modifiers::NONE, touche) {
                d = (d.0 + dl, d.1 + dc);
            }
        }
        (d, i.consume_key(Modifiers::NONE, Key::Enter))
    })
}

/// Grille de choix du tableau (jusqu'à 10 × 10) et case « Ligne d'en-tête » ; rend
/// (lignes, colonnes, en-tête) au clic sur une case, ou à Entrée après les flèches. Partagée
/// avec la barre des notes rapides (FR-142) : même rendu, mêmes limites, même clavier.
pub(super) fn grille(reponse: &Response, theme: &Theme) -> Option<(usize, usize, bool)> {
    if reponse.clicked() {
        oublier_taille_grille(&reponse.ctx);
    }
    egui::Popup::menu(reponse)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| contenu_grille(ui, theme))
        .and_then(|r| r.inner)
}

fn id_survol_grille() -> Id {
    Id::new("36note-ruban-grille-survol")
}

/// Grille rouverte : aucune taille choisie (celle du clavier n'est pas gardée).
pub(super) fn oublier_taille_grille(ctx: &Context) {
    ctx.data_mut(|d| d.remove_temp::<Option<(usize, usize)>>(id_survol_grille()));
}

/// Contenu de la grille, dans un menu déjà ouvert (sous-menu du débordement de la barre des
/// notes rapides, FR-142) ; ferme le menu au choix.
pub(super) fn contenu_grille(ui: &mut Ui, theme: &Theme) -> Option<(usize, usize, bool)> {
    let ctx = ui.ctx().clone();
    let mut entete = ctx.data(|d| d.get_temp::<bool>(id_entete())).unwrap_or(true);
    let mut choix = None;
    let id_survol = id_survol_grille();
    let mut survol: Option<(usize, usize)> = ui.data(|d| d.get_temp(id_survol)).flatten();
    let (d, entree) = clavier_grille(ui);
    if d != (0, 0) {
        let (l, c) = survol.unwrap_or((0, 0));
        let borne = |x: usize, dx: i32| (x as i32 + dx).clamp(0, GRILLE_MAX as i32 - 1) as usize;
        survol = Some(match survol {
            // Première flèche : 1 × 1, puis la taille grandit ou diminue.
            None => (0, 0),
            Some(_) => (borne(l, d.0), borne(c, d.1)),
        });
    }
    if entree && let Some((l, c)) = survol {
        choix = Some((l + 1, c + 1));
    }
    let titre = match survol {
        Some((l, c)) => format!("Tableau de {} × {}", l + 1, c + 1),
        None => "Taille du tableau".to_owned(),
    };
    ui.label(titre);
    let pas = CASE + 2.0;
    let (zone, _) = ui.allocate_exact_size(
        vec2(pas * GRILLE_MAX as f32, pas * GRILLE_MAX as f32),
        Sense::hover(),
    );
    let mut nouveau_survol = None;
    // Le pointeur ne remet la taille à zéro que s'il bouge (le clavier la garde).
    let bouge = ui.input(|i| i.pointer.delta() != egui::Vec2::ZERO);
    for l in 0..GRILLE_MAX {
        for c in 0..GRILLE_MAX {
            let rect = Rect::from_min_size(zone.min + vec2(c as f32 * pas, l as f32 * pas), vec2(CASE, CASE));
            let r = ui.interact(rect, id_survol.with((l, c)), Sense::click());
            if r.hovered() {
                nouveau_survol = Some((l, c));
            }
            if r.clicked() {
                choix = Some((l + 1, c + 1));
            }
            let prise = survol.is_some_and(|(sl, sc)| l <= sl && c <= sc);
            ui.painter().rect(
                rect,
                CornerRadius::same(2),
                if prise {
                    theme.selection
                } else {
                    theme.fond_edition
                },
                Stroke::new(1.0_f32, if prise { theme.accent } else { theme.bordure }),
                StrokeKind::Inside,
            );
        }
    }
    if nouveau_survol.is_some() || bouge {
        survol = nouveau_survol.or(if bouge { None } else { survol });
    }
    ui.data_mut(|d| d.insert_temp(id_survol, survol));
    ui.checkbox(&mut entete, "Ligne d’en-tête");
    if choix.is_some() {
        ui.close();
    }
    ctx.data_mut(|d| d.insert_temp(id_entete(), entete));
    choix.map(|(l, c)| (l, c, entete))
}

/// Largeur (au moins) de la liste des tailles.
const LARGEUR_TAILLE: f32 = 92.0;
/// Largeur (au moins) de la liste des titres.
const LARGEUR_TITRE: f32 = 76.0;

/// Passe à la rangée suivante du ruban si une liste déroulante d'au moins `largeur` points qui
/// montre `texte` ne tient plus dans la rangée en cours (FR-127). Une `ComboBox` d'egui ne passe
/// jamais d'elle-même à la ligne dans une mise en page qui s'enroule : elle sortait du ruban, et
/// la page avec lui, dans une fenêtre étroite. Même calcul de largeur que la `ComboBox`.
fn place_pour_liste(ui: &mut Ui, texte: &str, largeur: f32) {
    let besoin = largeur_liste(ui, texte, largeur);
    let en_debut_de_rangee = ui.cursor().min.x <= ui.max_rect().min.x + 0.5;
    if !en_debut_de_rangee && ui.available_size_before_wrap().x < besoin {
        ui.end_row();
    }
}

/// Largeur d'une `ComboBox` d'au moins `largeur` points qui montre `texte` (calcul d'egui) ;
/// aussi pour la barre des notes rapides (débordement, FR-143).
pub(super) fn largeur_liste(ui: &Ui, texte: &str, largeur: f32) -> f32 {
    let espacement = ui.spacing();
    let marge = espacement.button_padding.x;
    let police = egui::TextStyle::Button.resolve(ui.style());
    let texte = ui
        .fonts(|f| f.layout_no_wrap(texte.to_owned(), police, Color32::TRANSPARENT))
        .size()
        .x;
    (texte + espacement.icon_spacing + espacement.icon_width).max(largeur - 2.0 * marge) + 2.0 * marge
}

fn separateur(ui: &mut Ui, theme: &Theme) {
    let (rect, _) = ui.allocate_exact_size(vec2(17.0, BOUTON.y), Sense::hover());
    ui.painter().vline(
        rect.center().x,
        rect.shrink2(vec2(0.0, 2.0)).y_range(),
        Stroke::new(1.0_f32, theme.bordure),
    );
}

/// Icône d'un bouton (partagée avec la barre des notes rapides, FR-143).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Icone {
    Coller,
    Couper,
    Copier,
    Annuler,
    Retablir,
    Gras,
    Italique,
    Souligne,
    Barre,
    Exposant,
    Indice,
    Couleur(Color32),
    Surligneur(Color32),
    Effacer,
    Puces,
    Numeros,
    Aligner(Option<Alignement>),
    Tableau,
    Image,
    Lien,
    Date,
    /// « » » : menu des boutons qui ne tiennent plus dans la barre des notes rapides (FR-143).
    Debordement,
}

/// Fond et couleur d'un bouton selon son état.
fn teintes(theme: &Theme, actif: bool, enfonce: bool, survol: bool) -> (Option<Color32>, Color32) {
    let fond = if actif && enfonce {
        Some(theme.selection)
    } else if actif && survol {
        Some(theme.survol)
    } else {
        None
    };
    let couleur = if !actif {
        theme.texte_attenue
    } else if enfonce || survol {
        theme.texte
    } else {
        theme.texte_secondaire
    };
    (fond, couleur)
}

fn reponse_aidee(reponse: Response, actif: bool, aide: &str) -> Response {
    if actif {
        reponse.on_hover_text(aide)
    } else {
        reponse.on_hover_text(format!("{aide} — indisponible ici"))
    }
}

fn bouton(ui: &mut Ui, theme: &Theme, icone: Icone, actif: bool, enfonce: bool, aide: &str) -> Response {
    bouton_icone(ui, theme, BOUTON, icone, actif, enfonce, aide)
}

/// Bouton à icône de `taille` points (le ruban : [`BOUTON`] ; la barre des notes rapides, plus
/// basse, le sien) : fond enfoncé ou survolé, icône grisée et infobulle « indisponible ici »
/// quand il est inactif.
pub(super) fn bouton_icone(
    ui: &mut Ui,
    theme: &Theme,
    taille: egui::Vec2,
    icone: Icone,
    actif: bool,
    enfonce: bool,
    aide: &str,
) -> Response {
    let sens = if actif { Sense::click() } else { Sense::hover() };
    let (rect, reponse) = ui.allocate_exact_size(taille, sens);
    let reponse = reponse_aidee(reponse, actif, aide);
    let (fond, couleur) = teintes(theme, actif, enfonce, reponse.hovered());
    if let Some(fond) = fond {
        ui.painter().rect_filled(rect, CornerRadius::same(5), fond);
    }
    peindre(ui, rect, icone, couleur, actif);
    reponse
}

/// Bouton à libellé (Coller, Tableau…), avec une petite icône devant.
fn bouton_texte(
    ui: &mut Ui,
    theme: &Theme,
    icone: Option<Icone>,
    texte: &str,
    actif: bool,
    aide: &str,
) -> Response {
    let police = FontId::proportional(13.0);
    let galley = ui.painter().layout_no_wrap(texte.to_owned(), police, theme.texte);
    let avant = if icone.is_some() { 22.0 } else { 0.0 };
    let largeur = 10.0 + avant + galley.size().x + 10.0;
    let sens = if actif { Sense::click() } else { Sense::hover() };
    let (rect, reponse) = ui.allocate_exact_size(vec2(largeur, BOUTON.y), sens);
    let reponse = reponse_aidee(reponse, actif, aide);
    let (fond, couleur) = teintes(theme, actif, false, reponse.hovered());
    if let Some(fond) = fond {
        ui.painter().rect_filled(rect, CornerRadius::same(5), fond);
    }
    if let Some(icone) = icone {
        let place = Rect::from_center_size(pos2(rect.left() + 8.0 + 9.0, rect.center().y), vec2(18.0, 18.0));
        peindre(ui, place, icone, couleur, actif);
    }
    ui.painter().galley(
        pos2(
            rect.left() + 10.0 + avant,
            rect.center().y - galley.size().y / 2.0,
        ),
        galley,
        couleur,
    );
    reponse
}

/// Une lettre de démonstration (G, I, S…) au centre de `rect`.
fn lettre(
    ui: &Ui,
    centre: Pos2,
    texte: &str,
    taille: f32,
    couleur: Color32,
    f: impl FnOnce(&mut TextFormat),
) -> Rect {
    let mut format = TextFormat {
        font_id: FontId::new(taille, FontFamily::Proportional),
        color: couleur,
        ..Default::default()
    };
    f(&mut format);
    let mut job = LayoutJob::default();
    job.append(texte, 0.0, format);
    let galley = ui.fonts(|f| f.layout_job(job));
    let coin = centre - galley.size() / 2.0;
    let r = Rect::from_min_size(coin, galley.size());
    ui.painter().galley(coin, galley, couleur);
    r
}

pub(super) fn peindre(ui: &Ui, rect: Rect, icone: Icone, couleur: Color32, actif: bool) {
    let p = ui.painter();
    let c = rect.center();
    let t = Stroke::new(1.4_f32, couleur);
    match icone {
        Icone::Gras => {
            // Pas de gras dans la police proportionnelle d'egui : second passage décalé.
            lettre(ui, c, "G", 15.0, couleur, |_| {});
            lettre(ui, c + vec2(0.9, 0.0), "G", 15.0, couleur, |_| {});
        }
        Icone::Italique => {
            lettre(ui, c, "I", 15.0, couleur, |f| f.italics = true);
        }
        Icone::Souligne => {
            lettre(ui, c, "S", 15.0, couleur, |f| {
                f.underline = Stroke::new(1.2_f32, couleur)
            });
        }
        Icone::Barre => {
            lettre(ui, c, "ab", 14.0, couleur, |f| {
                f.strikethrough = Stroke::new(1.2_f32, couleur);
            });
        }
        Icone::Exposant | Icone::Indice => {
            let x = lettre(ui, c - vec2(3.0, 0.0), "x", 15.0, couleur, |_| {});
            let dy = if icone == Icone::Exposant { -4.0 } else { 4.0 };
            lettre(ui, pos2(x.right() + 3.0, c.y + dy), "2", 9.0, couleur, |_| {});
        }
        Icone::Couleur(teinte) => {
            lettre(ui, c - vec2(0.0, 2.0), "A", 15.0, couleur, |_| {});
            let barre = Rect::from_center_size(pos2(c.x, rect.bottom() - 5.0), vec2(16.0, 3.0));
            p.rect_filled(barre, CornerRadius::ZERO, if actif { teinte } else { couleur });
        }
        Icone::Surligneur(teinte) => {
            // Feutre incliné au-dessus d'un trait de sa couleur.
            let pointe = pos2(c.x - 3.0, c.y + 3.0);
            let corps = [
                pointe,
                pos2(c.x + 4.0, c.y - 6.0),
                pos2(c.x + 7.0, c.y - 3.5),
                pos2(c.x, c.y + 5.0),
            ];
            p.add(egui::Shape::closed_line(corps.to_vec(), t));
            let barre = Rect::from_center_size(pos2(c.x, rect.bottom() - 5.0), vec2(16.0, 3.0));
            p.rect_filled(barre, CornerRadius::ZERO, if actif { teinte } else { couleur });
        }
        Icone::Effacer => {
            lettre(ui, c - vec2(3.0, 1.0), "A", 14.0, couleur, |_| {});
            // Gomme en bas à droite.
            let g = Rect::from_center_size(pos2(c.x + 6.0, c.y + 5.0), vec2(7.0, 5.0));
            p.rect_stroke(g, CornerRadius::same(1), t, StrokeKind::Middle);
        }
        Icone::Puces | Icone::Numeros => {
            for (i, dy) in [-5.0_f32, 0.0, 5.0].into_iter().enumerate() {
                let y = c.y + dy;
                if icone == Icone::Puces {
                    p.circle_filled(pos2(c.x - 6.0, y), 1.6, couleur);
                } else {
                    p.text(
                        pos2(c.x - 6.0, y),
                        egui::Align2::CENTER_CENTER,
                        (i + 1).to_string(),
                        FontId::proportional(7.5),
                        couleur,
                    );
                }
                let fin = if i == 2 { 4.0 } else { 7.0 };
                p.line_segment([pos2(c.x - 2.0, y), pos2(c.x + fin, y)], t);
            }
        }
        Icone::Aligner(a) => {
            for (i, dy) in [-6.0_f32, -2.0, 2.0, 6.0].into_iter().enumerate() {
                let courte = i % 2 == 1;
                let (g, d) = match a {
                    _ if !courte => (-7.0, 7.0),
                    None => (-7.0, 2.0),
                    Some(Alignement::Centre) => (-4.0, 4.0),
                    Some(Alignement::Droite) => (-2.0, 7.0),
                    Some(Alignement::Justifie) => (-7.0, 7.0),
                };
                p.line_segment([pos2(c.x + g, c.y + dy), pos2(c.x + d, c.y + dy)], t);
            }
        }
        Icone::Coller => {
            let planche = Rect::from_center_size(c + vec2(0.0, 1.0), vec2(11.0, 13.0));
            p.rect_stroke(planche, CornerRadius::same(2), t, StrokeKind::Middle);
            let pince = Rect::from_center_size(pos2(c.x, planche.top()), vec2(5.0, 3.0));
            p.rect_filled(pince, CornerRadius::same(1), couleur);
        }
        Icone::Couper => {
            for dx in [-3.5_f32, 3.5] {
                p.circle_stroke(pos2(c.x + dx, c.y + 4.0), 2.3, t);
            }
            p.line_segment([pos2(c.x - 2.0, c.y + 2.0), pos2(c.x + 3.5, c.y - 7.0)], t);
            p.line_segment([pos2(c.x + 2.0, c.y + 2.0), pos2(c.x - 3.5, c.y - 7.0)], t);
        }
        Icone::Copier => {
            let arriere = Rect::from_center_size(c + vec2(-2.0, -2.0), vec2(9.0, 11.0));
            let avant = Rect::from_center_size(c + vec2(2.0, 2.0), vec2(9.0, 11.0));
            p.rect_stroke(arriere, CornerRadius::same(1), t, StrokeKind::Middle);
            p.rect_stroke(avant, CornerRadius::same(1), t, StrokeKind::Middle);
        }
        Icone::Annuler | Icone::Retablir => {
            let sens = if icone == Icone::Annuler { 1.0 } else { -1.0 };
            let centre = c + vec2(0.0, 2.0);
            let points: Vec<Pos2> = (0..=12)
                .map(|k| {
                    let angle = std::f32::consts::PI * (1.0 + k as f32 / 12.0);
                    pos2(centre.x + sens * 5.5 * angle.cos(), centre.y + 5.5 * angle.sin())
                })
                .collect();
            let bout = points[0];
            p.add(egui::Shape::line(points, t));
            p.line_segment([bout, bout + vec2(-3.0 * sens, -3.0)], t);
            p.line_segment([bout, bout + vec2(3.0 * sens, -3.0)], t);
        }
        Icone::Tableau => {
            let cadre = Rect::from_center_size(c, vec2(14.0, 11.0));
            p.rect_stroke(cadre, CornerRadius::same(1), t, StrokeKind::Middle);
            p.hline(cadre.x_range(), cadre.top() + 4.0, t);
            p.vline(c.x, cadre.y_range(), t);
        }
        Icone::Image => {
            let cadre = Rect::from_center_size(c, vec2(14.0, 11.0));
            p.rect_stroke(cadre, CornerRadius::same(1), t, StrokeKind::Middle);
            p.circle_filled(pos2(cadre.right() - 3.5, cadre.top() + 3.0), 1.5, couleur);
            let montagne = vec![
                pos2(cadre.left() + 1.0, cadre.bottom() - 1.0),
                pos2(cadre.left() + 5.0, cadre.top() + 4.5),
                pos2(cadre.left() + 9.0, cadre.bottom() - 1.0),
            ];
            p.add(egui::Shape::line(montagne, t));
        }
        Icone::Lien => {
            for dx in [-3.5_f32, 3.5] {
                let maillon = Rect::from_center_size(pos2(c.x + dx, c.y), vec2(9.0, 6.0));
                p.rect_stroke(maillon, CornerRadius::same(3), t, StrokeKind::Middle);
            }
        }
        Icone::Date => {
            let cadre = Rect::from_center_size(c + vec2(0.0, 1.0), vec2(13.0, 12.0));
            p.rect_stroke(cadre, CornerRadius::same(2), t, StrokeKind::Middle);
            p.hline(cadre.x_range(), cadre.top() + 3.5, t);
            for dx in [-3.0_f32, 3.0] {
                p.vline(c.x + dx, (cadre.top() - 2.0)..=(cadre.top() + 1.0), t);
            }
        }
        Icone::Debordement => {
            // Deux chevrons peints (aucun glyphe à chercher dans les polices, D-052).
            for dx in [-3.0_f32, 2.0] {
                let x = c.x + dx;
                let chevron = vec![
                    pos2(x - 2.0, c.y - 4.0),
                    pos2(x + 2.0, c.y),
                    pos2(x - 2.0, c.y + 4.0),
                ];
                p.add(egui::Shape::line(chevron, t));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mode::Mode;
    use crate::theme::Prereglage;
    use egui::{RawInput, Rect, pos2, vec2};
    use note36_core::lignes::{Document, Position};
    use note36_core::modele::{Block, BlockType, StyleSpan};

    fn theme() -> Theme {
        Prereglage::Sombre.theme(Mode::Complete)
    }

    fn redaction(textes: &[&str]) -> Redaction {
        let blocs = textes
            .iter()
            .map(|t| Block {
                text: (*t).to_owned(),
                ..Block::default()
            })
            .collect();
        Redaction::en_page(
            Document::depuis_blocs(blocs),
            super::super::vue_page::EnTete::default(),
        )
    }

    fn selectionner(r: &mut Redaction, a: Position, b: Position) {
        r.edition.selectionner_plage(a, b);
    }

    #[test]
    fn etat_d_apres_la_selection() {
        let mut gras = StyleSpan::nouvelle(0, 4);
        gras.bold = true;
        gras.taille_pt = Some(18);
        gras.color_index = Some(5);
        gras.highlight = Some(10);
        let doc = Document::depuis_blocs(vec![Block {
            text: "Mots en gras".into(),
            spans: vec![gras],
            alignement: Some("CENTRE".into()),
            ..Block::default()
        }]);
        let mut r = Redaction::en_page(doc, super::super::vue_page::EnTete::default());
        selectionner(&mut r, Position::new(0, 0), Position::new(0, 4));
        let e = r.etat_ruban();
        assert!(e.actif && e.mise_en_forme && e.selection && e.gras && !e.italique);
        assert_eq!((e.taille, e.couleur, e.surligneur), (Some(18), Some(5), Some(10)));
        assert_eq!(e.alignement, Some(Alignement::Centre));
        // Sélection à moitié grasse : le bouton n'est pas enfoncé.
        selectionner(&mut r, Position::new(0, 2), Position::new(0, 7));
        assert!(!r.etat_ruban().gras);
        // Curseur au bout du mot gras : la portion qui le touche donne la taille.
        r.edition.ancre = None;
        r.edition.curseur = Position::new(0, 4);
        assert_eq!(r.etat_ruban().taille, Some(18));
        assert!(!r.etat_ruban().selection);
    }

    #[test]
    fn taille_couleur_surligneur_et_effacement() {
        let ctx = Context::default();
        let mut r = redaction(&["un deux trois"]);
        selectionner(&mut r, Position::new(0, 3), Position::new(0, 7));
        r.agir_ruban(&ctx, ActionRuban::Taille(Some(24)), 1.0);
        r.agir_ruban(&ctx, ActionRuban::Couleur(Some(3)), 2.0);
        r.agir_ruban(&ctx, ActionRuban::Surligneur(Some(10)), 3.0);
        let s = r.edition.doc.blocs()[0].spans.clone();
        assert_eq!(s.len(), 1);
        assert_eq!((s[0].start, s[0].end), (3, 7));
        assert_eq!(
            (s[0].taille_pt, s[0].color_index, s[0].highlight),
            (Some(24), Some(3), Some(10))
        );
        assert_eq!(
            r.edition.selection(),
            Some((Position::new(0, 3), Position::new(0, 7)))
        );
        // « Automatique » / « Aucun ».
        r.agir_ruban(&ctx, ActionRuban::Taille(None), 4.0);
        r.agir_ruban(&ctx, ActionRuban::Couleur(None), 5.0);
        let s = r.edition.doc.blocs()[0].spans.clone();
        assert_eq!(
            (s[0].taille_pt, s[0].color_index, s[0].highlight),
            (None, None, Some(10))
        );
        // Effacer sans sélection : seulement la portion sous le curseur.
        selectionner(&mut r, Position::new(0, 0), Position::new(0, 2));
        r.agir_ruban(&ctx, ActionRuban::Commune(Action::Basculer(Attribut::Gras)), 5.5);
        r.edition.ancre = None;
        r.edition.curseur = Position::new(0, 5);
        assert!(r.etat_ruban().effacer);
        r.agir_ruban(&ctx, ActionRuban::EffacerMiseEnForme, 6.0);
        let s = &r.edition.doc.blocs()[0].spans;
        assert_eq!(s.len(), 1, "le gras de « un » reste : {s:?}");
        assert!(s[0].bold);
        // Un retour en arrière par étape.
        assert!(r.edition.annuler());
        assert_eq!(r.edition.doc.blocs()[0].spans.len(), 2);
        // Plus rien sous le curseur : le bouton se grise.
        r.edition.curseur = Position::new(0, 10);
        assert!(!r.etat_ruban().effacer);
    }

    #[test]
    fn paragraphe_numeros_alignement_et_tableau() {
        let ctx = Context::default();
        let mut r = redaction(&["un\ndeux\ntrois"]);
        r.edition.curseur = Position::new(1, 0);
        r.agir_ruban(&ctx, ActionRuban::Numeros, 1.0);
        let blocs = r.edition.doc.blocs();
        assert_eq!(blocs.len(), 3);
        assert_eq!(blocs[1].genre, BlockType::Numbered);
        assert!(r.etat_ruban().numeros);
        r.agir_ruban(&ctx, ActionRuban::Aligner(Some(Alignement::Droite)), 2.0);
        assert_eq!(r.edition.doc.blocs()[1].alignement.as_deref(), Some("DROITE"));
        assert_eq!(r.etat_ruban().alignement, Some(Alignement::Droite));
        r.agir_ruban(&ctx, ActionRuban::Aligner(None), 3.0);
        assert_eq!(r.edition.doc.blocs()[1].alignement, None);
        // Tableau 3 × 4 sans en-tête, à la ligne du curseur.
        r.edition.curseur = Position::new(2, 5);
        r.agir_ruban(
            &ctx,
            ActionRuban::Tableau {
                lignes: 3,
                colonnes: 4,
                entete: false,
            },
            4.0,
        );
        let table = r
            .edition
            .doc
            .blocs()
            .iter()
            .find_map(|b| b.table.clone())
            .unwrap_or_default();
        assert_eq!(
            (table.nb_lignes(), table.nb_colonnes(), table.header_row),
            (3, 4, false)
        );
        // Sur la ligne du tableau, hors saisie, la mise en forme de caractère est grisée…
        let n = r.edition.curseur.ligne;
        assert!(r.edition.tableau(n).is_some());
        r.cellule = None;
        let e = r.etat_ruban();
        assert!(!e.mise_en_forme && !e.tableau);
        // … et une cellule en saisie la reçoit (FR-061).
        r.ouvrir_cellule(n, 0, 0);
        let e = r.etat_ruban();
        assert!(e.mise_en_forme && !e.tableau);
    }

    /// Image du ruban dans un contexte sans fenêtre ; rend l'action et les formes peintes.
    fn dessiner(ctx: &Context, etat: &EtatRuban, evenements: Vec<egui::Event>) -> Option<ActionRuban> {
        let mut action = None;
        let _ = ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1200.0, 300.0))),
                events: evenements,
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default()
                    .frame(egui::Frame::NONE)
                    .show(ctx, |ui| action = afficher(ui, &theme(), etat));
            },
        );
        action
    }

    #[test]
    fn un_clic_sur_le_ruban_rend_son_action_et_rien_quand_il_est_grise() {
        let clic = |x: f32, y: f32| {
            let p = pos2(x, y);
            vec![
                egui::Event::PointerMoved(p),
                egui::Event::PointerButton {
                    pos: p,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: Default::default(),
                },
                egui::Event::PointerButton {
                    pos: p,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: Default::default(),
                },
            ]
        };
        let etat = EtatRuban {
            actif: true,
            mise_en_forme: true,
            selection: true,
            ..Default::default()
        };
        // « Coller » est le premier bouton, en haut à gauche.
        let ctx = Context::default();
        dessiner(&ctx, &etat, vec![]);
        let (x, y) = (14.0 + 20.0, 6.0 + BOUTON.y / 2.0);
        let mut action = None;
        for evenement in clic(x, y) {
            action = action.or(dessiner(&ctx, &etat, vec![evenement]));
        }
        assert_eq!(action, Some(ActionRuban::Commune(Action::Coller)));
        // Grisé : aucun clic ne passe.
        let ctx = Context::default();
        let grise = EtatRuban::default();
        let _ = ctx.run(RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| afficher_grise(ui, &theme()));
        });
        let mut action = None;
        for evenement in clic(x, y) {
            action = action.or(dessiner(&ctx, &grise, vec![evenement]));
        }
        assert_eq!(action, None);
    }

    #[test]
    fn noms_des_teintes_et_tailles() {
        assert_eq!(NOMS_TEINTES.len(), PALETTE.len());
        assert_eq!(libelle_taille(None), "Automatique");
        assert_eq!(libelle_taille(Some(12)), "12 pt");
        assert_eq!(TAILLES_POINTS.first(), Some(&8));
    }
}
