//! Avis de suppression du PC (FR-074). Données inventées.

use std::fs;

use serde_json::Value;

use super::*;
use crate::echange;
use crate::essais::DossierTemporaire;
use crate::magasin::{Magasin, charger};
use crate::modele::{Block, Item, ItemType};
use crate::trousseau::Trousseau;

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

    fn avis(&self) -> Vec<AvisSuppression> {
        lire(&self.magasin).unwrap()
    }

    fn ids_avis(&self) -> Vec<String> {
        let mut ids: Vec<String> = self.avis().into_iter().map(|a| a.id).collect();
        ids.sort();
        ids
    }

    fn emplacement(&self) -> &Emplacement {
        self.magasin.emplacement()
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

#[test]
fn supprimer_note_un_avis_par_element_descendants_compris() {
    let banc = Banc::nouveau();
    banc.poser(vec![
        dossier("d", None),
        dossier("d2", Some("d")),
        note("n1", Some("d")),
        note("n2", Some("d2")),
        note("autre", None),
    ]);
    banc.ops().supprimer("d", Origine::Application).unwrap();
    assert_eq!(banc.ids_avis(), ["d", "d2", "n1", "n2"]);
    let avis = banc.avis();
    assert!(avis.iter().all(|a| a.origine == ORIGINE_PC));
    // Une seule date pour toute la suppression : celle de l'entrée de corbeille.
    let entree = &banc
        .magasin
        .lire_fichier::<crate::corbeille::Corbeille>()
        .unwrap()
        .valeur
        .entrees[0];
    assert!(avis.iter().all(|a| a.supprime_le == entree.supprime_le));
}

#[test]
fn origines_ia_et_synchro() {
    let banc = Banc::nouveau();
    banc.poser(vec![note("a", None), note("b", None)]);
    banc.ops().supprimer("a", Origine::Ia).unwrap();
    banc.ops().supprimer("b", Origine::Synchro).unwrap();
    let origines: Vec<(String, String)> = banc.avis().into_iter().map(|a| (a.id, a.origine)).collect();
    assert!(origines.contains(&("a".into(), ORIGINE_IA.into())));
    assert!(origines.contains(&("b".into(), ORIGINE_SYNCHRO.into())));
}

#[test]
fn format_identique_a_android() {
    let banc = Banc::nouveau();
    banc.poser(vec![note("a", None)]);
    banc.ops().supprimer("a", Origine::Application).unwrap();
    let texte = fs::read_to_string(chemin(banc.emplacement())).unwrap();
    let valeur: Value = serde_json::from_str(&texte).unwrap();
    let liste = valeur.as_array().expect("une liste JSON, comme Android");
    assert_eq!(liste.len(), 1);
    let objet = liste[0].as_object().unwrap();
    let mut cles: Vec<&str> = objet.keys().map(String::as_str).collect();
    cles.sort_unstable();
    assert_eq!(cles, ["id", "origine", "supprimeLe"]);
    // Et le fichier d'Android se relit tel quel (champ inconnu gardé, origine absente → pc).
    fs::write(
        chemin(banc.emplacement()),
        r#"[{"id":"x","supprimeLe":5,"origine":"telephone","futur":1},{"id":"y","supprimeLe":6}]"#,
    )
    .unwrap();
    let avis = banc.avis();
    assert_eq!(avis[0].origine, "telephone");
    assert_eq!(avis[0].extra.get("futur"), Some(&Value::from(1)));
    assert_eq!(avis[1].origine, ORIGINE_PC);
}

#[test]
fn restaurer_retire_les_avis() {
    let banc = Banc::nouveau();
    banc.poser(vec![
        dossier("d", None),
        note("n", Some("d")),
        note("garde", None),
    ]);
    banc.ops().supprimer("garde", Origine::Application).unwrap();
    let id_entree = banc.ops().supprimer("d", Origine::Application).unwrap().id_entree;
    assert_eq!(banc.ids_avis(), ["d", "garde", "n"]);
    banc.ops().restaurer(&id_entree).unwrap();
    assert_eq!(banc.ids_avis(), ["garde"]);
}

#[test]
fn restaurer_sous_de_nouveaux_ids_garde_les_avis_des_anciens() {
    let banc = Banc::nouveau();
    banc.poser(vec![note("n", None)]);
    let id_entree = banc.ops().supprimer("n", Origine::Application).unwrap().id_entree;
    // L'id a été repris entre-temps : la copie restaurée reçoit un nouvel id.
    banc.poser(vec![note("n", None)]);
    let restaures = banc.ops().restaurer(&id_entree).unwrap();
    assert_ne!(restaures, ["n"]);
    // « n » est présent (l'autre note) : son avis est oublié au lancement, pas avant.
    assert_eq!(banc.ids_avis(), ["n"]);
    assert_eq!(banc.ops().purger_avis_suppression(maintenant_ms()).unwrap(), 1);
    assert!(banc.avis().is_empty());
}

#[test]
fn expiration_note_des_avis() {
    let banc = Banc::nouveau();
    let mut temporaire = dossier("t", None);
    temporaire.expires_at = Some(1_000);
    banc.poser(vec![temporaire, note("dedans", Some("t")), note("reste", None)]);
    let retires = banc.ops().purger_expirees(2_000).unwrap();
    assert_eq!(retires.len(), 2);
    assert_eq!(banc.ids_avis(), ["dedans", "t"]);
    assert!(
        banc.avis()
            .iter()
            .all(|a| a.origine == ORIGINE_EXPIRATION && a.supprime_le == 2_000)
    );
}

#[test]
fn purge_au_lancement_180_jours() {
    let banc = Banc::nouveau();
    let jour = 86_400_000_i64;
    let maintenant = 1_000 * jour;
    noter_sous_verrou(
        banc.emplacement(),
        &["vieux".to_owned()],
        ORIGINE_PC,
        maintenant - 181 * jour,
    )
    .unwrap();
    noter_sous_verrou(
        banc.emplacement(),
        &["limite".to_owned()],
        ORIGINE_PC,
        maintenant - 180 * jour,
    )
    .unwrap();
    noter_sous_verrou(
        banc.emplacement(),
        &["recent".to_owned()],
        ORIGINE_PC,
        maintenant - jour,
    )
    .unwrap();
    assert_eq!(banc.ops().purger_avis_suppression(maintenant).unwrap(), 1);
    assert_eq!(banc.ids_avis(), ["limite", "recent"]);
    // Sans avis du tout : rien n'est écrit.
    let vide = Banc::nouveau();
    assert_eq!(vide.ops().purger_avis_suppression(maintenant).unwrap(), 0);
    assert!(!chemin(vide.emplacement()).exists());
}

#[test]
fn jamais_dans_un_item_ni_dans_un_36note() {
    let banc = Banc::nouveau();
    banc.poser(vec![note("a", None), note("b", None)]);
    banc.ops().supprimer("a", Origine::Application).unwrap();
    let racine = banc.emplacement().racine();
    let donnees = fs::read_to_string(banc.emplacement().donnees()).unwrap();
    assert!(!donnees.contains("supprimeLe"));
    let items = charger(banc.emplacement()).unwrap().items;
    let export = echange::exporter(racine, &items).unwrap();
    assert!(!export.contains("supprimeLe"));
    // Le fichier vit dans `sync/`, à part.
    assert!(chemin(banc.emplacement()).starts_with(banc.emplacement().sync()));
}

#[test]
fn principal_illisible_copie_de_secours_relue() {
    let banc = Banc::nouveau();
    banc.poser(vec![note("a", None), note("b", None)]);
    banc.ops().supprimer("a", Origine::Application).unwrap();
    banc.ops().supprimer("b", Origine::Application).unwrap(); // la copie contient « a »
    fs::write(chemin(banc.emplacement()), "[{ illisible").unwrap();
    assert_eq!(banc.ids_avis(), ["a"]);
    // Le contenu illisible est gardé à part, une seule fois.
    banc.ids_avis();
    let copies = fs::read_dir(banc.emplacement().sync())
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().contains(".illisible-"))
        .count();
    assert_eq!(copies, 1);
}

#[test]
fn retirer_sans_avis_n_ecrit_rien() {
    let banc = Banc::nouveau();
    assert_eq!(
        retirer_sous_verrou(banc.emplacement(), &["x".to_owned()]).unwrap(),
        0
    );
    assert!(!chemin(banc.emplacement()).exists());
}
