//! Rechercher et remplacer dans une note (FR-042), portage de `PageWord.remplacerTout` et
//! `compter` (Android) : texte des paragraphes et des listes, puis cellules des tableaux. Les
//! images (légendes comprises) et les blocs inconnus ne sont ni cherchés ni modifiés.
//!
//! Options : « Respecter la casse », « Ignorer les accents » (repli maison de `tableaux`, D-013 :
//! « ecole » trouve « école », « oeuf » trouve « œuf »), « Mot entier » (ni lettre, ni chiffre, ni
//! `_` de part et d'autre). Les occurrences ne se chevauchent pas.
//!
//! Les portions (UTF-16) suivent le remplacement : celles d'avant ne bougent pas, celles d'après
//! sont décalées, et le texte remplaçant prend la mise en forme du texte remplacé (une portion
//! qui couvrait le mot remplacé couvre le nouveau mot).

use crate::modele::{Block, BlockType, StyleSpan, longueur_utf16};
use crate::tableaux::replier;

/// Options de la recherche.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Options {
    pub respecter_casse: bool,
    pub ignorer_accents: bool,
    pub mot_entier: bool,
}

impl Default for Options {
    /// « Ignorer les accents » coché par défaut, comme dans la barre de recherche.
    fn default() -> Self {
        Self {
            respecter_casse: false,
            ignorer_accents: true,
            mot_entier: false,
        }
    }
}

/// Texte replié selon les options et, pour chaque octet replié, l'octet d'origine (plus la fin).
fn replier_texte(texte: &str, o: Options) -> (String, Vec<usize>) {
    let mut replie = String::with_capacity(texte.len());
    let mut origine = Vec::with_capacity(texte.len() + 1);
    let mut pousser = |c: char, position: usize, replie: &mut String| {
        replie.push(c);
        origine.extend(std::iter::repeat_n(position, c.len_utf8()));
    };
    for (position, caractere) in texte.char_indices() {
        if o.ignorer_accents && ('\u{300}'..='\u{36f}').contains(&caractere) {
            // Accent combinant d'un texte décomposé.
            continue;
        }
        let majuscule = caractere.is_uppercase();
        for minuscule in caractere.to_lowercase() {
            let base: String = if o.ignorer_accents {
                replier(minuscule).0.into_owned()
            } else {
                minuscule.to_string()
            };
            for c in base.chars() {
                if o.respecter_casse && majuscule {
                    for m in c.to_uppercase() {
                        pousser(m, position, &mut replie);
                    }
                } else {
                    pousser(c, position, &mut replie);
                }
            }
        }
    }
    origine.push(texte.len());
    (replie, origine)
}

fn est_mot(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Occurrences de `requete` dans `texte` : bornes en octets du texte d'origine, dans l'ordre,
/// sans chevauchement. Requête vide : aucune.
pub fn occurrences(texte: &str, requete: &str, o: Options) -> Vec<(usize, usize)> {
    let (requete, _) = replier_texte(requete, o);
    if requete.is_empty() {
        return Vec::new();
    }
    let (replie, origine) = replier_texte(texte, o);
    let mut trouvees = Vec::new();
    let mut depuis = 0;
    while let Some(i) = replie.get(depuis..).and_then(|reste| reste.find(&requete)) {
        let debut = depuis + i;
        let fin = debut + requete.len();
        let a = origine[debut];
        let b = origine[fin];
        // Une occurrence qui commence ou finit au milieu du repli d'un caractère (« o » ou « e »
        // dans « œ ») n'est pas retenue : la remplacer emporterait le caractère entier.
        let entiere = (debut == 0 || origine[debut - 1] != a) && b > origine[fin - 1];
        let isole = entiere
            && (!o.mot_entier
                || (!texte[..a].chars().next_back().is_some_and(est_mot)
                    && !texte[b..].chars().next().is_some_and(est_mot)));
        if isole && trouvees.last().is_none_or(|&(_, f)| f <= a) {
            trouvees.push((a, b));
            depuis = fin;
        } else {
            // Refusée : on reprend un caractère plus loin.
            depuis = debut + replie[debut..].chars().next().map_or(1, char::len_utf8);
        }
    }
    trouvees
}

/// Un passage remplacé, en unités UTF-16 du texte d'origine, et le décalage qu'ont déjà pris les
/// positions qui le précèdent.
struct Passage {
    debut: i32,
    fin: i32,
    decalage: i32,
}

/// Recale les portions après le remplacement des `passages` (dans l'ordre) par `nouveau` unités
/// chacun, `total` étant le décalage après le dernier : le texte remplaçant hérite des portions
/// qui couvraient le remplacé.
fn recaler_portions(portions: &mut Vec<StyleSpan>, passages: &[Passage], nouveau: i32, total: i32) {
    // `dedans` : ce que devient, depuis le début du passage, une borne posée à l'intérieur.
    let placer = |p: i32, dedans: i32| match passages.get(passages.partition_point(|x| x.fin <= p)) {
        Some(x) if p > x.debut => x.debut + x.decalage + dedans,
        Some(x) => p + x.decalage,
        None => p + total,
    };
    for s in portions.iter_mut() {
        (s.start, s.end) = (placer(s.start, 0), placer(s.end, nouveau));
    }
    portions.retain(|s| s.end > s.start);
}

/// Remplace toutes les occurrences dans un texte et ses portions ; rend le nombre remplacé.
pub fn remplacer_texte(
    texte: &mut String,
    portions: &mut Vec<StyleSpan>,
    requete: &str,
    remplacement: &str,
    o: Options,
) -> usize {
    let trouvees = occurrences(texte, requete, o);
    if trouvees.is_empty() {
        return 0;
    }
    let en_unites = |t: &str| i32::try_from(longueur_utf16(t)).unwrap_or(i32::MAX);
    let nouveau = en_unites(remplacement);
    // Un seul passage du début à la fin : reprendre le texte à chaque occurrence figerait la
    // fenêtre sur une grande note.
    let mut resultat = String::with_capacity(texte.len());
    let mut passages = Vec::with_capacity(trouvees.len());
    let (mut octet, mut unite, mut decalage) = (0, 0, 0);
    for &(a, b) in &trouvees {
        let debut = unite + en_unites(&texte[octet..a]);
        let fin = debut + en_unites(&texte[a..b]);
        passages.push(Passage { debut, fin, decalage });
        resultat.push_str(&texte[octet..a]);
        resultat.push_str(remplacement);
        (octet, unite) = (b, fin);
        decalage += nouveau - (fin - debut);
    }
    resultat.push_str(&texte[octet..]);
    recaler_portions(portions, &passages, nouveau, decalage);
    *texte = resultat;
    trouvees.len()
}

fn est_texte(bloc: &Block) -> bool {
    matches!(
        bloc.genre,
        BlockType::Text | BlockType::Bullet | BlockType::Numbered
    )
}

/// Nombre d'occurrences dans la note (`compter`) : paragraphes, listes, cellules des tableaux.
pub fn compter(blocs: &[Block], requete: &str, o: Options) -> usize {
    blocs
        .iter()
        .map(|b| {
            if est_texte(b) {
                occurrences(&b.text, requete, o).len()
            } else if b.genre == BlockType::Table
                && let Some(t) = &b.table
            {
                t.rows
                    .iter()
                    .flatten()
                    .map(|c| occurrences(c, requete, o).len())
                    .sum()
            } else {
                0
            }
        })
        .sum()
}

/// Remplace partout (`remplacerTout`) ; rend le nombre de remplacements. Les cellules gardent
/// leurs mises en forme (`definir_cellule` les recale).
pub fn remplacer_tout(blocs: &mut [Block], requete: &str, remplacement: &str, o: Options) -> usize {
    let mut total = 0;
    for bloc in blocs.iter_mut() {
        if est_texte(bloc) {
            total += remplacer_texte(&mut bloc.text, &mut bloc.spans, requete, remplacement, o);
        } else if bloc.genre == BlockType::Table
            && let Some(t) = bloc.table.as_mut()
        {
            for l in 0..t.rows.len() {
                for c in 0..t.rows[l].len() {
                    let mut cellule = t.rows[l][c].clone();
                    let mut portions = t.portions_a(l, c).to_vec();
                    let n = remplacer_texte(&mut cellule, &mut portions, requete, remplacement, o);
                    if n > 0 {
                        t.rows[l][c] = cellule;
                        t.definir_portions_cellule(l, c, portions);
                        total += n;
                    }
                }
            }
        }
    }
    total
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modele::{ImageRef, TableData};

    fn o(respecter_casse: bool, ignorer_accents: bool, mot_entier: bool) -> Options {
        Options {
            respecter_casse,
            ignorer_accents,
            mot_entier,
        }
    }

    fn textes(texte: &str, trouvees: &[(usize, usize)]) -> Vec<String> {
        trouvees.iter().map(|&(a, b)| texte[a..b].to_owned()).collect()
    }

    #[test]
    fn casse_accents_et_mot_entier() {
        let t = "L'École de l'école, ECOLE, écoles. Œuf et oeuf.";
        let defaut = Options::default();
        assert_eq!(
            textes(t, &occurrences(t, "ecole", defaut)),
            ["École", "école", "ECOLE", "école"]
        );
        assert_eq!(
            textes(t, &occurrences(t, "école", o(false, false, false))),
            ["École", "école", "école"],
            "accents respectés, casse ignorée"
        );
        assert_eq!(
            textes(t, &occurrences(t, "Ecole", o(true, true, false))),
            ["École"]
        );
        assert_eq!(
            textes(t, &occurrences(t, "École", o(true, false, false))),
            ["École"]
        );
        assert_eq!(
            textes(t, &occurrences(t, "ecole", o(false, true, true))).len(),
            3,
            "pas « écoles »"
        );
        assert_eq!(textes(t, &occurrences(t, "oeuf", defaut)), ["Œuf", "oeuf"]);
        // Décomposé (NFD) : « e » + accent combinant.
        let nfd = "cafe\u{301} noir";
        assert_eq!(textes(nfd, &occurrences(nfd, "café", defaut)), ["cafe\u{301}"]);
        assert!(occurrences(t, "", defaut).is_empty());
        // Sans chevauchement.
        assert_eq!(occurrences("aaaa", "aa", defaut), [(0, 2), (2, 4)]);
        // Mot entier : un refus n'empêche pas l'occurrence suivante.
        assert_eq!(
            textes(
                "chats chat",
                &occurrences("chats chat", "chat", o(false, true, true))
            ),
            ["chat"]
        );
    }

    #[test]
    fn une_partie_de_ligature_n_est_pas_une_occurrence() {
        let defaut = Options::default();
        // Scénarios de la revue : « œuvre », « e » → « é » et « o » → « 0 ».
        for (requete, remplacement, attendu, nombre) in [("e", "é", "œuvré", 1), ("o", "0", "œuvre", 0)] {
            let mut blocs = vec![Block {
                text: "œuvre".into(),
                ..Block::default()
            }];
            assert_eq!(compter(&blocs, requete, defaut), nombre);
            assert_eq!(remplacer_tout(&mut blocs, requete, remplacement, defaut), nombre);
            assert_eq!(blocs[0].text, attendu, "« œ » intact");
        }
        assert_eq!(occurrences("œuvre", "e", defaut), [(5, 6)], "seul le « e » final");
        for (texte, requete) in [
            ("œ", "o"),
            ("œ", "e"),
            ("Œ", "O"),
            ("æ", "a"),
            ("æ", "e"),
            ("cæsar", "ces"),
        ] {
            assert!(
                occurrences(texte, requete, defaut).is_empty(),
                "{requete} dans {texte}"
            );
            let o_casse = o(true, true, false);
            assert!(
                occurrences(texte, requete, o_casse).is_empty(),
                "{requete} dans {texte}"
            );
        }
        // Un caractère replié en plusieurs lettres correspond quand toutes y sont.
        assert_eq!(textes("œuf", &occurrences("œuf", "oe", defaut)), ["œ"]);
        assert_eq!(textes("oeuf", &occurrences("oeuf", "œ", defaut)), ["oe"]);
        assert_eq!(textes("cæsar", &occurrences("cæsar", "caes", defaut)), ["cæs"]);
        assert_eq!(textes("Cœur", &occurrences("Cœur", "COEUR", defaut)), ["Cœur"]);
        // ß se replie en « ss » : « s » ne trouve que le « s » simple, « ss » trouve ß entier.
        assert_eq!(textes("Straße", &occurrences("Straße", "s", defaut)), ["S"]);
        assert_eq!(textes("Straße", &occurrences("Straße", "ss", defaut)), ["ß"]);
        let mut rue = String::from("Straße");
        let mut aucune = Vec::new();
        remplacer_texte(&mut rue, &mut aucune, "s", "z", defaut);
        assert_eq!(rue, "ztraße");
        // Accent combinant (e + U+0301) : « e » couvre la lettre et son accent, jamais l'accent seul.
        assert_eq!(occurrences("e\u{301}t", "e", defaut), [(0, 3)]);
        assert_eq!(occurrences("e\u{301}t", "et", defaut), [(0, 4)]);
        let mut nfd = String::from("cafe\u{301}");
        remplacer_texte(&mut nfd, &mut aucune, "e", "a", defaut);
        assert_eq!(nfd, "cafa", "la lettre et son accent remplacés ensemble");
    }

    #[test]
    fn ligature_dans_une_cellule_et_mise_en_forme_heritee() {
        let defaut = Options::default();
        let mut tableau = TableData::de_taille(1, 2, false);
        tableau.rows = vec![vec!["sœur".into(), "æther".into()]];
        let mut gras = StyleSpan::nouvelle(0, 4);
        gras.bold = true;
        tableau.definir_portions_cellule(0, 0, vec![gras.clone()]);
        let mut bleu = StyleSpan::nouvelle(0, 5);
        bleu.color_index = Some(5);
        let mut blocs = vec![
            Block {
                text: "sœur".into(),
                spans: vec![gras.clone()],
                ..Block::default()
            },
            Block {
                genre: BlockType::Table,
                table: Some(tableau),
                ..Block::default()
            },
        ];
        if let Some(t) = blocs[1].table.as_mut() {
            t.definir_portions_cellule(0, 1, vec![bleu]);
        }
        for requete in ["o", "e", "a"] {
            assert_eq!(
                compter(&blocs, requete, defaut),
                usize::from(requete == "e"),
                "{requete}"
            );
        }
        // Seul le « e » de « æther » (« ae » + « th » + « e » + « r »).
        assert_eq!(remplacer_tout(&mut blocs, "e", "E", defaut), 1);
        assert_eq!(blocs[0].text, "sœur");
        assert_eq!(blocs[0].spans, [gras.clone()], "portions intactes");
        let t = blocs[1].table.clone().unwrap_or_default();
        assert_eq!(t.rows, [["sœur", "æthEr"]]);
        assert_eq!(t.portions_a(0, 0), [gras]);
        assert_eq!(
            (
                t.portions_a(0, 1)[0].start,
                t.portions_a(0, 1)[0].end,
                t.portions_a(0, 1)[0].color_index
            ),
            (0, 5, Some(5)),
            "couleur héritée sur toute la cellule"
        );
        // La ligature entière se remplace, et le texte remplaçant hérite de sa mise en forme.
        assert_eq!(remplacer_tout(&mut blocs, "oe", "oe", defaut), 2);
        assert_eq!(blocs[0].text, "soeur");
        assert_eq!((blocs[0].spans[0].start, blocs[0].spans[0].end), (0, 5));
        assert!(blocs[0].spans[0].bold);
    }

    #[test]
    fn portions_suivent_le_remplacement() {
        // « Le chat dort » : « chat » en gras (3..7), « dort » en italique (8..12).
        let mut texte = "Le chat dort".to_owned();
        let mut gras = StyleSpan::nouvelle(3, 7);
        gras.bold = true;
        let mut italique = StyleSpan::nouvelle(8, 12);
        italique.italic = true;
        let mut portions = vec![gras, italique];
        let n = remplacer_texte(&mut texte, &mut portions, "chat", "éléphant", Options::default());
        assert_eq!(n, 1);
        assert_eq!(texte, "Le éléphant dort");
        assert_eq!(
            (portions[0].start, portions[0].end),
            (3, 11),
            "le gras couvre le nouveau mot"
        );
        assert_eq!((portions[1].start, portions[1].end), (12, 16));
        // Remplacement par du vide : la portion du mot disparaît, les autres reculent.
        let n = remplacer_texte(&mut texte, &mut portions, "éléphant ", "", Options::default());
        assert_eq!((n, texte.as_str()), (1, "Le dort"));
        assert_eq!(portions.len(), 1);
        assert_eq!((portions[0].start, portions[0].end), (3, 7));
        // UTF-16 : un émoji (2 unités) devant.
        let mut texte = "😀 ab ab".to_owned();
        let mut s = StyleSpan::nouvelle(6, 8);
        s.bold = true;
        let mut portions = vec![s];
        remplacer_texte(&mut texte, &mut portions, "ab", "xyz", Options::default());
        assert_eq!(texte, "😀 xyz xyz");
        assert_eq!((portions[0].start, portions[0].end), (7, 10));
    }

    #[test]
    fn remplacer_tout_dans_la_note() {
        let mut tableau = TableData::de_taille(2, 2, true);
        tableau.rows = vec![
            vec!["Fruit".into(), "Pomme".into()],
            vec!["pomme verte".into(), "2".into()],
        ];
        let mut rouge = StyleSpan::nouvelle(0, 5);
        rouge.color_index = Some(3);
        tableau.definir_portions_cellule(1, 0, vec![rouge]);
        let mut blocs = vec![
            Block {
                text: "Une pomme, des POMMES.".into(),
                ..Block::default()
            },
            Block {
                genre: BlockType::Bullet,
                text: "pomme\npoire".into(),
                ..Block::default()
            },
            Block {
                genre: BlockType::Table,
                table: Some(tableau),
                ..Block::default()
            },
            Block {
                genre: BlockType::Image,
                text: "photo de pomme".into(),
                image: Some(ImageRef::nouvelle("img", "clé")),
                ..Block::default()
            },
        ];
        let mot = o(false, true, true);
        assert_eq!(compter(&blocs, "pomme", mot), 4, "pas « POMMES », pas la légende");
        assert_eq!(compter(&blocs, "pomme", Options::default()), 5);
        let n = remplacer_tout(&mut blocs, "pomme", "prune", mot);
        assert_eq!(n, 4);
        assert_eq!(blocs[0].text, "Une prune, des POMMES.");
        assert_eq!(blocs[1].text, "prune\npoire");
        let t = blocs[2].table.clone().unwrap_or_default();
        assert_eq!(t.rows, [["Fruit", "prune"], ["prune verte", "2"]]);
        assert_eq!(
            t.portions_a(1, 0)[0].color_index,
            Some(3),
            "couleur de cellule gardée"
        );
        assert_eq!(blocs[3].text, "photo de pomme", "image ni cherchée ni modifiée");
        assert_eq!(compter(&blocs, "pomme", mot), 0);
    }

    /// Plusieurs remplacements : une portion qui commence, finit ou tient dans un mot remplacé
    /// suit le nouveau mot, celles d'entre deux gardent leur texte.
    #[test]
    fn portions_a_cheval_sur_plusieurs_remplacements() {
        // « é😀 mot un mot deux mot » : les « mot » sont en 4..7, 11..14 et 20..23.
        let depart = "é😀 mot un mot deux mot";
        let gras = |debut, fin| StyleSpan {
            bold: true,
            ..StyleSpan::nouvelle(debut, fin)
        };
        for (par, attendu) in [
            ("parole", [(0, 10), (4, 13), (14, 32), (22, 24), (26, 32)]),
            ("x", [(0, 5), (4, 8), (9, 17), (12, 14), (16, 17)]),
        ] {
            let mut texte = depart.to_owned();
            let mut portions = vec![gras(0, 5), gras(5, 10), gras(12, 21), gras(16, 18), gras(21, 22)];
            let n = remplacer_texte(&mut texte, &mut portions, "mot", par, Options::default());
            assert_eq!(n, 3);
            assert_eq!(texte, depart.replace("mot", par));
            let bornes: Vec<_> = portions.iter().map(|s| (s.start, s.end)).collect();
            assert_eq!(bornes, attendu, "{par}");
        }
        // Remplacé par rien : la portion qui tenait dans le mot disparaît.
        let mut texte = depart.to_owned();
        let mut portions = vec![gras(5, 6), gras(5, 10)];
        remplacer_texte(&mut texte, &mut portions, "mot", "", Options::default());
        let bornes: Vec<_> = portions.iter().map(|s| (s.start, s.end)).collect();
        assert_eq!(bornes, [(4, 7)]);
    }
}
