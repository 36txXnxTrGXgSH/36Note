//! Tableaux de la vue complète (FR-061, FR-062), par-dessus la grille des notes rapides
//! (`tableau.rs`, FR-036) :
//!
//! - **sélection de cellules** à la souris (glisser d'une cellule à l'autre, Maj+clic) et au
//!   clavier (Maj+flèches ; Maj+← / → depuis une saisie quand le curseur est au bord du
//!   texte), Ctrl+A pour tout le tableau ;
//! - **mise en forme** des cellules choisies (ou de la cellule en saisie) par le ruban et les
//!   raccourcis : une seule décision pour toutes (`copie_tableau::styler_cellules`) ;
//! - **tri** par un clic sur les flèches de l'en-tête (▲ puis ▼) ;
//! - **largeur naturelle** des colonnes et **défilement horizontal** propre au tableau (barre
//!   sous la grille, Maj+molette, la saisie suit la cellule) ;
//! - **presse-papiers** : copier / couper des cellules (texte tabulé + CF_HTML avec les
//!   couleurs), coller dans un tableau (grille posée depuis la cellule visée, tableau agrandi,
//!   couleurs ramenées à la palette) ou hors d'un tableau (nouveau tableau). Des cellules à
//!   images copiées **dans 36Note** se recollent avec leurs images, en copies (nouveau fichier,
//!   nouvelle clé, D-064) : le presse-papiers du système ne porte que le texte et le HTML, la
//!   copie est gardée en mémoire le temps de la session ([`DERNIERE_COPIE`]).
//!
//! Le mode rapide ne change pas : tout est réservé à la page.

use egui::{
    Context, CornerRadius, Event, Id, ImeEvent, Key, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2,
};
use note36_core::copie_tableau::{self, CelluleCollee, Rectangle, StyleCellules};
use note36_core::lignes::Position;
use note36_core::modele::TableData;
use note36_core::styles::Attribut;

use super::{Redaction, html, tableau};
use crate::theme::Theme;

thread_local! {
    /// Dernières cellules copiées dans 36Note **avec leurs images** (D-064, comme
    /// `CopieTableau.derniereCopie` d'Android 1.27) : leur texte tabulé (fins de ligne `\n`, sans
    /// la dernière) et l'extrait, images d'origine comprises. En mémoire seulement — le fil
    /// d'interface, seul à copier et coller —, jamais écrites ; `None` si la dernière copie
    /// n'avait pas d'image (le collage ordinaire suffit alors).
    static DERNIERE_COPIE: std::cell::RefCell<Option<(String, TableData)>> =
        const { std::cell::RefCell::new(None) };
}

thread_local! {
    /// Dernier tableau entier copié ou coupé dans une page : HTML et texte mis au presse-papiers, et
    /// le tableau. Sans lui, une seule colonne, un guillemet, l'en-tête ou la mise en forme des
    /// cellules se perdaient au collage. En mémoire seulement, comme [`DERNIERE_COPIE`].
    static DERNIER_TABLEAU: std::cell::RefCell<Option<(String, String, TableData)>> =
        const { std::cell::RefCell::new(None) };
}

/// Garde `table`, dont `html` et `texte` viennent d'être mis au presse-papiers.
pub(super) fn garder_tableau(html: String, texte: &str, table: TableData) {
    DERNIER_TABLEAU.with(|d| *d.borrow_mut() = Some((html, texte_compare(texte), table)));
}

/// Le tableau de [`DERNIER_TABLEAU`], si `texte` collé et le HTML du presse-papiers sont bien les
/// siens : le même texte copié ailleurs depuis reste du texte.
fn tableau_garde(texte: &str) -> Option<TableData> {
    let cherche = texte_compare(texte);
    DERNIER_TABLEAU.with(|d| {
        let d = d.borrow();
        let (html, _, table) = d.as_ref().filter(|(_, t, _)| *t == cherche)?;
        let lu = html::lire_presse_papiers()?;
        (html::fragment_cf_html(&lu).unwrap_or(&lu) == html).then(|| table.clone())
    })
}

/// Texte tabulé comparable : `\r\n` en `\n`, sans les fins de ligne finales.
fn texte_compare(texte: &str) -> String {
    texte.replace("\r\n", "\n").trim_end_matches('\n').to_owned()
}

/// Les cellules de [`DERNIERE_COPIE`], si `texte` collé est bien ce qui avait été copié.
fn copie_correspondant(texte: &str) -> Option<TableData> {
    let cherche = texte_compare(texte);
    DERNIERE_COPIE.with(|d| {
        d.borrow()
            .as_ref()
            .filter(|(copie, _)| *copie == cherche)
            .map(|(_, t)| t.clone())
    })
}

/// `texte` est-il celui de la dernière copie de cellules à images (D-064) ?
pub(super) fn copie_avec_images(texte: &str) -> bool {
    copie_correspondant(texte).is_some()
}

/// Hauteur de la barre de défilement d'un tableau large, à 100 %.
pub const HAUTEUR_BARRE: f32 = 8.0;
/// Largeur de la zone de tri au bord droit d'une cellule d'en-tête, à 100 %.
pub const ZONE_TRI: f32 = 16.0;

/// Cellules choisies dans le tableau de la ligne `ligne`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SelectionCellules {
    pub ligne: usize,
    pub ancre: (usize, usize),
    pub fin: (usize, usize),
}

impl SelectionCellules {
    pub fn rectangle(&self) -> Rectangle {
        Rectangle::entre(self.ancre, self.fin)
    }
}

/// Cellule voisine de `(l, c)` dans la direction de la flèche, bornée au tableau.
fn voisine((l, c): (usize, usize), touche: Key, lignes: usize, colonnes: usize) -> (usize, usize) {
    match touche {
        Key::ArrowUp => (l.saturating_sub(1), c),
        Key::ArrowDown => ((l + 1).min(lignes.saturating_sub(1)), c),
        Key::ArrowLeft => (l, c.saturating_sub(1)),
        Key::ArrowRight => (l, (c + 1).min(colonnes.saturating_sub(1))),
        _ => (l, c),
    }
}

impl Redaction {
    /// Cellules visées par la mise en forme : les cellules choisies, sinon la cellule en
    /// saisie ; en page seulement.
    pub(super) fn cellules_visees(&self) -> Option<(usize, Vec<(usize, usize)>)> {
        self.page.as_ref()?;
        if let Some(s) = &self.cellules {
            return Some((s.ligne, s.rectangle().liste().collect()));
        }
        self.cellule.as_ref().map(|c| (c.ligne, vec![(c.l, c.c)]))
    }

    /// Met en forme les cellules visées ; faux s'il n'y en a pas (la mise en forme va alors au
    /// texte). La saisie ouverte garde le focus.
    pub(super) fn styler_cellules_visees(&mut self, style: &StyleCellules) -> bool {
        let Some((n, cellules)) = self.cellules_visees() else {
            return false;
        };
        self.edition.modifier_tableau(n, |t| {
            copie_tableau::styler_cellules(t, &cellules, style);
        });
        if let Some(c) = self.cellule.as_mut() {
            c.focus = true;
        }
        true
    }

    /// État du ruban quand des cellules sont visées.
    pub(super) fn etat_cellules(&self, etat: &mut super::ruban::EtatRuban) {
        let Some((n, cellules)) = self.cellules_visees() else {
            return;
        };
        let Some(t) = self.edition.tableau(n) else {
            return;
        };
        let en = |a: Attribut| copie_tableau::cellules_en(t, &cellules, a);
        etat.mise_en_forme = true;
        etat.selection = true;
        etat.gras = en(Attribut::Gras);
        etat.italique = en(Attribut::Italique);
        etat.souligne = en(Attribut::Souligne);
        etat.barre = en(Attribut::Barre);
        etat.exposant = en(Attribut::Exposant);
        etat.indice = en(Attribut::Indice);
        let premiere = cellules.iter().find_map(|&(l, c)| t.portions_a(l, c).first());
        etat.taille = premiere.and_then(|p| p.taille_pt);
        etat.couleur = premiere.and_then(|p| p.color_index);
        etat.surligneur = premiere.and_then(|p| p.highlight);
        etat.effacer = cellules.iter().any(|&(l, c)| !t.portions_a(l, c).is_empty());
        etat.puces = false;
        etat.numeros = false;
        etat.titre = None;
        etat.tableau = false;
    }

    /// Décalage horizontal du tableau de la ligne `n` (borné à sa largeur).
    pub(super) fn decalage_x(&self, n: usize, grille: &tableau::Grille) -> f32 {
        let visible = self.largeur_tableaux.unwrap_or(f32::INFINITY);
        let max = (grille.largeur() - visible).max(0.0);
        self.defilement_x.get(&n).copied().unwrap_or(0.0).clamp(0.0, max)
    }

    /// Le tableau dépasse-t-il la largeur de la page ?
    pub(super) fn tableau_large(&self, grille: &tableau::Grille) -> bool {
        self.page.is_some() && self.largeur_tableaux.is_some_and(|l| grille.largeur() > l + 0.5)
    }

    /// Ramène la cellule en saisie dans la partie visible d'un tableau large.
    pub(super) fn suivre_cellule(&mut self, n: usize, grille: &tableau::Grille) {
        let (Some(cel), Some(visible)) = (self.cellule.as_ref(), self.largeur_tableaux) else {
            return;
        };
        if cel.ligne != n || !self.tableau_large(grille) {
            return;
        }
        let r = grille.cellule(cel.l, cel.c);
        let mut dx = self.decalage_x(n, grille);
        if r.left() < dx {
            dx = r.left();
        } else if r.right() > dx + visible {
            dx = r.right() - visible;
        }
        self.defilement_x.insert(n, dx);
    }

    /// Molette horizontale (ou Maj+molette) au-dessus d'un tableau large.
    pub(super) fn defiler_tableau(&mut self, ui: &mut Ui, n: usize, grille: &tableau::Grille, cadre: Rect) {
        if !self.tableau_large(grille) || !ui.rect_contains_pointer(cadre) {
            return;
        }
        let d = ui.input_mut(|i| std::mem::take(&mut i.smooth_scroll_delta.x));
        if d != 0.0 {
            let dx = self.decalage_x(n, grille) - d;
            self.defilement_x.insert(n, dx);
            let dx = self.decalage_x(n, grille);
            self.defilement_x.insert(n, dx);
        }
    }

    /// Barre de défilement sous un tableau large, de `gauche` sur la largeur de la page.
    pub(super) fn barre_tableau(
        &mut self,
        ui: &mut Ui,
        n: usize,
        grille: &tableau::Grille,
        gauche: f32,
        haut: f32,
        theme: &Theme,
    ) {
        let Some(visible) = self.largeur_tableaux else {
            return;
        };
        if !self.tableau_large(grille) {
            return;
        }
        let piste = Rect::from_min_size(
            pos2(gauche, haut + 2.0),
            vec2(visible, (HAUTEUR_BARRE - 3.0) * self.zoom),
        );
        let total = grille.largeur();
        let reponse = ui.interact(piste, Id::new(("36note-defilement-tableau", n)), Sense::drag());
        if reponse.dragged() {
            let dx = self.decalage_x(n, grille) + reponse.drag_delta().x * total / visible;
            self.defilement_x.insert(n, dx);
        }
        let dx = self.decalage_x(n, grille);
        let pouce = Rect::from_min_size(
            pos2(gauche + dx / total * visible, piste.top()),
            vec2((visible * visible / total).max(24.0), piste.height()),
        );
        ui.painter()
            .rect_filled(piste, CornerRadius::same(3), theme.fond_panneau);
        let teinte = if reponse.hovered() || reponse.dragged() {
            theme.texte_secondaire
        } else {
            theme.texte_attenue
        };
        ui.painter().rect_filled(pouce, CornerRadius::same(3), teinte);
    }

    /// Sélection des cellules et flèches de tri, peintes par-dessus la grille.
    pub(super) fn peindre_cellules(
        &self,
        peintre: &egui::Painter,
        n: usize,
        coin: Pos2,
        grille: &tableau::Grille,
        theme: &Theme,
    ) {
        if self.page.is_none() {
            return;
        }
        if let Some(table) = self.edition.tableau(n)
            && table.header_row
        {
            for c in 0..grille.bords.len().saturating_sub(1) {
                let r = grille.cellule(0, c).translate(coin.to_vec2());
                let x = r.right() - ZONE_TRI * self.zoom / 2.0;
                let (haut, bas, teinte) = match self.tri {
                    Some((ligne, colonne, croissant)) if ligne == n && colonne == c => {
                        (croissant, !croissant, theme.accent_texte)
                    }
                    _ => (true, true, theme.texte_attenue),
                };
                let t = 3.0 * self.zoom;
                let y = r.center().y;
                if haut {
                    peintre.add(egui::Shape::convex_polygon(
                        vec![pos2(x - t, y - 1.0), pos2(x + t, y - 1.0), pos2(x, y - 1.0 - t)],
                        teinte,
                        Stroke::NONE,
                    ));
                }
                if bas {
                    peintre.add(egui::Shape::convex_polygon(
                        vec![pos2(x - t, y + 1.0), pos2(x + t, y + 1.0), pos2(x, y + 1.0 + t)],
                        teinte,
                        Stroke::NONE,
                    ));
                }
            }
        }
        let Some(s) = self.cellules.filter(|s| s.ligne == n) else {
            return;
        };
        let r = s.rectangle();
        let haut_gauche = grille.cellule(r.l0, r.c0).translate(coin.to_vec2());
        let bas_droite = grille.cellule(r.l1, r.c1).translate(coin.to_vec2());
        let zone = Rect::from_min_max(haut_gauche.min, bas_droite.max);
        peintre.rect_filled(zone, 0.0, theme.selection.gamma_multiply(0.6));
        peintre.rect_stroke(zone, 0.0, Stroke::new(1.5_f32, theme.accent), StrokeKind::Inside);
    }

    /// Le point (dans la cellule `(l, c)`, coordonnées du tableau) tombe-t-il sur les flèches de
    /// tri d'une cellule d'en-tête ?
    pub(super) fn sur_le_tri(
        &self,
        n: usize,
        l: usize,
        c: usize,
        local: egui::Vec2,
        grille: &tableau::Grille,
    ) -> bool {
        self.page.is_some()
            && l == 0
            && self.edition.tableau(n).is_some_and(|t| t.header_row)
            && local.x >= grille.cellule(0, c).right() - ZONE_TRI * self.zoom
    }

    /// Clic sur les flèches de tri : croissant, puis décroissant au clic suivant.
    pub(super) fn trier(&mut self, ui: &Ui, n: usize, c: usize) {
        let croissant = !matches!(self.tri, Some((ligne, colonne, true)) if ligne == n && colonne == c);
        self.appliquer_au_tableau(ui, n, move |t| t.trier_par_colonne(c, croissant));
        self.tri = Some((n, c, croissant));
    }

    /// Appui sur une cellule (page) : Maj+clic étend la sélection depuis la cellule en saisie ou
    /// l'ancre ; sinon la saisie s'ouvre et un glisser choisira un rectangle. Rend vrai si
    /// l'appui a été pris.
    pub(super) fn appui_cellule(&mut self, ui: &Ui, zone: Id, n: usize, l: usize, c: usize) -> bool {
        if self.page.is_none() {
            return false;
        }
        let maj = ui.input(|i| i.modifiers.shift);
        let ancre = match (&self.cellules, &self.cellule) {
            (Some(s), _) if s.ligne == n => Some(s.ancre),
            (_, Some(cel)) if cel.ligne == n => Some((cel.l, cel.c)),
            _ => None,
        };
        if maj && let Some(ancre) = ancre {
            self.choisir_cellules(ui.ctx(), zone, n, ancre, (l, c));
            return true;
        }
        self.cellules = None;
        self.glisse = Some((n, l, c));
        false
    }

    /// Glisser commencé sur une cellule : passé sur une autre, il choisit le rectangle.
    pub(super) fn glisser_cellules(&mut self, ui: &Ui, zone: Id, sous: Option<(usize, usize, usize)>) {
        if !ui.input(|i| i.pointer.primary_down()) {
            self.glisse = None;
            return;
        }
        let (Some((n0, l0, c0)), Some((n, l, c))) = (self.glisse, sous) else {
            return;
        };
        if n == n0 && (l, c) != (l0, c0) {
            self.choisir_cellules(ui.ctx(), zone, n, (l0, c0), (l, c));
        }
    }

    fn choisir_cellules(
        &mut self,
        ctx: &Context,
        zone: Id,
        n: usize,
        ancre: (usize, usize),
        fin: (usize, usize),
    ) {
        self.cellules = Some(SelectionCellules { ligne: n, ancre, fin });
        self.cellule = None;
        self.edition.ancre = None;
        ctx.memory_mut(|m| m.request_focus(zone));
    }

    /// Depuis la saisie d'une cellule : Maj+↑ / ↓, ou Maj+← / → au bord du texte, passent en
    /// sélection de cellules (rend la direction prise).
    pub(super) fn maj_fleche_en_saisie(&self, ui: &mut Ui, id: Id, texte: &str) -> Option<Key> {
        self.page.as_ref()?;
        let curseur = egui::TextEdit::load_state(ui.ctx(), id)
            .and_then(|e| e.cursor.char_range())
            .map(|r| (r.primary.index, r.secondary.index));
        let n = texte.chars().count();
        let au_debut = curseur.is_none_or(|(a, b)| a == 0 && b == 0);
        let a_la_fin = curseur.is_none_or(|(a, b)| a == n && b == n);
        let mut prise = None;
        ui.input_mut(|i| {
            for (touche, permis) in [
                (Key::ArrowUp, true),
                (Key::ArrowDown, true),
                (Key::ArrowLeft, au_debut),
                (Key::ArrowRight, a_la_fin),
            ] {
                if prise.is_none() && permis && i.consume_key(egui::Modifiers::SHIFT, touche) {
                    prise = Some(touche);
                }
            }
        });
        prise
    }

    /// Passe de la saisie de `(l, c)` à une sélection étendue d'un pas vers `touche`.
    pub(super) fn etendre_depuis_saisie(&mut self, ctx: &Context, n: usize, l: usize, c: usize, touche: Key) {
        let Some(t) = self.edition.tableau(n) else {
            return;
        };
        let fin = voisine((l, c), touche, t.nb_lignes(), t.nb_colonnes());
        self.cellules = Some(SelectionCellules {
            ligne: n,
            ancre: (l, c),
            fin,
        });
        self.cellule = None;
        self.focus_demande = true;
        let _ = ctx;
    }

    /// Un événement quand des cellules sont choisies : `Some(modifié)` s'il est pris, `None`
    /// pour le laisser au texte (Ctrl+B, Ctrl+Z…).
    pub(super) fn traiter_cellules(&mut self, ui: &Ui, evenement: &Event, theme: &Theme) -> Option<bool> {
        let s = self.cellules?;
        let n = s.ligne;
        let Some(t) = self.edition.tableau(n) else {
            self.cellules = None;
            return None;
        };
        let (nl, nc) = (t.nb_lignes(), t.nb_colonnes());
        let r = s.rectangle();
        match evenement {
            Event::Copy => {
                self.copier_cellules(ui.ctx(), theme);
                Some(false)
            }
            Event::Cut => {
                self.copier_cellules(ui.ctx(), theme);
                Some(self.vider_cellules())
            }
            Event::Paste(texte) => {
                if self.coller_copie_avec_images(ui, n, r.l0, r.c0, texte) {
                    return Some(false);
                }
                self.coller_dans_tableau(ui, n, r.l0, r.c0, texte);
                Some(true)
            }
            Event::Text(texte) | Event::Ime(ImeEvent::Commit(texte))
                if !texte.chars().any(char::is_control) =>
            {
                let (l, c) = s.fin;
                let texte = texte.clone();
                self.preedition.clear();
                self.edition
                    .modifier_tableau(n, |t| t.definir_cellule(l, c, &texte));
                self.cellules = None;
                self.ouvrir_cellule(n, l, c);
                Some(true)
            }
            Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } => {
                let ctrl = modifiers.command && !modifiers.alt;
                match key {
                    Key::ArrowUp | Key::ArrowDown | Key::ArrowLeft | Key::ArrowRight if !ctrl => {
                        let fin = voisine(s.fin, *key, nl, nc);
                        if modifiers.shift {
                            self.cellules = Some(SelectionCellules { fin, ..s });
                        } else {
                            self.cellules = None;
                            self.ouvrir_cellule(n, fin.0, fin.1);
                        }
                        Some(false)
                    }
                    Key::A if ctrl => {
                        self.cellules = Some(SelectionCellules {
                            ligne: n,
                            ancre: (0, 0),
                            fin: (nl.saturating_sub(1), nc.saturating_sub(1)),
                        });
                        Some(false)
                    }
                    Key::Escape => {
                        self.cellules = None;
                        self.edition.aller(Position::new(n + 1, 0), false);
                        Some(true)
                    }
                    // Retour arrière sur des lignes (ou des colonnes) entières : elles sont
                    // supprimées, le tableau entier s'il est tout pris ; sinon, comme Suppr, le
                    // texte des cellules est effacé (FR-148).
                    Key::Backspace => Some(self.supprimer_rangees_choisies(nl, nc)),
                    Key::Delete => Some(self.vider_cellules()),
                    Key::Enter | Key::F2 => {
                        self.cellules = None;
                        self.ouvrir_cellule(n, s.fin.0, s.fin.1);
                        Some(false)
                    }
                    _ if ctrl => None,
                    _ => Some(false),
                }
            }
            _ => None,
        }
    }

    /// Retour arrière sur des cellules choisies (FR-148) : des lignes entières sont supprimées,
    /// des colonnes entières aussi ; tout le tableau pris, il disparaît. Une autre sélection est
    /// vidée de son texte, comme Suppr. Vrai si la note a changé.
    fn supprimer_rangees_choisies(&mut self, nl: usize, nc: usize) -> bool {
        let Some(s) = self.cellules else {
            return false;
        };
        let (n, r) = (s.ligne, s.rectangle());
        let lignes_entieres = r.c0 == 0 && r.c1 + 1 >= nc;
        let colonnes_entieres = r.l0 == 0 && r.l1 + 1 >= nl;
        if !lignes_entieres && !colonnes_entieres {
            return self.vider_cellules();
        }
        self.cellules = None;
        if lignes_entieres && colonnes_entieres {
            self.focus_demande = true;
            return self.edition.supprimer_tableau(n);
        }
        let change = self.edition.modifier_tableau(n, |t| {
            if lignes_entieres {
                for l in (r.l0..=r.l1).rev() {
                    t.supprimer_ligne(l);
                }
            } else {
                for c in (r.c0..=r.c1).rev() {
                    t.supprimer_colonne(c);
                }
            }
        });
        // La saisie reprend dans la cellule voisine de ce qui a été supprimé.
        if let Some(t) = self.edition.tableau(n) {
            let (l, c) = if lignes_entieres {
                (r.l0.min(t.nb_lignes().saturating_sub(1)), 0)
            } else {
                (0, r.c0.min(t.nb_colonnes().saturating_sub(1)))
            };
            self.ouvrir_cellule(n, l, c);
        }
        change
    }

    /// Clavier quand le curseur est à droite d'un tableau (FR-148) : `Some` si l'événement est
    /// pris (vrai : la note a changé). Entrée ou la frappe ouvrent un paragraphe sous le
    /// tableau ; ← ou ↑ reviennent dans sa dernière cellule ; → ou ↓ passent à la ligne
    /// suivante ; Retour arrière choisit le tableau entier (un second l'efface).
    pub(super) fn touche_apres_tableau(&mut self, ui: &Ui, evenement: &Event) -> Option<bool> {
        let n = self.apres_tableau?;
        let Some(t) = self.edition.tableau(n) else {
            self.apres_tableau = None;
            return None;
        };
        let (nl, nc) = (t.nb_lignes(), t.nb_colonnes());
        let ms = Self::millisecondes(ui);
        let ouvrir = |r: &mut Redaction| {
            r.apres_tableau = None;
            r.edition.enregistrer(ms, false);
            r.edition.ouvrir_paragraphe_apres(n);
        };
        match evenement {
            Event::Text(texte) | Event::Ime(ImeEvent::Commit(texte))
                if !texte.chars().any(char::is_control) =>
            {
                self.preedition.clear();
                ouvrir(self);
                self.edition.inserer(texte);
                self.edition.enregistrer(ms, true);
                Some(true)
            }
            // Le collage suit son chemin ordinaire dans ce paragraphe : grille, mise en forme.
            Event::Paste(_) => {
                ouvrir(self);
                None
            }
            Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } => {
                if modifiers.command || modifiers.alt {
                    // Ctrl+Z, Ctrl+V… : le texte les traite, le curseur quitte le tableau.
                    self.apres_tableau = None;
                    return None;
                }
                match key {
                    Key::Enter => {
                        ouvrir(self);
                        self.edition.enregistrer(ms, false);
                        Some(true)
                    }
                    Key::ArrowLeft | Key::ArrowUp => {
                        self.apres_tableau = None;
                        self.ouvrir_cellule(n, nl.saturating_sub(1), nc.saturating_sub(1));
                        Some(false)
                    }
                    Key::ArrowRight | Key::ArrowDown | Key::Escape => {
                        self.apres_tableau = None;
                        self.edition.aller(Position::new(n + 1, 0), false);
                        Some(false)
                    }
                    Key::Backspace => {
                        self.apres_tableau = None;
                        self.edition.selectionner_ligne(n, false);
                        Some(false)
                    }
                    _ => Some(false),
                }
            }
            _ => None,
        }
    }

    /// Efface le texte (et la mise en forme) des cellules choisies ; vrai si quelque chose a
    /// changé.
    fn vider_cellules(&mut self) -> bool {
        let Some(s) = self.cellules else {
            return false;
        };
        let r = s.rectangle();
        self.edition.modifier_tableau(s.ligne, |t| {
            for (l, c) in r.liste() {
                if t.rows.get(l).is_some_and(|ligne| c < ligne.len()) {
                    t.rows[l][c].clear();
                    t.definir_portions_cellule(l, c, Vec::new());
                }
            }
        })
    }

    /// Ctrl+C sur des cellules : texte tabulé (`\r\n`) et `<table>` HTML avec les couleurs.
    pub(super) fn copier_cellules(&self, ctx: &Context, theme: &Theme) {
        let _ = theme;
        let Some(s) = self.cellules else {
            return;
        };
        let Some(t) = self.edition.tableau(s.ligne) else {
            return;
        };
        let mut extrait = copie_tableau::extraire(t, s.rectangle());
        let texte = copie_tableau::vers_texte(&extrait, "\r\n");
        // Les images restent dans 36Note (D-064) : gardées pour un collage ici, jamais dans le
        // HTML (un « [image] » relu par `grille_collee` deviendrait du texte de cellule).
        let images = std::mem::take(&mut extrait.cell_images);
        let fragment = copie_tableau::vers_html(&extrait, html::css_teinte);
        DERNIERE_COPIE.with(|d| {
            *d.borrow_mut() = (!images.is_empty()).then(|| {
                extrait.cell_images = images;
                (texte_compare(&texte), extrait)
            });
        });
        if !html::ecrire_presse_papiers(&fragment, &texte) {
            ctx.copy_text(texte);
        }
    }

    /// Grille à coller pour le texte `texte` qu'egui vient de coller : le `<table>` du HTML du
    /// presse-papiers s'il redonne ce texte (couleurs), sinon le texte tabulé, sinon le texte
    /// dans une seule cellule.
    fn grille_collee(texte: &str) -> Vec<Vec<CelluleCollee>> {
        let tabulee = copie_tableau::depuis_texte(texte);
        if let Some(grille) = html::lire_presse_papiers().and_then(|h| html::importer_tableau(&h)) {
            let memes = |g: &Vec<Vec<CelluleCollee>>| match &tabulee {
                Some(t) => t.len() == g.len() && t.first().map(Vec::len) == g.first().map(Vec::len),
                None => g.len() * g.first().map_or(0, Vec::len) == 1,
            };
            if memes(&grille) {
                return grille;
            }
        }
        match tabulee {
            Some(g) => copie_tableau::grille_sans_couleur(g),
            None => vec![vec![CelluleCollee::texte(texte.trim_end_matches(['\r', '\n']))]],
        }
    }

    /// Colle dans le tableau de la ligne `n` à partir de la cellule (`l`, `c`) ; une borne
    /// dépassée affiche la raison et ne change rien.
    pub(super) fn coller_dans_tableau(&mut self, ui: &Ui, n: usize, l: usize, c: usize, texte: &str) {
        let grille = Self::grille_collee(texte);
        let mut refus = None;
        self.edition.modifier_tableau(n, |t| {
            refus = copie_tableau::coller(t, l, c, &grille).err();
        });
        if let Some(refus) = refus {
            self.avis = Some((ui.input(|i| i.time), refus.message()));
        } else {
            let hauteur = grille.len().max(1) - 1;
            let largeur = grille.iter().map(Vec::len).max().unwrap_or(1).max(1) - 1;
            self.cellules = Some(SelectionCellules {
                ligne: n,
                ancre: (l, c),
                fin: (l + hauteur, c + largeur),
            });
            self.cellule = None;
            self.focus_demande = true;
        }
    }

    /// `texte` collé dans le tableau de la ligne `n` à partir de (`l`, `c`) est-il une copie de
    /// cellules à images faite ici (D-064) ? Si oui, le propriétaire en copie les fichiers puis
    /// les colle d'un coup (`ActionImage::CollerCellules`) — ou, au-delà des bornes, la raison du
    /// refus s'affiche — et vrai est rendu : le texte ne doit pas être collé en plus.
    pub(super) fn coller_copie_avec_images(
        &mut self,
        ui: &Ui,
        n: usize,
        l: usize,
        c: usize,
        texte: &str,
    ) -> bool {
        let Some(source) = copie_correspondant(texte) else {
            return false;
        };
        let (Some(t), Some(bloc)) = (
            self.edition.tableau(n),
            self.edition.doc.ligne(n).map(|v| v.bloc.id.clone()),
        ) else {
            return false;
        };
        let mut essai = t.clone();
        if let Err(refus) = copie_tableau::coller_tableau(&mut essai, l, c, &source) {
            self.avis = Some((ui.input(|i| i.time), refus.message()));
            return true;
        }
        self.action_image = Some(super::image_vue::ActionImage::CollerCellules { bloc, l, c, source });
        true
    }

    /// Colle `source` (cellules copiées dans 36Note, leurs images déjà dupliquées, D-064) à
    /// partir de (`l`, `c`) du tableau `bloc` et choisit les cellules collées ; faux si le
    /// tableau a disparu ou si le collage dépasse les bornes. L'étape d'annulation est à
    /// enregistrer par l'appelant.
    pub fn coller_cellules_copiees(&mut self, bloc: &str, l: usize, c: usize, source: &TableData) -> bool {
        let Some(n) = self.edition.ligne_du_bloc_id(bloc) else {
            return false;
        };
        if self.edition.tableau(n).is_none() {
            return false;
        }
        let mut colle = false;
        self.edition.modifier_tableau(n, |t| {
            colle = copie_tableau::coller_tableau(t, l, c, source).is_ok();
        });
        if colle {
            let hauteur = source.rows.len().max(1) - 1;
            let largeur = source.rows.iter().map(Vec::len).max().unwrap_or(1).max(1) - 1;
            self.cellules = Some(SelectionCellules {
                ligne: n,
                ancre: (l, c),
                fin: (l + hauteur, c + largeur),
            });
            self.cellule = None;
            self.image_cellule = None;
            self.focus_demande = true;
        }
        colle
    }

    /// Collage d'une grille hors d'un tableau (texte tabulé, comme Android) : un nouveau
    /// tableau sans en-tête à la ligne du curseur ; un tableau entier copié ou coupé ici revient tel
    /// quel. Faux si le texte n'est pas une grille, ou si
    /// le presse-papiers porte pour lui un HTML sans tableau (Word, page web : ses tabulations
    /// sont des puces ou des retraits, le HTML est collé à la place, FR-122), ou du texte autour
    /// d'un tableau : ses paragraphes ne sont pas des rangées.
    pub(super) fn coller_un_tableau(&mut self, texte: &str) -> bool {
        if self.page.is_none() {
            return false;
        }
        if let Some(table) = tableau_garde(texte) {
            self.edition.inserer_table(table);
            return true;
        }
        if !texte.contains('\t')
            || copie_tableau::depuis_texte(texte).is_none()
            || html::html_sans_tableau(texte)
        {
            return false;
        }
        let rangees = copie_tableau::depuis_texte(texte).map_or(0, |g| g.len());
        if texte.lines().any(|l| !l.is_empty() && !l.contains('\t'))
            && html::lire_presse_papiers()
                .and_then(|h| html::importer_tableau(&h))
                .is_some_and(|g| g.len() != rangees)
        {
            return false;
        }
        let grille = Self::grille_collee(texte);
        let mut table = TableData {
            rows: vec![vec![String::new()]],
            header_row: false,
            ..TableData::default()
        };
        if copie_tableau::coller(&mut table, 0, 0, &grille).is_err() {
            return false;
        }
        self.edition.inserer_table(table);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mode::Mode;
    use crate::redaction::html::FAUX_PRESSE_PAPIERS;
    use crate::redaction::vue_page::EnTete;
    use crate::theme::Prereglage;
    use note36_core::lignes::Document;
    use note36_core::modele::{Block, BlockType, StyleSpan};

    fn theme() -> Theme {
        Prereglage::Sombre.theme(Mode::Complete)
    }

    fn avec_tableau(lignes: &[&[&str]]) -> Redaction {
        let table = TableData {
            rows: lignes
                .iter()
                .map(|l| l.iter().map(|c| (*c).to_owned()).collect())
                .collect(),
            header_row: true,
            ..TableData::default()
        };
        let doc = Document::depuis_blocs(vec![
            Block {
                text: "avant".into(),
                ..Block::default()
            },
            Block {
                genre: BlockType::Table,
                table: Some(table),
                ..Block::default()
            },
            Block {
                text: "après".into(),
                ..Block::default()
            },
        ]);
        Redaction::en_page(doc, EnTete::default())
    }

    fn table(r: &Redaction) -> TableData {
        r.edition.tableau(1).cloned().unwrap_or_default()
    }

    fn touche(key: Key, shift: bool, ctrl: bool) -> Event {
        Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers {
                shift,
                ctrl,
                command: ctrl,
                ..Default::default()
            },
        }
    }

    /// Fait passer des événements par la zone (une image egui, zone ayant le focus).
    fn traiter(r: &mut Redaction, ctx: &Context, evenements: &[Event]) {
        let t = theme();
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                for e in evenements {
                    if r.traiter_cellules(ui, e, &t).is_none() {
                        r.traiter(ui, e, &t, None, 10, None);
                    }
                    r.edition.enregistrer(0, false);
                }
            });
        });
    }

    #[test]
    fn selection_au_clavier_mise_en_forme_et_effacement() {
        let ctx = Context::default();
        let mut r = avec_tableau(&[&["Article", "Qté"], &["Papier", "12"], &["Encre", "4"]]);
        r.cellules = Some(SelectionCellules {
            ligne: 1,
            ancre: (1, 0),
            fin: (1, 0),
        });
        traiter(
            &mut r,
            &ctx,
            &[
                touche(Key::ArrowDown, true, false),
                touche(Key::ArrowRight, true, false),
            ],
        );
        let s = r.cellules.unwrap_or(SelectionCellules {
            ligne: 0,
            ancre: (0, 0),
            fin: (0, 0),
        });
        assert_eq!(s.rectangle(), Rectangle::entre((1, 0), (2, 1)));
        // Gras par le ruban : une seule décision pour les quatre cellules.
        let mut t = table(&r);
        t.definir_portions_cellule(
            1,
            0,
            vec![StyleSpan {
                bold: true,
                ..StyleSpan::nouvelle(0, 6)
            }],
        );
        r.edition.modifier_tableau(1, |x| *x = t.clone());
        r.agir(&ctx, super::super::barre::Action::Basculer(Attribut::Gras), 1.0);
        assert!(copie_tableau::cellules_en(
            &table(&r),
            &[(1, 0), (1, 1), (2, 0), (2, 1)],
            Attribut::Gras
        ));
        assert!(r.etat_ruban().gras);
        r.agir_ruban(&ctx, super::super::ruban::ActionRuban::Couleur(Some(5)), 2.0);
        assert_eq!(table(&r).portions_a(2, 1)[0].color_index, Some(5));
        assert!(
            table(&r).portions_a(0, 0).is_empty(),
            "l'en-tête n'est pas choisi"
        );
        // Suppr vide les cellules ; une annulation les rend.
        traiter(&mut r, &ctx, &[touche(Key::Delete, false, false)]);
        assert_eq!(table(&r).rows[2], ["", ""]);
        assert!(r.edition.annuler());
        assert_eq!(table(&r).rows[2], ["Encre", "4"]);
        // Une frappe remplace la cellule de fin et ouvre la saisie.
        r.cellules = Some(s);
        traiter(&mut r, &ctx, &[Event::Text("Z".into())]);
        assert_eq!(table(&r).rows[2][1], "Z");
        assert!(r.cellules.is_none());
        assert_eq!(r.cellule.as_ref().map(|c| (c.l, c.c)), Some((2, 1)));
    }

    #[test]
    fn copier_coller_des_cellules() {
        let ctx = Context::default();
        let mut r = avec_tableau(&[&["Article", "Qté"], &["Papier", "12"]]);
        let mut t = table(&r);
        t.definir_portions_cellule(
            1,
            0,
            vec![StyleSpan {
                color_index: Some(1),
                ..StyleSpan::nouvelle(0, 6)
            }],
        );
        r.edition.modifier_tableau(1, |x| *x = t.clone());
        r.cellules = Some(SelectionCellules {
            ligne: 1,
            ancre: (0, 0),
            fin: (1, 1),
        });
        traiter(&mut r, &ctx, &[Event::Copy]);
        let ecrit = FAUX_PRESSE_PAPIERS
            .with(|f| f.borrow().clone())
            .unwrap_or_default();
        assert_eq!(ecrit.1, "Article\tQté\r\nPapier\t12");
        assert!(ecrit.0.contains(&format!(
            "<td style=\"color:{}\">Papier</td>",
            html::css_teinte(1)
        )));
        assert!(ecrit.0.starts_with("<table"));
        // Coller en (1, 1) : le tableau s'agrandit, la couleur suit, la sélection couvre le collage.
        r.cellules = Some(SelectionCellules {
            ligne: 1,
            ancre: (1, 1),
            fin: (1, 1),
        });
        traiter(&mut r, &ctx, &[Event::Paste(ecrit.1.clone())]);
        let t = table(&r);
        assert_eq!((t.nb_lignes(), t.nb_colonnes()), (3, 3));
        assert_eq!(t.rows[2], ["", "Papier", "12"]);
        assert_eq!(t.portions_a(2, 1)[0].color_index, Some(1));
        assert_eq!(
            r.cellules.map(|s| s.rectangle()),
            Some(Rectangle::entre((1, 1), (2, 2)))
        );
        // Texte tabulé d'ailleurs (pas de HTML) : sans couleur, efface la couleur existante.
        FAUX_PRESSE_PAPIERS.with(|f| *f.borrow_mut() = None);
        r.cellules = Some(SelectionCellules {
            ligne: 1,
            ancre: (2, 1),
            fin: (2, 1),
        });
        traiter(&mut r, &ctx, &[Event::Paste("x\ty".into())]);
        assert_eq!(table(&r).rows[2], ["", "x", "y"]);
        assert!(table(&r).portions_a(2, 1).is_empty());
        // Couper : copié puis vidé.
        traiter(&mut r, &ctx, &[Event::Cut]);
        assert_eq!(table(&r).rows[2], ["", "", ""]);
        // Borne : trop large, rien ne change, le message s'affiche.
        let large = vec!["c"; 101].join("\t");
        traiter(&mut r, &ctx, &[Event::Paste(large)]);
        assert_eq!(table(&r).nb_colonnes(), 3);
        assert_eq!(
            r.avis.map(|(_, a)| a),
            Some("Tableau trop large (100 colonnes au plus)")
        );
    }

    #[test]
    fn grille_collee_hors_d_un_tableau_devient_un_tableau() {
        let ctx = Context::default();
        let mut r = avec_tableau(&[&["a"]]);
        r.edition.aller(Position::new(0, 5), false);
        FAUX_PRESSE_PAPIERS.with(|f| *f.borrow_mut() = None);
        traiter(&mut r, &ctx, &[Event::Paste("Nom\tNote\r\nAnne\t3\r\n".into())]);
        let blocs = r.edition.doc.blocs();
        let nouveau = blocs
            .iter()
            .filter_map(|b| b.table.as_ref())
            .find(|t| t.rows.len() == 2);
        let Some(nouveau) = nouveau else {
            panic!("nouveau tableau attendu : {blocs:?}")
        };
        assert_eq!(nouveau.rows[1], ["Anne", "3"]);
        assert!(!nouveau.header_row);
        // Du texte sans tabulation se colle comme du texte.
        let avant = r.edition.doc.blocs().len();
        traiter(&mut r, &ctx, &[Event::Paste("simple".into())]);
        assert_eq!(r.edition.doc.blocs().len(), avant);
    }

    /// FR-122 : un document Word (liste à puces : « -\tFarine » dans le texte brut) se colle
    /// par son HTML — titre gras, italique, gras, liste à puces —, jamais en tableau ; un HTML
    /// de tableur (avec `<table>`) ou un texte tabulé sans HTML donnent toujours un tableau.
    #[test]
    fn document_word_colle_par_son_html_et_non_en_tableau() {
        use crate::redaction::html::tests::{TEXTE_WORD, cf_html_word};
        let ctx = Context::default();
        let mut r = avec_tableau(&[&["a"]]);
        r.edition.aller(Position::new(2, 5), false);
        traiter(&mut r, &ctx, &[touche(Key::Enter, false, false)]);
        FAUX_PRESSE_PAPIERS.with(|f| *f.borrow_mut() = Some((cf_html_word(), TEXTE_WORD.into())));
        traiter(&mut r, &ctx, &[Event::Paste(TEXTE_WORD.into())]);
        let blocs = r.edition.doc.blocs();
        assert_eq!(
            blocs.iter().filter(|b| b.genre == BlockType::Table).count(),
            1,
            "aucun tableau de plus : {blocs:?}"
        );
        let resume: Vec<(BlockType, &str)> = blocs[2..]
            .iter()
            .map(|b| (b.genre.clone(), b.text.as_str()))
            .collect();
        assert_eq!(
            resume,
            [
                (
                    BlockType::Text,
                    "après\nRecette du gâteau\nUn texte avec de l'italique et du gras."
                ),
                (BlockType::Bullet, "Farine\nSucre"),
                (BlockType::Text, "Fin."),
            ]
        );
        let styles: Vec<(i32, i32, bool, bool)> = blocs[2]
            .spans
            .iter()
            .map(|s| (s.start, s.end, s.bold, s.italic))
            .collect();
        assert_eq!(
            styles,
            [(6, 23, true, false), (43, 51, false, true), (58, 62, true, false)]
        );

        // Tableur : HTML avec `<table>` et texte tabulé → un tableau, comme avant.
        let excel = "<html><body><table><!--StartFragment--><tr><td>Nom</td><td>Note</td></tr>\
            <tr><td>Anne</td><td>3</td></tr><!--EndFragment--></table></body></html>";
        FAUX_PRESSE_PAPIERS.with(|f| *f.borrow_mut() = Some((excel.into(), String::new())));
        let avant = r.edition.doc.blocs().len();
        traiter(&mut r, &ctx, &[Event::Paste("Nom\tNote\r\nAnne\t3\r\n".into())]);
        let tableaux = r
            .edition
            .doc
            .blocs()
            .iter()
            .filter(|b| b.genre == BlockType::Table)
            .count();
        assert_eq!(tableaux, 2, "le tableur reste un tableau");
        assert!(r.edition.doc.blocs().len() > avant);
        // Page web sans tableau dont le texte brut porte une tabulation : le HTML l'emporte.
        let web = "<p>Prix <b>bas</b></p><ul><li>un</li></ul>";
        FAUX_PRESSE_PAPIERS.with(|f| *f.borrow_mut() = Some((web.into(), String::new())));
        let avant = r.edition.doc.blocs().len();
        traiter(&mut r, &ctx, &[Event::Paste("Prix bas\n\tun".into())]);
        let blocs = r.edition.doc.blocs();
        assert_eq!(
            blocs.iter().filter(|b| b.genre == BlockType::Table).count(),
            2,
            "pas de tableau pour la page web"
        );
        assert!(blocs.len() > avant);
        assert!(
            blocs
                .iter()
                .any(|b| b.genre == BlockType::Bullet && b.text == "un")
        );
        FAUX_PRESSE_PAPIERS.with(|f| *f.borrow_mut() = None);
    }

    #[test]
    fn tri_par_l_en_tete_et_defilement() {
        let ctx = Context::default();
        let mut r = avec_tableau(&[&["Nom", "N"], &["b", "2"], &["a", "10"]]);
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                r.trier(ui, 1, 1);
                assert_eq!(table(&r).rows[1], ["b", "2"], "croissant, numérique");
                r.trier(ui, 1, 1);
                assert_eq!(table(&r).rows[1], ["a", "10"], "puis décroissant");
            });
        });
        assert_eq!(r.tri, Some((1, 1, false)));
        // Défilement borné à la largeur du tableau.
        let mut t = TableData::de_taille(2, 30, true);
        t.rows[0][29] = "fin".into();
        let mesures = tableau::MesuresCellule {
            avance: 7.0,
            interligne: 15.0,
        };
        let grille = tableau::Grille::de(&t, mesures, 1.0, 20.0, None);
        r.largeur_tableaux = Some(400.0);
        assert!(r.tableau_large(&grille));
        r.defilement_x.insert(1, 1e9);
        assert_eq!(r.decalage_x(1, &grille), grille.largeur() - 400.0);
        r.cellule = Some(tableau::CelluleEnCours {
            ligne: 1,
            l: 0,
            c: 0,
            texte: String::new(),
            focus: false,
        });
        r.suivre_cellule(1, &grille);
        assert_eq!(
            r.decalage_x(1, &grille),
            0.0,
            "la saisie ramène sa cellule en vue"
        );
        r.page = None;
        assert!(
            !r.tableau_large(&grille),
            "mode rapide : jamais de défilement propre"
        );
    }
}
