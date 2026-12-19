//! Correspondance de l'arborescence d'Android avec la vue complète façon OneNote (FR-052,
//! D-009) : portefeuille = dossier racine, section = dossier enfant d'un portefeuille, page =
//! note, sous-page = note dont `meta-pc.json` donne la page mère.
//!
//! - Un dossier **dans une section** devient un **groupe de pages** (repliable, niveaux
//!   suivants imbriqués) ; des notes posées directement dans un portefeuille vont dans une
//!   section automatique « Sans section » ; des notes à la racine, dans un portefeuille
//!   automatique « Non classées ». Rien de tout cela ne modifie les `Item` : c'est une vue.
//! - Ordre des portefeuilles, sections et pages : `Item.position` (le classement manuel
//!   partagé avec Android), puis le titre à la française, puis l'identifiant. Couleur des
//!   onglets : `Item.colorIndex` (partagée).
//! - `meta-pc.json` ne garde que la relation page → page mère ([`faire_sous_page`],
//!   [`promouvoir`] : seul ce fichier est écrit). Trois niveaux au plus, comme OneNote. Une
//!   relation devenue impossible (mère disparue, plus une note, rangée ailleurs) est ignorée à
//!   l'affichage et retirée par [`MetaPc::nettoyer`] : la sous-page redevient une page.
//! - Le dossier des notes rapides est un portefeuille ordinaire.

#[cfg(test)]
mod tests;

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

use crate::donnees_pc::MetaPc;
use crate::magasin::{ErreurMagasin, Magasin};
use crate::modele::Item;
use crate::tableaux::comparer_francais;

/// Titre de la section automatique des notes posées directement dans un portefeuille.
pub const TITRE_SANS_SECTION: &str = "Sans section";
/// Titre du portefeuille automatique des notes de la racine.
pub const TITRE_NON_CLASSEES: &str = "Non classées";
/// Niveaux de pages : page, sous-page, sous-sous-page (OneNote).
pub const NIVEAUX_MAX: usize = 3;

/// L'arborescence de la vue complète.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Arborescence {
    pub portefeuilles: Vec<Portefeuille>,
}

/// Un portefeuille : un dossier racine, ou le portefeuille automatique « Non classées »
/// (`id` à `None`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Portefeuille {
    pub id: Option<String>,
    pub titre: String,
    pub couleur: i32,
    pub sections: Vec<Section>,
}

/// Une section : un dossier enfant d'un portefeuille, ou la section automatique « Sans
/// section » (`id` à `None`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    pub id: Option<String>,
    pub titre: String,
    pub couleur: i32,
    pub entrees: Vec<Entree>,
}

/// Une ligne de la colonne des pages.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entree {
    Page(Page),
    /// Un dossier rangé dans une section (ou dans un groupe).
    Groupe(Groupe),
}

/// Une page et ses sous-pages.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page {
    pub id: String,
    pub titre: String,
    /// 0 pour une page, 1 pour une sous-page, 2 pour une sous-sous-page.
    pub niveau: usize,
    pub sous_pages: Vec<Page>,
}

/// Un groupe de pages : un dossier dans une section.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Groupe {
    pub id: String,
    pub titre: String,
    pub couleur: i32,
    pub entrees: Vec<Entree>,
}

/// Erreurs de [`faire_sous_page`] et [`promouvoir`]. Aucune ne contient de contenu de note.
#[derive(Debug, thiserror::Error)]
pub enum ErreurArborescence {
    #[error("élément introuvable : {id}")]
    Introuvable { id: String },

    /// Seule une note peut être page ou page mère.
    #[error("l'élément {id} n'est pas une page")]
    PasUnePage { id: String },

    /// La page et sa mère doivent être rangées au même endroit (même section ou même groupe).
    #[error("une sous-page doit être dans la même section que sa page mère")]
    AilleursQueLaMere,

    /// La page deviendrait son propre ancêtre.
    #[error("une page ne peut pas devenir la sous-page d'elle-même ou de l'une de ses sous-pages")]
    Cycle,

    /// Plus de trois niveaux.
    #[error("trois niveaux de pages au plus")]
    TropProfond,

    #[error(transparent)]
    Magasin(#[from] ErreurMagasin),
}

/// Ordre d'affichage : `position`, puis titre à la française, puis identifiant.
fn ordre(a: &Item, b: &Item) -> Ordering {
    a.position
        .cmp(&b.position)
        .then_with(|| comparer_francais(&a.title, &b.title))
        .then_with(|| a.id.cmp(&b.id))
}

/// La relation page → mère est-elle possible : deux notes distinctes, rangées au même endroit ?
fn relation_possible(page: &Item, mere: &Item) -> bool {
    page.id != mere.id && page.est_note() && mere.est_note() && page.parent_id == mere.parent_id
}

/// Mères valides : celles de `meta-pc.json` encore possibles, sans cycle, sur trois niveaux au
/// plus (au-delà, la page est rattachée au dernier niveau permis de sa lignée).
fn meres_valides<'a>(par_id: &HashMap<&'a str, &'a Item>, meta: &'a MetaPc) -> HashMap<&'a str, &'a str> {
    let possible: HashMap<&str, &str> = meta
        .pages_meres
        .iter()
        .filter(|(page, mere)| {
            matches!(
                (par_id.get(page.as_str()), par_id.get(mere.as_str())),
                (Some(p), Some(m)) if relation_possible(p, m)
            )
        })
        .map(|(page, mere)| (page.as_str(), mere.as_str()))
        .collect();
    let mut valides = HashMap::new();
    for &page in possible.keys() {
        // Lignée : page, mère, grand-mère… ; un cycle la coupe (la page redevient page).
        let mut lignee = vec![page];
        let mut vus: HashSet<&str> = HashSet::from([page]);
        let mut courant = page;
        let mut cycle = false;
        while let Some(&mere) = possible.get(courant) {
            if !vus.insert(mere) {
                cycle = true;
                break;
            }
            lignee.push(mere);
            courant = mere;
        }
        if cycle {
            continue;
        }
        // lignee = [page, mère, …, racine] : la page est au niveau lignee.len() - 1 ; au-delà
        // du dernier niveau, elle se rattache à l'ancêtre de niveau NIVEAUX_MAX - 2.
        let niveau = lignee.len() - 1;
        let mere = if niveau < NIVEAUX_MAX {
            lignee[1]
        } else {
            lignee[lignee.len() - (NIVEAUX_MAX - 1)]
        };
        valides.insert(page, mere);
    }
    valides
}

impl Arborescence {
    /// Calcule la vue complète de ces éléments avec les sous-pages de `meta`.
    pub fn calculer(items: &[Item], meta: &MetaPc) -> Self {
        let par_id: HashMap<&str, &Item> = items.iter().map(|i| (i.id.as_str(), i)).collect();
        let mut enfants: HashMap<Option<&str>, Vec<&Item>> = HashMap::new();
        for item in items {
            // Un parent introuvable : l'élément est traité comme posé à la racine.
            let parent = item
                .parent_id
                .as_deref()
                .filter(|p| par_id.get(p).is_some_and(|d| d.est_dossier()));
            enfants.entry(parent).or_default().push(item);
        }
        for liste in enfants.values_mut() {
            liste.sort_by(|a, b| ordre(a, b));
        }
        let meres = meres_valides(&par_id, meta);
        let mut filles: HashMap<&str, Vec<&Item>> = HashMap::new();
        for liste in enfants.values() {
            for item in liste {
                if let Some(&mere) = meres.get(item.id.as_str()) {
                    filles.entry(mere).or_default().push(item);
                }
            }
        }
        let vue = Vue {
            enfants: &enfants,
            meres: &meres,
            filles: &filles,
        };

        let racine = enfants.get(&None).map(Vec::as_slice).unwrap_or_default();
        let mut portefeuilles: Vec<Portefeuille> = racine
            .iter()
            .filter(|i| i.est_dossier())
            .map(|dossier| vue.portefeuille(dossier))
            .collect();
        let non_classees = vue.pages(racine);
        if !non_classees.is_empty() {
            portefeuilles.push(Portefeuille {
                id: None,
                titre: TITRE_NON_CLASSEES.to_owned(),
                couleur: 0,
                sections: vec![Section {
                    id: None,
                    titre: TITRE_SANS_SECTION.to_owned(),
                    couleur: 0,
                    entrees: non_classees,
                }],
            });
        }
        Self { portefeuilles }
    }
}

/// Index partagés pendant le calcul.
struct Vue<'a, 'b> {
    enfants: &'b HashMap<Option<&'a str>, Vec<&'a Item>>,
    meres: &'b HashMap<&'a str, &'a str>,
    filles: &'b HashMap<&'a str, Vec<&'a Item>>,
}

impl<'a> Vue<'a, '_> {
    fn enfants_de(&self, id: &'a str) -> &[&'a Item] {
        self.enfants.get(&Some(id)).map(Vec::as_slice).unwrap_or_default()
    }

    fn portefeuille(&self, dossier: &'a Item) -> Portefeuille {
        let contenu = self.enfants_de(&dossier.id);
        let mut sections: Vec<Section> = contenu
            .iter()
            .filter(|i| i.est_dossier())
            .map(|section| Section {
                id: Some(section.id.clone()),
                titre: section.title.clone(),
                couleur: section.color_index,
                entrees: self.entrees(self.enfants_de(&section.id)),
            })
            .collect();
        let sans_section = self.pages(contenu);
        if !sans_section.is_empty() {
            sections.push(Section {
                id: None,
                titre: TITRE_SANS_SECTION.to_owned(),
                couleur: 0,
                entrees: sans_section,
            });
        }
        Portefeuille {
            id: Some(dossier.id.clone()),
            titre: dossier.title.clone(),
            couleur: dossier.color_index,
            sections,
        }
    }

    /// Pages (notes) seules de cette liste, sous-pages rangées sous leur mère.
    fn pages(&self, liste: &[&'a Item]) -> Vec<Entree> {
        liste
            .iter()
            .filter(|i| i.est_note() && !self.meres.contains_key(i.id.as_str()))
            .map(|note| Entree::Page(self.page(note, 0)))
            .collect()
    }

    /// Contenu d'une section ou d'un groupe : pages et groupes, dans l'ordre.
    fn entrees(&self, liste: &[&'a Item]) -> Vec<Entree> {
        liste
            .iter()
            .filter(|i| !self.meres.contains_key(i.id.as_str()))
            .map(|item| {
                if item.est_dossier() {
                    Entree::Groupe(Groupe {
                        id: item.id.clone(),
                        titre: item.title.clone(),
                        couleur: item.color_index,
                        entrees: self.entrees(self.enfants_de(&item.id)),
                    })
                } else {
                    Entree::Page(self.page(item, 0))
                }
            })
            .collect()
    }

    fn page(&self, note: &Item, niveau: usize) -> Page {
        let sous_pages = self
            .filles
            .get(note.id.as_str())
            .map(|filles| filles.iter().map(|f| self.page(f, niveau + 1)).collect())
            .unwrap_or_default();
        Page {
            id: note.id.clone(),
            titre: note.title.clone(),
            niveau,
            sous_pages,
        }
    }
}

// ---------------------------------------------------------------- sous-pages

/// Niveau d'une page d'après les relations de `meta` (0 = page).
fn niveau(page: &str, meta: &MetaPc) -> usize {
    let mut niveau = 0;
    let mut courant = page;
    let mut vus = HashSet::from([page]);
    while let Some(mere) = meta.pages_meres.get(courant) {
        if !vus.insert(mere) {
            break;
        }
        niveau += 1;
        courant = mere;
    }
    niveau
}

/// Profondeur des sous-pages sous `page` (0 si elle n'en a pas).
fn profondeur_dessous(page: &str, meta: &MetaPc, garde: usize) -> usize {
    if garde == 0 {
        return 0;
    }
    meta.pages_meres
        .iter()
        .filter(|(_, mere)| mere.as_str() == page)
        .map(|(fille, _)| 1 + profondeur_dessous(fille, meta, garde - 1))
        .max()
        .unwrap_or(0)
}

/// Fait de `page` une sous-page de `mere` ; seul `meta-pc.json` est écrit. Les deux doivent être
/// des notes rangées au même endroit ; trois niveaux au plus, sous-pages de `page` comprises.
pub fn faire_sous_page(magasin: &Magasin, page: &str, mere: &str) -> Result<(), ErreurArborescence> {
    let ((), _) = magasin.modifier_fichier(|meta: &mut MetaPc| {
        let items = magasin.lire()?;
        relier(meta, &items, page, mere)
    })?;
    Ok(())
}

/// Pose dans `meta` la relation `page` → `mere` d'après `items` (contrôles de
/// [`faire_sous_page`] : deux notes au même endroit, pas de cycle, trois niveaux au plus).
pub(crate) fn relier(
    meta: &mut MetaPc,
    items: &[Item],
    page: &str,
    mere: &str,
) -> Result<(), ErreurArborescence> {
    let trouver = |id: &str| {
        items
            .iter()
            .find(|i| i.id == id)
            .ok_or_else(|| ErreurArborescence::Introuvable { id: id.to_owned() })
    };
    let (p, m) = (trouver(page)?, trouver(mere)?);
    for item in [p, m] {
        if !item.est_note() {
            return Err(ErreurArborescence::PasUnePage { id: item.id.clone() });
        }
    }
    if p.parent_id != m.parent_id {
        return Err(ErreurArborescence::AilleursQueLaMere);
    }
    // Les relations encore possibles seulement (une ancienne, impossible, ne compte pas).
    meta.nettoyer(items);
    let mut ancetre = Some(mere);
    let mut vus = HashSet::new();
    while let Some(a) = ancetre {
        if a == page {
            return Err(ErreurArborescence::Cycle);
        }
        if !vus.insert(a) {
            break;
        }
        ancetre = meta.pages_meres.get(a).map(String::as_str);
    }
    if niveau(mere, meta) + 1 + profondeur_dessous(page, meta, NIVEAUX_MAX) >= NIVEAUX_MAX {
        return Err(ErreurArborescence::TropProfond);
    }
    meta.pages_meres.insert(page.to_owned(), mere.to_owned());
    Ok(())
}

/// Redonne à `page` le rang de page (ses propres sous-pages la suivent) ; seul
/// `meta-pc.json` est écrit. Rend `false` si elle était déjà une page.
pub fn promouvoir(magasin: &Magasin, page: &str) -> Result<bool, ErreurArborescence> {
    let (retiree, _) = magasin.modifier_fichier(|meta: &mut MetaPc| {
        Ok::<_, ErreurArborescence>(meta.pages_meres.remove(page).is_some())
    })?;
    Ok(retiree)
}

impl MetaPc {
    /// Oublie tout ce que `meta-pc.json` sait de ces éléments (D-024 : un élément restauré de
    /// la corbeille retrouve des métadonnées par défaut) : leurs relations de page mère, dans
    /// les deux sens, et leurs places dans les ordres. Rend le nombre d'entrées retirées.
    pub fn oublier<I, S>(&mut self, ids: I) -> usize
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let ids: HashSet<String> = ids.into_iter().map(|id| id.as_ref().to_owned()).collect();
        let avant = self.pages_meres.len();
        self.pages_meres
            .retain(|page, mere| !ids.contains(page) && !ids.contains(mere));
        let mut retires = avant - self.pages_meres.len();
        for ordre in [&mut self.ordre_sections, &mut self.ordre_pages] {
            ordre.retain(|parent, enfants| {
                if ids.contains(parent) {
                    retires += 1 + enfants.len();
                    return false;
                }
                let avant = enfants.len();
                enfants.retain(|id| !ids.contains(id));
                retires += avant - enfants.len();
                !enfants.is_empty()
            });
        }
        retires
    }
}
