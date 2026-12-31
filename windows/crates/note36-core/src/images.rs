//! Images des notes, chiffrées sur disque, exactement comme `data/ImageStore.kt` d'Android.
//!
//! - Un fichier par image : `images/<id>.img` dans le dossier des données, contenant le **texte
//!   base64** de la charge chiffrée (`iv ‖ chiffré ‖ étiquette`), jamais les octets en clair.
//! - **Chaque image a sa propre clé**, tirée au hasard et rangée dans le bloc
//!   ([`ImageRef::key`]). Une note protégée protège donc ses images sans traitement particulier
//!   (la clé est dans le bloc chiffré), déplacer une note ne rechiffre rien, et l'export `.36note`
//!   comme la synchronisation transportent les fichiers tels quels.
//! - L'image est gardée **telle quelle** (résolution d'origine). La préparation — métadonnées
//!   retirées d'un JPEG ([`sans_metadonnees_jpeg`]), redressement EXIF, réencodage — revient à
//!   l'appelant avant [`enregistrer_octets`] (FR-063, qui a besoin d'un décodeur d'images).
//!
//! Les fonctions prennent le dossier des données (`Emplacement::racine()`), pas le dossier
//! `images` lui-même.

#[cfg(test)]
mod tests;

use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::chiffrement::{self, Cle, ErreurChiffrement};
use crate::magasin::{ErreurMagasin, ecrire_atomique};
use crate::modele::{Block, ImageRef, nouvel_id};

/// Plus gros fichier accepté par [`enregistrer_octets`] (`ImageStore.OCTETS_MAX`) ; Android
/// réencode au-delà, c'est ici à l'appelant de le faire.
pub const OCTETS_MAX: usize = 16 * 1024 * 1024;

/// Nom du sous-dossier des images.
pub const DOSSIER_IMAGES: &str = "images";

/// Longueur maximale d'un identifiant d'image (un UUID en fait 36).
pub const LONGUEUR_ID_MAX: usize = 64;

/// Erreurs des images. Aucune ne contient de clé ni d'octets d'image.
#[derive(Debug, thiserror::Error)]
pub enum ErreurImage {
    /// Identifiant hors de `[A-Za-z0-9-]{1,64}` (il pourrait sortir du dossier des images) ou
    /// nom réservé de Windows (`CON`, `NUL`, `COM1`… : le fichier serait un périphérique).
    #[error("identifiant d'image invalide : {id:?}")]
    IdInvalide { id: String },

    /// Fichier plus gros que [`OCTETS_MAX`].
    #[error("image trop grande : {octets} octets, au plus {OCTETS_MAX}")]
    TropGrande { octets: usize },

    /// Aucune signature d'image connue.
    #[error("ce fichier n'est pas une image reconnue")]
    PasUneImage,

    /// Le fichier `.img` de l'image manque.
    #[error("le fichier de l'image {id} est absent")]
    Absente { id: String },

    /// Clé ou contenu illisible.
    #[error("image illisible : {0}")]
    Chiffrement(#[from] ErreurChiffrement),

    /// Lecture ou écriture du fichier refusée.
    #[error(transparent)]
    Fichier(#[from] ErreurMagasin),
}

/// L'identifiant est-il sûr pour un nom de fichier : `[A-Za-z0-9-]{1,64}`, et pas un nom
/// réservé de Windows ([`nom_reserve_windows`]) ?
pub fn id_valide(id: &str) -> bool {
    (1..=LONGUEUR_ID_MAX).contains(&id.len())
        && id.bytes().all(|o| o.is_ascii_alphanumeric() || o == b'-')
        && !nom_reserve_windows(id)
}

/// `CON`, `PRN`, `AUX`, `NUL`, `COM1`…`COM9`, `LPT1`…`LPT9`, sans distinction de casse : sous
/// Windows, `NUL.img` désigne le périphérique, pas un fichier (écrire n'y laisserait rien, lire
/// n'y trouverait rien). Les identifiants n'ont pas de point : l'égalité suffit.
pub fn nom_reserve_windows(id: &str) -> bool {
    let id = id.to_ascii_uppercase();
    matches!(id.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ((id.starts_with("COM") || id.starts_with("LPT"))
            && id.len() == 4
            && matches!(id.as_bytes()[3], b'1'..=b'9'))
}

fn verifier_id(id: &str) -> Result<(), ErreurImage> {
    if id_valide(id) {
        Ok(())
    } else {
        Err(ErreurImage::IdInvalide { id: id.to_owned() })
    }
}

/// Dossier des images : `<données>/images`.
pub fn dossier(dossier_donnees: &Path) -> PathBuf {
    dossier_donnees.join(DOSSIER_IMAGES)
}

/// Fichier d'une image : `<données>/images/<id>.img` (`ImageStore.fichier`).
pub fn fichier(dossier_donnees: &Path, id: &str) -> Result<PathBuf, ErreurImage> {
    verifier_id(id)?;
    Ok(dossier(dossier_donnees).join(format!("{id}.img")))
}

/// `octets[index..]` commence-t-il par `attendu` ?
fn texte_a(octets: &[u8], index: usize, attendu: &[u8]) -> bool {
    octets
        .get(index..)
        .is_some_and(|reste| reste.starts_with(attendu))
}

/// Ces octets ressemblent-ils à une image (`ImageStore.ressembleAUneImage`) ? Signatures de
/// JPEG, PNG, GIF, WEBP, BMP et conteneurs `ftyp` (HEIC, AVIF) ; moins de 12 octets → non.
/// Vérifié **avant** de confier quoi que ce soit à un décodeur.
pub fn ressemble_a_une_image(octets: &[u8]) -> bool {
    if octets.len() < 12 {
        return false;
    }
    type_conserve(octets).is_some() || texte_a(octets, 0, b"BM") || texte_a(octets, 4, b"ftyp")
}

/// Type d'un fichier gardé tel quel (`ImageStore.typeConserve`) : JPEG, PNG, GIF ou WEBP, que
/// le navigateur et le téléphone affichent sans réencodage ; `None` sinon (BMP, HEIC… sont à
/// réencoder).
pub fn type_conserve(octets: &[u8]) -> Option<&'static str> {
    if octets.len() < 12 {
        return None;
    }
    if octets.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else if octets[0] == 0x89 && texte_a(octets, 1, b"PNG") {
        Some("image/png")
    } else if texte_a(octets, 0, b"GIF8") {
        Some("image/gif")
    } else if texte_a(octets, 0, b"RIFF") && texte_a(octets, 8, b"WEBP") {
        Some("image/webp")
    } else {
        None
    }
}

/// Enregistre une image (`ImageStore.enregistrerOctets`, préparation exceptée) : clé de 32
/// octets aléatoires, identifiant UUID v4, fichier = texte base64 du chiffré, écriture atomique.
/// Rend la référence à poser dans le bloc. Les octets sont gardés tels quels.
pub fn enregistrer_octets(
    dossier_donnees: &Path,
    octets: &[u8],
    mime: &str,
    largeur: i32,
    hauteur: i32,
) -> Result<ImageRef, ErreurImage> {
    if octets.len() > OCTETS_MAX {
        return Err(ErreurImage::TropGrande { octets: octets.len() });
    }
    if !ressemble_a_une_image(octets) {
        return Err(ErreurImage::PasUneImage);
    }
    let cle = Cle::aleatoire();
    let id = nouvel_id();
    let contenu = chiffrement::chiffrer(&cle, octets)?;
    ecrire(dossier_donnees, &id, &contenu)?;
    let mut reference = ImageRef::nouvelle(id, cle.en_base64());
    reference.mime = mime.to_owned();
    reference.width = largeur;
    reference.height = hauteur;
    Ok(reference)
}

/// Écriture atomique de `images/<id>.img`, dossier créé au besoin.
fn ecrire(dossier_donnees: &Path, id: &str, contenu: &str) -> Result<(), ErreurImage> {
    let chemin = fichier(dossier_donnees, id)?;
    let dossier = dossier(dossier_donnees);
    fs::create_dir_all(&dossier).map_err(|e| ErreurMagasin::io("créer le dossier", &dossier, e))?;
    ecrire_atomique(&chemin, contenu.as_bytes())?;
    Ok(())
}

/// Identifiants des images dont ce PC a le fichier.
pub fn presentes(dossier_donnees: &Path) -> Result<HashSet<String>, ErreurImage> {
    let dossier = dossier(dossier_donnees);
    let entrees = match fs::read_dir(&dossier) {
        Ok(entrees) => entrees,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(HashSet::new()),
        Err(e) => return Err(ErreurMagasin::io("lister", &dossier, e).into()),
    };
    Ok((entrees.flatten())
        .filter_map(|e| Some(e.file_name().to_str()?.strip_suffix(".img")?.to_owned()))
        .collect())
}

/// Contenu chiffré tel qu'il est sur le disque (`ImageStore.lireChiffre`), pour l'export et la
/// synchronisation. `Ok(None)` si le fichier manque.
pub fn lire_chiffre(dossier_donnees: &Path, id: &str) -> Result<Option<String>, ErreurImage> {
    let chemin = fichier(dossier_donnees, id)?;
    match fs::read_to_string(&chemin) {
        Ok(contenu) => Ok(Some(contenu)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(ErreurMagasin::io("lire le fichier de l'image", &chemin, e).into()),
    }
}

/// Octets déchiffrés d'une image (`ImageStore.lire`), prêts pour le décodeur.
pub fn lire(dossier_donnees: &Path, reference: &ImageRef) -> Result<Vec<u8>, ErreurImage> {
    let contenu = lire_chiffre(dossier_donnees, &reference.id)?.ok_or_else(|| ErreurImage::Absente {
        id: reference.id.clone(),
    })?;
    let cle = Cle::depuis_base64(&reference.key)?;
    Ok(chiffrement::dechiffrer(&cle, &contenu)?)
}

/// Réinstalle une image reçue **déjà chiffrée** (import d'une sauvegarde, synchronisation)
/// (`ImageStore.reposerChiffre`). Un fichier déjà présent n'est **jamais** écrasé : le même
/// identifiant désigne le même contenu, et réécrire ferait perdre l'original si l'archive était
/// tronquée. Rend `true` si le fichier a été écrit, `false` s'il existait.
pub fn reposer_chiffre(dossier_donnees: &Path, id: &str, contenu: &str) -> Result<bool, ErreurImage> {
    let chemin = fichier(dossier_donnees, id)?;
    // Deux écrivains du même identifiant écrivent le même contenu : la course entre ce test et
    // le renommage est sans conséquence.
    if chemin
        .try_exists()
        .map_err(|e| ErreurMagasin::io("consulter", &chemin, e))?
    {
        return Ok(false);
    }
    ecrire(dossier_donnees, id, contenu)?;
    Ok(true)
}

/// Remplace le contenu chiffré d'une image (rotation reçue par la synchronisation : même
/// identifiant, même clé, nouveaux octets).
pub fn remplacer_chiffre(dossier_donnees: &Path, id: &str, contenu: &str) -> Result<(), ErreurImage> {
    ecrire(dossier_donnees, id, contenu)
}

/// Efface les fichiers de ces images (`ImageStore.effacer`) ; rend le nombre de fichiers
/// effacés. Un fichier absent ou un identifiant invalide est ignoré.
///
/// ⚠️ À n'appeler que lorsqu'on a pu lire la note qui les portait : une note protégée et fermée
/// ne livre pas ses identifiants d'images. Mieux vaut quelques fichiers chiffrés orphelins que
/// l'image d'une note vivante effacée.
pub fn effacer<I, S>(dossier_donnees: &Path, ids: I) -> usize
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    ids.into_iter()
        .filter_map(|id| fichier(dossier_donnees, id.as_ref()).ok())
        .filter(|chemin| fs::remove_file(chemin).is_ok())
        .count()
}

/// Identifiants des images référencées par ces blocs, dans l'**ordre de la note**
/// (`ImageStore.referencees`, `idsDesImages` d'Android 1.27) : bloc après bloc, l'image d'un bloc
/// IMAGE, ou celles des cellules d'un tableau (FR-141, D-064 : ligne, puis colonne en nombres,
/// puis ordre dans la cellule). Les empreintes de synchro en dépendent : un ordre différent de
/// celui d'Android ferait changer `imageIds` à chaque enregistrement de l'autre côté.
pub fn referencees(blocs: &[Block]) -> Vec<String> {
    references_des_blocs(blocs).map(|i| i.id.clone()).collect()
}

/// Toutes les références d'images de ces blocs, dans l'ordre de [`referencees`] (`Block.images`
/// d'Android).
pub fn references_des_blocs(blocs: &[Block]) -> impl Iterator<Item = &ImageRef> {
    blocs.iter().flat_map(|b| {
        b.image.iter().chain(
            b.table
                .iter()
                .flat_map(crate::modele::TableData::images_des_cellules),
        )
    })
}

/// Retire d'un JPEG ses segments APP1 (EXIF, XMP : position, appareil, date) et APP13 (IPTC),
/// **sans toucher aux pixels** (`ImageStore.sansMetadonnees`) : les autres segments, dont le
/// profil de couleur APP2, sont recopiés tels quels. Un fichier mal formé est rendu intact.
pub fn sans_metadonnees_jpeg(jpeg: &[u8]) -> Vec<u8> {
    if jpeg.len() < 4 || jpeg[0] != 0xFF || jpeg[1] != 0xD8 {
        return jpeg.to_vec();
    }
    let mut sortie = Vec::with_capacity(jpeg.len());
    sortie.extend_from_slice(&jpeg[..2]);
    let mut i = 2;
    while i + 3 < jpeg.len() {
        if jpeg[i] != 0xFF {
            return jpeg.to_vec();
        }
        let marqueur = jpeg[i + 1];
        match marqueur {
            // Octet de remplissage.
            0xFF => i += 1,
            // Début des données : tout le reste est recopié.
            0xDA => {
                sortie.extend_from_slice(&jpeg[i..]);
                return sortie;
            }
            // Marqueurs sans longueur.
            0xD0..=0xD7 | 0x01 => {
                sortie.extend_from_slice(&jpeg[i..i + 2]);
                i += 2;
            }
            _ => {
                let longueur = (usize::from(jpeg[i + 2]) << 8) | usize::from(jpeg[i + 3]);
                if longueur < 2 || i + 2 + longueur > jpeg.len() {
                    return jpeg.to_vec();
                }
                if marqueur != 0xE1 && marqueur != 0xED {
                    sortie.extend_from_slice(&jpeg[i..i + 2 + longueur]);
                }
                i += 2 + longueur;
            }
        }
    }
    jpeg.to_vec()
}
