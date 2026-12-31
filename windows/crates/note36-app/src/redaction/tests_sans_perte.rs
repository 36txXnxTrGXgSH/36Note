//! Rien ne se perd ni ne change de place : ce qui est tapé, annulé, coupé ou collé va là où
//! l'utilisateur le voit, et le reste de la note ne bouge pas. Notes inventées.

use egui::epaint::Shape;
use egui::{CentralPanel, Context, Event, Frame, FullOutput, Key, Modifiers, RawInput};
use note36_core::modele::{Block, BlockType, ImageRef, TableData};

use super::*;
use crate::mode::Mode;
use crate::redaction::html::FAUX_PRESSE_PAPIERS;
use crate::redaction::vue_page::EnTete;
use crate::theme::Prereglage;

const CTRL: Modifiers = Modifiers::COMMAND;

fn texte(t: &str) -> Block {
    Block {
        text: t.to_owned(),
        ..Block::default()
    }
}

fn tableau(rows: &[&[&str]]) -> Block {
    Block {
        genre: BlockType::Table,
        table: Some(TableData {
            rows: rows
                .iter()
                .map(|l| l.iter().map(|c| (*c).to_owned()).collect())
                .collect(),
            header_row: true,
            ..TableData::default()
        }),
        ..Block::default()
    }
}

/// Note rapide « titre », tableau, « après ».
fn note(rows: &[&[&str]]) -> Redaction {
    Redaction::new(Document::depuis_blocs(vec![
        texte("titre"),
        tableau(rows),
        texte("après"),
    ]))
}

/// La même en vue complète.
fn page(rows: &[&[&str]]) -> Redaction {
    page_de(vec![texte("titre"), tableau(rows), texte("après")])
}

fn page_de(blocs: Vec<Block>) -> Redaction {
    Redaction::en_page(Document::depuis_blocs(blocs), EnTete::default())
}

/// Une image egui à l'instant `t` (secondes), dans le mode de la zone.
fn image(ctx: &Context, r: &mut Redaction, t: f64, events: Vec<Event>, modifiers: Modifiers) -> FullOutput {
    let entree = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(700.0, 500.0))),
        events,
        modifiers,
        time: Some(t),
        ..Default::default()
    };
    let mode = if r.page.is_some() {
        Mode::Complete
    } else {
        Mode::Rapide
    };
    let theme = Prereglage::Sombre.theme(mode);
    ctx.run(entree, |ctx| {
        CentralPanel::default().frame(Frame::NONE).show(ctx, |ui| {
            if r.page.is_some() {
                r.afficher_page(ui, &theme, None);
            } else {
                r.afficher(ui, &theme);
            }
        });
    })
}

/// Textes peints à l'écran, un par ligne.
fn peint(sortie: &FullOutput) -> String {
    fn lire(forme: &Shape, textes: &mut String) {
        match forme {
            Shape::Vec(formes) => formes.iter().for_each(|f| lire(f, textes)),
            Shape::Text(t) => {
                textes.push_str(&t.galley.job.text);
                textes.push('\n');
            }
            _ => {}
        }
    }
    let mut textes = String::new();
    sortie.shapes.iter().for_each(|c| lire(&c.shape, &mut textes));
    textes
}

/// Blocs en clair : « T:texte », « G:a|b/c|d » (grille), « I:id » (image).
fn resume(r: &Redaction) -> Vec<String> {
    r.edition
        .doc
        .blocs()
        .iter()
        .map(|b| match (&b.table, &b.image) {
            (Some(t), _) => {
                let rangees: Vec<String> = t.rows.iter().map(|l| l.join("|")).collect();
                format!("G:{}", rangees.join("/"))
            }
            (_, Some(i)) => format!("I:{}", i.id),
            _ => format!("T:{}", b.text),
        })
        .collect()
}

fn bloc_image(id: &str) -> Block {
    Block {
        genre: BlockType::Image,
        image: Some(ImageRef {
            width: 40,
            height: 20,
            ..ImageRef::nouvelle(id, "clé inventée")
        }),
        ..Block::default()
    }
}

/// (HTML, texte brut) mis au presse-papiers simulé.
fn presse_papiers() -> (String, String) {
    FAUX_PRESSE_PAPIERS.with(|f| f.borrow().clone().unwrap_or_default())
}

fn frappe(t: &str) -> Event {
    Event::Text(t.to_owned())
}

fn touche(key: Key, modifiers: Modifiers) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }
}

fn cellule(r: &Redaction, l: usize, c: usize) -> String {
    r.edition
        .tableau(1)
        .map(|t| t.rows[l][c].clone())
        .unwrap_or_default()
}

fn choisir(r: &mut Redaction, l: usize, c: usize) {
    r.cellules = Some(tableau_page::SelectionCellules {
        ligne: 1,
        ancre: (l, c),
        fin: (l, c),
    });
}

/// Deux notes dont le tableau est à la même place : Ctrl+Z dans la cellule de la seconde ne
/// ramène jamais ce qui a été tapé dans la première (peut-être protégée).
#[test]
fn annuler_dans_une_cellule_ne_ramene_pas_le_texte_d_une_autre_note() {
    let ctx = Context::default();
    let mut premiere = note(&[&["Lieu"], &["portail"]]);
    image(&ctx, &mut premiere, 1.0, vec![], Modifiers::NONE);
    premiere.ouvrir_cellule(1, 1, 0);
    image(&ctx, &mut premiere, 1.1, vec![], Modifiers::NONE);
    image(&ctx, &mut premiere, 1.2, vec![frappe(" bleu")], Modifiers::NONE);
    // Plus d'une seconde de calme : egui retient une étape d'annulation.
    image(&ctx, &mut premiere, 3.0, vec![], Modifiers::NONE);
    image(&ctx, &mut premiere, 5.0, vec![], Modifiers::NONE);
    assert_eq!(cellule(&premiere, 1, 0), "portail bleu");

    let mut seconde = note(&[&["Fruit"], &["poire"]]);
    image(&ctx, &mut seconde, 6.0, vec![], Modifiers::NONE);
    seconde.ouvrir_cellule(1, 1, 0);
    image(&ctx, &mut seconde, 6.1, vec![], Modifiers::NONE);
    image(&ctx, &mut seconde, 6.2, vec![frappe("s")], Modifiers::NONE);
    assert_eq!(cellule(&seconde, 1, 0), "poires");
    for k in 0..4 {
        let t = 7.0 + f64::from(k) * 0.1;
        image(&ctx, &mut seconde, t, vec![touche(Key::Z, CTRL)], CTRL);
        let lue = cellule(&seconde, 1, 0);
        assert!(lue == "poire" || lue == "poires", "Ctrl+Z n° {k} : {lue:?}");
    }
    assert_eq!(cellule(&seconde, 1, 0), "poire", "sa propre frappe s'annule");
}

/// Ctrl+Tab d'une note à l'autre, une cellule en saisie au même endroit dans les deux : chacune
/// garde sa propre annulation.
#[test]
fn deux_cellules_en_saisie_au_meme_endroit_ne_se_melangent_pas() {
    let ctx = Context::default();
    let mut premiere = note(&[&["Lieu"], &["portail"]]);
    let mut seconde = note(&[&["Fruit"], &["poire"]]);
    for (r, t, frappee) in [(&mut premiere, 1.0, " bleu"), (&mut seconde, 6.0, "s")] {
        image(&ctx, r, t, vec![], Modifiers::NONE);
        r.ouvrir_cellule(1, 1, 0);
        image(&ctx, r, t + 0.1, vec![], Modifiers::NONE);
        image(&ctx, r, t + 0.2, vec![frappe(frappee)], Modifiers::NONE);
        image(&ctx, r, t + 2.0, vec![], Modifiers::NONE);
        image(&ctx, r, t + 4.0, vec![], Modifiers::NONE);
    }
    // Retour à la première sans aucun clic, puis Ctrl+Z.
    for k in 0..4 {
        let t = 12.0 + f64::from(k) * 0.1;
        image(&ctx, &mut premiere, t, vec![touche(Key::Z, CTRL)], CTRL);
        let lue = cellule(&premiere, 1, 0);
        assert!(lue.starts_with("portail"), "Ctrl+Z n° {k} : {lue:?}");
    }
}

/// Note refermée ou verrouillée : egui ne garde rien du champ de sa cellule.
#[test]
fn l_etat_du_champ_part_avec_la_saisie() {
    let ctx = Context::default();
    let mut r = note(&[&["Lieu"], &["portail"]]);
    image(&ctx, &mut r, 1.0, vec![], Modifiers::NONE);
    r.ouvrir_cellule(1, 1, 0);
    image(&ctx, &mut r, 1.1, vec![], Modifiers::NONE);
    image(&ctx, &mut r, 1.2, vec![frappe("s")], Modifiers::NONE);
    let Some(id) = r.cellule.as_ref().map(|c| r.id_cellule(c)) else {
        panic!("cellule en saisie")
    };
    let garde = |ctx: &Context| egui::TextEdit::load_state(ctx, id).is_some();
    assert!(garde(&ctx));
    drop(r);
    assert!(!garde(&ctx));
}

/// Une cellule choisie, on tape « Total » : la saisie s'ouvre le curseur à la fin, même si la
/// dernière saisie dans cette cellule l'avait laissé au début.
#[test]
fn la_frappe_dans_une_cellule_choisie_garde_l_ordre_des_lettres() {
    let ctx = Context::default();
    let mut r = page(&[&["Poste", "Somme"], &["", ""]]);
    image(&ctx, &mut r, 1.0, vec![], Modifiers::NONE);
    r.ouvrir_cellule(1, 1, 0);
    image(&ctx, &mut r, 1.1, vec![], Modifiers::NONE);
    image(&ctx, &mut r, 1.2, vec![frappe("ab")], Modifiers::NONE);
    image(
        &ctx,
        &mut r,
        1.3,
        vec![touche(Key::Home, Modifiers::NONE)],
        Modifiers::NONE,
    );
    r.cellule = None;
    r.focus_demande = true;
    choisir(&mut r, 1, 0);
    image(&ctx, &mut r, 1.4, vec![], Modifiers::NONE);
    image(&ctx, &mut r, 1.5, vec![frappe("T")], Modifiers::NONE);
    image(&ctx, &mut r, 1.6, vec![frappe("otal")], Modifiers::NONE);
    assert_eq!(cellule(&r, 1, 0), "Total");
}

/// Une cellule sur plusieurs lignes (venue d'Excel ou du téléphone) : l'ouvrir ou la traverser
/// avec Tab n'y change rien.
#[test]
fn ouvrir_une_cellule_garde_ses_retours_a_la_ligne() {
    for mut r in [
        note(&[&["Adresse", "Ville"], &["12 rue Haute\n39100 Dole", "a\nb"]]),
        page(&[&["Adresse", "Ville"], &["12 rue Haute\n39100 Dole", "a\nb"]]),
    ] {
        let ctx = Context::default();
        image(&ctx, &mut r, 1.0, vec![], Modifiers::NONE);
        let generation = r.edition.generation;
        r.ouvrir_cellule(1, 1, 0);
        image(&ctx, &mut r, 1.1, vec![], Modifiers::NONE);
        image(&ctx, &mut r, 1.2, vec![], Modifiers::NONE);
        image(
            &ctx,
            &mut r,
            1.3,
            vec![touche(Key::Tab, Modifiers::NONE)],
            Modifiers::NONE,
        );
        image(&ctx, &mut r, 1.4, vec![], Modifiers::NONE);
        assert_eq!(cellule(&r, 1, 0), "12 rue Haute\n39100 Dole");
        assert_eq!(cellule(&r, 1, 1), "a\nb");
        assert_eq!(r.edition.generation, generation, "rien à enregistrer");
        // Une frappe garde les lignes ; un collage de plusieurs lignes devient des espaces.
        image(&ctx, &mut r, 1.5, vec![frappe("c")], Modifiers::NONE);
        image(
            &ctx,
            &mut r,
            1.6,
            vec![Event::Paste("d\ne".into())],
            Modifiers::NONE,
        );
        assert_eq!(cellule(&r, 1, 1), "a\nbcd e");
    }
}

/// Couper une sélection que le presse-papiers ne porterait pas en entier (images avec du texte,
/// tableau à images…) la copie sans rien retirer, et le dit.
#[test]
fn couper_ne_retire_pas_ce_qui_serait_perdu_au_collage() {
    let mut illustre = tableau(&[&["Pièce", "Vue"], &["écrou", ""]]);
    if let Some(t) = &mut illustre.table {
        assert!(t.ajouter_image_cellule(1, 1, ImageRef::nouvelle("vue", "clé inventée")));
    }
    let grille = || tableau(&[&["a", "b"], &["c", "d"]]);
    for blocs in [
        vec![texte("avant"), bloc_image("i"), texte("après")],
        vec![texte("avant"), grille(), texte("après")],
        vec![illustre, texte("")],
    ] {
        let ctx = Context::default();
        let mut r = page_de(blocs);
        image(&ctx, &mut r, 1.0, vec![], Modifiers::NONE);
        FAUX_PRESSE_PAPIERS.with(|f| *f.borrow_mut() = None);
        let avant = resume(&r);
        r.edition.tout_selectionner();
        let sortie = image(&ctx, &mut r, 1.1, vec![Event::Cut], CTRL);
        assert_eq!(resume(&r), avant);
        assert!(!presse_papiers().1.is_empty(), "copié : {avant:?}");
        assert!(peint(&sortie).contains("rien n’est retiré"), "{avant:?}");
    }
    // Un tableau seul se recolle : il est coupé.
    let ctx = Context::default();
    let mut r = page_de(vec![texte("avant"), grille(), texte("après")]);
    image(&ctx, &mut r, 1.0, vec![], Modifiers::NONE);
    r.edition.selectionner_ligne(1, false);
    image(&ctx, &mut r, 1.1, vec![Event::Cut], CTRL);
    assert_eq!(resume(&r), ["T:avant", "T:après"]);
    assert_eq!(presse_papiers().1.trim_end(), "a\tb\nc\td");
}

/// Note rapide : un tableau n'y est jamais coupé ; un avis le dit.
#[test]
fn couper_refuse_en_note_rapide_est_annonce() {
    let ctx = Context::default();
    let mut r = note(&[&["a", "b"]]);
    image(&ctx, &mut r, 1.0, vec![], Modifiers::NONE);
    r.edition.tout_selectionner();
    let sortie = image(&ctx, &mut r, 1.1, vec![Event::Cut], CTRL);
    assert_eq!(resume(&r), ["T:titre", "G:a|b", "T:après"]);
    assert!(peint(&sortie).contains("Rien n’est coupé"));
}

/// Des paragraphes et un tableau copiés ensemble : au collage, les paragraphes restent des
/// paragraphes au lieu de devenir des rangées.
#[test]
fn coller_des_paragraphes_et_un_tableau_garde_les_paragraphes() {
    let ctx = Context::default();
    let mut source = page_de(vec![
        texte("Le matin"),
        tableau(&[&["a", "b"], &["c", "d"]]),
        texte("Le soir"),
    ]);
    image(&ctx, &mut source, 1.0, vec![], Modifiers::NONE);
    source.edition.tout_selectionner();
    image(&ctx, &mut source, 1.1, vec![Event::Copy], CTRL);
    let copie = presse_papiers().1;
    let ctx = Context::default();
    let mut r = page_de(vec![texte("")]);
    image(&ctx, &mut r, 1.0, vec![], Modifiers::NONE);
    image(&ctx, &mut r, 1.1, vec![Event::Paste(copie)], CTRL);
    let lignes: Vec<String> = (0..r.edition.nb_lignes())
        .map(|n| r.edition.doc.texte(n).map_or("", |(t, _)| t).to_owned())
        .collect();
    assert_eq!(lignes.first().map(String::as_str), Some("Le matin"));
    assert_eq!(lignes.last().map(String::as_str), Some("Le soir"));
    for cellule in ["a", "b", "c", "d"] {
        assert!(
            lignes.iter().any(|l| l.contains(cellule)),
            "{cellule} : {lignes:?}"
        );
    }
    assert!(r.edition.doc.blocs().iter().all(|b| b.table.is_none()));
    FAUX_PRESSE_PAPIERS.with(|f| *f.borrow_mut() = None);
}

/// Coller par-dessus un tableau garde la grille collée, comme partout ailleurs dans la page.
#[test]
fn coller_sur_un_tableau_choisi_le_remplace_par_la_grille() {
    let ctx = Context::default();
    let grille = || Event::Paste("1\t2\n3\t4".into());
    let mut r = page(&[&["a"]]);
    image(&ctx, &mut r, 1.0, vec![], Modifiers::NONE);
    let depart = resume(&r);
    r.edition.selectionner_ligne(1, false);
    image(&ctx, &mut r, 1.1, vec![grille()], CTRL);
    assert_eq!(resume(&r), ["T:titre", "G:1|2/3|4", "T:après"]);
    assert!(r.edition.annuler(), "une seule étape");
    assert_eq!(resume(&r), depart);
    // Curseur à droite du tableau : la grille se pose dessous.
    r.apres_tableau = Some(1);
    image(&ctx, &mut r, 1.2, vec![grille()], CTRL);
    let grilles: Vec<String> = resume(&r).into_iter().filter(|b| b.starts_with("G:")).collect();
    assert_eq!(grilles, ["G:a", "G:1|2/3|4"]);
}

/// Cellules choisies : tout ce qui est tapé va dans la cellule, même deux lettres arrivées dans
/// la même image ou un mot validé par une méthode de saisie.
#[test]
fn la_frappe_sur_des_cellules_choisies_ne_va_jamais_dans_le_texte() {
    let composition = |t: &str| Event::Ime(egui::ImeEvent::Commit(t.to_owned()));
    for (evenements, attendu) in [
        (vec![frappe("T"), frappe("o")], "To"),
        (vec![composition("é"), composition("t")], "ét"),
    ] {
        let ctx = Context::default();
        let mut r = page(&[&["Poste"], &["ancien"]]);
        image(&ctx, &mut r, 1.0, vec![], Modifiers::NONE);
        choisir(&mut r, 1, 0);
        image(&ctx, &mut r, 1.1, evenements, Modifiers::NONE);
        image(&ctx, &mut r, 1.2, vec![frappe("tal")], Modifiers::NONE);
        assert_eq!(
            resume(&r),
            [
                "T:titre".to_owned(),
                format!("G:Poste/{attendu}tal"),
                "T:après".to_owned()
            ]
        );
    }
    // À droite du tableau : un paragraphe s'ouvre dessous.
    let ctx = Context::default();
    let mut r = page(&[&["Poste"]]);
    image(&ctx, &mut r, 1.0, vec![], Modifiers::NONE);
    r.apres_tableau = Some(1);
    image(&ctx, &mut r, 1.1, vec![composition("né")], Modifiers::NONE);
    assert_eq!(resume(&r), ["T:titre", "G:Poste", "T:né", "T:après"]);
}

/// Un collage refusé dans un tableau dit la vraie raison.
#[test]
fn collage_refuse_dans_un_tableau_dit_pourquoi() {
    let ctx = Context::default();
    let mut r = page(&[&["Poste"], &["ancien"]]);
    image(&ctx, &mut r, 1.0, vec![], Modifiers::NONE);
    choisir(&mut r, 1, 0);
    let long = "x".repeat(12_000);
    let sortie = image(&ctx, &mut r, 1.1, vec![Event::Paste(long)], CTRL);
    assert_eq!(cellule(&r, 1, 0), "ancien");
    let textes = peint(&sortie);
    assert!(textes.contains("10 000 caractères"), "{textes}");
    assert!(!textes.contains("5 000 lignes"), "{textes}");
}

/// « Remplacer » passe à l'occurrence suivante, même collée à celle qui vient d'être remplacée.
#[test]
fn remplacer_ne_saute_pas_l_occurrence_suivante() {
    let ctx = Context::default();
    let mut r = Redaction::new(Document::depuis_blocs(vec![texte("a;;;b;c")]));
    image(&ctx, &mut r, 1.0, vec![], Modifiers::NONE);
    r.recherche = Some(recherche::Recherche::default());
    if let Some(s) = &mut r.recherche {
        s.requete = ";".into();
    }
    r.aller_occurrence(true);
    for attendu in ["a;;b;c", "a;b;c", "ab;c", "abc"] {
        r.agir_recherche(&ctx, recherche::Demande::Remplacer);
        assert_eq!(resume(&r), [format!("T:{attendu}")]);
    }
}

/// Lecteur de codes-barres, logiciel d'expansion : tout arrive dans la même image. Entrée, Retour
/// arrière, Suppr, Tab et le collage suivent les lettres dans la cellule qui s'ouvre, et la suite va
/// dans la cellule suivante : le texte de la note ne change pas.
#[test]
fn cellule_qui_s_ouvre_les_touches_et_le_collage_y_vont_aussi() {
    let t = |key| touche(key, Modifiers::NONE);
    let colle = |t: &str| Event::Paste(t.to_owned());
    let mut ecarts = String::new();
    for (evenements, attendu) in [
        (
            vec![frappe("1"), frappe("23"), t(Key::Enter), frappe("45")],
            "123|/45|",
        ),
        (
            vec![frappe("1"), frappe("23"), t(Key::Tab), frappe("45")],
            "123|45/|",
        ),
        (
            vec![frappe("1é"), t(Key::Backspace), t(Key::Delete), frappe("2")],
            "12|/|",
        ),
        (vec![frappe("1"), colle("2\n3"), frappe("4")], "12 34|/|"),
        (vec![t(Key::F2), colle("a\tb\nc\td")], "a|b/c|d"),
        // Rien de tout cela n'a de sens dans la cellule : ignoré, jamais fait ailleurs.
        (
            vec![
                frappe("1"),
                t(Key::F5),
                touche(Key::D, CTRL),
                touche(Key::ArrowDown, Modifiers::ALT),
                Event::Cut,
                frappe("2"),
            ],
            "12|/|",
        ),
    ] {
        let ctx = Context::default();
        let mut r = page(&[&["Code", "Nom"], &["", ""], &["", ""]]);
        image(&ctx, &mut r, 1.0, vec![], Modifiers::NONE);
        r.edition.aller(Position::new(0, 2), false);
        choisir(&mut r, 1, 0);
        image(&ctx, &mut r, 1.1, evenements, Modifiers::NONE);
        image(&ctx, &mut r, 1.2, vec![], Modifiers::NONE);
        let voulu = ["T:titre", &format!("G:Code|Nom/{attendu}"), "T:après"];
        if resume(&r) != voulu {
            ecarts.push_str(&format!("{:?} au lieu de {voulu:?}\n", resume(&r)));
        }
    }
    assert!(ecarts.is_empty(), "{ecarts}");
}

/// Tab ou Entrée passe à une autre cellule : ce qui est tapé dans l'image suivante, avant que son
/// champ ait le clavier, n'est pas perdu.
#[test]
fn la_frappe_juste_apres_tab_va_dans_la_cellule_suivante() {
    for mut r in [
        note(&[&["Code", "Nom"], &["", ""]]),
        page(&[&["Code", "Nom"], &["", ""]]),
    ] {
        let ctx = Context::default();
        image(&ctx, &mut r, 1.0, vec![], Modifiers::NONE);
        r.ouvrir_cellule(1, 1, 0);
        image(&ctx, &mut r, 1.1, vec![], Modifiers::NONE);
        image(&ctx, &mut r, 1.2, vec![frappe("12")], Modifiers::NONE);
        let tab = touche(Key::Tab, Modifiers::NONE);
        image(&ctx, &mut r, 1.3, vec![tab], Modifiers::NONE);
        image(&ctx, &mut r, 1.4, vec![frappe("v")], Modifiers::NONE);
        image(&ctx, &mut r, 1.5, vec![frappe("is")], Modifiers::NONE);
        assert_eq!(resume(&r), ["T:titre", "G:Code|Nom/12|vis", "T:après"]);
    }
}

/// Cellule choisie puis tableau défilé hors de l'écran : taper le ramène à l'écran, et Retour
/// arrière corrige la cellule, pas le texte de la note.
#[test]
fn taper_dans_une_cellule_hors_de_l_ecran_l_y_ramene() {
    let lignes = "ligne\n".repeat(200);
    let mut blocs = vec![texte("titre"), tableau(&[&["Code"], &["ancien"]]), texte(&lignes)];
    for apres in [false, true] {
        if apres {
            // Le tableau sous le texte, puis dessus.
            blocs.swap(1, 2);
        }
        let ctx = Context::default();
        let mut r = page_de(blocs.clone());
        image(&ctx, &mut r, 1.0, vec![], Modifiers::NONE);
        let n = (0..r.edition.nb_lignes())
            .find(|&n| r.edition.tableau(n).is_some())
            .unwrap_or_default();
        // Le curseur du texte à l'autre bout de la note, donc le tableau hors de l'écran.
        let loin = if apres { 0 } else { r.edition.nb_lignes() - 1 };
        r.edition.aller(Position::new(loin, 0), false);
        image(&ctx, &mut r, 1.1, vec![], Modifiers::NONE);
        image(&ctx, &mut r, 1.2, vec![], Modifiers::NONE);
        let a_l_ecran = |r: &Redaction| (r.lignes_affichees.0..=r.lignes_affichees.1).contains(&n);
        assert!(!a_l_ecran(&r), "{:?}", r.lignes_affichees);
        let avant = r.edition.doc.texte(loin).map(|(t, _)| t.to_owned());
        r.cellules = Some(tableau_page::SelectionCellules {
            ligne: n,
            ancre: (1, 0),
            fin: (1, 0),
        });
        for (k, evenement) in [frappe("4"), frappe("5"), touche(Key::Backspace, Modifiers::NONE)]
            .into_iter()
            .enumerate()
        {
            let t = 1.3 + k as f64 * 0.1;
            image(&ctx, &mut r, t, vec![evenement], Modifiers::NONE);
        }
        for k in 0..3 {
            image(&ctx, &mut r, 1.7 + f64::from(k) * 0.1, vec![], Modifiers::NONE);
        }
        let lue = r.edition.tableau(n).map(|t| t.rows[1][0].clone());
        assert_eq!(lue.as_deref(), Some("4"));
        assert_eq!(r.edition.doc.texte(loin).map(|(t, _)| t.to_owned()), avant);
        assert!(
            a_l_ecran(&r),
            "tableau en {n}, à l'écran : {:?}",
            r.lignes_affichees
        );
        // La saisie continue là où elle se voit.
        image(&ctx, &mut r, 2.1, vec![frappe("6")], Modifiers::NONE);
        image(&ctx, &mut r, 2.2, vec![], Modifiers::NONE);
        let lue = r.edition.tableau(n).map(|t| t.rows[1][0].clone());
        assert_eq!(lue.as_deref(), Some("46"));
        assert!(
            a_l_ecran(&r),
            "tableau en {n}, à l'écran : {:?}",
            r.lignes_affichees
        );
        // Des cellules choisies puis vidées restent à l'écran elles aussi.
        r.cellule = None;
        r.focus_demande = true;
        r.cellules = Some(tableau_page::SelectionCellules {
            ligne: n,
            ancre: (0, 0),
            fin: (0, 0),
        });
        image(&ctx, &mut r, 2.3, vec![], Modifiers::NONE);
        let suppr = touche(Key::Delete, Modifiers::NONE);
        image(&ctx, &mut r, 2.4, vec![suppr], Modifiers::NONE);
        image(&ctx, &mut r, 2.5, vec![], Modifiers::NONE);
        let lue = r.edition.tableau(n).map(|t| t.rows[0][0].clone());
        assert_eq!(lue.as_deref(), Some(""));
        assert!(a_l_ecran(&r), "vidées : {:?}", r.lignes_affichees);
    }
}

/// Cellule en saisie, page défilée plus loin à la molette, puis frappe : elle va dans la cellule, qui
/// revient à l'écran.
#[test]
fn taper_apres_avoir_defile_loin_de_la_cellule_en_saisie() {
    let ctx = Context::default();
    let mut r = page_de(vec![
        texte("titre"),
        tableau(&[&["Code"], &["ab"]]),
        texte(&"ligne\n".repeat(200)),
    ]);
    image(&ctx, &mut r, 1.0, vec![], Modifiers::NONE);
    r.ouvrir_cellule(1, 1, 0);
    image(&ctx, &mut r, 1.1, vec![], Modifiers::NONE);
    image(&ctx, &mut r, 1.2, vec![frappe("c")], Modifiers::NONE);
    let molette = |y: f32| {
        vec![
            Event::PointerMoved(pos2(300.0, 300.0)),
            Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: vec2(0.0, y),
                modifiers: Modifiers::NONE,
            },
        ]
    };
    for k in 0..20 {
        image(
            &ctx,
            &mut r,
            1.3 + f64::from(k) * 0.1,
            molette(-200.0),
            Modifiers::NONE,
        );
    }
    assert!(r.lignes_affichees.0 > 1, "{:?}", r.lignes_affichees);
    for (k, evenement) in [frappe("d"), touche(Key::Backspace, Modifiers::NONE), frappe("e")]
        .into_iter()
        .enumerate()
    {
        image(
            &ctx,
            &mut r,
            4.0 + k as f64 * 0.1,
            vec![evenement],
            Modifiers::NONE,
        );
    }
    image(&ctx, &mut r, 4.5, vec![], Modifiers::NONE);
    assert_eq!(cellule(&r, 1, 0), "abce");
    assert!(r.lignes_affichees.0 <= 1, "à l'écran : {:?}", r.lignes_affichees);
}

/// La vue ne suit plus le curseur du texte quand la saisie est dans un tableau, mais « Suivant » de la
/// recherche y va toujours.
#[test]
fn la_recherche_va_a_l_occurrence_meme_avec_une_cellule_ouverte() {
    for cellules_choisies in [false, true] {
        let ctx = Context::default();
        let mut blocs = vec![texte("titre"), tableau(&[&["Code"], &["ab"]])];
        blocs.push(texte(&format!("{}cible", "ligne\n".repeat(200))));
        let mut r = page_de(blocs);
        image(&ctx, &mut r, 1.0, vec![], Modifiers::NONE);
        if cellules_choisies {
            r.focus_demande = true;
            r.cellules = Some(tableau_page::SelectionCellules {
                ligne: 1,
                ancre: (0, 0),
                fin: (0, 0),
            });
        } else {
            r.ouvrir_cellule(1, 1, 0);
        }
        image(&ctx, &mut r, 1.1, vec![], Modifiers::NONE);
        image(&ctx, &mut r, 1.2, vec![], Modifiers::NONE);
        assert_eq!(r.lignes_affichees.0, 0);
        r.recherche = Some(recherche::Recherche {
            requete: "cible".to_owned(),
            ..Default::default()
        });
        r.agir_recherche(&ctx, recherche::Demande::Suivante);
        for k in 0..3 {
            image(&ctx, &mut r, 1.3 + f64::from(k) * 0.1, vec![], Modifiers::NONE);
        }
        let n = r.edition.curseur.ligne;
        let (a, b) = r.lignes_affichees;
        assert!((a..=b).contains(&n), "occurrence en {n}, à l'écran : {a} à {b}");
    }
}

/// Un tableau coupé puis collé revient tel quel : une seule colonne, guillemets, retours à la ligne,
/// en-tête et mise en forme des cellules.
#[test]
fn tableau_coupe_puis_colle_revient_a_l_identique() {
    let mut en_forme = tableau(&[&["Pièce", "Nombre"], &["écrou", "12"]]);
    if let Some(t) = &mut en_forme.table {
        let portion = note36_core::modele::StyleSpan {
            bold: true,
            highlight: Some(1),
            ..note36_core::modele::StyleSpan::nouvelle(0, 5)
        };
        t.definir_portions_cellule(1, 0, vec![portion]);
    }
    for bloc in [
        tableau(&[&["Courses"], &["pain"], &["lait"]]),
        tableau(&[&["Pièce", "Vue"], &["\"idem", "x"], &["a", "b"]]),
        tableau(&[&["Adresse", "Ville"], &["12 rue Haute\nau fond", "Dole"]]),
        en_forme,
    ] {
        let ctx = Context::default();
        let table = bloc.table.clone();
        let mut r = page_de(vec![texte("avant"), bloc, texte("après")]);
        image(&ctx, &mut r, 1.0, vec![], Modifiers::NONE);
        r.edition.selectionner_ligne(1, false);
        image(&ctx, &mut r, 1.1, vec![Event::Cut], CTRL);
        assert_eq!(resume(&r), ["T:avant", "T:après"]);
        let copie = presse_papiers().1;
        image(&ctx, &mut r, 1.2, vec![Event::Paste(copie)], CTRL);
        let colles: Vec<_> = r
            .edition
            .doc
            .blocs()
            .iter()
            .filter_map(|b| b.table.clone())
            .collect();
        assert_eq!(colles, table.into_iter().collect::<Vec<_>>(), "{:?}", resume(&r));
        // Le même texte copié ailleurs ensuite reste du texte.
        let ailleurs = ("<p>pain</p>".to_owned(), "pain".to_owned());
        FAUX_PRESSE_PAPIERS.with(|f| *f.borrow_mut() = Some(ailleurs));
        image(&ctx, &mut r, 1.3, vec![Event::Paste("pain".into())], CTRL);
        let tableaux = r.edition.doc.blocs().iter().filter(|b| b.table.is_some());
        assert_eq!(tableaux.count(), 1);
    }
    // Un tableau d'une case coupé, puis le même mot copié ailleurs : c'est le mot qui est collé.
    let ctx = Context::default();
    let mut r = page_de(vec![texte("avant"), tableau(&[&["Total"]]), texte("")]);
    image(&ctx, &mut r, 1.0, vec![], Modifiers::NONE);
    r.edition.selectionner_ligne(1, false);
    image(&ctx, &mut r, 1.1, vec![Event::Cut], CTRL);
    let ailleurs = ("<b>Total</b>".to_owned(), "Total".to_owned());
    FAUX_PRESSE_PAPIERS.with(|f| *f.borrow_mut() = Some(ailleurs));
    image(&ctx, &mut r, 1.2, vec![Event::Paste("Total".into())], CTRL);
    assert_eq!(resume(&r), ["T:avant", "T:Total"]);
    FAUX_PRESSE_PAPIERS.with(|f| *f.borrow_mut() = None);
}
