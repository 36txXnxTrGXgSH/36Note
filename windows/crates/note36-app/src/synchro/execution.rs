//! Exécution d'une synchronisation hors du fil de l'interface (FR-084) : le réseau (pont, 15 s
//! de délai) et le disque ne figent jamais la fenêtre. Un travail part sur un fil avec la
//! connexion, qui revient avec le résultat.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::thread;

use note36_core::donnees_pc::MetaPc;
use note36_core::doublons::{self, ChoixDouble, Paire};
use note36_core::magasin::{Magasin, maintenant_ms};
use note36_core::modele::Item;
use note36_core::operations::Operations;
use note36_core::trousseau::Trousseau;
use note36_sync::decision::Action;
use note36_sync::mode_fichier::DossierSync;
use note36_sync::pont::ClientPont;
use note36_sync::registre;
use note36_sync::synchro::{self, Analyse, Choix, Distant, ErreurSynchro};
use note36_sync::synchro_dossier::{CacheDossier, DistantDossier};
use note36_sync::synchro_telephone::DistantTelephone;

use super::modele::Resume;

/// L'autre côté, ouvert et possédé (il voyage avec le travail).
pub enum Connexion {
    Dossier {
        dossier: Box<DossierSync>,
        cache: CacheDossier,
        appareil: String,
    },
    Telephone {
        client: Box<ClientPont>,
    },
    /// Tests : un côté distant en mémoire.
    #[cfg(test)]
    Memoire(Box<dyn Distant + Send>),
}

impl Connexion {
    /// Prête l'autre côté au moteur.
    pub fn avec_distant<R>(&mut self, f: impl FnOnce(&mut dyn Distant) -> R) -> R {
        match self {
            Connexion::Dossier {
                dossier,
                cache,
                appareil,
            } => f(&mut DistantDossier::new(
                dossier,
                appareil,
                "36Note Windows",
                cache,
            )),
            Connexion::Telephone { client } => f(&mut DistantTelephone::new(client)),
            #[cfg(test)]
            Connexion::Memoire(distant) => f(distant.as_mut()),
        }
    }
}

/// Ce que le modèle a besoin de lire après l'analyse.
pub struct Analysee {
    pub analyse: Analyse,
    pub local: Vec<Item>,
    pub accords: BTreeMap<String, i64>,
    pub bases: BTreeMap<String, Item>,
    pub analyse_le: i64,
    /// Notes déjà en double sur ce PC, que la synchronisation ne peut plus distinguer.
    pub doubles: usize,
}

/// Notes déjà en double sur ce PC (copiées de part et d'autre par une ancienne synchronisation).
pub fn doubles(magasin: &Magasin) -> Result<Vec<Paire>, ErreurSynchro> {
    let meta = magasin.lire_fichier::<MetaPc>()?.valeur;
    Ok(doublons::deja_en_double(&magasin.lire()?, &meta))
}

/// Applique les choix faits sur les notes en double de ce PC. Une note changée entre-temps est
/// laissée : la question revient.
pub fn trancher_doubles(
    magasin: &Magasin,
    trousseau: &Trousseau,
    paires: &[Paire],
    choix: &[(String, Choix)],
) -> Result<(), ErreurSynchro> {
    let operations = Operations::new(magasin, trousseau);
    for (id, choix) in choix {
        let Some(paire) = paires.iter().find(|p| &p.premiere == id) else {
            continue;
        };
        let choix = match choix {
            Choix::GarderDistant => ChoixDouble::GarderPremiere,
            Choix::GarderPc => ChoixDouble::GarderSeconde,
            Choix::GarderLesDeux => ChoixDouble::GarderLesDeux,
            Choix::Fusion { titre, blocs } => ChoixDouble::Fusion {
                titre: titre.clone(),
                blocs: blocs.clone(),
            },
        };
        operations.trancher_double(paire, &choix)?;
    }
    Ok(())
}

/// Analyse et lecture des accords et bases des conflits.
pub fn analyser(
    magasin: &Magasin,
    source: &str,
    distant: &mut dyn Distant,
) -> Result<Analysee, ErreurSynchro> {
    let analyse = synchro::analyser(magasin, source, distant)?;
    let registre = registre::lire_registre(magasin, source)?;
    let mut accords = BTreeMap::new();
    let mut bases = BTreeMap::new();
    for (id, decision) in &analyse.plan.decisions {
        if matches!(decision.action, Action::Conflit(_)) {
            if let Some(accord) = registre.elements.get(id) {
                accords.insert(id.clone(), accord.accord_le);
            }
            // Une base illisible n'empêche rien : fusion à deux voies.
            if let Ok(Some(base)) = registre::lire_base(magasin, source, id) {
                bases.insert(id.clone(), base);
            }
        }
    }
    // Supprimés du PC : leur titre n'est plus que là (liste à confirmer).
    let supprimes = (analyse.plan.decisions.iter())
        .filter(|(_, d)| d.action == Action::SupprimerDistant)
        .map(|(id, _)| id.clone())
        .collect();
    bases.extend(registre::lire_bases(magasin, source, &supprimes)?);
    Ok(Analysee {
        // Avant `analyse`, qui part avec le résultat.
        local: analyse.vue_locale(magasin.lire()?.as_ref().clone()),
        doubles: doubles(magasin)?.len(),
        analyse,
        accords,
        bases,
        analyse_le: maintenant_ms(),
    })
}

/// Applique : tout ce qui n'a changé que d'un côté, puis le choix de chaque conflit.
pub fn appliquer(
    magasin: &Magasin,
    trousseau: &Trousseau,
    analyse: &Analyse,
    choix: &[(String, Choix)],
    suppressions_confirmees: bool,
    distant: &mut dyn Distant,
) -> Result<Resume, ErreurSynchro> {
    let maintenant = maintenant_ms();
    // L'autre côté est rouvert pour l'application (un dossier partagé reconstruit sa liste, que
    // son manifeste final reprend) ; un changement depuis l'analyse est refusé élément par
    // élément par l'empreinte attendue.
    distant.etat()?;
    let acceptes: BTreeSet<String> = analyse
        .plan
        .automatiques(true)
        .into_iter()
        .map(str::to_owned)
        .collect();
    let rapport = synchro::appliquer(
        magasin,
        trousseau,
        analyse,
        &acceptes,
        suppressions_confirmees,
        distant,
        maintenant,
    )?;
    let mut resume = Resume {
        suppressions_retenues: rapport
            .suppressions_retenues
            .as_ref()
            .map_or(0, |s| s.locales.len() + s.distantes.len()),
        refuses: rapport.refuses.clone().into_iter().collect(),
        reunis: if rapport.registre_mis_a_jour {
            analyse.reunis_d_office()
        } else {
            0
        },
        ..Resume::default()
    };
    // Un conflit modifié sur ce PC pendant la revue ressort de l'application ET de sa
    // résolution : compté une seule fois (FR-112).
    let mut modifies: BTreeSet<String> = rapport.modifies_depuis_analyse.clone();
    for id in &rapport.appliques {
        match analyse.plan.action(id) {
            Action::CopierVersLocal => resume.copiees_vers_pc += 1,
            Action::CopierVersDistant => resume.copiees_vers_distant += 1,
            Action::SupprimerLocal | Action::SupprimerDistant => resume.supprimees += 1,
            _ => {}
        }
    }
    for (id, choix) in dans_l_ordre(analyse, &magasin.lire()?, choix) {
        let rapport = synchro::resoudre_conflit(
            magasin,
            trousseau,
            analyse,
            id,
            choix.clone(),
            distant,
            maintenant,
        )?;
        if rapport.registre_mis_a_jour {
            resume.conflits_resolus += 1;
        }
        // Ce que la résolution a copié ou supprimé (copie « (PC) » de « Garder les deux »
        // comprise) entre au bilan (FR-128).
        resume.copiees_vers_pc += rapport.compteurs.vers_pc;
        resume.copiees_vers_distant += rapport.compteurs.vers_source;
        resume.supprimees += rapport.compteurs.supprimees;
        resume.mises_de_cote += rapport.mises_de_cote;
        resume.refuses.extend(rapport.refuses);
        modifies.extend(rapport.modifies_depuis_analyse);
    }
    resume.modifies_depuis_analyse = modifies.len();
    resume.doubles = doubles(magasin)?.len();
    Ok(resume)
}

/// Les choix dans l'ordre où ils peuvent aboutir : un dossier gardé avant ce qu'il contient, un
/// dossier supprimé après.
fn dans_l_ordre<'a>(
    analyse: &Analyse,
    local: &[Item],
    choix: &'a [(String, Choix)],
) -> Vec<&'a (String, Choix)> {
    let ici: BTreeMap<&str, &Item> = local.iter().map(|i| (i.id.as_str(), i)).collect();
    let profondeur = |id: &str| {
        let parent = |id: &str| {
            let item = ici.get(id).copied().or_else(|| analyse.distants.get(id));
            item.and_then(|i| i.parent_id.as_deref())
        };
        // Borné : une arborescence en boucle ne bloque pas.
        std::iter::successors(parent(id), |p| parent(p))
            .take(1_000)
            .count() as i64
    };
    let mut ordre: Vec<&(String, Choix)> = choix.iter().collect();
    ordre.sort_by_key(|(id, choix)| {
        let suppression = match choix {
            Choix::GarderPc => !ici.contains_key(id.as_str()),
            Choix::GarderDistant => !analyse.distants.contains_key(id),
            _ => false,
        };
        let profondeur = profondeur(id);
        (suppression, if suppression { -profondeur } else { profondeur })
    });
    ordre
}

/// Un travail en cours sur un fil.
pub struct Travail<T> {
    recepteur: Receiver<(Option<Connexion>, Result<T, String>)>,
}

impl<T: Send + 'static> Travail<T> {
    /// Lance `f` sur un fil avec la connexion ; `reveil` redessine la fenêtre à la fin.
    pub fn lancer(
        connexion: Connexion,
        f: impl FnOnce(&mut dyn Distant) -> Result<T, ErreurSynchro> + Send + 'static,
        reveil: impl Fn() + Send + 'static,
    ) -> Self {
        Self::ouvrir_puis(move || Ok(connexion), f, reveil)
    }

    /// Ouvre d'abord la connexion sur le fil (dérivation de la phrase d'un dossier, lecture du
    /// Gestionnaire d'identification), puis lance `f`.
    pub fn ouvrir_puis(
        ouvrir: impl FnOnce() -> Result<Connexion, String> + Send + 'static,
        f: impl FnOnce(&mut dyn Distant) -> Result<T, ErreurSynchro> + Send + 'static,
        reveil: impl Fn() + Send + 'static,
    ) -> Self {
        let (emetteur, recepteur) = channel();
        thread::spawn(move || {
            let envoi = match ouvrir() {
                Err(erreur) => (None, Err(erreur)),
                Ok(mut connexion) => {
                    let resultat = connexion.avec_distant(f).map_err(|e| e.to_string());
                    (Some(connexion), resultat)
                }
            };
            let _ = emetteur.send(envoi);
            reveil();
        });
        Travail { recepteur }
    }

    /// Le résultat s'il est arrivé.
    pub fn resultat(&self) -> Option<(Option<Connexion>, Result<T, String>)> {
        self.recepteur.try_recv().ok()
    }
}

/// Magasin et trousseau partagés avec les fils de travail.
#[derive(Clone)]
pub struct Contexte {
    pub magasin: Arc<Magasin>,
    pub trousseau: Arc<Trousseau>,
    pub source: String,
}
