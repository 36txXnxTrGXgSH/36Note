//! Longues suites au hasard : des dizaines de gestes et de synchronisations sur deux à quatre
//! appareils, coupures comprises, puis on vérifie qu'aucun texte ne s'est perdu ni dédoublé et que
//! tout le monde a les mêmes notes.
//!
//! Chaque suite vient d'une graine, affichée en cas d'échec ; elle est alors raccourcie toute
//! seule, tant qu'elle échoue de la même façon. Réglages, par variables d'environnement :
//! `NOTE36_SUITES` (nombre de suites), `NOTE36_ACTIONS` (longueur au plus), `NOTE36_GRAINE` (première
//! graine), `NOTE36_FILS`, `NOTE36_TOPOLOGIE` (son rang), `NOTE36_ECHECS` (échecs montrés). Par défaut,
//! quelques suites courtes ; après un changement du moteur, en lancer des milliers de 100 actions.

mod gestes;
mod monde;

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

use super::*;
use gestes::{Geste, Hasard, meme_nom};
use monde::{Action, Coupure, Echec, Moment, Monde, Passe, Reglages, Topologie, Touche};

struct Suite {
    topologie: Topologie,
    reglages: Reglages,
    actions: Vec<Action>,
}

/// La suite d'une graine : `longueur` actions au plus, terminées par un repos. Sans `topologie`, une
/// graine sur six pour chacune.
fn tirer(graine: u64, topologie: Option<Topologie>, longueur: usize) -> Suite {
    let mut h = Hasard(graine);
    let topologie =
        topologie.unwrap_or(Topologie::TOUTES[(graine % Topologie::TOUTES.len() as u64) as usize]);
    let reglages = Reglages {
        telephones_a_jour: !h.une_fois_sur(4),
        cache_garde: h.une_fois_sur(10),
    };
    let mut n = 0;
    let mut touche = |h: &mut Hasard| {
        n += 1;
        Touche {
            n,
            appareil: h.tirer() as u32,
            geste: Geste::au_hasard(h),
            a: h.tirer() as u32,
            b: h.tirer() as u32,
        }
    };
    let mut actions = Vec::new();
    // Quelques notes communes, sans quoi rien ne peut diverger.
    for geste in [
        Geste::CreerDossier,
        Geste::CreerNote,
        Geste::CreerNote,
        Geste::CreerNote,
    ] {
        actions.push(Action::Touche(Touche {
            geste,
            ..touche(&mut h)
        }));
    }
    actions.push(Action::Repos(h.tirer() as u32));
    let courte = longueur * 3 / 10;
    let longueur = courte + h.jusqu_a(longueur - courte + 1);
    let repos_tous_les = 8 + h.jusqu_a(30);
    while actions.len() < longueur {
        if h.une_fois_sur(15) {
            actions.extend(jumelles(&mut h, &mut touche).map(Action::Touche));
        }
        let action = match h.jusqu_a(100) {
            0..=57 => Action::Touche(touche(&mut h)),
            58..=87 => Action::Passe(passe(&mut h, &mut touche)),
            88..=95 => Action::Nuage {
                copie: h.tirer() as u32,
                combien: 1 + h.jusqu_a(8),
                tirage: h.tirer() as u32,
            },
            96 | 97 => Action::Fermer(h.tirer() as u32),
            _ => Action::Reinstaller {
                telephone: h.tirer() as u32,
                sauvegarde: h.une_fois_sur(2),
            },
        };
        actions.push(action);
        if h.une_fois_sur(repos_tous_les) {
            actions.push(Action::Repos(h.tirer() as u32));
        }
    }
    actions.push(Action::Repos(h.tirer() as u32));
    Suite {
        topologie,
        reglages,
        actions,
    }
}

/// La même note, ou le même dossier, créée sur deux appareils chacun de son côté.
fn jumelles(h: &mut Hasard, touche: &mut impl FnMut(&mut Hasard) -> Touche) -> [Touche; 2] {
    let geste = if h.une_fois_sur(3) {
        Geste::CreerDossier
    } else {
        Geste::CreerNote
    };
    let mut premiere = Touche { geste, ..touche(h) };
    premiere.b -= premiere.b % 3;
    let mut seconde = Touche {
        appareil: premiere.appareil.wrapping_add(1),
        a: premiere.a,
        geste,
        ..touche(h)
    };
    while !meme_nom(premiere.b, seconde.b) {
        seconde.b = h.tirer() as u32;
    }
    [premiere, seconde]
}

fn passe(h: &mut Hasard, touche: &mut impl FnMut(&mut Hasard) -> Touche) -> Passe {
    let coupure = match h.jusqu_a(20) {
        0..=2 => Coupure::Requete(1 + h.jusqu_a(8), h.une_fois_sur(2)),
        3..=5 => Coupure::Ecriture(h.jusqu_a(9)),
        6 => Coupure::AvantEnvoi,
        7 => Coupure::ApresEnvoi,
        8 => Coupure::AvantConclusion,
        9 => Coupure::AvantRegistre,
        _ => Coupure::Aucune,
    };
    let mut pendant = Vec::new();
    while h.une_fois_sur(4) {
        let moment = match h.jusqu_a(4) {
            0 => Moment::Revue,
            1 => Moment::Image,
            2 => Moment::Envoi,
            _ => Moment::Choix,
        };
        pendant.push((moment, touche(h)));
    }
    Passe {
        lien: h.tirer() as u32,
        fond: h.une_fois_sur(3),
        confirmer: !h.une_fois_sur(3),
        choix: h.tirer() as u32,
        plus_tard: h.jusqu_a(4) as u32,
        fermes: h.une_fois_sur(4),
        coupure,
        pendant,
        paquet: if h.une_fois_sur(3) { 3 } else { PAQUET_MAX },
    }
}

/// Ce qu'ont donné des suites.
#[derive(Debug, Default)]
struct Bilan {
    synchronisations: usize,
    /// Nombre de suites, par tours avant le calme.
    tours: BTreeMap<usize, usize>,
    reunions: usize,
    mots_de_passe_retires: usize,
    dossiers_vides: usize,
    textes_mis_de_cote: usize,
}

fn jouer(suite: &Suite, actions: &[Action], journal: Option<&mut Vec<String>>) -> Result<Bilan, Echec> {
    let monde = Monde::nouveau(suite.topologie, suite.reglages, journal.is_some());
    let issue = catch_unwind(AssertUnwindSafe(|| {
        actions.iter().try_for_each(|action| monde.jouer(action))
    }));
    if let Some(journal) = journal {
        journal.append(&mut monde.journal.borrow_mut());
    }
    match issue {
        Ok(Ok(())) => Ok(Bilan {
            synchronisations: monde.passes.get(),
            tours: BTreeMap::from([(monde.tours.get(), 1)]),
            reunions: monde.reunis.get(),
            mots_de_passe_retires: monde.mots_de_passe_retires.get(),
            dossiers_vides: monde.vides.get(),
            textes_mis_de_cote: monde.mis_de_cote.borrow().len(),
        }),
        Ok(Err(echec)) => Err(echec),
        Err(panique) => {
            let texte = (panique.downcast_ref::<String>().cloned())
                .or_else(|| panique.downcast_ref::<&str>().map(|t| (*t).to_owned()));
            Err(Echec {
                sorte: "panique",
                detail: texte.unwrap_or_default(),
            })
        }
    }
}

/// Retire tout ce qui n'est pas nécessaire à l'échec.
fn raccourcir(suite: &Suite, sorte: &str) -> Vec<Action> {
    let mut actions = suite.actions.clone();
    let echoue = |actions: &[Action]| matches!(jouer(suite, actions, None), Err(e) if e.sorte == sorte);
    let mut taille = actions.len() / 2;
    while taille > 0 {
        let mut debut = 0;
        let mut retire = false;
        while debut < actions.len() {
            let mut essai = actions.clone();
            essai.drain(debut..(debut + taille).min(actions.len()));
            if echoue(&essai) {
                actions = essai;
                retire = true;
            } else {
                debut += taille;
            }
        }
        if !retire || taille > 1 {
            taille /= 2;
        }
    }
    // Puis ce qui complique une synchronisation.
    for rang in 0..actions.len() {
        let Action::Passe(passe) = actions[rang].clone() else {
            continue;
        };
        let simples: [&dyn Fn(&mut Passe); 7] = [
            &|p| p.pendant.clear(),
            &|p| p.coupure = Coupure::Aucune,
            &|p| p.fond = false,
            &|p| p.confirmer = true,
            &|p| p.plus_tard = 0,
            &|p| p.fermes = false,
            &|p| p.paquet = PAQUET_MAX,
        ];
        let mut garde = passe;
        for simplifier in simples {
            let mut essai = garde.clone();
            simplifier(&mut essai);
            if essai != garde {
                let mut suite = actions.clone();
                suite[rang] = Action::Passe(essai.clone());
                if echoue(&suite) {
                    garde = essai;
                    actions = suite;
                }
            }
        }
    }
    actions
}

fn montrer(graine: u64, suite: &Suite, echec: &Echec) -> String {
    let actions = raccourcir(suite, echec.sorte);
    let mut journal = Vec::new();
    let fin = jouer(suite, &actions, Some(&mut journal));
    let fin = fin.err().map_or(
        format!(
            "ne se reproduit pas à coup sûr : {} : {}",
            echec.sorte, echec.detail
        ),
        |e| format!("{} : {}", e.sorte, e.detail),
    );
    format!(
        "graine {graine}, {:?}, {:?}, {} actions sur {}\n{fin}\n{}\n",
        suite.topologie,
        suite.reglages,
        actions.len(),
        suite.actions.len(),
        journal.join("\n")
    )
}

pub(super) fn reglage(nom: &str, defaut: u64) -> u64 {
    (std::env::var(nom).ok().and_then(|v| v.parse().ok())).unwrap_or(defaut)
}

#[test]
fn longues_suites_au_hasard() {
    let (nombre, premiere) = (reglage("NOTE36_SUITES", 12), reglage("NOTE36_GRAINE", 1));
    let longueur = reglage("NOTE36_ACTIONS", 30) as usize;
    let echecs_max = reglage("NOTE36_ECHECS", 3) as usize;
    let topologie = std::env::var("NOTE36_TOPOLOGIE").ok().map(|rang| {
        let rang: usize = rang.parse().unwrap();
        Topologie::TOUTES[rang]
    });
    let prochaine = AtomicU64::new(premiere);
    let bilan: Mutex<Bilan> = Mutex::default();
    let echecs: Mutex<Vec<String>> = Mutex::default();
    let sortes: Mutex<BTreeMap<String, usize>> = Mutex::default();
    let debut = Instant::now();
    std::thread::scope(|fils| {
        for _ in 0..reglage("NOTE36_FILS", 4) {
            fils.spawn(|| {
                loop {
                    let graine = prochaine.fetch_add(1, Ordering::Relaxed);
                    if graine >= premiere + nombre {
                        break;
                    }
                    let suite = tirer(graine, topologie, longueur);
                    match jouer(&suite, &suite.actions, None) {
                        Ok(fait) => {
                            let mut bilan = bilan.lock().unwrap();
                            bilan.synchronisations += fait.synchronisations;
                            bilan.reunions += fait.reunions;
                            bilan.mots_de_passe_retires += fait.mots_de_passe_retires;
                            bilan.dossiers_vides += fait.dossiers_vides;
                            bilan.textes_mis_de_cote += fait.textes_mis_de_cote;
                            for (tours, n) in fait.tours {
                                *bilan.tours.entry(tours).or_default() += n;
                            }
                        }
                        Err(echec) => {
                            let cle = format!("{} ({:?}) graine {graine}", echec.sorte, suite.topologie);
                            let rang = {
                                let mut sortes = sortes.lock().unwrap();
                                *sortes.entry(cle).or_default() += 1;
                                sortes.len()
                            };
                            if rang <= echecs_max {
                                let texte = montrer(graine, &suite, &echec);
                                echecs.lock().unwrap().push(texte);
                            }
                        }
                    }
                }
            });
        }
    });
    let sortes = sortes.into_inner().unwrap();
    println!(
        "{nombre} suites de {longueur} actions au plus depuis la graine {premiere}, en {:.1} s ; échecs : {} ; {:?}",
        debut.elapsed().as_secs_f32(),
        sortes.len(),
        bilan.into_inner().unwrap()
    );
    let echecs = echecs.into_inner().unwrap();
    assert!(
        sortes.is_empty(),
        "{} suites en échec\n{}\n\n{}",
        sortes.len(),
        sortes.keys().cloned().collect::<Vec<_>>().join("\n"),
        echecs.join("\n\n")
    );
}
