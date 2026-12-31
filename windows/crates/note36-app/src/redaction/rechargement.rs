//! Document remplacé par une version venue d'ailleurs (téléphone, autre fenêtre, connecteur IA,
//! fusion) pendant que la note est à l'écran.
//!
//! Le curseur, la sélection, la cellule en saisie, les cellules choisies et les gestes sont des
//! numéros de ligne et de rangée : gardés tels quels, ils désigneraient un autre texte dès qu'une
//! ligne est ajoutée au-dessus, et la frappe suivante le changerait. Ils suivent donc leur
//! contenu : les lignes et les rangées communes aux deux versions sont appariées, et ce qui n'est
//! pas retrouvé à coup sûr n'est plus visé.

use egui::text_edit::TextEditState;
use note36_core::fusion::paires_communes;
use note36_core::lignes::{Document, GenreLigne, Position};
use note36_core::modele::TableData;

use super::Redaction;
use super::images_cellules::ImageCellule;
use super::tableau_page::SelectionCellules;

/// Ligne d'un document, pour l'appariement : un tableau ou une image vaut par son bloc.
#[derive(PartialEq)]
enum Repere<'a> {
    Texte(&'a str),
    Bloc(&'a str),
}

fn reperes(doc: &Document) -> Vec<Repere<'_>> {
    (0..doc.nb_lignes())
        .filter_map(|n| match doc.texte(n)? {
            (_, GenreLigne::Atomique) => {
                let (i, _) = doc.bloc_de_ligne(n)?;
                Some(Repere::Bloc(&doc.blocs()[i].id))
            }
            (texte, _) => Some(Repere::Texte(texte)),
        })
        .collect()
}

/// Ce que devient un élément (ligne, rangée) dans la nouvelle version.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Suivi {
    /// Retrouvé tel quel, ou modifié sur place, à ce rang.
    Rang(usize),
    /// Disparu : premier rang après les éléments qui le précédaient.
    Disparu(usize),
}

/// Suit l'élément `n` d'une suite de `avant` éléments dans la nouvelle, de `apres` éléments.
fn suivre(paires: &[(usize, usize)], n: usize, avant: usize, apres: usize) -> Suivi {
    let k = paires.partition_point(|&(a, _)| a < n);
    let (a1, b1) = paires.get(k).copied().unwrap_or((avant, apres));
    if a1 == n && n < avant {
        return Suivi::Rang(b1);
    }
    // Entre deux éléments retrouvés : autant d'éléments des deux côtés, ils ont été modifiés sur
    // place ; sinon rien ne dit lequel est lequel.
    let (a0, b0) = k
        .checked_sub(1)
        .map_or((0, 0), |k| (paires[k].0 + 1, paires[k].1 + 1));
    if a1 - a0 == b1 - b0 && n < avant {
        Suivi::Rang(b0 + n - a0)
    } else {
        Suivi::Disparu(b0)
    }
}

/// Colonne `colonne` de `avant` dans `apres` : comptée depuis la fin si elle suit le changement.
fn suivre_colonne(avant: &str, apres: &str, colonne: usize) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (avant.chars().collect(), apres.chars().collect());
    let tete = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    if colonne <= tete {
        return colonne;
    }
    let queue = a[tete..]
        .iter()
        .rev()
        .zip(b[tete..].iter().rev())
        .take_while(|(x, y)| x == y)
        .count();
    if colonne >= a.len() - queue {
        b.len() - (a.len() - colonne)
    } else {
        tete
    }
}

/// Rangées d'un tableau dans sa nouvelle version ; `None` si ses colonnes ont changé (une
/// cellule n'y a plus de place sûre).
struct Rangees {
    paires: Vec<(usize, usize)>,
    avant: usize,
    apres: usize,
}

impl Rangees {
    fn de(avant: &TableData, apres: &TableData) -> Option<Rangees> {
        (avant.nb_colonnes() == apres.nb_colonnes()).then(|| Rangees {
            paires: paires_communes(&avant.rows, &apres.rows),
            avant: avant.rows.len(),
            apres: apres.rows.len(),
        })
    }

    fn suivre(&self, l: usize) -> Option<usize> {
        match suivre(&self.paires, l, self.avant, self.apres) {
            Suivi::Rang(l) => Some(l),
            Suivi::Disparu(_) => None,
        }
    }
}

/// L'ancien et le nouveau document, et leurs lignes appariées.
struct Passage<'a> {
    avant: &'a Document,
    apres: &'a Document,
    paires: Vec<(usize, usize)>,
}

impl Passage<'_> {
    fn position(&self, p: Position) -> Position {
        let (na, nb) = (self.avant.nb_lignes(), self.apres.nb_lignes());
        let ligne = match suivre(&self.paires, p.ligne, na, nb) {
            Suivi::Rang(n) => n,
            // Au plus près : la ligne qui a pris sa place, sinon la dernière.
            Suivi::Disparu(n) => n.min(nb.saturating_sub(1)),
        };
        let texte = |doc: &Document, n: usize| doc.texte(n).map_or("", |(t, _)| t).to_owned();
        let colonne = suivre_colonne(&texte(self.avant, p.ligne), &texte(self.apres, ligne), p.colonne);
        self.apres.borner(Position::new(ligne, colonne))
    }

    /// Nouvelle ligne du tableau ou de l'image de l'ancienne ligne `n`.
    fn ligne_atomique(&self, n: usize) -> Option<usize> {
        match suivre(&self.paires, n, self.avant.nb_lignes(), self.apres.nb_lignes()) {
            Suivi::Rang(m) if bloc(self.avant, n)?.id == bloc(self.apres, m)?.id => Some(m),
            _ => None,
        }
    }

    /// Nouvelle place (ligne, rangée, colonne) d'une cellule.
    fn cellule(&self, (n, l, c): (usize, usize, usize)) -> Option<(usize, usize, usize)> {
        let m = self.ligne_atomique(n)?;
        let rangees = Rangees::de(table(self.avant, n)?, table(self.apres, m)?)?;
        Some((m, rangees.suivre(l)?, c))
    }

    /// Cellules choisies, si toutes leurs rangées sont encore là, dans le même ordre.
    fn cellules(&self, s: SelectionCellules) -> Option<SelectionCellules> {
        let m = self.ligne_atomique(s.ligne)?;
        let rangees = Rangees::de(table(self.avant, s.ligne)?, table(self.apres, m)?)?;
        let r = s.rectangle();
        let premiere = rangees.suivre(r.l0)?;
        let suite = (r.l0..=r.l1).all(|l| rangees.suivre(l) == Some(premiere + l - r.l0));
        let decaler = |(l, c): (usize, usize)| (premiere + l - r.l0, c);
        suite.then(|| SelectionCellules {
            ligne: m,
            ancre: decaler(s.ancre),
            fin: decaler(s.fin),
        })
    }

    /// Image d'une cellule, retrouvée par son identifiant dans le même tableau.
    fn image_cellule(&self, p: ImageCellule) -> Option<ImageCellule> {
        let id = &table(self.avant, p.ligne)?.images_a(p.l, p.c).get(p.k)?.id;
        let ligne = self.ligne_atomique(p.ligne)?;
        let t = table(self.apres, ligne)?;
        (0..t.nb_lignes())
            .flat_map(|l| (0..t.nb_colonnes()).map(move |c| (l, c)))
            .find_map(|(l, c)| {
                let k = t.images_a(l, c).iter().position(|i| i.id == *id)?;
                Some(ImageCellule { ligne, l, c, k })
            })
    }
}

fn bloc(doc: &Document, n: usize) -> Option<&note36_core::modele::Block> {
    doc.blocs().get(doc.bloc_de_ligne(n)?.0)
}

fn table(doc: &Document, n: usize) -> Option<&TableData> {
    bloc(doc, n)?.table.as_ref()
}

impl Redaction {
    /// Affiche `nouveau` à la place du document ; le curseur et ce qui est visé suivent leur
    /// texte. La sélection n'est gardée que si elle couvre encore exactement le même contenu : la
    /// touche suivante la remplace.
    pub fn remplacer_document(&mut self, nouveau: Document) {
        let choisie = self.bloc_de_l_image_choisie();
        let copie = self.edition.copie();
        let avant = std::mem::replace(&mut self.edition.doc, nouveau);
        let apres = &self.edition.doc;
        let passage = Passage {
            paires: paires_communes(&reperes(&avant), &reperes(apres)),
            avant: &avant,
            apres,
        };

        let curseur = passage.position(self.edition.curseur);
        let ancre = self.edition.ancre.map(|a| passage.position(a));
        let cellule = self
            .cellule
            .as_ref()
            .and_then(|c| passage.cellule((c.ligne, c.l, c.c)));
        let texte_change = self.cellule.as_ref().zip(cellule).is_some_and(|(c, (n, l, k))| {
            let lire = |doc, n, l: usize| table(doc, n)?.rows.get(l)?.get(k).cloned();
            lire(&avant, c.ligne, c.l) != lire(apres, n, l)
        });
        let cellules = self.cellules.and_then(|s| passage.cellules(s));
        let image_cellule = self.image_cellule.and_then(|p| passage.image_cellule(p));
        let geste_cellule = self.geste_cellule.and_then(|mut g| {
            g.image = passage.image_cellule(g.image)?;
            Some(g)
        });
        let apres_tableau = self.apres_tableau.and_then(|n| passage.ligne_atomique(n));
        let tri = self
            .tri
            .and_then(|(n, c, sens)| Some((passage.ligne_atomique(n)?, c, sens)));
        let menu_tableau = self.menu_tableau.and_then(|m| passage.cellule(m));
        let collage_cellule = self.collage_cellule.and_then(|m| passage.cellule(m));
        let menu_image = self.menu_image.and_then(|n| passage.ligne_atomique(n));
        let defilement_x = self
            .defilement_x
            .iter()
            .filter_map(|(&n, &dx)| Some((passage.ligne_atomique(n)?, dx)))
            .collect();
        // Cellules choisies disparues : la frappe revient au texte, sous leur tableau.
        let sous_tableau = (self.cellules.is_some() && cellules.is_none())
            .then(|| self.cellules.and_then(|s| passage.ligne_atomique(s.ligne)))
            .flatten();

        self.edition.generation += 1;
        self.edition.curseur = curseur;
        self.edition.ancre = ancre;
        if ancre.is_some() && self.edition.copie() != copie {
            self.edition.ancre = None;
        }
        if let Some(n) = sous_tableau {
            self.edition.aller(Position::new(n + 1, 0), false);
        }
        self.suivre_images_rechargees(choisie);
        self.recharger_cellule(cellule, texte_change);
        self.cellules = cellules;
        self.image_cellule = image_cellule;
        self.geste_cellule = geste_cellule;
        self.apres_tableau = apres_tableau;
        self.tri = tri;
        self.menu_tableau = menu_tableau;
        self.collage_cellule = collage_cellule;
        self.menu_image = menu_image;
        self.defilement_x = defilement_x;
        self.glisse = None;
        self.menu_image_demande = None;
        self.menu_cellule_demande = None;
        self.x_voulu = None;
    }

    /// Place la saisie en cours sur la cellule `place` (ligne, rangée, colonne), ou la ferme.
    /// Son curseur suit ; son annulation aussi, sauf si son texte a changé ailleurs (Ctrl+Z
    /// effacerait ce changement).
    fn recharger_cellule(&mut self, place: Option<(usize, usize, usize)>, texte_change: bool) {
        let Some(cellule) = self.cellule.as_mut() else {
            return;
        };
        let Some((ligne, l, c)) = place else {
            self.cellule = None;
            return;
        };
        (cellule.ligne, cellule.l, cellule.c) = (ligne, l, c);
        let nouvel_id = self.cellule.as_ref().map(|c| self.id_cellule(c));
        let (Some((ctx, ancien)), Some(nouveau)) = (self.champ_cellule.clone(), nouvel_id) else {
            return;
        };
        let mut etat = egui::TextEdit::load_state(&ctx, ancien);
        if texte_change && let Some(e) = &mut etat {
            let mut neuf = TextEditState::default();
            neuf.cursor.set_char_range(e.cursor.char_range());
            *e = neuf;
        }
        self.oublier_champ_cellule();
        if let Some(etat) = etat {
            etat.store(&ctx, nouveau);
        }
        if ctx.memory(|m| m.has_focus(ancien)) {
            ctx.memory_mut(|m| m.request_focus(nouveau));
        }
        self.champ_cellule = Some((ctx, nouveau));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_element_est_suivi_modifie_sur_place_ou_disparu() {
        let (a, b) = (["a", "b", "c", "d"], ["x", "a", "B", "c", "d", "y"]);
        let paires = paires_communes(&a, &b);
        let ou = |n| suivre(&paires, n, a.len(), b.len());
        assert_eq!(ou(0), Suivi::Rang(1));
        assert_eq!(ou(1), Suivi::Rang(2), "modifié sur place");
        assert_eq!(ou(3), Suivi::Rang(4));
        let b = ["a", "c", "d"];
        let paires = paires_communes(&a, &b);
        assert_eq!(suivre(&paires, 1, 4, 3), Suivi::Disparu(1));
        assert_eq!(suivre(&paires, 3, 4, 3), Suivi::Rang(2));
        assert_eq!(suivre(&[], 0, 1, 0), Suivi::Disparu(0));
    }

    #[test]
    fn la_colonne_suit_le_texte_de_sa_ligne() {
        assert_eq!(suivre_colonne("pain", "du pain", 4), 7);
        assert_eq!(suivre_colonne("pain", "pain bis", 4), 4);
        assert_eq!(suivre_colonne("pain bis", "pain", 6), 4);
        assert_eq!(suivre_colonne("abc", "", 2), 0);
    }
}
