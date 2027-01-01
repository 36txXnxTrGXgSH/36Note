use super::*;
use crate::chiffrement::{self, Cle, JETON_CONTROLE, TAILLE_SEL, en_base64};
use crate::essais::DossierTemporaire;
use crate::magasin::Emplacement;
use crate::modele::{ImageRef, LockInfo, StyleSpan, TableData};

const MOT_DE_PASSE: &str = "coffre-operations-invente";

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

    fn item(&self, id: &str) -> Item {
        self.magasin
            .lire()
            .unwrap()
            .iter()
            .find(|i| i.id == id)
            .unwrap()
            .clone()
    }

    fn nombre(&self) -> usize {
        self.magasin.lire().unwrap().len()
    }

    /// Ajoute des éléments tels quels (données bricolées des tests).
    fn poser(&self, items: Vec<Item>) {
        self.magasin
            .modifier(|base| {
                base.extend(items);
                Ok::<_, ErreurMagasin>(())
            })
            .unwrap();
    }

    /// Coffre (dossier porteur de son verrou, un seul tour PBKDF2) ; rend son id et sa clé.
    fn coffre(&self, id: &str) -> Cle {
        let sel = [9u8; TAILLE_SEL];
        let cle = chiffrement::deriver_cle(MOT_DE_PASSE, &sel, 1);
        let verrou = LockInfo {
            salt: en_base64(&sel),
            check: chiffrement::chiffrer_texte(&cle, JETON_CONTROLE).unwrap(),
            biometric: None,
            auto_relock: false,
            iterations: 1,
            extra: Default::default(),
        };
        self.poser(vec![Item {
            id: id.into(),
            genre: ItemType::Folder,
            title: "Coffre inventé".into(),
            lock_owner_id: Some(id.into()),
            lock: Some(verrou),
            ..Item::default()
        }]);
        cle
    }

    fn texte_brut(&self) -> String {
        std::fs::read_to_string(self.magasin.emplacement().donnees()).unwrap()
    }
}

fn paragraphe(texte: &str) -> Block {
    Block {
        text: texte.into(),
        ..Block::default()
    }
}

fn bloc_image(id: &str) -> Block {
    Block {
        genre: BlockType::Image,
        image: Some(ImageRef::nouvelle(id, Cle::aleatoire().en_base64())),
        ..Block::default()
    }
}

fn est_uuid_v4(id: &str) -> bool {
    uuid::Uuid::parse_str(id).is_ok_and(|u| u.get_version_num() == 4)
}

// ---------------------------------------------------------------- créer

#[test]
fn creer_un_dossier_et_une_note() {
    let banc = Banc::nouveau();
    let avant = maintenant_ms();
    let dossier = banc.ops().creer_dossier(None, "Carnet inventé", 3).unwrap();
    let note = banc
        .ops()
        .creer_note(Some(&dossier), "Idée", 0, Vec::new())
        .unwrap();

    let d = banc.item(&dossier);
    assert!(est_uuid_v4(&d.id));
    assert_eq!(
        (d.genre.clone(), d.title.as_str(), d.color_index),
        (ItemType::Folder, "Carnet inventé", 3)
    );
    assert_eq!(d.parent_id, None);
    assert!(d.created_at >= avant && d.created_at == d.updated_at);
    assert!(d.blocks.is_empty());

    let n = banc.item(&note);
    assert!(est_uuid_v4(&n.id));
    assert_eq!(n.genre, ItemType::Note);
    assert_eq!(n.parent_id.as_deref(), Some(dossier.as_str()));
    assert_eq!(n.created_at, n.updated_at);
    assert_eq!(n.blocks.len(), 1, "un paragraphe vide");
    assert_eq!(
        (n.blocks[0].genre.clone(), n.blocks[0].text.as_str()),
        (BlockType::Text, "")
    );
    assert_eq!((n.encrypted.clone(), n.lock_owner_id.clone()), (None, None));
}

#[test]
fn titres_par_defaut_et_nettoyes() {
    let banc = Banc::nouveau();
    let dossier = banc.ops().creer_dossier(None, "  \u{1}\n ", 0).unwrap();
    assert_eq!(banc.item(&dossier).title, "Nouveau dossier");
    let note = banc.ops().creer_note(None, "", 0, Vec::new()).unwrap();
    assert_eq!(banc.item(&note).title, "Nouvelle note");
    let note = banc
        .ops()
        .creer_note(None, " Ligne\nsuite\u{7}\tfin ", 0, Vec::new())
        .unwrap();
    assert_eq!(banc.item(&note).title, "Lignesuite\tfin");
}

#[test]
fn nettoyage_et_limite_du_titre() {
    assert_eq!(nettoyer_titre("\u{0}a\u{1f}b\tc\r\n"), "ab\tc");
    assert_eq!(nettoyer_titre("  Été  "), "Été");
    assert_eq!(nettoyer_titre(&"x".repeat(250)).len(), 200);
    // 199 unités puis un émoji de 2 unités : il ne tient pas, il n'est pas coupé.
    let titre = format!("{}😀", "a".repeat(199));
    assert_eq!(nettoyer_titre(&titre), "a".repeat(199));
    let titre = format!("{}😀b", "a".repeat(198));
    assert_eq!(nettoyer_titre(&titre), format!("{}😀", "a".repeat(198)));
}

#[test]
fn couleur_bornee() {
    let banc = Banc::nouveau();
    for index in [-1, 29, i32::MAX] {
        assert!(matches!(
            banc.ops().creer_dossier(None, "x", index),
            Err(ErreurOperation::CouleurInvalide { .. })
        ));
    }
    assert_eq!(banc.nombre(), 0);
    let id = banc.ops().creer_note(None, "x", 28, Vec::new()).unwrap();
    assert!(matches!(
        banc.ops().colorer(&id, 29),
        Err(ErreurOperation::CouleurInvalide { index: 29 })
    ));
    banc.ops().colorer(&id, 0).unwrap();
    assert_eq!(banc.item(&id).color_index, 0);
}

#[test]
fn creer_sous_un_parent_absent_ou_qui_n_est_pas_un_dossier() {
    let banc = Banc::nouveau();
    assert!(matches!(
        banc.ops().creer_note(Some("inconnu"), "x", 0, Vec::new()),
        Err(ErreurOperation::Introuvable { .. })
    ));
    let note = banc.ops().creer_note(None, "x", 0, Vec::new()).unwrap();
    assert!(matches!(
        banc.ops().creer_dossier(Some(&note), "y", 0),
        Err(ErreurOperation::PasUnDossier { .. })
    ));
    assert_eq!(banc.nombre(), 1);
}

#[test]
fn creer_dans_un_coffre_ferme_est_refuse() {
    let banc = Banc::nouveau();
    banc.coffre("coffre");
    for resultat in [
        banc.ops().creer_note(Some("coffre"), "x", 0, Vec::new()),
        banc.ops().creer_dossier(Some("coffre"), "y", 0),
    ] {
        assert!(matches!(resultat, Err(ErreurOperation::DossierVerrouille)));
    }
    assert_eq!(banc.nombre(), 1);
}

#[test]
fn creer_dans_un_coffre_ouvert_nait_chiffree() {
    let banc = Banc::nouveau();
    let cle = banc.coffre("coffre");
    banc.trousseau.ouvrir("coffre", cle);
    let secret = "Texte secret inventé 4242";
    let note = banc
        .ops()
        .creer_note(
            Some("coffre"),
            "Titre visible",
            0,
            vec![paragraphe(secret), bloc_image("img-c")],
        )
        .unwrap();
    let sous_dossier = banc
        .ops()
        .creer_dossier(Some("coffre"), "Sous-dossier", 0)
        .unwrap();

    let n = banc.item(&note);
    assert_eq!(n.lock_owner_id.as_deref(), Some("coffre"), "verrou hérité");
    assert!(n.blocks.is_empty());
    assert!(n.encrypted.is_some());
    assert_eq!(n.image_ids, ["img-c"]);
    assert_eq!(n.created_at, n.updated_at);
    assert_eq!(banc.item(&sous_dossier).lock_owner_id.as_deref(), Some("coffre"));

    let brut = banc.texte_brut();
    assert!(!brut.contains(secret), "le texte n'apparaît pas dans le fichier");
    assert!(brut.contains("Titre visible"));
    assert_eq!(banc.trousseau.blocs_de(&n).unwrap()[0].text, secret);
    // Le coffre refermé, la note reste illisible.
    banc.trousseau.fermer("coffre");
    assert!(banc.trousseau.blocs_de(&banc.item(&note)).is_none());
}

// ---------------------------------------------------------------- modifier

type Etape<'a> = Box<dyn Fn() -> Result<(), ErreurOperation> + 'a>;

#[test]
fn chaque_modification_met_a_jour_la_date() {
    let banc = Banc::nouveau();
    banc.poser(vec![Item {
        id: "n".into(),
        title: "Avant".into(),
        ..Item::default()
    }]);
    let ops = banc.ops();
    let etapes: [(&str, Etape<'_>); 5] = [
        ("renommer", Box::new(|| ops.renommer("n", " Après\u{0} "))),
        ("colorer", Box::new(|| ops.colorer("n", 12))),
        ("épingler", Box::new(|| ops.epingler("n", true))),
        (
            "expiration",
            Box::new(|| ops.definir_expiration("n", Some(1_900_000_000_000))),
        ),
        ("position", Box::new(|| ops.definir_position("n", -4))),
    ];
    for (nom, etape) in etapes {
        banc.magasin
            .modifier(|base| {
                base[0].updated_at = 0;
                Ok::<_, ErreurMagasin>(())
            })
            .unwrap();
        etape().unwrap();
        assert!(banc.item("n").updated_at > 0, "{nom} met updatedAt à maintenant");
    }
    let n = banc.item("n");
    assert_eq!(n.title, "Après");
    assert_eq!(n.color_index, 12);
    assert!(n.pinned);
    assert_eq!(n.expires_at, Some(1_900_000_000_000));
    assert_eq!(n.position, -4);

    ops.epingler("n", false).unwrap();
    ops.definir_expiration("n", None).unwrap();
    let n = banc.item("n");
    assert!(!n.pinned);
    assert_eq!(n.expires_at, None);
    // Un titre vide est permis au renommage (Android connaît les notes sans titre).
    ops.renommer("n", "   ").unwrap();
    assert_eq!(banc.item("n").title, "");
}

#[test]
fn identifiant_inconnu_jamais_de_panique() {
    let banc = Banc::nouveau();
    let ops = banc.ops();
    let resultats = [
        ops.renommer("x", "t"),
        ops.colorer("x", 1),
        ops.epingler("x", true),
        ops.definir_expiration("x", None),
        ops.definir_position("x", 1),
        ops.ecrire_blocs("x", Vec::new()),
        ops.deplacer("x", None).map(drop),
        ops.descendants("x").map(|_| ()),
    ];
    for resultat in resultats {
        assert!(
            matches!(resultat, Err(ErreurOperation::Introuvable { .. })),
            "{resultat:?}"
        );
    }
    assert!(ops.enfants(Some("x")).unwrap().is_empty());
}

#[test]
fn ecrire_les_blocs_d_une_note_en_clair() {
    let banc = Banc::nouveau();
    let id = banc.ops().creer_note(None, "n", 0, Vec::new()).unwrap();
    banc.ops()
        .ecrire_blocs(&id, vec![paragraphe("un"), bloc_image("i-1"), bloc_image("i-2")])
        .unwrap();
    let n = banc.item(&id);
    assert_eq!(n.blocks.len(), 3);
    assert_eq!(n.image_ids, ["i-1", "i-2"]);
    banc.ops().ecrire_blocs(&id, vec![paragraphe("deux")]).unwrap();
    assert!(banc.item(&id).image_ids.is_empty(), "imageIds recalculé");

    let dossier = banc.ops().creer_dossier(None, "d", 0).unwrap();
    assert!(matches!(
        banc.ops().ecrire_blocs(&dossier, vec![paragraphe("x")]),
        Err(ErreurOperation::PasUneNote { .. })
    ));
}

#[test]
fn ecrire_une_note_protegee() {
    let banc = Banc::nouveau();
    let cle = banc.coffre("coffre");
    banc.trousseau.ouvrir("coffre", cle.clone());
    let id = banc.ops().creer_note(Some("coffre"), "n", 0, Vec::new()).unwrap();
    banc.ops()
        .ecrire_blocs(&id, vec![paragraphe("contenu chiffré inventé")])
        .unwrap();
    assert!(!banc.texte_brut().contains("contenu chiffré inventé"));
    assert_eq!(
        banc.trousseau.blocs_de(&banc.item(&id)).unwrap()[0].text,
        "contenu chiffré inventé"
    );

    // Coffre fermé : refus, rien ne change.
    banc.trousseau.fermer("coffre");
    let avant = banc.item(&id);
    assert!(matches!(
        banc.ops().ecrire_blocs(&id, vec![paragraphe("écrasement")]),
        Err(ErreurOperation::Verrouille)
    ));
    assert_eq!(banc.item(&id), avant);
}

// ---------------------------------------------------------------- bornes

#[test]
fn bornes_du_pont_android() {
    let banc = Banc::nouveau();
    let id = banc.ops().creer_note(None, "n", 0, Vec::new()).unwrap();
    let tableau = |lignes: usize, colonnes: usize, cellule: &str| Block {
        genre: BlockType::Table,
        table: Some(TableData {
            rows: vec![vec![cellule.to_owned(); colonnes]; lignes],
            ..TableData::default()
        }),
        ..Block::default()
    };
    let refus: Vec<(&str, Vec<Block>)> = vec![
        ("blocs", vec![Block::default(); BLOCS_MAX + 1]),
        ("texte", vec![paragraphe(&"a".repeat(TEXTE_MAX + 1))]),
        // Compté en unités UTF-16 : 100 001 émojis = 200 002 unités.
        ("texte UTF-16", vec![paragraphe(&"😀".repeat(TEXTE_MAX / 2 + 1))]),
        ("lignes", vec![tableau(LIGNES_MAX + 1, 1, "")]),
        ("colonnes", vec![tableau(1, COLONNES_MAX + 1, "")]),
        ("cellule", vec![tableau(1, 1, &"c".repeat(CELLULE_MAX + 1))]),
        (
            "total",
            vec![paragraphe(&"t".repeat(TEXTE_MAX)); TOTAL_MAX / TEXTE_MAX + 1],
        ),
        ("total cellules", vec![tableau(201, 1, &"c".repeat(CELLULE_MAX))]),
    ];
    for (nom, blocs) in refus {
        assert!(
            matches!(
                banc.ops().ecrire_blocs(&id, blocs.clone()),
                Err(ErreurOperation::TropVolumineux { .. })
            ),
            "{nom}"
        );
        assert!(
            matches!(
                banc.ops().creer_note(None, "x", 0, blocs),
                Err(ErreurOperation::TropVolumineux { .. })
            ),
            "{nom}"
        );
    }
    assert_eq!(banc.nombre(), 1);
    // Juste aux bornes : accepté.
    verifier_bornes(&vec![Block::default(); BLOCS_MAX]).unwrap();
    verifier_bornes(&[paragraphe(&"a".repeat(TEXTE_MAX))]).unwrap();
    verifier_bornes(&[
        tableau(LIGNES_MAX, 1, ""),
        tableau(1, COLONNES_MAX, &"c".repeat(CELLULE_MAX)),
    ])
    .unwrap();
    verifier_bornes(&vec![paragraphe(&"t".repeat(TEXTE_MAX)); TOTAL_MAX / TEXTE_MAX]).unwrap();
}

// ---------------------------------------------------------------- déplacer

/// racine ─ A ─ B ─ note ; racine ─ C ; racine ─ note2
fn arbre(banc: &Banc) -> (String, String, String, String, String) {
    let ops = banc.ops();
    let a = ops.creer_dossier(None, "A", 0).unwrap();
    let b = ops.creer_dossier(Some(&a), "B", 0).unwrap();
    let note = ops.creer_note(Some(&b), "note", 0, Vec::new()).unwrap();
    let c = ops.creer_dossier(None, "C", 0).unwrap();
    let note2 = ops.creer_note(None, "note2", 0, Vec::new()).unwrap();
    (a, b, note, c, note2)
}

#[test]
fn deplacer_vers_un_dossier_ou_la_racine() {
    let banc = Banc::nouveau();
    let (a, b, note, c, _) = arbre(&banc);
    banc.ops().deplacer(&note, Some(&c)).unwrap();
    assert_eq!(banc.item(&note).parent_id.as_deref(), Some(c.as_str()));
    banc.ops().deplacer(&b, None).unwrap();
    assert_eq!(banc.item(&b).parent_id, None);
    banc.ops().deplacer(&b, Some(&a)).unwrap();
    assert_eq!(banc.item(&b).parent_id.as_deref(), Some(a.as_str()));

    // Même dossier : rien ne change, pas même la date.
    let avant = banc.item(&b);
    assert_eq!(
        banc.ops().deplacer(&b, Some(&a)).unwrap(),
        Deplacement::MemeEndroit
    );
    assert_eq!(banc.item(&b), avant);
}

#[test]
fn deplacer_refus() {
    let banc = Banc::nouveau();
    let (a, b, note, _, note2) = arbre(&banc);
    let ops = banc.ops();
    assert!(matches!(
        ops.deplacer(&note, Some("absent")),
        Err(ErreurOperation::Introuvable { .. })
    ));
    assert!(matches!(
        ops.deplacer(&note, Some(&note2)),
        Err(ErreurOperation::PasUnDossier { .. })
    ));
    assert!(matches!(
        ops.deplacer(&a, Some(&a)),
        Err(ErreurOperation::CibleInvalide)
    ));
    assert!(matches!(
        ops.deplacer(&a, Some(&b)),
        Err(ErreurOperation::CibleInvalide)
    ));

    // Coffres fermés : ni sortir, ni entrer (les cas ouverts sont dans protection/tests.rs).
    let cle = banc.coffre("coffre");
    banc.trousseau.ouvrir("coffre", cle);
    let protegee = ops.creer_note(Some("coffre"), "p", 0, Vec::new()).unwrap();
    banc.trousseau.fermer("coffre");
    assert!(matches!(
        ops.deplacer(&protegee, None),
        Err(ErreurOperation::SourceVerrouillee)
    ));
    assert!(matches!(
        ops.deplacer(&note2, Some("coffre")),
        Err(ErreurOperation::CibleVerrouillee)
    ));
    // Donnée bricolée : élément sans verrou dans un dossier protégé.
    banc.poser(vec![Item {
        id: "egare".into(),
        parent_id: Some("coffre".into()),
        ..Item::default()
    }]);
    assert!(matches!(
        ops.deplacer("egare", None),
        Err(ErreurOperation::SourceVerrouillee)
    ));
    assert_eq!(banc.item(&protegee).parent_id.as_deref(), Some("coffre"));
}

// ---------------------------------------------------------------- parcours

#[test]
fn enfants_et_descendants() {
    let banc = Banc::nouveau();
    let (a, b, note, c, note2) = arbre(&banc);
    let ids = |items: Vec<Item>| items.into_iter().map(|i| i.id).collect::<Vec<_>>();
    assert_eq!(
        ids(banc.ops().enfants(None).unwrap()),
        [a.clone(), c.clone(), note2]
    );
    assert_eq!(
        ids(banc.ops().enfants(Some(&a)).unwrap()),
        std::slice::from_ref(&b)
    );
    assert_eq!(ids(banc.ops().descendants(&a).unwrap()), [b, note.clone()]);
    assert!(banc.ops().descendants(&c).unwrap().is_empty());
    assert!(banc.ops().descendants(&note).unwrap().is_empty());
}

#[test]
fn un_cycle_ne_fait_pas_boucler() {
    let banc = Banc::nouveau();
    let dossier = |id: &str, parent: &str| Item {
        id: id.into(),
        parent_id: Some(parent.into()),
        genre: ItemType::Folder,
        ..Item::default()
    };
    banc.poser(vec![
        dossier("x", "z"),
        dossier("y", "x"),
        dossier("z", "y"),
        dossier("w", "w"),
    ]);
    let ids: Vec<String> = banc
        .ops()
        .descendants("x")
        .unwrap()
        .into_iter()
        .map(|i| i.id)
        .collect();
    assert_eq!(ids, ["y", "z"], "chacun une fois, jamais l'élément de départ");
    assert!(banc.ops().descendants("w").unwrap().is_empty());
    assert!(matches!(
        banc.ops().deplacer("x", Some("y")),
        Err(ErreurOperation::CibleInvalide)
    ));
}

// ---------------------------------------------------------------- notes temporaires

#[test]
fn purger_les_elements_expires() {
    let banc = Banc::nouveau();
    let racine = banc.magasin.emplacement().racine().to_path_buf();
    let png = chiffrement::depuis_base64(
        "iVBORw0KGgoAAAANSUhEUgAAAAIAAAACCAIAAAD91JpzAAAAFklEQVR42mN4ZummNbef4cuiRDW3YAAowgVyZneB9QAAAABJRU5ErkJggg==",
    )
    .unwrap();
    let image_seule = images::enregistrer_octets(&racine, &png, "image/png", 2, 2).unwrap();
    let image_partagee = images::enregistrer_octets(&racine, &png, "image/png", 2, 2).unwrap();
    let avec_images = |id: &str, ids: Vec<String>, expire: Option<i64>| Item {
        id: id.into(),
        expires_at: expire,
        image_ids: ids,
        ..Item::default()
    };
    banc.poser(vec![
        avec_images(
            "expiree",
            vec![image_seule.id.clone(), image_partagee.id.clone()],
            Some(1_000),
        ),
        avec_images("garde-image", vec![image_partagee.id.clone()], None),
        avec_images("future", Vec::new(), Some(5_000)),
        avec_images("pile", Vec::new(), Some(2_000)),
        Item {
            id: "dossier-expire".into(),
            genre: ItemType::Folder,
            expires_at: Some(10),
            ..Item::default()
        },
        Item {
            id: "dedans".into(),
            parent_id: Some("dossier-expire".into()),
            ..Item::default()
        },
    ]);
    banc.trousseau.ouvrir("dossier-expire", Cle::aleatoire());

    let retires = banc.ops().purger_expirees(2_000).unwrap();
    assert_eq!(retires, ["expiree", "pile", "dossier-expire", "dedans"]);
    let restants: Vec<String> = banc
        .magasin
        .lire()
        .unwrap()
        .iter()
        .map(|i| i.id.clone())
        .collect();
    assert_eq!(restants, ["garde-image", "future"]);
    assert!(
        !banc.trousseau.est_ouvert("dossier-expire"),
        "oublié du trousseau"
    );
    assert_eq!(
        images::lire_chiffre(&racine, &image_seule.id).unwrap(),
        None,
        "image orpheline effacée"
    );
    assert!(
        images::lire(&racine, &image_partagee).is_ok(),
        "image encore servie gardée"
    );

    assert!(banc.ops().purger_expirees(2_000).unwrap().is_empty());
}

/// La purge passe toutes les minutes : sans rien d'échu, elle n'écrit pas. Sinon la copie de
/// secours, réécrite avec l'état courant, ne garderait plus jamais l'état d'avant.
#[test]
fn purger_sans_rien_d_echu_n_ecrit_pas() {
    let banc = Banc::nouveau();
    for titre in ["avant", "après"] {
        banc.magasin
            .modifier(|base| {
                *base = vec![Item {
                    expires_at: Some(9_000),
                    ..crate::essais::note(titre)
                }];
                Ok::<_, ErreurMagasin>(())
            })
            .unwrap();
    }
    let lire = || {
        let e = banc.magasin.emplacement();
        (
            std::fs::read(e.donnees()).unwrap(),
            std::fs::read(e.secours()).unwrap(),
        )
    };
    let fichiers = lire();
    assert!(banc.ops().purger_expirees(2_000).unwrap().is_empty());
    assert!(
        lire() == fichiers,
        "copie de secours remplacée par l'état courant"
    );
}

#[test]
fn blancs_du_trim_de_kotlin() {
    // Parité avec `WebApi.nettoyerTitre` (`trim()` de Kotlin = `Character.isWhitespace ||
    // isSpaceChar`) : la propriété Unicode White_Space, sans U+0085, avec U+001C–U+001F.
    for code in 0..=0x10FFFFu32 {
        let Some(c) = char::from_u32(code) else {
            continue;
        };
        let attendu = (c.is_whitespace() && c != '\u{85}') || ('\u{1C}'..='\u{1F}').contains(&c);
        assert_eq!(blanc_kotlin(c), attendu, "U+{code:04X}");
    }
    assert_eq!(
        nettoyer_titre("\u{85}Titre\u{85}"),
        "\u{85}Titre\u{85}",
        "U+0085 conservé"
    );
    assert_eq!(
        nettoyer_titre("\u{A0}\u{2007}\u{202F}\u{3000} Titre\t\u{2028}\u{2029}"),
        "Titre"
    );
    assert_eq!(
        nettoyer_titre("\u{200B}Titre"),
        "\u{200B}Titre",
        "U+200B n'est pas un blanc"
    );
}

#[test]
fn ajouter_des_blocs_au_debut_ou_a_la_fin() {
    let banc = Banc::nouveau();
    let id = banc
        .ops()
        .creer_note(None, "n", 0, vec![paragraphe("milieu")])
        .unwrap();
    let avant = banc.item(&id);
    let fin = banc
        .ops()
        .ajouter_blocs(&id, vec![paragraphe("fin")], false)
        .unwrap();
    assert_eq!(fin.avant.as_ref(), Some(&avant));
    assert_eq!(fin.apres, banc.item(&id));
    banc.ops()
        .ajouter_blocs(&id, vec![paragraphe("début")], true)
        .unwrap();
    let textes: Vec<String> = banc.item(&id).blocks.into_iter().map(|b| b.text).collect();
    assert_eq!(textes, ["début", "milieu", "fin"]);

    // Bornes sur le contenu obtenu : rien ne change.
    let avant = banc.item(&id);
    assert!(matches!(
        banc.ops()
            .ajouter_blocs(&id, vec![Block::default(); BLOCS_MAX], false),
        Err(ErreurOperation::TropVolumineux { .. })
    ));
    assert_eq!(banc.item(&id), avant);

    // Note protégée : chiffrée si ouverte, refusée si fermée.
    let cle = banc.coffre("coffre");
    banc.trousseau.ouvrir("coffre", cle);
    let secrete = banc
        .ops()
        .creer_note(Some("coffre"), "s", 0, vec![paragraphe("un")])
        .unwrap();
    banc.ops()
        .ajouter_blocs(&secrete, vec![paragraphe("deux inventé")], false)
        .unwrap();
    assert!(!banc.texte_brut().contains("deux inventé"));
    let blocs = banc.trousseau.blocs_de(&banc.item(&secrete)).unwrap();
    assert_eq!(blocs.len(), 2);
    banc.trousseau.fermer("coffre");
    assert!(matches!(
        banc.ops().ajouter_blocs(&secrete, vec![paragraphe("x")], false),
        Err(ErreurOperation::Verrouille)
    ));
    let dossier = banc.ops().creer_dossier(None, "d", 0).unwrap();
    assert!(matches!(
        banc.ops().ajouter_blocs(&dossier, vec![paragraphe("x")], false),
        Err(ErreurOperation::PasUneNote { .. })
    ));
}

// ---------------------------------------------------------------- remplacer le texte

fn gras(start: i32, end: i32) -> StyleSpan {
    StyleSpan {
        start,
        end,
        color_index: None,
        size_step: 0,
        bold: true,
        italic: false,
        underline: false,
        strike: false,
        highlight: None,
        position: 0,
        taille_pt: None,
        code: false,
        mono: false,
        majuscules: false,
        extra: Default::default(),
    }
}

#[test]
fn remplacer_dans_un_texte_recale_les_portions() {
    // « un chat, un CHAT » ; « chat » en gras deux fois.
    let texte = "un chat, un CHAT";
    let spans = [gras(3, 7), gras(12, 16)];
    let (nouveau, portions, n) = remplacer_dans_texte(texte, &spans, "chat", "félin 🐈", usize::MAX, false);
    assert_eq!((nouveau.as_str(), n), ("un félin 🐈, un félin 🐈", 2));
    // « félin 🐈 » fait 8 unités UTF-16 : le gras qui couvrait le mot couvre son remplaçant.
    assert_eq!(portions, [gras(3, 11), gras(16, 24)]);

    // Portion qui déborde : recalée.
    let (nouveau, portions, n) =
        remplacer_dans_texte("ab chat cd", &[gras(0, 10)], "chat", "x", usize::MAX, true);
    assert_eq!((nouveau.as_str(), n), ("ab x cd", 1));
    assert_eq!(portions, [gras(0, 7)]);
    // Portion après l'occurrence : décalée.
    let (_, portions, _) = remplacer_dans_texte(
        "chat et chien",
        &[gras(8, 13)],
        "chat",
        "loup-garou",
        usize::MAX,
        true,
    );
    assert_eq!(portions, [gras(14, 19)]);

    // Casse respectée, première occurrence seulement, sans chevauchement.
    assert_eq!(
        remplacer_dans_texte("Chat chat", &[], "chat", "x", usize::MAX, true).2,
        1
    );
    assert_eq!(
        remplacer_dans_texte("chat chat", &[], "chat", "x", 1, true).0,
        "x chat"
    );
    assert_eq!(
        remplacer_dans_texte("aaaa", &[], "aa", "b", usize::MAX, true).0,
        "bb"
    );
    assert_eq!(
        remplacer_dans_texte("ÉTÉ", &[], "été", "hiver", usize::MAX, false).0,
        "hiver"
    );
    assert_eq!(
        remplacer_dans_texte("rien", &[], "x", "y", usize::MAX, false).2,
        0
    );
}

#[test]
fn remplacer_dans_une_note_cellules_comprises() {
    let banc = Banc::nouveau();
    let tableau = Block {
        genre: BlockType::Table,
        table: Some(TableData {
            rows: vec![
                vec!["Ville".into(), "Paris".into()],
                vec!["paris".into(), "Lyon".into()],
            ],
            cell_spans: [(TableData::cle_cellule(0, 1), vec![gras(0, 5)])]
                .into_iter()
                .collect(),
            ..TableData::default()
        }),
        ..Block::default()
    };
    let id = banc
        .ops()
        .creer_note(None, "n", 0, vec![paragraphe("Paris, paris"), tableau])
        .unwrap();
    let avant = banc.item(&id);
    let (n, modification) = banc
        .ops()
        .remplacer_texte(&id, "paris", "Rome", true, false)
        .unwrap();
    assert_eq!(n, 4);
    let modification = modification.unwrap();
    assert_eq!(modification.avant.as_ref(), Some(&avant));
    let note = banc.item(&id);
    assert_eq!(modification.apres, note);
    assert_eq!(note.blocks[0].text, "Rome, Rome");
    let table = note.blocks[1].table.as_ref().unwrap();
    assert_eq!(table.rows, [vec!["Ville", "Rome"], vec!["Rome", "Lyon"]]);
    assert_eq!(table.cell_spans[&TableData::cle_cellule(0, 1)], [gras(0, 4)]);

    // Première seulement, casse respectée.
    let (n, _) = banc
        .ops()
        .remplacer_texte(&id, "Rome", "Paris", false, true)
        .unwrap();
    assert_eq!(n, 1);
    assert_eq!(banc.item(&id).blocks[0].text, "Paris, Rome");

    // Aucune occurrence : rien n'est écrit (fichier inchangé).
    let brut = banc.texte_brut();
    assert_eq!(
        banc.ops()
            .remplacer_texte(&id, "Berlin", "x", true, false)
            .unwrap(),
        (0, None)
    );
    assert_eq!(banc.texte_brut(), brut);
    // Remplacé par lui-même : compté, mais rien n'est écrit.
    assert_eq!(
        banc.ops()
            .remplacer_texte(&id, "Rome", "Rome", true, true)
            .unwrap(),
        (3, None)
    );
    assert_eq!(banc.texte_brut(), brut);

    // Bornes, note fermée, dossier.
    assert!(matches!(
        banc.ops()
            .remplacer_texte(&id, "Paris", &"a".repeat(TEXTE_MAX), true, true),
        Err(ErreurOperation::TropVolumineux { .. })
    ));
    let cle = banc.coffre("coffre");
    banc.trousseau.ouvrir("coffre", cle);
    let secrete = banc
        .ops()
        .creer_note(Some("coffre"), "s", 0, vec![paragraphe("secret inventé")])
        .unwrap();
    assert_eq!(
        banc.ops()
            .remplacer_texte(&secrete, "secret", "mystère", true, true)
            .unwrap()
            .0,
        1
    );
    assert!(!banc.texte_brut().contains("mystère"));
    banc.trousseau.fermer("coffre");
    assert!(matches!(
        banc.ops().remplacer_texte(&secrete, "x", "y", true, true),
        Err(ErreurOperation::Verrouille)
    ));
    let dossier = banc.ops().creer_dossier(None, "d", 0).unwrap();
    assert!(matches!(
        banc.ops().remplacer_texte(&dossier, "x", "y", true, true),
        Err(ErreurOperation::PasUneNote { .. })
    ));
}

// ---------------------------------------------------------------- D-028

/// Une note en clair égarée dans un coffre (données anciennes incohérentes) : y écrire la fait
/// chiffrer si le coffre est ouvert ; fermé, l'écriture est refusée plutôt que d'y laisser du
/// clair neuf.
#[test]
fn ecrire_dans_une_note_en_clair_egaree_dans_un_coffre() {
    let banc = Banc::nouveau();
    let cle = banc.coffre("coffre");
    banc.poser(vec![Item {
        id: "egaree".into(),
        parent_id: Some("coffre".into()),
        genre: ItemType::Note,
        title: "Égarée".into(),
        blocks: vec![paragraphe("clair inventé")],
        ..Item::default()
    }]);
    let brut = banc.texte_brut();
    assert!(matches!(
        banc.ops()
            .ajouter_blocs("egaree", vec![paragraphe("ajout")], false),
        Err(ErreurOperation::Coffre(ErreurCoffre::CoffreFerme { .. }))
    ));
    assert!(matches!(
        banc.ops().remplacer_texte("egaree", "clair", "autre", true, true),
        Err(ErreurOperation::Coffre(ErreurCoffre::CoffreFerme { .. }))
    ));
    assert_eq!(banc.texte_brut(), brut, "rien d'écrit");

    banc.trousseau.ouvrir("coffre", cle);
    let modification = banc
        .ops()
        .ajouter_blocs("egaree", vec![paragraphe("ajout inventé")], false)
        .unwrap();
    let note = banc.item("egaree");
    assert_eq!(modification.apres, note, "l'après rendu est l'état écrit");
    assert_eq!(note.lock_owner_id.as_deref(), Some("coffre"));
    assert!(note.encrypted.is_some() && note.blocks.is_empty());
    assert!(!banc.texte_brut().contains("ajout inventé"));
    let blocs = banc.trousseau.blocs_de(&note).unwrap();
    assert_eq!(blocs.len(), 2);
}

// ---------------------------------------------------------------- notes rapides (FR-050)

#[test]
fn ajouter_des_lignes_a_la_fin() {
    let banc = Banc::nouveau();
    let id = banc
        .ops()
        .creer_note(None, "n", 0, vec![paragraphe("première")])
        .unwrap();
    let modification = banc.ops().ajouter_lignes(&id, "deux\r\ntrois").unwrap();
    assert_eq!(modification.apres, banc.item(&id));
    assert_eq!(banc.item(&id).blocks.len(), 1);
    assert_eq!(banc.item(&id).blocks[0].text, "première\ndeux\ntrois");

    // Dernier bloc qui n'est pas un paragraphe : nouveau paragraphe.
    let liste = Block {
        genre: BlockType::Bullet,
        text: "a".into(),
        ..Block::default()
    };
    let id = banc.ops().creer_note(None, "l", 0, vec![liste]).unwrap();
    banc.ops().ajouter_lignes(&id, "suite").unwrap();
    let blocs = banc.item(&id).blocks;
    assert_eq!(
        (blocs.len(), blocs[1].genre.clone(), blocs[1].text.as_str()),
        (2, BlockType::Text, "suite")
    );

    // Bornes, dossier.
    assert!(matches!(
        banc.ops().ajouter_lignes(&id, &"x".repeat(TEXTE_MAX + 1)),
        Err(ErreurOperation::TropVolumineux { .. })
    ));
    let dossier = banc.ops().creer_dossier(None, "d", 0).unwrap();
    assert!(matches!(
        banc.ops().ajouter_lignes(&dossier, "x"),
        Err(ErreurOperation::PasUneNote { .. })
    ));
}

#[test]
fn creer_une_note_rapide_rendue() {
    let banc = Banc::nouveau();
    let note = banc
        .ops()
        .creer_note_rapide_rendue("Titre inventé\nligne 2")
        .unwrap();
    assert_eq!(note, banc.item(&note.id));
    assert_eq!(note.title, "Titre inventé");
    assert_eq!(note.blocks.len(), 1);
    assert_eq!(note.blocks[0].text, "ligne 2");
    assert_eq!(note.parent_id, Some(banc.ops().dossier_rapide().unwrap()));
    // Même règle que `creer_note_rapide` : un texte vide donne une note sans titre ni bloc.
    let vide = banc.ops().creer_note_rapide_rendue("").unwrap();
    let reference = banc.item(&banc.ops().creer_note_rapide("").unwrap());
    assert_eq!(
        (vide.title.as_str(), vide.blocks.len()),
        (reference.title.as_str(), reference.blocks.len())
    );
}

// ---------------------------------------------------------------- modifier_contenu (FR-069)

#[test]
fn modifier_le_contenu_par_une_transformation() {
    let banc = Banc::nouveau();
    let id = banc
        .ops()
        .creer_note(None, "n", 0, vec![paragraphe("texte")])
        .unwrap();
    let IssueContenu::Ecrit(n, modification) = banc
        .ops()
        .modifier_contenu(&id, |blocs| {
            blocs[0].text.push_str(" inventé");
            Ok(Some(blocs.len()))
        })
        .unwrap()
    else {
        panic!("la note devait être écrite");
    };
    assert_eq!(n, 1);
    assert_eq!(modification.apres, banc.item(&id));
    assert_eq!(banc.item(&id).blocks[0].text, "texte inventé");

    // Rien à faire, demande sans effet, ou refus : aucun fichier réécrit, `updatedAt` intact.
    let brut = banc.texte_brut();
    let avant = banc.item(&id);
    assert_eq!(
        banc.ops().modifier_contenu(&id, |_| Ok(None::<()>)).unwrap(),
        IssueContenu::RienAFaire
    );
    assert_eq!(
        banc.ops()
            .modifier_contenu(&id, |blocs| {
                // Changé puis remis : les blocs finaux sont identiques.
                blocs[0].text.push('!');
                blocs[0].text.pop();
                Ok(Some(7))
            })
            .unwrap(),
        IssueContenu::Inchange(7)
    );
    assert_eq!(banc.item(&id), avant);
    assert!(matches!(
        banc.ops().modifier_contenu(&id, |_| Err::<Option<()>, _>(ErreurOperation::Demande { raison: "non".into() })),
        Err(ErreurOperation::Demande { raison }) if raison == "non"
    ));
    assert_eq!(banc.texte_brut(), brut);

    // Bornes, note fermée.
    assert!(matches!(
        banc.ops().modifier_contenu(&id, |blocs| {
            blocs[0].text = "a".repeat(TEXTE_MAX + 1);
            Ok(Some(()))
        }),
        Err(ErreurOperation::TropVolumineux { .. })
    ));
    let cle = banc.coffre("coffre");
    banc.trousseau.ouvrir("coffre", cle);
    let secrete = banc
        .ops()
        .creer_note(Some("coffre"), "s", 0, vec![paragraphe("secret")])
        .unwrap();
    banc.trousseau.fermer("coffre");
    assert!(matches!(
        banc.ops().modifier_contenu(&secrete, |_| Ok(Some(()))),
        Err(ErreurOperation::Verrouille)
    ));
}

/// Clé ouverte avant un changement de mot de passe fait ailleurs (synchronisation, autre
/// fenêtre) : écrire avec elle rendrait la note illisible pour toujours. Le coffre compte comme
/// fermé, rien n'est écrit, et le mot de passe est de nouveau demandé.
#[test]
fn cle_perimee_rien_ne_s_ecrit_et_le_coffre_se_referme() {
    let banc = Banc::nouveau();
    let cle = banc.coffre("f");
    banc.trousseau.ouvrir("f", cle);
    let note = banc
        .ops()
        .creer_note(Some("f"), "Avant", 0, vec![paragraphe("x")])
        .unwrap();
    let origine = crate::rapide::VersionRapide::de(&banc.item(&note), &banc.trousseau).unwrap();
    let perimee = Cle::aleatoire();
    let perimer = || banc.trousseau.ouvrir("f", perimee.clone());
    let avant = banc.texte_brut();

    perimer();
    let cree = banc
        .ops()
        .creer_note(Some("f"), "Après", 0, vec![paragraphe("y")]);
    assert!(
        matches!(cree, Err(ErreurOperation::DossierVerrouille)),
        "{cree:?}"
    );
    assert!(!banc.trousseau.est_ouvert("f"));

    let refusee = |r: Result<(), ErreurOperation>| {
        assert!(
            matches!(
                r,
                Err(ErreurOperation::Verrouille | ErreurOperation::Acces(ErreurAcces::Verrouille))
            ),
            "{r:?}"
        );
        assert!(!banc.trousseau.est_ouvert("f"));
    };
    perimer();
    refusee(banc.ops().ecrire_blocs(&note, vec![paragraphe("y")]));
    perimer();
    refusee(banc.ops().ecrire_note_rapide(&note, vec![paragraphe("y")]));
    perimer();
    refusee(
        banc.ops()
            .enregistrer_page(&note, vec![paragraphe("y")], &origine, false)
            .map(|_| ()),
    );
    assert_eq!(banc.texte_brut(), avant);
}
