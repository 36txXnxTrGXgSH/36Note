//! Modèle de l'écran de synchronisation et de conflits (FR-084), sans egui : ce qui est montré,
//! ce qui est permis, ce qui sera appliqué. Rien n'est écrit ici.
//!
//! Aucun contenu protégé n'apparaît sans déverrouillage : les lignes d'une note protégée ne
//! sont lues que par le trousseau (coffre ouvert) ; sinon la colonne dit « Contenu protégé ».

use std::collections::{BTreeMap, BTreeSet};

use note36_core::fusion::{Fusion, PointBloquant};
use note36_core::modele::{Block, Item};
use note36_core::trousseau::Trousseau;
use note36_sync::decision::{Action, Compteurs, TypeConflit};
use note36_sync::groupes::Retenu;
use note36_sync::synchro::{self, Analyse, Choix, SuppressionsMassives};

/// Choix de l'utilisateur sur une carte.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChoixCarte {
    Fusionner,
    GarderDistant,
    GarderPc,
    GarderLesDeux,
}

/// Une ligne d'une colonne, surlignée si l'autre version ne l'a pas.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ligne {
    pub texte: String,
    pub differente: bool,
}

/// Une version d'un élément en conflit (téléphone ou dossier, ou ce PC).
#[derive(Clone, Debug, PartialEq)]
pub struct Colonne {
    /// Présente de ce côté (absente : supprimée).
    pub presente: bool,
    /// Date de modification (epoch ms), affichage seulement.
    pub modifiee_le: Option<i64>,
    /// La plus récente des deux (affichage seulement, ne décide rien).
    pub plus_recente: bool,
    /// Lignes du contenu ; `None` : contenu protégé et coffre fermé.
    pub lignes: Option<Vec<Ligne>>,
}

/// Une carte de conflit.
#[derive(Clone, Debug, PartialEq)]
pub struct Carte {
    pub id: String,
    pub titre: String,
    pub conflit: TypeConflit,
    /// Date du dernier accord avec cette source (epoch ms), si connue.
    pub dernier_accord: Option<i64>,
    pub distant: Colonne,
    pub pc: Colonne,
    /// Note protégée (dans un coffre).
    pub protegee: bool,
    /// Protégée et coffre fermé : ni comparaison ni fusion, « Déverrouiller et comparer ».
    pub verrouillee: bool,
    /// Coffre à ouvrir pour comparer (identifiant du porteur, côté PC de préférence).
    pub porteur: Option<String>,
    /// Fusion proposée (provisoire, D-020), `None` si elle ne s'applique pas.
    pub fusion: Option<Fusion>,
}

impl Carte {
    /// Pastille : « Modifiée des deux côtés », « Supprimée sur … », « Créée des deux côtés ».
    pub fn pastille(&self, nom_distant: &str) -> String {
        match self.conflit {
            TypeConflit::ModifieDesDeuxCotes => "Modifiée des deux côtés".into(),
            TypeConflit::SupprimeIciModifieLaBas => "Supprimée sur ce PC".into(),
            TypeConflit::ModifieIciSupprimeLaBas => format!("Supprimée sur {}", nom_distant.to_lowercase()),
            TypeConflit::CreeDesDeuxCotesDifferent => "Créée des deux côtés".into(),
        }
    }

    /// Fusionner n'est permis que si la fusion est complète (aucun point bloquant) et lisible.
    pub fn fusion_possible(&self) -> bool {
        !self.verrouillee && self.fusion.as_ref().is_some_and(Fusion::est_complete)
    }

    /// Points bloquants à montrer quand Fusionner est désactivé.
    pub fn points_bloquants(&self) -> &[PointBloquant] {
        self.fusion
            .as_ref()
            .map_or(&[], |f| f.points_bloquants.as_slice())
    }

    /// Choix proposés : sans mot de passe, seuls « Garder … / les deux ».
    pub fn choix_permis(&self) -> Vec<ChoixCarte> {
        let mut permis = Vec::new();
        if self.fusion_possible() {
            permis.push(ChoixCarte::Fusionner);
        }
        permis.extend([
            ChoixCarte::GarderDistant,
            ChoixCarte::GarderPc,
            ChoixCarte::GarderLesDeux,
        ]);
        permis
    }

    /// Aperçu « Fusion proposée : … » (premières lignes du résultat).
    pub fn apercu_fusion(&self) -> Option<String> {
        let fusion = self.fusion.as_ref().filter(|_| !self.verrouillee)?;
        let texte: Vec<&str> = fusion
            .blocs
            .iter()
            .map(|b| b.text.as_str())
            .filter(|t| !t.is_empty())
            .collect();
        Some(texte.join(" · "))
    }
}

/// Le modèle de l'écran.
#[derive(Clone, Debug, PartialEq)]
pub struct Modele {
    /// « Téléphone », ou le nom du dossier partagé.
    pub nom_distant: String,
    /// Portée (« Toute la base », D-006).
    pub portee: String,
    /// Instant de l'analyse (epoch ms) : « analysé à l'instant ».
    pub analyse_le: i64,
    pub compteurs: Compteurs,
    pub cartes: Vec<Carte>,
    pub choix: BTreeMap<String, ChoixCarte>,
    /// Suppressions au-delà du seuil (D-035), à confirmer avant d'appliquer.
    pub suppressions_massives: Option<SuppressionsMassives>,
    pub suppressions_confirmees: bool,
    /// Titre de chaque élément à supprimer, tel que le dernier état connu le donne.
    titres_supprimes: BTreeMap<String, String>,
    /// Dossiers protégés laissés de côté (mot de passe changé d'un seul côté), avec l'issue.
    pub dossiers_retenus: Vec<String>,
    /// Autre appareil que celui du registre (réinstallation, autre téléphone, D-037).
    pub appareil_change: bool,
}

impl Modele {
    /// Construit le modèle d'une analyse. `local` : éléments du PC ; `accords` : date du dernier
    /// accord par élément ; `bases` : ancêtre commun connu (registre) par élément en conflit ou
    /// supprimé du PC.
    pub fn construire(
        analyse: &Analyse,
        local: &[Item],
        accords: &BTreeMap<String, i64>,
        bases: &BTreeMap<String, Item>,
        trousseau: &Trousseau,
        nom_distant: &str,
        analyse_le: i64,
    ) -> Modele {
        let mut cartes = Vec::new();
        for (id, decision) in &analyse.plan.decisions {
            let Action::Conflit(conflit) = decision.action else {
                continue;
            };
            let pc = local.iter().find(|i| &i.id == id);
            let distant = analyse.distants.get(id);
            cartes.push(carte(
                id,
                conflit,
                pc,
                distant,
                accords.get(id).copied(),
                bases.get(id),
                trousseau,
            ));
        }
        let acceptes: BTreeSet<String> = analyse
            .plan
            .automatiques(true)
            .into_iter()
            .map(str::to_owned)
            .collect();
        let suppressions_massives = synchro::suppressions_massives(analyse, &acceptes);
        let titres_supprimes = suppressions_massives
            .iter()
            .flat_map(|s| s.locales.iter().chain(&s.distantes))
            .filter_map(|id| {
                let item = local.iter().find(|i| &i.id == id);
                let item = item.or(analyse.distants.get(id)).or(bases.get(id))?;
                Some((id.clone(), item.title.clone()))
            })
            .collect();
        Modele {
            nom_distant: nom_distant.to_owned(),
            portee: "Toute la base".into(),
            analyse_le,
            compteurs: analyse.plan.compteurs(),
            cartes,
            choix: BTreeMap::new(),
            suppressions_massives,
            titres_supprimes,
            dossiers_retenus: (analyse.retenus.values()).filter_map(Retenu::message).collect(),
            suppressions_confirmees: false,
            appareil_change: analyse.appareil_change,
        }
    }

    /// En-tête « <portée> ↔ <distant> ».
    pub fn en_tete(&self) -> String {
        format!("{} ↔ {}", self.portee, self.nom_distant)
    }

    /// Liste des suppressions à confirmer, une ligne chacune : le titre dit ce qu'on perd,
    /// l'identifiant seulement si plus rien ne le donne.
    pub fn lignes_suppressions(&self) -> Vec<String> {
        let Some(massives) = &self.suppressions_massives else {
            return Vec::new();
        };
        let distant = self.nom_distant.to_lowercase();
        let titre = |id: &String| match self.titres_supprimes.get(id) {
            Some(titre) if titre.trim().is_empty() => "(sans titre)".to_owned(),
            Some(titre) => titre.clone(),
            None => id.clone(),
        };
        let ici = (massives.locales.iter()).map(|id| format!("• sur ce PC : {}", titre(id)));
        let la_bas = (massives.distantes.iter()).map(|id| format!("• sur {distant} : {}", titre(id)));
        ici.chain(la_bas).collect()
    }

    /// Choisit pour une carte ; un choix non permis (Fusionner bloqué) est ignoré.
    pub fn choisir(&mut self, id: &str, choix: ChoixCarte) {
        if let Some(carte) = self.cartes.iter().find(|c| c.id == id)
            && carte.choix_permis().contains(&choix)
        {
            self.choix.insert(id.to_owned(), choix);
        }
    }

    /// « Appliquer la synchronisation » : chaque conflit a un choix permis.
    pub fn peut_appliquer(&self) -> bool {
        self.cartes.iter().all(|c| {
            self.choix
                .get(&c.id)
                .is_some_and(|choix| c.choix_permis().contains(choix))
        })
    }

    /// Remplace une carte reconstruite (après « Déverrouiller et comparer ») ; un choix devenu
    /// non permis est retiré.
    pub fn remplacer_carte(&mut self, nouvelle: Carte) {
        if let Some(place) = self.cartes.iter_mut().find(|c| c.id == nouvelle.id) {
            *place = nouvelle;
        }
        let permis: BTreeMap<String, Vec<ChoixCarte>> = self
            .cartes
            .iter()
            .map(|c| (c.id.clone(), c.choix_permis()))
            .collect();
        self.choix
            .retain(|id, choix| permis.get(id).is_some_and(|p| p.contains(choix)));
    }

    /// Choix pour le moteur, carte par carte (dans l'ordre des cartes).
    pub fn choix_moteur(&self) -> Vec<(String, Choix)> {
        self.cartes
            .iter()
            .filter_map(|carte| {
                let choix = match self.choix.get(&carte.id)? {
                    ChoixCarte::GarderDistant => Choix::GarderDistant,
                    ChoixCarte::GarderPc => Choix::GarderPc,
                    ChoixCarte::GarderLesDeux => Choix::GarderLesDeux,
                    ChoixCarte::Fusionner => {
                        let fusion = carte.fusion.as_ref().filter(|f| f.est_complete())?;
                        Choix::Fusion {
                            titre: fusion.titre.clone(),
                            blocs: fusion.blocs.clone(),
                        }
                    }
                };
                Some((carte.id.clone(), choix))
            })
            .collect()
    }
}

/// Construit la carte d'un conflit.
pub fn carte(
    id: &str,
    conflit: TypeConflit,
    pc: Option<&Item>,
    distant: Option<&Item>,
    dernier_accord: Option<i64>,
    base: Option<&Item>,
    trousseau: &Trousseau,
) -> Carte {
    let protegee = [pc, distant]
        .into_iter()
        .flatten()
        .any(|i| i.lock_owner_id.is_some());
    let lire = |item: Option<&Item>| -> Option<Vec<Block>> {
        let item = item?;
        if item.lock_owner_id.is_some() || item.encrypted.is_some() {
            trousseau.blocs_de(item)
        } else {
            Some(item.blocks.clone())
        }
    };
    let (blocs_pc, blocs_distant) = (lire(pc), lire(distant));
    let verrouillee =
        protegee && ((pc.is_some() && blocs_pc.is_none()) || (distant.is_some() && blocs_distant.is_none()));
    let textes = |blocs: &Option<Vec<Block>>| -> Vec<String> {
        blocs
            .as_ref()
            .map(|b| b.iter().map(|b| b.text.clone()).collect())
            .unwrap_or_default()
    };
    let (textes_pc, textes_distant) = (textes(&blocs_pc), textes(&blocs_distant));
    let lignes = |miennes: &[String], autres: &[String], lisible: bool| -> Option<Vec<Ligne>> {
        lisible.then(|| {
            miennes
                .iter()
                .map(|t| Ligne {
                    texte: t.clone(),
                    differente: !autres.contains(t),
                })
                .collect()
        })
    };
    let date = |item: Option<&Item>| item.map(|i| i.updated_at);
    let (date_pc, date_distant) = (date(pc), date(distant));
    let fusion = match (pc, distant) {
        (Some(pc), Some(distant)) if !verrouillee => {
            synchro::fusion_conflit(trousseau, conflit, base, pc, distant)
        }
        _ => None,
    };
    Carte {
        id: id.to_owned(),
        titre: pc.or(distant).map(|i| i.title.clone()).unwrap_or_default(),
        conflit,
        dernier_accord,
        distant: Colonne {
            presente: distant.is_some(),
            modifiee_le: date_distant,
            plus_recente: date_distant > date_pc && distant.is_some(),
            lignes: if distant.is_some() {
                lignes(
                    &textes_distant,
                    &textes_pc,
                    blocs_distant.is_some() && !verrouillee,
                )
            } else {
                Some(Vec::new())
            },
        },
        pc: Colonne {
            presente: pc.is_some(),
            modifiee_le: date_pc,
            plus_recente: date_pc > date_distant && pc.is_some(),
            lignes: if pc.is_some() {
                lignes(&textes_pc, &textes_distant, blocs_pc.is_some() && !verrouillee)
            } else {
                Some(Vec::new())
            },
        },
        protegee,
        verrouillee,
        porteur: pc.or(distant).and_then(|i| i.lock_owner_id.clone()),
        fusion,
    }
}

/// Résumé après application.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Resume {
    pub copiees_vers_pc: usize,
    pub copiees_vers_distant: usize,
    pub supprimees: usize,
    pub conflits_resolus: usize,
    /// Non synchronisés (refusés par l'autre côté, trop volumineux…) : identifiant et raison ;
    /// nouvelle analyse à proposer.
    pub refuses: Vec<(String, String)>,
    /// Suppressions retenues faute de confirmation (D-032/D-035).
    pub suppressions_retenues: usize,
    /// Changés sur ce PC depuis l'analyse : rien d'écrit pour eux, ils ressortiront en conflit
    /// (D-037).
    pub modifies_depuis_analyse: usize,
}

impl Resume {
    /// Phrases du résumé.
    pub fn lignes(&self, nom_distant: &str) -> Vec<String> {
        let mut lignes = vec![
            format!("{} copiée(s) vers ce PC", self.copiees_vers_pc),
            format!(
                "{} copiée(s) vers {}",
                self.copiees_vers_distant,
                nom_distant.to_lowercase()
            ),
            format!("{} suppression(s) propagée(s)", self.supprimees),
            format!("{} conflit(s) résolu(s)", self.conflits_resolus),
        ];
        if self.suppressions_retenues > 0 {
            lignes.push(format!(
                "{} suppression(s) retenue(s) : à confirmer à la prochaine synchronisation",
                self.suppressions_retenues
            ));
        }
        let mut raisons: BTreeMap<&str, usize> = BTreeMap::new();
        for (_, raison) in &self.refuses {
            *raisons.entry(raison).or_default() += 1;
        }
        for (raison, n) in raisons {
            lignes.push(format!("{n} élément(s) non synchronisé(s) : {raison}"));
        }
        if self.modifies_depuis_analyse > 0 {
            lignes.push(format!(
                "{} élément(s) modifié(s) sur ce PC pendant la revue, laissé(s) tel(s) quel(s) : \
                 relancez l’analyse",
                self.modifies_depuis_analyse
            ));
        }
        lignes
    }

    /// Une nouvelle analyse est à proposer (refus de l'autre côté, changements sur ce PC).
    pub fn a_relancer(&self) -> bool {
        !self.refuses.is_empty() || self.modifies_depuis_analyse > 0
    }
}
