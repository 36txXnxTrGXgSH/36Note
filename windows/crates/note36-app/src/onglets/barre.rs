//! Dessin des onglets dans la zone centrale de la barre de titre (FR-030, maquette) : onglets
//! de 26 px, 140 px de large rétrécis jusqu'à 80 px puis défilement par flèches ‹ › et molette ;
//! coins supérieurs arrondis de 6 px ; « + » juste après le dernier onglet (ou après la flèche ›
//! quand ils défilent) et liste ▾ au bout de la barre, avec entre les deux un vide où la fenêtre
//! se déplace (FR-133). Un onglet glissé flotte sous la souris, les autres s'écartent en douceur
//! ([`super::glisser`]).
//!
//! Le dessin ne décide de rien : il rend des [`ActionOnglet`] que la session applique.

use egui::text::{LayoutJob, TextFormat};
use egui::{
    Align2, Area, CornerRadius, CursorIcon, FontId, Frame, Id, Order, Painter, PointerButton, Rect, Sense,
    Stroke, Ui, pos2, vec2,
};

use super::glisser;
use super::{EtatEnregistrement, Onglet};
use crate::theme::Theme;

/// Hauteur d'un onglet.
pub const HAUTEUR: f32 = 26.0;
/// Largeur d'un onglet quand la place suffit.
pub const LARGEUR: f32 = 140.0;
/// Largeur en dessous de laquelle les onglets ne rétrécissent plus (défilement).
pub const LARGEUR_MIN: f32 = 80.0;
/// Rayon des coins supérieurs.
pub const ARRONDI: u8 = 6;
/// Diamètre du point « écriture en attente ».
pub const POINT: f32 = 6.0;
/// Côté des boutons « + », liste (flèche peinte), « ‹ », « › ».
pub const BOUTON: f32 = 24.0;
/// Largeur des flèches ‹ ›.
const FLECHE: f32 = BOUTON * 0.75;
/// Vide toujours gardé entre « + » et « ▾ » : la fenêtre s'y déplace et s'y agrandit d'un
/// double-clic (FR-133).
pub const ESPACE_DEPLACEMENT: f32 = 32.0;
/// Croix de l'onglet actif.
const CROIX: f32 = crate::icones::COTE_CROIX;
/// Infobulle de la croix de l'onglet actif (raccourci du menu Fichier).
pub const INFOBULLE_FERMER: &str = "Fermer l’onglet (Ctrl+W)";
/// Écart entre deux onglets.
const ECART: f32 = 1.0;
/// Titre affiché d'une note sans première ligne.
pub const SANS_TITRE: &str = "Sans titre";
/// Bande près des bords des onglets qui défilent où l'onglet glissé fait défiler (points).
const BORD_DEFILEMENT: f32 = 14.0;
/// Défilement par image quand l'onglet glissé touche un bord (points).
const PAS_DEFILEMENT: f32 = 6.0;

/// Ce que l'utilisateur a demandé à la barre d'onglets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ActionOnglet {
    Activer(usize),
    Fermer(usize),
    /// « + » : nouvelle note rapide.
    Nouvelle,
    /// Glisser-déposer : déplacer l'onglet `de` à la place `vers`.
    Deplacer {
        de: usize,
        vers: usize,
    },
    /// Choisie dans la liste ▾ : ouvrir ou activer cette note.
    Ouvrir(String),
}

/// Une ligne de la liste ▾.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResumeNote {
    pub id: String,
    pub titre: String,
    /// `updatedAt`, en millisecondes.
    pub modifie_le: i64,
    pub protege: bool,
}

/// État de la barre gardé d'une image à l'autre.
#[derive(Clone, Debug, Default)]
pub struct EtatBarre {
    /// Décalage des onglets quand ils débordent (points, ≥ 0).
    pub defilement: f32,
    pub liste_ouverte: bool,
    /// Texte du champ de recherche de la liste.
    pub recherche: String,
    /// Ids trouvés pour `recherche` (fournis par la session) ; `None` : toute la liste.
    pub resultats: Option<Vec<String>>,
    /// Onglet en cours de glisser.
    glisse: Option<Glisser>,
}

impl EtatBarre {
    #[cfg(test)]
    /// Pendant un glisser : l'onglet saisi et la place qu'il vise (l'ordre enregistré, lui, ne
    /// change qu'au lâcher).
    pub fn glisser_en_cours(&self) -> Option<(usize, usize)> {
        self.glisse.as_ref().map(|g| (g.de, g.vers))
    }
}

/// Un glisser d'onglet en cours (FR-133).
#[derive(Clone, Debug)]
struct Glisser {
    /// Note de l'onglet saisi (le glisser s'arrête si elle n'est plus au rang `de`).
    id: String,
    de: usize,
    /// Écart entre le pointeur et le bord gauche de l'onglet au moment de la saisie.
    saisie: f32,
    vers: usize,
}

/// Où se placent les éléments de la barre pour `n` onglets dans `zone`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Disposition {
    /// Largeur d'un onglet.
    pub largeur: f32,
    /// Les onglets débordent : flèches ‹ › et défilement.
    pub defile: bool,
    /// Bande où les onglets se montrent (entre les flèches quand ils défilent).
    pub visible: Rect,
    /// Flèches ‹ et › (seulement quand ils défilent).
    pub fleches: Option<(Rect, Rect)>,
    /// « + » : juste après le dernier onglet, ou après la flèche › quand ils défilent.
    pub plus: Rect,
    /// Liste ▾ : au bout de la barre.
    pub liste: Rect,
}

/// Disposition de la barre (FR-133) : onglets à gauche, « + » collé au dernier, « ▾ » au bout,
/// et au moins [`ESPACE_DEPLACEMENT`] de vide entre les deux.
pub fn disposition(n: usize, zone: Rect) -> Disposition {
    let haut = zone.center().y - BOUTON / 2.0;
    let liste = Rect::from_min_size(pos2(zone.right() - BOUTON, haut), vec2(BOUTON, BOUTON));
    // Les onglets (et leurs flèches) s'arrêtent avant « + » et le vide gardé devant « ▾ ».
    let fin = (liste.left() - ESPACE_DEPLACEMENT - BOUTON - 2.0).max(zone.left());
    let (largeur, defile) = largeur_onglets(n, fin - zone.left());
    let bas = |gauche: f32, droite: f32| {
        Rect::from_min_max(pos2(gauche, zone.top()), pos2(droite.max(gauche), zone.bottom()))
    };
    if defile {
        let gauche = Rect::from_min_size(pos2(zone.left(), haut), vec2(FLECHE, BOUTON));
        let droite = Rect::from_min_size(
            pos2((fin - FLECHE).max(gauche.right()), haut),
            vec2(FLECHE, BOUTON),
        );
        Disposition {
            largeur,
            defile,
            visible: bas(gauche.right() + 2.0, droite.left() - 2.0),
            fleches: Some((gauche, droite)),
            plus: Rect::from_min_size(pos2(droite.right() + 2.0, haut), vec2(BOUTON, BOUTON)),
            liste,
        }
    } else {
        let total = if n == 0 {
            0.0
        } else {
            n as f32 * (largeur + ECART) - ECART
        };
        let fin_onglets = zone.left() + total;
        Disposition {
            largeur,
            defile,
            visible: bas(zone.left(), fin_onglets),
            fleches: None,
            plus: Rect::from_min_size(pos2(fin_onglets + 2.0, haut), vec2(BOUTON, BOUTON)),
            liste,
        }
    }
}

/// Largeur d'un onglet pour `n` onglets dans `place` points, et s'il faut défiler.
pub fn largeur_onglets(n: usize, place: f32) -> (f32, bool) {
    if n == 0 {
        return (LARGEUR, false);
    }
    let par_onglet = (place - ECART * (n as f32 - 1.0)) / n as f32;
    if par_onglet >= LARGEUR {
        (LARGEUR, false)
    } else if par_onglet >= LARGEUR_MIN {
        (par_onglet.floor(), false)
    } else {
        (LARGEUR_MIN, true)
    }
}

/// Texte d'un onglet : « 🔒 » devant une note protégée, « Sans titre » (en italique) pour une
/// note sans première ligne. Rend aussi s'il faut l'italique.
pub fn libelle(titre: &str, protege: bool) -> (String, bool) {
    let (base, italique) = if titre.trim().is_empty() {
        (SANS_TITRE, true)
    } else {
        (titre, false)
    };
    (
        if protege {
            format!("🔒 {base}")
        } else {
            base.to_owned()
        },
        italique,
    )
}

/// Date courte d'une ligne de la liste (jour civil UTC) : « 17/12/2026 ».
pub fn date_courte(ms: i64) -> String {
    let (annee, mois, jour) = note36_core::dates::date_civile(ms.div_euclid(86_400_000));
    format!("{jour:02}/{mois:02}/{annee}")
}

/// Dessine les onglets dans `ui` (la zone centrale de la barre de titre) et rend les actions.
/// `etat_enregistrement(id)` dit si le point d'écriture en attente est montré (FR-039).
pub fn afficher<T>(
    ui: &mut Ui,
    onglets: &[Onglet<T>],
    actif: Option<usize>,
    liste: &[ResumeNote],
    etat: &mut EtatBarre,
    theme: &Theme,
    etat_enregistrement: &dyn Fn(&str) -> EtatEnregistrement,
) -> Vec<ActionOnglet> {
    let mut actions = Vec::new();
    let zone = ui.max_rect();
    let bas = zone.bottom();
    let n = onglets.len();
    let d = disposition(n, zone);
    let pas = d.largeur + ECART;

    if let Some((gauche, droite)) = d.fleches {
        if bouton(ui, gauche, "‹", "Onglets précédents", theme) {
            etat.defilement -= pas;
        }
        if bouton(ui, droite, "›", "Onglets suivants", theme) {
            etat.defilement += pas;
        }
    }
    let visible = d.visible;
    let total = n as f32 * pas - ECART;
    let defilement_max = (total - visible.width()).max(0.0);
    // Molette sur les onglets.
    if d.defile && ui.rect_contains_pointer(visible) {
        let molette = ui.input(|i| i.smooth_scroll_delta);
        etat.defilement -= molette.x + molette.y;
    }

    // Glisser en cours (FR-133) : arrêté si l'onglet a changé de rang ou s'est fermé, annulé
    // par Échap ou la perte du focus ; l'onglet flotte sous le pointeur, borné à la bande des
    // onglets.
    if etat
        .glisse
        .as_ref()
        .is_some_and(|g| onglets.get(g.de).is_none_or(|o| o.id != g.id))
    {
        etat.glisse = None;
    }
    if etat.glisse.is_some() && (glisser::echap(ui) || glisser::fenetre_quittee(ui)) {
        etat.glisse = None;
    }
    let pointeur = ui.input(|i| i.pointer.latest_pos());
    let mut flottant = None;
    if let Some(g) = etat.glisse.as_mut()
        && let Some(p) = pointeur
    {
        if d.defile {
            if p.x < visible.left() + BORD_DEFILEMENT {
                etat.defilement -= PAS_DEFILEMENT;
                ui.ctx().request_repaint();
            } else if p.x > visible.right() - BORD_DEFILEMENT {
                etat.defilement += PAS_DEFILEMENT;
                ui.ctx().request_repaint();
            }
        }
        etat.defilement = etat.defilement.clamp(0.0, defilement_max);
        let x = (p.x - g.saisie).clamp(visible.left(), (visible.right() - d.largeur).max(visible.left()));
        let centre = x + d.largeur / 2.0 - visible.left() + etat.defilement;
        g.vers = ((centre / pas).floor().max(0.0) as usize).min(n.saturating_sub(1));
        flottant = Some(Rect::from_min_size(
            pos2(x, bas - HAUTEUR - glisser::ELEVATION),
            vec2(d.largeur, HAUTEUR),
        ));
    }
    etat.defilement = etat.defilement.clamp(0.0, defilement_max);
    let ordre = match &etat.glisse {
        Some(g) => glisser::ordre_apercu(n, g.de, g.vers),
        None => (0..n).collect(),
    };

    let peintre = ui.painter_at(visible);
    for (place, &i) in ordre.iter().enumerate() {
        let onglet = &onglets[i];
        let saisi = etat.glisse.as_ref().is_some_and(|g| g.de == i);
        // Place animée (en rangs, pas en points : un redimensionnement ne fait rien glisser).
        let id_place = Id::new(("onglet-place", &onglet.id));
        let cible = Rect::from_min_size(
            pos2(
                visible.left() + place as f32 * pas - etat.defilement,
                bas - HAUTEUR,
            ),
            vec2(d.largeur, HAUTEUR),
        );
        let (rect, zone_clic, peintre_onglet) = match flottant.filter(|_| saisi) {
            Some(f) => {
                // Le rang flottant est noté : au lâcher, l'onglet se pose en partant de là.
                let rang = (f.left() - visible.left() + etat.defilement) / pas;
                glisser::anime(ui.ctx(), id_place, rang, false);
                let p = glisser::peintre_flottant(ui.ctx());
                glisser::ombre(ui.ctx(), &p, f, coins());
                (f, f, p)
            }
            None => {
                let rang = glisser::anime(ui.ctx(), id_place, place as f32, true);
                let rect = cible.translate(vec2((rang - place as f32) * pas, 0.0));
                if !cible.intersects(visible) && !rect.intersects(visible) {
                    continue;
                }
                (rect, cible.intersect(visible), peintre.clone())
            }
        };
        let reponse = ui.interact(
            zone_clic,
            Id::new(("onglet", &onglet.id)),
            Sense::click_and_drag(),
        );
        let est_actif = actif == Some(i);
        let style = Style {
            est_actif,
            saisi,
            survol: reponse.hovered(),
        };
        if peindre_onglet(
            ui,
            &peintre_onglet,
            rect,
            onglet,
            style,
            theme,
            etat_enregistrement,
        ) {
            actions.push(ActionOnglet::Fermer(i));
        }
        let texte = texte_onglet(onglet).0;
        let reponse = match onglet.expire {
            Some(e) => {
                reponse.on_hover_text(format!("{texte}\n{}", super::temporaires::libelle_expiration(e)))
            }
            None => reponse.on_hover_text(texte),
        };
        if etat.glisse.is_some() {
            // Pendant un glisser, les autres boutons ne font rien (clic du milieu = fermer).
        } else if reponse.middle_clicked() {
            actions.push(ActionOnglet::Fermer(i));
        } else if reponse.clicked_by(PointerButton::Primary) && !est_actif {
            actions.push(ActionOnglet::Activer(i));
        }
        if reponse.drag_started_by(PointerButton::Primary) && etat.glisse.is_none() {
            let origine = ui.input(|i| i.pointer.press_origin()).unwrap_or(cible.min);
            etat.glisse = Some(Glisser {
                id: onglet.id.clone(),
                de: i,
                saisie: origine.x - cible.left(),
                vers: i,
            });
        }
    }
    if etat.glisse.is_some() {
        ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
    }
    // Lâcher : l'ordre change ici seulement, et seulement dans la barre.
    if let Some(g) = etat.glisse.as_ref()
        && glisser::lache(ui)
    {
        let lache = ui.input(|i| i.pointer.interact_pos().or(i.pointer.latest_pos()));
        if glisser::lacher_dans(zone, lache) && g.vers != g.de {
            actions.push(ActionOnglet::Deplacer {
                de: g.de,
                vers: g.vers,
            });
        }
        etat.glisse = None;
    }

    if bouton(
        ui,
        d.plus,
        "+",
        &crate::menus::avec_raccourci(crate::menus::Commande::NouvelleNote),
        theme,
    ) {
        actions.push(ActionOnglet::Nouvelle);
    }
    let bascule = bouton(ui, d.liste, LISTE, "Toutes les notes rapides", theme);
    if bascule {
        etat.liste_ouverte = !etat.liste_ouverte;
    }
    if etat.liste_ouverte
        && let Some(id) = afficher_liste(ui, d.liste, liste, etat, theme, !bascule)
    {
        actions.push(ActionOnglet::Ouvrir(id));
        etat.liste_ouverte = false;
    }
    actions
}

/// Coins supérieurs arrondis d'un onglet.
fn coins() -> CornerRadius {
    CornerRadius {
        nw: ARRONDI,
        ne: ARRONDI,
        sw: 0,
        se: 0,
    }
}

/// Comment peindre un onglet.
#[derive(Clone, Copy)]
struct Style {
    est_actif: bool,
    /// Onglet flottant (FR-133) : toujours sur un fond.
    saisi: bool,
    survol: bool,
}

/// Texte d'un onglet (« ⏳ » devant une note temporaire, FR-044) et s'il est en italique.
fn texte_onglet<T>(onglet: &Onglet<T>) -> (String, bool) {
    let (texte, italique) = libelle(&onglet.titre, onglet.protege);
    if onglet.expire.is_some() {
        (format!("⏳ {texte}"), italique)
    } else {
        (texte, italique)
    }
}

/// Peint un onglet dans `rect` : fond, croix (onglet actif), point d'écriture en attente, titre.
/// Rend vrai si la croix a été cliquée.
fn peindre_onglet<T>(
    ui: &mut Ui,
    peintre: &Painter,
    rect: Rect,
    onglet: &Onglet<T>,
    style: Style,
    theme: &Theme,
    etat_enregistrement: &dyn Fn(&str) -> EtatEnregistrement,
) -> bool {
    let Style {
        est_actif,
        saisi,
        survol,
    } = style;
    let mut ferme = false;
    if est_actif || saisi {
        peintre.rect_filled(rect, coins(), theme.onglet_actif);
    } else if survol {
        peintre.rect_filled(rect, coins(), theme.survol);
    }
    // Croix (onglet actif seulement) et point d'écriture en attente.
    let mut droite_texte = rect.right() - 8.0;
    if est_actif {
        let croix = Rect::from_center_size(
            pos2(rect.right() - 6.0 - CROIX / 2.0, rect.center().y),
            vec2(CROIX, CROIX),
        );
        let r = ui.interact(
            croix.intersect(peintre.clip_rect()),
            Id::new(("onglet-croix", &onglet.id)),
            Sense::click(),
        );
        // Croix peinte (FR-125) : le glyphe manque à la police et faisait un carré.
        crate::icones::peindre_bouton_croix(peintre, croix, r.hovered(), theme);
        if r.on_hover_text(INFOBULLE_FERMER).clicked() {
            ferme = true;
        }
        droite_texte = croix.left() - 2.0;
    }
    if etat_enregistrement(&onglet.id).point() {
        let centre = pos2(droite_texte - POINT / 2.0, rect.center().y);
        peintre.circle_filled(centre, POINT / 2.0, theme.accent);
        droite_texte -= POINT + 4.0;
    }
    let (texte, italique) = texte_onglet(onglet);
    // `ongletActif` est le **fond** de l'onglet actif (comme l'aperçu de l'écran Couleurs) :
    // son texte y était peint de la même couleur, donc invisible (FR-121).
    let couleur = if est_actif || saisi {
        theme.texte
    } else {
        theme.onglet_inactif_texte
    };
    let largeur_texte = (droite_texte - rect.left() - 10.0).max(1.0);
    let mut travail = LayoutJob::single_section(
        texte,
        TextFormat {
            font_id: FontId::proportional(12.5),
            color: couleur,
            italics: italique,
            ..TextFormat::default()
        },
    );
    travail.wrap.max_width = largeur_texte;
    travail.wrap.max_rows = 1;
    travail.wrap.break_anywhere = true;
    travail.wrap.overflow_character = Some('…');
    let galee = ui.fonts(|f| f.layout_job(travail));
    let position = pos2(rect.left() + 10.0, rect.center().y - galee.size().y / 2.0);
    peintre.galley(position, galee.clone(), couleur);
    if est_actif {
        // Gras simulé (la police intégrée n'a pas de graisse) : le texte redoublé d'un
        // demi-point.
        peintre.galley(position + vec2(0.5, 0.0), galee, couleur);
    }
    ferme
}

/// Nom du bouton de la liste des notes : sa flèche est peinte (FR-127), « ▾ » manquant à la
/// police de l'interface (carré à l'écran).
const LISTE: &str = "liste";

/// Bouton de la barre : `glyphe` écrit au centre, sauf [`LISTE`] dont la flèche est peinte.
fn bouton(ui: &mut Ui, rect: Rect, glyphe: &str, infobulle: &str, theme: &Theme) -> bool {
    let reponse = ui.interact(rect, Id::new(("barre-onglets", glyphe)), Sense::click());
    if reponse.hovered() {
        ui.painter().rect_filled(rect, 4.0, theme.survol);
    }
    if glyphe == LISTE {
        crate::icones::fleche(
            ui.painter(),
            rect.center(),
            crate::icones::Sens::Bas,
            theme.texte_secondaire,
        );
    } else {
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            glyphe,
            FontId::proportional(15.0),
            theme.texte_secondaire,
        );
    }
    reponse.on_hover_text(infobulle).clicked()
}

/// Liste ▾ : champ de recherche puis notes rapides (titre, date). Rend la note choisie. Un clic
/// ailleurs la ferme (sauf à l'image où le bouton ▾ vient de l'ouvrir).
fn afficher_liste(
    ui: &mut Ui,
    ancre: Rect,
    liste: &[ResumeNote],
    etat: &mut EtatBarre,
    theme: &Theme,
    fermer_si_ailleurs: bool,
) -> Option<String> {
    let mut choisie = None;
    let reponse = Area::new(Id::new("liste-notes-rapides"))
        .order(Order::Foreground)
        .fixed_pos(pos2(ancre.right() - 320.0, ancre.bottom() + 4.0))
        .show(ui.ctx(), |ui| {
            Frame::popup(ui.style())
                .fill(theme.fond_panneau)
                .stroke(Stroke::new(1.0_f32, theme.bordure))
                .show(ui, |ui| {
                    ui.set_width(300.0);
                    ui.add(
                        egui::TextEdit::singleline(&mut etat.recherche)
                            .hint_text("Rechercher dans les notes rapides")
                            .desired_width(f32::INFINITY),
                    )
                    .request_focus();
                    ui.separator();
                    egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                        let lignes: Vec<&ResumeNote> = match &etat.resultats {
                            Some(ids) => ids
                                .iter()
                                .filter_map(|id| liste.iter().find(|n| &n.id == id))
                                .collect(),
                            None => liste.iter().collect(),
                        };
                        if lignes.is_empty() {
                            ui.colored_label(theme.texte_attenue, "Aucune note");
                        }
                        for note in lignes {
                            let (titre, italique) = libelle(&note.titre, note.protege);
                            let mut texte = egui::RichText::new(titre).color(theme.texte);
                            if italique {
                                texte = texte.italics();
                            }
                            let r = ui
                                .horizontal(|ui| {
                                    let r = ui.add(egui::Label::new(texte).truncate().sense(Sense::click()));
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        ui.colored_label(theme.texte_attenue, date_courte(note.modifie_le));
                                    });
                                    r
                                })
                                .inner;
                            if r.clicked() {
                                choisie = Some(note.id.clone());
                            }
                        }
                    });
                });
        })
        .response;
    if fermer_si_ailleurs && reponse.clicked_elsewhere() && choisie.is_none() {
        etat.liste_ouverte = false;
    }
    choisie
}

#[cfg(test)]
mod tests_fr121 {
    use super::*;
    use crate::mode::Mode;
    use crate::onglets::{EtatEnregistrement, Onglet};
    use crate::theme::Prereglage;

    /// FR-121 : le titre de l'onglet actif se voit (texte du thème sur le fond `ongletActif`) ;
    /// il était peint de la couleur de son propre fond.
    #[test]
    fn titre_de_l_onglet_actif_visible() {
        for prereglage in [
            Prereglage::Sombre,
            Prereglage::Clair,
            Prereglage::NuitBleue,
            Prereglage::Sepia,
        ] {
            let theme = prereglage.theme(Mode::Rapide);
            let onglets = vec![
                Onglet {
                    id: "a".into(),
                    titre: "Idée cadeau".into(),
                    protege: false,
                    expire: None,
                    contenu: (),
                },
                Onglet {
                    id: "b".into(),
                    titre: "Courses".into(),
                    protege: false,
                    expire: None,
                    contenu: (),
                },
            ];
            let ctx = egui::Context::default();
            let entree = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(900.0, 40.0))),
                ..Default::default()
            };
            let mut etat = EtatBarre::default();
            let sortie = ctx.run(entree, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    afficher(ui, &onglets, Some(0), &[], &mut etat, &theme, &|_| {
                        EtatEnregistrement::Enregistre
                    });
                });
            });
            let mut couleurs = Vec::new();
            let mut fonds = Vec::new();
            let toutes: Vec<egui::Shape> = sortie.shapes.iter().map(|c| c.shape.clone()).collect();
            // FR-125 : croix peinte dans l'onglet actif, jamais le glyphe (carré à l'écran).
            assert_eq!(
                crate::icones::tests::centres_des_croix(&toutes).len(),
                1,
                "{prereglage:?}, croix de l’onglet actif"
            );
            // FR-127 : flèche de la liste des notes peinte, pointe en bas, jamais « ▾ ».
            let fleches = crate::icones::tests::fleches(&toutes);
            assert_eq!(fleches.len(), 1, "{prereglage:?}, flèche de la liste");
            let (points, couleur) = &fleches[0];
            assert!(points[2].y > points[0].y, "pointe en bas");
            assert_eq!(*couleur, theme.texte_secondaire);
            assert!(
                points[2].x > 900.0 - BOUTON - 8.0,
                "au bout de la barre, {points:?}"
            );
            for forme in sortie.shapes {
                match forme.shape {
                    egui::Shape::Text(t) if t.galley.text().contains('\u{2715}') => {
                        panic!("{prereglage:?}, glyphe de croix écrit")
                    }
                    egui::Shape::Text(t) if t.galley.text().contains('\u{25BE}') => {
                        panic!("{prereglage:?}, glyphe de flèche écrit")
                    }
                    egui::Shape::Text(t) if t.galley.text() == "Idée cadeau" => {
                        couleurs.push(t.fallback_color)
                    }
                    egui::Shape::Rect(r) => fonds.push(r.fill),
                    _ => {}
                }
            }
            assert!(!couleurs.is_empty(), "{prereglage:?}, titre peint");
            for couleur in couleurs {
                assert_eq!(couleur, theme.texte, "{prereglage:?}");
                assert!(
                    crate::theme::contraste(couleur, theme.onglet_actif) >= 4.5,
                    "{prereglage:?}, titre lisible sur le fond"
                );
            }
            assert!(
                fonds.contains(&theme.onglet_actif),
                "{prereglage:?}, fond de l’onglet actif"
            );
        }
    }
}
