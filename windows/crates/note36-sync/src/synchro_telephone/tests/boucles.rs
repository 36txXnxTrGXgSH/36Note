//! Deux dossiers mis l'un dans l'autre, chacun de son côté : la boucle ne doit exister nulle part,
//! sinon ils quittent l'écran du PC et le téléphone les refuse à chaque synchro.

use std::collections::BTreeSet;

use super::*;
use crate::synchro::analyser;

/// `x` et `y` à la racine, chacun avec une note, en accord des deux côtés.
fn deux_dossiers() -> Banc {
    let banc = Banc::nouveau();
    let dans = |id: &str, dossier: &str| Item {
        parent_id: Some(dossier.into()),
        ..note(id, "texte")
    };
    let mut items = vec![dossier_invente("x"), dossier_invente("y")];
    items.extend([dans("dans-x", "x"), dans("dans-y", "y")]);
    banc.poser(items);
    banc.synchroniser();
    banc
}

fn hors_d_atteinte<'a>(items: impl IntoIterator<Item = &'a Item>) -> Vec<String> {
    let items: BTreeMap<&str, &Item> = items.into_iter().map(|i| (i.id.as_str(), i)).collect();
    let parent = |id: &str| items.get(id).and_then(|i| i.parent_id.as_deref());
    (items.keys().copied())
        .filter(|id| {
            std::iter::successors(parent(id), |p| parent(p))
                .nth(items.len())
                .is_some()
        })
        .map(str::to_owned)
        .collect()
}

fn verifier(banc: &Banc) {
    let ici = banc.magasin.lire().unwrap();
    assert_eq!(hors_d_atteinte(ici.iter()), [""; 0]);
    let ici: BTreeMap<String, Item> = ici.iter().map(|i| (i.id.clone(), i.clone())).collect();
    assert_eq!(ici, banc.tel().items);
    let (analyse, _) = banc.synchroniser();
    assert_eq!(analyse.plan.compteurs(), Default::default());
}

fn ranger(banc: &Banc, id: &str, dans: &str) {
    let mut item = banc.local(id);
    item.parent_id = Some(dans.into());
    banc.poser(vec![item]);
}

/// Chaque passage montre ce qui reste en conflit, et refait les mêmes choix.
fn trancher(banc: &Banc, choix: &[(&str, Choix)]) {
    let mut distant = DistantTelephone::new(&banc.client);
    for _ in 0..2 {
        let analyse = analyser(&banc.magasin, &banc.source, &mut distant).unwrap();
        for (id, choix) in choix {
            if matches!(analyse.plan.action(id), Action::Conflit(_)) {
                let (magasin, trousseau, choix) = (&banc.magasin, &banc.trousseau, choix.clone());
                resoudre_conflit(magasin, trousseau, &analyse, id, choix, &mut distant, 2_000).unwrap();
            }
        }
    }
}

#[test]
fn dossiers_mis_l_un_dans_l_autre_de_chaque_cote() {
    let banc = deux_dossiers();
    ranger(&banc, "x", "y");
    banc.tel().items.get_mut("y").unwrap().parent_id = Some("x".into());
    let (_, rapport) = banc.synchroniser();
    assert_eq!(rapport.refuses, BTreeMap::new());
    verifier(&banc);
}

#[test]
fn dossiers_en_conflit_mis_l_un_dans_l_autre() {
    let banc = deux_dossiers();
    ranger(&banc, "x", "y");
    let mut y = banc.local("y");
    y.title = "Y du PC".into();
    banc.poser(vec![y]);
    {
        let mut tel = banc.tel();
        tel.items.get_mut("x").unwrap().title = "X du téléphone".into();
        tel.items.get_mut("y").unwrap().parent_id = Some("x".into());
    }
    trancher(&banc, &[("x", Choix::GarderPc), ("y", Choix::GarderDistant)]);
    verifier(&banc);
    let ids: BTreeSet<String> = banc.ids().into_iter().collect();
    assert_eq!(ids.len(), 4);
}

/// Les deux dossiers dans un dossier protégé, ouvert ou fermé ici : ils attendent avec lui, rien ne
/// devient illisible, et l'issue annoncée (mot de passe retiré des deux côtés) les réunit.
#[test]
fn boucle_dans_un_dossier_protege() {
    for ouvert in [true, false] {
        let banc = deux_dossiers();
        banc.poser(vec![dossier_invente("c")]);
        ranger(&banc, "x", "c");
        ranger(&banc, "y", "c");
        banc.ops().proteger("c", MDP, false).unwrap();
        banc.synchroniser();
        if !ouvert {
            banc.trousseau.tout_fermer();
        }
        ranger(&banc, "x", "y");
        banc.tel().items.get_mut("y").unwrap().parent_id = Some("x".into());
        let (_, rapport) = banc.synchroniser();
        assert_eq!(rapport.refuses.keys().collect::<Vec<_>>(), ["c"]);
        assert_eq!(hors_d_atteinte(banc.magasin.lire().unwrap().iter()), [""; 0]);
        assert_eq!(tout_lisible(banc.magasin.lire().unwrap().iter(), MDP), 2);
        assert_eq!(tout_lisible(banc.tel().items.values(), MDP), 2);
        banc.retirer_protection(MDP);
        banc.sur_le_telephone(|t| t.retirer_protection(MDP));
        assert_eq!(banc.synchroniser().1.refuses, BTreeMap::new());
        trancher(&banc, &[("x", Choix::GarderPc), ("y", Choix::GarderDistant)]);
        verifier(&banc);
    }
}
