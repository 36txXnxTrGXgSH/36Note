//! Contenu des lignes de texte, lu et réécrit sur place (FR-137, menu clic droit : casse, tri,
//! inversion, doublons). Chaque bloc touché garde son identifiant, son type, son alignement et
//! ses champs inconnus ; seuls son texte et ses portions changent. Les lignes atomiques
//! (tableaux, images, blocs inconnus) ne sont jamais lues ni écrites ici.
//!
//! Une note de milliers de lignes n'est souvent qu'un seul bloc : chaque opération découpe un
//! bloc une seule fois, quel que soit le nombre de lignes visées.

use std::collections::{BTreeMap, BTreeSet};

use super::{Document, Morceau, assembler, est_atomique, morceaux};

impl Document {
    /// Texte et portions de la ligne `n` (portions ramenées au début de la ligne, en unités
    /// UTF-16) ; `None` pour une ligne atomique ou absente.
    pub fn morceau(&self, n: usize) -> Option<Morceau> {
        self.morceaux_des_lignes([n]).pop().map(|(_, m)| m)
    }

    /// Texte et portions des lignes `lignes` (de préférence dans l'ordre), avec leur numéro ;
    /// les lignes atomiques ou absentes sont laissées.
    pub fn morceaux_des_lignes(&self, lignes: impl IntoIterator<Item = usize>) -> Vec<(usize, Morceau)> {
        let mut decoupe: Option<(usize, Vec<Morceau>)> = None;
        let mut lus = Vec::new();
        for n in lignes {
            let Some((i, k)) = self.situer(n) else { continue };
            if est_atomique(&self.blocs[i]) {
                continue;
            }
            let (_, du_bloc) = match decoupe.take() {
                Some(d) if d.0 == i => decoupe.insert(d),
                _ => decoupe.insert((i, morceaux(&self.blocs[i]))),
            };
            if let Some(m) = du_bloc.get(k) {
                lus.push((n, m.clone()));
            }
        }
        lus
    }

    /// Retire des lignes de texte avec leur retour à la ligne ; un bloc dont toutes les lignes
    /// partent disparaît (la note garde au moins un paragraphe vide). Les lignes atomiques ou
    /// absentes ne changent pas. Vrai si quelque chose a été retiré.
    pub fn supprimer_lignes(&mut self, lignes: &[usize]) -> bool {
        let mut par_bloc: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new();
        for &n in lignes {
            if let Some((i, k)) = self.situer(n)
                && !est_atomique(&self.blocs[i])
            {
                par_bloc.entry(i).or_default().insert(k);
            }
        }
        let mut change = false;
        // Du dernier bloc au premier : retirer un bloc ne décale pas ceux qui restent à voir.
        for (i, retirees) in par_bloc.into_iter().rev() {
            if retirees.len() < self.index[i].debuts.len() {
                let mut k = 0;
                let mut gardees = morceaux(&self.blocs[i]);
                gardees.retain(|_| {
                    k += 1;
                    !retirees.contains(&(k - 1))
                });
                self.blocs[i] = assembler(self.blocs[i].clone(), &gardees);
            } else if self.blocs.len() > 1 {
                self.blocs.remove(i);
            } else if self.blocs[i].text.is_empty() {
                continue;
            } else {
                self.blocs[i].text.clear();
                self.blocs[i].spans.clear();
            }
            change = true;
        }
        if change {
            self.reindexer();
        }
        change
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

    #[test]
    fn lire_et_retirer_plusieurs_lignes() {
        let gras = |debut, fin| StyleSpan {
            bold: true,
            ..StyleSpan::nouvelle(debut, fin)
        };
        // Portions en désordre, l'une à cheval sur deux lignes.
        let mut texte = bloc("un\ndeux\ntrois\nquatre", BlockType::Text);
        texte.spans = vec![gras(8, 13), gras(0, 5), gras(15, 16)];
        let image = bloc("", BlockType::Image);
        let liste = bloc("a\nb", BlockType::Bullet);
        let mut d = Document::depuis_blocs(vec![texte, image, liste]);
        let lus: Vec<_> = d
            .morceaux_des_lignes([0, 1, 2, 3, 4, 6, 9])
            .into_iter()
            .map(|(n, m)| {
                let bornes: Vec<_> = m.portions.iter().map(|p| (p.start, p.end)).collect();
                (n, m.texte, bornes)
            })
            .collect();
        assert_eq!(
            lus,
            [
                (0, "un".to_owned(), vec![(0, 2)]),
                (1, "deux".to_owned(), vec![(0, 2)]),
                (2, "trois".to_owned(), vec![(0, 5)]),
                (3, "quatre".to_owned(), vec![(1, 2)]),
                (6, "b".to_owned(), vec![]),
            ]
        );
        // Deux lignes du premier bloc et toute la liste ; ni l'image ni une ligne absente.
        assert!(d.supprimer_lignes(&[1, 2, 4, 5, 6, 9]));
        let textes: Vec<_> = d.blocs().iter().map(|b| b.text.as_str()).collect();
        assert_eq!(textes, ["un\nquatre", ""]);
        assert_eq!(d.blocs()[1].genre, BlockType::Image);
        let bornes: Vec<_> = d.blocs()[0].spans.iter().map(|p| (p.start, p.end)).collect();
        assert_eq!(bornes, [(0, 2), (4, 5)]);
        assert!(!d.supprimer_lignes(&[2, 9]));
        // Toutes les lignes de la note : il reste un paragraphe vide.
        let mut seul = Document::depuis_blocs(vec![bloc("a\nb", BlockType::Text)]);
        assert!(seul.supprimer_lignes(&[0, 1]));
        assert_eq!((seul.nb_lignes(), seul.blocs()[0].text.as_str()), (1, ""));
        assert!(!seul.supprimer_lignes(&[0]));
    }
}
