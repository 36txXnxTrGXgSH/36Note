//! Transformations de texte du menu clic droit (FR-137), sans document : casse, ordre des
//! lignes, comptes.
//!
//! La casse change caractère par caractère et **seulement** quand la correspondance garde la
//! même longueur UTF-16 (« ß » reste « ß » en majuscules) : les portions de mise en forme, qui se
//! comptent en unités UTF-16 (D-015), restent alors exactes, sans recalcul.

/// Changement de casse (menu « Casse »).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Casse {
    /// MAJUSCULES.
    Majuscules,
    /// minuscules.
    Minuscules,
    /// Majuscule en début de phrase (le reste en minuscules).
    Phrase,
    /// Chaque Mot En Capitale (le reste en minuscules).
    Mots,
}

impl Casse {
    pub const TOUTES: [Casse; 4] = [Casse::Majuscules, Casse::Minuscules, Casse::Phrase, Casse::Mots];

    /// Libellé du menu.
    pub fn libelle(self) -> &'static str {
        match self {
            Casse::Majuscules => "MAJUSCULES",
            Casse::Minuscules => "minuscules",
            Casse::Phrase => "Majuscule en début de phrase",
            Casse::Mots => "Chaque Mot En Capitale",
        }
    }
}

/// Opération sur un groupe de lignes (menu « Lignes »).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OperationLignes {
    TrierCroissant,
    TrierDecroissant,
    SupprimerDoublons,
    SupprimerVides,
    Inverser,
}

impl OperationLignes {
    pub const TOUTES: [OperationLignes; 5] = [
        OperationLignes::TrierCroissant,
        OperationLignes::TrierDecroissant,
        OperationLignes::SupprimerDoublons,
        OperationLignes::SupprimerVides,
        OperationLignes::Inverser,
    ];

    /// Libellé du menu (« A→Z » s'écrit en toutes lettres : la flèche manque aux polices
    /// d'egui, D-052).
    pub fn libelle(self) -> &'static str {
        match self {
            OperationLignes::TrierCroissant => "Trier de A à Z",
            OperationLignes::TrierDecroissant => "Trier de Z à A",
            OperationLignes::SupprimerDoublons => "Supprimer les lignes en double",
            OperationLignes::SupprimerVides => "Supprimer les lignes vides",
            OperationLignes::Inverser => "Inverser l’ordre",
        }
    }
}

/// Majuscule de `c` quand elle garde la longueur UTF-16, sinon `c`.
fn majuscule(c: char) -> char {
    let mut m = c.to_uppercase();
    match (m.next(), m.next()) {
        (Some(u), None) if u.len_utf16() == c.len_utf16() => u,
        _ => c,
    }
}

/// Minuscule de `c` quand elle garde la longueur UTF-16, sinon `c`.
fn minuscule(c: char) -> char {
    let mut m = c.to_lowercase();
    match (m.next(), m.next()) {
        (Some(u), None) if u.len_utf16() == c.len_utf16() => u,
        _ => c,
    }
}

/// Lettre ou chiffre qui continue un mot (« aujourd’hui », « l’été » : l'apostrophe ne coupe
/// pas le mot ; le trait d'union, si : « Jean-Pierre »).
fn dans_un_mot(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '\'' | '’')
}

/// Ponctuation qui termine une phrase.
fn fin_de_phrase(c: char) -> bool {
    matches!(c, '.' | '!' | '?' | '…')
}

/// Change la casse de `texte`. `avant` : ce qui le précède sur sa ligne (le début d'une phrase
/// ou d'un mot se décide d'après lui) ; une ligne commence toujours une phrase.
pub fn changer_casse(texte: &str, avant: &str, casse: Casse) -> String {
    match casse {
        Casse::Majuscules => texte.chars().map(majuscule).collect(),
        Casse::Minuscules => texte.chars().map(minuscule).collect(),
        Casse::Mots => {
            let mut debut = !avant.chars().next_back().is_some_and(dans_un_mot);
            texte
                .chars()
                .map(|c| {
                    let sortie = if debut && c.is_alphanumeric() {
                        majuscule(c)
                    } else {
                        minuscule(c)
                    };
                    debut = !dans_un_mot(c);
                    sortie
                })
                .collect()
        }
        Casse::Phrase => {
            // Une phrase commence en début de ligne ou après « . ! ? … » ; les espaces, guillemets
            // et parenthèses d'ouverture ne la commencent pas encore.
            let mut attente = avant
                .chars()
                .rev()
                .find(|c| c.is_alphanumeric() || fin_de_phrase(*c))
                .is_none_or(fin_de_phrase);
            texte
                .chars()
                .map(|c| {
                    if c.is_alphanumeric() {
                        let sortie = if attente { majuscule(c) } else { minuscule(c) };
                        attente = false;
                        sortie
                    } else {
                        if fin_de_phrase(c) {
                            attente = true;
                        }
                        c
                    }
                })
                .collect()
        }
    }
}

/// Chiffres d'un nombre au-delà desquels on ne complète plus (un nombre plus long passe quand
/// même après les plus courts : son premier chiffre n'est pas un zéro de remplissage).
const CHIFFRES_MAX: usize = 32;

/// Clé de tri d'une ligne : chaque nombre complété de zéros à gauche jusqu'à `largeur`
/// chiffres, le reste tel quel ; « étape 9 » passe ainsi avant « étape 10 » (ordre naturel,
/// comme l'Explorateur de Windows).
fn cle_naturelle(texte: &str, largeur: usize) -> String {
    let mut cle = String::with_capacity(texte.len() + largeur);
    let mut nombre = String::new();
    let vider = |nombre: &mut String, cle: &mut String| {
        if !nombre.is_empty() {
            cle.extend(std::iter::repeat_n('0', largeur.saturating_sub(nombre.len())));
            cle.push_str(nombre);
            nombre.clear();
        }
    };
    for c in texte.chars() {
        if c.is_ascii_digit() {
            nombre.push(c);
        } else {
            vider(&mut nombre, &mut cle);
            cle.push(c);
        }
    }
    vider(&mut nombre, &mut cle);
    cle
}

/// Plus long nombre des lignes (en chiffres), borné à [`CHIFFRES_MAX`].
fn plus_long_nombre(textes: &[&str]) -> usize {
    textes
        .iter()
        .flat_map(|t| t.split(|c: char| !c.is_ascii_digit()).map(str::len))
        .max()
        .unwrap_or(0)
        .min(CHIFFRES_MAX)
}

/// Ordre des lignes après `operation` : indices des lignes gardées, dans leur nouvel ordre. Le
/// tri suit l'ordre alphabétique français (accents, « œ », casse ignorée, chiffres avant
/// lettres : le même que le tri des tableaux), les nombres selon leur valeur (« 9 » avant
/// « 10 », revue de FR-137), et il est stable ; les doublons sont comparés au texte exact (la
/// première occurrence reste) ; une ligne vide n'a que des espaces.
pub fn ordre_des_lignes(textes: &[&str], operation: OperationLignes) -> Vec<usize> {
    let mut ordre: Vec<usize> = (0..textes.len()).collect();
    let cles = || {
        let largeur = plus_long_nombre(textes);
        textes
            .iter()
            .map(|t| cle_naturelle(t, largeur))
            .collect::<Vec<_>>()
    };
    match operation {
        OperationLignes::TrierCroissant => {
            let cles = cles();
            ordre.sort_by(|&a, &b| note36_core::tableaux::comparer_francais(&cles[a], &cles[b]));
        }
        OperationLignes::TrierDecroissant => {
            let cles = cles();
            ordre.sort_by(|&a, &b| note36_core::tableaux::comparer_francais(&cles[b], &cles[a]));
        }
        OperationLignes::Inverser => ordre.reverse(),
        OperationLignes::SupprimerDoublons => {
            let mut vus = std::collections::HashSet::new();
            ordre.retain(|&i| vus.insert(textes[i]));
        }
        OperationLignes::SupprimerVides => ordre.retain(|&i| !textes[i].trim().is_empty()),
    }
    ordre
}

/// Pied du menu : « 3 mots · 18 caractères », au singulier pour 0 et 1.
pub fn pied(mots: usize, caracteres: usize, selection: bool) -> String {
    let pluriel = |n: usize, mot: &str| {
        if n > 1 {
            format!("{n} {mot}s")
        } else {
            format!("{n} {mot}")
        }
    };
    let ou = if selection { "Sélection" } else { "Note" };
    format!(
        "{ou}\u{a0}: {} · {}",
        pluriel(mots, "mot"),
        pluriel(caracteres, "caractère")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn majuscules_et_minuscules_gardent_la_longueur() {
        assert_eq!(
            changer_casse("élève à Noël", "", Casse::Majuscules),
            "ÉLÈVE À NOËL"
        );
        assert_eq!(
            changer_casse("ÉLÈVE À NOËL", "", Casse::Minuscules),
            "élève à noël"
        );
        // « ß » deviendrait « SS » (deux caractères) : il reste tel quel.
        assert_eq!(changer_casse("straße", "", Casse::Majuscules), "STRAßE");
        assert_eq!(changer_casse("ジャン 😀", "", Casse::Majuscules), "ジャン 😀");
        for casse in Casse::TOUTES {
            let t = "Œuvre d’été ǅ İstanbul ﬁn";
            let sortie = changer_casse(t, "", casse);
            assert_eq!(
                sortie.encode_utf16().count(),
                t.encode_utf16().count(),
                "{casse:?} : {sortie}"
            );
        }
    }

    #[test]
    fn debut_de_phrase() {
        assert_eq!(
            changer_casse(
                "JEAN EST LÀ. IL VIENT ! «\u{a0}OUI\u{a0}» DIT-IL",
                "",
                Casse::Phrase
            ),
            "Jean est là. Il vient ! «\u{a0}Oui\u{a0}» dit-il"
        );
        // Au milieu d'une phrase : pas de majuscule ; après un point : majuscule.
        assert_eq!(changer_casse("VOILÀ", "il dit ", Casse::Phrase), "voilà");
        assert_eq!(changer_casse("voilà", "Fin. ", Casse::Phrase), "Voilà");
    }

    #[test]
    fn chaque_mot() {
        assert_eq!(
            changer_casse("jean-pierre mange l’orange AUJOURD’HUI", "", Casse::Mots),
            "Jean-Pierre Mange L’orange Aujourd’hui"
        );
        // Au milieu d'un mot : la suite reste en minuscules.
        assert_eq!(changer_casse("NTRE", "re", Casse::Mots), "ntre");
        assert_eq!(changer_casse("entre", "re ", Casse::Mots), "Entre");
    }

    #[test]
    fn ordres() {
        let l = ["poire", "Été", "abricot", "", "poire", "  ", "école", "10 pommes"];
        let textes = |o: Vec<usize>| o.into_iter().map(|i| l[i]).collect::<Vec<_>>();
        assert_eq!(
            textes(ordre_des_lignes(&l, OperationLignes::TrierCroissant)),
            ["", "  ", "10 pommes", "abricot", "école", "Été", "poire", "poire"]
        );
        assert_eq!(
            textes(ordre_des_lignes(&l, OperationLignes::TrierDecroissant)),
            ["poire", "poire", "Été", "école", "abricot", "10 pommes", "  ", ""]
        );
        assert_eq!(
            textes(ordre_des_lignes(&l, OperationLignes::SupprimerDoublons)),
            ["poire", "Été", "abricot", "", "  ", "école", "10 pommes"]
        );
        assert_eq!(
            textes(ordre_des_lignes(&l, OperationLignes::SupprimerVides)),
            ["poire", "Été", "abricot", "poire", "école", "10 pommes"]
        );
        assert_eq!(
            textes(ordre_des_lignes(&l, OperationLignes::Inverser)),
            ["10 pommes", "école", "  ", "poire", "", "abricot", "Été", "poire"]
        );
    }

    /// Revue de FR-137 : les nombres se trient selon leur valeur, accents et casse comme avant.
    #[test]
    fn nombres_dans_l_ordre_naturel() {
        let l = [
            "étape 10",
            "Étape 9",
            "étape 1",
            "2. pain",
            "10. lait",
            "1. œufs",
            "étape 02",
        ];
        let textes = |o: Vec<usize>| o.into_iter().map(|i| l[i]).collect::<Vec<_>>();
        assert_eq!(
            textes(ordre_des_lignes(&l, OperationLignes::TrierCroissant)),
            [
                "1. œufs",
                "2. pain",
                "10. lait",
                "étape 1",
                "étape 02",
                "Étape 9",
                "étape 10"
            ]
        );
        assert_eq!(
            textes(ordre_des_lignes(&l, OperationLignes::TrierDecroissant)),
            [
                "étape 10",
                "Étape 9",
                "étape 02",
                "étape 1",
                "10. lait",
                "2. pain",
                "1. œufs"
            ]
        );
        // Égaux à la valeur près des zéros de tête : l'ordre d'origine reste (tri stable).
        let z = ["7 nains", "007 nains"];
        assert_eq!(ordre_des_lignes(&z, OperationLignes::TrierCroissant), [0, 1]);
        // Un nombre démesuré ne fait pas exploser la clé et passe après les petits.
        let long = "9".repeat(500);
        let g = [long.as_str(), "12"];
        assert_eq!(ordre_des_lignes(&g, OperationLignes::TrierCroissant), [1, 0]);
    }

    #[test]
    fn pied_du_menu() {
        assert_eq!(pied(1, 1, true), "Sélection\u{a0}: 1 mot · 1 caractère");
        assert_eq!(pied(3, 18, false), "Note\u{a0}: 3 mots · 18 caractères");
    }
}
