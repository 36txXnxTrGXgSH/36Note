//! Corbeille (FR-013) : supprimer n'est jamais définitif par accident, surtout depuis l'IA
//! (cahier § 4). Android n'a pas de corbeille : elle vit **hors des `Item`**, dans
//! `corbeille.json`, qui n'est ni exporté dans un `.36note` ni synchronisé.
//!
//! - [`Operations::supprimer`] retire un élément et ses descendants de `36note.json` et les range,
//!   tels quels (chiffrés compris), dans une entrée de la corbeille. Les fichiers d'images restent
//!   tant que l'entrée existe.
//! - [`Operations::restaurer`] les remet (parent disparu → racine ; ids déjà repris → nouveaux
//!   ids pour toute la copie).
//! - [`Operations::vider`], [`Operations::vider_tout`], [`Operations::purger_corbeille`] :
//!   suppression définitive ; les images que plus rien ne cite sont effacées.
//!
//! Ordre des écritures, pour qu'une panne ne perde jamais rien (au pire un doublon) :
//! supprimer écrit la corbeille **puis** `36note.json` (dans la même transaction, sous le verrou
//! commun) ; restaurer écrit `36note.json` **puis** retire l'entrée.

#[cfg(test)]
mod tests;

use std::collections::{HashMap, HashSet};
use std::io;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::coffres::{self, ErreurCoffre, Releve};
use crate::donnees_pc::Config;
use crate::images;
use crate::magasin::{
    Avertissement, Changement, Emplacement, ErreurMagasin, FichierJson, charger, ecrire_atomique,
    maintenant_ms,
};
use crate::modele::{ChampsInconnus, Item, LockInfo, nouvel_id};
use crate::operations::{Operations, descendants_dans};
use crate::suppressions;

/// Durée d'un jour, en millisecondes.
const JOUR_MS: i64 = 86_400_000;

/// Qui a demandé la suppression.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Origine {
    Application,
    Ia,
    Synchro,
}

/// Une suppression : l'élément visé, ses descendants, et d'où ils venaient.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Entree {
    pub id_entree: String,
    /// Date de la suppression (epoch ms).
    pub supprime_le: i64,
    pub origine: Origine,
    /// Id de l'élément visé par la suppression.
    pub racine: String,
    /// Son parent au moment de la suppression (`None` = racine).
    pub parent_id_origine: Option<String>,
    /// L'élément et ses descendants, tels qu'ils étaient (contenus chiffrés compris).
    pub items: Vec<Item>,
    /// Restauration en cours : ids écrits dans `36note.json`, notés **avant** de les y écrire
    /// (sous le même verrou) ; l'entrée est retirée juste après. Une restauration qui trouve
    /// l'un de ces ids dans les notes sait que le travail est fait : jamais de doublon.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub restauration: Option<Vec<String>>,
    /// Verrou du coffre qui contenait l'élément (porteur hérité, hors de l'entrée) au moment de
    /// la suppression : la restauration exige le même (D-031). Absent hors coffre, ou pour une
    /// entrée plus ancienne.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verrou_porteur: Option<LockInfo>,
    #[serde(flatten)]
    pub extra: ChampsInconnus,
}

impl Entree {
    fn element_racine(&self) -> Option<&Item> {
        self.items.iter().find(|i| i.id == self.racine)
    }

    fn images(&self) -> impl Iterator<Item = &String> {
        self.items.iter().flat_map(|i| &i.image_ids)
    }
}

fn un() -> u32 {
    1
}

/// Contenu de `corbeille.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Corbeille {
    #[serde(default = "un")]
    pub version: u32,
    #[serde(default)]
    pub entrees: Vec<Entree>,
    #[serde(flatten)]
    pub extra: ChampsInconnus,
}

impl Default for Corbeille {
    fn default() -> Self {
        Self {
            version: 1,
            entrees: Vec::new(),
            extra: ChampsInconnus::new(),
        }
    }
}

impl FichierJson for Corbeille {
    fn chemin(emplacement: &Emplacement) -> PathBuf {
        emplacement.corbeille()
    }

    const CHANGEMENT: Changement = Changement::Corbeille;
}

/// Une suppression faite.
#[derive(Debug, Clone, PartialEq)]
pub struct Suppression {
    /// L'entrée créée dans la corbeille.
    pub id_entree: String,
    /// `corbeille.json` était illisible : il a été recommencé vide (son contenu est gardé dans
    /// la copie indiquée). À montrer à l'utilisateur.
    pub avertissement: Option<Avertissement>,
}

/// Ce que l'interface affiche d'une entrée.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResumeEntree {
    pub id_entree: String,
    /// Titre de l'élément supprimé.
    pub titre: String,
    pub supprime_le: i64,
    pub origine: Origine,
    /// Nombre d'éléments (l'élément et ses descendants).
    pub nombre: usize,
    /// L'élément ou l'un de ses descendants est protégé : l'interface n'en montre que le titre
    /// (FR-046).
    pub protege: bool,
}

/// Erreurs de la corbeille.
#[derive(Debug, thiserror::Error)]
pub enum ErreurCorbeille {
    #[error("élément introuvable : {id}")]
    Introuvable { id: String },

    /// L'IA ne supprime pas un élément protégé et fermé.
    #[error("élément protégé et verrouillé : le connecteur IA ne peut pas le supprimer")]
    Verrouille,

    #[error("entrée de corbeille introuvable : {id}")]
    EntreeIntrouvable { id: String },

    /// `corbeille.json` est illisible : rien n'est supprimé tant qu'il n'est pas réparé (le
    /// lister ou le purger le remplace en gardant une copie).
    #[error("la corbeille est illisible : {detail}")]
    CorbeilleIllisible { detail: String },

    /// Le coffre d'origine (porteur hérité) a disparu ou changé de mot de passe : rien n'est
    /// restauré, l'entrée reste dans la corbeille (D-031).
    #[error("Restaurez d'abord le dossier protégé d'origine")]
    PorteurAbsent { porteur: String },

    /// L'état restauré violerait la règle des coffres (D-028) : rien n'est restauré.
    #[error(transparent)]
    Coffre(#[from] ErreurCoffre),

    #[error(transparent)]
    Magasin(#[from] ErreurMagasin),
}

/// Lecture stricte de la corbeille, sous un verrou déjà tenu (dans une transaction des notes).
fn lire_sous_verrou(emplacement: &Emplacement) -> Result<Corbeille, ErreurCorbeille> {
    let chemin = emplacement.corbeille();
    match std::fs::read(&chemin) {
        Ok(octets) => {
            let texte = octets.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&octets);
            serde_json::from_slice(texte).map_err(|e| ErreurCorbeille::CorbeilleIllisible {
                detail: e.to_string(),
            })
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Corbeille::default()),
        Err(e) => Err(ErreurMagasin::io("lire", &chemin, e).into()),
    }
}

impl Operations<'_> {
    /// Envoie un élément et ses descendants à la corbeille ; rend l'id de l'entrée.
    ///
    /// Un dossier qui contient des éléments protégés fermés peut y aller (rien n'est détruit) ;
    /// seule l'origine [`Origine::Ia`] est refusée quand l'élément visé est lui-même verrouillé.
    pub fn supprimer(&self, id: &str, origine: Origine) -> Result<Suppression, ErreurCorbeille> {
        self.supprimer_si(id, origine, &|_| true)?
            .ok_or_else(|| ErreurCorbeille::Introuvable { id: id.to_owned() })
    }

    /// [`Self::supprimer`], seulement si `condition` accepte ce qui partirait — l'élément
    /// d'abord, puis ses descendants — tel que c'est au moment de la transaction (`Ok(None)`
    /// sinon, rien n'est changé). Sert à l'annulation (FR-014) et aux suppressions reçues d'une
    /// synchronisation.
    pub fn supprimer_si(
        &self,
        id: &str,
        origine: Origine,
        condition: &dyn Fn(&[&Item]) -> bool,
    ) -> Result<Option<Suppression>, ErreurCorbeille> {
        let suppression = |id_entree: Option<String>, avertissement| {
            id_entree.map(|id_entree| Suppression {
                id_entree,
                avertissement,
            })
        };
        match self.supprimer_une_fois(id, origine, condition) {
            Err(ErreurCorbeille::CorbeilleIllisible { .. }) => {
                // Corbeille illisible : elle est mise de côté (copie `.illisible-…`) et
                // recommencée vide, ce qui est signalé ; puis la suppression est retentée.
                let ((), avertissement) = self.reparer_corbeille()?;
                Ok(suppression(
                    self.supprimer_une_fois(id, origine, condition)?,
                    avertissement,
                ))
            }
            resultat => Ok(suppression(resultat?, None)),
        }
    }

    /// Range dans la corbeille une version écartée de `item`, sans rien retirer des notes : un choix
    /// fait à la synchronisation se rattrape. Restaurée, elle revient à côté de la note gardée. Ses
    /// images doivent déjà être sur ce PC. `coffre` : son dossier protégé, si ce PC ne l'a pas avec ce
    /// mot de passe ; sans lui dans l'entrée, rien ne pourrait plus la déchiffrer.
    pub fn mettre_de_cote(
        &self,
        item: &Item,
        coffre: Option<Item>,
        origine: Origine,
    ) -> Result<String, ErreurCorbeille> {
        let verrou_porteur = (item.lock_owner_id.as_deref())
            .filter(|porteur| *porteur != item.id && coffre.is_none())
            .map(|porteur| {
                let base = self.magasin.lire()?;
                let porteur = base.iter().find(|i| i.id == porteur);
                Ok::<_, ErreurMagasin>(porteur.and_then(|p| p.lock.clone()))
            })
            .transpose()?
            .flatten();
        let mut item = item.clone();
        if let Some(coffre) = &coffre {
            item.parent_id = Some(coffre.id.clone());
        }
        let racine = coffre.as_ref().unwrap_or(&item);
        let entree = Entree {
            id_entree: nouvel_id(),
            supprime_le: maintenant_ms(),
            origine,
            racine: racine.id.clone(),
            parent_id_origine: racine.parent_id.clone(),
            items: coffre.into_iter().chain([item]).collect(),
            restauration: None,
            verrou_porteur,
            extra: ChampsInconnus::new(),
        };
        let id = entree.id_entree.clone();
        self.magasin.modifier_fichier(|corbeille: &mut Corbeille| {
            corbeille.entrees.push(entree);
            Ok::<_, ErreurCorbeille>(())
        })?;
        Ok(id)
    }

    /// Corbeille illisible : copie `.illisible-…` gardée, fichier recommencé vide.
    fn reparer_corbeille(&self) -> Result<((), Option<Avertissement>), ErreurCorbeille> {
        self.magasin
            .modifier_fichier(|_: &mut Corbeille| Ok::<_, ErreurCorbeille>(()))
    }

    fn supprimer_une_fois(
        &self,
        id: &str,
        origine: Origine,
        condition: &dyn Fn(&[&Item]) -> bool,
    ) -> Result<Option<String>, ErreurCorbeille> {
        let emplacement = self.magasin.emplacement();
        let entree = self.magasin.modifier(|base| {
            let item = base
                .iter()
                .find(|i| i.id == id)
                .ok_or_else(|| ErreurCorbeille::Introuvable { id: id.to_owned() })?;
            let mut concernes: Vec<&Item> = vec![item];
            concernes.extend(descendants_dans(base, id));
            if !condition(&concernes) {
                return Ok(None);
            }
            if origine == Origine::Ia && self.trousseau.est_verrouille(item) {
                return Err(ErreurCorbeille::Verrouille);
            }
            let partants: HashSet<String> = concernes.iter().map(|i| i.id.clone()).collect();
            // D-031 : le verrou du coffre qui contient l'élément, pour vérifier à la restauration
            // que c'est toujours le même.
            let verrou_porteur = item
                .lock_owner_id
                .as_deref()
                .filter(|porteur| *porteur != id)
                .and_then(|porteur| base.iter().find(|i| i.id == porteur))
                .and_then(|porteur| porteur.lock.clone());
            let entree = Entree {
                id_entree: nouvel_id(),
                supprime_le: maintenant_ms(),
                origine,
                racine: id.to_owned(),
                parent_id_origine: item.parent_id.clone(),
                items: base
                    .iter()
                    .filter(|i| partants.contains(&i.id))
                    .cloned()
                    .collect(),
                restauration: None,
                verrou_porteur,
                extra: ChampsInconnus::new(),
            };
            // D-041 : la ligne du journal de l'IA (suppression par le connecteur) avant tout
            // autre fichier ; si elle ne peut pas s'écrire, rien n'est écrit.
            if self.magasin.suite_installee() {
                let restants: Vec<Item> = base
                    .iter()
                    .filter(|i| !partants.contains(&i.id))
                    .cloned()
                    .collect();
                self.magasin
                    .suite_en_avance(base, &restants, Some(&entree.id_entree))?;
            }
            // La corbeille d'abord : si l'écriture des notes échoue ensuite, l'élément existe
            // en double, jamais nulle part.
            let mut corbeille = lire_sous_verrou(emplacement)?;
            corbeille.entrees.push(entree.clone());
            let octets = serde_json::to_vec_pretty(&corbeille).map_err(ErreurMagasin::Serialisation)?;
            self.magasin.noter_ecriture(Changement::Corbeille, &octets);
            ecrire_atomique(&emplacement.corbeille(), &octets)?;
            // Puis les avis de suppression (FR-074), avant `36note.json` : une panne entre les
            // deux laisse au pire un avis pour un élément encore présent, oublié au lancement.
            suppressions::noter_sous_verrou(
                emplacement,
                &partants,
                suppressions::origine_de(origine),
                entree.supprime_le,
            )?;
            base.retain(|i| !partants.contains(&i.id));
            Ok(Some(entree))
        })?;
        let Some(entree) = entree else {
            return Ok(None);
        };
        self.trousseau.oublier(entree.items.iter().map(|i| &i.id));
        Ok(Some(entree.id_entree))
    }

    /// Remet les éléments d'une entrée ; rend leurs ids (nouveaux s'il a fallu en changer).
    ///
    /// Parent d'origine disparu, qui n'est plus un dossier, ou dont la protection a changé →
    /// racine. Si l'un des ids est déjà repris, **toute** la copie reçoit de nouveaux ids
    /// (`parentId` et `lockOwnerId` internes suivent). Les images, jamais effacées tant que
    /// l'entrée existait, sont aussitôt lisibles.
    pub fn restaurer(&self, id_entree: &str) -> Result<Vec<String>, ErreurCorbeille> {
        Ok(self.restaurer_si(id_entree, &|_| true)?.unwrap_or_default())
    }

    /// [`Self::restaurer`], seulement si `condition` accepte les éléments tels qu'ils sont au
    /// moment de la transaction, sous le verrou (`Ok(None)` sinon, rien n'est changé). Sert à
    /// l'annulation (FR-116 : une suppression ne s'annule que si l'élément est toujours absent).
    pub(crate) fn restaurer_si(
        &self,
        id_entree: &str,
        condition: &dyn Fn(&[Item]) -> bool,
    ) -> Result<Option<Vec<String>>, ErreurCorbeille> {
        let emplacement = self.magasin.emplacement();
        let introuvable = || ErreurCorbeille::EntreeIntrouvable {
            id: id_entree.to_owned(),
        };
        // Tout se décide sous le verrou des notes : deux restaurations simultanées (deux
        // processus) ne peuvent pas lire toutes deux l'entrée comme « à faire ».
        let mut chiffres = false;
        let restaures = self.magasin.modifier(|base| {
            if !condition(base) {
                return Ok(None);
            }
            let mut corbeille = lire_sous_verrou(emplacement)?;
            let entree = corbeille
                .entrees
                .iter_mut()
                .find(|e| e.id_entree == id_entree)
                .ok_or_else(introuvable)?;
            if let Some(ids) = &entree.restauration
                && !ids.is_empty()
                && ids.iter().all(|id| base.iter().any(|i| &i.id == id))
            {
                // Déjà restaurée, l'entrée n'a pas encore été retirée. Une partie seulement (une
                // note revenue seule par la synchronisation) : tout est restauré, avec de nouveaux
                // ids, au pire un doublon.
                return Ok(Some(ids.clone()));
            }
            let items = items_a_restaurer(base, entree)?;
            let ids: Vec<String> = items.iter().map(|i| i.id.clone()).collect();
            // D-028 sur l'état final avant toute écriture : un refus laisse l'entrée intacte.
            let releve = Releve::de(base);
            let avant = self.magasin.suite_installee().then(|| base.clone());
            base.extend(items);
            chiffres = !coffres::faire_respecter(&releve, base, &ids, self.trousseau)?
                .chiffres
                .is_empty();
            // D-041 / FR-116 : la ligne du journal (annulation d'une suppression) avant tout
            // autre fichier ; si elle ne peut pas s'écrire, rien n'est écrit.
            if let Some(avant) = &avant {
                self.magasin.suite_en_avance(avant, base, None)?;
            }
            // La marque d'abord : une panne avant l'écriture des notes laisse une marque dont
            // aucun id n'est dans les notes, et la restauration suivante refait tout.
            entree.restauration = Some(ids.clone());
            let octets = serde_json::to_vec_pretty(&corbeille).map_err(ErreurMagasin::Serialisation)?;
            self.magasin.noter_ecriture(Changement::Corbeille, &octets);
            ecrire_atomique(&emplacement.corbeille(), &octets)?;
            // Les éléments reviennent : leurs avis de suppression tombent (FR-074).
            suppressions::retirer_sous_verrou(emplacement, &ids)?;
            Ok::<_, ErreurCorbeille>(Some(ids))
        })?;
        let Some(restaures) = restaures else {
            return Ok(None);
        };

        // Les éléments sont revenus : l'entrée peut partir (une panne ici laisse une entrée
        // marquée, qu'une nouvelle restauration retire sans rien dupliquer).
        self.magasin.modifier_fichier(|corbeille: &mut Corbeille| {
            corbeille.entrees.retain(|e| e.id_entree != id_entree);
            Ok::<_, ErreurCorbeille>(())
        })?;
        if chiffres {
            // Revenue en clair dans un coffre, donc chiffrée au passage.
            crate::traces::effacer_ou_signaler(self.magasin, self.trousseau);
        }
        Ok(Some(restaures))
    }

    /// Supprime définitivement une entrée ; ses images orphelines sont effacées.
    pub fn vider(&self, id_entree: &str) -> Result<(), ErreurCorbeille> {
        self.vider_si(|e| e.id_entree == id_entree, Some(id_entree))
            .map(|_| ())
    }

    /// Vide toute la corbeille ; rend le nombre d'entrées supprimées.
    pub fn vider_tout(&self) -> Result<usize, ErreurCorbeille> {
        self.vider_si(|_| true, None)
    }

    /// Retire les entrées de plus de `jours` jours (supprimées avant `maintenant - jours`).
    pub fn purger_corbeille(&self, maintenant: i64, jours: u32) -> Result<usize, ErreurCorbeille> {
        let limite = maintenant.saturating_sub(i64::from(jours).saturating_mul(JOUR_MS));
        self.vider_si(|e| e.supprime_le < limite, None)
    }

    /// [`Self::purger_corbeille`] avec la durée de `config.json` (`corbeilleJours`, 30 par
    /// défaut) : à appeler au lancement de l'application.
    pub fn purger_corbeille_selon_config(&self, maintenant: i64) -> Result<usize, ErreurCorbeille> {
        let lu = self.magasin.lire_fichier::<Config>()?;
        // Réglages illisibles : la durée choisie est inconnue. Rien n'est effacé pour de bon sur une
        // supposition ; une fois le fichier réécrit, la plus longue s'applique (`si_illisible`).
        if lu.avertissement.is_some() {
            return Ok(0);
        }
        self.purger_corbeille(maintenant, lu.valeur.corbeille_jours)
    }

    fn vider_si(
        &self,
        condition: impl Fn(&Entree) -> bool,
        exigee: Option<&str>,
    ) -> Result<usize, ErreurCorbeille> {
        let emplacement = self.magasin.emplacement();
        // Sous le verrou commun : les entrées retirées et les images encore citées (entrées
        // gardées et notes vivantes, lues sans passer par le magasin, dont le verrou est tenu).
        let ((retirees, orphelines, disparus), _) =
            self.magasin.modifier_fichier(|corbeille: &mut Corbeille| {
                let (retirees, gardees): (Vec<Entree>, Vec<Entree>) = std::mem::take(&mut corbeille.entrees)
                    .into_iter()
                    .partition(|e| condition(e));
                corbeille.entrees = gardees;
                if let Some(id) = exigee
                    && retirees.is_empty()
                {
                    return Err(ErreurCorbeille::EntreeIntrouvable { id: id.to_owned() });
                }
                let mut servies = images_de_la_corbeille(corbeille);
                // Éléments partis pour de bon : ni vivants, ni dans une entrée gardée.
                let mut disparus: HashSet<String> = HashSet::new();
                if !retirees.is_empty() {
                    let vivantes = charger(emplacement)?.items;
                    servies.extend(vivantes.iter().flat_map(|i| i.image_ids.iter().cloned()));
                    disparus.extend(retirees.iter().flat_map(|e| &e.items).map(|i| i.id.clone()));
                    let gardes = corbeille.entrees.iter().flat_map(|e| &e.items);
                    for item in vivantes.iter().chain(gardes) {
                        disparus.remove(&item.id);
                    }
                }
                let orphelines: HashSet<String> = retirees
                    .iter()
                    .flat_map(Entree::images)
                    .filter(|id| !servies.contains(*id))
                    .cloned()
                    .collect();
                Ok((retirees.len(), orphelines, disparus))
            })?;
        // Après l'écriture de la corbeille : plus rien ne peut citer ces images.
        images::effacer(emplacement.racine(), &orphelines);
        crate::traces::oublier_supprimes(self.magasin, &disparus);
        Ok(retirees)
    }

    /// Entrées de la corbeille, les plus récentes d'abord.
    pub fn lister_corbeille(&self) -> Result<Vec<ResumeEntree>, ErreurCorbeille> {
        let mut resumes: Vec<ResumeEntree> = self
            .magasin
            .lire_fichier::<Corbeille>()?
            .valeur
            .entrees
            .iter()
            .map(|e| ResumeEntree {
                id_entree: e.id_entree.clone(),
                titre: e.element_racine().map(|i| i.title.clone()).unwrap_or_default(),
                supprime_le: e.supprime_le,
                origine: e.origine,
                nombre: e.items.len(),
                protege: e.items.iter().any(Item::est_protege),
            })
            .collect();
        resumes.sort_by_key(|r| std::cmp::Reverse(r.supprime_le));
        Ok(resumes)
    }
}

/// Les éléments d'`entree` prêts à rejoindre `base` : nouveaux ids pour toute la copie si l'un
/// est déjà pris ; parent d'origine gardé s'il existe, est un dossier et protège pareil (D-024),
/// sinon racine.
/// Les éléments d'une entrée, prêts à revenir (D-024, D-031) : ids repris par d'autres entre-temps
/// → nouveaux ids ; la racine revient sous son parent d'origine s'il convient, sinon :
/// - sans coffre hérité (élément en clair, ou racine qui porte elle-même son verrou) : à la
///   racine du carnet ;
/// - chiffrée pour un coffre P qui l'englobait : P doit exister avec le même verrou ; la racine
///   revient alors sous son parent d'origine s'il est toujours dans P, sinon directement dans P.
///   P disparu ou changé : [`ErreurCorbeille::PorteurAbsent`], rien n'est restauré.
fn items_a_restaurer(base: &[Item], entree: &Entree) -> Result<Vec<Item>, ErreurCorbeille> {
    let existants: HashSet<&str> = base.iter().map(|i| i.id.as_str()).collect();
    let mut items = entree.items.clone();
    let mut racine = entree.racine.clone();
    if items.iter().any(|i| existants.contains(i.id.as_str())) {
        let nouveaux: HashMap<String, String> = items.iter().map(|i| (i.id.clone(), nouvel_id())).collect();
        let remapper = |id: &mut Option<String>| {
            if let Some(nouveau) = id.as_ref().and_then(|ancien| nouveaux.get(ancien)) {
                *id = Some(nouveau.clone());
            }
        };
        for item in &mut items {
            if let Some(nouveau) = nouveaux.get(&item.id) {
                item.id = nouveau.clone();
            }
            remapper(&mut item.parent_id);
            remapper(&mut item.lock_owner_id);
        }
        racine = nouveaux.get(&racine).cloned().unwrap_or(racine);
    }

    let racine_item = items.iter().find(|i| i.id == racine);
    let proprietaire_herite = racine_item
        .and_then(|r| r.lock_owner_id.clone())
        .filter(|porteur| Some(porteur.as_str()) != racine_item.map(|r| r.id.as_str()));
    let dossier_d_origine = entree
        .parent_id_origine
        .as_deref()
        .filter(|parent| base.iter().any(|p| p.id == *parent && p.est_dossier()));
    let parent = match proprietaire_herite.as_deref() {
        None => dossier_d_origine.filter(|parent| coffres::porteur_de(base, parent).is_none()),
        Some(porteur) => {
            let absent = || ErreurCorbeille::PorteurAbsent {
                porteur: porteur.to_owned(),
            };
            let verrou = base
                .iter()
                .find(|i| i.id == porteur)
                .and_then(|p| p.lock.as_ref())
                .ok_or_else(absent)?;
            // Entrée ancienne sans verrou noté : le coffre présent est admis, `faire_respecter`
            // contrôle ensuite ce qui peut l'être.
            if entree
                .verrou_porteur
                .as_ref()
                .is_some_and(|avant| avant.salt != verrou.salt || avant.check != verrou.check)
            {
                return Err(absent());
            }
            Some(
                dossier_d_origine
                    .filter(|parent| coffres::porteur_de(base, parent) == Some(porteur))
                    .unwrap_or(porteur),
            )
        }
    };
    if let Some(item) = items.iter_mut().find(|i| i.id == racine) {
        item.parent_id = parent.map(str::to_owned);
    }
    // Une échéance déjà passée le ferait effacer pour de bon à la purge suivante, dans la minute :
    // il revient permanent.
    let maintenant = maintenant_ms();
    for item in &mut items {
        // Le faire revenir est un changement : tel qu'au dernier accord, la synchronisation le
        // croirait oublié ici et supprimé là-bas, et le remettrait à la corbeille.
        item.updated_at += 1;
        if item.expires_at.is_some_and(|echeance| echeance <= maintenant) {
            item.expires_at = None;
        }
    }
    Ok(items)
}

/// Images citées par les entrées de la corbeille (à ne pas effacer).
pub(crate) fn images_de_la_corbeille(corbeille: &Corbeille) -> HashSet<String> {
    corbeille
        .entrees
        .iter()
        .flat_map(Entree::images)
        .cloned()
        .collect()
}
