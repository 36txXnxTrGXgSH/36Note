//! Presse-papiers HTML de la vue complète (FR-059).
//!
//! - **Copier** : la sélection devient un fragment HTML (paragraphes, listes, tableaux ; gras,
//!   italique, souligné, barré, couleur, surligneur, taille, exposant / indice), posé avec le
//!   texte brut dans le presse-papiers (format CF_HTML de Windows, écrit par `arboard`).
//! - **Coller** depuis Word ou une page web : analyse HTML minimale et tolérante (balayage
//!   manuel des balises comme `HtmlImporter.kt`, jamais d'expression régulière) qui garde le
//!   texte, les retours à la ligne des blocs et les mises en forme gras, italique, souligné,
//!   barré et couleur — ramenée à la teinte la plus proche de la palette ; une couleur grise
//!   (noir de Word, gris d'une page) n'est pas gardée : elle deviendrait illisible sur le fond
//!   sombre. Les listes (`<ul>` / `<ol>` d'une page, paragraphes `mso-list` de Word dont la puce
//!   ou le numéro est dans un `<span style='mso-list:Ignore'>`) deviennent des lignes à puces ou
//!   numérotées (FR-122), sans la marque écrite.
//! - Menu « Styles » (FR-139, D-061) : le code en ligne s'écrit `<code>`, la machine à écrire
//!   `<tt>`, « Petit » `<small>`, les majuscules `text-transform:uppercase` (le texte reste celui
//!   d'origine), le bloc de code `<pre><code>`, le chapeau `<p class="lead">` (taille et couleur
//!   en style). Au collage, `<code>` / `<kbd>` / `<samp>`, `<tt>` ou une police à chasse fixe,
//!   `<small>`, `text-transform:uppercase`, un fond coloré (surligneur, teinte la plus proche),
//!   `<pre>` (blancs gardés) et `class="lead"` reviennent en styles.
//! - Le HTML du presse-papiers est lu en entier (CF_HTML, coupé au premier NUL) : le fragment
//!   est repéré par ses commentaires `StartFragment` / `EndFragment`, à défaut par les décalages
//!   de l'en-tête (FR-122).

use std::fmt::Write as _;

use egui::Color32;
use note36_core::copie_tableau::{CelluleCollee, completer};
use note36_core::lignes::{Document, GenreLigne, Position};
use note36_core::modele::TableData;
use note36_core::styles::{Attribut, Changement};

use super::liens;
use super::mise_en_forme::{Effet, morceaux};
use crate::theme::{PALETTE, Theme};

/// Une mise en forme collée : de `debut` à `fin` (en caractères du texte collé).
#[derive(Debug, Clone, PartialEq)]
pub struct PortionCollee {
    pub debut: usize,
    pub fin: usize,
    pub changements: Vec<Changement>,
}

/// Texte collé et ses mises en forme.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Collage {
    pub texte: String,
    pub portions: Vec<PortionCollee>,
    /// Genre de chaque ligne de `texte` (puce, numéro) ; vide quand il n'y a aucune liste.
    pub genres: Vec<GenreLigne>,
    /// Style de paragraphe de chaque ligne (`chapeau`, `code`, FR-139) ; vide sans style.
    pub styles: Vec<Option<String>>,
    /// Texte tel que le copient les logiciels en texte brut : `texte` plus les marques de liste
    /// de Word (« - », « 1. »), pour reconnaître le texte collé ([`redonne_le_texte`]).
    pub reference: String,
}

impl Collage {
    /// Le collage porte-t-il de la mise en forme (portions ou listes) ?
    pub fn mis_en_forme(&self) -> bool {
        !self.portions.is_empty()
            || self.genres.iter().any(|g| *g != GenreLigne::Texte)
            || self.styles.iter().any(Option::is_some)
    }
}

/// Le collage `collage` correspond-il au texte brut `texte` qu'egui vient de coller ? Seuls les
/// lettres et les chiffres comptent : blancs, tabulations et puces (« • », « · », « - ») varient
/// d'un logiciel à l'autre.
pub fn redonne_le_texte(collage: &Collage, texte: &str) -> bool {
    let signes = |s: &str| s.chars().filter(|c| c.is_alphanumeric()).collect::<String>();
    let voulu = signes(texte);
    signes(&collage.reference) == voulu || signes(&collage.texte) == voulu
}

/// Marque d'une liste de Word numérotée (« 1. », « a) », « iv. ») plutôt qu'à puces (« · »,
/// « o », « - », « § »).
fn marque_numerotee(marque: &str) -> bool {
    let m = marque.trim();
    let Some(corps) = m.strip_suffix('.').or_else(|| m.strip_suffix(')')) else {
        return false;
    };
    let romain = |c: char| "ivxlcdmIVXLCDM".contains(c);
    !corps.is_empty()
        && (corps.chars().all(|c| c.is_ascii_digit())
            || (corps.chars().count() == 1 && corps.chars().all(|c| c.is_ascii_alphabetic()))
            || corps.chars().all(romain))
}

/// Mise en forme en cours pendant l'analyse.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Style {
    gras: bool,
    italique: bool,
    souligne: bool,
    barre: bool,
    couleur: Option<i32>,
    /// Dans la marque d'une liste de Word (`mso-list:Ignore`) : texte non collé.
    marque_liste: bool,
    /// Menu « Styles » (FR-139) : code en ligne, chasse fixe, majuscules, petit, surligneur ; dans
    /// un `<pre>` (blancs gardés, lignes d'un bloc de code).
    code: bool,
    mono: bool,
    majuscules: bool,
    petit: bool,
    surligneur: Option<i32>,
    pre: bool,
}

impl Style {
    fn changements(&self) -> Vec<Changement> {
        let mut c = Vec::new();
        for (oui, a) in [
            (self.gras, Attribut::Gras),
            (self.italique, Attribut::Italique),
            (self.souligne, Attribut::Souligne),
            (self.barre, Attribut::Barre),
        ] {
            if oui {
                c.push(Changement::attribut(a, true));
            }
        }
        if let Some(i) = self.couleur {
            c.push(Changement::couleur(i));
        }
        // Dans un bloc de code, le code en ligne et la chasse fixe vont de soi.
        let code = self.code && !self.pre;
        for (oui, a) in [
            (code, Attribut::Code),
            (self.mono && !code && !self.pre, Attribut::Mono),
            (self.majuscules, Attribut::Majuscules),
        ] {
            if oui {
                c.push(Changement::attribut(a, true));
            }
        }
        if self.petit {
            c.push(Changement::cran(super::menu_styles::CRAN_PETIT));
        }
        if let Some(h) = self.surligneur {
            c.push(Changement {
                surligneur: Some(h),
                ..Changement::default()
            });
        }
        c
    }
}

/// Balise repérée : nom en minuscules, fermante ou non, attributs bruts, fin dans le texte.
struct Balise<'a> {
    nom: String,
    fermante: bool,
    attributs: &'a str,
    debut: usize,
    fin: usize,
}

/// Balise suivante à partir de l'octet `depuis` (les « > » entre guillemets sont traversés ;
/// une balise jamais refermée finit au « < » suivant).
fn balise_suivante(source: &str, depuis: usize) -> Option<Balise<'_>> {
    let octets = source.as_bytes();
    let mut i = source.get(depuis..)?.find('<')? + depuis;
    loop {
        let mut c = i + 1;
        let fermante = octets.get(c) == Some(&b'/');
        if fermante {
            c += 1;
        }
        let debut_nom = c;
        while octets.get(c).is_some_and(|b| b.is_ascii_alphanumeric()) {
            c += 1;
        }
        let nom_valide = c > debut_nom && octets[debut_nom].is_ascii_alphabetic();
        // Commentaire, `<!DOCTYPE>`, commentaires conditionnels de Word (`<![if …]>`) : sautés.
        if source[i..].starts_with("<!") {
            let fin = if source[i..].starts_with("<!--") {
                source[i..].find("-->").map_or(source.len(), |f| i + f + 3)
            } else {
                source[i..].find('>').map_or(source.len(), |f| i + f + 1)
            };
            return Some(Balise {
                nom: "!--".into(),
                fermante: false,
                attributs: "",
                debut: i,
                fin,
            });
        }
        if !nom_valide {
            i = source.get(i + 1..)?.find('<')? + i + 1;
            continue;
        }
        let nom = source[debut_nom..c].to_ascii_lowercase();
        let debut_attributs = c;
        let mut guillemet: Option<u8> = None;
        while let Some(&b) = octets.get(c) {
            match guillemet {
                Some(q) if b == q => guillemet = None,
                Some(_) => {}
                None if b == b'"' || b == b'\'' => guillemet = Some(b),
                None if b == b'>' => {
                    return Some(Balise {
                        nom,
                        fermante,
                        attributs: &source[debut_attributs..c],
                        debut: i,
                        fin: c + 1,
                    });
                }
                None if b == b'<' => {
                    return Some(Balise {
                        nom,
                        fermante,
                        attributs: &source[debut_attributs..c],
                        debut: i,
                        fin: c,
                    });
                }
                None => {}
            }
            c += 1;
        }
        return Some(Balise {
            nom,
            fermante,
            attributs: &source[debut_attributs..],
            debut: i,
            fin: source.len(),
        });
    }
}

/// Valeur d'un attribut (`style="…"`, `color=red`), insensible à la casse du nom.
fn attribut<'a>(attributs: &'a str, nom: &str) -> Option<&'a str> {
    let bas = attributs.to_ascii_lowercase();
    let mut depuis = 0;
    while let Some(i) = bas[depuis..].find(nom) {
        let i = depuis + i;
        depuis = i + nom.len();
        let avant_ok =
            i == 0 || !bas.as_bytes()[i - 1].is_ascii_alphanumeric() && bas.as_bytes()[i - 1] != b'-';
        let reste = bas[depuis..].trim_start();
        if !avant_ok || !reste.starts_with('=') {
            continue;
        }
        let ecart = bas.len() - reste.len();
        let valeur = attributs[ecart + 1..].trim_start();
        let debut = attributs.len() - valeur.len();
        return Some(match valeur.chars().next() {
            Some(q @ ('"' | '\'')) => {
                let corps = &attributs[debut + 1..];
                corps.find(q).map_or(corps, |f| &corps[..f])
            }
            _ => {
                let fin = valeur
                    .find(|c: char| c.is_whitespace() || c == '>')
                    .unwrap_or(valeur.len());
                &attributs[debut..debut + fin]
            }
        });
    }
    None
}

/// Décode les entités courantes (`&amp;`, `&nbsp;`, `&#233;`, `&#xE9;`…).
fn decoder_entites(texte: &str) -> String {
    let mut sortie = String::with_capacity(texte.len());
    let mut reste = texte;
    while let Some(i) = reste.find('&') {
        sortie.push_str(&reste[..i]);
        reste = &reste[i..];
        // Seulement les octets d'une entité : chercher « ; » jusqu'au bout à chaque « & » rendrait
        // interminable un texte qui en est plein.
        let fin = reste.bytes().take(11).position(|octet| octet == b';');
        let Some(fin) = fin else {
            sortie.push('&');
            reste = &reste[1..];
            continue;
        };
        let nom = &reste[1..fin];
        let caractere = match nom {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some(' '),
            "laquo" => Some('«'),
            "raquo" => Some('»'),
            "euro" => Some('€'),
            "hellip" => Some('…'),
            "rsquo" => Some('’'),
            "lsquo" => Some('‘'),
            "ndash" => Some('–'),
            "mdash" => Some('—'),
            "eacute" => Some('é'),
            "egrave" => Some('è'),
            "ecirc" => Some('ê'),
            "euml" => Some('ë'),
            "agrave" => Some('à'),
            "acirc" => Some('â'),
            "ccedil" => Some('ç'),
            "icirc" => Some('î'),
            "iuml" => Some('ï'),
            "ocirc" => Some('ô'),
            "ugrave" => Some('ù'),
            "ucirc" => Some('û'),
            "oelig" => Some('œ'),
            "Eacute" => Some('É'),
            "Agrave" => Some('À'),
            "middot" => Some('·'),
            "bull" => Some('•'),
            "deg" => Some('°'),
            "copy" => Some('©'),
            _ => nom
                .strip_prefix("#x")
                .or_else(|| nom.strip_prefix("#X"))
                .and_then(|h| u32::from_str_radix(h, 16).ok())
                .or_else(|| nom.strip_prefix('#').and_then(|d| d.parse().ok()))
                .and_then(char::from_u32),
        };
        match caractere {
            Some(c) => {
                sortie.push(if c == '\u{a0}' { ' ' } else { c });
                reste = &reste[fin + 1..];
            }
            None => {
                sortie.push('&');
                reste = &reste[1..];
            }
        }
    }
    sortie.push_str(reste);
    sortie
}

/// Couleur CSS (`#rgb`, `#rrggbb`, `rgb(r, g, b)`, quelques noms) en composantes.
fn couleur_css(valeur: &str) -> Option<[u8; 3]> {
    let v = valeur
        .trim()
        .trim_end_matches("!important")
        .trim()
        .to_ascii_lowercase();
    if let Some(h) = v.strip_prefix('#') {
        // Les découpes par octets ci-dessous exigent de l'ASCII (« #aé€ » fait 6 octets).
        if !h.is_ascii() {
            return None;
        }
        let n = |s: &str| u8::from_str_radix(s, 16).ok();
        return match h.len() {
            3 => {
                let c: Vec<u8> = h.chars().filter_map(|c| n(&format!("{c}{c}"))).collect();
                (c.len() == 3).then(|| [c[0], c[1], c[2]])
            }
            6 => Some([n(&h[0..2])?, n(&h[2..4])?, n(&h[4..6])?]),
            _ => None,
        };
    }
    if let Some(corps) = v.strip_prefix("rgb(").or_else(|| v.strip_prefix("rgba(")) {
        let c: Vec<u8> = corps
            .trim_end_matches(')')
            .split(',')
            .take(3)
            .filter_map(|x| x.trim().parse::<f32>().ok())
            .map(|x| x.clamp(0.0, 255.0) as u8)
            .collect();
        return (c.len() == 3).then(|| [c[0], c[1], c[2]]);
    }
    match v.as_str() {
        "red" => Some([255, 0, 0]),
        "green" => Some([0, 128, 0]),
        "blue" => Some([0, 0, 255]),
        "orange" => Some([255, 165, 0]),
        "purple" => Some([128, 0, 128]),
        "yellow" => Some([255, 255, 0]),
        "black" | "windowtext" => Some([0, 0, 0]),
        "white" => Some([255, 255, 255]),
        "gray" | "grey" => Some([128, 128, 128]),
        _ => None,
    }
}

/// Teinte de la palette la plus proche (hors la teinte neutre 0) ; `None` pour une couleur
/// grise (noir, blanc, gris : texte ordinaire d'un autre logiciel).
pub fn teinte_proche(rgb: [u8; 3]) -> Option<i32> {
    let (max, min) = (rgb.iter().max().copied()?, rgb.iter().min().copied()?);
    if max.saturating_sub(min) < 40 {
        return None;
    }
    let distance = |c: Color32| {
        let d = |a: u8, b: u8| (i32::from(a) - i32::from(b)).pow(2);
        d(c.r(), rgb[0]) * 3 + d(c.g(), rgb[1]) * 4 + d(c.b(), rgb[2]) * 2
    };
    PALETTE
        .iter()
        .enumerate()
        .skip(1)
        .min_by_key(|(_, c)| distance(**c))
        .and_then(|(i, _)| i32::try_from(i).ok())
}

/// Style apporté par une balise ouvrante.
fn style_de(balise: &Balise<'_>, parent: Style) -> Style {
    let mut s = parent;
    match balise.nom.as_str() {
        "b" | "strong" => s.gras = true,
        "i" | "em" => s.italique = true,
        "u" | "ins" => s.souligne = true,
        "s" | "strike" | "del" => s.barre = true,
        "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "th" => s.gras = true,
        "code" | "kbd" | "samp" => s.code = true,
        "tt" => s.mono = true,
        "small" => s.petit = true,
        "pre" => s.pre = true,
        _ => {}
    }
    if let Some(c) = attribut(balise.attributs, "color").and_then(couleur_css) {
        s.couleur = teinte_proche(c);
    }
    if let Some(style) = attribut(balise.attributs, "style") {
        for declaration in style.split(';') {
            let Some((propriete, valeur)) = declaration.split_once(':') else {
                continue;
            };
            let valeur = valeur.trim().to_ascii_lowercase();
            match propriete.trim().to_ascii_lowercase().as_str() {
                "font-weight" => {
                    s.gras = valeur.starts_with("bold") || valeur.parse::<u32>().is_ok_and(|p| p >= 600);
                }
                "font-style" => s.italique = valeur.starts_with("italic") || valeur.starts_with("oblique"),
                "text-decoration" | "text-decoration-line" => {
                    s.souligne |= valeur.contains("underline");
                    s.barre |= valeur.contains("line-through");
                    if valeur.starts_with("none") {
                        s.souligne = false;
                        s.barre = false;
                    }
                }
                "color" => {
                    if let Some(c) = couleur_css(&valeur) {
                        s.couleur = teinte_proche(c);
                    }
                }
                "mso-list" if valeur.starts_with("ignore") => s.marque_liste = true,
                "font-family" => {
                    s.mono = ["mono", "courier", "consolas", "menlo", "hack"]
                        .iter()
                        .any(|f| valeur.contains(f));
                }
                "text-transform" => s.majuscules = valeur.starts_with("uppercase"),
                "background" | "background-color" => {
                    s.surligneur = couleur_css(&valeur).and_then(teinte_proche);
                }
                _ => {}
            }
        }
    }
    s
}

/// Paragraphe d'une liste de Word : `style='…mso-list:l0 level1 lfo1'` (pas `Ignore`).
fn paragraphe_de_liste_word(balise: &Balise<'_>) -> bool {
    attribut(balise.attributs, "style").is_some_and(|style| {
        style.split(';').any(|d| {
            d.split_once(':').is_some_and(|(p, v)| {
                p.trim().eq_ignore_ascii_case("mso-list")
                    && !v.trim().to_ascii_lowercase().starts_with("ignore")
            })
        })
    })
}

/// Balises qui finissent une ligne (un paragraphe, un élément de liste, une rangée…).
fn est_bloc(nom: &str) -> bool {
    matches!(
        nom,
        "p" | "div"
            | "li"
            | "tr"
            | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
            | "ul"
            | "ol"
            | "table"
            | "blockquote"
            | "pre"
            | "section"
            | "article"
    )
}

/// Balises dont le contenu ne s'affiche pas.
fn est_cache(nom: &str) -> bool {
    matches!(nom, "head" | "style" | "script" | "title" | "xml" | "template")
}

/// Analyse un fragment HTML collé (une page entière ou un CF_HTML complet : seule la partie
/// entre `<!--StartFragment-->` et `<!--EndFragment-->` compte quand elle est marquée, à défaut
/// celle que désignent les décalages de l'en-tête).
pub fn importer(html: &str) -> Collage {
    let source = match (html.find("<!--StartFragment-->"), html.find("<!--EndFragment-->")) {
        (Some(a), Some(b)) if b > a => &html[a + "<!--StartFragment-->".len()..b],
        _ => {
            let html = fragment_cf_html(html).unwrap_or(html);
            html.find('<').map_or(html, |i| &html[i..])
        }
    };
    let mut collage = Collage::default();
    let mut longueur = 0usize; // en caractères
    let mut pile: Vec<(String, Style)> = Vec::new();
    let mut cache = 0usize;
    let mut debut_cellule = true;
    // Listes (FR-122) : genres des lignes, listes `<ul>` / `<ol>` ouvertes, ligne de liste de
    // Word en cours et sa marque ; `lignes_comptees` = (octets déjà comptés, lignes trouvées).
    let mut genres: Vec<GenreLigne> = Vec::new();
    let mut listes: Vec<GenreLigne> = Vec::new();
    let mut ligne_word: Option<usize> = None;
    let mut marque = String::new();
    let mut lignes_comptees = (0usize, 0usize);
    // Styles de paragraphe des lignes (FR-139) : bloc de code (`<pre>`), chapeau (`lead`).
    let mut styles: Vec<Option<String>> = Vec::new();
    let poser_style = |styles: &mut Vec<Option<String>>, de: usize, a: usize, style: &str| {
        if styles.len() <= a {
            styles.resize(a + 1, None);
        }
        for s in &mut styles[de..=a] {
            *s = Some(style.to_owned());
        }
    };
    let ligne_courante = |texte: &str, compte: &mut (usize, usize)| {
        compte.1 += texte[compte.0..].matches('\n').count();
        compte.0 = texte.len();
        compte.1
    };
    let poser_genre = |genres: &mut Vec<GenreLigne>, ligne: usize, genre: GenreLigne| {
        if genres.len() <= ligne {
            genres.resize(ligne + 1, GenreLigne::Texte);
        }
        genres[ligne] = genre;
    };
    let pousser = |texte: &str, style: Style, collage: &mut Collage, longueur: &mut usize| {
        if texte.is_empty() {
            return;
        }
        let n = texte.chars().count();
        let changements = style.changements();
        if !changements.is_empty() {
            match collage.portions.last_mut() {
                Some(p) if p.fin == *longueur && p.changements == changements => p.fin += n,
                _ => collage.portions.push(PortionCollee {
                    debut: *longueur,
                    fin: *longueur + n,
                    changements,
                }),
            }
        }
        collage.texte.push_str(texte);
        *longueur += n;
    };
    let fin_de_ligne = |collage: &mut Collage, longueur: &mut usize| {
        if !collage.texte.is_empty() && !collage.texte.ends_with('\n') {
            collage.texte.push('\n');
            *longueur += 1;
        }
    };
    let mut curseur = 0;
    loop {
        let suivante = balise_suivante(source, curseur);
        let fin_texte = suivante.as_ref().map_or(source.len(), |b| b.debut);
        let en_pre = pile.last().is_some_and(|(_, s)| s.pre);
        if cache == 0 && en_pre {
            // `<pre>` : blancs et retours à la ligne gardés, sans le retour qui suit `<pre>`.
            let brut = decoder_entites(&source[curseur..fin_texte]).replace("\r\n", "\n");
            let brut = if collage.texte.is_empty() || collage.texte.ends_with('\n') {
                brut.strip_prefix('\n').map_or(brut.clone(), str::to_owned)
            } else {
                brut
            };
            if !brut.is_empty() {
                let style = pile.last().map(|(_, s)| *s).unwrap_or_default();
                let l = ligne_courante(&collage.texte, &mut lignes_comptees);
                collage.reference.push_str(&brut);
                pousser(&brut, style, &mut collage, &mut longueur);
                let l2 = l + brut.matches('\n').count();
                poser_style(&mut styles, l, l2, note36_core::modele::STYLE_CODE);
            }
        } else if cache == 0 {
            let brut = decoder_entites(&source[curseur..fin_texte]);
            let mut texte = String::with_capacity(brut.len());
            for c in brut.chars() {
                let c = if c.is_whitespace() { ' ' } else { c };
                if c == ' '
                    && (texte.ends_with(' ')
                        || (texte.is_empty()
                            && (collage.texte.is_empty()
                                || collage.texte.ends_with('\n')
                                || collage.texte.ends_with(' '))))
                {
                    continue;
                }
                texte.push(c);
            }
            let style = pile.last().map(|(_, s)| *s).unwrap_or_default();
            if style.marque_liste {
                // « - », « · », « 1. » d'une liste de Word : la ligne devient une liste.
                collage.reference.push_str(&brut);
                marque.push_str(&brut);
                if let Some(l) = ligne_word
                    && marque_numerotee(&marque)
                {
                    poser_genre(&mut genres, l, GenreLigne::Numero);
                }
            } else {
                collage.reference.push_str(&texte);
                pousser(&texte, style, &mut collage, &mut longueur);
            }
        }
        let Some(balise) = suivante else {
            break;
        };
        curseur = balise.fin;
        let nom = balise.nom.as_str();
        if nom == "!--" {
            continue;
        }
        if est_cache(nom) {
            if balise.fermante {
                cache = cache.saturating_sub(1);
            } else if !balise.attributs.trim_end().ends_with('/') {
                cache += 1;
            }
            continue;
        }
        if cache > 0 {
            continue;
        }
        if nom == "br" {
            collage.texte.push('\n');
            collage.reference.push('\n');
            longueur += 1;
            continue;
        }
        if matches!(nom, "td" | "th") && !balise.fermante {
            if !debut_cellule {
                pousser("\t", Style::default(), &mut collage, &mut longueur);
            }
            debut_cellule = false;
        }
        if nom == "tr" {
            debut_cellule = true;
        }
        if est_bloc(nom) {
            fin_de_ligne(&mut collage, &mut longueur);
            collage.reference.push('\n');
        }
        match (nom, balise.fermante) {
            ("ul", false) => listes.push(GenreLigne::Puce),
            ("ol", false) => listes.push(GenreLigne::Numero),
            ("ul" | "ol", true) => {
                listes.pop();
            }
            ("li", false) => {
                let l = ligne_courante(&collage.texte, &mut lignes_comptees);
                poser_genre(&mut genres, l, listes.last().copied().unwrap_or(GenreLigne::Puce));
            }
            ("p" | "div", false) if paragraphe_de_liste_word(&balise) => {
                let l = ligne_courante(&collage.texte, &mut lignes_comptees);
                poser_genre(&mut genres, l, GenreLigne::Puce);
                ligne_word = Some(l);
                marque.clear();
            }
            ("p" | "div", true) => ligne_word = None,
            _ => {}
        }
        if !balise.fermante
            && matches!(nom, "p" | "div")
            && attribut(balise.attributs, "class").is_some_and(|c| c.split_whitespace().any(|c| c == "lead"))
        {
            let l = ligne_courante(&collage.texte, &mut lignes_comptees);
            poser_style(&mut styles, l, l, note36_core::modele::STYLE_CHAPEAU);
        }
        if balise.fermante {
            if let Some(i) = pile.iter().rposition(|(n, _)| n == nom) {
                pile.truncate(i);
            }
        } else if !matches!(nom, "img" | "hr" | "meta" | "link" | "input" | "col" | "wbr") {
            let parent = pile.last().map(|(_, s)| *s).unwrap_or_default();
            pile.push((nom.to_owned(), style_de(&balise, parent)));
        }
    }
    // Pas de ligne vide finale ni d'espace en bout de ligne.
    while collage.texte.ends_with('\n') || collage.texte.ends_with(' ') {
        collage.texte.pop();
        longueur -= 1;
    }
    for p in &mut collage.portions {
        p.fin = p.fin.min(longueur);
    }
    collage.portions.retain(|p| p.fin > p.debut);
    let nb_lignes = if collage.texte.is_empty() {
        0
    } else {
        collage.texte.matches('\n').count() + 1
    };
    genres.truncate(nb_lignes);
    if genres.iter().any(|g| *g != GenreLigne::Texte) {
        genres.resize(nb_lignes, GenreLigne::Texte);
        collage.genres = genres;
    }
    styles.truncate(nb_lignes);
    if styles.iter().any(Option::is_some) {
        styles.resize(nb_lignes, None);
        collage.styles = styles;
    }
    collage
}

/// Contenu « HTML Format » du presse-papiers de Windows (CF_HTML complet, en-tête compris), s'il
/// y en a un. Lu en octets bruts (FR-122) : la zone mémoire peut dépasser le NUL final, et un
/// en-tête aux décalages approximatifs ne doit pas faire perdre le HTML (le fragment est ensuite
/// repéré par [`importer`] et [`importer_tableau`]).
#[cfg(all(not(test), windows))]
pub fn lire_presse_papiers() -> Option<String> {
    use clipboard_win::{Clipboard, raw};
    let _ouvert = Clipboard::new_attempts(10).ok()?;
    let format = raw::register_format("HTML Format")?;
    let mut octets = Vec::new();
    raw::get_vec(format.get(), &mut octets).ok()?;
    texte_cf_html(&octets)
}

/// Hors de Windows : par `arboard`.
#[cfg(all(not(test), not(windows)))]
pub fn lire_presse_papiers() -> Option<String> {
    let html = arboard::Clipboard::new().ok()?.get().html().ok()?;
    (!html.trim().is_empty()).then_some(html)
}

/// Texte d'un contenu CF_HTML lu en octets : coupé au premier NUL, UTF-8 (une séquence invalide
/// devient « � » sans tout perdre) ; `None` s'il est vide.
pub fn texte_cf_html(octets: &[u8]) -> Option<String> {
    let fin = octets.iter().position(|&o| o == 0).unwrap_or(octets.len());
    let texte = String::from_utf8_lossy(&octets[..fin]).into_owned();
    (!texte.trim().is_empty()).then_some(texte)
}

/// Enveloppe CF_HTML d'un fragment (format « HTML Format » de Windows) : en-tête `Version`,
/// `StartHTML`, `EndHTML`, `StartFragment`, `EndFragment` (décalages en octets depuis le début,
/// sur 10 chiffres), puis le document avec les commentaires `StartFragment` / `EndFragment`.
pub fn envelopper_cf_html(fragment: &str) -> String {
    const AVANT: &str = "<html>\r\n<body>\r\n<!--StartFragment-->";
    const APRES: &str = "<!--EndFragment-->\r\n</body>\r\n</html>";
    let entete = |a: usize, b: usize, c: usize, d: usize| {
        format!(
            "Version:0.9\r\nStartHTML:{a:010}\r\nEndHTML:{b:010}\r\nStartFragment:{c:010}\r\nEndFragment:{d:010}\r\n"
        )
    };
    let debut_html = entete(0, 0, 0, 0).len();
    let debut_fragment = debut_html + AVANT.len();
    let fin_fragment = debut_fragment + fragment.len();
    let fin_html = fin_fragment + APRES.len();
    let mut s = entete(debut_html, fin_html, debut_fragment, fin_fragment);
    s.push_str(AVANT);
    s.push_str(fragment);
    s.push_str(APRES);
    s
}

/// Octets posés dans le presse-papiers pour le format « HTML Format » : l'enveloppe de
/// [`envelopper_cf_html`] suivie du NUL final que la documentation de CF_HTML demande (FR-093) ;
/// `EndHTML` désigne l'octet qui le précède.
pub fn octets_cf_html(fragment: &str) -> Vec<u8> {
    let mut octets = envelopper_cf_html(fragment).into_bytes();
    octets.push(0);
    octets
}

/// Fragment d'un CF_HTML, lu aux décalages de son en-tête ; `None` si l'en-tête manque ou
/// désigne autre chose que le texte.
pub fn fragment_cf_html(donnees: &str) -> Option<&str> {
    let valeur = |cle: &str| -> Option<usize> {
        donnees
            .lines()
            .take_while(|l| !l.starts_with('<'))
            .find_map(|l| l.strip_prefix(cle))
            .and_then(|v| v.trim().parse().ok())
    };
    let debut = valeur("StartFragment:")?;
    let fin = valeur("EndFragment:")?;
    donnees.get(debut..fin)
}

/// Pose `html` (fragment, enveloppé en CF_HTML par [`envelopper_cf_html`]) et `texte` (texte
/// brut) dans le presse-papiers ; faux en cas d'échec (l'appelant se rabat sur le texte seul).
#[cfg(all(not(test), windows))]
pub fn ecrire_presse_papiers(html: &str, texte: &str) -> bool {
    use clipboard_win::{Clipboard, options::NoClear, raw};
    let Ok(_ouvert) = Clipboard::new_attempts(10) else {
        return false;
    };
    let Some(format) = raw::register_format("HTML Format") else {
        return false;
    };
    raw::empty().is_ok()
        && raw::set_string_with(texte, NoClear).is_ok()
        && raw::set_without_clear(format.get(), &octets_cf_html(html)).is_ok()
}

/// Hors de Windows : par `arboard` (qui pose la même enveloppe).
#[cfg(all(not(test), not(windows)))]
pub fn ecrire_presse_papiers(html: &str, texte: &str) -> bool {
    arboard::Clipboard::new()
        .and_then(|mut c| c.set().html(html, Some(texte)))
        .is_ok()
}

#[cfg(test)]
thread_local! {
    /// Presse-papiers simulé des tests : (HTML, texte brut). Les tests ne touchent jamais au
    /// presse-papiers du poste.
    pub static FAUX_PRESSE_PAPIERS: std::cell::RefCell<Option<(String, String)>> =
        const { std::cell::RefCell::new(None) };
}

#[cfg(test)]
pub fn lire_presse_papiers() -> Option<String> {
    FAUX_PRESSE_PAPIERS.with(|f| f.borrow().as_ref().map(|(h, _)| h.clone()))
}

#[cfg(test)]
pub fn ecrire_presse_papiers(html: &str, texte: &str) -> bool {
    FAUX_PRESSE_PAPIERS.with(|f| *f.borrow_mut() = Some((html.to_owned(), texte.to_owned())));
    true
}

/// Collage mis en forme pour le texte `texte` qu'egui vient de coller : le HTML du
/// presse-papiers s'il redonne ce texte ([`redonne_le_texte`]) et porte au moins une mise en
/// forme ou une liste ; sinon `None` (le texte brut suffit).
pub fn collage_systeme(texte: &str) -> Option<Collage> {
    let collage = importer(&lire_presse_papiers()?);
    (collage.mis_en_forme() && redonne_le_texte(&collage, texte)).then_some(collage)
}

/// Le presse-papiers porte-t-il, pour le texte `texte`, un HTML utilisable **sans tableau** (Word,
/// page web) ? Alors les tabulations du texte brut (puces d'une liste de Word : « -\tFarine »)
/// ne font pas une grille : le HTML est préféré (FR-122). Un HTML avec un `<table>` (Excel, page
/// web, 36Note) laisse le collage en tableau.
pub fn html_sans_tableau(texte: &str) -> bool {
    lire_presse_papiers()
        .is_some_and(|h| importer_tableau(&h).is_none() && redonne_le_texte(&importer(&h), texte))
}

/// Grille d'un `<table>` HTML collé (Excel, LibreOffice, page web, 36Note) : texte de chaque
/// cellule (`<br>` et paragraphes en retours à la ligne, blancs resserrés) et sa couleur ramenée
/// à la teinte la plus proche (style de la cellule ou de son contenu ; noir et gris : aucune).
/// Les lignes sont complétées à la même largeur ([`completer`]) ; `None` sans aucune cellule. Les
/// rangées d'un fragment Excel sans balise `<table>` sont lues aussi.
pub fn importer_tableau(html: &str) -> Option<Vec<Vec<CelluleCollee>>> {
    let source = fragment_cf_html(html).unwrap_or(html);
    let mut lignes: Vec<Vec<CelluleCollee>> = Vec::new();
    let mut cellule: Option<(CelluleCollee, bool)> = None; // (cellule, couleur vue)
    let mut cache = 0usize;
    let mut curseur = 0;
    let fermer = |cellule: &mut Option<(CelluleCollee, bool)>, lignes: &mut Vec<Vec<CelluleCollee>>| {
        if let Some((mut c, _)) = cellule.take() {
            c.texte = c.texte.trim_matches(|x: char| x == ' ' || x == '\n').to_owned();
            match lignes.last_mut() {
                Some(l) => l.push(c),
                None => lignes.push(vec![c]),
            }
        }
    };
    loop {
        let suivante = balise_suivante(source, curseur);
        let fin_texte = suivante.as_ref().map_or(source.len(), |b| b.debut);
        if cache == 0
            && let Some((c, _)) = cellule.as_mut()
        {
            for x in decoder_entites(&source[curseur..fin_texte]).chars() {
                let x = if x.is_whitespace() { ' ' } else { x };
                if x == ' ' && (c.texte.is_empty() || c.texte.ends_with(' ') || c.texte.ends_with('\n')) {
                    continue;
                }
                c.texte.push(x);
            }
        }
        let Some(balise) = suivante else {
            break;
        };
        curseur = balise.fin;
        let nom = balise.nom.as_str();
        if est_cache(nom) {
            if balise.fermante {
                cache = cache.saturating_sub(1);
            } else {
                cache += 1;
            }
            continue;
        }
        if cache > 0 || nom == "!--" {
            continue;
        }
        let colore = |b: &Balise<'_>| {
            attribut(b.attributs, "color").is_some()
                || attribut(b.attributs, "style").is_some_and(|s| s.to_ascii_lowercase().contains("color"))
        };
        match (nom, balise.fermante) {
            ("tr", false) => {
                fermer(&mut cellule, &mut lignes);
                lignes.push(Vec::new());
            }
            ("tr", true) | ("table", _) => fermer(&mut cellule, &mut lignes),
            ("td" | "th", false) => {
                fermer(&mut cellule, &mut lignes);
                let style = style_de(&balise, Style::default());
                cellule = Some((
                    CelluleCollee {
                        texte: String::new(),
                        couleur: style.couleur,
                    },
                    colore(&balise),
                ));
            }
            ("td" | "th", true) => fermer(&mut cellule, &mut lignes),
            ("br", _) => {
                if let Some((c, _)) = cellule.as_mut() {
                    c.texte.push('\n');
                }
            }
            ("p" | "div", true) => {
                if let Some((c, _)) = cellule.as_mut()
                    && !c.texte.is_empty()
                {
                    c.texte.push('\n');
                }
            }
            (_, false) => {
                // Couleur posée à l'intérieur de la cellule (`<font color>`, `<span style>`).
                if let Some((c, vue)) = cellule.as_mut()
                    && !*vue
                    && colore(&balise)
                {
                    c.couleur = style_de(&balise, Style::default()).couleur;
                    *vue = true;
                }
            }
            _ => {}
        }
    }
    fermer(&mut cellule, &mut lignes);
    lignes.retain(|l| !l.is_empty());
    completer(&mut lignes);
    (!lignes.is_empty()).then_some(lignes)
}

/// Couleur CSS d'une teinte de la palette (`#rrggbb`).
pub fn css_teinte(indice: i32) -> String {
    hexa(crate::theme::palette(indice))
}

/// Échappe un texte pour le HTML.
fn echapper(texte: &str) -> String {
    let mut s = String::with_capacity(texte.len());
    for c in texte.chars() {
        match c {
            '&' => s.push_str("&amp;"),
            '<' => s.push_str("&lt;"),
            '>' => s.push_str("&gt;"),
            '"' => s.push_str("&quot;"),
            '\t' => s.push_str("&emsp;"),
            c => s.push(c),
        }
    }
    s
}

fn hexa(c: Color32) -> String {
    format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b())
}

/// Style CSS d'un morceau.
fn css(e: &Effet) -> String {
    let mut s = String::new();
    if e.gras {
        s.push_str("font-weight:bold;");
    }
    if e.italique {
        s.push_str("font-style:italic;");
    }
    match (e.souligne, e.barre) {
        (true, true) => s.push_str("text-decoration:underline line-through;"),
        (true, false) => s.push_str("text-decoration:underline;"),
        (false, true) => s.push_str("text-decoration:line-through;"),
        _ => {}
    }
    if let Some(c) = e.couleur {
        let _ = write!(s, "color:{};", hexa(c.to_opaque()));
    }
    if let Some(f) = e.fond {
        let _ = write!(s, "background-color:{};", hexa(f.to_opaque()));
    }
    if e.majuscules {
        s.push_str("text-transform:uppercase;");
    }
    if let Some(p) = e.taille_pt {
        let _ = write!(s, "font-size:{p}pt;");
    } else if e.cran == super::menu_styles::CRAN_PETIT {
        // « Petit » : `<small>` (voir `exporter`).
    } else if e.cran != 0 {
        let pt = 12.0 * super::vue_page::facteur_cran(e.cran);
        let _ = write!(s, "font-size:{pt:.1}pt;");
    }
    match e.position {
        p if p > 0 => s.push_str("vertical-align:super;font-size:smaller;"),
        p if p < 0 => s.push_str("vertical-align:sub;font-size:smaller;"),
        _ => {}
    }
    s
}

/// HTML d'un tableau.
fn tableau_html(t: &TableData) -> String {
    let mut h = String::from("<table border=\"1\" style=\"border-collapse:collapse\">");
    for (l, rangee) in t.rows.iter().enumerate() {
        h.push_str("<tr>");
        let balise = if l == 0 && t.header_row { "th" } else { "td" };
        for (c, cellule) in rangee.iter().enumerate() {
            // Images de la cellule (FR-141) : marquées, comme à l'export d'Android.
            let images = note36_core::copie_tableau::marqueurs_images(cellule, t.images_a(l, c).len());
            let _ = write!(h, "<{balise}>{}{images}</{balise}>", echapper(cellule));
        }
        h.push_str("</tr>");
    }
    h.push_str("</table>");
    h
}

/// Fragment HTML de la sélection `a`..`b` du document : paragraphes, listes, tableaux pris en
/// entier, mises en forme des portions ; les images ne sont pas copiées en HTML.
pub fn exporter(doc: &Document, a: Position, b: Position, theme: &Theme) -> String {
    let mut h = String::new();
    let mut liste: Option<&str> = None;
    // Bloc de code ouvert (`<pre><code>`, FR-139) : identifiant du bloc.
    let mut pre: Option<String> = None;
    let fermer_pre = |h: &mut String, pre: &mut Option<String>| {
        if pre.take().is_some() {
            h.push_str("</code></pre>");
        }
    };
    let fermer_liste = |h: &mut String, liste: &mut Option<&str>| {
        if let Some(l) = liste.take() {
            let _ = write!(h, "</{l}>");
        }
    };
    for n in a.ligne..=b.ligne {
        let Some(vue) = doc.ligne(n) else {
            continue;
        };
        if vue.genre == GenreLigne::Atomique {
            fermer_pre(&mut h, &mut pre);
            fermer_liste(&mut h, &mut liste);
            let pris = n < b.ligne || (n == b.ligne && n > a.ligne);
            if pris && let Some(t) = &vue.bloc.table {
                h.push_str(&tableau_html(t));
            }
            continue;
        }
        let caracteres: Vec<(usize, char)> = vue.texte.char_indices().collect();
        let octet = |colonne: usize| caracteres.get(colonne).map_or(vue.texte.len(), |(o, _)| *o);
        let debut = if n == a.ligne { octet(a.colonne) } else { 0 };
        let fin = if n == b.ligne {
            octet(b.colonne)
        } else {
            vue.texte.len()
        };
        if n == b.ligne && n > a.ligne && fin == 0 {
            break;
        }
        // Bloc de code : ses lignes à la lettre dans un seul `<pre><code>`.
        if vue.bloc.est_code() {
            fermer_liste(&mut h, &mut liste);
            if pre.as_deref() == Some(vue.bloc.id.as_str()) {
                h.push('\n');
            } else {
                fermer_pre(&mut h, &mut pre);
                h.push_str("<pre><code>");
                pre = Some(vue.bloc.id.clone());
            }
            h.push_str(&echapper_pre(&vue.texte[debut..fin]));
            continue;
        }
        fermer_pre(&mut h, &mut pre);
        let voulue = match vue.genre {
            GenreLigne::Puce => Some("ul"),
            GenreLigne::Numero => Some("ol"),
            _ => None,
        };
        if voulue != liste {
            fermer_liste(&mut h, &mut liste);
            if let Some(l) = voulue {
                let _ = write!(h, "<{l}>");
                liste = Some(l);
            }
        }
        let alignement = match vue.bloc.alignement.as_deref() {
            Some("CENTRE") => " style=\"text-align:center\"",
            Some("DROITE") => " style=\"text-align:right\"",
            Some("JUSTIFIE") => " style=\"text-align:justify\"",
            _ => "",
        };
        let balise = if liste.is_some() { "li" } else { "p" };
        if vue.bloc.est_chapeau() {
            // Chapeau : classe `lead` et son rendu en style (14 pt, couleur secondaire).
            let _ = write!(
                h,
                "<{balise} class=\"lead\" style=\"font-size:{}pt;color:{}\">",
                super::styles_texte::POINTS_CHAPEAU,
                hexa(theme.texte_secondaire.to_opaque())
            );
        } else {
            let _ = write!(h, "<{balise}{alignement}>");
        }
        let liens = liens::trouver(vue.texte);
        for (x, y, e) in morceaux(vue.texte, &vue.portions, &liens, theme) {
            let (x, y) = (x.max(debut), y.min(fin));
            if x >= y {
                continue;
            }
            let texte = echapper(&vue.texte[x..y]);
            let style = css(&e);
            let mut morceau = if style.is_empty() {
                texte
            } else {
                format!("<span style=\"{style}\">{texte}</span>")
            };
            // Menu « Styles » : balises reconnues des autres logiciels.
            if e.cran == super::menu_styles::CRAN_PETIT && e.taille_pt.is_none() {
                morceau = format!("<small>{morceau}</small>");
            }
            if e.code {
                morceau = format!("<code>{morceau}</code>");
            } else if e.mono {
                morceau = format!("<tt>{morceau}</tt>");
            }
            h.push_str(&morceau);
        }
        let _ = write!(h, "</{balise}>");
    }
    fermer_pre(&mut h, &mut pre);
    fermer_liste(&mut h, &mut liste);
    h
}

/// Échappe le texte d'un bloc de code : les tabulations restent des tabulations.
fn echapper_pre(texte: &str) -> String {
    let mut s = String::with_capacity(texte.len());
    for c in texte.chars() {
        match c {
            '&' => s.push_str("&amp;"),
            '<' => s.push_str("&lt;"),
            '>' => s.push_str("&gt;"),
            c => s.push(c),
        }
    }
    s
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::mode::Mode;
    use crate::theme::Prereglage;
    use note36_core::modele::{Block, BlockType, StyleSpan};

    fn portions(c: &Collage) -> Vec<(String, Vec<Changement>)> {
        let caracteres: Vec<char> = c.texte.chars().collect();
        c.portions
            .iter()
            .map(|p| (caracteres[p.debut..p.fin].iter().collect(), p.changements.clone()))
            .collect()
    }

    #[test]
    fn coller_depuis_word() {
        // Fragment CF_HTML typique de Word : styles en ligne, noir « windowtext », entités.
        let html = "Version:0.9\r\nStartHTML:0000000105\r\n<html><head><style>p{margin:0}</style></head>\
            <body><!--StartFragment--><p class=MsoNormal><b>Gras</b> et <i>italique</i>&nbsp;: \
            <span style='color:#C00000'>rouge</span>, <span style=\"color:windowtext\">noir</span>, \
            <u>souligné</u> <s>barré</s></p>\r\n<p class=MsoNormal>Ligne&nbsp;2 &amp; <span \
            style='font-weight:700;text-decoration:underline'>fin</span></p><!--EndFragment--></body></html>";
        let c = importer(html);
        assert_eq!(
            c.texte,
            "Gras et italique : rouge, noir, souligné barré\nLigne 2 & fin"
        );
        let rouge = teinte_proche([0xc0, 0, 0]);
        assert_eq!(
            portions(&c),
            [
                ("Gras".into(), vec![Changement::attribut(Attribut::Gras, true)]),
                (
                    "italique".into(),
                    vec![Changement::attribut(Attribut::Italique, true)]
                ),
                ("rouge".into(), vec![Changement::couleur(rouge.unwrap_or(1))]),
                (
                    "souligné".into(),
                    vec![Changement::attribut(Attribut::Souligne, true)]
                ),
                ("barré".into(), vec![Changement::attribut(Attribut::Barre, true)]),
                (
                    "fin".into(),
                    vec![
                        Changement::attribut(Attribut::Gras, true),
                        Changement::attribut(Attribut::Souligne, true)
                    ]
                ),
            ]
        );
        assert_eq!(rouge, Some(14), "#C00000 → rouge néon, la teinte la plus proche");
    }

    #[test]
    fn coller_depuis_une_page_web() {
        let html = "<div><h2>Titre</h2><ul><li>un <strong>deux</strong></li><li>trois</li></ul>\
            <table><tr><td>a</td><td>b</td></tr></table><script>var x = '<b>';</script>\
            <p>Prix&#160;: 5&#x20AC;<br>suite <font color=\"blue\">bleu</font></p></div>";
        let c = importer(html);
        assert_eq!(c.texte, "Titre\nun deux\ntrois\na\tb\nPrix : 5€\nsuite bleu");
        let p = portions(&c);
        assert_eq!(p[0].0, "Titre", "un titre de page est gras");
        assert_eq!(p[1].0, "deux");
        assert_eq!(p.last().map(|x| x.0.as_str()), Some("bleu"));
        // Balises cassées : pas de panique, le texte reste.
        assert_eq!(importer("<p>a <b>b <i x='>'>c").texte, "a b c");
        assert_eq!(importer("texte seul").texte, "texte seul");
        // Les éléments d'une liste de page sont des lignes à puces (FR-122).
        assert_eq!(
            c.genres,
            [
                GenreLigne::Texte,
                GenreLigne::Puce,
                GenreLigne::Puce,
                GenreLigne::Texte,
                GenreLigne::Texte,
                GenreLigne::Texte
            ]
        );
        let ol = importer("<ol><li>un</li><li>deux<ul><li>sous</li></ul></li></ol><p>fin</p>");
        assert_eq!(ol.texte, "un\ndeux\nsous\nfin");
        assert_eq!(
            ol.genres,
            [
                GenreLigne::Numero,
                GenreLigne::Numero,
                GenreLigne::Puce,
                GenreLigne::Texte
            ]
        );
        // Liste de Word : commentaires conditionnels sautés, la puce (dans `mso-list:Ignore`)
        // n'est plus écrite, la ligne devient une puce.
        let word = "<p class=MsoListParagraph style='mso-list:l0 level1 lfo1'><![if !supportLists]>\
            <span style='mso-list:Ignore'>·<span>&nbsp;&nbsp;</span></span><![endif]>caf&eacute;</p>";
        let c = importer(word);
        assert_eq!(
            (c.texte.as_str(), c.genres.as_slice()),
            ("café", &[GenreLigne::Puce][..])
        );
        assert!(redonne_le_texte(&c, "·\tcafé"));
        assert!(c.mis_en_forme());
        assert_eq!(importer("").texte, "");
        assert!(importer("<p>sans liste</p>").genres.is_empty());
    }

    /// Fixture réduite et anonymisée du presse-papiers de Word (essai du 2026-12-19) : le
    /// document HTML tel quel, sous l'en-tête CF_HTML que Word pose (« Version:1.0 », décalages
    /// sur 10 chiffres ; recalculés ici pour ne pas dépendre des fins de ligne du dépôt).
    pub(crate) fn cf_html_word() -> String {
        let document = include_str!("essais/word-recette.html");
        let debut = document.find("<!--StartFragment-->").unwrap_or(0);
        let fin = document.find("<!--EndFragment-->").unwrap_or(document.len());
        let entete = |a: usize, b: usize, c: usize, d: usize| {
            format!(
                "Version:1.0\r\nStartHTML:{a:010}\r\nEndHTML:{b:010}\r\nStartFragment:{c:010}\r\nEndFragment:{d:010}\r\n"
            )
        };
        let n = entete(0, 0, 0, 0).len();
        let mut cf = entete(n, n + document.len(), n + debut, n + fin);
        cf.push_str(document);
        cf
    }

    /// Texte brut que Word pose avec ce HTML (« UnicodeText ») : la puce, une tabulation.
    pub(crate) const TEXTE_WORD: &str =
        "Recette du gâteau\r\nUn texte avec de l'italique et du gras.\r\n-\tFarine\r\n-\tSucre\r\nFin.\r\n";

    /// FR-122 : le HTML de Word donne le titre gras, l'italique, le gras et une vraie liste.
    #[test]
    fn coller_le_document_word_de_l_essai() {
        let cf = cf_html_word();
        // Lu en octets comme dans le presse-papiers : NUL final et octets au-delà ignorés.
        let mut octets = cf.clone().into_bytes();
        octets.extend_from_slice(&[0, 0xff, 0xfe]);
        let Some(lu) = texte_cf_html(&octets) else {
            panic!("CF_HTML attendu")
        };
        assert_eq!(lu, cf);
        let c = importer(&lu);
        assert_eq!(
            c.texte,
            "Recette du gâteau\nUn texte avec de l'italique et du gras.\nFarine\nSucre\nFin."
        );
        assert_eq!(
            portions(&c),
            [
                (
                    "Recette du gâteau".into(),
                    vec![Changement::attribut(Attribut::Gras, true)]
                ),
                (
                    "italique".into(),
                    vec![Changement::attribut(Attribut::Italique, true)]
                ),
                ("gras".into(), vec![Changement::attribut(Attribut::Gras, true)]),
            ]
        );
        assert_eq!(
            c.genres,
            [
                GenreLigne::Texte,
                GenreLigne::Texte,
                GenreLigne::Puce,
                GenreLigne::Puce,
                GenreLigne::Texte
            ]
        );
        assert!(redonne_le_texte(&c, TEXTE_WORD));
        assert!(!redonne_le_texte(&c, "autre chose"));
        assert_eq!(importer_tableau(&lu), None, "pas de tableau dans ce HTML");
        // Sans les commentaires de fragment, les décalages de l'en-tête suffisent.
        let sans = cf.replace("<!--StartFragment-->", "<!--StartFragmenX-->");
        assert_eq!(importer(&sans).texte, c.texte);
        // Liste numérotée de Word : la marque « 1. » donne une ligne numérotée.
        let numeros = "<p style='mso-list:l1 level1 lfo2'><![if !supportLists]><span \
            style='mso-list:Ignore'>1.<span style='font:7.0pt \"Times New Roman\"'>&nbsp;&nbsp; \
            </span></span><![endif]>Un</p><p style='mso-list:l1 level1 lfo2'><span \
            style='mso-list:Ignore'>iv)</span>Deux</p>";
        assert_eq!(importer(numeros).genres, [GenreLigne::Numero, GenreLigne::Numero]);
        assert!(marque_numerotee("12."));
        assert!(marque_numerotee(" a) "));
        assert!(!marque_numerotee("o"));
        assert!(!marque_numerotee("·"));
        assert!(!marque_numerotee("-"));
        assert_eq!(texte_cf_html(&[0, b'x']), None);
    }

    /// Revue FR-122 : un CF_HTML abîmé (décalages faux, à l'envers, au milieu d'un caractère,
    /// fragment absent, UTF-8 invalide, très gros) ne fait jamais paniquer et ne colle jamais
    /// un texte qui n'est pas celui du presse-papiers.
    #[test]
    fn cf_html_abime_sans_panique() {
        let corps = "<html><body>éé <b>gras</b></body></html>";
        for (a, b) in [(0, 99_999), (40, 10), (13, 14), (usize::MAX, 3)] {
            let cf = format!("Version:1.0\r\nStartFragment:{a}\r\nEndFragment:{b}\r\n{corps}");
            let c = importer(&cf);
            assert!(fragment_cf_html(&cf).is_none_or(|f| cf.contains(f)));
            assert!(!c.texte.contains("StartFragment"), "{a}..{b} : {:?}", c.texte);
        }
        // En-tête sans nombres, sans fragment : le document entier est lu.
        let cf = format!("Version:1.0\r\nStartFragment:x\r\nEndFragment:\r\n{corps}");
        assert_eq!(importer(&cf).texte, "éé gras");
        // UTF-8 invalide : remplacé, le reste est gardé.
        let mut octets = b"<p>caf".to_vec();
        octets.extend_from_slice(&[0xc3, 0x28, 0xff]);
        octets.extend_from_slice(b"</p>");
        let lu = texte_cf_html(&octets).unwrap_or_default();
        assert!(importer(&lu).texte.starts_with("caf"));
        // Très gros fragment (≈ 4 Mo) sans balise fermée : lu sans panique.
        let gros = format!("<p><b>{}", "x".repeat(4_000_000));
        let c = importer(&gros);
        assert_eq!(c.texte.len(), 4_000_000);
        assert!(!redonne_le_texte(&c, "autre"));
    }

    #[test]
    fn couleur_non_ascii_sans_panique() {
        // « #aé€ » fait 6 octets : la découpe par octets paniquait (revue de FR-059).
        assert_eq!(couleur_css("#aé€"), None);
        let collage = importer(r##"<span style="color:#aé€">texte</span><font color="#é12">x</font>"##);
        assert_eq!(collage.texte, "textex");
        assert!(collage.portions.is_empty());
    }

    #[test]
    fn enveloppe_cf_html_aux_decalages_exacts() {
        let fragment = "<table><tr><td>é</td></tr></table>";
        let cf = envelopper_cf_html(fragment);
        let nombre = |cle: &str| -> usize {
            cf.lines()
                .find_map(|l| l.strip_prefix(cle))
                .and_then(|v| v.parse().ok())
                .unwrap_or(usize::MAX)
        };
        assert!(cf.starts_with("Version:0.9\r\nStartHTML:"));
        let (h0, h1, f0, f1) = (
            nombre("StartHTML:"),
            nombre("EndHTML:"),
            nombre("StartFragment:"),
            nombre("EndFragment:"),
        );
        assert_eq!(&cf[f0..f1], fragment, "décalages en octets (é compte pour deux)");
        assert!(cf[h0..].starts_with("<html>"));
        assert_eq!(h1, cf.len());
        assert!(cf[..f0].ends_with("<!--StartFragment-->"));
        assert!(cf[f1..].starts_with("<!--EndFragment-->"));
        for cle in ["StartHTML:", "EndHTML:", "StartFragment:", "EndFragment:"] {
            let ligne = cf.lines().find(|l| l.starts_with(cle)).unwrap_or_default();
            assert_eq!(ligne.len(), cle.len() + 10, "10 chiffres");
        }
        assert_eq!(fragment_cf_html(&cf), Some(fragment));
        assert_eq!(fragment_cf_html("<p>sans en-tête</p>"), None);
        // Octets du presse-papiers : la même enveloppe, terminée par un NUL hors de EndHTML.
        let octets = octets_cf_html(fragment);
        assert_eq!(octets.last(), Some(&0));
        assert_eq!(&octets[..octets.len() - 1], cf.as_bytes());
        assert_eq!(h1, octets.len() - 1, "EndHTML avant le NUL");
        assert_eq!(octets.iter().filter(|&&o| o == 0).count(), 1);
    }

    #[test]
    fn tableau_colle_depuis_un_tableur() {
        // Fragment inventé à la façon d'Excel : rangées sans <table>, styles en ligne, retour
        // à la ligne dans une cellule, cellule vide, noir ignoré.
        let excel = "<html><body><table><!--StartFragment--><col width=64>\
            <tr height=20><td style='color:#FF0000;font-weight:700'>Rouge</td><td>12,5</td></tr>\
            <tr><td style='color:windowtext'>Noir</td><td>deux<br>lignes</td><td></td></tr>\
            <tr><td><font color=\"#0070C0\">bleu</font></td></tr><!--EndFragment--></table></body></html>";
        let Some(grille) = importer_tableau(excel) else {
            panic!("tableau attendu")
        };
        let textes: Vec<Vec<&str>> = grille
            .iter()
            .map(|l| l.iter().map(|c| c.texte.as_str()).collect())
            .collect();
        assert_eq!(
            textes,
            [
                vec!["Rouge", "12,5", ""],
                vec!["Noir", "deux\nlignes", ""],
                vec!["bleu", "", ""]
            ]
        );
        assert_eq!(grille[0][0].couleur, teinte_proche([255, 0, 0]));
        assert!(grille[0][0].couleur.is_some());
        assert_eq!(grille[0][1].couleur, None);
        assert_eq!(grille[1][0].couleur, None, "noir : aucune couleur");
        assert_eq!(grille[2][0].couleur, teinte_proche([0, 0x70, 0xc0]));
        // Copie de 36Note : aller-retour.
        let mut t = TableData::de_taille(1, 2, true);
        t.rows = vec![vec!["a & b".into(), "c".into()]];
        t.definir_portions_cellule(
            0,
            0,
            vec![note36_core::modele::StyleSpan {
                color_index: Some(5),
                ..note36_core::modele::StyleSpan::nouvelle(0, 5)
            }],
        );
        let h = note36_core::copie_tableau::vers_html(&t, css_teinte);
        let Some(relu) = importer_tableau(&envelopper_cf_html(&h)) else {
            panic!("aller-retour")
        };
        assert_eq!(relu[0][0].texte, "a & b");
        assert_eq!(relu[0][0].couleur, Some(5));
        assert_eq!(importer_tableau("<p>pas de tableau</p>"), None);
    }

    /// Même règle que pour un texte tabulé : une seule rangée très large ne fait pas réserver
    /// des millions de cases.
    #[test]
    fn grille_demesuree_non_completee() {
        let html = format!(
            "<table><tr>{}</tr>{}</table>",
            "<td>x</td>".repeat(1_000),
            "<tr><td>y</td></tr>".repeat(1_000)
        );
        let grille = importer_tableau(&html).unwrap_or_default();
        assert_eq!(grille.len(), 1_001);
        assert_eq!(grille.iter().map(Vec::len).sum::<usize>(), 2_000);
    }

    /// Des « & » par centaines de milliers, sans aucune entité. La borne est très large (moins
    /// d'une seconde attendue, des minutes si chaque « & » relisait tout le reste).
    #[test]
    fn suite_de_et_commerciaux_sans_entite() {
        let texte = "&".repeat(1_000_000);
        let chrono = std::time::Instant::now();
        assert_eq!(decoder_entites(&texte), texte);
        assert!(chrono.elapsed().as_secs() < 10, "{:?}", chrono.elapsed());
        assert_eq!(
            decoder_entites("a&amp;b &b; &;&#233;&thetasym;&eacuteeeeee; é&nbsp"),
            "a&b &b; &;é&thetasym;&eacuteeeeee; é&nbsp"
        );
    }

    #[test]
    fn teintes_de_la_palette() {
        assert_eq!(teinte_proche([0, 0, 0]), None);
        assert_eq!(teinte_proche([250, 250, 250]), None);
        assert_eq!(teinte_proche([120, 125, 130]), None);
        for (i, c) in PALETTE.iter().enumerate().skip(1) {
            if let Some(t) = teinte_proche([c.r(), c.g(), c.b()]) {
                assert_eq!(PALETTE[usize::try_from(t).unwrap_or(0)], *c, "teinte {i}");
            }
        }
    }

    #[test]
    fn copier_en_html() {
        let t = Prereglage::Sombre.theme(Mode::Complete);
        let mut gras = StyleSpan::nouvelle(0, 4);
        gras.bold = true;
        let mut rouge = StyleSpan::nouvelle(5, 9);
        rouge.color_index = Some(1);
        rouge.taille_pt = Some(18);
        let mut table = TableData::de_taille(1, 2, true);
        table.rows = vec![vec!["x<y".into(), "z".into()]];
        let doc = Document::depuis_blocs(vec![
            Block {
                text: "Gras mots fin".into(),
                spans: vec![gras, rouge],
                alignement: Some("CENTRE".into()),
                ..Block::default()
            },
            Block {
                genre: BlockType::Bullet,
                text: "un\ndeux".into(),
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
        let h = exporter(&doc, Position::new(0, 0), Position::new(4, 2), &t);
        assert!(
            h.starts_with("<p style=\"text-align:center\"><span style=\"font-weight:bold;\">Gras</span> ")
        );
        assert!(h.contains(&format!(
            "color:{};font-size:18pt;\">mots</span>",
            hexa(PALETTE[1])
        )));
        assert!(h.contains("<ul><li>un</li><li>deux</li></ul>"));
        assert!(h.contains("<th>x&lt;y</th><th>z</th>"));
        assert!(h.ends_with("<p>ap</p>"));
        // Aller-retour : le collage retrouve le texte et le gras.
        let c = importer(&h);
        assert!(c.texte.starts_with("Gras mots fin\nun\ndeux\nx<y\tz\nap"));
        assert_eq!(portions(&c)[0].0, "Gras");
    }
}
