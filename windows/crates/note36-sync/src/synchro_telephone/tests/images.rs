//! Notes à plusieurs photos : trop lourdes pour un seul envoi, elles partent en plusieurs.

use super::*;
use crate::synchro::{Resultat, analyser, appliquer};

/// Une synchro sans rien à trancher, sous un plafond d'envoi réduit.
fn synchroniser(banc: &Banc) -> Resultat<(Analyse, Rapport)> {
    let mut distant = DistantTelephone::new(&banc.client);
    distant.corps_max = 6_000;
    let analyse = analyser(&banc.magasin, &banc.source, &mut distant)?;
    let acceptes = (analyse.plan.automatiques(true).into_iter())
        .map(str::to_owned)
        .collect();
    let (magasin, trousseau) = (&banc.magasin, &banc.trousseau);
    let rapport = appliquer(magasin, trousseau, &analyse, &acceptes, true, &mut distant, 3_000)?;
    Ok((analyse, rapport))
}

/// Une note de six photos de 2 000 octets.
fn note_a_photos(banc: &Banc) -> Item {
    let dossier = banc.magasin.emplacement().racine().to_path_buf();
    let photos: Vec<String> = (0..6).map(|n| format!("img-{n}")).collect();
    for photo in &photos {
        note36_core::images::reposer_chiffre(&dossier, photo, &"A".repeat(2_000)).unwrap();
    }
    Item {
        image_ids: photos,
        ..note("photos", "des vacances")
    }
}

fn tout_est_la(banc: &Banc, titre: &str) {
    let tel = banc.tel();
    assert_eq!(tel.items["photos"].title, titre);
    assert_eq!(tel.images.len(), 6, "{:?}", tel.images.keys());
    drop(tel);
    let envois = banc.tel().appliques;
    let (analyse, rapport) = synchroniser(banc).unwrap();
    assert_eq!(analyse.plan.compteurs(), Default::default());
    assert!(rapport.refuses.is_empty() && rapport.registre_mis_a_jour);
    assert_eq!(banc.tel().appliques, envois, "plus rien à envoyer");
}

#[test]
fn note_trop_lourde_envoyee_en_plusieurs_fois() {
    let banc = Banc::nouveau();
    banc.tel().corps_max = Some(6_000);
    let note = note_a_photos(&banc);
    banc.poser(vec![note.clone()]);
    let (_, rapport) = synchroniser(&banc).unwrap();
    assert_eq!(rapport.refuses, BTreeMap::new());
    tout_est_la(&banc, &note.title);

    // Un titre changé sur le PC part aussi.
    banc.poser(vec![Item {
        title: "Nouveau titre".into(),
        updated_at: note.updated_at + 1,
        ..note
    }]);
    let (_, rapport) = synchroniser(&banc).unwrap();
    assert_eq!(rapport.refuses, BTreeMap::new());
    tout_est_la(&banc, "Nouveau titre");
}

/// Coupée entre deux de ces envois : la note est arrivée, pas toutes ses photos.
#[test]
fn envoi_coupe_entre_deux_photos_repris() {
    for (coupure, ancien) in [(1, false), (2, false), (1, true), (2, true)] {
        let banc = Banc::nouveau();
        banc.tel().tait_ses_images = ancien;
        let note = note_a_photos(&banc);
        banc.poser(vec![note.clone()]);
        banc.tel().coupe_apres = Some(coupure);
        synchroniser(&banc).unwrap_err();
        assert!(banc.tel().images.len() < 6);
        let (_, rapport) = synchroniser(&banc).unwrap();
        assert_eq!(rapport.refuses, BTreeMap::new());
        tout_est_la(&banc, &note.title);
    }
}

/// Un fichier d'image manque d'un seul côté, les notes étant égales : il revient de l'autre.
#[test]
fn photo_manquante_d_un_seul_cote_reprise() {
    let banc = Banc::nouveau();
    let note = note_a_photos(&banc);
    banc.poser(vec![note.clone()]);
    synchroniser(&banc).unwrap();
    let racine = banc.magasin.emplacement().racine().to_path_buf();
    let ici = |id: &str| note36_core::images::lire_chiffre(&racine, id).unwrap();

    let gardee = banc.tel().images.remove("img-2").unwrap();
    note36_core::images::effacer(&racine, ["img-4"]);
    // Celle-ci manque aux deux : rien à faire, et rien ne se bloque.
    banc.tel().images.remove("img-5");
    note36_core::images::effacer(&racine, ["img-5"]);
    let (_, rapport) = synchroniser(&banc).unwrap();
    assert!(rapport.refuses.is_empty() && rapport.registre_mis_a_jour);
    assert_eq!(banc.tel().images.get("img-2"), Some(&gardee));
    assert_eq!(ici("img-4").as_ref(), Some(&gardee));
    assert_eq!(ici("img-5"), None);

    // Plus rien à envoyer ensuite, même si une photo reste introuvable.
    let envois = banc.tel().appliques;
    synchroniser(&banc).unwrap();
    assert_eq!(banc.tel().appliques, envois);
}
