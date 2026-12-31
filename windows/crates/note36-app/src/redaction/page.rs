//! Éditeur d'une page de la vue complète (FR-057, FR-058), widget autonome : il prend un
//! [`Item`] et le [`Trousseau`] qui ouvre son contenu, et s'affiche dans tout l'espace qu'on lui
//! donne. La colonne des pages (FR-055) le crée pour la page choisie et le garde tant qu'elle
//! reste ouverte.
//!
//! Le texte est une zone de rédaction en mode page ([`Redaction::en_page`]) : mêmes gestes,
//! même historique et mêmes tableaux que les notes rapides ; seul le rendu change
//! ([`vue_page`]). Une sélection qui efface des tableaux ou des images les emporte (FR-147).
//!
//! Enregistrement (FR-058, mêmes règles que FR-039) : 400 ms après la dernière modification,
//! [`EditeurPage::a_ecrire`] rend une [`DemandeEcriture`] que le propriétaire fait exécuter
//! (`Operations::enregistrer_page`, sur le fil d'écriture ou sur place avec
//! [`EditeurPage::ecrire_sur_place`]) et dont il rend l'issue à [`EditeurPage::reponse`] :
//! écrite, fusionnée avec un changement d'ailleurs (le texte fusionné s'affiche), conflit
//! (bandeau « modifiée ailleurs » : Recharger après confirmation / Garder la mienne, rien
//! d'écrasé sans choix) ou échec (bandeau rouge, nouvel essai toutes les 5 s). Un changement
//! fait ailleurs ([`EditeurPage::changement_externe`]) recharge la page s'il n'y a rien en
//! attente ici ; sinon la prochaine écriture fusionne.
//!
//! Titre (FR-118) : modifiable dans l'en-tête ; le titre validé est relevé par
//! [`EditeurPage::titre_valide`] et écrit par le propriétaire (fil d'écriture).
//!
//! Page supprimée ailleurs avec du texte non écrit (D-046, FR-118) :
//! [`EditeurPage::noter_suppression`] ; plus aucune écriture n'est tentée, le bandeau « Cette page
//! a été supprimée ailleurs » propose « Recréer la page » ou « Abandonner mes modifications »
//! (confirmé) ; le choix est relevé par [`EditeurPage::choix_suppression`]. Le texte reste dans
//! l'éditeur tant que l'utilisateur n'a pas choisi : aucune perte silencieuse.

use std::path::Path;
use std::time::{Duration, Instant};

use egui::{Id, RichText, Ui};
use note36_core::lignes::Document;
use note36_core::modele::{Block, Item};
use note36_core::operations::{ErreurOperation, Operations};
use note36_core::rapide::{Enregistrement, VersionRapide};
use note36_core::trousseau::Trousseau;

mod insertion;

// Branchés dans la vue complète avec l'éditeur de page (FR-055).
#[allow(unused_imports)]
pub use insertion::{DemandeImage, InsertionImages, TravailImage};
#[cfg(test)]
pub use insertion::{PressePapiers, simuler_fichiers_choisis, simuler_presse_papiers};

use super::ruban::{self, ActionRuban};
use super::vue_page::{self, EnTete};
use super::{BANDEAU, Note, Redaction};
use crate::images::{Images, Proprietaire};
use crate::theme::Theme;

/// Calme après la dernière modification avant d'écrire (comme Android, FR-039).
pub const DELAI_ECRITURE: Duration = Duration::from_millis(400);
/// Attente avant un nouvel essai après un échec d'écriture.
pub const DELAI_NOUVEL_ESSAI: Duration = Duration::from_secs(5);

/// Une écriture à faire : `Operations::enregistrer_page(id, blocs, &origine, forcer)`.
#[derive(Debug, Clone)]
pub struct DemandeEcriture {
    pub id: String,
    pub blocs: Vec<Block>,
    pub origine: VersionRapide,
    /// « Garder la mienne » : la version locale remplace celle d'ailleurs montrée.
    pub forcer: bool,
    /// Génération du texte envoyée (à rendre avec la réponse).
    pub generation: u64,
}

/// Choix fait dans le bandeau d'une page supprimée ailleurs (D-046).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChoixSuppression {
    /// Recréer la page dans sa section, avec le contenu de l'éditeur.
    Recreer,
    /// Abandonner les modifications (confirmé) : l'éditeur se ferme sans rien écrire.
    Abandonner,
}

/// Ce qu'il faut pour recréer une page supprimée ailleurs (D-046).
#[derive(Debug, Clone, PartialEq)]
pub struct Recreation {
    /// Identifiant de la page supprimée.
    pub ancienne: String,
    /// Dossier où elle était rangée (sa section ou son groupe).
    pub parent: Option<String>,
    /// Porteur de sa protection (`lockOwnerId`) : la page recréée doit avoir le même (D-028).
    pub porteur: Option<String>,
    pub titre: String,
    pub blocs: Vec<Block>,
}

/// État de l'enregistrement de la page (point, barre d'état).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EtatPage {
    Enregistree,
    EnAttente,
    EnCours,
    /// Modifiée ailleurs, différemment aux mêmes endroits : en attente du choix.
    Conflit,
}

/// Texte d'une page pour l'éditeur : une page sans bloc (créée vide par l'IA, venue d'ailleurs)
/// offre un paragraphe vide où écrire (FR-121). Rien n'est écrit tant qu'on n'y a pas tapé :
/// la page reste « enregistrée ».
fn document_de_page(corps: &[Block]) -> Document {
    if corps.is_empty() {
        Document::depuis_blocs(vec![Block {
            genre: note36_core::modele::BlockType::Text,
            ..Block::default()
        }])
    } else {
        Document::depuis_blocs(corps.to_vec())
    }
}

/// Une page ouverte dans la vue complète.
pub struct EditeurPage {
    redaction: Redaction,
    id: String,
    cree: i64,
    modifie: i64,
    synchro: String,
    /// Génération du texte au dernier enregistrement (ou à l'ouverture).
    enregistree: u64,
    /// Version d'où partent les modifications locales.
    origine: VersionRapide,
    /// Génération vue à l'image précédente et instant de la dernière modification.
    generation_vue: u64,
    derniere_modification: Option<Instant>,
    /// Écriture envoyée, en attente de sa réponse (blocs envoyés compris).
    en_vol: Option<DemandeEcriture>,
    /// Version d'ailleurs en conflit avec la version locale.
    conflit: Option<VersionRapide>,
    confirmer_rechargement: bool,
    /// « Garder la mienne » choisi : la prochaine écriture force.
    forcer: bool,
    /// Dernier échec d'écriture : raison et instant.
    echec: Option<(String, Instant)>,
    /// Insertion d'images branchée (FR-063) : le propriétaire exécute les écritures d'images
    /// ([`EditeurPage::a_poser_image`]).
    images_possibles: bool,
    images: insertion::InsertionImages,
    /// Dossier et porteur de protection de la page (recréation, D-046).
    parent: Option<String>,
    porteur: Option<String>,
    /// Titre validé dans l'en-tête, pas encore relevé par le propriétaire (FR-118).
    titre_valide: Option<String>,
    /// Supprimée ailleurs alors que du texte n'était pas écrit (D-046).
    supprimee: bool,
    confirmer_abandon: bool,
    /// Choix du bandeau de suppression, pas encore relevé.
    choix_suppression: Option<ChoixSuppression>,
    /// Recréation envoyée : génération et blocs envoyés.
    recreation: Option<(u64, Vec<Block>)>,
    /// Recréation refusée : raison montrée dans le bandeau.
    refus_recreation: Option<String>,
}

// Branché dans la vue complète par la colonne des pages (FR-055, agent cœur).
#[allow(dead_code)]
impl EditeurPage {
    /// Ouvre la page `item` ; `None` si son contenu est chiffré et que son coffre est fermé
    /// (FR-043 : l'écran de déverrouillage s'affiche à sa place).
    pub fn ouvrir(item: &Item, trousseau: &Trousseau) -> Option<Self> {
        let origine = VersionRapide::de(item, trousseau)?;
        let en_tete = EnTete {
            titre: item.title.clone(),
            info: vue_page::ligne_info(item.created_at, item.updated_at, ""),
            ..EnTete::default()
        };
        let mut redaction = Redaction::en_page(document_de_page(&origine.corps), en_tete);
        // « Enregistrer l'image sous… » d'une page protégée prévient (revue de FR-137).
        redaction.signaler_note_protegee(item.est_protege());
        let enregistree = redaction.edition.generation;
        Some(EditeurPage {
            redaction,
            id: item.id.clone(),
            cree: item.created_at,
            modifie: item.updated_at,
            synchro: String::new(),
            enregistree,
            origine,
            generation_vue: enregistree,
            derniere_modification: None,
            en_vol: None,
            conflit: None,
            confirmer_rechargement: false,
            forcer: false,
            echec: None,
            images_possibles: false,
            images: insertion::InsertionImages::default(),
            parent: item.parent_id.clone(),
            porteur: item.lock_owner_id.clone(),
            titre_valide: None,
            supprimee: false,
            confirmer_abandon: false,
            choix_suppression: None,
            recreation: None,
            refus_recreation: None,
        })
    }

    /// Titre affiché dans l'en-tête.
    pub fn titre(&self) -> String {
        self.redaction
            .page
            .as_ref()
            .map(|e| e.titre.clone())
            .unwrap_or_default()
    }

    /// Titre validé dans l'en-tête depuis le dernier relevé (FR-118) : à faire écrire par le fil
    /// d'écriture du propriétaire. Jamais vide.
    pub fn titre_valide(&mut self) -> Option<String> {
        self.titre_valide.take()
    }

    /// La page est quittée (autre page choisie) : une saisie du titre encore ouverte est
    /// validée — son champ, qui n'est plus affiché, ne verrait jamais sa perte de focus (revue
    /// de FR-118). Rend le titre à écrire, comme [`Self::titre_valide`].
    pub fn terminer_titre(&mut self) -> Option<String> {
        if let Some(en_tete) = self.redaction.en_tete_mut() {
            en_tete.finir_saisie(true);
            if let Some(titre) = en_tete.valide.take() {
                self.titre_valide = Some(titre);
            }
        }
        self.titre_valide()
    }

    /// Porteur de la protection de la page (`lockOwnerId`), tel que vu en dernier.
    pub fn porteur(&self) -> Option<&str> {
        self.porteur.as_deref()
    }

    /// La page a disparu des données (supprimée ailleurs) : si du texte n'est pas écrit, plus
    /// aucune écriture n'est tentée et le bandeau de D-046 attend un choix. Rend vrai si la page
    /// est désormais tenue pour supprimée.
    pub fn noter_suppression(&mut self) -> bool {
        if self.non_ecrite() {
            self.supprimee = true;
        }
        self.supprimee
    }

    /// Supprimée ailleurs, en attente du choix de l'utilisateur (D-046).
    pub fn supprimee(&self) -> bool {
        self.supprimee
    }

    /// Attendre ne fera pas écrire cette page (fermeture, FR-118) : du texte reste non écrit et
    /// elle est en échec d'écriture, en conflit ou supprimée ailleurs — jamais pendant la
    /// préparation ou l'écriture d'une image, ni avant l'envoi de la page.
    pub fn bloquee(&self) -> bool {
        self.non_ecrite()
            && self.en_vol.is_none()
            && !self.images_en_attente()
            && (self.conflit.is_some() || self.echec.is_some() || self.supprimee)
    }

    /// Nouvel essai d'écriture tout de suite (coffre rouvert, D-048) : l'attente de 5 s après un
    /// échec est levée.
    pub fn nouvel_essai(&mut self) {
        self.echec = None;
    }

    /// Ferme l'éditeur en mettant à zéro, au mieux, le texte déchiffré (page protégée quittée ou
    /// reverrouillée, D-048 ; comme `onglets::protection::effacer_texte`). Restent hors
    /// d'atteinte sans `unsafe` : l'historique d'annulation et les mises en page d'egui.
    pub fn effacer(mut self) {
        use zeroize::Zeroize;
        let doc = std::mem::replace(
            &mut self.redaction.edition.doc,
            Document::depuis_blocs(Vec::new()),
        );
        for mut bloc in doc.en_blocs() {
            bloc.text.zeroize();
        }
        for mut bloc in std::mem::take(&mut self.origine.corps) {
            bloc.text.zeroize();
        }
        if let Some(mut envoyee) = self.en_vol.take() {
            for bloc in &mut envoyee.blocs {
                bloc.text.zeroize();
            }
        }
    }

    /// Choix fait dans le bandeau de suppression depuis le dernier relevé.
    pub fn choix_suppression(&mut self) -> Option<ChoixSuppression> {
        self.choix_suppression.take()
    }

    /// Choisit dans le bandeau de suppression (clic, ou essais).
    pub fn choisir_suppression(&mut self, choix: ChoixSuppression) {
        if self.supprimee {
            self.choix_suppression = Some(choix);
        }
    }

    /// Lance la recréation : rend ce qu'il faut écrire, `None` si la page n'est pas supprimée,
    /// qu'une écriture ou une recréation est déjà en cours.
    pub fn demander_recreation(&mut self) -> Option<Recreation> {
        if !self.supprimee || self.recreation.is_some() || self.en_vol.is_some() {
            return None;
        }
        let blocs = self.blocs();
        self.recreation = Some((self.redaction.edition.generation, blocs.clone()));
        self.refus_recreation = None;
        Some(Recreation {
            ancienne: self.id.clone(),
            parent: self.parent.clone(),
            porteur: self.porteur.clone(),
            titre: self.titre(),
            blocs,
        })
    }

    /// Recréation en cours (réponse du fil attendue).
    pub fn recreation_en_cours(&self) -> bool {
        self.recreation.is_some()
    }

    /// Recréation réussie : l'éditeur passe sur la nouvelle page `id`, écrite avec `version` ;
    /// ce qui a été tapé depuis l'envoi reste à écrire (fusion normale).
    pub fn recreee(
        &mut self,
        id: String,
        parent: Option<String>,
        porteur: Option<String>,
        version: VersionRapide,
    ) {
        let Some((generation, _)) = self.recreation.take() else {
            return;
        };
        self.id = id;
        self.parent = parent;
        self.porteur = porteur;
        self.supprimee = false;
        self.confirmer_abandon = false;
        self.echec = None;
        self.conflit = None;
        self.forcer = false;
        self.cree = version.modifie_le;
        self.modifie = version.modifie_le;
        self.definir_titre(&version.titre);
        self.origine = version;
        self.enregistree = generation;
        self.rafraichir_en_tete();
    }

    /// Recréation refusée (coffre fermé, protection qui serait perdue…) : rien n'est écrit, le
    /// texte reste ; la raison s'affiche dans le bandeau.
    pub fn recreation_refusee(&mut self, raison: String) {
        self.recreation = None;
        self.refus_recreation = Some(raison);
    }

    /// Identifiant de la page affichée.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// La page a été réunie à son double (D-066) : même contenu, nouvel identifiant.
    pub fn reunie(&mut self, id: String) {
        self.id = id;
    }

    /// Propriétaire des images de la page dans le cache [`Images`] : à libérer
    /// (`Images::liberer`) quand la page se ferme.
    pub fn proprietaire(&self) -> Proprietaire {
        Id::new(("36note-page", self.id.as_str()))
    }

    /// État de synchronisation montré dans l'en-tête (« Synchronisée », « En attente »…).
    pub fn definir_synchro(&mut self, etat: &str) {
        if self.synchro != etat {
            self.synchro = etat.to_owned();
            self.rafraichir_en_tete();
        }
    }

    /// Nouveau titre (renommée depuis la colonne des pages).
    pub fn definir_titre(&mut self, titre: &str) {
        if let Some(e) = self.redaction.en_tete_mut() {
            e.titre = titre.to_owned();
        }
    }

    fn rafraichir_en_tete(&mut self) {
        let info = vue_page::ligne_info(self.cree, self.modifie, &self.synchro);
        if let Some(e) = self.redaction.en_tete_mut() {
            e.info = info;
        }
    }

    /// Affiche la page dans tout l'espace restant de `ui` (bandeaux d'enregistrement, fond
    /// d'édition, page collée à gauche) et traite la saisie. `dossier` : dossier des données, pour
    /// copier une image.
    pub fn afficher(&mut self, ui: &mut Ui, theme: &Theme, images: &mut Images, dossier: &Path) {
        let cadre_page = ui.max_rect();
        let survoles = self.sources_d_images(ui, cadre_page);
        let mut etat = self.redaction.etat_ruban();
        etat.image = self.images_possibles;
        match ruban::afficher(ui, theme, &etat) {
            Some(ActionRuban::Image) => {
                if self.images_possibles {
                    self.choisir_images(ui.ctx());
                }
            }
            Some(action) => {
                // « Coller » demande aussi l'image du presse-papiers (`demander_collage_image`),
                // prise à l'image suivante par `sources_d_images`.
                self.redaction.agir_ruban(ui.ctx(), action, ui.input(|i| i.time));
            }
            None => {}
        }
        self.bandeaux(ui, theme);
        let proprietaire = self.proprietaire();
        let id = self.id.clone();
        let note = Note {
            id: &id,
            images,
            proprietaire,
            dossier,
        };
        self.redaction.afficher_page(ui, theme, Some(note));
        if let Some(titre) = self.redaction.page.as_mut().and_then(|e| e.valide.take()) {
            self.titre_valide = Some(titre);
        }
        self.gestes_d_images(ui.ctx(), dossier);
        if survoles {
            // Fichiers survolés : la page les recevra.
            ui.painter().rect_stroke(
                cadre_page.shrink(2.0),
                4.0,
                egui::Stroke::new(2.0_f32, theme.accent),
                egui::StrokeKind::Inside,
            );
        }
        if self.images_en_attente() {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(100));
        }
        self.suivre_modifications(Instant::now());
    }

    /// Branche l'insertion d'images (FR-063 : bouton Image, Ctrl+V d'une image, fichiers
    /// déposés) et leurs gestes qui écrivent (rotation, FR-064). Le propriétaire fait alors
    /// exécuter [`EditeurPage::a_poser_image`] par son fil d'écriture.
    pub fn autoriser_images(&mut self, oui: bool) {
        self.images_possibles = oui;
    }

    /// Note l'instant de la dernière modification (l'écriture attend 400 ms de calme).
    pub fn suivre_modifications(&mut self, maintenant: Instant) {
        let generation = self.redaction.edition.generation;
        if generation != self.generation_vue {
            self.generation_vue = generation;
            self.derniere_modification = Some(maintenant);
        }
    }

    /// La page a-t-elle changé depuis son ouverture ou son dernier enregistrement ?
    pub fn modifiee(&self) -> bool {
        self.redaction.edition.generation != self.enregistree
    }

    /// Reste-t-il du texte non écrit ? (la fenêtre ne doit pas se fermer sans prévenir)
    pub fn non_ecrite(&self) -> bool {
        self.modifiee() || self.en_vol.is_some() || self.images_en_attente()
    }

    /// État du point de la page.
    pub fn etat(&self) -> EtatPage {
        if self.conflit.is_some() {
            EtatPage::Conflit
        } else if self.en_vol.is_some() {
            EtatPage::EnCours
        } else if self.modifiee() {
            EtatPage::EnAttente
        } else {
            EtatPage::Enregistree
        }
    }

    /// Contenu à enregistrer (blocs Android, tout ce qui n'a pas été touché est intact).
    pub fn blocs(&self) -> Vec<Block> {
        self.redaction.edition.doc.vers_blocs()
    }

    /// Le contenu vient d'être enregistré à `modifie_ms` : l'heure de l'en-tête suit.
    pub fn marquer_enregistree(&mut self, modifie_ms: i64) {
        self.enregistree = self.redaction.edition.generation;
        self.modifie = modifie_ms;
        self.rafraichir_en_tete();
    }

    /// Écriture due à `maintenant` (400 ms de calme, 5 s après un échec, tout de suite si
    /// `presse` — fermeture, bascule de mode) ; `None` s'il n'y a rien à écrire, qu'une
    /// écriture est déjà en cours ou qu'un conflit attend le choix de l'utilisateur. La demande
    /// rendue est « en vol » jusqu'à [`EditeurPage::reponse`].
    pub fn a_ecrire(&mut self, maintenant: Instant, presse: bool) -> Option<DemandeEcriture> {
        // Page supprimée ailleurs : plus rien n'est écrit sans le choix de l'utilisateur (D-046).
        if !self.modifiee() || self.en_vol.is_some() || self.conflit.is_some() || self.supprimee {
            return None;
        }
        // Glisser d'une image en cours (FR-126) : une seule écriture, au relâchement.
        if !presse && self.redaction.geste_image_en_cours() {
            return None;
        }
        if !presse {
            let calme = self
                .derniere_modification
                .is_none_or(|t| maintenant >= t + DELAI_ECRITURE);
            let essai = self
                .echec
                .as_ref()
                .is_none_or(|(_, t)| maintenant >= *t + DELAI_NOUVEL_ESSAI);
            if !calme || !essai {
                return None;
            }
        }
        let demande = DemandeEcriture {
            id: self.id.clone(),
            blocs: self.blocs(),
            origine: self.origine.clone(),
            forcer: self.forcer,
            generation: self.redaction.edition.generation,
        };
        self.en_vol = Some(demande.clone());
        Some(demande)
    }

    /// Issue d'une écriture demandée par [`EditeurPage::a_ecrire`].
    pub fn reponse(&mut self, issue: Result<Enregistrement, ErreurOperation>, maintenant: Instant) {
        let Some(envoyee) = self.en_vol.take() else {
            return;
        };
        let inchangee = self.redaction.edition.generation == envoyee.generation;
        match issue {
            Ok(Enregistrement::Ecrite(version)) => {
                self.forcer = false;
                self.echec = None;
                self.origine = version;
                self.modifie = self.origine.modifie_le;
                if inchangee {
                    self.enregistree = envoyee.generation;
                }
                self.rafraichir_en_tete();
            }
            Ok(Enregistrement::Fusionnee(version)) => {
                self.forcer = false;
                self.echec = None;
                if inchangee {
                    // Le texte fusionné (changement d'ailleurs compris) s'affiche.
                    self.recharger(version);
                } else {
                    // Frappes pendant l'écriture : elles restent ; la prochaine écriture part
                    // du texte envoyé et fusionne de nouveau avec la version écrite.
                    self.origine = VersionRapide {
                        corps: envoyee.blocs,
                        ..version
                    };
                    self.modifie = self.origine.modifie_le;
                    self.rafraichir_en_tete();
                }
            }
            Ok(Enregistrement::Conflit { ailleurs }) => {
                self.echec = None;
                self.conflit = Some(ailleurs);
            }
            Err(e) => {
                self.echec = Some((e.to_string(), maintenant));
            }
        }
    }

    /// Fait l'écriture due sur place (sous le verrou du magasin, sur le fil appelant) ; vrai
    /// s'il ne reste rien à écrire.
    pub fn ecrire_sur_place(&mut self, ops: &Operations<'_>, maintenant: Instant, presse: bool) -> bool {
        if let Some(d) = self.a_ecrire(maintenant, presse) {
            let issue = ops.enregistrer_page(&d.id, d.blocs, &d.origine, d.forcer);
            self.reponse(issue, maintenant);
        }
        !self.non_ecrite()
    }

    /// La page a changé ailleurs (veille du magasin, synchro, connecteur IA) : rechargée s'il
    /// n'y a rien en attente ici (curseur gardé au plus près) ; sinon la prochaine écriture
    /// fusionne, ou montre le conflit. Rien si la page est verrouillée ou déjà à jour.
    pub fn changement_externe(&mut self, item: &Item, trousseau: &Trousseau) {
        self.parent = item.parent_id.clone();
        self.porteur = item.lock_owner_id.clone();
        let Some(disque) = VersionRapide::de(item, trousseau) else {
            return;
        };
        if disque == self.origine {
            return;
        }
        self.definir_titre(&disque.titre);
        if !self.non_ecrite() && self.conflit.is_none() {
            self.recharger(disque);
        }
    }

    /// Remplace le texte par cette version, curseur, sélection et cellule en saisie gardés sur
    /// leur texte (`Redaction::remplacer_document`) ; la page est de nouveau « enregistrée ».
    fn recharger(&mut self, version: VersionRapide) {
        self.redaction
            .remplacer_document(document_de_page(&version.corps));
        self.enregistree = self.redaction.edition.generation;
        self.generation_vue = self.enregistree;
        self.modifie = version.modifie_le;
        let titre = version.titre.clone();
        self.origine = version;
        self.conflit = None;
        self.confirmer_rechargement = false;
        self.forcer = false;
        self.echec = None;
        self.definir_titre(&titre);
        self.rafraichir_en_tete();
    }

    /// « Recharger » confirmé : la version d'ailleurs remplace la version locale.
    pub fn recharger_conflit(&mut self) {
        if let Some(ailleurs) = self.conflit.take() {
            self.recharger(ailleurs);
        }
    }

    /// « Garder la mienne » : la version locale sera écrite à la place de celle d'ailleurs
    /// montrée (une version encore plus récente revient en conflit).
    pub fn garder_la_mienne(&mut self) {
        if let Some(ailleurs) = self.conflit.take() {
            self.origine = ailleurs;
            self.forcer = true;
            self.derniere_modification = None;
        }
    }

    /// Bandeaux « Enregistrement impossible » et « Cette page a été modifiée ailleurs ».
    fn bandeaux(&mut self, ui: &mut Ui, theme: &Theme) {
        if let Some(message) = self.avis_image() {
            let texte = format!("Image : {message}");
            egui::Frame::new()
                .fill(theme.erreur)
                .inner_margin(egui::Margin::symmetric(12, 3))
                .show(ui, |ui| {
                    ui.set_min_size(egui::vec2(ui.available_width(), BANDEAU - 6.0));
                    ui.label(RichText::new(texte).color(theme.accent_texte));
                });
        }
        if let Some((raison, _)) = &self.echec {
            let texte = format!("Enregistrement impossible : {raison}. Nouvel essai dans quelques secondes.");
            egui::Frame::new()
                .fill(theme.erreur)
                .inner_margin(egui::Margin::symmetric(12, 3))
                .show(ui, |ui| {
                    ui.set_min_size(egui::vec2(ui.available_width(), BANDEAU - 6.0));
                    ui.label(RichText::new(texte).color(theme.accent_texte));
                });
        }
        if self.supprimee {
            self.bandeau_supprimee(ui, theme);
            return;
        }
        if self.conflit.is_none() {
            return;
        }
        let (mut recharger, mut garder, mut confirmer, mut annuler) = (false, false, false, false);
        egui::Frame::new()
            .fill(theme.fond_ruban)
            .inner_margin(egui::Margin::symmetric(12, 3))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    if self.confirmer_rechargement {
                        ui.label("Vos modifications de cette page seront perdues.");
                        confirmer = ui.button("Recharger quand même").clicked();
                        annuler = ui.button("Annuler").clicked();
                    } else {
                        ui.label("Cette page a été modifiée ailleurs.");
                        recharger = ui.button("Recharger").clicked();
                        garder = ui.button("Garder la mienne").clicked();
                    }
                });
            });
        if recharger {
            self.confirmer_rechargement = true;
        }
        if annuler {
            self.confirmer_rechargement = false;
        }
        if confirmer {
            self.recharger_conflit();
        }
        if garder {
            self.garder_la_mienne();
        }
    }

    /// Bandeau « Cette page a été supprimée ailleurs » (D-046) : « Recréer la page » ou
    /// « Abandonner mes modifications », confirmé.
    pub fn bandeau_supprimee(&mut self, ui: &mut Ui, theme: &Theme) {
        let (mut recreer, mut abandonner, mut confirmer, mut annuler) = (false, false, false, false);
        egui::Frame::new()
            .fill(theme.fond_ruban)
            .inner_margin(egui::Margin::symmetric(12, 3))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    if self.confirmer_abandon {
                        ui.label("Vos modifications de cette page seront perdues.");
                        confirmer = ui.button("Abandonner quand même").clicked();
                        annuler = ui.button("Annuler").clicked();
                    } else if self.recreation.is_some() {
                        ui.label("Recréation de la page…");
                    } else {
                        ui.label("Cette page a été supprimée ailleurs.");
                        recreer = ui
                            .add_enabled(self.en_vol.is_none(), egui::Button::new("Recréer la page"))
                            .on_hover_text("Nouvelle page dans la même section, avec ce texte")
                            .clicked();
                        abandonner = ui.button("Abandonner mes modifications").clicked();
                    }
                });
                if let Some(raison) = &self.refus_recreation {
                    ui.label(RichText::new(raison).color(theme.erreur));
                }
            });
        if recreer {
            self.choisir_suppression(ChoixSuppression::Recreer);
        }
        if abandonner {
            self.confirmer_abandon = true;
        }
        if annuler {
            self.confirmer_abandon = false;
        }
        if confirmer {
            self.confirmer_abandon = false;
            self.choisir_suppression(ChoixSuppression::Abandonner);
        }
    }

    /// La zone de rédaction de la page (ruban de la vue complète, FR-059 / FR-060).
    pub fn redaction_mut(&mut self) -> &mut Redaction {
        &mut self.redaction
    }
}

#[cfg(test)]
mod tests {
    /// Taille et déplacement des images à la souris et au clavier (FR-126).
    mod tests_images;
    mod tests_taille_origine;
    use super::*;
    use crate::mode::Mode;
    use crate::theme::Prereglage;
    use egui::epaint::{Shape, TextShape};
    use egui::{Context, RawInput, Rect, pos2, vec2};
    use note36_core::modele::{BlockType, Note36Document, StyleSpan, TableData};

    fn theme() -> Theme {
        Prereglage::Sombre.theme(Mode::Complete)
    }

    fn dossier_jetable() -> std::path::PathBuf {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        std::env::temp_dir().join(format!("36note-essai-page-{}-{unique}", std::process::id()))
    }

    fn aplatir(forme: Shape, sortie: &mut Vec<TextShape>) {
        match forme {
            Shape::Vec(v) => v.into_iter().for_each(|f| aplatir(f, sortie)),
            Shape::Text(t) => sortie.push(t),
            _ => {}
        }
    }

    /// Affiche la page `p` sur un écran `largeur` × `hauteur` ; textes peints.
    fn afficher(ctx: &Context, p: &mut EditeurPage, largeur: f32, hauteur: f32) -> Vec<TextShape> {
        let dossier = dossier_jetable();
        let mut images = Images::nouvelles(dossier.clone());
        let t = theme();
        let entree = RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(largeur, hauteur))),
            ..Default::default()
        };
        let sortie = ctx.run(entree, |ctx| {
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ctx, |ui| p.afficher(ui, &t, &mut images, &dossier));
        });
        let mut textes = Vec::new();
        for c in sortie.shapes {
            aplatir(c.shape, &mut textes);
        }
        textes
    }

    fn page(titre: &str, blocs: Vec<Block>) -> EditeurPage {
        let item = Item {
            title: titre.into(),
            blocks: blocs,
            created_at: 1_797_494_400_000,
            updated_at: 1_797_685_500_000,
            ..Item::default()
        };
        let Some(p) = EditeurPage::ouvrir(&item, &Trousseau::nouveau()) else {
            panic!("note en clair")
        };
        p
    }

    fn texte(t: &str, genre: BlockType) -> Block {
        Block {
            genre,
            text: t.into(),
            ..Block::default()
        }
    }

    /// Deux images, pour que la mise en page des lignes visibles soit faite.
    fn deux_images(ctx: &Context, p: &mut EditeurPage, largeur: f32, hauteur: f32) -> Vec<TextShape> {
        afficher(ctx, p, largeur, hauteur);
        afficher(ctx, p, largeur, hauteur)
    }

    #[test]
    fn en_tete_et_page_collees_a_gauche() {
        let ctx = Context::default();
        let mut p = page(
            "Courses de la semaine",
            vec![texte("Une ligne de texte.", BlockType::Text)],
        );
        p.definir_synchro("Synchronisée");
        let textes = deux_images(&ctx, &mut p, 1400.0, 700.0);
        let titre = textes
            .iter()
            .find(|t| t.galley.job.text == "Courses de la semaine")
            .map(|t| (t.pos, t.galley.job.sections[0].format.font_id.size));
        let Some((pos_titre, taille_titre)) = titre else {
            panic!("titre peint")
        };
        assert_eq!(taille_titre, vue_page::TAILLE_TITRE);
        let info = textes
            .iter()
            .find(|t| t.galley.job.text == "17 décembre 2026 · modifiée à 14:05 · Synchronisée");
        assert!(
            info.is_some_and(|i| i.pos.y > pos_titre.y),
            "ligne d'information sous le titre"
        );
        let Some(ligne) = textes.iter().find(|t| t.galley.job.text == "Une ligne de texte.") else {
            panic!("texte peint")
        };
        assert!(ligne.pos.y > pos_titre.y + vue_page::TAILLE_TITRE);
        // FR-125 : page collée à gauche, plus centrée : texte à 24 px du bord, largeur de
        // lecture de 780 px qui s'étend vers la droite.
        let gauche = ligne.pos.x;
        assert!(
            (gauche - vue_page::RETRAIT_GAUCHE).abs() < 0.5,
            "bord du texte : {gauche}"
        );
        assert_eq!(pos_titre.x, gauche, "titre aligné sur le texte");
        assert_eq!(
            ligne.galley.job.sections[0].format.font_id.family,
            egui::FontFamily::Proportional
        );
        assert!((ligne.galley.job.wrap.max_width - vue_page::LARGEUR_TEXTE_MAX).abs() < 0.5);
        // Fenêtre étroite : même bord gauche, la largeur se réduit à droite.
        let textes = deux_images(&ctx, &mut p, 500.0, 700.0);
        let Some(ligne) = textes.iter().find(|t| t.galley.job.text == "Une ligne de texte.") else {
            panic!("texte peint")
        };
        assert!((ligne.pos.x - vue_page::RETRAIT_GAUCHE).abs() < 0.5);
        // FR-127 : exactement la largeur de la vue moins les deux retraits (le ruban ne
        // l'élargit plus : 513 points pour une vue de 500 avant FR-127).
        let largeur = ligne.galley.job.wrap.max_width;
        let attendue = 500.0 - vue_page::RETRAIT_GAUCHE - vue_page::RETRAIT_DROIT;
        assert!((largeur - attendue).abs() < 1e-3, "{largeur}");
    }

    /// Bords géométriques d'une forme (sans l'épaisseur des traits) : rectangle, segment,
    /// chemin, cercle ; le texte par ses glyphes.
    fn bords(forme: &Shape) -> Option<Rect> {
        let r = match forme {
            Shape::Rect(r) => r.rect,
            Shape::LineSegment { points, .. } => Rect::from_two_pos(points[0], points[1]),
            Shape::Path(p) => Rect::from_points(&p.points),
            Shape::Circle(c) => Rect::from_center_size(c.center, egui::Vec2::splat(2.0 * c.radius)),
            Shape::Text(t) => t.visual_bounding_rect(),
            Shape::Mesh(m) => m.calc_bounds(),
            autre => autre.visual_bounding_rect(),
        };
        r.is_finite().then_some(r)
    }

    /// FR-127 : à la largeur minimale de la fenêtre (480 points), et un peu plus large, rien de
    /// la page ne sort de la vue — ruban (ses listes déroulantes passent à la rangée suivante),
    /// titre, ligne d'information, texte — et la largeur du texte est exactement celle de la vue
    /// moins les deux retraits, à 100 % comme à 300 %.
    #[test]
    fn rien_ne_sort_d_une_vue_etroite() {
        let ctx = Context::default();
        let mut p = page(
            "Courses de la semaine pour toute la famille",
            vec![texte(
                "Une ligne de texte assez longue pour revenir à la ligne.",
                BlockType::Text,
            )],
        );
        p.definir_synchro("Synchronisée");
        let dossier = dossier_jetable();
        let mut images = Images::nouvelles(dossier.clone());
        let t = theme();
        for z in [1.0_f32, 3.0] {
            crate::redaction::definir_zoom(&ctx, z);
            for largeur in [480.0_f32, 500.0, 520.0, 640.0] {
                let mut formes = Vec::new();
                let mut occupe = 0.0_f32;
                for _ in 0..3 {
                    let entree = RawInput {
                        screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(largeur, 700.0))),
                        ..Default::default()
                    };
                    let sortie = ctx.run(entree, |ctx| {
                        egui::CentralPanel::default()
                            .frame(egui::Frame::NONE)
                            .show(ctx, |ui| {
                                p.afficher(ui, &t, &mut images, &dossier);
                                occupe = ui.min_rect().max.x;
                            });
                    });
                    formes.clear();
                    let mut pile: Vec<Shape> = sortie.shapes.into_iter().map(|c| c.shape).collect();
                    while let Some(f) = pile.pop() {
                        match f {
                            Shape::Vec(v) => pile.extend(v),
                            f => formes.push(f),
                        }
                    }
                }
                assert!(occupe <= largeur, "{z} à {largeur} : la page occupe {occupe}");
                for f in &formes {
                    if let Some(r) = bords(f) {
                        assert!(
                            r.min.x >= 0.0 && r.max.x <= largeur,
                            "{z} à {largeur} : {f:?} sort de la vue ({r:?})"
                        );
                    }
                }
                let ligne = formes.iter().find_map(|f| match f {
                    Shape::Text(t) if t.galley.job.text.starts_with("Une ligne") => {
                        Some(t.galley.job.wrap.max_width)
                    }
                    _ => None,
                });
                let attendue = largeur - vue_page::RETRAIT_GAUCHE - vue_page::RETRAIT_DROIT;
                assert_eq!(ligne, Some(attendue), "{z} à {largeur}");
            }
        }
        crate::redaction::definir_zoom(&ctx, 1.0);
        let _ = std::fs::remove_dir_all(&dossier);
    }

    /// FR-125 : à largeur de fenêtre fixe, le bord gauche du texte, du titre, de la ligne
    /// d'information, du tableau et de l'image ne bouge pas quand le zoom change (tous les
    /// crans de FR-123, 50 à 300 %) ; seule la largeur de lecture suit le zoom.
    #[test]
    fn bord_gauche_constant_a_tous_les_zooms() {
        let ctx = Context::default();
        let mut tableau = TableData::de_taille(2, 2, true);
        tableau.rows = vec![
            vec!["Fruit".into(), "Prix".into()],
            vec!["Poire".into(), "3".into()],
        ];
        let mut p = page(
            "Mélange",
            vec![
                texte("avant", BlockType::Text),
                Block {
                    genre: BlockType::Table,
                    table: Some(tableau),
                    ..Block::default()
                },
                texte("après", BlockType::Text),
            ],
        );
        p.definir_synchro("Synchronisée");
        let gauche = vue_page::RETRAIT_GAUCHE;
        for z in crate::zoom::CRANS {
            crate::redaction::definir_zoom(&ctx, z);
            let textes = deux_images(&ctx, &mut p, 1400.0, 3000.0);
            let x = |cherche: &str| {
                let t = textes.iter().find(|t| t.galley.job.text.starts_with(cherche));
                let Some(t) = t else {
                    panic!("{z} : « {cherche} » non peint")
                };
                t.pos.x
            };
            for cherche in ["Mélange", "17 décembre 2026", "avant", "après"] {
                assert!(
                    (x(cherche) - gauche).abs() < 0.5,
                    "{z} : « {cherche} » à {}",
                    x(cherche)
                );
            }
            // Le tableau part du même bord : sa première cellule juste après lui.
            let fruit = x("Fruit");
            assert!(
                (gauche..gauche + 16.0 * z).contains(&fruit),
                "{z} : tableau à {fruit}"
            );
            let Some(avant) = textes.iter().find(|t| t.galley.job.text == "avant") else {
                panic!("texte peint")
            };
            let largeur = avant.galley.job.wrap.max_width;
            // FR-127 : sans tolérance (la vue n'est plus élargie par le ruban).
            let attendue = (vue_page::LARGEUR_TEXTE_MAX * z)
                .min(1400.0 - vue_page::RETRAIT_GAUCHE - vue_page::RETRAIT_DROIT);
            assert!((largeur - attendue).abs() < 1e-3, "{z} : largeur {largeur}");
        }

        // L'image (alignement par défaut) part du même bord à chaque cran.
        use egui::TextureId;
        let (mut p, dossier, _) = page_d_une_image();
        let mut images = Images::nouvelles(dossier.clone());
        let t = theme();
        for z in crate::zoom::CRANS {
            crate::redaction::definir_zoom(&ctx, z);
            let mut bord = None;
            for _ in 0..300 {
                let entree = RawInput {
                    screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1400.0, 3000.0))),
                    ..Default::default()
                };
                let sortie = ctx.run(entree, |ctx| {
                    egui::CentralPanel::default()
                        .frame(egui::Frame::NONE)
                        .show(ctx, |ui| p.afficher(ui, &t, &mut images, &dossier));
                });
                fn texturees(forme: &Shape, sortie: &mut Vec<Rect>) {
                    match forme {
                        Shape::Vec(v) => v.iter().for_each(|f| texturees(f, sortie)),
                        Shape::Mesh(m) if m.texture_id != TextureId::default() => {
                            sortie.push(m.calc_bounds())
                        }
                        Shape::Rect(r)
                            if r.brush
                                .as_ref()
                                .is_some_and(|b| b.fill_texture_id != TextureId::default()) =>
                        {
                            sortie.push(r.rect)
                        }
                        _ => {}
                    }
                }
                let mut rects = Vec::new();
                for c in &sortie.shapes {
                    texturees(&c.shape, &mut rects);
                }
                if let Some(r) = rects.first() {
                    bord = Some(r.min.x);
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            let Some(bord) = bord else {
                panic!("{z} : image jamais peinte")
            };
            assert!((bord - gauche).abs() < 0.5, "{z} : image à {bord}");
        }
        let _ = std::fs::remove_dir_all(&dossier);
    }

    #[test]
    fn tailles_variables_exposant_et_numerotation_continue() {
        let ctx = Context::default();
        let mut grand = StyleSpan::nouvelle(0, 5);
        grand.taille_pt = Some(36);
        let mut exposant = StyleSpan::nouvelle(3, 4);
        exposant.position = 1;
        let mut p = page(
            "Tailles",
            vec![
                Block {
                    text: "Titre".into(),
                    spans: vec![grand],
                    ..Block::default()
                },
                texte("normal", BlockType::Text),
                Block {
                    text: "mc2 x".into(),
                    spans: vec![exposant],
                    ..Block::default()
                },
                texte("un\ndeux", BlockType::Numbered),
                texte("entre", BlockType::Text),
                texte("trois", BlockType::Numbered),
                texte("puce", BlockType::Bullet),
            ],
        );
        let textes = deux_images(&ctx, &mut p, 1200.0, 900.0);
        let r = &p.redaction;
        assert!(
            r.hauteurs[0] > 2.0 * r.hauteurs[1] - 8.0,
            "36 pt : {:?}",
            r.hauteurs
        );
        let Some(mc2) = textes.iter().find(|t| t.galley.job.text == "mc2 x") else {
            panic!("ligne peinte")
        };
        let tailles: Vec<f32> = mc2
            .galley
            .job
            .sections
            .iter()
            .map(|s| s.format.font_id.size)
            .collect();
        assert!(
            tailles.iter().any(|&t| (t - 11.2).abs() < 0.01),
            "exposant à 70 % : {tailles:?}"
        );
        let marques: Vec<&str> = textes
            .iter()
            .map(|t| t.galley.job.text.as_str())
            .filter(|t| t.ends_with('.') && t.len() <= 3 || *t == "•")
            .collect();
        assert_eq!(
            marques,
            ["1.", "2.", "3.", "•"],
            "numérotation continue d'une liste à l'autre"
        );
    }

    #[test]
    fn seules_les_lignes_visibles_sont_mises_en_page() {
        let ctx = Context::default();
        let texte_long: String = (0..20_000).map(|i| format!("ligne {i}\n")).collect();
        let mut p = page("Long", vec![texte(texte_long.trim_end(), BlockType::Text)]);
        let textes = deux_images(&ctx, &mut p, 1000.0, 600.0);
        let (premiere, derniere) = p.redaction.lignes_affichees;
        assert_eq!(premiere, 0);
        assert!(derniere < 60, "lignes mises en page : {derniere}");
        assert!(textes.len() < 100);
        assert!(!p.modifiee());
    }

    #[test]
    fn tableau_image_et_legende() {
        let ctx = Context::default();
        let mut tableau = TableData::de_taille(2, 2, true);
        tableau.rows = vec![
            vec!["Fruit".into(), "Prix".into()],
            vec!["Poire".into(), "3".into()],
        ];
        let mut p = page(
            "Mélange",
            vec![
                texte("avant", BlockType::Text),
                Block {
                    genre: BlockType::Table,
                    table: Some(tableau),
                    ..Block::default()
                },
                Block {
                    genre: BlockType::Image,
                    text: "Le verger en mai".into(),
                    image: Some(note36_core::modele::ImageRef::nouvelle("absente", "clé")),
                    ..Block::default()
                },
                texte("après", BlockType::Text),
            ],
        );
        let textes = deux_images(&ctx, &mut p, 1200.0, 900.0);
        let peints: Vec<&str> = textes.iter().map(|t| t.galley.job.text.as_str()).collect();
        for attendu in [
            "avant",
            "Fruit",
            "Prix",
            "Poire",
            "3",
            "Le verger en mai",
            "après",
        ] {
            assert!(peints.contains(&attendu), "{attendu} absent de {peints:?}");
        }
    }

    /// Critère FR-057 : chaque note du document Android des vecteurs montre tout son contenu
    /// (texte des paragraphes et listes, cellules des tableaux, légendes des images).
    #[test]
    fn document_android_entierement_affiche() {
        let chemin = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/vecteurs/android/document.json");
        let Ok(contenu) = std::fs::read_to_string(&chemin) else {
            eprintln!("document Android absent (FR-002) : test sauté");
            return;
        };
        let vecteur: serde_json::Value =
            serde_json::from_str(contenu.trim_start_matches('\u{feff}')).unwrap();
        let document: Note36Document =
            serde_json::from_str(vecteur["note36Texte"].as_str().unwrap()).unwrap();
        let trousseau = Trousseau::nouveau();
        let mut pages = 0;
        for item in document.items.iter().filter(|i| !i.blocks.is_empty()) {
            let Some(mut p) = EditeurPage::ouvrir(item, &trousseau) else {
                continue;
            };
            let ctx = Context::default();
            let textes = deux_images(&ctx, &mut p, 1200.0, 30_000.0);
            let peint: String = textes
                .iter()
                .map(|t| format!("{}\n", t.galley.job.text))
                .collect();
            let mut attendus = Vec::new();
            for b in &item.blocks {
                match b.genre {
                    BlockType::Table => {
                        if let Some(t) = &b.table {
                            attendus.extend(t.rows.iter().flatten().cloned());
                        }
                    }
                    _ => attendus.extend(b.text.split('\n').map(|l| l.trim().to_owned())),
                }
            }
            for a in attendus.iter().filter(|a| !a.is_empty()) {
                assert!(peint.contains(a.as_str()), "note {} : « {a} » absent", item.id);
            }
            pages += 1;
        }
        assert!(pages > 0);
    }

    /// Revue : une note protégée dont le coffre est fermé ne s'ouvre pas (rien n'est affiché,
    /// l'écran de déverrouillage FR-043 prend sa place).
    #[test]
    fn note_protegee_coffre_ferme_jamais_ouverte() {
        let item = Item {
            id: "secrete".into(),
            title: "Secrète".into(),
            encrypted: Some("Y2hhcmdlIGNoaWZmcsOpZQ==".into()),
            lock_owner_id: Some("coffre".into()),
            ..Item::default()
        };
        assert!(EditeurPage::ouvrir(&item, &Trousseau::nouveau()).is_none());
    }

    // ------------------------------------------------------------ saisie (FR-058)

    use egui::{Event, Key, Modifiers, Pos2};
    use note36_core::lignes::{GenreLigne, Position};
    use note36_core::magasin::{Emplacement, Magasin};
    use note36_core::styles::Attribut;

    fn gras(a: i32, b: i32) -> StyleSpan {
        StyleSpan {
            bold: true,
            ..StyleSpan::nouvelle(a, b)
        }
    }

    fn edition(p: &mut EditeurPage) -> &mut super::super::Edition {
        &mut p.redaction.edition
    }

    fn touche(key: Key) -> Event {
        Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }
    }

    /// Une image de la page avec des événements (focus déjà pris par la première image).
    fn evenements(ctx: &Context, p: &mut EditeurPage, events: Vec<Event>) {
        let dossier = dossier_jetable();
        let mut images = Images::nouvelles(dossier.clone());
        let t = theme();
        // Les touches de modification d'un clic valent pour toute l'image (comme winit).
        let modifiers = events
            .iter()
            .find_map(|e| match e {
                Event::PointerButton { modifiers, .. } => Some(*modifiers),
                _ => None,
            })
            .unwrap_or_default();
        let entree = RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1000.0, 700.0))),
            events,
            modifiers,
            ..Default::default()
        };
        let _ = ctx.run(entree, |ctx| {
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ctx, |ui| p.afficher(ui, &t, &mut images, &dossier));
        });
    }

    #[test]
    fn saisie_recale_les_portions() {
        let mut p = page(
            "Saisie",
            vec![Block {
                text: "le gras ici".into(),
                spans: vec![gras(3, 7)],
                ..Block::default()
            }],
        );
        let e = edition(&mut p);
        e.aller(Position::new(0, 0), false);
        e.inserer("Voici ");
        let blocs = p.blocs();
        assert_eq!(blocs[0].text, "Voici le gras ici");
        assert_eq!((blocs[0].spans[0].start, blocs[0].spans[0].end), (9, 13));
        assert!(p.modifiee());
    }

    #[test]
    fn entree_dans_les_listes_et_les_paragraphes() {
        let mut p = page(
            "Entrée",
            vec![texte("para", BlockType::Text), texte("un", BlockType::Bullet)],
        );
        let e = edition(&mut p);
        // Paragraphe : nouvelle ligne du même bloc.
        e.aller(Position::new(0, 4), false);
        e.entree();
        e.inserer("suite");
        // Liste : nouvel élément, puis Entrée sur l'élément vide termine la liste.
        e.aller(Position::new(2, 2), false);
        e.entree();
        e.inserer("deux");
        e.entree();
        e.entree();
        e.inserer("après");
        let blocs = p.blocs();
        assert_eq!(blocs[0].text, "para\nsuite");
        assert_eq!(blocs[1].genre, BlockType::Bullet);
        assert_eq!(blocs[1].text, "un\ndeux");
        assert_eq!(blocs[2].genre, BlockType::Text);
        assert_eq!(blocs[2].text, "après");
    }

    #[test]
    fn retour_arriere_en_debut_de_bloc_fusionne() {
        let mut p = page(
            "Fusion",
            vec![
                texte("haut", BlockType::Text),
                Block {
                    text: "bas".into(),
                    spans: vec![gras(0, 3)],
                    genre: BlockType::Bullet,
                    ..Block::default()
                },
            ],
        );
        let e = edition(&mut p);
        e.aller(Position::new(1, 0), false);
        e.retour_arriere();
        assert_eq!(e.curseur, Position::new(0, 4));
        let blocs = p.blocs();
        assert_eq!(blocs.len(), 1, "PageWord.fusionnerAvecPrecedent");
        assert_eq!(blocs[0].text, "hautbas");
        assert_eq!((blocs[0].spans[0].start, blocs[0].spans[0].end), (4, 7));
    }

    #[test]
    fn fleches_d_un_bloc_a_l_autre_et_selection_a_travers_les_blocs() {
        let mut p = page(
            "Flèches",
            vec![
                texte("premier", BlockType::Text),
                texte("milieu", BlockType::Numbered),
                texte("dernier", BlockType::Text),
            ],
        );
        let e = edition(&mut p);
        e.aller(Position::new(0, 7), false);
        e.droite(false, false);
        assert_eq!(e.curseur, Position::new(1, 0));
        e.gauche(false, false);
        assert_eq!(e.curseur, Position::new(0, 7));
        // De « pre|mier » à « der|nier » : supprimé, le reste rejoint le premier bloc.
        e.aller(Position::new(0, 3), false);
        e.aller(Position::new(2, 3), true);
        assert_eq!(
            e.texte_selection(),
            "mier\n1. milieu\nder",
            "numéro copié (FR-035)"
        );
        e.supprimer_apres();
        assert_eq!(
            p.blocs().iter().map(|b| b.text.as_str()).collect::<Vec<_>>(),
            ["prenier"]
        );
        // Annuler / rétablir (FR-041).
        let e = edition(&mut p);
        e.enregistrer(1_000, false);
        assert!(e.annuler());
        assert_eq!(p.blocs().len(), 3);
        assert!(edition(&mut p).retablir());
        assert_eq!(p.blocs().len(), 1);
    }

    fn page_avec_tableau_et_image() -> EditeurPage {
        page(
            "Atomiques",
            vec![
                texte("avant", BlockType::Text),
                Block {
                    genre: BlockType::Table,
                    table: Some(TableData::de_taille(2, 2, true)),
                    ..Block::default()
                },
                Block {
                    genre: BlockType::Image,
                    image: Some(note36_core::modele::ImageRef::nouvelle("img", "clé")),
                    ..Block::default()
                },
                texte("après", BlockType::Text),
            ],
        )
    }

    #[test]
    fn effacer_tableaux_et_images_sans_confirmation() {
        let ctx = Context::default();
        let mut p = page_avec_tableau_et_image();
        evenements(&ctx, &mut p, Vec::new());
        // De « av|ant » à « ap|rès » : le tableau et l'image sont pris.
        edition(&mut p).aller(Position::new(0, 2), false);
        edition(&mut p).aller(Position::new(3, 2), true);
        assert_eq!(edition(&mut p).atomiques_pris(), [1, 2]);
        // Retour arrière : tout part d'un coup, sans fenêtre (FR-147), le texte restant se rejoint.
        evenements(&ctx, &mut p, vec![touche(Key::Backspace)]);
        assert_eq!(textes_de(&p.blocs()), ["avrès"]);
        // Une seule étape d'annulation rend tout.
        assert!(edition(&mut p).annuler());
        assert_eq!(p.blocs().len(), 4);
        // Suppr fait de même.
        edition(&mut p).aller(Position::new(0, 2), false);
        edition(&mut p).aller(Position::new(3, 2), true);
        evenements(&ctx, &mut p, vec![touche(Key::Delete)]);
        assert_eq!(textes_de(&p.blocs()), ["avrès"]);
    }

    /// Page « avant », puis un tableau 3 × 2 en fin de note (aucune ligne dessous).
    fn page_tableau_final() -> (EditeurPage, usize) {
        let mut tableau = TableData::de_taille(3, 2, false);
        tableau.rows = vec![
            vec!["a".into(), "b".into()],
            vec!["c".into(), "d".into()],
            vec!["e".into(), "f".into()],
        ];
        let p = page(
            "Tableau final",
            vec![
                texte("avant", BlockType::Text),
                Block {
                    genre: BlockType::Table,
                    table: Some(tableau),
                    ..Block::default()
                },
            ],
        );
        (p, 1)
    }

    /// FR-148 : Entrée dans la dernière colonne insère une ligne juste dessous et ouvre sa
    /// première cellule ; Échap sous un tableau en fin de note ouvre un paragraphe.
    #[test]
    fn entree_derniere_colonne_insere_une_ligne_et_echap_sort_dessous() {
        let ctx = Context::default();
        let (mut p, n) = page_tableau_final();
        evenements(&ctx, &mut p, Vec::new());
        p.redaction.ouvrir_cellule(n, 0, 1);
        evenements(&ctx, &mut p, vec![]);
        evenements(&ctx, &mut p, vec![touche(Key::Enter)]);
        let t = edition(&mut p).tableau(n).cloned().unwrap();
        assert_eq!(t.nb_lignes(), 4);
        assert_eq!(t.rows[1], ["", ""], "ligne vide juste sous « a b »");
        assert_eq!(t.rows[2], ["c", "d"]);
        let cel = p.redaction.cellule.as_ref().map(|c| (c.l, c.c));
        assert_eq!(
            cel,
            Some((1, 0)),
            "saisie dans la première cellule de la ligne neuve"
        );
        // Colonne qui n'est pas la dernière : la cellule du dessous, sans rien insérer.
        evenements(&ctx, &mut p, vec![]);
        evenements(&ctx, &mut p, vec![touche(Key::Enter)]);
        assert_eq!(edition(&mut p).tableau(n).unwrap().nb_lignes(), 4);
        assert_eq!(p.redaction.cellule.as_ref().map(|c| (c.l, c.c)), Some((2, 0)));
        // Échap : rien sous le tableau, un paragraphe s'ouvre et reçoit le curseur.
        evenements(&ctx, &mut p, vec![]);
        evenements(&ctx, &mut p, vec![touche(Key::Escape)]);
        assert!(p.redaction.cellule.is_none());
        assert_eq!(edition(&mut p).doc.nb_lignes(), 3);
        assert_eq!(edition(&mut p).curseur, Position::new(2, 0));
    }

    /// FR-148 : curseur à droite du tableau ; Entrée ouvre un paragraphe dessous, la frappe y
    /// écrit ; ← revient dans la dernière cellule ; → au bout de la dernière cellule y ramène.
    #[test]
    fn curseur_a_droite_du_tableau() {
        let ctx = Context::default();
        let (mut p, n) = page_tableau_final();
        evenements(&ctx, &mut p, Vec::new());
        p.redaction.apres_tableau = Some(n);
        evenements(&ctx, &mut p, vec![touche(Key::Enter)]);
        assert_eq!(p.redaction.apres_tableau, None);
        assert_eq!(edition(&mut p).doc.nb_lignes(), 3);
        assert_eq!(edition(&mut p).curseur, Position::new(2, 0));
        assert!(edition(&mut p).annuler(), "Ctrl+Z retire le paragraphe");
        assert_eq!(edition(&mut p).doc.nb_lignes(), 2);
        // La frappe à droite du tableau écrit sous lui.
        p.redaction.apres_tableau = Some(n);
        evenements(&ctx, &mut p, vec![Event::Text("x".into())]);
        assert_eq!(textes_de(&p.blocs()), ["avant", "", "x"]);
        // ← : la dernière cellule ; au bout de son texte, → ramène à droite du tableau.
        p.redaction.apres_tableau = Some(n);
        evenements(&ctx, &mut p, vec![touche(Key::ArrowLeft)]);
        assert_eq!(p.redaction.cellule.as_ref().map(|c| (c.l, c.c)), Some((2, 1)));
        evenements(&ctx, &mut p, vec![]);
        evenements(&ctx, &mut p, vec![touche(Key::End)]);
        evenements(&ctx, &mut p, vec![touche(Key::ArrowRight)]);
        assert!(p.redaction.cellule.is_none());
        assert_eq!(p.redaction.apres_tableau, Some(n));
    }

    /// FR-148 : lignes entières choisies : Retour arrière les supprime, Suppr vide leurs
    /// cellules ; le tableau entier choisi, Retour arrière le supprime.
    #[test]
    fn retour_arriere_supprime_les_lignes_choisies_et_suppr_les_vide() {
        use super::super::tableau_page::SelectionCellules;
        let ctx = Context::default();
        let (mut p, n) = page_tableau_final();
        evenements(&ctx, &mut p, Vec::new());
        let choisir = |p: &mut EditeurPage, ancre, fin| {
            // Comme un glisser de la souris : la saisie d'une cellule se ferme.
            p.redaction.cellule = None;
            p.redaction.cellules = Some(SelectionCellules { ligne: n, ancre, fin });
            p.redaction.focus_demande = true;
            evenements(&ctx, p, vec![]);
        };
        choisir(&mut p, (1, 0), (1, 1));
        evenements(&ctx, &mut p, vec![touche(Key::Delete)]);
        let t = edition(&mut p).tableau(n).cloned().unwrap();
        assert_eq!(t.rows, [["a", "b"], ["", ""], ["e", "f"]], "Suppr vide la ligne");
        choisir(&mut p, (1, 0), (1, 1));
        evenements(&ctx, &mut p, vec![touche(Key::Backspace)]);
        let t = edition(&mut p).tableau(n).cloned().unwrap();
        assert_eq!(
            t.rows,
            [["a", "b"], ["e", "f"]],
            "Retour arrière supprime la ligne"
        );
        // Une cellule seule : Retour arrière la vide seulement.
        choisir(&mut p, (0, 0), (0, 0));
        evenements(&ctx, &mut p, vec![touche(Key::Backspace)]);
        assert_eq!(edition(&mut p).tableau(n).unwrap().rows, [["", "b"], ["e", "f"]]);
        // Colonne entière : supprimée.
        choisir(&mut p, (0, 1), (1, 1));
        evenements(&ctx, &mut p, vec![touche(Key::Backspace)]);
        assert_eq!(edition(&mut p).tableau(n).unwrap().rows, [[""], ["e"]]);
        // Tout le tableau : il disparaît.
        choisir(&mut p, (0, 0), (1, 0));
        evenements(&ctx, &mut p, vec![touche(Key::Backspace)]);
        assert!((0..edition(&mut p).doc.nb_lignes()).all(|i| edition(&mut p).tableau(i).is_none()));
        assert!(edition(&mut p).annuler(), "Ctrl+Z rend le tableau");
        assert!(edition(&mut p).tableau(n).is_some());
    }

    #[test]
    fn taper_sur_une_selection_d_une_image_seule() {
        let ctx = Context::default();
        let mut p = page(
            "Image",
            vec![
                texte("avant", BlockType::Text),
                Block {
                    genre: BlockType::Image,
                    image: Some(note36_core::modele::ImageRef::nouvelle("img", "clé")),
                    ..Block::default()
                },
                texte("après", BlockType::Text),
            ],
        );
        evenements(&ctx, &mut p, Vec::new());
        // De la fin de « avant » au début de « après » : l'image est prise.
        edition(&mut p).aller(Position::new(0, 5), false);
        edition(&mut p).aller(Position::new(2, 0), true);
        // La frappe remplace la sélection, image comprise, sans confirmation (FR-147).
        evenements(&ctx, &mut p, vec![Event::Text("x".into())]);
        let blocs = p.blocs();
        assert_eq!(textes_de(&blocs), ["avantxaprès"]);
        assert_eq!(
            p.redaction.edition.doc.ligne(0).map(|v| v.genre),
            Some(GenreLigne::Texte)
        );
    }

    // ------------------------------------------------------------ enregistrement (FR-058)

    struct Banc {
        dossier: std::path::PathBuf,
        magasin: Magasin,
        trousseau: Trousseau,
    }

    impl Banc {
        fn nouveau() -> Self {
            let dossier = dossier_jetable();
            std::fs::create_dir_all(&dossier).unwrap();
            let (magasin, _) = Magasin::ouvrir(Emplacement::dans(&dossier)).unwrap();
            Banc {
                dossier,
                magasin,
                trousseau: Trousseau::nouveau(),
            }
        }

        fn ops(&self) -> Operations<'_> {
            Operations::new(&self.magasin, &self.trousseau)
        }

        fn item(&self, id: &str) -> Item {
            self.magasin
                .lire()
                .unwrap()
                .iter()
                .find(|i| i.id == id)
                .unwrap()
                .clone()
        }
    }

    impl Drop for Banc {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dossier);
        }
    }

    fn textes_de(blocs: &[Block]) -> Vec<&str> {
        blocs.iter().map(|b| b.text.as_str()).collect()
    }

    #[test]
    fn ecriture_400_ms_apres_la_derniere_modification() {
        let banc = Banc::nouveau();
        let id = banc.ops().creer_note_rapide("Journal\nlundi").unwrap();
        let Some(mut p) = EditeurPage::ouvrir(&banc.item(&id), &banc.trousseau) else {
            panic!("page en clair")
        };
        assert!(!p.redaction.note_protegee());
        let t0 = Instant::now();
        assert!(p.a_ecrire(t0, false).is_none(), "rien de modifié");
        edition(&mut p).aller(Position::new(0, 5), false);
        edition(&mut p).inserer(" matin");
        p.suivre_modifications(t0);
        assert_eq!(p.etat(), EtatPage::EnAttente);
        assert!(p.a_ecrire(t0 + Duration::from_millis(300), false).is_none());
        assert!(p.ecrire_sur_place(&banc.ops(), t0 + Duration::from_millis(400), false));
        assert_eq!(p.etat(), EtatPage::Enregistree);
        let item = banc.item(&id);
        assert_eq!(item.title, "Journal", "le titre de la page ne bouge pas");
        assert_eq!(textes_de(&item.blocks), ["lundi matin"]);
        // Fermeture : écriture immédiate.
        edition(&mut p).inserer(" !");
        p.suivre_modifications(t0 + Duration::from_secs(1));
        assert!(p.ecrire_sur_place(&banc.ops(), t0 + Duration::from_secs(1), true));
        assert_eq!(textes_de(&banc.item(&id).blocks), ["lundi matin !"]);
    }

    #[test]
    fn changements_faits_ailleurs() {
        let banc = Banc::nouveau();
        let id = banc.ops().creer_note_rapide("Courses\nlait\npain").unwrap();
        let Some(mut p) = EditeurPage::ouvrir(&banc.item(&id), &banc.trousseau) else {
            panic!("page en clair")
        };
        let t0 = Instant::now();
        // Rien en attente ici : rechargée, curseur gardé.
        edition(&mut p).aller(Position::new(0, 2), false);
        banc.ops()
            .ajouter_blocs(&id, note36_core::rapide::blocs_depuis_texte("beurre"), false)
            .unwrap();
        p.changement_externe(&banc.item(&id), &banc.trousseau);
        assert_eq!(textes_de(&p.blocs()), ["lait", "pain", "beurre"]);
        assert_eq!(p.redaction.edition.curseur, Position::new(0, 2));
        assert!(!p.modifiee());
        // Modification locale en attente et changement ailleurs à un autre endroit : fusion.
        edition(&mut p).aller(Position::new(0, 4), false);
        edition(&mut p).inserer(" frais");
        p.suivre_modifications(t0);
        banc.ops()
            .ajouter_blocs(&id, note36_core::rapide::blocs_depuis_texte("oeufs"), false)
            .unwrap();
        p.changement_externe(&banc.item(&id), &banc.trousseau);
        assert!(p.modifiee(), "la modification locale reste");
        assert!(p.ecrire_sur_place(&banc.ops(), t0 + DELAI_ECRITURE, false));
        let fusion = ["lait frais", "pain", "beurre", "oeufs"];
        assert_eq!(textes_de(&banc.item(&id).blocks), fusion);
        assert_eq!(textes_de(&p.blocs()), fusion, "le texte fusionné s'affiche");
        // Même endroit changé des deux côtés : conflit, rien n'est écrit sans choix.
        let mut ailleurs = banc.item(&id).blocks;
        ailleurs[2].text = "beurre doux".into();
        banc.ops().ecrire_blocs(&id, ailleurs).unwrap();
        let t1 = t0 + Duration::from_secs(2);
        edition(&mut p).aller(Position::new(2, 6), false);
        edition(&mut p).inserer(" salé");
        p.suivre_modifications(t1);
        let avant = banc.item(&id);
        assert!(!p.ecrire_sur_place(&banc.ops(), t1 + DELAI_ECRITURE, false));
        assert_eq!(p.etat(), EtatPage::Conflit);
        assert_eq!(banc.item(&id), avant);
        assert!(
            p.a_ecrire(t1 + Duration::from_secs(9), true).is_none(),
            "en attente du choix"
        );
        // « Garder la mienne » : la version locale est écrite.
        p.garder_la_mienne();
        assert!(p.ecrire_sur_place(&banc.ops(), t1 + Duration::from_secs(3), false));
        assert_eq!(banc.item(&id).blocks[2].text, "beurre salé");
        // Conflit puis « Recharger » : la version d'ailleurs s'affiche.
        let mut ailleurs = banc.item(&id).blocks;
        ailleurs[3].text = "oeufs bio".into();
        banc.ops().ecrire_blocs(&id, ailleurs).unwrap();
        edition(&mut p).aller(Position::new(3, 5), false);
        edition(&mut p).inserer(" x6");
        p.suivre_modifications(t1);
        p.ecrire_sur_place(&banc.ops(), t1 + Duration::from_secs(4), false);
        assert_eq!(p.etat(), EtatPage::Conflit);
        p.recharger_conflit();
        assert_eq!(p.blocs()[3].text, "oeufs bio");
        assert_eq!(p.etat(), EtatPage::Enregistree);
    }

    /// Page rechargée après un changement fait ailleurs, à plusieurs endroits : le curseur reste
    /// sur sa ligne et la frappe y continue.
    #[test]
    fn rechargee_la_frappe_continue_sur_la_meme_ligne() {
        let banc = Banc::nouveau();
        let id = banc
            .ops()
            .creer_note_rapide("Courses\nlait\npain\nbeurre\noeufs")
            .unwrap();
        let Some(mut p) = EditeurPage::ouvrir(&banc.item(&id), &banc.trousseau) else {
            panic!("page en clair")
        };
        edition(&mut p).aller(Position::new(2, 6), false);
        let mut ailleurs = banc.item(&id).blocks;
        ailleurs[0].text = "sel\nriz\nlait".into();
        ailleurs[3].text = "oeufs\nmiel".into();
        banc.ops().ecrire_blocs(&id, ailleurs).unwrap();
        p.changement_externe(&banc.item(&id), &banc.trousseau);
        edition(&mut p).inserer(" salé");
        assert_eq!(
            textes_de(&p.blocs()),
            ["sel\nriz\nlait", "pain", "beurre salé", "oeufs\nmiel"]
        );
        // La ligne du curseur a disparu ailleurs : il reste au plus près, rien n'est effacé.
        let id = banc.ops().creer_note_rapide("Courses\nlait\npain").unwrap();
        let Some(mut p) = EditeurPage::ouvrir(&banc.item(&id), &banc.trousseau) else {
            panic!("page en clair")
        };
        edition(&mut p).aller(Position::new(1, 4), false);
        let mut ailleurs = banc.item(&id).blocks;
        ailleurs.remove(1);
        banc.ops().ecrire_blocs(&id, ailleurs).unwrap();
        p.changement_externe(&banc.item(&id), &banc.trousseau);
        assert_eq!(p.redaction.edition.curseur, Position::new(0, 4));
    }

    /// La sélection ne couvre jamais un autre texte que celui que l'utilisateur a choisi : la
    /// touche suivante la remplacerait.
    #[test]
    fn rechargee_la_selection_garde_son_texte_ou_disparait() {
        let banc = Banc::nouveau();
        for change_ailleurs in [false, true] {
            let id = banc
                .ops()
                .creer_note_rapide("Courses\nlait\npain\noeufs")
                .unwrap();
            let Some(mut p) = EditeurPage::ouvrir(&banc.item(&id), &banc.trousseau) else {
                panic!("page en clair")
            };
            edition(&mut p).aller(Position::new(1, 0), false);
            edition(&mut p).aller(Position::new(1, 4), true);
            let mut ailleurs = banc.item(&id).blocks;
            ailleurs.insert(0, texte("riz", BlockType::Text));
            if change_ailleurs {
                ailleurs[2].text = "un gros pain".into();
            }
            banc.ops().ecrire_blocs(&id, ailleurs).unwrap();
            p.changement_externe(&banc.item(&id), &banc.trousseau);
            if change_ailleurs {
                assert_eq!(p.redaction.edition.selection(), None);
                continue;
            }
            edition(&mut p).inserer("z");
            assert_eq!(textes_de(&p.blocs()), ["riz", "lait", "z", "oeufs"]);
        }
    }

    /// Une rangée insérée ailleurs au-dessus de la cellule en saisie : la suite de la frappe va
    /// dans la même rangée, à la même place ; la rangée supprimée ailleurs ferme la saisie.
    #[test]
    fn rechargee_la_cellule_en_saisie_garde_sa_rangee() {
        let banc = Banc::nouveau();
        let table = |rangees: &[[&str; 2]]| Block {
            genre: BlockType::Table,
            table: Some(TableData {
                rows: rangees
                    .iter()
                    .map(|r| r.iter().map(|c| (*c).to_owned()).collect())
                    .collect(),
                ..TableData::default()
            }),
            ..Block::default()
        };
        let depart = [["Objet", "Nombre"], ["vis", "12"], ["clou", "40"]];
        let id = banc.ops().creer_note_rapide("Atelier").unwrap();
        banc.ops()
            .ecrire_blocs(&id, vec![texte("stock", BlockType::Text), table(&depart)])
            .unwrap();
        let Some(mut p) = EditeurPage::ouvrir(&banc.item(&id), &banc.trousseau) else {
            panic!("page en clair")
        };
        let ctx = Context::default();
        evenements(&ctx, &mut p, vec![]);
        p.redaction.ouvrir_cellule(1, 2, 0);
        evenements(&ctx, &mut p, vec![]);
        evenements(&ctx, &mut p, vec![touche(Key::Home)]);
        let mut ailleurs = banc.item(&id).blocks;
        ailleurs[0].text = "avant\nstock".into();
        if let Some(t) = &mut ailleurs[1].table {
            t.rows.insert(1, vec!["écrou".into(), "7".into()]);
        }
        banc.ops().ecrire_blocs(&id, ailleurs).unwrap();
        p.changement_externe(&banc.item(&id), &banc.trousseau);
        evenements(&ctx, &mut p, vec![Event::Text("gros ".into())]);
        let rangees = |p: &mut EditeurPage| {
            let n = p.redaction.edition.nb_lignes() - 1;
            let t = (0..=n).find_map(|n| p.redaction.edition.tableau(n)).cloned();
            t.map_or_else(Vec::new, |t| {
                t.rows.iter().map(|r| r[0].clone()).collect::<Vec<_>>()
            })
        };
        assert_eq!(rangees(&mut p), ["Objet", "écrou", "vis", "gros clou"]);
        assert!(p.ecrire_sur_place(&banc.ops(), Instant::now(), true));
        // Sa rangée supprimée ailleurs : la frappe ne va dans aucune autre cellule.
        let mut ailleurs = banc.item(&id).blocks;
        if let Some(t) = &mut ailleurs[1].table {
            t.rows.remove(3);
        }
        banc.ops().ecrire_blocs(&id, ailleurs).unwrap();
        p.changement_externe(&banc.item(&id), &banc.trousseau);
        evenements(&ctx, &mut p, vec![Event::Text("x".into())]);
        assert_eq!(rangees(&mut p), ["Objet", "écrou", "vis"]);
        assert_eq!(textes_de(&p.blocs())[0], "avant\nstock");
    }

    #[test]
    fn echec_d_ecriture_puis_nouvel_essai() {
        let banc = Banc::nouveau();
        let id = banc.ops().creer_note_rapide("Échec\ntexte").unwrap();
        let Some(mut p) = EditeurPage::ouvrir(&banc.item(&id), &banc.trousseau) else {
            panic!("page en clair")
        };
        let t0 = Instant::now();
        edition(&mut p).inserer("a");
        p.suivre_modifications(t0);
        let Some(_) = p.a_ecrire(t0 + DELAI_ECRITURE, false) else {
            panic!("écriture due")
        };
        p.reponse(Err(ErreurOperation::Verrouille), t0 + DELAI_ECRITURE);
        assert!(p.echec.is_some());
        assert!(p.non_ecrite(), "texte gardé en mémoire");
        assert!(
            p.a_ecrire(t0 + Duration::from_secs(2), false).is_none(),
            "5 s avant un nouvel essai"
        );
        assert!(p.ecrire_sur_place(&banc.ops(), t0 + Duration::from_secs(6), false));
        assert!(p.echec.is_none());
        assert_eq!(textes_de(&banc.item(&id).blocks), ["atexte"]);
    }

    // ------------------------------------------------------------ ruban (FR-059, FR-060)

    fn ctrl(key: Key, shift: bool) -> Event {
        Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers {
                ctrl: true,
                command: true,
                shift,
                ..Modifiers::NONE
            },
        }
    }

    #[test]
    fn raccourcis_de_la_vue_complete() {
        let ctx = Context::default();
        let mut p = page("Raccourcis", vec![texte("un mot ici", BlockType::Text)]);
        evenements(&ctx, &mut p, Vec::new());
        edition(&mut p).selectionner_plage(Position::new(0, 3), Position::new(0, 6));
        evenements(&ctx, &mut p, vec![ctrl(Key::U, false)]);
        assert!(p.blocs()[0].spans[0].underline, "Ctrl+U : souligné");
        // Ctrl+Maj+= arrive en « + » avec Maj : exposant, et pas de zoom.
        evenements(&ctx, &mut p, vec![ctrl(Key::Plus, true)]);
        assert_eq!(p.blocs()[0].spans[0].position, 1);
        assert_eq!(super::super::zoom(&ctx), 1.0);
        evenements(&ctx, &mut p, vec![ctrl(Key::Equals, false)]);
        assert_eq!(p.blocs()[0].spans[0].position, -1, "Ctrl+= : indice");
        evenements(&ctx, &mut p, vec![ctrl(Key::E, false)]);
        assert_eq!(p.blocs()[0].alignement.as_deref(), Some("CENTRE"));
        evenements(&ctx, &mut p, vec![ctrl(Key::J, false)]);
        assert_eq!(p.blocs()[0].alignement.as_deref(), Some("JUSTIFIE"));
        evenements(&ctx, &mut p, vec![ctrl(Key::L, false)]);
        assert_eq!(p.blocs()[0].alignement, None);
        // Ctrl++ sans Maj zoome toujours.
        evenements(&ctx, &mut p, vec![ctrl(Key::Plus, false)]);
        assert!(super::super::zoom(&ctx) > 1.0);
        // En mode rapide, Ctrl+U ne fait rien (pas de souligné, FR-034).
        let mut r = Redaction::new(Document::depuis_blocs(vec![texte("mot", BlockType::Text)]));
        r.edition
            .selectionner_plage(Position::new(0, 0), Position::new(0, 3));
        let ctx = Context::default();
        let t = theme();
        for evenements in [Vec::new(), vec![ctrl(Key::U, false)]] {
            let entree = RawInput {
                screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 400.0))),
                events: evenements,
                ..Default::default()
            };
            let _ = ctx.run(entree, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| r.afficher(ui, &t));
            });
        }
        assert!(r.edition.doc.blocs()[0].spans.is_empty());
    }

    #[test]
    fn coller_du_html_garde_la_mise_en_forme() {
        use super::super::html::FAUX_PRESSE_PAPIERS;
        let html = "<html><body><!--StartFragment--><p><b>Gras</b> et \
            <span style='color:#e57373'>rouge</span></p><!--EndFragment--></body></html>";
        FAUX_PRESSE_PAPIERS.with(|f| *f.borrow_mut() = Some((html.into(), String::new())));
        let ctx = Context::default();
        let mut p = page("Collage", vec![texte("", BlockType::Text)]);
        evenements(&ctx, &mut p, Vec::new());
        evenements(&ctx, &mut p, vec![Event::Paste("Gras et rouge".into())]);
        let b = &p.blocs()[0];
        assert_eq!(b.text, "Gras et rouge");
        let portions: Vec<_> = b
            .spans
            .iter()
            .map(|s| (s.start, s.end, s.bold, s.color_index))
            .collect();
        assert_eq!(portions, [(0, 4, true, None), (8, 13, false, Some(1))]);
        // Une seule étape d'annulation.
        assert!(edition(&mut p).annuler());
        assert_eq!(p.blocs()[0].text, "");
        // « Coller sans mise en forme » : le HTML est ignoré.
        p.redaction
            .agir(&ctx, crate::redaction::barre::Action::CollerSansMiseEnForme, 1.0);
        evenements(&ctx, &mut p, vec![Event::Paste("Gras et rouge".into())]);
        assert_eq!(p.blocs()[0].text, "Gras et rouge");
        assert!(p.blocs()[0].spans.is_empty());
        // Un texte qui ne correspond pas au HTML (venu d'ailleurs) se colle brut.
        evenements(&ctx, &mut p, vec![Event::Paste(" autre".into())]);
        assert_eq!(p.blocs()[0].text, "Gras et rouge autre");
        assert!(p.blocs()[0].spans.is_empty());
    }

    #[test]
    fn copier_et_couper_ecrivent_le_html() {
        use super::super::html::FAUX_PRESSE_PAPIERS;
        let ctx = Context::default();
        let mut p = page(
            "Copie",
            vec![Block {
                text: "le gras ici".into(),
                spans: vec![gras(3, 7)],
                ..Block::default()
            }],
        );
        evenements(&ctx, &mut p, Vec::new());
        edition(&mut p).selectionner_plage(Position::new(0, 0), Position::new(0, 7));
        evenements(&ctx, &mut p, vec![Event::Copy]);
        let ecrit = FAUX_PRESSE_PAPIERS.with(|f| f.borrow().clone());
        let Some((html, texte)) = ecrit else {
            panic!("rien d'écrit")
        };
        assert_eq!(texte, "le gras");
        assert_eq!(html, "<p>le <span style=\"font-weight:bold;\">gras</span></p>");
        FAUX_PRESSE_PAPIERS.with(|f| *f.borrow_mut() = None);
        evenements(&ctx, &mut p, vec![Event::Cut]);
        assert_eq!(p.blocs()[0].text, " ici");
        let ecrit = FAUX_PRESSE_PAPIERS.with(|f| f.borrow().clone());
        assert_eq!(ecrit.map(|(_, t)| t).as_deref(), Some("le gras"));
    }

    #[test]
    fn ruban_au_dessus_de_la_page_et_bouton_image() {
        let ctx = Context::default();
        let mut p = page("Titre de la page", vec![texte("texte", BlockType::Text)]);
        let textes = deux_images(&ctx, &mut p, 1000.0, 700.0);
        let y = |t: &str| {
            textes
                .iter()
                .find(|s| s.galley.job.text == t)
                .map_or(f32::NAN, |s| s.pos.y)
        };
        assert!(
            y(ruban::NOM_POLICE) < y("Titre de la page"),
            "ruban au-dessus de l'en-tête"
        );
        assert!(y("Coller") < y("Titre de la page"));
        let e = p.redaction.etat_ruban();
        assert!(e.actif && e.mise_en_forme && !e.image);
        // Sans propriétaire qui écrit les images, le bouton Image est grisé.
        p.autoriser_images(true);
        assert!(p.images_possibles);
    }

    /// FR-061 : un clic sur le ruban pendant la saisie d'une cellule laisse la cellule choisie
    /// (le bouton la met en forme) ; un clic dans la page la ferme sans rien choisir.
    #[test]
    fn ruban_met_en_forme_la_cellule_en_saisie() {
        let ctx = Context::default();
        let mut p = page_avec_tableau_et_image();
        let textes = deux_images(&ctx, &mut p, 1000.0, 700.0);
        let y_ruban = textes
            .iter()
            .find(|t| t.galley.job.text == ruban::NOM_POLICE)
            .map_or(f32::NAN, |t| t.pos.y + 4.0);
        let Some(n) = (0..edition(&mut p).doc.nb_lignes()).find(|&i| edition(&mut p).tableau(i).is_some())
        else {
            panic!("tableau attendu")
        };
        let clic = |ctx: &Context, p: &mut EditeurPage, pos: Pos2| {
            let bouton = |pressed| Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            };
            evenements(ctx, p, vec![Event::PointerMoved(pos), bouton(true)]);
            evenements(ctx, p, vec![bouton(false)]);
        };
        p.redaction.ouvrir_cellule(n, 1, 0);
        evenements(&ctx, &mut p, vec![]);
        evenements(&ctx, &mut p, vec![Event::Text("Poire".into())]);
        assert_eq!(
            edition(&mut p).tableau(n).map(|t| t.rows[1][0].clone()),
            Some("Poire".into())
        );
        clic(&ctx, &mut p, pos2(990.0, y_ruban));
        assert!(p.redaction.cellule.is_none());
        let choisie = p.redaction.cellules.map(|s| s.rectangle());
        assert_eq!(
            choisie,
            Some(note36_core::copie_tableau::Rectangle::entre((1, 0), (1, 0)))
        );
        p.redaction
            .agir(&ctx, super::super::barre::Action::Basculer(Attribut::Gras), 10.0);
        let portions = edition(&mut p)
            .tableau(n)
            .map(|t| t.portions_a(1, 0).to_vec())
            .unwrap_or_default();
        assert!(portions.first().is_some_and(|s| s.bold), "{portions:?}");
        // Un clic dans le texte de la page : plus aucune cellule choisie.
        p.redaction.ouvrir_cellule(n, 0, 0);
        evenements(&ctx, &mut p, vec![]);
        let Some(apres) = textes.iter().find(|t| t.galley.job.text == "après") else {
            panic!("« après » peint")
        };
        clic(&ctx, &mut p, apres.pos + vec2(4.0, 4.0));
        assert!(p.redaction.cellule.is_none() && p.redaction.cellules.is_none());
    }

    /// FR-061 : glisser d'une cellule à l'autre choisit le rectangle ; Maj+clic l'étend ;
    /// Ctrl+C copie le texte tabulé ; le tri par les flèches de l'en-tête.
    #[test]
    fn glisser_choisit_des_cellules_et_maj_clic_etend() {
        let ctx = Context::default();
        let mut tableau = TableData::de_taille(3, 2, true);
        tableau.rows = vec![
            vec!["Fruit".into(), "Prix".into()],
            vec!["Poire".into(), "3".into()],
            vec!["Kiwi".into(), "12".into()],
        ];
        let mut p = page(
            "Cellules",
            vec![
                texte("avant", BlockType::Text),
                Block {
                    genre: BlockType::Table,
                    table: Some(tableau),
                    ..Block::default()
                },
                texte("après", BlockType::Text),
            ],
        );
        let textes = deux_images(&ctx, &mut p, 1000.0, 700.0);
        // Sous le ruban seulement (il peint aussi des chiffres : tailles).
        let haut_page = textes
            .iter()
            .find(|s| s.galley.job.text == "Cellules")
            .map_or(0.0, |s| s.pos.y);
        let ou = |t: &str| {
            textes
                .iter()
                .find(|s| s.galley.job.text == t && s.pos.y > haut_page)
                .map_or(pos2(f32::NAN, f32::NAN), |s| s.pos + vec2(2.0, 4.0))
        };
        let bouton = |pos, pressed, shift| Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers {
                shift,
                ..Modifiers::NONE
            },
        };
        let (fruit, trois, kiwi) = (ou("Fruit"), ou("3"), ou("Kiwi"));
        evenements(
            &ctx,
            &mut p,
            vec![Event::PointerMoved(fruit), bouton(fruit, true, false)],
        );
        assert!(p.redaction.cellule.is_some(), "l'appui ouvre la saisie");
        evenements(&ctx, &mut p, vec![Event::PointerMoved(fruit + vec2(20.0, 10.0))]);
        evenements(&ctx, &mut p, vec![Event::PointerMoved(trois)]);
        evenements(&ctx, &mut p, vec![bouton(trois, false, false)]);
        let rect = |p: &EditeurPage| p.redaction.cellules.map(|s| s.rectangle());
        use note36_core::copie_tableau::Rectangle;
        assert_eq!(rect(&p), Some(Rectangle::entre((0, 0), (1, 1))));
        assert!(p.redaction.cellule.is_none());
        // Maj+clic sur « Kiwi » : la sélection s'étend depuis l'ancre.
        p.redaction.edition.ancre = None;
        evenements(
            &ctx,
            &mut p,
            vec![Event::PointerMoved(kiwi), bouton(kiwi, true, true)],
        );
        evenements(&ctx, &mut p, vec![bouton(kiwi, false, true)]);
        assert_eq!(rect(&p), Some(Rectangle::entre((0, 0), (2, 0))));
        // Ctrl+C : texte tabulé.
        evenements(&ctx, &mut p, vec![Event::Copy]);
        let copie = super::super::html::FAUX_PRESSE_PAPIERS.with(|f| f.borrow().clone());
        assert_eq!(copie.map(|c| c.1).as_deref(), Some("Fruit\r\nPoire\r\nKiwi"));
        // Clic sur les flèches de tri de « Prix » (bord droit de la cellule d'en-tête).
        let n = 1;
        let Some(grille) = p.redaction.grilles.get(&n).cloned() else {
            panic!("grille du tableau")
        };
        let prix = ou("Prix");
        let cellule = grille.cellule(0, 1);
        let fleches = pos2(
            prix.x - 2.0 - (grille.marge - 1.0).max(0.0) + cellule.width() - 5.0,
            prix.y,
        );
        evenements(
            &ctx,
            &mut p,
            vec![Event::PointerMoved(fleches), bouton(fleches, true, false)],
        );
        evenements(&ctx, &mut p, vec![bouton(fleches, false, false)]);
        let colonne: Vec<String> = edition(&mut p)
            .tableau(n)
            .map(|t| t.rows.iter().skip(1).map(|r| r[1].clone()).collect())
            .unwrap_or_default();
        assert_eq!(colonne, ["3", "12"], "tri croissant (numérique)");
        assert_eq!(p.redaction.tri, Some((n, 1, true)));
    }

    // ------------------------------------------------------------ images (FR-063, FR-064)

    /// PNG inventé de `l × h` écrit dans un fichier temporaire.
    fn fichier_png(dossier: &std::path::Path, nom: &str, l: u32, h: u32) -> std::path::PathBuf {
        let img = image::RgbaImage::from_pixel(l, h, image::Rgba([200, 30, 30, 255]));
        let chemin = dossier.join(nom);
        std::fs::create_dir_all(dossier).unwrap();
        img.save_with_format(&chemin, image::ImageFormat::Png).unwrap();
        chemin
    }

    fn images_de(blocs: &[Block]) -> Vec<note36_core::modele::ImageRef> {
        blocs.iter().filter_map(|b| b.image.clone()).collect()
    }

    #[test]
    fn inserer_une_image_choisie_puis_l_ecrire() {
        let banc = Banc::nouveau();
        let id = banc.ops().creer_note_rapide("Recette\nfarine\nsucre").unwrap();
        let Some(mut p) = EditeurPage::ouvrir(&banc.item(&id), &banc.trousseau) else {
            panic!("page en clair")
        };
        p.autoriser_images(true);
        let ctx = Context::default();
        let png = fichier_png(&banc.dossier.join("source"), "tarte.png", 64, 48);
        let texte = banc.dossier.join("source").join("pas-une-image.txt");
        std::fs::write(&texte, "bonjour, ceci n'est pas une image").unwrap();
        insertion::FAUX_FICHIERS.with(|f| *f.borrow_mut() = vec![png.clone(), texte]);
        edition(&mut p).aller(Position::new(0, 2), false);
        p.choisir_images(&ctx);
        assert!(p.images_en_attente() && p.non_ecrite());
        // Le propriétaire exécute l'écriture (ici sur place) : le bloc vient après le bloc du curseur.
        let Some(demande) = p.a_poser_image() else {
            panic!("une image à écrire")
        };
        assert_eq!(demande.page, id);
        assert!(p.a_poser_image().is_none(), "une à la fois");
        assert!(
            p.blocs().iter().all(|b| b.image.is_none()),
            "pas de bloc avant le fichier"
        );
        p.image_faite(demande.executer(&banc.dossier));
        assert!(p.poser_images_sur_place(&banc.dossier));
        assert_eq!(p.avis_image(), Some("Ce fichier n’est pas une image reconnue."));
        let blocs = p.blocs();
        let genres: Vec<BlockType> = blocs.iter().map(|b| b.genre.clone()).collect();
        assert_eq!(genres, [BlockType::Text, BlockType::Image, BlockType::Text]);
        assert_eq!(blocs[1].text, "", "légende vide");
        let image = images_de(&blocs).remove(0);
        assert_eq!(
            (image.mime.as_str(), image.width, image.height),
            ("image/png", 64, 48)
        );
        assert_eq!(
            note36_core::images::lire(&banc.dossier, &image).unwrap(),
            std::fs::read(&png).unwrap(),
            "fichier d'origine gardé tel quel"
        );
        // Une ligne par bloc : « farine » (curseur), l'image, « sucre » où va le curseur.
        assert_eq!(
            p.redaction.edition.curseur,
            Position::new(2, 0),
            "curseur sous l'image"
        );
        // Une étape d'annulation.
        assert!(edition(&mut p).annuler());
        assert!(p.blocs().iter().all(|b| b.image.is_none()));
        assert!(edition(&mut p).retablir());
        let t0 = Instant::now();
        assert!(p.ecrire_sur_place(&banc.ops(), t0, true));
        assert_eq!(images_de(&banc.item(&id).blocks), [image]);
    }

    /// FR-141 : en vue complète, « Coller » avec une cellule choisie pose l'image du
    /// presse-papiers dans la cellule ; elle est enregistrée au format D-064 et exportée en
    /// Markdown.
    #[test]
    fn coller_une_image_dans_une_cellule_choisie_de_la_page() {
        let banc = Banc::nouveau();
        let id = banc
            .ops()
            .creer_note_rapide(
                "Inventaire
objets",
            )
            .unwrap();
        let Some(mut p) = EditeurPage::ouvrir(&banc.item(&id), &banc.trousseau) else {
            panic!("page en clair")
        };
        p.autoriser_images(true);
        edition(&mut p).aller(Position::new(0, 6), false);
        let n = edition(&mut p).inserer_tableau_de(2, 2, true);
        edition(&mut p).enregistrer(1, false);
        p.redaction.cellules = Some(crate::redaction::tableau_page::SelectionCellules {
            ligne: n,
            ancre: (1, 1),
            fin: (1, 1),
        });
        let png = std::fs::read(fichier_png(&banc.dossier.join("source"), "c.png", 30, 20)).unwrap();
        insertion::FAUX_PRESSE_IMAGE
            .with(|f| *f.borrow_mut() = Some(insertion::PressePapiers::Image(Ok(png.clone()))));
        p.redaction.demander_collage_image();
        let ctx = Context::default();
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let cadre = ui.max_rect();
                p.sources_d_images(ui, cadre);
            });
        });
        assert!(p.poser_images_sur_place(&banc.dossier));
        assert!(images_de(&p.blocs()).is_empty(), "aucun bloc IMAGE");
        let table = edition(&mut p).tableau(n).cloned().unwrap();
        let image = table.images_a(1, 1)[0].clone();
        assert_eq!((image.width, image.height, image.largeur_pc), (30, 20, 0));
        assert_eq!(note36_core::images::lire(&banc.dossier, &image).unwrap(), png);
        assert!(p.ecrire_sur_place(&banc.ops(), Instant::now(), true));
        let disque = banc.item(&id);
        assert_eq!(disque.image_ids, std::slice::from_ref(&image.id));
        let md = note36_core::markdown::blocs_vers_markdown(&disque.blocks);
        assert!(md.contains("*(image : Image)*"), "{md}");
        // Ctrl+Z : l'image part d'un coup.
        assert!(edition(&mut p).annuler());
        assert!(edition(&mut p).tableau(n).unwrap().cell_images.is_empty());
    }

    /// Décision de la revue de FR-141 (comme Android 1.27) : des cellules copiées **dans 36Note**
    /// se recollent avec leurs images, en copies (nouveau fichier, nouvel identifiant, nouvelle
    /// clé), d'un coup ; le presse-papiers du système n'en porte que le texte et le HTML.
    #[test]
    fn copier_coller_des_cellules_emporte_leurs_images_en_copies() {
        use crate::redaction::tableau_page::SelectionCellules;
        let banc = Banc::nouveau();
        let id = banc.ops().creer_note_rapide("Inventaire\nobjets").unwrap();
        let Some(mut p) = EditeurPage::ouvrir(&banc.item(&id), &banc.trousseau) else {
            panic!("page en clair")
        };
        p.autoriser_images(true);
        edition(&mut p).aller(Position::new(0, 6), false);
        let n = edition(&mut p).inserer_tableau_de(2, 2, true);
        let png = std::fs::read(fichier_png(&banc.dossier.join("source"), "v.png", 30, 20)).unwrap();
        let originale =
            note36_core::images::enregistrer_octets(&banc.dossier, &png, "image/png", 30, 20).unwrap();
        edition(&mut p).modifier_tableau(n, |t| {
            t.definir_cellule(1, 1, "vase");
            assert!(t.ajouter_image_cellule(1, 1, originale.clone()));
            t.definir_cellule(0, 0, "Objet");
        });
        edition(&mut p).enregistrer(1, false);
        let theme = Prereglage::Sombre.theme(Mode::Complete);
        let ctx = Context::default();
        let evenement = |p: &mut EditeurPage, e: Event| {
            let _ = ctx.run(RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    p.redaction.traiter_cellules(ui, &e, &theme);
                    p.gestes_d_images(ctx, &banc.dossier);
                });
            });
        };
        p.redaction.cellules = Some(SelectionCellules {
            ligne: n,
            ancre: (1, 1),
            fin: (1, 1),
        });
        evenement(&mut p, Event::Copy);
        let (html, texte) = super::super::html::FAUX_PRESSE_PAPIERS
            .with(|f| f.borrow().clone())
            .unwrap();
        assert!(!html.contains("[image]"), "aucune image dans le HTML : {html}");
        assert!(texte.starts_with("vase"));
        // Collé sur « Objet » (0, 0) : rien avant la copie du fichier, puis tout d'un coup.
        p.redaction.cellules = Some(SelectionCellules {
            ligne: n,
            ancre: (0, 0),
            fin: (0, 0),
        });
        evenement(&mut p, Event::Paste(texte.clone()));
        assert_eq!(edition(&mut p).tableau(n).unwrap().rows[0][0], "Objet");
        assert!(p.images_en_attente());
        assert!(p.poser_images_sur_place(&banc.dossier));
        let table = edition(&mut p).tableau(n).cloned().unwrap();
        assert_eq!(table.rows[0][0], "vase");
        let copie = table.images_a(0, 0)[0].clone();
        assert_ne!(copie.id, originale.id, "un nouveau fichier");
        assert_ne!(copie.key, originale.key, "avec sa propre clé");
        assert_eq!((copie.width, copie.height, copie.version), (30, 20, 0));
        assert_eq!(note36_core::images::lire(&banc.dossier, &copie).unwrap(), png);
        assert_eq!(
            table.images_a(1, 1),
            std::slice::from_ref(&originale),
            "l'original reste"
        );
        assert!(p.ecrire_sur_place(&banc.ops(), Instant::now(), true));
        assert_eq!(banc.item(&id).image_ids, [copie.id.clone(), originale.id.clone()]);
        // Une seule étape d'annulation : texte et image partent ensemble.
        assert!(edition(&mut p).annuler());
        let table = edition(&mut p).tableau(n).cloned().unwrap();
        assert_eq!(table.rows[0][0], "Objet");
        assert!(table.images_a(0, 0).is_empty());
        // Un autre texte (venu d'ailleurs, qui a remplacé le HTML) : collage ordinaire, aucune
        // image.
        super::super::html::FAUX_PRESSE_PAPIERS.with(|f| *f.borrow_mut() = None);
        p.redaction.cellules = Some(SelectionCellules {
            ligne: n,
            ancre: (0, 1),
            fin: (0, 1),
        });
        evenement(&mut p, Event::Paste("autre".into()));
        assert!(!p.images_en_attente());
        let table = edition(&mut p).tableau(n).cloned().unwrap();
        assert_eq!(table.rows[0][1], "autre");
        assert!(table.images_a(0, 1).is_empty());
    }

    #[test]
    fn image_d_une_note_protegee_cle_jamais_en_clair() {
        let banc = Banc::nouveau();
        let id = banc.ops().creer_note_rapide("Secret\nligne").unwrap();
        banc.ops().proteger(&id, "mot de passe inventé", false).unwrap();
        let Some(mut p) = EditeurPage::ouvrir(&banc.item(&id), &banc.trousseau) else {
            panic!("coffre ouvert")
        };
        // Revue de FR-137 : « Enregistrer l'image sous… » de cette page prévient (fichier en clair).
        assert!(p.redaction.note_protegee());
        p.autoriser_images(true);
        let ctx = Context::default();
        let png = std::fs::read(fichier_png(&banc.dossier.join("source"), "s.png", 8, 8)).unwrap();
        insertion::FAUX_PRESSE_IMAGE
            .with(|f| *f.borrow_mut() = Some(insertion::PressePapiers::Image(Ok(png))));
        p.coller_image(&ctx);
        assert!(p.poser_images_sur_place(&banc.dossier));
        assert!(p.ecrire_sur_place(&banc.ops(), Instant::now(), true));
        let cle = images_de(&p.blocs()).remove(0).key;
        assert!(!cle.is_empty());
        let mut json = String::new();
        for entree in std::fs::read_dir(&banc.dossier).unwrap().flatten() {
            if entree.file_name().to_string_lossy().starts_with("36note.json") {
                json.push_str(&std::fs::read_to_string(entree.path()).unwrap());
            }
        }
        assert!(json.contains(&id), "36note.json lu");
        assert!(!json.contains(&cle), "la clé de l'image n'apparaît pas en clair");
    }

    #[test]
    fn ctrl_v_d_une_capture_et_fichiers_deposes() {
        let ctx = Context::default();
        let mut p = page("Captures", vec![texte("début", BlockType::Text)]);
        p.autoriser_images(true);
        let dossier = dossier_jetable();
        evenements(&ctx, &mut p, vec![]);
        evenements(&ctx, &mut p, vec![]);
        assert!(p.redaction.a_le_focus(), "la zone prend le focus");
        let rgba = vec![255u8; 4 * 3 * 4];
        let png = crate::redaction::image_page::png_de_rgba(4, 3, &rgba).unwrap();
        insertion::FAUX_PRESSE_IMAGE
            .with(|f| *f.borrow_mut() = Some(insertion::PressePapiers::Image(Ok(png))));
        let relache = Event::Key {
            key: Key::V,
            physical_key: None,
            pressed: false,
            repeat: false,
            modifiers: Modifiers::COMMAND,
        };
        evenements(&ctx, &mut p, vec![relache]);
        assert!(p.poser_images_sur_place(&dossier));
        assert_eq!(images_de(&p.blocs()).len(), 1);
        // Fichier déposé sur la page.
        let chemin = fichier_png(&dossier.join("source"), "d.png", 5, 5);
        let entree = RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1000.0, 700.0))),
            dropped_files: vec![egui::DroppedFile {
                path: Some(chemin),
                ..Default::default()
            }],
            ..Default::default()
        };
        let mut images = Images::nouvelles(dossier.clone());
        let t = theme();
        let _ = ctx.run(entree, |ctx| {
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ctx, |ui| p.afficher(ui, &t, &mut images, &dossier));
        });
        assert!(p.poser_images_sur_place(&dossier));
        assert_eq!(images_de(&p.blocs()).len(), 2);
        // Fichiers copiés dans l'Explorateur puis collés.
        let copie = fichier_png(&dossier.join("source"), "e.png", 6, 2);
        insertion::FAUX_PRESSE_IMAGE
            .with(|f| *f.borrow_mut() = Some(insertion::PressePapiers::Fichiers(vec![copie])));
        p.coller_image(&ctx);
        assert!(p.poser_images_sur_place(&dossier));
        assert_eq!(images_de(&p.blocs()).len(), 3);
        // Presse-papiers avec du texte : rien (le texte est collé par la zone).
        p.coller_image(&ctx);
        assert!(p.a_poser_image().is_none());
        assert!(!p.images_en_attente());
        let _ = std::fs::remove_dir_all(&dossier);
    }

    /// « Coller » du ruban : l'image du presse-papiers n'est lue et collée qu'une fois.
    #[test]
    fn coller_du_ruban_ne_pose_l_image_qu_une_fois() {
        let ctx = Context::default();
        let mut p = page("Captures", vec![texte("début", BlockType::Text)]);
        p.autoriser_images(true);
        evenements(&ctx, &mut p, vec![]);
        evenements(&ctx, &mut p, vec![]);
        let png = crate::redaction::image_page::png_de_rgba(4, 3, &[255u8; 4 * 3 * 4]).unwrap();
        insertion::FAUX_PRESSE_IMAGE
            .with(|f| *f.borrow_mut() = Some(insertion::PressePapiers::Image(Ok(png))));
        let lances = p.images.lances;
        // Premier bouton du ruban, en haut à gauche.
        let bouton = pos2(34.0, 18.0);
        for pressed in [true, false] {
            evenements(
                &ctx,
                &mut p,
                vec![
                    Event::PointerMoved(bouton),
                    Event::PointerButton {
                        pos: bouton,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    },
                ],
            );
        }
        evenements(&ctx, &mut p, vec![]);
        assert_eq!(p.images.lances, lances + 1, "un seul collage");
        let dossier = dossier_jetable();
        assert!(p.poser_images_sur_place(&dossier));
        assert_eq!(images_de(&p.blocs()).len(), 1);
        let _ = std::fs::remove_dir_all(&dossier);
    }

    /// Ctrl+V tapé vite, Ctrl levé avant V : l'image est collée quand même. Un V relâché après
    /// une vraie frappe, après Win+V ou après Ctrl+Maj+V ne colle rien.
    #[test]
    fn ctrl_v_d_une_capture_ctrl_leve_avant_v() {
        let maj = Modifiers {
            shift: true,
            ..Modifiers::COMMAND
        };
        let v = |pressed| Event::Key {
            key: Key::V,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        // Suite d'images : (touches de modification tenues, événements).
        type Suite = Vec<(Modifiers, Vec<Event>)>;
        let essais: [(Suite, usize); 5] = [
            (
                vec![(Modifiers::COMMAND, vec![]), (Modifiers::NONE, vec![v(false)])],
                1,
            ),
            (
                vec![
                    (Modifiers::COMMAND, vec![]),
                    (Modifiers::NONE, vec![]),
                    (Modifiers::NONE, vec![v(false)]),
                ],
                1,
            ),
            (
                vec![
                    (Modifiers::COMMAND, vec![]),
                    (Modifiers::NONE, vec![v(true)]),
                    (Modifiers::NONE, vec![v(false)]),
                ],
                0,
            ),
            (vec![(Modifiers::NONE, vec![v(false)])], 0),
            (vec![(maj, vec![]), (Modifiers::NONE, vec![v(false)])], 0),
        ];
        for (n, (suite, attendu)) in essais.into_iter().enumerate() {
            let ctx = Context::default();
            let mut p = page("Captures", vec![texte("début", BlockType::Text)]);
            p.autoriser_images(true);
            evenements(&ctx, &mut p, vec![]);
            evenements(&ctx, &mut p, vec![]);
            let lances = p.images.lances;
            let dossier = dossier_jetable();
            let mut images = Images::nouvelles(dossier.clone());
            for (modifiers, events) in suite {
                let entree = RawInput {
                    events,
                    modifiers,
                    ..Default::default()
                };
                let _ = ctx.run(entree, |ctx| {
                    egui::CentralPanel::default()
                        .show(ctx, |ui| p.afficher(ui, &theme(), &mut images, &dossier));
                });
            }
            assert_eq!(p.images.lances - lances, attendu, "essai {n}");
        }
    }

    #[test]
    fn pivoter_aligner_taille_et_menu_de_l_image() {
        let ctx = Context::default();
        let dossier = dossier_jetable();
        let octets = std::fs::read(fichier_png(&dossier.join("source"), "r.png", 40, 20)).unwrap();
        let preparee = crate::redaction::image_page::preparer(&octets).unwrap();
        let mut reference = crate::redaction::image_page::enregistrer(&dossier, &preparee).unwrap();
        reference.largeur_telephone = 0.4;
        let mut p = page(
            "Photo",
            vec![
                texte("avant", BlockType::Text),
                Block {
                    genre: BlockType::Image,
                    image: Some(reference.clone()),
                    ..Block::default()
                },
                texte("après", BlockType::Text),
            ],
        );
        p.autoriser_images(true);
        evenements(&ctx, &mut p, vec![]);
        evenements(&ctx, &mut p, vec![]);
        let Some((&n, &rect)) = p.redaction.rects_images.iter().next() else {
            panic!("image peinte")
        };
        assert_eq!(rect.size(), vec2(40.0, 20.0));
        // Clic droit : le menu de l'image s'ouvre.
        let clic = |pos, bouton, pressed| Event::PointerButton {
            pos,
            button: bouton,
            pressed,
            modifiers: Modifiers::NONE,
        };
        let centre = rect.center();
        evenements(
            &ctx,
            &mut p,
            vec![
                Event::PointerMoved(centre),
                clic(centre, egui::PointerButton::Secondary, true),
            ],
        );
        evenements(
            &ctx,
            &mut p,
            vec![clic(centre, egui::PointerButton::Secondary, false)],
        );
        assert_eq!(p.redaction.menu_image, Some(n));
        // Échap ferme le menu.
        evenements(&ctx, &mut p, vec![touche(Key::Escape)]);
        evenements(&ctx, &mut p, vec![]);
        // Poignée (image choisie d'un clic, FR-126) : la largeur s'écrit au relâchement
        // seulement, bornée.
        let coin = rect.right_bottom();
        let primaire = egui::PointerButton::Primary;
        evenements(
            &ctx,
            &mut p,
            vec![Event::PointerMoved(centre), clic(centre, primaire, true)],
        );
        evenements(&ctx, &mut p, vec![clic(centre, primaire, false)]);
        evenements(&ctx, &mut p, vec![]);
        assert!(p.redaction.image_choisie(n));
        evenements(
            &ctx,
            &mut p,
            vec![Event::PointerMoved(coin), clic(coin, primaire, true)],
        );
        evenements(&ctx, &mut p, vec![Event::PointerMoved(coin + vec2(30.0, 5.0))]);
        evenements(&ctx, &mut p, vec![Event::PointerMoved(coin + vec2(60.0, 5.0))]);
        assert_eq!(
            images_de(&p.blocs())[0].largeur_pc,
            0,
            "rien d'écrit pendant le glisser"
        );
        evenements(&ctx, &mut p, vec![clic(coin + vec2(60.0, 5.0), primaire, false)]);
        let apres = images_de(&p.blocs()).remove(0);
        // Coin tiré de (60, 5) sur une image de 40 × 20 : projection sur la diagonale, +50.
        assert!((88..=92).contains(&apres.largeur_pc), "{}", apres.largeur_pc);
        assert_eq!(apres.largeur_telephone, 0.4, "largeurTelephone jamais modifiée");
        assert_eq!(super::super::image_vue::largeur_pc(10.0), 48);
        assert_eq!(super::super::image_vue::largeur_pc(9000.0), 8000);
        // Double-clic sur la poignée : taille automatique (après le délai d'un double-clic, le
        // clic qui a choisi l'image ne compte pas).
        for _ in 0..50 {
            evenements(&ctx, &mut p, vec![]);
        }
        let Some(&rect) = p.redaction.rects_images.get(&n) else {
            panic!("image peinte")
        };
        let coin = rect.right_bottom();
        for _ in 0..2 {
            evenements(
                &ctx,
                &mut p,
                vec![Event::PointerMoved(coin), clic(coin, primaire, true)],
            );
            evenements(&ctx, &mut p, vec![clic(coin, primaire, false)]);
        }
        assert_eq!(images_de(&p.blocs())[0].largeur_pc, 0);
        // Centrer, puis pivoter à droite par le menu : même id, même clé, dimensions échangées.
        p.redaction
            .aligner_image(n, Some(note36_core::modele::Alignement::Centre), 1);
        assert_eq!(p.blocs()[1].alignement.as_deref(), Some("CENTRE"));
        p.redaction.action_image = Some(super::super::image_vue::ActionImage::Pivoter(
            reference.clone(),
            1,
        ));
        p.gestes_d_images(&ctx, &dossier);
        assert!(p.poser_images_sur_place(&dossier));
        let tournee = images_de(&p.blocs()).remove(0);
        assert_eq!(
            (tournee.id.as_str(), tournee.key.as_str()),
            (reference.id.as_str(), reference.key.as_str())
        );
        assert_eq!((tournee.width, tournee.height, tournee.version), (20, 40, 1));
        assert_eq!(tournee.largeur_telephone, 0.4);
        assert_eq!(p.blocs()[1].alignement.as_deref(), Some("CENTRE"));
        // « Enregistrer l'image sous… » : octets déchiffrés.
        let cible = dossier.join("copie.png");
        insertion::FAUSSE_DESTINATION.with(|f| *f.borrow_mut() = Some(cible.clone()));
        p.redaction.action_image = Some(super::super::image_vue::ActionImage::Enregistrer(tournee.clone()));
        p.gestes_d_images(&ctx, &dossier);
        assert_eq!(
            std::fs::read(&cible).unwrap(),
            note36_core::images::lire(&dossier, &tournee).unwrap()
        );
        // Supprimer l'image.
        assert!(p.redaction.edition.supprimer_image(n));
        assert!(images_de(&p.blocs()).is_empty());
        let _ = std::fs::remove_dir_all(&dossier);
    }

    #[test]
    fn pivoter_sans_images_branchees_ne_bloque_pas_la_page() {
        // Revue de FR-064 : sans `autoriser_images`, la rotation restait en file et la page
        // restait « non écrite » pour toujours.
        let ctx = Context::default();
        let dossier = dossier_jetable();
        let octets = std::fs::read(fichier_png(&dossier.join("source"), "r.png", 40, 20)).unwrap();
        let preparee = crate::redaction::image_page::preparer(&octets).unwrap();
        let reference = crate::redaction::image_page::enregistrer(&dossier, &preparee).unwrap();
        let mut p = page(
            "Photo",
            vec![Block {
                genre: BlockType::Image,
                image: Some(reference.clone()),
                ..Block::default()
            }],
        );
        evenements(&ctx, &mut p, vec![]);
        p.redaction.action_image = Some(crate::redaction::image_vue::ActionImage::Pivoter(reference, 1));
        evenements(&ctx, &mut p, vec![]);
        assert!(!p.images_en_attente());
        assert!(!p.non_ecrite());
        assert!(p.avis_image().is_some(), "l'utilisateur est prévenu");
        let _ = std::fs::remove_dir_all(&dossier);
    }

    // ------------------------------------------------------------ FR-117

    /// Page d'une image PNG inventée de 40 × 20 écrite dans un dossier jetable.
    fn page_d_une_image() -> (EditeurPage, std::path::PathBuf, note36_core::modele::ImageRef) {
        let dossier = dossier_jetable();
        let octets = std::fs::read(fichier_png(&dossier.join("source"), "r.png", 40, 20)).unwrap();
        let preparee = crate::redaction::image_page::preparer(&octets).unwrap();
        let reference = crate::redaction::image_page::enregistrer(&dossier, &preparee).unwrap();
        let mut p = page(
            "Photo",
            vec![
                texte("avant", BlockType::Text),
                Block {
                    genre: BlockType::Image,
                    image: Some(reference.clone()),
                    ..Block::default()
                },
                texte("après", BlockType::Text),
            ],
        );
        p.autoriser_images(true);
        (p, dossier, reference)
    }

    /// Dimensions réelles du fichier de l'image.
    fn dimensions_du_fichier(
        dossier: &std::path::Path,
        reference: &note36_core::modele::ImageRef,
    ) -> (i32, i32) {
        let octets = note36_core::images::lire(dossier, reference).unwrap();
        let image = image::load_from_memory(&octets).unwrap();
        (image.width() as i32, image.height() as i32)
    }

    #[test]
    fn copier_l_image_hors_du_fil_d_interface() {
        let (mut p, dossier, reference) = page_d_une_image();
        let ctx = Context::default();
        let copiee = |p: &mut EditeurPage, reference: note36_core::modele::ImageRef| {
            p.redaction.action_image = Some(crate::redaction::image_vue::ActionImage::Copier(reference));
            let sortie = ctx.run(RawInput::default(), |ctx| p.gestes_d_images(ctx, &dossier));
            sortie.platform_output.commands.iter().find_map(|c| match c {
                egui::OutputCommand::CopyImage(i) => Some(i.size),
                _ => None,
            })
        };
        let lances = p.images.lances;
        assert_eq!(copiee(&mut p, reference.clone()), Some([40, 20]));
        assert_eq!(p.images.lances, lances + 1, "lu et décodé par un fil à part");
        assert!(!p.images_en_attente());
        assert!(p.avis_image().is_none());
        // Fichier absent : refus affiché, rien dans le presse-papiers.
        let mut absente = reference;
        absente.id = "inventee-absente".into();
        assert_eq!(copiee(&mut p, absente), None);
        assert_eq!(p.images.lances, lances + 2);
        assert!(p.avis_image().is_some());
        let _ = std::fs::remove_dir_all(&dossier);
    }

    /// FR-093 : Ctrl+C d'une image sélectionnée seule passe par le même fil que « Copier
    /// l'image » (FR-117) : rien n'est décodé sur le fil d'interface.
    #[test]
    fn ctrl_c_d_une_image_seule_hors_du_fil_d_interface() {
        let (mut p, dossier, reference) = page_d_une_image();
        let ctx = Context::default();
        let mut images = Images::nouvelles(dossier.clone());
        let t = theme();
        let mut image_de_page = |p: &mut EditeurPage, events: Vec<Event>| {
            let entree = RawInput {
                screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1000.0, 700.0))),
                events,
                ..Default::default()
            };
            ctx.run(entree, |ctx| {
                egui::CentralPanel::default()
                    .frame(egui::Frame::NONE)
                    .show(ctx, |ui| p.afficher(ui, &t, &mut images, &dossier));
            })
        };
        image_de_page(&mut p, vec![]);
        let n = p.redaction.edition.ligne_de_l_image(&reference.id).unwrap();
        p.redaction.edition.selectionner_ligne(n, false);
        let lances = p.images.lances;
        let mut copiee = None;
        let mut sorties = vec![image_de_page(&mut p, vec![Event::Copy])];
        assert_eq!(p.images.lances, lances + 1, "lu et décodé par un fil à part");
        for _ in 0..200 {
            if let Some(taille) = sorties
                .iter()
                .flat_map(|s| &s.platform_output.commands)
                .find_map(|c| match c {
                    egui::OutputCommand::CopyImage(i) => Some(i.size),
                    _ => None,
                })
            {
                copiee = Some(taille);
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
            sorties = vec![image_de_page(&mut p, vec![])];
        }
        assert_eq!(copiee, Some([40, 20]));
        assert!(p.avis_image().is_none());
        drop(images);
        let _ = std::fs::remove_dir_all(&dossier);
    }

    #[test]
    fn annuler_apres_une_rotation_garde_les_proportions() {
        let (mut p, dossier, reference) = page_d_une_image();
        let ctx = Context::default();
        let n = p.redaction.edition.ligne_de_l_image(&reference.id).unwrap();
        // Une étape d'annulation avant la rotation : taille choisie.
        assert!(p.redaction.edition.modifier_image(n, |i| i.largeur_pc = 120));
        p.redaction.edition.enregistrer(10_000, false);
        let enregistree = p.redaction.edition.generation;
        p.redaction.action_image = Some(crate::redaction::image_vue::ActionImage::Pivoter(
            reference.clone(),
            1,
        ));
        p.gestes_d_images(&ctx, &dossier);
        assert!(p.poser_images_sur_place(&dossier));
        let tournee = images_de(&p.blocs()).remove(0);
        assert_eq!((tournee.width, tournee.height, tournee.version), (20, 40, 1));
        assert_eq!(dimensions_du_fichier(&dossier, &tournee), (20, 40));
        assert_ne!(p.redaction.edition.generation, enregistree, "la page sera écrite");
        // Annuler défait la taille choisie, pas la rotation : la référence suit le fichier.
        assert!(p.redaction.edition.annuler());
        let apres = images_de(&p.blocs()).remove(0);
        assert_eq!(apres.largeur_pc, 0);
        assert_eq!((apres.width, apres.height, apres.version), (20, 40, 1));
        assert!(
            !p.redaction.edition.annuler(),
            "plus rien à annuler : la rotation n'a pas fait d'étape"
        );
        assert!(p.redaction.edition.retablir());
        let apres = images_de(&p.blocs()).remove(0);
        assert_eq!(apres.largeur_pc, 120);
        assert_eq!((apres.width, apres.height, apres.version), (20, 40, 1));
        // Deux rotations de suite partent chacune de la référence à jour.
        for _ in 0..2 {
            p.redaction.action_image = Some(crate::redaction::image_vue::ActionImage::Pivoter(
                reference.clone(),
                1,
            ));
            p.gestes_d_images(&ctx, &dossier);
        }
        assert!(p.poser_images_sur_place(&dossier));
        let deux_fois = images_de(&p.blocs()).remove(0);
        assert_eq!(
            (deux_fois.width, deux_fois.height, deux_fois.version),
            (20, 40, 3)
        );
        assert_eq!(dimensions_du_fichier(&dossier, &deux_fois), (20, 40));
        let _ = std::fs::remove_dir_all(&dossier);
    }

    #[test]
    fn bloc_supprime_pendant_une_rotation() {
        let (mut p, dossier, reference) = page_d_une_image();
        let ctx = Context::default();
        let n = p.redaction.edition.ligne_de_l_image(&reference.id).unwrap();
        // Supprimé pendant que le fil d'écriture tourne le fichier.
        p.redaction.action_image = Some(crate::redaction::image_vue::ActionImage::Pivoter(
            reference.clone(),
            1,
        ));
        p.gestes_d_images(&ctx, &dossier);
        let demande = p.a_poser_image().unwrap();
        assert!(p.redaction.edition.supprimer_image(n));
        p.redaction.edition.enregistrer(10_000, false);
        p.image_faite(demande.executer(&dossier));
        assert!(images_de(&p.blocs()).is_empty());
        assert!(!p.images_en_attente());
        // Annuler la suppression ramène une référence qui suit le fichier tourné.
        assert!(p.redaction.edition.annuler());
        let revenue = images_de(&p.blocs()).remove(0);
        assert_eq!((revenue.width, revenue.height, revenue.version), (20, 40, 1));
        assert_eq!(dimensions_du_fichier(&dossier, &revenue), (20, 40));

        // Supprimé avant que la rotation parte : rien n'est tourné.
        let avant = std::fs::read(note36_core::images::fichier(&dossier, &revenue.id).unwrap()).unwrap();
        p.redaction.action_image = Some(crate::redaction::image_vue::ActionImage::Pivoter(
            revenue.clone(),
            1,
        ));
        p.gestes_d_images(&ctx, &dossier);
        let n = p.redaction.edition.ligne_de_l_image(&revenue.id).unwrap();
        assert!(p.redaction.edition.supprimer_image(n));
        p.redaction.edition.enregistrer(20_000, false);
        assert!(p.a_poser_image().is_none());
        assert!(!p.images_en_attente());
        assert_eq!(
            std::fs::read(note36_core::images::fichier(&dossier, &revenue.id).unwrap()).unwrap(),
            avant
        );
        assert!(p.redaction.edition.annuler());
        let encore = images_de(&p.blocs()).remove(0);
        assert_eq!((encore.width, encore.height, encore.version), (20, 40, 1));
        let _ = std::fs::remove_dir_all(&dossier);
    }

    /// FR-118 : un clic sur le titre ouvre sa saisie ; Entrée valide (titre relevé par
    /// `titre_valide`, texte de la page intact) ; Échap abandonne ; un titre vide est refusé.
    #[test]
    fn titre_modifiable_dans_l_en_tete() {
        let ctx = Context::default();
        let mut p = page("Courses", vec![texte("Lait", BlockType::Text)]);
        let textes = deux_images(&ctx, &mut p, 1000.0, 700.0);
        let Some(titre) = textes.iter().find(|t| t.galley.job.text == "Courses") else {
            panic!("titre peint")
        };
        let ou = titre.pos + vec2(10.0, 10.0);
        let clic = |ctx: &Context, p: &mut EditeurPage| {
            let bouton = |pressed| Event::PointerButton {
                pos: ou,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            };
            evenements(ctx, p, vec![Event::PointerMoved(ou), bouton(true)]);
            evenements(ctx, p, vec![bouton(false)]);
            evenements(ctx, p, vec![]);
        };
        let tout_effacer = || {
            let mut e = vec![Event::Key {
                key: Key::A,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::COMMAND,
            }];
            e.push(touche(Key::Backspace));
            e
        };
        clic(&ctx, &mut p);
        assert!(
            p.redaction.page.as_ref().is_some_and(|e| e.saisie.is_some()),
            "saisie ouverte"
        );
        evenements(&ctx, &mut p, tout_effacer());
        evenements(&ctx, &mut p, vec![Event::Text("Courses du samedi".into())]);
        evenements(&ctx, &mut p, vec![touche(Key::Enter)]);
        assert_eq!(p.titre_valide().as_deref(), Some("Courses du samedi"));
        assert_eq!(p.titre(), "Courses du samedi");
        assert_eq!(p.blocs()[0].text, "Lait", "le texte de la page est intact");
        assert!(!p.modifiee(), "le titre ne passe pas par l'écriture de la page");
        // Échap : abandonné.
        clic(&ctx, &mut p);
        evenements(&ctx, &mut p, vec![Event::Text(" bis".into())]);
        evenements(&ctx, &mut p, vec![touche(Key::Escape)]);
        assert_eq!(p.titre_valide(), None);
        assert_eq!(p.titre(), "Courses du samedi");
        // Titre vide : refusé.
        clic(&ctx, &mut p);
        evenements(&ctx, &mut p, tout_effacer());
        evenements(&ctx, &mut p, vec![touche(Key::Enter)]);
        assert_eq!(p.titre_valide(), None);
        assert_eq!(p.titre(), "Courses du samedi");
    }

    /// FR-118 (capture de FR-055) : l'image du document des vecteurs est un vrai PNG de 2 × 2
    /// pixels (rouge, sarcelle, orange, bleu ardoise) : elle se déchiffre, se décode et devient
    /// une texture peinte aux tailles attendues (2 × 2 points en « taille d'origine », 120 × 120
    /// avec `largeurPc` 120) ; jamais le cadre d'attente.
    #[test]
    fn image_du_vecteur_reellement_peinte() {
        use egui::TextureId;
        let chemin = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/vecteurs/android/document.json");
        let Ok(contenu) = std::fs::read_to_string(&chemin) else {
            eprintln!("document Android absent (FR-002) : test sauté");
            return;
        };
        let vecteur: serde_json::Value =
            serde_json::from_str(contenu.trim_start_matches('\u{feff}')).unwrap();
        let document: Note36Document =
            serde_json::from_str(vecteur["note36Texte"].as_str().unwrap()).unwrap();
        let dossier = dossier_jetable();
        std::fs::create_dir_all(&dossier).unwrap();
        for (id, chiffre) in &document.images {
            note36_core::images::reposer_chiffre(&dossier, id, chiffre).unwrap();
        }
        let item = document
            .items
            .iter()
            .find(|i| i.blocks.iter().any(|b| b.image.is_some()))
            .unwrap();
        let reference = item.blocks.iter().find_map(|b| b.image.clone()).unwrap();
        // Les pixels du fichier.
        let pixels = crate::images::lire_et_decoder(&dossier, &reference, 4096).unwrap();
        let couleurs: Vec<[u8; 3]> = pixels.pixels.iter().map(|c| [c.r(), c.g(), c.b()]).collect();
        assert_eq!(
            couleurs,
            vec![
                [0xe6, 0x39, 0x46],
                [0x2a, 0x9d, 0x8f],
                [0xf4, 0xa2, 0x61],
                [0x26, 0x46, 0x53]
            ]
        );
        // Peinte : des maillages texturés (hors atlas des polices) aux tailles attendues.
        let Some(mut p) = EditeurPage::ouvrir(item, &Trousseau::nouveau()) else {
            panic!("note en clair")
        };
        let ctx = Context::default();
        let mut images = Images::nouvelles(dossier.clone());
        let t = theme();
        let mut tailles = Vec::new();
        for _ in 0..200 {
            let entree = RawInput {
                screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1200.0, 30_000.0))),
                ..Default::default()
            };
            let sortie = ctx.run(entree, |ctx| {
                egui::CentralPanel::default()
                    .frame(egui::Frame::NONE)
                    .show(ctx, |ui| p.afficher(ui, &t, &mut images, &dossier));
            });
            fn maillages(forme: &Shape, sortie: &mut Vec<egui::Vec2>) {
                match forme {
                    Shape::Vec(v) => v.iter().for_each(|f| maillages(f, sortie)),
                    Shape::Mesh(m) if m.texture_id != TextureId::default() => {
                        sortie.push(m.calc_bounds().size());
                    }
                    Shape::Rect(r)
                        if r.brush
                            .as_ref()
                            .is_some_and(|b| b.fill_texture_id != TextureId::default()) =>
                    {
                        sortie.push(r.rect.size());
                    }
                    _ => {}
                }
            }
            tailles.clear();
            for c in &sortie.shapes {
                maillages(&c.shape, &mut tailles);
            }
            if tailles.len() >= 2 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(tailles.contains(&vec2(2.0, 2.0)), "{tailles:?}");
        assert!(tailles.contains(&vec2(120.0, 120.0)), "{tailles:?}");
        let _ = std::fs::remove_dir_all(&dossier);
    }
}
