//! Bandeau des onglets de sections (FR-054), au-dessus de la page : un onglet par section, bordure
//! haute de 3 points de sa couleur, l'onglet actif sur le fond de l'éditeur et en gras, passage à
//! la ligne quand ils ne tiennent pas ; « + » crée une section ; double-clic renomme ; menu
//! contextuel ; glisser-déposer pour réordonner (`Item.position`, D-009) ; une page déposée sur
//! un onglet y est déplacée. Cadenas sur une section protégée ; dans un portefeuille protégé
//! fermé, les noms des sections sont masqués et leurs menus absents (FR-111).

use egui::{CornerRadius, Rect, RichText, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use note36_core::arborescence::Section;

use super::panneaux::Panneau;
use super::selection::{cle_section, parent_des_pages, reordonner};
use super::{Action, BORDURE_ONGLET, Glisse, VueComplete, portefeuilles};
use crate::theme::{Theme, palette};

/// Hauteur d'un onglet.
const HAUTEUR: f32 = 30.0;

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
    let reponse = egui::TopBottomPanel::top("vc_sections")
        .frame(egui::Frame::NONE.fill(theme.fond).inner_margin(egui::Margin {
            left: 8,
            right: 8,
            top: 6,
            bottom: 0,
        }))
        .show_separator_line(false)
        .show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(2.0, 2.0);
                for onglet in &onglets {
                    afficher_onglet(vue, ui, theme, onglet, &ordre);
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
        });
    vue.reperes.noter_rect(Panneau::Sections, reponse.response.rect);
}

fn afficher_onglet(vue: &mut VueComplete, ui: &mut Ui, theme: &Theme, onglet: &Onglet, ordre: &[String]) {
    let mut texte = RichText::new(&onglet.titre).size(13.0);
    texte = if onglet.actif {
        texte.strong().color(theme.texte)
    } else {
        texte.color(theme.texte_secondaire)
    };
    let galee = egui::WidgetText::from(texte).into_galley(
        ui,
        Some(egui::TextWrapMode::Truncate),
        260.0,
        egui::TextStyle::Body,
    );
    let cadenas_l = if onglet.protege { 16.0 } else { 0.0 };
    let taille = vec2(galee.size().x + 28.0 + cadenas_l, HAUTEUR);
    let (rect, reponse) = ui.allocate_exact_size(taille, Sense::click_and_drag());
    let fond = if onglet.actif {
        theme.fond_edition
    } else if reponse.hovered() {
        theme.survol
    } else {
        theme.fond_colonne
    };
    let coins = CornerRadius {
        nw: 4,
        ne: 4,
        sw: 0,
        se: 0,
    };
    let peintre = ui.painter();
    peintre.rect_filled(rect, coins, fond);
    let bordure = Rect::from_min_max(rect.min, pos2(rect.right(), rect.top() + BORDURE_ONGLET));
    peintre.rect_filled(bordure, coins, palette(onglet.couleur));
    let position = pos2(rect.left() + 14.0, rect.center().y + 1.0 - galee.size().y / 2.0);
    let fin_du_texte = position.x + galee.size().x;
    peintre.galley(position, galee, theme.texte);
    if onglet.protege {
        let r = Rect::from_center_size(pos2(fin_du_texte + 10.0, rect.center().y + 1.0), vec2(14.0, 14.0));
        super::cadenas(peintre, r, theme.texte_secondaire);
    }

    if let Some(id) = &onglet.id {
        reponse.dnd_set_drag_payload(Glisse::Section(id.clone()));
    }
    // Ce qu'on survole en glissant est souligné ; le dépôt réordonne ou déplace la page.
    if let Some(glisse) = reponse.dnd_hover_payload::<Glisse>()
        && accepte(&glisse, onglet)
    {
        ui.painter().rect_stroke(
            rect,
            coins,
            Stroke::new(1.5_f32, theme.accent),
            StrokeKind::Inside,
        );
    }
    if let Some(glisse) = reponse.dnd_release_payload::<Glisse>() {
        match (&*glisse, &onglet.id) {
            (Glisse::Section(deplace), Some(cible)) => {
                if let Some(nouveau) = reordonner(ordre, deplace, cible) {
                    vue.actions.push(Action::Reordonner(nouveau));
                }
            }
            (Glisse::Page(page), _) => vue.actions.push(Action::Deplacer {
                id: page.clone(),
                parent: onglet.parent_des_pages.clone(),
            }),
            (Glisse::Section(_), None) => {}
        }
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
        reponse.context_menu(|ui| portefeuilles::menu_contextuel(vue, ui, id, &onglet.titre, onglet.couleur));
    }
}

/// Nom de la section caché : elle est rangée dans un portefeuille verrouillé (FR-111).
fn masque(vue: &VueComplete, s: &Section) -> bool {
    s.id.as_deref().is_some_and(|id| vue.nom_masque(id))
}

/// L'onglet accepte-t-il ce qu'on glisse : une autre section, ou une page (déplacée).
fn accepte(glisse: &Glisse, onglet: &Onglet) -> bool {
    match glisse {
        Glisse::Section(id) => onglet.id.as_ref().is_some_and(|cible| cible != id),
        Glisse::Page(_) => true,
    }
}
