//! FR-140 : le texte est centré verticalement dans sa rangée (notes rapides et vue complète),
//! le numéro de ligne est sur la ligne de base du texte. Mesures sur les galeries réellement
//! peintes (positions des glyphes et quadrilatères du maillage), à plusieurs zooms, avec
//! Consolas si le poste l'a, « Petit », chapeau, titre en gras, code en ligne, surligneur, lien
//! et un caractère japonais (police de secours). Captures PNG pour un humain avec la variable
//! `NOTE36_APERCUS`. Notes inventées.

use egui::epaint::text::Glyph;
use egui::{CentralPanel, Context, Frame, Modifiers, RawInput, Shape};
use note36_core::modele::{Block, BlockType, STYLE_CHAPEAU, StyleSpan};

use super::*;
use crate::mode::Mode;
use crate::theme::Prereglage;

fn bloc(texte: &str) -> Block {
    Block {
        text: texte.to_owned(),
        genre: BlockType::Text,
        ..Block::default()
    }
}

/// La note de démonstration : une ligne par cas à vérifier.
fn blocs() -> Vec<Block> {
    vec![
        bloc("Courses de la semaine"),
        bloc("Acheter du pain, des œufs et du gingembre"),
        Block {
            spans: vec![StyleSpan {
                size_step: -1,
                ..StyleSpan::nouvelle(0, 30)
            }],
            ..bloc("rappel en petit : jeudi 14 h, quai B")
        },
        Block {
            style: Some(STYLE_CHAPEAU.to_owned()),
            ..bloc("Préparer la réunion de lundi")
        },
        bloc("ジャン — prendre le colis gjpq"),
        Block {
            spans: vec![
                StyleSpan {
                    code: true,
                    ..StyleSpan::nouvelle(7, 18)
                },
                StyleSpan {
                    highlight: Some(super::menu_styles::TEINTE_SURLIGNEUR),
                    ..StyleSpan::nouvelle(24, 41)
                },
            ],
            ..bloc("Lancer cargo build puis vérifier le journal.")
        },
        bloc("Voir https://exemple.fr/planning demain"),
        bloc("Fin des courses."),
    ]
}

fn rapide() -> Redaction {
    let mut r = Redaction::new(Document::depuis_blocs(blocs()));
    r.titre_en_gras = true;
    r
}

fn page() -> Redaction {
    Redaction::en_page(
        Document::depuis_blocs(blocs()),
        vue_page::EnTete {
            titre: "Courses".to_owned(),
            info: "lundi 21 décembre 2026".to_owned(),
            saisie: None,
            valide: None,
        },
    )
}

/// Contexte comme l'application : polices de secours branchées (D-060), puis Consolas.
fn contexte() -> Context {
    let ctx = Context::default();
    if let Some(dossier) = polices::dossier_systeme() {
        crate::polices_secours::installer_depuis(&ctx, Some(dossier), &crate::polices_secours::CANDIDATS);
    }
    let _ = polices::installer_depuis(&ctx, polices::dossier_systeme().as_deref());
    ctx
}

/// Quelques images de la zone (mise en page stable, polices de secours chargées) ; rend la
/// dernière sortie.
fn images(ctx: &Context, r: &mut Redaction, theme: &Theme, zoom: f32) -> egui::FullOutput {
    definir_zoom(ctx, zoom);

    let mut sortie = None;
    for _ in 0..5 {
        let entree = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 700.0))),
            modifiers: Modifiers::NONE,
            ..Default::default()
        };
        sortie = Some(ctx.run(entree, |ctx| {
            CentralPanel::default().frame(Frame::NONE).show(ctx, |ui| {
                if r.page.is_some() {
                    r.afficher_page(ui, theme, None);
                } else {
                    r.afficher(ui, theme);
                }
            });
        }));
    }
    sortie.unwrap()
}

/// Les textes peints : position et galerie.
fn textes(sortie: &egui::FullOutput) -> Vec<(Pos2, Arc<Galley>)> {
    sortie
        .shapes
        .iter()
        .filter_map(|c| match &c.shape {
            Shape::Text(t) => Some((t.pos, t.galley.clone())),
            _ => None,
        })
        .collect()
}

/// Haut de la boîte de la police (ascendant + descendant de la famille) d'un glyphe, depuis le
/// haut de sa rangée. Une police de secours est centrée par egui dans cette boîte : on la
/// retire.
fn haut_boite(g: &Glyph) -> f32 {
    g.pos.y - g.font_impl_ascent - 0.5 * (g.font_height - g.font_impl_height)
}

/// Écart entre l'espace au-dessus et l'espace au-dessous du texte, pour chaque rangée qui a des
/// glyphes, et (pour vérification du maillage) le plus grand écart entre un quadrilatère peint
/// et la position de son glyphe.
fn ecarts(galley: &Galley) -> Vec<(f32, f32, f32)> {
    let ppp = galley.pixels_per_point;
    let mut sortie = Vec::new();
    for rangee in &galley.rows {
        let row = &rangee.row;
        if row.glyphs.is_empty() {
            continue;
        }
        let haut = row.glyphs.iter().map(haut_boite).fold(f32::INFINITY, f32::min);
        let bas = row
            .glyphs
            .iter()
            .map(|g| haut_boite(g) + g.font_height)
            .fold(f32::NEG_INFINITY, f32::max);
        // Les quadrilatères des glyphes (4 sommets par glyphe visible, dans l'ordre) sont bien
        // à la position des glyphes.
        let sommets = &row.visuals.mesh.vertices[row.visuals.glyph_vertex_range.clone()];
        let mut quads = sommets.chunks(4);
        let mut maillage: f32 = 0.0;
        for g in &row.glyphs {
            if g.uv_rect.is_nothing() {
                continue;
            }
            let quad = quads.next().expect("un quadrilatère par glyphe visible");
            let y = quad.iter().map(|v| v.pos.y).fold(f32::INFINITY, f32::min);
            let attendu = ((g.pos.y + g.uv_rect.offset.y) * ppp).round() / ppp;
            maillage = maillage.max((y - attendu).abs());
        }
        assert!(
            quads.next().is_none(),
            "autant de quadrilatères que de glyphes visibles"
        );
        sortie.push((haut, row.size.y - bas, maillage));
    }
    sortie
}

/// Ligne de base de la famille de la première rangée (la plus basse : celle du texte principal).
fn ligne_de_base(galley: &Galley) -> Option<f32> {
    let rangee = galley.rows.first()?;
    rangee
        .row
        .glyphs
        .iter()
        .map(|g| rangee.pos.y + haut_boite(g) + g.font_ascent)
        .reduce(f32::max)
}

/// Vérifie le centrage de chaque ligne de texte peinte ; rend les galeries des lignes.
/// `meme_base` : tous les glyphes d'une rangée sont aussi sur la même ligne de base (notes
/// rapides : « Petit » mêlé au texte normal).
fn verifier_centrage(
    sortie: &egui::FullOutput,
    zoom: f32,
    ou: &str,
    meme_base: bool,
) -> Vec<(Pos2, Arc<Galley>)> {
    let attendus: Vec<String> = blocs().iter().map(|b| b.text.clone()).collect();
    let lignes: Vec<_> = textes(sortie)
        .into_iter()
        .filter(|(_, g)| attendus.iter().any(|t| t.eq_ignore_ascii_case(&g.job.text)))
        .collect();
    // À 300 %, la page ne montre que ses premières lignes.
    assert!(lignes.len() >= 4, "{ou} {zoom} : lignes peintes {}", lignes.len());
    for (_, galley) in &lignes {
        for (haut, bas, maillage) in ecarts(galley) {
            assert!(
                (haut - bas).abs() <= 1.0 / galley.pixels_per_point + 0.01,
                "{ou} à {zoom} : « {} » : {haut} px au-dessus, {bas} px au-dessous",
                galley.job.text
            );
            assert!(maillage <= 0.01, "{ou} à {zoom} : maillage décalé de {maillage}");
        }
        if meme_base {
            for rangee in &galley.rows {
                let bases: Vec<f32> = rangee
                    .row
                    .glyphs
                    .iter()
                    .map(|g| haut_boite(g) + g.font_ascent)
                    .collect();
                let (min, max) = bases
                    .iter()
                    .fold((f32::INFINITY, f32::NEG_INFINITY), |(a, b), x| {
                        (a.min(*x), b.max(*x))
                    });
                assert!(
                    bases.is_empty() || max - min <= 0.5 / galley.pixels_per_point + 0.01,
                    "{ou} à {zoom} : « {} » : lignes de base de {min} à {max}",
                    galley.job.text
                );
            }
        }
    }
    lignes
}

#[test]
fn texte_centre_dans_sa_rangee_et_numeros_sur_sa_ligne_de_base() {
    let theme = Prereglage::Sombre.theme(Mode::Rapide);
    let ctx = contexte();
    for zoom in [0.5, 0.8, 1.0, 1.25, 1.5, 2.0, 3.0] {
        let mut r = rapide();
        r.edition.curseur = Position::new(1, 3);
        let sortie = images(&ctx, &mut r, &theme, zoom);
        let lignes = verifier_centrage(&sortie, zoom, "note rapide", true);
        // Numéros de la marge : même ligne de base que le texte de leur ligne.
        let tous = textes(&sortie);
        for (n, bloc) in blocs().iter().enumerate() {
            let numero = (n + 1).to_string();
            let (pos_n, g_n) = tous
                .iter()
                .find(|(_, g)| g.job.text == numero)
                .unwrap_or_else(|| panic!("numéro {numero} peint"));
            let (pos_t, g_t) = lignes
                .iter()
                .find(|(_, g)| g.job.text.eq_ignore_ascii_case(&bloc.text))
                .unwrap();
            let base_n = pos_n.y + ligne_de_base(g_n).unwrap();
            let base_t = pos_t.y + ligne_de_base(g_t).unwrap();
            assert!(
                (base_n - base_t).abs() <= 0.5,
                "zoom {zoom}, ligne {numero} : numéro à {base_n}, texte à {base_t}"
            );
        }
    }
}

#[test]
fn texte_centre_dans_sa_rangee_en_page() {
    let theme = Prereglage::Sombre.theme(Mode::Complete);
    let ctx = contexte();
    for zoom in [0.5, 1.0, 1.5, 3.0] {
        let mut r = page();
        let sortie = images(&ctx, &mut r, &theme, zoom);
        verifier_centrage(&sortie, zoom, "vue complète", false);
    }
}

/// Avec un écran à 219 % (pixels physiques plus petits que le point) : centré au pixel près.
#[test]
fn texte_centre_a_l_echelle_219() {
    let theme = Prereglage::Sombre.theme(Mode::Rapide);
    let ctx = contexte();
    ctx.set_pixels_per_point(2.19);
    let mut r = rapide();
    let sortie = images(&ctx, &mut r, &theme, 1.0);
    let lignes = verifier_centrage(&sortie, 1.0, "note rapide à 219 %", true);
    assert!(
        lignes
            .iter()
            .all(|(_, g)| (g.pixels_per_point - 2.19).abs() < 0.01)
    );
}

/// Captures PNG pour un humain (variable `NOTE36_APERCUS` : dossier de sortie) : la note rapide
/// sombre, plusieurs lignes sélectionnées, à 100, 150 et 300 % ; la vue complète à 100 % ;
/// chaque capture aussi agrandie trois fois (pixels nets). Sans la variable, ne fait rien.
#[test]
fn apercus_centrage_png() {
    use crate::theme::tests_lisibilite::{Rendu, rasteriser};
    let Some(dossier) = std::env::var_os("NOTE36_APERCUS").map(std::path::PathBuf::from) else {
        return;
    };
    std::fs::create_dir_all(&dossier).unwrap();
    for (nom, en_page, zoom) in [
        ("fr140-rapide-100", false, 1.0),
        ("fr140-rapide-150", false, 1.5),
        ("fr140-rapide-300", false, 3.0),
        ("fr140-vue-complete-100", true, 1.0),
    ] {
        let mode = if en_page { Mode::Complete } else { Mode::Rapide };
        let theme = Prereglage::Sombre.theme(mode);
        let mut r = if en_page { page() } else { rapide() };
        // Sélection de la ligne 2 à la ligne 7, comme la capture de l'utilisateur.
        r.edition.aller(Position::new(1, 0), false);
        r.edition.aller(Position::new(6, 20), true);
        r.demander_focus();
        let mut rendu = Rendu::nouveau();
        if let Some(d) = polices::dossier_systeme() {
            crate::polices_secours::installer_depuis(&rendu.ctx, Some(d), &crate::polices_secours::CANDIDATS);
        }
        let _ = polices::installer_depuis(&rendu.ctx, polices::dossier_systeme().as_deref());
        crate::theme::appliquer(&theme, &rendu.ctx);
        definir_zoom(&rendu.ctx, zoom);

        let mut sortie = None;
        for _ in 0..5 {
            sortie = Some(rendu.image(|ctx| {
                CentralPanel::default().frame(Frame::NONE).show(ctx, |ui| {
                    ui.painter().rect_filled(ui.max_rect(), 0.0, theme.fond);
                    if en_page {
                        r.afficher_page(ui, &theme, None);
                    } else {
                        r.afficher(ui, &theme);
                    }
                });
            }));
        }
        let image = rasteriser(&rendu, &sortie.unwrap(), theme.fond);
        image.save(dossier.join(format!("{nom}.png"))).unwrap();
        let (l, h) = if zoom > 2.0 { (1100, 720) } else { (560, 260) };
        let coupe =
            image::imageops::crop_imm(&image, 0, 0, l.min(image.width()), h.min(image.height())).to_image();
        let grand = image::imageops::resize(
            &coupe,
            coupe.width() * 3,
            coupe.height() * 3,
            image::imageops::FilterType::Nearest,
        );
        grand.save(dossier.join(format!("{nom}-x3.png"))).unwrap();
    }
}

/// Police de repli Hack (poste sans Consolas, D-027) : centré aussi, gras synthétique compris.
#[test]
fn texte_centre_avec_hack() {
    let theme = Prereglage::Sombre.theme(Mode::Rapide);
    let ctx = Context::default();
    let _ = polices::installer_depuis(&ctx, None);
    for zoom in [0.5, 1.0, 3.0] {
        let mut r = rapide();
        let sortie = images(&ctx, &mut r, &theme, zoom);
        verifier_centrage(&sortie, zoom, "note rapide (Hack)", true);
    }
}

/// Le centrage ne bouge que les glyphes peints : rangées, clic (position → caractère) et
/// curseur (caractère → position) sont ceux d'egui.
#[test]
fn clic_selection_et_curseur_inchanges() {
    let ctx = contexte();
    let theme = Prereglage::Sombre.theme(Mode::Rapide);
    let _ = ctx.run(RawInput::default(), |_| {});
    let gabarit = rendu::Gabarit::nouveau(polices::courantes(&ctx), 1.0);
    let avance = ctx.fonts(|f| rendu::avance(f, &rendu::police(gabarit)));
    let doc = Document::depuis_blocs(blocs());
    for n in 0..doc.nb_lignes() {
        let vue = doc.ligne(n);
        let mise = mise_en_forme::mettre_en_forme(vue.as_ref(), &theme, Some(180.0), avance, gabarit);
        let brute = ctx.fonts(|f| f.layout_job(mise.job));
        let centree = centrage::centrer(brute.clone());
        assert!(!Arc::ptr_eq(&brute, &centree), "ligne {n} : texte déplacé");
        assert_eq!(brute.rows.len(), centree.rows.len());
        for (a, b) in brute.rows.iter().zip(&centree.rows) {
            assert_eq!(a.rect(), b.rect(), "ligne {n} : rangée inchangée");
            let xa: Vec<f32> = a.row.glyphs.iter().map(|g| g.pos.x).collect();
            let xb: Vec<f32> = b.row.glyphs.iter().map(|g| g.pos.x).collect();
            assert_eq!(xa, xb, "ligne {n} : abscisses inchangées");
        }
        let longueur = vue.as_ref().map_or(0, |v| v.texte.chars().count());
        for i in 0..=longueur {
            let c = curseur_galley(i);
            assert_eq!(
                brute.pos_from_cursor(c),
                centree.pos_from_cursor(c),
                "ligne {n}, caractère {i}"
            );
        }
        let taille = brute.rect.size();
        for x in (0..=(taille.x as i32 + 10)).step_by(3) {
            for y in (-2..=(taille.y as i32 + 2)).step_by(2) {
                let p = vec2(x as f32, y as f32);
                assert_eq!(
                    brute.cursor_from_pos(p),
                    centree.cursor_from_pos(p),
                    "ligne {n}, point {p:?}"
                );
            }
        }
    }
}

/// Une ligne souligné + barré + italique + émoji, en note rapide ou en page.
fn note_soulignee(en_page: bool) -> (Redaction, &'static str) {
    let texte = "souligné barré italique 🎉 gjpq";
    let blocs = vec![Block {
        spans: vec![
            StyleSpan {
                underline: true,
                ..StyleSpan::nouvelle(0, 8)
            },
            StyleSpan {
                strike: true,
                ..StyleSpan::nouvelle(9, 14)
            },
            StyleSpan {
                italic: true,
                underline: true,
                ..StyleSpan::nouvelle(15, 31)
            },
        ],
        ..bloc(texte)
    }];
    let doc = Document::depuis_blocs(blocs);
    let r = if en_page {
        Redaction::en_page(
            doc,
            vue_page::EnTete {
                titre: "Essai".to_owned(),
                info: String::new(),
                saisie: None,
                valide: None,
            },
        )
    } else {
        Redaction::new(doc)
    };
    (r, texte)
}

/// Le souligné est au bas de la boîte des polices (sous le texte, comme dans un libellé d'egui),
/// plus au bas de la rangée ; le barré au milieu du texte ; italique et émoji gardent un
/// quadrilatère par glyphe à la bonne place.
#[test]
fn souligne_sous_le_texte_et_barre_au_milieu() {
    for (en_page, ecran, zoom) in [false, true]
        .into_iter()
        .flat_map(|p| [(1.0, 0.5), (1.0, 1.0), (1.0, 2.0), (1.0, 3.0), (2.19, 1.0)].map(|(e, z)| (p, e, z)))
    {
        let ctx = contexte();
        ctx.set_pixels_per_point(ecran);
        let mode = if en_page { Mode::Complete } else { Mode::Rapide };
        let theme = Prereglage::Clair.theme(mode);
        {
            let (mut r, texte) = note_soulignee(en_page);
            let sortie = images(&ctx, &mut r, &theme, zoom);
            let (_, galley) = textes(&sortie)
                .into_iter()
                .find(|(_, g)| g.job.text == texte)
                .expect("ligne peinte");
            for (haut, bas, maillage) in ecarts(&galley) {
                assert!((haut - bas).abs() <= 1.0 / galley.pixels_per_point + 0.01);
                assert!(maillage <= 0.01, "maillage décalé de {maillage}");
            }
            let ou = if en_page { "page" } else { "note rapide" };
            for rangee in &galley.rows {
                let row = &rangee.row;
                let haut = row.glyphs.iter().map(haut_boite).fold(f32::INFINITY, f32::min);
                let bas = row
                    .glyphs
                    .iter()
                    .map(|g| haut_boite(g) + g.font_height)
                    .fold(f32::NEG_INFINITY, f32::max);
                let milieu = 0.5 * (haut + bas);
                let traits = &row.visuals.mesh.vertices[row.visuals.glyph_vertex_range.end..];
                let (dessous, dessus): (Vec<f32>, Vec<f32>) = traits
                    .iter()
                    .map(|v| v.pos.y)
                    .partition(|y| *y > milieu + 0.25 * (bas - haut));
                let centre = |ys: &[f32]| {
                    let (a, b) = ys.iter().fold((f32::INFINITY, f32::NEG_INFINITY), |(a, b), y| {
                        (a.min(*y), b.max(*y))
                    });
                    0.5 * (a + b)
                };
                assert!(
                    !dessous.is_empty() && !dessus.is_empty(),
                    "{ou} {zoom} : deux traits"
                );
                // Un seul niveau par sorte de trait (émoji compris) : l'épaisseur d'un trait.
                for ys in [&dessous, &dessus] {
                    let (a, b) = ys.iter().fold((f32::INFINITY, f32::NEG_INFINITY), |(a, b), y| {
                        (a.min(*y), b.max(*y))
                    });
                    assert!(b - a <= 2.01, "{ou} à {zoom} : traits de {a} à {b}");
                }
                let souligne = centre(&dessous);
                let barre = centre(&dessus);
                assert!(
                    (souligne - bas).abs() <= 1.0,
                    "{ou} à {zoom} : souligné à {souligne}, bas du texte à {bas}, rangée de {}",
                    row.size.y
                );
                assert!(
                    (barre - milieu).abs() <= 1.0,
                    "{ou} à {zoom} : barré à {barre}, milieu du texte à {milieu}"
                );
            }
        }
    }
}

/// La galerie d'egui (partagée avec son cache) n'est jamais modifiée : la copie centrée est
/// gardée d'une image à l'autre (même adresse : pas de recopie, ni de nouvel examen par les
/// polices de secours) et n'est pas décalée deux fois.
#[test]
fn galerie_centree_gardee_et_cache_d_egui_intact() {
    let ctx = contexte();
    let theme = Prereglage::Sombre.theme(Mode::Rapide);
    let mut r = rapide();
    let texte = &blocs()[1].text;
    let peinte = |sortie: &egui::FullOutput| {
        textes(sortie)
            .into_iter()
            .find(|(_, g)| &g.job.text == texte)
            .map(|(_, g)| g)
            .expect("ligne peinte")
    };
    let premiere = peinte(&images(&ctx, &mut r, &theme, 1.0));
    let seconde = peinte(&images(&ctx, &mut r, &theme, 1.0));
    assert!(
        Arc::ptr_eq(&premiere, &seconde),
        "même galerie centrée d'une image à l'autre"
    );
    // La galerie du cache d'egui, elle, est restée où egui l'a posée.
    let gabarit = rendu::Gabarit::nouveau(polices::courantes(&ctx), 1.0);
    let avance = ctx.fonts(|f| rendu::avance(f, &rendu::police(gabarit)));
    let doc = Document::depuis_blocs(blocs());
    let mise = mise_en_forme::mettre_en_forme(doc.ligne(1).as_ref(), &theme, None, avance, gabarit);
    let brute = ctx.fonts(|f| f.layout_job(mise.job));
    assert!(!Arc::ptr_eq(&brute, &seconde));
    let g_brut = &brute.rows[0].row.glyphs[0];
    let g_peint = &seconde.rows[0].row.glyphs[0];
    assert!(
        haut_boite(g_brut).abs() <= 0.5,
        "cache d'egui modifié : {}",
        haut_boite(g_brut)
    );
    assert!(g_peint.pos.y - g_brut.pos.y >= 2.0, "texte peint centré");
    let encore = centrage::centrer(brute);
    assert_eq!(
        encore.rows[0].row.glyphs[0].pos.y, g_peint.pos.y,
        "décalé une seule fois"
    );
}

/// FR-143 (revue) : la ligne de base des numéros ignore un indice (plus petit, posé plus bas),
/// mais garde « Petit » et, à la même taille, l'autre famille (chasse fixe) : la plus basse.
#[test]
fn ligne_de_base_sans_l_indice_avec_les_autres_polices() {
    use egui::text::{LayoutJob, TextFormat};
    use egui::{Align, FontFamily, FontId};
    let ctx = Context::default();
    let _ = ctx.run(RawInput::default(), |_| {});
    let format = |famille: FontFamily, taille: f32, valign: Align| TextFormat {
        font_id: FontId::new(taille, famille),
        valign,
        ..Default::default()
    };
    let mut job = LayoutJob::default();
    job.append("H", 0.0, format(FontFamily::Proportional, 14.0, Align::BOTTOM));
    job.append("ab", 0.0, format(FontFamily::Monospace, 14.0, Align::BOTTOM));
    job.append(
        "p",
        0.0,
        format(FontFamily::Proportional, 14.0 * 0.87, Align::BOTTOM),
    );
    let sans_indice = ctx.fonts(|f| f.layout_job(job.clone()));
    let attendue = ligne_de_base(&sans_indice);
    assert_eq!(
        centrage::ligne_de_base(&sans_indice),
        attendue,
        "toutes les polices de 14"
    );
    job.append("2", 0.0, format(FontFamily::Proportional, 9.8, Align::BOTTOM));
    let avec_indice = ctx.fonts(|f| f.layout_job(job));
    let indice = &avec_indice.rows[0].row.glyphs[4];
    let base_indice = avec_indice.rows[0].pos.y + haut_boite(indice) + indice.font_ascent;
    let base = centrage::ligne_de_base(&avec_indice);
    assert!(
        base.is_some_and(|b| base_indice > b + 0.5),
        "l'indice est plus bas : {base_indice} / {base:?}"
    );
    let autres = avec_indice.rows[0].row.glyphs[..4]
        .iter()
        .map(|g| avec_indice.rows[0].pos.y + haut_boite(g) + g.font_ascent)
        .reduce(f32::max);
    assert_eq!(base, autres, "seul l'indice est écarté");
}
