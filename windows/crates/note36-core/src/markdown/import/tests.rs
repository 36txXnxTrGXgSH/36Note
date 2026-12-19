//! Tests de l'import Markdown, portés des cas Markdown d'`ExchangeFormatsTest.kt` (Android),
//! plus les règles de `MarkdownImporter.kt` une à une. Textes inventés.

use super::*;
use crate::dates::Fuseau;
use crate::markdown::{blocs_vers_markdown, note_vers_markdown};
use crate::modele::{Item, ItemType};

fn bloc(genre: BlockType, texte: &str) -> Block {
    Block {
        genre,
        text: texte.into(),
        ..Block::default()
    }
}

fn exemple() -> Vec<Block> {
    vec![
        bloc(BlockType::Text, "Voici un paragraphe avec https://exemple.fr"),
        bloc(BlockType::Bullet, "premier\ndeuxième"),
        bloc(BlockType::Numbered, "un\ndeux\ntrois"),
        Block {
            genre: BlockType::Table,
            table: Some(TableData {
                rows: vec![
                    vec!["Colonne A".into(), "Colonne B".into()],
                    vec!["a|b".into(), "valeur 2".into()],
                ],
                header_row: true,
                ..TableData::default()
            }),
            ..Block::default()
        },
    ]
}

fn genres(lue: &NoteLue) -> Vec<BlockType> {
    lue.blocs.iter().map(|b| b.genre.clone()).collect()
}

/// `aller-retour markdown conserve le contenu`.
#[test]
fn aller_retour_markdown_conserve_le_contenu() {
    let blocs = exemple();
    let note = Item {
        id: "note-1".into(),
        genre: ItemType::Note,
        title: "Ma note".into(),
        blocks: blocs.clone(),
        updated_at: 1_700_000_000_000,
        ..Item::default()
    };
    let markdown = note_vers_markdown(&note, &blocs, Fuseau::EuropeCentrale);
    let lue = importer_markdown(&markdown);

    assert_eq!(lue.titre.as_deref(), Some("Ma note"));
    assert!(
        lue.blocs.iter().all(|b| !b.text.contains("36Note —")),
        "la signature ne revient pas comme contenu"
    );
    assert_eq!(
        genres(&lue),
        [
            BlockType::Text,
            BlockType::Bullet,
            BlockType::Numbered,
            BlockType::Table
        ]
    );
    assert_eq!(lue.blocs[0].text, "Voici un paragraphe avec https://exemple.fr");
    assert_eq!(lue.blocs[1].text, "premier\ndeuxième");
    assert_eq!(lue.blocs[2].text, "un\ndeux\ntrois");
    let tableau = lue.blocs[3].table.as_ref().unwrap();
    assert_eq!(tableau.rows.len(), 2);
    assert_eq!(tableau.rows[0].len(), 2);
    assert_eq!(tableau.rows[0][0], "Colonne A");
    assert_eq!(
        tableau.rows[1][0], "a|b",
        "le « | » d'une cellule ne crée pas de colonne"
    );
    assert_eq!(tableau.rows[1][1], "valeur 2");
    assert!(tableau.header_row);
}

/// `import d un texte google keep colle`.
#[test]
fn texte_google_keep_colle() {
    let colle = "Courses\n\n• pain\n• lait\n\n1. appeler Marc\n2. réserver";
    let lue = importer_markdown(colle);
    assert_eq!(
        genres(&lue),
        [BlockType::Text, BlockType::Bullet, BlockType::Numbered]
    );
    assert_eq!(lue.blocs[1].text, "pain\nlait");
    assert_eq!(lue.blocs[2].text, "appeler Marc\nréserver");
    assert_eq!(lue.titre, None);
}

/// `un texte vide n est pas importe`.
#[test]
fn texte_vide_rien() {
    assert!(importer_markdown("   \n\n  ").blocs.is_empty());
    assert_eq!(note_depuis_texte("\u{feff}  \n ", Some("vide.txt")), None);
}

/// Les listes de l'export repartent de zéro à chaque bloc et se relisent en deux blocs.
#[test]
fn deux_listes_numerotees_se_relisent() {
    let md = blocs_vers_markdown(&[
        bloc(BlockType::Numbered, "a\nb"),
        bloc(BlockType::Numbered, "c\nd"),
    ]);
    let lue = importer_markdown(&md);
    let textes: Vec<&str> = lue.blocs.iter().map(|b| b.text.as_str()).collect();
    assert_eq!(textes, ["a\nb", "c\nd"]);
}

#[test]
fn marques_de_liste() {
    let lue = importer_markdown("- un\n* deux\n  · trois\n\t•\tquatre\n1) cinq\n12. six");
    assert_eq!(genres(&lue), [BlockType::Bullet, BlockType::Numbered]);
    assert_eq!(lue.blocs[0].text, "un\ndeux\ntrois\nquatre");
    assert_eq!(lue.blocs[1].text, "cinq\nsix");

    // Sans blanc après la marque, ou avec une espace insécable : du texte.
    let lue = importer_markdown("-collé\n1.collé\n**gras** ici\n-\u{a0}insécable");
    assert_eq!(genres(&lue), [BlockType::Text]);
    assert_eq!(lue.blocs[0].text, "-collé\n1.collé\ngras ici\n-\u{a0}insécable");
}

#[test]
fn passage_d_une_sorte_de_bloc_a_l_autre_sans_ligne_vide() {
    let lue = importer_markdown("intro\n- a\n- b\n1. c\nfin\n| x | y |");
    assert_eq!(
        genres(&lue),
        [
            BlockType::Text,
            BlockType::Bullet,
            BlockType::Numbered,
            BlockType::Text,
            BlockType::Table
        ]
    );
}

#[test]
fn tableaux() {
    let lue = importer_markdown("| A | B | C |\n|:--|:-:|--:|\n| 1 | 2 |\n|  seul  ");
    let tableau = lue.blocs[0].table.as_ref().unwrap();
    assert_eq!(
        tableau.rows,
        [vec!["A", "B", "C"], vec!["1", "2", ""], vec!["seul", "", ""]]
            .map(|ligne| ligne.into_iter().map(String::from).collect::<Vec<_>>())
    );
    assert!(tableau.header_row);

    // Une seule ligne : pas d'en-tête ; « \| » garde son trait.
    let lue = importer_markdown("|a\\|b|c|");
    let tableau = lue.blocs[0].table.as_ref().unwrap();
    assert_eq!(tableau.rows, [vec!["a|b".to_owned(), "c".to_owned()]]);
    assert!(!tableau.header_row);

    // Un séparateur seul ne donne rien.
    assert!(importer_markdown("|---|---|").blocs.is_empty());
}

#[test]
fn titre_sous_titres_et_emphase() {
    // FR-122 (au-delà d'Android) : un sous-titre est un paragraphe à part en titre T2 / T3, et
    // l'emphase devient des portions.
    let lue = importer_markdown("  # **Titre**  \n## Partie\ntexte __souligné__ et **gras**\n####### sept");
    assert_eq!(lue.titre.as_deref(), Some("Titre"), "titre de tête sans marques");
    assert_eq!(genres(&lue), [BlockType::Text, BlockType::Text]);
    assert_eq!(lue.blocs[0].text, "Partie");
    assert_eq!(crate::lignes::niveau_titre(&lue.blocs[0]), Some(2));
    assert_eq!(lue.blocs[1].text, "texte souligné et gras\n####### sept");
    assert_eq!(crate::lignes::niveau_titre(&lue.blocs[1]), None);
    let gras: Vec<(i32, i32)> = lue.blocs[1]
        .spans
        .iter()
        .filter(|s| s.bold)
        .map(|s| (s.start, s.end))
        .collect();
    assert_eq!(gras, [(6, 14), (18, 22)]);

    // Un « # » après du contenu n'est plus le titre : un titre T1 dans le corps.
    let lue = importer_markdown("avant\n\n# Pas un titre");
    assert_eq!(lue.titre, None);
    assert_eq!(lue.blocs[1].text, "Pas un titre");
    assert_eq!(crate::lignes::niveau_titre(&lue.blocs[1]), Some(1));

    // Un paragraphe en attente est d'abord fermé : le titre reste pris.
    let lue = importer_markdown("avant\n# Titre");
    assert_eq!(lue.titre.as_deref(), Some("Titre"));
    assert_eq!(lue.blocs[0].text, "avant");
}

#[test]
fn signature_seulement_en_tete() {
    let lue = importer_markdown("# T\n\n_36Note — 1 janv. 2026 10:00_\n\ncorps\n\n_36Note — plus loin_");
    let textes: Vec<&str> = lue.blocs.iter().map(|b| b.text.as_str()).collect();
    // Plus loin, c'est un paragraphe ordinaire : « _…_ » y est de l'italique (FR-122).
    assert_eq!(textes, ["corps", "36Note — plus loin"]);
    assert!(lue.blocs[1].spans.iter().all(|s| s.italic));
    assert!(!signature("_36Note— collé_"));
    assert!(!signature("_36Note — sans fin"));
}

#[test]
fn fins_de_ligne_windows_et_mac() {
    let lue = importer_markdown("# T\r\n\r\nun\r\ndeux\rtrois");
    assert_eq!(lue.titre.as_deref(), Some("T"));
    assert_eq!(lue.blocs[0].text, "un\ndeux\ntrois");
}

#[test]
fn note_depuis_un_fichier_texte() {
    let lue = note_depuis_texte(
        "\u{feff}Première ligne\nseconde\n\nautre",
        Some("journal.de.bord.txt"),
    )
    .unwrap();
    assert_eq!(lue.titre.as_deref(), Some("journal.de.bord"));
    assert_eq!(genres(&lue), [BlockType::Text, BlockType::Text]);

    let lue = note_depuis_texte("# Titre\n\ncorps", Some("autre.md")).unwrap();
    assert_eq!(lue.titre.as_deref(), Some("Titre"), "le titre du texte l'emporte");

    let lue = note_depuis_texte("corps", Some(".md")).unwrap();
    assert_eq!(lue.titre, None, "nom sans base : pas de titre");
    assert_eq!(note_depuis_texte("# Titre seul", None), None, "aucun bloc");
}

/// Blancs retirés exactement comme `trim`/`isBlank` de Kotlin (`Char.isWhitespace`) : U+001C à
/// U+001F en sont, U+0085 non (à l'inverse de `str::trim`).
#[test]
fn blancs_comme_kotlin() {
    let lue = importer_markdown("un\u{1F}\n\u{1C}\u{1D}\ndeux");
    let textes: Vec<&str> = lue.blocs.iter().map(|b| b.text.as_str()).collect();
    assert_eq!(
        textes,
        ["un", "deux"],
        "U+001C–U+001F : ligne vide et bords retirés"
    );

    let lue = importer_markdown("\u{85}gardé\u{85}");
    assert_eq!(
        lue.blocs[0].text, "\u{85}gardé\u{85}",
        "U+0085 n'est pas un blanc Kotlin"
    );
    assert!(
        !"\u{85}".trim().contains('\u{85}'),
        "alors que str::trim le retire"
    );

    let lue = note_depuis_texte("\u{2003}# Titre\u{A0}\n\ncorps\u{3000}", None).unwrap();
    assert_eq!(lue.titre.as_deref(), Some("Titre"));
    assert_eq!(lue.blocs[0].text, "corps");
}

/// FR-122 : emphase dans les listes et les paragraphes, sous-titres `##` / `###` en titres T2 /
/// T3 comme le ruban d'Android (gras + `taillePt` 16 / 14 sur tout le paragraphe, D-002), `*`
/// seul en début de ligne toujours une puce.
#[test]
fn emphase_et_sous_titres_en_vraies_portions() {
    let lue = importer_markdown(
        "Un *peu* de **gras**.\n\n## Étapes\n- Préchauffer le four à **200 °C**.\n* Mélanger _doucement_.\n\n### Astuce\n1. __Servir__ tiède",
    );
    assert_eq!(
        genres(&lue),
        [
            BlockType::Text,
            BlockType::Text,
            BlockType::Bullet,
            BlockType::Text,
            BlockType::Numbered
        ]
    );
    let resume = |b: &Block| -> Vec<(i32, i32, bool, bool, Option<i32>)> {
        b.spans
            .iter()
            .map(|s| (s.start, s.end, s.bold, s.italic, s.taille_pt))
            .collect()
    };
    assert_eq!(lue.blocs[0].text, "Un peu de gras.");
    assert_eq!(
        resume(&lue.blocs[0]),
        [(3, 6, false, true, None), (10, 14, true, false, None)]
    );
    assert_eq!(lue.blocs[1].text, "Étapes");
    assert_eq!(resume(&lue.blocs[1]), [(0, 6, true, false, Some(16))]);
    assert_eq!(
        lue.blocs[2].text,
        "Préchauffer le four à 200 °C.\nMélanger doucement."
    );
    assert_eq!(
        resume(&lue.blocs[2]),
        [(22, 28, true, false, None), (39, 48, false, true, None)]
    );
    assert_eq!(lue.blocs[3].text, "Astuce");
    assert_eq!(crate::lignes::niveau_titre(&lue.blocs[3]), Some(3));
    assert_eq!(lue.blocs[4].text, "Servir tiède");
    assert_eq!(resume(&lue.blocs[4]), [(0, 6, true, false, None)]);
}

/// FR-122 : ce que le connecteur IA lit en Markdown enrichi se relit avec les mêmes portions.
#[test]
fn markdown_enrichi_relu_a_l_identique() {
    use crate::markdown::{MiseEnForme, blocs_vers_markdown_en};
    let portion = |start, end, gras, italique| StyleSpan {
        bold: gras,
        italic: italique,
        ..StyleSpan::nouvelle(start, end)
    };
    let blocs = vec![
        Block {
            spans: vec![portion(0, 4, true, false), portion(8, 16, false, true)],
            ..bloc(BlockType::Text, "Gras et italique.")
        },
        Block {
            spans: vec![portion(0, 6, true, true)],
            ..bloc(BlockType::Bullet, "Farine\nSucre")
        },
    ];
    let md = blocs_vers_markdown_en(&blocs, MiseEnForme::Enrichie);
    assert_eq!(md, "**Gras** et *italique*.\n\n- ***Farine***\n- Sucre\n");
    let relue = importer_markdown(&md).blocs;
    assert_eq!(relue.len(), 2);
    for (a, b) in blocs.iter().zip(&relue) {
        assert_eq!((&a.genre, &a.text, &a.spans), (&b.genre, &b.text, &b.spans));
    }
}
