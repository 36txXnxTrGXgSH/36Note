//! Données propres au PC, rangées **hors des `Item`** (Android efface les champs qu'il ne
//! connaît pas, cahier des charges § 2) : `meta-pc.json` ([`MetaPc`]) et `config.json`
//! ([`Config`]). Champs JSON en camelCase français ; champs inconnus conservés (`extra`).
//!
//! Lecture et écriture par [`Magasin::lire_fichier`](crate::magasin::Magasin::lire_fichier) et
//! [`Magasin::modifier_fichier`](crate::magasin::Magasin::modifier_fichier), sous le verrou du
//! magasin.

#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::magasin::{Changement, Emplacement, FichierJson};
use crate::modele::{ChampsInconnus, Item};

fn version_un() -> i32 {
    1
}

/// `meta-pc.json` : ce qu'Android ne sait pas représenter (D-009).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct MetaPc {
    pub version: i32,
    /// Id d'une page → id de sa page mère (sous-pages de la vue complète).
    pub pages_meres: BTreeMap<String, String>,
    /// Id d'un portefeuille → ids de ses sections, dans l'ordre des onglets.
    pub ordre_sections: BTreeMap<String, Vec<String>>,
    /// Id d'une section → ids de ses pages, dans l'ordre de la colonne.
    pub ordre_pages: BTreeMap<String, Vec<String>>,
    #[serde(flatten)]
    pub extra: ChampsInconnus,
}

impl Default for MetaPc {
    fn default() -> Self {
        Self {
            version: version_un(),
            pages_meres: BTreeMap::new(),
            ordre_sections: BTreeMap::new(),
            ordre_pages: BTreeMap::new(),
            extra: ChampsInconnus::new(),
        }
    }
}

impl FichierJson for MetaPc {
    fn chemin(emplacement: &Emplacement) -> PathBuf {
        emplacement.meta_pc()
    }

    const CHANGEMENT: Changement = Changement::MetaPc;
}

impl MetaPc {
    /// Retire les entrées qui citent un élément disparu : page ou page mère absente, portefeuille
    /// ou section absent, identifiants absents des listes (une liste vidée disparaît). Retire
    /// aussi une relation de page mère devenue impossible (FR-052) : page ou mère qui n'est plus
    /// une note, ou rangée ailleurs que sa mère — la sous-page redevient une page. Rend le
    /// nombre d'identifiants retirés.
    ///
    /// Une base **vide** est refusée (rien n'est retiré, 0 est rendu) : c'est presque toujours
    /// une base pas encore chargée ou illisible, et tout effacer serait une perte (FR-096).
    pub fn nettoyer(&mut self, items: &[Item]) -> usize {
        if items.is_empty() {
            return 0;
        }
        let par_id: HashMap<&str, &Item> = items.iter().map(|i| (i.id.as_str(), i)).collect();
        let existe = |id: &str| par_id.contains_key(id);
        let mut retires = 0;

        let avant = self.pages_meres.len();
        self.pages_meres.retain(
            |page, mere| match (par_id.get(page.as_str()), par_id.get(mere.as_str())) {
                (Some(p), Some(m)) => {
                    p.id != m.id && p.est_note() && m.est_note() && p.parent_id == m.parent_id
                }
                _ => false,
            },
        );
        retires += avant - self.pages_meres.len();

        for ordre in [&mut self.ordre_sections, &mut self.ordre_pages] {
            ordre.retain(|parent, enfants| {
                if !existe(parent) {
                    retires += 1 + enfants.len();
                    return false;
                }
                let avant = enfants.len();
                enfants.retain(|id| existe(id));
                retires += avant - enfants.len();
                !enfants.is_empty()
            });
        }
        retires
    }
}

fn nom_dossier_rapide() -> String {
    "Notes rapides".to_owned()
}

/// `config.json` : réglages du PC.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Config {
    pub version: i32,
    /// Id du dossier des notes rapides (`None` tant qu'il n'est pas créé).
    pub dossier_rapide_id: Option<String>,
    /// Nom donné au dossier des notes rapides à sa création.
    pub nom_dossier_rapide: String,
    /// Notes ouvertes en onglets (mode rapide), dans l'ordre.
    pub onglets_ouverts: Vec<String>,
    pub onglet_actif: Option<String>,
    /// Thèmes des deux interfaces, valeur brute structurée par FR-025.
    pub themes: Value,
    pub retour_ligne: bool,
    /// Durée de conservation dans la corbeille.
    pub corbeille_jours: u32,
    /// Reverrouillage automatique des notes protégées.
    pub reverrouillage_minutes: u32,
    /// Dernière version dont l'écran « Nouveautés » a été vu.
    pub version_nouveautes_vue: Option<String>,
    /// Zoom du texte des notes rapides (1.0 = 100 %, de 0,5 à 3), FR-035 ; absent : 100 %.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub zoom_rapide: Option<f32>,
    /// Où en était la vue complète (FR-053 à FR-055) ; absent tant qu'elle n'a rien retenu.
    #[serde(skip_serializing_if = "MemoireVueComplete::est_vide")]
    pub vue_complete: MemoireVueComplete,
    #[serde(flatten)]
    pub extra: ChampsInconnus,
}

/// Clé du portefeuille virtuel « Non classées » (notes rangées à la racine) dans
/// [`MemoireVueComplete`] : un identifiant d'élément n'est jamais vide.
pub const CLE_NON_CLASSEES: &str = "";

/// Ce que la vue complète retient d'une session à l'autre (`config.json`, `vueComplete`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct MemoireVueComplete {
    /// Portefeuille ouvert : id de son dossier, ou [`CLE_NON_CLASSEES`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub portefeuille: Option<String>,
    /// Section ouverte, par portefeuille (même clé que `portefeuille`).
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub sections: BTreeMap<String, String>,
    /// Page ouverte, par portefeuille.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub pages: BTreeMap<String, String>,
    /// Largeur de la colonne des portefeuilles (points) ; absente : largeur par défaut.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub largeur_portefeuilles: Option<f32>,
    /// Colonne des portefeuilles repliée.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub portefeuilles_replies: bool,
    /// Tri des pages, par section (FR-056) : clé de la section, nom du tri
    /// ([`TriPages::nom`]) ; absent = manuel. Un nom inconnu est gardé tel quel (D-040).
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub tris: BTreeMap<String, String>,
    #[serde(flatten)]
    pub extra: ChampsInconnus,
}

impl MemoireVueComplete {
    /// Un élément a changé d'identifiant ([`crate::doublons`]) : ce qui le désignait suit.
    pub fn suivre(&mut self, nouveau: &dyn Fn(&mut String)) {
        self.portefeuille.iter_mut().for_each(nouveau);
        for carte in [&mut self.sections, &mut self.pages, &mut self.tris] {
            *carte = std::mem::take(carte)
                .into_iter()
                .map(|(mut cle, mut valeur)| {
                    nouveau(&mut cle);
                    nouveau(&mut valeur);
                    (cle, valeur)
                })
                .collect();
        }
    }
}

/// Tri des pages d'une section dans la vue complète (FR-056) ; les épinglées restent en tête.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum TriPages {
    /// Classement manuel partagé avec Android (`Item.position`).
    #[default]
    Manuel,
    /// Titre, collation française.
    Alphabetique,
    /// Dernière activité, la plus récente d'abord.
    Recent,
}

impl TriPages {
    pub const TOUS: [TriPages; 3] = [TriPages::Manuel, TriPages::Alphabetique, TriPages::Recent];

    /// Nom écrit dans `config.json`.
    pub fn nom(self) -> &'static str {
        match self {
            TriPages::Manuel => "manuel",
            TriPages::Alphabetique => "alpha",
            TriPages::Recent => "recent",
        }
    }

    /// Lu depuis `config.json` ; un nom inconnu vaut le tri manuel.
    pub fn depuis(nom: &str) -> Self {
        Self::TOUS
            .into_iter()
            .find(|t| t.nom() == nom)
            .unwrap_or_default()
    }

    /// Libellé du menu.
    pub fn libelle(self) -> &'static str {
        match self {
            TriPages::Manuel => "Manuel",
            TriPages::Alphabetique => "Alphabétique",
            TriPages::Recent => "Récent",
        }
    }
}

impl MemoireVueComplete {
    /// Rien à retenir : le champ n'est pas écrit (un `config.json` d'avant reste identique).
    pub fn est_vide(&self) -> bool {
        *self == Self::default()
    }
}

/// La plus longue durée de conservation proposée dans les réglages.
pub const CORBEILLE_JOURS_MAX: u32 = 90;

impl Default for Config {
    fn default() -> Self {
        Self {
            version: version_un(),
            dossier_rapide_id: None,
            nom_dossier_rapide: nom_dossier_rapide(),
            onglets_ouverts: Vec::new(),
            onglet_actif: None,
            themes: Value::Object(Map::new()),
            retour_ligne: true,
            corbeille_jours: 30,
            reverrouillage_minutes: 15,
            version_nouveautes_vue: None,
            zoom_rapide: None,
            vue_complete: MemoireVueComplete::default(),
            extra: ChampsInconnus::new(),
        }
    }
}

impl FichierJson for Config {
    fn chemin(emplacement: &Emplacement) -> PathBuf {
        emplacement.config()
    }

    const CHANGEMENT: Changement = Changement::Config;

    /// La durée choisie pour la corbeille est inconnue : la plus longue, pour ne jamais effacer pour
    /// de bon plus tôt que voulu. Les réglages l'affichent, et l'utilisateur peut la raccourcir.
    fn si_illisible() -> Self {
        Self {
            corbeille_jours: CORBEILLE_JOURS_MAX,
            ..Self::default()
        }
    }
}
