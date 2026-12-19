//! `36note-mcp` : connecteur MCP de 36Note pour IA locales (transport stdio).
//!
//! Codes de sortie : 0 fin normale (fin de l'entrée standard, `--version`, `--aide`) ; 1 panne
//! (dossier des données introuvable, sortie standard fermée…) ; 2 ligne de commande refusée
//! (adresse du téléphone comprise).

use std::io::Write;
use std::process::ExitCode;
use std::sync::Arc;

use note36_core::magasin::{Emplacement, ErreurMagasin};
use note36_ia::contexte::{Contexte, OUBLI_DES_CLES};
use note36_ia::lecture::LIMITE_LIGNE;
use note36_ia::options::{self, Cible, Commande};
use note36_ia::outils::Registre;
use note36_ia::serveur::Serveur;
use note36_ia::telephone::{Telephone, registre_telephone};
use note36_ia::{NOM_SERVEUR, VERSION, journal};
use note36_sync::pont::AdressePont;
use note36_sync::secrets::GestionnaireWindows;
use zeroize::Zeroizing;

fn main() -> ExitCode {
    let commande = match options::analyser(std::env::args_os().skip(1)) {
        Ok(commande) => commande,
        Err(erreur) => {
            journal!("{erreur} (voir {NOM_SERVEUR} --aide)");
            return ExitCode::from(2);
        }
    };
    match commande {
        Commande::Aide => afficher(options::AIDE),
        Commande::Version => afficher(&format!("{NOM_SERVEUR} {VERSION}\n")),
        Commande::Servir {
            cible: Cible::Telephone { adresse, code },
            donnees,
            ..
        } => servir_telephone(
            dossier_des_donnees(donnees),
            adresse.as_deref(),
            code.map(Zeroizing::new),
        ),
        Commande::Servir {
            cible: Cible::Pc,
            donnees,
            autoriser_mot_de_passe,
            attente_verrou,
        } => {
            // FR-113 : l'option, sinon la variable d'environnement, sinon 5 s.
            let attente = match attente_verrou {
                Some(attente) => Some(attente),
                None => match std::env::var(options::VARIABLE_ATTENTE_VERROU) {
                    Ok(texte) if !texte.trim().is_empty() => match options::attente_verrou(&texte) {
                        Ok(attente) => Some(attente),
                        Err(erreur) => {
                            journal!("{} : {erreur}", options::VARIABLE_ATTENTE_VERROU);
                            return ExitCode::from(2);
                        }
                    },
                    _ => None,
                },
            };
            servir(dossier_des_donnees(donnees), autoriser_mot_de_passe, attente)
        }
    }
}

/// Dossier des données : `--donnees`, sinon la règle de D-051 (`NOTE36_DONNEES`, repère
/// `%APPDATA%\36Note\emplacement.json`, `%APPDATA%\36Note`), relue à l'ouverture du magasin.
struct Dossier {
    emplacement: Emplacement,
    /// Vrai sans `--donnees` : le contexte suit la règle.
    suivi: bool,
}

fn dossier_des_donnees(donnees: Option<std::path::PathBuf>) -> Result<Dossier, ErreurMagasin> {
    if let Some(d) = donnees {
        return Ok(Dossier {
            emplacement: Emplacement::dans(d),
            suivi: false,
        });
    }
    let resolution = Emplacement::resolution_par_defaut()?;
    if let Some(alerte) = &resolution.alerte {
        journal!(
            "ATTENTION : {alerte}. Les outils refuseront de lire ou d'écrire tant que ce dossier \
             ne sera pas revenu (rien n'est écrit dans le dossier par défaut à sa place)."
        );
    }
    Ok(Dossier {
        emplacement: resolution.emplacement,
        suivi: true,
    })
}

/// Le contexte suit la règle de D-051 si le dossier n'a pas été fixé par `--donnees`.
fn suivre(contexte: Contexte, suivi: bool) -> Contexte {
    if suivi {
        contexte.suivre_le_repere(
            std::env::var_os(note36_core::magasin::VARIABLE_DONNEES),
            std::env::var_os("APPDATA"),
        )
    } else {
        contexte
    }
}

/// Écrit `texte` sur la sortie standard (hors session MCP : `--aide`, `--version`).
fn afficher(texte: &str) -> ExitCode {
    let mut sortie = std::io::stdout().lock();
    match sortie.write_all(texte.as_bytes()).and_then(|()| sortie.flush()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::from(1),
    }
}

fn servir(
    dossier: Result<Dossier, ErreurMagasin>,
    autoriser_mot_de_passe: bool,
    attente_verrou: Option<std::time::Duration>,
) -> ExitCode {
    let Dossier { emplacement, suivi } = match dossier {
        Ok(dossier) => dossier,
        Err(erreur) => {
            journal!("{erreur}");
            return ExitCode::from(1);
        }
    };
    let registre = if autoriser_mot_de_passe {
        Registre::standard_avec_mots_de_passe()
    } else {
        Registre::standard()
    };
    let registre = match registre {
        Ok(registre) => registre,
        Err(erreur) => {
            journal!("{erreur}");
            return ExitCode::from(1);
        }
    };
    journal!(
        "{VERSION} prêt : cible pc, données dans « {} »",
        emplacement.racine().display()
    );
    let contexte = if autoriser_mot_de_passe {
        journal!(
            "ATTENTION : --autoriser-mot-de-passe est actif. L'IA peut ouvrir une note ou un dossier \
             protégé si elle reçoit son mot de passe ; ce mot de passe passe par l'IA et par son \
             client, et peut rester dans leur historique. Clés oubliées après 15 minutes sans usage."
        );
        Contexte::avec_mots_de_passe(emplacement, OUBLI_DES_CLES)
    } else {
        Contexte::new(emplacement)
    };
    let contexte = match attente_verrou {
        Some(attente) => contexte.avec_attente_verrou(attente),
        None => contexte,
    };
    session(Serveur::new(registre, suivre(contexte, suivi)))
}

/// Cible téléphone (FR-088). Le code d'appairage vient de `--code`, sinon de `NOTE36_CODE` ; il
/// n'est jamais écrit dans le journal, et le jeton obtenu va au Gestionnaire d'identification.
fn servir_telephone(
    dossier: Result<Dossier, ErreurMagasin>,
    adresse: Option<&str>,
    code: Option<Zeroizing<String>>,
) -> ExitCode {
    let adresse = match AdressePont::analyser(adresse.unwrap_or("localhost")) {
        Ok(adresse) => adresse,
        Err(erreur) => {
            journal!("{erreur}");
            return ExitCode::from(2);
        }
    };
    let Dossier { emplacement, suivi } = match dossier {
        Ok(dossier) => dossier,
        Err(erreur) => {
            journal!("{erreur}");
            return ExitCode::from(1);
        }
    };
    let code = code.or_else(|| {
        std::env::var("NOTE36_CODE")
            .ok()
            .filter(|c| !c.trim().is_empty())
            .map(Zeroizing::new)
    });
    let (telephone, message) = Telephone::demarrer(
        adresse,
        code.as_deref().map(|c| c.trim()),
        Arc::new(GestionnaireWindows),
    );
    let registre = match registre_telephone(Arc::new(telephone)) {
        Ok(registre) => registre,
        Err(erreur) => {
            journal!("{erreur}");
            return ExitCode::from(1);
        }
    };
    journal!(
        "{VERSION} prêt : {message} ; journal de l'IA dans « {} » (écritures non annulables depuis \
         l'application, suppression non proposée)",
        emplacement.racine().display()
    );
    session(Serveur::new(
        registre,
        suivre(Contexte::pour_telephone(emplacement), suivi),
    ))
}

fn session(mut serveur: Serveur) -> ExitCode {
    let entree = std::io::stdin().lock();
    let sortie = std::io::stdout().lock();
    match serveur.servir(entree, sortie, LIMITE_LIGNE) {
        Ok(()) => ExitCode::SUCCESS,
        Err(erreur) => {
            journal!("session interrompue : {erreur}");
            ExitCode::from(1)
        }
    }
}
