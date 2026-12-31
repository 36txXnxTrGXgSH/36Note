//! Tests du déverrouillage des notes protégées en mode rapide (FR-043).

use std::sync::Arc;
use std::time::{Duration, Instant};

use note36_core::magasin::{Emplacement, ErreurMagasin, Magasin};
use note36_core::modele::Item;
use note36_core::operations::Operations;
use note36_core::trousseau::Trousseau;
use zeroize::Zeroizing;

use super::protection::{MOT_DE_PASSE_INCORRECT, porteur_de};
use super::session::SessionRapide;

const MOT_DE_PASSE: &str = "mot-de-passe-invente";

struct Dossier(std::path::PathBuf);

impl Drop for Dossier {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn magasin(nom: &str) -> (Dossier, Arc<Magasin>) {
    let chemin =
        std::env::temp_dir().join(format!("36note-test-protection-app-{nom}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&chemin);
    std::fs::create_dir_all(&chemin).unwrap();
    let (m, _) = Magasin::ouvrir(Emplacement::dans(&chemin)).unwrap();
    (Dossier(chemin), Arc::new(m))
}

fn item(m: &Magasin, id: &str) -> Item {
    m.lire().unwrap().iter().find(|i| i.id == id).cloned().unwrap()
}

/// Une note rapide protégée par son propre verrou (coffre refermé ensuite), avec une empreinte
/// biométrique inventée qui ne doit jamais changer.
fn note_protegee(m: &Magasin, titre: &str, auto: bool) -> String {
    let t = Trousseau::nouveau();
    let ops = Operations::new(m, &t);
    let id = ops.creer_note_rapide(titre).unwrap();
    ops.proteger(&id, MOT_DE_PASSE, auto).unwrap();
    m.modifier(|base| {
        let i = base.iter_mut().find(|i| i.id == id).unwrap();
        i.lock.as_mut().unwrap().biometric = Some("empreinte-inventee".into());
        Ok::<_, ErreurMagasin>(())
    })
    .unwrap();
    id
}

/// Fait tourner la session jusqu'à la fin de la dérivation et des écritures.
fn attendre(s: &mut SessionRapide, m: &Magasin) {
    let fin = Instant::now() + Duration::from_secs(20);
    while s.deverrouillage.en_cours() {
        assert!(Instant::now() < fin, "dérivation sans réponse");
        std::thread::sleep(Duration::from_millis(10));
        s.enregistrer_notes_si_du(m, Instant::now(), None);
    }
    assert!(s.attendre_ecritures(m, Duration::from_secs(10)));
}

fn verrouille(s: &SessionRapide) -> bool {
    s.onglets.actif().unwrap().contenu.verrouille
}

#[test]
fn porteur_la_note_ou_son_dossier() {
    let mut note = Item {
        id: "n".into(),
        ..Item::default()
    };
    assert_eq!(porteur_de(&note), None);
    note.lock_owner_id = Some("dossier".into());
    assert_eq!(porteur_de(&note), Some("dossier"));
    note.lock = Some(note36_core::chiffrement::creer_verrou("x").unwrap().0);
    assert_eq!(porteur_de(&note), Some("n"));
}

/// Mauvais mot de passe : « Mot de passe incorrect », rien d'ouvert ; le bon : la note devient
/// éditable, ses écritures sont chiffrées, le verrou (biométrie comprise) n'est pas touché.
#[test]
fn deverrouiller_editer_chiffre_puis_verrouiller_tout() {
    let (d, m) = magasin("editer");
    let id = note_protegee(&m, "Coffre perso", false);
    let verrou_avant = item(&m, &id).lock;
    let mut s = SessionRapide::ouvrir(&m, || {}).unwrap();
    s.ouvrir_note(&m, &id);
    assert!(verrouille(&s));

    assert!(s.deverrouiller(&m, &id, Zeroizing::new("mauvais".to_owned())));
    attendre(&mut s, &m);
    assert_eq!(s.deverrouillage.erreur.as_deref(), Some(MOT_DE_PASSE_INCORRECT));
    assert!(verrouille(&s) && !s.coffre_ouvert());

    assert!(s.deverrouiller(&m, &id, Zeroizing::new(MOT_DE_PASSE.to_owned())));
    attendre(&mut s, &m);
    assert!(s.deverrouillage.erreur.is_none());
    assert!(s.deverrouillage.saisie_vide(), "saisie effacée");
    assert!(!verrouille(&s), "éditable");
    let edition = &mut s.onglets.actif_mut().unwrap().contenu.redaction.edition;
    edition.fin(false, true);
    edition.inserer("\nphrase-secrete-tapee");
    s.tout_enregistrer();
    attendre(&mut s, &m);
    let disque = std::fs::read_to_string(d.0.join("36note.json")).unwrap();
    assert!(
        !disque.contains("phrase-secrete-tapee"),
        "jamais en clair sur le disque"
    );
    let stocke = item(&m, &id);
    assert!(stocke.encrypted.is_some());
    assert_eq!(stocke.lock, verrou_avant, "verrou intact, biométrie comprise");
    assert_eq!(
        stocke.lock.unwrap().biometric.as_deref(),
        Some("empreinte-inventee")
    );

    // Verrouiller tout : la clé quitte la mémoire, l'onglet redevient verrouillé.
    s.verrouiller(None);
    attendre(&mut s, &m);
    assert!(!s.coffre_ouvert());
    assert!(verrouille(&s));
    // La phrase reste lisible avec le mot de passe (rien de perdu).
    let t = Trousseau::nouveau();
    Operations::new(&m, &t).ouvrir(&id, MOT_DE_PASSE).unwrap();
    let blocs = t.blocs_de(&item(&m, &id)).unwrap();
    assert!(blocs.iter().any(|b| b.text == "phrase-secrete-tapee"));
}

/// `autoRelock` : quitter l'onglet referme le coffre.
#[test]
fn auto_relock_en_quittant_l_onglet() {
    let (_d, m) = magasin("auto");
    let id = note_protegee(&m, "Coffre auto", true);
    let t = Trousseau::nouveau();
    let autre = Operations::new(&m, &t).creer_note_rapide("Libre").unwrap();
    let mut s = SessionRapide::ouvrir(&m, || {}).unwrap();
    s.ouvrir_note(&m, &autre);
    s.ouvrir_note(&m, &id);
    s.enregistrer_notes_si_du(&m, Instant::now(), None);
    s.deverrouiller(&m, &id, Zeroizing::new(MOT_DE_PASSE.to_owned()));
    attendre(&mut s, &m);
    assert!(s.coffre_ouvert());
    let i = s.onglets.position(&autre).unwrap();
    s.onglets.activer(i);
    s.enregistrer_notes_si_du(&m, Instant::now(), None);
    attendre(&mut s, &m);
    assert!(!s.coffre_ouvert(), "refermé en quittant l'onglet");
    let i = s.onglets.position(&id).unwrap();
    assert!(s.onglets.tous()[i].contenu.verrouille);
}

/// Reverrouillage après `reverrouillageMinutes` sans activité (0 = jamais).
#[test]
fn reverrouille_apres_l_inactivite() {
    let (_d, m) = magasin("inactivite");
    let id = note_protegee(&m, "Coffre", false);
    let mut s = SessionRapide::ouvrir(&m, || {}).unwrap();
    assert_eq!(s.reverrouillage_minutes, 15, "défaut");
    s.ouvrir_note(&m, &id);
    s.deverrouiller(&m, &id, Zeroizing::new(MOT_DE_PASSE.to_owned()));
    attendre(&mut s, &m);
    let t0 = Instant::now();
    s.noter_activite(t0);
    assert_eq!(
        s.reste_avant_reverrouillage(t0),
        Some(Duration::from_secs(15 * 60))
    );
    s.reverrouillage_minutes = 0;
    s.enregistrer_notes_si_du(&m, t0 + Duration::from_secs(3600), None);
    assert!(s.coffre_ouvert(), "jamais");
    assert_eq!(s.reste_avant_reverrouillage(t0), None);
    s.reverrouillage_minutes = 1;
    s.enregistrer_notes_si_du(&m, t0 + Duration::from_secs(30), None);
    assert!(s.coffre_ouvert(), "pas encore");
    s.enregistrer_notes_si_du(&m, t0 + Duration::from_secs(61), None);
    attendre(&mut s, &m);
    assert!(!s.coffre_ouvert());
    assert!(verrouille(&s));
}

/// Liste ▾ (FR-030, FR-042) : la recherche FR-012 porte sur toutes les notes rapides ; une note
/// protégée fermée n'est trouvée que par son titre, son contenu seulement une fois déverrouillée.
#[test]
fn recherche_de_la_liste_dans_toutes_les_notes_rapides() {
    let (_d, m) = magasin("recherche");
    let t = Trousseau::nouveau();
    let ops = Operations::new(&m, &t);
    let libre = ops.creer_note_rapide("Courses").unwrap();
    ops.enregistrer_note_rapide(
        &libre,
        note36_core::rapide::blocs_depuis_texte("Courses\nacheter du pain"),
        &note36_core::rapide::VersionRapide::de(&item(&m, &libre), &t).unwrap(),
        false,
    )
    .unwrap();
    let protegee = note_protegee(&m, "Coffre perso", false);
    let t2 = Trousseau::nouveau();
    Operations::new(&m, &t2).ouvrir(&protegee, MOT_DE_PASSE).unwrap();
    Operations::new(&m, &t2)
        .enregistrer_note_rapide(
            &protegee,
            note36_core::rapide::blocs_depuis_texte("Coffre perso\ncode du portail"),
            &note36_core::rapide::VersionRapide::de(&item(&m, &protegee), &t2).unwrap(),
            false,
        )
        .unwrap();
    let mut s = SessionRapide::ouvrir(&m, || {}).unwrap();
    let chercher = |s: &mut SessionRapide, requete: &str| {
        s.barre.recherche = requete.to_owned();
        s.rafraichir(&m);
        s.barre.resultats.clone().unwrap_or_default()
    };
    assert_eq!(chercher(&mut s, "pain"), std::slice::from_ref(&libre));
    assert_eq!(
        chercher(&mut s, "coffre"),
        std::slice::from_ref(&protegee),
        "par son titre"
    );
    assert!(
        chercher(&mut s, "portail").is_empty(),
        "contenu protégé fermé : jamais trouvé"
    );
    s.ouvrir_note(&m, &protegee);
    s.deverrouiller(&m, &protegee, Zeroizing::new(MOT_DE_PASSE.to_owned()));
    attendre(&mut s, &m);
    assert_eq!(
        chercher(&mut s, "portail"),
        std::slice::from_ref(&protegee),
        "une fois ouverte"
    );
}

/// D-048 : le coffre se referme alors que du texte de la note n'est pas écrit : le formulaire de
/// déverrouillage recouvre l'onglet (rien du texte n'est peint), le texte reste en mémoire et
/// s'écrit chiffré au déverrouillage.
#[test]
fn reverrouillee_avec_texte_non_ecrit_recouverte() {
    let (d, m) = magasin("d048");
    let id = note_protegee(&m, "Coffre perso", false);
    let t = Arc::new(Trousseau::nouveau());
    let mut s = SessionRapide::ouvrir_avec(&m, Arc::clone(&t), || {}).unwrap();
    s.ouvrir_note(&m, &id);
    Operations::new(&m, &t).ouvrir(&id, MOT_DE_PASSE).unwrap();
    s.recharger_deverrouillees(&m);
    assert!(!verrouille(&s));
    let edition = &mut s.onglets.actif_mut().unwrap().contenu.redaction.edition;
    edition.fin(false, true);
    edition.inserer("\nphrase-en-attente");
    // Le coffre se referme avant toute écriture (inactivité, autre mode…).
    t.fermer(&id);
    let ctx = egui::Context::default();
    let theme = crate::theme::Prereglage::Sombre.theme(crate::mode::Mode::Rapide);
    let peint = |s: &mut SessionRapide| {
        let sortie = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| s.afficher_contenu(ui, &m, &theme));
        });
        format!("{:?}", sortie.shapes)
    };
    let textes = peint(&mut s);
    assert!(!textes.contains("phrase-en-attente"), "texte recouvert");
    assert!(textes.contains("mot de passe"), "formulaire de déverrouillage");
    assert!(s.en_attente(), "le texte attend en mémoire");
    // Déverrouillage : le texte s'écrit, chiffré.
    Operations::new(&m, &t).ouvrir(&id, MOT_DE_PASSE).unwrap();
    s.recharger_deverrouillees(&m);
    assert!(peint(&mut s).contains("phrase-en-attente"));
    s.tout_enregistrer();
    attendre(&mut s, &m);
    assert!(!s.en_attente());
    let disque = std::fs::read_to_string(d.0.join("36note.json")).unwrap();
    assert!(!disque.contains("phrase-en-attente"), "jamais en clair");
    let blocs = t.blocs_de(&item(&m, &id)).unwrap();
    assert!(blocs.iter().any(|b| b.text == "phrase-en-attente"));
}

/// Ouvre une note protégée et y tape une ligne, pas encore écrite.
fn note_ouverte_avec_texte(m: &Arc<Magasin>, id: &str) -> (Arc<Trousseau>, SessionRapide) {
    let t = Arc::new(Trousseau::nouveau());
    let mut s = SessionRapide::ouvrir_avec(m, Arc::clone(&t), || {}).unwrap();
    s.ouvrir_note(m, id);
    Operations::new(m, &t).ouvrir(id, MOT_DE_PASSE).unwrap();
    s.recharger_deverrouillees(m);
    let edition = &mut s.onglets.actif_mut().unwrap().contenu.redaction.edition;
    edition.fin(false, true);
    edition.inserer("\nphrase-en-attente");
    (t, s)
}

/// Tout le texte peint par l'onglet actif.
fn peindre(s: &mut SessionRapide, m: &Magasin) -> String {
    let ctx = egui::Context::default();
    let theme = crate::theme::Prereglage::Sombre.theme(crate::mode::Mode::Rapide);
    let sortie = ctx.run(egui::RawInput::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| s.afficher_contenu(ui, m, &theme));
    });
    format!("{:?}", sortie.shapes)
}

/// Note protégée supprimée ailleurs pendant la frappe, dossier des notes rapides sans mot de
/// passe : la recréer l'écrirait en clair. Le texte reste dans l'onglet.
#[test]
fn protegee_supprimee_ailleurs_jamais_recreee_en_clair() {
    let (d, m) = magasin("perdue");
    let id = note_protegee(&m, "Coffre perso", false);
    let (_t, mut s) = note_ouverte_avec_texte(&m, &id);
    let (autre, _) = Magasin::ouvrir(Emplacement::dans(&d.0)).unwrap();
    Operations::new(&autre, &Trousseau::nouveau())
        .supprimer(&id, note36_core::corbeille::Origine::Synchro)
        .unwrap();
    s.rafraichir(&m);
    s.enregistrer_notes_si_du(&m, Instant::now(), None);
    attendre(&mut s, &m);
    let disque = std::fs::read_to_string(d.0.join("36note.json")).unwrap();
    assert!(!disque.contains("phrase-en-attente"), "écrit en clair");
    assert!(s.en_attente(), "le texte attend dans l'onglet");
    assert!(peindre(&mut s, &m).contains("phrase-en-attente"));
}

/// Notes devenues illisibles (clé USB retirée) : la note reverrouillée est recouverte quand même.
#[test]
fn reverrouillee_notes_illisibles_recouverte() {
    let (d, m) = magasin("illisible");
    let id = note_protegee(&m, "Coffre perso", false);
    let (t, mut s) = note_ouverte_avec_texte(&m, &id);
    assert!(peindre(&mut s, &m).contains("phrase-en-attente"));
    for nom in ["36note.json", "36note.json.bak"] {
        std::fs::write(d.0.join(nom), "{").unwrap();
    }
    assert!(m.lire().is_err());
    assert!(
        peindre(&mut s, &m).contains("phrase-en-attente"),
        "coffre encore ouvert"
    );
    t.fermer(&id);
    let textes = peindre(&mut s, &m);
    assert!(!textes.contains("phrase-en-attente"), "texte encore lisible");
    assert!(textes.contains("mot de passe"), "formulaire de déverrouillage");
}

/// Le geste qui réveille le PC après une longue absence ne compte pas comme une activité : le
/// délai était déjà dépassé, les coffres se referment.
#[test]
fn le_geste_du_reveil_n_annule_pas_le_reverrouillage() {
    let (_d, m) = magasin("reveil");
    let id = note_protegee(&m, "Coffre", false);
    let mut s = SessionRapide::ouvrir(&m, || {}).unwrap();
    s.ouvrir_note(&m, &id);
    s.deverrouiller(&m, &id, Zeroizing::new(MOT_DE_PASSE.to_owned()));
    attendre(&mut s, &m);
    assert!(s.coffre_ouvert());
    s.reverrouillage_minutes = 1;
    let t0 = Instant::now();
    s.noter_activite(t0);
    s.noter_activite(t0 + Duration::from_secs(30));
    let reveil = t0 + Duration::from_secs(3600);
    s.noter_activite(reveil);
    s.enregistrer_notes_si_du(&m, reveil, None);
    attendre(&mut s, &m);
    assert!(!s.coffre_ouvert(), "encore ouvert après une heure d'absence");
}

/// Mot de passe changé sur un autre appareil : la clé gardée ouverte n'ouvre plus rien. La note se
/// referme dès que l'écran relit la base, pas à la première écriture refusée.
#[test]
fn mot_de_passe_change_ailleurs_la_note_se_referme() {
    let (_d, m) = magasin("change-ailleurs");
    let id = note_protegee(&m, "Banque", false);
    let mut s = SessionRapide::ouvrir(&m, || {}).unwrap();
    s.ouvrir_note(&m, &id);
    assert!(s.deverrouiller(&m, &id, Zeroizing::new(MOT_DE_PASSE.to_owned())));
    attendre(&mut s, &m);
    assert!(s.coffre_ouvert());
    s.rafraichir(&m);
    assert!(s.coffre_ouvert(), "rien n'a changé");

    Operations::new(&m, &Trousseau::nouveau())
        .changer_mot_de_passe(&id, MOT_DE_PASSE, "autre-mot-de-passe")
        .unwrap();
    s.rafraichir(&m);
    assert!(!s.coffre_ouvert(), "encore ouverte avec l'ancienne clé");
    assert!(verrouille(&s));
}

/// Note protégée supprimée ailleurs, son texte pas écrit : une fois le coffre refermé, le texte est
/// recouvert ; le bandeau et « Abandonner ce texte » restent. Restaurée de la corbeille, elle se
/// déverrouille et le texte est écrit.
#[test]
fn protegee_supprimee_ailleurs_recouverte_coffre_referme() {
    let (d, m) = magasin("perdue-recouverte");
    let id = note_protegee(&m, "Coffre perso", false);
    let (_t, mut s) = note_ouverte_avec_texte(&m, &id);
    let ailleurs = Trousseau::nouveau();
    let suppression = Operations::new(&m, &ailleurs)
        .supprimer(&id, note36_core::corbeille::Origine::Synchro)
        .unwrap();
    s.rafraichir(&m);
    s.enregistrer_notes_si_du(&m, Instant::now(), None);
    attendre(&mut s, &m);
    assert!(peindre(&mut s, &m).contains("phrase-en-attente"), "coffre ouvert");
    s.verrouiller(None);
    attendre(&mut s, &m);
    assert!(!s.coffre_ouvert());
    let textes = peindre(&mut s, &m);
    assert!(!textes.contains("phrase-en-attente"), "texte encore lisible");
    assert!(textes.contains("Abandonner ce texte"), "bandeau");
    assert!(s.en_attente(), "rien n'est perdu");

    Operations::new(&m, &ailleurs)
        .restaurer(&suppression.id_entree)
        .unwrap();
    s.rafraichir(&m);
    assert!(peindre(&mut s, &m).contains("Déverrouiller"), "formulaire");
    assert!(s.deverrouiller(&m, &id, Zeroizing::new(MOT_DE_PASSE.to_owned())));
    attendre(&mut s, &m);
    assert!(peindre(&mut s, &m).contains("phrase-en-attente"));
    s.tout_enregistrer();
    attendre(&mut s, &m);
    assert!(!s.en_attente());
    let disque = std::fs::read_to_string(d.0.join("36note.json")).unwrap();
    assert!(!disque.contains("phrase-en-attente"), "écrit chiffré");
}

/// La même, protégée par le mot de passe du dossier des notes rapides : le formulaire de ce coffre
/// est proposé, et le texte est écrit une fois le coffre rouvert.
#[test]
fn supprimee_ailleurs_dans_un_dossier_protege_recouverte() {
    let (_d, m) = magasin("perdue-dossier");
    let t = Trousseau::nouveau();
    let ops = Operations::new(&m, &t);
    let id = ops.creer_note_rapide("Codes").unwrap();
    let dossier = ops.dossier_rapide().unwrap();
    ops.proteger(&dossier, MOT_DE_PASSE, false).unwrap();
    let mut s = SessionRapide::ouvrir(&m, || {}).unwrap();
    s.ouvrir_note(&m, &id);
    assert!(s.deverrouiller(&m, &id, Zeroizing::new(MOT_DE_PASSE.to_owned())));
    attendre(&mut s, &m);
    let edition = &mut s.onglets.actif_mut().unwrap().contenu.redaction.edition;
    edition.fin(false, true);
    edition.inserer("\nphrase-en-attente");
    // Refermé avant que le texte soit écrit, note supprimée au même moment.
    s.trousseau.tout_fermer();
    ops.supprimer(&id, note36_core::corbeille::Origine::Synchro)
        .unwrap();
    s.rafraichir(&m);
    s.enregistrer_notes_si_du(&m, Instant::now(), None);
    attendre(&mut s, &m);
    let textes = peindre(&mut s, &m);
    assert!(!textes.contains("phrase-en-attente"), "texte encore lisible");
    assert!(textes.contains("Déverrouiller"), "formulaire du dossier");
    assert!(s.deverrouiller(&m, &dossier, Zeroizing::new(MOT_DE_PASSE.to_owned())));
    attendre(&mut s, &m);
    s.tout_enregistrer();
    attendre(&mut s, &m);
    assert!(peindre(&mut s, &m).contains("phrase-en-attente"));
    assert!(!s.en_attente(), "écrit une fois le coffre rouvert");
}

/// Note modifiée puis laissée en arrière-plan, protégée ensuite : quand son contenu est remplacé,
/// son ancien texte ne reste pas dans la mémoire d'egui.
#[test]
fn protegee_en_arriere_plan_son_historique_est_oublie() {
    for par_le_dossier in [true, false] {
        let (_d, m) = magasin(&format!("arriere-plan-{par_le_dossier}"));
        let t = Trousseau::nouveau();
        let ops = Operations::new(&m, &t);
        let id = ops.creer_note_rapide("Codes").unwrap();
        let libre = ops.creer_note_rapide("Libre").unwrap();
        let mut s = SessionRapide::ouvrir(&m, || {}).unwrap();
        let ctx = egui::Context::default();
        let theme = crate::theme::Prereglage::Sombre.theme(crate::mode::Mode::Rapide);
        let afficher = |s: &mut SessionRapide| {
            let _ = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| s.afficher_contenu(ui, &m, &theme));
            });
        };
        s.ouvrir_note(&m, &id);
        afficher(&mut s);
        let edition = &mut s.onglets.actif_mut().unwrap().contenu.redaction.edition;
        edition.fin(false, true);
        edition.inserer("\nportail 4821");
        afficher(&mut s);
        s.tout_enregistrer();
        attendre(&mut s, &m);
        s.ouvrir_note(&m, &libre);
        afficher(&mut s);
        if par_le_dossier {
            // Depuis cette fenêtre : le dossier des notes rapides reçoit un mot de passe.
            let dossier = s.dossier.clone();
            s.demander_coffre(&m, crate::onglets::coffre::Genre::Proteger, &dossier);
            s.coffre.saisir("", MOT_DE_PASSE, MOT_DE_PASSE);
            let operation = s.coffre.valider(None).unwrap();
            s.envoyer_coffre(operation);
            attendre(&mut s, &m);
        } else {
            // Sur le téléphone : la note revient protégée par la synchronisation.
            ops.proteger(&id, MOT_DE_PASSE, false).unwrap();
            m.modifier(|base| {
                base.iter_mut().find(|i| i.id == id).unwrap().updated_at += 1000;
                Ok::<_, ErreurMagasin>(())
            })
            .unwrap();
            s.rafraichir(&m);
        }
        let i = s.onglets.position(&id).unwrap();
        assert!(s.onglets.tous()[i].protege);
        assert_eq!(s.onglets.tous()[i].contenu.verrouille, !par_le_dossier);
        assert!(
            !crate::redaction::historique_garde(&ctx, &id),
            "ancien texte gardé en clair (dossier : {par_le_dossier})"
        );
    }
}
