//! Taille et position de la fenêtre, mémorisées **par mode**.
//!
//! On s'appuie sur la persistance d'eframe, qui sait restaurer une fenêtre au lancement et la
//! ramener sur un écran existant (sous Windows, une position hors des écrans actuels est
//! recalée sur l'écran principal : `WindowSettings::clamp_position_to_monitors` d'egui-winit).
//!
//! Chaque mode a son propre fichier d'interface (`<données>/interface/<mode>.ron`), lu par eframe
//! au lancement dans ce mode. Le processus écrit lui-même la clé `window` (même format que
//! `egui_winit::WindowSettings`) :
//! - pour le mode de lancement, dans le stockage eframe (`App::save`) ;
//! - pour l'autre mode (après une bascule), directement dans le fichier de cet autre mode,
//!   par l'écriture atomique du magasin (`note36_core::magasin::ecrire_atomique` : temporaire à
//!   nom unique `<nom>-<uuid>.tmp`, puis renommage avec reprises).
//!
//! À la bascule, la fenêtre prend la géométrie mémorisée du mode d'arrivée
//! ([`commandes_vers`]) : la vue rapide reste compacte, la vue complète reste grande.
//!
//! Ainsi deux processus (les deux raccourcis) ont chacun leur fichier et une bascule ne mélange
//! pas les géométries.

use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use egui::{Pos2, Vec2, ViewportCommand, ViewportInfo};
use note36_core::magasin::ecrire_atomique;
use serde::{Deserialize, Serialize};

use crate::mode::Mode;

/// Clé utilisée par eframe pour la géométrie de la fenêtre dans son stockage.
pub const CLE_FENETRE: &str = "window";

/// Miroir de `egui_winit::WindowSettings` (mêmes champs, même format RON), dont les champs ne
/// sont pas publics.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Geometrie {
    /// Position du contenu de la fenêtre, en pixels physiques.
    pub inner_position_pixels: Option<Pos2>,
    /// Position du cadre de la fenêtre, en pixels physiques (c'est elle que Windows restaure).
    pub outer_position_pixels: Option<Pos2>,
    /// Plein écran.
    pub fullscreen: bool,
    /// Agrandie.
    pub maximized: bool,
    /// Taille du contenu, en points egui.
    pub inner_size_points: Option<Vec2>,
}

impl Geometrie {
    /// Géométrie actuelle de la fenêtre d'après les informations d'egui.
    ///
    /// `pixels_par_point` est celui du contexte egui (échelle Windows × zoom). Une fenêtre
    /// réduite ne change rien (Windows la place hors écran) ; une fenêtre agrandie ou en plein
    /// écran garde la position et la taille « normales » précédentes, pour que « Restaurer »
    /// retrouve la bonne taille au lancement suivant.
    pub fn depuis_viewport(
        info: &ViewportInfo,
        pixels_par_point: f32,
        precedente: Option<Geometrie>,
    ) -> Option<Geometrie> {
        if info.minimized == Some(true) {
            return precedente;
        }
        let maximized = info.maximized == Some(true);
        let fullscreen = info.fullscreen == Some(true);
        if maximized || fullscreen {
            let mut g = precedente.unwrap_or_default();
            g.maximized = maximized;
            g.fullscreen = fullscreen;
            return Some(g);
        }
        let interieur = info.inner_rect?;
        let exterieur = info.outer_rect.unwrap_or(interieur);
        Some(Geometrie {
            inner_position_pixels: Some(arrondir(interieur.min.to_vec2() * pixels_par_point)),
            outer_position_pixels: Some(arrondir(exterieur.min.to_vec2() * pixels_par_point)),
            fullscreen: false,
            maximized: false,
            inner_size_points: Some(interieur.size()),
        })
    }

    /// Complète une géométrie sans taille (fenêtre agrandie dès le premier lancement) : eframe
    /// n'applique « agrandie » que si une taille est connue.
    pub fn avec_taille_par_defaut(mut self, mode: Mode) -> Self {
        if self.inner_size_points.is_none() {
            self.inner_size_points = Some(mode.taille_initiale());
        }
        self
    }

    /// Texte RON, tel qu'eframe l'enregistre sous la clé [`CLE_FENETRE`].
    pub fn en_ron(&self) -> Option<String> {
        ron::ser::to_string(self).ok()
    }

    /// Relit le texte RON d'eframe ; `None` s'il est illisible.
    pub fn depuis_ron(texte: &str) -> Option<Geometrie> {
        ron::from_str(texte).ok()
    }
}

fn arrondir(v: Vec2) -> Pos2 {
    Pos2::new(v.x.round(), v.y.round())
}

/// Fichier d'interface eframe d'un mode, dans le dossier de données.
pub fn fichier_interface(dossier_donnees: &Path, mode: Mode) -> PathBuf {
    dossier_donnees
        .join("interface")
        .join(format!("{}.ron", mode.cle()))
}

/// Lit la géométrie enregistrée dans un fichier d'interface eframe.
pub fn lire_fichier(chemin: &Path) -> Option<Geometrie> {
    let carte = lire_carte(chemin).ok()?;
    Geometrie::depuis_ron(carte.get(CLE_FENETRE)?)
}

/// Écrit la géométrie dans un fichier d'interface eframe en gardant ses autres clés (mémoire
/// d'egui…). Écriture atomique du magasin : temporaire à nom unique puis renommage, donc deux
/// écritures simultanées ne se gênent pas (la dernière arrivée l'emporte).
pub fn ecrire_fichier(chemin: &Path, geometrie: &Geometrie) -> io::Result<()> {
    // Un fichier illisible est remplacé : il ne contient que de l'état d'interface.
    let mut carte = lire_carte(chemin).unwrap_or_default();
    let texte = geometrie
        .en_ron()
        .ok_or_else(|| io::Error::other("géométrie non sérialisable"))?;
    carte.insert(CLE_FENETRE.to_owned(), texte);
    let contenu =
        ron::ser::to_string_pretty(&carte, ron::ser::PrettyConfig::default()).map_err(io::Error::other)?;
    if let Some(parent) = chemin.parent() {
        fs::create_dir_all(parent)?;
    }
    ecrire_atomique(chemin, contenu.as_bytes()).map_err(io::Error::other)
}

/// Commandes de fenêtre qui donnent à la fenêtre la géométrie `cible` (celle du mode d'arrivée
/// d'une bascule). `agrandie` : état actuel de la fenêtre ; `pixels_par_point` : celui du
/// contexte egui (les positions mémorisées sont en pixels physiques, les commandes en points).
///
/// Une cible agrandie reçoit d'abord sa taille « normale », pour que « Restaurer » retrouve la
/// taille de ce mode et non celle de l'autre.
pub fn commandes_vers(cible: &Geometrie, agrandie: bool, pixels_par_point: f32) -> Vec<ViewportCommand> {
    if cible.maximized && agrandie {
        return Vec::new();
    }
    let mut commandes = Vec::new();
    if agrandie {
        commandes.push(ViewportCommand::Maximized(false));
    }
    if let Some(taille) = cible.inner_size_points {
        commandes.push(ViewportCommand::InnerSize(taille));
    }
    if let Some(position) = cible.outer_position_pixels
        && pixels_par_point > 0.0
    {
        commandes.push(ViewportCommand::OuterPosition(Pos2::new(
            position.x / pixels_par_point,
            position.y / pixels_par_point,
        )));
    }
    if cible.maximized {
        commandes.push(ViewportCommand::Maximized(true));
    }
    commandes
}

/// Vrai quand la fenêtre a atteint la géométrie `cible` demandée par [`commandes_vers`] (taille
/// à un point près, ou état agrandi).
pub fn atteinte(cible: &Geometrie, info: &ViewportInfo) -> bool {
    if cible.maximized {
        return info.maximized == Some(true);
    }
    if info.maximized == Some(true) || info.minimized == Some(true) {
        return false;
    }
    match (cible.inner_size_points, info.inner_rect) {
        (Some(taille), Some(rect)) => (rect.size() - taille).abs().max_elem() <= 1.0,
        (None, _) => true,
        (Some(_), None) => false,
    }
}

fn lire_carte(chemin: &Path) -> io::Result<HashMap<String, String>> {
    let texte = fs::read_to_string(chemin)?;
    ron::from_str(&texte).map_err(io::Error::other)
}

/// Dernière géométrie connue de chaque mode pendant la vie du processus.
#[derive(Clone, Debug, Default)]
pub struct GeometriesParMode {
    courantes: [Option<Geometrie>; Mode::TOUS.len()],
    /// Dernière valeur écrite dans le fichier de l'autre mode, pour ne pas le réécrire en boucle.
    ecrites: [Option<Geometrie>; Mode::TOUS.len()],
}

impl GeometriesParMode {
    /// Géométrie connue pour un mode.
    pub fn de(&self, mode: Mode) -> Option<Geometrie> {
        self.courantes[mode.indice()]
    }

    /// Note la géométrie actuelle de la fenêtre pour le mode affiché.
    pub fn noter(&mut self, mode: Mode, info: &ViewportInfo, pixels_par_point: f32) {
        let i = mode.indice();
        self.courantes[i] = Geometrie::depuis_viewport(info, pixels_par_point, self.courantes[i]);
    }

    /// Fixe directement la géométrie d'un mode (géométrie relue au lancement, tests).
    pub fn fixer(&mut self, mode: Mode, geometrie: Geometrie) {
        self.courantes[mode.indice()] = Some(geometrie);
    }

    /// Géométrie relue dans le fichier d'un mode : connue, et déjà écrite (rien à réécrire tant
    /// qu'elle ne change pas).
    pub fn fixer_relue(&mut self, mode: Mode, geometrie: Geometrie) {
        self.courantes[mode.indice()] = Some(geometrie);
        self.ecrites[mode.indice()] = Some(geometrie);
    }

    /// Géométrie à écrire dans le fichier d'un mode qui n'est pas celui du lancement, si elle a
    /// changé depuis la dernière écriture. La marque comme écrite.
    pub fn a_ecrire(&mut self, mode: Mode) -> Option<Geometrie> {
        let i = mode.indice();
        let courante = self.courantes[i]?;
        if self.ecrites[i] == Some(courante) {
            return None;
        }
        self.ecrites[i] = Some(courante);
        Some(courante)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::Rect;

    fn info(x: f32, y: f32, l: f32, h: f32) -> ViewportInfo {
        let rect = Rect::from_min_size(Pos2::new(x, y), Vec2::new(l, h));
        ViewportInfo {
            inner_rect: Some(rect),
            outer_rect: Some(rect),
            minimized: Some(false),
            maximized: Some(false),
            fullscreen: Some(false),
            ..Default::default()
        }
    }

    fn dossier_de_test(nom: &str) -> PathBuf {
        let dossier = std::env::temp_dir().join(format!("36note-test-{}-{}", nom, std::process::id()));
        let _ = fs::remove_dir_all(&dossier);
        dossier
    }

    #[test]
    fn geometrie_normale_en_pixels_physiques() {
        // Échelle Windows 150 % : 1 point = 1,5 pixel.
        let g = Geometrie::depuis_viewport(&info(100.0, 50.0, 800.0, 600.0), 1.5, None).unwrap();
        assert_eq!(g.outer_position_pixels, Some(Pos2::new(150.0, 75.0)));
        assert_eq!(g.inner_size_points, Some(Vec2::new(800.0, 600.0)));
        assert!(!g.maximized && !g.fullscreen);
    }

    #[test]
    fn reduite_ne_change_rien() {
        let avant = Geometrie::depuis_viewport(&info(10.0, 10.0, 500.0, 400.0), 1.0, None);
        let mut reduite = info(-32000.0, -32000.0, 160.0, 28.0);
        reduite.minimized = Some(true);
        assert_eq!(Geometrie::depuis_viewport(&reduite, 1.0, avant), avant);
        assert_eq!(Geometrie::depuis_viewport(&reduite, 1.0, None), None);
    }

    #[test]
    fn agrandie_garde_la_taille_normale() {
        let avant = Geometrie::depuis_viewport(&info(10.0, 20.0, 500.0, 400.0), 1.0, None);
        let mut agrandie = info(0.0, 0.0, 1920.0, 1040.0);
        agrandie.maximized = Some(true);
        let g = Geometrie::depuis_viewport(&agrandie, 1.0, avant).unwrap();
        assert!(g.maximized);
        assert_eq!(g.inner_size_points, Some(Vec2::new(500.0, 400.0)));
        assert_eq!(g.outer_position_pixels, Some(Pos2::new(10.0, 20.0)));
    }

    #[test]
    fn agrandie_sans_precedente_recoit_une_taille() {
        let mut agrandie = info(0.0, 0.0, 1920.0, 1040.0);
        agrandie.maximized = Some(true);
        let g = Geometrie::depuis_viewport(&agrandie, 1.0, None).unwrap();
        assert_eq!(g.inner_size_points, None);
        let g = g.avec_taille_par_defaut(Mode::Rapide);
        assert_eq!(g.inner_size_points, Some(Mode::Rapide.taille_initiale()));
        assert!(g.maximized);
    }

    #[test]
    fn format_ron_compatible_eframe() {
        // Texte tel qu'eframe 0.32 l'écrit pour `egui_winit::WindowSettings`.
        let texte = "(inner_position_pixels:Some((x:108.0,y:139.0)),outer_position_pixels:Some((x:100.0,\
                     y:100.0)),fullscreen:false,maximized:true,inner_size_points:Some((x:800.0,y:600.0)))";
        let g = Geometrie::depuis_ron(texte).unwrap();
        assert_eq!(g.outer_position_pixels, Some(Pos2::new(100.0, 100.0)));
        assert!(g.maximized);
        // Aller-retour.
        let relu = Geometrie::depuis_ron(&g.en_ron().unwrap()).unwrap();
        assert_eq!(relu, g);
        // Champs manquants : valeurs par défaut (comme `#[serde(default)]` d'egui-winit).
        assert_eq!(Geometrie::depuis_ron("()"), Some(Geometrie::default()));
        assert_eq!(Geometrie::depuis_ron("pas du ron"), None);
    }

    #[test]
    fn un_fichier_par_mode() {
        let dossier = Path::new("donnees");
        assert_ne!(
            fichier_interface(dossier, Mode::Complete),
            fichier_interface(dossier, Mode::Rapide)
        );
        assert!(fichier_interface(dossier, Mode::Rapide).ends_with("interface/rapide.ron"));
    }

    #[test]
    fn ecriture_garde_les_autres_cles() {
        let dossier = dossier_de_test("geometrie");
        let chemin = fichier_interface(&dossier, Mode::Rapide);
        fs::create_dir_all(chemin.parent().unwrap()).unwrap();
        fs::write(&chemin, "{\"egui\": \"(memoire)\"}").unwrap();

        let g = Geometrie::depuis_viewport(&info(30.0, 40.0, 640.0, 480.0), 2.0, None).unwrap();
        ecrire_fichier(&chemin, &g).unwrap();
        assert_eq!(lire_fichier(&chemin), Some(g));
        let carte = lire_carte(&chemin).unwrap();
        assert_eq!(carte.get("egui").map(String::as_str), Some("(memoire)"));
        // Aucun temporaire laissé derrière.
        let restes: Vec<_> = fs::read_dir(chemin.parent().unwrap())
            .unwrap()
            .filter_map(Result::ok)
            .filter(|e| e.file_name().to_string_lossy().ends_with(".tmp"))
            .collect();
        assert!(restes.is_empty());

        // Fichier absent puis fichier abîmé : on écrit quand même.
        let autre = fichier_interface(&dossier, Mode::Complete);
        assert_eq!(lire_fichier(&autre), None);
        fs::write(&autre, "{{{").unwrap();
        ecrire_fichier(&autre, &g).unwrap();
        assert_eq!(lire_fichier(&autre), Some(g));
        let _ = fs::remove_dir_all(&dossier);
    }

    #[test]
    fn geometries_par_mode_independantes() {
        let mut g = GeometriesParMode::default();
        g.noter(Mode::Complete, &info(0.0, 0.0, 1000.0, 700.0), 1.0);
        g.noter(Mode::Rapide, &info(50.0, 50.0, 600.0, 400.0), 1.0);
        assert_eq!(
            g.de(Mode::Complete).unwrap().inner_size_points,
            Some(Vec2::new(1000.0, 700.0))
        );
        assert_eq!(
            g.de(Mode::Rapide).unwrap().inner_size_points,
            Some(Vec2::new(600.0, 400.0))
        );
        // N'écrit qu'une fois tant que rien ne change.
        assert!(g.a_ecrire(Mode::Rapide).is_some());
        assert!(g.a_ecrire(Mode::Rapide).is_none());
        g.noter(Mode::Rapide, &info(60.0, 50.0, 600.0, 400.0), 1.0);
        assert!(g.a_ecrire(Mode::Rapide).is_some());
    }

    #[test]
    fn ecritures_simultanees_sans_echec() {
        let dossier = dossier_de_test("simultanees");
        let chemin = fichier_interface(&dossier, Mode::Complete);
        let fils: Vec<_> = (0..8)
            .map(|n| {
                let chemin = chemin.clone();
                std::thread::spawn(move || {
                    let g = Geometrie {
                        inner_size_points: Some(Vec2::new(600.0 + n as f32, 400.0)),
                        ..Default::default()
                    };
                    (0..10).try_for_each(|_| ecrire_fichier(&chemin, &g))
                })
            })
            .collect();
        for fil in fils {
            fil.join().unwrap().unwrap();
        }
        // Le fichier est lisible et contient l'une des géométries écrites.
        let lue = lire_fichier(&chemin).unwrap();
        let largeur = lue.inner_size_points.unwrap().x;
        assert!((600.0..608.0).contains(&largeur));
        let restes = fs::read_dir(chemin.parent().unwrap())
            .unwrap()
            .filter_map(Result::ok)
            .filter(|e| e.file_name().to_string_lossy().ends_with(".tmp"))
            .count();
        assert_eq!(restes, 0);
        let _ = fs::remove_dir_all(&dossier);
    }

    #[test]
    fn commandes_vers_une_fenetre_normale() {
        let cible = Geometrie {
            outer_position_pixels: Some(Pos2::new(300.0, 150.0)),
            inner_size_points: Some(Vec2::new(760.0, 520.0)),
            ..Default::default()
        };
        // Échelle 150 % : 300 px = 200 points.
        assert_eq!(
            commandes_vers(&cible, false, 1.5),
            vec![
                ViewportCommand::InnerSize(Vec2::new(760.0, 520.0)),
                ViewportCommand::OuterPosition(Pos2::new(200.0, 100.0)),
            ]
        );
        // Depuis une fenêtre agrandie : on la restaure d'abord.
        assert_eq!(
            commandes_vers(&cible, true, 1.0)[0],
            ViewportCommand::Maximized(false)
        );
    }

    #[test]
    fn commandes_vers_une_fenetre_agrandie() {
        let cible = Geometrie {
            inner_size_points: Some(Vec2::new(1200.0, 760.0)),
            maximized: true,
            ..Default::default()
        };
        assert_eq!(
            commandes_vers(&cible, false, 1.0),
            vec![
                ViewportCommand::InnerSize(Vec2::new(1200.0, 760.0)),
                ViewportCommand::Maximized(true),
            ]
        );
        assert!(commandes_vers(&cible, true, 1.0).is_empty());
    }

    #[test]
    fn geometrie_atteinte() {
        let cible = Geometrie {
            inner_size_points: Some(Vec2::new(760.0, 520.0)),
            ..Default::default()
        };
        assert!(!atteinte(&cible, &info(0.0, 0.0, 1200.0, 760.0)));
        assert!(atteinte(&cible, &info(10.0, 10.0, 760.5, 519.5)));
        let agrandie = Geometrie {
            maximized: true,
            ..cible
        };
        assert!(!atteinte(&agrandie, &info(0.0, 0.0, 760.0, 520.0)));
        let mut i = info(0.0, 0.0, 1920.0, 1040.0);
        i.maximized = Some(true);
        assert!(atteinte(&agrandie, &i));
        assert!(!atteinte(&cible, &i));
    }
}
