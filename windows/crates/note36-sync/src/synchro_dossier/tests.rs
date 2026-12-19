//! Synchronisation par dossier partagé (FR-080) : deux « PC » (deux magasins) et un dossier
//! commun. Données inventées, dossiers temporaires.

use std::fs;
use std::path::PathBuf;

use note36_core::corbeille::Origine;
use note36_core::magasin::{Emplacement, ErreurMagasin};
use note36_core::modele::{Block, ItemType, LockInfo};
use note36_core::operations::Operations;

use super::*;
use crate::registre::{Source, TYPE_DOSSIER, ajouter_source, lire_registre};
use crate::synchro::ErreurSynchro;

const PHRASE: &str = "girafe lanterne biscuit oblique";

struct Temporaire(PathBuf);

impl Temporaire {
    fn nouveau(nom: &str) -> Self {
        let chemin = std::env::temp_dir().join(format!("note36-{nom}-{}", note36_core::modele::nouvel_id()));
        fs::create_dir_all(&chemin).unwrap();
        Self(chemin)
    }
}

impl Drop for Temporaire {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Un PC : son dossier de données, son magasin, son trousseau, la source « dossier » déclarée.
struct Pc {
    _donnees: Temporaire,
    magasin: Magasin,
    trousseau: Trousseau,
    source: String,
    cache: CacheDossier,
}

impl Pc {
    fn nouveau() -> Self {
        let donnees = Temporaire::nouveau("pc");
        let (magasin, _) = Magasin::ouvrir(Emplacement::dans(&donnees.0)).unwrap();
        let source = Source::nouvelle(TYPE_DOSSIER, "Dossier partagé");
        ajouter_source(&magasin, source.clone()).unwrap();
        Self {
            _donnees: donnees,
            magasin,
            trousseau: Trousseau::nouveau(),
            source: source.id,
            cache: CacheDossier::default(),
        }
    }

    fn poser(&self, items: Vec<Item>) {
        self.magasin
            .modifier(|base| {
                for item in items {
                    match base.iter_mut().find(|i| i.id == item.id) {
                        Some(place) => *place = item,
                        None => base.push(item),
                    }
                }
                Ok::<_, ErreurMagasin>(())
            })
            .unwrap();
    }

    fn texte(&self, id: &str) -> Option<String> {
        self.magasin
            .lire()
            .unwrap()
            .iter()
            .find(|i| i.id == id)
            .map(|i| i.blocks.iter().map(|b| b.text.as_str()).collect())
    }

    fn ids(&self) -> Vec<String> {
        let mut ids: Vec<String> = self
            .magasin
            .lire()
            .unwrap()
            .iter()
            .map(|i| i.id.clone())
            .collect();
        ids.sort();
        ids
    }

    fn synchroniser(&mut self, dossier: &DossierSync) -> Rapport {
        match synchroniser_dossier(
            &self.magasin,
            &self.trousseau,
            &self.source,
            Some(dossier),
            &mut self.cache,
            true,
            1_000,
        )
        .unwrap()
        {
            EtatDossier::Synchronise(resultat) => resultat.1,
            EtatDossier::NonBranche => panic!("dossier non branché"),
        }
    }
}

fn note(id: &str, texte: &str) -> Item {
    Item {
        id: id.into(),
        title: format!("Note {id}"),
        blocks: vec![Block {
            id: format!("b-{id}"),
            text: texte.into(),
            ..Block::default()
        }],
        ..Item::default()
    }
}

/// Réécrit le manifeste d'après les fichiers présents, comme un autre appareil en fin de synchro.
fn manifeste_final(dossier: &DossierSync) {
    let elements: BTreeMap<String, String> = dossier
        .ids_elements()
        .unwrap()
        .into_iter()
        .map(|id| {
            let item = dossier.lire_element(&id).unwrap().unwrap();
            (id, empreinte(&item))
        })
        .collect();
    dossier
        .ecrire_manifeste(&ManifesteDossier {
            appareil: "autre-appareil".into(),
            nombre: elements.len(),
            empreinte_liste: synchro::empreinte_liste(&elements),
            elements,
            ..ManifesteDossier::default()
        })
        .unwrap();
}

fn partage() -> (Temporaire, DossierSync) {
    let racine = Temporaire::nouveau("partage");
    let dossier = DossierSync::creer_avec(racine.0.join("36Note"), PHRASE, PHRASE, 1_000).unwrap();
    (racine, dossier)
}

#[test]
fn deux_pc_modifient_des_notes_differentes_sans_conflit() {
    let (_racine, dossier) = partage();
    let mut a = Pc::nouveau();
    let mut b = Pc::nouveau();
    a.poser(vec![note("n1", "un"), note("n2", "deux")]);

    let premier = a.synchroniser(&dossier);
    assert_eq!(premier.compteurs.vers_source, 2);
    assert!(premier.registre_mis_a_jour);
    let arrivee = b.synchroniser(&dossier);
    assert_eq!(arrivee.compteurs.vers_pc, 2);
    assert_eq!(b.ids(), ["n1", "n2"]);

    a.poser(vec![note("n1", "un modifié sur A")]);
    b.poser(vec![note("n2", "deux modifié sur B")]);
    for rapport in [
        a.synchroniser(&dossier),
        b.synchroniser(&dossier),
        a.synchroniser(&dossier),
    ] {
        assert_eq!(rapport.compteurs.conflits, 0);
        assert!(rapport.refuses.is_empty());
    }
    for pc in [&a, &b] {
        assert_eq!(pc.texte("n1").unwrap(), "un modifié sur A");
        assert_eq!(pc.texte("n2").unwrap(), "deux modifié sur B");
    }
    // Plus rien à faire, et un seul fichier réécrit par modification.
    assert_eq!(a.synchroniser(&dossier).compteurs, Default::default());
    assert_eq!(dossier.ids_elements().unwrap(), ["n1", "n2"]);
}

#[test]
fn suppression_propagee_par_avis_et_registre() {
    let (_racine, dossier) = partage();
    let mut a = Pc::nouveau();
    let mut b = Pc::nouveau();
    // Six notes : une suppression reste sous le seuil de 20 % (D-032).
    let gardees: Vec<String> = (2..=6).map(|n| format!("n{n}")).collect();
    let mut notes = vec![note("n1", "à supprimer")];
    notes.extend(gardees.iter().map(|id| note(id, "gardée")));
    a.poser(notes);
    a.synchroniser(&dossier);
    b.synchroniser(&dossier);

    Operations::new(&a.magasin, &a.trousseau)
        .supprimer("n1", Origine::Application)
        .unwrap();
    let rapport = a.synchroniser(&dossier);
    assert_eq!(rapport.compteurs.supprimees, 1);
    assert!(rapport.suppressions_retenues.is_none());
    assert_eq!(dossier.ids_elements().unwrap(), gardees);
    let appareil_a = registre::identifiant_appareil(&a.magasin).unwrap();
    assert_eq!(dossier.lire_suppressions(&appareil_a).unwrap().avis[0].id, "n1");

    b.synchroniser(&dossier);
    assert_eq!(b.ids(), gardees);
    // Sur B, l'avis noté est d'origine « synchro » : il n'est pas republié.
    let appareil_b = registre::identifiant_appareil(&b.magasin).unwrap();
    assert!(dossier.lire_suppressions(&appareil_b).unwrap().avis.is_empty());
    assert_eq!(b.synchroniser(&dossier).compteurs, Default::default());
}

#[test]
fn images_transferees_chiffrees() {
    let (_racine, dossier) = partage();
    let mut a = Pc::nouveau();
    let mut b = Pc::nouveau();
    let contenu = "Q2hpZmZyZURlTCdpbWFnZUludmVudGVl";
    note36_core::images::reposer_chiffre(a.magasin.emplacement().racine(), "img-1", contenu).unwrap();
    a.poser(vec![Item {
        image_ids: vec!["img-1".into()],
        ..note("album", "photo")
    }]);
    a.synchroniser(&dossier);
    assert_eq!(dossier.lire_image("img-1").unwrap().unwrap(), contenu.as_bytes());
    b.synchroniser(&dossier);
    assert_eq!(
        note36_core::images::lire_chiffre(b.magasin.emplacement().racine(), "img-1")
            .unwrap()
            .unwrap(),
        contenu
    );
}

#[test]
fn copies_de_conflit_du_cloud_proposees_puis_rangees() {
    let (racine, dossier) = partage();
    let mut a = Pc::nouveau();
    a.poser(vec![note("n1", "accord"), note("n2", "accord deux")]);
    a.synchroniser(&dossier);

    // Le service cloud a gardé deux versions concurrentes de n1 et une copie identique de n2.
    let elements = racine.0.join("36Note").join("elements");
    dossier
        .ecrire_element(&note("n1", "version d'un autre PC"))
        .unwrap();
    fs::rename(elements.join("n1.36e"), elements.join("n1 (1).36e")).unwrap();
    dossier.ecrire_element(&note("n1", "accord")).unwrap();
    fs::copy(elements.join("n2.36e"), elements.join("n2-PC-DU-SALON.36e")).unwrap();

    let analyse = match synchroniser_dossier(
        &a.magasin,
        &a.trousseau,
        &a.source,
        Some(&dossier),
        &mut a.cache,
        true,
        2_000,
    )
    .unwrap()
    {
        EtatDossier::Synchronise(resultat) => *resultat,
        EtatDossier::NonBranche => panic!(),
    };
    let (analyse, rapport) = analyse;
    assert!(matches!(
        analyse.plan.action("n1"),
        crate::decision::Action::Conflit(_)
    ));
    assert_eq!(analyse.concurrentes.len(), 1);
    assert_eq!(analyse.concurrentes[0].blocks[0].text, "version d'un autre PC");
    assert_eq!(analyse.plan.action("n2"), crate::decision::Action::Rien);
    assert!(rapport.en_attente.contains("n1"));
    // Rangées, pas détruites ; le registre garde l'ancien accord de n1.
    assert!(!elements.join("n1 (1).36e").exists());
    assert!(!elements.join("n2-PC-DU-SALON.36e").exists());
    let conflits = racine.0.join("36Note").join("conflits");
    assert!(conflits.join("n1 (1).36e").exists());
    assert!(conflits.join("n2-PC-DU-SALON.36e").exists());
    assert!(
        lire_registre(&a.magasin, &a.source)
            .unwrap()
            .elements
            .contains_key("n1")
    );
}

#[test]
fn dossier_absent_non_branche_sans_erreur() {
    let mut a = Pc::nouveau();
    let absent = std::env::temp_dir().join(format!("note36-absent-{}", note36_core::modele::nouvel_id()));
    assert!(ouvrir_si_branche(&absent, PHRASE).unwrap().is_none());
    let etat =
        synchroniser_dossier(&a.magasin, &a.trousseau, &a.source, None, &mut a.cache, true, 1).unwrap();
    assert!(matches!(etat, EtatDossier::NonBranche));
}

#[test]
fn synchro_interrompue_reprise_sans_perte_ni_doublon() {
    let (_racine, dossier) = partage();
    let mut a = Pc::nouveau();
    let mut b = Pc::nouveau();
    a.poser(
        (1..=4)
            .map(|n| note(&format!("n{n}"), &format!("texte {n}")))
            .collect(),
    );

    let appareil = registre::identifiant_appareil(&a.magasin).unwrap();
    let mut cache = CacheDossier::default();
    let mut distant = DistantDossier::new(&dossier, &appareil, "A", &mut cache);
    distant.interrompre_apres = Some(2);
    let erreur = synchro::synchroniser(&a.magasin, &a.trousseau, &a.source, &mut distant, true, 1_000);
    assert!(matches!(erreur, Err(ErreurSynchro::Interrompue)));
    assert!(lire_registre(&a.magasin, &a.source).unwrap().elements.is_empty());
    assert!(dossier.ids_elements().unwrap().len() < 4);

    let reprise = a.synchroniser(&dossier);
    assert_eq!(reprise.compteurs.conflits, 0);
    assert_eq!(dossier.ids_elements().unwrap(), ["n1", "n2", "n3", "n4"]);
    assert_eq!(lire_registre(&a.magasin, &a.source).unwrap().elements.len(), 4);
    b.synchroniser(&dossier);
    assert_eq!(b.ids(), ["n1", "n2", "n3", "n4"]);
    assert_eq!(a.synchroniser(&dossier).compteurs, Default::default());
}

#[test]
fn elements_inchanges_non_dechiffres_deux_fois() {
    let (_racine, dossier) = partage();
    let mut a = Pc::nouveau();
    a.poser(vec![note("n1", "x"), note("n2", "y")]);
    a.synchroniser(&dossier);
    let avant = a.cache.dechiffres;
    a.synchroniser(&dossier);
    assert_eq!(a.cache.dechiffres, avant);
}

#[test]
fn note_en_clair_vers_un_coffre_ferme_refusee_sans_rien_ecrire() {
    let (_racine, dossier) = partage();
    let mut a = Pc::nouveau();
    let mut b = Pc::nouveau();
    let verrou: LockInfo =
        serde_json::from_value(serde_json::json!({"salt": "c2Vs", "check": "Y2hr"})).unwrap();
    let coffre = Item {
        id: "coffre".into(),
        genre: ItemType::Folder,
        title: "Coffre".into(),
        lock: Some(verrou),
        lock_owner_id: Some("coffre".into()),
        ..Item::default()
    };
    a.poser(vec![coffre.clone()]);
    b.poser(vec![coffre]);
    a.synchroniser(&dossier);
    b.synchroniser(&dossier);

    // Un autre appareil a déposé une note en clair dans le coffre : B, coffre fermé, refuse tout.
    dossier
        .ecrire_element(&Item {
            parent_id: Some("coffre".into()),
            ..note("intruse", "en clair")
        })
        .unwrap();
    dossier.ecrire_element(&note("voisine", "sans rapport")).unwrap();
    manifeste_final(&dossier);
    let erreur = synchroniser_dossier(
        &b.magasin,
        &b.trousseau,
        &b.source,
        Some(&dossier),
        &mut b.cache,
        true,
        3,
    );
    assert!(matches!(erreur, Err(ErreurSynchro::Coffre(_))));
    assert_eq!(b.ids(), ["coffre"]);
}

// ------------------------------------------------------------------ garde-fous D-032

#[test]
fn empreinte_de_liste_vecteur_partage_avec_android() {
    let liste: BTreeMap<String, String> = [
        ("b-2".to_owned(), "f".repeat(64)),
        ("a".to_owned(), "1".repeat(64)),
    ]
    .into();
    assert_eq!(
        synchro::empreinte_liste(&liste),
        "b315bc33b6ea7ef04deb3eafe545018581e9defeabd88ac3cc5e7613d48698e0"
    );
    assert_eq!(
        synchro::empreinte_liste(&BTreeMap::new()),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
}

#[test]
fn fichier_disparu_du_dossier_arrete_sans_rien_supprimer() {
    let (racine, dossier) = partage();
    let mut a = Pc::nouveau();
    let mut b = Pc::nouveau();
    a.poser((1..=3).map(|n| note(&format!("n{n}"), "texte")).collect());
    a.synchroniser(&dossier);
    b.synchroniser(&dossier);

    // Le service cloud a perdu (ou pas encore livré) un fichier : ce n'est pas une suppression.
    fs::remove_file(racine.0.join("36Note").join("elements").join("n2.36e")).unwrap();
    let erreur = synchroniser_dossier(
        &b.magasin,
        &b.trousseau,
        &b.source,
        Some(&dossier),
        &mut b.cache,
        true,
        5,
    );
    assert!(
        matches!(erreur, Err(ErreurSynchro::ListeIncomplete(_))),
        "{erreur:?}"
    );
    assert_eq!(b.ids(), ["n1", "n2", "n3"]);
}

#[test]
fn fichier_illisible_arrete_la_synchro() {
    let (racine, dossier) = partage();
    let mut a = Pc::nouveau();
    a.poser(vec![note("n1", "texte")]);
    a.synchroniser(&dossier);
    fs::write(racine.0.join("36Note").join("elements").join("n1.36e"), "abîmé").unwrap();
    let erreur = synchroniser_dossier(
        &a.magasin,
        &a.trousseau,
        &a.source,
        Some(&dossier),
        &mut a.cache,
        true,
        5,
    );
    assert!(
        matches!(erreur, Err(ErreurSynchro::ListeIncomplete(_))),
        "{erreur:?}"
    );
    assert_eq!(a.ids(), ["n1"]);
}

#[test]
fn manifeste_absent_avec_des_elements_arrete() {
    let (racine, dossier) = partage();
    let mut a = Pc::nouveau();
    a.poser(vec![note("n1", "texte")]);
    a.synchroniser(&dossier);
    fs::remove_file(racine.0.join("36Note").join("manifeste.36e")).unwrap();
    let erreur = synchroniser_dossier(
        &a.magasin,
        &a.trousseau,
        &a.source,
        Some(&dossier),
        &mut a.cache,
        true,
        5,
    );
    assert!(matches!(erreur, Err(ErreurSynchro::ListeIncomplete(_))));
}

#[test]
fn suppressions_interrompues_reprises() {
    let (_racine, dossier) = partage();
    let mut a = Pc::nouveau();
    let mut b = Pc::nouveau();
    a.poser((1..=10).map(|n| note(&format!("n{n:02}"), "texte")).collect());
    a.synchroniser(&dossier);
    b.synchroniser(&dossier);
    for id in ["n01", "n02"] {
        Operations::new(&a.magasin, &a.trousseau)
            .supprimer(id, Origine::Application)
            .unwrap();
    }
    a.poser(vec![note("n03", "modifiée")]);
    let appareil = registre::identifiant_appareil(&a.magasin).unwrap();
    let mut cache = CacheDossier::default();
    let mut distant = DistantDossier::new(&dossier, &appareil, "A", &mut cache);
    distant.interrompre_apres = Some(1);
    let erreur = synchro::synchroniser(&a.magasin, &a.trousseau, &a.source, &mut distant, true, 1_000);
    assert!(matches!(erreur, Err(ErreurSynchro::Interrompue)));

    // État intermédiaire cohérent : B peut synchroniser, puis A reprend.
    b.synchroniser(&dossier);
    a.synchroniser(&dossier);
    b.synchroniser(&dossier);
    let attendus: Vec<String> = (3..=10).map(|n| format!("n{n:02}")).collect();
    assert_eq!(dossier.ids_elements().unwrap(), attendus);
    assert_eq!(b.ids(), attendus);
    assert_eq!(b.texte("n03").unwrap(), "modifiée");
}

#[test]
fn suppressions_massives_retenues_sans_confirmation() {
    let (_racine, dossier) = partage();
    let mut a = Pc::nouveau();
    let mut b = Pc::nouveau();
    a.poser((1..=20).map(|n| note(&format!("n{n:02}"), "texte")).collect());
    a.synchroniser(&dossier);
    b.synchroniser(&dossier);

    // A supprime 5 notes sur 20 (25 %) et en modifie une.
    for n in 1..=5 {
        Operations::new(&a.magasin, &a.trousseau)
            .supprimer(&format!("n{n:02}"), Origine::Application)
            .unwrap();
    }
    a.poser(vec![note("n10", "modifiée")]);
    let rapport = a.synchroniser(&dossier);
    let retenues = rapport.suppressions_retenues.expect("retenues");
    assert_eq!(retenues.distantes, ["n01", "n02", "n03", "n04", "n05"]);
    assert!(!rapport.registre_mis_a_jour || rapport.refuses.is_empty());
    assert_eq!(dossier.ids_elements().unwrap().len(), 20, "rien de supprimé");
    assert_eq!(
        dossier.lire_element("n10").unwrap().unwrap().blocks[0].text,
        "modifiée"
    );

    // Après confirmation de la liste, les suppressions partent.
    let appareil = registre::identifiant_appareil(&a.magasin).unwrap();
    let mut cache = CacheDossier::default();
    let mut distant = DistantDossier::new(&dossier, &appareil, "A", &mut cache);
    let analyse = synchro::analyser(&a.magasin, &a.source, &mut distant).unwrap();
    let acceptes: BTreeSet<String> = analyse
        .plan
        .automatiques(true)
        .into_iter()
        .map(str::to_owned)
        .collect();
    assert!(synchro::suppressions_massives(&analyse, &acceptes).is_some());
    let rapport = synchro::appliquer(
        &a.magasin,
        &a.trousseau,
        &analyse,
        &acceptes,
        true,
        &mut distant,
        2_000,
    )
    .unwrap();
    assert!(rapport.suppressions_retenues.is_none());
    assert_eq!(dossier.ids_elements().unwrap().len(), 15);
    b.synchroniser(&dossier);
    assert_eq!(b.ids().len(), 20, "même seuil côté B : retenues");
}

#[test]
fn forme_en_clair_d_un_protege_refusee() {
    let protege = Item {
        lock_owner_id: Some("coffre".into()),
        ..note("n1", "en clair")
    };
    assert!(matches!(
        synchro::verifier_forme_stockee(&protege),
        Err(ErreurSynchro::FormeEnClair(_))
    ));
    let chiffre = Item {
        blocks: Vec::new(),
        encrypted: Some("Y2hpZmZyZQ==".into()),
        ..protege.clone()
    };
    synchro::verifier_forme_stockee(&chiffre).unwrap();

    let a = Pc::nouveau();
    let erreur = registre::enregistrer_accord(&a.magasin, &a.source, &[protege], 1);
    assert!(matches!(erreur, Err(registre::ErreurRegistre::FormeEnClair(_))));
    assert!(lire_registre(&a.magasin, &a.source).unwrap().elements.is_empty());
}

// ------------------------------------------------------------------ images (FR-107)

#[test]
fn image_decidee_sur_le_contenu_dechiffre_sinon_sur_son_empreinte() {
    use note36_core::chiffrement::{Cle, chiffrer};
    let dossier = Temporaire::nouveau("images");
    let cle = Cle::aleatoire();
    let cle64 = cle.en_base64();
    let ancien = chiffrer(&cle, b"octets de l'image").unwrap();
    // Absente : posée (sans remplacer).
    assert_eq!(
        synchro::image_a_ecrire(&dossier.0, "img", &ancien, Some(&cle64)).unwrap(),
        Some(false)
    );
    note36_core::images::reposer_chiffre(&dossier.0, "img", &ancien).unwrap();
    // Identique, ou même contenu rechiffré : rien.
    assert_eq!(
        synchro::image_a_ecrire(&dossier.0, "img", &ancien, Some(&cle64)).unwrap(),
        None
    );
    let rechiffre = chiffrer(&cle, b"octets de l'image").unwrap();
    assert_ne!(rechiffre, ancien);
    assert_eq!(
        synchro::image_a_ecrire(&dossier.0, "img", &rechiffre, Some(&cle64)).unwrap(),
        None
    );
    // Contenu changé (rotation) : remplacée.
    let tourne = chiffrer(&cle, b"octets tournes").unwrap();
    assert_eq!(
        synchro::image_a_ecrire(&dossier.0, "img", &tourne, Some(&cle64)).unwrap(),
        Some(true)
    );
    // Illisible avec la clé du bloc : jamais à la place d'une image lisible.
    let etrangere = chiffrer(&Cle::aleatoire(), b"autre").unwrap();
    assert_eq!(
        synchro::image_a_ecrire(&dossier.0, "img", &etrangere, Some(&cle64)).unwrap(),
        None
    );
    // Clé inconnue (coffre fermé) : l'empreinte du chiffré décide.
    assert_eq!(
        synchro::image_a_ecrire(&dossier.0, "img", &ancien, None).unwrap(),
        None
    );
    assert_eq!(
        synchro::image_a_ecrire(&dossier.0, "img", &rechiffre, None).unwrap(),
        Some(true)
    );
}

#[test]
fn deux_images_illisibles_la_locale_est_gardee_d_037() {
    use note36_core::chiffrement::{Cle, chiffrer};
    let dossier = Temporaire::nouveau("images-illisibles");
    let cle64 = Cle::aleatoire().en_base64();
    let locale = chiffrer(&Cle::aleatoire(), b"locale").unwrap();
    let recue = chiffrer(&Cle::aleatoire(), b"recue").unwrap();
    note36_core::images::reposer_chiffre(&dossier.0, "img", &locale).unwrap();
    assert_eq!(
        synchro::image_a_ecrire(&dossier.0, "img", &recue, Some(&cle64)).unwrap(),
        None
    );
}

fn note_avec_image(id: &str, texte: &str, image: &str, cle64: &str) -> Item {
    let reference: note36_core::modele::ImageRef =
        serde_json::from_value(serde_json::json!({"id": image, "key": cle64})).unwrap();
    let mut item = note(id, texte);
    item.blocks.push(Block {
        id: format!("i-{id}"),
        image: Some(reference),
        ..Block::default()
    });
    item.image_ids = vec![image.to_owned()];
    item
}

#[test]
fn image_rechiffree_non_reecrite_image_changee_remplacee() {
    use note36_core::chiffrement::{Cle, chiffrer};
    let (_racine, dossier) = partage();
    let mut a = Pc::nouveau();
    let mut b = Pc::nouveau();
    let cle = Cle::aleatoire();
    let cle64 = cle.en_base64();
    let premier = chiffrer(&cle, b"image d'origine").unwrap();
    note36_core::images::reposer_chiffre(a.magasin.emplacement().racine(), "img-1", &premier).unwrap();
    a.poser(vec![note_avec_image("n1", "texte", "img-1", &cle64)]);
    a.synchroniser(&dossier);
    b.synchroniser(&dossier);
    let lire_b =
        |b: &Pc| note36_core::images::lire_chiffre(b.magasin.emplacement().racine(), "img-1").unwrap();
    assert_eq!(lire_b(&b).as_deref(), Some(premier.as_str()));

    // Un autre appareil rechiffre l'image sans la changer et modifie la note : B ne réécrit pas.
    let rechiffre = chiffrer(&cle, b"image d'origine").unwrap();
    dossier.ecrire_image("img-1", rechiffre.as_bytes()).unwrap();
    dossier
        .ecrire_element(&note_avec_image("n1", "texte modifié", "img-1", &cle64))
        .unwrap();
    manifeste_final(&dossier);
    b.synchroniser(&dossier);
    assert_eq!(b.texte("n1").unwrap(), "texte modifié");
    assert_eq!(
        lire_b(&b).as_deref(),
        Some(premier.as_str()),
        "contenu identique : fichier gardé"
    );

    // Image réellement changée : remplacée.
    let tourne = chiffrer(&cle, b"image tournee").unwrap();
    dossier.ecrire_image("img-1", tourne.as_bytes()).unwrap();
    dossier
        .ecrire_element(&note_avec_image("n1", "texte retouché", "img-1", &cle64))
        .unwrap();
    manifeste_final(&dossier);
    b.synchroniser(&dossier);
    assert_eq!(lire_b(&b).as_deref(), Some(tourne.as_str()));
}

#[test]
fn images_non_posees_si_les_coffres_refusent() {
    let (_racine, dossier) = partage();
    let mut a = Pc::nouveau();
    let mut b = Pc::nouveau();
    let verrou: LockInfo =
        serde_json::from_value(serde_json::json!({"salt": "c2Vs", "check": "Y2hr"})).unwrap();
    let coffre = Item {
        id: "coffre".into(),
        genre: ItemType::Folder,
        title: "Coffre".into(),
        lock: Some(verrou),
        lock_owner_id: Some("coffre".into()),
        ..Item::default()
    };
    a.poser(vec![coffre.clone()]);
    b.poser(vec![coffre]);
    a.synchroniser(&dossier);
    b.synchroniser(&dossier);

    // Note en clair déposée dans le coffre avec son image : B (coffre fermé) refuse tout.
    dossier.ecrire_image("img-intruse", b"Q29udGVudQ==").unwrap();
    dossier
        .ecrire_element(&Item {
            parent_id: Some("coffre".into()),
            image_ids: vec!["img-intruse".into()],
            ..note("intruse", "en clair")
        })
        .unwrap();
    manifeste_final(&dossier);
    let erreur = synchroniser_dossier(
        &b.magasin,
        &b.trousseau,
        &b.source,
        Some(&dossier),
        &mut b.cache,
        true,
        3,
    );
    assert!(matches!(erreur, Err(ErreurSynchro::Coffre(_))));
    assert!(
        note36_core::images::lire_chiffre(b.magasin.emplacement().racine(), "img-intruse")
            .unwrap()
            .is_none(),
        "rien n'a changé sur le disque"
    );
}

/// FR-124 (D-051) : après une synchro, aucun fichier du dossier des données (sources,
/// registre, bases, appareil, réglages) ne contient le chemin de ce dossier ; une fois copié
/// ailleurs par « Dossier des notes… », la synchronisation continue sans rien à migrer.
#[test]
fn aucun_chemin_du_dossier_des_donnees_dans_l_etat_de_synchro() {
    let (_racine, dossier) = partage();
    let mut a = Pc::nouveau();
    a.poser(vec![note("n1", "un"), note("n2", "deux")]);
    a.synchroniser(&dossier);
    crate::registre::modifier_reglages(&a.magasin, |r| r.intervalle_minutes = 7).unwrap();
    let racine = a.magasin.emplacement().racine().to_path_buf();
    let texte = racine.to_string_lossy().to_lowercase();
    let formes = [
        texte.clone(),
        texte.replace('\\', "\\\\"),
        texte.replace('\\', "/"),
    ];
    let mut a_voir = vec![racine.join("sync")];
    let mut vus = 0;
    while let Some(d) = a_voir.pop() {
        for e in fs::read_dir(&d).unwrap().flatten() {
            if e.file_type().unwrap().is_dir() {
                a_voir.push(e.path());
                continue;
            }
            vus += 1;
            let contenu = String::from_utf8_lossy(&fs::read(e.path()).unwrap()).to_lowercase();
            for forme in &formes {
                assert!(
                    !contenu.contains(forme.as_str()),
                    "{} cite « {forme} »",
                    e.path().display()
                );
            }
        }
    }
    assert!(vus >= 3, "sources, registre et bases écrits ({vus})");
}
