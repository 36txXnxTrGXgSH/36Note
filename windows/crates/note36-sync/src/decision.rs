//! Moteur de décision de la synchronisation (FR-077) : pour chaque élément, que faire ?
//!
//! Cahier des charges § 3 (DÉCIDÉ) : « inchangé / modifié d'un seul côté → copié sans question ;
//! modifié des deux côtés → conflit ; supprimé d'un côté et inchangé de l'autre → suppression
//! propagée. Les dates servent à l'affichage, jamais à décider. »
//!
//! « Inchangé » se juge **uniquement** par l'empreinte (FR-072) comparée à celle du dernier accord
//! (registre de la source, FR-076). Le PC est le côté *local*, la source (téléphone, dossier
//! partagé) le côté *distant*.
//!
//! | registre | local      | distant    | action                                   |
//! |----------|------------|------------|------------------------------------------|
//! | connu    | inchangé   | inchangé   | `Rien`                                   |
//! | connu    | modifié    | inchangé   | `CopierVersDistant`                      |
//! | connu    | inchangé   | modifié    | `CopierVersLocal`                        |
//! | connu    | modifié    | modifié    | `Rien` si identiques, sinon conflit `ModifieDesDeuxCotes` |
//! | connu    | absent     | inchangé   | `SupprimerDistant`                       |
//! | connu    | absent     | modifié    | conflit `SupprimeIciModifieLaBas`        |
//! | connu    | inchangé   | absent     | `SupprimerLocal`                         |
//! | connu    | modifié    | absent     | conflit `ModifieIciSupprimeLaBas`        |
//! | connu    | absent     | absent     | `Rien` (l'entrée du registre tombe)      |
//! | inconnu  | présent    | présent    | `Rien` si identiques, sinon conflit `CreeDesDeuxCotesDifferent` |
//! | inconnu  | présent    | absent     | `CopierVersDistant` ; avis distant : conflit `ModifieIciSupprimeLaBas` |
//! | inconnu  | absent     | présent    | `CopierVersLocal` ; avis local : conflit `SupprimeIciModifieLaBas` |
//!
//! Avec le registre, l'absence suffit à dire « supprimé » (l'élément existait au dernier accord) ;
//! sans lui (première synchro, registre perdu), seul un avis de suppression le dit, et comme rien
//! ne prouve alors que l'autre côté n'a pas changé depuis, c'est un conflit plutôt qu'une
//! suppression ou une résurrection silencieuses.
//!
//! Seuls des `Item` entrent ici : `meta-pc.json`, `config.json`, la corbeille et le journal de
//! l'IA ne sont jamais synchronisés (un élément mis à la corbeille est **absent** de la base et
//! laisse un avis de suppression, FR-074).
//!
//! Parents : un élément copié dont le parent n'existera pas de l'autre côté après le plan (parent
//! supprimé, absent, ou en conflit) est marqué [`Decision::a_la_racine`] — il est rattaché à la
//! racine des deux côtés avant toute suppression de son ancien parent ; sinon le parent copié
//! passe d'abord ([`Plan::copies_ordonnees`]).
//!
//! Coffres et fusion : un conflit indique s'il touche un élément protégé
//! ([`note36_core::coffres::porteur_de`]) ; [`fusion_proposee`] prépare la fusion paragraphe par
//! paragraphe ([`note36_core::fusion::fusionner`]) d'une note en clair, résultat provisoire
//! jusqu'à la validation de l'écran de conflits (D-020). Appliquer le plan relève de FR-080, qui
//! passe par `note36_core::coffres::faire_respecter` (D-028).

#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, BTreeSet, HashMap};

use note36_core::coffres::porteur_de;
use note36_core::empreinte::empreinte;
use note36_core::fusion::{ChoixPoint, Fusion, apparier_blocs, fusionner_avec};
use note36_core::modele::Item;

use crate::registre::Registre;

/// Ce que le plan fait d'un élément.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Action {
    /// Déjà d'accord (ou absent des deux côtés).
    Rien,
    /// La version du PC part vers la source.
    CopierVersDistant,
    /// La version de la source arrive sur le PC.
    CopierVersLocal,
    /// Supprimé sur la source : supprimé (mis à la corbeille) sur le PC.
    SupprimerLocal,
    /// Supprimé sur le PC : supprimé sur la source.
    SupprimerDistant,
    /// À trancher par l'utilisateur (écran de conflits, FR-084).
    Conflit(TypeConflit),
}

/// Les quatre sortes de conflit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TypeConflit {
    ModifieDesDeuxCotes,
    /// Supprimé sur le PC, modifié sur la source.
    SupprimeIciModifieLaBas,
    /// Modifié sur le PC, supprimé sur la source.
    ModifieIciSupprimeLaBas,
    /// Créé des deux côtés sans accord connu, contenus différents (première synchro).
    CreeDesDeuxCotesDifferent,
}

/// La décision pour un élément.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Decision {
    pub action: Action,
    /// Élément copié dont le parent n'existera pas de l'autre côté : rattaché à la racine des
    /// deux côtés (avant la suppression éventuelle de l'ancien parent).
    pub a_la_racine: bool,
    /// Conflit touchant un élément protégé (d'un côté ou de l'autre) : la fusion demande
    /// d'ouvrir le coffre.
    pub protege: bool,
}

impl Decision {
    fn simple(action: Action) -> Self {
        Self {
            action,
            a_la_racine: false,
            protege: false,
        }
    }

    /// Changement d'un seul côté (copie ou suppression propagée), appliqué sans question si
    /// l'utilisateur l'a choisi.
    pub fn est_d_un_seul_cote(&self) -> bool {
        matches!(
            self.action,
            Action::CopierVersDistant
                | Action::CopierVersLocal
                | Action::SupprimerLocal
                | Action::SupprimerDistant
        )
    }
}

/// Compteurs de l'écran de synchronisation.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Compteurs {
    /// Copiées de la source vers le PC.
    pub vers_pc: usize,
    /// Copiées du PC vers la source.
    pub vers_source: usize,
    /// Suppressions propagées, des deux côtés.
    pub supprimees: usize,
    pub conflits: usize,
}

/// Le plan d'une synchronisation : une décision par élément connu d'un côté, de l'autre ou du
/// registre.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Plan {
    pub decisions: BTreeMap<String, Decision>,
    /// Parents d'abord, pour chaque sens de copie (identifiants des copies uniquement).
    ordre_vers_distant: Vec<String>,
    ordre_vers_local: Vec<String>,
}

impl Plan {
    /// Action prévue pour `id` (`Rien` s'il n'est connu nulle part).
    pub fn action(&self, id: &str) -> Action {
        self.decisions.get(id).map_or(Action::Rien, |d| d.action)
    }

    pub fn compteurs(&self) -> Compteurs {
        let mut c = Compteurs::default();
        for decision in self.decisions.values() {
            match decision.action {
                Action::Rien => {}
                Action::CopierVersLocal => c.vers_pc += 1,
                Action::CopierVersDistant => c.vers_source += 1,
                Action::SupprimerLocal | Action::SupprimerDistant => c.supprimees += 1,
                Action::Conflit(_) => c.conflits += 1,
            }
        }
        c
    }

    /// Ce qui s'applique sans question. Option « Copier sans demander ce qui n'a changé que d'un
    /// côté » : les copies et suppressions propagées ; sans elle, rien (tout passe en revue).
    pub fn automatiques(&self, copier_sans_demander: bool) -> Vec<&str> {
        self.filtrer(|d| copier_sans_demander && d.est_d_un_seul_cote())
    }

    /// Ce que l'utilisateur doit passer en revue : les conflits, et sans l'option toutes les
    /// copies et suppressions.
    pub fn a_revoir(&self, copier_sans_demander: bool) -> Vec<&str> {
        self.filtrer(|d| match d.action {
            Action::Rien => false,
            Action::Conflit(_) => true,
            _ => !copier_sans_demander,
        })
    }

    /// Éléments distants à lire pour appliquer ou comparer : copies vers le PC et conflits
    /// présents de l'autre côté (`empreintes_distantes`).
    pub fn a_lire_distant(&self, empreintes_distantes: &BTreeMap<String, String>) -> Vec<String> {
        self.decisions
            .iter()
            .filter(|(id, d)| {
                matches!(d.action, Action::CopierVersLocal | Action::Conflit(_))
                    && empreintes_distantes.contains_key(id.as_str())
            })
            .map(|(id, _)| id.clone())
            .collect()
    }

    /// Copies dans un sens, les parents avant leurs enfants.
    pub fn copies_ordonnees(&self, vers_distant: bool) -> &[String] {
        if vers_distant {
            &self.ordre_vers_distant
        } else {
            &self.ordre_vers_local
        }
    }

    fn filtrer(&self, garder: impl Fn(&Decision) -> bool) -> Vec<&str> {
        self.decisions
            .iter()
            .filter(|(_, d)| garder(d))
            .map(|(id, _)| id.as_str())
            .collect()
    }
}

/// Décide, élément par élément, d'après les empreintes seules.
///
/// - `local` : les éléments du PC (`36note.json`, sans la corbeille) ;
/// - `distant` : ceux de la source (manifeste du pont ou dossier partagé) ;
/// - `registre` : le dernier accord avec cette source (FR-076) ;
/// - `avis_locaux` / `avis_distants` : identifiants supprimés de chaque côté (FR-074, FR-075).
pub fn decider(
    local: &[Item],
    distant: &[Item],
    registre: &Registre,
    avis_locaux: &BTreeSet<String>,
    avis_distants: &BTreeSet<String>,
) -> Plan {
    decider_sur_manifeste(
        &empreintes(local),
        &empreintes(distant),
        registre,
        avis_locaux,
        avis_distants,
        local,
        distant,
    )
}

/// Empreinte (FR-072) de chaque élément, par identifiant.
pub fn empreintes(items: &[Item]) -> BTreeMap<String, String> {
    items.iter().map(|i| (i.id.clone(), empreinte(i))).collect()
}

/// [`decider`] quand on ne connaît d'un côté que le **manifeste** (identifiants et empreintes,
/// `/api/sync/etat` du pont) : les actions ne dépendent que des empreintes ; les éléments lus
/// (`local`, `distant_lus`) servent au rattachement à la racine, à l'ordre des copies et au
/// signalement des coffres. Un premier appel sans éléments distants donne
/// [`Plan::a_lire_distant`] ; un second, avec ces éléments lus, le plan complet.
pub fn decider_sur_manifeste(
    empreintes_locales: &BTreeMap<String, String>,
    empreintes_distantes: &BTreeMap<String, String>,
    registre: &Registre,
    avis_locaux: &BTreeSet<String>,
    avis_distants: &BTreeSet<String>,
    local: &[Item],
    distant_lus: &[Item],
) -> Plan {
    let locaux: HashMap<&str, &Item> = local.iter().map(|i| (i.id.as_str(), i)).collect();
    let distants: HashMap<&str, &Item> = distant_lus.iter().map(|i| (i.id.as_str(), i)).collect();
    let mut ids: BTreeSet<&str> = empreintes_locales
        .keys()
        .chain(empreintes_distantes.keys())
        .map(String::as_str)
        .collect();
    ids.extend(registre.elements.keys().map(String::as_str));

    let mut decisions = BTreeMap::new();
    for id in ids {
        let l = empreintes_locales.get(id).map(String::as_str);
        let d = empreintes_distantes.get(id).map(String::as_str);
        let action = match registre.elements.get(id) {
            Some(accord) => avec_accord(&accord.empreinte, l, d),
            None => sans_accord(l, d, avis_locaux.contains(id), avis_distants.contains(id)),
        };
        let mut decision = Decision::simple(action);
        if matches!(action, Action::Conflit(_)) {
            decision.protege = porteur_de(local, id).is_some() || porteur_de(distant_lus, id).is_some();
        }
        decisions.insert(id.to_owned(), decision);
    }

    let presents_locaux: BTreeSet<&str> = empreintes_locales.keys().map(String::as_str).collect();
    let presents_distants: BTreeSet<&str> = empreintes_distantes.keys().map(String::as_str).collect();
    rattacher_les_orphelins(
        &mut decisions,
        &locaux,
        &distants,
        &presents_locaux,
        &presents_distants,
    );
    couper_les_boucles(&mut decisions, &locaux, &distants);
    let ordre_vers_distant = parents_d_abord(&decisions, Action::CopierVersDistant, &locaux);
    let ordre_vers_local = parents_d_abord(&decisions, Action::CopierVersLocal, &distants);
    Plan {
        decisions,
        ordre_vers_distant,
        ordre_vers_local,
    }
}

fn modifie(cote: &str, accord: &str) -> bool {
    cote != accord
}

fn avec_accord(accord: &str, l: Option<&str>, d: Option<&str>) -> Action {
    match (l, d) {
        (None, None) => Action::Rien,
        (Some(l), Some(d)) => match (modifie(l, accord), modifie(d, accord)) {
            (false, false) => Action::Rien,
            (true, false) => Action::CopierVersDistant,
            (false, true) => Action::CopierVersLocal,
            (true, true) if l == d => Action::Rien,
            (true, true) => Action::Conflit(TypeConflit::ModifieDesDeuxCotes),
        },
        (None, Some(d)) if modifie(d, accord) => Action::Conflit(TypeConflit::SupprimeIciModifieLaBas),
        (None, Some(_)) => Action::SupprimerDistant,
        (Some(l), None) if modifie(l, accord) => Action::Conflit(TypeConflit::ModifieIciSupprimeLaBas),
        (Some(_), None) => Action::SupprimerLocal,
    }
}

fn sans_accord(l: Option<&str>, d: Option<&str>, avis_local: bool, avis_distant: bool) -> Action {
    match (l, d) {
        (None, None) => Action::Rien,
        (Some(l), Some(d)) if l == d => Action::Rien,
        (Some(_), Some(_)) => Action::Conflit(TypeConflit::CreeDesDeuxCotesDifferent),
        (Some(_), None) if avis_distant => Action::Conflit(TypeConflit::ModifieIciSupprimeLaBas),
        (Some(_), None) => Action::CopierVersDistant,
        (None, Some(_)) if avis_local => Action::Conflit(TypeConflit::SupprimeIciModifieLaBas),
        (None, Some(_)) => Action::CopierVersLocal,
    }
}

/// Le parent `parent` existera-t-il **de l'autre côté** (destination de la copie) une fois le
/// plan appliqué ?
fn parent_assure(
    parent: &str,
    vers_distant: bool,
    decisions: &BTreeMap<String, Decision>,
    destination: &BTreeSet<&str>,
) -> bool {
    let present = destination.contains(parent);
    match decisions.get(parent).map(|d| d.action) {
        Some(Action::CopierVersDistant) => vers_distant || present,
        Some(Action::CopierVersLocal) => !vers_distant || present,
        Some(Action::SupprimerDistant) => !vers_distant && present,
        Some(Action::SupprimerLocal) => vers_distant && present,
        // Un parent en conflit n'est assuré que s'il est déjà là ; s'il est rattaché à la racine,
        // il existe toujours.
        Some(Action::Conflit(_)) | Some(Action::Rien) | None => present,
    }
}

/// Marque `a_la_racine` les copies dont le parent n'existera pas de l'autre côté. Un parent
/// copié existe toujours à l'arrivée, même s'il est lui-même rattaché à la racine : un seul
/// passage suffit. Une copie dont l'élément n'a pas été lu (premier appel sur manifeste) n'est
/// pas encore examinée.
fn rattacher_les_orphelins(
    decisions: &mut BTreeMap<String, Decision>,
    locaux: &HashMap<&str, &Item>,
    distants: &HashMap<&str, &Item>,
    presents_locaux: &BTreeSet<&str>,
    presents_distants: &BTreeSet<&str>,
) {
    let copies: Vec<(String, bool, Option<String>)> = decisions
        .iter()
        .filter_map(|(id, d)| {
            let (vers_distant, source) = match d.action {
                Action::CopierVersDistant => (true, locaux),
                Action::CopierVersLocal => (false, distants),
                _ => return None,
            };
            let item = source.get(id.as_str())?;
            Some((id.clone(), vers_distant, item.parent_id.clone()))
        })
        .collect();
    for (id, vers_distant, parent) in copies {
        let Some(parent) = parent else { continue };
        let destination = if vers_distant {
            presents_distants
        } else {
            presents_locaux
        };
        if !parent_assure(&parent, vers_distant, decisions, destination)
            && let Some(decision) = decisions.get_mut(&id)
        {
            decision.a_la_racine = true;
        }
    }
}

/// Deux dossiers mis l'un dans l'autre, chacun de son côté : copiés tels quels, ils formeraient une
/// boucle que plus rien ne relie à la racine. Une des copies de la boucle va à la racine.
fn couper_les_boucles(
    decisions: &mut BTreeMap<String, Decision>,
    locaux: &HashMap<&str, &Item>,
    distants: &HashMap<&str, &Item>,
) {
    let copies: Vec<String> = (decisions.iter())
        .filter(|(_, d)| matches!(d.action, Action::CopierVersLocal | Action::CopierVersDistant))
        .map(|(id, _)| id.clone())
        .collect();
    for id in copies {
        // Le dossier de chacun après la synchro ; un conflit reste d'abord tel quel des deux côtés.
        let parent = |id: &str, la_bas: bool| {
            let decision = decisions.get(id).filter(|d| !d.a_la_racine)?;
            let source = match decision.action {
                Action::CopierVersLocal => distants,
                Action::Conflit(_) if la_bas => distants,
                _ => locaux,
            };
            source.get(id).and_then(|i| i.parent_id.as_deref())
        };
        let boucle = [false, true]
            .iter()
            .any(|cote| dans_une_boucle(&id, decisions.len(), |id| parent(id, *cote)));
        if boucle && let Some(decision) = decisions.get_mut(&id) {
            decision.a_la_racine = true;
        }
    }
}

/// En remontant de dossier en dossier (`parent`) parmi `nombre` éléments, `id` se retrouve-t-il ?
fn dans_une_boucle<'a>(id: &'a str, nombre: usize, parent: impl Fn(&str) -> Option<&'a str>) -> bool {
    std::iter::successors(parent(id), |p| parent(p))
        .take(nombre)
        .any(|p| p == id)
}

/// Copies de l'action donnée, chaque parent copié avant ses enfants (profondeur dans l'état
/// source, puis identifiant).
fn parents_d_abord(
    decisions: &BTreeMap<String, Decision>,
    action: Action,
    source: &HashMap<&str, &Item>,
) -> Vec<String> {
    let profondeur = |id: &str| {
        let mut n = 0usize;
        let mut courant = source.get(id).and_then(|i| i.parent_id.as_deref());
        while let Some(parent) = courant {
            n += 1;
            if n > source.len() {
                break;
            }
            courant = source.get(parent).and_then(|i| i.parent_id.as_deref());
        }
        n
    };
    let mut ids: Vec<(usize, &String)> = decisions
        .iter()
        .filter(|(_, d)| d.action == action)
        .map(|(id, _)| (profondeur(id), id))
        .collect();
    ids.sort();
    ids.into_iter().map(|(_, id)| id.clone()).collect()
}

/// Deux versions lisibles d'une même note, et leur ancêtre commun s'il est connu (base du registre,
/// FR-076) : de quoi refaire la fusion à chaque choix de l'utilisateur. Rien n'est écrit.
#[derive(Debug, Clone, PartialEq)]
pub struct Versions {
    base: Option<Item>,
    distant: Item,
    pc: Item,
}

impl Versions {
    /// `None` quand la fusion paragraphe par paragraphe ne s'applique pas : suppression d'un côté,
    /// dossier, ou contenu chiffré (il faut d'abord ouvrir le coffre).
    pub fn de(conflit: TypeConflit, base: Option<&Item>, pc: &Item, distant: &Item) -> Option<Self> {
        let deux_versions = matches!(
            conflit,
            TypeConflit::ModifieDesDeuxCotes | TypeConflit::CreeDesDeuxCotesDifferent
        );
        let lisible = |i: &Item| i.est_note() && i.encrypted.is_none();
        if !deux_versions || !lisible(pc) || !lisible(distant) {
            return None;
        }
        // Une base chiffrée ne sert pas d'ancêtre : fusion à deux voies.
        let base = base.filter(|b| b.encrypted.is_none()).cloned();
        let mut pc = pc.clone();
        if base.is_none() {
            // Écrites chacune de leur côté : leurs paragraphes identiques ne se répètent pas.
            pc.blocks = apparier_blocs(&distant.blocks, &pc.blocks);
        }
        Some(Self {
            base,
            distant: distant.clone(),
            pc,
        })
    }

    /// La fusion, avec ce que l'utilisateur garde à chaque point bloquant ([`fusionner_avec`]).
    pub fn fusionner(&self, choix: &[ChoixPoint]) -> Fusion {
        fusionner_avec(self.base.as_ref(), &self.distant, &self.pc, choix)
    }
}
