//! Markdown enrichi (pour l'IA) : `**gras**`, `*italique*`, `~~barré~~` posés d'après les
//! portions. Les autres attributs (couleur, taille, surligneur…) n'ont pas d'équivalent Markdown
//! et sont ignorés.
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
}

impl Marques {
    fn de(portion: &StyleSpan) -> Self {
        Self {
            gras: portion.bold,
            italique: portion.italic,
            barre: portion.strike,
        }
    }

    fn aucune(self) -> bool {
        self == Self::default()
    }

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

/// Octet correspondant à une borne UTF-16 de portion (négative = 0).
fn octet(texte: &str, borne: i32) -> usize {
    utf16_vers_octet(texte, usize::try_from(borne).unwrap_or(0))
}

/// Le texte avec ses marques Markdown.
pub(super) fn poser(texte: &str, portions: &[StyleSpan]) -> String {
    let utiles: Vec<(usize, usize, Marques)> = portions
        .iter()
        .map(|p| (octet(texte, p.start), octet(texte, p.end), Marques::de(p)))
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
        sortie.push_str(coeur);
        sortie.push_str(&marques.fermer());
        sortie.push_str(apres);
    }
    sortie
}
