//! `36note` : application de bureau de 36Note pour Windows.
//!
//! - `36note` ouvre la vue complète « portefeuilles » ;
//! - `36note --rapide` ouvre directement les notes rapides ;
//! - `36note --version` affiche la version et quitte sans fenêtre.
//!
//! Version portable (fonction de compilation `portable`, FR-131) : données dans
//! `36Note-donnees\` à côté de l'exécutable, rien dans le profil (voir `portable`).
//!
//! Variables d'environnement utiles aux tests : `NOTE36_DONNEES` (dossier des données, celle
//! du magasin de `note36-core` ; elle l'emporte sur le dossier choisi, D-051),
//! `NOTE36_FERMER_APRES` (fermeture automatique, en secondes), `NOTE36_MESURE` (temps jusqu'à
//! la première image sur la sortie d'erreur).

// Pas de console noire derrière la fenêtre en version publiée.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

mod app;
mod arguments;
mod barre_etat;
mod barre_outils_rapide;
mod barre_titre;
mod bordures;
mod chemins;
mod coffres_ui;
mod dialogues;
mod dossier_notes;
mod entretien;
mod erreurs;
mod etat;
mod fermeture;
mod fuseau;
mod geometrie;
mod icone_fenetre;
mod icones;
mod images;
mod menus;
mod mode;
mod nouveautes;
mod onglets;
mod polices_secours;
mod portable;
mod redaction;
mod reglage_couleurs;
mod synchro;
mod theme;
#[cfg(test)]
mod typographie;
mod veille;
mod vue_complete;
mod zoom;

use std::process::ExitCode;
use std::time::Instant;

use arguments::{Arguments, VARIABLE_FERMER_APRES, VARIABLE_MESURE, duree_fermeture};

fn main() -> ExitCode {
    let debut = Instant::now();
    let arguments = Arguments::analyser(std::env::args_os().skip(1));

    if arguments.version {
        println!("{}", ligne_version(portable::ACTIF));
        return ExitCode::SUCCESS;
    }
    if cfg!(debug_assertions) {
        for inconnu in &arguments.inconnus {
            eprintln!("36note : argument inconnu ignoré : {inconnu}");
        }
    }

    // Règle de D-051 (variable, repère du dossier choisi, dossier par défaut) ; une alerte du
    // repère est montrée par la fenêtre du lancement (FR-124).
    let (emplacement, dossier) = dossier_notes::Demarrage::lire();
    // Journal des paniques dans le dossier des données, bandeau au lancement suivant (FR-093) ;
    // fuseau du poste lu sur un fil à part.
    erreurs::installer(emplacement.as_ref().map(|e| e.racine()));
    fuseau::preparer();
    let lancement = app::Lancement {
        emplacement,
        fermer_apres: duree_fermeture(std::env::var(VARIABLE_FERMER_APRES).ok().as_deref()),
        mesure: std::env::var_os(VARIABLE_MESURE).is_some(),
        dossier,
        suite: dossier_notes::Suite::default(),
    };
    let suite = lancement.suite.clone();
    let mode = arguments.mode;
    // État des fenêtres d'eframe dans le dossier des données (dans la version portable :
    // toujours `36Note-donnees`, jamais le dossier par défaut d'eframe dans le profil).
    let interface = lancement
        .dossier
        .dossier_interface(lancement.emplacement.as_ref());
    let options = app::options_natives(mode, interface.as_deref());
    let resultat = eframe::run_native(
        mode.titre_fenetre(),
        options,
        Box::new(move |cc| Ok(Box::new(app::Note36App::new(cc, mode, lancement, debut)))),
    );
    // Changement de dossier des notes prêt (FR-124) : la fenêtre est fermée et l'application
    // relâchée ; l'ancien dossier est renommé, puis le même exécutable est relancé avec les
    // mêmes arguments.
    if let Some(bilan) = dossier_notes::terminer(&suite)
        && let Err(erreur) = dossier_notes::relancer(bilan.as_ref())
    {
        eprintln!("36note : redémarrage impossible : {erreur}");
    }
    match resultat {
        Ok(()) => ExitCode::SUCCESS,
        Err(erreur) => {
            eprintln!("36note : la fenêtre n'a pas pu s'ouvrir : {erreur}");
            ExitCode::FAILURE
        }
    }
}

/// Réponse de `--version` : « 36note 0.1.0 », ou « 36note 0.1.0 portable ».
fn ligne_version(portable: bool) -> String {
    let base = format!("36note {}", note36_core::VERSION);
    if portable {
        format!("{base} {}", portable::MENTION)
    } else {
        base
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn ligne_de_version() {
        let v = note36_core::VERSION;
        assert_eq!(super::ligne_version(false), format!("36note {v}"));
        assert_eq!(super::ligne_version(true), format!("36note {v} portable"));
    }
}
