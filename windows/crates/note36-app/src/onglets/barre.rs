//! Dessin des onglets dans la zone centrale de la barre de titre (FR-030, maquette) : onglets
//! de 26 px, 140 px de large rétrécis jusqu'à 80 px puis défilement par flèches ‹ › et molette ;
//! coins supérieurs arrondis de 6 px ; « + » et liste ▾ au bout.
//!
//! Le dessin ne décide de rien : il rend des [`ActionOnglet`] que la session applique.

use egui::text::{LayoutJob, TextFormat};
use egui::{
    Align2, Area, CornerRadius, CursorIcon, FontId, Frame, Id, Order, PointerButton, Rect, Sense, Stroke, Ui,
    pos2, vec2,
};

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
const BOUTON: f32 = 24.0;
/// Croix de l'onglet actif.
const CROIX: f32 = crate::icones::COTE_CROIX;
/// Infobulle de la croix de l'onglet actif (raccourci du menu Fichier).
pub const INFOBULLE_FERMER: &str = "Fermer l’onglet (Ctrl+W)";
/// Écart entre deux onglets.
const ECART: f32 = 1.0;
/// Titre affiché d'une note sans première ligne.
pub const SANS_TITRE: &str = "Sans titre";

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
    glisse: Option<usize>,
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
    let haut_bouton = zone.center().y - BOUTON / 2.0;

    // À droite : « ▾ » puis « + ».
    let rect_liste = Rect::from_min_size(pos2(zone.right() - BOUTON, haut_bouton), vec2(BOUTON, BOUTON));
    let rect_plus = rect_liste.translate(vec2(-BOUTON - 2.0, 0.0));
    let mut fin_onglets = rect_plus.left() - 4.0;

    let place = (fin_onglets - zone.left()).max(0.0);
    let (largeur, defile) = largeur_onglets(onglets.len(), place);
    let mut debut_onglets = zone.left();
    if defile {
        // Flèches ‹ › aux deux bouts des onglets.
        let gauche = Rect::from_min_size(pos2(zone.left(), haut_bouton), vec2(BOUTON * 0.75, BOUTON));
        let droite = Rect::from_min_size(
            pos2(fin_onglets - BOUTON * 0.75, haut_bouton),
            vec2(BOUTON * 0.75, BOUTON),
        );
        if bouton(ui, gauche, "‹", "Onglets précédents", theme) {
            etat.defilement -= largeur + ECART;
        }
        if bouton(ui, droite, "›", "Onglets suivants", theme) {
            etat.defilement += largeur + ECART;
        }
        debut_onglets = gauche.right() + 2.0;
        fin_onglets = droite.left() - 2.0;
    }
    let visible = Rect::from_min_max(
        pos2(debut_onglets, zone.top()),
        pos2(fin_onglets.max(debut_onglets), bas),
    );
    let total = onglets.len() as f32 * (largeur + ECART) - ECART;
    // Molette sur les onglets.
    if defile && ui.rect_contains_pointer(visible) {
        let molette = ui.input(|i| i.smooth_scroll_delta);
        etat.defilement -= molette.x + molette.y;
    }
    etat.defilement = etat.defilement.clamp(0.0, (total - visible.width()).max(0.0));

    let peintre = ui.painter_at(visible);
    let mut rects = Vec::with_capacity(onglets.len());
    for (i, onglet) in onglets.iter().enumerate() {
        let x = visible.left() + i as f32 * (largeur + ECART) - etat.defilement;
        let rect = Rect::from_min_size(pos2(x, bas - HAUTEUR), vec2(largeur, HAUTEUR));
        rects.push(rect);
        if !rect.intersects(visible) {
            continue;
        }
        let est_actif = actif == Some(i);
        let reponse = ui.interact(
            rect.intersect(visible),
            Id::new(("onglet", &onglet.id)),
            Sense::click_and_drag(),
        );
        let arrondi = CornerRadius {
            nw: ARRONDI,
            ne: ARRONDI,
            sw: 0,
            se: 0,
        };
        if est_actif {
            peintre.rect_filled(rect, arrondi, theme.onglet_actif);
        } else if reponse.hovered() {
            peintre.rect_filled(rect, arrondi, theme.survol);
        }
        // Croix (onglet actif seulement) et point d'écriture en attente.
        let mut droite_texte = rect.right() - 8.0;
        if est_actif {
            let croix = Rect::from_center_size(
                pos2(rect.right() - 6.0 - CROIX / 2.0, rect.center().y),
                vec2(CROIX, CROIX),
            );
            let r = ui.interact(
                croix.intersect(visible),
                Id::new(("onglet-croix", &onglet.id)),
                Sense::click(),
            );
            // Croix peinte (FR-125) : le glyphe manque à la police et faisait un carré.
            crate::icones::peindre_bouton_croix(&peintre, croix, r.hovered(), theme);
            if r.on_hover_text(INFOBULLE_FERMER).clicked() {
                actions.push(ActionOnglet::Fermer(i));
            }
            droite_texte = croix.left() - 2.0;
        }
        if etat_enregistrement(&onglet.id).point() {
            let centre = pos2(droite_texte - POINT / 2.0, rect.center().y);
            peintre.circle_filled(centre, POINT / 2.0, theme.accent);
            droite_texte -= POINT + 4.0;
        }
        let (mut texte, italique) = libelle(&onglet.titre, onglet.protege);
        if onglet.expire.is_some() {
            // Note temporaire (FR-044).
            texte = format!("⏳ {texte}");
        }
        // `ongletActif` est le **fond** de l'onglet actif (comme l'aperçu de l'écran Couleurs) :
        // son texte y était peint de la même couleur, donc invisible (FR-121).
        let couleur = if est_actif {
            theme.texte
        } else {
            theme.onglet_inactif_texte
        };
        let largeur_texte = (droite_texte - rect.left() - 10.0).max(1.0);
        let mut travail = LayoutJob::single_section(
            texte.clone(),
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

        let reponse = match onglet.expire {
            Some(e) => {
                reponse.on_hover_text(format!("{texte}\n{}", super::temporaires::libelle_expiration(e)))
            }
            None => reponse.on_hover_text(texte),
        };
        if reponse.middle_clicked() {
            actions.push(ActionOnglet::Fermer(i));
        } else if reponse.clicked_by(PointerButton::Primary) && !est_actif {
            actions.push(ActionOnglet::Activer(i));
        }
        if reponse.drag_started_by(PointerButton::Primary) {
            etat.glisse = Some(i);
        }
        if etat.glisse == Some(i) && reponse.dragged() {
            ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
        }
    }
    // Fin du glisser : place d'après l'abscisse du pointeur.
    if let Some(de) = etat.glisse
        && ui.input(|i| i.pointer.any_released())
    {
        etat.glisse = None;
        if let Some(pointeur) = ui.input(|i| i.pointer.interact_pos()) {
            let vers = index_sous(pointeur.x, &rects);
            if vers != de {
                actions.push(ActionOnglet::Deplacer { de, vers });
            }
        }
    }

    if bouton(
        ui,
        rect_plus,
        "+",
        &crate::menus::avec_raccourci(crate::menus::Commande::NouvelleNote),
        theme,
    ) {
        actions.push(ActionOnglet::Nouvelle);
    }
    let bascule = bouton(ui, rect_liste, LISTE, "Toutes les notes rapides", theme);
    if bascule {
        etat.liste_ouverte = !etat.liste_ouverte;
    }
    if etat.liste_ouverte
        && let Some(id) = afficher_liste(ui, rect_liste, liste, etat, theme, !bascule)
    {
        actions.push(ActionOnglet::Ouvrir(id));
        etat.liste_ouverte = false;
    }
    actions
}

/// Index de l'onglet sous l'abscisse `x` (bornée aux onglets).
pub fn index_sous(x: f32, rects: &[Rect]) -> usize {
    rects
        .iter()
        .position(|r| x < r.center().x)
        .unwrap_or(rects.len().saturating_sub(1))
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
