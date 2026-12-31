//! Avis de suppression du PC (FR-074) : `sync/suppressions.json`.
//!
//! Sans eux, une note supprimée sur le PC ressemblerait, à la synchronisation suivante, à une note
//! **créée** sur le téléphone et reviendrait (cahier § 3). Chaque retrait d'un élément de
//! `36note.json` laisse donc un avis `{id, supprimeLe, origine}`, écrit **dans la même
//! transaction** (sous le verrou commun, avant `36note.json`) : corbeille
//! ([`crate::operations::Operations::supprimer`], y compris une suppression appliquée par une
//! synchronisation), expiration ([`crate::operations::Operations::purger_expirees`]),
//! descendants compris. Restaurer depuis la corbeille retire les avis des éléments revenus.
//!
//! Même format que `suppressions.json` d'Android (FR-075) : une liste JSON d'objets
//! `{id, supprimeLe, origine}` (champs inconnus gardés). Les avis vivent **hors des `Item`**,
//! dans `sync/`, et ne sont jamais exportés dans un `.36note`. Un avis tombe après
//! [`CONSERVATION_MS`] (180 jours) ou dès que son élément est de nouveau présent
//! ([`crate::operations::Operations::purger_avis_suppression`], à appeler au lancement).
//!
//! Écriture atomique avec copie de secours `suppressions.json.bak` ; lecture de la copie si le
//! principal est illisible (le principal illisible est gardé en `.illisible-…`).

#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::io;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::corbeille::Origine;
use crate::magasin::{Emplacement, ErreurMagasin, Magasin, charger, ecrire_atomique, maintenant_ms};
use crate::modele::ChampsInconnus;
use crate::operations::{ErreurOperation, Operations};

/// Durée de conservation d'un avis : 180 jours, comme Android.
pub const CONSERVATION_MS: i64 = 180 * 86_400_000;

/// Nom du fichier, dans le dossier `sync/` des données.
pub const NOM_FICHIER: &str = "suppressions.json";

/// Supprimé par l'utilisateur dans l'application du PC.
pub const ORIGINE_PC: &str = "pc";
/// Supprimé par le connecteur IA.
pub const ORIGINE_IA: &str = "ia";
/// Note temporaire arrivée à expiration (même valeur qu'Android).
pub const ORIGINE_EXPIRATION: &str = "expiration";
/// Suppression reçue d'une synchronisation : elle ne doit pas être renvoyée (même valeur
/// qu'Android).
pub const ORIGINE_SYNCHRO: &str = "synchro";

/// Un avis : l'élément `id` a été supprimé du PC à la date `supprime_le` (epoch ms).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AvisSuppression {
    pub id: String,
    pub supprime_le: i64,
    #[serde(default = "origine_par_defaut")]
    pub origine: String,
    #[serde(flatten)]
    pub extra: ChampsInconnus,
}

fn origine_par_defaut() -> String {
    ORIGINE_PC.to_owned()
}

/// Origine de l'avis pour une suppression par la corbeille.
pub fn origine_de(origine: Origine) -> &'static str {
    match origine {
        Origine::Application => ORIGINE_PC,
        Origine::Ia => ORIGINE_IA,
        Origine::Synchro => ORIGINE_SYNCHRO,
    }
}

/// `<données>/sync/suppressions.json`.
pub fn chemin(emplacement: &Emplacement) -> PathBuf {
    emplacement.sync().join(NOM_FICHIER)
}

fn chemin_secours(emplacement: &Emplacement) -> PathBuf {
    emplacement.sync().join(format!("{NOM_FICHIER}.bak"))
}

/// Les avis, du plus ancien au plus récent (lecture sous le verrou du magasin).
///
/// ⚠️ Pas depuis une transaction en cours (pas de réentrance du verrou).
pub fn lire(magasin: &Magasin) -> Result<Vec<AvisSuppression>, ErreurMagasin> {
    let _garde = magasin.verrouiller()?;
    lire_sous_verrou(magasin.emplacement())
}

/// Note comme supprimé du PC, le `supprime_le`, un élément qui n'est pas dans `36note.json` : version
/// écartée d'une note, que la synchronisation ne doit pas reprendre.
///
/// ⚠️ Pas depuis une transaction en cours (pas de réentrance du verrou).
pub fn noter(magasin: &Magasin, id: &str, supprime_le: i64) -> Result<(), ErreurMagasin> {
    let _garde = magasin.verrouiller()?;
    noter_sous_verrou(magasin.emplacement(), [&id.to_owned()], ORIGINE_PC, supprime_le)
}

/// Lecture, le verrou du magasin étant déjà tenu : le principal, sinon la copie de secours,
/// sinon aucun avis.
pub(crate) fn lire_sous_verrou(emplacement: &Emplacement) -> Result<Vec<AvisSuppression>, ErreurMagasin> {
    let principal = chemin(emplacement);
    match lire_liste(&principal)? {
        Lecture::Lu(avis) => return Ok(avis),
        Lecture::Absent => {}
        Lecture::Illisible(octets) => {
            // Gardé à part ; la copie de secours, sans doute meilleure, prend le relais.
            garder_illisible(&principal, &octets)?;
        }
    }
    match lire_liste(&chemin_secours(emplacement))? {
        Lecture::Lu(avis) => Ok(avis),
        Lecture::Absent | Lecture::Illisible(_) => Ok(Vec::new()),
    }
}

/// Garde le contenu illisible dans `suppressions.json.illisible-<epoch ms>` (une seule copie par
/// contenu), pour qu'il ne soit jamais perdu.
fn garder_illisible(principal: &std::path::Path, octets: &[u8]) -> Result<(), ErreurMagasin> {
    let dossier = principal.parent().unwrap_or_else(|| std::path::Path::new("."));
    let prefixe = format!("{NOM_FICHIER}.illisible-");
    let deja = fs::read_dir(dossier).into_iter().flatten().flatten().any(|e| {
        e.file_name().to_string_lossy().starts_with(&prefixe) && fs::read(e.path()).is_ok_and(|o| o == octets)
    });
    if deja {
        return Ok(());
    }
    ecrire_atomique(&dossier.join(format!("{prefixe}{}", maintenant_ms())), octets)
}

enum Lecture {
    Lu(Vec<AvisSuppression>),
    Absent,
    Illisible(Vec<u8>),
}

fn lire_liste(chemin: &std::path::Path) -> Result<Lecture, ErreurMagasin> {
    let octets = match fs::read(chemin) {
        Ok(octets) => octets,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Lecture::Absent),
        Err(e) => return Err(ErreurMagasin::io("lire", chemin, e)),
    };
    let texte = octets.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&octets);
    Ok(match serde_json::from_slice::<Vec<AvisSuppression>>(texte) {
        Ok(avis) => Lecture::Lu(avis),
        Err(_) => Lecture::Illisible(octets),
    })
}

/// Écriture atomique, le verrou étant tenu : l'actuel (s'il est lisible) devient la copie de
/// secours, puis le nouveau contenu le remplace. Avis triés par date puis identifiant.
fn ecrire_sous_verrou(
    emplacement: &Emplacement,
    avis: &BTreeMap<String, AvisSuppression>,
) -> Result<(), ErreurMagasin> {
    let principal = chemin(emplacement);
    let dossier = emplacement.sync();
    fs::create_dir_all(&dossier).map_err(|e| ErreurMagasin::io("créer le dossier", &dossier, e))?;
    let mut liste: Vec<&AvisSuppression> = avis.values().collect();
    liste.sort_by(|a, b| a.supprime_le.cmp(&b.supprime_le).then_with(|| a.id.cmp(&b.id)));
    let octets = serde_json::to_vec_pretty(&liste).map_err(ErreurMagasin::Serialisation)?;
    if let Ok(actuel) = fs::read(&principal)
        && serde_json::from_slice::<Vec<AvisSuppression>>(
            actuel.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&actuel),
        )
        .is_ok()
    {
        ecrire_atomique(&chemin_secours(emplacement), &actuel)?;
    }
    ecrire_atomique(&principal, &octets)
}

fn par_id(avis: Vec<AvisSuppression>) -> BTreeMap<String, AvisSuppression> {
    avis.into_iter().map(|a| (a.id.clone(), a)).collect()
}

/// Note la suppression de `ids` (origine `origine`, date `supprime_le`), le verrou étant tenu.
/// Un avis déjà présent est remplacé : la date retenue est celle de la dernière suppression.
pub(crate) fn noter_sous_verrou<'a>(
    emplacement: &Emplacement,
    ids: impl IntoIterator<Item = &'a String>,
    origine: &str,
    supprime_le: i64,
) -> Result<(), ErreurMagasin> {
    let mut ids = ids.into_iter().peekable();
    if ids.peek().is_none() {
        return Ok(());
    }
    let mut avis = par_id(lire_sous_verrou(emplacement)?);
    for id in ids {
        avis.insert(
            id.clone(),
            AvisSuppression {
                id: id.clone(),
                supprime_le,
                origine: origine.to_owned(),
                extra: ChampsInconnus::new(),
            },
        );
    }
    ecrire_sous_verrou(emplacement, &avis)
}

/// Retire les avis de `ids` (éléments de nouveau présents), le verrou étant tenu. N'écrit rien
/// si aucun n'avait d'avis.
pub(crate) fn retirer_sous_verrou<'a>(
    emplacement: &Emplacement,
    ids: impl IntoIterator<Item = &'a String>,
) -> Result<usize, ErreurMagasin> {
    let presents: HashSet<&String> = ids.into_iter().collect();
    if presents.is_empty() || !chemin(emplacement).exists() && !chemin_secours(emplacement).exists() {
        return Ok(0);
    }
    let mut avis = par_id(lire_sous_verrou(emplacement)?);
    let avant = avis.len();
    avis.retain(|id, _| !presents.contains(id));
    let retires = avant - avis.len();
    if retires > 0 {
        ecrire_sous_verrou(emplacement, &avis)?;
    }
    Ok(retires)
}

impl Operations<'_> {
    /// À appeler au lancement : oublie les avis de plus de [`CONSERVATION_MS`] (antérieurs à
    /// `maintenant - 180 jours`) et ceux des éléments de nouveau présents dans `36note.json`.
    /// Rend le nombre d'avis oubliés.
    pub fn purger_avis_suppression(&self, maintenant: i64) -> Result<usize, ErreurOperation> {
        let _garde = self.magasin.verrouiller()?;
        let emplacement = self.magasin.emplacement();
        if !chemin(emplacement).exists() && !chemin_secours(emplacement).exists() {
            return Ok(0);
        }
        let presents: HashSet<String> = charger(emplacement)?.items.into_iter().map(|i| i.id).collect();
        let limite = maintenant.saturating_sub(CONSERVATION_MS);
        let mut avis = par_id(lire_sous_verrou(emplacement)?);
        let avant = avis.len();
        avis.retain(|id, a| a.supprime_le >= limite && !presents.contains(id));
        let oublies = avant - avis.len();
        if oublies > 0 {
            ecrire_sous_verrou(emplacement, &avis)?;
        }
        Ok(oublies)
    }
}
