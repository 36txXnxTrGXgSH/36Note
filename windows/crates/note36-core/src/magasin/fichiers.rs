//! Écriture atomique, reprises, copies des fichiers illisibles, ménage des temporaires.
//!
//! Écrire = un temporaire `<nom>-<uuid>.tmp` dans le même dossier, `sync_all`, puis renommage sur
//! la destination. Un plantage à n'importe quel moment laisse soit l'ancien fichier, soit le
//! nouveau, jamais un fichier à moitié écrit.

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use super::ErreurMagasin;
use crate::dates::date_civile;

/// Attentes entre les reprises d'une opération refusée (fichier tenu par un antivirus,
/// OneDrive…) : une première tentative, puis cinq reprises.
pub const REPRISES_MS: [u64; 5] = [50, 100, 200, 400, 800];

/// Âge au-delà duquel un temporaire orphelin (plantage pendant une écriture) est supprimé.
pub const AGE_TEMPORAIRE_ORPHELIN: Duration = Duration::from_secs(3600);

/// Écrit `octets` dans `chemin` de façon atomique, sans copie de secours. Sert à `meta-pc.json`,
/// `config.json`, aux images, à la corbeille…
pub fn ecrire_atomique(chemin: &Path, octets: &[u8]) -> Result<(), ErreurMagasin> {
    ecrire_atomique_avec_secours(chemin, octets, None)
}

/// Copie de secours à tenir lors d'une écriture.
pub(crate) struct Secours<'a> {
    /// Chemin de la copie (`36note.json.bak`).
    pub chemin: &'a Path,
    /// Le contenu actuel est-il sain (il **se décode**, pas seulement du JSON bien formé) ?
    pub sain: &'a dyn Fn(&[u8]) -> bool,
}

/// Comme [`ecrire_atomique`], en copiant d'abord le fichier actuel vers la copie de secours —
/// sauf s'il n'est pas sain : il est alors gardé en `<nom>.illisible-<horodatage>` et la copie
/// de secours, sans doute meilleure, n'est pas écrasée.
pub(crate) fn ecrire_atomique_avec_secours(
    chemin: &Path,
    octets: &[u8],
    secours: Option<Secours<'_>>,
) -> Result<(), ErreurMagasin> {
    let temporaire = chemin_temporaire(chemin);
    let resultat = ecrire_puis_renommer(chemin, &temporaire, octets, secours);
    if resultat.is_err() {
        // Le temporaire ne sert plus à rien ; l'original, lui, n'a pas été touché.
        let _ = fs::remove_file(&temporaire);
    }
    resultat
}

fn ecrire_puis_renommer(
    chemin: &Path,
    temporaire: &Path,
    octets: &[u8],
    secours: Option<Secours<'_>>,
) -> Result<(), ErreurMagasin> {
    let mut fichier = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(temporaire)
        .map_err(|e| ErreurMagasin::io("créer le fichier temporaire", temporaire, e))?;
    fichier
        .write_all(octets)
        .and_then(|()| fichier.sync_all())
        .map_err(|e| ErreurMagasin::io("écrire le fichier temporaire", temporaire, e))?;
    drop(fichier);

    if let Some(secours) = secours {
        garder_l_actuel(chemin, &secours)?;
    }

    avec_reprises(|| fs::rename(temporaire, chemin))
        .map_err(|e| ErreurMagasin::io("remplacer le fichier", chemin, e))
}

/// Copie le fichier actuel vers la copie de secours s'il est sain, sinon le garde à part.
fn garder_l_actuel(chemin: &Path, secours: &Secours<'_>) -> Result<(), ErreurMagasin> {
    let actuel = match lire_avec_reprises(chemin) {
        Ok(octets) => octets,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(ErreurMagasin::io("lire le fichier actuel", chemin, e)),
    };
    if (secours.sain)(&actuel) {
        ecrire_atomique(secours.chemin, &actuel)
    } else {
        copier_illisible(chemin, &actuel).map(|_| ())
    }
}

/// Retire un BOM UTF-8 de tête, toléré en entrée.
pub(crate) fn sans_bom(octets: &[u8]) -> &[u8] {
    octets.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(octets)
}

/// `dossier\<nom sans extension>-<uuid>.tmp`.
fn chemin_temporaire(chemin: &Path) -> PathBuf {
    let nom = chemin
        .file_stem()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let fichier = format!("{nom}-{}.tmp", uuid::Uuid::new_v4());
    match chemin.parent() {
        Some(dossier) => dossier.join(fichier),
        None => PathBuf::from(fichier),
    }
}

/// Âge à partir duquel une date grossière est sûre : FAT arrondit à 2 s.
const DATE_FRAICHE: Duration = Duration::from_secs(3);

/// Date de modification, si « même taille et même date » suffit à dire que le fichier n'a pas
/// changé. Sur une clé USB les dates sont grossières (FAT : 2 s ; exFAT : 10 ms) : tant qu'une
/// telle date est toute fraîche, l'écriture suivante peut recevoir la même, et `None` oblige à
/// relire le contenu. Les dates de NTFS (100 ns) n'y tombent pour ainsi dire jamais.
pub(crate) fn date_fiable(meta: &fs::Metadata) -> Option<SystemTime> {
    let date = meta.modified().ok()?;
    let grossiere = date
        .duration_since(UNIX_EPOCH)
        .is_ok_and(|d| d.subsec_nanos() % 10_000_000 == 0);
    let fraiche = date.elapsed().map_or(true, |age| age < DATE_FRAICHE);
    (!(grossiere && fraiche)).then_some(date)
}

/// Lit un fichier, avec les mêmes reprises que l'écriture.
pub(crate) fn lire_avec_reprises(chemin: &Path) -> io::Result<Vec<u8>> {
    avec_reprises(|| fs::read(chemin))
}

/// Exécute `operation`, et la reprend après chaque attente de [`REPRISES_MS`] tant qu'elle
/// échoue pour une raison passagère (fichier introuvable : pas de reprise).
pub(crate) fn avec_reprises<T>(mut operation: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    let mut derniere = match operation() {
        Ok(valeur) => return Ok(valeur),
        Err(e) => e,
    };
    for attente in REPRISES_MS {
        if matches!(
            derniere.kind(),
            io::ErrorKind::NotFound | io::ErrorKind::InvalidInput
        ) {
            break;
        }
        thread::sleep(Duration::from_millis(attente));
        match operation() {
            Ok(valeur) => return Ok(valeur),
            Err(e) => derniere = e,
        }
    }
    Err(derniere)
}

/// Garde `octets` (le contenu illisible de `chemin`) dans `<nom>.illisible-<horodatage>`, sauf si
/// une copie identique existe déjà. Rend le chemin de la copie.
pub(crate) fn copier_illisible(chemin: &Path, octets: &[u8]) -> Result<PathBuf, ErreurMagasin> {
    let nom = chemin
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let prefixe = format!("{nom}.illisible-");
    let dossier = chemin.parent().unwrap_or_else(|| Path::new("."));

    if let Ok(entrees) = fs::read_dir(dossier) {
        for entree in entrees.flatten() {
            let meme_nom = entree.file_name().to_string_lossy().starts_with(&prefixe);
            let meme_taille = entree.metadata().is_ok_and(|m| m.len() == octets.len() as u64);
            if meme_nom && meme_taille && fs::read(entree.path()).is_ok_and(|o| o == octets) {
                return Ok(entree.path());
            }
        }
    }

    let base = format!("{prefixe}{}", horodatage(SystemTime::now()));
    let mut copie = dossier.join(&base);
    let mut rang = 2;
    while copie.exists() {
        copie = dossier.join(format!("{base}-{rang}"));
        rang += 1;
    }
    ecrire_atomique(&copie, octets)?;
    Ok(copie)
}

/// Supprime les temporaires `<nom>-<uuid>.tmp` du dossier plus vieux que `age` (écritures
/// interrompues par un plantage). Rend le nombre de fichiers supprimés.
pub(crate) fn nettoyer_temporaires(dossier: &Path, age: Duration) -> usize {
    let Ok(entrees) = fs::read_dir(dossier) else {
        return 0;
    };
    let maintenant = SystemTime::now();
    let mut supprimes = 0;
    for entree in entrees.flatten() {
        if !est_temporaire(&entree.file_name().to_string_lossy()) {
            continue;
        }
        let vieux = entree
            .metadata()
            .and_then(|m| m.modified())
            .is_ok_and(|date| maintenant.duration_since(date).is_ok_and(|d| d > age));
        if vieux && fs::remove_file(entree.path()).is_ok() {
            supprimes += 1;
        }
    }
    supprimes
}

/// Nom d'un temporaire de [`ecrire_atomique`] : `<nom>-<uuid>.tmp`.
fn est_temporaire(nom: &str) -> bool {
    let Some(sans_extension) = nom.strip_suffix(".tmp") else {
        return false;
    };
    let Some(debut) = sans_extension.len().checked_sub(36) else {
        return false;
    };
    sans_extension.is_char_boundary(debut)
        && sans_extension[..debut].ends_with('-')
        && uuid::Uuid::try_parse(&sans_extension[debut..]).is_ok()
}

/// Crée un dossier et ses parents.
pub(crate) fn creer_dossier(dossier: &Path) -> Result<(), ErreurMagasin> {
    fs::create_dir_all(dossier).map_err(|e| ErreurMagasin::io("créer le dossier", dossier, e))
}

/// Millisecondes depuis l'époque Unix (dates de `Item`, `exportedAt`).
pub fn maintenant_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

/// Horodatage UTC lisible et triable : `AAAAMMJJ-HHMMSS-mmm`.
pub(crate) fn horodatage(date: SystemTime) -> String {
    let duree = date.duration_since(UNIX_EPOCH).unwrap_or_default();
    let secondes = duree.as_secs();
    let jours = i64::try_from(secondes / 86_400).unwrap_or(0);
    let reste = secondes % 86_400;
    let (annee, mois, jour) = date_civile(jours);
    format!(
        "{annee:04}{mois:02}{jour:02}-{:02}{:02}{:02}-{:03}",
        reste / 3600,
        (reste % 3600) / 60,
        reste % 60,
        duree.subsec_millis()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn horodatage_lisible() {
        let date = UNIX_EPOCH + Duration::from_millis(1_765_631_130_042);
        assert_eq!(horodatage(date), "20251213-130530-042");
    }

    #[test]
    fn reconnait_les_temporaires() {
        assert!(est_temporaire("36note-0b1c6a0e-8c53-4d7e-9f0a-2a7e1c5b9d11.tmp"));
        assert!(est_temporaire("meta-pc-0b1c6a0e-8c53-4d7e-9f0a-2a7e1c5b9d11.tmp"));
        assert!(!est_temporaire("36note-pas-un-uuid.tmp"));
        assert!(!est_temporaire("0b1c6a0e-8c53-4d7e-9f0a-2a7e1c5b9d11.tmp"));
        assert!(!est_temporaire("36note.json"));
        assert!(!est_temporaire("é.tmp"));
    }

    #[test]
    fn bom_retire() {
        assert_eq!(sans_bom(b"\xEF\xBB\xBF{}"), b"{}");
        assert_eq!(sans_bom(b"{}"), b"{}");
    }
}
