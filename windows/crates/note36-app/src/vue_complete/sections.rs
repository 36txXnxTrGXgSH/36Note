//! Bandeau des onglets de sections (FR-054), au-dessus de la page : un onglet par section, bordure
//! haute de 3 points de sa couleur, l'onglet actif sur le fond de l'éditeur et en gras, passage à
//! la ligne quand ils ne tiennent pas ; « + » crée une section, juste après le dernier onglet ;
//! double-clic renomme ; menu contextuel ; une page déposée sur un onglet y est déplacée. Cadenas
//! sur une section protégée ; dans un portefeuille protégé fermé, les noms des sections sont
//! masqués et leurs menus absents (FR-111).
//!
//! Réordonner (`Item.position`, D-009) : l'onglet glissé **flotte** sous la souris, les autres
//! glissent pour lui faire place, il se pose avec une transition ; Échap ou un lâcher hors du
//! bandeau annulent ; l'ordre n'est écrit qu'au lâcher (FR-133, [`crate::onglets::glisser`]).

use std::sync::Arc;

use egui::{
    CornerRadius, CursorIcon, Galley, Id, Painter, PointerButton, Rect, RichText, Sense, Stroke, StrokeKind,
    Ui, Vec2, pos2, vec2,
};
use note36_core::arborescence::Section;

use super::panneaux::Panneau;
use super::selection::{cle_section, parent_des_pages, reordonner};
use super::{Action, BORDURE_ONGLET, Glisse, VueComplete, portefeuilles};
use crate::onglets::glisser;
use crate::theme::{Theme, palette};

/// Hauteur d'un onglet.
const HAUTEUR: f32 = 30.0;
/// Coins supérieurs arrondis d'un onglet.
const COINS: CornerRadius = CornerRadius {
    nw: 4,
    ne: 4,
    sw: 0,
    se: 0,
};
/// L'ordre déposé reste montré tant que le fil d'écriture ne l'a pas rendu, au plus ce temps
/// (secondes) : pas de retour en arrière d'une image entre le lâcher et l'écriture.
const ATTENTE_ECRITURE: f64 = 2.0;
/// Après un glisser, les onglets s'animent encore ce temps (pose de l'onglet lâché, retour
/// après une annulation).
const APRES_GLISSER: f64 = 0.3;

struct Onglet {
    cle: String,
    id: Option<String>,
    titre: String,
    couleur: i32,
    actif: bool,
    /// Protégée (cadenas) ; `masque` : rangée dans un portefeuille verrouillé, nom caché.
    protege: bool,
    masque: bool,
    /// Dossier où ranger une page déposée sur l'onglet.
    parent_des_pages: Option<String>,
}

/// Glisser d'un onglet de section en cours (FR-133), gardé dans la mémoire d'egui.
#[derive(Clone, Debug)]
struct GlisserSection {
    /// Section saisie (le glisser s'arrête si elle n'est plus au rang `de`).
    id: String,
    de: usize,
    /// Écart entre le pointeur et le coin de l'onglet au moment de la saisie.
    saisie: Vec2,
    /// Place visée dans l'ordre affiché.
    vers: usize,
}

/// Ordre déposé, pas encore rendu par le fil d'écriture.
#[derive(Clone, Debug)]
struct OrdreDepose {
    ids: Vec<String>,
    depuis: f64,
}

fn id_glisser() -> Id {
    Id::new("vc-glisser-section")
}

fn id_depose() -> Id {
    Id::new("vc-ordre-depose")
}

fn id_fin() -> Id {
    Id::new("vc-fin-glisser-section")
}

/// Pendant un glisser : rang de la section saisie et place visée (tests).
#[cfg(test)]
pub(super) fn glisser_en_cours(ctx: &egui::Context) -> Option<(usize, usize)> {
    ctx.data(|d| d.get_temp::<GlisserSection>(id_glisser()))
        .map(|g| (g.de, g.vers))
}

pub(super) fn afficher(vue: &mut VueComplete, ctx: &egui::Context, theme: &Theme) {
    let Some(p) = vue.portefeuille() else {
        return;
    };
    let onglets: Vec<Onglet> = p
        .sections
        .iter()
        .enumerate()
        .map(|(i, s)| Onglet {
            cle: cle_section(s),
            id: s.id.clone(),
            titre: if masque(vue, s) {
                super::protection::NOM_MASQUE.to_owned()
            } else {
                s.titre.clone()
            },
            couleur: s.couleur,
            actif: vue.choix.section == Some(i),
            protege: s
                .id
                .as_deref()
                .and_then(|id| vue.item(id))
                .is_some_and(|item| item.est_protege()),
            masque: masque(vue, s),
            parent_des_pages: parent_des_pages(p, s),
        })
        .collect();
    let ordre: Vec<String> = onglets.iter().filter_map(|o| o.id.clone()).collect();
    let sections_possibles = p.id.is_some();
    let n = onglets.len();
    let maintenant = ctx.input(|i| i.time);
    let mut glisse = ctx
        .data(|d| d.get_temp::<GlisserSection>(id_glisser()))
        .filter(|g| onglets.get(g.de).and_then(|o| o.id.as_deref()) == Some(g.id.as_str()));
    let mut depose = ctx
        .data(|d| d.get_temp::<OrdreDepose>(id_depose()))
        .filter(|o| o.ids != ordre && maintenant - o.depuis < ATTENTE_ECRITURE);
    let mut fin = ctx
        .data(|d| d.get_temp::<f64>(id_fin()))
        .unwrap_or(f64::NEG_INFINITY);
    let reponse = egui::TopBottomPanel::top("vc_sections")
        .frame(egui::Frame::NONE.fill(theme.fond).inner_margin(egui::Margin {
            left: 8,
            right: 8,
            top: 6,
            bottom: 0,
        }))
        .show_separator_line(false)
        .show(ctx, |ui| {
            if glisse.is_some() && (glisser::echap(ui) || glisser::fenetre_quittee(ui)) {
                glisse = None;
                fin = maintenant;
            }
            let animer = glisse.is_some() || depose.is_some() || maintenant - fin < APRES_GLISSER;
            let affiche: Vec<usize> = match (&glisse, &depose) {
                (Some(g), _) => glisser::ordre_apercu(n, g.de, g.vers),
                (None, Some(d)) => ordre_depose(&onglets, &d.ids).unwrap_or_else(|| (0..n).collect()),
                (None, None) => (0..n).collect(),
            };
            let mut places: Vec<(usize, Rect)> = Vec::with_capacity(n);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(2.0, 2.0);
                for &i in &affiche {
                    let saisi = glisse.as_ref().is_some_and(|g| g.de == i);
                    let en_cours = glisse.is_some();
                    let place = afficher_onglet(vue, ui, theme, &onglets[i], saisi, animer, en_cours);
                    if place.commence
                        && glisse.is_none()
                        && let Some(id) = &onglets[i].id
                    {
                        let origine = ui.input(|e| e.pointer.press_origin()).unwrap_or(place.rect.min);
                        glisse = Some(GlisserSection {
                            id: id.clone(),
                            de: i,
                            saisie: origine - place.rect.min,
                            vers: i,
                        });
                    }
                    places.push((i, place.rect));
                }
                let plus = ui.add_enabled(
                    sections_possibles,
                    egui::Button::new(RichText::new("+").size(15.0).color(theme.texte_secondaire))
                        .frame(false)
                        .min_size(vec2(28.0, HAUTEUR)),
                );
                let plus = if sections_possibles {
                    plus.on_hover_text("Nouvelle section")
                } else {
                    plus.on_disabled_hover_text("Les notes non classées n’ont pas de sections")
                };
                if plus.clicked() {
                    vue.actions.push(Action::NouvelleSection);
                }
            });
            let bandeau = ui.min_rect();

            // L'onglet saisi flotte au-dessus des autres ; sa place visée vaut pour l'image
            // suivante (les autres onglets s'écartent dans le sens qui la confirme).
            if let Some(g) = glisse.as_mut()
                && let Some(p) = ui.input(|i| i.pointer.latest_pos())
                && let Some(&(_, place)) = places.iter().find(|(i, _)| *i == g.de)
            {
                let rangs = places.iter().fold(Rect::NOTHING, |r, (_, o)| r.union(*o));
                let largeur = ui.max_rect();
                let coin = p - g.saisie;
                let x = coin.x.clamp(
                    largeur.left(),
                    (largeur.right() - place.width()).max(largeur.left()),
                );
                let y = coin
                    .y
                    .clamp(rangs.top(), (rangs.bottom() - place.height()).max(rangs.top()));
                let flottant = Rect::from_min_size(pos2(x, y - glisser::ELEVATION), place.size());
                let onglet = &onglets[g.de];
                // Noté sans animation : au lâcher, l'onglet se pose en partant d'ici.
                glisser::anime(ctx, id_x(onglet), flottant.left(), false);
                glisser::anime(ctx, id_y(onglet), flottant.top(), false);
                let peintre = glisser::peintre_flottant(ctx);
                glisser::ombre(ctx, &peintre, flottant, COINS);
                let galee = galee(ui, onglet, theme);
                peindre_onglet(&peintre, flottant, onglet, galee, theme.fond_edition, theme);
                let autres: Vec<Rect> = places
                    .iter()
                    .filter(|(i, _)| *i != g.de)
                    .map(|(_, r)| *r)
                    .collect();
                g.vers = glisser::place_visee(flottant.center(), &autres);
                ctx.set_cursor_icon(CursorIcon::Grabbing);
            }
            // Lâcher : l'ordre n'est écrit qu'ici, et seulement dans le bandeau.
            if let Some(g) = glisse.as_ref()
                && glisser::lache(ui)
            {
                let lache = ui.input(|i| i.pointer.interact_pos().or(i.pointer.latest_pos()));
                if glisser::lacher_dans(bandeau, lache)
                    && let Some(nouveau) = ordre_apres(&onglets, &ordre, g)
                {
                    vue.actions.push(Action::Reordonner(nouveau.clone()));
                    depose = Some(OrdreDepose {
                        ids: nouveau,
                        depuis: maintenant,
                    });
                }
                glisse = None;
                fin = maintenant;
            }
        });
    ctx.data_mut(|d| {
        match glisse {
            Some(g) => d.insert_temp(id_glisser(), g),
            None => d.remove::<GlisserSection>(id_glisser()),
        }
        match depose {
            Some(o) => d.insert_temp(id_depose(), o),
            None => d.remove::<OrdreDepose>(id_depose()),
        }
        d.insert_temp(id_fin(), fin);
    });
    vue.reperes.noter_rect(Panneau::Sections, reponse.response.rect);
}

/// Ordre des sections (ids) après le lâcher du glisser `g`, s'il change.
fn ordre_apres(onglets: &[Onglet], ordre: &[String], g: &GlisserSection) -> Option<Vec<String>> {
    let apercu: Vec<&String> = glisser::ordre_apercu(onglets.len(), g.de, g.vers)
        .into_iter()
        .filter_map(|i| onglets[i].id.as_ref())
        .collect();
    let rang = apercu.iter().position(|id| **id == g.id)?;
    reordonner(ordre, &g.id, ordre.get(rang)?)
}

/// Indices des onglets dans l'ordre déposé `ids` (« Sans section » garde sa place) ; `None` si
/// les sections ne sont plus les mêmes.
fn ordre_depose(onglets: &[Onglet], ids: &[String]) -> Option<Vec<usize>> {
    let rangs = ids
        .iter()
        .map(|id| onglets.iter().position(|o| o.id.as_ref() == Some(id)))
        .collect::<Option<Vec<usize>>>()?;
    if rangs.len() != onglets.iter().filter(|o| o.id.is_some()).count() {
        return None;
    }
    let mut rangs = rangs.into_iter();
    onglets
        .iter()
        .enumerate()
        .map(|(i, o)| if o.id.is_none() { Some(i) } else { rangs.next() })
        .collect()
}

fn id_x(onglet: &Onglet) -> Id {
    Id::new(("vc-onglet-section-x", &onglet.cle))
}

fn id_y(onglet: &Onglet) -> Id {
    Id::new(("vc-onglet-section-y", &onglet.cle))
}

/// Texte d'un onglet mis en page : en gras et couleur du texte pour l'onglet actif.
fn galee(ui: &Ui, onglet: &Onglet, theme: &Theme) -> Arc<Galley> {
    let texte = RichText::new(&onglet.titre).size(13.0);
    let texte = if onglet.actif {
        texte.strong().color(theme.texte)
    } else {
        texte.color(theme.texte_secondaire)
    };
    egui::WidgetText::from(texte).into_galley(
        ui,
        Some(egui::TextWrapMode::Truncate),
        260.0,
        egui::TextStyle::Body,
    )
}

/// Peint un onglet dans `rect` : fond, bordure de sa couleur, titre, cadenas.
fn peindre_onglet(
    peintre: &Painter,
    rect: Rect,
    onglet: &Onglet,
    galee: Arc<Galley>,
    fond: egui::Color32,
    theme: &Theme,
) {
    peintre.rect_filled(rect, COINS, fond);
    let bordure = Rect::from_min_max(rect.min, pos2(rect.right(), rect.top() + BORDURE_ONGLET));
    peintre.rect_filled(bordure, COINS, palette(onglet.couleur));
    let position = pos2(rect.left() + 14.0, rect.center().y + 1.0 - galee.size().y / 2.0);
    let fin_du_texte = position.x + galee.size().x;
    peintre.galley(position, galee, theme.texte);
    if onglet.protege {
        let r = Rect::from_center_size(pos2(fin_du_texte + 10.0, rect.center().y + 1.0), vec2(14.0, 14.0));
        super::cadenas(peintre, r, theme.texte_secondaire);
    }
}

/// Place d'un onglet dans le bandeau, et si un glisser vient d'y commencer.
struct Place {
    rect: Rect,
    commence: bool,
}

fn afficher_onglet(
    vue: &mut VueComplete,
    ui: &mut Ui,
    theme: &Theme,
    onglet: &Onglet,
    saisi: bool,
    animer: bool,
    glisser_en_cours: bool,
) -> Place {
    let galee = galee(ui, onglet, theme);
    let cadenas_l = if onglet.protege { 16.0 } else { 0.0 };
    let taille = vec2(galee.size().x + 28.0 + cadenas_l, HAUTEUR);
    let (place, _) = ui.allocate_exact_size(taille, Sense::hover());
    // Id fixe (et non le rang dans le bandeau) : l'ordre affiché change pendant le glisser.
    let reponse = ui.interact(
        place,
        Id::new(("vc-onglet-section", &onglet.cle)),
        Sense::click_and_drag(),
    );
    if saisi {
        // Place vide laissée à l'onglet flottant.
        ui.painter().rect_stroke(
            place,
            COINS,
            Stroke::new(1.0_f32, theme.bordure),
            StrokeKind::Inside,
        );
    } else {
        // Les autres onglets glissent vers leur place (animée seulement autour d'un glisser :
        // un redimensionnement de la fenêtre ne fait rien glisser).
        let x = glisser::anime(ui.ctx(), id_x(onglet), place.left(), animer);
        let y = glisser::anime(ui.ctx(), id_y(onglet), place.top(), animer);
        let rect = Rect::from_min_size(pos2(x, y), place.size());
        let fond = if onglet.actif {
            theme.fond_edition
        } else if reponse.hovered() {
            theme.survol
        } else {
            theme.fond_colonne
        };
        peindre_onglet(ui.painter(), rect, onglet, galee, fond, theme);
    }

    let commence = onglet.id.is_some() && reponse.drag_started_by(PointerButton::Primary);
    if let Some(id) = &onglet.id {
        // Marque le glisser pour les autres panneaux (une section ne se dépose que sur ce
        // bandeau, qui la range lui-même).
        reponse.dnd_set_drag_payload(Glisse::Section(id.clone()));
    }
    // Une page survolée en glissant souligne l'onglet ; déposée, elle y est déplacée.
    if let Some(glisse) = reponse.dnd_hover_payload::<Glisse>()
        && matches!(*glisse, Glisse::Page(_))
    {
        ui.painter().rect_stroke(
            place,
            COINS,
            Stroke::new(1.5_f32, theme.accent),
            StrokeKind::Inside,
        );
    }
    if let Some(glisse) = reponse.dnd_release_payload::<Glisse>()
        && let Glisse::Page(page) = &*glisse
    {
        vue.actions.push(Action::Deplacer {
            id: page.clone(),
            parent: onglet.parent_des_pages.clone(),
        });
    }

    // F6 arrive sur l'onglet de la section ouverte (FR-119).
    vue.reperes
        .noter_cible(Panneau::Sections, reponse.id, onglet.actif);
    if reponse.clicked() && !onglet.actif {
        vue.actions.push(Action::ChoisirSection(onglet.cle.clone()));
    }
    // « Sans section » n'est pas un dossier : ni renommage, ni menu ; une section au nom
    // masqué non plus (le renommage montrerait son nom).
    if let Some(id) = onglet.id.as_ref().filter(|_| !onglet.masque) {
        if reponse.double_clicked() {
            vue.actions.push(Action::DemanderRenommage {
                id: id.clone(),
                titre: onglet.titre.clone(),
            });
        }
        // Pas de menu contextuel ouvert par un clic droit pendant un glisser d'onglet.
        if !glisser_en_cours {
            reponse.context_menu(|ui| {
                portefeuilles::menu_contextuel(vue, ui, id, &onglet.titre, onglet.couleur)
            });
        }
    }
    Place {
        rect: place,
        commence,
    }
}

/// Nom de la section caché : elle est rangée dans un portefeuille verrouillé (FR-111).
fn masque(vue: &VueComplete, s: &Section) -> bool {
    s.id.as_deref().is_some_and(|id| vue.nom_masque(id))
}
