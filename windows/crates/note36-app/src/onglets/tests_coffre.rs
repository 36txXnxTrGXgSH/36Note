//! Tests de la protection par mot de passe depuis l'interface (FR-066).

use std::sync::Arc;
use std::time::Duration;

use note36_core::magasin::{Emplacement, Magasin};
use note36_core::operations::Operations;
use note36_core::trousseau::Trousseau;
use zeroize::Zeroizing;

use super::coffre::{AVERTISSEMENT_PERTE, EcranCoffre, Genre, NON_IDENTIQUES, Secret, VIDE, verifier};
use super::parametres::ProtectionDossier;
use super::protection::MOT_DE_PASSE_INCORRECT;
use super::session::SessionRapide;
use crate::theme::Prereglage;

const MOT_DE_PASSE: &str = "cheval-agrafe-17";
const NOUVEAU: &str = "lampe-orage-42";

struct Dossier(std::path::PathBuf);

impl Drop for Dossier {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn magasin(nom: &str) -> (Dossier, Arc<Magasin>) {
    let chemin = std::env::temp_dir().join(format!("36note-test-coffre-{nom}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&chemin);
    std::fs::create_dir_all(&chemin).unwrap();
    let (m, _) = Magasin::ouvrir(Emplacement::dans(&chemin)).unwrap();
    (Dossier(chemin), Arc::new(m))
}

fn attendre(s: &mut SessionRapide, m: &Magasin) {
    assert!(s.attendre_ecritures(m, Duration::from_secs(20)));
}

fn disque(d: &Dossier) -> String {
    std::fs::read_to_string(d.0.join("36note.json")).unwrap()
}

fn protection(s: &SessionRapide) -> ProtectionDossier {
    s.valeurs_parametres(Prereglage::Sombre, Prereglage::Sombre)
        .protection
}

/// Valide la fenêtre avec ces saisies et envoie l'opération.
fn valider(s: &mut SessionRapide, m: &Magasin, ancien: &str, nouveau: &str, confirmation: &str) {
    s.coffre.saisir(ancien, nouveau, confirmation);
    let operation = s.coffre.valider(None).expect("saisies valides");
    assert!(s.coffre.saisies_vides(), "saisies effacées dès l'envoi");
    assert!(s.coffre.en_cours());
    s.envoyer_coffre(operation);
    attendre(s, m);
}

#[test]
fn saisies_verifiees_et_jamais_ecrites() {
    assert_eq!(verifier("", ""), Err(VIDE));
    assert_eq!(verifier("abc", "abd"), Err(NON_IDENTIQUES));
    assert_eq!(verifier("abc", "abc"), Ok(()));
    assert!(AVERTISSEMENT_PERTE.contains("irrécupérable, sur le PC comme sur le téléphone"));
    let secret = Secret(Zeroizing::new(MOT_DE_PASSE.to_owned()));
    assert!(!format!("{secret:?}").contains(MOT_DE_PASSE));
    let mut ecran = EcranCoffre::default();
    ecran.saisir(MOT_DE_PASSE, MOT_DE_PASSE, MOT_DE_PASSE);
    assert!(!format!("{ecran:?}").contains(MOT_DE_PASSE));
    assert!(ecran.valider(None).is_none(), "sans élément visé");
}

/// Protéger le dossier rapide, changer son mot de passe, le retirer coffre fermé.
#[test]
fn proteger_changer_retirer_le_dossier_rapide() {
    let (d, m) = magasin("cycle");
    let mut s = SessionRapide::ouvrir(&m, || {}).unwrap();
    let t = Trousseau::nouveau();
    Operations::new(&m, &t)
        .creer_note_rapide("Codes\nportail 4821")
        .unwrap();
    s.rafraichir(&m);
    let dossier = s.dossier.clone();
    assert_eq!(protection(&s), ProtectionDossier::Aucune);

    // Deux saisies différentes : refusé, rien ne part.
    s.demander_coffre(&m, Genre::Proteger, &dossier);
    s.coffre.saisir("", MOT_DE_PASSE, "autre");
    assert!(s.coffre.valider(None).is_none());
    assert_eq!(s.coffre.erreur.as_deref(), Some(NON_IDENTIQUES));

    valider(&mut s, &m, "", MOT_DE_PASSE, MOT_DE_PASSE);
    assert!(!s.coffre.est_ouvert(), "fenêtre fermée à la réponse");
    assert!(s.erreur.as_deref().unwrap_or("").starts_with("Protection posée"));
    assert!(
        !disque(&d).contains("portail 4821"),
        "contenu chiffré sur le disque"
    );
    assert_eq!(protection(&s), ProtectionDossier::Propre { ouvert: true });

    // Changer : mauvais mot de passe actuel, puis le bon.
    s.demander_coffre(&m, Genre::Changer, &dossier);
    valider(&mut s, &m, "faux", NOUVEAU, NOUVEAU);
    assert_eq!(s.coffre.erreur.as_deref(), Some(MOT_DE_PASSE_INCORRECT));
    assert!(!s.coffre.en_cours() && s.coffre.est_ouvert());
    valider(&mut s, &m, MOT_DE_PASSE, NOUVEAU, NOUVEAU);
    assert!(
        s.erreur
            .as_deref()
            .unwrap_or("")
            .starts_with("Mot de passe changé")
    );
    let autre = Trousseau::nouveau();
    assert!(Operations::new(&m, &autre).ouvrir(&dossier, NOUVEAU).is_ok());

    // Retirer, coffre fermé : le mot de passe est demandé.
    s.verrouiller(None);
    attendre(&mut s, &m);
    assert_eq!(protection(&s), ProtectionDossier::Propre { ouvert: false });
    s.demander_coffre(&m, Genre::Retirer, &dossier);
    valider(&mut s, &m, NOUVEAU, "", "");
    assert!(
        s.erreur
            .as_deref()
            .unwrap_or("")
            .starts_with("Protection retirée")
    );
    assert!(disque(&d).contains("portail 4821"), "de nouveau en clair");
    assert_eq!(protection(&s), ProtectionDossier::Aucune);
}

/// Note seule, « Reverrouiller dès qu'on quitte » coché : `autoRelock` écrit.
#[test]
fn proteger_une_note_avec_reverrouillage() {
    let (_d, m) = magasin("note");
    let mut s = SessionRapide::ouvrir(&m, || {}).unwrap();
    let t = Trousseau::nouveau();
    let id = Operations::new(&m, &t)
        .creer_note_rapide("Journal\nlundi")
        .unwrap();
    s.rafraichir(&m);
    s.demander_coffre(&m, Genre::Proteger, &id);
    s.coffre.cocher_reverrouillage(true);
    valider(&mut s, &m, "", MOT_DE_PASSE, MOT_DE_PASSE);
    let item = m.lire().unwrap().iter().find(|i| i.id == id).cloned().unwrap();
    assert!(item.lock.as_ref().is_some_and(|l| l.auto_relock));
    // Déjà protégée : le refus du cœur est montré.
    s.demander_coffre(&m, Genre::Proteger, &id);
    valider(&mut s, &m, "", NOUVEAU, NOUVEAU);
    assert!(s.coffre.erreur.as_deref().unwrap_or("").contains("déjà protégé"));
}
