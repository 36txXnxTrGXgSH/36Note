//! Markdown enrichi (pour l'IA) : `**gras**`, `*italique*`, `~~barré~~` posés d'après les
//! portions, et le code en ligne `` `code` `` (D-061, aussi dans l'export Android : sans lui, le
//! code se lirait comme du texte). Les autres attributs (couleur, taille, surligneur, machine à
//! écrire, majuscules…) n'ont pas d'équivalent Markdown et sont ignorés : le texte d'origine
//! est écrit tel quel.
//!
//! Les marques ne franchissent jamais un saut de ligne (chaque ligne d'une liste devient un
//! élément) et laissent les espaces de bord à l'extérieur (« ** mot** » ne serait pas lu comme du
//! gras).

use crate::modele::{StyleSpan, utf16_vers_octet};

/// Attributs exprimables en Markdown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct Marques {
    gras: bool,
    italique: bool,
    barre: bool,
    code: bool,
}

impl Marques {
    /// Marques d'une portion ; `tout` faux : le code en ligne seulement.
    fn de(portion: &StyleSpan, tout: bool) -> Self {
        Self {
            gras: tout && portion.bold,
            italique: tout && portion.italic,
            barre: tout && portion.strike,
            code: portion.code,
        }
    }

    fn aucune(self) -> bool {
        self == Self::default()
    }

    /// Marques d'emphase ouvrantes (sans le code).
    fn ouvrir(self) -> String {
        let mut marque = String::new();
        if self.barre {
            marque.push_str("~~");
        }
        if self.gras {
            marque.push_str("**");
        }
        if self.italique {
            marque.push('*');
        }
        marque
    }

    fn fermer(self) -> String {
        self.ouvrir().chars().rev().collect()
    }
}

/// `coeur` en code en ligne : une suite d'accents graves plus longue que toutes celles du texte,
/// et une espace de chaque côté quand le texte commence ou finit par un accent grave.
fn en_code(coeur: &str) -> String {
    let mut plus_longue = 0;
    let mut suite = 0;
    for c in coeur.chars() {
        suite = if c == '`' { suite + 1 } else { 0 };
        plus_longue = plus_longue.max(suite);
    }
    let marque = "`".repeat(plus_longue + 1);
    let espace = if coeur.starts_with('`') || coeur.ends_with('`') {
        " "
    } else {
        ""
    };
    format!("{marque}{espace}{coeur}{espace}{marque}")
}

/// Octet correspondant à une borne UTF-16 de portion (négative = 0).
fn octet(texte: &str, borne: i32) -> usize {
    utf16_vers_octet(texte, usize::try_from(borne).unwrap_or(0))
}

/// Le texte avec ses marques Markdown ; `tout` faux : le code en ligne seulement (export
/// Android).
pub(super) fn poser(texte: &str, portions: &[StyleSpan], tout: bool) -> String {
    let utiles: Vec<(usize, usize, Marques)> = portions
        .iter()
        .map(|p| (octet(texte, p.start), octet(texte, p.end), Marques::de(p, tout)))
        .filter(|(debut, fin, marques)| debut < fin && !marques.aucune())
        .collect();
    if utiles.is_empty() {
        return texte.to_owned();
    }

    // Découpe aux bornes des portions et autour de chaque saut de ligne.
    let mut bornes = vec![0, texte.len()];
    for (debut, fin, _) in &utiles {
        bornes.push(*debut);
        bornes.push(*fin);
    }
    for (position, _) in texte.match_indices('\n') {
        bornes.push(position);
        bornes.push(position + 1);
    }
    bornes.sort_unstable();
    bornes.dedup();

    // Morceaux de mêmes marques, fusionnés quand ils se suivent.
    let mut morceaux: Vec<(usize, usize, Marques)> = Vec::new();
    for paire in bornes.windows(2) {
        let (debut, fin) = (paire[0], paire[1]);
        let mut marques = Marques::default();
        if &texte[debut..fin] != "\n" {
            for (d, f, m) in &utiles {
                if *d <= debut && fin <= *f {
                    marques.gras |= m.gras;
                    marques.italique |= m.italique;
                    marques.barre |= m.barre;
                    marques.code |= m.code;
                }
            }
        }
        match morceaux.last_mut() {
            Some(dernier) if dernier.2 == marques => dernier.1 = fin,
            _ => morceaux.push((debut, fin, marques)),
        }
    }

    let mut sortie = String::with_capacity(texte.len() + 16);
    for (debut, fin, marques) in morceaux {
        let morceau = &texte[debut..fin];
        let coeur = morceau.trim();
        if marques.aucune() || coeur.is_empty() {
            sortie.push_str(morceau);
            continue;
        }
        let avant = &morceau[..morceau.len() - morceau.trim_start().len()];
        let apres = &morceau[morceau.trim_end().len()..];
        sortie.push_str(avant);
        sortie.push_str(&marques.ouvrir());
        if marques.code {
            sortie.push_str(&en_code(coeur));
        } else {
            sortie.push_str(coeur);
        }
        sortie.push_str(&marques.fermer());
        sortie.push_str(apres);
    }
    sortie
}
