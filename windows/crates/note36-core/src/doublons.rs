//! Notes et dossiers en double : ceux que deux appareils ont créés chacun de leur côté, avec le
//! même nom au même endroit, donc sous deux identifiants. Pour la synchronisation, ce sont deux
//! éléments étrangers : sans ce rapprochement, chacun est copié chez l'autre et tout se retrouve
//! deux fois.
//!
//! Ici, les règles qui les reconnaissent et les écritures sur ce PC ; le choix entre deux notes et
//! ce qui part vers l'autre appareil relèvent de `note36-sync`.
//!
//! Mêmes règles que l'import d'une sauvegarde (`echange::fusion`) : même dossier, même nom, bords et
//! casse ignorés. Deux dossiers protégés ne sont jamais rapprochés : ils n'ont pas la même clé.
//!
//! Ce PC prend l'identifiant de l'autre côté : les deux versions deviennent celles d'un même élément,
//! et la synchronisation les traite comme n'importe quelle autre.

#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, HashMap, HashSet};

use crate::coffres::{self, Releve};
use crate::corbeille::{Corbeille, Entree, ErreurCorbeille, Origine};
use crate::donnees_pc::{Config, MetaPc};
use crate::empreinte::empreinte;
use crate::fusion::tout_y_est;
use crate::images;
use crate::magasin::{ErreurMagasin, Magasin, maintenant_ms};
use crate::modele::{Block, Item, longueur_utf16};
use crate::operations::{
    ErreurOperation, Operations, TITRE_DOSSIER_PAR_DEFAUT, TITRE_MAX, TITRE_NOTE_PAR_DEFAUT, verifier_bornes,
};
use crate::suppressions;

/// Nom sous lequel deux éléments se ressemblent : bords et casse ignorés.
pub fn nom_compare(titre: &str) -> String {
    titre.trim().to_lowercase()
}

/// Un titre vide, ou donné d'office, ne dit pas que deux éléments sont le même.
pub fn nom_parlant(titre: &str) -> bool {
    let nom = nom_compare(titre);
    !nom.is_empty()
        && [TITRE_NOTE_PAR_DEFAUT, TITRE_DOSSIER_PAR_DEFAUT, "Sans titre"]
            .iter()
            .all(|defaut| nom != nom_compare(defaut))
}

/// Mêmes blocs, à leurs identifiants près : ils ne se voient pas.
pub(crate) fn memes_blocs(a: &[Block], b: &[Block]) -> bool {
    let sans_id = |bloc: &Block| Block {
        id: String::new(),
        ..bloc.clone()
    };
    a.len() == b.len() && (a.iter().zip(b)).all(|(x, y)| sans_id(x) == sans_id(y))
}

/// Même contenu en clair, et même échéance : une note permanente n'est jamais prise pour son double
/// temporaire.
pub fn meme_contenu(a: &Item, b: &Item) -> bool {
    a.encrypted.is_none()
        && b.encrypted.is_none()
        && a.expires_at == b.expires_at
        && memes_blocs(&a.blocks, &b.blocks)
}

/// Deux notes de même nom au même endroit, présentes toutes les deux sur ce PC.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Paire {
    /// La plus ancienne, proposée d'abord.
    pub premiere: String,
    pub seconde: String,
    /// Leurs empreintes, dans cet ordre.
    pub empreintes: (String, String),
}

/// Ce que l'utilisateur garde de deux notes en double sur ce PC.
#[derive(Debug, Clone, PartialEq)]
pub enum ChoixDouble {
    GarderPremiere,
    GarderSeconde,
    GarderLesDeux,
    Fusion { titre: String, blocs: Vec<Block> },
}

/// Notes déjà en double dans `items`, une paire par nom et par dossier (par page mère pour une
/// sous-page) : à partir de trois, la suivante se présente une fois la première tranchée. Ne sont pas
/// concernées : les notes protégées ou temporaires, celles qui ont des sous-pages, et les titres qui
/// ne disent rien, sauf contenu identique et non vide.
pub fn deja_en_double(items: &[Item], meta: &MetaPc) -> Vec<Paire> {
    let meres: HashSet<&str> = (items.iter())
        .filter_map(|i| i.parent_id.as_deref())
        .chain(meta.pages_meres.values().map(String::as_str))
        .collect();
    let mut groupes: BTreeMap<_, Vec<&Item>> = BTreeMap::new();
    for item in items {
        if item.est_note()
            && !item.est_protege()
            && item.expires_at.is_none()
            && !meres.contains(item.id.as_str())
        {
            let place = (item.parent_id.as_deref(), meta.pages_meres.get(&item.id));
            let cle = (place, nom_compare(&item.title));
            groupes.entry(cle).or_default().push(item);
        }
    }
    let mut paires = Vec::new();
    for notes in groupes.values_mut() {
        notes.sort_by_key(|i| (i.created_at, i.id.as_str()));
        let mut a_deux = (0..notes.len()).flat_map(|i| (i + 1..notes.len()).map(move |j| (i, j)));
        let identiques = a_deux
            .clone()
            .find(|(i, j)| !notes[*i].blocks.is_empty() && meme_contenu(notes[*i], notes[*j]));
        let choisie = identiques.or_else(|| a_deux.next().filter(|_| nom_parlant(&notes[0].title)));
        if let Some((i, j)) = choisie {
            paires.push(Paire {
                premiere: notes[i].id.clone(),
                seconde: notes[j].id.clone(),
                empreintes: (empreinte(notes[i]), empreinte(notes[j])),
            });
        }
    }
    paires
}

/// Un élément d'ici et son double de l'autre côté, sous deux identifiants.
#[derive(Debug, Clone, PartialEq)]
pub struct Reunion {
    /// Identifiant sur ce PC.
    pub ici: String,
    /// Empreinte de la version de ce PC qui a été comparée.
    pub empreinte: String,
    /// Ce qui prend sa place : un dossier ou une note de même contenu, tels que l'autre côté les
    /// a ; sinon la note d'ici sous l'identifiant de l'autre, les deux versions restant à comparer.
    pub la_bas: Item,
}

/// Même nom au même endroit, de quoi être le même élément ?
fn rapprochables(ici: &Item, la_bas: &Item) -> bool {
    ici.genre == la_bas.genre
        && nom_compare(&ici.title) == nom_compare(&la_bas.title)
        // Rien qui porte un mot de passe ; dans un dossier protégé, seulement si c'est le même.
        && ici.lock.is_none()
        && la_bas.lock.is_none()
        && ici.lock_owner_id == la_bas.lock_owner_id
}

/// Les éléments que ce PC et l'autre côté ont créés chacun de leur côté et qui sont le même : même
/// nom dans le même dossier. `locaux` : ceux du PC ; `neufs_ici` et `neufs_la_bas` : ceux que
/// l'autre côté n'a jamais eus. Les parents d'abord. Une note ne sert qu'une fois ; à plusieurs du
/// même nom, les identiques ensemble, puis les plus proches par leur date.
///
/// Un titre vide ou donné d'office ne rapproche que deux notes identiques et non vides. Une note
/// temporaire n'est jamais prise pour une note qui reste.
pub fn rapprocher(locaux: &[Item], neufs_ici: &HashSet<&str>, neufs_la_bas: &[&Item]) -> Vec<Reunion> {
    let mut enfants: HashMap<Option<&str>, Vec<&Item>> = HashMap::new();
    for item in locaux.iter().filter(|i| neufs_ici.contains(i.id.as_str())) {
        enfants.entry(item.parent_id.as_deref()).or_default().push(item);
    }
    let mut groupes: HashMap<Option<&str>, Vec<&Item>> = HashMap::new();
    for item in neufs_la_bas {
        groupes.entry(item.parent_id.as_deref()).or_default().push(item);
    }
    let sont_neufs: HashSet<&str> = neufs_la_bas.iter().map(|i| i.id.as_str()).collect();
    // Dossiers communs d'abord ; un dossier neuf de là-bas vient quand le sien d'ici est trouvé.
    let mut a_voir: Vec<(Option<&str>, Option<&str>)> = groupes
        .keys()
        .filter(|p| p.is_none_or(|p| !sont_neufs.contains(p)))
        .map(|p| (*p, *p))
        .collect();
    a_voir.sort_unstable();
    let mut reunions = Vec::new();
    let mut rang = 0;
    while let Some(&(parent_ici, parent_la_bas)) = a_voir.get(rang) {
        rang += 1;
        let (Some(ici), Some(la_bas)) = (enfants.get(&parent_ici), groupes.get(&parent_la_bas)) else {
            continue;
        };
        let mut pris: HashSet<&str> = HashSet::new();
        let mut paires: Vec<(&Item, &Item, bool)> = Vec::new();
        for identiques in [true, false] {
            for autre in la_bas {
                let compare = |i: &&&Item| {
                    rapprochables(i, autre)
                        && if autre.est_dossier() {
                            nom_parlant(&autre.title) && !identiques
                        } else if identiques {
                            meme_contenu(i, autre) && (nom_parlant(&i.title) || !i.blocks.is_empty())
                        } else {
                            nom_parlant(&i.title) && i.expires_at.is_some() == autre.expires_at.is_some()
                        }
                };
                if pris.contains(autre.id.as_str()) {
                    continue;
                }
                let choisi = (ici.iter())
                    .filter(|i| !pris.contains(i.id.as_str()))
                    .filter(compare)
                    .min_by_key(|i| (i.updated_at.abs_diff(autre.updated_at), i.id.as_str()));
                if let Some(i) = choisi {
                    pris.insert(&i.id);
                    pris.insert(&autre.id);
                    paires.push((i, autre, identiques));
                }
            }
        }
        for (i, autre, identiques) in paires {
            if autre.est_dossier() {
                a_voir.push((Some(&i.id), Some(&autre.id)));
            }
            reunions.push(Reunion {
                ici: i.id.clone(),
                empreinte: empreinte(i),
                la_bas: if autre.est_dossier() || identiques {
                    autre.clone()
                } else {
                    Item {
                        id: autre.id.clone(),
                        parent_id: autre.parent_id.clone(),
                        ..i.clone()
                    }
                },
            });
        }
    }
    reunions
}

/// Applique `reunions` (les parents d'abord) à `items` ; rend l'ancien et le nouvel identifiant de
/// chacune. Un élément changé, renommé, déplacé, protégé ou disparu depuis la comparaison est laissé.
pub fn reunir_dans(items: &mut [Item], reunions: &[Reunion]) -> HashMap<String, String> {
    let mut index: HashMap<String, usize> = (items.iter().enumerate())
        .map(|(n, i)| (i.id.clone(), n))
        .collect();
    let mut faites: HashMap<String, String> = HashMap::new();
    let mut anciens: HashMap<String, String> = HashMap::new();
    for r in reunions {
        let Some(&rang) = index.get(&r.ici) else { continue };
        let (ici, la_bas) = (&items[rang], &r.la_bas);
        // Son dossier a pu être réuni juste avant : il a changé de dossier, rien d'autre.
        let compare = Item {
            parent_id: (ici.parent_id.as_ref()).map(|p| anciens.get(p).unwrap_or(p).clone()),
            ..ici.clone()
        };
        let changee = ici.est_note() && empreinte(&compare) != r.empreinte;
        if changee
            || ici.parent_id != la_bas.parent_id
            || !rapprochables(ici, la_bas)
            || index.contains_key(&la_bas.id)
        {
            continue;
        }
        items[rang] = la_bas.clone();
        for item in items
            .iter_mut()
            .filter(|i| i.parent_id.as_deref() == Some(&r.ici))
        {
            item.parent_id = Some(la_bas.id.clone());
        }
        index.remove(&r.ici);
        index.insert(la_bas.id.clone(), rang);
        faites.insert(r.ici.clone(), la_bas.id.clone());
        anciens.insert(la_bas.id.clone(), r.ici.clone());
    }
    faites
}

impl Operations<'_> {
    /// [`reunir_dans`] sur les notes de ce PC, en une transaction : le contenu ne change pas, seuls
    /// les identifiants (et le dossier de ce que contenait un dossier réuni). Rend ceux d'ici qui
    /// l'ont été.
    pub fn reunir(&self, reunions: &[Reunion]) -> Result<Vec<String>, ErreurOperation> {
        let base = self.magasin.lire()?;
        if reunions.iter().all(|r| base.iter().all(|i| i.id != r.ici)) {
            return Ok(Vec::new());
        }
        let emplacement = self.magasin.emplacement();
        let faites = self.magasin.modifier(|base| {
            let releve = Releve::de(base);
            let faites = reunir_dans(base, reunions);
            if faites.is_empty() {
                return Ok(faites);
            }
            coffres::faire_respecter(&releve, &mut base[..], faites.values(), self.trousseau)?;
            // Un autre PC ou un dossier partagé qui connaît l'ancien identifiant ne doit pas le rendre.
            suppressions::noter_sous_verrou(
                emplacement,
                faites.keys(),
                suppressions::ORIGINE_SYNCHRO,
                maintenant_ms(),
            )?;
            // Avant les notes : si l'un de ces fichiers ne s'écrit pas, rien n'est réuni, et la
            // synchronisation suivante recommence.
            suivre_sous_verrou(self.magasin, &faites)?;
            // Avant que l'écriture ne se voie : un onglet ouvert suit sa note au lieu de se fermer.
            self.magasin.noter_reunis(&faites);
            Ok::<_, ErreurOperation>(faites)
        })?;
        self.trousseau.oublier(faites.keys());
        Ok(faites.into_keys().collect())
    }

    /// Règle deux notes déjà en double sur ce PC. L'écartée va à la corbeille ; une fusion est écrite
    /// dans la première, dont la version d'avant y va aussi si elle perd quelque chose. « Garder les
    /// deux » donne à la seconde un nom à elle : la question ne revient pas. Rend `false`, sans rien
    /// changer, si l'une des deux a changé depuis `paire` ou si la fusion est trop longue pour une note.
    pub fn trancher_double(&self, paire: &Paire, choix: &ChoixDouble) -> Result<bool, ErreurCorbeille> {
        let telle_quelle = |id: &str, attendue: &str| {
            let base = self.magasin.lire()?;
            let item = base
                .iter()
                .find(|i| i.id == id && empreinte(i) == attendue)
                .cloned();
            Ok::<_, ErreurCorbeille>(item)
        };
        let (Some(premiere), Some(seconde)) = (
            telle_quelle(&paire.premiere, &paire.empreintes.0)?,
            telle_quelle(&paire.seconde, &paire.empreintes.1)?,
        ) else {
            return Ok(false);
        };
        let ecarter = |item: &Item| {
            let attendue = empreinte(item);
            let condition = |concernes: &[&Item]| concernes.len() == 1 && empreinte(concernes[0]) == attendue;
            Ok::<_, ErreurCorbeille>(
                self.supprimer_si(&item.id, Origine::Application, &condition)?
                    .is_some(),
            )
        };
        match choix {
            ChoixDouble::GarderPremiere => ecarter(&seconde),
            ChoixDouble::GarderSeconde => ecarter(&premiere),
            ChoixDouble::GarderLesDeux => self.reecrire(&seconde, |base, item| {
                item.title = nom_de_la_seconde(base, item);
            }),
            ChoixDouble::Fusion { blocs, .. } if verifier_bornes(blocs).is_err() => Ok(false),
            ChoixDouble::Fusion { titre, blocs } => {
                if !tout_y_est(&premiere, titre, blocs) {
                    self.mettre_de_cote(&premiere, None, Origine::Application)?;
                }
                let ecrite = self.reecrire(&premiere, |_, item| {
                    item.title.clone_from(titre);
                    item.image_ids = images::referencees(blocs);
                    item.blocks.clone_from(blocs);
                })?;
                Ok(ecrite && ecarter(&seconde)?)
            }
        }
    }

    /// Réécrit une note en clair si elle est encore telle que `avant`.
    fn reecrire(
        &self,
        avant: &Item,
        changer: impl FnOnce(&[Item], &mut Item),
    ) -> Result<bool, ErreurCorbeille> {
        self.magasin.modifier(|base| {
            let Some(rang) = base.iter().position(|i| i == avant) else {
                return Ok(false);
            };
            let mut item = avant.clone();
            changer(base, &mut item);
            item.updated_at = maintenant_ms().max(avant.updated_at + 1);
            base[rang] = item;
            Ok(true)
        })
    }
}

/// Le nom que « Garder les deux » donne à la seconde de deux notes en double : « Titre (2) », « (3) »…
pub fn nom_de_la_seconde(base: &[Item], seconde: &Item) -> String {
    nom_libre(base, seconde, |n| format!(" ({})", n + 1))
}

/// Le titre d'`item` suivi du premier `suffixe` (1, 2…) qui n'est pas pris dans son dossier. Le titre
/// est raccourci au besoin : le téléphone en refuse un de plus de [`TITRE_MAX`] unités.
pub fn nom_libre(base: &[Item], item: &Item, suffixe: impl Fn(usize) -> String) -> String {
    let titre = match item.title.trim() {
        "" => "Sans titre",
        titre => titre,
    };
    let pris: HashSet<String> = (base.iter())
        .filter(|i| i.parent_id == item.parent_id && i.id != item.id)
        .map(|i| nom_compare(&i.title))
        .collect();
    let nom = |n| {
        let suffixe = suffixe(n);
        let mut place = TITRE_MAX.saturating_sub(longueur_utf16(&suffixe));
        let debut: String = (titre.chars())
            .take_while(|c| {
                let tient = c.len_utf16() <= place;
                place = place.saturating_sub(c.len_utf16());
                tient
            })
            .collect();
        format!("{debut}{suffixe}")
    };
    // Un nom de plus que ceux qui sont pris : l'un d'eux est libre.
    (1..=pris.len())
        .map(nom)
        .find(|nom| !pris.contains(&nom_compare(nom)))
        .unwrap_or_else(|| nom(pris.len() + 1))
}

/// Les autres fichiers suivent un changement d'identifiant : sinon le dossier des notes rapides,
/// l'ordre des pages, les sous-pages et le dossier d'où vient une note de la corbeille seraient perdus.
fn suivre_sous_verrou(magasin: &Magasin, faites: &HashMap<String, String>) -> Result<(), ErreurMagasin> {
    let nouveau = |id: &mut String| {
        if let Some(n) = faites.get(id.as_str()) {
            id.clone_from(n);
        }
    };
    let cles = |carte: &mut BTreeMap<String, Vec<String>>| {
        for (mut cle, mut ids) in std::mem::take(carte) {
            nouveau(&mut cle);
            ids.iter_mut().for_each(nouveau);
            let deja = carte.entry(cle).or_default();
            for id in ids {
                if !deja.contains(&id) {
                    deja.push(id);
                }
            }
        }
    };
    magasin.modifier_fichier_sous_verrou(|meta: &mut MetaPc| {
        meta.pages_meres = std::mem::take(&mut meta.pages_meres)
            .into_iter()
            .map(|(mut page, mut mere)| {
                nouveau(&mut page);
                nouveau(&mut mere);
                (page, mere)
            })
            .filter(|(page, mere)| page != mere)
            .collect();
        cles(&mut meta.ordre_sections);
        cles(&mut meta.ordre_pages);
        Ok::<_, ErreurMagasin>(())
    })?;
    let citee = |e: &Entree| (e.parent_id_origine.iter()).any(|p| faites.contains_key(p));
    if (magasin.lire_fichier_sans_attendre()).is_none_or(|c: Corbeille| c.entrees.iter().any(citee)) {
        magasin.modifier_fichier_sous_verrou(|corbeille: &mut Corbeille| {
            for entree in &mut corbeille.entrees {
                entree.parent_id_origine.iter_mut().for_each(nouveau);
            }
            Ok::<_, ErreurMagasin>(())
        })?;
    }
    magasin.modifier_fichier_sous_verrou(|config: &mut Config| {
        config.dossier_rapide_id.iter_mut().for_each(nouveau);
        config.onglets_ouverts.iter_mut().for_each(nouveau);
        config.onglet_actif.iter_mut().for_each(nouveau);
        config.vue_complete.suivre(&nouveau);
        Ok::<_, ErreurMagasin>(())
    })?;
    Ok(())
}
