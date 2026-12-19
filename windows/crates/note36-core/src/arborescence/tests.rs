//! Tests de la correspondance portefeuilles / sections / pages (FR-052). Notes inventées.

use super::*;
use crate::essais::DossierTemporaire;
use crate::magasin::Emplacement;
use crate::modele::ItemType;

fn dossier(id: &str, titre: &str, parent: Option<&str>) -> Item {
    Item {
        id: id.into(),
        parent_id: parent.map(str::to_owned),
        genre: ItemType::Folder,
        title: titre.into(),
        ..Item::default()
    }
}

fn note(id: &str, titre: &str, parent: Option<&str>) -> Item {
    Item {
        id: id.into(),
        parent_id: parent.map(str::to_owned),
        genre: ItemType::Note,
        title: titre.into(),
        ..Item::default()
    }
}

fn place(mut item: Item, position: i32) -> Item {
    item.position = position;
    item
}

fn meres(relations: &[(&str, &str)]) -> MetaPc {
    let mut meta = MetaPc::default();
    for (page, mere) in relations {
        meta.pages_meres.insert((*page).into(), (*mere).into());
    }
    meta
}

/// Lignes de la colonne des pages : `titre` pour une page (indentée de deux espaces par niveau),
/// `[titre]` pour un groupe, son contenu indenté.
fn colonne(entrees: &[Entree]) -> Vec<String> {
    fn page(p: &Page, lignes: &mut Vec<String>) {
        lignes.push(format!("{}{}", "  ".repeat(p.niveau), p.titre));
        for s in &p.sous_pages {
            page(s, lignes);
        }
    }
    fn parcourir(entrees: &[Entree], retrait: usize, lignes: &mut Vec<String>) {
        for entree in entrees {
            match entree {
                Entree::Page(p) => {
                    let mut sous = Vec::new();
                    page(p, &mut sous);
                    lignes.extend(sous.into_iter().map(|l| format!("{}{l}", "  ".repeat(retrait))));
                }
                Entree::Groupe(g) => {
                    lignes.push(format!("{}[{}]", "  ".repeat(retrait), g.titre));
                    parcourir(&g.entrees, retrait + 1, lignes);
                }
            }
        }
    }
    let mut lignes = Vec::new();
    parcourir(entrees, 0, &mut lignes);
    lignes
}

fn sections(portefeuille: &Portefeuille) -> Vec<(&str, Option<&str>)> {
    portefeuille
        .sections
        .iter()
        .map(|s| (s.titre.as_str(), s.id.as_deref()))
        .collect()
}

// ---------------------------------------------------------------- calcul

#[test]
fn portefeuilles_sections_pages() {
    let items = vec![
        dossier("pf", "Travail", None),
        Item {
            color_index: 4,
            ..dossier("s1", "Réunions", Some("pf"))
        },
        dossier("s2", "Projets", Some("pf")),
        note("p1", "Lundi", Some("s1")),
        note("p2", "Mardi", Some("s1")),
        note("p3", "Plan", Some("s2")),
    ];
    let vue = Arborescence::calculer(&items, &MetaPc::default());
    assert_eq!(vue.portefeuilles.len(), 1);
    let pf = &vue.portefeuilles[0];
    assert_eq!((pf.id.as_deref(), pf.titre.as_str()), (Some("pf"), "Travail"));
    // Même position : titre à la française.
    assert_eq!(sections(pf), [("Projets", Some("s2")), ("Réunions", Some("s1"))]);
    assert_eq!(pf.sections[1].couleur, 4, "couleur de l'onglet = colorIndex");
    assert_eq!(colonne(&pf.sections[1].entrees), ["Lundi", "Mardi"]);
    assert_eq!(colonne(&pf.sections[0].entrees), ["Plan"]);
}

#[test]
fn ordre_par_position_puis_titre() {
    let items = vec![
        place(dossier("b", "Beta", None), 2),
        place(dossier("a", "Alpha", None), 5),
        place(dossier("c", "Été", None), 2),
        place(dossier("s1", "Zèbre", Some("a")), 0),
        place(dossier("s2", "abeille", Some("a")), 1),
        place(note("n1", "Troisième", Some("s1")), 3),
        place(note("n2", "Première", Some("s1")), 1),
        place(note("n3", "Deuxième", Some("s1")), 2),
        place(note("n4", "égalité", Some("s1")), 2),
    ];
    let vue = Arborescence::calculer(&items, &MetaPc::default());
    let titres: Vec<&str> = vue.portefeuilles.iter().map(|p| p.titre.as_str()).collect();
    assert_eq!(
        titres,
        ["Beta", "Été", "Alpha"],
        "position d'abord, puis titre à la française"
    );
    let alpha = &vue.portefeuilles[2];
    assert_eq!(sections(alpha), [("Zèbre", Some("s1")), ("abeille", Some("s2"))]);
    assert_eq!(
        colonne(&alpha.sections[0].entrees),
        ["Première", "Deuxième", "égalité", "Troisième"]
    );
}

#[test]
fn cas_hors_du_modele_onenote() {
    let items = vec![
        dossier("pf", "Maison", None),
        dossier("s1", "Travaux", Some("pf")),
        place(dossier("g1", "Cuisine", Some("s1")), 1),
        place(dossier("g2", "Plomberie", Some("g1")), 0),
        note("p-g2", "Devis", Some("g2")),
        note("p-g1", "Carrelage", Some("g1")),
        place(note("p-s1", "Planning", Some("s1")), 0),
        note("p-pf", "Posée dans le portefeuille", Some("pf")),
        note("r1", "Note à la racine", None),
        note("orpheline", "Parent disparu", Some("absent")),
    ];
    let avant = items.clone();
    let vue = Arborescence::calculer(&items, &MetaPc::default());
    assert_eq!(items, avant, "aucun Item modifié");
    assert_eq!(vue.portefeuilles.len(), 2);

    let maison = &vue.portefeuilles[0];
    assert_eq!(
        sections(maison),
        [("Travaux", Some("s1")), (TITRE_SANS_SECTION, None)],
        "notes posées dans le portefeuille : section automatique « Sans section »"
    );
    // Dossier dans une section : groupe de pages, niveaux suivants imbriqués.
    assert_eq!(
        colonne(&maison.sections[0].entrees),
        [
            "Planning",
            "[Cuisine]",
            "  Carrelage",
            "  [Plomberie]",
            "    Devis"
        ]
    );
    assert_eq!(
        colonne(&maison.sections[1].entrees),
        ["Posée dans le portefeuille"]
    );

    let non_classees = &vue.portefeuilles[1];
    assert_eq!(
        (non_classees.id.as_deref(), non_classees.titre.as_str()),
        (None, TITRE_NON_CLASSEES)
    );
    assert_eq!(sections(non_classees), [(TITRE_SANS_SECTION, None)]);
    assert_eq!(
        colonne(&non_classees.sections[0].entrees),
        ["Note à la racine", "Parent disparu"]
    );

    // Sans notes à la racine, pas de portefeuille automatique.
    let vue = Arborescence::calculer(&items[..8], &MetaPc::default());
    assert!(vue.portefeuilles.iter().all(|p| p.id.is_some()));
}

#[test]
fn le_dossier_des_notes_rapides_est_un_portefeuille_ordinaire() {
    let items = vec![
        dossier("rapide", "Notes rapides", None),
        note("q1", "Idée du matin", Some("rapide")),
    ];
    let vue = Arborescence::calculer(&items, &MetaPc::default());
    let rapide = &vue.portefeuilles[0];
    assert_eq!(rapide.id.as_deref(), Some("rapide"));
    assert_eq!(sections(rapide), [(TITRE_SANS_SECTION, None)]);
    assert_eq!(colonne(&rapide.sections[0].entrees), ["Idée du matin"]);
}

#[test]
fn sous_pages_sur_trois_niveaux() {
    let items = vec![
        dossier("pf", "Cours", None),
        dossier("s1", "Histoire", Some("pf")),
        place(note("p1", "Antiquité", Some("s1")), 0),
        place(note("p2", "Rome", Some("s1")), 1),
        place(note("p3", "César", Some("s1")), 2),
        place(note("p4", "Pompée", Some("s1")), 3),
        place(note("p5", "Moyen Âge", Some("s1")), 4),
        place(note("p6", "Grèce", Some("s1")), 5),
    ];
    let meta = meres(&[("p2", "p1"), ("p3", "p2"), ("p4", "p3"), ("p6", "p1")]);
    let vue = Arborescence::calculer(&items, &meta);
    // p4 serait au 4e niveau : rattachée au dernier niveau permis (sœur de César).
    assert_eq!(
        colonne(&vue.portefeuilles[0].sections[0].entrees),
        [
            "Antiquité",
            "  Rome",
            "    César",
            "    Pompée",
            "  Grèce",
            "Moyen Âge"
        ]
    );
}

#[test]
fn relations_impossibles_ignorees_a_l_affichage() {
    let items = vec![
        dossier("pf", "Cours", None),
        dossier("s1", "Histoire", Some("pf")),
        dossier("s2", "Géographie", Some("pf")),
        note("p1", "Antiquité", Some("s1")),
        note("p2", "Fleuves", Some("s2")),
        place(note("p3", "Rome", Some("s1")), 1),
        place(note("a", "A", Some("s1")), 2),
        place(note("b", "B", Some("s1")), 3),
        dossier("g", "Groupe", Some("s1")),
    ];
    let meta = meres(&[
        ("p2", "p1"),     // mère dans une autre section
        ("p3", "absent"), // mère disparue
        ("a", "b"),       // cycle
        ("b", "a"),
        ("p1", "g"), // mère qui n'est pas une note
    ]);
    let vue = Arborescence::calculer(&items, &meta);
    let histoire = &vue.portefeuilles[0].sections[1];
    assert_eq!(histoire.titre, "Histoire");
    assert_eq!(
        colonne(&histoire.entrees),
        ["Antiquité", "[Groupe]", "Rome", "A", "B"]
    );
}

#[test]
fn nettoyer_rend_page_la_sous_page_deplacee() {
    let mut items = vec![
        dossier("s1", "Histoire", None),
        dossier("s2", "Géographie", None),
        note("p1", "Antiquité", Some("s1")),
        note("p2", "Rome", Some("s1")),
        note("p3", "Grèce", Some("s1")),
    ];
    let mut meta = meres(&[("p2", "p1"), ("p3", "p1")]);
    assert_eq!(meta.nettoyer(&items), 0);
    // Rome change de section : redevient page.
    items[3].parent_id = Some("s2".into());
    assert_eq!(meta.nettoyer(&items), 1);
    assert_eq!(meta.pages_meres.len(), 1);
    // La mère de Grèce n'est plus une note : Grèce redevient page.
    items[2].genre = ItemType::Folder;
    assert_eq!(meta.nettoyer(&items), 1);
    assert!(meta.pages_meres.is_empty());
}

#[test]
fn oublier_les_elements_restaures() {
    let mut meta = meres(&[("p2", "p1"), ("p3", "p2"), ("p4", "p9")]);
    meta.ordre_pages
        .insert("s1".into(), vec!["p1".into(), "p2".into()]);
    meta.ordre_sections.insert("p2".into(), vec!["x".into()]);
    assert_eq!(meta.oublier(["p2"]), 5);
    assert_eq!(meta.pages_meres.len(), 1, "seule p4 → p9 reste");
    assert_eq!(meta.ordre_pages["s1"], ["p1"]);
    assert!(meta.ordre_sections.is_empty());
}

// ---------------------------------------------------------------- faire_sous_page, promouvoir

fn magasin(dossier: &DossierTemporaire, items: Vec<Item>) -> Magasin {
    let (magasin, _) = Magasin::ouvrir(Emplacement::dans(dossier.chemin())).unwrap();
    magasin
        .modifier(|base| {
            base.extend(items);
            Ok::<_, ErreurMagasin>(())
        })
        .unwrap();
    magasin
}

fn base_cours() -> Vec<Item> {
    vec![
        dossier("pf", "Cours", None),
        dossier("s1", "Histoire", Some("pf")),
        dossier("s2", "Géographie", Some("pf")),
        place(note("p1", "Antiquité", Some("s1")), 0),
        place(note("p2", "Rome", Some("s1")), 1),
        place(note("p3", "César", Some("s1")), 2),
        place(note("p4", "Pompée", Some("s1")), 3),
        note("f1", "Fleuves", Some("s2")),
    ]
}

#[test]
fn sous_pages_ne_touchent_que_meta_pc() {
    let donnees = DossierTemporaire::nouveau();
    let m = magasin(&donnees, base_cours());
    let notes_avant = std::fs::read(m.emplacement().donnees()).unwrap();

    faire_sous_page(&m, "p2", "p1").unwrap();
    faire_sous_page(&m, "p3", "p2").unwrap();
    let meta = m.lire_fichier::<MetaPc>().unwrap().valeur;
    assert_eq!(meta.pages_meres.len(), 2);
    let vue = Arborescence::calculer(&m.lire().unwrap(), &meta);
    assert_eq!(
        colonne(&vue.portefeuilles[0].sections[1].entrees),
        ["Antiquité", "  Rome", "    César", "Pompée"]
    );

    assert!(promouvoir(&m, "p2").unwrap());
    assert!(!promouvoir(&m, "p2").unwrap(), "déjà une page");
    let meta = m.lire_fichier::<MetaPc>().unwrap().valeur;
    let vue = Arborescence::calculer(&m.lire().unwrap(), &meta);
    assert_eq!(
        colonne(&vue.portefeuilles[0].sections[1].entrees),
        ["Antiquité", "Rome", "  César", "Pompée"],
        "les sous-pages suivent la page promue"
    );
    assert_eq!(
        std::fs::read(m.emplacement().donnees()).unwrap(),
        notes_avant,
        "36note.json inchangé"
    );
}

#[test]
fn sous_pages_refusees() {
    let donnees = DossierTemporaire::nouveau();
    let m = magasin(&donnees, base_cours());
    faire_sous_page(&m, "p2", "p1").unwrap();
    faire_sous_page(&m, "p3", "p2").unwrap();

    assert!(matches!(
        faire_sous_page(&m, "p4", "p3"),
        Err(ErreurArborescence::TropProfond)
    ));
    // Rome (et César sous elle) sous Pompée : César serait au 4e niveau.
    faire_sous_page(&m, "p4", "p1").unwrap();
    assert!(matches!(
        faire_sous_page(&m, "p2", "p4"),
        Err(ErreurArborescence::TropProfond)
    ));
    assert!(matches!(
        faire_sous_page(&m, "p1", "p3"),
        Err(ErreurArborescence::Cycle)
    ));
    assert!(matches!(
        faire_sous_page(&m, "p1", "p1"),
        Err(ErreurArborescence::Cycle)
    ));
    assert!(matches!(
        faire_sous_page(&m, "f1", "p1"),
        Err(ErreurArborescence::AilleursQueLaMere)
    ));
    assert!(matches!(
        faire_sous_page(&m, "p1", "s1"),
        Err(ErreurArborescence::PasUnePage { .. })
    ));
    assert!(matches!(
        faire_sous_page(&m, "p1", "absent"),
        Err(ErreurArborescence::Introuvable { .. })
    ));
    let meta = m.lire_fichier::<MetaPc>().unwrap().valeur;
    assert_eq!(meta.pages_meres.len(), 3, "rien d'écrit par un refus");
}

// ---------------------------------------------------------------- une transaction (FR-119)

#[test]
fn sous_page_creee_avec_sa_relation_en_une_transaction() {
    use crate::operations::Operations;
    use crate::trousseau::Trousseau;
    let donnees = DossierTemporaire::nouveau();
    let m = magasin(&donnees, base_cours());
    let trousseau = Trousseau::nouveau();
    let ops = Operations::new(&m, &trousseau);
    let id = ops.creer_sous_page("p1", "Sénat").unwrap();
    let items = m.lire().unwrap();
    let creee = items.iter().find(|i| i.id == id).unwrap();
    assert_eq!(
        (creee.parent_id.as_deref(), creee.title.as_str()),
        (Some("s1"), "Sénat"),
        "née dans le dossier de sa mère"
    );
    let meta = m.lire_fichier::<MetaPc>().unwrap().valeur;
    assert_eq!(meta.pages_meres.get(&id).map(String::as_str), Some("p1"));

    // Refus (trois niveaux au plus) : ni page ni relation écrites.
    faire_sous_page(&m, "p3", &id).unwrap();
    let (notes_avant, meta_avant) = (
        std::fs::read(m.emplacement().donnees()).unwrap(),
        std::fs::read(m.emplacement().meta_pc()).unwrap(),
    );
    let refus = ops.creer_sous_page("p3", "Trop bas").unwrap_err();
    assert!(refus.to_string().contains("trois niveaux"), "{refus}");
    assert!(ops.creer_sous_page("absente", "Perdue").is_err());
    assert_eq!(std::fs::read(m.emplacement().donnees()).unwrap(), notes_avant);
    assert_eq!(std::fs::read(m.emplacement().meta_pc()).unwrap(), meta_avant);
}

#[test]
fn ordre_ecrit_en_une_transaction() {
    use crate::operations::Operations;
    use crate::trousseau::Trousseau;
    let donnees = DossierTemporaire::nouveau();
    let m = magasin(&donnees, base_cours());
    let trousseau = Trousseau::nouveau();
    let ops = Operations::new(&m, &trousseau);
    let notes_avant = std::fs::read(m.emplacement().donnees()).unwrap();
    // Un élément disparu entre-temps : rien n'est écrit, pas même les premiers rangs.
    let ordre = [("p4", 0), ("p3", 1), ("absente", 2), ("p1", 3)].map(|(id, r)| (id.to_owned(), r));
    assert!(ops.definir_positions(&ordre).is_err());
    assert_eq!(std::fs::read(m.emplacement().donnees()).unwrap(), notes_avant);
    let ordre = [("p4", 0), ("p3", 1), ("p2", 2), ("p1", 3)].map(|(id, r)| (id.to_owned(), r));
    ops.definir_positions(&ordre).unwrap();
    let items = m.lire().unwrap();
    for (id, rang) in &ordre {
        assert_eq!(items.iter().find(|i| i.id == *id).unwrap().position, *rang);
    }
}
