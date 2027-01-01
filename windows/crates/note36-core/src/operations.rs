//! Opérations sur les éléments, communes à l'application, au connecteur IA et à la
//! synchronisation : créer, renommer, colorer, épingler, déplacer, écrire le contenu, purger les
//! notes temporaires (`ui/NotesViewModel.kt`, `data/NotesRepository.kt`).
//!
//! - Toute écriture passe par [`Magasin::modifier`] : l'élément est relu sous verrou, jamais
//!   d'après une copie périmée.
//! - Le contenu d'une note passe par le [`Trousseau`] : une note d'un coffre ouvert est écrite
//!   chiffrée, une note d'un coffre fermé n'est jamais touchée.
//! - Les bornes du pont Android (`web/WebApi.kt`) s'appliquent à tout ce qui entre : titre nettoyé
//!   et limité, contenu limité ([`verifier_bornes`]). Les longueurs se comptent en unités UTF-16,
//!   comme les `String` Kotlin.
//! - La suppression vit dans la corbeille (FR-013) ; la protection par mot de passe et le
//!   déplacement, qui rechiffre ce qui change de coffre, dans [`protection`] (FR-065).

mod protection;
#[cfg(test)]
mod tests;

pub use protection::Deplacement;

use std::collections::{HashSet, VecDeque};

use crate::arborescence::{self, ErreurArborescence};
use crate::coffres::{self, ErreurCoffre, Releve};
use crate::corbeille::{Corbeille, images_de_la_corbeille};
use crate::donnees_pc::MetaPc;
use crate::images;
use crate::magasin::{ErreurMagasin, Magasin, maintenant_ms};
use crate::modele::{Block, BlockType, Item, ItemType, PALETTE_TAILLE, StyleSpan, TableData, longueur_utf16};
use crate::trousseau::{ErreurAcces, Trousseau};

/// Titre d'un dossier créé sans titre.
pub const TITRE_DOSSIER_PAR_DEFAUT: &str = "Nouveau dossier";
/// Titre d'une note créée sans titre.
pub const TITRE_NOTE_PAR_DEFAUT: &str = "Nouvelle note";

/// Bornes du pont Android (`WebApi.kt`), en unités UTF-16.
pub const TITRE_MAX: usize = 200;
pub const BLOCS_MAX: usize = 2_000;
pub const TEXTE_MAX: usize = 200_000;
pub const LIGNES_MAX: usize = 5_000;
pub const COLONNES_MAX: usize = 100;
pub const CELLULE_MAX: usize = 10_000;
pub const TOTAL_MAX: usize = 2_000_000;

/// Erreurs des opérations. Aucune ne contient de contenu de note.
#[derive(Debug, thiserror::Error)]
pub enum ErreurOperation {
    #[error("élément introuvable : {id}")]
    Introuvable { id: String },

    #[error("l'élément {id} n'est pas un dossier")]
    PasUnDossier { id: String },

    #[error("l'élément {id} n'est pas une note")]
    PasUneNote { id: String },

    /// Le dossier visé est protégé et son coffre est fermé.
    #[error("le dossier est protégé et verrouillé : le déverrouiller d'abord")]
    DossierVerrouille,

    /// La note est protégée et son coffre est fermé.
    #[error("la note est verrouillée : la déverrouiller d'abord")]
    Verrouille,

    /// L'élément est déjà protégé, par son propre mot de passe ou par un dossier (FR-065).
    #[error("l'élément est déjà protégé par un mot de passe, le sien ou celui d'un dossier")]
    Protege,

    /// L'élément ne porte pas de mot de passe à lui (FR-065).
    #[error("cet élément n'est pas protégé par son propre mot de passe")]
    PasProtege,

    /// Mot de passe vide là où il en faut un (FR-065).
    #[error("le mot de passe ne peut pas être vide")]
    MotDePasseVide,

    /// Déplacement depuis un coffre fermé (`MoveResult.LOCKED_SOURCE`).
    #[error("le dossier protégé d'où vient l'élément est verrouillé : le déverrouiller d'abord")]
    SourceVerrouillee,

    /// Déplacement vers un coffre fermé (`MoveResult.LOCKED_TARGET`).
    #[error("le dossier protégé de destination est verrouillé : le déverrouiller d'abord")]
    CibleVerrouillee,

    /// Un élément ne peut aller ni dans lui-même ni dans l'un de ses descendants.
    #[error("un élément ne peut pas être déplacé dans lui-même ou dans l'un de ses sous-dossiers")]
    CibleInvalide,

    /// Nom vide là où il en faut un (dossier des notes rapides, FR-028).
    #[error("le nom ne peut pas être vide")]
    NomVide,

    #[error("couleur {index} hors de la palette (0 à {})", PALETTE_TAILLE - 1)]
    CouleurInvalide { index: i32 },

    /// Contenu au-delà des bornes du pont Android.
    #[error("contenu trop volumineux : {raison}")]
    TropVolumineux { raison: String },

    /// Demande impossible sur ce contenu (texte introuvable, cellule hors du tableau…), signalée
    /// par la transformation de [`Operations::modifier_contenu`] : rien n'est écrit.
    #[error("{raison}")]
    Demande { raison: String },

    /// L'état final violerait la règle des coffres (D-028) : rien n'est écrit.
    #[error(transparent)]
    Coffre(#[from] ErreurCoffre),

    #[error(transparent)]
    Magasin(#[from] ErreurMagasin),

    #[error(transparent)]
    Acces(ErreurAcces),
}

impl From<ErreurAcces> for ErreurOperation {
    fn from(erreur: ErreurAcces) -> Self {
        match erreur {
            ErreurAcces::Verrouille => Self::Verrouille,
            autre => Self::Acces(autre),
        }
    }
}

// ---------------------------------------------------------------- bornes

/// Nettoie un titre (`WebApi.nettoyerTitre`) : retire les caractères de contrôle (sous U+0020,
/// tabulation exceptée), les blancs de bord au sens de `trim()` de Kotlin ([`blanc_kotlin`]),
/// et le limite à [`TITRE_MAX`] unités UTF-16 sans couper un caractère.
pub fn nettoyer_titre(brut: &str) -> String {
    let filtre: String = brut.chars().filter(|&c| c >= ' ' || c == '\t').collect();
    let mut titre = String::new();
    let mut unites = 0;
    for c in filtre.trim_matches(blanc_kotlin).chars() {
        unites += c.len_utf16();
        if unites > TITRE_MAX {
            break;
        }
        titre.push(c);
    }
    titre
}

/// `Char.isWhitespace()` de Kotlin sur Android (`Character.isWhitespace || isSpaceChar`) :
/// U+0009–U+000D, U+001C–U+001F, les séparateurs Unicode (Zs, U+2028, U+2029), espaces
/// insécables compris. Contrairement à `char::is_whitespace`, **U+0085 n'en est pas**.
pub fn blanc_kotlin(c: char) -> bool {
    matches!(
        c,
        '\t'..='\r'
            | '\u{1C}'..='\u{20}'
            | '\u{A0}'
            | '\u{1680}'
            | '\u{2000}'..='\u{200A}'
            | '\u{2028}'
            | '\u{2029}'
            | '\u{202F}'
            | '\u{205F}'
            | '\u{3000}'
    )
}

fn trop(raison: String) -> ErreurOperation {
    ErreurOperation::TropVolumineux { raison }
}

/// Vérifie les bornes du pont Android (`WebApi.lireBlocs`) : au plus [`BLOCS_MAX`] blocs,
/// [`TEXTE_MAX`] par bloc, tableaux de [`LIGNES_MAX`] × [`COLONNES_MAX`], [`CELLULE_MAX`] par
/// cellule, [`TOTAL_MAX`] au total (texte et cellules).
pub fn verifier_bornes(blocs: &[Block]) -> Result<(), ErreurOperation> {
    if blocs.len() > BLOCS_MAX {
        return Err(trop(format!("{} blocs, au plus {BLOCS_MAX}", blocs.len())));
    }
    let mut total = 0usize;
    for bloc in blocs {
        let texte = longueur_utf16(&bloc.text);
        if texte > TEXTE_MAX {
            return Err(trop(format!("bloc de {texte} caractères, au plus {TEXTE_MAX}")));
        }
        total += texte;
        if let Some(tableau) = &bloc.table {
            if tableau.nb_lignes() > LIGNES_MAX {
                return Err(trop(format!(
                    "tableau de {} lignes, au plus {LIGNES_MAX}",
                    tableau.nb_lignes()
                )));
            }
            if tableau.nb_colonnes() > COLONNES_MAX {
                return Err(trop(format!(
                    "tableau de {} colonnes, au plus {COLONNES_MAX}",
                    tableau.nb_colonnes()
                )));
            }
            for cellule in tableau.rows.iter().flatten() {
                let longueur = longueur_utf16(cellule);
                if longueur > CELLULE_MAX {
                    return Err(trop(format!(
                        "cellule de {longueur} caractères, au plus {CELLULE_MAX}"
                    )));
                }
                total += longueur;
            }
        }
    }
    if total > TOTAL_MAX {
        return Err(trop(format!("{total} caractères en tout, au plus {TOTAL_MAX}")));
    }
    Ok(())
}

// ---------------------------------------------------------------- parcours

/// Enfants directs d'un dossier (`None` = racine), dans l'ordre du fichier (`children`).
pub fn enfants_dans<'a>(items: &'a [Item], parent: Option<&str>) -> Vec<&'a Item> {
    items
        .iter()
        .filter(|i| i.parent_id.as_deref() == parent)
        .collect()
}

/// Tous les descendants d'un élément, en largeur (`descendants`). Un cycle bricolé dans le
/// fichier ne fait pas boucler : chaque élément n'est visité qu'une fois, et l'élément de départ
/// n'est jamais rendu.
pub fn descendants_dans<'a>(items: &'a [Item], id: &str) -> Vec<&'a Item> {
    let mut resultat = Vec::new();
    let mut vus: HashSet<&str> = HashSet::from([id]);
    let mut file: VecDeque<&str> = VecDeque::from([id]);
    while let Some(courant) = file.pop_front() {
        for item in items.iter().filter(|i| i.parent_id.as_deref() == Some(courant)) {
            if vus.insert(&item.id) {
                resultat.push(item);
                if item.est_dossier() {
                    file.push_back(&item.id);
                }
            }
        }
    }
    resultat
}

pub(crate) fn trouver<'a>(base: &'a mut [Item], id: &str) -> Result<&'a mut Item, ErreurOperation> {
    base.iter_mut()
        .find(|i| i.id == id)
        .ok_or_else(|| ErreurOperation::Introuvable { id: id.to_owned() })
}

fn index_de(base: &[Item], id: &str) -> Result<usize, ErreurOperation> {
    base.iter()
        .position(|i| i.id == id)
        .ok_or_else(|| ErreurOperation::Introuvable { id: id.to_owned() })
}

// ---------------------------------------------------------------- opérations

/// Un élément avant et après une écriture, tels que stockés (pour le journal de l'IA, FR-014).
#[derive(Debug, Clone, PartialEq)]
pub struct Modification {
    pub avant: Option<Item>,
    pub apres: Item,
}

/// Issue de [`Operations::modifier_contenu`].
#[derive(Debug, Clone, PartialEq)]
pub enum IssueContenu<R> {
    /// La transformation n'avait rien à faire : rien n'est écrit.
    RienAFaire,
    /// La transformation a abouti mais les blocs sont identiques (demande déjà satisfaite) :
    /// rien n'est écrit, `updatedAt` n'avance pas.
    Inchange(R),
    /// La note a été réécrite (l'avant / après, en boîte : deux éléments entiers).
    Ecrit(R, Box<Modification>),
}

/// Sortie de la transaction de [`Operations::modifier_contenu`] **sans écriture** :
/// [`Magasin::modifier`] réécrit le fichier dès que la fonction rend `Ok`, toute sortie sans
/// écriture passe donc par `Err`.
enum Interruption<R> {
    RienAFaire,
    Inchange(R),
    Erreur(ErreurOperation),
}

impl<R> From<ErreurOperation> for Interruption<R> {
    fn from(erreur: ErreurOperation) -> Self {
        Self::Erreur(erreur)
    }
}

impl<R> From<ErreurMagasin> for Interruption<R> {
    fn from(erreur: ErreurMagasin) -> Self {
        Self::Erreur(erreur.into())
    }
}

impl<R> From<ErreurAcces> for Interruption<R> {
    fn from(erreur: ErreurAcces) -> Self {
        Self::Erreur(erreur.into())
    }
}

/// Les opérations, sur un magasin et le trousseau de la session.
#[derive(Debug, Clone, Copy)]
pub struct Operations<'a> {
    pub(crate) magasin: &'a Magasin,
    pub(crate) trousseau: &'a Trousseau,
}

impl<'a> Operations<'a> {
    pub fn new(magasin: &'a Magasin, trousseau: &'a Trousseau) -> Self {
        Self { magasin, trousseau }
    }

    /// Verrou hérité du parent (`inheritedOwner`) ; le parent doit exister, être un dossier et,
    /// s'il est protégé, être ouvert (`parentIsLocked`).
    fn proprietaire_herite(
        &self,
        base: &[Item],
        parent: Option<&str>,
    ) -> Result<Option<String>, ErreurOperation> {
        let Some(parent) = parent else {
            return Ok(None);
        };
        let dossier = &base[index_de(base, parent)?];
        if !dossier.est_dossier() {
            return Err(ErreurOperation::PasUnDossier {
                id: parent.to_owned(),
            });
        }
        self.trousseau.fermer_perimes(base);
        match &dossier.lock_owner_id {
            Some(porteur) if !self.trousseau.est_ouvert(porteur) => Err(ErreurOperation::DossierVerrouille),
            porteur => Ok(porteur.clone()),
        }
    }

    /// Crée un élément sous `parent` avec ce titre **déjà nettoyé** (vide permis : les notes
    /// rapides tirent leur titre de leur première ligne, FR-028).
    pub(crate) fn creer(
        &self,
        genre: ItemType,
        parent: Option<&str>,
        titre: String,
        couleur: i32,
        blocs: Vec<Block>,
    ) -> Result<String, ErreurOperation> {
        self.creer_rendu(genre, parent, titre, couleur, blocs)
            .map(|i| i.id)
    }

    /// [`Self::creer`], en rendant l'élément tel qu'écrit dans la transaction.
    pub(crate) fn creer_rendu(
        &self,
        genre: ItemType,
        parent: Option<&str>,
        titre: String,
        couleur: i32,
        blocs: Vec<Block>,
    ) -> Result<Item, ErreurOperation> {
        self.creer_rendu_puis(genre, parent, titre, couleur, blocs, |_, _| Ok(()))
    }

    /// [`Self::creer_rendu`], puis `ensuite(base, id)` dans la même transaction, sous le même
    /// verrou, avant l'écriture de `36note.json` ; s'il échoue, rien n'est écrit.
    fn creer_rendu_puis(
        &self,
        genre: ItemType,
        parent: Option<&str>,
        titre: String,
        couleur: i32,
        blocs: Vec<Block>,
        ensuite: impl FnOnce(&[Item], &str) -> Result<(), ErreurOperation>,
    ) -> Result<Item, ErreurOperation> {
        verifier_couleur(couleur)?;
        self.magasin.modifier(|base| {
            let releve = Releve::de(base);
            let porteur = self.proprietaire_herite(base, parent)?;
            let maintenant = maintenant_ms();
            let mut item = Item {
                parent_id: parent.map(str::to_owned),
                genre,
                title: titre,
                color_index: couleur,
                created_at: maintenant,
                updated_at: maintenant,
                lock_owner_id: porteur,
                ..Item::default()
            };
            if item.est_note() {
                item = self.trousseau.preparer_ecriture(&item, blocs)?;
                item.updated_at = maintenant;
            }
            let id = item.id.clone();
            base.push(item);
            let ecrit = self.respecter_coffres(&releve, base, &id)?;
            ensuite(base, &id)?;
            Ok(ecrit)
        })
    }

    /// Règle des coffres (D-028) sur l'état final, dans la transaction, pour l'élément `id`
    /// écrit ; rend l'élément tel qu'il sera écrit (chiffré s'il a fallu). Sur refus, rien n'est
    /// écrit (l'erreur sort de `Magasin::modifier`).
    fn respecter_coffres(
        &self,
        releve: &Releve,
        base: &mut [Item],
        id: &str,
    ) -> Result<Item, ErreurOperation> {
        coffres::faire_respecter(releve, base, [id], self.trousseau)?;
        Ok(trouver(base, id)?.clone())
    }

    /// Crée un dossier (`createFolder`) : id UUID v4, dates à maintenant, verrou hérité du
    /// parent ; titre vide → « Nouveau dossier ». Parent protégé et fermé → `DossierVerrouille`.
    pub fn creer_dossier(
        &self,
        parent: Option<&str>,
        titre: &str,
        couleur: i32,
    ) -> Result<String, ErreurOperation> {
        self.creer_dossier_rendu(parent, titre, couleur).map(|d| d.id)
    }

    /// [`Self::creer_dossier`], en rendant le dossier tel qu'écrit dans la même transaction (pour
    /// le journal de l'IA).
    pub fn creer_dossier_rendu(
        &self,
        parent: Option<&str>,
        titre: &str,
        couleur: i32,
    ) -> Result<Item, ErreurOperation> {
        let titre = match nettoyer_titre(titre) {
            t if t.is_empty() => TITRE_DOSSIER_PAR_DEFAUT.to_owned(),
            t => t,
        };
        self.creer_rendu(ItemType::Folder, parent, titre, couleur, Vec::new())
    }

    /// Crée une note (`createNote`) ; titre vide → « Nouvelle note », sans blocs → un paragraphe
    /// vide. Dans un coffre ouvert, elle naît chiffrée.
    pub fn creer_note(
        &self,
        parent: Option<&str>,
        titre: &str,
        couleur: i32,
        blocs: Vec<Block>,
    ) -> Result<String, ErreurOperation> {
        self.creer_note_rendue(parent, titre, couleur, blocs)
            .map(|n| n.id)
    }

    /// [`Self::creer_note`], en rendant la note telle qu'écrite dans la même transaction (pour le
    /// journal de l'IA).
    pub fn creer_note_rendue(
        &self,
        parent: Option<&str>,
        titre: &str,
        couleur: i32,
        blocs: Vec<Block>,
    ) -> Result<Item, ErreurOperation> {
        let blocs = if blocs.is_empty() {
            vec![Block {
                genre: BlockType::Text,
                ..Block::default()
            }]
        } else {
            blocs
        };
        verifier_bornes(&blocs)?;
        let titre = match nettoyer_titre(titre) {
            t if t.is_empty() => TITRE_NOTE_PAR_DEFAUT.to_owned(),
            t => t,
        };
        self.creer_rendu(ItemType::Note, parent, titre, couleur, blocs)
    }

    /// Crée la page `titre` comme sous-page de `mere`, dans le dossier de sa mère, en **une seule
    /// transaction** (FR-119) : sous le verrou de la création, la relation est écrite dans
    /// `meta-pc.json` juste avant `36note.json`. Une panne entre les deux laisse au pire une
    /// relation vers une page absente, oubliée au nettoyage suivant (D-024) ; jamais une page
    /// créée au premier niveau. Contrôles de [`arborescence::faire_sous_page`] (même endroit,
    /// trois niveaux au plus) : sur refus, rien n'est écrit.
    pub fn creer_sous_page(&self, mere: &str, titre: &str) -> Result<String, ErreurOperation> {
        let parent = self
            .magasin
            .lire()?
            .iter()
            .find(|i| i.id == mere)
            .ok_or_else(|| ErreurOperation::Introuvable { id: mere.to_owned() })?
            .parent_id
            .clone();
        let titre = match nettoyer_titre(titre) {
            t if t.is_empty() => TITRE_NOTE_PAR_DEFAUT.to_owned(),
            t => t,
        };
        let blocs = vec![Block {
            genre: BlockType::Text,
            ..Block::default()
        }];
        let magasin = self.magasin;
        self.creer_rendu_puis(ItemType::Note, parent.as_deref(), titre, 0, blocs, |base, id| {
            magasin
                .modifier_fichier_sous_verrou::<MetaPc, _, ErreurArborescence>(|meta| {
                    arborescence::relier(meta, base, id, mere)
                })
                .map(|_| ())
                .map_err(|e| match e {
                    ErreurArborescence::Magasin(m) => ErreurOperation::Magasin(m),
                    autre => ErreurOperation::Demande {
                        raison: autre.to_string(),
                    },
                })
        })
        .map(|item| item.id)
    }

    /// Modifie un élément et met `updatedAt` à maintenant (`updateItem`).
    fn mettre_a_jour(&self, id: &str, changement: impl FnOnce(&mut Item)) -> Result<(), ErreurOperation> {
        self.magasin.modifier(|base| {
            let item = trouver(base, id)?;
            changement(item);
            item.updated_at = maintenant_ms();
            Ok(())
        })
    }

    /// Renomme (`rename`) ; le titre est nettoyé ([`nettoyer_titre`]) et peut rester vide.
    pub fn renommer(&self, id: &str, titre: &str) -> Result<(), ErreurOperation> {
        let titre = nettoyer_titre(titre);
        self.mettre_a_jour(id, |item| item.title = titre)
    }

    /// Change la couleur (`setColor`), index de la palette de 0 à 28.
    pub fn colorer(&self, id: &str, couleur: i32) -> Result<(), ErreurOperation> {
        verifier_couleur(couleur)?;
        self.mettre_a_jour(id, |item| item.color_index = couleur)
    }

    /// Épingle ou désépingle (`togglePinned`, ici avec la valeur voulue).
    pub fn epingler(&self, id: &str, epingle: bool) -> Result<(), ErreurOperation> {
        self.mettre_a_jour(id, |item| item.pinned = epingle)
    }

    /// Rend une note temporaire (date d'expiration en ms) ou permanente (`setExpiry`).
    pub fn definir_expiration(&self, id: &str, expiration: Option<i64>) -> Result<(), ErreurOperation> {
        self.mettre_a_jour(id, |item| item.expires_at = expiration)
    }

    /// Rang dans le classement manuel (`Item.position`).
    pub fn definir_position(&self, id: &str, position: i32) -> Result<(), ErreurOperation> {
        self.mettre_a_jour(id, |item| item.position = position)
    }

    /// Rangs du classement manuel de plusieurs éléments frères en **une seule** transaction
    /// (FR-119) : tout l'ordre est écrit, ou rien (élément absent : rien n'est écrit).
    pub fn definir_positions(&self, positions: &[(String, i32)]) -> Result<(), ErreurOperation> {
        self.magasin.modifier(|base| {
            let maintenant = maintenant_ms();
            for (id, position) in positions {
                let item = trouver(base, id)?;
                item.position = *position;
                item.updated_at = maintenant;
            }
            Ok(())
        })
    }

    /// Ajoute `blocs` au début ou à la fin du contenu d'une note, en **une seule** transaction
    /// (aucune écriture concurrente perdue), bornes vérifiées sur le contenu obtenu ; chiffré si
    /// la note est protégée et ouverte, `Verrouille` si elle est fermée. Rend l'avant et l'après.
    pub fn ajouter_blocs(
        &self,
        id: &str,
        blocs: Vec<Block>,
        au_debut: bool,
    ) -> Result<Modification, ErreurOperation> {
        self.magasin.modifier(|base| {
            let releve = Releve::de(base);
            let item = trouver(base, id)?;
            if !item.est_note() {
                return Err(ErreurOperation::PasUneNote { id: id.to_owned() });
            }
            let actuel = self.trousseau.blocs_de(item).ok_or(ErreurOperation::Verrouille)?;
            let contenu = if au_debut {
                blocs.into_iter().chain(actuel).collect()
            } else {
                actuel.into_iter().chain(blocs).collect::<Vec<_>>()
            };
            verifier_bornes(&contenu)?;
            let avant = item.clone();
            *item = self.trousseau.preparer_ecriture(item, contenu)?;
            let apres = self.respecter_coffres(&releve, base, id)?;
            Ok(Modification {
                avant: Some(avant),
                apres,
            })
        })
    }

    /// Crée une note rapide d'après ce texte affiché, comme
    /// [`creer_note_rapide`](Self::creer_note_rapide) (même règle D-001 : première ligne = titre,
    /// suivantes = corps), en rendant la note telle qu'écrite dans la transaction (journal de
    /// l'IA, FR-050).
    pub fn creer_note_rapide_rendue(&self, texte: &str) -> Result<Item, ErreurOperation> {
        let dossier = self.dossier_rapide()?;
        let (titre, corps) = crate::rapide::separer_titre(crate::rapide::blocs_depuis_texte(texte));
        verifier_bornes(&corps)?;
        self.creer_rendu(ItemType::Note, Some(&dossier), titre, 0, corps)
    }

    /// Ajoute `texte` à la fin d'une note (FR-050) : en lignes supplémentaires du dernier bloc
    /// s'il est un paragraphe, sinon dans un nouveau paragraphe ; une seule transaction, bornes
    /// et coffres vérifiés. `\r\n` devient `\n`.
    pub fn ajouter_lignes(&self, id: &str, texte: &str) -> Result<Modification, ErreurOperation> {
        let texte = texte.replace("\r\n", "\n");
        self.magasin.modifier(|base| {
            let releve = Releve::de(base);
            let item = trouver(base, id)?;
            if !item.est_note() {
                return Err(ErreurOperation::PasUneNote { id: id.to_owned() });
            }
            let mut blocs = self.trousseau.blocs_de(item).ok_or(ErreurOperation::Verrouille)?;
            match blocs.last_mut() {
                Some(dernier) if dernier.genre == BlockType::Text && dernier.table.is_none() => {
                    dernier.text.push('\n');
                    dernier.text.push_str(&texte);
                }
                _ => blocs.push(Block {
                    genre: BlockType::Text,
                    text: texte.clone(),
                    ..Block::default()
                }),
            }
            verifier_bornes(&blocs)?;
            let avant = item.clone();
            *item = self.trousseau.preparer_ecriture(item, blocs)?;
            let apres = self.respecter_coffres(&releve, base, id)?;
            Ok(Modification {
                avant: Some(avant),
                apres,
            })
        })
    }

    /// Modifie le contenu (les blocs en clair) d'une note par `transformation`, en une seule
    /// transaction (outils `mettre_en_forme`, tableaux… du connecteur, FR-069 / FR-070).
    ///
    /// - `Ok(None)` de la transformation → [`IssueContenu::RienAFaire`] ;
    /// - blocs identiques après elle → [`IssueContenu::Inchange`] : une demande déjà satisfaite
    ///   (gras déjà posé, texte déjà dans la cellule) ne réécrit pas le fichier, n'avance pas
    ///   `updatedAt` et ne donne rien à journaliser ;
    /// - sinon bornes, chiffrement pour le coffre et règle des coffres (D-028), puis écriture :
    ///   [`IssueContenu::Ecrit`] avec l'avant / après.
    ///
    /// Dans les deux premiers cas **rien n'est écrit**, y compris quand c'est dans la
    /// transaction que la transformation renonce (une seule évaluation, sous le verrou : pas de
    /// course entre une lecture préalable et l'écriture). Note verrouillée → `Verrouille` ;
    /// refus de la transformation → [`ErreurOperation::Demande`].
    pub fn modifier_contenu<R>(
        &self,
        id: &str,
        transformation: impl FnOnce(&mut Vec<Block>) -> Result<Option<R>, ErreurOperation>,
    ) -> Result<IssueContenu<R>, ErreurOperation> {
        let ecrit = self.magasin.modifier(|base| {
            let releve = Releve::de(base);
            let item = trouver(base, id)?;
            if !item.est_note() {
                return Err(Interruption::Erreur(ErreurOperation::PasUneNote {
                    id: id.to_owned(),
                }));
            }
            let initiaux = self.trousseau.blocs_de(item).ok_or(ErreurOperation::Verrouille)?;
            let mut blocs = initiaux.clone();
            let Some(resultat) = transformation(&mut blocs)? else {
                return Err(Interruption::RienAFaire);
            };
            if blocs == initiaux {
                return Err(Interruption::Inchange(resultat));
            }
            verifier_bornes(&blocs)?;
            let avant = item.clone();
            *item = self.trousseau.preparer_ecriture(item, blocs)?;
            let apres = self.respecter_coffres(&releve, base, id)?;
            Ok((
                resultat,
                Modification {
                    avant: Some(avant),
                    apres,
                },
            ))
        });
        match ecrit {
            Ok((resultat, modification)) => Ok(IssueContenu::Ecrit(resultat, Box::new(modification))),
            Err(Interruption::RienAFaire) => Ok(IssueContenu::RienAFaire),
            Err(Interruption::Inchange(resultat)) => Ok(IssueContenu::Inchange(resultat)),
            Err(Interruption::Erreur(erreur)) => Err(erreur),
        }
    }

    /// Remplace `chercher` par `remplacer` dans le contenu d'une note (texte des blocs, légendes
    /// et cellules ; portions recalées), en une seule transaction. `tout` : toutes les
    /// occurrences, sinon la première ; `casse` : respecter les majuscules. Rend le nombre de
    /// remplacements et, si la note a changé, l'avant et l'après. Aucune occurrence, ou texte
    /// remplacé par lui-même : rien n'est écrit ([`Self::modifier_contenu`]).
    pub fn remplacer_texte(
        &self,
        id: &str,
        chercher: &str,
        remplacer: &str,
        tout: bool,
        casse: bool,
    ) -> Result<(usize, Option<Modification>), ErreurOperation> {
        if chercher.is_empty() {
            return Ok((0, None));
        }
        let limite = if tout { usize::MAX } else { 1 };
        let issue = self.modifier_contenu(id, |blocs| {
            let nombre = remplacer_dans_blocs(blocs, chercher, remplacer, limite, casse);
            Ok((nombre > 0).then_some(nombre))
        })?;
        Ok(match issue {
            IssueContenu::RienAFaire => (0, None),
            // Remplacé par lui-même (« a » par « a ») : rien d'écrit.
            IssueContenu::Inchange(nombre) => (nombre, None),
            IssueContenu::Ecrit(nombre, modification) => (nombre, Some(*modification)),
        })
    }

    /// Écrit le contenu d'une note par le trousseau : `imageIds` recalculé, chiffré si la note est
    /// protégée ; verrouillée → `Verrouille`, rien n'est modifié.
    pub fn ecrire_blocs(&self, id: &str, blocs: Vec<Block>) -> Result<(), ErreurOperation> {
        verifier_bornes(&blocs)?;
        self.magasin.modifier(|base| {
            self.trousseau.fermer_perimes(base);
            let item = trouver(base, id)?;
            if !item.est_note() {
                return Err(ErreurOperation::PasUneNote { id: id.to_owned() });
            }
            *item = self.trousseau.preparer_ecriture(item, blocs)?;
            Ok(())
        })
    }

    /// Enfants directs d'un dossier (`None` = racine), lus dans l'instantané du magasin.
    pub fn enfants(&self, parent: Option<&str>) -> Result<Vec<Item>, ErreurOperation> {
        let base = self.magasin.lire()?;
        Ok(enfants_dans(&base, parent).into_iter().cloned().collect())
    }

    /// Tous les descendants d'un élément (vide s'il n'en a pas) ; élément inconnu → `Introuvable`.
    pub fn descendants(&self, id: &str) -> Result<Vec<Item>, ErreurOperation> {
        let base = self.magasin.lire()?;
        index_de(&base, id)?;
        Ok(descendants_dans(&base, id).into_iter().cloned().collect())
    }

    /// Retire les éléments dont `expiresAt <= maintenant` et les descendants d'un dossier expiré
    /// (`purgeExpired`, définitif : D-010). Le trousseau oublie ces éléments et les fichiers
    /// d'images dont plus aucun élément restant ni aucune entrée de la corbeille ne se sert sont
    /// effacés ; chaque élément retiré laisse un avis de suppression `expiration` (FR-074). Rend
    /// les ids retirés.
    ///
    /// Rien d'échu : rien n'est écrit. Appelée toutes les minutes, elle remplacerait sinon la
    /// copie de secours par l'état courant, et l'état d'avant la dernière écriture ne serait
    /// plus jamais là pour servir.
    pub fn purger_expirees(&self, maintenant: i64) -> Result<Vec<String>, ErreurOperation> {
        let echu = |i: &Item| i.expires_at.is_some_and(|e| e <= maintenant);
        if !self.magasin.lire()?.iter().any(echu) {
            return Ok(Vec::new());
        }
        let (retires, images_orphelines) = self.magasin.modifier(|base| {
            let mut ids: HashSet<String> = HashSet::new();
            for item in base.iter().filter(|i| echu(i)) {
                ids.insert(item.id.clone());
                if item.est_dossier() {
                    ids.extend(descendants_dans(base, &item.id).into_iter().map(|d| d.id.clone()));
                }
            }
            let retires: Vec<String> = base
                .iter()
                .filter(|i| ids.contains(&i.id))
                .map(|i| i.id.clone())
                .collect();
            let images_partantes: Vec<String> = base
                .iter()
                .filter(|i| ids.contains(&i.id))
                .flat_map(|i| i.image_ids.iter().cloned())
                .collect();
            // Avis de suppression (FR-074), dans la même transaction, avant `36note.json`.
            crate::suppressions::noter_sous_verrou(
                self.magasin.emplacement(),
                &retires,
                crate::suppressions::ORIGINE_EXPIRATION,
                maintenant,
            )?;
            base.retain(|i| !ids.contains(&i.id));
            let encore_servies: HashSet<&String> = base.iter().flat_map(|i| &i.image_ids).collect();
            let orphelines: Vec<String> = images_partantes
                .into_iter()
                .filter(|id| !encore_servies.contains(id))
                .collect();
            Ok::<_, ErreurOperation>((retires, orphelines))
        })?;
        if !retires.is_empty() {
            self.trousseau.oublier(&retires);
            crate::traces::oublier_supprimes(self.magasin, &retires.iter().cloned().collect());
            // Une image encore citée par une entrée de la corbeille reste (FR-013).
            let corbeille = self.magasin.lire_fichier::<Corbeille>()?.valeur;
            let gardees = images_de_la_corbeille(&corbeille);
            let orphelines = images_orphelines.iter().filter(|id| !gardees.contains(*id));
            images::effacer(self.magasin.emplacement().racine(), orphelines);
        }
        Ok(retires)
    }
}

fn verifier_couleur(index: i32) -> Result<(), ErreurOperation> {
    if usize::try_from(index).is_ok_and(|i| i < PALETTE_TAILLE) {
        Ok(())
    } else {
        Err(ErreurOperation::CouleurInvalide { index })
    }
}

// ---------------------------------------------------------------- remplacement de texte

/// Remplace au plus `limite` occurrences dans les blocs, dans l'ordre du contenu (texte du bloc,
/// puis cellules ligne par ligne) ; rend le nombre de remplacements.
pub fn remplacer_dans_blocs(
    blocs: &mut [Block],
    chercher: &str,
    remplacer: &str,
    limite: usize,
    casse: bool,
) -> usize {
    let mut fait = 0;
    for bloc in blocs.iter_mut() {
        if fait >= limite {
            break;
        }
        let (texte, spans, n) =
            remplacer_dans_texte(&bloc.text, &bloc.spans, chercher, remplacer, limite - fait, casse);
        if n > 0 {
            bloc.text = texte;
            bloc.spans = spans;
            fait += n;
        }
        if let Some(table) = bloc.table.as_mut() {
            for (ligne, cellules) in table.rows.iter_mut().enumerate() {
                for (colonne, cellule) in cellules.iter_mut().enumerate() {
                    if fait >= limite {
                        return fait;
                    }
                    let cle = TableData::cle_cellule(ligne, colonne);
                    let spans = table.cell_spans.get(&cle).cloned().unwrap_or_default();
                    let (texte, spans, n) =
                        remplacer_dans_texte(cellule, &spans, chercher, remplacer, limite - fait, casse);
                    if n > 0 {
                        *cellule = texte;
                        if spans.is_empty() {
                            table.cell_spans.remove(&cle);
                        } else {
                            table.cell_spans.insert(cle, spans);
                        }
                        fait += n;
                    }
                }
            }
        }
    }
    fait
}

/// Même caractère, majuscules comprises ou non.
fn meme_caractere(a: char, b: char, casse: bool) -> bool {
    a == b || (!casse && a.to_lowercase().eq(b.to_lowercase()))
}

/// Remplace au plus `limite` occurrences (sans chevauchement, de gauche à droite) dans `texte`,
/// en recalant les portions (positions UTF-16) ; rend le texte, les portions et le nombre.
pub fn remplacer_dans_texte(
    texte: &str,
    spans: &[StyleSpan],
    chercher: &str,
    remplacer: &str,
    limite: usize,
    casse: bool,
) -> (String, Vec<StyleSpan>, usize) {
    let aiguille: Vec<char> = chercher.chars().collect();
    let caracteres: Vec<(usize, char)> = texte.char_indices().collect();
    if aiguille.is_empty() || limite == 0 || caracteres.len() < aiguille.len() {
        return (texte.to_owned(), spans.to_vec(), 0);
    }
    // Occurrences : (octet de début, octet de fin).
    let mut trouvees: Vec<(usize, usize)> = Vec::new();
    let mut i = 0;
    while i + aiguille.len() <= caracteres.len() && trouvees.len() < limite {
        let correspond = aiguille
            .iter()
            .enumerate()
            .all(|(k, &c)| meme_caractere(caracteres[i + k].1, c, casse));
        if correspond {
            let debut = caracteres[i].0;
            let fin = caracteres
                .get(i + aiguille.len())
                .map_or(texte.len(), |(o, _)| *o);
            trouvees.push((debut, fin));
            i += aiguille.len();
        } else {
            i += 1;
        }
    }
    if trouvees.is_empty() {
        return (texte.to_owned(), spans.to_vec(), 0);
    }
    let mut resultat = String::with_capacity(texte.len());
    let mut precedent = 0;
    for &(debut, fin) in &trouvees {
        resultat.push_str(&texte[precedent..debut]);
        resultat.push_str(remplacer);
        precedent = fin;
    }
    resultat.push_str(&texte[precedent..]);

    // Portions : de la dernière occurrence à la première, les positions des précédentes ne
    // bougent pas.
    let unites = |t: &str| t.encode_utf16().count();
    let inseres = unites(remplacer);
    let mut longueur = unites(texte);
    let mut portions = spans.to_vec();
    for &(debut, fin) in trouvees.iter().rev() {
        let retires = unites(&texte[debut..fin]);
        longueur = longueur - retires + inseres;
        portions = crate::styles::decaler(&portions, unites(&texte[..debut]), retires, inseres, longueur);
    }
    let n = trouvees.len();
    (resultat, portions, n)
}
