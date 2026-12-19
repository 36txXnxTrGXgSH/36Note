//! Changement du dossier des notes (D-051, FR-124) : analyse du dossier choisi, copie
//! vérifiée, puis bascule en deux temps.
//!
//! 1. [`analyser`] : le dossier choisi contient-il déjà des notes (« Utiliser ces notes ») ou
//!    faut-il y copier les notes actuelles (« Y déplacer mes notes ») ? Refus : dossier dans
//!    l'actuel (ou l'inverse), dossier du système, dossier non accessible en écriture.
//! 2. [`preparer`] : sous l'exclusivité de l'ancien dossier (aucun autre 36Note ni connecteur
//!    IA, et personne ne peut s'y installer) et sous son verrou `36note.lock` (aucune écriture
//!    de ce processus non plus), copie **dans un dossier temporaire à côté de la cible**,
//!    vérification de chaque fichier par son empreinte SHA-256 (l'original relu et la copie
//!    relue), renommage du temporaire en cible, puis première étape de la [`Bascule`] (le
//!    repère). L'ancien dossier n'est que **lu** ; un échec ou une annulation à n'importe quel
//!    moment efface le temporaire et laisse tout comme avant (repère compris).
//! 3. [`Pret::fermer`], une fois l'application fermée (plus aucun fichier ouvert dans l'ancien
//!    dossier) : l'ancien dossier est **renommé** `<nom>.ancien-<date>`, jamais effacé.
//!
//! Cas du dossier par défaut `%APPDATA%\36Note`, qui porte aussi le repère :
//! - en partir : le nouveau repère est préparé dans `36Note.repere`, puis `36Note` devient
//!   `36Note.ancien-<date>` et `36Note.repere` devient `36Note` ;
//! - y revenir : la copie est faite dans `36Note.retour`, qui prend la place de `36Note`
//!   (lequel ne portait que le repère).
//!
//! Entre deux renommages, un plantage laisse `36Note` absent : `Emplacement::resoudre`
//! achève alors le changement (voir `magasin/repere.rs`) ; aucune donnée n'est perdue.

#[cfg(test)]
mod tests;

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use sha2::{Digest, Sha256};

use crate::dates::date_civile;
use crate::magasin::{
    ErreurMagasin, Exclusivite, FICHIER_DONNEES, FICHIER_PRESENCE, FICHIER_REPERE, Garde, Magasin,
    NOM_DOSSIER_PAR_DEFAUT, SUFFIXE_REPERE_EN_COURS, SUFFIXE_RETOUR, avec_reprises, avec_suffixe,
    cle_de_comparaison, ecrire_repere, exclusivite, meme_dossier, retirer_repere,
};

/// Fichiers de la racine du dossier des données qui ne sont pas copiés : les verrous (tenus,
/// donc illisibles) et le repère (il dit où sont les notes, il n'en fait pas partie).
pub const NON_COPIES: [&str; 3] = ["36note.lock", FICHIER_PRESENCE, FICHIER_REPERE];

/// Avertissement (pas un refus) pour un dossier synchronisé dans le nuage (D-051).
pub const AVERTISSEMENT_NUAGE: &str = "un même dossier ouvert par deux PC à la fois n'est pas pris en \
     charge ; pour partager entre PC, utilisez la synchronisation par dossier partagé";

/// Taille des morceaux lus et écrits pendant la copie.
const MORCEAU: usize = 1024 * 1024;

/// Erreurs d'un changement de dossier. Aucune ne cite un contenu de note.
#[derive(Debug, thiserror::Error)]
pub enum ErreurDeplacement {
    #[error("c'est déjà le dossier des notes")]
    MemeDossier,
    #[error("le dossier choisi est à l'intérieur du dossier des notes actuel")]
    DansLActuel,
    #[error("le dossier choisi contient le dossier des notes actuel")]
    ContientLActuel,
    #[error("« {} » est un dossier du système ou des programmes : choisissez un dossier à vous", .0.display())]
    DossierSysteme(PathBuf),
    #[error("le dossier « {} » n'est pas accessible en écriture : {source}", chemin.display())]
    NonInscriptible {
        chemin: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("le dossier « {} » est introuvable", .0.display())]
    Introuvable(PathBuf),
    #[error(
        "le dossier « {} » existe déjà et ne contient pas de notes 36Note : choisissez un autre dossier",
        .0.display()
    )]
    CibleOccupee(PathBuf),
    #[error("« {} » est un lien ou un point de montage : non pris en charge dans le dossier des notes", .0.display())]
    Lien(PathBuf),
    #[error(
        "« {} » reste d'un changement de dossier interrompu : renommez-le ou supprimez-le, puis réessayez",
        .0.display()
    )]
    ResteInterrompu(PathBuf),
    #[error("un autre 36Note ou le connecteur IA utilise le dossier des notes : fermez-le, puis réessayez")]
    Occupe,
    #[error("copie annulée")]
    Annule,
    #[error("la copie de « {} » ne correspond pas à l'original", .0.display())]
    CopieDifferente(PathBuf),
    #[error("impossible de {action} « {} » : {source}", chemin.display())]
    Io {
        action: &'static str,
        chemin: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error(transparent)]
    Magasin(#[from] ErreurMagasin),
}

fn io_err<'a>(action: &'static str, chemin: &'a Path) -> impl FnOnce(io::Error) -> ErreurDeplacement + 'a {
    move |source| ErreurDeplacement::Io {
        action,
        chemin: chemin.to_path_buf(),
        source,
    }
}

/// Ce que le dossier choisi permet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Choix {
    /// Le dossier contient déjà des notes 36Note : les utiliser, sans copie.
    Utiliser(PathBuf),
    /// Copier les notes actuelles dans ce dossier (absent, ou vide).
    Deplacer(PathBuf),
}

impl Choix {
    /// Le futur dossier des notes.
    pub fn dossier(&self) -> &Path {
        match self {
            Self::Utiliser(d) | Self::Deplacer(d) => d,
        }
    }
}

/// Le dossier contient-il des notes 36Note (`36note.json` ou sa copie de secours) ?
pub fn contient_des_notes(dossier: &Path) -> bool {
    dossier.join(FICHIER_DONNEES).is_file() || dossier.join(format!("{FICHIER_DONNEES}.bak")).is_file()
}

/// Le dossier est-il vide (en ignorant le repère si `sauf_repere`) ?
fn est_vide(dossier: &Path, sauf_repere: bool) -> Result<bool, ErreurDeplacement> {
    let entrees = fs::read_dir(dossier).map_err(io_err("lire", dossier))?;
    for entree in entrees {
        let entree = entree.map_err(io_err("lire", dossier))?;
        if !(sauf_repere && entree.file_name() == FICHIER_REPERE) {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Clé de comparaison d'un chemin qui peut ne pas exister encore (son parent existe).
fn cle(chemin: &Path) -> String {
    if chemin.exists() {
        return cle_de_comparaison(chemin);
    }
    match (chemin.parent(), chemin.file_name()) {
        (Some(parent), Some(nom)) => format!("{}\\{}", cle(parent), nom.to_string_lossy().to_lowercase()),
        _ => cle_de_comparaison(chemin),
    }
}

/// `chemin` est-il `dossier` ou à l'intérieur ?
fn dedans(chemin: &Path, dossier: &Path) -> bool {
    let (c, d) = (cle(chemin), cle(dossier));
    c == d || c.starts_with(&format!("{d}\\"))
}

/// Un témoin posé dans `dossier` se voit-il depuis `chemin` ou l'un de ses parents ? Attrape
/// deux noms d'un même dossier que les chemins ne trahissent pas (partage `\\machine\C$`,
/// lecteur réseau et son chemin UNC…). Rend `Some(vrai)` si le témoin est vu à `chemin` même,
/// `Some(faux)` s'il est vu chez un parent, `None` s'il n'est vu nulle part (ou ne peut pas être
/// posé : on s'en tient alors aux chemins).
fn temoin_vu(chemin: &Path, dossier: &Path) -> Option<bool> {
    let nom = format!(".36note-temoin-{}.tmp", uuid::Uuid::new_v4());
    let temoin = dossier.join(&nom);
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temoin)
        .ok()?;
    let vu = chemin
        .ancestors()
        .position(|a| a.join(&nom).is_file())
        .map(|rang| rang == 0);
    let _ = fs::remove_file(&temoin);
    vu
}

/// Essai d'écriture : un petit fichier créé puis effacé dans `dossier`.
fn essayer_ecriture(dossier: &Path) -> Result<(), ErreurDeplacement> {
    let essai = dossier.join(format!(".36note-essai-{}.tmp", uuid::Uuid::new_v4()));
    let resultat = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&essai)
        .and_then(|mut f| f.write_all(b"36Note"));
    let _ = fs::remove_file(&essai);
    resultat.map_err(|source| ErreurDeplacement::NonInscriptible {
        chemin: dossier.to_path_buf(),
        source,
    })
}

/// Analyse le dossier `choisi` pour y mettre les notes qui sont dans `actuel`.
///
/// - `choisi` (ou `choisi\36Note`) contient des notes → [`Choix::Utiliser`] ;
/// - `choisi` est vide (ou c'est `defaut`, qui ne porte que le repère) → les notes y sont
///   copiées ;
/// - sinon, elles sont copiées dans `choisi\36Note` (qui doit être absent ou vide).
///
/// `systeme` : dossiers interdits (Windows, programmes…), avec leur contenu.
pub fn analyser(
    actuel: &Path,
    choisi: &Path,
    defaut: Option<&Path>,
    systeme: &[PathBuf],
) -> Result<Choix, ErreurDeplacement> {
    if !fs::metadata(choisi).is_ok_and(|m| m.is_dir()) {
        return Err(ErreurDeplacement::Introuvable(choisi.to_path_buf()));
    }
    let est_defaut = defaut.is_some_and(|d| meme_dossier(choisi, d));
    let sous = choisi.join(NOM_DOSSIER_PAR_DEFAUT);
    let choix = if contient_des_notes(choisi) {
        Choix::Utiliser(choisi.to_path_buf())
    } else if contient_des_notes(&sous) {
        Choix::Utiliser(sous)
    } else if est_defaut || (choisi.parent().is_some() && est_vide(choisi, false)?) {
        Choix::Deplacer(choisi.to_path_buf())
    } else if !sous.exists() || (sous.is_dir() && est_vide(&sous, false)?) {
        Choix::Deplacer(sous)
    } else {
        return Err(ErreurDeplacement::CibleOccupee(sous));
    };
    let cible = choix.dossier();
    if meme_dossier(cible, actuel) {
        return Err(ErreurDeplacement::MemeDossier);
    }
    if dedans(cible, actuel) {
        return Err(ErreurDeplacement::DansLActuel);
    }
    if dedans(actuel, cible) {
        return Err(ErreurDeplacement::ContientLActuel);
    }
    // Revue FR-124 : même contrôle par un témoin, pour deux noms d'un même dossier (sinon les
    // notes seraient copiées dans leur propre dossier, puis emportées par son renommage).
    match temoin_vu(cible, actuel) {
        Some(true) => return Err(ErreurDeplacement::MemeDossier),
        Some(false) => return Err(ErreurDeplacement::DansLActuel),
        None => {}
    }
    if cible.is_dir() && temoin_vu(actuel, cible).is_some() {
        return Err(ErreurDeplacement::ContientLActuel);
    }
    if let Some(interdit) = systeme.iter().find(|s| dedans(cible, s)) {
        return Err(ErreurDeplacement::DossierSysteme(interdit.clone()));
    }
    match &choix {
        Choix::Utiliser(dossier) => essayer_ecriture(dossier)?,
        // La copie se fait à côté de la cible : c'est là qu'il faut pouvoir écrire.
        Choix::Deplacer(dossier) => essayer_ecriture(dossier.parent().unwrap_or(dossier))?,
    }
    Ok(choix)
}

/// Le chemin passe-t-il par un dossier synchronisé dans le nuage ? Rend le nom du service.
pub fn dans_le_nuage(chemin: &Path) -> Option<&'static str> {
    chemin.components().find_map(|c| {
        let nom = c.as_os_str().to_string_lossy().to_lowercase();
        if nom.starts_with("onedrive") {
            Some("OneDrive")
        } else if nom == "dropbox" || nom.starts_with("dropbox (") {
            Some("Dropbox")
        } else if ["google drive", "googledrive", "mon drive", "my drive"].contains(&nom.as_str()) {
            Some("Google Drive")
        } else if nom == "iclouddrive" || nom == "icloud drive" {
            Some("iCloud Drive")
        } else {
            None
        }
    })
}

/// Où en est la copie (pour la barre de progression).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Avancement {
    /// Vrai pendant la vérification (relecture), faux pendant la copie.
    pub verification: bool,
    pub octets: u64,
    pub total_octets: u64,
    pub fichiers: usize,
    pub total_fichiers: usize,
}

/// Un fichier de l'inventaire : chemin relatif, taille, empreinte (remplie à la copie).
struct Fichier {
    relatif: PathBuf,
    taille: u64,
    empreinte: [u8; 32],
}

/// Fichiers et sous-dossiers de `source`, sans [`NON_COPIES`] (à la racine) ; refuse les liens.
fn inventorier(source: &Path) -> Result<(Vec<PathBuf>, Vec<Fichier>), ErreurDeplacement> {
    let (mut dossiers, mut fichiers) = (Vec::new(), Vec::new());
    let mut a_voir = vec![PathBuf::new()];
    while let Some(relatif) = a_voir.pop() {
        let dossier = source.join(&relatif);
        let mut entrees: Vec<_> = fs::read_dir(&dossier)
            .map_err(io_err("lire", &dossier))?
            .collect::<Result<_, _>>()
            .map_err(io_err("lire", &dossier))?;
        entrees.sort_by_key(fs::DirEntry::file_name);
        for entree in entrees {
            let nom = entree.file_name();
            if relatif.as_os_str().is_empty() && NON_COPIES.iter().any(|n| nom == *n) {
                continue;
            }
            let chemin = entree.path();
            let meta = fs::symlink_metadata(&chemin).map_err(io_err("lire", &chemin))?;
            let rel = relatif.join(&nom);
            if meta.file_type().is_symlink() {
                return Err(ErreurDeplacement::Lien(chemin));
            } else if meta.is_dir() {
                dossiers.push(rel.clone());
                a_voir.push(rel);
            } else {
                fichiers.push(Fichier {
                    relatif: rel,
                    taille: meta.len(),
                    empreinte: [0; 32],
                });
            }
        }
    }
    dossiers.sort();
    Ok((dossiers, fichiers))
}

/// Lit `chemin` par morceaux ; `ecrire` reçoit chaque morceau (copie) ; `suivi` est appelé
/// après chaque morceau avec le nombre d'octets lus et peut tout arrêter. Rend l'empreinte.
fn parcourir(
    chemin: &Path,
    tampon: &mut [u8],
    mut ecrire: impl FnMut(&[u8]) -> Result<(), ErreurDeplacement>,
    suivi: &mut dyn FnMut(u64) -> bool,
) -> Result<[u8; 32], ErreurDeplacement> {
    let mut fichier = File::open(chemin).map_err(io_err("lire", chemin))?;
    let mut empreinte = Sha256::new();
    loop {
        let lus = fichier.read(tampon).map_err(io_err("lire", chemin))?;
        if lus == 0 {
            break;
        }
        empreinte.update(&tampon[..lus]);
        ecrire(&tampon[..lus])?;
        if !suivi(lus as u64) {
            return Err(ErreurDeplacement::Annule);
        }
    }
    Ok(empreinte.finalize().into())
}

/// Résultat d'une copie réussie.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CopieFaite {
    pub fichiers: usize,
    pub octets: u64,
}

/// Copie tout `source` (sauf [`NON_COPIES`]) vers `cible`, absente ou vide : dans un dossier
/// temporaire voisin, puis vérification (l'original et la copie relus, empreintes comparées),
/// puis renommage du temporaire en `cible`. `source` n'est que lu. En cas d'échec ou
/// d'annulation (`suivi` rend faux), le temporaire est effacé et `cible` reste comme avant.
pub fn copier_verifie(
    source: &Path,
    cible: &Path,
    suivi: &mut dyn FnMut(&Avancement) -> bool,
) -> Result<CopieFaite, ErreurDeplacement> {
    match fs::symlink_metadata(cible) {
        Ok(m) if m.is_dir() && est_vide(cible, false)? => {}
        Ok(_) => return Err(ErreurDeplacement::CibleOccupee(cible.to_path_buf())),
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(io_err("lire", cible)(e)),
    }
    let (dossiers, mut fichiers) = inventorier(source)?;
    let temporaire = avec_suffixe(cible, &format!(".copie-{}", uuid::Uuid::new_v4()));
    fs::create_dir(&temporaire).map_err(io_err("créer", &temporaire))?;
    let resultat = copier_dans(source, &temporaire, &dossiers, &mut fichiers, suivi)
        .and_then(|faite| verifier(source, &temporaire, &fichiers, suivi).map(|()| faite))
        .and_then(|faite| remplacer(&temporaire, cible).map(|()| faite));
    if resultat.is_err() {
        let _ = fs::remove_dir_all(&temporaire);
    }
    resultat
}

fn copier_dans(
    source: &Path,
    temporaire: &Path,
    dossiers: &[PathBuf],
    fichiers: &mut [Fichier],
    suivi: &mut dyn FnMut(&Avancement) -> bool,
) -> Result<CopieFaite, ErreurDeplacement> {
    for d in dossiers {
        let chemin = temporaire.join(d);
        fs::create_dir_all(&chemin).map_err(io_err("créer", &chemin))?;
    }
    let mut avancement = Avancement {
        verification: false,
        total_octets: fichiers.iter().map(|f| f.taille).sum(),
        total_fichiers: fichiers.len(),
        ..Avancement::default()
    };
    if !suivi(&avancement) {
        return Err(ErreurDeplacement::Annule);
    }
    let mut tampon = vec![0; MORCEAU];
    for fichier in fichiers.iter_mut() {
        let origine = source.join(&fichier.relatif);
        let copie = temporaire.join(&fichier.relatif);
        let mut sortie = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&copie)
            .map_err(io_err("créer", &copie))?;
        fichier.empreinte = parcourir(
            &origine,
            &mut tampon,
            |morceau| sortie.write_all(morceau).map_err(io_err("écrire", &copie)),
            &mut |lus| {
                avancement.octets += lus;
                suivi(&avancement)
            },
        )?;
        sortie.sync_all().map_err(io_err("écrire", &copie))?;
        avancement.fichiers += 1;
        if !suivi(&avancement) {
            return Err(ErreurDeplacement::Annule);
        }
    }
    Ok(CopieFaite {
        fichiers: fichiers.len(),
        octets: avancement.total_octets,
    })
}

/// Relit l'original et la copie de chaque fichier : les deux empreintes doivent être celles
/// notées à la copie ; la copie ne doit contenir aucun fichier de plus.
fn verifier(
    source: &Path,
    temporaire: &Path,
    fichiers: &[Fichier],
    suivi: &mut dyn FnMut(&Avancement) -> bool,
) -> Result<(), ErreurDeplacement> {
    let mut avancement = Avancement {
        verification: true,
        total_octets: fichiers.iter().map(|f| f.taille).sum::<u64>() * 2,
        total_fichiers: fichiers.len(),
        ..Avancement::default()
    };
    let mut tampon = vec![0; MORCEAU];
    for fichier in fichiers {
        for racine in [temporaire, source] {
            let chemin = racine.join(&fichier.relatif);
            let empreinte = parcourir(&chemin, &mut tampon, |_| Ok(()), &mut |lus| {
                avancement.octets += lus;
                suivi(&avancement)
            })?;
            if empreinte != fichier.empreinte {
                return Err(ErreurDeplacement::CopieDifferente(fichier.relatif.clone()));
            }
        }
        avancement.fichiers += 1;
        if !suivi(&avancement) {
            return Err(ErreurDeplacement::Annule);
        }
    }
    let (_, copies) = inventorier(temporaire)?;
    if copies.len() != fichiers.len() {
        return Err(ErreurDeplacement::CopieDifferente(PathBuf::from(".")));
    }
    Ok(())
}

/// Le temporaire prend la place de `cible` (un dossier vide est remplacé).
fn remplacer(temporaire: &Path, cible: &Path) -> Result<(), ErreurDeplacement> {
    let vide_retire = cible.is_dir() && fs::remove_dir(cible).is_ok();
    avec_reprises(|| fs::rename(temporaire, cible)).map_err(|e| {
        if vide_retire {
            let _ = fs::create_dir(cible);
        }
        io_err("renommer la copie en", cible)(e)
    })
}

/// Genre de changement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Genre {
    /// Des notes existent déjà dans le nouveau dossier : seul le repère change.
    Utiliser,
    /// Les notes sont copiées, l'ancien dossier sera renommé.
    Deplacer,
}

/// Changement de dossier décidé : `ancien` → `nouveau`, le repère vivant dans `defaut`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bascule {
    defaut: PathBuf,
    ancien: PathBuf,
    nouveau: PathBuf,
    genre: Genre,
}

/// Bilan d'un changement, montré après le redémarrage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rapport {
    /// Le dossier des notes a-t-il changé ?
    pub effectif: bool,
    pub nouveau: PathBuf,
    /// Nom sous lequel l'ancien dossier est gardé (`None` : pas de copie, ou pas renommé).
    pub ancien_garde: Option<PathBuf>,
    /// Ce qui ne s'est pas passé comme prévu, en clair.
    pub remarque: Option<String>,
}

impl Bascule {
    /// Changement de `ancien` vers le dossier de `choix` ; le repère vit dans `defaut`.
    pub fn nouvelle(defaut: &Path, ancien: &Path, choix: &Choix) -> Self {
        Self {
            defaut: defaut.to_path_buf(),
            ancien: ancien.to_path_buf(),
            nouveau: choix.dossier().to_path_buf(),
            genre: match choix {
                Choix::Utiliser(_) => Genre::Utiliser,
                Choix::Deplacer(_) => Genre::Deplacer,
            },
        }
    }

    pub fn ancien(&self) -> &Path {
        &self.ancien
    }

    pub fn nouveau(&self) -> &Path {
        &self.nouveau
    }

    pub fn genre(&self) -> Genre {
        self.genre
    }

    fn vers_defaut(&self) -> bool {
        meme_dossier(&self.nouveau, &self.defaut)
    }

    fn depuis_defaut(&self) -> bool {
        meme_dossier(&self.ancien, &self.defaut)
    }

    /// Où copier les notes (`None` : rien à copier) : la cible, ou `36Note.retour` pour revenir
    /// au dossier par défaut.
    pub fn copie_vers(&self) -> Result<Option<PathBuf>, ErreurDeplacement> {
        if self.genre == Genre::Utiliser {
            return Ok(None);
        }
        if !self.vers_defaut() {
            return Ok(Some(self.nouveau.clone()));
        }
        let retour = avec_suffixe(&self.defaut, SUFFIXE_RETOUR);
        if retour.exists() {
            return Err(ErreurDeplacement::ResteInterrompu(retour));
        }
        Ok(Some(retour))
    }

    /// Première étape, sous l'exclusivité de l'ancien dossier, copie faite : le repère. Rien
    /// n'est écrit dans l'ancien dossier (sauf pour « Utiliser » depuis le dossier par défaut,
    /// qui porte le repère).
    fn avant_fermeture(&self, date: SystemTime) -> Result<(), ErreurDeplacement> {
        match self.genre {
            Genre::Utiliser if self.vers_defaut() => retirer_repere(&self.defaut)?,
            Genre::Utiliser => ecrire_repere(&self.defaut, &self.nouveau)?,
            Genre::Deplacer if self.vers_defaut() => self.revenir_au_defaut(date)?,
            Genre::Deplacer if self.depuis_defaut() => {
                ecrire_repere(
                    &avec_suffixe(&self.defaut, SUFFIXE_REPERE_EN_COURS),
                    &self.nouveau,
                )?;
            }
            Genre::Deplacer => ecrire_repere(&self.defaut, &self.nouveau)?,
        }
        Ok(())
    }

    /// `36Note.retour` (copie vérifiée) prend la place de `36Note` (qui ne portait que le
    /// repère : il est mis de côté, puis effacé s'il ne contenait rien d'autre).
    fn revenir_au_defaut(&self, date: SystemTime) -> Result<(), ErreurDeplacement> {
        let retour = avec_suffixe(&self.defaut, SUFFIXE_RETOUR);
        let de_cote = nom_ancien(&self.defaut, date);
        let mis_de_cote = self.defaut.exists();
        if mis_de_cote {
            renommer(&self.defaut, &de_cote)?;
        }
        if let Err(e) = renommer(&retour, &self.defaut) {
            if mis_de_cote {
                let _ = renommer(&de_cote, &self.defaut);
            }
            return Err(e);
        }
        if mis_de_cote {
            let _ = retirer_repere(&de_cote);
            let _ = fs::remove_dir(&de_cote);
        }
        Ok(())
    }

    /// Seconde étape, une fois l'ancien dossier relâché par tous (application fermée) : l'ancien
    /// dossier est renommé `<nom>.ancien-<date>` (jamais effacé).
    fn apres_fermeture(&self, date: SystemTime) -> Rapport {
        let mut rapport = Rapport {
            effectif: true,
            nouveau: self.nouveau.clone(),
            ancien_garde: None,
            remarque: None,
        };
        if self.genre == Genre::Utiliser {
            return rapport;
        }
        let garde = nom_ancien(&self.ancien, date);
        if self.depuis_defaut() {
            let en_cours = avec_suffixe(&self.defaut, SUFFIXE_REPERE_EN_COURS);
            if let Err(e) = renommer(&self.defaut, &garde) {
                // Rien n'a changé : le repère préparé est retiré, la copie reste inutilisée.
                let _ = retirer_repere(&en_cours);
                let _ = fs::remove_dir(&en_cours);
                rapport.effectif = false;
                rapport.remarque = Some(format!(
                    "le dossier des notes n'a pas changé ({e}). La copie faite dans « {} » n'est \
                     pas utilisée : supprimez-la vous-même avant de réessayer.",
                    self.nouveau.display()
                ));
                return rapport;
            }
            // Un processus qui démarrait a pu achever le changement à notre place.
            if renommer(&en_cours, &self.defaut).is_err() && !self.defaut.join(FICHIER_REPERE).is_file() {
                let _ = renommer(&garde, &self.defaut);
                rapport.effectif = false;
                rapport.remarque = Some(format!(
                    "le dossier des notes n'a pas changé. La copie faite dans « {} » n'est pas \
                     utilisée : supprimez-la vous-même avant de réessayer.",
                    self.nouveau.display()
                ));
                return rapport;
            }
            rapport.ancien_garde = Some(garde);
            return rapport;
        }
        match renommer(&self.ancien, &garde) {
            Ok(()) => rapport.ancien_garde = Some(garde),
            Err(e) => {
                rapport.remarque = Some(format!(
                    "l'ancien dossier « {} » n'a pas pu être renommé ({e}) : il est resté tel quel, \
                     vous pouvez le supprimer vous-même quand vous aurez vérifié vos notes.",
                    self.ancien.display()
                ));
            }
        }
        rapport
    }
}

/// Renommage avec les reprises du magasin (antivirus, indexation).
fn renommer(de: &Path, vers: &Path) -> Result<(), ErreurDeplacement> {
    avec_reprises(|| fs::rename(de, vers)).map_err(io_err("renommer", de))
}

/// `<dossier>.ancien-AAAA-MM-JJ` (date UTC), suivi de `-2`, `-3`… s'il existe déjà.
pub fn nom_ancien(dossier: &Path, date: SystemTime) -> PathBuf {
    let jours = date
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs() / 86_400).unwrap_or(0));
    let (annee, mois, jour) = date_civile(jours);
    let base = format!(".ancien-{annee:04}-{mois:02}-{jour:02}");
    let mut chemin = avec_suffixe(dossier, &base);
    let mut rang = 2;
    while chemin.exists() {
        chemin = avec_suffixe(dossier, &format!("{base}-{rang}"));
        rang += 1;
    }
    chemin
}

/// Changement prêt : copie vérifiée, repère posé ; l'exclusivité et le verrou de l'ancien
/// dossier sont gardés jusqu'à [`Pret::fermer`].
#[derive(Debug)]
pub struct Pret {
    bascule: Bascule,
    garde: Garde,
    exclusivite: Exclusivite,
}

impl Pret {
    pub fn bascule(&self) -> &Bascule {
        &self.bascule
    }

    /// À appeler une fois le magasin de l'ancien dossier fermé (tous ses fichiers relâchés) :
    /// relâche le verrou et l'exclusivité, puis renomme l'ancien dossier.
    pub fn fermer(self, date: SystemTime) -> Rapport {
        let Self {
            bascule,
            garde,
            exclusivite,
        } = self;
        drop(garde);
        drop(exclusivite);
        bascule.apres_fermeture(date)
    }
}

/// Exclusivité de l'ancien dossier : [`ErreurDeplacement::Occupe`] si un autre processus y est
/// présent (la présence de l'appelant doit avoir été relâchée).
pub fn prendre_exclusivite(magasin: &Magasin) -> Result<Exclusivite, ErreurDeplacement> {
    exclusivite(magasin.emplacement())?.ok_or(ErreurDeplacement::Occupe)
}

/// Prépare le changement sur le magasin de l'ancien dossier : exclusivité, verrou, copie
/// vérifiée s'il y a lieu, repère. Un échec laisse tout comme avant (la copie faite est
/// effacée, l'ancien dossier n'a été que lu).
pub fn preparer(
    magasin: &Magasin,
    bascule: Bascule,
    suivi: &mut dyn FnMut(&Avancement) -> bool,
) -> Result<Pret, ErreurDeplacement> {
    let copie_vers = bascule.copie_vers()?;
    let exclusivite = prendre_exclusivite(magasin)?;
    let garde = magasin.verrouiller()?;
    if let Some(cible) = &copie_vers {
        copier_verifie(magasin.emplacement().racine(), cible, suivi)?;
    }
    if let Err(e) = bascule.avant_fermeture(SystemTime::now()) {
        if let Some(cible) = &copie_vers {
            // Copie toute neuve, faite par nous, jamais utilisée : l'original est intact.
            let _ = fs::remove_dir_all(cible);
        }
        return Err(e);
    }
    Ok(Pret {
        bascule,
        garde,
        exclusivite,
    })
}
