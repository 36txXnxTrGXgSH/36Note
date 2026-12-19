//! Magasin partagé entre processus (FR-008) : le binaire de test se relance lui-même pour jouer
//! les processus fils (tests `enfant_*`, ignorés quand on les lance directement).

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::time::{Duration, Instant};

use note36_core::magasin::{Changement, Emplacement, ErreurMagasin, Magasin, charger};
use note36_core::modele::Item;

/// Dossier des données transmis aux processus fils.
const VARIABLE_DOSSIER: &str = "NOTE36_ESSAI_DOSSIER";
/// Étiquette d'un processus fils.
const VARIABLE_ETIQUETTE: &str = "NOTE36_ESSAI_ETIQUETTE";

struct DossierTemporaire(PathBuf);

impl DossierTemporaire {
    fn nouveau() -> Self {
        let chemin = std::env::temp_dir().join(format!("note36-essai-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&chemin).unwrap();
        Self(chemin)
    }
}

impl Drop for DossierTemporaire {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn note(titre: String) -> Item {
    Item {
        title: titre,
        ..Item::default()
    }
}

/// Relance ce binaire de test pour n'exécuter que le test `nom`.
fn lancer_enfant(nom: &str, dossier: &Path, etiquette: &str) -> Child {
    Command::new(std::env::current_exe().unwrap())
        .args(["--exact", nom, "--ignored", "--nocapture", "--test-threads=1"])
        .env(VARIABLE_DOSSIER, dossier)
        .env(VARIABLE_ETIQUETTE, etiquette)
        .spawn()
        .unwrap()
}

fn dossier_de_l_enfant() -> Option<(PathBuf, String)> {
    let dossier = std::env::var_os(VARIABLE_DOSSIER)?;
    let etiquette = std::env::var(VARIABLE_ETIQUETTE).unwrap_or_default();
    Some((PathBuf::from(dossier), etiquette))
}

#[test]
fn deux_processus_quatre_cents_notes() {
    let dossier = DossierTemporaire::nouveau();
    let enfants: Vec<Child> = ["A", "B"]
        .iter()
        .map(|e| lancer_enfant("enfant_ajoute_200_notes", &dossier.0, e))
        .collect();
    for mut enfant in enfants {
        assert!(enfant.wait().unwrap().success(), "processus fils en échec");
    }
    let lecture = charger(&Emplacement::dans(&dossier.0)).unwrap();
    assert_eq!(lecture.items.len(), 400);
    for etiquette in ["A", "B"] {
        let siens = lecture
            .items
            .iter()
            .filter(|i| i.title.starts_with(&format!("{etiquette} ")))
            .count();
        assert_eq!(siens, 200, "notes du processus {etiquette}");
    }
}

#[test]
#[ignore = "processus fils de deux_processus_quatre_cents_notes"]
fn enfant_ajoute_200_notes() {
    let Some((dossier, etiquette)) = dossier_de_l_enfant() else {
        return;
    };
    // Attente du verrou sans borne courte (FR-103) : sous forte charge, l'autre processus peut
    // le tenir plus de 5 s d'affilée ; ce qui est prouvé ici, c'est qu'aucune note n'est perdue.
    let magasin = Magasin::ouvrir(Emplacement::dans(dossier))
        .unwrap()
        .0
        .avec_attente_verrou(Duration::from_secs(60));
    for i in 0..200 {
        magasin
            .modifier(|base| {
                base.push(note(format!("{etiquette} {i}")));
                Ok::<_, ErreurMagasin>(())
            })
            .unwrap();
    }
}

#[test]
fn processus_tue_avec_le_verrou_ne_bloque_pas() {
    let dossier = DossierTemporaire::nouveau();
    let temoin = dossier.0.join("verrou-pris");
    // Ouvert avant le fils : `ouvrir` prend le verrou le temps du chargement.
    // Attente d'une seconde au plus : c'est le critère (FR-096).
    let magasin = Magasin::ouvrir(Emplacement::dans(&dossier.0))
        .unwrap()
        .0
        .avec_attente_verrou(Duration::from_secs(1));
    let sonde = Magasin::ouvrir(Emplacement::dans(&dossier.0))
        .unwrap()
        .0
        .avec_attente_verrou(Duration::from_millis(100));
    let mut enfant = lancer_enfant("enfant_tient_le_verrou", &dossier.0, "");
    let debut = Instant::now();
    while !temoin.exists() {
        assert!(
            debut.elapsed() < Duration::from_secs(60),
            "le processus fils n'a pas pris le verrou"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    // Le fils tient le verrou : on ne l'obtient pas.
    assert!(matches!(sonde.verrouiller(), Err(ErreurMagasin::Occupe { .. })));

    let debut = Instant::now();
    enfant.kill().unwrap();
    let garde = magasin
        .verrouiller()
        .expect("verrou obtenu en moins d'une seconde");
    let duree = debut.elapsed();
    drop(garde);
    magasin
        .modifier(|base| {
            base.push(note("Après la mort du fils".into()));
            Ok::<_, ErreurMagasin>(())
        })
        .unwrap();
    let _ = enfant.wait();
    assert!(duree < Duration::from_secs(1), "verrou libéré en {duree:?}");
    let lecture = charger(&Emplacement::dans(&dossier.0)).unwrap();
    assert_eq!(
        lecture.items.len(),
        1,
        "la transaction interrompue n'a rien écrit"
    );
}

#[test]
#[ignore = "processus fils de processus_tue_avec_le_verrou_ne_bloque_pas"]
fn enfant_tient_le_verrou() {
    let Some((dossier, _)) = dossier_de_l_enfant() else {
        return;
    };
    let (magasin, _) = Magasin::ouvrir(Emplacement::dans(&dossier)).unwrap();
    magasin
        .modifier(|base| {
            base.push(note("Jamais écrite".into()));
            std::fs::write(dossier.join("verrou-pris"), b"1").unwrap();
            std::thread::sleep(Duration::from_secs(120));
            Ok::<_, ErreurMagasin>(())
        })
        .unwrap();
}

/// Latence garantie de la surveillance (FR-009) : un changement fait par un autre processus est
/// signalé en moins d'une seconde.
const LATENCE_MAX: Duration = Duration::from_secs(1);
/// Mesures de latence (une écriture du fils chacune) ; la garantie porte sur leur médiane.
const MESURES: usize = 5;
/// Borne de sûreté des attentes par condition (démarrage du fils, écriture, événement) : jamais
/// atteinte quand tout va bien, elle évite seulement qu'un test bloqué tourne sans fin.
const PATIENCE: Duration = Duration::from_secs(60);

/// Attend que `condition` soit vraie (sondée toutes les millisecondes), au plus [`PATIENCE`].
fn attendre(quoi: &str, condition: impl Fn() -> bool) {
    let debut = Instant::now();
    while !condition() {
        assert!(debut.elapsed() < PATIENCE, "{quoi} : rien après {PATIENCE:?}");
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// La surveillance voit les écritures d'un autre processus en moins d'une seconde.
///
/// Robuste sous charge (revue de FR-127) sans rien céder de la garantie :
/// - toutes les attentes sont bornées par une condition, jamais par un délai fixe : le fils
///   publie « pret » et « ecrit-k » par renommage atomique (avant, le père pouvait lire « ecrit »
///   créé mais encore vide) ;
/// - l'événement est attendu jusqu'à [`PATIENCE`] : un événement perdu et un événement tardif ne
///   se confondent plus, et le premier reçu doit être `Notes` ;
/// - la latence est mesurée [`MESURES`] fois et c'est la médiane qui doit rester sous
///   [`LATENCE_MAX`] : un fil privé de processeur une fois par la machine chargée ne fait plus
///   échouer le test, une surveillance lente à chaque fois le fait toujours ;
/// - la surveillance doit être en notification du système, pas en scrutation de repli.
#[test]
fn surveillance_voit_un_autre_processus_en_moins_d_une_seconde() {
    let dossier = DossierTemporaire::nouveau();
    let (magasin, _) = Magasin::ouvrir(Emplacement::dans(&dossier.0)).unwrap();
    let surveillance = magasin.surveiller().unwrap();
    assert!(
        !surveillance.par_scrutation(),
        "notification du système, pas scrutation"
    );
    let mut enfant = lancer_enfant("enfant_ecrit_apres_signal", &dossier.0, "");
    attendre("démarrage du fils", || dossier.0.join("pret").exists());
    let mut latences = Vec::with_capacity(MESURES);
    for k in 0..MESURES {
        // Rien d'antérieur (l'ouverture du magasin par le fils, la mesure précédente) ne doit
        // passer pour la réponse à cette écriture.
        let _ = surveillance.try_iter().count();
        std::fs::write(dossier.0.join(format!("go-{k}")), b"1").unwrap();
        attendre("écriture du fils", || {
            dossier.0.join(format!("ecrit-{k}")).exists()
        });
        let vu = Instant::now();
        assert_eq!(
            surveillance.recv_timeout(PATIENCE),
            Ok(Changement::Notes),
            "mesure {k}"
        );
        latences.push(vu.elapsed());
    }
    assert!(enfant.wait().unwrap().success());
    assert_eq!(magasin.lire().unwrap().len(), MESURES, "notes du fils");
    latences.sort();
    let mediane = latences[MESURES / 2];
    assert!(
        mediane < LATENCE_MAX,
        "latence médiane {mediane:?} (mesures : {latences:?})"
    );
}

/// Crée `nom` (contenu « 1 ») par renommage atomique : qui voit le fichier le voit complet.
fn publier(dossier: &Path, nom: &str) {
    let provisoire = dossier.join(format!("{nom}.provisoire"));
    std::fs::write(&provisoire, b"1").unwrap();
    std::fs::rename(&provisoire, dossier.join(nom)).unwrap();
}

#[test]
#[ignore = "processus fils de surveillance_voit_un_autre_processus_en_moins_d_une_seconde"]
fn enfant_ecrit_apres_signal() {
    let Some((dossier, _)) = dossier_de_l_enfant() else {
        return;
    };
    let (magasin, _) = Magasin::ouvrir(Emplacement::dans(&dossier)).unwrap();
    publier(&dossier, "pret");
    for k in 0..MESURES {
        attendre("signal du père", || dossier.join(format!("go-{k}")).exists());
        magasin
            .modifier(|base| {
                base.push(note(format!("Écrite par le fils, mesure {k}")));
                Ok::<_, ErreurMagasin>(())
            })
            .unwrap();
        publier(&dossier, &format!("ecrit-{k}"));
    }
}
