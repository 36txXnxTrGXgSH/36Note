//! Présence des processus dans le dossier des données (D-051, FR-124).
//!
//! Le verrou `36note.lock` n'est tenu que le temps d'une transaction : il ne dit pas si un
//! autre 36Note ou le connecteur IA **utilise** le dossier. Chaque processus qui ouvre le
//! magasin tient donc, tant qu'il tourne, un **verrou partagé** sur `36note.presence`
//! ([`Presence`]). Changer de dossier demande le verrou **exclusif** ([`exclusivite`]) : il
//! n'est obtenu que si personne d'autre n'est là, et il empêche, tant qu'il est tenu, un
//! nouveau processus de s'installer dans l'ancien dossier ([`ErreurMagasin::ChangementEnCours`]).
//!
//! Le système relâche ces verrous avec le fichier, même si le processus meurt.

use std::fs::{File, OpenOptions, TryLockError};
use std::path::Path;

use super::ErreurMagasin;
use super::emplacement::Emplacement;
use super::fichiers::avec_reprises;

/// Nom du fichier de présence, dans le dossier des données.
pub const FICHIER_PRESENCE: &str = "36note.presence";

/// Verrou partagé tenu tant que le processus utilise le dossier.
#[derive(Debug)]
pub struct Presence {
    _fichier: File,
}

/// Verrou exclusif : personne d'autre n'utilise le dossier, et personne ne peut s'y installer.
#[derive(Debug)]
pub struct Exclusivite {
    _fichier: File,
}

fn ouvrir(chemin: &Path) -> Result<File, ErreurMagasin> {
    avec_reprises(|| {
        OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(chemin)
    })
    .map_err(|e| ErreurMagasin::io("ouvrir le témoin de présence", chemin, e))
}

impl Presence {
    /// Annonce la présence de ce processus dans `emplacement`, **qui doit exister** (jamais
    /// créé ici). Refusé ([`ErreurMagasin::ChangementEnCours`]) pendant un changement de dossier.
    pub fn annoncer(emplacement: &Emplacement) -> Result<Self, ErreurMagasin> {
        let chemin = emplacement.presence();
        let fichier = ouvrir(&chemin)?;
        match fichier.try_lock_shared() {
            Ok(()) => Ok(Self { _fichier: fichier }),
            Err(TryLockError::WouldBlock) => Err(ErreurMagasin::ChangementEnCours),
            Err(TryLockError::Error(e)) => Err(ErreurMagasin::io("annoncer la présence dans", &chemin, e)),
        }
    }
}

/// Exclusivité sur `emplacement` : `None` si un autre processus y est présent (la présence de
/// l'appelant doit avoir été relâchée avant).
pub fn exclusivite(emplacement: &Emplacement) -> Result<Option<Exclusivite>, ErreurMagasin> {
    let chemin = emplacement.presence();
    let fichier = ouvrir(&chemin)?;
    match fichier.try_lock() {
        Ok(()) => Ok(Some(Exclusivite { _fichier: fichier })),
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(e)) => Err(ErreurMagasin::io("prendre l'exclusivité de", &chemin, e)),
    }
}
