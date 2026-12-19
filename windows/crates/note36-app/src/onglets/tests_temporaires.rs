//! Tests des notes temporaires (FR-044) : dates, purge à horloge simulée, échéance.

use std::sync::Arc;
use std::time::{Duration, Instant};

use note36_core::magasin::{Emplacement, Magasin, maintenant_ms};
use note36_core::operations::Operations;
use note36_core::trousseau::Trousseau;

use super::session::SessionRapide;
use super::temporaires::{
    Duree, EcranTemporaire, avis_expirees, date_heure, libelle_expiration, lire_date_heure, un_mois_plus_tard,
};
use crate::mode::Mode;
use crate::theme::Prereglage;

const HEURE: i64 = 3_600_000;
const JOUR: i64 = 86_400_000;

struct Dossier(std::path::PathBuf);

impl Drop for Dossier {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn magasin(nom: &str) -> (Dossier, Arc<Magasin>) {
    let chemin = std::env::temp_dir().join(format!("36note-test-temporaires-{nom}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&chemin);
    std::fs::create_dir_all(&chemin).unwrap();
    let (m, _) = Magasin::ouvrir(Emplacement::dans(&chemin)).unwrap();
    (Dossier(chemin), Arc::new(m))
}

fn attendre(s: &mut SessionRapide, m: &Magasin) {
    assert!(s.attendre_ecritures(m, Duration::from_secs(10)));
}

fn existe(m: &Magasin, id: &str) -> bool {
    m.lire().unwrap().iter().any(|i| i.id == id)
}

#[test]
fn dates_en_heure_d_europe_centrale() {
    let hiver = lire_date_heure("14/12/2026 09:00").unwrap();
    assert_eq!(libelle_expiration(hiver), "Expire le 14/12/2026 à 09:00");
    assert_eq!(hiver % JOUR, 8 * HEURE, "UTC+1 en hiver");
    let ete = lire_date_heure(" 01/07/2026  12:30 ").unwrap();
    assert_eq!(date_heure(ete), "01/07/2026 12:30");
    assert_eq!(ete % JOUR, 10 * HEURE + HEURE / 2, "UTC+2 en été");
    for faux in [
        "31/02/2026 10:00",
        "14/13/2026 10:00",
        "14/12/2026 24:00",
        "14/12/2026",
        "demain",
    ] {
        assert!(lire_date_heure(faux).is_none(), "{faux}");
    }
    let fin_janvier = lire_date_heure("31/01/2027 10:00").unwrap();
    assert_eq!(date_heure(un_mois_plus_tard(fin_janvier)), "28/02/2027 10:00");
    // Le passage à l'heure d'été ne décale pas l'heure locale.
    let mars = lire_date_heure("15/03/2027 10:00").unwrap();
    assert_eq!(date_heure(Duree::Mois.echeance(mars)), "15/04/2027 10:00");
    assert_eq!(Duree::Semaine.echeance(0), 7 * JOUR);
    assert_eq!(avis_expirees(1), "1 note temporaire a expiré.");
    assert_eq!(avis_expirees(2), "2 notes temporaires ont expiré.");
}

/// Horloge simulée : note expirée retirée (onglet fermé), note non expirée gardée, dossier
/// expiré emportant ses descendants ; bandeau ; aucune corbeille (D-010).
#[test]
fn purge_a_horloge_simulee() {
    let (_d, m) = magasin("purge");
    let mut s = SessionRapide::ouvrir(&m, || {}).unwrap();
    let t = Trousseau::nouveau();
    let ops = Operations::new(&m, &t);
    let t0 = maintenant_ms();
    let expiree = ops.creer_note_rapide("Liste du marché").unwrap();
    let gardee = ops.creer_note_rapide("Rendez-vous").unwrap();
    let dossier = ops
        .creer_dossier(Some(&s.dossier), "Brouillons du jour", 0)
        .unwrap();
    let enfant = ops.creer_note(Some(&dossier), "Idée", 0, Vec::new()).unwrap();
    ops.definir_expiration(&expiree, Some(t0 + HEURE)).unwrap();
    ops.definir_expiration(&gardee, Some(t0 + JOUR)).unwrap();
    ops.definir_expiration(&dossier, Some(t0 + HEURE)).unwrap();
    s.rafraichir(&m);
    s.ouvrir_note(&m, &gardee);
    s.ouvrir_note(&m, &expiree);
    assert_eq!(
        s.onglets.actif().unwrap().expire,
        Some(t0 + HEURE),
        "⏳ et échéance de l'onglet"
    );

    // Deux heures plus tard.
    s.derniere_purge = None;
    s.suivre_temporaires(Instant::now(), t0 + 2 * HEURE);
    assert!(
        s.onglets.actif().unwrap().contenu.supprimee,
        "l'onglet échu n'écrit plus"
    );
    attendre(&mut s, &m);
    assert!(!existe(&m, &expiree) && !existe(&m, &dossier) && !existe(&m, &enfant));
    assert!(existe(&m, &gardee));
    assert_eq!(s.avis_expiration(), Some("2 notes temporaires ont expiré."));
    let ouverts: Vec<&str> = s.onglets.tous().iter().map(|o| o.id.as_str()).collect();
    assert!(ouverts.contains(&gardee.as_str()) && !ouverts.contains(&expiree.as_str()));
    assert!(!s.peut_rouvrir(), "un onglet expiré ne se rouvre pas");
    assert!(
        ops.lister_corbeille().unwrap().is_empty(),
        "définitif, sans corbeille"
    );
    // Pas de nouvelle purge avant une minute.
    assert!(s.reste_avant_purge(Instant::now()) > Duration::from_secs(50));
}

/// Fichier > Note temporaire… : échéance posée puis « Rendre permanente ».
#[test]
fn rendre_temporaire_puis_permanente() {
    let (_d, m) = magasin("echeance");
    let mut s = SessionRapide::ouvrir(&m, || {}).unwrap();
    let t = Trousseau::nouveau();
    let id = Operations::new(&m, &t)
        .creer_note_rapide("Code wifi invité")
        .unwrap();
    s.rafraichir(&m);
    s.ouvrir_note(&m, &id);
    let echeance = Duree::Semaine.echeance(maintenant_ms());
    s.definir_expiration(id.clone(), Some(echeance));
    attendre(&mut s, &m);
    assert_eq!(s.onglets.actif().unwrap().expire, Some(echeance));
    s.ouvrir_note_temporaire(maintenant_ms());
    assert!(s.temporaire.est_ouvert());
    s.definir_expiration(id.clone(), None);
    attendre(&mut s, &m);
    assert_eq!(s.onglets.actif().unwrap().expire, None);
    let item = m.lire().unwrap().iter().find(|i| i.id == id).cloned().unwrap();
    assert_eq!(item.expires_at, None);
}

#[test]
fn fenetre_sans_clic_ne_choisit_rien() {
    let mut ecran = EcranTemporaire::default();
    ecran.ouvrir("note-inventee", "Courses", None, 0);
    let ctx = egui::Context::default();
    let theme = Prereglage::Sombre.theme(Mode::Rapide);
    let mut choix = Some((String::new(), None));
    let _ = ctx.run(egui::RawInput::default(), |ctx| {
        choix = ecran.afficher(ctx, &theme, 0)
    });
    assert!(choix.is_none());
    assert!(ecran.est_ouvert());
}

/// FR-093 (revue de FR-044) : l'onglet d'une note crue échue n'écrit plus ; si la purge ne la
/// retire pas (échéance repoussée ailleurs entre-temps), l'écriture reprend et le texte tapé
/// pendant le gel arrive sur le disque.
#[test]
fn echeance_repoussee_ailleurs_l_ecriture_reprend() {
    let (_d, m) = magasin("repoussee");
    let mut s = SessionRapide::ouvrir(&m, || {}).unwrap();
    let t = Trousseau::nouveau();
    let ops = Operations::new(&m, &t);
    let t0 = maintenant_ms();
    let id = ops.creer_note_rapide("Liste du marché").unwrap();
    ops.definir_expiration(&id, Some(t0 + HEURE)).unwrap();
    s.rafraichir(&m);
    s.ouvrir_note(&m, &id);
    assert_eq!(s.onglets.actif().unwrap().expire, Some(t0 + HEURE));
    // L'autre fenêtre repousse l'échéance d'un jour ; cet onglet l'ignore encore.
    ops.definir_expiration(&id, Some(t0 + JOUR)).unwrap();
    s.derniere_purge = None;
    s.suivre_temporaires(Instant::now(), t0 + 2 * HEURE);
    assert!(
        s.onglets.actif().unwrap().contenu.supprimee,
        "gel de l'onglet cru échu"
    );
    // Frappe pendant le gel : rien n'est écrit tant que la purge n'a pas répondu.
    {
        let edition = &mut s.onglets.actif_mut().unwrap().contenu.redaction.edition;
        edition.fin(false, true);
        edition.inserer(" et du boulanger");
    }
    s.enregistrer_notes_si_du(&m, Instant::now() + Duration::from_secs(2), None);
    attendre(&mut s, &m);
    // La purge (au fil d'écriture) n'a rien retiré : l'onglet écrit de nouveau.
    assert!(existe(&m, &id), "la note n'a pas expiré");
    assert!(!s.onglets.actif().unwrap().contenu.supprimee, "gel levé");
    assert!(s.avis_expiration().is_none());
    let futur = Instant::now() + Duration::from_secs(5);
    s.enregistrer_notes_si_du(&m, futur, None);
    s.enregistrer_notes_si_du(&m, futur + Duration::from_secs(1), None);
    attendre(&mut s, &m);
    let note = m.lire().unwrap().iter().find(|i| i.id == id).cloned().unwrap();
    assert_eq!(
        note.title, "Liste du marché et du boulanger",
        "texte du gel écrit"
    );
    assert_eq!(note.expires_at, Some(t0 + JOUR), "échéance repoussée gardée");
}
