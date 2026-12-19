//! Synchronisation avec un dossier partagé (FR-080) : le format de FR-079 vu comme un
//! [`Distant`] du moteur commun ([`crate::synchro`]).
//!
//! - **État** : chaque `elements/*.36e` est déchiffré, sauf si sa date et sa taille n'ont pas
//!   changé depuis la lecture précédente ([`CacheDossier`], à garder d'une synchro à l'autre) ;
//!   les avis de suppression des **autres** appareils (`suppressions/<appareil>.36e`) forment
//!   les avis distants.
//! - **Copies de conflit** d'un service cloud (`<id> (1).36e`, `<id>-NOM-PC.36e`…) : un fichier
//!   dont l'élément porte un identifiant qui commence son nom, sans l'être, est une version
//!   concurrente ; différente des deux versions, elle est proposée en conflit. Dans tous les cas
//!   elle est **rangée** dans `conflits/` en fin de synchro (jamais détruite).
//! - **Écriture** : seuls les fichiers des éléments copiés ou supprimés sont touchés ; l'empreinte
//!   actuelle du fichier doit être celle attendue (sinon refus, comme le 409 du pont) ; un dossier
//!   ne part pas tant qu'un élément restant le désigne comme parent ; les images sont écrites si
//!   absentes ou différentes, avant l'élément qui les cite.
//! - **Conclusion** : avis de suppression du PC publiés (`suppressions/<pc>.36e`, sans ceux
//!   d'origine « synchro », qui viennent déjà d'ailleurs), copies rangées, puis registre de
//!   l'appareil (`appareils/<pc>.36e`) ; le registre local de la source vient après (FR-076).
//! - **Manifeste** (D-032) : `manifeste.36e` donne la liste complète des éléments. Il est écrit
//!   « en cours » (liste d'avant et liste visée) avant toute écriture, puis final. Une liste lue
//!   qui n'est ni celle du manifeste ni un état intermédiaire cohérent (fichier pas encore livré
//!   par le service, perdu, illisible) arrête la synchro sans rien modifier.
//! - **Dossier absent** (clé USB débranchée) : [`ouvrir_si_branche`] rend `None`, l'état est
//!   « Non branchée », sans erreur.

#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;
use std::time::SystemTime;

use note36_core::empreinte::empreinte;
use note36_core::magasin::Magasin;
use note36_core::magasin::maintenant_ms;
use note36_core::modele::Item;
use note36_core::suppressions::ORIGINE_SYNCHRO;
use note36_core::trousseau::Trousseau;

use crate::mode_fichier::{
    AvisDeSuppression, AvisSuppression, DossierSync, ErreurSync, FichierElement, ManifesteDossier,
    RegistreAppareil,
};
use crate::registre;
use crate::synchro::{self, Analyse, Conclusion, Distant, Envoi, EtatDistant, Rapport, Resultat, Retour};

/// Éléments déjà déchiffrés, par nom de fichier : relus seulement si la date ou la taille du
/// fichier change.
#[derive(Debug, Clone, Default)]
pub struct CacheDossier {
    entrees: HashMap<String, (SystemTime, u64, Item)>,
    /// Fichiers déchiffrés depuis la création du cache (pour les tests et le diagnostic).
    pub dechiffres: usize,
}

/// Le dossier partagé, côté « distant » du moteur.
pub struct DistantDossier<'a> {
    dossier: &'a DossierSync,
    appareil: String,
    nom: String,
    cache: &'a mut CacheDossier,
    elements: BTreeMap<String, Item>,
    copies: Vec<FichierElement>,
    /// Fichiers illisibles ignorés pendant l'état (abîmés, ou d'une autre phrase).
    pub illisibles: Vec<String>,
    /// Tests : échoue après ce nombre d'écritures dans le dossier.
    pub(crate) interrompre_apres: Option<usize>,
    ecritures: usize,
}

impl<'a> DistantDossier<'a> {
    /// `appareil` : identifiant de ce PC ([`registre::identifiant_appareil`]) ; `nom` : nom
    /// affiché dans son registre d'appareil.
    pub fn new(dossier: &'a DossierSync, appareil: &str, nom: &str, cache: &'a mut CacheDossier) -> Self {
        Self {
            dossier,
            appareil: appareil.to_owned(),
            nom: nom.to_owned(),
            cache,
            elements: BTreeMap::new(),
            copies: Vec::new(),
            illisibles: Vec::new(),
            interrompre_apres: None,
            ecritures: 0,
        }
    }

    fn empreintes(&self) -> BTreeMap<String, String> {
        self.elements
            .iter()
            .map(|(id, i)| (id.clone(), empreinte(i)))
            .collect()
    }

    fn ecrire_manifeste(
        &self,
        elements: BTreeMap<String, String>,
        precedent: Option<BTreeMap<String, String>>,
    ) -> Resultat<()> {
        self.dossier.ecrire_manifeste(&ManifesteDossier {
            appareil: self.appareil.clone(),
            ecrit_le: maintenant_ms(),
            nombre: elements.len(),
            empreinte_liste: synchro::empreinte_liste(&elements),
            elements,
            precedent,
            ..ManifesteDossier::default()
        })?;
        Ok(())
    }

    /// D-032 : la liste lue est-elle complète ? Elle doit être celle du manifeste, ou un état
    /// intermédiaire cohérent d'une synchro en cours ou interrompue (chaque élément dans son état
    /// d'avant ou dans celui visé). Sinon (fichier pas encore arrivé, perdu, illisible), arrêt.
    fn verifier_manifeste(&self, lues: &BTreeMap<String, String>) -> Resultat<()> {
        let incomplete = |raison: &str| Err(synchro::ErreurSynchro::ListeIncomplete(raison.to_owned()));
        if !self.illisibles.is_empty() {
            return incomplete(&format!("{} fichier(s) illisible(s)", self.illisibles.len()));
        }
        let manifeste = match self.dossier.lire_manifeste() {
            Ok(manifeste) => manifeste,
            Err(_) => return incomplete("manifeste illisible"),
        };
        let Some(manifeste) = manifeste else {
            return if lues.is_empty() {
                Ok(())
            } else {
                incomplete("manifeste absent")
            };
        };
        let conforme = manifeste.nombre == manifeste.elements.len()
            && manifeste.empreinte_liste == synchro::empreinte_liste(&manifeste.elements);
        if !conforme {
            return incomplete("manifeste incohérent");
        }
        if manifeste.elements == *lues {
            return Ok(());
        }
        let Some(precedent) = &manifeste.precedent else {
            return incomplete("éléments manquants ou différents du manifeste");
        };
        let tous: BTreeSet<&String> = precedent
            .keys()
            .chain(manifeste.elements.keys())
            .chain(lues.keys())
            .collect();
        let coherent = tous.into_iter().all(|id| {
            let lu = lues.get(id);
            lu == precedent.get(id) || lu == manifeste.elements.get(id)
        });
        if coherent {
            Ok(())
        } else {
            incomplete("éléments manquants ou différents du manifeste")
        }
    }

    fn compter_ecriture(&mut self) -> Resultat<()> {
        self.ecritures += 1;
        if self.interrompre_apres.is_some_and(|n| self.ecritures > n) {
            return Err(synchro::ErreurSynchro::Interrompue);
        }
        Ok(())
    }

    fn lire_fichier(&mut self, fichier: &FichierElement) -> Option<Item> {
        if let Some((modifie, taille, item)) = self.cache.entrees.get(&fichier.nom)
            && *modifie == fichier.modifie
            && *taille == fichier.taille
        {
            return Some(item.clone());
        }
        match self.dossier.lire_fichier_element(fichier) {
            Ok(Some(item)) => {
                self.cache.dechiffres += 1;
                self.cache.entrees.insert(
                    fichier.nom.clone(),
                    (fichier.modifie, fichier.taille, item.clone()),
                );
                Some(item)
            }
            Ok(None) => None,
            Err(_) => {
                self.illisibles.push(fichier.nom.clone());
                None
            }
        }
    }
}

impl Distant for DistantDossier<'_> {
    fn etat(&mut self) -> Resultat<EtatDistant> {
        self.elements.clear();
        self.copies.clear();
        self.illisibles.clear();
        let mut concurrentes = Vec::new();
        let fichiers = self.dossier.fichiers_elements()?;
        let presents: BTreeSet<&str> = fichiers.iter().map(|f| f.nom.as_str()).collect();
        self.cache
            .entrees
            .retain(|nom, _| presents.contains(nom.as_str()));
        for fichier in &fichiers {
            let Some(item) = self.lire_fichier(fichier) else {
                continue;
            };
            if item.id == fichier.nom {
                self.elements.insert(item.id.clone(), item);
            } else if !item.id.is_empty() && fichier.nom.starts_with(&item.id) {
                concurrentes.push(item);
                self.copies.push(fichier.clone());
            }
            // Autre nom sans rapport : ni lu ni touché.
        }
        let mut avis = BTreeSet::new();
        for appareil in self.dossier.appareils_avec_suppressions()? {
            if appareil != self.appareil {
                avis.extend(
                    self.dossier
                        .lire_suppressions(&appareil)?
                        .avis
                        .into_iter()
                        .map(|a| a.id),
                );
            }
        }
        let empreintes: BTreeMap<String, String> = self
            .elements
            .iter()
            .map(|(id, i)| (id.clone(), empreinte(i)))
            .collect();
        self.verifier_manifeste(&empreintes)?;
        let mut etat = EtatDistant {
            empreintes,
            avis,
            concurrentes,
            liste: None,
            appareil: None,
        };
        etat.declarer_liste();
        Ok(etat)
    }

    fn lire(&mut self, ids: &[String]) -> Resultat<Vec<Item>> {
        Ok(ids
            .iter()
            .filter_map(|id| self.elements.get(id).cloned())
            .collect())
    }

    fn lire_image(&mut self, id: &str) -> Resultat<Option<String>> {
        Ok(self
            .dossier
            .lire_image(id)?
            .and_then(|octets| String::from_utf8(octets).ok()))
    }

    fn appliquer(&mut self, envoi: &Envoi) -> Resultat<Retour> {
        let mut retour = Retour::default();
        let actuelle = |elements: &BTreeMap<String, Item>, id: &str| elements.get(id).map(empreinte);
        let refus_modifie = "Élément modifié dans le dossier entre-temps";

        // Ce qui restera : un dossier ne part pas tant qu'un élément restant le désigne.
        let partants: BTreeSet<&str> = envoi.supprimer.iter().map(|(id, _)| id.as_str()).collect();
        let mut parents_restants: BTreeSet<String> = self
            .elements
            .values()
            .filter(|i| !partants.contains(i.id.as_str()))
            .filter_map(|i| i.parent_id.clone())
            .collect();
        parents_restants.extend(envoi.ecrire.iter().filter_map(|(i, _)| i.parent_id.clone()));

        // 1. Décider de tout avant d'écrire quoi que ce soit.
        let mut ecritures: Vec<&Item> = Vec::new();
        for (item, attendue) in &envoi.ecrire {
            if actuelle(&self.elements, &item.id) != *attendue {
                retour.refuses.insert(item.id.clone(), refus_modifie.into());
            } else {
                ecritures.push(item);
            }
        }
        let mut retraits: Vec<&str> = Vec::new();
        for (id, attendue) in &envoi.supprimer {
            if actuelle(&self.elements, id).as_ref() != Some(attendue) {
                retour.refuses.insert(id.clone(), refus_modifie.into());
            } else if parents_restants.contains(id) {
                retour.refuses.insert(
                    id.clone(),
                    "Le dossier contient des éléments non supprimés".into(),
                );
            } else {
                retraits.push(id);
            }
        }

        // 2. Manifeste « en cours » (D-032) : la liste d'avant et celle visée. Une synchro
        // interrompue laisse chaque fichier dans l'un des deux états, ce que la suivante admet.
        let precedent = self.empreintes();
        let mut visee = precedent.clone();
        for item in &ecritures {
            visee.insert(item.id.clone(), empreinte(item));
        }
        for id in &retraits {
            visee.remove(*id);
        }
        self.ecrire_manifeste(visee, Some(precedent))?;

        // 3. Écritures.
        for item in ecritures {
            for image in synchro::images_de(item) {
                let Some(contenu) = envoi.images.get(&image) else {
                    continue;
                };
                let present = self.dossier.lire_image(&image)?;
                if present.as_deref() != Some(contenu.as_bytes()) {
                    self.dossier.ecrire_image(&image, contenu.as_bytes())?;
                    self.compter_ecriture()?;
                }
            }
            self.dossier.ecrire_element(item)?;
            // Le fichier qu'on vient d'écrire n'a pas à être relu à la prochaine synchro.
            let chemin = self
                .dossier
                .racine()
                .join("elements")
                .join(format!("{}.36e", item.id));
            if let Ok(meta) = std::fs::metadata(&chemin) {
                self.cache.entrees.insert(
                    item.id.clone(),
                    (
                        meta.modified().unwrap_or(SystemTime::UNIX_EPOCH),
                        meta.len(),
                        item.clone(),
                    ),
                );
            }
            self.elements.insert(item.id.clone(), item.clone());
            self.compter_ecriture()?;
        }
        for id in retraits {
            self.dossier.retirer_element(id)?;
            self.elements.remove(id);
            self.compter_ecriture()?;
        }
        let finale = self.empreintes();
        self.ecrire_manifeste(finale, None)?;
        Ok(retour)
    }

    fn conclure(&mut self, fin: &Conclusion<'_>) -> Resultat<()> {
        let avis = AvisDeSuppression {
            avis: fin
                .avis_locaux
                .iter()
                .filter(|a| a.origine != ORIGINE_SYNCHRO)
                .map(|a| AvisSuppression::nouveau(a.id.clone(), a.supprime_le))
                .collect(),
            ..AvisDeSuppression::default()
        };
        self.dossier.ecrire_suppressions(&self.appareil, &avis)?;
        let finale = self.empreintes();
        self.ecrire_manifeste(finale, None)?;
        for copie in std::mem::take(&mut self.copies) {
            self.dossier.ranger_copie(&copie)?;
        }
        self.dossier.ecrire_registre(
            &self.appareil,
            &RegistreAppareil {
                nom: self.nom.clone(),
                derniere_synchro: fin.maintenant,
                empreintes: fin.accordees.clone(),
                ..RegistreAppareil::default()
            },
        )?;
        Ok(())
    }
}

/// Ouvre le dossier partagé, ou `None` s'il n'est pas là (clé USB débranchée, lecteur réseau
/// absent) : état « Non branchée », pas une erreur.
pub fn ouvrir_si_branche(racine: &Path, phrase: &str) -> Result<Option<DossierSync>, ErreurSync> {
    if !racine.is_dir() {
        return Ok(None);
    }
    DossierSync::ouvrir(racine, phrase).map(Some)
}

/// État d'une synchronisation avec un dossier.
#[derive(Debug)]
pub enum EtatDossier {
    /// Le dossier n'est pas accessible : rien n'a été fait.
    NonBranche,
    Synchronise(Box<(Analyse, Rapport)>),
}

/// Synchronise le PC avec le dossier partagé `dossier` (`None` : non branché) déclaré comme
/// source `source`.
pub fn synchroniser_dossier(
    magasin: &Magasin,
    trousseau: &Trousseau,
    source: &str,
    dossier: Option<&DossierSync>,
    cache: &mut CacheDossier,
    copier_sans_demander: bool,
    maintenant: i64,
) -> Resultat<EtatDossier> {
    let Some(dossier) = dossier else {
        return Ok(EtatDossier::NonBranche);
    };
    let appareil = registre::identifiant_appareil(magasin)?;
    let mut distant = DistantDossier::new(dossier, &appareil, "36Note Windows", cache);
    let resultat = synchro::synchroniser(
        magasin,
        trousseau,
        source,
        &mut distant,
        copier_sans_demander,
        maintenant,
    )?;
    Ok(EtatDossier::Synchronise(Box::new(resultat)))
}
