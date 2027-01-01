//! Cœur de 36Note pour Windows : modèle de données compatible avec 36Note Android, chiffrement
//! identique octet pour octet, stockage local et échanges (`.36note`, Markdown).
//!
//! Aucune interface ici : cette crate est partagée par l'application (`note36-app`), le moteur
//! de synchronisation (`note36-sync`) et le connecteur pour IA locales (`note36-ia`).

// Les tests peuvent échouer bruyamment : `unwrap`/`expect` n'y sont pas une faute.
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

pub mod arborescence;
pub mod chiffrement;
pub mod coffres;
pub mod copie_tableau;
pub mod corbeille;
pub mod dates;
pub mod deplacement;
pub mod donnees_pc;
pub mod doublons;
pub mod echange;
pub mod empreinte;
pub mod fusion;
pub mod historique;
pub mod images;
pub mod journal_ia;
pub mod lignes;
pub mod magasin;
pub mod markdown;
pub mod modele;
pub mod operations;
pub mod rapide;
pub mod recherche;
pub mod remplacement;
pub mod styles;
pub mod suppressions;
pub mod tableaux;
pub mod traces;
pub mod trousseau;

#[cfg(test)]
mod essais;

/// Version de la crate, affichée par `--version`.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
