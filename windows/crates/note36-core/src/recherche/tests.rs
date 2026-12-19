use std::time::Instant;

use super::*;
use crate::chiffrement::Cle;
use crate::modele::{BlockType, ImageRef, ItemType, TableData};
use crate::trousseau::encoder_blocs;

fn dossier(id: &str, parent: Option<&str>, titre: &str) -> Item {
    Item {
        id: id.into(),
        parent_id: parent.map(Into::into),
        genre: ItemType::Folder,
        title: titre.into(),
        ..Item::default()
    }
}

fn note(id: &str, parent: Option<&str>, titre: &str, blocs: Vec<Block>) -> Item {
    Item {
        id: id.into(),
        parent_id: parent.map(Into::into),
        title: titre.into(),
        blocks: blocs,
        ..Item::default()
    }
}

fn texte(t: &str) -> Block {
    Block {
        text: t.into(),
        ..Block::default()
    }
}

fn tableau(cellules: &[&str]) -> Block {
    Block {
        genre: BlockType::Table,
        table: Some(TableData {
            rows: vec![cellules.iter().map(|c| (*c).to_owned()).collect()],
            ..TableData::default()
        }),
        ..Block::default()
    }
}

fn image(legende: &str) -> Block {
    Block {
        genre: BlockType::Image,
        text: legende.into(),
        image: Some(ImageRef::nouvelle("img", "")),
        ..Block::default()
    }
}

/// Note chiffrée avec `cle`, protégée par `porteur`.
fn note_chiffree(
    id: &str,
    parent: Option<&str>,
    porteur: &str,
    titre: &str,
    cle: &Cle,
    blocs: &[Block],
) -> Item {
    Item {
        encrypted: Some(encoder_blocs(cle, blocs).unwrap()),
        lock_owner_id: Some(porteur.into()),
        ..note(id, parent, titre, Vec::new())
    }
}

fn ids(resultats: &[Resultat]) -> Vec<&str> {
    resultats.iter().map(|r| r.id.as_str()).collect()
}

fn cherche(items: &[Item], trousseau: &Trousseau, requete: &str) -> Vec<Resultat> {
    rechercher(items, trousseau, requete, &Options::default()).unwrap()
}

// ---------------------------------------------------------------- repli

#[test]
fn insensible_a_la_casse_et_aux_accents() {
    let t = Trousseau::nouveau();
    let items = vec![
        note("ecole", None, "École du quartier", Vec::new()),
        note("oeuf", None, "Recette", vec![texte("Battre un œuf entier.")]),
        note("nfd", None, "De\u{301}compose\u{301}", Vec::new()),
        note("noel", None, "NOËL", Vec::new()),
        note("strasse", None, "Straße", Vec::new()),
    ];
    assert_eq!(ids(&cherche(&items, &t, "ecole")), ["ecole"]);
    assert_eq!(ids(&cherche(&items, &t, "ÉCOLE")), ["ecole"]);
    assert_eq!(ids(&cherche(&items, &t, "OEUF")), ["oeuf"]);
    assert_eq!(ids(&cherche(&items, &t, "Œuf")), ["oeuf"]);
    assert_eq!(ids(&cherche(&items, &t, "décomposé")), ["nfd"]);
    assert_eq!(ids(&cherche(&items, &t, "noel")), ["noel"]);
    assert_eq!(ids(&cherche(&items, &t, "strasse")), ["strasse"]);
    assert!(cherche(&items, &t, "écoles").is_empty());
}

#[test]
fn requete_vide_refusee() {
    let t = Trousseau::nouveau();
    for vide in ["", "   ", "\t\n", "\u{301}"] {
        assert_eq!(
            rechercher(&[], &t, vide, &Options::default()),
            Err(ErreurRecherche::RequeteVide),
            "{vide:?}"
        );
    }
}

// ---------------------------------------------------------------- où l'on cherche

#[test]
fn titre_texte_cellules_et_legendes() {
    let t = Trousseau::nouveau();
    let items = vec![
        note("titre", None, "Abricot", Vec::new()),
        note("texte", None, "a", vec![texte("un abricot mûr")]),
        note("cellule", None, "b", vec![tableau(&["prune", "ABRICOT sec"])]),
        note("legende", None, "c", vec![image("Photo d'abricot")]),
        note("rien", None, "d", vec![texte("pêche"), tableau(&["poire"])]),
        dossier("dossier", None, "Abricots du dossier"),
    ];
    let resultats = cherche(&items, &t, "abricot");
    let mut trouves = ids(&resultats);
    trouves.sort_unstable();
    assert_eq!(
        trouves,
        ["cellule", "legende", "texte", "titre"],
        "les dossiers ne sont pas des résultats"
    );
    let cellule = &cherche(&items, &t, "sec")[0];
    assert_eq!(cellule.extrait.as_deref(), Some("ABRICOT sec"));
}

#[test]
fn occurrences_et_extrait() {
    let t = Trousseau::nouveau();
    let long = format!("{}clé du garage{}", "a".repeat(300), "b".repeat(300));
    let items = vec![note(
        "n",
        None,
        "Clé et clés",
        vec![
            texte("Rien ici."),
            texte(&long),
            texte("Une CLE encore\net puis une clé"),
        ],
    )];
    let r = &cherche(&items, &t, "cle")[0];
    assert_eq!(r.occurrences, 2 + 1 + 2);
    assert!(r.dans_titre);
    let extrait = r.extrait.as_deref().unwrap();
    assert!(
        extrait.chars().count() <= EXTRAIT_MAX,
        "{}",
        extrait.chars().count()
    );
    assert!(
        extrait.contains("clé du garage"),
        "première occurrence du contenu"
    );
    assert!(extrait.starts_with('…') && extrait.ends_with('…'));

    // Texte court : entier, retours à la ligne remplacés, sans points de suspension.
    let items = vec![note("n", None, "t", vec![texte("ligne un\nligne deux")])];
    assert_eq!(
        cherche(&items, &t, "deux")[0].extrait.as_deref(),
        Some("ligne un ligne deux")
    );
    // Occurrence en fin d'un long texte : la fenêtre se cale à la fin.
    let items = vec![note(
        "n",
        None,
        "t",
        vec![texte(&format!("{}fin", "x".repeat(500)))],
    )];
    let extrait = cherche(&items, &t, "fin")[0].extrait.clone().unwrap();
    assert!(extrait.ends_with("fin") && extrait.starts_with('…'));
    assert_eq!(extrait.chars().count(), EXTRAIT_MAX - 1);
    // Occurrence plus longue que l'extrait.
    let enorme = "z".repeat(400);
    let items = vec![note("n", None, "t", vec![texte(&format!("début {enorme} fin"))])];
    let extrait = cherche(&items, &t, &enorme)[0].extrait.clone().unwrap();
    assert!(extrait.chars().count() <= EXTRAIT_MAX);
    assert!(extrait.starts_with("…zzz"));
    // Seul le titre correspond : début du contenu.
    let items = vec![note("n", None, "Courses", vec![texte(""), texte("Pain et lait")])];
    assert_eq!(
        cherche(&items, &t, "courses")[0].extrait.as_deref(),
        Some("Pain et lait")
    );
    // Émojis et caractères accentués : jamais coupés.
    let items = vec![note(
        "n",
        None,
        "t",
        vec![texte(&format!("{}été😀{}", "😀".repeat(200), "é".repeat(200)))],
    )];
    let extrait = cherche(&items, &t, "ete")[0].extrait.clone().unwrap();
    assert!(extrait.contains("été😀") && extrait.chars().count() <= EXTRAIT_MAX);
}

#[test]
fn chemin_des_dossiers_parents() {
    let t = Trousseau::nouveau();
    let items = vec![
        dossier("a", None, "Maison"),
        dossier("b", Some("a"), "Cuisine"),
        note("n", Some("b"), "Recette de tarte", Vec::new()),
        note("r", None, "Tarte à la racine", Vec::new()),
    ];
    let resultats = cherche(&items, &t, "tarte");
    let n = resultats.iter().find(|r| r.id == "n").unwrap();
    assert_eq!(n.chemin, ["Maison", "Cuisine"]);
    assert!(resultats.iter().find(|r| r.id == "r").unwrap().chemin.is_empty());
}

// ---------------------------------------------------------------- tri, limite, dossier

#[test]
fn titre_d_abord_puis_activite_recente() {
    let t = Trousseau::nouveau();
    let avec_date = |id: &str, titre: &str, texte_: &str, date: i64| Item {
        updated_at: date,
        ..note(id, None, titre, vec![texte(texte_)])
    };
    let items = vec![
        avec_date("contenu-recent", "x", "pomme", 900),
        avec_date("titre-ancien", "Pomme", "", 100),
        avec_date("contenu-ancien", "y", "pomme", 50),
        avec_date("titre-recent", "Tarte aux pommes", "", 500),
    ];
    assert_eq!(
        ids(&cherche(&items, &t, "pomme")),
        ["titre-recent", "titre-ancien", "contenu-recent", "contenu-ancien"]
    );
}

#[test]
fn limite_et_dossier() {
    let t = Trousseau::nouveau();
    let mut items = vec![dossier("d", None, "D"), dossier("e", Some("d"), "E")];
    for i in 0..10 {
        let parent = match i % 3 {
            0 => None,
            1 => Some("d"),
            _ => Some("e"),
        };
        items.push(note(&format!("n{i}"), parent, "kiwi", Vec::new()));
    }
    let options = |dans: Option<&str>, limite| Options {
        dans: dans.map(Into::into),
        limite,
    };
    assert_eq!(
        rechercher(&items, &t, "kiwi", &options(None, 4)).unwrap().len(),
        4
    );
    assert_eq!(
        rechercher(&items, &t, "kiwi", &options(None, 0)).unwrap().len(),
        10
    );
    let sous_d = rechercher(&items, &t, "kiwi", &options(Some("d"), 0)).unwrap();
    assert_eq!(sous_d.len(), 6, "descendants à toute profondeur");
    assert_eq!(
        rechercher(&items, &t, "kiwi", &options(Some("e"), 0))
            .unwrap()
            .len(),
        3
    );
    assert_eq!(
        rechercher(&items, &t, "kiwi", &options(Some("absent"), 0)),
        Err(ErreurRecherche::DossierIntrouvable { id: "absent".into() })
    );
}

// ---------------------------------------------------------------- notes protégées

#[test]
fn note_protegee_fermee_titre_seulement() {
    let t = Trousseau::nouveau();
    let cle = Cle::aleatoire();
    let items = vec![note_chiffree(
        "p",
        None,
        "p",
        "Codes du portail",
        &cle,
        &[texte("code secret 1234 du portail")],
    )];
    // Fermée : le titre se trouve, sans extrait ni occurrence du contenu.
    let r = &cherche(&items, &t, "portail")[0];
    assert_eq!((r.occurrences, r.extrait.clone()), (1, None));
    assert!(
        cherche(&items, &t, "1234").is_empty(),
        "le contenu fermé ne se cherche pas"
    );

    // Ouverte : le contenu se cherche.
    t.ouvrir("p", cle);
    let r = &cherche(&items, &t, "portail")[0];
    assert_eq!(r.occurrences, 2);
    assert!(r.extrait.as_deref().unwrap().contains("1234"));
    assert_eq!(ids(&cherche(&items, &t, "1234")), ["p"]);
}

#[test]
fn rien_de_l_interieur_d_un_dossier_ferme() {
    let t = Trousseau::nouveau();
    let cle = Cle::aleatoire();
    let items = vec![
        Item {
            lock_owner_id: Some("coffre".into()),
            ..dossier("coffre", None, "Coffre girafe")
        },
        Item {
            lock_owner_id: Some("coffre".into()),
            ..dossier("sous", Some("coffre"), "Sous-dossier girafe")
        },
        note_chiffree(
            "n1",
            Some("coffre"),
            "coffre",
            "Girafe cachée",
            &cle,
            &[texte("girafe")],
        ),
        note_chiffree("n2", Some("sous"), "coffre", "Autre", &cle, &[texte("girafe")]),
        // Donnée bricolée : note en clair rangée dans le coffre.
        note("n3", Some("sous"), "Girafe égarée", Vec::new()),
        note("dehors", None, "Girafe libre", Vec::new()),
    ];
    let resultats = cherche(&items, &t, "girafe");
    assert_eq!(ids(&resultats), ["dehors"], "ni titre ni contenu du coffre fermé");
    for r in &resultats {
        assert!(!r.chemin.iter().any(|c| c.contains("Coffre")));
    }
    t.ouvrir("coffre", cle);
    let resultats = cherche(&items, &t, "girafe");
    let mut trouves = ids(&resultats);
    trouves.sort_unstable();
    assert_eq!(trouves, ["dehors", "n1", "n2", "n3"]);
    let n2 = cherche(&items, &t, "autre");
    assert_eq!(n2[0].chemin, ["Coffre girafe", "Sous-dossier girafe"]);
}

#[test]
fn un_cycle_ne_fait_pas_boucler() {
    let t = Trousseau::nouveau();
    let items = vec![
        dossier("x", Some("y"), "X"),
        dossier("y", Some("x"), "Y"),
        note("n", Some("x"), "Mangue", Vec::new()),
    ];
    let r = cherche(&items, &t, "mangue");
    assert_eq!(r[0].chemin, ["Y", "X"]);
}

// ---------------------------------------------------------------- mesure

/// Mesure demandée par la fiche (moins de 300 ms en release pour 10 000 notes). Lancer avec
/// `cargo test -p note36-core --release -- --ignored mesure_dix_mille_notes --nocapture`.
#[test]
#[ignore = "mesure de performance, à lancer à la main"]
fn mesure_dix_mille_notes() {
    let t = Trousseau::nouveau();
    let mots = [
        "pomme", "École", "œuf", "garage", "lundi", "réunion", "facture", "vélo",
    ];
    let items: Vec<Item> = (0..10_000)
        .map(|i| {
            let blocs = (0..5)
                .map(|j| {
                    texte(&format!(
                        "Paragraphe {j} de la note {i} : {} et {}.",
                        mots[(i + j) % 8],
                        mots[(i * 7 + j) % 8]
                    ))
                })
                .chain(std::iter::once(tableau(&["cellule", mots[i % 8], "Total"])))
                .collect();
            note(
                &format!("n{i}"),
                None,
                &format!("Note {i} {}", mots[i % 8]),
                blocs,
            )
        })
        .collect();
    let debut = Instant::now();
    let resultats = rechercher(
        &items,
        &t,
        "ecole",
        &Options {
            dans: None,
            limite: 0,
        },
    )
    .unwrap();
    let duree = debut.elapsed();
    eprintln!("10 000 notes : {} résultats en {duree:?}", resultats.len());
    assert!(!resultats.is_empty());
}
