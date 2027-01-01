//! Synchronisation en tâche de fond (FR-109) : au lancement puis toutes les N minutes
//! (`ReglagesSynchro::intervalle_minutes`, 5 par défaut), pour chaque source branchée, sur un
//! fil.
//!
//! Elle n'applique jamais ce qui demande l'utilisateur :
//! - les conflits restent pour l'écran (FR-084) ;
//! - les suppressions au-delà du seuil (D-032, D-035) sont retenues par le moteur
//!   (`suppressions_confirmees` toujours faux) ;
//! - sans « Copier sans demander », rien n'est écrit : l'analyse dit seulement ce qui est à revoir.

use std::collections::{BTreeMap, BTreeSet};
use std::panic::{self, AssertUnwindSafe};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::thread;
use std::time::{Duration, Instant};

use note36_core::magasin::{Magasin, maintenant_ms};
use note36_core::trousseau::Trousseau;
use note36_sync::decision::Action;
use note36_sync::registre::{self, ErreurRegistre, Source};
use note36_sync::synchro::{self, Distant, ErreurSynchro};

use super::sources::{self, EtatSource, SecretsPartages};

/// Ce qu'a donné le dernier passage pour une source.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BilanFond {
    /// Téléphone injoignable, dossier absent : rien n'a été fait.
    NonBranchee,
    Faite {
        /// Éléments copiés ou supprimés.
        appliques: usize,
        /// Conflits laissés pour l'écran.
        conflits: usize,
        /// Changements d'un seul côté non appliqués : « Copier sans demander » décoché, ou
        /// version en double qui attend que son dossier protégé soit ouvert.
        a_revoir: usize,
        /// Suppressions au-delà du seuil, retenues.
        suppressions_retenues: usize,
        /// Non synchronisés (refusés par l'autre côté, trop volumineux, dossier protégé retenu) :
        /// repris au passage suivant, mais certains le resteront sans l'utilisateur.
        refuses: usize,
    },
    Erreur(String),
    /// Jeton ou phrase inconnus de cette séance (version portable relancée, D-057) : rien n'a
    /// été tenté ; ce qu'il faut saisir.
    SecretASaisir(String),
}

impl BilanFond {
    /// Ce qui attend l'utilisateur pour cette source.
    pub fn en_attente(&self) -> usize {
        match self {
            BilanFond::Faite {
                conflits,
                a_revoir,
                suppressions_retenues,
                refuses,
                ..
            } => conflits + a_revoir + suppressions_retenues + refuses,
            _ => 0,
        }
    }

    /// Pastille de la source après ce passage.
    pub fn etat(&self) -> EtatSource {
        match self {
            BilanFond::NonBranchee => EtatSource::NonBranchee,
            BilanFond::Faite { .. } => EtatSource::Connectee,
            BilanFond::Erreur(raison) => EtatSource::Erreur(raison.clone()),
            BilanFond::SecretASaisir(texte) => EtatSource::SecretASaisir(texte.clone()),
        }
    }
}

/// Raison montrée quand un passage s'arrête parce que les notes viennent de la copie de secours.
const EN_PAUSE: &str = "en pause : vos notes ont été reprises de leur copie de secours";

/// Notes reprises de la copie de secours : ce qui y manque a été perdu avec le fichier abîmé, pas
/// supprimé par l'utilisateur. Les accords de chaque source sont oubliés, comme pour un autre
/// appareil (D-037) : aucune absence ne vaut plus suppression, ce qui manque revient de l'autre
/// côté et ce qui diffère devient un conflit. Rend le nombre de sources.
pub fn oublier_les_accords(magasin: &Magasin) -> Result<usize, ErreurRegistre> {
    let sources = registre::lire_sources(magasin)?;
    for source in &sources {
        registre::enregistrer_accord(magasin, &source.id, &[], maintenant_ms())?;
    }
    Ok(sources.len())
}

/// Un passage pour une source, l'autre côté déjà ouvert. Écrit la date de dernière synchro
/// quand l'accord a été enregistré.
pub fn passer(
    magasin: &Magasin,
    trousseau: &Trousseau,
    source: &str,
    distant: &mut dyn Distant,
    copier_sans_demander: bool,
) -> Result<BilanFond, ErreurSynchro> {
    let analyse = synchro::analyser(magasin, source, distant)?;
    // Copie de secours relue avant ou pendant l'analyse : rien n'est appliqué avant que
    // l'utilisateur le sache (voir [`oublier_les_accords`]).
    if magasin.reprise_du_secours().is_some() {
        return Ok(BilanFond::Erreur(EN_PAUSE.to_owned()));
    }
    let compteurs = analyse.plan.compteurs();
    let automatiques: BTreeSet<String> = analyse
        .plan
        .automatiques(true)
        .into_iter()
        .map(str::to_owned)
        .collect();
    // Autre téléphone que celui du registre (D-037) : rien d'appliqué en tâche de fond, l'écran
    // le signale avant toute copie.
    if !copier_sans_demander || analyse.appareil_change {
        return Ok(BilanFond::Faite {
            appliques: 0,
            conflits: compteurs.conflits,
            a_revoir: automatiques.len(),
            suppressions_retenues: 0,
            refuses: 0,
        });
    }
    let maintenant = maintenant_ms();
    let rapport = synchro::appliquer(
        magasin,
        trousseau,
        &analyse,
        &automatiques,
        false,
        distant,
        maintenant,
    )?;
    if rapport.registre_mis_a_jour {
        registre::modifier_reglages(magasin, |r| {
            r.dernieres.insert(source.to_owned(), maintenant);
        })?;
    }
    let appliques = rapport
        .appliques
        .iter()
        .filter(|id| !matches!(analyse.plan.action(id), Action::Conflit(_)))
        .count();
    Ok(BilanFond::Faite {
        appliques,
        // Changés sur le PC depuis l'analyse (D-037) : non écrits, ce sont les conflits de demain
        // — sauf ceux qui étaient déjà des conflits, comptés une seule fois (FR-112).
        conflits: compteurs.conflits
            + rapport
                .modifies_depuis_analyse
                .iter()
                .filter(|id| !matches!(analyse.plan.action(id), Action::Conflit(_)))
                .count(),
        a_revoir: (rapport.en_attente.iter())
            .filter(|id| analyse.concurrentes.contains_key(*id))
            .count(),
        suppressions_retenues: rapport
            .suppressions_retenues
            .as_ref()
            .map_or(0, |s| s.locales.len() + s.distantes.len()),
        refuses: rapport.refuses.len(),
    })
}

/// Un passage pour une source déclarée : ouverture (bloquante) puis [`passer`].
pub fn passer_source(
    magasin: &Magasin,
    secrets: SecretsPartages,
    source: &Source,
    copier: bool,
) -> BilanFond {
    match sources::verifier(magasin, secrets.as_ref(), source) {
        EtatSource::NonBranchee => return BilanFond::NonBranchee,
        EtatSource::SecretASaisir(texte) => return BilanFond::SecretASaisir(texte),
        _ => {}
    }
    let mut connexion = match sources::connexion(magasin, secrets.as_ref(), source) {
        Ok(connexion) => connexion,
        Err(raison) => return BilanFond::Erreur(raison),
    };
    // Coffres fermés : les notes protégées voyagent chiffrées, jamais déchiffrées en fond.
    let trousseau = Trousseau::nouveau();
    connexion
        .avec_distant(|distant| passer(magasin, &trousseau, &source.id, distant, copier))
        .unwrap_or_else(|e| BilanFond::Erreur(e.to_string()))
}

/// Le minuteur et le passage en cours.
pub struct Fond {
    prochain: Option<Instant>,
    en_cours: Option<Receiver<BTreeMap<String, BilanFond>>>,
    /// Dernier bilan par source.
    pub bilans: BTreeMap<String, BilanFond>,
    /// Un passage vient de finir (sources à relire).
    pub fini: bool,
}

impl Default for Fond {
    fn default() -> Self {
        // Premier passage au lancement.
        Fond {
            prochain: Some(Instant::now()),
            en_cours: None,
            bilans: BTreeMap::new(),
            fini: false,
        }
    }
}

impl Fond {
    pub fn en_cours(&self) -> bool {
        self.en_cours.is_some()
    }

    /// À appeler à chaque image : relève le passage fini, en lance un s'il est l'heure (et si
    /// `libre` : aucun écran de synchronisation ouvert), et demande à egui de se réveiller pour
    /// le suivant.
    pub fn suivre(
        &mut self,
        magasin: &Arc<Magasin>,
        secrets: &SecretsPartages,
        libre: bool,
        ctx: &egui::Context,
    ) {
        if let Some(r) = &self.en_cours
            && let Ok(bilans) = r.try_recv()
        {
            self.en_cours = None;
            self.bilans = bilans;
            self.fini = true;
        }
        if self.en_cours.is_some() {
            return;
        }
        let Some(prochain) = self.prochain else { return };
        let maintenant = Instant::now();
        if maintenant < prochain {
            ctx.request_repaint_after(prochain - maintenant);
            return;
        }
        if !libre || magasin.reprise_du_secours().is_some() {
            // Repris quand l'écran se ferme, ou quand l'utilisateur sait que ses notes viennent de
            // la copie de secours.
            ctx.request_repaint_after(Duration::from_secs(5));
            return;
        }
        let reglages = registre::lire_reglages(magasin).unwrap_or_default();
        self.prochain =
            (reglages.intervalle_minutes > 0).then(|| maintenant + minutes(reglages.intervalle_minutes));
        let Ok(liste) = registre::lire_sources(magasin) else {
            return;
        };
        if liste.is_empty() {
            return;
        }
        let (magasin, secrets, ctx) = (Arc::clone(magasin), Arc::clone(secrets), ctx.clone());
        let (emetteur, recepteur) = channel();
        thread::spawn(move || {
            let bilans = liste
                .iter()
                .map(|s| {
                    // Une panique ne doit pas empêcher l'envoi du bilan : sans lui, le passage
                    // resterait « en cours » et « Synchroniser » grisé jusqu'au redémarrage.
                    let bilan = panic::catch_unwind(AssertUnwindSafe(|| {
                        passer_source(&magasin, Arc::clone(&secrets), s, reglages.copier_sans_demander)
                    }))
                    .unwrap_or_else(|_| BilanFond::Erreur("erreur interne de la synchronisation".into()));
                    (s.id.clone(), bilan)
                })
                .collect();
            let _ = emetteur.send(bilans);
            ctx.request_repaint();
        });
        self.en_cours = Some(recepteur);
    }

    /// Avance le prochain passage (changement d'intervalle).
    pub fn replanifier(&mut self, intervalle_minutes: u32) {
        self.prochain = (intervalle_minutes > 0).then(|| Instant::now() + minutes(intervalle_minutes));
    }
}

fn minutes(n: u32) -> Duration {
    Duration::from_secs(u64::from(n) * 60)
}

/// Ce que montrent la barre d'outils du mode rapide et la colonne de la vue complète.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Resume {
    SansSource,
    EnCours,
    Synchronise,
    /// Conflits laissés pour l'écran.
    Conflits(usize),
    /// Changements ou suppressions qui attendent l'utilisateur, sans conflit.
    ARevoir(usize),
    HorsLigne,
    Erreur,
    /// Une source attend son code ou sa phrase (version portable relancée, D-057).
    SecretASaisir,
    /// Rien à signaler, mais une source n'a encore jamais été synchronisée (FR-128).
    JamaisSynchronise,
}

impl Resume {
    /// Résumé de toutes les sources. `jamais` : une source n'a encore aucune synchronisation
    /// aboutie (pas de date de dernière synchro) ; elle n'est pas dite « Synchronisé ».
    pub fn de(
        nombre_sources: usize,
        en_cours: bool,
        bilans: &BTreeMap<String, BilanFond>,
        jamais: bool,
    ) -> Resume {
        if nombre_sources == 0 {
            return Resume::SansSource;
        }
        if en_cours {
            return Resume::EnCours;
        }
        let conflits: usize = bilans
            .values()
            .map(|b| match b {
                BilanFond::Faite { conflits, .. } => *conflits,
                _ => 0,
            })
            .sum();
        if conflits > 0 {
            return Resume::Conflits(conflits);
        }
        let attente: usize = bilans.values().map(BilanFond::en_attente).sum();
        if attente > 0 {
            return Resume::ARevoir(attente);
        }
        if bilans.values().any(|b| matches!(b, BilanFond::Erreur(_))) {
            return Resume::Erreur;
        }
        if bilans.values().any(|b| matches!(b, BilanFond::SecretASaisir(_))) {
            return Resume::SecretASaisir;
        }
        if !bilans.is_empty() && bilans.values().all(|b| *b == BilanFond::NonBranchee) {
            return Resume::HorsLigne;
        }
        if jamais {
            return Resume::JamaisSynchronise;
        }
        Resume::Synchronise
    }

    pub fn libelle(&self) -> String {
        match self {
            Resume::SansSource => "Pas de synchronisation".into(),
            Resume::EnCours => "Synchronisation…".into(),
            Resume::Synchronise => "Synchronisé".into(),
            Resume::Conflits(n) => format!("Conflits ({n})"),
            Resume::ARevoir(n) => format!("À revoir ({n})"),
            Resume::HorsLigne => "Hors ligne".into(),
            Resume::Erreur => "Erreur de synchronisation".into(),
            Resume::SecretASaisir => "Code ou phrase à saisir".into(),
            Resume::JamaisSynchronise => "Jamais synchronisé".into(),
        }
    }
}
