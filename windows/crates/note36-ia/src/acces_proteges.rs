//! Accès de l'IA aux notes protégées (FR-071), seulement avec `--autoriser-mot-de-passe`.
//!
//! - Sans l'option, rien de ce module ne sert : aucun schéma n'a de champ `mot_de_passe`, un
//!   appel qui en fournit un est refusé par la validation (« champ inconnu »).
//! - Avec l'option, [`Registre::standard_avec_mots_de_passe`](crate::outils::Registre) enveloppe
//!   les outils de lecture et d'écriture du contenu ([`OUTILS_AVEC_MOT_DE_PASSE`]) dans
//!   [`AvecMotDePasse`] : leur schéma gagne un champ `mot_de_passe` facultatif. Donné, il est
//!   essayé sur les verrous au-dessus de l'élément visé (`id`, sinon `dossier`) ; celui qu'il
//!   ouvre entre dans le trousseau de la session ([`Contexte::trousseau`]), puis l'outil est
//!   appelé **sans** le mot de passe. Les écritures restent chiffrées (le trousseau chiffre
//!   pour le coffre, D-028 vérifie l'état final).
//! - Une clé ouverte est oubliée après [`OUBLI_DES_CLES`](crate::contexte::OUBLI_DES_CLES) sans
//!   usage ; chaque appel qui vise un élément de son coffre repousse l'oubli.
//! - Le mot de passe n'est jamais écrit : ni sur la sortie d'erreur, ni au journal de l'IA, ni
//!   dans un message (refus « Mot de passe incorrect » sans écho). Il ne vit que dans la
//!   requête JSON reçue, le temps de l'appel.

use note36_core::chiffrement;
use serde_json::{Map, Value};

use crate::contexte::Contexte;
use crate::outils::{ErreurOutil, Outil, ResultatOutil};
use crate::outils_lecture::Vue;

/// Nom du champ ajouté aux schémas.
pub const CHAMP_MOT_DE_PASSE: &str = "mot_de_passe";

/// Refus d'un mot de passe qui n'ouvre aucun des verrous visés (sans écho).
pub const REFUS_MOT_DE_PASSE: &str = "Mot de passe incorrect pour cet élément protégé";

/// Longueur maximale d'un mot de passe reçu, en caractères.
const MOT_DE_PASSE_MAX: u64 = 1024;

/// Outils qui acceptent `mot_de_passe` avec l'option : lecture et écriture du contenu. Les
/// outils d'organisation (renommer, déplacer, supprimer…) et les notes rapides restent sans
/// accès aux éléments protégés.
pub const OUTILS_AVEC_MOT_DE_PASSE: [&str; 10] = [
    "lister",
    "lire_note",
    "rechercher",
    "creer_note",
    "ajouter_a_la_note",
    "remplacer_texte",
    "mettre_en_forme",
    "inserer_tableau",
    "lire_tableau",
    "modifier_cellule",
];

/// Un outil dont le schéma accepte `mot_de_passe` (FR-071).
pub struct AvecMotDePasse(pub Box<dyn Outil>);

impl Outil for AvecMotDePasse {
    fn nom(&self) -> &'static str {
        self.0.nom()
    }

    fn titre(&self) -> &'static str {
        self.0.titre()
    }

    fn description(&self) -> &'static str {
        self.0.description()
    }

    fn schema(&self) -> Value {
        let mut schema = self.0.schema();
        if let Some(proprietes) = schema.get_mut("properties").and_then(Value::as_object_mut) {
            proprietes.insert(
                CHAMP_MOT_DE_PASSE.into(),
                serde_json::json!({
                    "type": "string", "minLength": 1, "maxLength": MOT_DE_PASSE_MAX,
                    "description": "Mot de passe de la note ou du dossier protégé visé, si \
                                    l'utilisateur l'a donné pour cela. Le coffre reste ouvert \
                                    15 minutes après le dernier usage."
                }),
            );
        }
        schema
    }

    fn appeler(
        &self,
        contexte: &Contexte,
        arguments: &Map<String, Value>,
    ) -> Result<ResultatOutil, ErreurOutil> {
        let mut arguments = arguments.clone();
        let mot_de_passe = arguments.remove(CHAMP_MOT_DE_PASSE);
        let cibles: Vec<String> = ["id", "dossier"]
            .iter()
            .filter_map(|champ| arguments.get(*champ).and_then(Value::as_str))
            .map(str::to_owned)
            .collect();
        if !cibles.is_empty() && contexte.mots_de_passe_autorises() {
            let magasin = contexte.magasin()?;
            let items = magasin.lire()?;
            let vue = Vue::new(&items);
            let verrous: Vec<_> = cibles
                .iter()
                .filter_map(|id| vue.element(id))
                .flat_map(|item| vue.verrous(item))
                .collect();
            if let Some(Value::String(mot_de_passe)) = &mot_de_passe
                && !verrous.is_empty()
            {
                let mut ouvert = false;
                for porteur in &verrous {
                    let cle = porteur
                        .lock
                        .as_ref()
                        .and_then(|verrou| chiffrement::verifier(verrou, mot_de_passe));
                    if let Some(cle) = cle {
                        ouvert |= contexte.ouvrir_coffre(&porteur.id, cle);
                    }
                }
                if !ouvert {
                    return Err(ErreurOutil::Refus(REFUS_MOT_DE_PASSE.into()));
                }
            }
            for porteur in &verrous {
                contexte.utiliser_coffre(&porteur.id);
            }
        }
        drop(mot_de_passe);
        self.0.appeler(contexte, &arguments)
    }
}

#[cfg(test)]
mod tests;
