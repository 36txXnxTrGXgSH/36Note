//! Fenêtre « Protéger / Changer / Retirer le mot de passe » (FR-066), commune aux deux modes
//! (D-042), sur le module cœur de FR-065 (`Operations::proteger`, `changer_mot_de_passe`,
//! `retirer_protection`).
//!
//! - Fenêtre « Protéger par mot de passe » : deux saisies identiques exigées, avertissement
//!   [`AVERTISSEMENT_PERTE`], case « Reverrouiller dès qu'on quitte » (`autoRelock`).
//!   « Changer le mot de passe » : l'ancien, puis le nouveau deux fois. « Retirer la
//!   protection » : confirmation, et le mot de passe si le coffre est fermé.
//! - Saisies en `Zeroizing<String>`, vidées dès l'envoi (et l'état egui des champs, historique
//!   d'annulation compris, retiré) ; elles voyagent dans un [`Secret`] dont `Debug` ne montre
//!   rien. La dérivation de la clé (lente, PBKDF2) se fait sur le fil d'écriture du mode qui l'a
//!   demandée, après ses écritures en attente : jamais sur le fil d'interface.
//! - Points d'entrée : en mode rapide, Paramètres > Notes protégées
//!   (`SessionRapide::demander_coffre`) ; dans la vue complète, les menus des colonnes
//!   (FR-111).

use egui::{Align2, Frame, Id, Key, RichText, Vec2};
use note36_core::magasin::Magasin;
use note36_core::operations::{ErreurOperation, Operations};
use note36_core::trousseau::{ErreurAcces, Trousseau};
use zeroize::{Zeroize, Zeroizing};

use note36_core::modele::Item;

use super::deverrouillage::MOT_DE_PASSE_INCORRECT;
use crate::theme::Theme;

/// Avertissement de la fenêtre de protection (cahier, FR-066).
pub const AVERTISSEMENT_PERTE: &str =
    "Sans ce mot de passe, le contenu est irrécupérable, sur le PC comme sur le téléphone.";
/// Les deux saisies diffèrent.
pub const NON_IDENTIQUES: &str = "Les deux mots de passe ne sont pas identiques.";
/// Saisie vide.
pub const VIDE: &str = "Le mot de passe ne peut pas être vide.";

/// Un mot de passe en transit vers le fil d'écriture : effacé de la mémoire à sa libération,
/// jamais écrit par `Debug`.
#[derive(Clone)]
pub struct Secret(pub Zeroizing<String>);

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Secret(…)")
    }
}

/// Opération demandée.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Genre {
    Proteger,
    Changer,
    Retirer,
}

impl Genre {
    pub fn titre(self) -> &'static str {
        match self {
            Genre::Proteger => "Protéger par mot de passe",
            Genre::Changer => "Changer le mot de passe",
            Genre::Retirer => "Retirer la protection",
        }
    }

    pub fn fait(self) -> &'static str {
        match self {
            Genre::Proteger => "Protection posée",
            Genre::Changer => "Mot de passe changé",
            Genre::Retirer => "Protection retirée",
        }
    }
}

/// Demande au fil d'écriture.
#[derive(Clone, Debug)]
pub enum OperationCoffre {
    Proteger {
        id: String,
        mot_de_passe: Secret,
        auto: bool,
    },
    Changer {
        id: String,
        ancien: Secret,
        nouveau: Secret,
    },
    /// `mot_de_passe` : pour ouvrir d'abord le coffre s'il est fermé.
    Retirer {
        id: String,
        mot_de_passe: Option<Secret>,
    },
}

impl OperationCoffre {
    pub fn genre(&self) -> Genre {
        match self {
            OperationCoffre::Proteger { .. } => Genre::Proteger,
            OperationCoffre::Changer { .. } => Genre::Changer,
            OperationCoffre::Retirer { .. } => Genre::Retirer,
        }
    }
}

/// Raison d'un refus, en clair (« Mot de passe incorrect »).
fn raison(erreur: ErreurOperation) -> String {
    match erreur {
        ErreurOperation::Acces(ErreurAcces::MotDePasseIncorrect) => MOT_DE_PASSE_INCORRECT.to_owned(),
        autre => autre.to_string(),
    }
}

/// Exécute l'opération (sur le fil d'écriture).
pub fn executer_coffre(
    magasin: &Magasin,
    trousseau: &Trousseau,
    operation: &OperationCoffre,
) -> Result<(), String> {
    let ops = Operations::new(magasin, trousseau);
    match operation {
        OperationCoffre::Proteger {
            id,
            mot_de_passe,
            auto,
        } => ops.proteger(id, &mot_de_passe.0, *auto),
        OperationCoffre::Changer { id, ancien, nouveau } => {
            ops.changer_mot_de_passe(id, &ancien.0, &nouveau.0)
        }
        OperationCoffre::Retirer { id, mot_de_passe } => {
            if let Some(m) = mot_de_passe
                && !trousseau.est_ouvert(id)
            {
                ops.ouvrir(id, &m.0).map_err(raison)?;
            }
            ops.retirer_protection(id)
        }
    }
    .map_err(raison)
}

/// Vérifie les saisies d'une protection ou d'un changement.
pub fn verifier(nouveau: &str, confirmation: &str) -> Result<(), &'static str> {
    if nouveau.is_empty() {
        Err(VIDE)
    } else if nouveau != confirmation {
        Err(NON_IDENTIQUES)
    } else {
        Ok(())
    }
}

/// Élément visé par la fenêtre.
#[derive(Clone, Debug)]
struct Cible {
    genre: Genre,
    id: String,
    titre: String,
    dossier: bool,
    /// Coffre ouvert (pour « Retirer » : pas besoin du mot de passe).
    ouvert: bool,
}

/// Fenêtre de protection.
#[derive(Default)]
pub struct EcranCoffre {
    cible: Option<Cible>,
    ancien: Zeroizing<String>,
    nouveau: Zeroizing<String>,
    confirmation: Zeroizing<String>,
    auto: bool,
    /// Envoyée au fil d'écriture, réponse attendue.
    en_cours: bool,
    pub erreur: Option<String>,
}

impl std::fmt::Debug for EcranCoffre {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EcranCoffre")
            .field("cible", &self.cible)
            .field("en_cours", &self.en_cours)
            .field("erreur", &self.erreur)
            .finish_non_exhaustive()
    }
}

/// Ids egui des trois champs (pour retirer leur état).
const CHAMPS: [&str; 3] = ["coffre-ancien", "coffre-nouveau", "coffre-confirmation"];

impl EcranCoffre {
    /// Fenêtre pour l'élément `id` de `base` ; `ouvert` : son coffre est ouvert. `None` si
    /// l'élément n'existe pas.
    pub fn pour(base: &[Item], genre: Genre, id: &str, ouvert: bool) -> Option<Self> {
        let item = base.iter().find(|i| i.id == id)?;
        let titre = crate::onglets::barre::libelle(&item.title, false).0;
        Some(EcranCoffre {
            cible: Some(Cible {
                genre,
                id: id.to_owned(),
                titre,
                dossier: item.est_dossier(),
                ouvert,
            }),
            auto: item.lock.as_ref().is_some_and(|l| l.auto_relock),
            ..EcranCoffre::default()
        })
    }

    pub fn est_ouvert(&self) -> bool {
        self.cible.is_some()
    }

    /// Réponse du fil d'écriture : en cas de succès, la fenêtre se ferme et le message à
    /// montrer est rendu (« Protection posée : « Idées ». ») ; sinon le refus s'affiche dans
    /// la fenêtre, qui reste ouverte.
    pub fn noter_reponse(&mut self, genre: Genre, issue: Result<(), String>) -> Option<String> {
        match issue {
            Ok(()) => {
                let titre = self.cible.as_ref().map(|c| c.titre.clone()).unwrap_or_default();
                self.fermer(None);
                Some(format!("{} : « {titre} ».", genre.fait()))
            }
            Err(raison) => {
                self.en_cours = false;
                self.erreur = Some(raison);
                None
            }
        }
    }

    #[cfg(test)]
    pub fn en_cours(&self) -> bool {
        self.en_cours
    }

    /// Les saisies sont-elles vides (tests) ?
    #[cfg(test)]
    pub fn saisies_vides(&self) -> bool {
        self.ancien.is_empty() && self.nouveau.is_empty() && self.confirmation.is_empty()
    }

    /// Coche « Reverrouiller dès qu'on quitte » (tests).
    #[cfg(test)]
    pub fn cocher_reverrouillage(&mut self, auto: bool) {
        self.auto = auto;
    }

    /// Remplit les saisies (tests).
    #[cfg(test)]
    pub fn saisir(&mut self, ancien: &str, nouveau: &str, confirmation: &str) {
        *self.ancien = ancien.to_owned();
        *self.nouveau = nouveau.to_owned();
        *self.confirmation = confirmation.to_owned();
    }

    /// Vide les saisies (mises à zéro) et l'état egui des champs.
    fn effacer(&mut self, ctx: Option<&egui::Context>) {
        for saisie in [&mut self.ancien, &mut self.nouveau, &mut self.confirmation] {
            saisie.zeroize();
            saisie.clear();
        }
        if let Some(ctx) = ctx {
            for champ in CHAMPS {
                ctx.data_mut(|d| d.remove::<egui::text_edit::TextEditState>(Id::new(champ)));
            }
        }
    }

    /// Ferme la fenêtre, saisies effacées.
    pub fn fermer(&mut self, ctx: Option<&egui::Context>) {
        self.effacer(ctx);
        *self = Self::default();
    }

    /// Valide les saisies et rend l'opération ; les saisies sont effacées dans tous les cas où
    /// elle part.
    pub fn valider(&mut self, ctx: Option<&egui::Context>) -> Option<OperationCoffre> {
        let cible = self.cible.clone()?;
        let secret = |s: &Zeroizing<String>| Secret(Zeroizing::new(s.as_str().to_owned()));
        let operation = match cible.genre {
            Genre::Proteger | Genre::Changer => {
                if let Err(raison) = verifier(&self.nouveau, &self.confirmation) {
                    self.erreur = Some(raison.to_owned());
                    return None;
                }
                if cible.genre == Genre::Changer && self.ancien.is_empty() {
                    self.erreur = Some("Saisissez le mot de passe actuel.".to_owned());
                    return None;
                }
                if cible.genre == Genre::Proteger {
                    OperationCoffre::Proteger {
                        id: cible.id,
                        mot_de_passe: secret(&self.nouveau),
                        auto: self.auto,
                    }
                } else {
                    OperationCoffre::Changer {
                        id: cible.id,
                        ancien: secret(&self.ancien),
                        nouveau: secret(&self.nouveau),
                    }
                }
            }
            Genre::Retirer => {
                if !cible.ouvert && self.ancien.is_empty() {
                    self.erreur = Some("Saisissez le mot de passe.".to_owned());
                    return None;
                }
                OperationCoffre::Retirer {
                    id: cible.id,
                    mot_de_passe: (!cible.ouvert).then(|| secret(&self.ancien)),
                }
            }
        };
        self.effacer(ctx);
        self.erreur = None;
        self.en_cours = true;
        Some(operation)
    }

    /// Dessine la fenêtre ; rend l'opération validée.
    pub fn afficher(&mut self, ctx: &egui::Context, theme: &Theme) -> Option<OperationCoffre> {
        let cible = self.cible.clone()?;
        let mut valider = false;
        let mut ouverte = !(ctx.input(|i| i.key_pressed(Key::Escape)) && !self.en_cours);
        let mot_de_passe =
            |ui: &mut egui::Ui, champ: &'static str, saisie: &mut Zeroizing<String>, libelle: &str| {
                ui.label(RichText::new(libelle).color(theme.texte_secondaire));
                let reponse = ui.add(
                    egui::TextEdit::singleline(&mut **saisie)
                        .id(Id::new(champ))
                        .password(true)
                        .desired_width(260.0),
                );
                reponse.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))
            };
        egui::Window::new(cible.genre.titre())
            .id(Id::new("coffre"))
            .open(&mut ouverte)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .frame(
                Frame::window(&ctx.style())
                    .fill(theme.fond_panneau)
                    .stroke(egui::Stroke::new(1.0_f32, theme.bordure)),
            )
            .show(ctx, |ui| {
                let nature = if cible.dossier { "le dossier" } else { "la note" };
                ui.label(RichText::new(format!("🔒 {nature} « {} »", cible.titre)).color(theme.texte));
                ui.add_space(6.0);
                ui.add_enabled_ui(!self.en_cours, |ui| match cible.genre {
                    Genre::Proteger => {
                        valider |= mot_de_passe(ui, CHAMPS[1], &mut self.nouveau, "Mot de passe");
                        valider |=
                            mot_de_passe(ui, CHAMPS[2], &mut self.confirmation, "Confirmer le mot de passe");
                        ui.checkbox(&mut self.auto, "Reverrouiller dès qu’on quitte");
                        ui.label(RichText::new(AVERTISSEMENT_PERTE).color(theme.erreur));
                    }
                    Genre::Changer => {
                        valider |= mot_de_passe(ui, CHAMPS[0], &mut self.ancien, "Mot de passe actuel");
                        valider |= mot_de_passe(ui, CHAMPS[1], &mut self.nouveau, "Nouveau mot de passe");
                        valider |=
                            mot_de_passe(ui, CHAMPS[2], &mut self.confirmation, "Confirmer le nouveau");
                        ui.label(RichText::new(AVERTISSEMENT_PERTE).color(theme.erreur));
                    }
                    Genre::Retirer => {
                        ui.label(
                            RichText::new(
                                "Son contenu sera de nouveau enregistré en clair, sans mot de passe.",
                            )
                            .color(theme.texte),
                        );
                        if !cible.ouvert {
                            valider |= mot_de_passe(ui, CHAMPS[0], &mut self.ancien, "Mot de passe");
                        }
                    }
                });
                if let Some(e) = &self.erreur {
                    ui.label(RichText::new(e).color(theme.erreur));
                }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if self.en_cours {
                        ui.spinner();
                        ui.label(RichText::new("Calcul de la clé…").color(theme.texte_secondaire));
                    } else if ui.button(cible.genre.titre()).clicked() {
                        valider = true;
                    }
                });
            });
        if !ouverte {
            self.fermer(Some(ctx));
            return None;
        }
        if valider && !self.en_cours {
            return self.valider(Some(ctx));
        }
        None
    }
}
