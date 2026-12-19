//! Synchronisation avec le téléphone (FR-083), de bout en bout contre un faux téléphone : un
//! faux pont local qui tient des éléments, des avis et des images comme `SyncApi.kt`, et vérifie
//! les empreintes attendues (409 élément par élément). Données inventées.

use std::collections::BTreeMap;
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

use super::*;
use crate::decision::Action;
use crate::pont::AdressePont;
use crate::pont::faux_pont::{FauxPont, ReponseBrute, RequeteRecue};
use crate::registre::{Source, TYPE_TELEPHONE, ajouter_source, lire_registre};
use crate::synchro::{Choix, empreinte_liste, fusion_conflit, resoudre_conflit};

const JETON: &str = "jeton-telephone-de-test";

/// État du faux téléphone.
#[derive(Default)]
struct Telephone {
    items: BTreeMap<String, Item>,
    avis: Vec<String>,
    images: BTreeMap<String, String>,
    /// Modifié « par l'utilisateur du téléphone » juste avant le prochain `appliquer`.
    modifier_avant_appliquer: Option<Item>,
    /// Annonce un élément de plus que la liste (liste tronquée, D-032).
    tronquer: bool,
    appliques: usize,
    /// Identifiant annoncé par `/api/sync/etat` (« telephone-test » par défaut).
    appareil: Option<String>,
    /// Plafond du corps de `/api/sync/appliquer` (413 au-delà), comme `CORPS_MAX_SYNC`.
    corps_max: Option<usize>,
    /// Plafond de chaque liste (400 au-delà), comme `SyncApi.LISTE_MAX`.
    liste_max: Option<usize>,
    /// Ordre des suppressions reçues.
    suppressions_recues: Vec<String>,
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
                ReponseBrute::json(
                    200,
                    &json!({
                        "api": 1, "appareil": self.appareil.as_deref().unwrap_or("telephone-test"), "version": "1.26",
                        "nombre": empreintes.len() + usize::from(self.tronquer),
                        "empreinteListe": empreinte_liste(&empreintes),
                        "elements": elements, "suppressions": avis,
                    }),
                )
            }
            ("POST", "/api/sync/lire") => {
                let ids: Vec<String> =
                    serde_json::from_value(requete.json()["ids"].clone()).unwrap_or_default();
                let elements: Vec<&Item> = ids.iter().filter_map(|id| self.items.get(id)).collect();
                let absents: Vec<&String> = ids.iter().filter(|id| !self.items.contains_key(*id)).collect();
                ReponseBrute::json(200, &json!({"elements": elements, "absents": absents}))
            }
            ("GET", chemin) if chemin.starts_with("/api/sync/image?id=") => {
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
                self.appliques += 1;
                if let Some(item) = self.modifier_avant_appliquer.take() {
                    self.items.insert(item.id.clone(), item);
                }
                let corps = requete.json();
                let mut ecrits = Vec::new();
                for e in corps["ecrire"].as_array().cloned().unwrap_or_default() {
                    let item: Item = serde_json::from_value(e["item"].clone()).unwrap();
                    let attendue = e["empreinteAttendue"].as_str().map(str::to_owned);
                    if self.items.get(&item.id).map(empreinte) != attendue {
                        ecrits.push(json!({"id": item.id, "statut": 409, "erreur": "Élément modifié sur le téléphone"}));
                    } else if item.lock_owner_id.is_some() && !item.blocks.is_empty() {
                        ecrits.push(json!({"id": item.id, "statut": 400, "erreur": "Élément protégé envoyé en clair"}));
                    } else {
                        let valeur = empreinte(&item);
                        ecrits.push(json!({"id": item.id, "statut": 200, "empreinte": valeur}));
                        self.items.insert(item.id.clone(), item);
                    }
                }
                let mut supprimes = Vec::new();
                for s in corps["supprimer"].as_array().cloned().unwrap_or_default() {
                    let id = s["id"].as_str().unwrap_or_default().to_owned();
                    self.suppressions_recues.push(id.clone());
                    // D-026 : un dossier dont un enfant reste n'est pas supprimé.
                    let enfant_reste = self
                        .items
                        .values()
                        .any(|i| i.parent_id.as_deref() == Some(id.as_str()));
                    if enfant_reste {
                        supprimes
                            .push(json!({"id": id, "statut": 409, "erreur": "Le dossier n'est pas vide"}));
                    } else if self.items.get(&id).map(empreinte).as_deref() != s["empreinteAttendue"].as_str()
                    {
                        supprimes.push(
                            json!({"id": id, "statut": 409, "erreur": "Élément modifié sur le téléphone"}),
                        );
                    } else {
                        self.items.remove(&id);
                        supprimes.push(json!({"id": id, "statut": 200}));
                    }
                }
                let mut images = Vec::new();
                if let Some(carte) = corps["images"].as_object() {
                    for (id, contenu) in carte {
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
    let fusion = fusion_conflit(
        &banc.trousseau,
        type_conflit,
        None,
        &banc.local("n1"),
        &analyse.distants["n1"],
    )
    .unwrap();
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
    let registre_avant = lire_registre(&banc.magasin, &banc.source).unwrap();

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
        lire_registre(&banc.magasin, &banc.source).unwrap(),
        registre_avant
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
    let verrou: LockInfo = serde_json::from_value(json!({"salt": "c2Vs", "check": "Y2hr"})).unwrap();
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
    assert!(fusion_conflit(&banc.trousseau, type_conflit, None, &local, distante).is_none());
    // Coffre ouvert : comparaison sur le contenu déchiffré, résultat rechiffré avec la même clé.
    banc.trousseau.ouvrir("coffre", cle.clone());
    let fusion = fusion_conflit(&banc.trousseau, type_conflit, None, &local, distante).unwrap();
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
    let registre_avant = lire_registre(&banc.magasin, &banc.source).unwrap();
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
        lire_registre(&banc.magasin, &banc.source).unwrap(),
        registre_avant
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
    let registre_avant = lire_registre(&banc.magasin, &banc.source).unwrap();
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
        lire_registre(&banc.magasin, &banc.source).unwrap(),
        registre_avant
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
