//! Liens détectés dans le texte (FR-033), avec le motif de `ui/common/LinkText.kt` (le même vit
//! dans `app.js`, la page du PC) :
//!
//! ```text
//! ((https?://|www\.)[\w\-@:%._+~#=]{1,256}\.[a-z]{2,10}\b[\w\-@:%_+.~#?&/=()]*)
//! |([\w.+-]+@[\w-]+\.[a-z]{2,10})
//! |((?<![\w/])\+?\d(?:[ .-]?\d){8,14}(?![\w/]))        (insensible à la casse)
//! ```
//!
//! Pas de crate d'expressions régulières : le motif est déroulé à la main, en suivant l'ordre
//! d'essai d'un moteur à retour arrière (adresse web, puis courriel, puis téléphone, à chaque
//! position, sans chevauchement). Comme sur Android (moteur ICU), `\w` comprend les lettres
//! accentuées.
//!
//! Affichage (FR-144) : un lien a la couleur `lien` **sans** souligné ; il n'est souligné qu'au
//! survol du pointeur ([`souligner`], ligne et colonnes gardées une image dans le contexte egui
//! par [`poser_survol`]), ou si l'utilisateur l'a souligné lui-même (Ctrl+U).

use std::ops::Range;

use egui::{Color32, Context, Galley, Id, Painter, Pos2, Stroke};

/// Lien sous le pointeur dans la zone `zone` : (ligne, colonnes), ou rien.
pub(super) fn poser_survol(ctx: &Context, zone: Id, survol: Option<(usize, Range<usize>)>) {
    ctx.data_mut(|d| d.insert_temp(zone.with("lien-survole"), survol));
}

/// Lien survolé dans la zone `zone`, posé par [`poser_survol`].
pub(super) fn survol(ctx: &Context, zone: Id) -> Option<(usize, Range<usize>)> {
    ctx.data(|d| d.get_temp::<Option<(usize, Range<usize>)>>(zone.with("lien-survole")))
        .flatten()
}

/// Souligne les caractères `colonnes` de la ligne `galley` peinte en `coin`, rangée par rangée
/// (un lien replié est souligné sur chaque rangée), au bas de la boîte des polices de la rangée
/// — là où `centrage` pose le souligné du texte.
pub(super) fn souligner(
    peintre: &Painter,
    galley: &Galley,
    coin: Pos2,
    colonnes: Range<usize>,
    couleur: Color32,
) {
    let mut debut = 0;
    for rangee in &galley.rows {
        let mut abscisses: Option<(f32, f32)> = None;
        for (j, g) in rangee.glyphs.iter().enumerate() {
            if colonnes.contains(&(debut + j)) {
                let (a, _) = abscisses.unwrap_or((g.pos.x, 0.0));
                abscisses = Some((a, g.pos.x + g.advance_width));
            }
        }
        debut += rangee.char_count_including_newline();
        let Some((a, b)) = abscisses else { continue };
        let bas = rangee
            .glyphs
            .iter()
            .map(|g| g.pos.y - g.font_ascent + g.font_height)
            .fold(f32::NEG_INFINITY, f32::max);
        let y = coin.y + rangee.pos.y + bas.min(rangee.size.y) - 0.5;
        peintre.hline(
            (coin.x + rangee.pos.x + a)..=(coin.x + rangee.pos.x + b),
            y,
            Stroke::new(1.0_f32, couleur),
        );
    }
}

/// Un lien trouvé dans une ligne.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lien {
    /// Bornes en octets dans le texte de la ligne.
    pub octets: Range<usize>,
    /// Bornes en caractères (colonnes du curseur).
    pub colonnes: Range<usize>,
    /// Texte du lien tel qu'écrit.
    pub brut: String,
}

impl Lien {
    /// Adresse à ouvrir (voir [`normaliser`]).
    pub fn adresse(&self) -> String {
        normaliser(&self.brut)
    }
}

/// Adresse à ouvrir pour un lien écrit : `normalizeLink` d'Android (`www.` → `https://`,
/// courriel → `mailto:`, téléphone → `tel:` sans séparateurs).
pub fn normaliser(brut: &str) -> String {
    let minuscule = brut.to_lowercase();
    if minuscule.starts_with("http://") || minuscule.starts_with("https://") {
        brut.to_owned()
    } else if brut.contains('@') && !brut.contains(' ') {
        format!("mailto:{brut}")
    } else if minuscule.starts_with("www.") {
        format!("https://{brut}")
    } else if brut.starts_with(|c: char| c.is_ascii_digit() || c == '+') {
        let chiffres: String = brut.chars().filter(|c| c.is_ascii_digit() || *c == '+').collect();
        format!("tel:{chiffres}")
    } else {
        format!("https://{brut}")
    }
}

fn mot(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn adresse_debut(c: char) -> bool {
    mot(c) || "-@:%._+~#=".contains(c)
}

fn adresse_suite(c: char) -> bool {
    mot(c) || "-@:%_+.~#?&/=()".contains(c)
}

fn partie_locale(c: char) -> bool {
    mot(c) || ".+-".contains(c)
}

fn domaine(c: char) -> bool {
    mot(c) || c == '-'
}

fn separateur(c: char) -> bool {
    matches!(c, ' ' | '.' | '-')
}

/// Nombre de caractères consécutifs depuis `i` qui vérifient `f`.
fn suite(cs: &[char], i: usize, f: impl Fn(char) -> bool) -> usize {
    cs.get(i..)
        .map_or(0, |reste| reste.iter().take_while(|c| f(**c)).count())
}

fn commence_par(cs: &[char], i: usize, prefixe: &str) -> bool {
    let n = prefixe.chars().count();
    cs.get(i..i + n).is_some_and(|morceau| {
        morceau
            .iter()
            .zip(prefixe.chars())
            .all(|(a, b)| a.to_ascii_lowercase() == b)
    })
}

/// Adresse web commençant en `i` : fin (exclue) si elle y est.
fn adresse_web(cs: &[char], i: usize) -> Option<usize> {
    let p = if commence_par(cs, i, "https://") {
        i + 8
    } else if commence_par(cs, i, "http://") {
        i + 7
    } else if commence_par(cs, i, "www.") {
        i + 4
    } else {
        return None;
    };
    let fin_debut = p + suite(cs, p, adresse_debut);
    // `[…]{1,256}` gourmand puis `\.[a-z]{2,10}\b` : le point le plus à droite qui convient.
    for k in (p + 1..=fin_debut.min(p + 256)).rev() {
        if cs.get(k) != Some(&'.') {
            continue;
        }
        let lettres = suite(cs, k + 1, |c| c.is_ascii_alphabetic());
        let apres = k + 1 + lettres;
        if (2..=10).contains(&lettres) && !cs.get(apres).is_some_and(|c| mot(*c)) {
            return Some(apres + suite(cs, apres, adresse_suite));
        }
    }
    None
}

/// Courriel commençant en `i`.
fn courriel(cs: &[char], i: usize) -> Option<usize> {
    let locale = suite(cs, i, partie_locale);
    let arobase = i + locale;
    if locale == 0 || cs.get(arobase) != Some(&'@') {
        return None;
    }
    let nom = suite(cs, arobase + 1, domaine);
    let point = arobase + 1 + nom;
    if nom == 0 || cs.get(point) != Some(&'.') {
        return None;
    }
    let lettres = suite(cs, point + 1, |c| c.is_ascii_alphabetic());
    (lettres >= 2).then(|| point + 1 + lettres.min(10))
}

/// Numéro de téléphone commençant en `i` (motif strict de la 1.13 d'Android).
fn telephone(cs: &[char], i: usize) -> Option<usize> {
    let bord = |c: Option<&char>| c.is_some_and(|c| mot(*c) || *c == '/');
    if i > 0 && bord(cs.get(i - 1)) {
        return None;
    }
    let q = if cs.get(i) == Some(&'+') { i + 1 } else { i };
    if !cs.get(q).is_some_and(char::is_ascii_digit) {
        return None;
    }
    let chiffre = |j: usize| cs.get(j).is_some_and(char::is_ascii_digit);
    // Fin après chaque répétition de `[ .-]?\d`.
    let mut fins = vec![q + 1];
    let mut pos = q + 1;
    while fins.len() <= 14 {
        if cs.get(pos).is_some_and(|c| separateur(*c)) && chiffre(pos + 1) {
            pos += 2;
        } else if chiffre(pos) {
            pos += 1;
        } else {
            break;
        }
        fins.push(pos);
    }
    // Répétitions : 14 au plus, 8 au moins, la plus longue que rien ne colle.
    (8..fins.len())
        .rev()
        .map(|r| fins[r])
        .find(|&fin| !bord(cs.get(fin)))
}

/// Liens d'un texte, de gauche à droite, sans chevauchement.
pub fn trouver(texte: &str) -> Vec<Lien> {
    let cs: Vec<char> = texte.chars().collect();
    // Octet du début de chaque caractère, plus la fin.
    let mut octets: Vec<usize> = texte.char_indices().map(|(o, _)| o).collect();
    octets.push(texte.len());
    let mut liens = Vec::new();
    let mut i = 0;
    // Aucun courriel ne commence avant cette position. Quand il n'y en a pas en `i`, il n'y en a
    // pas non plus plus loin dans la même suite de caractères (même « @ », même domaine) : la
    // relire à chaque caractère figerait la saisie sur un très long mot (clé, données encodées).
    let mut sans_courriel = 0;
    while i < cs.len() {
        let fin = adresse_web(&cs, i)
            .or_else(|| {
                if i < sans_courriel {
                    return None;
                }
                let fin = courriel(&cs, i);
                if fin.is_none() {
                    sans_courriel = i + suite(&cs, i, partie_locale);
                }
                fin
            })
            .or_else(|| telephone(&cs, i));
        match fin {
            Some(fin) if fin > i => {
                let octets = octets[i]..octets[fin];
                liens.push(Lien {
                    brut: texte[octets.clone()].to_owned(),
                    octets,
                    colonnes: i..fin,
                });
                i = fin;
            }
            _ => i += 1,
        }
    }
    liens
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bruts(texte: &str) -> Vec<String> {
        trouver(texte).into_iter().map(|l| l.brut).collect()
    }

    #[test]
    fn adresses_web() {
        assert_eq!(
            bruts("voir https://exemple.fr/page?a=1&b=(2) ensuite"),
            ["https://exemple.fr/page?a=1&b=(2)"]
        );
        assert_eq!(
            bruts("WWW.Exemple.COM, puis http://a.b.org."),
            ["WWW.Exemple.COM", "http://a.b.org."]
        );
        assert_eq!(bruts("www.sans-domaine"), Vec::<String>::new());
        assert_eq!(
            bruts("http://x.abcdefghijk"),
            Vec::<String>::new(),
            "suffixe de plus de 10 lettres"
        );
        assert_eq!(bruts("ftp://exemple.fr"), Vec::<String>::new());
    }

    /// Une clé ou des données encodées, sans aucun espace. La borne est très large (moins d'une
    /// seconde attendue, des minutes si chaque caractère relisait tout le mot).
    #[test]
    fn tres_long_mot_sans_lien() {
        let mot = "a1b2".repeat(25_000);
        let chrono = std::time::Instant::now();
        assert_eq!(bruts(&mot), Vec::<String>::new());
        assert!(chrono.elapsed().as_secs() < 10, "{:?}", chrono.elapsed());
    }

    #[test]
    fn courriels() {
        assert_eq!(
            bruts("écrire à jean.dupont+note@exemple-site.fr ce soir"),
            ["jean.dupont+note@exemple-site.fr"]
        );
        assert_eq!(bruts("a@b.c"), Vec::<String>::new());
    }

    #[test]
    fn telephones_stricts() {
        assert_eq!(bruts("appeler le 06 12 34 56 78."), ["06 12 34 56 78"]);
        assert_eq!(bruts("ou +33 6 12 34 56 78"), ["+33 6 12 34 56 78"]);
        assert_eq!(bruts("0612345678"), ["0612345678"]);
        // Périodes et dates : jamais des numéros (motif strict de la 1.13).
        assert_eq!(bruts("2018 - 01/2024"), Vec::<String>::new());
        assert_eq!(bruts("réf. 12/345678901"), Vec::<String>::new());
        assert_eq!(
            bruts("06  12 34 56 78"),
            Vec::<String>::new(),
            "deux espaces de suite"
        );
        assert_eq!(bruts("1234567"), Vec::<String>::new(), "moins de neuf chiffres");
        assert_eq!(bruts("x0612345678"), Vec::<String>::new(), "collé à un mot");
    }

    #[test]
    fn bornes_en_octets_et_en_colonnes_avec_emoji() {
        let liens = trouver("🎉 é www.exemple.fr");
        assert_eq!(liens.len(), 1);
        assert_eq!(liens[0].colonnes, 4..18);
        assert_eq!(liens[0].octets, 8..22);
        assert_eq!(liens[0].adresse(), "https://www.exemple.fr");
    }

    #[test]
    fn adresses_a_ouvrir() {
        assert_eq!(normaliser("https://a.fr"), "https://a.fr");
        assert_eq!(normaliser("a@b.fr"), "mailto:a@b.fr");
        assert_eq!(normaliser("+33 6 12.34-56 78"), "tel:+33612345678");
        assert_eq!(normaliser("www.a.fr"), "https://www.a.fr");
    }
}
