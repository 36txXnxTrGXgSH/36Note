//! Document d'édition des notes rapides : projection exacte entre les blocs d'une note
//! (modèle Android) et la suite de lignes qu'édite le mode rapide, façon Bloc-notes.
//!
//! - un bloc `TEXT` donne une ligne par segment de son texte coupé sur `\n` ;
//! - un bloc `BULLET` ou `NUMBERED` donne une ligne par élément, marquée « puce » ou « numéro »
//!   (le préfixe n'est jamais dans le texte) ;
//! - un bloc `TABLE`, `IMAGE` ou de type inconnu donne **une** ligne atomique, jamais modifiée
//!   ni supprimée par l'édition de texte (cahier des charges, § 1.2).
//!
//! Les blocs restent la seule vérité : le document ne fait que les indexer. Sans modification,
//! [`Document::vers_blocs`] rend donc des blocs identiques à ceux reçus. Les opérations
//! d'édition touchent le moins de blocs possible ; les portions du bloc touché suivent le texte
//! ([`styles::decaler`]), les autres blocs ne changent pas.
//!
//! Références Android : `data/PageWord.kt` (`lignes`, `assembler`, `couper`, `basculerListe`,
//! `fusionnerAvecPrecedent`, `premiersNumeros`) et `data/TextStyles.kt`.
//!
//! Positions : une [`Position`] compte la colonne en **caractères** (ce que voit l'éditeur) ;
//! une [`PositionBloc`] compte en **unités UTF-16** dans le texte du bloc (comme les
//! `StyleSpan`, D-015).

use crate::modele::{
    Alignement, Block, BlockType, STYLE_CODE, StyleSpan, TableData, longueur_utf16, nouvel_id,
};
use crate::styles::{self, Attribut, Changement};

/// Nature d'une ligne du document.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GenreLigne {
    /// Ligne d'un paragraphe (`TEXT`).
    Texte,
    /// Élément d'une liste à puces (`BULLET`).
    Puce,
    /// Élément d'une liste numérotée (`NUMBERED`).
    Numero,
    /// Tableau, image ou bloc inconnu : une ligne qu'on ne modifie pas.
    Atomique,
}

/// Genre des lignes d'un bloc.
pub fn genre_du_bloc(bloc: &Block) -> GenreLigne {
    match bloc.genre {
        BlockType::Text => GenreLigne::Texte,
        BlockType::Bullet => GenreLigne::Puce,
        BlockType::Numbered => GenreLigne::Numero,
        BlockType::Table | BlockType::Image | BlockType::Inconnu(_) => GenreLigne::Atomique,
    }
}

fn est_atomique(bloc: &Block) -> bool {
    genre_du_bloc(bloc) == GenreLigne::Atomique
}

/// Position dans le document : numéro de ligne (0…) et colonne en caractères.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Position {
    pub ligne: usize,
    pub colonne: usize,
}

impl Position {
    /// Raccourci de construction.
    pub fn new(ligne: usize, colonne: usize) -> Self {
        Position { ligne, colonne }
    }
}

/// Position dans un bloc : identifiant et indice UTF-16 dans son texte.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PositionBloc {
    pub bloc_id: String,
    pub indice: usize,
}

/// Ce que l'éditeur affiche pour une ligne.
#[derive(Debug, Clone, PartialEq)]
pub struct LigneVue<'a> {
    pub genre: GenreLigne,
    /// Texte de la ligne, sans `\n` ; vide pour une ligne atomique.
    pub texte: &'a str,
    /// Numéro affiché d'un élément de liste numérotée (numérotation continue d'une liste à la
    /// suivante, comme `PageWord.premiersNumeros`).
    pub numero: Option<usize>,
    /// Bloc qui porte la ligne.
    pub bloc: &'a Block,
    /// Rang de la ligne dans son bloc.
    pub ligne_du_bloc: usize,
    /// Portions de la ligne, ramenées à son début (unités UTF-16).
    pub portions: Vec<StyleSpan>,
}

/// Niveaux de titre (D-002) : gras et taille en points sur tout le paragraphe.
pub const TAILLES_TITRE: [i32; 3] = [20, 16, 14];

/// Niveau de titre d'un bloc (1, 2 ou 3), ou `None` : un bloc `TEXT` non vide dont tout le texte
/// est en gras et porte une seule et même taille de [`TAILLES_TITRE`].
pub fn niveau_titre(bloc: &Block) -> Option<u8> {
    if bloc.genre != BlockType::Text {
        return None;
    }
    let longueur = i32::try_from(longueur_utf16(&bloc.text)).ok()?;
    if longueur == 0 || !styles::entierement_en(&bloc.spans, 0, longueur, Attribut::Gras) {
        return None;
    }
    // Toutes les positions doivent être couvertes par une même taille de titre.
    let mut triees: Vec<&StyleSpan> = bloc
        .spans
        .iter()
        .filter(|s| s.end > 0 && s.start < longueur)
        .collect();
    triees.sort_by_key(|s| s.start);
    let taille = triees.first()?.taille_pt?;
    let mut couvert = 0;
    for span in triees {
        if span.taille_pt != Some(taille) || span.start > couvert {
            return None;
        }
        couvert = couvert.max(span.end);
    }
    if couvert < longueur {
        return None;
    }
    let rang = TAILLES_TITRE.iter().position(|t| *t == taille)?;
    u8::try_from(rang + 1).ok()
}

/// Premier numéro de chaque bloc : la numérotation continue d'une liste numérotée à la suivante
/// (`PageWord.premiersNumeros`) ; une ligne vide compte pour un élément. 1 pour les autres blocs.
pub fn premiers_numeros(blocs: &[Block]) -> Vec<usize> {
    let mut compteur = 0;
    blocs
        .iter()
        .map(|bloc| {
            if bloc.genre == BlockType::Numbered {
                let premier = compteur + 1;
                compteur += bloc.text.matches('\n').count() + 1;
                premier
            } else {
                1
            }
        })
        .collect()
}

/// Index des lignes d'un bloc : début de chaque ligne (octet, unité UTF-16) et longueur UTF-16.
#[derive(Debug, Clone, Default)]
struct IndexBloc {
    debuts: Vec<(usize, usize)>,
    longueur16: usize,
}

fn indexer(bloc: &Block) -> IndexBloc {
    if est_atomique(bloc) {
        return IndexBloc {
            debuts: vec![(0, 0)],
            longueur16: 0,
        };
    }
    let mut debuts = vec![(0, 0)];
    let mut unites = 0;
    for (octet, c) in bloc.text.char_indices() {
        unites += c.len_utf16();
        if c == '\n' {
            debuts.push((octet + 1, unites));
        }
    }
    IndexBloc {
        debuts,
        longueur16: unites,
    }
}

/// Emplacement résolu d'une position : bloc, ligne du bloc, octet et unité UTF-16 dans le bloc.
#[derive(Debug, Clone, Copy)]
struct Lieu {
    bloc: usize,
    ligne_du_bloc: usize,
    octet: usize,
    unite: usize,
}

/// Une ligne d'un bloc, avec ses portions dans son propre repère (`PageWord.Ligne`).
#[derive(Debug, Clone, PartialEq)]
pub struct Morceau {
    pub texte: String,
    pub portions: Vec<StyleSpan>,
}

/// Lignes d'un bloc de texte ou de liste (`PageWord.lignes`).
pub(crate) fn morceaux(bloc: &Block) -> Vec<Morceau> {
    let mut debut = 0usize;
    bloc.text
        .split('\n')
        .map(|texte| {
            let longueur = longueur_utf16(texte);
            let morceau = Morceau {
                texte: texte.to_owned(),
                portions: portions_entre(&bloc.spans, debut, debut + longueur),
            };
            debut += longueur + 1;
            morceau
        })
        .collect()
}

/// Portions comprises entre `debut` et `fin`, ramenées au repère de cet intervalle
/// (`PageWord.portionsEntre`).
fn portions_entre(spans: &[StyleSpan], debut: usize, fin: usize) -> Vec<StyleSpan> {
    let (debut, fin) = (en_i32(debut), en_i32(fin));
    spans
        .iter()
        .filter_map(|s| {
            let de = s.start.max(debut);
            let a = s.end.min(fin);
            (a > de).then(|| StyleSpan {
                start: de - debut,
                end: a - debut,
                ..s.clone()
            })
        })
        .collect()
}

/// Recolle des lignes en un bloc (`PageWord.assembler`).
pub(crate) fn assembler(mut modele: Block, lignes: &[Morceau]) -> Block {
    let mut texte = String::new();
    let mut portions = Vec::new();
    let mut decalage = 0;
    for (i, ligne) in lignes.iter().enumerate() {
        if i > 0 {
            texte.push('\n');
            decalage += 1;
        }
        let d = en_i32(decalage);
        portions.extend(ligne.portions.iter().map(|p| StyleSpan {
            start: p.start + d,
            end: p.end + d,
            ..p.clone()
        }));
        texte.push_str(&ligne.texte);
        decalage += longueur_utf16(&ligne.texte);
    }
    modele.text = texte;
    modele.spans = styles::normaliser(portions);
    modele
}

/// Coupe un bloc avant sa ligne `k` (`PageWord.couper`) ; une moitié vide est `None`. La seconde
/// moitié reçoit un nouvel identifiant, le type, l'alignement et le style de paragraphe du bloc
/// (D-061).
///
/// Champs inconnus (D-040) : la première moitié est le bloc d'origine raccourci et garde les
/// siens ; la seconde est un bloc neuf qui n'en a pas. Les portions gardent chacune les leurs de
/// part et d'autre (vecteur commun `tests/vecteurs/communs/portions-inconnus.json`).
pub fn couper(bloc: Block, k: usize) -> (Option<Block>, Option<Block>) {
    let toutes = morceaux(&bloc);
    if k == 0 {
        return (None, Some(bloc));
    }
    if k >= toutes.len() {
        return (Some(bloc), None);
    }
    let suite = Block {
        genre: bloc.genre.clone(),
        alignement: bloc.alignement.clone(),
        // Le style de paragraphe (chapeau, bloc de code, D-061) suit, comme l'alignement.
        style: bloc.style.clone(),
        ..Block::default()
    };
    let (avant, apres) = toutes.split_at(k);
    (Some(assembler(bloc, avant)), Some(assembler(suite, apres)))
}

fn en_i32(v: usize) -> i32 {
    i32::try_from(v).unwrap_or(i32::MAX)
}

/// Une note rapide vue comme une suite de lignes.
#[derive(Debug, Clone, Default)]
pub struct Document {
    blocs: Vec<Block>,
    index: Vec<IndexBloc>,
    /// Numéro de la première ligne de chaque bloc.
    premieres: Vec<usize>,
    total: usize,
}

impl Document {
    /// Projette les blocs d'une note en lignes.
    pub fn depuis_blocs(blocs: Vec<Block>) -> Self {
        let mut document = Document {
            blocs,
            ..Default::default()
        };
        document.reindexer();
        document
    }

    /// Blocs actuels (copie) : identiques à ceux reçus tant que rien n'a été modifié.
    pub fn vers_blocs(&self) -> Vec<Block> {
        self.blocs.clone()
    }

    /// Blocs actuels.
    pub fn blocs(&self) -> &[Block] {
        &self.blocs
    }

    /// Rend les blocs sans les copier.
    pub fn en_blocs(self) -> Vec<Block> {
        self.blocs
    }

    /// Nombre de lignes.
    pub fn nb_lignes(&self) -> usize {
        self.total
    }

    fn reindexer(&mut self) {
        self.index = self.blocs.iter().map(indexer).collect();
        self.recompter();
    }

    fn reindexer_bloc(&mut self, i: usize) {
        if let Some(bloc) = self.blocs.get(i) {
            self.index[i] = indexer(bloc);
            self.recompter();
        }
    }

    fn recompter(&mut self) {
        self.premieres.clear();
        let mut total = 0;
        for index in &self.index {
            self.premieres.push(total);
            total += index.debuts.len();
        }
        self.total = total;
    }

    /// Bloc et rang dans le bloc d'une ligne.
    fn situer(&self, ligne: usize) -> Option<(usize, usize)> {
        if ligne >= self.total {
            return None;
        }
        let i = self.premieres.partition_point(|&p| p <= ligne).checked_sub(1)?;
        Some((i, ligne - self.premieres[i]))
    }

    /// Début et fin (octet, unité UTF-16) d'une ligne d'un bloc, sans le `\n`.
    fn bornes(&self, i: usize, k: usize) -> ((usize, usize), (usize, usize)) {
        let index = &self.index[i];
        let debut = index.debuts[k];
        let fin = match index.debuts.get(k + 1) {
            Some(&(octet, unite)) => (octet - 1, unite - 1),
            None => (self.blocs[i].text.len(), index.longueur16),
        };
        (debut, fin)
    }

    fn texte_ligne(&self, i: usize, k: usize) -> &str {
        if est_atomique(&self.blocs[i]) {
            return "";
        }
        let ((debut, _), (fin, _)) = self.bornes(i, k);
        &self.blocs[i].text[debut..fin]
    }

    /// Résout une position (ramenée dans le document) ; `None` si le document est vide.
    fn localiser(&self, position: Position) -> Option<Lieu> {
        let ligne = position.ligne.min(self.total.checked_sub(1)?);
        let colonne = if ligne < position.ligne {
            usize::MAX
        } else {
            position.colonne
        };
        let (i, k) = self.situer(ligne)?;
        if est_atomique(&self.blocs[i]) {
            return Some(Lieu {
                bloc: i,
                ligne_du_bloc: k,
                octet: 0,
                unite: 0,
            });
        }
        let ((debut_octet, debut_unite), _) = self.bornes(i, k);
        let mut octet = debut_octet;
        let mut unite = debut_unite;
        for c in self.texte_ligne(i, k).chars().take(colonne) {
            octet += c.len_utf8();
            unite += c.len_utf16();
        }
        Some(Lieu {
            bloc: i,
            ligne_du_bloc: k,
            octet,
            unite,
        })
    }

    /// Position ramenée dans le document (ligne existante, colonne dans la ligne).
    pub fn borner(&self, position: Position) -> Position {
        match self.localiser(position) {
            Some(lieu) => {
                let ligne = self.premieres[lieu.bloc] + lieu.ligne_du_bloc;
                let ((debut, _), _) = self.bornes(lieu.bloc, lieu.ligne_du_bloc);
                let colonne = if est_atomique(&self.blocs[lieu.bloc]) {
                    0
                } else {
                    self.blocs[lieu.bloc].text[debut..lieu.octet].chars().count()
                };
                Position { ligne, colonne }
            }
            None => Position::default(),
        }
    }

    /// Texte et genre de la ligne `n`, sans calcul de portions ni de numéro (accès rapide pour
    /// mesurer ou parcourir beaucoup de lignes).
    pub fn texte(&self, n: usize) -> Option<(&str, GenreLigne)> {
        let (i, k) = self.situer(n)?;
        Some((self.texte_ligne(i, k), genre_du_bloc(&self.blocs[i])))
    }

    /// Numéro affiché du premier élément de chaque bloc (voir [`premiers_numeros`]).
    pub fn premiers_numeros(&self) -> Vec<usize> {
        premiers_numeros(&self.blocs)
    }

    /// Bloc et rang dans ce bloc de la ligne `n`.
    pub fn bloc_de_ligne(&self, n: usize) -> Option<(usize, usize)> {
        self.situer(n)
    }

    /// Ligne `n` telle que l'éditeur l'affiche.
    pub fn ligne(&self, n: usize) -> Option<LigneVue<'_>> {
        let (i, k) = self.situer(n)?;
        let bloc = &self.blocs[i];
        let genre = genre_du_bloc(bloc);
        let numero = (genre == GenreLigne::Numero).then(|| self.premier_numero(i) + k);
        let portions = if genre == GenreLigne::Atomique {
            Vec::new()
        } else {
            let ((_, debut), (_, fin)) = self.bornes(i, k);
            portions_entre(&bloc.spans, debut, fin)
        };
        Some(LigneVue {
            genre,
            texte: self.texte_ligne(i, k),
            numero,
            bloc,
            ligne_du_bloc: k,
            portions,
        })
    }

    fn premier_numero(&self, i: usize) -> usize {
        let mut compteur = 0;
        for bloc in self.blocs[..i].iter().filter(|b| b.genre == BlockType::Numbered) {
            compteur += bloc.text.matches('\n').count() + 1;
        }
        compteur + 1
    }

    /// Position dans le bloc correspondant à une position du document.
    pub fn vers_bloc(&self, position: Position) -> Option<PositionBloc> {
        let lieu = self.localiser(position)?;
        Some(PositionBloc {
            bloc_id: self.blocs[lieu.bloc].id.clone(),
            indice: lieu.unite,
        })
    }

    /// Position du document correspondant à une position dans un bloc. Un indice au milieu d'un
    /// émoji est ramené au début du caractère ; au-delà du texte, à la fin.
    pub fn depuis_bloc(&self, position: &PositionBloc) -> Option<Position> {
        let i = self.blocs.iter().position(|b| b.id == position.bloc_id)?;
        let premiere = self.premieres[i];
        if est_atomique(&self.blocs[i]) {
            return Some(Position::new(premiere, 0));
        }
        let index = &self.index[i];
        let indice = position.indice.min(index.longueur16);
        let k = index.debuts.partition_point(|&(_, u)| u <= indice) - 1;
        let mut unite = index.debuts[k].1;
        let mut colonne = 0;
        for c in self.texte_ligne(i, k).chars() {
            if unite + c.len_utf16() > indice {
                break;
            }
            unite += c.len_utf16();
            colonne += 1;
        }
        Some(Position::new(premiere + k, colonne))
    }

    /// Un document vide reçoit un premier bloc de texte avant toute modification.
    fn assurer_un_bloc(&mut self) {
        if self.blocs.is_empty() {
            self.blocs.push(Block::default());
            self.reindexer();
        }
    }

    /// Position de fin d'un texte inséré à `depart`.
    fn apres_insertion(depart: Position, texte: &str) -> Position {
        match texte.rfind('\n') {
            Some(dernier) => Position::new(
                depart.ligne + texte.matches('\n').count(),
                texte[dernier + 1..].chars().count(),
            ),
            None => Position::new(depart.ligne, depart.colonne + texte.chars().count()),
        }
    }

    /// Insère un texte (retours à la ligne compris) ; renvoie la position après le texte.
    ///
    /// Sur une ligne atomique, le texte va dans un nouveau paragraphe placé juste après elle :
    /// tableaux et images ne sont jamais modifiés.
    pub fn inserer(&mut self, position: Position, texte: &str) -> Position {
        self.assurer_un_bloc();
        let Some(lieu) = self.localiser(position) else {
            return position;
        };
        let depart = self.borner(position);
        if texte.is_empty() {
            return depart;
        }
        let i = lieu.bloc;
        if est_atomique(&self.blocs[i]) {
            let nouveau = Block {
                text: texte.to_owned(),
                ..Block::default()
            };
            self.blocs.insert(i + 1, nouveau);
            self.index.insert(i + 1, IndexBloc::default());
            self.reindexer_bloc(i + 1);
            return Self::apres_insertion(Position::new(depart.ligne + 1, 0), texte);
        }
        let inseres = longueur_utf16(texte);
        let bloc = &mut self.blocs[i];
        bloc.text.insert_str(lieu.octet, texte);
        let index = &mut self.index[i];
        index.longueur16 += inseres;
        if !bloc.spans.is_empty() {
            bloc.spans = styles::decaler(&bloc.spans, lieu.unite, 0, inseres, index.longueur16);
        }
        if texte.contains('\n') {
            self.reindexer_bloc(i);
        } else {
            // Chemin rapide : seules les lignes suivantes du bloc se décalent.
            for debut in &mut index.debuts[lieu.ligne_du_bloc + 1..] {
                debut.0 += texte.len();
                debut.1 += inseres;
            }
        }
        Self::apres_insertion(depart, texte)
    }

    /// Retire de `[debut, fin)` (octets) le texte d'un bloc non atomique, portions recalées.
    fn retirer_dans_bloc(&mut self, i: usize, debut: (usize, usize), fin: (usize, usize)) {
        if fin.0 <= debut.0 {
            return;
        }
        let bloc = &mut self.blocs[i];
        bloc.text.replace_range(debut.0..fin.0, "");
        let retires = fin.1 - debut.1;
        let longueur = self.index[i].longueur16 - retires;
        if !bloc.spans.is_empty() {
            bloc.spans = styles::decaler(&bloc.spans, debut.1, retires, 0, longueur);
        }
    }

    /// Fusionne le bloc `i + 1` à la fin du bloc `i` (texte collé, portions décalées), comme
    /// `PageWord.fusionnerAvecPrecedent`. Le bloc `i` garde son identifiant et son type.
    fn fusionner_suivant(&mut self, i: usize) {
        let suivant = self.blocs.remove(i + 1);
        self.index.remove(i + 1);
        let bloc = &mut self.blocs[i];
        let decalage = en_i32(longueur_utf16(&bloc.text));
        bloc.text.push_str(&suivant.text);
        let mut portions = std::mem::take(&mut bloc.spans);
        portions.extend(suivant.spans.into_iter().map(|s| StyleSpan {
            start: s.start + decalage,
            end: s.end + decalage,
            ..s
        }));
        bloc.spans = styles::normaliser(portions);
    }

    /// Supprime le texte entre deux positions (dans n'importe quel ordre), sur plusieurs lignes et
    /// plusieurs blocs ; renvoie la position du curseur.
    ///
    /// Les lignes atomiques traversées restent intactes. Quand la suppression va d'un paragraphe
    /// (ou d'une liste) à un autre sans ligne atomique entre eux, le reste du second rejoint le
    /// premier, comme dans un traitement de texte.
    pub fn supprimer(&mut self, a: Position, b: Position) -> Position {
        let (a, b) = (self.borner(a.min(b)), self.borner(a.max(b)));
        let (Some(debut), Some(fin)) = (self.localiser(a), self.localiser(b)) else {
            return a;
        };
        if a == b {
            return a;
        }
        let (ia, ib) = (debut.bloc, fin.bloc);
        if ia == ib {
            if !est_atomique(&self.blocs[ia]) {
                self.retirer_dans_bloc(ia, (debut.octet, debut.unite), (fin.octet, fin.unite));
                self.reindexer_bloc(ia);
            }
            return a;
        }
        // Fin du premier bloc, début du dernier, blocs entiers entre les deux.
        if !est_atomique(&self.blocs[ib]) {
            self.retirer_dans_bloc(ib, (0, 0), (fin.octet, fin.unite));
        }
        let mut atomique_entre = false;
        for i in (ia + 1..ib).rev() {
            if est_atomique(&self.blocs[i]) {
                atomique_entre = true;
            } else {
                self.blocs.remove(i);
                self.index.remove(i);
            }
        }
        if !est_atomique(&self.blocs[ia]) {
            let fin_bloc = (self.blocs[ia].text.len(), self.index[ia].longueur16);
            self.retirer_dans_bloc(ia, (debut.octet, debut.unite), fin_bloc);
        }
        // Sans ligne atomique entre eux, le dernier bloc suit désormais directement le premier :
        // seule sa première ligne (celle où finit la suppression) rejoint le premier bloc ; le
        // reste garde son genre (une liste garde ses puces), comme dans Word.
        if !atomique_entre && !est_atomique(&self.blocs[ia]) && !est_atomique(&self.blocs[ia + 1]) {
            let dernier = self.blocs.remove(ia + 1);
            let id = dernier.id.clone();
            let (premiere, reste) = couper(dernier, 1);
            if let Some(premiere) = premiere {
                self.blocs.insert(ia + 1, premiere);
                self.fusionner_suivant(ia);
            } else {
                self.index.remove(ia + 1);
            }
            if let Some(mut reste) = reste {
                // Le reste garde l'identifiant du bloc : c'est lui qui subsiste.
                reste.id = id;
                self.blocs.insert(ia + 1, reste);
                self.index.insert(ia + 1, IndexBloc::default());
            }
        }
        self.reindexer();
        a
    }

    /// Touche Entrée.
    ///
    /// - paragraphe : nouvelle ligne dans le même bloc ;
    /// - liste : nouvel élément ; sur un élément **vide**, la liste s'arrête : la ligne devient un
    ///   paragraphe vide et la suite de la liste un nouveau bloc ;
    /// - ligne atomique : nouveau paragraphe vide juste après.
    pub fn entree(&mut self, position: Position) -> Position {
        self.assurer_un_bloc();
        let Some(lieu) = self.localiser(position) else {
            return position;
        };
        let depart = self.borner(position);
        let i = lieu.bloc;
        match genre_du_bloc(&self.blocs[i]) {
            GenreLigne::Atomique => {
                self.blocs.insert(i + 1, Block::default());
                self.index.insert(i + 1, IndexBloc::default());
                self.reindexer_bloc(i + 1);
                Position::new(depart.ligne + 1, 0)
            }
            GenreLigne::Puce | GenreLigne::Numero if self.texte_ligne(i, lieu.ligne_du_bloc).is_empty() => {
                let k = lieu.ligne_du_bloc;
                let bloc = self.blocs.remove(i);
                let id = bloc.id.clone();
                let (avant, reste) = couper(bloc, k);
                let (_, apres) = reste.map_or((None, None), |r| couper(r, 1));
                let paragraphe = Block {
                    id: if avant.is_none() { id } else { nouvel_id() },
                    ..Block::default()
                };
                let remplacement: Vec<Block> = avant.into_iter().chain([paragraphe]).chain(apres).collect();
                self.blocs.splice(i..i, remplacement);
                self.reindexer();
                Position::new(depart.ligne, 0)
            }
            GenreLigne::Texte if self.blocs[i].est_code() => self.entree_dans_le_code(i, lieu, depart),
            GenreLigne::Texte if niveau_titre(&self.blocs[i]).is_some() => {
                // Un titre est un paragraphe (D-002) : Entrée le coupe. En fin de ligne, la ligne
                // suivante est un paragraphe sans mise en forme ; au milieu, les deux moitiés
                // restent des titres.
                let suite = self.inserer(depart, "\n");
                let bloc = self.blocs.remove(i);
                let (avant, apres) = couper(bloc, lieu.ligne_du_bloc + 1);
                let remplacement: Vec<Block> = avant.into_iter().chain(apres).collect();
                self.blocs.splice(i..i, remplacement);
                self.reindexer();
                suite
            }
            GenreLigne::Texte | GenreLigne::Puce | GenreLigne::Numero if self.blocs[i].est_chapeau() => {
                // Chapeau (D-061) : comme un titre, Entrée le coupe ; en fin de ligne, la ligne
                // suivante est un paragraphe normal, au milieu les deux moitiés restent chapeau.
                let k = lieu.ligne_du_bloc;
                let au_bout = depart.colonne >= self.texte_ligne(i, k).chars().count();
                let suite = self.inserer(depart, "\n");
                let bloc = self.blocs.remove(i);
                let (avant, apres) = couper(bloc, k + 1);
                let apres = apres.map(|mut b| {
                    if au_bout {
                        b.style = None;
                    }
                    b
                });
                let remplacement: Vec<Block> = avant.into_iter().chain(apres).collect();
                self.blocs.splice(i..i, remplacement);
                self.reindexer();
                suite
            }
            _ => self.inserer(depart, "\n"),
        }
    }

    /// Entrée dans un bloc de code (D-061) : une nouvelle ligne du bloc ; sur la dernière ligne
    /// **vide**, on sort du bloc — la ligne vide devient un paragraphe normal placé après lui
    /// (un bloc fait de cette seule ligne vide redevient un paragraphe).
    fn entree_dans_le_code(&mut self, i: usize, lieu: Lieu, depart: Position) -> Position {
        let k = lieu.ligne_du_bloc;
        let derniere = self.index[i].debuts.len() - 1;
        if k < derniere || !self.texte_ligne(i, k).is_empty() {
            return self.inserer(depart, "\n");
        }
        if k == 0 {
            self.blocs[i].style = None;
            return depart;
        }
        // Retire le `\n` qui précède la ligne vide finale, puis ouvre un paragraphe après le bloc.
        let fin = (self.blocs[i].text.len(), self.index[i].longueur16);
        self.retirer_dans_bloc(i, (fin.0 - 1, fin.1 - 1), fin);
        self.blocs.insert(i + 1, Block::default());
        self.index.insert(i + 1, IndexBloc::default());
        self.reindexer();
        Position::new(depart.ligne, 0)
    }

    /// Touche Retour arrière.
    ///
    /// Efface le caractère avant le curseur, ou le retour à la ligne ; en début de bloc, le bloc
    /// rejoint la fin du précédent (`PageWord.fusionnerAvecPrecedent`) ; derrière un tableau ou
    /// une image, un paragraphe vide disparaît, un paragraphe non vide ne bouge pas. Une ligne
    /// atomique n'est jamais effacée.
    pub fn retour_arriere(&mut self, position: Position) -> Position {
        let depart = self.borner(position);
        let Some(lieu) = self.localiser(depart) else {
            return depart;
        };
        let i = lieu.bloc;
        if est_atomique(&self.blocs[i]) {
            return depart;
        }
        if depart.colonne > 0 {
            return self.supprimer(Position::new(depart.ligne, depart.colonne - 1), depart);
        }
        if lieu.ligne_du_bloc > 0 {
            let precedente = depart.ligne - 1;
            let longueur = self.ligne(precedente).map_or(0, |l| l.texte.chars().count());
            return self.supprimer(Position::new(precedente, longueur), depart);
        }
        if i == 0 {
            return depart;
        }
        let precedente = depart.ligne - 1;
        if est_atomique(&self.blocs[i - 1]) {
            if self.blocs[i].text.is_empty() {
                self.blocs.remove(i);
                self.index.remove(i);
                self.recompter();
                return Position::new(precedente, 0);
            }
            return depart;
        }
        let colonne = self.ligne(precedente).map_or(0, |l| l.texte.chars().count());
        self.fusionner_suivant(i - 1);
        self.reindexer_bloc(i - 1);
        Position::new(precedente, colonne)
    }

    /// Puces ou numéros sur les lignes `premiere..=derniere`, comme dans Word
    /// (`PageWord.basculerListe`, bloc par bloc) : un paragraphe devient une liste, une liste du
    /// même genre redevient paragraphe, une liste de l'autre genre change de genre (le bloc
    /// entier). Les lignes visées deviennent un bloc à part si le reste du bloc ne change pas.
    /// Le nombre de lignes ne change pas.
    pub fn basculer_liste(&mut self, premiere: usize, derniere: usize, genre: BlockType) {
        let (premiere, derniere) = (premiere.min(derniere), premiere.max(derniere));
        let (Some((ia, ka)), Some((ib, kb))) = (
            self.situer(premiere),
            self.situer(derniere.min(self.total.saturating_sub(1))),
        ) else {
            return;
        };
        // Un seul bloc de texte touché : règle d'Android. Plusieurs : règle de Word (décision de
        // revue) — si toutes les lignes visées sont déjà de ce genre, elles redeviennent du
        // texte ; sinon toutes le prennent, et un bloc déjà de ce genre ne change pas.
        let touches: Vec<&Block> = self.blocs[ia..=ib].iter().filter(|b| !est_atomique(b)).collect();
        let toutes_du_genre = touches.iter().all(|b| b.genre == genre);
        let plusieurs = touches.len() > 1;
        for i in (ia..=ib).rev() {
            if plusieurs && !toutes_du_genre && self.blocs[i].genre == genre {
                continue;
            }
            let de = if i == ia { ka } else { 0 };
            let a = if i == ib {
                kb
            } else {
                self.index[i].debuts.len() - 1
            };
            let bloc = self.blocs.remove(i);
            let remplacement = basculer_liste_bloc(bloc, de, a, &genre);
            self.blocs.splice(i..i, remplacement);
        }
        self.reindexer();
    }

    /// Insère un paragraphe vide **avant** la ligne `ligne` (Entrée en fin du titre de la note,
    /// pour écrire au-dessus d'un tableau ou d'une image placé en tête) ; renvoie sa position.
    /// En tête de bloc, c'est un nouveau bloc `TEXT` ; au milieu d'un bloc, une ligne vide.
    pub fn inserer_paragraphe_avant(&mut self, ligne: usize) -> Position {
        let Some((i, k)) = self.situer(ligne) else {
            self.assurer_un_bloc();
            return Position::default();
        };
        if k > 0 {
            self.inserer(Position::new(ligne, 0), "\n");
            return Position::new(ligne, 0);
        }
        self.blocs.insert(i, Block::default());
        self.index.insert(i, IndexBloc::default());
        self.reindexer_bloc(i);
        Position::new(ligne, 0)
    }

    /// Pose (`Some(1..=3)`) ou retire (`None`) un niveau de titre sur une ligne : la ligne devient
    /// un bloc `TEXT` à part, en gras avec la taille du niveau sur tout son texte (D-002).
    pub fn definir_niveau_titre(&mut self, ligne: usize, niveau: Option<u8>) {
        self.definir_niveau_titre_bloc(ligne, niveau);
    }

    /// Insère un tableau à la position `p` (bouton Tableau, FR-036) : le bloc de texte est coupé
    /// au curseur (ce qui précède reste avant le tableau, ce qui suit passe après) ; sur une
    /// ligne atomique, le tableau vient après elle. Un paragraphe vide suit toujours le tableau
    /// (pour continuer à écrire dessous). Rend la ligne du tableau.
    pub fn inserer_tableau(&mut self, p: Position, table: TableData) -> usize {
        self.assurer_un_bloc();
        let p = self.borner(p);
        let tableau = Block {
            id: nouvel_id(),
            genre: BlockType::Table,
            table: Some(table),
            ..Block::default()
        };
        let Some((i, k)) = self.situer(p.ligne) else {
            self.blocs.push(tableau);
            self.reindexer();
            return 0;
        };
        let place = if est_atomique(&self.blocs[i]) {
            i + 1
        } else {
            let mut lignes = morceaux(&self.blocs[i]);
            let ligne = &lignes[k];
            let colonne16: usize = ligne.texte.chars().take(p.colonne).map(char::len_utf16).sum();
            let longueur16 = longueur_utf16(&ligne.texte);
            let coupe = if colonne16 == 0 {
                // Au début de la ligne (ou sur une ligne vide) : le tableau vient avant elle.
                k
            } else if colonne16 >= longueur16 {
                k + 1
            } else {
                // Au milieu : la ligne est coupée en deux, portions comprises.
                let octet: usize = ligne.texte.chars().take(p.colonne).map(char::len_utf8).sum();
                let (gauche, droite) = ligne.texte.split_at(octet);
                let premiere = Morceau {
                    texte: gauche.to_owned(),
                    portions: portions_entre(&ligne.portions, 0, colonne16),
                };
                let seconde = Morceau {
                    texte: droite.to_owned(),
                    portions: portions_entre(&ligne.portions, colonne16, longueur16),
                };
                lignes.splice(k..=k, [premiere, seconde]);
                self.blocs[i] = assembler(self.blocs[i].clone(), &lignes);
                k + 1
            };
            let bloc = self.blocs.remove(i);
            let (avant, apres) = couper(bloc, coupe);
            let mut place = i;
            if let Some(avant) = avant {
                self.blocs.insert(place, avant);
                place += 1;
            }
            if let Some(apres) = apres {
                self.blocs.insert(place, apres);
            }
            place
        };
        self.blocs.insert(place, tableau);
        let suivant_editable = self.blocs.get(place + 1).is_some_and(|b| !est_atomique(b));
        if !suivant_editable {
            self.blocs.insert(
                place + 1,
                Block {
                    id: nouvel_id(),
                    ..Block::default()
                },
            );
        }
        self.reindexer();
        self.premieres[place]
    }

    /// Le tableau de la ligne `n`, à modifier en place (une ligne de tableau reste une ligne).
    pub fn tableau_mut(&mut self, n: usize) -> Option<&mut TableData> {
        let (i, _) = self.situer(n)?;
        let bloc = &mut self.blocs[i];
        if bloc.genre != BlockType::Table {
            return None;
        }
        bloc.table.as_mut()
    }

    /// Dupliquer la ligne `n` (Ctrl+D, FR-035) : sa copie, mise en forme comprise, est insérée
    /// juste après elle dans le même bloc. Rend la ligne de la copie ; `None` sur une ligne
    /// atomique (elle ne se duplique pas en mode rapide).
    pub fn dupliquer_ligne(&mut self, n: usize) -> Option<usize> {
        let (i, k) = self.situer(n)?;
        if est_atomique(&self.blocs[i]) {
            return None;
        }
        let mut lignes = morceaux(&self.blocs[i]);
        let copie = lignes.get(k)?.clone();
        lignes.insert(k + 1, copie);
        self.blocs[i] = assembler(self.blocs[i].clone(), &lignes);
        self.reindexer();
        Some(n + 1)
    }

    /// Supprimer la ligne `n` (Ctrl+Maj+L, D-029) avec son retour à la ligne ; un bloc réduit
    /// à cette ligne disparaît (la note garde au moins un paragraphe vide). Rien sur une ligne
    /// atomique. Vrai si quelque chose a été supprimé.
    pub fn supprimer_ligne(&mut self, n: usize) -> bool {
        let Some((i, k)) = self.situer(n) else {
            return false;
        };
        if est_atomique(&self.blocs[i]) {
            return false;
        }
        let mut lignes = morceaux(&self.blocs[i]);
        if lignes.len() > 1 {
            lignes.remove(k);
            self.blocs[i] = assembler(self.blocs[i].clone(), &lignes);
        } else if self.blocs.len() > 1 {
            self.blocs.remove(i);
        } else if self.blocs[i].text.is_empty() {
            return false;
        } else {
            let bloc = &mut self.blocs[i];
            bloc.text.clear();
            bloc.spans.clear();
        }
        self.reindexer();
        true
    }

    /// Retire la ligne atomique `n` (tableau, image, bloc inconnu) avec son bloc : suppression
    /// confirmée d'une sélection qui la traverse, dans la vue complète (FR-058). Rien sur une
    /// ligne de texte ; la note garde au moins un paragraphe vide. Vrai si elle a été retirée.
    pub fn retirer_atomique(&mut self, n: usize) -> bool {
        let Some((i, _)) = self.situer(n) else {
            return false;
        };
        if !est_atomique(&self.blocs[i]) {
            return false;
        }
        self.blocs.remove(i);
        if self.blocs.is_empty() {
            self.blocs.push(Block::default());
        }
        self.reindexer();
        true
    }

    /// Monter (`haut`) ou descendre la ligne `n` d'un cran (Alt+↑ / Alt+↓, FR-035). Le contenu
    /// (texte et portions) change de place ; chaque bloc garde son type. Une ligne atomique
    /// voisine est franchie : la ligne devient un bloc à part de l'autre côté. Rend la nouvelle
    /// ligne ; `None` si rien ne bouge (bord du document, ligne atomique).
    pub fn deplacer_ligne(&mut self, n: usize, haut: bool) -> Option<usize> {
        let (i, k) = self.situer(n)?;
        let cible = if haut { n.checked_sub(1)? } else { n + 1 };
        let (j, l) = self.situer(cible)?;
        if est_atomique(&self.blocs[i]) {
            return None;
        }
        if !est_atomique(&self.blocs[j]) {
            if i == j {
                let mut lignes = morceaux(&self.blocs[i]);
                lignes.swap(k, l);
                self.blocs[i] = assembler(self.blocs[i].clone(), &lignes);
            } else {
                let mut ici = morceaux(&self.blocs[i]);
                let mut la = morceaux(&self.blocs[j]);
                std::mem::swap(&mut ici[k], &mut la[l]);
                self.blocs[i] = assembler(self.blocs[i].clone(), &ici);
                self.blocs[j] = assembler(self.blocs[j].clone(), &la);
            }
            self.reindexer();
            return Some(cible);
        }
        // Franchir la ligne atomique : la ligne sort de son bloc et passe de l'autre côté.
        let lignes = morceaux(&self.blocs[i]);
        let ligne = if lignes.len() == 1 {
            self.blocs.remove(i)
        } else {
            let mut reste = lignes.clone();
            let seule = reste.remove(k);
            let modele = Block {
                genre: self.blocs[i].genre.clone(),
                alignement: self.blocs[i].alignement.clone(),
                // Une ligne de code qui franchit un tableau reste du code (D-061).
                style: self.blocs[i].style.clone(),
                ..Block::default()
            };
            // La ligne d'avant ou d'après le bloc : le bloc la perd simplement ; au milieu, il
            // ne peut pas être franchi (la voisine est dans le bloc) — cas exclu plus haut.
            self.blocs[i] = assembler(self.blocs[i].clone(), &reste);
            assembler(modele, &[seule])
        };
        let atomique = if haut {
            i - 1
        } else if lignes.len() == 1 {
            i
        } else {
            i + 1
        };
        let place = if haut { atomique } else { atomique + 1 };
        self.blocs.insert(place, ligne);
        self.reindexer();
        Some(cible)
    }

    /// Déplace la ligne atomique `n` (image, tableau, bloc inconnu) **avec son bloc** juste
    /// avant la ligne `avant` de ce document (`nb_lignes()` : à la fin) — glisser d'une image dans
    /// la vue complète, Alt+↑ / Alt+↓ sur une image (FR-126). Le bloc déplacé reste le même
    /// (identifiant, image et sa taille, alignement, légende, champs inconnus) ; seul l'ordre des
    /// blocs change. Visée au milieu d'un paragraphe ou d'une liste de plusieurs lignes, la ligne
    /// coupe son bloc en deux ([`couper`], comme `PageWord.couper`). Rend la nouvelle ligne de la
    /// ligne atomique ; `None` si rien ne bouge (ligne de texte, `avant` hors du document, ou
    /// déjà à cette place : `avant` vaut `n` ou `n + 1`).
    pub fn deplacer_atomique(&mut self, n: usize, avant: usize) -> Option<usize> {
        let (mut source, _) = self.situer(n)?;
        if !est_atomique(&self.blocs[source]) || avant > self.total || avant == n || avant == n + 1 {
            return None;
        }
        // Rang du bloc devant lequel poser, après la coupe éventuelle.
        let place = if avant == self.total {
            self.blocs.len()
        } else {
            let (j, k) = self.situer(avant)?;
            if k == 0 {
                j
            } else {
                // `k > 0` : bloc de texte d'au moins deux lignes, les deux moitiés existent.
                let bloc = self.blocs.remove(j);
                let moities: Vec<Block> = match couper(bloc, k) {
                    (Some(a), Some(b)) => vec![a, b],
                    (a, b) => a.into_iter().chain(b).collect(),
                };
                let ajout = moities.len().saturating_sub(1);
                self.blocs.splice(j..j, moities);
                if source > j {
                    source += ajout;
                }
                j + ajout
            }
        };
        let bloc = self.blocs.remove(source);
        let place = if source < place { place - 1 } else { place };
        self.blocs.insert(place, bloc);
        self.reindexer();
        self.premieres.get(place).copied()
    }

    /// Niveau de titre (1 à 3) de la ligne `n`, prise isolément ; `None` : texte, liste ou ligne
    /// atomique.
    pub fn niveau_titre_de_ligne(&self, n: usize) -> Option<u8> {
        let (i, k) = self.situer(n)?;
        self.niveau_titre_ligne(i, k)
    }

    /// Plages UTF-16 `[début, fin)` non vides de chaque bloc éditable entre deux positions (dans
    /// n'importe quel ordre) ; les lignes atomiques ne comptent pas.
    fn plages(&self, a: Position, b: Position) -> Vec<(usize, i32, i32)> {
        let (a, b) = (self.borner(a.min(b)), self.borner(a.max(b)));
        let (Some(da), Some(db)) = (self.localiser(a), self.localiser(b)) else {
            return Vec::new();
        };
        let mut plages = Vec::new();
        for i in da.bloc..=db.bloc {
            if est_atomique(&self.blocs[i]) {
                continue;
            }
            let debut = if i == da.bloc { da.unite } else { 0 };
            let fin = if i == db.bloc {
                db.unite
            } else {
                self.index[i].longueur16
            };
            if fin > debut {
                plages.push((i, debut as i32, fin as i32));
            }
        }
        plages
    }

    /// `entierementEn` sur une plage de positions, à travers les blocs : tout le texte entre `a`
    /// et `b` porte-t-il l'attribut ? Une plage vide ne porte rien (bouton relevé).
    pub fn entierement_en(&self, a: Position, b: Position, attribut: Attribut) -> bool {
        let plages = self.plages(a, b);
        !plages.is_empty()
            && plages
                .iter()
                .all(|&(i, debut, fin)| styles::entierement_en(&self.blocs[i].spans, debut, fin, attribut))
    }

    /// `TextStyles.basculer` sur une plage de positions, à travers les blocs : l'attribut est
    /// retiré si tout le texte le porte, sinon posé partout. Vrai si quelque chose a changé.
    pub fn basculer_attribut(&mut self, a: Position, b: Position, attribut: Attribut) -> bool {
        let plages = self.plages(a, b);
        if plages.is_empty() {
            return false;
        }
        let changement = Changement::attribut(attribut, !self.entierement_en(a, b, attribut));
        let mut change = false;
        for (i, debut, fin) in plages {
            let nouvelles = styles::appliquer(&self.blocs[i].spans, debut, fin, &changement);
            if nouvelles != self.blocs[i].spans {
                self.blocs[i].spans = nouvelles;
                change = true;
            }
        }
        change
    }

    /// `TextStyles.apply` sur une plage de positions, à travers les blocs (couleur, surligneur,
    /// taille, attribut posé ou retiré — ruban de la vue complète, FR-059). Vrai si quelque
    /// chose a changé.
    pub fn appliquer_changement(&mut self, a: Position, b: Position, changement: &Changement) -> bool {
        let mut change = false;
        for (i, debut, fin) in self.plages(a, b) {
            let nouvelles = styles::appliquer(&self.blocs[i].spans, debut, fin, changement);
            if nouvelles != self.blocs[i].spans {
                self.blocs[i].spans = nouvelles;
                change = true;
            }
        }
        change
    }

    /// `TextStyles.clear` sur une plage de positions, à travers les blocs (« Effacer la mise en
    /// forme », FR-059). Vrai si quelque chose a changé.
    pub fn effacer_mise_en_forme(&mut self, a: Position, b: Position) -> bool {
        let mut change = false;
        for (i, debut, fin) in self.plages(a, b) {
            let nouvelles = styles::effacer(&self.blocs[i].spans, debut, fin);
            if nouvelles != self.blocs[i].spans {
                self.blocs[i].spans = nouvelles;
                change = true;
            }
        }
        change
    }

    /// Plage visée par le ruban dans le bloc de `p` quand rien n'est sélectionné (`cible` de
    /// `TextStyles`) : le bloc entier pour appliquer, la portion sous le curseur pour effacer.
    /// `None` sur une ligne atomique ou s'il n'y a rien à faire.
    pub fn cible(&self, p: Position, effacer: bool) -> Option<(Position, Position)> {
        let lieu = self.localiser(p)?;
        let bloc = &self.blocs[lieu.bloc];
        if est_atomique(bloc) {
            return None;
        }
        let longueur = en_i32(self.index[lieu.bloc].longueur16);
        let curseur = en_i32(lieu.unite);
        let plage = styles::cible(longueur, curseur, curseur, &bloc.spans, effacer)?;
        let vers = |indice: i32| {
            self.depuis_bloc(&PositionBloc {
                bloc_id: bloc.id.clone(),
                indice: usize::try_from(indice).unwrap_or(0),
            })
        };
        Some((vers(plage.start)?, vers(plage.end)?))
    }

    /// Portion qui couvre la position `p` (`styleAt`, état du ruban) ; avec `touchant`, une
    /// portion qui finit juste avant `p` compte aussi (curseur posé au bout d'un mot coloré).
    pub fn portion_a(&self, p: Position, touchant: bool) -> Option<&StyleSpan> {
        let lieu = self.localiser(p)?;
        let spans = &self.blocs[lieu.bloc].spans;
        let u = en_i32(lieu.unite);
        if touchant {
            styles::portion_touchant(spans, u)
        } else {
            styles::style_a(spans, u)
        }
    }

    /// Alignement des lignes `premiere..=derniere` (`PageWord.aligner`, bloc par bloc) : un
    /// bloc entièrement visé change d'alignement ; sinon les lignes visées deviennent un bloc à
    /// part. Une image prend l'alignement, un tableau l'ignore. `None` = à gauche. Le nombre de
    /// lignes ne change pas.
    pub fn aligner(&mut self, premiere: usize, derniere: usize, alignement: Option<Alignement>) {
        let (premiere, derniere) = (premiere.min(derniere), premiere.max(derniere));
        let (Some((ia, ka)), Some((ib, kb))) = (
            self.situer(premiere),
            self.situer(derniere.min(self.total.saturating_sub(1))),
        ) else {
            return;
        };
        let valeur = alignement.map(|a| a.nom().to_owned());
        for i in (ia..=ib).rev() {
            let de = if i == ia { ka } else { 0 };
            let a = if i == ib {
                kb
            } else {
                self.index[i].debuts.len() - 1
            };
            let bloc = self.blocs.remove(i);
            let remplacement = aligner_bloc(bloc, de, a, valeur.as_deref());
            self.blocs.splice(i..i, remplacement);
        }
        self.reindexer();
    }

    /// Style de paragraphe (D-061) du bloc de la ligne `n` : `chapeau`, `code`, une valeur
    /// d'une version future, ou `None` (aussi pour une ligne atomique).
    pub fn style_de_ligne(&self, n: usize) -> Option<&str> {
        let (i, _) = self.situer(n)?;
        let bloc = &self.blocs[i];
        bloc.style.as_deref().filter(|_| !est_atomique(bloc))
    }

    /// La ligne `n` est-elle dans un bloc de code ?
    pub fn dans_le_code(&self, n: usize) -> bool {
        self.situer(n).is_some_and(|(i, _)| self.blocs[i].est_code())
    }

    /// Style de paragraphe des lignes `premiere..=derniere` (D-061, bloc par bloc comme
    /// [`Document::aligner`]) : les lignes visées deviennent un bloc à part portant `style`
    /// (`None` le retire) ; les lignes atomiques ne changent pas. Un bloc de code est un
    /// paragraphe (une liste visée redevient du texte) et rejoint les blocs de code qui le
    /// touchent : une seule bande, un seul bloc ```` ``` ```` à l'export. Le nombre de lignes ne
    /// change pas.
    pub fn definir_style(&mut self, premiere: usize, derniere: usize, style: Option<&str>) {
        let (premiere, derniere) = (premiere.min(derniere), premiere.max(derniere));
        let (Some((ia, ka)), Some((ib, kb))) = (
            self.situer(premiere),
            self.situer(derniere.min(self.total.saturating_sub(1))),
        ) else {
            return;
        };
        let mut styles: Vec<String> = Vec::new();
        for i in (ia..=ib).rev() {
            let de = if i == ia { ka } else { 0 };
            let a = if i == ib {
                kb
            } else {
                self.index[i].debuts.len() - 1
            };
            let bloc = self.blocs.remove(i);
            let remplacement = styler_bloc(bloc, de, a, style, &mut styles);
            self.blocs.splice(i..i, remplacement);
        }
        if style == Some(STYLE_CODE) {
            self.fusionner_code(&mut styles);
        }
        self.reindexer();
    }

    /// Réunit deux blocs de code voisins dont l'un vient d'être stylé (`styles` : leurs
    /// identifiants), le second à la suite du premier, sur une nouvelle ligne.
    fn fusionner_code(&mut self, styles: &mut Vec<String>) {
        let mut i = 0;
        while i + 1 < self.blocs.len() {
            let (a, b) = (&self.blocs[i], &self.blocs[i + 1]);
            if !(a.est_code() && b.est_code() && (styles.contains(&a.id) || styles.contains(&b.id))) {
                i += 1;
                continue;
            }
            let suivant = self.blocs.remove(i + 1);
            let bloc = &mut self.blocs[i];
            if !styles.contains(&bloc.id) {
                styles.push(bloc.id.clone());
            }
            bloc.text.push('\n');
            let decalage = en_i32(longueur_utf16(&bloc.text));
            bloc.text.push_str(&suivant.text);
            let mut portions = std::mem::take(&mut bloc.spans);
            portions.extend(suivant.spans.into_iter().map(|s| StyleSpan {
                start: s.start + decalage,
                end: s.end + decalage,
                ..s
            }));
            bloc.spans = styles::normaliser(portions);
        }
        self.index = self.blocs.iter().map(indexer).collect();
    }

    /// Niveau de titre de la ligne `k` du bloc `i`, prise isolément.
    fn niveau_titre_ligne(&self, i: usize, k: usize) -> Option<u8> {
        let bloc = &self.blocs[i];
        if bloc.genre != BlockType::Text {
            return None;
        }
        let ((_, debut), (_, fin)) = self.bornes(i, k);
        let isolee = Block {
            text: self.texte_ligne(i, k).to_owned(),
            spans: portions_entre(&bloc.spans, debut, fin),
            ..Block::default()
        };
        niveau_titre(&isolee)
    }

    fn definir_niveau_titre_bloc(&mut self, ligne: usize, niveau: Option<u8>) {
        let Some((i, k)) = self.situer(ligne) else { return };
        if est_atomique(&self.blocs[i]) {
            return;
        }
        if niveau.is_none() && self.niveau_titre_ligne(i, k).is_none() {
            // « Normal » sur une ligne qui n'est pas un titre : rien à faire (elle garde sa liste
            // et son gras).
            return;
        }
        let bloc = self.blocs.remove(i);
        let remplacement = isoler_titre(bloc, k, niveau);
        self.blocs.splice(i..i, remplacement);
        self.reindexer();
    }
}

/// Isole la ligne `k` d'un bloc dans son propre bloc `TEXT` et y pose (ou retire) le niveau de
/// titre ; renvoie les blocs qui remplacent le bloc.
fn isoler_titre(bloc: Block, k: usize, niveau: Option<u8>) -> Vec<Block> {
    let id = bloc.id.clone();
    let (avant, reste) = couper(bloc, k);
    let (milieu, apres) = reste.map_or((None, None), |r| couper(r, 1));
    let milieu = milieu.map(|mut m| {
        if avant.is_none() {
            m.id = id;
        }
        m.genre = BlockType::Text;
        let longueur = en_i32(longueur_utf16(&m.text));
        let changement = match niveau.and_then(|n| TAILLES_TITRE.get(usize::from(n).checked_sub(1)?)) {
            Some(&points) => Changement {
                attribut: Some((Attribut::Gras, true)),
                taille_pt: Some(points),
                ..Default::default()
            },
            None => Changement {
                attribut: Some((Attribut::Gras, false)),
                taille_pt: Some(0),
                ..Default::default()
            },
        };
        m.spans = styles::appliquer(&m.spans, 0, longueur, &changement);
        m
    });
    avant.into_iter().chain(milieu).chain(apres).collect()
}

/// Style de paragraphe sur les lignes `premiere..=derniere` d'un bloc (voir
/// [`Document::definir_style`]) ; les identifiants des blocs stylés vont dans `styles`.
fn styler_bloc(
    bloc: Block,
    premiere: usize,
    derniere: usize,
    style: Option<&str>,
    styles: &mut Vec<String>,
) -> Vec<Block> {
    if est_atomique(&bloc) {
        return vec![bloc];
    }
    let id = bloc.id.clone();
    let (avant, reste) = couper(bloc, premiere);
    let (milieu, apres) = reste.map_or((None, None), |r| couper(r, derniere - premiere + 1));
    let stylee = milieu.map(|m| {
        let mut m = Block {
            style: style.map(str::to_owned),
            id: if avant.is_none() { id.clone() } else { m.id.clone() },
            ..m
        };
        if style == Some(STYLE_CODE) {
            m.genre = BlockType::Text;
        }
        styles.push(m.id.clone());
        m
    });
    avant.into_iter().chain(stylee).chain(apres).collect()
}

/// `PageWord.basculerListe` sur un bloc, lignes `premiere..=derniere` du bloc.
fn aligner_bloc(bloc: Block, premiere: usize, derniere: usize, valeur: Option<&str>) -> Vec<Block> {
    if bloc.genre == BlockType::Image {
        return vec![Block {
            alignement: valeur.map(str::to_owned),
            ..bloc
        }];
    }
    if est_atomique(&bloc) {
        return vec![bloc];
    }
    let id = bloc.id.clone();
    let origine = bloc.alignement.clone();
    let (avant, reste) = couper(bloc, premiere);
    let (milieu, apres) = reste.map_or((None, None), |r| couper(r, derniere - premiere + 1));
    let aligne = milieu.map(|m| Block {
        alignement: valeur.map(str::to_owned),
        id: if avant.is_none() { id.clone() } else { m.id.clone() },
        ..m
    });
    let apres = apres.map(|b| Block {
        alignement: origine,
        ..b
    });
    avant.into_iter().chain(aligne).chain(apres).collect()
}

fn basculer_liste_bloc(bloc: Block, premiere: usize, derniere: usize, genre: &BlockType) -> Vec<Block> {
    if est_atomique(&bloc) {
        return vec![bloc];
    }
    if bloc.genre != BlockType::Text && bloc.genre != *genre {
        return vec![Block {
            genre: genre.clone(),
            ..bloc
        }];
    }
    let vers = if bloc.genre == *genre {
        BlockType::Text
    } else {
        genre.clone()
    };
    let id = bloc.id.clone();
    let (avant, reste) = couper(bloc, premiere);
    let (milieu, apres) = reste.map_or((None, None), |r| couper(r, derniere - premiere + 1));
    let converti = milieu.map(|m| Block {
        genre: vers.clone(),
        // Le milieu garde l'identifiant du bloc s'il en est le début : le curseur y reste.
        id: if avant.is_none() { id.clone() } else { m.id.clone() },
        // Une liste n'est pas un bloc de code (D-061) : ce style-là se perd.
        style: m
            .style
            .clone()
            .filter(|s| vers == BlockType::Text || s != STYLE_CODE),
        ..m
    });
    avant.into_iter().chain(converti).chain(apres).collect()
}

mod contenus;

#[cfg(test)]
mod tests;
