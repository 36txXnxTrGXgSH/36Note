//! Tests de la fenêtre « Modifications par l'IA » (FR-047), de l'annulation par le fil
//! d'écriture et de la mention de la barre d'état.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Duration;

use note36_core::chiffrement::creer_verrou;
use note36_core::journal_ia::{Ecriture, ErreurJournal, JournalIa, Ligne};
use note36_core::magasin::{Emplacement, ErreurMagasin, Magasin, maintenant_ms};
use note36_core::modele::{Block, ChampsInconnus, Item, ItemType};
use note36_core::operations::Operations;
use note36_core::trousseau::Trousseau;

use super::ecrivain::{Demande, Reponse, executer};
use super::modifications_ia::{
    MODIFIEE_DEPUIS, ResumeLigne, il_y_a, mention_ia, ordre_annulation, raison_annulation, resumer,
};
use super::session::SessionRapide;

struct Dossier(std::path::PathBuf);

impl Drop for Dossier {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn magasin(nom: &str) -> (Dossier, Arc<Magasin>) {
    let chemin = std::env::temp_dir().join(format!("36note-test-modifs-ia-{nom}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&chemin);
    std::fs::create_dir_all(&chemin).unwrap();
    let (m, _) = Magasin::ouvrir(Emplacement::dans(&chemin)).unwrap();
    (Dossier(chemin), Arc::new(m))
}

fn item(m: &Magasin, id: &str) -> Item {
    m.lire().unwrap().iter().find(|i| i.id == id).cloned().unwrap()
}

/// Écriture d'une IA sur la note `id` (titre changé), journalisée comme le fait le connecteur.
fn ecriture_ia(m: &Magasin, id: &str, titre: &str) -> String {
    let avant = item(m, id);
    m.modifier(|base| {
        let i = base.iter_mut().find(|i| i.id == id).unwrap();
        i.title = titre.into();
        i.updated_at = maintenant_ms();
        Ok::<_, ErreurMagasin>(())
    })
    .unwrap();
    JournalIa::new(m)
        .noter(Ecriture {
            client: "Assistant inventé".into(),
            outil: "modifier_note".into(),
            cible: id.into(),
            resume: format!("titre changé en « {titre} »"),
            avant: Some(avant),
            apres: Some(item(m, id)),
            id_entree_corbeille: None,
        })
        .unwrap()
        .id
}

fn ligne(id: &str, horodatage: i64, avant: Option<Item>, apres: Option<Item>, annule: Option<&str>) -> Ligne {
    Ligne {
        id: id.into(),
        horodatage,
        client: "Assistant inventé".into(),
        outil: "modifier_note".into(),
        cible: "n1".into(),
        resume: "résumé".into(),
        avant,
        apres,
        id_entree_corbeille: None,
        annule: annule.map(str::to_owned),
        extra: ChampsInconnus::new(),
    }
}

fn note_texte(titre: &str, texte: &str) -> Item {
    Item {
        id: "n1".into(),
        title: titre.into(),
        blocks: vec![Block {
            text: texte.into(),
            ..Block::default()
        }],
        ..Item::default()
    }
}

/// Le détail ne montre jamais de contenu protégé : titre seulement, aucun extrait.
#[test]
fn resume_sans_contenu_protege() {
    let mut protegee = note_texte("Coffre", "");
    protegee.lock_owner_id = Some("dossier".into());
    protegee.encrypted = Some("charge-chiffree-inventee".into());
    let lignes = resumer(
        vec![
            ligne(
                "b",
                2,
                Some(note_texte("Avant", "texte en clair")),
                Some(protegee),
                None,
            ),
            ligne("a", 1, None, Some(note_texte("Libre", "un  texte\nlibre")), None),
        ],
        &BTreeSet::new(),
    );
    assert!(lignes[0].protege);
    assert_eq!(lignes[0].titre, "Coffre");
    assert_eq!(
        (
            lignes[0].extrait_avant.as_deref(),
            lignes[0].extrait_apres.as_deref()
        ),
        (None, None),
        "rien, même la version en clair d'avant"
    );
    assert!(!format!("{:?}", lignes[0]).contains("charge-chiffree"));
    assert!(!lignes[1].protege);
    assert_eq!(lignes[1].extrait_apres.as_deref(), Some("un  texte\nlibre"));
    assert_eq!(lignes[1].extrait_avant, None);
}

/// Écrite par l'IA en clair, puis protégée : la ligne d'avant ne montre plus rien, même si son
/// texte est encore au journal (note protégée sur le téléphone, puis synchronisée).
#[test]
fn note_protegee_apres_coup_sans_extrait() {
    let (_d, m) = magasin("protegee-apres");
    m.modifier(|base| {
        base.push(note_texte("Codes", "secret inventé"));
        Ok::<_, ErreurMagasin>(())
    })
    .unwrap();
    ecriture_ia(&m, "n1", "Codes de la maison");
    let montre = |m: &Magasin| super::modifications_ia::lire_journal(m).unwrap().remove(0);
    assert_eq!(montre(&m).extrait_apres.as_deref(), Some("secret inventé"));
    m.modifier(|base| {
        base[0].blocks.clear();
        base[0].encrypted = Some("charge-chiffree-inventee".into());
        base[0].lock_owner_id = Some("dossier".into());
        Ok::<_, ErreurMagasin>(())
    })
    .unwrap();
    let ligne = montre(&m);
    assert_eq!((ligne.extrait_avant, ligne.extrait_apres), (None, None));
    assert!(ligne.protege);
    assert_eq!(ligne.titre, "Codes de la maison");
}

#[test]
fn annulees_et_annulations_reperees() {
    let mut annulation = ligne("z", 3, None, None, Some("a"));
    annulation.client = note36_core::journal_ia::CLIENT_APPLICATION.into();
    annulation.outil = note36_core::journal_ia::OUTIL_ANNULER.into();
    let lignes = resumer(
        vec![
            annulation,
            ligne("b", 2, None, None, None),
            ligne("a", 1, None, None, None),
        ],
        &BTreeSet::new(),
    );
    assert!(lignes[0].annulation && lignes[0].par_application);
    assert!(!lignes[1].annulee);
    assert!(lignes[2].annulee);
    // Sélection : annulables seulement, de la plus récente à la plus ancienne.
    let selection: BTreeSet<String> = ["a", "b", "z"].map(str::to_owned).into();
    assert_eq!(ordre_annulation(&lignes, &selection), ["z", "b"]);
}

#[test]
fn raisons_des_refus() {
    let id = || "l".to_owned();
    assert_eq!(
        raison_annulation(&ErreurJournal::ModifieDepuis { id: id() }),
        MODIFIEE_DEPUIS
    );
    assert_eq!(
        MODIFIEE_DEPUIS,
        "Cette note a été modifiée depuis : annulation impossible sans perdre ces changements"
    );
    assert_eq!(
        raison_annulation(&ErreurJournal::DejaAnnulee { id: id() }),
        "Cette modification a déjà été annulée."
    );
    let ferme = ErreurJournal::Coffre(note36_core::coffres::ErreurCoffre::CoffreFerme {
        porteur: "p".into(),
        element: "e".into(),
    });
    assert!(raison_annulation(&ferme).contains("verrouillé"));
}

#[test]
fn il_y_a_et_mention() {
    let t = 1_700_000_000_000;
    assert_eq!(il_y_a(t, t + 30_000), "à l’instant");
    assert_eq!(il_y_a(t, t + 2 * 60_000 + 5), "il y a 2 min");
    assert_eq!(il_y_a(t, t + 3 * 3_600_000), "il y a 3 h");
    assert_eq!(il_y_a(t, t + 3 * 86_400_000), "le 14/11/2023");
    let mut l = resumer(vec![ligne("a", t, None, None, None)], &BTreeSet::new());
    let (texte, id) = mention_ia(&l, "n1", t, t + 120_000).unwrap();
    assert_eq!(
        (texte.as_str(), id.as_str()),
        ("modifiée par l’IA il y a 2 min", "a")
    );
    assert!(mention_ia(&l, "autre", t, t).is_none());
    assert!(
        mention_ia(&l, "n1", t + 60_000, t).is_none(),
        "écrite depuis par l'utilisateur"
    );
    l[0].annulee = true;
    assert!(mention_ia(&l, "n1", t, t).is_none());
}

/// Annuler une écriture de l'IA par le fil d'écriture ; une seconde fois : déjà annulée.
#[test]
fn annuler_par_le_fil_puis_deja_annulee() {
    let (_d, m) = magasin("annuler");
    let t = Trousseau::nouveau();
    let id = Operations::new(&m, &t)
        .creer_note_rapide("Titre d'origine")
        .unwrap();
    let l = ecriture_ia(&m, &id, "Titre de l'IA");
    let Reponse::AnnuleesIa { faites, arret } = executer(&m, &t, Demande::AnnulerIa { ids: vec![l.clone()] })
    else {
        panic!("réponse inattendue");
    };
    assert_eq!((faites, arret), (1, None));
    assert_eq!(item(&m, &id).title, "Titre d'origine");
    let Reponse::AnnuleesIa { faites, arret } = executer(&m, &t, Demande::AnnulerIa { ids: vec![l] }) else {
        panic!("réponse inattendue");
    };
    assert_eq!(faites, 0);
    assert_eq!(arret.as_deref(), Some("Cette modification a déjà été annulée."));
}

/// Sélection : de la plus récente à la plus ancienne, arrêt à la première impossible.
#[test]
fn annuler_la_selection_s_arrete_a_la_premiere_impossible() {
    let (_d, m) = magasin("selection");
    let t = Trousseau::nouveau();
    let ops = Operations::new(&m, &t);
    let a = ops.creer_note_rapide("A").unwrap();
    let b = ops.creer_note_rapide("B").unwrap();
    let la = ecriture_ia(&m, &a, "A par l'IA");
    std::thread::sleep(Duration::from_millis(5));
    let lb = ecriture_ia(&m, &b, "B par l'IA");
    std::thread::sleep(Duration::from_millis(5));
    let lc = ecriture_ia(&m, &a, "A encore");
    // L'utilisateur change B depuis : son annulation est impossible.
    m.modifier(|base| {
        base.iter_mut().find(|i| i.id == b).unwrap().title = "B à la main".into();
        Ok::<_, ErreurMagasin>(())
    })
    .unwrap();
    let lignes = super::modifications_ia::lire_journal(&m).unwrap();
    let selection: BTreeSet<String> = [la, lb, lc.clone()].into();
    let ordre = ordre_annulation(&lignes, &selection);
    assert_eq!(ordre[0], lc, "la plus récente d'abord");
    let Reponse::AnnuleesIa { faites, arret } = executer(&m, &t, Demande::AnnulerIa { ids: ordre }) else {
        panic!("réponse inattendue");
    };
    assert_eq!(faites, 1, "C annulée, arrêt sur B");
    assert_eq!(arret.as_deref(), Some(MODIFIEE_DEPUIS));
    assert_eq!(item(&m, &a).title, "A par l'IA", "A n'est pas allée plus loin");
    assert_eq!(item(&m, &b).title, "B à la main", "rien n'est perdu");
}

/// Note d'un coffre créée par l'IA : jamais d'extrait ; coffre fermé, l'annuler la range dans la
/// corbeille telle quelle (rien n'est déchiffré ni détruit), et l'annulation reste sans extrait.
#[test]
fn annulation_d_une_note_protegee_sans_contenu_en_clair() {
    let (_d, m) = magasin("coffre");
    let t = Trousseau::nouveau();
    let (verrou, cle) = creer_verrou("mot-de-passe-invente").unwrap();
    m.modifier(|base| {
        base.push(Item {
            id: "coffre".into(),
            title: "Coffre".into(),
            genre: ItemType::Folder,
            lock: Some(verrou),
            ..Item::default()
        });
        Ok::<_, ErreurMagasin>(())
    })
    .unwrap();
    t.ouvrir("coffre", cle);
    let id = Operations::new(&m, &t)
        .creer_note(Some("coffre"), "Secret", 0, Vec::new())
        .unwrap();
    // Création par l'IA, journalisée telle que stockée (chiffrée).
    let l = JournalIa::new(&m)
        .noter(Ecriture {
            client: "Assistant inventé".into(),
            outil: "creer_note".into(),
            cible: id.clone(),
            resume: "note créée".into(),
            avant: None,
            apres: Some(item(&m, &id)),
            id_entree_corbeille: None,
        })
        .unwrap()
        .id;
    let resume = super::modifications_ia::lire_journal(&m).unwrap();
    assert!(resume[0].protege && resume[0].extrait_apres.is_none());
    t.tout_fermer();
    let Reponse::AnnuleesIa { faites, arret } = executer(&m, &t, Demande::AnnulerIa { ids: vec![l] }) else {
        panic!("réponse inattendue");
    };
    assert_eq!((faites, arret), (1, None));
    assert!(
        m.lire().unwrap().iter().all(|i| i.id != id),
        "rangée dans la corbeille"
    );
    let resume = super::modifications_ia::lire_journal(&m).unwrap();
    assert!(resume[0].annulation && resume[0].protege);
    assert!(
        resume
            .iter()
            .all(|l| l.extrait_avant.is_none() && l.extrait_apres.is_none())
    );
}

/// La session lit le journal en direct : mention dans la barre d'état pour la note active,
/// annulation depuis la fenêtre, note rouverte relue.
#[test]
fn session_mention_annulation_et_relecture() {
    let (_d, m) = magasin("session");
    let mut s = SessionRapide::ouvrir(&m, || {}).unwrap();
    let id = s.onglets.id_actif().unwrap().to_owned();
    s.attendre_journal_ia();
    assert!(s.mention_ia(maintenant_ms()).is_none());
    let l = ecriture_ia(&m, &id, "Changée par l'IA");
    s.rafraichir(&m);
    // La veille du journal relance la lecture.
    let debut = std::time::Instant::now();
    while s.journal_ia.is_empty() {
        assert!(debut.elapsed() < Duration::from_secs(3), "journal non relu");
        std::thread::sleep(Duration::from_millis(20));
        s.enregistrer_notes_si_du(&m, std::time::Instant::now(), None);
    }
    let (texte, ligne) = s.mention_ia(maintenant_ms()).unwrap();
    assert_eq!(ligne, l);
    assert!(texte.starts_with("modifiée par l’IA"));
    assert_eq!(s.infos_barre_etat(std::time::Instant::now()).ia, Some(texte));
    s.ouvrir_modifications_ia(Some(ligne.clone()));
    assert!(s.modifications_ia.filtre_note, "clic dans la barre : filtre posé");
    s.annuler_ia(vec![ligne]);
    assert!(s.attendre_ecritures(&m, Duration::from_secs(10)));
    s.attendre_journal_ia();
    assert_eq!(
        s.modifications_ia.message.as_deref(),
        Some("1 modification annulée.")
    );
    assert!(s.modifications_ia.erreur.is_none());
    assert_eq!(
        s.onglets.actif().unwrap().contenu.titre(""),
        "",
        "note relue : titre d'origine (vide)"
    );
    assert!(
        s.mention_ia(maintenant_ms()).is_none(),
        "la dernière ligne est l'annulation"
    );
    assert!(s.journal_ia.iter().all(|l: &ResumeLigne| l.cible == id));
}
