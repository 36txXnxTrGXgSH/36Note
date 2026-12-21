//! Menu « Styles » (FR-139, D-061) : styles en ligne et de paragraphe, dans le ruban de la vue
//! complète et dans la barre du mode rapide ; liste réutilisable par le menu clic droit
//! (FR-137, [`liste`]).
//!
//! Chaque entrée montre son propre rendu (code sur fond, chasse fixe, surligné, petit,
//! MAJUSCULES, chapeau plus grand, bloc de code), son raccourci, et une coche quand le style est
//! actif ; un second appui le retire. En mode rapide, tout est déjà à chasse fixe : « Machine à
//! écrire » y est grisée avec « déjà ».
//!
//! Raccourcis retenus (aucun conflit avec `menus::TABLE` ni avec les raccourcis de la page,
//! vérifié par un test) — la fiche proposait Ctrl+E et Ctrl+Maj+L, déjà pris :
//!
//! | Style | Raccourci |
//! |---|---|
//! | Code en ligne | Ctrl+Maj+E (Ctrl+E centre en page) |
//! | Machine à écrire | Ctrl+Maj+M |
//! | Surligneur | Ctrl+Maj+H |
//! | Petit | Ctrl+Maj+, |
//! | Majuscules | Ctrl+Maj+U |
//! | Chapeau | Ctrl+Maj+P (Ctrl+Maj+L supprime la ligne, D-029) |
//! | Bloc de code | Ctrl+Maj+C (reçu comme « copier » avec Maj, comme Ctrl+Maj+X Barré) |
//! | Effacer les styles | Ctrl+Espace |

use egui::text::{LayoutJob, TextFormat};
use egui::{FontFamily, FontId, Key, Modifiers, Response, RichText, Ui, vec2};

use super::styles_texte::{fond_code, majuscules_affichees};
use crate::theme::{self, Theme};

/// Un style du menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Style {
    CodeEnLigne,
    MachineAEcrire,
    Surligneur,
    Petit,
    Majuscules,
    Chapeau,
    BlocDeCode,
    /// Retire les styles du menu (et toute la mise en forme de caractère) de la sélection, ou
    /// de la portion sous le curseur, et le style de paragraphe des lignes visées.
    Effacer,
}

/// Groupes du menu (un séparateur entre deux groupes).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Groupe {
    EnLigne,
    Paragraphe,
    Effacer,
}

/// Une entrée du menu.
#[derive(Clone, Copy, Debug)]
pub struct Entree {
    pub style: Style,
    pub libelle: &'static str,
    pub groupe: Groupe,
    pub raccourci: Modifiers,
    pub touche: Key,
    /// Texte du raccourci montré dans le menu.
    pub texte_raccourci: &'static str,
}

const CTRL_MAJ: Modifiers = Modifiers::COMMAND.plus(Modifiers::SHIFT);

/// Les entrées, dans l'ordre du menu.
pub const ENTREES: [Entree; 8] = [
    Entree {
        style: Style::CodeEnLigne,
        libelle: "Code en ligne",
        groupe: Groupe::EnLigne,
        raccourci: CTRL_MAJ,
        touche: Key::E,
        texte_raccourci: "Ctrl+Maj+E",
    },
    Entree {
        style: Style::MachineAEcrire,
        libelle: "Machine à écrire",
        groupe: Groupe::EnLigne,
        raccourci: CTRL_MAJ,
        touche: Key::M,
        texte_raccourci: "Ctrl+Maj+M",
    },
    Entree {
        style: Style::Surligneur,
        libelle: "Surligneur",
        groupe: Groupe::EnLigne,
        raccourci: CTRL_MAJ,
        touche: Key::H,
        texte_raccourci: "Ctrl+Maj+H",
    },
    Entree {
        style: Style::Petit,
        libelle: "Petit",
        groupe: Groupe::EnLigne,
        raccourci: CTRL_MAJ,
        touche: Key::Comma,
        texte_raccourci: "Ctrl+Maj+,",
    },
    Entree {
        style: Style::Majuscules,
        libelle: "Majuscules",
        groupe: Groupe::EnLigne,
        raccourci: CTRL_MAJ,
        touche: Key::U,
        texte_raccourci: "Ctrl+Maj+U",
    },
    Entree {
        style: Style::Chapeau,
        libelle: "Chapeau",
        groupe: Groupe::Paragraphe,
        raccourci: CTRL_MAJ,
        touche: Key::P,
        texte_raccourci: "Ctrl+Maj+P",
    },
    Entree {
        style: Style::BlocDeCode,
        libelle: "Bloc de code",
        groupe: Groupe::Paragraphe,
        raccourci: CTRL_MAJ,
        touche: Key::C,
        texte_raccourci: "Ctrl+Maj+C",
    },
    Entree {
        style: Style::Effacer,
        libelle: "Effacer les styles",
        groupe: Groupe::Effacer,
        raccourci: Modifiers::COMMAND,
        touche: Key::Space,
        texte_raccourci: "Ctrl+Espace",
    },
];

/// Teinte de la palette du Surligneur (« Jaune », comme le surligneur du ruban).
pub const TEINTE_SURLIGNEUR: i32 = 10;
/// Cran de taille de « Petit ».
pub const CRAN_PETIT: i32 = -1;
/// Libellé du bouton.
pub const LIBELLE: &str = "Styles";
/// Infobulle du bouton.
pub const AIDE_STYLES: &str =
    "Styles\u{a0}: code, machine à écrire, surligneur, petit, majuscules, chapeau, bloc de code";

/// Ce que la zone dit des styles à l'endroit du curseur ou de la sélection.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EtatStyles {
    /// Une mise en forme est possible (sinon tout est grisé).
    pub possible: bool,
    /// Mode rapide : tout est déjà à chasse fixe.
    pub rapide: bool,
    pub code: bool,
    pub mono: bool,
    pub surligneur: bool,
    pub petit: bool,
    pub majuscules: bool,
    pub chapeau: bool,
    pub bloc_code: bool,
    /// Il y a un style à effacer.
    pub effacer: bool,
}

impl EtatStyles {
    /// Le style est-il actif (coché) ?
    pub fn actif(&self, style: Style) -> bool {
        match style {
            Style::CodeEnLigne => self.code,
            Style::MachineAEcrire => self.mono || self.rapide,
            Style::Surligneur => self.surligneur,
            Style::Petit => self.petit,
            Style::Majuscules => self.majuscules,
            Style::Chapeau => self.chapeau,
            Style::BlocDeCode => self.bloc_code,
            Style::Effacer => false,
        }
    }

    /// L'entrée est-elle cliquable ?
    pub fn permis(&self, style: Style) -> bool {
        match style {
            Style::MachineAEcrire if self.rapide => false,
            Style::Effacer => self.possible && self.effacer,
            _ => self.possible,
        }
    }
}

/// Style d'un raccourci clavier (touche pressée, modificateurs) ; `None` si ce n'en est pas un.
/// « Petit » répond aussi à la touche « ? » (Maj+, d'un clavier AZERTY) ; Ctrl+Maj+C arrive en
/// « copier » et se reconnaît à part ([`Style::BlocDeCode`]).
pub fn raccourci(touche: Key, m: Modifiers) -> Option<Style> {
    if m.alt || !m.command {
        return None;
    }
    let touche = match touche {
        Key::Questionmark => Key::Comma,
        t => t,
    };
    ENTREES
        .iter()
        .find(|e| e.touche == touche && e.raccourci.shift == m.shift)
        .map(|e| e.style)
}

/// L'entrée d'un style.
pub fn entree(style: Style) -> &'static Entree {
    ENTREES
        .iter()
        .find(|e| e.style == style)
        .unwrap_or(&ENTREES[ENTREES.len() - 1])
}

/// Libellé d'une entrée dessiné avec son propre rendu.
pub fn apercu(style: Style, theme: &Theme, taille: f32, permis: bool) -> LayoutJob {
    let texte = if permis { theme.texte } else { theme.texte_attenue };
    let base = TextFormat {
        font_id: FontId::proportional(taille),
        color: texte,
        ..Default::default()
    };
    let e = entree(style);
    let mut job = LayoutJob::default();
    let mono = FontId::new(taille, FontFamily::Monospace);
    match style {
        Style::CodeEnLigne => {
            job.append(
                e.libelle,
                0.0,
                TextFormat {
                    font_id: mono,
                    background: fond_code(theme),
                    ..base
                },
            );
        }
        Style::MachineAEcrire => job.append(
            e.libelle,
            0.0,
            TextFormat {
                font_id: mono,
                ..base
            },
        ),
        Style::Surligneur => job.append(
            e.libelle,
            0.0,
            TextFormat {
                color: if permis {
                    theme::TEXTE_SURLIGNE
                } else {
                    theme.texte_attenue
                },
                background: theme::palette(TEINTE_SURLIGNEUR).gamma_multiply(0.85),
                ..base
            },
        ),
        Style::Petit => job.append(
            e.libelle,
            0.0,
            TextFormat {
                font_id: FontId::proportional(taille * 0.82),
                valign: egui::Align::Center,
                ..base
            },
        ),
        Style::Majuscules => job.append(&majuscules_affichees(e.libelle), 0.0, base),
        Style::Chapeau => job.append(
            e.libelle,
            0.0,
            TextFormat {
                font_id: FontId::proportional(taille * 1.18),
                color: if permis {
                    theme.texte_secondaire
                } else {
                    theme.texte_attenue
                },
                ..base
            },
        ),
        Style::BlocDeCode => {
            job.append(
                &format!(" {} ", e.libelle),
                0.0,
                TextFormat {
                    font_id: mono,
                    background: fond_code(theme),
                    ..base
                },
            );
        }
        Style::Effacer => job.append(e.libelle, 0.0, base),
    }
    job
}

/// Les entrées du menu, dans un menu déjà ouvert (ruban, barre du mode rapide, menu clic droit
/// FR-137) : rend le style choisi. Le menu se ferme au clic (comportement des menus d'egui).
pub fn liste(ui: &mut Ui, theme: &Theme, etat: &EtatStyles) -> Option<Style> {
    let mut choisi = None;
    let mut groupe = None;
    ui.set_min_width(250.0);
    for e in &ENTREES {
        if groupe.is_some_and(|g| g != e.groupe) {
            ui.separator();
        }
        groupe = Some(e.groupe);
        let permis = etat.permis(e.style);
        let deja = etat.rapide && e.style == Style::MachineAEcrire;
        let raccourci = if deja { "déjà" } else { e.texte_raccourci };
        let coche = if etat.actif(e.style) { "✔" } else { " " };
        let reponse = ui
            .horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
                ui.label(RichText::new(coche).color(theme.accent).size(13.0));
                let bouton = egui::Button::new(apercu(e.style, theme, 13.5, permis))
                    .frame(false)
                    .shortcut_text(RichText::new(raccourci).size(12.0).color(theme.texte_attenue))
                    .min_size(vec2(220.0, 22.0));
                ui.add_enabled(permis, bouton)
            })
            .inner;
        let reponse = aide(reponse, e.style, deja);
        if reponse.clicked() {
            choisi = Some(e.style);
            ui.close();
        }
    }
    choisi
}

fn aide(reponse: Response, style: Style, deja: bool) -> Response {
    let texte = match style {
        Style::CodeEnLigne => "Code en ligne\u{a0}: chasse fixe sur un fond gris",
        Style::MachineAEcrire if deja => "Les notes rapides sont déjà à chasse fixe",
        Style::MachineAEcrire => "Machine à écrire\u{a0}: chasse fixe, sans fond",
        Style::Surligneur => "Surligneur jaune",
        Style::Petit => "Texte plus petit",
        Style::Majuscules => "Affiché en majuscules (le texte enregistré ne change pas)",
        Style::Chapeau => "Chapeau\u{a0}: paragraphe d’introduction, un peu plus grand",
        Style::BlocDeCode => "Bloc de code\u{a0}: lignes préformatées sur une bande grise",
        Style::Effacer => "Retire les styles et la mise en forme",
    };
    reponse.on_hover_text(texte).on_disabled_hover_text(texte)
}

/// Bouton « Styles » et son menu ; rend le style choisi. `actif` faux : grisé.
pub fn bouton(ui: &mut Ui, theme: &Theme, etat: &EtatStyles, actif: bool) -> Option<Style> {
    let mut choisi = None;
    // Dans le ruban (rangées repliées) : à la rangée suivante s'il ne tient pas sur celle-ci.
    let police = FontId::proportional(13.0);
    let largeur = ui.fonts(|f| f.layout_no_wrap(LIBELLE.to_owned(), police, theme.texte).size().x)
        + 2.0 * ui.spacing().button_padding.x;
    let en_debut_de_rangee = ui.cursor().min.x <= ui.max_rect().min.x + 0.5;
    if !en_debut_de_rangee && ui.available_size_before_wrap().x < largeur {
        ui.end_row();
    }
    ui.add_enabled_ui(actif, |ui| {
        let r = ui.menu_button(RichText::new(LIBELLE).size(13.0), |ui| {
            choisi = liste(ui, theme, etat);
        });
        r.response
            .on_hover_text(AIDE_STYLES)
            .on_disabled_hover_text(AIDE_STYLES);
    });
    choisi
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::menus::TABLE;

    /// Raccourcis de la zone de rédaction en dehors de la table des menus (`Redaction::touche`) :
    /// souligné, indice, alignements de la page, exposant, image déplacée.
    const RACCOURCIS_ZONE: [(Modifiers, Key); 10] = [
        (Modifiers::COMMAND, Key::U),
        (Modifiers::COMMAND, Key::Equals),
        (Modifiers::COMMAND, Key::L),
        (Modifiers::COMMAND, Key::E),
        (Modifiers::COMMAND, Key::R),
        (Modifiers::COMMAND, Key::J),
        (CTRL_MAJ, Key::Equals),
        (CTRL_MAJ, Key::F),
        (CTRL_MAJ, Key::ArrowLeft),
        (CTRL_MAJ, Key::ArrowRight),
    ];

    #[test]
    fn aucun_raccourci_n_est_deja_pris() {
        for e in &ENTREES {
            for autre in TABLE {
                for r in autre.raccourcis {
                    assert!(
                        !(r.logical_key == e.touche && r.modifiers.matches_exact(e.raccourci)),
                        "{} : {} est déjà « {} »",
                        e.libelle,
                        e.texte_raccourci,
                        autre.libelle
                    );
                }
            }
            for (m, k) in RACCOURCIS_ZONE {
                assert!(!(k == e.touche && m.matches_exact(e.raccourci)), "{}", e.libelle);
            }
            // Ctrl+Maj+K (Couleurs) n'est pas dans la table des menus.
            assert!(!(e.touche == Key::K && e.raccourci == CTRL_MAJ));
            assert!(!e.raccourci.alt, "jamais Ctrl+Alt (AltGr)");
        }
        let mut vus = std::collections::HashSet::new();
        for e in &ENTREES {
            assert!(
                vus.insert((e.touche, e.raccourci.shift)),
                "{} en double",
                e.libelle
            );
        }
    }

    #[test]
    fn raccourcis_reconnus() {
        let ctrl_maj = CTRL_MAJ;
        assert_eq!(raccourci(Key::E, ctrl_maj), Some(Style::CodeEnLigne));
        assert_eq!(
            raccourci(Key::E, Modifiers::COMMAND),
            None,
            "Ctrl+E reste Centrer"
        );
        assert_eq!(
            raccourci(Key::Questionmark, ctrl_maj),
            Some(Style::Petit),
            "AZERTY"
        );
        assert_eq!(raccourci(Key::Comma, ctrl_maj), Some(Style::Petit));
        assert_eq!(raccourci(Key::P, ctrl_maj), Some(Style::Chapeau));
        assert_eq!(raccourci(Key::Space, Modifiers::COMMAND), Some(Style::Effacer));
        assert_eq!(raccourci(Key::Space, ctrl_maj), None);
        assert_eq!(raccourci(Key::H, ctrl_maj.plus(Modifiers::ALT)), None);
        assert_eq!(raccourci(Key::H, Modifiers::SHIFT), None);
        for e in &ENTREES {
            assert_eq!(raccourci(e.touche, e.raccourci), Some(e.style), "{}", e.libelle);
        }
    }

    #[test]
    fn etat_des_entrees() {
        let rapide = EtatStyles {
            possible: true,
            rapide: true,
            ..EtatStyles::default()
        };
        assert!(!rapide.permis(Style::MachineAEcrire) && rapide.actif(Style::MachineAEcrire));
        assert!(rapide.permis(Style::CodeEnLigne) && !rapide.permis(Style::Effacer));
        let rien = EtatStyles::default();
        assert!(ENTREES.iter().all(|e| !rien.permis(e.style)));
    }
}
