//! Export Markdown, caractère pour caractère comme `Exporter.kt` d'Android (mise en forme
//! [`MiseEnForme::Android`], par défaut).

use std::borrow::Cow;
use std::cmp::Ordering;
use std::collections::HashSet;

use super::enrichi;
use crate::dates::{DateLocale, Fuseau};
use crate::magasin::maintenant_ms;
use crate::modele::{Block, BlockType, Item, StyleSpan, TableData};

/// Mise en forme du texte dans le Markdown produit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MiseEnForme {
    /// Texte brut, exactement comme Android (les portions sont ignorées).
    #[default]
    Android,
    /// `**gras**`, `*italique*`, `~~barré~~` posés d'après les portions (pour l'IA).
    Enrichie,
}

/// `isBlank` de Kotlin : vide ou fait uniquement d'espaces.
fn est_blanc(texte: &str) -> bool {
    texte.chars().all(char::is_whitespace)
}

/// `ifBlank { defaut }` de Kotlin.
fn sinon<'a>(texte: &'a str, defaut: &'a str) -> &'a str {
    if est_blanc(texte) { defaut } else { texte }
}

/// Légende d'une image, ou « Image » : un marqueur vide ne dirait rien au lecteur.
fn legende(bloc: &Block) -> &str {
    sinon(bloc.text.trim(), "Image")
}

fn texte_en<'a>(texte: &'a str, portions: &[StyleSpan], mise_en_forme: MiseEnForme) -> Cow<'a, str> {
    match mise_en_forme {
        // Le code en ligne (D-061) garde ses accents graves : un texte sans code reste celui
        // d'Android, caractère pour caractère.
        MiseEnForme::Android if portions.iter().any(|p| p.code) => {
            Cow::Owned(enrichi::poser(texte, portions, false))
        }
        MiseEnForme::Android => Cow::Borrowed(texte),
        MiseEnForme::Enrichie => Cow::Owned(enrichi::poser(texte, portions, true)),
    }
}

/// Clôture d'un bloc de code : trois accents graves, ou plus si le texte en contient déjà une
/// suite de trois en début de ligne.
fn cloture_de_code(texte: &str) -> String {
    let plus_longue = texte
        .split('\n')
        .map(|l| l.trim_start().chars().take_while(|c| *c == '`').count())
        .max()
        .unwrap_or(0);
    "`".repeat(plus_longue.max(2) + 1)
}

/// `blocksToMarkdown` : blocs d'une note en Markdown (sortie Android).
pub fn blocs_vers_markdown(blocs: &[Block]) -> String {
    blocs_vers_markdown_en(blocs, MiseEnForme::Android)
}

/// [`blocs_vers_markdown`] avec la mise en forme choisie.
pub fn blocs_vers_markdown_en(blocs: &[Block], mise_en_forme: MiseEnForme) -> String {
    let mut md = String::new();
    for bloc in blocs {
        let texte = || texte_en(&bloc.text, &bloc.spans, mise_en_forme);
        match &bloc.genre {
            // Bloc de code (D-061) : préformaté, à la lettre, entre deux clôtures.
            BlockType::Text if bloc.est_code() => {
                let cloture = cloture_de_code(&bloc.text);
                md.push_str(&cloture);
                md.push('\n');
                md.push_str(&bloc.text);
                md.push('\n');
                md.push_str(&cloture);
                md.push_str("\n\n");
            }
            // Un type inconnu (version future) garde au moins son texte. Un chapeau (D-061) est
            // un paragraphe.
            BlockType::Text | BlockType::Inconnu(_) => {
                md.push_str(&texte());
                md.push_str("\n\n");
            }
            // Markdown ne transporte pas les octets d'une image : un marqueur lisible plutôt
            // qu'un lien mort. Seul le `.36note` emporte les images.
            BlockType::Image => {
                md.push_str("*(image : ");
                md.push_str(legende(bloc));
                md.push_str(")*\n\n");
            }
            BlockType::Bullet => {
                for ligne in texte().split('\n') {
                    md.push_str("- ");
                    md.push_str(ligne);
                    md.push('\n');
                }
                md.push('\n');
            }
            // La numérotation repart à 1 à chaque bloc : un bloc = une liste.
            BlockType::Numbered => {
                for (rang, ligne) in texte().split('\n').enumerate() {
                    md.push_str(&format!("{}. {ligne}\n", rang + 1));
                }
                md.push('\n');
            }
            BlockType::Table => {
                if let Some(tableau) = &bloc.table
                    && !tableau.rows.is_empty()
                {
                    ecrire_tableau(&mut md, tableau, mise_en_forme);
                }
            }
        }
    }
    format!("{}\n", md.trim_end())
}

/// Le texte d'une cellule suivi d'un `marqueur` par image de la cellule, séparés par une espace
/// (`avecImages` d'Android) ; sans image, le texte tel quel.
fn avec_images(texte: &str, nombre: usize, marqueur: &str) -> String {
    if nombre == 0 {
        return texte.to_owned();
    }
    let mut morceaux: Vec<&str> = Vec::with_capacity(nombre + 1);
    if !texte.is_empty() {
        morceaux.push(texte);
    }
    morceaux.extend(std::iter::repeat_n(marqueur, nombre));
    morceaux.join(" ")
}

fn ecrire_tableau(md: &mut String, tableau: &TableData, mise_en_forme: MiseEnForme) {
    let colonnes = tableau.nb_colonnes();
    for (l, ligne) in tableau.rows.iter().enumerate() {
        let cellules: Vec<String> = ligne
            .iter()
            .enumerate()
            .map(|(c, cellule)| {
                let portions = tableau.cell_spans.get(&TableData::cle_cellule(l, c));
                let texte = texte_en(cellule, portions.map_or(&[][..], Vec::as_slice), mise_en_forme);
                // Images de la cellule (D-064) : le marqueur d'un bloc image, comme Android 1.27
                // (`avecImages`).
                let echappe = avec_images(
                    &texte.replace('|', "\\|"),
                    tableau.images_a(l, c).len(),
                    "*(image : Image)*",
                );
                if est_blanc(&echappe) {
                    " ".to_owned()
                } else {
                    echappe
                }
            })
            .collect();
        md.push_str("| ");
        md.push_str(&cellules.join(" | "));
        md.push_str(" |\n");
        if l == 0 {
            md.push('|');
            md.push_str(&" --- |".repeat(colonnes));
            md.push('\n');
        }
    }
    md.push('\n');
}

/// `noteToMarkdown` : `# titre`, la date de dernière modification dans `fuseau`, puis les blocs.
/// `blocs` est le contenu en clair (déchiffré pour une note protégée).
pub fn note_vers_markdown(item: &Item, blocs: &[Block], fuseau: Fuseau) -> String {
    note_vers_markdown_en(item, blocs, fuseau, MiseEnForme::Android)
}

/// [`note_vers_markdown`] avec la mise en forme choisie.
pub fn note_vers_markdown_en(
    item: &Item,
    blocs: &[Block],
    fuseau: Fuseau,
    mise_en_forme: MiseEnForme,
) -> String {
    let instant = if item.updated_at > 0 {
        item.updated_at
    } else {
        maintenant_ms()
    };
    let date = DateLocale::depuis_epoch_ms(instant, fuseau).jour_et_heure();
    format!(
        "# {}\n\n_36Note — {date}_\n\n{}",
        sinon(&item.title, "Note sans titre"),
        blocs_vers_markdown_en(blocs, mise_en_forme)
    )
}

/// `folderToMarkdown` : un dossier et tout son contenu. `blocs_de` rend le contenu en clair
/// d'une note, ou `None` si elle est protégée et verrouillée (« _Note protégée (non
/// exportée)_ »).
pub fn dossier_vers_markdown(
    dossier: &Item,
    items: &[Item],
    blocs_de: impl Fn(&Item) -> Option<Vec<Block>>,
) -> String {
    dossier_vers_markdown_en(dossier, items, blocs_de, MiseEnForme::Android)
}

/// [`dossier_vers_markdown`] avec la mise en forme choisie.
pub fn dossier_vers_markdown_en(
    dossier: &Item,
    items: &[Item],
    blocs_de: impl Fn(&Item) -> Option<Vec<Block>>,
    mise_en_forme: MiseEnForme,
) -> String {
    let mut md = format!("# {}\n\n", sinon(&dossier.title, "Dossier"));
    // Un fichier bricolé pourrait contenir un cycle : chaque dossier n'est parcouru qu'une fois.
    let mut parcourus = HashSet::from([dossier.id.as_str()]);
    parcourir(
        &mut md,
        &dossier.id,
        0,
        items,
        &blocs_de,
        mise_en_forme,
        &mut parcourus,
    );
    format!("{}\n", md.trim_end())
}

fn parcourir<'a>(
    md: &mut String,
    parent: &str,
    profondeur: usize,
    items: &'a [Item],
    blocs_de: &impl Fn(&Item) -> Option<Vec<Block>>,
    mise_en_forme: MiseEnForme,
    parcourus: &mut HashSet<&'a str>,
) {
    let mut enfants: Vec<&Item> = items
        .iter()
        .filter(|i| i.parent_id.as_deref() == Some(parent))
        .collect();
    // Dossiers d'abord, puis `title.lowercase()` comparé en unités UTF-16, comme Kotlin.
    enfants.sort_by(|a, b| {
        a.est_dossier()
            .cmp(&b.est_dossier())
            .reverse()
            .then_with(|| comparer_utf16(&a.title, &b.title))
    });
    for enfant in enfants {
        md.push_str(&"#".repeat((profondeur + 2).min(6)));
        md.push(' ');
        if enfant.est_dossier() {
            md.push_str("📁 ");
        }
        md.push_str(sinon(&enfant.title, "Sans titre"));
        md.push_str("\n\n");
        if enfant.est_dossier() {
            if parcourus.insert(&enfant.id) {
                parcourir(
                    md,
                    &enfant.id,
                    profondeur + 1,
                    items,
                    blocs_de,
                    mise_en_forme,
                    parcourus,
                );
            }
        } else {
            match blocs_de(enfant) {
                None => md.push_str("_Note protégée (non exportée)_\n\n"),
                Some(blocs) => {
                    md.push_str(&blocs_vers_markdown_en(&blocs, mise_en_forme));
                    md.push('\n');
                }
            }
        }
    }
}

/// Compare les titres en minuscules, unité UTF-16 par unité UTF-16 (`String.compareTo`).
fn comparer_utf16(a: &str, b: &str) -> Ordering {
    a.to_lowercase()
        .encode_utf16()
        .cmp(b.to_lowercase().encode_utf16())
}
