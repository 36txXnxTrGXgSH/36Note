//! Tests de l'import et de l'export du mode rapide (FR-048), sur le fil d'écriture.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use note36_core::echange::fusion::Strategie;
use note36_core::magasin::{Emplacement, Magasin};
use note36_core::operations::Operations;
use note36_core::trousseau::Trousseau;

use super::echanges::{
    CibleExport, IssueImport, MARKDOWN_EN_CLAIR, avertissement_markdown, exporter_vers, importer_depuis,
    resume_import,
};
use super::session::SessionRapide;

const MOT_DE_PASSE: &str = "cheval-agrafe-17";

struct Dossier(PathBuf);

impl Drop for Dossier {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Un dossier de test : les données dans `donnees/`, les fichiers échangés à côté.
fn magasin(nom: &str) -> (Dossier, Arc<Magasin>) {
    let chemin = std::env::temp_dir().join(format!("36note-test-echanges-{nom}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&chemin);
    std::fs::create_dir_all(chemin.join("donnees")).unwrap();
    let (m, _) = Magasin::ouvrir(Emplacement::dans(chemin.join("donnees"))).unwrap();
    (Dossier(chemin), Arc::new(m))
}

fn fichier(d: &Dossier, nom: &str, contenu: &[u8]) -> PathBuf {
    let chemin = d.0.join(nom);
    std::fs::write(&chemin, contenu).unwrap();
    chemin
}

fn titres(m: &Magasin) -> Vec<String> {
    let mut t: Vec<String> = m
        .lire()
        .unwrap()
        .iter()
        .filter(|i| i.est_note())
        .map(|i| i.title.clone())
        .collect();
    t.sort();
    t
}

fn rapide(m: &Magasin, t: &Trousseau, texte: &str) -> String {
    Operations::new(m, t).creer_note_rapide(texte).unwrap()
}

#[test]
fn exporter_en_markdown_et_refus_d_une_note_verrouillee() {
    let (d, m) = magasin("markdown");
    let t = Trousseau::nouveau();
    let id = rapide(&m, &t, "Liste du marché\npoireaux\ncarottes");
    let sortie = d.0.join("liste.md");
    let nom = exporter_vers(&m, &t, &CibleExport::NoteMarkdown { id: id.clone() }, &sortie).unwrap();
    assert_eq!(nom, "liste.md");
    let md = std::fs::read_to_string(&sortie).unwrap();
    assert!(md.starts_with("# Liste du marché\n"), "{md}");
    assert!(md.contains("poireaux") && md.contains("carottes"));

    Operations::new(&m, &t)
        .proteger(&id, MOT_DE_PASSE, false)
        .unwrap();
    let ferme = Trousseau::nouveau();
    let refus = exporter_vers(
        &m,
        &ferme,
        &CibleExport::NoteMarkdown { id },
        &d.0.join("secret.md"),
    )
    .unwrap_err();
    assert!(refus.contains("verrouillée"), "{refus}");
    assert!(!d.0.join("secret.md").exists(), "rien n'est écrit");
    // Dossier de sortie absent : échec signalé, jamais tu.
    let absent = d.0.join("absent").join("x.36note");
    assert!(exporter_vers(&m, &ferme, &CibleExport::DossierRapide, &absent).is_err());
}

/// Sauvegarde du dossier rapide relue ailleurs, puis réimportée : conflits, stratégie, résumé.
#[test]
fn sauvegarde_du_dossier_rapide_et_strategies() {
    let (d, m) = magasin("sauvegarde");
    let t = Trousseau::nouveau();
    rapide(&m, &t, "Courses\npain");
    rapide(&m, &t, "Rendez-vous\nmardi 10 h");
    let sortie = d.0.join("rapides.36note");
    exporter_vers(&m, &t, &CibleExport::DossierRapide, &sortie).unwrap();

    let (_d2, m2) = magasin("sauvegarde-ailleurs");
    let t2 = Trousseau::nouveau();
    let issue = importer_depuis(&m2, &t2, &sortie, None).unwrap();
    let IssueImport::Sauvegarde {
        ajoutes, conflits, ..
    } = issue.clone()
    else {
        panic!("{issue:?}");
    };
    assert!(ajoutes >= 2 && conflits == 0, "{issue:?}");
    assert!(resume_import(&issue).contains(&format!("{ajoutes} ajoutés")));
    assert!(titres(&m2).contains(&"Courses".to_owned()));

    // Même fichier une seconde fois : les deux notes existent déjà.
    let IssueImport::ChoixRequis {
        conflits,
        destination,
        ..
    } = importer_depuis(&m2, &t2, &sortie, None).unwrap()
    else {
        panic!("stratégie attendue");
    };
    assert_eq!(conflits, 2);
    assert!(destination.contains("accueil"), "{destination}");
    let avant = titres(&m2);
    let issue = importer_depuis(&m2, &t2, &sortie, Some(Strategie::GarderLesMiennes)).unwrap();
    assert_eq!(
        resume_import(&issue),
        "Importation terminée : 0 ajoutés, 0 remplacés, 2 ignorés, 2 conflits."
    );
    assert_eq!(titres(&m2), avant);
}

#[test]
fn importer_un_texte_cree_une_note_rapide() {
    let (d, m) = magasin("texte");
    let t = Trousseau::nouveau();
    let md = fichier(&d, "recette.md", "# Crêpes\n\n- farine\n- œufs\n".as_bytes());
    let IssueImport::Note { id } = importer_depuis(&m, &t, &md, None).unwrap() else {
        panic!("note attendue");
    };
    let dossier = Operations::new(&m, &t).dossier_rapide().unwrap();
    let item = m.lire().unwrap().iter().find(|i| i.id == id).cloned().unwrap();
    assert_eq!(item.title, "Crêpes");
    assert_eq!(item.parent_id.as_deref(), Some(dossier.as_str()));
    let txt = fichier(&d, "idées du jour.txt", b"\xEF\xBB\xBFappeler le garage\n");
    let IssueImport::Note { id } = importer_depuis(&m, &t, &txt, None).unwrap() else {
        panic!("note attendue");
    };
    let item = m.lire().unwrap().iter().find(|i| i.id == id).cloned().unwrap();
    assert_eq!(item.title, "idées du jour", "sans titre # : le nom du fichier");
}

#[test]
fn fichiers_refuses_avec_un_message_clair() {
    let (d, m) = magasin("refus");
    let t = Trousseau::nouveau();
    let essai = |chemin: &Path| importer_depuis(&m, &t, chemin, None).unwrap_err();
    assert_eq!(essai(&fichier(&d, "vide.md", b"")), "le fichier est vide");
    assert_eq!(
        essai(&fichier(&d, "blancs.txt", b"  \n\n ")),
        "le fichier est vide"
    );
    assert!(essai(&fichier(&d, "image.md", b"PNG\0\0\x01")).contains("binaire"));
    let gros = vec![b'a'; note36_core::echange::OCTETS_MAX_IMPORT + 1];
    assert_eq!(
        essai(&fichier(&d, "gros.txt", &gros)),
        "le fichier dépasse 16 Mio"
    );
    assert!(essai(&fichier(&d, "faux.36note", b"{ pas du json")).contains("illisible"));
    assert_eq!(titres(&m), Vec::<String>::new(), "rien n'est créé");
}

/// Dossier rapide protégé et fermé : refus de coffre (D-028) montré, rien n'entre en clair.
#[test]
fn refus_de_coffre_affiche() {
    let (d, m) = magasin("coffre");
    let t = Trousseau::nouveau();
    let id = rapide(&m, &t, "Note à partager\ncontenu");
    let sortie = d.0.join("une.36note");
    exporter_vers(&m, &t, &CibleExport::Note36 { id }, &sortie).unwrap();
    let dossier = Operations::new(&m, &t).dossier_rapide().unwrap();
    Operations::new(&m, &t)
        .proteger(&dossier, MOT_DE_PASSE, false)
        .unwrap();
    let ferme = Trousseau::nouveau();
    let refus = importer_depuis(&m, &ferme, &sortie, None).unwrap_err();
    assert!(refus.contains("déverrouillez"), "{refus}");
    let md = fichier(&d, "clair.md", b"Texte en clair\n");
    assert!(importer_depuis(&m, &ferme, &md, None).is_err());
    assert!(!titres(&m).contains(&"Texte en clair".to_owned()));
}

/// Par la session : export signalé, import en attente d'une stratégie, puis résumé.
#[test]
fn par_la_session_et_le_fil_d_ecriture() {
    let (d, m) = magasin("session");
    let mut s = SessionRapide::ouvrir(&m, || {}).unwrap();
    let t = Trousseau::nouveau();
    rapide(&m, &t, "Courses\npain");
    let sortie = d.0.join("rapides.36note");
    s.exporter(CibleExport::DossierRapide, sortie.clone());
    assert!(s.attendre_ecritures(&m, Duration::from_secs(10)));
    assert_eq!(s.erreur.as_deref(), Some("Exporté : rapides.36note"));
    s.importer(sortie.clone(), None);
    assert!(s.attendre_ecritures(&m, Duration::from_secs(10)));
    let (conflits, _, _) = s.echanges.import_en_attente().expect("stratégie demandée");
    assert!(conflits >= 1);
    s.importer(sortie, Some(Strategie::Remplacer));
    assert!(s.attendre_ecritures(&m, Duration::from_secs(10)));
    assert!(
        s.erreur
            .as_deref()
            .unwrap_or("")
            .starts_with("Importation terminée")
    );
    s.exporter(
        CibleExport::Note36 {
            id: "inexistante".into(),
        },
        d.0.join("x.36note"),
    );
    assert!(s.attendre_ecritures(&m, Duration::from_secs(10)));
    assert_eq!(
        s.erreur.as_deref(),
        Some("Exportation impossible : la note n’existe plus")
    );
}

/// FR-093 : exporter en Markdown une note protégée ouverte avertit que le fichier sera en clair.
#[test]
fn export_markdown_d_une_note_protegee_averti() {
    assert_eq!(avertissement_markdown(true, false), Some(MARKDOWN_EN_CLAIR));
    assert_eq!(
        avertissement_markdown(true, true),
        None,
        "verrouillée : export refusé"
    );
    assert_eq!(avertissement_markdown(false, false), None);
    assert!(MARKDOWN_EN_CLAIR.contains("en clair"));

    let (_d, m) = magasin("avertissement");
    let mut s = SessionRapide::ouvrir(&m, || {}).unwrap();
    let t = Trousseau::nouveau();
    let id = rapide(&m, &t, "Codes d'accès\n1234");
    s.rafraichir(&m);
    s.ouvrir_note(&m, &id);
    let theme = crate::theme::Prereglage::Sombre.theme(crate::mode::Mode::Rapide);
    let textes = |s: &mut SessionRapide| -> Vec<String> {
        let ctx = egui::Context::default();
        s.ouvrir_export();
        // Première image : mise en place de la fenêtre (invisible) ; la seconde la dessine.
        let _ = ctx.run(egui::RawInput::default(), |ctx| s.afficher_echanges(ctx, &theme));
        let sortie = ctx.run(egui::RawInput::default(), |ctx| s.afficher_echanges(ctx, &theme));
        sortie
            .shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::Text(t) => Some(t.galley.text().to_owned()),
                _ => None,
            })
            .collect()
    };
    assert!(
        !textes(&mut s).iter().any(|t| t == MARKDOWN_EN_CLAIR),
        "note en clair : rien"
    );
    // Même note vue comme protégée et ouverte (déverrouillée).
    if let Some(onglet) = s.onglets.actif_mut() {
        onglet.protege = true;
        onglet.contenu.verrouille = false;
    }
    assert!(
        textes(&mut s).iter().any(|t| t == MARKDOWN_EN_CLAIR),
        "avertissement affiché"
    );
}

/// Android nomme « .36note.json » une sauvegarde enregistrée dans un dossier : c'en est une quand
/// même, pas un texte à mettre dans une note.
#[test]
fn sauvegarde_reconnue_a_son_contenu() {
    let (d, m) = magasin("json");
    let t = Trousseau::nouveau();
    rapide(&m, &t, "Courses\nPain");
    let sortie = d.0.join("36Note-sauvegarde.36note.json");
    exporter_vers(&m, &t, &CibleExport::DossierRapide, &sortie).unwrap();

    let (_d2, m2) = magasin("json-relue");
    let t2 = Trousseau::nouveau();
    let issue = importer_depuis(&m2, &t2, &sortie, None).unwrap();
    assert!(matches!(issue, IssueImport::Sauvegarde { .. }), "{issue:?}");
    assert!(titres(&m2).contains(&"Courses".to_owned()));

    // Un JSON ordinaire reste un texte.
    let autre = fichier(&d, "reglages.json", b"{\"app\": \"Autre\"}");
    assert!(matches!(
        importer_depuis(&m2, &t2, &autre, None).unwrap(),
        IssueImport::Note { .. }
    ));
}
