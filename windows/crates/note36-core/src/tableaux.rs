//! Opérations sur les tableaux : portage de `TableData` (`data/Models.kt`, Android).
//!
//! Les mises en forme des cellules sont indexées « ligne:colonne » (`cellSpans`) : chaque
//! insertion, suppression ou tri les fait suivre, sans quoi une couleur resterait sur la cellule
//! d'à côté. Les images des cellules (`cellImages`, FR-141, D-064) suivent de même. Les
//! opérations modifient le tableau en place (Kotlin renvoie une copie).

use std::cmp::Ordering;
use std::collections::BTreeMap;

use crate::modele::{ImageRef, StyleSpan, TableData};
use crate::styles;

impl TableData {
    /// Tableau vide de `lignes` × `colonnes` (au moins 1 × 1) (`TableData.of`).
    pub fn de_taille(lignes: usize, colonnes: usize, entete: bool) -> Self {
        TableData {
            rows: vec![vec![String::new(); colonnes.max(1)]; lignes.max(1)],
            header_row: entete,
            ..Default::default()
        }
    }

    /// Portions d'une cellule (`spansAt`) ; vide si elle n'en a pas.
    pub fn portions_a(&self, ligne: usize, colonne: usize) -> &[StyleSpan] {
        self.cell_spans
            .get(&Self::cle_cellule(ligne, colonne))
            .map_or(&[], Vec::as_slice)
    }

    /// Images d'une cellule, dans l'ordre d'affichage ; vide si elle n'en a pas (D-064).
    pub fn images_a(&self, ligne: usize, colonne: usize) -> &[ImageRef] {
        self.cell_images
            .get(&Self::cle_cellule(ligne, colonne))
            .map_or(&[], Vec::as_slice)
    }

    /// Fixe les images d'une cellule ; une liste vide retire l'entrée (jamais de tableau vide
    /// écrit, D-064).
    pub fn definir_images_cellule(&mut self, ligne: usize, colonne: usize, images: Vec<ImageRef>) {
        let cle = Self::cle_cellule(ligne, colonne);
        if images.is_empty() {
            self.cell_images.remove(&cle);
        } else {
            self.cell_images.insert(cle, images);
        }
    }

    /// Ajoute une image à la fin d'une cellule du tableau ; faux hors du tableau.
    pub fn ajouter_image_cellule(&mut self, ligne: usize, colonne: usize, image: ImageRef) -> bool {
        if self.rows.get(ligne).and_then(|r| r.get(colonne)).is_none() {
            return false;
        }
        self.cell_images
            .entry(Self::cle_cellule(ligne, colonne))
            .or_default()
            .push(image);
        true
    }

    /// Toutes les images des cellules dans l'ordre de D-064 (celui d'Android 1.27,
    /// `toutesLesImages`) : ligne puis colonne (en nombres), puis l'ordre de chaque liste ; une
    /// clé illisible est laissée de côté, comme sur Android.
    pub fn images_des_cellules(&self) -> Vec<&ImageRef> {
        let mut cles: Vec<((usize, usize), &Vec<ImageRef>)> = self
            .cell_images
            .iter()
            .filter_map(|(k, v)| Some((Self::analyser_cle(k)?, v)))
            .collect();
        cles.sort_by_key(|(position, _)| *position);
        cles.into_iter().flat_map(|(_, v)| v).collect()
    }

    /// Réécrit les clés des mises en forme et des images des cellules (`moveSpans`) ; `None`
    /// les retire. Une clé illisible est abandonnée, comme sur Android.
    fn deplacer_portions(&mut self, transformer: impl Fn(usize, usize) -> Option<(usize, usize)>) {
        self.cell_spans = deplacer(std::mem::take(&mut self.cell_spans), &transformer);
        self.cell_images = deplacer(std::mem::take(&mut self.cell_images), &transformer);
    }

    /// Ajoute une ligne vide en bas (`addRow`).
    pub fn ajouter_ligne(&mut self) {
        let largeur = self.nb_colonnes().max(1);
        self.rows.push(vec![String::new(); largeur]);
    }

    /// Ajoute une colonne vide à droite (`addColumn`).
    pub fn ajouter_colonne(&mut self) {
        for ligne in &mut self.rows {
            ligne.push(String::new());
        }
    }

    /// Insère une ligne vide **à la position** `indice` (ramené dans les bornes : au-delà de la
    /// dernière ligne, c'est un ajout) ; les lignes suivantes et leurs mises en forme descendent
    /// (`insertRow`).
    pub fn inserer_ligne(&mut self, indice: usize) {
        let position = indice.min(self.nb_lignes());
        let largeur = self.nb_colonnes().max(1);
        self.rows.insert(position, vec![String::new(); largeur]);
        self.deplacer_portions(|l, c| Some((if l >= position { l + 1 } else { l }, c)));
    }

    /// Insère une colonne vide à la position `indice`, mises en forme décalées (`insertColumn`).
    pub fn inserer_colonne(&mut self, indice: usize) {
        let position = indice.min(self.nb_colonnes());
        for ligne in &mut self.rows {
            let ou = position.min(ligne.len());
            ligne.insert(ou, String::new());
        }
        self.deplacer_portions(|l, c| Some((l, if c >= position { c + 1 } else { c })));
    }

    /// Peut-on insérer une ligne au-dessus de `ligne` (`peutInsererAuDessus`) ? Jamais au-dessus
    /// de l'en-tête : la ligne vide deviendrait l'en-tête et les titres glisseraient parmi les
    /// données.
    pub fn peut_inserer_au_dessus(&self, ligne: usize) -> bool {
        !(self.header_row && ligne == 0)
    }

    /// Supprime une ligne (`removeRow`) ; la dernière restante est gardée.
    pub fn supprimer_ligne(&mut self, indice: usize) {
        if self.nb_lignes() <= 1 {
            return;
        }
        if indice < self.rows.len() {
            self.rows.remove(indice);
        }
        self.deplacer_portions(|l, c| match l.cmp(&indice) {
            Ordering::Equal => None,
            Ordering::Greater => Some((l - 1, c)),
            Ordering::Less => Some((l, c)),
        });
    }

    /// Supprime une colonne (`removeColumn`) ; la dernière restante est gardée.
    pub fn supprimer_colonne(&mut self, indice: usize) {
        if self.nb_colonnes() <= 1 {
            return;
        }
        for ligne in &mut self.rows {
            if indice < ligne.len() {
                ligne.remove(indice);
            }
        }
        self.deplacer_portions(|l, c| match c.cmp(&indice) {
            Ordering::Equal => None,
            Ordering::Greater => Some((l, c - 1)),
            Ordering::Less => Some((l, c)),
        });
    }

    /// Fixe les portions d'une cellule (`setCellSpans`) ; une liste vide retire l'entrée.
    pub fn definir_portions_cellule(&mut self, ligne: usize, colonne: usize, portions: Vec<StyleSpan>) {
        let cle = Self::cle_cellule(ligne, colonne);
        if portions.is_empty() {
            self.cell_spans.remove(&cle);
        } else {
            self.cell_spans.insert(cle, portions);
        }
    }

    /// Change le texte d'une cellule ; ses portions suivent le texte (`setCell` + `remap`). Une
    /// cellule hors du tableau ne change rien au texte.
    pub fn definir_cellule(&mut self, ligne: usize, colonne: usize, valeur: &str) {
        let mut precedent = String::new();
        if let Some(cellule) = self.rows.get_mut(ligne).and_then(|l| l.get_mut(colonne)) {
            precedent = std::mem::replace(cellule, valeur.to_owned());
        }
        let portions = self.portions_a(ligne, colonne);
        if !portions.is_empty() {
            let recalees = styles::recaler(portions, &precedent, valeur);
            self.definir_portions_cellule(ligne, colonne, recalees);
        }
    }

    /// Trie les lignes de données sur une colonne (`sortByColumn`).
    ///
    /// L'en-tête reste en place. La colonne est numérique si toutes ses cellules non vides se
    /// lisent comme des nombres (virgule décimale acceptée) ; sinon ordre alphabétique français
    /// (casse ignorée, accents départagés seulement à égalité). Les cellules vides finissent en
    /// bas en tri croissant ; en tri décroissant, comme sur Android (`comparator.reversed()`),
    /// elles passent en haut. Le tri est stable ; les mises en forme suivent leur ligne.
    pub fn trier_par_colonne(&mut self, colonne: usize, croissant: bool) {
        if colonne >= self.nb_colonnes() {
            return;
        }
        let premiere = usize::from(self.header_row);
        if self.rows.len().saturating_sub(premiere) < 2 {
            return;
        }
        let valeur = |ligne: &[String]| ligne.get(colonne).map_or("", |v| v.trim()).to_owned();
        let valeurs: Vec<String> = self.rows[premiere..].iter().map(|l| valeur(l)).collect();
        // Choix fait une fois pour toute la colonne : décidé paire par paire, l'ordre serait
        // incohérent.
        let numerique = valeurs.iter().any(|v| !v.is_empty())
            && valeurs.iter().all(|v| v.is_empty() || lire_nombre(v).is_some());

        let comparer = |a: &str, b: &str| -> Ordering {
            match (a.is_empty(), b.is_empty()) {
                (true, true) => Ordering::Equal,
                (true, false) => Ordering::Greater,
                (false, true) => Ordering::Less,
                (false, false) if numerique => {
                    let x = lire_nombre(a).unwrap_or(0.0);
                    let y = lire_nombre(b).unwrap_or(0.0);
                    x.total_cmp(&y)
                }
                (false, false) => comparer_francais(a, b),
            }
        };
        let mut ordre: Vec<usize> = (0..valeurs.len()).collect();
        // `reversed()` de Kotlin inverse aussi la règle des cellules vides : elles remontent en
        // tri décroissant. Le tri reste stable.
        ordre.sort_by(|&i, &j| {
            let o = comparer(&valeurs[i], &valeurs[j]);
            if croissant { o } else { o.reverse() }
        });

        let donnees = self.rows.split_off(premiere);
        let mut donnees: Vec<Option<Vec<String>>> = donnees.into_iter().map(Some).collect();
        let mut nouvelle_ligne = vec![0; donnees.len()];
        for (position, &origine) in ordre.iter().enumerate() {
            nouvelle_ligne[origine] = premiere + position;
            if let Some(ligne) = donnees[origine].take() {
                self.rows.push(ligne);
            }
        }
        self.deplacer_portions(|l, c| {
            if l < premiere {
                Some((l, c))
            } else {
                nouvelle_ligne.get(l - premiere).map(|&n| (n, c))
            }
        });
    }
}

/// Réécrit les clés « ligne:colonne » d'une table (`cellSpans`, `cellImages`).
fn deplacer<T>(
    anciennes: BTreeMap<String, T>,
    transformer: &impl Fn(usize, usize) -> Option<(usize, usize)>,
) -> BTreeMap<String, T> {
    let mut deplacees = BTreeMap::new();
    for (cle, valeur) in anciennes {
        let Some((ligne, colonne)) = TableData::analyser_cle(&cle) else {
            continue;
        };
        if let Some((l, c)) = transformer(ligne, colonne) {
            deplacees.insert(TableData::cle_cellule(l, c), valeur);
        }
    }
    deplacees
}

/// Lit une cellule comme un nombre, comme `replace(',', '.').toDoubleOrNull()` de Kotlin :
/// décimales, signe et exposant acceptés ; « NaN » et « Infinity » (casse exacte) aussi ; aucune
/// autre lettre.
pub fn lire_nombre(texte: &str) -> Option<f64> {
    let texte = texte.replace(',', ".");
    let sans_signe = texte.strip_prefix(['+', '-']).unwrap_or(&texte);
    if sans_signe == "NaN" || sans_signe == "Infinity" {
        let valeur = if sans_signe == "NaN" {
            f64::NAN
        } else {
            f64::INFINITY
        };
        return Some(if texte.starts_with('-') { -valeur } else { valeur });
    }
    if sans_signe
        .chars()
        .any(|c| c.is_alphabetic() && c != 'e' && c != 'E')
    {
        return None;
    }
    texte.parse().ok()
}

/// Compare deux textes dans l'ordre alphabétique français, au niveau « secondaire » du
/// `Collator` d'Android : la casse est ignorée ; les accents ne départagent que deux textes
/// identiques sans eux (« Clou » < « Écrou » < « Vis », « cote » < « coté » < « côte »).
///
/// Tri maison (D-013, pas d'ICU) : clé primaire = lettres repliées (minuscules, sans accents,
/// « œ » = « oe »), espaces et ponctuation avant les chiffres, chiffres avant les lettres ; clé
/// secondaire = accents, lus de gauche à droite.
pub fn comparer_francais(a: &str, b: &str) -> Ordering {
    let (primaire_a, secondaire_a) = cle_de_tri(a);
    let (primaire_b, secondaire_b) = cle_de_tri(b);
    primaire_a
        .cmp(&primaire_b)
        .then_with(|| secondaire_a.cmp(&secondaire_b))
}

/// Clé primaire (classe, caractère replié) et clé secondaire (poids d'accent) d'un texte.
fn cle_de_tri(texte: &str) -> (Vec<(u8, char)>, Vec<u8>) {
    let mut primaire = Vec::with_capacity(texte.len());
    let mut secondaire = Vec::with_capacity(texte.len());
    for caractere in texte.chars().flat_map(char::to_lowercase) {
        let (base, accent) = replier(caractere);
        for c in base.chars() {
            let classe = if c.is_alphabetic() {
                2
            } else if c.is_numeric() {
                1
            } else {
                0
            };
            primaire.push((classe, c));
            secondaire.push(accent);
        }
    }
    (primaire, secondaire)
}

// Poids des accents, dans l'ordre de la table de collation Unicode (DUCET).
const AIGU: u8 = 1;
const GRAVE: u8 = 2;
const BREVE: u8 = 3;
const CIRCONFLEXE: u8 = 4;
const CARON: u8 = 5;
const ROND: u8 = 6;
const TREMA: u8 = 7;
const DOUBLE_AIGU: u8 = 8;
const TILDE: u8 = 9;
const POINT: u8 = 10;
const CEDILLE: u8 = 11;
const OGONEK: u8 = 12;
const MACRON: u8 = 13;

/// Lettre minuscule sans accent (une ou deux lettres pour les ligatures) et poids de l'accent.
pub(crate) fn replier(c: char) -> (std::borrow::Cow<'static, str>, u8) {
    use std::borrow::Cow;
    let (base, accent): (&'static str, u8) = match c {
        'á' => ("a", AIGU),
        'à' => ("a", GRAVE),
        'ă' => ("a", BREVE),
        'â' => ("a", CIRCONFLEXE),
        'å' => ("a", ROND),
        'ä' => ("a", TREMA),
        'ã' => ("a", TILDE),
        'ą' => ("a", OGONEK),
        'ā' => ("a", MACRON),
        'æ' => ("ae", 0),
        'ç' => ("c", CEDILLE),
        'ć' => ("c", AIGU),
        'č' => ("c", CARON),
        'ď' => ("d", CARON),
        'é' => ("e", AIGU),
        'è' => ("e", GRAVE),
        'ê' => ("e", CIRCONFLEXE),
        'ě' => ("e", CARON),
        'ë' => ("e", TREMA),
        'ė' => ("e", POINT),
        'ę' => ("e", OGONEK),
        'ē' => ("e", MACRON),
        'í' => ("i", AIGU),
        'ì' => ("i", GRAVE),
        'î' => ("i", CIRCONFLEXE),
        'ï' => ("i", TREMA),
        'ī' => ("i", MACRON),
        'ñ' => ("n", TILDE),
        'ń' => ("n", AIGU),
        'ň' => ("n", CARON),
        'ó' => ("o", AIGU),
        'ò' => ("o", GRAVE),
        'ô' => ("o", CIRCONFLEXE),
        'ö' => ("o", TREMA),
        'ő' => ("o", DOUBLE_AIGU),
        'õ' => ("o", TILDE),
        'ō' => ("o", MACRON),
        'œ' => ("oe", 0),
        'ř' => ("r", CARON),
        'ś' => ("s", AIGU),
        'š' => ("s", CARON),
        'ş' => ("s", CEDILLE),
        'ß' => ("ss", 0),
        'ť' => ("t", CARON),
        'ú' => ("u", AIGU),
        'ù' => ("u", GRAVE),
        'û' => ("u", CIRCONFLEXE),
        'ů' => ("u", ROND),
        'ü' => ("u", TREMA),
        'ű' => ("u", DOUBLE_AIGU),
        'ū' => ("u", MACRON),
        'ý' => ("y", AIGU),
        'ÿ' => ("y", TREMA),
        'ź' => ("z", AIGU),
        'ž' => ("z", CARON),
        'ż' => ("z", POINT),
        autre => return (Cow::Owned(autre.to_string()), 0),
    };
    (Cow::Borrowed(base), accent)
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_images;
