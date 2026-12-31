//! Synchronisation avec un dossier partagé (FR-080) : le format de FR-079 vu comme un
//! [`Distant`] du moteur commun ([`crate::synchro`]).
//!
//! - **État** : chaque `elements/*.36e` est déchiffré, sauf si sa date et sa taille n'ont pas
//!   changé depuis la lecture précédente ([`CacheDossier`], à garder d'une synchro à l'autre) ;
//!   les avis de suppression des **autres** appareils (`suppressions/<appareil>.36e`) forment
//!   les avis distants.
//! - **Copies de conflit** d'un service cloud (`<id> (1).36e`, `<id>-NOM-PC.36e`…) : un fichier
//!   dont l'élément porte un identifiant qui commence son nom, sans l'être, est une version
//!   concurrente. C'est la version du PC : conflit avec celle du dossier. Une troisième version :
//!   nouvelle note « … (copie) ». Elle n'est **rangée** dans `conflits/` (jamais détruite, mais
//!   plus jamais lue) qu'une fois son contenu dans les notes ou le conflit tranché.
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
//! - **Plusieurs appareils en même temps** : le manifeste est relu avant chaque écriture, et ce
//!   qu'un autre y a changé entre-temps est gardé. Si un service cloud a dû en renommer un, il
//!   sert à reconnaître les changements de son auteur, puis il est rangé. Un élément en plus, ou
//!   changé d'après un manifeste renommé, est admis s'il est nouveau pour ce PC
//!   ([`EtatDistant::hors_liste`]), ou si c'est ce PC qui l'a changé
//!   ([`EtatDistant::faits_ici`]). Un élément **manquant** ne vaut jamais suppression, sauf si
//!   un manifeste renommé ne l'a plus et qu'un avis de suppression a été publié, ou qu'un avis dit
//!   supprimée cette version même.
//! - **Dossier absent** (clé USB débranchée) : [`ouvrir_si_branche`] rend `None`, l'état est
//!   « Non branchée », sans erreur.

#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;
use std::time::{Duration, SystemTime};

use note36_core::empreinte::empreinte;
use note36_core::magasin::Magasin;
use note36_core::magasin::maintenant_ms;
use note36_core::modele::Item;
use note36_core::suppressions::{CONSERVATION_MS, ORIGINE_SYNCHRO};
use note36_core::trousseau::Trousseau;

use crate::groupes::meme_verrou;
use crate::mode_fichier::{
    AvisDeSuppression, AvisSuppression, DossierSync, ErreurSync, FichierElement, ManifesteDossier,
    RegistreAppareil,
};
use crate::registre;
use crate::synchro::{self, Analyse, Conclusion, Distant, Envoi, EtatDistant, Rapport, Resultat, Retour};

/// Une note livrée avant son dossier l'attend jusque-là, puis va à la racine.
const ATTENTE_D_UN_DOSSIER: Duration = Duration::from_secs(24 * 60 * 60);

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
    /// Copies de conflit, avec l'empreinte de leur version.
    copies: Vec<(FichierElement, String)>,
    /// Manifeste lu par `etat`.
    manifeste_lu: Option<ManifesteDossier>,
    /// Manifestes renommés par un service cloud, lus par `etat`, à ranger en conclusion : tout ce
    /// qu'ils décrivent est arrivé.
    manifestes_renommes: Vec<FichierElement>,
    /// Éléments écrits ou retirés par cette synchro.
    touches: BTreeSet<String>,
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
            manifeste_lu: None,
            manifestes_renommes: Vec::new(),
            touches: BTreeSet::new(),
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

    /// Écrit le manifeste : la liste de ce PC et, si `visee` est donnée, celle vers laquelle il
    /// va (« en cours »). Ce qu'un autre appareil a changé dans le manifeste depuis sa lecture est
    /// repris tel quel, sauf pour les éléments que cette synchro écrit elle-même. Rien n'est
    /// réécrit si rien ne change : le service cloud n'a pas à livrer (ni à renommer) pour rien.
    fn ecrire_manifeste(&self, visee: Option<&BTreeMap<String, String>>) -> Resultat<()> {
        let actuelles = self.empreintes();
        let visee = visee.unwrap_or(&actuelles);
        let en_place = self.dossier.lire_manifeste()?;
        let vide = BTreeMap::new();
        // Les deux états admis par un manifeste, pour un élément : visé, et d'avant.
        let etats = |manifeste: &Option<ManifesteDossier>, id: &String| {
            let vises = manifeste.as_ref().map_or(&vide, |m| &m.elements);
            let avant = manifeste.as_ref().and_then(|m| m.precedent.as_ref());
            let vise = vises.get(id).cloned();
            (vise.clone(), avant.map_or(vise, |a| a.get(id).cloned()))
        };
        let ids: BTreeSet<&String> = en_place
            .iter()
            .flat_map(|m| m.elements.keys().chain(m.precedent.iter().flat_map(|p| p.keys())))
            .chain(actuelles.keys())
            .chain(visee.keys())
            .collect();
        let mut elements = BTreeMap::new();
        let mut precedent = BTreeMap::new();
        for id in ids {
            let sur_place = etats(&en_place, id);
            let (vise, avant) = if self.touches.contains(id) || sur_place == etats(&self.manifeste_lu, id) {
                (visee.get(id).cloned(), actuelles.get(id).cloned())
            } else {
                sur_place
            };
            if let Some(vise) = vise {
                elements.insert(id.clone(), vise);
            }
            if let Some(avant) = avant {
                precedent.insert(id.clone(), avant);
            }
        }
        let precedent = Some(precedent).filter(|p| *p != elements);
        if en_place
            .as_ref()
            .is_some_and(|m| m.elements == elements && m.precedent == precedent)
        {
            return Ok(());
        }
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
    ///
    /// Remplit [`EtatDistant::hors_liste`], les éléments qui s'en écartent parce que deux appareils
    /// ont écrit en même temps : en plus dans le dossier, ou tels que les dit un manifeste renommé
    /// par le service cloud ; et [`EtatDistant::faits_ici`] si ce manifeste renommé est de ce PC,
    /// dont `supprimes_ici` sont les avis publiés. `retirees` : les versions que les avis disent
    /// supprimées, tous PC confondus.
    fn verifier_manifeste(
        &mut self,
        etat: &mut EtatDistant,
        supprimes_ici: &BTreeSet<String>,
        retirees: &BTreeSet<(String, String)>,
    ) -> Resultat<()> {
        let (lues, avis) = (&etat.empreintes, &etat.avis);
        let incomplete = |raison: &str| Err(synchro::ErreurSynchro::ListeIncomplete(raison.to_owned()));
        let conforme = |m: &ManifesteDossier| {
            m.nombre == m.elements.len() && m.empreinte_liste == synchro::empreinte_liste(&m.elements)
        };
        if !self.illisibles.is_empty() {
            return incomplete(&format!("{} fichier(s) illisible(s)", self.illisibles.len()));
        }
        self.manifeste_lu = match self.dossier.lire_manifeste() {
            Ok(manifeste) => manifeste,
            Err(_) => return incomplete("manifeste illisible"),
        };
        // Supprimé par un autre PC : son retrait arrive, on l'attend. Pas si l'avis parle d'une autre
        // version que celle qui est là : celle-ci a été écrite depuis, ou en même temps.
        let retrait_en_route = |id: &String| {
            let connue = retirees.iter().any(|(supprime, _)| supprime == id);
            let version = lues.get(id).cloned().unwrap_or_default();
            avis.contains(id) && (!connue || retirees.contains(&(id.clone(), version)))
        };
        let renommes = self.dossier.manifestes_renommes()?;
        // Celui d'un autre appareil est livré dans le désordre : tant qu'il manque ici un fichier qu'il
        // cite, ou un retrait qu'il a fait, il reste, il est seul à l'expliquer. Son auteur le rangera.
        let arrive = |m: &ManifesteDossier| {
            let vu =
                |e: &String, id: &String| lues.get(id) == Some(e) || self.copies.iter().any(|c| c.1 == *e);
            m.elements.iter().all(|(id, e)| vu(e, id))
                && (lues.keys()).all(|id| m.elements.contains_key(id) || !retrait_en_route(id))
        };
        self.manifestes_renommes = (renommes.iter())
            .filter(|(_, m)| m.appareil == self.appareil || !conforme(m) || arrive(m))
            .map(|(fichier, _)| fichier.clone())
            .collect();
        let Some(manifeste) = &self.manifeste_lu else {
            return if lues.is_empty() {
                Ok(())
            } else {
                incomplete("manifeste absent")
            };
        };
        if !conforme(manifeste) {
            return incomplete("manifeste incohérent");
        }
        let precedent = manifeste.precedent.as_ref().unwrap_or(&manifeste.elements);
        let mut hors_liste = BTreeSet::new();
        let mut faits_ici = BTreeMap::new();
        for id in precedent
            .keys()
            .chain(manifeste.elements.keys())
            .chain(lues.keys())
        {
            let lu = lues.get(id);
            let (vise, avant) = (manifeste.elements.get(id), precedent.get(id));
            if lu == vise || lu == avant {
                continue;
            }
            // Ce manifeste a remis dans la liste un élément supprimé par un autre PC, dont le retrait
            // n'était pas encore arrivé. Une version revenue depuis a une autre empreinte.
            if lu.is_none() && vise.is_some_and(|v| retirees.contains(&(id.clone(), v.clone()))) {
                continue;
            }
            let en_plus = vise.is_none() && avant.is_none() && !retrait_en_route(id);
            if en_plus && self.dossier_en_route(id, avis, supprimes_ici) {
                return incomplete("dossier d'une nouvelle note pas encore arrivé");
            }
            // Coupé avant la fin, un manifeste renommé dit aussi l'état d'avant.
            let selon = |de_ce_pc: bool| {
                (renommes.iter())
                    .filter(|(_, m)| conforme(m) && (m.appareil == self.appareil) == de_ce_pc)
                    .flat_map(|(_, m)| [Some(&m.elements), m.precedent.as_ref()])
                    .flatten()
                    .any(|elements| elements.get(id) == lu)
            };
            let supprime_ailleurs = vise.is_none() && retrait_en_route(id);
            let fait_ici = selon(true) && !supprime_ailleurs && (lu.is_some() || supprimes_ici.contains(id));
            // Arrivé depuis que ce PC a écrit cette liste : personne d'autre ne l'en a retiré.
            let ajoute_depuis = en_plus && manifeste.appareil == self.appareil;
            if fait_ici || ajoute_depuis {
                faits_ici.insert(id.clone(), vise.cloned());
            }
            if en_plus || fait_ici || (selon(false) && (lu.is_some() || avis.contains(id))) {
                hors_liste.insert(id.clone());
            } else {
                return incomplete("éléments manquants ou différents du manifeste");
            }
        }
        etat.hors_liste = hors_liste;
        etat.faits_ici = faits_ici;
        Ok(())
    }

    /// Le dossier où `id` est rangé n'est pas dans le partage, et personne ne l'a supprimé : le service
    /// cloud livre dans le désordre, il arrive. Au bout d'un jour, on n'y croit plus.
    fn dossier_en_route(&self, id: &str, avis: &BTreeSet<String>, supprimes_ici: &BTreeSet<String>) -> bool {
        let parent = self.elements.get(id).and_then(|i| i.parent_id.as_ref());
        let absent =
            |p: &String| !self.elements.contains_key(p) && !avis.contains(p) && !supprimes_ici.contains(p);
        // L'horloge de l'autre PC peut avancer sur celle-ci.
        let age = |date: &SystemTime| date.elapsed().unwrap_or_else(|avance| avance.duration());
        parent.is_some_and(absent)
            && (self.cache.entrees.get(id)).is_some_and(|(date, ..)| age(date) < ATTENTE_D_UN_DOSSIER)
    }

    /// Range les copies de conflit dont la version répond à `condition` ; les autres restent. Un
    /// fichier tenu par un autre programme (client du service cloud, antivirus) reste aussi :
    /// `false`, et la synchro suivante le rangera.
    fn ranger_copies(&mut self, condition: impl Fn(&str) -> bool) -> bool {
        let mut rangees = true;
        for (copie, version) in std::mem::take(&mut self.copies) {
            if condition(&version) {
                if self.dossier.ranger_copie(&copie).is_ok() {
                    continue;
                }
                rangees = false;
            }
            self.copies.push((copie, version));
        }
        rangees
    }

    /// Ajoute `nouveaux` aux avis de ce PC, où restent ceux dont l'élément n'est pas revenu.
    fn publier_avis(&self, nouveaux: impl Iterator<Item = AvisSuppression>) -> Resultat<()> {
        let publies = (self.dossier.lire_suppressions(&self.appareil)).unwrap_or_default();
        let limite = maintenant_ms().saturating_sub(CONSERVATION_MS);
        let mut avis: BTreeMap<String, AvisSuppression> = (publies.avis.into_iter())
            .filter(|a| a.supprime_le >= limite && !self.elements.contains_key(&a.id))
            .map(|a| (a.id.clone(), a))
            .collect();
        for nouveau in nouveaux {
            // La version supprimée n'est connue qu'au retrait.
            let deja = avis.get(&nouveau.id).and_then(|a| a.empreinte.clone());
            let empreinte = nouveau.empreinte.or(deja);
            avis.insert(nouveau.id.clone(), AvisSuppression { empreinte, ..nouveau });
        }
        let avis = AvisDeSuppression {
            avis: avis.into_values().collect(),
            ..AvisDeSuppression::default()
        };
        Ok(self.dossier.ecrire_suppressions(&self.appareil, &avis)?)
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
        self.touches.clear();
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
                self.copies.push((fichier.clone(), empreinte(&item)));
                concurrentes.push(item);
            }
            // Autre nom sans rapport : ni lu ni touché.
        }
        let mut avis = BTreeSet::new();
        let mut supprimes_ici = BTreeSet::new();
        let mut retirees = BTreeSet::new();
        for appareil in self.dossier.appareils_avec_suppressions()? {
            let avis = if appareil == self.appareil {
                &mut supprimes_ici
            } else {
                &mut avis
            };
            // Un fichier abîmé, ou recopié sous un autre nom par le service cloud, ne bloque pas
            // la synchro : sans ses avis, au pire une question de plus, jamais une suppression.
            if let Ok(lues) = self.dossier.lire_suppressions(&appareil) {
                for a in lues.avis {
                    retirees.extend(a.empreinte.map(|version| (a.id.clone(), version)));
                    avis.insert(a.id);
                }
            }
        }
        let empreintes: BTreeMap<String, String> = self
            .elements
            .iter()
            .map(|(id, i)| (id.clone(), empreinte(i)))
            .collect();
        let images: BTreeSet<String> = self.dossier.ids_images()?.into_iter().collect();
        let citees = self.elements.values().flat_map(synchro::images_de);
        let mut etat = EtatDistant {
            empreintes,
            avis,
            concurrentes,
            images_absentes: Some(citees.filter(|image| !images.contains(image)).collect()),
            ..EtatDistant::default()
        };
        self.verifier_manifeste(&mut etat, &supprimes_ici, &retirees)?;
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

        // 1. Décider de tout avant d'écrire quoi que ce soit. L'empreinte attendue se compare au
        // fichier tel qu'il est maintenant : un service cloud a pu en livrer un autre depuis `etat`.
        let attendues = (envoi.ecrire.iter())
            .map(|(item, attendue)| (item.id.as_str(), attendue.as_ref()))
            .chain((envoi.supprimer.iter()).map(|(id, attendue)| (id.as_str(), Some(attendue))));
        for (id, attendue) in attendues {
            let raison = match self.dossier.lire_element(id) {
                Ok(present) if present.as_ref().map(empreinte).as_ref() == attendue => continue,
                Ok(_) => "Élément modifié dans le dossier entre-temps",
                Err(_) => "Fichier illisible dans le dossier",
            };
            retour.refuses.insert(id.to_owned(), raison.into());
        }
        // Mot de passe changé par un autre PC, ou mis ici et retenu : une note chiffrée avec celui de ce PC
        // n'entre pas, personne ne pourrait la lire.
        for (temoin, _) in &envoi.temoins {
            let part = envoi.ecrire.iter().any(|(i, _)| i.id == temoin.id);
            if part && !retour.refuses.contains_key(&temoin.id) {
                continue;
            }
            let present = self.dossier.lire_element(&temoin.id).ok().flatten();
            if !meme_verrou(present.and_then(|p| p.lock).as_ref(), temoin.lock.as_ref()) {
                let dedans = (envoi.ecrire.iter()).filter(|(i, _)| synchro::porteur(i) == Some(&temoin.id));
                for (item, _) in dedans {
                    let raison = "Le mot de passe de son dossier n'est pas le même dans le dossier partagé";
                    (retour.refuses.entry(item.id.clone())).or_insert_with(|| raison.into());
                }
            }
        }
        let envoyes: BTreeSet<&str> = (envoi.ecrire.iter().map(|(i, _)| i.id.as_str()))
            .chain(envoi.supprimer.iter().map(|(id, _)| id.as_str()))
            .collect();
        // Un refus peut en entraîner d'autres : un dossier ne part pas tant qu'un élément restant
        // le désigne, et un dossier dont le verrou change passe avec tout ce qu'il protège.
        loop {
            let avant = retour.refuses.len();
            for groupe in &envoi.groupes {
                if groupe.iter().any(|id| retour.refuses.contains_key(id)) {
                    for id in groupe.iter().filter(|id| envoyes.contains(id.as_str())) {
                        let raison = "Un autre élément du même dossier protégé a changé entre-temps";
                        retour.refuses.entry(id.clone()).or_insert_with(|| raison.into());
                    }
                }
            }
            let refuse = |id: &str| retour.refuses.contains_key(id);
            let partants: BTreeSet<&str> = (envoi.supprimer.iter())
                .map(|(id, _)| id.as_str())
                .filter(|id| !refuse(id))
                .collect();
            // Un élément réécrit compte à sa nouvelle place seulement : il a pu quitter le dossier.
            let reecrits: BTreeSet<&str> = (envoi.ecrire.iter())
                .map(|(i, _)| i.id.as_str())
                .filter(|id| !refuse(id))
                .collect();
            let parents_restants: BTreeSet<&str> = (self.elements.values())
                .filter(|i| !partants.contains(i.id.as_str()) && !reecrits.contains(i.id.as_str()))
                .chain(envoi.ecrire.iter().map(|(i, _)| i))
                .filter_map(|i| i.parent_id.as_deref())
                .collect();
            let pas_vides: Vec<&str> = partants.intersection(&parents_restants).copied().collect();
            for id in pas_vides {
                let raison = "Le dossier contient des éléments non supprimés";
                retour.refuses.insert(id.to_owned(), raison.into());
            }
            if retour.refuses.len() == avant {
                break;
            }
        }
        let ecritures: Vec<&Item> = (envoi.ecrire.iter())
            .map(|(item, _)| item)
            .filter(|i| !retour.refuses.contains_key(&i.id))
            .collect();
        let retraits: Vec<&str> = (envoi.supprimer.iter())
            .map(|(id, _)| id.as_str())
            .filter(|id| !retour.refuses.contains_key(*id))
            .collect();

        // 2. Manifeste « en cours » (D-032) : la liste d'avant et celle visée. Une synchro
        // interrompue laisse chaque fichier dans l'un des deux états, ce que la suivante admet.
        let mut visee = self.empreintes();
        for item in &ecritures {
            visee.insert(item.id.clone(), empreinte(item));
            self.touches.insert(item.id.clone());
        }
        for id in &retraits {
            visee.remove(*id);
            self.touches.insert((*id).to_owned());
        }
        if !retraits.is_empty() {
            // Avant les retraits, et même si la suppression vient du téléphone de ce PC : une note
            // absente sans avis passe pour un fichier perdu, et arrête tous les appareils.
            let maintenant = maintenant_ms();
            let supprimes = envoi
                .supprimer
                .iter()
                .filter(|(id, _)| retraits.contains(&id.as_str()));
            self.publier_avis(supprimes.map(|(id, version)| AvisSuppression {
                empreinte: Some(version.clone()),
                ..AvisSuppression::nouveau(id, maintenant)
            }))?;
        }
        self.ecrire_manifeste(Some(&visee))?;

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
        self.ecrire_manifeste(None)?;
        Ok(retour)
    }

    fn conclure(&mut self, fin: &Conclusion<'_>) -> Resultat<()> {
        self.publier_avis(
            (fin.avis_locaux.iter())
                .filter(|a| a.origine != ORIGINE_SYNCHRO)
                .map(|a| AvisSuppression::nouveau(a.id.clone(), a.supprime_le)),
        )?;
        self.ecrire_manifeste(None)?;
        // Déjà repris : un manifeste ou une copie qui ne se range pas cette fois n'arrête rien.
        for renomme in std::mem::take(&mut self.manifestes_renommes) {
            let _ = self.dossier.ranger_copie(&renomme);
        }
        let finale = self.empreintes();
        self.ranger_copies(|version| {
            fin.concurrentes_reprises.contains(version) || finale.values().any(|e| e == version)
        });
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

    fn concurrente_tranchee(&mut self, version: &str) -> Resultat<bool> {
        Ok(self.ranger_copies(|v| v == version))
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
