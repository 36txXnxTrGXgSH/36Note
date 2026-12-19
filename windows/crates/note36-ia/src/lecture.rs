//! Lecture de l'entrée standard ligne par ligne (transport stdio de MCP : un message JSON par
//! ligne, terminé par `\n`).
//!
//! Une ligne plus longue que la limite n'est jamais gardée en mémoire en entier : ses octets sont
//! jetés jusqu'au prochain `\n` et la ligne est signalée comme [`Ligne::TropLongue`].

use std::io::{self, BufRead};

/// Taille maximale d'une ligne (10 Mio), sans le `\n` final.
pub const LIMITE_LIGNE: usize = 10 * 1024 * 1024;

/// Une ligne lue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ligne {
    /// Contenu de la ligne, sans `\n` ni `\r` final.
    Complete(Vec<u8>),
    /// Ligne de plus de `limite` octets, jetée.
    TropLongue,
}

/// Lit la prochaine ligne de `entree` ; `None` à la fin de l'entrée. Une dernière ligne sans `\n`
/// final est rendue comme les autres.
pub fn lire_ligne<R: BufRead>(entree: &mut R, limite: usize) -> io::Result<Option<Ligne>> {
    let mut tampon = Vec::new();
    let mut trop_longue = false;
    let mut lu_quelque_chose = false;
    loop {
        let disponible = match entree.fill_buf() {
            Ok(octets) => octets,
            Err(erreur) if erreur.kind() == io::ErrorKind::Interrupted => continue,
            Err(erreur) => return Err(erreur),
        };
        if disponible.is_empty() {
            // Fin de l'entrée.
            if !lu_quelque_chose {
                return Ok(None);
            }
            break;
        }
        lu_quelque_chose = true;
        let (morceau, fin_de_ligne) = match disponible.iter().position(|&o| o == b'\n') {
            Some(position) => (&disponible[..position], Some(position + 1)),
            None => (disponible, None),
        };
        if !trop_longue {
            if tampon.len() + morceau.len() > limite {
                trop_longue = true;
                tampon = Vec::new();
            } else {
                tampon.extend_from_slice(morceau);
            }
        }
        let consomme = fin_de_ligne.unwrap_or(disponible.len());
        entree.consume(consomme);
        if fin_de_ligne.is_some() {
            break;
        }
    }
    if trop_longue {
        return Ok(Some(Ligne::TropLongue));
    }
    if tampon.last() == Some(&b'\r') {
        tampon.pop();
    }
    Ok(Some(Ligne::Complete(tampon)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufReader, Cursor};

    fn toutes(entree: &[u8], limite: usize, capacite: usize) -> Vec<Ligne> {
        let mut lecteur = BufReader::with_capacity(capacite, Cursor::new(entree.to_vec()));
        let mut lignes = Vec::new();
        while let Some(ligne) = lire_ligne(&mut lecteur, limite).unwrap() {
            lignes.push(ligne);
        }
        lignes
    }

    fn complete(texte: &str) -> Ligne {
        Ligne::Complete(texte.as_bytes().to_vec())
    }

    #[test]
    fn lignes_simples_crlf_et_derniere_sans_fin() {
        for capacite in [1, 3, 8192] {
            assert_eq!(
                toutes(b"un\r\ndeux\n\ntrois", 100, capacite),
                vec![complete("un"), complete("deux"), complete(""), complete("trois")]
            );
        }
    }

    #[test]
    fn entree_vide() {
        assert!(toutes(b"", 100, 8).is_empty());
        assert_eq!(toutes(b"\n", 100, 8), vec![complete("")]);
    }

    #[test]
    fn ligne_trop_longue_jetee_la_suivante_lue() {
        for capacite in [1, 4, 8192] {
            assert_eq!(
                toutes(b"abcdef\nabc\nabcd\n", 4, capacite),
                vec![Ligne::TropLongue, complete("abc"), complete("abcd")]
            );
        }
        // Trop longue en fin d'entrée, sans `\n`.
        assert_eq!(toutes(b"abcdef", 4, 2), vec![Ligne::TropLongue]);
    }
}
