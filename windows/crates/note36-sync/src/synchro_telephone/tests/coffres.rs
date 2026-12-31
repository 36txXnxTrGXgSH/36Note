//! Dossiers protégés dont le verrou change pendant que l'autre côté change aussi : cas nommés,
//! puis toutes les paires d'opérations d'une liste ([`toutes_les_paires`]).

use std::collections::BTreeSet;

use note36_core::chiffrement;

use super::*;
use crate::synchro::{analyser, appliquer};

/// Changement fait d'un côté, dossiers protégés ouverts. Le suffixe rend ses textes uniques.
type Changement = fn(&Banc, &str);

impl Banc {
    /// Le téléphone vu comme un second PC : ses éléments, avec les mêmes opérations.
    fn autre_cote(&self) -> Banc {
        let autre = Banc::nouveau();
        autre.poser(self.tel().items.values().cloned().collect());
        autre
    }

    /// Le téléphone devient l'état de `autre`.
    fn telephone_devient(&self, autre: &Banc) {
        self.tel().items = carte(&autre.magasin.lire().unwrap());
    }

    /// Fait `changement` sur le téléphone.
    fn sur_le_telephone(&self, changement: impl FnOnce(&Banc)) {
        let autre = self.autre_cote();
        changement(&autre);
        self.telephone_devient(&autre);
    }

    fn essayer(&self) -> Resultat<(Analyse, Rapport)> {
        let (magasin, trousseau) = (&self.magasin, &self.trousseau);
        synchroniser_telephone(magasin, trousseau, &self.source, &self.client, true, 1_000)
    }

    /// Synchronise, suppressions confirmées ; `pendant` se passe entre l'analyse et l'écriture.
    fn synchroniser_avec(&self, pendant: impl FnOnce()) -> (Analyse, Rapport) {
        let mut distant = DistantTelephone::new(&self.client);
        let analyse = analyser(&self.magasin, &self.source, &mut distant).unwrap();
        pendant();
        let acceptes = analyse.plan.automatiques(true);
        let acceptes = acceptes.into_iter().map(str::to_owned).collect();
        let (magasin, trousseau) = (&self.magasin, &self.trousseau);
        let rapport = appliquer(magasin, trousseau, &analyse, &acceptes, true, &mut distant, 2_000);
        (analyse, rapport.unwrap())
    }

    /// Tranche un conflit ; rien ne doit être refusé.
    fn trancher(&self, analyse: &Analyse, id: &str, choix: Choix) {
        let mut distant = DistantTelephone::new(&self.client);
        let (magasin, trousseau) = (&self.magasin, &self.trousseau);
        let rapport = resoudre_conflit(magasin, trousseau, analyse, id, choix, &mut distant, 2_000).unwrap();
        assert!(rapport.refuses.is_empty(), "{id} : {:?}", rapport.refuses);
    }

    fn renommer(&self, id: &str, titre: &str) {
        self.modifier(id, |i| i.title = titre.to_owned());
    }

    fn modifier(&self, id: &str, changer: impl FnOnce(&mut Item)) {
        let mut item = self.local(id);
        changer(&mut item);
        self.poser(vec![item]);
    }

    /// Réécrit une note protégée dont le dossier est ouvert.
    fn reecrire(&self, id: &str, texte: &str) {
        let item = self.local(id);
        let blocs = note(id, texte).blocks;
        self.poser(vec![self.trousseau.preparer_ecriture(&item, blocs).unwrap()]);
    }

    fn supprimer(&self, id: &str) {
        self.ops().supprimer(id, Origine::Application).unwrap();
    }

    fn creer(&self, parent: &str, titre: &str, texte: &str) -> String {
        let blocs = note("x", texte).blocks;
        self.ops().creer_note(Some(parent), titre, 0, blocs).unwrap()
    }
}

fn carte(items: &[Item]) -> BTreeMap<String, Item> {
    items.iter().map(|i| (i.id.clone(), i.clone())).collect()
}

/// `banc_avec_coffre`, avec un sous-dossier « s » (note « e5 ») dans « c ».
fn banc_avec_sous_dossier() -> Banc {
    let banc = Banc::nouveau();
    let dans = |parent: &str, item: Item| Item {
        parent_id: Some(parent.into()),
        ..item
    };
    let mut items = vec![
        Item {
            title: "Coffre inventé".into(),
            ..dossier_invente("c")
        },
        dans("c", dossier_invente("s")),
        dans("s", note("e5", "secret 5")),
        note("l", "libre"),
    ];
    items.extend((0..5).map(|n| dans("c", note(&format!("e{n}"), &format!("secret {n}")))));
    banc.poser(items);
    banc.ops().proteger("c", MDP, false).unwrap();
    assert!(banc.synchroniser().1.refuses.is_empty());
    banc
}

/// Les deux côtés identiques, plus rien à faire, accord enregistré.
fn verifier_a_jour(banc: &Banc) {
    let (analyse, rapport) = banc.synchroniser();
    assert_eq!(analyse.plan.compteurs(), Default::default());
    assert!(
        rapport.refuses.is_empty() && rapport.registre_mis_a_jour,
        "{rapport:?}"
    );
    let empreintes = |items: &BTreeMap<String, Item>| -> BTreeMap<String, String> {
        (items.iter().map(|(id, i)| (id.clone(), empreinte(i)))).collect()
    };
    let ici = carte(&banc.magasin.lire().unwrap());
    assert_eq!(empreintes(&ici), empreintes(&banc.tel().items));
}

// ------------------------------ mot de passe changé, dossier avec un sous-dossier

/// Le sous-dossier ne change pas quand le mot de passe change, mais les téléphones déjà installés
/// exigent qu'il accompagne le dossier : il part avec lui, même si le mot de passe a été changé
/// avant cette version, ou sur un autre appareil.
#[test]
fn sous_dossier_d_un_coffre_dont_le_mot_de_passe_change() {
    for a_jour in [false, true] {
        for renomme_la_bas in [false, true] {
            let banc = banc_avec_sous_dossier();
            banc.tel().a_jour = a_jour;
            banc.ops().changer_mot_de_passe("c", MDP, NOUVEAU_MDP).unwrap();
            banc.trousseau.tout_fermer();
            if renomme_la_bas {
                banc.sur_le_telephone(|t| t.renommer("s", "Sous-dossier renommé"));
            }
            banc.poser(vec![note("l", "libre, modifiée")]);
            let (_, rapport) = banc.synchroniser();
            assert!(rapport.refuses.is_empty(), "{:?}", rapport.refuses);
            assert!(rapport.registre_mis_a_jour);
            assert_eq!(tout_lisible(banc.tel().items.values(), NOUVEAU_MDP), 6);
            assert_eq!(textes(&banc.tel().items["l"]), ["libre, modifiée"]);
            if renomme_la_bas {
                assert_eq!(banc.local("s").title, "Sous-dossier renommé");
            }
            verifier_a_jour(&banc);
        }
    }
}

/// Dans l'autre sens, et avec un dossier protégé à part dans le dossier protégé.
#[test]
fn mot_de_passe_change_sur_le_telephone_avec_un_sous_dossier() {
    let banc = banc_avec_sous_dossier();
    banc.sur_le_telephone(|t| {
        t.ops().changer_mot_de_passe("c", MDP, NOUVEAU_MDP).unwrap();
    });
    let (_, rapport) = banc.synchroniser();
    assert!(rapport.refuses.is_empty(), "{:?}", rapport.refuses);
    assert_eq!(tout_lisible(banc.magasin.lire().unwrap().iter(), NOUVEAU_MDP), 6);
    verifier_a_jour(&banc);
}

// ------------------------------ mot de passe changé là-bas et note supprimée

/// Mot de passe changé ou retiré sur le téléphone, et une note (ou un sous-dossier) du dossier
/// supprimée là-bas : la suppression ne fait plus refuser toute la synchro. La note est dans la
/// corbeille avec le verrou qui l'ouvre.
#[test]
fn mot_de_passe_change_la_bas_et_note_supprimee() {
    for retirer in [false, true] {
        let banc = banc_avec_sous_dossier();
        let ancien = banc.local("c").lock.unwrap();
        banc.trousseau.tout_fermer();
        banc.sur_le_telephone(|t| {
            if retirer {
                t.retirer_protection(MDP);
            } else {
                t.ops().changer_mot_de_passe("c", MDP, NOUVEAU_MDP).unwrap();
            }
            t.supprimer("e1");
            t.supprimer("s");
            t.poser(vec![note("l", "libre, modifiée")]);
        });
        let (_, rapport) = banc.essayer().expect("rien ne bloque la synchro");
        // Trois suppressions sur neuf éléments : confirmation demandée. Le dossier attend entier.
        assert_eq!(rapport.suppressions_retenues.unwrap().locales.len(), 3);
        assert_eq!(textes(&banc.local("l")), ["libre, modifiée"]);
        assert_eq!(tout_lisible(banc.magasin.lire().unwrap().iter(), MDP), 6);

        let (_, rapport) = appliquer_confirme(&banc);
        assert!(rapport.refuses.is_empty(), "{:?}", rapport.refuses);
        let lisibles = tout_lisible(banc.magasin.lire().unwrap().iter(), NOUVEAU_MDP);
        assert_eq!(lisibles, if retirer { 0 } else { 4 });
        assert_eq!(banc.ids(), ["c", "e0", "e2", "e3", "e4", "l"]);
        verifier_a_jour(&banc);

        // Dans la corbeille, encore lisible avec l'ancien mot de passe.
        let (corbeille, _) = (banc.magasin)
            .modifier_fichier(|c: &mut note36_core::corbeille::Corbeille| Ok::<_, ErreurMagasin>(c.clone()))
            .unwrap();
        for id in ["e1", "e5"] {
            let entree = (corbeille.entrees.iter())
                .find(|e| e.items.iter().any(|i| i.id == id))
                .unwrap();
            assert_eq!(entree.verrou_porteur.as_ref(), Some(&ancien), "{id}");
        }
    }
}

/// Synchronise en confirmant les suppressions.
fn appliquer_confirme(banc: &Banc) -> (Analyse, Rapport) {
    banc.synchroniser_avec(|| ())
}

/// Note supprimée là-bas, modifiée ici entre l'analyse et l'écriture : elle reste, et le dossier
/// attend avec elle au lieu de tout refuser.
#[test]
fn note_supprimee_la_bas_et_modifiee_ici_pendant_la_synchro() {
    let banc = banc_avec_sous_dossier();
    banc.sur_le_telephone(|t| {
        t.ops().changer_mot_de_passe("c", MDP, NOUVEAU_MDP).unwrap();
        t.supprimer("e1");
        t.poser(vec![note("l", "libre, modifiée")]);
    });
    let (_, rapport) = banc.synchroniser_avec(|| banc.reecrire("e1", "secret 1, modifié"));
    assert!(rapport.modifies_depuis_analyse.contains("e1"));
    assert_eq!(textes(&banc.local("l")), ["libre, modifiée"]);
    assert_eq!(tout_lisible(banc.magasin.lire().unwrap().iter(), MDP), 6);
    let (_, rapport) = banc.synchroniser();
    assert!(rapport.refuses["c"].starts_with(RETENU), "{:?}", rapport.refuses);
    assert_eq!(tout_lisible(banc.magasin.lire().unwrap().iter(), MDP), 6);
}

/// Mot de passe changé ici entre l'analyse et l'écriture, note du dossier ajoutée sur le téléphone :
/// elle est chiffrée avec l'ancien, et ne doit pas arriver sous le nouveau.
#[test]
fn mot_de_passe_change_ici_pendant_la_synchro() {
    let banc = banc_avec_sous_dossier();
    banc.sur_le_telephone(|t| {
        t.ouvrir_coffre(MDP);
        t.creer("c", "Ajoutée", "ajoutée là-bas");
        t.poser(vec![note("l", "libre, modifiée")]);
    });
    let changer = || banc.ops().changer_mot_de_passe("c", MDP, NOUVEAU_MDP).unwrap();
    let (_, rapport) = banc.synchroniser_avec(changer);
    assert_eq!(textes(&banc.local("l")), ["libre, modifiée"]);
    assert!(rapport.refuses.contains_key("c"), "{:?}", rapport.refuses);
    assert_eq!(tout_lisible(banc.magasin.lire().unwrap().iter(), NOUVEAU_MDP), 6);
    assert_eq!(tout_lisible(banc.tel().items.values(), MDP), 7);
}

/// Une note qui a son propre mot de passe, supprimée sur le téléphone : son verrou part avec elle,
/// ce n'est pas un mot de passe changé pendant la synchro. Les autres changements arrivent.
#[test]
fn note_a_son_propre_mot_de_passe_supprimee_la_bas() {
    let banc = Banc::nouveau();
    banc.poser(vec![note("p", "secret"), note("l", "libre"), note("m", "autre")]);
    banc.ops().proteger("p", MDP, false).unwrap();
    assert!(banc.synchroniser().1.refuses.is_empty());
    banc.sur_le_telephone(|t| {
        t.supprimer("p");
        t.poser(vec![note("l", "libre, modifiée")]);
    });
    let (_, rapport) = appliquer_confirme(&banc);
    assert!(rapport.refuses.is_empty(), "{:?}", rapport.refuses);
    assert_eq!(textes(&banc.local("l")), ["libre, modifiée"]);
    assert!(banc.magasin.lire().unwrap().iter().all(|i| i.id != "p"));
    verifier_a_jour(&banc);
}

/// Dossier renommé sur le téléphone entre l'analyse et l'envoi de son nouveau mot de passe : le
/// téléphone refuserait le dossier seul, et garderait ses notes rechiffrées sous l'ancien verrou.
#[test]
fn dossier_change_sur_le_telephone_pendant_la_synchro() {
    let banc = banc_avec_sous_dossier();
    banc.ops().changer_mot_de_passe("c", MDP, NOUVEAU_MDP).unwrap();
    banc.poser(vec![note("l", "libre, modifiée")]);
    let (_, rapport) = banc.synchroniser_avec(|| banc.sur_le_telephone(|t| t.renommer("c", "Renommé")));
    assert!(rapport.refuses.contains_key("c") && !rapport.registre_mis_a_jour);
    assert_eq!(textes(&banc.tel().items["l"]), ["libre, modifiée"]);
    assert_eq!(tout_lisible(banc.tel().items.values(), MDP), 6);
}

// ------------------------------ notes en clair vers un dossier retenu

/// Mot de passe retiré d'un côté, note créée dans le dossier de ce côté, note du dossier modifiée
/// de l'autre : la nouvelle note, en clair, attend avec le dossier au lieu de bloquer tout.
#[test]
fn note_en_clair_vers_un_dossier_retenu_attend() {
    for retire_sur_le_telephone in [true, false] {
        let banc = banc_avec_coffre();
        let retirer = |b: &Banc| {
            b.retirer_protection(MDP);
            b.creer("c", "Ajoutée", "ajout en clair");
        };
        let modifier = |b: &Banc| {
            b.ouvrir_coffre(MDP);
            b.reecrire("e1", "secret 1, modifié");
        };
        if retire_sur_le_telephone {
            banc.sur_le_telephone(retirer);
            modifier(&banc);
        } else {
            retirer(&banc);
            banc.sur_le_telephone(modifier);
        }
        banc.trousseau.tout_fermer();
        banc.sur_le_telephone(|t| t.poser(vec![note("l", "libre, modifiée")]));
        for _ in 0..2 {
            let (_, rapport) = banc.essayer().expect("rien ne bloque la synchro");
            assert_eq!(textes(&banc.local("l")), ["libre, modifiée"]);
            assert_eq!(rapport.refuses.len(), 1, "{:?}", rapport.refuses);
            assert!(rapport.refuses["c"].starts_with(RETENU), "{:?}", rapport.refuses);
            assert!(rapport.registre_mis_a_jour);
        }
        // L'issue annoncée : retiré des deux côtés.
        if retire_sur_le_telephone {
            banc.retirer_protection(MDP);
        } else {
            banc.sur_le_telephone(|t| t.retirer_protection(MDP));
        }
        let (analyse, rapport) = banc.synchroniser();
        assert!(rapport.refuses.is_empty(), "{:?}", rapport.refuses);
        // Réécrite des deux côtés (déchiffrée ici, déchiffrée là-bas) : au choix de l'utilisateur.
        let choix = if retire_sur_le_telephone {
            Choix::GarderPc
        } else {
            Choix::GarderDistant
        };
        banc.trancher(&analyse, "e1", choix);
        let ici = banc.magasin.lire().unwrap();
        for texte in ["ajout en clair", "secret 1, modifié"] {
            assert!(ici.iter().any(|i| textes(i) == [texte]), "{texte}");
            assert!(banc.tel().items.values().any(|i| textes(i) == [texte]), "{texte}");
        }
        verifier_a_jour(&banc);
    }
}

/// Dossier trop gros pour une requête, mot de passe retiré ici : une note créée dedans ne part pas
/// avant lui, ce qui ferait refuser la requête où elle voyage.
#[test]
fn note_en_clair_ne_part_pas_avant_son_dossier() {
    let banc = banc_avec_coffre();
    banc.retirer_protection(MDP);
    banc.creer("c", "Ajoutée", "ajout en clair");
    banc.poser(vec![note("l", "libre, modifiée")]);
    let (_, rapport) = appliquer_avec(&banc, 3, CORPS_MAX);
    assert_eq!(textes(&banc.tel().items["l"]), ["libre, modifiée"]);
    assert!(rapport.refuses["c"].contains("ensemble"), "{:?}", rapport.refuses);
    assert!(rapport.registre_mis_a_jour);
    assert!(banc.synchroniser().1.refuses.is_empty());
    verifier_a_jour(&banc);
}

/// Le dossier attend la confirmation de suppressions : une note en clair qui y va attend aussi.
#[test]
fn note_en_clair_attend_les_suppressions_a_confirmer() {
    let banc = banc_avec_coffre();
    banc.sur_le_telephone(|t| {
        t.retirer_protection(MDP);
        for id in ["e0", "e1", "e2"] {
            t.supprimer(id);
        }
        t.creer("c", "Ajoutée", "ajout en clair");
        t.poser(vec![note("l", "libre, modifiée")]);
    });
    banc.trousseau.tout_fermer();
    let (_, rapport) = banc.essayer().expect("rien ne bloque la synchro");
    assert_eq!(rapport.suppressions_retenues.unwrap().locales.len(), 3);
    assert_eq!(textes(&banc.local("l")), ["libre, modifiée"]);
    assert!(rapport.registre_mis_a_jour);
    appliquer_confirme(&banc);
    verifier_a_jour(&banc);
    assert_eq!(banc.ids().len(), 5);
}

/// Note en clair créée sur le téléphone dans un dossier que le PC vient de protéger : elle attend
/// l'ouverture du dossier, puis part chiffrée avec lui.
#[test]
fn note_en_clair_vers_un_dossier_protege_ici_attend_son_ouverture() {
    let banc = Banc::nouveau();
    let dedans = |id: &str, texte: &str| Item {
        parent_id: Some("c".into()),
        ..note(id, texte)
    };
    banc.poser(vec![
        dossier_invente("c"),
        dedans("e0", "secret 0"),
        note("l", "libre"),
    ]);
    banc.synchroniser();
    banc.ops().proteger("c", MDP, false).unwrap();
    banc.trousseau.tout_fermer();
    banc.tel()
        .items
        .insert("n".into(), dedans("n", "créée sur le téléphone"));
    banc.tel().items.insert("l".into(), note("l", "libre, modifiée"));
    let (_, rapport) = banc.essayer().expect("rien ne bloque la synchro");
    assert_eq!(textes(&banc.local("l")), ["libre, modifiée"]);
    assert!(
        rapport.refuses["c"].contains("ouvrez-le"),
        "{:?}",
        rapport.refuses
    );
    assert!(rapport.registre_mis_a_jour);

    banc.ouvrir_coffre(MDP);
    let (_, rapport) = banc.synchroniser();
    assert!(rapport.refuses.is_empty(), "{:?}", rapport.refuses);
    assert_eq!(tout_lisible(banc.tel().items.values(), MDP), 2);
    assert_eq!(tout_lisible(banc.magasin.lire().unwrap().iter(), MDP), 2);
    verifier_a_jour(&banc);
}

// ------------------------------ note supprimée de l'autre côté

/// Note supprimée du côté opposé au changement de mot de passe : elle n'y laisse rien à l'ancien
/// mot de passe. Le dossier passe, et elle seule demande un choix, qui aboutit.
#[test]
fn note_supprimee_de_l_autre_cote_ne_retient_pas_le_dossier() {
    for mdp_sur_le_pc in [true, false] {
        for garder_la_note in [true, false] {
            let banc = banc_avec_sous_dossier();
            let changer = |b: &Banc| b.ops().changer_mot_de_passe("c", MDP, NOUVEAU_MDP).unwrap();
            let supprimer = |b: &Banc| {
                b.supprimer("e1");
                b.supprimer("s");
            };
            if mdp_sur_le_pc {
                changer(&banc);
                banc.sur_le_telephone(supprimer);
            } else {
                supprimer(&banc);
                banc.sur_le_telephone(changer);
            }
            banc.trousseau.tout_fermer();
            let (analyse, rapport) = banc.essayer().unwrap();
            assert!(analyse.retenus.is_empty(), "{:?}", analyse.retenus);
            assert!(rapport.registre_mis_a_jour, "{rapport:?}");
            for id in ["e1", "e5"] {
                assert!(matches!(analyse.plan.action(id), Action::Conflit(_)), "{id}");
            }
            tout_lisible(banc.tel().items.values(), NOUVEAU_MDP);
            tout_lisible(banc.magasin.lire().unwrap().iter(), NOUVEAU_MDP);

            let choix = if garder_la_note == mdp_sur_le_pc {
                Choix::GarderPc
            } else {
                Choix::GarderDistant
            };
            for id in ["e1", "e5"] {
                banc.trancher(&analyse, id, choix.clone());
            }
            banc.synchroniser();
            let attendues = if garder_la_note { 6 } else { 4 };
            assert_eq!(tout_lisible(banc.tel().items.values(), NOUVEAU_MDP), attendues);
            assert_eq!(banc.ids().contains(&"e1".to_owned()), garder_la_note);
            verifier_a_jour(&banc);
        }
    }
}

// ------------------------------ toutes les paires

/// Mot de passe d'un second dossier protégé, « p », rangé dans « c ».
const AUTRE_MDP: &str = "autre-invente";

/// Ce qu'on peut faire d'un côté pendant que l'autre fait autre chose. Le suffixe (« ici »,
/// « là-bas ») rend chaque texte unique.
const CHANGEMENTS: &[(&str, Changement)] = &[
    ("rien", |_, _| {}),
    ("c : mot de passe changé", |b, s| changer(b, "c", MDP, s)),
    ("c : mot de passe retiré", |b, _| retirer(b, "c")),
    ("c : note ajoutée", |b, s| {
        b.creer("c", s, &format!("ajoutée {s}"));
    }),
    ("e1 modifiée", |b, s| b.reecrire("e1", &format!("modifiée {s}"))),
    ("e1 supprimée", |b, _| b.supprimer("e1")),
    ("s renommé", |b, s| b.renommer("s", s)),
    ("s supprimé", |b, _| b.supprimer("s")),
    ("s : note ajoutée", |b, s| {
        b.creer("s", s, &format!("ajoutée {s}"));
    }),
    ("c renommé", |b, s| b.renommer("c", s)),
    ("c supprimé", |b, _| b.supprimer("c")),
    ("e1 sortie de c", |b, _| deplacer(b, "e1", None)),
    ("d0 entrée dans c", |b, _| deplacer(b, "d0", Some("c"))),
    ("d entré dans c", |b, _| deplacer(b, "d", Some("c"))),
    ("s sorti de c", |b, _| deplacer(b, "s", None)),
    ("c : sous-dossier et note ajoutés", |b, s| {
        let dossier = b.ops().creer_dossier(Some("c"), s, 0).unwrap();
        b.creer(&dossier, s, &format!("ajoutée {s}"));
    }),
    ("p : mot de passe changé", |b, s| changer(b, "p", AUTRE_MDP, s)),
    ("p : mot de passe retiré", |b, _| retirer(b, "p")),
    ("p sorti de c", |b, _| deplacer(b, "p", None)),
    ("e1 déplacée dans p", |b, _| deplacer(b, "e1", Some("p"))),
    ("s déplacé dans p", |b, _| deplacer(b, "s", Some("p"))),
    ("d protégé", |b, s| b.ops().proteger("d", s, false).unwrap()),
    ("d : note ajoutée", |b, s| {
        b.creer("d", s, &format!("ajoutée {s}"));
    }),
    ("d supprimé", |b, _| b.supprimer("d")),
    ("c : mot de passe changé, e1 supprimée, s renommé", |b, s| {
        changer(b, "c", MDP, s);
        b.supprimer("e1");
        b.renommer("s", s);
    }),
    (
        "c : mot de passe retiré, note ajoutée, e1 supprimée",
        |b, s| {
            retirer(b, "c");
            b.creer("c", s, &format!("ajoutée {s}"));
            b.supprimer("e1");
        },
    ),
    (
        "c : mot de passe changé, c rangé dans un nouveau dossier",
        |b, s| {
            changer(b, "c", MDP, s);
            let dossier = b.ops().creer_dossier(None, s, 0).unwrap();
            deplacer(b, "c", Some(&dossier));
        },
    ),
];

fn changer(banc: &Banc, id: &str, ancien: &str, nouveau: &str) {
    banc.ops().changer_mot_de_passe(id, ancien, nouveau).unwrap();
}

fn retirer(banc: &Banc, id: &str) {
    banc.ops().retirer_protection(id).unwrap();
}

fn deplacer(banc: &Banc, id: &str, parent: Option<&str>) {
    banc.ops().deplacer(id, parent).unwrap();
}

/// Toutes les clés vues : une note est lisible si l'une ouvre le verrou de son dossier **et** son
/// contenu.
#[derive(Default)]
struct Cles(Vec<chiffrement::Cle>);

impl Cles {
    fn prendre(&mut self, banc: &Banc) {
        for id in banc.trousseau.ids_ouverts() {
            self.0.push(banc.trousseau.cle_de(&id).unwrap());
        }
    }

    /// Trousseau où chaque dossier protégé de `items` est ouvert.
    fn trousseau(&self, items: &BTreeMap<String, Item>) -> Trousseau {
        let trousseau = Trousseau::nouveau();
        for item in items.values() {
            if let Some(verrou) = &item.lock {
                let bonne = (self.0.iter()).find_map(|c| chiffrement::verifier_cle_brute(verrou, c.octets()));
                trousseau.ouvrir(item.id.clone(), bonne.expect("verrou inconnu"));
            }
        }
        trousseau
    }

    /// Texte de chaque note ; une note illisible est une erreur.
    fn textes(&self, items: &BTreeMap<String, Item>) -> Result<BTreeSet<String>, String> {
        let trousseau = self.trousseau(items);
        (items.values().filter(|i| i.est_note()))
            .map(|i| {
                let blocs = trousseau.blocs_de(i).ok_or(format!("{} illisible", i.id))?;
                Ok(blocs[0].text.clone())
            })
            .collect()
    }
}

/// Dossier protégé « c » (notes e0 et e1, sous-dossier « s » avec e2, dossier protégé à part « p »
/// avec p0), dossier « d » (note d0), notes libres « l » et « m ».
fn etat_de_depart() -> Banc {
    let banc = Banc::nouveau();
    let dans = |parent: &str, item: Item| Item {
        parent_id: Some(parent.into()),
        ..item
    };
    banc.poser(vec![
        dossier_invente("c"),
        dans("c", note("e0", "secret 0")),
        dans("c", note("e1", "secret 1")),
        dans("c", dossier_invente("s")),
        dans("s", note("e2", "secret 2")),
        dans("c", dossier_invente("p")),
        dans("p", note("p0", "autre secret")),
        dossier_invente("d"),
        dans("d", note("d0", "dans d")),
        note("l", "libre"),
        note("m", "libre aussi"),
    ]);
    // Assez de notes pour que deux ou trois suppressions n'attendent pas de confirmation.
    banc.poser((0..20).map(|n| note(&format!("z{n}"), "remplissage")).collect());
    banc.ops().proteger("p", AUTRE_MDP, false).unwrap();
    banc.ops().proteger("c", MDP, false).unwrap();
    banc
}

/// Une paire : ce que le PC et le téléphone ont fait chacun de leur côté, puis trois
/// synchronisations. Rend ce qui ne va pas, et en une ligne ce qui s'est passé.
fn essayer_paire(
    depart: &Banc,
    (ici, la_bas): (&BTreeMap<String, Item>, &BTreeMap<String, Item>),
    cles: &Cles,
    ouvert: bool,
    a_jour: bool,
) -> Result<String, String> {
    let base = carte(&depart.magasin.lire().unwrap());
    let banc = Banc::nouveau();
    banc.poser(base.values().cloned().collect());
    banc.synchroniser();
    let poser = |items: &BTreeMap<String, Item>| {
        let issue = banc.magasin.modifier(|b| {
            *b = items.values().cloned().collect();
            Ok::<_, ErreurMagasin>(())
        });
        issue.unwrap();
    };
    poser(ici);
    banc.poser(vec![note("m", "modifiée ici")]);
    banc.tel().items = la_bas.clone();
    banc.tel().items.insert("l".into(), note("l", "modifiée là-bas"));
    banc.tel().a_jour = a_jour;
    if ouvert {
        for (id, cle) in ouverts(&cles.trousseau(ici)) {
            banc.trousseau.ouvrir(id, cle);
        }
    }

    // Ce qui doit rester quelque part : tout, sauf ce qu'un côté a changé ou supprimé exprès.
    let (avant, a, b) = (cles.textes(&base)?, cles.textes(ici)?, cles.textes(la_bas)?);
    let gardes: BTreeSet<&String> = (a.union(&b))
        .filter(|t| !avant.contains(*t) || (a.contains(*t) && b.contains(*t)))
        .filter(|t| !["libre", "libre aussi"].contains(&t.as_str()))
        .collect();
    let mut dernier = String::new();
    let mut en_attente = BTreeMap::new();
    for passage in 1..=3 {
        let erreur = |quoi: String| format!("passage {passage} : {quoi}");
        let (analyse, rapport) = (banc.essayer()).map_err(|e| erreur(format!("synchro refusée : {e}")))?;
        let chez_moi = carte(&banc.magasin.lire().unwrap());
        let chez_lui = banc.tel().items.clone();
        let ici = cles.textes(&chez_moi).map_err(|e| erreur(format!("ici, {e}")))?;
        let la_bas = cles
            .textes(&chez_lui)
            .map_err(|e| erreur(format!("là-bas, {e}")))?;
        if let Some(perdu) = gardes
            .iter()
            .find(|t| !ici.contains(**t) && !la_bas.contains(**t))
        {
            return Err(erreur(format!("« {perdu} » perdu")));
        }
        if !ici.contains("modifiée là-bas") || !la_bas.contains("modifiée ici") {
            return Err(erreur(format!(
                "une note sans rapport attend : {:?}",
                rapport.refuses
            )));
        }
        let conflits = analyse.plan.compteurs().conflits;
        dernier = format!("{conflits} conflit(s), {:?}", rapport.refuses);
        if passage == 1 {
            continue;
        }
        if !rapport.registre_mis_a_jour {
            return Err(erreur(format!("accord non enregistré : {:?}", rapport.refuses)));
        }
        if passage == 3 && !rapport.appliques.is_empty() {
            return Err(erreur(format!("toujours en mouvement : {:?}", rapport.appliques)));
        }
        let dit = conflits > 0 || !rapport.refuses.is_empty() || rapport.suppressions_retenues.is_some();
        en_attente = rapport.refuses;
        if passage == 3 && !dit && chez_moi != chez_lui {
            return Err(erreur("différents sans rien dire".into()));
        }
        if passage == 3 && !dit {
            dernier = "à jour".into();
        }
    }
    if !en_attente.is_empty() {
        suivre_les_messages(&banc, &en_attente, cles)?;
    }
    Ok(dernier)
}

/// Fait ce que disent les messages (`refuses`) : plus aucun dossier protégé n'attend ensuite.
fn suivre_les_messages(banc: &Banc, refuses: &BTreeMap<String, String>, cles: &Cles) -> Result<(), String> {
    let retirer_partout = |b: &Banc| {
        let items = carte(&b.magasin.lire().unwrap());
        for (id, cle) in ouverts(&cles.trousseau(&items)) {
            b.trousseau.ouvrir(id, cle);
        }
        for (id, message) in refuses {
            let protege = items.get(id).is_some_and(|i| i.lock.is_some());
            if protege && !message.contains("ouvrez-le") {
                retirer(b, id);
            }
        }
    };
    retirer_partout(banc);
    banc.sur_le_telephone(retirer_partout);
    let (_, mut rapport) = banc.essayer().map_err(|e| format!("messages suivis : {e}"))?;
    // Un dossier supprimé attend que le conflit d'une de ses notes soit tranché.
    (rapport.refuses).retain(|_, message| !message.contains("contient encore"));
    if !rapport.refuses.is_empty() {
        return Err(format!(
            "messages suivis ({refuses:?}), et il reste {:?}",
            rapport.refuses
        ));
    }
    Ok(())
}

fn ouverts(trousseau: &Trousseau) -> Vec<(String, chiffrement::Cle)> {
    (trousseau.ids_ouverts().into_iter())
        .map(|id| (id.clone(), trousseau.cle_de(&id).unwrap()))
        .collect()
}

/// Chaque changement de la liste d'un côté, avec un mot de passe changé ou retiré de l'autre :
/// jamais de synchro refusée en entier, de note illisible, de texte perdu, ni de différence passée
/// sous silence.
#[test]
fn mot_de_passe_change_avec_chaque_changement() {
    let verrou =
        |n: usize| CHANGEMENTS[n].0.starts_with("c : mot de passe") && !CHANGEMENTS[n].0.contains(',');
    essayer_les_paires(|a, b, ouverts| !ouverts && (verrou(a) || verrou(b)));
}

/// Contenu passé d'un dossier protégé à un autre, auquel l'autre côté touche : le message nomme le
/// dossier en cause, et le suivre suffit.
#[test]
fn contenu_passe_d_un_dossier_protege_a_un_autre() {
    let paires = [
        ("e1 déplacée dans p", "p : mot de passe retiré"),
        ("s déplacé dans p", "p : mot de passe retiré"),
        ("s déplacé dans p", "s : note ajoutée"),
    ];
    essayer_les_paires(|a, b, _| {
        let (a, b) = (CHANGEMENTS[a].0, CHANGEMENTS[b].0);
        paires.contains(&(a, b)) || paires.contains(&(b, a))
    });
}

/// Toutes les paires de changements, dossiers fermés puis ouverts : plusieurs minutes.
#[test]
#[ignore = "plusieurs minutes ; à lancer après un changement dans `groupes` ou `synchro`"]
fn toutes_les_paires() {
    essayer_les_paires(|_, _, _| true);
}

fn essayer_les_paires(choisie: impl Fn(usize, usize, bool) -> bool) {
    let depart = etat_de_depart();
    let base = carte(&depart.magasin.lire().unwrap());
    let mut cles = Cles::default();
    cles.prendre(&depart);
    let mut etats: Vec<[BTreeMap<String, Item>; 2]> = Vec::new();
    for (_, changement) in CHANGEMENTS {
        etats.push(["ici", "là-bas"].map(|cote| {
            let banc = Banc::nouveau();
            banc.poser(base.values().cloned().collect());
            for (id, cle) in ouverts(&depart.trousseau) {
                banc.trousseau.ouvrir(id, cle);
            }
            changement(&banc, cote);
            cles.prendre(&banc);
            carte(&banc.magasin.lire().unwrap())
        }));
    }
    let paires: Vec<(usize, usize, bool, bool)> = (0..etats.len())
        .flat_map(|a| (0..etats.len()).map(move |b| (a, b)))
        .flat_map(|(a, b)| [(a, b, false, false), (a, b, true, true)])
        .filter(|(a, b, ouverts, _)| choisie(*a, *b, *ouverts))
        .collect();
    let suivante = std::sync::atomic::AtomicUsize::new(0);
    let issues = Mutex::new(Vec::new());
    std::thread::scope(|fils| {
        for _ in 0..6 {
            fils.spawn(|| {
                // Un `Banc` par fil : le départ n'est lu que par son magasin.
                while let Some(&(a, b, ouvert, a_jour)) =
                    paires.get(suivante.fetch_add(1, std::sync::atomic::Ordering::Relaxed))
                {
                    let issue = essayer_paire(&depart, (&etats[a][0], &etats[b][1]), &cles, ouvert, a_jour);
                    let nom = format!(
                        "PC « {} », téléphone « {} »{}",
                        CHANGEMENTS[a].0,
                        CHANGEMENTS[b].0,
                        if ouvert { ", ouverts" } else { "" }
                    );
                    issues.lock().unwrap().push((a, b, nom, issue));
                }
            });
        }
    });
    let mut issues = issues.into_inner().unwrap();
    issues.sort_by(|x, y| (x.0, x.1, &x.2).cmp(&(y.0, y.1, &y.2)));
    let mut echecs = Vec::new();
    for (_, _, nom, issue) in &issues {
        match issue {
            Ok(texte) => println!("{nom} : {texte}"),
            Err(texte) => echecs.push(format!("{nom} : {texte}")),
        }
    }
    assert!(
        echecs.is_empty(),
        "{} sur {} :\n{}",
        echecs.len(),
        issues.len(),
        echecs.join("\n")
    );
}
