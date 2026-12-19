//! Connecteur pour IA locales : serveur MCP (Model Context Protocol) sur l'entrée/sortie standard.
//! Voir `docs/CAHIER-DES-CHARGES.md`, section 4, et `docs/CONNECTEURS-IA.md`.
//!
//! - [`lecture`] : lecture de l'entrée ligne par ligne, avec une limite de taille ;
//! - [`jsonrpc`] : analyse des messages JSON-RPC 2.0 et écriture des réponses ;
//! - [`schema`] : validation maison des arguments des outils (sous-ensemble de JSON Schema) ;
//! - [`outils`] : registre des outils exposés à l'IA ;
//! - [`outils_lecture`] : `lister`, `lire_note`, `rechercher` (FR-021) ;
//! - [`outils_ecriture`] : `creer_note`, `ajouter_a_la_note`, journalisés (FR-022) ;
//! - [`outils_organisation`] : dossiers, renommer, couleurs, épingles, déplacer, corbeille,
//!   remplacer (FR-049) ;
//! - [`outils_rapides`] : notes rapides (lister, créer, ajouter), journalisées (FR-050) ;
//! - [`outils_mise_en_forme`] : `mettre_en_forme` sur un texte ou une plage (FR-069) ;
//! - [`outils_tableaux`] : `inserer_tableau`, `lire_tableau`, `modifier_cellule` (FR-070) ;
//! - [`ressources`] : chaque note lisible en ressource `note://<id>` (FR-051) ;
//! - [`acces_proteges`] : `mot_de_passe` des notes protégées, avec `--autoriser-mot-de-passe`
//!   seulement (FR-071) ;
//! - [`telephone`] : cible téléphone, les mêmes outils sur le pont de 36Note Android (FR-088) ;
//! - [`contexte`] : ce que les outils reçoivent (dossier des données, magasin ouvert à la demande) ;
//! - [`serveur`] : la session MCP (`initialize`, `ping`, `tools/*`, `resources/*`) ;
//! - [`options`] : ligne de commande de `36note-mcp`.
//!
//! **Rien d'autre que les réponses JSON-RPC ne va sur la sortie standard** : les diagnostics
//! passent par [`journal!`], sur la sortie d'erreur.

// Les tests peuvent échouer bruyamment : `unwrap`/`expect` n'y sont pas une faute.
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

#[macro_use]
pub mod journal;

pub mod acces_proteges;
pub mod contexte;
pub mod jsonrpc;
pub mod lecture;
pub mod options;
pub mod outils;
pub mod outils_ecriture;
pub mod outils_lecture;
pub mod outils_mise_en_forme;
pub mod outils_organisation;
pub mod outils_rapides;
pub mod outils_tableaux;
pub mod ressources;
pub mod schema;
pub mod serveur;
pub mod telephone;

/// Version du connecteur, donnée dans `serverInfo` et par `--version`.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Nom du serveur dans `serverInfo` (et nom de l'exécutable).
pub const NOM_SERVEUR: &str = "36note-mcp";
