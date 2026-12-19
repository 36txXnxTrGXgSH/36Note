//! Typographie française des chaînes visibles (FR-119), vérifiée par les tests : espace
//! insécable avant « : ; ! ? » et à l'intérieur des guillemets « », apostrophe typographique ’,
//! points de suspension …
//!
//! L'espace est **U+00A0** partout : la fine insécable U+202F, qu'on mettrait avant « ; ! ? »,
//! manque à la police de l'interface (Ubuntu-Light d'egui) et s'afficherait en carré.
//!
//! Le contrôle lit toutes les chaînes du code de l'application (`src/`, hors tests) ; ne sont
//! pas des textes affichés, donc laissés tels quels : les messages du journal (`eprintln!`,
//! `println!`), le HTML et le CSS du presse-papiers (`redaction/html.rs`), les flèches « et »
//! seules (boutons de repli de la colonne). Les messages d'erreur des bibliothèques
//! (`note36-core`, `note36-sync`) et ceux du connecteur IA, documentés dans
//! `CONNECTEURS-IA.md`, ne font pas partie de ce contrôle.

mod glyphes;

/// Espace insécable mise dans les chaînes.
pub const INSECABLE: char = '\u{a0}';

/// Défauts typographiques d'un texte affiché (vide s'il est correct).
pub fn defauts(texte: &str) -> Vec<&'static str> {
    let c: Vec<char> = texte.chars().collect();
    let lettre = |x: char| x.is_alphabetic();
    let mut defauts = Vec::new();
    let mut noter = |d: &'static str| {
        if !defauts.contains(&d) {
            defauts.push(d);
        }
    };
    for (i, &x) in c.iter().enumerate() {
        let avant = i.checked_sub(1).and_then(|j| c.get(j)).copied();
        let apres = c.get(i + 1).copied();
        // Une ponctuation haute se termine par une fin de texte, un blanc ou un guillemet.
        let fin = apres.is_none_or(|a| a.is_whitespace() || matches!(a, '"' | '»' | ')' | ']'));
        match x {
            ';' | '!' | '?' if fin => match avant {
                Some(' ') => noter("espace ordinaire avant « ; ! ? »"),
                Some(a) if lettre(a) || matches!(a, ')' | '»' | '}') => {
                    noter("espace manquante avant « ; ! ? »")
                }
                _ => {}
            },
            // « mot: » en fin de chaîne est un préfixe (« mailto: », « value: »), pas une phrase.
            ':' if apres.is_none_or(char::is_whitespace) => match avant {
                Some(' ') => noter("espace ordinaire avant « : »"),
                Some(a) if apres.is_some() && (lettre(a) || matches!(a, ')' | '»' | '}')) => {
                    noter("espace manquante avant « : »")
                }
                _ => {}
            },
            '«' if apres != Some(INSECABLE) => noter("« sans espace insécable après"),
            '»' if avant != Some(INSECABLE) => noter("» sans espace insécable avant"),
            '\'' if avant.is_some_and(lettre)
                && apres.is_some_and(|a| lettre(a) || a.is_ascii_digit() || matches!(a, '{' | '«')) =>
            {
                noter("apostrophe droite (’ attendue)")
            }
            '.' if c.get(i + 1) == Some(&'.') && c.get(i + 2) == Some(&'.') => {
                noter("trois points (… attendu)")
            }
            '\u{202f}' => noter("fine insécable U+202F (absente de la police)"),
            _ => {}
        }
    }
    // Majuscule non accentuée en tête d'un mot courant (« Etat », « A propos »…).
    for mot in texte.split(|x: char| !x.is_alphanumeric()) {
        let sans = [
            "Etat",
            "Echec",
            "Ecran",
            "Ecri",
            "Edition",
            "Element",
            "Epingl",
            "Evenement",
        ];
        // Un nom de type (« EcranCoffre ») n'est pas un mot affiché.
        let identifiant = mot.chars().skip(1).any(char::is_uppercase);
        if sans.iter().any(|s| mot.starts_with(s)) && !identifiant {
            noter("majuscule non accentuée");
        }
    }
    if texte.starts_with("A ") && texte.chars().nth(2).is_some_and(char::is_lowercase) {
        noter("« A » en tête au lieu de « À »");
    }
    defauts
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Une chaîne du code : (ligne, contenu brut entre les guillemets, macro qui la reçoit).
    struct Litteral {
        ligne: usize,
        texte: String,
        journal: bool,
    }

    /// Chaînes de `source` (normales et brutes), commentaires et caractères sautés ; les
    /// échappements courants sont décodés (`\u{a0}`, `\n`…).
    fn litteraux(source: &str) -> Vec<Litteral> {
        let c: Vec<char> = source.chars().collect();
        let mut sortie = Vec::new();
        let mut i = 0;
        let ligne_de = |i: usize| c[..i].iter().filter(|&&x| x == '\n').count() + 1;
        let avant = |i: usize| -> String {
            let debut = i.saturating_sub(40);
            c[debut..i].iter().collect()
        };
        while i < c.len() {
            let reste = |k: usize| c.get(i + k).copied();
            match c[i] {
                '/' if reste(1) == Some('/') => {
                    while i < c.len() && c[i] != '\n' {
                        i += 1;
                    }
                }
                '/' if reste(1) == Some('*') => {
                    i += 2;
                    while i + 1 < c.len() && !(c[i] == '*' && c[i + 1] == '/') {
                        i += 1;
                    }
                    i += 2;
                }
                'r' if (reste(1) == Some('"') || reste(1) == Some('#'))
                    && i.checked_sub(1)
                        .is_none_or(|j| !(c[j].is_alphanumeric() || c[j] == '_')) =>
                {
                    let mut k = i + 1;
                    let mut dieses = 0;
                    while c.get(k) == Some(&'#') {
                        dieses += 1;
                        k += 1;
                    }
                    if c.get(k) != Some(&'"') {
                        i += 1;
                        continue;
                    }
                    let debut = k + 1;
                    let mut fin = debut;
                    while fin < c.len()
                        && !(c[fin] == '"' && (1..=dieses).all(|d| c.get(fin + d) == Some(&'#')))
                    {
                        fin += 1;
                    }
                    sortie.push(Litteral {
                        ligne: ligne_de(i),
                        texte: c[debut..fin].iter().collect(),
                        journal: journal(&avant(i)),
                    });
                    i = fin + 1 + dieses;
                }
                '\'' => {
                    // Caractère ('a', '\n', '\u{a0}') ou durée de vie ('a) : sauté.
                    let mut k = i + 1;
                    if c.get(k) == Some(&'\\') {
                        k += 1;
                        if c.get(k) == Some(&'u') {
                            while k < c.len() && c[k] != '}' {
                                k += 1;
                            }
                        }
                    }
                    k += 1;
                    i = if c.get(k) == Some(&'\'') { k + 1 } else { i + 1 };
                }
                '"' => {
                    let debut = i;
                    let mut texte = String::new();
                    i += 1;
                    while i < c.len() && c[i] != '"' {
                        if c[i] == '\\' {
                            match c.get(i + 1) {
                                Some('u') => {
                                    let fin = (i..c.len()).find(|&k| c[k] == '}').unwrap_or(i);
                                    let hexa: String = c[i + 3..fin].iter().collect();
                                    texte
                                        .extend(u32::from_str_radix(&hexa, 16).ok().and_then(char::from_u32));
                                    i = fin + 1;
                                }
                                Some('\n') | Some('\r') => {
                                    i += 1;
                                    while i < c.len() && matches!(c[i], ' ' | '\t' | '\n' | '\r') {
                                        i += 1;
                                    }
                                }
                                Some(e) => {
                                    texte.push(match e {
                                        'n' => '\n',
                                        't' => '\t',
                                        'r' => '\r',
                                        '0' => '\0',
                                        autre => *autre,
                                    });
                                    i += 2;
                                }
                                None => i += 1,
                            }
                        } else {
                            texte.push(c[i]);
                            i += 1;
                        }
                    }
                    sortie.push(Litteral {
                        ligne: ligne_de(debut),
                        texte,
                        journal: journal(&avant(debut)),
                    });
                    i += 1;
                }
                _ => i += 1,
            }
        }
        sortie
    }

    /// La chaîne est le message d'un `eprintln!` / `println!` (journal, pas un texte affiché).
    fn journal(avant: &str) -> bool {
        let avant = avant.trim_end();
        avant.ends_with("eprintln!(") || avant.ends_with("println!(")
    }

    /// Fichiers `.rs` de `dossier`, hors fichiers de tests.
    fn sources(dossier: &std::path::Path, fichiers: &mut Vec<std::path::PathBuf>) {
        let Ok(lecture) = std::fs::read_dir(dossier) else {
            return;
        };
        for entree in lecture.flatten() {
            let chemin = entree.path();
            if chemin.is_dir() {
                sources(&chemin, fichiers);
            } else if chemin.extension().is_some_and(|e| e == "rs")
                && !chemin
                    .file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.starts_with("tests"))
            {
                fichiers.push(chemin);
            }
        }
    }

    #[test]
    fn regles() {
        let nb = INSECABLE;
        for juste in [
            format!("Supprimer «{nb}Idées{nb}»{nb}?"),
            format!("Date{nb}: 14/12/2026 09:42"),
            "Aujourd’hui, l’été…".to_owned(),
            "Ctrl+Maj+F".to_owned(),
            "{:02}:{:02}".to_owned(),
            "https://exemple.fr".to_owned(),
            "mailto:".to_owned(),
            "Écran, État, Élément".to_owned(),
        ] {
            assert!(defauts(&juste).is_empty(), "{juste:?} : {:?}", defauts(&juste));
        }
        for (faux, defaut) in [
            ("Date : 14/12", "espace ordinaire avant « : »"),
            ("Date: 14/12", "espace manquante avant « : »"),
            ("Vraiment ?", "espace ordinaire avant « ; ! ? »"),
            ("Vraiment?", "espace manquante avant « ; ! ? »"),
            ("le « titre »", "« sans espace insécable après"),
            ("Aujourd'hui", "apostrophe droite (’ attendue)"),
            ("Chargement...", "trois points (… attendu)"),
            ("Etat de la note", "majuscule non accentuée"),
            ("A propos", "« A » en tête au lieu de « À »"),
            (
                "Vraiment\u{202f}?",
                "fine insécable U+202F (absente de la police)",
            ),
        ] {
            assert!(defauts(faux).contains(&defaut), "{faux:?} : {:?}", defauts(faux));
        }
    }

    /// Toutes les chaînes du code de l'application (menus, fenêtres, infobulles, messages des
    /// deux modes) suivent la typographie française.
    #[test]
    fn chaines_de_l_application() {
        let racine = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut fichiers = Vec::new();
        sources(&racine, &mut fichiers);
        assert!(fichiers.len() > 50, "{} fichiers", fichiers.len());
        let mut fautes = Vec::new();
        let mut vues = 0;
        for fichier in &fichiers {
            let nom = fichier
                .strip_prefix(&racine)
                .unwrap_or(fichier)
                .to_string_lossy()
                .replace('\\', "/");
            // HTML et CSS du presse-papiers ; ce module-ci et ses sous-modules (exemples fautifs
            // de leurs tests).
            if nom == "redaction/html.rs" || nom == "typographie.rs" || nom.starts_with("typographie/") {
                continue;
            }
            let source = std::fs::read_to_string(fichier).unwrap();
            // Le module de tests en fin de fichier n'est pas affiché.
            let fin = source.find("#[cfg(test)]\nmod tests {").unwrap_or(source.len());
            for l in litteraux(&source[..fin]) {
                if l.journal || matches!(l.texte.as_str(), "«" | "»") {
                    continue;
                }
                vues += 1;
                let d = defauts(&l.texte);
                if !d.is_empty() {
                    fautes.push(format!("{nom}:{} {:?} : {}", l.ligne, l.texte, d.join(", ")));
                }
            }
        }
        assert!(vues > 1000, "{vues} chaînes lues");
        assert!(
            fautes.is_empty(),
            "{} chaîne(s) :\n{}",
            fautes.len(),
            fautes.join("\n")
        );
    }

    /// Les menus des deux modes et les Nouveautés, lus tels qu'affichés.
    #[test]
    fn menus_et_nouveautes() {
        let mut textes: Vec<&str> = crate::menus::TABLE.iter().map(|e| e.libelle).collect();
        textes.extend(crate::menus::OUVRIR_MENUS.iter().map(|(_, nom, _)| *nom));
        textes.extend(crate::vue_complete::MENUS.iter().map(|(nom, _)| *nom));
        textes.push(crate::vue_complete::INFOBULLE_MENU);
        for entree in crate::nouveautes::NOUVEAUTES {
            textes.push(entree.date);
            textes.extend(entree.lignes.iter().map(|l| l.texte));
        }
        for texte in textes {
            assert!(defauts(texte).is_empty(), "{texte:?} : {:?}", defauts(texte));
        }
        assert!(crate::menus::TABLE.iter().any(|e| e.libelle == "Fermer l’onglet"));
    }

    /// La police de l'interface dessine bien ce qu'on emploie (et pas la fine insécable).
    #[test]
    fn glyphes_de_la_police() {
        let ctx = egui::Context::default();
        let _ = ctx.run(egui::RawInput::default(), |_| {});
        let police = egui::FontId::proportional(13.0);
        assert!(ctx.fonts(|f| f.has_glyphs(&police, "\u{a0}’…«»É")));
        assert!(!ctx.fonts(|f| f.has_glyphs(&police, "\u{202f}")));
    }
}
