//! Glyphes des chaînes affichées (FR-127, D-052) : tout caractère d'une chaîne de l'application
//! doit exister dans les polices réellement chargées — Ubuntu-Light, Hack et les émojis d'egui,
//! plus Consolas quand Windows l'a — sinon egui dessine un carré (« ✕ » avant FR-125, « ▲ »,
//! « ▼ » et « ▾ » avant FR-127). Un caractère absent est soit peint (`icones`), soit remplacé
//! par un caractère présent.
//!
//! Les chaînes sont lues dans les sources de l'application en suivant l'arbre des modules depuis
//! `main.rs`, et dans celles de `note36-core` et `note36-sync` depuis leur `lib.rs` : leurs
//! messages d'erreur (`#[error("…")]`, `Display`) remontent tels quels dans les dialogues et les
//! barres d'état. Dans chaque arbre, un module ou un élément sous `#[cfg(test)]` n'est pas lu, ni les messages du
//! journal (`eprintln!`, `println!`…) ni ceux des assertions (`assert!`, `panic!`…), qui ne
//! s'affichent pas. Le HTML et le CSS du presse-papiers (`redaction/html.rs`) ne sont pas lus non
//! plus : ils partent vers d'autres logiciels et ne sont jamais dessinés par egui. Les caractères
//! de contrôle (saut de ligne, tabulation) ne sont pas des glyphes. Les littéraux d'un seul
//! caractère (`'‑'`, `'\u{300}'`) servent à comparer (compte des mots, typographie) et ne sont
//! pas lus : un texte affiché s'écrit dans une chaîne.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use egui::{FontFamily, FontId};

use crate::redaction::{Polices, installer_polices};

/// Un jeton du code source, assez pour repérer chaînes, attributs, modules et macros.
#[derive(Debug, Clone, PartialEq)]
enum Jeton {
    Ident(String),
    /// Chaîne (normale ou brute), décodée ; `octets` pour `b"…"` (jamais affichée).
    Chaine {
        texte: String,
        ligne: usize,
        octets: bool,
    },
    /// Caractère (`'a'`) : employé pour comparer (compte des mots, typographie), pas lu.
    Caractere,
    Ponct(char),
}

/// Décode l'échappement qui commence en `c[i]` (juste après la barre oblique inverse) ; rend le
/// caractère (aucun pour la fin de ligne échappée) et l'indice qui suit.
fn echappement(c: &[char], i: usize) -> (Option<char>, usize) {
    match c.get(i) {
        Some('u') => {
            let fin = (i..c.len()).find(|&k| c[k] == '}').unwrap_or(i);
            let hexa: String = c.get(i + 2..fin).unwrap_or_default().iter().collect();
            let car = u32::from_str_radix(&hexa, 16).ok().and_then(char::from_u32);
            (car, fin + 1)
        }
        Some('x') => {
            let hexa: String = c.get(i + 1..i + 3).unwrap_or_default().iter().collect();
            let car = u32::from_str_radix(&hexa, 16).ok().and_then(char::from_u32);
            (car, i + 3)
        }
        Some('\n') | Some('\r') => {
            let mut k = i;
            while k < c.len() && c[k].is_whitespace() {
                k += 1;
            }
            (None, k)
        }
        Some(e) => {
            let car = match e {
                'n' => '\n',
                't' => '\t',
                'r' => '\r',
                '0' => '\0',
                autre => *autre,
            };
            (Some(car), i + 1)
        }
        None => (None, i + 1),
    }
}

/// Découpe `source` en jetons ; commentaires et espaces sautés.
fn jetons(source: &str) -> Vec<Jeton> {
    let c: Vec<char> = source.chars().collect();
    let mut lignes = Vec::with_capacity(c.len() + 1);
    let mut n = 1;
    for &x in &c {
        lignes.push(n);
        if x == '\n' {
            n += 1;
        }
    }
    lignes.push(n);
    let ident = |x: char| x.is_alphanumeric() || x == '_';
    let mut sortie = Vec::new();
    let mut i = 0;
    while i < c.len() {
        let x = c[i];
        let suivant = c.get(i + 1).copied();
        if x.is_whitespace() {
            i += 1;
        } else if x == '/' && suivant == Some('/') {
            while i < c.len() && c[i] != '\n' {
                i += 1;
            }
        } else if x == '/' && suivant == Some('*') {
            let mut profondeur = 0;
            while i < c.len() {
                if c[i] == '/' && c.get(i + 1) == Some(&'*') {
                    profondeur += 1;
                    i += 2;
                } else if c[i] == '*' && c.get(i + 1) == Some(&'/') {
                    profondeur -= 1;
                    i += 2;
                    if profondeur == 0 {
                        break;
                    }
                } else {
                    i += 1;
                }
            }
        } else if x == '"' {
            let ligne = lignes[i];
            let (texte, fin) = chaine(&c, i + 1);
            sortie.push(Jeton::Chaine {
                texte,
                ligne,
                octets: false,
            });
            i = fin;
        } else if x == '\'' {
            if suivant == Some('\\') {
                let (_, fin) = echappement(&c, i + 2);
                sortie.push(Jeton::Caractere);
                i = fin + 1;
            } else if c.get(i + 2) == Some(&'\'') {
                sortie.push(Jeton::Caractere);
                i += 3;
            } else {
                // Durée de vie ou étiquette : 'a.
                sortie.push(Jeton::Ponct('\''));
                i += 1;
                while i < c.len() && ident(c[i]) {
                    i += 1;
                }
            }
        } else if x.is_ascii_digit() {
            while i < c.len() && ident(c[i]) {
                i += 1;
            }
        } else if ident(x) {
            let debut = i;
            while i < c.len() && ident(c[i]) {
                i += 1;
            }
            let mot: String = c[debut..i].iter().collect();
            let prefixe = matches!(mot.as_str(), "r" | "b" | "br" | "c" | "cr");
            let brut = mot.ends_with('r');
            let octets = mot.starts_with('b');
            if prefixe && c.get(i) == Some(&'"') && !brut {
                let ligne = lignes[i];
                let (texte, fin) = chaine(&c, i + 1);
                sortie.push(Jeton::Chaine { texte, ligne, octets });
                i = fin;
            } else if prefixe && brut && matches!(c.get(i), Some('"') | Some('#')) {
                let mut k = i;
                let mut dieses = 0;
                while c.get(k) == Some(&'#') {
                    dieses += 1;
                    k += 1;
                }
                if c.get(k) == Some(&'"') {
                    let ligne = lignes[i];
                    let debut = k + 1;
                    let mut fin = debut;
                    while fin < c.len()
                        && !(c[fin] == '"' && (1..=dieses).all(|d| c.get(fin + d) == Some(&'#')))
                    {
                        fin += 1;
                    }
                    sortie.push(Jeton::Chaine {
                        texte: c[debut..fin.min(c.len())].iter().collect(),
                        ligne,
                        octets,
                    });
                    i = fin + 1 + dieses;
                } else {
                    // Identifiant brut : r#type.
                    i = k;
                    let debut = i;
                    while i < c.len() && ident(c[i]) {
                        i += 1;
                    }
                    sortie.push(Jeton::Ident(c[debut..i].iter().collect()));
                }
            } else {
                sortie.push(Jeton::Ident(mot));
            }
        } else {
            sortie.push(Jeton::Ponct(x));
            i += 1;
        }
    }
    sortie
}

/// Contenu d'une chaîne normale qui commence en `c[i]` (après le guillemet) ; rend le texte
/// décodé et l'indice après le guillemet fermant.
fn chaine(c: &[char], mut i: usize) -> (String, usize) {
    let mut texte = String::new();
    while i < c.len() && c[i] != '"' {
        if c[i] == '\\' {
            let (car, fin) = echappement(c, i + 1);
            texte.extend(car);
            i = fin;
        } else {
            texte.push(c[i]);
            i += 1;
        }
    }
    (texte, i + 1)
}

/// Macros dont les chaînes ne s'affichent pas : journal et assertions.
const MACROS_MUETTES: [&str; 13] = [
    "eprintln",
    "println",
    "eprint",
    "print",
    "dbg",
    "panic",
    "unreachable",
    "todo",
    "unimplemented",
    "assert",
    "assert_eq",
    "assert_ne",
    "debug_assert",
];

/// Indice qui suit le groupe délimité ouvert en `j[k]` (parenthèses, crochets ou accolades).
fn fin_groupe(j: &[Jeton], k: usize) -> usize {
    let mut profondeur = 0_i32;
    let mut k = k;
    while k < j.len() {
        match j[k] {
            Jeton::Ponct('(' | '[' | '{') => profondeur += 1,
            Jeton::Ponct(')' | ']' | '}') => {
                profondeur -= 1;
                if profondeur <= 0 {
                    return k + 1;
                }
            }
            _ => {}
        }
        k += 1;
    }
    k
}

/// Indice qui suit l'élément commençant en `j[k]` (ses propres attributs compris) : au premier
/// `;` hors de tout groupe, ou à la fermeture d'un bloc `{…}` de premier niveau.
fn fin_element(j: &[Jeton], k: usize) -> usize {
    let mut k = k;
    while k < j.len() {
        match j[k] {
            Jeton::Ponct(';') => return k + 1,
            Jeton::Ponct('{') => return fin_groupe(j, k),
            Jeton::Ponct('(' | '[') => k = fin_groupe(j, k),
            _ => k += 1,
        }
    }
    k
}

/// Ce qu'un fichier donne : ses chaînes affichables `(ligne, texte)` et ses sous-modules
/// déclarés hors tests `(nom, chemin de #[path])`.
#[derive(Default)]
struct Lecture {
    chaines: Vec<(usize, String)>,
    modules: Vec<(String, Option<String>)>,
}

fn lire(source: &str) -> Lecture {
    let j = jetons(source);
    let mut lecture = Lecture::default();
    let mut chemin = None;
    let mut k = 0;
    while k < j.len() {
        match &j[k] {
            Jeton::Ponct('#') => {
                let interne = j.get(k + 1) == Some(&Jeton::Ponct('!'));
                let ouvrant = k + 1 + usize::from(interne);
                if j.get(ouvrant) != Some(&Jeton::Ponct('[')) {
                    k += 1;
                    continue;
                }
                let fin = fin_groupe(&j, ouvrant);
                let contenu = &j[ouvrant + 1..fin.saturating_sub(1)];
                let nom = match contenu.first() {
                    Some(Jeton::Ident(n)) => n.as_str(),
                    _ => "",
                };
                let a = |mot: &str| contenu.contains(&Jeton::Ident(mot.to_owned()));
                if nom == "cfg" && a("test") && !a("not") {
                    if interne {
                        return Lecture::default();
                    }
                    k = fin_element(&j, fin);
                    chemin = None;
                    continue;
                }
                if nom == "path" {
                    chemin = contenu.iter().find_map(|t| match t {
                        Jeton::Chaine { texte, .. } => Some(texte.clone()),
                        _ => None,
                    });
                } else if nom != "doc" {
                    // Attributs dont le texte s'affiche : `#[error("…")]` des erreurs.
                    for t in contenu {
                        if let Jeton::Chaine {
                            texte,
                            ligne,
                            octets: false,
                        } = t
                        {
                            lecture.chaines.push((*ligne, texte.clone()));
                        }
                    }
                }
                k = fin;
            }
            Jeton::Ident(mot) if mot == "mod" => {
                if let (Some(Jeton::Ident(nom)), Some(Jeton::Ponct(';'))) = (j.get(k + 1), j.get(k + 2)) {
                    lecture.modules.push((nom.clone(), chemin.take()));
                    k += 3;
                } else {
                    k += 1;
                }
            }
            Jeton::Ident(mot)
                if MACROS_MUETTES.contains(&mot.as_str()) && j.get(k + 1) == Some(&Jeton::Ponct('!')) =>
            {
                k = fin_groupe(&j, k + 2);
            }
            Jeton::Chaine {
                texte,
                ligne,
                octets: false,
            } => {
                lecture.chaines.push((*ligne, texte.clone()));
                k += 1;
            }
            _ => k += 1,
        }
    }
    lecture
}

/// Bibliothèques dont les messages s'affichent dans l'application (erreurs remontées telles
/// quelles), lues en plus de ses propres sources.
const BIBLIOTHEQUES_AFFICHEES: [&str; 2] = ["note36-core", "note36-sync"];

/// Fichiers d'une crate, en suivant l'arbre des modules depuis `racine` (`main.rs` ou `lib.rs`
/// de `src` ; modules de tests exclus), avec leurs chaînes affichables.
fn fichiers_depuis(src: &Path, racine: &str) -> Vec<(PathBuf, Lecture)> {
    let mut a_lire = vec![src.join(racine)];
    let mut sortie = Vec::new();
    while let Some(fichier) = a_lire.pop() {
        let source =
            std::fs::read_to_string(&fichier).unwrap_or_else(|e| panic!("{} : {e}", fichier.display()));
        let lecture = lire(&source);
        let parent = fichier.parent().unwrap_or(src).to_owned();
        let nom = fichier.file_name().and_then(|n| n.to_str()).unwrap_or("");
        let dossier_enfants = if matches!(nom, "main.rs" | "lib.rs" | "mod.rs") {
            parent.clone()
        } else {
            parent.join(fichier.file_stem().unwrap_or_default())
        };
        for (module, chemin) in &lecture.modules {
            let enfant = match chemin {
                Some(c) => parent.join(c),
                None => {
                    let simple = dossier_enfants.join(format!("{module}.rs"));
                    if simple.is_file() {
                        simple
                    } else {
                        dossier_enfants.join(module).join("mod.rs")
                    }
                }
            };
            assert!(enfant.is_file(), "module introuvable : {}", enfant.display());
            a_lire.push(enfant);
        }
        sortie.push((fichier, lecture));
    }
    sortie
}

/// Contextes egui dont les polices sont celles de l'application : sans Consolas (repli sur Hack)
/// et, si Windows l'a, avec Consolas ; chacun avec toutes ses familles (proportionnelle,
/// chasse fixe, styles de Consolas).
fn contextes() -> Vec<(&'static str, egui::Context, Vec<FontFamily>)> {
    let pret = |ctx: egui::Context, nom| {
        let _ = ctx.run(egui::RawInput::default(), |_| {});
        let familles = ctx.fonts(|f| f.families());
        (nom, ctx, familles)
    };
    let mut sortie = vec![pret(egui::Context::default(), "sans Consolas")];
    let ctx = egui::Context::default();
    if installer_polices(&ctx) == Polices::Consolas {
        sortie.push(pret(ctx, "avec Consolas"));
        assert!(sortie[1].2.len() >= sortie[0].2.len() + 4, "styles de Consolas");
    }
    for (_, _, familles) in &sortie {
        assert!(familles.contains(&FontFamily::Proportional));
        assert!(familles.contains(&FontFamily::Monospace));
    }
    sortie
}

/// Caractères absents : `fichier:ligne « texte » : U+XXXX absent de <famille> (<contexte>)`.
fn absents(src: &Path, fichiers: &[(PathBuf, Lecture)]) -> Vec<String> {
    let contextes = contextes();
    let mut connus: HashMap<(usize, usize, char), bool> = HashMap::new();
    let mut sortie = Vec::new();
    for (fichier, lecture) in fichiers {
        let nom = fichier
            .strip_prefix(src)
            .unwrap_or(fichier)
            .to_string_lossy()
            .replace('\\', "/");
        if nom == "redaction/html.rs" {
            continue;
        }
        for (ligne, texte) in &lecture.chaines {
            for car in texte.chars().filter(|c| !c.is_control()) {
                for (i, (contexte, ctx, familles)) in contextes.iter().enumerate() {
                    for (f, famille) in familles.iter().enumerate() {
                        let present = *connus.entry((i, f, car)).or_insert_with(|| {
                            ctx.fonts(|p| p.has_glyph(&FontId::new(14.0, famille.clone()), car))
                        });
                        if !present {
                            sortie.push(format!(
                                "{nom}:{ligne} {texte:?} : U+{:04X} « {car} » absent de {famille:?} ({contexte})",
                                car as u32
                            ));
                        }
                    }
                }
            }
        }
    }
    sortie.dedup();
    sortie
}

/// Le lecteur de sources : chaînes, échappements, chaînes brutes, caractères, durées de vie,
/// commentaires, éléments sous `#[cfg(test)]`, macros muettes, modules et `#[path]`.
#[test]
fn lecteur_de_sources() {
    let source = r####"
        //! « ignoré »
        /* « ignoré » /* imbriqué */ toujours */
        #[path = "ailleurs/dessin.rs"]
        mod dessin;
        pub mod visible;
        #[cfg(test)]
        mod tests;
        #[cfg(test)]
        fn aide() -> &'static str { "test" }
        #[cfg(test)]
        const TABLE: [&str; 2] = ["t1", "t2"];
        #[cfg(not(test))]
        const VRAI: &str = "hors test";
        #[derive(Debug, thiserror::Error)]
        enum E { #[error("Échec : {0}")] Echec(String) }
        fn f<'a>(x: &'a str) -> String {
            eprintln!("journal {}", x);
            assert!(true, "assertion");
            let _ = b"octets";
            let _ = br#"octets bruts"#;
            let r#type = '\u{25be}';
            let _ = ('a', '\'', '\n');
            format!("Bonjour\u{a0}!\n{}", r#"brut "x""#) + "suite \
                     coupée"
        }
    "####;
    let l = lire(source);
    let textes: Vec<&str> = l.chaines.iter().map(|(_, t)| t.as_str()).collect();
    assert_eq!(
        textes,
        [
            "hors test",
            "Échec : {0}",
            "Bonjour\u{a0}!\n{}",
            "brut \"x\"",
            "suite coupée",
        ]
    );
    assert_eq!(
        l.modules,
        [
            ("dessin".to_owned(), Some("ailleurs/dessin.rs".to_owned())),
            ("visible".to_owned(), None)
        ]
    );
    assert_eq!(l.chaines[0].0, 14, "numéro de ligne");
}

/// FR-127 : toute chaîne affichée par l'application n'emploie que des caractères présents dans
/// les polices chargées, Consolas absente comme présente.
#[test]
fn chaines_affichees_dans_les_polices_chargees() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let fichiers = fichiers_depuis(&src, "main.rs");
    let noms: Vec<String> = fichiers
        .iter()
        .map(|(f, _)| {
            f.strip_prefix(&src)
                .unwrap_or(f)
                .to_string_lossy()
                .replace('\\', "/")
        })
        .collect();
    assert!(noms.len() > 50, "{} fichiers", noms.len());
    for attendu in [
        "onglets/barre.rs",
        "redaction/recherche.rs",
        "vue_complete/pages.rs",
    ] {
        assert!(noms.iter().any(|n| n == attendu), "{attendu} lu");
    }
    for exclu in [
        "typographie.rs",
        "onglets/tests.rs",
        "vue_complete/tests_saisie.rs",
    ] {
        assert!(!noms.iter().any(|n| n == exclu), "{exclu} est un module de tests");
    }
    let nb: usize = fichiers.iter().map(|(_, l)| l.chaines.len()).sum();
    assert!(nb > 1000, "{nb} chaînes lues");
    let mut absents = absents(&src, &fichiers);
    // Revue de FR-127 : les messages des bibliothèques (erreurs du magasin, de la synchro…)
    // s'affichent aussi.
    for bibliotheque in BIBLIOTHEQUES_AFFICHEES {
        let src = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join(bibliotheque)
            .join("src");
        let fichiers = fichiers_depuis(&src, "lib.rs");
        let nb: usize = fichiers.iter().map(|(_, l)| l.chaines.len()).sum();
        assert!(
            fichiers.len() > 5 && nb > 100,
            "{bibliotheque} : {} fichiers, {nb} chaînes",
            fichiers.len()
        );
        if bibliotheque == "note36-core" {
            // Un message `#[error("…")]` du magasin, montré tel quel à l'utilisateur.
            let message = "impossible de {action} « {} » : {source}";
            assert!(
                fichiers
                    .iter()
                    .any(|(_, l)| l.chaines.iter().any(|(_, t)| t == message)),
                "messages d'erreur du magasin lus"
            );
        }
        absents.extend(
            self::absents(&src, &fichiers)
                .into_iter()
                .map(|a| format!("{bibliotheque}/{a}")),
        );
    }
    assert!(
        absents.is_empty(),
        "{} caractère(s) sans glyphe :\n{}",
        absents.len(),
        absents.join("\n")
    );
}

/// Le contrôle voit bien un caractère absent (ceux d'avant FR-125 et FR-127).
#[test]
fn le_controle_voit_les_glyphes_absents() {
    let src = Path::new("src");
    let lecture = lire(r#"fn f() { bouton("▾"); bouton("▲"); bouton("▼"); bouton("✕"); bouton("é"); }"#);
    let absents = absents(src, &[(src.join("exemple.rs"), lecture)]);
    for car in ["U+25BE", "U+25B2", "U+25BC", "U+2715"] {
        assert!(absents.iter().any(|a| a.contains(car)), "{car} : {absents:?}");
    }
    assert!(!absents.iter().any(|a| a.contains("U+00E9")), "é existe");
}
