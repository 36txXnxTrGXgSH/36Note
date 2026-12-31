//! Cohérence des coffres (D-028) : **une seule** règle, vérifiée sur l'état final, dans la
//! transaction, par tout chemin qui écrit des éléments venus de l'extérieur (import `.36note`,
//! synchronisation avec le téléphone ou par le dossier partagé, outils du connecteur IA).
//!
//! 1. Le **porteur** d'un élément est le plus proche ancêtre (ou lui-même) qui a un `lock`.
//! 2. S'il y a un porteur : `lockOwnerId` = ce porteur, et le contenu d'une note est chiffré
//!    (`encrypted` présent, blocs en clair vides).
//! 3. S'il n'y en a pas : `lockOwnerId` absent.
//! 4. Un `lock` retiré, changé ou ajouté n'est admis que si tous les éléments chiffrés qui le
//!    désignent sont réécrits dans la même opération.
//!
//! En cas d'écart, [`faire_respecter`] répare ce qui peut l'être sans rien perdre ni rien
//! exposer : une note en clair entrant dans un coffre **ouvert** y est chiffrée avec sa clé, un
//! renvoi `lockOwnerId` sans contenu en jeu (dossier, élément hors coffre resté en clair) est
//! remis d'accord. Si la réparation demande la clé d'un coffre **fermé**, toute l'opération est
//! refusée ([`ErreurCoffre::CoffreFerme`]) ; un contenu dont on ne peut garantir la clé l'est
//! aussi ([`ErreurCoffre::CoffreIncoherent`]). Dans les deux cas rien n'a été modifié : il suffit
//! de propager l'erreur hors de [`Magasin::modifier`](crate::magasin::Magasin::modifier).
//!
//! Contenu chiffré entrant vérifié (D-032, point 4) : un élément écrit par l'opération et déjà
//! chiffré pour son porteur doit se déchiffrer avec la clé de ce porteur quand son coffre est
//! ouvert, sinon refus ([`Incoherence::Indechiffrable`]) ; coffre fermé, il est admis tel quel.
//!
//! Seuls les éléments que l'opération touche sont examinés (ceux écrits, leurs descendants dont le
//! porteur a pu changer, ceux qui désignent un verrou changé) : une base ancienne déjà incohérente
//! ailleurs ne bloque pas un import ou une synchronisation sans rapport.

#[cfg(test)]
mod tests;

use std::collections::{BTreeSet, HashMap, HashSet};

use zeroize::Zeroizing;

use crate::chiffrement::{self, Cle};
use crate::modele::{Block, Item, LockInfo};
use crate::trousseau::{ErreurAcces, Trousseau, encoder_blocs};

/// Pourquoi un contenu protégé est refusé.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum Incoherence {
    /// Contenu chiffré sans aucun coffre au-dessus de lui : personne ne pourrait le relire.
    #[error("contenu chiffré hors de tout coffre")]
    ChiffreHorsCoffre,
    /// Contenu à la fois chiffré et en clair : rien ne dit lequel fait foi.
    #[error("contenu à la fois chiffré et en clair")]
    ClairEtChiffre,
    /// Le verrou de son coffre a été retiré, changé ou ajouté sans que l'élément soit réécrit.
    #[error("le mot de passe du coffre a changé sans que la note soit réécrite")]
    VerrouChange,
    /// Chiffré pour un porteur introuvable, avant comme après l'opération.
    #[error("chiffré pour un coffre introuvable")]
    PorteurInconnu,
    /// La charge ne se déchiffre pas avec la clé de son porteur.
    #[error("contenu indéchiffrable avec la clé de son coffre")]
    Indechiffrable,
}

/// Refus de l'opération : rien n'a été modifié. Aucun message ne cite un contenu ou une clé.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ErreurCoffre {
    /// La réparation demande la clé d'un coffre fermé (`porteur`).
    #[error("un coffre concerné est fermé : déverrouillez-le, puis relancez l'opération")]
    CoffreFerme { porteur: String, element: String },

    /// Contenu protégé dont la clé ne peut être garantie.
    #[error("contenu protégé incohérent, opération refusée : {raison}")]
    CoffreIncoherent { element: String, raison: Incoherence },

    /// Le chiffrement d'une note a échoué.
    #[error(transparent)]
    Chiffrement(#[from] ErreurAcces),
}

/// Verrous en place **avant** l'opération (règle 4) : à relever dans la transaction, avant d'y
/// appliquer les éléments venus de l'extérieur.
#[derive(Debug, Clone, Default)]
pub struct Releve {
    verrous: HashMap<String, LockInfo>,
}

impl Releve {
    /// Relève les verrous de ces éléments.
    pub fn de(items: &[Item]) -> Self {
        Self {
            verrous: items
                .iter()
                .filter_map(|item| item.lock.clone().map(|verrou| (item.id.clone(), verrou)))
                .collect(),
        }
    }

    fn verrou(&self, id: &str) -> Option<&LockInfo> {
        self.verrous.get(id)
    }
}

/// Ce que [`faire_respecter`] a réparé.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Bilan {
    /// Notes chiffrées (ou rechiffrées) pour leur coffre : leur contenu en cache est périmé.
    pub chiffres: BTreeSet<String>,
    /// Éléments dont seul le `lockOwnerId` a été remis d'accord avec leur porteur.
    pub rattaches: BTreeSet<String>,
    /// Porteurs dont le verrou a été retiré, changé ou ajouté par l'opération : une clé ouverte
    /// pour eux ne vaut plus (à oublier du trousseau).
    pub verrous_changes: BTreeSet<String>,
}

impl Bilan {
    /// Identifiants réécrits par la réparation.
    pub fn modifies(&self) -> impl Iterator<Item = &String> {
        self.chiffres.iter().chain(&self.rattaches)
    }
}

/// Porteur de l'élément `id` dans `items` : le plus proche ancêtre (ou lui-même) qui a un `lock`.
/// `None` si l'élément est absent, hors de tout coffre, ou pris dans un cycle de parents.
pub fn porteur_de<'a>(items: &'a [Item], id: &str) -> Option<&'a str> {
    let index: HashMap<&str, &Item> = items.iter().map(|item| (item.id.as_str(), item)).collect();
    porteur_dans(&index, id)
}

fn porteur_dans<'a>(index: &HashMap<&str, &'a Item>, id: &str) -> Option<&'a str> {
    let mut courant = index.get(id).copied();
    // Au plus un pas par élément : au-delà, c'est un cycle.
    for _ in 0..=index.len() {
        let item = courant?;
        if item.lock.is_some() {
            return Some(&item.id);
        }
        courant = item
            .parent_id
            .as_deref()
            .and_then(|parent| index.get(parent).copied());
    }
    None
}

/// Même mot de passe : même sel et même jeton de contrôle (donc même clé).
fn meme_cle(a: &LockInfo, b: &LockInfo) -> bool {
    a.salt == b.salt && a.check == b.check
}

fn decoder_blocs(cle: &Cle, charge: &str) -> Option<Vec<Block>> {
    let json = Zeroizing::new(chiffrement::dechiffrer_texte(cle, charge).ok()?);
    serde_json::from_str(&json).ok()
}

/// Réparation décidée pour un élément, appliquée seulement si tout l'ensemble est admis.
enum Reparation {
    Rattacher(Option<String>),
    Chiffrer { porteur: String, charge: String },
}

/// Fait respecter la règle de D-028 sur l'état final `items`, juste après y avoir appliqué les
/// éléments venus de l'extérieur dont les identifiants sont `ecrits` (insérés ou remplacés).
/// `releve` est le [`Releve`] des verrous pris avant l'opération.
///
/// Une note en clair qui se retrouve dans un coffre ouvert y est chiffrée avec la clé du
/// trousseau ; une note chiffrée pour un autre porteur est rattachée (même mot de passe) ou
/// rechiffrée (les deux coffres ouverts). Sur `Err`, `items` n'a pas été touché.
pub fn faire_respecter<I, S>(
    releve: &Releve,
    items: &mut [Item],
    ecrits: I,
    trousseau: &Trousseau,
) -> Result<Bilan, ErreurCoffre>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let ecrits: HashSet<String> = ecrits.into_iter().map(|id| id.as_ref().to_owned()).collect();
    let mut bilan = Bilan::default();
    let reparations = {
        let etat: &[Item] = items;
        let index: HashMap<&str, &Item> = etat.iter().map(|item| (item.id.as_str(), item)).collect();

        // Règle 4 : verrous retirés, changés ou ajoutés par l'opération.
        for (id, avant) in &releve.verrous {
            let apres = index.get(id.as_str()).and_then(|item| item.lock.as_ref());
            if !apres.is_some_and(|apres| meme_cle(avant, apres)) {
                bilan.verrous_changes.insert(id.clone());
            }
        }
        for item in etat.iter().filter(|item| item.lock.is_some()) {
            if releve.verrou(&item.id).is_none() {
                bilan.verrous_changes.insert(item.id.clone());
            }
        }

        let concernes = concernes(etat, &ecrits, &bilan.verrous_changes);
        let mut reparations = Vec::new();
        for position in concernes {
            let item = &etat[position];
            let examen = Examen {
                index: &index,
                releve,
                trousseau,
                ecrit: ecrits.contains(&item.id),
                verrous_changes: &bilan.verrous_changes,
            };
            if let Some(reparation) = examen.decider(item)? {
                reparations.push((position, reparation));
            }
        }
        reparations
    };

    for (position, reparation) in reparations {
        let item = &mut items[position];
        match reparation {
            Reparation::Rattacher(porteur) => {
                item.lock_owner_id = porteur;
                bilan.rattaches.insert(item.id.clone());
            }
            Reparation::Chiffrer { porteur, charge } => {
                item.lock_owner_id = Some(porteur);
                item.encrypted = Some(charge);
                item.blocks.clear();
                bilan.chiffres.insert(item.id.clone());
            }
        }
    }
    Ok(bilan)
}

/// Positions des éléments à examiner, dans l'ordre de `items` : ceux écrits, leurs descendants
/// (leur porteur a pu changer), et ceux qui désignent un verrou changé.
fn concernes(items: &[Item], ecrits: &HashSet<String>, verrous_changes: &BTreeSet<String>) -> Vec<usize> {
    let mut enfants: HashMap<&str, Vec<usize>> = HashMap::new();
    for (position, item) in items.iter().enumerate() {
        if let Some(parent) = item.parent_id.as_deref() {
            enfants.entry(parent).or_default().push(position);
        }
    }
    let mut marques = vec![false; items.len()];
    let mut pile: Vec<usize> = items
        .iter()
        .enumerate()
        .filter(|(_, item)| ecrits.contains(&item.id))
        .map(|(position, _)| position)
        .collect();
    while let Some(position) = pile.pop() {
        if std::mem::replace(&mut marques[position], true) {
            continue;
        }
        if let Some(descendants) = enfants.get(items[position].id.as_str()) {
            pile.extend(descendants.iter().copied().filter(|d| !marques[*d]));
        }
    }
    for (position, item) in items.iter().enumerate() {
        if item
            .lock_owner_id
            .as_ref()
            .is_some_and(|p| verrous_changes.contains(p))
        {
            marques[position] = true;
        }
    }
    (0..items.len()).filter(|position| marques[*position]).collect()
}

struct Examen<'a> {
    index: &'a HashMap<&'a str, &'a Item>,
    releve: &'a Releve,
    trousseau: &'a Trousseau,
    ecrit: bool,
    verrous_changes: &'a BTreeSet<String>,
}

impl Examen<'_> {
    fn incoherent(item: &Item, raison: Incoherence) -> ErreurCoffre {
        ErreurCoffre::CoffreIncoherent {
            element: item.id.clone(),
            raison,
        }
    }

    /// Clé ouverte de `porteur`, si elle ouvre bien `verrou` : une clé ouverte avant un
    /// changement de mot de passe ne vaut plus et compte comme un coffre fermé.
    fn cle(&self, porteur: &str, verrou: Option<&LockInfo>, item: &Item) -> Result<Cle, ErreurCoffre> {
        self.cle_ouverte(porteur, verrou)
            .ok_or_else(|| ErreurCoffre::CoffreFerme {
                porteur: porteur.to_owned(),
                element: item.id.clone(),
            })
    }

    /// Clé ouverte de `porteur` qui ouvre bien `verrou`, s'il y en a une.
    fn cle_ouverte(&self, porteur: &str, verrou: Option<&LockInfo>) -> Option<Cle> {
        self.trousseau
            .cle_de(porteur)
            .zip(verrou)
            .and_then(|(cle, verrou)| chiffrement::verifier_cle_brute(verrou, cle.octets()))
    }

    /// D-032 : une charge arrivée de l'extérieur pour `porteur` doit se déchiffrer avec sa clé
    /// quand son coffre est ouvert (sinon elle deviendrait illisible) ; coffre fermé, elle est
    /// admise telle quelle, faute de pouvoir la vérifier. Coffre ouvert avec une clé que le
    /// verrou n'accepte plus : la charge faite avec cette clé est refusée.
    fn verifier_charge(
        &self,
        item: &Item,
        porteur: &str,
        verrou: Option<&LockInfo>,
        charge: &str,
    ) -> Result<(), ErreurCoffre> {
        if !self.ecrit {
            return Ok(());
        }
        let Some(en_memoire) = self.trousseau.cle_de(porteur) else {
            return Ok(());
        };
        match self.cle_ouverte(porteur, verrou) {
            Some(cle) if decoder_blocs(&cle, charge).is_none() => {
                Err(Self::incoherent(item, Incoherence::Indechiffrable))
            }
            None if decoder_blocs(&en_memoire, charge).is_some() => Err(ErreurCoffre::CoffreFerme {
                porteur: porteur.to_owned(),
                element: item.id.clone(),
            }),
            _ => Ok(()),
        }
    }

    /// Verrou avec lequel la charge d'un élément a été faite : celui d'après l'opération pour un
    /// élément réécrit par elle, celui d'avant pour un élément resté tel quel.
    fn verrou_de_charge(&self, porteur: &str) -> Option<&LockInfo> {
        let apres = self.index.get(porteur).and_then(|item| item.lock.as_ref());
        let avant = self.releve.verrou(porteur);
        if self.ecrit {
            apres.or(avant)
        } else {
            avant.or(apres)
        }
    }

    fn decider(&self, item: &Item) -> Result<Option<Reparation>, ErreurCoffre> {
        let Some(porteur) = porteur_dans(self.index, &item.id) else {
            // Règle 3 : hors coffre.
            if item.encrypted.is_some() {
                return Err(Self::incoherent(item, Incoherence::ChiffreHorsCoffre));
            }
            return Ok(item
                .lock_owner_id
                .is_some()
                .then_some(Reparation::Rattacher(None)));
        };

        // Règle 2 : dans un coffre.
        let verrou_porteur = self.index.get(porteur).and_then(|p| p.lock.as_ref());
        let Some(charge) = item.encrypted.as_deref() else {
            if item.est_dossier() {
                // Un dossier n'a pas de contenu : seul le renvoi est à corriger.
                let juste = item.lock_owner_id.as_deref() == Some(porteur);
                return Ok((!juste).then(|| Reparation::Rattacher(Some(porteur.to_owned()))));
            }
            let cle = self.cle(porteur, verrou_porteur, item)?;
            return Ok(Some(Reparation::Chiffrer {
                porteur: porteur.to_owned(),
                charge: encoder_blocs(&cle, &item.blocks)?,
            }));
        };
        if !item.blocks.is_empty() {
            return Err(Self::incoherent(item, Incoherence::ClairEtChiffre));
        }

        match item.lock_owner_id.as_deref() {
            Some(designe) if designe == porteur => {
                // Règle 4 : chiffré avec l'ancien mot de passe et pas réécrit.
                if !self.ecrit && self.verrous_changes.contains(porteur) {
                    return Err(Self::incoherent(item, Incoherence::VerrouChange));
                }
                self.verifier_charge(item, porteur, verrou_porteur, charge)?;
                Ok(None)
            }
            None => Err(Self::incoherent(item, Incoherence::PorteurInconnu)),
            Some(designe) => {
                // Chiffré pour un autre porteur : rattaché s'il a le même mot de passe, sinon
                // rechiffré (les deux coffres ouverts).
                let Some(verrou_charge) = self.verrou_de_charge(designe) else {
                    return Err(Self::incoherent(item, Incoherence::PorteurInconnu));
                };
                if verrou_porteur.is_some_and(|v| meme_cle(v, verrou_charge)) {
                    self.verifier_charge(item, porteur, verrou_porteur, charge)?;
                    return Ok(Some(Reparation::Rattacher(Some(porteur.to_owned()))));
                }
                let cle_porteur = self.cle(porteur, verrou_porteur, item)?;
                let cle_charge = self.cle(designe, Some(verrou_charge), item)?;
                let blocs = decoder_blocs(&cle_charge, charge)
                    .ok_or_else(|| Self::incoherent(item, Incoherence::Indechiffrable))?;
                Ok(Some(Reparation::Chiffrer {
                    porteur: porteur.to_owned(),
                    charge: encoder_blocs(&cle_porteur, &blocs)?,
                }))
            }
        }
    }
}
