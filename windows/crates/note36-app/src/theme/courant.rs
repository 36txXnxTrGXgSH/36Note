//! Thèmes en vigueur dans la fenêtre : un par interface, appliqué à egui quand il change.

use super::{ReglagesThemes, Theme, appliquer, avertissements};
use crate::mode::Mode;

/// Thèmes effectifs des deux interfaces et dernier thème donné à egui.
#[derive(Clone, Debug)]
pub struct Themes {
    effectifs: [Theme; Mode::TOUS.len()],
    applique: Option<Theme>,
}

impl Themes {
    /// Thèmes d'après les réglages ; rend aussi les avertissements à afficher (couleurs mal
    /// formées, préréglage inconnu, contrastes sous 4,5:1).
    pub fn depuis(reglages: &ReglagesThemes) -> (Self, Vec<String>) {
        let mut themes = Themes {
            effectifs: Mode::TOUS.map(|m| reglages.theme_effectif(m)),
            applique: None,
        };
        let messages = themes.mettre_a_jour(reglages);
        (themes, messages)
    }

    /// Recalcule les thèmes (config.json relu) ; le changement s'applique à l'image suivante.
    pub fn mettre_a_jour(&mut self, reglages: &ReglagesThemes) -> Vec<String> {
        let mut messages = Vec::new();
        for mode in Mode::TOUS {
            let (theme, lecture) = reglages.de(mode).effectif(mode);
            messages.extend(lecture);
            messages.extend(
                avertissements(&theme)
                    .into_iter()
                    .map(|a| format!("thème « {} » : {a}", mode.nom())),
            );
            self.effectifs[mode.indice()] = theme;
        }
        messages
    }

    /// Thème d'une interface.
    pub fn de(&self, mode: Mode) -> &Theme {
        &self.effectifs[mode.indice()]
    }

    /// Donne à egui le thème de l'interface affichée s'il a changé (bascule, réglage modifié) ;
    /// rend ce thème.
    pub fn appliquer_si_change(&mut self, mode: Mode, ctx: &egui::Context) -> Theme {
        let theme = self.effectifs[mode.indice()];
        if self.applique != Some(theme) {
            appliquer(&theme, ctx);
            self.applique = Some(theme);
        }
        theme
    }
}
