//! Tests du stockage de `36note.json` (FR-007). Toujours dans un dossier temporaire.

use std::ffi::OsString;
use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};

use super::*;
use crate::essais::{DossierTemporaire, fichiers_commencant_par, note};
use crate::modele::{Item, ItemType};

fn emplacement(dossier: &DossierTemporaire) -> Emplacement {
    Emplacement::dans(dossier.chemin())
}

// ------------------------------------------------------------------ emplacement

#[test]
fn emplacement_par_variables() {
    let os = |t: &str| Some(OsString::from(t));
    let appdata = Emplacement::depuis_variables(None, os(r"C:\Essai\AppData")).unwrap();
    assert_eq!(
        appdata.racine(),
        PathBuf::from(r"C:\Essai\AppData").join("36Note")
    );

    let surcharge = Emplacement::depuis_variables(os(r"E:\Portable\Donnees"), os(r"C:\Essai")).unwrap();
    assert_eq!(surcharge.racine(), PathBuf::from(r"E:\Portable\Donnees"));

    let vide = Emplacement::depuis_variables(os(""), os(r"C:\Essai")).unwrap();
    assert_eq!(vide.racine(), PathBuf::from(r"C:\Essai").join("36Note"));

    let erreur = Emplacement::depuis_variables(None, None).unwrap_err();
    assert!(matches!(erreur, ErreurMagasin::AppDataAbsente));
    assert!(erreur.to_string().contains("APPDATA"));
    assert!(matches!(
        Emplacement::depuis_variables(os(""), os("")),
        Err(ErreurMagasin::AppDataAbsente)
    ));
}

#[test]
fn chemins_des_fichiers() {
    let e = Emplacement::dans("donnees");
    let nom = |p: PathBuf| p.file_name().unwrap().to_string_lossy().into_owned();
    assert_eq!(nom(e.donnees()), "36note.json");
    assert_eq!(nom(e.secours()), "36note.json.bak");
    assert_eq!(nom(e.verrou()), "36note.lock");
    assert_eq!(nom(e.images()), "images");
    assert_eq!(nom(e.sync()), "sync");
    assert_eq!(nom(e.meta_pc()), "meta-pc.json");
    assert_eq!(nom(e.config()), "config.json");
    assert_eq!(nom(e.corbeille()), "corbeille.json");
    assert_eq!(nom(e.journal_ia()), "ia-journal.jsonl");
}

#[test]
fn premier_usage_cree_images_et_sync() {
    let dossier = DossierTemporaire::nouveau();
    let e = Emplacement::dans(dossier.chemin().join("sous").join("36Note"));
    let lecture = charger(&e).unwrap();
    assert_eq!(lecture.chargement, Chargement::Vide);
    assert!(lecture.items.is_empty());
    assert!(e.images().is_dir());
    assert!(e.sync().is_dir());
    assert!(!e.donnees().exists(), "charger n'écrit pas de fichier de données");
}

// ------------------------------------------------------------------ écriture et relecture

#[test]
fn enregistrer_puis_charger() {
    let dossier = DossierTemporaire::nouveau();
    let e = emplacement(&dossier);
    let items = vec![
        note("Liste de lecture"),
        Item {
            genre: ItemType::Folder,
            ..note("Voyages")
        },
    ];
    let avant = maintenant_ms();
    enregistrer(&e, &items).unwrap();

    let lecture = charger(&e).unwrap();
    assert_eq!(lecture.chargement, Chargement::Principal);
    assert_eq!(lecture.items, items);

    let octets = fs::read(e.donnees()).unwrap();
    assert!(!octets.starts_with(b"\xEF\xBB\xBF"), "pas de BOM");
    let texte = String::from_utf8(octets).unwrap();
    assert!(!texte.contains('\n'), "JSON compact");
    assert!(
        texte.starts_with(r#"{"app":"36Note","version":1,"exportedAt":"#),
        "{texte}"
    );
    assert!(texte.ends_with(r#"],"images":{}}"#), "{texte}");
    let valeur: serde_json::Value = serde_json::from_str(&texte).unwrap();
    let exporte = valeur["exportedAt"].as_i64().unwrap();
    assert!(exporte >= avant && exporte <= maintenant_ms());
    assert!(
        fichiers_commencant_par(dossier.chemin(), "36note-").is_empty(),
        "aucun temporaire"
    );
}

#[test]
fn la_copie_de_secours_est_la_version_precedente() {
    let dossier = DossierTemporaire::nouveau();
    let e = emplacement(&dossier);
    enregistrer(&e, &[note("Première")]).unwrap();
    assert!(
        !e.secours().exists(),
        "rien à sauvegarder au premier enregistrement"
    );
    let premiere = fs::read(e.donnees()).unwrap();
    enregistrer(&e, &[note("Seconde")]).unwrap();
    assert_eq!(fs::read(e.secours()).unwrap(), premiere);
}

#[test]
fn bom_en_entree_tolere() {
    let dossier = DossierTemporaire::nouveau();
    let e = emplacement(&dossier);
    let mut octets = b"\xEF\xBB\xBF".to_vec();
    octets.extend_from_slice(br#"{"app":"36Note","version":1,"items":[{"id":"n1","title":"Avec BOM"}]}"#);
    fs::write(e.donnees(), &octets).unwrap();
    let lecture = charger(&e).unwrap();
    assert_eq!(lecture.chargement, Chargement::Principal);
    assert_eq!(lecture.items[0].title, "Avec BOM");
}

#[test]
fn ecriture_atomique_generique() {
    let dossier = DossierTemporaire::nouveau();
    let chemin = dossier.chemin().join("meta-pc.json");
    ecrire_atomique(&chemin, b"{\"version\":1}").unwrap();
    assert_eq!(fs::read(&chemin).unwrap(), b"{\"version\":1}");
    ecrire_atomique(&chemin, b"{\"version\":2}").unwrap();
    assert_eq!(fs::read(&chemin).unwrap(), b"{\"version\":2}");
    let restants: Vec<_> = fs::read_dir(dossier.chemin())
        .unwrap()
        .flatten()
        .map(|e| e.file_name())
        .collect();
    assert_eq!(
        restants,
        vec![OsString::from("meta-pc.json")],
        "ni temporaire ni copie de secours"
    );
}

// ------------------------------------------------------------------ fichiers illisibles

#[test]
fn principal_illisible_lu_depuis_le_secours() {
    let dossier = DossierTemporaire::nouveau();
    let e = emplacement(&dossier);
    enregistrer(&e, &[note("Bonne version")]).unwrap();
    enregistrer(&e, &[note("Version abîmée")]).unwrap();
    let abime = br#"{"app":"36Note","items":[{"id":"n1","tit"#.to_vec();
    fs::write(e.donnees(), &abime).unwrap();

    let lecture = charger(&e).unwrap();
    let Chargement::DepuisSecours {
        copie_illisible: Some(copie),
    } = &lecture.chargement
    else {
        panic!("attendu DepuisSecours avec copie : {:?}", lecture.chargement);
    };
    assert_eq!(lecture.items[0].title, "Bonne version");
    assert_eq!(
        fs::read(copie).unwrap(),
        abime,
        "copie exacte du fichier illisible"
    );
    let nom = copie.file_name().unwrap().to_string_lossy().into_owned();
    assert!(nom.starts_with("36note.json.illisible-"), "{nom}");
    assert_eq!(
        fs::read(e.donnees()).unwrap(),
        abime,
        "charger ne touche pas au fichier"
    );

    // L'enregistrement suivant ne remplace pas la bonne copie de secours par le fichier abîmé,
    // et ne fait pas de seconde copie identique.
    let secours = fs::read(e.secours()).unwrap();
    enregistrer(&e, &[note("Reprise")]).unwrap();
    assert_eq!(fs::read(e.secours()).unwrap(), secours);
    assert_eq!(
        fichiers_commencant_par(dossier.chemin(), "36note.json.illisible-").len(),
        1
    );
    assert_eq!(charger(&e).unwrap().items[0].title, "Reprise");
}

#[test]
fn principal_absent_lu_depuis_le_secours() {
    let dossier = DossierTemporaire::nouveau();
    let e = emplacement(&dossier);
    enregistrer(&e, &[note("Ancienne")]).unwrap();
    enregistrer(&e, &[note("Récente")]).unwrap();
    fs::remove_file(e.donnees()).unwrap();
    let lecture = charger(&e).unwrap();
    assert_eq!(
        lecture.chargement,
        Chargement::DepuisSecours {
            copie_illisible: None
        }
    );
    assert_eq!(lecture.items[0].title, "Ancienne");
}

#[test]
fn les_deux_illisibles() {
    let dossier = DossierTemporaire::nouveau();
    let e = emplacement(&dossier);
    fs::write(e.donnees(), b"pas du json").unwrap();
    fs::write(e.secours(), b"{\"items\":[").unwrap();
    let erreur = charger(&e).unwrap_err();
    let ErreurMagasin::DonneesIllisibles { copies } = &erreur else {
        panic!("attendu DonneesIllisibles : {erreur}");
    };
    assert_eq!(copies.len(), 2);
    assert_eq!(fs::read(&copies[0]).unwrap(), b"pas du json");
    assert_eq!(fs::read(&copies[1]).unwrap(), b"{\"items\":[");
    assert!(
        copies[1]
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("36note.json.bak.illisible-")
    );
    // Un second chargement ne multiplie pas les copies.
    assert!(charger(&e).is_err());
    assert_eq!(
        fichiers_commencant_par(dossier.chemin(), "36note.json.illisible-").len(),
        1
    );
}

#[test]
fn principal_illisible_sans_secours() {
    let dossier = DossierTemporaire::nouveau();
    let e = emplacement(&dossier);
    fs::write(e.donnees(), b"\x00\x01\x02").unwrap();
    assert!(matches!(charger(&e), Err(ErreurMagasin::DonneesIllisibles { copies }) if copies.len() == 1));
    assert_eq!(fs::read(e.donnees()).unwrap(), b"\x00\x01\x02");
}

#[test]
fn enregistrer_sur_un_fichier_illisible_le_garde_d_abord() {
    let dossier = DossierTemporaire::nouveau();
    let e = emplacement(&dossier);
    fs::write(e.donnees(), b"{abime").unwrap();
    enregistrer(&e, &[note("Neuve")]).unwrap();
    let copies = fichiers_commencant_par(dossier.chemin(), "36note.json.illisible-");
    assert_eq!(copies.len(), 1);
    assert_eq!(fs::read(&copies[0]).unwrap(), b"{abime");
    assert!(
        !e.secours().exists(),
        "le fichier illisible ne devient pas la copie de secours"
    );
}

// ------------------------------------------------------------------ plantages et reprises

#[test]
fn plantage_pendant_l_ecriture() {
    let dossier = DossierTemporaire::nouveau();
    let e = emplacement(&dossier);
    enregistrer(&e, &[note("Intacte")]).unwrap();
    // Plantage simulé : un temporaire écrit mais jamais renommé, un récent et un vieux.
    let vieux = dossier
        .chemin()
        .join(format!("36note-{}.tmp", uuid::Uuid::new_v4()));
    let recent = dossier
        .chemin()
        .join(format!("36note-{}.tmp", uuid::Uuid::new_v4()));
    let autre = dossier.chemin().join("notes-perso.tmp");
    for chemin in [&vieux, &recent, &autre] {
        fs::write(chemin, br#"{"app":"36Note","items":[{"id":"n9","ti"#).unwrap();
    }
    let il_y_a_deux_heures = SystemTime::now() - Duration::from_secs(7200);
    for chemin in [&vieux, &autre] {
        fs::File::options()
            .write(true)
            .open(chemin)
            .unwrap()
            .set_modified(il_y_a_deux_heures)
            .unwrap();
    }

    let lecture = charger(&e).unwrap();
    assert_eq!(lecture.chargement, Chargement::Principal);
    assert_eq!(lecture.items[0].title, "Intacte");
    assert!(!vieux.exists(), "temporaire de plus d'une heure supprimé");
    assert!(
        recent.exists(),
        "temporaire récent gardé (une écriture peut être en cours)"
    );
    assert!(
        autre.exists(),
        "un fichier qui n'est pas à nous n'est jamais supprimé"
    );
}

/// FR-098 : une écriture d'image interrompue laisse `images\<id>-<uuid>.tmp` ; il est nettoyé
/// au chargement comme ceux de la racine, sans jamais toucher un `.img`, même vieux.
#[test]
fn temporaires_orphelins_des_images_nettoyes() {
    let dossier = DossierTemporaire::nouveau();
    let e = emplacement(&dossier);
    enregistrer(&e, &[note("Avec image")]).unwrap();
    let images = e.images();
    let id = uuid::Uuid::new_v4().to_string();
    let image = images.join(format!("{id}.img"));
    let vieux = images.join(format!("{id}-{}.tmp", uuid::Uuid::new_v4()));
    let recent = images.join(format!("{}-{}.tmp", uuid::Uuid::new_v4(), uuid::Uuid::new_v4()));
    let autre = images.join("capture.tmp");
    let image_tmp = images.join(format!("{}.img", uuid::Uuid::new_v4()));
    for chemin in [&image, &vieux, &recent, &autre, &image_tmp] {
        fs::write(chemin, b"QUJD").unwrap();
    }
    let il_y_a_deux_heures = SystemTime::now() - Duration::from_secs(7200);
    for chemin in [&image, &vieux, &autre, &image_tmp] {
        fs::File::options()
            .write(true)
            .open(chemin)
            .unwrap()
            .set_modified(il_y_a_deux_heures)
            .unwrap();
    }

    charger(&e).unwrap();
    assert!(!vieux.exists(), "temporaire d'image de plus d'une heure supprimé");
    assert!(
        recent.exists(),
        "temporaire récent gardé (écriture peut-être en cours)"
    );
    assert!(
        autre.exists(),
        "un fichier qui n'est pas à nous n'est jamais supprimé"
    );
    assert!(
        image.exists() && image_tmp.exists(),
        "un .img n'est jamais supprimé"
    );

    // Même chose à l'ouverture du magasin.
    let vieux = images.join(format!("{id}-{}.tmp", uuid::Uuid::new_v4()));
    fs::write(&vieux, b"QUJD").unwrap();
    fs::File::options()
        .write(true)
        .open(&vieux)
        .unwrap()
        .set_modified(il_y_a_deux_heures)
        .unwrap();
    let _ = Magasin::ouvrir(e.clone()).unwrap();
    assert!(!vieux.exists());
    assert!(image.exists());
}

/// Un autre programme tient le fichier ouvert sans partage de suppression : le renommage est
/// refusé ; après les reprises, erreur, et le fichier d'origine reste intact.
#[cfg(windows)]
#[test]
fn renommage_refuse_puis_erreur() {
    use std::os::windows::fs::OpenOptionsExt;
    const PARTAGE_LECTURE: u32 = 0x1;
    const PARTAGE_ECRITURE: u32 = 0x2;

    let dossier = DossierTemporaire::nouveau();
    let e = emplacement(&dossier);
    enregistrer(&e, &[note("Originale")]).unwrap();
    let originale = fs::read(e.donnees()).unwrap();

    let tenu = fs::OpenOptions::new()
        .read(true)
        .share_mode(PARTAGE_LECTURE | PARTAGE_ECRITURE)
        .open(e.donnees())
        .unwrap();
    let debut = Instant::now();
    let erreur = enregistrer(&e, &[note("Nouvelle")]).unwrap_err();
    let duree = debut.elapsed();
    drop(tenu);

    assert!(matches!(erreur, ErreurMagasin::Io { .. }), "{erreur}");
    let attente: u64 = REPRISES_MS.iter().sum();
    assert!(
        duree >= Duration::from_millis(attente),
        "reprises faites : {duree:?}"
    );
    assert_eq!(
        fs::read(e.donnees()).unwrap(),
        originale,
        "fichier d'origine intact"
    );
    assert!(
        fichiers_commencant_par(dossier.chemin(), "36note-").is_empty(),
        "temporaire nettoyé"
    );
    // Une fois libéré, l'écriture repasse.
    enregistrer(&e, &[note("Nouvelle")]).unwrap();
    assert_eq!(charger(&e).unwrap().items[0].title, "Nouvelle");
}

/// Un fichier tenu un court instant : une reprise suffit.
#[cfg(windows)]
#[test]
fn renommage_refuse_un_instant_puis_accepte() {
    use std::os::windows::fs::OpenOptionsExt;

    let dossier = DossierTemporaire::nouveau();
    let e = emplacement(&dossier);
    enregistrer(&e, &[note("Originale")]).unwrap();
    let tenu = fs::OpenOptions::new()
        .read(true)
        .share_mode(0x1 | 0x2)
        .open(e.donnees())
        .unwrap();
    let liberateur = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(120));
        drop(tenu);
    });
    enregistrer(&e, &[note("Après reprise")]).unwrap();
    liberateur.join().unwrap();
    assert_eq!(charger(&e).unwrap().items[0].title, "Après reprise");
}

// ------------------------------------------------------------------ mesure

/// Mesure demandée par FR-007 : 10 000 notes chargées et écrites en moins d'une seconde chacune
/// **en release** (`cargo test --release -- --ignored mesure`). En debug, le résultat est indicatif.
#[test]
#[ignore = "mesure de performance, à lancer à la main"]
fn mesure_dix_mille_notes() {
    let dossier = DossierTemporaire::nouveau();
    let e = emplacement(&dossier);
    let items: Vec<Item> = (0..10_000)
        .map(|i| note(&format!("Note inventée numéro {i}")))
        .collect();

    let debut = Instant::now();
    enregistrer(&e, &items).unwrap();
    let ecriture = debut.elapsed();
    let debut = Instant::now();
    let lecture = charger(&e).unwrap();
    let chargement = debut.elapsed();
    let taille = fs::metadata(e.donnees()).unwrap().len();
    eprintln!("10 000 notes ({taille} octets) : écriture {ecriture:?}, chargement {chargement:?}");
    assert_eq!(lecture.items.len(), 10_000);
    if !cfg!(debug_assertions) {
        assert!(ecriture < Duration::from_secs(1) && chargement < Duration::from_secs(1));
    }
}

// ------------------------------------------------------------------ transactions (FR-008)

/// Borne d'attente d'un résultat certain mais dont l'instant dépend de la charge de la machine
/// (FR-103) : un échec n'arrive qu'en cas de vrai blocage, jamais parce que la machine est lente.
const PATIENCE_SOUS_CHARGE: Duration = Duration::from_secs(60);

fn ouvrir(dossier: &DossierTemporaire) -> Magasin {
    Magasin::ouvrir(emplacement(dossier)).unwrap().0
}

#[test]
fn modifier_ecrit_et_lire_voit() {
    let dossier = DossierTemporaire::nouveau();
    let (magasin, chargement) = Magasin::ouvrir(emplacement(&dossier)).unwrap();
    assert_eq!(chargement, Chargement::Vide);
    assert!(magasin.lire().unwrap().is_empty());

    let rang = magasin
        .modifier(|base| {
            base.push(note("Idées de cadeaux"));
            Ok::<_, ErreurMagasin>(base.len())
        })
        .unwrap();
    assert_eq!(rang, 1);
    // Écrit avant de rendre la main.
    assert_eq!(
        charger(&e_de(&magasin)).unwrap().items[0].title,
        "Idées de cadeaux"
    );
    assert_eq!(magasin.lire().unwrap()[0].title, "Idées de cadeaux");
    assert!(e_de(&magasin).verrou().exists(), "verrou sur un fichier dédié");
}

fn e_de(magasin: &Magasin) -> Emplacement {
    magasin.emplacement().clone()
}

#[test]
fn fermeture_en_echec_rien_n_est_ecrit() {
    #[derive(Debug)]
    enum MonErreur {
        Refus,
        Magasin(#[allow(dead_code)] ErreurMagasin),
    }
    impl From<ErreurMagasin> for MonErreur {
        fn from(e: ErreurMagasin) -> Self {
            Self::Magasin(e)
        }
    }

    let dossier = DossierTemporaire::nouveau();
    let magasin = ouvrir(&dossier);
    magasin
        .modifier(|base| {
            base.push(note("Gardée"));
            Ok::<_, ErreurMagasin>(())
        })
        .unwrap();
    let avant = fs::read(magasin.emplacement().donnees()).unwrap();

    let resultat = magasin.modifier(|base| {
        base.clear();
        Err::<(), _>(MonErreur::Refus)
    });
    assert!(matches!(resultat, Err(MonErreur::Refus)));
    assert_eq!(
        fs::read(magasin.emplacement().donnees()).unwrap(),
        avant,
        "rien d'écrit"
    );
    assert_eq!(magasin.lire().unwrap().len(), 1, "l'instantané n'a pas bougé");
    // La transaction suivante part bien de l'état écrit.
    let nombre = magasin.modifier(|base| Ok::<_, MonErreur>(base.len())).unwrap();
    assert_eq!(nombre, 1);
    let _ = MonErreur::Magasin(ErreurMagasin::AppDataAbsente);
}

#[test]
fn relit_le_fichier_change_par_un_autre() {
    let dossier = DossierTemporaire::nouveau();
    let a = ouvrir(&dossier);
    let b = ouvrir(&dossier);
    a.modifier(|base| {
        base.push(note("De A"));
        Ok::<_, ErreurMagasin>(())
    })
    .unwrap();
    assert_eq!(b.lire().unwrap().len(), 1, "B voit l'écriture de A");
    b.modifier(|base| {
        base.push(note("De B"));
        Ok::<_, ErreurMagasin>(())
    })
    .unwrap();
    a.modifier(|base| {
        base.push(note("De A encore"));
        Ok::<_, ErreurMagasin>(())
    })
    .unwrap();
    let titres: Vec<String> = a.lire().unwrap().iter().map(|i| i.title.clone()).collect();
    assert_eq!(titres, ["De A", "De B", "De A encore"]);

    // Changement extérieur de même taille (seul le contenu diffère) : vu aussi.
    let chemin = a.emplacement().donnees();
    let texte = fs::read_to_string(&chemin)
        .unwrap()
        .replace("De A encore", "De Z encore");
    fs::write(&chemin, texte).unwrap();
    assert_eq!(b.lire().unwrap()[2].title, "De Z encore");
    let titre = a
        .modifier(|base| Ok::<_, ErreurMagasin>(base[2].title.clone()))
        .unwrap();
    assert_eq!(titre, "De Z encore");
}

#[test]
fn verrou_occupe() {
    let dossier = DossierTemporaire::nouveau();
    assert_eq!(ATTENTE_VERROU, Duration::from_secs(5));
    let a = ouvrir(&dossier);
    let b = ouvrir(&dossier).avec_attente_verrou(Duration::from_millis(200));
    let garde = a.verrouiller().unwrap();
    let debut = Instant::now();
    let resultat = b.modifier(|base| {
        base.push(note("Jamais écrite"));
        Ok::<_, ErreurMagasin>(())
    });
    assert!(
        matches!(resultat, Err(ErreurMagasin::Occupe { .. })),
        "{resultat:?}"
    );
    assert!(
        debut.elapsed() >= Duration::from_millis(200),
        "attente écoulée avant le refus"
    );
    drop(garde);
    // Libéré : l'attente en suspens obtient le verrou dès que le système le lui rend. Sous forte
    // charge, son fil peut tarder plus que les 200 ms de B : réessayer, sans borne courte.
    let debut = Instant::now();
    loop {
        match b.modifier(|base| {
            base.push(note("Écrite"));
            Ok::<_, ErreurMagasin>(())
        }) {
            Ok(()) => break,
            Err(ErreurMagasin::Occupe { .. }) if debut.elapsed() < PATIENCE_SOUS_CHARGE => {}
            Err(erreur) => panic!("verrou jamais rendu : {erreur}"),
        }
    }
    assert_eq!(a.lire().unwrap().len(), 1);
}

#[test]
fn huit_fils_cent_modifications_aucune_perdue() {
    let dossier = DossierTemporaire::nouveau();
    // Attente du verrou sans borne courte : sous forte charge, sept écritures avant la sienne
    // peuvent dépasser les 5 s par défaut ; ce qui est prouvé ici, c'est qu'aucune n'est perdue.
    let ouvrir_patient = || ouvrir(&dossier).avec_attente_verrou(PATIENCE_SOUS_CHARGE);
    let partage = std::sync::Arc::new(ouvrir_patient());
    // Tous les magasins sont ouverts avant le premier fil : une ouverture (attente de 5 s) ne
    // doit pas disputer le verrou aux fils déjà lancés (FR-103).
    // La moitié des fils partage un magasin, l'autre moitié a le sien.
    let magasins: Vec<_> = (0..8)
        .map(|f| {
            if f % 2 == 0 {
                std::sync::Arc::clone(&partage)
            } else {
                std::sync::Arc::new(ouvrir_patient())
            }
        })
        .collect();
    let fils: Vec<_> = magasins
        .into_iter()
        .enumerate()
        .map(|(f, magasin)| {
            std::thread::spawn(move || {
                for i in 0..100 {
                    magasin
                        .modifier(|base| {
                            base.push(note(&format!("fil {f} n° {i}")));
                            Ok::<_, ErreurMagasin>(())
                        })
                        .unwrap();
                }
            })
        })
        .collect();
    for f in fils {
        f.join().unwrap();
    }
    let lecture = charger(partage.emplacement()).unwrap();
    assert_eq!(lecture.items.len(), 800);
    for f in 0..8 {
        let titres: Vec<&str> = lecture
            .items
            .iter()
            .map(|i| i.title.as_str())
            .filter(|t| t.starts_with(&format!("fil {f} ")))
            .collect();
        let attendus: Vec<String> = (0..100).map(|i| format!("fil {f} n° {i}")).collect();
        assert_eq!(titres, attendus, "ordre des modifications de chaque fil respecté");
    }
}

#[test]
fn ouvrir_depuis_le_secours() {
    let dossier = DossierTemporaire::nouveau();
    let e = emplacement(&dossier);
    enregistrer(&e, &[note("Sauvée")]).unwrap();
    enregistrer(&e, &[note("Perdue")]).unwrap();
    fs::write(e.donnees(), b"{casse").unwrap();
    let (magasin, chargement) = Magasin::ouvrir(e.clone()).unwrap();
    assert!(matches!(
        chargement,
        Chargement::DepuisSecours {
            copie_illisible: Some(_)
        }
    ));
    assert_eq!(magasin.lire().unwrap()[0].title, "Sauvée");
    magasin
        .modifier(|base| {
            base.push(note("Suite"));
            Ok::<_, ErreurMagasin>(())
        })
        .unwrap();
    assert_eq!(charger(&e).unwrap().items.len(), 2);
}

#[test]
fn donnees_illisibles_aucune_ecriture() {
    let dossier = DossierTemporaire::nouveau();
    let a = ouvrir(&dossier);
    let e = e_de(&a);
    fs::write(e.donnees(), b"{casse").unwrap();
    fs::write(e.secours(), b"{casse aussi").unwrap();
    let resultat = a.modifier(|base| {
        base.push(note("Ne doit pas écraser"));
        Ok::<_, ErreurMagasin>(())
    });
    assert!(
        matches!(resultat, Err(ErreurMagasin::DonneesIllisibles { .. })),
        "{resultat:?}"
    );
    assert_eq!(fs::read(e.donnees()).unwrap(), b"{casse");
    assert!(a.lire().is_err());
}

// ------------------------------------------------------------------ surveillance (FR-009)

/// Attente bornée d'un événement attendu : large, pour ne pas échouer sur une machine chargée
/// (10 s ont été dépassées quand quatre copies des tests tournaient avec des compilations,
/// FR-103) ; la latence elle-même (≤ 1 s) est vérifiée par le test multi-processus.
const ATTENTE_EVENEMENT: Duration = PATIENCE_SOUS_CHARGE;

/// Événements reçus pendant `duree`.
fn recus(surveillance: &Surveillance, duree: Duration) -> Vec<Changement> {
    let fin = Instant::now() + duree;
    let mut evenements = Vec::new();
    while let Some(reste) = fin.checked_duration_since(Instant::now()) {
        match surveillance.recv_timeout(reste) {
            Ok(e) => evenements.push(e),
            Err(_) => break,
        }
    }
    evenements
}

fn ajouter(magasin: &Magasin, titre: &str) {
    magasin
        .modifier(|base| {
            base.push(note(titre));
            Ok::<_, ErreurMagasin>(())
        })
        .unwrap();
}

#[test]
fn surveillance_ecriture_d_un_autre_magasin() {
    let dossier = DossierTemporaire::nouveau();
    let nous = ouvrir(&dossier);
    let autre = ouvrir(&dossier);
    let surveillance = nous.surveiller().unwrap();
    assert!(!surveillance.par_scrutation());

    ajouter(&autre, "Écrite ailleurs");
    assert_eq!(
        surveillance.recv_timeout(ATTENTE_EVENEMENT),
        Ok(Changement::Notes)
    );

    autre
        .modifier_fichier(|c: &mut crate::donnees_pc::Config| {
            c.corbeille_jours = 3;
            Ok::<_, ErreurMagasin>(())
        })
        .unwrap();
    assert_eq!(
        surveillance.recv_timeout(ATTENTE_EVENEMENT),
        Ok(Changement::Config)
    );
    fs::write(nous.emplacement().meta_pc(), b"{\"version\":1}").unwrap();
    assert_eq!(
        surveillance.recv_timeout(ATTENTE_EVENEMENT),
        Ok(Changement::MetaPc)
    );
    fs::write(nous.emplacement().journal_ia(), b"{\"outil\":\"creer_note\"}\n").unwrap();
    assert_eq!(
        surveillance.recv_timeout(ATTENTE_EVENEMENT),
        Ok(Changement::JournalIa)
    );
    fs::write(nous.emplacement().corbeille(), b"[]").unwrap();
    assert_eq!(
        surveillance.recv_timeout(ATTENTE_EVENEMENT),
        Ok(Changement::Corbeille)
    );
    assert!(recus(&surveillance, Duration::from_millis(400)).is_empty());
}

#[test]
fn surveillance_ignore_nos_ecritures() {
    let dossier = DossierTemporaire::nouveau();
    let nous = ouvrir(&dossier);
    let surveillance = nous.surveiller().unwrap();
    for i in 0..3 {
        ajouter(&nous, &format!("La nôtre {i}"));
    }
    nous.modifier_fichier(|m: &mut crate::donnees_pc::MetaPc| {
        m.pages_meres.insert("a".into(), "b".into());
        Ok::<_, ErreurMagasin>(())
    })
    .unwrap();
    assert_eq!(
        recus(&surveillance, Duration::from_millis(800)),
        [],
        "aucun événement pour nos écritures"
    );

    // Puis un autre écrit : signalé.
    ajouter(&ouvrir(&dossier), "Pas la nôtre");
    assert_eq!(
        surveillance.recv_timeout(ATTENTE_EVENEMENT),
        Ok(Changement::Notes)
    );
}

/// Un autre programme remet exactement ce que nous avions écrit avant : c'est un changement,
/// l'écran montre encore la suite.
#[test]
fn surveillance_retour_a_une_de_nos_ecritures() {
    let dossier = DossierTemporaire::nouveau();
    let nous = ouvrir(&dossier);
    let surveillance = nous.surveiller().unwrap();
    let chemin = nous.emplacement().meta_pc();
    let ecrire = |mere: &str| {
        nous.modifier_fichier(|m: &mut crate::donnees_pc::MetaPc| {
            m.pages_meres.insert("page".into(), mere.into());
            Ok::<_, ErreurMagasin>(())
        })
        .unwrap();
        // Le temps que la surveillance voie cette écriture.
        assert_eq!(recus(&surveillance, Duration::from_millis(800)), []);
        fs::read(&chemin).unwrap()
    };
    let (a, b) = (ecrire("a"), ecrire("b"));
    // L'autre programme défait notre changement, puis le refait.
    for contenu in [&a, &b] {
        ecrire_atomique(&chemin, contenu).unwrap();
        assert_eq!(
            surveillance.recv_timeout(Duration::from_secs(10)),
            Ok(Changement::MetaPc)
        );
    }
}

#[test]
fn surveillance_regroupe_les_rafales() {
    let dossier = DossierTemporaire::nouveau();
    let nous = ouvrir(&dossier);
    let surveillance = nous.surveiller().unwrap();
    let chemin = nous.emplacement().config();
    let debut = Instant::now();
    for i in 0..10 {
        ecrire_atomique(&chemin, format!("{{\"corbeilleJours\":{i}}}").as_bytes()).unwrap();
    }
    let duree_rafale = debut.elapsed();
    // Le premier événement peut tarder sur une machine chargée : attente large ; les suivants
    // sont comptés sur 8 fenêtres de regroupement (un retard ne fait qu'en compter moins).
    let premier = surveillance.recv_timeout(ATTENTE_EVENEMENT);
    assert_eq!(premier, Ok(Changement::Config), "au moins un événement");
    let mut evenements = vec![Changement::Config];
    evenements.extend(recus(&surveillance, surveillance::REGROUPEMENT * 8));
    // Critère : 10 écritures en 100 ms → au plus 3 événements. Sur une machine très chargée,
    // la rafale peut durer plus longtemps : une fenêtre de regroupement de plus par 150 ms.
    let tolere = 3 + duree_rafale
        .saturating_sub(Duration::from_millis(100))
        .as_millis()
        / 150;
    assert!(
        evenements.len() as u128 <= tolere,
        "{} événements pour une rafale de {duree_rafale:?}",
        evenements.len()
    );
    assert!(evenements.iter().all(|e| *e == Changement::Config));
}

#[test]
fn surveillance_survit_aux_remplacements() {
    let dossier = DossierTemporaire::nouveau();
    let nous = ouvrir(&dossier);
    let autre = ouvrir(&dossier);
    let surveillance = nous.surveiller().unwrap();
    for i in 0..50 {
        ajouter(&autre, &format!("Remplacement {i}"));
    }
    let _ = recus(&surveillance, Duration::from_millis(400));
    ajouter(&autre, "Cinquante et unième");
    assert_eq!(
        surveillance.recv_timeout(ATTENTE_EVENEMENT),
        Ok(Changement::Notes)
    );
    assert!(!surveillance.par_scrutation());
}

#[test]
fn surveillance_par_scrutation() {
    let dossier = DossierTemporaire::nouveau();
    let nous = ouvrir(&dossier);
    let autre = ouvrir(&dossier);
    let surveillance = nous.surveiller_par_scrutation().unwrap();
    assert!(surveillance.par_scrutation());
    ajouter(&nous, "La nôtre");
    ajouter(&autre, "D'ailleurs");
    assert_eq!(
        surveillance.recv_timeout(ATTENTE_EVENEMENT),
        Ok(Changement::Notes)
    );
    // Une même valeur, même réécrite, n'est signalée qu'une fois.
    assert!(recus(&surveillance, Duration::from_millis(1500)).is_empty());
}

/// Un fichier qu'un autre programme tient au moment de la vérification (antivirus,
/// indexation) est revu au battement suivant : le changement n'est pas perdu faute d'une
/// nouvelle notification (FR-103).
#[cfg(windows)]
#[test]
fn surveillance_revoit_un_fichier_tenu_un_instant() {
    use std::os::windows::fs::OpenOptionsExt;
    const PARTAGE_SUPPRESSION: u32 = 0x4;

    let dossier = DossierTemporaire::nouveau();
    let nous = ouvrir(&dossier);
    let surveillance = nous.surveiller().unwrap();
    // Le fichier arrive par renommage alors qu'un autre le tient sans partage de lecture :
    // la vérification déclenchée par la notification ne peut pas le lire.
    let temporaire = dossier.chemin().join("corbeille-arrivee.tmp");
    fs::write(&temporaire, b"[]").unwrap();
    let tenu = fs::OpenOptions::new()
        .read(true)
        .share_mode(PARTAGE_SUPPRESSION)
        .open(&temporaire)
        .unwrap();
    fs::rename(&temporaire, nous.emplacement().corbeille()).unwrap();
    // Assez pour que la vérification ait lieu pendant qu'il est tenu (si la machine est si lente
    // qu'elle a lieu après, l'événement arrive aussi : le test ne peut pas échouer à tort).
    std::thread::sleep(surveillance::REGROUPEMENT * 4);
    drop(tenu);
    // Aucune nouvelle notification : seul le battement fait revoir le fichier.
    assert_eq!(
        surveillance.recv_timeout(ATTENTE_EVENEMENT),
        Ok(Changement::Corbeille)
    );
}

#[test]
fn surveillance_s_arrete_avec_l_abonnement() {
    let dossier = DossierTemporaire::nouveau();
    let nous = ouvrir(&dossier);
    drop(nous.surveiller().unwrap());
    // Rien à vérifier de l'extérieur, sinon que rien ne panique ni ne bloque.
    ajouter(&ouvrir(&dossier), "Après l'arrêt");
}

/// Retour de revue de FR-009 : l'empreinte est notée avant d'écrire ; pendant l'écriture B, le
/// fichier contient encore A, qui doit rester reconnu comme nôtre.
#[test]
fn surveillance_reconnait_nos_ecritures_rapprochees() {
    let dossier = DossierTemporaire::nouveau();
    let nous = ouvrir(&dossier);
    let surveillance = nous.surveiller().unwrap();
    let chemin = nous.emplacement().config();
    nous.noter_ecriture(Changement::Config, b"{\"a\":1}");
    ecrire_atomique(&chemin, b"{\"a\":1}").unwrap();
    nous.noter_ecriture(Changement::Config, b"{\"b\":2}"); // début de l'écriture B
    assert_eq!(recus(&surveillance, Duration::from_millis(800)), []);
    ecrire_atomique(&chemin, b"{\"b\":2}").unwrap();
    assert_eq!(recus(&surveillance, Duration::from_millis(800)), []);
    // Seules les 16 dernières écritures sont retenues : la plus ancienne redevient étrangère.
    for i in 0..16 {
        nous.noter_ecriture(Changement::Config, format!("{{\"n\":{i}}}").as_bytes());
    }
    ecrire_atomique(&chemin, b"{\"a\":1}").unwrap();
    assert_eq!(
        surveillance.recv_timeout(ATTENTE_EVENEMENT),
        Ok(Changement::Config)
    );
}

// ------------------------------------------------------------------ dette relevée par la revue (FR-096)

#[test]
fn principal_bien_forme_mais_indecodable_jamais_copie_sur_le_secours() {
    let dossier = DossierTemporaire::nouveau();
    let e = emplacement(&dossier);
    enregistrer(&e, &[note("Bonne")]).unwrap();
    enregistrer(&e, &[note("Suivante")]).unwrap();
    let secours = fs::read(e.secours()).unwrap();

    // Du JSON bien formé, mais pas un Note36Document.
    fs::write(e.donnees(), br#"{"items":5}"#).unwrap();
    enregistrer(&e, &[note("Neuve")]).unwrap();
    assert_eq!(
        fs::read(e.secours()).unwrap(),
        secours,
        "le .bak n'est pas remplacé"
    );
    let copies = fichiers_commencant_par(dossier.chemin(), "36note.json.illisible-");
    assert_eq!(copies.len(), 1);
    assert_eq!(fs::read(&copies[0]).unwrap(), br#"{"items":5}"#);

    // Même chose par une transaction du magasin.
    fs::write(e.donnees(), br#"{"items":5}"#).unwrap();
    let (magasin, chargement) = Magasin::ouvrir(e.clone()).unwrap();
    assert!(matches!(chargement, Chargement::DepuisSecours { .. }));
    ajouter(&magasin, "Par le magasin");
    assert_eq!(
        fs::read(e.secours()).unwrap(),
        secours,
        "le .bak n'est pas remplacé"
    );
}

#[test]
fn attentes_expirees_n_accumulent_pas_de_fils() {
    let dossier = DossierTemporaire::nouveau();
    let a = ouvrir(&dossier);
    let b = ouvrir(&dossier).avec_attente_verrou(Duration::from_millis(20));
    let garde = a.verrouiller().unwrap();
    for _ in 0..20 {
        assert!(matches!(b.verrouiller(), Err(ErreurMagasin::Occupe { .. })));
    }
    assert!(
        b.verrou_interne().fils_vivants() <= 1,
        "{} fils",
        b.verrou_interne().fils_vivants()
    );

    // Libéré pendant que personne n'attend : le fil en suspens le relâche aussitôt.
    drop(garde);
    let debut = Instant::now();
    while b.verrou_interne().fils_vivants() > 0 {
        assert!(
            debut.elapsed() < Duration::from_secs(10),
            "fil d'attente resté bloqué"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    drop(a.verrouiller().unwrap());
    // Et la demande suivante de B passe.
    let b = b.avec_attente_verrou(ATTENTE_VERROU);
    drop(b.verrouiller().unwrap());
    ajouter(&b, "Après les attentes");
}

#[test]
fn attente_en_suspens_reprise_par_la_demande_suivante() {
    let dossier = DossierTemporaire::nouveau();
    let a = ouvrir(&dossier);
    let b = ouvrir(&dossier).avec_attente_verrou(Duration::from_millis(50));
    let garde = a.verrouiller().unwrap();
    // L'ouverture du magasin a déjà pris (et rendu) le verrou : on compte à partir d'ici.
    let avant = b.verrou_interne().fils_lances();
    // Refus par délai écoulé (`Occupe`), pas par une erreur : seule une attente encore en cours
    // est mise en suspens (une erreur d'entrée-sortie expliquerait un nouveau fil plus bas).
    let premier = b.verrouiller();
    assert!(
        matches!(premier, Err(ErreurMagasin::Occupe { .. })),
        "{premier:?}"
    );
    let lances = || b.verrou_interne().fils_lances() - avant;
    assert_eq!(lances(), 1, "une attente lancée, mise en suspens");
    // Encore tenu : la demande suivante échoue aussi, mais sur la même attente.
    let second = b.verrouiller();
    assert!(matches!(second, Err(ErreurMagasin::Occupe { .. })), "{second:?}");
    assert_eq!(lances(), 1, "l'attente en suspens est reprise, aucun nouveau fil");
    assert!(b.verrou_interne().attente_en_suspens());
    // Le verrou n'est rendu qu'une fois l'attente reprise par la demande suivante (et non après
    // un délai fixe : sous forte charge, la demande pourrait arriver après, et l'attente,
    // n'ayant plus personne pour elle, relâcherait le verrou comme prévu — FR-103).
    let b = b.avec_attente_verrou(PATIENCE_SOUS_CHARGE);
    std::thread::scope(|portee| {
        portee.spawn(|| {
            let debut = Instant::now();
            while b.verrou_interne().attente_en_suspens() {
                assert!(debut.elapsed() < PATIENCE_SOUS_CHARGE, "attente jamais reprise");
                std::thread::sleep(Duration::from_millis(1));
            }
            drop(garde);
        });
        drop(b.verrouiller().unwrap());
    });
    assert_eq!(
        b.verrou_interne().fils_lances() - avant,
        1,
        "le verrou est obtenu par l'attente reprise, pas par un nouveau fil"
    );
    // Le fil d'attente se décompte juste après avoir signalé le verrou obtenu : attente bornée,
    // pas une lecture immédiate (course sous charge, relevée par la revue).
    let debut = Instant::now();
    while b.verrou_interne().fils_vivants() > 0 {
        assert!(
            debut.elapsed() < Duration::from_secs(10),
            "fil d'attente resté vivant"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Racine écrite par une version plus récente (numéro de format, champ que celle-ci ne connaît
/// pas) : réécrite telle quelle, comme les champs inconnus des notes.
#[test]
fn racine_du_fichier_conservee() {
    let dossier = DossierTemporaire::nouveau();
    let e = emplacement(&dossier);
    fs::create_dir_all(e.racine()).unwrap();
    let futur = r#"{"app":"36Note","version":2,"exportedAt":1,"items":[],"images":{},"futur":{"a":1}}"#;
    fs::write(e.donnees(), futur).unwrap();
    let relu = || -> serde_json::Value { serde_json::from_slice(&fs::read(e.donnees()).unwrap()).unwrap() };
    let nous = ouvrir(&dossier);
    ajouter(&nous, "Une");
    ajouter(&nous, "Deux");
    assert_eq!(
        (&relu()["version"], &relu()["futur"]["a"]),
        (&2.into(), &1.into())
    );
    assert_eq!(relu()["items"].as_array().unwrap().len(), 2);
    // Un autre programme change la racine : c'est la sienne qui est gardée.
    fs::write(e.donnees(), futur.replace(r#""a":1"#, r#""a":7"#)).unwrap();
    nous.lire().unwrap();
    ajouter(&nous, "Trois");
    assert_eq!(relu()["futur"]["a"], 7);
}

/// Sur une clé USB (FAT), les dates vont de 2 s en 2 s : deux écritures de même taille peuvent
/// porter la même. Le contenu fait foi tant que la date est toute fraîche.
#[test]
fn meme_taille_et_meme_date_arrondie() {
    let dossier = DossierTemporaire::nouveau();
    let nous = ouvrir(&dossier);
    let autre = ouvrir(&dossier);
    let chemin = nous.emplacement().donnees();
    let secondes = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let arrondie = SystemTime::UNIX_EPOCH + Duration::from_secs(secondes / 2 * 2);
    let dater = || {
        let fichier = fs::OpenOptions::new().write(true).open(&chemin).unwrap();
        fichier.set_modified(arrondie).unwrap();
    };
    ajouter(&autre, "Lundi");
    dater();
    assert_eq!(nous.lire().unwrap()[0].title, "Lundi");
    autre
        .modifier(|base| {
            base[0].title = "Mardi".into();
            Ok::<_, ErreurMagasin>(())
        })
        .unwrap();
    dater();
    assert_eq!(nous.lire().unwrap()[0].title, "Mardi");

    // Date assez ancienne au moment de la lecture : elle suffit, le fichier n'est plus relu.
    let ancienne = arrondie - Duration::from_secs(60);
    let fichier = fs::OpenOptions::new().write(true).open(&chemin).unwrap();
    fichier.set_modified(ancienne).unwrap();
    drop(fichier);
    nous.lire().unwrap();
    let depart = nous.relectures();
    nous.lire().unwrap();
    assert_eq!(nous.relectures(), depart);
}

#[test]
fn lire_ne_relit_pas_un_fichier_inchange() {
    let dossier = DossierTemporaire::nouveau();
    let nous = ouvrir(&dossier);
    ajouter(&nous, "Une");
    let depart = nous.relectures();
    for _ in 0..5 {
        assert_eq!(nous.lire().unwrap().len(), 1);
    }
    assert_eq!(
        nous.relectures(),
        depart,
        "taille et date inchangées : aucune relecture"
    );

    ajouter(&ouvrir(&dossier), "Deux");
    assert_eq!(nous.lire().unwrap().len(), 2, "changement vu");
    assert_eq!(nous.relectures(), depart + 1);
    assert_eq!(nous.lire().unwrap().len(), 2);
    assert_eq!(nous.relectures(), depart + 1);
}

#[test]
fn passage_par_le_secours_signale() {
    let dossier = DossierTemporaire::nouveau();
    let nous = ouvrir(&dossier);
    ajouter(&nous, "Sauvée");
    ajouter(&nous, "Perdue");
    let surveillance = nous.surveiller().unwrap();

    assert_eq!(nous.reprise_du_secours(), None);
    fs::write(nous.emplacement().donnees(), b"{abime").unwrap();
    assert_eq!(nous.lire().unwrap()[0].title, "Sauvée");
    // Retenu jusqu'à ce que l'utilisateur le sache, pour qui n'est pas abonné.
    assert!(matches!(
        nous.reprise_du_secours(),
        Some(Chargement::DepuisSecours {
            copie_illisible: Some(_)
        })
    ));
    nous.noter_reprise_signalee();
    assert_eq!(nous.reprise_du_secours(), None);
    let fin = Instant::now() + ATTENTE_EVENEMENT;
    let mut vu = false;
    while let Some(reste) = fin.checked_duration_since(Instant::now()) {
        match surveillance.recv_timeout(reste) {
            Ok(Changement::DonneesDepuisSecours) => {
                vu = true;
                break;
            }
            Ok(_) => {}
            Err(_) => break,
        }
    }
    assert!(vu, "alerte DonneesDepuisSecours attendue");

    // Par une transaction aussi.
    let autre = ouvrir(&dossier);
    let surveillance = autre.surveiller().unwrap();
    fs::write(autre.emplacement().donnees(), br#"{"items":"non"}"#).unwrap();
    ajouter(&autre, "Reprise");
    assert!(
        surveillance
            .try_iter()
            .any(|c| c == Changement::DonneesDepuisSecours),
        "signalé dès le retour de modifier"
    );
}

#[test]
fn transaction_imbriquee_echoue_sans_bloquer() {
    let dossier = DossierTemporaire::nouveau();
    let nous = ouvrir(&dossier);
    let interieur = nous
        .modifier(|base| {
            base.push(note("Extérieure"));
            Ok::<_, ErreurMagasin>(nous.modifier(|base| {
                base.push(note("Intérieure"));
                Ok::<_, ErreurMagasin>(())
            }))
        })
        .unwrap();
    // Refus immédiat, prouvé sans chronomètre : l'erreur dit n'avoir attendu aucun délai.
    assert!(
        matches!(interieur, Err(ErreurMagasin::Occupe { attente }) if attente.is_zero()),
        "{interieur:?}"
    );
    assert!(nous.lire_fichier::<crate::donnees_pc::Config>().is_ok());
    ajouter(&nous, "Suivante");
    let titres: Vec<String> = nous.lire().unwrap().iter().map(|i| i.title.clone()).collect();
    assert_eq!(titres, ["Extérieure", "Suivante"]);
}
