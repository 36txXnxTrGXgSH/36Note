//! Contenu des lignes de texte, lu et réécrit sur place (FR-137, menu clic droit : casse, tri,
//! inversion, doublons). Chaque bloc touché garde son identifiant, son type, son alignement et
//! ses champs inconnus ; seuls son texte et ses portions changent. Les lignes atomiques
//! (tableaux, images, blocs inconnus) ne sont jamais lues ni écrites ici.

use std::collections::BTreeMap;

use super::{Document, Morceau, assembler, est_atomique, morceaux};

impl Document {
    /// Texte et portions de la ligne `n` (portions ramenées au début de la ligne, en unités
    /// UTF-16) ; `None` pour une ligne atomique ou absente.
    pub fn morceau(&self, n: usize) -> Option<Morceau> {
        let (i, k) = self.situer(n)?;
        if est_atomique(&self.blocs[i]) {
            return None;
        }
        morceaux(&self.blocs[i]).into_iter().nth(k)
    }

    /// Remplace le contenu de lignes de texte : `(ligne, nouveau contenu)`. Une ligne atomique
    /// ou absente, ou un contenu qui contient un retour à la ligne, est ignoré (le nombre de
    /// lignes ne change jamais ici). Vrai si un bloc a changé.
    pub fn remplacer_morceaux(&mut self, nouveaux: Vec<(usize, Morceau)>) -> bool {
        let mut par_bloc: BTreeMap<usize, Vec<(usize, Morceau)>> = BTreeMap::new();
        for (n, morceau) in nouveaux {
            if morceau.texte.contains('\n') {
                continue;
            }
            if let Some((i, k)) = self.situer(n)
                && !est_atomique(&self.blocs[i])
            {
                par_bloc.entry(i).or_default().push((k, morceau));
            }
        }
        let mut change = false;
        for (i, lignes) in par_bloc {
            let mut toutes = morceaux(&self.blocs[i]);
            let mut differe = false;
            for (k, morceau) in lignes {
                if let Some(place) = toutes.get_mut(k)
                    && *place != morceau
                {
                    *place = morceau;
                    differe = true;
                }
            }
            if differe {
                self.blocs[i] = assembler(self.blocs[i].clone(), &toutes);
                change = true;
            }
        }
        if change {
            self.reindexer();
        }
        change
    }
}

#[cfg(test)]
mod tests {
    use crate::lignes::{Document, Morceau};
    use crate::modele::{Block, BlockType, StyleSpan};

    fn bloc(texte: &str, genre: BlockType) -> Block {
        Block {
            text: texte.to_owned(),
            genre,
            ..Block::default()
        }
    }

    #[test]
    fn lire_et_reecrire_garde_les_blocs() {
        let mut gras = bloc("pomme\npoire", BlockType::Text);
        gras.spans = vec![StyleSpan {
            bold: true,
            ..StyleSpan::nouvelle(6, 11)
        }];
        let image = Block {
            genre: BlockType::Image,
            ..Block::default()
        };
        let liste = bloc("un\ndeux", BlockType::Bullet);
        let ids: Vec<String> = [&gras, &image, &liste].iter().map(|b| b.id.clone()).collect();
        let mut d = Document::depuis_blocs(vec![gras, image, liste]);
        assert_eq!(d.morceau(0).map(|m| m.texte), Some("pomme".to_owned()));
        let poire = d.morceau(1).unwrap_or_else(|| panic!("ligne 1"));
        assert_eq!(poire.portions.len(), 1);
        assert_eq!((poire.portions[0].start, poire.portions[0].end), (0, 5));
        assert!(d.morceau(2).is_none(), "image : atomique");
        // Échange pomme ↔ poire (portion comprise), « deux » → « DEUX » ; l'image est ignorée.
        let pomme = d.morceau(0).unwrap_or_else(|| panic!("ligne 0"));
        let deux = Morceau {
            texte: "DEUX".to_owned(),
            portions: Vec::new(),
        };
        let image_ignoree = Morceau {
            texte: "x".to_owned(),
            portions: Vec::new(),
        };
        assert!(d.remplacer_morceaux(vec![(0, poire), (1, pomme), (2, image_ignoree), (4, deux)]));
        let blocs = d.blocs();
        assert_eq!(blocs[0].text, "poire\npomme");
        assert_eq!((blocs[0].spans[0].start, blocs[0].spans[0].end), (0, 5));
        assert_eq!(blocs[1].genre, BlockType::Image);
        assert_eq!(blocs[2].text, "un\nDEUX");
        assert_eq!(blocs[2].genre, BlockType::Bullet);
        let apres: Vec<String> = blocs.iter().map(|b| b.id.clone()).collect();
        assert_eq!(apres, ids, "identifiants gardés");
    }

    #[test]
    fn rien_ne_change_sans_difference_ni_retour_a_la_ligne() {
        let mut d = Document::depuis_blocs(vec![bloc("a\nb", BlockType::Text)]);
        let a = d.morceau(0).unwrap_or_else(|| panic!("ligne 0"));
        assert!(!d.remplacer_morceaux(vec![(0, a)]));
        let coupe = Morceau {
            texte: "x\ny".to_owned(),
            portions: Vec::new(),
        };
        assert!(!d.remplacer_morceaux(vec![(1, coupe)]));
        assert_eq!(d.nb_lignes(), 2);
    }
}
