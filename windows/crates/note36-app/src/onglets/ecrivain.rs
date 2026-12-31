//! Fil d'écriture des notes rapides (FR-105) : toutes les écritures de la session (texte des
//! notes, onglets rangés dans `config.json`, nouvelle note) quittent le fil de l'interface.
//!
//! - **Un seul fil, une seule file** : les demandes sont exécutées dans l'ordre d'envoi. La
//!   session n'envoie jamais une nouvelle écriture d'une note tant que la précédente n'a pas
//!   répondu ([`super::session::Contenu::en_vol`]) : l'ordre des écritures d'une même note est
//!   garanti, et chacune part de la version rendue par la précédente (ancêtre juste pour la
//!   fusion, FR-039).
//! - Le fil peut attendre le verrou du magasin jusqu'à 5 s (`ATTENTE_VERROU`) : l'interface, elle,
//!   ne fait qu'envoyer une demande et lire les réponses arrivées ([`Ecrivain::recevoir`]).
//! - Chaque réponse réveille l'interface (`reveil`, en pratique `Context::request_repaint`).
//! - Une note supprimée ailleurs pendant qu'elle avait du texte à écrire est recréée **par le
//!   fil**, dans la même demande ([`IssueNote::Recreee`]) : rien n'est perdu.
//! - Une panique pendant une demande (bibliothèque, cas imprévu) est rattrapée
//!   (`catch_unwind`, FR-106) : la demande répond par un échec ([`IssueNote::Panique`] pour une
//!   note : point maintenu, bandeau rouge, nouvel essai à 5 s) et le fil continue.
//! - Corbeille (FR-046) : la liste, la restauration et la suppression définitive passent aussi
//!   par ce fil (la lecture de `corbeille.json` prend le verrou du magasin). Après une
//!   suppression, `meta-pc.json` est nettoyé ; après une restauration, les éléments revenus y
//!   sont oubliés (métadonnées par défaut, D-024).
//! - Annulation d'écritures de l'IA (FR-047) : `Operations::annuler`, ligne par ligne, arrêt à
//!   la première impossible. La lecture du journal, elle, ne passe pas par ce fil
//!   (`modifications_ia::lire_journal`, sans verrou).
//! - Vue complète (D-042) : elle a son propre fil, lancé par ce même module ; ses actions
//!   ([`Demande::Vue`], `vue_complete::ecriture`) et le texte de la page ouverte
//!   ([`Demande::Page`], `Operations::enregistrer_page`, note protégée chiffrée par le trousseau
//!   partagé) y passent avec les mêmes garanties (file, `catch_unwind`, fermeture sans perte).
//! - À la destruction, la file est vidée avant de rendre la main (sauf [`Ecrivain::abandonner`],
//!   « Quitter sans enregistrer » confirmé par l'utilisateur).

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::JoinHandle;

use note36_core::corbeille::{ErreurCorbeille, Origine, ResumeEntree};
use note36_core::donnees_pc::{Config, MetaPc};
use note36_core::echange::fusion::Strategie;
use note36_core::magasin::{ErreurMagasin, Magasin};
use note36_core::modele::Block;
use note36_core::operations::{ErreurOperation, Operations};
use note36_core::rapide::{Enregistrement, VersionRapide};
use note36_core::trousseau::Trousseau;

use super::coffre::{Genre, OperationCoffre};
use super::echanges::{CibleExport, IssueImport};
use crate::redaction::{DemandeEcriture, DemandeImage, RefusImage};
use crate::vue_complete::ecriture::{IssueVue, OperationVue};

/// Une demande d'écriture.
#[derive(Debug, Clone)]
pub enum Demande {
    /// Enregistrer le texte affiché d'une note (`Operations::enregistrer_note_rapide`).
    Note {
        /// Numéro de la demande, rendu dans la réponse.
        jeton: u64,
        id: String,
        affiches: Vec<Block>,
        origine: VersionRapide,
        /// « Garder la mienne ».
        forcer: bool,
        /// Note protégée à sa dernière lecture : disparue entre-temps, elle n'est pas recréée en
        /// clair.
        protege: bool,
    },
    /// Ranger les onglets ouverts et l'actif dans `config.json` (FR-031).
    Onglets { ids: Vec<String>, actif: Option<String> },
    /// Créer une note rapide vide (Ctrl+N, « + »).
    Creer,
    /// Mettre une note à la corbeille (Fichier > Supprimer la note, FR-035).
    Supprimer { id: String },
    /// Mémoriser le zoom du texte dans `config.json` (FR-035).
    Zoom { zoom: f32 },
    /// Lire les entrées de la corbeille (FR-046).
    ListerCorbeille,
    /// Restaurer une entrée de la corbeille (FR-046, D-031).
    Restaurer { id_entree: String },
    /// Supprimer définitivement une entrée (`Some`) ou toute la corbeille (`None`).
    Vider { id_entree: Option<String> },
    /// Annuler ces lignes du journal de l'IA, dans cet ordre, en s'arrêtant à la première
    /// impossible (FR-047).
    AnnulerIa { ids: Vec<String> },
    /// Refermer un coffre (`Some(porteur)`) ou tous (`None`), après les écritures déjà en file
    /// (FR-043) : la clé quitte la mémoire.
    Verrouiller { porteur: Option<String> },
    /// Écrire un réglage dans `config.json` (Paramètres, FR-045).
    Reglage(Reglage),
    /// Renommer le dossier des notes rapides (Paramètres, FR-045 ; nom déjà vérifié).
    RenommerDossierRapide { nom: String },
    /// Retirer définitivement les éléments expirés à `maintenant` (FR-044, D-010).
    PurgerExpirees { maintenant: i64 },
    /// Rendre une note temporaire (`Some(échéance)`, epoch ms) ou permanente (`None`, FR-044).
    Expiration { id: String, expiration: Option<i64> },
    /// Exporter vers ce fichier, après les écritures en file (FR-048).
    Exporter { cible: CibleExport, chemin: PathBuf },
    /// Importer ce fichier dans le dossier rapide (FR-048) ; `None` : stratégie demandée s'il y
    /// a des conflits.
    Importer {
        chemin: PathBuf,
        strategie: Option<Strategie>,
    },
    /// Poser, changer ou retirer un mot de passe (FR-066) : dérivation de la clé ici.
    Coffre(OperationCoffre),
    /// Écriture de la vue complète (D-042) ; `jeton` revient dans la réponse.
    Vue { jeton: u64, operation: OperationVue },
    /// Texte de la page ouverte dans la vue complète (FR-058).
    Page(DemandeEcriture),
    /// Fichier d'une image de la page (FR-063 : nouvelle image chiffrée ; FR-064 : rotation).
    Image(DemandeImage),
    /// Panique provoquée (tests de FR-106).
    #[cfg(test)]
    Paniquer { jeton: u64, id: String },
}

/// Un réglage de `config.json` modifiable depuis les Paramètres (FR-045).
#[derive(Debug, Clone, PartialEq)]
pub enum Reglage {
    RetourLigne(bool),
    CorbeilleJours(u32),
    /// 0 = jamais.
    ReverrouillageMinutes(u32),
    /// Valeur `themes` entière (préréglages et surcharges).
    Themes(serde_json::Value),
}

/// Issue de l'écriture d'une note.
#[derive(Debug)]
pub enum IssueNote {
    Enregistrement(Enregistrement),
    /// La note avait disparu : elle a été recréée avec le texte envoyé, sous un nouvel id.
    Recreee {
        id: String,
        version: VersionRapide,
    },
    Erreur(ErreurOperation),
    /// La note, protégée, avait disparu et le dossier des notes rapides ne l'est pas : la recréer
    /// l'aurait écrite en clair. Rien n'est écrit.
    ProtectionPerdue,
    /// Panique rattrapée pendant l'écriture (FR-106) : rien n'est réputé écrit.
    Panique,
}

/// Raison montrée pour une panique rattrapée.
pub const RAISON_PANIQUE: &str = "erreur interne pendant l’écriture";

/// Réponse d'échec d'une demande qui a paniqué, préparée avant de l'exécuter.
fn reponse_de_panique(demande: &Demande) -> Reponse {
    let echec = || Err(RAISON_PANIQUE.to_owned());
    match demande {
        Demande::Note { jeton, id, .. } => Reponse::Note {
            jeton: *jeton,
            id: id.clone(),
            issue: IssueNote::Panique,
        },
        #[cfg(test)]
        Demande::Paniquer { jeton, id } => Reponse::Note {
            jeton: *jeton,
            id: id.clone(),
            issue: IssueNote::Panique,
        },
        Demande::Onglets { ids, actif } => Reponse::Onglets {
            ids: ids.clone(),
            actif: actif.clone(),
            issue: echec(),
        },
        Demande::Creer => Reponse::Creee(Err(RAISON_PANIQUE.to_owned())),
        Demande::Supprimer { id } => Reponse::Supprimee {
            id: id.clone(),
            issue: Err(RAISON_PANIQUE.to_owned()),
        },
        Demande::Zoom { zoom } => Reponse::Zoom {
            zoom: *zoom,
            issue: echec(),
        },
        Demande::ListerCorbeille => Reponse::Corbeille(Err(RAISON_PANIQUE.to_owned())),
        Demande::Restaurer { id_entree } => Reponse::Restauree {
            id_entree: id_entree.clone(),
            issue: Err(RAISON_PANIQUE.to_owned()),
        },
        Demande::Vider { .. } => Reponse::Videe {
            issue: Err(RAISON_PANIQUE.to_owned()),
        },
        Demande::AnnulerIa { .. } => Reponse::AnnuleesIa {
            faites: 0,
            arret: Some(RAISON_PANIQUE.to_owned()),
        },
        Demande::Verrouiller { .. } => Reponse::Verrouillee,
        Demande::Reglage(_) => Reponse::Reglage(Err(RAISON_PANIQUE.to_owned())),
        Demande::RenommerDossierRapide { .. } => Reponse::DossierRenomme(Err(RAISON_PANIQUE.to_owned())),
        Demande::PurgerExpirees { .. } => Reponse::Purgees(Err(RAISON_PANIQUE.to_owned())),
        Demande::Expiration { id, .. } => Reponse::Expiration {
            id: id.clone(),
            issue: Err(RAISON_PANIQUE.to_owned()),
        },
        Demande::Exporter { .. } => Reponse::Exportee(Err(RAISON_PANIQUE.to_owned())),
        Demande::Coffre(operation) => Reponse::Coffre {
            genre: operation.genre(),
            issue: Err(RAISON_PANIQUE.to_owned()),
        },
        Demande::Importer { chemin, .. } => Reponse::Importee {
            chemin: chemin.clone(),
            issue: Err(RAISON_PANIQUE.to_owned()),
        },
        Demande::Vue { jeton, .. } => Reponse::Vue {
            jeton: *jeton,
            issue: Err(RAISON_PANIQUE.to_owned()),
        },
        Demande::Page(d) => Reponse::Page {
            id: d.id.clone(),
            issue: Err(ErreurOperation::Demande {
                raison: RAISON_PANIQUE.to_owned(),
            }),
        },
        Demande::Image(d) => Reponse::Image {
            page: d.page.clone(),
            issue: Err(RefusImage::Stockage(RAISON_PANIQUE.to_owned())),
        },
    }
}

/// [`executer`] sous `catch_unwind` : une panique devient une réponse d'échec (FR-106).
pub fn executer_sans_panique(magasin: &Magasin, trousseau: &Trousseau, demande: Demande) -> Reponse {
    let secours = reponse_de_panique(&demande);
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        executer(magasin, trousseau, demande)
    }))
    .unwrap_or(secours)
}

/// Une réponse du fil.
#[derive(Debug)]
pub enum Reponse {
    Note {
        jeton: u64,
        /// Id de la note au moment de la demande.
        id: String,
        issue: IssueNote,
    },
    Onglets {
        ids: Vec<String>,
        actif: Option<String>,
        issue: Result<(), String>,
    },
    Creee(Result<String, String>),
    Supprimee {
        id: String,
        /// `Ok(Some(avertissement))` : `corbeille.json` illisible a été recommencé (copie
        /// gardée), à montrer à l'utilisateur.
        issue: Result<Option<String>, String>,
    },
    /// Entrées de la corbeille, les plus récentes d'abord.
    Corbeille(Result<Vec<ResumeEntree>, String>),
    /// Ids des éléments revenus, ou la raison du refus (« Restaurez d'abord le dossier protégé
    /// d'origine », D-031).
    Restauree {
        id_entree: String,
        issue: Result<Vec<String>, String>,
    },
    /// Nombre d'entrées supprimées définitivement.
    Videe {
        issue: Result<usize, String>,
    },
    /// Annulations réussies, et la raison de l'arrêt (« Cette note a été modifiée depuis… »).
    AnnuleesIa {
        faites: usize,
        arret: Option<String>,
    },
    /// Coffre(s) refermé(s).
    Verrouillee,
    /// Réglage écrit (ou non).
    Reglage(Result<(), String>),
    /// Dossier rapide renommé (ou non).
    DossierRenomme(Result<(), String>),
    /// Éléments expirés retirés : leurs ids et le nombre de notes parmi eux.
    Purgees(Result<(Vec<String>, usize), String>),
    /// Échéance d'une note changée (ou non).
    Expiration {
        id: String,
        issue: Result<(), String>,
    },
    /// Mot de passe posé, changé ou retiré (ou la raison du refus).
    Coffre {
        genre: Genre,
        issue: Result<(), String>,
    },
    /// Fichier exporté (son nom) ou la raison de l'échec.
    Exportee(Result<String, String>),
    /// Import fait, en attente d'une stratégie, ou refusé.
    Importee {
        chemin: PathBuf,
        issue: Result<IssueImport, String>,
    },
    Zoom {
        zoom: f32,
        issue: Result<(), String>,
    },
    /// Écriture de la vue complète faite (ou la raison du refus).
    Vue {
        jeton: u64,
        issue: Result<IssueVue, String>,
    },
    /// Texte d'une page écrit, fusionné, en conflit ou refusé.
    Page {
        id: String,
        issue: Result<Enregistrement, ErreurOperation>,
    },
    /// Fichier d'image écrit (sa référence) ou refusé.
    Image {
        page: String,
        issue: Result<note36_core::modele::ImageRef, RefusImage>,
    },
}

/// Le dossier des notes rapides est-il dans un coffre ? Ce qui y est créé est alors chiffré. Dans le
/// doute (dossier ou notes illisibles) : non.
fn dossier_rapide_protege(ops: &Operations<'_>, magasin: &Magasin) -> bool {
    let (Ok(dossier), Ok(base)) = (ops.dossier_rapide(), magasin.lire()) else {
        return false;
    };
    crate::coffres_ui::deverrouillage::porteur_dans(&base, &dossier).is_some()
}

/// Exécute une demande, sur le fil qui appelle (le fil d'écriture ; directement dans les tests).
pub fn executer(magasin: &Magasin, trousseau: &Trousseau, demande: Demande) -> Reponse {
    let ops = Operations::new(magasin, trousseau);
    match demande {
        Demande::Note {
            jeton,
            id,
            affiches,
            origine,
            forcer,
            protege,
        } => {
            let issue = match ops.enregistrer_note_rapide(&id, affiches.clone(), &origine, forcer) {
                Ok(e) => IssueNote::Enregistrement(e),
                Err(ErreurOperation::Introuvable { .. })
                    if protege && !dossier_rapide_protege(&ops, magasin) =>
                {
                    IssueNote::ProtectionPerdue
                }
                Err(ErreurOperation::Introuvable { .. }) => match ops.recreer_note_rapide(affiches) {
                    Ok((id, version)) => IssueNote::Recreee { id, version },
                    Err(e) => IssueNote::Erreur(e),
                },
                Err(e) => IssueNote::Erreur(e),
            };
            Reponse::Note { jeton, id, issue }
        }
        Demande::Onglets { ids, actif } => {
            let issue = magasin
                .modifier_fichier(|c: &mut Config| {
                    c.onglets_ouverts = ids.clone();
                    c.onglet_actif = actif.clone();
                    Ok::<_, ErreurMagasin>(())
                })
                .map(|_| ())
                .map_err(|e| e.to_string());
            Reponse::Onglets { ids, actif, issue }
        }
        Demande::Creer => Reponse::Creee(ops.creer_note_rapide("").map_err(|e| e.to_string())),
        Demande::Supprimer { id } => {
            let issue = ops
                .supprimer(&id, Origine::Application)
                .map(|s| s.avertissement.map(|a| a.to_string()))
                .map_err(|e| e.to_string());
            if issue.is_ok() {
                // D-024 : `meta-pc.json` ne cite plus les éléments partis.
                if let Err(e) = crate::entretien::nettoyer_meta_pc(magasin) {
                    eprintln!("36note : nettoyage de meta-pc.json : {e}");
                }
            }
            Reponse::Supprimee { id, issue }
        }
        Demande::ListerCorbeille => Reponse::Corbeille(ops.lister_corbeille().map_err(|e| e.to_string())),
        Demande::Restaurer { id_entree } => {
            let issue = ops.restaurer(&id_entree).map_err(|e| match e {
                // Message complet en lui-même (D-031) : « Restaurez d'abord le dossier
                // protégé d'origine ».
                ErreurCorbeille::PorteurAbsent { .. } => e.to_string(),
                autre => format!("Restauration impossible : {autre}"),
            });
            if let Ok(ids) = &issue
                && let Err(e) = oublier_meta_pc(magasin, ids)
            {
                eprintln!("36note : meta-pc.json : {e}");
            }
            Reponse::Restauree { id_entree, issue }
        }
        Demande::Vider { id_entree } => {
            let issue = match &id_entree {
                Some(id) => ops.vider(id).map(|()| 1),
                None => ops.vider_tout(),
            }
            .map_err(|e| e.to_string());
            Reponse::Videe { issue }
        }
        Demande::AnnulerIa { ids } => {
            let mut faites = 0;
            let mut arret = None;
            for id in &ids {
                match ops.annuler(id) {
                    Ok(_) => faites += 1,
                    Err(e) => {
                        arret = Some(super::modifications_ia::raison_annulation(&e));
                        break;
                    }
                }
            }
            Reponse::AnnuleesIa { faites, arret }
        }
        Demande::Verrouiller { porteur } => {
            match porteur {
                Some(p) => trousseau.fermer(&p),
                None => {
                    trousseau.tout_fermer();
                }
            }
            Reponse::Verrouillee
        }
        Demande::Reglage(reglage) => {
            let issue = magasin
                .modifier_fichier(|c: &mut Config| {
                    match reglage {
                        Reglage::RetourLigne(b) => c.retour_ligne = b,
                        Reglage::CorbeilleJours(n) => c.corbeille_jours = n,
                        Reglage::ReverrouillageMinutes(n) => c.reverrouillage_minutes = n,
                        Reglage::Themes(valeur) => c.themes = valeur,
                    }
                    Ok::<_, ErreurMagasin>(())
                })
                .map(|_| ())
                .map_err(|e| e.to_string());
            Reponse::Reglage(issue)
        }
        Demande::RenommerDossierRapide { nom } => {
            Reponse::DossierRenomme(ops.renommer_dossier_rapide(&nom).map_err(|e| e.to_string()))
        }
        Demande::PurgerExpirees { maintenant } => {
            // Les notes parmi les éléments retirés, pour le bandeau (lues avant : ce fil est le
            // seul à écrire dans cette fenêtre).
            let notes: std::collections::HashSet<String> = magasin
                .lire()
                .map(|base| {
                    base.iter()
                        .filter(|i| i.est_note())
                        .map(|i| i.id.clone())
                        .collect()
                })
                .unwrap_or_default();
            let issue = ops.purger_expirees(maintenant).map(|ids| {
                let n = ids.iter().filter(|id| notes.contains(*id)).count();
                (ids, n)
            });
            Reponse::Purgees(issue.map_err(|e| e.to_string()))
        }
        Demande::Coffre(operation) => Reponse::Coffre {
            genre: operation.genre(),
            issue: super::coffre::executer_coffre(magasin, trousseau, &operation),
        },
        Demande::Exporter { cible, chemin } => Reponse::Exportee(super::echanges::exporter_vers(
            magasin, trousseau, &cible, &chemin,
        )),
        Demande::Importer { chemin, strategie } => {
            let issue = super::echanges::importer_depuis(magasin, trousseau, &chemin, strategie);
            Reponse::Importee { chemin, issue }
        }
        Demande::Expiration { id, expiration } => {
            let issue = ops.definir_expiration(&id, expiration).map_err(|e| e.to_string());
            Reponse::Expiration { id, issue }
        }
        Demande::Zoom { zoom } => {
            let issue = magasin
                .modifier_fichier(|c: &mut Config| {
                    c.zoom_rapide = Some(zoom);
                    Ok::<_, ErreurMagasin>(())
                })
                .map(|_| ())
                .map_err(|e| e.to_string());
            Reponse::Zoom { zoom, issue }
        }
        Demande::Vue { jeton, operation } => Reponse::Vue {
            jeton,
            issue: crate::vue_complete::ecriture::executer(magasin, trousseau, operation),
        },
        Demande::Page(d) => Reponse::Page {
            issue: ops.enregistrer_page(&d.id, d.blocs, &d.origine, d.forcer),
            id: d.id,
        },
        Demande::Image(d) => Reponse::Image {
            issue: d.executer(magasin.emplacement().racine()),
            page: d.page,
        },
        #[cfg(test)]
        Demande::Paniquer { .. } => panic!("panique provoquée (test de FR-106)"),
    }
}

/// Un élément restauré retrouve des métadonnées PC par défaut (D-024) : `meta-pc.json` oublie
/// ces ids ; réécrit seulement s'il les citait.
fn oublier_meta_pc(magasin: &Magasin, ids: &[String]) -> Result<usize, ErreurMagasin> {
    let mut essai = magasin.lire_fichier::<MetaPc>()?.valeur;
    if essai.oublier(ids) == 0 {
        return Ok(0);
    }
    let (retires, _) =
        magasin.modifier_fichier(|meta: &mut MetaPc| Ok::<_, ErreurMagasin>(meta.oublier(ids)))?;
    Ok(retires)
}

/// Le fil d'écriture et ses deux files (demandes, réponses).
pub struct Ecrivain {
    envoi: Option<Sender<Demande>>,
    reponses: Receiver<Reponse>,
    /// Demandes envoyées sans réponse lue.
    en_vol: usize,
    /// Tout abandonner : les demandes encore en file ne sont pas exécutées.
    abandon: Arc<AtomicBool>,
    /// Demande exécutée sur le fil quand l'envoi a échoué (fil mort) : jamais de texte perdu
    /// en silence, au pire l'écriture se fait sur le fil de l'interface.
    secours: Option<(Arc<Magasin>, Arc<Trousseau>)>,
    fil: Option<JoinHandle<()>>,
    /// Réponses produites par le secours, rendues au prochain [`Ecrivain::recevoir`].
    locales: Vec<Reponse>,
}

impl Ecrivain {
    /// Lance le fil. `reveil` est appelé après chaque réponse.
    pub fn lancer(
        magasin: Arc<Magasin>,
        trousseau: Arc<Trousseau>,
        reveil: impl Fn() + Send + 'static,
    ) -> Self {
        let (envoi, demandes) = mpsc::channel::<Demande>();
        let (retour, reponses) = mpsc::channel::<Reponse>();
        let abandon = Arc::new(AtomicBool::new(false));
        let (m, t, a) = (Arc::clone(&magasin), Arc::clone(&trousseau), Arc::clone(&abandon));
        let fil = std::thread::Builder::new()
            .name("36note-ecriture".to_owned())
            .spawn(move || {
                for demande in demandes {
                    if a.load(Ordering::Relaxed) {
                        break;
                    }
                    let reponse = executer_sans_panique(&m, &t, demande);
                    if retour.send(reponse).is_err() {
                        break;
                    }
                    reveil();
                }
            });
        let (envoi, fil) = match fil {
            Ok(fil) => (Some(envoi), Some(fil)),
            Err(erreur) => {
                eprintln!("36note : fil d'écriture non lancé ({erreur}) : écriture directe");
                (None, None)
            }
        };
        Self {
            envoi,
            reponses,
            en_vol: 0,
            abandon,
            secours: Some((magasin, trousseau)),
            fil,
            locales: Vec::new(),
        }
    }

    /// Envoie une demande ; sa réponse arrivera par [`Ecrivain::recevoir`].
    pub fn envoyer(&mut self, demande: Demande) {
        self.en_vol += 1;
        let refusee = match &self.envoi {
            Some(envoi) => envoi.send(demande).err().map(|e| e.0),
            None => Some(demande),
        };
        if let Some(demande) = refusee
            && let Some((magasin, trousseau)) = &self.secours
        {
            let reponse = executer_sans_panique(magasin, trousseau, demande);
            self.locales.push(reponse);
        }
    }

    /// Réponses arrivées depuis le dernier appel, sans attendre.
    pub fn recevoir(&mut self) -> Vec<Reponse> {
        let mut arrivees = std::mem::take(&mut self.locales);
        arrivees.extend(self.reponses.try_iter());
        self.en_vol = self.en_vol.saturating_sub(arrivees.len());
        arrivees
    }

    /// Attend au plus `delai` la prochaine réponse (tests ; jamais sur le fil de l'interface).
    #[cfg(test)]
    pub fn attendre(&mut self, delai: std::time::Duration) -> Option<Reponse> {
        if !self.locales.is_empty() {
            let r = self.locales.remove(0);
            self.en_vol = self.en_vol.saturating_sub(1);
            return Some(r);
        }
        let r = self.reponses.recv_timeout(delai).ok()?;
        self.en_vol = self.en_vol.saturating_sub(1);
        Some(r)
    }

    /// Demandes envoyées dont la réponse n'est pas encore lue.
    pub fn en_vol(&self) -> usize {
        self.en_vol
    }

    /// « Quitter sans enregistrer » : les demandes encore en file sont abandonnées et la
    /// destruction n'attend pas la fin de celle en cours.
    pub fn abandonner(&mut self) {
        self.abandon.store(true, Ordering::Relaxed);
    }
}

impl Drop for Ecrivain {
    /// Vide la file avant de rendre la main (les demandes déjà envoyées sont écrites), sauf
    /// abandon.
    fn drop(&mut self) {
        self.envoi = None;
        if let Some(fil) = self.fil.take()
            && !self.abandon.load(Ordering::Relaxed)
        {
            let _ = fil.join();
        }
    }
}
