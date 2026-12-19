//! Tests des opérations sur les tableaux, portés de `MergeAndSortTest` et `TableauPlusTest`
//! (Android), plus un test par cas de décalage des mises en forme.

use super::*;

fn t(lignes: &[&[&str]], entete: bool) -> TableData {
    TableData {
        rows: lignes
            .iter()
            .map(|l| l.iter().map(|c| (*c).to_owned()).collect())
            .collect(),
        header_row: entete,
        ..Default::default()
    }
}

fn couleur(start: i32, end: i32, indice: i32) -> StyleSpan {
    StyleSpan {
        color_index: Some(indice),
        ..StyleSpan::nouvelle(start, end)
    }
}

fn colonne(table: &TableData, c: usize) -> Vec<&str> {
    table.rows.iter().map(|l| l[c].as_str()).collect()
}

fn produits() -> TableData {
    t(
        &[
            &["Produit", "Quantité"],
            &["Vis", "10"],
            &["Écrou", "2"],
            &["Clou", "9"],
        ],
        true,
    )
}

fn cles(table: &TableData) -> Vec<&str> {
    table.cell_spans.keys().map(String::as_str).collect()
}

// ------------------------------------------------------------------ MergeAndSortTest : tri

#[test]
fn tri_alphabetique_croissant() {
    let mut table = produits();
    table.trier_par_colonne(0, true);
    assert_eq!(table.rows[0], vec!["Produit", "Quantité"]);
    assert_eq!(colonne(&table, 0)[1..], ["Clou", "Écrou", "Vis"]);
}

#[test]
fn tri_decroissant() {
    let mut table = produits();
    table.trier_par_colonne(0, false);
    assert_eq!(colonne(&table, 0)[1..], ["Vis", "Écrou", "Clou"]);
}

#[test]
fn les_nombres_sont_tries_comme_des_nombres() {
    let mut table = produits();
    table.trier_par_colonne(1, true);
    assert_eq!(colonne(&table, 1)[1..], ["2", "9", "10"]);
}

#[test]
fn les_cellules_vides_finissent_en_bas() {
    let mut table = t(&[&["Nom"], &["b"], &[""], &["a"]], true);
    table.trier_par_colonne(0, true);
    assert_eq!(colonne(&table, 0)[1..], ["a", "b", ""]);
}

#[test]
fn en_tri_decroissant_les_cellules_vides_remontent_comme_sur_android() {
    let mut table = t(&[&["Nom"], &["b"], &[""], &["a"]], true);
    table.trier_par_colonne(0, false);
    assert_eq!(colonne(&table, 0)[1..], ["", "b", "a"]);
}

#[test]
fn une_colonne_mixte_ne_fait_pas_planter_le_tri() {
    let valeurs = [
        "12", "n/a", "3", "8 kg", "1x", "9", "10", "11", "2", "7", "13x", "1", "10x", "", "5",
    ];
    let mut lignes: Vec<Vec<String>> = vec![vec!["Valeur".to_owned()]];
    lignes.extend(valeurs.iter().map(|v| vec![(*v).to_owned()]));
    let mut table = TableData {
        rows: lignes,
        header_row: true,
        ..Default::default()
    };
    table.trier_par_colonne(0, true);
    assert_eq!(table.nb_lignes(), valeurs.len() + 1);
    assert_eq!(table.rows[0][0], "Valeur");
    // Colonne texte : « 10 » avant « 2 », la cellule vide en dernier.
    assert_eq!(table.rows.last().unwrap()[0], "");
}

#[test]
fn un_tableau_sans_entete_trie_toutes_ses_lignes() {
    let mut table = t(&[&["c"], &["a"], &["b"]], false);
    table.trier_par_colonne(0, true);
    assert_eq!(colonne(&table, 0), ["a", "b", "c"]);
}

#[test]
fn virgule_decimale_acceptee() {
    let mut table = t(
        &[&["Prix"], &["3,5"], &["10"], &["-1,25"], &[""], &["3.25"]],
        true,
    );
    table.trier_par_colonne(0, true);
    assert_eq!(colonne(&table, 0)[1..], ["-1,25", "3.25", "3,5", "10", ""]);
}

#[test]
fn tri_stable_a_egalite() {
    // « vis » et « Vis » sont égaux (casse ignorée) : l'ordre d'origine est gardé, dans les deux
    // sens.
    let mut table = t(&[&["N", "id"], &["Vis", "1"], &["a", "2"], &["vis", "3"]], true);
    table.trier_par_colonne(0, true);
    assert_eq!(colonne(&table, 1)[1..], ["2", "1", "3"]);
    let mut table = t(&[&["N", "id"], &["Vis", "1"], &["a", "2"], &["vis", "3"]], true);
    table.trier_par_colonne(0, false);
    assert_eq!(colonne(&table, 1)[1..], ["1", "3", "2"]);
}

#[test]
fn tri_hors_colonne_ou_trop_court_ne_change_rien() {
    let mut table = produits();
    table.trier_par_colonne(5, true);
    assert_eq!(table, produits());
    let mut court = t(&[&["Titre"], &["seule"]], true);
    court.trier_par_colonne(0, true);
    assert_eq!(court, t(&[&["Titre"], &["seule"]], true));
}

// ------------------------------------------------------------------ ordre français

#[test]
fn ordre_alphabetique_francais() {
    let mut mots = vec![
        "Vis", "écrou", "Clou", "côte", "cote", "coté", "Côté", "œuf", "oeuvre", "Zèbre", "zebre",
    ];
    mots.sort_by(|a, b| comparer_francais(a, b));
    assert_eq!(
        mots,
        [
            "Clou", "cote", "coté", "côte", "Côté", "écrou", "œuf", "oeuvre", "Vis", "zebre", "Zèbre"
        ]
    );
}

#[test]
fn casse_ignoree_accents_seulement_a_egalite() {
    assert_eq!(comparer_francais("Vis", "vis"), Ordering::Equal);
    assert_eq!(comparer_francais("Écrou", "Vis"), Ordering::Less);
    assert_eq!(comparer_francais("Clou", "Écrou"), Ordering::Less);
    assert_eq!(comparer_francais("e", "é"), Ordering::Less);
    assert_eq!(
        comparer_francais("éa", "eb"),
        Ordering::Less,
        "l'accent ne compte qu'à égalité"
    );
    assert_eq!(comparer_francais("œ", "oe"), Ordering::Equal);
    assert_eq!(
        comparer_francais("2 vis", "vis"),
        Ordering::Less,
        "chiffres avant lettres"
    );
    assert_eq!(
        comparer_francais(" a", "1"),
        Ordering::Less,
        "espace avant chiffres"
    );
}

#[test]
fn lecture_des_nombres() {
    assert_eq!(lire_nombre("3,5"), Some(3.5));
    assert_eq!(lire_nombre("-2"), Some(-2.0));
    assert_eq!(lire_nombre("+1e3"), Some(1000.0));
    assert!(lire_nombre("NaN").unwrap().is_nan());
    assert_eq!(lire_nombre("-Infinity"), Some(f64::NEG_INFINITY));
    assert_eq!(lire_nombre("inf"), None, "Kotlin ne lit pas « inf »");
    assert_eq!(lire_nombre("8 kg"), None);
    assert_eq!(lire_nombre("1x"), None);
    assert_eq!(lire_nombre("1,2,3"), None);
}

// ------------------------------------------------------------------ mises en forme des cellules

#[test]
fn la_mise_en_forme_d_une_cellule_suit_le_tri_des_lignes() {
    let mut table = produits();
    table.definir_portions_cellule(1, 0, vec![couleur(0, 3, 1)]);
    table.trier_par_colonne(0, true);
    let ligne_vis = table.rows.iter().position(|l| l[0] == "Vis").unwrap();
    assert_eq!(table.portions_a(ligne_vis, 0), [couleur(0, 3, 1)]);
    assert_eq!(table.cell_spans.len(), 1);
}

#[test]
fn la_mise_en_forme_de_l_entete_reste_en_place_au_tri() {
    let mut table = produits();
    table.definir_portions_cellule(0, 1, vec![couleur(0, 8, 2)]);
    table.definir_portions_cellule(3, 1, vec![couleur(0, 1, 4)]); // « 9 »
    table.trier_par_colonne(1, true);
    assert_eq!(table.portions_a(0, 1), [couleur(0, 8, 2)]);
    assert_eq!(table.rows[2][1], "9");
    assert_eq!(table.portions_a(2, 1), [couleur(0, 1, 4)]);
}

#[test]
fn la_mise_en_forme_suit_le_texte_modifie_dans_une_cellule() {
    let mut table = produits();
    table.definir_cellule(1, 0, "Vis inox");
    table.definir_portions_cellule(1, 0, vec![couleur(4, 8, 2)]);
    table.definir_cellule(1, 0, "Grosse Vis inox");
    let portions = table.portions_a(1, 0);
    assert_eq!(portions.len(), 1);
    assert_eq!(
        &"Grosse Vis inox"[portions[0].start as usize..portions[0].end as usize],
        "inox"
    );
}

#[test]
fn un_style_couvrant_toute_la_cellule_s_etend_au_texte_ajoute() {
    let mut table = produits();
    table.definir_portions_cellule(1, 0, vec![couleur(0, 3, 2)]);
    table.definir_cellule(1, 0, "Vis longue");
    assert_eq!(table.portions_a(1, 0), [couleur(0, 10, 2)]);
}

#[test]
fn definir_cellule_avec_emoji_recale_en_utf16() {
    let mut table = produits();
    table.definir_portions_cellule(1, 0, vec![couleur(0, 3, 2)]);
    table.definir_cellule(1, 0, "😀 Vis");
    // L'émoji compte pour deux unités, plus l'espace : la portion passe à 3..6.
    assert_eq!(table.portions_a(1, 0), [couleur(3, 6, 2)]);
}

#[test]
fn definir_portions_vides_retire_l_entree() {
    let mut table = produits();
    table.definir_portions_cellule(1, 0, vec![couleur(0, 3, 2)]);
    table.definir_portions_cellule(1, 0, vec![]);
    assert!(table.cell_spans.is_empty());
}

#[test]
fn supprimer_une_ligne_decale_les_mises_en_forme_suivantes() {
    let mut table = produits();
    table.definir_portions_cellule(3, 0, vec![couleur(0, 4, 3)]);
    table.supprimer_ligne(1);
    assert!(table.portions_a(3, 0).is_empty());
    assert_eq!(table.portions_a(2, 0).len(), 1);
}

#[test]
fn supprimer_une_ligne_emporte_ses_mises_en_forme_et_garde_celles_du_dessus() {
    let mut table = produits();
    table.definir_portions_cellule(0, 0, vec![couleur(0, 1, 1)]);
    table.definir_portions_cellule(1, 1, vec![couleur(0, 1, 2)]);
    table.supprimer_ligne(1);
    assert_eq!(colonne(&table, 0), ["Produit", "Écrou", "Clou"]);
    assert_eq!(cles(&table), ["0:0"]);
}

#[test]
fn supprimer_une_colonne_emporte_ses_mises_en_forme() {
    let mut table = produits();
    table.definir_portions_cellule(1, 0, vec![couleur(0, 3, 1)]);
    table.definir_portions_cellule(1, 1, vec![couleur(0, 2, 4)]);
    table.supprimer_colonne(0);
    assert_eq!(table.cell_spans.len(), 1);
    assert_eq!(table.portions_a(1, 0)[0].color_index, Some(4));
    assert_eq!(table.rows[0], vec!["Quantité"]);
}

#[test]
fn on_garde_toujours_une_ligne_et_une_colonne() {
    let mut table = t(&[&["seule"]], false);
    table.supprimer_ligne(0);
    table.supprimer_colonne(0);
    assert_eq!(table, t(&[&["seule"]], false));
}

#[test]
fn inserer_une_ligne_decale_les_mises_en_forme() {
    let mut table = produits();
    table.definir_portions_cellule(1, 0, vec![couleur(0, 3, 1)]);
    table.definir_portions_cellule(2, 1, vec![couleur(0, 1, 2)]);
    table.inserer_ligne(2);
    assert_eq!(colonne(&table, 0), ["Produit", "Vis", "", "Écrou", "Clou"]);
    assert_eq!(cles(&table), ["1:0", "3:1"]);
}

#[test]
fn inserer_une_colonne_decale_les_mises_en_forme() {
    let mut table = produits();
    table.definir_portions_cellule(1, 0, vec![couleur(0, 3, 1)]);
    table.definir_portions_cellule(1, 1, vec![couleur(0, 2, 2)]);
    table.inserer_colonne(1);
    assert_eq!(table.rows[0], vec!["Produit", "", "Quantité"]);
    assert_eq!(cles(&table), ["1:0", "1:2"]);
}

#[test]
fn indices_ramenes_dans_les_bornes() {
    let mut table = produits();
    table.inserer_ligne(99);
    assert_eq!(table.nb_lignes(), 5);
    assert_eq!(table.rows[4], vec!["", ""]);
    table.inserer_colonne(99);
    assert_eq!(table.rows[0], vec!["Produit", "Quantité", ""]);
}

#[test]
fn ajouter_ligne_et_colonne() {
    let mut table = TableData::de_taille(0, 0, true);
    assert_eq!(table.rows, vec![vec![String::new()]]);
    table.ajouter_ligne();
    table.ajouter_colonne();
    assert_eq!((table.nb_lignes(), table.nb_colonnes()), (2, 2));
}

#[test]
fn cle_illisible_abandonnee_au_decalage() {
    let mut table = produits();
    table
        .cell_spans
        .insert("n'importe quoi".to_owned(), vec![couleur(0, 1, 1)]);
    table.definir_portions_cellule(1, 0, vec![couleur(0, 1, 2)]);
    table.inserer_ligne(0);
    assert_eq!(cles(&table), ["2:0"]);
}

// ------------------------------------------------------------------ TableauPlusTest

fn depart() -> TableData {
    t(&[&["Nom", "Âge"], &["Alice", "30"], &["Bob", "25"]], true)
}

#[test]
fn le_plus_entre_deux_lignes_insere_une_ligne_entre_elles() {
    let mut table = depart();
    // « Insérer une ligne après la ligne 2 » : position 2.
    table.inserer_ligne(2);
    assert_eq!(colonne(&table, 0), ["Nom", "Alice", "", "Bob"]);
    // « Insérer une ligne avant la ligne 4 » : position 3.
    table.inserer_ligne(3);
    assert_eq!(colonne(&table, 0), ["Nom", "Alice", "", "", "Bob"]);
}

#[test]
fn le_plus_entre_deux_colonnes_insere_une_colonne_entre_elles() {
    let mut table = depart();
    table.inserer_colonne(1);
    assert_eq!(table.rows[0], vec!["Nom", "", "Âge"]);
}

#[test]
fn on_n_insere_pas_au_dessus_de_la_ligne_de_titres() {
    let table = depart();
    assert!(!table.peut_inserer_au_dessus(0));
    assert!(table.peut_inserer_au_dessus(1));
    let sans_entete = TableData {
        header_row: false,
        ..depart()
    };
    assert!(sans_entete.peut_inserer_au_dessus(0));
}
