//! Import Markdown et texte (FR-067) : portage exact de `data/exchange/MarkdownImporter.kt` et
//! de la partie texte d'`ImportRouter.routeText`.
//!
//! Les expressions régulières d'Android sont réécrites à la main, avec la même sémantique Java :
//! `\s` = blanc ASCII (espace, tabulation, `\n`, `\x0B`, `\x0C`, `\r`), `\d` = chiffre ASCII, `.`
//! ne franchit pas une fin de ligne (`\u{85}`, `\u{2028}`, `\u{2029}` restent possibles dans une
//! ligne). `trim`, `isBlank` de Kotlin = [`blanc_kotlin`] (`Char.isWhitespace` : U+001C–U+001F
//! compris, U+0085 exclu), et non `str::trim`.

#[cfg(test)]
mod tests;

use super::emphase;
use crate::lignes::TAILLES_TITRE;
use crate::modele::{Block, BlockType, STYLE_CODE, StyleSpan, TableData, longueur_utf16};
use crate::operations::blanc_kotlin;
use crate::styles::{self, Attribut, Changement};

/// Note lue dans un texte (`ParsedNote`) : titre éventuel et blocs.
#[derive(Debug, Clone, PartialEq)]
pub struct NoteLue {
    pub titre: Option<String>,
    pub blocs: Vec<Block>,
}

/// `\s` de Java.
fn blanc_java(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\x0B' | '\x0C' | '\r')
}

/// Fins de ligne que `.` de Java ne franchit pas (hors `\n` et `\r`, déjà découpés).
fn fin_de_ligne_java(c: char) -> bool {
    matches!(c, '\u{85}' | '\u{2028}' | '\u{2029}')
}

/// `^\s*([-*•·])\s+(.*)$` : le texte de l'élément de liste à puces.
fn element_puce(ligne: &str) -> Option<&str> {
    let reste = ligne.trim_start_matches(blanc_java);
    let mut caracteres = reste.chars();
    if !matches!(caracteres.next(), Some('-' | '*' | '•' | '·')) {
        return None;
    }
    element_apres_marque(caracteres.as_str())
}

/// `^\s*\d+[.)]\s+(.*)$` : le texte de l'élément de liste numérotée.
fn element_numerote(ligne: &str) -> Option<&str> {
    let reste = ligne.trim_start_matches(blanc_java);
    let apres_chiffres = reste.trim_start_matches(|c: char| c.is_ascii_digit());
    if apres_chiffres.len() == reste.len() {
        return None;
    }
    let apres_marque = apres_chiffres
        .strip_prefix('.')
        .or_else(|| apres_chiffres.strip_prefix(')'))?;
    element_apres_marque(apres_marque)
}

/// `\s+(.*)$` après la marque : au moins un blanc, puis le reste sur une seule ligne.
fn element_apres_marque(apres: &str) -> Option<&str> {
    let texte = apres.trim_start_matches(blanc_java);
    let a_un_blanc = texte.len() < apres.len();
    (a_un_blanc && !texte.contains(fin_de_ligne_java)).then_some(texte)
}

/// `^\s*\|?[\s:|-]*-[\s:|-]*\|?\s*$` : ligne de séparation d'un tableau (`|---|:--:|`).
fn separateur_de_tableau(ligne: &str) -> bool {
    ligne.contains('-')
        && ligne
            .chars()
            .all(|c| blanc_java(c) || matches!(c, ':' | '|' | '-'))
}

/// `^_36Note\s+—.*_$` : signature ajoutée par l'export Markdown de 36Note.
fn signature(ligne: &str) -> bool {
    let Some(reste) = ligne.strip_prefix("_36Note") else {
        return false;
    };
    let apres_blancs = reste.trim_start_matches(blanc_java);
    if apres_blancs.len() == reste.len() {
        return false;
    }
    let Some(milieu) = apres_blancs.strip_prefix('—') else {
        return false;
    };
    milieu.ends_with('_') && !milieu.contains(fin_de_ligne_java)
}

/// Cellules d'une ligne de tableau : bords et « | » de tête et de queue retirés, découpe sur les
/// « | » non précédés d'une barre oblique inverse, `\|` rendu en `|`.
fn cellules(ligne: &str) -> Vec<String> {
    let ligne = ligne.trim_matches(blanc_kotlin);
    let ligne = ligne.strip_prefix('|').unwrap_or(ligne);
    let ligne = ligne.strip_suffix('|').unwrap_or(ligne);
    let mut cellules = Vec::new();
    let mut debut = 0;
    let mut precedent = None;
    for (position, c) in ligne.char_indices() {
        if c == '|' && precedent != Some('\\') {
            cellules.push(&ligne[debut..position]);
            debut = position + 1;
        }
        precedent = Some(c);
    }
    cellules.push(&ligne[debut..]);
    cellules
        .into_iter()
        .map(|cellule| cellule.trim_matches(blanc_kotlin).replace("\\|", "|"))
        .collect()
}

/// `^#{1,6}\s+(.*)` (sous-titre Markdown) : nombre de dièses et texte, sans les marqueurs.
fn sous_titre(ligne: &str) -> Option<(usize, &str)> {
    let apres = ligne.trim_start_matches('#');
    let dieses = ligne.len() - apres.len();
    let texte = apres.trim_start_matches(blanc_java);
    ((1..=6).contains(&dieses) && texte.len() < apres.len()).then_some((dieses, texte))
}

/// Clôture ouvrante d'un bloc de code (D-061) : trois accents graves ou plus en tête de ligne
/// (un mot de langage peut suivre, « ```rust », il est ignoré) ; rend la suite d'accents graves.
fn cloture_ouvrante(debut: &str) -> Option<String> {
    let n = debut.chars().take_while(|c| *c == '`').count();
    let reste = &debut[n..];
    (n >= 3 && !reste.contains('`')).then(|| "`".repeat(n))
}

/// Lignes Markdown réunies par `\n` en un texte sans marques d'emphase, avec ses portions
/// (FR-122 : l'emphase devient de vraies portions, là où Android la retire ou la laisse).
fn texte_mis_en_forme(lignes: &[String]) -> (String, Vec<StyleSpan>) {
    let mut texte = String::new();
    let mut portions = Vec::new();
    for (i, ligne) in lignes.iter().enumerate() {
        if i > 0 {
            texte.push('\n');
        }
        let decalage = i32::try_from(longueur_utf16(&texte)).unwrap_or(i32::MAX);
        let (morceau, mut siennes) = emphase::lire(ligne);
        for p in &mut siennes {
            p.start = p.start.saturating_add(decalage);
            p.end = p.end.saturating_add(decalage);
        }
        texte.push_str(&morceau);
        portions.extend(siennes);
    }
    (texte, styles::normaliser(portions))
}

/// Bloc d'un titre Markdown de `dieses` dièses (`#`, `##`, `###`…) : un paragraphe à part, tout
/// en gras à la taille du titre T1, T2 ou T3 (D-002, comme `definir_niveau_titre` et le ruban
/// d'Android : `taillePt` 20, 16 ou 14 sur tout le texte) ; au-delà de `###`, T3. L'emphase du
/// texte est lue comme ailleurs.
pub fn bloc_de_titre(dieses: usize, texte: &str) -> Block {
    let (texte, mut portions) = emphase::lire(texte.trim_matches(blanc_kotlin));
    let fin = i32::try_from(longueur_utf16(&texte)).unwrap_or(i32::MAX);
    let points = TAILLES_TITRE[dieses.clamp(1, TAILLES_TITRE.len()) - 1];
    for changement in [
        Changement::attribut(Attribut::Gras, true),
        Changement::taille_pt(points),
    ] {
        portions = styles::appliquer(&portions, 0, fin, &changement);
    }
    Block {
        genre: BlockType::Text,
        text: texte,
        spans: portions,
        ..Block::default()
    }
}

/// Blocs en cours de constitution (les `flush*` de `MarkdownImporter.parse`).
#[derive(Default)]
struct Lecture {
    blocs: Vec<Block>,
    /// Bloc de code ```` ``` ```` ouvert (D-061) : sa clôture et ses lignes, à la lettre.
    code: Option<(String, Vec<String>)>,
    paragraphe: Vec<String>,
    puces: Vec<String>,
    numeros: Vec<String>,
    lignes_de_tableau: Vec<Vec<String>>,
}

impl Lecture {
    /// Bloc des lignes `lignes` (vidées), emphase convertie en portions.
    fn bloc(blocs: &mut Vec<Block>, genre: BlockType, lignes: &mut Vec<String>) {
        if lignes.is_empty() {
            return;
        }
        let (texte, spans) = texte_mis_en_forme(lignes);
        lignes.clear();
        blocs.push(Block {
            genre,
            text: texte,
            spans,
            ..Block::default()
        });
    }

    /// Les lignes d'un paragraphe sont déjà rognées (le `trim` d'Android n'y change rien).
    fn fermer_paragraphe(&mut self) {
        Self::bloc(&mut self.blocs, BlockType::Text, &mut self.paragraphe);
    }

    fn fermer_puces(&mut self) {
        Self::bloc(&mut self.blocs, BlockType::Bullet, &mut self.puces);
    }

    fn fermer_numeros(&mut self) {
        Self::bloc(&mut self.blocs, BlockType::Numbered, &mut self.numeros);
    }

    fn fermer_tableau(&mut self) {
        if self.lignes_de_tableau.is_empty() {
            return;
        }
        let lignes = std::mem::take(&mut self.lignes_de_tableau);
        let largeur = lignes.iter().map(Vec::len).max().unwrap_or(0);
        let lignes: Vec<Vec<String>> = lignes
            .into_iter()
            .map(|mut ligne| {
                ligne.resize(largeur, String::new());
                ligne
            })
            .collect();
        let entete = lignes.len() > 1;
        self.blocs.push(Block {
            genre: BlockType::Table,
            table: Some(TableData {
                rows: lignes,
                header_row: entete,
                ..TableData::default()
            }),
            ..Block::default()
        });
    }

    /// Ferme le bloc de code ouvert (aussi en fin de texte, sans clôture).
    fn fermer_code(&mut self) {
        if let Some((_, lignes)) = self.code.take() {
            self.blocs.push(Block {
                genre: BlockType::Text,
                text: lignes.join("\n"),
                style: Some(STYLE_CODE.to_owned()),
                ..Block::default()
            });
        }
    }

    fn tout_fermer(&mut self) {
        self.fermer_code();
        self.fermer_paragraphe();
        self.fermer_puces();
        self.fermer_numeros();
        self.fermer_tableau();
    }
}

/// Convertit un texte Markdown, ou un texte brut copié d'une autre application, en blocs
/// (`MarkdownImporter.parse`) : titre = premier `# …` en tête ; paragraphes séparés par une
/// ligne vide ; lignes `-`, `*`, `•`, `·` → un bloc à puces ; `1.` ou `1)` → un bloc numéroté ;
/// lignes `| … |` → un tableau (séparateur ignoré, lignes complétées à la plus longue, en-tête
/// dès deux lignes) ; signature « _36Note — date_ » de notre propre export non reprise ;
/// paragraphes vides retirés.
///
/// Au-delà d'Android (FR-122, le résultat reste fait de blocs et de portions standard) : les
/// sous-titres `#` (hors titre de tête), `##`, `###`… deviennent un paragraphe à part tout en
/// gras à la taille T1, T2 ou T3 (D-002), là où Android les réduit à leur texte ; l'emphase
/// (`**`, `__`, `*`, `_`, `***`, `~~`, voir `emphase.rs`) des paragraphes, des éléments de liste
/// et des sous-titres devient des portions gras, italique, barré, là où Android retire `**` et
/// `__` des seuls paragraphes. Le titre de tête perd ses marques d'emphase. Les cellules de
/// tableau restent à la lettre.
///
/// Menu « Styles » (D-061) : `` `code` `` devient une portion de code en ligne ; un bloc
/// ```` ``` ```` (ou plus d'accents graves, un nom de langage pouvant suivre) devient un
/// paragraphe de style `code`, lignes prises à la lettre jusqu'à la clôture (ou la fin du texte).
pub fn importer_markdown(source: &str) -> NoteLue {
    let source = source.replace("\r\n", "\n").replace('\r', "\n");
    let lignes: Vec<&str> = source.split('\n').collect();
    let derniere = lignes.len() - 1;
    let mut lecture = Lecture::default();
    let mut titre: Option<String> = None;

    for (index, brute) in lignes.iter().enumerate() {
        let ligne = brute.trim_end_matches(blanc_kotlin);
        let debut = ligne.trim_start_matches(blanc_kotlin);
        // Bloc de code (D-061) : ses lignes à la lettre jusqu'à la clôture.
        if let Some((cloture, lignes_code)) = lecture.code.as_mut() {
            if debut.starts_with(cloture.as_str())
                && debut
                    .trim_start_matches('`')
                    .trim_matches(blanc_kotlin)
                    .is_empty()
            {
                lecture.fermer_code();
            } else {
                lignes_code.push((*brute).to_owned());
            }
            continue;
        }
        if let Some(cloture) = cloture_ouvrante(debut) {
            lecture.tout_fermer();
            lecture.code = Some((cloture, Vec::new()));
            continue;
        }
        // Ligne vide, ou signature de notre propre export (jamais réimportée).
        if ligne.is_empty() || (lecture.blocs.is_empty() && signature(ligne.trim_matches(blanc_kotlin))) {
            lecture.tout_fermer();
        } else if titre.is_none() && lecture.blocs.is_empty() && debut.starts_with("# ") {
            lecture.tout_fermer();
            let brut = debut["# ".len()..].trim_matches(blanc_kotlin);
            titre = Some(emphase::lire(brut).0);
        } else if debut.starts_with('|') {
            lecture.fermer_paragraphe();
            lecture.fermer_puces();
            lecture.fermer_numeros();
            if !separateur_de_tableau(ligne) {
                lecture.lignes_de_tableau.push(cellules(ligne));
            }
        } else if let Some(element) = element_puce(ligne) {
            lecture.fermer_paragraphe();
            lecture.fermer_numeros();
            lecture.fermer_tableau();
            lecture.puces.push(element.to_owned());
        } else if let Some(element) = element_numerote(ligne) {
            lecture.fermer_paragraphe();
            lecture.fermer_puces();
            lecture.fermer_tableau();
            lecture.numeros.push(element.to_owned());
        } else if let Some((dieses, texte)) = sous_titre(debut) {
            lecture.tout_fermer();
            lecture.blocs.push(bloc_de_titre(dieses, texte));
        } else {
            lecture.fermer_puces();
            lecture.fermer_numeros();
            lecture.fermer_tableau();
            lecture.paragraphe.push(debut.to_owned());
            if index == derniere {
                lecture.fermer_paragraphe();
            }
        }
    }
    lecture.tout_fermer();

    let blocs = lecture
        .blocs
        .into_iter()
        .filter(|bloc| bloc.genre != BlockType::Text || !bloc.text.trim_matches(blanc_kotlin).is_empty())
        .collect();
    NoteLue { titre, blocs }
}

/// Une note tirée d'un fichier texte (`.md`, `.txt`…) ou d'un texte collé (`ImportRouter.routeText`
/// pour le Markdown et le texte brut) : marque d'ordre des octets et bords retirés, rien si le
/// texte est vide ou ne donne aucun bloc ; sans titre `# …`, le titre est le nom du fichier sans
/// son extension. Un `.txt` suit les mêmes règles qu'Android (un texte sans marques Markdown
/// donne des paragraphes). Le routage `.36note`, HTML, CSV et Word revient à l'appelant.
pub fn note_depuis_texte(texte: &str, nom_de_fichier: Option<&str>) -> Option<NoteLue> {
    let texte = texte
        .strip_prefix('\u{feff}')
        .unwrap_or(texte)
        .trim_matches(blanc_kotlin);
    if texte.is_empty() {
        return None;
    }
    let lue = importer_markdown(texte);
    if lue.blocs.is_empty() {
        return None;
    }
    let titre = match lue.titre {
        Some(titre) if !titre.trim_matches(blanc_kotlin).is_empty() => Some(titre),
        _ => titre_du_fichier(nom_de_fichier),
    };
    Some(NoteLue { titre, ..lue })
}

/// `titleFrom` : le nom du fichier sans sa dernière extension, s'il n'est pas vide.
fn titre_du_fichier(nom_de_fichier: Option<&str>) -> Option<String> {
    let nom = nom_de_fichier?;
    let base = nom.rsplit_once('.').map_or(nom, |(base, _)| base);
    (!base.trim_matches(blanc_kotlin).is_empty()).then(|| base.to_owned())
}
