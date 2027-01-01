//! Export et import `.36note` (FR-016), au fichier près comme `data/exchange/Exporter.kt`
//! d'Android : `toNote36`, `imagesPour`, `installerImages`, `subtree`, `parseNote36`,
//! `readBytes` / `readText`, `safeFileName`.
//!
//! - Un `.36note` est un [`Note36Document`] mis en page (indentation de 4 espaces, comme
//!   `prettyPrint` de kotlinx.serialization), tous les champs écrits.
//! - Rien n'est jamais déchiffré : une note protégée part avec son contenu chiffré, ses images
//!   avec leur fichier `.img` **chiffré** (la clé de chaque image vit dans son bloc). Une
//!   sauvegarde d'un coffre reste illisible sans le mot de passe, images comprises.
//! - Les identifiants des images ne changent jamais (UUID tirés au hasard, et les renuméroter
//!   obligerait à réécrire des blocs chiffrés) ; ceux des éléments sont tranchés par la fusion.
//! - La fusion avec les notes existantes : [`fusion`] (FR-017).

pub mod fusion;
#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::fs::File;
use std::io::{self, Read};
use std::path::Path;

use serde::Serialize;

use crate::images;
use crate::magasin::maintenant_ms;
use crate::modele::{Item, Note36Document, nouvel_id};

/// Plafond de lecture d'un texte importé (`.md`, `.txt`…).
pub const OCTETS_MAX_IMPORT: usize = 16 * 1024 * 1024;

/// Plafond d'une sauvegarde `.36note`, le même sur le téléphone : elle porte les images, un tiers
/// plus lourdes qu'à l'origine (chiffrées, en base64). [`exporter`] refuse d'en écrire une plus
/// grosse : elle ne pourrait pas être relue.
pub const OCTETS_MAX_SAUVEGARDE: usize = 128 * 1024 * 1024;

/// Octets examinés pour reconnaître un fichier binaire (`readText`).
pub const SONDE_BINAIRE: usize = 4096;

/// Longueur maximale d'un nom de fichier proposé, en unités UTF-16 (`safeFileName`).
pub const NOM_FICHIER_MAX: usize = 60;

/// Extension des sauvegardes.
pub const EXTENSION: &str = "36note";

/// Erreurs de l'export et de l'import. Aucune ne contient de contenu de note.
#[derive(Debug, thiserror::Error)]
pub enum ErreurEchange {
    /// Fichier vide : mieux vaut refuser qu'importer rien.
    #[error("le fichier est vide")]
    Vide,

    /// Plus gros que [`OCTETS_MAX_IMPORT`] : refusé plutôt que tronqué.
    #[error("le fichier est trop gros (plus de {OCTETS_MAX_IMPORT} octets)")]
    TropGros,

    /// Sauvegarde reçue plus grosse que [`OCTETS_MAX_SAUVEGARDE`].
    #[error("la sauvegarde est trop grosse (plus de 128 Mio)")]
    SauvegardeTropGrosse,

    /// Sauvegarde à écrire qui dépasserait [`OCTETS_MAX_SAUVEGARDE`] : rien n'est écrit.
    #[error(
        "la sauvegarde serait trop grosse pour être relue (plus de 128 Mio, images comprises) : exportez moins de notes à la fois"
    )]
    ExportTropGros,

    /// Octet nul dans les premiers Kio : un fichier binaire, pas une note.
    #[error("ce fichier n'est pas une note")]
    PasUneNote,

    /// JSON illisible ou qui n'est pas un document 36Note.
    #[error("sauvegarde illisible : {0}")]
    Illisible(#[source] serde_json::Error),

    /// Lecture du fichier refusée.
    #[error("lecture de {chemin} impossible : {source}")]
    Lecture {
        chemin: String,
        #[source]
        source: io::Error,
    },

    /// Écriture du document impossible.
    #[error("mise en forme de la sauvegarde impossible : {0}")]
    Ecriture(#[source] serde_json::Error),
}

// ---------------------------------------------------------------- export

/// Éléments à exporter (`Exporter.subtree`) : l'élément, détaché (`parentId` null), et, si c'est
/// un dossier, tous ses descendants (en largeur, dans l'ordre de `tous`, `parentId` gardés).
///
/// Si l'élément tire sa protection d'un dossier parent, ce porteur est inclus (détaché) et
/// l'élément lui est rattaché : sans lui, le destinataire ne pourrait jamais déchiffrer.
pub fn sous_arbre(item: &Item, tous: &[Item]) -> Vec<Item> {
    let porteur = item
        .lock_owner_id
        .as_deref()
        .filter(|porteur| *porteur != item.id)
        .and_then(|porteur| tous.iter().find(|i| i.id == porteur));

    let mut resultat = Vec::new();
    match porteur {
        Some(porteur) => {
            resultat.push(Item {
                parent_id: None,
                ..porteur.clone()
            });
            resultat.push(Item {
                parent_id: Some(porteur.id.clone()),
                ..item.clone()
            });
        }
        None => resultat.push(Item {
            parent_id: None,
            ..item.clone()
        }),
    }

    if item.est_dossier() {
        let mut file = VecDeque::from([item.id.as_str()]);
        while let Some(courant) = file.pop_front() {
            for enfant in tous.iter().filter(|i| i.parent_id.as_deref() == Some(courant)) {
                resultat.push(enfant.clone());
                if enfant.est_dossier() {
                    file.push_back(&enfant.id);
                }
            }
        }
    }
    resultat
}

/// Fichiers d'images de ces éléments **tels qu'ils sont sur le disque**, chiffrés
/// (`Exporter.imagesPour`). Une image dont le fichier manque ou ne se lit pas est simplement
/// absente : mieux vaut une sauvegarde à laquelle il manque une image qu'un export qui échoue.
pub fn images_pour(dossier_donnees: &Path, items: &[Item]) -> BTreeMap<String, String> {
    let mut vus = HashSet::new();
    items
        .iter()
        .flat_map(|i| &i.image_ids)
        .filter(|id| vus.insert(id.as_str()))
        .filter_map(|id| {
            images::lire_chiffre(dossier_donnees, id)
                .ok()
                .flatten()
                .map(|contenu| (id.clone(), contenu))
        })
        .collect()
}

/// Document `.36note` sans copie des éléments.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DocumentExporte<'a> {
    app: &'static str,
    version: i32,
    exported_at: i64,
    items: &'a [Item],
    images: &'a BTreeMap<String, String>,
}

/// JSON mis en page avec 4 espaces, comme `prettyPrint` de kotlinx.serialization.
pub fn mis_en_page<T: Serialize + ?Sized>(valeur: &T) -> Result<String, serde_json::Error> {
    let mut tampon = Vec::new();
    let formateur = serde_json::ser::PrettyFormatter::with_indent(b"    ");
    let mut serialiseur = serde_json::Serializer::with_formatter(&mut tampon, formateur);
    valeur.serialize(&mut serialiseur)?;
    // serde_json n'écrit que de l'UTF-8 valide.
    Ok(String::from_utf8_lossy(&tampon).into_owned())
}

/// Texte d'un `.36note` (`Exporter.toNote36`) : ces éléments tels quels, ces images, `exportedAt`
/// donné.
pub fn document_36note(
    items: &[Item],
    images: &BTreeMap<String, String>,
    exporte_le: i64,
) -> Result<String, ErreurEchange> {
    mis_en_page(&DocumentExporte {
        app: "36Note",
        version: 1,
        exported_at: exporte_le,
        items,
        images,
    })
    .map_err(ErreurEchange::Ecriture)
}

/// Export `.36note` de ces éléments (souvent un [`sous_arbre`]) : `exportedAt` = maintenant,
/// `images` = fichiers `.img` chiffrés de leurs `imageIds`, lus dans `dossier_donnees`. Une
/// sauvegarde qu'on ne saurait pas relire est refusée ([`ErreurEchange::ExportTropGros`]).
pub fn exporter(dossier_donnees: &Path, items: &[Item]) -> Result<String, ErreurEchange> {
    exporter_au_plus(dossier_donnees, items, OCTETS_MAX_SAUVEGARDE)
}

fn exporter_au_plus(dossier_donnees: &Path, items: &[Item], max: usize) -> Result<String, ErreurEchange> {
    let images = images_pour(dossier_donnees, items);
    // Les images seules dépassent déjà : inutile de mettre en page des centaines de Mio.
    if images.values().map(String::len).sum::<usize>() > max {
        return Err(ErreurEchange::ExportTropGros);
    }
    let texte = document_36note(items, &images, maintenant_ms())?;
    if texte.len() > max {
        return Err(ErreurEchange::ExportTropGros);
    }
    Ok(texte)
}

// ---------------------------------------------------------------- lecture d'un fichier reçu

/// Contrôle des octets d'un fichier reçu (`readBytes` puis `readText`) : refusé s'il est vide,
/// s'il dépasse [`OCTETS_MAX_IMPORT`], ou s'il porte un octet nul dans ses [`SONDE_BINAIRE`]
/// premiers octets. Rendu en texte (UTF-8, séquences invalides remplacées comme `String(bytes,
/// UTF_8)` ; marque d'ordre d'octets retirée).
pub fn texte_importe(octets: &[u8]) -> Result<String, ErreurEchange> {
    if octets.len() > OCTETS_MAX_IMPORT {
        return Err(ErreurEchange::TropGros);
    }
    en_texte(octets)
}

fn en_texte(octets: &[u8]) -> Result<String, ErreurEchange> {
    if octets.is_empty() {
        return Err(ErreurEchange::Vide);
    }
    if octets[..octets.len().min(SONDE_BINAIRE)].contains(&0) {
        return Err(ErreurEchange::PasUneNote);
    }
    let octets = octets.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(octets);
    Ok(String::from_utf8_lossy(octets).into_owned())
}

/// Une sauvegarde de 36Note : à son extension, sinon à ses premiers octets. Android ajoute « .json »
/// au nom d'une sauvegarde enregistrée dans un dossier, un navigateur « .txt » ou « (1) ».
pub fn est_sauvegarde(chemin: &Path) -> bool {
    if chemin
        .extension()
        .is_some_and(|e| e.to_string_lossy().eq_ignore_ascii_case(EXTENSION))
    {
        return true;
    }
    let mut debut = Vec::new();
    let lu = File::open(chemin).and_then(|f| f.take(64).read_to_end(&mut debut));
    let debut: String = String::from_utf8_lossy(&debut)
        .trim_start_matches('\u{feff}')
        .split_whitespace()
        .collect();
    lu.is_ok() && debut.starts_with(r#"{"app":"36Note""#)
}

/// Lit un fichier reçu avec les contrôles de [`texte_importe`], sans jamais lire plus que son
/// plafond + 1 octets (un fichier énorme est refusé sans être chargé) : [`OCTETS_MAX_SAUVEGARDE`]
/// pour une sauvegarde ([`est_sauvegarde`]), [`OCTETS_MAX_IMPORT`] pour le reste.
pub fn lire_fichier(chemin: &Path) -> Result<String, ErreurEchange> {
    let (max, trop_gros) = if est_sauvegarde(chemin) {
        (OCTETS_MAX_SAUVEGARDE, ErreurEchange::SauvegardeTropGrosse)
    } else {
        (OCTETS_MAX_IMPORT, ErreurEchange::TropGros)
    };
    let erreur = |source| ErreurEchange::Lecture {
        chemin: chemin.display().to_string(),
        source,
    };
    let fichier = File::open(chemin).map_err(erreur)?;
    let mut octets = Vec::new();
    fichier
        .take(max as u64 + 1)
        .read_to_end(&mut octets)
        .map_err(erreur)?;
    if octets.len() > max {
        return Err(trop_gros);
    }
    en_texte(&octets)
}

// ---------------------------------------------------------------- import

/// Relit un `.36note` (champs inconnus gardés, comme partout ailleurs).
pub fn lire_document(contenu: &str) -> Result<Note36Document, ErreurEchange> {
    serde_json::from_str(contenu.trim_start_matches('\u{feff}')).map_err(ErreurEchange::Illisible)
}

/// Renumérote les éléments d'un document (`parseNote36`) : chaque identifiant devient un UUID
/// neuf ; `parentId` suit (parent absent du fichier ou nul → `parent_cible`) ; `lockOwnerId`
/// suit (porteur absent du fichier → l'élément lui-même). Dates et tout le reste conservés :
/// la date de modification permet de savoir, à l'import, quelle version est la plus récente.
pub fn renumeroter(items: &[Item], parent_cible: Option<&str>) -> Vec<Item> {
    // Comme `associate` : un identifiant en double garde la dernière correspondance.
    let mut correspondance: HashMap<&str, String> = HashMap::new();
    for item in items {
        correspondance.insert(&item.id, nouvel_id());
    }
    let nouveau = |id: &str| correspondance.get(id).cloned();
    items
        .iter()
        .map(|item| Item {
            id: nouveau(&item.id).unwrap_or_else(nouvel_id),
            parent_id: item
                .parent_id
                .as_deref()
                .and_then(nouveau)
                .or_else(|| parent_cible.map(str::to_owned)),
            lock_owner_id: item
                .lock_owner_id
                .as_deref()
                .map(|porteur| nouveau(porteur).or_else(|| nouveau(&item.id)).unwrap_or_default()),
            ..item.clone()
        })
        .collect()
}

/// Analyse un `.36note` et renumérote ses éléments (`Exporter.parseNote36`).
pub fn analyser_36note(contenu: &str, parent_cible: Option<&str>) -> Result<Vec<Item>, ErreurEchange> {
    Ok(renumeroter(&lire_document(contenu)?.items, parent_cible))
}

/// Bilan de [`installer_images`].
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct ImagesInstallees {
    /// Fichiers `.img` écrits.
    pub posees: usize,
    /// Déjà présentes : jamais écrasées (le même identifiant désigne le même contenu).
    pub deja_presentes: usize,
    /// Identifiants refusés (invalides) ou fichiers impossibles à écrire.
    pub refusees: Vec<String>,
}

/// Repose les images d'une sauvegarde, chiffrées telles quelles, **sans écraser** l'existant
/// (`Exporter.installerImages`, `ImageStore.reposerChiffre`). Une image refusée n'arrête pas
/// les autres (comme Android) ; elle est rendue dans [`ImagesInstallees::refusees`].
pub fn installer_images(dossier_donnees: &Path, document: &Note36Document) -> ImagesInstallees {
    let mut bilan = ImagesInstallees::default();
    for (id, contenu) in &document.images {
        match images::reposer_chiffre(dossier_donnees, id, contenu) {
            Ok(true) => bilan.posees += 1,
            Ok(false) => bilan.deja_presentes += 1,
            Err(_) => bilan.refusees.push(id.clone()),
        }
    }
    bilan
}

// ---------------------------------------------------------------- nom de fichier

/// Nom de fichier proposé pour un export (`Exporter.safeFileName`) : titre (« note » s'il est
/// vide) réduit aux lettres, chiffres, espaces, `_` et `-`, bords sans espaces, espaces → `_`,
/// au plus [`NOM_FICHIER_MAX`] unités UTF-16 (sans couper un caractère), « note » s'il ne reste
/// rien ; puis `.extension`.
///
/// Lettres = `char::is_alphabetic` (Android : `\p{L}` ; seules diffèrent quelques marques
/// combinantes de voyelles, gardées ici). Propre à Windows : un nom réservé (`CON`, `NUL`,
/// `COM1`…) reçoit un `_` final, sinon le fichier serait un périphérique.
pub fn nom_de_fichier_sur(titre: &str, extension: &str) -> String {
    let titre = if titre.trim().is_empty() { "note" } else { titre };
    let filtre: String = titre
        .chars()
        .filter(|c| c.is_alphabetic() || c.is_numeric() || matches!(c, ' ' | '_' | '-'))
        .collect();
    let mut base = String::new();
    let mut unites = 0;
    for c in filtre.trim_matches(' ').chars() {
        let c = if c == ' ' { '_' } else { c };
        unites += c.len_utf16();
        if unites > NOM_FICHIER_MAX {
            break;
        }
        base.push(c);
    }
    if base.trim().is_empty() {
        base = "note".to_owned();
    }
    if images::nom_reserve_windows(&base) {
        base.push('_');
    }
    format!("{base}.{extension}")
}
