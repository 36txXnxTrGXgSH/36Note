//! Moteur de décision (FR-077) : la table, case par case. Données inventées.

use std::fs;

use note36_core::corbeille::Origine;
use note36_core::magasin::{Emplacement, ErreurMagasin, Magasin};
use note36_core::modele::{Block, ItemType, LockInfo};
use note36_core::operations::Operations;
use note36_core::trousseau::Trousseau;
use serde_json::Map;

use super::*;
use crate::registre::Accord;

fn note(id: &str, texte: &str) -> Item {
    Item {
        id: id.into(),
        title: format!("Note {id}"),
        updated_at: 1_000,
        blocks: vec![Block {
            id: format!("b-{id}"),
            text: texte.into(),
            ..Block::default()
        }],
        ..Item::default()
    }
}

fn dossier(id: &str, parent: Option<&str>) -> Item {
    Item {
        id: id.into(),
        parent_id: parent.map(str::to_owned),
        genre: ItemType::Folder,
        title: format!("Dossier {id}"),
        ..Item::default()
    }
}

fn dans(mut item: Item, parent: &str) -> Item {
    item.parent_id = Some(parent.into());
    item
}

/// Registre du dernier accord sur ces éléments.
fn registre(accordes: &[&Item]) -> Registre {
    let mut r = Registre::default();
    for item in accordes {
        r.elements.insert(
            item.id.clone(),
            Accord {
                empreinte: empreinte(item),
                accord_le: 500,
                avant: Vec::new(),
                extra: Map::new(),
            },
        );
    }
    r
}

fn aucun() -> BTreeSet<String> {
    BTreeSet::new()
}

fn avis(id: &str) -> BTreeSet<String> {
    BTreeSet::from([id.to_owned()])
}

/// Une seule case de la table : `local` / `distant` présents ou non, registre connu ou non.
fn case(
    base: Option<&Item>,
    local: Option<&Item>,
    distant: Option<&Item>,
    avis_locaux: BTreeSet<String>,
    avis_distants: BTreeSet<String>,
) -> Action {
    let registre = base.map_or_else(Registre::default, |b| registre(&[b]));
    let local: Vec<Item> = local.into_iter().cloned().collect();
    let distant: Vec<Item> = distant.into_iter().cloned().collect();
    decider(&local, &distant, &registre, &avis_locaux, &avis_distants).action("n1")
}

// ------------------------------------------------------------ registre connu

#[test]
fn connu_inchange_des_deux_cotes_rien() {
    let base = note("n1", "accord");
    assert_eq!(
        case(Some(&base), Some(&base), Some(&base), aucun(), aucun()),
        Action::Rien
    );
}

#[test]
fn connu_modifie_sur_le_pc_copie_vers_la_source() {
    let base = note("n1", "accord");
    let pc = note("n1", "modifié sur le PC");
    assert_eq!(
        case(Some(&base), Some(&pc), Some(&base), aucun(), aucun()),
        Action::CopierVersDistant
    );
}

#[test]
fn connu_modifie_sur_la_source_copie_vers_le_pc() {
    let base = note("n1", "accord");
    let tel = note("n1", "modifié sur le téléphone");
    assert_eq!(
        case(Some(&base), Some(&base), Some(&tel), aucun(), aucun()),
        Action::CopierVersLocal
    );
}

#[test]
fn connu_modifie_pareil_des_deux_cotes_rien() {
    let base = note("n1", "accord");
    let pareil = note("n1", "même modification");
    assert_eq!(
        case(Some(&base), Some(&pareil), Some(&pareil), aucun(), aucun()),
        Action::Rien
    );
}

#[test]
fn connu_modifie_differemment_des_deux_cotes_conflit() {
    let base = note("n1", "accord");
    assert_eq!(
        case(
            Some(&base),
            Some(&note("n1", "PC")),
            Some(&note("n1", "téléphone")),
            aucun(),
            aucun()
        ),
        Action::Conflit(TypeConflit::ModifieDesDeuxCotes)
    );
}

#[test]
fn connu_supprime_sur_le_pc_inchange_la_bas_suppression_propagee() {
    let base = note("n1", "accord");
    assert_eq!(
        case(Some(&base), None, Some(&base), avis("n1"), aucun()),
        Action::SupprimerDistant
    );
    // Le registre suffit, même sans avis (avis purgé après 180 jours).
    assert_eq!(
        case(Some(&base), None, Some(&base), aucun(), aucun()),
        Action::SupprimerDistant
    );
}

#[test]
fn connu_supprime_sur_le_pc_modifie_la_bas_conflit() {
    let base = note("n1", "accord");
    assert_eq!(
        case(
            Some(&base),
            None,
            Some(&note("n1", "modifié")),
            avis("n1"),
            aucun()
        ),
        Action::Conflit(TypeConflit::SupprimeIciModifieLaBas)
    );
}

#[test]
fn connu_inchange_ici_supprime_la_bas_suppression_propagee() {
    let base = note("n1", "accord");
    assert_eq!(
        case(Some(&base), Some(&base), None, aucun(), avis("n1")),
        Action::SupprimerLocal
    );
    assert_eq!(
        case(Some(&base), Some(&base), None, aucun(), aucun()),
        Action::SupprimerLocal
    );
}

#[test]
fn connu_modifie_ici_supprime_la_bas_conflit() {
    let base = note("n1", "accord");
    assert_eq!(
        case(
            Some(&base),
            Some(&note("n1", "modifié")),
            None,
            aucun(),
            avis("n1")
        ),
        Action::Conflit(TypeConflit::ModifieIciSupprimeLaBas)
    );
}

#[test]
fn connu_supprime_des_deux_cotes_rien() {
    let base = note("n1", "accord");
    let plan = decider(&[], &[], &registre(&[&base]), &avis("n1"), &avis("n1"));
    assert_eq!(plan.action("n1"), Action::Rien);
    assert_eq!(plan.compteurs(), Compteurs::default());
}

// ------------------------------------------------------------ sans accord (première synchro)

#[test]
fn inconnu_identiques_des_deux_cotes_accord() {
    let n = note("n1", "pareil");
    assert_eq!(case(None, Some(&n), Some(&n), aucun(), aucun()), Action::Rien);
}

#[test]
fn inconnu_differents_des_deux_cotes_conflit() {
    assert_eq!(
        case(
            None,
            Some(&note("n1", "PC")),
            Some(&note("n1", "téléphone")),
            aucun(),
            aucun()
        ),
        Action::Conflit(TypeConflit::CreeDesDeuxCotesDifferent)
    );
}

#[test]
fn inconnu_present_sur_le_pc_seul_copie() {
    assert_eq!(
        case(None, Some(&note("n1", "x")), None, aucun(), aucun()),
        Action::CopierVersDistant
    );
}

#[test]
fn inconnu_present_sur_le_pc_supprime_la_bas_conflit() {
    assert_eq!(
        case(None, Some(&note("n1", "x")), None, aucun(), avis("n1")),
        Action::Conflit(TypeConflit::ModifieIciSupprimeLaBas)
    );
}

#[test]
fn inconnu_present_sur_la_source_seule_copie() {
    assert_eq!(
        case(None, None, Some(&note("n1", "x")), aucun(), aucun()),
        Action::CopierVersLocal
    );
}

#[test]
fn inconnu_present_la_bas_supprime_ici_conflit() {
    assert_eq!(
        case(None, None, Some(&note("n1", "x")), avis("n1"), aucun()),
        Action::Conflit(TypeConflit::SupprimeIciModifieLaBas)
    );
}

#[test]
fn inconnu_absent_des_deux_cotes_rien() {
    let plan = decider(&[], &[], &Registre::default(), &avis("n1"), &avis("n1"));
    assert_eq!(plan.action("n1"), Action::Rien);
    assert!(plan.decisions.is_empty());
}

// ------------------------------------------------------------ propriétés du plan

#[test]
fn les_dates_n_interviennent_jamais() {
    let base = note("n1", "accord");
    let mut pc = note("n1", "modifié sur le PC");
    let mut tel = note("n2", "accord 2");
    let base2 = tel.clone();
    tel.blocks[0].text = "modifié sur le téléphone".into();

    // Dates « logiques »…
    pc.updated_at = 9_000;
    tel.updated_at = 8_000;
    let plan = decider(
        &[pc.clone(), base2.clone()],
        &[base.clone(), tel.clone()],
        &registre(&[&base, &base2]),
        &aucun(),
        &aucun(),
    );
    // … puis inversées, plus anciennes que le dernier accord : même plan.
    pc.updated_at = 1;
    tel.updated_at = 2;
    let inverse = decider(
        &[pc, base2.clone()],
        &[base.clone(), tel],
        &registre(&[&base, &base2]),
        &aucun(),
        &aucun(),
    );
    assert_eq!(plan.action("n1"), Action::CopierVersDistant);
    assert_eq!(plan.action("n2"), Action::CopierVersLocal);
    assert_eq!(plan, inverse);
}

#[test]
fn premiere_synchro() {
    let pareil = note("p", "même texte");
    let local = [pareil.clone(), note("d", "version PC"), note("pc-seul", "x")];
    let distant = [pareil, note("d", "version téléphone"), note("tel-seul", "y")];
    let plan = decider(&local, &distant, &Registre::default(), &aucun(), &aucun());
    assert_eq!(plan.action("p"), Action::Rien);
    assert_eq!(
        plan.action("d"),
        Action::Conflit(TypeConflit::CreeDesDeuxCotesDifferent)
    );
    assert_eq!(plan.action("pc-seul"), Action::CopierVersDistant);
    assert_eq!(plan.action("tel-seul"), Action::CopierVersLocal);
    assert_eq!(
        plan.compteurs(),
        Compteurs {
            vers_pc: 1,
            vers_source: 1,
            supprimees: 0,
            conflits: 1
        }
    );
}

#[test]
fn parent_copie_d_abord() {
    // Un dossier et sa sous-arborescence créés sur le PC : parents avant enfants.
    let local = [
        dans(note("a-note", "x"), "z-sous"),
        dossier("z-sous", Some("m-racine")),
        dossier("m-racine", None),
    ];
    let plan = decider(&local, &[], &Registre::default(), &aucun(), &aucun());
    assert_eq!(plan.copies_ordonnees(true), ["m-racine", "z-sous", "a-note"]);
    assert!(plan.copies_ordonnees(false).is_empty());
    assert!(plan.decisions.values().all(|d| !d.a_la_racine));
}

#[test]
fn parent_supprime_l_element_copie_est_rattache_a_la_racine() {
    // Le dossier « classeur » a été supprimé sur le téléphone, pendant qu'une note y était créée
    // sur le PC : la suppression se propage, la note est gardée à la racine.
    let classeur = dossier("classeur", None);
    let nouvelle = dans(note("nouvelle", "écrite sur le PC"), "classeur");
    let plan = decider(
        &[classeur.clone(), nouvelle],
        &[],
        &registre(&[&classeur]),
        &aucun(),
        &avis("classeur"),
    );
    assert_eq!(plan.action("classeur"), Action::SupprimerLocal);
    assert_eq!(plan.action("nouvelle"), Action::CopierVersDistant);
    assert!(plan.decisions["nouvelle"].a_la_racine);

    // Symétrique : dossier supprimé sur le PC, note créée dedans sur le téléphone.
    let tel = dans(note("tel", "écrite sur le téléphone"), "classeur");
    let plan = decider(
        &[],
        &[classeur.clone(), tel],
        &registre(&[&classeur]),
        &avis("classeur"),
        &aucun(),
    );
    assert_eq!(plan.action("classeur"), Action::SupprimerDistant);
    assert!(plan.decisions["tel"].a_la_racine);

    // Parent présent de l'autre côté et gardé : pas de rattachement.
    let gardee = dans(note("g", "x"), "classeur");
    let plan = decider(
        &[classeur.clone(), gardee],
        std::slice::from_ref(&classeur),
        &registre(&[&classeur]),
        &aucun(),
        &aucun(),
    );
    assert!(!plan.decisions["g"].a_la_racine);
}

#[test]
fn copier_sans_demander_ou_tout_passer_en_revue() {
    let base = note("m", "accord");
    let local = [note("m", "modifiée"), note("nouvelle", "x"), note("c", "PC")];
    let distant = [base.clone(), note("c", "téléphone")];
    let plan = decider(&local, &distant, &registre(&[&base]), &aucun(), &aucun());
    assert_eq!(plan.automatiques(true), ["m", "nouvelle"]);
    assert_eq!(plan.a_revoir(true), ["c"]);
    assert!(plan.automatiques(false).is_empty());
    assert_eq!(plan.a_revoir(false), ["c", "m", "nouvelle"]);
    assert_eq!(plan.compteurs().vers_source, 2);
    assert_eq!(plan.compteurs().conflits, 1);
}

#[test]
fn conflit_sur_un_element_protege_signale() {
    let coffre = Item {
        lock: Some(
            serde_json::from_value::<LockInfo>(serde_json::json!({"salt": "c2Vs", "check": "Y2hr"})).unwrap(),
        ),
        lock_owner_id: Some("coffre".into()),
        ..dossier("coffre", None)
    };
    let chiffree = |charge: &str| Item {
        id: "s".into(),
        parent_id: Some("coffre".into()),
        lock_owner_id: Some("coffre".into()),
        encrypted: Some(charge.into()),
        ..Item::default()
    };
    let base = chiffree("Y2hpZmZyZTE=");
    let plan = decider(
        &[coffre.clone(), chiffree("Y2hpZmZyZTI=")],
        &[coffre.clone(), chiffree("Y2hpZmZyZTM=")],
        &registre(&[&coffre, &base]),
        &aucun(),
        &aucun(),
    );
    assert_eq!(
        plan.action("s"),
        Action::Conflit(TypeConflit::ModifieDesDeuxCotes)
    );
    assert!(plan.decisions["s"].protege);
    assert_eq!(
        Versions::de(
            TypeConflit::ModifieDesDeuxCotes,
            Some(&base),
            &chiffree("a"),
            &chiffree("b"),
        ),
        None
    );
}

#[test]
fn fusion_proposee_pour_une_note_en_clair() {
    let mut base = note("n1", "ligne un\nligne deux");
    base.title = "Titre".into();
    let mut pc = base.clone();
    pc.blocks[0].text = "ligne un modifiée\nligne deux".into();
    let mut tel = base.clone();
    tel.blocks[0].text = "ligne un\nligne deux modifiée".into();
    let fusion = Versions::de(TypeConflit::ModifieDesDeuxCotes, Some(&base), &pc, &tel)
        .unwrap()
        .fusionner(&[]);
    assert!(fusion.est_complete());
    assert_eq!(fusion.blocs[0].text, "ligne un modifiée\nligne deux modifiée");
    // Suppression d'un côté, ou dossier : pas de fusion.
    assert_eq!(
        Versions::de(TypeConflit::SupprimeIciModifieLaBas, Some(&base), &pc, &tel),
        None
    );
    let d = dossier("n1", None);
    assert_eq!(Versions::de(TypeConflit::ModifieDesDeuxCotes, None, &d, &d), None);
}

#[test]
fn corbeille_et_fichiers_du_pc_jamais_synchronises() {
    let racine = std::env::temp_dir().join(format!(
        "note36-decision-essai-{}",
        note36_core::modele::nouvel_id()
    ));
    fs::create_dir_all(&racine).unwrap();
    let (magasin, _) = Magasin::ouvrir(Emplacement::dans(&racine)).unwrap();
    let gardee = note("gardee", "reste");
    let jetee = note("jetee", "à la corbeille");
    magasin
        .modifier(|base| {
            base.extend([gardee.clone(), jetee.clone()]);
            Ok::<_, ErreurMagasin>(())
        })
        .unwrap();
    let trousseau = Trousseau::nouveau();
    Operations::new(&magasin, &trousseau)
        .supprimer("jetee", Origine::Application)
        .unwrap();
    fs::write(racine.join("meta-pc.json"), r#"{"inventee": true}"#).unwrap();

    let local = magasin.lire().unwrap();
    let avis_locaux: BTreeSet<String> = note36_core::suppressions::lire(&magasin)
        .unwrap()
        .into_iter()
        .map(|a| a.id)
        .collect();
    let distant = [gardee.clone(), jetee.clone()];
    let plan = decider(
        &local,
        &distant,
        &registre(&[&gardee, &jetee]),
        &avis_locaux,
        &aucun(),
    );
    // L'élément à la corbeille n'est pas renvoyé : sa suppression est propagée.
    assert_eq!(plan.action("jetee"), Action::SupprimerDistant);
    assert_eq!(plan.action("gardee"), Action::Rien);
    // Rien d'autre que des éléments : ni corbeille, ni meta-pc, ni config, ni journal.
    assert_eq!(plan.decisions.keys().collect::<Vec<_>>(), ["gardee", "jetee"]);
    drop(magasin);
    let _ = fs::remove_dir_all(&racine);
}
