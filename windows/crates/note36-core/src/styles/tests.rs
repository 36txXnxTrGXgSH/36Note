//! Tests de l'algèbre des portions, portés des tests Android (`GrasItaliqueTest`,
//! `MiseEnFormeTest`, `EditingFeaturesTest`) et complétés pour l'UTF-16.

use super::*;
use crate::modele::longueur_utf16;

fn p(start: i32, end: i32) -> StyleSpan {
    StyleSpan::nouvelle(start, end)
}

fn gras(start: i32, end: i32) -> StyleSpan {
    StyleSpan {
        bold: true,
        ..p(start, end)
    }
}

fn couleur(start: i32, end: i32, indice: i32) -> StyleSpan {
    StyleSpan {
        color_index: Some(indice),
        ..p(start, end)
    }
}

/// Applique couleur et cran comme `TextStyles.apply(spans, s, e, colorIndex, sizeStep)`.
fn apply(spans: &[StyleSpan], s: i32, e: i32, couleur: Option<i32>, cran: Option<i32>) -> Vec<StyleSpan> {
    appliquer(
        spans,
        s,
        e,
        &Changement {
            couleur,
            cran,
            ..Default::default()
        },
    )
}

/// Sous-chaîne entre deux indices UTF-16.
fn extrait(texte: &str, start: i32, end: i32) -> String {
    let unites: Vec<u16> = texte.encode_utf16().collect();
    String::from_utf16_lossy(&unites[start as usize..end as usize])
}

fn bornes(spans: &[StyleSpan]) -> Vec<(i32, i32)> {
    spans.iter().map(|s| (s.start, s.end)).collect()
}

// ------------------------------------------------------------------ StyleSpan

#[test]
fn est_vide_et_meme_style_couvrent_tous_les_attributs() {
    // Chaque variante ne porte qu'un attribut : aucune n'est vide, aucune n'a le style d'une
    // autre ni celui d'une portion neutre. (Ajouter un champ à `StyleSpan` sans le traiter dans
    // `est_vide` et `meme_style_que` ne compile pas : déstructuration complète.)
    let mut extra = crate::modele::ChampsInconnus::new();
    extra.insert("ombre".to_owned(), serde_json::Value::Bool(true));
    let variantes = vec![
        couleur(0, 3, 2),
        StyleSpan {
            size_step: 1,
            ..p(0, 3)
        },
        gras(0, 3),
        StyleSpan {
            italic: true,
            ..p(0, 3)
        },
        StyleSpan {
            underline: true,
            ..p(0, 3)
        },
        StyleSpan {
            strike: true,
            ..p(0, 3)
        },
        StyleSpan {
            highlight: Some(4),
            ..p(0, 3)
        },
        StyleSpan {
            position: 1,
            ..p(0, 3)
        },
        StyleSpan {
            taille_pt: Some(20),
            ..p(0, 3)
        },
        StyleSpan { extra, ..p(0, 3) },
    ];
    assert!(p(0, 3).est_vide());
    assert!(couleur(3, 3, 2).est_vide(), "une portion sans largeur est vide");
    for (i, a) in variantes.iter().enumerate() {
        assert!(!a.est_vide(), "variante {i} jugée vide");
        assert!(
            !a.meme_style_que(&p(0, 3)),
            "variante {i} confondue avec le neutre"
        );
        for (j, b) in variantes.iter().enumerate() {
            assert_eq!(a.meme_style_que(b), i == j, "variantes {i} et {j}");
        }
    }
    // Les bornes ne comptent pas.
    assert!(couleur(0, 3, 2).meme_style_que(&couleur(5, 9, 2)));
}

#[test]
fn attributs_et_cles() {
    for a in Attribut::TOUS {
        assert_eq!(Attribut::depuis(a.cle()), Some(a));
    }
    assert_eq!(Attribut::depuis("clignotant"), None);
    assert!(
        StyleSpan {
            position: 1,
            ..p(0, 1)
        }
        .a(Attribut::Exposant)
    );
    assert!(
        StyleSpan {
            position: -1,
            ..p(0, 1)
        }
        .a(Attribut::Indice)
    );
    assert!(
        !StyleSpan {
            position: 1,
            ..p(0, 1)
        }
        .a(Attribut::Indice)
    );
}

// ------------------------------------------------------------------ GrasItaliqueTest

#[test]
fn basculer_met_en_gras_une_portion_qui_ne_l_est_pas() {
    assert_eq!(basculer(&[], 0, 7, Attribut::Gras), vec![gras(0, 7)]);
}

#[test]
fn basculer_retire_le_gras_d_une_portion_entierement_en_gras() {
    assert_eq!(
        basculer(&[gras(0, 16)], 3, 7, Attribut::Gras),
        vec![gras(0, 3), gras(7, 16)]
    );
}

#[test]
fn une_portion_en_partie_en_gras_passe_entierement_en_gras() {
    let partiel = [gras(0, 4)];
    assert!(!entierement_en(&partiel, 0, 10, Attribut::Gras));
    assert_eq!(basculer(&partiel, 0, 10, Attribut::Gras), vec![gras(0, 10)]);
}

#[test]
fn deux_portions_en_gras_qui_se_suivent_couvrent_l_intervalle() {
    let spans = [
        StyleSpan {
            color_index: Some(2),
            ..gras(0, 5)
        },
        gras(5, 9),
    ];
    assert!(entierement_en(&spans, 0, 9, Attribut::Gras));
    assert!(!entierement_en(&spans, 0, 10, Attribut::Gras));
    assert!(
        !entierement_en(&spans, 4, 4, Attribut::Gras),
        "un intervalle vide ne porte rien"
    );
}

#[test]
fn les_attributs_se_cumulent_et_survivent_a_un_changement_de_couleur() {
    let mut spans = basculer(&[], 0, 5, Attribut::Italique);
    spans = basculer(&spans, 0, 5, Attribut::Souligne);
    spans = basculer(&spans, 0, 5, Attribut::Barre);
    spans = apply(&spans, 0, 5, Some(4), None);
    let attendu = StyleSpan {
        color_index: Some(4),
        italic: true,
        underline: true,
        strike: true,
        ..p(0, 5)
    };
    assert_eq!(spans, vec![attendu]);
}

#[test]
fn retirer_le_dernier_attribut_efface_la_portion() {
    let spans = basculer(
        &[StyleSpan {
            strike: true,
            ..p(0, 5)
        }],
        0,
        5,
        Attribut::Barre,
    );
    assert!(spans.is_empty());
}

#[test]
fn effacer_le_style_retire_aussi_le_gras() {
    assert!(
        effacer(
            &[StyleSpan {
                italic: true,
                ..gras(0, 5)
            }],
            0,
            5
        )
        .is_empty()
    );
}

#[test]
fn le_texte_tape_apres_un_mot_en_gras_herite_du_gras() {
    assert_eq!(recaler(&[gras(0, 7)], "bonjour", "bonjour!"), vec![gras(0, 8)]);
}

#[test]
fn le_texte_tape_avant_un_mot_en_gras_reste_neutre() {
    assert_eq!(recaler(&[gras(0, 7)], "bonjour", "«bonjour"), vec![gras(1, 8)]);
}

#[test]
fn exposant_et_indice_s_excluent() {
    let spans = appliquer(&[], 0, 4, &Changement::attribut(Attribut::Exposant, true));
    assert_eq!(spans[0].position, 1);
    let spans = appliquer(&spans, 0, 4, &Changement::attribut(Attribut::Indice, true));
    assert_eq!(spans[0].position, -1);
    assert!(appliquer(&spans, 0, 4, &Changement::attribut(Attribut::Indice, false)).is_empty());
}

// ------------------------------------------------------------------ MiseEnFormeTest

const TEXTE: &str = "bonjour le monde";

fn longueur() -> i32 {
    longueur_utf16(TEXTE) as i32
}

fn bonjour_colore() -> Vec<StyleSpan> {
    vec![couleur(0, 7, 3)]
}

#[test]
fn une_selection_est_visee_telle_quelle() {
    assert_eq!(cible(longueur(), 4, 9, &bonjour_colore(), false), Some(4..9));
    assert_eq!(cible(longueur(), 4, 9, &bonjour_colore(), true), Some(4..9));
}

#[test]
fn une_selection_qui_deborde_est_ramenee_dans_le_texte() {
    assert_eq!(
        cible(longueur(), 2, 500, &bonjour_colore(), false),
        Some(2..longueur())
    );
}

#[test]
fn sans_selection_appliquer_vise_tout_le_bloc() {
    assert_eq!(
        cible(longueur(), 5, 5, &bonjour_colore(), false),
        Some(0..longueur())
    );
}

#[test]
fn sans_selection_effacer_ne_vise_que_la_portion_sous_le_curseur() {
    assert_eq!(cible(longueur(), 3, 3, &bonjour_colore(), true), Some(0..7));
}

#[test]
fn le_curseur_juste_apres_un_mot_colore_compte_encore_comme_dedans() {
    assert_eq!(cible(longueur(), 7, 7, &bonjour_colore(), true), Some(0..7));
    assert_eq!(portion_touchant(&bonjour_colore(), 7), Some(&couleur(0, 7, 3)));
    assert_eq!(style_a(&bonjour_colore(), 7), None);
}

#[test]
fn hors_de_toute_portion_rien_a_effacer() {
    assert_eq!(cible(longueur(), 12, 12, &bonjour_colore(), true), None);
}

#[test]
fn un_bloc_vide_n_offre_rien_a_mettre_en_forme() {
    assert_eq!(cible(0, 0, 0, &[], false), None);
    assert_eq!(cible(0, 0, 0, &[], true), None);
}

#[test]
fn effacer_un_mot_colore_laisse_les_autres_couleurs() {
    let deux = [couleur(0, 7, 3), couleur(11, 16, 5)];
    let c = cible(longueur(), 2, 2, &deux, true).unwrap();
    let apres = effacer(&deux, c.start, c.end);
    assert_eq!(apres, vec![couleur(11, 16, 5)]);
}

// ------------------------------------------------------------------ EditingFeaturesTest

#[test]
fn application_d_un_style_sur_une_selection() {
    let spans = apply(&[], 6, 11, Some(5), Some(1));
    assert_eq!(
        spans,
        vec![StyleSpan {
            size_step: 1,
            ..couleur(6, 11, 5)
        }]
    );
}

#[test]
fn un_nouveau_style_decoupe_celui_qui_existait() {
    let initial = apply(&[], 0, 20, Some(3), Some(0));
    let spans = apply(&initial, 5, 10, Some(7), None);
    assert_eq!(bornes(&spans), vec![(0, 5), (5, 10), (10, 20)]);
    assert_eq!(
        spans.iter().map(|s| s.color_index).collect::<Vec<_>>(),
        vec![Some(3), Some(7), Some(3)]
    );
}

#[test]
fn le_style_suit_le_texte_quand_on_ecrit_avant() {
    let spans = apply(&[], 8, 16, Some(2), Some(0)); // « le monde »
    let nouveau = "salut et bonjour le monde";
    let deplacees = recaler(&spans, "bonjour le monde", nouveau);
    assert_eq!(extrait(nouveau, deplacees[0].start, deplacees[0].end), "le monde");
}

#[test]
fn le_style_suit_le_texte_quand_on_efface_avant() {
    let spans = apply(&[], 17, 25, Some(2), Some(0));
    let nouveau = "bonjour le monde";
    let deplacees = recaler(&spans, "salut et bonjour le monde", nouveau);
    assert_eq!(extrait(nouveau, deplacees[0].start, deplacees[0].end), "le monde");
}

#[test]
fn un_style_disparait_avec_le_texte_qu_il_couvrait() {
    let spans = apply(&[], 3, 13, Some(4), Some(0));
    assert!(recaler(&spans, "un mot colore ici", "un ici").is_empty());
}

#[test]
fn effacer_le_style_d_une_portion() {
    let initial = apply(&[], 0, 10, Some(3), Some(2));
    assert_eq!(bornes(&effacer(&initial, 2, 5)), vec![(0, 2), (5, 10)]);
}

#[test]
fn changer_la_taille_preserve_les_couleurs_de_chaque_morceau() {
    let initial = apply(&apply(&[], 0, 3, Some(1), Some(0)), 3, 6, Some(2), Some(0));
    let agrandi = apply(&initial, 0, 6, None, Some(1));
    assert_eq!(
        agrandi.iter().map(|s| s.color_index).collect::<Vec<_>>(),
        vec![Some(1), Some(2)]
    );
    assert!(agrandi.iter().all(|s| s.size_step == 1));
}

#[test]
fn changer_la_couleur_preserve_les_tailles_de_chaque_morceau() {
    let initial = apply(&apply(&[], 0, 4, None, Some(2)), 4, 8, None, Some(-1));
    let recolore = apply(&initial, 0, 8, Some(6), None);
    assert_eq!(
        recolore.iter().map(|s| s.size_step).collect::<Vec<_>>(),
        vec![2, -1]
    );
    assert!(recolore.iter().all(|s| s.color_index == Some(6)));
}

// ------------------------------------------------------------------ règles de appliquer

#[test]
fn taille_en_points_et_cran_s_annulent() {
    let cran = apply(&[], 0, 5, None, Some(2));
    let points = appliquer(&cran, 0, 5, &Changement::taille_pt(16));
    assert_eq!(
        points,
        vec![StyleSpan {
            taille_pt: Some(16),
            ..p(0, 5)
        }]
    );
    let retour = apply(&points, 0, 5, None, Some(1));
    assert_eq!(
        retour,
        vec![StyleSpan {
            size_step: 1,
            ..p(0, 5)
        }]
    );
    // 0 retire la taille en points.
    assert!(appliquer(&points, 0, 5, &Changement::taille_pt(0)).is_empty());
}

#[test]
fn surligneur_et_remise_a_zero_de_la_couleur() {
    let s = appliquer(
        &[couleur(0, 5, 3)],
        0,
        5,
        &Changement {
            surligneur: Some(7),
            ..Default::default()
        },
    );
    assert_eq!(
        s,
        vec![StyleSpan {
            highlight: Some(7),
            ..couleur(0, 5, 3)
        }]
    );
    let s = appliquer(
        &s,
        0,
        5,
        &Changement {
            effacer_couleur: true,
            couleur: Some(9),
            ..Default::default()
        },
    );
    assert_eq!(
        s,
        vec![StyleSpan {
            highlight: Some(7),
            ..p(0, 5)
        }]
    );
    let s = appliquer(
        &s,
        0,
        5,
        &Changement {
            retirer_surligneur: true,
            ..Default::default()
        },
    );
    assert!(s.is_empty());
}

#[test]
fn intervalle_vide_ne_change_rien() {
    let spans = vec![couleur(0, 5, 3)];
    assert_eq!(appliquer(&spans, 4, 4, &Changement::couleur(1)), spans);
    assert_eq!(appliquer(&spans, 4, 2, &Changement::couleur(1)), spans);
    assert_eq!(effacer(&spans, 3, 3), spans);
}

#[test]
fn appliquer_au_bloc_entier_sans_selection() {
    // Sans sélection, la cible est tout le bloc : la couleur couvre tout, les attributs restent.
    let spans = vec![gras(2, 4)];
    let c = cible(10, 3, 3, &spans, false).unwrap();
    let apres = appliquer(&spans, c.start, c.end, &Changement::couleur(5));
    assert_eq!(
        apres,
        vec![
            couleur(0, 2, 5),
            StyleSpan {
                color_index: Some(5),
                ..gras(2, 4)
            },
            couleur(4, 10, 5)
        ]
    );
}

#[test]
fn les_champs_inconnus_suivent_les_morceaux() {
    let mut extra = crate::modele::ChampsInconnus::new();
    extra.insert("ombre".to_owned(), serde_json::Value::Bool(true));
    let ombre = StyleSpan {
        extra: extra.clone(),
        ..p(0, 6)
    };
    let apres = appliquer(&[ombre], 2, 4, &Changement::couleur(1));
    assert_eq!(apres.len(), 3);
    assert!(apres.iter().all(|s| s.extra == extra));
}

#[test]
fn effacer_garde_les_champs_inconnus() {
    // D-040 : « Effacer la mise en forme » retire ce que l'utilisateur voit (gras, couleur…)
    // et garde les champs inconnus de la portion, sur toute sa longueur.
    let mut extra = crate::modele::ChampsInconnus::new();
    extra.insert("ombre".to_owned(), serde_json::Value::Bool(true));
    let ombre_grasse = StyleSpan {
        extra: extra.clone(),
        ..gras(0, 6)
    };
    let apres = effacer(std::slice::from_ref(&ombre_grasse), 2, 4);
    assert_eq!(apres.len(), 3, "{apres:?}");
    assert!(apres.iter().all(|s| s.extra == extra));
    assert_eq!((apres[1].start, apres[1].end, apres[1].bold), (2, 4, false));
    assert!(apres[0].bold && apres[2].bold);
    // Portion qui ne porte qu'un champ inconnu : l'effacer ne change rien.
    let seule = StyleSpan {
        extra: extra.clone(),
        ..p(0, 6)
    };
    assert_eq!(effacer(std::slice::from_ref(&seule), 0, 6), vec![seule]);
    // Sans champ inconnu, rien ne reste sur la partie effacée.
    assert_eq!(effacer(&[gras(0, 6)], 0, 6), Vec::<StyleSpan>::new());
}

// ------------------------------------------------------------------ normaliser

#[test]
fn normaliser_trie_retire_les_vides_et_fusionne() {
    let spans = vec![
        couleur(5, 8, 2),
        p(0, 3),
        couleur(2, 5, 2),
        couleur(8, 8, 2),
        couleur(10, 12, 2),
    ];
    assert_eq!(normaliser(spans), vec![couleur(2, 8, 2), couleur(10, 12, 2)]);
}

#[test]
fn normaliser_ne_fusionne_pas_des_styles_differents() {
    let spans = vec![couleur(0, 3, 1), couleur(3, 6, 2)];
    assert_eq!(normaliser(spans.clone()), spans);
}

// ------------------------------------------------------------------ UTF-16

#[test]
fn recaler_avec_accents() {
    // « é » et « œ » valent une unité UTF-16 chacun.
    let ancien = "cœur léger";
    let spans = vec![couleur(5, 10, 1)]; // « léger »
    let nouveau = "un cœur très léger";
    let apres = recaler(&spans, ancien, nouveau);
    assert_eq!(extrait(nouveau, apres[0].start, apres[0].end), "léger");
    assert_eq!(bornes(&apres), vec![(13, 18)]);
}

#[test]
fn recaler_avec_emoji_avant() {
    // « 😀 » vaut deux unités UTF-16 : tout ce qui suit se décale de 2.
    let spans = vec![gras(0, 7)];
    let apres = recaler(&spans, "bonjour", "😀bonjour");
    assert_eq!(apres, vec![gras(2, 9)]);
    assert_eq!(extrait("😀bonjour", 2, 9), "bonjour");
}

#[test]
fn recaler_emoji_tape_apres_herite() {
    let apres = recaler(&[gras(0, 3)], "abc", "abc😀");
    assert_eq!(apres, vec![gras(0, 5)]);
}

#[test]
fn recaler_suppression_d_un_emoji_dans_une_portion() {
    // « a😀b » : la portion couvre tout (4 unités) ; on retire l'émoji.
    let apres = recaler(&[couleur(0, 4, 2)], "a😀b", "ab");
    assert_eq!(apres, vec![couleur(0, 2, 2)]);
}

#[test]
fn recaler_texte_mele() {
    let ancien = "Été 😀 : œuvre finie";
    // Portion sur « œuvre » : « Été » 3, espace 1, 😀 2, « : » 3 → début 9.
    let debut = longueur_utf16("Été 😀 : ") as i32;
    assert_eq!(debut, 9);
    let spans = vec![couleur(debut, debut + 5, 4)];
    assert_eq!(extrait(ancien, debut, debut + 5), "œuvre");
    let nouveau = "Été 😀😀 ! : œuvre finie";
    let apres = recaler(&spans, ancien, nouveau);
    assert_eq!(extrait(nouveau, apres[0].start, apres[0].end), "œuvre");
}

#[test]
fn recaler_sans_portion_ou_sans_changement() {
    assert!(recaler(&[], "a", "b").is_empty());
    let spans = vec![gras(0, 1)];
    assert_eq!(recaler(&spans, "a", "a"), spans);
}

#[test]
fn recaler_vers_texte_vide() {
    assert!(recaler(&[gras(0, 3)], "abc", "").is_empty());
}

#[test]
fn decaler_avec_position_connue() {
    // « aa » → « aaa » en tapant au début : recaler devine la fin (héritage), decaler sait.
    let spans = vec![gras(0, 2)];
    assert_eq!(recaler(&spans, "aa", "aaa"), vec![gras(0, 3)]);
    assert_eq!(decaler(&spans, 0, 0, 1, 3), vec![gras(1, 3)]);
    // Remplacement au milieu : même résultat que recaler.
    let spans = vec![couleur(0, 3, 1), couleur(5, 9, 2)];
    assert_eq!(
        decaler(&spans, 3, 2, 4, 11),
        recaler(&spans, "abcXYdefg", "abc1234defg")
    );
    assert!(decaler(&[], 0, 0, 1, 1).is_empty());
}
