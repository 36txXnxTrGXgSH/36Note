//! FR-135 : polices de secours, par rendu hors écran (contexte egui sans fenêtre). Les textes de
//! la fiche doivent s'afficher sans glyphe de remplacement à toutes les tailles ; une police
//! absente ou abîmée ne fait jamais planter.

use std::path::PathBuf;

use egui::epaint::Shape;
use egui::{Color32, FontFamily, FontId, FullOutput, Pos2, RawInput, Rect};

use super::*;
use crate::redaction::Polices;

/// Les textes de la fiche (écritures variées, symboles, émojis simples).
pub const TEXTES: [&str; 8] = [
    "ジャン",
    "中文",
    "한국어",
    "Ελληνικά",
    "Русский",
    "✓ ★ ♪ → ∞",
    "😀 🎉 👍 ❤",
    "日本語のメモ、です。",
];

/// Tailles essayées : de 50 % à 300 % du texte des notes (14 px), plus la petite taille des
/// numéros et des barres.
const TAILLES: [f32; 6] = [7.0, 10.5, 12.0, 14.0, 21.0, 42.0];

/// Le poste a-t-il les polices de la fiche ? (Windows avec ses polices d'origine)
pub fn polices_de_la_fiche() -> Option<PathBuf> {
    let d = polices::dossier_systeme()?;
    let toutes = ["segoeui.ttf", "msyh.ttc", "malgun.ttf", "seguisym.ttf"]
        .iter()
        .all(|f| d.join(f).is_file())
        && (d.join("YuGothR.ttc").is_file() || d.join("msgothic.ttc").is_file());
    if toutes {
        Some(d)
    } else {
        eprintln!("polices de Windows absentes de ce poste : contrôle du rendu sauté");
        None
    }
}

fn aplatir<'a>(forme: &'a Shape, sortie: &mut Vec<&'a egui::epaint::TextShape>) {
    match forme {
        Shape::Text(t) => sortie.push(t),
        Shape::Vec(v) => v.iter().for_each(|f| aplatir(f, sortie)),
        _ => {}
    }
}

/// Coins d'un glyphe dans l'atlas des polices.
type Coins = ([u16; 2], [u16; 2]);

/// Caractères peints avec le glyphe de remplacement dans une sortie d'egui : chaque glyphe est
/// comparé à celui qu'egui peint, dans la même police, pour un caractère qu'aucune police n'a
/// (U+10FFFD, usage privé, jamais cherché).
pub fn remplaces(ctx: &Context, sortie: &FullOutput) -> Vec<(char, FontId)> {
    let mut textes = Vec::new();
    for c in &sortie.shapes {
        aplatir(&c.shape, &mut textes);
    }
    let mut trouves = Vec::new();
    // Glyphe de remplacement de chaque police employée (coins dans l'atlas).
    let mut reference: HashMap<String, Coins> = HashMap::new();
    let mut remplacement = |police: &FontId| {
        *reference.entry(format!("{police:?}")).or_insert_with(|| {
            let tofu = ctx
                .fonts(|f| f.layout_no_wrap("\u{10FFFD}".to_owned(), police.clone(), Color32::TRANSPARENT));
            let uv = tofu.rows[0].row.glyphs[0].uv_rect;
            (uv.min, uv.max)
        })
    };
    for t in textes {
        let job = &t.galley.job;
        let refs: Vec<(Coins, FontId)> = job
            .sections
            .iter()
            .map(|s| (remplacement(&s.format.font_id), s.format.font_id.clone()))
            .collect();
        for rangee in &t.galley.rows {
            for g in &rangee.row.glyphs {
                if g.chr.is_whitespace() || g.chr.is_control() || g.uv_rect.is_nothing() {
                    continue;
                }
                if let Some((_, police)) = refs.iter().find(|(r, _)| *r == (g.uv_rect.min, g.uv_rect.max)) {
                    trouves.push((g.chr, police.clone()));
                }
            }
        }
    }
    trouves
}

/// Contexte comme celui de l'application : secours branchés, puis Consolas (D-027).
fn contexte(dossier: Option<PathBuf>, candidats: &'static [Candidat]) -> (Context, Polices) {
    let ctx = Context::default();
    installer_depuis(&ctx, dossier, candidats);
    let p = polices::installer_depuis(&ctx, polices::dossier_systeme().as_deref());
    (ctx, p)
}

/// Une image où chaque texte est écrit dans chaque famille (proportionnelle, chasse fixe,
/// styles de la zone de rédaction) et chaque taille.
fn image(ctx: &Context, p: Polices, textes: &[&str]) -> FullOutput {
    let entree = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(4000.0, 4000.0))),
        ..Default::default()
    };
    ctx.run(entree, |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            for taille in TAILLES {
                let mut familles = vec![FontFamily::Proportional, FontFamily::Monospace];
                for (gras, italique) in [(false, false), (true, false), (false, true), (true, true)] {
                    let f = polices::famille(p, gras, italique);
                    if !familles.contains(&f) {
                        familles.push(f);
                    }
                }
                for famille in familles {
                    ui.horizontal(|ui| {
                        for t in textes {
                            ui.label(egui::RichText::new(*t).font(FontId::new(taille, famille.clone())));
                        }
                    });
                }
            }
        });
    })
}

#[test]
fn aucun_carre_de_remplacement_a_tous_les_zooms() {
    let Some(dossier) = polices_de_la_fiche() else {
        return;
    };
    let (ctx, p) = contexte(Some(dossier), &CANDIDATS);
    for ppp in [1.0, 1.25, 2.0] {
        ctx.set_pixels_per_point(ppp);
        let _ = image(&ctx, p, &TEXTES);
        let sortie = image(&ctx, p, &TEXTES);
        let carres = remplaces(&ctx, &sortie);
        assert!(carres.is_empty(), "à {ppp} pixel(s) par point : {carres:?}");
        for t in TEXTES {
            for c in t.chars().filter(|c| !c.is_whitespace()) {
                assert!(
                    ctx.fonts(|f| f.has_glyph(&FontId::proportional(14.0), c)
                        && f.has_glyph(&FontId::monospace(14.0), c)),
                    "{c:?} ({t})"
                );
            }
        }
    }
    let noms = chargees(&ctx);
    eprintln!("polices de secours chargées : {noms:?}");
    // Japonais d'abord : les sinogrammes communs (中, 日, 本…) prennent la forme japonaise.
    assert!(
        noms.contains(&"Yu Gothic UI") || noms.contains(&"MS UI Gothic"),
        "{noms:?}"
    );
    assert!(noms.contains(&"Malgun Gothic"), "{noms:?}");
}

/// Pas une seule image avec des carrés : la passe où un caractère nouveau apparaît est rejouée
/// avec la police ajoutée (`request_discard`).
#[test]
fn pas_d_image_avec_des_carres() {
    let Some(dossier) = polices_de_la_fiche() else {
        return;
    };
    let (ctx, p) = contexte(Some(dossier), &CANDIDATS);
    let _ = image(&ctx, p, &["Bonjour"]);
    let sortie = image(&ctx, p, &["ジャン 한국어 中文"]);
    assert_eq!(sortie.platform_output.num_completed_passes, 2, "passe rejouée");
    assert!(
        remplaces(&ctx, &sortie).is_empty(),
        "{:?}",
        remplaces(&ctx, &sortie)
    );
    // Image suivante : plus rien à charger, une seule passe.
    let sortie = image(&ctx, p, &["ジャン 한국어 中文"]);
    assert_eq!(sortie.platform_output.num_completed_passes, 1);
}

/// Le contrôle voit bien un carré : sans polices de secours, « ジャン » en est fait.
#[test]
fn le_controle_voit_les_carres() {
    let vide = std::env::temp_dir().join(format!("36note-test-secours-vide-{}", std::process::id()));
    std::fs::create_dir_all(&vide).unwrap();
    let (ctx, p) = contexte(Some(vide.clone()), &CANDIDATS);
    let _ = image(&ctx, p, &["ジャン"]);
    let sortie = image(&ctx, p, &["ジャン"]);
    let carres = remplaces(&ctx, &sortie);
    assert!(carres.iter().any(|(c, _)| *c == 'ジ'), "{carres:?}");
    assert!(chargees(&ctx).is_empty());
    let _ = std::fs::remove_dir_all(&vide);
}

/// Polices des familles egui : les embarquées d'abord, les secours à la fin, dans l'ordre des
/// candidats ; une police de base posée après coup (Consolas) garde les secours.
#[test]
fn secours_en_fin_de_famille_et_ordre_des_candidats() {
    let Some(dossier) = polices_de_la_fiche() else {
        return;
    };
    let ctx = Context::default();
    installer_depuis(&ctx, Some(dossier), &CANDIDATS);
    // Le coréen d'abord, puis le japonais : l'ordre des familles reste celui des candidats.
    let _ = image(&ctx, Polices::Hack, &["한국어"]);
    let _ = image(&ctx, Polices::Hack, &["ジャン"]);
    let p = polices::installer_depuis(&ctx, polices::dossier_systeme().as_deref());
    let _ = image(&ctx, p, &["한국어 ジャン"]);
    let familles = ctx.fonts(|f| f.lock().fonts.definitions().families.clone());
    let attendu: Vec<String> = chargees(&ctx).iter().map(|f| nom_de_secours(f)).collect();
    assert!(attendu.len() >= 2, "{attendu:?}");
    let rang = |f: &str| CANDIDATS.iter().position(|k| nom_de_secours(k.famille) == f);
    assert!(
        attendu.windows(2).all(|w| rang(&w[0]) < rang(&w[1])),
        "ordre des candidats : {attendu:?}"
    );
    for (famille, liste) in &familles {
        let n = liste.len();
        assert!(n > attendu.len(), "{famille:?}");
        assert_eq!(liste[n - attendu.len()..], attendu[..], "{famille:?} : {liste:?}");
    }
    if p == Polices::Consolas {
        let consolas = FontFamily::Name("36note-consolas".into());
        assert_eq!(familles[&consolas][0], "36note-consolas");
    }
}

/// Un candidat absent ou abîmé : on passe au suivant ; aucun : carré, sans planter.
#[test]
fn candidat_absent_ou_abime_puis_suivant() {
    let dossier = std::env::temp_dir().join(format!("36note-test-secours-abime-{}", std::process::id()));
    std::fs::create_dir_all(&dossier).unwrap();
    // Faux fichiers de police : des octets quelconques, et un début de vraie police coupé.
    std::fs::write(dossier.join("YuGothR.ttc"), b"ttcf pas une police").unwrap();
    std::fs::write(dossier.join("meiryo.ttc"), vec![0_u8; 64]).unwrap();
    if let Some(vraie) = polices::dossier_systeme().map(|d| d.join("seguisym.ttf"))
        && let Ok(octets) = std::fs::read(vraie)
    {
        std::fs::write(dossier.join("msgothic.ttc"), &octets[..octets.len().min(4096)]).unwrap();
        // Coupé : soit refusé, soit lu sans aucun caractère (ttf-parser vérifie chaque
        // lecture) ; jamais confié à egui pour « ジ ».
        let coupe = examiner(&octets[..octets.len().min(4096)], "MS UI Gothic");
        assert!(coupe.is_none_or(|(_, p)| !couvre(&p, 'ジ') && !couvre(&p, '★')));
    }
    assert!(examiner(b"ttcf pas une police", "Yu Gothic UI").is_none());
    let (ctx, p) = contexte(Some(dossier.clone()), &CANDIDATS);
    let _ = image(&ctx, p, &["ジャン 中文"]);
    let sortie = image(&ctx, p, &["ジャン 中文"]);
    assert!(chargees(&ctx).is_empty());
    assert!(!remplaces(&ctx, &sortie).is_empty(), "carrés de remplacement");

    // Avec les vraies polices : le premier candidat abîmé, le deuxième absent, le troisième sert.
    if let Some(systeme) = polices_de_la_fiche() {
        let abime: &'static str = Box::leak(
            dossier
                .join("YuGothR.ttc")
                .to_string_lossy()
                .into_owned()
                .into_boxed_str(),
        );
        let candidats: &'static [Candidat] = Box::leak(Box::new([
            Candidat {
                fichiers: Box::leak(Box::new([abime])),
                famille: "Yu Gothic UI",
            },
            candidat(&["introuvable-36note.ttf"], "Meiryo UI"),
            candidat(&["malgun.ttf"], "Malgun Gothic"),
        ]));
        let (ctx, p) = contexte(Some(systeme), candidats);
        let _ = image(&ctx, p, &["한국어"]);
        let sortie = image(&ctx, p, &["한국어"]);
        assert_eq!(chargees(&ctx), ["Malgun Gothic"]);
        assert!(remplaces(&ctx, &sortie).is_empty());
    }
    let _ = std::fs::remove_dir_all(&dossier);
}

/// Sans dossier des polices (variable `WINDIR` absente) : carrés, rien d'autre.
#[test]
fn sans_dossier_des_polices() {
    let (ctx, p) = contexte(None, &CANDIDATS);
    let _ = image(&ctx, p, &["ジャン"]);
    let _ = image(&ctx, p, &["ジャン"]);
    assert!(chargees(&ctx).is_empty());
}

/// Rien n'est chargé tant qu'aucun caractère ne le demande : texte français, accents, émojis
/// d'egui, symboles de l'interface.
#[test]
fn rien_n_est_charge_sans_besoin() {
    let Some(dossier) = polices_de_la_fiche() else {
        return;
    };
    let (ctx, p) = contexte(Some(dossier), &CANDIDATS);
    let francais = [
        "Été à l’école, œuvre « déjà » vue… 1 200 € — ça va ?",
        "Ελληνικά Русский 🎉",
    ];
    let _ = image(&ctx, p, &francais);
    let _ = image(&ctx, p, &francais);
    assert!(chargees(&ctx).is_empty(), "{:?}", chargees(&ctx));
}

#[test]
fn ordre_selon_l_ecriture() {
    let premier = |c: char| ordre(c, &CANDIDATS).first().map(|i| CANDIDATS[*i].famille);
    assert_eq!(premier('ジ'), Some("Yu Gothic UI"));
    assert_eq!(premier('中'), Some("Yu Gothic UI"));
    assert_eq!(premier('한'), Some("Malgun Gothic"));
    assert_eq!(premier('ㄅ'), Some("Microsoft JhengHei UI"));
    assert_eq!(premier('क'), Some("Nirmala UI"));
    assert_eq!(premier('ก'), Some("Leelawadee UI"));
    assert_eq!(premier('★'), Some("Segoe UI Symbol"));
    assert_eq!(premier('🦖'), Some("Segoe UI Emoji"));
    assert_eq!(premier('א'), Some("Segoe UI"));
    // Usage privé : jamais cherché.
    assert!(ordre('\u{E000}', &CANDIDATS).is_empty());
    assert!(ordre('\u{10FFFD}', &CANDIDATS).is_empty());
    // Chaque famille nommée dans les écritures existe dans les candidats.
    for c in [
        'ジ', '中', '한', 'ㄅ', 'क', 'ก', 'ཀ', 'ᠠ', 'ꀀ', 'Ꭰ', 'ሀ', 'က', '★', '🦖', 'א', '𓀀',
    ] {
        let familles = familles_pour(c).unwrap_or_default();
        assert_eq!(ordre(c, &CANDIDATS).len(), familles.len(), "{c:?} : {familles:?}");
    }
}

#[test]
fn couverture_par_plages() {
    let plages = [(0x41, 0x5A), (0x3040, 0x309F)];
    assert!(couvre(&plages, 'A') && couvre(&plages, 'Z') && couvre(&plages, 'じ'));
    assert!(!couvre(&plages, 'a') && !couvre(&plages, 'ア'));
    assert!(!couvre(&[], 'A'));
}

/// Les faces d'un `.ttc` se choisissent par leur nom (Yu Gothic UI, pas Yu Gothic).
#[test]
fn face_choisie_par_son_nom() {
    let Some(dossier) = polices::dossier_systeme() else {
        return;
    };
    for (fichier, famille) in [
        ("YuGothR.ttc", "Yu Gothic UI"),
        ("msyh.ttc", "Microsoft YaHei UI"),
        ("msgothic.ttc", "MS UI Gothic"),
    ] {
        let Ok(octets) = std::fs::read(dossier.join(fichier)) else {
            continue;
        };
        let (index, plages) = examiner(&octets, famille).unwrap();
        let face = ttf_parser::Face::parse(&octets, index).unwrap();
        assert!(
            noms(&face).iter().any(|n| n == famille),
            "{fichier} : {:?}",
            noms(&face)
        );
        assert!(couvre(&plages, '中'), "{fichier}");
    }
}

/// Lecture seule (version portable comprise, D-056) : le module n'écrit, ne copie ni ne crée
/// aucun fichier.
#[test]
fn lecture_seule() {
    let source = include_str!("../polices_secours.rs");
    for interdit in [
        "fs::write",
        "fs::copy",
        "File::create",
        "OpenOptions",
        "create_dir",
        "rename(",
        "remove_file",
    ] {
        assert!(!source.contains(interdit), "{interdit}");
    }
}

/// Police minimale (tables `cmap`, `head`, `hhea`, `maxp`) dont le `cmap` est donné : fichiers
/// piégés des essais.
pub fn police_minimale(cmap: &[u8]) -> Vec<u8> {
    let mut head = vec![0_u8; 54];
    head[18..20].copy_from_slice(&1000_u16.to_be_bytes()); // unités par cadratin
    let mut hhea = vec![0_u8; 36];
    hhea[4..6].copy_from_slice(&800_i16.to_be_bytes()); // jambage supérieur
    hhea[6..8].copy_from_slice(&(-200_i16).to_be_bytes()); // jambage inférieur
    hhea[34..36].copy_from_slice(&1_u16.to_be_bytes());
    let maxp = [0, 0, 0x50, 0, 0, 1]; // version 0.5, un glyphe
    let tables: [(&[u8; 4], &[u8]); 4] = [
        (b"cmap", cmap),
        (b"head", &head),
        (b"hhea", &hhea),
        (b"maxp", &maxp),
    ];
    let mut f = Vec::new();
    f.extend_from_slice(&0x0001_0000_u32.to_be_bytes());
    f.extend_from_slice(&4_u16.to_be_bytes());
    f.extend_from_slice(&[0; 6]);
    let mut decalage = 12 + 16 * tables.len();
    for (tag, donnees) in &tables {
        f.extend_from_slice(*tag);
        f.extend_from_slice(&0_u32.to_be_bytes());
        f.extend_from_slice(&(decalage as u32).to_be_bytes());
        f.extend_from_slice(&(donnees.len() as u32).to_be_bytes());
        decalage += donnees.len().next_multiple_of(4);
    }
    for (_, donnees) in &tables {
        f.extend_from_slice(donnees);
        f.resize(f.len().next_multiple_of(4), 0);
    }
    f
}

/// `cmap` d'une sous-table (plateforme 3 ; codage 1 pour le plan 0, 10 pour tout Unicode).
fn cmap(codage: u8, sous_table: &[u8]) -> Vec<u8> {
    let mut c = vec![0, 0, 0, 1, 0, 3, 0, codage, 0, 0, 0, 12];
    c.extend_from_slice(sous_table);
    c
}

/// Format 12 : `n` groupes déclarant chacun tous les points de code 0 – 2³² − 1.
fn format12_demesure(n: u32) -> Vec<u8> {
    let mut t = Vec::new();
    t.extend_from_slice(&12_u16.to_be_bytes());
    t.extend_from_slice(&[0, 0]);
    t.extend_from_slice(&(16 + 12 * n).to_be_bytes());
    t.extend_from_slice(&[0; 4]);
    t.extend_from_slice(&n.to_be_bytes());
    for _ in 0..n {
        t.extend_from_slice(&0_u32.to_be_bytes());
        t.extend_from_slice(&u32::MAX.to_be_bytes());
        t.extend_from_slice(&1_u32.to_be_bytes());
    }
    t
}

/// Format 4 : 32 766 segments déclarant chacun tout le plan 0, puis le segment final.
fn format4_demesure() -> Vec<u8> {
    let n: u16 = 32_767;
    let mut t = Vec::new();
    t.extend_from_slice(&4_u16.to_be_bytes());
    t.extend_from_slice(&0_u16.to_be_bytes()); // longueur (ignorée)
    t.extend_from_slice(&[0, 0]);
    t.extend_from_slice(&(2 * n).to_be_bytes());
    t.extend_from_slice(&[0; 6]);
    let fins = (0..n).map(|i| if i + 1 == n { 0xFFFF } else { 0xFFFE_u16 });
    fins.clone().for_each(|v| t.extend_from_slice(&v.to_be_bytes()));
    t.extend_from_slice(&[0, 0]);
    let debuts = (0..n).map(|i| if i + 1 == n { 0xFFFF } else { 0_u16 });
    debuts.for_each(|v| t.extend_from_slice(&v.to_be_bytes()));
    (0..n).for_each(|_| t.extend_from_slice(&1_i16.to_be_bytes()));
    (0..n).for_each(|_| t.extend_from_slice(&0_u16.to_be_bytes()));
    t
}

/// Revue FR-135 : un dossier `WINDIR` détourné peut contenir des fichiers piégés. Leur
/// couverture se calcule en temps et en mémoire bornés (avant : `Subtable::codepoints`
/// parcourait 2³² points par groupe déclaré, des dizaines de Go), et egui les affiche sans
/// planter.
#[test]
fn fichier_piege_ni_sans_fin_ni_memoire() {
    let debut = std::time::Instant::now();
    for (nom, police) in [
        (
            "format 12",
            police_minimale(&cmap(10, &format12_demesure(100_000))),
        ),
        ("format 4", police_minimale(&cmap(1, &format4_demesure()))),
    ] {
        let (index, plages) = examiner(&police, "Piège").unwrap_or_else(|| panic!("{nom}"));
        assert_eq!(index, 0);
        assert!(plages.iter().all(|&(d, f)| d <= f && f <= DERNIER_POINT), "{nom}");
        assert!(couvre(&plages, 'ジ'), "{nom}");
    }
    assert!(debut.elapsed().as_secs() < 60, "{:?}", debut.elapsed());

    // Confié à egui (il couvre « ジ ») : glyphes hors de la police, aucun plantage.
    let dossier = std::env::temp_dir().join(format!("36note-test-secours-piege-{}", std::process::id()));
    std::fs::create_dir_all(&dossier).unwrap();
    std::fs::write(
        dossier.join("piege.ttf"),
        police_minimale(&cmap(10, &format12_demesure(4))),
    )
    .unwrap();
    static PIEGE: [Candidat; 1] = [candidat(&["piege.ttf"], "Yu Gothic UI")];
    let ctx = Context::default();
    installer_depuis(&ctx, Some(dossier.clone()), &PIEGE);
    let _ = image(&ctx, Polices::Hack, &["ジャン"]);
    let _ = image(&ctx, Polices::Hack, &["ジャン"]);
    assert_eq!(chargees(&ctx), ["Yu Gothic UI"]);
    let _ = std::fs::remove_dir_all(&dossier);
}

/// Revue FR-135 : un fichier démesuré, vide ou qui n'est pas un fichier n'est pas lu.
#[test]
fn fichier_demesure_jamais_lu() {
    let dossier = std::env::temp_dir().join(format!("36note-test-secours-taille-{}", std::process::id()));
    std::fs::create_dir_all(dossier.join("dossier.ttf")).unwrap();
    std::fs::write(dossier.join("gros.ttf"), vec![7_u8; 2000]).unwrap();
    std::fs::write(dossier.join("vide.ttf"), b"").unwrap();
    assert!(lire_police(&dossier.join("gros.ttf"), 1999).is_none());
    assert_eq!(
        lire_police(&dossier.join("gros.ttf"), 2000).map(|o| o.len()),
        Some(2000)
    );
    assert!(lire_police(&dossier.join("vide.ttf"), 2000).is_none());
    assert!(lire_police(&dossier.join("dossier.ttf"), 2000).is_none());
    assert!(lire_police(&dossier.join("absent.ttf"), 2000).is_none());
    let _ = std::fs::remove_dir_all(&dossier);
}
/// Revue FR-135 : un caractère qu'aucune police n'a (non attribué) n'est cherché qu'une fois :
/// ni passe rejouée, ni fichier relu aux images suivantes.
#[test]
fn caractere_introuvable_cherche_une_seule_fois() {
    let Some(dossier) = polices_de_la_fiche() else {
        return;
    };
    let (ctx, p) = contexte(Some(dossier), &CANDIDATS);
    let textes = ["\u{0378} \u{40000}"];
    for _ in 0..4 {
        let sortie = image(&ctx, p, &textes);
        assert_eq!(sortie.platform_output.num_completed_passes, 1);
    }
    assert!(chargees(&ctx).is_empty(), "{:?}", chargees(&ctx));
}
