//! Colonne des pages (FR-055) : recherche dans le portefeuille, pages avec leur date relative,
//! sous-pages en retrait de 16 points par niveau, groupes de pages repliables (D-009),
//! « + Nouvelle page », menu contextuel, glisser-déposer, pages et sections protégées.

use egui::{CornerRadius, Id, Rect, RichText, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use note36_core::arborescence::{Entree, Page};
use note36_core::donnees_pc::TriPages;

use super::panneaux::Panneau;
use super::selection::{date_relative, parent_des_pages, reordonner, soeurs};
use super::{
    Action, Glisse, LARGEUR_PAGES, RETRAIT_SOUS_PAGE, VueComplete, cadenas, etiquette, maintenant_ms,
    triangle,
};
use crate::theme::Theme;

/// Largeur minimale laissée à la zone de la page (FR-127) : dans une fenêtre étroite, la
/// colonne des portefeuilles se replie d'elle-même ([`super::portefeuilles::repli_impose`]) et
/// celle des pages se resserre, pour que rien de la page (ruban, titre, texte) ne sorte de la
/// fenêtre ; à la largeur minimale de la fenêtre (480 points), il reste 201 points à la page.
pub(super) const LARGEUR_PAGE_MIN: f32 = 200.0;

/// Largeurs permises de la colonne des pages quand `place` points restent à droite des
/// portefeuilles : [`LARGEUR_PAGES`], dont le maximum est réduit pour laisser au moins
/// [`LARGEUR_PAGE_MIN`] à la page (jamais sous le minimum de la colonne).
pub(super) fn largeurs_permises(place: f32) -> std::ops::RangeInclusive<f32> {
    let (min, max) = (*LARGEUR_PAGES.start(), *LARGEUR_PAGES.end());
    min..=(place - LARGEUR_PAGE_MIN).clamp(min, max)
}

/// Hauteur d'une ligne de page (titre et date).
const LIGNE_PAGE: f32 = 40.0;
/// Hauteur d'une ligne de groupe.
const LIGNE_GROUPE: f32 = 28.0;

/// Une ligne de la colonne, préparée avant l'affichage.
enum Rang {
    Page {
        id: String,
        titre: String,
        retrait: f32,
        niveau: usize,
        date: String,
        verrou: bool,
        active: bool,
        /// Épinglée, échéance d'une note temporaire, couleur (FR-056).
        epingle: bool,
        expire: Option<i64>,
        couleur: i32,
    },
    Groupe {
        id: String,
        titre: String,
        retrait: f32,
        ouvert: bool,
    },
}

/// Destinations de « Déplacer vers… » : portefeuille, puis ses sections et leur dossier.
type Destinations = Vec<(String, Vec<(String, Option<String>)>)>;

fn id_groupe(id: &str) -> Id {
    Id::new(("vc_groupe_ouvert", id))
}

pub(super) fn afficher(vue: &mut VueComplete, ctx: &egui::Context, theme: &Theme) {
    let Some(p) = vue.portefeuille() else {
        return;
    };
    let titre_portefeuille = p.titre.clone();
    let section = vue.section().cloned();
    let maintenant = maintenant_ms();
    let mut rangs = Vec::new();
    if let Some(s) = &section {
        preparer(vue, ctx, &s.entrees, 0.0, maintenant, &mut rangs);
    }
    let section_verrouillee = section
        .as_ref()
        .and_then(|s| s.id.as_deref())
        .is_some_and(|id| vue.verrouille(id));
    let entrees = section.as_ref().map(|s| s.entrees.clone()).unwrap_or_default();
    let destinations: Destinations = vue
        .arbo
        .portefeuilles
        .iter()
        .map(|p| {
            let sections = p
                .sections
                .iter()
                .map(|s| (s.titre.clone(), parent_des_pages(p, s)))
                .collect();
            (p.titre.clone(), sections)
        })
        .collect();
    let reponse = egui::SidePanel::left("vc_pages")
        .resizable(true)
        .width_range(largeurs_permises(ctx.available_rect().width()))
        .default_width(245.0)
        .show_separator_line(false)
        .frame(
            egui::Frame::NONE
                .fill(theme.fond_colonne)
                .stroke(Stroke::new(1.0_f32, theme.bordure))
                .inner_margin(egui::Margin::symmetric(8, 10)),
        )
        .show(ctx, |ui| {
            let champ = ui.add(
                egui::TextEdit::singleline(&mut vue.recherche)
                    .hint_text(format!("Rechercher dans {titre_portefeuille}…"))
                    .desired_width(f32::INFINITY),
            );
            // F6 arrive sur la page ouverte, à défaut sur ce champ (FR-119).
            vue.reperes.noter_cible(Panneau::Pages, champ.id, false);
            // Échap efface la recherche (le champ perd alors le focus).
            if (champ.has_focus() || champ.lost_focus()) && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                vue.recherche.clear();
            }
            if vue.recherche.trim().is_empty() && section.is_some() && !section_verrouillee {
                super::organisation::choix_du_tri(vue, ui, theme);
            }
            ui.add_space(8.0);
            if !vue.recherche.trim().is_empty() {
                resultats(vue, ui, theme);
                return;
            }
            if section.is_none() {
                return;
            }
            if section_verrouillee {
                ui.add_space(12.0);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new("Section protégée").color(theme.texte_secondaire));
                    ui.label(
                        RichText::new("Mot de passe demandé à droite.")
                            .size(12.0)
                            .color(theme.texte_attenue),
                    );
                });
                return;
            }
            // Seules les lignes visibles sont dessinées ; les autres ne prennent que leur place.
            egui::ScrollArea::vertical()
                .auto_shrink(false)
                .show_viewport(ui, |ui, visible| {
                    let ecart = ui.spacing().item_spacing.y;
                    let mut y = 0.0;
                    for rang in &rangs {
                        let hauteur = hauteur_de(rang);
                        let dehors = y + hauteur < visible.min.y || y > visible.max.y;
                        y += hauteur + ecart;
                        if dehors {
                            ui.add_space(hauteur + ecart);
                            continue;
                        }
                        match rang {
                            Rang::Page { .. } => ligne_de_page(vue, ui, theme, rang, &entrees, &destinations),
                            Rang::Groupe {
                                id,
                                titre,
                                retrait,
                                ouvert,
                            } => ligne_de_groupe(vue, ui, theme, id, titre, *retrait, *ouvert),
                        }
                    }
                    ui.add_space(4.0);
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new("+  Nouvelle page").color(theme.texte_secondaire),
                            )
                            .frame(false)
                            .min_size(vec2(ui.available_width(), 28.0)),
                        )
                        .clicked()
                    {
                        vue.actions.push(Action::NouvellePage);
                    }
                });
        });
    vue.reperes.noter_rect(Panneau::Pages, reponse.response.rect);
}

/// Hauteur d'une ligne de la colonne.
fn hauteur_de(rang: &Rang) -> f32 {
    match rang {
        Rang::Page { .. } => LIGNE_PAGE,
        Rang::Groupe { .. } => LIGNE_GROUPE,
    }
}

/// Aplatit les entrées en lignes ; les groupes fermés cachent leur contenu.
fn preparer(
    vue: &VueComplete,
    ctx: &egui::Context,
    entrees: &[Entree],
    retrait: f32,
    maintenant: i64,
    rangs: &mut Vec<Rang>,
) {
    for entree in entrees {
        match entree {
            Entree::Page(page) => preparer_page(vue, page, retrait, maintenant, rangs),
            Entree::Groupe(g) => {
                let ouvert = ctx.data(|d| d.get_temp::<bool>(id_groupe(&g.id))).unwrap_or(true);
                rangs.push(Rang::Groupe {
                    id: g.id.clone(),
                    titre: g.titre.clone(),
                    retrait,
                    ouvert,
                });
                if ouvert {
                    preparer(
                        vue,
                        ctx,
                        &g.entrees,
                        retrait + RETRAIT_SOUS_PAGE,
                        maintenant,
                        rangs,
                    );
                }
            }
        }
    }
}

fn preparer_page(vue: &VueComplete, page: &Page, retrait: f32, maintenant: i64, rangs: &mut Vec<Rang>) {
    // Heure réglée dans Windows (FR-119), comme les autres dates de l'application.
    let date = vue
        .item(&page.id)
        .map(|i| date_relative(i.updated_at, maintenant, crate::fuseau::du_poste()))
        .unwrap_or_default();
    rangs.push(Rang::Page {
        id: page.id.clone(),
        titre: page.titre.clone(),
        retrait: retrait + RETRAIT_SOUS_PAGE * page.niveau as f32,
        niveau: page.niveau,
        date,
        verrou: vue.verrouille(&page.id),
        active: vue.choix.page.as_deref() == Some(page.id.as_str()),
        epingle: vue.item(&page.id).is_some_and(|i| i.pinned),
        expire: vue.item(&page.id).and_then(|i| i.expires_at),
        couleur: vue.item(&page.id).map_or(0, |i| i.color_index),
    });
    for sous in &page.sous_pages {
        preparer_page(vue, sous, retrait, maintenant, rangs);
    }
}

fn ligne_de_groupe(
    vue: &mut VueComplete,
    ui: &mut Ui,
    theme: &Theme,
    id: &str,
    titre: &str,
    retrait: f32,
    ouvert: bool,
) {
    let (rect, reponse) = ui.allocate_exact_size(vec2(ui.available_width(), LIGNE_GROUPE), Sense::click());
    if reponse.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(4), theme.survol);
    }
    // Triangle dessiné : la police de l'interface n'a pas ▸ ni ▾.
    let centre = pos2(rect.left() + 12.0 + retrait, rect.center().y);
    triangle(ui.painter(), centre, ouvert, theme.texte_secondaire);
    let zone = Rect::from_min_max(pos2(centre.x + 10.0, rect.top()), rect.max);
    etiquette(
        ui,
        zone,
        egui::Label::new(
            RichText::new(titre)
                .size(12.0)
                .strong()
                .color(theme.texte_secondaire),
        )
        .truncate()
        .selectable(false)
        .sense(Sense::hover()),
    );
    if reponse.clicked() {
        ui.ctx().data_mut(|d| d.insert_temp(id_groupe(id), !ouvert));
    }
    // Un groupe est un dossier : renommer, déplacer (FR-149), protéger, supprimer.
    let couleur = vue.item(id).map_or(0, |i| i.color_index);
    reponse.context_menu(|ui| super::portefeuilles::menu_contextuel(vue, ui, id, titre, couleur));
}

fn ligne_de_page(
    vue: &mut VueComplete,
    ui: &mut Ui,
    theme: &Theme,
    rang: &Rang,
    entrees: &[Entree],
    destinations: &Destinations,
) {
    let Rang::Page {
        id,
        titre,
        retrait,
        niveau,
        date,
        verrou,
        active,
        epingle,
        expire,
        couleur,
    } = rang
    else {
        return;
    };
    let (rect, reponse) =
        ui.allocate_exact_size(vec2(ui.available_width(), LIGNE_PAGE), Sense::click_and_drag());
    let peintre = ui.painter();
    if *active {
        peintre.rect_filled(rect, CornerRadius::same(5), theme.selection);
    } else if reponse.hovered() {
        peintre.rect_filled(rect, CornerRadius::same(5), theme.survol);
    }
    let gauche = rect.left() + 8.0 + retrait;
    // Couleur choisie (l'index 0 est la couleur par défaut d'Android : rien de dessiné).
    if *couleur > 0 {
        let barre = Rect::from_min_size(
            pos2(rect.left() + 2.0, rect.top() + 6.0),
            vec2(3.0, LIGNE_PAGE - 12.0),
        );
        peintre.rect_filled(barre, CornerRadius::same(1), crate::theme::palette(*couleur));
    }
    let mut droite = rect.right() - 6.0;
    if *verrou {
        let r = Rect::from_center_size(pos2(droite - 8.0, rect.top() + 13.0), vec2(16.0, 16.0));
        cadenas(peintre, r, theme.texte_secondaire);
        droite -= 18.0;
    }
    let mut affiche = titre.clone();
    if expire.is_some() {
        affiche = format!("⏳ {affiche}");
    }
    if *epingle {
        affiche = format!("📌 {affiche}");
    }
    let mut texte = RichText::new(affiche).size(13.0).color(theme.texte);
    if *active {
        texte = texte.strong();
    }
    let haut = Rect::from_min_max(pos2(gauche, rect.top() + 3.0), pos2(droite, rect.top() + 22.0));
    etiquette(
        ui,
        haut,
        egui::Label::new(texte)
            .truncate()
            .selectable(false)
            .sense(Sense::hover()),
    );
    let bas = Rect::from_min_max(
        pos2(gauche, rect.top() + 21.0),
        pos2(rect.right() - 6.0, rect.bottom() - 3.0),
    );
    etiquette(
        ui,
        bas,
        egui::Label::new(RichText::new(date).size(11.0).color(theme.texte_attenue))
            .truncate()
            .selectable(false)
            .sense(Sense::hover()),
    );

    reponse.dnd_set_drag_payload(Glisse::Page(id.clone()));
    let freres = soeurs(entrees, id).unwrap_or_default();
    if let Some(glisse) = reponse.dnd_hover_payload::<Glisse>()
        && let Glisse::Page(autre) = &*glisse
        && autre != id
        && freres.contains(autre)
    {
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(5),
            Stroke::new(1.5_f32, theme.accent),
            StrokeKind::Inside,
        );
    }
    // Réordonner n'a de sens qu'en tri manuel (FR-056).
    let manuel = vue.tri_actuel() == TriPages::Manuel;
    if manuel
        && let Some(glisse) = reponse.dnd_release_payload::<Glisse>()
        && let Glisse::Page(autre) = &*glisse
        && let Some(nouveau) = reordonner(&freres, autre, id)
    {
        vue.actions.push(Action::Reordonner(nouveau));
    }
    if *active {
        vue.reperes.noter_cible(Panneau::Pages, reponse.id, true);
    }
    if reponse.clicked() && !*active {
        vue.actions.push(Action::ChoisirPage(id.clone()));
    }
    let reponse = match expire {
        Some(e) => reponse.on_hover_text(crate::onglets::temporaires::libelle_expiration(*e)),
        None => reponse,
    };
    reponse.context_menu(|ui| menu_de_page(vue, ui, id, titre, *niveau, destinations));
}

fn menu_de_page(
    vue: &mut VueComplete,
    ui: &mut Ui,
    id: &str,
    titre: &str,
    niveau: usize,
    destinations: &Destinations,
) {
    let mut action = None;
    if ui.button("Nouvelle sous-page").clicked() {
        action = Some(Action::NouvelleSousPage(id.to_owned()));
    }
    if ui
        .add(egui::Button::new("Faire une sous-page").shortcut_text("Tab"))
        .clicked()
    {
        action = Some(Action::FaireSousPage(id.to_owned()));
    }
    if ui
        .add_enabled(
            niveau > 0,
            egui::Button::new("Promouvoir").shortcut_text("Maj+Tab"),
        )
        .clicked()
    {
        action = Some(Action::Promouvoir(id.to_owned()));
    }
    ui.separator();
    if ui.button("Renommer…").clicked() {
        action = Some(Action::DemanderRenommage {
            id: id.to_owned(),
            titre: titre.to_owned(),
        });
    }
    if let Some(a) = super::organisation::menu_de_page(vue, ui, id) {
        action = Some(a);
    }
    ui.menu_button("Déplacer vers", |ui| {
        for (portefeuille, sections) in destinations {
            ui.menu_button(portefeuille, |ui| {
                for (section, parent) in sections {
                    if ui.button(section).clicked() {
                        action = Some(Action::Deplacer {
                            id: id.to_owned(),
                            parent: parent.clone(),
                        });
                    }
                }
            });
        }
    });
    ui.separator();
    super::protection::menu(vue, ui, id);
    ui.separator();
    if ui.button("Supprimer…").clicked() {
        action = Some(Action::DemanderSuppression {
            id: id.to_owned(),
            titre: titre.to_owned(),
        });
    }
    if let Some(action) = action {
        vue.actions.push(action);
        ui.close();
    }
}

fn resultats(vue: &mut VueComplete, ui: &mut Ui, theme: &Theme) {
    let trouves: Vec<(String, String, Option<String>)> = vue
        .resultats()
        .iter()
        .map(|r| (r.id.clone(), r.titre.clone(), r.extrait.clone()))
        .collect();
    if trouves.is_empty() {
        ui.label(RichText::new("Aucun résultat").color(theme.texte_attenue));
        return;
    }
    egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        for (id, titre, extrait) in trouves {
            let reponse = ui
                .vertical(|ui| {
                    ui.label(RichText::new(&titre).size(13.0).strong().color(theme.texte));
                    if let Some(extrait) = &extrait {
                        ui.add(
                            egui::Label::new(RichText::new(extrait).size(11.0).color(theme.texte_secondaire))
                                .truncate(),
                        );
                    }
                })
                .response
                .interact(Sense::click());
            if reponse.hovered() {
                ui.painter().rect_stroke(
                    reponse.rect,
                    CornerRadius::same(4),
                    Stroke::new(1.0_f32, theme.bordure),
                    StrokeKind::Outside,
                );
            }
            if reponse.clicked() {
                vue.actions.push(Action::ChoisirPage(id));
            }
            ui.add_space(6.0);
        }
    });
}
