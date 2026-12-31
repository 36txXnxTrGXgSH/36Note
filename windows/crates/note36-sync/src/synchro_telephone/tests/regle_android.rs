//! Ce que fait le téléphone d'une demande `/api/sync/appliquer`, coffres fermés : `calculer` de
//! `SyncApi.kt`, puis `Coffres.verifier` de `Coffres.kt` (règle D-028).

use std::collections::{BTreeMap, BTreeSet};

use note36_core::empreinte::empreinte;
use note36_core::modele::{Item, LockInfo};

type Base = BTreeMap<String, Item>;

/// Statut et raison de chaque élément.
pub(super) type Statuts = BTreeMap<String, (u16, String)>;

fn meme_cle(a: Option<&LockInfo>, b: Option<&LockInfo>) -> bool {
    matches!((a, b), (Some(a), Some(b)) if a.salt == b.salt && a.check == b.check)
}

/// Ancêtres, du plus proche au plus lointain.
fn ancetres<'a>(id: &str, base: &'a Base) -> Vec<&'a Item> {
    let mut liste: Vec<&Item> = Vec::new();
    let mut courant = base.get(id).and_then(|i| i.parent_id.as_ref());
    while let Some(parent) = courant.and_then(|p| base.get(p)) {
        if liste.len() > base.len() {
            break;
        }
        liste.push(parent);
        courant = parent.parent_id.as_ref();
    }
    liste
}

/// `Coffres.verifier`, tous les coffres fermés. `a_jour` : la règle 4 ne compte que les éléments
/// au contenu chiffré ; les versions déjà installées comptent aussi les sous-dossiers.
fn verifier(finale: &Base, avant: &Base, touches: &BTreeSet<String>, a_jour: bool) -> Result<(), String> {
    for id in touches {
        let Some(ancien) = avant.get(id).and_then(|i| i.lock.as_ref()) else {
            continue;
        };
        if meme_cle(finale.get(id).and_then(|i| i.lock.as_ref()), Some(ancien)) {
            continue;
        }
        let oublies: Vec<&str> = (avant.values())
            .filter(|i| i.lock_owner_id.as_ref() == Some(id) && &i.id != id && !touches.contains(&i.id))
            .filter(|i| !a_jour || i.encrypted.is_some())
            .map(|i| i.id.as_str())
            .collect();
        if !oublies.is_empty() {
            return Err(format!(
                "Verrou retiré ou changé alors que des éléments le désignent encore ({})",
                oublies.join(", ")
            ));
        }
    }
    for item in finale.values() {
        let concerne = touches.contains(&item.id)
            || (item.lock_owner_id.as_ref()).is_some_and(|p| touches.contains(p))
            || (ancetres(&item.id, finale)
                .iter()
                .chain(&ancetres(&item.id, avant)))
            .any(|a| touches.contains(&a.id));
        if !concerne {
            continue;
        }
        let porteur = if item.lock.is_some() {
            Some(&item.id)
        } else {
            (ancetres(&item.id, finale).iter())
                .find(|a| a.lock.is_some())
                .map(|a| &a.id)
        };
        let Some(porteur) = porteur else {
            if item.lock_owner_id.is_some() || item.encrypted.is_some() {
                return Err(format!(
                    "Élément protégé hors de tout dossier protégé ({})",
                    item.id
                ));
            }
            continue;
        };
        let conforme = item.lock_owner_id.as_ref() == Some(porteur)
            && item.blocks.is_empty()
            && (item.est_dossier() || item.encrypted.is_some());
        if !conforme {
            return Err(format!(
                "Ouvrez d'abord le dossier protégé {porteur} ({})",
                item.id
            ));
        }
    }
    Ok(())
}

/// L'élément est-il pris dans une boucle de dossiers ?
fn en_boucle(id: &str, base: &Base) -> bool {
    let mut vus = BTreeSet::from([id]);
    let mut courant = base.get(id).and_then(|i| i.parent_id.as_deref());
    while let Some(parent) = courant {
        if !vus.insert(parent) {
            return true;
        }
        courant = base.get(parent).and_then(|i| i.parent_id.as_deref());
    }
    false
}

/// `calculer` : l'état du téléphone après la demande, et la réponse pour chaque élément.
pub(super) fn calculer(
    base: &Base,
    ecrire: &[(Item, Option<String>)],
    supprimer: &[(String, String)],
    a_jour: bool,
) -> (Base, Statuts) {
    let mut statuts = Statuts::new();
    let mut ecrites: Base = Base::new();
    for (item, attendue) in ecrire {
        let actuelle = base.get(&item.id).map(empreinte);
        let refus = if item.title.encode_utf16().count() > 200 {
            Some((400, "Titre invalide"))
        } else if item.lock_owner_id.is_some() && !item.blocks.is_empty() {
            Some((400, "Élément protégé envoyé en clair"))
        } else if actuelle.as_ref() == Some(&empreinte(item)) {
            // Déjà dans cet état : rien n'est écrit.
            statuts.insert(item.id.clone(), (200, String::new()));
            continue;
        } else if &actuelle != attendue {
            Some((409, "Élément modifié sur le téléphone"))
        } else {
            ecrites.insert(item.id.clone(), item.clone());
            None
        };
        let (statut, raison) = refus.unwrap_or((200, ""));
        statuts.insert(item.id.clone(), (statut, raison.to_owned()));
    }
    let mut retires: BTreeSet<String> = BTreeSet::new();
    for (id, attendue) in supprimer {
        let statut = match base.get(id).map(empreinte) {
            Some(actuelle) if &actuelle != attendue => (409, "Élément modifié sur le téléphone".to_owned()),
            Some(_) => {
                retires.insert(id.clone());
                (200, String::new())
            }
            None => (200, String::new()),
        };
        statuts.insert(id.clone(), statut);
    }
    // Dossiers refusés dont le mot de passe changeait : une note rechiffrée avec le nouveau serait
    // illisible ici (1.28 ; les versions d'avant l'acceptaient).
    let nouveau_verrou = |item: &Item| {
        item.lock.is_some()
            && !meme_cle(
                item.lock.as_ref(),
                base.get(&item.id).and_then(|i| i.lock.as_ref()),
            )
    };
    let mut verrous_refuses: BTreeSet<String> = (ecrire.iter().map(|(i, _)| i))
        .filter(|i| !ecrites.contains_key(&i.id) && nouveau_verrou(i))
        .map(|i| i.id.clone())
        .collect();
    let finale = |ecrites: &Base, retires: &BTreeSet<String>| -> Base {
        let mut finale = base.clone();
        finale.retain(|id, _| !retires.contains(id));
        finale.extend(ecrites.clone());
        finale
    };
    loop {
        let etat = finale(&ecrites, &retires);
        let avant = ecrites.len() + retires.len();
        retires.retain(|id| {
            let vide = !etat.values().any(|i| i.parent_id.as_ref() == Some(id));
            if !vide {
                let raison = "Le dossier contient des éléments non supprimés";
                statuts.insert(id.clone(), (409, raison.to_owned()));
            }
            vide
        });
        ecrites.retain(|id, item| {
            let parent = item.parent_id.as_ref();
            let refus = if parent.is_some_and(|p| !etat.contains_key(p)) {
                "Dossier parent absent"
            } else if parent.is_some_and(|p| !etat[p].est_dossier()) {
                "Le parent n'est pas un dossier"
            } else if en_boucle(id, &etat) {
                "Arborescence circulaire"
            } else if a_jour
                && item.encrypted.is_some()
                && (item.lock_owner_id.as_ref()).is_some_and(|p| verrous_refuses.contains(p))
            {
                "Son dossier protégé a changé sur le téléphone"
            } else {
                return true;
            };
            if nouveau_verrou(item) {
                verrous_refuses.insert(id.clone());
            }
            statuts.insert(id.clone(), (409, refus.to_owned()));
            false
        });
        if ecrites.len() + retires.len() == avant {
            break;
        }
    }
    let etat = finale(&ecrites, &retires);
    let touches: BTreeSet<String> = ecrites.keys().chain(&retires).cloned().collect();
    match verifier(&etat, base, &touches, a_jour) {
        Ok(()) => (etat, statuts),
        Err(raison) => {
            for id in touches {
                statuts.insert(id, (409, format!("Opération refusée : {raison}")));
            }
            (base.clone(), statuts)
        }
    }
}
