//! Mises en forme de la vue complète, non proposées en mode rapide (FR-038) : une note qui en
//! porte s'affiche intacte, avec le bandeau « Cette note contient des mises en forme de la vue
//! complète. » et l'accès « Ouvrir dans la vue complète ».
//!
//! Proposé en mode rapide (FR-034) : niveaux de titre (gras + 20 / 16 / 14 pt sur tout le bloc,
//! D-002), listes, gras, italique, barré, liens (détectés dans le texte), tableaux. Tout le reste
//! est « de la vue complète » : couleur, surligneur, souligné, tailles (`sizeStep`, `taillePt`
//! hors titre), exposant / indice, alignement, mises en forme de cellules, images, blocs d'une
//! version plus récente.

use note36_core::lignes::niveau_titre;
use note36_core::modele::{Block, BlockType, StyleSpan};

fn portion_hors_rapide(s: &StyleSpan, titre: bool) -> bool {
    s.color_index.is_some()
        || s.highlight.is_some()
        || s.underline
        || s.size_step != 0
        || s.position != 0
        || (s.taille_pt.is_some() && !titre)
}

/// Le bloc porte-t-il une mise en forme de la vue complète ?
pub fn bloc_hors_rapide(bloc: &Block) -> bool {
    match &bloc.genre {
        BlockType::Image | BlockType::Inconnu(_) => return true,
        // Mises en forme de cellules.
        BlockType::Table
            if bloc
                .table
                .as_ref()
                .is_some_and(|t| t.cell_spans.values().any(|v| !v.is_empty())) =>
        {
            return true;
        }
        _ => {}
    }
    if bloc.alignement.as_deref().is_some_and(|a| !a.is_empty()) {
        return true;
    }
    let titre = niveau_titre(bloc).is_some();
    bloc.spans.iter().any(|s| portion_hors_rapide(s, titre))
}

/// La note porte-t-elle une mise en forme de la vue complète ?
pub fn contient_formes_hors_rapide(blocs: &[Block]) -> bool {
    blocs.iter().any(bloc_hors_rapide)
}

#[cfg(test)]
mod tests {
    use super::*;
    use note36_core::modele::{ImageRef, TableData};

    fn texte(t: &str, spans: Vec<StyleSpan>) -> Block {
        Block {
            text: t.to_owned(),
            spans,
            ..Block::default()
        }
    }

    fn portion(f: impl FnOnce(&mut StyleSpan)) -> StyleSpan {
        let mut s = StyleSpan::nouvelle(0, 3);
        f(&mut s);
        s
    }

    #[test]
    fn ce_que_le_mode_rapide_propose_ne_declenche_rien() {
        let gras_italique_barre = portion(|s| {
            s.bold = true;
            s.italic = true;
            s.strike = true;
        });
        let titre = Block {
            text: "Titre".to_owned(),
            spans: vec![{
                let mut s = StyleSpan::nouvelle(0, 5);
                s.bold = true;
                s.taille_pt = Some(20);
                s
            }],
            ..Block::default()
        };
        let liste = Block {
            genre: BlockType::Bullet,
            text: "a\nb".to_owned(),
            ..Block::default()
        };
        let tableau = Block {
            genre: BlockType::Table,
            table: Some(TableData::de_taille(2, 2, true)),
            ..Block::default()
        };
        let blocs = vec![
            texte("abc www.a.fr", vec![gras_italique_barre]),
            titre,
            liste,
            tableau,
        ];
        assert!(!contient_formes_hors_rapide(&blocs));
    }

    #[test]
    fn ce_qui_releve_de_la_vue_complete() {
        let cas: Vec<Block> = vec![
            texte("abc", vec![portion(|s| s.color_index = Some(2))]),
            texte("abc", vec![portion(|s| s.highlight = Some(4))]),
            texte("abc", vec![portion(|s| s.underline = true)]),
            texte("abc", vec![portion(|s| s.size_step = 1)]),
            texte("abc", vec![portion(|s| s.position = 1)]),
            // Une taille en points hors d'un titre (texte pas entièrement en gras).
            texte("abcdef", vec![portion(|s| s.taille_pt = Some(20))]),
            Block {
                alignement: Some("CENTRE".to_owned()),
                ..texte("abc", vec![])
            },
            Block {
                genre: BlockType::Image,
                image: Some(ImageRef::nouvelle("i1", "clé")),
                ..Block::default()
            },
            Block {
                genre: BlockType::Inconnu("FORMULE".to_owned()),
                ..Block::default()
            },
            {
                let mut t = TableData::de_taille(1, 1, false);
                t.cell_spans
                    .insert("0:0".to_owned(), vec![portion(|s| s.bold = true)]);
                Block {
                    genre: BlockType::Table,
                    table: Some(t),
                    ..Block::default()
                }
            },
        ];
        for (i, bloc) in cas.iter().enumerate() {
            assert!(bloc_hors_rapide(bloc), "cas {i}");
        }
    }
}
