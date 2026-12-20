//! Tests de « Dossier des notes… » (FR-124). Dossiers temporaires ; `APPDATA` simulé par
//! les valeurs passées à `Demarrage`, jamais par la vraie variable.

use std::fs;
use std::time::{Duration, Instant};

use note36_core::magasin::{FICHIER_REPERE, exclusivite};

use super::*;
use crate::mode::Mode;
use crate::theme::Prereglage;

struct Banc {
    racine: PathBuf,
}

impl Banc {
    fn nouveau(nom: &str) -> Self {
        let racine = std::env::temp_dir().join(format!("36note-fr124-{nom}-{}", uuid_court()));
        fs::create_dir_all(racine.join("AppData")).unwrap();
        Self { racine }
    }

    fn appdata(&self) -> PathBuf {
        self.racine.join("AppData")
    }

    fn defaut(&self) -> PathBuf {
        self.appdata().join("36Note")
    }

    fn demarrage(&self, origine: Origine) -> Demarrage {
        Demarrage {
            origine: Some(origine),
            defaut: Some(self.defaut()),
            variables: (None, Some(self.appdata().into_os_string())),
            ..Demarrage::default()
        }
    }
}

impl Drop for Banc {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.racine);
    }
}

fn uuid_court() -> String {
    format!(
        "{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    )
}

/// Images successives jusqu'à ce que `fini` dise oui (au plus 20 s).
fn images_jusqu_a(
    dossier: &mut DossierNotes,
    magasin: Option<&Arc<Magasin>>,
    ecritures: (bool, bool),
    mut fini: impl FnMut(&DossierNotes, Demandes) -> bool,
) -> Demandes {
    let ctx = egui::Context::default();
    let theme = Prereglage::Sombre.theme(Mode::Complete);
    let debut = Instant::now();
    loop {
        let mut demandes = Demandes::default();
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            demandes = dossier.afficher(ctx, &theme, magasin, ecritures);
        });
        if fini(dossier, demandes) {
            return demandes;
        }
        assert!(debut.elapsed() < Duration::from_secs(20), "trop long");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn bilan_transmis_par_la_variable() {
    let bilan = Bilan {
        effectif: true,
        nouveau: PathBuf::from(r"E:\Notes inventées"),
        ancien_garde: Some(PathBuf::from(r"C:\Essai\36Note.ancien-2026-12-19")),
        remarque: None,
    };
    let texte = serde_json::to_string(&bilan).unwrap();
    assert_eq!(Bilan::depuis_variable(Some(&texte)), Some(bilan.clone()));
    assert_eq!(Bilan::depuis_variable(None), None);
    assert_eq!(Bilan::depuis_variable(Some("illisible")), None);
    // Au lancement suivant, le bilan est montré.
    let dossier = DossierNotes::new(
        Demarrage {
            bilan: Some(bilan.clone()),
            ..Demarrage::default()
        },
        Suite::default(),
    );
    assert_eq!(dossier.avis, Some(Avis::Bilan(bilan)));
}

#[test]
fn deplacer_depuis_le_dossier_par_defaut_puis_redemarrer() {
    let banc = Banc::nouveau("deplacer");
    let suite = Suite::default();
    let mut dossier = DossierNotes::new(banc.demarrage(Origine::ParDefaut), suite.clone());
    let magasin = Arc::new(
        dossier
            .ouvrir_magasin(Some(Emplacement::dans(banc.defaut())))
            .unwrap(),
    );
    fs::write(banc.defaut().join("36note.json"), br#"{"items":[]}"#).unwrap();
    let nouveau = banc.racine.join("E-notes");
    fs::create_dir_all(&nouveau).unwrap();

    dossier.ouvrir();
    dossier.analyser(nouveau.clone());
    assert!(matches!(
        &dossier.etat,
        Etat::Analyse { resultat: Ok(Choix::Deplacer(d)), .. } if *d == nouveau
    ));
    dossier.confirmer();
    assert!(dossier.occupe());
    // Une écriture attend : on demande de l'envoyer et l'on patiente.
    let demandes = images_jusqu_a(&mut dossier, Some(&magasin), (true, false), |_, _| true);
    assert!(demandes.enregistrer && matches!(dossier.etat, Etat::Attente { .. }));
    // Tout est écrit : copie, puis redémarrage demandé.
    let demandes = images_jusqu_a(&mut dossier, Some(&magasin), (false, false), |_, d| d.fermer);
    assert!(demandes.fermer && matches!(dossier.etat, Etat::Redemarrage));
    assert!(dossier.occupe());
    assert!(nouveau.join("36note.json").is_file());

    // Fermeture : le magasin est relâché, puis `main` achève et relance.
    drop(magasin);
    drop(dossier);
    let bilan = terminer(&suite).expect("relance demandée").expect("bilan");
    assert!(bilan.effectif, "{bilan:?}");
    assert_eq!(bilan.nouveau, nouveau);
    let garde = bilan.ancien_garde.unwrap();
    assert!(garde.join("36note.json").is_file(), "ancien dossier gardé");
    let r = Emplacement::resoudre(None, Some(banc.appdata().into_os_string())).unwrap();
    assert_eq!(r.emplacement.racine(), nouveau);
    assert_eq!(terminer(&suite), None, "une seule fois");
}

#[test]
fn autre_processus_present_echec_sans_rien_changer() {
    let banc = Banc::nouveau("occupe");
    let mut dossier = DossierNotes::new(banc.demarrage(Origine::ParDefaut), Suite::default());
    let magasin = Arc::new(
        dossier
            .ouvrir_magasin(Some(Emplacement::dans(banc.defaut())))
            .unwrap(),
    );
    let autre = Presence::annoncer(magasin.emplacement()).unwrap();
    let nouveau = banc.racine.join("E-notes");
    fs::create_dir_all(&nouveau).unwrap();
    dossier.ouvrir();
    dossier.analyser(nouveau.clone());
    dossier.confirmer();
    images_jusqu_a(&mut dossier, Some(&magasin), (false, false), |d, _| {
        matches!(d.etat, Etat::Echec(_))
    });
    let Etat::Echec(message) = &dossier.etat else {
        unreachable!()
    };
    assert!(message.contains("connecteur IA"), "{message}");
    assert!(dossier.presence.is_some(), "présence reprise");
    assert!(!banc.defaut().join(FICHIER_REPERE).exists());
    assert!(fs::read_dir(&nouveau).unwrap().next().is_none());
    drop(autre);
}

#[test]
fn ecritures_bloquees_echec() {
    let banc = Banc::nouveau("bloquees");
    let mut dossier = DossierNotes::new(banc.demarrage(Origine::ParDefaut), Suite::default());
    let magasin = Arc::new(
        dossier
            .ouvrir_magasin(Some(Emplacement::dans(banc.defaut())))
            .unwrap(),
    );
    let nouveau = banc.racine.join("E-notes");
    fs::create_dir_all(&nouveau).unwrap();
    dossier.ouvrir();
    dossier.analyser(nouveau);
    dossier.confirmer();
    images_jusqu_a(&mut dossier, Some(&magasin), (true, true), |d, _| {
        matches!(d.etat, Etat::Echec(_))
    });
    assert!(!dossier.occupe());
}

#[test]
fn dossier_impose_par_la_variable() {
    let banc = Banc::nouveau("variable");
    let mut dossier = DossierNotes::new(banc.demarrage(Origine::Variable), Suite::default());
    let essai = banc.racine.join("essai");
    dossier.ouvrir_magasin(Some(Emplacement::dans(&essai))).unwrap();
    dossier.analyser(banc.racine.clone());
    assert!(matches!(
        &dossier.etat,
        Etat::Analyse { resultat: Err(r), .. } if r.contains("NOTE36_DONNEES")
    ));
    dossier.confirmer();
    assert!(!dossier.occupe(), "rien ne démarre");
}

#[test]
fn alerte_et_changement_en_cours_au_lancement() {
    let banc = Banc::nouveau("alerte");
    let alerte = Alerte::DossierIntrouvable {
        dossier: banc.racine.join("Disque-debranche"),
    };
    let mut demarrage = banc.demarrage(Origine::ParDefaut);
    demarrage.alerte = Some(alerte.clone());
    let dossier = DossierNotes::new(demarrage, Suite::default());
    assert_eq!(dossier.avis, Some(Avis::Alerte(alerte)));

    // Un autre 36Note tient l'exclusivité : rien n'est ouvert, la fenêtre l'explique.
    fs::create_dir_all(banc.defaut()).unwrap();
    let tenue = exclusivite(&Emplacement::dans(banc.defaut())).unwrap().unwrap();
    let mut dossier = DossierNotes::new(banc.demarrage(Origine::ParDefaut), Suite::default());
    assert!(
        dossier
            .ouvrir_magasin(Some(Emplacement::dans(banc.defaut())))
            .is_none()
    );
    assert_eq!(dossier.avis, Some(Avis::ChangementEnCours));
    drop(tenue);
}

/// Redémarrage : le même exécutable, les mêmes arguments (`--rapide`), le bilan en variable.
#[test]
fn relance_avec_les_memes_arguments() {
    let exe = PathBuf::from(r"C:\Programmes inventés\36note.exe");
    let bilan = Bilan {
        effectif: true,
        nouveau: PathBuf::from(r"E:\Notes"),
        ancien_garde: None,
        remarque: None,
    };
    let commande = commande_de_relance(exe.clone(), [OsString::from("--rapide")], Some(&bilan));
    assert_eq!(commande.get_program(), exe.as_os_str());
    assert_eq!(commande.get_args().collect::<Vec<_>>(), ["--rapide"]);
    let variable = commande
        .get_envs()
        .find(|(nom, _)| *nom == VARIABLE_BILAN)
        .and_then(|(_, v)| v)
        .unwrap();
    assert_eq!(Bilan::depuis_variable(variable.to_str()), Some(bilan));
    // Sans bilan (« Réessayer ») : la variable n'est pas transmise.
    let commande = commande_de_relance(exe, Vec::<OsString>::new(), None);
    assert_eq!(commande.get_args().count(), 0);
    assert!(
        commande
            .get_envs()
            .any(|(nom, valeur)| nom == VARIABLE_BILAN && valeur.is_none())
    );
}

#[test]
fn majuscule_des_messages() {
    assert_eq!(majuscule("le dossier"), "Le dossier");
    assert_eq!(majuscule("été"), "Été");
    assert_eq!(majuscule(""), "");
}

/// Revue FR-124 : pendant un changement fait par un autre 36Note (exclusivité **et** verrou
/// d'écriture tenus, comme `preparer`), un nouveau processus le dit tout de suite au lieu
/// d'attendre le verrou 5 s puis de s'ouvrir sans données ni explication.
#[test]
fn deuxieme_fenetre_pendant_un_changement_reel() {
    let banc = Banc::nouveau("deux-fenetres");
    fs::create_dir_all(banc.defaut()).unwrap();
    let (magasin, _) = Magasin::ouvrir(Emplacement::dans(banc.defaut())).unwrap();
    let tenue = exclusivite(magasin.emplacement()).unwrap().unwrap();
    let garde = magasin.verrouiller().unwrap();
    let mut dossier = DossierNotes::new(banc.demarrage(Origine::ParDefaut), Suite::default());
    let debut = Instant::now();
    assert!(
        dossier
            .ouvrir_magasin(Some(Emplacement::dans(banc.defaut())))
            .is_none()
    );
    assert_eq!(dossier.avis, Some(Avis::ChangementEnCours));
    assert!(debut.elapsed() < Duration::from_secs(2), "{:?}", debut.elapsed());
    drop(garde);
    drop(tenue);
    // Changement fini (ou abandonné) : la fenêtre s'ouvre normalement, présence annoncée.
    let mut dossier = DossierNotes::new(banc.demarrage(Origine::ParDefaut), Suite::default());
    assert!(
        dossier
            .ouvrir_magasin(Some(Emplacement::dans(banc.defaut())))
            .is_some()
    );
    assert!(dossier.presence.is_some());
    assert!(exclusivite(magasin.emplacement()).unwrap().is_none());
}

/// Revue FR-124 : repère vers un disque débranché, 36Note replié sur le dossier par défaut ;
/// « Revenir au dossier par défaut » oublie le repère (c'était refusé : « déjà le dossier des
/// notes »), sans rien copier ni créer à la place du dossier introuvable.
#[test]
fn revenir_au_defaut_depuis_l_alerte_oublie_le_repere() {
    let banc = Banc::nouveau("oubli");
    let absent = banc.racine.join("Disque-debranche").join("Notes");
    note36_core::magasin::ecrire_repere(&banc.defaut(), &absent).unwrap();
    let r = Emplacement::resoudre(None, Some(banc.appdata().into_os_string())).unwrap();
    assert!(matches!(r.alerte, Some(Alerte::DossierIntrouvable { .. })));
    let suite = Suite::default();
    let mut demarrage = banc.demarrage(Origine::ParDefaut);
    demarrage.alerte = r.alerte.clone();
    let mut dossier = DossierNotes::new(demarrage, suite.clone());
    let magasin = Arc::new(dossier.ouvrir_magasin(Some(r.emplacement)).unwrap());
    dossier.avis = None;
    dossier.ouvrir();
    dossier.analyser(banc.defaut());
    assert!(
        matches!(
            &dossier.etat,
            Etat::Analyse { resultat: Ok(Choix::Utiliser(d)), .. } if *d == banc.defaut()
        ),
        "{:?}",
        match &dossier.etat {
            Etat::Analyse { resultat, .. } => format!("{resultat:?}"),
            _ => String::new(),
        }
    );
    dossier.confirmer();
    images_jusqu_a(&mut dossier, Some(&magasin), (false, false), |_, d| d.fermer);
    drop(magasin);
    drop(dossier);
    let bilan = terminer(&suite).expect("relance").expect("bilan");
    assert!(bilan.effectif && bilan.ancien_garde.is_none(), "{bilan:?}");
    let r = Emplacement::resoudre(None, Some(banc.appdata().into_os_string())).unwrap();
    assert_eq!((r.origine, r.alerte), (Origine::ParDefaut, None));
    assert!(!banc.defaut().join(FICHIER_REPERE).exists());
    assert!(
        !banc.racine.join("Disque-debranche").exists(),
        "rien créé à sa place"
    );
}

// ---- Version portable (FR-131) ----

/// Dossier « clé USB » factice avec l'exécutable portable (jamais lancé ici).
fn cle_usb(banc: &Banc) -> PathBuf {
    let cle = banc.racine.join("Cle-USB");
    fs::create_dir_all(&cle).unwrap();
    cle.join("36Note-Portable-0.1.0.exe")
}

#[test]
fn portable_dossier_a_cote_de_l_exe_sans_repere() {
    let banc = Banc::nouveau("portable");
    // Un repère existe dans le profil : la version portable ne le lit pas.
    fs::create_dir_all(banc.defaut()).unwrap();
    let repere = banc.defaut().join(FICHIER_REPERE);
    fs::write(&repere, br#"{"dossier": "Z:\\ailleurs"}"#).unwrap();
    let exe = cle_usb(&banc);
    let (emplacement, demarrage) = Demarrage::portable(crate::portable::resoudre(None, Some(&exe)));
    let attendu = exe.parent().unwrap().join("36Note-donnees");
    assert_eq!(emplacement.as_ref().map(|e| e.racine()), Some(attendu.as_path()));
    assert_eq!(demarrage.defaut, None);
    assert_eq!(demarrage.variables, (None, None));
    assert_eq!(demarrage.bilan, None);
    assert_eq!(
        demarrage.dossier_interface(emplacement.as_ref()),
        Some(attendu.clone())
    );

    let mut dossier = DossierNotes::new(demarrage, Suite::default());
    assert_eq!(dossier.avis, None);
    let magasin = dossier.ouvrir_magasin(emplacement).unwrap();
    drop(magasin);
    assert_eq!(dossier.actuel.as_deref(), Some(attendu.as_path()));
    // Présence (D-053) dans 36Note-donnees ; le profil n'a pas bougé.
    assert!(attendu.join(note36_core::magasin::FICHIER_PRESENCE).exists());
    assert_eq!(fs::read_dir(banc.defaut()).unwrap().count(), 1);
    assert_eq!(
        fs::read_to_string(&repere).unwrap(),
        r#"{"dossier": "Z:\\ailleurs"}"#
    );
    assert_eq!(dossier.origine(), "version portable");
    assert_eq!(dossier.pied(), crate::portable::CONSEIL);
}

#[test]
fn portable_dossier_des_notes_explique_et_ne_change_rien() {
    let banc = Banc::nouveau("portable-explication");
    let exe = cle_usb(&banc);
    let (emplacement, demarrage) = Demarrage::portable(crate::portable::resoudre(None, Some(&exe)));
    let mut dossier = DossierNotes::new(demarrage, Suite::default());
    let _magasin = dossier.ouvrir_magasin(emplacement).unwrap();
    assert_eq!(
        dossier.changement_possible().err(),
        Some(crate::portable::EXPLICATION)
    );
    assert!(crate::portable::EXPLICATION.starts_with("Version portable"));
    assert!(crate::portable::EXPLICATION.contains("36Note-donnees à côté du programme"));
    dossier.ouvrir();
    // La fenêtre se dessine (explication + « Fermer ») sans rien lancer.
    let ctx = egui::Context::default();
    let theme = Prereglage::Sombre.theme(Mode::Complete);
    for _ in 0..3 {
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            let _ = dossier.afficher(ctx, &theme, None, (false, false));
        });
    }
    assert!(matches!(dossier.etat, Etat::Accueil));
    dossier.analyser(banc.racine.join("ailleurs"));
    assert!(matches!(
        &dossier.etat,
        Etat::Analyse { resultat: Err(r), .. } if r == crate::portable::EXPLICATION
    ));
    dossier.confirmer();
    assert!(!dossier.occupe(), "rien ne démarre");
    assert!(!banc.racine.join("ailleurs").exists());
}

#[test]
fn portable_la_variable_garde_la_priorite() {
    let banc = Banc::nouveau("portable-variable");
    let exe = cle_usb(&banc);
    let essai = banc.racine.join("essai");
    let (emplacement, demarrage) = Demarrage::portable(crate::portable::resoudre(
        Some(essai.clone().into_os_string()),
        Some(&exe),
    ));
    assert_eq!(emplacement.as_ref().map(|e| e.racine()), Some(essai.as_path()));
    assert_eq!(demarrage.origine, Some(Origine::Variable));
    let dossier = DossierNotes::new(demarrage, Suite::default());
    assert_eq!(dossier.origine(), "imposé par la variable NOTE36_DONNEES");
    assert!(!exe.parent().unwrap().join("36Note-donnees").exists());
}

#[test]
fn portable_dossier_en_lecture_seule_avis_et_aucun_magasin() {
    let banc = Banc::nouveau("portable-lecture-seule");
    let exe = cle_usb(&banc);
    let cible = exe.parent().unwrap().join("36Note-donnees");
    fs::write(&cible, b"").unwrap();
    let (emplacement, demarrage) = Demarrage::portable(crate::portable::resoudre(None, Some(&exe)));
    assert!(emplacement.is_none());
    assert_eq!(demarrage.origine, None);
    // L'état des fenêtres reste dirigé vers 36Note-donnees (jamais vers le profil).
    assert_eq!(demarrage.dossier_interface(None), Some(cible.clone()));
    let mut dossier = DossierNotes::new(demarrage, Suite::default());
    assert!(matches!(&dossier.avis, Some(Avis::Portable(m)) if m.contains("pas accessible en écriture")));
    assert!(dossier.ouvrir_magasin(None).is_none());
    // « Continuer sans enregistrer » ferme l'avis ; « Quitter » demande la fermeture.
    let demandes = images_jusqu_a(&mut dossier, None, (false, false), |_, _| true);
    assert!(!demandes.fermer);
    assert!(dossier.avis.is_some());
    // Rien d'autre n'existe à côté de l'exe que le fichier qui bloque.
    assert_eq!(fs::read_dir(exe.parent().unwrap()).unwrap().count(), 1);
}

#[test]
fn version_normale_sans_portable_dossier_interface_inchange() {
    let demarrage = Demarrage::default();
    assert_eq!(demarrage.dossier_interface(None), None);
    let e = Emplacement::dans(r"C:\inventé\36Note");
    assert_eq!(
        demarrage.dossier_interface(Some(&e)),
        Some(PathBuf::from(r"C:\inventé\36Note"))
    );
}
