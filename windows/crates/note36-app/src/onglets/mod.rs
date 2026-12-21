//! Onglets des notes rapides (FR-030, FR-031) : un onglet par note ouverte, dans la barre de
//! titre ; titre = première ligne de la note.
//!
//! - [`Onglets`] : la liste ordonnée et l'onglet actif, sans egui ni magasin (testée à part).
//!   Chaque onglet porte un contenu `T` : en pratique la zone de rédaction de la note
//!   (`Redaction`, FR-032), qui garde curseur et défilement pendant la session (FR-031).
//! - [`barre`] : le dessin des onglets dans la zone centrale de la barre de titre (26 px, 140 px
//!   rétrécis jusqu'à 80 px puis défilement ‹ ›), « + », liste ▾ avec recherche.
//! - [`session`] : la session des notes rapides — ouverture depuis le magasin (dossier rapide,
//!   FR-028), suivi des notes supprimées ou renommées ailleurs, onglets rangés dans
//!   `config.json` au plus une seconde après chaque changement, rouverts au lancement (FR-031).
//! - [`enregistrement`] : écriture automatique du texte 400 ms après la dernière frappe, fusion
//!   ou bandeau quand la note a changé ailleurs, nouvel essai après un échec (FR-039).
//! - [`corbeille`] : la fenêtre « Corbeille » (FR-046), branchée sur la session et le fil
//!   d'écriture.
//! - [`modifications_ia`] : la fenêtre « Modifications par l'IA » (FR-047) et la mention de la
//!   barre d'état.
//! - [`coffre`] : poser, changer, retirer un mot de passe (FR-066).
//! - [`echanges`] : importer et exporter (Markdown, `.36note`) depuis le menu Fichier (FR-048).
//! - [`temporaires`] : notes temporaires, purge des expirées, échéance (FR-044).
//! - [`parametres`] : la fenêtre « Paramètres » du bouton ⚙ (FR-045).
//! - [`protection`] : déverrouiller une note protégée pour la session, reverrouiller (FR-043).
//! - [`ecrivain`] : le fil d'écriture ; aucune écriture ne se fait sur le fil de l'interface
//!   (FR-105).
//!
//! Fermer un onglet ne supprime **jamais** la note.

pub mod barre;
pub mod coffre;
pub mod corbeille;
pub mod echanges;
pub mod ecrivain;
pub mod enregistrement;
pub mod glisser;
pub mod images_rapides;
pub mod modifications_ia;
pub mod parametres;
pub mod protection;
pub mod session;
pub mod temporaires;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_coffre;
#[cfg(test)]
mod tests_corbeille;
#[cfg(test)]
mod tests_echanges;
#[cfg(test)]
mod tests_glisser;
#[cfg(test)]
mod tests_modifications_ia;
#[cfg(test)]
mod tests_parametres;
#[cfg(test)]
mod tests_protection;
#[cfg(test)]
mod tests_temporaires;

/// État d'enregistrement d'une note, montré par un point de 6 px sur son onglet. Fourni par
/// l'enregistrement automatique (FR-039, [`enregistrement`]), l'écriture se faisant sur le fil
/// d'écriture (FR-105).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EtatEnregistrement {
    #[default]
    Enregistre,
    /// Écriture en attente (frappe récente).
    EnAttente,
    /// Écriture envoyée au fil d'écriture, sans réponse encore.
    EnCours,
}

impl EtatEnregistrement {
    /// Le point est-il montré ?
    pub fn point(self) -> bool {
        self != EtatEnregistrement::Enregistre
    }
}

/// Un onglet ouvert.
#[derive(Debug)]
pub struct Onglet<T> {
    /// Id de la note.
    pub id: String,
    /// Titre connu (première ligne, `Item.title`) ; vide → « Sans titre ».
    pub titre: String,
    /// Note protégée : 🔒 devant le titre.
    pub protege: bool,
    /// Note temporaire : son échéance (epoch ms), ⏳ devant le titre (FR-044).
    pub expire: Option<i64>,
    pub contenu: T,
}

/// Les onglets ouverts, dans l'ordre, et l'actif.
#[derive(Debug)]
pub struct Onglets<T> {
    onglets: Vec<Onglet<T>>,
    actif: Option<usize>,
}

impl<T> Default for Onglets<T> {
    fn default() -> Self {
        Self {
            onglets: Vec::new(),
            actif: None,
        }
    }
}

impl<T> Onglets<T> {
    #[cfg_attr(not(test), allow(dead_code))] // servi par les tests
    pub fn len(&self) -> usize {
        self.onglets.len()
    }

    pub fn is_empty(&self) -> bool {
        self.onglets.is_empty()
    }

    pub fn tous(&self) -> &[Onglet<T>] {
        &self.onglets
    }

    pub fn tous_mut(&mut self) -> &mut [Onglet<T>] {
        &mut self.onglets
    }

    /// Ids des notes ouvertes, dans l'ordre des onglets (`config.ongletsOuverts`).
    pub fn ids(&self) -> Vec<String> {
        self.onglets.iter().map(|o| o.id.clone()).collect()
    }

    /// Index de l'onglet actif.
    pub fn index_actif(&self) -> Option<usize> {
        self.actif
    }

    pub fn actif(&self) -> Option<&Onglet<T>> {
        self.actif.and_then(|i| self.onglets.get(i))
    }

    pub fn actif_mut(&mut self) -> Option<&mut Onglet<T>> {
        self.actif.and_then(|i| self.onglets.get_mut(i))
    }

    /// Id de la note active (`config.ongletActif`).
    pub fn id_actif(&self) -> Option<&str> {
        self.actif().map(|o| o.id.as_str())
    }

    pub fn position(&self, id: &str) -> Option<usize> {
        self.onglets.iter().position(|o| o.id == id)
    }

    /// Active l'onglet `index` (ignoré s'il n'existe pas).
    pub fn activer(&mut self, index: usize) {
        if index < self.onglets.len() {
            self.actif = Some(index);
        }
    }

    /// Ouvre la note au premier plan : l'active si elle a déjà un onglet, sinon ajoute son
    /// onglet juste après l'actif (`contenu` n'est construit que dans ce cas). Rend son index.
    pub fn ouvrir(&mut self, id: &str, titre: &str, protege: bool, contenu: impl FnOnce() -> T) -> usize {
        if let Some(i) = self.position(id) {
            self.actif = Some(i);
            return i;
        }
        let index = self.actif.map_or(self.onglets.len(), |a| a + 1);
        self.onglets.insert(
            index,
            Onglet {
                id: id.to_owned(),
                titre: titre.to_owned(),
                protege,
                expire: None,
                contenu: contenu(),
            },
        );
        self.actif = Some(index);
        index
    }

    /// Ajoute un onglet à la fin **sans** l'activer (restauration, FR-031) ; déjà ouvert : rien.
    pub fn ajouter_a_la_fin(&mut self, id: &str, titre: &str, protege: bool, contenu: T) {
        if self.position(id).is_none() {
            self.onglets.push(Onglet {
                id: id.to_owned(),
                titre: titre.to_owned(),
                protege,
                expire: None,
                contenu,
            });
        }
    }

    /// Ferme l'onglet `index` (la note n'est pas touchée) et rend l'onglet retiré. L'actif
    /// devient le voisin de droite, sinon de gauche ; un autre onglet fermé ne change pas
    /// l'actif.
    pub fn fermer(&mut self, index: usize) -> Option<Onglet<T>> {
        if index >= self.onglets.len() {
            return None;
        }
        let ferme = self.onglets.remove(index);
        self.actif = match self.actif {
            _ if self.onglets.is_empty() => None,
            Some(a) if a > index => Some(a - 1),
            Some(a) if a == index => Some(index.min(self.onglets.len() - 1)),
            autre => autre,
        };
        Some(ferme)
    }

    /// Onglet suivant (Ctrl+Tab), en boucle.
    pub fn suivant(&mut self) {
        if let Some(a) = self.actif
            && !self.onglets.is_empty()
        {
            self.actif = Some((a + 1) % self.onglets.len());
        }
    }

    /// Onglet précédent (Ctrl+Maj+Tab), en boucle.
    pub fn precedent(&mut self) {
        if let Some(a) = self.actif
            && !self.onglets.is_empty()
        {
            self.actif = Some((a + self.onglets.len() - 1) % self.onglets.len());
        }
    }

    /// Déplace l'onglet `de` à la place `vers` (glisser-déposer) ; l'actif le reste.
    pub fn deplacer(&mut self, de: usize, vers: usize) {
        let n = self.onglets.len();
        if de >= n || de == vers.min(n - 1) {
            return;
        }
        let vers = vers.min(n - 1);
        let id_actif = self.id_actif().map(str::to_owned);
        let onglet = self.onglets.remove(de);
        self.onglets.insert(vers, onglet);
        self.actif = id_actif.and_then(|id| self.position(&id));
    }

    /// Accorde les onglets aux notes vivantes : `note(id)` rend `(titre, protégée)` si la note
    /// existe encore, `None` sinon. Les onglets des notes disparues sont fermés et rendus ;
    /// les titres et la protection des autres suivent.
    pub fn accorder(&mut self, mut note: impl FnMut(&str) -> Option<(String, bool)>) -> Vec<Onglet<T>> {
        let mut fermes = Vec::new();
        let mut i = 0;
        while i < self.onglets.len() {
            match note(&self.onglets[i].id) {
                Some((titre, protege)) => {
                    let onglet = &mut self.onglets[i];
                    onglet.titre = titre;
                    onglet.protege = protege;
                    i += 1;
                }
                None => {
                    if let Some(o) = self.fermer(i) {
                        fermes.push(o);
                    }
                }
            }
        }
        fermes
    }
}
