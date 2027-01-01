//! Surveillance des fichiers du magasin (FR-009) : l'application ouverte apprend aussitôt que
//! l'IA, la synchronisation ou l'autre fenêtre ont écrit (cahier des charges, § 4).
//!
//! - Notification du système (`notify`, ReadDirectoryChangesW) sur le **dossier**, pas sur les
//!   fichiers : ceux-ci sont remplacés par renommage à chaque écriture.
//! - Toute notification déclenche, après une fenêtre de regroupement de [`REGROUPEMENT`], une
//!   vérification des cinq fichiers : taille et date, puis SHA-256 si elles ont bougé. Un fichier
//!   dont le contenu est celui que **ce magasin** vient d'écrire ([`EcrituresConnues`]) n'est
//!   pas signalé.
//! - Si la notification ne peut pas être mise en place ou échoue : repli sur une scrutation
//!   toutes les [`PERIODE_SCRUTATION`].

use std::collections::{HashMap, VecDeque};
use std::fs;
use std::io;
use std::ops::Deref;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use sha2::{Digest, Sha256};

use super::ErreurMagasin;
use super::base::Magasin;
use super::emplacement::Emplacement;
use super::fichiers::date_fiable;

/// Fenêtre de regroupement des notifications : une rafale d'écritures donne un seul événement.
pub const REGROUPEMENT: Duration = Duration::from_millis(150);

/// Période de la scrutation de repli.
pub const PERIODE_SCRUTATION: Duration = Duration::from_secs(1);

/// Fréquence à laquelle le fil de surveillance regarde s'il doit s'arrêter.
const BATTEMENT: Duration = Duration::from_millis(200);

/// Fichier du magasin modifié par un autre processus.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Changement {
    /// `36note.json`.
    Notes,
    /// `meta-pc.json`.
    MetaPc,
    /// `config.json`.
    Config,
    /// `ia-journal.jsonl`.
    JournalIa,
    /// `corbeille.json`.
    Corbeille,
    /// Alerte, pas un fichier : `36note.json` est devenu illisible et ce magasin a relu la copie
    /// de secours (`lire` ou `modifier`). À montrer à l'utilisateur.
    DonneesDepuisSecours,
}

impl Changement {
    /// Les cinq fichiers surveillés (sans l'alerte [`Changement::DonneesDepuisSecours`]).
    pub const TOUS: [Self; 5] = [
        Self::Notes,
        Self::MetaPc,
        Self::Config,
        Self::JournalIa,
        Self::Corbeille,
    ];

    /// Chemin du fichier correspondant (`None` pour l'alerte).
    pub fn chemin(self, emplacement: &Emplacement) -> Option<PathBuf> {
        match self {
            Self::Notes => Some(emplacement.donnees()),
            Self::MetaPc => Some(emplacement.meta_pc()),
            Self::Config => Some(emplacement.config()),
            Self::JournalIa => Some(emplacement.journal_ia()),
            Self::Corbeille => Some(emplacement.corbeille()),
            Self::DonneesDepuisSecours => None,
        }
    }
}

type Sha = [u8; 32];

/// Nombre d'écritures récentes retenues par fichier.
const ECRITURES_RETENUES: usize = 16;

/// Écritures récentes d'un fichier, de la plus ancienne à la plus neuve ; le booléen : « vue sur
/// le disque ».
type Ecritures = VecDeque<(Sha, bool)>;

/// Empreintes des derniers contenus écrits par un magasin, fichier par fichier.
///
/// Plusieurs, et pas seulement la dernière : l'empreinte est notée **avant** l'écriture, donc
/// pendant qu'on écrit B le fichier contient encore A ; si la surveillance le lit à cet instant,
/// A doit toujours être reconnu comme nôtre (FR-096).
///
/// Mais une fois la suite vue sur le disque, un contenu plus ancien n'y revient plus par nous :
/// c'est un autre programme qui a défait notre changement, à signaler.
#[derive(Debug, Default, Clone)]
pub(crate) struct EcrituresConnues(Arc<Mutex<HashMap<Changement, Ecritures>>>);

impl EcrituresConnues {
    pub(crate) fn noter(&self, fichier: Changement, octets: &[u8]) {
        let sha: Sha = Sha256::digest(octets).into();
        let mut connues = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let recentes = connues.entry(fichier).or_default();
        if recentes.len() == ECRITURES_RETENUES {
            recentes.pop_front();
        }
        recentes.push_back((sha, false));
    }

    /// Le contenu lu est-il l'une de nos écritures ? Oublie celles qui ne peuvent plus revenir.
    fn est_la_notre(&self, fichier: Changement, sha: &Sha) -> bool {
        let mut connues = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(recentes) = connues.get_mut(&fichier) else {
            return false;
        };
        let Some(rang) = recentes.iter().rposition(|(s, _)| s == sha) else {
            recentes.retain(|(_, vue)| !vue);
            return false;
        };
        recentes.drain(..rang);
        if let Some((_, vue)) = recentes.front_mut() {
            *vue = true;
        }
        true
    }
}

/// Abonnement aux changements : se lit comme un `Receiver<Changement>` (`recv`,
/// `recv_timeout`, `try_iter`…). Le fil de surveillance s'arrête quand l'abonnement est détruit.
#[derive(Debug)]
pub struct Surveillance {
    reception: Receiver<Changement>,
    arret: Arc<AtomicBool>,
    par_scrutation: Arc<AtomicBool>,
}

impl Surveillance {
    /// Vrai si la surveillance est passée (ou a été mise) en scrutation de repli.
    pub fn par_scrutation(&self) -> bool {
        self.par_scrutation.load(Ordering::Relaxed)
    }
}

impl Deref for Surveillance {
    type Target = Receiver<Changement>;

    fn deref(&self) -> &Self::Target {
        &self.reception
    }
}

impl Drop for Surveillance {
    fn drop(&mut self) {
        self.arret.store(true, Ordering::Relaxed);
    }
}

impl Magasin {
    /// S'abonne aux changements faits par **d'autres** processus (ou d'autres magasins) sur
    /// `36note.json`, `meta-pc.json`, `config.json`, `ia-journal.jsonl` et `corbeille.json`. Nos
    /// propres écritures ne sont pas signalées. Latence inférieure à une seconde ; une rafale
    /// d'écritures donne un ou deux événements.
    pub fn surveiller(&self) -> Result<Surveillance, ErreurMagasin> {
        self.lancer_surveillance(false)
    }

    /// Comme [`Magasin::surveiller`], mais directement en scrutation (le repli automatique quand
    /// la notification du système échoue).
    pub fn surveiller_par_scrutation(&self) -> Result<Surveillance, ErreurMagasin> {
        self.lancer_surveillance(true)
    }

    fn lancer_surveillance(&self, scrutation: bool) -> Result<Surveillance, ErreurMagasin> {
        let emplacement = self.emplacement().clone();
        emplacement.preparer()?;
        let (envoi, reception) = mpsc::channel();
        // Les alertes du magasin (copie de secours) arrivent par le même canal.
        self.abonner(envoi.clone());
        let mut guetteur = Guetteur {
            vus: Changement::TOUS
                .iter()
                .filter_map(|&f| f.chemin(&emplacement).map(|c| (f, Vu::lire(&c))))
                .collect(),
            emplacement,
            ecritures: self.ecritures().clone(),
            envoi,
            a_revoir: false,
        };
        let notifications = if scrutation {
            None
        } else {
            guetteur.brancher_notifications()
        };
        let par_scrutation = Arc::new(AtomicBool::new(notifications.is_none()));
        let arret = Arc::new(AtomicBool::new(false));

        let (arret_fil, scrutation_fil) = (Arc::clone(&arret), Arc::clone(&par_scrutation));
        thread::Builder::new()
            .name("36note-surveillance".into())
            .spawn(move || guetteur.tourner(notifications, &arret_fil, &scrutation_fil))
            .map_err(|e| ErreurMagasin::io("lancer la surveillance", self.emplacement().racine(), e))?;
        Ok(Surveillance {
            reception,
            arret,
            par_scrutation,
        })
    }
}

/// Ce qu'on sait d'un fichier lors de la dernière vérification.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Vu {
    Absent,
    Present {
        taille: u64,
        date: Option<SystemTime>,
        sha: Sha,
    },
    /// Lecture impossible (fichier tenu un instant) : à revoir à la prochaine occasion.
    Inconnu,
}

impl Vu {
    fn lire(chemin: &std::path::Path) -> Self {
        let meta = match fs::metadata(chemin) {
            Ok(meta) => meta,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Self::Absent,
            Err(_) => return Self::Inconnu,
        };
        match fs::read(chemin) {
            Ok(octets) => Self::Present {
                taille: octets.len() as u64,
                date: date_fiable(&meta),
                sha: Sha256::digest(&octets).into(),
            },
            Err(e) if e.kind() == io::ErrorKind::NotFound => Self::Absent,
            Err(_) => Self::Inconnu,
        }
    }

    /// Taille et date inchangées : inutile de relire le contenu.
    fn meme_apparence(&self, chemin: &std::path::Path) -> bool {
        let Self::Present { taille, date, .. } = self else {
            return false;
        };
        fs::metadata(chemin).is_ok_and(|m| m.len() == *taille && m.modified().ok() == *date && date.is_some())
    }
}

/// État du fil de surveillance.
struct Guetteur {
    emplacement: Emplacement,
    ecritures: EcrituresConnues,
    vus: HashMap<Changement, Vu>,
    envoi: Sender<Changement>,
    /// Un fichier n'a pas pu être lu à la dernière vérification (tenu un instant par un autre
    /// programme : antivirus, indexation, écrivain) : à revoir au prochain battement, sans
    /// attendre une notification qui ne viendra peut-être pas (FR-103).
    a_revoir: bool,
}

/// Notifications brutes du système, et le guetteur qu'il faut garder en vie.
type Notifications = (RecommendedWatcher, Receiver<notify::Result<notify::Event>>);

impl Guetteur {
    fn brancher_notifications(&self) -> Option<Notifications> {
        let (envoi, reception) = mpsc::channel();
        let mut guetteur = notify::recommended_watcher(envoi).ok()?;
        guetteur
            .watch(self.emplacement.racine(), RecursiveMode::NonRecursive)
            .ok()?;
        Some((guetteur, reception))
    }

    fn tourner(
        &mut self,
        mut notifications: Option<Notifications>,
        arret: &AtomicBool,
        scrutation: &AtomicBool,
    ) {
        let mut prochaine_scrutation = Instant::now() + PERIODE_SCRUTATION;
        while !arret.load(Ordering::Relaxed) {
            let Some((_, brutes)) = &notifications else {
                thread::sleep(BATTEMENT);
                if Instant::now() >= prochaine_scrutation {
                    prochaine_scrutation = Instant::now() + PERIODE_SCRUTATION;
                    if !self.verifier() {
                        return;
                    }
                }
                continue;
            };
            match brutes.recv_timeout(BATTEMENT) {
                Ok(Ok(_)) => {
                    // Regroupe la rafale, puis vérifie les fichiers une seule fois.
                    let fin = Instant::now() + REGROUPEMENT;
                    let mut en_panne = false;
                    while let Some(reste) = fin.checked_duration_since(Instant::now()) {
                        match brutes.recv_timeout(reste) {
                            Ok(Ok(_)) => {}
                            Ok(Err(_)) | Err(RecvTimeoutError::Disconnected) => {
                                en_panne = true;
                                break;
                            }
                            Err(RecvTimeoutError::Timeout) => break,
                        }
                    }
                    if !self.verifier() {
                        return;
                    }
                    if en_panne {
                        notifications = None;
                        scrutation.store(true, Ordering::Relaxed);
                    }
                }
                Err(RecvTimeoutError::Timeout) => {
                    if self.a_revoir && !self.verifier() {
                        return;
                    }
                }
                Ok(Err(_)) | Err(RecvTimeoutError::Disconnected) => {
                    // La notification du système a lâché : repli sur la scrutation.
                    notifications = None;
                    scrutation.store(true, Ordering::Relaxed);
                    if !self.verifier() {
                        return;
                    }
                }
            }
        }
    }

    /// Compare chaque fichier à ce qu'on en savait ; envoie un événement pour chaque changement
    /// qui ne vient pas de nous. Rend `false` si l'abonné est parti.
    fn verifier(&mut self) -> bool {
        self.a_revoir = false;
        for fichier in Changement::TOUS {
            let Some(chemin) = fichier.chemin(&self.emplacement) else {
                continue;
            };
            let avant = self.vus.get(&fichier).cloned().unwrap_or(Vu::Inconnu);
            if avant.meme_apparence(&chemin) {
                continue;
            }
            let maintenant = Vu::lire(&chemin);
            if maintenant == Vu::Inconnu {
                self.a_revoir = true;
                continue;
            }
            let change = match (&avant, &maintenant) {
                (Vu::Present { sha: a, .. }, Vu::Present { sha: b, .. }) => a != b,
                (Vu::Absent, Vu::Absent) => false,
                _ => true,
            };
            let de_nous =
                matches!(&maintenant, Vu::Present { sha, .. } if self.ecritures.est_la_notre(fichier, sha));
            self.vus.insert(fichier, maintenant);
            if change && !de_nous && self.envoi.send(fichier).is_err() {
                return false;
            }
        }
        true
    }
}
