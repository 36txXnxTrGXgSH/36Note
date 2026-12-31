//! Transactions sur les petits fichiers JSON du dossier (`meta-pc.json`, `config.json`…), sous
//! le verrou commun du magasin (FR-008) et avec l'écriture atomique (FR-007).
//!
//! Fichier absent → valeur par défaut. Fichier illisible → valeur par défaut, le fichier est
//! gardé en `<nom>.illisible-<horodatage>` et un [`Avertissement`] est rendu à l'appelant.

use std::fmt;
use std::io;
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde::de::DeserializeOwned;

use super::ErreurMagasin;
use super::base::Magasin;
use super::emplacement::Emplacement;
use super::fichiers::{copier_illisible, ecrire_atomique, lire_avec_reprises, sans_bom};
use super::surveillance::Changement;

/// Un fichier JSON propre au PC, rangé dans le dossier des données.
pub trait FichierJson: Serialize + DeserializeOwned + Default {
    /// Chemin du fichier dans `emplacement`.
    fn chemin(emplacement: &Emplacement) -> PathBuf;

    /// Événement de surveillance correspondant à ce fichier.
    const CHANGEMENT: Changement;

    /// Valeur prise quand le fichier existe mais ne se lit pas : la valeur par défaut, sauf pour ce
    /// qu'elle ferait perdre. Elle est réécrite à la modification suivante.
    fn si_illisible() -> Self {
        Self::default()
    }
}

/// Un fichier illisible a été remplacé par les valeurs par défaut.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Avertissement {
    /// Le fichier illisible.
    pub fichier: PathBuf,
    /// La copie gardée de son contenu.
    pub copie: PathBuf,
    /// Raison donnée par le lecteur JSON.
    pub detail: String,
}

impl fmt::Display for Avertissement {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "« {} » était illisible ({}) : valeurs par défaut utilisées, contenu gardé dans « {} »",
            self.fichier.display(),
            self.detail,
            self.copie.display()
        )
    }
}

/// Valeur lue, et l'avertissement éventuel.
#[derive(Debug, Clone, PartialEq)]
pub struct Lu<T> {
    pub valeur: T,
    pub avertissement: Option<Avertissement>,
}

impl Magasin {
    /// Lit le fichier `T` sous verrou.
    ///
    /// ⚠️ Pas depuis une transaction en cours (pas de réentrance, voir [`super::Garde`]).
    pub fn lire_fichier<T: FichierJson>(&self) -> Result<Lu<T>, ErreurMagasin> {
        let _garde = self.verrouiller()?;
        lire_json(&T::chemin(self.emplacement()))
    }

    /// Lit le fichier `T` **sans attendre le verrou**, pour l'écran : l'écriture atomique garantit
    /// un fichier complet. Rien n'est réparé ni copié ; `None` s'il ne se lit pas pour l'instant
    /// (l'écran garde ce qu'il montre), valeur par défaut s'il est absent.
    pub fn lire_fichier_sans_attendre<T: FichierJson>(&self) -> Option<T> {
        match lire_avec_reprises(&T::chemin(self.emplacement())) {
            Ok(octets) => serde_json::from_slice(sans_bom(&octets)).ok(),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Some(T::default()),
            Err(_) => None,
        }
    }

    /// Transaction sur le fichier `T` : verrou, lecture, `modification`, écriture atomique. Si
    /// `modification` échoue, rien n'est écrit. Rend aussi l'avertissement de lecture éventuel.
    pub fn modifier_fichier<T, R, E>(
        &self,
        modification: impl FnOnce(&mut T) -> Result<R, E>,
    ) -> Result<(R, Option<Avertissement>), E>
    where
        T: FichierJson,
        E: From<ErreurMagasin>,
    {
        let _garde = self.verrouiller()?;
        self.modifier_fichier_sous_verrou(modification)
    }

    /// [`Self::modifier_fichier`] pour un appelant qui tient **déjà** le verrou du magasin
    /// (depuis une transaction de [`Magasin::modifier`]) : même lecture, même écriture atomique,
    /// sans reprendre le verrou (il n'est pas réentrant). Sert à écrire `meta-pc.json` dans la
    /// transaction qui écrit `36note.json` (sous-page créée, FR-119).
    pub(crate) fn modifier_fichier_sous_verrou<T, R, E>(
        &self,
        modification: impl FnOnce(&mut T) -> Result<R, E>,
    ) -> Result<(R, Option<Avertissement>), E>
    where
        T: FichierJson,
        E: From<ErreurMagasin>,
    {
        let chemin = T::chemin(self.emplacement());
        let Lu {
            mut valeur,
            avertissement,
        } = lire_json::<T>(&chemin)?;
        let resultat = modification(&mut valeur)?;
        let octets = serde_json::to_vec_pretty(&valeur).map_err(ErreurMagasin::Serialisation)?;
        self.noter_ecriture(T::CHANGEMENT, &octets);
        ecrire_atomique(&chemin, &octets)?;
        Ok((resultat, avertissement))
    }
}

/// Lecture sans verrou (à appeler sous verrou).
fn lire_json<T: FichierJson>(chemin: &Path) -> Result<Lu<T>, ErreurMagasin> {
    let octets = match lire_avec_reprises(chemin) {
        Ok(octets) => octets,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            return Ok(Lu {
                valeur: T::default(),
                avertissement: None,
            });
        }
        Err(e) => return Err(ErreurMagasin::io("lire", chemin, e)),
    };
    match serde_json::from_slice(sans_bom(&octets)) {
        Ok(valeur) => Ok(Lu {
            valeur,
            avertissement: None,
        }),
        Err(erreur) => {
            let copie = copier_illisible(chemin, &octets)?;
            Ok(Lu {
                valeur: T::si_illisible(),
                avertissement: Some(Avertissement {
                    fichier: chemin.to_path_buf(),
                    copie,
                    detail: erreur.to_string(),
                }),
            })
        }
    }
}
