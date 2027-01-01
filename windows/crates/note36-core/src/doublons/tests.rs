use super::*;
use crate::essais::DossierTemporaire;
use crate::magasin::Emplacement;
use crate::modele::{BlockType, ItemType, LockInfo};
use crate::rapide::{Enregistrement, VersionRapide};
use crate::trousseau::Trousseau;

struct Banc {
    _dossier: DossierTemporaire,
    magasin: Magasin,
    trousseau: Trousseau,
}

impl Banc {
    fn avec(items: Vec<Item>) -> Self {
        let dossier = DossierTemporaire::nouveau();
        let (magasin, _) = Magasin::ouvrir(Emplacement::dans(dossier.chemin())).unwrap();
        magasin
            .modifier(|base| {
                base.extend(items);
                Ok::<_, ErreurMagasin>(())
            })
            .unwrap();
        Self {
            _dossier: dossier,
            magasin,
            trousseau: Trousseau::nouveau(),
        }
    }

    fn reunir(&self, paires: &[(&str, Item)]) -> Vec<String> {
        let base = self.magasin.lire().unwrap();
        let reunions: Vec<Reunion> = paires
            .iter()
            .map(|(ici, la_bas)| Reunion {
                ici: (*ici).to_owned(),
                empreinte: base
                    .iter()
                    .find(|i| i.id == *ici)
                    .map(empreinte)
                    .unwrap_or_default(),
                la_bas: la_bas.clone(),
            })
            .collect();
        drop(base);
        let mut faites = Operations::new(&self.magasin, &self.trousseau)
            .reunir(&reunions)
            .unwrap();
        faites.sort();
        faites
    }

    /// `id < parent`, trié.
    fn arbre(&self) -> Vec<String> {
        let mut lignes: Vec<String> = (self.magasin.lire().unwrap().iter())
            .map(|i| format!("{} < {}", i.id, i.parent_id.as_deref().unwrap_or("-")))
            .collect();
        lignes.sort();
        lignes
    }
}

fn dossier(id: &str, titre: &str, parent: Option<&str>) -> Item {
    Item {
        id: id.into(),
        genre: ItemType::Folder,
        title: titre.into(),
        parent_id: parent.map(Into::into),
        ..Item::default()
    }
}

fn note(id: &str, titre: &str, texte: &str, parent: Option<&str>) -> Item {
    Item {
        id: id.into(),
        title: titre.into(),
        parent_id: parent.map(Into::into),
        blocks: vec![Block {
            id: format!("bloc-{id}"),
            genre: BlockType::Text,
            text: texte.into(),
            ..Block::default()
        }],
        ..Item::default()
    }
}

fn verrou() -> LockInfo {
    LockInfo {
        salt: "sel".into(),
        check: "controle".into(),
        biometric: None,
        auto_relock: false,
        iterations: 1,
        extra: crate::modele::ChampsInconnus::new(),
    }
}

#[test]
fn noms_qui_ne_disent_rien() {
    assert!(nom_parlant("Courses"));
    for titre in ["", "  ", "Nouvelle note", " nouveau DOSSIER ", "Sans titre"] {
        assert!(!nom_parlant(titre), "{titre:?}");
    }
    assert_eq!(nom_compare("  ÉTÉ "), nom_compare("été"));
}

#[test]
fn deja_en_double_reconnait_les_vrais_doubles_et_eux_seuls() {
    let mut temporaire = note("t2", "Temporaire", "x", None);
    temporaire.expires_at = Some(5);
    let mut protegee = note("s2", "Secret", "", None);
    protegee.lock_owner_id = Some("coffre".into());
    let mut ancienne = note("a", "Courses", "pain", None);
    ancienne.created_at = 1;
    let mut recente = note("b", " courses", "lait", None);
    recente.created_at = 2;
    let items = vec![
        recente,
        ancienne,
        // Même nom, autre dossier.
        dossier("d", "Dossier", None),
        note("c", "Courses", "pain", Some("d")),
        // Titres donnés d'office : seul un contenu identique compte.
        note("n1", "Nouvelle note", "un", None),
        note("n2", "Nouvelle note", "deux", None),
        note("v1", "", "le même texte", None),
        note("v2", "", "le même texte", None),
        Item {
            blocks: vec![],
            ..note("w1", "Nouvelle note", "", Some("d"))
        },
        Item {
            blocks: vec![],
            ..note("w2", "Nouvelle note", "", Some("d"))
        },
        note("t1", "Temporaire", "x", None),
        temporaire,
        note("s1", "Secret", "", None),
        protegee,
        // Une mère de sous-pages n'est jamais écartée.
        note("m1", "Mère", "x", Some("d")),
        note("m2", "Mère", "x", Some("d")),
        note("m3", "Fille", "x", Some("d")),
    ];
    let mut meta = MetaPc::default();
    meta.pages_meres.insert("m3".into(), "m2".into());
    let trouvees: Vec<(String, String)> = deja_en_double(&items, &meta)
        .into_iter()
        .map(|p| (p.premiere, p.seconde))
        .collect();
    let attendues = [("v1", "v2"), ("a", "b")];
    assert_eq!(trouvees, attendues.map(|(a, b)| (a.to_owned(), b.to_owned())));
}

#[test]
fn trois_notes_du_meme_nom_les_identiques_d_abord() {
    let mut items: Vec<Item> = [("a", "x"), ("b", "y"), ("c", "y")]
        .iter()
        .map(|(id, texte)| note(id, "Triple", texte, None))
        .collect();
    let paires = deja_en_double(&items, &MetaPc::default());
    assert_eq!(paires.len(), 1);
    assert_eq!(
        (paires[0].premiere.as_str(), paires[0].seconde.as_str()),
        ("b", "c")
    );
    items.pop();
    let paires = deja_en_double(&items, &MetaPc::default());
    assert_eq!(
        (paires[0].premiere.as_str(), paires[0].seconde.as_str()),
        ("a", "b")
    );
}

#[test]
fn reunir_un_dossier_et_ce_qu_il_contient() {
    let banc = Banc::avec(vec![
        dossier("pc", "Travail", None),
        dossier("pc-sous", "Projets", Some("pc")),
        note("identique", "Idée", "la même", Some("pc-sous")),
        note("a-moi", "À moi", "rien qu'ici", Some("pc-sous")),
    ]);
    banc.magasin
        .modifier_fichier(|meta: &mut MetaPc| {
            meta.pages_meres.insert("a-moi".into(), "identique".into());
            meta.ordre_sections.insert("pc".into(), vec!["pc-sous".into()]);
            meta.ordre_pages
                .insert("pc-sous".into(), vec!["a-moi".into(), "identique".into()]);
            Ok::<_, ErreurMagasin>(())
        })
        .unwrap();
    banc.magasin
        .modifier_fichier(|config: &mut Config| {
            config.dossier_rapide_id = Some("pc".into());
            config.onglets_ouverts = vec!["a-moi".into(), "identique".into()];
            config.vue_complete.portefeuille = Some("pc".into());
            config.vue_complete.sections.insert("pc".into(), "pc-sous".into());
            Ok::<_, ErreurMagasin>(())
        })
        .unwrap();

    let mut chez_lui = note("tel-idee", "Idée", "la même", Some("tel-sous"));
    chez_lui.pinned = true;
    let faites = banc.reunir(&[
        ("pc", dossier("tel", "travail ", None)),
        ("pc-sous", dossier("tel-sous", "Projets", Some("tel"))),
        ("identique", chez_lui),
    ]);
    assert_eq!(faites, ["identique", "pc", "pc-sous"]);
    assert_eq!(
        banc.arbre(),
        [
            "a-moi < tel-sous",
            "tel < -",
            "tel-idee < tel-sous",
            "tel-sous < tel"
        ]
    );
    // Ce que ce PC savait de ces éléments suit leur nouvel identifiant.
    let meta = banc.magasin.lire_fichier::<MetaPc>().unwrap().valeur;
    assert_eq!(meta.pages_meres["a-moi"], "tel-idee");
    assert_eq!(meta.ordre_sections["tel"], ["tel-sous"]);
    assert_eq!(meta.ordre_pages["tel-sous"], ["a-moi", "tel-idee"]);
    let config = banc.magasin.lire_fichier::<Config>().unwrap().valeur;
    assert_eq!(config.dossier_rapide_id.as_deref(), Some("tel"));
    assert_eq!(config.onglets_ouverts, ["a-moi", "tel-idee"]);
    assert_eq!(config.vue_complete.portefeuille.as_deref(), Some("tel"));
    assert_eq!(config.vue_complete.sections["tel"], "tel-sous");
    // Un autre appareil qui connaît encore l'ancien identifiant ne le rendra pas.
    let mut avis: Vec<String> = suppressions::lire(&banc.magasin)
        .unwrap()
        .into_iter()
        .map(|a| a.id)
        .collect();
    avis.sort();
    assert_eq!(avis, ["identique", "pc", "pc-sous"]);
}

#[test]
fn reunir_laisse_ce_qui_a_change_ou_est_protege() {
    let mut coffre = dossier("coffre", "Coffre", None);
    coffre.lock = Some(verrou());
    coffre.lock_owner_id = Some("coffre".into());
    let banc = Banc::avec(vec![
        note("change", "Idée", "ancienne", None),
        dossier("renomme", "Voyages", None),
        coffre,
        note("orpheline", "Seule", "x", None),
        note("prise", "Prise", "x", None),
    ]);
    let avant = banc.arbre();
    let ops = Operations::new(&banc.magasin, &banc.trousseau);
    let reunion = |ici: &str, empreinte: &str, la_bas: Item| Reunion {
        ici: ici.into(),
        empreinte: empreinte.into(),
        la_bas,
    };
    let de = |id: &str| empreinte(banc.magasin.lire().unwrap().iter().find(|i| i.id == id).unwrap());
    let faites = ops
        .reunir(&[
            // Réécrite depuis la comparaison.
            reunion("change", "autre", note("t1", "Idée", "ancienne", None)),
            // Renommé depuis.
            reunion("renomme", "", dossier("t2", "Travail", None)),
            reunion("coffre", "", dossier("t3", "Coffre", None)),
            // Son dossier de là-bas n'est pas ici.
            reunion(
                "orpheline",
                &de("orpheline"),
                note("t4", "Seule", "x", Some("absent")),
            ),
            // L'identifiant est déjà pris ici.
            reunion("prise", &de("prise"), note("orpheline", "Prise", "x", None)),
            reunion("disparue", "", note("t6", "X", "x", None)),
        ])
        .unwrap();
    assert!(faites.is_empty(), "{faites:?}");
    assert_eq!(banc.arbre(), avant);
    assert!(suppressions::lire(&banc.magasin).unwrap().is_empty());
}

#[test]
fn trancher_deux_notes_deja_en_double() {
    let essai = |choix: &ChoixDouble| {
        let banc = Banc::avec(vec![
            note("a", "Courses", "pain", None),
            note("b", "Courses", "lait", None),
            note("c", "Courses (2)", "autre", None),
        ]);
        let paire = deja_en_double(&banc.magasin.lire().unwrap(), &MetaPc::default()).remove(0);
        let ops = Operations::new(&banc.magasin, &banc.trousseau);
        assert!(ops.trancher_double(&paire, choix).unwrap());
        assert!(!ops.trancher_double(&paire, choix).unwrap(), "déjà fait");
        let base = banc.magasin.lire().unwrap();
        assert!(
            deja_en_double(&base, &MetaPc::default()).is_empty(),
            "ne revient pas"
        );
        let mut notes: Vec<String> = (base.iter().filter(|i| i.id != "c"))
            .map(|i| format!("{} {} : {}", i.id, i.title, i.blocks[0].text))
            .collect();
        notes.sort();
        (notes.join(", "), ops.lister_corbeille().unwrap().len())
    };
    let fusion = |texte: &str| ChoixDouble::Fusion {
        titre: "Courses".into(),
        blocs: note("x", "", texte, None).blocks,
    };
    assert_eq!(
        essai(&ChoixDouble::GarderPremiere),
        ("a Courses : pain".into(), 1)
    );
    assert_eq!(essai(&ChoixDouble::GarderSeconde), ("b Courses : lait".into(), 1));
    assert_eq!(
        essai(&ChoixDouble::GarderLesDeux),
        ("a Courses : pain, b Courses (3) : lait".into(), 0)
    );
    assert_eq!(essai(&fusion("pain\nlait")), ("a Courses : pain\nlait".into(), 1));
    // Un passage laissé de côté : les deux versions d'avant sont dans la corbeille.
    assert_eq!(essai(&fusion("lait")), ("a Courses : lait".into(), 2));
}

#[test]
fn double_change_pendant_le_choix() {
    let banc = Banc::avec(vec![
        note("a", "Courses", "pain", None),
        note("b", "Courses", "lait", None),
    ]);
    let paire = deja_en_double(&banc.magasin.lire().unwrap(), &MetaPc::default()).remove(0);
    banc.magasin
        .modifier(|base| {
            base[1].blocks[0].text = "lait et beurre".into();
            Ok::<_, ErreurMagasin>(())
        })
        .unwrap();
    let ops = Operations::new(&banc.magasin, &banc.trousseau);
    for choix in [
        ChoixDouble::GarderPremiere,
        ChoixDouble::GarderSeconde,
        ChoixDouble::GarderLesDeux,
    ] {
        assert!(!ops.trancher_double(&paire, &choix).unwrap());
    }
    assert_eq!(banc.arbre().len(), 2);
    assert!(ops.lister_corbeille().unwrap().is_empty());
}

// ------------------------------------------------------------------ rapprocher les deux côtés

/// `ici → là-bas`, triées ; « = » : la version de l'autre côté remplace celle d'ici.
fn rapproches(locaux: &[Item], la_bas: &[Item]) -> Vec<String> {
    let ici: HashSet<&str> = locaux.iter().map(|i| i.id.as_str()).collect();
    let autres: Vec<&Item> = la_bas.iter().filter(|i| !ici.contains(i.id.as_str())).collect();
    let communs: HashSet<&str> = la_bas.iter().map(|i| i.id.as_str()).collect();
    let neufs: HashSet<&str> = ici.iter().copied().filter(|i| !communs.contains(i)).collect();
    let mut lignes: Vec<String> = rapprocher(locaux, &neufs, &autres)
        .iter()
        .map(|r| {
            let origine = autres.iter().find(|i| i.id == r.la_bas.id).unwrap();
            let signe = if **origine == r.la_bas { "=" } else { "≠" };
            format!("{} {signe} {}", r.ici, r.la_bas.id)
        })
        .collect();
    lignes.sort();
    lignes
}

#[test]
fn rapprocher_suit_l_arborescence() {
    let locaux = [
        dossier("commun", "Commun", None),
        dossier("p1", "Travail", None),
        dossier("p2", "Projets", Some("p1")),
        note("p3", "Idée", "la même", Some("p2")),
        note("p4", "Plan", "version d'ici", Some("p2")),
        note("p5", "Dans le commun", "x", Some("commun")),
        // Même nom, ailleurs : rien à voir.
        note("p6", "Ailleurs", "x", None),
    ];
    let la_bas = [
        // Dans le désordre : les enfants avant leurs parents.
        note("t4", "plan ", "version de là-bas", Some("t2")),
        note("t3", "Idée", "la même", Some("t2")),
        dossier("t2", "projets", Some("t1")),
        dossier("t1", "Travail", None),
        dossier("commun", "Commun", None),
        note("t5", "Dans le commun", "x", Some("commun")),
        note("t6", "Ailleurs", "x", Some("commun")),
    ];
    assert_eq!(
        rapproches(&locaux, &la_bas),
        ["p1 = t1", "p2 = t2", "p3 = t3", "p4 ≠ t4", "p5 = t5"]
    );
}

#[test]
fn rapprocher_apparie_au_mieux_et_ecarte_les_faux_doubles() {
    let date = |mut i: Item, le: i64| {
        i.updated_at = le;
        i
    };
    let locaux = [
        date(note("p1", "Réunion", "lundi", None), 100),
        date(note("p2", "Réunion", "mardi", None), 200),
        date(note("p3", "Réunion", "jeudi", None), 900),
        note("n1", "Nouvelle note", "un", None),
        note("v1", "", "sans titre mais pareille", None),
        Item {
            blocks: vec![],
            ..note("w1", "", "", None)
        },
        dossier("d1", "Nouveau dossier", None),
        Item {
            expires_at: Some(9),
            ..note("e1", "Code", "1234", None)
        },
        dossier("x1", "Mélange", None),
    ];
    let la_bas = [
        date(note("t1", "Réunion", "mardi", None), 5_000),
        date(note("t2", "Réunion", "vendredi", None), 850),
        note("t3", "Nouvelle note", "deux", None),
        note("t4", "", "sans titre mais pareille", None),
        Item {
            blocks: vec![],
            ..note("t5", "", "", None)
        },
        dossier("t6", "Nouveau dossier", None),
        note("t7", "Code", "1234", None),
        // Une note et un dossier du même nom.
        note("t8", "Mélange", "x", None),
    ];
    assert_eq!(rapproches(&locaux, &la_bas), ["p2 = t1", "p3 ≠ t2", "v1 = t4"]);
}

#[test]
fn rapprocher_ne_touche_pas_a_la_protection() {
    let coffre = |id: &str| Item {
        lock: Some(verrou()),
        lock_owner_id: Some(id.into()),
        ..dossier(id, "Coffre", None)
    };
    let dedans = |id: &str, porteur: &str| Item {
        blocks: vec![],
        encrypted: Some(format!("chiffré-{id}")),
        lock_owner_id: Some(porteur.into()),
        ..note(id, "Codes", "", Some(porteur))
    };
    // Deux coffres du même nom : deux mots de passe.
    let locaux = [coffre("p1"), dedans("p2", "p1")];
    let la_bas = [coffre("t1"), dedans("t2", "t1")];
    assert!(rapproches(&locaux, &la_bas).is_empty());
    // Un coffre commun : ses deux notes du même nom sont à comparer.
    let commun = [coffre("c"), dedans("p2", "c")];
    let la_bas = [coffre("c"), dedans("t2", "c")];
    assert_eq!(rapproches(&commun, &la_bas), ["p2 ≠ t2"]);
}

#[test]
fn note_reunie_pendant_la_saisie_garde_ce_qui_est_tape() {
    let banc = Banc::avec(vec![note("ici", "Courses", "pain", None)]);
    let ops = Operations::new(&banc.magasin, &banc.trousseau);
    let origine =
        crate::rapide::VersionRapide::de(&banc.magasin.lire().unwrap()[0], &banc.trousseau).unwrap();
    let mut la_bas = note("la-bas", "Courses", "pain", None);
    la_bas.blocks[0].id = "bloc-ici".into();
    assert_eq!(banc.reunir(&[("ici", la_bas)]), ["ici"]);
    assert_eq!(banc.magasin.identifiant_actuel("ici").as_deref(), Some("la-bas"));
    assert_eq!(banc.magasin.identifiant_actuel("autre"), None);
    let mut tape = origine.corps.clone();
    tape[0].text = "pain et lait".into();
    ops.enregistrer_page("ici", tape, &origine, false).unwrap();
    let base = banc.magasin.lire().unwrap();
    assert_eq!((base.len(), base[0].id.as_str()), (1, "la-bas"));
    assert_eq!(base[0].blocks[0].text, "pain et lait");
}

#[test]
fn version_mise_de_cote_puis_restauree_a_cote() {
    let banc = Banc::avec(vec![
        dossier("d", "D", None),
        note("n", "Idée", "gardée", Some("d")),
    ]);
    let ops = Operations::new(&banc.magasin, &banc.trousseau);
    let ecartee = note("n", "Idée", "écartée", Some("d"));
    let entree = ops
        .mettre_de_cote(&ecartee, None, crate::corbeille::Origine::Synchro)
        .unwrap();
    assert_eq!(banc.arbre(), ["d < -", "n < d"], "rien n'est retiré");
    assert!(suppressions::lire(&banc.magasin).unwrap().is_empty());
    let revenus = ops.restaurer(&entree).unwrap();
    assert_ne!(revenus, ["n"]);
    let base = banc.magasin.lire().unwrap();
    let mut textes: Vec<&str> = base
        .iter()
        .flat_map(|i| &i.blocks)
        .map(|b| b.text.as_str())
        .collect();
    textes.sort_unstable();
    assert_eq!(textes, ["gardée", "écartée"]);
}

/// « Projet A › Notes » et « Projet B › Notes » : deux sous-pages de la même section, pas un double.
#[test]
fn sous_pages_de_pages_differentes_ne_sont_pas_des_doubles() {
    let items = vec![
        note("m1", "Projet A", "x", None),
        note("m2", "Projet B", "y", None),
        note("s1", "Notes", "du projet A", None),
        note("s2", "Notes", "du projet B", None),
    ];
    let mut meta = MetaPc::default();
    meta.pages_meres.insert("s1".into(), "m1".into());
    meta.pages_meres.insert("s2".into(), "m2".into());
    assert!(deja_en_double(&items, &meta).is_empty());
    meta.pages_meres.insert("s2".into(), "m1".into());
    assert_eq!(deja_en_double(&items, &meta).len(), 1);
}

fn blocs(prefixe: &str, textes: &[&str]) -> Vec<Block> {
    (textes.iter().enumerate())
        .map(|(n, t)| Block {
            id: format!("{prefixe}{n}"),
            text: (*t).into(),
            ..Block::default()
        })
        .collect()
}

/// La note ouverte ici est réunie à celle du téléphone, qui a ses propres identifiants de blocs,
/// pendant que `tape` n'est pas encore écrit.
fn saisie_pendant_la_reunion(avant: &[&str], tape: impl Fn(&mut Vec<Block>)) -> Vec<String> {
    let mut ici = note("ici", "Courses", "", None);
    ici.blocks = blocs("pc", avant);
    let banc = Banc::avec(vec![ici]);
    let ops = Operations::new(&banc.magasin, &banc.trousseau);
    let origine = VersionRapide::de(&banc.magasin.lire().unwrap()[0], &banc.trousseau).unwrap();
    let mut la_bas = note("la-bas", "Courses", "", None);
    la_bas.blocks = blocs("tel", avant);
    assert_eq!(banc.reunir(&[("ici", la_bas)]), ["ici"]);
    let mut corps = origine.corps.clone();
    tape(&mut corps);
    // L'éditeur doit reprendre le texte écrit, dont les blocs ont changé d'identifiant.
    let issue = ops.enregistrer_page("ici", corps, &origine, false).unwrap();
    let Enregistrement::Fusionnee(version) = issue else {
        panic!("{issue:?}");
    };
    let mut suite = version.corps.clone();
    suite[0].text.push('!');
    let issue = ops.enregistrer_page("la-bas", suite, &version, false).unwrap();
    assert!(matches!(issue, Enregistrement::Ecrite(_)), "{issue:?}");
    let base = banc.magasin.lire().unwrap();
    assert!(
        base[0].blocks.iter().any(|b| b.id == "tel0"),
        "blocs du téléphone gardés"
    );
    base[0].blocks.iter().map(|b| b.text.clone()).collect()
}

#[test]
fn texte_tape_pendant_la_reunion_ecrit_sans_conflit() {
    assert_eq!(
        saisie_pendant_la_reunion(&["pain"], |b| b[0].text = "pain et lait".into()),
        ["pain et lait!"]
    );
    assert_eq!(
        saisie_pendant_la_reunion(&["début", "milieu", "fin"], |b| b[1].text =
            "milieu changé".into()),
        ["début!", "milieu changé", "fin"]
    );
    let ajout = |b: &mut Vec<Block>| {
        let neuf = blocs("neuf", &["ajout"]).remove(0);
        b.insert(1, neuf);
    };
    assert_eq!(
        saisie_pendant_la_reunion(&["début", "milieu", "fin"], ajout),
        ["début!", "ajout", "milieu", "fin"]
    );
}

/// « 500 g » est écrit deux fois : celui qui reste ne vaut pas pour celui qui part.
#[test]
fn fusion_qui_ecarte_une_ligne_repetee_garde_l_ancienne_version() {
    let banc = Banc::avec(vec![
        note("a", "Gâteau", "Sucre\n500 g\nFarine\n500 g", None),
        note("b", "Gâteau", "Sucre\n500 g\nFarine\n250 g", None),
    ]);
    let paire = deja_en_double(&banc.magasin.lire().unwrap(), &MetaPc::default()).remove(0);
    let ops = Operations::new(&banc.magasin, &banc.trousseau);
    let choix = ChoixDouble::Fusion {
        titre: "Gâteau".into(),
        blocs: note("x", "", "Sucre\n500 g\nFarine\n250 g", None).blocks,
    };
    assert!(ops.trancher_double(&paire, &choix).unwrap());
    let corbeille = banc.magasin.lire_fichier::<Corbeille>().unwrap().valeur;
    let mut textes = corbeille
        .entrees
        .iter()
        .flat_map(|e| &e.items)
        .map(|i| &i.blocks[0].text);
    assert!(textes.any(|t| t.ends_with("Farine\n500 g")));
}

/// Une fusion que ni le téléphone ni l'éditeur n'accepteraient : rien ne change.
#[test]
fn fusion_trop_longue_refusee_sans_rien_changer() {
    let banc = Banc::avec(vec![
        note("a", "Idée", "un", None),
        note("b", "Idée", "deux", None),
    ]);
    let avant = banc.magasin.lire().unwrap();
    let paire = deja_en_double(&avant, &MetaPc::default()).remove(0);
    let ops = Operations::new(&banc.magasin, &banc.trousseau);
    let choix = ChoixDouble::Fusion {
        titre: "Idée".into(),
        blocs: note("x", "", &"a".repeat(crate::operations::TEXTE_MAX + 1), None).blocks,
    };
    assert!(!ops.trancher_double(&paire, &choix).unwrap());
    assert_eq!(banc.magasin.lire().unwrap(), avant);
    assert!(ops.lister_corbeille().unwrap().is_empty());
}

#[test]
fn garder_les_deux_donne_un_nom_libre_et_entier() {
    let nom = |titre: &str, autres: &[&str]| {
        let mut items = vec![note("a", titre, "un", None), note("b", titre, "un", None)];
        items.extend((autres.iter().enumerate()).map(|(n, t)| note(&format!("z{n}"), t, "", None)));
        let banc = Banc::avec(items);
        let base = banc.magasin.lire().unwrap();
        let annonce = nom_de_la_seconde(&base, base.iter().find(|i| i.id == "b").unwrap());
        let paire = deja_en_double(&base, &MetaPc::default()).remove(0);
        let ops = Operations::new(&banc.magasin, &banc.trousseau);
        assert!(ops.trancher_double(&paire, &ChoixDouble::GarderLesDeux).unwrap());
        let base = banc.magasin.lire().unwrap();
        assert_eq!(base.iter().find(|i| i.id == "b").unwrap().title, annonce);
        annonce
    };
    assert_eq!(nom("Idées", &["idées (2)", "Autre"]), "Idées (3)");
    assert_eq!(nom("", &[]), "Sans titre (2)");
    let long = "Compte rendu ".repeat(10);
    assert_eq!(nom(long.trim(), &[]), format!("{} (2)", long.trim()));
    let trop = nom(&"é😀".repeat(80), &[]);
    assert!(
        trop.ends_with(" (2)") && longueur_utf16(&trop) <= TITRE_MAX,
        "{trop}"
    );
}

/// Une note supprimée retrouve son dossier, même réuni à son double entre-temps.
#[test]
fn la_corbeille_suit_un_dossier_reuni() {
    let banc = Banc::avec(vec![
        dossier("pc", "Travail", None),
        note("n", "Idée", "x", Some("pc")),
    ]);
    let ops = Operations::new(&banc.magasin, &banc.trousseau);
    ops.supprimer("n", Origine::Application).unwrap();
    banc.reunir(&[("pc", dossier("tel", "Travail", None))]);
    let entree = ops.lister_corbeille().unwrap().remove(0);
    ops.restaurer(&entree.id_entree).unwrap();
    assert_eq!(banc.arbre(), ["n < tel", "tel < -"]);
}

/// `meta-pc.json` ne s'écrit pas : rien n'est réuni, et l'essai suivant fait tout.
#[test]
fn reunion_abandonnee_si_les_sous_pages_ne_peuvent_pas_suivre() {
    let banc = Banc::avec(vec![note("m", "Mère", "x", None), note("ici", "Idée", "x", None)]);
    banc.magasin
        .modifier_fichier(|meta: &mut MetaPc| {
            meta.pages_meres.insert("ici".into(), "m".into());
            Ok::<_, ErreurMagasin>(())
        })
        .unwrap();
    let chemin = banc.magasin.emplacement().meta_pc();
    let garde = std::fs::read(&chemin).unwrap();
    std::fs::remove_file(&chemin).unwrap();
    std::fs::create_dir(&chemin).unwrap();
    let base = banc.magasin.lire().unwrap();
    let reunions = [Reunion {
        ici: "ici".into(),
        empreinte: empreinte(base.iter().find(|i| i.id == "ici").unwrap()),
        la_bas: note("tel", "Idée", "x", None),
    }];
    drop(base);
    let ops = Operations::new(&banc.magasin, &banc.trousseau);
    assert!(ops.reunir(&reunions).is_err());
    assert_eq!(banc.arbre(), ["ici < -", "m < -"]);
    std::fs::remove_dir(&chemin).unwrap();
    std::fs::write(&chemin, garde).unwrap();
    assert_eq!(ops.reunir(&reunions).unwrap(), ["ici"]);
    let meta = banc.magasin.lire_fichier::<MetaPc>().unwrap().valeur;
    assert_eq!(meta.pages_meres.get("tel").map(String::as_str), Some("m"));
}
