use std::fs;

use serde_json::{Value, json};

use super::*;
use crate::chiffrement::{Cle, depuis_base64};
use crate::essais::DossierTemporaire;
use crate::magasin::{Magasin, charger};
use crate::modele::{Block, BlockType, ImageRef, ItemType, LockInfo};
use crate::trousseau::{Trousseau, encoder_blocs};

const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAIAAAACCAIAAAD91JpzAAAAFklEQVR42mN4ZummNbef4cuiRDW3YAAowgVyZneB9QAAAABJRU5ErkJggg==";

struct Banc {
    _dossier: DossierTemporaire,
    magasin: Magasin,
    trousseau: Trousseau,
}

impl Banc {
    fn nouveau() -> Self {
        let dossier = DossierTemporaire::nouveau();
        let (magasin, _) = Magasin::ouvrir(Emplacement::dans(dossier.chemin())).unwrap();
        Self {
            _dossier: dossier,
            magasin,
            trousseau: Trousseau::nouveau(),
        }
    }

    fn ops(&self) -> Operations<'_> {
        Operations::new(&self.magasin, &self.trousseau)
    }

    fn poser(&self, items: Vec<Item>) {
        self.magasin
            .modifier(|base| {
                base.extend(items);
                Ok::<_, ErreurMagasin>(())
            })
            .unwrap();
    }

    fn items(&self) -> Vec<Item> {
        self.magasin.lire().unwrap().to_vec()
    }

    fn ids(&self) -> Vec<String> {
        self.items().into_iter().map(|i| i.id).collect()
    }

    fn racine(&self) -> &std::path::Path {
        self.magasin.emplacement().racine()
    }

    fn image(&self) -> ImageRef {
        images::enregistrer_octets(self.racine(), &depuis_base64(PNG).unwrap(), "image/png", 2, 2).unwrap()
    }

    fn corbeille(&self) -> Corbeille {
        self.magasin.lire_fichier::<Corbeille>().unwrap().valeur
    }
}

fn dossier(id: &str, parent: Option<&str>) -> Item {
    Item {
        id: id.into(),
        parent_id: parent.map(Into::into),
        genre: ItemType::Folder,
        title: format!("Dossier {id}"),
        ..Item::default()
    }
}

fn note(id: &str, parent: Option<&str>) -> Item {
    Item {
        id: id.into(),
        parent_id: parent.map(Into::into),
        title: format!("Note {id}"),
        blocks: vec![Block {
            text: format!("texte inventé de {id}"),
            ..Block::default()
        }],
        ..Item::default()
    }
}

fn note_avec_image(id: &str, parent: Option<&str>, image: &ImageRef) -> Item {
    Item {
        blocks: vec![Block {
            genre: BlockType::Image,
            image: Some(image.clone()),
            ..Block::default()
        }],
        image_ids: vec![image.id.clone()],
        ..note(id, parent)
    }
}

/// Arbre : A ─ B ─ n1 ; A ─ n2 ; C.
fn arbre(banc: &Banc) {
    banc.poser(vec![
        dossier("A", None),
        dossier("B", Some("A")),
        note("n1", Some("B")),
        note("n2", Some("A")),
        dossier("C", None),
    ]);
}

fn en_valeurs(items: &[Item]) -> Vec<Value> {
    items.iter().map(|i| serde_json::to_value(i).unwrap()).collect()
}

// ---------------------------------------------------------------- supprimer

#[test]
fn supprimer_range_l_element_et_ses_descendants() {
    let banc = Banc::nouveau();
    arbre(&banc);
    let avant = banc.items();
    let entree = banc.ops().supprimer("A", Origine::Application).unwrap().id_entree;
    assert_eq!(banc.ids(), ["C"]);

    let corbeille = banc.corbeille();
    assert_eq!(corbeille.entrees.len(), 1);
    let e = &corbeille.entrees[0];
    assert_eq!(e.id_entree, entree);
    assert_eq!(
        (e.racine.as_str(), e.parent_id_origine.clone(), e.origine),
        ("A", None, Origine::Application)
    );
    assert!(e.supprime_le > 0);
    // Tels quels, dans l'ordre du fichier.
    assert_eq!(en_valeurs(&e.items), en_valeurs(&avant[..4]));

    // Format écrit : noms camelCase, origine en minuscules.
    let brut: Value =
        serde_json::from_str(&std::fs::read_to_string(banc.magasin.emplacement().corbeille()).unwrap())
            .unwrap();
    let entree_brute = &brut["entrees"][0];
    for champ in [
        "idEntree",
        "supprimeLe",
        "origine",
        "racine",
        "parentIdOrigine",
        "items",
    ] {
        assert!(entree_brute.get(champ).is_some(), "{champ}");
    }
    assert_eq!(entree_brute["origine"], "application");
    assert_eq!(brut["version"], 1);
}

#[test]
fn supprimer_un_inconnu() {
    let banc = Banc::nouveau();
    assert!(matches!(
        banc.ops().supprimer("x", Origine::Ia),
        Err(ErreurCorbeille::Introuvable { .. })
    ));
    assert!(banc.corbeille().entrees.is_empty());
}

#[test]
fn un_dossier_contenant_un_coffre_ferme_peut_partir() {
    let banc = Banc::nouveau();
    let cle = Cle::aleatoire();
    banc.poser(vec![
        dossier("parent", None),
        Item {
            lock_owner_id: Some("coffre".into()),
            ..dossier("coffre", Some("parent"))
        },
        Item {
            encrypted: Some(encoder_blocs(&cle, &[Block::default()]).unwrap()),
            lock_owner_id: Some("coffre".into()),
            blocks: Vec::new(),
            ..note("secrete", Some("coffre"))
        },
    ]);
    // Même par l'IA : l'élément visé n'est pas lui-même verrouillé.
    banc.ops().supprimer("parent", Origine::Ia).unwrap();
    assert!(banc.ids().is_empty());
    let e = &banc.corbeille().entrees[0];
    assert_eq!(e.items.len(), 3);
    assert!(e.items[2].encrypted.is_some(), "rangé chiffré, tel quel");
}

#[test]
fn l_ia_ne_supprime_pas_un_element_verrouille() {
    let banc = Banc::nouveau();
    banc.poser(vec![
        Item {
            lock_owner_id: Some("coffre".into()),
            ..dossier("coffre", None)
        },
        Item {
            lock_owner_id: Some("coffre".into()),
            ..note("dedans", Some("coffre"))
        },
    ]);
    for id in ["coffre", "dedans"] {
        assert!(matches!(
            banc.ops().supprimer(id, Origine::Ia),
            Err(ErreurCorbeille::Verrouille)
        ));
    }
    assert_eq!(banc.ids().len(), 2);
    // L'application et la synchro, elles, peuvent (rien n'est détruit).
    banc.ops().supprimer("dedans", Origine::Synchro).unwrap();
    // Ouvert, l'IA peut aussi.
    banc.trousseau.ouvrir("coffre", Cle::aleatoire());
    banc.ops().supprimer("coffre", Origine::Ia).unwrap();
    assert!(banc.ids().is_empty());
    assert!(!banc.trousseau.est_ouvert("coffre"), "oublié du trousseau");
}

#[test]
fn les_images_restent_tant_que_l_entree_existe() {
    let banc = Banc::nouveau();
    let image = banc.image();
    banc.poser(vec![note_avec_image("n", None, &image)]);
    banc.ops().supprimer("n", Origine::Application).unwrap();
    assert!(images::lire(banc.racine(), &image).is_ok());
}

// ---------------------------------------------------------------- restaurer

#[test]
fn supprimer_puis_restaurer_redonne_des_items_identiques() {
    let banc = Banc::nouveau();
    arbre(&banc);
    let avant = en_valeurs(&banc.items());
    let entree = banc.ops().supprimer("A", Origine::Application).unwrap().id_entree;
    let restaures = banc.ops().restaurer(&entree).unwrap();
    assert_eq!(restaures, ["A", "B", "n1", "n2"]);
    let mut apres = en_valeurs(&banc.items());
    let mut attendu = avant;
    let cle = |v: &Value| v["id"].as_str().unwrap().to_owned();
    apres.sort_by_key(cle);
    attendu.sort_by_key(cle);
    // Seule la date avance, d'une milliseconde : la synchronisation voit qu'ils sont revenus.
    for item in &mut attendu {
        if restaures.contains(&cle(item)) {
            item["updatedAt"] = json!(item["updatedAt"].as_i64().unwrap() + 1);
        }
    }
    assert_eq!(apres, attendu);
    assert!(banc.corbeille().entrees.is_empty(), "entrée retirée");
    assert!(matches!(
        banc.ops().restaurer(&entree),
        Err(ErreurCorbeille::EntreeIntrouvable { .. })
    ));
}

#[test]
fn parent_disparu_restaure_a_la_racine() {
    let banc = Banc::nouveau();
    arbre(&banc);
    let entree = banc
        .ops()
        .supprimer("n1", Origine::Application)
        .unwrap()
        .id_entree;
    banc.ops().supprimer("A", Origine::Application).unwrap();
    banc.ops().restaurer(&entree).unwrap();
    let n1 = banc.items().into_iter().find(|i| i.id == "n1").unwrap();
    assert_eq!(n1.parent_id, None);

    // Parent présent : remis à sa place.
    let banc = Banc::nouveau();
    arbre(&banc);
    let entree = banc
        .ops()
        .supprimer("n1", Origine::Application)
        .unwrap()
        .id_entree;
    banc.ops().restaurer(&entree).unwrap();
    let n1 = banc.items().into_iter().find(|i| i.id == "n1").unwrap();
    assert_eq!(n1.parent_id.as_deref(), Some("B"));
}

#[test]
fn ids_repris_entre_temps_nouveaux_ids() {
    let banc = Banc::nouveau();
    let cle = Cle::aleatoire();
    let image = banc.image();
    let mut contenu = vec![Block {
        genre: BlockType::Image,
        image: Some(image.clone()),
        ..Block::default()
    }];
    contenu.push(Block {
        text: "secret inventé".into(),
        ..Block::default()
    });
    banc.poser(vec![
        Item {
            lock_owner_id: Some("coffre".into()),
            lock: Some(verrou("sel-a")),
            ..dossier("coffre", None)
        },
        Item {
            encrypted: Some(encoder_blocs(&cle, &contenu).unwrap()),
            lock_owner_id: Some("coffre".into()),
            blocks: Vec::new(),
            image_ids: vec![image.id.clone()],
            ..note("n", Some("coffre"))
        },
    ]);
    banc.trousseau.ouvrir("coffre", cle.clone());
    let entree = banc
        .ops()
        .supprimer("coffre", Origine::Application)
        .unwrap()
        .id_entree;
    // Un élément du même id réapparaît (synchro, import…).
    banc.poser(vec![note("n", None)]);

    let restaures = banc.ops().restaurer(&entree).unwrap();
    assert_eq!(restaures.len(), 2);
    assert!(!restaures.contains(&"coffre".to_owned()) && !restaures.contains(&"n".to_owned()));
    let items = banc.items();
    let coffre = items.iter().find(|i| i.id == restaures[0]).unwrap();
    let copie = items.iter().find(|i| i.id == restaures[1]).unwrap();
    assert_eq!(
        coffre.lock_owner_id.as_deref(),
        Some(coffre.id.as_str()),
        "lockOwnerId remappé"
    );
    assert_eq!(copie.lock_owner_id.as_deref(), Some(coffre.id.as_str()));
    assert_eq!(
        copie.parent_id.as_deref(),
        Some(coffre.id.as_str()),
        "parentId remappé"
    );
    assert_eq!(coffre.parent_id, None);
    assert!(
        items.iter().any(|i| i.id == "n" && i.parent_id.is_none()),
        "l'autre est intact"
    );

    // Le coffre restauré s'ouvre avec la même clé, et son image se lit.
    banc.trousseau.ouvrir(coffre.id.clone(), cle);
    let blocs = banc.trousseau.blocs_de(copie).unwrap();
    assert_eq!(blocs[1].text, "secret inventé");
    let reference = blocs[0].image.as_ref().unwrap();
    assert_eq!(
        images::lire(banc.racine(), reference).unwrap(),
        depuis_base64(PNG).unwrap()
    );
}

// ---------------------------------------------------------------- vider, purger, lister

#[test]
fn vider_efface_les_images_orphelines_seulement() {
    let banc = Banc::nouveau();
    let seule = banc.image();
    let partagee_vivante = banc.image();
    let partagee_corbeille = banc.image();
    banc.poser(vec![
        Item {
            image_ids: vec![
                seule.id.clone(),
                partagee_vivante.id.clone(),
                partagee_corbeille.id.clone(),
            ],
            ..note("n", None)
        },
        note_avec_image("vivante", None, &partagee_vivante),
        note_avec_image("autre", None, &partagee_corbeille),
    ]);
    let entree = banc.ops().supprimer("n", Origine::Application).unwrap().id_entree;
    banc.ops().supprimer("autre", Origine::Application).unwrap();

    banc.ops().vider(&entree).unwrap();
    assert_eq!(images::lire_chiffre(banc.racine(), &seule.id).unwrap(), None);
    assert!(
        images::lire(banc.racine(), &partagee_vivante).is_ok(),
        "citée par une note vivante"
    );
    assert!(
        images::lire(banc.racine(), &partagee_corbeille).is_ok(),
        "citée par une autre entrée"
    );
    assert_eq!(banc.corbeille().entrees.len(), 1);
    assert!(matches!(
        banc.ops().vider(&entree),
        Err(ErreurCorbeille::EntreeIntrouvable { .. })
    ));

    assert_eq!(banc.ops().vider_tout().unwrap(), 1);
    assert_eq!(
        images::lire_chiffre(banc.racine(), &partagee_corbeille.id).unwrap(),
        None
    );
    assert!(images::lire(banc.racine(), &partagee_vivante).is_ok());
    assert!(banc.corbeille().entrees.is_empty());
    assert_eq!(banc.ops().vider_tout().unwrap(), 0);
}

#[test]
fn purger_les_entrees_trop_vieilles() {
    let banc = Banc::nouveau();
    arbre(&banc);
    for id in ["n1", "n2", "C"] {
        banc.ops().supprimer(id, Origine::Application).unwrap();
    }
    let jour = 86_400_000;
    let maintenant = 1_800_000_000_000;
    banc.magasin
        .modifier_fichier(|c: &mut Corbeille| {
            c.entrees[0].supprime_le = maintenant - 31 * jour;
            c.entrees[1].supprime_le = maintenant - 30 * jour;
            c.entrees[2].supprime_le = maintenant - 2 * jour;
            Ok::<_, ErreurMagasin>(())
        })
        .unwrap();
    assert_eq!(banc.ops().purger_corbeille(maintenant, 30).unwrap(), 1);
    assert_eq!(banc.corbeille().entrees.len(), 2);
    // Durée de config.json (30 jours par défaut, ici 1).
    banc.magasin
        .modifier_fichier(|c: &mut Config| {
            c.corbeille_jours = 1;
            Ok::<_, ErreurMagasin>(())
        })
        .unwrap();
    assert_eq!(banc.ops().purger_corbeille_selon_config(maintenant).unwrap(), 2);
    assert!(banc.corbeille().entrees.is_empty());
}

#[test]
fn purger_selon_la_config_par_defaut() {
    let banc = Banc::nouveau();
    banc.poser(vec![note("n", None)]);
    banc.ops().supprimer("n", Origine::Application).unwrap();
    let maintenant = maintenant_ms();
    assert_eq!(
        banc.ops()
            .purger_corbeille_selon_config(maintenant + 29 * 86_400_000)
            .unwrap(),
        0
    );
    assert_eq!(
        banc.ops()
            .purger_corbeille_selon_config(maintenant + 31 * 86_400_000)
            .unwrap(),
        1
    );
}

#[test]
fn lister_la_corbeille() {
    let banc = Banc::nouveau();
    arbre(&banc);
    assert!(banc.ops().lister_corbeille().unwrap().is_empty());
    let premiere = banc.ops().supprimer("A", Origine::Ia).unwrap().id_entree;
    let seconde = banc.ops().supprimer("C", Origine::Synchro).unwrap().id_entree;
    banc.magasin
        .modifier_fichier(|c: &mut Corbeille| {
            c.entrees[0].supprime_le = 100;
            c.entrees[1].supprime_le = 200;
            Ok::<_, ErreurMagasin>(())
        })
        .unwrap();
    let liste = banc.ops().lister_corbeille().unwrap();
    assert_eq!(
        liste,
        [
            ResumeEntree {
                id_entree: seconde,
                titre: "Dossier C".into(),
                supprime_le: 200,
                origine: Origine::Synchro,
                nombre: 1,
                protege: false,
            },
            ResumeEntree {
                id_entree: premiere,
                titre: "Dossier A".into(),
                supprime_le: 100,
                origine: Origine::Ia,
                nombre: 4,
                protege: false,
            },
        ]
    );
}

// ---------------------------------------------------------------- isolement

#[test]
fn la_corbeille_n_est_pas_dans_les_donnees_exportees() {
    let banc = Banc::nouveau();
    banc.poser(vec![note("n-unique-corbeille", None), note("garde", None)]);
    banc.ops()
        .supprimer("n-unique-corbeille", Origine::Application)
        .unwrap();
    // `36note.json` (ce que l'export `.36note` et la synchro lisent) ne la contient pas.
    let brut = std::fs::read_to_string(banc.magasin.emplacement().donnees()).unwrap();
    assert!(!brut.contains("n-unique-corbeille"));
    let lecture = charger(banc.magasin.emplacement()).unwrap();
    assert_eq!(
        lecture.items.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(),
        ["garde"]
    );
    // Le document ne connaît aucun champ de corbeille.
    let document: Value = serde_json::from_str(&brut).unwrap();
    assert!(document.get("corbeille").is_none() && document.get("entrees").is_none());
}

#[test]
fn corbeille_illisible_mise_de_cote() {
    let banc = Banc::nouveau();
    banc.poser(vec![note("n", None)]);
    std::fs::write(banc.magasin.emplacement().corbeille(), b"{ pas du json").unwrap();
    // Restaurer ne répare rien : l'erreur est typée.
    assert!(matches!(
        banc.ops().restaurer("quelconque"),
        Err(ErreurCorbeille::CorbeilleIllisible { .. })
    ));
    let suppression = banc.ops().supprimer("n", Origine::Application).unwrap();
    assert_eq!(banc.corbeille().entrees.len(), 1);
    let copies = crate::essais::fichiers_commencant_par(banc.racine(), "corbeille.json.illisible");
    assert_eq!(copies.len(), 1, "le contenu illisible est gardé");
    // La remise à zéro est signalée, avec la copie.
    let avertissement = suppression.avertissement.expect("remise à zéro signalée");
    assert_eq!(avertissement.copie, copies[0]);
    assert_eq!(fs::read(&avertissement.copie).unwrap(), b"{ pas du json");
    // Une suppression ordinaire ne signale rien.
    banc.poser(vec![note("m", None)]);
    assert!(
        banc.ops()
            .supprimer("m", Origine::Application)
            .unwrap()
            .avertissement
            .is_none()
    );
}

// ---------------------------------------------------------------- restauration sous le verrou

#[test]
fn restauration_interrompue_puis_reprise() {
    // Panne après la marque, avant l'écriture des notes : la marque ne cite aucun id présent,
    // tout est refait.
    let banc = Banc::nouveau();
    arbre(&banc);
    let entree = banc.ops().supprimer("A", Origine::Application).unwrap().id_entree;
    banc.magasin
        .modifier_fichier(|c: &mut Corbeille| {
            c.entrees[0].restauration = Some(vec!["perdu-1".into(), "perdu-2".into()]);
            Ok::<_, ErreurMagasin>(())
        })
        .unwrap();
    assert_eq!(banc.ops().restaurer(&entree).unwrap(), ["A", "B", "n1", "n2"]);
    assert_eq!(banc.ids().len(), 5);
    assert!(banc.corbeille().entrees.is_empty());
}

#[test]
fn restauration_faite_mais_entree_restee() {
    // Panne après l'écriture des notes, avant le retrait de l'entrée : rien n'est dupliqué.
    let banc = Banc::nouveau();
    arbre(&banc);
    let avant = banc.items();
    let entree = banc.ops().supprimer("A", Origine::Application).unwrap().id_entree;
    let rangee = banc.corbeille().entrees[0].clone();
    banc.poser(rangee.items.clone());
    banc.magasin
        .modifier_fichier(|c: &mut Corbeille| {
            c.entrees[0].restauration = Some(rangee.items.iter().map(|i| i.id.clone()).collect());
            Ok::<_, ErreurMagasin>(())
        })
        .unwrap();
    assert_eq!(banc.ops().restaurer(&entree).unwrap(), ["A", "B", "n1", "n2"]);
    assert_eq!(banc.items().len(), avant.len(), "aucun doublon");
    assert!(banc.corbeille().entrees.is_empty());
    // La marque ne s'écrit pas dans une entrée ordinaire.
    banc.ops().supprimer("C", Origine::Application).unwrap();
    let brut = fs::read_to_string(banc.magasin.emplacement().corbeille()).unwrap();
    assert!(!brut.contains("restauration"));
}

#[test]
fn restauration_interrompue_puis_une_seule_note_revenue() {
    // Panne après la marque, puis une des notes revient seule par la synchronisation : le reste
    // n'est pas revenu, l'entrée ne doit pas partir comme si tout était fait.
    let banc = Banc::nouveau();
    arbre(&banc);
    let entree = banc.ops().supprimer("A", Origine::Application).unwrap().id_entree;
    let rangee = banc.corbeille().entrees[0].clone();
    banc.magasin
        .modifier_fichier(|c: &mut Corbeille| {
            c.entrees[0].restauration = Some(rangee.items.iter().map(|i| i.id.clone()).collect());
            Ok::<_, ErreurMagasin>(())
        })
        .unwrap();
    let seule = rangee.items.iter().find(|i| i.id == "n1").cloned().unwrap();
    banc.poser(vec![Item {
        parent_id: None,
        ..seule
    }]);
    banc.ops().restaurer(&entree).unwrap();
    let revenus: Vec<String> = banc.items().into_iter().map(|i| i.title).collect();
    for item in &rangee.items {
        assert!(
            revenus.contains(&item.title),
            "« {} » perdu : {revenus:?}",
            item.title
        );
    }
}

const VARIABLE_DOSSIER: &str = "NOTE36_ESSAI_RESTAURATION_DOSSIER";
const VARIABLE_ENTREE: &str = "NOTE36_ESSAI_RESTAURATION_ENTREE";

/// Processus enfant de [`restaurations_simultanees_deux_processus`].
#[test]
#[ignore = "lancé par restaurations_simultanees_deux_processus"]
fn aide_processus_restaurer() {
    let (Ok(dossier), Ok(entree)) = (std::env::var(VARIABLE_DOSSIER), std::env::var(VARIABLE_ENTREE)) else {
        return;
    };
    let (magasin, _) = Magasin::ouvrir(Emplacement::dans(dossier)).unwrap();
    let trousseau = Trousseau::nouveau();
    match Operations::new(&magasin, &trousseau).restaurer(&entree) {
        Ok(_) | Err(ErreurCorbeille::EntreeIntrouvable { .. }) => {}
        Err(autre) => panic!("restauration : {autre}"),
    }
}

#[test]
fn restaurations_simultanees_deux_processus() {
    let exe = std::env::current_exe().unwrap();
    for _ in 0..3 {
        let banc = Banc::nouveau();
        arbre(&banc);
        let entree = banc.ops().supprimer("A", Origine::Application).unwrap().id_entree;
        // Un « A » réapparu : la restauration change les ids, le pire cas pour un doublon.
        banc.poser(vec![dossier("A", None)]);
        let enfants: Vec<std::process::Child> = (0..2)
            .map(|_| {
                std::process::Command::new(&exe)
                    .args([
                        "--exact",
                        "corbeille::tests::aide_processus_restaurer",
                        "--ignored",
                        "--test-threads=1",
                    ])
                    .env(VARIABLE_DOSSIER, banc._dossier.chemin())
                    .env(VARIABLE_ENTREE, &entree)
                    .stdout(std::process::Stdio::piped())
                    .stderr(std::process::Stdio::piped())
                    .spawn()
                    .unwrap()
            })
            .collect();
        for enfant in enfants {
            let sortie = enfant.wait_with_output().unwrap();
            let texte = String::from_utf8_lossy(&sortie.stdout);
            assert!(
                sortie.status.success(),
                "{texte}{}",
                String::from_utf8_lossy(&sortie.stderr)
            );
            assert!(texte.contains("1 passed"), "l'aide a bien tourné : {texte}");
        }
        // C, le nouvel A, et une seule copie restaurée (4 éléments).
        assert_eq!(banc.ids().len(), 6, "{:?}", banc.ids());
        assert!(banc.corbeille().entrees.is_empty());
    }
}

#[test]
fn purger_les_expirees_garde_les_images_de_la_corbeille() {
    let banc = Banc::nouveau();
    let image = banc.image();
    banc.poser(vec![
        note_avec_image("jetee", None, &image),
        Item {
            expires_at: Some(10),
            ..note_avec_image("expiree", None, &image)
        },
    ]);
    banc.ops().supprimer("jetee", Origine::Application).unwrap();
    assert_eq!(banc.ops().purger_expirees(100).unwrap(), ["expiree"]);
    assert!(
        images::lire(banc.racine(), &image).is_ok(),
        "encore citée par la corbeille"
    );
}

// ---------------------------------------------------------------- D-031 : coffres

fn verrou(sel: &str) -> LockInfo {
    LockInfo {
        salt: sel.into(),
        check: format!("controle-{sel}"),
        biometric: None,
        auto_relock: false,
        iterations: 1,
        extra: Default::default(),
    }
}

/// Coffre `P` ─ sous-dossier `S` ─ note chiffrée `n` ; `n2` chiffrée directement dans `P`.
fn coffre_avec_notes(banc: &Banc) {
    let cle = Cle::aleatoire();
    let chiffree = |id: &str, parent: &str| Item {
        encrypted: Some(
            encoder_blocs(
                &cle,
                &[Block {
                    text: format!("secret inventé {id}"),
                    ..Block::default()
                }],
            )
            .unwrap(),
        ),
        lock_owner_id: Some("P".into()),
        blocks: Vec::new(),
        ..note(id, Some(parent))
    };
    banc.poser(vec![
        Item {
            lock_owner_id: Some("P".into()),
            lock: Some(verrou("sel-p")),
            ..dossier("P", None)
        },
        Item {
            lock_owner_id: Some("P".into()),
            ..dossier("S", Some("P"))
        },
        chiffree("n", "S"),
        chiffree("n2", "P"),
    ]);
}

fn parent_de(banc: &Banc, id: &str) -> Option<String> {
    banc.items()
        .into_iter()
        .find(|i| i.id == id)
        .and_then(|i| i.parent_id)
}

#[test]
fn restaurer_dans_son_coffre_meme_ferme() {
    let banc = Banc::nouveau();
    coffre_avec_notes(&banc);
    // Coffre fermé : la note revient sous son parent d'origine, toujours dans P.
    let entree = banc.ops().supprimer("n", Origine::Application).unwrap().id_entree;
    assert_eq!(banc.corbeille().entrees[0].verrou_porteur, Some(verrou("sel-p")));
    banc.ops().restaurer(&entree).unwrap();
    assert_eq!(parent_de(&banc, "n").as_deref(), Some("S"));

    // Parent d'origine parti : directement dans P (jamais chiffrée orpheline à la racine).
    let entree_n = banc.ops().supprimer("n", Origine::Application).unwrap().id_entree;
    banc.ops().supprimer("S", Origine::Application).unwrap();
    banc.ops().restaurer(&entree_n).unwrap();
    let n = banc.items().into_iter().find(|i| i.id == "n").unwrap();
    assert_eq!(
        (n.parent_id.as_deref(), n.lock_owner_id.as_deref()),
        (Some("P"), Some("P"))
    );
}

#[test]
fn coffre_d_origine_parti_ou_change_refus() {
    let banc = Banc::nouveau();
    coffre_avec_notes(&banc);
    let entree_n2 = banc
        .ops()
        .supprimer("n2", Origine::Application)
        .unwrap()
        .id_entree;
    let entree_p = banc.ops().supprimer("P", Origine::Application).unwrap().id_entree;
    let notes = fs::read_to_string(banc.magasin.emplacement().donnees()).unwrap();

    // P est dans la corbeille : refus explicite, l'entrée reste, rien n'est écrit.
    let refus = banc.ops().restaurer(&entree_n2).unwrap_err();
    assert!(matches!(&refus, ErreurCorbeille::PorteurAbsent { porteur } if porteur == "P"));
    assert_eq!(
        refus.to_string(),
        "Restaurez d'abord le dossier protégé d'origine"
    );
    assert_eq!(
        fs::read_to_string(banc.magasin.emplacement().donnees()).unwrap(),
        notes
    );
    assert_eq!(banc.corbeille().entrees.len(), 2);
    assert!(banc.corbeille().entrees.iter().all(|e| e.restauration.is_none()));

    // P restauré d'abord : la note revient dans P.
    banc.ops().restaurer(&entree_p).unwrap();
    banc.ops().restaurer(&entree_n2).unwrap();
    assert_eq!(parent_de(&banc, "n2").as_deref(), Some("P"));

    // Mot de passe de P changé depuis la suppression : refus, l'entrée reste.
    let entree_n = banc.ops().supprimer("n", Origine::Application).unwrap().id_entree;
    banc.magasin
        .modifier(|base| {
            base.iter_mut().find(|i| i.id == "P").unwrap().lock = Some(verrou("autre-sel"));
            Ok::<_, ErreurMagasin>(())
        })
        .unwrap();
    assert!(matches!(
        banc.ops().restaurer(&entree_n),
        Err(ErreurCorbeille::PorteurAbsent { .. })
    ));
    assert!(banc.corbeille().entrees.iter().any(|e| e.id_entree == entree_n));
}

#[test]
fn note_en_clair_dont_le_dossier_est_devenu_coffre() {
    // Note en clair supprimée de `D`, puis `D` devient un coffre : elle n'en héritait pas, elle
    // revient à la racine, en clair, sans violer D-028.
    let banc = Banc::nouveau();
    banc.poser(vec![dossier("D", None), note("c", Some("D"))]);
    let entree = banc.ops().supprimer("c", Origine::Application).unwrap().id_entree;
    banc.magasin
        .modifier(|base| {
            let d = base.iter_mut().find(|i| i.id == "D").unwrap();
            d.lock = Some(verrou("sel-d"));
            d.lock_owner_id = Some("D".into());
            Ok::<_, ErreurMagasin>(())
        })
        .unwrap();
    banc.ops().restaurer(&entree).unwrap();
    let c = banc.items().into_iter().find(|i| i.id == "c").unwrap();
    assert_eq!((c.parent_id, c.lock_owner_id), (None, None));
}

/// Une note temporaire restaurée après son échéance reste : la purge suivante (une minute plus
/// tard) l'effacerait définitivement alors que l'utilisateur vient de la redemander.
#[test]
fn restaurer_apres_l_echeance_rend_l_element_permanent() {
    let banc = Banc::nouveau();
    let a_venir = maintenant_ms() + 3_600_000;
    banc.poser(vec![
        Item {
            expires_at: Some(10),
            ..note("echue", None)
        },
        Item {
            expires_at: Some(10),
            ..dossier("D", None)
        },
        note("dedans", Some("D")),
        Item {
            expires_at: Some(a_venir),
            ..note("encore", None)
        },
    ]);
    for id in ["echue", "D", "encore"] {
        let entree = banc.ops().supprimer(id, Origine::Application).unwrap().id_entree;
        banc.ops().restaurer(&entree).unwrap();
    }
    assert_eq!(
        banc.ops().purger_expirees(maintenant_ms()).unwrap(),
        Vec::<String>::new(),
        "rien de ce qui vient d'être restauré n'est effacé"
    );
    let items = banc.items();
    let echeance = |id: &str| items.iter().find(|i| i.id == id).unwrap().expires_at;
    assert_eq!((echeance("echue"), echeance("D")), (None, None));
    assert!(items.iter().any(|i| i.id == "dedans"));
    assert_eq!(
        echeance("encore"),
        Some(a_venir),
        "une échéance à venir est gardée"
    );
}

/// `config.json` illisible : la durée choisie est inconnue, rien n'est effacé (l'effacement est
/// définitif, et la durée par défaut peut être plus courte que celle choisie).
#[test]
fn config_illisible_la_corbeille_n_est_pas_purgee() {
    let banc = Banc::nouveau();
    banc.poser(vec![note("n", None)]);
    banc.ops().supprimer("n", Origine::Application).unwrap();
    fs::write(banc.magasin.emplacement().config(), "{").unwrap();
    let dans_45_jours = maintenant_ms() + 45 * 86_400_000;
    assert_eq!(
        banc.ops().purger_corbeille_selon_config(dans_45_jours).unwrap(),
        0
    );
    assert_eq!(banc.corbeille().entrees.len(), 1);
}

/// `config.json` illisible, réécrit au même lancement (nouveautés vues) sans la durée
/// choisie : la purge suivante ne la devine pas plus courte, elle prend la plus longue des réglages.
#[test]
fn config_illisible_puis_reecrite_la_corbeille_garde_la_duree_la_plus_longue() {
    let banc = Banc::nouveau();
    banc.poser(vec![note("n", None)]);
    banc.ops().supprimer("n", Origine::Application).unwrap();
    let config = banc.magasin.emplacement().config();
    fs::write(&config, r#"{"corbeilleJours": 90, "them"#).unwrap();
    let dans = |jours: i64| maintenant_ms() + jours * 86_400_000;
    assert_eq!(banc.ops().purger_corbeille_selon_config(dans(200)).unwrap(), 0);
    banc.magasin
        .modifier_fichier(|config: &mut Config| {
            config.version_nouveautes_vue = Some("1".into());
            Ok::<_, ErreurMagasin>(())
        })
        .unwrap();
    assert_eq!(banc.ops().purger_corbeille_selon_config(dans(45)).unwrap(), 0);
    let lue = banc.magasin.lire_fichier::<Config>().unwrap().valeur;
    assert_eq!(lue.corbeille_jours, 90);
    assert_eq!(banc.ops().purger_corbeille_selon_config(dans(91)).unwrap(), 1);
    // Première installation, sans fichier : la durée par défaut.
    fs::remove_file(&config).unwrap();
    assert_eq!(
        banc.magasin
            .lire_fichier::<Config>()
            .unwrap()
            .valeur
            .corbeille_jours,
        30
    );
}
