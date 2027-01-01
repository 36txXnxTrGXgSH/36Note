//! Essais de l'installation dans un profil factice (dossier temporaire, registre en mémoire) ;
//! programmes factices : copies de `PING.EXE` de Windows (un vrai exécutable, pour l'essai
//! « 36Note ouvert ») ; notes inventées dont l'empreinte est vérifiée à chaque étape.

use std::collections::BTreeMap;
use std::process::{Child, Command, Stdio};

use super::*;
use crate::cibles::DossiersDesNotes;
use crate::registre::RegistreMemoire;

struct Banc {
    racine: PathBuf,
    cibles: Cibles,
    registre: RegistreMemoire,
    /// Programmes de la « version 1 » et de la « version 2 ».
    v1: PathBuf,
    v2: PathBuf,
    /// L'installeur (factice) copié en `desinstaller.exe`.
    installeur: PathBuf,
}

fn ping() -> PathBuf {
    let systeme = std::env::var_os("SystemRoot").unwrap();
    Path::new(&systeme).join("System32").join("PING.EXE")
}

impl Banc {
    fn new(nom: &str) -> Self {
        let racine = std::env::temp_dir().join(format!("36note-installation-{nom}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&racine);
        let notes = racine.join("Roaming").join("36Note");
        fs::create_dir_all(notes.join("images")).unwrap();
        fs::write(
            notes.join("36note.json"),
            r#"{"items":[{"id":"note-inventee","title":"Essai"}]}"#,
        )
        .unwrap();
        fs::write(notes.join("images").join("image-inventee.img"), "chiffre-invente").unwrap();
        let v1 = racine.join("v1");
        let v2 = racine.join("v2");
        for v in [&v1, &v2] {
            fs::create_dir_all(v).unwrap();
            fs::copy(ping(), v.join(EXE_APPLICATION)).unwrap();
            fs::copy(ping(), v.join(EXE_CONNECTEUR)).unwrap();
        }
        // Version 2 : un connecteur différent.
        let mut octets = fs::read(v2.join(EXE_CONNECTEUR)).unwrap();
        octets.extend_from_slice(b"v2");
        fs::write(v2.join(EXE_CONNECTEUR), octets).unwrap();
        let installeur = racine.join("36Note-Setup-essai.exe");
        fs::copy(ping(), &installeur).unwrap();
        let cibles = Cibles {
            programmes: racine.join("Local").join("Programs").join("36Note"),
            menu_demarrer: racine.join("Menu Démarrer"),
            bureau: racine.join("Bureau"),
            temporaire: racine.join("Temp"),
            cle_registre: "inutilisée".to_owned(),
            notes: DossiersDesNotes {
                proteges: vec![notes.clone()],
                actuel: notes,
            },
            essai: None,
        };
        Self {
            racine,
            cibles,
            registre: RegistreMemoire::default(),
            v1,
            v2,
            installeur,
        }
    }

    fn notes(&self) -> &Path {
        &self.cibles.notes.actuel
    }

    fn installer(&self, version: &Path, bureau: bool) -> Result<BilanInstallation, ErreurInstallation> {
        self.installer_avec(version, bureau, false)
    }

    fn installer_avec(
        &self,
        version: &Path,
        bureau: bool,
        echec_avant_echange: bool,
    ) -> Result<BilanInstallation, ErreurInstallation> {
        installer(
            &self.cibles,
            &self.registre,
            &Charge::depuis_dossier(version, &self.installeur),
            Options {
                bureau,
                echec_avant_echange,
            },
        )
    }

    fn desinstaller(&self, exe_courant: Option<&Path>) -> Result<BilanDesinstallation, ErreurInstallation> {
        desinstaller(&self.cibles, &self.registre, &self.cibles.programmes, exe_courant)
    }

    fn dest(&self, nom: &str) -> PathBuf {
        self.cibles.programmes.join(nom)
    }

    fn lancer(&self, exe: &Path) -> Child {
        let processus = Command::new(exe)
            .args(["-n", "30", "127.0.0.1"])
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        std::thread::sleep(std::time::Duration::from_millis(300));
        processus
    }
}

impl Drop for Banc {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.racine);
    }
}

/// Empreinte d'un dossier : chemin relatif → octets.
fn empreinte(dossier: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    fn parcourir(base: &Path, dossier: &Path, sortie: &mut BTreeMap<PathBuf, Vec<u8>>) {
        for entree in fs::read_dir(dossier).unwrap() {
            let chemin = entree.unwrap().path();
            if chemin.is_dir() {
                parcourir(base, &chemin, sortie);
            } else {
                let relatif = chemin.strip_prefix(base).unwrap().to_path_buf();
                sortie.insert(relatif, fs::read(&chemin).unwrap());
            }
        }
    }
    let mut sortie = BTreeMap::new();
    parcourir(dossier, dossier, &mut sortie);
    sortie
}

fn arreter(mut processus: Child) {
    let _ = processus.kill();
    let _ = processus.wait();
}

#[test]
fn installation_complete() {
    let b = Banc::new("complete");
    let notes = empreinte(b.notes());
    let bilan = b.installer(&b.v1, true).unwrap();
    assert!(!bilan.mise_a_jour && !bilan.reparee);
    for nom in [
        EXE_APPLICATION,
        EXE_CONNECTEUR,
        LISEZ_MOI,
        EXE_DESINSTALLEUR,
        TEMOIN,
    ] {
        assert!(b.dest(nom).is_file(), "installé : {nom}");
    }
    assert_eq!(
        fs::read(b.dest(EXE_DESINSTALLEUR)).unwrap(),
        fs::read(&b.installeur).unwrap()
    );
    let exe = b.dest(EXE_APPLICATION);
    for dossier in [&b.cibles.menu_demarrer, &b.cibles.bureau] {
        let complet = raccourci::lire(&fs::read(dossier.join("36Note.lnk")).unwrap()).unwrap();
        assert_eq!(complet.cible.as_ref(), Some(&exe));
        assert_eq!(complet.arguments, None);
        assert_eq!(complet.index_icone, 0);
        assert_eq!(complet.icone.as_deref(), Some(exe.to_string_lossy().as_ref()));
        assert_eq!(
            complet.dossier_travail.as_deref(),
            Some(b.cibles.programmes.to_string_lossy().as_ref())
        );
        let rapide = raccourci::lire(&fs::read(dossier.join("36Note Rapide.lnk")).unwrap()).unwrap();
        assert_eq!(rapide.cible.as_ref(), Some(&exe));
        assert_eq!(rapide.arguments.as_deref(), Some("--rapide"));
        assert_eq!(rapide.index_icone, 1);
    }
    let entree = b.registre.0.lock().unwrap().clone().unwrap();
    assert_eq!(entree.emplacement, b.cibles.programmes);
    assert_eq!(entree.version, note36_core::VERSION);
    assert!(entree.taille_kio > 0);
    assert!(entree.desinstaller.contains("desinstaller.exe\" --desinstaller"));
    assert!(bilan.lignes().iter().any(|l| l.contains("installé dans")));
    assert!(
        bilan
            .lignes()
            .iter()
            .any(|l| l.contains("notes n'ont pas été touchées"))
    );
    assert_eq!(empreinte(b.notes()), notes, "notes intactes");
}

#[test]
fn sans_bureau() {
    let b = Banc::new("sans-bureau");
    b.installer(&b.v1, false).unwrap();
    assert!(b.cibles.menu_demarrer.join("36Note.lnk").is_file());
    assert!(!b.cibles.bureau.exists());
}

#[test]
fn programme_ouvert_mise_a_jour_et_desinstallation_refusees() {
    let b = Banc::new("ouvert");
    b.installer(&b.v1, true).unwrap();
    let avant = empreinte(&b.cibles.programmes);
    for nom in [EXE_APPLICATION, EXE_CONNECTEUR] {
        let processus = b.lancer(&b.dest(nom));
        let erreur = b.installer(&b.v2, true).unwrap_err();
        assert!(matches!(erreur, ErreurInstallation::Ouvert(_)), "{erreur}");
        assert!(erreur.to_string().contains("ouvert"));
        let erreur = b.desinstaller(None).unwrap_err();
        assert!(matches!(erreur, ErreurInstallation::Ouvert(_)));
        arreter(processus);
        assert_eq!(empreinte(&b.cibles.programmes), avant, "rien de changé ({nom})");
        assert!(!voisin(&b.cibles.programmes, ".nouveau").exists());
    }
}

#[test]
fn echec_avant_l_echange_rien_de_change() {
    let b = Banc::new("echec");
    b.installer(&b.v1, true).unwrap();
    let avant = empreinte(&b.cibles.programmes);
    let erreur = b.installer_avec(&b.v2, true, true).unwrap_err();
    assert!(matches!(erreur, ErreurInstallation::Annulee(_)));
    assert!(erreur.to_string().contains("annulée"));
    assert_eq!(empreinte(&b.cibles.programmes), avant);
    assert!(!voisin(&b.cibles.programmes, ".nouveau").exists());
    assert!(!voisin(&b.cibles.programmes, ".ancien").exists());
}

#[test]
fn mise_a_jour_par_dessus() {
    let b = Banc::new("mise-a-jour");
    let notes = empreinte(b.notes());
    b.installer(&b.v1, true).unwrap();
    fs::write(b.dest("garde.txt"), "à moi aussi").unwrap();
    // Installation faite autrefois par installer.ps1 : ses scripts disparaissent.
    for outil in ANCIENS_OUTILS {
        fs::write(b.dest(outil), "# ancien script").unwrap();
    }
    let bilan = b.installer(&b.v2, false).unwrap();
    assert!(bilan.mise_a_jour);
    assert!(bilan.lignes().iter().any(|l| l.contains("mis à jour")));
    assert_eq!(
        fs::read(b.dest(EXE_CONNECTEUR)).unwrap(),
        fs::read(b.v2.join(EXE_CONNECTEUR)).unwrap(),
        "programme remplacé"
    );
    assert!(b.dest("garde.txt").is_file(), "fichier de l'utilisateur gardé");
    for outil in ANCIENS_OUTILS {
        assert!(!b.dest(outil).exists(), "{outil} retiré");
    }
    assert!(
        b.cibles.bureau.join("36Note.lnk").is_file(),
        "raccourcis du bureau gardés"
    );
    assert!(!voisin(&b.cibles.programmes, ".nouveau").exists());
    assert!(!voisin(&b.cibles.programmes, ".ancien").exists());
    assert_eq!(empreinte(b.notes()), notes);
}

#[test]
fn mise_a_jour_interrompue_reparee() {
    let b = Banc::new("interrompue");
    b.installer(&b.v1, true).unwrap();
    fs::rename(&b.cibles.programmes, voisin(&b.cibles.programmes, ".ancien")).unwrap();
    let bilan = b.installer(&b.v2, true).unwrap();
    assert!(bilan.reparee && bilan.mise_a_jour);
    assert!(bilan.lignes()[0].contains("interrompue"));
    assert!(b.dest(EXE_APPLICATION).is_file());
    assert!(!voisin(&b.cibles.programmes, ".ancien").exists());
}

#[test]
fn desinstallation_partielle_puis_complete() {
    let b = Banc::new("desinstallation");
    let notes = empreinte(b.notes());
    b.installer(&b.v1, true).unwrap();
    // Un raccourci du même nom vers une autre copie de 36Note reste.
    let autre = b.racine.join("autre-copie").join(EXE_APPLICATION);
    let autre_menu = b.racine.join("Autre menu");
    raccourci::ecrire(
        &autre_menu.join("36Note.lnk"),
        &Raccourci {
            cible: autre.clone(),
            arguments: String::new(),
            dossier_travail: b.racine.join("autre-copie"),
            icone: autre,
            index_icone: 0,
            description: "autre copie".to_owned(),
        },
    )
    .unwrap();
    let cibles = Cibles {
        menu_demarrer: autre_menu.clone(),
        ..b.cibles.clone()
    };
    fs::write(b.dest("mon-fichier.txt"), "à moi").unwrap();
    let bilan = desinstaller(&cibles, &b.registre, &b.cibles.programmes, None).unwrap();
    assert!(bilan.restes);
    assert!(
        autre_menu.join("36Note.lnk").is_file(),
        "raccourci d'une autre copie gardé"
    );
    assert!(
        !b.cibles.bureau.join("36Note.lnk").exists(),
        "raccourci du bureau retiré"
    );
    assert!(!b.dest(EXE_APPLICATION).exists());
    assert!(b.dest("mon-fichier.txt").is_file());
    assert_eq!(*b.registre.0.lock().unwrap(), None, "entrée retirée");
    let lignes = bilan.lignes();
    assert!(lignes.iter().any(|l| l.contains("conservées")));
    assert!(
        lignes
            .iter()
            .any(|l| l.contains(&b.notes().display().to_string()))
    );
    assert_eq!(empreinte(b.notes()), notes);

    // Réinstallation puis désinstallation complète.
    fs::remove_file(b.dest("mon-fichier.txt")).unwrap();
    b.installer(&b.v1, false).unwrap();
    let bilan = b.desinstaller(None).unwrap();
    assert!(!bilan.restes);
    assert!(!b.cibles.programmes.exists(), "dossier des programmes retiré");
    assert_eq!(fs::read_dir(&b.cibles.menu_demarrer).unwrap().count(), 0);
    assert_eq!(empreinte(b.notes()), notes, "notes intactes à la fin");
}

#[test]
fn le_desinstalleur_qui_tourne_part_dans_le_dossier_temporaire() {
    let b = Banc::new("soi-meme");
    b.installer(&b.v1, true).unwrap();
    let soi = b.dest(EXE_DESINSTALLEUR);
    let processus = b.lancer(&soi);
    let bilan = b.desinstaller(Some(&soi)).unwrap();
    let copie = bilan.copie_temporaire.clone().unwrap();
    assert!(copie.starts_with(&b.cibles.temporaire));
    assert!(copie.is_file());
    assert!(!b.cibles.programmes.exists(), "dossier vidé et retiré");
    purger_temporaires(&b.cibles.temporaire);
    assert!(copie.is_file(), "une copie qui tourne encore reste");
    arreter(processus);
    std::thread::sleep(std::time::Duration::from_millis(200));
    purger_temporaires(&b.cibles.temporaire);
    assert!(!copie.exists(), "purgée au lancement suivant");
}

#[test]
fn garde_fous() {
    let b = Banc::new("garde-fous");
    let notes = empreinte(b.notes());
    // Dossier sans témoin : rien retiré.
    let etranger = b.racine.join("pas-une-installation");
    fs::create_dir_all(&etranger).unwrap();
    fs::copy(ping(), etranger.join(EXE_APPLICATION)).unwrap();
    let erreur = desinstaller(&b.cibles, &b.registre, &etranger, None).unwrap_err();
    assert!(matches!(erreur, ErreurInstallation::PasUneInstallation(_)));
    assert!(etranger.join(EXE_APPLICATION).is_file());
    // Installation dans le dossier des notes, ou dans un dossier qui le contient.
    for dest in [b.notes().join("Programmes"), b.racine.clone()] {
        let cibles = Cibles {
            programmes: dest.clone(),
            ..b.cibles.clone()
        };
        let erreur = installer(
            &cibles,
            &b.registre,
            &Charge::depuis_dossier(&b.v1, &b.installeur),
            Options {
                bureau: false,
                echec_avant_echange: false,
            },
        )
        .unwrap_err();
        assert!(
            matches!(erreur, ErreurInstallation::ToucheAuxNotes { .. }),
            "{erreur}"
        );
        assert!(erreur.to_string().contains("notes"));
    }
    assert!(!b.notes().join("Programmes").exists());
    assert_eq!(empreinte(b.notes()), notes);
    assert_eq!(*b.registre.0.lock().unwrap(), None);
}

/// Dossier des notes placé là où l'installeur range l'ancienne version (« <destination>.ancien ») :
/// refus avant tout renommage ou suppression (FR-119).
#[test]
fn notes_dans_le_dossier_voisin_ancien() {
    let b = Banc::new("voisin");
    let voisine = b.racine.join("voisine").join("36Note");
    let notes_voisines = voisin(&voisine, ".ancien");
    fs::create_dir_all(&notes_voisines).unwrap();
    fs::write(notes_voisines.join("36note.json"), r#"{"items":[]}"#).unwrap();
    let avant = empreinte(&notes_voisines);
    let mut cibles = b.cibles.clone();
    cibles.programmes = voisine.clone();
    cibles.notes.proteges.push(notes_voisines.clone());
    let erreur = installer(
        &cibles,
        &b.registre,
        &Charge::depuis_dossier(&b.v1, &b.installeur),
        Options {
            bureau: false,
            echec_avant_echange: false,
        },
    )
    .unwrap_err();
    assert!(matches!(erreur, ErreurInstallation::ToucheAuxNotes { .. }));
    assert!(!voisine.exists());
    assert_eq!(empreinte(&notes_voisines), avant);
}

#[test]
fn installation_de_reconnait_le_temoin() {
    let b = Banc::new("temoin");
    assert_eq!(installation_de(&b.installeur), None);
    b.installer(&b.v1, false).unwrap();
    assert_eq!(
        installation_de(&b.dest(EXE_DESINSTALLEUR)),
        Some(b.cibles.programmes.clone())
    );
}

/// Dossier des notes choisi (D-051) **à l'intérieur** du dossier des programmes : mise à jour et
/// désinstallation refusées avant tout changement ; notes, programmes, raccourcis et entrée
/// intacts. Un dossier de l'utilisateur non protégé (ancien dossier de notes) survit à la mise à
/// jour (recopié) et à la désinstallation (seuls les fichiers de la liste sont retirés).
#[test]
fn notes_choisies_dans_le_dossier_des_programmes() {
    let b = Banc::new("notes-dedans");
    b.installer(&b.v1, true).unwrap();
    let choisies = b.dest("Mes notes inventées");
    fs::create_dir_all(choisies.join("images")).unwrap();
    fs::write(choisies.join("36note.json"), r#"{"items":[]}"#).unwrap();
    fs::write(choisies.join("images").join("image.img"), "chiffre-invente").unwrap();
    let mut cibles = b.cibles.clone();
    cibles.notes.proteges.push(choisies.clone());
    cibles.notes.actuel = choisies.clone();
    let avant = empreinte(&b.cibles.programmes);
    let raccourcis = empreinte(&b.cibles.menu_demarrer);
    let entree = b.registre.0.lock().unwrap().clone();
    let charge = Charge::depuis_dossier(&b.v2, &b.installeur);
    let options = Options {
        bureau: true,
        echec_avant_echange: false,
    };
    let erreur = installer(&cibles, &b.registre, &charge, options).unwrap_err();
    assert!(
        matches!(erreur, ErreurInstallation::ToucheAuxNotes { .. }),
        "{erreur}"
    );
    let erreur = desinstaller(&cibles, &b.registre, &b.cibles.programmes, None).unwrap_err();
    assert!(
        matches!(erreur, ErreurInstallation::ToucheAuxNotes { .. }),
        "{erreur}"
    );
    assert_eq!(
        empreinte(&b.cibles.programmes),
        avant,
        "notes et programmes intacts"
    );
    assert_eq!(empreinte(&b.cibles.menu_demarrer), raccourcis);
    assert_eq!(*b.registre.0.lock().unwrap(), entree);
    assert!(!voisin(&b.cibles.programmes, ".nouveau").exists());
    assert!(!voisin(&b.cibles.programmes, ".ancien").exists());

    // Le même dossier, non protégé (ancien dossier de notes) : gardé partout.
    let gardees = empreinte(&choisies);
    b.installer(&b.v2, true).unwrap();
    assert_eq!(empreinte(&choisies), gardees, "recopié par la mise à jour");
    let bilan = b.desinstaller(None).unwrap();
    assert!(bilan.restes);
    assert_eq!(empreinte(&choisies), gardees, "gardé par la désinstallation");
    assert!(!b.dest(EXE_APPLICATION).exists() && !b.dest(TEMOIN).exists());
}

/// Raccourci refusé (menu Démarrer redirigé, stratégie) : 36Note est installé et peut se
/// désinstaller, le bilan dit seulement ce qui manque.
#[test]
fn raccourci_refuse_36note_est_installe_quand_meme() {
    let b = Banc::new("raccourci-refuse");
    fs::write(&b.cibles.menu_demarrer, "pas un dossier").unwrap();
    let bilan = b.installer(&b.v1, true).expect("36Note est posé en entier");
    assert!(b.dest(EXE_APPLICATION).is_file());
    assert!(b.registre.0.lock().unwrap().is_some(), "désinstallable");
    let lignes = bilan.lignes().join("\n");
    assert!(!lignes.contains("Raccourcis « 36Note » et « 36Note Rapide » créés"));
    let manque = bilan.manque().unwrap();
    assert!(
        manque.contains("non créés") && manque.contains(EXE_APPLICATION),
        "{manque}"
    );
    assert!(
        b.cibles.bureau.join("36Note.lnk").is_file(),
        "ceux du bureau sont créés"
    );
    // Tout va bien : rien à signaler.
    fs::remove_file(&b.cibles.menu_demarrer).unwrap();
    let bilan = b.installer(&b.v2, true).unwrap();
    assert!(bilan.mise_a_jour && bilan.manque().is_none());
}

/// Dossier temporaire où le désinstalleur ne peut pas être déplacé (autre disque) : la
/// désinstallation se termine quand même.
#[test]
fn le_desinstalleur_part_a_cote_si_le_dossier_temporaire_le_refuse() {
    let b = Banc::new("temp-refuse");
    b.installer(&b.v1, true).unwrap();
    // Un fichier à la place du dossier : le déplacement échoue comme vers un autre disque.
    fs::write(&b.cibles.temporaire, "pas un dossier").unwrap();
    let soi = b.dest(EXE_DESINSTALLEUR);
    let processus = b.lancer(&soi);
    let fin = b.desinstaller(Some(&soi));
    arreter(processus);
    let copie = fin.expect("désinstallation").copie_temporaire.unwrap();
    assert!(!b.cibles.programmes.exists(), "dossier vidé et retiré");
    let voisinage = b.cibles.programmes.parent().unwrap();
    assert!(copie.starts_with(voisinage) && copie.is_file());
    std::thread::sleep(std::time::Duration::from_millis(200));
    purger_temporaires(voisinage);
    assert!(!copie.exists(), "purgée au lancement suivant");
}
