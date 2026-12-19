//! Sources et registre de synchronisation (FR-076). Données inventées, dossier temporaire.

use std::fs;
use std::path::PathBuf;

use note36_core::magasin::Emplacement;
use note36_core::modele::Block;

use super::*;

struct Banc {
    racine: PathBuf,
    magasin: Magasin,
}

impl Banc {
    fn nouveau() -> Self {
        let racine = std::env::temp_dir().join(format!(
            "note36-registre-essai-{}",
            note36_core::modele::nouvel_id()
        ));
        fs::create_dir_all(&racine).unwrap();
        let (magasin, _) = Magasin::ouvrir(Emplacement::dans(&racine)).unwrap();
        Self { racine, magasin }
    }

    fn sync(&self) -> PathBuf {
        self.racine.join("sync")
    }

    fn source(&self, genre: &str) -> Source {
        let source = Source::nouvelle(genre, "Téléphone de Gaspard");
        ajouter_source(&self.magasin, source.clone()).unwrap();
        source
    }
}

impl Drop for Banc {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.racine);
    }
}

fn note(id: &str, texte: &str) -> Item {
    Item {
        id: id.into(),
        title: format!("Note {id}"),
        blocks: vec![Block {
            text: texte.into(),
            ..Block::default()
        }],
        ..Item::default()
    }
}

#[test]
fn sources_declarees_relues_et_format_du_fichier() {
    let banc = Banc::nouveau();
    assert!(lire_sources(&banc.magasin).unwrap().is_empty());
    let mut telephone = Source::nouvelle(TYPE_TELEPHONE, "Téléphone · câble USB");
    telephone.adresse = Some("127.0.0.1:8037".into());
    let mut dossier = Source::nouvelle(TYPE_DOSSIER, "OneDrive");
    dossier.chemin = Some("E:/Partage/36Note".into());
    ajouter_source(&banc.magasin, telephone.clone()).unwrap();
    ajouter_source(&banc.magasin, dossier.clone()).unwrap();
    assert_eq!(lire_sources(&banc.magasin).unwrap(), [telephone.clone(), dossier]);

    let brut: Value = serde_json::from_slice(&fs::read(banc.sync().join(FICHIER_SOURCES)).unwrap()).unwrap();
    let premier = &brut.as_array().unwrap()[0];
    assert_eq!(premier["type"], "telephone");
    assert_eq!(premier["adresse"], "127.0.0.1:8037");
    assert_eq!(premier["portee"], "base");
    assert!(premier.get("chemin").is_none());

    assert!(matches!(
        ajouter_source(&banc.magasin, telephone),
        Err(ErreurRegistre::SourceExistante(_))
    ));
    assert!(matches!(
        ajouter_source(&banc.magasin, Source::nouvelle("bluetooth", "?")),
        Err(ErreurRegistre::TypeInconnu(_))
    ));
    let mut evasion = Source::nouvelle(TYPE_DOSSIER, "?");
    evasion.id = "../evasion".into();
    assert!(matches!(
        ajouter_source(&banc.magasin, evasion),
        Err(ErreurRegistre::IdentifiantInvalide(_))
    ));
}

#[test]
fn champs_inconnus_des_sources_et_du_registre_gardes() {
    let banc = Banc::nouveau();
    fs::create_dir_all(banc.sync()).unwrap();
    fs::write(
        banc.sync().join(FICHIER_SOURCES),
        r#"[{"id":"s-1","type":"telephone","nom":"Ancien","futur":{"a":1}}]"#,
    )
    .unwrap();
    let sources = lire_sources(&banc.magasin).unwrap();
    assert_eq!(sources[0].portee, PORTEE_BASE);
    assert_eq!(sources[0].extra["futur"]["a"], 1);
    ajouter_source(&banc.magasin, Source::nouvelle(TYPE_DOSSIER, "Clé USB")).unwrap();
    let brut: Value = serde_json::from_slice(&fs::read(banc.sync().join(FICHIER_SOURCES)).unwrap()).unwrap();
    assert_eq!(brut[0]["futur"]["a"], 1);

    fs::create_dir_all(banc.sync().join("s-1")).unwrap();
    fs::write(
        banc.sync().join("s-1").join(FICHIER_REGISTRE),
        r#"{"format":1,"elements":{},"plus":"tard"}"#,
    )
    .unwrap();
    enregistrer_accord(&banc.magasin, "s-1", &[note("n1", "a")], 10).unwrap();
    assert_eq!(lire_registre(&banc.magasin, "s-1").unwrap().extra["plus"], "tard");
}

#[test]
fn accord_enregistre_puis_relu_avec_ses_bases() {
    let banc = Banc::nouveau();
    let source = banc.source(TYPE_TELEPHONE);
    assert_eq!(
        lire_registre(&banc.magasin, &source.id).unwrap(),
        Registre::default()
    );
    assert_eq!(lire_base(&banc.magasin, &source.id, "n1").unwrap(), None);

    let protegee = Item {
        id: "p1".into(),
        lock_owner_id: Some("p1".into()),
        encrypted: Some("Q2hpZmZyZUludmVudGU=".into()),
        ..Item::default()
    };
    let accordes = [note("n1", "premier"), note("n2", "second"), protegee.clone()];
    enregistrer_accord(&banc.magasin, &source.id, &accordes, 1_000).unwrap();

    let registre = lire_registre(&banc.magasin, &source.id).unwrap();
    assert_eq!(registre.elements.len(), 3);
    assert_eq!(registre.elements["n1"].empreinte, empreinte(&accordes[0]));
    assert_eq!(registre.elements["n1"].accord_le, 1_000);
    assert_eq!(
        lire_base(&banc.magasin, &source.id, "n1").unwrap().unwrap(),
        accordes[0]
    );
    // La base d'une note protégée reste sous sa forme chiffrée.
    assert_eq!(
        lire_base(&banc.magasin, &source.id, "p1").unwrap().unwrap(),
        protegee
    );

    let brut: Value =
        serde_json::from_slice(&fs::read(banc.sync().join(&source.id).join(FICHIER_REGISTRE)).unwrap())
            .unwrap();
    assert_eq!(brut["elements"]["n1"]["accordLe"], 1_000);

    // Accord suivant : n1 inchangé garde sa date, n2 modifié prend la nouvelle, p1 sort.
    let n2 = note("n2", "second modifié");
    enregistrer_accord(
        &banc.magasin,
        &source.id,
        &[accordes[0].clone(), n2.clone()],
        2_000,
    )
    .unwrap();
    let registre = lire_registre(&banc.magasin, &source.id).unwrap();
    assert_eq!(registre.elements.keys().collect::<Vec<_>>(), ["n1", "n2"]);
    assert_eq!(registre.elements["n1"].accord_le, 1_000);
    assert_eq!(registre.elements["n2"].accord_le, 2_000);
    assert_eq!(lire_base(&banc.magasin, &source.id, "n2").unwrap().unwrap(), n2);
    assert_eq!(lire_base(&banc.magasin, &source.id, "p1").unwrap(), None);
    assert!(
        !banc
            .sync()
            .join(&source.id)
            .join(DOSSIER_BASES)
            .join("p1.json")
            .exists()
    );
}

#[test]
fn synchro_interrompue_laisse_l_ancien_registre() {
    let banc = Banc::nouveau();
    let source = banc.source(TYPE_DOSSIER);
    let premier = [note("a1", "un"), note("b2", "deux"), note("c3", "trois")];
    enregistrer_accord(&banc.magasin, &source.id, &premier, 1_000).unwrap();
    let ancien = lire_registre(&banc.magasin, &source.id).unwrap();

    // La base de c3 ne peut pas être écrite (un dossier occupe sa place) : l'écriture échoue
    // après celles de a1 et b2, avant le registre.
    let bases = banc.sync().join(&source.id).join(DOSSIER_BASES);
    fs::remove_file(bases.join("c3.json")).unwrap();
    fs::create_dir_all(bases.join("c3.json").join("obstacle")).unwrap();
    let second = [
        note("a1", "un modifié"),
        note("b2", "deux modifié"),
        note("c3", "trois modifié"),
    ];
    assert!(enregistrer_accord(&banc.magasin, &source.id, &second, 2_000).is_err());

    assert_eq!(lire_registre(&banc.magasin, &source.id).unwrap(), ancien);
    // Les bases déjà réécrites ne correspondent plus à l'ancien registre : jamais servies.
    assert_eq!(lire_base(&banc.magasin, &source.id, "a1").unwrap(), None);
    assert_eq!(lire_base(&banc.magasin, &source.id, "b2").unwrap(), None);
}

#[test]
fn base_qui_ne_correspond_pas_au_registre_refusee() {
    let banc = Banc::nouveau();
    let source = banc.source(TYPE_TELEPHONE);
    enregistrer_accord(
        &banc.magasin,
        &source.id,
        &[note("n1", "texte"), note("n2", "autre")],
        1,
    )
    .unwrap();
    let bases = banc.sync().join(&source.id).join(DOSSIER_BASES);
    // Recopiée sous un autre nom, ou abîmée : pas de base plutôt qu'une base fausse.
    fs::copy(bases.join("n2.json"), bases.join("n1.json")).unwrap();
    assert_eq!(lire_base(&banc.magasin, &source.id, "n1").unwrap(), None);
    fs::write(bases.join("n2.json"), "{abîmé").unwrap();
    assert_eq!(lire_base(&banc.magasin, &source.id, "n2").unwrap(), None);
    assert!(matches!(
        lire_base(&banc.magasin, &source.id, "../n1"),
        Err(ErreurRegistre::IdentifiantInvalide(_))
    ));
}

#[test]
fn registre_illisible_jamais_ecrase() {
    let banc = Banc::nouveau();
    let source = banc.source(TYPE_TELEPHONE);
    let chemin = banc.sync().join(&source.id).join(FICHIER_REGISTRE);
    fs::create_dir_all(chemin.parent().unwrap()).unwrap();
    fs::write(&chemin, "pas du json").unwrap();
    assert!(matches!(
        lire_registre(&banc.magasin, &source.id),
        Err(ErreurRegistre::Illisible(_))
    ));
    assert!(enregistrer_accord(&banc.magasin, &source.id, &[note("n1", "x")], 1).is_err());
    assert_eq!(fs::read_to_string(&chemin).unwrap(), "pas du json");
}

#[test]
fn accord_refuse_pour_une_source_inconnue() {
    let banc = Banc::nouveau();
    assert!(matches!(
        enregistrer_accord(&banc.magasin, "source-absente", &[note("n1", "x")], 1),
        Err(ErreurRegistre::SourceInconnue(_))
    ));
    assert!(!banc.sync().join("source-absente").exists());
}

#[test]
fn retirer_une_source_efface_son_dossier() {
    let banc = Banc::nouveau();
    let gardee = banc.source(TYPE_DOSSIER);
    let retiree = banc.source(TYPE_TELEPHONE);
    enregistrer_accord(&banc.magasin, &gardee.id, &[note("n1", "x")], 1).unwrap();
    enregistrer_accord(&banc.magasin, &retiree.id, &[note("n1", "x")], 1).unwrap();
    assert!(
        banc.sync()
            .join(&retiree.id)
            .join(DOSSIER_BASES)
            .join("n1.json")
            .exists()
    );

    assert!(retirer_source(&banc.magasin, &retiree.id).unwrap());
    assert!(!banc.sync().join(&retiree.id).exists());
    assert_eq!(
        lire_sources(&banc.magasin).unwrap(),
        std::slice::from_ref(&gardee)
    );
    assert!(banc.sync().join(&gardee.id).join(FICHIER_REGISTRE).exists());
    assert!(!retirer_source(&banc.magasin, &retiree.id).unwrap());
    assert!(matches!(
        retirer_source(&banc.magasin, ".."),
        Err(ErreurRegistre::IdentifiantInvalide(_))
    ));
}

#[test]
fn reglages_de_synchro_memorises() {
    let banc = Banc::nouveau();
    let magasin = &banc.magasin;
    assert_eq!(lire_reglages(magasin).unwrap(), ReglagesSynchro::default());
    modifier_reglages(magasin, |r| {
        r.copier_sans_demander = true;
        r.dernieres.insert("s1".into(), 42);
    })
    .unwrap();
    let relus = lire_reglages(magasin).unwrap();
    assert!(relus.copier_sans_demander);
    assert_eq!(relus.dernieres["s1"], 42);
    assert_eq!(relus.intervalle_minutes, INTERVALLE_PAR_DEFAUT);
    // Fichier d'une version précédente, sans intervalle : 5 minutes.
    let ancien: ReglagesSynchro = serde_json::from_str(r#"{"copierSansDemander":true}"#).unwrap();
    assert_eq!(ancien.intervalle_minutes, 5);
}

/// Revue de FR-128 : renommer une source ne change que son nom (adresse, champs inconnus,
/// registre et appareil intacts) ; une source inconnue n'est pas créée.
#[test]
fn renommer_source_ne_change_que_le_nom() {
    let banc = Banc::nouveau();
    let mut source = Source::nouvelle(TYPE_TELEPHONE, "Téléphone");
    source.adresse = Some("192.168.1.20:8037".into());
    source.extra.insert("champFutur".into(), Value::from(7));
    ajouter_source(&banc.magasin, source.clone()).unwrap();
    let autre = banc.source(TYPE_TELEPHONE);
    enregistrer_appareil(&banc.magasin, &source.id, "appareil-invente").unwrap();
    let registre_avant = lire_registre(&banc.magasin, &source.id).unwrap();

    assert!(renommer_source(&banc.magasin, &source.id, "Tablette de Gaspard").unwrap());
    let sources = lire_sources(&banc.magasin).unwrap();
    let renommee = sources.iter().find(|s| s.id == source.id).unwrap();
    assert_eq!(
        renommee,
        &Source {
            nom: "Tablette de Gaspard".into(),
            ..source.clone()
        }
    );
    assert_eq!(sources.iter().find(|s| s.id == autre.id), Some(&autre));
    assert_eq!(sources.len(), 2);
    assert_eq!(lire_registre(&banc.magasin, &source.id).unwrap(), registre_avant);

    assert!(!renommer_source(&banc.magasin, &note36_core::modele::nouvel_id(), "X").unwrap());
    assert_eq!(lire_sources(&banc.magasin).unwrap().len(), 2);
    assert!(renommer_source(&banc.magasin, "..", "X").is_err());
}
