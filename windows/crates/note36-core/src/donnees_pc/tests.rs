//! Tests de `meta-pc.json` et `config.json` (FR-010). Données inventées, dossier temporaire.

use std::fs;

use serde_json::{Value, json};

use super::*;
use crate::essais::{DossierTemporaire, fichiers_commencant_par, note};
use crate::magasin::{ErreurMagasin, Magasin};

fn ouvrir(dossier: &DossierTemporaire) -> Magasin {
    Magasin::ouvrir(Emplacement::dans(dossier.chemin())).unwrap().0
}

#[test]
fn valeurs_par_defaut() {
    let meta: MetaPc = serde_json::from_str("{}").unwrap();
    assert_eq!(meta, MetaPc::default());
    assert_eq!(meta.version, 1);
    assert!(meta.pages_meres.is_empty() && meta.ordre_sections.is_empty() && meta.ordre_pages.is_empty());

    let config: Config = serde_json::from_str("{}").unwrap();
    assert_eq!(config, Config::default());
    assert_eq!(config.version, 1);
    assert_eq!(config.dossier_rapide_id, None);
    assert_eq!(config.nom_dossier_rapide, "Notes rapides");
    assert!(config.onglets_ouverts.is_empty());
    assert_eq!(config.onglet_actif, None);
    assert_eq!(config.themes, json!({}));
    assert!(config.retour_ligne);
    assert_eq!(config.corbeille_jours, 30);
    assert_eq!(config.reverrouillage_minutes, 15);
    assert_eq!(config.version_nouveautes_vue, None);
}

#[test]
fn noms_des_champs_json() {
    let meta = serde_json::to_value(MetaPc::default()).unwrap();
    assert_eq!(
        meta,
        json!({"version": 1, "pagesMeres": {}, "ordreSections": {}, "ordrePages": {}})
    );
    let config = serde_json::to_value(Config::default()).unwrap();
    assert_eq!(
        config,
        json!({
            "version": 1, "dossierRapideId": null, "nomDossierRapide": "Notes rapides",
            "ongletsOuverts": [], "ongletActif": null, "themes": {}, "retourLigne": true,
            "corbeilleJours": 30, "reverrouillageMinutes": 15, "versionNouveautesVue": null
        })
    );
}

#[test]
fn fichiers_absents_valeurs_par_defaut() {
    let dossier = DossierTemporaire::nouveau();
    let magasin = ouvrir(&dossier);
    let meta = magasin.lire_fichier::<MetaPc>().unwrap();
    assert_eq!(meta.valeur, MetaPc::default());
    assert_eq!(meta.avertissement, None);
    let config = magasin.lire_fichier::<Config>().unwrap();
    assert_eq!(config.valeur, Config::default());
    assert_eq!(config.avertissement, None);
    assert!(!magasin.emplacement().config().exists(), "lire n'écrit rien");
}

#[test]
fn modifier_puis_relire() {
    let dossier = DossierTemporaire::nouveau();
    let magasin = ouvrir(&dossier);
    let ((), avertissement) = magasin
        .modifier_fichier(|config: &mut Config| {
            config.onglets_ouverts = vec!["n1".into(), "n2".into()];
            config.onglet_actif = Some("n2".into());
            config.retour_ligne = false;
            Ok::<_, ErreurMagasin>(())
        })
        .unwrap();
    assert_eq!(avertissement, None);
    let relu = magasin.lire_fichier::<Config>().unwrap().valeur;
    assert_eq!(relu.onglets_ouverts, ["n1", "n2"]);
    assert_eq!(relu.onglet_actif.as_deref(), Some("n2"));
    assert!(!relu.retour_ligne);
    assert_eq!(relu.corbeille_jours, 30);

    // Fermeture en échec : rien d'écrit.
    let avant = fs::read(magasin.emplacement().config()).unwrap();
    let echec = magasin.modifier_fichier(|config: &mut Config| {
        config.onglets_ouverts.clear();
        Err::<(), _>(ErreurMagasin::AppDataAbsente)
    });
    assert!(echec.is_err());
    assert_eq!(fs::read(magasin.emplacement().config()).unwrap(), avant);
}

#[test]
fn champs_inconnus_conserves() {
    let dossier = DossierTemporaire::nouveau();
    let magasin = ouvrir(&dossier);
    let e = magasin.emplacement().clone();
    fs::write(
        e.config(),
        r##"{"version":1,"policeRapide":"Consolas","themes":{"rapide":{"fond":"#1e1e1e"}}}"##,
    )
    .unwrap();
    fs::write(
        e.meta_pc(),
        r#"{"version":1,"pagesMeres":{"p2":"p1"},"repliees":["s1"]}"#,
    )
    .unwrap();

    magasin
        .modifier_fichier(|c: &mut Config| {
            c.corbeille_jours = 7;
            Ok::<_, ErreurMagasin>(())
        })
        .unwrap();
    magasin
        .modifier_fichier(|m: &mut MetaPc| {
            m.ordre_pages.clear();
            Ok::<_, ErreurMagasin>(())
        })
        .unwrap();

    let config: Value = serde_json::from_slice(&fs::read(e.config()).unwrap()).unwrap();
    assert_eq!(config["policeRapide"], json!("Consolas"));
    assert_eq!(
        config["themes"],
        json!({"rapide": {"fond": "#1e1e1e"}}),
        "thèmes gardés bruts"
    );
    assert_eq!(config["corbeilleJours"], json!(7));
    let meta: Value = serde_json::from_slice(&fs::read(e.meta_pc()).unwrap()).unwrap();
    assert_eq!(meta["repliees"], json!(["s1"]));
    assert_eq!(meta["pagesMeres"], json!({"p2": "p1"}));
}

#[test]
fn fichier_illisible_valeurs_par_defaut_et_copie() {
    let dossier = DossierTemporaire::nouveau();
    let magasin = ouvrir(&dossier);
    let e = magasin.emplacement().clone();
    fs::write(e.config(), b"{\"version\":1,\"ongletsOuverts\":[\"n1\"").unwrap();

    let lu = magasin.lire_fichier::<Config>().unwrap();
    // Sauf la durée de la corbeille : la plus longue, faute de connaître celle choisie.
    let attendue = Config {
        corbeille_jours: CORBEILLE_JOURS_MAX,
        ..Config::default()
    };
    assert_eq!(lu.valeur, attendue);
    let avertissement = lu.avertissement.expect("avertissement attendu");
    assert_eq!(avertissement.fichier, e.config());
    assert_eq!(
        fs::read(&avertissement.copie).unwrap(),
        b"{\"version\":1,\"ongletsOuverts\":[\"n1\""
    );
    assert!(avertissement.to_string().contains("illisible"));
    assert!(
        avertissement
            .copie
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("config.json.illisible-")
    );

    // La modification part des valeurs par défaut, le signale, et n'ajoute pas de seconde copie.
    let ((), avertissement) = magasin
        .modifier_fichier(|c: &mut Config| {
            c.onglets_ouverts.push("n7".into());
            Ok::<_, ErreurMagasin>(())
        })
        .unwrap();
    assert!(avertissement.is_some());
    assert_eq!(
        fichiers_commencant_par(e.racine(), "config.json.illisible-").len(),
        1
    );
    let relu = magasin.lire_fichier::<Config>().unwrap();
    assert_eq!(relu.avertissement, None);
    assert_eq!(relu.valeur.onglets_ouverts, ["n7"]);
}

#[test]
fn nettoyer_retire_les_elements_disparus() {
    let items = vec![
        Item {
            id: "pf".into(),
            ..note("Portefeuille")
        },
        Item {
            id: "s1".into(),
            ..note("Section 1")
        },
        Item {
            id: "p1".into(),
            ..note("Page 1")
        },
        Item {
            id: "p2".into(),
            ..note("Page 2")
        },
    ];
    let mut meta = MetaPc::default();
    meta.pages_meres.insert("p2".into(), "p1".into());
    meta.pages_meres.insert("p3".into(), "p1".into()); // page disparue
    meta.pages_meres.insert("p1".into(), "p9".into()); // mère disparue
    meta.ordre_sections
        .insert("pf".into(), vec!["s1".into(), "s2".into()]);
    meta.ordre_sections
        .insert("pf-ancien".into(), vec!["s8".into(), "s9".into()]);
    meta.ordre_pages
        .insert("s1".into(), vec!["p1".into(), "p3".into(), "p2".into()]);
    meta.ordre_pages.insert("s1-bis".into(), vec![]);
    meta.ordre_pages.insert("p1".into(), vec!["p4".into()]); // liste vidée

    let retires = meta.nettoyer(&items);
    assert_eq!(meta.pages_meres, BTreeMap::from([("p2".into(), "p1".into())]));
    assert_eq!(
        meta.ordre_sections,
        BTreeMap::from([("pf".into(), vec!["s1".to_owned()])])
    );
    assert_eq!(
        meta.ordre_pages,
        BTreeMap::from([("s1".into(), vec!["p1".to_owned(), "p2".to_owned()])])
    );
    // 2 pages mères + (s2) + (pf-ancien, s8, s9) + (p3) + (s1-bis) + (p4) = 9
    assert_eq!(retires, 9);
    assert_eq!(meta.nettoyer(&items), 0, "rien de plus au second passage");
}

/// Une série d'opérations sur `meta-pc.json` et `config.json` ne touche pas un octet de
/// `36note.json`.
#[test]
fn les_donnees_ne_bougent_pas() {
    let dossier = DossierTemporaire::nouveau();
    let magasin = ouvrir(&dossier);
    magasin
        .modifier(|base| {
            base.push(Item {
                id: "p1".into(),
                ..note("Page mère")
            });
            base.push(Item {
                id: "p2".into(),
                ..note("Sous-page")
            });
            Ok::<_, ErreurMagasin>(())
        })
        .unwrap();
    let donnees = fs::read(magasin.emplacement().donnees()).unwrap();
    let secours = fs::read(magasin.emplacement().secours()).ok();
    let items = magasin.lire().unwrap();

    for i in 0..5 {
        magasin
            .modifier_fichier(|m: &mut MetaPc| {
                m.pages_meres.insert("p2".into(), "p1".into());
                m.ordre_pages.insert("s1".into(), vec![format!("p{i}")]);
                m.nettoyer(&items);
                Ok::<_, ErreurMagasin>(())
            })
            .unwrap();
        magasin
            .modifier_fichier(|c: &mut Config| {
                c.onglets_ouverts.push(format!("p{i}"));
                c.onglet_actif = Some("p1".into());
                Ok::<_, ErreurMagasin>(())
            })
            .unwrap();
        magasin.lire_fichier::<MetaPc>().unwrap();
        magasin.lire_fichier::<Config>().unwrap();
    }
    assert_eq!(
        fs::read(magasin.emplacement().donnees()).unwrap(),
        donnees,
        "octet pour octet"
    );
    assert_eq!(fs::read(magasin.emplacement().secours()).ok(), secours);
    assert_eq!(
        magasin
            .lire_fichier::<Config>()
            .unwrap()
            .valeur
            .onglets_ouverts
            .len(),
        5
    );
}

#[test]
fn nettoyer_refuse_une_base_vide() {
    let mut meta = MetaPc::default();
    meta.pages_meres.insert("p2".into(), "p1".into());
    meta.ordre_sections.insert("pf".into(), vec!["s1".into()]);
    meta.ordre_pages.insert("s1".into(), vec!["p1".into()]);
    let avant = meta.clone();
    assert_eq!(meta.nettoyer(&[]), 0);
    assert_eq!(
        meta, avant,
        "une base vide (pas chargée, illisible) n'efface rien"
    );
}

/// FR-053 : la mémoire de la vue complète n'est écrite que si elle retient quelque chose, et ses
/// champs inconnus sont conservés.
#[test]
fn memoire_de_la_vue_complete() {
    let defaut = serde_json::to_value(Config::default()).unwrap();
    assert!(
        defaut.get("vueComplete").is_none(),
        "rien à retenir : champ absent"
    );

    let mut config = Config::default();
    config.vue_complete.portefeuille = Some(CLE_NON_CLASSEES.to_owned());
    config.vue_complete.sections.insert("p1".into(), "s1".into());
    config.vue_complete.portefeuilles_replies = true;
    let valeur = serde_json::to_value(&config).unwrap();
    assert_eq!(
        valeur["vueComplete"],
        serde_json::json!({ "portefeuille": "", "sections": { "p1": "s1" }, "portefeuillesReplies": true })
    );

    let lu: Config = serde_json::from_value(serde_json::json!({
        "vueComplete": { "portefeuille": "p2", "plusTard": [1, 2] }
    }))
    .unwrap();
    assert_eq!(lu.vue_complete.portefeuille.as_deref(), Some("p2"));
    let reecrit = serde_json::to_value(&lu).unwrap();
    assert_eq!(reecrit["vueComplete"]["plusTard"], serde_json::json!([1, 2]));
}

/// FR-056 : tri des pages retenu par section ; un nom inconnu est gardé et vaut le tri manuel.
#[test]
fn tri_des_pages_par_section() {
    let mut config = Config::default();
    config
        .vue_complete
        .tris
        .insert("s1".into(), TriPages::Recent.nom().into());
    let valeur = serde_json::to_value(&config).unwrap();
    assert_eq!(
        valeur["vueComplete"]["tris"],
        serde_json::json!({ "s1": "recent" })
    );
    let lu: Config = serde_json::from_value(serde_json::json!({
        "vueComplete": { "tris": { "s1": "alpha", "s2": "taille" } }
    }))
    .unwrap();
    assert_eq!(
        TriPages::depuis(&lu.vue_complete.tris["s1"]),
        TriPages::Alphabetique
    );
    assert_eq!(TriPages::depuis(&lu.vue_complete.tris["s2"]), TriPages::Manuel);
    let reecrit = serde_json::to_value(&lu).unwrap();
    assert_eq!(reecrit["vueComplete"]["tris"]["s2"], "taille");
}
