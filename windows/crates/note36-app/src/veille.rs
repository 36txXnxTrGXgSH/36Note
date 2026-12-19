//! Veille légère d'un fichier du dossier des données (`config.json`) : un fil regarde sa taille
//! et sa date toutes les [`INTERVALLE`] et réveille l'interface quand elles changent. L'autre
//! fenêtre (l'autre raccourci) peut ainsi changer le thème : il s'applique ici en moins d'une
//! seconde (FR-025).
//!
//! Volontairement minimal : la surveillance générale du magasin (FR-009) sert aux données ;
//! ici, une simple comparaison de métadonnées suffit et ne réveille l'interface qu'en cas de
//! changement. Le fil s'arrête de lui-même quand la [`Veille`] est détruite.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Weak};
use std::thread;
use std::time::{Duration, SystemTime};

/// Période de la veille : un changement est vu en au plus ce délai (et repris à l'image
/// suivante), bien sous la seconde demandée.
pub const INTERVALLE: Duration = Duration::from_millis(250);

/// Taille et date d'un fichier (`None` : absent).
fn empreinte(chemin: &PathBuf) -> Option<(u64, Option<SystemTime>)> {
    let meta = fs::metadata(chemin).ok()?;
    Some((meta.len(), meta.modified().ok()))
}

/// Veille d'un fichier ; [`Veille::a_change`] dit si le fichier a bougé depuis la dernière
/// question.
#[derive(Debug)]
pub struct Veille {
    change: Arc<AtomicBool>,
}

impl Veille {
    /// Lance la veille de `chemin` ; `reveil` est appelé (depuis le fil de veille) à chaque
    /// changement, typiquement `egui::Context::request_repaint`.
    pub fn lancer(chemin: PathBuf, reveil: impl Fn() + Send + 'static) -> Veille {
        let change = Arc::new(AtomicBool::new(false));
        let faible: Weak<AtomicBool> = Arc::downgrade(&change);
        let depart = empreinte(&chemin);
        let lancement = thread::Builder::new()
            .name("36note-veille-config".to_owned())
            .spawn(move || {
                let mut connue = depart;
                loop {
                    thread::sleep(INTERVALLE);
                    let Some(drapeau) = faible.upgrade() else {
                        return;
                    };
                    let actuelle = empreinte(&chemin);
                    if actuelle != connue {
                        connue = actuelle;
                        drapeau.store(true, Ordering::Release);
                        reveil();
                    }
                }
            });
        if let Err(erreur) = lancement {
            eprintln!("36note : veille de « config.json » impossible : {erreur}");
        }
        Veille { change }
    }

    /// Vrai si le fichier a changé depuis le dernier appel.
    pub fn a_change(&self) -> bool {
        self.change.swap(false, Ordering::AcqRel)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;
    use std::time::Instant;

    #[test]
    fn un_changement_est_vu_en_moins_d_une_seconde() {
        let dossier = std::env::temp_dir().join(format!("36note-test-veille-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dossier);
        fs::create_dir_all(&dossier).unwrap();
        let chemin = dossier.join("config.json");
        fs::write(&chemin, "{}").unwrap();

        let reveils = Arc::new(AtomicUsize::new(0));
        let compteur = Arc::clone(&reveils);
        let veille = Veille::lancer(chemin.clone(), move || {
            compteur.fetch_add(1, Ordering::SeqCst);
        });
        thread::sleep(INTERVALLE * 2);
        assert!(!veille.a_change(), "rien n'a changé");

        fs::write(&chemin, "{\"themes\": {}}").unwrap();
        let debut = Instant::now();
        while !veille.a_change() {
            assert!(
                debut.elapsed() < Duration::from_secs(1),
                "changement non vu en 1 s"
            );
            thread::sleep(Duration::from_millis(20));
        }
        assert!(reveils.load(Ordering::SeqCst) >= 1);
        assert!(!veille.a_change(), "une seule fois par changement");
        drop(veille);
        let _ = fs::remove_dir_all(&dossier);
    }
}
