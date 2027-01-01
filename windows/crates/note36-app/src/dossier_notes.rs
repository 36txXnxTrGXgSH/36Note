//! Fichier > « Dossier des notes… » (D-051, FR-124), dans les deux vues.
//!
//! - **Au lancement** : le magasin est ouvert avec la présence du processus dans le dossier
//!   ([`DossierNotes::ouvrir_magasin`]). Un repère illisible ou vers un dossier introuvable
//!   (disque débranché) fait afficher une fenêtre qui explique et demande quoi faire
//!   (réessayer, choisir le dossier, continuer avec le dossier par défaut, quitter) : rien n'est
//!   jamais créé à la place du dossier manquant. Des notes impossibles à ouvrir, ou reprises de
//!   leur copie de secours, sont annoncées de même ([`Avis::Illisible`], [`Avis::Secours`]).
//! - **Changer de dossier** : dossier actuel, « Choisir un autre dossier… » (sélecteur natif),
//!   puis « Utiliser ces notes » (le dossier en contient déjà) ou « Y déplacer mes notes » ;
//!   « Revenir au dossier par défaut ». Avertissement pour un dossier dans le nuage.
//! - Un déplacement attend que tout soit écrit, puis, sur un fil à part (jamais sur celui de
//!   l'interface), fait le travail de `note36_core::deplacement::preparer` : exclusivité (refus
//!   si un autre 36Note ou le connecteur IA est présent), verrou, copie vérifiée, repère.
//!   Une fenêtre modale montre l'avancement et permet d'annuler (rien ne change alors).
//! - Ensuite, **redémarrage automatique** : l'application se ferme, `main` renomme l'ancien
//!   dossier ([`terminer`]) puis relance le même exécutable avec les mêmes arguments
//!   ([`relancer`]) ; le bilan est passé au nouveau processus par [`VARIABLE_BILAN`] et montré
//!   au démarrage (où est l'ancien dossier, à supprimer soi-même).

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime};

use egui::{Id, ProgressBar, RichText};
use serde::{Deserialize, Serialize};

use note36_core::deplacement::{self, AVERTISSEMENT_NUAGE, Avancement, Bascule, Choix, Genre, Pret};
use note36_core::magasin::{
    Alerte, Chargement, Emplacement, ErreurMagasin, Magasin, Origine, Presence, meme_dossier,
};

use crate::theme::Theme;

/// Variable passée au processus relancé : bilan du changement de dossier (JSON).
pub const VARIABLE_BILAN: &str = "NOTE36_BILAN_DOSSIER";

/// Attente maximale des écritures en cours avant de copier.
const ATTENTE_ECRITURES: Duration = Duration::from_secs(15);

/// Bilan d'un changement, transmis au processus relancé.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bilan {
    pub effectif: bool,
    pub nouveau: PathBuf,
    pub ancien_garde: Option<PathBuf>,
    pub remarque: Option<String>,
}

impl Bilan {
    /// Lu dans [`VARIABLE_BILAN`] (absent ou illisible : rien).
    pub fn depuis_variable(valeur: Option<&str>) -> Option<Self> {
        serde_json::from_str(valeur?).ok()
    }
}

/// Ce que `main` sait du dossier des notes au lancement.
#[derive(Clone, Debug, Default)]
pub struct Demarrage {
    /// `None` : dossier introuvable (ni `NOTE36_DONNEES` ni `APPDATA`).
    pub origine: Option<Origine>,
    pub alerte: Option<Alerte>,
    /// `%APPDATA%\36Note`, où vit le repère.
    pub defaut: Option<PathBuf>,
    /// Valeurs de `NOTE36_DONNEES` et `APPDATA`, pour relire la règle après la présence.
    pub variables: (Option<OsString>, Option<OsString>),
    /// Dossiers interdits (Windows, programmes, dossier de 36Note).
    pub systeme: Vec<PathBuf>,
    /// Bilan du changement qui vient de redémarrer l'application.
    pub bilan: Option<Bilan>,
    /// Version portable (FR-131) : dossier à côté de l'exe ; `None` dans la version normale.
    pub portable: Option<crate::portable::Resolution>,
}

impl Demarrage {
    /// Lit la règle de D-051 sur les vraies variables (lancement de l'application) ; dans la
    /// version portable, celle de FR-131.
    pub fn lire() -> (Option<Emplacement>, Self) {
        if crate::portable::ACTIF {
            let exe = std::env::current_exe().ok();
            return Self::portable(crate::portable::resoudre(
                std::env::var_os(note36_core::magasin::VARIABLE_DONNEES),
                exe.as_deref(),
            ));
        }
        let variables = crate::chemins::variables();
        let mut demarrage = Self {
            variables: variables.clone(),
            systeme: dossiers_systeme(),
            bilan: Bilan::depuis_variable(std::env::var(VARIABLE_BILAN).ok().as_deref()),
            ..Self::default()
        };
        match Emplacement::resoudre(variables.0, variables.1) {
            Ok(r) => {
                demarrage.origine = Some(r.origine);
                demarrage.alerte = r.alerte;
                demarrage.defaut = r.dossier_par_defaut;
                (Some(r.emplacement), demarrage)
            }
            Err(erreur) => {
                eprintln!("36note : {erreur}");
                (None, demarrage)
            }
        }
    }

    /// Version portable (FR-131) : ni repère `emplacement.json`, ni `APPDATA`, ni bilan de
    /// changement. Dossier inutilisable : aucun magasin, la fenêtre du lancement l'explique.
    pub fn portable(resolution: crate::portable::Resolution) -> (Option<Emplacement>, Self) {
        let emplacement = resolution
            .utilisable()
            .then(|| Emplacement::dans(&resolution.dossier));
        let origine = if resolution.variable {
            Origine::Variable
        } else {
            Origine::ParDefaut
        };
        let demarrage = Self {
            origine: emplacement.as_ref().map(|_| origine),
            portable: Some(resolution),
            ..Self::default()
        };
        (emplacement, demarrage)
    }

    /// Dossier où eframe range l'état des fenêtres (`interface\*.ron`). Dans la version
    /// portable, toujours celui de la version portable, même inutilisable : eframe ne se
    /// rabat ainsi jamais sur son dossier par défaut dans le profil.
    pub fn dossier_interface(&self, emplacement: Option<&Emplacement>) -> Option<PathBuf> {
        match (&self.portable, emplacement) {
            (_, Some(e)) => Some(e.racine().to_path_buf()),
            (Some(p), None) => Some(p.dossier.clone()),
            (None, None) => None,
        }
    }
}

/// Dossiers où les notes ne vont jamais : Windows, programmes, dossier de l'exécutable.
fn dossiers_systeme() -> Vec<PathBuf> {
    let mut dossiers: Vec<PathBuf> = [
        "SystemRoot",
        "windir",
        "ProgramFiles",
        "ProgramFiles(x86)",
        "ProgramW6432",
        "ProgramData",
    ]
    .iter()
    .filter_map(std::env::var_os)
    .filter(|v| !v.is_empty())
    .map(PathBuf::from)
    .collect();
    if let Some(dossier) = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(Path::to_path_buf))
    {
        dossiers.push(dossier);
    }
    dossiers
}

/// Ce que l'application laisse à `main` en se fermant.
#[derive(Debug, Default)]
pub struct Fin {
    /// Changement prêt, à achever une fois tout fermé.
    pub pret: Option<Pret>,
    /// Relancer l'application après la fermeture.
    pub relancer: bool,
}

/// Partagé entre l'application et `main` (qui le lit après la fermeture de la fenêtre).
#[derive(Clone, Debug, Default)]
pub struct Suite(Arc<Mutex<Fin>>);

impl Suite {
    fn fin(&self) -> std::sync::MutexGuard<'_, Fin> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Après la fermeture de la fenêtre (tous les fichiers de l'ancien dossier relâchés) : achève
/// le changement prêt (renommage de l'ancien dossier). Rend le bilan à transmettre si
/// l'application doit être relancée.
pub fn terminer(suite: &Suite) -> Option<Option<Bilan>> {
    let fin = std::mem::take(&mut *suite.fin());
    let bilan = fin.pret.map(|pret| {
        let rapport = pret.fermer(SystemTime::now());
        Bilan {
            effectif: rapport.effectif,
            nouveau: rapport.nouveau,
            ancien_garde: rapport.ancien_garde,
            remarque: rapport.remarque,
        }
    });
    (fin.relancer || bilan.is_some()).then_some(bilan)
}

/// Relance le même exécutable avec les mêmes arguments (`--rapide` compris), le bilan dans
/// [`VARIABLE_BILAN`].
pub fn relancer(bilan: Option<&Bilan>) -> std::io::Result<()> {
    commande_de_relance(std::env::current_exe()?, std::env::args_os().skip(1), bilan)
        .spawn()
        .map(|_| ())
}

/// La commande de [`relancer`] : `exe` avec `arguments` tels quels ; le bilan dans
/// [`VARIABLE_BILAN`], ou la variable retirée (jamais transmise deux fois).
fn commande_de_relance(
    exe: PathBuf,
    arguments: impl IntoIterator<Item = OsString>,
    bilan: Option<&Bilan>,
) -> std::process::Command {
    let mut commande = std::process::Command::new(exe);
    commande.args(arguments);
    match bilan.and_then(|b| serde_json::to_string(b).ok()) {
        Some(texte) => commande.env(VARIABLE_BILAN, texte),
        None => commande.env_remove(VARIABLE_BILAN),
    };
    commande
}

/// Ce que la fenêtre demande à l'application.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Demandes {
    /// Envoyer tout de suite à l'écriture ce qui attend (avant la copie).
    pub enregistrer: bool,
    /// Fermer l'application (« Réessayer », « Quitter », redémarrage).
    pub fermer: bool,
    /// … sans repasser par l'attente des écritures (redémarrage après un changement prêt :
    /// tout était écrit avant la copie, et rien ne doit plus aller dans l'ancien dossier).
    pub sans_attendre: bool,
}

/// Résultat du fil de copie : le changement prêt, ou l'erreur et la présence reprise.
type FinCopie = Result<Pret, (String, Option<Presence>)>;

enum Etat {
    Ferme,
    Accueil,
    Choix(Receiver<Option<PathBuf>>),
    Analyse {
        choisi: PathBuf,
        resultat: Result<Choix, String>,
    },
    Attente {
        bascule: Bascule,
        depuis: Instant,
    },
    Copie {
        genre: Genre,
        annuler: Arc<AtomicBool>,
        avancement: Arc<Mutex<Avancement>>,
        fin: Receiver<FinCopie>,
    },
    Echec(String),
    Redemarrage,
}

/// Fenêtres du dossier des notes.
pub struct DossierNotes {
    etat: Etat,
    demarrage: Demarrage,
    suite: Suite,
    /// Dossier des notes ouvert (`None` : aucun).
    actuel: Option<PathBuf>,
    /// Présence de ce processus dans le dossier ouvert.
    presence: Option<Presence>,
    /// Fenêtre du lancement (alerte, changement en cours, bilan) encore à montrer.
    avis: Option<Avis>,
    /// Fenêtre à montrer après celle-là.
    avis_suivant: Option<Avis>,
    /// Reprise depuis la copie de secours déjà annoncée (elle ne l'est qu'une fois).
    reprise_annoncee: Option<Chargement>,
}

/// Fenêtre montrée au lancement.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Avis {
    Alerte(Alerte),
    /// Version portable : dossier à côté de l'exe inutilisable (FR-131).
    Portable(String),
    /// Les notes n'ont pas pu être ouvertes (raison) : rien de ce qui serait tapé ne serait gardé.
    Illisible(String),
    /// Notes reprises de la copie de secours.
    Secours {
        /// Copie gardée du fichier abîmé.
        copie: Option<PathBuf>,
        /// Une source de synchronisation au moins est déclarée.
        synchro: bool,
    },
    ChangementEnCours,
    DossierChange,
    Bilan(Bilan),
}

impl DossierNotes {
    pub fn new(demarrage: Demarrage, suite: Suite) -> Self {
        let portable = demarrage.portable.as_ref().and_then(|p| p.erreur.clone());
        let avis = match (portable, &demarrage.alerte, &demarrage.bilan) {
            (Some(erreur), _, _) => Some(Avis::Portable(erreur)),
            (None, _, Some(bilan)) => Some(Avis::Bilan(bilan.clone())),
            (None, Some(alerte), None) => Some(Avis::Alerte(alerte.clone())),
            (None, None, None) => None,
        };
        Self {
            etat: Etat::Ferme,
            demarrage,
            suite,
            actuel: None,
            presence: None,
            avis,
            avis_suivant: None,
            reprise_annoncee: None,
        }
    }

    /// Pose un avis, après celui qui attend déjà une réponse.
    fn annoncer_avis(&mut self, avis: Avis) {
        match self.avis {
            None => self.avis = Some(avis),
            Some(_) => self.avis_suivant = Some(avis),
        }
    }

    /// Notes reprises de la copie de secours (au lancement, ou lors d'une relecture) : dit une
    /// fois. La synchronisation de fond attend la réponse (`synchro::fond`) ; ses accords sont
    /// oubliés dès maintenant, pour que fermer 36Note sans répondre ne fasse rien supprimer de
    /// l'autre côté au lancement suivant.
    fn suivre_copie_de_secours(&mut self, magasin: &Magasin) {
        let reprise = magasin.reprise_du_secours();
        if reprise == self.reprise_annoncee {
            return;
        }
        self.reprise_annoncee = reprise;
        let Some(Chargement::DepuisSecours { copie_illisible }) = &self.reprise_annoncee else {
            return;
        };
        let copie = copie_illisible.clone();
        let synchro = crate::synchro::fond::oublier_les_accords(magasin).unwrap_or_else(|erreur| {
            eprintln!("36note : accords de synchronisation : {erreur}");
            1
        }) > 0;
        self.annoncer_avis(Avis::Secours { copie, synchro });
    }

    /// Réponse à l'annonce de la copie de secours : la synchronisation de fond reprend, sauf si
    /// ses accords n'ont pas pu être oubliés (elle supprimerait de l'autre côté ce qui manque
    /// ici).
    fn copie_de_secours_vue(&self, magasin: Option<&Arc<Magasin>>) {
        let Some(magasin) = magasin else { return };
        match crate::synchro::fond::oublier_les_accords(magasin) {
            Ok(_) => magasin.noter_reprise_signalee(),
            Err(erreur) => eprintln!("36note : synchronisation de fond en pause : {erreur}"),
        }
    }

    /// Ouvre le magasin de `emplacement` et y annonce la présence du processus. Pendant un
    /// changement de dossier fait par un autre 36Note, ou si le dossier vient de changer,
    /// rien n'est ouvert et une fenêtre l'explique ; de même si les notes ne peuvent pas être
    /// ouvertes.
    pub fn ouvrir_magasin(&mut self, emplacement: Option<Emplacement>) -> Option<Magasin> {
        let Some(emplacement) = emplacement else {
            // Version portable : son propre avis est déjà posé.
            if self.avis.is_none() {
                self.annoncer_avis(Avis::Illisible(
                    "Le dossier des notes est inconnu : la variable APPDATA est absente".to_owned(),
                ));
            }
            return None;
        };
        // La présence d'abord quand le dossier existe (revue FR-124) : pendant un changement
        // fait par un autre 36Note, celui-ci tient aussi le verrou d'écriture, et ouvrir le
        // magasin d'abord attendait ce verrou 5 s pour échouer sans rien expliquer.
        let mut presence = None;
        if emplacement.racine().is_dir() && !self.annoncer(&emplacement, &mut presence) {
            return None;
        }
        let magasin = match Magasin::ouvrir(emplacement.clone()) {
            Ok((magasin, _)) => magasin,
            Err(erreur) => {
                eprintln!("36note : {erreur}");
                self.annoncer_avis(Avis::Illisible(majuscule(&erreur.to_string())));
                return None;
            }
        };
        if presence.is_none() && !self.annoncer(&emplacement, &mut presence) {
            return None;
        }
        self.presence = presence;
        // Un changement a pu s'achever entre la lecture de la règle et la présence.
        let (donnees, appdata) = self.demarrage.variables.clone();
        if self.demarrage.portable.is_none()
            && self.demarrage.origine.is_some_and(|o| o != Origine::Variable)
            && let Ok(r) = Emplacement::resoudre(donnees, appdata)
            && r.emplacement != emplacement
        {
            self.presence = None;
            self.avis = Some(Avis::DossierChange);
            return None;
        }
        self.actuel = Some(emplacement.racine().to_path_buf());
        self.suivre_copie_de_secours(&magasin);
        Some(magasin)
    }

    /// Annonce la présence du processus dans `emplacement`. Faux pendant un changement de
    /// dossier fait par un autre 36Note (la fenêtre du lancement l'explique) ; une autre panne
    /// est seulement notée (le dossier reste utilisable, sans présence).
    fn annoncer(&mut self, emplacement: &Emplacement, presence: &mut Option<Presence>) -> bool {
        match Presence::annoncer(emplacement) {
            Ok(p) => *presence = Some(p),
            Err(ErreurMagasin::ChangementEnCours) => {
                self.avis = Some(Avis::ChangementEnCours);
                return false;
            }
            Err(erreur) => eprintln!("36note : {erreur}"),
        }
        true
    }

    /// Fichier > « Dossier des notes… ».
    pub fn ouvrir(&mut self) {
        if matches!(self.etat, Etat::Ferme | Etat::Echec(_)) {
            self.etat = Etat::Accueil;
        }
    }

    /// Une copie est en cours ou l'application va redémarrer : rien d'autre ne doit écrire
    /// dans l'ancien dossier (géométrie de la fenêtre comprise).
    pub fn occupe(&self) -> bool {
        matches!(
            self.etat,
            Etat::Attente { .. } | Etat::Copie { .. } | Etat::Redemarrage
        )
    }

    /// Le dossier peut-il être changé d'ici ? `Err` : pourquoi pas.
    fn changement_possible(&self) -> Result<(&Path, &Path), &'static str> {
        if self.demarrage.portable.is_some() {
            return Err(crate::portable::EXPLICATION);
        }
        if self.demarrage.origine == Some(Origine::Variable) {
            return Err(
                "Dossier imposé par la variable NOTE36_DONNEES : lancez 36Note sans elle pour le changer.",
            );
        }
        let defaut = self
            .demarrage
            .defaut
            .as_deref()
            .ok_or("La variable APPDATA est absente : impossible de retenir un autre dossier.")?;
        let actuel = self
            .actuel
            .as_deref()
            .ok_or("Aucun dossier des notes n’est ouvert.")?;
        Ok((actuel, defaut))
    }

    /// Analyse le dossier choisi (sélecteur, ou « Revenir au dossier par défaut »).
    pub fn analyser(&mut self, choisi: PathBuf) {
        let resultat = match self.changement_possible() {
            // Repli sur le dossier par défaut après une alerte (disque débranché) : « Revenir au
            // dossier par défaut » oublie le repère, sans rien copier (revue FR-124 : c'était
            // refusé, « déjà le dossier des notes »).
            Ok((actuel, defaut))
                if self.demarrage.alerte.is_some()
                    && meme_dossier(&choisi, defaut)
                    && meme_dossier(actuel, defaut) =>
            {
                Ok(Choix::Utiliser(defaut.to_path_buf()))
            }
            Ok((actuel, defaut)) => {
                deplacement::analyser(actuel, &choisi, Some(defaut), &self.demarrage.systeme)
                    .map_err(|e| majuscule(&e.to_string()))
            }
            Err(raison) => Err(raison.to_owned()),
        };
        self.etat = Etat::Analyse { choisi, resultat };
    }

    /// Confirme le choix analysé : « Utiliser ces notes » ou « Y déplacer mes notes ».
    pub fn confirmer(&mut self) {
        let Etat::Analyse {
            resultat: Ok(choix), ..
        } = &self.etat
        else {
            return;
        };
        let Ok((actuel, defaut)) = self.changement_possible() else {
            return;
        };
        let bascule = Bascule::nouvelle(defaut, actuel, choix);
        self.etat = Etat::Attente {
            bascule,
            depuis: Instant::now(),
        };
    }

    /// Lance le fil de copie (exclusivité, verrou, copie vérifiée, repère).
    fn lancer_copie(&mut self, ctx: &egui::Context, magasin: &Arc<Magasin>, bascule: Bascule) {
        let genre = bascule.genre();
        let annuler = Arc::new(AtomicBool::new(false));
        let avancement = Arc::new(Mutex::new(Avancement::default()));
        let (emetteur, fin) = channel();
        let (magasin, presence, ctx) = (Arc::clone(magasin), self.presence.take(), ctx.clone());
        let (a, av) = (Arc::clone(&annuler), Arc::clone(&avancement));
        let lance = std::thread::Builder::new()
            .name("36note-dossier-des-notes".into())
            .spawn(move || {
                // Notre propre présence d'abord, sinon l'exclusivité serait refusée.
                drop(presence);
                let resultat = deplacement::preparer(&magasin, bascule, &mut |etape| {
                    *av.lock().unwrap_or_else(PoisonError::into_inner) = *etape;
                    ctx.request_repaint();
                    !a.load(Ordering::Relaxed)
                })
                .map_err(|e| {
                    (
                        majuscule(&e.to_string()),
                        Presence::annoncer(magasin.emplacement()).ok(),
                    )
                });
                let _ = emetteur.send(resultat);
                ctx.request_repaint();
            });
        self.etat = match lance {
            Ok(_) => Etat::Copie {
                genre,
                annuler,
                avancement,
                fin,
            },
            Err(e) => Etat::Echec(format!("Le travail n’a pas pu commencer : {e}")),
        };
    }

    /// Dessine la fenêtre ouverte (et celle du lancement). `ecritures` : `(en_attente,
    /// bloquee)` des écritures des deux vues.
    pub fn afficher(
        &mut self,
        ctx: &egui::Context,
        theme: &Theme,
        magasin: Option<&Arc<Magasin>>,
        ecritures: (bool, bool),
    ) -> Demandes {
        let mut demandes = Demandes::default();
        if let Some(magasin) = magasin {
            self.suivre_copie_de_secours(magasin);
        }
        self.afficher_avis(ctx, theme, magasin, &mut demandes);
        self.avancer(ctx, magasin, ecritures, &mut demandes);
        match &self.etat {
            Etat::Ferme => {}
            Etat::Redemarrage => {
                modale(ctx, "redemarrage", |ui| {
                    ui.label(
                        RichText::new("Redémarrage de 36Note…")
                            .strong()
                            .color(theme.texte),
                    );
                });
            }
            _ => self.afficher_fenetre(ctx, theme),
        }
        demandes
    }

    /// Fait avancer l'attente des écritures, le sélecteur et la copie.
    fn avancer(
        &mut self,
        ctx: &egui::Context,
        magasin: Option<&Arc<Magasin>>,
        ecritures: (bool, bool),
        demandes: &mut Demandes,
    ) {
        match &self.etat {
            Etat::Choix(recepteur) => match recepteur.try_recv() {
                Ok(Some(choisi)) => self.analyser(choisi),
                Ok(None) => self.etat = Etat::Accueil,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.etat = Etat::Accueil,
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            },
            Etat::Attente { bascule, depuis } => {
                if ecritures == (false, false) {
                    match magasin {
                        Some(m) => {
                            let bascule = bascule.clone();
                            self.lancer_copie(ctx, m, bascule);
                        }
                        None => self.etat = Etat::Echec("Aucun dossier des notes n’est ouvert.".into()),
                    }
                } else if ecritures.1 || depuis.elapsed() > ATTENTE_ECRITURES {
                    self.etat = Etat::Echec(
                        "Des notes n’ont pas pu être enregistrées : le dossier n’a pas changé. \
                         Réessayez quand l’enregistrement aura repris."
                            .into(),
                    );
                } else {
                    demandes.enregistrer = true;
                    ctx.request_repaint_after(Duration::from_millis(100));
                }
            }
            Etat::Copie { fin, .. } => match fin.try_recv() {
                Ok(Ok(pret)) => {
                    let mut f = self.suite.fin();
                    f.pret = Some(pret);
                    f.relancer = true;
                    drop(f);
                    self.etat = Etat::Redemarrage;
                    demandes.fermer = true;
                    demandes.sans_attendre = true;
                }
                Ok(Err((message, presence))) => {
                    self.presence = presence;
                    self.etat = Etat::Echec(message);
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.etat =
                        Etat::Echec("Le travail s’est interrompu : le dossier n’a pas changé.".into());
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            },
            _ => {}
        }
    }

    fn afficher_fenetre(&mut self, ctx: &egui::Context, theme: &Theme) {
        let mut action = None;
        modale(ctx, "dossier-des-notes", |ui| {
            ui.label(
                RichText::new("Dossier des notes")
                    .strong()
                    .size(16.0)
                    .color(theme.texte),
            );
            ui.add_space(6.0);
            let actuel = self
                .actuel
                .as_ref()
                .map_or_else(|| "aucun".to_owned(), |a| a.display().to_string());
            ui.label(RichText::new("Vos notes sont dans :").color(theme.texte_secondaire));
            ui.horizontal(|ui| {
                ui.label(RichText::new(&actuel).strong().color(theme.texte));
                if let Some(a) = &self.actuel
                    && ui
                        .small_button("Ouvrir")
                        .on_hover_text("Ouvrir dans l’Explorateur")
                        .clicked()
                {
                    ouvrir_dans_l_explorateur(a);
                }
            });
            ui.label(RichText::new(format!("({})", self.origine())).color(theme.texte_attenue));
            ui.add_space(8.0);
            action = match &self.etat {
                Etat::Accueil | Etat::Choix(_) => self.accueil(ui, theme),
                Etat::Analyse { choisi, resultat } => {
                    analyse(ui, theme, choisi, resultat, self.actuel.as_deref())
                }
                Etat::Attente { .. } => {
                    ui.label(RichText::new("Enregistrement des notes en cours…").color(theme.texte));
                    ui.spinner();
                    None
                }
                Etat::Copie {
                    genre,
                    annuler,
                    avancement,
                    ..
                } => copie(ui, theme, *genre, annuler, avancement),
                Etat::Echec(message) => {
                    ui.label(RichText::new(message).color(theme.erreur));
                    ui.label(
                        RichText::new("Vos notes sont intactes, dans le dossier ci-dessus.")
                            .color(theme.texte_secondaire),
                    );
                    ui.add_space(6.0);
                    ui.button("Fermer").clicked().then_some(Action::Fermer)
                }
                Etat::Ferme | Etat::Redemarrage => None,
            };
            ui.add_space(6.0);
            ui.label(RichText::new(self.pied()).small().color(theme.texte_attenue));
        });
        let echap = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        match action {
            Some(Action::Choisir) => {
                let (emetteur, recepteur) = channel();
                let ctx = ctx.clone();
                std::thread::spawn(move || {
                    let choix = crate::dialogues::boite()
                        .set_title("Dossier des notes de 36Note")
                        .pick_folder();
                    let _ = emetteur.send(choix);
                    ctx.request_repaint();
                });
                self.etat = Etat::Choix(recepteur);
            }
            Some(Action::Defaut) => {
                if let Some(defaut) = self.demarrage.defaut.clone() {
                    self.analyser(defaut);
                }
            }
            Some(Action::Confirmer) => self.confirmer(),
            Some(Action::Retour) => self.etat = Etat::Accueil,
            Some(Action::Fermer) => self.etat = Etat::Ferme,
            None if echap && matches!(self.etat, Etat::Accueil | Etat::Analyse { .. } | Etat::Echec(_)) => {
                self.etat = Etat::Ferme;
            }
            None => {}
        }
    }

    /// D'où vient le dossier, entre parenthèses sous son chemin.
    fn origine(&self) -> &'static str {
        match (self.demarrage.origine, &self.demarrage.portable) {
            (Some(Origine::Variable), _) => "imposé par la variable NOTE36_DONNEES",
            (_, Some(_)) => "version portable",
            (Some(Origine::Repere), None) => "dossier choisi",
            _ => "dossier par défaut",
        }
    }

    /// Phrase en bas de la fenêtre.
    fn pied(&self) -> &'static str {
        if self.demarrage.portable.is_some() {
            crate::portable::CONSEIL
        } else {
            "La désinstallation de 36Note ne touche jamais au dossier des notes."
        }
    }

    fn accueil(&self, ui: &mut egui::Ui, theme: &Theme) -> Option<Action> {
        if self.demarrage.portable.is_some() {
            // Version portable : une explication à la place du changement de dossier (FR-131).
            ui.label(RichText::new(crate::portable::EXPLICATION).color(theme.texte));
            ui.add_space(6.0);
            return ui.button("Fermer").clicked().then_some(Action::Fermer);
        }
        let possible = self.changement_possible();
        if let Err(raison) = possible {
            ui.label(RichText::new(raison).color(theme.avertissement));
        }
        let choix_en_cours = matches!(self.etat, Etat::Choix(_));
        let mut action = None;
        ui.horizontal(|ui| {
            if ui
                .add_enabled(
                    possible.is_ok() && !choix_en_cours,
                    egui::Button::new("Choisir un autre dossier…"),
                )
                .clicked()
            {
                action = Some(Action::Choisir);
            }
            // Au dossier par défaut avec un repère (dossier choisi introuvable) : « revenir »
            // retire le repère.
            let au_defaut =
                self.demarrage.origine == Some(Origine::ParDefaut) && self.demarrage.alerte.is_none();
            if ui
                .add_enabled(
                    possible.is_ok() && !au_defaut && !choix_en_cours,
                    egui::Button::new("Revenir au dossier par défaut"),
                )
                .clicked()
            {
                action = Some(Action::Defaut);
            }
            if ui.button("Fermer").clicked() {
                action = Some(Action::Fermer);
            }
        });
        action
    }

    /// Fenêtre du lancement : alerte du repère, notes illisibles ou reprises de la copie de
    /// secours, changement en cours, bilan d'un changement.
    fn afficher_avis(
        &mut self,
        ctx: &egui::Context,
        theme: &Theme,
        magasin: Option<&Arc<Magasin>>,
        demandes: &mut Demandes,
    ) {
        let Some(avis) = self.avis.clone() else { return };
        if !matches!(self.etat, Etat::Ferme) {
            return;
        }
        let mut choix = None;
        modale(ctx, "dossier-des-notes-avis", |ui| match &avis {
            Avis::Portable(message) => {
                ui.label(
                    RichText::new("Version portable : notes non enregistrées")
                        .strong()
                        .size(16.0)
                        .color(theme.texte),
                );
                ui.add_space(6.0);
                ui.label(RichText::new(message).color(theme.avertissement));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button("Continuer sans enregistrer").clicked() {
                        choix = Some(ChoixAvis::Continuer);
                    }
                    if ui.button("Quitter").clicked() {
                        choix = Some(ChoixAvis::Quitter);
                    }
                });
            }
            Avis::Illisible(raison) => {
                ui.label(
                    RichText::new("Vos notes n’ont pas pu être ouvertes")
                        .strong()
                        .size(16.0)
                        .color(theme.texte),
                );
                ui.add_space(6.0);
                ui.label(RichText::new(format!("{raison}.")).color(theme.avertissement));
                ui.label(
                    RichText::new(
                        "Rien n’a été effacé. 36Note ne peut rien enregistrer tant qu’il ne les a pas \
                         ouvertes.",
                    )
                    .color(theme.texte_secondaire),
                );
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button("Réessayer").clicked() {
                        choix = Some(ChoixAvis::Reessayer);
                    }
                    if ui.button("Quitter").clicked() {
                        choix = Some(ChoixAvis::Quitter);
                    }
                });
            }
            Avis::Secours { copie, synchro } => {
                ui.label(
                    RichText::new("Notes reprises de la copie de secours")
                        .strong()
                        .size(16.0)
                        .color(theme.texte),
                );
                ui.add_space(6.0);
                ui.label(
                    RichText::new(
                        "Le fichier de vos notes était abîmé : 36Note a repris la copie de secours. \
                         Vos dernières modifications peuvent manquer.",
                    )
                    .color(theme.avertissement),
                );
                if let Some(copie) = copie {
                    ui.label(
                        RichText::new(format!("Fichier abîmé gardé : « {} ».", copie.display()))
                            .color(theme.texte_secondaire),
                    );
                }
                if *synchro {
                    ui.label(
                        RichText::new(
                            "La synchronisation attend votre réponse. Elle rapportera ce qui manque \
                             ici, sans rien supprimer de l’autre côté.",
                        )
                        .color(theme.texte_secondaire),
                    );
                }
                ui.add_space(8.0);
                if ui.button("Continuer").clicked() {
                    choix = Some(ChoixAvis::Continuer);
                }
            }
            Avis::Alerte(alerte) => {
                ui.label(
                    RichText::new("Dossier des notes introuvable")
                        .strong()
                        .size(16.0)
                        .color(theme.texte),
                );
                ui.add_space(6.0);
                ui.label(
                    RichText::new(format!("{}.", majuscule(&alerte.to_string()))).color(theme.avertissement),
                );
                let defaut = self
                    .actuel
                    .as_ref()
                    .map_or_else(String::new, |a| format!(" (« {} »)", a.display()));
                ui.label(
                    RichText::new(format!(
                        "36Note s’est ouvert sur le dossier par défaut{defaut}, sans vos notes \
                         habituelles. Vos notes ne sont pas perdues : branchez le disque, puis \
                         « Réessayer »."
                    ))
                    .color(theme.texte_secondaire),
                );
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button("Réessayer").clicked() {
                        choix = Some(ChoixAvis::Reessayer);
                    }
                    if ui.button("Choisir le dossier des notes…").clicked() {
                        choix = Some(ChoixAvis::Choisir);
                    }
                    if ui.button("Continuer avec le dossier par défaut").clicked() {
                        choix = Some(ChoixAvis::Continuer);
                    }
                    if ui.button("Quitter").clicked() {
                        choix = Some(ChoixAvis::Quitter);
                    }
                });
            }
            Avis::ChangementEnCours | Avis::DossierChange => {
                let texte = if avis == Avis::ChangementEnCours {
                    "Une autre fenêtre de 36Note est en train de changer le dossier des notes. \
                     Réessayez dans un instant."
                } else {
                    "Le dossier des notes vient d’être changé par une autre fenêtre de 36Note : \
                     redémarrez pour l’ouvrir."
                };
                ui.label(
                    RichText::new("Dossier des notes")
                        .strong()
                        .size(16.0)
                        .color(theme.texte),
                );
                ui.label(RichText::new(texte).color(theme.texte));
                ui.horizontal(|ui| {
                    if ui.button("Réessayer").clicked() {
                        choix = Some(ChoixAvis::Reessayer);
                    }
                    if ui.button("Quitter").clicked() {
                        choix = Some(ChoixAvis::Quitter);
                    }
                });
            }
            Avis::Bilan(bilan) => {
                ui.label(
                    RichText::new("Dossier des notes")
                        .strong()
                        .size(16.0)
                        .color(theme.texte),
                );
                ui.add_space(6.0);
                if bilan.effectif {
                    ui.label(
                        RichText::new(format!(
                            "Vos notes sont maintenant dans « {} ».",
                            bilan.nouveau.display()
                        ))
                        .color(theme.succes),
                    );
                }
                if let Some(garde) = &bilan.ancien_garde {
                    ui.label(
                        RichText::new(format!(
                            "L’ancien dossier est gardé sous le nom « {} » : supprimez-le vous-même \
                             quand vous aurez vérifié vos notes.",
                            garde.display()
                        ))
                        .color(theme.texte),
                    );
                    if ui.button("Ouvrir son emplacement").clicked() {
                        ouvrir_dans_l_explorateur(garde.parent().unwrap_or(garde));
                    }
                }
                if let Some(remarque) = &bilan.remarque {
                    ui.label(RichText::new(majuscule(remarque)).color(theme.avertissement));
                }
                ui.add_space(8.0);
                if ui.button("OK").clicked() {
                    choix = Some(ChoixAvis::Continuer);
                }
            }
        });
        match choix {
            Some(ChoixAvis::Reessayer) => {
                self.suite.fin().relancer = true;
                self.avis = None;
                demandes.fermer = true;
            }
            Some(ChoixAvis::Quitter) => {
                self.avis = None;
                demandes.fermer = true;
            }
            Some(ChoixAvis::Choisir) => {
                self.avis = self.avis_suivant.take();
                self.ouvrir();
            }
            Some(ChoixAvis::Continuer) => {
                if matches!(avis, Avis::Secours { .. }) {
                    self.copie_de_secours_vue(magasin);
                }
                self.avis = self.avis_suivant.take();
            }
            None => {}
        }
    }
}

/// Clics de la fenêtre.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Action {
    Choisir,
    Defaut,
    Confirmer,
    Retour,
    Fermer,
}

/// Clics de la fenêtre du lancement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ChoixAvis {
    Reessayer,
    Choisir,
    Continuer,
    Quitter,
}

/// Résultat de l'analyse du dossier choisi, et les boutons qui vont avec.
fn analyse(
    ui: &mut egui::Ui,
    theme: &Theme,
    choisi: &Path,
    resultat: &Result<Choix, String>,
    actuel: Option<&Path>,
) -> Option<Action> {
    ui.label(RichText::new(format!("Dossier choisi : « {} »", choisi.display())).color(theme.texte));
    let mut action = None;
    match resultat {
        Err(raison) => {
            ui.label(RichText::new(raison).color(theme.erreur));
            ui.horizontal(|ui| {
                if ui.button("Choisir un autre dossier…").clicked() {
                    action = Some(Action::Choisir);
                }
                if ui.button("Retour").clicked() {
                    action = Some(Action::Retour);
                }
            });
        }
        Ok(choix) => {
            let dossier = choix.dossier();
            if let Some(service) = deplacement::dans_le_nuage(dossier) {
                ui.label(
                    RichText::new(format!(
                        "Ce dossier est synchronisé par {service} : {AVERTISSEMENT_NUAGE}."
                    ))
                    .color(theme.avertissement),
                );
            }
            let actuel_chemin = actuel;
            let actuel = actuel.map_or_else(String::new, |a| a.display().to_string());
            let (texte, bouton) = match choix {
                Choix::Utiliser(d) if actuel_chemin.is_some_and(|a| meme_dossier(d, a)) => (
                    "36Note oubliera le dossier des notes introuvable et restera sur le dossier \
                     par défaut. Les notes du dossier introuvable ne sont ni effacées ni \
                     modifiées : rebranchez le disque, puis choisissez ce dossier pour les \
                     retrouver."
                        .to_owned(),
                    "Oublier le dossier introuvable",
                ),
                Choix::Utiliser(_) => (
                    format!(
                        "« {} » contient déjà des notes 36Note. 36Note les ouvrira à la place des \
                         notes actuelles, qui restent dans « {actuel} ». Rien n’est copié.",
                        dossier.display()
                    ),
                    "Utiliser ces notes",
                ),
                Choix::Deplacer(_) => (
                    format!(
                        "Vos notes seront copiées dans « {} », la copie vérifiée, puis 36Note \
                         redémarrera sur ce dossier. L’ancien dossier ne sera jamais effacé : il \
                         sera renommé « {}.ancien-<date> », et vous le supprimerez vous-même quand \
                         vous aurez vérifié vos notes.",
                        dossier.display(),
                        actuel
                    ),
                    "Y déplacer mes notes",
                ),
            };
            ui.label(RichText::new(texte).color(theme.texte_secondaire));
            ui.label(
                RichText::new(
                    "Fermez d’abord le client IA qui utilise le connecteur 36note-mcp, s’il est ouvert.",
                )
                .small()
                .color(theme.texte_attenue),
            );
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button(bouton).clicked() {
                    action = Some(Action::Confirmer);
                }
                if ui.button("Annuler").clicked() {
                    action = Some(Action::Retour);
                }
            });
        }
    }
    action
}

/// Avancement de la copie, et « Annuler ».
fn copie(
    ui: &mut egui::Ui,
    theme: &Theme,
    genre: Genre,
    annuler: &AtomicBool,
    avancement: &Mutex<Avancement>,
) -> Option<Action> {
    let a = *avancement.lock().unwrap_or_else(PoisonError::into_inner);
    if genre == Genre::Utiliser {
        ui.label(RichText::new("Changement du dossier des notes…").color(theme.texte));
        ui.spinner();
        return None;
    }
    let etape = if a.verification {
        "Vérification de la copie"
    } else {
        "Copie des notes"
    };
    ui.label(
        RichText::new(format!(
            "{etape} : {} fichiers sur {}",
            a.fichiers, a.total_fichiers
        ))
        .color(theme.texte),
    );
    let part = if a.total_octets == 0 {
        0.0
    } else {
        (a.octets as f64 / a.total_octets as f64) as f32
    };
    ui.add(ProgressBar::new(part).show_percentage());
    if annuler.load(Ordering::Relaxed) {
        ui.label(RichText::new("Annulation…").color(theme.texte_secondaire));
    } else if ui.button("Annuler").clicked() {
        annuler.store(true, Ordering::Relaxed);
    }
    None
}

/// Fenêtre modale bornée en largeur.
fn modale(ctx: &egui::Context, id: &str, contenu: impl FnOnce(&mut egui::Ui)) {
    egui::Modal::new(Id::new(id)).show(ctx, |ui| {
        ui.set_max_width(520.0);
        contenu(ui);
    });
}

/// Première lettre en majuscule (les messages d'erreur du cœur commencent en minuscule).
fn majuscule(texte: &str) -> String {
    let mut lettres = texte.chars();
    lettres
        .next()
        .map(|p| p.to_uppercase().chain(lettres).collect())
        .unwrap_or_default()
}

/// Montre `dossier` dans l'Explorateur de Windows, lancé par son chemin complet : jamais un
/// `explorer.exe` posé à côté du programme.
fn ouvrir_dans_l_explorateur(dossier: &Path) {
    let windows = crate::fuseau::dossier_windows(std::env::var_os("SystemRoot").as_deref());
    if let Err(e) = std::process::Command::new(windows.join("explorer.exe"))
        .arg(dossier)
        .spawn()
    {
        eprintln!("36note : Explorateur non ouvert : {e}");
    }
}

#[cfg(test)]
mod tests;
