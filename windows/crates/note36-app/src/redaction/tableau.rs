//! Tableaux dans les notes rapides (FR-036) : grille compacte (texte 13 px, rangées de 20 px à
//! 100 %, bordures `bordure`, en-tête en gras) posée sur une ligne logique numérotée.
//!
//! Le tableau reste un bloc `TABLE` atomique du document : le curseur du texte le saute. On le
//! remplit cellule par cellule : un clic ouvre un petit champ de saisie sur la cellule
//! ([`CelluleEnCours`]) ; Tab / Maj+Tab passent à la cellule suivante / précédente (Tab sur la
//! dernière ajoute une ligne), Entrée et ↓ descendent, ↑ monte, Échap ou ↓ depuis la dernière
//! ligne ressortent sous le tableau. Les portions des cellules (couleurs venues d'ailleurs) sont
//! affichées et suivent le texte (`definir_cellule`), jamais perdues.
//!
//! Le texte d'une cellule passe à la ligne dans la largeur de sa colonne, comme sur Android
//! (FR-122) : la rangée grandit d'une ligne de texte par ligne repliée ([`rangees_de_texte`] imite
//! le repli d'egui, la police étant à chasse fixe), et le texte est centré verticalement dans sa
//! rangée, à sa hauteur naturelle — l'accent des capitales (« É ») n'est plus rogné en haut.
//!
//! Images des cellules (FR-141, D-064) : sous le texte de la cellule, l'une sous l'autre, à
//! gauche. Taille automatique (`largeurPc` 0) : la taille d'origine bornée à la largeur d'une
//! colonne ([`IMAGE_AUTO_MAX`]) ; une taille choisie élargit la colonne. Si le tableau est réduit
//! à la largeur de la zone (note rapide), l'image l'est avec sa colonne. Le texte d'une cellule
//! qui a des images est centré dans sa bande, en haut de la cellule ([`Grille::bande_texte`]) ;
//! une cellule à images sans texte n'a pas de bande, sauf en saisie.

use egui::text::LayoutJob;
use std::collections::BTreeMap;

use egui::{Painter, Pos2, Rect, Stroke, Vec2, pos2, vec2};
use note36_core::modele::{ImageRef, StyleSpan, TableData};

use super::mise_en_forme::{self, Effet};
use super::polices::Polices;
use super::rendu::Gabarit;
use crate::theme::Theme;

/// Bornes d'un tableau (au-delà : message, rien n'est ajouté) : celles du cœur, définies une
/// seule fois (`note36_core::operations`).
pub use note36_core::operations::{COLONNES_MAX, LIGNES_MAX};
/// Message affiché quand une borne est atteinte.
pub const AVIS_BORNES: &str = "Un tableau compte au plus 5 000 lignes et 100 colonnes.";

/// Taille du texte des cellules à 100 %.
const TAILLE_CELLULE: f32 = 13.0;
/// Marge intérieure gauche et droite d'une cellule à 100 %.
const MARGE_CELLULE: f32 = 6.0;
/// Largeur d'une colonne à 100 % : au moins, au plus.
const COLONNE_MIN: f32 = 48.0;
const COLONNE_MAX: f32 = 260.0;
/// Espace laissé sous la grille avant la ligne suivante.
pub const ESPACE_SOUS: f32 = 4.0;
/// Largeur au plus d'une image de cellule en taille automatique, à 100 % : celle d'une colonne
/// (FR-141).
pub const IMAGE_AUTO_MAX: f32 = COLONNE_MAX;
/// Espace sous le texte d'une cellule et sous chacune de ses images, à 100 %.
const ESPACE_IMAGE: f32 = 4.0;
/// Cadre d'une image de cellule sans dimensions connues, à 100 %.
const IMAGE_INCONNUE: Vec2 = vec2(48.0, 36.0);

/// Taille d'une image de cellule avant d'être bornée à sa colonne : `largeurPc` s'il est choisi,
/// sinon la taille d'origine (D-062 : un pixel d'image par pixel d'écran) bornée à
/// [`IMAGE_AUTO_MAX`] ; le tout au zoom.
pub fn taille_image_cellule(image: &ImageRef, pixels_par_point: f32, zoom: f32) -> Vec2 {
    if image.width <= 0 || image.height <= 0 {
        return IMAGE_INCONNUE * zoom;
    }
    let ppp = if pixels_par_point.is_finite() && pixels_par_point > 0.0 {
        pixels_par_point
    } else {
        1.0
    };
    let largeur = if image.largeur_pc > 0 {
        image.largeur_pc.min(crate::images::LARGEUR_PC_MAX) as f32
    } else {
        (image.width as f32 / ppp).min(IMAGE_AUTO_MAX)
    } * zoom;
    vec2(largeur, largeur * image.height as f32 / image.width as f32)
}

/// Gabarit des cellules : 13 px et rangées de 20 px à 100 % (22 × 13 / 14, arrondi).
pub fn gabarit_cellule(polices: Polices, zoom: f32) -> Gabarit {
    Gabarit {
        polices,
        zoom: zoom * TAILLE_CELLULE / 14.0,
    }
}

/// Géométrie d'un tableau affiché.
#[derive(Clone, Debug, PartialEq)]
pub struct Grille {
    /// Abscisse (depuis le bord gauche du tableau) de chaque bord de colonne : `n + 1` valeurs.
    pub bords: Vec<f32>,
    /// Ordonnée (depuis le haut du tableau) de chaque bord de rangée : `lignes + 1` valeurs.
    pub hauts: Vec<f32>,
    /// Hauteur d'une rangée d'une seule ligne de texte.
    pub rangee: f32,
    pub lignes: usize,
    /// Marge intérieure d'une cellule.
    pub marge: f32,
    /// Images des cellules (FR-141) : rectangles depuis le coin du tableau, dans l'ordre de la
    /// cellule.
    pub images: BTreeMap<(usize, usize), Vec<Rect>>,
    /// Hauteur de la bande de texte des cellules qui ont des images.
    bandes: BTreeMap<(usize, usize), f32>,
}

/// Mesures de la police des cellules : avance d'un caractère (chasse fixe) et hauteur naturelle
/// d'une ligne de texte.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MesuresCellule {
    pub avance: f32,
    pub interligne: f32,
}

/// Colonnes qu'occupe un caractère dans la police à chasse fixe : 2 pour les caractères larges
/// (japonais, chinois, coréen, pleine chasse, émojis : une police de secours, FR-135), 1 sinon.
/// Un peu plus large que le vrai glyphe (≈ 1,8 avance) : la cellule a de la marge, jamais trop
/// peu.
pub fn colonnes(c: char) -> usize {
    match u32::from(c) {
        0x1100..=0x115F
        | 0x2E80..=0x303E
        | 0x3041..=0x33FF
        | 0x3400..=0x4DBF
        | 0x4E00..=0x9FFF
        | 0xA000..=0xA4CF
        | 0xA960..=0xA97F
        | 0xAC00..=0xD7A3
        | 0xF900..=0xFAFF
        | 0xFE30..=0xFE4F
        | 0xFF00..=0xFF60
        | 0xFFE0..=0xFFE6
        | 0x1F300..=0x1F64F
        | 0x1F900..=0x1FAFF
        | 0x20000..=0x3FFFD => 2,
        _ => 1,
    }
}

/// Largeur d'un texte en colonnes ([`colonnes`]).
pub fn largeur_en_colonnes(texte: &str) -> usize {
    texte.chars().map(colonnes).sum()
}

/// Nombre de lignes qu'occupe `texte` replié à `capacite` colonnes par ligne (un caractère
/// large en compte deux : [`colonnes`]) : chaque `\n` commence une ligne, et une ligne trop
/// longue se coupe comme egui le fait (`epaint::text::text_layout::line_break`) : après le
/// dernier blanc qui tient (pas l'espace insécable), à défaut après un tiret, une ponctuation,
/// enfin n'importe où.
pub fn rangees_de_texte(texte: &str, capacite: usize) -> usize {
    let capacite = capacite.max(1);
    let mut total = 0;
    for paragraphe in texte.split('\n') {
        let mut rangees = 1;
        // Colonne où commence la rangée courante.
        let mut debut = 0;
        let mut colonne = 0;
        // Colonne qui suit le dernier blanc, tiret, ponctuation, caractère quelconque vus
        // depuis `debut`.
        let mut candidats: [Option<usize>; 4] = [None; 4];
        for c in paragraphe.chars() {
            let fin = colonne + colonnes(c);
            if fin - debut > capacite
                && let Some(k) = candidats.iter().flatten().next().copied()
            {
                rangees += 1;
                debut = k;
                for candidat in &mut candidats {
                    *candidat = candidat.filter(|&x| x > debut);
                }
            }
            let rang = if c.is_whitespace() && c != '\u{a0}' {
                Some(0)
            } else if c == '-' {
                Some(1)
            } else if c.is_ascii_punctuation() {
                Some(2)
            } else {
                None
            };
            if let Some(r) = rang {
                candidats[r] = Some(fin);
            }
            candidats[3] = Some(fin);
            colonne = fin;
        }
        total += rangees;
    }
    total.max(1)
}

impl Grille {
    /// [`Grille::avec_images`] à un pixel d'écran par point (essais).
    #[cfg(test)]
    pub fn de(
        table: &TableData,
        mesures: MesuresCellule,
        zoom: f32,
        rangee: f32,
        largeur_max: Option<f32>,
    ) -> Self {
        Self::avec_images(table, mesures, zoom, rangee, largeur_max, 1.0, None)
    }

    /// Colonnes d'après le plus long texte de chacune (chasse fixe : nombre de colonnes ×
    /// avance, un caractère large en vaut deux) et les images de leurs cellules, bornées, puis
    /// réduites ensemble si le tableau dépasse `largeur_max` ; rangées d'après le texte replié et
    /// les images de leur plus haute cellule. Les images sont à `pixels_par_point` (leur taille
    /// d'origine en dépend, D-062). `saisie` : la cellule en saisie (ligne, colonne), dont la
    /// bande de texte est gardée même vide.
    pub fn avec_images(
        table: &TableData,
        mesures: MesuresCellule,
        zoom: f32,
        rangee: f32,
        largeur_max: Option<f32>,
        pixels_par_point: f32,
        saisie: Option<(usize, usize)>,
    ) -> Self {
        let MesuresCellule { avance, interligne } = mesures;
        let nb = table.nb_colonnes().max(1);
        let marge = MARGE_CELLULE * zoom;
        let mut largeurs = vec![COLONNE_MIN * zoom; nb];
        for ligne in &table.rows {
            for (c, cellule) in ligne.iter().enumerate().take(nb) {
                let plus_longue = cellule.split('\n').map(largeur_en_colonnes).max().unwrap_or(0);
                let voulu = plus_longue as f32 * avance + 2.0 * marge + 1.0;
                largeurs[c] = largeurs[c].max(voulu.min(COLONNE_MAX * zoom));
            }
        }
        // Images : leur taille, puis leur colonne élargie pour elles (une taille choisie peut
        // dépasser la largeur d'une colonne de texte).
        let mut tailles: BTreeMap<(usize, usize), Vec<Vec2>> = BTreeMap::new();
        for (cle, liste) in &table.cell_images {
            let Some((l, c)) = TableData::analyser_cle(cle) else {
                continue;
            };
            if c >= nb || l >= table.nb_lignes() || liste.is_empty() {
                continue;
            }
            let t: Vec<Vec2> = liste
                .iter()
                .map(|i| taille_image_cellule(i, pixels_par_point, zoom))
                .collect();
            for taille in &t {
                largeurs[c] = largeurs[c].max(taille.x + 2.0 * marge + 1.0);
            }
            tailles.insert((l, c), t);
        }
        let total: f32 = largeurs.iter().sum();
        if let Some(max) = largeur_max
            && total > max
            && max > 0.0
        {
            let rapport = max / total;
            for l in &mut largeurs {
                *l = (*l * rapport).max(16.0);
            }
        }
        let mut bords = Vec::with_capacity(nb + 1);
        let mut x = 0.0;
        bords.push(x);
        for l in largeurs {
            x += l.round();
            bords.push(x);
        }
        let lignes = table.nb_lignes().max(1);
        let espace = ESPACE_IMAGE * zoom;
        // Images bornées à leur colonne (réduite avec le tableau), proportions gardées.
        let mut images: BTreeMap<(usize, usize), Vec<Rect>> = BTreeMap::new();
        let mut bandes = BTreeMap::new();
        let mut hauteurs_images: BTreeMap<(usize, usize), f32> = BTreeMap::new();
        for (&(l, c), t) in &tailles {
            let utile = (bords[c + 1] - bords[c] - 2.0 * marge - 1.0).max(1.0);
            let bornees: Vec<Vec2> = t
                .iter()
                .map(|taille| {
                    if taille.x > utile {
                        vec2(utile, (taille.y * utile / taille.x).max(1.0))
                    } else {
                        *taille
                    }
                })
                .collect();
            let texte = table
                .rows
                .get(l)
                .and_then(|r| r.get(c))
                .map_or("", String::as_str);
            // Sans texte et hors saisie, aucune ligne de texte n'est réservée : l'image part du
            // haut de la cellule, à la marge (revue de FR-141 : une bande vide restait au-dessus).
            let bande = if texte.is_empty() && saisie != Some((l, c)) {
                marge.round().max(1.0)
            } else {
                let replis = if texte.is_empty() {
                    1
                } else {
                    rangees_de_texte(texte, capacite(bords[c + 1] - bords[c] - 2.0 * marge, avance))
                };
                (rangee + (replis - 1) as f32 * interligne).round()
            };
            bandes.insert((l, c), bande);
            hauteurs_images.insert(
                (l, c),
                bande + bornees.iter().map(|t| t.y.round() + espace).sum::<f32>(),
            );
            images.insert(
                (l, c),
                bornees
                    .into_iter()
                    .map(|t| Rect::from_min_size(Pos2::ZERO, t.round()))
                    .collect(),
            );
        }
        let mut hauts = Vec::with_capacity(lignes + 1);
        let mut y = 0.0;
        hauts.push(y);
        for l in 0..lignes {
            let replis = table.rows.get(l).map_or(1, |ligne| {
                ligne
                    .iter()
                    .enumerate()
                    .take(nb)
                    .filter(|(_, texte)| !texte.is_empty())
                    .map(|(c, texte)| {
                        let utile = bords[c + 1] - bords[c] - 2.0 * marge;
                        rangees_de_texte(texte, capacite(utile, avance))
                    })
                    .max()
                    .unwrap_or(1)
            });
            let mut hauteur = (rangee + (replis - 1) as f32 * interligne).round();
            for c in 0..nb {
                if let Some(h) = hauteurs_images.get(&(l, c)) {
                    hauteur = hauteur.max(*h);
                }
            }
            y += hauteur;
            hauts.push(y);
        }
        // Les images à leur place : sous la bande de texte, à la marge de gauche.
        for (&(l, c), rects) in &mut images {
            let mut y = hauts[l] + bandes.get(&(l, c)).copied().unwrap_or(rangee);
            for r in rects.iter_mut() {
                *r = Rect::from_min_size(pos2(bords[c] + marge, y), r.size());
                y += r.height() + espace;
            }
        }
        Self {
            bords,
            hauts,
            rangee,
            lignes,
            marge,
            images,
            bandes,
        }
    }

    /// Où se peint et se saisit le texte de la cellule (`l`, `c`) : toute la cellule, ou la
    /// bande au-dessus de ses images (FR-141).
    pub fn bande_texte(&self, l: usize, c: usize) -> Rect {
        let r = self.cellule(l, c);
        match self.bandes.get(&(l, c)) {
            Some(h) => Rect::from_min_size(r.min, vec2(r.width(), *h)),
            None => r,
        }
    }

    /// Image de cellule sous un point (depuis le coin du tableau) : cellule et rang.
    pub fn image_au_point(&self, p: Pos2) -> Option<(usize, usize, usize)> {
        self.images
            .iter()
            .find_map(|(&(l, c), rects)| rects.iter().position(|r| r.contains(p)).map(|k| (l, c, k)))
    }

    /// Rectangle de l'image `k` de la cellule (`l`, `c`), depuis le coin du tableau.
    pub fn rect_image(&self, l: usize, c: usize, k: usize) -> Option<Rect> {
        self.images.get(&(l, c)).and_then(|r| r.get(k)).copied()
    }

    pub fn largeur(&self) -> f32 {
        self.bords.last().copied().unwrap_or(0.0)
    }

    /// Hauteur de la grille, bordure du bas comprise.
    pub fn hauteur(&self) -> f32 {
        self.bas() + 1.0
    }

    /// Bas de la dernière rangée.
    fn bas(&self) -> f32 {
        self.hauts.last().copied().unwrap_or(0.0)
    }

    /// Haut de la rangée `l` (bas du tableau au-delà).
    pub fn haut(&self, l: usize) -> f32 {
        self.hauts.get(l).copied().unwrap_or_else(|| self.bas())
    }

    /// Largeur où se replie le texte de la colonne `c` (marges ôtées).
    pub fn largeur_texte(&self, c: usize) -> f32 {
        let r = self.cellule(0, c);
        (r.width() - 2.0 * self.marge).max(1.0)
    }

    /// Rectangle de la cellule (`l`, `c`), depuis le coin du tableau.
    pub fn cellule(&self, l: usize, c: usize) -> Rect {
        let x0 = self.bords.get(c).copied().unwrap_or(0.0);
        let x1 = self.bords.get(c + 1).copied().unwrap_or(x0);
        Rect::from_min_max(pos2(x0, self.haut(l)), pos2(x1, self.haut(l + 1)))
    }

    /// Rangée à l'ordonnée `y` (depuis le haut du tableau), bornée au tableau.
    pub fn rangee_a(&self, y: f32) -> usize {
        self.hauts
            .partition_point(|&h| h <= y)
            .saturating_sub(1)
            .min(self.lignes.saturating_sub(1))
    }

    /// Cellule sous un point (depuis le coin du tableau).
    pub fn cellule_au_point(&self, p: Vec2) -> Option<(usize, usize)> {
        if p.x < 0.0 || p.y < 0.0 || p.x >= self.largeur() || p.y >= self.bas() {
            return None;
        }
        let c = self.bords.windows(2).position(|b| p.x >= b[0] && p.x < b[1])?;
        Some((self.rangee_a(p.y), c))
    }
}

/// Caractères par ligne dans une largeur utile (une avance nulle : pas de repli).
fn capacite(utile: f32, avance: f32) -> usize {
    if avance <= 0.0 {
        return usize::MAX;
    }
    ((utile + 0.01) / avance).floor().max(1.0) as usize
}

/// Texte d'une cellule mis en forme d'après ses portions (en-tête : en gras), replié à
/// `largeur`, à la hauteur de ligne naturelle de la police (FR-122 : une hauteur de rangée
/// imposée posait le haut des glyphes au bord de la cellule, et la cellule rognait l'accent des
/// capitales).
pub fn job_cellule(
    texte: &str,
    portions: &[StyleSpan],
    entete: bool,
    theme: &Theme,
    g: Gabarit,
    largeur: f32,
) -> LayoutJob {
    let mut job = LayoutJob {
        wrap: egui::text::TextWrapping {
            max_width: largeur.max(1.0),
            ..Default::default()
        },
        ..LayoutJob::default()
    };
    let format = |effet: &Effet| egui::TextFormat {
        line_height: None,
        ..effet.format(theme, g)
    };
    let morceaux = mise_en_forme::morceaux(texte, portions, &[], theme);
    if morceaux.is_empty() {
        job.append("", 0.0, format(&Effet::default()));
    }
    for (a, b, mut effet) in morceaux {
        effet.gras |= entete;
        job.append(&texte[a..b], 0.0, format(&effet));
    }
    job
}

/// Coin où peindre le texte `galley` d'une cellule `rect` : marge à gauche, centré en hauteur.
pub fn origine_texte(rect: Rect, marge: f32, galley: &egui::Galley) -> Pos2 {
    pos2(rect.left() + marge, rect.center().y - galley.size().y / 2.0)
}

/// Une cellule en cours de saisie.
#[derive(Clone, Debug, PartialEq)]
pub struct CelluleEnCours {
    /// Ligne logique du tableau dans le document.
    pub ligne: usize,
    pub l: usize,
    pub c: usize,
    pub texte: String,
    /// Le champ doit prendre le focus (première image).
    pub focus: bool,
}

/// Peint la grille du tableau `table` au coin `coin` : seules les rangées dans `visible`. La
/// cellule `sauf` (en cours de saisie) n'est pas peinte : son champ la recouvre.
#[allow(clippy::too_many_arguments)]
pub fn peindre(
    peintre: &Painter,
    ui: &egui::Ui,
    coin: Pos2,
    grille: &Grille,
    table: &TableData,
    theme: &Theme,
    g: Gabarit,
    visible: Rect,
    sauf: Option<(usize, usize)>,
) {
    let cadre = Rect::from_min_size(coin, vec2(grille.largeur(), grille.hauteur() - 1.0));
    let trait_ = Stroke::new(1.0_f32, theme.bordure);
    let premiere = grille.rangee_a(visible.top() - coin.y);
    let derniere = (grille.rangee_a(visible.bottom() - coin.y) + 1).min(grille.lignes);
    if table.header_row && premiere == 0 {
        let entete = grille.cellule(0, 0).translate(coin.to_vec2());
        peintre.rect_filled(
            Rect::from_min_max(entete.min, pos2(cadre.right(), entete.bottom())),
            0.0,
            theme.fond_panneau,
        );
    }
    for l in premiere..derniere {
        let entete = table.header_row && l == 0;
        for c in 0..grille.bords.len().saturating_sub(1) {
            if sauf == Some((l, c)) {
                continue;
            }
            let Some(texte) = table.rows.get(l).and_then(|r| r.get(c)) else {
                continue;
            };
            if texte.is_empty() {
                continue;
            }
            let rect = grille.bande_texte(l, c).translate(coin.to_vec2());
            let job = job_cellule(
                texte,
                table.portions_a(l, c),
                entete,
                theme,
                g,
                grille.largeur_texte(c),
            );
            let galley = ui.fonts(|f| f.layout_job(job));
            let ou = origine_texte(rect, grille.marge, &galley);
            // Coupé aux bords gauche et droit de la cellule ; en hauteur, un peu de jeu pour
            // les accents et les jambages (la rangée est faite pour le texte replié).
            let jeu = grille.rangee / 4.0;
            let coupe = peintre.with_clip_rect(
                rect.shrink2(vec2(1.0, 0.0))
                    .expand2(vec2(0.0, jeu))
                    .intersect(peintre.clip_rect()),
            );
            coupe.galley(ou, galley.clone(), theme.texte);
            if entete && g.polices == Polices::Hack {
                // Hack n'a pas de gras ici : second passage décalé.
                coupe.galley(ou + vec2(0.6, 0.0), galley, theme.texte);
            }
        }
    }
    // Bordures : extérieur, rangées visibles, colonnes.
    peintre.rect_stroke(cadre, 0.0, trait_, egui::StrokeKind::Inside);
    for l in premiere.max(1)..derniere {
        let y = coin.y + grille.haut(l);
        peintre.hline(cadre.x_range(), y, trait_);
    }
    for x in grille
        .bords
        .iter()
        .skip(1)
        .take(grille.bords.len().saturating_sub(2))
    {
        peintre.vline(coin.x + x, cadre.y_range(), trait_);
    }
}

/// Où va la saisie après une touche de navigation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Suite {
    /// Une autre cellule (en insérant une ligne vide à la rangée `l` si `ajouter`).
    Cellule { l: usize, c: usize, ajouter: bool },
    /// Curseur à droite du tableau, hors de lui (FR-148) : Entrée y ouvre un paragraphe dessous.
    Droite,
    /// Sortie sous le tableau.
    Dessous,
    /// Sortie au-dessus du tableau.
    Dessus,
}

/// Navigation au clavier depuis (`l`, `c`) dans un tableau de `lignes` × `colonnes`.
pub fn suivante(l: usize, c: usize, lignes: usize, colonnes: usize, touche: egui::Key, maj: bool) -> Suite {
    use egui::Key;
    match touche {
        Key::Tab if maj => match (l, c) {
            (0, 0) => Suite::Cellule { l, c, ajouter: false },
            (_, 0) => Suite::Cellule {
                l: l - 1,
                c: colonnes - 1,
                ajouter: false,
            },
            _ => Suite::Cellule {
                l,
                c: c - 1,
                ajouter: false,
            },
        },
        Key::Tab if c + 1 < colonnes => Suite::Cellule {
            l,
            c: c + 1,
            ajouter: false,
        },
        Key::Tab => Suite::Cellule {
            l: l + 1,
            c: 0,
            ajouter: l + 1 >= lignes,
        },
        // Entrée dans la dernière colonne : une ligne neuve juste dessous, saisie dans sa
        // première cellule (FR-148).
        Key::Enter if c + 1 >= colonnes => Suite::Cellule {
            l: l + 1,
            c: 0,
            ajouter: true,
        },
        Key::Enter | Key::ArrowDown if l + 1 < lignes => Suite::Cellule {
            l: l + 1,
            c,
            ajouter: false,
        },
        Key::ArrowUp if l > 0 => Suite::Cellule {
            l: l - 1,
            c,
            ajouter: false,
        },
        Key::ArrowUp => Suite::Dessus,
        _ => Suite::Dessous,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::Key;

    /// FR-093 : une seule définition des bornes (cœur, collage, menu), et le message les cite.
    #[test]
    fn bornes_definies_une_fois() {
        // `pub use` des constantes de `operations` : mêmes valeurs partout par construction.
        assert_eq!(
            (LIGNES_MAX, COLONNES_MAX),
            (
                note36_core::copie_tableau::LIGNES_MAX,
                note36_core::copie_tableau::COLONNES_MAX
            )
        );
        assert_eq!((LIGNES_MAX, COLONNES_MAX), (5_000, 100), "bornes d'Android");
        let groupe = |n: usize| {
            let s = n.to_string();
            match s.len() {
                4.. => format!("{} {}", &s[..s.len() - 3], &s[s.len() - 3..]),
                _ => s,
            }
        };
        assert_eq!(
            AVIS_BORNES,
            format!(
                "Un tableau compte au plus {} lignes et {} colonnes.",
                groupe(LIGNES_MAX),
                groupe(COLONNES_MAX)
            )
        );
    }

    #[test]
    fn navigation_au_clavier() {
        // Tableau 2 × 2.
        let cellule = |l, c, ajouter| Suite::Cellule { l, c, ajouter };
        assert_eq!(suivante(0, 0, 2, 2, Key::Tab, false), cellule(0, 1, false));
        assert_eq!(suivante(0, 1, 2, 2, Key::Tab, false), cellule(1, 0, false));
        assert_eq!(
            suivante(1, 1, 2, 2, Key::Tab, false),
            cellule(2, 0, true),
            "nouvelle ligne"
        );
        assert_eq!(suivante(1, 0, 2, 2, Key::Tab, true), cellule(0, 1, false));
        assert_eq!(suivante(0, 0, 2, 2, Key::Tab, true), cellule(0, 0, false));
        assert_eq!(suivante(0, 1, 2, 2, Key::ArrowDown, false), cellule(1, 1, false));
        assert_eq!(suivante(1, 1, 2, 2, Key::ArrowDown, false), Suite::Dessous);
        assert_eq!(suivante(0, 0, 2, 2, Key::Enter, false), cellule(1, 0, false));
        // Dernière colonne (FR-148) : une ligne insérée juste dessous, première cellule.
        assert_eq!(suivante(0, 1, 2, 2, Key::Enter, false), cellule(1, 0, true));
        assert_eq!(suivante(1, 1, 2, 2, Key::Enter, false), cellule(2, 0, true));
        assert_eq!(suivante(1, 0, 2, 2, Key::Escape, false), Suite::Dessous);
        assert_eq!(suivante(1, 0, 2, 2, Key::ArrowUp, false), cellule(0, 0, false));
        assert_eq!(suivante(0, 0, 2, 2, Key::ArrowUp, false), Suite::Dessus);
    }

    const MESURES: MesuresCellule = MesuresCellule {
        avance: 7.0,
        interligne: 15.0,
    };

    #[test]
    fn repli_du_texte_comme_egui() {
        assert_eq!(rangees_de_texte("", 10), 1);
        assert_eq!(rangees_de_texte("court", 10), 1);
        assert_eq!(rangees_de_texte("dix lettre", 10), 1, "pile la largeur");
        // Coupé après le dernier blanc qui tient : « Un texte » / « avec de » / « l'italique ».
        assert_eq!(rangees_de_texte("Un texte avec de l'italique", 10), 3);
        // Sans blanc : après un tiret, sinon n'importe où.
        assert_eq!(rangees_de_texte("abcdefghij-klm", 10), 2);
        assert_eq!(rangees_de_texte(&"x".repeat(25), 10), 3);
        // Les sauts de ligne comptent, l'espace insécable ne coupe pas.
        assert_eq!(rangees_de_texte("a\nb\n", 10), 3);
        assert_eq!(rangees_de_texte("aaaa\u{a0}bbbb cc", 10), 2);
        // Caractères larges (FR-135) : deux colonnes chacun, coupables n'importe où.
        assert_eq!(rangees_de_texte("中文中文中", 10), 1, "pile la largeur");
        assert_eq!(rangees_de_texte("中文中文中文", 10), 2);
        assert_eq!(rangees_de_texte("ジャン abc 한국어", 10), 2);
        assert_eq!(largeur_en_colonnes("ジャン abc"), 10);
        assert_eq!(
            rangees_de_texte("abc", 0),
            3,
            "capacité nulle : un caractère par ligne"
        );
    }

    /// Contexte egui aux polices prêtes : Hack, et Consolas si elle est sur ce poste.
    fn contextes() -> Vec<(egui::Context, Polices)> {
        let mut c = Vec::new();
        let dossiers = [None, super::super::polices::dossier_systeme()];
        for dossier in dossiers {
            let ctx = egui::Context::default();
            let p = super::super::polices::installer_depuis(&ctx, dossier.as_deref());
            let _ = ctx.run(egui::RawInput::default(), |_| {});
            if c.iter().all(|(_, q)| *q != p) {
                c.push((ctx, p));
            }
        }
        let consolas_ici = super::super::polices::dossier_systeme()
            .is_some_and(|d| super::super::polices::lire(&d).is_some());
        assert_eq!(
            c.len(),
            1 + usize::from(consolas_ici),
            "Consolas essayée si présente"
        );
        c
    }

    /// FR-122 : le texte d'une cellule passe à la ligne (rien n'est coupé à droite) et tient
    /// en entier dans sa cellule, accents des capitales (É, À, Ç, Ê) et jambages (g, p)
    /// compris, en en-tête comme dans le corps, avec Hack et avec Consolas.
    #[test]
    fn texte_des_cellules_replie_et_entier() {
        let theme = crate::theme::Prereglage::Sombre.theme(crate::mode::Mode::Complete);
        let mut t = TableData::de_taille(3, 2, true);
        t.rows = vec![
            vec!["Étape".into(), "Ça gèle à Été".into()],
            vec!["Êgjpq".into(), "Un texte avec de l'italique et du gras.".into()],
            vec!["ÀÉÇÊ".into(), "x".repeat(90)],
        ];
        for (ctx, polices) in contextes() {
            for zoom in [1.0, 1.5] {
                let g = gabarit_cellule(polices, zoom);
                let police = super::super::rendu::police(g);
                let mesures = ctx.fonts(|f| MesuresCellule {
                    avance: super::super::rendu::avance(f, &police),
                    interligne: f.row_height(&police),
                });
                // En page (colonnes naturelles) et en mode rapide (réduites à 200 px).
                for largeur_max in [None, Some(200.0 * zoom)] {
                    let grille = Grille::de(&t, mesures, zoom, g.hauteur(), largeur_max);
                    for (l, ligne) in t.rows.iter().enumerate() {
                        for (c, texte) in ligne.iter().enumerate() {
                            let rect = grille.cellule(l, c);
                            let job = job_cellule(texte, &[], l == 0, &theme, g, grille.largeur_texte(c));
                            let galley = ctx.fonts(|f| f.layout_job(job));
                            let encre = galley
                                .mesh_bounds
                                .translate(origine_texte(rect, grille.marge, &galley).to_vec2());
                            let cas = format!("{polices:?} {zoom} {largeur_max:?} « {texte} »");
                            assert!(
                                encre.top() >= rect.top() && encre.bottom() <= rect.bottom(),
                                "{cas} : encre {encre:?} hors de la cellule {rect:?}"
                            );
                            assert!(
                                encre.right() <= rect.right() + 0.5,
                                "{cas} : texte coupé à droite ({encre:?} / {rect:?})"
                            );
                        }
                    }
                    assert!(
                        grille.cellule(1, 1).height() > grille.rangee,
                        "{polices:?} : la phrase longue se replie"
                    );
                }
            }
        }
    }

    #[test]
    fn grille_d_apres_le_contenu() {
        let mut t = TableData::de_taille(2, 3, true);
        t.rows[1][1] = "un texte assez long".into();
        t.rows[0][2] = "x".repeat(200);
        let g = Grille::de(&t, MESURES, 1.0, 20.0, None);
        assert_eq!(g.bords.len(), 4);
        assert_eq!(g.cellule(0, 0).width(), COLONNE_MIN);
        assert_eq!(g.cellule(0, 1).width(), (19.0 * 7.0 + 13.0_f32).round());
        assert_eq!(g.cellule(0, 2).width(), COLONNE_MAX, "bornée");
        // 200 « x » dans 260 - 12 = 248 px : 35 par ligne, 6 lignes ; rangée de 20 + 5 × 15.
        assert_eq!(g.cellule(0, 2).height(), 95.0, "la première rangée grandit");
        assert_eq!(g.hauteur(), 95.0 + 20.0 + 1.0);
        assert_eq!(g.cellule_au_point(vec2(50.0, 100.0)), Some((1, 1)));
        assert_eq!(g.cellule_au_point(vec2(50.0, 25.0)), Some((0, 1)));
        assert_eq!(g.cellule_au_point(vec2(-1.0, 5.0)), None);
        assert_eq!(g.cellule_au_point(vec2(5.0, 115.5)), None);
        // Réduite pour tenir dans 300 px.
        let g = Grille::de(&t, MESURES, 1.0, 20.0, Some(300.0));
        assert!(g.largeur() <= 302.0);
        assert_eq!(gabarit_cellule(Polices::Hack, 1.0).hauteur(), 20.0);
        assert_eq!(gabarit_cellule(Polices::Hack, 1.0).taille(), 13.0);
    }

    /// Revue de FR-141 : une cellule à images sans texte ne réserve pas de ligne de texte au-dessus
    /// d'elles, sauf en saisie ; avec du texte, les images sont sous sa bande.
    #[test]
    fn bande_de_texte_seulement_si_texte_ou_saisie() {
        let mut t = TableData::de_taille(2, 2, true);
        let mut image = ImageRef::nouvelle("i", "k");
        image.width = 100;
        image.height = 50;
        t.ajouter_image_cellule(1, 0, image.clone());
        t.ajouter_image_cellule(1, 1, image);
        t.rows[1][1] = "lampe".into();
        let marge = MARGE_CELLULE.round();
        let g = Grille::de(&t, MESURES, 1.0, 20.0, None);
        let haut = g.cellule(1, 0).min.y;
        let vide = g.rect_image(1, 0, 0).unwrap();
        assert_eq!(vide.min.y - haut, marge, "aucune bande vide en haut");
        assert_eq!(g.bande_texte(1, 0).height(), marge);
        let texte = g.rect_image(1, 1, 0).unwrap();
        assert_eq!(texte.min.y - haut, 20.0, "sous la ligne de « lampe »");
        assert_eq!(g.bande_texte(1, 1).height(), 20.0);
        // La rangée a la hauteur de la plus haute cellule : texte + image + espace.
        assert_eq!(g.cellule(1, 0).height(), 20.0 + 50.0 + ESPACE_IMAGE);
        // En saisie, la cellule vide retrouve sa ligne de texte.
        let g = Grille::avec_images(&t, MESURES, 1.0, 20.0, None, 1.0, Some((1, 0)));
        assert_eq!(g.rect_image(1, 0, 0).unwrap().min.y - haut, 20.0);
        assert_eq!(g.bande_texte(1, 0).height(), 20.0);
    }
}
