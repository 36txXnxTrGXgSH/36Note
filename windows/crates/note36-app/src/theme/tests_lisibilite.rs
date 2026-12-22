//! FR-134 : captures de contrôle par **rendu hors écran**. Les vrais écrans (notes rapides,
//! vue complète, ruban, barre d'état, fenêtres de dialogue) sont dessinés par egui sans fenêtre
//! système, dans chaque thème ; chaque texte peint est alors mesuré contre le fond réellement
//! peint sous lui (empilement des rectangles pleins dessinés avant lui, transparences
//! comprises).
//!
//! Avec `NOTE36_APERCUS=<dossier>`, le test [`apercus_png`] rastérise aussi ces captures (petit
//! rastériseur logiciel des maillages d'egui, polices comprises) et les écrit en PNG pour qu'un
//! humain les regarde ; sans la variable, il ne fait rien.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use egui::epaint::{ClippedShape, Primitive, Shape};
use egui::{Color32, ColorImage, Context, FullOutput, Pos2, RawInput, Rect, TextureId, pos2};
use note36_core::magasin::{Emplacement, Magasin};
use note36_core::operations::Operations;
use note36_core::rapide::blocs_depuis_texte;
use note36_core::trousseau::Trousseau;

use super::*;
use crate::mode::Mode;
use crate::onglets::session::SessionRapide;
use crate::vue_complete::VueComplete;

/// Taille de la fenêtre simulée.
pub(crate) const ECRAN: egui::Vec2 = egui::Vec2::new(1100.0, 720.0);

pub(crate) struct Dossier(pub(crate) PathBuf);

impl Drop for Dossier {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Magasin de test, avec des notes **inventées** dans les deux vues.
fn magasin(nom: &str) -> (Dossier, Arc<Magasin>, Vec<String>) {
    let chemin = std::env::temp_dir().join(format!("36note-test-lisibilite-{nom}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&chemin);
    std::fs::create_dir_all(&chemin).unwrap();
    let (m, _) = Magasin::ouvrir(Emplacement::dans(&chemin)).unwrap();
    let m = Arc::new(m);
    let trousseau = Trousseau::nouveau();
    let ops = Operations::new(&m, &trousseau);
    let mut rapides = Vec::new();
    for texte in [
        "Courses du samedi\nFarine T55\nBeurre doux\nVoir https://exemple.fr/tarte",
        "Idées d’article\nLes thèmes de couleur\nLa lisibilité avant tout",
        "Appeler le garage",
    ] {
        rapides.push(ops.creer_note_rapide(texte).unwrap());
    }
    let p = ops.creer_dossier(None, "Travail", 3).unwrap();
    let s = ops.creer_dossier(Some(&p), "Projets", 5).unwrap();
    ops.creer_dossier(Some(&p), "Réunions", 8).unwrap();
    ops.creer_note(
        Some(&s),
        "Planning de livraison",
        0,
        blocs_depuis_texte("La livraison est avancée au 12 janvier.\nVoir https://exemple.fr/planning\nÀ commander : 3 cartons"),
    )
    .unwrap();
    ops.creer_note(Some(&s), "Budget", 0, blocs_depuis_texte("Total prévu : 1 200 €"))
        .unwrap();
    (Dossier(chemin), m, rapides)
}

pub(crate) fn session(m: &Arc<Magasin>, notes: &[String]) -> SessionRapide {
    let mut s = SessionRapide::ouvrir(m, || {}).unwrap();
    for id in notes {
        s.ouvrir_note(m, id);
    }
    // La note la plus fournie au premier plan (lien, plusieurs lignes).
    s.onglets.activer(0);
    s
}

/// Les écrans capturés.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Scene {
    /// Barre de titre et onglets, barre d'outils (ruban), zone de rédaction, barre d'état.
    Rapide,
    /// Les mêmes, sous la fenêtre « Paramètres ».
    RapideParametres,
    /// Les mêmes, sous la fenêtre « Corbeille ».
    RapideCorbeille,
    /// Barre de titre, portefeuilles, sections, pages, ruban, page, barre d'état.
    Complete,
    /// La même, sous la fenêtre « Nouveautés ».
    CompleteNouveautes,
    /// La même, sous la fenêtre « Thème et couleurs ».
    CompleteCouleurs,
}

impl Scene {
    const TOUTES: [Scene; 6] = [
        Scene::Rapide,
        Scene::RapideParametres,
        Scene::RapideCorbeille,
        Scene::Complete,
        Scene::CompleteNouveautes,
        Scene::CompleteCouleurs,
    ];

    pub(crate) fn mode(self) -> Mode {
        match self {
            Scene::Rapide | Scene::RapideParametres | Scene::RapideCorbeille => Mode::Rapide,
            _ => Mode::Complete,
        }
    }
}

/// Un rendu : le contexte (pour tessellation) et les textures reçues (polices).
pub(crate) struct Rendu {
    pub(crate) ctx: Context,
    textures: HashMap<TextureId, ColorImage>,
    /// Horloge simulée : chaque image avance d'une demi-seconde, les animations d'egui (fondu
    /// d'ouverture des fenêtres) sont donc finies à l'image suivante.
    temps: f64,
    /// Taille de la fenêtre simulée (au plus [`ECRAN`], la taille rastérisée).
    pub(crate) ecran: egui::Vec2,
}

impl Rendu {
    pub(crate) fn nouveau() -> Self {
        let ctx = Context::default();
        ctx.set_embed_viewports(true);
        Rendu {
            ctx,
            textures: HashMap::new(),
            temps: 0.0,
            ecran: ECRAN,
        }
    }

    pub(crate) fn image(&mut self, dessin: impl FnMut(&Context)) -> FullOutput {
        self.image_avec(Vec::new(), dessin)
    }

    /// Une image qui reçoit ces événements (clic simulé pour ouvrir une fenêtre, FR-142).
    pub(crate) fn image_avec(
        &mut self,
        events: Vec<egui::Event>,
        dessin: impl FnMut(&Context),
    ) -> FullOutput {
        self.temps += 0.5;
        let entree = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.ecran.min(ECRAN))),
            events,
            time: Some(self.temps),
            predicted_dt: 0.5,
            ..Default::default()
        };
        let sortie = self.ctx.run(entree, dessin);
        for (id, delta) in &sortie.textures_delta.set {
            let egui::ImageData::Color(image) = &delta.image;
            match delta.pos {
                None => {
                    self.textures.insert(*id, (**image).clone());
                }
                Some([x0, y0]) => {
                    if let Some(cible) = self.textures.get_mut(id) {
                        for y in 0..image.size[1] {
                            for x in 0..image.size[0] {
                                cible[(x0 + x, y0 + y)] = image[(x, y)];
                            }
                        }
                    }
                }
            }
        }
        sortie
    }
}

/// Dessine une scène dans un thème (trois images : la mise en page se stabilise) ; rend la
/// dernière sortie.
pub(crate) fn dessiner(
    rendu: &mut Rendu,
    scene: Scene,
    theme: &Theme,
    reglages: &ReglagesThemes,
    m: &Arc<Magasin>,
    rapide: &mut SessionRapide,
    vue: &mut VueComplete,
) -> FullOutput {
    appliquer(theme, &rendu.ctx);
    let mut nouveautes = crate::nouveautes::au_demarrage(None);
    nouveautes.tout_afficher();
    let mut couleurs = crate::reglage_couleurs::EcranCouleurs::default();
    couleurs.ouvrir(Mode::Complete, reglages);
    match scene {
        Scene::RapideParametres => rapide.parametres.ouvrir(),
        Scene::RapideCorbeille => rapide.ouvrir_corbeille(m, || {}),
        _ => {}
    }
    let mut sortie = None;
    for _ in 0..3 {
        sortie = Some(rendu.image(|ctx| {
            let mode = scene.mode();
            let _ = crate::barre_titre::afficher(ctx, mode, false, theme, |zone| match mode {
                Mode::Rapide => rapide.afficher_onglets(zone, m, theme),
                Mode::Complete => {
                    let _ = vue.barre_titre(zone, theme);
                }
            });
            match mode {
                Mode::Rapide => {
                    let _ = crate::barre_outils_rapide::afficher(ctx, theme, &|_| true);
                    let infos = rapide.infos_barre_etat(Instant::now());
                    let _ = crate::barre_etat::afficher(ctx, theme, &infos);
                    egui::CentralPanel::default()
                        .frame(egui::Frame::NONE.fill(theme.fond_edition))
                        .show(ctx, |ui| rapide.afficher_contenu(ui, m, theme));
                }
                Mode::Complete => vue.afficher(ctx, theme, &mut |_| {}),
            }
            match scene {
                Scene::RapideParametres => {
                    let valeurs = rapide.valeurs_parametres(Prereglage::Sombre, Prereglage::Sombre);
                    let mut ecran = std::mem::take(&mut rapide.parametres);
                    let _ = ecran.afficher(ctx, theme, &valeurs);
                    rapide.parametres = ecran;
                }
                Scene::RapideCorbeille => rapide.afficher_corbeille(ctx, theme),
                Scene::CompleteNouveautes => {
                    let _ = nouveautes.afficher(ctx, theme);
                }
                Scene::CompleteCouleurs => {
                    let _ = couleurs.afficher(ctx, Instant::now());
                }
                Scene::Rapide | Scene::Complete => {}
            }
        }));
    }
    rapide.parametres = Default::default();
    rapide.corbeille = Default::default();
    sortie.unwrap()
}

/// `src` (prémultipliée, comme egui) posée sur `fond`.
pub(crate) fn poser(src: Color32, fond: Color32) -> Color32 {
    let a = 1.0 - f32::from(src.a()) / 255.0;
    let canal = |s: u8, d: u8| (f32::from(s) + f32::from(d) * a).round().clamp(0.0, 255.0) as u8;
    Color32::from_rgb(
        canal(src.r(), fond.r()),
        canal(src.g(), fond.g()),
        canal(src.b(), fond.b()),
    )
}

/// Un texte illisible : ce qu'il dit, ses couleurs et le rapport mesuré.
#[derive(Debug)]
struct Illisible {
    texte: String,
    couleur: Color32,
    fond: Color32,
    rapport: f32,
}

/// Mesure chaque texte peint contre le fond peint sous son centre : 4,5:1 pour le texte
/// principal et le texte secondaire (`theme.texte`, `theme.texte_secondaire`), et pour les
/// liens d'un thème calculé (`lien_strict`) ; 3:1 pour les autres (texte atténué, icônes du
/// ruban, bouton désactivé qu'egui estompe exprès). Les liens des thèmes d'origine restent à
/// 3:1 : « Amélioré » des Nouveautés y tient 4,3:1 sur son fond (Clair, Sépia) et
/// leurs couleurs ne bougent pas (FR-134, revue). `base` : couleur sous tout (couleur
/// d'effacement de la fenêtre).
fn textes_illisibles(formes: &[ClippedShape], theme: &Theme, lien_strict: bool) -> (usize, Vec<Illisible>) {
    let base = theme.fond;
    let mut fonds: Vec<(Rect, Color32)> = Vec::new();
    let mut mesures = 0;
    let mut defauts = Vec::new();
    let ecran = Rect::from_min_size(Pos2::ZERO, ECRAN);
    fn parcourir<'a>(forme: &'a Shape, clip: Rect, sortie: &mut Vec<(Rect, &'a Shape)>) {
        match forme {
            Shape::Vec(formes) => {
                for f in formes {
                    parcourir(f, clip, sortie);
                }
            }
            autre => sortie.push((clip, autre)),
        }
    }
    let mut a_plat = Vec::new();
    for f in formes {
        parcourir(&f.shape, f.clip_rect.intersect(ecran), &mut a_plat);
    }
    for (clip, forme) in a_plat {
        match forme {
            Shape::Rect(r) if r.fill.a() > 0 => {
                let zone = r.rect.intersect(clip);
                if zone.is_positive() {
                    fonds.push((zone, r.fill));
                }
            }
            Shape::Text(t) => {
                let zone = t.galley.rect.translate(t.pos.to_vec2());
                let visible = zone.intersect(clip);
                if !visible.is_positive() || visible.area() < zone.area() * 0.5 {
                    continue;
                }
                let centre = visible.center();
                let fond = fonds
                    .iter()
                    .filter(|(r, _)| r.contains(centre))
                    .fold(base, |dessous, (_, c)| poser(*c, dessous));
                let job = &t.galley.job;
                for section in &job.sections {
                    let morceau = job.text.get(section.byte_range.clone()).unwrap_or("");
                    if morceau.trim().is_empty() {
                        continue;
                    }
                    let couleur =
                        t.override_text_color
                            .unwrap_or(if section.format.color == Color32::PLACEHOLDER {
                                t.fallback_color
                            } else {
                                section.format.color
                            });
                    let couleur = couleur.gamma_multiply(t.opacity_factor);
                    if couleur.a() == 0 {
                        continue;
                    }
                    let strict = couleur == theme.texte
                        || couleur == theme.texte_secondaire
                        || (lien_strict && couleur == theme.lien);
                    let seuil = if strict { MINIMUM_CONSEILLE } else { 3.0 };
                    let visible = poser(couleur, fond);
                    let rapport = contraste(visible, fond);
                    mesures += 1;
                    if rapport < seuil {
                        defauts.push(Illisible {
                            texte: morceau.chars().take(40).collect(),
                            couleur: visible,
                            fond,
                            rapport,
                        });
                    }
                }
            }
            _ => {}
        }
    }
    (mesures, defauts)
}

/// Tous les écrans, dans chaque thème (à sa teinte par défaut et à une teinte opposée) : chaque
/// texte peint se lit sur le fond réellement peint sous lui (voir [`textes_illisibles`]).
#[test]
fn tous_les_ecrans_lisibles_dans_chaque_theme() {
    let (_d, m, notes) = magasin("tous");
    let mut rapide = session(&m, &notes);
    let mut vue = VueComplete::ouvrir(&m, crate::coffres_ui::nouveau_trousseau(), || {});
    let mut rendu = Rendu::nouveau();
    let mut rapport = Vec::new();
    let mut mesures_totales = 0;
    for p in Prereglage::TOUS {
        let teintes: Vec<Option<u16>> = match p.teinte_par_defaut() {
            None => vec![None],
            Some(t) => vec![None, Some((t + 180) % 360)],
        };
        for teinte in teintes {
            for scene in Scene::TOUTES {
                let mut reglages = ReglagesThemes::default();
                for mode in Mode::TOUS {
                    reglages.de_mut(mode).choisir(p);
                    reglages.de_mut(mode).fixer_teinte(teinte);
                }
                let theme = reglages.theme_effectif(scene.mode());
                let sortie = dessiner(&mut rendu, scene, &theme, &reglages, &m, &mut rapide, &mut vue);
                let (mesures, defauts) = textes_illisibles(&sortie.shapes, &theme, p.ambiance().is_some());
                assert!(mesures > 10, "{p:?} {scene:?} : {mesures} textes seulement");
                mesures_totales += mesures;
                for d in defauts {
                    rapport.push(format!(
                        "{} {teinte:?} {scene:?} : « {} » {} sur {} = {:.2}",
                        p.nom(),
                        d.texte,
                        couleur_en_hex(d.couleur),
                        couleur_en_hex(d.fond),
                        d.rapport
                    ));
                }
            }
        }
    }
    assert!(mesures_totales > 1000);
    assert!(
        rapport.is_empty(),
        "{} textes illisibles :\n{}",
        rapport.len(),
        rapport.join("\n")
    );
}

/// Le contrôle voit bien un texte illisible (texte de la couleur du fond).
#[test]
fn le_controle_voit_un_texte_illisible() {
    let mut rendu = Rendu::nouveau();
    let theme = Prereglage::Sombre.theme(Mode::Rapide);
    appliquer(&theme, &rendu.ctx);
    let sortie = rendu.image(|ctx| {
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(theme.fond_edition))
            .show(ctx, |ui| {
                ui.label(egui::RichText::new("Lisible").color(theme.texte));
                ui.label(egui::RichText::new("Invisible").color(theme.ligne_courante));
                // Le texte principal doit tenir 4,5:1 : ici, la couleur du texte posée sur un fond
                // presque aussi clair ne tient que ~1,5:1.
                ui.label(
                    egui::RichText::new("Principal")
                        .color(theme.texte)
                        .background_color(theme.texte_secondaire),
                );
            });
    });
    let (mesures, defauts) = textes_illisibles(&sortie.shapes, &theme, true);
    assert_eq!(mesures, 3);
    assert_eq!(defauts.len(), 1, "{defauts:?}");
    assert_eq!(defauts[0].texte, "Invisible");
    assert_eq!(defauts[0].fond, theme.fond_edition);
}

// --- Rastérisation logicielle (captures PNG) ---

fn echantillon(image: &ColorImage, uv: Pos2) -> [f32; 4] {
    let (l, h) = (image.size[0], image.size[1]);
    let x = (uv.x * l as f32 - 0.5).clamp(0.0, (l - 1) as f32);
    let y = (uv.y * h as f32 - 0.5).clamp(0.0, (h - 1) as f32);
    let (x0, y0) = (x.floor() as usize, y.floor() as usize);
    let (x1, y1) = ((x0 + 1).min(l - 1), (y0 + 1).min(h - 1));
    let (fx, fy) = (x - x0 as f32, y - y0 as f32);
    let p = |x: usize, y: usize| image[(x, y)].to_array().map(|c| f32::from(c) / 255.0);
    let (a, b, c, d) = (p(x0, y0), p(x1, y0), p(x0, y1), p(x1, y1));
    std::array::from_fn(|i| {
        let haut = a[i] + (b[i] - a[i]) * fx;
        let bas = c[i] + (d[i] - c[i]) * fx;
        haut + (bas - haut) * fy
    })
}

/// Rastérise une sortie d'egui (1 pixel par point) sur un fond `base`.
pub(crate) fn rasteriser(rendu: &Rendu, sortie: &FullOutput, base: Color32) -> image::RgbaImage {
    let (l, h) = (ECRAN.x as usize, ECRAN.y as usize);
    let mut pixels = vec![base.to_array().map(|c| f32::from(c) / 255.0); l * h];
    let primitives = rendu.ctx.tessellate(sortie.shapes.clone(), 1.0);
    for p in primitives {
        let Primitive::Mesh(maillage) = p.primitive else {
            continue;
        };
        let Some(texture) = rendu.textures.get(&maillage.texture_id) else {
            continue;
        };
        let clip = p.clip_rect.intersect(Rect::from_min_size(Pos2::ZERO, ECRAN));
        for tri in maillage.indices.as_chunks::<3>().0 {
            let [a, b, c] = [tri[0], tri[1], tri[2]].map(|i| maillage.vertices[i as usize]);
            let aire = (b.pos - a.pos).x * (c.pos - a.pos).y - (b.pos - a.pos).y * (c.pos - a.pos).x;
            if aire.abs() < 1e-6 {
                continue;
            }
            let min = a.pos.min(b.pos).min(c.pos).max(clip.min);
            let max = a.pos.max(b.pos).max(c.pos).min(clip.max);
            if min.x >= max.x || min.y >= max.y {
                continue;
            }
            for y in (min.y.floor() as usize)..(max.y.ceil() as usize).min(h) {
                for x in (min.x.floor() as usize)..(max.x.ceil() as usize).min(l) {
                    let q = pos2(x as f32 + 0.5, y as f32 + 0.5);
                    if !clip.contains(q) {
                        continue;
                    }
                    let poids = |u: Pos2, v: Pos2| ((v - u).x * (q - u).y - (v - u).y * (q - u).x) / aire;
                    let (wa, wb, wc) = (poids(b.pos, c.pos), poids(c.pos, a.pos), poids(a.pos, b.pos));
                    if wa < 0.0 || wb < 0.0 || wc < 0.0 {
                        continue;
                    }
                    let couleur = |k: usize| {
                        (f32::from(a.color.to_array()[k]) * wa
                            + f32::from(b.color.to_array()[k]) * wb
                            + f32::from(c.color.to_array()[k]) * wc)
                            / 255.0
                    };
                    let uv = pos2(
                        a.uv.x * wa + b.uv.x * wb + c.uv.x * wc,
                        a.uv.y * wa + b.uv.y * wb + c.uv.y * wc,
                    );
                    let t = echantillon(texture, uv);
                    let src: [f32; 4] = std::array::from_fn(|k| couleur(k) * t[k]);
                    let dst = &mut pixels[y * l + x];
                    for k in 0..4 {
                        dst[k] = src[k] + dst[k] * (1.0 - src[3]);
                    }
                }
            }
        }
    }
    let mut image = image::RgbaImage::new(l as u32, h as u32);
    for (i, p) in pixels.iter().enumerate() {
        let octets = p.map(|c| (c * 255.0).round().clamp(0.0, 255.0) as u8);
        image.put_pixel(
            (i % l) as u32,
            (i / l) as u32,
            image::Rgba([octets[0], octets[1], octets[2], 255]),
        );
    }
    image
}

/// La capture rastérisée montre bien les bandes du thème : barre de titre, ruban, zone de
/// rédaction et barre d'état des notes rapides, aux couleurs du thème.
#[test]
fn capture_rasterisee_aux_couleurs_du_theme() {
    let (_d, m, notes) = magasin("capture");
    let mut rapide = session(&m, &notes);
    let mut vue = VueComplete::ouvrir(&m, crate::coffres_ui::nouveau_trousseau(), || {});
    let mut rendu = Rendu::nouveau();
    let mut reglages = ReglagesThemes::default();
    reglages.rapide.choisir(Prereglage::Neon);
    let theme = reglages.theme_effectif(Mode::Rapide);
    let sortie = dessiner(
        &mut rendu,
        Scene::Rapide,
        &theme,
        &reglages,
        &m,
        &mut rapide,
        &mut vue,
    );
    let image = rasteriser(&rendu, &sortie, theme.fond);
    let pixel = |x: u32, y: u32| {
        let [r, g, b, _] = image.get_pixel(x, y).0;
        Color32::from_rgb(r, g, b)
    };
    let x = (ECRAN.x / 2.0 + 50.0) as u32;
    let bas = (ECRAN.y - 8.0) as u32;
    assert_eq!(pixel(x, 2), theme.fond_barre_titre, "barre de titre");
    assert_eq!(pixel(x, bas), theme.fond_barre_etat, "barre d’état");
    let couleurs: Vec<_> = (0..ECRAN.y as u32).map(|y| pixel(x, y)).collect();
    assert!(couleurs.contains(&theme.fond_ruban), "ruban");
    assert!(couleurs.contains(&theme.fond_edition), "zone de rédaction");
}

/// Avec `NOTE36_APERCUS=<dossier>` : écrit les captures PNG de chaque thème (les deux vues) et
/// une planche de vignettes ; sans la variable, ne fait rien.
#[test]
fn apercus_png() {
    let Some(dossier) = std::env::var_os("NOTE36_APERCUS").map(PathBuf::from) else {
        return;
    };
    std::fs::create_dir_all(&dossier).unwrap();
    let (_d, m, notes) = magasin("apercus");
    let mut rapide = session(&m, &notes);
    let mut vue = VueComplete::ouvrir(&m, crate::coffres_ui::nouveau_trousseau(), || {});
    let mut rendu = Rendu::nouveau();
    let (colonnes, l, h) = (6_u32, 360_u32, 236_u32);
    let lignes = (Prereglage::TOUS.len() as u32).div_ceil(colonnes);
    let mut planche = image::RgbaImage::from_pixel(
        colonnes * (l + 8) + 8,
        lignes * (h + 8) + 8,
        image::Rgba([40, 40, 40, 255]),
    );
    for (i, p) in Prereglage::TOUS.into_iter().enumerate() {
        let mut reglages = ReglagesThemes::default();
        for mode in Mode::TOUS {
            reglages.de_mut(mode).choisir(p);
        }
        for scene in [Scene::Rapide, Scene::Complete] {
            let theme = reglages.theme_effectif(scene.mode());
            let sortie = dessiner(&mut rendu, scene, &theme, &reglages, &m, &mut rapide, &mut vue);
            let image = rasteriser(&rendu, &sortie, theme.fond);
            let nom = format!(
                "{:02}-{}-{}.png",
                i + 1,
                p.cle(),
                if scene == Scene::Rapide {
                    "rapide"
                } else {
                    "complete"
                }
            );
            image.save(dossier.join(nom)).unwrap();
            if scene == Scene::Complete {
                let petit = image::imageops::resize(&image, l, h, image::imageops::FilterType::Triangle);
                let (c, r) = (i as u32 % colonnes, i as u32 / colonnes);
                image::imageops::overlay(
                    &mut planche,
                    &petit,
                    i64::from(8 + c * (l + 8)),
                    i64::from(8 + r * (h + 8)),
                );
            }
        }
    }
    planche.save(dossier.join("00-planche-vue-complete.png")).unwrap();
    // L'écran « Thème et couleurs », sur un thème calculé.
    let mut reglages = ReglagesThemes::default();
    reglages.complete.choisir(Prereglage::Ocean);
    let theme = reglages.theme_effectif(Mode::Complete);
    let sortie = dessiner(
        &mut rendu,
        Scene::CompleteCouleurs,
        &theme,
        &reglages,
        &m,
        &mut rapide,
        &mut vue,
    );
    rasteriser(&rendu, &sortie, theme.fond)
        .save(dossier.join("00-ecran-theme-et-couleurs.png"))
        .unwrap();
}

/// Revue FR-134 : le texte secondaire est tenu à 4,5:1 comme le texte, et les liens d'un thème
/// calculé aussi ; un texte atténué à ~3,5:1 reste admis (3:1).
#[test]
fn le_controle_tient_le_texte_secondaire_a_4_5() {
    let mut rendu = Rendu::nouveau();
    let mut theme = Prereglage::Sombre.theme(Mode::Rapide);
    // Un gris à ~3,5:1 sur la page.
    let gris = (0..=255_u8)
        .map(Color32::from_gray)
        .find(|g| contraste(*g, theme.fond_edition) >= 3.5)
        .unwrap();
    assert!(contraste(gris, theme.fond_edition) < 4.0);
    theme.texte_secondaire = gris;
    theme.texte_attenue = gris;
    theme.lien = gris;
    appliquer(&theme, &rendu.ctx);
    let sortie = rendu.image(|ctx| {
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(theme.fond_edition))
            .show(ctx, |ui| {
                ui.label(egui::RichText::new("Secondaire").color(theme.texte_secondaire));
            });
    });
    let (mesures, defauts) = textes_illisibles(&sortie.shapes, &theme, true);
    assert_eq!(mesures, 1);
    assert_eq!(defauts.len(), 1, "texte secondaire à 3,5:1 refusé");
    // Même gris, mais seul le lien d'un thème d'origine (3:1) : admis.
    let mut autre = theme;
    autre.texte_secondaire = theme.texte;
    let (_, defauts) = textes_illisibles(&sortie.shapes, &autre, false);
    assert!(defauts.is_empty(), "{defauts:?}");
    let (_, defauts) = textes_illisibles(&sortie.shapes, &autre, true);
    assert_eq!(defauts.len(), 1, "lien d'un thème calculé à 3,5:1 refusé");
}
