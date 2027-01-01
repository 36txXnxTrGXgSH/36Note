//! Registre des outils exposés à l'IA (`tools/list`, `tools/call`).
//!
//! Chaque outil a un nom, un titre et une description **en français** et un schéma d'entrée
//! **strict** (vérifié à l'enregistrement par [`crate::schema::verifier_strict`]) ; le serveur
//! valide les arguments avant d'appeler l'outil, qui reçoit donc des arguments conformes.
//!
//! Les outils eux-mêmes arrivent avec les fiches suivantes (FR-021 : lecture, FR-022 :
//! écriture…) ; [`Registre::standard`] les rassemble.

use serde_json::{Map, Value, json};

use crate::contexte::Contexte;
use crate::schema;

/// Résultat d'un outil réussi.
#[derive(Debug, Clone, PartialEq)]
pub struct ResultatOutil {
    /// Texte rendu dans `content: [{type: "text", text}]`.
    pub texte: String,
    /// Résultat structuré (`structuredContent`, envoyé quand la version négociée le connaît).
    pub structure: Option<Map<String, Value>>,
}

impl ResultatOutil {
    /// Résultat en texte seul.
    pub fn texte(texte: impl Into<String>) -> Self {
        Self {
            texte: texte.into(),
            structure: None,
        }
    }

    /// Résultat structuré ; le texte en est l'écriture JSON (ce que MCP recommande pour les
    /// clients qui ne lisent pas `structuredContent`).
    pub fn structure(structure: Map<String, Value>) -> Self {
        let texte = serde_json::to_string_pretty(&structure)
            .unwrap_or_else(|_| Value::Object(structure.clone()).to_string());
        Self {
            texte,
            structure: Some(structure),
        }
    }
}

/// Échec d'un outil.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ErreurOutil {
    /// Refus expliqué à l'IA (résultat `isError: true`) : élément inconnu, note protégée… Le
    /// message est en français et ne contient aucun contenu protégé.
    #[error("{0}")]
    Refus(String),
    /// Panne du connecteur (disque, données illisibles…) : le client reçoit -32603 sans détail ;
    /// le détail va sur la sortie d'erreur.
    #[error("erreur interne : {0}")]
    Interne(String),
    /// Les données sont occupées par un autre programme au-delà du délai d'attente du verrou
    /// (FR-113) : rien n'a été écrit, l'appel peut être refait. Le client reçoit l'erreur
    /// JSON-RPC [`crate::jsonrpc::DONNEES_OCCUPEES`], jamais -32603.
    #[error("données occupées")]
    Occupe,
}

impl From<note36_core::magasin::ErreurMagasin> for ErreurOutil {
    /// Magasin occupé, ou changement du dossier des notes en cours (D-051) →
    /// [`ErreurOutil::Occupe`] ; dossier des notes introuvable → [`ErreurOutil::Refus`] (l'IA
    /// peut le dire à l'utilisateur : disque à brancher) ; toute autre panne →
    /// [`ErreurOutil::Interne`].
    fn from(erreur: note36_core::magasin::ErreurMagasin) -> Self {
        use note36_core::magasin::ErreurMagasin;
        match erreur {
            ErreurMagasin::Occupe { .. } | ErreurMagasin::ChangementEnCours => Self::Occupe,
            ErreurMagasin::DossierDesNotes(alerte) => {
                let mut message = alerte.to_string();
                if let Some(premiere) = message.get_mut(..1) {
                    premiere.make_ascii_uppercase();
                }
                Self::Refus(format!("{message} : rien n'a été lu ni écrit"))
            }
            autre => Self::Interne(autre.to_string()),
        }
    }
}

/// Un outil MCP.
pub trait Outil: Send + Sync {
    /// Nom technique (`lister`, `lire_note`…).
    fn nom(&self) -> &'static str;
    /// Titre lisible, en français.
    fn titre(&self) -> &'static str;
    /// Description en français, lue par l'IA pour choisir l'outil.
    fn description(&self) -> &'static str;
    /// Schéma JSON des arguments, strict (voir [`schema::verifier_strict`]).
    fn schema(&self) -> Value;
    /// Exécute l'outil ; `arguments` est déjà conforme au schéma.
    fn appeler(
        &self,
        contexte: &Contexte,
        arguments: &Map<String, Value>,
    ) -> Result<ResultatOutil, ErreurOutil>;
}

/// Erreur d'enregistrement d'un outil (faute de programmation, détectée par les tests).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ErreurRegistre {
    #[error("outil « {0} » enregistré deux fois")]
    NomEnDouble(&'static str),
    #[error("outil « {nom} » : schéma non strict ({raison})")]
    SchemaNonStrict { nom: &'static str, raison: String },
}

/// Outils qui n'écrivent rien.
const LECTURE_SEULE: [&str; 5] = [
    "lister",
    "lire_note",
    "rechercher",
    "notes_rapides_lister",
    "lire_tableau",
];

/// Outils qui retirent ou remplacent du texte ; les autres ajoutent, rangent ou mettent en forme.
const DESTRUCTEURS: [&str; 3] = ["supprimer", "remplacer_texte", "modifier_cellule"];

/// Outils disponibles, dans l'ordre de `tools/list`.
#[derive(Default)]
pub struct Registre {
    outils: Vec<Box<dyn Outil>>,
}

impl std::fmt::Debug for Registre {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_list()
            .entries(self.outils.iter().map(|o| o.nom()))
            .finish()
    }
}

impl Registre {
    /// Registre vide.
    pub fn vide() -> Self {
        Self::default()
    }

    /// Les outils de 36Note : lecture (FR-021), écriture (FR-022), organisation (FR-049), notes rapides (FR-050),
    /// mise en forme (FR-069), tableaux (FR-070).
    pub fn standard() -> Result<Self, ErreurRegistre> {
        use crate::outils_ecriture::{AjouterALaNote, CreerNote};
        use crate::outils_lecture::{LireNote, Lister, Rechercher};
        use crate::outils_mise_en_forme::MettreEnForme;
        use crate::outils_organisation::{
            Colorer, CreerDossier, Deplacer, Epingler, RemplacerTexte, Renommer, Supprimer,
        };
        use crate::outils_rapides::{NoteRapideAjouter, NoteRapideCreer, NotesRapidesLister};
        use crate::outils_tableaux::{InsererTableau, LireTableau, ModifierCellule};
        let mut registre = Self::vide();
        registre.ajouter(Box::new(Lister))?;
        registre.ajouter(Box::new(LireNote))?;
        registre.ajouter(Box::new(Rechercher))?;
        registre.ajouter(Box::new(CreerNote))?;
        registre.ajouter(Box::new(AjouterALaNote))?;
        registre.ajouter(Box::new(CreerDossier))?;
        registre.ajouter(Box::new(Renommer))?;
        registre.ajouter(Box::new(Colorer))?;
        registre.ajouter(Box::new(Epingler))?;
        registre.ajouter(Box::new(Deplacer))?;
        registre.ajouter(Box::new(Supprimer))?;
        registre.ajouter(Box::new(RemplacerTexte))?;
        registre.ajouter(Box::new(NotesRapidesLister))?;
        registre.ajouter(Box::new(NoteRapideCreer))?;
        registre.ajouter(Box::new(NoteRapideAjouter))?;
        registre.ajouter(Box::new(MettreEnForme))?;
        registre.ajouter(Box::new(InsererTableau))?;
        registre.ajouter(Box::new(LireTableau))?;
        registre.ajouter(Box::new(ModifierCellule))?;
        Ok(registre)
    }

    /// [`Self::standard`] pour `--autoriser-mot-de-passe` (FR-071) : les outils de
    /// [`OUTILS_AVEC_MOT_DE_PASSE`](crate::acces_proteges::OUTILS_AVEC_MOT_DE_PASSE) acceptent un
    /// champ `mot_de_passe` ([`AvecMotDePasse`](crate::acces_proteges::AvecMotDePasse)).
    pub fn standard_avec_mots_de_passe() -> Result<Self, ErreurRegistre> {
        use crate::acces_proteges::{AvecMotDePasse, OUTILS_AVEC_MOT_DE_PASSE};
        let mut registre = Self::vide();
        for outil in Self::standard()?.outils {
            let outil: Box<dyn Outil> = if OUTILS_AVEC_MOT_DE_PASSE.contains(&outil.nom()) {
                Box::new(AvecMotDePasse(outil))
            } else {
                outil
            };
            registre.ajouter(outil)?;
        }
        Ok(registre)
    }

    /// Ajoute un outil ; refuse un nom en double ou un schéma lâche.
    pub fn ajouter(&mut self, outil: Box<dyn Outil>) -> Result<(), ErreurRegistre> {
        let nom = outil.nom();
        if self.chercher(nom).is_some() {
            return Err(ErreurRegistre::NomEnDouble(nom));
        }
        schema::verifier_strict(&outil.schema())
            .map_err(|raison| ErreurRegistre::SchemaNonStrict { nom, raison })?;
        self.outils.push(outil);
        Ok(())
    }

    /// L'outil nommé `nom`.
    pub fn chercher(&self, nom: &str) -> Option<&dyn Outil> {
        self.outils.iter().find(|o| o.nom() == nom).map(|o| o.as_ref())
    }

    /// Les outils, dans l'ordre d'enregistrement.
    pub fn outils(&self) -> impl Iterator<Item = &dyn Outil> {
        self.outils.iter().map(|o| o.as_ref())
    }

    /// Les outils, possédés (pour les envelopper : cible téléphone de FR-088).
    pub fn en_outils(self) -> Vec<Box<dyn Outil>> {
        self.outils
    }

    /// Descriptions pour `tools/list`. Les `annotations` disent au client quels outils ne font que
    /// lire et lesquels effacent, pour qu'il puisse demander une confirmation ciblée.
    pub fn descriptions(&self) -> Vec<Value> {
        self.outils()
            .map(|o| {
                json!({
                    "name": o.nom(),
                    "title": o.titre(),
                    "description": o.description(),
                    "inputSchema": o.schema(),
                    "annotations": {
                        "readOnlyHint": LECTURE_SEULE.contains(&o.nom()),
                        "destructiveHint": DESTRUCTEURS.contains(&o.nom()),
                    },
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Lache;

    impl Outil for Lache {
        fn nom(&self) -> &'static str {
            "lache"
        }
        fn titre(&self) -> &'static str {
            "Lâche"
        }
        fn description(&self) -> &'static str {
            "Schéma sans additionalProperties."
        }
        fn schema(&self) -> Value {
            json!({ "type": "object", "required": [] })
        }
        fn appeler(&self, _: &Contexte, _: &Map<String, Value>) -> Result<ResultatOutil, ErreurOutil> {
            Ok(ResultatOutil::texte("ok"))
        }
    }

    struct Strict;

    impl Outil for Strict {
        fn nom(&self) -> &'static str {
            "strict"
        }
        fn titre(&self) -> &'static str {
            "Strict"
        }
        fn description(&self) -> &'static str {
            "Schéma strict."
        }
        fn schema(&self) -> Value {
            json!({ "type": "object", "additionalProperties": false, "required": [] })
        }
        fn appeler(&self, _: &Contexte, _: &Map<String, Value>) -> Result<ResultatOutil, ErreurOutil> {
            Ok(ResultatOutil::texte("ok"))
        }
    }

    #[test]
    fn registre_standard_valide() {
        let registre = Registre::standard().unwrap();
        // Chaque outil standard : titre et description renseignés, schéma strict.
        for outil in registre.outils() {
            assert!(!outil.titre().is_empty(), "{}", outil.nom());
            assert!(!outil.description().is_empty(), "{}", outil.nom());
            schema::verifier_strict(&outil.schema()).unwrap();
        }
    }

    #[test]
    fn schema_lache_ou_nom_en_double_refuses() {
        let mut registre = Registre::vide();
        assert!(matches!(
            registre.ajouter(Box::new(Lache)),
            Err(ErreurRegistre::SchemaNonStrict { nom: "lache", .. })
        ));
        registre.ajouter(Box::new(Strict)).unwrap();
        assert_eq!(
            registre.ajouter(Box::new(Strict)),
            Err(ErreurRegistre::NomEnDouble("strict"))
        );
        assert_eq!(
            registre.descriptions(),
            vec![json!({
                "name": "strict",
                "title": "Strict",
                "description": "Schéma strict.",
                "inputSchema": { "type": "object", "additionalProperties": false, "required": [] },
                "annotations": { "readOnlyHint": false, "destructiveHint": false },
            })]
        );
    }

    #[test]
    fn resultat_structure_ecrit_en_json() {
        let mut structure = Map::new();
        structure.insert("nombre".into(), json!(2));
        let resultat = ResultatOutil::structure(structure.clone());
        assert_eq!(resultat.structure, Some(structure));
        assert_eq!(
            serde_json::from_str::<Value>(&resultat.texte).unwrap(),
            json!({ "nombre": 2 })
        );
    }
}
