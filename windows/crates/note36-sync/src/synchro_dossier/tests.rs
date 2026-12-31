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

/// Le service cloud a deux versions de `item.id` : il garde `item` sous un autre nom.
fn copie_du_cloud(racine: &Temporaire, dossier: &DossierSync, item: &Item, nom: &str) -> PathBuf {
    let elements = racine.0.join("36Note").join("elements");
    let principal = elements.join(format!("{}.36e", item.id));
    let garde = fs::read(&principal).ok();
    dossier.ecrire_element(item).unwrap();
    let copie = elements.join(format!("{nom}.36e"));
    fs::rename(&principal, &copie).unwrap();
    if let Some(octets) = garde {
        fs::write(&principal, octets).unwrap();
    }
    copie
}

/// Une version qui n'est ni celle du PC ni celle du dossier devient une note à part, visible des
/// deux côtés ; son fichier n'est rangé qu'ensuite. Une copie identique est seulement rangée.
#[test]
fn copies_de_conflit_du_cloud_ajoutees_puis_rangees() {
    let (racine, dossier) = partage();
    let (mut a, mut b) = (Pc::nouveau(), Pc::nouveau());
    a.poser(vec![note("n1", "accord"), note("n2", "accord deux")]);
    a.synchroniser(&dossier);
    let differente = copie_du_cloud(&racine, &dossier, &note("n1", "version d'un autre PC"), "n1 (1)");
    let identique = copie_du_cloud(&racine, &dossier, &note("n2", "accord deux"), "n2-PC-DU-SALON");

    let rapport = a.synchroniser(&dossier);
    assert_eq!(rapport.compteurs.conflits, 0);
    let ajoutee = |pc: &Pc| -> Vec<(String, String)> {
        let base = pc.magasin.lire().unwrap();
        base.iter()
            .filter(|i| i.id != "n1" && i.id != "n2")
            .map(|i| (i.title.clone(), i.blocks[0].text.clone()))
            .collect()
    };
    let attendue = [("Note n1 (copie)".to_owned(), "version d'un autre PC".to_owned())];
    assert_eq!(ajoutee(&a), attendue);
    assert_eq!(a.texte("n1").unwrap(), "accord");
    // Rangées, pas détruites.
    assert!(!differente.exists() && !identique.exists());
    let conflits = racine.0.join("36Note").join("conflits");
    assert!(conflits.join("n1 (1).36e").exists());
    assert!(conflits.join("n2-PC-DU-SALON.36e").exists());

    // Une seule fois, sur les deux PC.
    assert_eq!(a.synchroniser(&dossier).compteurs, Default::default());
    b.synchroniser(&dossier);
    assert_eq!(ajoutee(&b), attendue);
    assert_eq!(a.ids(), b.ids());
}

/// Deux PC modifient la même note ; le service cloud garde la version de l'autre et renomme la
/// nôtre : c'est un conflit à montrer, pas une copie vers ce PC qui effacerait notre version.
#[test]
fn notre_version_renommee_par_le_cloud_est_un_conflit() {
    use crate::synchro::Choix;
    for choix in [Choix::GarderPc, Choix::GarderDistant, Choix::GarderLesDeux] {
        let (racine, dossier) = partage();
        let mut a = Pc::nouveau();
        a.poser(vec![note("n1", "accord")]);
        a.synchroniser(&dossier);
        a.poser(vec![note("n1", "la nôtre")]);
        a.synchroniser(&dossier);
        dossier
            .ecrire_element(&note("n1", "celle de l'autre PC"))
            .unwrap();
        manifeste_final(&dossier);
        let copie = copie_du_cloud(&racine, &dossier, &note("n1", "la nôtre"), "n1-PC-DU-BUREAU");

        let rapport = a.synchroniser(&dossier);
        assert_eq!(a.texte("n1").unwrap(), "la nôtre", "écrasée sans question");
        assert!(rapport.en_attente.contains("n1"));
        assert!(copie.exists(), "rien n'est rangé avant le choix");

        let appareil = registre::identifiant_appareil(&a.magasin).unwrap();
        let mut cache = CacheDossier::default();
        let mut distant = DistantDossier::new(&dossier, &appareil, "A", &mut cache);
        let analyse = synchro::analyser(&a.magasin, &a.source, &mut distant).unwrap();
        synchro::resoudre_conflit(
            &a.magasin,
            &a.trousseau,
            &analyse,
            "n1",
            choix.clone(),
            &mut distant,
            3_000,
        )
        .unwrap();
        assert!(!copie.exists(), "{choix:?} : tranchée, donc rangée");
        assert_eq!(a.synchroniser(&dossier).compteurs, Default::default());
        let mut textes: Vec<String> = a.ids().iter().map(|id| a.texte(id).unwrap()).collect();
        textes.sort();
        let attendus: &[&str] = match choix {
            Choix::GarderPc => &["la nôtre"],
            Choix::GarderDistant => &["celle de l'autre PC"],
            _ => &["celle de l'autre PC", "la nôtre"],
        };
        assert_eq!(textes, attendus);
    }
}

/// Copie en clair d'une note dont le dossier est devenu un coffre, fermé ici : elle attend, sans
/// bloquer le reste, et sans être rangée où personne ne la verrait.
#[test]
fn copie_du_cloud_pour_un_coffre_ferme_attend() {
    let (racine, dossier) = partage();
    let mut a = Pc::nouveau();
    let dedans = |texte: &str| Item {
        parent_id: Some("c".into()),
        ..note("n1", texte)
    };
    let coffre = Item {
        id: "c".into(),
        genre: ItemType::Folder,
        title: "Dossier inventé".into(),
        ..Item::default()
    };
    a.poser(vec![coffre, dedans("accord")]);
    Operations::new(&a.magasin, &a.trousseau)
        .proteger("c", "mot-de-passe-invente", false)
        .unwrap();
    a.synchroniser(&dossier);
    let copie = copie_du_cloud(&racine, &dossier, &dedans("autre version"), "n1 (1)");

    a.trousseau = Trousseau::nouveau();
    a.poser(vec![note("n2", "part quand même")]);
    a.synchroniser(&dossier);
    assert!(dossier.lire_element("n2").unwrap().is_some());
    assert_eq!(a.ids().len(), 3);
    assert!(copie.exists());

    // Coffre ouvert : ajoutée, chiffrée, puis rangée.
    let verrou = a.magasin.lire().unwrap()[0].lock.clone().unwrap();
    let cle = note36_core::chiffrement::verifier(&verrou, "mot-de-passe-invente").unwrap();
    a.trousseau.ouvrir("c", cle);
    a.synchroniser(&dossier);
    assert!(!copie.exists());
    let base = a.magasin.lire().unwrap();
    let ajoutee = base.iter().find(|i| i.title == "Note n1 (copie)").unwrap();
    assert!(ajoutee.blocks.is_empty());
    assert_eq!(a.trousseau.blocs_de(ajoutee).unwrap()[0].text, "autre version");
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
fn note_en_clair_vers_un_coffre_ferme_attend_seule() {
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

    // Un autre appareil a déposé une note en clair dans le coffre : B, coffre fermé, ne prend que la
    // voisine et le dit.
    dossier
        .ecrire_element(&Item {
            parent_id: Some("coffre".into()),
            ..note("intruse", "en clair")
        })
        .unwrap();
    dossier.ecrire_element(&note("voisine", "sans rapport")).unwrap();
    manifeste_final(&dossier);
    let rapport = b.synchroniser(&dossier);
    assert!(
        rapport.refuses["coffre"].contains("ouvrez-le"),
        "{:?}",
        rapport.refuses
    );
    assert!(rapport.registre_mis_a_jour);
    assert_eq!(b.ids(), ["coffre", "voisine"]);
    // Elle attend, sans être touchée dans le dossier partagé.
    let intruse = dossier.lire_element("intruse").unwrap().unwrap();
    assert!(intruse.encrypted.is_none());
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
fn images_non_posees_si_la_note_attend() {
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

    // Note en clair déposée dans le coffre avec son image : elle attend, chez B (coffre fermé).
    dossier.ecrire_image("img-intruse", b"Q29udGVudQ==").unwrap();
    dossier
        .ecrire_element(&Item {
            parent_id: Some("coffre".into()),
            image_ids: vec!["img-intruse".into()],
            ..note("intruse", "en clair")
        })
        .unwrap();
    manifeste_final(&dossier);
    let rapport = b.synchroniser(&dossier);
    assert!(
        rapport.refuses["coffre"].contains("ouvrez-le"),
        "{:?}",
        rapport.refuses
    );
    assert_eq!(b.ids(), ["coffre"]);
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

/// Interrompue après avoir ajouté la version concurrente, puis reprise : une seule note, même si
/// l'utilisateur l'a supprimée entre-temps.
#[test]
fn copie_du_cloud_jamais_ajoutee_deux_fois() {
    for supprimee in [false, true] {
        let (racine, dossier) = partage();
        let mut a = Pc::nouveau();
        a.poser(vec![note("n1", "accord")]);
        a.synchroniser(&dossier);
        let copie = copie_du_cloud(&racine, &dossier, &note("n1", "autre version"), "n1 (1)");

        let appareil = registre::identifiant_appareil(&a.magasin).unwrap();
        let mut cache = CacheDossier::default();
        let mut distant = DistantDossier::new(&dossier, &appareil, "A", &mut cache);
        distant.interrompre_apres = Some(0);
        let issue = synchro::synchroniser(&a.magasin, &a.trousseau, &a.source, &mut distant, true, 2_000);
        assert!(matches!(issue, Err(ErreurSynchro::Interrompue)));
        assert_eq!(a.ids().len(), 2);
        assert!(copie.exists());
        if supprimee {
            let ajoutee = a.ids().into_iter().find(|id| id != "n1").unwrap();
            Operations::new(&a.magasin, &a.trousseau)
                .supprimer(&ajoutee, Origine::Application)
                .unwrap();
        }
        for _ in 0..2 {
            a.synchroniser(&dossier);
            assert!(!copie.exists());
            assert_eq!(a.ids().len(), if supprimee { 1 } else { 2 });
        }
    }
}

// ------------------------------------------------------------------ deux PC en même temps

/// `n0` à `n9` sur les deux PC et dans le dossier.
fn deux_pc_a_jour(dossier: &DossierSync) -> (Pc, Pc) {
    let mut a = Pc::nouveau();
    let mut b = Pc::nouveau();
    a.poser((0..10).map(|n| note(&format!("n{n}"), "texte")).collect());
    a.synchroniser(dossier);
    b.synchroniser(dossier);
    (a, b)
}

fn supprimer(pc: &Pc, id: &str) {
    Operations::new(&pc.magasin, &pc.trousseau)
        .supprimer(id, Origine::Application)
        .unwrap();
}

/// Une synchro coupée en deux : `pendant` se passe entre l'analyse et l'écriture.
fn synchroniser_avec(pc: &Pc, dossier: &DossierSync, pendant: impl FnOnce()) -> Rapport {
    let appareil = registre::identifiant_appareil(&pc.magasin).unwrap();
    let mut cache = CacheDossier::default();
    let mut distant = DistantDossier::new(dossier, &appareil, "A", &mut cache);
    let analyse = synchro::analyser(&pc.magasin, &pc.source, &mut distant).unwrap();
    pendant();
    let acceptes = analyse
        .plan
        .automatiques(true)
        .into_iter()
        .map(str::to_owned)
        .collect();
    synchro::appliquer(
        &pc.magasin,
        &pc.trousseau,
        &analyse,
        &acceptes,
        false,
        &mut distant,
        2_000,
    )
    .unwrap()
}

/// L'autre PC ajoute, modifie et supprime pendant que celui-ci synchronise : le manifeste garde
/// ses changements et la suite n'est pas bloquée.
#[test]
fn autre_pc_pendant_la_synchro_manifeste_complet() {
    let (_racine, dossier) = partage();
    let (mut a, mut b) = deux_pc_a_jour(&dossier);
    a.poser(vec![note("n1", "modifiée par A")]);
    synchroniser_avec(&a, &dossier, || {
        b.poser(vec![note("x", "ajoutée par B"), note("n2", "modifiée par B")]);
        supprimer(&b, "n3");
        b.synchroniser(&dossier);
    });
    a.synchroniser(&dossier);
    b.synchroniser(&dossier);
    for pc in [&a, &b] {
        assert_eq!(pc.texte("x").as_deref(), Some("ajoutée par B"));
        assert_eq!(pc.texte("n1").as_deref(), Some("modifiée par A"));
        assert_eq!(pc.texte("n2").as_deref(), Some("modifiée par B"));
        assert_eq!(pc.texte("n3"), None);
        assert_eq!(pc.ids().len(), 10);
    }
}

/// Recopie tout le dossier partagé, comme la copie locale d'un second PC.
fn replique(racine: &Temporaire) -> (Temporaire, DossierSync) {
    fn copier(de: &Path, vers: &Path) {
        fs::create_dir_all(vers).unwrap();
        for entree in fs::read_dir(de).unwrap().flatten() {
            let cible = vers.join(entree.file_name());
            if entree.path().is_dir() {
                copier(&entree.path(), &cible);
            } else {
                fs::copy(entree.path(), cible).unwrap();
            }
        }
    }
    let autre = Temporaire::nouveau("replique");
    copier(&racine.0, &autre.0);
    let dossier = DossierSync::ouvrir(autre.0.join("36Note"), PHRASE).unwrap();
    (autre, dossier)
}

/// Deux PC écrivent chacun dans leur copie locale avant que le service cloud ne livre l'autre :
/// il garde un manifeste et renomme le second. Les changements des deux passent, sans blocage.
#[test]
fn manifeste_renomme_par_le_cloud_rien_de_bloque_ni_de_perdu() {
    for (gagnant_b, gagnant_d_abord) in [(false, true), (true, true), (false, false), (true, false)] {
        let (racine, dossier) = partage();
        let (mut a, mut b) = deux_pc_a_jour(&dossier);
        let (racine_b, dossier_b) = replique(&racine);
        a.poser(vec![note("n1", "modifiée par A"), note("xa", "ajoutée par A")]);
        supprimer(&a, "n4");
        a.synchroniser(&dossier);
        b.poser(vec![note("n2", "modifiée par B"), note("xb", "ajoutée par B")]);
        supprimer(&b, "n3");
        b.synchroniser(&dossier_b);

        // Le service livre tout de B vers A, puis renomme l'un des deux manifestes.
        let (chez_a, chez_b) = (racine.0.join("36Note"), racine_b.0.join("36Note"));
        for fichier in ["elements/n2.36e", "elements/xb.36e"] {
            fs::copy(chez_b.join(fichier), chez_a.join(fichier)).unwrap();
        }
        fs::remove_file(chez_a.join("elements/n3.36e")).unwrap();
        for dossier in ["suppressions", "appareils"] {
            for f in fs::read_dir(chez_b.join(dossier)).unwrap().flatten() {
                let nom = f.file_name().into_string().unwrap();
                if nom.starts_with(&registre::identifiant_appareil(&b.magasin).unwrap()) {
                    fs::copy(f.path(), chez_a.join(dossier).join(nom)).unwrap();
                }
            }
        }
        if gagnant_b {
            fs::rename(chez_a.join("manifeste.36e"), chez_a.join("manifeste-PC-A.36e")).unwrap();
            fs::copy(chez_b.join("manifeste.36e"), chez_a.join("manifeste.36e")).unwrap();
        } else {
            fs::copy(chez_b.join("manifeste.36e"), chez_a.join("manifeste (1).36e")).unwrap();
        }

        // Pour celui dont le manifeste a gagné, l'autre apporte du neuf. Pour l'autre, ce sont ses
        // propres changements que ce manifeste ne connaît pas : il n'attend pas le premier.
        let (premier, second) = if gagnant_b == gagnant_d_abord {
            (&mut b, &mut a)
        } else {
            (&mut a, &mut b)
        };
        premier.synchroniser(&dossier);
        second.synchroniser(&dossier);
        premier.synchroniser(&dossier);
        for pc in [&a, &b] {
            assert_eq!(pc.texte("n1").as_deref(), Some("modifiée par A"));
            assert_eq!(pc.texte("n2").as_deref(), Some("modifiée par B"));
            assert_eq!(pc.texte("xa").as_deref(), Some("ajoutée par A"));
            assert_eq!(pc.texte("xb").as_deref(), Some("ajoutée par B"));
            assert_eq!(pc.ids().len(), 10, "n3 et n4 supprimées : {:?}", pc.ids());
        }
        let restes: Vec<_> = fs::read_dir(&chez_a)
            .unwrap()
            .flatten()
            .filter(|f| f.file_name().to_string_lossy().starts_with("manifeste"))
            .collect();
        assert_eq!(restes.len(), 1, "le manifeste renommé est rangé");
    }
}

/// Le manifeste sans la note arrive avant son retrait (suppression en cours de livraison) : on
/// attend, et la note n'est ni remise dans le manifeste ni supprimée trop tôt.
#[test]
fn suppression_livree_en_deux_fois_attend() {
    let (racine, dossier) = partage();
    let (mut a, mut b) = deux_pc_a_jour(&dossier);
    let fichier = racine.0.join("36Note").join("elements").join("n5.36e");
    let garde = fs::read(&fichier).unwrap();
    supprimer(&a, "n5");
    a.synchroniser(&dossier);
    fs::write(&fichier, garde).unwrap();
    let essai = |b: &mut Pc| {
        synchroniser_dossier(
            &b.magasin,
            &b.trousseau,
            &b.source,
            Some(&dossier),
            &mut b.cache,
            true,
            5,
        )
    };
    assert!(matches!(essai(&mut b), Err(ErreurSynchro::ListeIncomplete(_))));
    assert_eq!(b.ids().len(), 10);
    fs::remove_file(&fichier).unwrap();
    essai(&mut b).unwrap();
    assert_eq!(b.ids().len(), 9);
    a.synchroniser(&dossier);
}

/// Fichier livré par le service entre l'analyse et l'écriture : jamais écrasé.
#[test]
fn fichier_livre_pendant_la_synchro_non_ecrase() {
    let (_racine, dossier) = partage();
    let (a, _b) = deux_pc_a_jour(&dossier);
    a.poser(vec![note("n1", "modifiée par A")]);
    supprimer(&a, "n2");
    let rapport = synchroniser_avec(&a, &dossier, || {
        dossier.ecrire_element(&note("n1", "livrée")).unwrap();
        dossier.ecrire_element(&note("n2", "livrée")).unwrap();
    });
    for id in ["n1", "n2"] {
        let texte = dossier.lire_element(id).unwrap().unwrap().blocks[0].text.clone();
        assert_eq!(texte, "livrée");
        assert!(rapport.refuses.contains_key(id), "{:?}", rapport.refuses);
    }
    assert!(!rapport.registre_mis_a_jour);
}

/// Avis de suppression renommé ou abîmé par le service : les autres comptent, la synchro passe.
#[test]
fn avis_renomme_par_le_cloud_ignore() {
    let (racine, dossier) = partage();
    let (mut a, mut b) = deux_pc_a_jour(&dossier);
    supprimer(&a, "n5");
    a.synchroniser(&dossier);
    let avis = racine.0.join("36Note").join("suppressions");
    let id = registre::identifiant_appareil(&a.magasin).unwrap();
    fs::copy(
        avis.join(format!("{id}.36e")),
        avis.join(format!("{id}-PC-B.36e")),
    )
    .unwrap();
    fs::write(avis.join("autre.36e"), "abîmé").unwrap();
    b.synchroniser(&dossier);
    assert_eq!(b.ids().len(), 9);
}

/// Même course, mais le gagnant a aussi changé une note que ce PC vient d'envoyer, et sa version
/// n'est pas arrivée : on l'attend. Renommée par le service, elle est là, et devient une copie.
#[test]
fn manifeste_renomme_et_version_du_gagnant_en_route() {
    let (racine, dossier) = partage();
    let (mut a, mut b) = deux_pc_a_jour(&dossier);
    let (racine_b, dossier_b) = replique(&racine);
    a.poser(vec![note("n1", "modifiée par A")]);
    a.synchroniser(&dossier);
    let version_de_a = dossier.lire_element("n1").unwrap().unwrap();
    b.poser(vec![note("n1", "modifiée par B")]);
    b.synchroniser(&dossier_b);
    let (chez_a, chez_b) = (racine.0.join("36Note"), racine_b.0.join("36Note"));
    fs::copy(chez_b.join("elements/n1.36e"), chez_a.join("elements/n1.36e")).unwrap();
    fs::copy(chez_b.join("manifeste.36e"), chez_a.join("manifeste (1).36e")).unwrap();

    let source = b.source.clone();
    let essai = synchroniser_dossier(
        &b.magasin,
        &b.trousseau,
        &source,
        Some(&dossier),
        &mut b.cache,
        true,
        5,
    );
    assert!(matches!(essai, Err(ErreurSynchro::ListeIncomplete(_))));

    copie_du_cloud(&racine, &dossier, &version_de_a, "n1-PC-A");
    b.synchroniser(&dossier);
    a.synchroniser(&dossier);
    for pc in [&a, &b] {
        assert_eq!(pc.ids().len(), 11);
        assert_eq!(pc.texte("n1").as_deref(), Some("modifiée par B"));
        let copie = pc.ids().into_iter().find(|id| !id.starts_with('n')).unwrap();
        assert_eq!(pc.texte(&copie).as_deref(), Some("modifiée par A"));
    }
}

// ------------------------------------------------------------------ dossiers protégés

const MDP: &str = "mot-de-passe-invente";

/// « c », dossier protégé avec la note « n1 », et la note libre « n2 », sur deux PC à jour.
fn deux_pc_avec_coffre(dossier: &DossierSync) -> (Pc, Pc) {
    let (mut a, mut b) = (Pc::nouveau(), Pc::nouveau());
    a.poser(vec![
        Item {
            id: "c".into(),
            genre: ItemType::Folder,
            title: "Dossier inventé".into(),
            ..Item::default()
        },
        Item {
            parent_id: Some("c".into()),
            ..note("n1", "accord")
        },
        note("n2", "libre"),
    ]);
    a.operations().proteger("c", MDP, false).unwrap();
    a.synchroniser(dossier);
    b.synchroniser(dossier);
    b.ouvrir(MDP);
    (a, b)
}

impl Pc {
    fn operations(&self) -> Operations<'_> {
        Operations::new(&self.magasin, &self.trousseau)
    }

    fn item(&self, id: &str) -> Item {
        let base = self.magasin.lire().unwrap();
        base.iter().find(|i| i.id == id).unwrap().clone()
    }

    fn ouvrir(&self, mot_de_passe: &str) {
        let verrou = self.item("c").lock.unwrap();
        let cle = note36_core::chiffrement::verifier(&verrou, mot_de_passe).unwrap();
        self.trousseau.ouvrir("c", cle);
    }

    fn reecrire(&self, id: &str, texte: &str) {
        let blocs = note(id, texte).blocks;
        self.poser(vec![
            (self.trousseau).preparer_ecriture(&self.item(id), blocs).unwrap(),
        ]);
    }

    /// Texte d'une note protégée, avec ce mot de passe.
    fn dechiffrer(&mut self, id: &str, mot_de_passe: &str) -> String {
        self.trousseau = Trousseau::nouveau();
        self.ouvrir(mot_de_passe);
        self.trousseau.blocs_de(&self.item(id)).unwrap()[0].text.clone()
    }
}

/// Copie du cloud chiffrée avec l'ancien mot de passe de son dossier (l'autre PC était hors
/// ligne quand il a changé). Ajoutée, elle serait illisible, et son fichier, rangé, perdu de vue :
/// elle attend, dossier ouvert ou fermé, protégé ou non, et le reste passe.
#[test]
fn copie_du_cloud_a_l_ancien_mot_de_passe_attend() {
    for (retirer, ouvert) in [(false, false), (false, true), (true, false)] {
        let (racine, dossier) = partage();
        let (mut a, mut b) = deux_pc_avec_coffre(&dossier);
        b.reecrire("n1", "modifiée hors ligne");
        a.ouvrir(MDP);
        if retirer {
            a.operations().retirer_protection("c").unwrap();
        } else {
            a.operations()
                .changer_mot_de_passe("c", MDP, "nouveau-invente")
                .unwrap();
        }
        a.synchroniser(&dossier);
        let copie = copie_du_cloud(&racine, &dossier, &b.item("n1"), "n1-PC-B");
        if !ouvert {
            a.trousseau = Trousseau::nouveau();
        }
        a.poser(vec![note("n2", "part quand même")]);
        let rapport = a.synchroniser(&dossier);
        assert_eq!(a.ids(), ["c", "n1", "n2"], "rien d'illisible n'est ajouté");
        assert!(copie.exists() && rapport.registre_mis_a_jour);
        assert_eq!(rapport.en_attente.len(), 1);
        let voisine = dossier.lire_element("n2").unwrap().unwrap();
        assert_eq!(voisine.blocks[0].text, "part quand même");

        // L'autre PC a toujours sa version, et le choix lui revient.
        let rapport = b.synchroniser(&dossier);
        assert_eq!(b.texte("n2").as_deref(), Some("part quand même"));
        assert!(rapport.refuses.contains_key("c"), "{:?}", rapport.refuses);
        assert_eq!(b.dechiffrer("n1", MDP), "modifiée hors ligne");
        assert!(copie.exists());
    }
}

/// La même copie, faite avec le mot de passe actuel : elle attend l'ouverture du dossier, puis est
/// ajoutée, lisible, et son fichier rangé.
#[test]
fn copie_du_cloud_chiffree_attend_l_ouverture() {
    let (racine, dossier) = partage();
    let (mut a, b) = deux_pc_avec_coffre(&dossier);
    b.reecrire("n1", "autre version");
    let copie = copie_du_cloud(&racine, &dossier, &b.item("n1"), "n1-PC-B");
    a.trousseau = Trousseau::nouveau();
    a.synchroniser(&dossier);
    assert_eq!(a.ids().len(), 3);
    assert!(copie.exists());
    a.ouvrir(MDP);
    a.synchroniser(&dossier);
    assert!(!copie.exists());
    let ajoutee = a.ids().into_iter().find(|id| id.len() > 2).unwrap();
    assert_eq!(a.dechiffrer(&ajoutee, MDP), "autre version");
    assert!(dossier.lire_element(&ajoutee).unwrap().is_some());
}

/// Le client cloud ou l'antivirus tient le fichier d'une copie. Le conflit est tranché quand
/// même, la version écartée ne revient pas en « (copie) », sur aucun PC, et le fichier est rangé à
/// une synchro suivante.
#[cfg(windows)]
#[test]
fn copie_tenue_par_un_autre_programme_rangee_plus_tard() {
    use std::os::windows::fs::OpenOptionsExt;
    let (racine, dossier) = partage();
    let (mut a, mut b) = deux_pc_a_jour(&dossier);
    a.poser(vec![note("n1", "la nôtre")]);
    a.synchroniser(&dossier);
    b.synchroniser(&dossier);
    b.poser(vec![note("n1", "celle de l'autre PC")]);
    b.synchroniser(&dossier);
    let copie = copie_du_cloud(&racine, &dossier, &note("n1", "la nôtre"), "n1-PC-A");
    let identique = copie_du_cloud(&racine, &dossier, &note("n2", "texte"), "n2-PC-A");
    // Lecture et écriture partagées, pas le renommage.
    let tenir = |chemin: &PathBuf| {
        fs::OpenOptions::new()
            .read(true)
            .share_mode(3)
            .open(chemin)
            .unwrap()
    };
    let tenus = [tenir(&copie), tenir(&identique)];

    let appareil = registre::identifiant_appareil(&a.magasin).unwrap();
    let mut cache = CacheDossier::default();
    let mut distant = DistantDossier::new(&dossier, &appareil, "A", &mut cache);
    let analyse = synchro::analyser(&a.magasin, &a.source, &mut distant).unwrap();
    let rapport = synchro::resoudre_conflit(
        &a.magasin,
        &a.trousseau,
        &analyse,
        "n1",
        synchro::Choix::GarderDistant,
        &mut distant,
        3_000,
    )
    .unwrap();
    assert!(rapport.registre_mis_a_jour);
    for _ in 0..2 {
        a.synchroniser(&dossier);
        b.synchroniser(&dossier);
        assert_eq!(a.texte("n1").as_deref(), Some("celle de l'autre PC"));
        assert_eq!((a.ids().len(), b.ids().len()), (10, 10), "aucune « (copie) »");
    }
    assert!(copie.exists() && identique.exists());
    drop(tenus);
    a.synchroniser(&dossier);
    assert!(!copie.exists() && !identique.exists());
}

/// Mot de passe changé, et la synchro s'arrête au milieu des écritures du dossier partagé : la
/// suivante finit, le dossier n'est pas retenu, et l'autre PC lit tout.
#[test]
fn changement_de_mot_de_passe_interrompu_puis_repris() {
    for ecritures in 0..3 {
        let (_racine, dossier) = partage();
        let (mut a, mut b) = deux_pc_avec_coffre(&dossier);
        a.poser(vec![Item {
            parent_id: Some("c".into()),
            lock_owner_id: None,
            ..note("n3", "ajoutée")
        }]);
        a.ouvrir(MDP);
        a.operations().retirer_protection("c").unwrap();
        a.operations().proteger("c", "nouveau-invente", false).unwrap();
        a.trousseau = Trousseau::nouveau();
        let appareil = registre::identifiant_appareil(&a.magasin).unwrap();
        let mut cache = CacheDossier::default();
        let mut distant = DistantDossier::new(&dossier, &appareil, "A", &mut cache);
        distant.interrompre_apres = Some(ecritures);
        let coupee = synchro::synchroniser(&a.magasin, &a.trousseau, &a.source, &mut distant, true, 5);
        assert!(matches!(coupee, Err(ErreurSynchro::Interrompue)));
        let rapport = a.synchroniser(&dossier);
        assert!(rapport.refuses.is_empty(), "{ecritures} : {:?}", rapport.refuses);
        let rapport = b.synchroniser(&dossier);
        assert!(rapport.refuses.is_empty(), "{ecritures} : {:?}", rapport.refuses);
        for (id, texte) in [("n1", "accord"), ("n3", "ajoutée")] {
            assert_eq!(b.dechiffrer(id, "nouveau-invente"), texte);
        }
    }
}
