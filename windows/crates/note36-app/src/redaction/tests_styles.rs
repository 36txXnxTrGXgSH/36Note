//! FR-139 : menu « Styles » par de vrais événements egui (raccourcis, Entrée et Tab dans un bloc
//! de code, annuler, copier / coller interne), rendu (bande et fonds du code dans les 27 thèmes,
//! chapeau, majuscules affichées) et presse-papiers HTML. Captures PNG pour un humain avec la
//! variable `NOTE36_APERCUS`. Notes inventées.

use egui::{CentralPanel, Context, Event, Frame, Key, Modifiers, RawInput, Shape};
use note36_core::modele::{Block, BlockType, STYLE_CHAPEAU, STYLE_CODE, StyleSpan};

use super::menu_styles::{self, EtatStyles, Style};
use super::styles_texte::fond_code;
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

fn rapide(blocs: Vec<Block>) -> Redaction {
    Redaction::new(Document::depuis_blocs(blocs))
}

fn page(blocs: Vec<Block>) -> Redaction {
    Redaction::en_page(
        Document::depuis_blocs(blocs),
        vue_page::EnTete {
            titre: "Mémo technique".to_owned(),
            info: "lundi 21 décembre 2026".to_owned(),
            saisie: None,
            valide: None,
        },
    )
}

/// Une image de la zone ; rend la sortie (formes peintes).
fn image(
    ctx: &Context,
    r: &mut Redaction,
    events: Vec<Event>,
    modifiers: Modifiers,
    theme: &Theme,
) -> egui::FullOutput {
    let entree = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(900.0, 600.0))),
        events,
        modifiers,
        ..Default::default()
    };
    ctx.run(entree, |ctx| {
        CentralPanel::default().frame(Frame::NONE).show(ctx, |ui| {
            if r.page.is_some() {
                r.afficher_page(ui, theme, None);
            } else {
                r.afficher(ui, theme);
            }
        });
    })
}

fn touche(key: Key, modifiers: Modifiers) -> Event {
    Event::Key {
        key,
        physical_key: Some(key),
        pressed: true,
        repeat: false,
        modifiers,
    }
}

const CTRL_MAJ: Modifiers = Modifiers::COMMAND.plus(Modifiers::SHIFT);

fn sombre() -> Theme {
    Prereglage::Sombre.theme(Mode::Rapide)
}

/// Zone prête (focus pris) et son contexte.
fn pret(r: &mut Redaction, theme: &Theme) -> Context {
    let ctx = Context::default();
    r.demander_focus();
    image(&ctx, r, vec![], Modifiers::NONE, theme);
    image(&ctx, r, vec![], Modifiers::NONE, theme);
    ctx
}

#[test]
fn raccourcis_en_ligne_et_frappe_dans_le_code() {
    let t = sombre();
    let mut r = rapide(vec![bloc("Mémo\nlancer cargo test ici")]);
    let ctx = pret(&mut r, &t);
    // « cargo » sélectionné, Ctrl+Maj+E : code en ligne.
    r.edition.aller(Position::new(1, 7), false);
    r.edition.aller(Position::new(1, 12), true);
    image(&ctx, &mut r, vec![touche(Key::E, CTRL_MAJ)], CTRL_MAJ, &t);
    let spans = &r.edition.doc.blocs()[0].spans;
    assert!(spans.iter().any(|s| s.code), "{spans:?}");
    assert!(r.etat_barre().styles.code);
    // Ctrl+E seul ne pose rien en mode rapide (en page : Centrer).
    image(
        &ctx,
        &mut r,
        vec![touche(Key::E, Modifiers::COMMAND)],
        Modifiers::COMMAND,
        &t,
    );
    // Frappe à l'intérieur et juste après le code : le style suit.
    r.edition.aller(Position::new(1, 9), false);
    image(&ctx, &mut r, vec![Event::Text("X".into())], Modifiers::NONE, &t);
    r.edition.aller(Position::new(1, 13), false);
    image(&ctx, &mut r, vec![Event::Text("Y".into())], Modifiers::NONE, &t);
    let vue = r.edition.doc.ligne(1).unwrap();
    assert_eq!(vue.texte, "lancer caXrgoY test ici");
    let code: Vec<(i32, i32)> = vue
        .portions
        .iter()
        .filter(|s| s.code)
        .map(|s| (s.start, s.end))
        .collect();
    assert_eq!(code, [(7, 14)]);
    // Ctrl+Maj+M, Ctrl+Maj+U, Ctrl+Maj+H, Ctrl+Maj+, (AZERTY : « ? »), Ctrl+Espace.
    r.edition.aller(Position::new(1, 15), false);
    r.edition.aller(Position::new(1, 19), true);
    for (k, lu) in [
        (Key::U, (|s: &EtatStyles| s.majuscules) as fn(&EtatStyles) -> bool),
        (Key::H, |s| s.surligneur),
        (Key::Questionmark, |s| s.petit),
    ] {
        image(&ctx, &mut r, vec![touche(k, CTRL_MAJ)], CTRL_MAJ, &t);
        assert!(lu(&r.etat_barre().styles), "{k:?}");
    }
    assert!(
        !r.edition.etat_styles(true).permis(Style::MachineAEcrire),
        "déjà à chasse fixe"
    );
    image(
        &ctx,
        &mut r,
        vec![touche(Key::Space, Modifiers::COMMAND)],
        Modifiers::COMMAND,
        &t,
    );
    let e = r.etat_barre().styles;
    assert!(!e.majuscules && !e.surligneur && !e.petit, "{e:?}");
    // Le texte enregistré n'est jamais mis en capitales.
    assert!(
        r.edition.doc.blocs().iter().any(|b| b.text.contains("test")),
        "{:?}",
        r.edition.doc.blocs()
    );
}

#[test]
fn bloc_de_code_entree_tab_coller_et_annuler() {
    let t = sombre();
    let mut r = rapide(vec![bloc("Script\nfn main() {\nAprès")]);
    let ctx = pret(&mut r, &t);
    r.edition.aller(Position::new(1, 11), false);
    // Ctrl+Maj+C arrive en « copier » avec Maj enfoncée.
    image(&ctx, &mut r, vec![Event::Copy], CTRL_MAJ, &t);
    assert!(r.edition.dans_le_code());
    assert!(r.etat_barre().styles.bloc_code);
    // Entrée reste dans le bloc ; Tab = quatre espaces ; un collage y est du texte brut.
    image(
        &ctx,
        &mut r,
        vec![touche(Key::Enter, Modifiers::NONE)],
        Modifiers::NONE,
        &t,
    );
    image(
        &ctx,
        &mut r,
        vec![touche(Key::Tab, Modifiers::NONE)],
        Modifiers::NONE,
        &t,
    );
    image(
        &ctx,
        &mut r,
        vec![Event::Paste("println!();\n\n    // fin".into())],
        Modifiers::NONE,
        &t,
    );
    let code: Vec<&Block> = r.edition.doc.blocs().iter().filter(|b| b.est_code()).collect();
    assert_eq!(code.len(), 1);
    assert_eq!(code[0].text, "fn main() {\n    println!();\n\n    // fin");
    // Entrée, puis Entrée sur la ligne vide finale : on sort du bloc.
    image(
        &ctx,
        &mut r,
        vec![touche(Key::Enter, Modifiers::NONE)],
        Modifiers::NONE,
        &t,
    );
    image(
        &ctx,
        &mut r,
        vec![touche(Key::Enter, Modifiers::NONE)],
        Modifiers::NONE,
        &t,
    );
    assert!(!r.edition.dans_le_code());
    image(&ctx, &mut r, vec![Event::Text("}".into())], Modifiers::NONE, &t);
    let lignes: Vec<String> = (0..r.edition.nb_lignes())
        .map(|n| {
            r.edition
                .doc
                .texte(n)
                .map(|(t, _)| t.to_owned())
                .unwrap_or_default()
        })
        .collect();
    assert_eq!(
        lignes,
        [
            "Script",
            "fn main() {",
            "    println!();",
            "",
            "    // fin",
            "}",
            "Après"
        ]
    );
    assert!(!r.edition.doc.dans_le_code(5));
    // Annuler : le style posé s'annule en une étape (après la frappe et les collages).
    let avant = r.edition.doc.blocs().to_vec();
    r.edition.aller(Position::new(6, 2), false);
    image(&ctx, &mut r, vec![touche(Key::P, CTRL_MAJ)], CTRL_MAJ, &t);
    assert!(r.edition.doc.blocs().iter().any(Block::est_chapeau));
    image(
        &ctx,
        &mut r,
        vec![touche(Key::Z, Modifiers::COMMAND)],
        Modifiers::COMMAND,
        &t,
    );
    assert_eq!(r.edition.doc.blocs(), avant.as_slice());
}

#[test]
fn ctrl_e_centre_toujours_en_page() {
    let t = Prereglage::Clair.theme(Mode::Complete);
    let mut r = page(vec![bloc("Un paragraphe à centrer")]);
    let ctx = pret(&mut r, &t);
    r.edition.aller(Position::new(0, 4), false);
    image(
        &ctx,
        &mut r,
        vec![touche(Key::E, Modifiers::COMMAND)],
        Modifiers::COMMAND,
        &t,
    );
    assert_eq!(r.edition.doc.blocs()[0].alignement.as_deref(), Some("CENTRE"));
    assert!(r.edition.doc.blocs()[0].spans.is_empty());
    image(&ctx, &mut r, vec![touche(Key::E, CTRL_MAJ)], CTRL_MAJ, &t);
    assert!(r.edition.doc.blocs()[0].spans.iter().any(|s| s.code));
}

#[test]
fn copier_coller_interne_garde_les_styles_et_sans_mise_en_forme_les_retire() {
    let t = Prereglage::Sombre.theme(Mode::Complete);
    let blocs = vec![
        Block {
            style: Some(STYLE_CHAPEAU.to_owned()),
            ..bloc("Une introduction")
        },
        Block {
            spans: vec![
                StyleSpan {
                    code: true,
                    ..StyleSpan::nouvelle(4, 8)
                },
                StyleSpan {
                    majuscules: true,
                    ..StyleSpan::nouvelle(9, 13)
                },
                StyleSpan {
                    mono: true,
                    ..StyleSpan::nouvelle(19, 21)
                },
            ],
            ..bloc("Lan make tout avec tt")
        },
        Block {
            style: Some(STYLE_CODE.to_owned()),
            ..bloc("a <b>\n\tc & d")
        },
        bloc("fin"),
    ];
    let mut r = page(blocs);
    let ctx = pret(&mut r, &t);
    r.edition.aller(Position::new(0, 0), false);
    r.edition.aller(Position::new(4, 0), true);
    image(&ctx, &mut r, vec![Event::Copy], Modifiers::COMMAND, &t);
    let (html, texte) = html::FAUX_PRESSE_PAPIERS.with(|f| f.borrow().clone()).unwrap();
    assert!(html.contains("<p class=\"lead\""), "{html}");
    assert!(html.contains("<code>make</code>"), "{html}");
    assert!(html.contains("text-transform:uppercase"), "{html}");
    assert!(html.contains("<tt>"), "{html}");
    assert!(
        html.contains("<pre><code>a &lt;b&gt;\n\tc &amp; d</code></pre>"),
        "{html}"
    );
    assert!(texte.contains("tout"), "le texte copié garde sa casse d’origine");
    // Collé à la fin : les styles reviennent.
    r.edition.fin(false, true);
    image(
        &ctx,
        &mut r,
        vec![touche(Key::Enter, Modifiers::NONE)],
        Modifiers::NONE,
        &t,
    );
    image(
        &ctx,
        &mut r,
        vec![Event::Paste(texte.clone())],
        Modifiers::NONE,
        &t,
    );
    let blocs = r.edition.doc.blocs();
    let colles = &blocs[blocs.len() - 3..];
    assert!(colles[0].est_chapeau(), "{colles:?}");
    assert!(colles[1].spans.iter().any(|s| s.code));
    assert!(colles[1].spans.iter().any(|s| s.majuscules));
    assert!(colles[1].spans.iter().any(|s| s.mono));
    assert!(colles[2].est_code());
    assert_eq!(colles[2].text, "a <b>\n\tc & d");
    // « Coller sans mise en forme » (Ctrl+Maj+V) : rien ne revient. (Le document finit par le
    // bloc de code collé : deux Entrée pour en sortir.)
    r.edition.fin(false, true);
    image(
        &ctx,
        &mut r,
        vec![touche(Key::Enter, Modifiers::NONE)],
        Modifiers::NONE,
        &t,
    );
    image(
        &ctx,
        &mut r,
        vec![touche(Key::Enter, Modifiers::NONE)],
        Modifiers::NONE,
        &t,
    );
    assert!(!r.edition.dans_le_code());
    let n = r.edition.doc.blocs().len();
    image(&ctx, &mut r, vec![Event::Paste(texte)], Modifiers::SHIFT, &t);
    let nouveaux = &r.edition.doc.blocs()[n - 1..];
    assert!(
        nouveaux.iter().all(|b| b.style.is_none() && b.spans.is_empty()),
        "{nouveaux:?}"
    );
}

#[test]
fn import_html_d_autres_logiciels() {
    let c = html::importer(
        "<p class=\"lead\">Intro</p><p>Un <kbd>Ctrl</kbd> et <span style=\"font-family:Courier New\">tt</span> \
         <small>petit</small> <span style=\"text-transform:uppercase\">haut</span> \
         <span style=\"background-color:#ffff00\">jaune</span></p><pre>\n  x = 1\n\n  y</pre>",
    );
    assert_eq!(c.texte, "Intro\nUn Ctrl et tt petit haut jaune\n  x = 1\n\n  y");
    assert_eq!(
        c.styles,
        [
            Some("chapeau".to_owned()),
            None,
            Some("code".to_owned()),
            Some("code".to_owned()),
            Some("code".to_owned())
        ]
    );
    let a = |attribut| {
        c.portions.iter().any(|p| {
            p.changements
                .contains(&note36_core::styles::Changement::attribut(attribut, true))
        })
    };
    use note36_core::styles::Attribut;
    assert!(a(Attribut::Code) && a(Attribut::Mono) && a(Attribut::Majuscules));
    assert!(
        c.portions
            .iter()
            .any(|p| p.changements.iter().any(|ch| ch.cran == Some(-1)))
    );
    assert!(
        c.portions
            .iter()
            .any(|p| p.changements.iter().any(|ch| ch.surligneur.is_some()))
    );
}

/// La bande du bloc de code et le fond du code en ligne sont peints, dans la couleur
/// [`fond_code`], dans les 27 thèmes des deux modes ; le texte du code y reste lisible.
#[test]
fn fonds_du_code_peints_dans_tous_les_themes() {
    let blocs = || {
        vec![
            bloc("Mémo"),
            Block {
                spans: vec![StyleSpan {
                    code: true,
                    ..StyleSpan::nouvelle(4, 9)
                }],
                ..bloc("Lan make tout")
            },
            Block {
                style: Some(STYLE_CODE.to_owned()),
                ..bloc("let a = 1;\nlet b = 2;")
            },
        ]
    };
    for prereglage in Prereglage::TOUS {
        for mode in [Mode::Rapide, Mode::Complete] {
            let t = prereglage.theme(mode);
            let mut r = if mode == Mode::Complete {
                page(blocs())
            } else {
                rapide(blocs())
            };
            let ctx = Context::default();
            image(&ctx, &mut r, vec![], Modifiers::NONE, &t);
            let sortie = image(&ctx, &mut r, vec![], Modifiers::NONE, &t);
            let fond = fond_code(&t);
            let rects = sortie
                .shapes
                .iter()
                .filter(|c| matches!(&c.shape, Shape::Rect(rect) if rect.fill == fond))
                .count();
            // Code en ligne + deux lignes de bande.
            assert!(rects >= 3, "{prereglage:?} {mode:?} : {rects} fond(s)");
            let lisible = crate::theme::contraste(t.texte, fond);
            assert!(
                lisible >= styles_texte::CONTRASTE_CODE
                    || lisible >= crate::theme::contraste(t.texte, t.fond_edition) - 0.5,
                "{prereglage:?} {mode:?} : {lisible:.2}:1"
            );
        }
    }
}

#[test]
fn chapeau_plus_haut_en_mode_rapide_et_majuscules_affichees() {
    let t = sombre();
    let mut r = rapide(vec![
        bloc("Titre"),
        Block {
            style: Some(STYLE_CHAPEAU.to_owned()),
            ..bloc("Introduction")
        },
        Block {
            spans: vec![StyleSpan {
                majuscules: true,
                ..StyleSpan::nouvelle(0, 5)
            }],
            ..bloc("salut tout le monde")
        },
    ]);
    let ctx = Context::default();
    image(&ctx, &mut r, vec![], Modifiers::NONE, &t);
    let sortie = image(&ctx, &mut r, vec![], Modifiers::NONE, &t);
    assert_eq!(r.hauteurs[0], 22.0);
    assert_eq!(r.hauteurs[1], 28.0, "chapeau : rangée plus haute");
    assert_eq!(r.hauteurs[2], 22.0);
    let textes: Vec<String> = sortie
        .shapes
        .iter()
        .filter_map(|c| match &c.shape {
            Shape::Text(t) => Some(t.galley.job.text.clone()),
            _ => None,
        })
        .collect();
    assert!(textes.iter().any(|t| t == "SALUT tout le monde"), "{textes:?}");
    assert_eq!(r.edition.doc.blocs()[2].text, "salut tout le monde");
    // Le numéro de la ligne du chapeau est au milieu de sa rangée de 28 px.
    assert_eq!(r.milieu_numero(1), 14.0);
    assert_eq!(r.milieu_numero(2), 11.0);
}

#[test]
fn le_bloc_de_code_en_page_ne_va_pas_a_la_ligne_et_defile() {
    let t = Prereglage::Sombre.theme(Mode::Complete);
    let longue = format!("let x = \"{}\";", "a".repeat(200));
    let mut r = page(vec![
        bloc("Avant"),
        Block {
            style: Some(STYLE_CODE.to_owned()),
            ..bloc(&longue)
        },
        bloc("Après"),
    ]);
    let ctx = pret(&mut r, &t);
    let hauteur_code = r.hauteurs[1];
    assert!(
        hauteur_code < 2.0 * vue_page::hauteur_normale(1.0),
        "une seule rangée : {hauteur_code}"
    );
    // Curseur en fin de la longue ligne : le bloc défile pour le montrer.
    r.edition.aller(Position::new(1, longue.chars().count()), false);
    for _ in 0..3 {
        image(&ctx, &mut r, vec![], Modifiers::NONE, &t);
    }
    let id = r.edition.doc.blocs()[1].id.clone();
    let decalage = ctx.data(|d| d.get_temp::<f32>(egui::Id::new(("36note-defilement-code", id.as_str()))));
    assert!(decalage.is_some_and(|d| d > 100.0), "{decalage:?}");
}

#[test]
fn entrees_du_menu_et_rendu_propre() {
    let t = sombre();
    let etat = EtatStyles {
        possible: true,
        rapide: true,
        code: true,
        ..EtatStyles::default()
    };
    let ctx = Context::default();
    let mut choisi = None;
    let sortie = ctx.run(RawInput::default(), |ctx| {
        CentralPanel::default().show(ctx, |ui| {
            choisi = menu_styles::liste(ui, &t, &etat);
        });
    });
    assert!(choisi.is_none());
    let textes: Vec<String> = sortie
        .shapes
        .iter()
        .filter_map(|c| match &c.shape {
            Shape::Text(t) => Some(t.galley.job.text.clone()),
            _ => None,
        })
        .collect();
    for attendu in [
        "Code en ligne",
        "MAJUSCULES",
        "Chapeau",
        " Bloc de code ",
        "déjà",
        "Ctrl+Maj+E",
        "Ctrl+Espace",
    ] {
        assert!(textes.iter().any(|t| t == attendu), "{attendu} : {textes:?}");
    }
    assert_eq!(
        textes.iter().filter(|t| *t == "✔").count(),
        2,
        "code et machine à écrire (déjà)"
    );
}

/// Captures PNG pour un humain (variable `NOTE36_APERCUS` : dossier de sortie) ; sans la
/// variable, ne fait rien.
#[test]
fn apercus_styles_png() {
    use crate::theme::tests_lisibilite::{Rendu, rasteriser};
    let Some(dossier) = std::env::var_os("NOTE36_APERCUS").map(std::path::PathBuf::from) else {
        return;
    };
    std::fs::create_dir_all(&dossier).unwrap();
    let blocs = || {
        vec![
            bloc("Installer le poste de travail"),
            Block {
                style: Some(STYLE_CHAPEAU.to_owned()),
                ..bloc("Les étapes pour préparer un nouveau poste, de la copie des sources aux tests.")
            },
            Block {
                spans: vec![
                    StyleSpan {
                        code: true,
                        ..StyleSpan::nouvelle(7, 18)
                    },
                    StyleSpan {
                        highlight: Some(menu_styles::TEINTE_SURLIGNEUR),
                        ..StyleSpan::nouvelle(24, 44)
                    },
                ],
                ..bloc("Lancer cargo build puis vérifier le résultat.")
            },
            Block {
                spans: vec![
                    StyleSpan {
                        majuscules: true,
                        ..StyleSpan::nouvelle(0, 9)
                    },
                    StyleSpan {
                        size_step: -1,
                        ..StyleSpan::nouvelle(10, 46)
                    },
                    StyleSpan {
                        mono: true,
                        ..StyleSpan::nouvelle(49, 57)
                    },
                ],
                ..bloc("Attention (les fichiers de test sont inventés) : notes.md")
            },
            Block {
                style: Some(STYLE_CODE.to_owned()),
                ..bloc("fn main() {\n    let total = 2 + 2;\n    println!(\"{total}\");\n}")
            },
            bloc("Fin du mémo."),
        ]
    };
    let scenes = [
        ("fr139-note-rapide-sombre.png", Prereglage::Sombre, false),
        ("fr139-note-rapide-clair.png", Prereglage::Clair, false),
        ("fr139-vue-complete-sepia.png", Prereglage::Sepia, true),
        ("fr139-vue-complete-sombre.png", Prereglage::Sombre, true),
    ];
    for (nom, prereglage, en_page) in scenes {
        let mode = if en_page { Mode::Complete } else { Mode::Rapide };
        let theme = prereglage.theme(mode);
        let mut r = if en_page { page(blocs()) } else { rapide(blocs()) };
        r.titre_en_gras = !en_page;
        r.edition.curseur = Position::new(5, 4);
        let mut rendu = Rendu::nouveau();
        crate::theme::appliquer(&theme, &rendu.ctx);
        let etat = r.edition.etat_styles(!en_page);
        let dessiner = |rendu: &mut Rendu, r: &mut Redaction| {
            rendu.image(|ctx| {
                CentralPanel::default().frame(Frame::NONE).show(ctx, |ui| {
                    ui.painter().rect_filled(ui.max_rect(), 0.0, theme.fond);
                    if en_page {
                        r.afficher_page(ui, &theme, None);
                    } else {
                        r.afficher(ui, &theme);
                    }
                });
                // Le menu ouvert, à droite.
                egui::Area::new(egui::Id::new("fr139-apercu-menu"))
                    .fixed_pos(pos2(560.0, 300.0))
                    .show(ctx, |ui| {
                        Frame::menu(ui.style()).show(ui, |ui| {
                            menu_styles::liste(ui, &theme, &etat);
                        });
                    });
            })
        };
        let mut sortie = dessiner(&mut rendu, &mut r);
        for _ in 0..2 {
            sortie = dessiner(&mut rendu, &mut r);
        }
        rasteriser(&rendu, &sortie, theme.fond)
            .save(dossier.join(nom))
            .unwrap();
    }
}
