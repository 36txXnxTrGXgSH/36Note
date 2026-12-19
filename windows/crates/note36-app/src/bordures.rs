//! Redimensionnement de la fenêtre sans cadre par ses bords et ses coins.
//!
//! La fenêtre n'a plus de cadre système : une bande de [`BANDE`] points le long des bords sert
//! de poignée. Un appui du bouton principal dans cette bande est retiré des événements vus par
//! egui (aucun bouton dessous ne réagit ; un relâchement sans appui ne produit pas de clic
//! dans egui) et lance le redimensionnement natif de Windows par
//! `ViewportCommand::BeginResize`.
//!
//! La bande ne recouvre pas les boutons de fenêtre (Réduire, Agrandir, Fermer) : un appui tout
//! en haut de Fermer ferme la fenêtre. Seul le coin extrême (BANDE × BANDE) en haut à droite
//! reste une poignée de redimensionnement.

use egui::{CursorIcon, Event, PointerButton, Pos2, RawInput, Rect, ResizeDirection};

/// Largeur de la bande de redimensionnement le long des bords (points).
pub const BANDE: f32 = 5.0;

/// Longueur de la zone de coin, mesurée le long de chaque bord (points).
pub const COIN: f32 = 12.0;

/// Direction de redimensionnement pour un pointeur en `pos` dans une fenêtre `fenetre`.
/// `boutons` : zone des boutons de fenêtre, où la bande s'efface (sauf le coin extrême).
pub fn direction(pos: Pos2, fenetre: Rect, boutons: Option<Rect>) -> Option<ResizeDirection> {
    if !fenetre.expand(0.5).contains(pos) {
        return None;
    }
    let gauche = pos.x - fenetre.left();
    let droite = fenetre.right() - pos.x;
    let haut = pos.y - fenetre.top();
    let bas = fenetre.bottom() - pos.y;
    if let Some(zone) = boutons
        && zone.expand(0.5).contains(pos)
    {
        return (haut < BANDE && droite < BANDE).then_some(ResizeDirection::NorthEast);
    }
    let sur_bord = gauche < BANDE || droite < BANDE || haut < BANDE || bas < BANDE;
    if !sur_bord {
        return None;
    }
    // Près d'un coin : dans la bande d'un bord et à moins de COIN du bord perpendiculaire.
    let pres_gauche = gauche < COIN;
    let pres_droite = droite < COIN;
    let pres_haut = haut < COIN;
    let pres_bas = bas < COIN;
    Some(match (pres_haut, pres_bas, pres_gauche, pres_droite) {
        (true, _, true, _) => ResizeDirection::NorthWest,
        (true, _, _, true) => ResizeDirection::NorthEast,
        (_, true, true, _) => ResizeDirection::SouthWest,
        (_, true, _, true) => ResizeDirection::SouthEast,
        _ if haut < BANDE => ResizeDirection::North,
        _ if bas < BANDE => ResizeDirection::South,
        _ if gauche < BANDE => ResizeDirection::West,
        _ => ResizeDirection::East,
    })
}

/// Pointeur de souris à montrer pour une direction.
pub fn curseur(direction: ResizeDirection) -> CursorIcon {
    match direction {
        ResizeDirection::North => CursorIcon::ResizeNorth,
        ResizeDirection::South => CursorIcon::ResizeSouth,
        ResizeDirection::East => CursorIcon::ResizeEast,
        ResizeDirection::West => CursorIcon::ResizeWest,
        ResizeDirection::NorthEast => CursorIcon::ResizeNorthEast,
        ResizeDirection::NorthWest => CursorIcon::ResizeNorthWest,
        ResizeDirection::SouthEast => CursorIcon::ResizeSouthEast,
        ResizeDirection::SouthWest => CursorIcon::ResizeSouthWest,
    }
}

/// Suivi du pointeur et des appuis dans la bande des bords.
#[derive(Clone, Debug, Default)]
pub struct Redimensionnement {
    pointeur: Option<Pos2>,
    en_attente: Option<ResizeDirection>,
    /// Zone des boutons de fenêtre (voir [`direction`]).
    pub boutons: Option<Rect>,
}

impl Redimensionnement {
    /// Examine les événements bruts avant egui. `actif` est faux quand la fenêtre est agrandie
    /// ou en plein écran (pas de redimensionnement). Retire de `entree` l'appui principal fait
    /// dans la bande et note la direction à lancer. Le relâchement, que Windows garde souvent
    /// pour lui après un redimensionnement natif, est laissé tel quel : sans appui, egui n'en
    /// fait pas un clic.
    pub fn filtrer(&mut self, entree: &mut RawInput, fenetre: Rect, actif: bool) {
        let mut en_attente = self.en_attente;
        let mut pointeur = self.pointeur;
        let boutons = self.boutons;
        entree.events.retain(|evenement| match evenement {
            Event::PointerMoved(pos) => {
                pointeur = Some(*pos);
                true
            }
            Event::PointerGone => {
                pointeur = None;
                true
            }
            Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed: true,
                ..
            } => {
                pointeur = Some(*pos);
                match direction(*pos, fenetre, boutons).filter(|_| actif) {
                    Some(d) => {
                        en_attente = Some(d);
                        false
                    }
                    None => true,
                }
            }
            _ => true,
        });
        self.pointeur = pointeur;
        self.en_attente = en_attente;
    }

    /// Direction à lancer (une seule fois) après un appui dans la bande.
    pub fn prendre(&mut self) -> Option<ResizeDirection> {
        self.en_attente.take()
    }

    /// Direction sous le pointeur, pour choisir le curseur.
    pub fn survol(&self, fenetre: Rect, actif: bool) -> Option<ResizeDirection> {
        if !actif {
            return None;
        }
        direction(self.pointeur?, fenetre, self.boutons)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Modifiers, Vec2};

    fn fenetre() -> Rect {
        Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))
    }

    fn appui(x: f32, y: f32, pressed: bool) -> Event {
        Event::PointerButton {
            pos: Pos2::new(x, y),
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        }
    }

    #[test]
    fn bords() {
        assert_eq!(
            direction(Pos2::new(400.0, 2.0), fenetre(), None),
            Some(ResizeDirection::North)
        );
        assert_eq!(
            direction(Pos2::new(400.0, 598.0), fenetre(), None),
            Some(ResizeDirection::South)
        );
        assert_eq!(
            direction(Pos2::new(1.0, 300.0), fenetre(), None),
            Some(ResizeDirection::West)
        );
        assert_eq!(
            direction(Pos2::new(797.0, 300.0), fenetre(), None),
            Some(ResizeDirection::East)
        );
    }

    #[test]
    fn coins() {
        assert_eq!(
            direction(Pos2::new(1.0, 1.0), fenetre(), None),
            Some(ResizeDirection::NorthWest)
        );
        assert_eq!(
            direction(Pos2::new(799.0, 8.0), fenetre(), None),
            Some(ResizeDirection::NorthEast)
        );
        assert_eq!(
            direction(Pos2::new(8.0, 599.0), fenetre(), None),
            Some(ResizeDirection::SouthWest)
        );
        assert_eq!(
            direction(Pos2::new(795.0, 598.0), fenetre(), None),
            Some(ResizeDirection::SouthEast)
        );
    }

    #[test]
    fn interieur_et_exterieur() {
        assert_eq!(direction(Pos2::new(5.0, 300.0), fenetre(), None), None);
        assert_eq!(direction(Pos2::new(400.0, 300.0), fenetre(), None), None);
        assert_eq!(direction(Pos2::new(-20.0, 300.0), fenetre(), None), None);
    }

    #[test]
    fn curseurs_distincts() {
        let tous = [
            ResizeDirection::North,
            ResizeDirection::South,
            ResizeDirection::East,
            ResizeDirection::West,
            ResizeDirection::NorthEast,
            ResizeDirection::NorthWest,
            ResizeDirection::SouthEast,
            ResizeDirection::SouthWest,
        ];
        for (i, a) in tous.iter().enumerate() {
            for b in &tous[i + 1..] {
                assert_ne!(curseur(*a), curseur(*b));
            }
        }
    }

    #[test]
    fn appui_dans_la_bande_avale_et_lance() {
        let mut r = Redimensionnement::default();
        let mut entree = RawInput {
            events: vec![
                Event::PointerMoved(Pos2::new(799.0, 300.0)),
                appui(799.0, 300.0, true),
            ],
            ..Default::default()
        };
        r.filtrer(&mut entree, fenetre(), true);
        assert_eq!(entree.events.len(), 1, "l'appui est retiré, le déplacement gardé");
        assert_eq!(r.survol(fenetre(), true), Some(ResizeDirection::East));
        assert_eq!(r.prendre(), Some(ResizeDirection::East));
        assert_eq!(r.prendre(), None);
        // Le relâchement passe (egui n'en fait pas un clic), le clic suivant aussi.
        let mut entree = RawInput {
            events: vec![appui(700.0, 300.0, false)],
            ..Default::default()
        };
        r.filtrer(&mut entree, fenetre(), true);
        assert_eq!(entree.events.len(), 1);
        let mut entree = RawInput {
            events: vec![appui(400.0, 300.0, true), appui(400.0, 300.0, false)],
            ..Default::default()
        };
        r.filtrer(&mut entree, fenetre(), true);
        assert_eq!(entree.events.len(), 2);
        assert_eq!(r.prendre(), None);
    }

    #[test]
    fn fenetre_agrandie_pas_de_redimensionnement() {
        let mut r = Redimensionnement::default();
        let mut entree = RawInput {
            events: vec![appui(1.0, 1.0, true)],
            ..Default::default()
        };
        r.filtrer(&mut entree, fenetre(), false);
        assert_eq!(entree.events.len(), 1);
        assert_eq!(r.prendre(), None);
        assert_eq!(r.survol(fenetre(), false), None);
    }

    #[test]
    fn pointeur_sorti() {
        let mut r = Redimensionnement::default();
        let mut entree = RawInput {
            events: vec![Event::PointerMoved(Pos2::new(1.0, 300.0)), Event::PointerGone],
            ..Default::default()
        };
        r.filtrer(&mut entree, fenetre(), true);
        assert_eq!(r.survol(fenetre(), true), None);
    }

    #[test]
    fn la_bande_ne_couvre_pas_les_boutons() {
        // Trois boutons de 46 × 40 en haut à droite.
        let boutons = Rect::from_min_max(Pos2::new(800.0 - 3.0 * 46.0, 0.0), Pos2::new(800.0, 40.0));
        // Tout en haut de Fermer, d'Agrandir, de Réduire : pas de redimensionnement.
        for x in [777.0, 731.0, 685.0] {
            assert_eq!(direction(Pos2::new(x, 1.0), fenetre(), Some(boutons)), None);
        }
        // Bord droit le long de Fermer : rien non plus, sauf le coin extrême.
        assert_eq!(direction(Pos2::new(798.0, 20.0), fenetre(), Some(boutons)), None);
        assert_eq!(
            direction(Pos2::new(798.0, 2.0), fenetre(), Some(boutons)),
            Some(ResizeDirection::NorthEast)
        );
        // Hors des boutons, la bande du haut reste.
        assert_eq!(
            direction(Pos2::new(400.0, 2.0), fenetre(), Some(boutons)),
            Some(ResizeDirection::North)
        );
        assert_eq!(
            direction(Pos2::new(798.0, 60.0), fenetre(), Some(boutons)),
            Some(ResizeDirection::East)
        );
        // L'appui en haut de Fermer arrive à egui (il ferme la fenêtre).
        let mut r = Redimensionnement {
            boutons: Some(boutons),
            ..Default::default()
        };
        let mut entree = RawInput {
            events: vec![appui(777.0, 1.0, true)],
            ..Default::default()
        };
        r.filtrer(&mut entree, fenetre(), true);
        assert_eq!(entree.events.len(), 1);
        assert_eq!(r.prendre(), None);
    }
}
