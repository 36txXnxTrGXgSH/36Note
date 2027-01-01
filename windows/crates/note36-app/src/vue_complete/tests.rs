use std::sync::Arc;

use note36_core::arborescence::{Arborescence, Entree, Groupe, Page, Portefeuille, Section};
use note36_core::dates::Fuseau;
use note36_core::donnees_pc::{CLE_NON_CLASSEES, Config, MemoireVueComplete, MetaPc};
use note36_core::magasin::{Emplacement, Magasin};
use note36_core::operations::Operations;
use note36_core::trousseau::Trousseau;

use super::selection::*;
use super::*;
use crate::mode::Mode;
use crate::theme::Prereglage;

struct Dossier(std::path::PathBuf);

impl Drop for Dossier {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn magasin(nom: &str) -> (Dossier, Arc<Magasin>) {
    let chemin = std::env::temp_dir().join(format!("36note-test-vue-complete-{nom}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&chemin);
    std::fs::create_dir_all(&chemin).unwrap();
    let (m, _) = Magasin::ouvrir(Emplacement::dans(&chemin)).unwrap();
    (Dossier(chemin), Arc::new(m))
}

fn page(id: &str, niveau: usize, sous_pages: Vec<Page>) -> Page {
    Page {
        id: id.to_owned(),
        titre: format!("Page {id}"),
        niveau,
        sous_pages,
    }
}

/// Section : a, b (sous-pages b1, b2), groupe g (c, d), e.
fn entrees() -> Vec<Entree> {
    vec![
        Entree::Page(page("a", 0, vec![])),
        Entree::Page(page("b", 0, vec![page("b1", 1, vec![]), page("b2", 1, vec![])])),
        Entree::Groupe(Groupe {
            id: "g".into(),
            titre: "Groupe".into(),
            couleur: 0,
            entrees: vec![
                Entree::Page(page("c", 0, vec![])),
                Entree::Page(page("d", 0, vec![])),
            ],
        }),
        Entree::Page(page("e", 0, vec![])),
    ]
}

fn arbo() -> Arborescence {
    let section = |id: Option<&str>, entrees| Section {
        id: id.map(str::to_owned),
        titre: id.unwrap_or("Sans section").to_owned(),
        couleur: 1,
        entrees,
    };
    Arborescence {
        portefeuilles: vec![
            Portefeuille {
                id: Some("p1".into()),
                titre: "Travail".into(),
                couleur: 3,
                sections: vec![section(Some("s1"), entrees()), section(Some("s2"), vec![])],
            },
            Portefeuille {
                id: None,
                titre: "Non classées".into(),
                couleur: 0,
                sections: vec![section(None, vec![Entree::Page(page("x", 0, vec![]))])],
            },
        ],
    }
}

#[test]
fn pages_a_plat_dans_l_ordre_d_affichage() {
    let e = entrees();
    let ids: Vec<&str> = pages_a_plat(&e).iter().map(|p| p.id.as_str()).collect();
    assert_eq!(ids, ["a", "b", "b1", "b2", "c", "d", "e"]);
    assert!(contient_page(&e, "d"));
    assert!(!contient_page(&e, "z"));
}

#[test]
fn choix_par_defaut_puis_memorise() {
    let a = arbo();
    let defaut = choisir(&a, &MemoireVueComplete::default());
    assert_eq!(defaut.portefeuille, Some(0));
    assert_eq!(defaut.section, Some(0));
    assert_eq!(defaut.page.as_deref(), Some("a"));

    let mut memoire = MemoireVueComplete {
        portefeuille: Some("p1".into()),
        ..Default::default()
    };
    memoire.sections.insert("p1".into(), "s1".into());
    memoire.pages.insert("p1".into(), "c".into());
    assert_eq!(choisir(&a, &memoire).page.as_deref(), Some("c"));

    // Section vide : aucune page ; portefeuille « Non classées » par sa clé.
    memoire.sections.insert("p1".into(), "s2".into());
    assert_eq!(
        choisir(&a, &memoire),
        Choix {
            portefeuille: Some(0),
            section: Some(1),
            page: None
        }
    );
    memoire.portefeuille = Some(CLE_NON_CLASSEES.into());
    let c = choisir(&a, &memoire);
    assert_eq!((c.portefeuille, c.page.as_deref()), (Some(1), Some("x")));

    // Ce qui a disparu est remplacé par le premier disponible.
    memoire.portefeuille = Some("disparu".into());
    memoire.sections.insert("p1".into(), "disparue".into());
    memoire.pages.insert("p1".into(), "x".into());
    let c = choisir(&a, &memoire);
    assert_eq!(
        (c.portefeuille, c.section, c.page.as_deref()),
        (Some(0), Some(0), Some("a"))
    );
    assert_eq!(choisir(&Arborescence::default(), &memoire), Choix::default());
}

#[test]
fn soeur_precedente_et_soeurs() {
    let e = entrees();
    let precedente = |id| soeur_precedente(&e, id).map(|p| p.id.clone());
    assert_eq!(precedente("a"), None);
    assert_eq!(precedente("b").as_deref(), Some("a"));
    // Le groupe ne compte pas parmi les sœurs ; e suit b.
    assert_eq!(precedente("e").as_deref(), Some("b"));
    assert_eq!(precedente("b2").as_deref(), Some("b1"));
    assert_eq!(precedente("b1"), None);
    assert_eq!(precedente("d").as_deref(), Some("c"));
    assert_eq!(soeurs(&e, "e").unwrap(), ["a", "b", "e"]);
    assert_eq!(soeurs(&e, "b2").unwrap(), ["b1", "b2"]);
    assert_eq!(soeurs(&e, "c").unwrap(), ["c", "d"]);
    assert_eq!(soeurs(&e, "z"), None);
}

#[test]
fn reordonner_vers_la_cible() {
    let ordre: Vec<String> = ["a", "b", "c", "d"].map(String::from).to_vec();
    assert_eq!(reordonner(&ordre, "a", "c").unwrap(), ["b", "c", "a", "d"]);
    assert_eq!(reordonner(&ordre, "d", "b").unwrap(), ["a", "d", "b", "c"]);
    assert_eq!(reordonner(&ordre, "b", "b"), None);
    assert_eq!(reordonner(&ordre, "z", "b"), None);
}

#[test]
fn dates_relatives() {
    let utc = Fuseau::Utc;
    // 2026-12-17 (jeudi) 09:42 UTC.
    let maintenant = 1_797_500_000_000_i64 - 1_797_500_000_000_i64 % 86_400_000 + (9 * 60 + 42) * 60_000;
    let jour = 86_400_000;
    assert_eq!(date_relative(maintenant, maintenant, utc), "Aujourd’hui 09:42");
    assert_eq!(
        date_relative(maintenant - 9 * 3_600_000, maintenant, utc),
        "Aujourd’hui 00:42"
    );
    assert_eq!(
        date_relative(maintenant - 10 * 3_600_000, maintenant, utc),
        "Hier"
    );
    let (a, m, j) = note36_core::dates::date_civile(maintenant.div_euclid(jour));
    let nom = |decalage: i64| date_relative(maintenant - decalage * jour, maintenant, utc);
    // Jour de la semaine (1970-01-01 = jeudi).
    let semaine = [
        "Lundi", "Mardi", "Mercredi", "Jeudi", "Vendredi", "Samedi", "Dimanche",
    ];
    let rang = |decalage: i64| {
        semaine[usize::try_from((maintenant.div_euclid(jour) - decalage + 3).rem_euclid(7)).unwrap()]
    };
    for decalage in 2..=6 {
        assert_eq!(nom(decalage), rang(decalage));
    }
    let (a7, m7, j7) = note36_core::dates::date_civile(maintenant.div_euclid(jour) - 7);
    assert_eq!(nom(7), format!("{j7:02}/{m7:02}/{a7:04}"));
    // Un instant à venir garde sa date.
    let (a1, m1, j1) = note36_core::dates::date_civile(maintenant.div_euclid(jour) + 1);
    assert_eq!(nom(-1), format!("{j1:02}/{m1:02}/{a1:04}"));
    let _ = (a, m, j);
    // Le fuseau compte : 23:30 UTC la veille est « aujourd'hui » à Paris (UTC+1 en hiver).
    let minuit_utc = maintenant - maintenant % jour;
    assert_eq!(
        date_relative(
            minuit_utc - 30 * 60_000,
            minuit_utc + 3_600_000,
            Fuseau::EuropeCentrale
        ),
        "Aujourd’hui 00:30"
    );
}

/// FR-119 : la colonne des pages date les pages à l'heure réglée dans Windows, comme le reste de
/// l'application, et non plus à l'heure de Paris fixe.
#[test]
fn dates_des_pages_a_l_heure_du_poste() {
    let source = include_str!("pages.rs");
    assert!(source.contains("date_relative(i.updated_at, maintenant, crate::fuseau::du_poste())"));
    assert!(!source.contains(&["Fuseau::", "default()"].concat()));
}

#[test]
fn prochaine_couleur_jamais_neutre() {
    for n in 0..100 {
        let c = prochaine_couleur(n);
        assert!((1..=28).contains(&c), "{n} → {c}");
    }
    assert_eq!(prochaine_couleur(0), 1);
    assert_eq!(prochaine_couleur(28), 1);
}

fn titres(m: &Magasin, parent: Option<&str>) -> Vec<String> {
    let mut enfants: Vec<_> = m
        .lire()
        .unwrap()
        .iter()
        .filter(|i| i.parent_id.as_deref() == parent)
        .cloned()
        .collect();
    enfants.sort_by_key(|i| i.position);
    enfants.into_iter().map(|i| i.title).collect()
}

fn vue(m: &Arc<Magasin>) -> VueComplete {
    VueComplete::ouvrir(m, Arc::new(Trousseau::nouveau()), || {})
}

#[test]
fn creer_portefeuille_section_page_et_memoire() {
    let (_d, m) = magasin("creer");
    let mut v = vue(&m);
    assert_eq!(v.fil_d_ariane(), "");
    v.appliquer(Action::CreerPortefeuille {
        titre: "Travail".into(),
        couleur: 5,
    });
    v.attendre_ecritures();
    v.rafraichir();
    assert_eq!(v.fil_d_ariane(), "Travail");
    let p = m
        .lire()
        .unwrap()
        .iter()
        .find(|i| i.title == "Travail")
        .cloned()
        .unwrap();
    assert_eq!(p.color_index, 5);

    v.appliquer(Action::NouvelleSection);
    v.attendre_ecritures();

    v.attendre_ecritures();
    v.rafraichir();
    // La section créée est ouverte et proposée au renommage.
    assert!(matches!(v.dialogue, Some(Dialogue::Renommer { .. })));
    v.dialogue = None;
    assert_eq!(v.fil_d_ariane(), "Travail › Nouvelle section");

    v.appliquer(Action::NouvellePage);
    v.attendre_ecritures();

    v.attendre_ecritures();
    v.rafraichir();
    v.dialogue = None;
    assert_eq!(v.fil_d_ariane(), "Travail › Nouvelle section › Nouvelle page");

    // Mémoire écrite dans config.json (vueComplete), relue par une nouvelle vue.
    let ctx = egui::Context::default();
    v.retenir(&ctx);
    v.attendre_ecritures();
    let config = m.lire_fichier::<Config>().unwrap().valeur;
    assert_eq!(config.vue_complete.portefeuille.as_deref(), Some(p.id.as_str()));
    let page = v.choix.page.clone().unwrap();
    assert_eq!(config.vue_complete.pages.get(&p.id), Some(&page));
    let relue = vue(&m);
    assert_eq!(relue.choix.page.as_deref(), Some(page.as_str()));
}

#[test]
fn sous_pages_tab_et_promotion() {
    let (_d, m) = magasin("sous-pages");
    let t = Trousseau::nouveau();
    let ops = Operations::new(&m, &t);
    let p = ops.creer_dossier(None, "Perso", 2).unwrap();
    let s = ops.creer_dossier(Some(&p), "Idées", 3).unwrap();
    let a = ops.creer_note(Some(&s), "A", 0, Vec::new()).unwrap();
    ops.definir_position(&a, 0).unwrap();
    let b = ops.creer_note(Some(&s), "B", 0, Vec::new()).unwrap();
    ops.definir_position(&b, 1).unwrap();
    let mut v = vue(&m);
    v.appliquer(Action::ChoisirPage(b.clone()));
    v.attendre_ecritures();
    v.appliquer(Action::FaireSousPage(b.clone()));
    v.attendre_ecritures();
    let meta = m.lire_fichier::<MetaPc>().unwrap().valeur;
    assert_eq!(meta.pages_meres.get(&b), Some(&a));
    v.rafraichir();
    // A n'a pas de page au-dessus : message, rien d'écrit.
    v.appliquer(Action::FaireSousPage(a.clone()));
    v.attendre_ecritures();
    assert!(v.erreur.take().is_some());
    v.appliquer(Action::Promouvoir(b.clone()));
    v.attendre_ecritures();
    assert!(m.lire_fichier::<MetaPc>().unwrap().valeur.pages_meres.is_empty());

    // Nouvelle sous-page : créée dans le dossier de sa mère, rattachée à elle.
    v.rafraichir();
    v.appliquer(Action::NouvelleSousPage(a.clone()));
    v.attendre_ecritures();
    let meta = m.lire_fichier::<MetaPc>().unwrap().valeur;
    let (fille, mere) = meta.pages_meres.iter().next().unwrap();
    assert_eq!(mere, &a);
    let fille = m
        .lire()
        .unwrap()
        .iter()
        .find(|i| &i.id == fille)
        .cloned()
        .unwrap();
    assert_eq!(fille.parent_id.as_deref(), Some(s.as_str()));
}

#[test]
fn reordonner_deplacer_supprimer() {
    let (_d, m) = magasin("ordre");
    let t = Trousseau::nouveau();
    let ops = Operations::new(&m, &t);
    let p = ops.creer_dossier(None, "Perso", 2).unwrap();
    let s1 = ops.creer_dossier(Some(&p), "Un", 3).unwrap();
    let s2 = ops.creer_dossier(Some(&p), "Deux", 4).unwrap();
    let a = ops.creer_note(Some(&s1), "A", 0, Vec::new()).unwrap();
    let b = ops.creer_note(Some(&s1), "B", 0, Vec::new()).unwrap();
    let mut v = vue(&m);
    v.appliquer(Action::Reordonner(vec![s2.clone(), s1.clone()]));
    v.attendre_ecritures();
    assert_eq!(titres(&m, Some(&p)), ["Deux", "Un"]);
    v.appliquer(Action::Reordonner(vec![b.clone(), a.clone()]));
    v.attendre_ecritures();
    assert_eq!(titres(&m, Some(&s1)), ["B", "A"]);
    // A emmène sa sous-page C.
    let c = ops.creer_note(Some(&s1), "C", 0, Vec::new()).unwrap();
    note36_core::arborescence::faire_sous_page(&m, &c, &a).unwrap();
    v.rafraichir();
    v.appliquer(Action::Deplacer {
        id: a.clone(),
        parent: Some(s2.clone()),
    });
    v.attendre_ecritures();
    let mut deplacees = titres(&m, Some(&s2));
    deplacees.sort();
    assert_eq!(deplacees, ["A", "C"]);
    assert_eq!(
        m.lire_fichier::<MetaPc>().unwrap().valeur.pages_meres.get(&c),
        Some(&a)
    );
    v.appliquer(Action::Renommer {
        id: a.clone(),
        titre: "A bis".into(),
    });
    v.attendre_ecritures();
    v.appliquer(Action::Colorer {
        id: s2.clone(),
        couleur: 9,
    });
    v.attendre_ecritures();
    v.appliquer(Action::Supprimer(s1.clone()));
    v.attendre_ecritures();
    let base = m.lire().unwrap();
    assert!(
        base.iter().all(|i| i.id != s1 && i.id != b),
        "section et page dans la corbeille"
    );
    assert!(base.iter().any(|i| i.title == "A bis"));
    assert_eq!(base.iter().find(|i| i.id == s2).unwrap().color_index, 9);
    assert!(v.erreur.is_none(), "{:?}", v.erreur);
}

#[test]
fn recherche_limitee_au_portefeuille() {
    let (_d, m) = magasin("recherche");
    let t = Trousseau::nouveau();
    let ops = Operations::new(&m, &t);
    let p1 = ops.creer_dossier(None, "Un", 2).unwrap();
    let p2 = ops.creer_dossier(None, "Deux", 3).unwrap();
    ops.creer_note(Some(&p1), "Recette de crêpes", 0, Vec::new())
        .unwrap();
    ops.creer_note(Some(&p2), "Crêpes du dimanche", 0, Vec::new())
        .unwrap();
    let mut v = vue(&m);
    v.appliquer(Action::ChoisirPortefeuille(p1.clone()));
    v.attendre_ecritures();
    v.rafraichir();
    v.recherche = "crepes".into();
    let trouves: Vec<String> = v.resultats().iter().map(|r| r.titre.clone()).collect();
    assert_eq!(trouves, ["Recette de crêpes"]);
}

/// Une image complète de la vue, sans fenêtre : rien ne panique, données vides ou non.
#[test]
fn affichage_sans_fenetre() {
    let (_d, m) = magasin("affichage");
    let theme = Prereglage::Sombre.theme(Mode::Complete);
    let ctx = egui::Context::default();
    let mut v = vue(&m);
    let image = |v: &mut VueComplete| {
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::TopBottomPanel::top("titre").show(ctx, |ui| {
                v.barre_titre(ui, &theme);
            });
            v.afficher(ctx, &theme, &mut |ui| {
                ui.label("Aucune source");
            });
        });
    };
    image(&mut v);
    let t = Trousseau::nouveau();
    let ops = Operations::new(&m, &t);
    let p = ops.creer_dossier(None, "Perso", 2).unwrap();
    let s = ops.creer_dossier(Some(&p), "Idées", 3).unwrap();
    let g = ops.creer_dossier(Some(&s), "Groupe", 4).unwrap();
    ops.creer_note(Some(&s), "A", 0, Vec::new()).unwrap();
    ops.creer_note(Some(&g), "B", 0, Vec::new()).unwrap();
    ops.creer_note(None, "Racine", 0, Vec::new()).unwrap();
    v.rafraichir();
    image(&mut v);
    v.memoire.portefeuilles_replies = true;
    image(&mut v);
    v.recherche = "a".into();
    image(&mut v);
    assert!(v.erreur.is_none(), "{:?}", v.erreur);
}

/// FR-149 : un dossier change de niveau par « Déplacer vers » : section → portefeuille,
/// portefeuille → section d'un autre, section → groupe de pages ; jamais dans lui-même.
#[test]
fn deplacer_des_dossiers_entre_niveaux() {
    let (_d, m) = magasin("dossiers");
    let t = Trousseau::nouveau();
    let ops = Operations::new(&m, &t);
    let perso = ops.creer_dossier(None, "Perso", 2).unwrap();
    let travail = ops.creer_dossier(None, "Travail", 3).unwrap();
    let recettes = ops.creer_dossier(Some(&perso), "Recettes", 4).unwrap();
    let voyages = ops.creer_dossier(Some(&perso), "Voyages", 5).unwrap();
    let tarte = ops.creer_note(Some(&recettes), "Tarte", 0, Vec::new()).unwrap();
    let mut v = vue(&m);
    // Menu : ni le dossier lui-même, ni ses sections ; Recettes peut aller dans Travail.
    let destinations = super::portefeuilles::destinations_de_dossier(&v, &perso);
    assert_eq!(destinations.len(), 1, "seul Travail est proposé");
    assert_eq!(destinations[0].1, travail);
    // Section → portefeuille, avec sa page.
    v.appliquer(Action::Deplacer {
        id: recettes.clone(),
        parent: None,
    });
    v.attendre_ecritures();
    v.rafraichir();
    assert!(titres(&m, None).contains(&"Recettes".to_owned()));
    assert_eq!(titres(&m, Some(&recettes)), ["Tarte"]);
    // Portefeuille → section d'un autre portefeuille.
    v.appliquer(Action::Deplacer {
        id: recettes.clone(),
        parent: Some(travail.clone()),
    });
    v.attendre_ecritures();
    v.rafraichir();
    assert_eq!(titres(&m, Some(&travail)), ["Recettes"]);
    // Section → groupe de pages dans une autre section : visible dans la colonne des pages.
    v.appliquer(Action::Deplacer {
        id: recettes.clone(),
        parent: Some(voyages.clone()),
    });
    v.attendre_ecritures();
    v.rafraichir();
    assert_eq!(titres(&m, Some(&voyages)), ["Recettes"]);
    let groupe = v
        .arbo
        .portefeuilles
        .iter()
        .flat_map(|p| &p.sections)
        .find(|s| s.id.as_deref() == Some(voyages.as_str()))
        .and_then(|s| {
            s.entrees.iter().find_map(|e| match e {
                note36_core::arborescence::Entree::Groupe(g) => Some(g.id.clone()),
                note36_core::arborescence::Entree::Page(_) => None,
            })
        });
    assert_eq!(groupe.as_deref(), Some(recettes.as_str()));
    // Jamais dans lui-même ni dans ce qu'il contient : refusé, rien ne bouge.
    v.appliquer(Action::Deplacer {
        id: perso.clone(),
        parent: Some(voyages.clone()),
    });
    v.attendre_ecritures();
    assert!(titres(&m, None).contains(&"Perso".to_owned()));
    let _ = tarte;
}

/// FR-149 : « Nouveau groupe de pages » d'une section crée un dossier dedans, proposé au
/// renommage, montré comme groupe dans la colonne des pages ; un groupe peut en contenir un autre.
#[test]
fn nouveau_groupe_de_pages_dans_une_section_puis_dans_un_groupe() {
    let (_d, m) = magasin("groupe");
    let t = Trousseau::nouveau();
    let ops = Operations::new(&m, &t);
    let perso = ops.creer_dossier(None, "Perso", 2).unwrap();
    let recettes = ops.creer_dossier(Some(&perso), "Recettes", 4).unwrap();
    let mut v = vue(&m);
    v.appliquer(Action::NouveauGroupe(recettes.clone()));
    v.attendre_ecritures();
    assert_eq!(titres(&m, Some(&recettes)), [super::NOUVEAU_GROUPE]);
    let groupe = m
        .lire()
        .unwrap()
        .iter()
        .find(|i| i.parent_id.as_deref() == Some(recettes.as_str()))
        .map(|i| i.id.clone())
        .unwrap();
    assert!(
        matches!(&v.dialogue, Some(super::Dialogue::Renommer { id, .. }) if *id == groupe),
        "proposé au renommage"
    );
    v.dialogue = None;
    // Un groupe dans le groupe.
    v.appliquer(Action::NouveauGroupe(groupe.clone()));
    v.attendre_ecritures();
    assert_eq!(titres(&m, Some(&groupe)), [super::NOUVEAU_GROUPE]);
}

/// Un autre programme tient le verrou des notes : l'écran se redessine sans l'attendre.
#[test]
fn rafraichir_n_attend_pas_le_verrou() {
    let (d, m) = magasin("verrou-tenu");
    let mut v = vue(&m);
    let (autre, _) = Magasin::ouvrir(Emplacement::dans(&d.0)).unwrap();
    let garde = autre.verrouiller().unwrap();
    let debut = Instant::now();
    v.rafraichir();
    let duree = debut.elapsed();
    drop(garde);
    assert!(duree < std::time::Duration::from_secs(2), "écran figé {duree:?}");
}
