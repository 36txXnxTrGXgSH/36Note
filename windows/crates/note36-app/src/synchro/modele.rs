//! Modèle de l'écran de synchronisation et de conflits (FR-084), sans egui : ce qui est montré,
//! ce qui est permis, ce qui sera appliqué. Rien n'est écrit ici.
//!
//! Aucun contenu protégé n'apparaît sans déverrouillage : les lignes d'une note protégée ne
//! sont lues que par le trousseau (coffre ouvert) ; sinon la colonne dit « Contenu protégé ».

use std::collections::{BTreeMap, BTreeSet};

use note36_core::doublons::{Paire, nom_compare, nom_de_la_seconde};
use note36_core::fusion::{ChoixPoint, Cote, Fusion, PointBloquant, RaisonBloc};
use note36_core::modele::{Block, BlockType, Item};
use note36_core::operations::verifier_bornes;
use note36_core::trousseau::Trousseau;
use note36_sync::decision::{Action, Compteurs, TypeConflit, Versions};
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

/// Comment l'écran nomme les deux versions d'une carte.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Libelles {
    pub distant: String,
    pub pc: String,
    pub garder_distant: String,
    pub garder_pc: String,
    /// « du téléphone », « de ce PC ».
    pub du_distant: String,
    pub du_pc: String,
    /// Deux notes de ce PC : l'écartée va à la corbeille, il n'y a pas d'autre côté.
    pub sur_ce_pc: bool,
}

impl Libelles {
    pub fn synchro(nom_distant: &str, telephone: bool) -> Self {
        Self {
            distant: nom_distant.to_owned(),
            pc: "Ce PC".into(),
            garder_distant: format!("Garder {}", super::libelle_distant(telephone)),
            garder_pc: "Garder le PC".into(),
            du_distant: if telephone { "du téléphone" } else { "du dossier" }.into(),
            du_pc: "de ce PC".into(),
            sur_ce_pc: false,
        }
    }

    pub fn doubles() -> Self {
        Self {
            distant: "Première note".into(),
            pc: "Seconde note".into(),
            garder_distant: "Garder la première".into(),
            garder_pc: "Garder la seconde".into(),
            du_distant: "de la première".into(),
            du_pc: "de la seconde".into(),
            sur_ce_pc: true,
        }
    }
}

/// Un passage écrit différemment des deux côtés, et ce qu'on peut en garder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Passage {
    /// Ce dont il s'agit : « Titre », « Texte », « Case de tableau »…
    pub quoi: &'static str,
    pub distant: String,
    pub pc: String,
    pub options: Vec<(ChoixPoint, String)>,
}

/// Une carte de conflit.
#[derive(Clone, Debug, PartialEq)]
pub struct Carte {
    pub id: String,
    pub titre: String,
    /// Où elle est rangée : « Travail › Projets » ; vide à la racine.
    pub dossier: String,
    /// Une note (un dossier n'a pas de contenu à garder).
    pub est_note: bool,
    /// Le nom que « Garder les deux » donnera à la version du PC, ou à la seconde note.
    pub nom_de_copie: String,
    pub conflit: TypeConflit,
    /// Date du dernier accord avec cette source (epoch ms), si connue.
    pub dernier_accord: Option<i64>,
    pub distant: Colonne,
    pub pc: Colonne,
    /// Note protégée (dans un coffre).
    pub protegee: bool,
    /// Protégée et coffre fermé : ni comparaison ni fusion, « Déverrouiller et comparer ».
    pub verrouillee: bool,
    /// Une version protégée, l'autre en clair : garder la première demande le mot de passe, la
    /// seconde n'allant dans la corbeille que chiffrée.
    pub a_deverrouiller: Option<ChoixCarte>,
    /// Coffre à ouvrir pour comparer (identifiant du porteur, côté PC de préférence).
    pub porteur: Option<String>,
    /// Fusion proposée, avec les choix de `passages` ; `None` si elle ne s'applique pas.
    pub fusion: Option<Fusion>,
    /// Cette fusion dépasse ce qu'une note peut contenir.
    pub trop_longue: bool,
    /// Ce qui est gardé à chaque passage écrit différemment ; d'office les deux, l'un sous l'autre.
    pub passages: Vec<ChoixPoint>,
    versions: Option<Versions>,
    /// Toutes les lignes sont montrées, pas seulement les premières.
    pub deployee: bool,
}

impl Carte {
    /// Pastille : « Modifiée des deux côtés », « Supprimée sur … », « En double » (créée des deux
    /// côtés, D-066).
    pub fn pastille(&self, nom_distant: &str) -> String {
        match self.conflit {
            TypeConflit::ModifieDesDeuxCotes => "Modifiée des deux côtés".into(),
            TypeConflit::SupprimeIciModifieLaBas => "Supprimée sur ce PC".into(),
            TypeConflit::ModifieIciSupprimeLaBas => format!("Supprimée sur {}", nom_distant.to_lowercase()),
            TypeConflit::CreeDesDeuxCotesDifferent => "En double".into(),
        }
    }

    /// Fusionner est permis dès que les deux versions se lisent.
    pub fn fusion_possible(&self) -> bool {
        !self.verrouillee && self.fusion.is_some()
    }

    /// Passages écrits différemment des deux côtés.
    pub fn points_bloquants(&self) -> &[PointBloquant] {
        self.fusion
            .as_ref()
            .map_or(&[], |f| f.points_bloquants.as_slice())
    }

    /// Garde `choix` au passage `rang`, et refait la fusion.
    pub fn choisir_passage(&mut self, rang: usize, choix: ChoixPoint) {
        let (Some(versions), Some(place)) = (&self.versions, self.passages.get_mut(rang)) else {
            return;
        };
        *place = choix;
        let fusion = versions.fusionner(&self.passages);
        self.trop_longue = verifier_bornes(&fusion.blocs).is_err();
        self.fusion = Some(fusion);
    }

    /// Les passages à montrer, dans l'ordre de `passages`.
    pub fn passages_a_choisir(&self, libelles: &Libelles) -> Vec<Passage> {
        let trois = || {
            vec![
                (ChoixPoint::LesDeux, "Les deux".to_owned()),
                (ChoixPoint::Telephone, libelles.distant.clone()),
                (ChoixPoint::Pc, libelles.pc.clone()),
            ]
        };
        const MISE_EN_FORME: &str = "Mise en forme";
        let bloc = |b: &Option<Box<Block>>| match b {
            Some(b) => extrait(&lignes_de(std::slice::from_ref(b)).join(" ")),
            None => "(supprimé)".to_owned(),
        };
        (self.points_bloquants().iter())
            .map(|point| match point {
                PointBloquant::Titre { telephone, pc, .. } => Passage {
                    quoi: "Titre",
                    distant: extrait(telephone),
                    pc: extrait(pc),
                    options: trois(),
                },
                PointBloquant::Lignes { telephone, pc, .. } => Passage {
                    quoi: if meme_texte(point) { MISE_EN_FORME } else { "Texte" },
                    distant: extrait(&telephone.join(" ")),
                    pc: extrait(&pc.join(" ")),
                    options: if meme_texte(point) {
                        trois().split_off(1)
                    } else {
                        trois()
                    },
                },
                PointBloquant::Cellule { telephone, pc, .. } => Passage {
                    quoi: if telephone == pc {
                        "Mise en forme ou image d’une case"
                    } else {
                        "Case de tableau"
                    },
                    distant: extrait(telephone),
                    pc: extrait(pc),
                    options: trois(),
                },
                PointBloquant::Bloc {
                    raison,
                    telephone,
                    pc,
                    ..
                } => Passage {
                    quoi: match pc.as_ref().or(telephone.as_ref()).map(|b| &b.genre) {
                        _ if meme_texte(point) => MISE_EN_FORME,
                        Some(BlockType::Image) => "Image",
                        Some(BlockType::Table) => "Tableau",
                        _ => "Paragraphe",
                    },
                    distant: bloc(telephone),
                    pc: bloc(pc),
                    options: match raison {
                        RaisonBloc::SupprimeContreModifie(cote) => vec![
                            (ChoixPoint::LesDeux, "Le garder".to_owned()),
                            (
                                match cote {
                                    Cote::Telephone => ChoixPoint::Telephone,
                                    Cote::Pc => ChoixPoint::Pc,
                                },
                                "Le supprimer".to_owned(),
                            ),
                        ],
                        _ if meme_texte(point) => trois().split_off(1),
                        _ => trois(),
                    },
                },
            })
            .collect()
    }

    /// Ce que ce choix va faire, en une phrase.
    pub fn consequence(&self, choix: ChoixCarte, libelles: &Libelles) -> String {
        let (du_distant, du_pc) = (&libelles.du_distant, &libelles.du_pc);
        if libelles.sur_ce_pc {
            return match choix {
                ChoixCarte::Fusionner if self.trop_longue => TROP_LONGUE.into(),
                ChoixCarte::Fusionner => "Une seule note reste, avec le contenu ci-dessous.".into(),
                ChoixCarte::GarderDistant => "La seconde va dans la corbeille de ce PC.".into(),
                ChoixCarte::GarderPc => "La première va dans la corbeille de ce PC.".into(),
                ChoixCarte::GarderLesDeux => {
                    format!("La seconde est renommée «\u{a0}{}\u{a0}».", self.nom_de_copie)
                }
            };
        }
        let corbeille = if self.est_note {
            "\u{a0}; une copie reste dans la corbeille de ce PC"
        } else {
            ""
        };
        match (choix, self.distant.presente, self.pc.presente) {
            (ChoixCarte::Fusionner, ..) if self.trop_longue => TROP_LONGUE.into(),
            (ChoixCarte::Fusionner, ..) => {
                "Une seule note des deux côtés, avec le contenu ci-dessous.".into()
            }
            (ChoixCarte::GarderDistant, true, true) => {
                format!("La version {du_pc} est remplacée{corbeille}.")
            }
            (ChoixCarte::GarderPc, true, true) => {
                format!("La version {du_distant} est remplacée{corbeille}.")
            }
            (ChoixCarte::GarderDistant, false, _) => format!("Supprimée aussi {du_pc}{corbeille}."),
            (ChoixCarte::GarderPc, _, false) => format!("Supprimée aussi {du_distant}{corbeille}."),
            (ChoixCarte::GarderLesDeux, true, true) => format!(
                "Deux notes des deux côtés\u{a0}; celle {du_pc} s’appelle «\u{a0}{}\u{a0}».",
                self.nom_de_copie
            ),
            _ => "Elle est gardée des deux côtés.".into(),
        }
    }

    /// Choix proposés. Sans mot de passe, pas de fusion. Un dossier présent des deux côtés n'a que son
    /// nom et sa place à choisir : garder les deux n'en ferait qu'un second, vide.
    pub fn choix_permis(&self) -> Vec<ChoixCarte> {
        let deux_dossiers = !self.est_note && self.distant.presente && self.pc.presente;
        let mut permis = vec![
            ChoixCarte::Fusionner,
            ChoixCarte::GarderDistant,
            ChoixCarte::GarderPc,
            ChoixCarte::GarderLesDeux,
        ];
        permis.retain(|choix| match choix {
            ChoixCarte::Fusionner => self.fusion_possible(),
            ChoixCarte::GarderLesDeux => !deux_dossiers,
            _ => self.a_deverrouiller != Some(*choix),
        });
        permis
    }

    /// Résultat de la fusion, ligne par ligne.
    pub fn apercu_fusion(&self) -> Option<Vec<String>> {
        let fusion = self.fusion.as_ref().filter(|_| !self.verrouillee)?;
        Some(lignes_de(&fusion.blocs))
    }
}

const TROP_LONGUE: &str = "Trop long pour une seule note\u{a0}: gardez moins de passages, ou les deux notes.";

/// D'office, rien n'est perdu : les deux versions d'un passage, l'une sous l'autre. Seule la mise en
/// forme diffère : une seule des deux, sinon le même paragraphe se répéterait.
fn choix_d_office(point: &PointBloquant) -> ChoixPoint {
    // « courses » et « Courses » : un seul des deux noms.
    let meme_nom = matches!(point, PointBloquant::Titre { telephone, pc, .. }
        if nom_compare(telephone) == nom_compare(pc));
    if meme_nom || meme_texte(point) {
        ChoixPoint::Pc
    } else {
        ChoixPoint::LesDeux
    }
}

/// Seule la mise en forme diffère. Une case de tableau n'en est pas : ses images peuvent différer.
fn meme_texte(point: &PointBloquant) -> bool {
    match point {
        PointBloquant::Lignes { telephone, pc, .. } => telephone == pc,
        PointBloquant::Bloc {
            telephone: Some(t),
            pc: Some(p),
            ..
        } => t.text == p.text && t.image == p.image && t.table == p.table,
        _ => false,
    }
}

/// Le début d'un texte, pour une ligne de l'écran.
fn extrait(texte: &str) -> String {
    const LONGUEUR: usize = 90;
    let texte = texte.trim();
    if texte.is_empty() {
        return "(vide)".into();
    }
    match texte.char_indices().nth(LONGUEUR) {
        Some((fin, _)) => format!("{}…", texte[..fin].trim_end()),
        None => texte.to_owned(),
    }
}

/// Contenu tel qu'on le compare à l'œil : une ligne de texte, une ligne de tableau ou une image.
fn lignes_de(blocs: &[Block]) -> Vec<String> {
    let mut lignes = Vec::new();
    for bloc in blocs {
        if let Some(table) = &bloc.table {
            lignes.extend(table.rows.iter().map(|cases| cases.join(" | ")));
        } else if bloc.image.is_some() {
            lignes.push(format!("[image] {}", bloc.text).trim_end().to_owned());
        } else {
            lignes.extend(bloc.text.split('\n').map(str::to_owned));
        }
    }
    lignes
}

/// Dossiers qui contiennent un élément, du plus haut au plus proche.
fn chemin(items: &[Item], parent: Option<&str>) -> String {
    let trouver = |id: &str| items.iter().find(|i| i.id == id);
    let mut titres: Vec<&str> = Vec::new();
    let mut courant = parent.and_then(trouver);
    while let Some(dossier) = courant.filter(|_| titres.len() < 50) {
        titres.push(dossier.title.trim());
        courant = dossier.parent_id.as_deref().and_then(trouver);
    }
    titres.reverse();
    titres.join(" › ")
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
    /// Dossiers du même nom et notes identiques des deux côtés, réunis sans rien demander.
    pub reunis: usize,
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
            let parent = pc.or(distant).and_then(|i| i.parent_id.as_deref());
            cartes.push(Carte {
                dossier: chemin(local, parent),
                nom_de_copie: pc.map_or_else(String::new, |pc| synchro::nom_de_la_copie(local, pc)),
                ..carte(
                    id,
                    conflit,
                    pc,
                    distant,
                    accords.get(id).copied(),
                    bases.get(id),
                    trousseau,
                )
            });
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
            reunis: analyse.reunis_d_office(),
        }
    }

    /// Notes déjà en double sur ce PC : les mêmes cartes, la première note tenant la place de
    /// l'autre côté.
    pub fn des_doubles(items: &[Item], paires: &[Paire], trousseau: &Trousseau) -> Modele {
        let trouver = |id: &str| items.iter().find(|i| i.id == id);
        let cartes = (paires.iter())
            .filter_map(|p| Some((p, trouver(&p.premiere)?, trouver(&p.seconde)?)))
            .map(|(p, premiere, seconde)| Carte {
                dossier: chemin(items, premiere.parent_id.as_deref()),
                nom_de_copie: nom_de_la_seconde(items, seconde),
                ..carte(
                    &p.premiere,
                    TypeConflit::CreeDesDeuxCotesDifferent,
                    Some(seconde),
                    Some(premiere),
                    None,
                    None,
                    trousseau,
                )
            })
            .collect();
        Modele {
            nom_distant: String::new(),
            portee: String::new(),
            analyse_le: 0,
            compteurs: Compteurs::default(),
            cartes,
            choix: BTreeMap::new(),
            suppressions_massives: None,
            suppressions_confirmees: false,
            titres_supprimes: BTreeMap::new(),
            dossiers_retenus: Vec::new(),
            appareil_change: false,
            reunis: 0,
        }
    }

    /// Cartes sans choix.
    pub fn restantes(&self) -> usize {
        (self.cartes.iter())
            .filter(|c| !self.choix.contains_key(&c.id))
            .count()
    }

    /// Le même choix pour chaque carte qui n'en a pas ; une carte où il n'est pas permis attend.
    pub fn choisir_pour_le_reste(&mut self, choix: ChoixCarte) {
        for carte in &self.cartes {
            if carte.choix_permis().contains(&choix) {
                self.choix.entry(carte.id.clone()).or_insert(choix);
            }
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

    /// Choisit pour une carte ; un choix non permis (Fusionner sans contenu lisible) est ignoré.
    pub fn choisir(&mut self, id: &str, choix: ChoixCarte) {
        if let Some(carte) = self.cartes.iter().find(|c| c.id == id)
            && carte.choix_permis().contains(&choix)
        {
            self.choix.insert(id.to_owned(), choix);
        }
    }

    /// « Appliquer la synchronisation » : chaque conflit a un choix permis.
    pub fn peut_appliquer(&self) -> bool {
        self.restantes() == 0 && self.choix_valables()
    }

    /// Les choix déjà faits peuvent être appliqués.
    pub fn choix_valables(&self) -> bool {
        self.cartes.iter().all(|c| match self.choix.get(&c.id) {
            None => true,
            Some(ChoixCarte::Fusionner) if c.trop_longue => false,
            Some(choix) => c.choix_permis().contains(choix),
        })
    }

    /// Remplace une carte reconstruite (après « Déverrouiller et comparer ») ; un choix devenu
    /// non permis est retiré.
    pub fn remplacer_carte(&mut self, nouvelle: Carte) {
        if let Some(place) = self.cartes.iter_mut().find(|c| c.id == nouvelle.id) {
            *place = Carte {
                dossier: std::mem::take(&mut place.dossier),
                nom_de_copie: std::mem::take(&mut place.nom_de_copie),
                ..nouvelle
            };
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
                        let fusion = carte.fusion.as_ref()?;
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
    let textes =
        |blocs: &Option<Vec<Block>>| -> Vec<String> { blocs.as_deref().map(lignes_de).unwrap_or_default() };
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
    let versions = match (pc, distant) {
        (Some(pc), Some(distant)) if !verrouillee => {
            synchro::versions_du_conflit(trousseau, conflit, base, pc, distant)
        }
        _ => None,
    };
    let passages = versions.as_ref().map_or_else(Vec::new, |v| {
        (v.fusionner(&[]).points_bloquants.iter())
            .map(choix_d_office)
            .collect()
    });
    let fusion = versions.as_ref().map(|v| v.fusionner(&passages));
    let protege = |item: Option<&Item>| item.map(|i| i.encrypted.is_some());
    Carte {
        id: id.to_owned(),
        titre: pc.or(distant).map(|i| i.title.clone()).unwrap_or_default(),
        dossier: String::new(),
        nom_de_copie: String::new(),
        est_note: pc.or(distant).is_some_and(Item::est_note),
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
        a_deverrouiller: match (protege(pc), protege(distant)) {
            (Some(true), Some(false)) if verrouillee => Some(ChoixCarte::GarderPc),
            (Some(false), Some(true)) if verrouillee => Some(ChoixCarte::GarderDistant),
            _ => None,
        },
        porteur: pc.or(distant).and_then(|i| i.lock_owner_id.clone()),
        trop_longue: (fusion.as_ref()).is_some_and(|f| verifier_bornes(&f.blocs).is_err()),
        fusion,
        passages,
        versions,
        deployee: false,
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
    /// Dossiers et notes identiques en double, réunis.
    pub reunis: usize,
    /// Versions écartées par un choix, gardées dans la corbeille de ce PC.
    pub mises_de_cote: usize,
    /// Notes encore en double sur ce PC après la synchronisation.
    pub doubles: usize,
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
        if self.reunis > 0 {
            lignes.push(format!("{} élément(s) en double réuni(s)", self.reunis));
        }
        if self.mises_de_cote > 0 {
            lignes.push(format!(
                "{} version(s) écartée(s), gardée(s) dans la corbeille de ce PC",
                self.mises_de_cote
            ));
        }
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
