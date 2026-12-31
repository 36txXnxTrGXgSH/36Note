use egui::{Rect, pos2, vec2};
use note36_core::corbeille::Origine;
use note36_core::magasin::{Emplacement, Magasin};
use note36_core::operations::Operations;
use note36_core::rapide::blocs_depuis_texte;
use note36_core::trousseau::Trousseau;

use super::barre::{LARGEUR, LARGEUR_MIN, SANS_TITRE, date_courte, largeur_onglets, libelle};
use std::sync::Arc;
use std::time::{Duration, Instant};

use super::session::{self, SessionRapide};
use super::*;

fn trois() -> Onglets<u32> {
    let mut o = Onglets::default();
    for (n, id) in ["a", "b", "c"].into_iter().enumerate() {
        o.ouvrir(id, id, false, || n as u32);
    }
    o
}

#[test]
fn ouvrir_apres_l_actif_et_activer() {
    let mut o = trois();
    assert_eq!(o.ids(), ["a", "b", "c"]);
    assert_eq!(o.id_actif(), Some("c"));
    o.activer(0);
    o.ouvrir("d", "d", false, || 9);
    assert_eq!(o.ids(), ["a", "d", "b", "c"], "juste après l'actif");
    assert_eq!(o.id_actif(), Some("d"));
    // Déjà ouverte : activée, pas de doublon, contenu gardé.
    let i = o.ouvrir("b", "b", false, || panic!("pas de nouveau contenu"));
    assert_eq!((i, o.len()), (2, 4));
    assert_eq!(o.id_actif(), Some("b"));
}

#[test]
fn fermer_choisit_le_voisin() {
    let mut o = trois();
    o.activer(1);
    assert_eq!(o.fermer(1).map(|f| f.id), Some("b".into()));
    assert_eq!(o.id_actif(), Some("c"), "voisin de droite");
    assert!(o.fermer(1).is_some());
    assert_eq!(o.id_actif(), Some("a"), "sinon de gauche");
    // Fermer un autre onglet garde l'actif.
    let mut o = trois();
    o.activer(2);
    o.fermer(0);
    assert_eq!(o.id_actif(), Some("c"));
    o.fermer(0);
    o.fermer(0);
    assert!(o.is_empty());
    assert_eq!(o.id_actif(), None);
    assert!(o.fermer(5).is_none());
}

#[test]
fn suivant_precedent_en_boucle() {
    let mut o = trois();
    o.suivant();
    assert_eq!(o.id_actif(), Some("a"));
    o.precedent();
    o.precedent();
    assert_eq!(o.id_actif(), Some("b"));
}

#[test]
fn glisser_deposer_garde_l_actif() {
    let mut o = trois();
    o.activer(0);
    o.deplacer(0, 2);
    assert_eq!(o.ids(), ["b", "c", "a"]);
    assert_eq!(o.id_actif(), Some("a"));
    o.deplacer(2, 0);
    assert_eq!(o.ids(), ["a", "b", "c"]);
    o.deplacer(1, 99);
    assert_eq!(o.ids(), ["a", "c", "b"]);
}

#[test]
fn accorder_ferme_les_disparues_et_suit_les_titres() {
    let mut o = trois();
    let fermes = o.accorder(|id| (id != "b").then(|| (format!("titre {id}"), id == "c")));
    assert_eq!(fermes.iter().map(|f| f.id.as_str()).collect::<Vec<_>>(), ["b"]);
    assert_eq!(o.ids(), ["a", "c"]);
    assert_eq!(o.tous()[1].titre, "titre c");
    assert!(o.tous()[1].protege);
}

#[test]
fn largeurs_puis_defilement() {
    assert_eq!(largeur_onglets(3, 1000.0), (LARGEUR, false));
    let (l, defile) = largeur_onglets(10, 1000.0);
    assert!(!defile && (LARGEUR_MIN..LARGEUR).contains(&l), "{l}");
    assert_eq!(largeur_onglets(20, 1000.0), (LARGEUR_MIN, true));
}

#[test]
fn libelles() {
    assert_eq!(libelle("Courses", false), ("Courses".into(), false));
    assert_eq!(libelle("  ", false), (SANS_TITRE.into(), true));
    assert_eq!(libelle("Code", true), ("🔒 Code".into(), false));
    assert_eq!(date_courte(0), "01/01/1970");
    assert_eq!(date_courte(1_765_000_000_000), "06/12/2025");
}

// --- Session sur un vrai magasin (dossier temporaire) ---

struct Dossier(std::path::PathBuf);

impl Drop for Dossier {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn magasin(nom: &str) -> (Dossier, Arc<Magasin>) {
    let (d, m) = magasin_brut(nom);
    (d, Arc::new(m))
}

fn magasin_brut(nom: &str) -> (Dossier, Magasin) {
    let chemin = std::env::temp_dir().join(format!("36note-test-onglets-{nom}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&chemin);
    std::fs::create_dir_all(&chemin).unwrap();
    let (m, _) = Magasin::ouvrir(Emplacement::dans(&chemin)).unwrap();
    (Dossier(chemin), m)
}

#[test]
fn fermer_un_onglet_ne_supprime_jamais_la_note() {
    let (_d, m) = magasin("fermer");
    // Tout premier lancement : une note vide est créée et ouverte (FR-031).
    let mut s = lancer(&m);
    s.nouvelle_note();
    attendre(&mut s, &m);
    s.nouvelle_note();
    attendre(&mut s, &m);
    assert_eq!(s.onglets.len(), 3);
    let ids = s.onglets.ids();
    s.fermer(0);
    s.fermer(0);
    s.fermer(0);
    assert!(s.onglets.is_empty());
    let base = m.lire().unwrap();
    for id in &ids {
        assert!(base.iter().any(|i| &i.id == id), "note {id} gardée");
    }
    s.rafraichir(&m);
    assert_eq!(s.liste.len(), 3, "toujours listées");
}

#[test]
fn nouvelle_note_dans_le_dossier_rapide_au_premier_plan() {
    let (_d, m) = magasin("nouvelle");
    let mut s = lancer(&m);
    s.nouvelle_note();
    attendre(&mut s, &m);
    let id = s.onglets.id_actif().unwrap().to_owned();
    let note = m.lire().unwrap().iter().find(|i| i.id == id).unwrap().clone();
    assert_eq!(note.parent_id.as_deref(), Some(s.dossier.as_str()));
    assert_eq!(note.title, "");
}

#[test]
fn supprimee_ou_renommee_ailleurs() {
    let (d, m) = magasin("ailleurs");
    let trousseau = Trousseau::nouveau();
    let ops = Operations::new(&m, &trousseau);
    let a = ops.creer_note_rapide("Première").unwrap();
    let b = ops.creer_note_rapide("Seconde").unwrap();
    let mut s = lancer(&m);
    assert!(
        s.onglets.is_empty(),
        "des notes existent : aucune n'est créée d'office"
    );
    s.ouvrir_note(&m, &a);
    s.ouvrir_note(&m, &b);
    // Une autre fenêtre (autre magasin, même dossier) supprime l'une et réécrit l'autre.
    let (autre, _) = Magasin::ouvrir(Emplacement::dans(&d.0)).unwrap();
    let ops_autre = Operations::new(&autre, &trousseau);
    ops_autre.supprimer(&a, Origine::Synchro).unwrap();
    ops_autre
        .ecrire_note_rapide(&b, blocs_depuis_texte("Seconde, revue\nsuite"))
        .unwrap();
    s.rafraichir(&m);
    assert_eq!(s.onglets.ids(), std::slice::from_ref(&b));
    let onglet = s.onglets.actif().unwrap();
    assert_eq!(onglet.titre, "Seconde, revue");
    assert_eq!(
        onglet.contenu.redaction.edition.doc.nb_lignes(),
        2,
        "contenu relu"
    );
}

#[test]
fn liste_des_notes_rapides_et_recherche() {
    let (_d, m) = magasin("liste");
    let trousseau = Trousseau::nouveau();
    let ops = Operations::new(&m, &trousseau);
    ops.creer_note_rapide("Liste de courses\nlait").unwrap();
    ops.creer_note_rapide("Rendez-vous dentiste").unwrap();
    ops.creer_note(None, "Hors du dossier rapide : courses", 0, Vec::new())
        .unwrap();
    let mut s = lancer(&m);
    assert_eq!(s.liste.len(), 2);
    assert_eq!(s.liste[0].titre, "Rendez-vous dentiste", "plus récente d'abord");
    s.barre.recherche = "COURSES".into();
    s.rafraichir(&m);
    let trouves = s.barre.resultats.clone().unwrap();
    assert_eq!(trouves.len(), 1, "limitée au dossier rapide");
    assert_eq!(
        s.liste.iter().find(|n| n.id == trouves[0]).unwrap().titre,
        "Liste de courses"
    );
}

#[test]
fn point_d_enregistrement() {
    assert!(!EtatEnregistrement::Enregistre.point());
    assert!(EtatEnregistrement::EnAttente.point());
    assert!(EtatEnregistrement::EnCours.point());
}

// --- FR-031 : onglets restaurés ---

/// Borne d'attente d'un résultat certain dont l'instant dépend de la charge de la machine
/// (FR-103) : un échec n'arrive qu'en cas de vrai blocage, jamais parce que la machine est lente.
const PATIENCE: Duration = Duration::from_secs(60);

/// Ouvre la session. Sous forte charge, le fil qui attend le verrou peut ne pas tourner dans
/// l'attente du magasin (50 ms pour certains tests) : `Occupe` même verrou libre, à l'ouverture
/// ou à la création de la première note (alors rangée dans `erreur`, sans onglet). Réessai,
/// borné largement (FR-103).
fn lancer(m: &Arc<Magasin>) -> SessionRapide {
    let debut = Instant::now();
    loop {
        match SessionRapide::ouvrir(m, || {}) {
            Ok(session) if session.onglets.is_empty() && session.erreur.is_some() => {
                assert!(
                    debut.elapsed() < PATIENCE,
                    "première note jamais créée : {:?}",
                    session.erreur
                );
            }
            Ok(session) => return session,
            Err(note36_core::operations::ErreurOperation::Magasin(
                note36_core::magasin::ErreurMagasin::Occupe { .. },
            )) if debut.elapsed() < PATIENCE => {}
            Err(erreur) => panic!("ouverture de la session impossible : {erreur}"),
        }
    }
}

/// Attend les réponses du fil d'écriture (FR-105) et les applique.
fn attendre(s: &mut SessionRapide, m: &Magasin) {
    assert!(
        s.attendre_ecritures(m, Duration::from_secs(10)),
        "écritures sans réponse"
    );
}

#[test]
fn onglets_rouverts_dans_l_ordre_ids_disparus_ignores() {
    let (_d, m) = magasin("restaures");
    let trousseau = Trousseau::nouveau();
    let ops = Operations::new(&m, &trousseau);
    let a = ops.creer_note_rapide("A").unwrap();
    let b = ops.creer_note_rapide("B").unwrap();
    let c = ops.creer_note_rapide("C").unwrap();
    {
        let mut s = lancer(&m);
        for id in [&c, &a, &b] {
            s.ouvrir_note(&m, id);
        }
        s.onglets.activer(1);
        assert!(s.enregistrer_maintenant());
        attendre(&mut s, &m);
    }
    ops.supprimer(&c, Origine::Application).unwrap();
    let s = lancer(&m);
    assert_eq!(
        s.onglets.ids(),
        [a.clone(), b.clone()],
        "même ordre, id disparu ignoré"
    );
    assert_eq!(s.onglets.id_actif(), Some(a.as_str()), "l'actif au premier plan");
    let config = m
        .lire_fichier::<note36_core::donnees_pc::Config>()
        .unwrap()
        .valeur;
    assert_eq!(
        config.onglets_ouverts.len(),
        3,
        "rien n'est réécrit sans changement"
    );
}

#[test]
fn premier_lancement_une_seule_note_puis_aucune() {
    let (_d, m) = magasin("premier");
    let mut s = lancer(&m);
    assert_eq!(s.onglets.len(), 1);
    assert_eq!(s.liste.len(), 1);
    let id = s.onglets.id_actif().unwrap().to_owned();
    s.fermer(0);
    s.enregistrer_maintenant();
    attendre(&mut s, &m);
    let s = lancer(&m);
    assert!(s.onglets.is_empty(), "aux lancements suivants, rien n'est créé");
    assert_eq!(s.liste.len(), 1);
    assert_eq!(s.liste[0].id, id);
}

#[test]
fn ecriture_au_plus_une_seconde_apres_le_changement() {
    let (_d, m) = magasin("delai");
    let mut s = lancer(&m);
    let t0 = Instant::now();
    s.enregistrer_maintenant();
    attendre(&mut s, &m);
    assert!(!s.enregistrer_si_du(t0, None), "rien n'a changé");
    s.nouvelle_note();
    attendre(&mut s, &m);
    assert!(!s.enregistrer_si_du(t0, None), "pas tout de suite");
    assert!(!s.enregistrer_si_du(t0 + Duration::from_millis(100), None));
    assert!(s.enregistrer_si_du(t0 + session::DELAI_ENREGISTREMENT, None));
    attendre(&mut s, &m);
    assert!(session::DELAI_ENREGISTREMENT <= Duration::from_secs(1));
    let config = m
        .lire_fichier::<note36_core::donnees_pc::Config>()
        .unwrap()
        .valeur;
    assert_eq!(config.onglets_ouverts, s.onglets.ids());
    assert_eq!(config.onglet_actif.as_deref(), s.onglets.id_actif());
}

#[test]
fn curseur_garde_par_onglet() {
    let (_d, m) = magasin("curseur");
    let trousseau = Trousseau::nouveau();
    let ops = Operations::new(&m, &trousseau);
    let a = ops.creer_note_rapide("Une ligne assez longue").unwrap();
    let b = ops.creer_note_rapide("Autre").unwrap();
    let mut s = lancer(&m);
    s.ouvrir_note(&m, &a);
    let position = note36_core::lignes::Position::new(0, 7);
    s.onglets
        .actif_mut()
        .unwrap()
        .contenu
        .redaction
        .edition
        .aller(position, false);
    s.ouvrir_note(&m, &b);
    s.onglets.activer(s.onglets.position(&a).unwrap());
    assert_eq!(
        s.onglets.actif().unwrap().contenu.redaction.edition.curseur,
        position
    );
}

// --- FR-028 corrigée (D-001 / D-029) : la première ligne affichée est le titre ---

#[test]
fn titre_puis_corps_sans_doublon() {
    let (_d, m) = magasin("titre-corps");
    let trousseau = Trousseau::nouveau();
    let ops = Operations::new(&m, &trousseau);
    let dossier = ops.dossier_rapide().unwrap();
    // Note écrite par le téléphone : titre et corps séparés.
    let tel = ops
        .creer_note(Some(&dossier), "Recette", 0, blocs_depuis_texte("farine\nœufs"))
        .unwrap();
    // Note ancienne ou venue d'ailleurs : titre vide.
    let sans = m
        .modifier(|base| {
            let item = note36_core::modele::Item {
                parent_id: Some(dossier.clone()),
                blocks: blocs_depuis_texte("Première ligne du corps"),
                ..Default::default()
            };
            let id = item.id.clone();
            base.push(item);
            Ok::<_, note36_core::magasin::ErreurMagasin>(id)
        })
        .unwrap();
    let mut s = lancer(&m);
    s.ouvrir_note(&m, &tel);
    let contenu = &s.onglets.actif().unwrap().contenu;
    let doc = &contenu.redaction.edition.doc;
    let lignes: Vec<&str> = (0..doc.nb_lignes()).map(|n| doc.texte(n).unwrap().0).collect();
    assert_eq!(lignes, ["Recette", "farine", "œufs"]);
    assert_eq!(contenu.titre(""), "Recette");

    s.ouvrir_note(&m, &sans);
    let contenu = &s.onglets.actif().unwrap().contenu;
    assert_eq!(
        contenu.redaction.edition.doc.texte(0).unwrap().0,
        "",
        "ligne de titre vide"
    );
    assert_eq!(contenu.titre(""), "Première ligne du corps", "libellé de repli");
    let resume = s.liste.iter().find(|n| n.id == sans).unwrap();
    assert_eq!(resume.titre, "Première ligne du corps");
    assert_eq!(
        m.lire().unwrap().iter().find(|i| i.id == sans).unwrap().title,
        "",
        "rien n'est réécrit"
    );
}

// --- FR-039 : enregistrement automatique et changements faits ailleurs ---

use super::enregistrement::{DELAI_FRAPPE, DELAI_NOUVEL_ESSAI};

/// Tape `texte` à la fin de la note active.
fn taper(s: &mut SessionRapide, texte: &str) {
    let edition = &mut s.onglets.actif_mut().unwrap().contenu.redaction.edition;
    edition.fin(false, true);
    edition.inserer(texte);
}

fn note_sur_disque(m: &Magasin, id: &str) -> note36_core::modele::Item {
    m.lire().unwrap().iter().find(|i| i.id == id).unwrap().clone()
}

fn lignes_actives(s: &SessionRapide) -> Vec<String> {
    let doc = &s.onglets.actif().unwrap().contenu.redaction.edition.doc;
    (0..doc.nb_lignes())
        .map(|n| doc.texte(n).unwrap().0.to_owned())
        .collect()
}

#[test]
fn ecrit_400_ms_apres_la_derniere_frappe_point_pendant_l_attente() {
    let (_d, m) = magasin("auto");
    let mut s = lancer(&m);
    let id = s.onglets.id_actif().unwrap().to_owned();
    let t0 = Instant::now();
    taper(&mut s, "Courses");
    s.enregistrer_notes_si_du(&m, t0, None);
    assert_eq!(
        s.etat_enregistrement(&id),
        EtatEnregistrement::EnAttente,
        "point pendant l'attente"
    );
    s.enregistrer_notes_si_du(&m, t0 + DELAI_FRAPPE / 2, None);
    attendre(&mut s, &m);
    assert_eq!(note_sur_disque(&m, &id).title, "", "pas avant 400 ms");
    // Nouvelle frappe : le délai repart.
    taper(&mut s, " du samedi");
    s.enregistrer_notes_si_du(&m, t0 + DELAI_FRAPPE / 2, None);
    s.enregistrer_notes_si_du(&m, t0 + DELAI_FRAPPE, None);
    attendre(&mut s, &m);
    assert_eq!(note_sur_disque(&m, &id).title, "");
    s.enregistrer_notes_si_du(&m, t0 + DELAI_FRAPPE / 2 + DELAI_FRAPPE, None);
    assert_eq!(
        s.etat_enregistrement(&id),
        EtatEnregistrement::EnCours,
        "écriture partie au fil d'écriture"
    );
    attendre(&mut s, &m);
    let note = note_sur_disque(&m, &id);
    assert_eq!(note.title, "Courses du samedi");
    assert!(note.blocks.is_empty(), "le titre n'est pas répété (D-001)");
    assert_eq!(s.etat_enregistrement(&id), EtatEnregistrement::Enregistre);
    // Notre propre écriture vue par la veille : rien n'est relu, le curseur ne bouge pas.
    let curseur = s.onglets.actif().unwrap().contenu.redaction.edition.curseur;
    s.rafraichir(&m);
    assert_eq!(
        s.onglets.actif().unwrap().contenu.redaction.edition.curseur,
        curseur
    );
}

#[test]
fn fermeture_avant_400_ms_le_texte_est_sur_le_disque() {
    let (_d, m) = magasin("fermeture");
    let mut s = lancer(&m);
    let id = s.onglets.id_actif().unwrap().to_owned();
    taper(&mut s, "Vite\nécrit");
    s.enregistrer_notes_si_du(&m, Instant::now(), None);
    s.fermer(0);
    attendre(&mut s, &m);
    assert!(s.onglets.is_empty());
    let note = note_sur_disque(&m, &id);
    assert_eq!(note.title, "Vite");
    assert_eq!(note.blocks[0].text, "écrit");
    // Bascule de mode, Ctrl+Q, croix : `tout_enregistrer`.
    s.ouvrir_note(&m, &id);
    taper(&mut s, " encore");
    assert!(!s.tout_enregistrer(), "écriture partie, pas encore faite");
    attendre(&mut s, &m);
    assert!(!s.en_attente());
    assert_eq!(note_sur_disque(&m, &id).blocks[0].text, "écrit encore");
}

#[test]
fn echec_d_ecriture_garde_le_texte_et_reessaie() {
    let (d, m) = magasin_brut("echec");
    let m = Arc::new(m.avec_attente_verrou(Duration::from_millis(50)));
    let mut s = lancer(&m);
    let id = s.onglets.id_actif().unwrap().to_owned();
    taper(&mut s, "Important");
    // Un autre processus tient le verrou du magasin.
    let (autre, _) = Magasin::ouvrir(Emplacement::dans(&d.0)).unwrap();
    let garde = autre.verrouiller().unwrap();
    let t0 = Instant::now();
    s.enregistrer_notes_si_du(&m, t0, None);
    s.enregistrer_notes_si_du(&m, t0 + DELAI_FRAPPE, None);
    attendre(&mut s, &m);
    assert!(s.echec_ecriture.is_some(), "bandeau rouge");
    assert_eq!(
        s.etat_enregistrement(&id),
        EtatEnregistrement::EnAttente,
        "point maintenu"
    );
    assert_eq!(lignes_actives(&s), ["Important"], "texte gardé en mémoire");
    // Revue de FR-039, scénario 1 : la fenêtre ne se ferme pas, elle demande tout de suite.
    assert!(!s.tout_enregistrer());
    attendre(&mut s, &m);
    assert!(s.en_attente() && s.bloquee());
    assert_eq!(
        crate::fermeture::decider(s.en_attente(), s.bloquee(), Duration::ZERO),
        crate::fermeture::Decision::Demander
    );
    assert_eq!(
        s.non_ecrites(),
        ["Important — écriture impossible pour l’instant"]
    );
    drop(garde);
    // Pas de nouvel essai avant 5 s.
    s.enregistrer_notes_si_du(&m, t0 + DELAI_FRAPPE + Duration::from_secs(1), None);
    attendre(&mut s, &m);
    assert_eq!(note_sur_disque(&m, &id).title, "");
    s.enregistrer_notes_si_du(&m, Instant::now() + DELAI_NOUVEL_ESSAI, None);
    attendre(&mut s, &m);
    // « Réessayer » : les onglets de `config.json`, en échec eux aussi, repartent. Sous forte
    // charge, l'attente de 50 ms de ce magasin peut expirer même verrou libre : on réessaie
    // comme l'utilisateur, jusqu'à ce que tout soit écrit (borné largement, FR-103).
    let debut = Instant::now();
    loop {
        s.tout_enregistrer();
        attendre(&mut s, &m);
        if !s.en_attente() {
            break;
        }
        assert!(
            debut.elapsed() < PATIENCE,
            "jamais écrit une fois le verrou rendu"
        );
    }
    assert_eq!(note_sur_disque(&m, &id).title, "Important");
    assert!(s.echec_ecriture.is_none());
}

#[test]
fn modifiee_ailleurs_sans_attente_relue_curseur_garde() {
    let (d, m) = magasin("relue");
    let trousseau = Trousseau::nouveau();
    let id = Operations::new(&m, &trousseau)
        .creer_note_rapide("Liste\nun\ndeux")
        .unwrap();
    let mut s = lancer(&m);
    s.ouvrir_note(&m, &id);
    let position = note36_core::lignes::Position::new(1, 1);
    s.onglets
        .actif_mut()
        .unwrap()
        .contenu
        .redaction
        .edition
        .aller(position, false);
    // Le connecteur MCP (autre processus) ajoute un paragraphe : `ajouter_a_la_note`.
    let (autre, _) = Magasin::ouvrir(Emplacement::dans(&d.0)).unwrap();
    let veille = crate::veille::Veille::lancer(m.emplacement().donnees(), || {});
    Operations::new(&autre, &trousseau)
        .ajouter_blocs(&id, blocs_depuis_texte("trois"), false)
        .unwrap();
    // L'écriture de l'autre processus est faite : on attend que la veille la voie. La latence
    // (≤ 1 s) est prouvée par les tests de la veille et de la surveillance (FR-009) ; ici, seule
    // compte la relecture, curseur gardé — sans borne courte, faussée par une machine chargée.
    let ecrit = Instant::now();
    while !veille.a_change() {
        assert!(ecrit.elapsed() < PATIENCE, "changement jamais vu");
        std::thread::sleep(Duration::from_millis(20));
    }
    s.rafraichir(&m);
    assert_eq!(lignes_actives(&s), ["Liste", "un", "deux", "trois"]);
    assert_eq!(
        s.onglets.actif().unwrap().contenu.redaction.edition.curseur,
        position
    );
}

/// Des lignes ajoutées ailleurs au-dessus du curseur : la frappe continue sur sa ligne.
#[test]
fn modifiee_ailleurs_la_frappe_reste_sur_sa_ligne() {
    let (_d, m) = magasin("relue-au-dessus");
    let trousseau = Trousseau::nouveau();
    let ops = Operations::new(&m, &trousseau);
    let id = ops.creer_note_rapide("Liste\nun\ndeux\ntrois").unwrap();
    let mut s = lancer(&m);
    s.ouvrir_note(&m, &id);
    let edition = |s: &mut SessionRapide, f: &dyn Fn(&mut crate::redaction::Edition)| {
        f(&mut s.onglets.actif_mut().unwrap().contenu.redaction.edition);
    };
    edition(&mut s, &|e| {
        e.aller(note36_core::lignes::Position::new(2, 4), false)
    });
    let mut blocs = note_sur_disque(&m, &id).blocks;
    blocs.splice(0..0, blocs_depuis_texte("moins un\nzéro"));
    ops.ecrire_blocs(&id, blocs).unwrap();
    s.rafraichir(&m);
    edition(&mut s, &|e| e.inserer(" bis"));
    assert_eq!(
        lignes_actives(&s),
        ["Liste", "moins un", "zéro", "un", "deux bis", "trois"]
    );
}

#[test]
fn modifiee_ailleurs_avec_attente_fusion_ou_bandeau() {
    let (d, m) = magasin("conflit");
    let trousseau = Trousseau::nouveau();
    let id = Operations::new(&m, &trousseau)
        .creer_note_rapide("RDV\nmardi")
        .unwrap();
    let mut s = lancer(&m);
    s.ouvrir_note(&m, &id);
    let (autre, _) = Magasin::ouvrir(Emplacement::dans(&d.0)).unwrap();
    let ops_autre = Operations::new(&autre, &trousseau);
    // 1. Changements qui ne se chevauchent pas : fusion, rien n'est perdu.
    ops_autre
        .ajouter_blocs(&id, blocs_depuis_texte("apporter le dossier"), false)
        .unwrap();
    s.onglets
        .actif_mut()
        .unwrap()
        .contenu
        .redaction
        .edition
        .aller(note36_core::lignes::Position::new(0, 3), false);
    s.onglets
        .actif_mut()
        .unwrap()
        .contenu
        .redaction
        .edition
        .inserer(" médecin");
    s.rafraichir(&m);
    assert_eq!(
        lignes_actives(&s),
        ["RDV médecin", "mardi"],
        "texte local jamais écrasé par la relecture"
    );
    s.tout_enregistrer();
    attendre(&mut s, &m);
    assert_eq!(
        lignes_actives(&s),
        ["RDV médecin", "mardi", "apporter le dossier"]
    );
    let note = note_sur_disque(&m, &id);
    assert_eq!(note.title, "RDV médecin");
    assert_eq!(note.blocks.len(), 2);

    // 2. Même ligne changée des deux côtés : rien n'est écrit, bandeau.
    let mut ailleurs = note.blocks.clone();
    ailleurs[0].text = "mercredi".into();
    ops_autre.ecrire_blocs(&id, ailleurs).unwrap();
    s.onglets
        .actif_mut()
        .unwrap()
        .contenu
        .redaction
        .edition
        .aller(note36_core::lignes::Position::new(1, 5), false);
    s.onglets
        .actif_mut()
        .unwrap()
        .contenu
        .redaction
        .edition
        .inserer(" 10 h");
    s.rafraichir(&m);
    s.tout_enregistrer();
    attendre(&mut s, &m);
    assert!(!s.tout_enregistrer(), "le conflit reste en attente");
    assert!(s.onglets.actif().unwrap().contenu.conflit.is_some());
    // Revue de FR-039, scénario 2 : la fenêtre ne se ferme pas, elle demande tout de suite.
    assert!(s.en_attente() && s.bloquee());
    assert_eq!(
        crate::fermeture::decider(s.en_attente(), s.bloquee(), Duration::ZERO),
        crate::fermeture::Decision::Demander
    );
    assert_eq!(
        note_sur_disque(&m, &id).blocks[0].text,
        "mercredi",
        "rien n'est écrasé sans choix"
    );
    assert_eq!(lignes_actives(&s)[1], "mardi 10 h");
    // La fermeture de l'onglet ne perd rien : l'onglet reste ouvert.
    s.fermer(0);
    assert_eq!(s.onglets.len(), 1);
    // Une version encore plus récente arrive : « Garder la mienne » la montre au lieu de
    // l'écraser.
    let mut plus_recent = note_sur_disque(&m, &id).blocks.clone();
    plus_recent[0].text = "vendredi".into();
    ops_autre.ecrire_blocs(&id, plus_recent).unwrap();
    assert!(s.envoyer_onglet(0, true));
    attendre(&mut s, &m);
    let montree = s.onglets.actif().unwrap().contenu.conflit.clone().unwrap();
    assert_eq!(montree.corps[0].text, "vendredi");
    assert_eq!(note_sur_disque(&m, &id).blocks[0].text, "vendredi");
    // « Garder la mienne » sur la version montrée.
    assert!(s.envoyer_onglet(0, true));
    attendre(&mut s, &m);
    assert!(s.onglets.actif().unwrap().contenu.conflit.is_none());
    assert!(!s.en_attente());
    assert_eq!(note_sur_disque(&m, &id).blocks[0].text, "mardi 10 h");

    // 3. Autre conflit, « Recharger » : la version d'ailleurs remplace le texte local.
    let mut ailleurs = note_sur_disque(&m, &id).blocks.clone();
    ailleurs[0].text = "jeudi".into();
    ops_autre.ecrire_blocs(&id, ailleurs).unwrap();
    taper(&mut s, " !");
    s.onglets
        .actif_mut()
        .unwrap()
        .contenu
        .redaction
        .edition
        .aller(note36_core::lignes::Position::new(1, 0), false);
    s.onglets
        .actif_mut()
        .unwrap()
        .contenu
        .redaction
        .edition
        .inserer("Le ");
    s.tout_enregistrer();
    attendre(&mut s, &m);
    assert!(s.onglets.actif().unwrap().contenu.conflit.is_some());
    s.recharger_conflit(0);
    assert_eq!(lignes_actives(&s)[1], "jeudi");
    assert_eq!(s.etat_enregistrement(&id), EtatEnregistrement::Enregistre);
}

#[test]
fn supprimee_ailleurs_avec_texte_en_attente_recreee() {
    let (d, m) = magasin("recreee");
    let trousseau = Trousseau::nouveau();
    let id = Operations::new(&m, &trousseau)
        .creer_note_rapide("Brouillon")
        .unwrap();
    let mut s = lancer(&m);
    s.ouvrir_note(&m, &id);
    taper(&mut s, " précieux");
    let (autre, _) = Magasin::ouvrir(Emplacement::dans(&d.0)).unwrap();
    Operations::new(&autre, &trousseau)
        .supprimer(&id, Origine::Synchro)
        .unwrap();
    s.rafraichir(&m);
    assert_eq!(s.onglets.len(), 1, "l'onglet reste");
    // Son écriture part aussitôt ; le fil d'écriture recrée la note.
    s.enregistrer_notes_si_du(&m, Instant::now(), None);
    attendre(&mut s, &m);
    let nouvel = s.onglets.id_actif().unwrap().to_owned();
    assert_ne!(nouvel, id);
    assert_eq!(note_sur_disque(&m, &nouvel).title, "Brouillon précieux");
    assert!(s.erreur.is_some(), "l'utilisateur est prévenu");
}

// --- FR-105 : écriture hors du fil de l'interface ---

/// Durée d'un appel fait à chaque image.
fn duree(f: impl FnOnce()) -> Duration {
    let debut = Instant::now();
    f();
    debut.elapsed()
}

const IMAGE: Duration = Duration::from_millis(16);

#[test]
fn interface_fluide_pendant_que_le_verrou_est_tenu() {
    let (d, m) = magasin("fluide");
    let mut s = lancer(&m);
    let id = s.onglets.id_actif().unwrap().to_owned();
    // Un autre processus tient le verrou du magasin (le fil d'écriture l'attendra jusqu'à 5 s).
    let (autre, _) = Magasin::ouvrir(Emplacement::dans(&d.0)).unwrap();
    let garde = autre.verrouiller().unwrap();
    let tenu_depuis = Instant::now();
    taper(&mut s, "Pendant");
    let t0 = Instant::now();
    s.enregistrer_notes_si_du(&m, t0, None);
    let mut pire = duree(|| s.enregistrer_notes_si_du(&m, t0 + DELAI_FRAPPE, None));
    assert_eq!(s.etat_enregistrement(&id), EtatEnregistrement::EnCours);
    // Deux secondes d'images à 60 par seconde : frappes, Ctrl+S, onglets, fermeture demandée.
    let fin = Instant::now() + Duration::from_secs(2);
    let mut n = 0;
    while Instant::now() < fin {
        taper(&mut s, ".");
        pire = pire.max(duree(|| {
            s.enregistrer_notes_si_du(&m, Instant::now(), None);
            s.enregistrer_si_du(Instant::now(), None);
            s.tout_enregistrer();
        }));
        n += 1;
        std::thread::sleep(IMAGE);
    }
    pire = pire.max(duree(|| s.nouvelle_note()));
    pire = pire.max(duree(|| s.fermer(0)));
    // Si l'interface attendait le verrou, une image durerait autant que le verrou est tenu. On
    // compare donc à ce temps mesuré ici (plus de 2 s), et non à une durée absolue de 16 ms
    // qu'une machine chargée dépasse sans que l'interface attende quoi que ce soit (FR-103).
    let tenu = tenu_depuis.elapsed();
    eprintln!("image la plus lente : {pire:?} (cible {IMAGE:?}) ; verrou tenu {tenu:?}");
    assert!(
        pire * 4 < tenu,
        "image la plus lente : {pire:?} pour un verrou tenu {tenu:?}"
    );
    assert!(s.en_attente(), "rien n'est encore écrit, mais rien n'est perdu");
    drop(garde);
    // Comme la fermeture de la fenêtre : on renvoie ce qui reste jusqu'à ce que tout soit écrit.
    for _ in 0..5 {
        attendre(&mut s, &m);
        if s.tout_enregistrer() {
            break;
        }
    }
    let note = note_sur_disque(&m, &id);
    assert_eq!(note.title, format!("Pendant{}", ".".repeat(n)));
    assert!(!s.en_attente());
}

#[test]
fn frappe_pendant_une_ecriture_rien_n_est_perdu_ordre_garanti() {
    let (d, m) = magasin("pendant");
    let mut s = lancer(&m);
    let id = s.onglets.id_actif().unwrap().to_owned();
    let (autre, _) = Magasin::ouvrir(Emplacement::dans(&d.0)).unwrap();
    let garde = autre.verrouiller().unwrap();
    taper(&mut s, "Un");
    let t0 = Instant::now();
    s.enregistrer_notes_si_du(&m, t0, None);
    s.enregistrer_notes_si_du(&m, t0 + DELAI_FRAPPE, None);
    // Nouvelle frappe pendant l'écriture : une seule écriture de la note à la fois.
    taper(&mut s, " deux");
    assert!(
        !s.envoyer_onglet(0, false),
        "pas de seconde écriture en parallèle"
    );
    s.enregistrer_notes_si_du(&m, t0 + 3 * DELAI_FRAPPE, None);
    assert_eq!(s.ecrivain.en_vol(), 1);
    drop(garde);
    attendre(&mut s, &m);
    assert_eq!(
        note_sur_disque(&m, &id).title,
        "Un",
        "la première écriture, dans l'ordre"
    );
    assert_eq!(lignes_actives(&s), ["Un deux"], "la frappe récente est gardée");
    assert_eq!(s.etat_enregistrement(&id), EtatEnregistrement::EnAttente);
    s.enregistrer_notes_si_du(&m, t0 + 5 * DELAI_FRAPPE, None);
    attendre(&mut s, &m);
    assert_eq!(note_sur_disque(&m, &id).title, "Un deux");
    assert_eq!(s.etat_enregistrement(&id), EtatEnregistrement::Enregistre);
}

#[test]
fn fusion_pendant_une_ecriture_garde_les_frappes() {
    let (d, m) = magasin("fusion-pendant");
    let trousseau = Trousseau::nouveau();
    let id = Operations::new(&m, &trousseau)
        .creer_note_rapide("RDV\nmardi")
        .unwrap();
    let mut s = lancer(&m);
    s.ouvrir_note(&m, &id);
    let (autre, _) = Magasin::ouvrir(Emplacement::dans(&d.0)).unwrap();
    Operations::new(&autre, &trousseau)
        .ajouter_blocs(&id, blocs_depuis_texte("apporter le dossier"), false)
        .unwrap();
    let edition = &mut s.onglets.actif_mut().unwrap().contenu.redaction.edition;
    edition.aller(note36_core::lignes::Position::new(0, 3), false);
    edition.inserer(" médecin");
    let garde = autre.verrouiller().unwrap();
    s.tout_enregistrer();
    // Frappe pendant l'écriture qui va fusionner.
    taper(&mut s, " 10 h");
    drop(garde);
    attendre(&mut s, &m);
    assert_eq!(
        lignes_actives(&s),
        ["RDV médecin", "mardi 10 h"],
        "frappes récentes gardées"
    );
    assert_eq!(note_sur_disque(&m, &id).blocks.len(), 2, "fusion écrite");
    // La prochaine écriture fusionne de nouveau : tout est là, des deux côtés.
    s.enregistrer_notes_si_du(&m, Instant::now(), None);
    attendre(&mut s, &m);
    assert_eq!(
        lignes_actives(&s),
        ["RDV médecin", "mardi 10 h", "apporter le dossier"]
    );
    let note = note_sur_disque(&m, &id);
    assert_eq!(note.title, "RDV médecin");
    assert_eq!(note.blocks[0].text, "mardi 10 h");
    assert_eq!(note.blocks[1].text, "apporter le dossier");
    assert!(!s.en_attente());
}

#[test]
fn le_fil_execute_les_demandes_dans_l_ordre() {
    let (_d, m) = magasin("ordre");
    let trousseau = Arc::new(Trousseau::nouveau());
    let id = Operations::new(&m, &trousseau).creer_note_rapide("v0").unwrap();
    let origine = note36_core::rapide::VersionRapide::de(&note_sur_disque(&m, &id), &trousseau).unwrap();
    let mut e = super::ecrivain::Ecrivain::lancer(Arc::clone(&m), trousseau, || {});
    for n in 1..=20u64 {
        e.envoyer(super::ecrivain::Demande::Note {
            jeton: n,
            id: id.clone(),
            affiches: blocs_depuis_texte(&format!("v{n}")),
            origine: origine.clone(),
            forcer: false,
            protege: false,
        });
    }
    let mut jetons = Vec::new();
    while let Some(r) = e.attendre(Duration::from_secs(10)) {
        if let super::ecrivain::Reponse::Note { jeton, .. } = r {
            jetons.push(jeton);
        }
        if jetons.len() == 20 {
            break;
        }
    }
    assert_eq!(jetons, (1..=20).collect::<Vec<_>>());
    assert_eq!(e.en_vol(), 0);
}

// --- FR-035 (partie application) : menu Fichier ---

#[test]
fn rouvrir_l_onglet_ferme() {
    let (_d, m) = magasin("rouvrir");
    let trousseau = Trousseau::nouveau();
    let ops = Operations::new(&m, &trousseau);
    let a = ops.creer_note_rapide("A").unwrap();
    let b = ops.creer_note_rapide("B").unwrap();
    let mut s = lancer(&m);
    assert!(!s.peut_rouvrir());
    s.ouvrir_note(&m, &a);
    s.ouvrir_note(&m, &b);
    let i = s.onglets.position(&a).unwrap();
    s.fermer(i);
    let i = s.onglets.position(&b).unwrap();
    s.fermer(i);
    assert!(s.onglets.is_empty() && s.peut_rouvrir());
    // Une note supprimée ailleurs entre-temps est sautée.
    ops.supprimer(&b, Origine::Application).unwrap();
    s.rouvrir_ferme(&m);
    assert_eq!(s.onglets.ids(), std::slice::from_ref(&a));
    assert!(!s.peut_rouvrir());
}

#[test]
fn supprimer_la_note_ecrit_puis_met_a_la_corbeille() {
    let (_d, m) = magasin("supprimer");
    let mut s = lancer(&m);
    let id = s.onglets.id_actif().unwrap().to_owned();
    taper(&mut s, "À jeter");
    s.supprimer_note(0);
    assert!(!s.en_attente() || s.ecrivain.en_vol() > 0);
    attendre(&mut s, &m);
    assert!(s.onglets.is_empty(), "onglet fermé");
    assert!(m.lire().unwrap().iter().all(|i| i.id != id), "note retirée");
    let corbeille = m
        .lire_fichier::<note36_core::corbeille::Corbeille>()
        .unwrap()
        .valeur;
    let item = corbeille
        .entrees
        .iter()
        .flat_map(|e| e.items.iter())
        .find(|i| i.id == id)
        .unwrap();
    assert_eq!(
        item.title, "À jeter",
        "le texte tapé est écrit avant la suppression"
    );
    assert!(!s.peut_rouvrir(), "une note supprimée ne se rouvre pas");
}

#[test]
fn zoom_memorise_une_demi_seconde_apres_le_dernier_changement() {
    let (_d, m) = magasin("zoom");
    let mut s = lancer(&m);
    assert_eq!(s.suivi_zoom.range, 1.0);
    let t0 = Instant::now();
    assert!(!s.suivre_zoom(1.2, t0, None));
    assert!(!s.suivre_zoom(1.2, t0 + Duration::from_millis(200), None));
    assert!(s.suivre_zoom(1.2, t0 + Duration::from_millis(600), None));
    attendre(&mut s, &m);
    assert_eq!(s.suivi_zoom.range, 1.2);
    let config = m
        .lire_fichier::<note36_core::donnees_pc::Config>()
        .unwrap()
        .valeur;
    assert_eq!(config.zoom_rapide, Some(1.2));
    drop(s);
    assert_eq!(lancer(&m).suivi_zoom.range, 1.2, "relu au lancement");
}

// --- FR-040 : barre d'état ---

#[test]
fn barre_d_etat_suit_l_enregistrement() {
    use crate::barre_etat::{EtatNote, texte_droite, texte_gauche};
    let (d, m) = magasin("barre-etat");
    let mut s = lancer(&m);
    let infos = s.infos_barre_etat(Instant::now());
    assert_eq!(texte_droite(&infos), "Notes rapides · 1 · Enregistré");
    taper(&mut s, "Liste\ncafé ☕");
    let infos = s.infos_barre_etat(Instant::now());
    assert_eq!(infos.etat, Some(EtatNote::Modifie));
    assert_eq!(texte_gauche(&infos.position.unwrap()), "Ln 2, Col 7 · 11 car.");
    // Verrou tenu par un autre processus : « Enregistrement… » pendant l'écriture.
    let (autre, _) = Magasin::ouvrir(Emplacement::dans(&d.0)).unwrap();
    let garde = autre.verrouiller().unwrap();
    s.tout_enregistrer();
    assert_eq!(s.infos_barre_etat(Instant::now()).etat, Some(EtatNote::EnCours));
    drop(garde);
    attendre(&mut s, &m);
    assert_eq!(
        s.infos_barre_etat(Instant::now()).etat,
        Some(EtatNote::Enregistre)
    );
    // Écriture impossible : « Erreur d'enregistrement ».
    s.onglets.actif_mut().unwrap().contenu.echec = Some(Instant::now());
    taper(&mut s, "!");
    assert_eq!(s.infos_barre_etat(Instant::now()).etat, Some(EtatNote::Erreur));
    // Sans onglet : ni position ni état.
    s.onglets.actif_mut().unwrap().contenu.echec = None;
    s.tout_enregistrer();
    attendre(&mut s, &m);
    s.fermer(0);
    let infos = s.infos_barre_etat(Instant::now());
    assert!(infos.position.is_none() && infos.etat.is_none());
}

#[test]
fn barre_d_etat_signale_l_historique_remis_a_zero() {
    use crate::barre_etat::{DUREE_MESSAGE, HISTORIQUE_EFFACE};
    let (_d, m) = magasin("historique");
    let mut s = lancer(&m);
    let t0 = Instant::now();
    assert_eq!(s.infos_barre_etat(t0).message, None);
    s.onglets
        .actif_mut()
        .unwrap()
        .contenu
        .redaction
        .edition
        .historique_efface = true;
    assert_eq!(s.infos_barre_etat(t0).message, Some(HISTORIQUE_EFFACE));
    assert!(
        !s.onglets
            .actif()
            .unwrap()
            .contenu
            .redaction
            .edition
            .historique_efface,
        "drapeau remis à faux"
    );
    assert_eq!(
        s.infos_barre_etat(t0 + DUREE_MESSAGE / 2).message,
        Some(HISTORIQUE_EFFACE)
    );
    assert_eq!(
        s.infos_barre_etat(t0 + DUREE_MESSAGE).message,
        None,
        "message bref"
    );
}

// --- FR-106 : panique rattrapée dans le fil d'écriture ---

#[test]
fn une_panique_libere_la_note_et_le_fil_continue() {
    let (_d, m) = magasin("panique");
    let mut s = lancer(&m);
    let id = s.onglets.id_actif().unwrap().to_owned();
    taper(&mut s, "Survivant");
    // Une écriture de la note part… et panique dans le fil.
    s.prochain_jeton += 1;
    let jeton = s.prochain_jeton;
    let contenu = &mut s.onglets.actif_mut().unwrap().contenu;
    contenu.en_vol = Some(super::enregistrement::EnVol {
        jeton,
        generation: contenu.redaction.edition.generation,
        affiches: contenu.redaction.edition.doc.vers_blocs(),
    });
    s.ecrivain.envoyer(super::ecrivain::Demande::Paniquer {
        jeton,
        id: id.clone(),
    });
    attendre(&mut s, &m);
    let contenu = &s.onglets.actif().unwrap().contenu;
    assert!(contenu.en_vol.is_none(), "la note n'est plus « en vol »");
    assert!(contenu.echec.is_some(), "nouvel essai dans 5 s");
    assert_eq!(
        s.echec_ecriture.as_deref(),
        Some(super::ecrivain::RAISON_PANIQUE),
        "bandeau rouge"
    );
    assert_eq!(
        s.etat_enregistrement(&id),
        EtatEnregistrement::EnAttente,
        "point maintenu"
    );
    // Le fil continue : l'écriture suivante passe.
    s.tout_enregistrer();
    attendre(&mut s, &m);
    assert_eq!(note_sur_disque(&m, &id).title, "Survivant");
    assert!(s.echec_ecriture.is_none());
}

/// FR-129 : sur l'accueil (aucun onglet), la liste des notes est centrée sous le titre, à
/// toute largeur de fenêtre, dans les quatre thèmes et à tout zoom du texte (50 à 300 %).
#[test]
fn accueil_liste_centree_sous_le_titre_a_toute_largeur() {
    let (_d, m) = magasin("accueil-centre");
    let trousseau = Trousseau::nouveau();
    let ops = Operations::new(&m, &trousseau);
    ops.creer_note_rapide("À faire").unwrap();
    ops.creer_note_rapide("Courses du samedi").unwrap();
    let mut s = lancer(&m);
    while !s.onglets.is_empty() {
        s.fermer(0);
    }
    attendre(&mut s, &m);
    s.rafraichir(&m);
    assert!(s.liste.len() >= 2);

    let ctx = egui::Context::default();
    for (prereglage, zoom, largeur) in crate::theme::Prereglage::TOUS.into_iter().flat_map(|p| {
        [0.5_f32, 1.0, 3.0]
            .into_iter()
            .flat_map(move |z| [480.0_f32, 900.0, 1600.0, 2400.0].map(|l| (p, z, l)))
    }) {
        let theme = prereglage.theme(crate::mode::Mode::Rapide);
        crate::redaction::definir_zoom(&ctx, zoom);
        let entree = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(largeur, 600.0))),
            ..Default::default()
        };
        let mut milieu_panneau = 0.0;
        let mut sortie = None;
        // Deux images : la première mesure, la seconde place.
        for _ in 0..2 {
            sortie = Some(ctx.run(entree.clone(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    milieu_panneau = ui.max_rect().center().x;
                    s.afficher_contenu(ui, &m, &theme);
                });
            }));
        }
        let mut centres = Vec::new();
        for forme in &sortie.unwrap().shapes {
            if let egui::epaint::Shape::Text(t) = &forme.shape {
                let texte = t.galley.text().to_owned();
                if texte == "Notes rapides" || texte.contains(" — ") {
                    let rect = t.galley.rect.translate(t.pos.to_vec2());
                    centres.push((texte, rect.center().x, rect));
                }
            }
        }
        assert!(
            centres.len() >= 3,
            "{largeur} : titre et notes attendus, vu {centres:?}"
        );
        for (texte, x, rect) in &centres {
            assert!(
                (x - milieu_panneau).abs() <= 2.0,
                "{prereglage:?}, zoom {zoom}, {largeur} points : « {texte} » centré à {x}, milieu {milieu_panneau}"
            );
            assert!(
                rect.left() >= 0.0 && rect.right() <= largeur,
                "{texte} hors fenêtre"
            );
        }
    }
}

/// Titres des notes de la corbeille.
fn titres_de_la_corbeille(m: &Magasin) -> Vec<String> {
    m.lire_fichier::<note36_core::corbeille::Corbeille>()
        .unwrap()
        .valeur
        .entrees
        .iter()
        .flat_map(|e| e.items.iter().map(|i| i.title.clone()))
        .collect()
}

/// Supprimée pendant que son texte s'écrit : les dernières frappes vont à la corbeille avec elle.
#[test]
fn supprimer_pendant_une_ecriture_garde_les_dernieres_frappes() {
    let (_d, m) = magasin("supprimer-en-vol");
    let mut s = lancer(&m);
    taper(&mut s, "Liste");
    assert!(s.envoyer_onglet(0, false));
    taper(&mut s, " du samedi");
    s.supprimer_note(0);
    attendre(&mut s, &m);
    assert!(s.onglets.is_empty(), "onglet fermé");
    assert_eq!(titres_de_la_corbeille(&m), ["Liste du samedi"]);
}

/// Note en conflit : le texte tapé ici n'est écrit nulle part, elle ne se supprime pas avant le
/// choix de la version à garder.
#[test]
fn supprimer_une_note_en_conflit_attend_le_choix() {
    let (d, m) = magasin("supprimer-conflit");
    let mut s = lancer(&m);
    let id = s.onglets.id_actif().unwrap().to_owned();
    taper(&mut s, "Mardi");
    s.tout_enregistrer();
    attendre(&mut s, &m);
    let (autre, _) = Magasin::ouvrir(Emplacement::dans(&d.0)).unwrap();
    autre
        .modifier(|base| {
            let note = base.iter_mut().find(|i| i.id == id).unwrap();
            note.title = "Mercredi".into();
            note.updated_at += 1;
            Ok::<_, note36_core::magasin::ErreurMagasin>(())
        })
        .unwrap();
    taper(&mut s, " 10 h");
    // Le conflit n'est pas encore connu : c'est l'écriture d'avant la suppression qui le trouve.
    s.supprimer_note(0);
    attendre(&mut s, &m);
    assert_eq!(s.onglets.len(), 1, "l'onglet et son texte restent");
    assert!(s.onglets.actif().unwrap().contenu.conflit.is_some());
    assert!(titres_de_la_corbeille(&m).is_empty());
    // Conflit affiché : même réponse.
    s.supprimer_note(0);
    attendre(&mut s, &m);
    assert_eq!(s.onglets.len(), 1);
    assert_eq!(lignes_actives(&s)[0], "Mardi 10 h");
    assert!(s.erreur.is_some(), "l'utilisateur est prévenu");
}
