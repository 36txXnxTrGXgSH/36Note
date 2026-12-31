//! Tests des restes en clair d'une note protégée après coup. Notes et mots de passe inventés.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use crate::chiffrement::{self, Cle, JETON_CONTROLE, TAILLE_SEL, en_base64};
use crate::corbeille::Origine;
use crate::essais::DossierTemporaire;
use crate::journal_ia::{Ecriture, ErreurJournal, JournalIa};
use crate::magasin::{Emplacement, ErreurMagasin, Magasin, charger};
use crate::modele::{Block, Item, ItemType, LockInfo};
use crate::operations::Operations;
use crate::traces::effacer;
use crate::trousseau::Trousseau;

const SECRET: &str = "secret-invente";
const AUTRE: &str = "texte-ordinaire";
const TRONQUEE: &str = r#"{"id":"coupee","horodatage":12,"cli"#;

struct Banc {
    dossier: DossierTemporaire,
    magasin: Magasin,
    trousseau: Trousseau,
}

fn note(id: &str, texte: &str) -> Item {
    Item {
        id: id.into(),
        title: format!("note {id}"),
        blocks: vec![Block {
            text: texte.into(),
            ..Block::default()
        }],
        ..Item::default()
    }
}

fn verrou() -> (LockInfo, Cle) {
    let sel = [9u8; TAILLE_SEL];
    let cle = chiffrement::deriver_cle("coffre-traces-invente", &sel, 1);
    let verrou = LockInfo {
        salt: en_base64(&sel),
        check: chiffrement::chiffrer_texte(&cle, JETON_CONTROLE).unwrap(),
        biometric: None,
        auto_relock: false,
        iterations: 1,
        extra: Default::default(),
    };
    (verrou, cle)
}

impl Banc {
    /// Deux notes en clair (« n », secrète, et « m »), toutes deux modifiées par une IA : leur
    /// texte est dans le journal, une archive, la copie de secours et la base d'une source.
    fn nouveau() -> Self {
        let dossier = DossierTemporaire::nouveau();
        let (magasin, _) = Magasin::ouvrir(Emplacement::dans(dossier.chemin())).unwrap();
        let banc = Self {
            dossier,
            magasin,
            trousseau: Trousseau::nouveau(),
        };
        let (n, m) = (note("n", SECRET), note("m", AUTRE));
        for _ in 0..2 {
            let items = vec![n.clone(), m.clone()];
            banc.magasin
                .modifier(|base| {
                    *base = items;
                    Ok::<_, ErreurMagasin>(())
                })
                .unwrap();
        }
        for item in [&n, &m] {
            JournalIa::new(&banc.magasin)
                .noter(Ecriture {
                    client: "Client MCP inventé".into(),
                    outil: "ajouter".into(),
                    cible: item.id.clone(),
                    resume: "ajout de 1 bloc".into(),
                    avant: Some(note(&item.id, "")),
                    apres: Some(item.clone()),
                    id_entree_corbeille: None,
                })
                .unwrap();
        }
        let journal = banc.magasin.emplacement().journal_ia();
        let mut contenu = fs::read_to_string(&journal).unwrap();
        fs::write(banc.archive(), &contenu).unwrap();
        contenu.push_str(TRONQUEE);
        fs::write(&journal, contenu).unwrap();
        let bases = banc.dossier.chemin().join("sync/telephone/base");
        fs::create_dir_all(&bases).unwrap();
        for item in [&n, &m] {
            fs::write(
                bases.join(format!("{}.json", item.id)),
                serde_json::to_vec(item).unwrap(),
            )
            .unwrap();
        }
        assert_eq!(
            banc.fichiers_avec(SECRET).len(),
            5,
            "{:?}",
            banc.fichiers_avec(SECRET)
        );
        banc
    }

    fn archive(&self) -> PathBuf {
        self.dossier.chemin().join("ia-journal-20260102-030405.jsonl")
    }

    fn ops(&self) -> Operations<'_> {
        Operations::new(&self.magasin, &self.trousseau)
    }

    /// Fichiers du dossier des données où ce texte se lit.
    fn fichiers_avec(&self, texte: &str) -> Vec<PathBuf> {
        fn parcourir(dossier: &Path, texte: &str, trouves: &mut Vec<PathBuf>) {
            for entree in fs::read_dir(dossier).unwrap().flatten() {
                let chemin = entree.path();
                if chemin.is_dir() {
                    parcourir(&chemin, texte, trouves);
                } else if String::from_utf8_lossy(&fs::read(&chemin).unwrap_or_default()).contains(texte) {
                    trouves.push(chemin);
                }
            }
        }
        let mut trouves = Vec::new();
        parcourir(self.dossier.chemin(), texte, &mut trouves);
        trouves
    }

    fn coffre_ouvert(&self) {
        let (verrou, cle) = verrou();
        self.magasin
            .modifier(|base| {
                base.push(Item {
                    id: "coffre".into(),
                    genre: ItemType::Folder,
                    lock_owner_id: Some("coffre".into()),
                    lock: Some(verrou),
                    ..Item::default()
                });
                Ok::<_, ErreurMagasin>(())
            })
            .unwrap();
        self.trousseau.ouvrir("coffre", cle);
    }
}

#[test]
fn proteger_efface_le_texte_reste_ailleurs() {
    let banc = Banc::nouveau();
    let avant: BTreeMap<PathBuf, String> = [banc.magasin.emplacement().journal_ia(), banc.archive()]
        .into_iter()
        .map(|c| (c.clone(), fs::read_to_string(c).unwrap()))
        .collect();
    let (verrou, cle) = verrou();
    banc.ops().proteger_avec("n", verrou, cle).unwrap();

    assert_eq!(banc.fichiers_avec(SECRET), Vec::<PathBuf>::new());
    // Le reste du journal est intact, à l'octet près, ligne illisible comprise.
    for (chemin, contenu) in avant {
        let apres = fs::read_to_string(&chemin).unwrap();
        assert_eq!(apres.lines().count(), contenu.lines().count(), "{chemin:?}");
        for (ancienne, nouvelle) in contenu.lines().zip(apres.lines()) {
            if !ancienne.contains(SECRET) {
                assert_eq!(nouvelle, ancienne);
            }
        }
    }
    // La ligne effacée reste au journal, sans contenu ni annulation possible.
    let lignes = JournalIa::new(&banc.magasin).lister(0, None).unwrap();
    let ligne = lignes.iter().find(|l| l.cible == "n").unwrap();
    let apres = ligne.apres.as_ref().unwrap();
    assert!(apres.blocks.is_empty() && apres.title == "note n");
    assert_eq!(ligne.resume, "ajout de 1 bloc");
    assert!(matches!(
        banc.ops().annuler(&ligne.id),
        Err(ErreurJournal::ModifieDepuis { .. })
    ));
    // La copie de secours sert toujours : c'est l'état protégé.
    fs::write(banc.magasin.emplacement().donnees(), b"abime").unwrap();
    let relu = charger(banc.magasin.emplacement()).unwrap().items;
    assert!(relu.iter().any(|i| i.id == "n" && i.encrypted.is_some()));
}

#[test]
fn entrer_dans_un_coffre_efface_le_texte_reste_ailleurs() {
    let banc = Banc::nouveau();
    banc.coffre_ouvert();
    banc.ops().deplacer("n", Some("coffre")).unwrap();
    assert_eq!(banc.fichiers_avec(SECRET), Vec::<PathBuf>::new());

    let banc = Banc::nouveau();
    banc.coffre_ouvert();
    banc.ops()
        .deplacer_ensemble(&["n".to_owned()], Some("coffre"))
        .unwrap();
    assert_eq!(banc.fichiers_avec(SECRET), Vec::<PathBuf>::new());
    assert!(!banc.fichiers_avec(AUTRE).is_empty());
}

/// Partie à la corbeille avec son dossier, revenue par la synchronisation, puis protégée : l'ancienne
/// version quitte l'entrée du dossier, chiffrée. Le dossier et elle se restaurent toujours.
#[test]
fn version_supprimee_avec_son_dossier_chiffree_a_son_tour() {
    let banc = Banc::nouveau();
    let dossier = Item {
        id: "d".into(),
        genre: ItemType::Folder,
        ..Item::default()
    };
    let ranger = |ids: &[&str]| {
        banc.magasin
            .modifier(|base| {
                base.retain(|i| i.id != "d");
                base.push(dossier.clone());
                for item in base.iter_mut().filter(|i| ids.contains(&i.id.as_str())) {
                    item.parent_id = Some("d".into());
                }
                Ok::<_, ErreurMagasin>(())
            })
            .unwrap();
    };
    ranger(&["n", "m"]);
    banc.ops().supprimer("d", Origine::Application).unwrap();
    banc.magasin
        .modifier(|base| {
            base.push(note("n", SECRET));
            Ok::<_, ErreurMagasin>(())
        })
        .unwrap();
    ranger(&["n"]);
    let (verrou, cle) = verrou();
    banc.ops().proteger_avec("d", verrou, cle).unwrap();

    assert_eq!(banc.fichiers_avec(SECRET), Vec::<PathBuf>::new());
    let entrees = banc.ops().lister_corbeille().unwrap();
    assert_eq!(entrees.len(), 2);
    for entree in entrees {
        banc.ops().restaurer(&entree.id_entree).unwrap();
    }
    let base = banc.magasin.lire().unwrap();
    let textes: Vec<String> = (base.iter().filter(|i| i.est_note()))
        .map(|i| banc.trousseau.blocs_de(i).unwrap()[0].text.clone())
        .collect();
    assert_eq!(textes.iter().filter(|t| *t == SECRET).count(), 2);
    assert_eq!(textes.iter().filter(|t| *t == AUTRE).count(), 1);
}

/// Protection posée puis retirée : la note redevient telle que la ligne la décrit, mais le texte
/// d'avant n'est plus là ; l'annuler viderait la note.
#[test]
fn une_ligne_sans_son_texte_ne_s_annule_jamais() {
    let banc = Banc::nouveau();
    let ligne = JournalIa::new(&banc.magasin)
        .noter(Ecriture {
            client: "Client MCP inventé".into(),
            outil: "modifier_note".into(),
            cible: "n".into(),
            resume: "texte changé".into(),
            avant: Some(note("n", "texte d'avant")),
            apres: Some(note("n", SECRET)),
            id_entree_corbeille: None,
        })
        .unwrap();
    let (verrou, cle) = verrou();
    banc.ops().proteger_avec("n", verrou, cle).unwrap();
    banc.ops().retirer_protection("n").unwrap();
    assert!(matches!(
        banc.ops().annuler(&ligne.id),
        Err(ErreurJournal::ModifieDepuis { .. })
    ));
    assert_eq!(banc.magasin.lire().unwrap()[0].blocks[0].text, SECRET);
}

/// Un déplacement ordinaire ne touche à rien : la copie de secours garde l'état d'avant.
#[test]
fn deplacer_hors_de_tout_coffre_n_efface_rien() {
    let banc = Banc::nouveau();
    banc.magasin
        .modifier(|base| {
            base.push(Item {
                id: "d".into(),
                genre: ItemType::Folder,
                ..Item::default()
            });
            Ok::<_, ErreurMagasin>(())
        })
        .unwrap();
    let journal = fs::read(banc.magasin.emplacement().journal_ia()).unwrap();
    banc.ops().deplacer("n", Some("d")).unwrap();
    assert_eq!(
        fs::read(banc.magasin.emplacement().journal_ia()).unwrap(),
        journal
    );
    let secours: serde_json::Value =
        serde_json::from_slice(&fs::read(banc.magasin.emplacement().secours()).unwrap()).unwrap();
    assert_eq!(secours["items"][0]["parentId"], serde_json::Value::Null);
}

/// Supprimée pour de bon (corbeille vidée, note temporaire expirée), une note ne se lit plus non
/// plus dans le journal.
#[test]
fn une_suppression_definitive_efface_le_texte_du_journal() {
    let banc = Banc::nouveau();
    let entree = banc.ops().supprimer("n", Origine::Application).unwrap().id_entree;
    let journal = || {
        fs::read_to_string(banc.magasin.emplacement().journal_ia()).unwrap()
            + &fs::read_to_string(banc.archive()).unwrap()
    };
    assert!(
        journal().contains(SECRET),
        "encore dans la corbeille : restaurable"
    );
    banc.ops().vider(&entree).unwrap();
    assert!(!journal().contains(SECRET));
    assert!(journal().contains(AUTRE));

    let banc = Banc::nouveau();
    banc.magasin
        .modifier(|base| {
            base[0].expires_at = Some(1_000);
            Ok::<_, ErreurMagasin>(())
        })
        .unwrap();
    assert_eq!(banc.ops().purger_expirees(2_000).unwrap(), ["n"]);
    let journal = fs::read_to_string(banc.magasin.emplacement().journal_ia()).unwrap();
    assert!(!journal.contains(SECRET) && journal.contains(AUTRE));
}

/// À chaque lancement, seules les lignes qui citent une note protégée sont décodées, et une
/// archive déjà nettoyée pour ces notes n'est pas relue. Elle l'est si elle change, ou si une autre
/// note est protégée depuis.
#[test]
fn journal_deja_nettoye_ni_relu_ni_decode() {
    let banc = Banc::nouveau();
    let decodees = || crate::journal_ia::LIGNES_DECODEES.take();
    banc.coffre_ouvert();
    banc.ops().deplacer("n", Some("coffre")).unwrap();
    effacer(&banc.magasin, &banc.trousseau).unwrap();
    assert!(banc.fichiers_avec(SECRET).is_empty());
    decodees();

    // La ligne de « n » du journal courant, et elle seule : pas celle de « m », ni l'archive.
    effacer(&banc.magasin, &banc.trousseau).unwrap();
    assert_eq!(decodees(), 1);

    // Archive changée : relue.
    let mut ligne: serde_json::Value = serde_json::from_str(
        fs::read_to_string(banc.archive())
            .unwrap()
            .lines()
            .next()
            .unwrap(),
    )
    .unwrap();
    ligne["apres"]["blocks"] = serde_json::json!([{"id": "b", "text": SECRET}]);
    fs::write(banc.archive(), format!("{ligne}\n")).unwrap();
    effacer(&banc.magasin, &banc.trousseau).unwrap();
    assert!(banc.fichiers_avec(SECRET).is_empty());

    // Autre note protégée : tout est relu.
    let archive = banc.dossier.chemin().join("ia-journal-20260102-030406.jsonl");
    fs::write(&archive, format!("{ligne}\n").replace("\"n\"", "\"m\"")).unwrap();
    effacer(&banc.magasin, &banc.trousseau).unwrap();
    assert_eq!(banc.fichiers_avec(SECRET), [archive]);
    banc.ops().deplacer("m", Some("coffre")).unwrap();
    effacer(&banc.magasin, &banc.trousseau).unwrap();
    assert!(banc.fichiers_avec(SECRET).is_empty() && banc.fichiers_avec(AUTRE).is_empty());
}
