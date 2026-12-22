//! Colonne des portefeuilles (FR-053) : titre « PORTEFEUILLES », un portefeuille par ligne
//! (pastille de sa couleur, nom, cadenas), « Nouveau portefeuille », menu contextuel, et en bas
//! les sources de synchronisation. Redimensionnable de 210 à 230 points, repliable ; repliée
//! d'elle-même dans une fenêtre trop étroite (FR-127).

use egui::{Align, CornerRadius, Layout, Rect, RichText, Sense, Stroke, Ui, pos2, vec2};

use super::pages::LARGEUR_PAGE_MIN;
use super::panneaux::Panneau;
use super::selection::cle_portefeuille;
use super::{
    Action, LARGEUR_PAGES, LARGEUR_PORTEFEUILLES, LARGEUR_REPLIEE, PASTILLE, VueComplete, cadenas,
    defaut_portefeuilles, etiquette, grille_couleurs,
};
use crate::theme::{Theme, palette};

/// Hauteur d'une ligne de portefeuille.
const LIGNE: f32 = 34.0;

/// Une ligne à dessiner (copiée : l'affichage ne garde aucun emprunt sur la vue).
struct Ligne {
    cle: String,
    id: Option<String>,
    titre: String,
    couleur: i32,
    protege: bool,
    choisi: bool,
}

pub(super) fn afficher(
    vue: &mut VueComplete,
    ctx: &egui::Context,
    theme: &Theme,
    sources: &mut dyn FnMut(&mut Ui),
) {
    let lignes: Vec<Ligne> = vue
        .arbo
        .portefeuilles
        .iter()
        .enumerate()
        .map(|(i, p)| Ligne {
            cle: cle_portefeuille(p),
            id: p.id.clone(),
            titre: p.titre.clone(),
            couleur: p.couleur,
            protege: p
                .id
                .as_deref()
                .and_then(|id| vue.item(id))
                .is_some_and(|i| i.est_protege()),
            choisi: vue.choix.portefeuille == Some(i),
        })
        .collect();
    let cadre = egui::Frame::NONE
        .fill(theme.fond_panneau)
        .stroke(Stroke::new(1.0_f32, theme.bordure));
    let largeur = vue
        .memoire
        .largeur_portefeuilles
        .unwrap_or(defaut_portefeuilles());
    let impose = repli_impose(ctx.available_rect().width(), largeur);
    if vue.memoire.portefeuilles_replies || impose {
        // Le trait est peint par-dessus, pas porté par le cadre : egui impose au contenu d'un
        // panneau de largeur fixe toute cette largeur, et le trait du cadre s'y ajoutait (36
        // points au lieu de 34, FR-127).
        let reponse = egui::SidePanel::left("vc_portefeuilles_replies")
            .exact_width(LARGEUR_REPLIEE)
            .resizable(false)
            .show_separator_line(false)
            .frame(egui::Frame::NONE.fill(theme.fond_panneau))
            .show(ctx, |ui| {
                replie(vue, ui, theme, &lignes, impose);
                ui.painter().rect_stroke(
                    ui.max_rect(),
                    CornerRadius::ZERO,
                    Stroke::new(1.0_f32, theme.bordure),
                    egui::StrokeKind::Inside,
                );
            });
        vue.reperes
            .noter_rect(Panneau::Portefeuilles, reponse.response.rect);
        return;
    }
    let reponse = egui::SidePanel::left("vc_portefeuilles")
        .resizable(true)
        .width_range(LARGEUR_PORTEFEUILLES)
        .default_width(largeur.clamp(*LARGEUR_PORTEFEUILLES.start(), *LARGEUR_PORTEFEUILLES.end()))
        .show_separator_line(false)
        .frame(cadre)
        .show(ctx, |ui| deplie(vue, ui, theme, &lignes, sources));
    vue.noter_largeur(reponse.response.rect.width());
    vue.reperes
        .noter_rect(Panneau::Portefeuilles, reponse.response.rect);
}

fn titre_de_colonne(ui: &mut Ui, texte: &str, theme: &Theme) {
    ui.label(
        RichText::new(texte)
            .size(11.0)
            .strong()
            .color(theme.texte_attenue),
    );
}

fn deplie(
    vue: &mut VueComplete,
    ui: &mut Ui,
    theme: &Theme,
    lignes: &[Ligne],
    sources: &mut dyn FnMut(&mut Ui),
) {
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        ui.add_space(12.0);
        titre_de_colonne(ui, "PORTEFEUILLES", theme);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.add_space(6.0);
            if ui
                .add(egui::Button::new(RichText::new("«").color(theme.texte_secondaire)).frame(false))
                .on_hover_text("Replier la colonne")
                .clicked()
            {
                vue.actions.push(Action::ReplierPortefeuilles(true));
            }
        });
    });
    ui.add_space(6.0);
    // Le bas de la colonne d'abord (sources de synchronisation), la liste prend le reste.
    egui::TopBottomPanel::bottom("vc_sources")
        .frame(egui::Frame::NONE.inner_margin(egui::Margin::symmetric(12, 10)))
        .show_separator_line(true)
        .show_inside(ui, |ui| {
            titre_de_colonne(ui, "SOURCES DE SYNCHRO", theme);
            ui.add_space(4.0);
            sources(ui);
        });
    egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        for ligne in lignes {
            ligne_de_portefeuille(vue, ui, theme, ligne);
        }
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.add_space(10.0);
            let nouveau = ui.add(
                egui::Button::new(RichText::new("+  Nouveau portefeuille").color(theme.texte_secondaire))
                    .frame(false)
                    .min_size(vec2(0.0, 28.0)),
            );
            if nouveau.clicked() {
                vue.actions.push(Action::DemanderNouveauPortefeuille);
            }
        });
    });
}

fn ligne_de_portefeuille(vue: &mut VueComplete, ui: &mut Ui, theme: &Theme, ligne: &Ligne) {
    let (rect, reponse) = ui.allocate_exact_size(vec2(ui.available_width(), LIGNE), Sense::click());
    let peintre = ui.painter();
    if ligne.choisi {
        peintre.rect_filled(
            rect.shrink2(vec2(6.0, 2.0)),
            CornerRadius::same(5),
            theme.selection,
        );
    } else if reponse.hovered() {
        peintre.rect_filled(rect.shrink2(vec2(6.0, 2.0)), CornerRadius::same(5), theme.survol);
    }
    let pastille = Rect::from_min_size(
        pos2(rect.left() + 12.0, rect.center().y - PASTILLE.y / 2.0),
        PASTILLE,
    );
    peintre.rect_filled(pastille, CornerRadius::same(4), palette(ligne.couleur));
    let mut droite = rect.right() - 10.0;
    if ligne.protege {
        let r = Rect::from_center_size(pos2(droite - 8.0, rect.center().y), vec2(16.0, 16.0));
        cadenas(peintre, r, theme.texte_secondaire);
        droite -= 20.0;
    }
    let couleur = if ligne.choisi {
        theme.texte
    } else {
        theme.texte_secondaire
    };
    let texte = RichText::new(&ligne.titre).size(13.0).color(couleur);
    let zone = Rect::from_min_max(
        pos2(pastille.right() + 10.0, rect.top()),
        pos2(droite, rect.bottom()),
    );
    etiquette(
        ui,
        zone,
        egui::Label::new(texte)
            .truncate()
            .selectable(false)
            .sense(Sense::hover()),
    );
    // F6 arrive sur le portefeuille ouvert (FR-119).
    vue.reperes
        .noter_cible(Panneau::Portefeuilles, reponse.id, ligne.choisi);
    if reponse.clicked() && !ligne.choisi {
        vue.actions.push(Action::ChoisirPortefeuille(ligne.cle.clone()));
    }
    // « Non classées » n'est pas un dossier : ni renommage, ni couleur, ni suppression.
    if let Some(id) = &ligne.id {
        reponse.context_menu(|ui| menu_contextuel(vue, ui, id, &ligne.titre, ligne.couleur));
    }
}

/// Menu contextuel d'un dossier (portefeuille ou section) : renommer, couleur, protéger,
/// supprimer (corbeille).
pub(super) fn menu_contextuel(vue: &mut VueComplete, ui: &mut Ui, id: &str, titre: &str, couleur: i32) {
    // Section ou groupe (un dossier rangé dans un autre) : un groupe de pages s'y crée (FR-149).
    if vue.item(id).is_some_and(|i| i.parent_id.is_some()) {
        if ui
            .button("Nouveau groupe de pages")
            .on_hover_text(
                "Un dossier dans la colonne des pages, qui se replie et peut contenir d’autres groupes.",
            )
            .clicked()
        {
            vue.actions.push(Action::NouveauGroupe(id.to_owned()));
            ui.close();
        }
        ui.separator();
    }
    if ui.button("Renommer…").clicked() {
        vue.actions.push(Action::DemanderRenommage {
            id: id.to_owned(),
            titre: titre.to_owned(),
        });
        ui.close();
    }
    ui.menu_button("Couleur", |ui| {
        if let Some(c) = grille_couleurs(ui, couleur) {
            vue.actions.push(Action::Colorer {
                id: id.to_owned(),
                couleur: c,
            });
            ui.close();
        }
    });
    menu_deplacer_dossier(vue, ui, id);
    super::protection::menu(vue, ui, id);
    ui.separator();
    if ui.button("Supprimer…").clicked() {
        vue.actions.push(Action::DemanderSuppression {
            id: id.to_owned(),
            titre: titre.to_owned(),
        });
        ui.close();
    }
}

/// Un portefeuille où ranger un dossier : son titre, son id, et ses sections (titre, id).
pub(super) type DestinationDossier = (String, String, Vec<(String, String)>);

/// Où peut aller le dossier `id` (FR-149) : à la racine (il devient un portefeuille), dans un
/// portefeuille (il en devient une section), ou dans une section (il y devient un groupe de
/// pages). Ni lui-même ni ce qu'il contient ; la place actuelle est grisée. Chaque entrée :
/// (portefeuille, parent visé pour « section de », sections : (titre, id)).
pub(super) fn destinations_de_dossier(vue: &VueComplete, id: &str) -> Vec<DestinationDossier> {
    vue.arbo
        .portefeuilles
        .iter()
        .filter_map(|p| {
            let pid = p.id.clone().filter(|pid| pid != id)?;
            let sections = p
                .sections
                .iter()
                .filter_map(|s| {
                    let sid = s.id.clone().filter(|sid| sid != id)?;
                    Some((s.titre.clone(), sid))
                })
                .collect();
            Some((p.titre.clone(), pid, sections))
        })
        .collect()
}

/// Sous-menu « Déplacer vers » d'un dossier (portefeuille, section ou groupe de pages, FR-149).
fn menu_deplacer_dossier(vue: &mut VueComplete, ui: &mut Ui, id: &str) {
    let parent = vue.item(id).and_then(|i| i.parent_id.clone());
    let destinations = destinations_de_dossier(vue, id);
    let mut choix: Option<Option<String>> = None;
    ui.menu_button("Déplacer vers", |ui| {
        if ui
            .add_enabled(
                parent.is_some(),
                egui::Button::new("Portefeuille (colonne de gauche)"),
            )
            .on_hover_text("Le dossier devient un portefeuille, avec tout ce qu’il contient.")
            .clicked()
        {
            choix = Some(None);
        }
        ui.separator();
        for (titre, pid, sections) in &destinations {
            ui.menu_button(titre, |ui| {
                let ici = parent.as_deref() == Some(pid.as_str());
                if ui
                    .add_enabled(!ici, egui::Button::new(format!("Section de « {titre} »")))
                    .clicked()
                {
                    choix = Some(Some(pid.clone()));
                }
                if !sections.is_empty() {
                    ui.separator();
                    ui.label(RichText::new("Groupe de pages dans :").size(11.0).weak());
                }
                for (section, sid) in sections {
                    let ici = parent.as_deref() == Some(sid.as_str());
                    if ui.add_enabled(!ici, egui::Button::new(section)).clicked() {
                        choix = Some(Some(sid.clone()));
                    }
                }
            });
        }
    });
    if let Some(cible) = choix {
        vue.actions.push(Action::Deplacer {
            id: id.to_owned(),
            parent: cible,
        });
        ui.close();
    }
}

/// La colonne des portefeuilles doit-elle se replier d'elle-même (FR-127) ? Oui quand, dépliée
/// à `largeur` points, elle ne laisserait pas à la colonne des pages (à son minimum) et à la
/// page ([`LARGEUR_PAGE_MIN`]) de quoi tenir dans les `place` points de la fenêtre. Le choix
/// enregistré (repliée ou non) ne change pas : la colonne revient quand la fenêtre s'élargit.
pub(super) fn repli_impose(place: f32, largeur: f32) -> bool {
    let largeur = largeur.clamp(*LARGEUR_PORTEFEUILLES.start(), *LARGEUR_PORTEFEUILLES.end());
    place - largeur - *LARGEUR_PAGES.start() < LARGEUR_PAGE_MIN
}

/// Colonne repliée ; `impose` : repliée faute de place (le bouton « Déplier » est grisé).
fn replie(vue: &mut VueComplete, ui: &mut Ui, theme: &Theme, lignes: &[Ligne], impose: bool) {
    ui.add_space(8.0);
    ui.vertical_centered(|ui| {
        if ui
            .add_enabled(
                !impose,
                egui::Button::new(RichText::new("»").color(theme.texte_secondaire)).frame(false),
            )
            .on_hover_text("Déplier la colonne")
            .on_disabled_hover_text("Élargissez la fenêtre pour déplier la colonne")
            .clicked()
        {
            vue.actions.push(Action::ReplierPortefeuilles(false));
        }
        ui.add_space(6.0);
        for ligne in lignes {
            let (rect, reponse) = ui.allocate_exact_size(vec2(LARGEUR_REPLIEE, LIGNE), Sense::click());
            if ligne.choisi {
                ui.painter()
                    .rect_filled(rect.shrink(3.0), CornerRadius::same(5), theme.selection);
            }
            let pastille = Rect::from_center_size(rect.center(), super::PASTILLE);
            ui.painter()
                .rect_filled(pastille, CornerRadius::same(4), palette(ligne.couleur));
            let reponse = reponse.on_hover_text(&ligne.titre);
            vue.reperes
                .noter_cible(Panneau::Portefeuilles, reponse.id, ligne.choisi);
            if reponse.clicked() && !ligne.choisi {
                vue.actions.push(Action::ChoisirPortefeuille(ligne.cle.clone()));
            }
        }
    });
}
