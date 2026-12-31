//! Synchronisation de 36Note entre le PC et ses sources (téléphone par le pont, dossier cloud ou
//! clé USB). Voir `docs/CAHIER-DES-CHARGES.md`, section 3.

// Les tests peuvent échouer bruyamment : `unwrap`/`expect` n'y sont pas une faute.
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

pub mod decision;
pub mod groupes;
pub mod mode_fichier;
pub mod pont;
pub mod registre;
pub mod secrets;
pub mod synchro;
pub mod synchro_dossier;
pub mod synchro_telephone;
