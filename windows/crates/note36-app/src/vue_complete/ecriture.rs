//! Écritures de la vue complète (D-042) : chaque action qui modifie les données part au fil
//! d'écriture ([`crate::onglets::ecrivain`], `Demande::Vue`) ; l'interface n'appelle jamais
//! `Operations` ni `modifier_fichier` elle-même.
//!
//! - Les créations rendent l'id créé ([`IssueVue`]) : la vue ouvre alors la section ou la page,
//!   et propose son renommage.
//! - Une page déplacée emmène ses sous-pages **dans la même transaction**
//!   (`Operations::deplacer_ensemble`, FR-056) : tout part, ou rien. De même, une sous-page
//!   naît avec sa relation (`Operations::creer_sous_page`) et un nouvel ordre s'écrit en entier
//!   (`Operations::definir_positions`) en une transaction (FR-119).
//! - Une suppression nettoie ensuite `meta-pc.json` (D-024).
//! - La mémoire de la vue (`config.json`, `vueComplete`) passe aussi par ici ; un échec est
//!   réessayé pour de vrai une seconde plus tard (FR-056).
//! - Une page supprimée ailleurs est recréée ici (D-046, [`recreer`]) : même dossier (ou la
//!   racine s'il a disparu et que la page n'était pas protégée), même porteur de protection
//!   exigé (D-028 : jamais un texte protégé réécrit en clair).

use std::time::Instant;

use note36_core::arborescence;
use note36_core::corbeille::Origine;
use note36_core::donnees_pc::{Config, MemoireVueComplete};
use note36_core::magasin::{ErreurMagasin, Magasin};
use note36_core::operations::Operations;
use note36_core::rapide::VersionRapide;
use note36_core::trousseau::Trousseau;

use super::{Dialogue, NOUVEAU_GROUPE, NOUVEL_ESSAI_MEMOIRE, NOUVELLE_PAGE, NOUVELLE_SECTION, VueComplete};
use crate::coffres_ui::deverrouillage;
use crate::onglets::ecrivain::{Demande, Reponse};
use crate::redaction::Recreation;

/// Une écriture demandée par la vue complète.
#[derive(Debug, Clone, PartialEq)]
pub enum OperationVue {
    CreerPortefeuille {
        titre: String,
        couleur: i32,
    },
    CreerSection {
        portefeuille: String,
        /// Clé du portefeuille dans la mémoire de la vue (pour ouvrir la section créée).
        cle_portefeuille: String,
        titre: String,
        couleur: i32,
    },
    /// Nouveau groupe de pages : un dossier dans la section ou le groupe `parent` (FR-149).
    CreerGroupe {
        parent: String,
        titre: String,
    },
    /// Nouvelle page dans `parent` ; `mere` : sous-page de cette page (FR-055).
    CreerPage {
        parent: Option<String>,
        mere: Option<String>,
        titre: String,
    },
    Renommer {
        id: String,
        titre: String,
    },
    Colorer {
        id: String,
        couleur: i32,
    },
    Supprimer {
        id: String,
    },
    FaireSousPage {
        page: String,
        mere: String,
    },
    Promouvoir {
        page: String,
    },
    /// Déplacer ces éléments (une page et ses sous-pages) en une seule transaction.
    Deplacer {
        ids: Vec<String>,
        parent: Option<String>,
    },
    /// Nouvelles positions (`Item.position`) de ces éléments frères.
    Positions(Vec<(String, i32)>),
    /// Épingler / désépingler (FR-056).
    Epingler {
        id: String,
        epingle: bool,
    },
    /// Note temporaire (échéance en ms) ou permanente (FR-056, fenêtre de FR-044).
    Expiration {
        id: String,
        expiration: Option<i64>,
    },
    /// Ranger la mémoire de la vue dans `config.json`.
    Memoire(MemoireVueComplete),
    /// Recréer une page supprimée ailleurs avec le contenu de l'éditeur (D-046).
    Recreer(Recreation),
}

/// Ce qu'une écriture réussie rend à la vue.
#[derive(Debug, Clone, PartialEq)]
pub enum IssueVue {
    Fait,
    PortefeuilleCree(String),
    SectionCreee {
        cle_portefeuille: String,
        id: String,
    },
    PageCreee(String),
    /// Groupe de pages créé (FR-149) : proposé au renommage.
    GroupeCree(String),
    /// Page supprimée ailleurs recréée : `ancienne` → `nouvelle`, écrite avec `version`.
    PageRecreee {
        ancienne: String,
        nouvelle: String,
        parent: Option<String>,
        porteur: Option<String>,
        version: VersionRapide,
    },
}

/// Exécute l'écriture (sur le fil d'écriture ; directement dans les tests).
pub fn executer(
    magasin: &Magasin,
    trousseau: &Trousseau,
    operation: OperationVue,
) -> Result<IssueVue, String> {
    let ops = Operations::new(magasin, trousseau);
    let texte = |e: &dyn std::fmt::Display| e.to_string();
    match operation {
        OperationVue::CreerPortefeuille { titre, couleur } => ops
            .creer_dossier(None, &titre, couleur)
            .map(IssueVue::PortefeuilleCree)
            .map_err(|e| texte(&e)),
        OperationVue::CreerSection {
            portefeuille,
            cle_portefeuille,
            titre,
            couleur,
        } => ops
            .creer_dossier(Some(&portefeuille), &titre, couleur)
            .map(|id| IssueVue::SectionCreee { cle_portefeuille, id })
            .map_err(|e| texte(&e)),
        OperationVue::CreerGroupe { parent, titre } => ops
            .creer_dossier(Some(&parent), &titre, 0)
            .map(IssueVue::GroupeCree)
            .map_err(|e| texte(&e)),
        // Une sous-page naît dans le dossier de sa mère, avec sa relation, en une transaction.
        OperationVue::CreerPage { parent, mere, titre } => match &mere {
            Some(m) => ops.creer_sous_page(m, &titre),
            None => ops.creer_note(parent.as_deref(), &titre, 0, Vec::new()),
        }
        .map(IssueVue::PageCreee)
        .map_err(|e| texte(&e)),
        OperationVue::Renommer { id, titre } => fait(ops.renommer(&id, &titre)),
        OperationVue::Colorer { id, couleur } => fait(ops.colorer(&id, couleur)),
        OperationVue::Epingler { id, epingle } => fait(ops.epingler(&id, epingle)),
        OperationVue::Expiration { id, expiration } => fait(ops.definir_expiration(&id, expiration)),
        OperationVue::Supprimer { id } => {
            ops.supprimer(&id, Origine::Application).map_err(|e| texte(&e))?;
            // D-024 : `meta-pc.json` ne cite plus les éléments partis.
            if let Err(e) = crate::entretien::nettoyer_meta_pc(magasin) {
                eprintln!("36note : nettoyage de meta-pc.json : {e}");
            }
            Ok(IssueVue::Fait)
        }
        OperationVue::FaireSousPage { page, mere } => {
            fait(arborescence::faire_sous_page(magasin, &page, &mere))
        }
        OperationVue::Promouvoir { page } => fait(arborescence::promouvoir(magasin, &page).map(|_| ())),
        OperationVue::Deplacer { ids, parent } => {
            fait(ops.deplacer_ensemble(&ids, parent.as_deref()).map(|_| ()))
        }
        OperationVue::Positions(positions) => fait(ops.definir_positions(&positions)),
        OperationVue::Recreer(recreation) => recreer(magasin, trousseau, recreation),
        OperationVue::Memoire(memoire) => fait(
            magasin
                .modifier_fichier::<Config, _, ErreurMagasin>(|c| {
                    c.vue_complete = memoire;
                    Ok(())
                })
                .map(|_| ()),
        ),
    }
}

/// Raison du refus quand la page recréée perdrait sa protection.
pub const PROTECTION_PERDUE: &str = "Cette page était protégée et sa protection a disparu avec elle : \
la recréer l’écrirait en clair. Copiez son texte si besoin, puis abandonnez vos modifications.";

/// Recrée une page supprimée ailleurs (D-046) dans son dossier ; dossier disparu : à la racine
/// (« Non classées »), seulement si la page n'était pas protégée. La page recréée doit avoir le
/// même porteur de protection que l'ancienne, sinon refus et rien n'est écrit ; dans un coffre,
/// elle est écrite chiffrée (règle de D-028, appliquée par `creer_note`).
fn recreer(magasin: &Magasin, trousseau: &Trousseau, r: Recreation) -> Result<IssueVue, String> {
    let base = magasin.lire().map_err(|e| e.to_string())?;
    let parent = r
        .parent
        .filter(|p| base.iter().any(|i| i.id == *p && i.est_dossier()));
    let cible = parent
        .as_deref()
        .and_then(|p| deverrouillage::porteur_dans(&base, p))
        .map(|p| p.id.clone());
    if r.porteur.is_some() && r.porteur != cible {
        return Err(PROTECTION_PERDUE.to_owned());
    }
    let ops = Operations::new(magasin, trousseau);
    let item = ops
        .creer_note_rendue(parent.as_deref(), &r.titre, 0, r.blocs)
        .map_err(|e| e.to_string())?;
    let version = VersionRapide::de(&item, trousseau)
        .ok_or_else(|| "Le coffre de cette section est fermé.".to_owned())?;
    Ok(IssueVue::PageRecreee {
        ancienne: r.ancienne,
        nouvelle: item.id,
        parent: item.parent_id,
        porteur: item.lock_owner_id,
        version,
    })
}

fn fait<E: std::fmt::Display>(resultat: Result<(), E>) -> Result<IssueVue, String> {
    resultat.map(|()| IssueVue::Fait).map_err(|e| e.to_string())
}

impl VueComplete {
    /// Envoie une écriture au fil ; rend son jeton (rendu avec la réponse).
    pub(super) fn ecrire(&mut self, operation: OperationVue) -> u64 {
        let jeton = self.prochain_jeton;
        self.prochain_jeton += 1;
        self.ecrivain.envoyer(Demande::Vue { jeton, operation });
        jeton
    }

    /// Lit les réponses arrivées, sans attendre ; vrai s'il faut relire les données.
    pub(super) fn recevoir(&mut self, maintenant: Instant) -> bool {
        let reponses = self.ecrivain.recevoir();
        let relire = !reponses.is_empty();
        for reponse in reponses {
            self.traiter(reponse, maintenant);
        }
        relire
    }

    /// Attend la fin de toutes les écritures envoyées et applique leurs réponses (tests ;
    /// jamais sur le fil de l'interface).
    #[cfg(test)]
    pub(super) fn attendre_ecritures(&mut self) {
        while self.ecrivain.en_vol() > 0 {
            match self.ecrivain.attendre(std::time::Duration::from_secs(10)) {
                Some(reponse) => self.traiter(reponse, Instant::now()),
                None => break,
            }
        }
        self.rafraichir();
    }

    fn traiter(&mut self, reponse: Reponse, maintenant: Instant) {
        match reponse {
            Reponse::Vue { jeton, issue } => self.noter_ecriture(jeton, issue),
            Reponse::Page { id, issue } => self.noter_page(&id, issue, maintenant),
            Reponse::Image { page, issue } => self.noter_image(&page, issue),
            Reponse::Coffre { genre, issue } => {
                if let Some(message) = self.coffre.noter_reponse(genre, issue) {
                    self.message = Some(message);
                }
            }
            Reponse::Verrouillee => self.noter_verrouillage(),
            Reponse::Zoom { zoom, issue } => {
                if let Err(erreur) = &issue {
                    eprintln!("36note : zoom non enregistré : {erreur}");
                }
                self.suivi_zoom.noter(zoom, issue.is_ok());
            }
            // Les autres demandes ne viennent pas de la vue complète.
            _ => {}
        }
    }

    fn noter_ecriture(&mut self, jeton: u64, issue: Result<IssueVue, String>) {
        if let Some(i) = self.recreations.iter().position(|(j, _)| *j == jeton) {
            let (_, ancienne) = self.recreations.remove(i);
            self.noter_recreation(&ancienne, issue);
            return;
        }
        if self.memoire_en_vol.as_ref().is_some_and(|(j, _)| *j == jeton) {
            if let Some((_, memoire)) = self.memoire_en_vol.take() {
                match issue {
                    Ok(_) => {
                        self.memoire_ecrite = memoire;
                        self.essai_memoire = None;
                    }
                    Err(e) => {
                        // Vrai nouvel essai une seconde plus tard (`retenir`).
                        self.erreur = Some(format!("Disposition de la vue non enregistrée : {e}"));
                        self.essai_memoire = Some(Instant::now() + NOUVEL_ESSAI_MEMOIRE);
                    }
                }
            }
            return;
        }
        match issue {
            Ok(IssueVue::Fait) => {}
            Ok(IssueVue::PortefeuilleCree(id)) => self.memoire.portefeuille = Some(id),
            Ok(IssueVue::SectionCreee { cle_portefeuille, id }) => {
                self.memoire.sections.insert(cle_portefeuille, id.clone());
                self.dialogue = Some(Dialogue::Renommer {
                    id,
                    titre: NOUVELLE_SECTION.to_owned(),
                });
            }
            Ok(IssueVue::GroupeCree(id)) => {
                self.rafraichir();
                self.dialogue = Some(Dialogue::Renommer {
                    id,
                    titre: NOUVEAU_GROUPE.to_owned(),
                });
            }
            // Rendue par `noter_recreation` (jeton retenu dans `recreations`).
            Ok(IssueVue::PageRecreee { .. }) => {}
            Ok(IssueVue::PageCreee(id)) => {
                self.rafraichir();
                self.choisir_page(id.clone());
                self.dialogue = Some(Dialogue::Renommer {
                    id,
                    titre: NOUVELLE_PAGE.to_owned(),
                });
            }
            Err(e) => self.erreur = Some(e),
        }
    }
}
