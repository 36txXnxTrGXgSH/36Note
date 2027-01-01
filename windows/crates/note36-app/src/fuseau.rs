//! Fuseau horaire du poste (FR-093) : les dates affichées ou insérées (F5, notes temporaires,
//! corbeille, journal IA, synchronisation, export Markdown) suivent l'heure réglée dans
//! Windows, et non plus l'heure de Paris fixe.
//!
//! La bibliothèque standard ne connaît pas l'heure locale, et `GetTimeZoneInformation`
//! demanderait de l'`unsafe` (interdit) : la règle du fuseau est lue **une fois par processus**
//! dans le registre par `reg.exe query`, sans fenêtre de console, appelé par son chemin complet
//! `%SystemRoot%\System32\reg.exe` (FR-119 : Windows chercherait sinon d'abord un `reg.exe` dans
//! le dossier du programme puis le dossier courant) : le nom du fuseau réglé
//! (`TimeZoneInformation\TimeZoneKeyName`, et la case « ajuster l'heure d'été »), puis sa règle
//! documentée `TZI` (`REG_TZI_FORMAT` : biais, biais standard, biais d'été, deux `SYSTEMTIME`)
//! dans `Time Zones\<nom>`. En cas d'échec (commande absente, sortie illisible), repli sur
//! l'heure d'Europe centrale, le fuseau de 36Note jusqu'ici. Les règles propres à une année
//! passée (« Dynamic DST ») ne sont pas lues :
//! la règle courante vaut pour toutes les années, ce qui suffit aux dates proches d'aujourd'hui.

#[cfg(not(test))]
use std::sync::OnceLock;

use note36_core::dates::{BasculeWindows, Fuseau, RegleWindows};

/// Clé du fuseau réglé sur le poste.
const CLE_REGLAGE: &str = r"HKLM\SYSTEM\CurrentControlSet\Control\TimeZoneInformation";
/// Base des fuseaux de Windows (une sous-clé par nom, valeur `TZI`).
const CLE_FUSEAUX: &str = r"HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Time Zones";

/// Fuseau du poste, lu au premier appel (quelques dizaines de millisecondes) puis gardé.
#[cfg(not(test))]
pub fn du_poste() -> Fuseau {
    static FUSEAU: OnceLock<Fuseau> = OnceLock::new();
    *FUSEAU.get_or_init(|| lire_registre().unwrap_or(Fuseau::EuropeCentrale))
}

/// Dans les tests, l'heure d'Europe centrale, quel que soit le réglage du poste : les dates
/// attendues ne dépendent pas de la machine (FR-103). La lecture du registre a son propre test.
#[cfg(test)]
pub fn du_poste() -> Fuseau {
    Fuseau::EuropeCentrale
}

/// Lit le fuseau sur un fil à part, pour que le premier affichage d'une date n'attende pas.
pub fn preparer() {
    let _ = std::thread::Builder::new()
        .name("36note-fuseau".to_owned())
        .spawn(du_poste);
}

/// Chemin complet de `reg.exe` : jamais un `reg.exe` posé à côté du programme ou dans le dossier
/// courant (FR-119).
pub fn chemin_reg(racine_systeme: Option<&std::ffi::OsStr>) -> std::path::PathBuf {
    dossier_windows(racine_systeme).join("System32").join("reg.exe")
}

/// Dossier de Windows d'après `%SystemRoot%` (à défaut `C:\Windows`).
pub fn dossier_windows(racine_systeme: Option<&std::ffi::OsStr>) -> std::path::PathBuf {
    racine_systeme
        .filter(|r| std::path::Path::new(r).is_absolute())
        .map_or_else(
            || std::path::PathBuf::from(r"C:\Windows"),
            std::path::PathBuf::from,
        )
}

#[cfg(windows)]
fn reg_query(arguments: &[&str]) -> Option<String> {
    use std::os::windows::process::CommandExt;
    /// `CREATE_NO_WINDOW` : pas de console qui clignote.
    const SANS_FENETRE: u32 = 0x0800_0000;
    let reg = chemin_reg(std::env::var_os("SystemRoot").as_deref());
    let sortie = std::process::Command::new(reg)
        .arg("query")
        .args(arguments)
        .creation_flags(SANS_FENETRE)
        .output()
        .ok()?;
    sortie
        .status
        .success()
        .then(|| String::from_utf8_lossy(&sortie.stdout).into_owned())
}

#[cfg(windows)]
fn lire_registre() -> Option<Fuseau> {
    let (nom, sans_ete) = reglage_du_poste(&reg_query(&[CLE_REGLAGE])?)?;
    let cle = format!(r"{CLE_FUSEAUX}\{nom}");
    let tzi = valeur(&reg_query(&[cle.as_str(), "/v", "TZI"])?, "TZI")?.to_owned();
    regle_tzi(&tzi, sans_ete).map(Fuseau::Windows)
}

#[cfg(not(windows))]
fn lire_registre() -> Option<Fuseau> {
    None
}

/// Valeur `nom` d'une sortie de `reg query` (ligne « nom TYPE valeur », la valeur pouvant
/// contenir des espaces).
fn valeur<'a>(sortie: &'a str, nom: &str) -> Option<&'a str> {
    sortie.lines().find_map(|ligne| {
        let reste = ligne.trim_start().strip_prefix(nom)?;
        let reste = reste.strip_prefix(char::is_whitespace)?.trim_start();
        let (genre, valeur) = reste.split_once(char::is_whitespace)?;
        genre.starts_with("REG_").then(|| valeur.trim())
    })
}

/// Nom du fuseau réglé et « heure d'été désactivée », d'après `reg query` de la clé du réglage.
pub fn reglage_du_poste(sortie: &str) -> Option<(String, bool)> {
    let nom = valeur(sortie, "TimeZoneKeyName")
        .filter(|n| !n.is_empty() && !n.contains(['\\', '/', '"']) && n.chars().all(|c| !c.is_control()))?;
    let sans_ete = valeur(sortie, "DynamicDaylightTimeDisabled").is_some_and(|v| v != "0x0");
    Some((nom.to_owned(), sans_ete))
}

/// Règle d'une valeur `TZI` (`REG_TZI_FORMAT`, 44 octets en hexadécimal) ; `None` si elle est
/// illisible. `sans_ete` : la case « ajuster l'heure d'été » est décochée.
pub fn regle_tzi(hexa: &str, sans_ete: bool) -> Option<RegleWindows> {
    if hexa.len() != 88 || !hexa.is_ascii() {
        return None;
    }
    let octet = |i: usize| u8::from_str_radix(hexa.get(2 * i..2 * i + 2)?, 16).ok();
    let mot = |i: usize| -> Option<u32> { Some(u32::from(octet(i)?) | (u32::from(octet(i + 1)?) << 8)) };
    let long = |i: usize| -> Option<i32> {
        Some(i32::from_le_bytes([
            octet(i)?,
            octet(i + 1)?,
            octet(i + 2)?,
            octet(i + 3)?,
        ]))
    };
    // SYSTEMTIME : wYear, wMonth, wDayOfWeek, wDay, wHour, wMinute… (mots de 16 bits).
    let bascule = |debut: usize| -> Option<Option<BasculeWindows>> {
        let annee = mot(debut)?;
        let mois = mot(debut + 2)?;
        let jour_semaine = mot(debut + 4)?;
        let jour = mot(debut + 6)?;
        let heure = mot(debut + 8)?;
        let minute = mot(debut + 10)?;
        // Mois 0 : pas d'heure d'été ; année non nulle : date absolue, que Windows n'emploie
        // pas pour ses fuseaux (non prise en charge : pas d'heure d'été).
        if mois == 0 || annee != 0 {
            return Some(None);
        }
        if mois > 12 || jour_semaine > 6 || !(1..=5).contains(&jour) || heure > 23 || minute > 59 {
            return None;
        }
        Some(Some(BasculeWindows {
            mois,
            semaine: jour,
            jour_semaine,
            heure,
            minute,
        }))
    };
    let (debut_standard, debut_ete) = (bascule(12)?, bascule(28)?);
    let (debut_standard, debut_ete) = if sans_ete || debut_standard.is_none() || debut_ete.is_none() {
        (None, None)
    } else {
        (debut_standard, debut_ete)
    };
    Some(RegleWindows {
        biais: long(0)?,
        biais_standard: long(4)?,
        biais_ete: long(8)?,
        debut_standard,
        debut_ete,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use note36_core::dates::DateLocale;

    /// Sortie de `reg query` de la clé du réglage d'un poste réglé sur Paris.
    const REGLAGE: &str = "\r\nHKEY_LOCAL_MACHINE\\SYSTEM\\CurrentControlSet\\Control\\TimeZoneInformation\r\n\
        \x20   Bias    REG_DWORD    0xffffffc4\r\n\
        \x20   DaylightBias    REG_DWORD    0xffffffc4\r\n\
        \x20   StandardStart    REG_BINARY    00000A00050003000000000000000000\r\n\
        \x20   TimeZoneKeyName    REG_SZ    Romance Standard Time\r\n\
        \x20   DynamicDaylightTimeDisabled    REG_DWORD    0x0\r\n";
    /// Valeurs `TZI` de Windows : Paris, New York, Jérusalem (vendredi), Sydney (été austral).
    const PARIS: &str =
        "C4FFFFFF00000000C4FFFFFF00000A0000000500030000000000000000000300000005000200000000000000";
    const NEW_YORK: &str =
        "2C01000000000000C4FFFFFF00000B0000000100020000000000000000000300000002000200000000000000";
    const JERUSALEM: &str =
        "88FFFFFF00000000C4FFFFFF00000A0000000500020000000000000000000300050005000200000000000000";
    const SYDNEY: &str =
        "A8FDFFFF00000000C4FFFFFF0000040000000100030000000000000000000A00000001000200000000000000";

    fn heure(tzi: &str, ms: i64) -> String {
        let regle = regle_tzi(tzi, false).unwrap_or_else(|| panic!("règle attendue"));
        DateLocale::depuis_epoch_ms(ms, Fuseau::Windows(regle)).jour_et_heure()
    }

    #[test]
    fn reg_par_son_chemin_complet() {
        use std::ffi::OsStr;
        use std::path::Path;
        assert_eq!(
            chemin_reg(Some(OsStr::new(r"E:\Systeme"))),
            Path::new(r"E:\Systeme\System32\reg.exe")
        );
        // Variable absente, vide ou relative : jamais une recherche dans le dossier courant.
        for racine in [None, Some(OsStr::new("")), Some(OsStr::new("Windows"))] {
            assert_eq!(chemin_reg(racine), Path::new(r"C:\Windows\System32\reg.exe"));
        }
        let source = include_str!("fuseau.rs");
        let appel = ["Command::new(", "\"reg\")"].concat();
        assert!(!source.contains(&appel), "reg appelé par son seul nom");
    }

    #[test]
    fn nom_du_fuseau_regle() {
        assert_eq!(
            reglage_du_poste(REGLAGE),
            Some(("Romance Standard Time".to_owned(), false))
        );
        let sans = REGLAGE.replace("Disabled    REG_DWORD    0x0", "Disabled    REG_DWORD    0x1");
        assert_eq!(
            reglage_du_poste(&sans),
            Some(("Romance Standard Time".to_owned(), true))
        );
        assert_eq!(reglage_du_poste("rien"), None);
        let piege = REGLAGE.replace("Romance Standard Time", r"..\..\Run");
        assert_eq!(reglage_du_poste(&piege), None, "jamais de chemin dans le nom");
    }

    #[test]
    fn regles_tzi() {
        let paris = regle_tzi(PARIS, false).unwrap_or_else(|| panic!("règle attendue"));
        assert_eq!(
            (paris.biais, paris.biais_standard, paris.biais_ete),
            (-60, 0, -60)
        );
        let ete = paris.debut_ete.unwrap_or_else(|| panic!("heure d'été"));
        assert_eq!((ete.mois, ete.semaine, ete.jour_semaine, ete.heure), (3, 5, 0, 2));
        // Même heure que l'Europe centrale : 2026-12-19 13:05 UTC → 14:05 ; 2026-07-01 10:30 UTC
        // → 12:30.
        assert_eq!(heure(PARIS, 1_797_685_500_000), "19/12/2026 14:05");
        assert_eq!(heure(PARIS, 1_782_901_800_000), "01/07/2026 12:30");
        for t in (1_767_225_600_000_i64..1_798_761_600_000).step_by(3_600_000 * 7) {
            let regle = Fuseau::Windows(paris);
            assert_eq!(regle.decalage_ms(t), Fuseau::EuropeCentrale.decalage_ms(t), "{t}");
        }
        // 2026-07-01 16:00 UTC → 12:00 à New York (UTC−4), 19:00 à Jérusalem (UTC+3),
        // 02:00 le lendemain à Sydney (UTC+10, hiver austral).
        assert_eq!(heure(NEW_YORK, 1_782_921_600_000), "01/07/2026 12:00");
        assert_eq!(heure(JERUSALEM, 1_782_921_600_000), "01/07/2026 19:00");
        assert_eq!(heure(SYDNEY, 1_782_921_600_000), "02/07/2026 02:00");
        // 2026-12-19 13:05 UTC → 00:05 le 20 à Sydney (UTC+11, été austral).
        assert_eq!(heure(SYDNEY, 1_797_685_500_000), "20/12/2026 00:05");
        // Case « ajuster l'heure d'été » décochée : heure standard toute l'année.
        let sans = regle_tzi(PARIS, true).unwrap_or_else(|| panic!("règle attendue"));
        assert_eq!((sans.debut_ete, sans.debut_standard), (None, None));
        assert_eq!(Fuseau::Windows(sans).decalage_ms(1_782_901_800_000), 3_600_000);
        // Illisible : pas de règle (repli sur l'Europe centrale).
        assert!(regle_tzi("", false).is_none());
        assert!(regle_tzi(&PARIS.replace("C4", "ZZ"), false).is_none());
        assert!(
            regle_tzi(&PARIS.replace("00000A00", "00000D00"), false).is_none(),
            "mois 13"
        );
    }

    #[test]
    fn registre_du_poste_lu_sans_panique() {
        // Sur un poste Windows, le registre est lu ; ailleurs (ou clé absente), `None`.
        if let Some(f) = lire_registre() {
            let decalage = f.decalage_ms(1_797_685_500_000);
            assert!(decalage.abs() <= 14 * 3_600_000, "décalage plausible");
        }
        assert_eq!(du_poste(), Fuseau::EuropeCentrale, "tests indépendants du poste");
    }
}
