//! Raccourcis Windows (`.lnk`) écrits et relus en Rust pur, d'après la spécification publique
//! [MS-SHLLINK] — sans COM (`WScript.Shell`), sans `unsafe`, sans dépendance.
//!
//! Écriture : en-tête de 76 octets ; `LinkTargetIDList` (poste de travail, volume `X:\`, puis
//! un élément de fichier par dossier, nom long en Unicode dans un bloc d'extension
//! `0xBEEF0004` de version 3 — le format de Windows XP, que les versions suivantes lisent
//! toujours) : c'est d'elle que le shell tire la cible (`IShellLink::GetPath`, lancement) ;
//! `LinkInfo` (chemin local de la cible, en ANSI et en Unicode : en-tête de `0x24` octets),
//! pour la résolution d'un raccourci dont la cible a bougé ; puis les chaînes Unicode
//! `NAME_STRING` (description), `WORKING_DIR`, `COMMAND_LINE_ARGUMENTS` et `ICON_LOCATION` ;
//! l'index de l'icône est dans l'en-tête.
//!
//! Lecture : assez pour retrouver la cible d'un raccourci écrit ici **ou par `WScript.Shell`**
//! (raccourcis des installations faites par `installer.ps1`, avec `LinkTargetIDList` et un
//! `LinkInfo` parfois sans chemin Unicode : l'ANSI est alors lu en Windows-1252). Un raccourci
//! illisible n'est jamais pris pour un des nôtres.

use std::io;
use std::path::{Path, PathBuf};

/// `HeaderSize`.
const TAILLE_EN_TETE: u32 = 0x4c;
/// `LinkCLSID` : 00021401-0000-0000-C000-000000000046.
const CLSID: [u8; 16] = [
    0x01, 0x14, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00, 0xc0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46,
];

// `LinkFlags`.
const A_LISTE_ID: u32 = 0x0000_0001;
const A_LINK_INFO: u32 = 0x0000_0002;
const A_NOM: u32 = 0x0000_0004;
const A_CHEMIN_RELATIF: u32 = 0x0000_0008;
const A_DOSSIER_TRAVAIL: u32 = 0x0000_0010;
const A_ARGUMENTS: u32 = 0x0000_0020;
const A_ICONE: u32 = 0x0000_0040;
const EST_UNICODE: u32 = 0x0000_0080;

/// `FILE_ATTRIBUTE_ARCHIVE` de la cible.
const ATTRIBUT_ARCHIVE: u32 = 0x20;
/// `SW_SHOWNORMAL`.
const AFFICHAGE_NORMAL: u32 = 1;
/// `VolumeIDAndLocalBasePath`.
const VOLUME_ET_CHEMIN_LOCAL: u32 = 0x1;
/// `DRIVE_FIXED`.
const DISQUE_FIXE: u32 = 3;

/// CLSID du poste de travail, {20D04FE0-3AEA-1069-A2D8-08002B30309D}, en ordre binaire.
const CLSID_POSTE: [u8; 16] = [
    0xe0, 0x4f, 0xd0, 0x20, 0xea, 0x3a, 0x69, 0x10, 0xa2, 0xd8, 0x08, 0x00, 0x2b, 0x30, 0x30, 0x9d,
];
/// Signature du bloc d'extension des éléments de fichier.
const SIGNATURE_BEEF0004: u32 = 0xbeef_0004;

/// Un raccourci vers un programme.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Raccourci {
    pub cible: PathBuf,
    pub arguments: String,
    pub dossier_travail: PathBuf,
    /// Fichier de l'icône (le plus souvent la cible) et index de l'icône dans ce fichier.
    pub icone: PathBuf,
    pub index_icone: i32,
    pub description: String,
}

fn u16_le(sortie: &mut Vec<u8>, v: u16) {
    sortie.extend_from_slice(&v.to_le_bytes());
}

fn u32_le(sortie: &mut Vec<u8>, v: u32) {
    sortie.extend_from_slice(&v.to_le_bytes());
}

/// Caractère en Windows-1252 (`?` s'il n'y figure pas) : copie ANSI du chemin, que Windows
/// n'emploie pas quand la copie Unicode est là.
fn vers_1252(c: char) -> u8 {
    let code = c as u32;
    if code < 0x80 || (0xa0..=0xff).contains(&code) {
        return code as u8;
    }
    CP1252_80_9F
        .iter()
        .position(|&u| u == c)
        .map_or(b'?', |i| 0x80 + i as u8)
}

fn depuis_1252(octet: u8) -> char {
    match octet {
        0x80..=0x9f => CP1252_80_9F[(octet - 0x80) as usize],
        _ => char::from(octet),
    }
}

/// Windows-1252, octets 0x80 à 0x9F (les cinq trous gardent le point de code C1).
const CP1252_80_9F: [char; 32] = [
    '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž', '\u{8f}', '\u{90}',
    '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}', 'ž', 'Ÿ',
];

fn utf16(texte: &str) -> Vec<u16> {
    texte.encode_utf16().collect()
}

/// `StringData` Unicode : nombre de caractères (`u16`), puis les caractères, sans zéro final.
fn chaine(sortie: &mut Vec<u8>, texte: &str) -> io::Result<()> {
    let unites = utf16(texte);
    let n = u16::try_from(unites.len())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "texte de raccourci trop long"))?;
    u16_le(sortie, n);
    for u in unites {
        u16_le(sortie, u);
    }
    Ok(())
}

/// Élément de fichier d'une liste d'identifiants : dossier (`0x31`) ou fichier (`0x32`), nom
/// principal ASCII (les autres caractères deviennent `_` ; le shell lit le nom long), puis le
/// bloc d'extension `0xBEEF0004` (version 3) portant le nom long en UTF-16.
fn element_fichier(nom: &str, dossier: bool) -> io::Result<Vec<u8>> {
    let mut e = vec![0, 0, if dossier { 0x31 } else { 0x32 }, 0];
    u32_le(&mut e, 0); // taille du fichier
    u32_le(&mut e, 0); // date de modification (FAT)
    u16_le(&mut e, if dossier { 0x10 } else { 0x20 }); // attributs
    e.extend(
        nom.chars()
            .map(|c| if c.is_ascii() && c != '\0' { c as u8 } else { b'_' }),
    );
    e.push(0);
    if e.len() % 2 == 1 {
        e.push(0);
    }
    let trop_long = || io::Error::new(io::ErrorKind::InvalidInput, "chemin de raccourci trop long");
    let debut_extension = u16::try_from(e.len()).map_err(|_| trop_long())?;
    let nom_long = utf16(nom);
    let taille_extension = u16::try_from(20 + 2 * (nom_long.len() + 1) + 2).map_err(|_| trop_long())?;
    u16_le(&mut e, taille_extension);
    u16_le(&mut e, 3); // version du bloc
    u32_le(&mut e, SIGNATURE_BEEF0004);
    u32_le(&mut e, 0); // création (FAT)
    u32_le(&mut e, 0); // dernier accès (FAT)
    u16_le(&mut e, 0x14); // identifiant de la version 3
    u16_le(&mut e, 0); // pas de nom localisé
    for u in nom_long {
        u16_le(&mut e, u);
    }
    u16_le(&mut e, 0);
    u16_le(&mut e, debut_extension);
    let taille = u16::try_from(e.len()).map_err(|_| trop_long())?;
    e[0..2].copy_from_slice(&taille.to_le_bytes());
    Ok(e)
}

/// `LinkTargetIDList` (taille comprise) d'un chemin local `X:\…` ; `None` pour un autre chemin
/// (réseau, `\\?\`) : le raccourci n'a alors que `LinkInfo`.
fn liste_identifiants(cible: &str) -> io::Result<Option<Vec<u8>>> {
    let mut caracteres = cible.chars();
    let (Some(lettre), Some(':'), Some('\\')) = (caracteres.next(), caracteres.next(), caracteres.next())
    else {
        return Ok(None);
    };
    if !lettre.is_ascii_alphabetic() {
        return Ok(None);
    }
    let composants: Vec<&str> = cible[3..].split('\\').filter(|c| !c.is_empty()).collect();
    let Some(dernier) = composants.len().checked_sub(1) else {
        return Ok(None);
    };
    let mut l = vec![0x14, 0x00, 0x1f, 0x50];
    l.extend_from_slice(&CLSID_POSTE);
    let mut volume = vec![0x19, 0x00, 0x2f];
    volume.extend(format!("{}:\\", lettre.to_ascii_uppercase()).bytes());
    volume.resize(0x19, 0);
    l.extend(volume);
    for (rang, nom) in composants.iter().enumerate() {
        l.extend(element_fichier(nom, rang != dernier)?);
    }
    u16_le(&mut l, 0); // TerminalID
    let taille = u16::try_from(l.len())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "chemin de raccourci trop long"))?;
    let mut sortie = Vec::with_capacity(l.len() + 2);
    u16_le(&mut sortie, taille);
    sortie.extend(l);
    Ok(Some(sortie))
}

/// Octets du fichier `.lnk`.
pub fn encoder(r: &Raccourci) -> io::Result<Vec<u8>> {
    let cible = r.cible.to_string_lossy();
    let liste = liste_identifiants(&cible)?;
    let mut flags = A_LINK_INFO | EST_UNICODE | A_DOSSIER_TRAVAIL | A_ICONE;
    if liste.is_some() {
        flags |= A_LISTE_ID;
    }
    if !r.description.is_empty() {
        flags |= A_NOM;
    }
    if !r.arguments.is_empty() {
        flags |= A_ARGUMENTS;
    }
    let mut o = Vec::with_capacity(512);
    // ShellLinkHeader.
    u32_le(&mut o, TAILLE_EN_TETE);
    o.extend_from_slice(&CLSID);
    u32_le(&mut o, flags);
    u32_le(&mut o, ATTRIBUT_ARCHIVE);
    o.extend_from_slice(&[0; 24]); // CreationTime, AccessTime, WriteTime
    u32_le(&mut o, 0); // FileSize
    o.extend_from_slice(&r.index_icone.to_le_bytes());
    u32_le(&mut o, AFFICHAGE_NORMAL);
    u16_le(&mut o, 0); // HotKey
    o.extend_from_slice(&[0; 10]); // Reserved1, Reserved2, Reserved3
    if let Some(liste) = liste {
        o.extend(liste);
    }

    // LinkInfo.
    let volume: Vec<u8> = {
        let mut v = Vec::new();
        u32_le(&mut v, 0x11); // VolumeIDSize
        u32_le(&mut v, DISQUE_FIXE);
        u32_le(&mut v, 0); // DriveSerialNumber
        u32_le(&mut v, 0x10); // VolumeLabelOffset
        v.push(0); // étiquette vide
        v
    };
    let ansi: Vec<u8> = cible.chars().map(vers_1252).chain([0]).collect();
    let unicode: Vec<u8> = utf16(&cible)
        .into_iter()
        .chain([0])
        .flat_map(u16::to_le_bytes)
        .collect();
    let en_tete_info: u32 = 0x24;
    let decalage_volume = en_tete_info;
    let decalage_ansi = decalage_volume + volume.len() as u32;
    let decalage_suffixe = decalage_ansi + ansi.len() as u32;
    let decalage_unicode = decalage_suffixe + 1;
    let decalage_suffixe_unicode = decalage_unicode + unicode.len() as u32;
    let taille_info = decalage_suffixe_unicode + 2;
    u32_le(&mut o, taille_info);
    u32_le(&mut o, en_tete_info);
    u32_le(&mut o, VOLUME_ET_CHEMIN_LOCAL);
    u32_le(&mut o, decalage_volume);
    u32_le(&mut o, decalage_ansi);
    u32_le(&mut o, 0); // CommonNetworkRelativeLinkOffset
    u32_le(&mut o, decalage_suffixe);
    u32_le(&mut o, decalage_unicode);
    u32_le(&mut o, decalage_suffixe_unicode);
    o.extend_from_slice(&volume);
    o.extend_from_slice(&ansi);
    o.push(0); // CommonPathSuffix vide
    o.extend_from_slice(&unicode);
    u16_le(&mut o, 0); // CommonPathSuffixUnicode vide

    // StringData, dans l'ordre de la spécification.
    if flags & A_NOM != 0 {
        chaine(&mut o, &r.description)?;
    }
    chaine(&mut o, &r.dossier_travail.to_string_lossy())?;
    if flags & A_ARGUMENTS != 0 {
        chaine(&mut o, &r.arguments)?;
    }
    chaine(&mut o, &r.icone.to_string_lossy())?;
    // TerminalBlock de ExtraData.
    u32_le(&mut o, 0);
    Ok(o)
}

/// Écrit le raccourci `chemin` (dossier créé au besoin), en remplaçant l'ancien.
pub fn ecrire(chemin: &Path, r: &Raccourci) -> io::Result<()> {
    if let Some(dossier) = chemin.parent() {
        std::fs::create_dir_all(dossier)?;
    }
    let octets = encoder(r)?;
    let mut provisoire = chemin.as_os_str().to_owned();
    provisoire.push(".provisoire");
    let provisoire = PathBuf::from(provisoire);
    std::fs::write(&provisoire, octets)?;
    std::fs::rename(&provisoire, chemin).inspect_err(|_| {
        let _ = std::fs::remove_file(&provisoire);
    })
}

/// Ce qu'on relit d'un raccourci.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RaccourciLu {
    pub cible: Option<PathBuf>,
    pub description: Option<String>,
    pub dossier_travail: Option<String>,
    pub arguments: Option<String>,
    pub icone: Option<String>,
    pub index_icone: i32,
}

fn lire_u16(o: &[u8], i: usize) -> Option<u16> {
    Some(u16::from_le_bytes(o.get(i..i + 2)?.try_into().ok()?))
}

fn lire_u32(o: &[u8], i: usize) -> Option<u32> {
    Some(u32::from_le_bytes(o.get(i..i + 4)?.try_into().ok()?))
}

/// Chaîne ANSI terminée par un zéro, à partir de `i`.
fn ansi_z(o: &[u8], i: usize) -> Option<String> {
    let reste = o.get(i..)?;
    let fin = reste.iter().position(|&b| b == 0)?;
    Some(reste[..fin].iter().copied().map(depuis_1252).collect())
}

/// Chaîne UTF-16 terminée par un zéro, à partir de `i`.
fn unicode_z(o: &[u8], i: usize) -> Option<String> {
    let mut unites = Vec::new();
    let mut j = i;
    loop {
        let u = lire_u16(o, j)?;
        if u == 0 {
            break;
        }
        unites.push(u);
        j += 2;
    }
    String::from_utf16(&unites).ok()
}

/// Cible d'un `LinkInfo` commençant à `debut`.
fn cible_link_info(o: &[u8], debut: usize) -> Option<PathBuf> {
    let en_tete = lire_u32(o, debut + 4)? as usize;
    let drapeaux = lire_u32(o, debut + 8)?;
    if drapeaux & VOLUME_ET_CHEMIN_LOCAL == 0 {
        return None;
    }
    if en_tete >= 0x24 {
        let base = lire_u32(o, debut + 28)? as usize;
        let suffixe = lire_u32(o, debut + 32)? as usize;
        if base != 0 {
            let mut chemin = unicode_z(o, debut + base)?;
            if suffixe != 0 {
                chemin.push_str(&unicode_z(o, debut + suffixe)?);
            }
            return Some(PathBuf::from(chemin));
        }
    }
    let base = lire_u32(o, debut + 16)? as usize;
    let suffixe = lire_u32(o, debut + 24)? as usize;
    let mut chemin = ansi_z(o, debut + base)?;
    if suffixe != 0 {
        chemin.push_str(&ansi_z(o, debut + suffixe)?);
    }
    Some(PathBuf::from(chemin))
}

/// Relit un raccourci ; `None` s'il n'en est pas un.
pub fn lire(o: &[u8]) -> Option<RaccourciLu> {
    if lire_u32(o, 0)? != TAILLE_EN_TETE || o.get(4..20)? != CLSID {
        return None;
    }
    let flags = lire_u32(o, 0x14)?;
    let mut lu = RaccourciLu {
        index_icone: i32::from_le_bytes(o.get(0x38..0x3c)?.try_into().ok()?),
        ..RaccourciLu::default()
    };
    let mut i = TAILLE_EN_TETE as usize;
    if flags & A_LISTE_ID != 0 {
        i += 2 + lire_u16(o, i)? as usize;
    }
    if flags & A_LINK_INFO != 0 {
        let taille = lire_u32(o, i)? as usize;
        lu.cible = cible_link_info(o, i);
        i += taille;
    }
    let unicode = flags & EST_UNICODE != 0;
    let mut suivante = |present: bool| -> Option<Option<String>> {
        if !present {
            return Some(None);
        }
        let n = lire_u16(o, i)? as usize;
        let texte = if unicode {
            let unites: Option<Vec<u16>> = (0..n).map(|k| lire_u16(o, i + 2 + 2 * k)).collect();
            i += 2 + 2 * n;
            String::from_utf16(&unites?).ok()?
        } else {
            let octets = o.get(i + 2..i + 2 + n)?;
            i += 2 + n;
            octets.iter().copied().map(depuis_1252).collect()
        };
        Some(Some(texte))
    };
    lu.description = suivante(flags & A_NOM != 0)?;
    let _relatif = suivante(flags & A_CHEMIN_RELATIF != 0)?;
    lu.dossier_travail = suivante(flags & A_DOSSIER_TRAVAIL != 0)?;
    lu.arguments = suivante(flags & A_ARGUMENTS != 0)?;
    lu.icone = suivante(flags & A_ICONE != 0)?;
    Some(lu)
}

/// Cible du raccourci `chemin`, ou `None` (absent, illisible).
pub fn cible_du_fichier(chemin: &Path) -> Option<PathBuf> {
    lire(&std::fs::read(chemin).ok()?)?.cible
}

#[cfg(test)]
mod tests {
    use super::*;

    fn exemple() -> Raccourci {
        Raccourci {
            cible: PathBuf::from(r"C:\Profils\Élodie Inventée\AppData\Local\Programs\36Note\36note.exe"),
            arguments: "--rapide".to_owned(),
            dossier_travail: PathBuf::from(r"C:\Profils\Élodie Inventée\AppData\Local\Programs\36Note"),
            icone: PathBuf::from(r"C:\Profils\Élodie Inventée\AppData\Local\Programs\36Note\36note.exe"),
            index_icone: 1,
            description: "36Note : notes rapides".to_owned(),
        }
    }

    #[test]
    fn aller_retour() {
        let r = exemple();
        let octets = encoder(&r).unwrap();
        let lu = lire(&octets).unwrap();
        assert_eq!(lu.cible.as_ref(), Some(&r.cible));
        assert_eq!(lu.arguments.as_deref(), Some("--rapide"));
        assert_eq!(lu.description.as_deref(), Some("36Note : notes rapides"));
        assert_eq!(
            lu.dossier_travail.as_deref(),
            Some(r.dossier_travail.to_string_lossy().as_ref())
        );
        assert_eq!(lu.icone.as_deref(), Some(r.icone.to_string_lossy().as_ref()));
        assert_eq!(lu.index_icone, 1);
    }

    #[test]
    fn sans_arguments_ni_description() {
        let r = Raccourci {
            arguments: String::new(),
            description: String::new(),
            index_icone: 0,
            ..exemple()
        };
        let octets = encoder(&r).unwrap();
        let flags = u32::from_le_bytes(octets[0x14..0x18].try_into().unwrap());
        assert_eq!(flags & (A_ARGUMENTS | A_NOM), 0);
        let lu = lire(&octets).unwrap();
        assert_eq!(lu.arguments, None);
        assert_eq!(lu.description, None);
        assert_eq!(lu.index_icone, 0);
        assert_eq!(lu.cible, Some(r.cible));
    }

    /// Structure de l'en-tête et du `LinkInfo` selon [MS-SHLLINK].
    #[test]
    fn structure_conforme() {
        let octets = encoder(&exemple()).unwrap();
        assert_eq!(lire_u32(&octets, 0), Some(0x4c));
        assert_eq!(&octets[4..20], &CLSID);
        let flags = lire_u32(&octets, 0x14).unwrap();
        assert_eq!(flags & A_LISTE_ID, A_LISTE_ID);
        // LinkTargetIDList : poste de travail, volume, puis les éléments.
        let taille_liste = lire_u16(&octets, 0x4c).unwrap() as usize;
        let liste = &octets[0x4e..0x4e + taille_liste];
        assert_eq!(&liste[..4], &[0x14, 0x00, 0x1f, 0x50]);
        assert_eq!(&liste[4..20], &CLSID_POSTE);
        assert_eq!(&liste[20..26], &[0x19, 0x00, 0x2f, b'C', b':', b'\\']);
        let mut i = 20 + 0x19;
        let mut noms = Vec::new();
        loop {
            let taille = lire_u16(liste, i).unwrap() as usize;
            if taille == 0 {
                break;
            }
            let element = &liste[i..i + taille];
            // Bloc d'extension : son début est donné par les deux derniers octets.
            let debut = lire_u16(element, taille - 2).unwrap() as usize;
            assert_eq!(lire_u32(element, debut + 4), Some(SIGNATURE_BEEF0004));
            assert_eq!(
                lire_u16(element, debut) as Option<u16>,
                Some((taille - debut) as u16)
            );
            noms.push((element[2], unicode_z(element, debut + 20).unwrap()));
            i += taille;
        }
        assert_eq!(i + 2, taille_liste, "TerminalID en dernier");
        let attendus = [
            "Profils",
            "Élodie Inventée",
            "AppData",
            "Local",
            "Programs",
            "36Note",
        ];
        for (rang, nom) in attendus.iter().enumerate() {
            assert_eq!(noms[rang], (0x31, (*nom).to_owned()));
        }
        assert_eq!(noms.last(), Some(&(0x32, "36note.exe".to_owned())));
        let info = 0x4e + taille_liste;
        let taille = lire_u32(&octets, info).unwrap() as usize;
        assert_eq!(lire_u32(&octets, info + 4), Some(0x24));
        // Volume : taille 0x11, disque fixe.
        let volume = info + lire_u32(&octets, info + 12).unwrap() as usize;
        assert_eq!(lire_u32(&octets, volume), Some(0x11));
        assert_eq!(lire_u32(&octets, volume + 4), Some(3));
        // Copie ANSI en Windows-1252 : « É » = 0xC9.
        let ansi = ansi_z(&octets, info + lire_u32(&octets, info + 16).unwrap() as usize).unwrap();
        assert!(ansi.contains("Élodie"));
        // Fin : bloc terminal de ExtraData.
        assert_eq!(&octets[octets.len() - 4..], &[0, 0, 0, 0]);
        assert!(info + taille < octets.len());
    }

    /// Raccourci à la façon de `WScript.Shell` : `LinkTargetIDList` présent, `LinkInfo` à
    /// en-tête de `0x1c` (ANSI seulement), chemin coupé en base + suffixe.
    #[test]
    fn raccourci_ansi_avec_liste_d_identifiants() {
        let mut o = Vec::new();
        u32_le(&mut o, 0x4c);
        o.extend_from_slice(&CLSID);
        u32_le(&mut o, A_LISTE_ID | A_LINK_INFO | A_DOSSIER_TRAVAIL | EST_UNICODE);
        o.extend_from_slice(&[0; 0x4c - 0x18]);
        // IDList factice de 6 octets.
        u16_le(&mut o, 6);
        o.extend_from_slice(&[1, 2, 3, 4, 0, 0]);
        let base = b"C:\\Profil\\Fran\xe7ois\\";
        let suffixe = b"36note.exe";
        let debut_base = 0x1c + 0x11;
        let debut_suffixe = debut_base + base.len() + 1;
        let taille = debut_suffixe + suffixe.len() + 1;
        u32_le(&mut o, taille as u32);
        u32_le(&mut o, 0x1c);
        u32_le(&mut o, 1);
        u32_le(&mut o, 0x1c);
        u32_le(&mut o, debut_base as u32);
        u32_le(&mut o, 0);
        u32_le(&mut o, debut_suffixe as u32);
        u32_le(&mut o, 0x11);
        u32_le(&mut o, 3);
        u32_le(&mut o, 0);
        u32_le(&mut o, 0x10);
        o.push(0);
        o.extend_from_slice(base);
        o.push(0);
        o.extend_from_slice(suffixe);
        o.push(0);
        chaine(&mut o, r"C:\Profil\François").unwrap();
        u32_le(&mut o, 0);
        let lu = lire(&o).unwrap();
        assert_eq!(lu.cible, Some(PathBuf::from(r"C:\Profil\François\36note.exe")));
        assert_eq!(lu.dossier_travail.as_deref(), Some(r"C:\Profil\François"));
    }

    #[test]
    fn chemin_reseau_sans_liste_d_identifiants() {
        let r = Raccourci {
            cible: PathBuf::from(r"\\serveur\partage\36note.exe"),
            ..exemple()
        };
        let octets = encoder(&r).unwrap();
        assert_eq!(lire_u32(&octets, 0x14).unwrap() & A_LISTE_ID, 0);
        assert_eq!(lire(&octets).unwrap().cible, Some(r.cible));
    }

    #[test]
    fn fichiers_qui_ne_sont_pas_des_raccourcis() {
        assert_eq!(lire(b""), None);
        assert_eq!(lire(b"pas un raccourci du tout, mais du texte"), None);
        let mut tronque = encoder(&exemple()).unwrap();
        tronque.truncate(100);
        assert!(lire(&tronque).is_none_or(|l| l.icone.is_none()));
    }

    #[test]
    fn ecriture_sur_disque() {
        let dossier = std::env::temp_dir().join(format!("36note-raccourci-{}", std::process::id()));
        let chemin = dossier.join("Menu inventé").join("36Note.lnk");
        ecrire(&chemin, &exemple()).unwrap();
        ecrire(&chemin, &exemple()).unwrap();
        assert_eq!(cible_du_fichier(&chemin), Some(exemple().cible));
        assert_eq!(std::fs::read_dir(chemin.parent().unwrap()).unwrap().count(), 1);
        std::fs::remove_dir_all(&dossier).unwrap();
    }
}
