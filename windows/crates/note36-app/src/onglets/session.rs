//! Session des notes rapides (FR-030) : les onglets ouverts sur les notes du dossier rapide
//! (FR-028), leur zone de rédaction, la liste ▾ et le suivi des changements faits ailleurs.
//!
//! - Une note supprimée ailleurs (IA, synchronisation, autre fenêtre) voit son onglet se fermer
//!   dès que la veille de `36note.json` le signale (≤ 250 ms + une image), sauf si elle avait
//!   du texte pas encore écrit (recréée, FR-039) ; une note changée ailleurs et **sans
//!   modification locale en attente** est relue, curseur gardé au plus près.
//! - Fermer un onglet envoie d'abord ce qui est en attente au fil d'écriture (FR-105) ; l'onglet
//!   se ferme à la réponse, sans toucher la note, et ses images quittent le cache (FR-037).
//!   Écriture impossible ou conflit : il reste ouvert, au premier plan.
//! - Toutes les écritures de la session (texte, onglets de `config.json`, nouvelle note) passent
//!   par le fil d'écriture ([`super::ecrivain`]) : l'interface ne prend jamais le verrou du
//!   magasin, sauf à l'ouverture de la session.
//! - Le texte affiché est le titre (`Item.title`) puis le corps (D-001) ; il s'écrit seul
//!   400 ms après la dernière frappe (FR-039, `enregistrement.rs`).
//! - Onglets rouverts au lancement (FR-031) : ordre et actif lus dans `config.json`
//!   (`ongletsOuverts`, `ongletActif`), réécrits [`DELAI_ENREGISTREMENT`] après un changement.
//!   Deux fenêtres rapides ouvertes : la dernière qui écrit l'emporte. Curseur et défilement
//!   sont gardés par onglet pendant la session (une zone de rédaction par onglet, identifiants
//!   egui propres à chaque note).

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use egui::{Id, Ui};
use note36_core::donnees_pc::Config;
use note36_core::lignes::{Document, GenreLigne};
use note36_core::magasin::Magasin;
use note36_core::modele::Item;
use note36_core::operations::{ErreurOperation, Operations, enfants_dans};
use note36_core::rapide::{VersionRapide, blocs_affiches, titre_depuis_blocs, titre_depuis_texte};
use note36_core::recherche::{self, Options};
use note36_core::trousseau::Trousseau;

use super::Onglets;
use super::barre::{self, ActionOnglet, EtatBarre, ResumeNote};
use super::coffre::EcranCoffre;
use super::corbeille::EcranCorbeille;
use super::echanges::EcranEchanges;
use super::ecrivain::{Demande, Ecrivain};
use super::enregistrement::{EnVol, etat_enregistrement};
use super::modifications_ia::{EcranModificationsIa, LectureIa, ResumeLigne, Reveil};
use super::parametres::EcranParametres;
use super::protection::{Deverrouillage, porteur_de};
use super::temporaires::EcranTemporaire;
use crate::barre_etat::{DUREE_MESSAGE, EtatNote, HISTORIQUE_EFFACE, Infos, comptes};
use crate::images::{Images, Proprietaire};
use crate::redaction::{InsertionImages, Note, Redaction};
use crate::theme::Theme;
use crate::veille::Veille;
use crate::zoom::SuiviZoom;

/// Largeur maximale de la liste des notes de l'accueil (aucun onglet ouvert), centrée.
const LARGEUR_LISTE_ACCUEIL: f32 = 420.0;

/// Délai entre un changement d'onglets et son écriture dans `config.json` (≤ 1 s demandé).
pub const DELAI_ENREGISTREMENT: Duration = Duration::from_millis(300);

/// Onglets ouverts et actif, tels que rangés dans `config.json`.
type EtatRange = (Vec<String>, Option<String>);

/// Résultats au plus dans la liste ▾ filtrée.
const RESULTATS_MAX: usize = 200;

/// Propriétaire des images d'un onglet dans le cache (FR-037) : à passer à
/// `Images::afficher` pour les images de cette note.
pub fn proprietaire_images(id_note: &str) -> Proprietaire {
    Id::new(("onglet-images", id_note))
}

/// Libellé d'une note dans la liste ▾ : son titre ; vide, la première ligne de son corps en
/// clair (note ancienne ou venue d'ailleurs, D-029).
fn libelle_de(item: &Item) -> String {
    if item.title.is_empty() {
        titre_depuis_blocs(&item.blocks)
    } else {
        item.title.clone()
    }
}

/// Contenu d'un onglet.
pub struct Contenu {
    pub redaction: Redaction,
    /// Génération du document à la dernière version chargée ou écrite : égale → rien à écrire.
    pub generation_enregistree: u64,
    /// `updatedAt` de la note à la dernière version chargée ou écrite.
    pub modifie_le: i64,
    /// Note protégée et fermée : contenu non lu (déverrouillage : FR-043).
    pub verrouille: bool,
    /// Porteur du verrou de la note, gardé quand elle disparaît de la base : son texte non écrit
    /// reste recouvert tant que ce coffre est fermé.
    pub porteur: Option<String>,
    /// Version d'où partent les modifications locales (ancêtre d'une fusion, FR-039) ;
    /// `None` si la note est verrouillée.
    pub origine: Option<VersionRapide>,
    /// Génération vue à la dernière image (une différence = une frappe).
    pub generation_vue: u64,
    /// Instant de la dernière frappe : l'écriture suit 400 ms plus tard.
    pub derniere_frappe: Option<Instant>,
    /// Dernier échec d'écriture : nouvel essai 5 s après.
    pub echec: Option<Instant>,
    /// Note changée ailleurs, différemment : version du disque, en attente du choix.
    pub conflit: Option<VersionRapide>,
    /// « Recharger » demandé pendant un conflit : la confirmation est affichée.
    pub confirmer_rechargement: bool,
    /// Écriture envoyée au fil d'écriture, sans réponse encore (FR-105).
    pub en_vol: Option<EnVol>,
    /// Écrire dès que possible, sans attendre le calme après la frappe.
    pub presse: bool,
    /// Fermeture de l'onglet demandée : il se ferme dès que son texte est écrit.
    pub fermeture: bool,
    /// Dernière écriture refusée : la note, protégée, n'existe plus et la recréer l'aurait écrite en
    /// clair.
    pub protection_perdue: bool,
    /// Mise à la corbeille demandée, dès que le texte est écrit.
    pub a_supprimer: bool,
    /// Mise à la corbeille demandée : plus aucune écriture, l'onglet se ferme à la réponse.
    pub supprimee: bool,
    /// Images collées ou déposées en préparation, à écrire (FR-136, `images_rapides`).
    pub images: InsertionImages,
}

impl Contenu {
    /// Contenu d'une note : la ligne de titre (`Item.title`) puis le corps (D-001).
    pub(super) fn depuis(item: &Item, trousseau: &Trousseau) -> Self {
        let origine = VersionRapide::de(item, trousseau);
        let verrouille = origine.is_none();
        let affiches = origine.as_ref().map_or_else(
            || blocs_affiches(&item.title, Vec::new()),
            VersionRapide::affiches,
        );
        let redaction = Redaction::new(Document::depuis_blocs(affiches));
        Self {
            generation_enregistree: redaction.edition.generation,
            generation_vue: redaction.edition.generation,
            redaction,
            modifie_le: item.updated_at,
            verrouille,
            porteur: porteur_de(item).map(str::to_owned),
            origine,
            derniere_frappe: None,
            echec: None,
            conflit: None,
            confirmer_rechargement: false,
            en_vol: None,
            presse: false,
            fermeture: false,
            protection_perdue: false,
            a_supprimer: false,
            supprimee: false,
            images: InsertionImages::default(),
        }
    }

    /// Le document a-t-il du texte pas encore écrit ?
    pub fn modifie(&self) -> bool {
        self.redaction.edition.generation != self.generation_enregistree
    }

    /// Titre vivant : première ligne du document, c'est-à-dire le titre (D-001) ; vide, la
    /// première ligne du corps sert de libellé (note ancienne ou venue d'ailleurs, D-029) ;
    /// celui de la note si elle est verrouillée.
    pub fn titre(&self, titre_note: &str) -> String {
        if self.verrouille {
            return titre_note.to_owned();
        }
        let doc = &self.redaction.edition.doc;
        let titre = titre_depuis_texte(doc.texte(0).map_or("", |(t, _)| t));
        if !titre.is_empty() {
            return titre;
        }
        match doc.texte(1) {
            Some((ligne, genre)) if genre != GenreLigne::Atomique => titre_depuis_texte(ligne),
            _ => String::new(),
        }
    }
}

/// La session des notes rapides d'une fenêtre.
pub struct SessionRapide {
    pub onglets: Onglets<Contenu>,
    pub barre: EtatBarre,
    pub trousseau: Arc<Trousseau>,
    /// Cache des images, libéré onglet par onglet.
    pub images: Images,
    /// Id du dossier rapide.
    pub dossier: String,
    /// Nom du dossier rapide (barre d'état, FR-040).
    pub nom_dossier: String,
    /// Fin de l'affichage de « Historique d'annulation remis à zéro » (FR-040).
    message_historique: Option<Instant>,
    /// Notes du dossier rapide, plus récente d'abord (liste ▾ et zone vide).
    pub liste: Vec<ResumeNote>,
    /// Requête pour laquelle `barre.resultats` vaut.
    recherche_faite: String,
    /// Dernière erreur à montrer (opération refusée).
    pub erreur: Option<String>,
    /// Raison du dernier échec d'écriture d'une note, tant qu'un onglet n'a pas pu être écrit
    /// (bandeau rouge, FR-039).
    pub echec_ecriture: Option<String>,
    /// Onglets tels qu'écrits dans `config.json` la dernière fois.
    range: EtatRange,
    /// Premier instant où les onglets ont différé de `range` (écriture en attente).
    change_depuis: Option<Instant>,
    /// Onglets envoyés au fil d'écriture, sans réponse encore.
    onglets_en_vol: Option<EtatRange>,
    /// Fil d'écriture (FR-105).
    pub(super) ecrivain: Ecrivain,
    /// Numéro de la dernière écriture de note envoyée.
    pub(super) prochain_jeton: u64,
    /// Notes des onglets fermés, la dernière à la fin (Ctrl+Maj+T).
    fermes: Vec<String>,
    /// Zoom du texte rangé dans `config.json` (lu à l'ouverture), et envoi en cours.
    pub suivi_zoom: SuiviZoom,
    /// Fenêtre « Corbeille » (FR-046).
    pub corbeille: EcranCorbeille,
    /// Fenêtre « Modifications par l'IA » (FR-047).
    pub modifications_ia: EcranModificationsIa,
    /// Journal de l'IA résumé, plus récent d'abord, tenu à jour en direct (FR-047).
    pub journal_ia: Vec<ResumeLigne>,
    pub(super) lecture_ia: LectureIa,
    pub(super) veille_journal_ia: Option<Veille>,
    /// Magasin, pour les fils de lecture.
    pub(super) magasin: Arc<Magasin>,
    /// Réveil de l'interface (fil d'écriture, lectures, veilles).
    pub(super) reveil: Reveil,
    /// Formulaire de déverrouillage d'une note protégée (FR-043).
    pub deverrouillage: Deverrouillage,
    /// Onglet actif à l'image précédente (reverrouillage `autoRelock` en le quittant).
    pub(super) onglet_precedent: Option<String>,
    /// `config.reverrouillageMinutes` (0 = jamais).
    pub reverrouillage_minutes: u32,
    /// Dernière action de l'utilisateur (reverrouillage après inactivité).
    pub(super) derniere_activite: Instant,
    /// Fenêtre « Paramètres » (FR-045).
    pub parametres: EcranParametres,
    /// `config.retourLigne` (FR-108, FR-045).
    pub retour_ligne: bool,
    /// `config.corbeilleJours`.
    pub corbeille_jours: u32,
    /// Réglages envoyés au fil d'écriture sans réponse.
    pub(super) reglages_en_vol: usize,
    /// Fenêtre « Note temporaire » (FR-044).
    pub temporaire: EcranTemporaire,
    /// Dernière purge des éléments expirés demandée (`None` : pas encore, au lancement).
    pub(super) derniere_purge: Option<Instant>,
    /// « 2 notes temporaires ont expiré », jusqu'à « OK ».
    pub(super) avis_expiration: Option<String>,
    /// Onglets que la purge en cours a empêchés d'écrire (note échue).
    pub(super) marquees_echues: Vec<String>,
    /// Import et export (FR-048).
    pub echanges: EcranEchanges,
    /// Fenêtre de protection (FR-066, commune aux deux modes : `coffres_ui`).
    pub coffre: EcranCoffre,
    /// Le dossier rapide a-t-il un mot de passe (relu par `rafraichir`) ?
    pub(super) lock_dossier: LockDossier,
}

/// Protection du dossier rapide d'après la base (l'ouverture du coffre se lit au trousseau).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum LockDossier {
    #[default]
    Aucun,
    Propre,
    Herite,
}

impl SessionRapide {
    /// Ouvre la session : retrouve ou crée le dossier rapide, rouvre les onglets rangés dans
    /// `config.json` (ids disparus ignorés) ; tout premier lancement (dossier rapide sans aucune
    /// note) : une note vide est créée et ouverte. Lance le fil d'écriture ; `reveil` est
    /// appelé à chacune de ses réponses (en pratique `Context::request_repaint`).
    #[cfg(test)]
    pub fn ouvrir(
        magasin: &Arc<Magasin>,
        reveil: impl Fn() + Send + 'static,
    ) -> Result<Self, ErreurOperation> {
        Self::ouvrir_avec(magasin, crate::coffres_ui::nouveau_trousseau(), reveil)
    }

    /// [`SessionRapide::ouvrir`] avec le trousseau unique du processus, partagé avec la vue
    /// complète (D-042).
    pub fn ouvrir_avec(
        magasin: &Arc<Magasin>,
        trousseau: Arc<Trousseau>,
        reveil: impl Fn() + Send + 'static,
    ) -> Result<Self, ErreurOperation> {
        let dossier = Operations::new(magasin, &trousseau).dossier_rapide()?;
        let reveil: Reveil = Arc::new(Mutex::new(Box::new(reveil)));
        let reveiller = |r: &Reveil| {
            let r = Arc::clone(r);
            move || {
                if let Ok(f) = r.lock() {
                    f();
                }
            }
        };
        let ecrivain = Ecrivain::lancer(Arc::clone(magasin), Arc::clone(&trousseau), reveiller(&reveil));
        let veille_journal_ia = Some(Veille::lancer(
            magasin.emplacement().journal_ia(),
            reveiller(&reveil),
        ));
        let mut session = Self {
            onglets: Onglets::default(),
            barre: EtatBarre::default(),
            trousseau,
            images: Images::nouvelles(magasin.emplacement().racine().to_owned()),
            dossier,
            nom_dossier: Config::default().nom_dossier_rapide,
            message_historique: None,
            liste: Vec::new(),
            recherche_faite: String::new(),
            erreur: None,
            echec_ecriture: None,
            range: (Vec::new(), None),
            change_depuis: None,
            onglets_en_vol: None,
            ecrivain,
            prochain_jeton: 0,
            fermes: Vec::new(),
            suivi_zoom: SuiviZoom::nouveau(1.0),
            corbeille: EcranCorbeille::default(),
            modifications_ia: EcranModificationsIa::default(),
            journal_ia: Vec::new(),
            lecture_ia: LectureIa::default(),
            veille_journal_ia,
            magasin: Arc::clone(magasin),
            reveil,
            deverrouillage: Deverrouillage::default(),
            onglet_precedent: None,
            reverrouillage_minutes: Config::default().reverrouillage_minutes,
            derniere_activite: Instant::now(),
            parametres: EcranParametres::default(),
            retour_ligne: Config::default().retour_ligne,
            corbeille_jours: Config::default().corbeille_jours,
            reglages_en_vol: 0,
            temporaire: EcranTemporaire::default(),
            derniere_purge: None,
            avis_expiration: None,
            marquees_echues: Vec::new(),
            echanges: EcranEchanges::default(),
            coffre: EcranCoffre::default(),
            lock_dossier: LockDossier::Aucun,
        };
        session.rafraichir(magasin);
        session.restaurer(magasin)?;
        session.relire_journal_ia();
        Ok(session)
    }

    /// Rouvre les onglets de `config.json`, dans l'ordre, l'actif au premier plan.
    fn restaurer(&mut self, magasin: &Magasin) -> Result<(), ErreurOperation> {
        let config = magasin.lire_fichier::<Config>()?.valeur;
        self.range = (config.onglets_ouverts.clone(), config.onglet_actif.clone());
        self.suivi_zoom = SuiviZoom::nouveau(config.zoom_rapide.unwrap_or(1.0));
        self.reverrouillage_minutes = config.reverrouillage_minutes;
        self.retour_ligne = config.retour_ligne;
        self.corbeille_jours = config.corbeille_jours;
        let base = magasin.lire()?;
        for id in &config.onglets_ouverts {
            if let Some(item) = base.iter().find(|i| &i.id == id && i.est_note()) {
                let contenu = Contenu::depuis(item, &self.trousseau);
                self.onglets
                    .ajouter_a_la_fin(id, &item.title, item.est_protege(), contenu);
            }
        }
        let actif = config
            .onglet_actif
            .as_deref()
            .and_then(|id| self.onglets.position(id))
            .unwrap_or(0);
        self.onglets.activer(actif);
        if self.onglets.is_empty() && self.liste.is_empty() {
            // Avant le premier affichage : écrite tout de suite, comme l'ouverture du dossier.
            match self.ops(magasin).creer_note_rapide("") {
                Ok(id) => {
                    self.rafraichir(magasin);
                    self.ouvrir_note(magasin, &id);
                }
                Err(e) => self.erreur = Some(e.to_string()),
            }
        }
        Ok(())
    }

    /// Onglets ouverts et actif, à ranger dans `config.json`.
    pub fn etat_range(&self) -> EtatRange {
        (self.onglets.ids(), self.onglets.id_actif().map(str::to_owned))
    }

    /// Envoie les onglets au fil d'écriture (`config.json`) [`DELAI_ENREGISTREMENT`] après leur
    /// premier changement non écrit ; sinon, demande à `ctx` de revenir à temps. Rend vrai s'il
    /// a envoyé.
    pub fn enregistrer_si_du(&mut self, maintenant: Instant, ctx: Option<&egui::Context>) -> bool {
        if !self.onglets_a_ranger() {
            self.change_depuis = None;
            return false;
        }
        let depuis = *self.change_depuis.get_or_insert(maintenant);
        let ecoule = maintenant.saturating_duration_since(depuis);
        if ecoule < DELAI_ENREGISTREMENT {
            if let Some(ctx) = ctx {
                ctx.request_repaint_after(DELAI_ENREGISTREMENT - ecoule);
            }
            return false;
        }
        self.enregistrer_maintenant()
    }

    /// Envoie tout de suite les onglets au fil d'écriture s'ils ont changé (Ctrl+S, fermeture
    /// de la fenêtre). Rien si un envoi est déjà en cours : le suivant part après sa réponse.
    /// Rend vrai s'il a envoyé.
    pub fn enregistrer_maintenant(&mut self) -> bool {
        let etat = self.etat_range();
        if etat == self.range || self.onglets_en_vol.is_some() {
            return false;
        }
        let (ids, actif) = etat.clone();
        self.onglets_en_vol = Some(etat);
        self.ecrivain.envoyer(Demande::Onglets { ids, actif });
        true
    }

    /// Les onglets diffèrent-ils de ceux rangés dans `config.json` (ou leur écriture est-elle
    /// en cours) ?
    pub fn onglets_a_ranger(&self) -> bool {
        self.onglets_en_vol.is_some() || self.etat_range() != self.range
    }

    /// Zoom du texte affiché (`redaction::zoom`) : envoyé à `config.json` une demi-seconde
    /// après son dernier changement (FR-035, mémorisé). Rend vrai s'il a envoyé.
    pub fn suivre_zoom(&mut self, zoom: f32, maintenant: Instant, ctx: Option<&egui::Context>) -> bool {
        let Some(zoom) = self.suivi_zoom.suivre(zoom, maintenant, ctx) else {
            return false;
        };
        self.ecrivain.envoyer(Demande::Zoom { zoom });
        true
    }

    /// Réponse du fil : zoom rangé (ou non : nouvel essai au prochain changement suivi).
    pub(super) fn noter_zoom(&mut self, zoom: f32, ecrit: bool) {
        self.suivi_zoom.noter(zoom, ecrit);
    }

    /// Réponse du fil : ces onglets sont rangés.
    pub(super) fn noter_onglets_ranges(&mut self, ids: Vec<String>, actif: Option<String>) {
        self.onglets_en_vol = None;
        self.range = (ids, actif);
        self.change_depuis = None;
    }

    /// Réponse du fil : écriture des onglets impossible, nouvel essai après le délai.
    pub(super) fn relancer_onglets(&mut self, maintenant: Instant) {
        self.onglets_en_vol = None;
        self.change_depuis = Some(maintenant);
    }

    fn ops<'a>(&'a self, magasin: &'a Magasin) -> Operations<'a> {
        Operations::new(magasin, &self.trousseau)
    }

    /// Ouvre une note au premier plan (ou active son onglet). Note absente : rien.
    pub fn ouvrir_note(&mut self, magasin: &Magasin, id: &str) {
        let Ok(base) = magasin.lire() else { return };
        let Some(item) = base.iter().find(|i| i.id == id && i.est_note()) else {
            return;
        };
        let trousseau = &self.trousseau;
        let index = self.onglets.ouvrir(id, &item.title, item.est_protege(), || {
            Contenu::depuis(item, trousseau)
        });
        self.onglets.tous_mut()[index].expire = item.expires_at;
    }

    /// « + » / Ctrl+N : demande au fil d'écriture une note rapide vide ; elle s'ouvre au
    /// premier plan à la réponse.
    pub fn nouvelle_note(&mut self) {
        self.ecrivain.envoyer(Demande::Creer);
    }

    /// Ferme l'onglet `index` : tout de suite si tout est écrit, sinon après l'écriture de son
    /// texte et de ses images en attente, envoyée aussitôt au fil d'écriture. La note reste, ses images quittent
    /// le cache. Conflit en attente, ou écriture impossible : l'onglet reste ouvert, au premier
    /// plan (jamais de perte).
    pub fn fermer(&mut self, index: usize) {
        let Some(onglet) = self.onglets.tous_mut().get_mut(index) else {
            return;
        };
        if !onglet.contenu.occupe() {
            self.retirer_onglet(index);
            return;
        }
        if !onglet.contenu.non_ecrit() {
            // Une image seulement : posée, elle rend l'écriture de la note due aussitôt.
            onglet.contenu.fermeture = true;
            return;
        }
        if onglet.contenu.conflit.is_some() {
            self.onglets.activer(index);
            return;
        }
        onglet.contenu.fermeture = true;
        onglet.contenu.presse = true;
        self.envoyer_onglet(index, false);
    }

    /// Ce que montre la barre d'état (FR-040) : position et comptes de la note active (pas pour
    /// une note verrouillée), dossier rapide, nombre de notes, état d'enregistrement ; un
    /// historique d'annulation remis à zéro (`Edition::historique_efface`, FR-041) est signalé
    /// [`DUREE_MESSAGE`] et le drapeau est remis à faux.
    pub fn infos_barre_etat(&mut self, maintenant: Instant) -> Infos {
        for onglet in self.onglets.tous_mut() {
            let edition = &mut onglet.contenu.redaction.edition;
            if edition.historique_efface {
                edition.historique_efface = false;
                self.message_historique = Some(maintenant + DUREE_MESSAGE);
            }
        }
        let message = self
            .message_historique
            .filter(|fin| maintenant < *fin)
            .map(|_| HISTORIQUE_EFFACE);
        if message.is_none() {
            self.message_historique = None;
        }
        let actif = self.onglets.actif();
        let position = actif.filter(|o| !o.contenu.verrouille).map(|o| {
            let e = &o.contenu.redaction.edition;
            comptes(&e.doc, e.curseur, e.ancre)
        });
        let etat = actif.map(|o| {
            let c = &o.contenu;
            if c.verrouille {
                EtatNote::Verrouillee
            } else if c.echec.is_some() {
                EtatNote::Erreur
            } else if c.en_vol.is_some() {
                EtatNote::EnCours
            } else if c.modifie() {
                EtatNote::Modifie
            } else {
                EtatNote::Enregistre
            }
        });
        Infos {
            position,
            dossier: self.nom_dossier.clone(),
            nombre: self.liste.len(),
            etat,
            message,
            ia: self
                .mention_ia(note36_core::magasin::maintenant_ms())
                .map(|(texte, _)| texte),
        }
    }

    /// Retire l'onglet `index` (la note n'est pas touchée) : ses images quittent le cache, sa
    /// note peut être rouverte par Ctrl+Maj+T.
    pub(super) fn retirer_onglet(&mut self, index: usize) {
        if let Some(onglet) = self.onglets.fermer(index) {
            self.images.liberer(proprietaire_images(&onglet.id));
            if onglet.protege {
                // Texte déchiffré mis à zéro, au mieux (FR-043, FR-066).
                super::protection::effacer_texte(onglet.contenu);
            }
            self.fermes.retain(|id| id != &onglet.id);
            self.fermes.push(onglet.id);
            const GARDES: usize = 20;
            if self.fermes.len() > GARDES {
                self.fermes.remove(0);
            }
        }
    }

    /// Y a-t-il un onglet fermé à rouvrir ?
    pub fn peut_rouvrir(&self) -> bool {
        !self.fermes.is_empty()
    }

    /// Ctrl+Maj+T : rouvre le dernier onglet fermé dont la note existe encore.
    pub fn rouvrir_ferme(&mut self, magasin: &Magasin) {
        let Ok(base) = magasin.lire() else { return };
        while let Some(id) = self.fermes.pop() {
            let id = magasin.identifiant_actuel(&id).unwrap_or(id);
            if base.iter().any(|i| i.id == id && i.est_note()) {
                self.ouvrir_note(magasin, &id);
                return;
            }
        }
    }

    /// Fichier > Supprimer la note (après confirmation) : le texte en attente est d'abord écrit,
    /// puis la note va à la corbeille avec lui ; l'onglet se ferme à la réponse. Texte impossible à
    /// écrire (conflit, échec) : la note n'est pas supprimée, il serait perdu.
    pub fn supprimer_note(&mut self, index: usize) {
        let Some(onglet) = self.onglets.tous().get(index) else {
            return;
        };
        if onglet.contenu.supprimee {
            return;
        }
        let id = onglet.id.clone();
        if onglet.contenu.conflit.is_some() {
            self.erreur = Some(
                "Note non supprimée : elle a été modifiée ailleurs, choisissez d’abord la version à garder."
                    .to_owned(),
            );
            self.onglets.activer(index);
            return;
        }
        if onglet.contenu.non_ecrit() {
            // Rappelée à la réponse (`appliquer_note`), quand tout est écrit.
            let envoye = self.envoyer_onglet(index, false);
            let contenu = &mut self.onglets.tous_mut()[index].contenu;
            if envoye || contenu.en_vol.is_some() {
                contenu.a_supprimer = true;
            } else {
                self.erreur = Some(super::enregistrement::NON_SUPPRIMEE.to_owned());
            }
            return;
        }
        self.onglets.tous_mut()[index].contenu.supprimee = true;
        self.ecrivain.envoyer(Demande::Supprimer { id });
    }

    /// Une note ou le dossier rapide réuni à son double par la synchronisation (D-066) : l'onglet
    /// reste ouvert, sous le nouvel identifiant.
    fn suivre_les_reunions(&mut self, magasin: &Magasin, base: &[Item]) {
        let nouveau = |id: &str| {
            (base.iter().all(|i| i.id != id))
                .then(|| magasin.identifiant_actuel(id))
                .flatten()
        };
        if let Some(id) = nouveau(&self.dossier) {
            self.dossier = id;
        }
        for rang in 0..self.onglets.len() {
            let Some(id) = nouveau(&self.onglets.tous()[rang].id) else {
                continue;
            };
            // Son double est déjà ouvert : l'onglet se ferme comme celui d'une note disparue.
            if self.onglets.tous().iter().all(|o| o.id != id) {
                let onglet = &mut self.onglets.tous_mut()[rang];
                self.images.liberer(proprietaire_images(&onglet.id));
                onglet.id = id;
            }
        }
    }

    /// Relit le magasin : liste ▾, onglets des notes disparues fermés, notes changées ailleurs
    /// relues si elles n'ont pas été modifiées ici. À appeler quand `36note.json` a changé.
    pub fn rafraichir(&mut self, magasin: &Magasin) {
        let Ok(base) = magasin.lire() else { return };
        // Mot de passe changé ailleurs : la clé gardée n'ouvre plus rien, la note se referme.
        if !self.trousseau.fermer_perimes(&base).is_empty() {
            self.noter_verrouillage(magasin);
        }
        self.suivre_les_reunions(magasin, &base);
        let mut liste: Vec<ResumeNote> = enfants_dans(&base, Some(&self.dossier))
            .into_iter()
            .filter(|i| i.est_note())
            .map(|i| ResumeNote {
                id: i.id.clone(),
                titre: libelle_de(i),
                modifie_le: i.updated_at,
                protege: i.est_protege(),
            })
            .collect();
        liste.sort_by(|a, b| b.modifie_le.cmp(&a.modifie_le).then_with(|| a.id.cmp(&b.id)));
        self.liste = liste;
        if let Some(dossier) = base.iter().find(|i| i.id == self.dossier) {
            self.nom_dossier = dossier.title.clone();
            self.lock_dossier = if dossier.est_protege() && dossier.lock.is_some() {
                LockDossier::Propre
            } else if dossier.est_protege() {
                LockDossier::Herite
            } else {
                LockDossier::Aucun
            };
        }
        let trouver = |id: &str| base.iter().find(|i| i.id == id && i.est_note());
        // Une note disparue dont le texte n'est pas écrit garde son onglet : son écriture part
        // tout de suite et le fil d'écriture la recrée (FR-039).
        let mut a_recreer = Vec::new();
        for onglet in self.onglets.tous_mut() {
            if trouver(&onglet.id).is_none() && onglet.contenu.non_ecrit() {
                onglet.contenu.presse = true;
                a_recreer.push((onglet.id.clone(), (onglet.titre.clone(), onglet.protege)));
            }
        }
        let fermes = self.onglets.accorder(|id| {
            trouver(id).map(|i| (libelle_de(i), i.est_protege())).or_else(|| {
                a_recreer
                    .iter()
                    .find(|(a, _)| a == id)
                    .map(|(_, garde)| garde.clone())
            })
        });
        for onglet in fermes {
            self.images.liberer(proprietaire_images(&onglet.id));
        }
        for onglet in self.onglets.tous_mut() {
            if let Some(item) = trouver(&onglet.id) {
                onglet.expire = item.expires_at;
                onglet.contenu.porteur = porteur_de(item).map(str::to_owned);
                // Sans attendre l'affichage : un onglet en arrière-plan dont la note vient d'être
                // protégée est remplacé plus bas, son historique en clair ne doit pas rester.
                onglet.contenu.redaction.signaler_note_protegee(onglet.protege);
            }
        }
        for onglet in self.onglets.tous_mut() {
            if let Some(item) = trouver(&onglet.id)
                && item.updated_at != onglet.contenu.modifie_le
                && !onglet.contenu.modifie()
            {
                // Sans texte local en attente : relue, curseur gardé (FR-039). Avec, la
                // prochaine écriture fusionne ou signale le conflit.
                match VersionRapide::de(item, &self.trousseau) {
                    Some(version) if !onglet.contenu.verrouille => onglet.contenu.recharger(version),
                    _ => onglet.contenu = Contenu::depuis(item, &self.trousseau),
                }
            }
        }
        self.recherche_faite.clear();
        self.barre.resultats = None;
        self.chercher(&base);
    }

    /// Met à jour les résultats de la liste ▾ si la requête a changé (recherche FR-012 limitée
    /// au dossier rapide).
    fn chercher(&mut self, base: &[Item]) {
        if self.barre.recherche == self.recherche_faite {
            return;
        }
        self.recherche_faite = self.barre.recherche.clone();
        let options = Options {
            dans: Some(self.dossier.clone()),
            limite: RESULTATS_MAX,
        };
        self.barre.resultats = recherche::rechercher(base, &self.trousseau, &self.barre.recherche, &options)
            .ok()
            .map(|r| r.into_iter().map(|r| r.id).collect());
    }

    /// Dessine les onglets dans la zone centrale de la barre de titre et applique les actions.
    pub fn afficher_onglets(&mut self, ui: &mut Ui, magasin: &Magasin, theme: &Theme) {
        // « Rechercher « … » dans toutes les notes » du menu clic droit (FR-137) : la liste ▾.
        if let Some(requete) = crate::redaction::menu_contextuel::prendre_recherche_partout(ui.ctx()) {
            self.barre.liste_ouverte = true;
            self.barre.recherche = requete;
        }
        for onglet in self.onglets.tous_mut() {
            onglet.titre = onglet.contenu.titre(&onglet.titre);
        }
        let onglets = &self.onglets;
        let etat = |id: &str| etat_enregistrement(onglets, id);
        let actions = barre::afficher(
            ui,
            self.onglets.tous(),
            self.onglets.index_actif(),
            &self.liste,
            &mut self.barre,
            theme,
            &etat,
        );
        if self.barre.recherche != self.recherche_faite
            && let Ok(base) = magasin.lire()
        {
            self.chercher(&base);
        }
        for action in actions {
            match action {
                ActionOnglet::Activer(i) => self.onglets.activer(i),
                ActionOnglet::Fermer(i) => self.fermer(i),
                ActionOnglet::Nouvelle => self.nouvelle_note(),
                ActionOnglet::Deplacer { de, vers } => self.onglets.deplacer(de, vers),
                ActionOnglet::Ouvrir(id) => self.ouvrir_note(magasin, &id),
            }
        }
    }

    /// Zone d'édition : la note active, ou, sans onglet, « Nouvelle note (Ctrl+N) » et la liste
    /// des notes rapides (aucune note vide n'est créée d'office).
    pub fn afficher_contenu(&mut self, ui: &mut Ui, magasin: &Magasin, theme: &Theme) {
        self.afficher_bandeaux(ui, theme);
        // D-048 : une note reverrouillée avec du texte non écrit est recouverte elle aussi.
        if self
            .onglets
            .actif()
            .is_some_and(|o| o.contenu.verrouille || (o.protege && self.recouverte(magasin, o)))
        {
            // Cadenas, porteur du verrou et mot de passe (FR-043).
            self.afficher_deverrouillage(ui, magasin, theme);
            return;
        }
        if let Some(onglet) = self.onglets.actif_mut() {
            // Identifiants egui propres à la note : défilement et focus gardés par onglet.
            // Images et bandeau « vue complète » de la note : FR-038.
            // Images collées, déposées, copiées (FR-136) : autour de la zone.
            let contenu = &mut onglet.contenu;
            // « Enregistrer l'image sous… » d'une note protégée prévient (revue de FR-137).
            contenu.redaction.signaler_note_protegee(onglet.protege);
            let note = Note {
                id: onglet.id.as_str(),
                images: &mut self.images,
                proprietaire: proprietaire_images(&onglet.id),
                dossier: magasin.emplacement().racine(),
            };
            ui.push_id(("onglet", onglet.id.as_str()), |ui| {
                super::images_rapides::afficher(contenu, ui, theme, note)
            });
            return;
        }
        let mut ouvrir = None;
        let mut nouvelle = false;
        ui.vertical_centered(|ui| {
            ui.add_space(48.0);
            if ui
                .add(egui::Button::new(
                    egui::RichText::new("Nouvelle note (Ctrl+N)")
                        .color(theme.accent)
                        .size(15.0),
                ))
                .clicked()
            {
                nouvelle = true;
            }
            ui.add_space(16.0);
            if !self.liste.is_empty() {
                ui.colored_label(theme.texte_secondaire, "Notes rapides");
                ui.add_space(4.0);
            }
            // La zone de défilement se place à gauche de la place qu'on lui donne, même dans
            // une mise en page centrée (FR-129) : on lui donne donc une bande centrée.
            let largeur = ui.available_width().min(LARGEUR_LISTE_ACCUEIL);
            let bande = egui::Rect::from_min_size(
                egui::pos2(ui.max_rect().center().x - largeur / 2.0, ui.cursor().top()),
                egui::vec2(largeur, ui.available_height()),
            );
            let regles = egui::UiBuilder::new()
                .max_rect(bande)
                .layout(egui::Layout::top_down(egui::Align::Center));
            ui.scope_builder(regles, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    for note in &self.liste {
                        let (titre, italique) = barre::libelle(&note.titre, note.protege);
                        let mut texte =
                            egui::RichText::new(format!("{titre} — {}", barre::date_courte(note.modifie_le)))
                                .color(theme.texte);
                        if italique {
                            texte = texte.italics();
                        }
                        if ui
                            .add(egui::Label::new(texte).truncate().sense(egui::Sense::click()))
                            .clicked()
                        {
                            ouvrir = Some(note.id.clone());
                        }
                    }
                })
            });
        });
        if nouvelle {
            self.nouvelle_note();
        } else if let Some(id) = ouvrir {
            self.ouvrir_note(magasin, &id);
        }
    }
}
