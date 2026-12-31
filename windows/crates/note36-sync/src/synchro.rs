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
//! Notes et dossiers en double (D-066) : créés des deux côtés avec le même nom au même endroit, ils
//! ont deux identifiants et seraient copiés chacun chez l'autre. L'analyse les rapproche
//! ([`doublons::rapprocher`]) et décide comme si ce PC avait déjà pris l'identifiant de l'autre côté
//! ([`Analyse::reunions`]) : deux dossiers ou deux notes identiques n'en font qu'un, deux notes
//! différentes sont un conflit comme un autre. L'application fait d'abord ce changement.
//!
//! Une version écartée par un choix va dans la corbeille de ce PC : le téléphone n'en a pas.
//!
//! Une synchro interrompue n'importe où reprend sans perte ni doublon : ce qui a déjà été copié
//! est identique des deux côtés (accord sans rien refaire), le reste est recopié, et l'ancien
//! registre est encore là.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use note36_core::chiffrement;
use note36_core::coffres::{self, ErreurCoffre, Incoherence, Releve};
use note36_core::corbeille::{ErreurCorbeille, Origine};
use note36_core::doublons::{self, Reunion, nom_compare};
use note36_core::empreinte::{empreinte, empreinte_texte};
use note36_core::fusion::tout_y_est;
use note36_core::images::{self, ErreurImage};
use note36_core::magasin::{ErreurMagasin, Magasin};
use note36_core::modele::{Block, Item, LockInfo};
use note36_core::operations::{ErreurOperation, Operations, verifier_bornes};
use note36_core::suppressions::{self, AvisSuppression};
use note36_core::traces;
use note36_core::trousseau::{ErreurAcces, Trousseau};

use crate::decision::{
    Action, Compteurs, Decision, Plan, TypeConflit, Versions, decider_sur_manifeste, empreintes,
};
use crate::groupes::{self, Cotes, Raison, Retenu, meme_verrou};
use crate::mode_fichier::ErreurSync;
use crate::pont::ErreurPont;
use crate::registre::{self, ErreurRegistre, Illisible, Registre};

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
/// sont rendues, pour être montrées avant confirmation. N'en est pas une l'ancien identifiant d'un
/// élément réuni à son double ([`Analyse::remplaces`]).
pub fn suppressions_massives(analyse: &Analyse, acceptes: &BTreeSet<String>) -> Option<SuppressionsMassives> {
    let du_type = |action: Action| -> Vec<String> {
        analyse
            .plan
            .decisions
            .iter()
            .filter(|(id, d)| d.action == action && acceptes.contains(*id))
            .filter(|(id, _)| !analyse.remplaces.contains(*id))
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
    /// Éléments dont l'état n'est pas celui de la liste de l'autre côté, sans doute parce qu'un
    /// autre appareil vient de les changer. Admis s'ils apportent du neuf au PC. S'ils sont tels
    /// que le PC les connaît déjà, c'est peut-être la suite qui n'est pas arrivée (note en cours
    /// de suppression, version précédente) : la synchro attend.
    pub hors_liste: BTreeSet<String>,
    /// Parmi eux, ceux que ce PC a lui-même mis dans cet état (son propre manifeste, renommé par
    /// le service cloud, le dit), avec l'empreinte que donne la liste (`None` : absent). La liste
    /// ne connaît pas encore ce changement, ou bien elle en annonce un autre, à attendre.
    pub faits_ici: BTreeMap<String, Option<String>>,
    /// Images citées par ses éléments et dont le fichier lui manque ; `None` : il ne le dit pas.
    pub images_absentes: Option<BTreeSet<String>>,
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
    /// Éléments (écrits ou supprimés) à envoyer ensemble ou pas du tout : un dossier dont le
    /// verrou change et ce qu'il protège ([`crate::groupes`]).
    pub groupes: Vec<BTreeSet<String>>,
    /// Dossiers protégés des notes chiffrées de `ecrire`, tels que ce PC les connaît, et empreinte de
    /// l'autre côté à l'analyse. Ils ne sont pas écrits : si leur mot de passe vient de changer de l'autre
    /// côté, ces notes y seraient illisibles pour toujours, et sont refusées.
    pub temoins: Vec<(Item, Option<String>)>,
}

impl Envoi {
    pub fn est_vide(&self) -> bool {
        self.ecrire.is_empty() && self.supprimer.is_empty()
    }

    /// Joint les témoins, pris dans `base`, les notes de ce PC.
    fn avec_temoins(mut self, base: &[Item], etat: &EtatDistant) -> Self {
        let porteurs: BTreeSet<&str> = (self.ecrire.iter()).filter_map(|(i, _)| porteur(i)).collect();
        let temoins = base
            .iter()
            .filter(|i| i.lock.is_some() && porteurs.contains(i.id.as_str()));
        self.temoins = temoins
            .map(|i| (i.clone(), etat.empreintes.get(&i.id).cloned()))
            .collect();
        self
    }
}

/// Dossier dont le mot de passe chiffre `item`.
pub(crate) fn porteur(item: &Item) -> Option<&str> {
    let porteur = item.lock_owner_id.as_deref().filter(|p| *p != item.id);
    porteur.filter(|_| item.encrypted.is_some())
}

/// Ce que l'autre côté a refusé (409), par identifiant, avec la raison.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Retour {
    pub refuses: BTreeMap<String, String>,
    /// Parmi `refuses`, ceux qui ne sont **pas partis** (trop volumineux pour l'autre côté,
    /// FR-112) ou qu'il n'accepte pas pour eux-mêmes (titre trop long…) : il n'a pas changé, leur
    /// accord précédent reste valable et ils n'empêchent pas d'enregistrer celui des autres.
    pub non_envoyes: BTreeSet<String>,
}

/// Fin d'une synchronisation réussie, transmise à [`Distant::conclure`].
#[derive(Debug, Clone, Copy)]
pub struct Conclusion<'a> {
    /// Avis de suppression du PC.
    pub avis_locaux: &'a [AvisSuppression],
    /// Empreintes convenues des deux côtés après la synchro.
    pub accordees: &'a BTreeMap<String, String>,
    /// Empreintes des versions concurrentes qui sont maintenant dans les notes : seules elles
    /// peuvent être mises de côté.
    pub concurrentes_reprises: &'a BTreeSet<String>,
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
    /// L'autre côté refuse-t-il qu'un verrou change sans les sous-dossiers qu'il protège, même
    /// inchangés ?
    fn sous_dossiers_exiges(&self) -> bool {
        false
    }
    /// Conflit tranché : la version concurrente de cette empreinte était celle du PC, montrée à
    /// l'utilisateur ; elle n'apprend plus rien. `false` : elle n'a pas pu être mise de côté.
    fn concurrente_tranchee(&mut self, _empreinte: &str) -> Resultat<bool> {
        Ok(true)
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
    /// Versions concurrentes (copies d'un service cloud) qui ne sont ni la version de l'autre
    /// côté ni celle du PC : chacune devient une nouvelle note, prévue dans `plan` et `distants`
    /// comme une copie vers le PC. Nouvel identifiant → empreinte de la version.
    pub concurrentes: BTreeMap<String, String>,
    /// Empreintes de celles qui n'ont plus à l'être (déjà ajoutées, ou supprimées depuis).
    pub concurrentes_connues: BTreeSet<String>,
    /// Version de l'autre côté (dernier accord) de ce qui n'a changé que sur le PC et n'a donc pas
    /// à être lu : elle dit où l'élément est rangé là-bas, et ce qui l'y protège.
    pub anciens: BTreeMap<String, Item>,
    /// Dossiers protégés qui ne peuvent pas se synchroniser ([`groupes::tenir`]), par identifiant :
    /// ce qui en dépend n'a aucune action dans `plan`.
    pub retenus: BTreeMap<String, Retenu>,
    /// Éléments du PC au moment de l'analyse (seuil de suppressions, D-032).
    pub taille_locale: usize,
    /// Empreinte de chaque élément du PC au moment de l'analyse : un élément changé depuis
    /// (saisie, écriture IA pendant la revue) n'est pas écrasé, il ressort en conflit (D-037).
    pub empreintes_locales: BTreeMap<String, String>,
    /// L'appareil de l'autre côté n'est plus celui du registre (réinstallation, autre
    /// téléphone) : le registre a été ignoré, aucune absence ne vaut suppression (D-037).
    pub appareil_change: bool,
    /// Éléments du PC en double avec un de l'autre côté. Tout le reste de l'analyse les tient pour
    /// déjà réunis, sous l'identifiant de l'autre côté ; [`appliquer`] et [`resoudre_conflit`]
    /// commencent par là.
    pub reunions: Vec<Reunion>,
    /// Suppressions qui ne perdent rien : du même côté arrive un élément de même nom à la même
    /// place. Réuni à son double sur un autre appareil, il n'a fait que changer d'identifiant.
    pub remplaces: BTreeSet<String>,
}

impl Analyse {
    /// Les éléments du PC tels que l'analyse les a comparés.
    pub fn vue_locale(&self, mut locaux: Vec<Item>) -> Vec<Item> {
        doublons::reunir_dans(&mut locaux, &self.reunions);
        locaux
    }

    /// Dossiers et notes identiques qui n'en feront plus qu'un, sans rien à choisir.
    pub fn reunis_d_office(&self) -> usize {
        (self.reunions.iter())
            .filter(|r| !matches!(self.plan.action(&r.la_bas.id), Action::Conflit(_)))
            .count()
    }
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
    /// Versions écartées par un choix, gardées dans la corbeille du PC.
    pub mises_de_cote: usize,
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
    } else if !registre.en_route.is_empty() {
        registre = registre::reprendre_en_route(magasin, source, &etat.empreintes)?;
    }
    let deja_connu =
        |id: &&String| registre.elements.get(*id).map(|a| &a.empreinte) == etat.empreintes.get(*id);
    // Le changement est de ce PC, et rien d'autre n'est annoncé : la liste en donne un état d'avant,
    // ou une version déjà là sous un autre nom. Supprimé ici, il n'a plus d'accord : une version
    // plus récente, si elle arrive, sera un conflit.
    let fait_ici = |id: &String| match etat.faits_ici.get(id) {
        None => false,
        Some(None) => true,
        Some(Some(annonce)) => {
            let accord = registre.elements.get(id);
            accord.is_none_or(|a| a.avant.contains(annonce))
                || (etat.concurrentes.iter()).any(|c| &c.id == id && &empreinte(c) == annonce)
        }
    };
    let en_retard = (etat.hors_liste.iter())
        .filter(|id| deja_connu(id) && !fait_ici(id))
        .count();
    if en_retard > 0 {
        return Err(ErreurSynchro::ListeIncomplete(format!(
            "{en_retard} changement(s) d'un autre appareil pas encore arrivé(s)"
        )));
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

    // Versions concurrentes qui diffèrent de celle de l'autre côté. Celle du PC, que le service
    // cloud a renommée au profit d'une autre : conflit entre les deux, même si l'accord dit que
    // seul l'autre côté a changé. Une troisième version : une nouvelle note.
    let mut renommees: Vec<&Item> = Vec::new();
    let mut nouvelles: BTreeMap<String, Item> = BTreeMap::new();
    let mut concurrentes: BTreeMap<String, String> = BTreeMap::new();
    let mut concurrentes_connues: BTreeSet<String> = BTreeSet::new();
    for c in &etat.concurrentes {
        let e = empreinte(c);
        if etat.empreintes.get(&c.id) == Some(&e) {
            continue;
        }
        if empreintes_locales.get(&c.id) == Some(&e) {
            renommees.push(c);
            if etat.empreintes.contains_key(&c.id) && !a_lire.contains(&c.id) {
                a_lire.push(c.id.clone());
            }
            continue;
        }
        if c.est_dossier() {
            // Un dossier n'a pas de contenu à garder, mais son nom et sa place comptent, et des
            // notes ont pu être chiffrées avec son verrou. Sa copie reste donc où elle est, pour le
            // PC qui a cette version et posera la question ; lui seul la range s'il en a changé.
            let depassee =
                (registre.elements.get(&c.id)).is_some_and(|a| a.empreinte == e || a.avant.contains(&e));
            if c.lock.is_none() && depassee {
                concurrentes_connues.insert(e);
            }
            continue;
        }
        // Même identifiant à chaque passage et sur chaque PC : jamais deux fois la même version.
        let nouveau = id_de_version(&c.id, &e);
        let connue = empreintes_locales.contains_key(&nouveau)
            || etat.empreintes.contains_key(&nouveau)
            || registre.elements.contains_key(&nouveau)
            || avis_locaux.contains(&nouveau)
            || etat.avis.contains(&nouveau);
        if connue {
            concurrentes_connues.insert(e);
        } else {
            // Le même nom sur chaque PC : aucun n'est cherché libre.
            let titre = doublons::nom_libre(&[], c, |_| " (copie)".to_owned());
            nouvelles.insert(nouveau.clone(), en_copie(c, nouveau.clone(), titre));
            concurrentes.insert(nouveau, e);
        }
    }
    // Ce qui part d'ici est resté là-bas tel qu'au dernier accord ; sans base lisible, il est lu.
    let partants: BTreeSet<String> = (premier.decisions.iter())
        .filter(|(id, d)| {
            matches!(d.action, Action::CopierVersDistant | Action::SupprimerDistant)
                && etat.empreintes.contains_key(*id)
        })
        .map(|(id, _)| id.clone())
        .collect();
    let mut anciens = registre::lire_bases(magasin, source, &partants)?;
    a_lire.extend(partants.into_iter().filter(|id| !anciens.contains_key(id)));
    a_lire.sort();
    a_lire.dedup();
    let lus = distant.lire(&a_lire)?;
    let reunions = rapprocher(&local, &lus, &premier, &registre, &etat);
    let (local, empreintes_locales) = if reunions.is_empty() {
        (local, empreintes_locales)
    } else {
        let mut vue = local.as_ref().clone();
        doublons::reunir_dans(&mut vue, &reunions);
        let valeurs = empreintes(&vue);
        (std::sync::Arc::new(vue), valeurs)
    };
    let (mut vues_ici, mut vues_la_bas) = (empreintes_locales.clone(), etat.empreintes.clone());
    let en_conflit = sous_dossiers_retenus(&premier, &local, &lus);
    if !en_conflit.is_empty() {
        let bases = registre::lire_bases(magasin, source, &en_conflit)?;
        let ici = inchanges_sauf_protection(&bases, &local);
        let mut la_bas = inchanges_sauf_protection(&bases, &lus);
        la_bas.retain(|id, _| !ici.contains_key(id));
        vues_ici.extend(ici);
        vues_la_bas.extend(la_bas);
    }
    let mut plan = decider_sur_manifeste(
        &vues_ici,
        &vues_la_bas,
        &registre,
        &avis_locaux,
        &etat.avis,
        &local,
        &lus,
    );
    for c in renommees {
        let conflit = if etat.empreintes.contains_key(&c.id) {
            TypeConflit::ModifieDesDeuxCotes
        } else {
            TypeConflit::ModifieIciSupprimeLaBas
        };
        if !matches!(plan.action(&c.id), Action::Conflit(_)) {
            let decision = Decision {
                action: Action::Conflit(conflit),
                a_la_racine: false,
                protege: c.encrypted.is_some(),
            };
            plan.decisions.insert(c.id.clone(), decision);
        }
    }
    let mut distants: BTreeMap<String, Item> = lus.into_iter().map(|i| (i.id.clone(), i)).collect();
    anciens.retain(|id, _| !distants.contains_key(id));
    let connues = deja_illisibles(&registre, &etat, |dossier| {
        let ici = || local.iter().find(|i| i.id == dossier);
        (distants.get(dossier).or_else(|| anciens.get(dossier))).or_else(ici)
    });
    let retenus = retenir(
        &Cotes::new(
            &plan,
            &local,
            (&empreintes_locales, &etat.empreintes),
            &distants,
            &anciens,
            distant.sous_dossiers_exiges(),
        )
        .avec_illisibles(connues.into_keys().collect()),
        &plan,
    );
    for id in retenus.values().flat_map(|r| &r.membres) {
        if let Some(decision) = plan.decisions.get_mut(id) {
            decision.action = Action::Rien;
        }
    }
    for id in nouvelles.keys() {
        let decision = Decision {
            action: Action::CopierVersLocal,
            a_la_racine: false,
            protege: false,
        };
        plan.decisions.insert(id.clone(), decision);
    }
    distants.extend(nouvelles);
    let remplaces = remplaces(&plan, &local, &distants, &anciens, &etat);
    Ok(Analyse {
        source: source.to_owned(),
        plan,
        distants,
        anciens,
        retenus,
        etat_distant: etat,
        concurrentes,
        concurrentes_connues,
        taille_locale: local.len(),
        empreintes_locales,
        appareil_change,
        reunions,
        remplaces,
    })
}

/// Sous-dossiers changés des deux côtés, et que le même dossier ne protège pas de chaque côté.
fn sous_dossiers_retenus(plan: &Plan, local: &[Item], lus: &[Item]) -> BTreeSet<String> {
    let porteurs: BTreeMap<&str, &Option<String>> =
        lus.iter().map(|i| (i.id.as_str(), &i.lock_owner_id)).collect();
    (local.iter())
        .filter(|i| i.est_dossier() && i.parent_id.is_some())
        .filter(|i| plan.action(&i.id) == Action::Conflit(TypeConflit::ModifieDesDeuxCotes))
        .filter(|i| (porteurs.get(i.id.as_str())).is_some_and(|p| **p != i.lock_owner_id))
        .map(|i| i.id.clone())
        .collect()
}

/// Un sous-dossier n'a pas de contenu : le mot de passe de son dossier, mis ou retiré, ne le change que
/// de forme. Si rien d'autre n'a bougé d'un côté (`items`), il y passe pour resté comme au dernier
/// accord : le changement de l'autre s'applique sans question, et prend la forme qu'il faut là où il
/// arrive. En conflit, il retiendrait tout son dossier. Rend l'empreinte de cet accord.
fn inchanges_sauf_protection(bases: &BTreeMap<String, Item>, items: &[Item]) -> BTreeMap<String, String> {
    let forme = |item: &Item| {
        empreinte(&Item {
            lock_owner_id: None,
            updated_at: 0,
            ..item.clone()
        })
    };
    (items.iter())
        .filter_map(|item| bases.get(&item.id).filter(|base| forme(base) == forme(item)))
        .map(|base| (base.id.clone(), empreinte(base)))
        .collect()
}

/// Notes de l'autre côté déjà vues illisibles, si rien n'y a changé depuis : même version, et verrou de
/// leur dossier (`dossier_la_bas`) resté le même, ou retiré.
fn deja_illisibles<'a>(
    registre: &Registre,
    etat: &EtatDistant,
    dossier_la_bas: impl Fn(&str) -> Option<&'a Item>,
) -> BTreeMap<String, Illisible> {
    (registre.illisibles.iter())
        .filter(|(id, vue)| etat.empreintes.get(*id) == Some(&vue.empreinte))
        .filter(|(_, vue)| {
            let verrou = dossier_la_bas(&vue.dossier).and_then(|d| d.lock.as_ref());
            verrou.is_none_or(|v| v.salt == vue.sel)
        })
        .map(|(id, vue)| (id.clone(), vue.clone()))
        .collect()
}

/// [`Analyse::remplaces`] : à chaque élément supprimé d'un côté, un élément copié de ce même côté, de
/// même sorte, de même nom et dans des dossiers de mêmes noms.
fn remplaces(
    plan: &Plan,
    local: &[Item],
    distants: &BTreeMap<String, Item>,
    anciens: &BTreeMap<String, Item>,
    etat: &EtatDistant,
) -> BTreeSet<String> {
    let ici: BTreeMap<&str, &Item> = local.iter().map(|i| (i.id.as_str(), i)).collect();
    let la_bas = |id: &str| distants.get(id).or_else(|| anciens.get(id));
    let place = |item: &Item, ici_d_abord: bool| -> (bool, Vec<String>) {
        let trouver = |id: &str| {
            let (local, distant) = (ici.get(id).copied(), la_bas(id));
            if ici_d_abord {
                local.or(distant)
            } else {
                distant.or(local)
            }
        };
        let mut noms = vec![nom_compare(&item.title)];
        let mut parent = item.parent_id.as_deref().and_then(trouver);
        while let Some(dossier) = parent.filter(|_| noms.len() < 50) {
            noms.push(nom_compare(&dossier.title));
            parent = dossier.parent_id.as_deref().and_then(trouver);
        }
        (item.est_dossier(), noms)
    };
    let mut remplaces = BTreeSet::new();
    let sens = [
        (Action::SupprimerLocal, Action::CopierVersLocal),
        (Action::SupprimerDistant, Action::CopierVersDistant),
    ];
    for (supprimer, copier) in sens {
        let vers_ici = copier == Action::CopierVersLocal;
        let mut arrivants: BTreeMap<(bool, Vec<String>), Vec<&Item>> = BTreeMap::new();
        for id in plan.decisions.keys().filter(|id| plan.action(id) == copier) {
            let (deja, item) = if vers_ici {
                (ici.contains_key(id.as_str()), la_bas(id))
            } else {
                (etat.empreintes.contains_key(id), ici.get(id.as_str()).copied())
            };
            if let Some(item) = item.filter(|_| !deja) {
                arrivants.entry(place(item, !vers_ici)).or_default().push(item);
            }
        }
        if arrivants.is_empty() {
            continue;
        }
        for id in plan.decisions.keys().filter(|id| plan.action(id) == supprimer) {
            let item = if vers_ici {
                ici.get(id.as_str()).copied()
            } else {
                la_bas(id)
            };
            let Some(item) = item else { continue };
            let Some(memes) = arrivants.get_mut(&place(item, vers_ici)) else {
                continue;
            };
            let rang = (memes.iter())
                .position(|m| doublons::nom_parlant(&item.title) || doublons::meme_contenu(m, item));
            if let Some(rang) = rang {
                memes.remove(rang);
                remplaces.insert(id.clone());
            }
        }
    }
    remplaces
}

/// Ce que chaque côté va copier chez l'autre pour la première fois, et qui est le même élément.
fn rapprocher(
    local: &[Item],
    lus: &[Item],
    plan: &Plan,
    registre: &Registre,
    etat: &EtatDistant,
) -> Vec<Reunion> {
    let neuf = |id: &str, action: Action| plan.action(id) == action && !registre.elements.contains_key(id);
    let ici = (local.iter().map(|i| i.id.as_str()))
        .filter(|id| neuf(id, Action::CopierVersDistant) && !etat.empreintes.contains_key(*id))
        .collect();
    let la_bas: Vec<&Item> = (lus.iter())
        .filter(|i| neuf(&i.id, Action::CopierVersLocal) && local.iter().all(|l| l.id != i.id))
        .collect();
    doublons::rapprocher(local, &ici, &la_bas)
}

/// Donne aux éléments en double de `analyse` l'identifiant de l'autre côté ([`Operations::reunir`]).
/// Rend les dossiers qui n'ont pas pu l'être, changés depuis l'analyse : le plan compte sur eux.
fn reunir(magasin: &Magasin, trousseau: &Trousseau, analyse: &Analyse) -> Resultat<BTreeSet<String>> {
    if analyse.reunions.is_empty() {
        return Ok(BTreeSet::new());
    }
    Operations::new(magasin, trousseau)
        .reunir(&analyse.reunions)
        .map_err(|erreur| match erreur {
            ErreurOperation::Coffre(e) => ErreurSynchro::Coffre(e),
            ErreurOperation::Magasin(e) => ErreurSynchro::Magasin(e),
            ErreurOperation::Acces(e) => ErreurSynchro::Acces(e),
            _ => ErreurSynchro::Interrompue,
        })?;
    let base = magasin.lire()?;
    Ok((analyse.reunions.iter())
        .map(|r| &r.la_bas)
        .filter(|la_bas| la_bas.est_dossier() && base.iter().all(|i| i.id != la_bas.id))
        .map(|la_bas| la_bas.id.clone())
        .collect())
}

/// Dossiers protégés qui ne peuvent pas passer, tout accepté et ouvert, avec les conflits qui en
/// dépendent : trancher l'un d'eux copierait un contenu dont l'autre côté n'a pas la clé.
fn retenir(cotes: &Cotes<'_>, plan: &Plan) -> BTreeMap<String, Retenu> {
    let acceptes = (plan.automatiques(true).into_iter()).map(str::to_owned).collect();
    let connu = |dossier: &str, verrou: &LockInfo| cotes.verrou_connu(dossier, verrou);
    let tenue = groupes::tenir(cotes, &acceptes, &connu);
    let mut retenus = tenue.retenus;
    // Sans message, on ne cache rien : l'élément reste au plan, donc en attente.
    retenus.retain(|_, r| r.message().is_some());
    for (id, decision) in &plan.decisions {
        if matches!(decision.action, Action::Conflit(_)) {
            for dossier in cotes.dependances(id, &tenue.desaccords) {
                let retenu = (retenus.entry(dossier.to_owned())).or_insert_with(|| Retenu {
                    titre: cotes.titre(dossier),
                    raison: Raison::DeuxCotes,
                    membres: BTreeSet::from([dossier.to_owned()]),
                });
                retenu.membres.insert(id.clone());
            }
        }
    }
    // Un sous-dossier n'a pas de contenu, mais il perdra lui aussi le mot de passe : parti seul, il
    // aurait alors changé des deux côtés, et retiendrait à son tour le dossier.
    for (dossier, retenu) in &mut retenus {
        if retenu.raison == Raison::DeuxCotes {
            let changes = (cotes.sous_dossiers(dossier).into_iter())
                .filter(|id| (plan.decisions.get(*id)).is_some_and(|d| d.action != Action::Rien));
            retenu.membres.extend(changes.map(str::to_owned));
        }
    }
    retenus
}

/// Identifiant (forme d'un UUID v4) de la note qui reprendra la version `empreinte` de `id`.
fn id_de_version(id: &str, empreinte: &str) -> String {
    let h = empreinte_texte(&format!("{id}\n{empreinte}"));
    format!(
        "{}-{}-4{}-a{}-{}",
        &h[..8],
        &h[8..12],
        &h[12..15],
        &h[15..18],
        &h[18..30]
    )
}

/// `item` en nouvelle note `id` de titre `titre`, contenu tel que stocké (chiffré s'il l'était).
fn en_copie(item: &Item, id: String, titre: String) -> Item {
    // Une note qui porte son propre verrou se désigne elle-même.
    let porteuse = item.lock_owner_id.as_deref() == Some(item.id.as_str());
    Item {
        lock_owner_id: if porteuse {
            Some(id.clone())
        } else {
            item.lock_owner_id.clone()
        },
        id,
        title: titre,
        ..item.clone()
    }
}

/// Le nom que « Garder les deux » donne à la version du PC : « Titre (PC) », « Titre (PC 2) »…
pub fn nom_de_la_copie(base: &[Item], pc: &Item) -> String {
    doublons::nom_libre(base, pc, |n| match n {
        1 => " (PC)".to_owned(),
        n => format!(" (PC {n})"),
    })
}

/// Une version chiffrée s'ouvre-t-elle avec la clé, ouverte ici, de son dossier protégé ? Un autre
/// PC a pu la chiffrer avec l'ancien mot de passe : ajoutée sans le vérifier, elle serait illisible,
/// et son fichier, rangé, ne serait plus relu par personne.
fn version_lisible(base: &[Item], trousseau: &Trousseau, item: &Item) -> bool {
    let Some(charge) = &item.encrypted else {
        return true;
    };
    // Une note protégée par son propre mot de passe apporte son verrou.
    let porteur = item.lock_owner_id.as_deref().filter(|p| *p != item.id);
    let Some(porteur) = porteur else {
        return item.lock.is_some();
    };
    let verrou = (base.iter().find(|i| i.id == porteur)).and_then(|p| p.lock.as_ref());
    (verrou.zip(trousseau.cle_de(porteur)))
        .and_then(|(verrou, cle)| chiffrement::verifier_cle_brute(verrou, cle.octets()))
        .is_some_and(|cle| chiffrement::dechiffrer_texte(&cle, charge).is_ok())
}

/// Ajoute au PC la version concurrente `item`, dans sa propre transaction : un coffre fermé n'en
/// retient qu'elle. Rend `false` si elle doit attendre : règle des coffres, contenu qui ne s'ouvre
/// pas ici ([`version_lisible`]), verrou différent des deux côtés (`desaccords`). Rien n'est écrit.
fn ajouter_concurrente(
    magasin: &Magasin,
    trousseau: &Trousseau,
    plan: &Plan,
    item: &Item,
    desaccords: &BTreeSet<String>,
    distant: &mut dyn Distant,
) -> Resultat<bool> {
    let dossier_donnees = magasin.emplacement().racine().to_path_buf();
    let mut recues = preparer_images(trousseau, &dossier_donnees, item, distant)?;
    // Une image déjà là est celle de la note d'origine : jamais remplacée.
    recues.retain(|image| !image.remplacer);
    let mut posees: Vec<String> = Vec::new();
    let issue = magasin.modifier(|base| {
        let releve = Releve::de(base);
        let mut item = item.clone();
        // Parent absent, ou qui part dans cette synchro : à la racine.
        item.parent_id = item
            .parent_id
            .filter(|p| base.iter().any(|i| &i.id == p) && plan.action(p) != Action::SupprimerLocal);
        let id = item.id.clone();
        let lisible = version_lisible(base, trousseau, &item);
        base.push(item);
        // Le verrou de son dossier diffère de l'autre côté, où la copie part ensuite : elle attend.
        let accorde = coffres::porteur_de(base, &id).is_none_or(|p| !desaccords.contains(p));
        if !lisible || !accorde {
            base.pop();
            return Ok(None);
        }
        let bilan = coffres::faire_respecter(&releve, &mut base[..], [&id], trousseau)?;
        poser_nouvelles(&dossier_donnees, &recues, &mut posees)?;
        Ok::<_, ErreurSynchro>(Some(bilan))
    });
    match issue {
        Ok(None) => Ok(false),
        Ok(Some(bilan)) => {
            trousseau.oublier_contenu(bilan.modifies());
            Ok(true)
        }
        Err(erreur) => {
            images::effacer(&dossier_donnees, &posees);
            match erreur {
                ErreurSynchro::Coffre(_) => Ok(false),
                autre => Err(autre),
            }
        }
    }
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
    // Changés ici depuis l'analyse, au point que rien n'est appliqué : la suivante repart de là.
    let tout_attend = |changes: BTreeSet<String>| Rapport {
        en_attente: (plan.decisions.iter())
            .filter(|(_, d)| d.action != Action::Rien)
            .map(|(id, _)| id.clone())
            .collect(),
        modifies_depuis_analyse: changes,
        ..Rapport::default()
    };
    let manquants = reunir(magasin, trousseau, analyse)?;
    if !manquants.is_empty() {
        return Ok(tout_attend(manquants));
    }
    if !analyse.reunions.is_empty() {
        // Ce PC a maintenant la version de l'autre côté. Coupée avant l'accord, la synchronisation suivante
        // la croirait créée des deux côtés dès qu'un des deux la change.
        let base = magasin.lire()?;
        let reunis = (analyse.reunions.iter().map(|r| &r.la_bas))
            .filter(|la_bas| base.iter().any(|i| i.id == la_bas.id))
            .map(|la_bas| (la_bas.id.clone(), empreinte(la_bas)));
        registre::noter_en_route(magasin, &analyse.source, reunis)?;
    }
    let mut retenues: BTreeSet<String> = BTreeSet::new();
    if !suppressions_confirmees && let Some(massives) = suppressions_massives(analyse, acceptes) {
        retenues.extend(massives.locales.iter().chain(&massives.distantes).cloned());
        rapport.suppressions_retenues = Some(massives);
    }
    // D-037 : ce qui a changé sur le PC depuis l'analyse n'est pas touché (vérifié encore dans
    // la transaction pour ce qui arrive).
    let avant = magasin.lire()?;
    rapport.modifies_depuis_analyse = changes_depuis_analyse(analyse, &avant);
    let modifies = rapport.modifies_depuis_analyse.clone();
    let mut admis: BTreeSet<String> = (acceptes.iter())
        .filter(|id| !retenues.contains(*id) && !modifies.contains(*id))
        .filter(|id| !analyse.concurrentes.contains_key(*id))
        .cloned()
        .collect();
    // Ce qui laisserait une note protégée illisible, ou ferait tout refuser, attend.
    let ouvre = |dossier: &str, verrou: &LockInfo| {
        (trousseau.cle_de(dossier))
            .is_some_and(|cle| chiffrement::verifier_cle_brute(verrou, cle.octets()).is_some())
    };
    // Changés ici depuis l'analyse, même sans action au plan (mot de passe d'un dossier) : l'autre
    // côté a toujours la version d'avant, qu'il faut lui demander.
    let actuelles = empreintes(&avant);
    let mut anciens = analyse.anciens.clone();
    let partis: Vec<String> = (analyse.empreintes_locales.iter())
        .filter(|(id, e)| actuelles.get(*id) != Some(*e))
        .filter(|(id, e)| analyse.etat_distant.empreintes.get(*id) == Some(*e))
        .map(|(id, _)| id.clone())
        .collect();
    if !partis.is_empty() {
        anciens.extend(distant.lire(&partis)?.into_iter().map(|i| (i.id.clone(), i)));
    }
    let dossier_la_bas = |dossier: &str| {
        let ici = || avant.iter().find(|i| i.id == dossier);
        (analyse.distants.get(dossier).or_else(|| anciens.get(dossier))).or_else(ici)
    };
    let registre = registre::lire_registre(magasin, &analyse.source)?;
    let mut illisibles = deja_illisibles(&registre, &analyse.etat_distant, dossier_la_bas);
    for (id, item) in &analyse.distants {
        let porteur = item.lock_owner_id.as_deref().filter(|p| p != id);
        let verrou = porteur.and_then(dossier_la_bas).and_then(|d| d.lock.as_ref());
        if let (Some(charge), Some(dossier), Some(verrou)) = (&item.encrypted, porteur, verrou)
            && let Some(empreinte) = analyse.etat_distant.empreintes.get(id)
            && let Some(cle) = (trousseau.cle_de(dossier))
                .and_then(|cle| chiffrement::verifier_cle_brute(verrou, cle.octets()))
        {
            if chiffrement::dechiffrer_texte(&cle, charge).is_ok() {
                illisibles.remove(id);
            } else {
                let vue = Illisible {
                    empreinte: empreinte.clone(),
                    dossier: dossier.to_owned(),
                    sel: verrou.salt.clone(),
                };
                illisibles.insert(id.clone(), vue);
            }
        }
    }
    registre::noter_illisibles(magasin, &analyse.source, illisibles.clone())?;
    let cotes = Cotes::new(
        plan,
        &avant,
        (&actuelles, &analyse.etat_distant.empreintes),
        &analyse.distants,
        &anciens,
        distant.sous_dossiers_exiges(),
    )
    .avec_illisibles(illisibles.into_keys().collect());
    let mut tenue = groupes::tenir(&cotes, &admis, &ouvre);
    let dossier_donnees = magasin.emplacement().racine().to_path_buf();

    // 1-2. Vers le PC : une transaction avec la règle des coffres ; les images nouvelles posées
    // dans la transaction, les remplacements après (FR-107, D-037).
    let mut arrivees: Vec<Item> = Vec::new();
    let mut images_recues: Vec<ImageRecue> = Vec::new();
    for id in plan.copies_ordonnees(false) {
        if !tenue.passent.contains(id) || plan.action(id) != Action::CopierVersLocal {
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
    // Les notes supprimées là-bas d'abord : restées en place, elles feraient refuser le nouveau
    // verrou de leur dossier. La corbeille garde celui qui les ouvre. Une note modifiée pendant ce
    // temps reste, et son dossier attend avec elle.
    let operations = Operations::new(magasin, trousseau);
    let notes: Vec<&String> = (tenue.passent.iter())
        .filter(|id| plan.action(id) == Action::SupprimerLocal)
        .filter(|id| avant.iter().any(|i| &i.id == *id && i.est_note()))
        .collect();
    let mut gardees: BTreeSet<String> = BTreeSet::new();
    for id in notes {
        let telle_quelle = |concernes: &[&Item]| {
            concernes.len() == 1 && analyse.empreintes_locales.get(id) == Some(&empreinte(concernes[0]))
        };
        match operations.supprimer_si(id, Origine::Synchro, &telle_quelle) {
            Ok(Some(_)) | Err(ErreurCorbeille::Introuvable { .. }) => {
                rapport.appliques.insert(id.clone());
            }
            Ok(None) => {
                gardees.insert(id.clone());
            }
            Err(e) => return Err(e.into()),
        }
    }
    if !gardees.is_empty() {
        admis.retain(|id| !gardees.contains(id));
        rapport.modifies_depuis_analyse.extend(gardees);
        tenue = groupes::tenir(&cotes, &admis, &ouvre);
        arrivees.retain(|i| tenue.passent.contains(&i.id));
    }
    let accepte = |id: &str, action: Action| tenue.passent.contains(id) && plan.action(id) == action;
    let racines_locales: BTreeSet<&str> = plan
        .decisions
        .iter()
        .filter(|(id, d)| d.a_la_racine && accepte(id, Action::CopierVersDistant))
        .map(|(id, _)| id.as_str())
        .collect();
    // Dossiers à supprimer que la règle des coffres vient de changer (dossier parent qui n'est plus
    // protégé) : c'est sous cette forme qu'ils sont encore « tels quels ».
    let mut attendues_ici = analyse.empreintes_locales.clone();
    if !arrivees.is_empty() || !racines_locales.is_empty() || !tenue.a_renvoyer.is_empty() {
        let mut posees: Vec<String> = Vec::new();
        let issue = magasin.modifier(|base| {
            // Mot de passe changé ici pendant la réception des images : tout a été décidé avec
            // l'ancien. Rien n'est écrit.
            if let Some(dossier) = verrou_change(&avant, base) {
                return Err(ErreurSynchro::Coffre(ErreurCoffre::CoffreIncoherent {
                    element: dossier,
                    raison: Incoherence::VerrouChange,
                }));
            }
            let releve = Releve::de(base);
            // Encore la même version qu'à l'analyse ? Sinon, rien pour cet élément.
            let change = |base: &Vec<Item>, id: &str| {
                base.iter().find(|i| i.id == id).map(empreinte) != analyse.empreintes_locales.get(id).cloned()
            };
            let partants: Vec<&String> = (plan.decisions.keys())
                .filter(|id| accepte(id, Action::SupprimerLocal) && !change(base, id))
                .collect();
            let mut ecartes: BTreeSet<String> = (arrivees.iter())
                .filter(|i| change(base, &i.id))
                .map(|i| i.id.clone())
                .collect();
            sans_leur_dossier(base, &arrivees, &mut ecartes);
            let mut ecrits: Vec<String> = Vec::new();
            for item in arrivees.iter().filter(|i| !ecartes.contains(&i.id)) {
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
            rompre_les_boucles(base, &ecrits);
            // Un sous-dossier inchangé que le téléphone exige avec son dossier : « déjà dans cet
            // état », il ne compterait pas. Sa date avance d'une milliseconde.
            for item in base.iter_mut() {
                if tenue.a_renvoyer.contains(&item.id) && !ecartes.contains(&item.id) {
                    item.updated_at += 1;
                }
            }
            let bilan = coffres::faire_respecter(&releve, &mut base[..], &ecrits, trousseau)?;
            for item in base.iter().filter(|i| partants.contains(&&i.id)) {
                attendues_ici.insert(item.id.clone(), empreinte(item));
            }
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
                // Décidé sans ce qui a changé ici pendant la réception des images (mot de passe, note
                // ajoutée dans un dossier qui arrive protégé) : ce n'est pas une erreur.
                let maintenant = empreintes(&magasin.lire()?);
                let changes: BTreeSet<String> = (actuelles.keys().chain(maintenant.keys()))
                    .filter(|id| actuelles.get(*id) != maintenant.get(*id))
                    .cloned()
                    .collect();
                return match erreur {
                    ErreurSynchro::Coffre(_) if !changes.is_empty() => Ok(tout_attend(changes)),
                    erreur => Err(erreur),
                };
            }
        };
        trousseau.oublier_contenu(ecrits.iter().chain(bilan.modifies()));
        trousseau.oublier(&bilan.verrous_changes);
        if devenue_protegee(&avant, &magasin.lire()?) {
            traces::effacer_ou_signaler(magasin, trousseau);
        }
        arrivees.retain(|i| !ecartes.contains(&i.id));
        rapport.modifies_depuis_analyse.extend(ecartes);
        rapport.appliques.extend(arrivees.iter().map(|i| i.id.clone()));
        remplacer_images(&dossier_donnees, &recues)?;
    }
    let mut concurrentes_reprises = analyse.concurrentes_connues.clone();
    for (id, version) in &analyse.concurrentes {
        if acceptes.contains(id)
            && !modifies.contains(id)
            && let Some(item) = analyse.distants.get(id)
            && ajouter_concurrente(magasin, trousseau, plan, item, &tenue.desaccords, distant)?
        {
            rapport.appliques.insert(id.clone());
            concurrentes_reprises.insert(version.clone());
            arrivees.push(item.clone());
        }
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
        // Encore telles qu'à l'analyse, sous le verrou ? Une saisie pendant la synchro garde sa
        // note (et le dossier qui la contient).
        let telles_quelles = |concernes: &[&Item]| {
            concernes
                .iter()
                .all(|i| partants.contains(i.id.as_str()) && attendues_ici.get(&i.id) == Some(&empreinte(i)))
        };
        match operations.supprimer_si(id, Origine::Synchro, &telles_quelles) {
            Ok(Some(_)) | Err(ErreurCorbeille::Introuvable { .. }) => {
                rapport.appliques.insert(id.to_owned());
            }
            Ok(None) => {
                rapport.modifies_depuis_analyse.insert(id.to_owned());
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
    for id in &tenue.a_renvoyer {
        if !envoyes.contains(id) && !rapport.modifies_depuis_analyse.contains(id) {
            envoyes.push(id.clone());
        }
    }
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
    recuperer_images(&dossier_donnees, &finals, &analyse.etat_distant, distant)?;
    // Pareils des deux côtés, mais une image a pu rester ici : la synchro qui l'envoyait a été coupée,
    // ou la photo a été retrouvée depuis dans une sauvegarde. S'il ne dit pas lesquelles lui manquent,
    // le téléphone n'est interrogé que pour les notes d'une synchro coupée.
    let absentes = analyse.etat_distant.images_absentes.as_ref();
    let incomplets: Vec<String> = match absentes {
        Some(absentes) if absentes.is_empty() => Vec::new(),
        Some(absentes) => (finals.iter())
            .filter(|i| !images_de(i).is_disjoint(absentes))
            .map(|i| i.id.clone())
            .collect(),
        None => arrives_sans_accord(magasin, analyse)?,
    };
    for id in incomplets {
        let Some(item) = locaux
            .get(id.as_str())
            .filter(|i| Some(empreinte(i)) == attendue(&id))
        else {
            continue;
        };
        let mut manquent = false;
        for image in images_de(item) {
            let absente = match absentes {
                Some(absentes) => absentes.contains(&image),
                None => distant.lire_image(&image)?.is_none(),
            };
            if absente && let Some(contenu) = images::lire_chiffre(&dossier_donnees, &image)? {
                envoi.images.insert(image, contenu);
                manquent = true;
            }
        }
        if manquent {
            envoi.ecrire.push(((*item).clone(), attendue(&id)));
        }
    }
    for (id, _) in plan
        .decisions
        .iter()
        .filter(|(id, _)| accepte(id, Action::SupprimerDistant))
    {
        if let Some(valeur) = attendue(id) {
            envoi.supprimer.push((id.clone(), valeur));
            let parent = analyse.anciens.get(id).or(analyse.distants.get(id));
            envoi
                .parents
                .insert(id.clone(), parent.and_then(|b| b.parent_id.clone()));
        }
    }
    envoi.groupes = tenue.ensembles;
    let mut non_envoyes: BTreeSet<String> = BTreeSet::new();
    let recues = (arrivees.iter())
        .filter_map(|i| Some((i.id.clone(), analyse.etat_distant.empreintes.get(&i.id)?.clone())));
    registre::noter_en_route(magasin, &analyse.source, recues.chain(qui_partent(&envoi)))?;
    if !analyse.appareil_change {
        let recus: Vec<&Item> = (arrivees.iter())
            .filter_map(|i| locaux.get(i.id.as_str()).copied())
            .filter(|i| Some(empreinte(i)) == attendue(&i.id))
            .collect();
        let appareil = analyse.etat_distant.appareil.as_deref();
        registre::accorder_recus(magasin, &analyse.source, appareil, &recus, maintenant)?;
    }
    if !envoi.est_vide() {
        envoi = envoi.avec_temoins(&finals, &analyse.etat_distant);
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
    for id in tenue.pas_vides {
        rapport.refuses.insert(id.clone(), PAS_VIDE_LA_BAS.to_owned());
        non_envoyes.insert(id);
    }
    for (dossier, retenu) in tenue.retenus.iter().chain(&analyse.retenus) {
        if let Some(message) = retenu.message() {
            rapport.refuses.insert(dossier.clone(), message);
            non_envoyes.insert(dossier.clone());
        }
        rapport.en_attente.extend(retenu.membres.iter().cloned());
    }

    // 5. Accord : ce que l'autre côté a maintenant, là où les deux côtés concordent.
    let mut accordes: Vec<Item> = Vec::new();
    let mut conserves: BTreeSet<String> = (analyse.retenus.values())
        .flat_map(|r| r.membres.clone())
        .collect();
    let envoyes_ok: HashMap<&str, &Item> = envoi
        .ecrire
        .iter()
        .filter(|(i, _)| !rapport.refuses.contains_key(&i.id))
        .map(|(i, _)| (i.id.as_str(), i))
        .collect();
    for (id, decision) in &plan.decisions {
        if conserves.contains(id) {
            continue;
        }
        let local = locaux.get(id.as_str()).copied();
        if let Some(envoye) = envoyes_ok.get(id.as_str()) {
            accordes.push((*envoye).clone());
            continue;
        }
        let applique = rapport.appliques.contains(id);
        match decision.action {
            Action::Rien => match (local, analyse.etat_distant.empreintes.get(id)) {
                (Some(l), Some(d)) if &empreinte(l) == d => accordes.push(l.clone()),
                // Changé ici depuis l'analyse : sans son accord, il passerait la prochaine fois pour
                // créé des deux côtés.
                (_, Some(_)) => {
                    conserves.insert(id.clone());
                }
                _ => {}
            },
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
        concurrentes_reprises: &concurrentes_reprises,
        maintenant,
    })?;
    // FR-112 : un élément qui n'est pas parti (trop volumineux) ou que l'autre côté n'accepte pas
    // (400) garde son accord précédent (`conserves`) et n'empêche pas d'enregistrer celui des
    // autres ; tout autre refus (409 : l'autre côté a changé) laisse le registre tel quel.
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

/// Écarte ce qui arrive dans un dossier supprimé ici depuis l'analyse : rangé dedans, personne ne le
/// verrait. Chacun reste où il était, et la synchronisation suivante décide.
fn sans_leur_dossier(base: &[Item], arrivees: &[Item], ecartes: &mut BTreeSet<String>) {
    loop {
        let admises: Vec<&Item> = arrivees.iter().filter(|i| !ecartes.contains(&i.id)).collect();
        let presents: BTreeSet<&str> = (base.iter().chain(admises.iter().copied()))
            .map(|i| i.id.as_str())
            .collect();
        let perdues: Vec<String> = (admises.iter())
            .filter(|i| i.parent_id.as_deref().is_some_and(|p| !presents.contains(p)))
            .map(|i| i.id.clone())
            .collect();
        if perdues.is_empty() {
            return;
        }
        ecartes.extend(perdues);
    }
}

/// Redemande les images dont le fichier manque à ce PC pour des notes que l'autre côté a aussi.
fn recuperer_images(
    dossier_donnees: &std::path::Path,
    base: &[Item],
    etat: &EtatDistant,
    distant: &mut dyn Distant,
) -> Resultat<()> {
    let presentes = images::presentes(dossier_donnees)?;
    let la_bas = |image: &String| etat.images_absentes.as_ref().is_none_or(|a| !a.contains(image));
    let manquent: BTreeSet<String> = (base.iter())
        .filter(|i| etat.empreintes.contains_key(&i.id))
        .flat_map(images_de)
        .filter(|image| !presentes.contains(image) && la_bas(image))
        .collect();
    for image in manquent {
        if let Some(contenu) = distant.lire_image(&image)? {
            images::reposer_chiffre(dossier_donnees, &image, &contenu)?;
        }
    }
    Ok(())
}

/// Ce que l'autre côté aura reçu, à noter avant l'envoi ([`registre::noter_en_route`]).
fn qui_partent(envoi: &Envoi) -> impl Iterator<Item = (String, String)> {
    (envoi.ecrire.iter()).map(|(item, _)| (item.id.clone(), empreinte(item)))
}

/// Éléments déjà pareils des deux côtés à l'analyse, sans que l'accord en ait été enregistré, ou
/// repris d'une synchro coupée.
fn arrives_sans_accord(magasin: &Magasin, analyse: &Analyse) -> Resultat<Vec<String>> {
    let registre = registre::lire_registre(magasin, &analyse.source)?;
    let accorde = |id: &str| {
        !analyse.appareil_change
            && !registre.en_route.contains_key(id)
            && (registre.elements.get(id))
                .is_some_and(|a| analyse.empreintes_locales.get(id) == Some(&a.empreinte))
    };
    Ok((analyse.plan.decisions.iter())
        .filter(|(id, d)| d.action == Action::Rien && !accorde(id))
        .map(|(id, _)| id.clone())
        .collect())
}

// ------------------------------------------------------------------ conflits (FR-083)

/// Versions d'un conflit à fusionner, y compris sur une note protégée : son contenu n'est comparé
/// que si son coffre est ouvert (déchiffré par le trousseau, jamais écrit). `None` : pas de
/// fusion possible — coffre fermé (« choix sans comparaison »), porteurs différents, dossier ou
/// suppression d'un côté.
pub fn versions_du_conflit(
    trousseau: &Trousseau,
    conflit: TypeConflit,
    base: Option<&Item>,
    pc: &Item,
    distant: &Item,
) -> Option<Versions> {
    // Une base égale à l'une des deux versions n'est pas leur ancêtre : le service cloud a renommé
    // la nôtre au profit d'une autre, partie d'un accord plus ancien. La fusion croirait que seul
    // l'autre côté a changé et perdrait notre texte ; sans base, elle demande.
    let base = base.filter(|b| {
        let valeur = empreinte(b);
        valeur != empreinte(pc) && valeur != empreinte(distant)
    });
    if pc.encrypted.is_none() && distant.encrypted.is_none() {
        return Versions::de(conflit, base, pc, distant);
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
    Versions::de(conflit, base.as_ref(), &pc, &distant)
}

/// Dossier supprimé de l'autre côté, gardé ici parce qu'il n'est pas vide.
const DOSSIER_PAS_VIDE: &str = "Dossier supprimé de l'autre côté mais qui contient encore des éléments ici : \
     gardez-le, ou déplacez-les d'abord";

/// Dossier supprimé ici, gardé de l'autre côté pour la même raison.
const PAS_VIDE_LA_BAS: &str = "Dossier supprimé ici mais qui contient encore des éléments de l'autre côté : \
     il partira avec eux";

/// Fusion que ni le téléphone ni ce PC n'accepteraient.
const FUSION_TROP_LONGUE: &str = "Réunies, les deux versions sont trop longues pour une seule note";

/// Conflit sur une note dont le dossier protégé n'a pas le même mot de passe des deux côtés.
const VERROUS_DIFFERENTS: &str = "Le dossier protégé de cette note n'a pas le même mot de passe des \
     deux côtés : synchronisez-le d'abord, puis refaites ce choix";

fn protege_et_ferme(dossier: &Item) -> String {
    let titre = dossier.title.trim();
    format!("« {titre} » est protégé et fermé : ouvrez-le, puis synchronisez à nouveau")
}

/// `id`, ou un dossier où il est rangé, n'est pas dans le même dossier protégé des deux côtés, et son
/// conflit n'est pas tranché : ce qu'il contient, chiffré d'un seul côté, ne va avec l'autre rangement
/// nulle part. Rend ce que l'utilisateur doit faire d'abord. Rangé là-bas, le PC chiffre ce qu'il a. Rangé
/// ici, rien ne remet en clair une note protégée sans qu'il le demande.
fn a_ranger_d_abord(analyse: &Analyse, ici: &[Item], id: &str) -> Option<String> {
    let la_bas: Vec<Item> = (ici.iter())
        .map(|i| (analyse.distants.get(&i.id).or_else(|| analyse.anciens.get(&i.id))).unwrap_or(i))
        .cloned()
        .collect();
    let trouver = |items: &[Item], id: &str| items.iter().find(|i| i.id == id).cloned();
    let mut courant = trouver(ici, id);
    for _ in 0..ici.len() {
        let item = courant?;
        let ailleurs = trouver(&la_bas, &item.id).is_some_and(|i| i.parent_id != item.parent_id);
        let en_conflit = matches!(analyse.plan.action(&item.id), Action::Conflit(_));
        let protege_la_bas = coffres::porteur_de(&la_bas, &item.id);
        if item.est_dossier()
            && ailleurs
            && en_conflit
            && coffres::porteur_de(ici, &item.id) != protege_la_bas
        {
            let titre = item.title.trim();
            return Some(match protege_la_bas {
                Some(_) => format!(
                    "« {titre} » est rangé dans un dossier protégé de l'autre côté seulement, et son contenu \
                     a changé : gardez d'abord, pour ce dossier, la version de l'autre appareil, puis refaites \
                     ce choix"
                ),
                None => format!(
                    "« {titre} » est rangé dans un dossier protégé sur ce PC seulement, et son contenu a \
                     changé : sortez-le de ce dossier protégé, synchronisez, puis remettez-le"
                ),
            });
        }
        courant = item.parent_id.and_then(|p| trouver(ici, &p));
    }
    None
}

const PLUS_RIEN_NE_L_OUVRE: &str = "La version de l'autre côté est chiffrée avec un mot de passe que son \
     dossier n'a plus : écartée, elle serait perdue. Retirez son mot de passe partout où il en a un, \
     synchronisez, puis refaites ce choix";

/// Dossier dont le verrou ouvre `version`, une note chiffrée de l'autre côté : celui qui y est, une copie
/// renommée par un service cloud, ou celui d'ici. Un verrou que la clé ouverte ici dément est laissé de
/// côté. `None` : le mot de passe a changé, ou été retiré, pendant qu'un autre PC l'écrivait ; ou deux PC
/// en ont mis un à la fois, et aucune clé ne dit ici lequel est le bon.
fn dossier_qui_ouvre(
    trousseau: &Trousseau,
    ici: &[Item],
    concurrentes: &[Item],
    version: &Item,
    porteur: &str,
    distant: &mut dyn Distant,
) -> Resultat<Option<Item>> {
    let ouvre = |dossier: &Item| {
        let cle = (trousseau.cle_de(porteur).zip(dossier.lock.as_ref()))
            .and_then(|(cle, verrou)| chiffrement::verifier_cle_brute(verrou, cle.octets()));
        let charge = version.encrypted.as_ref().zip(cle);
        charge.is_none_or(|(charge, cle)| chiffrement::dechiffrer_texte(&cle, charge).is_ok())
    };
    let la_bas: Vec<Item> = (distant.lire(&[porteur.to_owned()])?.into_iter())
        .chain(concurrentes.iter().cloned())
        .filter(|d| d.id == porteur && d.lock.is_some())
        .collect();
    let deux_verrous = (la_bas.windows(2)).any(|d| !meme_verrou(d[0].lock.as_ref(), d[1].lock.as_ref()));
    if deux_verrous && trousseau.cle_de(porteur).is_none() {
        return Ok(None);
    }
    Ok((la_bas.into_iter().chain(ici.iter().cloned()))
        .find(|d| d.id == porteur && d.lock.is_some() && ouvre(d)))
}

/// Un dossier (ou une note) présent dans `avant` et `apres`, dont le mot de passe n'y est pas le même.
/// Un élément supprimé entre-temps n'en est pas un : son verrou part avec lui.
fn verrou_change(avant: &[Item], apres: &[Item]) -> Option<String> {
    let verrou = |i: &Item| i.lock.as_ref().map(|v| (v.salt.clone(), v.check.clone()));
    let avant: HashMap<&str, _> = avant.iter().map(|i| (i.id.as_str(), verrou(i))).collect();
    (apres.iter())
        .find(|i| avant.get(i.id.as_str()).is_some_and(|v| *v != verrou(i)))
        .map(|i| i.id.clone())
}

/// Un dossier rangé ici dans un autre qui, là-bas, l'a été dans le premier : les deux déplacements
/// réunis font une boucle, et tout ce qu'elle contient quitte l'arborescence. Un de ses dossiers
/// passe à la racine : de préférence celui d'`ecrits`, sinon le premier qui porte son verrou ou n'est
/// pas protégé (les autres n'y seraient plus lisibles).
fn rompre_les_boucles(base: &mut [Item], ecrits: &[String]) {
    let mut parents: HashMap<String, String> = (base.iter())
        .filter_map(|i| Some((i.id.clone(), i.parent_id.clone()?)))
        .collect();
    for id in ecrits {
        let mut boucle = vec![id.clone()];
        let mut suivant = parents.get(id);
        while let Some(parent) = suivant.filter(|p| *p != id && boucle.len() <= base.len()) {
            boucle.push(parent.clone());
            suivant = parents.get(parent);
        }
        if suivant != Some(id) {
            continue;
        }
        let libre = |i: &Item| i.lock.is_some() || i.lock_owner_id.is_none();
        for place in boucle {
            if let Some(item) = base.iter_mut().find(|i| i.id == place).filter(|i| libre(i)) {
                item.parent_id = None;
                parents.remove(&place);
                break;
            }
        }
    }
}

/// Une note en clair dans `avant` est-elle protégée dans `apres` ?
fn devenue_protegee(avant: &[Item], apres: &[Item]) -> bool {
    let en_clair: BTreeSet<&str> = (avant.iter())
        .filter(|i| i.est_note() && i.encrypted.is_none())
        .map(|i| i.id.as_str())
        .collect();
    (apres.iter()).any(|i| i.encrypted.is_some() && en_clair.contains(i.id.as_str()))
}

/// Décision prise sur un conflit.
#[derive(Debug, Clone, PartialEq)]
pub enum Choix {
    /// La version du PC (ou sa suppression) s'impose des deux côtés.
    GarderPc,
    /// La version de l'autre côté (ou sa suppression) s'impose des deux côtés.
    GarderDistant,
    /// La version de l'autre côté garde l'identifiant ; celle du PC devient une copie
    /// « <titre> (PC) » des deux côtés. Sur une suppression : la version qui existe est gardée. Un
    /// dossier n'a que son nom et sa place : ceux de l'autre côté sont gardés.
    GarderLesDeux,
    /// Contenu fusionné ; rechiffré avec la clé de son coffre si la note est protégée (le coffre
    /// doit alors être ouvert).
    Fusion { titre: String, blocs: Vec<Block> },
}

/// Range dans la corbeille du PC les versions d'une note que `choix` va faire disparaître, avec leurs
/// images : un choix trop rapide se rattrape, même pour la version du téléphone, qui n'a pas de
/// corbeille. Celle du PC supprimée des deux côtés y va d'elle-même.
///
/// Une version en clair écartée au profit d'une version protégée y va chiffrée, comme elle ; `None` si
/// son dossier est fermé : rien n'est rangé. Le mot de passe n'est pas encore sur ce PC : il n'y a
/// rien à ouvrir, elle sera chiffrée à la première ouverture (`traces::proteger_corbeille`). Rend sinon
/// les entrées créées, et si c'est la version de l'autre côté.
fn mettre_de_cote(
    magasin: &Magasin,
    trousseau: &Trousseau,
    choix: &Choix,
    local: Option<&Item>,
    lu: Option<&Item>,
    concurrentes: &[Item],
    distant: &mut dyn Distant,
) -> Resultat<Option<Vec<(String, bool)>>> {
    let ecartees: Vec<&Item> = match choix {
        Choix::GarderPc => lu.into_iter().collect(),
        Choix::GarderDistant => local.filter(|_| lu.is_some()).into_iter().collect(),
        Choix::GarderLesDeux => Vec::new(),
        Choix::Fusion { titre, blocs } => (local.into_iter().chain(lu))
            .filter(|i| {
                let lue = trousseau.blocs_de(i).map(|blocks| Item {
                    blocks,
                    ..(*i).clone()
                });
                !lue.is_some_and(|version| tout_y_est(&version, titre, blocs))
            })
            .collect(),
    };
    let memes = matches!((local, lu), (Some(l), Some(d))
        if l.title == d.title && doublons::meme_contenu(l, d));
    let base = magasin.lire()?;
    let a_ouvrir = |protegee: &Item| {
        (base.iter()).any(|i| Some(&i.id) == protegee.lock_owner_id.as_ref() && i.lock.is_some())
    };
    let mut a_ranger: Vec<(Item, Option<Item>, bool)> = Vec::new();
    for item in ecartees.into_iter().filter(|i| i.est_note() && !memes) {
        let est_lue = lu == Some(item);
        let gardee = if est_lue { local } else { lu };
        let rangee = match gardee.filter(|g| g.encrypted.is_some() && item.encrypted.is_none()) {
            Some(protegee) => trousseau
                .proteger_comme(protegee, item)
                .or_else(|| (!a_ouvrir(protegee)).then(|| item.clone())),
            None => Some(item.clone()),
        };
        let Some(rangee) = rangee else {
            return Ok(None);
        };
        let mut coffre = None;
        if est_lue {
            let dossier_donnees = magasin.emplacement().racine();
            let recues = preparer_images(trousseau, dossier_donnees, item, distant)?;
            poser_nouvelles(dossier_donnees, &recues, &mut Vec::new())?;
            if let Some(porteur) = item.lock_owner_id.as_ref().filter(|p| **p != item.id) {
                let ici = base.iter().find(|i| &i.id == porteur);
                coffre = dossier_qui_ouvre(trousseau, &base, concurrentes, item, porteur, distant)?
                    .filter(|d| ici.is_none_or(|i| i.lock != d.lock));
            }
        }
        a_ranger.push((rangee, coffre, est_lue));
    }
    let operations = Operations::new(magasin, trousseau);
    let mut rangees = Vec::new();
    for (item, coffre, est_lue) in a_ranger {
        let entree = operations.mettre_de_cote(&item, coffre, Origine::Synchro)?;
        rangees.push((entree, est_lue));
    }
    Ok(Some(rangees))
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
    let manquants = reunir(magasin, trousseau, analyse)?;
    if !manquants.is_empty() {
        return Ok(Rapport {
            en_attente: BTreeSet::from([id.to_owned()]),
            modifies_depuis_analyse: manquants,
            ..Rapport::default()
        });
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
        Choix::GarderLesDeux if lu.as_ref().is_some_and(Item::est_dossier) => Choix::GarderDistant,
        autre => autre,
    };
    let refuser = |raison: &str| -> Resultat<Rapport> {
        Ok(Rapport {
            en_attente: BTreeSet::from([id.to_owned()]),
            refuses: BTreeMap::from([(id.to_owned(), raison.to_owned())]),
            ..Rapport::default()
        })
    };
    if matches!(&choix, Choix::Fusion { blocs, .. } if verifier_bornes(blocs).is_err()) {
        return refuser(FUSION_TROP_LONGUE);
    }
    let mut ouvrant: Option<Item> = None;
    if let Some(version) = lu.as_ref().filter(|i| i.encrypted.is_some())
        && let Some(porteur) = version.lock_owner_id.as_ref().filter(|p| *p != id)
    {
        let (base, concurrentes) = (magasin.lire()?, &analyse.etat_distant.concurrentes);
        ouvrant = dossier_qui_ouvre(trousseau, &base, concurrentes, version, porteur, distant)?;
        if ouvrant.is_none() {
            return refuser(PLUS_RIEN_NE_L_OUVRE);
        }
    }
    let mut copie: Option<Item> = None;
    let mut ecrit = Compteurs::default();
    let retenu: Option<Item> = match &choix {
        Choix::GarderPc => local.clone(),
        Choix::GarderDistant => lu.clone(),
        Choix::GarderLesDeux => {
            // La version de l'autre côté garde l'identifiant ; celle du PC devient une copie
            // « <titre> (PC) » des deux côtés (même contenu stocké, chiffré s'il l'était).
            let base = magasin.lire()?;
            copie = (local.as_ref())
                .map(|l| en_copie(l, note36_core::modele::nouvel_id(), nom_de_la_copie(&base, l)));
            lu.clone()
        }
        Choix::Fusion { titre, blocs } => {
            let modele = local
                .clone()
                .or(lu.clone())
                .ok_or_else(|| ErreurSynchro::PasUnConflit(id.to_owned()))?;
            let mut item = match trousseau.preparer_ecriture(&modele, blocs.clone()) {
                // Refermé pendant que l'utilisateur comparait.
                Err(ErreurAcces::Verrouille) => {
                    let porteur = modele.lock_owner_id.as_deref();
                    let base = magasin.lire()?;
                    let dossier = base.iter().find(|i| Some(i.id.as_str()) == porteur);
                    return refuser(&protege_et_ferme(dossier.unwrap_or(&modele)));
                }
                ecrite => ecrite?,
            };
            item.title = titre.clone();
            Some(item)
        }
    };

    // Supprimés de ce côté avec la note, ses dossiers reviennent avec elle.
    let mut rapportes: Vec<Item> = Vec::new();
    if choix != Choix::GarderPc {
        let mut parent = retenu.as_ref().and_then(|i| i.parent_id.clone());
        while let Some(id) = parent.filter(|p| !analyse.empreintes_locales.contains_key(p)) {
            let Some(dossier) = distant.lire(&[id])?.pop() else {
                break;
            };
            parent = dossier.parent_id.clone();
            rapportes.push(dossier);
            if rapportes.len() > analyse.etat_distant.empreintes.len() {
                break;
            }
        }
    }
    // Le dossier d'un PC avec la note d'un autre, livrés par un service cloud : elle ne s'y ouvrirait pas.
    let ferme_a_la_note = |dossier: &Item| {
        (ouvrant.as_ref())
            .is_some_and(|o| o.id == dossier.id && !meme_verrou(o.lock.as_ref(), dossier.lock.as_ref()))
    };
    if rapportes.iter().any(ferme_a_la_note) {
        return refuser(PLUS_RIEN_NE_L_OUVRE);
    }
    let manque_la_bas = |items: &[Item], item: &Item| {
        let mut manquants: Vec<Item> = Vec::new();
        let mut parent = item.parent_id.clone();
        while let Some(dossier) = (parent.filter(|p| !analyse.etat_distant.empreintes.contains_key(p)))
            .and_then(|p| items.iter().find(|i| i.id == p))
            .filter(|_| manquants.len() < items.len())
        {
            parent = dossier.parent_id.clone();
            manquants.push(dossier.clone());
        }
        manquants
    };

    // Une version chiffrée ne passe d'un côté à l'autre que si le verrou y est le même.
    let versions = || retenu.iter().chain(&copie).filter(|i| i.encrypted.is_some());
    let dossiers: BTreeSet<String> = versions()
        .filter_map(|i| i.lock_owner_id.clone())
        .filter(|dossier| versions().all(|i| &i.id != dossier))
        .collect();
    if !dossiers.is_empty() {
        let mut ici = magasin.lire()?.to_vec();
        ici.extend(rapportes.iter().cloned());
        let mut la_bas = distant.lire(&dossiers.iter().cloned().collect::<Vec<_>>())?;
        for item in retenu.iter().chain(&copie) {
            la_bas.extend(manque_la_bas(&ici, item));
        }
        for dossier in dossiers {
            let verrou = |items: &[Item]| {
                let item = items.iter().find(|i| i.id == dossier)?;
                item.lock.as_ref().map(|v| (v.salt.clone(), v.check.clone()))
            };
            if verrou(&ici).is_none() || verrou(&ici) != verrou(&la_bas) {
                return refuser(VERROUS_DIFFERENTS);
            }
        }
    }

    let ferme = |porteur: Option<&str>| {
        let base = magasin.lire()?;
        let dossier = (base.iter().chain(&retenu).chain(&rapportes)).find(|i| Some(i.id.as_str()) == porteur);
        refuser(&protege_et_ferme(dossier.unwrap_or(&Item::default())))
    };
    // Rien n'a changé finalement : les versions mises de côté sont toujours à leur place.
    let reprendre = |rangees: &[(String, bool)]| {
        let operations = Operations::new(magasin, trousseau);
        for (entree, _) in rangees {
            if let Err(e) = operations.vider(entree) {
                eprintln!("36note : copie inutile gardée dans la corbeille : {e}");
            }
        }
    };

    // Côté PC : images préparées avant, posées seulement si la transaction est admise (FR-107).
    let dossier_donnees = magasin.emplacement().racine().to_path_buf();
    let rangees = mettre_de_cote(
        magasin,
        trousseau,
        &choix,
        local.as_ref(),
        lu.as_ref(),
        &analyse.etat_distant.concurrentes,
        distant,
    )?;
    let Some(rangees) = rangees else {
        // Une version en clair ne va pas dans la corbeille à la place d'une version protégée.
        return ferme(retenu.as_ref().and_then(|i| i.lock_owner_id.as_deref()));
    };
    if choix != Choix::GarderPc {
        match &retenu {
            Some(item) => {
                let recues = preparer_images(trousseau, &dossier_donnees, item, distant)?;
                let mut ecrits = vec![id.to_owned()];
                ecrits.extend(copie.iter().chain(&rapportes).map(|c| c.id.clone()));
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
                    for dossier in &rapportes {
                        // Déjà revenu avec une autre note.
                        if base.iter().all(|i| i.id != dossier.id) {
                            base.push(dossier.clone());
                        }
                    }
                    // Un dossier qui n'est plus nulle part ne revient pas : à la racine.
                    let presents: BTreeSet<String> = base.iter().map(|i| i.id.clone()).collect();
                    for item in base.iter_mut().filter(|i| ecrits.contains(&i.id)) {
                        item.parent_id = item.parent_id.take().filter(|p| presents.contains(p));
                    }
                    rompre_les_boucles(base, &ecrits);
                    let bilan = coffres::faire_respecter(&releve, &mut base[..], &ecrits, trousseau)?;
                    poser_nouvelles(&dossier_donnees, &recues, &mut posees)?;
                    Ok(Some(bilan))
                });
                let bilan = match issue {
                    Ok(Some(bilan)) => bilan,
                    Ok(None) => {
                        reprendre(&rangees);
                        return Ok(Rapport {
                            en_attente: BTreeSet::from([id.to_owned()]),
                            modifies_depuis_analyse: BTreeSet::from([id.to_owned()]),
                            ..Rapport::default()
                        });
                    }
                    Err(erreur) => {
                        images::effacer(&dossier_donnees, &posees);
                        reprendre(&rangees);
                        // Pour cette note seulement : les autres choix s'appliquent.
                        return match erreur {
                            ErreurSynchro::Coffre(ErreurCoffre::CoffreFerme { porteur, .. }) => {
                                ferme(Some(&porteur))
                            }
                            ErreurSynchro::Coffre(e) => {
                                let base = magasin.lire()?;
                                let message = a_ranger_d_abord(analyse, &base, id);
                                refuser(&message.unwrap_or_else(|| e.to_string()))
                            }
                            autre => Err(autre),
                        };
                    }
                };
                trousseau.oublier_contenu(ecrits.iter().chain(bilan.modifies()));
                trousseau.oublier(&bilan.verrous_changes);
                if devenue_protegee(local.as_slice(), &magasin.lire()?) {
                    traces::effacer_ou_signaler(magasin, trousseau);
                }
                remplacer_images(&dossier_donnees, &recues)?;
                ecrit.vers_pc += 1;
            }
            None => {
                // Ce que l'autre côté a supprimé avec le dossier est déjà parti (`appliquer`). Ce
                // qui reste a été gardé, ou attend un choix : le dossier ne l'emporte pas.
                let seul = |concernes: &[&Item]| concernes.len() == 1;
                match Operations::new(magasin, trousseau).supprimer_si(id, Origine::Synchro, &seul) {
                    Ok(Some(_)) => ecrit.supprimees += 1,
                    Err(ErreurCorbeille::Introuvable { .. }) => {}
                    Ok(None) => {
                        return refuser(DOSSIER_PAS_VIDE);
                    }
                    Err(e) => return Err(e.into()),
                }
            }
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
    let mut dossiers: Vec<Item> = Vec::new();
    for (item, _) in &a_envoyer {
        for dossier in manque_la_bas(&finals, item) {
            if dossiers.iter().all(|d| d.id != dossier.id) {
                dossiers.push(dossier);
            }
        }
    }
    if !dossiers.is_empty() {
        // Un choix précédent a déjà pu les y remettre : l'analyse ne le sait pas.
        let ids: Vec<String> = dossiers.iter().map(|d| d.id.clone()).collect();
        let deja: BTreeSet<String> = distant.lire(&ids)?.iter().map(empreinte).collect();
        dossiers.retain(|d| !deja.contains(&empreinte(d)));
    }
    a_envoyer.splice(0..0, dossiers.iter().map(|d| (d.clone(), None)));
    dossiers.extend(rapportes);
    for (item, attendue) in a_envoyer {
        verifier_forme_stockee(&item)?;
        for image in images_de(&item) {
            if let Some(contenu) = images::lire_chiffre(&dossier_donnees, &image)? {
                envoi.images.insert(image, contenu);
            }
        }
        envoi.ecrire.push((item, attendue));
    }
    let mut rapport = Rapport {
        mises_de_cote: rangees.len(),
        ..Rapport::default()
    };
    if !envoi.est_vide() {
        registre::noter_en_route(magasin, &analyse.source, qui_partent(&envoi))?;
        envoi = envoi.avec_temoins(&finals, &analyse.etat_distant);
        rapport.refuses = distant.appliquer(&envoi)?.refuses;
    }
    if let Some(raison) = rapport.refuses.get_mut(id)
        && let Some(message) = a_ranger_d_abord(analyse, &finals, id)
    {
        *raison = message;
    }
    if !rapport.refuses.is_empty() {
        // L'autre côté a toujours sa version : sa copie ne sert à rien, et chaque essai en
        // ajouterait une.
        let (inutiles, gardees): (Vec<_>, Vec<_>) = rangees.into_iter().partition(|(_, est_lue)| *est_lue);
        reprendre(&inutiles);
        rapport.mises_de_cote = gardees.len();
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
            // Et ce qu'un choix refusé en partie a déjà envoyé, comme une copie : sans cela, elle
            // passerait pour créée des deux côtés.
            let partis = registre.en_route.keys();
            (registre.elements.keys().chain(partis))
                .filter(|k| *k != id)
                .cloned()
                .collect()
        };
        let accordes: Vec<Item> = (stocke.into_iter())
            .chain(copie_stockee.clone())
            .chain(dossiers)
            .collect();
        registre::enregistrer_accord_partiel(magasin, &analyse.source, &accordes, &conserves, maintenant)?;
        if let Some(appareil) = appareil {
            registre::enregistrer_appareil(magasin, &analyse.source, appareil)?;
        }
        if let Some(version) = analyse.empreintes_locales.get(id) {
            // Tout est déjà fait : un fichier tenu par un autre programme n'en fait pas un échec. Sa
            // version est notée comme supprimée, sur ce PC et les autres : elle ne reviendra pas en
            // « (copie) », et la prochaine synchro rangera le fichier.
            if !distant.concurrente_tranchee(version)? {
                suppressions::noter(magasin, &id_de_version(id, version), maintenant)?;
            }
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
