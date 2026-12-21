//! Emphase Markdown dans une ligne (FR-122) : `**gras**`, `__gras__`, `*italique*`,
//! `_italique_`, `***gras italique***`, `___gras italique___` et `~~barré~~` deviennent du texte
//! sans marques et des portions de style standard (`StyleSpan`, bornes en unités UTF-16).
//!
//! Règles (sous-ensemble de CommonMark, sans expression régulière) :
//! - une marque ouvrante est suivie d'un caractère non blanc, une fermante précédée d'un caractère
//!   non blanc, et l'emphase n'est jamais vide (`2 * 3 * 4`, `** **` restent tels quels) ;
//! - la fermante a exactement la même longueur que l'ouvrante (`*`, `**`, `***` ; `~~`) ;
//! - `_` ne s'ouvre pas après une lettre ou un chiffre et ne se ferme pas devant
//!   (`nom_de_fichier`, `mot__init__mot` restent tels quels) ;
//! - une marque sans fermante reste écrite ; les emphases s'imbriquent
//!   (`**gras *et italique* encore**`) ; pas d'échappement `\*`.
//!
//! Les puces `* élément` sont reconnues avant (`import.rs`) : une étoile suivie d'un blanc
//! n'ouvre jamais une emphase.
//!
//! Code en ligne (D-061) : `` `code` `` (ou ``` `` a`b `` ```) devient une portion `code` ; son
//! contenu est pris à la lettre (aucune emphase dedans) ; comme CommonMark, une espace de chaque
//! côté est retirée quand il y en a des deux côtés ; une suite d'accents graves sans fermante de
//! même longueur reste écrite.

use crate::modele::StyleSpan;
use crate::styles::{self, Attribut, Changement};

/// Texte sans marques et portions de style d'une ligne Markdown.
pub(super) fn lire(source: &str) -> (String, Vec<StyleSpan>) {
    let caracteres: Vec<char> = source.chars().collect();
    let mut lecteur = Lecteur::default();
    lecteur.analyser(&caracteres, 0, caracteres.len());
    let mut portions = Vec::new();
    for (debut, fin, attribut) in lecteur.plages {
        let (Ok(debut), Ok(fin)) = (i32::try_from(debut), i32::try_from(fin)) else {
            continue;
        };
        portions = styles::appliquer(&portions, debut, fin, &Changement::attribut(attribut, true));
    }
    (lecteur.sortie, styles::normaliser(portions))
}

/// Attributs posés par une marque de `longueur` caractères `marque`.
fn attributs(marque: char, longueur: usize) -> &'static [Attribut] {
    match (marque, longueur) {
        ('~', 2) => &[Attribut::Barre],
        ('*' | '_', 1) => &[Attribut::Italique],
        ('*' | '_', 2) => &[Attribut::Gras],
        ('*' | '_', 3) => &[Attribut::Gras, Attribut::Italique],
        _ => &[],
    }
}

/// Longueur de la suite de `c` qui commence à `i` (bornée à `fin`).
fn suite(caracteres: &[char], i: usize, fin: usize, c: char) -> usize {
    caracteres[i..fin].iter().take_while(|&&x| x == c).count()
}

#[derive(Default)]
struct Lecteur {
    sortie: String,
    /// Longueur de `sortie` en unités UTF-16.
    longueur: usize,
    plages: Vec<(usize, usize, Attribut)>,
}

impl Lecteur {
    fn pousser(&mut self, c: char) {
        self.sortie.push(c);
        self.longueur += c.len_utf16();
    }

    /// Lit `caracteres[debut..fin]`.
    fn analyser(&mut self, caracteres: &[char], debut: usize, fin: usize) {
        let mut i = debut;
        while i < fin {
            let c = caracteres[i];
            if c == '`' {
                i = self.code(caracteres, i, fin);
                continue;
            }
            if !matches!(c, '*' | '_' | '~') {
                self.pousser(c);
                i += 1;
                continue;
            }
            let n = suite(caracteres, i, fin, c);
            match fermante(caracteres, i, n, fin) {
                Some(j) => {
                    let depart = self.longueur;
                    self.analyser(caracteres, i + n, j);
                    for &attribut in attributs(c, n) {
                        self.plages.push((depart, self.longueur, attribut));
                    }
                    i = j + n;
                }
                None => {
                    for _ in 0..n {
                        self.pousser(c);
                    }
                    i += n;
                }
            }
        }
    }
}

impl Lecteur {
    /// Code en ligne commençant par la suite d'accents graves en `i` : rend l'indice qui suit.
    fn code(&mut self, caracteres: &[char], i: usize, fin: usize) -> usize {
        let n = suite(caracteres, i, fin, '`');
        let mut j = i + n;
        let fermante = loop {
            if j >= fin {
                break None;
            }
            if caracteres[j] != '`' {
                j += 1;
                continue;
            }
            let m = suite(caracteres, j, fin, '`');
            if m == n {
                break Some(j);
            }
            j += m;
        };
        let Some(j) = fermante else {
            for _ in 0..n {
                self.pousser('`');
            }
            return i + n;
        };
        let mut contenu = &caracteres[i + n..j];
        if contenu.len() >= 2
            && contenu[0] == ' '
            && contenu[contenu.len() - 1] == ' '
            && contenu.iter().any(|c| *c != ' ')
        {
            contenu = &contenu[1..contenu.len() - 1];
        }
        if contenu.is_empty() {
            for _ in 0..2 * n {
                self.pousser('`');
            }
            return j + n;
        }
        let depart = self.longueur;
        for &c in contenu {
            self.pousser(c);
        }
        self.plages.push((depart, self.longueur, Attribut::Code));
        j + n
    }
}

/// Début de la marque fermante de l'emphase que la suite de `n` caractères en `i` ouvrirait,
/// cherchée avant `fin` ; `None` si cette suite n'ouvre rien.
fn fermante(caracteres: &[char], i: usize, n: usize, fin: usize) -> Option<usize> {
    let c = caracteres[i];
    if attributs(c, n).is_empty() {
        return None;
    }
    let mot = |x: Option<&char>| x.is_some_and(|x| x.is_alphanumeric());
    let apres = caracteres.get(i + n).filter(|_| i + n < fin);
    if apres.is_none_or(|x| x.is_whitespace()) || (c == '_' && i > 0 && mot(caracteres.get(i - 1))) {
        return None;
    }
    // Au moins un caractère d'emphase : la recherche commence après le premier.
    let mut j = i + n + 1;
    while j < fin {
        if caracteres[j] != c {
            j += 1;
            continue;
        }
        let m = suite(caracteres, j, fin, c);
        let avant_blanc = caracteres[j - 1].is_whitespace();
        let suivi_d_un_mot = c == '_' && j + m < fin && mot(caracteres.get(j + m));
        if m == n && !avant_blanc && !suivi_d_un_mot {
            return Some(j);
        }
        j += m;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Début, fin, gras, italique, barré.
    type Resume = (i32, i32, bool, bool, bool);

    fn portions(source: &str) -> (String, Vec<Resume>) {
        let (texte, p) = lire(source);
        (
            texte,
            p.iter()
                .map(|s| (s.start, s.end, s.bold, s.italic, s.strike))
                .collect(),
        )
    }

    #[test]
    fn gras_italique_barre() {
        assert_eq!(
            portions("Préchauffer le four à **200 °C**."),
            (
                "Préchauffer le four à 200 °C.".into(),
                vec![(22, 28, true, false, false)]
            )
        );
        assert_eq!(
            portions("__gras__ et _italique_ et *aussi*"),
            (
                "gras et italique et aussi".into(),
                vec![
                    (0, 4, true, false, false),
                    (8, 16, false, true, false),
                    (20, 25, false, true, false)
                ]
            )
        );
        assert_eq!(
            portions("***fort*** ~~non~~"),
            (
                "fort non".into(),
                vec![(0, 4, true, true, false), (5, 8, false, false, true)]
            )
        );
        // Imbriquées.
        assert_eq!(
            portions("**gras *et italique* encore**"),
            (
                "gras et italique encore".into(),
                vec![
                    (0, 5, true, false, false),
                    (5, 16, true, true, false),
                    (16, 23, true, false, false)
                ]
            )
        );
        // Bornes en UTF-16 : un émoji compte pour deux.
        assert_eq!(
            portions("🎉 *oui*"),
            ("🎉 oui".into(), vec![(3, 6, false, true, false)])
        );
    }

    #[test]
    fn marques_laissees_telles_quelles() {
        for brut in [
            "2 * 3 * 4",
            "** pas gras **",
            "nom_de_fichier_long",
            "mot__init__mot",
            "**ouvert seulement",
            "****",
            "~simple~",
            "*",
            "",
        ] {
            let (texte, p) = lire(brut);
            assert_eq!((texte.as_str(), p.len()), (brut, 0), "{brut}");
        }
        // `__init__` seul (entouré de blancs) est du gras, comme en Markdown.
        assert_eq!(portions("__init__").0, "init");
    }
}
