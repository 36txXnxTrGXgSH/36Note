//! Zoom du texte par crans (FR-123) : liste des crans, molette cumulée, curseur de zoom des
//! barres d'état et mémoire du réglage dans `config.json`.
//!
//! - **Crans** ([`CRANS`]) : 50 à 150 % de 10 en 10, puis 175, 200, 250 et 300 %. Ctrl++,
//!   Ctrl+−, Ctrl+molette et les boutons « − » / « + » passent au cran suivant ou précédent ;
//!   Ctrl+0 et un clic sur le pourcentage rendent 100 %. Une valeur hors liste (réglage écrit
//!   par une version qui allait de 10 en 10 jusqu'à 300 %, ex. 160 %) est ramenée au cran le
//!   plus proche ([`cran_proche`]), puis réécrite ainsi dans `config.json`.
//! - **Molette** ([`suivre_molette`]) : sous Windows, winit rend un cran de molette en
//!   `LineDelta(0, ±1)` (120 unités Windows = 1 ligne) ; egui le multiplie par
//!   `InputOptions::line_scroll_speed` (40 points) puis, Ctrl tenu (`zoom_modifier`), l'étale sur
//!   plusieurs images (`unprocessed_scroll_delta_for_zoom`, lissage de 0,1 s) et le rend en
//!   facteurs `zoom_delta = exp(scroll_zoom_speed × points)` : le produit des facteurs d'un cran
//!   vaut exactement `exp(40 × 1/200)`. On cumule donc `ln(zoom_delta)` divisé par ce
//!   logarithme (= une fraction de cran) et l'on franchit un cran de zoom quand la moitié d'un
//!   cran de molette est arrivée, en retirant un cran entier du cumul : le reste du même cran
//!   ramène le cumul à zéro. Un cran de molette donne ainsi un cran de zoom quelle que soit la
//!   cadence d'images ; un pavé tactile ou une molette libre (fractions de ligne) avance
//!   progressivement, au plus un cran par image. Avec Ctrl, egui ne verse rien dans
//!   `smooth_scroll_delta` : la page ne défile pas pendant le zoom.
//! - **Curseur** ([`curseur`]) : un seul composant pour les deux barres d'état (mode rapide et
//!   vue complète) : « − », curseur 50–300 % aimanté sur les crans (100 % au milieu, comme
//!   Word), « + », pourcentage cliquable.
//! - **Mémoire** ([`SuiviZoom`]) : le zoom part dans `config.json` (`zoomRapide`) une demi-seconde
//!   après son dernier changement, par la session rapide si elle est ouverte, sinon par la vue
//!   complète (le zoom est commun aux deux vues, FR-035).

use std::time::{Duration, Instant};

use egui::{Align, Context, Id, InputOptions, Key, Layout, Modifiers, Pos2, Rect, Sense, Stroke, Ui, vec2};

use crate::redaction::{definir_zoom, zoom};
use crate::theme::Theme;

/// Crans du zoom, croissants (1 = 100 %).
pub const CRANS: [f32; 15] = [
    0.5, 0.6, 0.7, 0.8, 0.9, 1.0, 1.1, 1.2, 1.3, 1.4, 1.5, 1.75, 2.0, 2.5, 3.0,
];

/// Écart sous lequel deux zooms sont le même cran.
const PRES: f32 = 0.001;

/// Cran le plus proche de `z` (à égale distance, le plus petit) ; 100 % pour une valeur
/// illisible.
pub fn cran_proche(z: f32) -> f32 {
    if !z.is_finite() {
        return 1.0;
    }
    let mut meilleur = CRANS[0];
    for c in CRANS {
        if (c - z).abs() < (meilleur - z).abs() - PRES / 10.0 {
            meilleur = c;
        }
    }
    meilleur
}

/// Cran suivant (le dernier reste le dernier).
pub fn cran_suivant(z: f32) -> f32 {
    CRANS
        .iter()
        .copied()
        .find(|&c| c > z + PRES)
        .unwrap_or(CRANS[CRANS.len() - 1])
}

/// Cran précédent (le premier reste le premier).
pub fn cran_precedent(z: f32) -> f32 {
    CRANS
        .iter()
        .rev()
        .copied()
        .find(|&c| c < z - PRES)
        .unwrap_or(CRANS[0])
}

/// Cran à `pas` crans de `z` (négatif : en arrière), borné à la liste.
pub fn crans_plus_loin(z: f32, pas: i32) -> f32 {
    let mut z = cran_proche(z);
    for _ in 0..pas.unsigned_abs() {
        z = if pas > 0 {
            cran_suivant(z)
        } else {
            cran_precedent(z)
        };
    }
    z
}

/// « 150 % » (espace insécable).
pub fn pourcentage(z: f32) -> String {
    format!("{}\u{a0}%", (z * 100.0).round() as i32)
}

/// Rang de 100 % dans [`CRANS`].
const RANG_CENT: usize = 5;

/// Rang (fractionnaire) de `z` dans [`CRANS`] : 1,5 = à mi-chemin du 2ᵉ et du 3ᵉ cran.
fn rang(z: f32) -> f32 {
    let z = if z.is_finite() {
        z.clamp(CRANS[0], CRANS[CRANS.len() - 1])
    } else {
        1.0
    };
    for (i, w) in CRANS.windows(2).enumerate() {
        if z <= w[1] {
            return i as f32 + (z - w[0]) / (w[1] - w[0]);
        }
    }
    (CRANS.len() - 1) as f32
}

/// Zoom au rang (fractionnaire) `r` de [`CRANS`].
#[cfg(test)]
fn zoom_du_rang(r: f32) -> f32 {
    let r = r.clamp(0.0, (CRANS.len() - 1) as f32);
    let i = (r.floor() as usize).min(CRANS.len() - 2);
    CRANS[i] + (CRANS[i + 1] - CRANS[i]) * (r - i as f32)
}

/// Position (0 à 1) du zoom sur le curseur : 100 % au milieu (comme Word), les crans de 50 à
/// 100 % régulièrement sur la moitié gauche, ceux de 100 à 300 % sur la moitié droite.
pub fn position_du_zoom(z: f32) -> f32 {
    let r = rang(z);
    let cent = RANG_CENT as f32;
    let dernier = (CRANS.len() - 1) as f32;
    if r <= cent {
        0.5 * r / cent
    } else {
        0.5 + 0.5 * (r - cent) / (dernier - cent)
    }
}

/// Rang (fractionnaire) d'une position du curseur (0 à 1).
fn rang_de_la_position(p: f32) -> f32 {
    let p = if p.is_finite() { p.clamp(0.0, 1.0) } else { 0.5 };
    let cent = RANG_CENT as f32;
    let dernier = (CRANS.len() - 1) as f32;
    if p <= 0.5 {
        cent * p / 0.5
    } else {
        cent + (dernier - cent) * (p - 0.5) / 0.5
    }
}

/// Zoom (non aimanté) d'une position du curseur (0 à 1).
#[cfg(test)]
pub fn zoom_de_la_position(p: f32) -> f32 {
    zoom_du_rang(rang_de_la_position(p))
}

/// Cran le plus proche d'une position du curseur (le curseur est aimanté).
pub fn zoom_aimante(p: f32) -> f32 {
    let r = rang_de_la_position(p).round() as usize;
    CRANS[r.min(CRANS.len() - 1)]
}

/// Part du cran de molette au-delà de laquelle un cran de zoom est franchi.
pub const SEUIL: f32 = 0.5;
/// Sans molette depuis ce temps (s), une fraction de cran restée en suspens est oubliée.
pub const OUBLI: f64 = 0.5;

/// Fractions de crans de molette reçues, pas encore changées en crans de zoom.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CumulMolette {
    reste: f32,
    dernier: f64,
    passe: Option<u64>,
}

impl CumulMolette {
    /// Ajoute `crans` (fraction signée d'un cran de molette arrivée à cette image) à l'instant
    /// `temps` (s) ; rend le cran de zoom à franchir : +1, −1 ou 0, au plus un par image.
    pub fn avancer(&mut self, crans: f32, temps: f64) -> i32 {
        if crans != 0.0 && crans.is_finite() {
            if temps - self.dernier > OUBLI {
                self.reste = 0.0;
            }
            self.reste += crans;
            self.dernier = temps;
        }
        if self.reste >= SEUIL {
            self.reste -= 1.0;
            1
        } else if self.reste <= -SEUIL {
            self.reste += 1.0;
            -1
        } else {
            0
        }
    }

    /// Reste-t-il un cran à franchir (molette tournée vite : plus d'un cran à la même image) ?
    pub fn en_attente(&self) -> bool {
        self.reste.abs() >= SEUIL
    }
}

/// Fraction de cran de molette que représente un `zoom_delta` d'egui, d'après ses réglages
/// (`ln(zoom_delta) / (line_scroll_speed × scroll_zoom_speed)`).
pub fn crans_de_molette(zoom_delta: f32, options: &InputOptions) -> f32 {
    let cran = options.line_scroll_speed * options.scroll_zoom_speed;
    if zoom_delta.is_nan() || zoom_delta <= 0.0 || zoom_delta.is_infinite() || cran <= 0.0 {
        return 0.0;
    }
    zoom_delta.ln() / cran
}

fn id_cumul() -> Id {
    Id::new("36note-zoom-molette")
}

/// Ctrl+molette (ou pincement) de cette image, pointeur sur la zone (`survol`) : cran de zoom à
/// franchir (+1, −1, 0). Une seule lecture par image, même si plusieurs zones la demandent.
pub fn suivre_molette(ctx: &Context, survol: bool) -> i32 {
    if !survol {
        return 0;
    }
    let passe = ctx.cumulative_pass_nr();
    let mut cumul = ctx
        .data(|d| d.get_temp::<CumulMolette>(id_cumul()))
        .unwrap_or_default();
    if cumul.passe == Some(passe) {
        return 0;
    }
    cumul.passe = Some(passe);
    let options = ctx.options(|o| o.input_options);
    let (delta, temps) = ctx.input(|i| (i.zoom_delta(), i.time));
    let sens = cumul.avancer(crans_de_molette(delta, &options), temps);
    if cumul.en_attente() {
        ctx.request_repaint();
    }
    ctx.data_mut(|d| d.insert_temp(id_cumul(), cumul));
    sens
}

/// Mémoire du zoom dans `config.json` : valeur rangée et envoi en cours.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SuiviZoom {
    /// Zoom rangé dans `config.json` (lu à l'ouverture, puis chaque écriture réussie).
    pub range: f32,
    en_vol: bool,
    change: Option<Instant>,
}

impl SuiviZoom {
    /// Temps de calme avant l'écriture.
    pub const CALME: Duration = Duration::from_millis(500);

    pub fn nouveau(range: f32) -> Self {
        Self {
            range,
            en_vol: false,
            change: None,
        }
    }

    /// Zoom affiché à cet instant : rend le zoom à écrire s'il diffère du zoom rangé depuis
    /// [`Self::CALME`] (une seule écriture à la fois).
    pub fn suivre(&mut self, zoom: f32, maintenant: Instant, ctx: Option<&Context>) -> Option<f32> {
        if (zoom - self.range).abs() < PRES || self.en_vol {
            self.change = None;
            return None;
        }
        let depuis = *self.change.get_or_insert(maintenant);
        let ecoule = maintenant.saturating_duration_since(depuis);
        if ecoule < Self::CALME {
            if let Some(ctx) = ctx {
                ctx.request_repaint_after(Self::CALME - ecoule);
            }
            return None;
        }
        self.en_vol = true;
        Some(zoom)
    }

    /// Réponse du fil d'écriture (pas écrit : nouvel essai au prochain changement suivi).
    pub fn noter(&mut self, zoom: f32, ecrit: bool) {
        self.en_vol = false;
        self.change = None;
        if ecrit {
            self.range = zoom;
        }
    }
}

/// Infobulle du bouton « − ».
pub const AIDE_MOINS: &str = "Zoom arrière (Ctrl+−)";
/// Infobulle du bouton « + ».
pub const AIDE_PLUS: &str = "Zoom avant (Ctrl++)";
/// Infobulle du pourcentage.
pub const AIDE_CENT: &str = "Revenir à 100\u{a0}% (Ctrl+0)";
/// Infobulle du curseur.
pub const AIDE_CURSEUR: &str = "Zoom du texte";

/// Rayon de la poignée ; la piste s'arrête à un rayon des bords pour qu'elle reste entière.
const RAYON: f32 = 5.0;
/// Largeur du curseur de la vue complète : 8 points au moins entre deux crans voisins (les neuf
/// crans de 100 à 300 % se partagent la moitié droite de la piste).
pub const LARGEUR_VUE_COMPLETE: f32 = 18.0 * 8.0 + 2.0 * RAYON;
/// Largeur du curseur du mode rapide : 6 points au moins entre deux crans voisins (sa barre
/// d'état, à 480 points de large, n'a pas la place d'en mettre 8).
pub const LARGEUR_RAPIDE: f32 = 18.0 * 6.0 + 2.0 * RAYON;
/// Côté des boutons « − » et « + ».
const BOUTON: f32 = 16.0;
const ESPACE: f32 = 4.0;

/// Plus petit écart (en points) entre deux crans voisins sur un curseur de cette largeur.
#[cfg(test)]
pub fn ecart_entre_crans(largeur_curseur: f32) -> f32 {
    let piste = largeur_curseur - 2.0 * RAYON;
    let dernier = (CRANS.len() - 1) as f32;
    let cent = RANG_CENT as f32;
    0.5 * piste / cent.max(dernier - cent)
}

/// Largeur du texte « 300 % », pour que la barre ne bouge pas d'un cran à l'autre.
fn largeur_pourcentage(ctx: &Context, taille_texte: f32) -> f32 {
    ctx.fonts(|f| {
        f.layout_no_wrap(
            pourcentage(3.0),
            egui::FontId::proportional(taille_texte),
            egui::Color32::TRANSPARENT,
        )
        .size()
        .x
    })
    .ceil()
}

/// Largeur de tout le réglage (« − », curseur, « + », pourcentage).
pub fn largeur_reglage(ctx: &Context, taille_texte: f32, largeur_curseur: f32) -> f32 {
    BOUTON
        + ESPACE
        + largeur_curseur
        + ESPACE
        + BOUTON
        + 2.0 * ESPACE
        + largeur_pourcentage(ctx, taille_texte)
}

/// Ce que [`curseur`] a dessiné (lu par les tests).
#[cfg_attr(not(test), allow(dead_code))]
pub struct ReponsesZoom {
    pub moins: egui::Response,
    pub curseur: egui::Response,
    pub plus: egui::Response,
    pub pourcentage: egui::Response,
    /// Centre de la poignée du curseur.
    pub poignee: Pos2,
}

/// Réglage du zoom des barres d'état : « − », curseur aimanté, « + », pourcentage cliquable.
/// Lit et change le zoom commun ([`zoom`], [`definir_zoom`]) : il suit donc un zoom changé au
/// clavier ou à la molette. Toujours de gauche à droite, quelle que soit la disposition de `ui`.
/// `largeur_curseur` : [`LARGEUR_VUE_COMPLETE`] ou [`LARGEUR_RAPIDE`].
pub fn curseur(ui: &mut Ui, theme: &Theme, taille_texte: f32, largeur_curseur: f32) -> ReponsesZoom {
    let ctx = ui.ctx().clone();
    let police = egui::FontId::proportional(taille_texte);
    let largeur_texte = largeur_pourcentage(&ctx, taille_texte);
    let hauteur = ui.available_height().max(BOUTON);
    let largeur = largeur_reglage(&ctx, taille_texte, largeur_curseur);
    ui.allocate_ui_with_layout(
        vec2(largeur, hauteur),
        Layout::left_to_right(Align::Center),
        |ui| {
            ui.spacing_mut().item_spacing.x = ESPACE;
            let z = zoom(&ctx);
            let moins = bouton(ui, theme, false).on_hover_text(AIDE_MOINS);
            if moins.clicked() {
                definir_zoom(&ctx, cran_precedent(z));
            }
            let (curseur, poignee) = glissiere(ui, theme, largeur_curseur, hauteur);
            let plus = bouton(ui, theme, true).on_hover_text(AIDE_PLUS);
            if plus.clicked() {
                definir_zoom(&ctx, cran_suivant(zoom(&ctx)));
            }
            ui.add_space(ESPACE);
            let texte = pourcentage(zoom(&ctx));
            let galee = ui.fonts(|f| f.layout_no_wrap(texte.clone(), police.clone(), theme.texte_secondaire));
            let (rect, pourcentage) = ui.allocate_exact_size(vec2(largeur_texte, hauteur), Sense::click());
            let couleur = if pourcentage.hovered() {
                theme.texte
            } else {
                theme.texte_secondaire
            };
            let coin = egui::pos2(rect.left(), rect.center().y - galee.size().y / 2.0);
            ui.painter().galley(coin, galee, couleur);
            let pourcentage = pourcentage.on_hover_text(AIDE_CENT);
            pourcentage.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &texte));
            if pourcentage.clicked() {
                definir_zoom(&ctx, 1.0);
            }
            ReponsesZoom {
                moins,
                curseur,
                plus,
                pourcentage,
                poignee,
            }
        },
    )
    .inner
}

/// Bouton carré « − » ou « + » dessiné au trait.
fn bouton(ui: &mut Ui, theme: &Theme, plus: bool) -> egui::Response {
    let (rect, reponse) = ui.allocate_exact_size(vec2(BOUTON, BOUTON), Sense::click());
    let peintre = ui.painter();
    if reponse.hovered() {
        peintre.rect_filled(rect, 3.0, theme.survol);
    }
    let couleur = if reponse.hovered() {
        theme.texte
    } else {
        theme.texte_secondaire
    };
    let trait_ = Stroke::new(1.5_f32, couleur);
    let c = rect.center();
    let demi = 4.0;
    peintre.line_segment([c - vec2(demi, 0.0), c + vec2(demi, 0.0)], trait_);
    if plus {
        peintre.line_segment([c - vec2(0.0, demi), c + vec2(0.0, demi)], trait_);
    }
    let nom = if plus { "Zoom avant" } else { "Zoom arrière" };
    reponse.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, nom));
    reponse
}

/// Le curseur : piste, repère de 100 % au milieu, poignée ; clic, glisser et ← / → (focus).
fn glissiere(ui: &mut Ui, theme: &Theme, largeur: f32, hauteur: f32) -> (egui::Response, Pos2) {
    let ctx = ui.ctx().clone();
    let (rect, reponse) = ui.allocate_exact_size(vec2(largeur, hauteur), Sense::click_and_drag());
    let rayon = RAYON;
    let piste = Rect::from_x_y_ranges(rect.left() + rayon..=rect.right() - rayon, rect.y_range());
    if let Some(p) = reponse.interact_pointer_pos()
        && (reponse.dragged() || reponse.clicked() || reponse.drag_started())
    {
        let position = (p.x - piste.left()) / piste.width();
        definir_zoom(&ctx, zoom_aimante(position));
    }
    if reponse.has_focus() {
        // ← / → règlent le zoom au lieu de passer le focus au voisin (comme `egui::Slider`).
        ctx.memory_mut(|m| {
            m.set_focus_lock_filter(
                reponse.id,
                egui::EventFilter {
                    horizontal_arrows: true,
                    ..Default::default()
                },
            );
        });
        let (avant, arriere) = ui.input_mut(|i| {
            (
                i.consume_key(Modifiers::NONE, Key::ArrowRight),
                i.consume_key(Modifiers::NONE, Key::ArrowLeft),
            )
        });
        if avant {
            definir_zoom(&ctx, cran_suivant(zoom(&ctx)));
        }
        if arriere {
            definir_zoom(&ctx, cran_precedent(zoom(&ctx)));
        }
    }
    let z = zoom(&ctx);
    let y = rect.center().y;
    let peintre = ui.painter();
    peintre.line_segment(
        [egui::pos2(piste.left(), y), egui::pos2(piste.right(), y)],
        Stroke::new(2.0_f32, theme.bordure),
    );
    let milieu = piste.left() + piste.width() * 0.5;
    peintre.line_segment(
        [egui::pos2(milieu, y - 4.0), egui::pos2(milieu, y + 4.0)],
        Stroke::new(1.0_f32, theme.texte_attenue),
    );
    let poignee = egui::pos2(piste.left() + piste.width() * position_du_zoom(z), y);
    let couleur = if reponse.hovered() || reponse.dragged() || reponse.has_focus() {
        theme.accent
    } else {
        theme.texte_secondaire
    };
    peintre.circle_filled(poignee, rayon, couleur);
    let reponse = reponse.on_hover_text(AIDE_CURSEUR);
    reponse.widget_info(|| egui::WidgetInfo::slider(true, f64::from((z * 100.0).round()), AIDE_CURSEUR));
    (reponse, poignee)
}

/// Essais des barres d'état (FR-123) : à la largeur minimale de la fenêtre, le réglage du zoom
/// tient en entier tout à droite et aucun autre texte ne passe dessous. `bord` : bord droit de
/// l'intérieur de la barre (à un point près) ; `complets` : textes qui doivent rester entiers.
#[cfg(test)]
pub fn verifier_barre_sans_chevauchement(
    ctx: &Context,
    sortie: &egui::FullOutput,
    bord: f32,
    taille_texte: f32,
    largeur_curseur: f32,
    complets: &[&str],
) {
    let gauche_reglage = bord - largeur_reglage(ctx, taille_texte, largeur_curseur);
    assert!(gauche_reglage > 120.0, "le réglage laisse de la place à la barre");
    let mut vus = Vec::new();
    for forme in &sortie.shapes {
        let egui::Shape::Text(t) = &forme.shape else {
            continue;
        };
        let visible = t.visual_bounding_rect().intersect(forme.clip_rect);
        let texte = t.galley.text().to_owned();
        if texte == pourcentage(zoom(ctx)) {
            assert!(
                visible.left() >= gauche_reglage - 1.0 && visible.right() <= bord + 1.5,
                "{texte}\u{a0}: {visible:?}"
            );
        } else if visible.is_positive() {
            assert!(
                visible.right() <= gauche_reglage - 4.0,
                "«\u{a0}{texte}\u{a0}» passe sous le réglage du zoom ({visible:?}, réglage à {gauche_reglage})"
            );
        }
        vus.push(texte);
    }
    for c in complets {
        assert!(
            vus.iter().any(|v| v == c),
            "«\u{a0}{c}\u{a0}» entier, vus\u{a0}: {vus:?}"
        );
    }
    assert!(
        vus.contains(&pourcentage(zoom(ctx))),
        "pourcentage dessiné\u{a0}: {vus:?}"
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mode::Mode;
    use crate::theme::Prereglage;
    use egui::{Event, PointerButton, RawInput};

    #[test]
    fn crans_croissants_de_50_a_300() {
        assert!(CRANS.windows(2).all(|w| w[0] < w[1]));
        assert_eq!((CRANS[0], CRANS[CRANS.len() - 1]), (0.5, 3.0));
        assert!(CRANS.contains(&1.0) && CRANS.contains(&1.75));
        let textes: Vec<String> = CRANS.iter().map(|&c| pourcentage(c)).collect();
        assert_eq!(textes[11], "175\u{a0}%");
        assert_eq!(textes[5], "100\u{a0}%");
    }

    #[test]
    fn suivant_precedent_et_bornes() {
        assert_eq!(cran_suivant(1.0), 1.1);
        assert_eq!(cran_suivant(1.5), 1.75);
        assert_eq!(cran_suivant(1.75), 2.0);
        assert_eq!(cran_precedent(2.0), 1.75);
        assert_eq!(cran_precedent(1.0), 0.9);
        assert_eq!(cran_suivant(3.0), 3.0, "borne haute");
        assert_eq!(cran_precedent(0.5), 0.5, "borne basse");
        // Le zoom égal à un cran à l'arrondi près (1,1 calculé) n'est pas sauté.
        assert_eq!(cran_suivant(1.0 + 0.1 - 1e-6), 1.2);
        assert_eq!(crans_plus_loin(1.0, 3), 1.3);
        assert_eq!(crans_plus_loin(1.0, -30), 0.5);
        assert_eq!(crans_plus_loin(1.0, 30), 3.0);
    }

    #[test]
    fn reglage_ancien_ramene_au_cran_le_plus_proche() {
        // Ancienne liste : 50 à 300 % de 10 en 10.
        for (ancien, attendu) in [
            (1.4, 1.4),
            (1.6, 1.5),
            (1.7, 1.75),
            (1.8, 1.75),
            (1.9, 2.0),
            (2.2, 2.0),
            (2.3, 2.5),
            (2.7, 2.5),
            (2.8, 3.0),
            (0.3, 0.5),
            (9.0, 3.0),
            (f32::NAN, 1.0),
        ] {
            assert_eq!(cran_proche(ancien), attendu, "{ancien}");
        }
        // Chaque cran est son propre cran le plus proche.
        assert!(CRANS.iter().all(|&c| cran_proche(c) == c));
    }

    #[test]
    fn curseur_cent_au_milieu_et_aimante() {
        assert_eq!(position_du_zoom(0.5), 0.0);
        assert_eq!(position_du_zoom(1.0), 0.5);
        assert_eq!(position_du_zoom(3.0), 1.0);
        assert_eq!(zoom_de_la_position(0.5), 1.0);
        assert_eq!(zoom_aimante(0.0), 0.5);
        assert_eq!(zoom_aimante(1.0), 3.0);
        assert_eq!(zoom_aimante(0.51), 1.0, "aimanté sur 100 %");
        // Neuf crans de 100 à 300 % sur la moitié droite : 0,6 → rang 5 + 1,8 → 120 %.
        assert_eq!(zoom_aimante(0.6), 1.2);
        // Crans régulièrement espacés sur chaque moitié.
        assert!((position_du_zoom(0.6) - 0.1).abs() < 1e-6);
        assert!((position_du_zoom(1.75) - (0.5 + 0.5 * 6.0 / 9.0)).abs() < 1e-6);
        assert!(
            (zoom_de_la_position(0.25) - 0.75).abs() < 1e-6,
            "entre deux crans"
        );
        for c in CRANS {
            assert_eq!(zoom_aimante(position_du_zoom(c)), c, "aller-retour {c}");
        }
        assert_eq!(zoom_aimante(f32::NAN), 1.0);
    }

    /// Lissage d'egui (0.32) d'un cran de molette Windows Ctrl tenu : fraction appliquée à chaque
    /// image, jusqu'à moins d'un point restant.
    fn lissage(points: f32, dt: f32) -> Vec<f32> {
        let t = egui::emath::exponential_smooth_factor(0.90, 0.1, dt);
        let mut reste = points;
        let mut parts = Vec::new();
        while reste != 0.0 {
            if reste.abs() < 1.0 {
                parts.push(reste);
                reste = 0.0;
            } else {
                parts.push(t * reste);
                reste -= t * reste;
            }
        }
        parts
    }

    #[test]
    fn plusieurs_petits_zoom_delta_font_un_seul_cran() {
        let options = InputOptions::default();
        for images_par_s in [30.0, 60.0, 144.0, 240.0] {
            let dt = 1.0 / images_par_s;
            let parts = lissage(options.line_scroll_speed, dt);
            assert!(parts.len() > 2, "étalé sur plusieurs images");
            let mut cumul = CumulMolette::default();
            let mut total = 0;
            for (n, points) in parts.iter().enumerate() {
                let delta = (options.scroll_zoom_speed * points).exp();
                total += cumul.avancer(crans_de_molette(delta, &options), f64::from(n as f32 * dt));
            }
            assert_eq!(total, 1, "{images_par_s} images/s");
            // Vers l'arrière, pareil.
            let mut total = 0;
            for (n, points) in parts.iter().enumerate() {
                let delta = (-options.scroll_zoom_speed * points).exp();
                total += cumul.avancer(crans_de_molette(delta, &options), 10.0 + f64::from(n as f32 * dt));
            }
            assert_eq!(total, -1);
        }
    }

    #[test]
    fn pave_tactile_progressif_un_cran_par_image_au_plus() {
        let mut cumul = CumulMolette::default();
        // Trois crans en trente dixièmes : trois crans de zoom, jamais deux à la fois.
        let pas: Vec<i32> = (0..30).map(|n| cumul.avancer(0.1, f64::from(n) * 0.01)).collect();
        assert_eq!(pas.iter().sum::<i32>(), 3);
        assert!(pas.iter().all(|p| (0..=1).contains(p)));
        // Molette lancée : trois crans à la même image passent sur trois images.
        let mut cumul = CumulMolette::default();
        assert_eq!(cumul.avancer(3.0, 1.0), 1);
        assert!(cumul.en_attente());
        assert_eq!(cumul.avancer(0.0, 1.01), 1);
        assert_eq!(cumul.avancer(0.0, 1.02), 1);
        assert!(!cumul.en_attente());
        assert_eq!(cumul.avancer(0.0, 1.03), 0);
        // Une fraction oubliée après un moment sans molette.
        let mut cumul = CumulMolette::default();
        assert_eq!(cumul.avancer(0.4, 1.0), 0);
        assert_eq!(cumul.avancer(0.4, 2.0), 0, "0,4 + 0,4 mais séparés d'une seconde");
    }

    #[test]
    fn suivi_ecrit_apres_le_calme() {
        let mut s = SuiviZoom::nouveau(1.6);
        let t0 = Instant::now();
        // 160 % rangé par une ancienne version, 150 % affiché : réécrit au cran.
        assert_eq!(s.suivre(1.5, t0, None), None);
        assert_eq!(s.suivre(1.5, t0 + Duration::from_millis(600), None), Some(1.5));
        assert_eq!(
            s.suivre(1.5, t0 + Duration::from_millis(700), None),
            None,
            "en vol"
        );
        s.noter(1.5, true);
        assert_eq!(s.range, 1.5);
        assert_eq!(s.suivre(1.5, t0 + Duration::from_secs(2), None), None);
    }

    fn theme() -> Theme {
        Prereglage::Sombre.theme(Mode::Rapide)
    }

    /// Une image avec le seul curseur, rend ce qu'il a dessiné.
    fn image(ctx: &Context, events: Vec<Event>) -> (Rect, Rect, Rect, Rect, Pos2) {
        let t = theme();
        let mut sortie = None;
        let entree = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400.0, 28.0))),
            events,
            ..Default::default()
        };
        let _ = ctx.run(entree, |ctx| {
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ctx, |ui| {
                    let r = curseur(ui, &t, 12.0, LARGEUR_VUE_COMPLETE);
                    sortie = Some((
                        r.moins.rect,
                        r.curseur.rect,
                        r.plus.rect,
                        r.pourcentage.rect,
                        r.poignee,
                    ));
                });
        });
        sortie.unwrap_or((
            Rect::NOTHING,
            Rect::NOTHING,
            Rect::NOTHING,
            Rect::NOTHING,
            Pos2::ZERO,
        ))
    }

    fn clic(p: Pos2) -> Vec<Event> {
        let bouton = |pressed| Event::PointerButton {
            pos: p,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        vec![Event::PointerMoved(p), bouton(true), bouton(false)]
    }

    #[test]
    fn curseur_suit_le_zoom_et_le_change() {
        let ctx = Context::default();
        let (moins, glisse, plus, cent, poignee) = image(&ctx, vec![]);
        assert!(moins.right() < glisse.left() && glisse.right() < plus.left() && plus.right() < cent.left());
        assert!((poignee.x - glisse.center().x).abs() < 0.5, "100 % au milieu");
        // Zoom changé ailleurs (clavier, molette) : la poignée suit.
        definir_zoom(&ctx, 3.0);
        let (.., poignee) = image(&ctx, vec![]);
        assert!(poignee.x > glisse.right() - 6.0, "300 % à droite");
        // Clic sur la piste : cran le plus proche.
        let mut events = clic(egui::pos2(glisse.left() + 5.0, glisse.center().y));
        events.push(Event::PointerGone);
        image(&ctx, events);
        assert_eq!(zoom(&ctx), 0.5);
        // « + » deux fois, « − » une fois.
        image(&ctx, clic(plus.center()));
        image(&ctx, vec![Event::PointerGone]);
        image(&ctx, clic(plus.center()));
        image(&ctx, vec![Event::PointerGone]);
        image(&ctx, clic(moins.center()));
        assert_eq!(zoom(&ctx), 0.6);
        // Clic sur le pourcentage : 100 %.
        image(&ctx, vec![Event::PointerGone]);
        image(&ctx, clic(cent.center()));
        assert_eq!(zoom(&ctx), 1.0);
        // Glisser jusqu'au bout à droite : 300 %.
        image(&ctx, vec![Event::PointerGone]);
        let depart = egui::pos2(glisse.center().x, glisse.center().y);
        image(
            &ctx,
            vec![
                Event::PointerMoved(depart),
                Event::PointerButton {
                    pos: depart,
                    button: PointerButton::Primary,
                    pressed: true,
                    modifiers: Modifiers::NONE,
                },
            ],
        );
        image(
            &ctx,
            vec![Event::PointerMoved(egui::pos2(glisse.right() + 30.0, depart.y))],
        );
        image(
            &ctx,
            vec![Event::PointerMoved(egui::pos2(glisse.right() + 40.0, depart.y))],
        );
        assert_eq!(zoom(&ctx), 3.0);
    }

    #[test]
    fn crans_voisins_assez_espaces_sur_le_curseur() {
        assert!(ecart_entre_crans(LARGEUR_VUE_COMPLETE) >= 8.0 - 1e-4);
        assert!(ecart_entre_crans(LARGEUR_RAPIDE) >= 6.0 - 1e-4);
        // Mesuré sur le curseur dessiné (vue complète) : chaque cran à 8 points au moins du
        // précédent, 100 % au milieu.
        let ctx = Context::default();
        let mut avant: Option<f32> = None;
        for c in CRANS {
            definir_zoom(&ctx, c);
            let (.., glisse, _, _, poignee) = image(&ctx, vec![]);
            assert!((glisse.width() - LARGEUR_VUE_COMPLETE).abs() < 0.5);
            if let Some(x) = avant {
                assert!(poignee.x - x >= 8.0 - 1e-3, "{c} : {} points", poignee.x - x);
            }
            if c == 1.0 {
                assert!((poignee.x - glisse.center().x).abs() < 0.5);
            }
            avant = Some(poignee.x);
        }
    }

    #[test]
    fn fleches_au_focus_sans_perdre_le_focus() {
        let ctx = Context::default();
        let t = theme();
        let passe = |events: Vec<Event>| {
            let mut id = None;
            let entree = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400.0, 28.0))),
                events,
                ..Default::default()
            };
            let _ = ctx.run(entree, |ctx| {
                egui::CentralPanel::default()
                    .frame(egui::Frame::NONE)
                    .show(ctx, |ui| {
                        id = Some(curseur(ui, &t, 12.0, LARGEUR_RAPIDE).curseur.id)
                    });
            });
            id.unwrap_or(Id::NULL)
        };
        let touche = |key| Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        let id = passe(vec![]);
        ctx.memory_mut(|m| m.request_focus(id));
        passe(vec![]);
        passe(vec![touche(Key::ArrowRight)]);
        assert_eq!(zoom(&ctx), 1.1);
        passe(vec![touche(Key::ArrowRight)]);
        assert_eq!(zoom(&ctx), 1.2, "le focus est resté sur le curseur");
        passe(vec![touche(Key::ArrowLeft)]);
        passe(vec![touche(Key::ArrowLeft)]);
        passe(vec![touche(Key::ArrowLeft)]);
        assert_eq!(zoom(&ctx), 0.9);
        assert_eq!(ctx.memory(|m| m.focused()), Some(id));
    }

    #[test]
    fn infobulles_typographiees() {
        for texte in [AIDE_MOINS, AIDE_PLUS, AIDE_CENT, AIDE_CURSEUR] {
            assert!(crate::typographie::defauts(texte).is_empty(), "{texte}");
        }
        assert_eq!(AIDE_CENT, "Revenir à 100\u{a0}% (Ctrl+0)");
    }
}
