//! Recherche dans les notes, commune à l'outil MCP `rechercher`, à la liste des notes rapides et
//! à la vue complète (FR-012).
//!
//! - Insensible à la casse et aux accents : « ecole » trouve « École », « OEUF » trouve « œuf »
//!   (repli maison de `tableaux`, D-013 : pas d'ICU ni d'`unicode-normalization` ; les accents
//!   combinants d'un texte décomposé sont ignorés aussi).
//! - Cherche dans le titre, le texte des blocs, les cellules des tableaux et les légendes
//!   d'images (le texte d'un bloc `IMAGE`).
//! - **Ne trahit jamais une note protégée fermée** : une note porteuse de son propre verrou et
//!   fermée ne se trouve que par son titre, sans extrait ; rien de ce qui est à l'intérieur d'un
//!   dossier protégé fermé n'apparaît, pas même un titre (règle `visible()` du pont Android,
//!   `web/WebApi.kt`), ni dans les chemins.

#[cfg(test)]
mod tests;

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

use crate::modele::{Block, Item};
use crate::tableaux::replier;
use crate::trousseau::Trousseau;

/// Longueur maximale d'un extrait, en caractères (points de code), points de suspension compris.
pub const EXTRAIT_MAX: usize = 160;

/// Caractères gardés avant l'occurrence dans un extrait.
const AVANT_OCCURRENCE: usize = 50;

/// Nombre de résultats par défaut.
pub const LIMITE_PAR_DEFAUT: usize = 50;

/// Où chercher et combien de résultats rendre.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    /// Seulement sous ce dossier (descendants à toute profondeur) ; `None` = partout.
    pub dans: Option<String>,
    /// Nombre maximal de résultats ; 0 = sans limite.
    pub limite: usize,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            dans: None,
            limite: LIMITE_PAR_DEFAUT,
        }
    }
}

/// Une note trouvée.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resultat {
    pub id: String,
    pub titre: String,
    /// Titres des dossiers parents, de la racine au parent direct.
    pub chemin: Vec<String>,
    /// Texte autour de la première occurrence dans le contenu (au plus [`EXTRAIT_MAX`]
    /// caractères), ou début du contenu si seul le titre correspond ; `None` pour une note
    /// verrouillée ou vide.
    pub extrait: Option<String>,
    /// Nombre d'occurrences (titre et contenu).
    pub occurrences: usize,
    /// La requête est dans le titre (ces résultats viennent en premier).
    pub dans_titre: bool,
}

/// Erreurs de la recherche.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ErreurRecherche {
    #[error("la recherche est vide")]
    RequeteVide,
    #[error("dossier de recherche introuvable : {id}")]
    DossierIntrouvable { id: String },
}

// ---------------------------------------------------------------- repli

/// Texte replié (minuscules, sans accents, ligatures dépliées) et, pour chaque octet du texte
/// replié, l'octet du texte d'origine dont il vient (plus la fin).
struct Replie {
    texte: String,
    origine: Vec<usize>,
}

/// Accent combinant (U+0300 à U+036F) : ignoré, pour qu'un texte décomposé (NFD) se trouve.
fn est_combinant(c: char) -> bool {
    ('\u{300}'..='\u{36f}').contains(&c)
}

fn replier_texte(texte: &str) -> Replie {
    let mut replie = String::with_capacity(texte.len());
    let mut origine = Vec::with_capacity(texte.len() + 1);
    for (position, caractere) in texte.char_indices() {
        if est_combinant(caractere) {
            continue;
        }
        for minuscule in caractere.to_lowercase() {
            let (base, _) = replier(minuscule);
            for c in base.chars().filter(|&c| !est_combinant(c)) {
                replie.push(c);
                origine.extend(std::iter::repeat_n(position, c.len_utf8()));
            }
        }
    }
    origine.push(texte.len());
    Replie {
        texte: replie,
        origine,
    }
}

/// Requête repliée, prête à chercher.
fn replier_requete(requete: &str) -> Result<String, ErreurRecherche> {
    let replie = replier_texte(requete.trim()).texte;
    if replie.trim().is_empty() {
        Err(ErreurRecherche::RequeteVide)
    } else {
        Ok(replie)
    }
}

/// Occurrences (sans chevauchement) et position d'origine de la première.
fn chercher(texte: &str, requete: &str) -> (usize, Option<(usize, usize)>) {
    let replie = replier_texte(texte);
    let mut nombre = 0;
    let mut premiere = None;
    for (debut, trouve) in replie.texte.match_indices(requete) {
        nombre += 1;
        if premiere.is_none() {
            premiere = Some((replie.origine[debut], replie.origine[debut + trouve.len()]));
        }
    }
    (nombre, premiere)
}

/// Extrait d'au plus [`EXTRAIT_MAX`] caractères autour de `debut..fin` (octets), retours à la
/// ligne remplacés par des espaces, « … » aux bords coupés.
fn extrait(texte: &str, debut: usize, fin: usize) -> String {
    let caracteres: Vec<(usize, char)> = texte.char_indices().collect();
    let total = caracteres.len();
    let i_debut = caracteres.partition_point(|&(o, _)| o < debut);
    let i_fin = caracteres.partition_point(|&(o, _)| o < fin).max(i_debut);
    // Un caractère réservé à chaque « … » possible.
    let place = EXTRAIT_MAX - 2;
    let mut de = i_debut.saturating_sub(AVANT_OCCURRENCE);
    let mut a = (de + place).min(total);
    if a < i_fin.min(total) {
        // Occurrence très longue : elle commence l'extrait.
        de = i_debut;
        a = (de + place).min(total);
    }
    if a == total {
        de = total.saturating_sub(place).min(de);
    }
    let mut sortie = String::new();
    if de > 0 {
        sortie.push('…');
    }
    sortie.extend(
        caracteres[de..a]
            .iter()
            .map(|&(_, c)| if c == '\n' || c == '\r' { ' ' } else { c }),
    );
    if a < total {
        sortie.push('…');
    }
    sortie
}

/// Textes où chercher dans le contenu : texte des blocs (légendes d'images comprises), puis
/// cellules des tableaux, bloc par bloc.
fn textes_du_contenu(blocs: &[Block]) -> impl Iterator<Item = &str> {
    blocs.iter().flat_map(|bloc| {
        std::iter::once(bloc.text.as_str()).chain(
            bloc.table
                .iter()
                .flat_map(|t| t.rows.iter().flatten().map(String::as_str)),
        )
    })
}

// ---------------------------------------------------------------- visibilité

/// Règle `visible()` du pont Android, étendue aux parents : un élément est caché s'il dépend du
/// verrou fermé d'un autre élément, ou si l'un de ses parents est caché.
struct Visibilite<'a> {
    par_id: HashMap<&'a str, &'a Item>,
    trousseau: &'a Trousseau,
}

impl<'a> Visibilite<'a> {
    fn propre(&self, item: &Item) -> bool {
        match item.lock_owner_id.as_deref() {
            None => true,
            Some(porteur) => porteur == item.id || self.trousseau.est_ouvert(porteur),
        }
    }

    /// Ancêtres, du parent direct vers la racine ; un cycle s'arrête.
    fn ancetres(&self, item: &'a Item) -> Vec<&'a Item> {
        let mut resultat = Vec::new();
        let mut vus: HashSet<&str> = HashSet::from([item.id.as_str()]);
        let mut courant = item.parent_id.as_deref();
        while let Some(id) = courant {
            let Some(parent) = self.par_id.get(id) else {
                break;
            };
            if !vus.insert(&parent.id) {
                break;
            }
            resultat.push(*parent);
            courant = parent.parent_id.as_deref();
        }
        resultat
    }
}

// ---------------------------------------------------------------- recherche

/// Cherche `requete` dans les notes de `items` ; le trousseau dit quelles notes protégées sont
/// lisibles. Tri : titre correspondant d'abord, puis activité la plus récente, puis titre.
pub fn rechercher(
    items: &[Item],
    trousseau: &Trousseau,
    requete: &str,
    options: &Options,
) -> Result<Vec<Resultat>, ErreurRecherche> {
    let requete = replier_requete(requete)?;
    let visibilite = Visibilite {
        par_id: items.iter().map(|i| (i.id.as_str(), i)).collect(),
        trousseau,
    };
    if let Some(dans) = options.dans.as_deref()
        && !visibilite.par_id.contains_key(dans)
    {
        return Err(ErreurRecherche::DossierIntrouvable { id: dans.to_owned() });
    }

    let mut trouves: Vec<(Resultat, i64)> = Vec::new();
    for item in items.iter().filter(|i| i.est_note()) {
        let ancetres = visibilite.ancetres(item);
        if !visibilite.propre(item) || !ancetres.iter().all(|a| visibilite.propre(a)) {
            continue;
        }
        if let Some(dans) = options.dans.as_deref()
            && !ancetres.iter().any(|a| a.id == dans)
        {
            continue;
        }

        let (dans_titre, _) = chercher(&item.title, &requete);
        let mut occurrences = dans_titre;
        let mut premier_extrait = None;
        // Contenu : seulement si la note est lisible (en clair, ou coffre ouvert).
        let blocs: Option<Cow<'_, [Block]>> = if item.encrypted.is_none() {
            Some(Cow::Borrowed(&item.blocks))
        } else {
            trousseau.blocs_de(item).map(Cow::Owned)
        };
        if let Some(blocs) = &blocs {
            for texte in textes_du_contenu(blocs) {
                let (nombre, premiere) = chercher(texte, &requete);
                occurrences += nombre;
                if premier_extrait.is_none()
                    && let Some((debut, fin)) = premiere
                {
                    premier_extrait = Some(extrait(texte, debut, fin));
                }
            }
        }
        if occurrences == 0 {
            continue;
        }
        let extrait = premier_extrait.or_else(|| {
            let blocs = blocs.as_ref()?;
            let debut = textes_du_contenu(blocs).find(|t| !t.trim().is_empty())?;
            Some(extrait(debut, 0, 0))
        });
        let chemin = ancetres.iter().rev().map(|a| a.title.clone()).collect();
        trouves.push((
            Resultat {
                id: item.id.clone(),
                titre: item.title.clone(),
                chemin,
                extrait,
                occurrences,
                dans_titre: dans_titre > 0,
            },
            item.derniere_activite(),
        ));
    }

    trouves.sort_by(|(a, activite_a), (b, activite_b)| {
        b.dans_titre
            .cmp(&a.dans_titre)
            .then(activite_b.cmp(activite_a))
            .then_with(|| a.titre.cmp(&b.titre))
    });
    let mut resultats: Vec<Resultat> = trouves.into_iter().map(|(r, _)| r).collect();
    if options.limite > 0 {
        resultats.truncate(options.limite);
    }
    Ok(resultats)
}
