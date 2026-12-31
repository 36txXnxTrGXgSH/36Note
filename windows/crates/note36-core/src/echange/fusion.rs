//! Fusion d'une sauvegarde importée avec les notes présentes (FR-017), portage exact de
//! `data/exchange/DocumentMerge.kt` et de l'application du résultat par
//! `NotesViewModel.mergeDocument` / `applyRoutedImport`.
//!
//! Un dossier est reconnu par son identifiant (il garde alors le nom et la place qu'il a ici), sinon par son chemin complet.
//! Le chemin complet : même chaîne de dossiers, même nom normalisé (minuscules, suffixes
//! « (importé) » retirés). Reconnu par son identifiant, il doit être un dossier des deux côtés, au
//! même mot de passe s'il est protégé.
//!
//! Une note du fichier est reconnue, parmi celles en place qu'aucune autre n'a déjà prises, à la
//! première de ces marques (mêmes règles qu'Android) :
//! 1. même identifiant (elle reste alors où elle est, même rangée ailleurs depuis) ;
//! 2. même dossier, même titre, contenu identique ;
//! 3. même dossier, même titre, même date de création ;
//! 4. même dossier et même titre, si le titre n'y désigne qu'une note de chaque côté ;
//! 5. sinon elle est **ajoutée** : deux « Sans titre » ne se remplacent jamais au hasard.
//!
//! La version gardée d'une note reconnue dépend de la [`Strategie`]. Un contenu protégé n'est
//! repris que si les deux côtés partagent la même clé ; sinon la version importée est ajoutée à
//! côté, suffixée « (importé) », jamais perdue. Un élément ajouté garde l'identifiant du fichier
//! s'il est libre : avec un nouveau, la synchronisation suivante le doublerait des deux côtés.
//!
//! Ici les dates **servent** à décider (stratégie « plus récente ») : c'est l'import d'un
//! fichier, pas la synchronisation (cahier § 3), qui elle ne décide jamais sur les dates.

#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

use super::{ErreurEchange, ImagesInstallees, lire_document};
use crate::coffres::{self, ErreurCoffre, Releve, porteur_de};
use crate::images;
use crate::magasin::{ErreurMagasin, Magasin, maintenant_ms};
use crate::modele::{Block, Item, Note36Document, nouvel_id};
use crate::suppressions;
use crate::trousseau::Trousseau;

/// Suffixe d'une copie importée à côté d'un contenu protégé non interchangeable.
pub const SUFFIXE_IMPORTE: &str = " (importé)";

/// Que faire quand un élément importé existe déjà au même endroit (`MergeStrategy`) ?
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Strategie {
    /// `NEWEST` : la date de modification départage, élément par élément.
    PlusRecente,
    /// `REPLACE` : la sauvegarde l'emporte.
    Remplacer,
    /// `KEEP_MINE` : seuls les éléments absents sont ajoutés.
    GarderLesMiennes,
}

impl Strategie {
    /// Les trois choix, dans l'ordre où Android les propose.
    pub const TOUTES: [Strategie; 3] = [Self::PlusRecente, Self::Remplacer, Self::GarderLesMiennes];

    /// Libellé du choix (`MergeStrategy.label`).
    pub fn libelle(self) -> &'static str {
        match self {
            Self::PlusRecente => "Garder la version la plus récente",
            Self::Remplacer => "Remplacer par le fichier importé",
            Self::GarderLesMiennes => "Garder mes notes actuelles",
        }
    }

    /// Explication du choix (`MergeStrategy.detail`).
    pub fn detail(self) -> &'static str {
        match self {
            Self::PlusRecente => "Compare les dates de modification, élément par élément.",
            Self::Remplacer => "La sauvegarde écrase les versions présentes sur cet appareil.",
            Self::GarderLesMiennes => "Seuls les éléments absents de cet appareil sont ajoutés.",
        }
    }
}

/// Résultat d'une fusion (`DocumentMerge.Result`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Resultat {
    /// Nouveaux éléments à ajouter.
    pub inseres: Vec<Item>,
    /// Éléments existants remplacés, par identifiant.
    pub remplaces: BTreeMap<String, Item>,
    /// Notes déjà présentes, gardées telles quelles.
    pub ignores: usize,
    /// Dossiers rejoints sans modification.
    pub rejoints: usize,
    /// Notes du fichier dont le contenu existait déjà : les seuls cas où la stratégie change
    /// quelque chose. Un dossier simplement rejoint n'est pas un conflit.
    pub conflits: usize,
}

impl Resultat {
    /// `changeCount` : éléments ajoutés ou remplacés.
    pub fn nombre_de_changements(&self) -> usize {
        self.inseres.len() + self.remplaces.len()
    }
}

/// Clé de chemin : parent final, nature, nom normalisé.
type CleChemin = (Option<String>, bool, String);

fn egal_sans_casse(a: char, b: char) -> bool {
    a == b || a.to_uppercase().eq(b.to_uppercase()) || a.to_lowercase().eq(b.to_lowercase())
}

/// `nom` privé d'un suffixe « (importé) » final, casse ignorée.
fn sans_suffixe(nom: &str) -> Option<&str> {
    let longueur = SUFFIXE_IMPORTE.chars().count();
    let (debut, _) = nom.char_indices().rev().nth(longueur - 1)?;
    let fin = &nom[debut..];
    fin.chars()
        .zip(SUFFIXE_IMPORTE.chars())
        .all(|(a, b)| egal_sans_casse(a, b))
        .then(|| &nom[..debut])
}

/// `normalizeName` : bords sans espaces, suffixes « (importé) » retirés, minuscules.
fn nom_normalise(titre: &str) -> String {
    let mut nom = titre.trim();
    while let Some(reste) = sans_suffixe(nom) {
        nom = reste.trim();
    }
    nom.to_lowercase()
}

fn cle_de(parent: Option<&str>, item: &Item) -> CleChemin {
    (
        parent.map(str::to_owned),
        item.est_dossier(),
        nom_normalise(&item.title),
    )
}

/// Même contenu, identifiants des blocs mis à part (ils ne se voient pas).
fn meme_contenu(a: &Item, b: &Item) -> bool {
    let sans_id = |bloc: &Block| Block {
        id: String::new(),
        ..bloc.clone()
    };
    a.encrypted == b.encrypted
        && a.blocks.len() == b.blocks.len()
        && a.blocks
            .iter()
            .zip(&b.blocks)
            .all(|(x, y)| sans_id(x) == sans_id(y))
}

/// Une échéance venue du fichier n'est reprise que si elle est encore à venir (`futureExpiry`) :
/// une échéance passée effacerait le contenu quelques secondes plus tard.
fn echeance_future(importee: Option<i64>, actuelle: Option<i64>, maintenant: i64) -> Option<i64> {
    importee.filter(|&e| e > maintenant).or(actuelle)
}

/// Identifiant tel que 36Note en tire (UUID à tirets) : un autre, venu d'un fichier retouché,
/// serait refusé par la synchronisation.
fn a_la_forme_d_un_uuid(id: &str) -> bool {
    id.len() == 36 && uuid::Uuid::try_parse(id).is_ok()
}

/// Éléments d'un document tels que [`fusionner`] les attend : identifiants du fichier gardés,
/// uniques (le double d'un fichier retouché en reçoit un neuf) ; un parent absent du fichier est
/// oublié, un porteur absent remplacé par l'élément lui-même.
fn a_fusionner(items: &[Item]) -> Vec<Item> {
    let connus: HashSet<&str> = items.iter().map(|i| i.id.as_str()).collect();
    let mut vus = HashSet::new();
    items
        .iter()
        .map(|item| {
            let id = if vus.insert(item.id.as_str()) {
                item.id.clone()
            } else {
                nouvel_id()
            };
            let lock_owner_id = item.lock_owner_id.as_ref().map(|porteur| {
                if *porteur != item.id && connus.contains(porteur.as_str()) {
                    porteur.clone()
                } else {
                    id.clone()
                }
            });
            Item {
                id,
                parent_id: item
                    .parent_id
                    .clone()
                    .filter(|parent| connus.contains(parent.as_str())),
                lock_owner_id,
                ..item.clone()
            }
        })
        .collect()
}

/// Fusionne `importes` (identifiants uniques) dans `existants`
/// (`DocumentMerge.merge`). `destination` : dossier d'accueil des éléments sans parent ;
/// `porteur_destination` : porteur du mot de passe qui protège ce dossier, si sa clé est connue
/// (les éléments importés y sont adoptés : sans cette information ils seraient dupliqués à
/// chaque import).
pub fn fusionner(
    importes: &[Item],
    existants: &[Item],
    destination: Option<&str>,
    porteur_destination: Option<&str>,
    strategie: Strategie,
) -> Resultat {
    fusionner_avec(
        importes,
        existants,
        destination,
        porteur_destination,
        strategie,
        maintenant_ms(),
        &mut nouvel_id,
    )
}

/// [`fusionner`] avec l'heure et la fabrique d'identifiants données (tests).
pub fn fusionner_avec(
    importes: &[Item],
    existants: &[Item],
    destination: Option<&str>,
    porteur_destination: Option<&str>,
    strategie: Strategie,
    maintenant: i64,
    nouvel_id: &mut dyn FnMut() -> String,
) -> Resultat {
    if importes.is_empty() {
        return Resultat::default();
    }
    let par_id: HashMap<&str, &Item> = importes.iter().map(|i| (i.id.as_str(), i)).collect();

    // Parents avant enfants : le chemin d'un élément dépend de celui de son parent.
    let mut ordre: Vec<&Item> = Vec::with_capacity(importes.len());
    let mut vus: HashSet<&str> = HashSet::new();
    for item in importes {
        let mut chaine = Vec::new();
        let mut courant = Some(item);
        while let Some(element) = courant {
            if !vus.insert(&element.id) {
                break;
            }
            chaine.push(element);
            courant = element
                .parent_id
                .as_deref()
                .and_then(|parent| par_id.get(parent).copied());
        }
        ordre.extend(chaine.into_iter().rev());
    }

    // Dossiers d'abord : la place d'une note, et le nombre de ses homonymes, en dépendent.
    let (dossiers, notes): (Vec<&Item>, Vec<&Item>) = ordre.into_iter().partition(|i| i.est_dossier());

    let mut etat = Fusion {
        dossiers: HashMap::new(),
        ids: existants.iter().map(|i| i.id.clone()).collect(),
        inseres: Vec::new(),
        positions_inserees: HashMap::new(),
        remplaces: BTreeMap::new(),
        correspondance: HashMap::new(),
        porteurs_compatibles: porteur_destination.map(str::to_owned).into_iter().collect(),
        maintenant,
    };
    let dossiers_en_place: HashMap<&str, &Item> = (existants.iter().filter(|i| i.est_dossier()))
        .map(|i| (i.id.as_str(), i))
        .collect();
    // Index des dossiers en place, tenu à jour au fil de la fusion.
    for item in existants.iter().filter(|i| i.est_dossier()) {
        etat.dossiers
            .insert(cle_de(item.parent_id.as_deref(), item), item.clone());
    }
    let (mut ignores, mut rejoints, mut conflits) = (0, 0, 0);

    let gagne = |item: &Item, present: &Item| match strategie {
        Strategie::Remplacer => true,
        Strategie::GarderLesMiennes => false,
        Strategie::PlusRecente => item.updated_at > present.updated_at,
    };

    for item in dossiers {
        let parent_final = etat
            .nouvel_id_de(item.parent_id.as_deref())
            .or_else(|| destination.map(str::to_owned));
        let meme_id = (dossiers_en_place.get(item.id.as_str()).copied())
            .filter(|present| etat.interchangeable(item, present, porteur_destination))
            // Un autre dossier du fichier a pu le rejoindre par son chemin, et le mettre à jour.
            .map(|present| etat.remplaces.get(&present.id).unwrap_or(present));
        let present = meme_id.or_else(|| etat.dossiers.get(&cle_de(parent_final.as_deref(), item)));
        let Some(present) = present.cloned() else {
            etat.inserer(item, parent_final, false, nouvel_id);
            continue;
        };
        if !etat.interchangeable(item, &present, porteur_destination) {
            // Le contenu protégé en place n'est pas touché : la version importée est ajoutée à
            // côté plutôt que perdue.
            etat.inserer(item, parent_final, true, nouvel_id);
            continue;
        }
        etat.correspondance.insert(item.id.clone(), present.id.clone());
        if present.lock.is_some() || item.lock.is_some() {
            etat.porteurs_compatibles.insert(present.id.clone());
        }
        if gagne(item, &present) {
            let mis_a_jour = Item {
                color_index: item.color_index,
                expires_at: echeance_future(item.expires_at, present.expires_at, maintenant),
                updated_at: item.updated_at,
                opened_at: present.opened_at.max(item.opened_at),
                ..present.clone()
            };
            etat.remplacer_dossier(mis_a_jour);
        } else {
            rejoints += 1;
        }
    }

    // Notes en place, par identifiant et par chemin. `prises` : celles déjà reconnues ; une note
    // que le fichier désigne par son identifiant est réservée à celle-là.
    let notes_en_place: Vec<&Item> = existants.iter().filter(|i| i.est_note()).collect();
    let en_place: HashMap<&str, &Item> = notes_en_place.iter().map(|i| (i.id.as_str(), *i)).collect();
    let mut homonymes_en_place: HashMap<CleChemin, Vec<&Item>> = HashMap::new();
    for note in &notes_en_place {
        homonymes_en_place
            .entry(cle_de(note.parent_id.as_deref(), note))
            .or_default()
            .push(note);
    }
    let ids_du_fichier: HashSet<&str> = notes.iter().map(|i| i.id.as_str()).collect();
    let mut prises: HashSet<&str> = HashSet::new();

    let placees: Vec<(&Item, Option<String>)> = notes
        .into_iter()
        .map(|item| {
            let parent = etat.nouvel_id_de(item.parent_id.as_deref());
            (item, parent.or_else(|| destination.map(str::to_owned)))
        })
        .collect();
    let mut homonymes_du_fichier: HashMap<CleChemin, Vec<&Item>> = HashMap::new();
    for (item, parent_final) in &placees {
        homonymes_du_fichier
            .entry(cle_de(parent_final.as_deref(), item))
            .or_default()
            .push(item);
    }

    for (item, parent_final) in placees {
        let cle = cle_de(parent_final.as_deref(), item);
        let homonymes = homonymes_en_place.get(&cle).map_or(&[][..], Vec::as_slice);
        let memes_titres = &homonymes_du_fichier[&cle];
        let meme_id = en_place.get(item.id.as_str()).copied();
        // Le contenu chiffré ne se reprend que si les deux côtés ont la même clé.
        let reprenable = |present: &&Item| etat.interchangeable(item, present, porteur_destination);
        let libres: Vec<&Item> = homonymes
            .iter()
            .copied()
            .filter(|p| !prises.contains(p.id.as_str()) && !ids_du_fichier.contains(p.id.as_str()))
            .filter(reprenable)
            .collect();
        let meme_creation = |autre: &&&Item| item.created_at > 0 && autre.created_at == item.created_at;
        let present = meme_id
            .filter(reprenable)
            .or_else(|| libres.iter().copied().find(|p| meme_contenu(p, item)))
            .or_else(|| {
                let mut creees = libres.iter().filter(meme_creation);
                let seule = creees.next().filter(|_| creees.next().is_none())?;
                (memes_titres.iter().filter(meme_creation).count() == 1).then_some(*seule)
            })
            .or_else(|| {
                let seule = homonymes.len() == 1 && memes_titres.len() == 1;
                libres.first().copied().filter(|_| seule)
            });

        let Some(present) = present else {
            // À côté d'un contenu protégé non repris : nommée « (importé) ».
            let protege = homonymes.iter().copied().chain(meme_id).any(|p| !reprenable(&p));
            etat.inserer(item, parent_final, protege, nouvel_id);
            continue;
        };
        prises.insert(present.id.as_str());
        conflits += 1;
        if gagne(item, present) {
            let mis_a_jour = Item {
                id: present.id.clone(),
                // Sa place reste celle de l'appareil : dossier, rang, épingle.
                parent_id: present.parent_id.clone(),
                position: present.position,
                pinned: present.pinned,
                // Le verrou reste celui de l'appareil : lui seul connaît son empreinte
                // biométrique et le mode de reverrouillage choisi ici.
                lock: present.lock.clone().or_else(|| item.lock.clone()),
                lock_owner_id: present
                    .lock_owner_id
                    .clone()
                    .or_else(|| etat.nouvel_id_de(item.lock_owner_id.as_deref())),
                expires_at: echeance_future(item.expires_at, present.expires_at, maintenant),
                ..item.clone()
            };
            etat.remplaces.insert(present.id.clone(), mis_a_jour);
        } else {
            ignores += 1;
        }
        etat.correspondance.insert(item.id.clone(), present.id.clone());
    }

    // Les identifiants ayant changé, les renvois au porteur du mot de passe suivent.
    let correspondance = etat.correspondance;
    let renvoyer = |mut item: Item| {
        if let Some(nouveau) = item.lock_owner_id.as_ref().and_then(|p| correspondance.get(p)) {
            item.lock_owner_id = Some(nouveau.clone());
        }
        item
    };
    Resultat {
        inseres: etat.inseres.into_iter().map(renvoyer).collect(),
        remplaces: etat
            .remplaces
            .into_iter()
            .map(|(id, item)| (id, renvoyer(item)))
            .collect(),
        ignores,
        rejoints,
        conflits,
    }
}

/// État d'une fusion en cours.
struct Fusion {
    /// Dossiers en place ou ajoutés, par chemin.
    dossiers: HashMap<CleChemin, Item>,
    /// Identifiants déjà pris, en place ou ajoutés.
    ids: HashSet<String>,
    inseres: Vec<Item>,
    positions_inserees: HashMap<String, usize>,
    remplaces: BTreeMap<String, Item>,
    /// Identifiant du fichier → identifiant final (ajouté ou rejoint).
    correspondance: HashMap<String, String>,
    /// Porteurs dont la clé est la même des deux côtés : le contenu chiffré du fichier se
    /// déchiffre alors avec le mot de passe déjà connu.
    porteurs_compatibles: HashSet<String>,
    maintenant: i64,
}

impl Fusion {
    fn nouvel_id_de(&self, id: Option<&str>) -> Option<String> {
        id.and_then(|id| self.correspondance.get(id).cloned())
    }

    /// `item` peut-il prendre la place de `present` ? Le contenu chiffré ne se reprend que si
    /// les deux côtés ont la même clé. Un élément importé sans protection qui arrive dans un
    /// dossier protégé y sera adopté : c'est bien le même élément.
    fn interchangeable(&self, item: &Item, present: &Item, porteur_destination: Option<&str>) -> bool {
        if !item.est_protege() && !present.est_protege() {
            true
        } else if item.lock.is_some() || present.lock.is_some() {
            // Verrou propre : même sel et même jeton = même mot de passe.
            match (&item.lock, &present.lock) {
                (Some(a), Some(b)) => a.salt == b.salt && a.check == b.check,
                _ => false,
            }
        } else {
            // Protection héritée : le porteur doit être le même des deux côtés.
            self.nouvel_id_de(item.lock_owner_id.as_deref())
                .or_else(|| porteur_destination.map(str::to_owned))
                .is_some_and(|p| {
                    present.lock_owner_id.as_deref() == Some(p.as_str())
                        && self.porteurs_compatibles.contains(&p)
                })
        }
    }

    fn inserer(
        &mut self,
        item: &Item,
        parent_final: Option<String>,
        suffixe: bool,
        nouvel_id: &mut dyn FnMut() -> String,
    ) {
        let libre = a_la_forme_d_un_uuid(&item.id) && !self.ids.contains(&item.id);
        let mut neuf = Item {
            id: if libre { item.id.clone() } else { nouvel_id() },
            parent_id: parent_final,
            expires_at: echeance_future(item.expires_at, None, self.maintenant),
            ..item.clone()
        };
        if suffixe {
            neuf.title.push_str(SUFFIXE_IMPORTE);
        }
        self.ids.insert(neuf.id.clone());
        self.positions_inserees
            .insert(neuf.id.clone(), self.inseres.len());
        if neuf.est_dossier() {
            self.dossiers
                .insert(cle_de(neuf.parent_id.as_deref(), &neuf), neuf.clone());
        }
        self.correspondance.insert(item.id.clone(), neuf.id.clone());
        // Arrivé avec son propre verrou : cohérent avec son contenu.
        if item.lock.is_some() {
            self.porteurs_compatibles.insert(neuf.id.clone());
        }
        self.inseres.push(neuf);
    }

    /// Un dossier ajouté plus tôt dans cette même fusion est corrigé sur place.
    fn remplacer_dossier(&mut self, mis_a_jour: Item) {
        let cle = cle_de(mis_a_jour.parent_id.as_deref(), &mis_a_jour);
        self.dossiers.insert(cle, mis_a_jour.clone());
        match self.positions_inserees.get(&mis_a_jour.id) {
            Some(&position) => self.inseres[position] = mis_a_jour,
            None => {
                self.remplaces.insert(mis_a_jour.id.clone(), mis_a_jour);
            }
        }
    }
}

// ---------------------------------------------------------------- application
/// Erreurs de l'import d'une sauvegarde. Aucune ne contient de contenu de note.
#[derive(Debug, thiserror::Error)]
pub enum ErreurImport {
    #[error(transparent)]
    Echange(#[from] ErreurEchange),

    /// Le dossier d'accueil est protégé et son coffre est fermé.
    #[error("déverrouillez le dossier de destination, puis relancez l'import")]
    DossierVerrouille,

    /// Une sauvegarde complète se fusionne depuis l'accueil, jamais dans un dossier protégé :
    /// elle serait déposée en clair à la racine.
    #[error("une sauvegarde se fusionne depuis l'accueil : quittez le dossier protégé avant de l'importer")]
    SauvegardeDansDossierProtege,

    /// L'état final violerait la règle des coffres (D-028) et ne peut être réparé (coffre
    /// fermé, contenu incohérent) : rien n'est écrit.
    #[error(transparent)]
    Coffre(#[from] ErreurCoffre),

    #[error(transparent)]
    Magasin(#[from] ErreurMagasin),
}

/// Issue de [`importer_sauvegarde`].
#[derive(Debug, Clone, PartialEq)]
pub enum Issue {
    /// Des notes existent déjà et aucune stratégie n'a été donnée : rien n'a été écrit, aucune
    /// image posée. Relancer avec le choix de l'utilisateur.
    ChoixRequis { conflits: usize, nouveaux: usize },
    /// Fusion appliquée (ou rien à changer : `changements` = 0, aucun fichier de notes réécrit).
    Appliquee {
        changements: usize,
        resultat: Resultat,
        images: ImagesInstallees,
    },
}

/// Où atterrit le contenu d'une sauvegarde (`applyRoutedImport`) : une note partagée seule
/// (aucun dossier, une seule racine) rejoint le dossier ouvert ; une vraie sauvegarde porte ses
/// propres chemins et se fusionne depuis l'accueil (sinon elle recréerait une copie complète de
/// la base à chaque import lancé depuis un dossier) — refusée si le dossier ouvert est protégé.
pub fn destination_d_import(
    importes: &[Item],
    dossier_ouvert: Option<&str>,
    existants: &[Item],
) -> Result<Option<String>, ErreurImport> {
    let ouvert = dossier_ouvert.filter(|id| existants.iter().any(|i| i.id == *id));
    let note_seule = !importes.iter().any(Item::est_dossier)
        && importes.iter().filter(|i| i.parent_id.is_none()).count() == 1;
    if note_seule {
        return Ok(ouvert.map(str::to_owned));
    }
    if ouvert.is_some_and(|id| porteur_de(existants, id).is_some()) {
        return Err(ErreurImport::SauvegardeDansDossierProtege);
    }
    Ok(None)
}

/// Sortie anticipée de la transaction : rien n'est écrit.
enum Abandon {
    Erreur(ErreurImport),
    ChoixRequis { conflits: usize, nouveaux: usize },
    RienAChanger(Resultat, ImagesInstallees),
}

impl From<ErreurMagasin> for Abandon {
    fn from(erreur: ErreurMagasin) -> Self {
        Abandon::Erreur(erreur.into())
    }
}

/// Pose les images de la sauvegarde que référence l'état final (`imageIds`, lisible même
/// chiffré, ou les blocs en clair), sans écraser l'existant ; une image que plus rien ne
/// désigne (note ignorée) n'est pas posée. Les identifiants des fichiers écrits sont ajoutés à
/// `posees`, pour les effacer si l'écriture des notes échoue.
fn poser_images(
    racine: &Path,
    document: &Note36Document,
    items: &[Item],
    posees: &mut Vec<String>,
) -> ImagesInstallees {
    let designees: HashSet<String> = items
        .iter()
        .flat_map(|item| {
            item.image_ids
                .iter()
                .cloned()
                .chain(images::referencees(&item.blocks))
        })
        .collect();
    let mut bilan = ImagesInstallees::default();
    for (id, contenu) in document.images.iter().filter(|(id, _)| designees.contains(*id)) {
        match images::reposer_chiffre(racine, id, contenu) {
            Ok(true) => {
                bilan.posees += 1;
                posees.push(id.clone());
            }
            Ok(false) => bilan.deja_presentes += 1,
            Err(_) => bilan.refusees.push(id.clone()),
        }
    }
    bilan
}

/// Importe un `.36note` (`importContent` → `mergeDocument`) : destination choisie par [`destination_d_import`], fusion puis application en **une**
/// transaction [`Magasin::modifier`], où la règle des coffres (D-028,
/// [`coffres::faire_respecter`]) est vérifiée sur l'état final : ce qui entre dans un coffre
/// ouvert y est chiffré, ce qui entrerait en clair dans un coffre fermé fait refuser tout
/// l'import ([`ErreurImport::Coffre`]). Les images sont posées dans la transaction, une fois
/// l'import admis, et effacées si l'écriture des notes échoue.
///
/// `strategie` à `None` : si des notes existent déjà, [`Issue::ChoixRequis`] et rien n'est
/// écrit ; s'il n'y a pas de conflit, la fusion s'applique (« plus récente »).
pub fn importer_sauvegarde(
    magasin: &Magasin,
    trousseau: &Trousseau,
    contenu: &str,
    dossier_ouvert: Option<&str>,
    strategie: Option<Strategie>,
) -> Result<Issue, ErreurImport> {
    let document = lire_document(contenu)?;
    let importes = a_fusionner(&document.items);
    let racine = magasin.emplacement().racine();
    let mut posees = Vec::new();

    let issue = magasin.modifier(|items: &mut Vec<Item>| -> Result<_, Abandon> {
        trousseau.fermer_perimes(items);
        let destination = destination_d_import(&importes, dossier_ouvert, items).map_err(Abandon::Erreur)?;
        let porteur = destination
            .as_deref()
            .and_then(|d| porteur_de(items, d))
            .map(str::to_owned);
        if porteur.as_deref().is_some_and(|p| !trousseau.est_ouvert(p)) {
            return Err(Abandon::Erreur(ErreurImport::DossierVerrouille));
        }
        let mut resultat = fusionner(
            &importes,
            items,
            destination.as_deref(),
            porteur.as_deref(),
            strategie.unwrap_or(Strategie::PlusRecente),
        );
        if strategie.is_none() && resultat.conflits > 0 {
            return Err(Abandon::ChoixRequis {
                conflits: resultat.conflits,
                nouveaux: resultat.inseres.len(),
            });
        }
        if resultat.nombre_de_changements() == 0 {
            let images = poser_images(racine, &document, items, &mut posees);
            return Err(Abandon::RienAChanger(resultat, images));
        }

        let releve = Releve::de(items);
        for courant in items.iter_mut() {
            if let Some(remplacant) = resultat.remplaces.get(&courant.id) {
                *courant = remplacant.clone();
            }
        }
        items.extend(resultat.inseres.iter().cloned());
        let ecrits: Vec<String> = resultat
            .remplaces
            .keys()
            .cloned()
            .chain(resultat.inseres.iter().map(|item| item.id.clone()))
            .collect();
        let bilan = coffres::faire_respecter(&releve, items, &ecrits, trousseau)
            .map_err(|erreur| Abandon::Erreur(erreur.into()))?;

        // Le résultat rendu est celui qui est écrit, réparations comprises.
        if bilan.modifies().next().is_some() {
            let finals: HashMap<&str, &Item> = items.iter().map(|item| (item.id.as_str(), item)).collect();
            let a_jour = |item: &mut Item| {
                if let Some(final_) = finals.get(item.id.as_str()) {
                    *item = (*final_).clone();
                }
            };
            resultat.inseres.iter_mut().for_each(a_jour);
            resultat.remplaces.values_mut().for_each(a_jour);
        }
        // Revenu avec son identifiant : son ancienne suppression n'est plus à annoncer.
        suppressions::retirer_sous_verrou(
            magasin.emplacement(),
            resultat.inseres.iter().map(|item| &item.id),
        )?;
        let images = poser_images(racine, &document, items, &mut posees);
        Ok((resultat, bilan, images))
    });

    match issue {
        Ok((resultat, bilan, images)) => {
            // Le contenu de ces notes vient de changer : le cache en clair est périmé.
            trousseau.oublier_contenu(resultat.remplaces.keys().chain(&bilan.chiffres));
            trousseau.oublier(&bilan.verrous_changes);
            if !bilan.chiffres.is_empty() {
                crate::traces::effacer_ou_signaler(magasin);
            }
            Ok(Issue::Appliquee {
                changements: resultat.nombre_de_changements(),
                resultat,
                images,
            })
        }
        Err(Abandon::ChoixRequis { conflits, nouveaux }) => Ok(Issue::ChoixRequis { conflits, nouveaux }),
        Err(Abandon::RienAChanger(resultat, images)) => Ok(Issue::Appliquee {
            changements: 0,
            resultat,
            images,
        }),
        Err(Abandon::Erreur(erreur)) => {
            // Les images ne sont posées qu'une fois l'import admis : si elles existent, c'est
            // l'écriture des notes qui a échoué ; aucune ne doit rester sans note.
            images::effacer(racine, &posees);
            Err(erreur)
        }
    }
}
