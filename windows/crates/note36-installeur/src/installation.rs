//! Installation, mise à jour et désinstallation (FR-130), sur le modèle de `installer.ps1` et
//! `desinstaller.ps1` (FR-092, FR-093, FR-119), dont elles reprennent les garde-fous :
//!
//! - refus d'un dossier des programmes qui contient un dossier des notes ou s'y trouve (les
//!   dossiers voisins `.nouveau` et `.ancien` compris) ;
//! - refus tant qu'un programme du dossier tourne (`verrous`) ;
//! - mise à jour **atomique** : `36Note.nouveau` préparé en entier (copie de l'installation,
//!   fichiers de l'utilisateur compris, puis les nouveaux fichiers), puis échange par deux
//!   renommages ; retour arrière si le second échoue ; un `36Note.ancien` sans `36Note`
//!   (coupure entre les deux) est remis en place au lancement suivant ;
//! - désinstallation du seul dossier qui porte le témoin `.36note-installation`, des seuls
//!   fichiers de la liste et des seuls raccourcis qui visent ce dossier ; **jamais les notes**.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::charge::{Charge, Source};
use crate::chemins;
use crate::cibles::Cibles;
use crate::raccourci::{self, Raccourci};
use crate::registre::{Entree, Registre};
use crate::verrous;

/// L'application.
pub const EXE_APPLICATION: &str = "36note.exe";
/// Le connecteur IA.
pub const EXE_CONNECTEUR: &str = "36note-mcp.exe";
/// L'installeur copié dans le dossier installé.
pub const EXE_DESINSTALLEUR: &str = "desinstaller.exe";
/// Le mode d'emploi.
pub const LISEZ_MOI: &str = "LISEZ-MOI.txt";
/// Témoin d'une installation (le même que `installer.ps1`, qui reste reconnu).
pub const TEMOIN: &str = ".36note-installation";
/// Scripts d'une installation faite par `installer.ps1`, retirés à la mise à jour.
pub const ANCIENS_OUTILS: [&str; 2] = ["desinstaller.ps1", "commun.ps1"];
/// Nom du désinstalleur déplacé dans le dossier temporaire (ou à côté du dossier installé) quand il
/// ne peut pas s'effacer.
pub const PREFIXE_DESINSTALLEUR_TEMPORAIRE: &str = "36Note-desinstalleur-";

/// Les deux raccourcis : nom, arguments, index de l'icône dans `36note.exe`, description.
pub const RACCOURCIS: [(&str, &str, i32, &str); 2] = [
    ("36Note.lnk", "", 0, "36Note : notes chiffrées"),
    ("36Note Rapide.lnk", "--rapide", 1, "36Note : notes rapides"),
];

/// Contenu du témoin.
const TEXTE_TEMOIN: &str = "Installé par 36Note-Setup.exe (36Note).\r\n";

/// Échec d'une installation ou d'une désinstallation.
#[derive(Debug, thiserror::Error)]
pub enum ErreurInstallation {
    #[error("le dossier « {dossier} » touche au dossier des notes « {notes} » : refusé")]
    ToucheAuxNotes { dossier: PathBuf, notes: PathBuf },
    #[error(
        "36Note est ouvert (ou un client IA utilise 36note-mcp) : fermez-le, puis relancez ({0} en cours d'exécution)"
    )]
    Ouvert(String),
    #[error("« {0} » n'est pas une installation de 36Note : rien n'est retiré")]
    PasUneInstallation(PathBuf),
    #[error("mise à jour annulée, l'installation précédente est intacte ({0})")]
    Annulee(String),
    #[error("{action} « {chemin} » : {source}")]
    Io {
        action: &'static str,
        chemin: PathBuf,
        source: io::Error,
    },
    #[error("entrée de « Applications installées » : {0}")]
    Registre(String),
    #[error(
        "cet installeur ne contient pas les programmes de 36Note (construction de développement) : utilisez 36Note-Setup.exe de la page de version"
    )]
    ChargeAbsente,
}

fn io(action: &'static str, chemin: &Path) -> impl FnOnce(io::Error) -> ErreurInstallation {
    let chemin = chemin.to_path_buf();
    move |source| ErreurInstallation::Io {
        action,
        chemin,
        source,
    }
}

/// Choix de l'utilisateur.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Options {
    /// Raccourcis sur le bureau aussi.
    pub bureau: bool,
    /// Essais : échec simulé juste avant l'échange des dossiers.
    pub echec_avant_echange: bool,
}

/// Ce qui a été fait.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BilanInstallation {
    pub dossier: PathBuf,
    pub mise_a_jour: bool,
    /// Une mise à jour interrompue a été annulée au début.
    pub reparee: bool,
    pub bureau: bool,
    /// Raccourcis non créés : la raison. 36Note est installé quand même.
    pub raccourcis_refuses: Option<String>,
    pub notes: PathBuf,
}

impl BilanInstallation {
    /// Messages pour l'utilisateur.
    pub fn lignes(&self) -> Vec<String> {
        let mut lignes = Vec::new();
        if self.reparee {
            lignes.push(format!(
                "Une mise à jour interrompue a été annulée : « {} » remis en place.",
                self.dossier.display()
            ));
        }
        lignes.push(if self.mise_a_jour {
            format!("36Note mis à jour dans « {} ».", self.dossier.display())
        } else {
            format!("36Note installé dans « {} ».", self.dossier.display())
        });
        if self.raccourcis_refuses.is_none() {
            lignes.push(if self.bureau {
                "Raccourcis « 36Note » et « 36Note Rapide » créés dans le menu Démarrer et sur le bureau."
                    .to_owned()
            } else {
                "Raccourcis « 36Note » et « 36Note Rapide » créés dans le menu Démarrer.".to_owned()
            });
        }
        lignes.push(format!(
            "Vos notes n'ont pas été touchées ({}).",
            self.notes.display()
        ));
        lignes
    }

    /// Ce qui n'a pas pu être fait, et comment s'en passer.
    pub fn manque(&self) -> Option<String> {
        let raison = self.raccourcis_refuses.as_ref()?;
        Some(format!(
            "Raccourcis non créés ({raison}). Lancez 36Note depuis « {} », ou relancez l'installation.",
            self.dossier.join(EXE_APPLICATION).display()
        ))
    }
}

/// Ce qui a été retiré.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BilanDesinstallation {
    pub dossier: PathBuf,
    /// Des fichiers étrangers à l'installation restent dans le dossier.
    pub restes: bool,
    /// Le désinstalleur, qui tournait, a été déplacé ici (dossier temporaire).
    pub copie_temporaire: Option<PathBuf>,
    pub notes: PathBuf,
}

impl BilanDesinstallation {
    /// Messages pour l'utilisateur.
    pub fn lignes(&self) -> Vec<String> {
        let mut lignes = vec!["36Note est désinstallé.".to_owned()];
        if self.restes {
            lignes.push(format!(
                "Des fichiers qui ne viennent pas de l'installation restent dans « {} ».",
                self.dossier.display()
            ));
        }
        lignes.push(format!(
            "Vos notes sont conservées dans le dossier des notes : {}",
            self.notes.display()
        ));
        lignes.push("Pour les effacer aussi, supprimez ce dossier vous-même.".to_owned());
        lignes
    }
}

/// `dossier` suivi de `suffixe` (`36Note` → `36Note.nouveau`).
fn voisin(dossier: &Path, suffixe: &str) -> PathBuf {
    note36_core::magasin::avec_suffixe(dossier, suffixe)
}

/// Refuse `dossier` s'il contient un dossier des notes ou s'y trouve.
fn verifier_hors_des_notes(cibles: &Cibles, dossier: &Path) -> Result<(), ErreurInstallation> {
    for notes in &cibles.notes.proteges {
        if chemins::se_touchent(dossier, notes) {
            return Err(ErreurInstallation::ToucheAuxNotes {
                dossier: dossier.to_path_buf(),
                notes: notes.clone(),
            });
        }
    }
    Ok(())
}

fn verifier_ferme(dossier: &Path, sauf: Option<&Path>) -> Result<(), ErreurInstallation> {
    let ouverts = verrous::en_service(dossier, sauf);
    if ouverts.is_empty() {
        Ok(())
    } else {
        Err(ErreurInstallation::Ouvert(ouverts.join(", ")))
    }
}

/// Attend que `chemin`, qui vient d'être copié, soit vraiment sur le disque : l'ancienne version est
/// effacée juste après l'échange, une coupure de courant ne doit pas laisser des fichiers vides à
/// sa place. Fichier en lecture seule : il ne s'ouvre pas, la copie reste celle de Windows.
fn pousser(chemin: &Path) -> io::Result<()> {
    match fs::OpenOptions::new().write(true).open(chemin) {
        Ok(fichier) => fichier.sync_all(),
        Err(_) => Ok(()),
    }
}

/// Copie récursive de `de` dans `vers` (créé).
fn copier_dossier(de: &Path, vers: &Path) -> io::Result<()> {
    fs::create_dir_all(vers)?;
    for entree in fs::read_dir(de)? {
        let entree = entree?;
        let cible = vers.join(entree.file_name());
        if entree.file_type()?.is_dir() {
            copier_dossier(&entree.path(), &cible)?;
        } else {
            fs::copy(entree.path(), &cible)?;
            pousser(&cible)?;
        }
    }
    Ok(())
}

fn retirer_dossier(dossier: &Path) -> Result<(), ErreurInstallation> {
    if dossier.exists() {
        fs::remove_dir_all(dossier).map_err(io("supprimer le dossier", dossier))?;
    }
    Ok(())
}

/// Pose les fichiers de `charge` dans `dossier`.
fn poser(charge: &Charge, dossier: &Path) -> Result<(), ErreurInstallation> {
    for fichier in &charge.fichiers {
        let cible = dossier.join(fichier.nom);
        match &fichier.source {
            Source::Octets(octets) => {
                fs::write(&cible, octets).map_err(io("écrire", &cible))?;
            }
            Source::Fichier(source) => {
                fs::copy(source, &cible).map_err(io("copier", source))?;
            }
        }
        pousser(&cible).map_err(io("écrire", &cible))?;
    }
    Ok(())
}

/// Taille des fichiers de la liste présents dans `dossier`.
fn taille_installee(dossier: &Path) -> u64 {
    [EXE_APPLICATION, EXE_CONNECTEUR, LISEZ_MOI, EXE_DESINSTALLEUR]
        .iter()
        .filter_map(|nom| fs::metadata(dossier.join(nom)).ok())
        .map(|m| m.len())
        .sum()
}

/// Crée les deux raccourcis dans chacun de `dossiers`, vers `programmes\36note.exe`.
fn creer_raccourcis(programmes: &Path, dossiers: &[&Path]) -> Result<(), ErreurInstallation> {
    let exe = programmes.join(EXE_APPLICATION);
    for dossier in dossiers {
        for (nom, arguments, index, description) in RACCOURCIS {
            let chemin = dossier.join(nom);
            let r = Raccourci {
                cible: exe.clone(),
                arguments: arguments.to_owned(),
                dossier_travail: programmes.to_path_buf(),
                icone: exe.clone(),
                index_icone: index,
                description: description.to_owned(),
            };
            raccourci::ecrire(&chemin, &r).map_err(io("créer le raccourci", &chemin))?;
        }
    }
    Ok(())
}

/// Retire les deux raccourcis de chacun de `dossiers`, seulement s'ils visent `programmes` (un
/// raccourci du même nom vers une autre copie de 36Note est laissé).
fn retirer_raccourcis(programmes: &Path, dossiers: &[&Path]) -> Result<(), ErreurInstallation> {
    for dossier in dossiers {
        for (nom, ..) in RACCOURCIS {
            let chemin = dossier.join(nom);
            if raccourci::cible_du_fichier(&chemin).is_some_and(|c| chemins::dedans(&c, programmes)) {
                fs::remove_file(&chemin).map_err(io("supprimer le raccourci", &chemin))?;
            }
        }
    }
    Ok(())
}

/// Installe ou met à jour 36Note dans `cibles.programmes`.
pub fn installer(
    cibles: &Cibles,
    registre: &dyn Registre,
    charge: &Charge,
    options: Options,
) -> Result<BilanInstallation, ErreurInstallation> {
    let dest = &cibles.programmes;
    let nouveau = voisin(dest, ".nouveau");
    let ancien = voisin(dest, ".ancien");
    // Les dossiers voisins sont renommés ou supprimés plus bas : jamais s'ils touchent au
    // dossier des notes (FR-119), vérifié avant le premier renommage.
    for dossier in [dest, &nouveau, &ancien] {
        verifier_hors_des_notes(cibles, dossier)?;
    }
    verifier_ferme(dest, None)?;

    // Mise à jour précédente interrompue entre les deux renommages : l'ancien dossier revient.
    let mut reparee = false;
    if ancien.is_dir() && !dest.exists() {
        fs::rename(&ancien, dest).map_err(io("remettre en place", &ancien))?;
        reparee = true;
    }
    retirer_dossier(&nouveau)?;
    retirer_dossier(&ancien)?;

    let mise_a_jour = dest.join(TEMOIN).is_file();
    // 1. Préparation complète à côté.
    let preparer = || -> Result<(), ErreurInstallation> {
        if dest.exists() {
            copier_dossier(dest, &nouveau).map_err(io("copier l'installation actuelle", dest))?;
        } else {
            fs::create_dir_all(&nouveau).map_err(io("créer le dossier", &nouveau))?;
        }
        for outil in ANCIENS_OUTILS {
            let chemin = nouveau.join(outil);
            if chemin.exists() {
                fs::remove_file(&chemin).map_err(io("supprimer", &chemin))?;
            }
        }
        poser(charge, &nouveau)?;
        let temoin = nouveau.join(TEMOIN);
        fs::write(&temoin, TEXTE_TEMOIN)
            .and_then(|()| pousser(&temoin))
            .map_err(io("écrire", &temoin))
    };
    if let Err(erreur) = preparer() {
        let _ = fs::remove_dir_all(&nouveau);
        return Err(erreur);
    }

    // 2. Échange par renommage ; retour arrière si le second renommage échoue.
    let echanger = || -> Result<(), String> {
        if options.echec_avant_echange {
            return Err("échec simulé avant l'échange (essai)".to_owned());
        }
        if dest.exists() {
            fs::rename(dest, &ancien).map_err(|e| e.to_string())?;
        }
        fs::rename(&nouveau, dest).map_err(|e| e.to_string())
    };
    if let Err(raison) = echanger() {
        if ancien.exists() && !dest.exists() {
            let _ = fs::rename(&ancien, dest);
        }
        let _ = fs::remove_dir_all(&nouveau);
        return Err(ErreurInstallation::Annulee(raison));
    }

    // 3. L'ancienne version n'est plus utile (contrôle redit juste avant la suppression).
    if ancien.exists() {
        verifier_hors_des_notes(cibles, &ancien)?;
        let _ = fs::remove_dir_all(&ancien);
    }

    // L'entrée d'abord : dès que les programmes sont en place, 36Note doit pouvoir se désinstaller.
    let entree = Entree::pour(dest, note36_core::VERSION, taille_installee(dest));
    registre.ecrire(&entree).map_err(ErreurInstallation::Registre)?;

    // Un raccourci refusé (dossier redirigé, stratégie du poste) n'empêche pas 36Note de servir : le
    // bilan le dit.
    let mut dossiers: Vec<&Path> = vec![&cibles.menu_demarrer];
    if options.bureau {
        dossiers.push(&cibles.bureau);
    }
    let mut raccourcis_refuses = None;
    for dossier in dossiers {
        if let Err(erreur) = creer_raccourcis(dest, &[dossier]) {
            raccourcis_refuses = Some(erreur.to_string());
        }
    }

    Ok(BilanInstallation {
        dossier: dest.clone(),
        mise_a_jour,
        reparee,
        bureau: options.bureau,
        raccourcis_refuses,
        notes: cibles.notes.actuel.clone(),
    })
}

/// Désinstalle le 36Note de `dossier` ; `exe_courant` est le désinstalleur qui tourne (il ne
/// peut pas s'effacer : il est déplacé dans le dossier temporaire s'il est dans `dossier`).
pub fn desinstaller(
    cibles: &Cibles,
    registre: &dyn Registre,
    dossier: &Path,
    exe_courant: Option<&Path>,
) -> Result<BilanDesinstallation, ErreurInstallation> {
    if !dossier.join(TEMOIN).is_file() {
        return Err(ErreurInstallation::PasUneInstallation(dossier.to_path_buf()));
    }
    verifier_hors_des_notes(cibles, dossier)?;
    verifier_ferme(dossier, exe_courant)?;

    retirer_raccourcis(dossier, &[&cibles.menu_demarrer, &cibles.bureau])?;
    // L'entrée n'est retirée que si elle désigne ce dossier (ou aucun).
    match registre.emplacement() {
        Ok(Some(lieu)) if lieu.as_os_str().is_empty() || chemins::cle(&lieu) == chemins::cle(dossier) => {
            registre.supprimer().map_err(ErreurInstallation::Registre)?;
        }
        Ok(_) => {}
        Err(e) => return Err(ErreurInstallation::Registre(e)),
    }

    let courant = exe_courant.filter(|e| chemins::dedans(e, dossier));
    let mut noms: Vec<&str> = vec![EXE_APPLICATION, EXE_CONNECTEUR, LISEZ_MOI, EXE_DESINSTALLEUR];
    noms.extend(ANCIENS_OUTILS);
    noms.push(TEMOIN);
    let mut copie_temporaire = None;
    for nom in noms {
        let chemin = dossier.join(nom);
        if !chemin.exists() {
            continue;
        }
        if courant.is_some_and(|c| chemins::cle(c) == chemins::cle(&chemin)) {
            copie_temporaire = retirer_soi_meme(&chemin, &cibles.temporaire)?;
            continue;
        }
        fs::remove_file(&chemin).map_err(io("supprimer", &chemin))?;
    }
    // Un processus ne peut pas laisser supprimer son dossier courant.
    if std::env::current_dir().is_ok_and(|d| chemins::dedans(&d, dossier)) {
        let _ = std::env::set_current_dir(&cibles.temporaire);
    }
    let vide = fs::read_dir(dossier)
        .map(|mut l| l.next().is_none())
        .unwrap_or(false);
    if vide {
        fs::remove_dir(dossier).map_err(io("supprimer le dossier", dossier))?;
    }
    Ok(BilanDesinstallation {
        dossier: dossier.to_path_buf(),
        restes: !vide,
        copie_temporaire,
        notes: cibles.notes.actuel.clone(),
    })
}

/// Efface le désinstalleur qui tourne ; Windows le refuse en général : il est alors déplacé
/// dans le dossier temporaire (un exécutable en cours se renomme), d'où le prochain lancement
/// de l'installeur l'efface ([`purger_temporaires`]). Dossier temporaire sur un autre disque, où un
/// programme en cours ne peut pas aller : à côté du dossier installé.
fn retirer_soi_meme(chemin: &Path, temporaire: &Path) -> Result<Option<PathBuf>, ErreurInstallation> {
    if fs::remove_file(chemin).is_ok() {
        return Ok(None);
    }
    let horodatage = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    let nom = format!(
        "{PREFIXE_DESINSTALLEUR_TEMPORAIRE}{}-{horodatage}.exe",
        std::process::id()
    );
    let cible = temporaire.join(&nom);
    let deplace = fs::create_dir_all(temporaire).and_then(|()| fs::rename(chemin, &cible));
    let Err(erreur) = deplace else {
        return Ok(Some(cible));
    };
    let voisinage = chemin.parent().and_then(Path::parent);
    match voisinage.map(|v| v.join(&nom)) {
        Some(cible) if fs::rename(chemin, &cible).is_ok() => Ok(Some(cible)),
        _ => Err(io("déplacer le désinstalleur", chemin)(erreur)),
    }
}

/// Efface les désinstalleurs laissés dans le dossier temporaire par une désinstallation
/// précédente (ceux qui tournent encore restent).
pub fn purger_temporaires(temporaire: &Path) {
    let Ok(liste) = fs::read_dir(temporaire) else {
        return;
    };
    for entree in liste.flatten() {
        let nom = entree.file_name();
        let nom = nom.to_string_lossy();
        if nom.starts_with(PREFIXE_DESINSTALLEUR_TEMPORAIRE) && nom.ends_with(".exe") {
            let _ = fs::remove_file(entree.path());
        }
    }
}

/// Dossier installé qui contient `exe` (son dossier, s'il porte le témoin).
pub fn installation_de(exe: &Path) -> Option<PathBuf> {
    let dossier = exe.parent()?;
    dossier.join(TEMOIN).is_file().then(|| dossier.to_path_buf())
}

#[cfg(test)]
mod tests;
