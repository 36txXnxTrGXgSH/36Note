//! Les appareils d'une suite (PC, téléphones, dossier partagé, service cloud), ce que
//! l'utilisateur a voulu, et ce qui doit rester vrai après chaque synchronisation.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use note36_core::corbeille::Corbeille;
use note36_core::donnees_pc::{Config, MetaPc};
use note36_core::doublons::{self, ChoixDouble, Reunion, nom_compare};
use note36_core::fusion::{ChoixPoint, PointBloquant};
use note36_core::images;
use note36_core::operations::{ErreurOperation, descendants_dans};
use note36_core::traces;

use super::super::*;
use super::gestes::{Cles, Geste, Mots, Ordre, Vu, decider, executer, hacher, vue};
use crate::decision::{Action as ActionPlan, TypeConflit, Versions};
use crate::mode_fichier::DossierSync;
use crate::pont::ErreurPont;
use crate::registre::{TYPE_DOSSIER, identifiant_appareil, lire_base};
use crate::synchro::{Conclusion, SuppressionsMassives, analyser, appliquer, versions_du_conflit};
use crate::synchro_dossier::{CacheDossier, DistantDossier};

const PHRASE: &str = "girafe lanterne biscuit oblique";

/// Ce que disent les messages d'un dossier protégé qui ne peut pas passer : changé des deux côtés,
/// ou supprimé d'un côté et changé de l'autre.
const RETIREZ: [&str; 2] = [
    "Retirez son mot de passe partout",
    "retirez son mot de passe pour le garder",
];

/// Refus qui disent que quelqu'un d'autre vient de changer quelque chose.
const CHANGE_AILLEURS: [&str; 3] = ["vient de changer", "entre-temps", "modifié sur le téléphone"];

/// Synchronisations de chaque lien, au plus, avant que tout le monde soit d'accord.
const TOURS_MAX: usize = 12;

/// Qui se synchronise avec qui.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Topologie {
    PcTelephone,
    PcDeuxTelephones,
    /// Deux PC sur le même dossier (clé USB, partage réseau).
    DeuxPcDossier,
    /// Deux PC, chacun sa copie du dossier, livrée par un service cloud.
    DeuxPcNuage,
    /// Un PC relié à un téléphone et à un dossier que lit un second PC.
    TelephonePcDossierPc,
    TelephonePcNuagePcTelephone,
}

impl Topologie {
    pub const TOUTES: [Topologie; 6] = [
        Topologie::PcTelephone,
        Topologie::PcDeuxTelephones,
        Topologie::DeuxPcDossier,
        Topologie::DeuxPcNuage,
        Topologie::TelephonePcDossierPc,
        Topologie::TelephonePcNuagePcTelephone,
    ];

    /// Nombre de PC, PC de chaque téléphone, copies du dossier partagé.
    fn plan(self) -> (usize, &'static [usize], usize) {
        match self {
            Topologie::PcTelephone => (1, &[0], 0),
            Topologie::PcDeuxTelephones => (1, &[0, 0], 0),
            Topologie::DeuxPcDossier => (2, &[], 1),
            Topologie::DeuxPcNuage => (2, &[], 2),
            Topologie::TelephonePcDossierPc => (2, &[0], 1),
            Topologie::TelephonePcNuagePcTelephone => (2, &[0, 1], 2),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Reglages {
    /// Téléphones 1.28 ; sinon, la règle des versions d'avant.
    pub telephones_a_jour: bool,
    /// Le PC garde en mémoire les fichiers déjà lus du dossier partagé.
    pub cache_garde: bool,
}

/// Ce qui coupe une synchronisation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Coupure {
    Aucune,
    /// La n-ième requête au téléphone se perd ; `true` : il l'a traitée, c'est la réponse qui se
    /// perd.
    Requete(usize, bool),
    /// Arrêt après n écritures dans le dossier partagé.
    Ecriture(usize),
    AvantEnvoi,
    ApresEnvoi,
    AvantConclusion,
    /// Tout est fait des deux côtés, sauf le registre.
    AvantRegistre,
}

/// À quel moment d'une synchronisation l'utilisateur touche ses notes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Moment {
    Revue,
    Image,
    Envoi,
    /// Entre l'application et les conflits tranchés.
    Choix,
}

/// Un geste, sur un appareil (les PC, puis les téléphones).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Touche {
    pub n: u32,
    pub appareil: u32,
    pub geste: Geste,
    pub a: u32,
    pub b: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Passe {
    pub lien: u32,
    /// Synchronisation de fond : dossiers protégés fermés, rien à confirmer ni à trancher.
    pub fond: bool,
    pub confirmer: bool,
    pub choix: u32,
    /// Conflits remis à plus tard : un sur ce nombre (0 : aucun).
    pub plus_tard: u32,
    /// Les dossiers protégés se referment avant les choix.
    pub fermes: bool,
    pub coupure: Coupure,
    pub pendant: Vec<(Moment, Touche)>,
    /// Entrées par requête au téléphone.
    pub paquet: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Action {
    Touche(Touche),
    Passe(Passe),
    /// Le service cloud livre quelques fichiers (envoi et réception) d'une copie du dossier.
    Nuage {
        copie: u32,
        combien: usize,
        tirage: u32,
    },
    Fermer(u32),
    /// Téléphone réinstallé, vide ou d'après une sauvegarde.
    Reinstaller {
        telephone: u32,
        sauvegarde: bool,
    },
    /// On synchronise sans rien faire d'autre, jusqu'au calme : tout doit être en ordre.
    Repos(u32),
}

/// Ce qui ne va pas : la sorte (gardée quand la suite est raccourcie) et le détail.
#[derive(Clone, Debug)]
pub(super) struct Echec {
    pub sorte: &'static str,
    pub detail: String,
}

fn echec<T>(sorte: &'static str, detail: impl Into<String>) -> Result<T, Echec> {
    Err(Echec {
        sorte,
        detail: detail.into(),
    })
}

struct Pc {
    _donnees: Dossier,
    magasin: Magasin,
    trousseau: Trousseau,
    appareil: String,
}

#[derive(Default)]
struct Reseau {
    faites: usize,
    coupure: Option<(usize, bool)>,
}

enum Autre {
    Telephone {
        rang: usize,
        client: Box<ClientPont>,
        reseau: Arc<Mutex<Reseau>>,
    },
    Dossier {
        dossier: Box<DossierSync>,
        /// Gardé d'une synchronisation à l'autre, comme par l'application, si la suite le veut.
        cache: RefCell<CacheDossier>,
    },
}

struct Lien {
    pc: usize,
    source: String,
    autre: Autre,
}

/// Service cloud : ce qu'il a, et ce que chaque copie du dossier avait à sa dernière livraison.
#[derive(Default)]
struct Nuage {
    serveur: BTreeMap<String, Vec<u8>>,
    connus: Vec<BTreeMap<String, Vec<u8>>>,
    /// Fichiers de chaque copie ; `None` : à relire, un PC vient d'y synchroniser.
    locaux: Vec<Option<BTreeMap<String, Vec<u8>>>>,
    renommes: usize,
}

/// Ce que l'utilisateur a voulu.
#[derive(Default)]
struct Voulu {
    /// Mots tapés.
    tapes: Mots,
    /// Mots remplacés, ou écartés par un choix entre deux versions.
    remplaces: Mots,
    /// Mots partis avec leur note ; une restauration les ramène.
    supprimes: Mots,
    /// Ceux que l'utilisateur a effacés pendant le choix en cours.
    effaces_pendant: Mots,
    /// Mots dont une seconde copie est normale (« garder les deux », restauration).
    doubles: Mots,
    /// Éléments réunis à leur double : modifiés entre-temps sur un troisième appareil, ils peuvent
    /// revenir, si l'utilisateur le choisit.
    absorbes: BTreeSet<String>,
    /// Mots remplacés dans un élément, mais encore présents dans un autre (copie du service cloud).
    remplaces_ici: BTreeMap<String, BTreeSet<String>>,
    /// Éléments dont le service cloud a renommé une version.
    renommes: BTreeSet<String>,
    /// Depuis le dernier repos : qui a touché à chaque élément, et ce qu'il en a fait.
    touches: BTreeMap<String, (BTreeSet<usize>, Option<Vu>)>,
    /// Éléments d'un conflit tranché depuis le dernier repos.
    tranches: BTreeSet<String>,
    /// Photos dont un fichier a disparu : si plus personne ne l'a, elle ne reviendra pas.
    images_perdues: BTreeSet<String>,
}

pub(super) struct Monde {
    pcs: Vec<Pc>,
    telephones: Vec<Arc<Mutex<Telephone>>>,
    liens: Vec<Lien>,
    copies: Vec<PathBuf>,
    _racines: Vec<Dossier>,
    nuage: RefCell<Nuage>,
    cles: RefCell<Cles>,
    voulu: RefCell<Voulu>,
    /// Notes de chaque téléphone au dernier repos.
    sauvegardes: RefCell<Vec<BTreeMap<String, Item>>>,
    horloge: Cell<i64>,
    reinstalles: Cell<usize>,
    pub journal: RefCell<Vec<String>>,
    bavard: Cell<bool>,
    cache_garde: bool,
    /// Dossiers dont le mot de passe a dû être retiré partout, comme le demande le message.
    pub mots_de_passe_retires: Cell<usize>,
    /// Dossiers qu'il a fallu vider : retirer leur mot de passe partout n'a pas suffi.
    pub vides: Cell<usize>,
    /// Depuis le dernier repos, combien de fois le mot de passe d'un dossier a été retiré.
    retraits: RefCell<BTreeMap<String, usize>>,
    /// Refus de la dernière synchronisation.
    refus: RefCell<BTreeMap<String, String>>,
    /// Refus de ses derniers choix entre deux versions, et dossiers que le message dit de garder
    /// d'abord tels que l'autre appareil les a rangés, par lien.
    choix_refuses: RefCell<BTreeMap<String, String>>,
    ranger_comme_la_bas: RefCell<BTreeSet<(usize, String)>>,
    /// Conflits que l'utilisateur fusionne sans tout garder.
    partielles: RefCell<BTreeSet<String>>,
    /// Ce qui est apparu au milieu d'une synchronisation.
    defaut: RefCell<Option<Echec>>,
    /// Éléments du même nom réunis.
    pub reunis: Cell<usize>,
    /// Textes qu'une fusion n'a pas repris, retrouvés dans la corbeille.
    pub mis_de_cote: RefCell<Mots>,
    pub tours: Cell<usize>,
    pub passes: Cell<usize>,
}

fn dossier_neuf(nom: &str) -> Dossier {
    let chemin = std::env::temp_dir().join(format!("note36-{nom}-{}", note36_core::modele::nouvel_id()));
    fs::create_dir_all(&chemin).unwrap();
    Dossier(chemin)
}

impl Monde {
    pub fn nouveau(topologie: Topologie, reglages: Reglages, bavard: bool) -> Self {
        let (nb_pc, tels, nb_copies) = topologie.plan();
        let pcs: Vec<Pc> = (0..nb_pc)
            .map(|_| {
                let donnees = dossier_neuf("suite-pc");
                let (magasin, _) = Magasin::ouvrir(Emplacement::dans(&donnees.0)).unwrap();
                let appareil = identifiant_appareil(&magasin).unwrap();
                Pc {
                    _donnees: donnees,
                    magasin,
                    trousseau: Trousseau::nouveau(),
                    appareil,
                }
            })
            .collect();
        let mut liens = Vec::new();
        let mut telephones = Vec::new();
        for pc in tels {
            let telephone = Arc::new(Mutex::new(Telephone {
                a_jour: reglages.telephones_a_jour,
                tait_ses_images: !reglages.telephones_a_jour,
                appareil: Some(format!("telephone-{}", telephones.len())),
                ..Telephone::default()
            }));
            let reseau = Arc::new(Mutex::new(Reseau::default()));
            let (chez_lui, liaison) = (Arc::clone(&telephone), Arc::clone(&reseau));
            let direct = move |requete: &RequeteRecue| {
                let mut liaison = liaison.lock().unwrap();
                liaison.faites += 1;
                let coupee = liaison.coupure.filter(|(n, _)| *n == liaison.faites);
                if let Some((_, false)) = coupee {
                    return Err(ErreurPont::Injoignable("coupure".into()));
                }
                let reponse = chez_lui.lock().unwrap().repondre(requete);
                match coupee {
                    Some(_) if requete.chemin == "/api/sync/appliquer" => {
                        Err(ErreurPont::ReponsePerdue("coupure".into()))
                    }
                    Some(_) => Err(ErreurPont::Injoignable("coupure".into())),
                    None => Ok(reponse),
                }
            };
            let adresse = AdressePont::analyser("127.0.0.1:1").unwrap();
            let source = Source::nouvelle(TYPE_TELEPHONE, format!("Téléphone {}", telephones.len()));
            ajouter_source(&pcs[*pc].magasin, source.clone()).unwrap();
            liens.push(Lien {
                pc: *pc,
                source: source.id,
                autre: Autre::Telephone {
                    rang: telephones.len(),
                    client: Box::new(ClientPont::avec_jeton(adresse, JETON).avec_direct(Arc::new(direct))),
                    reseau,
                },
            });
            telephones.push(telephone);
        }
        let racines: Vec<Dossier> = (0..nb_copies).map(|_| dossier_neuf("suite-partage")).collect();
        let copies: Vec<PathBuf> = racines.iter().map(|r| r.0.join("36Note")).collect();
        let mut nuage = Nuage::default();
        if let Some(premiere) = copies.first() {
            DossierSync::creer_avec(premiere.clone(), PHRASE, PHRASE, 1_000).unwrap();
            nuage.serveur = fichiers(premiere);
            for copie in &copies[1..] {
                nuage
                    .serveur
                    .iter()
                    .for_each(|(nom, octets)| ecrire(copie, nom, octets));
            }
            nuage.connus = copies.iter().map(|_| nuage.serveur.clone()).collect();
            nuage.locaux = copies.iter().map(|_| None).collect();
            for (rang, pc) in pcs.iter().enumerate() {
                let source = Source::nouvelle(TYPE_DOSSIER, "Dossier partagé");
                ajouter_source(&pc.magasin, source.clone()).unwrap();
                let racine = copies[rang.min(copies.len() - 1)].clone();
                liens.push(Lien {
                    pc: rang,
                    source: source.id,
                    autre: Autre::Dossier {
                        dossier: Box::new(DossierSync::ouvrir(racine, PHRASE).unwrap()),
                        cache: RefCell::default(),
                    },
                });
            }
        }
        Self {
            sauvegardes: RefCell::new(vec![BTreeMap::new(); telephones.len()]),
            pcs,
            telephones,
            liens,
            copies,
            _racines: racines,
            nuage: RefCell::new(nuage),
            cles: RefCell::default(),
            voulu: RefCell::default(),
            horloge: Cell::new(1_000),
            reinstalles: Cell::new(0),
            journal: RefCell::default(),
            bavard: Cell::new(bavard),
            mots_de_passe_retires: Cell::new(0),
            vides: Cell::new(0),
            retraits: RefCell::default(),
            refus: RefCell::default(),
            choix_refuses: RefCell::default(),
            ranger_comme_la_bas: RefCell::default(),
            partielles: RefCell::default(),
            defaut: RefCell::default(),
            cache_garde: reglages.cache_garde,
            reunis: Cell::new(0),
            mis_de_cote: RefCell::default(),
            tours: Cell::new(0),
            passes: Cell::new(0),
        }
    }

    /// Ce que montre une suite rejouée seule.
    fn noter(&self, ligne: impl FnOnce() -> String) {
        if self.bavard.get() {
            self.journal.borrow_mut().push(ligne());
        }
    }

    fn heure(&self) -> i64 {
        self.horloge.set(self.horloge.get() + 1_000);
        self.horloge.get()
    }

    fn nb_appareils(&self) -> usize {
        self.pcs.len() + self.telephones.len()
    }

    fn nom_appareil(&self, appareil: usize) -> String {
        match appareil.checked_sub(self.pcs.len()) {
            None => format!("PC {appareil}"),
            Some(telephone) => format!("téléphone {telephone}"),
        }
    }

    fn base(&self, appareil: usize) -> Vec<Item> {
        match self.pcs.get(appareil) {
            Some(pc) => pc.magasin.lire().unwrap().to_vec(),
            None => {
                let telephone = self.telephones[appareil - self.pcs.len()].lock().unwrap();
                telephone.items.values().cloned().collect()
            }
        }
    }

    pub fn jouer(&self, action: &Action) -> Result<(), Echec> {
        match action {
            Action::Touche(touche) => self.toucher(touche),
            Action::Passe(passe) => {
                let lien = passe.lien as usize % self.liens.len();
                if let Err(erreur) = self.passer(lien, passe) {
                    self.noter(|| format!("  arrêtée : {erreur}"));
                    verifier_l_erreur(&erreur)?;
                }
                return self.verifier_les_bases();
            }
            Action::Nuage {
                copie,
                combien,
                tirage,
            } => {
                if self.copies.len() > 1 {
                    self.livrer(*copie as usize % self.copies.len(), *combien, *tirage);
                }
            }
            Action::Fermer(pc) => {
                self.pcs[*pc as usize % self.pcs.len()].trousseau.tout_fermer();
            }
            Action::Reinstaller {
                telephone,
                sauvegarde,
            } => {
                if !self.telephones.is_empty() {
                    self.reinstaller(*telephone as usize % self.telephones.len(), *sauvegarde);
                }
            }
            Action::Repos(tirage) => return self.reposer(*tirage),
        }
        Ok(())
    }

    // ---------------------------------------------------------------- gestes

    fn ouvrir_les_coffres(&self, pc: &Pc) {
        for item in pc.magasin.lire().unwrap().iter() {
            if let Some(cle) = item.lock.as_ref().and_then(|v| self.cles.borrow().du_verrou(v)) {
                pc.trousseau.ouvrir(item.id.clone(), cle);
            }
        }
        traces::proteger_corbeille(&pc.magasin, &pc.trousseau).unwrap();
    }

    /// Un geste de l'utilisateur, et ce qu'il change à ce qu'il attend.
    fn toucher(&self, touche: &Touche) {
        let appareil = touche.appareil as usize % self.nb_appareils();
        let avant = self.base(appareil);
        let mut images = BTreeMap::new();
        let ordre = decider(
            &avant,
            &self.cles.borrow(),
            touche.geste,
            (touche.n, touche.a, touche.b),
            &mut images,
        );
        let Some(ordre) = ordre else { return };
        let fait = match self.pcs.get(appareil) {
            Some(pc) => {
                // Deux fois sur trois, l'utilisateur ouvre d'abord ses dossiers protégés.
                if !touche.n.is_multiple_of(3) {
                    self.ouvrir_les_coffres(pc);
                }
                for (id, contenu) in &images {
                    images::reposer_chiffre(pc.magasin.emplacement().racine(), id, contenu).unwrap();
                }
                self.toucher_pc(pc, &ordre)
            }
            None => self.toucher_telephone(appareil - self.pcs.len(), &ordre, images),
        };
        self.noter(|| {
            let ou = self.nom_appareil(appareil);
            let suite = fait.as_ref().err().map(|e| format!(" — refusé : {e}"));
            format!("{ou} : {} {}", resumer(&ordre), suite.unwrap_or_default())
        });
        if fait.is_err() {
            return;
        }
        let apres = self.base(appareil);
        let cles = self.cles.borrow();
        let (avant, apres) = (vue(&avant, &cles), vue(&apres, &cles));
        let mut voulu = self.voulu.borrow_mut();
        let tous = |vues: &BTreeMap<String, Vu>| -> Mots {
            vues.values().flat_map(|v| v.mots.iter().cloned()).collect()
        };
        let (mots_avant, mots_apres) = (tous(&avant), tous(&apres));
        for mot in mots_apres.difference(&mots_avant) {
            voulu.tapes.insert(mot.clone());
            voulu.supprimes.remove(mot);
        }
        if matches!(ordre, Ordre::Doubles(_))
            && let Some(pc) = self.pcs.get(appareil)
        {
            let ecartes: Mots = mots_avant.difference(&mots_apres).cloned().collect();
            self.verifier_la_copie(pc, &cles, &ecartes, "notes en double");
            let partis = avant.keys().filter(|id| !apres.contains_key(*id));
            voulu.absorbes.extend(partis.cloned());
        }
        let supprime = matches!(ordre, Ordre::Supprimer(_));
        let restaure = matches!(ordre, Ordre::Restaurer(_));
        let ids: BTreeSet<&String> = avant.keys().chain(apres.keys()).collect();
        for id in ids {
            let (a, b) = (avant.get(id), apres.get(id));
            if a == b {
                continue;
            }
            let touches = voulu.touches.entry(id.clone()).or_default();
            touches.0.insert(appareil);
            touches.1 = b.cloned();
            if restaure {
                // Revenue sous un autre identifiant si une version était déjà là.
                (voulu.doubles).extend(b.iter().flat_map(|v| v.mots.iter().cloned()));
            }
            for mot in a.iter().flat_map(|v| &v.mots) {
                if b.is_some_and(|v| v.mots.contains(mot)) {
                    continue;
                }
                let ici = voulu.remplaces_ici.entry(mot.clone()).or_default();
                ici.insert(id.clone());
                let partout = (avant.iter())
                    .filter(|(_, v)| v.mots.contains(mot))
                    .all(|(id, _)| ici.contains(id));
                if partout || !mots_apres.contains(mot) || voulu.doubles.contains(mot) {
                    voulu.effaces_pendant.insert(mot.clone());
                    if supprime {
                        voulu.supprimes.insert(mot.clone());
                    } else {
                        voulu.remplaces.insert(mot.clone());
                    }
                }
            }
        }
    }

    /// Le PC passe par les vraies opérations, sauf celles d'un mot de passe : leur dérivation
    /// lente est remplacée par une clé tirée directement, l'état écrit est le même.
    fn toucher_pc(&self, pc: &Pc, ordre: &Ordre) -> Result<(), String> {
        let operations = Operations::new(&pc.magasin, &pc.trousseau);
        let ouvert = |porteur: &str| {
            let base = pc.magasin.lire().unwrap();
            let verrou = base.iter().find(|i| i.id == porteur).and_then(|i| i.lock.clone());
            (verrou.zip(pc.trousseau.cle_de(porteur)))
                .is_some_and(|(v, c)| note36_core::chiffrement::verifier_cle_brute(&v, c.octets()).is_some())
        };
        let directement = || {
            let date = self.heure();
            let mut cles = self.cles.borrow_mut();
            (pc.magasin).modifier(|base| {
                executer(base, ordre, date, &mut cles).map_err(|raison| ErreurOperation::Demande { raison })
            })
        };
        let issue: Result<(), ErreurOperation> = match ordre {
            Ordre::Creer { parent, .. } => {
                let base = pc.magasin.lire().unwrap();
                let porteur = (parent.as_deref()).and_then(|p| note36_core::coffres::porteur_de(&base, p));
                if porteur.is_some_and(|p| !ouvert(p)) {
                    return Err("dossier protégé fermé".into());
                }
                directement().map(|_| ())
            }
            Ordre::Contenu(id, blocs) => operations.ecrire_blocs(id, blocs.clone()),
            Ordre::Titre(id, titre) => operations.renommer(id, titre),
            Ordre::Couleur(id, couleur) => operations.colorer(id, *couleur),
            Ordre::Epingle(id, epingle) => operations.epingler(id, *epingle),
            Ordre::Deplacer(id, parent) => operations.deplacer(id, parent.as_deref()).map(|_| ()),
            Ordre::Supprimer(id) => {
                return (operations.supprimer(id, Origine::Application))
                    .map(|_| ())
                    .map_err(|e| e.to_string());
            }
            Ordre::Restaurer(tirage) => {
                let entrees = operations.lister_corbeille().unwrap();
                let entree = entrees.iter().min_by_key(|e| hacher(&e.titre, *tirage));
                let entree = entree.ok_or("corbeille vide")?;
                return (operations.restaurer(&entree.id_entree))
                    .map(|_| ())
                    .map_err(|e| e.to_string());
            }
            Ordre::Reference(note, dossier) => {
                designer(&pc.magasin, note, dossier.as_ref());
                return Ok(());
            }
            Ordre::Doubles(tirage) => {
                let meta = pc.magasin.lire_fichier::<MetaPc>().unwrap().valeur;
                let base = pc.magasin.lire().unwrap();
                let paires = doublons::deja_en_double(&base, &meta);
                let paire = paires.first().ok_or("pas de note en double")?;
                let note = |id: &str| base.iter().find(|i| i.id == id).unwrap();
                let choix = match tirage % 4 {
                    0 => ChoixDouble::GarderPremiere,
                    1 => ChoixDouble::GarderSeconde,
                    2 => ChoixDouble::GarderLesDeux,
                    _ => {
                        let (premiere, seconde) = (note(&paire.premiere), note(&paire.seconde));
                        let conflit = TypeConflit::CreeDesDeuxCotesDifferent;
                        let versions = Versions::de(conflit, None, seconde, premiere).unwrap();
                        let (titre, blocs, _) = fusion_choisie(&versions, 0);
                        ChoixDouble::Fusion { titre, blocs }
                    }
                };
                return (operations.trancher_double(paire, &choix))
                    .map(|_| ())
                    .map_err(|e| e.to_string());
            }
            Ordre::Proteger(id) | Ordre::ChangerMotDePasse(id) => directement().map(|cle| {
                pc.trousseau.fermer(id);
                pc.trousseau.ouvrir(id.clone(), cle.unwrap());
                traces::effacer_ou_signaler(&pc.magasin, &pc.trousseau);
            }),
            Ordre::PerdreImage(id) => {
                fs::remove_file(images::fichier(pc.magasin.emplacement().racine(), id).unwrap())
                    .map_err(|_| "photo déjà absente")?;
                self.voulu.borrow_mut().images_perdues.insert(id.clone());
                return Ok(());
            }
            Ordre::Deproteger(id) => {
                if !ouvert(id) {
                    return Err("dossier protégé fermé".into());
                }
                directement().map(|_| pc.trousseau.fermer(id))
            }
        };
        issue.map_err(|e| e.to_string())
    }

    fn toucher_telephone(
        &self,
        rang: usize,
        ordre: &Ordre,
        images: BTreeMap<String, String>,
    ) -> Result<(), String> {
        let mut telephone = self.telephones[rang].lock().unwrap();
        if let Ordre::PerdreImage(id) = ordre {
            // Un ancien téléphone ne dirait pas qu'elle lui manque.
            if telephone.tait_ses_images || telephone.images.remove(id).is_none() {
                return Err("photo déjà absente, ou ancien téléphone".into());
            }
            self.voulu.borrow_mut().images_perdues.insert(id.clone());
            return Ok(());
        }
        let mut base: Vec<Item> = telephone.items.values().cloned().collect();
        let date = self.heure();
        executer(&mut base, ordre, date, &mut self.cles.borrow_mut())?;
        let restent: BTreeMap<String, Item> = base.into_iter().map(|i| (i.id.clone(), i)).collect();
        let partis: Vec<String> = (telephone.items.keys())
            .filter(|id| !restent.contains_key(*id))
            .cloned()
            .collect();
        telephone.avis.extend(partis);
        telephone.items = restent;
        telephone.images.extend(images);
        let citees: BTreeSet<String> = telephone.items.values().flat_map(synchro::images_de).collect();
        // Supprimée pendant qu'un PC allait la demander, une photo que lui seul avait est perdue.
        let ailleurs = |id: &String| {
            let mut racines = self.pcs.iter().map(|pc| pc.magasin.emplacement().racine());
            racines.any(|r| images::fichier(r, id).is_ok_and(|f| f.exists()))
        };
        let perdues = telephone
            .images
            .keys()
            .filter(|id| !citees.contains(*id) && !ailleurs(id));
        self.voulu.borrow_mut().images_perdues.extend(perdues.cloned());
        telephone.images.retain(|id, _| citees.contains(id));
        Ok(())
    }

    /// Un autre téléphone, ou le même remis à neuf : son identifiant change, ses avis sont perdus.
    fn reinstaller(&self, rang: usize, sauvegarde: bool) {
        self.reinstalles.set(self.reinstalles.get() + 1);
        let perdues = self.base(self.pcs.len() + rang);
        {
            let mut telephone = self.telephones[rang].lock().unwrap();
            telephone.items = if sauvegarde {
                self.sauvegardes.borrow()[rang].clone()
            } else {
                BTreeMap::new()
            };
            telephone.avis.clear();
            telephone.appareil = Some(format!("telephone-neuf-{}", self.reinstalles.get()));
            let citees: BTreeSet<String> = telephone.items.values().flat_map(synchro::images_de).collect();
            // La sauvegarde contient ses images ; celles d'un PC servent de copie.
            for id in citees {
                if !telephone.images.contains_key(&id)
                    && let Some(contenu) = self
                        .pcs
                        .iter()
                        .find_map(|pc| images::lire_chiffre(pc.magasin.emplacement().racine(), &id).unwrap())
                {
                    telephone.images.insert(id, contenu);
                }
            }
        }
        self.noter(|| format!("téléphone {rang} réinstallé (sauvegarde : {sauvegarde})"));
        let cles = self.cles.borrow();
        let ailleurs: Mots = (0..self.nb_appareils())
            .flat_map(|a| self.base(a))
            .flat_map(|i| cles.mots(&i))
            .collect();
        let mut voulu = self.voulu.borrow_mut();
        for item in &perdues {
            for mot in cles.mots(item) {
                if !ailleurs.contains(&mot) {
                    voulu.supprimes.insert(mot);
                }
            }
        }
        // Ce qui n'avait pas encore quitté ce téléphone n'est plus attendu tel quel.
        let ids: Vec<String> = voulu.touches.keys().cloned().collect();
        voulu.tranches.extend(ids);
        voulu.tranches.extend(perdues.iter().map(|i| i.id.clone()));
        let revenus = self.base(self.pcs.len() + rang);
        voulu.tranches.extend(revenus.into_iter().map(|i| i.id));
    }

    // ---------------------------------------------------------------- service cloud

    /// Envoie et reçoit au plus `combien` fichiers de la copie `copie`, dans un ordre quelconque.
    /// Un fichier changé des deux côtés garde la version du serveur ; l'autre est renommée.
    fn livrer(&self, copie: usize, combien: usize, tirage: u32) -> usize {
        let racine = &self.copies[copie];
        let mut nuage = self.nuage.borrow_mut();
        let nuage = &mut *nuage;
        let mut locaux = nuage.locaux[copie].take().unwrap_or_else(|| fichiers(racine));
        let connus = &mut nuage.connus[copie];
        let mut noms: Vec<String> = (locaux.keys())
            .chain(connus.keys())
            .chain(nuage.serveur.keys())
            .cloned()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        noms.sort_by_key(|nom| hacher(nom, tirage));
        let mut livres = 0;
        for nom in noms {
            if livres == combien {
                break;
            }
            let (ici, la_bas) = (locaux.get(&nom).cloned(), nuage.serveur.get(&nom).cloned());
            let ici = ici.as_ref();
            let connu = connus.get(&nom).cloned();
            if ici == connu.as_ref() && la_bas == connu {
                continue;
            }
            livres += 1;
            let change_ici = ici != connu.as_ref();
            match (ici, &la_bas) {
                // Changé ici seulement, ou retiré là-bas : il part.
                (Some(octets), _) if la_bas == connu || la_bas.is_none() && change_ici => {
                    nuage.serveur.insert(nom.clone(), octets.clone());
                    connus.insert(nom, octets.clone());
                }
                (None, _) if la_bas == connu => {
                    nuage.serveur.remove(&nom);
                    connus.remove(&nom);
                }
                (Some(a), Some(b)) if a == b => {
                    connus.insert(nom, a.clone());
                }
                (Some(a), Some(b)) if change_ici => {
                    nuage.renommes += 1;
                    let double = nom_de_double(&nom, copie, nuage.renommes);
                    self.noter(|| format!("nuage : {nom} change des deux côtés, renommé {double}"));
                    if let Some(id) = nom.strip_prefix("elements/") {
                        let id = id.trim_end_matches(".36e").to_owned();
                        // Une des versions deviendra une « (copie) », ou la question sera posée.
                        let mut voulu = self.voulu.borrow_mut();
                        voulu.tranches.insert(id.clone());
                        voulu.renommes.insert(id);
                    }
                    ecrire(racine, &double, a);
                    ecrire(racine, &nom, b);
                    locaux.insert(double.clone(), a.clone());
                    locaux.insert(nom.clone(), b.clone());
                    nuage.serveur.insert(double.clone(), a.clone());
                    connus.insert(double, a.clone());
                    connus.insert(nom, b.clone());
                }
                (_, Some(octets)) => {
                    ecrire(racine, &nom, octets);
                    locaux.insert(nom.clone(), octets.clone());
                    connus.insert(nom, octets.clone());
                }
                (_, None) => {
                    if ici.is_some() {
                        fs::remove_file(racine.join(&nom)).unwrap();
                        locaux.remove(&nom);
                    }
                    connus.remove(&nom);
                }
            }
        }
        nuage.locaux[copie] = Some(locaux);
        livres
    }

    fn livrer_tout(&self) {
        if self.copies.len() > 1 {
            while (0..self.copies.len())
                .map(|c| self.livrer(c, usize::MAX, 0))
                .sum::<usize>()
                > 0
            {}
        }
    }

    // ---------------------------------------------------------------- synchronisation

    /// Une synchronisation, menée comme par l'application : analyse, revue, application, puis
    /// chaque conflit tranché. Rend `true` s'il y avait quelque chose à faire.
    fn passer(&self, lien: usize, passe: &Passe) -> Resultat<bool> {
        self.passes.set(self.passes.get() + 1);
        let lien = &self.liens[lien];
        let pc = &self.pcs[lien.pc];
        self.noter(|| {
            let autre = match &lien.autre {
                Autre::Telephone { .. } => "téléphone",
                Autre::Dossier { .. } => "dossier",
            };
            let genre = if passe.fond { "de fond" } else { "à la main" };
            format!("PC {} ↔ {autre}, {genre}, {:?}", lien.pc, passe.coupure)
        });
        match &lien.autre {
            Autre::Telephone { client, reseau, .. } => {
                {
                    let mut reseau = reseau.lock().unwrap();
                    reseau.faites = 0;
                    reseau.coupure = match passe.coupure {
                        Coupure::Requete(n, apres) => Some((n, apres)),
                        _ => None,
                    };
                }
                let mut distant = DistantTelephone::new(client);
                distant.entrees_max = passe.paquet;
                self.mener(lien, pc, passe, &mut distant)
            }
            Autre::Dossier { dossier, cache } => {
                let mut garde = CacheDossier::default();
                if self.cache_garde {
                    // Deux écritures du même instant auraient la même date : le cache s'y tromperait,
                    // ce qui n'arrive pas entre deux vrais appareils.
                    std::thread::sleep(std::time::Duration::from_millis(16));
                    garde = cache.take();
                }
                let issue = {
                    let mut distant = DistantDossier::new(dossier, &pc.appareil, "PC", &mut garde);
                    if let Coupure::Ecriture(n) = passe.coupure {
                        distant.interrompre_apres = Some(n);
                    }
                    self.mener(lien, pc, passe, &mut distant)
                };
                cache.replace(garde);
                if let Some(copie) = self.copies.iter().position(|c| c == dossier.racine()) {
                    self.nuage.borrow_mut().locaux[copie] = None;
                }
                issue
            }
        }
    }

    fn mener(&self, lien: &Lien, pc: &Pc, passe: &Passe, dedans: &mut dyn Distant) -> Resultat<bool> {
        let mut distant = Surveille {
            dedans,
            monde: self,
            pendant: passe.pendant.clone(),
            coupure: passe.coupure,
        };
        let ferme = Trousseau::nouveau();
        let trousseau = if passe.fond { &ferme } else { &pc.trousseau };
        let analyse = analyser(&pc.magasin, &lien.source, &mut distant)?;
        distant.toucher(Moment::Revue);
        self.noter(|| resumer_le_plan(&analyse));
        // Une copie du service cloud, chiffrée avec un mot de passe que plus rien n'a, attend dans le
        // partage : elle seule n'empêche pas le calme.
        let a_faire = (analyse.plan.decisions.iter())
            .any(|(id, d)| d.action != ActionPlan::Rien && !analyse.concurrentes.contains_key(id));
        let a_faire = a_faire || !analyse.retenus.is_empty();
        if passe.fond && analyse.appareil_change {
            return Ok(a_faire);
        }
        if !passe.fond {
            distant.etat()?;
        }
        let acceptes: BTreeSet<String> = (analyse.plan.automatiques(true).into_iter())
            .map(str::to_owned)
            .collect();
        let maintenant = self.heure();
        let confirmer = passe.confirmer && !passe.fond;
        let designees = references(&pc.magasin);
        let seul = !confirmer && passe.pendant.is_empty();
        let avant = seul.then(|| [pc.magasin.lire().unwrap().to_vec(), self.la_bas(lien)]);
        let rapport = appliquer(
            &pc.magasin,
            trousseau,
            &analyse,
            &acceptes,
            confirmer,
            &mut distant,
            maintenant,
        );
        self.suivre_les_reunions(pc, &analyse.reunions, &designees);
        if let Some(avant) = avant {
            let apres = [pc.magasin.lire().unwrap().to_vec(), self.la_bas(lien)];
            self.verifier_les_suppressions(&avant, &apres);
        }
        let rapport = rapport?;
        if let Some(retenues) = &rapport.suppressions_retenues {
            self.verifier_les_retenues(&analyse, &pc.magasin.lire().unwrap(), retenues);
        }
        self.noter(|| resumer_le_rapport(&rapport));
        self.verifier_les_refus(passe, "synchronisation", &rapport);
        self.refus.replace(rapport.refuses.clone());
        self.choix_refuses.borrow_mut().clear();
        if passe.fond {
            return Ok(a_faire);
        }
        distant.toucher(Moment::Choix);
        // Refermés avant que les choix ne s'affichent, ou juste avant qu'ils ne s'appliquent.
        let avant = passe.choix.is_multiple_of(2);
        if passe.fermes && avant {
            pc.trousseau.tout_fermer();
        }
        let choix = self.choisir(lien, pc, &analyse, passe);
        if passe.fermes && !avant {
            pc.trousseau.tout_fermer();
        }
        let vus = analyse.vue_locale(pc.magasin.lire()?.to_vec());
        for (id, choix) in dans_l_ordre(&analyse, &vus, choix) {
            let mut versions = self.retenir_le_choix(&analyse, pc, &id, &choix);
            self.voulu.borrow_mut().effaces_pendant.clear();
            let rapport = resoudre_conflit(
                &pc.magasin,
                trousseau,
                &analyse,
                &id,
                choix.clone(),
                &mut distant,
                maintenant,
            );
            self.noter(|| {
                let suite = match &rapport {
                    Ok(r) => resumer_le_rapport(r),
                    Err(e) => format!("erreur : {e}"),
                };
                format!("  conflit {id} : {} → {suite}", nom_du_choix(&choix))
            });
            let rapport = rapport?;
            self.verifier_les_refus(passe, &format!("{id}, {}", nom_du_choix(&choix)), &rapport);
            (self.choix_refuses.borrow_mut()).extend(rapport.refuses.clone());
            if rapport.registre_mis_a_jour {
                // Ce que l'utilisateur a effacé lui-même pendant ce choix n'est pas à retrouver.
                versions.retain(|mot| !self.voulu.borrow().effaces_pendant.contains(mot));
                self.verifier_la_copie(pc, &self.cles.borrow(), &versions, nom_du_choix(&choix));
            }
        }
        let reprises = analyse
            .concurrentes
            .keys()
            .any(|id| rapport.appliques.contains(id));
        Ok(a_faire || reprises || !rapport.refuses.is_empty())
    }

    /// Les éléments de l'autre côté d'un lien.
    fn la_bas(&self, lien: &Lien) -> Vec<Item> {
        match &lien.autre {
            Autre::Telephone { rang, .. } => self.base(self.pcs.len() + rang),
            Autre::Dossier { dossier, .. } => (dossier.ids_elements().unwrap().iter())
                // Sous le nom que lui a donné le service cloud, une copie n'est pas un élément.
                .filter_map(|id| dossier.lire_element(id).ok().flatten())
                .collect(),
        }
    }

    /// Sans confirmation, une synchronisation ne supprime jamais beaucoup d'un coup. Un élément qui
    /// arrive sous le même nom remplace celui qui part.
    fn verifier_les_suppressions(&self, avant: &[Vec<Item>; 2], apres: &[Vec<Item>; 2]) {
        for (avant, apres) in avant.iter().zip(apres) {
            let ids = |items: &[Item]| -> BTreeSet<String> { items.iter().map(|i| i.id.clone()).collect() };
            let (ids_avant, ids_apres) = (ids(avant), ids(apres));
            let nom = |i: &Item| (i.est_dossier(), nom_compare(&i.title));
            let mut arrives: Vec<_> =
                (apres.iter().filter(|i| !ids_avant.contains(&i.id)).map(nom)).collect();
            let partis: Vec<&Item> = (avant.iter())
                .filter(|i| !ids_apres.contains(&i.id))
                .filter(|i| {
                    let double = arrives.iter().position(|a| *a == nom(i));
                    double.map(|rang| arrives.remove(rang)).is_none()
                })
                .collect();
            if synchro::massif(partis.len(), avant.len()) {
                *self.defaut.borrow_mut() = Some(Echec {
                    sorte: "suppressions massives sans confirmation",
                    detail: format!("{} sur {}", partis.len(), avant.len()),
                });
            }
        }
    }

    /// Tous les choix s'appliquent sur une seule analyse, l'un après l'autre : si personne n'a rien fait
    /// pendant ce temps, aucun n'est refusé parce que « quelqu'un a changé » ce que le précédent a écrit.
    fn verifier_les_refus(&self, passe: &Passe, quoi: &str, rapport: &Rapport) {
        if !passe.pendant.is_empty() {
            return;
        }
        let faux = (rapport.refuses.iter()).find(|(_, m)| CHANGE_AILLEURS.iter().any(|c| m.contains(c)));
        if let Some((id, message)) = faux {
            *self.defaut.borrow_mut() = Some(Echec {
                sorte: "refusé comme changé ailleurs, à tort",
                detail: format!("{quoi} : {id} {message}"),
            });
        }
    }

    /// Un élément qui n'a fait que changer d'identifiant n'est pas compté comme une suppression.
    fn verifier_les_retenues(&self, analyse: &Analyse, local: &[Item], retenues: &SuppressionsMassives) {
        let ici = |id: &String| local.iter().find(|i| &i.id == id);
        let la_bas = |id: &String| analyse.distants.get(id).or_else(|| analyse.anciens.get(id));
        let place = |i: &Item| (i.est_dossier(), i.parent_id.clone(), nom_compare(&i.title));
        let sens = [
            (
                &retenues.locales,
                ActionPlan::SupprimerLocal,
                ActionPlan::CopierVersLocal,
            ),
            (
                &retenues.distantes,
                ActionPlan::SupprimerDistant,
                ActionPlan::CopierVersDistant,
            ),
        ];
        for (rang, (retenues, supprimer, copier)) in sens.into_iter().enumerate() {
            let de = |id: &String, chez_nous: bool| if chez_nous { ici(id) } else { la_bas(id) };
            let du_plan = |action: ActionPlan, chez_nous: bool| -> Vec<&Item> {
                (analyse.plan.decisions.iter())
                    .filter(|(_, d)| d.action == action && !d.a_la_racine)
                    .filter_map(|(id, _)| de(id, chez_nous))
                    .collect()
            };
            let deja = |i: &&Item| match rang {
                0 => ici(&i.id).is_none(),
                _ => !analyse.etat_distant.empreintes.contains_key(&i.id),
            };
            let partent = du_plan(supprimer, rang == 0);
            let arrivent: Vec<&Item> = du_plan(copier, rang == 1).into_iter().filter(deja).collect();
            for parti in retenues.iter().filter_map(|id| de(id, rang == 0)) {
                let combien = |items: &[&Item]| items.iter().filter(|i| place(i) == place(parti)).count();
                if doublons::nom_parlant(&parti.title) && combien(&partent) <= combien(&arrivent) {
                    *self.defaut.borrow_mut() = Some(Echec {
                        sorte: "réunion comptée comme suppression",
                        detail: format!("{} {}", parti.id, parti.title),
                    });
                }
            }
        }
    }

    fn choisir(&self, lien: &Lien, pc: &Pc, analyse: &Analyse, passe: &Passe) -> Vec<(String, Choix)> {
        let local = analyse.vue_locale(pc.magasin.lire().unwrap().to_vec());
        let mut choix = Vec::new();
        self.partielles.borrow_mut().clear();
        let rang = self.liens.iter().position(|l| std::ptr::eq(l, lien)).unwrap();
        let mut demandes = self.ranger_comme_la_bas.borrow_mut();
        for (id, decision) in &analyse.plan.decisions {
            let ActionPlan::Conflit(conflit) = decision.action else {
                continue;
            };
            let (ici, la_bas) = (local.iter().find(|i| &i.id == id), analyse.distants.get(id));
            let nom = ici.or(la_bas).map_or(id.as_str(), |i| i.title.as_str());
            let tirage = hacher(nom, passe.choix);
            if passe.plus_tard > 0 && (tirage >> 8).is_multiple_of(u64::from(passe.plus_tard)) {
                continue;
            }
            let fusion = || self.fusionner(lien, pc, conflit, id, (ici?, la_bas?), tirage >> 3);
            let retenu = match tirage % 4 {
                _ if demandes.remove(&(rang, id.clone())) => Choix::GarderDistant,
                0 => Choix::GarderDistant,
                // Deux versions d'un dossier : l'application ne propose pas de garder les deux.
                1 if ici.zip(la_bas).is_some_and(|(i, _)| i.est_dossier()) => Choix::GarderDistant,
                1 => Choix::GarderLesDeux,
                2 => fusion().unwrap_or(Choix::GarderPc),
                _ => Choix::GarderPc,
            };
            choix.push((id.clone(), retenu));
        }
        choix
    }

    /// La fusion que propose l'écran : les deux versions de chaque passage, ou, une fois sur
    /// quatre, celles que l'utilisateur prend une à une.
    fn fusionner(
        &self,
        lien: &Lien,
        pc: &Pc,
        conflit: TypeConflit,
        id: &str,
        (ici, la_bas): (&Item, &Item),
        tirage: u64,
    ) -> Option<Choix> {
        let base = lire_base(&pc.magasin, &lien.source, id).ok().flatten();
        let versions = versions_du_conflit(&pc.trousseau, conflit, base.as_ref(), ici, la_bas)?;
        let (titre, blocs, partielle) = fusion_choisie(&versions, tirage);
        if partielle {
            self.partielles.borrow_mut().insert(id.to_owned());
        }
        Some(Choix::Fusion { titre, blocs })
    }

    /// Ce que l'utilisateur écarte en tranchant : la version montrée qu'il n'a pas gardée. Une
    /// fusion où il garde tout n'écarte rien. Rend les textes des deux versions d'une note, que le
    /// PC doit encore avoir ensuite, corbeille comprise.
    fn retenir_le_choix(&self, analyse: &Analyse, pc: &Pc, id: &str, choix: &Choix) -> Mots {
        let cles = self.cles.borrow();
        let mots = |item: Option<&Item>| item.map(|i| cles.mots(i)).unwrap_or_default();
        let local = analyse.vue_locale(pc.magasin.lire().unwrap().to_vec());
        let ici = local.iter().find(|i| i.id == id);
        let suppression = ici.is_none() || !analyse.distants.contains_key(id);
        let est_note = ici.or(analyse.distants.get(id)).is_some_and(Item::est_note);
        let (ici, la_bas) = (mots(ici), mots(analyse.distants.get(id)));
        let mut voulu = self.voulu.borrow_mut();
        voulu.tranches.insert(id.to_owned());
        if voulu.absorbes.contains(id) {
            voulu.doubles.extend(ici.union(&la_bas).cloned());
        }
        // Une note gardée garde aussi les dossiers où elle est rangée.
        for cote in [
            &local,
            &analyse
                .distants
                .values()
                .chain(analyse.anciens.values())
                .cloned()
                .collect(),
        ] {
            let parent = |id: &str| {
                let item = cote.iter().find(|i: &&Item| i.id == id);
                item.and_then(|i| i.parent_id.clone())
            };
            voulu
                .tranches
                .extend(std::iter::successors(parent(id), |p| parent(p)).take(100));
        }
        let mut restent: Mots = ici.union(&la_bas).cloned().collect();
        if matches!(choix, Choix::Fusion { .. }) {
            // Un texte remplacé d'un seul côté l'est aussi dans la fusion.
            restent.retain(|m| !voulu.remplaces.contains(m) && !voulu.supprimes.contains(m));
        }
        let ecartes: Mots = match choix {
            Choix::GarderPc => la_bas.difference(&ici).cloned().collect(),
            Choix::GarderDistant => ici.difference(&la_bas).cloned().collect(),
            Choix::GarderLesDeux => {
                voulu.doubles.extend(ici.union(&la_bas).cloned());
                Mots::new()
            }
            Choix::Fusion { titre, blocs } if self.partielles.borrow().contains(id) => {
                let gardee = Item {
                    title: titre.clone(),
                    blocks: blocs.clone(),
                    ..Item::default()
                };
                let gardes = cles.mots(&gardee);
                ici.union(&la_bas)
                    .filter(|m| !gardes.contains(*m))
                    .cloned()
                    .collect()
            }
            Choix::Fusion { .. } => Mots::new(),
        };
        if suppression {
            voulu.supprimes.extend(ecartes);
        } else {
            voulu.remplaces.extend(ecartes);
        }
        if est_note { restent } else { Mots::new() }
    }

    /// Les éléments réunis à leur double changent d'identifiant : rien ne désigne plus l'ancien.
    fn suivre_les_reunions(&self, pc: &Pc, reunions: &[Reunion], avant: &BTreeSet<String>) {
        if reunions.is_empty() {
            return;
        }
        let base = pc.magasin.lire().unwrap();
        let present = |id: &str| base.iter().any(|i| i.id == id);
        let apres = references(&pc.magasin);
        let mut voulu = self.voulu.borrow_mut();
        for Reunion { ici, la_bas, .. } in reunions {
            // Réuni, puis supprimé par l'utilisateur avant la fin de la synchro.
            let supprime = !present(&la_bas.id)
                && (voulu.touches.get(&la_bas.id)).is_some_and(|(_, voulu)| voulu.is_none());
            if present(ici) || !(present(&la_bas.id) || supprime) {
                continue;
            }
            self.noter(|| format!("  {ici} devient {}", la_bas.id));
            self.reunis.set(self.reunis.get() + 1);
            voulu.tranches.insert(ici.clone());
            if !supprime {
                voulu.tranches.insert(la_bas.id.clone());
            }
            voulu.absorbes.insert(ici.clone());
            if apres.contains(ici) || !supprime && avant.contains(ici) && !apres.contains(&la_bas.id) {
                *self.defaut.borrow_mut() = Some(Echec {
                    sorte: "référence perdue",
                    detail: format!("{ici} devenu {}", la_bas.id),
                });
            }
        }
    }

    /// Ces textes sont encore sur le PC, dans une note ou dans la corbeille.
    fn verifier_la_copie(&self, pc: &Pc, cles: &Cles, mots: &Mots, choix: &str) {
        let base = pc.magasin.lire().unwrap();
        let mut presents: Mots = base.iter().flat_map(|i| cles.mots(i)).collect();
        let corbeille = corbeille(pc);
        let items = corbeille.entrees.iter().flat_map(|e| &e.items);
        presents.extend(items.flat_map(|i| cles.mots(i)));
        let manquent: Vec<&String> = mots.difference(&presents).collect();
        if !manquent.is_empty() {
            *self.defaut.borrow_mut() = Some(Echec {
                sorte: "écarté sans copie",
                detail: format!("{choix} : {manquent:?}"),
            });
        }
    }

    // ---------------------------------------------------------------- vérifications

    /// Vrai après chaque synchronisation, même coupée : aucune note illisible, en clair dans un
    /// dossier protégé, sans son dossier ou dans une boucle de dossiers.
    fn verifier_les_bases(&self) -> Result<(), Echec> {
        if let Some(defaut) = self.defaut.take() {
            return Err(defaut);
        }
        for (rang, pc) in self.pcs.iter().enumerate() {
            let cles = self.cles.borrow();
            for entree in corbeille(pc).entrees {
                for item in entree.items.iter().filter(|i| i.encrypted.is_some()) {
                    let porteur = item.lock_owner_id.as_deref();
                    let verrou = (entree.items.iter().find(|i| Some(i.id.as_str()) == porteur))
                        .and_then(|i| i.lock.as_ref())
                        .or(entree.verrou_porteur.as_ref());
                    let lisible = verrou.and_then(|v| cles.du_verrou(v)).is_some_and(|cle| {
                        let charge = item.encrypted.as_deref().unwrap_or_default();
                        note36_core::chiffrement::dechiffrer_texte(&cle, charge).is_ok()
                    });
                    if !lisible {
                        return echec("illisible dans la corbeille", format!("PC {rang} : {}", item.id));
                    }
                }
            }
        }
        for appareil in 0..self.nb_appareils() {
            let base = self.base(appareil);
            verifier_une_base(&base, &self.cles.borrow()).map_err(|e| Echec {
                sorte: e.sorte,
                detail: format!("{} : {}", self.nom_appareil(appareil), e.detail),
            })?;
        }
        Ok(())
    }

    /// Photos citées par les notes de chaque appareil, et si le fichier y est.
    fn images(&self) -> Vec<BTreeMap<String, bool>> {
        (0..self.nb_appareils())
            .map(|appareil| {
                let citees = self.base(appareil);
                let citees: BTreeSet<String> = citees.iter().flat_map(synchro::images_de).collect();
                match self.pcs.get(appareil) {
                    Some(pc) => {
                        let presentes = images::presentes(pc.magasin.emplacement().racine()).unwrap();
                        let presente = |id: &String| presentes.contains(id);
                        citees.into_iter().map(|id| (id.clone(), presente(&id))).collect()
                    }
                    None => {
                        let telephone = self.telephones[appareil - self.pcs.len()].lock().unwrap();
                        let presente = |id: &String| telephone.images.contains_key(id);
                        citees.into_iter().map(|id| (id.clone(), presente(&id))).collect()
                    }
                }
            })
            .collect()
    }

    /// Une photo qu'un appareil a est sur tous ; elle ne manque partout que si elle a été perdue.
    fn verifier_les_images(&self) -> Result<(), Echec> {
        let images = self.images();
        let voulu = self.voulu.borrow();
        for (appareil, siennes) in images.iter().enumerate() {
            let muet = (appareil.checked_sub(self.pcs.len()))
                .is_some_and(|rang| self.telephones[rang].lock().unwrap().tait_ses_images);
            for (id, _) in siennes.iter().filter(|(_, presente)| !**presente) {
                // Un téléphone d'avant ne dit pas ce qui lui manque : on ne peut pas le lui renvoyer.
                if muet && voulu.images_perdues.contains(id) {
                    continue;
                }
                let ailleurs = images.iter().any(|i| i.get(id) == Some(&true));
                if ailleurs || !voulu.images_perdues.contains(id) {
                    let ou = self.nom_appareil(appareil);
                    return echec("image absente", format!("{ou} : {id}, ailleurs : {ailleurs}"));
                }
            }
        }
        Ok(())
    }

    /// Dossiers ouverts, plus aucune ancienne version d'une note protégée ne se lit en clair, ni dans
    /// la corbeille ni dans ce que la synchronisation garde.
    fn verifier_les_traces(&self) -> Result<(), Echec> {
        for (rang, pc) in self.pcs.iter().enumerate() {
            self.ouvrir_les_coffres(pc);
            let base = pc.magasin.lire().unwrap();
            let protegees: BTreeSet<&str> = (base.iter())
                .filter(|i| i.est_note() && i.encrypted.is_some())
                .map(|i| i.id.as_str())
                .collect();
            let en_clair = |i: &Item| protegees.contains(i.id.as_str()) && !i.blocks.is_empty();
            let corbeille = corbeille(pc);
            if let Some(item) = corbeille
                .entrees
                .iter()
                .flat_map(|e| &e.items)
                .find(|i| en_clair(i))
            {
                return echec("en clair dans la corbeille", format!("PC {rang} : {}", item.id));
            }
            for lien in self.liens.iter().filter(|l| l.pc == rang) {
                for id in &protegees {
                    let gardee = lire_base(&pc.magasin, &lien.source, id).unwrap();
                    if gardee.is_some_and(|i| en_clair(&i)) {
                        return echec("en clair dans la base de synchro", format!("PC {rang} : {id}"));
                    }
                }
            }
        }
        Ok(())
    }

    /// Empreintes de chaque appareil.
    fn empreintes(&self) -> Vec<BTreeMap<String, String>> {
        (0..self.nb_appareils())
            .map(|a| {
                self.base(a)
                    .iter()
                    .map(|i| (i.id.clone(), empreinte(i)))
                    .collect()
            })
            .collect()
    }

    /// Synchronise tout sans rien toucher, conflits tranchés, jusqu'à ce qu'il n'y ait plus rien à
    /// faire ; puis tout le monde a les mêmes notes, et rien de ce qui a été voulu ne manque.
    fn reposer(&self, tirage: u32) -> Result<(), Echec> {
        self.noter(|| "— repos —".into());
        self.retraits.borrow_mut().clear();
        self.ranger_comme_la_bas.borrow_mut().clear();
        let mut derniere = String::new();
        let mut calme = false;
        let bavard = self.bavard.get();
        for tour in 0..TOURS_MAX {
            // Une suite qui tourne en rond se comprend sur ses premiers tours.
            self.bavard.set(bavard && tour < 4);
            self.livrer_tout();
            let avant = (self.empreintes(), self.images());
            let mut actif = false;
            for lien in 0..self.liens.len() {
                self.ouvrir_les_coffres(&self.pcs[self.liens[lien].pc]);
                let passe = Passe {
                    lien: lien as u32,
                    fond: false,
                    confirmer: true,
                    // Les mêmes réponses à chaque tour une fois sur deux : une question qui
                    // reviendrait toujours ne finirait pas.
                    choix: tirage.wrapping_add(if tirage.is_multiple_of(2) { tour as u32 } else { 0 }),
                    plus_tard: 0,
                    fermes: false,
                    coupure: Coupure::Aucune,
                    pendant: Vec::new(),
                    paquet: PAQUET_MAX,
                };
                match self.passer(lien, &passe) {
                    Ok(a_faire) => {
                        actif |= a_faire;
                        if !self.refus.borrow().is_empty() {
                            self.noter(|| format!("  après :{}", self.etat_du_partage(lien)));
                        }
                    }
                    Err(erreur) => {
                        actif = true;
                        derniere = erreur.to_string();
                        self.noter(|| format!("  arrêtée : {erreur}{}", self.etat_du_partage(lien)));
                        verifier_l_erreur(&erreur)?;
                    }
                }
                self.verifier_les_bases()?;
                self.suivre_les_messages();
                self.ranger_les_dossiers(lien);
                self.livrer_tout();
            }
            if !actif && (self.empreintes(), self.images()) == avant {
                self.tours.set(self.tours.get().max(tour));
                calme = true;
                break;
            }
        }
        self.bavard.set(bavard);
        let empreintes = self.empreintes();
        if !calme {
            return echec("jamais au repos", format!("après {TOURS_MAX} tours : {derniere}"));
        }
        for (appareil, siennes) in empreintes.iter().enumerate().skip(1) {
            if siennes != &empreintes[0] {
                let differents: BTreeSet<&String> = (siennes.iter())
                    .chain(&empreintes[0])
                    .filter(|(id, e)| siennes.get(*id) != Some(*e) || empreintes[0].get(*id) != Some(*e))
                    .map(|(id, _)| id)
                    .collect();
                let ou = self.nom_appareil(appareil);
                return echec("divergence", format!("PC 0 et {ou} : {differents:?}"));
            }
        }
        self.verifier_les_registres()?;
        self.verifier_les_images()?;
        self.verifier_les_traces()?;
        self.verifier_ce_qui_est_voulu()?;
        let mut voulu = self.voulu.borrow_mut();
        voulu.touches.clear();
        voulu.tranches.clear();
        for (rang, telephone) in self.telephones.iter().enumerate() {
            self.sauvegardes.borrow_mut()[rang] = telephone.lock().unwrap().items.clone();
        }
        Ok(())
    }

    /// Au repos, chaque registre connaît exactement les notes du PC.
    fn verifier_les_registres(&self) -> Result<(), Echec> {
        for lien in &self.liens {
            let magasin = &self.pcs[lien.pc].magasin;
            let registre = lire_registre(magasin, &lien.source).unwrap();
            let ids: BTreeSet<String> = magasin.lire().unwrap().iter().map(|i| i.id.clone()).collect();
            let connus: BTreeSet<String> = registre.elements.keys().cloned().collect();
            if ids != connus || !registre.en_route.is_empty() {
                let differents: Vec<&String> = ids.symmetric_difference(&connus).collect();
                let detail = format!(
                    "PC {} : {differents:?}, en route {:?}",
                    lien.pc, registre.en_route
                );
                return echec("registre en désordre", detail);
            }
        }
        Ok(())
    }

    /// Un mot de passe changé des deux côtés ne se devine pas : le message dit de le retirer.
    /// L'utilisateur le fait, partout où il le voit.
    fn suivre_les_messages(&self) {
        let mut refus = self.refus.take();
        refus.extend(self.choix_refuses.borrow().clone());
        for (id, _) in refus
            .iter()
            .filter(|(_, m)| RETIREZ.iter().any(|r| m.contains(r)))
        {
            // Une note qui attend seule : c'est de son dossier que parle le message.
            let dossier = (0..self.nb_appareils())
                .flat_map(|a| self.base(a))
                .filter(|i| &i.id == id && i.est_note())
                .find_map(|i| i.lock_owner_id.or(i.parent_id));
            let id = dossier.as_ref().unwrap_or(id);
            self.mots_de_passe_retires
                .set(self.mots_de_passe_retires.get() + 1);
            let fois = {
                let mut retraits = self.retraits.borrow_mut();
                let fois = retraits.entry(id.clone()).or_default();
                *fois += 1;
                *fois
            };
            if fois == 2 * self.liens.len() + 1 {
                self.vider(id);
                continue;
            }
            self.noter(|| format!("mot de passe de {id} retiré partout"));
            let ordre = Ordre::Deproteger(id.clone());
            for pc in &self.pcs {
                self.ouvrir_les_coffres(pc);
                let porte = (pc.magasin.lire().unwrap().iter()).any(|i| &i.id == id && i.lock.is_some());
                if porte {
                    self.toucher_pc(pc, &ordre).unwrap();
                }
            }
            for rang in 0..self.telephones.len() {
                let porte = {
                    let telephone = self.telephones[rang].lock().unwrap();
                    telephone.items.get(id).is_some_and(|i| i.lock.is_some())
                };
                if porte {
                    self.toucher_telephone(rang, &ordre, BTreeMap::new()).unwrap();
                }
            }
            self.voulu.borrow_mut().tranches.insert(id.clone());
            // Un sous-dossier renommé sur deux PC à la fois, dans ce dossier : pour ne pas le retenir,
            // un des deux noms est gardé sans question.
            let mut voulu = self.voulu.borrow_mut();
            for base in (0..self.nb_appareils()).map(|a| self.base(a)) {
                for item in descendants_dans(&base, id).iter().filter(|i| i.est_dossier()) {
                    if voulu.renommes.contains(&item.id) {
                        voulu.remplaces.extend(self.cles.borrow().mots(item));
                    }
                }
            }
        }
    }

    /// Un dossier rangé dans un dossier protégé d'un seul côté : le message dit quoi en faire d'abord.
    fn ranger_les_dossiers(&self, lien: usize) {
        let pc = &self.pcs[self.liens[lien].pc];
        for (id, message) in self.choix_refuses.take() {
            let sortir = message.contains("sortez-le de ce dossier protégé");
            if !sortir && !message.contains("gardez d'abord, pour ce dossier") {
                continue;
            }
            let base = pc.magasin.lire().unwrap().to_vec();
            let de = |id: &str| base.iter().find(|i| i.id == id);
            let nomme = std::iter::successors(de(&id), |i| de(i.parent_id.as_deref()?))
                .take(base.len())
                .find(|i| i.est_dossier() && message.contains(&format!("« {} »", i.title.trim())));
            let dossier = nomme
                .expect("le message nomme un dossier qui n'est pas au-dessus")
                .id
                .clone();
            self.noter(|| format!("{dossier} : message suivi"));
            if sortir {
                self.ouvrir_les_coffres(pc);
                (self.toucher_pc(pc, &Ordre::Deplacer(dossier, None))).unwrap();
            } else {
                (self.ranger_comme_la_bas.borrow_mut()).insert((lien, dossier));
            }
        }
    }

    /// Fichiers du dossier partagé et ce qu'en disent ses manifestes, pour comprendre un arrêt.
    fn etat_du_partage(&self, lien: usize) -> String {
        let Autre::Dossier { dossier, .. } = &self.liens[lien].autre else {
            return String::new();
        };
        let liste = |elements: &BTreeMap<String, String>| {
            let courts = elements.iter().map(|(id, e)| format!("{id}={}", &e[..4]));
            courts.collect::<Vec<_>>().join(" ")
        };
        let auteur = |appareil: &str| self.pcs.iter().position(|pc| pc.appareil == appareil);
        let decrire = |item: &Item| {
            let dans = item
                .parent_id
                .as_deref()
                .map_or(String::new(), |p| format!(" dans {p}"));
            let verrou = item
                .lock
                .as_ref()
                .map_or(String::new(), |v| format!(" verrou {}", &v.salt[..4]));
            let chiffre = item.encrypted.as_ref().and(item.lock_owner_id.as_deref());
            let chiffre = chiffre.map_or(String::new(), |p| format!(" chiffré par {p}"));
            format!("{}{dans}{verrou}{chiffre}", &empreinte(item)[..4])
        };
        let presents: Vec<String> = (dossier.ids_elements().unwrap().into_iter())
            .filter_map(|id| Some(format!("{id}={}", decrire(&dossier.lire_element(&id).ok()??))))
            .collect();
        let mut lignes = vec![format!("fichiers : {}", presents.join(", "))];
        let principal = dossier.lire_manifeste().ok().flatten();
        let renommes = dossier.manifestes_renommes().unwrap_or_default();
        for m in principal.iter().chain(renommes.iter().map(|(_, m)| m)) {
            let avant = m.precedent.as_ref().map(|p| format!(" ; avant : {}", liste(p)));
            let suite = avant.unwrap_or_default();
            lignes.push(format!(
                "manifeste de PC {:?} : {}{suite}",
                auteur(&m.appareil),
                liste(&m.elements)
            ));
        }
        format!("\n    {}", lignes.join("\n    "))
    }

    /// Le message revient toujours : l'utilisateur sort du dossier tout ce qu'il contient.
    fn vider(&self, dossier: &str) {
        self.vides.set(self.vides.get() + 1);
        self.noter(|| format!("{dossier} vidé sur chaque PC"));
        for pc in &self.pcs {
            let base = pc.magasin.lire().unwrap().to_vec();
            for item in descendants_dans(&base, dossier)
                .into_iter()
                .filter(|i| i.est_note() || i.parent_id.as_deref() == Some(dossier))
            {
                (self.toucher_pc(pc, &Ordre::Deplacer(item.id.clone(), None))).unwrap();
                self.voulu.borrow_mut().tranches.insert(item.id.clone());
            }
        }
    }

    fn verifier_ce_qui_est_voulu(&self) -> Result<(), Echec> {
        let base = self.base(0);
        let cles = self.cles.borrow();
        let finale = vue(&base, &cles);
        let voulu = self.voulu.borrow();
        let mut presents: Mots = finale.values().flat_map(|v| v.mots.iter().cloned()).collect();
        for lien in &self.liens {
            if let Autre::Dossier { dossier, .. } = &lien.autre {
                for copie in dossier.fichiers_elements().unwrap() {
                    if let Ok(Some(item)) = dossier.lire_fichier_element(&copie) {
                        presents.extend(cles.mots(&item));
                    }
                }
            }
        }
        let manquants: Vec<&String> = (voulu.tapes.difference(&presents))
            .filter(|m| !voulu.remplaces.contains(*m) && !voulu.supprimes.contains(*m))
            .filter(|m| !self.mis_de_cote.borrow().contains(*m))
            .collect();
        if !manquants.is_empty() {
            // Mis de côté par un choix entre deux versions, ou jeté sans qu'on l'ait demandé ?
            let (mut choisis, mut jetes) = (Mots::new(), Mots::new());
            for pc in &self.pcs {
                for item in corbeille(pc).entrees.iter().flat_map(|e| e.items.iter()) {
                    let tranche = voulu.tranches.contains(&item.id);
                    let mots = if tranche { &mut choisis } else { &mut jetes };
                    mots.extend(cles.mots(item));
                }
            }
            let sans = |mots: &Mots| -> Vec<&String> {
                (manquants.iter().copied())
                    .filter(|m| !choisis.contains(*m) && !mots.contains(*m))
                    .collect()
            };
            let (perdus, inattendus) = (sans(&jetes), sans(&Mots::new()));
            if !perdus.is_empty() {
                return echec("texte perdu", format!("{perdus:?}"));
            }
            if !inattendus.is_empty() {
                return echec("texte à la corbeille", format!("{inattendus:?}"));
            }
            let retrouves: Mots = manquants.into_iter().cloned().collect();
            self.mis_de_cote.borrow_mut().extend(retrouves);
        }
        // Un élément touché par un seul appareil, sans conflit : c'est sa version qui reste.
        for (id, (qui, attendu)) in &voulu.touches {
            if qui.len() != 1 || voulu.tranches.contains(id) {
                continue;
            }
            let obtenu = finale.get(id);
            match (attendu, obtenu) {
                (None, None) => {}
                (None, Some(vu)) => {
                    // Un dossier supprimé reste pour ce que d'autres y ont mis.
                    let occupe = finale.values().any(|v| v.parent.as_ref() == Some(id));
                    if !occupe {
                        return echec("suppression annulée", format!("{id} {}", vu.titre));
                    }
                }
                (Some(attendu), None) => {
                    return echec("élément disparu", format!("{id} {}", attendu.titre));
                }
                (Some(attendu), Some(obtenu)) => {
                    let sans_parent = |v: &Vu| Vu {
                        parent: None,
                        ..v.clone()
                    };
                    // Son dossier a pu disparaître, ou être déplacé ailleurs.
                    let parent_libre = attendu.parent.as_ref().is_some_and(|p| {
                        !finale.contains_key(p)
                            || voulu.tranches.contains(p)
                            || voulu.touches.get(p).is_some_and(|(q, _)| q != qui)
                    });
                    if sans_parent(attendu) != sans_parent(obtenu)
                        || (attendu.parent != obtenu.parent && !parent_libre)
                    {
                        return echec("geste annulé", format!("{id} : {attendu:?} devenu {obtenu:?}"));
                    }
                }
            }
        }
        let mut porteurs: BTreeMap<&String, Vec<&String>> = BTreeMap::new();
        for (id, vu) in &finale {
            for mot in &vu.mots {
                porteurs.entry(mot).or_default().push(id);
            }
        }
        for (mot, ids) in porteurs {
            let du_nuage = |id: &String| voulu.renommes.contains(id) || finale[id].titre.contains(" (copie)");
            if ids.len() > 1 && !voulu.doubles.contains(mot) && !ids.iter().any(|id| du_nuage(id)) {
                return echec("doublon", format!("{mot} dans {ids:?}"));
            }
        }
        Ok(())
    }
}

/// L'autre côté, avec ce qui arrive pendant la synchronisation : coupure, gestes de l'utilisateur.
struct Surveille<'a> {
    dedans: &'a mut dyn Distant,
    monde: &'a Monde,
    pendant: Vec<(Moment, Touche)>,
    coupure: Coupure,
}

impl Surveille<'_> {
    fn toucher(&mut self, moment: Moment) {
        let (maintenant, apres) = (self.pendant.drain(..)).partition(|(m, _)| *m == moment);
        self.pendant = apres;
        let maintenant: Vec<(Moment, Touche)> = maintenant;
        for (_, touche) in maintenant {
            self.monde.toucher(&touche);
        }
    }

    fn couper(&self, ici: Coupure) -> Resultat<()> {
        if self.coupure == ici {
            return Err(ErreurSynchro::Interrompue);
        }
        Ok(())
    }
}

impl Distant for Surveille<'_> {
    fn etat(&mut self) -> Resultat<EtatDistant> {
        self.dedans.etat()
    }

    fn lire(&mut self, ids: &[String]) -> Resultat<Vec<Item>> {
        self.dedans.lire(ids)
    }

    fn lire_image(&mut self, id: &str) -> Resultat<Option<String>> {
        self.toucher(Moment::Image);
        self.dedans.lire_image(id)
    }

    fn appliquer(&mut self, envoi: &Envoi) -> Resultat<Retour> {
        self.toucher(Moment::Envoi);
        self.couper(Coupure::AvantEnvoi)?;
        let retour = self.dedans.appliquer(envoi)?;
        self.couper(Coupure::ApresEnvoi)?;
        Ok(retour)
    }

    fn conclure(&mut self, fin: &Conclusion<'_>) -> Resultat<()> {
        self.couper(Coupure::AvantConclusion)?;
        self.dedans.conclure(fin)?;
        self.couper(Coupure::AvantRegistre)
    }

    fn sous_dossiers_exiges(&self) -> bool {
        self.dedans.sous_dossiers_exiges()
    }

    fn concurrente_tranchee(&mut self, empreinte: &str) -> Resultat<bool> {
        self.dedans.concurrente_tranchee(empreinte)
    }
}

/// Une synchronisation ne s'arrête que si la liaison est coupée ou si l'autre côté n'est pas complet.
/// Le reste se refuse élément par élément, avec un message.
fn verifier_l_erreur(erreur: &ErreurSynchro) -> Result<(), Echec> {
    match erreur {
        ErreurSynchro::Interrompue | ErreurSynchro::Pont(_) | ErreurSynchro::ListeIncomplete(_) => Ok(()),
        autre => echec("erreur au lieu d'un refus", autre.to_string()),
    }
}

fn verifier_une_base(base: &[Item], cles: &Cles) -> Result<(), Echec> {
    let index: BTreeMap<&str, &Item> = base.iter().map(|i| (i.id.as_str(), i)).collect();
    if index.len() != base.len() {
        return echec("identifiant en double", format!("{} éléments", base.len()));
    }
    for item in base {
        let id = &item.id;
        let mut vus = BTreeSet::from([id.as_str()]);
        let mut porteur = item.lock.is_some().then_some(id.as_str());
        let mut courant = item.parent_id.as_deref();
        while let Some(parent) = courant {
            let Some(dossier) = index.get(parent) else {
                return echec("dossier absent", format!("{id} dans {parent}"));
            };
            if !dossier.est_dossier() {
                return echec("rangé dans une note", format!("{id} dans {parent}"));
            }
            if !vus.insert(parent) {
                return echec("boucle de dossiers", format!("{vus:?}"));
            }
            if porteur.is_none() && dossier.lock.is_some() {
                porteur = Some(parent);
            }
            courant = dossier.parent_id.as_deref();
        }
        if item.lock_owner_id.as_deref() != porteur {
            let detail = format!("{id} désigne {:?} au lieu de {porteur:?}", item.lock_owner_id);
            return echec("mauvais dossier protégé", detail);
        }
        if porteur.is_some() && (!item.blocks.is_empty() || item.est_note() && item.encrypted.is_none()) {
            return echec("en clair dans un dossier protégé", id.clone());
        }
        if porteur.is_none() && item.encrypted.is_some() {
            return echec("chiffrée hors d'un dossier protégé", id.clone());
        }
        if cles.blocs(base, item).is_none() {
            return echec("illisible avec le bon mot de passe", id.clone());
        }
    }
    Ok(())
}

/// Les choix dans l'ordre de l'application : un dossier gardé avant ce qu'il contient, un dossier
/// supprimé après.
fn dans_l_ordre(analyse: &Analyse, local: &[Item], mut choix: Vec<(String, Choix)>) -> Vec<(String, Choix)> {
    let ici: BTreeMap<&str, &Item> = local.iter().map(|i| (i.id.as_str(), i)).collect();
    let parent = |id: &str| {
        let item = ici.get(id).copied().or_else(|| analyse.distants.get(id));
        item.and_then(|i| i.parent_id.as_deref())
    };
    let profondeur = |id: &str| {
        std::iter::successors(parent(id), |p| parent(p))
            .take(1_000)
            .count() as i64
    };
    choix.sort_by_key(|(id, choix)| {
        let suppression = match choix {
            Choix::GarderPc => !ici.contains_key(id.as_str()),
            Choix::GarderDistant => !analyse.distants.contains_key(id),
            _ => false,
        };
        let profondeur = profondeur(id);
        (suppression, if suppression { -profondeur } else { profondeur })
    });
    choix
}

/// Titre et blocs d'une fusion, et si l'utilisateur en a laissé (`tirage` multiple de quatre).
fn fusion_choisie(versions: &Versions, tirage: u64) -> (String, Vec<Block>, bool) {
    let points = versions.fusionner(&[]).points_bloquants;
    let partielle = tirage % 4 == 1 && !points.is_empty();
    let choix: Vec<ChoixPoint> = (points.iter().enumerate())
        .map(|(rang, point)| match (tirage >> (2 + 2 * (rang % 24))) % 3 {
            0 if partielle => ChoixPoint::Telephone,
            1 if partielle => ChoixPoint::Pc,
            _ => match point {
                PointBloquant::Titre { telephone, pc, .. } if nom_compare(telephone) == nom_compare(pc) => {
                    ChoixPoint::Pc
                }
                _ => ChoixPoint::LesDeux,
            },
        })
        .collect();
    let fusion = versions.fusionner(&choix);
    (fusion.titre, fusion.blocs, partielle)
}

fn corbeille(pc: &Pc) -> Corbeille {
    (fs::read(pc.magasin.emplacement().corbeille()).ok())
        .and_then(|octets| serde_json::from_slice(&octets).ok())
        .unwrap_or_default()
}

/// Range `note` dans tout ce qui désigne des notes hors de la base : onglets, vue complète,
/// sous-pages, et `dossier` dans les notes rapides.
fn designer(magasin: &Magasin, note: &str, dossier: Option<&String>) {
    let note = note.to_owned();
    magasin
        .modifier_fichier(|config: &mut Config| {
            config.onglets_ouverts.push(note.clone());
            config.onglet_actif = Some(note.clone());
            if let Some(dossier) = dossier {
                config.dossier_rapide_id = Some(dossier.clone());
                config.vue_complete.portefeuille = Some(dossier.clone());
                (config.vue_complete.pages).insert(dossier.clone(), note.clone());
            }
            Ok::<_, ErreurMagasin>(())
        })
        .unwrap();
    magasin
        .modifier_fichier(|meta: &mut MetaPc| {
            if let Some(dossier) = dossier {
                let pages = meta.ordre_pages.entry(dossier.clone()).or_default();
                if let Some(mere) = pages.last().filter(|p| **p != note) {
                    meta.pages_meres.insert(note.clone(), mere.clone());
                }
                pages.retain(|p| *p != note);
                pages.push(note.clone());
            }
            Ok::<_, ErreurMagasin>(())
        })
        .unwrap();
}

/// Tout ce que désignent `meta-pc.json` et `config.json`.
fn references(magasin: &Magasin) -> BTreeSet<String> {
    fn textes(valeur: &serde_json::Value, trouves: &mut BTreeSet<String>) {
        match valeur {
            serde_json::Value::String(texte) => {
                trouves.insert(texte.clone());
            }
            serde_json::Value::Array(valeurs) => valeurs.iter().for_each(|v| textes(v, trouves)),
            serde_json::Value::Object(carte) => {
                for (cle, v) in carte {
                    trouves.insert(cle.clone());
                    textes(v, trouves);
                }
            }
            _ => {}
        }
    }
    let mut trouves = BTreeSet::new();
    let meta = magasin.lire_fichier::<MetaPc>().unwrap().valeur;
    let config = magasin.lire_fichier::<Config>().unwrap().valeur;
    textes(&serde_json::to_value(meta).unwrap(), &mut trouves);
    textes(&serde_json::to_value(config).unwrap(), &mut trouves);
    trouves
}

// -------------------------------------------------------------------- fichiers du dossier partagé

fn fichiers(racine: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut trouves = BTreeMap::new();
    let mut dossiers = vec![racine.to_path_buf()];
    while let Some(dossier) = dossiers.pop() {
        for entree in fs::read_dir(&dossier).unwrap().flatten() {
            let chemin = entree.path();
            if chemin.is_dir() {
                dossiers.push(chemin);
            } else if chemin.extension().is_none_or(|e| e != "tmp") {
                let nom = chemin.strip_prefix(racine).unwrap().to_string_lossy();
                trouves.insert(nom.replace('\\', "/"), fs::read(&chemin).unwrap());
            }
        }
    }
    trouves
}

fn ecrire(racine: &Path, nom: &str, octets: &[u8]) {
    let chemin = racine.join(nom);
    fs::create_dir_all(chemin.parent().unwrap()).unwrap();
    fs::write(chemin, octets).unwrap();
}

/// Les noms que donnent les services à une version en double.
fn nom_de_double(nom: &str, copie: usize, rang: usize) -> String {
    let (debut, extension) = nom.rsplit_once('.').unwrap_or((nom, ""));
    match rang % 3 {
        0 => format!("{debut} ({rang}).{extension}"),
        1 => format!("{debut}-PC-{copie}-{rang}.{extension}"),
        _ => format!("{debut} (Copie en conflit de PC-{copie} {rang}).{extension}"),
    }
}

// -------------------------------------------------------------------- journal d'une suite rejouée

fn resumer(ordre: &Ordre) -> String {
    match ordre {
        Ordre::Creer {
            id, parent, blocs, ..
        } => {
            let genre = if blocs.is_some() { "note" } else { "dossier" };
            format!("crée {genre} {id} dans {parent:?}")
        }
        Ordre::Contenu(id, blocs) => {
            let textes: Vec<&str> = blocs.iter().map(|b| b.text.as_str()).collect();
            format!("écrit {id} {textes:?}")
        }
        autre => format!("{autre:?}"),
    }
}

fn resumer_le_plan(analyse: &Analyse) -> String {
    let actions: Vec<String> = (analyse.plan.decisions.iter())
        .filter(|(_, d)| d.action != ActionPlan::Rien)
        .map(|(id, d)| {
            let racine = if d.a_la_racine { " à la racine" } else { "" };
            format!("{id} {:?}{racine}", d.action)
        })
        .collect();
    let retenus: Vec<String> = (analyse.retenus.iter())
        .map(|(id, r)| format!("{id} {:?} {:?}", r.raison, r.membres))
        .collect();
    format!(
        "  plan : {actions:?} retenus {retenus:?} appareil changé {}",
        analyse.appareil_change
    )
}

fn resumer_le_rapport(rapport: &Rapport) -> String {
    format!(
        "  fait {:?}, refusé {:?}, en attente {:?}, changé pendant {:?}, retenues {}, registre {}",
        rapport.appliques,
        rapport.refuses,
        rapport.en_attente,
        rapport.modifies_depuis_analyse,
        rapport.suppressions_retenues.is_some(),
        rapport.registre_mis_a_jour
    )
}

fn nom_du_choix(choix: &Choix) -> &'static str {
    match choix {
        Choix::GarderPc => "garder le PC",
        Choix::GarderDistant => "garder l'autre côté",
        Choix::GarderLesDeux => "garder les deux",
        Choix::Fusion { .. } => "fusionner",
    }
}
