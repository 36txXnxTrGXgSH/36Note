//! Entretien des données côté application (D-024) : purge de la corbeille selon
//! `config.corbeilleJours`, purge des avis de suppression (plus de 180 jours, ou élément revenu ;
//! FR-074), effacement des restes en clair des notes protégées (`note36_core::traces`) et nettoyage
//! de `meta-pc.json`.
//!
//! - Au démarrage des deux modes, **avant le premier affichage** ([`Entretien::au_demarrage`]),
//!   puis une fois par jour si la fenêtre reste ouverte ([`Entretien::si_du`]).
//! - `meta-pc.json` est nettoyé (`MetaPc::nettoyer` avec les ids vivants) au chargement et après
//!   chaque suppression faite par l'application ([`nettoyer_meta_pc`], à appeler par l'écran qui
//!   supprime, FR-046). Il n'est réécrit que si quelque chose a été retiré.
//!
//! Les erreurs sont signalées sur la sortie d'erreur sans empêcher l'ouverture.

use std::time::{Duration, Instant};

use note36_core::donnees_pc::MetaPc;
use note36_core::magasin::{ErreurMagasin, Magasin, maintenant_ms};
use note36_core::operations::Operations;
use note36_core::trousseau::Trousseau;

/// Intervalle entre deux entretiens quand la fenêtre reste ouverte.
pub const INTERVALLE: Duration = Duration::from_secs(24 * 60 * 60);

/// Ce qu'un entretien a fait.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Bilan {
    /// Entrées de la corbeille purgées.
    pub purgees: usize,
    /// Identifiants retirés de `meta-pc.json`.
    pub nettoyes: usize,
}

/// Retire de `meta-pc.json` ce qui cite un élément disparu ; réécrit le fichier seulement si
/// quelque chose est retiré. Rend le nombre d'identifiants retirés.
pub fn nettoyer_meta_pc(magasin: &Magasin) -> Result<usize, ErreurMagasin> {
    let items = magasin.lire()?;
    let mut essai = magasin.lire_fichier::<MetaPc>()?.valeur;
    if essai.nettoyer(&items) == 0 {
        return Ok(0);
    }
    let (retires, _) =
        magasin.modifier_fichier(|meta: &mut MetaPc| Ok::<_, ErreurMagasin>(meta.nettoyer(&items)))?;
    Ok(retires)
}

/// Un entretien complet : corbeille puis `meta-pc.json`.
pub fn entretenir(magasin: &Magasin) -> Bilan {
    let trousseau = Trousseau::nouveau();
    let purgees = Operations::new(magasin, &trousseau)
        .purger_corbeille_selon_config(maintenant_ms())
        .unwrap_or_else(|e| {
            eprintln!("36note : purge de la corbeille : {e}");
            0
        });
    // Avis de suppression de plus de 180 jours, ou d'éléments présents (FR-074).
    if let Err(e) = Operations::new(magasin, &trousseau).purger_avis_suppression(maintenant_ms()) {
        eprintln!("36note : purge des avis de suppression : {e}");
    }
    // Notes protégées par une version qui laissait leur ancien texte à côté.
    note36_core::traces::effacer_ou_signaler(magasin, &trousseau);
    let nettoyes = nettoyer_meta_pc(magasin).unwrap_or_else(|e| {
        eprintln!("36note : nettoyage de meta-pc.json : {e}");
        0
    });
    Bilan { purgees, nettoyes }
}

/// Planning de l'entretien d'une fenêtre.
#[derive(Debug)]
pub struct Entretien {
    dernier: Instant,
}

impl Entretien {
    /// Entretien du démarrage, à faire avant le premier affichage.
    pub fn au_demarrage(magasin: &Magasin, maintenant: Instant) -> (Self, Bilan) {
        (Self { dernier: maintenant }, entretenir(magasin))
    }

    /// Temps restant avant le prochain entretien.
    pub fn reste(&self, maintenant: Instant) -> Duration {
        INTERVALLE.saturating_sub(maintenant.saturating_duration_since(self.dernier))
    }

    /// Refait l'entretien si un jour s'est écoulé depuis le dernier ; rend son bilan.
    pub fn si_du(&mut self, magasin: &Magasin, maintenant: Instant) -> Option<Bilan> {
        if !self.reste(maintenant).is_zero() {
            return None;
        }
        self.dernier = maintenant;
        Some(entretenir(magasin))
    }
}

#[cfg(test)]
mod tests {
    use note36_core::corbeille::Origine;
    use note36_core::magasin::Emplacement;
    use note36_core::modele::Item;

    use super::*;

    struct Dossier(std::path::PathBuf);

    impl Drop for Dossier {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn magasin(nom: &str) -> (Dossier, Magasin) {
        let chemin = std::env::temp_dir().join(format!("36note-test-entretien-{nom}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&chemin);
        std::fs::create_dir_all(&chemin).unwrap();
        let (m, _) = Magasin::ouvrir(Emplacement::dans(&chemin)).unwrap();
        (Dossier(chemin), m)
    }

    #[test]
    fn corbeille_purgee_et_meta_pc_nettoye_au_demarrage() {
        let (_d, m) = magasin("demarrage");
        let trousseau = Trousseau::nouveau();
        let ops = Operations::new(&m, &trousseau);
        let gardee = ops.creer_note(None, "Gardée", 0, Vec::new()).unwrap();
        let partie = ops.creer_note(None, "Partie", 0, Vec::new()).unwrap();
        ops.supprimer(&partie, Origine::Application).unwrap();
        // Corbeille réglée à 0 jour : l'entrée est déjà trop vieille.
        m.modifier_fichier(|c: &mut note36_core::donnees_pc::Config| {
            c.corbeille_jours = 0;
            Ok::<_, ErreurMagasin>(())
        })
        .unwrap();
        // meta-pc.json cite la note supprimée.
        m.modifier_fichier(|meta: &mut MetaPc| {
            meta.pages_meres.insert(partie.clone(), gardee.clone());
            Ok::<_, ErreurMagasin>(())
        })
        .unwrap();
        std::thread::sleep(Duration::from_millis(5));
        let (_, bilan) = Entretien::au_demarrage(&m, Instant::now());
        assert_eq!(bilan.purgees, 1);
        assert_eq!(bilan.nettoyes, 1);
        assert!(m.lire_fichier::<MetaPc>().unwrap().valeur.pages_meres.is_empty());
        assert!(m.lire().unwrap().iter().any(|i: &Item| i.id == gardee));
    }

    /// FR-074 : les avis de suppression sont purgés au démarrage (ici, l'avis d'un élément
    /// revenu, comme après une panne entre l'avis et `36note.json`).
    #[test]
    fn avis_de_suppression_purges_au_demarrage() {
        let (_d, m) = magasin("avis");
        let trousseau = Trousseau::nouveau();
        let ops = Operations::new(&m, &trousseau);
        let partie = ops.creer_note(None, "Partie", 0, Vec::new()).unwrap();
        let avant = m
            .lire()
            .unwrap()
            .iter()
            .find(|i| i.id == partie)
            .cloned()
            .unwrap();
        ops.supprimer(&partie, Origine::Application).unwrap();
        assert_eq!(note36_core::suppressions::lire(&m).unwrap().len(), 1);
        m.modifier(|items| {
            items.push(avant.clone());
            Ok::<_, ErreurMagasin>(())
        })
        .unwrap();
        Entretien::au_demarrage(&m, Instant::now());
        assert!(note36_core::suppressions::lire(&m).unwrap().is_empty());
    }

    #[test]
    fn meta_pc_pas_reecrit_sans_rien_a_retirer() {
        let (_d, m) = magasin("intact");
        let trousseau = Trousseau::nouveau();
        Operations::new(&m, &trousseau)
            .creer_note(None, "Seule", 0, Vec::new())
            .unwrap();
        assert_eq!(nettoyer_meta_pc(&m).unwrap(), 0);
        assert!(
            !m.emplacement().meta_pc().exists(),
            "aucun fichier créé pour rien"
        );
    }

    #[test]
    fn une_fois_par_jour() {
        let (_d, m) = magasin("jour");
        let t0 = Instant::now();
        let (mut e, _) = Entretien::au_demarrage(&m, t0);
        assert_eq!(e.si_du(&m, t0 + Duration::from_secs(3600)), None);
        assert_eq!(
            e.reste(t0 + Duration::from_secs(3600)),
            INTERVALLE - Duration::from_secs(3600)
        );
        assert!(e.si_du(&m, t0 + INTERVALLE).is_some());
        assert_eq!(e.si_du(&m, t0 + INTERVALLE + Duration::from_secs(1)), None);
    }

    /// Note protégée par une version qui laissait son ancien texte dans la copie de secours.
    #[test]
    fn ancien_texte_d_une_note_protegee_efface_au_demarrage() {
        let (d, m) = magasin("restes");
        let trousseau = Trousseau::nouveau();
        let ops = Operations::new(&m, &trousseau);
        let bloc = note36_core::modele::Block {
            text: "code-invente-4521".to_owned(),
            ..note36_core::modele::Block::default()
        };
        let id = ops.creer_note(None, "Banque", 0, vec![bloc]).unwrap();
        let en_clair = std::fs::read(d.0.join("36note.json")).unwrap();
        ops.proteger(&id, "mot-de-passe-invente", false).unwrap();
        let secours = d.0.join("36note.json.bak");
        std::fs::write(&secours, en_clair).unwrap();

        entretenir(&m);
        assert!(!std::fs::read_to_string(&secours).unwrap().contains("4521"));
    }
    /// Réglages illisibles : la corbeille prend la plus longue durée proposée dans les réglages.
    #[test]
    fn duree_de_secours_de_la_corbeille_proposee_dans_les_reglages() {
        let proposees = crate::onglets::parametres::DUREES_CORBEILLE;
        assert_eq!(
            proposees.iter().max(),
            Some(&note36_core::donnees_pc::CORBEILLE_JOURS_MAX)
        );
    }
}
