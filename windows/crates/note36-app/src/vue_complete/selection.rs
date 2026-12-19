//! Logique sans interface de la vue complète : clés de mémoire, choix du portefeuille, de la
//! section et de la page ouverts, voisinage des pages, tri des pages (FR-056), dates relatives.

use std::cmp::Ordering;
use std::collections::HashMap;

use note36_core::arborescence::{Arborescence, Entree, Page, Portefeuille, Section};
use note36_core::dates::{DateLocale, Fuseau};
use note36_core::donnees_pc::{CLE_NON_CLASSEES, MemoireVueComplete, TriPages};
use note36_core::modele::Item;
use note36_core::tableaux::comparer_francais;

/// Clé d'un portefeuille dans [`MemoireVueComplete`] : l'id de son dossier, ou
/// [`CLE_NON_CLASSEES`] pour le portefeuille automatique.
pub fn cle_portefeuille(p: &Portefeuille) -> String {
    p.id.clone().unwrap_or_else(|| CLE_NON_CLASSEES.to_owned())
}

/// Clé d'une section : l'id de son dossier, ou chaîne vide pour « Sans section ».
pub fn cle_section(s: &Section) -> String {
    s.id.clone().unwrap_or_default()
}

/// Dossier où ranger une nouvelle page de la section : la section elle-même, ou son
/// portefeuille pour « Sans section », ou la racine pour « Non classées ».
pub fn parent_des_pages(p: &Portefeuille, s: &Section) -> Option<String> {
    s.id.clone().or_else(|| p.id.clone())
}

/// Ce qui est ouvert : indices du portefeuille et de la section, id de la page.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Choix {
    pub portefeuille: Option<usize>,
    pub section: Option<usize>,
    pub page: Option<String>,
}

/// Le portefeuille, la section et la page à ouvrir d'après la mémoire ; ce qui a disparu est
/// remplacé par le premier élément disponible.
pub fn choisir(arbo: &Arborescence, memoire: &MemoireVueComplete) -> Choix {
    let Some(ip) = memoire
        .portefeuille
        .as_deref()
        .and_then(|cle| arbo.portefeuilles.iter().position(|p| cle_portefeuille(p) == cle))
        .or(if arbo.portefeuilles.is_empty() {
            None
        } else {
            Some(0)
        })
    else {
        return Choix::default();
    };
    let p = &arbo.portefeuilles[ip];
    let cle_p = cle_portefeuille(p);
    let section = memoire
        .sections
        .get(&cle_p)
        .and_then(|cle| p.sections.iter().position(|s| &cle_section(s) == cle))
        .or(if p.sections.is_empty() { None } else { Some(0) });
    let page = section.and_then(|is| {
        let s = &p.sections[is];
        memoire
            .pages
            .get(&cle_p)
            .filter(|id| contient_page(&s.entrees, id))
            .cloned()
            .or_else(|| premiere_page(&s.entrees).map(|page| page.id.clone()))
    });
    Choix {
        portefeuille: Some(ip),
        section,
        page,
    }
}

/// Toutes les pages (sous-pages et pages des groupes comprises), dans l'ordre d'affichage.
pub fn pages_a_plat(entrees: &[Entree]) -> Vec<&Page> {
    fn page<'a>(p: &'a Page, sortie: &mut Vec<&'a Page>) {
        sortie.push(p);
        for sous in &p.sous_pages {
            page(sous, sortie);
        }
    }
    fn liste<'a>(entrees: &'a [Entree], sortie: &mut Vec<&'a Page>) {
        for e in entrees {
            match e {
                Entree::Page(p) => page(p, sortie),
                Entree::Groupe(g) => liste(&g.entrees, sortie),
            }
        }
    }
    let mut sortie = Vec::new();
    liste(entrees, &mut sortie);
    sortie
}

/// Comparaison de deux éléments donnés par (id, titre).
type Comparaison<'a> = dyn Fn((&str, &str), (&str, &str)) -> Ordering + 'a;

/// Trie les entrées d'une section (et, à chaque niveau, les sous-pages et le contenu des
/// groupes) : épinglées en tête, puis selon `tri` ; à égalité, l'ordre de l'arborescence
/// (manuel : `Item.position`) est gardé (tri stable).
pub fn trier(entrees: &mut [Entree], tri: TriPages, items: &[Item], index: &HashMap<String, usize>) {
    let item = |id: &str| index.get(id).and_then(|&i| items.get(i));
    let comparer = |(ida, ta): (&str, &str), (idb, tb): (&str, &str)| -> Ordering {
        let (a, b) = (item(ida), item(idb));
        let epingle = |i: Option<&Item>| i.is_some_and(|i| i.pinned);
        epingle(b).cmp(&epingle(a)).then_with(|| match tri {
            TriPages::Manuel => Ordering::Equal,
            TriPages::Alphabetique => comparer_francais(ta, tb),
            TriPages::Recent => {
                let activite = |i: Option<&Item>| i.map_or(i64::MIN, Item::derniere_activite);
                activite(b).cmp(&activite(a))
            }
        })
    };
    fn cle(e: &Entree) -> (&str, &str) {
        match e {
            Entree::Page(p) => (&p.id, &p.titre),
            Entree::Groupe(g) => (&g.id, &g.titre),
        }
    }
    fn sous_pages(pages: &mut [Page], comparer: &Comparaison) {
        pages.sort_by(|a, b| comparer((&a.id, &a.titre), (&b.id, &b.titre)));
        for p in pages {
            sous_pages(&mut p.sous_pages, comparer);
        }
    }
    entrees.sort_by(|a, b| comparer(cle(a), cle(b)));
    for e in entrees {
        match e {
            Entree::Page(p) => sous_pages(&mut p.sous_pages, &comparer),
            Entree::Groupe(g) => trier(&mut g.entrees, tri, items, index),
        }
    }
}

/// Tri retenu pour la section de clé `cle` (absent : manuel).
pub fn tri_de(memoire: &MemoireVueComplete, cle: &str) -> TriPages {
    memoire
        .tris
        .get(cle)
        .map(|nom| TriPages::depuis(nom))
        .unwrap_or_default()
}

/// La page `id` est-elle dans ces entrées (à toute profondeur) ?
pub fn contient_page(entrees: &[Entree], id: &str) -> bool {
    pages_a_plat(entrees).iter().any(|p| p.id == id)
}

/// Première page affichée.
pub fn premiere_page(entrees: &[Entree]) -> Option<&Page> {
    pages_a_plat(entrees).into_iter().next()
}

/// Page juste au-dessus de `id` parmi ses sœurs (même mère, même dossier) : celle dont elle
/// deviendrait la sous-page (Tab).
pub fn soeur_precedente<'a>(entrees: &'a [Entree], id: &str) -> Option<&'a Page> {
    fn dans_pages<'a>(soeurs: &[&'a Page], id: &str) -> Option<Option<&'a Page>> {
        if let Some(i) = soeurs.iter().position(|p| p.id == id) {
            return Some(i.checked_sub(1).map(|j| soeurs[j]));
        }
        soeurs.iter().find_map(|p| {
            let sous: Vec<&Page> = p.sous_pages.iter().collect();
            dans_pages(&sous, id)
        })
    }
    fn dans_entrees<'a>(entrees: &'a [Entree], id: &str) -> Option<Option<&'a Page>> {
        let soeurs: Vec<&Page> = entrees
            .iter()
            .filter_map(|e| match e {
                Entree::Page(p) => Some(p),
                Entree::Groupe(_) => None,
            })
            .collect();
        dans_pages(&soeurs, id).or_else(|| {
            entrees.iter().find_map(|e| match e {
                Entree::Groupe(g) => dans_entrees(&g.entrees, id),
                Entree::Page(_) => None,
            })
        })
    }
    dans_entrees(entrees, id).flatten()
}

/// Ids des sœurs de `id` (lui compris), dans l'ordre d'affichage : la liste à réordonner quand
/// on la glisse.
pub fn soeurs(entrees: &[Entree], id: &str) -> Option<Vec<String>> {
    fn dans_pages(soeurs: &[&Page], id: &str) -> Option<Vec<String>> {
        if soeurs.iter().any(|p| p.id == id) {
            return Some(soeurs.iter().map(|p| p.id.clone()).collect());
        }
        soeurs.iter().find_map(|p| {
            let sous: Vec<&Page> = p.sous_pages.iter().collect();
            dans_pages(&sous, id)
        })
    }
    fn dans_entrees(entrees: &[Entree], id: &str) -> Option<Vec<String>> {
        let pages: Vec<&Page> = entrees
            .iter()
            .filter_map(|e| match e {
                Entree::Page(p) => Some(p),
                Entree::Groupe(_) => None,
            })
            .collect();
        dans_pages(&pages, id).or_else(|| {
            entrees.iter().find_map(|e| match e {
                Entree::Groupe(g) => dans_entrees(&g.entrees, id),
                Entree::Page(_) => None,
            })
        })
    }
    dans_entrees(entrees, id)
}

/// Nouvel ordre de `ordre` quand `deplace` est déposé à la place de `cible` (avant elle s'il
/// venait d'en dessous, après elle s'il venait d'au-dessus) ; `None` si rien ne change.
pub fn reordonner(ordre: &[String], deplace: &str, cible: &str) -> Option<Vec<String>> {
    let de = ordre.iter().position(|id| id == deplace)?;
    let vers = ordre.iter().position(|id| id == cible)?;
    if de == vers {
        return None;
    }
    let mut nouveau = ordre.to_vec();
    let element = nouveau.remove(de);
    nouveau.insert(vers, element);
    Some(nouveau)
}

const JOURS: [&str; 7] = [
    "Lundi", "Mardi", "Mercredi", "Jeudi", "Vendredi", "Samedi", "Dimanche",
];
const MS_PAR_JOUR: i64 = 86_400_000;

/// Date d'une page dans la colonne des pages : « Aujourd'hui 09:42 », « Hier », le nom du jour
/// dans la semaine écoulée, sinon `jj/mm/aaaa` (et toujours la date pour un instant à venir).
pub fn date_relative(instant_ms: i64, maintenant_ms: i64, fuseau: Fuseau) -> String {
    let jour_local = |ms: i64| (ms + fuseau.decalage_ms(ms)).div_euclid(MS_PAR_JOUR);
    let (jour, aujourd_hui) = (jour_local(instant_ms), jour_local(maintenant_ms));
    let d = DateLocale::depuis_epoch_ms(instant_ms, fuseau);
    match aujourd_hui - jour {
        0 => format!("Aujourd’hui {:02}:{:02}", d.heure, d.minute),
        1 => "Hier".to_owned(),
        // Le 1970-01-01 était un jeudi (indice 3 en partant du lundi).
        2..=6 => JOURS[usize::try_from((jour + 3).rem_euclid(7)).unwrap_or(0)].to_owned(),
        _ => format!("{:02}/{:02}/{:04}", d.jour, d.mois, d.annee),
    }
}
