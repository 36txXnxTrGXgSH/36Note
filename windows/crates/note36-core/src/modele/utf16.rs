//! Conversions entre indices UTF-16 (ceux de Kotlin, donc des `StyleSpan`) et indices d'octets
//! Rust (D-015).
//!
//! Un caractère hors du plan de base (« 😀 ») compte pour **deux** unités UTF-16 et quatre
//! octets ; « é » pour une unité et deux octets. Un indice UTF-16 qui tombe au milieu d'une paire
//! de substitution est ramené au début du caractère, de même qu'un indice d'octet au milieu d'un
//! caractère.

/// Longueur du texte en unités UTF-16 (`String.length` de Kotlin).
pub fn longueur_utf16(texte: &str) -> usize {
    texte.chars().map(char::len_utf16).sum()
}

/// Indice d'octet correspondant à l'indice UTF-16 `indice`. Au-delà de la fin, donne la longueur
/// du texte en octets ; au milieu d'une paire de substitution, le début du caractère.
pub fn utf16_vers_octet(texte: &str, indice: usize) -> usize {
    let mut unites = 0;
    for (octet, caractere) in texte.char_indices() {
        let suivant = unites + caractere.len_utf16();
        if indice < suivant {
            return octet;
        }
        unites = suivant;
    }
    texte.len()
}

/// Indice UTF-16 correspondant à l'indice d'octet `octet`. Au-delà de la fin, donne la longueur
/// UTF-16 ; au milieu d'un caractère, l'indice du début de ce caractère.
pub fn octet_vers_utf16(texte: &str, octet: usize) -> usize {
    let mut unites = 0;
    for (debut, caractere) in texte.char_indices() {
        if octet < debut + caractere.len_utf8() {
            return unites;
        }
        unites += caractere.len_utf16();
    }
    unites
}
