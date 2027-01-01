//! État d'édition de la zone de rédaction, sans affichage : document, curseur, sélection et
//! opérations clavier qui ne dépendent pas de la mise en page (les déplacements vers le haut et
//! le bas, qui suivent les rangées affichées, sont dans le widget).

use std::collections::BTreeMap;

use note36_core::historique::{Historique, Instantane};
use note36_core::lignes::{Document, GenreLigne, Position, genre_du_bloc, niveau_titre};
use note36_core::modele::{
    Alignement, Block, BlockType, ImageRef, STYLE_CODE, StyleSpan, TableData, nouvel_id,
};
use note36_core::styles::{Attribut, Changement, appliquer};

// Menu clic droit (FR-137) : casse, lignes, case à cocher, Markdown.
mod operations;
pub mod textes;

pub use operations::EtatCase;

// Menu « Styles » (FR-139) : état des entrées et application d'un style.
mod styles;

/// Ce que donne « Copier » (FR-038 : rien d'une ligne atomique ne se perd).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Copie {
    /// Texte de la sélection ; un tableau y figure en TSV (cellules séparées par des tabulations).
    pub texte: String,
    /// Images de la sélection (copiées comme image quand la sélection n'est faite que d'elles).
    pub images: Vec<ImageRef>,
    /// La sélection contient un bloc d'une version plus récente (rien à en copier).
    pub inconnu: bool,
}

impl Copie {
    /// La sélection n'est faite que d'une image : elle se copie comme image.
    pub fn image_seule(&self) -> Option<&ImageRef> {
        (self.texte.trim().is_empty() && self.images.len() == 1 && !self.inconnu).then(|| &self.images[0])
    }
}

/// Adresse saisie dans « Lien » telle qu'elle sera écrite : sans espaces autour ; `https://`
/// ajouté devant un nom de site nu (`exemple.fr`) pour qu'il soit reconnu comme lien. Les
/// adresses `http(s)://`, `www.`, `mailto:`, `tel:` et les courriels restent telles quelles.
pub fn adresse_de_lien(saisie: &str) -> String {
    let a = saisie.trim();
    let minuscule = a.to_lowercase();
    let connue = ["http://", "https://", "www.", "mailto:", "tel:"]
        .iter()
        .any(|p| minuscule.starts_with(p));
    if a.is_empty() || connue || a.contains('@') {
        a.to_owned()
    } else {
        format!("https://{a}")
    }
}

/// Un tableau en TSV : une rangée par ligne, cellules séparées par une tabulation (les
/// tabulations et retours à la ligne d'une cellule deviennent des espaces).
pub fn tableau_en_tsv(table: &TableData) -> String {
    table
        .rows
        .iter()
        .map(|rangee| {
            rangee
                .iter()
                .map(|c| c.replace(['\t', '\n', '\r'], " "))
                .collect::<Vec<_>>()
                .join("\t")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Document en cours d'édition, curseur et sélection.
#[derive(Debug, Clone)]
pub struct Edition {
    pub doc: Document,
    /// Position du curseur (fin de la sélection).
    pub curseur: Position,
    /// Début de la sélection, s'il y en a une.
    pub ancre: Option<Position>,
    /// Augmente à chaque modification du texte (les mesures en cache se périment).
    pub generation: u64,
    /// Annuler / rétablir (FR-041).
    historique: Historique,
    /// Génération déjà relevée dans l'historique.
    generation_historique: u64,
    /// L'historique vient d'être remis à zéro (texte remplacé de l'extérieur) : à signaler dans
    /// la barre d'état (FR-040), qui remet l'indicateur à faux.
    pub historique_efface: bool,
    /// La ligne 0 est le titre d'une note rapide, en texte simple (D-001) : aucune mise en
    /// forme de caractère ni de paragraphe ne s'y pose (FR-034). Fixé par la zone.
    pub titre_simple: bool,
    /// Aperçu d'un glisser d'image en cours (FR-126), sans étape d'annulation.
    apercu: Option<Apercu>,
}

/// Document d'avant un glisser d'image (FR-126) : l'aperçu se recalcule toujours à partir de
/// lui (un paragraphe traversé n'est pas coupé pour rien), et Échap le remet tel quel.
#[derive(Debug, Clone)]
struct Apercu {
    doc: Document,
    curseur: Position,
    generation: u64,
    /// Génération du dernier aperçu montré : si le document a changé autrement (rechargement
    /// externe), l'aperçu est oublié sans rien remettre.
    montree: u64,
}

/// Normalise un texte collé ou reçu : fins de ligne Windows et Mac en `\n`.
pub fn normaliser_fins_de_ligne(texte: &str) -> String {
    texte.replace("\r\n", "\n").replace('\r', "\n")
}

impl Edition {
    /// Édition d'un document, curseur au début.
    pub fn new(doc: Document) -> Self {
        let historique = Historique::nouveau(Instantane {
            blocs: doc.blocs().to_vec(),
            curseur: Position::default(),
        });
        Edition {
            doc,
            curseur: Position::default(),
            ancre: None,
            generation: 0,
            historique,
            generation_historique: 0,
            historique_efface: false,
            titre_simple: false,
            apercu: None,
        }
    }

    /// À appeler avant une action : une modification que l'historique n'a pas relevée vient
    /// d'ailleurs (note rechargée après un changement externe…) → historique remis à zéro sur
    /// le nouveau texte (`historique_efface`). Sinon, l'état courant retient le curseur.
    pub fn suivre_historique(&mut self) {
        if self.apercu_bloque() {
            return;
        }
        if self.generation == self.generation_historique {
            self.historique.noter_curseur(self.curseur);
            return;
        }
        self.generation_historique = self.generation;
        if self.doc.blocs() != self.historique.courant().blocs.as_slice() {
            self.historique = Historique::nouveau(self.instantane());
            self.historique_efface = true;
        }
    }

    fn instantane(&self) -> Instantane {
        Instantane {
            blocs: self.doc.blocs().to_vec(),
            curseur: self.curseur,
        }
    }

    /// Relève l'action qui vient d'être faite (`maintenant` en ms) : `regroupable` pour une
    /// frappe (regroupée avec les précédentes du même bloc), sinon une étape à elle seule
    /// (mise en forme, collage, coupe…).
    pub fn enregistrer(&mut self, maintenant: u64, regroupable: bool) {
        // Pendant un glisser d'image, rien n'est relevé : une seule étape au relâchement.
        if self.apercu_bloque() {
            return;
        }
        if self.generation == self.generation_historique {
            self.historique.noter_curseur(self.curseur);
            return;
        }
        let bloc = regroupable
            .then(|| self.doc.ligne(self.curseur.ligne).map(|v| v.bloc.id.clone()))
            .flatten();
        self.historique
            .enregistrer(self.instantane(), maintenant, bloc.as_deref());
        self.generation_historique = self.generation;
    }

    /// Ctrl+Z : vrai si une étape a été annulée ; le curseur revient où il était.
    pub fn annuler(&mut self) -> bool {
        if self.apercu_bloque() {
            return false;
        }
        match self.historique.annuler().cloned() {
            Some(etat) => {
                self.restaurer(etat);
                true
            }
            None => false,
        }
    }

    /// Ctrl+Y / Ctrl+Maj+Z.
    pub fn retablir(&mut self) -> bool {
        if self.apercu_bloque() {
            return false;
        }
        match self.historique.retablir().cloned() {
            Some(etat) => {
                self.restaurer(etat);
                true
            }
            None => false,
        }
    }

    pub fn peut_annuler(&self) -> bool {
        self.historique.peut_annuler()
    }

    pub fn peut_retablir(&self) -> bool {
        self.historique.peut_retablir()
    }

    fn restaurer(&mut self, etat: Instantane) {
        self.doc = Document::depuis_blocs(etat.blocs);
        self.ancre = None;
        self.curseur = self.hors_atomique(self.borner(etat.curseur), true);
        self.generation += 1;
        self.generation_historique = self.generation;
    }

    /// Début d'un glisser d'image (FR-126) : le document actuel est gardé ; jusqu'à
    /// [`Edition::finir_apercu`], l'historique ne relève rien.
    pub fn commencer_apercu(&mut self) {
        self.apercu = Some(Apercu {
            doc: self.doc.clone(),
            curseur: self.curseur,
            generation: self.generation,
            montree: self.generation,
        });
    }

    /// L'historique attend-il la fin d'un glisser ? Un aperçu périmé (document remplacé) est
    /// oublié ici.
    fn apercu_bloque(&mut self) -> bool {
        match &self.apercu {
            Some(a) if a.montree == self.generation => true,
            Some(_) => {
                self.apercu = None;
                false
            }
            None => false,
        }
    }

    /// Un glisser d'image est-il en cours ? (faux aussi si le document a été remplacé entre-temps)
    pub fn apercu_en_cours(&self) -> bool {
        self.apercu.as_ref().is_some_and(|a| a.montree == self.generation)
    }

    /// Montre la ligne atomique `n` du document d'avant le glisser posée avant sa ligne `avant`
    /// ([`Document::deplacer_atomique`]) ; `avant` à sa place : le document d'avant. Rend la ligne
    /// où elle est montrée ; `None` sans aperçu en cours.
    pub fn montrer_deplacement(&mut self, n: usize, avant: usize) -> Option<usize> {
        // Le titre d'une note rapide reste la première ligne (D-001, FR-145).
        let avant = avant.max(usize::from(self.titre_simple));
        let apercu = self.apercu.as_mut().filter(|a| a.montree == self.generation)?;
        let mut doc = apercu.doc.clone();
        let ligne = doc.deplacer_atomique(n, avant);
        if ligne.is_none() && self.doc.blocs() == apercu.doc.blocs() {
            return Some(n);
        }
        self.doc = doc;
        let ligne = ligne.unwrap_or(n);
        self.curseur = Position::new(ligne, 0);
        self.ancre = None;
        self.generation += 1;
        apercu.montree = self.generation;
        Some(ligne)
    }

    /// Fin du glisser : `garder` → le document montré devient **une** étape d'annulation (rien si
    /// l'image est revenue à sa place) ; sinon (Échap) le document d'avant revient tel quel, avec
    /// sa génération (rien à écrire). Vrai si le document a changé.
    pub fn finir_apercu(&mut self, garder: bool, maintenant: u64) -> bool {
        let Some(apercu) = self.apercu.take() else {
            return false;
        };
        if apercu.montree != self.generation {
            // Remplacé entre-temps (rechargement) : ce document-là fait foi.
            return false;
        }
        let change = self.doc.blocs() != apercu.doc.blocs();
        if garder && change {
            self.enregistrer(maintenant, false);
            return true;
        }
        self.doc = apercu.doc;
        self.curseur = apercu.curseur;
        self.ancre = None;
        self.generation = apercu.generation;
        false
    }

    /// Alt+↑ / Alt+↓ sur l'image de la ligne `n` (vue complète, FR-126 ; notes rapides, FR-145) :
    /// elle passe avant la ligne précédente ou après la suivante, le curseur la suit.
    pub fn deplacer_atomique(&mut self, n: usize, haut: bool) -> bool {
        let avant = if haut { n.checked_sub(1) } else { Some(n + 2) };
        // Jamais au-dessus du titre d'une note rapide (D-001, FR-145).
        let avant = avant.filter(|&a| a >= usize::from(self.titre_simple));
        match avant.and_then(|a| self.doc.deplacer_atomique(n, a)) {
            Some(ligne) => {
                self.curseur = Position::new(ligne, 0);
                self.modifie();
                true
            }
            None => false,
        }
    }

    /// L'historique, pour le garder quand l'onglet se ferme (FR-041).
    pub fn prendre_historique(&mut self) -> Historique {
        let vide = Historique::nouveau(Instantane {
            blocs: Vec::new(),
            curseur: Position::default(),
        });
        std::mem::replace(&mut self.historique, vide)
    }

    /// Reprend l'historique d'un onglet fermé puis rouvert, s'il finit sur le texte affiché.
    pub fn reprendre_historique(&mut self, historique: Historique) -> bool {
        if historique.courant().blocs.as_slice() != self.doc.blocs()
            || self.generation != self.generation_historique
        {
            return false;
        }
        self.historique = historique;
        self.historique.noter_curseur(self.curseur);
        true
    }

    /// Nombre de lignes affichées (au moins une : un document vide montre une ligne vide).
    pub fn nb_lignes(&self) -> usize {
        self.doc.nb_lignes().max(1)
    }

    /// Longueur d'une ligne en caractères (0 pour une ligne atomique ou absente).
    pub fn longueur(&self, ligne: usize) -> usize {
        self.doc.texte(ligne).map_or(0, |(t, _)| t.chars().count())
    }

    /// La ligne est-elle atomique (tableau, image, bloc inconnu) ?
    pub fn est_atomique(&self, ligne: usize) -> bool {
        self.doc
            .texte(ligne)
            .is_some_and(|(_, g)| g == GenreLigne::Atomique)
    }

    /// Sélection non vide, bornes dans l'ordre.
    pub fn selection(&self) -> Option<(Position, Position)> {
        let ancre = self.ancre?;
        (ancre != self.curseur).then(|| (ancre.min(self.curseur), ancre.max(self.curseur)))
    }

    fn modifie(&mut self) {
        self.generation += 1;
        self.ancre = None;
    }

    /// Supprime la sélection s'il y en a une ; vrai si quelque chose a été supprimé.
    fn supprimer_selection(&mut self) -> bool {
        match self.selection() {
            Some((a, b)) => {
                self.curseur = self.doc.supprimer(a, b);
                self.modifie();
                true
            }
            None => {
                self.ancre = None;
                false
            }
        }
    }

    /// Tape ou colle un texte (remplace la sélection) ; fins de ligne normalisées.
    pub fn inserer(&mut self, texte: &str) {
        let texte = normaliser_fins_de_ligne(texte);
        self.supprimer_selection();
        if texte.is_empty() {
            return;
        }
        // Dans un bloc de code (FR-139), le texte entre tel quel : ses lignes, même vides,
        // restent dans le bloc.
        if self.dans_le_code() {
            self.curseur = self.doc.inserer(self.curseur, &texte);
            self.modifie();
            return;
        }
        self.inserer_lignes(&texte);
        self.modifie();
    }

    /// Insère une suite de lignes comme si Entrée les séparait (règles des listes et des titres)
    /// et rend le début de chacune.
    ///
    /// Les lignes pour lesquelles Entrée n'est qu'un retour à la ligne entrent d'un seul coup :
    /// chaque retour à la ligne fait relire tout le bloc, un journal de milliers de lignes collé
    /// ligne par ligne figerait la fenêtre.
    fn inserer_lignes(&mut self, texte: &str) -> Vec<Position> {
        let mut debuts = Vec::new();
        let mut reste = texte;
        loop {
            let (ensemble, suite) = reste.split_at(self.sans_regle_d_entree(reste));
            // Sur un tableau ou une image, le texte ouvre un paragraphe à la ligne suivante.
            debuts.push(if self.est_atomique(self.curseur.ligne) && !ensemble.is_empty() {
                Position::new(self.curseur.ligne + 1, 0)
            } else {
                self.curseur
            });
            self.curseur = self.doc.inserer(self.curseur, ensemble);
            let lignes = ensemble.matches('\n').count();
            debuts.extend((1..=lignes).map(|k| Position::new(self.curseur.ligne + k - lignes, 0)));
            let Some(apres) = suite.strip_prefix('\n') else {
                return debuts;
            };
            self.curseur = self.doc.entree(self.curseur);
            reste = apres;
        }
    }

    /// Longueur du début de `texte` où, au curseur, Entrée ne fait qu'aller à la ligne : tout
    /// dans un paragraphe simple, jusqu'à une ligne vide dans une liste (elle l'arrête), une
    /// seule ligne dans un titre, un chapeau ou sur une ligne atomique.
    fn sans_regle_d_entree(&self, texte: &str) -> usize {
        let bloc = self
            .doc
            .bloc_de_ligne(self.curseur.ligne)
            .and_then(|(i, _)| self.doc.blocs().get(i));
        let fin = match bloc.map(|b| (genre_du_bloc(b), b)) {
            Some((GenreLigne::Texte, b)) if !b.est_chapeau() && niveau_titre(b).is_none() => None,
            Some((GenreLigne::Puce | GenreLigne::Numero, b))
                if !b.est_chapeau() && !texte.starts_with('\n') =>
            {
                texte.find("\n\n")
            }
            _ => texte.find('\n'),
        };
        fin.unwrap_or(texte.len())
    }

    /// Touche Entrée.
    pub fn entree(&mut self) {
        self.supprimer_selection();
        self.curseur = self.doc.entree(self.curseur);
        self.modifie();
    }

    /// Touche Retour arrière.
    pub fn retour_arriere(&mut self) {
        if !self.supprimer_selection() {
            self.curseur = self.doc.retour_arriere(self.curseur);
        }
        // Paragraphe vide effacé après une ligne atomique : le curseur ne s'y pose pas.
        self.curseur = self.hors_atomique(self.curseur, false);
        self.modifie();
    }

    /// Touche Suppr : le caractère après le curseur, ou le retour à la ligne en fin de ligne.
    pub fn supprimer_apres(&mut self) {
        if !self.supprimer_selection() {
            let fin = self.position_suivante(self.curseur);
            if fin != self.curseur {
                self.curseur = self.doc.supprimer(self.curseur, fin);
            }
        }
        self.modifie();
    }

    /// Texte sélectionné (lignes séparées par `\n` ; un tableau entièrement sélectionné donne son
    /// TSV, une image une ligne vide — voir [`Edition::copie`]).
    pub fn texte_selection(&self) -> String {
        self.copie().texte
    }

    /// Contenu de la sélection pour le presse-papiers : texte, tableaux en TSV, images.
    pub fn copie(&self) -> Copie {
        let Some((a, b)) = self.selection() else {
            return Copie::default();
        };
        let mut copie = Copie::default();
        let texte = &mut copie.texte;
        for ligne in a.ligne..=b.ligne {
            // Une ligne atomique est prise quand la sélection la couvre (de son début à la
            // ligne suivante au moins).
            if self.est_atomique(ligne) {
                if self.prend_atomique(ligne, a, b)
                    && let Some(vue) = self.doc.ligne(ligne)
                {
                    match (&vue.bloc.genre, &vue.bloc.table, &vue.bloc.image) {
                        (BlockType::Table, Some(t), _) => texte.push_str(&tableau_en_tsv(t)),
                        (BlockType::Image, _, Some(image)) => copie.images.push(image.clone()),
                        _ => copie.inconnu = true,
                    }
                }
                if ligne != b.ligne {
                    texte.push('\n');
                }
                continue;
            }
            let contenu = self.doc.texte(ligne).map_or("", |(t, _)| t);
            let debut = if ligne == a.ligne { a.colonne } else { 0 };
            let fin = if ligne == b.ligne { b.colonne } else { usize::MAX };
            // Texte brut (FR-035) : une puce ou un numéro copiés depuis le début de la ligne
            // deviennent « • » ou « 1. ».
            if debut == 0
                && fin > 0
                && let Some(marque) = self
                    .doc
                    .ligne(ligne)
                    .as_ref()
                    .and_then(super::mise_en_forme::marque)
            {
                texte.push_str(&marque);
            }
            texte.extend(contenu.chars().skip(debut).take(fin.saturating_sub(debut)));
            if ligne != b.ligne {
                texte.push('\n');
            }
        }
        copie
    }

    /// La sélection prend-elle une ligne atomique (tableau, image, bloc inconnu) ? Elle la
    /// prend quand elle la traverse, en part vers le bas ou y finit (comme la copie).
    pub fn selection_atomique(&self) -> bool {
        self.selection().is_some_and(|(a, b)| {
            (a.ligne..=b.ligne).any(|n| self.est_atomique(n) && self.prend_atomique(n, a, b))
        })
    }

    /// La sélection `a`..`b` prend-elle la ligne atomique `n` ? Oui quand elle la couvre (de
    /// son début à la ligne suivante au moins), et quand elle y finit en venant d'au-dessus
    /// alors qu'elle est la dernière ligne (elle ne peut pas aller plus loin). Une sélection
    /// étendue vers le bas sur une ligne atomique passe d'elle-même la ligne (`aller`).
    fn prend_atomique(&self, n: usize, a: Position, b: Position) -> bool {
        n < b.ligne || (n == b.ligne && n > a.ligne && n + 1 >= self.nb_lignes())
    }

    /// Lignes atomiques que prend la sélection (voir [`Edition::selection_atomique`]).
    pub fn atomiques_pris(&self) -> Vec<usize> {
        self.selection().map_or_else(Vec::new, |(a, b)| {
            (a.ligne..=b.ligne)
                .filter(|&n| self.est_atomique(n) && self.prend_atomique(n, a, b))
                .collect()
        })
    }

    /// Tableau pris par la sélection, s'il l'est seul (aucun texte ni autre ligne atomique).
    pub fn tableau_seul(&self) -> Option<&TableData> {
        let (a, b) = self.selection()?;
        let pris = self.atomiques_pris();
        let &[n] = pris.as_slice() else {
            return None;
        };
        let vide = |l: usize| {
            let debut = if l == a.ligne { a.colonne } else { 0 };
            let fin = if l == b.ligne { b.colonne } else { self.longueur(l) };
            debut >= fin
        };
        (a.ligne..=b.ligne)
            .all(|l| l == n || vide(l))
            .then(|| self.tableau(n))
            .flatten()
    }

    /// Retire les lignes atomiques que prend la sélection (FR-147 : sans confirmation,
    /// dans les deux modes) ; la sélection garde le texte qu'elle couvrait. Rend le nombre de lignes
    /// retirées.
    pub fn retirer_atomiques_de_selection(&mut self) -> usize {
        let Some((a, b)) = self.selection() else {
            return 0;
        };
        let mut fin = b;
        let mut retirees = 0;
        for n in self.atomiques_pris().into_iter().rev() {
            if !self.doc.retirer_atomique(n) {
                continue;
            }
            retirees += 1;
            if n < fin.ligne {
                fin.ligne -= 1;
            } else if let Some(l) = n.checked_sub(1) {
                // Dernière ligne prise en y finissant : la sélection finit au bout de la
                // précédente.
                fin = Position::new(l, self.longueur(l));
            } else {
                fin = Position::default();
            }
        }
        if retirees > 0 {
            let debut = self.doc.borner(a);
            self.generation += 1;
            self.ancre = Some(debut);
            self.curseur = self.doc.borner(fin).max(debut);
        }
        retirees
    }

    /// Coupe la sélection : la rend et la supprime. **Refusé** (`None`, rien ne change) quand la
    /// sélection traverse une ligne atomique : celle-ci ne se supprime pas en mode rapide, la
    /// couper la dupliquerait au collage (FR-038).
    pub fn couper(&mut self) -> Option<String> {
        if self.selection_atomique() {
            return None;
        }
        let texte = self.texte_selection();
        if self.supprimer_selection() {
            self.modifie();
        }
        Some(texte)
    }

    /// Ctrl+A.
    pub fn tout_selectionner(&mut self) {
        self.ancre = Some(Position::default());
        let derniere = self.nb_lignes() - 1;
        self.curseur = Position::new(derniere, self.longueur(derniere));
    }

    /// Place le curseur ; avec `etendre`, la sélection part de la position précédente.
    pub fn aller(&mut self, position: Position, etendre: bool) {
        let mut position = self.borner(position);
        if !etendre {
            // Le curseur saute les lignes atomiques, dans le sens du déplacement (FR-038).
            position = self.hors_atomique(position, position >= self.curseur);
        } else if position > self.curseur
            && self.est_atomique(position.ligne)
            && position.ligne + 1 < self.nb_lignes()
        {
            // Sélection étendue vers le bas jusqu'à un tableau ou une image : elle le prend en
            // entier (copié, FR-038), le curseur passe au début de la ligne suivante.
            position = Position::new(position.ligne + 1, 0);
        }
        if etendre {
            if self.ancre.is_none() {
                self.ancre = Some(self.curseur);
            }
        } else {
            self.ancre = None;
        }
        self.curseur = position;
    }

    /// Position hors d'une ligne atomique : début de la ligne éditable suivante (`en_avant`) ou
    /// fin de la précédente ; à défaut l'autre sens ; un document fait seulement de lignes
    /// atomiques garde la position (la frappe y ajoute un paragraphe après).
    pub fn hors_atomique(&self, p: Position, en_avant: bool) -> Position {
        if !self.est_atomique(p.ligne) {
            return p;
        }
        let nb = self.nb_lignes();
        let suivante = (p.ligne + 1..nb)
            .find(|&n| !self.est_atomique(n))
            .map(|n| Position::new(n, 0));
        let precedente = (0..p.ligne)
            .rev()
            .find(|&n| !self.est_atomique(n))
            .map(|n| Position::new(n, self.longueur(n)));
        let (premier, second) = if en_avant {
            (suivante, precedente)
        } else {
            (precedente, suivante)
        };
        premier.or(second).unwrap_or(p)
    }

    /// Sélection de `a` à `b` (le curseur en `b`), sans sauter les lignes atomiques.
    fn selectionner(&mut self, a: Position, b: Position) {
        self.ancre = Some(self.borner(a));
        self.curseur = self.borner(b);
    }

    /// Position ramenée dans le document.
    pub fn borner(&self, position: Position) -> Position {
        let ligne = position.ligne.min(self.nb_lignes() - 1);
        Position::new(ligne, position.colonne.min(self.longueur(ligne)))
    }

    /// Position d'un caractère avant (passe à la fin de la ligne précédente en début de ligne).
    pub fn position_precedente(&self, p: Position) -> Position {
        if p.colonne > 0 {
            Position::new(p.ligne, p.colonne - 1)
        } else if p.ligne > 0 {
            Position::new(p.ligne - 1, self.longueur(p.ligne - 1))
        } else {
            p
        }
    }

    /// Position d'un caractère après (passe au début de la ligne suivante en fin de ligne).
    pub fn position_suivante(&self, p: Position) -> Position {
        if p.colonne < self.longueur(p.ligne) {
            Position::new(p.ligne, p.colonne + 1)
        } else if p.ligne + 1 < self.nb_lignes() {
            Position::new(p.ligne + 1, 0)
        } else {
            p
        }
    }

    /// Flèche gauche : sans Maj et avec une sélection, va au début de la sélection.
    pub fn gauche(&mut self, etendre: bool, mot: bool) {
        if !etendre && let Some((a, _)) = self.selection() {
            self.aller(a, false);
            return;
        }
        let cible = if mot {
            self.debut_de_mot(self.curseur)
        } else {
            self.position_precedente(self.curseur)
        };
        self.aller(cible, etendre);
    }

    /// Flèche droite.
    pub fn droite(&mut self, etendre: bool, mot: bool) {
        if !etendre && let Some((_, b)) = self.selection() {
            self.aller(b, false);
            return;
        }
        let cible = if mot {
            self.fin_de_mot(self.curseur)
        } else {
            self.position_suivante(self.curseur)
        };
        self.aller(cible, etendre);
    }

    /// Ctrl+← : début du mot précédent (ou fin de la ligne précédente).
    fn debut_de_mot(&self, p: Position) -> Position {
        if p.colonne == 0 {
            return self.position_precedente(p);
        }
        let caracteres: Vec<char> = self.doc.texte(p.ligne).map_or("", |(t, _)| t).chars().collect();
        let mut c = p.colonne.min(caracteres.len());
        while c > 0 && !caracteres[c - 1].is_alphanumeric() {
            c -= 1;
        }
        while c > 0 && caracteres[c - 1].is_alphanumeric() {
            c -= 1;
        }
        Position::new(p.ligne, c)
    }

    /// Ctrl+→ : fin du mot suivant (ou début de la ligne suivante).
    fn fin_de_mot(&self, p: Position) -> Position {
        let caracteres: Vec<char> = self.doc.texte(p.ligne).map_or("", |(t, _)| t).chars().collect();
        if p.colonne >= caracteres.len() {
            return self.position_suivante(p);
        }
        let mut c = p.colonne;
        while c < caracteres.len() && !caracteres[c].is_alphanumeric() {
            c += 1;
        }
        while c < caracteres.len() && caracteres[c].is_alphanumeric() {
            c += 1;
        }
        Position::new(p.ligne, c)
    }

    /// Début de la ligne logique (Début) ; Ctrl : début du document.
    pub fn debut(&mut self, etendre: bool, document: bool) {
        let cible = if document {
            Position::default()
        } else {
            Position::new(self.curseur.ligne, 0)
        };
        self.aller(cible, etendre);
    }

    /// Fin de la ligne logique (Fin) ; Ctrl : fin du document.
    pub fn fin(&mut self, etendre: bool, document: bool) {
        let ligne = if document {
            self.nb_lignes() - 1
        } else {
            self.curseur.ligne
        };
        self.aller(Position::new(ligne, self.longueur(ligne)), etendre);
    }

    /// Double-clic : sélectionne le mot (lettres et chiffres) sous `p`, ou le seul caractère
    /// sous `p` s'il n'en fait pas partie.
    pub fn selectionner_mot(&mut self, p: Position) {
        let (debut, fin) = self.bornes_du_mot(p);
        self.selectionner(debut, fin);
    }

    /// Le mot sous `p` (lettres et chiffres) ; hors d'un mot, le caractère sous `p`.
    fn bornes_du_mot(&self, p: Position) -> (Position, Position) {
        let p = self.borner(p);
        let caracteres: Vec<char> = self.doc.texte(p.ligne).map_or("", |(t, _)| t).chars().collect();
        let dans_un_mot = |c: usize| caracteres.get(c).is_some_and(|x| x.is_alphanumeric());
        let (mut debut, mut fin) = (p.colonne, p.colonne);
        if dans_un_mot(p.colonne) || (p.colonne > 0 && dans_un_mot(p.colonne - 1)) {
            while debut > 0 && dans_un_mot(debut - 1) {
                debut -= 1;
            }
            while dans_un_mot(fin) {
                fin += 1;
            }
        } else if p.colonne < caracteres.len() {
            fin = p.colonne + 1;
        }
        (Position::new(p.ligne, debut), Position::new(p.ligne, fin))
    }

    /// Le mot sous le curseur ou qui le touche ; `None` hors d'un mot.
    fn mot_au_curseur(&self) -> Option<(Position, Position)> {
        let (a, b) = self.bornes_du_mot(self.curseur);
        let caracteres: Vec<char> = self.doc.texte(a.ligne).map_or("", |(t, _)| t).chars().collect();
        (b.colonne > a.colonne && caracteres.get(a.colonne).is_some_and(|c| c.is_alphanumeric()))
            .then_some((a, b))
    }

    /// Plage visée par Gras / Italique / Barré (FR-034) : la sélection, sinon le mot sous le
    /// curseur ; `None` quand il n'y a rien (le bouton est sans effet).
    /// Bornée au corps quand la ligne 0 est un titre simple (une sélection qui couvre le titre
    /// et le corps ne met en forme que le corps).
    fn plage_de_style(&self) -> Option<(Position, Position)> {
        let (a, b) = self.selection().or_else(|| self.mot_au_curseur())?;
        let a = a.max(self.debut_du_corps());
        (a < b).then_some((a, b))
    }

    /// Première position où une mise en forme peut se poser : (1, 0) sous un titre simple.
    fn debut_du_corps(&self) -> Position {
        Position::new(usize::from(self.titre_simple), 0)
    }

    /// La mise en forme (caractère, paragraphe, tableau) est-elle possible ici ? Non sur une
    /// ligne atomique, ni sur le seul titre simple d'une note rapide (boutons grisés).
    pub fn mise_en_forme_possible(&self) -> bool {
        let corps = self.debut_du_corps();
        match self.selection() {
            Some((a, b)) => {
                let a = a.max(corps);
                a < b && (a.ligne..=b.ligne).any(|n| !self.est_atomique(n))
            }
            None => self.curseur.ligne >= corps.ligne && !self.est_atomique(self.curseur.ligne),
        }
    }

    /// Un lien est-il possible ici ? Oui aussi sur le titre (texte en clair, D-003), non sur
    /// une ligne atomique.
    pub fn lien_possible(&self) -> bool {
        match self.selection() {
            Some((a, b)) => (a.ligne..=b.ligne).any(|n| !self.est_atomique(n)),
            None => !self.est_atomique(self.curseur.ligne),
        }
    }

    /// Bouton enfoncé : toute la plage visée porte l'attribut (`entierementEn`).
    pub fn porte(&self, attribut: Attribut) -> bool {
        self.plage_de_style()
            .is_some_and(|(a, b)| self.doc.entierement_en(a, b, attribut))
    }

    /// Gras / Italique / Barré selon la règle des traitements de texte ; vrai si le texte a
    /// changé. La sélection est gardée.
    pub fn basculer(&mut self, attribut: Attribut) -> bool {
        let Some((a, b)) = self.plage_de_style() else {
            return false;
        };
        if !self.doc.basculer_attribut(a, b, attribut) {
            return false;
        }
        let ancre = self.ancre;
        self.modifie();
        self.ancre = ancre;
        true
    }

    /// Le texte vient de changer par un bouton de mise en forme : la sélection reste.
    fn modifie_en_gardant_la_selection(&mut self) {
        let ancre = self.ancre;
        self.modifie();
        self.ancre = ancre;
    }

    /// Couleur, surligneur ou taille du ruban (FR-059), sur la même plage que Gras (la
    /// sélection, sinon le mot sous le curseur) ; vrai si le texte a changé.
    pub fn appliquer_changement(&mut self, changement: &Changement) -> bool {
        let Some((a, b)) = self.plage_de_style() else {
            return false;
        };
        if !self.doc.appliquer_changement(a, b, changement) {
            return false;
        }
        self.modifie_en_gardant_la_selection();
        true
    }

    /// « Effacer la mise en forme » (règle `cible`) : la sélection, sinon seulement la portion
    /// sous le curseur ; vrai si le texte a changé.
    pub fn effacer_mise_en_forme(&mut self) -> bool {
        let plage = match self.selection() {
            Some((a, b)) => {
                let a = a.max(self.debut_du_corps());
                (a < b).then_some((a, b))
            }
            None if self.curseur >= self.debut_du_corps() => self.doc.cible(self.curseur, true),
            None => None,
        };
        let Some((a, b)) = plage else {
            return false;
        };
        if !self.doc.effacer_mise_en_forme(a, b) {
            return false;
        }
        self.modifie_en_gardant_la_selection();
        true
    }

    /// Y a-t-il une mise en forme à effacer ? (bouton grisé sinon)
    pub fn effacement_possible(&self) -> bool {
        match self.selection() {
            Some(_) => self.mise_en_forme_possible(),
            None => self.curseur >= self.debut_du_corps() && self.doc.cible(self.curseur, true).is_some(),
        }
    }

    /// Portion au début de la sélection, ou qui touche le curseur : taille, couleur et
    /// surligneur montrés par le ruban.
    pub fn portion_courante(&self) -> Option<StyleSpan> {
        match self.selection() {
            Some((a, _)) => self.doc.portion_a(a, false).cloned(),
            None => self.doc.portion_a(self.curseur, true).cloned(),
        }
    }

    /// Colle un texte mis en forme (HTML de Word ou d'une page web, FR-059) : le texte est
    /// inséré comme par [`Edition::inserer`] (règles des listes), puis il ne garde que les
    /// mises en forme du collage (rien n'est hérité du texte voisin).
    pub fn inserer_mis_en_forme(&mut self, collage: &super::html::Collage) {
        let texte = normaliser_fins_de_ligne(&collage.texte);
        self.supprimer_selection();
        if texte.is_empty() {
            return;
        }
        // Un collage dans un bloc de code y est du texte brut (FR-139).
        if self.dans_le_code() {
            self.inserer(&texte);
            return;
        }
        // Début de chaque ligne collée, et ses bornes en caractères dans le texte collé.
        let mut lignes: Vec<(Position, usize, usize)> = Vec::new();
        let mut depart = 0;
        for (debut, morceau) in self.inserer_lignes(&texte).into_iter().zip(texte.split('\n')) {
            let n = morceau.chars().count();
            lignes.push((debut, depart, depart + n));
            depart += n + 1;
        }
        self.doc.effacer_mise_en_forme(lignes[0].0, self.curseur);
        self.poser_les_portions(&collage.portions, &lignes);
        // Listes collées (FR-122) : chaque suite de lignes de même genre devient une liste,
        // sauf si elle en est déjà une (collage dans une liste de ce genre).
        let mut i = 0;
        while i < lignes.len() {
            let genre = collage.genres.get(i).copied().unwrap_or(GenreLigne::Texte);
            let mut j = i + 1;
            while j < lignes.len() && collage.genres.get(j).copied() == Some(genre) {
                j += 1;
            }
            let bloc = match genre {
                GenreLigne::Puce => Some(BlockType::Bullet),
                GenreLigne::Numero => Some(BlockType::Numbered),
                _ => None,
            };
            let (premiere, derniere) = (lignes[i].0.ligne, lignes[j - 1].0.ligne);
            let deja = (premiere..=derniere).all(|n| self.doc.texte(n).is_some_and(|(_, g)| g == genre));
            if let Some(bloc) = bloc
                && !deja
            {
                self.doc.basculer_liste(premiere, derniere, bloc);
            }
            i = j;
        }
        // Styles de paragraphe collés (chapeau, bloc de code, FR-139), ligne par ligne ; les
        // lignes de code qui se suivent font un seul bloc, posé d'un coup.
        let mut k = 0;
        while k < lignes.len().min(collage.styles.len()) {
            let style = collage.styles[k].as_deref();
            let mut derniere = k;
            while style == Some(STYLE_CODE)
                && derniere + 1 < lignes.len()
                && collage.styles.get(derniere + 1).and_then(Option::as_deref) == style
            {
                derniere += 1;
            }
            if style.is_some() {
                self.doc
                    .definir_style(lignes[k].0.ligne, lignes[derniere].0.ligne, style);
            }
            k = derniere + 1;
        }
        self.modifie();
    }

    /// Pose les mises en forme d'un collage sur les lignes collées (`lignes` : début dans la
    /// note, puis bornes dans le texte collé, dans l'ordre). Tout est calculé ligne par ligne et
    /// écrit en une fois : une page web apporte des milliers de portions.
    fn poser_les_portions(
        &mut self,
        portions: &[super::html::PortionCollee],
        lignes: &[(Position, usize, usize)],
    ) {
        /// Colonnes de début et de fin dans la ligne, et ce qui s'y pose.
        type Pose<'a> = (usize, usize, &'a [Changement]);
        let mut par_ligne: BTreeMap<usize, Vec<Pose<'_>>> = BTreeMap::new();
        for portion in portions {
            let premiere = lignes.partition_point(|&(_, _, a)| a <= portion.debut);
            for &(debut, de, a) in lignes[premiere..].iter().take_while(|l| l.1 < portion.fin) {
                let (x, y) = (portion.debut.max(de), portion.fin.min(a));
                if x < y {
                    let place = (debut.colonne + x - de, debut.colonne + y - de);
                    let de_la_ligne = par_ligne.entry(debut.ligne).or_default();
                    de_la_ligne.push((place.0, place.1, &portion.changements));
                }
            }
        }
        let mut morceaux = self.doc.morceaux_des_lignes(par_ligne.keys().copied());
        for (n, morceau) in &mut morceaux {
            let texte = &morceau.texte;
            let unites = |colonnes: usize| {
                let u: usize = texte.chars().take(colonnes).map(char::len_utf16).sum();
                i32::try_from(u).unwrap_or(i32::MAX)
            };
            for &(debut, fin, changements) in &par_ligne[n] {
                for changement in changements {
                    morceau.portions = appliquer(&morceau.portions, unites(debut), unites(fin), changement);
                }
            }
        }
        self.doc.remplacer_morceaux(morceaux);
    }

    /// Le bloc de la ligne du curseur est-il une liste numérotée ?
    pub fn en_numeros(&self) -> bool {
        self.curseur.ligne >= self.debut_du_corps().ligne
            && self
                .doc
                .ligne(self.curseur.ligne)
                .is_some_and(|v| v.genre == GenreLigne::Numero)
    }

    /// « Numérotation » (FR-060, `PageWord.basculerListe`).
    pub fn basculer_numeros(&mut self) {
        let Some((premiere, derniere)) = self.lignes_visees() else {
            return;
        };
        if (premiere..=derniere).all(|n| self.est_atomique(n)) {
            return;
        }
        self.doc.basculer_liste(premiere, derniere, BlockType::Numbered);
        self.modifie_en_gardant_la_selection();
    }

    /// Alignement du bloc de la ligne du curseur (`None` = à gauche).
    pub fn alignement(&self) -> Option<Alignement> {
        self.doc
            .ligne(self.curseur.ligne)
            .and_then(|v| v.bloc.alignement.as_deref().and_then(Alignement::depuis))
    }

    /// Alignement gauche / centre / droite / justifié des lignes visées (FR-060,
    /// `PageWord.aligner`) ; une image sélectionnée s'aligne aussi.
    pub fn aligner(&mut self, alignement: Option<Alignement>) {
        let Some((premiere, derniere)) = self.lignes_visees() else {
            return;
        };
        let avant = self.doc.vers_blocs();
        self.doc.aligner(premiere, derniere, alignement);
        if self.doc.blocs() != avant.as_slice() {
            self.modifie_en_gardant_la_selection();
        }
    }

    /// Tableau de `lignes` × `colonnes` (grille du ruban et de la barre des notes rapides, FR-060,
    /// FR-142) à la ligne du curseur (la sélection est d'abord remplacée) ; rend sa ligne, le
    /// curseur s'y place.
    pub fn inserer_tableau_de(&mut self, lignes: usize, colonnes: usize, entete: bool) -> usize {
        self.supprimer_selection();
        let table = TableData::de_taille(lignes.clamp(1, 10), colonnes.clamp(1, 10), entete);
        let n = self.doc.inserer_tableau(self.curseur, table);
        self.curseur = Position::new(n, 0);
        self.modifie();
        n
    }

    /// Insère une image (FR-063) en bloc IMAGE à légende vide **après le bloc du curseur** ; un
    /// paragraphe vide la suit s'il n'y a pas de bloc modifiable après elle (pour continuer à
    /// écrire dessous). Le curseur va sur ce paragraphe. Rend la ligne de l'image.
    pub fn inserer_image(&mut self, image: ImageRef) -> usize {
        let mut blocs = self.doc.vers_blocs();
        let place = self
            .doc
            .bloc_de_ligne(self.curseur.ligne)
            .map_or(blocs.len(), |(i, _)| i + 1)
            .min(blocs.len());
        blocs.insert(
            place,
            Block {
                id: nouvel_id(),
                genre: BlockType::Image,
                image: Some(image),
                ..Block::default()
            },
        );
        let modifiable =
            |b: &Block| matches!(b.genre, BlockType::Text | BlockType::Bullet | BlockType::Numbered);
        if !blocs.get(place + 1).is_some_and(modifiable) {
            blocs.insert(
                place + 1,
                Block {
                    id: nouvel_id(),
                    ..Block::default()
                },
            );
        }
        self.doc = Document::depuis_blocs(blocs);
        let n = self.ligne_du_bloc(place).unwrap_or(0);
        self.curseur = self.doc.borner(Position::new(n + 1, 0));
        self.modifie();
        n
    }

    /// Première ligne du bloc d'indice `bloc`.
    fn ligne_du_bloc(&self, bloc: usize) -> Option<usize> {
        (0..self.doc.nb_lignes()).find(|&n| self.doc.bloc_de_ligne(n).is_some_and(|(i, _)| i == bloc))
    }

    /// Ligne du bloc d'identifiant `id`.
    pub fn ligne_du_bloc_id(&self, id: &str) -> Option<usize> {
        (0..self.doc.nb_lignes()).find(|&n| self.doc.ligne(n).is_some_and(|v| v.bloc.id == id))
    }

    /// Image de cellule d'identifiant `id` (FR-141) : ligne du tableau, cellule, rang dans la
    /// cellule, référence.
    pub fn image_de_cellule(&self, id: &str) -> Option<(usize, usize, usize, usize, &ImageRef)> {
        (0..self.doc.nb_lignes()).find_map(|n| {
            let t = self.tableau(n)?;
            t.cell_images.iter().find_map(|(cle, liste)| {
                let (l, c) = note36_core::modele::TableData::analyser_cle(cle)?;
                let k = liste.iter().position(|i| i.id == id)?;
                Some((n, l, c, k, &liste[k]))
            })
        })
    }

    /// Ligne de l'image d'identifiant `id`.
    pub fn ligne_de_l_image(&self, id: &str) -> Option<usize> {
        (0..self.doc.nb_lignes()).find(|&n| {
            self.doc
                .ligne(n)
                .is_some_and(|v| v.bloc.image.as_ref().is_some_and(|i| i.id == id))
        })
    }

    /// Modifie la référence de l'image de la ligne `n` (taille, rotation, FR-064) ; vrai si elle
    /// a changé.
    pub fn modifier_image(&mut self, n: usize, f: impl FnOnce(&mut ImageRef)) -> bool {
        let Some((i, _)) = self.doc.bloc_de_ligne(n) else {
            return false;
        };
        let mut blocs = self.doc.vers_blocs();
        let Some(image) = blocs
            .get_mut(i)
            .filter(|b| b.genre == BlockType::Image)
            .and_then(|b| b.image.as_mut())
        else {
            return false;
        };
        let avant = image.clone();
        f(image);
        if *image == avant {
            return false;
        }
        self.doc = Document::depuis_blocs(blocs);
        self.curseur = self.doc.borner(self.curseur);
        self.modifie();
        true
    }

    /// Le fichier de l'image `fichier.id` a été réécrit (rotation, FR-117) : dimensions, type et
    /// `version` de **chaque** référence à cette image suivent le fichier, dans le document et
    /// dans tout l'historique (annuler et rétablir gardent des proportions justes, un bloc
    /// supprimé entre-temps revient à jour). Pas d'étape d'annulation : on n'annule pas un
    /// fichier réécrit. La taille choisie (`largeurPc`, `largeurTelephone`) reste. Rend vrai si
    /// le document affiché a changé.
    pub fn suivre_fichier_image(&mut self, fichier: &ImageRef) -> bool {
        let suivre = |blocs: &mut Vec<Block>| {
            let mut change = false;
            // Images des blocs et des cellules (FR-141).
            let images = blocs.iter_mut().flat_map(|b| {
                b.image.iter_mut().chain(
                    b.table
                        .iter_mut()
                        .flat_map(|t| t.cell_images.values_mut().flatten()),
                )
            });
            for image in images {
                if image.id == fichier.id {
                    let avant = image.clone();
                    image.width = fichier.width;
                    image.height = fichier.height;
                    image.mime.clone_from(&fichier.mime);
                    image.version = fichier.version;
                    change |= *image != avant;
                }
            }
            change
        };
        self.historique.modifier_tous(suivre);
        let mut blocs = self.doc.vers_blocs();
        if !suivre(&mut blocs) {
            return false;
        }
        let releve = self.generation == self.generation_historique;
        self.doc = Document::depuis_blocs(blocs);
        self.curseur = self.doc.borner(self.curseur);
        self.generation += 1;
        if releve {
            // L'historique a suivi lui aussi : l'état courant est déjà ce document.
            self.generation_historique = self.generation;
        }
        true
    }

    /// Ouvre un paragraphe vide juste après la ligne atomique `n` (tableau, image) et y place le
    /// curseur (FR-148 : Entrée à droite d'un tableau, sortie sous un tableau placé en fin de
    /// note ou suivi d'une autre ligne atomique). Faux si `n` n'est pas une ligne atomique.
    pub fn ouvrir_paragraphe_apres(&mut self, n: usize) -> bool {
        if !self.est_atomique(n) {
            return false;
        }
        let Some((i, _)) = self.doc.bloc_de_ligne(n) else {
            return false;
        };
        let mut blocs = self.doc.vers_blocs();
        blocs.insert(i + 1, Block::default());
        self.doc = Document::depuis_blocs(blocs);
        self.ancre = None;
        self.curseur = self.doc.borner(Position::new(n + 1, 0));
        self.modifie();
        true
    }

    /// Retire le tableau de la ligne `n` (toutes ses lignes choisies puis Retour arrière,
    /// FR-148) ; le curseur passe sur la ligne de texte voisine.
    pub fn supprimer_tableau(&mut self, n: usize) -> bool {
        if self.tableau(n).is_none() || !self.doc.retirer_atomique(n) {
            return false;
        }
        self.ancre = None;
        let p = self.borner(Position::new(n, 0));
        self.curseur = self.hors_atomique(p, true);
        self.modifie();
        true
    }

    /// Retire le bloc de l'image de la ligne `n` (menu « Supprimer l'image », FR-064).
    pub fn supprimer_image(&mut self, n: usize) -> bool {
        let Some((i, _)) = self.doc.bloc_de_ligne(n) else {
            return false;
        };
        let mut blocs = self.doc.vers_blocs();
        if blocs.get(i).is_none_or(|b| b.genre != BlockType::Image) {
            return false;
        }
        blocs.remove(i);
        self.doc = Document::depuis_blocs(blocs);
        self.curseur = self.doc.borner(Position::new(n, 0));
        self.modifie();
        true
    }

    /// Insère un tableau tout fait (grille collée hors d'un tableau, FR-062) à la ligne du
    /// curseur ; le curseur va sur le paragraphe qui le suit.
    pub fn inserer_table(&mut self, table: TableData) {
        self.supprimer_selection();
        let n = self.doc.inserer_tableau(self.curseur, table);
        self.curseur = self.doc.borner(Position::new(n + 1, 0));
        self.modifie();
    }

    /// Lignes visées par les boutons de paragraphe : celles de la sélection, sinon la ligne du
    /// curseur (une sélection qui finit en colonne 0 n'inclut pas cette dernière ligne).
    /// Sous un titre simple, la ligne 0 n'en fait jamais partie (`None` s'il ne reste rien).
    fn lignes_visees(&self) -> Option<(usize, usize)> {
        let (premiere, derniere) = match self.selection() {
            Some((a, b)) if b.colonne == 0 && b.ligne > a.ligne => (a.ligne, b.ligne - 1),
            Some((a, b)) => (a.ligne, b.ligne),
            None => (self.curseur.ligne, self.curseur.ligne),
        };
        let premiere = premiere.max(self.debut_du_corps().ligne);
        (premiere <= derniere).then_some((premiere, derniere))
    }

    /// Niveau de titre de la ligne du curseur (1 à 3), `None` pour du texte (et pour le titre
    /// simple d'une note rapide).
    pub fn niveau_titre(&self) -> Option<u8> {
        if self.curseur.ligne < self.debut_du_corps().ligne {
            return None;
        }
        self.doc.niveau_titre_de_ligne(self.curseur.ligne)
    }

    /// « Niveau de titre » : T1, T2, T3 ou Texte (`None`) sur les lignes visées.
    pub fn definir_titre(&mut self, niveau: Option<u8>) {
        let Some((premiere, derniere)) = self.lignes_visees() else {
            return;
        };
        let avant = self.doc.vers_blocs();
        for n in premiere..=derniere {
            self.doc.definir_niveau_titre(n, niveau);
        }
        if self.doc.blocs() != avant.as_slice() {
            let ancre = self.ancre;
            self.modifie();
            self.ancre = ancre;
        }
    }

    /// La ligne du curseur est-elle une ligne à puce ?
    pub fn en_liste(&self) -> bool {
        self.curseur.ligne >= self.debut_du_corps().ligne
            && self
                .doc
                .ligne(self.curseur.ligne)
                .is_some_and(|v| v.genre == GenreLigne::Puce)
    }

    /// « Liste à puces » : bascule les lignes visées entre texte et puces (FR-029).
    pub fn basculer_puces(&mut self) {
        let Some((premiere, derniere)) = self.lignes_visees() else {
            return;
        };
        if (premiere..=derniere).all(|n| self.est_atomique(n)) {
            return;
        }
        self.doc.basculer_liste(premiere, derniere, BlockType::Bullet);
        let ancre = self.ancre;
        self.modifie();
        self.ancre = ancre;
    }

    /// Occurrences de `requete` dans les lignes de texte (FR-042) : (début, fin) en colonnes, dans
    /// l'ordre ; les lignes atomiques (tableaux, images) n'en ont pas ici.
    pub fn occurrences(
        &self,
        requete: &str,
        o: note36_core::remplacement::Options,
    ) -> Vec<(Position, Position)> {
        let mut trouvees = Vec::new();
        for n in 0..self.nb_lignes() {
            let Some((texte, genre)) = self.doc.texte(n) else {
                continue;
            };
            if genre == GenreLigne::Atomique {
                continue;
            }
            let (mut octet, mut colonne) = (0, 0);
            for (a, b) in note36_core::remplacement::occurrences(texte, requete, o) {
                // Compté depuis l'occurrence d'avant : une ligne peut être très longue.
                let debut = colonne + texte[octet..a].chars().count();
                colonne = debut + texte[a..b].chars().count();
                octet = b;
                trouvees.push((Position::new(n, debut), Position::new(n, colonne)));
            }
        }
        trouvees
    }

    /// Sélectionne `a`..`b` (une occurrence trouvée).
    pub fn selectionner_plage(&mut self, a: Position, b: Position) {
        self.selectionner(a, b);
    }

    /// « Tout remplacer » (FR-042) : texte, listes et cellules des tableaux, portions recalées ;
    /// rend le nombre de remplacements. Le curseur reste à sa ligne (bornée).
    pub fn remplacer_tout(
        &mut self,
        requete: &str,
        remplacement: &str,
        o: note36_core::remplacement::Options,
    ) -> usize {
        let mut blocs = self.doc.vers_blocs();
        let n = note36_core::remplacement::remplacer_tout(&mut blocs, requete, remplacement, o);
        if n > 0 {
            self.doc = Document::depuis_blocs(blocs);
            let p = self.borner(Position::new(self.curseur.ligne, 0));
            self.curseur = self.hors_atomique(p, true);
            self.modifie();
        }
        n
    }

    /// Le tableau de la ligne `ligne`, s'il y en a un.
    pub fn tableau(&self, ligne: usize) -> Option<&note36_core::modele::TableData> {
        self.doc.ligne(ligne).and_then(|v| {
            (v.bloc.genre == note36_core::modele::BlockType::Table)
                .then_some(v.bloc.table.as_ref())
                .flatten()
        })
    }

    /// Modifie le tableau de la ligne `ligne` (cellule, ligne, colonne, tri) ; vrai s'il a
    /// changé.
    pub fn modifier_tableau(
        &mut self,
        ligne: usize,
        f: impl FnOnce(&mut note36_core::modele::TableData),
    ) -> bool {
        let Some(table) = self.doc.tableau_mut(ligne) else {
            return false;
        };
        let avant = table.clone();
        f(table);
        let change = *table != avant;
        if change {
            self.modifie();
        }
        change
    }

    /// Ctrl+D (FR-035) : duplique la ligne du curseur, qui passe sur la copie.
    pub fn dupliquer_ligne(&mut self) {
        if let Some(n) = self.doc.dupliquer_ligne(self.curseur.ligne) {
            self.curseur.ligne = n;
            self.modifie();
        }
    }

    /// Ctrl+Maj+L (D-029) : supprime la ligne du curseur ; le curseur va au début de la ligne
    /// qui prend sa place.
    pub fn supprimer_ligne(&mut self) {
        let n = self.curseur.ligne;
        if self.doc.supprimer_ligne(n) {
            let p = self.borner(Position::new(n, 0));
            self.curseur = self.hors_atomique(p, true);
            self.modifie();
        }
    }

    /// Alt+↑ / Alt+↓ (FR-035) : la ligne du curseur monte ou descend, le curseur la suit.
    pub fn deplacer_ligne(&mut self, haut: bool) {
        if let Some(n) = self.doc.deplacer_ligne(self.curseur.ligne, haut) {
            self.curseur = self.borner(Position::new(n, self.curseur.colonne));
            self.modifie();
        }
    }

    /// « Lien » (D-003) : l'adresse en clair au curseur ; avec une sélection, `sélection
    /// (adresse)` — la sélection et sa mise en forme restent, l'adresse est ajoutée après.
    pub fn inserer_lien(&mut self, adresse: &str) {
        let adresse = adresse_de_lien(adresse);
        if adresse.is_empty() {
            return;
        }
        match self.selection() {
            Some((_, b)) => {
                self.ancre = None;
                self.curseur = self.hors_atomique(b, false);
                self.inserer(&format!(" ({adresse})"));
            }
            None => self.inserer(&adresse),
        }
    }

    /// Clic dans la marge des numéros : sélectionne la ligne entière, retour à la ligne compris
    /// (Notepad++) ; avec `etendre`, prolonge la sélection jusqu'à cette ligne.
    pub fn selectionner_ligne(&mut self, ligne: usize, etendre: bool) {
        let ligne = ligne.min(self.nb_lignes() - 1);
        let fin = if ligne + 1 < self.nb_lignes() {
            Position::new(ligne + 1, 0)
        } else {
            Position::new(ligne, self.longueur(ligne))
        };
        if etendre && self.ancre.is_some() {
            // Jusqu'au début de la ligne suivante, même atomique (elle n'est pas prise).
            self.curseur = self.borner(fin);
        } else {
            self.selectionner(Position::new(ligne, 0), fin);
        }
    }
}

#[cfg(test)]
mod tests_grandes_notes;

#[cfg(test)]
mod tests {
    use super::*;
    use note36_core::modele::Block;

    fn edition(textes: &[(&str, BlockType)]) -> Edition {
        let blocs = textes
            .iter()
            .map(|(t, g)| Block {
                text: (*t).to_owned(),
                genre: g.clone(),
                ..Block::default()
            })
            .collect();
        Edition::new(Document::depuis_blocs(blocs))
    }

    fn lignes(e: &Edition) -> Vec<String> {
        (0..e.nb_lignes())
            .map(|n| e.doc.texte(n).map_or(String::new(), |(t, _)| t.to_owned()))
            .collect()
    }

    #[test]
    fn taper_dans_un_document_vide() {
        let mut e = Edition::new(Document::depuis_blocs(Vec::new()));
        assert_eq!(e.nb_lignes(), 1);
        e.inserer("Été ");
        e.inserer("😀");
        assert_eq!(lignes(&e), ["Été 😀"]);
        assert_eq!(e.curseur, Position::new(0, 5));
        assert!(e.generation > 0);
    }

    #[test]
    fn coller_normalise_les_fins_de_ligne() {
        let mut e = Edition::new(Document::depuis_blocs(Vec::new()));
        e.inserer("un\r\ndeux\rtrois\nquatre");
        assert_eq!(lignes(&e), ["un", "deux", "trois", "quatre"]);
        assert_eq!(e.curseur, Position::new(3, 6));
        assert_eq!(normaliser_fins_de_ligne("a\r\n\r\nb"), "a\n\nb");
    }

    #[test]
    fn coller_plusieurs_lignes_dans_une_liste_cree_des_elements() {
        let mut e = edition(&[("a", BlockType::Bullet)]);
        e.aller(Position::new(0, 1), false);
        e.inserer("\nb\nc");
        assert_eq!(lignes(&e), ["a", "b", "c"]);
        assert_eq!(e.doc.blocs().len(), 1);
    }

    #[test]
    fn taper_remplace_la_selection() {
        let mut e = edition(&[("bonjour le monde", BlockType::Text)]);
        e.aller(Position::new(0, 8), false);
        e.aller(Position::new(0, 10), true);
        assert_eq!(e.texte_selection(), "le");
        e.inserer("ô");
        assert_eq!(lignes(&e), ["bonjour ô monde"]);
        assert!(e.selection().is_none());
    }

    #[test]
    fn entree_retour_arriere_et_suppr() {
        let mut e = edition(&[("abcd", BlockType::Text)]);
        e.aller(Position::new(0, 2), false);
        e.entree();
        assert_eq!(lignes(&e), ["ab", "cd"]);
        assert_eq!(e.curseur, Position::new(1, 0));
        e.retour_arriere();
        assert_eq!(lignes(&e), ["abcd"]);
        e.supprimer_apres();
        assert_eq!(lignes(&e), ["abd"]);
        e.fin(false, false);
        e.supprimer_apres();
        assert_eq!(lignes(&e), ["abd"], "Suppr en fin de document ne fait rien");
    }

    #[test]
    fn suppr_en_fin_de_ligne_joint_la_suivante() {
        let mut e = edition(&[("un\ndeux", BlockType::Text)]);
        e.aller(Position::new(0, 2), false);
        e.supprimer_apres();
        assert_eq!(lignes(&e), ["undeux"]);
    }

    #[test]
    fn selection_sur_plusieurs_lignes_copier_couper() {
        let mut e = edition(&[("un\ndeux\ntrois", BlockType::Text)]);
        e.aller(Position::new(0, 1), false);
        e.aller(Position::new(2, 2), true);
        assert_eq!(e.texte_selection(), "n\ndeux\ntr");
        assert_eq!(e.couper().as_deref(), Some("n\ndeux\ntr"));
        assert_eq!(lignes(&e), ["uois"]);
        e.tout_selectionner();
        assert_eq!(e.texte_selection(), "uois");
    }

    #[test]
    fn fleches_et_mots() {
        let mut e = edition(&[("un deux, trois\nfin", BlockType::Text)]);
        e.droite(false, true);
        assert_eq!(e.curseur, Position::new(0, 2));
        e.droite(false, true);
        assert_eq!(e.curseur, Position::new(0, 7));
        e.gauche(false, true);
        assert_eq!(e.curseur, Position::new(0, 3));
        e.fin(false, false);
        e.droite(false, false);
        assert_eq!(e.curseur, Position::new(1, 0));
        e.gauche(false, false);
        assert_eq!(e.curseur, Position::new(0, 14));
        e.fin(true, true);
        assert_eq!(e.texte_selection(), "\nfin");
        // Sans Maj, la flèche gauche ramène au début de la sélection.
        e.gauche(false, false);
        assert_eq!(e.curseur, Position::new(0, 14));
        e.debut(false, true);
        assert_eq!(e.curseur, Position::default());
    }

    #[test]
    fn lignes_atomiques() {
        let blocs = vec![
            Block {
                text: "avant".to_owned(),
                ..Block::default()
            },
            Block {
                genre: BlockType::Table,
                table: Some(Default::default()),
                ..Block::default()
            },
        ];
        let e = Edition::new(Document::depuis_blocs(blocs));
        assert!(e.est_atomique(1));
        assert_eq!(e.longueur(1), 0);
        assert!(!e.est_atomique(0));
    }

    #[test]
    fn double_clic_et_clic_dans_la_marge() {
        let mut e = edition(&[("été 2026, ok\nfin", BlockType::Text)]);
        e.selectionner_mot(Position::new(0, 1));
        assert_eq!(e.texte_selection(), "été");
        e.selectionner_mot(Position::new(0, 3));
        assert_eq!(e.texte_selection(), "été", "juste après le mot : encore le mot");
        e.selectionner_mot(Position::new(0, 8));
        assert_eq!(e.texte_selection(), "2026");
        e.selectionner_mot(Position::new(0, 9));
        assert_eq!(e.texte_selection(), " ", "hors d'un mot : le seul caractère");
        e.selectionner_ligne(0, false);
        assert_eq!(e.texte_selection(), "été 2026, ok\n");
        e.selectionner_ligne(1, false);
        assert_eq!(e.texte_selection(), "fin");
        e.selectionner_ligne(0, false);
        e.selectionner_ligne(1, true);
        assert_eq!(e.texte_selection(), "été 2026, ok\nfin");
    }

    /// « avant », un tableau 2 × 2, une image, « après ».
    fn avec_atomiques() -> Edition {
        let mut tableau = TableData::de_taille(2, 2, true);
        tableau.rows = vec![
            vec!["Fruit".into(), "Prix".into()],
            vec!["Poire\tmûre".into(), "2 €".into()],
        ];
        let blocs = vec![
            Block {
                text: "avant".into(),
                ..Block::default()
            },
            Block {
                genre: BlockType::Table,
                table: Some(tableau),
                ..Block::default()
            },
            Block {
                genre: BlockType::Image,
                image: Some(ImageRef::nouvelle("img-1", "clé")),
                ..Block::default()
            },
            Block {
                text: "après".into(),
                ..Block::default()
            },
        ];
        Edition::new(Document::depuis_blocs(blocs))
    }

    #[test]
    fn le_curseur_saute_les_lignes_atomiques() {
        let mut e = avec_atomiques();
        e.aller(Position::new(0, 5), false);
        e.droite(false, false);
        assert_eq!(
            e.curseur,
            Position::new(3, 0),
            "vers l'avant : début de « après »"
        );
        e.gauche(false, false);
        assert_eq!(
            e.curseur,
            Position::new(0, 5),
            "vers l'arrière : fin de « avant »"
        );
        // Un clic sur l'image : la ligne éditable suivante.
        e.aller(Position::new(2, 0), false);
        assert_eq!(e.curseur, Position::new(3, 0));
        // Rien d'éditable après : on revient avant.
        let mut seul = Edition::new(Document::depuis_blocs(vec![
            Block {
                text: "x".into(),
                ..Block::default()
            },
            Block {
                genre: BlockType::Inconnu("FORMULE".into()),
                ..Block::default()
            },
        ]));
        seul.aller(Position::new(1, 0), false);
        assert_eq!(seul.curseur, Position::new(0, 1));
        // Taper dans « après » ne touche ni au tableau ni à l'image.
        let blocs = e.doc.vers_blocs();
        e.inserer("et ");
        let apres = e.doc.vers_blocs();
        assert_eq!(&apres[..3], &blocs[..3]);
        assert_eq!(apres[3].text, "et après");
    }

    #[test]
    fn retour_arriere_apres_une_image_ne_s_y_pose_pas() {
        let mut e = avec_atomiques();
        e.aller(Position::new(3, 0), false);
        e.selectionner_ligne(3, false);
        e.retour_arriere();
        assert_eq!(lignes(&e)[3], "");
        // Le paragraphe vide après l'image disparaît : le curseur va en fin de « avant ».
        e.retour_arriere();
        assert_eq!(e.nb_lignes(), 3);
        assert!(!e.est_atomique(e.curseur.ligne));
        assert_eq!(e.curseur, Position::new(0, 5));
    }

    #[test]
    fn copier_un_tableau_donne_son_tsv() {
        let mut e = avec_atomiques();
        e.selectionner_ligne(0, false);
        e.selectionner_ligne(1, true);
        let copie = e.copie();
        assert_eq!(copie.texte, "avant\nFruit\tPrix\nPoire mûre\t2 €\n");
        assert!(copie.images.is_empty());
        // Sélection vers le haut à travers le tableau et l'image : le tableau en TSV, l'image
        // à part.
        e.aller(Position::new(3, 0), false);
        e.aller(Position::new(0, 2), true);
        assert_eq!(e.copie().texte, "ant\nFruit\tPrix\nPoire mûre\t2 €\n\n");
        assert_eq!(e.copie().images.len(), 1);
        // Sans ligne atomique : le texte seul.
        e.aller(Position::new(0, 2), false);
        e.aller(Position::new(0, 5), true);
        assert_eq!(e.copie().texte, "ant");
    }

    #[test]
    fn selection_qui_finit_sur_un_tableau_le_copie() {
        let mut e = avec_atomiques();
        // Maj+↓ depuis « avant » : le tableau est pris en entier.
        e.aller(Position::new(0, 0), false);
        e.aller(Position::new(1, 0), true);
        assert_eq!(e.curseur, Position::new(2, 0));
        assert_eq!(e.copie().texte, "avant\nFruit\tPrix\nPoire mûre\t2 €\n");
        assert!(e.selection_atomique(), "couper reste refusé");
        // Tableau en dernière ligne : la sélection qui y finit le prend aussi.
        let mut tableau = TableData::de_taille(1, 2, false);
        tableau.rows[0] = vec!["a".into(), "b".into()];
        let mut e = Edition::new(Document::depuis_blocs(vec![
            Block {
                text: "titre".into(),
                ..Block::default()
            },
            Block {
                genre: BlockType::Table,
                table: Some(tableau),
                ..Block::default()
            },
        ]));
        e.aller(Position::new(0, 2), false);
        e.aller(Position::new(1, 0), true);
        assert_eq!(e.curseur, Position::new(1, 0));
        assert_eq!(e.copie().texte, "tre\na\tb");
    }

    #[test]
    fn copier_une_image_seule_la_donne_comme_image() {
        let mut e = avec_atomiques();
        e.selectionner_ligne(2, false);
        let copie = e.copie();
        assert_eq!(copie.image_seule().map(|i| i.id.as_str()), Some("img-1"));
        e.selectionner_ligne(1, false);
        e.selectionner_ligne(2, true);
        assert_eq!(
            e.copie().image_seule(),
            None,
            "tableau + image : pas une image seule"
        );
    }

    #[test]
    fn couper_une_ligne_atomique_est_refuse() {
        let mut e = avec_atomiques();
        let avant = e.doc.vers_blocs();
        let generation = e.generation;
        e.selectionner_ligne(1, false);
        assert_eq!(e.couper(), None);
        e.selectionner_ligne(0, false);
        e.selectionner_ligne(2, true);
        assert_eq!(e.couper(), None);
        assert_eq!(e.doc.vers_blocs(), avant, "rien n'est supprimé");
        assert_eq!(e.generation, generation);
        // Du texte seul se coupe toujours, même juste avant le tableau.
        e.aller(Position::new(0, 0), false);
        e.aller(Position::new(0, 5), true);
        assert_eq!(e.couper().as_deref(), Some("avant"));
    }

    // --- FR-034 : mise en forme minimale ---

    #[test]
    fn gras_sur_la_selection_puis_retire() {
        let mut e = edition(&[("Été chaud ici", BlockType::Text)]);
        e.aller(Position::new(0, 0), false);
        e.aller(Position::new(0, 9), true);
        assert!(!e.porte(Attribut::Gras));
        assert!(e.basculer(Attribut::Gras));
        assert!(e.porte(Attribut::Gras), "bouton enfoncé");
        assert_eq!(
            e.selection(),
            Some((Position::new(0, 0), Position::new(0, 9))),
            "sélection gardée"
        );
        let s = &e.doc.blocs()[0].spans;
        assert_eq!((s[0].start, s[0].end, s[0].bold), (0, 9, true));
        // Sélection plus large, seulement en partie en gras : tout devient gras.
        e.tout_selectionner();
        assert!(!e.porte(Attribut::Gras));
        e.basculer(Attribut::Gras);
        assert!(e.porte(Attribut::Gras));
        // Entièrement en gras : retiré.
        e.basculer(Attribut::Gras);
        assert!(e.doc.blocs()[0].spans.is_empty());
    }

    #[test]
    fn sans_selection_le_mot_sous_le_curseur() {
        let mut e = edition(&[("pain  lait", BlockType::Text)]);
        e.aller(Position::new(0, 2), false);
        assert!(e.basculer(Attribut::Italique));
        let s = &e.doc.blocs()[0].spans;
        assert_eq!((s[0].start, s[0].end, s[0].italic), (0, 4, true));
        assert!(e.porte(Attribut::Italique));
        // Au bout du mot (le curseur le touche) : le même mot.
        e.aller(Position::new(0, 4), false);
        assert!(e.porte(Attribut::Italique));
        // Entre deux espaces : rien sous le curseur → sans effet.
        e.aller(Position::new(0, 5), false);
        let generation = e.generation;
        assert!(!e.basculer(Attribut::Barre));
        assert_eq!(e.generation, generation);
        assert!(!e.porte(Attribut::Barre));
    }

    #[test]
    fn titres_et_puces_sur_les_lignes_visees() {
        let mut e = edition(&[("Courses\npain\nlait", BlockType::Text)]);
        e.aller(Position::new(0, 3), false);
        e.definir_titre(Some(1));
        assert_eq!(e.niveau_titre(), Some(1));
        let titre = &e.doc.blocs()[0];
        assert_eq!(titre.text, "Courses");
        assert_eq!(titre.spans[0].taille_pt, Some(20));
        e.definir_titre(None);
        assert_eq!(e.niveau_titre(), None);
        // Puces sur « pain » et « lait » (sélection qui finit en colonne 0 de la ligne d'après
        // exclue : ici elle finit dans « lait »).
        e.aller(Position::new(1, 1), false);
        e.aller(Position::new(2, 2), true);
        e.basculer_puces();
        assert_eq!(e.doc.ligne(1).map(|v| v.genre), Some(GenreLigne::Puce));
        assert_eq!(e.doc.ligne(2).map(|v| v.genre), Some(GenreLigne::Puce));
        assert_eq!(e.doc.ligne(0).map(|v| v.genre), Some(GenreLigne::Texte));
        e.aller(Position::new(1, 0), false);
        assert!(e.en_liste());
        e.basculer_puces();
        assert!(!e.en_liste());
        assert_eq!(e.nb_lignes(), 3);
    }

    #[test]
    fn mise_en_forme_impossible_sur_une_ligne_atomique() {
        let mut e = avec_atomiques();
        e.selectionner_ligne(1, false);
        assert!(!e.mise_en_forme_possible());
        e.aller(Position::new(0, 1), false);
        assert!(e.mise_en_forme_possible());
    }

    #[test]
    fn lien_en_clair_et_apres_la_selection() {
        assert_eq!(adresse_de_lien("  exemple.fr "), "https://exemple.fr");
        assert_eq!(adresse_de_lien("www.exemple.fr"), "www.exemple.fr");
        assert_eq!(adresse_de_lien("HTTP://a.fr"), "HTTP://a.fr");
        assert_eq!(adresse_de_lien("marie@exemple.fr"), "marie@exemple.fr");
        assert_eq!(adresse_de_lien("   "), "");
        let mut e = edition(&[("Voir le site demain", BlockType::Text)]);
        e.aller(Position::new(0, 5), false);
        e.aller(Position::new(0, 12), true);
        e.basculer(Attribut::Gras);
        e.inserer_lien("exemple.fr");
        assert_eq!(lignes(&e), ["Voir le site (https://exemple.fr) demain"]);
        // Le texte sélectionné garde son gras (la suite tapée au bout d'une portion la prolonge,
        // comme toute frappe : règle `decaler` d'Android).
        let s = &e.doc.blocs()[0].spans;
        assert_eq!(s[0].start, 5);
        assert!(s[0].end >= 12 && s[0].bold);
        // Sans sélection : l'adresse au curseur.
        let mut e = edition(&[("a ", BlockType::Text)]);
        e.aller(Position::new(0, 2), false);
        e.inserer_lien("https://b.fr");
        assert_eq!(lignes(&e), ["a https://b.fr"]);
        e.inserer_lien("  ");
        assert_eq!(lignes(&e), ["a https://b.fr"]);
    }

    #[test]
    fn copier_rend_puces_et_numeros_en_texte_brut() {
        let mut e = edition(&[
            ("titre", BlockType::Text),
            ("pain\nlait", BlockType::Bullet),
            ("un\ndeux", BlockType::Numbered),
        ]);
        e.tout_selectionner();
        assert_eq!(e.texte_selection(), "titre\n• pain\n• lait\n1. un\n2. deux");
        // Depuis le milieu d'une ligne à puce : pas de puce.
        e.aller(Position::new(1, 2), false);
        e.aller(Position::new(2, 4), true);
        assert_eq!(e.texte_selection(), "in\n• lait");
    }
}
