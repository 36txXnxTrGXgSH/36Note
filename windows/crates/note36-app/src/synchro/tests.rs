//! Écran de synchronisation (FR-084) : modèle, application, et affichage sans fenêtre contre un
//! côté distant en mémoire. Données inventées, dossier temporaire.

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use note36_core::chiffrement::{Cle, creer_verrou};
use note36_core::empreinte::empreinte;
use note36_core::magasin::{Emplacement, ErreurMagasin, Magasin};
use note36_core::modele::{Block, Item, ItemType, StyleSpan};
use note36_core::operations::Operations;
use note36_core::trousseau::{Trousseau, encoder_blocs};
use note36_sync::registre::{self, Source, TYPE_TELEPHONE};
use note36_sync::synchro::{Distant, Envoi, EtatDistant, Resultat, Retour};

use super::execution::{self, Connexion, Contexte};
use super::modele::{ChoixCarte, Modele};
use super::*;
use crate::mode::Mode;
use crate::onglets::session::SessionRapide;
use crate::theme::Prereglage;
use note36_core::fusion::ChoixPoint;
use note36_sync::decision::TypeConflit;

/// Côté distant en mémoire, partagé avec le test.
#[derive(Default)]
struct Memoire {
    items: BTreeMap<String, Item>,
    /// Copies de conflit d'un service cloud.
    concurrentes: Vec<Item>,
    /// Identifiant d'appareil annoncé (téléphone, D-037).
    appareil: Option<String>,
    /// Appelé (une fois) au début de `etat` : une saisie sur le PC pendant une analyse.
    avant_etat: Option<Box<dyn FnOnce() + Send>>,
}

struct DistantMemoire(Arc<Mutex<Memoire>>);

impl Distant for DistantMemoire {
    fn etat(&mut self) -> Resultat<EtatDistant> {
        let crochet = self.0.lock().unwrap().avant_etat.take();
        if let Some(crochet) = crochet {
            crochet();
        }
        let memoire = self.0.lock().unwrap();
        let mut etat = EtatDistant {
            empreintes: memoire
                .items
                .iter()
                .map(|(id, i)| (id.clone(), empreinte(i)))
                .collect(),
            appareil: memoire.appareil.clone(),
            concurrentes: memoire.concurrentes.clone(),
            ..EtatDistant::default()
        };
        etat.declarer_liste();
        Ok(etat)
    }

    fn lire(&mut self, ids: &[String]) -> Resultat<Vec<Item>> {
        let memoire = self.0.lock().unwrap();
        Ok(ids
            .iter()
            .filter_map(|id| memoire.items.get(id).cloned())
            .collect())
    }

    fn lire_image(&mut self, _id: &str) -> Resultat<Option<String>> {
        Ok(None)
    }

    fn appliquer(&mut self, envoi: &Envoi) -> Resultat<Retour> {
        let mut memoire = self.0.lock().unwrap();
        let mut retour = Retour::default();
        for (item, attendue) in &envoi.ecrire {
            if memoire.items.get(&item.id).map(empreinte) == *attendue {
                memoire.items.insert(item.id.clone(), item.clone());
            } else {
                retour.refuses.insert(item.id.clone(), "modifié".into());
            }
        }
        for (id, attendue) in &envoi.supprimer {
            if memoire.items.get(id).map(empreinte).as_ref() == Some(attendue) {
                memoire.items.remove(id);
            } else {
                retour.refuses.insert(id.clone(), "modifié".into());
            }
        }
        Ok(retour)
    }
}

struct Banc {
    racine: PathBuf,
    contexte: Contexte,
    memoire: Arc<Mutex<Memoire>>,
}

impl Drop for Banc {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.racine);
    }
}

impl Banc {
    fn nouveau() -> Self {
        let racine = std::env::temp_dir().join(format!(
            "note36-ecran-synchro-{}",
            note36_core::modele::nouvel_id()
        ));
        fs::create_dir_all(&racine).unwrap();
        let (magasin, _) = Magasin::ouvrir(Emplacement::dans(&racine)).unwrap();
        let source = Source::nouvelle(TYPE_TELEPHONE, "Téléphone");
        registre::ajouter_source(&magasin, source.clone()).unwrap();
        Banc {
            racine,
            contexte: Contexte {
                magasin: Arc::new(magasin),
                trousseau: Arc::new(Trousseau::nouveau()),
                source: source.id,
            },
            memoire: Arc::new(Mutex::new(Memoire::default())),
        }
    }

    fn connexion(&self) -> Connexion {
        Connexion::Memoire(Box::new(DistantMemoire(Arc::clone(&self.memoire))))
    }

    fn poser(&self, items: Vec<Item>) {
        self.contexte
            .magasin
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

    fn distant(&self, item: Item) {
        self.memoire.lock().unwrap().items.insert(item.id.clone(), item);
    }

    fn analyser(&self) -> execution::Analysee {
        let mut connexion = self.connexion();
        connexion
            .avec_distant(|d| execution::analyser(&self.contexte.magasin, &self.contexte.source, d))
            .unwrap()
    }

    fn modele(&self, analysee: &execution::Analysee) -> Modele {
        Modele::construire(
            &analysee.analyse,
            &analysee.local,
            &analysee.accords,
            &analysee.bases,
            &self.contexte.trousseau,
            "Téléphone",
            analysee.analyse_le,
        )
    }

    fn appliquer(&self, analysee: &execution::Analysee, modele: &Modele) -> modele::Resume {
        let mut connexion = self.connexion();
        connexion
            .avec_distant(|d| {
                execution::appliquer(
                    &self.contexte.magasin,
                    &self.contexte.trousseau,
                    &analysee.analyse,
                    &modele.choix_moteur(),
                    modele.suppressions_confirmees,
                    d,
                )
            })
            .unwrap()
    }

    fn local(&self, id: &str) -> Option<Item> {
        self.contexte
            .magasin
            .lire()
            .unwrap()
            .iter()
            .find(|i| i.id == id)
            .cloned()
    }
}

fn note(id: &str, lignes: &[&str], modifiee: i64) -> Item {
    Item {
        id: id.into(),
        title: format!("Note {id}"),
        updated_at: modifiee,
        blocks: lignes
            .iter()
            .enumerate()
            .map(|(n, t)| Block {
                id: format!("b{n}"),
                text: (*t).into(),
                ..Block::default()
            })
            .collect(),
        ..Item::default()
    }
}

/// Synchronise une première fois (accord commun), puis crée un conflit sur `n1`.
fn banc_avec_conflit() -> Banc {
    let banc = Banc::nouveau();
    banc.poser(vec![note("n1", &["commun", "fin"], 1), note("n2", &["autre"], 1)]);
    let analysee = banc.analyser();
    let modele = banc.modele(&analysee);
    banc.appliquer(&analysee, &modele);
    banc.poser(vec![note("n1", &["commun", "fin", "ajout PC"], 5)]);
    banc.distant(note("n1", &["changé tel", "fin"], 9));
    banc
}

#[test]
fn compteurs_carte_et_differences() {
    let banc = banc_avec_conflit();
    banc.poser(vec![note("n3", &["nouvelle du PC"], 6)]);
    banc.distant(note("t1", &["nouvelle du téléphone"], 7));
    let analysee = banc.analyser();
    let modele = banc.modele(&analysee);
    assert_eq!(modele.en_tete(), "Toute la base ↔ Téléphone");
    assert_eq!(modele.compteurs.vers_pc, 1);
    assert_eq!(modele.compteurs.vers_source, 1);
    assert_eq!(modele.compteurs.conflits, 1);
    let carte = &modele.cartes[0];
    assert_eq!(carte.titre, "Note n1");
    assert_eq!(carte.pastille("Téléphone"), "Modifiée des deux côtés");
    assert!(carte.dernier_accord.is_some());
    assert!(carte.distant.plus_recente && !carte.pc.plus_recente);
    let lignes_pc = carte.pc.lignes.as_ref().unwrap();
    assert!(lignes_pc.iter().any(|l| l.texte == "ajout PC" && l.differente));
    assert!(lignes_pc.iter().any(|l| l.texte == "fin" && !l.differente));
    // Fusion à trois voies avec la base du registre : complète, donc permise.
    assert!(carte.fusion_possible(), "{:?}", carte.fusion);
    assert!(carte.apercu_fusion().unwrap().iter().any(|l| l == "ajout PC"));
}

#[test]
fn appliquer_desactive_tant_qu_un_conflit_n_a_pas_de_choix() {
    let banc = banc_avec_conflit();
    let analysee = banc.analyser();
    let mut modele = banc.modele(&analysee);
    assert!(!modele.peut_appliquer());
    modele.choisir("n1", ChoixCarte::Fusionner);
    assert!(modele.peut_appliquer());
    let resume = banc.appliquer(&analysee, &modele);
    assert_eq!(resume.conflits_resolus, 1);
    let local = banc.local("n1").unwrap();
    let textes: Vec<&str> = local.blocks.iter().map(|b| b.text.as_str()).collect();
    assert_eq!(textes, ["changé tel", "fin", "ajout PC"]);
    assert_eq!(
        empreinte(&local),
        empreinte(&banc.memoire.lock().unwrap().items["n1"])
    );
}

#[test]
fn passages_differents_choisis_un_par_un() {
    let banc = Banc::nouveau();
    banc.poser(vec![note("n1", &["commun"], 1)]);
    let analysee = banc.analyser();
    banc.appliquer(&analysee, &banc.modele(&analysee));
    banc.poser(vec![note("n1", &["version PC"], 5)]);
    banc.distant(note("n1", &["version téléphone"], 6));
    let analysee = banc.analyser();
    let mut modele = banc.modele(&analysee);
    let libelles = Libelles::synchro("Téléphone", true);
    let carte = &mut modele.cartes[0];
    let passages = carte.passages_a_choisir(&libelles);
    assert_eq!(passages.len(), 1);
    assert_eq!(
        (passages[0].distant.as_str(), passages[0].pc.as_str()),
        ("version téléphone", "version PC")
    );
    // D'office, rien n'est perdu ; puis l'un, puis l'autre.
    assert_eq!(
        carte.apercu_fusion().unwrap(),
        ["version téléphone", "version PC"]
    );
    carte.choisir_passage(0, ChoixPoint::Telephone);
    assert_eq!(carte.apercu_fusion().unwrap(), ["version téléphone"]);
    carte.choisir_passage(0, ChoixPoint::Pc);
    assert_eq!(carte.apercu_fusion().unwrap(), ["version PC"]);
    carte.choisir_passage(7, ChoixPoint::Pc);
    modele.choisir("n1", ChoixCarte::Fusionner);
    assert!(modele.peut_appliquer());
    modele.choisir("n1", ChoixCarte::GarderLesDeux);
    let resume = banc.appliquer(&analysee, &modele);
    assert_eq!((resume.conflits_resolus, resume.mises_de_cote), (1, 0));
    assert!(
        banc.contexte
            .magasin
            .lire()
            .unwrap()
            .iter()
            .any(|i| i.title == "Note n1 (PC)")
    );
}

#[test]
fn note_protegee_rien_d_affiche_sans_deverrouillage() {
    let banc = Banc::nouveau();
    let (verrou, cle): (_, Cle) = creer_verrou("mot de passe inventé").unwrap();
    let coffre = Item {
        id: "coffre".into(),
        genre: ItemType::Folder,
        title: "Coffre".into(),
        lock: Some(verrou),
        lock_owner_id: Some("coffre".into()),
        ..Item::default()
    };
    let secrete = |texte: &str, date: i64| Item {
        id: "secrete".into(),
        parent_id: Some("coffre".into()),
        title: "Secrète".into(),
        lock_owner_id: Some("coffre".into()),
        updated_at: date,
        encrypted: Some(encoder_blocs(&cle, &note("x", &[texte], 0).blocks).unwrap()),
        ..Item::default()
    };
    banc.poser(vec![coffre.clone(), secrete("secret commun", 1)]);
    let analysee = banc.analyser();
    banc.appliquer(&analysee, &banc.modele(&analysee));
    banc.poser(vec![secrete("secret du PC", 5)]);
    banc.distant(secrete("secret du téléphone", 6));

    let analysee = banc.analyser();
    let modele = banc.modele(&analysee);
    let carte = &modele.cartes[0];
    assert!(carte.protegee && carte.verrouillee);
    assert!(carte.pc.lignes.is_none() && carte.distant.lignes.is_none());
    assert!(carte.fusion.is_none() && carte.apercu_fusion().is_none());
    assert_eq!(
        carte.choix_permis(),
        [
            ChoixCarte::GarderDistant,
            ChoixCarte::GarderPc,
            ChoixCarte::GarderLesDeux
        ]
    );
    let rendu = format!("{modele:?}");
    assert!(
        !rendu.contains("secret du"),
        "aucun contenu protégé dans le modèle"
    );

    // Déverrouillé : comparaison possible.
    banc.contexte.trousseau.ouvrir("coffre", cle);
    let ouverte = modele::carte(
        "secrete",
        carte.conflit,
        analysee.local.iter().find(|i| i.id == "secrete"),
        analysee.analyse.distants.get("secrete"),
        carte.dernier_accord,
        analysee.bases.get("secrete"),
        &banc.contexte.trousseau,
    );
    assert!(!ouverte.verrouillee);
    assert_eq!(ouverte.pc.lignes.as_ref().unwrap()[0].texte, "secret du PC");
}

#[test]
fn suppressions_massives_a_confirmer() {
    let banc = Banc::nouveau();
    banc.poser((0..10).map(|n| note(&format!("n{n}"), &["x"], 1)).collect());
    let analysee = banc.analyser();
    banc.appliquer(&analysee, &banc.modele(&analysee));
    for n in 0..3 {
        banc.memoire.lock().unwrap().items.remove(&format!("n{n}"));
    }
    // Sans avis, une disparition est une suppression de l'autre côté seulement si le registre la
    // connaît : 3 sur 10, au moins 3 et plus de 20 % (D-035).
    let analysee = banc.analyser();
    let mut modele = banc.modele(&analysee);
    assert!(modele.suppressions_massives.is_some());
    let resume = banc.appliquer(&analysee, &modele);
    assert_eq!(resume.supprimees, 0);
    assert_eq!(resume.suppressions_retenues, 3);
    let analysee = banc.analyser();
    modele = banc.modele(&analysee);
    modele.suppressions_confirmees = true;
    assert_eq!(banc.appliquer(&analysee, &modele).supprimees, 3);
    assert!(banc.local("n0").is_none());
}

/// La liste à confirmer nomme les notes, des deux côtés : un identifiant ne dit pas ce qu'on perd.
#[test]
fn suppressions_a_confirmer_nommees_par_leur_titre() {
    let banc = Banc::nouveau();
    let mut notes: Vec<Item> = (0..10).map(|n| note(&format!("n{n}"), &["x"], 1)).collect();
    notes[1].title = String::new();
    notes[5].title = "Recette de gaufres".into();
    banc.poser(notes);
    let analysee = banc.analyser();
    banc.appliquer(&analysee, &banc.modele(&analysee));
    for n in 0..3 {
        banc.memoire.lock().unwrap().items.remove(&format!("n{n}"));
    }
    banc.contexte
        .magasin
        .modifier(|base| {
            base.retain(|i| !["n5", "n6", "n7"].contains(&i.id.as_str()));
            Ok::<_, ErreurMagasin>(())
        })
        .unwrap();
    let analysee = banc.analyser();
    assert_eq!(
        banc.modele(&analysee).lignes_suppressions(),
        [
            "• sur ce PC\u{a0}: Note n0",
            "• sur ce PC\u{a0}: (sans titre)",
            "• sur ce PC\u{a0}: Note n2",
            "• sur téléphone\u{a0}: Recette de gaufres",
            "• sur téléphone\u{a0}: Note n6",
            "• sur téléphone\u{a0}: Note n7",
        ]
    );
}

/// Dossier et note supprimés sur le téléphone, modifiés ici, les deux laissés partir : la note
/// d'abord, sinon le dossier serait gardé parce qu'elle y est encore.
#[test]
fn choix_de_suppression_le_contenu_avant_son_dossier() {
    let banc = Banc::nouveau();
    let dossier = |titre: &str| Item {
        id: "a-dossier".into(),
        genre: ItemType::Folder,
        title: titre.into(),
        ..Item::default()
    };
    let dedans = |texte: &str| Item {
        parent_id: Some("a-dossier".into()),
        ..note("b-note", &[texte], 1)
    };
    banc.poser(vec![
        dossier("Dossier"),
        dedans("commun"),
        note("c", &["reste"], 1),
    ]);
    let analysee = banc.analyser();
    banc.appliquer(&analysee, &banc.modele(&analysee));
    banc.memoire.lock().unwrap().items.retain(|id, _| id == "c");
    banc.poser(vec![dossier("Renommé"), dedans("modifiée ici")]);
    let analysee = banc.analyser();
    let mut modele = banc.modele(&analysee);
    for id in ["a-dossier", "b-note"] {
        modele.choisir(id, ChoixCarte::GarderDistant);
    }
    let resume = banc.appliquer(&analysee, &modele);
    assert!(resume.refuses.is_empty(), "{:?}", resume.refuses);
    assert!(banc.local("a-dossier").is_none() && banc.local("b-note").is_none());
}

// ------------------------------------------------------------------ notes en double (D-066)

fn titree(id: &str, titre: &str, lignes: &[&str], date: i64) -> Item {
    Item {
        title: titre.into(),
        ..note(id, lignes, date)
    }
}

/// Deux « Courses » écrites chacune de leur côté, et deux « Idée » identiques.
fn banc_avec_doubles() -> Banc {
    let banc = Banc::nouveau();
    banc.poser(vec![
        titree("pc-c", "Courses", &["Pain", "Lait"], 5),
        titree("pc-i", "Idée", &["la même"], 1),
    ]);
    banc.distant(titree("tel-c", "Courses", &["Pain", "Œufs"], 9));
    banc.distant(titree("tel-i", "Idée", &["la même"], 1));
    banc
}

#[test]
fn note_en_double_une_carte_et_quatre_choix() {
    let banc = banc_avec_doubles();
    let analysee = banc.analyser();
    let mut modele = banc.modele(&analysee);
    assert_eq!((modele.cartes.len(), modele.reunis), (1, 1));
    let c = modele.compteurs;
    assert_eq!((c.vers_pc, c.vers_source, c.conflits), (0, 0, 1));
    let carte = &modele.cartes[0];
    assert_eq!(carte.pastille("Téléphone"), "En double");
    assert_eq!(carte.choix_permis().len(), 4);
    let lignes = |c: &Colonne| -> Vec<(String, bool)> {
        let lignes = c.lignes.as_ref().unwrap();
        lignes.iter().map(|l| (l.texte.clone(), l.differente)).collect()
    };
    assert_eq!(lignes(&carte.pc), [("Pain".into(), false), ("Lait".into(), true)]);
    assert_eq!(
        lignes(&carte.distant),
        [("Pain".into(), false), ("Œufs".into(), true)]
    );
    // Fusionnées : le pain une seule fois.
    assert_eq!(carte.apercu_fusion().unwrap(), ["Pain", "Œufs", "Lait"]);
    modele.choisir("tel-c", ChoixCarte::Fusionner);
    let resume = banc.appliquer(&analysee, &modele);
    assert_eq!(
        (resume.conflits_resolus, resume.reunis, resume.doubles),
        (1, 1, 0)
    );
    let mut ids: Vec<String> = (banc.contexte.magasin.lire().unwrap().iter())
        .map(|i| i.id.clone())
        .collect();
    ids.sort();
    assert_eq!(ids, ["tel-c", "tel-i"]);
    assert_eq!(banc.memoire.lock().unwrap().items.len(), 2);
    let blocs = banc.local("tel-c").unwrap().blocks;
    let texte: Vec<&str> = blocs.iter().flat_map(|b| b.text.split('\n')).collect();
    assert_eq!(texte, ["Pain", "Œufs", "Lait"]);
}

#[test]
fn choix_commun_aux_cartes_restantes() {
    let banc = Banc::nouveau();
    for n in 0..4 {
        banc.poser(vec![titree(&format!("pc{n}"), &format!("Note {n}"), &["ici"], 1)]);
        banc.distant(titree(&format!("tel{n}"), &format!("Note {n}"), &["là-bas"], 1));
    }
    let analysee = banc.analyser();
    let mut modele = banc.modele(&analysee);
    assert_eq!(modele.restantes(), 4);
    modele.choisir("tel2", ChoixCarte::GarderPc);
    modele.choisir_pour_le_reste(ChoixCarte::GarderDistant);
    assert_eq!(modele.restantes(), 0);
    assert_eq!(modele.choix["tel2"], ChoixCarte::GarderPc, "un choix fait reste");
    let resume = banc.appliquer(&analysee, &modele);
    assert_eq!((resume.conflits_resolus, resume.mises_de_cote), (4, 4));
    let textes: Vec<String> = (banc.contexte.magasin.lire().unwrap().iter())
        .map(|i| i.blocks[0].text.clone())
        .collect();
    assert_eq!(textes, ["là-bas", "là-bas", "ici", "là-bas"]);
}

/// Doublons laissés par une ancienne synchronisation : triés dans la même fenêtre, puis portés de
/// l'autre côté.
#[test]
fn notes_deja_en_double_triees_puis_synchronisees() {
    let banc = Banc::nouveau();
    let (un, deux) = (
        titree("un", "Courses", &["Pain", "Lait"], 1),
        titree("deux", "Courses", &["Pain", "Œufs"], 2),
    );
    banc.poser(vec![un.clone(), deux.clone()]);
    banc.distant(un);
    banc.distant(deux);
    let ctx = egui::Context::default();
    let mut ecran = EcranSynchro::default();
    ecran.ouvrir(banc.contexte.clone(), banc.connexion(), "Téléphone", &ctx);
    attendre(&ctx, &mut ecran, |e| matches!(e.phase, Phase::Revue { .. }));
    assert_eq!(ecran.doubles, 1);
    ecran.voir_doubles();
    image(&ctx, &mut ecran);
    let Phase::Doubles { modele, .. } = &mut ecran.phase else {
        panic!("tri des doubles attendu")
    };
    let id = modele.cartes[0].id.clone();
    assert!(
        modele.cartes[0]
            .consequence(ChoixCarte::GarderPc, &Libelles::doubles())
            .contains("corbeille")
    );
    modele.choisir(&id, ChoixCarte::Fusionner);
    let Phase::Doubles { paires, modele } = std::mem::replace(&mut ecran.phase, Phase::Fermee) else {
        unreachable!()
    };
    ecran.trancher_doubles(paires, &modele, &ctx);
    attendre(&ctx, &mut ecran, |e| matches!(e.phase, Phase::Revue { .. }));
    assert_eq!(ecran.doubles, 0);
    let Phase::Revue { analysee, modele } = &ecran.phase else {
        unreachable!()
    };
    let c = modele.compteurs;
    assert_eq!(
        (c.vers_source, c.supprimees, c.conflits),
        (0, 0, 2),
        "{:?}",
        modele.cartes
    );
    assert!(analysee.analyse.reunions.is_empty());
}

/// Onglet ouvert, texte pas encore écrit : la note est réunie à son double, l'onglet et le texte
/// restent.
#[test]
fn onglet_ouvert_suit_sa_note_reunie() {
    let banc = Banc::nouveau();
    let magasin = Arc::clone(&banc.contexte.magasin);
    let ops = note36_core::operations::Operations::new(&magasin, &banc.contexte.trousseau);
    let id = ops.creer_note_rapide("Courses\npain").unwrap();
    let ici = banc.local(&id).unwrap();
    let dossier = banc.local(ici.parent_id.as_deref().unwrap()).unwrap();
    // Le même dossier et la même note, créés sur le téléphone.
    banc.distant(Item {
        id: "tel-dossier".into(),
        ..dossier
    });
    banc.distant(Item {
        id: "tel-note".into(),
        parent_id: Some("tel-dossier".into()),
        ..ici
    });
    let debut = Instant::now();
    let mut session = loop {
        match crate::onglets::session::SessionRapide::ouvrir(&magasin, || {}) {
            Ok(session) => break session,
            Err(_) => {
                assert!(debut.elapsed() < PATIENCE, "session jamais ouverte");
                std::thread::sleep(Duration::from_millis(20));
            }
        }
    };
    session.ouvrir_note(&magasin, &id);
    let bilan = passer(&banc, true);
    assert!(matches!(bilan, BilanFond::Faite { conflits: 0, .. }), "{bilan:?}");
    session.rafraichir(&magasin);
    assert_eq!(session.onglets.actif().unwrap().id, "tel-note");
    assert_eq!(session.dossier, "tel-dossier");
    assert_eq!(session.liste.len(), 1);
    assert!(session.erreur.is_none());
    assert_eq!(magasin.lire().unwrap().len(), 2);
}

fn image(ctx: &egui::Context, ecran: &mut EcranSynchro) {
    let entree = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1200.0, 900.0),
        )),
        ..Default::default()
    };
    let theme = Prereglage::Sombre.theme(Mode::Complete);
    let _ = ctx.run(entree, |ctx| ecran.afficher(ctx, &theme));
}

/// Borne d'un travail certain dont la durée dépend de la charge de la machine (FR-110) : un
/// échec n'arrive qu'en cas de vrai blocage.
const PATIENCE: Duration = Duration::from_secs(60);

fn attendre(ctx: &egui::Context, ecran: &mut EcranSynchro, fini: impl Fn(&EcranSynchro) -> bool) {
    let debut = Instant::now();
    while !fini(ecran) {
        assert!(debut.elapsed() < PATIENCE, "travail trop long");
        std::thread::sleep(Duration::from_millis(20));
        image(ctx, ecran);
    }
}

#[test]
fn ecran_analyse_revue_plus_tard_sans_rien_ecrire() {
    let banc = banc_avec_conflit();
    let ctx = egui::Context::default();
    let mut ecran = EcranSynchro::default();
    ecran.ouvrir(banc.contexte.clone(), banc.connexion(), "Téléphone", &ctx);
    attendre(&ctx, &mut ecran, |e| matches!(e.phase, Phase::Revue { .. }));
    let avant = banc.local("n1").unwrap();
    ecran.fermer();
    assert!(!ecran.ouverte());
    // D-037 : le contexte (et le trousseau de l'écran, ses clés) est oublié.
    assert!(ecran.contexte.is_none());
    assert_eq!(Arc::strong_count(&banc.contexte.trousseau), 1);
    assert_eq!(banc.local("n1").unwrap(), avant);
    assert_eq!(
        banc.memoire.lock().unwrap().items["n1"].blocks[0].text,
        "changé tel"
    );
}

#[test]
fn copier_sans_demander_memorise_et_applique_sans_revue() {
    let banc = Banc::nouveau();
    banc.poser(vec![note("n1", &["du PC"], 1)]);
    registre::modifier_reglages(&banc.contexte.magasin, |r| r.copier_sans_demander = true).unwrap();
    let ctx = egui::Context::default();
    let mut ecran = EcranSynchro::default();
    ecran.ouvrir(banc.contexte.clone(), banc.connexion(), "Téléphone", &ctx);
    assert!(ecran.copier_sans_demander);
    attendre(&ctx, &mut ecran, |e| matches!(e.phase, Phase::Resume(_)));
    let Phase::Resume(resume) = &ecran.phase else {
        unreachable!()
    };
    assert_eq!(resume.copiees_vers_distant, 1);
    assert!(banc.memoire.lock().unwrap().items.contains_key("n1"));
}

#[test]
fn libelles() {
    assert_eq!(depuis_l_analyse(1_000, 30_000), "analysé à l’instant");
    assert_eq!(depuis_l_analyse(0, 180_000), "analysé il y a 3 min");
    assert_eq!(libelle_distant(true), "le téléphone");
    assert_eq!(libelle_distant(false), "le dossier");
}

// --- Sources (FR-085) ---

use super::sources::{self, EtatSource, SecretsPartages};
use note36_sync::registre::TYPE_DOSSIER;
use note36_sync::secrets::{SecretsEnMemoire, cle_phrase};

fn secrets() -> SecretsPartages {
    Arc::new(SecretsEnMemoire::default())
}

#[test]
fn dossier_ajoute_synchronise_par_l_ecran_puis_retire() {
    let banc = Banc::nouveau();
    let partage = banc.racine.join("partage");
    let secrets = secrets();
    let magasin = &banc.contexte.magasin;
    assert_eq!(
        sources::ajouter_dossier(
            magasin,
            secrets.as_ref(),
            "",
            partage.to_str().unwrap(),
            "phrase inventée",
            "autre"
        )
        .unwrap_err(),
        "Les deux phrases diffèrent"
    );
    let source = sources::ajouter_dossier(
        magasin,
        secrets.as_ref(),
        "",
        partage.to_str().unwrap(),
        "phrase inventée",
        "phrase inventée",
    )
    .unwrap();
    assert_eq!(source.genre, TYPE_DOSSIER);
    assert_eq!(source.nom, "partage");
    assert_eq!(sources::libelle(&source), "Dossier · partage");
    assert!(secrets.lire(&cle_phrase(&source.id)).unwrap().is_some());
    assert_eq!(
        sources::verifier(magasin, secrets.as_ref(), &source),
        EtatSource::Connectee
    );
    // Rejoindre le même dossier avec une autre phrase : refusé.
    assert!(
        sources::ajouter_dossier(
            magasin,
            secrets.as_ref(),
            "Bis",
            partage.to_str().unwrap(),
            "mauvaise",
            "mauvaise"
        )
        .is_err()
    );

    banc.poser(vec![note("n1", &["du PC"], 1)]);
    let contexte = Contexte {
        source: source.id.clone(),
        ..banc.contexte.clone()
    };
    let ctx = egui::Context::default();
    let mut ecran = EcranSynchro::default();
    let (m, s, a) = (Arc::clone(magasin), Arc::clone(&secrets), source.clone());
    ecran.ouvrir_source(
        contexte.clone(),
        move || sources::connexion(&m, s.as_ref(), &a),
        "partage",
        false,
        &ctx,
    );
    attendre(&ctx, &mut ecran, |e| matches!(e.phase, Phase::Revue { .. }));
    let Phase::Revue { modele, .. } = &ecran.phase else {
        unreachable!()
    };
    assert_eq!(modele.compteurs.vers_source, 1);
    assert!(modele.peut_appliquer(), "aucun conflit");
    // « Appliquer » : la même action que le bouton.
    if let Phase::Revue { analysee, modele } = std::mem::replace(&mut ecran.phase, Phase::Fermee) {
        ecran.lancer_application(&analysee, &modele, &ctx);
    }
    attendre(&ctx, &mut ecran, |e| matches!(e.phase, Phase::Resume(_)));
    assert!(ecran.vient_de_finir());
    assert!(
        registre::lire_reglages(magasin)
            .unwrap()
            .dernieres
            .contains_key(&source.id)
    );

    // Seconde analyse : manifeste complet et cohérent, plus rien à faire.
    let mut connexion = sources::connexion(magasin, secrets.as_ref(), &source).unwrap();
    let analysee = connexion
        .avec_distant(|d| execution::analyser(magasin, &source.id, d))
        .unwrap();
    assert_eq!(analysee.analyse.plan.compteurs(), Default::default());

    sources::retirer(magasin, secrets.as_ref(), &source.id).unwrap();
    assert!(secrets.lire(&cle_phrase(&source.id)).unwrap().is_none());
    assert!(
        !registre::lire_reglages(magasin)
            .unwrap()
            .dernieres
            .contains_key(&source.id)
    );
    assert!(
        registre::lire_sources(magasin)
            .unwrap()
            .iter()
            .all(|s| s.id != source.id)
    );
}

#[test]
fn dossier_debranche_gris_et_rien_fait() {
    let banc = Banc::nouveau();
    let secrets = secrets();
    let mut source = Source::nouvelle(TYPE_DOSSIER, "Clé USB");
    source.chemin = Some(banc.racine.join("absent").to_string_lossy().into_owned());
    secrets
        .ecrire(&cle_phrase(&source.id), "phrase inventée")
        .unwrap();
    let magasin = &banc.contexte.magasin;
    assert_eq!(
        sources::verifier(magasin, secrets.as_ref(), &source),
        EtatSource::NonBranchee
    );
    let erreur = sources::connexion(magasin, secrets.as_ref(), &source)
        .err()
        .unwrap();
    assert!(erreur.contains("rien n’a été fait"), "{erreur}");
}

#[test]
fn telephone_code_et_adresse_verifies() {
    let banc = Banc::nouveau();
    let secrets = secrets();
    let magasin = &banc.contexte.magasin;
    let ajouter =
        |adresse: &str, code: &str| sources::ajouter_telephone(magasin, secrets.as_ref(), "", adresse, code);
    assert_eq!(
        ajouter("127.0.0.1:8037", "12a456").unwrap_err(),
        "Le code affiché sur le téléphone a six chiffres"
    );
    assert!(
        ajouter("pas une adresse", "123456")
            .unwrap_err()
            .contains("adresse")
    );
    // Port fermé : injoignable, rien n'est déclaré ni gardé (le banc a déjà sa source).
    assert!(
        ajouter("127.0.0.1:1", "123456")
            .unwrap_err()
            .contains("injoignable")
    );
    assert_eq!(registre::lire_sources(magasin).unwrap().len(), 1);
    // Une source téléphone sans jeton : son code est à saisir (D-057).
    let mut source = Source::nouvelle(TYPE_TELEPHONE, "Téléphone");
    source.adresse = Some(sources::adresse_cable());
    assert_eq!(sources::libelle(&source), "Téléphone · câble USB");
    assert_eq!(
        sources::verifier(magasin, secrets.as_ref(), &source),
        EtatSource::SecretASaisir("Code du téléphone à saisir".into())
    );
    source.adresse = Some("192.168.1.20:8037".into());
    assert_eq!(sources::libelle(&source), "Téléphone · Wi-Fi");
}

// --- Tâche de fond et état (FR-109) ---

use super::fond::{self, BilanFond, Resume};

fn passer(banc: &Banc, copier: bool) -> BilanFond {
    let mut connexion = banc.connexion();
    connexion
        .avec_distant(|d| {
            fond::passer(
                &banc.contexte.magasin,
                &Trousseau::nouveau(),
                &banc.contexte.source,
                d,
                copier,
            )
        })
        .unwrap()
}

#[test]
fn fond_sans_copier_sans_demander_n_ecrit_rien() {
    let banc = banc_avec_conflit();
    banc.distant(note("t1", &["du téléphone"], 7));
    let bilan = passer(&banc, false);
    assert_eq!(
        bilan,
        BilanFond::Faite {
            appliques: 0,
            conflits: 1,
            a_revoir: 1,
            suppressions_retenues: 0,
            refuses: 0
        }
    );
    assert!(banc.local("t1").is_none());
    assert!(
        !registre::lire_reglages(&banc.contexte.magasin)
            .unwrap()
            .dernieres
            .contains_key(&banc.contexte.source)
    );
}

#[test]
fn fond_applique_d_un_seul_cote_et_laisse_le_conflit() {
    let banc = banc_avec_conflit();
    banc.distant(note("t1", &["du téléphone"], 7));
    banc.poser(vec![note("n3", &["du PC"], 6)]);
    let avant = banc.local("n1").unwrap();
    let bilan = passer(&banc, true);
    let BilanFond::Faite {
        appliques, conflits, ..
    } = bilan
    else {
        panic!("{bilan:?}")
    };
    assert_eq!((appliques, conflits), (2, 1));
    assert!(banc.local("t1").is_some());
    assert!(banc.memoire.lock().unwrap().items.contains_key("n3"));
    // Le conflit n'est pas touché, des deux côtés.
    assert_eq!(banc.local("n1").unwrap(), avant);
    assert_eq!(
        banc.memoire.lock().unwrap().items["n1"].blocks[0].text,
        "changé tel"
    );
    assert!(
        registre::lire_reglages(&banc.contexte.magasin)
            .unwrap()
            .dernieres
            .contains_key(&banc.contexte.source)
    );
}

#[test]
fn fond_ne_confirme_jamais_les_suppressions_massives() {
    let banc = Banc::nouveau();
    banc.poser((0..10).map(|n| note(&format!("n{n}"), &["x"], 1)).collect());
    let analysee = banc.analyser();
    banc.appliquer(&analysee, &banc.modele(&analysee));
    for n in 0..4 {
        banc.memoire.lock().unwrap().items.remove(&format!("n{n}"));
    }
    let bilan = passer(&banc, true);
    let BilanFond::Faite {
        suppressions_retenues,
        appliques,
        ..
    } = bilan.clone()
    else {
        panic!("{bilan:?}")
    };
    assert_eq!((suppressions_retenues, appliques), (4, 0));
    assert!(banc.local("n0").is_some());
    assert_eq!(bilan.en_attente(), 4);
}

/// Ce que l'autre côté refuse, et une version en double qui attend un dossier protégé fermé : la
/// barre ne dit pas « Synchronisé ».
#[test]
fn refus_et_copies_en_attente_signales() {
    let banc = Banc::nouveau();
    let (verrou, _): (_, Cle) = creer_verrou("mot de passe inventé").unwrap();
    let coffre = Item {
        id: "coffre".into(),
        genre: ItemType::Folder,
        title: "Coffre".into(),
        lock: Some(verrou),
        lock_owner_id: Some("coffre".into()),
        ..Item::default()
    };
    banc.poser(vec![coffre]);
    let analysee = banc.analyser();
    banc.appliquer(&analysee, &banc.modele(&analysee));
    banc.memoire.lock().unwrap().concurrentes = vec![Item {
        parent_id: Some("coffre".into()),
        ..note("n1", &["en double"], 1)
    }];
    assert_eq!(passer(&banc, true).en_attente(), 1);

    let refus = BilanFond::Faite {
        appliques: 3,
        conflits: 0,
        a_revoir: 0,
        suppressions_retenues: 0,
        refuses: 1,
    };
    let bilans = BTreeMap::from([("s".to_owned(), refus)]);
    assert_eq!(Resume::de(1, false, &bilans, false), Resume::ARevoir(1));
}

/// Le résumé dit pourquoi un élément n'est pas passé, raisons identiques regroupées.
#[test]
fn resume_dit_la_raison_des_refus() {
    let refus = |id: &str, raison: &str| (id.to_owned(), raison.to_owned());
    let resume = modele::Resume {
        refuses: vec![
            refus("a", "Titre invalide"),
            refus("b", "trop volumineux"),
            refus("c", "Titre invalide"),
        ],
        ..modele::Resume::default()
    };
    let lignes = resume.lignes("Téléphone");
    assert_eq!(
        lignes[4..],
        [
            "2 élément(s) non synchronisé(s)\u{a0}: Titre invalide",
            "1 élément(s) non synchronisé(s)\u{a0}: trop volumineux",
        ]
    );
}

#[test]
fn resume_de_l_etat() {
    let faite = |conflits, a_revoir| BilanFond::Faite {
        appliques: 0,
        conflits,
        a_revoir,
        suppressions_retenues: 0,
        refuses: 0,
    };
    let bilans = |b: Vec<BilanFond>| -> BTreeMap<String, BilanFond> {
        b.into_iter()
            .enumerate()
            .map(|(n, b)| (n.to_string(), b))
            .collect()
    };
    assert_eq!(
        Resume::de(0, false, &BTreeMap::new(), false).libelle(),
        "Pas de synchronisation"
    );
    assert_eq!(
        Resume::de(1, true, &BTreeMap::new(), false).libelle(),
        "Synchronisation…"
    );
    assert_eq!(
        Resume::de(2, false, &bilans(vec![faite(0, 0), faite(0, 0)]), false).libelle(),
        "Synchronisé"
    );
    // FR-128 : une source jamais synchronisée.
    assert_eq!(
        Resume::de(2, false, &bilans(vec![faite(0, 0), faite(0, 0)]), true).libelle(),
        "Jamais synchronisé"
    );
    assert_eq!(
        Resume::de(1, false, &BTreeMap::new(), true).libelle(),
        "Jamais synchronisé"
    );
    assert_eq!(
        Resume::de(2, false, &bilans(vec![faite(2, 0), faite(0, 3)]), false).libelle(),
        "Conflits (2)"
    );
    assert_eq!(
        Resume::de(1, false, &bilans(vec![faite(0, 3)]), false).libelle(),
        "À revoir (3)"
    );
    assert_eq!(
        Resume::de(
            2,
            false,
            &bilans(vec![BilanFond::NonBranchee, BilanFond::NonBranchee]),
            false
        )
        .libelle(),
        "Hors ligne"
    );
    assert_eq!(
        Resume::de(
            2,
            false,
            &bilans(vec![faite(0, 0), BilanFond::Erreur("x".into())]),
            false
        ),
        Resume::Erreur
    );
    // D-057 : une source dont le code ou la phrase est à saisir.
    let a_saisir = || BilanFond::SecretASaisir("Phrase du dossier à saisir".into());
    assert_eq!(
        Resume::de(2, false, &bilans(vec![faite(0, 0), a_saisir()]), false).libelle(),
        "Code ou phrase à saisir"
    );
    assert_eq!(
        Resume::de(
            2,
            false,
            &bilans(vec![a_saisir(), BilanFond::Erreur("x".into())]),
            false
        ),
        Resume::Erreur
    );
}

#[test]
fn indicateur_publie_lu_et_clic_pris_une_fois() {
    let ctx = egui::Context::default();
    assert!(indicateur::lire(&ctx).is_none());
    let etat = indicateur::Indicateur {
        pastille: Prereglage::Sombre.theme(Mode::Rapide).succes,
        texte: "Synchronisé".into(),
        infobulle: String::new(),
    };
    indicateur::publier(&ctx, etat.clone());
    assert_eq!(indicateur::lire(&ctx), Some(etat));
    assert!(!indicateur::prendre_clic(&ctx));
    indicateur::cliquer(&ctx);
    assert!(indicateur::prendre_clic(&ctx));
    assert!(!indicateur::prendre_clic(&ctx));
}

#[test]
fn heure_du_jour_ou_date() {
    let maintenant = note36_core::magasin::maintenant_ms();
    assert_eq!(sources::heure(maintenant).len(), 5);
    assert_eq!(sources::heure(0), "01/01/1970 01:00");
}

// ------------------------------------------------------------------ D-037

#[test]
fn modifiee_sur_le_pc_pendant_la_revue_laissee_et_signalee() {
    let banc = Banc::nouveau();
    banc.poser(vec![note("n1", &["commun"], 1)]);
    let analysee = banc.analyser();
    banc.appliquer(&analysee, &banc.modele(&analysee));
    banc.distant(note("n1", &["changé tel"], 9));
    let analysee = banc.analyser();
    let modele = banc.modele(&analysee);
    // Saisie pendant la revue.
    banc.poser(vec![note("n1", &["saisie pendant la revue"], 10)]);
    let resume = banc.appliquer(&analysee, &modele);
    assert_eq!(
        banc.local("n1").unwrap().blocks[0].text,
        "saisie pendant la revue"
    );
    assert_eq!(resume.modifies_depuis_analyse, 1);
    assert!(resume.a_relancer());
    assert!(
        resume
            .lignes("Téléphone")
            .iter()
            .any(|l| l.contains("pendant la revue"))
    );
}

/// FR-112 : un conflit tranché à l'écran et modifié sur le PC pendant la revue n'est compté
/// qu'une fois (il ressort de l'application et de sa résolution).
#[test]
fn conflit_modifie_pendant_la_revue_compte_une_fois_a_l_ecran() {
    let banc = banc_avec_conflit();
    let analysee = banc.analyser();
    let mut modele = banc.modele(&analysee);
    modele.choisir("n1", ChoixCarte::GarderPc);
    banc.poser(vec![note("n1", &["saisie pendant la revue"], 10)]);
    let resume = banc.appliquer(&analysee, &modele);
    assert_eq!(resume.modifies_depuis_analyse, 1);
    assert_eq!(resume.conflits_resolus, 0);
    assert_eq!(
        banc.local("n1").unwrap().blocks[0].text,
        "saisie pendant la revue"
    );
}

/// FR-112 : en tâche de fond, un conflit modifié sur le PC entre l'analyse et l'application
/// reste un seul conflit dans le bilan.
#[test]
fn conflit_modifie_pendant_le_passage_compte_une_fois_en_fond() {
    let banc = banc_avec_conflit();
    let magasin = Arc::clone(&banc.contexte.magasin);
    banc.memoire.lock().unwrap().avant_etat = Some(Box::new(move || {
        magasin
            .modifier(|base| {
                if let Some(n1) = base.iter_mut().find(|i| i.id == "n1") {
                    n1.blocks[0].text = "saisie pendant le passage".into();
                }
                Ok::<_, ErreurMagasin>(())
            })
            .unwrap();
    }));
    let BilanFond::Faite { conflits, .. } = passer(&banc, true) else {
        panic!("bilan")
    };
    assert_eq!(conflits, 1);
}

#[test]
fn autre_telephone_signale_et_rien_applique_en_tache_de_fond() {
    let banc = Banc::nouveau();
    banc.memoire.lock().unwrap().appareil = Some("telephone-a".into());
    banc.poser((0..4).map(|n| note(&format!("n{n}"), &["x"], 1)).collect());
    let analysee = banc.analyser();
    banc.appliquer(&analysee, &banc.modele(&analysee));
    {
        let mut memoire = banc.memoire.lock().unwrap();
        memoire.items.clear();
        memoire.appareil = Some("telephone-b".into());
    }
    let bilan = passer(&banc, true);
    let BilanFond::Faite {
        appliques, a_revoir, ..
    } = bilan
    else {
        panic!("{bilan:?}")
    };
    assert_eq!(
        (appliques, a_revoir),
        (0, 4),
        "rien en tâche de fond, 4 copies à revoir"
    );
    assert!(banc.memoire.lock().unwrap().items.is_empty());
    let analysee = banc.analyser();
    let modele = banc.modele(&analysee);
    assert!(modele.appareil_change);
    assert_eq!(modele.compteurs.supprimees, 0);
    assert_eq!(banc.local("n0").map(|i| i.id), Some("n0".into()));
}

/// Revue D-037 : même avec « Copier sans demander », un autre téléphone passe par la revue,
/// qui le signale ; rien n'est copié avant.
#[test]
fn autre_telephone_jamais_applique_sans_revue_par_l_ecran() {
    let banc = Banc::nouveau();
    banc.memoire.lock().unwrap().appareil = Some("telephone-a".into());
    banc.poser(vec![note("n1", &["du PC"], 1)]);
    let analysee = banc.analyser();
    banc.appliquer(&analysee, &banc.modele(&analysee));
    {
        let mut memoire = banc.memoire.lock().unwrap();
        memoire.items.clear();
        memoire.appareil = Some("telephone-b".into());
    }
    registre::modifier_reglages(&banc.contexte.magasin, |r| r.copier_sans_demander = true).unwrap();
    let ctx = egui::Context::default();
    let mut ecran = EcranSynchro::default();
    ecran.ouvrir(banc.contexte.clone(), banc.connexion(), "Téléphone", &ctx);
    attendre(&ctx, &mut ecran, |e| {
        matches!(e.phase, Phase::Revue { .. } | Phase::Resume(_))
    });
    let Phase::Revue { modele, .. } = &ecran.phase else {
        panic!("appliqué sans revue")
    };
    assert!(modele.appareil_change);
    assert!(banc.memoire.lock().unwrap().items.is_empty());
}

/// Un onglet ouvert se recharge après une synchronisation faite **dans ce processus** (même
/// magasin) : la veille de `36note.json` compare taille et date, elle ne filtre pas les
/// écritures du processus ; le cache en clair du trousseau suit la charge (D-037).
#[test]
fn onglet_ouvert_recharge_apres_une_synchro_du_meme_processus() {
    let banc = Banc::nouveau();
    let magasin = Arc::clone(&banc.contexte.magasin);
    let id = note36_core::operations::Operations::new(&magasin, &Trousseau::nouveau())
        .creer_note_rapide("Courses\npain")
        .unwrap();
    let analysee = banc.analyser();
    banc.appliquer(&analysee, &banc.modele(&analysee));
    let debut = Instant::now();
    let mut session = loop {
        match crate::onglets::session::SessionRapide::ouvrir(&magasin, || {}) {
            Ok(session) => break session,
            Err(_) => {
                assert!(debut.elapsed() < PATIENCE, "session jamais ouverte");
                std::thread::sleep(Duration::from_millis(20));
            }
        }
    };
    session.ouvrir_note(&magasin, &id);
    let veille = crate::veille::Veille::lancer(magasin.emplacement().donnees(), || {});

    // Changée sur le téléphone, copiée vers le PC par la synchro de fond (même magasin).
    let mut venue = banc.local(&id).unwrap();
    venue.blocks = note36_core::rapide::blocs_depuis_texte("pain\nlait");
    venue.updated_at += 60_000;
    banc.distant(venue);
    let bilan = passer(&banc, true);
    assert!(
        matches!(bilan, BilanFond::Faite { appliques: 1, .. }),
        "{bilan:?}"
    );

    let ecrit = Instant::now();
    while !veille.a_change() {
        assert!(ecrit.elapsed() < PATIENCE, "écriture de la synchro jamais vue");
        std::thread::sleep(Duration::from_millis(20));
    }
    session.rafraichir(&magasin);
    let doc = &session.onglets.actif().unwrap().contenu.redaction.edition.doc;
    let lignes: Vec<String> = (0..doc.nb_lignes())
        .map(|n| doc.texte(n).unwrap().0.to_owned())
        .collect();
    assert_eq!(lignes, ["Courses", "pain", "lait"]);
}

// ------------------------------------------------------------------ FR-128 (essai avec la tablette)

/// Faux pont minimal : répond à un seul `POST /api/appairer` par un jeton inventé.
fn faux_pont_d_appairage() -> String {
    use std::io::{Read, Write};
    let ecoute = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let adresse = ecoute.local_addr().unwrap().to_string();
    std::thread::spawn(move || {
        let (mut flux, _) = ecoute.accept().unwrap();
        let mut lu = Vec::new();
        let mut tampon = [0_u8; 1024];
        // En-têtes, puis le corps annoncé par Content-Length.
        loop {
            let n = flux.read(&mut tampon).unwrap();
            lu.extend_from_slice(&tampon[..n]);
            let texte = String::from_utf8_lossy(&lu).to_string();
            if let Some(fin) = texte.find("\r\n\r\n") {
                let longueur = texte
                    .lines()
                    .find_map(|l| {
                        l.to_ascii_lowercase()
                            .strip_prefix("content-length:")
                            .map(|v| v.trim().to_owned())
                    })
                    .and_then(|v| v.parse::<usize>().ok())
                    .unwrap_or(0);
                if lu.len() >= fin + 4 + longueur {
                    break;
                }
            }
            if n == 0 {
                break;
            }
        }
        let corps = r#"{"jeton":"jeton-invente"}"#;
        let reponse = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{corps}",
            corps.len()
        );
        flux.write_all(reponse.as_bytes()).unwrap();
    });
    adresse
}

/// Défaut 1 : le nom saisi dans « Ajouter le téléphone » est gardé partout (libellé, en-tête de
/// l'analyse, barre d'état) ; vide, c'est « Téléphone ».
#[test]
fn fr128_nom_saisi_du_telephone_garde() {
    let banc = Banc::nouveau();
    let secrets = secrets();
    let magasin = &banc.contexte.magasin;
    let adresse = faux_pont_d_appairage();
    let source =
        sources::ajouter_telephone(magasin, secrets.as_ref(), "Tablette", &adresse, "123456").unwrap();
    assert_eq!(source.nom, "Tablette");
    assert_eq!(sources::libelle(&source), "Tablette · câble USB");
    assert_eq!(sources::nom_distant(&source), "Tablette");
    let mut wifi = source.clone();
    wifi.adresse = Some("192.168.1.20:8037".into());
    assert_eq!(sources::libelle(&wifi), "Tablette · Wi-Fi");
    // L'en-tête de l'analyse reprend le nom de la source.
    let analysee = banc.analyser();
    let modele = Modele::construire(
        &analysee.analyse,
        &analysee.local,
        &analysee.accords,
        &analysee.bases,
        &banc.contexte.trousseau,
        &sources::nom_distant(&source),
        analysee.analyse_le,
    );
    assert_eq!(modele.en_tete(), "Toute la base ↔ Tablette");
    // Barre d'état : « Dernière synchro : téléphone jamais · tablette jamais ».
    let ctx = egui::Context::default();
    let mut synchronisation = sources::Synchronisation::new(Arc::clone(&secrets));
    synchronisation.ouvrir(Arc::clone(magasin), &ctx);
    assert!(
        synchronisation.dernieres_synchros().contains("tablette jamais"),
        "{}",
        synchronisation.dernieres_synchros()
    );
    // Sans nom : « Téléphone ».
    let mut sans_nom = Source::nouvelle(TYPE_TELEPHONE, "");
    sans_nom.adresse = Some(sources::adresse_cable());
    assert_eq!(sources::nom_distant(&sans_nom), "Téléphone");
    assert_eq!(sources::libelle(&sans_nom), "Téléphone · câble USB");
    // Les boutons de la carte disent toujours « Garder le téléphone » pour un téléphone.
    assert_eq!(libelle_distant(true), "le téléphone");
    assert_eq!(libelle_distant(false), "le dossier");
}

/// Défaut 2 : une source jamais synchronisée n'est pas « Synchronisé ».
#[test]
fn fr128_jamais_synchronise_avant_la_premiere_synchro() {
    let banc = Banc::nouveau();
    let magasin = &banc.contexte.magasin;
    let ctx = egui::Context::default();
    let mut synchronisation = sources::Synchronisation::new(secrets());
    synchronisation.ouvrir(Arc::clone(magasin), &ctx);
    assert_eq!(synchronisation.resume().libelle(), "Jamais synchronisé");
    // Une synchro aboutie : « Synchronisé ».
    let source = banc.contexte.source.clone();
    registre::modifier_reglages(magasin, |r| {
        r.dernieres.insert(source, 1);
    })
    .unwrap();
    synchronisation.ouvrir(Arc::clone(magasin), &ctx);
    assert_eq!(synchronisation.resume().libelle(), "Synchronisé");
}

fn image_sources(
    ctx: &egui::Context,
    synchronisation: &mut sources::Synchronisation,
    clic: Option<egui::Pos2>,
) {
    let mut entree = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1200.0, 900.0),
        )),
        ..Default::default()
    };
    if let Some(pos) = clic {
        entree.events = vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
        ];
    }
    let theme = Prereglage::Sombre.theme(Mode::Complete);
    let _ = ctx.run(entree, |ctx| synchronisation.afficher(ctx, &theme));
}

/// Défaut 3 : l'analyse lancée depuis la fenêtre des sources s'ouvre devant elle, même quand egui
/// avait déjà rangé la fenêtre « Synchronisation » sous celle des sources (ordre mémorisé d'une
/// ouverture précédente, appui et relâchement dans la même image) ; fermer les sources ne ferme
/// pas l'analyse.
#[test]
fn fr128_analyse_devant_les_sources_et_fermetures_independantes() {
    let banc = Banc::nouveau();
    let magasin = &banc.contexte.magasin;
    let ctx = egui::Context::default();
    let centre = egui::pos2(600.0, 450.0);
    let mut synchronisation = sources::Synchronisation::new(secrets());
    // Une première analyse, refermée : egui connaît déjà sa fenêtre.
    synchronisation
        .ecran
        .ouvrir(banc.contexte.clone(), banc.connexion(), "Téléphone", &ctx);
    image_sources(&ctx, &mut synchronisation, None);
    synchronisation.ecran.fermer();
    image_sources(&ctx, &mut synchronisation, None);
    // La fenêtre des sources, puis « Synchroniser » (appui sur elle dans la même image).
    synchronisation.ouvrir(Arc::clone(magasin), &ctx);
    image_sources(&ctx, &mut synchronisation, None);
    image_sources(&ctx, &mut synchronisation, None);
    synchronisation
        .ecran
        .ouvrir(banc.contexte.clone(), banc.connexion(), "Téléphone", &ctx);
    image_sources(&ctx, &mut synchronisation, Some(centre));
    for _ in 0..3 {
        image_sources(&ctx, &mut synchronisation, None);
    }
    let dessus = ctx.layer_id_at(centre).map(|l| l.id);
    assert_eq!(
        dessus,
        Some(egui::Id::new("synchronisation")),
        "l'analyse est devant"
    );
    // Un appui au centre (sur l'analyse) la laisse devant ; la demande de premier plan a cessé.
    image_sources(&ctx, &mut synchronisation, Some(centre));
    image_sources(&ctx, &mut synchronisation, None);
    assert_eq!(
        ctx.layer_id_at(centre).map(|l| l.id),
        Some(egui::Id::new("synchronisation"))
    );

    // Fermer les sources (croix de la fenêtre) laisse l'analyse ouverte.
    synchronisation.fermer();
    assert!(synchronisation.ecran.ouverte(), "l'analyse reste ouverte");
    image_sources(&ctx, &mut synchronisation, None);
    assert!(synchronisation.ecran.ouverte());
    // Fermer l'analyse laisse les sources ouvertes.
    synchronisation.ouvrir(Arc::clone(magasin), &ctx);
    synchronisation.ecran.fermer();
    image_sources(&ctx, &mut synchronisation, None);
    assert!(synchronisation.ouverte_sources(), "les sources restent ouvertes");
}

/// Défaut 4 : le bilan compte ce que la résolution des conflits a copié, pour chaque choix.
#[test]
fn fr128_bilan_compte_les_copies_de_la_resolution() {
    let cas = [
        // (choix, copiées vers le PC, copiées vers le téléphone)
        (ChoixCarte::GarderLesDeux, 1, 1),
        (ChoixCarte::GarderPc, 0, 1),
        (ChoixCarte::GarderDistant, 1, 0),
        (ChoixCarte::Fusionner, 1, 1),
    ];
    for (choix, vers_pc, vers_distant) in cas {
        let banc = banc_avec_conflit();
        let analysee = banc.analyser();
        let mut modele = banc.modele(&analysee);
        modele.choisir("n1", choix);
        assert!(modele.peut_appliquer(), "{choix:?}");
        let resume = banc.appliquer(&analysee, &modele);
        assert_eq!(resume.conflits_resolus, 1, "{choix:?}");
        assert_eq!(
            (
                resume.copiees_vers_pc,
                resume.copiees_vers_distant,
                resume.supprimees
            ),
            (vers_pc, vers_distant, 0),
            "{choix:?}"
        );
        // Plus rien à faire ensuite : le bilan disait vrai.
        assert_eq!(
            banc.analyser().analyse.plan.compteurs(),
            Default::default(),
            "{choix:?}"
        );
    }
    // « Garder les deux » : la copie « (PC) » est bien de l'autre côté.
    let banc = banc_avec_conflit();
    let analysee = banc.analyser();
    let mut modele = banc.modele(&analysee);
    modele.choisir("n1", ChoixCarte::GarderLesDeux);
    let resume = banc.appliquer(&analysee, &modele);
    assert!(
        resume
            .lignes("Téléphone")
            .contains(&"1 copiée(s) vers téléphone".to_owned())
    );
    assert!(
        banc.memoire
            .lock()
            .unwrap()
            .items
            .values()
            .any(|i| i.title == "Note n1 (PC)")
    );
}

/// Défaut 4 : un conflit supprimé d'un côté, tranché par une suppression, compte une
/// suppression propagée.
#[test]
fn fr128_bilan_compte_les_suppressions_de_la_resolution() {
    for (choix, supprimer_sur_le_pc) in [(ChoixCarte::GarderPc, true), (ChoixCarte::GarderDistant, false)] {
        let banc = Banc::nouveau();
        banc.poser(vec![note("n1", &["commun"], 1)]);
        let analysee = banc.analyser();
        banc.appliquer(&analysee, &banc.modele(&analysee));
        if supprimer_sur_le_pc {
            banc.contexte
                .magasin
                .modifier(|base| {
                    base.retain(|i| i.id != "n1");
                    Ok::<_, ErreurMagasin>(())
                })
                .unwrap();
            banc.distant(note("n1", &["changé tel"], 9));
        } else {
            banc.poser(vec![note("n1", &["changé PC"], 9)]);
            banc.memoire.lock().unwrap().items.remove("n1");
        }
        let analysee = banc.analyser();
        let mut modele = banc.modele(&analysee);
        assert_eq!(modele.cartes.len(), 1, "{choix:?}");
        modele.choisir("n1", choix);
        let resume = banc.appliquer(&analysee, &modele);
        assert_eq!(
            (
                resume.copiees_vers_pc,
                resume.copiees_vers_distant,
                resume.supprimees
            ),
            (0, 0, 1),
            "{choix:?}"
        );
        // Revue : la synchro suivante n'a plus rien à faire.
        assert_eq!(
            banc.analyser().analyse.plan.compteurs(),
            Default::default(),
            "{choix:?}"
        );
    }
}

/// Défaut 5 : « Synchroniser » de la barre de titre lance l'analyse directement quand une seule
/// source est connectée ; sinon la fenêtre des sources.
#[test]
fn fr128_synchroniser_de_la_barre_de_titre() {
    let banc = Banc::nouveau();
    let magasin = &banc.contexte.magasin;
    let ctx = egui::Context::default();
    // Une seule source : l'analyse, sans la fenêtre des sources.
    let mut synchronisation = sources::Synchronisation::new(secrets());
    synchronisation.synchroniser_maintenant(Arc::clone(magasin), &ctx);
    assert!(synchronisation.ecran.ouverte(), "analyse lancée");
    assert_eq!(
        synchronisation.ecran.source().as_deref(),
        Some(banc.contexte.source.as_str())
    );
    image_sources(&ctx, &mut synchronisation, None);
    assert!(!synchronisation.ouverte_sources());
    assert!(
        !ctx.memory(|m| m.areas().visible_last_frame(&egui::LayerId::new(
            egui::Order::Middle,
            egui::Id::new("sources_synchronisation")
        ))),
        "fenêtre des sources pas ouverte"
    );

    // Deux sources dont aucune n'est connue débranchée : la fenêtre des sources.
    let mut autre = Source::nouvelle(TYPE_TELEPHONE, "Tablette");
    autre.adresse = Some("192.168.1.20:8037".into());
    registre::ajouter_source(magasin, autre.clone()).unwrap();
    let mut synchronisation = sources::Synchronisation::new(secrets());
    synchronisation.synchroniser_maintenant(Arc::clone(magasin), &ctx);
    assert!(!synchronisation.ecran.ouverte());
    assert!(synchronisation.ouverte_sources(), "fenêtre des sources");

    // Aucune source : la fenêtre des sources (pour en ajouter une).
    let vide = Banc::nouveau();
    registre::retirer_source(&vide.contexte.magasin, &vide.contexte.source).unwrap();
    let mut synchronisation = sources::Synchronisation::new(secrets());
    synchronisation.synchroniser_maintenant(Arc::clone(&vide.contexte.magasin), &ctx);
    assert!(!synchronisation.ecran.ouverte());
    assert!(synchronisation.ouverte_sources());
}

// ------------------------------------------------------------------ FR-128 (revue)

/// Revue de FR-128 : l'analyse passe devant les sources à son ouverture, mais ne reste pas au
/// premier plan pour toujours : une fenêtre ouverte après elle (déverrouillage d'un coffre, de
/// l'ordre normal des fenêtres, centrée comme elle), une boîte modale (confirmation, « Dossier
/// des notes ») ou un menu déroulant passent devant.
#[test]
fn fr128_revue_l_analyse_ne_masque_pas_ce_qui_s_ouvre_apres_elle() {
    let banc = Banc::nouveau();
    let ctx = egui::Context::default();
    let centre = egui::pos2(600.0, 450.0);
    let theme = Prereglage::Sombre.theme(Mode::Complete);
    let image_avec = |ecran: &mut EcranSynchro, autre: &dyn Fn(&egui::Context)| {
        let entree = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1200.0, 900.0),
            )),
            ..Default::default()
        };
        let _ = ctx.run(entree, |ctx| {
            ecran.afficher(ctx, &theme);
            autre(ctx);
        });
    };
    let rien = |_: &egui::Context| {};
    let mut ecran = EcranSynchro::default();
    ecran.ouvrir(banc.contexte.clone(), banc.connexion(), "Téléphone", &ctx);
    for _ in 0..3 {
        image_avec(&mut ecran, &rien);
    }
    assert_eq!(
        ctx.layer_id_at(centre).map(|l| l.id),
        Some(egui::Id::new("synchronisation"))
    );

    // Fenêtre de déverrouillage (comme `coffres_ui::fenetre`) ouverte ensuite : devant.
    let coffre = |ctx: &egui::Context| {
        egui::Window::new("Déverrouiller")
            .id(egui::Id::new("coffre"))
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_min_size(egui::vec2(300.0, 120.0));
            });
    };
    for _ in 0..3 {
        image_avec(&mut ecran, &coffre);
    }
    assert_eq!(
        ctx.layer_id_at(centre).map(|l| l.id),
        Some(egui::Id::new("coffre")),
        "le déverrouillage passe devant l'analyse"
    );

    // Boîte modale et menu déroulant : devant aussi.
    let modale = |ctx: &egui::Context| {
        egui::Modal::new(egui::Id::new("modale")).show(ctx, |ui| {
            ui.set_min_size(egui::vec2(300.0, 120.0));
        });
    };
    for _ in 0..3 {
        image_avec(&mut ecran, &modale);
    }
    assert_eq!(
        ctx.layer_id_at(centre).map(|l| l.id),
        Some(egui::Id::new("modale"))
    );
    let menu = |ctx: &egui::Context| {
        egui::Area::new(egui::Id::new("menu"))
            .order(egui::Order::Foreground)
            .fixed_pos(centre - egui::vec2(50.0, 50.0))
            .show(ctx, |ui| {
                ui.set_min_size(egui::vec2(100.0, 100.0));
            });
    };
    for _ in 0..3 {
        image_avec(&mut ecran, &menu);
    }
    assert_eq!(ctx.layer_id_at(centre).map(|l| l.id), Some(egui::Id::new("menu")));
}

/// Revue de FR-128 : deux sources dont une seule connectée → l'analyse de celle-là, sans la
/// fenêtre des sources ; un second appui (double clic) ne lance pas une seconde analyse.
#[test]
fn fr128_revue_deux_sources_dont_une_seule_connectee_et_double_clic() {
    let banc = Banc::nouveau();
    let magasin = &banc.contexte.magasin;
    let ctx = egui::Context::default();
    let mut autre = Source::nouvelle(TYPE_TELEPHONE, "Tablette");
    autre.adresse = Some("192.168.1.20:8037".into());
    registre::ajouter_source(magasin, autre.clone()).unwrap();
    let source = banc.contexte.source.clone();

    for (connectee, debranchee) in [(&source, &autre.id), (&autre.id, &source)] {
        let mut synchronisation = sources::Synchronisation::new(secrets());
        synchronisation.definir_etat(connectee, sources::EtatSource::Connectee);
        synchronisation.definir_etat(debranchee, sources::EtatSource::Inconnu);
        synchronisation.synchroniser_maintenant(Arc::clone(magasin), &ctx);
        assert!(synchronisation.ecran.ouverte(), "analyse lancée");
        assert!(!synchronisation.ouverte_sources(), "pas la fenêtre des sources");
        assert_eq!(
            synchronisation.ecran.source().as_deref(),
            Some(connectee.as_str())
        );
        // Double clic : l'autre source devient la seule connectée, mais l'analyse en cours
        // reste la seule.
        synchronisation.definir_etat(connectee, sources::EtatSource::NonBranchee);
        synchronisation.definir_etat(debranchee, sources::EtatSource::Connectee);
        synchronisation.synchroniser_maintenant(Arc::clone(magasin), &ctx);
        assert_eq!(
            synchronisation.ecran.source().as_deref(),
            Some(connectee.as_str())
        );
        assert!(!synchronisation.ouverte_sources());
    }

    // Deux sources connectées : la fenêtre des sources.
    let mut synchronisation = sources::Synchronisation::new(secrets());
    synchronisation.definir_etat(&source, sources::EtatSource::Connectee);
    synchronisation.definir_etat(&autre.id, sources::EtatSource::Connectee);
    synchronisation.synchroniser_maintenant(Arc::clone(magasin), &ctx);
    assert!(!synchronisation.ecran.ouverte());
    assert!(synchronisation.ouverte_sources());
}

/// Revue de FR-128 : le nom saisi est nettoyé (espaces, caractères de contrôle) et borné ; vide,
/// c'est le nom par défaut.
#[test]
fn fr128_revue_nom_de_source_nettoye_et_borne() {
    assert_eq!(sources::nom_ou("  Tablette  ", "Téléphone"), "Tablette");
    assert_eq!(sources::nom_ou("   ", "Téléphone"), "Téléphone");
    assert_eq!(sources::nom_ou("Ta\nblette\t", "Téléphone"), "Tablette");
    let long = "é".repeat(200);
    let borne = sources::nom_ou(&long, "Téléphone");
    assert_eq!(borne.chars().count(), 40);
    // Un dossier sans nom garde un nom lisible.
    assert_eq!(
        sources::nom_distant(&Source::nouvelle(note36_sync::registre::TYPE_DOSSIER, "")),
        "Dossier partagé"
    );
}

/// Une image de la fenêtre des sources avec ces événements ; rend les textes dessinés.
fn image_sources_evenements(
    ctx: &egui::Context,
    synchronisation: &mut sources::Synchronisation,
    events: Vec<egui::Event>,
) -> Vec<String> {
    let entree = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1200.0, 900.0),
        )),
        events,
        ..Default::default()
    };
    let theme = Prereglage::Sombre.theme(Mode::Complete);
    let sortie = ctx.run(entree, |ctx| synchronisation.afficher(ctx, &theme));
    sortie
        .shapes
        .iter()
        .filter_map(|s| match &s.shape {
            egui::Shape::Text(texte) => Some(texte.galley.text().to_owned()),
            _ => None,
        })
        .collect()
}

fn touche(key: egui::Key, modifiers: egui::Modifiers) -> egui::Event {
    egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }
}

/// Revue de FR-128 (demande du décisionnaire) : une source déjà enregistrée se renomme en place
/// (Entrée valide, Échap annule, vide → « Téléphone », longueur bornée), sans toucher au jeton
/// ni au registre (appareil compris).
#[test]
fn fr128_revue_renommer_une_source_existante() {
    let banc = Banc::nouveau();
    let magasin = &banc.contexte.magasin;
    let id = banc.contexte.source.clone();
    let secrets = secrets();
    secrets
        .ecrire(&note36_sync::secrets::cle_jeton(&id), "jeton-invente")
        .unwrap();
    registre::enregistrer_appareil(magasin, &id, "appareil-invente").unwrap();
    let registre_avant = registre::lire_registre(magasin, &id).unwrap();
    let nom = || {
        registre::lire_sources(magasin)
            .unwrap()
            .into_iter()
            .find(|s| s.id == id)
            .unwrap()
            .nom
    };
    let ctx = egui::Context::default();
    let mut synchronisation = sources::Synchronisation::new(Arc::clone(&secrets));
    synchronisation.ouvrir(Arc::clone(magasin), &ctx);
    let tout = touche(egui::Key::A, egui::Modifiers::COMMAND);
    let saisir = |synchronisation: &mut sources::Synchronisation, texte: &str, fin: egui::Key| {
        synchronisation.commencer_renommage(&id);
        image_sources_evenements(&ctx, synchronisation, vec![]);
        image_sources_evenements(
            &ctx,
            synchronisation,
            vec![tout.clone(), egui::Event::Text(texte.to_owned())],
        );
        image_sources_evenements(&ctx, synchronisation, vec![touche(fin, egui::Modifiers::NONE)]);
        image_sources_evenements(&ctx, synchronisation, vec![])
    };

    // Entrée valide.
    let textes = saisir(&mut synchronisation, "Tablette", egui::Key::Enter);
    assert_eq!(nom(), "Tablette");
    assert!(!synchronisation.renommage_en_cours());
    assert!(textes.iter().any(|t| t.contains("Tablette · ")), "{textes:?}");
    // Échap annule.
    saisir(&mut synchronisation, "Autre nom", egui::Key::Escape);
    assert_eq!(nom(), "Tablette");
    assert!(!synchronisation.renommage_en_cours());
    // Vide : « Téléphone ».
    synchronisation.commencer_renommage(&id);
    image_sources_evenements(&ctx, &mut synchronisation, vec![]);
    image_sources_evenements(
        &ctx,
        &mut synchronisation,
        vec![tout.clone(), touche(egui::Key::Backspace, egui::Modifiers::NONE)],
    );
    image_sources_evenements(
        &ctx,
        &mut synchronisation,
        vec![touche(egui::Key::Enter, egui::Modifiers::NONE)],
    );
    assert_eq!(nom(), "Téléphone");
    // Longueur bornée.
    saisir(&mut synchronisation, &"x".repeat(100), egui::Key::Enter);
    assert_eq!(nom().chars().count(), 40);

    // Jeton et registre intacts.
    let jeton = secrets
        .lire(&note36_sync::secrets::cle_jeton(&id))
        .unwrap()
        .map(|j| j.to_string());
    assert_eq!(jeton.as_deref(), Some("jeton-invente"));
    assert_eq!(registre::lire_registre(magasin, &id).unwrap(), registre_avant);
}

/// Revue de FR-128 : le nom d'appareil rendu par le pont (`nomAppareil` de `/api/etat`) est
/// nettoyé et borné ; absent ou vide, rien n'est affiché.
#[test]
fn fr128_revue_nom_appareil_du_pont() {
    let etat = |v: serde_json::Value| sources::nom_appareil(&v);
    assert_eq!(
        etat(serde_json::json!({"nomAppareil": " Galaxy Tab\u{7} de test "})).as_deref(),
        Some("Galaxy Tab de test")
    );
    assert_eq!(etat(serde_json::json!({"nomAppareil": "   "})), None);
    assert_eq!(etat(serde_json::json!({"api": 3})), None);
    assert_eq!(etat(serde_json::json!({"nomAppareil": 12})), None);
    assert_eq!(
        etat(serde_json::json!({"nomAppareil": "é".repeat(90)}))
            .unwrap()
            .chars()
            .count(),
        40
    );
}

// --- Version portable : secrets en mémoire, à ressaisir à chaque lancement (D-057) ---

/// D-057 : la version portable relancée ne connaît plus la phrase du dossier partagé. La source
/// reste déclarée, sans erreur obscure : la tâche de fond ne tente rien et dit « Code ou phrase à
/// saisir » ; la phrase ressaisie (vérifiée) est rangée sous le même identifiant, registre et
/// bases gardés, et la synchronisation reprend sans repartir de zéro.
#[test]
fn d057_relance_portable_phrase_a_ressaisir_source_et_bases_gardees() {
    let banc = Banc::nouveau();
    let magasin = &banc.contexte.magasin;
    let partage = banc.racine.join("partage");
    // Première séance : dossier ajouté, une note synchronisée.
    let premiere = secrets();
    let source = sources::ajouter_dossier(
        magasin,
        premiere.as_ref(),
        "Clé",
        partage.to_str().unwrap(),
        "phrase inventée",
        "phrase inventée",
    )
    .unwrap();
    banc.poser(vec![note("n1", &["du PC"], 1)]);
    assert!(matches!(
        fond::passer_source(magasin, Arc::clone(&premiere), &source, true),
        BilanFond::Faite { appliques: 1, .. }
    ));
    let registre_avant = registre::lire_registre(magasin, &source.id).unwrap();
    assert!(registre::lire_base(magasin, &source.id, "n1").unwrap().is_some());
    let sources_avant = registre::lire_sources(magasin).unwrap();

    // Relance : coffre de secrets neuf (SecretsEnMemoire, comme `portable::secrets(true)`).
    let seance = secrets();
    let attendu = EtatSource::SecretASaisir("Phrase du dossier à saisir".into());
    assert_eq!(sources::verifier(magasin, seance.as_ref(), &source), attendu);
    let bilan = fond::passer_source(magasin, Arc::clone(&seance), &source, true);
    assert_eq!(
        bilan,
        BilanFond::SecretASaisir("Phrase du dossier à saisir".into())
    );
    assert_eq!(bilan.etat(), attendu);
    let bilans: BTreeMap<String, BilanFond> = [(source.id.clone(), bilan)].into();
    assert_eq!(Resume::de(1, false, &bilans, false), Resume::SecretASaisir);
    assert_eq!(registre::lire_sources(magasin).unwrap(), sources_avant);
    assert_eq!(
        registre::lire_registre(magasin, &source.id).unwrap(),
        registre_avant
    );

    // Mauvaise phrase : refusée, rien de retenu.
    let erreur = sources::ressaisir(seance.as_ref(), &source, "mauvaise").unwrap_err();
    assert!(erreur.contains("incorrecte"), "{erreur}");
    assert!(seance.lire(&cle_phrase(&source.id)).unwrap().is_none());
    // Dossier débranché : refusé, rien de retenu.
    let mut ailleurs = source.clone();
    ailleurs.chemin = Some(banc.racine.join("absent").to_string_lossy().into_owned());
    let erreur = sources::ressaisir(seance.as_ref(), &ailleurs, "phrase inventée").unwrap_err();
    assert!(erreur.contains("rien n’a été fait"), "{erreur}");
    assert!(seance.lire(&cle_phrase(&source.id)).unwrap().is_none());

    // Bonne phrase : même source, même registre, la synchronisation reprend (rien à refaire).
    let message = sources::ressaisir(seance.as_ref(), &source, "phrase inventée").unwrap();
    assert_eq!(message, "Source reconnectée\u{a0}: Dossier · Clé");
    assert_eq!(
        sources::verifier(magasin, seance.as_ref(), &source),
        EtatSource::Connectee
    );
    assert_eq!(registre::lire_sources(magasin).unwrap(), sources_avant);
    assert_eq!(
        registre::lire_registre(magasin, &source.id).unwrap(),
        registre_avant
    );
    assert_eq!(
        fond::passer_source(magasin, Arc::clone(&seance), &source, true),
        BilanFond::Faite {
            appliques: 0,
            conflits: 0,
            a_revoir: 0,
            suppressions_retenues: 0,
            refuses: 0
        }
    );
}

/// D-057 : le téléphone relancé sans jeton demande son code ; un code mal formé ou un pont
/// injoignable ne retiennent rien et ne créent aucune source.
#[test]
fn d057_telephone_sans_jeton_code_a_ressaisir() {
    let banc = Banc::nouveau();
    let magasin = &banc.contexte.magasin;
    let seance = secrets();
    let mut source = Source::nouvelle(TYPE_TELEPHONE, "Tablette");
    source.adresse = Some("127.0.0.1:1".into());
    registre::ajouter_source(magasin, source.clone()).unwrap();
    let nombre = registre::lire_sources(magasin).unwrap().len();
    assert_eq!(
        fond::passer_source(magasin, Arc::clone(&seance), &source, true),
        BilanFond::SecretASaisir("Code du téléphone à saisir".into())
    );
    assert_eq!(
        sources::ressaisir(seance.as_ref(), &source, "12a456").unwrap_err(),
        "Le code affiché sur le téléphone a six chiffres"
    );
    let erreur = sources::ressaisir(seance.as_ref(), &source, "123456").unwrap_err();
    assert!(erreur.contains("injoignable"), "{erreur}");
    assert!(
        seance
            .lire(&note36_sync::secrets::cle_jeton(&source.id))
            .unwrap()
            .is_none()
    );
    assert_eq!(registre::lire_sources(magasin).unwrap().len(), nombre);
}

/// Faux téléphone dont le pont a été rouvert : tout jeton reçoit 401 (corps vide).
fn faux_pont_rouvert() -> String {
    use std::io::{Read, Write};
    let ecoute = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let adresse = ecoute.local_addr().unwrap().to_string();
    std::thread::spawn(move || {
        for flux in ecoute.incoming() {
            let Ok(mut flux) = flux else { return };
            let mut lu = Vec::new();
            let mut tampon = [0_u8; 1024];
            while !lu.windows(4).any(|f| f == b"\r\n\r\n") {
                match flux.read(&mut tampon) {
                    Ok(n) if n > 0 => lu.extend_from_slice(&tampon[..n]),
                    _ => break,
                }
            }
            let _ = flux
                .write_all(b"HTTP/1.1 401 Unauthorized\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        }
    });
    adresse
}

/// Le pont du téléphone coupé puis rouvert refuse l'ancien jeton : la carte propose « Saisir le
/// code… » au lieu d'une erreur sans issue ; le nouveau code reconnecte la **même** source,
/// registre gardé, sans la retirer.
#[test]
fn jeton_refuse_par_le_telephone_code_a_ressaisir_sans_retirer_la_source() {
    let banc = Banc::nouveau();
    let magasin = &banc.contexte.magasin;
    let seance = secrets();
    let mut source = Source::nouvelle(TYPE_TELEPHONE, "Tablette");
    source.adresse = Some(faux_pont_rouvert());
    registre::ajouter_source(magasin, source.clone()).unwrap();
    let cle = note36_sync::secrets::cle_jeton(&source.id);
    seance.ecrire(&cle, "ancien-jeton").unwrap();
    let sources_avant = registre::lire_sources(magasin).unwrap();
    let registre_avant = registre::lire_registre(magasin, &source.id).unwrap();

    let attendu = EtatSource::SecretASaisir(sources::CODE_A_RESSAISIR.into());
    assert_eq!(sources::verifier(magasin, seance.as_ref(), &source), attendu);
    assert_eq!(
        fond::passer_source(magasin, Arc::clone(&seance), &source, true),
        BilanFond::SecretASaisir(sources::CODE_A_RESSAISIR.into())
    );

    let ctx = egui::Context::default();
    let mut synchronisation = sources::Synchronisation::new(Arc::clone(&seance));
    synchronisation.ouvrir(Arc::clone(magasin), &ctx);
    let debut = Instant::now();
    while !image_sources_evenements(&ctx, &mut synchronisation, vec![])
        .iter()
        .any(|t| t == "Saisir le code…")
    {
        assert!(debut.elapsed() < Duration::from_secs(20));
        std::thread::sleep(Duration::from_millis(20));
    }

    let mut rouverte = source.clone();
    rouverte.adresse = Some(faux_pont_d_appairage());
    sources::ressaisir(seance.as_ref(), &rouverte, "123456").unwrap();
    let jeton = seance.lire(&cle).unwrap().map(|j| j.to_string());
    assert_eq!(jeton.as_deref(), Some("jeton-invente"));
    assert_eq!(registre::lire_sources(magasin).unwrap(), sources_avant);
    assert_eq!(
        registre::lire_registre(magasin, &source.id).unwrap(),
        registre_avant
    );
}

/// D-057 : la fenêtre « Sources » de la version portable dit que jeton et phrase ne sont pas
/// retenus (rien dans la version normale) ; la carte d'une source sans phrase propose « Saisir
/// la phrase… », qui ouvre le champ.
#[test]
fn d057_fenetre_des_sources_avis_portable_et_saisie() {
    let banc = Banc::nouveau();
    let magasin = &banc.contexte.magasin;
    let partage = banc.racine.join("partage");
    sources::ajouter_dossier(
        magasin,
        secrets().as_ref(),
        "Clé",
        partage.to_str().unwrap(),
        "phrase inventée",
        "phrase inventée",
    )
    .unwrap();
    let id = registre::lire_sources(magasin)
        .unwrap()
        .into_iter()
        .find(|s| s.genre == TYPE_DOSSIER)
        .unwrap()
        .id;
    let avis = crate::portable::AVIS_SECRETS;
    assert!(
        avis.contains("jamais écrits") && avis.contains("À chaque lancement"),
        "{avis}"
    );
    for portable in [false, true] {
        let ctx = egui::Context::default();
        let mut synchronisation = sources::Synchronisation::new(secrets());
        synchronisation.definir_portable(portable);
        synchronisation.ouvrir(Arc::clone(magasin), &ctx);
        // Les vérifications tournent sur des fils : attendre la pastille de la source.
        let debut = Instant::now();
        let textes = loop {
            let textes = image_sources_evenements(&ctx, &mut synchronisation, vec![]);
            if textes.iter().any(|t| t == "Saisir la phrase…") {
                break textes;
            }
            assert!(debut.elapsed() < Duration::from_secs(20), "{textes:?}");
            std::thread::sleep(Duration::from_millis(20));
        };
        let present = textes.iter().any(|t| t.starts_with("Version portable"));
        assert_eq!(present, portable, "{textes:?}");
        assert!(
            textes.iter().any(|t| t == "Phrase du dossier à saisir"),
            "{textes:?}"
        );
        synchronisation.commencer_ressaisie(&id);
        let textes = image_sources_evenements(&ctx, &mut synchronisation, vec![]);
        assert!(textes.iter().any(|t| t == "Phrase"), "{textes:?}");
        assert!(textes.iter().any(|t| t == "Valider"), "{textes:?}");
        assert!(!textes.iter().any(|t| t == "Saisir la phrase…"), "{textes:?}");
    }
}

/// D-057 : le résumé « Code ou phrase à saisir » laissé par la tâche de fond s'efface dès que la
/// vérification de la source réussit après la saisie (sans attendre le passage suivant).
#[test]
fn d057_resume_a_saisir_efface_apres_la_saisie() {
    let banc = Banc::nouveau();
    let magasin = &banc.contexte.magasin;
    registre::retirer_source(magasin, &banc.contexte.source).unwrap();
    let partage = banc.racine.join("partage");
    let source = sources::ajouter_dossier(
        magasin,
        secrets().as_ref(),
        "Clé",
        partage.to_str().unwrap(),
        "phrase inventée",
        "phrase inventée",
    )
    .unwrap();
    // Séance suivante : la phrase n'est plus connue.
    let seance = secrets();
    let ctx = egui::Context::default();
    let theme = Prereglage::Sombre.theme(Mode::Complete);
    let mut synchronisation = sources::Synchronisation::new(Arc::clone(&seance));
    let debut = Instant::now();
    while synchronisation.resume() != Resume::SecretASaisir {
        synchronisation.tache_de_fond(Some(magasin), &ctx, &theme);
        assert!(
            debut.elapsed() < Duration::from_secs(20),
            "{:?}",
            synchronisation.resume()
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    sources::ressaisir(seance.as_ref(), &source, "phrase inventée").unwrap();
    synchronisation.ouvrir(Arc::clone(magasin), &ctx);
    let debut = Instant::now();
    while synchronisation.resume() == Resume::SecretASaisir {
        image_sources_evenements(&ctx, &mut synchronisation, vec![]);
        assert!(debut.elapsed() < Duration::from_secs(20));
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// `36note.json` abîmé, notes reprises d'une copie de secours plus ancienne : ce qui y manque n'a
/// pas été supprimé par l'utilisateur, rien ne doit donc être supprimé de l'autre côté.
#[test]
fn fond_apres_la_copie_de_secours_ne_supprime_rien_en_face() {
    let mut banc = Banc::nouveau();
    banc.poser(vec![note("n1", &["ancienne"], 1)]);
    banc.poser(vec![
        note("n1", &["récente"], 4),
        note("n2", &["récente"], 2),
        note("n3", &["récente"], 3),
    ]);
    let analysee = banc.analyser();
    banc.appliquer(&analysee, &banc.modele(&analysee));
    assert_eq!(banc.memoire.lock().unwrap().items.len(), 3);
    fs::write(banc.racine.join("36note.json"), "{").unwrap();
    let (magasin, _) = Magasin::ouvrir(Emplacement::dans(&banc.racine)).unwrap();
    banc.contexte.magasin = Arc::new(magasin);
    assert!(
        banc.local("n2").is_none(),
        "la copie de secours est plus ancienne"
    );
    let bilan = passer(&banc, true);
    let en_face: Vec<String> = banc.memoire.lock().unwrap().items.keys().cloned().collect();
    assert_eq!(en_face, ["n1", "n2", "n3"], "{bilan:?}");
    assert!(matches!(bilan, BilanFond::Erreur(_)), "en pause : {bilan:?}");

    // L'utilisateur le sait : ce qui manque revient, la note qui diffère attend son choix.
    assert_eq!(fond::oublier_les_accords(&banc.contexte.magasin).unwrap(), 1);
    banc.contexte.magasin.noter_reprise_signalee();
    let bilan = passer(&banc, true);
    assert!(
        matches!(
            bilan,
            BilanFond::Faite {
                appliques: 2,
                conflits: 1,
                ..
            }
        ),
        "{bilan:?}"
    );
    assert!(banc.local("n2").is_some() && banc.local("n3").is_some());
    assert_eq!(banc.local("n1").unwrap().blocks[0].text, "ancienne");
    let memoire = banc.memoire.lock().unwrap();
    assert_eq!(memoire.items.len(), 3);
    assert_eq!(memoire.items["n1"].blocks[0].text, "récente");
}

/// Captures PNG de la fenêtre pour un humain (variable `NOTE36_APERCUS`, comme FR-135).
#[test]
fn apercus_doubles_png() {
    use crate::theme::tests_lisibilite::{Rendu, rasteriser};
    let Some(sortie) = std::env::var_os("NOTE36_APERCUS").map(PathBuf::from) else {
        return;
    };
    fs::create_dir_all(&sortie).unwrap();
    let banc = Banc::nouveau();
    let dans = |item: Item, parent: &str| Item {
        parent_id: Some(parent.into()),
        ..item
    };
    let dossier = |id: &str| Item {
        id: id.into(),
        genre: ItemType::Folder,
        title: "Maison".into(),
        ..Item::default()
    };
    banc.poser(vec![
        dossier("pc-d"),
        dans(
            titree(
                "pc-c",
                "Courses",
                &["Pain", "Lait demi-écrémé", "Café"],
                1_798_000_000_000,
            ),
            "pc-d",
        ),
        titree(
            "pc-v",
            "Vacances",
            &["Réserver le train", "Valise : 2 pulls"],
            1_798_100_000_000,
        ),
        titree("un", "Idées", &["Peindre le salon"], 1_798_000_000_000),
        titree("deux", "Idées", &["Peindre la chambre"], 1_798_100_000_000),
    ]);
    banc.distant(dossier("tel-d"));
    banc.distant(dans(
        titree(
            "tel-c",
            "Courses",
            &["Pain", "Lait entier", "Œufs", "Beurre"],
            1_798_200_000_000,
        ),
        "tel-d",
    ));
    banc.distant(titree(
        "tel-v",
        "Vacances",
        &["Réserver l’avion"],
        1_798_050_000_000,
    ));
    let mut r = Rendu::nouveau();
    let _ = crate::redaction::polices::installer_depuis(
        &r.ctx,
        crate::redaction::polices::dossier_systeme().as_deref(),
    );
    let mut ecran = EcranSynchro::default();
    ecran.ouvrir(banc.contexte.clone(), banc.connexion(), "Téléphone", &r.ctx);
    let mut capturer = |nom: &str, ecran: &mut EcranSynchro| {
        for prereglage in [Prereglage::Sombre, Prereglage::Clair] {
            let theme = prereglage.theme(Mode::Complete);
            crate::theme::appliquer(&theme, &r.ctx);
            let mut image = r.image(|ctx| ecran.afficher(ctx, &theme));
            for _ in 0..3 {
                image = r.image(|ctx| ecran.afficher(ctx, &theme));
            }
            rasteriser(&r, &image, theme.fond)
                .save(sortie.join(format!("doubles-{nom}-{}.png", prereglage.cle())))
                .unwrap();
        }
    };
    let ctx = egui::Context::default();
    attendre(&ctx, &mut ecran, |e| matches!(e.phase, Phase::Revue { .. }));
    capturer("1-revue", &mut ecran);
    let Phase::Revue { modele, .. } = &mut ecran.phase else {
        unreachable!()
    };
    modele.choisir("tel-c", ChoixCarte::Fusionner);
    modele.choisir("tel-v", ChoixCarte::GarderDistant);
    capturer("2-fusion", &mut ecran);
    ecran.voir_doubles();
    capturer("3-deja-doubles", &mut ecran);
}

// ---------------------------------------------------------------- notes en double, cas limites

/// Les textes dessinés, une fois la mise en page posée.
fn textes_affiches(ctx: &egui::Context, ecran: &mut EcranSynchro) -> Vec<String> {
    let mut textes = Vec::new();
    for _ in 0..3 {
        let taille = egui::vec2(1400.0, 1000.0);
        let entree = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, taille)),
            ..egui::RawInput::default()
        };
        let theme = Prereglage::Sombre.theme(Mode::Complete);
        let sortie = ctx.run(entree, |ctx| ecran.afficher(ctx, &theme));
        textes = (sortie.shapes.iter())
            .filter_map(|forme| match &forme.shape {
                egui::Shape::Text(t) => Some(t.galley.text().to_owned()),
                _ => None,
            })
            .collect();
    }
    textes
}

fn gras(debut: i32, fin: i32) -> StyleSpan {
    StyleSpan {
        bold: true,
        ..StyleSpan::nouvelle(debut, fin)
    }
}

fn session_ouverte(magasin: &Arc<Magasin>) -> SessionRapide {
    let debut = Instant::now();
    loop {
        match SessionRapide::ouvrir(magasin, || {}) {
            Ok(session) => return session,
            Err(_) => {
                assert!(debut.elapsed() < PATIENCE);
                std::thread::sleep(Duration::from_millis(20));
            }
        }
    }
}

/// Note rapide créée ici, et la même sur le téléphone, avec ses propres identifiants.
fn note_rapide_des_deux_cotes(banc: &Banc) -> String {
    let ops = Operations::new(&banc.contexte.magasin, &banc.contexte.trousseau);
    let id = ops.creer_note_rapide("Courses\npain").unwrap();
    let ici = banc.local(&id).unwrap();
    let dossier = banc.local(ici.parent_id.as_deref().unwrap()).unwrap();
    banc.distant(Item {
        id: "tel-dossier".into(),
        ..dossier
    });
    let mut la_bas = Item {
        id: "tel-note".into(),
        parent_id: Some("tel-dossier".into()),
        ..ici
    };
    for bloc in &mut la_bas.blocks {
        bloc.id = note36_core::modele::nouvel_id();
    }
    banc.distant(la_bas);
    id
}

/// Même texte, une ligne en gras d'un côté : une mise en forme à choisir, aucune ligne répétée.
#[test]
fn mise_en_forme_seule_differente() {
    let banc = Banc::nouveau();
    let mut pc = titree("pc-c", "Courses", &["Pain\nLait"], 5);
    pc.blocks[0].spans = vec![gras(5, 9)];
    banc.poser(vec![pc]);
    banc.distant(titree("tel-c", "Courses", &["Pain\nLait"], 9));
    let analysee = banc.analyser();
    let modele = banc.modele(&analysee);
    let carte = &modele.cartes[0];
    let passages = carte.passages_a_choisir(&Libelles::synchro("Téléphone", true));
    assert_eq!(passages.len(), 1);
    assert_eq!(passages[0].quoi, "Mise en forme");
    assert_eq!(passages[0].options.len(), 2);
    assert_eq!(carte.passages, [ChoixPoint::Pc]);
    assert_eq!(carte.apercu_fusion().unwrap(), ["Pain", "Lait"]);
}

/// Trier les notes déjà en double referait l'analyse : pas pendant qu'on choisit.
#[test]
fn trier_les_doubles_n_efface_pas_les_choix_en_cours() {
    let banc = Banc::nouveau();
    let (un, deux) = (
        titree("un", "Idées", &["a"], 1),
        titree("deux", "Idées", &["b"], 2),
    );
    banc.poser(vec![
        un.clone(),
        deux.clone(),
        titree("pc-c", "Courses", &["x"], 1),
    ]);
    banc.distant(un);
    banc.distant(deux);
    banc.distant(titree("tel-c", "Courses", &["y"], 1));
    let ctx = egui::Context::default();
    let mut ecran = EcranSynchro::default();
    ecran.ouvrir(banc.contexte.clone(), banc.connexion(), "Téléphone", &ctx);
    attendre(&ctx, &mut ecran, |e| matches!(e.phase, Phase::Revue { .. }));
    let textes = textes_affiches(&ctx, &mut ecran);
    assert!(
        textes.iter().any(|t| t == "Choisir lesquelles garder"),
        "{textes:?}"
    );
    let Phase::Revue { modele, .. } = &mut ecran.phase else {
        unreachable!()
    };
    modele.choisir("tel-c", ChoixCarte::GarderPc);
    let textes = textes_affiches(&ctx, &mut ecran);
    assert!(
        !textes.iter().any(|t| t == "Choisir lesquelles garder"),
        "{textes:?}"
    );
    assert!(
        textes.iter().any(|t| t == "À trier après cette synchronisation."),
        "{textes:?}"
    );
}

/// Un dossier renommé des deux côtés n'a que son nom à choisir.
#[test]
fn dossier_renomme_des_deux_cotes_sans_garder_les_deux() {
    let banc = Banc::nouveau();
    let dossier = |titre: &str, date| Item {
        genre: ItemType::Folder,
        ..titree("d", titre, &[], date)
    };
    banc.poser(vec![dossier("Voyages", 1)]);
    banc.distant(dossier("Voyages", 1));
    let a = banc.analyser();
    banc.appliquer(&a, &banc.modele(&a));
    banc.poser(vec![dossier("Vacances", 5)]);
    banc.distant(dossier("Voyage 2026", 9));
    let mut modele = banc.modele(&banc.analyser());
    assert_eq!(
        modele.cartes[0].choix_permis(),
        [ChoixCarte::GarderDistant, ChoixCarte::GarderPc]
    );
    // « Garder les deux » demandé pour toutes les cartes ne s'y applique pas.
    modele.choisir_pour_le_reste(ChoixCarte::GarderLesDeux);
    assert!(modele.choix.is_empty());
}

/// La version protégée n'est gardée qu'une fois son dossier ouvert : l'autre part chiffrée.
#[test]
fn garder_la_version_protegee_demande_le_mot_de_passe() {
    let pc = Item {
        encrypted: Some("x".into()),
        blocks: Vec::new(),
        lock_owner_id: Some("coffre".into()),
        ..titree("n", "Code", &[], 1)
    };
    let telephone = titree("n", "Code", &["secret"], 2);
    let conflit = TypeConflit::ModifieDesDeuxCotes;
    let carte = |pc: &Item, tel: &Item| {
        modele::carte(
            "n",
            conflit,
            Some(pc),
            Some(tel),
            None,
            None,
            &Trousseau::nouveau(),
        )
    };
    assert_eq!(
        carte(&pc, &telephone).choix_permis(),
        [ChoixCarte::GarderDistant, ChoixCarte::GarderLesDeux]
    );
    assert_eq!(
        carte(&telephone, &pc).choix_permis(),
        [ChoixCarte::GarderPc, ChoixCarte::GarderLesDeux]
    );
    assert_eq!(carte(&pc, &pc).choix_permis().len(), 3);
}

/// Une frappe pas encore écrite quand la note est réunie : aucune fausse alerte, rien de perdu.
#[test]
fn frappe_en_cours_pendant_la_reunion() {
    let banc = Banc::nouveau();
    let magasin = Arc::clone(&banc.contexte.magasin);
    let id = note_rapide_des_deux_cotes(&banc);
    let mut session = session_ouverte(&magasin);
    session.ouvrir_note(&magasin, &id);
    let edition = &mut session.onglets.actif_mut().unwrap().contenu.redaction.edition;
    let mut blocs = edition.doc.vers_blocs();
    blocs.last_mut().unwrap().text.push_str(" et lait");
    edition.doc = note36_core::lignes::Document::depuis_blocs(blocs);
    edition.generation += 1;
    passer(&banc, true);
    session.rafraichir(&magasin);
    assert!(session.tout_enregistrer() || session.attendre_ecritures(&magasin, Duration::from_secs(10)));
    let onglet = session.onglets.actif().unwrap();
    assert_eq!(onglet.id, "tel-note");
    assert!(onglet.contenu.conflit.is_none());
    let ecrite = banc.local("tel-note").unwrap();
    assert!(
        ecrite.blocks.last().unwrap().text.ends_with("pain et lait"),
        "{ecrite:?}"
    );
}

/// Ctrl+Maj+T après la réunion rouvre la note sous son nouvel identifiant.
#[test]
fn rouvrir_un_onglet_ferme_avant_la_reunion() {
    let banc = Banc::nouveau();
    let magasin = Arc::clone(&banc.contexte.magasin);
    let id = note_rapide_des_deux_cotes(&banc);
    let mut session = session_ouverte(&magasin);
    session.ouvrir_note(&magasin, &id);
    session.fermer(session.onglets.index_actif().unwrap());
    assert!(session.onglets.actif().is_none() && session.peut_rouvrir());
    passer(&banc, true);
    session.rafraichir(&magasin);
    session.rouvrir_ferme(&magasin);
    assert_eq!(session.onglets.actif().map(|o| o.id.as_str()), Some("tel-note"));
}

/// Le nom annoncé par « Garder les deux » est celui qui est donné, même si « (2) » est pris.
#[test]
fn nom_annonce_et_nom_donne() {
    let annonce = |phrase: &str, titre: &str| {
        assert!(
            phrase.contains(&format!("«\u{a0}{titre}\u{a0}»")),
            "{phrase} / {titre}"
        );
    };
    let banc = Banc::nouveau();
    banc.poser(vec![
        titree("un", "Idées", &["a"], 1),
        titree("deux", "Idées", &["b"], 2),
        titree("trois", "Idées (2)", &["c"], 2),
        titree("quatre", "Liste (PC)", &["d"], 2),
        titree("cinq", "Liste", &["e"], 2),
    ]);
    let (magasin, trousseau) = (&banc.contexte.magasin, &banc.contexte.trousseau);
    let paires = execution::doubles(magasin).unwrap();
    let items = magasin.lire().unwrap();
    let mut modele = Modele::des_doubles(&items, &paires, trousseau);
    let id = modele.cartes[0].id.clone();
    let phrase = modele.cartes[0].consequence(ChoixCarte::GarderLesDeux, &Libelles::doubles());
    modele.choisir(&id, ChoixCarte::GarderLesDeux);
    drop(items);
    execution::trancher_doubles(magasin, trousseau, &paires, &modele.choix_moteur()).unwrap();
    annonce(&phrase, &banc.local(&paires[0].seconde).unwrap().title);

    // Pendant la synchronisation : la copie de ce PC.
    banc.distant(titree("tel", "Liste", &["f"], 3));
    let analysee = banc.analyser();
    let mut modele = banc.modele(&analysee);
    let libelles = Libelles::synchro("Téléphone", true);
    let phrase = modele.cartes[0].consequence(ChoixCarte::GarderLesDeux, &libelles);
    modele.choisir("tel", ChoixCarte::GarderLesDeux);
    banc.appliquer(&analysee, &modele);
    annonce(&phrase, "Liste (PC 2)");
    assert!(magasin.lire().unwrap().iter().any(|i| i.title == "Liste (PC 2)"));
}

/// Une fusion qui dépasse ce qu'une note peut contenir est annoncée et ne s'applique pas.
#[test]
fn fusion_trop_longue_annoncee() {
    let banc = Banc::nouveau();
    let moitie = |lettre: &str| lettre.repeat(note36_core::operations::TEXTE_MAX * 2 / 3);
    banc.poser(vec![titree("pc", "Long", &[&moitie("a")], 1)]);
    banc.distant(titree("tel", "Long", &[&moitie("b")], 1));
    let mut modele = banc.modele(&banc.analyser());
    let carte = &modele.cartes[0];
    assert!(carte.trop_longue);
    let phrase = carte.consequence(ChoixCarte::Fusionner, &Libelles::synchro("Téléphone", true));
    assert!(phrase.starts_with("Trop long"), "{phrase}");
    modele.choisir("tel", ChoixCarte::Fusionner);
    assert!(!modele.peut_appliquer());
    modele.cartes[0].choisir_passage(0, ChoixPoint::Pc);
    assert!(!modele.cartes[0].trop_longue && modele.peut_appliquer());
}
