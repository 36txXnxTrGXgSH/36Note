//! Opérations du menu clic droit (FR-137) sur l'état d'édition : casse, lignes (tri, doublons,
//! lignes vides, inversion), case à cocher, ligne de séparation, Markdown et comptes de ce qui
//! est visé.
//!
//! Règle commune : la **sélection**, sinon la **ligne du curseur**. Les lignes atomiques
//! (tableaux, images, blocs inconnus) ne sont jamais touchées ; le titre d'une note rapide
//! (D-001) change de casse mais ne se trie pas avec le corps. Chaque opération est une seule
//! modification : la zone l'enregistre ensuite en **une** étape d'annulation.

use note36_core::lignes::{Morceau, Position};
use note36_core::markdown::{MiseEnForme, blocs_vers_markdown_en};
use note36_core::modele::StyleSpan;

use super::Edition;
use super::textes::{self, Casse, OperationLignes};

/// Case à cocher posée en tête de ligne (« ☐ »), et sa forme cochée (« ☑ ») : une seule unité
/// UTF-16 chacune, la bascule garde donc les portions telles quelles.
pub const CASE: char = '\u{2610}';
pub const CASE_COCHEE: char = '\u{2611}';
/// Trait de la ligne de séparation (« — », tiret cadratin) et sa longueur. Pas le filet « ─ »
/// (U+2500) : il manque à Ubuntu-Light, la police des pages de la vue complète (D-052, revue de
/// FR-137) ; le tiret cadratin existe dans toutes les polices embarquées.
const TRAIT: char = '\u{2014}';
const LONGUEUR_SEPARATEUR: usize = 30;

/// Ce que la case des lignes visées deviendra (libellé du menu « Insérer »).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EtatCase {
    /// Aucune case : « Case à cocher » en ajoute une.
    Absente,
    /// Case vide : « Cocher la case ».
    Vide,
    /// Case cochée : « Décocher la case ».
    Cochee,
}

impl Edition {
    /// Plage visée par le menu : la sélection, sinon la ligne du curseur entière.
    pub fn plage_visee(&self) -> (Position, Position) {
        self.selection().unwrap_or_else(|| {
            let l = self.curseur.ligne;
            (Position::new(l, 0), Position::new(l, self.longueur(l)))
        })
    }

    /// Texte visé (sélection, sinon ligne du curseur), tableaux en TSV.
    pub fn texte_vise(&self) -> String {
        match self.selection() {
            Some(_) => self.texte_selection(),
            None => self
                .doc
                .texte(self.curseur.ligne)
                .map_or_else(String::new, |(t, _)| t.to_owned()),
        }
    }

    /// Texte de « Rechercher « … » dans toutes les notes » : la sélection si elle tient sur une
    /// ligne, sinon le mot sous le curseur ; espaces autour retirés, `None` s'il ne reste rien.
    pub fn recherche_visee(&self) -> Option<String> {
        let texte = match self.selection() {
            Some((a, b)) if a.ligne == b.ligne => self.texte_selection(),
            Some(_) => return None,
            None => {
                let (a, b) = self.mot_au_curseur()?;
                let car: Vec<char> = self.doc.texte(a.ligne)?.0.chars().collect();
                car.get(a.colonne..b.colonne)?.iter().collect()
            }
        };
        let texte = texte.trim();
        (!texte.is_empty()).then(|| texte.to_owned())
    }

    /// Mots et caractères (sauts de ligne exclus) de la sélection, sinon de toute la note.
    pub fn comptes_vises(&self) -> (usize, usize) {
        let (a, b) = self.selection().unwrap_or_else(|| {
            let fin = self.nb_lignes() - 1;
            (Position::default(), Position::new(fin, self.longueur(fin)))
        });
        let caracteres = crate::barre_etat::nb_selection(&self.doc, a, b);
        let mut mots = 0;
        for n in a.ligne..=b.ligne {
            let Some((texte, _)) = self.doc.texte(n) else {
                continue;
            };
            let car: Vec<char> = texte.chars().collect();
            let debut = if n == a.ligne { a.colonne.min(car.len()) } else { 0 };
            let fin = if n == b.ligne {
                b.colonne.min(car.len())
            } else {
                car.len()
            };
            let morceau: String = car[debut..fin.max(debut)].iter().collect();
            mots += crate::vue_complete::etat::compter_mots(&morceau);
        }
        (mots, caracteres)
    }

    /// Change la casse de la plage visée ; mise en forme et sélection gardées. Vrai si le texte
    /// a changé.
    pub fn changer_casse(&mut self, casse: Casse) -> bool {
        let (a, b) = self.plage_visee();
        let mut nouveaux = Vec::new();
        for n in a.ligne..=b.ligne {
            let Some(m) = self.doc.morceau(n) else {
                continue;
            };
            let car: Vec<char> = m.texte.chars().collect();
            let debut = if n == a.ligne { a.colonne.min(car.len()) } else { 0 };
            let fin = if n == b.ligne {
                b.colonne.min(car.len())
            } else {
                car.len()
            };
            if debut >= fin {
                continue;
            }
            let avant: String = car[..debut].iter().collect();
            let milieu: String = car[debut..fin].iter().collect();
            let apres: String = car[fin..].iter().collect();
            let texte = format!("{avant}{}{apres}", textes::changer_casse(&milieu, &avant, casse));
            nouveaux.push((
                n,
                Morceau {
                    texte,
                    portions: m.portions,
                },
            ));
        }
        let change = self.doc.remplacer_morceaux(nouveaux);
        if change {
            self.modifie_en_gardant_la_selection();
        }
        change
    }

    /// Lignes de texte visées par le menu « Lignes » : celles de la sélection (une sélection qui
    /// finit en colonne 0 n'y prend pas cette ligne), sans le titre d'une note rapide ni les
    /// lignes atomiques ; `None` s'il y en a moins de deux (entrées grisées).
    pub fn lignes_operables(&self) -> Option<Vec<usize>> {
        let (a, b) = self.selection()?;
        let derniere = if b.colonne == 0 && b.ligne > a.ligne {
            b.ligne - 1
        } else {
            b.ligne
        };
        let premiere = a.ligne.max(self.debut_du_corps().ligne);
        let lignes: Vec<usize> = (premiere..=derniere).filter(|&n| !self.est_atomique(n)).collect();
        (lignes.len() >= 2).then_some(lignes)
    }

    /// Trie, inverse ou filtre les lignes visées. Le contenu (texte et mise en forme) change de
    /// place, chaque ligne garde le type de son bloc (comme Alt+Haut / Alt+Bas) ; les lignes
    /// retirées sont les dernières places. Les lignes restantes sont ensuite sélectionnées.
    /// Vrai si le texte a changé.
    pub fn operer_lignes(&mut self, operation: OperationLignes) -> bool {
        let Some(lignes) = self.lignes_operables() else {
            return false;
        };
        let contenus: Vec<Morceau> = lignes.iter().filter_map(|&n| self.doc.morceau(n)).collect();
        if contenus.len() != lignes.len() {
            return false;
        }
        let textes: Vec<&str> = contenus.iter().map(|m| m.texte.as_str()).collect();
        let ordre = textes::ordre_des_lignes(&textes, operation);
        let nouveaux = lignes
            .iter()
            .zip(&ordre)
            .map(|(&n, &i)| (n, contenus[i].clone()))
            .collect();
        let mut change = self.doc.remplacer_morceaux(nouveaux);
        // De la fin vers le début : les numéros des lignes d'avant restent justes.
        for &n in lignes[ordre.len()..].iter().rev() {
            change |= self.doc.supprimer_ligne(n);
        }
        if !change {
            return false;
        }
        self.modifie();
        let debut = Position::new(lignes[0], 0);
        match ordre.len().checked_sub(1).map(|i| lignes[i]) {
            Some(fin) => self.selectionner(debut, Position::new(fin, self.longueur(fin))),
            None => self.curseur = self.hors_atomique(self.borner(debut), true),
        }
        true
    }

    /// Lignes de texte visées par la case à cocher (sélection, sinon ligne du curseur ; jamais
    /// le titre d'une note rapide).
    fn lignes_de_la_case(&self) -> Vec<usize> {
        self.lignes_visees().map_or_else(Vec::new, |(p, d)| {
            (p..=d).filter(|&n| !self.est_atomique(n)).collect()
        })
    }

    /// Case de la première ligne visée.
    pub fn etat_case(&self) -> Option<EtatCase> {
        let n = *self.lignes_de_la_case().first()?;
        let texte = self.doc.texte(n).map_or("", |(t, _)| t);
        Some(match texte.chars().next() {
            Some(CASE) => EtatCase::Vide,
            Some(CASE_COCHEE) => EtatCase::Cochee,
            _ => EtatCase::Absente,
        })
    }

    /// « Case à cocher » : ajoute « ☐ » en tête des lignes visées qui n'en ont pas, sinon coche
    /// (☐ → ☑) ou décoche (☑ → ☐) leur case, d'après la première. Vrai si le texte a changé.
    pub fn basculer_case(&mut self) -> bool {
        let Some(etat) = self.etat_case() else {
            return false;
        };
        let lignes = self.lignes_de_la_case();
        let prefixe = format!("{CASE} ");
        let decalage = i32::try_from(prefixe.encode_utf16().count()).unwrap_or(0);
        let mut ajoutees = Vec::new();
        let mut nouveaux = Vec::new();
        for n in lignes {
            let Some(m) = self.doc.morceau(n) else {
                continue;
            };
            let premier = m.texte.chars().next();
            let texte = match (etat, premier) {
                (EtatCase::Vide, Some(CASE)) => m.texte.replacen(CASE, &CASE_COCHEE.to_string(), 1),
                (EtatCase::Cochee, Some(CASE_COCHEE)) => m.texte.replacen(CASE_COCHEE, &CASE.to_string(), 1),
                (EtatCase::Absente, Some(CASE | CASE_COCHEE)) => continue,
                (EtatCase::Absente, _) => {
                    ajoutees.push(n);
                    let portions = m
                        .portions
                        .iter()
                        .map(|p| StyleSpan {
                            start: p.start + decalage,
                            end: p.end + decalage,
                            ..p.clone()
                        })
                        .collect();
                    nouveaux.push((
                        n,
                        Morceau {
                            texte: format!("{prefixe}{}", m.texte),
                            portions,
                        },
                    ));
                    continue;
                }
                _ => continue,
            };
            nouveaux.push((
                n,
                Morceau {
                    texte,
                    portions: m.portions,
                },
            ));
        }
        if !self.doc.remplacer_morceaux(nouveaux) {
            return false;
        }
        // Le curseur et l'ancre suivent le texte décalé par la case ajoutée.
        let largeur = prefixe.chars().count();
        let suivre = |p: Position| {
            if ajoutees.contains(&p.ligne) {
                Position::new(p.ligne, p.colonne + largeur)
            } else {
                p
            }
        };
        let (curseur, ancre) = (suivre(self.curseur), self.ancre.map(suivre));
        self.modifie();
        self.curseur = curseur;
        self.ancre = ancre;
        true
    }

    /// « Ligne de séparation » : une ligne de traits sous la ligne du curseur (à sa place si elle
    /// est vide, sauf le titre d'une note rapide, D-001), puis une ligne vide où le curseur se
    /// pose.
    pub fn inserer_separateur(&mut self) {
        let traits: String = std::iter::repeat_n(TRAIT, LONGUEUR_SEPARATEUR).collect();
        if let Some((_, b)) = self.selection() {
            self.curseur = b;
        }
        self.ancre = None;
        let l = self.curseur.ligne;
        let titre = l < self.debut_du_corps().ligne;
        if !self.est_atomique(l) && !titre && self.longueur(l) == 0 {
            self.inserer(&format!("{traits}\n"));
        } else {
            self.curseur = Position::new(l, self.longueur(l));
            self.inserer(&format!("\n{traits}\n"));
        }
    }

    /// « Copier comme Markdown » : la plage visée en Markdown (gras, italique, barré, titres,
    /// listes, tableaux pris en entier), sans les lignes atomiques hors de la plage.
    pub fn markdown_vise(&self) -> String {
        let (a, b) = self.plage_visee();
        // Une ligne atomique est prise comme dans la copie HTML (`html::exporter`).
        let prises: Vec<bool> = (0..self.nb_lignes())
            .filter(|&n| self.est_atomique(n))
            .map(|n| a.ligne <= n && (n < b.ligne || (n == b.ligne && n > a.ligne)))
            .collect();
        let mut d = self.doc.clone();
        let fin = d.borner(Position::new(usize::MAX, 0));
        // La fin rejoint le bloc de `b` (qui garde son type) ; le début se coupe dans le bloc de
        // `a`, les blocs d'avant sont laissés : une liste coupée reste une liste.
        d.supprimer(b, fin);
        let Some((ia, k)) = d.bloc_de_ligne(a.ligne) else {
            return String::new();
        };
        d.supprimer(Position::new(a.ligne - k, 0), a);
        let atomique = |bloc: &note36_core::modele::Block| {
            note36_core::lignes::genre_du_bloc(bloc) == note36_core::lignes::GenreLigne::Atomique
        };
        let blocs = d.en_blocs();
        // `supprimer` ne retire jamais une ligne atomique : elles restent toutes, dans l'ordre.
        let mut rang = blocs[..ia].iter().filter(|b| atomique(b)).count();
        let blocs: Vec<_> = blocs
            .into_iter()
            .skip(ia)
            .filter(|bloc| {
                if !atomique(bloc) {
                    return !bloc.text.is_empty();
                }
                rang += 1;
                prises.get(rang - 1).copied().unwrap_or(false)
            })
            .collect();
        blocs_vers_markdown_en(&blocs, MiseEnForme::Enrichie)
            .trim_end()
            .to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use note36_core::lignes::Document;
    use note36_core::modele::{Block, BlockType};

    fn edition(textes: &[(&str, BlockType)]) -> Edition {
        Edition::new(Document::depuis_blocs(
            textes
                .iter()
                .map(|(t, g)| Block {
                    text: (*t).to_owned(),
                    genre: g.clone(),
                    ..Block::default()
                })
                .collect(),
        ))
    }

    fn lignes(e: &Edition) -> Vec<String> {
        (0..e.nb_lignes())
            .map(|n| e.doc.texte(n).map_or(String::new(), |(t, _)| t.to_owned()))
            .collect()
    }

    #[test]
    fn casse_sans_selection_sur_la_ligne_du_curseur() {
        let mut e = edition(&[("Titre\njean dupont\nautre", BlockType::Text)]);
        e.titre_simple = true;
        e.curseur = Position::new(1, 3);
        assert!(e.changer_casse(Casse::Mots));
        assert_eq!(lignes(&e), ["Titre", "Jean Dupont", "autre"]);
        assert_eq!(e.curseur, Position::new(1, 3));
        // Le titre change de casse aussi (texte simple).
        e.curseur = Position::new(0, 0);
        assert!(e.changer_casse(Casse::Majuscules));
        assert_eq!(lignes(&e)[0], "TITRE");
    }

    #[test]
    fn casse_de_la_selection_garde_la_mise_en_forme() {
        let mut e = edition(&[("un gras ici", BlockType::Text)]);
        let mut bloc = e.doc.vers_blocs();
        bloc[0].spans = vec![StyleSpan {
            bold: true,
            ..StyleSpan::nouvelle(3, 7)
        }];
        e = Edition::new(Document::depuis_blocs(bloc));
        e.ancre = Some(Position::new(0, 0));
        e.curseur = Position::new(0, 7);
        assert!(e.changer_casse(Casse::Majuscules));
        assert_eq!(lignes(&e), ["UN GRAS ici"]);
        let s = &e.doc.blocs()[0].spans[0];
        assert_eq!((s.start, s.end, s.bold), (3, 7, true));
        assert_eq!(e.selection(), Some((Position::new(0, 0), Position::new(0, 7))));
    }

    #[test]
    fn trier_et_filtrer_les_lignes_de_la_selection() {
        let mut e = edition(&[
            ("Courses\npoire\npomme\n\nabricot\npoire", BlockType::Text),
            ("dernière", BlockType::Text),
        ]);
        e.titre_simple = true;
        // Tout sélectionné : le titre et la dernière ligne (colonne 0) ne sont pas triés.
        e.ancre = Some(Position::new(0, 0));
        e.curseur = Position::new(6, 0);
        assert_eq!(e.lignes_operables(), Some(vec![1, 2, 3, 4, 5]));
        assert!(e.operer_lignes(OperationLignes::TrierCroissant));
        assert_eq!(
            lignes(&e),
            ["Courses", "", "abricot", "poire", "poire", "pomme", "dernière"]
        );
        assert_eq!(e.selection(), Some((Position::new(1, 0), Position::new(5, 5))));
        assert!(e.operer_lignes(OperationLignes::SupprimerDoublons));
        assert_eq!(
            lignes(&e),
            ["Courses", "", "abricot", "poire", "pomme", "dernière"]
        );
        assert!(e.operer_lignes(OperationLignes::SupprimerVides));
        assert_eq!(lignes(&e), ["Courses", "abricot", "poire", "pomme", "dernière"]);
        assert_eq!(e.selection(), Some((Position::new(1, 0), Position::new(3, 5))));
        assert!(e.operer_lignes(OperationLignes::Inverser));
        assert_eq!(lignes(&e), ["Courses", "pomme", "poire", "abricot", "dernière"]);
        assert!(e.operer_lignes(OperationLignes::TrierCroissant));
        assert_eq!(lignes(&e), ["Courses", "abricot", "poire", "pomme", "dernière"]);
        assert!(e.operer_lignes(OperationLignes::TrierDecroissant));
        assert_eq!(lignes(&e), ["Courses", "pomme", "poire", "abricot", "dernière"]);
        // Déjà dans l'ordre : rien ne change (aucune étape d'annulation vide).
        assert!(!e.operer_lignes(OperationLignes::TrierDecroissant));
        // Sans sélection (ou une seule ligne) : rien à trier.
        e.ancre = None;
        assert!(e.lignes_operables().is_none());
        assert!(!e.operer_lignes(OperationLignes::TrierCroissant));
    }

    #[test]
    fn les_images_restent_a_leur_place() {
        let image = Block {
            genre: BlockType::Image,
            ..Block::default()
        };
        let mut e = Edition::new(Document::depuis_blocs(vec![
            Block {
                text: "b\na".to_owned(),
                ..Block::default()
            },
            image,
            Block {
                text: "d\nc".to_owned(),
                genre: BlockType::Bullet,
                ..Block::default()
            },
        ]));
        e.ancre = Some(Position::new(0, 0));
        e.curseur = Position::new(4, 1);
        assert_eq!(e.lignes_operables(), Some(vec![0, 1, 3, 4]));
        assert!(e.operer_lignes(OperationLignes::TrierCroissant));
        assert_eq!(lignes(&e), ["a", "b", "", "c", "d"]);
        assert!(e.est_atomique(2));
        assert_eq!(
            e.doc.blocs()[2].genre,
            BlockType::Bullet,
            "les puces restent des puces"
        );
        assert!(e.operer_lignes(OperationLignes::Inverser));
        assert_eq!(lignes(&e), ["d", "c", "", "b", "a"]);
        assert!(e.est_atomique(2));
    }

    #[test]
    fn case_a_cocher() {
        let mut e = edition(&[("Titre\nlait\nœufs", BlockType::Text)]);
        e.titre_simple = true;
        e.curseur = Position::new(0, 2);
        assert_eq!(e.etat_case(), None, "pas de case sur le titre");
        e.ancre = Some(Position::new(1, 1));
        e.curseur = Position::new(2, 2);
        assert_eq!(e.etat_case(), Some(EtatCase::Absente));
        assert!(e.basculer_case());
        assert_eq!(lignes(&e), ["Titre", "☐ lait", "☐ œufs"]);
        assert_eq!(e.selection(), Some((Position::new(1, 3), Position::new(2, 4))));
        assert_eq!(e.etat_case(), Some(EtatCase::Vide));
        assert!(e.basculer_case());
        assert_eq!(lignes(&e), ["Titre", "☑ lait", "☑ œufs"]);
        assert!(e.basculer_case());
        assert_eq!(lignes(&e), ["Titre", "☐ lait", "☐ œufs"]);
    }

    #[test]
    fn separateur() {
        let mut e = edition(&[("Titre\nidée", BlockType::Text)]);
        e.curseur = Position::new(1, 2);
        e.inserer_separateur();
        let traits: String = std::iter::repeat_n(TRAIT, 30).collect();
        assert_eq!(
            lignes(&e),
            [
                "Titre".to_owned(),
                "idée".to_owned(),
                traits.clone(),
                String::new()
            ]
        );
        assert_eq!(e.curseur, Position::new(3, 0));
        // Sur la ligne vide : à sa place.
        e.inserer_separateur();
        assert_eq!(lignes(&e)[3], traits);
        assert_eq!(e.nb_lignes(), 5);
        // Revue : le titre vide d'une note rapide n'est jamais remplacé par les traits.
        let mut e = edition(&[("\ncorps", BlockType::Text)]);
        e.titre_simple = true;
        e.curseur = Position::new(0, 0);
        e.inserer_separateur();
        assert_eq!(
            lignes(&e),
            [String::new(), traits, String::new(), "corps".to_owned()]
        );
        assert_eq!(e.curseur, Position::new(2, 0));
    }

    /// Revue de FR-137 (D-052) : les caractères que le menu écrit dans le texte (case, case
    /// cochée, trait) existent dans les polices embarquées des notes rapides (chasse fixe, et
    /// Consolas quand Windows l'a) et des pages (proportionnelle). Le contrôle global ne lit que
    /// les chaînes, pas ces caractères isolés.
    #[test]
    fn caracteres_inseres_dans_les_polices_embarquees() {
        use egui::FontId;
        for consolas in [false, true] {
            let ctx = egui::Context::default();
            if consolas && crate::redaction::installer_polices(&ctx) != crate::redaction::Polices::Consolas {
                continue;
            }
            let _ = ctx.run(egui::RawInput::default(), |_| {});
            for famille in ctx.fonts(|f| f.families()) {
                for car in [CASE, CASE_COCHEE, TRAIT] {
                    assert!(
                        ctx.fonts(|f| f.has_glyph(&FontId::new(14.0, famille.clone()), car)),
                        "U+{:04X} absent de {famille:?} (Consolas : {consolas})",
                        car as u32
                    );
                }
            }
            // La flèche des sous-menus d'egui (« Casse ⏵ »).
            assert!(ctx.fonts(|f| f.has_glyph(&FontId::proportional(14.0), '\u{23F5}')));
        }
    }

    #[test]
    fn markdown_et_comptes() {
        let mut blocs = vec![
            Block {
                text: "Titre\nun gras ici".to_owned(),
                ..Block::default()
            },
            Block {
                text: "lait\npain".to_owned(),
                genre: BlockType::Bullet,
                ..Block::default()
            },
        ];
        blocs[0].spans = vec![StyleSpan {
            bold: true,
            ..StyleSpan::nouvelle(9, 13)
        }];
        let mut e = Edition::new(Document::depuis_blocs(blocs));
        e.ancre = Some(Position::new(1, 0));
        e.curseur = Position::new(3, 2);
        assert_eq!(e.markdown_vise(), "un **gras** ici\n\n- lait\n- pa");
        assert_eq!(e.comptes_vises(), (5, 17));
        e.ancre = None;
        e.curseur = Position::new(2, 1);
        assert_eq!(e.markdown_vise(), "- lait");
        assert_eq!(e.texte_vise(), "lait");
        assert_eq!(e.comptes_vises(), (6, 24), "sans sélection : toute la note");
        assert_eq!(e.recherche_visee().as_deref(), Some("lait"));
        e.ancre = Some(Position::new(1, 3));
        e.curseur = Position::new(1, 7);
        assert_eq!(e.recherche_visee().as_deref(), Some("gras"));
        e.curseur = Position::new(2, 1);
        assert_eq!(e.recherche_visee(), None, "sur deux lignes : rien");
    }
}
