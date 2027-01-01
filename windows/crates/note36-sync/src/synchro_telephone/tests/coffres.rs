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
    pub(super) fn sur_le_telephone(&self, changement: impl FnOnce(&Banc)) {
        let autre = self.autre_cote();
        changement(&autre);
        self.telephone_devient(&autre);
    }

    fn essayer(&self) -> Resultat<(Analyse, Rapport)> {
        let (magasin, trousseau) = (&self.magasin, &self.trousseau);
        synchroniser_telephone(magasin, trousseau, &self.source, &self.client, true, 1_000)
    }

    /// Synchronise, suppressions confirmées ; `pendant` se passe entre l'analyse et l'écriture.
    pub(super) fn synchroniser_avec(&self, pendant: impl FnOnce()) -> (Analyse, Rapport) {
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
    pub(super) fn trancher(&self, analyse: &Analyse, id: &str, choix: Choix) {
        let mut distant = DistantTelephone::new(&self.client);
        let (magasin, trousseau) = (&self.magasin, &self.trousseau);
        let rapport = resoudre_conflit(magasin, trousseau, analyse, id, choix, &mut distant, 2_000).unwrap();
        assert!(rapport.refuses.is_empty(), "{id} : {:?}", rapport.refuses);
    }

    fn renommer(&self, id: &str, titre: &str) {
        self.modifier(id, |i| i.title = titre.to_owned());
    }

    pub(super) fn modifier(&self, id: &str, changer: impl FnOnce(&mut Item)) {
        let mut item = self.local(id);
        changer(&mut item);
        self.poser(vec![item]);
    }

    /// Réécrit une note protégée dont le dossier est ouvert.
    pub(super) fn reecrire(&self, id: &str, texte: &str) {
        let item = self.local(id);
        let blocs = note(id, texte).blocks;
        self.poser(vec![self.trousseau.preparer_ecriture(&item, blocs).unwrap()]);
    }

    fn supprimer(&self, id: &str) {
        self.ops().supprimer(id, Origine::Application).unwrap();
    }

    pub(super) fn creer(&self, parent: &str, titre: &str, texte: &str) -> String {
        let blocs = note("x", texte).blocks;
        self.ops().creer_note(Some(parent), titre, 0, blocs).unwrap()
    }
}

fn carte(items: &[Item]) -> BTreeMap<String, Item> {
    items.iter().map(|i| (i.id.clone(), i.clone())).collect()
}

/// `banc_avec_coffre`, avec un sous-dossier « s » (note « e5 ») dans « c ».
pub(super) fn banc_avec_sous_dossier() -> Banc {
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
pub(super) fn verifier_a_jour(banc: &Banc) {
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

/// Modifiées ou supprimées ici pendant une synchronisation qui n'avait rien à y faire : la suivante
/// envoie ces changements, sans demander si la note a été « créée des deux côtés ».
#[test]
fn changement_pendant_une_synchro_sans_rien_a_faire() {
    let banc = banc_avec_sous_dossier();
    banc.synchroniser_avec(|| {
        banc.renommer("c", "Autre nom");
        banc.renommer("l", "Autre titre");
        banc.supprimer("e0");
    });
    let (analyse, rapport) = banc.synchroniser_avec(|| {});
    assert_eq!(analyse.plan.compteurs().conflits, 0, "{:?}", analyse.plan);
    assert!(rapport.refuses.is_empty(), "{:?}", rapport.refuses);
    assert_eq!(banc.tel().items["c"].title, "Autre nom");
    assert!(!banc.tel().items.contains_key("e0"));
    verifier_a_jour(&banc);
}

/// Dossier protégé supprimé ici, une de ses notes modifiée sur le téléphone ; la suppression est
/// gardée. La version du téléphone va dans la corbeille avec son dossier : seule, plus aucun mot de
/// passe ne l'ouvrirait.
#[test]
fn version_ecartee_dont_le_dossier_protege_n_est_plus_ici() {
    let banc = banc_avec_sous_dossier();
    banc.sur_le_telephone(|tel| {
        tel.ops().ouvrir("c", MDP).unwrap();
        tel.reecrire("e0", "écrit sur le téléphone");
    });
    banc.supprimer("c");
    let avant = banc.ops().lister_corbeille().unwrap().len();
    let (analyse, _) = banc.synchroniser_avec(|| {});
    banc.trancher(&analyse, "e0", Choix::GarderPc);
    banc.synchroniser_avec(|| {});
    verifier_a_jour(&banc);
    assert_eq!(banc.ids(), ["l"]);

    let corbeille = banc.ops().lister_corbeille().unwrap();
    assert_eq!(corbeille.len(), avant + 1);
    let entree = corbeille.iter().max_by_key(|e| e.supprime_le).unwrap();
    let revenus = banc.ops().restaurer(&entree.id_entree).unwrap();
    assert_eq!(revenus.len(), 2, "le dossier et la note");
    let dossier = revenus.iter().find(|id| banc.local(id).est_dossier()).unwrap();
    let note = revenus.iter().find(|id| banc.local(id).est_note()).unwrap();
    banc.ops().ouvrir(dossier, MDP).unwrap();
    let blocs = banc.trousseau.blocs_de(&banc.local(note)).unwrap();
    assert_eq!(blocs[0].text, "écrit sur le téléphone");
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

/// Mot de passe changé sur le téléphone entre l'analyse et l'envoi, puis dossier refermé : la note ajoutée
/// ici, chiffrée avec l'ancien, n'y entre pas. Le téléphone ne pourrait pas s'en apercevoir seul, et plus
/// aucun mot de passe ne l'ouvrirait.
#[test]
fn mot_de_passe_change_la_bas_pendant_l_envoi_d_une_note() {
    let banc = banc_avec_sous_dossier();
    let ajoutee = banc.creer("c", "Ajoutée", "ajoutée ici");
    banc.poser(vec![note("l", "libre, modifiée")]);
    let changer = || banc.sur_le_telephone(|t| changer(t, "c", MDP, NOUVEAU_MDP));
    let (_, rapport) = banc.synchroniser_avec(changer);
    assert_eq!(tout_lisible(banc.tel().items.values(), NOUVEAU_MDP), 6);
    assert!(rapport.refuses.contains_key(&ajoutee) && !rapport.refuses.contains_key("c"));
    assert_eq!(textes(&banc.tel().items["l"]), ["libre, modifiée"]);

    banc.ops().retirer_protection("c").unwrap();
    banc.sur_le_telephone(|t| {
        t.ouvrir_coffre(NOUVEAU_MDP);
        retirer(t, "c");
    });
    for _ in 0..2 {
        banc.synchroniser();
    }
    verifier_a_jour(&banc);
    assert_eq!(textes(&banc.tel().items[&ajoutee]), ["ajoutée ici"]);
}

/// Le même changement, juste après la dernière lecture : le téléphone le voit au dossier témoin joint à la
/// note, et la refuse. Le témoin lui-même n'est jamais écrit.
#[test]
fn dossier_temoin_refuse_la_note_a_l_ancien_mot_de_passe() {
    let banc = banc_avec_sous_dossier();
    banc.tel().a_jour = true;
    let ajoutee = banc.creer("c", "Ajoutée", "ajoutée ici");
    let mut envoi = Envoi::default();
    envoi.ecrire.push((banc.local(&ajoutee), None));
    banc.sur_le_telephone(|t| changer(t, "c", MDP, NOUVEAU_MDP));
    let avant = banc.tel().items.clone();
    envoi
        .temoins
        .push((banc.local("c"), Some(empreinte(&avant["c"]))));
    let retour = DistantTelephone::new(&banc.client).appliquer(&envoi).unwrap();
    assert_eq!(retour.refuses.keys().collect::<Vec<_>>(), [&ajoutee]);
    assert_eq!(banc.tel().items, avant);
}

/// Dossier rangé dans un dossier protégé d'un côté, renommé de l'autre, et sa note changée des deux :
/// garder chacun son côté est impossible. Le message dit par quoi commencer, et le suivre suffit.
#[test]
fn dossier_range_dans_un_dossier_protege_d_un_seul_cote() {
    for range_ici in [false, true] {
        let banc = Banc::nouveau();
        let dedans = Item {
            parent_id: Some("d".into()),
            ..note("n", "secret")
        };
        banc.poser(vec![
            dossier_invente("d"),
            dedans,
            dossier_invente("c"),
            note("l", "libre"),
        ]);
        banc.ops().proteger("c", MDP, false).unwrap();
        banc.synchroniser();
        let ranger = |b: &Banc, texte| {
            b.ouvrir_coffre(MDP);
            deplacer(b, "d", Some("c"));
            b.reecrire("n", texte);
        };
        let renommer = |b: &Banc, texte| {
            b.renommer("d", "Renommé");
            b.reecrire("n", texte);
        };
        if range_ici {
            ranger(&banc, "écrite ici");
            banc.sur_le_telephone(|t| renommer(t, "écrite là-bas"));
        } else {
            renommer(&banc, "écrite ici");
            banc.sur_le_telephone(|t| ranger(t, "écrite là-bas"));
        }
        banc.ouvrir_coffre(MDP);
        let analyse = banc.analyser();
        let refus = |id, choix| {
            let mut distant = DistantTelephone::new(&banc.client);
            let (magasin, trousseau) = (&banc.magasin, &banc.trousseau);
            let rapport = resoudre_conflit(magasin, trousseau, &analyse, id, choix, &mut distant, 1);
            rapport.unwrap().refuses[id].clone()
        };
        if range_ici {
            for (id, choix) in [
                ("d", Choix::GarderPc),
                ("d", Choix::GarderDistant),
                ("n", Choix::GarderPc),
            ] {
                assert!(refus(id, choix).contains("sortez-le de ce dossier protégé"));
            }
            deplacer(&banc, "d", None);
        } else {
            assert!(refus("d", Choix::GarderPc).contains("gardez d'abord, pour ce dossier"));
            assert!(refus("n", Choix::GarderDistant).contains("gardez d'abord, pour ce dossier"));
            banc.trancher(&analyse, "d", Choix::GarderDistant);
        }
        let analyse = banc.synchroniser().0;
        for (id, decision) in &analyse.plan.decisions {
            if matches!(decision.action, Action::Conflit(_)) {
                banc.trancher(&analyse, id, Choix::GarderPc);
            }
        }
        banc.synchroniser();
        verifier_a_jour(&banc);
        let base = banc.magasin.lire().unwrap();
        let n = base.iter().find(|i| i.id == "n").unwrap();
        assert_eq!(banc.trousseau.blocs_de(n).unwrap()[0].text, "écrite ici");
    }
}

/// Le téléphone, et ce que l'utilisateur fait ici pendant qu'une image arrive.
struct PendantUneImage<'a, F: FnMut()>(DistantTelephone<'a>, F);

impl<F: FnMut()> Distant for PendantUneImage<'_, F> {
    fn etat(&mut self) -> Resultat<EtatDistant> {
        self.0.etat()
    }
    fn lire(&mut self, ids: &[String]) -> Resultat<Vec<Item>> {
        self.0.lire(ids)
    }
    fn lire_image(&mut self, id: &str) -> Resultat<Option<String>> {
        (self.1)();
        self.0.lire_image(id)
    }
    fn appliquer(&mut self, envoi: &Envoi) -> Resultat<Retour> {
        self.0.appliquer(envoi)
    }
}

/// Mot de passe changé ici pendant qu'une photo arrive : rien n'est écrit, et ce n'est pas une erreur ;
/// la synchronisation suivante fait tout.
#[test]
fn mot_de_passe_change_ici_pendant_la_reception_d_une_image() {
    let banc = banc_avec_sous_dossier();
    let photo = Item {
        image_ids: vec!["img-1".into()],
        ..note("photo", "avec une photo")
    };
    banc.tel()
        .images
        .insert("img-1".into(), "Q2hpZmZyZURlTCdpbWFnZUludmVudGVl".into());
    banc.tel().items.insert("photo".into(), photo);
    let analyse = analyser(
        &banc.magasin,
        &banc.source,
        &mut DistantTelephone::new(&banc.client),
    )
    .unwrap();
    let mut fois = 0;
    let changer = || {
        fois += 1;
        if fois == 1 {
            banc.ops().changer_mot_de_passe("c", MDP, NOUVEAU_MDP).unwrap();
        }
    };
    let mut distant = PendantUneImage(DistantTelephone::new(&banc.client), changer);
    let acceptes = BTreeSet::from(["photo".to_owned()]);
    let (magasin, trousseau) = (&banc.magasin, &banc.trousseau);
    let rapport = appliquer(magasin, trousseau, &analyse, &acceptes, true, &mut distant, 1).unwrap();
    assert!(rapport.modifies_depuis_analyse.contains("c") && rapport.appliques.is_empty());
    assert!(!banc.ids().contains(&"photo".to_owned()));
    assert!(banc.synchroniser().1.refuses.is_empty());
    verifier_a_jour(&banc);
    assert_eq!(tout_lisible(banc.magasin.lire().unwrap().iter(), NOUVEAU_MDP), 6);
}

/// Mot de passe mis sur le téléphone, et note créée ici dans ce dossier pendant qu'une photo arrive : il
/// n'est pas ouvert ici, elle ne peut pas y être chiffrée. Rien n'est écrit, et ce n'est pas une erreur ;
/// la synchronisation suivante dit quoi faire.
#[test]
fn note_creee_ici_dans_un_dossier_qui_arrive_protege() {
    let banc = Banc::nouveau();
    let dedans = Item {
        parent_id: Some("c".into()),
        ..note("n", "secret")
    };
    banc.poser(vec![dossier_invente("c"), dedans, note("l", "libre")]);
    banc.synchroniser();
    let photo = Item {
        image_ids: vec!["img-1".into()],
        ..note("l", "libre, avec une photo")
    };
    banc.tel()
        .images
        .insert("img-1".into(), "Q2hpZmZyZURlTCdpbWFnZUludmVudGVl".into());
    banc.sur_le_telephone(|t| {
        t.ops().proteger("c", MDP, false).unwrap();
        t.poser(vec![photo]);
    });
    banc.trousseau.tout_fermer();
    let mut creee = String::new();
    let analyse = banc.analyser();
    let acceptes: BTreeSet<String> = ["c", "n", "l"].map(str::to_owned).into();
    let rapport = {
        let creer = || creee = banc.creer("c", "Créée", "créée ici");
        let mut distant = PendantUneImage(DistantTelephone::new(&banc.client), creer);
        let (magasin, trousseau) = (&banc.magasin, &banc.trousseau);
        appliquer(magasin, trousseau, &analyse, &acceptes, true, &mut distant, 1).unwrap()
    };
    assert!(rapport.modifies_depuis_analyse.contains(&creee) && rapport.appliques.is_empty());

    let refuses = banc.synchroniser().1.refuses;
    assert!(
        refuses["c"].contains("Retirez son mot de passe partout"),
        "{refuses:?}"
    );
    assert_eq!(textes(&banc.local("l")), ["libre, avec une photo"]);
    banc.sur_le_telephone(|t| {
        t.ouvrir_coffre(MDP);
        retirer(t, "c");
    });
    banc.synchroniser();
    verifier_a_jour(&banc);
    assert_eq!(textes(&banc.tel().items[&creee]), ["créée ici"]);
}

/// Note rangée dans un dossier sur le téléphone, dossier supprimé ici avant ou pendant la réception : elle ne
/// va pas dans un dossier qui n'est plus là, où personne ne la verrait. Elle attend où elle est.
#[test]
fn note_rangee_la_bas_dans_un_dossier_supprime_ici_entre_temps() {
    for pendant in [false, true] {
        let banc = Banc::nouveau();
        banc.poser(vec![dossier_invente("d"), note("n", "à la racine")]);
        banc.synchroniser();
        banc.tel()
            .images
            .insert("img-1".into(), "Q2hpZmZyZURlTCdpbWFnZUludmVudGVl".into());
        let sous_dossier = Item {
            parent_id: Some("d".into()),
            ..dossier_invente("s")
        };
        let rangee = Item {
            parent_id: Some("s".into()),
            image_ids: vec!["img-1".into()],
            ..note("n", "rangée, avec une photo")
        };
        banc.sur_le_telephone(|t| t.poser(vec![sous_dossier, rangee]));
        let analyse = banc.analyser();
        let acceptes: BTreeSet<String> = ["s", "n"].map(str::to_owned).into();
        let mut present = true;
        let mut supprimer = || {
            if std::mem::take(&mut present) {
                let operations = Operations::new(&banc.magasin, &banc.trousseau);
                operations.supprimer("d", Origine::Application).unwrap();
            }
        };
        if !pendant {
            supprimer();
        }
        let mut distant = PendantUneImage(DistantTelephone::new(&banc.client), supprimer);
        let (magasin, trousseau) = (&banc.magasin, &banc.trousseau);
        appliquer(magasin, trousseau, &analyse, &acceptes, true, &mut distant, 1).unwrap();
        let base = banc.magasin.lire().unwrap();
        assert_eq!(base.len(), 1, "pendant {pendant} : {base:?}");
        assert_eq!(textes(&banc.local("n")), ["à la racine"]);

        banc.synchroniser();
        assert_eq!(textes(&banc.local("n")), ["rangée, avec une photo"]);
        let base = banc.magasin.lire().unwrap();
        for item in base.iter() {
            let parent = item.parent_id.as_ref();
            assert!(parent.is_none_or(|p| base.iter().any(|i| &i.id == p)), "{base:?}");
        }
    }
}

/// Dossier protégé supprimé sur le téléphone, note ajoutée dedans ici : il attend en entier, le message
/// nomme ce dossier, et le suivre suffit.
#[test]
fn note_ajoutee_dans_un_dossier_protege_supprime_la_bas() {
    let banc = banc_avec_sous_dossier();
    let avant = banc.ids().len();
    let nouveau = banc.ops().creer_dossier(Some("c"), "Nouveau", 0).unwrap();
    let ajoutee = banc.creer(&nouveau, "Ajoutée", "ajoutée ici");
    banc.sur_le_telephone(|t| t.supprimer("c"));
    for _ in 0..2 {
        let refuses = banc.synchroniser().1.refuses;
        assert_eq!(refuses.keys().collect::<Vec<_>>(), ["c"], "{refuses:?}");
        assert_eq!(banc.ids().len(), avant + 2);
    }
    banc.ops().retirer_protection("c").unwrap();
    assert!(banc.synchroniser().1.refuses.is_empty());
    assert!(banc.ids().contains(&ajoutee) && banc.tel().items.contains_key(&ajoutee));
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
        for _ in 0..longues_suites::reglage("NOTE36_FILS", 6) {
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

/// Dossier protégé ici, pas encore sur le téléphone, qui vient d'y ranger une note en conflit : son
/// refus, écrit pour un développeur, ne se montre pas tel quel.
#[test]
fn refus_de_la_regle_des_dossiers_dit_en_clair() {
    let banc = Banc::nouveau();
    banc.poser(vec![dossier_invente("c"), note("n", "départ")]);
    banc.synchroniser();
    banc.ops().proteger("c", MDP, false).unwrap();
    banc.poser(vec![note("n", "changée ici")]);
    banc.tel().items.insert(
        "n".into(),
        Item {
            parent_id: Some("c".into()),
            ..note("n", "rangée au téléphone")
        },
    );
    let (analyse, _) = banc.essayer().expect("rien ne bloque la synchro");
    let (magasin, trousseau) = (&banc.magasin, &banc.trousseau);
    let mut distant = DistantTelephone::new(&banc.client);
    let choix = Choix::GarderDistant;
    let rapport = resoudre_conflit(magasin, trousseau, &analyse, "n", choix, &mut distant, 2_000).unwrap();
    let refus = &rapport.refuses["n"];
    assert!(refus.contains("synchronisez à nouveau"), "{refus}");
    assert!(
        !refus.contains("Opération refusée") && !refus.contains("(n)"),
        "{refus}"
    );
}

/// Dossier protégé renommé des deux côtés, et une de ses notes changée des deux côtés : les deux choix
/// partent d'une seule comparaison, le dossier d'abord. Son nom changé par ce PC ne refuse pas la note.
#[test]
fn choix_sur_un_dossier_protege_puis_sur_sa_note() {
    let banc = banc_avec_coffre();
    banc.renommer("c", "Ici");
    banc.ouvrir_coffre(MDP);
    banc.reecrire("e1", "secret 1, ici");
    banc.sur_le_telephone(|t| {
        t.renommer("c", "Là-bas");
        t.ouvrir_coffre(MDP);
        t.reecrire("e1", "secret 1, là-bas");
    });
    let analyse = banc.analyser();
    banc.trancher(&analyse, "c", Choix::GarderPc);
    banc.trancher(&analyse, "e1", Choix::GarderPc);
    assert_eq!(banc.tel().items["c"].title, "Ici");
    verifier_a_jour(&banc);
}

/// Mot de passe mis puis retiré sur le téléphone, le PC l'ayant reçu entre les deux par une synchro
/// coupée avant la fin. Le téléphone est revenu à la version du dernier accord noté : pris pour
/// inchangé, il recevait de nouveau le mot de passe.
#[test]
fn mot_de_passe_retire_sur_le_telephone_apres_une_synchro_coupee() {
    let banc = Banc::nouveau();
    let secret = Item {
        parent_id: Some("c".into()),
        ..note("n", "secret")
    };
    banc.poser(vec![dossier_invente("c"), secret]);
    banc.synchroniser();
    banc.sur_le_telephone(|t| t.ops().proteger("c", MDP, false).unwrap());
    banc.poser(vec![note("x", "à envoyer")]);
    let faits = banc.tel().appliques;
    banc.tel().coupe_apres = Some(faits);
    assert!(banc.essayer().is_err());
    assert!(banc.local("c").lock.is_some(), "reçu avant la coupure");
    banc.sur_le_telephone(|t| {
        t.ouvrir_coffre(MDP);
        retirer(t, "c");
    });

    assert!(banc.synchroniser().1.refuses.is_empty());
    assert!(banc.local("c").lock.is_none() && banc.tel().items["c"].lock.is_none());
    assert_eq!(textes(&banc.local("n")), ["secret"]);
    verifier_a_jour(&banc);
}

/// Ce qui est arrivé avant la coupure compte comme après une synchro finie, quoi que chaque côté en
/// fasse ensuite : mêmes copies, mêmes questions, même version commune pour comparer, mêmes photos.
#[test]
fn recu_avant_la_coupure_comme_apres_une_synchro_finie() {
    let la_bas = ["rien", "reecrite", "supprimee", "remise"];
    let ici = ["rien", "reecrite", "supprimee"];
    let ids = || (la_bas.iter()).flat_map(|t| ici.iter().map(move |p| (format!("{t}-{p}"), *t, *p)));
    let version = |id: &str, texte: &str, date: i64, photo: bool| Item {
        updated_at: date,
        image_ids: (photo.then(|| format!("img-{id}"))).into_iter().collect(),
        ..note(id, texte)
    };
    let issue = |coupee: bool| {
        let banc = Banc::nouveau();
        banc.poser(ids().map(|(id, ..)| version(&id, "un", 1, false)).collect());
        banc.synchroniser();
        for (id, ..) in ids() {
            let mut tel = banc.tel();
            tel.items.insert(id.clone(), version(&id, "deux", 2, true));
            tel.images.insert(format!("img-{id}"), "A".repeat(20));
        }
        banc.poser(vec![note("x", "à envoyer")]);
        let faits = banc.tel().appliques;
        banc.tel().coupe_apres = coupee.then_some(faits);
        assert_eq!(banc.essayer().is_err(), coupee);
        for (id, la_bas, ici) in ids() {
            match la_bas {
                "reecrite" => drop(
                    banc.tel()
                        .items
                        .insert(id.clone(), version(&id, "là-bas", 3, true)),
                ),
                "supprimee" => drop(banc.tel().items.remove(&id)),
                "remise" => drop(banc.tel().items.insert(id.clone(), version(&id, "un", 1, false))),
                _ => {}
            }
            match ici {
                "reecrite" => banc.poser(vec![version(&id, "ici", 4, true)]),
                "supprimee" => banc.supprimer(&id),
                _ => {}
            }
        }
        let (analyse, rapport) = banc.essayer().unwrap();
        assert!(rapport.refuses.is_empty() && rapport.registre_mis_a_jour);
        let actions: BTreeMap<String, Action> = (ids().map(|(id, ..)| id))
            .map(|id| (id.clone(), analyse.plan.action(&id)))
            .collect();
        let accords = lire_registre(&banc.magasin, &banc.source).unwrap().elements;
        let accords: BTreeMap<String, String> =
            accords.into_iter().map(|(id, a)| (id, a.empreinte)).collect();
        let bases: BTreeSet<String> = accords.keys().cloned().collect();
        let bases = crate::registre::lire_bases(&banc.magasin, &banc.source, &bases).unwrap();
        let notes = carte(&banc.magasin.lire().unwrap());
        let racine = banc.magasin.emplacement().racine().to_path_buf();
        let photos = note36_core::images::presentes(&racine).unwrap();
        let tel = banc.tel();
        (
            actions,
            accords,
            bases,
            notes,
            photos,
            tel.items.clone(),
            tel.images.clone(),
        )
    };
    let coupee = issue(true);
    assert_eq!(coupee, issue(false));
    let action = |id: &str| coupee.0[id];
    let conflit = |id: &str| matches!(action(id), Action::Conflit(_));
    assert_eq!(action("reecrite-rien"), Action::CopierVersLocal);
    assert_eq!(action("remise-rien"), Action::CopierVersLocal);
    assert!(conflit("reecrite-reecrite") && conflit("remise-reecrite") && conflit("supprimee-reecrite"));
    assert_eq!(textes(&coupee.2["reecrite-reecrite"]), ["deux"]);
}
