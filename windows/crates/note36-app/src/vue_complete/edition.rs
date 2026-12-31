//! La page ouverte dans la vue complète : éditeur de page (`EditeurPage`, FR-057 à FR-060),
//! enregistrement par le fil d'écriture de la vue, page protégée et reverrouillage.
//!
//! - L'éditeur est créé pour la page choisie dès que son contenu est lisible ; une page
//!   protégée dont le coffre est fermé montre le **ruban grisé** et le formulaire de
//!   déverrouillage (`coffres_ui::deverrouillage`) : rien de son contenu n'est lu avant.
//! - Enregistrement à chaque image : `a_ecrire` (400 ms de calme, 5 s après un échec) →
//!   `Demande::Page` → `reponse`. Une page quittée avec du texte non écrit reste gardée
//!   ([`VueComplete::quittees`]) jusqu'à ce que tout soit écrit ; revenir dessus la reprend
//!   telle quelle (conflit ou échec compris).
//! - Un changement fait ailleurs (veille, synchro, connecteur IA) passe par
//!   `changement_externe` : rechargé s'il n'y a rien en attente ici, sinon fusionné à la
//!   prochaine écriture (ou conflit montré).
//! - Fermeture de la fenêtre, bascule de mode, verrouillage : [`VueComplete::tout_enregistrer`]
//!   presse les écritures ; [`VueComplete::en_attente`] / [`VueComplete::bloquee`] nourrissent
//!   `fermeture::decider`.
//! - Reverrouillage : « Verrouiller tout », inactivité (`config.reverrouillageMinutes`), page
//!   quittée dont le verrou a `autoRelock` ; la fermeture du coffre part au fil **après** les
//!   écritures en attente.
//! - Titre (FR-118) : le titre validé dans l'en-tête devient `Action::Renommer`, écrite par le
//!   fil (`OperationVue::Renommer`).
//! - Page supprimée ailleurs avec du texte non écrit (D-046) : son éditeur passe au premier
//!   plan, quelle que soit la page choisie, avec le bandeau « Recréer la page » / « Abandonner
//!   mes modifications » ; la fermeture le demande aussi (`non_ecrites`, `bloquee`). Protégée
//!   et coffre fermé : rien de son texte n'est montré (ruban grisé, formulaire du coffre s'il
//!   existe encore).

use std::time::{Duration, Instant};

use egui::RichText;
use note36_core::operations::ErreurOperation;
use note36_core::rapide::Enregistrement;
use zeroize::Zeroizing;

use super::VueComplete;
use super::ecriture::{IssueVue, OperationVue};
use crate::coffres_ui::fenetre::OperationCoffre;
use crate::coffres_ui::{self, deverrouillage};
use crate::onglets::ecrivain::Demande;
use crate::redaction::{ChoixSuppression, EditeurPage, EtatPage, ruban};
use crate::theme::Theme;

/// Réveil de l'interface tant qu'une écriture attend son moment (400 ms de calme, 5 s).
const REVEIL_ECRITURE: Duration = Duration::from_millis(100);

impl VueComplete {
    /// Tous les éditeurs encore vivants : la page ouverte et les pages quittées non écrites.
    fn editeurs(&self) -> impl Iterator<Item = &EditeurPage> {
        self.editeur.iter().chain(self.quittees.iter())
    }

    /// Ouvre, reprend ou quitte l'éditeur selon la page choisie et l'état de son coffre.
    pub(super) fn suivre_editeur(&mut self, _maintenant: Instant) {
        // Page supprimée ailleurs, texte non écrit : au premier plan jusqu'au choix (D-046).
        if self.editeur.as_ref().is_some_and(EditeurPage::supprimee) {
            return;
        }
        if let Some(i) = self.quittees.iter().position(EditeurPage::supprimee) {
            let supprimee = self.quittees.remove(i);
            if let Some(courant) = self.editeur.replace(supprimee) {
                self.quitter(courant);
            }
            return;
        }
        let voulue = self.choix.page.clone().filter(|id| self.item(id).is_some());
        // Coffre refermé : l'éditeur sans texte en attente disparaît (le formulaire revient).
        if self
            .editeur
            .as_ref()
            .is_some_and(|ed| self.verrouille(ed.id()) && !ed.non_ecrite())
        {
            self.valider_titre();
            if let Some(ed) = self.editeur.take() {
                self.images.liberer(ed.proprietaire());
                // Texte déchiffré mis à zéro, au mieux (D-048, comme le mode rapide).
                ed.effacer();
            }
        }
        if self.editeur.as_ref().map(EditeurPage::id) == voulue.as_deref() {
            return;
        }
        if let Some(ed) = self.editeur.take() {
            self.quitter(ed);
        }
        let Some(id) = voulue else { return };
        if let Some(i) = self.quittees.iter().position(|e| e.id() == id) {
            self.editeur = Some(self.quittees.remove(i));
            return;
        }
        if self.verrouille(&id) {
            return;
        }
        if let Some(item) = self.item(&id) {
            self.editeur = EditeurPage::ouvrir(item, &self.trousseau).map(|mut ed| {
                // Insertion et rotation d'images (FR-063, FR-064), écrites par le fil.
                ed.autoriser_images(true);
                ed
            });
        }
    }

    /// Titre de la page en cours de saisie : validé et envoyé à l'écriture, comme en quittant la
    /// page (fermeture de la fenêtre, coffre refermé). Pas dans [`Self::tout_enregistrer`], appelé
    /// aussi pendant la frappe : la saisie s'y fermerait.
    pub fn valider_titre(&mut self) {
        let renommage = self
            .editeur
            .as_mut()
            .filter(|ed| !ed.supprimee())
            .and_then(|ed| Some((ed.id().to_owned(), ed.terminer_titre()?)));
        if let Some((id, titre)) = renommage {
            self.ecrire(OperationVue::Renommer { id, titre });
        }
    }

    /// Une page quittée : gardée si son texte n'est pas encore écrit, sinon libérée.
    fn quitter(&mut self, mut ed: EditeurPage) {
        // Titre en cours de saisie : validé et écrit plutôt que perdu (revue de FR-118).
        if let Some(titre) = ed.terminer_titre()
            && !ed.supprimee()
        {
            self.ecrire(OperationVue::Renommer {
                id: ed.id().to_owned(),
                titre,
            });
        }
        if ed.non_ecrite() {
            self.quittees.push(ed);
        } else {
            self.images.liberer(ed.proprietaire());
            if ed.porteur().is_some() {
                ed.effacer();
            }
        }
    }

    /// Envoie au fil d'écriture ce qui est dû (`presse` : tout de suite), libère les pages
    /// quittées entièrement écrites et redemande une image tant qu'une écriture attend.
    fn envoyer_pages(&mut self, maintenant: Instant, presse: bool) {
        let mut demandes = Vec::new();
        for ed in self.editeur.iter_mut().chain(self.quittees.iter_mut()) {
            // Images d'abord : le bloc IMAGE n'est posé qu'une fois le fichier écrit (FR-063).
            demandes.extend(ed.a_poser_image().map(Demande::Image));
            demandes.extend(ed.a_ecrire(maintenant, presse).map(Demande::Page));
        }
        for d in demandes {
            self.ecrivain.envoyer(d);
        }
        let (gardees, ecrites): (Vec<_>, Vec<_>) = std::mem::take(&mut self.quittees)
            .into_iter()
            .partition(EditeurPage::non_ecrite);
        self.quittees = gardees;
        for ed in ecrites {
            self.images.liberer(ed.proprietaire());
            if ed.porteur().is_some() {
                ed.effacer();
            }
        }
    }

    /// Écritures dues à cette image.
    pub(super) fn ecrire_pages(&mut self, maintenant: Instant, ctx: &egui::Context) {
        self.envoyer_pages(maintenant, false);
        if self
            .editeurs()
            .any(|e| matches!(e.etat(), EtatPage::EnAttente | EtatPage::EnCours))
        {
            ctx.request_repaint_after(REVEIL_ECRITURE);
        }
    }

    /// Réponse d'une écriture de page : rendue à l'éditeur de cette page.
    pub(super) fn noter_page(
        &mut self,
        id: &str,
        issue: Result<Enregistrement, ErreurOperation>,
        maintenant: Instant,
    ) {
        let actuel = self.identifiant_de(id);
        if let Some(ed) = self
            .editeur
            .iter_mut()
            .chain(self.quittees.iter_mut())
            .find(|e| e.id() == id || e.id() == actuel)
        {
            ed.reponse(issue, maintenant);
        }
    }

    /// Fichier d'image écrit (ou refusé) : rendu à l'éditeur de cette page, qui pose le bloc.
    pub(super) fn noter_image(
        &mut self,
        page: &str,
        issue: Result<note36_core::modele::ImageRef, crate::redaction::RefusImage>,
    ) {
        let actuel = self.identifiant_de(page);
        if let Some(ed) = self
            .editeur
            .iter_mut()
            .chain(self.quittees.iter_mut())
            .find(|e| e.id() == page || e.id() == actuel)
        {
            ed.image_faite(issue);
        }
    }

    /// Les données ont changé : chaque éditeur suit la version d'ailleurs de sa page.
    pub(super) fn suivre_changements_externes(&mut self) {
        let (items, index, trousseau) = (&self.items, &self.index, &self.trousseau);
        for ed in self.editeur.iter_mut().chain(self.quittees.iter_mut()) {
            match index.get(ed.id()).and_then(|&i| items.get(i)) {
                Some(item) => ed.changement_externe(item, trousseau),
                // Supprimée ailleurs (corbeille, synchro, connecteur IA) : D-046.
                None => {
                    ed.noter_suppression();
                }
            }
        }
    }

    /// Relève ce que l'éditeur affiché a demandé pendant l'image : titre validé (écrit par le
    /// fil), choix du bandeau d'une page supprimée ailleurs.
    pub(super) fn relever_editeur(&mut self) {
        let Some(ed) = self.editeur.as_mut() else {
            return;
        };
        let id = ed.id().to_owned();
        if let Some(titre) = ed.titre_valide()
            && !ed.supprimee()
        {
            // Page supprimée : le titre reste dans l'éditeur, pour la recréation.
            self.actions.push(super::Action::Renommer {
                id: id.clone(),
                titre,
            });
        }
        match ed.choix_suppression() {
            Some(ChoixSuppression::Recreer) => {
                if let Some(recreation) = ed.demander_recreation() {
                    let jeton = self.ecrire(OperationVue::Recreer(recreation));
                    self.recreations.push((jeton, id));
                }
            }
            Some(ChoixSuppression::Abandonner) => {
                if let Some(ed) = self.editeur.take() {
                    self.images.liberer(ed.proprietaire());
                }
            }
            None => {}
        }
    }

    /// Réponse d'une recréation (D-046) : l'éditeur passe sur la nouvelle page, qui s'ouvre ; un
    /// refus s'affiche dans son bandeau, le texte reste.
    pub(super) fn noter_recreation(&mut self, ancienne: &str, issue: Result<IssueVue, String>) {
        let Some(ed) = self
            .editeur
            .iter_mut()
            .chain(self.quittees.iter_mut())
            .find(|e| e.id() == ancienne)
        else {
            return;
        };
        match issue {
            Ok(IssueVue::PageRecreee {
                nouvelle,
                parent,
                porteur,
                version,
                ..
            }) => {
                let ancien_proprietaire = ed.proprietaire();
                let titre = crate::onglets::barre::libelle(&version.titre, false).0;
                ed.recreee(nouvelle.clone(), parent, porteur, version);
                // Le bouton « Recréer la page » a pris le clavier : il revient au texte (FR-121).
                ed.redaction_mut().demander_focus();
                self.images.liberer(ancien_proprietaire);
                self.rafraichir();
                if let Err(e) = self.ouvrir_page_partout(&nouvelle) {
                    self.erreur = Some(e);
                }
                self.message = Some(format!("Page recréée : « {titre} »."));
            }
            Ok(_) => {}
            Err(raison) => ed.recreation_refusee(raison),
        }
    }

    /// Presse toutes les écritures (fermeture, bascule de mode, verrouillage) ; vrai si plus
    /// rien n'est à écrire.
    pub fn tout_enregistrer(&mut self) -> bool {
        self.envoyer_pages(Instant::now(), true);
        !self.en_attente()
    }

    /// Reste-t-il quelque chose à écrire (texte d'une page, écriture en cours) ?
    pub fn en_attente(&self) -> bool {
        self.ecrivain.en_vol() > 0 || self.editeurs().any(EditeurPage::non_ecrite)
    }

    /// Attendre ne servira à rien : plus rien n'est en cours et du texte reste non écrit
    /// (échec, conflit qui attend un choix).
    /// Chaque page non écrite doit être en échec, en conflit ou supprimée ailleurs
    /// ([`EditeurPage::bloquee`]) : une image en préparation ou une page dans ses 400 ms de calme
    /// fait attendre (FR-118, revue 3).
    pub fn bloquee(&self) -> bool {
        self.ecrivain.en_vol() == 0
            && self.editeurs().any(EditeurPage::non_ecrite)
            && self
                .editeurs()
                .filter(|e| e.non_ecrite())
                .all(EditeurPage::bloquee)
    }

    /// Coffre rouvert (D-048) : le texte resté non écrit pendant le verrouillage part tout de
    /// suite, chiffré.
    pub(super) fn reessayer_apres_deverrouillage(&mut self) {
        for ed in self.editeur.iter_mut().chain(self.quittees.iter_mut()) {
            ed.nouvel_essai();
        }
    }

    /// Titres des pages dont le texte n'est pas écrit, avec la raison (fenêtre de fermeture).
    pub fn non_ecrites(&self) -> Vec<String> {
        self.editeurs()
            .filter(|e| e.non_ecrite())
            .map(|e| {
                let titre = crate::onglets::barre::libelle(
                    &self.item(e.id()).map_or_else(|| e.titre(), |i| i.title.clone()),
                    false,
                )
                .0;
                if e.supprimee() {
                    return format!(
                        "{titre} — supprimée ailleurs : recréer la page ou abandonner les modifications"
                    );
                }
                match e.etat() {
                    EtatPage::Conflit => format!("{titre} — modifiée ailleurs : choisir la version à garder"),
                    EtatPage::EnCours => titre,
                    _ => format!("{titre} — écriture impossible pour l’instant"),
                }
            })
            .collect()
    }

    /// Ouvre la page non écrite la plus urgente (conflit d'abord).
    pub fn montrer_non_ecrite(&mut self) {
        if self.editeurs().any(EditeurPage::supprimee) {
            // Passe au premier plan d'elle-même (`suivre_editeur`).
            self.suivre_editeur(Instant::now());
            return;
        }
        let cible = self
            .editeurs()
            .find(|e| e.non_ecrite() && e.etat() == EtatPage::Conflit)
            .or_else(|| self.editeurs().find(|e| e.non_ecrite()))
            .map(|e| e.id().to_owned());
        if let Some(id) = cible {
            self.choisir_page(id);
            self.choix = super::selection::choisir(&self.arbo, &self.memoire);
        }
    }

    /// « Fermer sans enregistrer » confirmé : les écritures encore en file sont abandonnées.
    pub fn abandonner_ecritures(&mut self) {
        self.ecrivain.abandonner();
    }

    // ------------------------------------------------------------------ coffres

    /// Envoie l'opération au fil d'écriture, après les écritures en attente.
    pub(super) fn envoyer_coffre(&mut self, operation: OperationCoffre) {
        self.tout_enregistrer();
        self.ecrivain.envoyer(Demande::Coffre(operation));
    }

    /// Referme un coffre (`Some`) ou tous (`None`) après les écritures en attente.
    pub fn verrouiller(&mut self, porteur: Option<String>) {
        self.tout_enregistrer();
        self.ecrivain.envoyer(Demande::Verrouiller { porteur });
    }

    /// Un coffre s'est refermé (ici ou dans l'autre mode) : la page dont le texte est écrit
    /// redevient verrouillée.
    pub fn noter_verrouillage(&mut self) {
        self.suivre_editeur(Instant::now());
    }

    /// Lance la vérification du mot de passe de la page `id` (son porteur).
    fn deverrouiller(&mut self, id: &str, mot_de_passe: Zeroizing<String>) {
        let Some(porteur) = deverrouillage::porteur_dans(&self.items, id).cloned() else {
            return;
        };
        let reveil = std::sync::Arc::clone(&self.reveil);
        self.deverrouillage
            .lancer(&self.magasin, &self.trousseau, porteur, mot_de_passe, move || {
                reveil()
            });
    }

    /// Le délai d'inactivité est-il dépassé, avec un coffre encore ouvert ?
    pub(super) fn reverrouillage_du(&self, maintenant: Instant) -> bool {
        coffres_ui::reverrouillage_du(
            self.reverrouillage_minutes,
            self.derniere_activite,
            maintenant,
            &self.trousseau,
        )
    }

    /// Reverrouillage : page quittée dont le verrou a `autoRelock`, inactivité.
    pub(super) fn suivre_protection(&mut self, maintenant: Instant, ctx: &egui::Context) {
        if self.choix.page != self.page_precedente {
            if let Some(quittee) = self.page_precedente.take()
                && let Some(p) = deverrouillage::porteur_dans(&self.items, &quittee)
                && p.lock.as_ref().is_some_and(|l| l.auto_relock)
                && self.trousseau.est_ouvert(&p.id)
            {
                let p = p.id.clone();
                self.verrouiller(Some(p));
            }
            self.page_precedente = self.choix.page.clone();
            self.deverrouillage.changer_d_element();
        }
        if self.reverrouillage_du(maintenant) {
            self.derniere_activite = maintenant;
            self.verrouiller(None);
        }
        if let Some(reste) = coffres_ui::reste_avant_reverrouillage(
            self.reverrouillage_minutes,
            self.derniere_activite,
            maintenant,
            &self.trousseau,
        ) {
            ctx.request_repaint_after(reste);
        }
    }

    // ------------------------------------------------------------------ affichage

    /// Zone centrale : messages, puis l'éditeur de la page, ou le ruban grisé et le
    /// formulaire de déverrouillage, ou un texte quand il n'y a pas de page.
    pub(super) fn afficher_page(&mut self, ctx: &egui::Context, theme: &Theme) {
        let reponse = egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(theme.fond_edition))
            .show(ctx, |ui| {
                self.afficher_messages(ui, theme);
                if self.afficher_page_supprimee(ui, theme) {
                    return;
                }
                // Section (ou portefeuille) fermée à clé : le formulaire de son coffre, rien de
                // ses pages (FR-111).
                if let Some(section) = self
                    .section()
                    .and_then(|s| s.id.clone())
                    .filter(|id| self.verrouille(id))
                {
                    ruban::afficher_grise(ui, theme);
                    let phrase = deverrouillage::phrase(&self.items, &section, "section");
                    if let Some(mot_de_passe) = self.deverrouillage.formulaire(ui, theme, &section, &phrase) {
                        self.deverrouiller(&section, mot_de_passe);
                    }
                    return;
                }
                let Some(id) = self.choix.page.clone() else {
                    ruban::afficher_grise(ui, theme);
                    let texte = if self.arbo.portefeuilles.is_empty() {
                        "Aucun portefeuille : créez-en un dans la colonne de gauche."
                    } else {
                        "Aucune page dans cette section."
                    };
                    ui.add_space(24.0);
                    ui.vertical_centered(|ui| {
                        ui.label(RichText::new(texte).color(theme.texte_attenue));
                    });
                    return;
                };
                // D-048 : coffre refermé avec du texte non écrit : le formulaire recouvre la page,
                // le texte attend en mémoire et s'écrit chiffré au déverrouillage.
                if !self.verrouille(&id)
                    && let Some(ed) = self.editeur.as_mut().filter(|e| e.id() == id)
                {
                    let dossier = self.magasin.emplacement().racine().to_owned();
                    ed.afficher(ui, theme, &mut self.images, &dossier);
                    self.relever_editeur();
                    return;
                }
                if self.verrouille(&id) {
                    ruban::afficher_grise(ui, theme);
                    let phrase = deverrouillage::phrase(&self.items, &id, "page");
                    if let Some(mot_de_passe) = self.deverrouillage.formulaire(ui, theme, &id, &phrase) {
                        self.deverrouiller(&id, mot_de_passe);
                    }
                }
            });
        // F6 n'arrive sur la page que si son éditeur est affiché (il prend alors le focus).
        if self.editeur_visible() {
            self.reperes
                .noter_rect(super::panneaux::Panneau::Page, reponse.response.rect);
        }
    }

    /// L'éditeur est-il à l'écran : page ouverte non recouverte par un formulaire de coffre, ou
    /// page supprimée ailleurs dont le coffre est ouvert.
    fn editeur_visible(&self) -> bool {
        let Some(ed) = self.editeur.as_ref() else {
            return false;
        };
        if ed.supprimee() {
            return ed.porteur().is_none_or(|p| self.trousseau.est_ouvert(p));
        }
        self.choix.page.as_deref() == Some(ed.id()) && !self.verrouille(ed.id())
    }

    /// Page supprimée ailleurs au premier plan (D-046) ; faux s'il n'y en a pas. Protégée et coffre
    /// fermé : ni son texte ni son titre, seulement le bandeau et le formulaire du coffre.
    fn afficher_page_supprimee(&mut self, ui: &mut egui::Ui, theme: &Theme) -> bool {
        let Some(porteur) = self
            .editeur
            .as_ref()
            .filter(|e| e.supprimee())
            .map(|e| e.porteur().map(str::to_owned))
        else {
            return false;
        };
        let ferme = porteur.as_deref().is_some_and(|p| !self.trousseau.est_ouvert(p));
        if ferme {
            ruban::afficher_grise(ui, theme);
            if let Some(ed) = self.editeur.as_mut() {
                ed.bandeau_supprimee(ui, theme);
            }
            if let Some(p) = porteur.filter(|p| self.item(p).is_some()) {
                let phrase = deverrouillage::phrase(&self.items, &p, "page");
                if let Some(mot_de_passe) = self.deverrouillage.formulaire(ui, theme, &p, &phrase) {
                    self.deverrouiller(&p, mot_de_passe);
                }
            }
        } else if let Some(ed) = self.editeur.as_mut() {
            let dossier = self.magasin.emplacement().racine().to_owned();
            ed.afficher(ui, theme, &mut self.images, &dossier);
        }
        self.relever_editeur();
        true
    }

    /// Bandeau d'erreur ou d'information (fermable).
    fn afficher_messages(&mut self, ui: &mut egui::Ui, theme: &Theme) {
        for (erreur, texte) in [(true, self.erreur.clone()), (false, self.message.clone())] {
            let Some(texte) = texte else { continue };
            let mut fermer = false;
            egui::Frame::NONE
                .inner_margin(egui::Margin::symmetric(12, 4))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let couleur = if erreur {
                            theme.erreur
                        } else {
                            theme.texte_secondaire
                        };
                        ui.label(RichText::new(texte).color(couleur));
                        fermer = crate::icones::bouton_croix(ui, theme, "Fermer le message").clicked();
                    });
                });
            if fermer {
                if erreur {
                    self.erreur = None;
                } else {
                    self.message = None;
                }
            }
        }
    }
}
