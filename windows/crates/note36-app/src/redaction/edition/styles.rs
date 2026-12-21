//! Menu « Styles » (FR-139, D-061) côté édition : état des entrées et application d'un style,
//! en une étape d'annulation (la zone enregistre après l'action).
//!
//! - Styles en ligne (code, machine à écrire, majuscules, surligneur jaune, petit) : sur la
//!   même plage que Gras (la sélection, sinon le mot sous le curseur) ; actif quand toute la
//!   plage le porte, et un second appui le retire.
//! - Styles de paragraphe (chapeau, bloc de code) : sur les lignes visées, comme l'alignement ;
//!   actifs quand toutes les lignes le portent.
//! - « Effacer les styles » : la mise en forme de caractère (règle `cible`, comme « Effacer la
//!   mise en forme ») et le style de paragraphe des lignes visées.

use note36_core::lignes::{GenreLigne, Position};
use note36_core::modele::{STYLE_CHAPEAU, STYLE_CODE, StyleSpan};
use note36_core::styles::{Attribut, Changement};

use super::Edition;
use crate::redaction::menu_styles::{CRAN_PETIT, EtatStyles, Style, TEINTE_SURLIGNEUR};

/// Portion du Surligneur du menu.
fn surlignee(s: &StyleSpan) -> bool {
    s.highlight == Some(TEINTE_SURLIGNEUR)
}

/// Portion de « Petit ».
fn petite(s: &StyleSpan) -> bool {
    s.size_step == CRAN_PETIT && s.taille_pt.is_none()
}

impl Edition {
    /// Le curseur est-il dans un bloc de code ? (Tab y met quatre espaces, un collage y est du
    /// texte brut, Entrée y reste.)
    pub fn dans_le_code(&self) -> bool {
        self.doc.dans_le_code(self.curseur.ligne)
    }

    /// État des entrées du menu « Styles » ; `rapide` : note rapide (déjà à chasse fixe).
    pub fn etat_styles(&self, rapide: bool) -> EtatStyles {
        let possible = self.mise_en_forme_possible();
        let porte = |a: Attribut| possible && self.porte(a);
        let plage = self.plage_de_style();
        let couvert =
            |f: fn(&StyleSpan) -> bool| possible && plage.is_some_and(|(a, b)| self.couvert(a, b, f));
        EtatStyles {
            possible,
            rapide,
            code: porte(Attribut::Code),
            mono: porte(Attribut::Mono),
            majuscules: porte(Attribut::Majuscules),
            surligneur: couvert(surlignee),
            petit: couvert(petite),
            chapeau: possible && self.lignes_portent(STYLE_CHAPEAU),
            bloc_code: possible && self.lignes_portent(STYLE_CODE),
            effacer: self.effacement_possible() || self.lignes_stylees(),
        }
    }

    /// Applique (ou retire, s'il est déjà là) un style du menu ; vrai si le texte a changé.
    pub fn appliquer_style(&mut self, style: Style) -> bool {
        match style {
            Style::CodeEnLigne => self.basculer(Attribut::Code),
            Style::MachineAEcrire => self.basculer(Attribut::Mono),
            Style::Majuscules => self.basculer(Attribut::Majuscules),
            Style::Surligneur => {
                let deja = self
                    .plage_de_style()
                    .is_some_and(|(a, b)| self.couvert(a, b, surlignee));
                self.appliquer_changement(&Changement {
                    surligneur: (!deja).then_some(TEINTE_SURLIGNEUR),
                    retirer_surligneur: deja,
                    ..Changement::default()
                })
            }
            Style::Petit => {
                let deja = self
                    .plage_de_style()
                    .is_some_and(|(a, b)| self.couvert(a, b, petite));
                self.appliquer_changement(&Changement::cran(if deja { 0 } else { CRAN_PETIT }))
            }
            Style::Chapeau => self.basculer_style_paragraphe(STYLE_CHAPEAU),
            Style::BlocDeCode => self.basculer_style_paragraphe(STYLE_CODE),
            Style::Effacer => {
                let caracteres = self.effacer_mise_en_forme();
                let paragraphe = self.definir_style_paragraphe(None);
                caracteres || paragraphe
            }
        }
    }

    /// Lignes visées par un style de paragraphe : celles de la sélection ; sans sélection, la
    /// ligne du curseur, ou tout son bloc s'il porte déjà un style (le retirer retire celui de
    /// tout le bloc de code, pas d'une seule de ses lignes).
    fn lignes_du_style(&self) -> Option<(usize, usize)> {
        let (premiere, derniere) = self.lignes_visees()?;
        let n = self.curseur.ligne;
        if self.selection().is_some() || self.doc.style_de_ligne(n).is_none() {
            return Some((premiere, derniere));
        }
        let (i, k) = self.doc.bloc_de_ligne(n)?;
        let lignes = self.doc.blocs()[i].text.matches('\n').count() + 1;
        let debut = (n - k).max(self.debut_du_corps().ligne);
        Some((debut, n - k + lignes - 1))
    }

    /// Toutes les lignes de texte visées portent-elles le style de paragraphe `style` ?
    fn lignes_portent(&self, style: &str) -> bool {
        let Some((premiere, derniere)) = self.lignes_du_style() else {
            return false;
        };
        let mut vues = 0;
        for n in premiere..=derniere {
            if self.est_atomique(n) {
                continue;
            }
            if self.doc.style_de_ligne(n) != Some(style) {
                return false;
            }
            vues += 1;
        }
        vues > 0
    }

    /// Une ligne visée porte-t-elle un style de paragraphe ?
    fn lignes_stylees(&self) -> bool {
        self.lignes_du_style().is_some_and(|(premiere, derniere)| {
            (premiere..=derniere).any(|n| self.doc.style_de_ligne(n).is_some())
        })
    }

    fn basculer_style_paragraphe(&mut self, style: &str) -> bool {
        let voulu = (!self.lignes_portent(style)).then_some(style);
        self.definir_style_paragraphe(voulu)
    }

    /// Style de paragraphe des lignes visées (`None` le retire) ; vrai si le texte a changé.
    fn definir_style_paragraphe(&mut self, style: Option<&str>) -> bool {
        let Some((premiere, derniere)) = self.lignes_du_style() else {
            return false;
        };
        let avant = self.doc.vers_blocs();
        self.doc.definir_style(premiere, derniere, style);
        if self.doc.blocs() == avant.as_slice() {
            return false;
        }
        self.modifie_en_gardant_la_selection();
        true
    }

    /// Chaque caractère de `a..b` (hors lignes atomiques) est-il couvert par une portion qui
    /// répond à `f` ? Faux s'il n'y a aucun caractère.
    fn couvert(&self, a: Position, b: Position, f: fn(&StyleSpan) -> bool) -> bool {
        let mut vus = 0;
        for n in a.ligne..=b.ligne {
            let Some(vue) = self.doc.ligne(n) else {
                continue;
            };
            if vue.genre == GenreLigne::Atomique {
                continue;
            }
            let de = if n == a.ligne { a.colonne } else { 0 };
            let longueur = vue.texte.chars().count();
            let a_ = if n == b.ligne {
                b.colonne.min(longueur)
            } else {
                longueur
            };
            if a_ <= de {
                continue;
            }
            let utf16 = |colonne: usize| -> i32 {
                let u: usize = vue.texte.chars().take(colonne).map(char::len_utf16).sum();
                i32::try_from(u).unwrap_or(i32::MAX)
            };
            let (x, y) = (utf16(de), utf16(a_));
            let mut plages: Vec<(i32, i32)> = vue
                .portions
                .iter()
                .filter(|s| f(s))
                .map(|s| (s.start, s.end))
                .collect();
            plages.sort_unstable();
            let mut atteint = x;
            for (s, e) in plages {
                if s > atteint {
                    break;
                }
                atteint = atteint.max(e);
            }
            if atteint < y {
                return false;
            }
            vus += 1;
        }
        vus > 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use note36_core::lignes::Document;
    use note36_core::modele::Block;

    fn edition(texte: &str) -> Edition {
        Edition::new(Document::depuis_blocs(vec![Block {
            text: texte.to_owned(),
            ..Block::default()
        }]))
    }

    fn choisir(e: &mut Edition, a: (usize, usize), b: (usize, usize)) {
        e.aller(Position::new(a.0, a.1), false);
        e.aller(Position::new(b.0, b.1), true);
    }

    #[test]
    fn styles_en_ligne_poses_puis_retires() {
        let mut e = edition("lancer cargo test");
        choisir(&mut e, (0, 7), (0, 12));
        for (style, lu) in [
            (
                Style::CodeEnLigne,
                (|s: &EtatStyles| s.code) as fn(&EtatStyles) -> bool,
            ),
            (Style::MachineAEcrire, |s| s.mono),
            (Style::Majuscules, |s| s.majuscules),
            (Style::Surligneur, |s| s.surligneur),
            (Style::Petit, |s| s.petit),
        ] {
            assert!(!lu(&e.etat_styles(false)), "{style:?}");
            assert!(e.appliquer_style(style), "{style:?}");
            assert!(lu(&e.etat_styles(false)), "{style:?} coché");
            assert!(e.appliquer_style(style), "{style:?} retiré");
            assert!(!lu(&e.etat_styles(false)), "{style:?}");
        }
        assert!(e.doc.blocs()[0].spans.is_empty());
        assert_eq!(
            e.selection(),
            Some((Position::new(0, 7), Position::new(0, 12))),
            "sélection gardée"
        );
        // Sans sélection : le mot sous le curseur.
        e.aller(Position::new(0, 2), false);
        assert!(e.appliquer_style(Style::Surligneur));
        let s = &e.doc.blocs()[0].spans[0];
        assert_eq!((s.start, s.end, s.highlight), (0, 6, Some(TEINTE_SURLIGNEUR)));
    }

    #[test]
    fn styles_de_paragraphe_et_effacer() {
        let mut e = edition("Avant\nlet x = 1;\nlet y = 2;\nAprès");
        choisir(&mut e, (1, 0), (2, 3));
        assert!(e.appliquer_style(Style::BlocDeCode));
        assert!(e.etat_styles(false).bloc_code);
        assert_eq!(e.doc.blocs().len(), 3);
        assert_eq!(e.doc.blocs()[1].text, "let x = 1;\nlet y = 2;");
        e.aller(Position::new(1, 3), false);
        assert!(e.dans_le_code());
        assert!(e.etat_styles(false).effacer);
        // Effacer les styles : le style de paragraphe part aussi.
        assert!(e.appliquer_style(Style::Effacer));
        assert!(!e.dans_le_code());
        assert!(e.doc.blocs().iter().all(|b| b.style.is_none()));
        // Retirer le bloc de code sans sélection : tout le bloc.
        choisir(&mut e, (1, 0), (2, 3));
        assert!(e.appliquer_style(Style::BlocDeCode));
        e.aller(Position::new(2, 1), false);
        assert!(e.appliquer_style(Style::BlocDeCode));
        assert!(e.doc.blocs().iter().all(|b| b.style.is_none()));
        // Le poser sans sélection : la seule ligne du curseur.
        e.aller(Position::new(1, 1), false);
        assert!(e.appliquer_style(Style::BlocDeCode));
        assert!(e.dans_le_code());
        assert!(!e.doc.dans_le_code(2));
        assert!(e.appliquer_style(Style::Effacer));
        // Chapeau puis second appui.
        e.aller(Position::new(0, 1), false);
        assert!(e.appliquer_style(Style::Chapeau));
        assert!(e.etat_styles(false).chapeau);
        assert!(e.appliquer_style(Style::Chapeau));
        assert!(!e.etat_styles(false).chapeau);
    }

    #[test]
    fn titre_d_une_note_rapide_jamais_style() {
        let mut e = edition("Titre\ncorps");
        e.titre_simple = true;
        e.aller(Position::new(0, 2), false);
        assert!(!e.etat_styles(true).possible);
        assert!(!e.appliquer_style(Style::Chapeau));
        assert!(!e.appliquer_style(Style::CodeEnLigne));
        assert!(e.doc.blocs()[0].style.is_none() && e.doc.blocs()[0].spans.is_empty());
    }
}
