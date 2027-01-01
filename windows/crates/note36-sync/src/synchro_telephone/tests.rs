//! Synchronisation avec le téléphone (FR-083), de bout en bout contre un faux téléphone : un
//! faux pont local qui tient des éléments, des avis et des images comme `SyncApi.kt`, et vérifie
//! les empreintes attendues (409 élément par élément). Données inventées.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};

use note36_core::chiffrement::Cle;
use note36_core::corbeille::Origine;
use note36_core::empreinte::empreinte;
use note36_core::magasin::{Emplacement, ErreurMagasin};
use note36_core::modele::{Block, ItemType, LockInfo};
use note36_core::operations::Operations;
use note36_core::trousseau::encoder_blocs;

mod boucles;
mod coffres;
mod doublons;
mod images;
mod longues_suites;
mod regle_android;

use super::*;
use crate::decision::Action;
use crate::pont::AdressePont;
use crate::pont::faux_pont::{FauxPont, ReponseBrute, RequeteRecue};
use crate::registre::{Source, TYPE_TELEPHONE, ajouter_source, lire_registre};
use crate::synchro::{Choix, empreinte_liste, resoudre_conflit, versions_du_conflit};

const JETON: &str = "jeton-telephone-de-test";

/// État du faux téléphone.
#[derive(Default)]
struct Telephone {
    items: BTreeMap<String, Item>,
    avis: Vec<String>,
    images: BTreeMap<String, String>,
    /// Téléphone d'avant la 1.28 : ne dit pas quelles images lui manquent.
    tait_ses_images: bool,
    /// Modifié « par l'utilisateur du téléphone » juste avant le prochain `appliquer`.
    modifier_avant_appliquer: Option<Item>,
    /// Annonce un élément de plus que la liste (liste tronquée, D-032).
    tronquer: bool,
    /// Version où un verrou peut changer sans les sous-dossiers (`regle_android`).
    a_jour: bool,
    appliques: usize,
    /// Identifiant annoncé par `/api/sync/etat` (« telephone-test » par défaut).
    appareil: Option<String>,
    /// Plafond du corps de `/api/sync/appliquer` (413 au-delà), comme `CORPS_MAX_SYNC`.
    corps_max: Option<usize>,
    /// Liaison coupée (une fois) quand ce nombre d'envois a été exécuté.
    coupe_apres: Option<usize>,
    /// Plafond de chaque liste (400 au-delà), comme `SyncApi.LISTE_MAX`.
    liste_max: Option<usize>,
    /// Ordre des suppressions reçues.
    suppressions_recues: Vec<String>,
    /// Appelé (une fois) quand une image est demandée : une saisie sur le PC pendant le
    /// téléchargement.
    pendant_image: Option<Box<dyn FnOnce() + Send>>,
}

impl Telephone {
    fn repondre(&mut self, requete: &RequeteRecue) -> ReponseBrute {
        if requete.en_tete("X-36-Jeton") != Some(JETON) {
            return ReponseBrute::erreur(401, "Jeton absent ou invalide");
        }
        match (requete.methode.as_str(), requete.chemin.as_str()) {
            ("GET", "/api/sync/etat") => {
                let empreintes: BTreeMap<String, String> = self
                    .items
                    .iter()
                    .map(|(id, i)| (id.clone(), empreinte(i)))
                    .collect();
                let elements: Vec<Value> = empreintes
                    .iter()
                    .map(|(id, e)| json!({"id": id, "empreinte": e, "modifie": 1}))
                    .collect();
                let avis: Vec<Value> = self
                    .avis
                    .iter()
                    .map(|id| json!({"id": id, "supprimeLe": 5, "origine": "telephone"}))
                    .collect();
                let absentes: BTreeSet<String> = (self.items.values())
                    .flat_map(synchro::images_de)
                    .filter(|image| !self.images.contains_key(image))
                    .collect();
                let mut etat = json!({
                        "api": 1, "appareil": self.appareil.as_deref().unwrap_or("telephone-test"), "version": "1.26",
                        "nombre": empreintes.len() + usize::from(self.tronquer),
                        "empreinteListe": empreinte_liste(&empreintes),
                        "elements": elements, "suppressions": avis,
                });
                if !self.tait_ses_images {
                    etat["imagesAbsentes"] = json!(absentes);
                }
                ReponseBrute::json(200, &etat)
            }
            ("POST", "/api/sync/lire") => {
                let ids: Vec<String> =
                    serde_json::from_value(requete.json()["ids"].clone()).unwrap_or_default();
                let elements: Vec<&Item> = ids.iter().filter_map(|id| self.items.get(id)).collect();
                let absents: Vec<&String> = ids.iter().filter(|id| !self.items.contains_key(*id)).collect();
                ReponseBrute::json(200, &json!({"elements": elements, "absents": absents}))
            }
            ("GET", chemin) if chemin.starts_with("/api/sync/image?id=") => {
                if let Some(crochet) = self.pendant_image.take() {
                    crochet();
                }
                match self.images.get(chemin.trim_start_matches("/api/sync/image?id=")) {
                    Some(contenu) => ReponseBrute::octets(200, "text/plain", contenu.as_bytes()),
                    None => ReponseBrute::erreur(404, "Image absente"),
                }
            }
            ("POST", "/api/sync/appliquer") => {
                if self.corps_max.is_some_and(|max| requete.corps.len() > max) {
                    return ReponseBrute::erreur(413, "Corps trop volumineux");
                }
                let longueur = |cle: &str| {
                    let valeur = &requete.json()[cle];
                    valeur
                        .as_array()
                        .map(Vec::len)
                        .or_else(|| valeur.as_object().map(|o| o.len()))
                        .unwrap_or(0)
                };
                if let Some(max) = self.liste_max
                    && ["ecrire", "supprimer", "images"]
                        .iter()
                        .any(|c| longueur(c) > max)
                {
                    return ReponseBrute::erreur(400, "Liste trop longue");
                }
                if self.coupe_apres == Some(self.appliques) {
                    self.coupe_apres = None;
                    return ReponseBrute(Vec::new());
                }
                self.appliques += 1;
                if let Some(item) = self.modifier_avant_appliquer.take() {
                    self.items.insert(item.id.clone(), item);
                }
                let corps = requete.json();
                let ecrire: Vec<(Item, Option<String>)> = (corps["ecrire"].as_array().into_iter().flatten())
                    .map(|e| {
                        let item = serde_json::from_value(e["item"].clone()).unwrap();
                        (item, e["empreinteAttendue"].as_str().map(str::to_owned))
                    })
                    .collect();
                let supprimer: Vec<(String, String)> = (corps["supprimer"].as_array().into_iter().flatten())
                    .map(|s| {
                        let texte = |cle: &str| s[cle].as_str().unwrap_or_default().to_owned();
                        (texte("id"), texte("empreinteAttendue"))
                    })
                    .collect();
                self.suppressions_recues
                    .extend(supprimer.iter().map(|(id, _)| id.clone()));
                let (items, statuts) = regle_android::calculer(&self.items, &ecrire, &supprimer, self.a_jour);
                // Une image que plus aucune note ne cite est effacée (`SyncApi.nettoyerImages`).
                let citees = |items: &BTreeMap<String, Item>| -> BTreeSet<String> {
                    items.values().flat_map(synchro::images_de).collect()
                };
                let avant = citees(&self.items);
                self.items = items;
                // Un élément revenu n'est plus supprimé ; un élément retiré ici laisse un avis.
                self.avis.retain(|id| !self.items.contains_key(id));
                for (id, _) in &supprimer {
                    if !self.items.contains_key(id) && !self.avis.contains(id) {
                        self.avis.push(id.clone());
                    }
                }
                let apres = citees(&self.items);
                self.images
                    .retain(|id, _| apres.contains(id) || !avant.contains(id));
                let resultat = |id: &String| {
                    let (statut, raison) = &statuts[id];
                    let empreinte = self.items.get(id).map(empreinte);
                    match statut {
                        200 => json!({"id": id, "statut": 200, "empreinte": empreinte}),
                        _ => json!({"id": id, "statut": statut, "erreur": raison}),
                    }
                };
                let ecrits: Vec<Value> = ecrire.iter().map(|(i, _)| resultat(&i.id)).collect();
                let supprimes: Vec<Value> = supprimer.iter().map(|(id, _)| resultat(id)).collect();
                let mut images = Vec::new();
                if let Some(carte) = corps["images"].as_object() {
                    for (id, contenu) in carte {
                        let citee = (ecrire.iter())
                            .any(|(i, _)| statuts[&i.id].0 == 200 && synchro::images_de(i).contains(id));
                        if !citee {
                            let raison = "Image citée par aucun élément écrit";
                            images.push(json!({"id": id, "statut": 409, "erreur": raison}));
                            continue;
                        }
                        self.images
                            .insert(id.clone(), contenu.as_str().unwrap_or_default().to_owned());
                        images.push(json!({"id": id, "statut": 200}));
                    }
                }
                ReponseBrute::json(
                    200,
                    &json!({"ecrits": ecrits, "supprimes": supprimes, "images": images}),
                )
            }
            _ => ReponseBrute::erreur(404, "Adresse inconnue"),
        }
    }
}

struct Banc {
    _donnees: Dossier,
    magasin: Magasin,
    trousseau: Trousseau,
    source: String,
    telephone: Arc<Mutex<Telephone>>,
    _pont: FauxPont,
    client: ClientPont,
}

struct Dossier(PathBuf);

impl Drop for Dossier {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

impl Banc {
    fn nouveau() -> Self {
        let chemin = std::env::temp_dir().join(format!("note36-tel-{}", note36_core::modele::nouvel_id()));
        fs::create_dir_all(&chemin).unwrap();
        let (magasin, _) = Magasin::ouvrir(Emplacement::dans(&chemin)).unwrap();
        let source = Source::nouvelle(TYPE_TELEPHONE, "Téléphone");
        ajouter_source(&magasin, source.clone()).unwrap();
        let telephone = Arc::new(Mutex::new(Telephone::default()));
        let partage = Arc::clone(&telephone);
        let pont = FauxPont::lancer(move |requete| partage.lock().unwrap().repondre(requete));
        let adresse = AdressePont::analyser(&format!("127.0.0.1:{}", pont.port)).unwrap();
        Self {
            _donnees: Dossier(chemin),
            magasin,
            trousseau: Trousseau::nouveau(),
            source: source.id,
            telephone,
            _pont: pont,
            client: ClientPont::avec_jeton(adresse, JETON),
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

    fn local(&self, id: &str) -> Item {
        self.magasin
            .lire()
            .unwrap()
            .iter()
            .find(|i| i.id == id)
            .cloned()
            .unwrap()
    }

    fn tel(&self) -> std::sync::MutexGuard<'_, Telephone> {
        self.telephone.lock().unwrap()
    }

    fn synchroniser(&self) -> (Analyse, Rapport) {
        synchroniser_telephone(
            &self.magasin,
            &self.trousseau,
            &self.source,
            &self.client,
            true,
            1_000,
        )
        .unwrap()
    }
}

fn note(id: &str, texte: &str) -> Item {
    Item {
        id: id.into(),
        title: format!("Note {id}"),
        blocks: vec![Block {
            id: "b1".into(),
            text: texte.into(),
            ..Block::default()
        }],
        ..Item::default()
    }
}

fn textes(item: &Item) -> Vec<String> {
    item.blocks.iter().map(|b| b.text.clone()).collect()
}

#[test]
fn copies_dans_les_deux_sens_avec_images_puis_plus_rien_a_faire() {
    let banc = Banc::nouveau();
    let dossier_donnees = banc.magasin.emplacement().racine().to_path_buf();
    note36_core::images::reposer_chiffre(&dossier_donnees, "img-pc", "SW1hZ2VQQw==").unwrap();
    banc.poser(vec![
        Item {
            image_ids: vec!["img-pc".into()],
            ..note("pc-1", "du PC")
        },
        note("pc-2", "du PC aussi"),
    ]);
    {
        let mut tel = banc.tel();
        tel.items.insert(
            "tel-1".into(),
            Item {
                image_ids: vec!["img-tel".into()],
                ..note("tel-1", "du téléphone")
            },
        );
        tel.images.insert("img-tel".into(), "SW1hZ2VUZWw=".into());
    }

    let (analyse, rapport) = banc.synchroniser();
    assert_eq!(analyse.plan.compteurs().vers_pc, 1);
    assert_eq!(analyse.plan.compteurs().vers_source, 2);
    assert!(rapport.refuses.is_empty() && rapport.registre_mis_a_jour);
    assert_eq!(banc.ids(), ["pc-1", "pc-2", "tel-1"]);
    assert_eq!(
        note36_core::images::lire_chiffre(&dossier_donnees, "img-tel")
            .unwrap()
            .as_deref(),
        Some("SW1hZ2VUZWw=")
    );
    {
        let tel = banc.tel();
        assert_eq!(tel.items.keys().collect::<Vec<_>>(), ["pc-1", "pc-2", "tel-1"]);
        assert_eq!(tel.images.get("img-pc").map(String::as_str), Some("SW1hZ2VQQw=="));
        assert_eq!(tel.appliques, 1);
    }
    assert_eq!(
        lire_registre(&banc.magasin, &banc.source).unwrap().elements.len(),
        3
    );

    // Rien n'a changé : aucune lecture d'élément, aucun envoi.
    let (analyse, rapport) = banc.synchroniser();
    assert_eq!(analyse.plan.compteurs(), Default::default());
    assert!(analyse.distants.is_empty());
    assert!(rapport.appliques.is_empty());
    assert_eq!(banc.tel().appliques, 1);
}

#[test]
fn suppressions_propagees_dans_les_deux_sens() {
    let banc = Banc::nouveau();
    banc.poser((1..=6).map(|n| note(&format!("n{n}"), "texte")).collect());
    banc.synchroniser();

    // Le téléphone supprime n1 ; le PC supprime n2.
    {
        let mut tel = banc.tel();
        tel.items.remove("n1");
        tel.avis.push("n1".into());
    }
    Operations::new(&banc.magasin, &banc.trousseau)
        .supprimer("n2", Origine::Application)
        .unwrap();
    let (_, rapport) = banc.synchroniser();
    assert_eq!(rapport.compteurs.supprimees, 2);
    assert!(
        rapport.suppressions_retenues.is_none(),
        "2 sur 6 : sous le seuil des deux côtés"
    );
    assert_eq!(banc.ids(), ["n3", "n4", "n5", "n6"]);
    assert!(!banc.tel().items.contains_key("n2"));
    // n1 est dans la corbeille du PC, avec un avis d'origine synchro.
    let avis = note36_core::suppressions::lire(&banc.magasin).unwrap();
    assert!(
        avis.iter()
            .any(|a| a.id == "n1" && a.origine == note36_core::suppressions::ORIGINE_SYNCHRO)
    );
}

#[test]
fn conflit_signale_puis_fusionne() {
    let banc = Banc::nouveau();
    banc.poser(vec![note("n1", "commun")]);
    banc.synchroniser();
    let accord_avant = lire_registre(&banc.magasin, &banc.source).unwrap().elements["n1"].clone();

    banc.poser(vec![Item {
        title: "Titre du PC".into(),
        ..note("n1", "commun")
    }]);
    banc.tel()
        .items
        .insert("n1".into(), note("n1", "changé sur le téléphone"));
    let (analyse, rapport) = banc.synchroniser();
    assert!(matches!(analyse.plan.action("n1"), Action::Conflit(_)));
    assert!(rapport.en_attente.contains("n1"));
    assert_eq!(textes(&banc.local("n1")), ["commun"], "rien d'écrit sur le PC");
    assert_eq!(
        lire_registre(&banc.magasin, &banc.source).unwrap().elements["n1"],
        accord_avant,
        "l'ancien accord reste la base de la fusion"
    );

    let Action::Conflit(type_conflit) = analyse.plan.action("n1") else {
        unreachable!()
    };
    let fusion = versions_du_conflit(
        &banc.trousseau,
        type_conflit,
        None,
        &banc.local("n1"),
        &analyse.distants["n1"],
    )
    .unwrap()
    .fusionner(&[]);
    let mut distant = DistantTelephone::new(&banc.client);
    let rapport = resoudre_conflit(
        &banc.magasin,
        &banc.trousseau,
        &analyse,
        "n1",
        Choix::Fusion {
            titre: "Titre du PC".into(),
            blocs: fusion.blocs,
        },
        &mut distant,
        2_000,
    )
    .unwrap();
    assert!(rapport.registre_mis_a_jour);
    let local = banc.local("n1");
    assert_eq!(local.title, "Titre du PC");
    assert_eq!(empreinte(&local), empreinte(&banc.tel().items["n1"]));
    assert_eq!(banc.synchroniser().0.plan.compteurs(), Default::default());
}

#[test]
fn refus_409_registre_inchange_et_nouvelle_analyse() {
    let banc = Banc::nouveau();
    banc.poser(vec![note("n1", "un"), note("n2", "deux")]);
    banc.synchroniser();
    let accords_avant = lire_registre(&banc.magasin, &banc.source).unwrap().elements;

    banc.poser(vec![
        note("n1", "un modifié sur le PC"),
        note("n2", "deux modifié sur le PC"),
    ]);
    // Entre l'analyse et l'envoi, l'utilisateur du téléphone modifie n1.
    banc.tel().modifier_avant_appliquer = Some(note("n1", "modifié sur le téléphone"));
    let (_, rapport) = banc.synchroniser();
    assert!(rapport.refuses.contains_key("n1"));
    assert!(!rapport.registre_mis_a_jour);
    assert_eq!(
        lire_registre(&banc.magasin, &banc.source).unwrap().elements,
        accords_avant
    );
    assert_eq!(
        textes(&banc.local("n1")),
        ["un modifié sur le PC"],
        "rien d'écrit sur le PC pour n1"
    );
    assert_eq!(textes(&banc.tel().items["n2"]), ["deux modifié sur le PC"]);

    // La nouvelle analyse voit le conflit sur n1 ; n2, déjà identique, s'accorde sans rien réécrire.
    let (analyse, rapport) = banc.synchroniser();
    assert!(matches!(analyse.plan.action("n1"), Action::Conflit(_)));
    assert_eq!(analyse.plan.action("n2"), Action::Rien);
    assert!(rapport.registre_mis_a_jour);
}

#[test]
fn liste_tronquee_ou_non_declaree_arrete_sans_rien_faire() {
    let banc = Banc::nouveau();
    banc.poser((1..=3).map(|n| note(&format!("n{n}"), "texte")).collect());
    banc.synchroniser();
    banc.tel().items.remove("n1");
    banc.tel().tronquer = true;
    let erreur = synchroniser_telephone(
        &banc.magasin,
        &banc.trousseau,
        &banc.source,
        &banc.client,
        true,
        2,
    );
    assert!(
        matches!(erreur, Err(ErreurSynchro::ListeIncomplete(_))),
        "{erreur:?}"
    );
    assert_eq!(banc.ids(), ["n1", "n2", "n3"]);
}

#[test]
fn jeton_expire_remonte_tel_quel() {
    let banc = Banc::nouveau();
    let client = ClientPont::avec_jeton(banc.client.adresse().clone(), "autre-jeton");
    let erreur = synchroniser_telephone(&banc.magasin, &banc.trousseau, &banc.source, &client, true, 2);
    assert!(matches!(
        erreur,
        Err(ErreurSynchro::Pont(crate::pont::ErreurPont::JetonExpire))
    ));
}

/// Coffre commun aux deux côtés, note protégée chiffrée avec la même clé.
fn coffre(cle: &Cle) -> (Item, Item) {
    use note36_core::chiffrement::{JETON_CONTROLE, chiffrer_texte};
    let controle = chiffrer_texte(cle, JETON_CONTROLE).unwrap();
    let verrou: LockInfo = serde_json::from_value(json!({"salt": "c2Vs", "check": controle})).unwrap();
    let coffre = Item {
        id: "coffre".into(),
        genre: ItemType::Folder,
        title: "Coffre".into(),
        lock: Some(verrou),
        lock_owner_id: Some("coffre".into()),
        ..Item::default()
    };
    let secrete = Item {
        id: "secrete".into(),
        parent_id: Some("coffre".into()),
        title: "Secrète".into(),
        lock_owner_id: Some("coffre".into()),
        encrypted: Some(encoder_blocs(cle, &note("x", "secret commun").blocks).unwrap()),
        ..Item::default()
    };
    (coffre, secrete)
}

#[test]
fn notes_protegees_copiees_chiffrees_et_fusion_seulement_coffre_ouvert() {
    let banc = Banc::nouveau();
    let cle = Cle::aleatoire();
    let (coffre, secrete) = coffre(&cle);
    {
        let mut tel = banc.tel();
        tel.items.insert(coffre.id.clone(), coffre.clone());
        tel.items.insert(secrete.id.clone(), secrete.clone());
    }
    // Coffre fermé sur le PC : la note arrive chiffrée, telle quelle.
    banc.synchroniser();
    let copiee = banc.local("secrete");
    assert!(copiee.blocks.is_empty());
    assert_eq!(copiee.encrypted, secrete.encrypted);

    // Conflit : les deux côtés modifient la note protégée.
    banc.trousseau.ouvrir("coffre", cle.clone());
    let pc = banc
        .trousseau
        .preparer_ecriture(&copiee, note("x", "version du PC").blocks)
        .unwrap();
    banc.poser(vec![pc]);
    let tel_version = Item {
        encrypted: Some(encoder_blocs(&cle, &note("x", "version du téléphone").blocks).unwrap()),
        ..secrete.clone()
    };
    banc.tel().items.insert("secrete".into(), tel_version);
    let (analyse, _) = banc.synchroniser();
    let Action::Conflit(type_conflit) = analyse.plan.action("secrete") else {
        panic!("conflit attendu")
    };
    let local = banc.local("secrete");
    let distante = &analyse.distants["secrete"];
    assert!(distante.blocks.is_empty(), "lue chiffrée");

    // Coffre fermé : aucune comparaison possible.
    banc.trousseau.fermer("coffre");
    assert!(versions_du_conflit(&banc.trousseau, type_conflit, None, &local, distante).is_none());
    // Coffre ouvert : comparaison sur le contenu déchiffré, résultat rechiffré avec la même clé.
    banc.trousseau.ouvrir("coffre", cle.clone());
    let fusion = versions_du_conflit(&banc.trousseau, type_conflit, None, &local, distante)
        .unwrap()
        .fusionner(&[]);
    let mut blocs = fusion.blocs.clone();
    blocs[0].text = "version fusionnée".into();
    let mut distant = DistantTelephone::new(&banc.client);
    let rapport = resoudre_conflit(
        &banc.magasin,
        &banc.trousseau,
        &analyse,
        "secrete",
        Choix::Fusion {
            titre: "Secrète".into(),
            blocs,
        },
        &mut distant,
        3_000,
    )
    .unwrap();
    assert!(rapport.refuses.is_empty(), "{rapport:?}");
    let envoyee = banc.tel().items["secrete"].clone();
    assert!(envoyee.blocks.is_empty(), "partie chiffrée");
    let relu = note36_core::trousseau::Trousseau::nouveau();
    relu.ouvrir("coffre", cle);
    assert_eq!(
        textes(&Item {
            blocks: relu.blocs_de(&envoyee).unwrap(),
            ..envoyee
        }),
        ["version fusionnée"]
    );
}

#[test]
fn choisir_une_version_sans_comparer() {
    let banc = Banc::nouveau();
    banc.poser(vec![note("n1", "commun")]);
    banc.synchroniser();
    banc.poser(vec![note("n1", "PC")]);
    banc.tel().items.insert("n1".into(), note("n1", "téléphone"));
    let (analyse, _) = banc.synchroniser();
    let mut distant = DistantTelephone::new(&banc.client);
    resoudre_conflit(
        &banc.magasin,
        &banc.trousseau,
        &analyse,
        "n1",
        Choix::GarderDistant,
        &mut distant,
        4,
    )
    .unwrap();
    assert_eq!(textes(&banc.local("n1")), ["téléphone"]);
    assert_eq!(
        banc.tel().appliques,
        1,
        "rien à renvoyer : la version du téléphone y est déjà"
    );
    assert!(matches!(
        resoudre_conflit(
            &banc.magasin,
            &banc.trousseau,
            &analyse,
            "absent",
            Choix::GarderPc,
            &mut distant,
            5
        ),
        Err(ErreurSynchro::PasUnConflit(_))
    ));
}

#[test]
fn garder_les_deux_cree_une_copie_pc_des_deux_cotes() {
    let banc = Banc::nouveau();
    banc.poser(vec![note("n1", "commun")]);
    banc.synchroniser();
    banc.poser(vec![note("n1", "version PC")]);
    banc.tel()
        .items
        .insert("n1".into(), note("n1", "version téléphone"));
    let (analyse, _) = banc.synchroniser();
    let mut distant = DistantTelephone::new(&banc.client);
    let rapport = resoudre_conflit(
        &banc.magasin,
        &banc.trousseau,
        &analyse,
        "n1",
        Choix::GarderLesDeux,
        &mut distant,
        6,
    )
    .unwrap();
    assert!(rapport.registre_mis_a_jour);
    assert_eq!(textes(&banc.local("n1")), ["version téléphone"]);
    let copie = banc
        .magasin
        .lire()
        .unwrap()
        .iter()
        .find(|i| i.title == "Note n1 (PC)")
        .cloned()
        .expect("copie du PC");
    assert_eq!(textes(&copie), ["version PC"]);
    assert_eq!(empreinte(&banc.tel().items[&copie.id]), empreinte(&copie));
    assert_eq!(banc.synchroniser().0.plan.compteurs(), Default::default());
}

// ------------------------------------------------------------------ D-037

/// Analyse puis applique (tout accepté, suppressions confirmées) avec un téléphone aux
/// plafonds réglés.
fn appliquer_avec(banc: &Banc, entrees_max: usize, corps_max: usize) -> (Analyse, Rapport) {
    let mut distant = DistantTelephone::new(&banc.client);
    distant.entrees_max = entrees_max;
    distant.corps_max = corps_max;
    let analyse = crate::synchro::analyser(&banc.magasin, &banc.source, &mut distant).unwrap();
    let acceptes = analyse
        .plan
        .automatiques(true)
        .into_iter()
        .map(str::to_owned)
        .collect();
    let rapport = crate::synchro::appliquer(
        &banc.magasin,
        &banc.trousseau,
        &analyse,
        &acceptes,
        true,
        &mut distant,
        3_000,
    )
    .unwrap();
    (analyse, rapport)
}

#[test]
fn envoi_decoupe_sous_les_deux_plafonds_et_element_trop_gros_refuse_seul() {
    let banc = Banc::nouveau();
    let dossier_donnees = banc.magasin.emplacement().racine().to_path_buf();
    let image = |n: usize, octets: usize| {
        let id = format!("img-{n}");
        note36_core::images::reposer_chiffre(&dossier_donnees, &id, &"A".repeat(octets)).unwrap();
        id
    };
    let mut notes: Vec<Item> = (0..7)
        .map(|n| Item {
            image_ids: vec![image(n, 1_500)],
            ..note(&format!("n{n}"), "avec image")
        })
        .collect();
    notes.push(Item {
        image_ids: vec![image(99, 20_000)],
        ..note("enorme", "photo énorme")
    });
    banc.poser(notes);
    {
        let mut tel = banc.tel();
        tel.corps_max = Some(6_000);
        tel.liste_max = Some(3);
    }
    let (_, rapport) = appliquer_avec(&banc, 3, 6_000);
    let tel = banc.tel();
    assert!(tel.appliques >= 3, "plusieurs requêtes : {}", tel.appliques);
    assert_eq!(tel.items.len(), 7, "tout est parti sauf l'élément trop gros");
    assert_eq!(tel.images.len(), 7);
    assert_eq!(rapport.refuses.len(), 1);
    assert!(
        rapport.refuses["enorme"].contains("trop volumineux"),
        "{:?}",
        rapport.refuses
    );
    drop(tel);
    // FR-112 : l'élément trop gros n'est pas parti ; l'accord des sept autres est enregistré, et
    // l'analyse suivante ne propose plus que lui.
    assert!(rapport.registre_mis_a_jour);
    let registre = lire_registre(&banc.magasin, &banc.source).unwrap();
    assert_eq!(registre.elements.len(), 7);
    assert!(!registre.elements.contains_key("enorme"));
    let (analyse, _) = appliquer_avec(&banc, 3, 6_000);
    let restants: Vec<&String> = analyse
        .plan
        .decisions
        .iter()
        .filter(|(_, d)| d.action != Action::Rien)
        .map(|(id, _)| id)
        .collect();
    assert_eq!(restants, ["enorme"]);
}

/// FR-112 : un refus trop volumineux mêlé à un 409 laisse le registre tel quel (le 409 dit que
/// l'autre côté a changé).
#[test]
fn trop_gros_et_409_ensemble_registre_inchange() {
    let banc = Banc::nouveau();
    banc.poser(vec![note("n1", "un")]);
    banc.synchroniser();
    let accords_avant = lire_registre(&banc.magasin, &banc.source).unwrap().elements;
    let dossier_donnees = banc.magasin.emplacement().racine().to_path_buf();
    note36_core::images::reposer_chiffre(&dossier_donnees, "img-enorme", &"A".repeat(20_000)).unwrap();
    banc.poser(vec![
        note("n1", "un modifié sur le PC"),
        Item {
            image_ids: vec!["img-enorme".into()],
            ..note("enorme", "photo énorme")
        },
    ]);
    banc.tel().modifier_avant_appliquer = Some(note("n1", "modifié sur le téléphone"));
    let (_, rapport) = appliquer_avec(&banc, 500, 6_000);
    assert!(rapport.refuses.contains_key("n1") && rapport.refuses.contains_key("enorme"));
    assert!(!rapport.registre_mis_a_jour);
    assert_eq!(
        lire_registre(&banc.magasin, &banc.source).unwrap().elements,
        accords_avant
    );
}

#[test]
fn suppressions_par_sous_arbres_enfants_avant_le_dossier() {
    let banc = Banc::nouveau();
    let dossier = Item {
        id: "d".into(),
        genre: ItemType::Folder,
        title: "Dossier".into(),
        ..Item::default()
    };
    let mut items = vec![dossier];
    items.extend((0..4).map(|n| Item {
        parent_id: Some("d".into()),
        ..note(&format!("e{n}"), "enfant")
    }));
    items.extend((0..3).map(|n| note(&format!("autre{n}"), "reste")));
    banc.poser(items);
    banc.synchroniser();
    Operations::new(&banc.magasin, &banc.trousseau)
        .supprimer("d", Origine::Application)
        .unwrap();
    banc.tel().liste_max = Some(2);
    let (_, rapport) = appliquer_avec(&banc, 2, CORPS_MAX);
    assert!(rapport.refuses.is_empty(), "{:?}", rapport.refuses);
    let tel = banc.tel();
    assert_eq!(tel.items.len(), 3);
    assert_eq!(
        tel.suppressions_recues.last().map(String::as_str),
        Some("d"),
        "le dossier en dernier"
    );
}

#[test]
fn telephone_reinstalle_registre_ignore_aucune_suppression() {
    let banc = Banc::nouveau();
    banc.poser((0..5).map(|n| note(&format!("n{n}"), "texte")).collect());
    banc.synchroniser();
    assert_eq!(
        lire_registre(&banc.magasin, &banc.source)
            .unwrap()
            .appareil
            .as_deref(),
        Some("telephone-test")
    );
    // Réinstallation : nouvel identifiant, base vide.
    {
        let mut tel = banc.tel();
        tel.items.clear();
        tel.appareil = Some("telephone-reinstalle".into());
    }
    let (analyse, rapport) = banc.synchroniser();
    assert!(analyse.appareil_change);
    assert_eq!(analyse.plan.compteurs().supprimees, 0);
    assert_eq!(banc.ids().len(), 5, "rien de supprimé sur le PC");
    assert_eq!(banc.tel().items.len(), 5, "tout recopié vers le téléphone");
    assert!(rapport.registre_mis_a_jour);
    let registre = lire_registre(&banc.magasin, &banc.source).unwrap();
    assert_eq!(registre.appareil.as_deref(), Some("telephone-reinstalle"));
    assert!(!banc.synchroniser().0.appareil_change);
}

#[test]
fn modifie_sur_le_pc_pendant_la_revue_jamais_ecrase() {
    let banc = Banc::nouveau();
    banc.poser(vec![
        note("n1", "commun"),
        note("n2", "commun"),
        note("n3", "commun"),
    ]);
    banc.synchroniser();
    {
        let mut tel = banc.tel();
        tel.items
            .insert("n1".into(), note("n1", "changé sur le téléphone"));
        tel.items.remove("n3");
        tel.avis.push("n3".into());
    }
    let mut distant = DistantTelephone::new(&banc.client);
    let analyse = crate::synchro::analyser(&banc.magasin, &banc.source, &mut distant).unwrap();
    assert_eq!(analyse.plan.action("n1"), Action::CopierVersLocal);
    assert_eq!(analyse.plan.action("n3"), Action::SupprimerLocal);
    // Pendant la revue : saisie dans n1, écriture IA dans n3.
    banc.poser(vec![
        note("n1", "saisie pendant la revue"),
        note("n3", "écrit par l'IA"),
    ]);
    let acceptes = analyse
        .plan
        .automatiques(true)
        .into_iter()
        .map(str::to_owned)
        .collect();
    let rapport = crate::synchro::appliquer(
        &banc.magasin,
        &banc.trousseau,
        &analyse,
        &acceptes,
        true,
        &mut distant,
        3_000,
    )
    .unwrap();
    assert_eq!(textes(&banc.local("n1")), ["saisie pendant la revue"]);
    assert_eq!(textes(&banc.local("n3")), ["écrit par l'IA"]);
    assert!(rapport.modifies_depuis_analyse.contains("n1") && rapport.modifies_depuis_analyse.contains("n3"));
    assert!(rapport.en_attente.contains("n1"));
    // L'analyse suivante les montre en conflit.
    let (analyse, _) = banc.synchroniser();
    assert!(matches!(analyse.plan.action("n1"), Action::Conflit(_)));
    assert!(matches!(analyse.plan.action("n3"), Action::Conflit(_)));
}

#[test]
fn conflit_tranche_sur_une_version_changee_depuis_l_analyse_rien_ecrit() {
    let banc = Banc::nouveau();
    banc.poser(vec![note("n1", "commun")]);
    banc.synchroniser();
    banc.poser(vec![note("n1", "du PC")]);
    banc.tel().items.insert("n1".into(), note("n1", "du téléphone"));
    let mut distant = DistantTelephone::new(&banc.client);
    let analyse = crate::synchro::analyser(&banc.magasin, &banc.source, &mut distant).unwrap();
    banc.poser(vec![note("n1", "encore changé sur le PC")]);
    let rapport = resoudre_conflit(
        &banc.magasin,
        &banc.trousseau,
        &analyse,
        "n1",
        Choix::GarderDistant,
        &mut distant,
        2_000,
    )
    .unwrap();
    assert!(rapport.modifies_depuis_analyse.contains("n1"));
    assert!(!rapport.registre_mis_a_jour);
    assert_eq!(textes(&banc.local("n1")), ["encore changé sur le PC"]);
}

#[test]
fn conflit_refuse_409_apres_ecriture_du_pc_revient_a_l_analyse() {
    let banc = Banc::nouveau();
    banc.poser(vec![note("n1", "commun")]);
    banc.synchroniser();
    banc.poser(vec![note("n1", "du PC")]);
    banc.tel().items.insert("n1".into(), note("n1", "du téléphone"));
    let mut distant = DistantTelephone::new(&banc.client);
    let analyse = crate::synchro::analyser(&banc.magasin, &banc.source, &mut distant).unwrap();
    let accords_avant = lire_registre(&banc.magasin, &banc.source).unwrap().elements;
    banc.tel().modifier_avant_appliquer = Some(note("n1", "rechangé sur le téléphone"));
    let blocs = vec![Block {
        id: "b1".into(),
        text: "tranché".into(),
        ..Block::default()
    }];
    let rapport = resoudre_conflit(
        &banc.magasin,
        &banc.trousseau,
        &analyse,
        "n1",
        Choix::Fusion {
            titre: "Note n1".into(),
            blocs,
        },
        &mut distant,
        2_000,
    )
    .unwrap();
    assert!(rapport.refuses.contains_key("n1"));
    // Documenté : la version tranchée reste sur le PC, le registre est inchangé…
    assert_eq!(textes(&banc.local("n1")), ["tranché"]);
    assert_eq!(
        lire_registre(&banc.magasin, &banc.source).unwrap().elements,
        accords_avant
    );
    // … et le conflit revient, sans perte de part ni d'autre.
    let (analyse, _) = banc.synchroniser();
    assert!(matches!(analyse.plan.action("n1"), Action::Conflit(_)));
    assert_eq!(textes(&analyse.distants["n1"]), ["rechangé sur le téléphone"]);
}

#[test]
fn image_non_posee_rien_ecrit_puis_apportee_a_la_synchro_suivante() {
    let banc = Banc::nouveau();
    {
        let mut tel = banc.tel();
        tel.items.insert(
            "t1".into(),
            Item {
                image_ids: vec!["img-tel".into()],
                ..note("t1", "avec image")
            },
        );
        tel.images.insert("img-tel".into(), "SW1hZ2VUZWw=".into());
    }
    let dossier_donnees = banc.magasin.emplacement().racine().to_path_buf();
    crate::synchro::ECHEC_POSE_IMAGE.with(|e| *e.borrow_mut() = Some("img-tel".into()));
    let echec = synchroniser_telephone(
        &banc.magasin,
        &banc.trousseau,
        &banc.source,
        &banc.client,
        true,
        1_000,
    );
    crate::synchro::ECHEC_POSE_IMAGE.with(|e| *e.borrow_mut() = None);
    assert!(echec.is_err());
    assert!(
        banc.ids().is_empty(),
        "transaction refusée : aucune note sans son image"
    );
    assert!(
        note36_core::images::lire_chiffre(&dossier_donnees, "img-tel")
            .unwrap()
            .is_none()
    );
    banc.synchroniser();
    assert_eq!(banc.ids(), ["t1"]);
    assert_eq!(
        note36_core::images::lire_chiffre(&dossier_donnees, "img-tel")
            .unwrap()
            .as_deref(),
        Some("SW1hZ2VUZWw=")
    );
}

// ------------------------------------------------------------------ coffre dont le verrou change

const MDP: &str = "ancien-invente";
const NOUVEAU_MDP: &str = "nouveau-invente";
const RETENU: &str = "Le mot de passe de « Coffre inventé »";

/// Dossier protégé « c » (cinq notes e0 à e4) et note libre « l », synchronisés.
fn banc_avec_coffre() -> Banc {
    let banc = Banc::nouveau();
    let dossier = Item {
        id: "c".into(),
        genre: ItemType::Folder,
        title: "Coffre inventé".into(),
        ..Item::default()
    };
    let mut items = vec![dossier, note("l", "libre")];
    items.extend((0..5).map(|n| Item {
        parent_id: Some("c".into()),
        ..note(&format!("e{n}"), &format!("secret {n}"))
    }));
    banc.poser(items);
    banc.ops().proteger("c", MDP, false).unwrap();
    let (_, rapport) = banc.synchroniser();
    assert!(rapport.refuses.is_empty(), "{rapport:?}");
    banc
}

impl Banc {
    fn ops(&self) -> Operations<'_> {
        Operations::new(&self.magasin, &self.trousseau)
    }

    fn ouvrir_coffre(&self, mot_de_passe: &str) {
        let verrou = self.local("c").lock.unwrap();
        let cle = note36_core::chiffrement::verifier(&verrou, mot_de_passe).unwrap();
        self.trousseau.ouvrir("c", cle);
    }

    fn retirer_protection(&self, mot_de_passe: &str) {
        self.ouvrir_coffre(mot_de_passe);
        self.ops().retirer_protection("c").unwrap();
    }
}

/// Tout ce qui est chiffré s'ouvre avec `mot_de_passe` et le verrou de ce côté.
fn tout_lisible<'a>(items: impl IntoIterator<Item = &'a Item>, mot_de_passe: &str) -> usize {
    let items: Vec<&Item> = items.into_iter().collect();
    let trousseau = Trousseau::nouveau();
    for porteur in items.iter().filter(|i| i.lock.is_some()) {
        let cle = note36_core::chiffrement::verifier(porteur.lock.as_ref().unwrap(), mot_de_passe);
        trousseau.ouvrir(porteur.id.clone(), cle.expect("verrou d'un autre mot de passe"));
    }
    let chiffres: Vec<&&Item> = items.iter().filter(|i| i.encrypted.is_some()).collect();
    for item in &chiffres {
        assert!(trousseau.blocs_de(item).is_some(), "{} illisible", item.id);
    }
    chiffres.len()
}

/// Le mot de passe change (ou est retiré) sur le PC : le dossier et ses notes partent ensemble,
/// ou pas du tout quand ils dépassent un envoi ; le reste passe.
#[test]
fn coffre_au_verrou_change_jamais_coupe() {
    for retirer in [false, true] {
        let banc = banc_avec_coffre();
        if retirer {
            banc.retirer_protection(MDP);
        } else {
            banc.ops().changer_mot_de_passe("c", MDP, NOUVEAU_MDP).unwrap();
        }
        banc.ops().supprimer("e4", Origine::Application).unwrap();
        banc.poser(vec![note("l", "libre, modifiée")]);
        let (_, rapport) = appliquer_avec(&banc, 3, CORPS_MAX);
        assert_eq!(
            tout_lisible(banc.tel().items.values(), MDP),
            5,
            "le téléphone garde l'ancien état entier"
        );
        assert_eq!(textes(&banc.tel().items["l"]), ["libre, modifiée"]);
        assert!(rapport.refuses["c"].contains("ensemble"), "{:?}", rapport.refuses);
        assert!(rapport.registre_mis_a_jour, "l'accord de la note libre est noté");

        // Assez de place : une seule requête.
        let avant = banc.tel().appliques;
        let (_, rapport) = appliquer_avec(&banc, 500, CORPS_MAX);
        assert!(rapport.refuses.is_empty(), "{:?}", rapport.refuses);
        assert_eq!(banc.tel().appliques, avant + 1);
        let chiffres = tout_lisible(banc.tel().items.values(), NOUVEAU_MDP);
        assert_eq!(chiffres, if retirer { 0 } else { 4 });
        assert_eq!(banc.synchroniser().0.plan.compteurs(), Default::default());
    }
}

/// Premier envoi d'un gros coffre : le téléphone n'a encore rien qui en dépende, il peut partir
/// en plusieurs fois.
#[test]
fn coffre_neuf_envoye_en_plusieurs_fois() {
    let banc = banc_avec_coffre();
    *banc.tel() = Telephone::default();
    banc.tel().appareil = Some("autre-telephone".into());
    let (_, rapport) = appliquer_avec(&banc, 3, CORPS_MAX);
    assert!(rapport.refuses.is_empty(), "{:?}", rapport.refuses);
    assert_eq!(tout_lisible(banc.tel().items.values(), MDP), 5);
}

/// Mot de passe changé sur le téléphone, note ajoutée dans ce dossier sur le PC (et l'inverse) :
/// le dossier attend, rien n'y devient illisible, et le reste se synchronise.
#[test]
fn coffre_change_des_deux_cotes_retenu_seul() {
    for mdp_sur_le_telephone in [true, false] {
        let banc = banc_avec_coffre();
        // Le téléphone vu comme un second PC : ses éléments, avec les mêmes opérations.
        let autre = Banc::nouveau();
        autre.poser(banc.tel().items.values().cloned().collect());
        let (verrou, ajout) = if mdp_sur_le_telephone {
            (&autre, &banc)
        } else {
            (&banc, &autre)
        };
        verrou.ops().changer_mot_de_passe("c", MDP, NOUVEAU_MDP).unwrap();
        ajout.ouvrir_coffre(MDP);
        ajout
            .ops()
            .creer_note(Some("c"), "Ajoutée", 0, note("x", "ajout").blocks)
            .unwrap();
        banc.trousseau.tout_fermer();
        autre.poser(vec![note("l", "libre, modifiée")]);
        banc.tel().items = autre
            .magasin
            .lire()
            .unwrap()
            .iter()
            .map(|i| (i.id.clone(), i.clone()))
            .collect();

        for _ in 0..2 {
            let (_, rapport) = banc.synchroniser();
            assert_eq!(textes(&banc.local("l")), ["libre, modifiée"]);
            assert!(rapport.refuses["c"].starts_with(RETENU), "{:?}", rapport.refuses);
            assert!(rapport.registre_mis_a_jour);
            let (mdp_tel, mdp_pc) = if mdp_sur_le_telephone {
                (NOUVEAU_MDP, MDP)
            } else {
                (MDP, NOUVEAU_MDP)
            };
            tout_lisible(banc.tel().items.values(), mdp_tel);
            tout_lisible(banc.magasin.lire().unwrap().iter(), mdp_pc);
        }

        // L'issue annoncée : mot de passe retiré des deux côtés, puis synchronisation.
        let (mdp_tel, mdp_pc) = if mdp_sur_le_telephone {
            (NOUVEAU_MDP, MDP)
        } else {
            (MDP, NOUVEAU_MDP)
        };
        banc.retirer_protection(mdp_pc);
        autre.retirer_protection(mdp_tel);
        banc.tel().items = autre
            .magasin
            .lire()
            .unwrap()
            .iter()
            .map(|i| (i.id.clone(), i.clone()))
            .collect();
        let (_, rapport) = banc.synchroniser();
        assert!(rapport.refuses.is_empty(), "{:?}", rapport.refuses);
        for items in [
            banc.magasin.lire().unwrap().as_ref().clone(),
            banc.tel().items.values().cloned().collect(),
        ] {
            assert!(
                items
                    .iter()
                    .any(|i| i.title == "Ajoutée" && textes(i) == ["ajout"])
            );
        }
    }
}

/// Dossier protégé renommé sur le téléphone, mot de passe changé sur le PC : ses notes ne partent
/// pas sans lui.
#[test]
fn coffre_en_conflit_ses_notes_attendent() {
    let banc = banc_avec_coffre();
    banc.ops().changer_mot_de_passe("c", MDP, NOUVEAU_MDP).unwrap();
    banc.tel().items.get_mut("c").unwrap().title = "Coffre renommé".into();
    let (_, rapport) = banc.synchroniser();
    assert_eq!(tout_lisible(banc.tel().items.values(), MDP), 5);
    assert!(rapport.refuses["c"].starts_with(RETENU), "{:?}", rapport.refuses);
}

// ------------------------------------------------------------------ titres et refus isolés

/// « Garder les deux » sur un titre déjà au maximum : la copie garde « (PC) » et reste dans la
/// limite du téléphone, qui sinon la refuserait à chaque synchronisation.
#[test]
fn copie_d_une_note_au_titre_le_plus_long() {
    let banc = Banc::nouveau();
    // 200 unités UTF-16 en caractères de deux unités : la coupe ne doit pas en casser un.
    let titre = "🎈".repeat(100);
    let longue = |texte: &str| Item {
        title: titre.clone(),
        ..note("n1", texte)
    };
    banc.poser(vec![longue("commun")]);
    banc.synchroniser();
    banc.poser(vec![longue("version PC")]);
    banc.tel().items.insert("n1".into(), longue("version téléphone"));
    let (analyse, _) = banc.synchroniser();
    let mut distant = DistantTelephone::new(&banc.client);
    let rapport = resoudre_conflit(
        &banc.magasin,
        &banc.trousseau,
        &analyse,
        "n1",
        Choix::GarderLesDeux,
        &mut distant,
        6,
    )
    .unwrap();
    assert!(rapport.registre_mis_a_jour, "{:?}", rapport.refuses);
    let base = banc.magasin.lire().unwrap();
    let copie = base.iter().find(|i| i.id != "n1").unwrap();
    assert!(copie.title.ends_with(" (PC)"), "{}", copie.title);
    assert!(copie.title.encode_utf16().count() <= 200);
}

/// Un élément que le téléphone n'accepte pas (400 : c'est l'élément qui ne va pas, l'autre côté
/// n'a pas changé) n'empêche pas de retenir l'accord des autres.
#[test]
fn refus_isole_n_empeche_pas_l_accord_des_autres() {
    let banc = Banc::nouveau();
    banc.poser(vec![
        note("n1", "un"),
        Item {
            title: "t".repeat(201),
            ..note("n2", "deux")
        },
    ]);
    let (_, rapport) = banc.synchroniser();
    assert_eq!(rapport.refuses["n2"], "Titre invalide");
    assert!(rapport.registre_mis_a_jour);
    let registre = lire_registre(&banc.magasin, &banc.source).unwrap();
    assert!(registre.elements.contains_key("n1") && !registre.elements.contains_key("n2"));
}

// ------------------------------------------------------------------ suppressions reçues

fn dossier_invente(id: &str) -> Item {
    Item {
        id: id.into(),
        genre: ItemType::Folder,
        title: format!("Dossier {id}"),
        ..Item::default()
    }
}

/// Note supprimée sur le téléphone et modifiée sur le PC pendant le téléchargement d'une image :
/// elle reste, avec ce qui vient d'être tapé ; le conflit vient à l'analyse suivante.
#[test]
fn note_modifiee_pendant_la_synchro_pas_supprimee() {
    let banc = Banc::nouveau();
    let mut items: Vec<Item> = (0..20).map(|n| note(&format!("n{n}"), "texte")).collect();
    items.push(dossier_invente("d"));
    items[2].parent_id = Some("d".into());
    banc.poser(items);
    banc.synchroniser();
    {
        let mut tel = banc.tel();
        for id in ["n1", "n2", "d"] {
            tel.items.remove(id);
        }
        tel.images.insert("img-1".into(), "A".repeat(64));
        let avec_image = Item {
            image_ids: vec!["img-1".into()],
            ..note("n0", "avec une photo")
        };
        tel.items.insert("n0".into(), avec_image);
        let donnees = banc.magasin.emplacement().racine().to_path_buf();
        tel.pendant_image = Some(Box::new(move || {
            let (magasin, _) = Magasin::ouvrir(Emplacement::dans(&donnees)).unwrap();
            magasin
                .modifier(|base| {
                    for item in base.iter_mut().filter(|i| ["n1", "n2"].contains(&i.id.as_str())) {
                        item.blocks[0].text = "tapé à l'instant".into();
                    }
                    Ok::<_, ErreurMagasin>(())
                })
                .unwrap();
        }));
    }
    let (_, rapport) = banc.synchroniser();
    for id in ["n1", "n2"] {
        assert!(
            banc.ids().contains(&id.to_owned()),
            "{id} supprimée : {:?}",
            banc.ids()
        );
        assert_eq!(textes(&banc.local(id)), ["tapé à l'instant"]);
        assert!(rapport.modifies_depuis_analyse.contains(id), "{rapport:?}");
    }
    assert!(banc.ids().contains(&"d".to_owned()), "le dossier de n2 reste");
    let (analyse, _) = banc.synchroniser();
    assert!(matches!(analyse.plan.action("n1"), Action::Conflit(_)));
}

/// Éléments pris dans une boucle de dossiers : ils ne sont plus nulle part dans l'arborescence.
fn en_boucle(items: &[Item]) -> Vec<String> {
    let parent = |id: &str| (items.iter().find(|i| i.id == id)).and_then(|i| i.parent_id.clone());
    (items.iter())
        .filter(|i| {
            std::iter::successors(i.parent_id.clone(), |p| parent(p))
                .take(items.len() + 1)
                .any(|p| p == i.id)
        })
        .map(|i| i.id.clone())
        .collect()
}

/// « A » rangé dans « B » sur le téléphone, « B » dans « A » sur le PC : chaque déplacement est bon
/// tout seul. L'un des deux dossiers revient à la racine, aucun ne disparaît ; un conflit tranché
/// ne fait pas de boucle non plus.
#[test]
fn deux_dossiers_ranges_l_un_dans_l_autre() {
    for (en_conflit, protege) in [(false, false), (true, false), (false, true)] {
        let banc = Banc::nouveau();
        let dedans = Item {
            parent_id: Some("A".into()),
            ..note("n1", "texte")
        };
        banc.poser(vec![dossier_invente("A"), dossier_invente("B"), dedans]);
        if protege {
            banc.ops().proteger("B", MDP, false).unwrap();
        }
        banc.synchroniser();
        let telephone = Banc::nouveau();
        telephone.poser(banc.tel().items.values().cloned().collect());
        if protege {
            telephone.ops().ouvrir("B", MDP).unwrap();
        }
        telephone.ops().deplacer("A", Some("B")).unwrap();
        if en_conflit {
            telephone.ops().renommer("B", "Nom du téléphone").unwrap();
        }
        let la_bas = telephone.magasin.lire().unwrap().to_vec();
        banc.tel().items = la_bas.into_iter().map(|i| (i.id.clone(), i)).collect();
        banc.ops().deplacer("B", Some("A")).unwrap();
        if en_conflit {
            banc.ops().renommer("A", "Nom du PC").unwrap();
        }

        let (analyse, _) = banc.synchroniser();
        if en_conflit {
            for id in ["A", "B"] {
                assert!(matches!(analyse.plan.action(id), Action::Conflit(_)));
            }
            let mut distant = DistantTelephone::new(&banc.client);
            for (id, choix) in [("A", Choix::GarderDistant), ("B", Choix::GarderPc)] {
                resoudre_conflit(
                    &banc.magasin,
                    &banc.trousseau,
                    &analyse,
                    id,
                    choix,
                    &mut distant,
                    6,
                )
                .unwrap();
            }
        }
        let locaux = banc.magasin.lire().unwrap().to_vec();
        assert_eq!(
            en_boucle(&locaux),
            [""; 0],
            "conflit {en_conflit}, protégé {protege}"
        );
        banc.synchroniser();
        let (analyse, _) = banc.synchroniser();
        assert_eq!(analyse.plan.compteurs(), Default::default());
        let la_bas: Vec<Item> = banc.tel().items.values().cloned().collect();
        assert_eq!(en_boucle(&la_bas), [""; 0]);
        assert_eq!(la_bas.len(), 3);
    }
}

/// Note supprimée des deux côtés, puis sortie de la corbeille du PC : elle n'y retourne pas toute
/// seule à la synchronisation suivante, la question est posée.
#[test]
fn note_restauree_pas_supprimee_de_nouveau_sans_question() {
    let banc = Banc::nouveau();
    banc.poser((0..6).map(|n| note(&format!("n{n}"), "texte")).collect());
    banc.synchroniser();
    {
        let mut tel = banc.tel();
        tel.items.remove("n1");
        tel.avis.push("n1".into());
    }
    let operations = banc.ops();
    let supprimee = operations.supprimer("n1", Origine::Application).unwrap();
    operations.restaurer(&supprimee.id_entree).unwrap();

    let (analyse, _) = banc.synchroniser();
    assert!(banc.ids().contains(&"n1".to_owned()), "remise à la corbeille");
    assert!(matches!(analyse.plan.action("n1"), Action::Conflit(_)));
}

/// « Garder l'autre côté » sur un dossier supprimé là-bas : il n'emporte pas la note qu'on y a
/// gardée ou qui attend encore un choix.
#[test]
fn dossier_supprime_la_bas_n_emporte_pas_une_note_en_conflit() {
    let banc = Banc::nouveau();
    let dedans = |texte: &str| Item {
        parent_id: Some("d".into()),
        ..note("n1", texte)
    };
    banc.poser(vec![dossier_invente("d"), dedans("commun"), note("n2", "autre")]);
    banc.synchroniser();
    banc.tel().items.retain(|id, _| id == "n2");
    let renomme = Item {
        title: "Renommé".into(),
        ..dossier_invente("d")
    };
    banc.poser(vec![renomme, dedans("modifiée sur le PC")]);
    let (analyse, _) = banc.synchroniser();
    let mut distant = DistantTelephone::new(&banc.client);
    let mut trancher = |id: &str| {
        resoudre_conflit(
            &banc.magasin,
            &banc.trousseau,
            &analyse,
            id,
            Choix::GarderDistant,
            &mut distant,
            6,
        )
        .unwrap()
    };
    let rapport = trancher("d");
    assert_eq!(textes(&banc.local("n1")), ["modifiée sur le PC"]);
    assert!(banc.ids().contains(&"d".to_owned()));
    assert!(rapport.refuses["d"].contains("contient"), "{:?}", rapport.refuses);
    assert!(!rapport.registre_mis_a_jour);
    // La note supprimée à son tour, le dossier peut partir.
    assert!(trancher("n1").refuses.is_empty());
    assert!(trancher("d").refuses.is_empty());
    assert_eq!(banc.ids(), ["n2"]);
}

/// Note protégée sur le téléphone après que l'IA l'a lue ou écrite en clair sur le PC : son
/// ancien texte ne reste pas lisible à côté.
#[test]
fn note_protegee_ailleurs_ne_laisse_pas_de_texte_en_clair() {
    let banc = Banc::nouveau();
    banc.poser(vec![
        dossier_invente("c"),
        Item {
            parent_id: Some("c".into()),
            ..note("n1", "secret inventé")
        },
    ]);
    banc.synchroniser();
    let autre = Banc::nouveau();
    autre.poser(banc.tel().items.values().cloned().collect());
    autre.ops().proteger("c", MDP, false).unwrap();
    banc.tel().items = autre
        .magasin
        .lire()
        .unwrap()
        .iter()
        .map(|i| (i.id.clone(), i.clone()))
        .collect();
    banc.synchroniser();
    assert!(banc.local("n1").encrypted.is_some());
    let mut restes = Vec::new();
    let mut dossiers = vec![banc.magasin.emplacement().racine().to_path_buf()];
    while let Some(dossier) = dossiers.pop() {
        for entree in fs::read_dir(dossier).unwrap().flatten() {
            if entree.path().is_dir() {
                dossiers.push(entree.path());
            } else if String::from_utf8_lossy(&fs::read(entree.path()).unwrap()).contains("secret inventé") {
                restes.push(entree.file_name());
            }
        }
    }
    assert!(restes.is_empty(), "{restes:?}");
}
