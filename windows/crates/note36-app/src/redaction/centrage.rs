//! Texte centré verticalement dans sa rangée (FR-140).
//!
//! egui (epaint 0.32) pose le haut de la police en haut de la boîte de `line_height` : toute la
//! hauteur en plus (rangée de 22 px pour un texte de 14 px en note rapide, interligne de 1,45 en
//! page, chapeau, « Petit ») tombe **sous** le texte ; `valign` ne répartit que l'écart entre
//! des boîtes de hauteurs différentes dans une même rangée, jamais l'espace en plus d'une boîte.
//! Les lettres collaient donc au haut de la bande de sélection.
//!
//! Après la mise en page, chaque rangée descend ses glyphes (positions et quadrilatères du
//! maillage), au pixel physique près, pour mettre la boîte de ses polices (ascendant +
//! descendant, celle de la famille pour un caractère d'une police de secours) au milieu de la
//! rangée. Le texte tout centré par `valign` (notes rapides) est d'abord posé sur une seule
//! ligne de base (« Petit » mêlé au texte normal) ; ailleurs (page : exposant, indice, tailles
//! mêlées), l'arrangement d'egui entre les morceaux est gardé. Le souligné, qu'egui trace au bas
//! de la rangée (bas de la boîte `line_height`), remonte au bas de la boîte des polices, comme
//! dans un libellé d'egui sans `line_height` (sinon il collait à la ligne suivante) ; le barré
//! reste au milieu du texte (revue FR-140). Rien d'autre ne bouge : rectangles et hauteurs des
//! rangées, abscisses (clic, sélection et curseur inchangés), fonds (surligneur : toute la
//! rangée).
//!
//! La galerie d'egui est partagée avec son cache : elle n'est jamais modifiée sur place, la
//! copie centrée est gardée d'une image à l'autre ([`centree`]) tant que la galerie d'egui sert.

use std::collections::HashMap;
use std::sync::Arc;

use egui::epaint::text::{Glyph, LayoutJob, Row};
use egui::{Align, Context, Galley, Rect};

/// Haut de la boîte de la police d'un glyphe, depuis le haut de sa rangée. egui centre le
/// glyphe d'une police de secours dans la boîte de la famille : on retire ce centrage.
fn haut_boite(g: &Glyph) -> f32 {
    g.pos.y - g.font_impl_ascent - 0.5 * (g.font_height - g.font_impl_height)
}

/// Ligne de base de la famille d'un glyphe, depuis le haut de sa rangée.
fn base(g: &Glyph) -> f32 {
    haut_boite(g) + g.font_ascent
}

/// Arrondi au pixel physique (`ppp` pixels par point).
fn au_pixel(d: f32, ppp: f32) -> f32 {
    let ppp = if ppp > 0.0 { ppp } else { 1.0 };
    (d * ppp).round() / ppp
}

/// Décalage vertical de chaque glyphe d'une rangée. Si tout le texte est centré (`valign` au
/// milieu : les notes rapides), les glyphes sont d'abord posés sur une même ligne de base, la
/// plus basse (« Petit » mêlé au texte normal : egui les alignait par le haut) ; sinon
/// (exposant, indice, tailles mêlées de la page) l'arrangement d'egui est gardé. Puis toute la
/// rangée descend pour centrer la boîte de ses polices. Arrondis au pixel physique.
fn decalages(job: &LayoutJob, row: &Row, ppp: f32) -> Vec<f32> {
    let centre = job.sections.iter().all(|s| s.format.valign == Align::Center);
    let base_commune = row.glyphs.iter().map(base).reduce(f32::max).filter(|_| centre);
    let mut propres: Vec<f32> = row
        .glyphs
        .iter()
        .map(|g| base_commune.map_or(0.0, |b| au_pixel(b - base(g), ppp)))
        .collect();
    let boites = row
        .glyphs
        .iter()
        .zip(&propres)
        .map(|(g, a)| (haut_boite(g) + a, haut_boite(g) + a + g.font_height));
    let Some((haut, bas)) = boites.reduce(|(h, b), (h2, b2)| (h.min(h2), b.max(b2))) else {
        return propres;
    };
    let d = au_pixel(0.5 * (row.size.y - haut - bas), ppp);
    for a in &mut propres {
        *a += d;
    }
    propres
}

/// Traits d'une rangée (soulignés et barrés, tracés par epaint après les quadrilatères des
/// glyphes) : chaque trait, reconnu comme un morceau d'un seul tenant du maillage (triangles
/// reliés), est recalé sur les glyphes déjà décalés de `decalages`, au pixel physique près : le
/// souligné au bas de la boîte des polices de toute la rangée (un seul niveau, polices et
/// tailles mêlées), le barré au milieu de la boîte des glyphes qu'il couvre. egui posait le
/// souligné au bas de la rangée et, sous un caractère d'une police de secours (émoji, japonais),
/// quelques pixels plus bas encore.
fn recaler_traits(row: &mut Row, decalages: &[f32], ppp: f32) {
    let debut = row.visuals.glyph_vertex_range.end;
    let mesh = &mut row.visuals.mesh;
    let nombre = mesh.vertices.len().saturating_sub(debut);
    if nombre == 0 {
        return;
    }
    // Morceaux d'un seul tenant : union des sommets d'un même triangle.
    let mut parent: Vec<usize> = (0..nombre).collect();
    fn racine(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    for t in mesh.indices.as_chunks::<3>().0 {
        let Some(t) = t
            .iter()
            .map(|&i| (i as usize).checked_sub(debut).filter(|&i| i < nombre))
            .collect::<Option<Vec<usize>>>()
        else {
            continue;
        };
        let r0 = racine(&mut parent, t[0]);
        for &i in &t[1..] {
            let r = racine(&mut parent, i);
            parent[r] = r0;
        }
    }
    let boite = |(g, d): (&Glyph, f32)| (haut_boite(g) + d, haut_boite(g) + d + g.font_height);
    let union = |(h, b): (f32, f32), (h2, b2): (f32, f32)| (h.min(h2), b.max(b2));
    let Some((_, bas_rangee)) = row
        .glyphs
        .iter()
        .zip(decalages.iter().copied())
        .map(boite)
        .reduce(union)
    else {
        return;
    };
    let mut traits: HashMap<usize, Vec<usize>> = HashMap::new();
    for i in 0..nombre {
        traits.entry(racine(&mut parent, i)).or_default().push(debut + i);
    }
    for sommets in traits.values() {
        let (mut x0, mut x1, mut y0, mut y1) =
            (f32::INFINITY, f32::NEG_INFINITY, f32::INFINITY, f32::NEG_INFINITY);
        for &i in sommets {
            let p = mesh.vertices[i].pos;
            (x0, x1, y0, y1) = (x0.min(p.x), x1.max(p.x), y0.min(p.y), y1.max(p.y));
        }
        let y = 0.5 * (y0 + y1);
        // Les glyphes sous le trait : ceux dont le milieu est dans sa longueur.
        let sous: Vec<(&Glyph, f32)> = row
            .glyphs
            .iter()
            .zip(decalages.iter().copied())
            .filter(|(g, _)| (x0..=x1).contains(&(g.pos.x + 0.5 * g.advance_width)))
            .collect();
        let ecart = |f: &dyn Fn(&Glyph) -> f32| {
            sous.iter()
                .map(|(g, _)| (y - f(g)).abs())
                .fold(f32::INFINITY, f32::min)
        };
        // Où epaint l'a posé : bas (souligné) ou milieu (barré) de la boîte `line_height`.
        let souligne = ecart(&|g| g.pos.y - g.font_ascent + g.line_height)
            < ecart(&|g| g.pos.y - g.font_ascent + 0.5 * g.line_height);
        let Some((haut, bas)) = sous.iter().copied().map(boite).reduce(union) else {
            continue;
        };
        let cible = if souligne { bas_rangee } else { 0.5 * (haut + bas) };
        let d = au_pixel(cible - y, ppp);
        for &i in sommets {
            mesh.vertices[i].pos.y += d;
        }
    }
}

/// Descend chaque glyphe d'une rangée de son décalage : position et quadrilatère peint (quatre
/// sommets par glyphe visible, dans l'ordre des glyphes : epaint 0.32). Si le maillage n'a pas
/// cette forme, toute la rangée descend du décalage du premier glyphe.
fn descendre(row: &mut Row, decalages: &[f32], ppp: f32) {
    let plage = row.visuals.glyph_vertex_range.clone();
    let visibles = row.glyphs.iter().filter(|g| !g.uv_rect.is_nothing()).count();
    let par_glyphe = plage.len() == 4 * visibles;
    let commun = decalages.first().copied().unwrap_or(0.0);
    if let Some(sommets) = row.visuals.mesh.vertices.get_mut(plage) {
        if par_glyphe {
            let mut quads = sommets.chunks_mut(4);
            for (g, d) in row.glyphs.iter().zip(decalages) {
                if g.uv_rect.is_nothing() {
                    continue;
                }
                for v in quads.next().into_iter().flatten() {
                    v.pos.y += d;
                }
            }
        } else {
            for v in sommets {
                v.pos.y += commun;
            }
        }
    }
    let effectifs: Vec<f32> = decalages
        .iter()
        .map(|d| if par_glyphe { *d } else { commun })
        .collect();
    recaler_traits(row, &effectifs, ppp);
    for (g, d) in row.glyphs.iter_mut().zip(&effectifs) {
        g.pos.y += d;
    }
    row.visuals.mesh_bounds = row.visuals.mesh.calc_bounds();
}

/// La galerie avec le texte de chaque rangée centré verticalement (la même si rien ne bouge).
pub fn centrer(galley: Arc<Galley>) -> Arc<Galley> {
    let ppp = galley.pixels_per_point;
    let decalages: Vec<Vec<f32>> = galley
        .rows
        .iter()
        .map(|r| decalages(&galley.job, &r.row, ppp))
        .collect();
    if decalages.iter().flatten().all(|d| *d == 0.0) {
        return galley;
    }
    let mut galley = Arc::unwrap_or_clone(galley);
    let mut bornes = Rect::NOTHING;
    for (rangee, d) in galley.rows.iter_mut().zip(decalages) {
        if d.iter().any(|d| *d != 0.0) {
            descendre(Arc::make_mut(&mut rangee.row), &d, ppp);
        }
        if !rangee.row.visuals.mesh.is_empty() {
            bornes |= rangee.row.visuals.mesh_bounds.translate(rangee.pos.to_vec2());
        }
    }
    galley.mesh_bounds = bornes;
    Arc::new(galley)
}

/// Galeries centrées des images en cours, par adresse de la galerie d'egui (rangées dans la
/// mémoire d'egui, propres à chaque contexte). Sans elle, chaque ligne visible serait recopiée à
/// chaque image, et la galerie peinte, nouvelle à chaque image, ferait réexaminer son texte par
/// les polices de secours (D-060 : une fois par texte inchangé, reconnu à son adresse).
#[derive(Default)]
struct Memo {
    image: u32,
    /// Adresse → (image où elle a servi, galerie d'egui, galerie centrée). La galerie d'egui est
    /// gardée : tant que l'entrée vit, son adresse ne peut pas resservir à un autre texte.
    galeries: HashMap<usize, (u32, Arc<Galley>, Arc<Galley>)>,
}

impl egui::cache::CacheTrait for Memo {
    /// Fin de passe : seules restent les galeries peintes pendant celle-ci.
    fn update(&mut self) {
        let image = self.image;
        self.galeries.retain(|_, (vue, _, _)| *vue == image);
        self.image = self.image.wrapping_add(1);
    }

    fn len(&self) -> usize {
        self.galeries.len()
    }

    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }
}

/// [`centrer`] avec mémoire : la même galerie centrée tant que celle d'egui est la même.
pub fn centree(ctx: &Context, galley: Arc<Galley>) -> Arc<Galley> {
    let cle = Arc::as_ptr(&galley) as usize;
    let deja = ctx.memory_mut(|m| {
        let memo = m.caches.cache::<Memo>();
        let image = memo.image;
        memo.galeries.get_mut(&cle).map(|(vue, _, centree)| {
            *vue = image;
            centree.clone()
        })
    });
    if let Some(centree) = deja {
        return centree;
    }
    let centree = centrer(galley.clone());
    ctx.memory_mut(|m| {
        let memo = m.caches.cache::<Memo>();
        let image = memo.image;
        memo.galeries.insert(cle, (image, galley, centree.clone()));
    });
    centree
}

/// Ligne de base du texte de la première rangée, depuis le haut de la galerie : la plus basse
/// des lignes de base de la famille (celle du texte principal quand « Petit » s'y mêle) ;
/// `None` si la rangée n'a pas de glyphe. Un glyphe nettement plus petit que le plus grand de
/// la rangée (moins de [`PART_DU_TEXTE`] de sa hauteur de police : un indice à 70 %, posé plus
/// bas, FR-143) ne compte pas : il ne tire pas le numéro sous la ligne du texte. « Petit »
/// (87 %), la chasse fixe ou une police de secours à la même taille comptent toujours.
pub fn ligne_de_base(galley: &Galley) -> Option<f32> {
    let rangee = galley.rows.first()?;
    let glyphes = &rangee.row.glyphs;
    let haute = glyphes.iter().map(|g| g.font_height).reduce(f32::max)?;
    glyphes
        .iter()
        .filter(|g| g.font_height >= PART_DU_TEXTE * haute)
        .map(base)
        .reduce(f32::max)
        .map(|b| rangee.pos.y + b)
}

/// Part de la plus grande hauteur de police d'une rangée sous laquelle un glyphe n'est plus du
/// texte principal pour [`ligne_de_base`] (entre l'indice, 70 %, et « Petit », 87 %).
const PART_DU_TEXTE: f32 = 0.8;
