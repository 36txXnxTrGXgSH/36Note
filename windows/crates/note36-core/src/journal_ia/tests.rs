use super::*;
use crate::chiffrement::{self, Cle, JETON_CONTROLE, TAILLE_SEL, en_base64};
use crate::corbeille::Corbeille;
use crate::essais::{DossierTemporaire, fichiers_commencant_par};
use crate::magasin::Emplacement;
use crate::modele::{Block, ItemType, LockInfo};
use crate::trousseau::Trousseau;

const MOT_DE_PASSE: &str = "coffre-journal-invente";

struct Banc {
    _dossier: DossierTemporaire,
    magasin: Magasin,
    trousseau: Trousseau,
}

impl Banc {
    fn nouveau() -> Self {
        let dossier = DossierTemporaire::nouveau();
        let (magasin, _) = Magasin::ouvrir(Emplacement::dans(dossier.chemin())).unwrap();
        Self {
            _dossier: dossier,
            magasin,
            trousseau: Trousseau::nouveau(),
        }
    }

    fn ops(&self) -> Operations<'_> {
        Operations::new(&self.magasin, &self.trousseau)
    }

    fn journal(&self) -> JournalIa<'_> {
        JournalIa::new(&self.magasin)
    }

    fn item(&self, id: &str) -> Option<Item> {
        self.magasin.lire().unwrap().iter().find(|i| i.id == id).cloned()
    }

    fn brut(&self) -> String {
        fs::read_to_string(self.magasin.emplacement().journal_ia()).unwrap_or_default()
    }

    /// Ce que fera le connecteur (FR-022) : l'opération, puis la ligne avec l'avant et l'après
    /// relus du magasin.
    fn ecrire_ia(&self, outil: &str, cible: &str, resume: &str, operation: impl FnOnce()) -> Ligne {
        let avant = self.item(cible);
        operation();
        self.journal()
            .noter(Ecriture {
                client: "Client MCP inventé".into(),
                outil: outil.into(),
                cible: cible.into(),
                resume: resume.into(),
                avant,
                apres: self.item(cible),
                id_entree_corbeille: None,
            })
            .unwrap()
    }

    fn creer_ia(&self, titre: &str) -> Ligne {
        let id = self.ops().creer_note(None, titre, 0, Vec::new()).unwrap();
        self.journal()
            .noter(Ecriture {
                client: "Client MCP inventé".into(),
                outil: "creer_note".into(),
                cible: id.clone(),
                resume: format!("création de « {titre} »"),
                avant: None,
                apres: self.item(&id),
                id_entree_corbeille: None,
            })
            .unwrap()
    }

    fn supprimer_ia(&self, id: &str) -> Ligne {
        let avant = self.item(id);
        let entree = self.ops().supprimer(id, Origine::Ia).unwrap().id_entree;
        self.journal()
            .noter(Ecriture {
                client: "Client MCP inventé".into(),
                outil: "supprimer".into(),
                cible: id.into(),
                resume: "suppression".into(),
                avant,
                apres: None,
                id_entree_corbeille: Some(entree),
            })
            .unwrap()
    }

    fn coffre(&self, id: &str) -> Cle {
        let sel = [7u8; TAILLE_SEL];
        let cle = chiffrement::deriver_cle(MOT_DE_PASSE, &sel, 1);
        let verrou = LockInfo {
            salt: en_base64(&sel),
            check: chiffrement::chiffrer_texte(&cle, JETON_CONTROLE).unwrap(),
            biometric: None,
            auto_relock: false,
            iterations: 1,
            extra: Default::default(),
        };
        self.magasin
            .modifier(|base| {
                base.push(Item {
                    id: id.into(),
                    genre: ItemType::Folder,
                    title: "Coffre inventé".into(),
                    lock_owner_id: Some(id.into()),
                    lock: Some(verrou),
                    ..Item::default()
                });
                Ok::<_, ErreurMagasin>(())
            })
            .unwrap();
        cle
    }
}

fn paragraphe(texte: &str) -> Block {
    Block {
        text: texte.into(),
        ..Block::default()
    }
}

// ---------------------------------------------------------------- écriture et lecture

#[test]
fn une_ligne_json_par_ecriture() {
    let banc = Banc::nouveau();
    let creation = banc.creer_ia("Note inventée");
    let id = creation.cible.clone();
    banc.ecrire_ia("renommer", &id, "renommée", || {
        banc.ops().renommer(&id, "Autre titre").unwrap();
    });

    let brut = banc.brut();
    let lignes: Vec<Value> = brut.lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    assert_eq!(lignes.len(), 2);
    for champ in [
        "id",
        "horodatage",
        "client",
        "outil",
        "cible",
        "resume",
        "avant",
        "apres",
    ] {
        assert!(lignes[0].get(champ).is_some(), "{champ}");
    }
    assert_eq!(lignes[0]["avant"], Value::Null, "création : avant = null");
    assert_eq!(lignes[1]["avant"]["title"], "Note inventée");
    assert_eq!(lignes[1]["apres"]["title"], "Autre titre");
    assert_eq!(lignes[1]["client"], "Client MCP inventé");
    assert!(brut.ends_with('\n'));
}

#[test]
fn client_et_resume_nettoyes_et_bornes() {
    let banc = Banc::nouveau();
    let ligne = banc
        .journal()
        .noter(Ecriture {
            client: format!("  Client\u{7}\n  {}", "x".repeat(100)),
            outil: "renommer".into(),
            cible: "c".into(),
            resume: format!("ligne 1\nligne 2\t{}", "é".repeat(300)),
            ..Ecriture::default()
        })
        .unwrap();
    assert!(ligne.client.starts_with("Client x"));
    assert_eq!(ligne.client.chars().count(), CLIENT_MAX);
    assert!(ligne.resume.starts_with("ligne 1 ligne 2 é"));
    assert_eq!(ligne.resume.chars().count(), RESUME_MAX);
    assert!(!ligne.resume.contains('\n'));
    let vide = banc
        .journal()
        .noter(Ecriture {
            client: " \u{1} ".into(),
            ..Ecriture::default()
        })
        .unwrap();
    assert_eq!(vide.client, "inconnu");
    assert_eq!(nettoyer("a  b", 40, ""), "a b");
}

#[test]
fn derniere_ligne_tronquee_ignoree() {
    let banc = Banc::nouveau();
    let premiere = banc.creer_ia("Première");
    // Plantage au milieu d'une écriture : ligne coupée, sans fin de ligne.
    let mut fichier = OpenOptions::new()
        .append(true)
        .open(banc.magasin.emplacement().journal_ia())
        .unwrap();
    fichier
        .write_all(br#"{"id":"coupee","horodatage":12,"cli"#)
        .unwrap();
    drop(fichier);
    let lignes = banc.journal().lister(0, None).unwrap();
    assert_eq!(lignes.iter().map(|l| &l.id).collect::<Vec<_>>(), [&premiere.id]);

    // L'ajout suivant repart sur une ligne neuve : rien n'est perdu.
    let seconde = banc.creer_ia("Seconde");
    let ids: Vec<String> = banc
        .journal()
        .lister(0, None)
        .unwrap()
        .into_iter()
        .map(|l| l.id)
        .collect();
    assert_eq!(ids, [seconde.id, premiere.id]);
}

#[test]
fn lister_antechronologique_et_par_pages() {
    let banc = Banc::nouveau();
    for n in 0..5 {
        banc.journal()
            .noter(Ecriture {
                cible: format!("c{n}"),
                ..Ecriture::default()
            })
            .unwrap();
    }
    // Horodatages imposés (deux égaux) pour un ordre certain.
    let chemin = banc.magasin.emplacement().journal_ia();
    let texte: String = fs::read_to_string(&chemin)
        .unwrap()
        .lines()
        .zip([10, 20, 30, 30, 50])
        .map(|(l, h)| {
            let mut v: Value = serde_json::from_str(l).unwrap();
            v["horodatage"] = h.into();
            format!("{v}\n")
        })
        .collect();
    fs::write(&chemin, texte).unwrap();

    let cibles = |lignes: Vec<Ligne>| lignes.into_iter().map(|l| l.cible).collect::<Vec<_>>();
    let journal = banc.journal();
    assert_eq!(
        cibles(journal.lister(0, None).unwrap()),
        ["c4", "c3", "c2", "c1", "c0"]
    );
    assert_eq!(cibles(journal.lister(2, None).unwrap()), ["c4", "c3"]);
    assert_eq!(cibles(journal.lister(2, Some(30)).unwrap()), ["c1", "c0"]);
    assert!(journal.lister(0, Some(10)).unwrap().is_empty());
    assert!(journal.trouver("absent").unwrap().is_none());
}

#[test]
fn rotation_et_trois_archives_au_plus() {
    let banc = Banc::nouveau();
    let journal = JournalIa::avec_rotation(&banc.magasin, 600);
    let mut ids = Vec::new();
    for n in 0..40 {
        let ligne = journal
            .noter(Ecriture {
                cible: format!("c{n}"),
                resume: "r".repeat(150),
                ..Ecriture::default()
            })
            .unwrap();
        ids.push(ligne.id);
    }
    let racine = banc.magasin.emplacement().racine();
    let archives_trouvees = fichiers_commencant_par(racine, PREFIXE_ARCHIVE);
    assert_eq!(archives_trouvees.len(), ARCHIVES_MAX);
    assert!(
        fs::metadata(banc.magasin.emplacement().journal_ia())
            .unwrap()
            .len()
            <= 600
    );
    // Le plus récent est lisible ; les plus anciens sont partis avec les archives effacées.
    let lus = journal.lister(0, None).unwrap();
    assert_eq!(lus[0].id, ids[39]);
    assert!(lus.len() < 40);
    assert!(journal.trouver(&ids[0]).unwrap().is_none());
    // Les lignes gardées sont les plus récentes, sans trou.
    let gardes: Vec<&String> = lus.iter().rev().map(|l| &l.id).collect();
    assert_eq!(gardes, ids[40 - lus.len()..].iter().collect::<Vec<_>>());
}

#[test]
fn ordre_des_archives() {
    let p = |nom: &str| PathBuf::from(nom);
    let mut noms = vec![
        p("ia-journal-20261217-120000-2.jsonl"),
        p("ia-journal-20261217-120000.jsonl"),
        p("ia-journal-20261216-230000.jsonl"),
        p("ia-journal-20261217-120000-10.jsonl"),
    ];
    noms.sort_by_key(|n| ordre_archive(n));
    assert_eq!(
        noms,
        [
            p("ia-journal-20261216-230000.jsonl"),
            p("ia-journal-20261217-120000.jsonl"),
            p("ia-journal-20261217-120000-2.jsonl"),
            p("ia-journal-20261217-120000-10.jsonl"),
        ]
    );
    assert_eq!(date_du_nom(0), "19700101-000000");
    assert_eq!(date_du_nom(1_800_000_000_000), "20270115-080000");
}

// ---------------------------------------------------------------- annulation

#[test]
fn annuler_une_modification() {
    let banc = Banc::nouveau();
    let id = banc.ops().creer_note(None, "Avant", 0, Vec::new()).unwrap();
    let initial = banc.item(&id).unwrap();
    let ligne = banc.ecrire_ia("renommer", &id, "renommée", || {
        banc.ops().renommer(&id, "Après").unwrap();
    });
    // Ouvrir la note n'est pas la modifier.
    banc.magasin
        .modifier(|base| {
            base[0].opened_at = 123_456;
            Ok::<_, ErreurMagasin>(())
        })
        .unwrap();

    let annulation = banc.ops().annuler(&ligne.id).unwrap();
    assert_eq!(banc.item(&id).unwrap(), initial);
    assert_eq!(annulation.annule.as_deref(), Some(ligne.id.as_str()));
    assert_eq!(annulation.outil, OUTIL_ANNULER);
    assert_eq!(annulation.client, CLIENT_APPLICATION);
    assert_eq!(annulation.apres.as_ref().unwrap().title, "Avant");
    assert_eq!(
        banc.journal().lister(0, None).unwrap()[0],
        annulation,
        "journalisée"
    );
    assert!(matches!(
        banc.ops().annuler(&ligne.id),
        Err(ErreurJournal::DejaAnnulee { .. })
    ));
    // L'annulation s'annule à son tour.
    banc.ops().annuler(&annulation.id).unwrap();
    assert_eq!(banc.item(&id).unwrap().title, "Après");
}

#[test]
fn annuler_une_creation_l_envoie_a_la_corbeille() {
    let banc = Banc::nouveau();
    let ligne = banc.creer_ia("Créée par l'IA");
    let annulation = banc.ops().annuler(&ligne.id).unwrap();
    assert!(banc.item(&ligne.cible).is_none());
    let corbeille = banc.magasin.lire_fichier::<Corbeille>().unwrap().valeur;
    assert_eq!(corbeille.entrees.len(), 1);
    assert_eq!(corbeille.entrees[0].origine, Origine::Application);
    assert_eq!(
        annulation.id_entree_corbeille.as_ref(),
        Some(&corbeille.entrees[0].id_entree)
    );
    assert!(annulation.apres.is_none());
}

#[test]
fn annuler_une_suppression_la_restaure() {
    let banc = Banc::nouveau();
    let id = banc.ops().creer_dossier(None, "Dossier inventé", 0).unwrap();
    let dedans = banc.ops().creer_note(Some(&id), "Dedans", 0, Vec::new()).unwrap();
    // Restauré, un élément est un changement pour la synchronisation : sa date avance.
    let attendu = |id: &str| {
        let mut item = banc.item(id).unwrap();
        item.updated_at += 1;
        item
    };
    let avant = (attendu(&id), attendu(&dedans));
    let ligne = banc.supprimer_ia(&id);
    assert!(banc.item(&id).is_none());

    let annulation = banc.ops().annuler(&ligne.id).unwrap();
    assert_eq!((banc.item(&id).unwrap(), banc.item(&dedans).unwrap()), avant);
    assert_eq!(annulation.apres.as_ref().unwrap().id, id);
    assert!(
        banc.magasin
            .lire_fichier::<Corbeille>()
            .unwrap()
            .valeur
            .entrees
            .is_empty()
    );
}

#[test]
fn modifie_depuis_rien_ne_change() {
    // Modification puis changement par l'utilisateur.
    let banc = Banc::nouveau();
    let id = banc.ops().creer_note(None, "Avant", 0, Vec::new()).unwrap();
    let ligne = banc.ecrire_ia("renommer", &id, "renommée", || {
        banc.ops().renommer(&id, "Après").unwrap();
    });
    banc.ops().renommer(&id, "Retouché à la main").unwrap();
    let etat = banc.item(&id);
    let lignes_avant = banc.journal().lister(0, None).unwrap().len();
    assert!(matches!(
        banc.ops().annuler(&ligne.id),
        Err(ErreurJournal::ModifieDepuis { .. })
    ));
    assert_eq!(banc.item(&id), etat);
    assert_eq!(
        banc.journal().lister(0, None).unwrap().len(),
        lignes_avant,
        "rien de journalisé"
    );

    // Création puis modification : pas de corbeille.
    let creation = banc.creer_ia("Créée");
    banc.ops().renommer(&creation.cible, "Changée").unwrap();
    assert!(matches!(
        banc.ops().annuler(&creation.id),
        Err(ErreurJournal::ModifieDepuis { .. })
    ));
    assert!(banc.item(&creation.cible).is_some());
    assert!(
        banc.magasin
            .lire_fichier::<Corbeille>()
            .unwrap()
            .valeur
            .entrees
            .is_empty()
    );

    // Création puis disparition.
    let partie = banc.creer_ia("Partie");
    banc.ops().supprimer(&partie.cible, Origine::Application).unwrap();
    assert!(matches!(
        banc.ops().annuler(&partie.id),
        Err(ErreurJournal::ModifieDepuis { .. })
    ));

    // Suppression puis corbeille vidée.
    let n = banc.ops().creer_note(None, "Jetée", 0, Vec::new()).unwrap();
    let suppression = banc.supprimer_ia(&n);
    banc.ops().vider_tout().unwrap();
    assert!(matches!(
        banc.ops().annuler(&suppression.id),
        Err(ErreurJournal::ModifieDepuis { .. })
    ));
    assert!(banc.item(&n).is_none());

    assert!(matches!(
        banc.ops().annuler("inconnue"),
        Err(ErreurJournal::LigneIntrouvable { .. })
    ));
}

// ---------------------------------------------------------------- notes protégées

#[test]
fn jamais_de_clair_d_une_note_protegee() {
    let banc = Banc::nouveau();
    let cle = banc.coffre("coffre");
    banc.trousseau.ouvrir("coffre", cle);
    let id = banc
        .ops()
        .creer_note(
            Some("coffre"),
            "Titre visible",
            0,
            vec![paragraphe("premier secret inventé")],
        )
        .unwrap();
    let ligne = banc.ecrire_ia("ecrire_blocs", &id, "modification de « Titre visible »", || {
        banc.ops()
            .ecrire_blocs(&id, vec![paragraphe("second secret inventé")])
            .unwrap();
    });
    assert!(ligne.apres.as_ref().unwrap().encrypted.is_some());

    let brut = banc.brut();
    for clair in ["premier secret inventé", "second secret inventé", "secret"] {
        assert!(!brut.contains(clair), "{clair} dans le journal");
    }
    assert!(!ligne.resume.contains("secret"));

    // L'annulation remet le chiffré d'avant, sans rien écrire en clair non plus.
    banc.ops().annuler(&ligne.id).unwrap();
    let remis = banc.item(&id).unwrap();
    assert_eq!(
        banc.trousseau.blocs_de(&remis).unwrap()[0].text,
        "premier secret inventé"
    );
    assert!(!banc.brut().contains("secret"));
}

// ---------------------------------------------------------------- D-028

/// L'IA a sorti une note du dossier `P` ; `P` est ensuite devenu un coffre. Remettre la note dans
/// `P` en clair violerait la règle des coffres : chiffrée si le coffre est ouvert, refusée sinon.
#[test]
fn annuler_respecte_les_coffres() {
    let banc = Banc::nouveau();
    let p = banc.ops().creer_dossier(None, "P", 0).unwrap();
    let id = banc
        .ops()
        .creer_note(
            Some(&p),
            "Sortie",
            0,
            vec![paragraphe("texte inventé à protéger")],
        )
        .unwrap();
    let ligne = banc.ecrire_ia("deplacer", &id, "rangée à la racine", || {
        banc.ops().deplacer(&id, None).unwrap();
    });
    // `P` devient un coffre (verrou pris sur un coffre modèle).
    let cle = banc.coffre("modele");
    banc.magasin
        .modifier(|base| {
            let verrou = base
                .iter()
                .find(|i| i.id == "modele")
                .and_then(|m| m.lock.clone());
            base.retain(|i| i.id != "modele");
            let dossier = base.iter_mut().find(|i| i.id == p).unwrap();
            dossier.lock = verrou;
            dossier.lock_owner_id = Some(p.clone());
            Ok::<_, ErreurMagasin>(())
        })
        .unwrap();

    // Coffre fermé : refus, rien ne bouge, rien n'est journalisé.
    let lignes = banc.journal().lister(0, None).unwrap().len();
    let a_la_racine = banc.item(&id).unwrap();
    assert!(matches!(
        banc.ops().annuler(&ligne.id),
        Err(ErreurJournal::Coffre(ErreurCoffre::CoffreFerme { .. }))
    ));
    assert_eq!(banc.item(&id).unwrap(), a_la_racine);
    assert_eq!(banc.journal().lister(0, None).unwrap().len(), lignes);

    // Coffre ouvert : la note revient dans `P`, chiffrée ; le journal garde l'état écrit.
    banc.trousseau.ouvrir(&p, cle);
    let annulation = banc.ops().annuler(&ligne.id).unwrap();
    let remise = banc.item(&id).unwrap();
    assert_eq!(remise.parent_id.as_deref(), Some(p.as_str()));
    assert_eq!(remise.lock_owner_id.as_deref(), Some(p.as_str()));
    assert!(remise.encrypted.is_some());
    assert_eq!(annulation.apres.as_ref(), Some(&remise));
    let brut = fs::read_to_string(banc.magasin.emplacement().donnees()).unwrap();
    assert!(
        !brut.contains("texte inventé à protéger"),
        "jamais de clair dans un coffre"
    );
    assert_eq!(
        banc.trousseau.blocs_de(&remise).unwrap()[0].text,
        "texte inventé à protéger"
    );
}

/// D-031 : annuler la suppression d'une note dont le coffre est parti à son tour est refusé ;
/// l'entrée reste dans la corbeille et l'annulation réussit une fois le coffre restauré.
#[test]
fn annuler_une_suppression_dans_un_coffre_parti() {
    let banc = Banc::nouveau();
    let cle = banc.coffre("coffre");
    banc.trousseau.ouvrir("coffre", cle);
    let id = banc
        .ops()
        .creer_note(Some("coffre"), "Secrète", 0, vec![paragraphe("texte inventé")])
        .unwrap();
    let ligne = banc.supprimer_ia(&id);
    banc.trousseau.fermer("coffre");
    let entree_coffre = banc
        .ops()
        .supprimer("coffre", Origine::Application)
        .unwrap()
        .id_entree;

    assert!(matches!(
        banc.ops().annuler(&ligne.id),
        Err(ErreurJournal::Corbeille(ErreurCorbeille::PorteurAbsent { .. }))
    ));
    assert!(banc.item(&id).is_none());

    banc.ops().restaurer(&entree_coffre).unwrap();
    banc.ops().annuler(&ligne.id).unwrap();
    let remise = banc.item(&id).unwrap();
    assert_eq!(remise.parent_id.as_deref(), Some("coffre"));
    assert!(remise.encrypted.is_some());
}

/// FR-088 : une écriture faite sur le téléphone porte ses champs en plus, relus tels quels, et
/// ne s'annule pas (ni `avant` ni `apres`).
#[test]
fn ligne_avec_champs_en_plus_relue_et_non_annulable() {
    let banc = Banc::nouveau();
    let mut extra = ChampsInconnus::new();
    extra.insert("appareil".into(), "telephone".into());
    let ligne = banc
        .journal()
        .noter_avec(
            Ecriture {
                client: "Client MCP inventé".into(),
                outil: "creer_note".into(),
                cible: "note-telephone-inventee".into(),
                resume: "téléphone : création de « Essai »".into(),
                ..Ecriture::default()
            },
            extra,
        )
        .unwrap();
    let relue = banc.journal().trouver(&ligne.id).unwrap().unwrap();
    assert_eq!(
        relue.extra.get("appareil").and_then(|v| v.as_str()),
        Some("telephone")
    );
    assert!(relue.avant.is_none() && relue.apres.is_none());
    assert!(matches!(
        banc.ops().annuler(&ligne.id),
        Err(ErreurJournal::PasAnnulable { .. })
    ));
}

// ---------------------------------------------------------------- même transaction (D-041)

/// Description d'une écriture du connecteur sur `id` (modifiée ou supprimée), comme
/// `note36-ia` la donne à [`JournalIa::noter_pendant`].
fn decrire_sur(id: &'static str) -> impl FnMut(&Transaction<'_>) -> Option<Ecriture> + 'static {
    move |t: &Transaction<'_>| {
        t.modifie(id).then(|| Ecriture {
            client: "Client MCP inventé".into(),
            outil: "essai".into(),
            cible: id.into(),
            resume: "écriture inventée".into(),
            avant: t.avant(id).cloned(),
            apres: t.apres(id).cloned(),
            id_entree_corbeille: t.entree_corbeille().map(str::to_owned),
        })
    }
}

#[test]
fn ecriture_et_ligne_dans_la_meme_transaction() {
    let banc = Banc::nouveau();
    // Création : l'élément créé est reconnu dans l'état après.
    let (cree, ligne) = banc.journal().noter_pendant(
        |t: &Transaction<'_>| {
            let cree = t.cree()?;
            Some(Ecriture {
                outil: "creer_note".into(),
                cible: cree.id.clone(),
                apres: Some(cree.clone()),
                ..Ecriture::default()
            })
        },
        || {
            banc.ops()
                .creer_note_rendue(None, "Créée", 0, vec![paragraphe("corps")])
        },
    );
    let cree = cree.unwrap();
    let ligne = ligne
        .into_iter()
        .next()
        .expect("ligne écrite dans la transaction");
    assert_eq!(ligne.apres.as_ref(), Some(&cree));
    assert_eq!(banc.item(&cree.id), Some(cree.clone()));

    // Modification : l'avant et l'après sont ceux de la transaction.
    let id: &'static str = Box::leak(cree.id.clone().into_boxed_str());
    let (resultat, ligne) = banc
        .journal()
        .noter_pendant(decrire_sur(id), || banc.ops().renommer(id, "Renommée"));
    resultat.unwrap();
    let ligne = ligne.into_iter().next().unwrap();
    assert_eq!(ligne.avant.as_ref().unwrap().title, "Créée");
    assert_eq!(ligne.apres, banc.item(id));

    // Transaction qui ne touche pas l'élément décrit : aucune ligne.
    let (resultat, ligne) = banc.journal().noter_pendant(decrire_sur(id), || {
        banc.ops().creer_note(None, "Autre", 0, Vec::new())
    });
    resultat.unwrap();
    assert!(ligne.is_empty());

    // Suppression : l'entrée de corbeille est connue dans la transaction.
    let (suppression, ligne) = banc
        .journal()
        .noter_pendant(decrire_sur(id), || banc.ops().supprimer(id, Origine::Ia));
    let ligne = ligne.into_iter().next().unwrap();
    assert_eq!(ligne.id_entree_corbeille, Some(suppression.unwrap().id_entree));
    assert!(ligne.apres.is_none());
    assert_eq!(banc.journal().lister(0, None).unwrap().len(), 3);
    // Et tout s'annule.
    banc.ops().annuler(&ligne.id).unwrap();
    assert_eq!(banc.item(id).unwrap().title, "Renommée");
}

#[test]
fn journal_impossible_rien_n_est_ecrit() {
    let banc = Banc::nouveau();
    let id = banc.ops().creer_note(None, "Intacte", 0, Vec::new()).unwrap();
    let id: &'static str = Box::leak(id.into_boxed_str());
    let donnees = fs::read(banc.magasin.emplacement().donnees()).unwrap();
    // Le journal est un dossier : aucune ligne ne peut s'y ajouter.
    fs::create_dir_all(banc.magasin.emplacement().journal_ia()).unwrap();

    let (resultat, ligne) = banc
        .journal()
        .noter_pendant(decrire_sur(id), || banc.ops().renommer(id, "Jamais"));
    assert!(matches!(
        resultat,
        Err(crate::operations::ErreurOperation::Magasin(_))
    ));
    assert!(ligne.is_empty());
    let (resultat, ligne) = banc
        .journal()
        .noter_pendant(decrire_sur(id), || banc.ops().supprimer(id, Origine::Ia));
    assert!(resultat.is_err());
    assert!(ligne.is_empty());

    // Ni les notes, ni la corbeille, ni les avis de suppression n'ont bougé.
    assert_eq!(fs::read(banc.magasin.emplacement().donnees()).unwrap(), donnees);
    assert_eq!(banc.item(id).unwrap().title, "Intacte");
    assert!(!banc.magasin.emplacement().corbeille().exists());
    assert!(crate::suppressions::lire(&banc.magasin).unwrap().is_empty());
}

#[cfg(windows)]
#[test]
fn ligne_retiree_si_les_notes_ne_s_ecrivent_pas() {
    let banc = Banc::nouveau();
    let id = banc.ops().creer_note(None, "Intacte", 0, Vec::new()).unwrap();
    let id: &'static str = Box::leak(id.into_boxed_str());
    banc.creer_ia("Ligne d'avant");
    let journal = banc.brut();
    // `36note.json` en lecture seule : le renommage final échoue (après les reprises).
    let donnees = banc.magasin.emplacement().donnees();
    let mut droits = fs::metadata(&donnees).unwrap().permissions();
    droits.set_readonly(true);
    fs::set_permissions(&donnees, droits.clone()).unwrap();

    let (resultat, ligne) = banc
        .journal()
        .noter_pendant(decrire_sur(id), || banc.ops().renommer(id, "Jamais"));

    #[allow(clippy::permissions_set_readonly_false)]
    droits.set_readonly(false);
    fs::set_permissions(&donnees, droits).unwrap();
    assert!(resultat.is_err());
    assert!(ligne.is_empty());
    assert_eq!(banc.brut(), journal, "la ligne a été retirée");
    assert_eq!(banc.item(id).unwrap().title, "Intacte");
}

// ---------------------------------------------------------------- revue FR-113 : la suite ne fuit pas

#[test]
fn suite_retiree_apres_succes_erreur_et_panique() {
    let banc = Banc::nouveau();
    let id = banc.ops().creer_note(None, "Base", 0, Vec::new()).unwrap();
    let id: &'static str = Box::leak(id.into_boxed_str());
    // Succès : une ligne, puis plus de suite.
    let (r, l) = banc
        .journal()
        .noter_pendant(decrire_sur(id), || banc.ops().renommer(id, "Un"));
    r.unwrap();
    assert_eq!(l.len(), 1);
    assert!(!banc.magasin.suite_installee());
    banc.ops().renommer(id, "Hors connecteur").unwrap();
    assert_eq!(banc.journal().lister(0, None).unwrap().len(), 1);
    // Erreur : rien, plus de suite.
    fs::remove_file(banc.magasin.emplacement().journal_ia()).unwrap();
    fs::create_dir_all(banc.magasin.emplacement().journal_ia()).unwrap();
    let (r, _) = banc
        .journal()
        .noter_pendant(decrire_sur(id), || banc.ops().renommer(id, "Jamais"));
    assert!(r.is_err());
    assert!(!banc.magasin.suite_installee());
    fs::remove_dir_all(banc.magasin.emplacement().journal_ia()).unwrap();
    banc.ops().renommer(id, "Hors connecteur 2").unwrap();
    assert!(banc.journal().lister(0, None).unwrap().is_empty());
    // Panique : plus de suite, la suivante fonctionne.
    let panique = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        banc.journal()
            .noter_pendant(decrire_sur(id), || -> () { panic!("panique inventée") })
    }));
    assert!(panique.is_err());
    assert!(!banc.magasin.suite_installee());
    let (r, l) = banc
        .journal()
        .noter_pendant(decrire_sur(id), || banc.ops().renommer(id, "Deux"));
    r.unwrap();
    assert_eq!(l.len(), 1);
    assert_eq!(banc.journal().lister(0, None).unwrap().len(), 1);
}

#[test]
fn corbeille_impossible_ligne_retiree_puis_transaction_suivante_journalisee() {
    let banc = Banc::nouveau();
    let id = banc.ops().creer_note(None, "Base", 0, Vec::new()).unwrap();
    let id: &'static str = Box::leak(id.into_boxed_str());
    // corbeille.json est un dossier : son écriture échoue après la ligne écrite en avance.
    fs::create_dir_all(banc.magasin.emplacement().corbeille()).unwrap();
    let (r, l) = banc.journal().noter_pendant(decrire_sur(id), || {
        assert!(banc.ops().supprimer(id, Origine::Ia).is_err());
        banc.ops().renommer(id, "Après")
    });
    r.unwrap();
    assert_eq!(l.len(), 1, "la ligne de la suppression manquée est retirée");
    let lignes = banc.journal().lister(0, None).unwrap();
    assert_eq!(lignes.len(), 1);
    assert_eq!(lignes[0].apres.as_ref().unwrap().title, "Après");
    assert_eq!(banc.item(id).unwrap().title, "Après");
}

// ---------------------------------------------------------------- FR-116 : durcissement

#[test]
fn panique_rattrapee_dans_l_operation_pas_de_ligne_fantome() {
    // Revue de FR-113, mineur 1 : une panique rattrapée **dans** l'opération, après la ligne
    // écrite en avance (comme le fait la corbeille), laissait la ligne et `en_cours` posés.
    let banc = Banc::nouveau();
    let id = banc.ops().creer_note(None, "Base", 0, Vec::new()).unwrap();
    let id: &'static str = Box::leak(id.into_boxed_str());
    let journal_avant = banc.brut();
    let (r, l) = banc.journal().noter_pendant(decrire_sur(id), || {
        let panique = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            banc.magasin.modifier(|base| {
                let avant = base.clone();
                base.iter_mut().find(|i| i.id == id).unwrap().title = "Fantôme".into();
                banc.magasin.suite_en_avance(&avant, base, None)?;
                // La ligne est écrite : une panique ici ne doit pas la laisser.
                assert!(banc.brut().contains("Fantôme"));
                panic!("panique inventée après la ligne");
                #[allow(unreachable_code)]
                Ok::<_, ErreurMagasin>(())
            })
        }));
        assert!(panique.is_err());
        banc.ops().renommer(id, "Deux")
    });
    r.unwrap();
    assert_eq!(l.len(), 1, "seule la transaction suivante a sa ligne");
    let lignes = banc.journal().lister(0, None).unwrap();
    assert_eq!(lignes.len(), 1, "{}", banc.brut());
    assert_eq!(lignes[0].apres.as_ref().unwrap().title, "Deux");
    assert!(!banc.brut().contains("Fantôme"));
    assert!(banc.brut().starts_with(&journal_avant));
    assert_eq!(banc.item(id).unwrap().title, "Deux");
}

#[test]
fn en_cours_remis_a_zero_au_debut_de_chaque_transaction() {
    // Défense en profondeur : même sans fin de transaction (suite appelée hors de `modifier`),
    // la transaction suivante est journalisée.
    let banc = Banc::nouveau();
    let id = banc.ops().creer_note(None, "Base", 0, Vec::new()).unwrap();
    let id: &'static str = Box::leak(id.into_boxed_str());
    let (r, l) = banc.journal().noter_pendant(decrire_sur(id), || {
        let base = banc.magasin.lire().unwrap();
        let mut apres = (*base).clone();
        apres.iter_mut().find(|i| i.id == id).unwrap().title = "Orpheline".into();
        let _garde = banc.magasin.verrouiller().unwrap();
        banc.magasin.suite_en_avance(&base, &apres, None).unwrap();
        drop(_garde);
        banc.ops().renommer(id, "Suivante")
    });
    r.unwrap();
    assert_eq!(l.len(), 2);
    assert_eq!(l[1].apres.as_ref().unwrap().title, "Suivante");
    assert_eq!(
        banc.journal().lister(0, None).unwrap()[0]
            .apres
            .as_ref()
            .unwrap()
            .title,
        "Suivante"
    );
}

#[test]
fn annuler_une_ligne_fantome_de_suppression_ne_restaure_rien_en_double() {
    // Revue de FR-113, mineur 3 : ligne et entrée de corbeille écrites, mais pas `36note.json`
    // (plantage) : l'élément est toujours là. L'annuler le dupliquerait.
    let banc = Banc::nouveau();
    let id = banc
        .ops()
        .creer_note(None, "Toujours là", 0, vec![paragraphe("contenu inventé")])
        .unwrap();
    let element = banc.item(&id).unwrap();
    let ligne = banc.supprimer_ia(&id);
    // 36note.json « pas écrit » : l'élément est remis tel quel.
    banc.magasin
        .modifier(|base| {
            base.push(element.clone());
            Ok::<_, ErreurMagasin>(())
        })
        .unwrap();
    let lignes_avant = banc.journal().lister(0, None).unwrap().len();

    assert!(matches!(
        banc.ops().annuler(&ligne.id),
        Err(ErreurJournal::ModifieDepuis { .. })
    ));
    let items = banc.magasin.lire().unwrap();
    assert_eq!(items.iter().filter(|i| i.title == "Toujours là").count(), 1);
    assert_eq!(banc.item(&id).unwrap(), element);
    let corbeille = banc.magasin.lire_fichier::<Corbeille>().unwrap().valeur;
    assert_eq!(corbeille.entrees.len(), 1, "l'entrée reste dans la corbeille");
    assert!(corbeille.entrees[0].restauration.is_none());
    assert_eq!(banc.journal().lister(0, None).unwrap().len(), lignes_avant);

    // Une fois l'élément vraiment parti, la même ligne s'annule normalement.
    banc.ops().supprimer(&id, Origine::Application).unwrap();
    let corbeille = banc.magasin.lire_fichier::<Corbeille>().unwrap().valeur;
    let fantome = corbeille
        .entrees
        .iter()
        .find(|e| Some(&e.id_entree) == ligne.id_entree_corbeille.as_ref());
    assert!(fantome.is_some());
    banc.ops().annuler(&ligne.id).unwrap();
    assert_eq!(banc.item(&id).unwrap().title, "Toujours là");
}

#[test]
fn annulation_journalisee_dans_la_meme_transaction() {
    // La ligne d'annulation est écrite par la transaction qui remet l'état : une seule ligne,
    // `annule` posé, `apres` = l'état écrit.
    let banc = Banc::nouveau();
    let id = banc.ops().creer_note(None, "Avant", 0, Vec::new()).unwrap();
    let ligne = banc.ecrire_ia("renommer", &id, "renommée", || {
        banc.ops().renommer(&id, "Après").unwrap();
    });
    let annulation = banc.ops().annuler(&ligne.id).unwrap();
    assert_eq!(annulation.annule.as_deref(), Some(ligne.id.as_str()));
    assert_eq!(annulation.client, CLIENT_APPLICATION);
    assert_eq!(annulation.outil, OUTIL_ANNULER);
    assert_eq!(annulation.avant.as_ref().unwrap().title, "Après");
    assert_eq!(annulation.apres.as_ref(), banc.item(&id).as_ref());
    let lignes = banc.journal().lister(0, None).unwrap();
    assert_eq!(lignes.len(), 2);
    assert_eq!(lignes[0].id, annulation.id);
    assert!(!banc.magasin.suite_installee());
}

#[cfg(windows)]
#[test]
fn annuler_journal_impossible_rien_n_est_remis() {
    // Une seule transaction : si la ligne d'annulation ne peut pas s'écrire, rien n'est remis
    // (avant FR-116, l'état était remis puis la ligne manquait).
    let banc = Banc::nouveau();
    let id = banc.ops().creer_note(None, "Avant", 0, Vec::new()).unwrap();
    let modification = banc.ecrire_ia("renommer", &id, "renommée", || {
        banc.ops().renommer(&id, "Après").unwrap();
    });
    let creation = banc.creer_ia("Créée");
    let cree = creation.cible.clone();
    let partie = banc.ops().creer_note(None, "Partie", 0, Vec::new()).unwrap();
    let suppression = banc.supprimer_ia(&partie);

    let donnees = fs::read(banc.magasin.emplacement().donnees()).unwrap();
    let corbeille = fs::read(banc.magasin.emplacement().corbeille()).unwrap();
    let journal = banc.brut();
    // Journal en lecture seule : lisible, mais aucune ligne ne peut s'y ajouter.
    let chemin = banc.magasin.emplacement().journal_ia();
    let mut droits = fs::metadata(&chemin).unwrap().permissions();
    droits.set_readonly(true);
    fs::set_permissions(&chemin, droits.clone()).unwrap();

    let resultats = [
        banc.ops().annuler(&modification.id),
        banc.ops().annuler(&creation.id),
        banc.ops().annuler(&suppression.id),
    ];

    #[allow(clippy::permissions_set_readonly_false)]
    droits.set_readonly(false);
    fs::set_permissions(&chemin, droits).unwrap();
    for r in &resultats {
        assert!(
            matches!(
                r,
                Err(ErreurJournal::Magasin(_) | ErreurJournal::Corbeille(ErreurCorbeille::Magasin(_)))
            ),
            "{r:?}"
        );
    }
    assert_eq!(fs::read(banc.magasin.emplacement().donnees()).unwrap(), donnees);
    assert_eq!(
        fs::read(banc.magasin.emplacement().corbeille()).unwrap(),
        corbeille
    );
    assert_eq!(banc.brut(), journal);
    assert_eq!(banc.item(&id).unwrap().title, "Après");
    assert!(banc.item(&cree).is_some());
    assert!(banc.item(&partie).is_none());

    // Journal de nouveau inscriptible : les trois s'annulent.
    for ligne in [&modification, &creation, &suppression] {
        banc.ops().annuler(&ligne.id).unwrap();
    }
    assert_eq!(banc.item(&id).unwrap().title, "Avant");
    assert!(banc.item(&cree).is_none());
    assert!(banc.item(&partie).is_some());
}
