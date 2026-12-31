//! Copier-coller et mise en forme de cellules de tableau (FR-061, FR-062) : portage de
//! `data/CopieTableau.kt` et des règles de `WebApi.coller` / `WebApi.styleCellules` (Android).
//!
//! Ce qui est copié part sous deux formes, comme le fait Excel : du **texte tabulé** et un
//! **`<table>` HTML** qui garde les couleurs et le gras. Le collage relit le HTML quand il y en
//! a un (couleurs), sinon le texte tabulé.

use std::fmt::Write as _;

use crate::modele::{StyleSpan, TableData, longueur_utf16};
use crate::styles::{self, Attribut, Changement};

/// Bornes d'un tableau (comme Android) : définies une seule fois, dans `operations`.
pub use crate::operations::{COLONNES_MAX, LIGNES_MAX};
/// Longueur maximale d'une cellule collée et du total d'un collage (`WebApi`).
pub const CELLULE_MAX: usize = 10_000;
pub const TOTAL_MAX: usize = 2_000_000;
/// Nombre maximal de cellules mises en forme d'un coup (`CELLULES_STYLE_MAX`).
pub const CELLULES_STYLE_MAX: usize = 20_000;

/// Bornes d'un rectangle de cellules, inclusives.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Rectangle {
    pub l0: usize,
    pub c0: usize,
    pub l1: usize,
    pub c1: usize,
}

impl Rectangle {
    /// Rectangle tendu entre deux cellules (ligne, colonne), dans n'importe quel ordre.
    pub fn entre(a: (usize, usize), b: (usize, usize)) -> Self {
        Rectangle {
            l0: a.0.min(b.0),
            c0: a.1.min(b.1),
            l1: a.0.max(b.0),
            c1: a.1.max(b.1),
        }
    }

    /// Tout le tableau.
    pub fn tout(table: &TableData) -> Self {
        Rectangle {
            l0: 0,
            c0: 0,
            l1: table.nb_lignes().saturating_sub(1),
            c1: table.nb_colonnes().saturating_sub(1),
        }
    }

    pub fn lignes(&self) -> usize {
        self.l1 - self.l0 + 1
    }

    pub fn colonnes(&self) -> usize {
        self.c1 - self.c0 + 1
    }

    pub fn cellules(&self) -> usize {
        self.lignes() * self.colonnes()
    }

    pub fn contient(&self, l: usize, c: usize) -> bool {
        (self.l0..=self.l1).contains(&l) && (self.c0..=self.c1).contains(&c)
    }

    /// Les cellules du rectangle, ligne par ligne.
    pub fn liste(&self) -> impl Iterator<Item = (usize, usize)> + '_ {
        (self.l0..=self.l1).flat_map(move |l| (self.c0..=self.c1).map(move |c| (l, c)))
    }
}

/// Les cellules du rectangle en tableau autonome : textes, mises en forme et images recalés en 0:0
/// (`extraire`). L'en-tête est gardé si le rectangle part de la première ligne.
pub fn extraire(table: &TableData, r: Rectangle) -> TableData {
    let l1 = r.l1.min(table.nb_lignes().saturating_sub(1));
    let c1 = r.c1.min(table.nb_colonnes().saturating_sub(1));
    if table.nb_lignes() == 0 || l1 < r.l0 || c1 < r.c0 {
        return TableData {
            rows: Vec::new(),
            header_row: false,
            ..TableData::default()
        };
    }
    let mut extrait = TableData {
        rows: (r.l0..=l1)
            .map(|l| {
                (r.c0..=c1)
                    .map(|c| table.rows[l].get(c).cloned().unwrap_or_default())
                    .collect()
            })
            .collect(),
        header_row: table.header_row && r.l0 == 0,
        ..TableData::default()
    };
    for l in r.l0..=l1 {
        for c in r.c0..=c1 {
            let portions = table.portions_a(l, c);
            if !portions.is_empty() {
                extrait.definir_portions_cellule(l - r.l0, c - r.c0, portions.to_vec());
            }
            // Les images aussi (D-064), avec leurs références d'origine : qui les colle doit en
            // faire des copies d'abord ([`coller_tableau`]).
            extrait.definir_images_cellule(l - r.l0, c - r.c0, table.images_a(l, c).to_vec());
        }
    }
    extrait
}

/// Texte tabulé, à la façon d'Excel (`versTexte`) : une cellule contenant une tabulation, un
/// retour à la ligne ou un guillemet est entourée de guillemets, ses guillemets doublés. Les
/// lignes sont séparées par `fin` (`"\r\n"` pour le presse-papiers de Windows).
pub fn vers_texte(table: &TableData, fin: &str) -> String {
    table
        .rows
        .iter()
        .map(|ligne| {
            ligne
                .iter()
                .map(|cellule| {
                    if cellule.contains(['\t', '\n', '"']) {
                        format!("\"{}\"", cellule.replace('"', "\"\""))
                    } else {
                        cellule.clone()
                    }
                })
                .collect::<Vec<_>>()
                .join("\t")
        })
        .collect::<Vec<_>>()
        .join(fin)
}

fn echapper(texte: &str) -> String {
    texte
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Marqueurs HTML des images d'une cellule (FR-141, D-064), comme Android 1.27
/// (`HtmlSupport`) : `<em>[image]</em>` par image, après une espace si la cellule a du texte.
pub fn marqueurs_images(texte: &str, nombre: usize) -> String {
    let marqueurs = "<em>[image]</em>".repeat(nombre);
    if marqueurs.is_empty() || texte.is_empty() {
        marqueurs
    } else {
        format!(" {marqueurs}")
    }
}

/// `<table>` HTML (`versHtml`). `couleur` donne la teinte CSS d'un index de la palette. La
/// mise en forme retenue pour une cellule est celle qui couvre tout son texte.
pub fn vers_html(table: &TableData, couleur: impl Fn(i32) -> String) -> String {
    let mut h = String::from("<table border=\"1\" style=\"border-collapse:collapse\">");
    for (l, ligne) in table.rows.iter().enumerate() {
        h.push_str("<tr>");
        for (c, texte) in ligne.iter().enumerate() {
            let longueur = i32::try_from(longueur_utf16(texte)).unwrap_or(i32::MAX);
            let entieres: Vec<&StyleSpan> = table
                .portions_a(l, c)
                .iter()
                .filter(|s| s.start <= 0 && s.end >= longueur && !texte.is_empty())
                .collect();
            let teinte = entieres.iter().find_map(|s| s.color_index);
            let balise = if table.header_row && l == 0 { "th" } else { "td" };
            h.push('<');
            h.push_str(balise);
            if let Some(t) = teinte {
                let _ = write!(h, " style=\"color:{}\"", couleur(t));
            }
            h.push('>');
            let mut contenu = echapper(texte).replace('\n', "<br>");
            for (oui, b) in [
                (entieres.iter().any(|s| s.bold), "b"),
                (entieres.iter().any(|s| s.italic), "i"),
                (entieres.iter().any(|s| s.underline), "u"),
                (entieres.iter().any(|s| s.strike), "s"),
            ] {
                if oui {
                    contenu = format!("<{b}>{contenu}</{b}>");
                }
            }
            h.push_str(&contenu);
            h.push_str(&marqueurs_images(texte, table.images_a(l, c).len()));
            let _ = write!(h, "</{balise}>");
        }
        h.push_str("</tr>");
    }
    h.push_str("</table>");
    h
}

/// Relit un texte tabulé (`depuisTexte`) ; `None` si ce n'est pas un tableau (pas de
/// tabulation, ou une seule cellule). Lignes complétées à la même largeur (voir [`completer`]).
pub fn depuis_texte(brut: &str) -> Option<Vec<Vec<String>>> {
    let texte = brut.replace("\r\n", "\n").replace('\r', "\n");
    let texte = texte.trim_end_matches('\n');
    if !texte.contains('\t') {
        return None;
    }
    let mut lignes: Vec<Vec<String>> = Vec::new();
    let mut ligne: Vec<String> = Vec::new();
    let mut champ = String::new();
    let mut guillemets = false;
    let mut caracteres = texte.chars().peekable();
    while let Some(car) = caracteres.next() {
        match car {
            '"' if guillemets && caracteres.peek() == Some(&'"') => {
                champ.push('"');
                caracteres.next();
            }
            '"' if guillemets => guillemets = false,
            _ if guillemets => champ.push(car),
            '"' if champ.is_empty() => guillemets = true,
            '\t' => ligne.push(std::mem::take(&mut champ)),
            '\n' => {
                ligne.push(std::mem::take(&mut champ));
                lignes.push(std::mem::take(&mut ligne));
            }
            _ => champ.push(car),
        }
    }
    ligne.push(champ);
    lignes.push(ligne);
    let largeur = lignes.iter().map(Vec::len).max().unwrap_or(0);
    if lignes.len() * largeur < 2 {
        return None;
    }
    completer(&mut lignes);
    Some(lignes)
}

/// Complète les lignes d'une grille lue dans le presse-papiers à la largeur de la plus longue.
///
/// Une grille hors des bornes d'un tableau reste telle quelle : [`coller`] la refuse de toute
/// façon, et une seule ligne très large parmi des milliers ferait réserver des millions de
/// cases, jusqu'à épuiser la mémoire.
pub fn completer<T: Clone + Default>(grille: &mut [Vec<T>]) {
    let largeur = grille.iter().map(Vec::len).max().unwrap_or(0);
    if grille.len() > LIGNES_MAX || largeur > COLONNES_MAX {
        return;
    }
    for ligne in grille {
        ligne.resize(largeur, T::default());
    }
}

/// Une cellule collée : son texte et sa teinte de la palette (déjà ramenée à la plus proche).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CelluleCollee {
    pub texte: String,
    pub couleur: Option<i32>,
}

impl CelluleCollee {
    pub fn texte(texte: impl Into<String>) -> Self {
        CelluleCollee {
            texte: texte.into(),
            couleur: None,
        }
    }
}

/// Grille de texte brut en cellules sans couleur.
pub fn grille_sans_couleur(grille: Vec<Vec<String>>) -> Vec<Vec<CelluleCollee>> {
    grille
        .into_iter()
        .map(|l| l.into_iter().map(CelluleCollee::texte).collect())
        .collect()
}

/// Pourquoi un collage est refusé (rien n'est changé).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefusCollage {
    Vide,
    TropHaut,
    TropLarge,
    CelluleTropLongue,
    TropVolumineux,
}

impl RefusCollage {
    /// Message pour l'utilisateur.
    pub fn message(self) -> &'static str {
        match self {
            RefusCollage::Vide => "Rien à coller",
            RefusCollage::TropHaut => "Tableau trop haut (5 000 lignes au plus)",
            RefusCollage::TropLarge => "Tableau trop large (100 colonnes au plus)",
            RefusCollage::CelluleTropLongue => "Cellule trop longue (10 000 caractères au plus)",
            RefusCollage::TropVolumineux => "Collage trop volumineux",
        }
    }
}

/// Texte d'une cellule collée : retours à la ligne et tabulations gardés, autres caractères de
/// contrôle retirés.
fn nettoyer(texte: &str) -> String {
    texte
        .replace("\r\n", "\n")
        .chars()
        .filter(|&c| c >= ' ' || c == '\n' || c == '\t')
        .collect()
}

/// Colle `grille` à partir de la cellule (`ligne`, `colonne`) (règles de `WebApi.coller`) :
/// chaque cellule source dans sa case, le tableau s'agrandissant au besoin ; la couleur de la
/// cellule source devient celle de toute la case ; une cellule source sans couleur efface la
/// mise en forme de la case (elle décrivait l'ancien texte). Bornes vérifiées avant tout
/// changement.
pub fn coller(
    table: &mut TableData,
    ligne: usize,
    colonne: usize,
    grille: &[Vec<CelluleCollee>],
) -> Result<(), RefusCollage> {
    let largeur = grille.iter().map(Vec::len).max().unwrap_or(0);
    if grille.is_empty() || largeur == 0 {
        return Err(RefusCollage::Vide);
    }
    if ligne + grille.len() > LIGNES_MAX {
        return Err(RefusCollage::TropHaut);
    }
    if colonne + largeur > COLONNES_MAX {
        return Err(RefusCollage::TropLarge);
    }
    let mut total = 0;
    let mut propres: Vec<Vec<(String, Option<i32>)>> = Vec::with_capacity(grille.len());
    for rangee in grille {
        let mut l = Vec::with_capacity(rangee.len());
        for cellule in rangee {
            let texte = nettoyer(&cellule.texte);
            let n = texte.chars().count();
            if n > CELLULE_MAX {
                return Err(RefusCollage::CelluleTropLongue);
            }
            total += n;
            if total > TOTAL_MAX {
                return Err(RefusCollage::TropVolumineux);
            }
            l.push((texte, cellule.couleur.map(|c| c.clamp(0, 28))));
        }
        propres.push(l);
    }
    // La plus longue ligne, pas la première : un tableau irrégulier (fichier d'une autre version,
    // retouché à la main) ne doit perdre aucune cellule (`resize` raccourcirait ses lignes).
    let colonnes = table
        .rows
        .iter()
        .map(Vec::len)
        .max()
        .unwrap_or(0)
        .max(colonne + largeur);
    for l in &mut table.rows {
        l.resize(colonnes, String::new());
    }
    while table.rows.len() < ligne + grille.len() {
        table.rows.push(vec![String::new(); colonnes]);
    }
    for (r, rangee) in propres.into_iter().enumerate() {
        for (c, (texte, couleur)) in rangee.into_iter().enumerate() {
            let (l, k) = (ligne + r, colonne + c);
            let longueur = i32::try_from(longueur_utf16(&texte)).unwrap_or(i32::MAX);
            let portions = match couleur {
                Some(i) if !texte.is_empty() => vec![StyleSpan {
                    color_index: Some(i),
                    ..StyleSpan::nouvelle(0, longueur)
                }],
                _ => Vec::new(),
            };
            table.rows[l][k] = texte;
            table.definir_portions_cellule(l, k, portions);
        }
    }
    Ok(())
}

/// Colle les cellules de `source` — un extrait de 36Note ([`extraire`]) : texte, mises en forme
/// **et images** — à partir de (`ligne`, `colonne`), le tableau s'agrandissant au besoin ; règles
/// et bornes de [`coller`]. Les cases écrasées prennent tout le contenu de la source, images
/// comprises (leurs anciennes images ne sont plus citées ; leurs fichiers restent pour Ctrl+Z).
/// `source` doit déjà porter des **copies** de ses images (un fichier par référence, jamais deux
/// références au même fichier), comme `CopieTableau.collerTableau` d'Android 1.27 (D-064).
pub fn coller_tableau(
    table: &mut TableData,
    ligne: usize,
    colonne: usize,
    source: &TableData,
) -> Result<(), RefusCollage> {
    let grille: Vec<Vec<CelluleCollee>> = source
        .rows
        .iter()
        .map(|r| r.iter().map(|t| CelluleCollee::texte(t.as_str())).collect())
        .collect();
    coller(table, ligne, colonne, &grille)?;
    for (r, rangee) in source.rows.iter().enumerate() {
        for c in 0..rangee.len() {
            let (l, k) = (ligne + r, colonne + c);
            table.definir_portions_cellule(l, k, source.portions_a(r, c).to_vec());
            table.definir_images_cellule(l, k, source.images_a(r, c).to_vec());
        }
    }
    Ok(())
}

/// Ce qu'on applique à des cellules choisies.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StyleCellules {
    /// Gras, italique… : UNE décision pour toutes (si toutes le portent, on le retire ; sinon
    /// on le pose partout).
    Basculer(Attribut),
    /// Couleur, surligneur, taille : posés tels quels.
    Changer(Changement),
    /// Effacer la mise en forme.
    Effacer,
}

/// Met en forme le texte entier des cellules `cellules` (règle de `WebApi.styleCellules`) ;
/// les cellules vides ou hors du tableau sont ignorées. Vrai si quelque chose a changé.
pub fn styler_cellules(table: &mut TableData, cellules: &[(usize, usize)], style: &StyleCellules) -> bool {
    let visees: Vec<(usize, usize, i32)> = cellules
        .iter()
        .take(CELLULES_STYLE_MAX)
        .filter_map(|&(l, c)| {
            let texte = table.rows.get(l)?.get(c)?;
            let n = i32::try_from(longueur_utf16(texte)).ok()?;
            (n > 0).then_some((l, c, n))
        })
        .collect();
    if visees.is_empty() {
        return false;
    }
    let changement = match style {
        StyleCellules::Basculer(a) => {
            let toutes = visees
                .iter()
                .all(|&(l, c, n)| styles::entierement_en(table.portions_a(l, c), 0, n, *a));
            Some(Changement::attribut(*a, !toutes))
        }
        StyleCellules::Changer(ch) => Some(ch.clone()),
        StyleCellules::Effacer => None,
    };
    let mut change = false;
    for (l, c, n) in visees {
        let portions = table.portions_a(l, c);
        let nouvelles = match &changement {
            Some(ch) => styles::appliquer(portions, 0, n, ch),
            None => styles::effacer(portions, 0, n),
        };
        if nouvelles != portions {
            table.definir_portions_cellule(l, c, nouvelles);
            change = true;
        }
    }
    change
}

/// Les cellules choisies portent-elles toutes `attribut` sur tout leur texte ? (état du bouton)
pub fn cellules_en(table: &TableData, cellules: &[(usize, usize)], attribut: Attribut) -> bool {
    let mut une = false;
    for &(l, c) in cellules.iter().take(CELLULES_STYLE_MAX) {
        let Some(texte) = table.rows.get(l).and_then(|r| r.get(c)) else {
            continue;
        };
        let n = i32::try_from(longueur_utf16(texte)).unwrap_or(i32::MAX);
        if n == 0 {
            continue;
        }
        if !styles::entierement_en(table.portions_a(l, c), 0, n, attribut) {
            return false;
        }
        une = true;
    }
    une
}

#[cfg(test)]
mod tests;
