//! Notes de plusieurs milliers de lignes, souvent d'un seul bloc : coller, trier, changer la
//! casse ou tout remplacer ne relit pas la note entière à chaque ligne. Textes inventés.

use std::time::{Duration, Instant};

use note36_core::lignes::TAILLES_TITRE;
use note36_core::remplacement::Options;

use super::textes::{Casse, OperationLignes};
use super::*;
use crate::redaction::html::{Collage, PortionCollee};

fn bloc(texte: &str, genre: BlockType) -> Block {
    Block {
        text: texte.to_owned(),
        genre,
        ..Block::default()
    }
}

/// Lignes telles qu'affichées : bloc et rang, genre, style de paragraphe, texte, portions.
fn vues(e: &Edition) -> Vec<String> {
    (0..e.nb_lignes())
        .filter_map(|n| Some((e.doc.bloc_de_ligne(n)?, e.doc.ligne(n)?)))
        .map(|(place, v)| {
            format!(
                "{place:?} {:?} {:?} « {} » {:?}",
                v.genre, v.bloc.style, v.texte, v.portions
            )
        })
        .collect()
}

/// Le texte collé d'un coup donne la même note que ses lignes tapées une par une avec Entrée.
#[test]
fn coller_des_lignes_comme_les_taper() {
    let titre = Block {
        spans: vec![StyleSpan {
            bold: true,
            taille_pt: Some(TAILLES_TITRE[0]),
            ..StyleSpan::nouvelle(0, 5)
        }],
        ..bloc("titre", BlockType::Text)
    };
    let couleur = Block {
        spans: vec![StyleSpan {
            color_index: Some(3),
            ..StyleSpan::nouvelle(1, 6)
        }],
        ..bloc("pain\nlait😀\n\nriz", BlockType::Text)
    };
    let chapeau = Block {
        style: Some("chapeau".to_owned()),
        ..bloc("chapeau", BlockType::Text)
    };
    let e = Edition::new(Document::depuis_blocs(vec![
        titre,
        couleur,
        bloc("un\n\ntrois", BlockType::Numbered),
        chapeau,
        bloc("", BlockType::Image),
        bloc("", BlockType::Bullet),
        bloc("", BlockType::Text),
    ]));
    let textes = [
        "a",
        "a\nb",
        "\na",
        "a\n\nb\nc",
        "a\nb\n",
        "\n\n",
        "é😀\n\n\nfin",
        "a\n\n",
    ];
    for ligne in 0..e.nb_lignes() {
        for colonne in 0..=e.longueur(ligne) {
            for texte in textes {
                let (mut tapee, mut collee) = (e.clone(), e.clone());
                tapee.curseur = Position::new(ligne, colonne);
                collee.curseur = tapee.curseur;
                for (i, morceau) in texte.split('\n').enumerate() {
                    if i > 0 {
                        tapee.curseur = tapee.doc.entree(tapee.curseur);
                    }
                    tapee.curseur = tapee.doc.inserer(tapee.curseur, morceau);
                }
                collee.inserer(texte);
                let ou = format!("{texte:?} en {ligne}, {colonne}");
                assert_eq!(vues(&collee), vues(&tapee), "{ou}");
                assert_eq!(collee.curseur, tapee.curseur, "{ou}");
            }
        }
    }
}

/// Collé sur une image, le texte ouvre un paragraphe après elle : sa première ligne garde sa
/// mise en forme et sa liste comme les autres.
#[test]
fn coller_mis_en_forme_apres_une_image() {
    let mut e = Edition::new(Document::depuis_blocs(vec![bloc("", BlockType::Image)]));
    let portion = |debut, fin| PortionCollee {
        debut,
        fin,
        changements: vec![Changement::attribut(Attribut::Gras, true)],
    };
    e.inserer_mis_en_forme(&Collage {
        texte: "pain\nlait".to_owned(),
        portions: vec![portion(0, 4), portion(5, 9)],
        genres: vec![GenreLigne::Puce; 2],
        ..Collage::default()
    });
    for n in [1, 2] {
        let v = e.doc.ligne(n).unwrap_or_else(|| panic!("ligne {n}"));
        assert_eq!(v.genre, GenreLigne::Puce, "ligne {n}");
        let gras: Vec<_> = v.portions.iter().map(|p| (p.start, p.end, p.bold)).collect();
        assert_eq!(gras, [(0, 4, true)], "ligne {n}");
    }
}

/// 10 000 lignes dans un seul bloc. La borne est très large : moins de deux secondes attendues
/// pour l'ensemble, de longues minutes si chaque ligne relisait la note.
#[test]
fn operations_sur_dix_mille_lignes() {
    const LIGNES: usize = 10_000;
    let texte = (0..LIGNES)
        .map(|n| format!("{:05} relevé du jour, rien à signaler", n % (LIGNES / 2)))
        .collect::<Vec<_>>()
        .join("\n");
    let largeur = texte.lines().next().map_or(0, |l| l.chars().count()) + 1;
    let debut = Instant::now();
    let etape = |nom: &str| {
        assert!(
            debut.elapsed() < Duration::from_secs(60),
            "{nom} : {:?}",
            debut.elapsed()
        );
    };

    let mut e = Edition::new(Document::depuis_blocs(vec![Block::default()]));
    e.inserer(&texte);
    assert_eq!((e.nb_lignes(), e.doc.blocs().len()), (LIGNES, 1));
    etape("coller");

    let mut mise_en_forme = Edition::new(Document::depuis_blocs(vec![Block::default()]));
    mise_en_forme.inserer_mis_en_forme(&Collage {
        portions: (0..LIGNES)
            .map(|n| PortionCollee {
                debut: n * largeur,
                fin: n * largeur + 5,
                changements: vec![Changement::attribut(Attribut::Gras, true)],
            })
            .collect(),
        texte,
        ..Collage::default()
    });
    assert_eq!(mise_en_forme.doc.blocs()[0].spans.len(), LIGNES);
    etape("coller mis en forme");

    e.tout_selectionner();
    assert!(e.changer_casse(Casse::Majuscules));
    etape("casse");
    assert!(e.operer_lignes(OperationLignes::TrierDecroissant));
    etape("trier");
    e.tout_selectionner();
    assert!(e.operer_lignes(OperationLignes::SupprimerDoublons));
    assert_eq!(e.nb_lignes(), LIGNES / 2);
    etape("doublons");
    assert_eq!(
        e.remplacer_tout("releve", "point", Options::default()),
        LIGNES / 2
    );
    etape("tout remplacer");
    let fin = Position::new(LIGNES / 2 - 1, 0);
    assert!(
        e.doc
            .texte(fin.ligne)
            .is_some_and(|(t, _)| t == "00000 point DU JOUR, RIEN À SIGNALER")
    );
}
