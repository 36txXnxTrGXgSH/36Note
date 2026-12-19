//! Tests du dossier des notes au choix (D-051, FR-124). Tout se passe dans des dossiers
//! temporaires ; `APPDATA` est simulé par paramètre, jamais par la vraie variable.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use super::*;
use crate::essais::{DossierTemporaire, note};
use crate::journal_ia::{Ecriture, JournalIa};
use crate::magasin::{Alerte, Emplacement, Origine, Presence, Resolution, lire_repere};
use crate::operations::Operations;
use crate::trousseau::Trousseau;

/// Un faux `%APPDATA%` et, à côté, des dossiers « disques » où ranger des notes.
struct Banc {
    racine: DossierTemporaire,
}

impl Banc {
    fn nouveau() -> Self {
        Self {
            racine: DossierTemporaire::nouveau(),
        }
    }

    fn appdata(&self) -> PathBuf {
        let a = self.racine.chemin().join("AppData");
        fs::create_dir_all(&a).unwrap();
        a
    }

    fn defaut(&self) -> PathBuf {
        self.appdata().join("36Note")
    }

    fn disque(&self, nom: &str) -> PathBuf {
        let d = self.racine.chemin().join(nom);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn resoudre(&self) -> Resolution {
        Emplacement::resoudre(None, Some(OsString::from(self.appdata()))).unwrap()
    }
}

/// Un magasin dans `dossier` avec deux notes, une image, un état de synchro et une ligne du
/// journal de l'IA.
fn remplir(dossier: &Path) -> Magasin {
    let (magasin, _) = Magasin::ouvrir(Emplacement::dans(dossier)).unwrap();
    let trousseau = Trousseau::nouveau();
    let ops = Operations::new(&magasin, &trousseau);
    let id = ops
        .creer_note(None, "Note inventée", 0, note("a").blocks)
        .unwrap();
    ops.creer_note(None, "Autre note inventée", 0, note("b").blocks)
        .unwrap();
    let apres = magasin.lire().unwrap().iter().find(|i| i.id == id).cloned();
    JournalIa::new(&magasin)
        .noter(Ecriture {
            client: "Client inventé".into(),
            outil: "creer_note".into(),
            cible: id,
            resume: "créée".into(),
            avant: None,
            apres,
            id_entree_corbeille: None,
        })
        .unwrap();
    fs::write(
        dossier.join("images").join("image-inventee.img"),
        vec![7u8; 3 * 1024 * 1024 + 5],
    )
    .unwrap();
    fs::create_dir_all(dossier.join("sync").join("source-inventee")).unwrap();
    fs::write(
        dossier.join("sync").join("source-inventee").join("registre.json"),
        b"{}",
    )
    .unwrap();
    magasin
}

/// Tout le contenu d'un dossier (chemin relatif → octets ; un dossier finit par `\`), sans les
/// fichiers non copiés.
fn contenu(dossier: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut tout = BTreeMap::new();
    let mut a_voir = vec![PathBuf::new()];
    while let Some(rel) = a_voir.pop() {
        for e in fs::read_dir(dossier.join(&rel)).unwrap().flatten() {
            let r = rel.join(e.file_name());
            if rel.as_os_str().is_empty() && NON_COPIES.iter().any(|n| e.file_name() == *n) {
                continue;
            }
            if e.file_type().unwrap().is_dir() {
                tout.insert(r.join(""), Vec::new());
                a_voir.push(r);
            } else {
                tout.insert(r, fs::read(e.path()).unwrap());
            }
        }
    }
    tout
}

fn noms(dossier: &Path) -> Vec<String> {
    let mut n: Vec<String> = fs::read_dir(dossier)
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    n.sort();
    n
}

fn date() -> SystemTime {
    // 19 décembre 2026, midi UTC.
    UNIX_EPOCH + Duration::from_secs(1_797_681_600)
}

fn toujours(_: &Avancement) -> bool {
    true
}

// ------------------------------------------------------------------ ordre de priorité

#[test]
fn ordre_de_priorite() {
    let banc = Banc::nouveau();
    let appdata = Some(OsString::from(banc.appdata()));

    // Rien : %APPDATA%\36Note.
    let r = banc.resoudre();
    assert_eq!(r.emplacement.racine(), banc.defaut());
    assert_eq!((r.origine, r.alerte.clone()), (Origine::ParDefaut, None));
    assert_eq!(r.dossier_par_defaut.as_deref(), Some(banc.defaut().as_path()));

    // Repère vers un dossier existant : il l'emporte.
    let choisi = banc.disque("E-notes");
    ecrire_repere(&banc.defaut(), &choisi).unwrap();
    let r = banc.resoudre();
    assert_eq!(r.emplacement.racine(), choisi);
    assert_eq!((r.origine, r.alerte.clone()), (Origine::Repere, None));
    assert_eq!(
        lire_repere(&banc.defaut().join(FICHIER_REPERE)),
        Ok(Some(choisi.clone()))
    );

    // NOTE36_DONNEES l'emporte sur tout.
    let essai = banc.disque("essai");
    let r = Emplacement::resoudre(Some(essai.clone().into()), appdata.clone()).unwrap();
    assert_eq!(
        (r.emplacement.racine(), r.origine),
        (essai.as_path(), Origine::Variable)
    );
    assert_eq!(
        Emplacement::depuis_variables(None, appdata).unwrap().racine(),
        choisi,
        "depuis_variables suit la même règle"
    );

    // Repère vers le dossier par défaut lui-même : par défaut.
    ecrire_repere(&banc.defaut(), &banc.defaut()).unwrap();
    assert_eq!(banc.resoudre().origine, Origine::ParDefaut);
}

#[test]
fn dossier_introuvable_repli_sans_rien_creer() {
    let banc = Banc::nouveau();
    let absent = banc.racine.chemin().join("Disque-debranche").join("Notes");
    ecrire_repere(&banc.defaut(), &absent).unwrap();
    let r = banc.resoudre();
    assert_eq!(r.emplacement.racine(), banc.defaut());
    assert_eq!(r.origine, Origine::ParDefaut);
    assert_eq!(
        r.alerte,
        Some(Alerte::DossierIntrouvable {
            dossier: absent.clone()
        })
    );
    let message = r.alerte.unwrap().to_string();
    assert!(
        message.contains("introuvable") && message.contains("rien n'a été créé"),
        "{message}"
    );
    assert!(
        !absent.exists() && !absent.parent().unwrap().exists(),
        "aucun dossier créé"
    );
    // Le repère est gardé tel quel (le disque peut revenir).
    assert_eq!(lire_repere(&banc.defaut().join(FICHIER_REPERE)), Ok(Some(absent)));
}

#[test]
fn repere_illisible_ou_relatif() {
    let banc = Banc::nouveau();
    fs::create_dir_all(banc.defaut()).unwrap();
    for (octets, attendu) in [
        (&b"pas du json"[..], "JSON"),
        (&br#"{"dossier": ""}"#[..], "aucun dossier"),
        (&br#"{"dossier": "Notes\\relatif"}"#[..], "chemin complet"),
    ] {
        fs::write(banc.defaut().join(FICHIER_REPERE), octets).unwrap();
        let r = banc.resoudre();
        assert_eq!(r.emplacement.racine(), banc.defaut());
        match r.alerte {
            Some(Alerte::RepereIllisible { raison, .. }) => {
                assert!(raison.contains(attendu), "{raison}");
            }
            autre => panic!("{autre:?}"),
        }
    }
}

#[test]
fn changement_interrompu_acheve_a_la_lecture() {
    // Parti du dossier par défaut : `36Note` renommé, `36Note.repere` pas encore.
    let banc = Banc::nouveau();
    let nouveau = banc.disque("F-notes");
    let en_cours = avec_suffixe(&banc.defaut(), SUFFIXE_REPERE_EN_COURS);
    ecrire_repere(&en_cours, &nouveau).unwrap();
    let r = banc.resoudre();
    assert_eq!(r.emplacement.racine(), nouveau);
    assert!(banc.defaut().join(FICHIER_REPERE).is_file() && !en_cours.exists());

    // Retour au dossier par défaut : `36Note` mis de côté, `36Note.retour` pas encore renommé.
    let banc = Banc::nouveau();
    let retour = avec_suffixe(&banc.defaut(), SUFFIXE_RETOUR);
    fs::create_dir_all(&retour).unwrap();
    fs::write(retour.join(FICHIER_DONNEES), b"{}").unwrap();
    let r = banc.resoudre();
    assert_eq!(r.emplacement.racine(), banc.defaut());
    assert!(banc.defaut().join(FICHIER_DONNEES).is_file() && !retour.exists());
}

// ------------------------------------------------------------------ analyse du choix

#[test]
fn analyse_utiliser_deplacer_sous_dossier() {
    let banc = Banc::nouveau();
    let actuel = banc.disque("actuel");
    fs::write(actuel.join(FICHIER_DONNEES), b"{}").unwrap();

    // Dossier vide : les notes y vont.
    let vide = banc.disque("vide");
    assert_eq!(
        analyser(&actuel, &vide, None, &[]).unwrap(),
        Choix::Deplacer(vide.clone())
    );
    // Dossier déjà 36Note : l'utiliser, sans copie.
    let existant = banc.disque("existant");
    fs::write(existant.join(FICHIER_DONNEES), b"{}").unwrap();
    assert_eq!(
        analyser(&actuel, &existant, None, &[]).unwrap(),
        Choix::Utiliser(existant)
    );
    // Dossier qui contient un `36Note` avec des notes : celui-là.
    let parent = banc.disque("parent");
    fs::create_dir_all(parent.join("36Note")).unwrap();
    fs::write(
        parent.join("36Note").join(format!("{FICHIER_DONNEES}.bak")),
        b"{}",
    )
    .unwrap();
    assert_eq!(
        analyser(&actuel, &parent, None, &[]).unwrap(),
        Choix::Utiliser(parent.join("36Note"))
    );
    // Dossier non vide sans notes : dans un sous-dossier `36Note`.
    let documents = banc.disque("Documents");
    fs::write(documents.join("lettre.txt"), b"invente").unwrap();
    assert_eq!(
        analyser(&actuel, &documents, None, &[]).unwrap(),
        Choix::Deplacer(documents.join("36Note"))
    );
    // … sauf si ce sous-dossier existe et contient autre chose.
    fs::create_dir_all(documents.join("36Note")).unwrap();
    fs::write(documents.join("36Note").join("autre.txt"), b"invente").unwrap();
    assert!(matches!(
        analyser(&actuel, &documents, None, &[]),
        Err(ErreurDeplacement::CibleOccupee(_))
    ));
    // Le dossier par défaut, qui ne porte que le repère : les notes y reviennent.
    ecrire_repere(&banc.defaut(), &actuel).unwrap();
    assert_eq!(
        analyser(&actuel, &banc.defaut(), Some(&banc.defaut()), &[]).unwrap(),
        Choix::Deplacer(banc.defaut())
    );
    // Introuvable.
    assert!(matches!(
        analyser(&actuel, &banc.racine.chemin().join("absent"), None, &[]),
        Err(ErreurDeplacement::Introuvable(_))
    ));
}

#[test]
fn refus_dans_l_ancien_l_inverse_le_meme_et_le_systeme() {
    let banc = Banc::nouveau();
    let actuel = banc.disque("actuel");
    fs::write(actuel.join(FICHIER_DONNEES), b"{}").unwrap();
    // Un sous-dossier vide de l'actuel.
    let dedans = actuel.join("sous");
    fs::create_dir_all(&dedans).unwrap();
    assert!(matches!(
        analyser(&actuel, &dedans, None, &[]),
        Err(ErreurDeplacement::DansLActuel)
    ));
    // Le dossier actuel lui-même.
    assert!(matches!(
        analyser(&actuel, &actuel, None, &[]),
        Err(ErreurDeplacement::MemeDossier)
    ));
    // Le dossier choisi (qui a des notes) contient l'actuel.
    let enveloppe = banc.disque("enveloppe");
    fs::write(enveloppe.join(FICHIER_DONNEES), b"{}").unwrap();
    let interieur = enveloppe.join("profond").join("notes");
    fs::create_dir_all(&interieur).unwrap();
    fs::write(interieur.join(FICHIER_DONNEES), b"{}").unwrap();
    assert!(matches!(
        analyser(&interieur, &enveloppe, None, &[]),
        Err(ErreurDeplacement::ContientLActuel)
    ));
    // Dossier du système.
    let systeme = banc.disque("Windows");
    let choisi = systeme.join("Temp");
    fs::create_dir_all(&choisi).unwrap();
    assert!(matches!(
        analyser(&actuel, &choisi, None, std::slice::from_ref(&systeme)),
        Err(ErreurDeplacement::DossierSysteme(s)) if s == systeme
    ));
}

/// Revue FR-124 : le même dossier sous un autre nom (partage administratif local
/// `\\localhost\C$`, comme un lecteur réseau et son chemin UNC) est reconnu ; sinon les notes
/// étaient copiées dans leur propre dossier, puis emportées par son renommage, et 36Note
/// redémarrait sur un dossier introuvable.
#[test]
fn meme_dossier_sous_un_autre_nom_refuse() {
    let banc = Banc::nouveau();
    let actuel = banc.disque("actuel");
    fs::write(actuel.join(FICHIER_DONNEES), b"{}").unwrap();
    fs::create_dir_all(actuel.join("sous")).unwrap();
    let par_le_partage = |chemin: &Path| {
        let texte = chemin.to_string_lossy().into_owned();
        let (lecteur, reste) = texte.split_once(":\\")?;
        let unc = PathBuf::from(format!(r"\\localhost\{lecteur}$\{reste}"));
        unc.is_dir().then_some(unc)
    };
    let Some(sous) = par_le_partage(&actuel.join("sous")) else {
        eprintln!("partage administratif local inaccessible : essai sauté");
        return;
    };
    let actuel_unc = par_le_partage(&actuel).unwrap();
    assert!(matches!(
        analyser(&actuel, &sous, None, &[]),
        Err(ErreurDeplacement::DansLActuel)
    ));
    assert!(matches!(
        analyser(&actuel, &actuel_unc, None, &[]),
        Err(ErreurDeplacement::MemeDossier)
    ));
    // L'inverse : les notes actuelles sont dans un sous-dossier du dossier choisi (qui a des
    // notes), vu par le partage.
    let interieur = actuel.join("sous").join("notes");
    fs::create_dir_all(&interieur).unwrap();
    assert!(matches!(
        analyser(&interieur, &actuel_unc, None, &[]),
        Err(ErreurDeplacement::ContientLActuel)
    ));
    // Aucun témoin laissé derrière.
    assert!(noms(&actuel).iter().all(|n| !n.contains("temoin")));
    assert!(noms(&interieur).is_empty());
}

#[test]
fn nuage_reconnu() {
    for (chemin, service) in [
        (r"E:\Users\Invente\OneDrive\Notes", Some("OneDrive")),
        (r"E:\Users\Invente\OneDrive - Entreprise\Notes", Some("OneDrive")),
        (r"F:\Dropbox\36Note", Some("Dropbox")),
        (r"G:\Mon Drive\36Note", Some("Google Drive")),
        (r"E:\Sauvegardes\36Note", None),
    ] {
        assert_eq!(dans_le_nuage(Path::new(chemin)), service, "{chemin}");
    }
    assert!(AVERTISSEMENT_NUAGE.contains("deux PC"));
}

#[test]
fn nom_de_l_ancien_dossier() {
    let banc = Banc::nouveau();
    let notes = banc.disque("36Note");
    let premier = nom_ancien(&notes, date());
    assert_eq!(premier.file_name().unwrap(), "36Note.ancien-2026-12-19");
    fs::create_dir_all(&premier).unwrap();
    assert_eq!(
        nom_ancien(&notes, date()).file_name().unwrap(),
        "36Note.ancien-2026-12-19-2"
    );
}

// ------------------------------------------------------------------ copie et bascule

#[test]
fn deplacer_copie_verifie_puis_renomme() {
    let banc = Banc::nouveau();
    let ancien = banc.disque("E-anciennes");
    let magasin = remplir(&ancien);
    ecrire_repere(&banc.defaut(), &ancien).unwrap();
    let avant = contenu(&ancien);
    let nouveau = banc.disque("F-nouvelles");

    let choix = analyser(&ancien, &nouveau, Some(&banc.defaut()), &[]).unwrap();
    assert_eq!(choix, Choix::Deplacer(nouveau.clone()));
    let mut vus = Vec::new();
    let pret = preparer(
        &magasin,
        Bascule::nouvelle(&banc.defaut(), &ancien, &choix),
        &mut |a| {
            vus.push(*a);
            true
        },
    )
    .unwrap();
    // Progression : copie puis vérification, jusqu'au bout.
    let fin_copie = vus.iter().rfind(|a| !a.verification).unwrap();
    assert_eq!(fin_copie.fichiers, fin_copie.total_fichiers);
    assert_eq!(fin_copie.octets, fin_copie.total_octets);
    let fin = vus.last().unwrap();
    assert!(fin.verification && fin.octets == fin.total_octets);

    // Copie identique (sans verrous ni repère), ancien dossier intact, repère posé.
    assert_eq!(contenu(&nouveau), avant);
    assert!(!nouveau.join("36note.lock").exists() && !nouveau.join(FICHIER_PRESENCE).exists());
    assert_eq!(contenu(&ancien), avant, "aucun écrit dans l'ancien dossier");
    assert_eq!(banc.resoudre().emplacement.racine(), nouveau);
    assert!(
        noms(banc.racine.chemin()).iter().all(|n| !n.contains(".copie-")),
        "temporaire renommé"
    );

    drop(magasin);
    let rapport = pret.fermer(date());
    assert!(rapport.effectif, "{rapport:?}");
    let garde = rapport.ancien_garde.clone().unwrap();
    assert_eq!(garde.file_name().unwrap(), "E-anciennes.ancien-2026-12-19");
    assert!(!ancien.exists(), "renommé, jamais effacé");
    assert_eq!(contenu(&garde), avant);
    // Le nouveau dossier s'ouvre avec les mêmes notes.
    let (rouvert, _) = Magasin::ouvrir(Emplacement::dans(&nouveau)).unwrap();
    assert_eq!(rouvert.lire().unwrap().len(), 2);
}

#[test]
fn partir_du_dossier_par_defaut() {
    let banc = Banc::nouveau();
    let defaut = banc.defaut();
    fs::create_dir_all(&defaut).unwrap();
    let magasin = remplir(&defaut);
    let avant = contenu(&defaut);
    let nouveau = banc.disque("E-notes");
    let choix = analyser(&defaut, &nouveau, Some(&defaut), &[]).unwrap();
    let pret = preparer(
        &magasin,
        Bascule::nouvelle(&defaut, &defaut, &choix),
        &mut toujours,
    )
    .unwrap();
    // Tant que l'application tourne : le dossier par défaut est intact, toujours suivi.
    assert_eq!(contenu(&defaut), avant);
    assert_eq!(banc.resoudre().emplacement.racine(), defaut);

    drop(magasin);
    let rapport = pret.fermer(date());
    assert!(rapport.effectif, "{rapport:?}");
    assert_eq!(
        noms(&defaut),
        vec![FICHIER_REPERE.to_owned()],
        "36Note ne porte plus que le repère"
    );
    assert_eq!(contenu(&rapport.ancien_garde.unwrap()), avant);
    let r = banc.resoudre();
    assert_eq!(
        (r.emplacement.racine(), r.origine),
        (nouveau.as_path(), Origine::Repere)
    );
    assert_eq!(contenu(&nouveau), avant);
}

#[test]
fn revenir_au_dossier_par_defaut() {
    let banc = Banc::nouveau();
    let ancien = banc.disque("E-notes");
    let magasin = remplir(&ancien);
    ecrire_repere(&banc.defaut(), &ancien).unwrap();
    let avant = contenu(&ancien);
    let defaut = banc.defaut();
    let choix = analyser(&ancien, &defaut, Some(&defaut), &[]).unwrap();
    assert_eq!(choix, Choix::Deplacer(defaut.clone()));
    let pret = preparer(
        &magasin,
        Bascule::nouvelle(&defaut, &ancien, &choix),
        &mut toujours,
    )
    .unwrap();
    // Le dossier par défaut porte maintenant les notes, sans repère.
    assert_eq!(contenu(&defaut), avant);
    assert!(!defaut.join(FICHIER_REPERE).exists());
    assert_eq!(banc.resoudre().origine, Origine::ParDefaut);
    assert_eq!(noms(&banc.appdata()), vec!["36Note".to_owned()]);

    drop(magasin);
    let rapport = pret.fermer(date());
    assert_eq!(contenu(&rapport.ancien_garde.unwrap()), avant);
    assert!(!ancien.exists());
}

#[test]
fn utiliser_des_notes_existantes_sans_copie() {
    let banc = Banc::nouveau();
    let defaut = banc.defaut();
    fs::create_dir_all(&defaut).unwrap();
    let magasin = remplir(&defaut);
    let avant = contenu(&defaut);
    let autre = banc.disque("autres-notes");
    drop(remplir(&autre));
    let autres = contenu(&autre);
    let choix = analyser(&defaut, &autre, Some(&defaut), &[]).unwrap();
    assert_eq!(choix, Choix::Utiliser(autre.clone()));
    let bascule = Bascule::nouvelle(&defaut, &defaut, &choix);
    assert_eq!(bascule.copie_vers().unwrap(), None);
    let pret = preparer(&magasin, bascule, &mut |_| panic!("aucune copie")).unwrap();
    drop(magasin);
    let rapport = pret.fermer(date());
    assert_eq!(rapport.ancien_garde, None, "rien n'est renommé");
    assert_eq!(banc.resoudre().emplacement.racine(), autre);
    assert_eq!(contenu(&autre), autres);
    // Le dossier par défaut garde ses notes (le repère n'est pas compté dans `contenu`).
    assert_eq!(contenu(&defaut), avant);
}

/// Annulation ou panne au milieu de la copie : rien ne change.
#[test]
fn echec_au_milieu_rien_ne_change() {
    let banc = Banc::nouveau();
    let ancien = banc.disque("E-notes");
    let magasin = remplir(&ancien);
    let avant = contenu(&ancien);
    let nouveau = banc.racine.chemin().join("F-nouvelles");
    let choix = Choix::Deplacer(nouveau.clone());
    let verifier_rien = |quand: &str| {
        assert!(!nouveau.exists(), "{quand} : cible absente");
        assert!(
            noms(banc.racine.chemin()).iter().all(|n| !n.contains(".copie-")),
            "{quand} : temporaire effacé"
        );
        assert!(
            !banc.defaut().join(FICHIER_REPERE).exists(),
            "{quand} : repère non écrit"
        );
        assert_eq!(contenu(&ancien), avant, "{quand} : ancien intact");
    };

    // Annulée après le premier fichier.
    let mut fichiers_vus = 0;
    let erreur = preparer(
        &magasin,
        Bascule::nouvelle(&banc.defaut(), &ancien, &choix),
        &mut |a| {
            fichiers_vus = a.fichiers;
            a.fichiers < 1
        },
    )
    .unwrap_err();
    assert!(matches!(erreur, ErreurDeplacement::Annule), "{erreur}");
    assert_eq!(fichiers_vus, 1);
    verifier_rien("annulation");

    // Panne de lecture : un fichier de l'ancien dossier tenu par un autre programme.
    let tenu = fs::File::open(ancien.join("images").join("image-inventee.img")).unwrap();
    tenu.lock().unwrap();
    let erreur = preparer(
        &magasin,
        Bascule::nouvelle(&banc.defaut(), &ancien, &choix),
        &mut toujours,
    )
    .unwrap_err();
    assert!(matches!(erreur, ErreurDeplacement::Io { .. }), "{erreur}");
    drop(tenu);
    verifier_rien("panne");

    // Et l'on peut réessayer : tout passe.
    assert!(
        preparer(
            &magasin,
            Bascule::nouvelle(&banc.defaut(), &ancien, &choix),
            &mut toujours
        )
        .is_ok()
    );
}

#[test]
fn autre_processus_present_refus() {
    let banc = Banc::nouveau();
    let ancien = banc.disque("E-notes");
    let magasin = remplir(&ancien);
    let avant = contenu(&ancien);
    let nouveau = banc.disque("F-nouvelles");
    // Un autre 36Note (ou le connecteur IA) est présent dans l'ancien dossier.
    let autre = Presence::annoncer(magasin.emplacement()).unwrap();
    let choix = analyser(&ancien, &nouveau, Some(&banc.defaut()), &[]).unwrap();
    let erreur = preparer(
        &magasin,
        Bascule::nouvelle(&banc.defaut(), &ancien, &choix),
        &mut |_| panic!("aucune copie"),
    )
    .unwrap_err();
    assert!(matches!(erreur, ErreurDeplacement::Occupe), "{erreur}");
    assert!(erreur.to_string().contains("connecteur IA"));
    assert!(fs::read_dir(&nouveau).unwrap().next().is_none());
    assert!(!banc.defaut().join(FICHIER_REPERE).exists());
    assert_eq!(contenu(&ancien), avant);
    drop(autre);

    // Pendant un changement (exclusivité tenue), personne ne peut s'installer dans l'ancien.
    let pret = preparer(
        &magasin,
        Bascule::nouvelle(&banc.defaut(), &ancien, &choix),
        &mut toujours,
    )
    .unwrap();
    assert!(matches!(
        Presence::annoncer(magasin.emplacement()),
        Err(ErreurMagasin::ChangementEnCours)
    ));
    drop(magasin);
    drop(pret);
}

#[test]
fn reste_d_un_retour_interrompu_refuse() {
    let banc = Banc::nouveau();
    let ancien = banc.disque("E-notes");
    let retour = avec_suffixe(&banc.defaut(), SUFFIXE_RETOUR);
    fs::create_dir_all(&retour).unwrap();
    ecrire_repere(&banc.defaut(), &ancien).unwrap();
    let bascule = Bascule::nouvelle(&banc.defaut(), &ancien, &Choix::Deplacer(banc.defaut()));
    assert!(matches!(
        bascule.copie_vers(),
        Err(ErreurDeplacement::ResteInterrompu(r)) if r == retour
    ));
}

/// Aucun fichier du dossier des données ne contient son propre chemin : une fois copié
/// ailleurs, rien ne désigne plus l'ancien dossier (journal de l'IA, corbeille, réglages…).
#[test]
fn aucun_chemin_absolu_du_dossier_dans_ses_fichiers() {
    let banc = Banc::nouveau();
    let dossier = banc.disque("Notes-inventees");
    let magasin = remplir(&dossier);
    let trousseau = Trousseau::nouveau();
    let ops = Operations::new(&magasin, &trousseau);
    let id = ops.creer_note(None, "À jeter", 0, Vec::new()).unwrap();
    ops.supprimer(&id, crate::corbeille::Origine::Application)
        .unwrap();
    assert!(dossier.join("corbeille.json").is_file());
    let racine = dossier.to_string_lossy().to_lowercase();
    let formes = [
        racine.clone(),
        racine.replace('\\', "\\\\"),
        racine.replace('\\', "/"),
        "notes-inventees".to_owned(),
    ];
    for (fichier, octets) in contenu(&dossier) {
        let texte = String::from_utf8_lossy(&octets).to_lowercase();
        for forme in &formes {
            assert!(
                !texte.contains(forme.as_str()),
                "{} cite « {forme} »",
                fichier.display()
            );
        }
    }
}
