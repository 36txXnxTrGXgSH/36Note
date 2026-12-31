use super::*;

fn table(lignes: &[&[&str]]) -> TableData {
    TableData {
        rows: lignes
            .iter()
            .map(|l| l.iter().map(|c| (*c).to_owned()).collect())
            .collect(),
        header_row: true,
        ..TableData::default()
    }
}

fn rouge(texte: &str) -> Vec<StyleSpan> {
    vec![StyleSpan {
        color_index: Some(1),
        bold: true,
        ..StyleSpan::nouvelle(0, i32::try_from(longueur_utf16(texte)).unwrap_or(0))
    }]
}

#[test]
fn extraire_et_texte_tabule() {
    let mut t = table(&[
        &["Article", "Qté"],
        &["Papier", "12"],
        &["Encre \"noire\"", "a\tb"],
    ]);
    t.definir_portions_cellule(1, 1, rouge("12"));
    let r = Rectangle::entre((2, 1), (1, 0));
    assert_eq!((r.lignes(), r.colonnes(), r.cellules()), (2, 2, 4));
    assert!(r.contient(1, 1) && !r.contient(0, 0));
    let e = extraire(&t, r);
    assert!(!e.header_row, "l'en-tête n'est pas dans le rectangle");
    assert_eq!(e.portions_a(0, 1), rouge("12").as_slice());
    assert_eq!(
        vers_texte(&e, "\r\n"),
        "Papier\t12\r\n\"Encre \"\"noire\"\"\"\t\"a\tb\""
    );
    // Aller-retour par le texte tabulé.
    assert_eq!(
        depuis_texte(&vers_texte(&e, "\r\n")),
        Some(vec![
            vec!["Papier".to_owned(), "12".to_owned()],
            vec!["Encre \"noire\"".to_owned(), "a\tb".to_owned()],
        ])
    );
    assert!(extraire(&t, Rectangle::tout(&t)).header_row);
    assert!(extraire(&t, Rectangle::entre((9, 9), (8, 8))).rows.is_empty());
}

#[test]
fn texte_tabule_avec_guillemets_et_retours() {
    // Cellule Excel sur deux lignes, lignes de largeurs différentes, CRLF final.
    let brut = "Nom\tNote\r\n\"Ligne un\r\nligne deux\"\t3\r\nseul\r\n";
    assert_eq!(
        depuis_texte(brut),
        Some(vec![
            vec!["Nom".to_owned(), "Note".to_owned()],
            vec!["Ligne un\nligne deux".to_owned(), "3".to_owned()],
            vec!["seul".to_owned(), String::new()],
        ])
    );
    assert_eq!(depuis_texte("pas de tabulation"), None);
    assert_eq!(depuis_texte("\t"), Some(vec![vec![String::new(), String::new()]]));
}

/// Un texte de quelques Ko peut décrire une grille de millions de cases (une seule ligne très
/// large) : hors des bornes d'un tableau, elle n'est pas complétée, le collage est refusé.
#[test]
fn grille_demesuree_refusee_sans_etre_completee() {
    let brut = format!("{}\n{}", "\t".repeat(1_000), "x\n".repeat(1_000));
    let grille = depuis_texte(&brut).unwrap_or_default();
    let cases: usize = grille.iter().map(Vec::len).sum();
    assert_eq!(cases, 2_001, "les cases écrites, pas {}", 1_001 * 1_001);
    let mut table = TableData::de_taille(2, 2, false);
    let avant = table.clone();
    assert_eq!(
        coller(&mut table, 0, 0, &grille_sans_couleur(grille)),
        Err(RefusCollage::TropLarge)
    );
    assert_eq!(table, avant);
}

#[test]
fn html_avec_couleurs_et_gras() {
    let mut t = table(&[&["A", "B"], &["x<y", "deux\nlignes"]]);
    t.definir_portions_cellule(1, 0, rouge("x<y"));
    // Portion partielle : non reprise (elle ne couvre pas toute la cellule).
    t.definir_portions_cellule(
        1,
        1,
        vec![StyleSpan {
            italic: true,
            ..StyleSpan::nouvelle(0, 2)
        }],
    );
    let h = vers_html(&t, |i| format!("#couleur{i}"));
    assert_eq!(
        h,
        "<table border=\"1\" style=\"border-collapse:collapse\"><tr><th>A</th><th>B</th></tr>\
         <tr><td style=\"color:#couleur1\"><b>x&lt;y</b></td><td>deux<br>lignes</td></tr></table>"
    );
}

#[test]
fn coller_agrandit_et_suit_les_couleurs() {
    let mut t = table(&[&["a", "b"], &["c", "d"]]);
    t.definir_portions_cellule(1, 1, rouge("d"));
    t.definir_portions_cellule(0, 0, rouge("a"));
    let grille = vec![
        vec![
            CelluleCollee {
                texte: "vert".into(),
                couleur: Some(8),
            },
            CelluleCollee::texte("sans\u{7}"),
        ],
        vec![CelluleCollee::texte("x"), CelluleCollee::texte("y")],
    ];
    assert_eq!(coller(&mut t, 1, 1, &grille), Ok(()));
    assert_eq!(t.nb_lignes(), 3);
    assert_eq!(t.nb_colonnes(), 3);
    assert_eq!(t.rows[1], ["c", "vert", "sans"]);
    assert_eq!(t.rows[2], ["", "x", "y"]);
    assert_eq!(t.portions_a(1, 1)[0].color_index, Some(8));
    assert_eq!(t.portions_a(1, 1)[0].end, 4);
    assert!(t.portions_a(1, 2).is_empty());
    assert_eq!(
        t.portions_a(0, 0),
        rouge("a").as_slice(),
        "hors du collage : intact"
    );
    // Une cellule source sans couleur efface la couleur existante.
    assert_eq!(
        coller(&mut t, 1, 1, &[vec![CelluleCollee::texte("brut")]]),
        Ok(())
    );
    assert!(t.portions_a(1, 1).is_empty());
    // Bornes : rien ne change.
    let avant = t.clone();
    let large = vec![vec![CelluleCollee::texte("x"); 100]];
    assert_eq!(coller(&mut t, 0, 1, &large), Err(RefusCollage::TropLarge));
    let haute = vec![vec![CelluleCollee::texte("x")]; 2];
    assert_eq!(
        coller(&mut t, LIGNES_MAX - 1, 0, &haute),
        Err(RefusCollage::TropHaut)
    );
    let longue = vec![vec![CelluleCollee::texte("x".repeat(CELLULE_MAX + 1))]];
    assert_eq!(
        coller(&mut t, 0, 0, &longue),
        Err(RefusCollage::CelluleTropLongue)
    );
    assert_eq!(coller(&mut t, 0, 0, &[]), Err(RefusCollage::Vide));
    assert_eq!(t, avant);
}

#[test]
fn une_seule_decision_pour_toutes_les_cellules() {
    let mut t = table(&[&["un", "deux", ""], &["trois", "quatre", "cinq"]]);
    t.definir_portions_cellule(0, 0, rouge("un"));
    let toutes: Vec<_> = Rectangle::tout(&t).liste().collect();
    assert_eq!(toutes.len(), 6);
    // Une seule en gras : le gras est posé partout (pas de damier).
    assert!(!cellules_en(&t, &toutes, Attribut::Gras));
    assert!(styler_cellules(
        &mut t,
        &toutes,
        &StyleCellules::Basculer(Attribut::Gras)
    ));
    assert!(cellules_en(&t, &toutes, Attribut::Gras));
    assert!(t.portions_a(0, 2).is_empty(), "cellule vide ignorée");
    assert_eq!(t.portions_a(0, 0)[0].color_index, Some(1), "la couleur reste");
    // Toutes en gras : le gras est retiré partout.
    assert!(styler_cellules(
        &mut t,
        &toutes,
        &StyleCellules::Basculer(Attribut::Gras)
    ));
    assert!(!cellules_en(&t, &toutes, Attribut::Gras));
    assert!(t.portions_a(1, 1).is_empty());
    // Couleur puis effacement.
    let deux = [(1, 0), (1, 1)];
    assert!(styler_cellules(
        &mut t,
        &deux,
        &StyleCellules::Changer(Changement::couleur(5))
    ));
    assert_eq!(t.portions_a(1, 1)[0].color_index, Some(5));
    assert!(styler_cellules(&mut t, &deux, &StyleCellules::Effacer));
    assert!(t.portions_a(1, 0).is_empty());
    assert!(!styler_cellules(&mut t, &deux, &StyleCellules::Effacer));
    assert!(!styler_cellules(&mut t, &[(9, 9)], &StyleCellules::Effacer));
}

#[test]
fn coller_dans_un_tableau_irregulier_ne_perd_aucune_cellule() {
    // Revue de FR-062 : la largeur était lue sur la première ligne, les lignes plus longues
    // étaient raccourcies par le collage.
    let mut t = TableData {
        rows: vec![vec!["a".into()], vec!["b".into(), "c".into(), "d".into()]],
        header_row: false,
        ..TableData::default()
    };
    coller(&mut t, 0, 0, &[vec![CelluleCollee::texte("x")]]).unwrap();
    assert_eq!(t.rows[0], vec!["x".to_owned(), String::new(), String::new()]);
    assert_eq!(t.rows[1], vec!["b".to_owned(), "c".to_owned(), "d".to_owned()]);
}
