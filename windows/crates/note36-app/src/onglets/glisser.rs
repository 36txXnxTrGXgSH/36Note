//! Glisser flottant des onglets (FR-133), commun aux notes rapides et aux sections de la vue
//! complète : l'onglet saisi flotte sous la souris (ombre, légère élévation), les autres glissent
//! en douceur pour lui faire place, et il se pose avec une transition au lâcher. Échap ou un
//! lâcher hors de la barre annulent. L'ordre enregistré ne change qu'au lâcher : pendant le
//! glisser, seul l'**aperçu** ([`ordre_apercu`]) bouge.

use egui::{
    Context, CornerRadius, Event, Id, Key, LayerId, Modifiers, Order, Painter, Pos2, Rect, Shadow, Ui,
};

/// Durée des glissements et de la pose (secondes) : 150 ms au plus (FR-133).
pub const DUREE: f32 = 0.12;
/// Élévation de l'onglet saisi au-dessus de sa rangée (points).
pub const ELEVATION: f32 = 2.0;
/// Marge autour de la barre dans laquelle un lâcher compte encore (points).
pub const MARGE_LACHER: f32 = 8.0;

/// Ordre affiché pendant le glisser : l'onglet `de` posé à la place `vers` (indices de l'ordre
/// enregistré). Même règle que `Onglets::deplacer` et `selection::reordonner`.
pub fn ordre_apercu(n: usize, de: usize, vers: usize) -> Vec<usize> {
    let mut ordre: Vec<usize> = (0..n).collect();
    if de < n {
        let saisi = ordre.remove(de);
        ordre.insert(vers.min(n - 1), saisi);
    }
    ordre
}

/// Place visée par l'onglet flottant de centre `centre`, parmi les autres onglets `autres` (dans
/// l'ordre affiché, sans l'onglet saisi) : le nombre de ceux qui le précèdent dans le sens de
/// lecture (rangée au-dessus, ou même rangée et centre plus à gauche). Sans oscillation : quand
/// la place change, les autres onglets s'écartent dans le sens qui confirme le choix.
pub fn place_visee(centre: Pos2, autres: &[Rect]) -> usize {
    autres.iter().filter(|r| precede(r, centre)).count()
}

fn precede(r: &Rect, p: Pos2) -> bool {
    if p.y >= r.bottom() {
        true
    } else if p.y < r.top() {
        false
    } else {
        r.center().x < p.x
    }
}

/// Échap pendant un glisser : rend vrai si elle a été pressée, et la consomme (elle ne ferme rien
/// d'autre). Lue dans les événements bruts : le glisser-déposer d'egui la consomme déjà pour lui
/// quand un objet est porté (onglets de sections).
pub fn echap(ui: &Ui) -> bool {
    ui.input_mut(|i| {
        i.consume_key(Modifiers::NONE, Key::Escape);
        i.raw.events.iter().any(|e| {
            matches!(
                e,
                Event::Key {
                    key: Key::Escape,
                    pressed: true,
                    ..
                }
            )
        })
    })
}

/// Fenêtre quittée (Alt+Tab…) pendant un glisser : le relâchement du bouton ira à une autre
/// fenêtre, et egui croirait le bouton enfoncé jusqu'au prochain clic. Le glisser est annulé,
/// comme par Échap (même règle que le glisser d'une image, `redaction::image_vue`).
pub fn fenetre_quittee(ui: &Ui) -> bool {
    ui.input(|i| i.events.iter().any(|e| matches!(e, Event::WindowFocused(false))))
}

/// Fin du glisser : relâchement du bouton **principal** seulement. Un clic droit ou du milieu
/// pendant le glisser ne pose rien (egui arrête son propre glisser au premier relâchement de
/// n'importe quel bouton, d'où un état tenu à part).
pub fn lache(ui: &Ui) -> bool {
    ui.input(|i| i.pointer.primary_released())
}

/// Le lâcher à `pointeur` compte-t-il (dans la barre `barre`, à [`MARGE_LACHER`] près) ?
pub fn lacher_dans(barre: Rect, pointeur: Option<Pos2>) -> bool {
    pointeur.is_some_and(|p| barre.expand(MARGE_LACHER).contains(p))
}

/// Valeur animée vers `cible` en [`DUREE`] ; sans `animer`, `cible` tout de suite (et notée,
/// pour que la prochaine animation parte de là).
pub fn anime(ctx: &Context, id: Id, cible: f32, animer: bool) -> f32 {
    if animer {
        ctx.animate_value_with_time(id, cible, DUREE)
    } else {
        ctx.animate_value_with_time(id, cible, 0.0);
        cible
    }
}

/// Peintre de l'onglet flottant : un calque au-dessus de tout (fenêtres et listes comprises),
/// pour qu'il ne soit coupé par rien.
pub fn peintre_flottant(ctx: &Context) -> Painter {
    ctx.layer_painter(LayerId::new(Order::Tooltip, Id::new("onglet-flottant")))
}

/// Ombre portée de l'onglet flottant : la couleur de l'ombre des menus et fenêtres d'egui
/// (aucune couleur littérale hors du thème), plus courte et centrée sous l'onglet.
pub fn ombre(ctx: &Context, peintre: &Painter, rect: Rect, arrondi: CornerRadius) {
    let ombre = Shadow {
        offset: [0, 3],
        blur: 10,
        spread: 0,
        color: ctx.style().visuals.popup_shadow.color,
    };
    peintre.add(ombre.as_shape(rect, arrondi));
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{pos2, vec2};

    #[test]
    fn apercu_de_l_ordre() {
        assert_eq!(ordre_apercu(4, 0, 2), [1, 2, 0, 3]);
        assert_eq!(ordre_apercu(4, 3, 0), [3, 0, 1, 2]);
        assert_eq!(ordre_apercu(4, 1, 1), [0, 1, 2, 3]);
        assert_eq!(ordre_apercu(3, 0, 9), [1, 2, 0], "bornée au dernier rang");
        assert_eq!(ordre_apercu(0, 0, 0), Vec::<usize>::new());
    }

    /// Onglets de largeurs différentes, sur une rangée puis sur deux.
    #[test]
    fn place_dans_le_sens_de_lecture() {
        let r = |x: f32, y: f32, l: f32| Rect::from_min_size(pos2(x, y), vec2(l, 30.0));
        let rangee = [r(0.0, 0.0, 60.0), r(62.0, 0.0, 120.0), r(184.0, 0.0, 40.0)];
        assert_eq!(place_visee(pos2(10.0, 15.0), &rangee), 0);
        assert_eq!(place_visee(pos2(40.0, 15.0), &rangee), 1);
        assert_eq!(place_visee(pos2(150.0, 15.0), &rangee), 2);
        assert_eq!(place_visee(pos2(900.0, 15.0), &rangee), 3);
        let deux = [r(0.0, 0.0, 60.0), r(62.0, 0.0, 60.0), r(0.0, 32.0, 60.0)];
        assert_eq!(
            place_visee(pos2(100.0, 40.0), &deux),
            3,
            "seconde rangée, à droite"
        );
        assert_eq!(
            place_visee(pos2(10.0, 40.0), &deux),
            2,
            "seconde rangée, à gauche"
        );
        assert_eq!(
            place_visee(pos2(500.0, 10.0), &deux),
            2,
            "fin de la première rangée"
        );
    }

    /// Pas d'oscillation : après le changement de place, les autres onglets se sont écartés et
    /// la même position du centre donne la même place.
    #[test]
    fn place_stable_quand_les_autres_s_ecartent() {
        let r = |x: f32, l: f32| Rect::from_min_size(pos2(x, 0.0), vec2(l, 30.0));
        // Saisi (40 de large) avant B (120) : centre passé au milieu de B → place 1.
        let avant = [r(42.0, 120.0)];
        let centre = pos2(110.0, 15.0);
        assert_eq!(place_visee(centre, &avant), 1);
        // Aperçu : B recule à 0 ; le même centre garde la place 1.
        let apres = [r(0.0, 120.0)];
        assert_eq!(place_visee(centre, &apres), 1);
    }

    #[test]
    fn lacher_hors_de_la_barre() {
        let barre = Rect::from_min_size(pos2(100.0, 0.0), vec2(400.0, 32.0));
        assert!(lacher_dans(barre, Some(pos2(200.0, 20.0))));
        assert!(lacher_dans(barre, Some(pos2(200.0, 38.0))), "dans la marge");
        assert!(!lacher_dans(barre, Some(pos2(200.0, 90.0))));
        assert!(!lacher_dans(barre, None));
    }
}
