//! Application eframe : fenêtre unique qui affiche la vue complète ou les notes rapides.

use std::sync::Arc;
use std::time::{Duration, Instant};

use eframe::NativeOptions;
use egui::{
    Align, Id, Key, LayerId, Layout, Order, RichText, Stroke, StrokeKind, ViewportBuilder, ViewportCommand,
    ViewportId,
};

use note36_core::lignes::Document;
use note36_core::magasin::{Emplacement, Magasin};

use crate::barre_etat;
use crate::barre_outils_rapide;
use crate::barre_titre::{self, Action};
use crate::bordures::{self, Redimensionnement};
use crate::dossier_notes::{self, DossierNotes};
use crate::entretien::Entretien;
use crate::etat::Etat;
use crate::fermeture::{self, Choix, Decision, Fermeture};
use crate::geometrie::{self, CLE_FENETRE, Geometrie};
use crate::icone_fenetre;
use crate::menus::{self, Commande};
use crate::mode::{Mode, TAILLE_MINIMALE};
use crate::nouveautes::{self, EcranNouveautes};
use crate::onglets::ecrivain::Reglage;
use crate::onglets::parametres::ActionParametres;
use crate::onglets::session::SessionRapide;
use crate::redaction::{self, Redaction};
use crate::reglage_couleurs::{self, EcranCouleurs};
use crate::synchro::sources::Synchronisation;
use crate::theme::{self, ReglagesThemes, Theme, Themes};
use crate::veille::Veille;
use crate::vue_complete::{SortieBarre, VueComplete};

/// Après un échec d'ouverture des notes rapides, délai avant le nouvel essai.
const NOUVEL_ESSAI_RAPIDE: Duration = Duration::from_secs(5);

/// Identifiant d'application transmis à eframe (dossier de stockage par défaut).
pub const ID_APPLICATION: &str = "36Note";

/// Réglages de lancement venant de l'environnement.
#[derive(Clone, Debug, Default)]
pub struct Lancement {
    /// Dossier des données (`None` : introuvable, aucune mémorisation de la fenêtre).
    pub emplacement: Option<Emplacement>,
    /// Fermeture automatique (tests).
    pub fermer_apres: Option<Duration>,
    /// Écrire sur la sortie d'erreur le temps jusqu'à la première image.
    pub mesure: bool,
    /// Dossier des notes au lancement : origine, alerte du repère, bilan d'un changement
    /// (FR-124).
    pub dossier: dossier_notes::Demarrage,
    /// Changement de dossier prêt et relance, lus par `main` après la fermeture (FR-124).
    pub suite: dossier_notes::Suite,
}

/// Options de la fenêtre native pour un lancement dans `mode`.
pub fn options_natives(mode: Mode, dossier: Option<&std::path::Path>) -> NativeOptions {
    let fichier = dossier.map(|d| geometrie::fichier_interface(d, mode));
    // Première ouverture (rien de mémorisé) : fenêtre centrée sur l'écran principal.
    let deja_placee = fichier.as_deref().and_then(geometrie::lire_fichier).is_some();
    let viewport = ViewportBuilder::default()
        .with_title(mode.titre_fenetre())
        .with_icon(icone_fenetre::pour(mode))
        .with_app_id(ID_APPLICATION)
        .with_inner_size(mode.taille_initiale())
        .with_min_inner_size(TAILLE_MINIMALE)
        // Sans cadre système : la barre de titre est dessinée par l'application (FR-019).
        .with_decorations(false)
        .with_resizable(true);
    NativeOptions {
        viewport,
        // La géométrie est écrite par l'application elle-même, par mode (voir `geometrie`).
        persist_window: false,
        persistence_path: fichier,
        centered: !deja_placee,
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    }
}

/// L'application 36Note.
pub struct Note36App {
    etat: Etat,
    lancement: Lancement,
    /// Mode dont le titre a été envoyé à la fenêtre.
    titre_affiche: Mode,
    debut: Instant,
    premiere_image: bool,
    redimensionnement: Redimensionnement,
    /// Magasin des données (`None` : dossier introuvable ou illisible ; thème par défaut).
    /// Partagé avec le fil d'écriture des notes rapides (FR-105).
    magasin: Option<Arc<Magasin>>,
    /// Thèmes rangés dans `config.json` (ou en cours d'édition dans l'écran « Couleurs »).
    reglages: ReglagesThemes,
    themes: Themes,
    /// Écran « Couleurs » (FR-090).
    couleurs: EcranCouleurs,
    /// Veille de `config.json` : un thème changé par l'autre fenêtre s'applique ici.
    veille_config: Option<Veille>,
    /// Fenêtre « Nouveautés » (FR-023).
    nouveautes: EcranNouveautes,
    /// Sources et écran de synchronisation (FR-084, FR-085).
    synchronisation: Synchronisation,
    /// Zone de rédaction des notes rapides (FR-032). Note en mémoire en attendant l'ouverture
    /// et l'enregistrement des notes (FR-028, FR-039).
    redaction: Redaction,
    /// Onglets des notes rapides (FR-030), ouverts à la première vue rapide ; sans magasin, la
    /// zone de rédaction en mémoire ci-dessus sert de repli.
    rapide: Option<SessionRapide>,
    /// Après un échec d'ouverture des notes rapides : pas de nouvel essai avant cet instant.
    essai_rapide: Option<Instant>,
    /// Vue complète (M3 : FR-053 à FR-055), ouverte à sa première image ; sans magasin, la
    /// page « en construction » sert de repli.
    vue_complete: Option<VueComplete>,
    /// Trousseau unique du processus, partagé par les deux modes (D-042).
    trousseau: Arc<note36_core::trousseau::Trousseau>,
    /// Coffres ouverts à l'image précédente : un coffre refermé par un mode l'est aussi dans
    /// l'autre.
    coffres_ouverts: std::collections::BTreeSet<String>,
    /// Veille de `36note.json` : notes supprimées ou renommées ailleurs (FR-030).
    veille_donnees: Option<Veille>,
    /// Purge de la corbeille et nettoyage de `meta-pc.json`, au démarrage puis chaque jour
    /// (D-024).
    entretien: Option<Entretien>,
    /// Fermeture demandée, en attente des écritures (FR-105).
    fermeture: Option<Fermeture>,
    /// « Fermer sans enregistrer » confirmé : la prochaine demande de fermeture passe.
    quitter_sans_enregistrer: bool,
    /// « Supprimer la note… » en attente de confirmation : id et titre de la note.
    suppression: Option<(String, String)>,
    /// Fichier > « Dossier des notes… » et fenêtres du lancement (FR-124, D-051).
    dossier_notes: DossierNotes,
}

impl Note36App {
    /// Crée l'application ; `debut` est l'instant du démarrage du processus.
    pub fn new(cc: &eframe::CreationContext<'_>, mode: Mode, lancement: Lancement, debut: Instant) -> Self {
        // Magasin ouvert avec la présence du processus dans le dossier (FR-124).
        let mut dossier_notes = DossierNotes::new(lancement.dossier.clone(), lancement.suite.clone());
        let magasin = dossier_notes
            .ouvrir_magasin(lancement.emplacement.clone())
            .map(Arc::new);
        // Polices de secours du système, lues à la demande (FR-135, D-060), puis polices de la
        // zone de rédaction : Consolas du système, sinon Hack (D-027).
        crate::polices_secours::installer(&cc.egui_ctx);
        crate::polices_secours::mesurer(lancement.mesure);
        redaction::installer_polices(&cc.egui_ctx);
        // Boîtes de dialogue rattachées à la fenêtre (FR-093).
        crate::dialogues::noter_fenetre(cc);
        // Ctrl+± zoome le texte des notes (zone de rédaction), jamais toute l'interface (FR-035).
        cc.egui_ctx.options_mut(|o| o.zoom_with_keyboard = false);
        // D-024 : avant le premier affichage, dans les deux modes.
        let entretien = magasin
            .as_ref()
            .map(|m| Entretien::au_demarrage(m, Instant::now()).0);
        let reglages = lire_themes(magasin.as_deref());
        let (themes, messages) = Themes::depuis(&reglages);
        signaler(&messages);
        let veille_config = magasin.as_ref().map(|m| {
            let ctx = cc.egui_ctx.clone();
            Veille::lancer(m.emplacement().config(), move || ctx.request_repaint())
        });
        let veille_donnees = magasin.as_ref().map(|m| {
            let ctx = cc.egui_ctx.clone();
            Veille::lancer(m.emplacement().donnees(), move || ctx.request_repaint())
        });
        let nouveautes = nouveautes::au_demarrage(magasin.as_deref());
        let mut etat = Etat::new(mode);
        if let Some(texte) = cc.storage.and_then(|s| s.get_string(CLE_FENETRE))
            && let Some(g) = Geometrie::depuis_ron(&texte)
        {
            etat.geometries.fixer(mode, g);
        }
        // Géométrie de l'autre vue, pour qu'une bascule la retrouve (D-017).
        if let Some(e) = &lancement.emplacement
            && let Some(g) = geometrie::lire_fichier(&geometrie::fichier_interface(e.racine(), mode.autre()))
        {
            etat.geometries.fixer_relue(mode.autre(), g);
        }
        Note36App {
            etat,
            lancement,
            titre_affiche: mode,
            debut,
            premiere_image: false,
            redimensionnement: Redimensionnement::default(),
            magasin,
            reglages,
            themes,
            couleurs: EcranCouleurs::default(),
            veille_config,
            nouveautes,
            // Version portable : secrets en mémoire, jamais dans le Gestionnaire d'identification
            // (FR-131).
            synchronisation: Synchronisation::new(crate::portable::secrets(crate::portable::ACTIF)),
            redaction: Redaction::new(Document::depuis_blocs(Vec::new())),
            rapide: None,
            essai_rapide: None,
            vue_complete: None,
            trousseau: crate::coffres_ui::nouveau_trousseau(),
            coffres_ouverts: std::collections::BTreeSet::new(),
            veille_donnees,
            entretien,
            fermeture: None,
            quitter_sans_enregistrer: false,
            suppression: None,
            dossier_notes,
        }
    }

    /// Ouvre la session des notes rapides à la première vue rapide, et la relit quand
    /// `36note.json` a changé.
    fn suivre_notes_rapides(&mut self, ctx: &egui::Context) {
        let Some(magasin) = &self.magasin else { return };
        let change = self.veille_donnees.as_ref().is_some_and(Veille::a_change);
        match &mut self.rapide {
            Some(session) if change => session.rafraichir(magasin),
            Some(_) => {}
            None if self.etat.mode() == Mode::Rapide => {
                // Un essai peut attendre le verrou plusieurs secondes : pas à chaque image.
                let maintenant = Instant::now();
                if let Some(essai) = self.essai_rapide.filter(|e| *e > maintenant) {
                    ctx.request_repaint_after(essai - maintenant);
                    return;
                }
                match SessionRapide::ouvrir_avec(magasin, Arc::clone(&self.trousseau), {
                    let ctx = ctx.clone();
                    move || ctx.request_repaint()
                }) {
                    Ok(session) => {
                        // Zoom du texte et retour à la ligne mémorisés (FR-035, FR-108, FR-045).
                        // Vue complète déjà ouverte : son zoom (peut-être pas encore écrit)
                        // reste, et la session l'écrira s'il diffère du zoom rangé (FR-123).
                        if self.vue_complete.is_none() {
                            redaction::definir_zoom(ctx, session.suivi_zoom.range);
                        }
                        redaction::definir_retour_ligne(ctx, session.retour_ligne);
                        self.rapide = Some(session);
                    }
                    Err(erreur) => {
                        eprintln!("36note : notes rapides : {erreur}");
                        self.essai_rapide = Some(Instant::now() + NOUVEL_ESSAI_RAPIDE);
                        ctx.request_repaint_after(NOUVEL_ESSAI_RAPIDE);
                    }
                }
            }
            None => {}
        }
    }

    /// Envoie sans attendre au fil d'écriture le texte des notes rapides en attente (bascule de
    /// mode, fermeture) ; ne bloque jamais (FR-105).
    fn enregistrer_notes_maintenant(&mut self) {
        if let Some(session) = &mut self.rapide {
            session.tout_enregistrer();
        }
        if let Some(vue) = &mut self.vue_complete {
            vue.tout_enregistrer();
        }
    }

    /// `(en_attente, bloquee)` des écritures des deux modes (`fermeture::combiner`).
    fn etat_des_ecritures(&self) -> (bool, bool) {
        let rapide = self.rapide.as_ref().map(|s| (s.en_attente(), s.bloquee()));
        let vue = self.vue_complete.as_ref().map(|v| (v.en_attente(), v.bloquee()));
        fermeture::combiner(&[rapide.unwrap_or_default(), vue.unwrap_or_default()])
    }

    /// Fichier > Verrouiller tout, dans les deux modes (chacun après ses écritures).
    fn verrouiller_tout(&mut self) {
        if let Some(s) = &mut self.rapide {
            s.verrouiller(None);
        }
        if let Some(v) = &mut self.vue_complete {
            v.verrouiller(None);
        }
    }

    /// Un coffre refermé par un mode (inactivité, `autoRelock`, Verrouiller tout) : l'autre
    /// mode reverrouille aussi ce qu'il montre.
    fn suivre_coffres(&mut self) {
        let ouverts = self.trousseau.ids_ouverts();
        if ouverts.is_subset(&self.coffres_ouverts) && ouverts.len() < self.coffres_ouverts.len() {
            if let (Some(s), Some(m)) = (&mut self.rapide, &self.magasin) {
                s.noter_verrouillage(m);
            }
            if let Some(v) = &mut self.vue_complete {
                v.noter_verrouillage();
            }
        }
        self.coffres_ouverts = ouverts;
    }

    /// Demande de fermeture (croix, Alt+F4, Ctrl+Q) : tout est envoyé à l'écriture ; s'il reste
    /// du texte non écrit, la fermeture est annulée et attend (voir `fermeture`).
    fn demande_de_fermeture(&mut self, ctx: &egui::Context) {
        if self.quitter_sans_enregistrer {
            return;
        }
        if let Some(vue) = &mut self.vue_complete {
            vue.valider_titre();
        }
        self.enregistrer_notes_maintenant();
        if self.etat_des_ecritures().0 {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.fermeture
                .get_or_insert_with(|| Fermeture::new(Instant::now()));
        }
    }

    /// Fermeture en attente : se ferme dès que tout est écrit ; sinon, après la borne ou dès
    /// qu'attendre ne sert à rien, montre l'onglet concerné et demande quoi faire.
    fn suivre_fermeture(&mut self, ctx: &egui::Context, theme: &Theme) {
        if self.fermeture.is_none() || (self.rapide.is_none() && self.vue_complete.is_none()) {
            self.fermeture = None;
            return;
        }
        let maintenant = Instant::now();
        let (en_attente, bloquee) = self.etat_des_ecritures();
        let Some(f) = &mut self.fermeture else { return };
        match fermeture::decider(en_attente, bloquee, f.ecoule(maintenant)) {
            Decision::Fermer => {
                self.fermeture = None;
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
            Decision::Attendre => {
                // Ce qui a répondu entre-temps et reste à écrire repart aussitôt.
                self.enregistrer_notes_maintenant();
                ctx.request_repaint_after(Duration::from_millis(100));
            }
            Decision::Demander => {
                let premiere = !f.demandee;
                f.demandee = true;
                let (mut notes, mut raison) = (Vec::new(), None);
                if let Some(session) = &mut self.rapide {
                    if premiere && session.en_attente() {
                        session.montrer_non_ecrite();
                    }
                    notes.extend(session.non_ecrites());
                    raison = session.echec_ecriture.clone();
                }
                if let Some(vue) = &mut self.vue_complete {
                    if premiere && vue.en_attente() {
                        vue.montrer_non_ecrite();
                    }
                    notes.extend(vue.non_ecrites());
                }
                let Some(f) = &mut self.fermeture else { return };
                match f.afficher(ctx, theme, &notes, raison.as_deref()) {
                    Some(Choix::Reessayer) => {
                        f.repartir(maintenant);
                        self.enregistrer_notes_maintenant();
                    }
                    Some(Choix::Abandonner) => {
                        if let Some(session) = &mut self.rapide {
                            session.abandonner_ecritures();
                        }
                        if let Some(vue) = &mut self.vue_complete {
                            vue.abandonner_ecritures();
                        }
                        self.quitter_sans_enregistrer = true;
                        self.fermeture = None;
                        ctx.send_viewport_cmd(ViewportCommand::Close);
                    }
                    Some(Choix::Annuler) => self.fermeture = None,
                    None => ctx.request_repaint_after(Duration::from_millis(250)),
                }
            }
        }
    }

    /// Fenêtres du dossier des notes (FR-124) : écritures envoyées avant une copie, fermeture
    /// pour le redémarrage.
    fn suivre_dossier_notes(&mut self, ctx: &egui::Context, theme: &Theme) {
        let ecritures = self.etat_des_ecritures();
        let demandes = self
            .dossier_notes
            .afficher(ctx, theme, self.magasin.as_ref(), ecritures);
        if demandes.enregistrer {
            self.enregistrer_notes_maintenant();
        }
        if demandes.sans_attendre {
            // Tout était écrit avant la copie ; ce qui serait venu depuis irait dans l'ancien
            // dossier : abandonné.
            if let Some(session) = &mut self.rapide {
                session.abandonner_ecritures();
            }
            if let Some(vue) = &mut self.vue_complete {
                vue.abandonner_ecritures();
            }
            self.quitter_sans_enregistrer = true;
            self.fermeture = None;
        }
        if demandes.fermer {
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
    }

    /// Ouvre la fenêtre « Nouveautés » sur toutes les versions (menus Affichage / Aide, FR-035
    /// et FR-053).
    // Menu Affichage (FR-035) ; menu Aide de la vue complète : FR-053.
    pub fn afficher_nouveautes(&mut self) {
        self.nouveautes.tout_afficher();
    }

    /// Bascule vers l'autre vue (texte en attente envoyé d'abord à l'écriture).
    fn basculer(&mut self, ctx: &egui::Context, agrandie: bool, pixels_par_point: f32) {
        self.enregistrer_notes_maintenant();
        let cible = self.etat.basculer(Instant::now());
        for commande in geometrie::commandes_vers(&cible, agrandie, pixels_par_point) {
            ctx.send_viewport_cmd(commande);
        }
    }

    /// Une commande de l'application est-elle possible maintenant (menus, FR-035) ?
    fn commande_possible(&self, commande: Commande) -> bool {
        let session = self.rapide.as_ref();
        let onglet_actif = session
            .and_then(|s| s.onglets.actif())
            .is_some_and(|o| !o.contenu.supprimee);
        match commande {
            Commande::NouvelleNote
            | Commande::Enregistrer
            | Commande::Corbeille
            | Commande::ModificationsIa
            | Commande::Importer
            | Commande::Exporter => session.is_some(),
            Commande::FermerOnglet | Commande::SupprimerNote | Commande::NoteTemporaire => onglet_actif,
            Commande::RouvrirOnglet => session.is_some_and(|s| s.peut_rouvrir()),
            Commande::VerrouillerTout => !self.trousseau.ids_ouverts().is_empty(),
            _ => true,
        }
    }

    /// Exécute une commande des menus ou du clavier (FR-035). Ctrl+S, Ctrl+W et Ctrl+Q passent
    /// par l'écriture de ce qui est en attente (`tout_enregistrer`, directement ou par la
    /// fermeture).
    fn executer(&mut self, ctx: &egui::Context, commande: Commande, agrandie: bool, pixels_par_point: f32) {
        if !self.commande_possible(commande) {
            return;
        }
        match commande {
            Commande::NouvelleNote => {
                if let Some(s) = &mut self.rapide {
                    s.nouvelle_note();
                }
            }
            Commande::FermerOnglet => {
                if let Some(s) = &mut self.rapide
                    && let Some(i) = s.onglets.index_actif()
                {
                    s.fermer(i);
                }
            }
            Commande::RouvrirOnglet => {
                if let (Some(s), Some(m)) = (&mut self.rapide, &self.magasin) {
                    s.rouvrir_ferme(m);
                }
            }
            Commande::Enregistrer => self.enregistrer_notes_maintenant(),
            Commande::Importer => {
                if let Some(s) = &mut self.rapide {
                    s.lancer_import();
                }
            }
            Commande::Exporter => {
                if let Some(s) = &mut self.rapide {
                    s.ouvrir_export();
                }
            }
            Commande::NoteTemporaire => {
                if let Some(s) = &mut self.rapide {
                    s.ouvrir_note_temporaire(note36_core::magasin::maintenant_ms());
                }
            }
            Commande::VerrouillerTout => self.verrouiller_tout(),
            Commande::Corbeille => {
                if let (Some(s), Some(m)) = (&mut self.rapide, &self.magasin) {
                    let ctx = ctx.clone();
                    s.ouvrir_corbeille(m, move || ctx.request_repaint());
                }
            }
            Commande::SupprimerNote => {
                if let Some(o) = self.rapide.as_ref().and_then(|s| s.onglets.actif()) {
                    let titre = crate::onglets::barre::libelle(&o.contenu.titre(&o.titre), o.protege).0;
                    self.suppression = Some((o.id.clone(), titre));
                }
            }
            Commande::OuvrirVueComplete | Commande::VueComplete => {
                if self.etat.mode() == Mode::Rapide {
                    self.basculer(ctx, agrandie, pixels_par_point);
                }
            }
            Commande::Quitter => ctx.send_viewport_cmd(ViewportCommand::Close),
            Commande::Couleurs => self.ouvrir_couleurs(),
            Commande::Nouveautes => self.afficher_nouveautes(),
            Commande::ModificationsIa => {
                if let Some(s) = &mut self.rapide {
                    s.ouvrir_modifications_ia(None);
                }
            }
            Commande::DossierNotes => self.dossier_notes.ouvrir(),
            Commande::Synchroniser => {
                if let Some(magasin) = &self.magasin {
                    self.synchronisation.ouvrir(std::sync::Arc::clone(magasin), ctx);
                }
            }
            Commande::OngletSuivant => {
                if let Some(s) = &mut self.rapide {
                    s.onglets.suivant();
                }
            }
            Commande::OngletPrecedent => {
                if let Some(s) = &mut self.rapide {
                    s.onglets.precedent();
                }
            }
            // Fiches pas encore livrées (grisées) ou commandes de la zone de rédaction.
            _ => {}
        }
    }

    /// Confirmation de « Supprimer la note… » : la note va à la corbeille.
    fn confirmer_suppression(&mut self, ctx: &egui::Context, theme: &Theme) {
        let Some((id, titre)) = self.suppression.clone() else {
            return;
        };
        let (mut oui, mut non) = (false, false);
        egui::Modal::new(Id::new("confirmer-suppression-note")).show(ctx, |ui| {
            ui.set_max_width(400.0);
            ui.label(
                RichText::new(format!("Supprimer « {titre} » ?"))
                    .strong()
                    .color(theme.texte),
            );
            ui.label(RichText::new("La note ira dans la corbeille.").color(theme.texte_secondaire));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                oui = ui.button("Supprimer").clicked();
                non = ui.button("Annuler").clicked();
            });
        });
        if oui {
            if let Some(s) = &mut self.rapide
                && let Some(i) = s.onglets.position(&id)
            {
                s.supprimer_note(i);
            }
            self.suppression = None;
        } else if non || ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.suppression = None;
        }
    }

    /// Dessine la fenêtre « Nouveautés » ; à sa fermeture, note la version comme vue.
    fn afficher_nouveautes_si_ouvertes(&mut self, ctx: &egui::Context, theme: &Theme) {
        if self.nouveautes.afficher(ctx, theme)
            && let Some(magasin) = &self.magasin
            && let Err(erreur) = nouveautes::noter_vue(magasin)
        {
            eprintln!("36note : nouveautés : {erreur}");
        }
    }

    /// Relit les thèmes si `config.json` a changé (autre fenêtre, écran de réglage).
    fn suivre_config(&mut self, ctx: &egui::Context) {
        let en_attente = self
            .rapide
            .as_ref()
            .is_some_and(SessionRapide::reglages_en_attente);
        if config_a_relire(en_attente, self.veille_config.as_ref()) {
            // Sans attendre le verrou (l'écran se figerait) ; illisible pour l'instant : les
            // réglages montrés restent.
            let Some(config) = self
                .magasin
                .as_ref()
                .and_then(|m| m.lire_fichier_sans_attendre::<note36_core::donnees_pc::Config>())
            else {
                return;
            };
            if let Some(session) = &mut self.rapide {
                session.relire_reglages(&config);
                redaction::definir_retour_ligne(ctx, session.retour_ligne);
            }
            if let Some(vue) = &mut self.vue_complete {
                vue.relire_reglages(&config);
            }
            let (relus, messages) = ReglagesThemes::depuis_valeur(&config.themes);
            signaler(&messages);
            if self.couleurs.est_ouvert() {
                // Un changement fait dans l'écran et pas encore écrit l'emporte.
                self.couleurs.recharger(&relus);
                self.reglages = self.couleurs.reglages().clone();
            } else {
                self.reglages = relus;
            }
            // Écran « Thème et couleurs » ouvert : la teinte à l'essai reste montrée (FR-134).
            let messages = self
                .themes
                .mettre_a_jour(&self.couleurs.reglages_a_montrer(&self.reglages));
            signaler(&messages);
        }
    }

    /// Ouvre l'écran « Couleurs » sur l'interface affichée.
    fn ouvrir_couleurs(&mut self) {
        self.couleurs.ouvrir(self.etat.mode(), &self.reglages);
    }

    /// Dessine l'écran « Couleurs » ; ses changements s'appliquent tout de suite (aperçu en
    /// direct dans la fenêtre) et s'écrivent dans `config.json` après un moment de calme.
    fn afficher_couleurs(&mut self, ctx: &egui::Context) {
        let sortie = self.couleurs.afficher(ctx, Instant::now());
        if sortie.modifie {
            self.reglages = self.couleurs.reglages().clone();
            // Aperçu en direct, teinte à l'essai comprise (FR-134) : elle n'est écrite qu'à sa
            // validation. Les avertissements sont affichés dans l'écran : rien sur la sortie
            // d'erreur.
            let _ = self.themes.mettre_a_jour(&self.couleurs.reglages_apercu());
        }
        if sortie.enregistrer {
            if let Some(session) = &mut self.rapide {
                // Hors du fil de l'interface (FR-105).
                session.regler(Reglage::Themes(self.reglages.en_valeur()));
            } else if let Some(magasin) = &self.magasin
                && let Err(erreur) = theme::enregistrer(magasin, &self.reglages)
            {
                eprintln!("36note : couleurs non enregistrées : {erreur}");
            }
        }
    }

    /// Bouton ⚙ : fenêtre « Paramètres » (FR-045) ; sans session (pas de données), l'écran
    /// Couleurs.
    fn ouvrir_parametres(&mut self) {
        match &mut self.rapide {
            Some(session) => session.parametres.ouvrir(),
            None => self.ouvrir_couleurs(),
        }
    }

    /// Dessine la fenêtre « Paramètres » et applique ses changements tout de suite (thème en
    /// aperçu immédiat, retour à la ligne) ; la session les écrit dans `config.json`.
    fn afficher_parametres(&mut self, ctx: &egui::Context, theme: &Theme) {
        let Some(session) = &mut self.rapide else { return };
        if !session.parametres.est_ouvert() {
            return;
        }
        let valeurs = session.valeurs_parametres(
            self.reglages.complete.prereglage(),
            self.reglages.rapide.prereglage(),
        );
        let actions = session.parametres.afficher(ctx, theme, &valeurs);
        for action in actions {
            match action {
                ActionParametres::RenommerDossier(nom) => {
                    if let Some(s) = &mut self.rapide {
                        s.renommer_dossier_rapide(nom);
                    }
                }
                ActionParametres::Theme(mode, prereglage) => {
                    let reglage = match mode {
                        Mode::Complete => &mut self.reglages.complete,
                        Mode::Rapide => &mut self.reglages.rapide,
                    };
                    // La teinte choisie pour l'ancien thème part avec lui (FR-134).
                    reglage.choisir(prereglage);
                    let _ = self.themes.mettre_a_jour(&self.reglages);
                    if let Some(s) = &mut self.rapide {
                        s.regler(Reglage::Themes(self.reglages.en_valeur()));
                    }
                }
                ActionParametres::RetourLigne(actif) => {
                    redaction::definir_retour_ligne(ctx, actif);
                    if let Some(s) = &mut self.rapide {
                        s.regler(Reglage::RetourLigne(actif));
                    }
                }
                ActionParametres::CorbeilleJours(jours) => {
                    if let Some(s) = &mut self.rapide {
                        s.regler(Reglage::CorbeilleJours(jours));
                    }
                }
                ActionParametres::ReverrouillageMinutes(minutes) => {
                    if let Some(s) = &mut self.rapide {
                        s.regler(Reglage::ReverrouillageMinutes(minutes));
                    }
                }
                ActionParametres::Couleurs => self.ouvrir_couleurs(),
                ActionParametres::Nouveautes => self.afficher_nouveautes(),
                ActionParametres::Coffre(genre) => {
                    // Mot de passe du dossier des notes rapides (FR-066).
                    if let (Some(s), Some(m)) = (&mut self.rapide, &self.magasin) {
                        let dossier = s.dossier.clone();
                        s.demander_coffre(m, genre, &dossier);
                    }
                }
            }
        }
    }

    fn afficher_vue(&mut self, ctx: &egui::Context, theme: &Theme) {
        let mode = self.etat.mode();
        if mode == Mode::Rapide {
            // Barre d'état (22 px, FR-040).
            let infos = match &mut self.rapide {
                Some(session) => session.infos_barre_etat(Instant::now()),
                None => {
                    let e = &self.redaction.edition;
                    barre_etat::Infos {
                        position: Some(barre_etat::comptes(&e.doc, e.curseur, e.ancre)),
                        dossier: note36_core::donnees_pc::Config::default().nom_dossier_rapide,
                        nombre: 0,
                        etat: None,
                        message: None,
                        ia: None,
                    }
                }
            };
            if infos.message.is_some() {
                // Le message passager s'efface seul.
                ctx.request_repaint_after(Duration::from_millis(500));
            }
            if infos.ia.is_some() {
                // « il y a 2 min » avance seul.
                ctx.request_repaint_after(Duration::from_secs(30));
            }
            if barre_etat::afficher(ctx, theme, &infos)
                && let Some(session) = &mut self.rapide
            {
                let ligne = session
                    .mention_ia(note36_core::magasin::maintenant_ms())
                    .map(|(_, id)| id);
                session.ouvrir_modifications_ia(ligne);
            }
            let (rapide, magasin, redaction) = (&mut self.rapide, &self.magasin, &mut self.redaction);
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE.fill(theme.fond_edition))
                .show(ctx, |ui| match (rapide, magasin) {
                    (Some(session), Some(magasin)) => session.afficher_contenu(ui, magasin, theme),
                    // Pas la zone de repli : ce qu'on y taperait disparaîtrait à l'ouverture des
                    // notes.
                    (None, Some(_)) => {
                        ui.vertical_centered(|ui| {
                            ui.add_space(48.0);
                            ui.label(
                                RichText::new(
                                    "Notes rapides indisponibles pour l’instant. Nouvel essai dans \
                                     quelques secondes…",
                                )
                                .color(theme.avertissement),
                            );
                        });
                    }
                    _ => redaction.afficher(ui, theme),
                });
            return;
        }
        if let Some(vue) = &mut self.vue_complete {
            // L'état des sources de synchronisation (FR-109) est en bas de la colonne des
            // portefeuilles (FR-053).
            let synchronisation = &mut self.synchronisation;
            // Barre d'état (FR-068) : « Dernière synchro : … », vide sans source.
            let dernieres = synchronisation.dernieres_synchros();
            vue.derniere_synchro = if dernieres.trim_end().ends_with(':') {
                String::new()
            } else {
                dernieres
            };
            vue.afficher(ctx, theme, &mut |ui| {
                synchronisation.etat_des_sources(ctx, ui, theme)
            });
            return;
        }
        // Sans magasin (pas de vue complète) : état des sources seul (FR-109).
        self.synchronisation.colonne(ctx, theme);
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.with_layout(Layout::top_down(Align::Center), |ui| {
                ui.add_space((ui.available_height() / 2.0 - 40.0).max(0.0));
                ui.label(
                    RichText::new(format!("{} — en construction", mode.nom()))
                        .size(20.0)
                        .color(theme.accent),
                );
            });
        });
    }
}

/// `config.json` est-il à relire ? Un réglage de cet écran pas encore écrit l'emporte sur la
/// relecture (FR-045) : la veille n'est **pas interrogée** tant qu'il attend (sa question
/// consomme le changement, qui serait perdu) ; l'écriture du réglage la fera signaler de
/// nouveau, et la relecture suivante sera à jour (FR-093).
fn config_a_relire(reglages_en_attente: bool, veille: Option<&Veille>) -> bool {
    !reglages_en_attente && veille.is_some_and(Veille::a_change)
}

impl eframe::App for Note36App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Croix, Alt+F4, Ctrl+Q : jamais de fermeture avec du texte non écrit sans prévenir
        // (FR-039, FR-105). Fin de session Windows : voir `fermeture` (non relayée par winit).
        if ctx.input(|i| i.viewport().close_requested()) {
            self.demande_de_fermeture(ctx);
        }
        self.suivre_config(ctx);
        let theme = self.themes.appliquer_si_change(self.etat.mode(), ctx);
        let (info, pixels_par_point) = ctx.input(|i| (i.viewport().clone(), i.pixels_per_point));
        self.etat.noter(&info, pixels_par_point, Instant::now());

        let agrandie = info.maximized == Some(true);
        let plein_ecran = info.fullscreen == Some(true);
        let redimensionnable = !agrandie && !plein_ecran;

        if let Some(direction) = self.redimensionnement.prendre() {
            ctx.send_viewport_cmd(ViewportCommand::BeginResize(direction));
        }
        // Alt+F4 : Windows ferme déjà la fenêtre (menu système conservé) ; filet de sécurité si la
        // touche arrive jusqu'à egui. Alt+Espace reste traité par Windows (menu de la fenêtre).
        if ctx.input(|i| i.modifiers.alt && i.key_pressed(Key::F4)) {
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }

        if let (Some(entretien), Some(magasin)) = (&mut self.entretien, &self.magasin) {
            let maintenant = Instant::now();
            entretien.si_du(magasin, maintenant);
            ctx.request_repaint_after(entretien.reste(maintenant));
        }
        self.suivre_notes_rapides(ctx);
        // Activité de l'utilisateur et reverrouillage des notes protégées après inactivité
        // (FR-043).
        if let Some(session) = &mut self.rapide {
            let maintenant = Instant::now();
            if ctx.input(|i| !i.events.is_empty()) {
                session.noter_activite(maintenant);
            }
            if let Some(reste) = session.reste_avant_reverrouillage(maintenant) {
                ctx.request_repaint_after(reste);
            }
            // Purge des notes temporaires au lancement puis toutes les minutes (FR-044).
            session.suivre_temporaires(maintenant, note36_core::magasin::maintenant_ms());
            ctx.request_repaint_after(session.reste_avant_purge(maintenant));
        }
        let mode = self.etat.mode();
        // Raccourcis de la table centrale (FR-035), lus avant les widgets.
        if mode == Mode::Rapide {
            for commande in menus::consommer(ctx) {
                self.executer(ctx, commande, agrandie, pixels_par_point);
            }
        }
        if mode == Mode::Complete
            && self.vue_complete.is_none()
            && let Some(magasin) = &self.magasin
        {
            let reveil = ctx.clone();
            let vue = VueComplete::ouvrir(magasin, Arc::clone(&self.trousseau), move || {
                reveil.request_repaint()
            });
            // Lancée directement en vue complète : zoom du texte mémorisé (commun, FR-123).
            if self.rapide.is_none() {
                redaction::definir_zoom(ctx, vue.suivi_zoom.range);
            }
            self.vue_complete = Some(vue);
        }
        let mut sortie_vue = SortieBarre::default();
        let (rapide, magasin, vue) = (&mut self.rapide, &self.magasin, &mut self.vue_complete);
        let onglets = |zone: &mut egui::Ui| {
            if mode == Mode::Rapide
                && let (Some(session), Some(magasin)) = (rapide, magasin)
            {
                session.afficher_onglets(zone, magasin, &theme);
            } else if mode == Mode::Complete
                && let Some(vue) = vue
            {
                // Fil d'Ariane, « Synchroniser » et menu ☰ (FR-053).
                sortie_vue = vue.barre_titre(zone, &theme);
            }
        };
        for action in barre_titre::afficher(ctx, mode, agrandie, &theme, onglets) {
            match action {
                Action::Basculer(mode) => {
                    if mode != self.etat.mode() {
                        self.basculer(ctx, agrandie, pixels_par_point);
                    }
                }
                autre => {
                    if let Some(commande) = autre.commande(agrandie) {
                        ctx.send_viewport_cmd(commande);
                    }
                }
            }
        }
        // Synchronisation au lancement puis toutes les N minutes ; état publié pour la barre (FR-109).
        self.synchronisation
            .tache_de_fond(self.magasin.as_ref(), ctx, &theme);
        if self.etat.mode() == Mode::Rapide {
            let sortie = barre_outils_rapide::afficher(ctx, &theme, &|c| self.commande_possible(c));
            if sortie.parametres {
                self.ouvrir_parametres();
            }
            if let Some(commande) = sortie.commande {
                self.executer(ctx, commande, agrandie, pixels_par_point);
            }
        }
        if sortie_vue.nouveautes {
            self.afficher_nouveautes();
        }
        if sortie_vue.couleurs {
            self.ouvrir_couleurs();
        }
        if sortie_vue.quitter {
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
        if sortie_vue.verrouiller_tout {
            self.verrouiller_tout();
        }
        if sortie_vue.synchroniser
            && let Some(magasin) = &self.magasin
        {
            // Une seule source connectée : l'analyse directement ; sinon les sources (FR-128).
            self.synchronisation
                .synchroniser_maintenant(std::sync::Arc::clone(magasin), ctx);
        }
        if sortie_vue.dossier_notes {
            self.dossier_notes.ouvrir();
        }
        if ctx.input_mut(|i| i.consume_shortcut(&reglage_couleurs::RACCOURCI)) {
            self.ouvrir_couleurs();
        }
        self.afficher_vue(ctx, &theme);
        // « Ouvrir dans la vue complète » (FR-038) : bascule ; l'id de la note reste dans
        // `redaction::note_pour_vue_complete` pour la vue complète (M3).
        if redaction::prendre_demande_vue_complete(ctx).is_some() && self.etat.mode() == Mode::Rapide {
            self.basculer(ctx, agrandie, pixels_par_point);
        }
        if let (Some(session), Some(magasin)) = (&mut self.rapide, &self.magasin) {
            session.enregistrer_si_du(Instant::now(), Some(ctx));
            session.suivre_zoom(redaction::zoom(ctx), Instant::now(), Some(ctx));
            // Texte des notes : 400 ms après la dernière frappe, dans les deux modes (FR-039).
            session.enregistrer_notes_si_du(magasin, Instant::now(), Some(ctx));
        } else if let Some(vue) = &mut self.vue_complete {
            // Mode rapide jamais ouvert ici : la vue complète range le zoom (FR-123).
            vue.suivre_zoom(redaction::zoom(ctx), Instant::now(), Some(ctx));
        }
        if self.etat.mode() != Mode::Complete
            && let Some(vue) = &mut self.vue_complete
        {
            vue.suivre_en_fond(ctx);
        }
        self.confirmer_suppression(ctx, &theme);
        // Fenêtres « Corbeille » (FR-046) et « Modifications par l'IA » (FR-047).
        if let Some(session) = &mut self.rapide {
            session.afficher_corbeille(ctx, &theme);
            session.afficher_modifications_ia(ctx, &theme, note36_core::magasin::maintenant_ms());
        }
        self.suivre_fermeture(ctx, &theme);
        self.suivre_coffres();
        self.afficher_nouveautes_si_ouvertes(ctx, &theme);
        self.synchronisation.afficher(ctx, &theme);
        self.afficher_parametres(ctx, &theme);
        if let Some(session) = &mut self.rapide {
            session.afficher_note_temporaire(ctx, &theme, note36_core::magasin::maintenant_ms());
            session.afficher_echanges(ctx, &theme);
            session.afficher_coffre(ctx, &theme);
        }
        // Retour à la ligne basculé par le menu Affichage : mémorisé (FR-108, FR-045).
        if let Some(session) = &mut self.rapide {
            session.suivre_retour_ligne(redaction::retour_ligne(ctx));
        }
        self.afficher_couleurs(ctx);
        self.suivre_dossier_notes(ctx, &theme);
        // Panique lors de la dernière utilisation : bandeau (FR-093).
        crate::erreurs::afficher_bandeau(ctx, &theme);

        let ecran = ctx.screen_rect();
        if redimensionnable {
            // Liseré d'un point : sans cadre système, la fenêtre se détacherait mal du fond.
            ctx.layer_painter(LayerId::new(Order::Foreground, Id::new("liseré")))
                .rect_stroke(
                    ecran,
                    0.0,
                    Stroke::new(1.0_f32, theme.bordure),
                    StrokeKind::Inside,
                );
        }
        if let Some(direction) = self.redimensionnement.survol(ecran, redimensionnable) {
            ctx.set_cursor_icon(bordures::curseur(direction));
        }

        if self.etat.bascule_en_cours() {
            // Revenir voir si la fenêtre a pris sa nouvelle taille, même sans événement.
            ctx.request_repaint_after(Duration::from_millis(100));
        }

        if self.titre_affiche != self.etat.mode() {
            self.titre_affiche = self.etat.mode();
            ctx.send_viewport_cmd(ViewportCommand::Title(self.etat.titre().to_owned()));
            ctx.send_viewport_cmd(ViewportCommand::Icon(Some(icone_fenetre::pour(self.etat.mode()))));
        }

        if let Some(delai) = self.lancement.fermer_apres {
            let ecoule = self.debut.elapsed();
            if ecoule >= delai {
                ctx.send_viewport_cmd(ViewportCommand::Close);
            } else {
                ctx.request_repaint_after(delai - ecoule);
            }
        }

        if !self.premiere_image {
            self.premiere_image = true;
            if self.lancement.mesure {
                eprintln!(
                    "36note : première image en {} ms",
                    self.debut.elapsed().as_millis()
                );
            }
        }
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        // Copie vers un autre dossier des notes en cours, ou redémarrage : plus rien n'est écrit
        // dans l'ancien dossier (FR-124).
        if self.dossier_notes.occupe() {
            return;
        }
        // Onglets et texte des notes rapides pas encore écrits (FR-031, FR-039) : envoyés au fil
        // d'écriture, sans attendre (FR-105). À la sortie, la fermeture a déjà attendu qu'ils
        // soient écrits (`fermeture`).
        self.enregistrer_notes_maintenant();
        let lancement = self.etat.mode_lancement();
        // Mode de lancement : dans le stockage eframe (son fichier d'interface).
        if let Some(texte) = self
            .etat
            .geometries
            .de(lancement)
            .map(|g| g.avec_taille_par_defaut(lancement))
            .and_then(|g| g.en_ron())
        {
            storage.set_string(CLE_FENETRE, texte);
        }
        // Autre mode (après une bascule) : directement dans son propre fichier.
        let autre = lancement.autre();
        if let (Some(e), Some(g)) = (&self.lancement.emplacement, self.etat.geometries.a_ecrire(autre)) {
            let chemin = geometrie::fichier_interface(e.racine(), autre);
            if let Err(erreur) = geometrie::ecrire_fichier(&chemin, &g.avec_taille_par_defaut(autre)) {
                eprintln!("36note : géométrie de la fenêtre non enregistrée : {erreur}");
            }
        }
    }

    fn raw_input_hook(&mut self, ctx: &egui::Context, entree: &mut egui::RawInput) {
        let ecran = entree.screen_rect.unwrap_or_else(|| ctx.screen_rect());
        let redimensionnable = entree
            .viewports
            .get(&ViewportId::ROOT)
            .is_none_or(|v| v.maximized != Some(true) && v.fullscreen != Some(true));
        self.redimensionnement.boutons = Some(barre_titre::zone_boutons(self.etat.mode(), ecran));
        self.redimensionnement.filtrer(entree, ecran, redimensionnable);
    }

    fn persist_egui_memory(&self) -> bool {
        // Rien d'utile à garder pour l'instant : le fichier d'interface reste petit et lisible.
        false
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        self.themes.de(self.etat.mode()).fond.to_normalized_gamma_f32()
    }
}

/// Thèmes rangés dans `config.json` ; valeurs par défaut sans magasin ou en cas d'erreur.
fn lire_themes(magasin: Option<&Magasin>) -> ReglagesThemes {
    let Some(magasin) = magasin else {
        return ReglagesThemes::default();
    };
    match theme::charger(magasin) {
        Ok((reglages, messages)) => {
            signaler(&messages);
            reglages
        }
        Err(erreur) => {
            eprintln!("36note : thèmes non relus : {erreur}");
            ReglagesThemes::default()
        }
    }
}

/// Avertissements de lecture et de contraste, sur la sortie d'erreur en attendant l'écran de
/// réglage (FR-090).
fn signaler(messages: &[String]) {
    for message in messages {
        eprintln!("36note : {message}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn options_selon_le_mode() {
        for mode in Mode::TOUS {
            let options = options_natives(mode, None);
            assert_eq!(options.viewport.title.as_deref(), Some(mode.titre_fenetre()));
            assert_eq!(options.viewport.min_inner_size, Some(TAILLE_MINIMALE));
            assert_eq!(options.viewport.inner_size, Some(mode.taille_initiale()));
            assert!(!options.persist_window);
            assert!(options.centered);
            assert!(options.persistence_path.is_none());
            assert_eq!(options.viewport.decorations, Some(false));
            assert_eq!(options.viewport.resizable, Some(true));
        }
    }

    #[test]
    fn un_fichier_d_interface_par_mode_de_lancement() {
        let dossier = std::path::Path::new("donnees-inventees");
        let complete = options_natives(Mode::Complete, Some(dossier)).persistence_path;
        let rapide = options_natives(Mode::Rapide, Some(dossier)).persistence_path;
        assert!(complete.is_some() && rapide.is_some());
        assert_ne!(complete, rapide);
    }

    #[test]
    fn taille_minimale_480_sur_320() {
        assert_eq!(TAILLE_MINIMALE, egui::Vec2::new(480.0, 320.0));
    }

    /// Un thème changé dans `config.json` par l'autre fenêtre est vu par la veille et relu en
    /// moins d'une seconde (FR-025).
    #[test]
    fn theme_change_par_l_autre_fenetre() {
        let dossier = std::env::temp_dir().join(format!("36note-test-app-theme-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dossier);
        let (magasin, _) = Magasin::ouvrir(Emplacement::dans(&dossier)).unwrap();
        let (mut themes, messages) = Themes::depuis(&lire_themes(Some(&magasin)));
        assert!(messages.is_empty());
        assert_eq!(
            *themes.de(Mode::Rapide),
            theme::Prereglage::Sombre.theme(Mode::Rapide)
        );

        let veille = Veille::lancer(magasin.emplacement().config(), || {});
        // L'autre fenêtre (un autre magasin sur le même dossier) passe les notes rapides en Sépia.
        let (autre, _) = Magasin::ouvrir(Emplacement::dans(&dossier)).unwrap();
        let mut reglages = ReglagesThemes::default();
        reglages.rapide.prereglage = theme::Prereglage::Sepia.cle().to_owned();
        theme::enregistrer(&autre, &reglages).unwrap();

        let debut = Instant::now();
        while !veille.a_change() {
            assert!(
                debut.elapsed() < Duration::from_secs(1),
                "changement non vu en 1 s"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
        themes.mettre_a_jour(&lire_themes(Some(&magasin)));
        assert_eq!(
            *themes.de(Mode::Rapide),
            theme::Prereglage::Sepia.theme(Mode::Rapide)
        );
        assert_eq!(
            *themes.de(Mode::Complete),
            theme::Prereglage::Sombre.theme(Mode::Complete)
        );

        // Appliqué à egui à l'image suivante, une seule fois.
        let ctx = egui::Context::default();
        let t = themes.appliquer_si_change(Mode::Rapide, &ctx);
        assert_eq!(ctx.style_of(egui::Theme::Light).visuals.panel_fill, t.fond);
        drop((veille, magasin, autre));
        let _ = std::fs::remove_dir_all(&dossier);
    }

    /// FR-093 : un réglage en attente d'écriture ne fait pas perdre le changement vu par la
    /// veille ; il est relu dès que le réglage est écrit.
    #[test]
    fn reglage_en_attente_ne_consomme_pas_le_changement() {
        let dossier = std::env::temp_dir().join(format!("36note-test-config-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dossier);
        std::fs::create_dir_all(&dossier).unwrap();
        let chemin = dossier.join("config.json");
        std::fs::write(&chemin, "{}").unwrap();
        let veille = Veille::lancer(chemin.clone(), || {});
        std::thread::sleep(crate::veille::INTERVALLE * 2);
        std::fs::write(&chemin, "{\"autre\": \"fenêtre\"}").unwrap();
        std::thread::sleep(crate::veille::INTERVALLE * 4);
        assert!(
            !config_a_relire(true, Some(&veille)),
            "réglage en attente : pas de relecture"
        );
        assert!(
            config_a_relire(false, Some(&veille)),
            "le changement n'a pas été perdu"
        );
        assert!(!config_a_relire(false, Some(&veille)), "vu une seule fois");
        assert!(!config_a_relire(false, None));
        let _ = std::fs::remove_dir_all(&dossier);
    }

    // --- L'application entière, sans fenêtre ---

    struct Banc {
        dossier: std::path::PathBuf,
        ctx: egui::Context,
        app: Note36App,
    }

    impl Drop for Banc {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dossier);
        }
    }

    impl Banc {
        /// Ouvre l'application sur un dossier d'essai rempli par `preparer`.
        fn ouvrir(nom: &str, mode: Mode, preparer: impl FnOnce(&std::path::Path)) -> Self {
            let dossier = std::env::temp_dir().join(format!("36note-test-app-{nom}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dossier);
            std::fs::create_dir_all(&dossier).unwrap();
            preparer(&dossier);
            let ctx = egui::Context::default();
            let lancement = Lancement {
                emplacement: Some(Emplacement::dans(&dossier)),
                dossier: dossier_notes::Demarrage {
                    origine: Some(note36_core::magasin::Origine::Variable),
                    ..dossier_notes::Demarrage::default()
                },
                ..Lancement::default()
            };
            let cc = eframe::CreationContext::_new_kittest(ctx.clone());
            let app = Note36App::new(&cc, mode, lancement, Instant::now());
            Banc { dossier, ctx, app }
        }

        /// Une image ; rend tout le texte peint.
        fn image(&mut self) -> String {
            let entree = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1000.0, 700.0),
                )),
                ..egui::RawInput::default()
            };
            let app = &mut self.app;
            let rendu = self.ctx.run(entree, |ctx| {
                eframe::App::update(app, ctx, &mut eframe::Frame::_new_kittest());
            });
            let mut tout = String::new();
            for forme in &rendu.shapes {
                if let egui::Shape::Text(t) = &forme.shape {
                    tout.push_str(t.galley.text());
                    tout.push('\n');
                }
            }
            tout
        }

        /// Images successives jusqu'à ce que `fini` dise oui ; faux au bout de 10 s.
        fn images_jusqu_a(&mut self, mut fini: impl FnMut(&Note36App) -> bool) -> bool {
            let debut = Instant::now();
            while debut.elapsed() < Duration::from_secs(10) {
                self.image();
                if fini(&self.app) {
                    return true;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            false
        }
    }

    /// Notes ouvertes au lancement puis illisibles : l'écran le dit, sans zone de texte dont rien
    /// ne serait gardé.
    #[test]
    fn notes_rapides_indisponibles_sans_zone_de_saisie() {
        let mut b = Banc::ouvrir("indisponibles", Mode::Rapide, |_| {});
        for nom in ["36note.json", "36note.json.bak"] {
            std::fs::write(b.dossier.join(nom), "{").unwrap();
        }
        b.image();
        let textes = b.image();
        assert!(b.app.rapide.is_none());
        assert!(
            textes.contains("Notes rapides indisponibles pour l’instant"),
            "{textes}"
        );
    }

    /// Vue complète quittée pendant une écriture : sa réponse est lue quand même, sinon la
    /// fermeture annonçait à tort du texte non écrit.
    #[test]
    fn vue_complete_quittee_ses_reponses_sont_lues() {
        let mut b = Banc::ouvrir("en-fond", Mode::Complete, |_| {});
        b.image();
        assert!(b.app.vue_complete.is_some());
        assert!(b.images_jusqu_a(|a| !a.etat_des_ecritures().0));
        b.app.verrouiller_tout();
        assert!(b.app.vue_complete.as_ref().unwrap().en_attente());
        b.app.basculer(&b.ctx.clone(), false, 1.0);
        assert!(
            b.images_jusqu_a(|a| !a.etat_des_ecritures().0),
            "réponses de la vue complète jamais lues"
        );
    }
}
