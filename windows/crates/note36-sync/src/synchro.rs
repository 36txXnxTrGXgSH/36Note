//! Moteur commun de la synchronisation (FR-080 dossier partagé, FR-083 téléphone) : analyser
//! l'autre côté, décider (FR-077), appliquer, puis tenir le registre (FR-076).
//!
//! L'autre côté est vu à travers le trait [`Distant`] : un dossier partagé
//! ([`crate::synchro_dossier::DistantDossier`]) ou le pont du téléphone (FR-083).
//!
//! Application, dans cet ordre :
//! 1. images des éléments qui arrivent sur le PC lues et décidées ([`image_a_ecrire`], FR-107),
//!    sans rien écrire ;
//! 2. **une transaction** `Magasin::modifier` : éléments copiés vers le PC, rattachements à la
//!    racine, puis la règle des coffres sur l'état final (`coffres::faire_respecter`, D-028) —
//!    un coffre fermé refuse tout, **avant** que l'autre côté soit touché ; les images
//!    **nouvelles** sont posées dans la transaction, une fois la règle passée, et effacées si
//!    elle échoue (comme l'import, FR-017) ; les remplacements viennent après (l'ancienne image
//!    reste si l'un échoue) ; un élément changé sur le PC depuis l'analyse est écarté (D-037) ;
//! 3. suppressions propagées sur le PC, vers la corbeille (origine « synchro ») ; un dossier dont
//!    un descendant n'est pas supprimé lui aussi est gardé (passé en revue) ;
//! 4. envoi à l'autre côté (écritures avec l'empreinte attendue, suppressions, images) ; un
//!    refus (409) laisse l'élément pour une nouvelle analyse ;
//! 5. [`Distant::conclure`] (avis de suppression, registre d'appareil du dossier partagé…), puis
//!    le registre de la source, **en dernier** et seulement si rien n'a été refusé.
//!
//! Garde-fous (D-032) :
//! - **liste complète** : l'autre côté déclare le nombre de ses éléments et l'empreinte de leur
//!   liste ([`empreinte_liste`]) ; une déclaration absente ou qui ne correspond pas à la liste
//!   reçue arrête la synchro avant toute écriture ([`ErreurSynchro::ListeIncomplete`]) ;
//! - **seuil de suppressions** : plus de [`SUPPRESSIONS_MAX`] éléments, ou plus de 20 % de la base
//!   d'un côté avec au moins trois suppressions (D-035) → aucune suppression sans confirmation ([`suppressions_massives`]) ; le reste du
//!   plan s'applique ;
//! - **forme stockée seulement** : rien ne part vers l'autre côté ni dans le registre avec les
//!   blocs en clair d'un élément protégé ([`verifier_forme_stockee`]).
//!
//! Garde-fous (D-037) :
//! - **pas d'écrasement silencieux** : chaque élément du PC est comparé, juste avant d'être
//!   touché, à son empreinte de l'analyse ([`Analyse::empreintes_locales`]) ; s'il a changé
//!   (saisie, écriture IA pendant la revue), rien n'est écrit pour lui
//!   ([`Rapport::modifies_depuis_analyse`]), il ressort en conflit à l'analyse suivante ;
//! - **appareil reconnu** : l'identifiant de l'appareil de l'autre côté est inscrit dans le
//!   registre ; s'il change, le registre est ignoré pour cette synchro
//!   ([`Analyse::appareil_change`]) : aucune absence ne vaut suppression.
//!
//! Une synchro interrompue n'importe où reprend sans perte ni doublon : ce qui a déjà été copié
//! est identique des deux côtés (accord sans rien refaire), le reste est recopié, et l'ancien
//! registre est encore là.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use note36_core::coffres::{self, ErreurCoffre, Releve};
use note36_core::corbeille::{ErreurCorbeille, Origine};
use note36_core::empreinte::empreinte;
use note36_core::fusion::Fusion;
use note36_core::images::{self, ErreurImage};
use note36_core::magasin::{ErreurMagasin, Magasin};
use note36_core::modele::Block;
use note36_core::modele::Item;
use note36_core::operations::Operations;
use note36_core::suppressions::{self, AvisSuppression};
use note36_core::trousseau::{ErreurAcces, Trousseau};

use crate::decision::{Action, Compteurs, Plan, TypeConflit, decider_sur_manifeste, empreintes};
use crate::mode_fichier::ErreurSync;
use crate::pont::ErreurPont;
use crate::registre::{self, ErreurRegistre, Registre};

/// Erreurs d'une synchronisation. Aucune ne cite un contenu de note.
#[derive(Debug, thiserror::Error)]
pub enum ErreurSynchro {
    #[error(transparent)]
    Magasin(#[from] ErreurMagasin),
    #[error(transparent)]
    Registre(#[from] ErreurRegistre),
    #[error(transparent)]
    Dossier(#[from] ErreurSync),
    /// Règle des coffres (D-028) : rien n'a été écrit sur le PC ni de l'autre côté.
    #[error(transparent)]
    Coffre(#[from] ErreurCoffre),
    #[error(transparent)]
    Corbeille(#[from] ErreurCorbeille),
    #[error(transparent)]
    Image(#[from] ErreurImage),
    #[error(transparent)]
    Pont(#[from] ErreurPont),
    /// Coffre fermé ou contenu protégé illisible (résolution d'un conflit protégé).
    #[error(transparent)]
    Acces(#[from] ErreurAcces),
    /// La résolution demandée ne porte pas sur un conflit de l'analyse.
    #[error("{0} n'est pas un conflit de cette analyse")]
    PasUnConflit(String),
    /// D-032 : liste distante absente, incomplète ou tronquée ; rien n'a été fait.
    #[error(
        "liste des éléments de l'autre côté incomplète ({0}) : synchronisation arrêtée sans rien modifier"
    )]
    ListeIncomplete(String),
    /// D-032 : un élément protégé allait partir avec ses blocs en clair.
    #[error("élément protégé {0} en clair : rien n'est envoyé")]
    FormeEnClair(String),
    /// Interruption simulée par les tests.
    #[error("synchronisation interrompue")]
    Interrompue,
}

pub type Resultat<T> = Result<T, ErreurSynchro>;

/// Au-delà, des suppressions demandent confirmation (D-032) ; de même au-delà de 20 % d'une base
/// à partir de trois suppressions (D-035, [`massif`]).
pub const SUPPRESSIONS_MAX: usize = 10;

/// Liste déclarée par l'autre côté (D-032).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListeDeclaree {
    pub nombre: usize,
    pub empreinte: String,
}

/// Empreinte d'une liste d'éléments (D-032) : SHA-256, en hexadécimal minuscule, de
/// `<id>:<empreinte>\n` pour chaque élément, par identifiant croissant (ordre des octets ; les
/// identifiants sont en ASCII). Même calcul côté Android (`SyncApi.empreinteListe`).
pub fn empreinte_liste(empreintes: &BTreeMap<String, String>) -> String {
    use sha2::{Digest, Sha256};
    let mut condensat = Sha256::new();
    for (id, valeur) in empreintes {
        condensat.update(id.as_bytes());
        condensat.update(b":");
        condensat.update(valeur.as_bytes());
        condensat.update(b"\n");
    }
    condensat.finalize().iter().map(|o| format!("{o:02x}")).collect()
}

/// D-032 : un élément protégé (dans un coffre) ne circule que chiffré.
pub fn verifier_forme_stockee(item: &Item) -> Resultat<()> {
    if item.lock_owner_id.is_some() && !item.blocks.is_empty() {
        return Err(ErreurSynchro::FormeEnClair(item.id.clone()));
    }
    Ok(())
}

/// Suppressions d'un plan qui demandent confirmation (D-032).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SuppressionsMassives {
    /// Sur le PC.
    pub locales: Vec<String>,
    /// De l'autre côté.
    pub distantes: Vec<String>,
}

/// Suppressions qui, d'un côté, demandent confirmation (D-032 précisé par D-035).
pub const SUPPRESSIONS_PROPORTION_MIN: usize = 3;

/// Plus de [`SUPPRESSIONS_MAX`] suppressions, ou plus de 20 % de la base avec au moins
/// [`SUPPRESSIONS_PROPORTION_MIN`] suppressions (D-035).
pub fn massif(n: usize, taille: usize) -> bool {
    n > SUPPRESSIONS_MAX || (n >= SUPPRESSIONS_PROPORTION_MIN && n * 5 > taille)
}

/// Les suppressions acceptées dépassent-elles le seuil d'un côté ? Alors toutes (des deux côtés)
/// sont rendues, pour être montrées avant confirmation.
pub fn suppressions_massives(analyse: &Analyse, acceptes: &BTreeSet<String>) -> Option<SuppressionsMassives> {
    let du_type = |action: Action| -> Vec<String> {
        analyse
            .plan
            .decisions
            .iter()
            .filter(|(id, d)| d.action == action && acceptes.contains(*id))
            .map(|(id, _)| id.clone())
            .collect()
    };
    let locales = du_type(Action::SupprimerLocal);
    let distantes = du_type(Action::SupprimerDistant);
    (massif(locales.len(), analyse.taille_locale)
        || massif(distantes.len(), analyse.etat_distant.empreintes.len()))
    .then_some(SuppressionsMassives { locales, distantes })
}

/// Ce que l'autre côté montre de lui-même.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct EtatDistant {
    /// Empreinte (FR-072) de chaque élément, par identifiant.
    pub empreintes: BTreeMap<String, String>,
    /// Identifiants supprimés de l'autre côté (avis).
    pub avis: BTreeSet<String>,
    /// Versions concurrentes d'un élément (copies de conflit d'un service cloud).
    pub concurrentes: Vec<Item>,
    /// Nombre et empreinte de la liste, déclarés par l'autre côté (D-032) ; `None` : non
    /// déclarée, la synchro s'arrête.
    pub liste: Option<ListeDeclaree>,
    /// Identifiant de l'appareil de l'autre côté (téléphone), s'il en annonce un (D-037).
    pub appareil: Option<String>,
}

impl EtatDistant {
    /// Remplit `liste` d'après les empreintes (côté qui se décrit lui-même).
    pub fn declarer_liste(&mut self) {
        self.liste = Some(ListeDeclaree {
            nombre: self.empreintes.len(),
            empreinte: empreinte_liste(&self.empreintes),
        });
    }

    /// D-032 : la liste reçue est-elle celle que l'autre côté a déclarée ?
    pub fn verifier_liste(&self) -> Resultat<()> {
        let Some(liste) = &self.liste else {
            return Err(ErreurSynchro::ListeIncomplete("liste non déclarée".into()));
        };
        if liste.nombre != self.empreintes.len() {
            return Err(ErreurSynchro::ListeIncomplete(format!(
                "{} éléments reçus sur {} annoncés",
                self.empreintes.len(),
                liste.nombre
            )));
        }
        if liste.empreinte != empreinte_liste(&self.empreintes) {
            return Err(ErreurSynchro::ListeIncomplete(
                "empreinte de la liste différente".into(),
            ));
        }
        Ok(())
    }
}

/// Ce qui part vers l'autre côté.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Envoi {
    /// Élément tel que stocké et empreinte attendue de l'autre côté (`None` : absent).
    pub ecrire: Vec<(Item, Option<String>)>,
    /// Identifiant et empreinte attendue.
    pub supprimer: Vec<(String, String)>,
    /// Contenu chiffré `.img` des images des éléments écrits.
    pub images: BTreeMap<String, String>,
    /// Parent connu (base du registre) de chaque élément à supprimer : l'autre côté découpe ses
    /// envois par sous-arbres entiers, les enfants avant leur dossier (D-037).
    pub parents: BTreeMap<String, Option<String>>,
}

impl Envoi {
    pub fn est_vide(&self) -> bool {
        self.ecrire.is_empty() && self.supprimer.is_empty()
    }
}

/// Ce que l'autre côté a refusé (409), par identifiant, avec la raison.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Retour {
    pub refuses: BTreeMap<String, String>,
    /// Parmi `refuses`, ceux qui ne sont **pas partis** (trop volumineux pour l'autre côté,
    /// FR-112) : l'autre côté ne les a pas vus, leur accord précédent reste valable et ils
    /// n'empêchent pas d'enregistrer celui des autres.
    pub non_envoyes: BTreeSet<String>,
}

/// Fin d'une synchronisation réussie, transmise à [`Distant::conclure`].
#[derive(Debug, Clone, Copy)]
pub struct Conclusion<'a> {
    /// Avis de suppression du PC.
    pub avis_locaux: &'a [AvisSuppression],
    /// Empreintes convenues des deux côtés après la synchro.
    pub accordees: &'a BTreeMap<String, String>,
    pub maintenant: i64,
}

/// L'autre côté d'une synchronisation.
pub trait Distant {
    fn etat(&mut self) -> Resultat<EtatDistant>;
    /// Éléments tels que stockés de l'autre côté (les absents sont omis).
    fn lire(&mut self, ids: &[String]) -> Resultat<Vec<Item>>;
    /// Contenu chiffré `.img` d'une image, `None` si absente.
    fn lire_image(&mut self, id: &str) -> Resultat<Option<String>>;
    fn appliquer(&mut self, envoi: &Envoi) -> Resultat<Retour>;
    /// Après l'application, avant le registre de la source.
    fn conclure(&mut self, _fin: &Conclusion<'_>) -> Resultat<()> {
        Ok(())
    }
}

/// Résultat de l'analyse : le plan et de quoi l'appliquer.
#[derive(Debug, Clone)]
pub struct Analyse {
    pub source: String,
    pub plan: Plan,
    pub etat_distant: EtatDistant,
    /// Éléments distants lus (copies vers le PC, conflits).
    pub distants: BTreeMap<String, Item>,
    /// Versions concurrentes qui diffèrent des deux côtés : proposées en conflit.
    pub concurrentes: Vec<Item>,
    /// Éléments du PC au moment de l'analyse (seuil de suppressions, D-032).
    pub taille_locale: usize,
    /// Empreinte de chaque élément du PC au moment de l'analyse : un élément changé depuis
    /// (saisie, écriture IA pendant la revue) n'est pas écrasé, il ressort en conflit (D-037).
    pub empreintes_locales: BTreeMap<String, String>,
    /// L'appareil de l'autre côté n'est plus celui du registre (réinstallation, autre
    /// téléphone) : le registre a été ignoré, aucune absence ne vaut suppression (D-037).
    pub appareil_change: bool,
}

/// Ce que l'application a fait.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Rapport {
    /// [`appliquer`] : les compteurs du plan. [`resoudre_conflit`] : ce que la résolution a
    /// réellement écrit (version copiée sur le PC, envois acceptés de l'autre côté — copie
    /// « (PC) » comprise —, suppressions des deux côtés), pour le bilan (FR-128).
    pub compteurs: Compteurs,
    /// Actions appliquées, par identifiant.
    pub appliques: BTreeSet<String>,
    /// Refusés par l'autre côté (409) : une nouvelle analyse est à proposer.
    pub refuses: BTreeMap<String, String>,
    /// Restés à trancher ou à passer en revue (conflits, changements non acceptés, dossiers
    /// gardés parce qu'un descendant reste).
    pub en_attente: BTreeSet<String>,
    /// Le registre de la source a été mis à jour (rien n'a été refusé).
    pub registre_mis_a_jour: bool,
    /// Suppressions retenues faute de confirmation (D-032) : à montrer, puis à confirmer.
    pub suppressions_retenues: Option<SuppressionsMassives>,
    /// Changés sur le PC depuis l'analyse : rien n'est écrit pour eux, ils ressortent en conflit
    /// à la prochaine analyse (D-037).
    pub modifies_depuis_analyse: BTreeSet<String>,
}

/// Images d'un élément : `imageIds` (seuls visibles d'une note chiffrée) et blocs en clair.
pub fn images_de(item: &Item) -> BTreeSet<String> {
    let mut ids: BTreeSet<String> = item.image_ids.iter().cloned().collect();
    ids.extend(images::referencees(&item.blocks));
    ids
}

/// Image reçue avec l'écriture à faire (FR-107).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageRecue {
    pub id: String,
    pub contenu: String,
    pub remplacer: bool,
}

/// Clés des images d'un élément, lues dans ses blocs — images des cellules comprises (FR-141) —
/// (en clair, ou déchiffrés si son coffre est ouvert) ; vide pour une note protégée et fermée.
fn cles_images(trousseau: &Trousseau, item: &Item) -> HashMap<String, String> {
    let blocs = trousseau.blocs_de(item).unwrap_or_default();
    images::references_des_blocs(&blocs)
        .map(|r| (r.id.clone(), r.key.clone()))
        .collect()
}

/// FR-107 : l'image reçue doit-elle être écrite ? Absente : posée. Présente : remplacée
/// seulement si son **contenu déchiffré** diffère (clé connue par le bloc) ; clé inconnue (coffre
/// fermé), seulement si l'empreinte de l'image chiffrée change. Une image reçue qui ne se
/// déchiffre pas avec la clé du bloc ne remplace jamais une image locale lisible.
pub fn image_a_ecrire(
    dossier_donnees: &std::path::Path,
    id: &str,
    recu: &str,
    cle: Option<&str>,
) -> Resultat<Option<bool>> {
    use note36_core::chiffrement::{Cle, dechiffrer};
    use sha2::{Digest, Sha256};
    let Some(actuel) = images::lire_chiffre(dossier_donnees, id)? else {
        return Ok(Some(false));
    };
    if actuel == recu {
        return Ok(None);
    }
    let cle = cle.and_then(|c| Cle::depuis_base64(c).ok());
    let changer = match cle {
        Some(cle) => match (dechiffrer(&cle, &actuel).ok(), dechiffrer(&cle, recu).ok()) {
            (_, None) => false,
            (None, Some(_)) => true,
            (Some(a), Some(b)) => a != b,
        },
        None => Sha256::digest(actuel.as_bytes()) != Sha256::digest(recu.as_bytes()),
    };
    Ok(changer.then_some(true))
}

/// Lit de l'autre côté les images d'un élément qui arrive et décide de chacune ; rien n'est
/// écrit ici.
fn preparer_images(
    trousseau: &Trousseau,
    dossier_donnees: &std::path::Path,
    item: &Item,
    distant: &mut dyn Distant,
) -> Resultat<Vec<ImageRecue>> {
    let cles = cles_images(trousseau, item);
    let mut recues = Vec::new();
    for image in images_de(item) {
        let Some(contenu) = distant.lire_image(&image)? else {
            continue;
        };
        if let Some(remplacer) = image_a_ecrire(
            dossier_donnees,
            &image,
            &contenu,
            cles.get(&image).map(String::as_str),
        )? {
            recues.push(ImageRecue {
                id: image,
                contenu,
                remplacer,
            });
        }
    }
    Ok(recues)
}

#[cfg(test)]
thread_local! {
    /// Tests : la pose de l'image de cet identifiant échoue (disque plein simulé).
    pub(crate) static ECHEC_POSE_IMAGE: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

/// Pose les images **nouvelles**, dans la transaction des notes, une fois la règle des coffres
/// passée (comme l'import, FR-017) ; rend les identifiants posés, à effacer si l'écriture des
/// notes échoue. Une image qui ne peut être posée fait échouer la transaction : rien n'est
/// écrit, la synchro suivante recommence.
fn poser_nouvelles(
    dossier_donnees: &std::path::Path,
    recues: &[ImageRecue],
    posees: &mut Vec<String>,
) -> Resultat<()> {
    for image in recues.iter().filter(|i| !i.remplacer) {
        #[cfg(test)]
        if ECHEC_POSE_IMAGE.with(|e| e.borrow().as_deref() == Some(image.id.as_str())) {
            return Err(ErreurSynchro::Image(ErreurImage::IdInvalide {
                id: image.id.clone(),
            }));
        }
        if images::reposer_chiffre(dossier_donnees, &image.id, &image.contenu)? {
            posees.push(image.id.clone());
        }
    }
    Ok(())
}

/// Remplace les images changées, **après** la transaction : l'ancienne, lisible, reste en place
/// si le remplacement échoue.
fn remplacer_images(dossier_donnees: &std::path::Path, recues: &[ImageRecue]) -> Resultat<()> {
    for image in recues.iter().filter(|i| i.remplacer) {
        images::remplacer_chiffre(dossier_donnees, &image.id, &image.contenu)?;
    }
    Ok(())
}

/// Identifiants du plan dont l'élément du PC a changé depuis l'analyse (D-037).
fn changes_depuis_analyse(analyse: &Analyse, actuels: &[Item]) -> BTreeSet<String> {
    let index: HashMap<&str, &Item> = actuels.iter().map(|i| (i.id.as_str(), i)).collect();
    analyse
        .plan
        .decisions
        .iter()
        .filter(|(_, d)| d.action != Action::Rien)
        .filter(|(id, _)| {
            index.get(id.as_str()).map(|i| empreinte(i)) != analyse.empreintes_locales.get(*id).cloned()
        })
        .map(|(id, _)| id.clone())
        .collect()
}

/// Analyse : état distant, plan sur les empreintes, lecture des seuls éléments à copier ou à
/// comparer, versions concurrentes reconnues.
pub fn analyser(magasin: &Magasin, source: &str, distant: &mut dyn Distant) -> Resultat<Analyse> {
    let local = magasin.lire()?;
    let avis_locaux: BTreeSet<String> = suppressions::lire(magasin)?.into_iter().map(|a| a.id).collect();
    let mut registre: Registre = registre::lire_registre(magasin, source)?;
    let etat = distant.etat()?;
    etat.verifier_liste()?;
    let empreintes_locales = empreintes(&local);
    // D-037 : un autre appareil (réinstallation, autre téléphone) que celui du registre → le
    // registre ne vaut pas pour lui ; première synchro, aucune absence ne vaut suppression.
    let appareil_change = matches!((&registre.appareil, &etat.appareil), (Some(a), Some(b)) if a != b);
    if appareil_change {
        registre = Registre::default();
    }

    let premier = decider_sur_manifeste(
        &empreintes_locales,
        &etat.empreintes,
        &registre,
        &avis_locaux,
        &etat.avis,
        &local,
        &[],
    );
    let mut a_lire = premier.a_lire_distant(&etat.empreintes);

    // Copie concurrente différente des deux versions : conflit proposé.
    let concurrentes: Vec<Item> = etat
        .concurrentes
        .iter()
        .filter(|c| {
            let e = empreinte(c);
            etat.empreintes.get(&c.id) != Some(&e) && empreintes_locales.get(&c.id) != Some(&e)
        })
        .cloned()
        .collect();
    for c in &concurrentes {
        if etat.empreintes.contains_key(&c.id) && !a_lire.contains(&c.id) {
            a_lire.push(c.id.clone());
        }
    }
    let lus = distant.lire(&a_lire)?;
    let mut plan = decider_sur_manifeste(
        &empreintes_locales,
        &etat.empreintes,
        &registre,
        &avis_locaux,
        &etat.avis,
        &local,
        &lus,
    );
    for c in &concurrentes {
        let decision = plan
            .decisions
            .entry(c.id.clone())
            .or_insert(crate::decision::Decision {
                action: Action::Rien,
                a_la_racine: false,
                protege: false,
            });
        if !matches!(decision.action, Action::Conflit(_)) {
            decision.action = Action::Conflit(TypeConflit::ModifieDesDeuxCotes);
            decision.a_la_racine = false;
            decision.protege = c.encrypted.is_some();
        }
    }
    Ok(Analyse {
        source: source.to_owned(),
        plan,
        distants: lus.into_iter().map(|i| (i.id.clone(), i)).collect(),
        etat_distant: etat,
        concurrentes,
        taille_locale: local.len(),
        empreintes_locales,
        appareil_change,
    })
}

/// Analyse puis applique : avec `copier_sans_demander`, tout ce qui n'a changé que d'un côté ;
/// sinon rien (tout passe en revue, l'analyse est rendue). Synchro automatique : des
/// suppressions au-delà du seuil sont retenues ([`Rapport::suppressions_retenues`]).
pub fn synchroniser(
    magasin: &Magasin,
    trousseau: &Trousseau,
    source: &str,
    distant: &mut dyn Distant,
    copier_sans_demander: bool,
    maintenant: i64,
) -> Resultat<(Analyse, Rapport)> {
    let analyse = analyser(magasin, source, distant)?;
    let acceptes: BTreeSet<String> = analyse
        .plan
        .automatiques(copier_sans_demander)
        .into_iter()
        .map(str::to_owned)
        .collect();
    let rapport = appliquer(
        magasin, trousseau, &analyse, &acceptes, false, distant, maintenant,
    )?;
    Ok((analyse, rapport))
}

fn profondeur(id: &str, index: &HashMap<&str, &Item>) -> usize {
    let mut n = 0;
    let mut courant = index.get(id).and_then(|i| i.parent_id.as_deref());
    while let Some(parent) = courant {
        n += 1;
        if n > index.len() {
            break;
        }
        courant = index.get(parent).and_then(|i| i.parent_id.as_deref());
    }
    n
}

/// Applique les actions `acceptes` d'une analyse (seules les copies et suppressions propagées
/// s'appliquent ici ; un conflit se tranche dans l'écran de conflits).
///
/// `suppressions_confirmees` : la liste de [`suppressions_massives`] a été montrée et acceptée.
/// Sinon, au-delà du seuil, aucune suppression n'est faite (D-032).
pub fn appliquer(
    magasin: &Magasin,
    trousseau: &Trousseau,
    analyse: &Analyse,
    acceptes: &BTreeSet<String>,
    suppressions_confirmees: bool,
    distant: &mut dyn Distant,
    maintenant: i64,
) -> Resultat<Rapport> {
    let plan = &analyse.plan;
    let mut rapport = Rapport::default();
    let mut retenues: BTreeSet<String> = BTreeSet::new();
    if !suppressions_confirmees && let Some(massives) = suppressions_massives(analyse, acceptes) {
        retenues.extend(massives.locales.iter().chain(&massives.distantes).cloned());
        rapport.suppressions_retenues = Some(massives);
    }
    // D-037 : ce qui a changé sur le PC depuis l'analyse n'est pas touché (vérifié encore dans
    // la transaction pour ce qui arrive).
    rapport.modifies_depuis_analyse = changes_depuis_analyse(analyse, &magasin.lire()?);
    let modifies = rapport.modifies_depuis_analyse.clone();
    let accepte = |id: &str, action: Action| {
        acceptes.contains(id) && !retenues.contains(id) && !modifies.contains(id) && plan.action(id) == action
    };
    let dossier_donnees = magasin.emplacement().racine().to_path_buf();

    // 1-2. Vers le PC : une transaction avec la règle des coffres ; les images nouvelles posées
    // dans la transaction, les remplacements après (FR-107, D-037).
    let mut arrivees: Vec<Item> = Vec::new();
    let mut images_recues: Vec<ImageRecue> = Vec::new();
    for id in plan.copies_ordonnees(false) {
        if !accepte(id, Action::CopierVersLocal) {
            continue;
        }
        let Some(item) = analyse.distants.get(id) else {
            continue;
        };
        let mut item = item.clone();
        if plan.decisions[id].a_la_racine {
            item.parent_id = None;
        }
        images_recues.extend(preparer_images(trousseau, &dossier_donnees, &item, distant)?);
        arrivees.push(item);
    }
    let racines_locales: BTreeSet<&str> = plan
        .decisions
        .iter()
        .filter(|(id, d)| d.a_la_racine && accepte(id, Action::CopierVersDistant))
        .map(|(id, _)| id.as_str())
        .collect();
    if !arrivees.is_empty() || !racines_locales.is_empty() {
        let mut posees: Vec<String> = Vec::new();
        let issue = magasin.modifier(|base| {
            let releve = Releve::de(base);
            // Encore la même version qu'à l'analyse ? Sinon, rien pour cet élément.
            let change = |base: &Vec<Item>, id: &str| {
                base.iter().find(|i| i.id == id).map(empreinte) != analyse.empreintes_locales.get(id).cloned()
            };
            let mut ecartes: BTreeSet<String> = BTreeSet::new();
            let mut ecrits: Vec<String> = Vec::new();
            for item in &arrivees {
                if change(base, &item.id) {
                    ecartes.insert(item.id.clone());
                    continue;
                }
                match base.iter_mut().find(|i| i.id == item.id) {
                    Some(place) => *place = item.clone(),
                    None => base.push(item.clone()),
                }
                ecrits.push(item.id.clone());
            }
            for id in &racines_locales {
                if change(base, id) {
                    ecartes.insert((*id).to_owned());
                } else if let Some(item) = base.iter_mut().find(|i| i.id == *id) {
                    item.parent_id = None;
                    ecrits.push((*id).to_owned());
                }
            }
            let bilan = coffres::faire_respecter(&releve, &mut base[..], &ecrits, trousseau)?;
            let recues: Vec<ImageRecue> = images_recues
                .iter()
                .filter(|img| {
                    arrivees
                        .iter()
                        .any(|i| !ecartes.contains(&i.id) && images_de(i).contains(&img.id))
                })
                .cloned()
                .collect();
            poser_nouvelles(&dossier_donnees, &recues, &mut posees)?;
            Ok::<_, ErreurSynchro>((bilan, ecrits, ecartes, recues))
        });
        let (bilan, ecrits, ecartes, recues) = match issue {
            Ok(issue) => issue,
            Err(erreur) => {
                // Images posées pour une transaction refusée : aucune ne reste sans note.
                images::effacer(&dossier_donnees, &posees);
                return Err(erreur);
            }
        };
        trousseau.oublier_contenu(ecrits.iter().chain(bilan.modifies()));
        trousseau.oublier(&bilan.verrous_changes);
        arrivees.retain(|i| !ecartes.contains(&i.id));
        rapport.modifies_depuis_analyse.extend(ecartes);
        rapport.appliques.extend(arrivees.iter().map(|i| i.id.clone()));
        remplacer_images(&dossier_donnees, &recues)?;
    }

    // 3. Suppressions propagées sur le PC, parents d'abord ; un dossier qui garderait un
    // descendant non supprimé reste.
    let actuels = magasin.lire()?;
    let index: HashMap<&str, &Item> = actuels.iter().map(|i| (i.id.as_str(), i)).collect();
    let mut a_supprimer: Vec<&str> = plan
        .decisions
        .keys()
        .map(String::as_str)
        .filter(|id| accepte(id, Action::SupprimerLocal) && index.contains_key(id))
        .collect();
    a_supprimer.sort_by_key(|id| (profondeur(id, &index), *id));
    let partants: BTreeSet<&str> = a_supprimer.iter().copied().collect();
    let operations = Operations::new(magasin, trousseau);
    for id in a_supprimer {
        let garde = actuels.iter().any(|i| {
            !partants.contains(i.id.as_str()) && {
                let mut courant = i.parent_id.as_deref();
                let mut pas = 0;
                let mut dedans = false;
                while let Some(p) = courant {
                    if p == id {
                        dedans = true;
                        break;
                    }
                    pas += 1;
                    if pas > index.len() {
                        break;
                    }
                    courant = index.get(p).and_then(|x| x.parent_id.as_deref());
                }
                dedans
            }
        });
        if garde {
            rapport.en_attente.insert(id.to_owned());
            continue;
        }
        match operations.supprimer(id, Origine::Synchro) {
            Ok(_) | Err(ErreurCorbeille::Introuvable { .. }) => {
                rapport.appliques.insert(id.to_owned());
            }
            Err(e) => return Err(e.into()),
        }
    }

    // 4. Vers l'autre côté.
    let finals = magasin.lire()?;
    let locaux: HashMap<&str, &Item> = finals.iter().map(|i| (i.id.as_str(), i)).collect();
    let attendue = |id: &str| analyse.etat_distant.empreintes.get(id).cloned();
    let mut envoi = Envoi::default();
    let mut envoyes: Vec<String> = plan
        .copies_ordonnees(true)
        .iter()
        .filter(|id| accepte(id, Action::CopierVersDistant))
        .cloned()
        .collect();
    // Copies arrivées puis changées par le PC (rattachées à la racine, chiffrées ou rattachées
    // à leur coffre, D-028) : la forme stockée repart, pour que les deux côtés concordent.
    envoyes.extend(
        arrivees
            .iter()
            .filter(|i| {
                locaux.get(i.id.as_str()).map(|l| empreinte(l)).as_ref()
                    != analyse.etat_distant.empreintes.get(&i.id)
            })
            .map(|i| i.id.clone()),
    );
    for id in &envoyes {
        let Some(item) = locaux.get(id.as_str()) else {
            continue;
        };
        verifier_forme_stockee(item)?;
        for image in images_de(item) {
            if let Some(contenu) = images::lire_chiffre(&dossier_donnees, &image)? {
                envoi.images.insert(image, contenu);
            }
        }
        envoi.ecrire.push(((*item).clone(), attendue(id)));
    }
    for (id, _) in plan
        .decisions
        .iter()
        .filter(|(id, _)| accepte(id, Action::SupprimerDistant))
    {
        if let Some(valeur) = attendue(id) {
            envoi.supprimer.push((id.clone(), valeur));
            let parent = registre::lire_base(magasin, &analyse.source, id)
                .ok()
                .flatten()
                .and_then(|b| b.parent_id);
            envoi.parents.insert(id.clone(), parent);
        }
    }
    let mut non_envoyes: BTreeSet<String> = BTreeSet::new();
    if !envoi.est_vide() {
        let retour = distant.appliquer(&envoi)?;
        rapport.refuses = retour.refuses;
        non_envoyes = retour.non_envoyes;
    }
    for (item, _) in &envoi.ecrire {
        if !rapport.refuses.contains_key(&item.id) {
            rapport.appliques.insert(item.id.clone());
        }
    }
    for (id, _) in &envoi.supprimer {
        if !rapport.refuses.contains_key(id) {
            rapport.appliques.insert(id.clone());
        }
    }
    for (id, decision) in &plan.decisions {
        if decision.action != Action::Rien
            && !rapport.appliques.contains(id)
            && !rapport.refuses.contains_key(id)
        {
            rapport.en_attente.insert(id.clone());
        }
    }

    // 5. Accord : ce que l'autre côté a maintenant, là où les deux côtés concordent.
    let mut accordes: Vec<Item> = Vec::new();
    let mut conserves: BTreeSet<String> = BTreeSet::new();
    let envoyes_ok: HashMap<&str, &Item> = envoi
        .ecrire
        .iter()
        .filter(|(i, _)| !rapport.refuses.contains_key(&i.id))
        .map(|(i, _)| (i.id.as_str(), i))
        .collect();
    for (id, decision) in &plan.decisions {
        let local = locaux.get(id.as_str()).copied();
        if let Some(envoye) = envoyes_ok.get(id.as_str()) {
            accordes.push((*envoye).clone());
            continue;
        }
        let applique = rapport.appliques.contains(id);
        match decision.action {
            Action::Rien => {
                if let (Some(l), Some(d)) = (local, analyse.etat_distant.empreintes.get(id))
                    && &empreinte(l) == d
                {
                    accordes.push(l.clone());
                }
            }
            // La version accordée est celle de l'autre côté (le PC a pu la chiffrer en plus).
            Action::CopierVersLocal if applique => {
                if let Some(d) = analyse.distants.get(id) {
                    accordes.push(d.clone());
                }
            }
            Action::SupprimerLocal | Action::SupprimerDistant if applique => {}
            _ => {
                conserves.insert(id.clone());
            }
        }
    }
    let accordees: BTreeMap<String, String> = accordes.iter().map(|i| (i.id.clone(), empreinte(i))).collect();
    let avis_locaux = suppressions::lire(magasin)?;
    distant.conclure(&Conclusion {
        avis_locaux: &avis_locaux,
        accordees: &accordees,
        maintenant,
    })?;
    // FR-112 : un élément qui n'est pas parti (trop volumineux) garde son accord précédent
    // (`conserves`) et n'empêche pas d'enregistrer celui des autres ; tout autre refus (409 :
    // l'autre côté a changé) laisse le registre tel quel.
    if rapport.refuses.keys().all(|id| non_envoyes.contains(id)) {
        // Autre appareil : les accords de l'ancien ne valent plus, aucun n'est gardé.
        if analyse.appareil_change {
            conserves.clear();
        }
        registre::enregistrer_accord_partiel(magasin, &analyse.source, &accordes, &conserves, maintenant)?;
        if let Some(appareil) = &analyse.etat_distant.appareil {
            registre::enregistrer_appareil(magasin, &analyse.source, appareil)?;
        }
        rapport.registre_mis_a_jour = true;
    }
    rapport.compteurs = plan.compteurs();
    Ok(rapport)
}

// ------------------------------------------------------------------ conflits (FR-083)

/// Fusion proposée pour un conflit, y compris sur une note protégée : son contenu n'est comparé
/// que si son coffre est ouvert (déchiffré par le trousseau, jamais écrit). `None` : pas de
/// fusion possible — coffre fermé (« choix sans comparaison »), porteurs différents, dossier ou
/// suppression d'un côté.
pub fn fusion_conflit(
    trousseau: &Trousseau,
    conflit: TypeConflit,
    base: Option<&Item>,
    pc: &Item,
    distant: &Item,
) -> Option<Fusion> {
    if pc.encrypted.is_none() && distant.encrypted.is_none() {
        return crate::decision::fusion_proposee(conflit, base, pc, distant);
    }
    if pc.lock_owner_id.is_none() || pc.lock_owner_id != distant.lock_owner_id {
        return None;
    }
    let en_clair = |item: &Item| -> Option<Item> {
        Some(Item {
            blocks: trousseau.blocs_de(item)?,
            encrypted: None,
            ..item.clone()
        })
    };
    let (pc, distant) = (en_clair(pc)?, en_clair(distant)?);
    let base = base
        .filter(|b| b.lock_owner_id == pc.lock_owner_id)
        .and_then(en_clair);
    crate::decision::fusion_proposee(conflit, base.as_ref(), &pc, &distant)
}

/// Décision prise sur un conflit.
#[derive(Debug, Clone, PartialEq)]
pub enum Choix {
    /// La version du PC (ou sa suppression) s'impose des deux côtés.
    GarderPc,
    /// La version de l'autre côté (ou sa suppression) s'impose des deux côtés.
    GarderDistant,
    /// La version de l'autre côté garde l'identifiant ; celle du PC devient une copie
    /// « <titre> (PC) » des deux côtés. Sur une suppression : la version qui existe est gardée.
    GarderLesDeux,
    /// Contenu fusionné ; rechiffré avec la clé de son coffre si la note est protégée (le coffre
    /// doit alors être ouvert).
    Fusion { titre: String, blocs: Vec<Block> },
}

/// Tranche un conflit de `analyse` : écrit la version retenue sur le PC (une transaction, règle
/// des coffres, images nouvelles posées dedans) puis de l'autre côté (empreinte attendue), et
/// met à jour l'accord de cet élément seul si rien n'est refusé.
///
/// - Changé sur le PC depuis l'analyse : rien n'est écrit, l'élément est rendu dans
///   [`Rapport::modifies_depuis_analyse`] (nouvelle analyse à proposer, D-037).
/// - **409 après l'écriture du PC** : le PC est écrit avant l'autre côté. Si l'autre côté refuse
///   (élément changé sur le téléphone entre-temps), la version tranchée reste sur le PC, le
///   registre est inchangé et le conflit revient à l'analyse suivante, entre la version tranchée
///   et la nouvelle de l'autre côté : rien n'est perdu, mais il faut trancher de nouveau.
pub fn resoudre_conflit(
    magasin: &Magasin,
    trousseau: &Trousseau,
    analyse: &Analyse,
    id: &str,
    choix: Choix,
    distant: &mut dyn Distant,
    maintenant: i64,
) -> Resultat<Rapport> {
    if !matches!(analyse.plan.action(id), Action::Conflit(_)) {
        return Err(ErreurSynchro::PasUnConflit(id.to_owned()));
    }
    let local = magasin.lire()?.iter().find(|i| i.id == id).cloned();
    if local.as_ref().map(empreinte) != analyse.empreintes_locales.get(id).cloned() {
        return Ok(Rapport {
            en_attente: BTreeSet::from([id.to_owned()]),
            modifies_depuis_analyse: BTreeSet::from([id.to_owned()]),
            ..Rapport::default()
        });
    }
    let lu = analyse.distants.get(id).cloned();
    let attendue = analyse.etat_distant.empreintes.get(id).cloned();
    // « Garder les deux » sur une suppression : on garde la version qui existe.
    let choix = match choix {
        Choix::GarderLesDeux if local.is_none() => Choix::GarderDistant,
        Choix::GarderLesDeux if lu.is_none() => Choix::GarderPc,
        autre => autre,
    };
    let mut copie: Option<Item> = None;
    let mut ecrit = Compteurs::default();
    let retenu: Option<Item> = match &choix {
        Choix::GarderPc => local.clone(),
        Choix::GarderDistant => lu.clone(),
        Choix::GarderLesDeux => {
            // La version de l'autre côté garde l'identifiant ; celle du PC devient une copie
            // « <titre> (PC) » des deux côtés (même contenu stocké, chiffré s'il l'était).
            copie = local.clone().map(|l| Item {
                id: note36_core::modele::nouvel_id(),
                title: format!("{} (PC)", l.title),
                ..l
            });
            lu.clone()
        }
        Choix::Fusion { titre, blocs } => {
            let modele = local
                .clone()
                .or(lu.clone())
                .ok_or_else(|| ErreurSynchro::PasUnConflit(id.to_owned()))?;
            let mut item = trousseau.preparer_ecriture(&modele, blocs.clone())?;
            item.title = titre.clone();
            Some(item)
        }
    };

    // Côté PC : images préparées avant, posées seulement si la transaction est admise (FR-107).
    let dossier_donnees = magasin.emplacement().racine().to_path_buf();
    if choix != Choix::GarderPc {
        match &retenu {
            Some(item) => {
                let recues = preparer_images(trousseau, &dossier_donnees, item, distant)?;
                let mut ecrits = vec![id.to_owned()];
                ecrits.extend(copie.iter().map(|c| c.id.clone()));
                let mut posees: Vec<String> = Vec::new();
                let issue = magasin.modifier(|base| {
                    let releve = Releve::de(base);
                    // Encore la version de l'analyse (vérifié sous le verrou) ?
                    if base.iter().find(|i| i.id == id).map(empreinte)
                        != analyse.empreintes_locales.get(id).cloned()
                    {
                        return Ok::<_, ErreurSynchro>(None);
                    }
                    match base.iter_mut().find(|i| i.id == id) {
                        Some(place) => *place = item.clone(),
                        None => base.push(item.clone()),
                    }
                    base.extend(copie.iter().cloned());
                    let bilan = coffres::faire_respecter(&releve, &mut base[..], &ecrits, trousseau)?;
                    poser_nouvelles(&dossier_donnees, &recues, &mut posees)?;
                    Ok(Some(bilan))
                });
                let bilan = match issue {
                    Ok(Some(bilan)) => bilan,
                    Ok(None) => {
                        return Ok(Rapport {
                            en_attente: BTreeSet::from([id.to_owned()]),
                            modifies_depuis_analyse: BTreeSet::from([id.to_owned()]),
                            ..Rapport::default()
                        });
                    }
                    Err(erreur) => {
                        images::effacer(&dossier_donnees, &posees);
                        return Err(erreur);
                    }
                };
                trousseau.oublier_contenu(ecrits.iter().chain(bilan.modifies()));
                trousseau.oublier(&bilan.verrous_changes);
                remplacer_images(&dossier_donnees, &recues)?;
                ecrit.vers_pc += 1;
            }
            None => match Operations::new(magasin, trousseau).supprimer(id, Origine::Synchro) {
                Ok(_) => ecrit.supprimees += 1,
                Err(ErreurCorbeille::Introuvable { .. }) => {}
                Err(e) => return Err(e.into()),
            },
        }
    }

    // Côté distant : la forme stockée du PC, si elle diffère, et la copie éventuelle.
    let finals = magasin.lire()?;
    let stocke = finals.iter().find(|i| i.id == id).cloned();
    let copie_stockee = copie
        .as_ref()
        .and_then(|c| finals.iter().find(|i| i.id == c.id).cloned());
    let mut envoi = Envoi::default();
    let mut a_envoyer: Vec<(Item, Option<String>)> = Vec::new();
    match &stocke {
        Some(item) if Some(empreinte(item)) != attendue => a_envoyer.push((item.clone(), attendue.clone())),
        None => {
            if let Some(valeur) = &attendue {
                envoi.supprimer.push((id.to_owned(), valeur.clone()));
            }
        }
        Some(_) => {}
    }
    if let Some(c) = &copie_stockee {
        a_envoyer.push((c.clone(), None));
    }
    for (item, attendue) in a_envoyer {
        verifier_forme_stockee(&item)?;
        for image in images_de(&item) {
            if let Some(contenu) = images::lire_chiffre(&dossier_donnees, &image)? {
                envoi.images.insert(image, contenu);
            }
        }
        envoi.ecrire.push((item, attendue));
    }
    let mut rapport = Rapport::default();
    if !envoi.est_vide() {
        rapport.refuses = distant.appliquer(&envoi)?.refuses;
    }
    // Seuls les envois acceptés de l'autre côté comptent.
    let accepte = |id: &String| !rapport.refuses.contains_key(id);
    ecrit.vers_source += envoi.ecrire.iter().filter(|(item, _)| accepte(&item.id)).count();
    ecrit.supprimees += envoi.supprimer.iter().filter(|(id, _)| accepte(id)).count();
    rapport.compteurs = ecrit;
    if rapport.refuses.is_empty() {
        let registre = registre::lire_registre(magasin, &analyse.source)?;
        let appareil = analyse.etat_distant.appareil.as_deref();
        // Registre d'un autre appareil (D-037) : ses accords ne sont pas gardés.
        let autre_appareil = matches!((registre.appareil.as_deref(), appareil), (Some(a), Some(b)) if a != b);
        let conserves: BTreeSet<String> = if autre_appareil {
            BTreeSet::new()
        } else {
            registre.elements.keys().filter(|k| *k != id).cloned().collect()
        };
        let accordes: Vec<Item> = stocke.into_iter().chain(copie_stockee.clone()).collect();
        registre::enregistrer_accord_partiel(magasin, &analyse.source, &accordes, &conserves, maintenant)?;
        if let Some(appareil) = appareil {
            registre::enregistrer_appareil(magasin, &analyse.source, appareil)?;
        }
        rapport.registre_mis_a_jour = true;
        rapport.appliques.insert(id.to_owned());
        rapport.appliques.extend(copie_stockee.map(|c| c.id));
    } else {
        rapport.en_attente.insert(id.to_owned());
    }
    Ok(rapport)
}

#[cfg(test)]
mod tests {
    use super::massif;

    #[test]
    fn seuil_de_suppressions_d_035() {
        // Une seule suppression sur 4 (25 %) : rien à confirmer ; deux sur 4 non plus.
        assert!(!massif(1, 4));
        assert!(!massif(2, 4));
        // Trois et plus de 20 % : confirmation.
        assert!(massif(3, 10));
        assert!(!massif(3, 15));
        assert!(!massif(3, 16));
        // Plus de 10, quelle que soit la base.
        assert!(!massif(10, 1_000));
        assert!(massif(11, 1_000));
        assert!(!massif(0, 0));
    }
}
