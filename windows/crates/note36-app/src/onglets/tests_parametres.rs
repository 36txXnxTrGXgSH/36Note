//! Tests de la fenêtre « Paramètres » (FR-045) et de ses écritures dans `config.json`.

use std::sync::Arc;
use std::time::Duration;

use note36_core::donnees_pc::Config;
use note36_core::magasin::{Emplacement, Magasin};
use note36_core::trousseau::Trousseau;

use super::ecrivain::{Demande, Reglage, Reponse, executer};
use super::parametres::{
    DELAIS_REVERROUILLAGE, DUREES_CORBEILLE, EcranParametres, NOM_MAX, libelle_reverrouillage, verifier_nom,
};
use super::session::SessionRapide;
use crate::mode::Mode;
use crate::theme::{Prereglage, ReglagesThemes};

struct Dossier(std::path::PathBuf);

impl Drop for Dossier {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn magasin(nom: &str) -> (Dossier, Arc<Magasin>) {
    let chemin = std::env::temp_dir().join(format!("36note-test-parametres-{nom}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&chemin);
    std::fs::create_dir_all(&chemin).unwrap();
    let (m, _) = Magasin::ouvrir(Emplacement::dans(&chemin)).unwrap();
    (Dossier(chemin), Arc::new(m))
}

fn config(m: &Magasin) -> Config {
    m.lire_fichier::<Config>().unwrap().valeur
}

fn attendre(s: &mut SessionRapide, m: &Magasin) {
    assert!(s.attendre_ecritures(m, Duration::from_secs(10)));
}

#[test]
fn nom_du_dossier_verifie() {
    assert_eq!(verifier_nom("  Brouillons "), Ok("Brouillons".to_owned()));
    assert!(verifier_nom("   ").is_err(), "vide refusé");
    assert!(verifier_nom(&"é".repeat(NOM_MAX)).is_ok());
    assert!(
        verifier_nom(&"é".repeat(NOM_MAX + 1)).is_err(),
        "200 caractères au plus"
    );
    // Unités UTF-16, comme `nettoyer_titre` : un émoji compte pour deux.
    assert!(verifier_nom(&"🌿".repeat(NOM_MAX / 2)).is_ok());
    assert!(verifier_nom(&"🌿".repeat(NOM_MAX / 2 + 1)).is_err());
    let nom = format!("{}é", "🌿".repeat(NOM_MAX / 2));
    assert_eq!(
        note36_core::operations::nettoyer_titre(&nom)
            .encode_utf16()
            .count(),
        NOM_MAX,
        "même borne que le titre enregistré"
    );
    assert!(verifier_nom(&nom).is_err());
    // Blancs de Kotlin (insécable compris) retirés aux bords.
    assert_eq!(verifier_nom("\u{a0}Idées\u{2003}"), Ok("Idées".to_owned()));
    assert_eq!(DUREES_CORBEILLE, [7, 30, 90]);
    assert_eq!(
        DELAIS_REVERROUILLAGE.map(libelle_reverrouillage),
        ["5 minutes", "15 minutes", "1 heure", "Jamais"]
    );
}

/// Chaque réglage est appliqué à la session tout de suite et écrit dans `config.json`.
#[test]
fn reglages_ecrits_dans_config() {
    let (_d, m) = magasin("reglages");
    let mut s = SessionRapide::ouvrir(&m, || {}).unwrap();
    let valeurs = s.valeurs_parametres(Prereglage::Sombre, Prereglage::Sombre);
    assert_eq!(
        (
            valeurs.retour_ligne,
            valeurs.corbeille_jours,
            valeurs.reverrouillage_minutes
        ),
        (true, 30, 15),
        "valeurs par défaut"
    );
    s.regler(Reglage::CorbeilleJours(7));
    s.regler(Reglage::ReverrouillageMinutes(0));
    s.regler(Reglage::RetourLigne(false));
    let mut themes = ReglagesThemes::default();
    themes.rapide.prereglage = Prereglage::Sepia.cle().to_owned();
    s.regler(Reglage::Themes(themes.en_valeur()));
    assert!(s.reglages_en_attente());
    assert_eq!(s.reverrouillage_minutes, 0, "appliqué sans attendre");
    attendre(&mut s, &m);
    assert!(!s.reglages_en_attente());
    let c = config(&m);
    assert_eq!(
        (c.corbeille_jours, c.reverrouillage_minutes, c.retour_ligne),
        (7, 0, false)
    );
    let relus = crate::theme::charger(&m).unwrap().0;
    assert_eq!(relus.de(Mode::Rapide).prereglage(), Prereglage::Sepia);
    assert_eq!(relus.de(Mode::Complete).prereglage(), Prereglage::Sombre);
    assert!(s.parametres.erreur.is_none());
}

/// Retour à la ligne basculé par le menu : mémorisé (FR-108) ; relu si l'autre fenêtre change.
#[test]
fn retour_ligne_memorise_et_relu() {
    let (_d, m) = magasin("retour");
    let mut s = SessionRapide::ouvrir(&m, || {}).unwrap();
    s.suivre_retour_ligne(true);
    assert!(!s.reglages_en_attente(), "inchangé : rien écrit");
    s.suivre_retour_ligne(false);
    attendre(&mut s, &m);
    assert!(!config(&m).retour_ligne);
    let autre = Config {
        retour_ligne: true,
        corbeille_jours: 90,
        reverrouillage_minutes: 60,
        ..Config::default()
    };
    s.relire_reglages(&autre);
    assert_eq!(
        (s.retour_ligne, s.corbeille_jours, s.reverrouillage_minutes),
        (true, 90, 60)
    );
    // Session rouverte : les réglages rangés sont relus.
    drop(s);
    let s = SessionRapide::ouvrir(&m, || {}).unwrap();
    assert!(!s.retour_ligne);
}

/// Renommer le dossier rapide : titre de l'élément et `config.json` ; vide refusé par le fil.
#[test]
fn renommer_le_dossier_rapide() {
    let (_d, m) = magasin("renommer");
    let mut s = SessionRapide::ouvrir(&m, || {}).unwrap();
    s.renommer_dossier_rapide("Brouillons".to_owned());
    attendre(&mut s, &m);
    assert_eq!(s.nom_dossier, "Brouillons");
    assert_eq!(config(&m).nom_dossier_rapide, "Brouillons");
    let dossier = s.dossier.clone();
    assert_eq!(
        m.lire().unwrap().iter().find(|i| i.id == dossier).unwrap().title,
        "Brouillons"
    );
    let t = Trousseau::nouveau();
    let Reponse::DossierRenomme(issue) =
        executer(&m, &t, Demande::RenommerDossierRapide { nom: "  ".into() })
    else {
        panic!("réponse inattendue");
    };
    assert!(issue.is_err());
}

#[test]
fn fenetre_sans_clic_ne_change_rien() {
    let (_d, m) = magasin("fenetre");
    let s = SessionRapide::ouvrir(&m, || {}).unwrap();
    let valeurs = s.valeurs_parametres(Prereglage::Clair, Prereglage::Sombre);
    let mut ecran = EcranParametres::default();
    ecran.ouvrir();
    let ctx = egui::Context::default();
    let theme = Prereglage::Sombre.theme(Mode::Rapide);
    let mut actions = Vec::new();
    let _ = ctx.run(egui::RawInput::default(), |ctx| {
        actions = ecran.afficher(ctx, &theme, &valeurs)
    });
    assert!(actions.is_empty());
    assert!(ecran.est_ouvert());
}
