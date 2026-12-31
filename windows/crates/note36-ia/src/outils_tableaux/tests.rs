//! Outils des tableaux : la logique pure, puis le serveur complet sur des données inventées.

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use note36_core::journal_ia::JournalIa;
use note36_core::magasin::{Emplacement, ErreurMagasin, Magasin};
use note36_core::modele::{ItemType, LockInfo, StyleSpan};

use super::*;
use crate::outils::Registre;
use crate::serveur::Serveur;

fn gras(start: i32, end: i32) -> StyleSpan {
    StyleSpan {
        start,
        end,
        color_index: None,
        size_step: 0,
        bold: true,
        italic: false,
        underline: false,
        strike: false,
        highlight: None,
        position: 0,
        taille_pt: None,
        code: false,
        mono: false,
        majuscules: false,
        extra: Default::default(),
    }
}

fn lignes(l: &[&[&str]]) -> Vec<Vec<String>> {
    l.iter()
        .map(|ligne| ligne.iter().map(|c| (*c).to_owned()).collect())
        .collect()
}

#[test]
fn lignes_inegales_completees() {
    let bloc = bloc_tableau(&lignes(&[&["a", "b", "c"], &["d"]]), false);
    let table = bloc.table.unwrap();
    assert_eq!(table.rows, lignes(&[&["a", "b", "c"], &["d", "", ""]]));
    assert!(!table.header_row);
    assert_eq!(bloc.genre, BlockType::Table);
}

#[test]
fn modifier_une_cellule_recale_et_agrandit() {
    let mut bloc = bloc_tableau(&lignes(&[&["Ville", "Prix"], &["Lyon", "12 €"]]), true);
    let id = bloc.id.clone();
    if let Some(table) = bloc.table.as_mut() {
        table
            .cell_spans
            .insert(TableData::cle_cellule(1, 0), vec![gras(0, 4)]);
    }
    let mut blocs = vec![bloc];
    // « Lyon » → « Grand Lyon » : le gras suit le mot.
    modifier_cellule(&mut blocs, &id, 1, 0, "Grand Lyon", false).unwrap();
    let table = blocs[0].table.as_ref().unwrap();
    assert_eq!(table.rows[1][0], "Grand Lyon");
    assert_eq!(table.cell_spans[&TableData::cle_cellule(1, 0)], [gras(6, 10)]);

    // Hors du tableau : refus sans « agrandir », extension avec.
    assert!(matches!(
        modifier_cellule(&mut blocs, &id, 3, 2, "x", false),
        Err(ErreurOperation::Demande { raison }) if raison.contains("agrandir")
    ));
    modifier_cellule(&mut blocs, &id, 3, 2, "x", true).unwrap();
    let table = blocs[0].table.as_ref().unwrap();
    assert_eq!(table.rows.len(), 4);
    assert!(table.rows.iter().all(|l| l.len() == 3));
    assert_eq!(table.rows[3][2], "x");
    assert!(modifier_cellule(&mut blocs, &id, 0, COLONNES_MAX, "x", true).is_err());
    assert!(modifier_cellule(&mut blocs, "inconnu", 0, 0, "x", false).is_err());
}

// ---------------------------------------------------------------- serveur complet

struct Dossier(PathBuf);

impl Dossier {
    fn nouveau() -> Self {
        static RANG: AtomicUsize = AtomicUsize::new(0);
        let chemin = std::env::temp_dir().join(format!(
            "note36-ia-tableaux-{}-{}",
            std::process::id(),
            RANG.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&chemin);
        std::fs::create_dir_all(&chemin).unwrap();
        Self(chemin)
    }
}

impl Drop for Dossier {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

struct Banc {
    dossier: Dossier,
    serveur: Serveur,
}

impl Banc {
    fn nouveau() -> Self {
        let dossier = Dossier::nouveau();
        let (magasin, _) = Magasin::ouvrir(Emplacement::dans(&dossier.0)).unwrap();
        magasin
            .modifier(|base| {
                base.push(Item {
                    id: "n".into(),
                    genre: ItemType::Note,
                    title: "Note inventée".into(),
                    blocks: vec![Block {
                        text: "Introduction".into(),
                        ..Block::default()
                    }],
                    ..Item::default()
                });
                base.push(Item {
                    id: "p".into(),
                    genre: ItemType::Note,
                    title: "Protégée".into(),
                    lock_owner_id: Some("p".into()),
                    lock: Some(LockInfo {
                        salt: "c2Vs".into(),
                        check: "Y29udHJvbGU=".into(),
                        biometric: None,
                        auto_relock: false,
                        iterations: 1,
                        extra: Default::default(),
                    }),
                    encrypted: Some("AAAAAAAAAAAAAAAA".into()),
                    ..Item::default()
                });
                Ok::<_, ErreurMagasin>(())
            })
            .unwrap();
        let mut serveur = Serveur::new(
            Registre::standard().unwrap(),
            Contexte::new(Emplacement::dans(&dossier.0)),
        );
        serveur
            .traiter_ligne(br#"{"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}"#)
            .unwrap();
        Self { dossier, serveur }
    }

    fn appeler(&mut self, outil: &str, arguments: Value) -> (bool, String, Value) {
        let requete = json!({
            "jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": { "name": outil, "arguments": arguments },
        });
        let reponse = self
            .serveur
            .traiter_ligne(requete.to_string().as_bytes())
            .unwrap();
        let reponse: Value = serde_json::from_str(&reponse).unwrap();
        let resultat = &reponse["result"];
        (
            resultat["isError"].as_bool().unwrap(),
            resultat["content"][0]["text"].as_str().unwrap().to_owned(),
            resultat["structuredContent"].clone(),
        )
    }

    fn reussir(&mut self, outil: &str, arguments: Value) -> Value {
        let (erreur, texte, structure) = self.appeler(outil, arguments);
        assert!(!erreur, "{texte}");
        structure
    }

    fn refuser(&mut self, outil: &str, arguments: Value) -> String {
        let (erreur, texte, _) = self.appeler(outil, arguments);
        assert!(erreur, "{texte}");
        texte
    }

    fn fichier(&self) -> Vec<u8> {
        std::fs::read(Emplacement::dans(&self.dossier.0).donnees()).unwrap()
    }

    fn journal(&self) -> usize {
        let magasin = Magasin::ouvrir(Emplacement::dans(&self.dossier.0)).unwrap().0;
        JournalIa::new(&magasin).lister(0, None).unwrap().len()
    }
}

#[test]
fn inserer_lire_modifier() {
    let mut banc = Banc::nouveau();
    let insere = banc.reussir(
        "inserer_tableau",
        json!({ "id": "n", "lignes": [["Ville", "Prix"], ["Lyon"]], "position": 0 }),
    );
    let bloc = insere["bloc"].as_str().unwrap().to_owned();
    let second = banc.reussir(
        "inserer_tableau",
        json!({ "id": "n", "lignes": [["x"]], "entete": false }),
    );

    // Par défaut le premier tableau, qui est en tête de note (position 0).
    let lu = banc.reussir("lire_tableau", json!({ "id": "n" }));
    assert_eq!(lu["bloc"], bloc.as_str());
    assert_eq!(lu["entete"], true);
    assert_eq!(lu["lignes"], json!([["Ville", "Prix"], ["Lyon", ""]]));
    assert_eq!(lu["misesEnForme"], json!({}));
    assert_eq!(lu["images"], json!({}), "aucune image de cellule (FR-141)");
    let deuxieme = banc.reussir("lire_tableau", json!({ "id": "n", "index": 2 }));
    assert_eq!(
        (deuxieme["bloc"].clone(), deuxieme["entete"].clone()),
        (second["bloc"].clone(), json!(false))
    );

    banc.reussir(
        "modifier_cellule",
        json!({ "id": "n", "bloc": bloc, "ligne": 1, "colonne": 1, "texte": "12 €" }),
    );
    banc.reussir(
        "modifier_cellule",
        json!({ "id": "n", "bloc": bloc, "ligne": 2, "colonne": 0, "texte": "Lille", "agrandir": true }),
    );
    let lu = banc.reussir("lire_tableau", json!({ "id": "n", "bloc": bloc }));
    assert_eq!(
        lu["lignes"],
        json!([["Ville", "Prix"], ["Lyon", "12 €"], ["Lille", ""]])
    );
    assert_eq!(banc.journal(), 4, "deux insertions et deux modifications");
}

#[test]
fn refus_des_tableaux() {
    let mut banc = Banc::nouveau();
    let fichier = banc.fichier();
    assert!(
        banc.refuser("lire_tableau", json!({ "id": "n" }))
            .contains("Tableau 1 absent")
    );
    assert!(
        banc.refuser("lire_tableau", json!({ "id": "n", "bloc": "inconnu" }))
            .contains("introuvable")
    );
    for outil in ["lire_tableau", "inserer_tableau"] {
        let arguments = json!({ "id": "p", "lignes": [["x"]] });
        let arguments = if outil == "lire_tableau" {
            json!({ "id": "p" })
        } else {
            arguments
        };
        assert_eq!(banc.refuser(outil, arguments), REFUS_NOTE_PROTEGEE, "{outil}");
    }
    assert!(
        banc.refuser(
            "inserer_tableau",
            json!({ "id": "n", "lignes": [["x"]], "position": 5 })
        )
        .contains("hors")
    );
    assert!(
        banc.refuser(
            "inserer_tableau",
            json!({ "id": "n", "lignes": [["x"]], "position": "debut" })
        )
        .contains("position")
    );
    assert!(
        banc.refuser("inserer_tableau", json!({ "id": "n", "lignes": [] }))
            .starts_with("Arguments non conformes")
    );
    let large = vec!["c"; COLONNES_MAX + 1];
    assert!(
        banc.refuser("inserer_tableau", json!({ "id": "n", "lignes": [large] }))
            .starts_with("Arguments non conformes")
    );
    assert!(
        banc.refuser(
            "modifier_cellule",
            json!({ "id": "n", "bloc": "x", "ligne": 0, "colonne": 0, "texte": "y" })
        )
        .contains("introuvable")
    );
    assert_eq!(banc.fichier(), fichier, "aucun refus n'écrit");
    assert_eq!(banc.journal(), 0);
}

/// Revue de FR-070 : une cellule réécrite à l'identique ne réécrit pas le fichier, ne
/// journalise rien et répond un succès (`inchange`).
#[test]
fn cellule_reecrite_a_l_identique_rien_d_ecrit() {
    let mut banc = Banc::nouveau();
    let insere = banc.reussir("inserer_tableau", json!({ "id": "n", "lignes": [["a", "b"]] }));
    let bloc = insere["bloc"].as_str().unwrap().to_owned();
    let changee = banc.reussir(
        "modifier_cellule",
        json!({ "id": "n", "bloc": bloc, "ligne": 0, "colonne": 1, "texte": "c" }),
    );
    assert_eq!(changee["inchange"], false);
    let (fichier, journal) = (banc.fichier(), banc.journal());
    for (colonne, texte) in [(0, "a"), (1, "c")] {
        let reponse = banc.reussir(
            "modifier_cellule",
            json!({ "id": "n", "bloc": bloc, "ligne": 0, "colonne": colonne, "texte": texte }),
        );
        assert_eq!(reponse["inchange"], true);
        assert_eq!(reponse["modifie"], changee["modifie"], "updatedAt intact");
    }
    assert_eq!(banc.fichier(), fichier);
    assert_eq!(banc.journal(), journal);
}

/// Tableau aux lignes inégales (autre version, fichier retouché) : la cellule manquante est
/// ajoutée, le connecteur ne s'arrête pas.
#[test]
fn modifier_une_cellule_absente_d_une_ligne_plus_courte() {
    let mut bloc = bloc_tableau(&lignes(&[&["a", "b", "c"], &["d", "e", "f"]]), false);
    let id = bloc.id.clone();
    bloc.table.as_mut().unwrap().rows[1].truncate(1);
    let mut blocs = vec![bloc];
    modifier_cellule(&mut blocs, &id, 1, 2, "neuf", false).unwrap();
    assert_eq!(
        blocs[0].table.as_ref().unwrap().rows,
        lignes(&[&["a", "b", "c"], &["d", "", "neuf"]])
    );
}
