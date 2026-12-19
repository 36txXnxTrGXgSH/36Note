//! Verrou exclusif entre processus sur `36note.lock` (FR-008, durci par FR-096).
//!
//! L'attente est **bloquante** dans un fil auxiliaire : le système sert les demandes dans
//! l'ordre, alors qu'une attente par essais répétés laisse celui qui vient de relâcher le verrou
//! le reprendre aussitôt, et affame les autres.
//!
//! Une attente expirée n'est pas perdue : elle est mise **en suspens** dans le magasin, et la
//! demande suivante la reprend (elle garde sa place dans la file du système) au lieu de lancer un
//! nouveau fil. Si le verrou arrive pendant que personne ne l'attend, le fil auxiliaire le relâche
//! aussitôt. Un verrou tenu indéfiniment par un autre programme coûte donc au plus un fil par
//! appelant simultané, jamais un fil par essai.
//!
//! Une transaction imbriquée (même fil, même magasin) échoue tout de suite en
//! [`ErreurMagasin::Occupe`] au lieu d'attendre un verrou qu'elle tient elle-même.

use std::fs::{File, OpenOptions};
use std::io;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::{self, ThreadId};
use std::time::Duration;

use super::ErreurMagasin;
use super::fichiers::avec_reprises;

fn verrouiller_mutex<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Verrou exclusif tenu, relâché quand la garde est détruite (ou quand le processus meurt : le
/// système libère le verrou avec le fichier).
#[derive(Debug)]
pub struct Garde {
    fichier: File,
    detenteur: Arc<Mutex<Option<ThreadId>>>,
}

impl Drop for Garde {
    fn drop(&mut self) {
        *verrouiller_mutex(&self.detenteur) = None;
        // La fermeture du fichier relâche aussi le verrou ; le dire explicitement ne coûte rien.
        let _ = self.fichier.unlock();
    }
}

/// Où en est une demande de verrou.
#[derive(Debug)]
enum Etat {
    EnCours { abandonnee: bool },
    Obtenu(File),
    Erreur(io::Error),
    Fini,
}

/// Demande de verrou servie par un fil auxiliaire.
#[derive(Debug)]
struct Attente {
    etat: Mutex<Etat>,
    signal: Condvar,
}

impl Attente {
    /// Reprend une attente en suspens ; faux si elle est terminée (à remplacer).
    fn reprendre(&self) -> bool {
        let mut etat = verrouiller_mutex(&self.etat);
        match &mut *etat {
            Etat::EnCours { abandonnee } => {
                *abandonnee = false;
                true
            }
            Etat::Obtenu(_) => true,
            Etat::Erreur(_) | Etat::Fini => false,
        }
    }

    /// Attend au plus `delai` ; `Ok(None)` si le délai est écoulé (l'attente est alors marquée
    /// abandonnée, sauf si le verrou est arrivé à l'instant).
    fn attendre(&self, delai: Duration) -> io::Result<Option<File>> {
        let etat = verrouiller_mutex(&self.etat);
        let (mut etat, _) = self
            .signal
            .wait_timeout_while(etat, delai, |e| matches!(e, Etat::EnCours { .. }))
            .unwrap_or_else(PoisonError::into_inner);
        match std::mem::replace(&mut *etat, Etat::Fini) {
            Etat::Obtenu(fichier) => Ok(Some(fichier)),
            Etat::Erreur(e) => Err(e),
            Etat::EnCours { .. } => {
                *etat = Etat::EnCours { abandonnee: true };
                Ok(None)
            }
            Etat::Fini => Err(io::Error::other("attente du verrou déjà terminée")),
        }
    }
}

/// Verrou d'un magasin : demande en suspens, fil détenteur, compte des fils d'attente.
#[derive(Debug, Default)]
pub(crate) struct Verrou {
    en_suspens: Mutex<Option<Arc<Attente>>>,
    detenteur: Arc<Mutex<Option<ThreadId>>>,
    fils_vivants: Arc<AtomicUsize>,
    /// Fils d'attente lancés depuis la création (tests : une reprise n'en lance pas).
    fils_lances: AtomicUsize,
}

impl Verrou {
    /// Prend le verrou de `chemin`, en attendant au plus `delai`.
    pub(crate) fn prendre(&self, chemin: &Path, delai: Duration) -> Result<Garde, ErreurMagasin> {
        let moi = thread::current().id();
        if *verrouiller_mutex(&self.detenteur) == Some(moi) {
            // Transaction imbriquée : attendre ne servirait à rien.
            return Err(ErreurMagasin::Occupe {
                attente: Duration::ZERO,
            });
        }

        let reprise = verrouiller_mutex(&self.en_suspens)
            .take()
            .filter(|a| a.reprendre());
        let attente = match reprise {
            Some(attente) => attente,
            None => self.lancer(chemin)?,
        };
        match attente.attendre(delai) {
            Ok(Some(fichier)) => {
                *verrouiller_mutex(&self.detenteur) = Some(moi);
                Ok(Garde {
                    fichier,
                    detenteur: Arc::clone(&self.detenteur),
                })
            }
            Ok(None) => {
                // Gardée pour la prochaine demande ; une attente déjà en suspens (appelant
                // simultané) reste abandonnée et relâchera le verrou si elle l'obtient.
                *verrouiller_mutex(&self.en_suspens) = Some(attente);
                Err(ErreurMagasin::Occupe { attente: delai })
            }
            Err(e) => Err(ErreurMagasin::io("prendre le verrou", chemin, e)),
        }
    }

    /// Ouvre le fichier du verrou et lance le fil qui l'attend.
    fn lancer(&self, chemin: &Path) -> Result<Arc<Attente>, ErreurMagasin> {
        let fichier = avec_reprises(|| {
            OpenOptions::new()
                .read(true)
                .write(true)
                .create(true)
                .truncate(false)
                .open(chemin)
        })
        .map_err(|e| ErreurMagasin::io("ouvrir le verrou", chemin, e))?;
        let attente = Arc::new(Attente {
            etat: Mutex::new(Etat::EnCours { abandonnee: false }),
            signal: Condvar::new(),
        });
        let pour_le_fil = Arc::clone(&attente);
        let vivants = Arc::clone(&self.fils_vivants);
        vivants.fetch_add(1, Ordering::SeqCst);
        self.fils_lances.fetch_add(1, Ordering::SeqCst);
        let lance = thread::Builder::new()
            .name("36note-verrou".into())
            .spawn(move || {
                let resultat = fichier.lock();
                {
                    let mut etat = verrouiller_mutex(&pour_le_fil.etat);
                    *etat = match resultat {
                        // Personne ne l'attend plus : relâché aussitôt (le fichier est fermé).
                        Ok(()) if matches!(*etat, Etat::EnCours { abandonnee: true }) => Etat::Fini,
                        Ok(()) => Etat::Obtenu(fichier),
                        Err(e) => Etat::Erreur(e),
                    };
                }
                pour_le_fil.signal.notify_all();
                vivants.fetch_sub(1, Ordering::SeqCst);
            });
        if let Err(e) = lance {
            self.fils_vivants.fetch_sub(1, Ordering::SeqCst);
            return Err(ErreurMagasin::io("attendre le verrou", chemin, e));
        }
        Ok(attente)
    }

    /// Nombre de fils d'attente encore en vie (tests).
    #[cfg(test)]
    pub(crate) fn fils_vivants(&self) -> usize {
        self.fils_vivants.load(Ordering::SeqCst)
    }

    /// Une attente est-elle en suspens (tests) ? Lue sous le même verrou que la reprise
    /// (`take` puis `reprendre`, dans la même instruction) : `false` après une reprise veut dire
    /// que l'attente reprise est déjà marquée attendue.
    #[cfg(test)]
    pub(crate) fn attente_en_suspens(&self) -> bool {
        verrouiller_mutex(&self.en_suspens).is_some()
    }

    /// Nombre de fils d'attente lancés depuis la création (tests).
    #[cfg(test)]
    pub(crate) fn fils_lances(&self) -> usize {
        self.fils_lances.load(Ordering::SeqCst)
    }
}
