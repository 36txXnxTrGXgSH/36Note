//! Énumérations du modèle, écrites en MAJUSCULES comme kotlinx.serialization.
//!
//! Une valeur inconnue (venue d'une version future d'Android) ne fait pas échouer la lecture :
//! elle est gardée dans `Inconnu` et réécrite telle quelle.

use std::fmt;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Déclare une énumération sérialisée par son nom, avec une variante `Inconnu(String)`.
macro_rules! enumeration_tolerante {
    (
        $(#[$doc:meta])*
        $nom:ident { $($(#[$doc_variante:meta])* $variante:ident => $texte:literal),+ $(,)? }
        defaut $defaut:ident
    ) => {
        $(#[$doc])*
        #[derive(Debug, Clone, PartialEq, Eq, Hash)]
        pub enum $nom {
            $($(#[$doc_variante])* $variante,)+
            /// Valeur inconnue de cette version, conservée telle quelle.
            Inconnu(String),
        }

        impl $nom {
            /// Nom écrit dans le JSON.
            pub fn nom(&self) -> &str {
                match self {
                    $(Self::$variante => $texte,)+
                    Self::Inconnu(valeur) => valeur,
                }
            }

            /// Lit un nom JSON ; une valeur inconnue donne `Inconnu`.
            pub fn depuis_nom(nom: &str) -> Self {
                match nom {
                    $($texte => Self::$variante,)+
                    autre => Self::Inconnu(autre.to_owned()),
                }
            }
        }

        impl Default for $nom {
            fn default() -> Self {
                Self::$defaut
            }
        }

        impl fmt::Display for $nom {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(self.nom())
            }
        }

        impl Serialize for $nom {
            fn serialize<S: Serializer>(&self, serialiseur: S) -> Result<S::Ok, S::Error> {
                serialiseur.serialize_str(self.nom())
            }
        }

        impl<'de> Deserialize<'de> for $nom {
            fn deserialize<D: Deserializer<'de>>(lecteur: D) -> Result<Self, D::Error> {
                let nom = String::deserialize(lecteur)?;
                Ok(Self::depuis_nom(&nom))
            }
        }
    };
}

enumeration_tolerante! {
    /// Un élément est soit un dossier, soit une note (`ItemType`).
    ItemType {
        Folder => "FOLDER",
        Note => "NOTE",
    }
    defaut Note
}

enumeration_tolerante! {
    /// Types de blocs d'une note (`BlockType`).
    BlockType {
        Text => "TEXT",
        Bullet => "BULLET",
        Numbered => "NUMBERED",
        Table => "TABLE",
        Image => "IMAGE",
    }
    defaut Text
}

/// Alignements possibles d'un paragraphe (`Alignement`). `Block.alignement` reste une chaîne :
/// cette énumération n'est qu'une aide de lecture.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Alignement {
    Centre,
    Droite,
    Justifie,
}

impl Alignement {
    /// Reconnaît `CENTRE`, `DROITE`, `JUSTIFIE` ; toute autre valeur (ou `None`) = à gauche.
    pub fn depuis(valeur: &str) -> Option<Self> {
        match valeur {
            "CENTRE" => Some(Self::Centre),
            "DROITE" => Some(Self::Droite),
            "JUSTIFIE" => Some(Self::Justifie),
            _ => None,
        }
    }

    /// Nom écrit dans `Block.alignement`.
    pub fn nom(self) -> &'static str {
        match self {
            Self::Centre => "CENTRE",
            Self::Droite => "DROITE",
            Self::Justifie => "JUSTIFIE",
        }
    }
}
