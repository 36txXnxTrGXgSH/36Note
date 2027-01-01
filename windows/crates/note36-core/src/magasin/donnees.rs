//! Lecture et écriture de `36note.json`, comme `NotesRepository` d'Android (`writeNow`,
//! `decode`), avec en plus : copie des fichiers illisibles, reprises et ménage des temporaires.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

use serde::Serialize;

use super::ErreurMagasin;
use super::emplacement::Emplacement;
use super::fichiers::{
    AGE_TEMPORAIRE_ORPHELIN, Secours, copier_illisible, ecrire_atomique_avec_secours, lire_avec_reprises,
    maintenant_ms, nettoyer_temporaires, sans_bom,
};
use crate::modele::{ChampsInconnus, Item, Note36Document};

/// D'où viennent les éléments chargés.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Chargement {
    /// Ni `36note.json` ni sa copie de secours : base vide (premier lancement).
    Vide,
    /// Lus dans `36note.json`.
    Principal,
    /// `36note.json` illisible (ou absent) : lus dans `36note.json.bak`. `copie_illisible` est
    /// la copie gardée du fichier illisible, s'il existait.
    DepuisSecours { copie_illisible: Option<PathBuf> },
}

/// Résultat de [`charger`].
#[derive(Debug, Clone, PartialEq)]
pub struct Lecture {
    pub items: Vec<Item>,
    pub chargement: Chargement,
}

/// Contenu brut d'un chargement, pour le magasin (empreinte du fichier lu).
pub(crate) struct LectureBrute {
    pub lecture: Lecture,
    pub enveloppe: Enveloppe,
    /// Octets de `36note.json` tels que lus (`None` s'il est absent).
    pub octets_principal: Option<Vec<u8>>,
}

/// Racine du document, hors notes : une version plus récente peut y écrire un autre numéro de
/// format et des champs inconnus d'ici, à réécrire tels quels (comme ceux des notes).
#[derive(Debug, Clone)]
pub(crate) struct Enveloppe {
    version: i32,
    extra: ChampsInconnus,
}

impl Default for Enveloppe {
    fn default() -> Self {
        Self {
            version: 1,
            extra: ChampsInconnus::new(),
        }
    }
}

/// Lit `36note.json` (un `Note36Document`).
///
/// - absent : la copie de secours si elle existe (comme Android), sinon base vide ;
/// - illisible : il est d'abord copié en `36note.json.illisible-<horodatage>`, puis la copie de
///   secours est lue ([`Chargement::DepuisSecours`]) ;
/// - les deux illisibles : [`ErreurMagasin::DonneesIllisibles`] (chacun gardé à part).
///
/// Crée au besoin `images\` et `sync\`, et supprime les temporaires de plus d'une heure, à la
/// racine comme dans `images\` (jamais un `.img` : seuls les noms `<nom>-<uuid>.tmp` sont visés).
pub fn charger(emplacement: &Emplacement) -> Result<Lecture, ErreurMagasin> {
    charger_brut(emplacement).map(|brute| brute.lecture)
}

pub(crate) fn charger_brut(emplacement: &Emplacement) -> Result<LectureBrute, ErreurMagasin> {
    emplacement.preparer()?;
    nettoyer_temporaires(emplacement.racine(), AGE_TEMPORAIRE_ORPHELIN);
    nettoyer_temporaires(&emplacement.images(), AGE_TEMPORAIRE_ORPHELIN);

    let principal = emplacement.donnees();
    let octets_principal = lire_si_present(&principal)?;
    let mut copie_illisible = None;
    if let Some(octets) = &octets_principal {
        match decoder_document(octets) {
            Ok((items, enveloppe)) => {
                return Ok(LectureBrute {
                    lecture: Lecture {
                        items,
                        chargement: Chargement::Principal,
                    },
                    enveloppe,
                    octets_principal,
                });
            }
            Err(_) => copie_illisible = Some(copier_illisible(&principal, octets)?),
        }
    }

    let secours = emplacement.secours();
    let Some(octets_secours) = lire_si_present(&secours)? else {
        return match copie_illisible {
            None => Ok(LectureBrute {
                lecture: Lecture {
                    items: Vec::new(),
                    chargement: Chargement::Vide,
                },
                enveloppe: Enveloppe::default(),
                octets_principal,
            }),
            Some(copie) => Err(ErreurMagasin::DonneesIllisibles { copies: vec![copie] }),
        };
    };
    match decoder_document(&octets_secours) {
        Ok((items, enveloppe)) => Ok(LectureBrute {
            lecture: Lecture {
                items,
                chargement: Chargement::DepuisSecours { copie_illisible },
            },
            enveloppe,
            octets_principal,
        }),
        Err(_) => {
            let mut copies: Vec<PathBuf> = copie_illisible.into_iter().collect();
            copies.push(copier_illisible(&secours, &octets_secours)?);
            Err(ErreurMagasin::DonneesIllisibles { copies })
        }
    }
}

/// Décode un `Note36Document` (BOM toléré) et rend ses éléments.
pub(crate) fn decoder(octets: &[u8]) -> Result<Vec<Item>, serde_json::Error> {
    decoder_document(octets).map(|(items, _)| items)
}

/// Comme [`decoder`], avec la racine du document.
pub(crate) fn decoder_document(octets: &[u8]) -> Result<(Vec<Item>, Enveloppe), serde_json::Error> {
    serde_json::from_slice::<Note36Document>(sans_bom(octets)).map(|d| {
        let enveloppe = Enveloppe {
            version: d.version,
            extra: d.extra,
        };
        (d.items, enveloppe)
    })
}

fn lire_si_present(chemin: &Path) -> Result<Option<Vec<u8>>, ErreurMagasin> {
    match lire_avec_reprises(chemin) {
        Ok(octets) => Ok(Some(octets)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(ErreurMagasin::io("lire", chemin, e)),
    }
}

/// Document écrit, sans copier les éléments.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DocumentEcrit<'a> {
    app: &'static str,
    version: i32,
    exported_at: i64,
    items: &'a [Item],
    images: BTreeMap<String, String>,
    #[serde(flatten)]
    extra: &'a ChampsInconnus,
}

/// Le JSON compact (comme Android) de `36note.json`, `exportedAt` = maintenant, `images` = {}, le
/// reste de la racine tel qu'il a été lu.
pub(crate) fn encoder(items: &[Item], enveloppe: &Enveloppe) -> Result<Vec<u8>, ErreurMagasin> {
    let document = DocumentEcrit {
        app: "36Note",
        version: enveloppe.version,
        exported_at: maintenant_ms(),
        items,
        images: BTreeMap::new(),
        extra: &enveloppe.extra,
    };
    serde_json::to_vec(&document).map_err(ErreurMagasin::Serialisation)
}

/// Écrit `36note.json` de façon atomique : temporaire `36note-<uuid>.tmp`, `sync_all`, copie de
/// l'actuel vers `36note.json.bak`, renommage (avec reprises). UTF-8 sans BOM.
pub fn enregistrer(emplacement: &Emplacement, items: &[Item]) -> Result<(), ErreurMagasin> {
    enregistrer_brut(emplacement, items).map(|_| ())
}

/// Comme [`enregistrer`], en rendant les octets écrits.
pub(crate) fn enregistrer_brut(emplacement: &Emplacement, items: &[Item]) -> Result<Vec<u8>, ErreurMagasin> {
    emplacement.preparer()?;
    let octets = encoder(items, &Enveloppe::default())?;
    let secours = emplacement.secours();
    let sain = |actuel: &[u8]| decoder(actuel).is_ok();
    ecrire_atomique_avec_secours(
        &emplacement.donnees(),
        &octets,
        Some(Secours {
            chemin: &secours,
            sain: &sain,
        }),
    )?;
    Ok(octets)
}
