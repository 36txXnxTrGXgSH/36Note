//! Les thèmes dans `config.json` : champ `themes` de `note36_core::donnees_pc::Config`, que le
//! cœur garde comme valeur JSON brute et que l'application structure ici (FR-025) :
//!
//! ```json
//! "themes": {
//!   "complete": { "prereglage": "sombre", "surcharges": { "fond": "#15171c" } },
//!   "rapide":   { "prereglage": "sepia",  "surcharges": {} }
//! }
//! ```
//!
//! Un jeton inconnu (version plus récente…) est conservé mais ignoré ; une couleur mal formée
//! ou un préréglage inconnu sont ignorés avec un avertissement. Les champs inconnus sont
//! réécrits tels quels.

use std::collections::BTreeMap;

use note36_core::donnees_pc::Config;
use note36_core::magasin::{ErreurMagasin, Magasin};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::{Jeton, Prereglage, Theme, couleur_depuis_hex, couleur_en_hex};
use crate::mode::Mode;

/// Réglage du thème d'une interface.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ReglageTheme {
    /// Clé du préréglage (`sombre`, `clair`, `nuitBleue`, `sepia`).
    pub prereglage: String,
    /// Jeton (clé JSON) → couleur `#rrggbb`. Valeurs gardées brutes : une valeur mal formée
    /// ou un jeton inconnu sont réécrits tels quels.
    pub surcharges: BTreeMap<String, Value>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Default for ReglageTheme {
    fn default() -> Self {
        Self {
            prereglage: Prereglage::Sombre.cle().to_owned(),
            surcharges: BTreeMap::new(),
            extra: Map::new(),
        }
    }
}

impl ReglageTheme {
    /// Préréglage choisi (inconnu → Sombre).
    pub fn prereglage(&self) -> Prereglage {
        Prereglage::depuis_cle(&self.prereglage).unwrap_or(Prereglage::Sombre)
    }

    /// Préréglage + surcharges, et les avertissements de lecture (préréglage inconnu, couleur
    /// mal formée). Un jeton inconnu est ignoré sans bruit.
    pub fn effectif(&self, interface: Mode) -> (Theme, Vec<String>) {
        let mut avertissements = Vec::new();
        let nom = interface.nom();
        if Prereglage::depuis_cle(&self.prereglage).is_none() {
            avertissements.push(format!(
                "thème « {nom} » : préréglage inconnu « {} », Sombre utilisé",
                self.prereglage
            ));
        }
        let mut theme = self.prereglage().theme(interface);
        for (cle, valeur) in &self.surcharges {
            let Some(jeton) = Jeton::depuis_cle(cle) else {
                continue;
            };
            match valeur.as_str().and_then(couleur_depuis_hex) {
                Some(couleur) => theme[jeton] = couleur,
                None => avertissements.push(format!(
                    "thème « {nom} » : couleur « {} » mal formée pour « {} » (attendu #rrggbb), \
                     ignorée",
                    valeur.as_str().map_or_else(|| valeur.to_string(), str::to_owned),
                    jeton.libelle()
                )),
            }
        }
        (theme, avertissements)
    }

    /// Surcharge une couleur (écran de réglage, FR-090).
    pub fn surcharger(&mut self, jeton: Jeton, couleur: egui::Color32) {
        self.surcharges
            .insert(jeton.cle().to_owned(), Value::String(couleur_en_hex(couleur)));
    }
}

/// Les thèmes des deux interfaces.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ReglagesThemes {
    pub complete: ReglageTheme,
    pub rapide: ReglageTheme,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl ReglagesThemes {
    /// Lit la valeur `themes` de `config.json` ; illisible → valeurs par défaut et avertissement.
    pub fn depuis_valeur(valeur: &Value) -> (Self, Vec<String>) {
        match serde_json::from_value(valeur.clone()) {
            Ok(reglages) => (reglages, Vec::new()),
            Err(erreur) => (
                Self::default(),
                vec![format!(
                    "thèmes de config.json illisibles ({erreur}) : thème Sombre utilisé"
                )],
            ),
        }
    }

    /// Valeur à ranger dans `config.json`.
    pub fn en_valeur(&self) -> Value {
        serde_json::to_value(self).unwrap_or_else(|_| Value::Object(Map::new()))
    }

    /// Réglage d'une interface.
    pub fn de(&self, interface: Mode) -> &ReglageTheme {
        match interface {
            Mode::Complete => &self.complete,
            Mode::Rapide => &self.rapide,
        }
    }

    /// Réglage modifiable d'une interface.
    pub fn de_mut(&mut self, interface: Mode) -> &mut ReglageTheme {
        match interface {
            Mode::Complete => &mut self.complete,
            Mode::Rapide => &mut self.rapide,
        }
    }

    /// Thème d'une interface : préréglage + surcharges (voir [`ReglageTheme::effectif`]).
    pub fn theme_effectif(&self, interface: Mode) -> Theme {
        self.de(interface).effectif(interface).0
    }
}

/// Lit les thèmes dans `config.json`, sous le verrou du magasin. Rend aussi les avertissements
/// (fichier illisible, thèmes illisibles).
pub fn charger(magasin: &Magasin) -> Result<(ReglagesThemes, Vec<String>), ErreurMagasin> {
    let lu = magasin.lire_fichier::<Config>()?;
    let (reglages, mut avertissements) = ReglagesThemes::depuis_valeur(&lu.valeur.themes);
    if let Some(a) = lu.avertissement {
        avertissements.insert(0, a.to_string());
    }
    Ok((reglages, avertissements))
}

/// Enregistre les thèmes dans `config.json` (transaction du magasin : les autres réglages sont
/// relus et gardés). Servira à l'écran de réglage (FR-090).
pub fn enregistrer(magasin: &Magasin, reglages: &ReglagesThemes) -> Result<(), ErreurMagasin> {
    let valeur = reglages.en_valeur();
    magasin
        .modifier_fichier(|config: &mut Config| {
            config.themes = valeur;
            Ok::<_, ErreurMagasin>(())
        })
        .map(|_| ())
}
