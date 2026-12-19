//! Annuler / rétablir (FR-041) : portage d'`ui/editor/EditorHistory.kt` (Android), réutilisé par
//! le mode rapide et la vue complète.
//!
//! L'historique garde des **instantanés** (blocs + curseur). Les frappes rapprochées dans un même
//! bloc sont regroupées pour qu'une annulation remonte d'une phrase plutôt que d'une lettre :
//! moins de 1,2 s entre deux frappes, 6 s au plus par groupe (sans quoi une longue saisie
//! ininterrompue ne ferait qu'une étape). Une mise en forme, un collage, une insertion de
//! tableau sont enregistrés sans bloc touché : une étape chacun. 120 états au plus.
//!
//! L'horloge est donnée par l'appelant (millisecondes, n'importe quelle origine) : les tests la
//! simulent.

use crate::lignes::Position;
use crate::modele::Block;

/// Intervalle sous lequel deux frappes du même bloc vont dans la même étape (ms).
pub const FENETRE_REGROUPEMENT: u64 = 1_200;
/// Durée maximale d'un groupe de frappes (ms).
pub const GROUPE_MAX: u64 = 6_000;
/// Nombre maximal d'états gardés.
pub const ETATS_MAX: usize = 120;

/// État d'une note à un instant : ses blocs et le curseur.
#[derive(Debug, Clone, PartialEq)]
pub struct Instantane {
    pub blocs: Vec<Block>,
    pub curseur: Position,
}

/// Historique d'une note.
#[derive(Debug, Clone)]
pub struct Historique {
    etats: Vec<Instantane>,
    index: usize,
    dernier_releve: u64,
    debut_groupe: u64,
    dernier_bloc: Option<String>,
}

impl Historique {
    /// Historique qui commence à `initial`.
    pub fn nouveau(initial: Instantane) -> Self {
        Self {
            etats: vec![initial],
            index: 0,
            dernier_releve: 0,
            debut_groupe: 0,
            dernier_bloc: None,
        }
    }

    /// L'état courant.
    pub fn courant(&self) -> &Instantane {
        &self.etats[self.index]
    }

    pub fn peut_annuler(&self) -> bool {
        self.index > 0
    }

    pub fn peut_retablir(&self) -> bool {
        self.index + 1 < self.etats.len()
    }

    /// Nombre d'états gardés.
    pub fn nb_etats(&self) -> usize {
        self.etats.len()
    }

    /// Change les blocs de **tous** les états gardés (annuler et rétablir compris), sans faire
    /// d'étape : un fait extérieur à l'édition, comme le fichier d'une image tourné (FR-117),
    /// vaut pour tout l'historique. Rend vrai si un état a changé.
    pub fn modifier_tous(&mut self, mut f: impl FnMut(&mut Vec<Block>) -> bool) -> bool {
        let mut change = false;
        for etat in &mut self.etats {
            change |= f(&mut etat.blocs);
        }
        change
    }

    /// Le curseur a bougé sans rien modifier : l'état courant le retient (une annulation y
    /// ramènera le curseur).
    pub fn noter_curseur(&mut self, curseur: Position) {
        self.etats[self.index].curseur = curseur;
    }

    /// Enregistre un nouvel état (`record`). `bloc_touche` : id du bloc modifié par une frappe,
    /// pour la regrouper avec les précédentes ; `None` : une étape à elle seule. Des blocs
    /// identiques à l'état courant ne font pas d'étape.
    pub fn enregistrer(&mut self, instantane: Instantane, maintenant: u64, bloc_touche: Option<&str>) {
        if self.courant().blocs == instantane.blocs {
            self.noter_curseur(instantane.curseur);
            return;
        }
        let regroupable = bloc_touche.is_some()
            && bloc_touche == self.dernier_bloc.as_deref()
            && maintenant.saturating_sub(self.dernier_releve) < FENETRE_REGROUPEMENT
            && maintenant.saturating_sub(self.debut_groupe) < GROUPE_MAX
            && self.index > 0;
        if regroupable {
            self.etats[self.index] = instantane;
        } else {
            self.etats.truncate(self.index + 1);
            self.etats.push(instantane);
            self.index = self.etats.len() - 1;
            self.debut_groupe = maintenant;
            if self.etats.len() > ETATS_MAX {
                self.etats.remove(0);
                self.index -= 1;
            }
        }
        self.dernier_releve = maintenant;
        self.dernier_bloc = bloc_touche.map(str::to_owned);
    }

    /// Annuler : l'état précédent, s'il y en a un.
    pub fn annuler(&mut self) -> Option<&Instantane> {
        if self.index == 0 {
            return None;
        }
        self.index -= 1;
        self.dernier_bloc = None;
        Some(&self.etats[self.index])
    }

    /// Rétablir : l'état suivant, s'il y en a un.
    pub fn retablir(&mut self) -> Option<&Instantane> {
        if self.index + 1 >= self.etats.len() {
            return None;
        }
        self.index += 1;
        self.dernier_bloc = None;
        Some(&self.etats[self.index])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modele::{BlockType, StyleSpan};

    fn etat(texte: &str, colonne: usize) -> Instantane {
        Instantane {
            blocs: vec![Block {
                id: "b1".into(),
                genre: BlockType::Text,
                text: texte.into(),
                ..Block::default()
            }],
            curseur: Position::new(0, colonne),
        }
    }

    #[test]
    fn frappes_rapprochees_regroupees() {
        let mut h = Historique::nouveau(etat("", 0));
        // « Bonjour » tapé lettre à lettre toutes les 200 ms : une seule étape.
        let mut t = 10_000;
        for n in 1..="Bonjour".len() {
            h.enregistrer(etat(&"Bonjour"[..n], n), t, Some("b1"));
            t += 200;
        }
        assert_eq!(h.nb_etats(), 2);
        // Pause de plus de 1,2 s : nouvelle étape.
        t += 1_300;
        h.enregistrer(etat("Bonjour !", 9), t, Some("b1"));
        assert_eq!(h.nb_etats(), 3);
        assert_eq!(
            h.annuler().map(|e| e.blocs[0].text.clone()).as_deref(),
            Some("Bonjour")
        );
        assert_eq!(h.annuler().map(|e| e.blocs[0].text.clone()).as_deref(), Some(""));
        assert!(h.annuler().is_none());
        assert_eq!(h.retablir().map(|e| e.curseur), Some(Position::new(0, 7)));
    }

    #[test]
    fn un_groupe_dure_6_s_au_plus() {
        let mut h = Historique::nouveau(etat("", 0));
        let mut texte = String::new();
        // Une frappe toutes les 500 ms pendant 10 s : groupes de 6 s → 2 étapes après l'initial.
        for n in 0..20 {
            texte.push('a');
            h.enregistrer(etat(&texte, texte.len()), 1_000 + n * 500, Some("b1"));
        }
        assert_eq!(h.nb_etats(), 3);
        assert_eq!(h.annuler().map(|e| e.blocs[0].text.len()), Some(12));
    }

    #[test]
    fn autre_bloc_ou_etape_seule() {
        let mut h = Historique::nouveau(etat("", 0));
        h.enregistrer(etat("a", 1), 100, Some("b1"));
        h.enregistrer(etat("ab", 2), 200, Some("b2"));
        assert_eq!(h.nb_etats(), 3, "autre bloc : autre étape");
        // Mise en forme : sans bloc, une étape même 10 ms après.
        let mut gras = etat("ab", 2);
        gras.blocs[0].spans = vec![StyleSpan {
            bold: true,
            ..StyleSpan::nouvelle(0, 2)
        }];
        h.enregistrer(gras, 210, None);
        h.enregistrer(etat("abc", 3), 220, None);
        assert_eq!(h.nb_etats(), 5);
        // Blocs inchangés : pas d'étape, le curseur est retenu.
        h.enregistrer(etat("abc", 1), 230, Some("b1"));
        assert_eq!(h.nb_etats(), 5);
        assert_eq!(h.courant().curseur, Position::new(0, 1));
    }

    #[test]
    fn annuler_puis_modifier_efface_la_suite() {
        let mut h = Historique::nouveau(etat("", 0));
        h.enregistrer(etat("a", 1), 100, None);
        h.enregistrer(etat("ab", 2), 200, None);
        h.annuler();
        assert!(h.peut_retablir());
        h.enregistrer(etat("ax", 2), 300, None);
        assert!(!h.peut_retablir());
        assert_eq!(h.nb_etats(), 3);
        // La frappe juste après une annulation n'est jamais fondue dans l'état rétabli.
        h.annuler();
        h.enregistrer(etat("ay", 2), 310, Some("b1"));
        h.enregistrer(etat("ayz", 3), 320, Some("b1"));
        assert_eq!(h.annuler().map(|e| e.blocs[0].text.clone()).as_deref(), Some("a"));
    }

    #[test]
    fn au_plus_120_etats() {
        let mut h = Historique::nouveau(etat("", 0));
        let mut texte = String::new();
        for n in 0..200 {
            texte.push('x');
            h.enregistrer(etat(&texte, texte.len()), n * 10, None);
        }
        assert_eq!(h.nb_etats(), ETATS_MAX);
        let mut annulations = 0;
        while h.annuler().is_some() {
            annulations += 1;
        }
        assert_eq!(annulations, ETATS_MAX - 1);
        assert_eq!(h.courant().blocs[0].text.len(), 200 - (ETATS_MAX - 1));
    }

    #[test]
    fn modifier_tous_sans_etape() {
        let mut h = Historique::nouveau(etat("a", 0));
        h.enregistrer(etat("ab", 1), 10_000, None);
        h.enregistrer(etat("abc", 2), 20_000, None);
        h.annuler();
        let change = h.modifier_tous(|blocs| {
            blocs[0].text.push('!');
            true
        });
        assert!(change);
        assert_eq!(h.nb_etats(), 3, "aucune étape de plus");
        assert_eq!(h.courant().blocs[0].text, "ab!");
        assert_eq!(
            h.retablir().map(|e| e.blocs[0].text.clone()).as_deref(),
            Some("abc!")
        );
        h.annuler();
        assert_eq!(
            h.annuler().map(|e| e.blocs[0].text.clone()).as_deref(),
            Some("a!")
        );
        assert!(!h.modifier_tous(|_| false));
    }
}
