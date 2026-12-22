//! Mises en forme de la vue complète, non proposées en mode rapide (FR-038) : une note qui en
//! porte s'affiche intacte, avec le bandeau « Cette note contient des mises en forme de la vue
//! complète. » et l'accès « Ouvrir dans la vue complète ».
//!
//! Proposé en mode rapide (FR-034) : niveaux de titre (gras + 20 / 16 / 14 pt sur tout le bloc,
//! D-002), listes, gras, italique, barré, liens (détectés dans le texte), tableaux ; depuis
//! FR-143, souligné, exposant / indice, couleur du texte et surligneur (toutes teintes). Tout le
//! reste est « de la vue complète » : tailles (`sizeStep`, `taillePt` hors titre), alignement,
//! mises en forme de cellules, légende d'une image, blocs d'une version plus récente. Une image seule n'en est plus (FR-136 : les notes rapides
//! les collent et les montrent).
//!
//! Le menu « Styles » (FR-139) existe aussi en mode rapide : code en ligne, machine à écrire,
//! majuscules, surligneur jaune, « Petit » (cran -1), chapeau et bloc de code n'y déclenchent
//! rien.

use note36_core::lignes::niveau_titre;
use note36_core::modele::{Block, BlockType, StyleSpan};

use super::menu_styles::CRAN_PETIT;

fn portion_hors_rapide(s: &StyleSpan, titre: bool) -> bool {
    (s.size_step != 0 && s.size_step != CRAN_PETIT) || (s.taille_pt.is_some() && !titre)
}

/// Le bloc porte-t-il une mise en forme de la vue complète ?
pub fn bloc_hors_rapide(bloc: &Block) -> bool {
    match &bloc.genre {
        BlockType::Inconnu(_) => return true,
        // Une image s'affiche en note rapide (FR-136) ; sa légende, non.
        BlockType::Image if !bloc.text.trim().is_empty() => return true,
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
        // FR-143 : souligné, exposant / indice, couleur et surligneur sont proposés ici.
        let barre_complete = vec![
            portion(|s| s.underline = true),
            portion(|s| s.position = 1),
            portion(|s| s.position = -1),
            portion(|s| s.color_index = Some(2)),
            portion(|s| s.highlight = Some(4)),
        ];
        let blocs = vec![
            texte("abc www.a.fr", vec![gras_italique_barre]),
            texte("abc", barre_complete),
            titre,
            liste,
            tableau,
        ];
        assert!(!contient_formes_hors_rapide(&blocs));
    }

    #[test]
    fn ce_qui_releve_de_la_vue_complete() {
        let cas: Vec<Block> = vec![
            texte("abc", vec![portion(|s| s.size_step = 1)]),
            // Une taille en points hors d'un titre (texte pas entièrement en gras).
            texte("abcdef", vec![portion(|s| s.taille_pt = Some(20))]),
            Block {
                alignement: Some("CENTRE".to_owned()),
                ..texte("abc", vec![])
            },
            // Une image avec une légende (la note rapide ne montre pas les légendes).
            Block {
                genre: BlockType::Image,
                text: "Légende".to_owned(),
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

    /// FR-136 : une image collée dans une note rapide ne fait pas proposer la vue complète.
    #[test]
    fn une_image_seule_reste_en_note_rapide() {
        let image = Block {
            genre: BlockType::Image,
            image: Some(ImageRef::nouvelle("i1", "clé")),
            ..Block::default()
        };
        assert!(!bloc_hors_rapide(&image));
        let centree = Block {
            alignement: Some("CENTRE".to_owned()),
            ..image
        };
        assert!(
            bloc_hors_rapide(&centree),
            "l'alignement, lui, relève de la vue complète"
        );
    }
}
