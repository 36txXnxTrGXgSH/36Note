//! Notes et dossiers créés des deux côtés avec le même nom (D-066) : jamais copiés en double, un
//! choix quand leur contenu diffère, et rien de perdu quel que soit ce choix.

use std::collections::BTreeSet;

use note36_core::corbeille::Corbeille;
use note36_core::fusion::ChoixPoint;
use note36_core::modele::{BlockType, ImageRef};

use super::coffres::{banc_avec_sous_dossier, verifier_a_jour};
use super::*;
use crate::decision::TypeConflit;
use crate::synchro::{analyser, versions_du_conflit};

fn titree(id: &str, titre: &str, texte: &str, parent: Option<&str>) -> Item {
    let mut item = note(id, texte);
    item.title = titre.into();
    item.parent_id = parent.map(Into::into);
    item.blocks[0].id = format!("bloc-{id}");
    item
}

fn dossier(id: &str, titre: &str, parent: Option<&str>) -> Item {
    Item {
        genre: ItemType::Folder,
        blocks: Vec::new(),
        ..titree(id, titre, "", parent)
    }
}

impl Banc {
    fn sur_le_tel(&self, items: Vec<Item>) {
        let mut tel = self.tel();
        tel.items.extend(items.into_iter().map(|i| (i.id.clone(), i)));
    }

    pub(super) fn analyser(&self) -> Analyse {
        analyser(
            &self.magasin,
            &self.source,
            &mut DistantTelephone::new(&self.client),
        )
        .unwrap()
    }

    /// Textes des versions mises de côté dans la corbeille.
    fn ecartees(&self) -> Vec<String> {
        let corbeille = self.magasin.lire_fichier::<Corbeille>().unwrap().valeur;
        let mut textes: Vec<String> = (corbeille.entrees.iter().flat_map(|e| &e.items))
            .flat_map(textes)
            .collect();
        textes.sort();
        textes
    }

    /// `titre : textes` de chaque note du téléphone, triées.
    fn notes_du_tel(&self) -> Vec<String> {
        let mut lignes: Vec<String> = (self.tel().items.values().filter(|i| i.est_note()))
            .map(|i| format!("{} : {}", i.title, textes(i).join("|")))
            .collect();
        lignes.sort();
        lignes
    }
}

fn courses() -> Banc {
    let banc = Banc::nouveau();
    banc.poser(vec![titree("pc", "Courses", "pain\nlait", None)]);
    banc.sur_le_tel(vec![titree("tel", "courses ", "pain\nœufs", None)]);
    banc
}

/// La fusion que la fenêtre propose, passages différents gardés des deux côtés.
fn les_deux_versions(banc: &Banc, analyse: &Analyse, id: &str) -> Choix {
    let Action::Conflit(conflit) = analyse.plan.action(id) else {
        panic!("{id} n'est pas un conflit")
    };
    let ici = analyse.vue_locale(banc.magasin.lire().unwrap().to_vec());
    let pc = ici.iter().find(|i| i.id == id).unwrap();
    let versions = versions_du_conflit(&banc.trousseau, conflit, None, pc, &analyse.distants[id]).unwrap();
    let points = versions.fusionner(&[]).points_bloquants.len();
    let fusion = versions.fusionner(&vec![ChoixPoint::LesDeux; points]);
    Choix::Fusion {
        titre: fusion.titre,
        blocs: fusion.blocs,
    }
}

#[test]
fn deux_notes_du_meme_nom_font_un_conflit_et_aucune_copie() {
    let banc = courses();
    let analyse = banc.analyser();
    let conflit = Action::Conflit(TypeConflit::CreeDesDeuxCotesDifferent);
    assert_eq!(analyse.plan.action("tel"), conflit);
    assert!(matches!(analyse.plan.action("tel"), Action::Conflit(_)));
    let c = analyse.plan.compteurs();
    assert_eq!((c.conflits, c.vers_pc, c.vers_source), (1, 0, 0));
    // « Plus tard » : l'analyse n'écrit rien.
    assert_eq!(banc.ids(), ["pc"]);

    // Synchronisation automatique, plusieurs fois : la question attend, rien n'est copié.
    for _ in 0..3 {
        let (analyse, rapport) = banc.synchroniser();
        assert_eq!(analyse.plan.compteurs().conflits, 1);
        assert!(rapport.refuses.is_empty() && rapport.modifies_depuis_analyse.is_empty());
        assert_eq!(textes(&banc.local("tel")), ["pain\nlait"]);
        assert_eq!(banc.notes_du_tel(), ["courses  : pain\nœufs"]);
    }
}

#[test]
fn les_quatre_choix() {
    let resultat = |choix: fn(&Banc, &Analyse) -> Choix| {
        let banc = courses();
        let analyse = banc.analyser();
        banc.trancher(&analyse, "tel", choix(&banc, &analyse));
        verifier_a_jour(&banc);
        (banc.notes_du_tel(), banc.ecartees())
    };
    let ligne = |l: &[&str]| l.iter().map(|t| (*t).to_owned()).collect::<Vec<_>>();
    assert_eq!(
        resultat(|_, _| Choix::GarderPc),
        (ligne(&["Courses : pain\nlait"]), ligne(&["pain\nœufs"]))
    );
    assert_eq!(
        resultat(|_, _| Choix::GarderDistant),
        (ligne(&["courses  : pain\nœufs"]), ligne(&["pain\nlait"]))
    );
    assert_eq!(
        resultat(|_, _| Choix::GarderLesDeux),
        (
            ligne(&["Courses (PC) : pain\nlait", "courses  : pain\nœufs"]),
            vec![]
        )
    );
    assert_eq!(
        resultat(|banc, analyse| les_deux_versions(banc, analyse, "tel")),
        (ligne(&["courses  / Courses : pain\nœufs\nlait"]), vec![])
    );
}

#[test]
fn dossiers_du_meme_nom_et_notes_identiques_n_en_font_qu_un() {
    let banc = Banc::nouveau();
    banc.poser(vec![
        dossier("pc-d", "Voyage", None),
        titree("pc-i", "Valise", "identique", Some("pc-d")),
        titree("pc-s", "Seule ici", "a", Some("pc-d")),
        titree("pc-c", "Budget", "100", Some("pc-d")),
    ]);
    banc.sur_le_tel(vec![
        dossier("tel-d", "voyage", None),
        titree("tel-i", "Valise", "identique", Some("tel-d")),
        titree("tel-s", "Seule là-bas", "b", Some("tel-d")),
        titree("tel-c", "Budget", "200", Some("tel-d")),
    ]);
    let analyse = banc.analyser();
    assert_eq!(analyse.reunis_d_office(), 2);
    let c = analyse.plan.compteurs();
    assert_eq!((c.conflits, c.vers_pc, c.vers_source), (1, 1, 1));
    let (analyse, rapport) = banc.synchroniser_avec(|| {});
    assert!(
        rapport.refuses.is_empty() && rapport.registre_mis_a_jour,
        "{rapport:?}"
    );
    assert_eq!(banc.ids(), ["pc-s", "tel-c", "tel-d", "tel-i", "tel-s"]);
    assert_eq!(banc.local("pc-s").parent_id.as_deref(), Some("tel-d"));
    assert_eq!(banc.tel().items["pc-s"].parent_id.as_deref(), Some("tel-d"));
    banc.trancher(&analyse, "tel-c", Choix::GarderLesDeux);
    verifier_a_jour(&banc);
    assert_eq!(banc.tel().items.len(), 6);
}

/// La version du téléphone écartée emporte ses images dans la corbeille du PC, et en revient.
#[test]
fn version_du_telephone_ecartee_avec_son_image() {
    let banc = courses();
    {
        let mut tel = banc.tel();
        let item = tel.items.get_mut("tel").unwrap();
        item.image_ids = vec!["photo".into()];
        item.blocks.push(Block {
            id: "image".into(),
            genre: BlockType::Image,
            image: Some(ImageRef::nouvelle("photo", "cle")),
            ..Block::default()
        });
        tel.images.insert("photo".into(), "UGhvdG8=".into());
    }
    banc.trancher(&banc.analyser(), "tel", Choix::GarderPc);
    verifier_a_jour(&banc);
    let racine = banc.magasin.emplacement().racine().to_path_buf();
    let image = || note36_core::images::lire_chiffre(&racine, "photo").unwrap();
    assert_eq!(image().as_deref(), Some("UGhvdG8="));
    let ops = Operations::new(&banc.magasin, &banc.trousseau);
    let entree = ops.lister_corbeille().unwrap().remove(0);
    let revenue = ops.restaurer(&entree.id_entree).unwrap().remove(0);
    assert_eq!(banc.local(&revenue).blocks[0].text, "pain\nœufs");
    assert!(image().is_some());
    banc.synchroniser();
    verifier_a_jour(&banc);
}

/// Changé sur ce PC pendant la revue : rien n'est écrasé, la question revient.
/// Deux notes du même nom dans un dossier protégé commun : ouvert, elles se comparent et se
/// fusionnent ; fermé, rien ne se lit, et les trois autres choix marchent sans mot de passe.
#[test]
fn dans_un_dossier_protege() {
    let doubles = |texte_tel: &str| {
        let banc = banc_avec_sous_dossier();
        let ici = banc.creer("c", "Codes", "alarme 12\nportail 34");
        let cle = banc.trousseau.cle_de("c").unwrap();
        let mut la_bas = banc.local(&ici);
        la_bas.id = "tel".into();
        la_bas.encrypted = Some(encoder_blocs(&cle, &note("x", texte_tel).blocks).unwrap());
        la_bas.updated_at += 5;
        banc.sur_le_tel(vec![la_bas]);
        (banc, ici)
    };
    let lire = |banc: &Banc, id: &str| banc.trousseau.blocs_de(&banc.local(id)).unwrap()[0].text.clone();

    let (banc, _) = doubles("alarme 12\nportail 56");
    let analyse = banc.analyser();
    let fusion = les_deux_versions(&banc, &analyse, "tel");
    banc.trancher(&analyse, "tel", fusion);
    verifier_a_jour(&banc);
    assert_eq!(lire(&banc, "tel"), "alarme 12\nportail 56\nportail 34");
    assert!(banc.local("tel").blocks.is_empty(), "contenu protégé en clair");

    for (choix, attendus) in [
        (Choix::GarderPc, vec!["alarme 12\nportail 34"]),
        (Choix::GarderDistant, vec!["alarme 12\nportail 56"]),
        (
            Choix::GarderLesDeux,
            vec!["alarme 12\nportail 34", "alarme 12\nportail 56"],
        ),
    ] {
        let (banc, ici) = doubles("alarme 12\nportail 56");
        banc.trousseau.fermer("c");
        let analyse = banc.analyser();
        assert!(matches!(analyse.plan.action("tel"), Action::Conflit(_)));
        banc.trancher(&analyse, "tel", choix);
        verifier_a_jour(&banc);
        assert!(
            banc.magasin.lire().unwrap().iter().all(|i| i.id != ici),
            "l'ancien identifiant est resté"
        );
        banc.trousseau
            .deverrouiller(&banc.local("c"), MDP.to_owned().into())
            .unwrap();
        let items = banc.magasin.lire().unwrap();
        let mut restent: Vec<String> = (items.iter().filter(|i| i.title.starts_with("Codes")))
            .map(|i| lire(&banc, &i.id))
            .collect();
        restent.sort();
        assert_eq!(restent, attendus);
    }
}

#[test]
fn changements_pendant_la_revue() {
    // La note du PC.
    let banc = courses();
    let (analyse, rapport) =
        banc.synchroniser_avec(|| banc.modifier("pc", |i| i.blocks[0].text = "pain\nbeurre".into()));
    assert_eq!(
        rapport.modifies_depuis_analyse,
        BTreeSet::from(["tel".to_owned()])
    );
    let mut distant = DistantTelephone::new(&banc.client);
    let (magasin, trousseau) = (&banc.magasin, &banc.trousseau);
    let choix = Choix::GarderDistant;
    let rapport = resoudre_conflit(magasin, trousseau, &analyse, "tel", choix, &mut distant, 1).unwrap();
    assert!(rapport.modifies_depuis_analyse.contains("tel") && !rapport.registre_mis_a_jour);
    assert_eq!(textes(&banc.local("pc")), ["pain\nbeurre"]);
    assert!(matches!(banc.analyser().plan.action("tel"), Action::Conflit(_)));

    // Son dossier : tout attend une nouvelle analyse, rien n'arrive dans un dossier absent.
    let banc = Banc::nouveau();
    banc.poser(vec![dossier("pc-d", "Voyage", None)]);
    banc.sur_le_tel(vec![
        dossier("tel-d", "Voyage", None),
        titree("tel-n", "Valise", "x", Some("tel-d")),
    ]);
    let (_, rapport) = banc.synchroniser_avec(|| banc.modifier("pc-d", |i| i.title = "Vacances".into()));
    assert!(rapport.modifies_depuis_analyse.contains("tel-d"));
    assert!(!rapport.registre_mis_a_jour);
    assert_eq!(banc.ids(), ["pc-d"]);
    let (_, rapport) = banc.synchroniser();
    assert!(rapport.refuses.is_empty());
    verifier_a_jour(&banc);
    assert_eq!(banc.ids(), ["pc-d", "tel-d", "tel-n"]);
}

/// Changée sur le téléphone pendant la revue : il refuse, sa nouvelle version n'est pas perdue.
#[test]
fn note_du_telephone_changee_pendant_la_revue() {
    let banc = courses();
    let analyse = banc.analyser();
    banc.tel().modifier_avant_appliquer = Some(titree("tel", "courses", "tout nouveau", None));
    let mut distant = DistantTelephone::new(&banc.client);
    let (magasin, trousseau) = (&banc.magasin, &banc.trousseau);
    let choix = Choix::GarderPc;
    let rapport = resoudre_conflit(magasin, trousseau, &analyse, "tel", choix, &mut distant, 1).unwrap();
    assert!(rapport.refuses.contains_key("tel"));
    assert_eq!(textes(&banc.local("tel")), ["pain\nlait"]);
    assert_eq!(banc.notes_du_tel(), ["courses : tout nouveau"]);
    let analyse = banc.analyser();
    assert!(matches!(analyse.plan.action("tel"), Action::Conflit(_)));
    banc.trancher(&analyse, "tel", Choix::GarderLesDeux);
    verifier_a_jour(&banc);
}

/// Un élément que l'autre côté a déjà connu n'est jamais pris pour un double.
#[test]
fn notes_deja_synchronisees_ou_supprimees() {
    let banc = Banc::nouveau();
    banc.poser(vec![titree("a", "Idée", "une", None)]);
    banc.synchroniser();
    // Une seconde du même nom sur le téléphone : l'utilisateur l'a voulue.
    banc.sur_le_tel(vec![titree("b", "Idée", "deux", None)]);
    let (analyse, _) = banc.synchroniser();
    assert!(analyse.reunions.is_empty());
    assert_eq!(banc.ids(), ["a", "b"]);
    // Supprimée ici, modifiée là-bas, et une nouvelle du même nom ici : la suppression se tranche.
    let ops = Operations::new(&banc.magasin, &banc.trousseau);
    ops.supprimer("a", Origine::Application).unwrap();
    banc.poser(vec![titree("c", "Idée", "trois", None)]);
    banc.sur_le_tel(vec![titree("a", "Idée", "une, changée", None)]);
    let analyse = banc.analyser();
    assert!(analyse.reunions.is_empty());
    let conflit = Action::Conflit(TypeConflit::SupprimeIciModifieLaBas);
    assert_eq!(analyse.plan.action("a"), conflit);
}

/// Arbres au hasard, mêmes noms des deux côtés, choix au hasard : les deux côtés finissent
/// identiques, et chaque texte est encore dans une note ou dans la corbeille.
#[test]
fn au_hasard_rien_n_est_perdu() {
    let mut graine = 2_026_u32;
    let mut tirer = |n: u32| {
        graine = graine.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (graine >> 16) % n
    };
    let (mut doubles, mut reunis) = (0, 0);
    for tour in 0..60 {
        let banc = Banc::nouveau();
        let mut attendus: BTreeSet<String> = BTreeSet::new();
        let mut arbre = |cote: &str| -> Vec<Item> {
            let mut items: Vec<Item> = Vec::new();
            for n in 0..2 + tirer(9) {
                let id = format!("{cote}-{n}");
                let dossiers: Vec<String> = (items.iter().filter(|i| i.est_dossier()))
                    .map(|i| i.id.clone())
                    .collect();
                let parent = match tirer(dossiers.len() as u32 + 1) as usize {
                    0 => None,
                    n => Some(dossiers[n - 1].clone()),
                };
                let titre = ["Alpha", "alpha ", "Bêta", "", "Nouvelle note"][tirer(5) as usize];
                if tirer(3) == 0 {
                    items.push(dossier(&id, titre, parent.as_deref()));
                    continue;
                }
                let texte = match tirer(3) {
                    0 => "texte commun".to_owned(),
                    1 => format!("ligne commune\npropre à {id}"),
                    _ => format!("rien qu'à {id}"),
                };
                attendus.extend(texte.split('\n').map(str::to_owned));
                items.push(titree(&id, titre, &texte, parent.as_deref()));
            }
            items
        };
        let (ici, la_bas) = (arbre("pc"), arbre("tel"));
        banc.poser(ici);
        banc.sur_le_tel(la_bas);
        let (analyse, rapport) = banc.synchroniser_avec(|| {});
        assert!(rapport.refuses.is_empty(), "tour {tour} : {rapport:?}");
        reunis += analyse.reunis_d_office();
        let conflits: Vec<&String> = (analyse.plan.decisions.iter())
            .filter(|(_, d)| matches!(d.action, Action::Conflit(_)))
            .map(|(id, _)| id)
            .collect();
        for id in conflits {
            doubles += 1;
            let choix = match tirer(4) {
                0 => Choix::GarderPc,
                1 => Choix::GarderDistant,
                2 => Choix::GarderLesDeux,
                _ => les_deux_versions(&banc, &analyse, id),
            };
            banc.trancher(&analyse, id, choix);
        }
        verifier_a_jour(&banc);
        let base = banc.magasin.lire().unwrap();
        let restants: BTreeSet<String> = (base.iter().flat_map(textes))
            .chain(banc.ecartees())
            .flat_map(|t| t.split('\n').map(str::to_owned).collect::<Vec<_>>())
            .collect();
        let perdus: Vec<&String> = attendus.difference(&restants).collect();
        assert!(perdus.is_empty(), "tour {tour} : {perdus:?}");
        // Plus aucun parent absent.
        let ids: BTreeSet<&str> = base.iter().map(|i| i.id.as_str()).collect();
        assert!((base.iter().filter_map(|i| i.parent_id.as_deref())).all(|p| ids.contains(p)));
    }
    assert!(doubles > 20 && reunis > 20, "{doubles} doubles, {reunis} réunis");
}

// ---------------------------------------------------------------- version écartée d'une note protégée

fn corbeille_brute(banc: &Banc) -> String {
    fs::read_to_string(banc.magasin.emplacement().corbeille()).unwrap_or_default()
}

fn dans_le_coffre(banc: &Banc, item: &Item) -> Item {
    let cle = banc.trousseau.cle_de("c").unwrap();
    Item {
        parent_id: Some("c".into()),
        lock_owner_id: Some("c".into()),
        encrypted: Some(encoder_blocs(&cle, &item.blocks).unwrap()),
        blocks: Vec::new(),
        updated_at: item.updated_at + 5,
        ..item.clone()
    }
}

/// D'un côté la note est rangée dans le dossier protégé, de l'autre elle est changée en clair.
fn protegee_contre_en_clair(protegee_ici: bool) -> Banc {
    let banc = banc_avec_sous_dossier();
    let avant = banc.local("l");
    let protegee = dans_le_coffre(&banc, &avant);
    let mut en_clair = avant;
    en_clair.blocks[0].text = "code SECRET".into();
    en_clair.updated_at += 9;
    let (ici, la_bas) = if protegee_ici {
        (protegee, en_clair)
    } else {
        (en_clair, protegee)
    };
    banc.poser(vec![ici]);
    banc.tel().items.insert("l".into(), la_bas);
    banc
}

/// Garder la version protégée : l'autre va dans la corbeille chiffrée comme elle, et en revient.
#[test]
fn version_en_clair_ecartee_chiffree_dans_la_corbeille() {
    for protegee_ici in [false, true] {
        let banc = protegee_contre_en_clair(protegee_ici);
        let choix = if protegee_ici {
            Choix::GarderPc
        } else {
            Choix::GarderDistant
        };
        let analyse = banc.analyser();
        banc.trancher(&analyse, "l", choix);
        let gardee = banc.local("l");
        assert!(gardee.encrypted.is_some() && gardee.blocks.is_empty());
        assert!(
            !corbeille_brute(&banc).contains("SECRET"),
            "protégée ici : {protegee_ici}"
        );

        let ops = Operations::new(&banc.magasin, &banc.trousseau);
        let entree = ops.lister_corbeille().unwrap().remove(0);
        let id = ops.restaurer(&entree.id_entree).unwrap().remove(0);
        let revenue = banc.local(&id);
        assert_eq!(revenue.lock_owner_id.as_deref(), Some("c"));
        assert_eq!(banc.trousseau.blocs_de(&revenue).unwrap()[0].text, "code SECRET");
    }
}

/// Dossier fermé : rien n'est écrit nulle part, le choix attend le mot de passe.
#[test]
fn version_en_clair_non_ecartee_tant_que_le_dossier_est_ferme() {
    let banc = protegee_contre_en_clair(false);
    let cle = banc.trousseau.cle_de("c").unwrap();
    banc.trousseau.tout_fermer();
    let analyse = banc.analyser();
    let avant = banc.local("l");
    let mut distant = DistantTelephone::new(&banc.client);
    let mut trancher = || {
        let choix = Choix::GarderDistant;
        resoudre_conflit(
            &banc.magasin,
            &banc.trousseau,
            &analyse,
            "l",
            choix,
            &mut distant,
            1,
        )
        .unwrap()
    };
    let rapport = trancher();
    let titre = banc.local("c").title;
    assert!(rapport.refuses["l"].starts_with(&format!("« {titre} » est protégé et fermé")));
    assert_eq!(banc.local("l"), avant);
    assert!(!corbeille_brute(&banc).contains("SECRET"));
    banc.trousseau.ouvrir("c", cle);
    assert!(trancher().refuses.is_empty());
    assert!(banc.local("l").encrypted.is_some());
}

/// Mot de passe mis sur le téléphone à une note modifiée ici : ce PC n'a rien à ouvrir, le choix n'attend
/// pas. La version écartée est chiffrée à la première ouverture.
#[test]
fn version_en_clair_ecartee_sans_dossier_a_ouvrir_ici() {
    let banc = banc_avec_sous_dossier();
    banc.sur_le_telephone(|tel| {
        tel.modifier("l", |i| i.updated_at += 9);
        tel.ops().proteger("l", MDP, false).unwrap();
    });
    banc.modifier("l", |i| {
        i.blocks[0].text = "code SECRET".into();
        i.updated_at += 5;
    });
    banc.trancher(&banc.analyser(), "l", Choix::GarderDistant);
    verifier_a_jour(&banc);
    banc.ops().ouvrir("l", MDP).unwrap();
    note36_core::traces::proteger_corbeille(&banc.magasin, &banc.trousseau).unwrap();
    assert!(!corbeille_brute(&banc).contains("SECRET"));
    let entree = banc.ops().lister_corbeille().unwrap().remove(0);
    let id = banc.ops().restaurer(&entree.id_entree).unwrap().remove(0);
    banc.ops().ouvrir(&id, MDP).unwrap();
    let blocs = banc.trousseau.blocs_de(&banc.local(&id)).unwrap();
    assert_eq!(blocs[0].text, "code SECRET");
}

/// Mot de passe d'une note retiré sur le téléphone, puis un autre mis : la clé du premier, encore ouverte
/// ici, ne chiffre pas la version écartée. Rangée avec le nouveau verrou, plus rien ne l'ouvrirait.
#[test]
fn version_ecartee_pas_chiffree_avec_l_ancien_mot_de_passe() {
    const NOUVEAU: &str = "nouveau-invente";
    let banc = banc_avec_sous_dossier();
    banc.ops().proteger("l", MDP, false).unwrap();
    banc.synchroniser();
    banc.ops().ouvrir("l", MDP).unwrap();
    banc.sur_le_telephone(|tel| {
        tel.ops().ouvrir("l", MDP).unwrap();
        tel.ops().retirer_protection("l").unwrap();
    });
    // En tâche de fond : elle n'a pas les clés ouvertes par ailleurs, et ne les referme pas.
    let ferme = Trousseau::nouveau();
    synchroniser_telephone(&banc.magasin, &ferme, &banc.source, &banc.client, true, 1_000).unwrap();
    assert!(banc.local("l").lock.is_none());
    banc.sur_le_telephone(|tel| {
        tel.modifier("l", |i| i.updated_at += 9);
        tel.ops().proteger("l", NOUVEAU, false).unwrap();
    });
    banc.modifier("l", |i| {
        i.blocks[0].text = "code SECRET".into();
        i.updated_at += 5;
    });
    banc.trancher(&banc.analyser(), "l", Choix::GarderDistant);
    verifier_a_jour(&banc);
    banc.ops().ouvrir("l", NOUVEAU).unwrap();
    note36_core::traces::proteger_corbeille(&banc.magasin, &banc.trousseau).unwrap();
    assert!(!corbeille_brute(&banc).contains("SECRET"));
    let entree = banc.ops().lister_corbeille().unwrap().remove(0);
    let id = banc.ops().restaurer(&entree.id_entree).unwrap().remove(0);
    banc.ops().ouvrir(&id, NOUVEAU).unwrap();
    let blocs = banc.trousseau.blocs_de(&banc.local(&id));
    assert_eq!(blocs.expect("illisible")[0].text, "code SECRET");
}

/// Le dossier se referme tout seul pendant que la fusion est à l'écran : ce choix seul est refusé, et il
/// marche une fois le dossier rouvert.
#[test]
fn fusion_refusee_si_le_dossier_s_est_referme() {
    let banc = banc_avec_sous_dossier();
    banc.sur_le_telephone(|tel| {
        tel.ops().ouvrir("c", MDP).unwrap();
        tel.reecrire("e0", "écrit sur le téléphone");
    });
    let ecrire = |texte| {
        let blocs = note("x", texte).blocks;
        (banc.trousseau)
            .preparer_ecriture(&banc.local("e0"), blocs)
            .unwrap()
    };
    banc.poser(vec![ecrire("écrit ici")]);
    let analyse = banc.analyser();
    let cle = banc.trousseau.cle_de("c").unwrap();
    let mut distant = DistantTelephone::new(&banc.client);
    let mut fusionner = || {
        let choix = Choix::Fusion {
            titre: "Réunie".into(),
            blocs: note("x", "les deux textes").blocks,
        };
        resoudre_conflit(
            &banc.magasin,
            &banc.trousseau,
            &analyse,
            "e0",
            choix,
            &mut distant,
            1,
        )
    };
    banc.trousseau.tout_fermer();
    assert!(fusionner().unwrap().refuses["e0"].contains("est protégé et fermé"));
    assert_ne!(banc.local("e0").title, "Réunie");
    banc.trousseau.ouvrir("c", cle);
    assert!(fusionner().unwrap().refuses.is_empty());
    assert_eq!(banc.local("e0").title, "Réunie");
}

/// Une ancienne version attend dans la corbeille ; la note est ensuite protégée sur le téléphone. La
/// copie est chiffrée dès que le dossier s'ouvre ici.
#[test]
fn ancienne_version_chiffree_apres_coup_dans_la_corbeille() {
    let banc = banc_avec_sous_dossier();
    let mut ancienne = banc.local("l");
    ancienne.blocks[0].text = "code SECRET".into();
    let ops = Operations::new(&banc.magasin, &banc.trousseau);
    ops.mettre_de_cote(&ancienne, None, Origine::Synchro).unwrap();
    let protegee = dans_le_coffre(&banc, &banc.local("l"));
    banc.tel().items.insert("l".into(), protegee);
    let cle = banc.trousseau.cle_de("c").unwrap();
    banc.trousseau.tout_fermer();
    banc.synchroniser();
    assert!(banc.local("l").encrypted.is_some());
    assert!(
        corbeille_brute(&banc).contains("SECRET"),
        "dossier fermé : pas de clé"
    );
    banc.trousseau.ouvrir("c", cle);
    note36_core::traces::proteger_corbeille(&banc.magasin, &banc.trousseau).unwrap();
    assert!(!corbeille_brute(&banc).contains("SECRET"));
    let entree = ops.lister_corbeille().unwrap().remove(0);
    let id = ops.restaurer(&entree.id_entree).unwrap().remove(0);
    assert_eq!(
        banc.trousseau.blocs_de(&banc.local(&id)).unwrap()[0].text,
        "code SECRET"
    );
}

// ---------------------------------------------------------------- relecture

/// Un dossier renommé des deux côtés n'a qu'un nom à choisir : jamais un second dossier, vide.
#[test]
fn garder_les_deux_ne_dedouble_pas_un_dossier() {
    let banc = Banc::nouveau();
    let dossier = Item {
        genre: ItemType::Folder,
        blocks: Vec::new(),
        ..titree("d", "Voyages", "", None)
    };
    banc.poser(vec![dossier, titree("n", "Valise", "x", Some("d"))]);
    banc.synchroniser();
    banc.modifier("d", |i| {
        i.title = "Vacances".into();
        i.updated_at += 5;
    });
    {
        let mut tel = banc.tel();
        let d = tel.items.get_mut("d").unwrap();
        d.title = "Voyage 2026".into();
        d.updated_at += 9;
    }
    banc.trancher(&banc.analyser(), "d", Choix::GarderLesDeux);
    verifier_a_jour(&banc);
    let base = banc.magasin.lire().unwrap();
    let dossiers: Vec<&str> = (base.iter().filter(|i| i.est_dossier()))
        .map(|i| i.title.as_str())
        .collect();
    assert_eq!(dossiers, ["Voyage 2026"]);
}

/// « 500 g » deux fois dans la version du téléphone, une seule dans la fusion : elle va à la corbeille.
#[test]
fn fusion_qui_perd_une_ligne_repetee_garde_la_version_du_telephone() {
    let banc = Banc::nouveau();
    banc.poser(vec![titree("pc", "Gâteau", "Sucre\n500 g\nFarine\n250 g", None)]);
    let la_bas = titree("tel", "Gâteau", "Sucre\n500 g\nFarine\n500 g", None);
    banc.tel().items.insert("tel".into(), la_bas.clone());
    let analyse = banc.analyser();
    let choix = Choix::Fusion {
        titre: "Gâteau".into(),
        blocs: titree("x", "", "Sucre\n500 g\nFarine\n250 g", None).blocks,
    };
    banc.trancher(&analyse, "tel", choix);
    let corbeille = banc.magasin.lire_fichier::<Corbeille>().unwrap().valeur;
    assert_eq!(corbeille.entrees.len(), 1);
    assert_eq!(
        corbeille.entrees[0].items[0].blocks[0].text,
        la_bas.blocks[0].text
    );
}

/// La copie du PC prend un nom libre : gardées deux fois, les versions ne font pas un nouveau double.
#[test]
fn garder_les_deux_deux_fois_de_suite() {
    let banc = Banc::nouveau();
    banc.poser(vec![
        titree("deja", "Liste (PC)", "ancienne copie", None),
        titree("pc", "Liste", "ici", None),
    ]);
    banc.tel()
        .items
        .insert("tel".into(), titree("tel", "Liste", "là-bas", None));
    banc.trancher(&banc.analyser(), "tel", Choix::GarderLesDeux);
    let mut titres: Vec<String> = (banc.magasin.lire().unwrap().iter())
        .map(|i| i.title.clone())
        .collect();
    titres.sort();
    assert_eq!(titres, ["Liste", "Liste (PC 2)", "Liste (PC)"]);
}

/// Refus du téléphone : il a toujours sa version, chaque essai n'en ajoute pas une copie ici.
#[test]
fn refus_repetes_sans_remplir_la_corbeille() {
    let banc = Banc::nouveau();
    banc.poser(vec![titree("pc", "Courses", "pain\nlait", None)]);
    banc.tel()
        .items
        .insert("tel".into(), titree("tel", "Courses", "pain\nœufs", None));
    for tour in 0..3 {
        let analyse = banc.analyser();
        let change = titree("tel", "Courses", &format!("pain\nœufs {tour}"), None);
        banc.tel().modifier_avant_appliquer = Some(change);
        let mut distant = DistantTelephone::new(&banc.client);
        let choix = Choix::GarderPc;
        let rapport = resoudre_conflit(
            &banc.magasin,
            &banc.trousseau,
            &analyse,
            "tel",
            choix,
            &mut distant,
            1,
        )
        .unwrap();
        assert!(!rapport.refuses.is_empty());
        assert_eq!(rapport.mises_de_cote, 0);
    }
    let corbeille = banc.magasin.lire_fichier::<Corbeille>().unwrap().valeur;
    assert!(corbeille.entrees.is_empty());
}

/// Une fusion trop longue pour une note est refusée avant d'écrire où que ce soit.
#[test]
fn fusion_trop_longue_refusee() {
    let banc = Banc::nouveau();
    banc.poser(vec![titree("pc", "Courses", "pain", None)]);
    banc.tel()
        .items
        .insert("tel".into(), titree("tel", "Courses", "lait", None));
    let analyse = banc.analyser();
    let blocs = titree("x", "", &"a".repeat(note36_core::operations::TEXTE_MAX + 1), None).blocks;
    let choix = Choix::Fusion {
        titre: "Courses".into(),
        blocs,
    };
    let mut distant = DistantTelephone::new(&banc.client);
    let rapport = resoudre_conflit(
        &banc.magasin,
        &banc.trousseau,
        &analyse,
        "tel",
        choix,
        &mut distant,
        1,
    )
    .unwrap();
    assert!(rapport.refuses["tel"].contains("trop longues"));
    assert_eq!(banc.local("tel").blocks[0].text, "pain");
    assert!(corbeille_brute(&banc).is_empty());
}
