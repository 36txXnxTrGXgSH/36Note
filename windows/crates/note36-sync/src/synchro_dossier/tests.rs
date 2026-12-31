//! Synchronisation par dossier partagé (FR-080) : deux « PC » (deux magasins) et un dossier
//! commun. Données inventées, dossiers temporaires.

use std::fs;
use std::path::PathBuf;

use note36_core::corbeille::Origine;
use note36_core::doublons::Reunion;
use note36_core::magasin::{Emplacement, ErreurMagasin};
use note36_core::modele::{Block, ItemType, LockInfo};
use note36_core::operations::Operations;

use super::*;
use crate::decision::Action;
use crate::registre::{Source, TYPE_DOSSIER, ajouter_source, lire_registre};
use crate::synchro::{Choix, ErreurSynchro};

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

/// Même course. Le dernier accord est notre version, que l'autre PC n'a jamais eue : ce n'est pas
/// l'ancêtre des deux. Une fusion qui le croirait garderait la sienne seule, sans rien demander.
#[test]
fn notre_version_renommee_par_le_cloud_ne_se_fusionne_pas_en_la_perdant() {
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
    copie_du_cloud(&racine, &dossier, &note("n1", "la nôtre"), "n1-PC-DU-BUREAU");

    let appareil = registre::identifiant_appareil(&a.magasin).unwrap();
    let mut cache = CacheDossier::default();
    let mut distant = DistantDossier::new(&dossier, &appareil, "A", &mut cache);
    let analyse = synchro::analyser(&a.magasin, &a.source, &mut distant).unwrap();
    let crate::decision::Action::Conflit(conflit) = analyse.plan.action("n1") else {
        panic!("un conflit est attendu");
    };
    let base = registre::lire_base(&a.magasin, &a.source, "n1").unwrap();
    let locaux = a.magasin.lire().unwrap();
    let fusion = synchro::versions_du_conflit(
        &a.trousseau,
        conflit,
        base.as_ref(),
        &locaux[0],
        &analyse.distants["n1"],
    )
    .unwrap()
    .fusionner(&[]);
    let textes: Vec<&str> = fusion.blocs.iter().map(|b| b.text.as_str()).collect();
    assert!(
        !fusion.est_complete(),
        "à trancher par l'utilisateur, pas {textes:?}"
    );
}

/// Un dossier renommé sur deux PC à la fois ; le service cloud garde un nom et met l'autre version
/// de côté. L'autre PC passe d'abord : celui dont le nom a été écarté voit quand même la question.
#[test]
fn dossier_renomme_sur_deux_pc_la_question_est_posee() {
    let (racine, dossier) = partage();
    let (mut a, mut b) = (Pc::nouveau(), Pc::nouveau());
    let nomme = |titre: &str| Item {
        id: "d".into(),
        genre: ItemType::Folder,
        title: titre.into(),
        ..Item::default()
    };
    a.poser(vec![nomme("Accord")]);
    a.synchroniser(&dossier);
    b.synchroniser(&dossier);
    b.poser(vec![nomme("Nom du PC B")]);
    b.synchroniser(&dossier);
    a.poser(vec![nomme("Nom du PC A")]);
    dossier.ecrire_element(&nomme("Nom du PC A")).unwrap();
    manifeste_final(&dossier);
    let copie = copie_du_cloud(&racine, &dossier, &nomme("Nom du PC B"), "d-PC-B");

    a.synchroniser(&dossier);
    assert!(copie.exists(), "le PC B ne l'a pas encore vue");
    let rapport = b.synchroniser(&dossier);
    assert!(rapport.en_attente.contains("d"), "remplacé sans question");
    assert_eq!(b.magasin.lire().unwrap()[0].title, "Nom du PC B");
}

/// Note modifiée par l'autre PC, supprimée ici avec son dossier, qui n'est plus nulle part (les
/// fichiers n'arrivent pas tous ensemble). Gardée, elle revient à la racine : rangée dans un
/// dossier qui n'existe pas, elle ne se verrait plus.
#[test]
fn note_gardee_dont_le_dossier_a_disparu_revient_a_la_racine() {
    let (racine, dossier) = partage();
    let mut a = Pc::nouveau();
    let rangement = Item {
        genre: ItemType::Folder,
        blocks: Vec::new(),
        ..note("d", "")
    };
    let dedans = |texte: &str| Item {
        parent_id: Some("d".into()),
        ..note("n1", texte)
    };
    a.poser(vec![rangement, dedans("accord")]);
    a.synchroniser(&dossier);
    Operations::new(&a.magasin, &a.trousseau)
        .supprimer("d", Origine::Application)
        .unwrap();
    dossier.ecrire_element(&dedans("écrit par l'autre PC")).unwrap();
    fs::remove_file(racine.0.join("36Note").join("elements").join("d.36e")).unwrap();
    manifeste_final(&dossier);

    let mut cache = CacheDossier::default();
    let mut distant = DistantDossier::new(&dossier, "appareil-a", "A", &mut cache);
    let analyse = synchro::analyser(&a.magasin, &a.source, &mut distant).unwrap();
    let rapport = synchro::resoudre_conflit(
        &a.magasin,
        &a.trousseau,
        &analyse,
        "n1",
        synchro::Choix::GarderDistant,
        &mut distant,
        2_000,
    )
    .unwrap();
    assert!(rapport.refuses.is_empty());
    assert_eq!(a.texte("n1").unwrap(), "écrit par l'autre PC");
    assert_eq!(a.magasin.lire().unwrap()[0].parent_id, None, "invisible ici");
    assert_eq!(dossier.lire_element("n1").unwrap().unwrap().parent_id, None);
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

/// Une photo manquait à ce PC quand sa note est partie. Il la retrouve (sauvegarde, téléphone) : elle
/// arrive au partage, puis aux autres PC, sans que la note change.
#[test]
fn image_retrouvee_arrive_au_partage_et_aux_autres_pc() {
    let (_racine, dossier) = partage();
    let (mut a, mut b) = (Pc::nouveau(), Pc::nouveau());
    let cle64 = note36_core::chiffrement::Cle::aleatoire().en_base64();
    a.poser(vec![note_avec_image("n1", "texte", "img-1", &cle64)]);
    a.synchroniser(&dossier);
    b.synchroniser(&dossier);
    assert_eq!(dossier.lire_image("img-1").unwrap(), None);

    let donnees = |pc: &Pc| pc.magasin.emplacement().racine().to_path_buf();
    let contenu = "Q2hpZmZyZURlTCdpbWFnZUludmVudGVl";
    note36_core::images::reposer_chiffre(&donnees(&a), "img-1", contenu).unwrap();
    a.synchroniser(&dossier);
    b.synchroniser(&dossier);
    let chez_b = note36_core::images::lire_chiffre(&donnees(&b), "img-1").unwrap();
    assert_eq!(chez_b.as_deref(), Some(contenu));
    // Plus rien à faire ensuite.
    assert!(a.synchroniser(&dossier).appliques.is_empty());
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

/// Note retirée du partage par un PC, et le service cloud garde le manifeste de l'autre, qui la cite
/// encore. L'avis de suppression doit déjà être là, que la synchro ait été coupée ou que la
/// suppression vienne du téléphone de ce PC : sans lui, la note passe pour un fichier perdu et plus
/// aucun PC ne se synchronise jamais.
#[test]
fn suppression_sans_avis_et_manifeste_renomme_rien_de_bloque() {
    for (origine, coupure) in [
        (Origine::Application, Some(0)),
        (Origine::Synchro, None),
        (Origine::Synchro, Some(0)),
    ] {
        let (racine, dossier) = partage();
        let (mut a, mut b) = deux_pc_a_jour(&dossier);
        let (racine_b, dossier_b) = replique(&racine);
        Operations::new(&a.magasin, &a.trousseau)
            .supprimer("n4", origine)
            .unwrap();
        let appareil = registre::identifiant_appareil(&a.magasin).unwrap();
        let mut distant = DistantDossier::new(&dossier, &appareil, "A", &mut a.cache);
        distant.interrompre_apres = coupure;
        let faite = synchro::synchroniser(&a.magasin, &a.trousseau, &a.source, &mut distant, true, 5);
        assert_eq!(faite.is_ok(), coupure.is_none());
        b.poser(vec![note("n2", "modifiée par B")]);
        b.synchroniser(&dossier_b);

        let (chez_a, chez_b) = (racine.0.join("36Note"), racine_b.0.join("36Note"));
        fs::rename(chez_a.join("manifeste.36e"), chez_a.join("manifeste-PC-A.36e")).unwrap();
        for fichier in ["manifeste.36e", "elements/n2.36e"] {
            fs::copy(chez_b.join(fichier), chez_a.join(fichier)).unwrap();
        }
        for pc in [&mut b, &mut a] {
            pc.synchroniser(&dossier);
            assert_eq!(pc.ids().len(), 9);
            assert_eq!(pc.texte("n2").as_deref(), Some("modifiée par B"));
        }
    }
}

/// Le service cloud livre à B le manifeste où A a retiré une note, mais pas encore ce retrait : B la remet
/// dans le manifeste. Le retrait arrive ensuite, avec son avis : la note est supprimée, pas perdue, et
/// personne n'est bloqué. Revenue depuis dans une autre version, elle est attendue.
#[test]
fn retrait_livre_apres_le_manifeste_rien_de_bloque() {
    for premier in ["A", "B"] {
        let (racine, dossier) = partage();
        let (mut a, mut b) = deux_pc_a_jour(&dossier);
        let (racine_b, dossier_b) = replique(&racine);
        supprimer(&a, "n4");
        a.synchroniser(&dossier);
        b.poser(vec![note("n2", "modifiée par B")]);
        b.synchroniser(&dossier_b);
        let (chez_a, chez_b) = (racine.0.join("36Note"), racine_b.0.join("36Note"));
        fs::rename(chez_b.join("manifeste.36e"), chez_b.join("manifeste-PC-B.36e")).unwrap();
        fs::copy(chez_a.join("manifeste.36e"), chez_b.join("manifeste.36e")).unwrap();
        b.synchroniser(&dossier_b);

        fs::remove_file(chez_b.join("elements/n4.36e")).unwrap();
        for avis in fs::read_dir(chez_a.join("suppressions")).unwrap() {
            let avis = avis.unwrap();
            fs::copy(avis.path(), chez_b.join("suppressions").join(avis.file_name())).unwrap();
        }
        let mut ordre = [&mut a, &mut b];
        if premier == "B" {
            ordre.reverse();
        }
        for pc in ordre {
            pc.synchroniser(&dossier_b);
            assert_eq!(pc.ids().len(), 9);
        }
        a.synchroniser(&dossier_b);
        assert_eq!(a.texte("n2").as_deref(), Some("modifiée par B"));

        // Remise par A, elle n'est pas encore arrivée ; l'ancien avis, si.
        let appareil = registre::identifiant_appareil(&a.magasin).unwrap();
        let ancien = dossier_b.lire_suppressions(&appareil).unwrap();
        assert!(ancien.avis.iter().any(|avis| avis.id == "n4"));
        a.poser(vec![note("n4", "revenue")]);
        a.synchroniser(&dossier_b);
        dossier_b.ecrire_suppressions(&appareil, &ancien).unwrap();
        fs::remove_file(chez_b.join("elements/n4.36e")).unwrap();
        let appareil = registre::identifiant_appareil(&b.magasin).unwrap();
        let mut distant = DistantDossier::new(&dossier_b, &appareil, "B", &mut b.cache);
        let essai = synchro::synchroniser(&b.magasin, &b.trousseau, &b.source, &mut distant, true, 5);
        assert!(
            matches!(essai, Err(synchro::ErreurSynchro::ListeIncomplete(_))),
            "{essai:?}"
        );
    }
}

/// Une synchro coupée juste avant d'envoyer : ce qui arrivait est déjà sur le PC.
struct SansEnvoi<'a>(DistantDossier<'a>);

impl Distant for SansEnvoi<'_> {
    fn etat(&mut self) -> Resultat<EtatDistant> {
        self.0.etat()
    }
    fn lire(&mut self, ids: &[String]) -> Resultat<Vec<Item>> {
        self.0.lire(ids)
    }
    fn lire_image(&mut self, id: &str) -> Resultat<Option<String>> {
        self.0.lire_image(id)
    }
    fn appliquer(&mut self, _envoi: &Envoi) -> Resultat<Retour> {
        Err(ErreurSynchro::Interrompue)
    }
}

/// A modifie une note et en ajoute une ; B supprime la première sans avoir reçu la suite. Le service cloud
/// garde le manifeste de B et renomme celui de A. L'avis de B parle de l'ancienne version : celle de A n'a
/// pas de retrait à attendre, et aucun PC n'est bloqué, même si B n'est pas allé au bout.
#[test]
fn version_plus_recente_que_la_suppression_rien_de_bloque() {
    for coupee in [false, true] {
        let (racine, dossier) = partage();
        let (mut a, mut b) = deux_pc_a_jour(&dossier);
        let (racine_b, dossier_b) = replique(&racine);
        a.poser(vec![note("n4", "modifiée par A"), note("m1", "ajoutée par A")]);
        a.synchroniser(&dossier);
        supprimer(&b, "n4");
        b.synchroniser(&dossier_b);

        let (chez_a, chez_b) = (racine.0.join("36Note"), racine_b.0.join("36Note"));
        fs::rename(chez_a.join("manifeste.36e"), chez_a.join("manifeste-PC-A.36e")).unwrap();
        fs::copy(chez_b.join("manifeste.36e"), chez_a.join("manifeste.36e")).unwrap();
        for avis in fs::read_dir(chez_b.join("suppressions")).unwrap() {
            let avis = avis.unwrap();
            fs::copy(avis.path(), chez_a.join("suppressions").join(avis.file_name())).unwrap();
        }
        if coupee {
            b.poser(vec![note("n5", "à envoyer")]);
            let appareil = registre::identifiant_appareil(&b.magasin).unwrap();
            let mut distant = SansEnvoi(DistantDossier::new(&dossier, &appareil, "B", &mut b.cache));
            synchro::synchroniser(&b.magasin, &b.trousseau, &b.source, &mut distant, true, 5).unwrap_err();
            assert!(b.ids().contains(&"m1".to_owned()), "reçue avant la coupure");
            b.synchroniser(&dossier);
        }
        a.synchroniser(&dossier);
        assert_eq!(a.texte("n4").as_deref(), Some("modifiée par A"));
        trancher(&mut b, &dossier, || (), &[("n4", Choix::GarderDistant)]);
        for pc in [&mut a, &mut b] {
            pc.synchroniser(&dossier);
            assert_eq!(pc.ids().len(), 11);
            assert_eq!(pc.texte("n4").as_deref(), Some("modifiée par A"));
        }
    }
}

/// Le service cloud renomme le manifeste d'un autre PC, et le livre avant les fichiers dont il parle.
/// Il reste en place jusqu'à leur arrivée : rangé trop tôt, plus rien ne les expliquerait, et aucun PC
/// ne se synchroniserait plus jamais.
#[test]
fn manifeste_renomme_livre_avant_ses_fichiers_rien_de_bloque() {
    for supprimee in [false, true] {
        let (racine, dossier) = partage();
        let (mut a, mut b) = deux_pc_a_jour(&dossier);
        let (racine_b, dossier_b) = replique(&racine);
        a.poser(vec![note("n1", "modifiée par A")]);
        a.synchroniser(&dossier);
        if supprimee {
            supprimer(&b, "n4");
        } else {
            b.poser(vec![note("n4", "modifiée par B")]);
        }
        b.synchroniser(&dossier_b);

        let (chez_a, chez_b) = (racine.0.join("36Note"), racine_b.0.join("36Note"));
        fs::copy(chez_b.join("manifeste.36e"), chez_a.join("manifeste-PC-B.36e")).unwrap();
        if supprimee {
            let avis = format!(
                "suppressions/{}.36e",
                registre::identifiant_appareil(&b.magasin).unwrap()
            );
            fs::copy(chez_b.join(&avis), chez_a.join(&avis)).unwrap();
        }
        a.synchroniser(&dossier);
        if supprimee {
            fs::remove_file(chez_a.join("elements/n4.36e")).unwrap();
        } else {
            fs::copy(chez_b.join("elements/n4.36e"), chez_a.join("elements/n4.36e")).unwrap();
        }
        for pc in [&mut a, &mut b] {
            pc.synchroniser(&dossier);
            assert_eq!(pc.texte("n1").as_deref(), Some("modifiée par A"));
            let attendu = (!supprimee).then_some("modifiée par B");
            assert_eq!(pc.texte("n4").as_deref(), attendu);
        }
        assert!(
            !chez_a.join("manifeste-PC-B.36e").exists(),
            "rangé une fois tout arrivé"
        );
    }
}

/// Une synchro coupée laisse un manifeste « en cours », avec l'état visé et celui d'avant. Renommé par le
/// service cloud, il explique encore les deux : la note pas encore réécrite n'arrête aucun PC.
#[test]
fn manifeste_en_cours_renomme_rien_de_bloque() {
    let (racine, dossier) = partage();
    let (mut a, mut b) = deux_pc_a_jour(&dossier);
    let (racine_b, dossier_b) = replique(&racine);
    a.poser(vec![note("n1", "modifiée par A")]);
    a.synchroniser(&dossier);
    let ecrire = |b: &Pc, texte| b.poser(vec![note("n4", texte), note("n5", texte)]);
    ecrire(&b, "modifiée par B");
    b.synchroniser(&dossier_b);
    ecrire(&b, "puis encore par B");
    let appareil = registre::identifiant_appareil(&b.magasin).unwrap();
    let mut distant = DistantDossier::new(&dossier_b, &appareil, "B", &mut b.cache);
    distant.interrompre_apres = Some(0);
    synchro::synchroniser(&b.magasin, &b.trousseau, &b.source, &mut distant, true, 5).unwrap_err();

    let (chez_a, chez_b) = (racine.0.join("36Note"), racine_b.0.join("36Note"));
    fs::copy(chez_b.join("manifeste.36e"), chez_a.join("manifeste-PC-B.36e")).unwrap();
    for fichier in ["elements/n4.36e", "elements/n5.36e"] {
        fs::copy(chez_b.join(fichier), chez_a.join(fichier)).unwrap();
    }
    a.synchroniser(&dossier);
    assert_eq!(a.texte("n4").as_deref(), Some("puis encore par B"));
    assert_eq!(
        a.texte("n5").as_deref(),
        Some("modifiée par B"),
        "pas encore réécrite"
    );
    b.synchroniser(&dossier);
    a.synchroniser(&dossier);
    for pc in [&a, &b] {
        assert_eq!(pc.texte("n1").as_deref(), Some("modifiée par A"));
        assert_eq!(pc.texte("n4").as_deref(), Some("puis encore par B"));
        assert_eq!(pc.texte("n5").as_deref(), Some("puis encore par B"));
    }
}

/// Le service cloud livre une note avant le nouveau dossier où elle est rangée : on attend. Prise tout de
/// suite, elle irait à la racine, et n'aurait plus ce dossier sur aucun PC.
#[test]
fn note_livree_avant_son_dossier_attend() {
    let (racine, dossier) = partage();
    let (mut a, mut b) = deux_pc_a_jour(&dossier);
    let (racine_b, dossier_b) = replique(&racine);
    let operations = Operations::new(&a.magasin, &a.trousseau);
    let nouveau = operations.creer_dossier(None, "Nouveau", 0).unwrap();
    let blocs = note("x", "rangée").blocks;
    let rangee = operations.creer_note(Some(&nouveau), "Rangée", 0, blocs).unwrap();
    a.synchroniser(&dossier);
    b.poser(vec![note("n4", "modifiée par B")]);
    b.synchroniser(&dossier_b);

    let (chez_a, chez_b) = (racine.0.join("36Note"), racine_b.0.join("36Note"));
    let livrer = |fichier: &str, nom: &str| fs::copy(chez_a.join(fichier), chez_b.join(nom)).unwrap();
    let fichier = format!("elements/{rangee}.36e");
    livrer(&fichier, &fichier);
    let appareil = registre::identifiant_appareil(&b.magasin).unwrap();
    let mut distant = DistantDossier::new(&dossier_b, &appareil, "B", &mut b.cache);
    let essai = synchro::synchroniser(&b.magasin, &b.trousseau, &b.source, &mut distant, true, 5);
    assert!(
        matches!(essai, Err(synchro::ErreurSynchro::ListeIncomplete(_))),
        "{essai:?}"
    );
    let fichier = format!("elements/{nouveau}.36e");
    livrer(&fichier, &fichier);
    livrer("manifeste.36e", "manifeste-PC-A.36e");
    for pc in [&mut b, &mut a] {
        pc.synchroniser(&dossier_b);
        let base = pc.magasin.lire().unwrap();
        let arrivee = base.iter().find(|i| i.id == rangee).unwrap();
        assert_eq!(arrivee.parent_id.as_deref(), Some(nouveau.as_str()));
        assert_eq!(pc.texte("n4").as_deref(), Some("modifiée par B"));
    }
}

/// Son dossier n'arrive jamais : au bout d'un jour la note va à la racine, le PC n'est pas bloqué.
#[test]
fn note_dont_le_dossier_n_arrive_jamais_va_a_la_racine() {
    let (racine, dossier) = partage();
    let (mut a, mut b) = deux_pc_a_jour(&dossier);
    let (racine_b, dossier_b) = replique(&racine);
    let operations = Operations::new(&a.magasin, &a.trousseau);
    let nouveau = operations.creer_dossier(None, "Nouveau", 0).unwrap();
    let blocs = note("x", "rangée").blocks;
    let rangee = operations.creer_note(Some(&nouveau), "Rangée", 0, blocs).unwrap();
    a.synchroniser(&dossier);

    let fichier = format!("elements/{rangee}.36e");
    let livree = racine_b.0.join("36Note").join(&fichier);
    fs::copy(racine.0.join("36Note").join(&fichier), &livree).unwrap();
    let hier = std::time::SystemTime::now() - std::time::Duration::from_secs(25 * 60 * 60);
    let ouvert = fs::File::options().write(true).open(&livree).unwrap();
    ouvert.set_modified(hier).unwrap();
    drop(ouvert);
    b.synchroniser(&dossier_b);
    let base = b.magasin.lire().unwrap();
    let arrivee = base.iter().find(|i| i.id == rangee).unwrap();
    assert_eq!(arrivee.parent_id, None);
    assert_eq!(b.texte(&rangee).as_deref(), Some("rangée"));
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

/// Mot de passe changé sur un PC, note ajoutée au dossier sur l'autre, avant que le service cloud ne
/// livre : cette note est chiffrée avec un mot de passe que le partage n'a plus. Elle seule attend, le
/// reste passe, et ce que dit le message suffit.
#[test]
fn note_a_l_ancien_mot_de_passe_livree_par_le_cloud() {
    let (racine, dossier) = partage();
    let (mut a, mut b) = deux_pc_avec_coffre(&dossier);
    let (racine_b, dossier_b) = replique(&racine);
    a.ouvrir(MDP);
    (a.operations().changer_mot_de_passe("c", MDP, "nouveau-invente")).unwrap();
    a.synchroniser(&dossier);
    let blocs = note("x", "ajoutée par B").blocks;
    let ajoutee = b.operations().creer_note(Some("c"), "Ajoutée", 0, blocs).unwrap();
    b.poser(vec![note("n2", "part quand même")]);
    b.synchroniser(&dossier_b);
    let (chez_a, chez_b) = (racine.0.join("36Note"), racine_b.0.join("36Note"));
    for (de, vers) in [
        (
            format!("elements/{ajoutee}.36e"),
            format!("elements/{ajoutee}.36e"),
        ),
        ("elements/n2.36e".into(), "elements/n2.36e".into()),
        ("manifeste.36e".into(), "manifeste-PC-B.36e".into()),
    ] {
        fs::copy(chez_b.join(de), chez_a.join(vers)).unwrap();
    }

    let rapport = a.synchroniser(&dossier);
    assert_eq!(a.texte("n2").as_deref(), Some("part quand même"));
    assert!(rapport.refuses["c"].contains("Retirez son mot de passe partout"));
    assert_eq!(a.ids(), ["c", "n1", "n2"], "rien d'illisible n'est ajouté");
    a.operations().retirer_protection("c").unwrap();
    b.synchroniser(&dossier);
    b.operations().retirer_protection("c").unwrap();
    for _ in 0..2 {
        a.synchroniser(&dossier);
        b.synchroniser(&dossier);
    }
    for pc in [&mut a, &mut b] {
        assert_eq!(pc.texte(&ajoutee).as_deref(), Some("ajoutée par B"));
        assert_eq!(pc.ids().len(), 4);
        assert!(pc.synchroniser(&dossier).refuses.is_empty());
    }
}

/// Mot de passe changé par un autre PC entre l'analyse et l'écriture : la note ajoutée ici, chiffrée avec
/// l'ancien, n'entre pas dans le partage, où plus rien ne l'ouvrirait.
#[test]
fn mot_de_passe_change_par_l_autre_pc_pendant_l_envoi_d_une_note() {
    let (_racine, dossier) = partage();
    let (mut a, mut b) = deux_pc_avec_coffre(&dossier);
    a.ouvrir(MDP);
    (a.operations().changer_mot_de_passe("c", MDP, "nouveau-invente")).unwrap();
    let blocs = note("x", "ajoutée par B").blocks;
    let ajoutee = b.operations().creer_note(Some("c"), "Ajoutée", 0, blocs).unwrap();
    b.poser(vec![note("n2", "part quand même")]);

    let appareil = registre::identifiant_appareil(&b.magasin).unwrap();
    let mut distant = DistantDossier::new(&dossier, &appareil, "B", &mut b.cache);
    let analyse = synchro::analyser(&b.magasin, &b.source, &mut distant).unwrap();
    a.synchroniser(&dossier);
    let acceptes = (analyse.plan.automatiques(true).into_iter())
        .map(str::to_owned)
        .collect();
    let (magasin, trousseau) = (&b.magasin, &b.trousseau);
    let rapport = synchro::appliquer(magasin, trousseau, &analyse, &acceptes, true, &mut distant, 5).unwrap();
    assert!(rapport.refuses.contains_key(&ajoutee), "{:?}", rapport.refuses);
    assert!(dossier.lire_element(&ajoutee).unwrap().is_none());
    let partie = dossier.lire_element("n2").unwrap().unwrap();
    assert_eq!(partie.blocks[0].text, "part quand même");
}

/// Mot de passe changé sur un PC, note ajoutée au dossier sur l'autre : un sous-dossier modifié attend
/// avec lui. Parti seul, il aurait changé des deux côtés une fois le mot de passe retiré partout, et
/// retenu le dossier pour toujours. Modifié des deux côtés, il attend aussi : la question vient après.
#[test]
fn sous_dossier_modifie_attend_avec_son_dossier_protege() {
    for des_deux_cotes in [false, true] {
        sous_dossier_renomme_puis_mot_de_passe_retire(des_deux_cotes);
    }
}

fn sous_dossier_renomme_puis_mot_de_passe_retire(des_deux_cotes: bool) {
    let (_racine, dossier) = partage();
    let (mut a, mut b) = deux_pc_avec_coffre(&dossier);
    a.ouvrir(MDP);
    let sous = a
        .operations()
        .creer_dossier(Some("c"), "Sous-dossier", 0)
        .unwrap();
    a.synchroniser(&dossier);
    b.synchroniser(&dossier);
    let blocs = note("x", "ajoutée par A").blocks;
    let ajoutee = a.operations().creer_note(Some("c"), "Ajoutée", 0, blocs).unwrap();
    if des_deux_cotes {
        a.operations().renommer(&sous, "Renommé par A").unwrap();
    }
    a.synchroniser(&dossier);
    (b.operations().changer_mot_de_passe("c", MDP, "nouveau-invente")).unwrap();
    b.operations().renommer(&sous, "Renommé par B").unwrap();
    let rapport = b.synchroniser(&dossier);
    assert!(rapport.refuses["c"].contains("Retirez son mot de passe partout"));
    let appareil = registre::identifiant_appareil(&b.magasin).unwrap();
    let mut distant = DistantDossier::new(&dossier, &appareil, "B", &mut b.cache);
    let analyse = synchro::analyser(&b.magasin, &b.source, &mut distant).unwrap();
    assert!(
        analyse.retenus["c"].membres.contains(&sous),
        "pas de question avant"
    );

    for pc in [&a, &b] {
        pc.operations().retirer_protection("c").unwrap();
    }
    for _ in 0..2 {
        a.synchroniser(&dossier);
        b.synchroniser(&dossier);
    }
    // Il ne reste que le nom à choisir, sur un seul des deux.
    assert!(a.synchroniser(&dossier).refuses.is_empty());
    assert!(b.synchroniser(&dossier).refuses.is_empty());
    for pc in [&a, &b] {
        assert!(pc.item("c").lock.is_none());
        assert_eq!(pc.texte(&ajoutee).as_deref(), Some("ajoutée par A"));
    }
}

/// La version de l'autre PC est chiffrée avec un mot de passe qui n'est plus nulle part : changé, ou
/// retiré, sur celui-ci. Écartée, rien ne l'ouvrirait plus. Le choix est refusé, le message dit quoi
/// faire, et cela suffit pour la retrouver.
#[test]
fn choix_refuse_si_plus_rien_n_ouvre_la_version_de_l_autre_pc() {
    for retire in [false, true] {
        let (racine, dossier) = partage();
        let (mut a, mut b) = deux_pc_avec_coffre(&dossier);
        a.ouvrir(MDP);
        let (racine_b, dossier_b) = replique(&racine);
        b.reecrire("n1", "écrit par B");
        b.synchroniser(&dossier_b);
        if retire {
            a.operations().retirer_protection("c").unwrap();
            a.operations().renommer("n1", "Titre de A").unwrap();
        } else {
            (a.operations().changer_mot_de_passe("c", MDP, "nouveau-invente")).unwrap();
        }
        a.synchroniser(&dossier);
        // Le service cloud garde la note de B, et renomme celle de A.
        let (chez_a, chez_b) = (racine.0.join("36Note"), racine_b.0.join("36Note"));
        fs::rename(
            chez_a.join("elements/n1.36e"),
            chez_a.join("elements/n1-PC-A.36e"),
        )
        .unwrap();
        fs::copy(chez_b.join("elements/n1.36e"), chez_a.join("elements/n1.36e")).unwrap();
        fs::copy(chez_b.join("manifeste.36e"), chez_a.join("manifeste-PC-B.36e")).unwrap();
        a.synchroniser(&dossier);

        let appareil = registre::identifiant_appareil(&a.magasin).unwrap();
        let mut distant = DistantDossier::new(&dossier, &appareil, "A", &mut a.cache);
        let analyse = synchro::analyser(&a.magasin, &a.source, &mut distant).unwrap();
        for choix in [synchro::Choix::GarderPc, synchro::Choix::GarderDistant] {
            let rapport =
                synchro::resoudre_conflit(&a.magasin, &a.trousseau, &analyse, "n1", choix, &mut distant, 1)
                    .unwrap();
            assert!(
                rapport.refuses["n1"].contains("Retirez son mot"),
                "{:?}",
                rapport.refuses
            );
        }
        assert!(a.operations().lister_corbeille().unwrap().is_empty());

        for pc in [&a, &b] {
            if pc.item("c").lock.is_some() {
                pc.operations().retirer_protection("c").unwrap();
            }
        }
        a.synchroniser(&dossier);
        b.synchroniser(&dossier);
        a.synchroniser(&dossier);
        assert_eq!(b.texte("n1").as_deref(), Some("écrit par B"));
        assert!(
            dossier.lire_element("n1").unwrap().unwrap().encrypted.is_none(),
            "lisible"
        );
    }
}

/// Mot de passe mis sur deux PC à la fois, puis dossier supprimé par A : le service cloud garde le dossier
/// de A et la note de B. Reprise par A, la note serait dans un dossier dont le mot de passe ne l'ouvre pas.
#[test]
fn note_reprise_avec_un_dossier_qui_ne_l_ouvre_pas() {
    for ouvert in [true, false] {
        let (racine, dossier) = partage();
        let (mut a, mut b) = deux_pc_avec_coffre(&dossier);
        a.ouvrir(MDP);
        a.operations().retirer_protection("c").unwrap();
        a.synchroniser(&dossier);
        b.synchroniser(&dossier);
        let (racine_b, dossier_b) = replique(&racine);
        for (pc, dossier, mdp) in [
            (&mut a, &dossier, "celui-de-a"),
            (&mut b, &dossier_b, "celui-de-b"),
        ] {
            pc.operations().proteger("c", mdp, false).unwrap();
            pc.synchroniser(dossier);
        }
        a.operations().supprimer("c", Origine::Application).unwrap();
        if !ouvert {
            a.trousseau = Trousseau::nouveau();
        }
        let (chez_a, chez_b) = (racine.0.join("36Note"), racine_b.0.join("36Note"));
        fs::rename(
            chez_a.join("elements/n1.36e"),
            chez_a.join("elements/n1-PC-A.36e"),
        )
        .unwrap();
        for (de, vers) in [
            ("elements/n1.36e", "elements/n1.36e"),
            ("elements/c.36e", "elements/c-PC-B.36e"),
            ("manifeste.36e", "manifeste-PC-B.36e"),
        ] {
            fs::copy(chez_b.join(de), chez_a.join(vers)).unwrap();
        }

        let appareil = registre::identifiant_appareil(&a.magasin).unwrap();
        let mut distant = DistantDossier::new(&dossier, &appareil, "A", &mut a.cache);
        let analyse = synchro::analyser(&a.magasin, &a.source, &mut distant).unwrap();
        let choix = synchro::Choix::GarderDistant;
        let rapport =
            synchro::resoudre_conflit(&a.magasin, &a.trousseau, &analyse, "n1", choix, &mut distant, 1)
                .unwrap();
        assert!(
            rapport.refuses["n1"].contains("Retirez son mot"),
            "ouvert {ouvert} : {:?}",
            rapport.refuses
        );
        assert!(!a.ids().contains(&"n1".to_owned()));
        assert_eq!(b.dechiffrer("n1", "celui-de-b"), "accord");
    }
}

/// Sous-dossiers du même nom créés sur deux PC, réunis par une synchro coupée avant l'accord. Le mot de
/// passe de leur dossier retiré ensuite passe quand même : ce sous-dossier n'est pas « créé des deux côtés ».
#[test]
fn sous_dossiers_reunis_par_une_synchro_coupee_rien_de_bloque() {
    let (_racine, dossier) = partage();
    let (mut a, mut b) = deux_pc_avec_coffre(&dossier);
    let du_meme_nom = |id: &str| Item {
        id: id.into(),
        parent_id: Some("c".into()),
        genre: ItemType::Folder,
        title: "Le même".into(),
        lock_owner_id: Some("c".into()),
        ..Item::default()
    };
    a.poser(vec![du_meme_nom("s-a")]);
    a.synchroniser(&dossier);
    b.poser(vec![
        Item {
            created_at: 7,
            ..du_meme_nom("s-b")
        },
        note("n2", "à envoyer"),
    ]);
    let appareil = registre::identifiant_appareil(&b.magasin).unwrap();
    let mut distant = SansEnvoi(DistantDossier::new(&dossier, &appareil, "B", &mut b.cache));
    let analyse = synchro::analyser(&b.magasin, &b.source, &mut distant).unwrap();
    let acceptes: BTreeSet<String> = (analyse.plan.automatiques(true).into_iter())
        .map(str::to_owned)
        .collect();
    let coupee = synchro::appliquer(
        &b.magasin,
        &b.trousseau,
        &analyse,
        &acceptes,
        true,
        &mut distant,
        1,
    );
    assert!(matches!(coupee, Err(ErreurSynchro::Interrompue)), "{coupee:?}");
    assert_eq!(b.ids(), ["c", "n1", "n2", "s-a"], "réunis");

    b.operations().retirer_protection("c").unwrap();
    let rapport = b.synchroniser(&dossier);
    assert!(
        rapport.refuses.is_empty() && rapport.en_attente.is_empty(),
        "{rapport:?}"
    );
    a.synchroniser(&dossier);
    assert!(a.item("c").lock.is_none());
    assert_eq!(a.texte("n1").as_deref(), Some("accord"));
    assert_eq!(a.ids(), b.ids());
}

/// Sous-dossier renommé par A, mot de passe du dossier changé par B au même moment, réunis par le service
/// cloud ; et une note ajoutée par A. Le retirer partout suffit : perdre ce mot de passe n'est pas un
/// changement du sous-dossier, et ne le met pas en conflit avec son nouveau nom.
#[test]
fn sous_dossier_renomme_par_a_mot_de_passe_change_par_b() {
    let (racine, dossier) = partage();
    let (mut a, mut b) = deux_pc_avec_coffre(&dossier);
    a.ouvrir(MDP);
    let sous = (a.operations().creer_dossier(Some("c"), "Sous-dossier", 0)).unwrap();
    a.synchroniser(&dossier);
    b.synchroniser(&dossier);
    let (racine_b, dossier_b) = replique(&racine);
    a.operations().renommer(&sous, "Renommé par A").unwrap();
    a.synchroniser(&dossier);
    let blocs = note("x", "ajoutée par A").blocks;
    let ajoutee = a.operations().creer_note(Some("c"), "Ajoutée", 0, blocs).unwrap();
    (b.operations().changer_mot_de_passe("c", MDP, "nouveau-invente")).unwrap();
    b.synchroniser(&dossier_b);
    let (chez_a, chez_b) = (racine.0.join("36Note"), racine_b.0.join("36Note"));
    for (de, vers) in [
        ("elements/c.36e", "elements/c.36e"),
        ("elements/n1.36e", "elements/n1.36e"),
        ("manifeste.36e", "manifeste-PC-B.36e"),
    ] {
        fs::copy(chez_b.join(de), chez_a.join(vers)).unwrap();
    }
    let rapport = a.synchroniser(&dossier);
    assert!(
        rapport.refuses["c"].contains("Retirez son mot de passe partout"),
        "{:?}",
        rapport.refuses
    );

    for pc in [&a, &b] {
        pc.operations().retirer_protection("c").unwrap();
    }
    for _ in 0..2 {
        b.synchroniser(&dossier);
        a.synchroniser(&dossier);
    }
    for pc in [&mut a, &mut b] {
        assert!(pc.synchroniser(&dossier).refuses.is_empty());
        assert!(pc.item("c").lock.is_none());
        assert_eq!(pc.item(&sous).title, "Renommé par A");
        assert_eq!(pc.texte(&ajoutee).as_deref(), Some("ajoutée par A"));
    }
}

/// Un sous-dossier sorti du dossier protégé qui attend passe, lui : c'est un moyen de s'en sortir.
#[test]
fn sous_dossier_sorti_du_dossier_protege_qui_attend() {
    let (_racine, dossier) = partage();
    let (mut a, mut b) = deux_pc_avec_coffre(&dossier);
    a.ouvrir(MDP);
    let sous = a
        .operations()
        .creer_dossier(Some("c"), "Sous-dossier", 0)
        .unwrap();
    a.synchroniser(&dossier);
    b.synchroniser(&dossier);
    a.reecrire("n1", "modifiée par A");
    a.synchroniser(&dossier);
    (b.operations().changer_mot_de_passe("c", MDP, "nouveau-invente")).unwrap();
    b.operations().deplacer(&sous, None).unwrap();
    let rapport = b.synchroniser(&dossier);
    assert!(rapport.refuses.contains_key("c") && rapport.appliques.contains(&sous));
    a.synchroniser(&dossier);
    assert_eq!(a.item(&sous).parent_id, None);
}

/// Mot de passe mis sur deux PC à la fois, note changée des deux côtés : le retirer partout ne suffit
/// pas, chaque PC attend l'autre. Le message dit aussi de sortir les notes du dossier, et cela suffit.
#[test]
fn mot_de_passe_mis_sur_deux_pc_sortir_les_notes_suffit() {
    let (racine, dossier) = partage();
    let (mut a, mut b) = deux_pc_avec_coffre(&dossier);
    a.ouvrir(MDP);
    a.operations().retirer_protection("c").unwrap();
    a.synchroniser(&dossier);
    b.synchroniser(&dossier);
    let (racine_b, dossier_b) = replique(&racine);
    a.operations().proteger("c", MDP, false).unwrap();
    a.synchroniser(&dossier);
    b.operations().proteger("c", "autre-invente", false).unwrap();
    b.reecrire("n1", "écrit par B");
    b.synchroniser(&dossier_b);
    let (chez_a, chez_b) = (racine.0.join("36Note"), racine_b.0.join("36Note"));
    fs::rename(
        chez_a.join("elements/n1.36e"),
        chez_a.join("elements/n1-PC-A.36e"),
    )
    .unwrap();
    fs::copy(chez_b.join("elements/n1.36e"), chez_a.join("elements/n1.36e")).unwrap();
    fs::copy(chez_b.join("elements/c.36e"), chez_a.join("elements/c-PC-B.36e")).unwrap();
    fs::copy(chez_b.join("manifeste.36e"), chez_a.join("manifeste-PC-B.36e")).unwrap();
    a.reecrire("n1", "écrit par A");
    // Dossier fermé : ce PC ne sait pas que la note de B n'est pas chiffrée avec son mot de passe.
    a.trousseau = Trousseau::nouveau();
    a.synchroniser(&dossier);

    a.ouvrir(MDP);
    for pc in [&a, &b] {
        pc.operations().retirer_protection("c").unwrap();
    }
    let mut en_deux_tours = || {
        for _ in 0..2 {
            a.synchroniser(&dossier);
            b.synchroniser(&dossier);
        }
        for pc in [&a, &b] {
            pc.operations().deplacer("n1", None).unwrap();
        }
        (a.synchroniser(&dossier), b.synchroniser(&dossier))
    };
    let mut refus = en_deux_tours().0.refuses;
    assert!(
        refus
            .remove("c")
            .unwrap()
            .contains("sortez-en les notes et les sous-dossiers")
    );
    assert!(refus.is_empty());
    let (chez_a, chez_b) = en_deux_tours();
    assert!(chez_a.refuses.is_empty() && chez_b.refuses.is_empty());
    // Il ne reste qu'à choisir entre les deux textes, tous deux en clair.
    assert!(a.texte("n1").is_some() && b.texte("n1").is_some());
}

/// Le message demande de sortir les sous-dossiers du dossier qui attend. L'un d'eux a été épinglé sur
/// l'autre PC : la question doit se poser. Cachée, elle retenait le dossier, protégé là-bas pour toujours.
#[test]
fn sous_dossier_sorti_ici_et_epingle_la_bas_la_question_se_pose() {
    for choix in [Choix::GarderPc, Choix::GarderDistant] {
        let (_racine, dossier) = partage();
        let (mut a, mut b) = deux_pc_avec_coffre(&dossier);
        a.ouvrir(MDP);
        let sous = (a.operations().creer_dossier(Some("c"), "Sous-dossier", 0)).unwrap();
        a.synchroniser(&dossier);
        b.synchroniser(&dossier);
        a.operations().epingler(&sous, true).unwrap();
        a.synchroniser(&dossier);
        (b.operations().changer_mot_de_passe("c", MDP, "nouveau-invente")).unwrap();
        b.operations().deplacer(&sous, None).unwrap();
        b.synchroniser(&dossier);
        b.ouvrir("nouveau-invente");
        b.operations().retirer_protection("c").unwrap();
        b.operations().deplacer("n1", None).unwrap();
        b.synchroniser(&dossier);

        let appareil = registre::identifiant_appareil(&b.magasin).unwrap();
        let mut distant = DistantDossier::new(&dossier, &appareil, "B", &mut b.cache);
        let analyse = synchro::analyser(&b.magasin, &b.source, &mut distant).unwrap();
        synchro::resoudre_conflit(
            &b.magasin,
            &b.trousseau,
            &analyse,
            &sous,
            choix.clone(),
            &mut distant,
            1,
        )
        .unwrap();
        for _ in 0..2 {
            assert!(b.synchroniser(&dossier).refuses.is_empty());
            assert!(a.synchroniser(&dossier).refuses.is_empty());
        }
        for pc in [&a, &b] {
            assert!(pc.item("c").lock.is_none());
            assert_eq!(pc.item(&sous).pinned, choix == Choix::GarderDistant);
            assert_eq!(pc.item(&sous).parent_id.is_some(), choix == Choix::GarderDistant);
            assert_eq!(pc.texte("n1"), b.texte("n1"));
        }
    }
}

/// Dossier protégé sur un PC, renommé sur l'autre : le service cloud garde le second, et le mot de passe
/// n'est plus que dans la copie renommée. La version écartée d'une note doit pourtant s'ouvrir.
#[test]
fn version_ecartee_dont_le_mot_de_passe_est_dans_une_copie_du_cloud() {
    let (racine, dossier) = partage();
    let (mut a, mut b) = deux_pc_avec_coffre(&dossier);
    a.ouvrir(MDP);
    a.operations().retirer_protection("c").unwrap();
    a.synchroniser(&dossier);
    b.synchroniser(&dossier);
    let (racine_b, dossier_b) = replique(&racine);
    a.poser(vec![Item {
        parent_id: Some("c".into()),
        ..note("n1", "modifiée par A")
    }]);
    a.operations().proteger("c", MDP, false).unwrap();
    a.synchroniser(&dossier);
    b.operations().renommer("c", "Renommé par B").unwrap();
    b.synchroniser(&dossier_b);
    let (chez_a, chez_b) = (racine.0.join("36Note"), racine_b.0.join("36Note"));
    fs::rename(chez_a.join("elements/c.36e"), chez_a.join("elements/c-PC-A.36e")).unwrap();
    fs::rename(chez_a.join("manifeste.36e"), chez_a.join("manifeste-PC-A.36e")).unwrap();
    for fichier in ["manifeste.36e", "elements/c.36e"] {
        fs::copy(chez_b.join(fichier), chez_a.join(fichier)).unwrap();
    }
    b.operations().renommer("n1", "Titre de B").unwrap();

    let appareil = registre::identifiant_appareil(&b.magasin).unwrap();
    let mut distant = DistantDossier::new(&dossier, &appareil, "B", &mut b.cache);
    let analyse = synchro::analyser(&b.magasin, &b.source, &mut distant).unwrap();
    let choix = synchro::Choix::GarderPc;
    let rapport =
        synchro::resoudre_conflit(&b.magasin, &b.trousseau, &analyse, "n1", choix, &mut distant, 1).unwrap();
    assert!(rapport.refuses.is_empty(), "{:?}", rapport.refuses);
    let entree = b.operations().lister_corbeille().unwrap().remove(0);
    let revenus = b.operations().restaurer(&entree.id_entree).unwrap();
    let id = revenus.into_iter().find(|id| b.item(id).est_note()).unwrap();
    let porteur = b.item(&id).lock_owner_id.unwrap();
    b.operations().ouvrir(&porteur, MDP).unwrap();
    let blocs = b.trousseau.blocs_de(&b.item(&id)).unwrap();
    assert_eq!(blocs[0].text, "modifiée par A");
}

fn dossier_d() -> Item {
    Item {
        id: "d".into(),
        genre: ItemType::Folder,
        title: "Dossier inventé".into(),
        ..Item::default()
    }
}

fn dans_d(id: &str, texte: &str) -> Item {
    Item {
        parent_id: Some("d".into()),
        ..note(id, texte)
    }
}

/// Deux PC à jour : un dossier, deux notes dedans, et de quoi ne pas faire une suppression massive.
fn deux_pc_avec_un_dossier(dossier: &DossierSync) -> (Pc, Pc) {
    let (mut a, mut b) = deux_pc_a_jour(dossier);
    a.poser((10..20).map(|n| note(&format!("n{n}"), "texte")).collect());
    a.poser(vec![dossier_d(), dans_d("n1", "texte"), dans_d("n2", "texte")]);
    a.synchroniser(dossier);
    b.synchroniser(dossier);
    (a, b)
}

/// Tranche ces conflits l'un après l'autre, sans nouvelle analyse, comme la fenêtre de l'application.
fn trancher(
    pc: &mut Pc,
    dossier: &DossierSync,
    pendant: impl FnOnce(),
    choix: &[(&str, Choix)],
) -> Vec<Rapport> {
    let appareil = registre::identifiant_appareil(&pc.magasin).unwrap();
    let mut distant = DistantDossier::new(dossier, &appareil, "PC", &mut pc.cache);
    let analyse = synchro::analyser(&pc.magasin, &pc.source, &mut distant).unwrap();
    pendant();
    let mut trancher = |(id, choix): &(&str, Choix)| {
        let (magasin, trousseau) = (&pc.magasin, &pc.trousseau);
        synchro::resoudre_conflit(magasin, trousseau, &analyse, id, choix.clone(), &mut distant, 1).unwrap()
    };
    choix.iter().map(&mut trancher).collect()
}

/// Dossier supprimé par l'autre PC, deux de ses notes modifiées et gardées ici : la première ramène le
/// dossier, la seconde ne le renvoie pas.
#[test]
fn deux_notes_gardees_d_un_dossier_supprime_par_l_autre_pc() {
    let (_racine, dossier) = partage();
    let (mut a, mut b) = deux_pc_avec_un_dossier(&dossier);
    supprimer(&b, "d");
    b.synchroniser(&dossier);
    a.poser(vec![dans_d("n1", "gardée 1"), dans_d("n2", "gardée 2")]);
    let choix = [("n1", Choix::GarderPc), ("n2", Choix::GarderPc)];
    for rapport in trancher(&mut a, &dossier, || (), &choix) {
        assert!(rapport.refuses.is_empty(), "{:?}", rapport.refuses);
    }
    let choix = [("n1", Choix::GarderDistant), ("n2", Choix::GarderDistant)];
    trancher(&mut b, &dossier, || (), &choix);
    for _ in 0..2 {
        a.synchroniser(&dossier);
        b.synchroniser(&dossier);
    }
    assert_eq!((b.ids(), b.texte("n2").as_deref()), (a.ids(), Some("gardée 2")));
    assert!(b.ids().contains(&"d".to_owned()));
}

/// « Garder les deux » à moitié refusé : la copie est partie, son dossier non. Un autre choix réussit
/// ensuite. La copie, modifiée ici, n'est pas « créée des deux côtés ».
#[test]
fn copie_partie_d_un_choix_refuse_reconnue_ensuite() {
    let (_racine, dossier) = partage();
    let (mut a, mut b) = deux_pc_avec_un_dossier(&dossier);
    b.poser(vec![note("n1", "sortie par B"), note("n2", "sortie par B")]);
    supprimer(&b, "d");
    b.synchroniser(&dossier);
    a.poser(vec![dans_d("n1", "la nôtre"), dans_d("n2", "la nôtre")]);
    let remettre = || {
        let remis = Item {
            title: "Remis par B".into(),
            ..dossier_d()
        };
        b.poser(vec![remis]);
        b.synchroniser(&dossier);
    };
    let choix = [("n1", Choix::GarderLesDeux), ("n2", Choix::GarderDistant)];
    let rapports = trancher(&mut a, &dossier, remettre, &choix);
    assert!(rapports[0].refuses.contains_key("d") && rapports[1].registre_mis_a_jour);

    let copie = a.ids().into_iter().find(|id| id.len() > 2).unwrap();
    assert!(dossier.lire_element(&copie).unwrap().is_some());
    a.operations().renommer(&copie, "Renommée ici").unwrap();
    let appareil = registre::identifiant_appareil(&a.magasin).unwrap();
    let mut distant = DistantDossier::new(&dossier, &appareil, "A", &mut a.cache);
    let analyse = synchro::analyser(&a.magasin, &a.source, &mut distant).unwrap();
    assert_eq!(analyse.plan.action(&copie), Action::CopierVersDistant);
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

/// Notes et dossier réunis à leurs doubles du téléphone : le dossier partagé et l'autre PC changent
/// leurs identifiants sans demander de confirmer des suppressions, qui n'en sont pas.
#[test]
fn reunions_portees_au_dossier_partage_sans_confirmation() {
    let (_racine, dossier) = partage();
    let (mut a, mut b) = (Pc::nouveau(), Pc::nouveau());
    let rangement = Item {
        genre: ItemType::Folder,
        blocks: Vec::new(),
        title: "Rangement".into(),
        ..note("d", "")
    };
    let mut items: Vec<Item> = (0..6)
        .map(|n| Item {
            title: format!("Note {n}"),
            parent_id: (n % 2 == 0).then(|| "d".to_owned()),
            ..note(&format!("a{n}"), &format!("texte {n}"))
        })
        .collect();
    items.insert(0, rangement);
    a.poser(items);
    a.synchroniser(&dossier);
    b.synchroniser(&dossier);
    let base = a.magasin.lire().unwrap();
    let reunions: Vec<Reunion> = ["d", "a0", "a1", "a2", "a3"]
        .iter()
        .map(|id| {
            let ici = base.iter().find(|i| i.id == *id).unwrap();
            Reunion {
                ici: ici.id.clone(),
                empreinte: empreinte(ici),
                la_bas: Item {
                    id: format!("tel-{id}"),
                    parent_id: ici.parent_id.as_ref().map(|p| format!("tel-{p}")),
                    ..ici.clone()
                },
            }
        })
        .collect();
    drop(base);
    let operations = Operations::new(&a.magasin, &a.trousseau);
    assert_eq!(operations.reunir(&reunions).unwrap().len(), 5);
    for pc in [&mut a, &mut b] {
        let rapport = pc.synchroniser(&dossier);
        assert_eq!(rapport.suppressions_retenues, None);
        assert!(
            rapport.refuses.is_empty() && rapport.registre_mis_a_jour,
            "{rapport:?}"
        );
    }
    assert_eq!(b.ids(), a.ids());
    assert_eq!(b.magasin.lire().unwrap().len(), 7);
}

/// Le même nombre de vraies suppressions demande toujours une confirmation.
#[test]
fn vraies_suppressions_a_cote_d_une_reunion_toujours_a_confirmer() {
    let (_racine, dossier) = partage();
    let mut a = Pc::nouveau();
    a.poser(
        (0..6)
            .map(|n| Item {
                title: format!("Note {n}"),
                ..note(&format!("a{n}"), "x")
            })
            .collect(),
    );
    a.synchroniser(&dossier);
    let operations = Operations::new(&a.magasin, &a.trousseau);
    for n in 0..3 {
        operations
            .supprimer(&format!("a{n}"), Origine::Application)
            .unwrap();
    }
    let ici = a
        .magasin
        .lire()
        .unwrap()
        .iter()
        .find(|i| i.id == "a3")
        .cloned()
        .unwrap();
    let reunion = Reunion {
        ici: "a3".into(),
        empreinte: empreinte(&ici),
        la_bas: Item {
            id: "tel".into(),
            ..ici
        },
    };
    operations.reunir(&[reunion]).unwrap();
    let retenues = a.synchroniser(&dossier).suppressions_retenues.unwrap();
    assert_eq!(retenues.distantes, ["a0", "a1", "a2"]);
}

/// Dossier protégé ici, et la synchro s'arrête avant de noter l'accord ; son mot de passe est
/// ensuite retiré. Le partage garde la version protégée que ce PC y a mise : il la reconnaît. Prise
/// pour celle d'un autre, elle ferait refuser le dossier pour toujours, sur les deux PC, alors que
/// son mot de passe n'est plus nulle part où le retirer.
#[test]
fn mot_de_passe_retire_apres_une_synchro_coupee_rien_de_bloque() {
    for ecritures in [0, 1] {
        let (_racine, dossier) = partage();
        let (mut a, mut b) = deux_pc_avec_coffre(&dossier);
        a.ouvrir(MDP);
        a.operations().retirer_protection("c").unwrap();
        a.synchroniser(&dossier);
        b.synchroniser(&dossier);
        assert_eq!(b.texte("n1").as_deref(), Some("accord"));

        a.operations().proteger("c", MDP, false).unwrap();
        let appareil = registre::identifiant_appareil(&a.magasin).unwrap();
        let mut cache = CacheDossier::default();
        let mut distant = DistantDossier::new(&dossier, &appareil, "A", &mut cache);
        distant.interrompre_apres = Some(ecritures);
        let coupee = synchro::synchroniser(&a.magasin, &a.trousseau, &a.source, &mut distant, true, 5);
        assert!(matches!(coupee, Err(ErreurSynchro::Interrompue)));
        a.ouvrir(MDP);
        a.operations().retirer_protection("c").unwrap();
        a.poser(vec![Item {
            parent_id: Some("c".into()),
            ..note("n1", "écrit après la coupure")
        }]);

        for pc in [&mut a, &mut b] {
            let rapport = pc.synchroniser(&dossier);
            assert!(rapport.refuses.is_empty(), "{ecritures} : {:?}", rapport.refuses);
            assert_eq!(rapport.compteurs.conflits, 0, "{ecritures}");
        }
        assert_eq!(b.item("c").lock, None);
        assert_eq!(b.texte("n1").as_deref(), Some("écrit après la coupure"));
    }
}
