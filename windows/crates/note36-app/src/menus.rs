//! Menus Fichier / Modifier / Affichage du mode rapide et **table centrale des raccourcis**
//! (FR-035, D-029, D-030).
//!
//! - [`TABLE`] est la seule source : chaque commande, son menu, son libellé et ses raccourcis.
//!   Les menus affichent le raccourci à droite du libellé ; [`consommer`] lit le clavier pour
//!   les commandes de l'application (les plus spécifiques d'abord : Ctrl+Maj+Tab avant
//!   Ctrl+Tab, car egui accepte une touche Maj en trop).
//! - [`Porteur::Application`] : la commande est exécutée par l'application (`app.rs`) ;
//!   [`Porteur::Redaction`] : par la zone de rédaction (agent mise en forme), qui lit elle-même
//!   ses touches ; le menu lui transmet le clic par `redaction::barre::demander_action`
//!   ([`vers_action`]). Une commande sans action branchée, ou dont la fiche n'est pas livrée,
//!   est grisée avec l'infobulle « Bientôt disponible » : aucun élément muet.
//! - Jamais de Ctrl+Alt (= AltGr sur un clavier français, D-029). « Verrouiller tout » n'a pas
//!   de raccourci (D-030) ; Ctrl+Maj+L = « Supprimer la ligne », Ctrl+Maj+K = Couleurs.
//! - Alt+F, Alt+M, Alt+A ouvrent les menus.

use egui::{Key, KeyboardShortcut, Modifiers, Popup, RichText, Ui};

use crate::redaction::barre::{self as barre_redaction, Action, BIENTOT, EtatBarre};
use crate::reglage_couleurs;
use crate::theme::Theme;

/// Une commande des menus ou du clavier.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Commande {
    // Fichier
    NouvelleNote,
    FermerOnglet,
    RouvrirOnglet,
    Enregistrer,
    NoteTemporaire,
    Importer,
    Exporter,
    Synchroniser,
    DossierNotes,
    SupprimerNote,
    Corbeille,
    VerrouillerTout,
    OuvrirVueComplete,
    Quitter,
    // Modifier
    Annuler,
    Retablir,
    Couper,
    Copier,
    Coller,
    CollerSansMiseEnForme,
    ToutSelectionner,
    Rechercher,
    Remplacer,
    AtteindreLigne,
    InsererDateHeure,
    DupliquerLigne,
    SupprimerLigne,
    MonterLigne,
    DescendreLigne,
    // Affichage
    RetourLigne,
    ZoomAvant,
    ZoomArriere,
    Zoom100,
    ModificationsIa,
    Couleurs,
    VueComplete,
    Nouveautes,
    // Hors menus
    OngletSuivant,
    OngletPrecedent,
    Gras,
    Italique,
    /// Ctrl+U, aussi en note rapide depuis FR-143.
    Souligne,
    Barre,
    Lien,
}

/// Menu où la commande apparaît.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Menu {
    Fichier,
    Modifier,
    Affichage,
    /// Clavier seulement (onglets, mise en forme de la barre).
    Aucun,
}

/// Qui exécute la commande.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Porteur {
    Application,
    /// La zone de rédaction (elle lit ses touches elle-même).
    Redaction,
}

/// Une ligne de la table.
#[derive(Clone, Copy, Debug)]
pub struct Entree {
    pub commande: Commande,
    pub menu: Menu,
    pub libelle: &'static str,
    pub raccourcis: &'static [KeyboardShortcut],
    pub porteur: Porteur,
    /// Groupe dans le menu : un séparateur entre deux groupes.
    pub groupe: u8,
    /// Fiche livrée ; sinon grisée « Bientôt disponible ».
    pub livree: bool,
}

const CTRL: Modifiers = Modifiers::COMMAND;
const CTRL_MAJ: Modifiers = Modifiers::COMMAND.plus(Modifiers::SHIFT);

const fn r(modifiers: Modifiers, touche: Key) -> KeyboardShortcut {
    KeyboardShortcut::new(modifiers, touche)
}

const fn e(
    commande: Commande,
    menu: Menu,
    groupe: u8,
    libelle: &'static str,
    raccourcis: &'static [KeyboardShortcut],
    porteur: Porteur,
    livree: bool,
) -> Entree {
    Entree {
        commande,
        menu,
        libelle,
        raccourcis,
        porteur,
        groupe,
        livree,
    }
}

use Commande as C;
use Menu::{Affichage, Aucun, Fichier, Modifier};
use Porteur::{Application as App, Redaction as Red};

/// La table des raccourcis, dans l'ordre des menus.
pub const TABLE: &[Entree] = &[
    e(
        C::NouvelleNote,
        Fichier,
        0,
        "Nouvelle note",
        &[r(CTRL, Key::N)],
        App,
        true,
    ),
    e(
        C::FermerOnglet,
        Fichier,
        0,
        "Fermer l’onglet",
        &[r(CTRL, Key::W)],
        App,
        true,
    ),
    e(
        C::RouvrirOnglet,
        Fichier,
        0,
        "Rouvrir l’onglet fermé",
        &[r(CTRL_MAJ, Key::T)],
        App,
        true,
    ),
    e(
        C::Enregistrer,
        Fichier,
        0,
        "Enregistrer maintenant",
        &[r(CTRL, Key::S)],
        App,
        true,
    ),
    e(C::NoteTemporaire, Fichier, 1, "Note temporaire…", &[], App, true), // FR-044
    e(C::Importer, Fichier, 1, "Importer…", &[], App, true),              // FR-048
    e(C::Exporter, Fichier, 1, "Exporter…", &[], App, true),              // FR-048
    e(C::Synchroniser, Fichier, 1, "Synchroniser…", &[], App, true),      // FR-084, FR-085
    e(C::DossierNotes, Fichier, 1, "Dossier des notes…", &[], App, true), // FR-124
    e(C::SupprimerNote, Fichier, 2, "Supprimer la note…", &[], App, true),
    e(C::Corbeille, Fichier, 2, "Corbeille…", &[], App, true), // FR-046
    e(C::VerrouillerTout, Fichier, 2, "Verrouiller tout", &[], App, true), // FR-043, D-030
    e(
        C::OuvrirVueComplete,
        Fichier,
        3,
        "Ouvrir dans la vue complète",
        &[],
        App,
        true,
    ),
    e(C::Quitter, Fichier, 3, "Quitter", &[r(CTRL, Key::Q)], App, true),
    e(C::Annuler, Modifier, 0, "Annuler", &[r(CTRL, Key::Z)], Red, true),
    e(
        C::Retablir,
        Modifier,
        0,
        "Rétablir",
        &[r(CTRL, Key::Y), r(CTRL_MAJ, Key::Z)],
        Red,
        true,
    ),
    e(C::Couper, Modifier, 1, "Couper", &[r(CTRL, Key::X)], Red, true),
    e(C::Copier, Modifier, 1, "Copier", &[r(CTRL, Key::C)], Red, true),
    e(C::Coller, Modifier, 1, "Coller", &[r(CTRL, Key::V)], Red, true),
    e(
        C::CollerSansMiseEnForme,
        Modifier,
        1,
        "Coller sans mise en forme",
        &[r(CTRL_MAJ, Key::V)],
        Red,
        true,
    ),
    e(
        C::ToutSelectionner,
        Modifier,
        1,
        "Tout sélectionner",
        &[r(CTRL, Key::A)],
        Red,
        true,
    ),
    e(
        C::Rechercher,
        Modifier,
        2,
        "Rechercher…",
        &[r(CTRL, Key::F)],
        Red,
        true,
    ), // FR-042
    e(
        C::Remplacer,
        Modifier,
        2,
        "Remplacer…",
        &[r(CTRL, Key::H)],
        Red,
        true,
    ), // FR-042
    e(
        C::AtteindreLigne,
        Modifier,
        2,
        "Atteindre la ligne…",
        &[r(CTRL, Key::G)],
        Red,
        true,
    ),
    e(
        C::InsererDateHeure,
        Modifier,
        2,
        "Insérer la date et l’heure",
        &[r(Modifiers::NONE, Key::F5)],
        Red,
        true,
    ),
    e(
        C::DupliquerLigne,
        Modifier,
        3,
        "Dupliquer la ligne",
        &[r(CTRL, Key::D)],
        Red,
        true,
    ),
    e(
        C::SupprimerLigne,
        Modifier,
        3,
        "Supprimer la ligne",
        &[r(CTRL_MAJ, Key::L)],
        Red,
        true,
    ),
    e(
        C::MonterLigne,
        Modifier,
        3,
        "Monter la ligne",
        &[r(Modifiers::ALT, Key::ArrowUp)],
        Red,
        true,
    ),
    e(
        C::DescendreLigne,
        Modifier,
        3,
        "Descendre la ligne",
        &[r(Modifiers::ALT, Key::ArrowDown)],
        Red,
        true,
    ),
    e(
        C::RetourLigne,
        Affichage,
        0,
        "Retour à la ligne automatique",
        &[],
        Red,
        true,
    ),
    e(
        C::ZoomAvant,
        Affichage,
        1,
        "Zoom avant",
        &[r(CTRL, Key::Plus), r(CTRL, Key::Equals)],
        Red,
        true,
    ),
    e(
        C::ZoomArriere,
        Affichage,
        1,
        "Zoom arrière",
        &[r(CTRL, Key::Minus)],
        Red,
        true,
    ),
    e(
        C::Zoom100,
        Affichage,
        1,
        "Zoom 100 %",
        &[r(CTRL, Key::Num0)],
        Red,
        true,
    ),
    e(
        C::ModificationsIa,
        Affichage,
        2,
        "Modifications par l’IA…",
        &[],
        App,
        true,
    ), // FR-047
    e(
        C::Couleurs,
        Affichage,
        2,
        "Thème et couleurs…",
        &[reglage_couleurs::RACCOURCI],
        App,
        true,
    ),
    e(C::VueComplete, Affichage, 3, "Vue complète", &[], App, true),
    e(C::Nouveautes, Affichage, 3, "Nouveautés", &[], App, true),
    e(
        C::OngletSuivant,
        Aucun,
        0,
        "Onglet suivant",
        &[r(Modifiers::CTRL, Key::Tab)],
        App,
        true,
    ),
    e(
        C::OngletPrecedent,
        Aucun,
        0,
        "Onglet précédent",
        &[r(Modifiers::CTRL.plus(Modifiers::SHIFT), Key::Tab)],
        App,
        true,
    ),
    e(C::Gras, Aucun, 0, "Gras", &[r(CTRL, Key::B)], Red, true),
    e(C::Italique, Aucun, 0, "Italique", &[r(CTRL, Key::I)], Red, true),
    e(C::Souligne, Aucun, 0, "Souligné", &[r(CTRL, Key::U)], Red, true),
    e(C::Barre, Aucun, 0, "Barré", &[r(CTRL_MAJ, Key::X)], Red, true),
    e(C::Lien, Aucun, 0, "Lien", &[r(CTRL, Key::K)], Red, true),
];

/// La ligne d'une commande.
pub fn entree(commande: Commande) -> Option<&'static Entree> {
    TABLE.iter().find(|e| e.commande == commande)
}

/// Raccourci en français : « Ctrl+Maj+T », « Alt+Haut », « F5 », « Ctrl++ ». Les flèches
/// s'écrivent « Haut » et « Bas », comme dans Windows : « ↑ » et « ↓ » manquent à la police de
/// l'interface et s'affichaient en carrés (FR-127).
pub fn texte(raccourci: &KeyboardShortcut) -> String {
    let m = raccourci.modifiers;
    let mut t = String::new();
    if m.command || m.ctrl || m.mac_cmd {
        t.push_str("Ctrl+");
    }
    if m.shift {
        t.push_str("Maj+");
    }
    if m.alt {
        t.push_str("Alt+");
    }
    t.push_str(match raccourci.logical_key {
        Key::ArrowUp => "Haut",
        Key::ArrowDown => "Bas",
        Key::Plus => "+",
        Key::Minus => "−",
        Key::Num0 => "0",
        Key::Equals => "=",
        autre => autre.name(),
    });
    t
}

/// Texte des raccourcis d'une commande (« Ctrl+Y, Ctrl+Maj+Z »), vide sans raccourci.
pub fn texte_de(commande: Commande) -> String {
    entree(commande).map_or_else(String::new, |e| {
        e.raccourcis.iter().map(texte).collect::<Vec<_>>().join(", ")
    })
}

/// Libellé avec raccourci, pour une infobulle : « Nouvelle note (Ctrl+N) ».
pub fn avec_raccourci(commande: Commande) -> String {
    let libelle = entree(commande).map_or("", |e| e.libelle);
    match texte_de(commande) {
        r if r.is_empty() => libelle.to_owned(),
        r => format!("{libelle} ({r})"),
    }
}

/// Nombre de touches de modification (pour essayer les plus spécifiques d'abord).
fn poids(r: &KeyboardShortcut) -> u8 {
    let m = r.modifiers;
    u8::from(m.command || m.ctrl) + u8::from(m.shift) + u8::from(m.alt)
}

/// Lit le clavier : commandes de l'application dont le raccourci a été pressé (consommé, donc
/// invisible pour les widgets). À appeler avant les widgets, en mode rapide.
pub fn consommer(ctx: &egui::Context) -> Vec<Commande> {
    let mut candidats: Vec<(&KeyboardShortcut, Commande)> = TABLE
        .iter()
        .filter(|e| e.porteur == Porteur::Application && e.livree)
        .flat_map(|e| e.raccourcis.iter().map(move |r| (r, e.commande)))
        .collect();
    candidats.sort_by_key(|(r, _)| std::cmp::Reverse(poids(r)));
    ctx.input_mut(|i| {
        candidats
            .into_iter()
            .filter(|(r, _)| consommer_exact(i, r))
            .map(|(_, c)| c)
            .collect()
    })
}

/// Consomme le raccourci s'il a été pressé avec exactement ses touches de modification
/// (FR-108) : Ctrl+Maj+N n'est pas Ctrl+N (`consume_shortcut` d'egui ignore Maj et Alt en trop).
/// Aussi utilisé par la vue complète (FR-120 : Alt+lettre des menus, F6 / Maj+F6).
///
/// Le texte de la même frappe part avec la touche (FR-121) : sous Windows, egui-winit envoie
/// Alt+F comme `Key { F, Alt }` **suivi** de `Text("f")` (il ne retient le texte que si Ctrl est
/// enfoncé) ; sans cela, Alt+F ouvrait le menu Fichier et tapait aussi « f » dans la page.
pub(crate) fn consommer_exact(i: &mut egui::InputState, r: &KeyboardShortcut) -> bool {
    let mut trouve = false;
    let mut k = 0;
    while k < i.events.len() {
        let pressee = matches!(
            &i.events[k],
            egui::Event::Key { key, modifiers, pressed: true, .. }
                if *key == r.logical_key && modifiers.matches_exact(r.modifiers)
        );
        if !pressee {
            k += 1;
            continue;
        }
        i.events.remove(k);
        trouve = true;
        if matches!(i.events.get(k), Some(egui::Event::Text(t)) if texte_de_la_touche(t, r.logical_key)) {
            i.events.remove(k);
        }
    }
    trouve
}

/// `texte` est-il ce que tape la touche `touche` seule (« f » ou « F » pour F) ?
fn texte_de_la_touche(texte: &str, touche: Key) -> bool {
    let nom = touche.symbol_or_name();
    nom.chars().count() == 1 && texte.to_lowercase() == nom.to_lowercase()
}

/// Action de la zone de rédaction correspondant à une commande de [`Porteur::Redaction`] ;
/// `None` : pas encore branchée (grisée). L'agent mise en forme complète cette table avec ses
/// actions d'édition et de zoom (D-030).
pub fn vers_action(commande: Commande) -> Option<Action> {
    match commande {
        C::Annuler => Some(Action::Annuler),
        C::Retablir => Some(Action::Retablir),
        C::Couper => Some(Action::Couper),
        C::Copier => Some(Action::Copier),
        C::Coller => Some(Action::Coller),
        C::ToutSelectionner => Some(Action::ToutSelectionner),
        C::DupliquerLigne => Some(Action::DupliquerLigne),
        C::SupprimerLigne => Some(Action::SupprimerLigne),
        C::MonterLigne => Some(Action::MonterLigne),
        C::DescendreLigne => Some(Action::DescendreLigne),
        C::ZoomAvant => Some(Action::ZoomAvant),
        C::ZoomArriere => Some(Action::ZoomArriere),
        C::Zoom100 => Some(Action::Zoom100),
        C::Rechercher => Some(Action::Rechercher),
        C::Remplacer => Some(Action::Remplacer),
        C::CollerSansMiseEnForme => Some(Action::CollerSansMiseEnForme),
        C::AtteindreLigne => Some(Action::AtteindreLigne),
        C::InsererDateHeure => Some(Action::InsererDateHeure),
        C::RetourLigne => Some(Action::RetourLigne),
        _ => None,
    }
}

/// Une commande de la zone de rédaction est-elle possible maintenant ?
fn possible_en_redaction(commande: Commande, etat: Option<EtatBarre>) -> bool {
    let Some(etat) = etat else { return false };
    match commande {
        C::Annuler => etat.annuler,
        C::Retablir => etat.retablir,
        C::DupliquerLigne | C::SupprimerLigne | C::MonterLigne | C::DescendreLigne => etat.possible,
        _ => vers_action(commande).is_some(),
    }
}

/// Bascule cochée dans le menu (FR-108 : retour à la ligne automatique).
fn coche(commande: Commande, etat: Option<EtatBarre>) -> bool {
    commande == C::RetourLigne && etat.is_some_and(|e| e.retour_ligne)
}

/// Raccourcis Alt+lettre qui ouvrent les menus.
pub const OUVRIR_MENUS: [(Menu, &str, KeyboardShortcut); 3] = [
    (Fichier, "Fichier", r(Modifiers::ALT, Key::F)),
    (Modifier, "Modifier", r(Modifiers::ALT, Key::M)),
    (Affichage, "Affichage", r(Modifiers::ALT, Key::A)),
];

/// Dessine les trois menus dans `ui` (disposition de gauche à droite). `possible` dit si une
/// commande de l'application est possible maintenant. Rend la commande de l'application
/// choisie ; un choix de la zone de rédaction lui est transmis directement.
pub fn afficher(ui: &mut Ui, theme: &Theme, possible: &dyn Fn(Commande) -> bool) -> Option<Commande> {
    let etat = barre_redaction::etat(ui.ctx());
    let mut choisie = None;
    for (menu, nom, ouvrir) in OUVRIR_MENUS {
        // Cadre seulement au survol (`frame_when_inactive`) : `frame(false)` retirait aussi la
        // marge intérieure, et les titres se touchaient (FR-121).
        let bouton = egui::Button::new(RichText::new(nom).color(theme.texte))
            .frame(true)
            .frame_when_inactive(false);
        let (reponse, _) = egui::containers::menu::MenuButton::from_button(bouton).ui(ui, |ui| {
            ui.set_min_width(260.0);
            let mut groupe = None;
            for entree in TABLE.iter().filter(|e| e.menu == menu) {
                if groupe.is_some_and(|g| g != entree.groupe) {
                    ui.separator();
                }
                groupe = Some(entree.groupe);
                let actif = entree.livree
                    && match entree.porteur {
                        Porteur::Application => possible(entree.commande),
                        Porteur::Redaction => possible_en_redaction(entree.commande, etat),
                    };
                let branchee = entree.livree
                    && (entree.porteur == Porteur::Application || vers_action(entree.commande).is_some());
                let element = egui::Button::new(entree.libelle)
                    .shortcut_text(texte_de(entree.commande))
                    .selected(coche(entree.commande, etat));
                let mut r = ui.add_enabled(actif, element);
                if !branchee {
                    r = r.on_disabled_hover_text(BIENTOT);
                }
                if r.clicked() {
                    match entree.porteur {
                        Porteur::Application => choisie = Some(entree.commande),
                        Porteur::Redaction => {
                            if let Some(action) = vers_action(entree.commande) {
                                barre_redaction::demander_action(ui.ctx(), action);
                            }
                        }
                    }
                }
            }
        });
        if ui.input_mut(|i| consommer_exact(i, &ouvrir)) {
            Popup::open_id(ui.ctx(), Popup::default_response_id(&reponse));
            ui.ctx().request_repaint();
        }
    }
    choisie
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn tous_les_raccourcis() -> Vec<(KeyboardShortcut, Commande)> {
        TABLE
            .iter()
            .flat_map(|e| e.raccourcis.iter().map(move |r| (*r, e.commande)))
            .chain(OUVRIR_MENUS.iter().map(|(_, _, r)| (*r, Commande::NouvelleNote)))
            .collect()
    }

    #[test]
    fn aucun_doublon_et_chaque_raccourci_a_une_action() {
        let mut vus = HashSet::new();
        for (r, c) in tous_les_raccourcis() {
            let cle = (
                r.modifiers.command || r.modifiers.ctrl,
                r.modifiers.shift,
                r.modifiers.alt,
                r.logical_key,
            );
            assert!(vus.insert(cle), "raccourci en double : {} ({c:?})", texte(&r));
        }
        let mut commandes = HashSet::new();
        for e in TABLE {
            assert!(
                commandes.insert(e.commande),
                "commande en double : {:?}",
                e.commande
            );
            assert!(!e.libelle.is_empty());
        }
    }

    #[test]
    fn jamais_de_ctrl_alt() {
        for (r, c) in tous_les_raccourcis() {
            let ctrl = r.modifiers.command || r.modifiers.ctrl;
            assert!(!(ctrl && r.modifiers.alt), "{c:?} : {} (= AltGr)", texte(&r));
        }
    }

    #[test]
    fn decisions_d_029_et_d_030() {
        assert_eq!(texte_de(Commande::SupprimerLigne), "Ctrl+Maj+L");
        assert_eq!(texte_de(Commande::Couleurs), reglage_couleurs::RACCOURCI_TEXTE);
        assert_eq!(texte_de(Commande::VerrouillerTout), "");
        assert_eq!(texte_de(Commande::Retablir), "Ctrl+Y, Ctrl+Maj+Z");
        assert_eq!(texte_de(Commande::MonterLigne), "Alt+Haut");
        assert_eq!(texte_de(Commande::DescendreLigne), "Alt+Bas");
        assert_eq!(texte_de(Commande::InsererDateHeure), "F5");
        assert_eq!(texte_de(Commande::ZoomAvant), "Ctrl++, Ctrl+=");
        assert_eq!(avec_raccourci(Commande::NouvelleNote), "Nouvelle note (Ctrl+N)");
    }

    #[test]
    fn menus_complets_selon_la_fiche() {
        let compte = |m| TABLE.iter().filter(|e| e.menu == m).count();
        assert_eq!(compte(Fichier), 14);
        assert_eq!(compte(Modifier), 15);
        assert_eq!(compte(Affichage), 8);
    }

    fn touche(ctx: &egui::Context, modifiers: Modifiers, key: Key) -> Vec<Commande> {
        let entree = egui::RawInput {
            events: vec![egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers,
            }],
            modifiers,
            ..Default::default()
        };
        let mut lues = Vec::new();
        let _ = ctx.run(entree, |ctx| lues = consommer(ctx));
        lues
    }

    #[test]
    fn le_plus_specifique_d_abord() {
        let ctx = egui::Context::default();
        // Sous Windows, egui pose à la fois `ctrl` et `command`.
        let ctrl = Modifiers::CTRL.plus(Modifiers::COMMAND);
        let ctrl_maj = ctrl.plus(Modifiers::SHIFT);
        assert_eq!(touche(&ctx, ctrl_maj, Key::Tab), [Commande::OngletPrecedent]);
        assert_eq!(touche(&ctx, ctrl, Key::Tab), [Commande::OngletSuivant]);
        assert_eq!(touche(&ctx, ctrl_maj, Key::T), [Commande::RouvrirOnglet]);
        assert_eq!(touche(&ctx, ctrl_maj, Key::K), [Commande::Couleurs]);
        assert_eq!(touche(&ctx, ctrl, Key::S), [Commande::Enregistrer]);
        // Commandes de la zone de rédaction : laissées aux widgets.
        assert!(touche(&ctx, ctrl, Key::Z).is_empty());
        assert!(touche(&ctx, ctrl_maj, Key::L).is_empty());
    }

    #[test]
    fn alt_f_ouvre_le_menu_fichier() {
        let ctx = egui::Context::default();
        let theme = crate::theme::Prereglage::Sombre.theme(crate::mode::Mode::Rapide);
        let image = |events: Vec<egui::Event>, modifiers| {
            let entree = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(800.0, 600.0),
                )),
                events,
                modifiers,
                ..Default::default()
            };
            let _ = ctx.run(entree, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    ui.horizontal(|ui| afficher(ui, &theme, &|_| true));
                });
            });
        };
        image(vec![], Modifiers::NONE);
        assert!(!Popup::is_any_open(&ctx));
        let alt_f = egui::Event::Key {
            key: Key::F,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::ALT,
        };
        image(vec![alt_f], Modifiers::ALT);
        image(vec![], Modifiers::NONE);
        assert!(Popup::is_any_open(&ctx));
    }

    #[test]
    fn un_modificateur_en_trop_ne_declenche_rien() {
        let ctx = egui::Context::default();
        let presser = |modifiers: Modifiers, key: Key| {
            let mut pris = Vec::new();
            let entree = egui::RawInput {
                events: vec![egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers,
                }],
                modifiers,
                ..Default::default()
            };
            let _ = ctx.run(entree, |ctx| pris = consommer(ctx));
            pris
        };
        let ctrl = Modifiers::CTRL.plus(Modifiers::COMMAND);
        assert_eq!(presser(ctrl, Key::N), [Commande::NouvelleNote]);
        assert!(!presser(ctrl.plus(Modifiers::SHIFT), Key::N).contains(&Commande::NouvelleNote));
        assert!(presser(ctrl.plus(Modifiers::ALT), Key::Q).is_empty());
        assert!(presser(Modifiers::SHIFT, Key::F5).is_empty());
    }

    #[test]
    fn actions_de_fr_108_branchees() {
        for c in [
            Commande::CollerSansMiseEnForme,
            Commande::AtteindreLigne,
            Commande::InsererDateHeure,
            Commande::RetourLigne,
            Commande::Rechercher,
            Commande::Remplacer,
        ] {
            assert!(vers_action(c).is_some(), "{c:?}");
            assert!(entree(c).is_some_and(|e| e.livree));
        }
    }

    /// FR-121 : Alt+F part avec le « f » qu'egui-winit envoie juste après ; un texte qui ne
    /// suit pas la touche (ou une autre lettre) reste.
    #[test]
    fn consommer_exact_retire_le_texte_de_la_frappe() {
        let alt_f = KeyboardShortcut::new(Modifiers::ALT, Key::F);
        let touche = |key, modifiers| egui::Event::Key {
            key,
            physical_key: Some(key),
            pressed: true,
            repeat: false,
            modifiers,
        };
        let mut i = egui::InputState::default();
        i.events = vec![
            egui::Event::Text("a".into()),
            touche(Key::F, Modifiers::ALT),
            egui::Event::Text("f".into()),
            egui::Event::Text("g".into()),
        ];
        assert!(consommer_exact(&mut i, &alt_f));
        assert_eq!(
            i.events,
            vec![egui::Event::Text("a".into()), egui::Event::Text("g".into())]
        );
        // Alt+Maj+F n'est pas Alt+F : touche et texte restent.
        i.events = vec![
            touche(Key::F, Modifiers::ALT | Modifiers::SHIFT),
            egui::Event::Text("F".into()),
        ];
        assert!(!consommer_exact(&mut i, &alt_f));
        assert_eq!(i.events.len(), 2);
        // AltGr+E : touche sans modification puis « € » ; Alt+E ne la prend pas.
        let alt_e = KeyboardShortcut::new(Modifiers::ALT, Key::E);
        i.events = vec![touche(Key::E, Modifiers::NONE), egui::Event::Text("€".into())];
        assert!(!consommer_exact(&mut i, &alt_e));
        assert_eq!(i.events.len(), 2);
    }
}
