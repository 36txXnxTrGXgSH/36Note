use super::*;
use crate::chiffrement::vecteurs::{lire, texte};
use crate::chiffrement::{ITERATIONS, JETON_CONTROLE, TAILLE_SEL, en_base64};
use crate::essais::{DossierTemporaire, note};
use crate::magasin::{Emplacement, ErreurMagasin, Magasin};
use crate::modele::{BlockType, ItemType};
use crate::trousseau::Trousseau;

const MOT_DE_PASSE: &str = "coffre-protection-invente";
const AUTRE_MOT_DE_PASSE: &str = "autre-coffre-invente";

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

    fn items(&self) -> Vec<Item> {
        self.magasin.lire().unwrap().to_vec()
    }

    fn item(&self, id: &str) -> Item {
        self.items().into_iter().find(|i| i.id == id).unwrap()
    }

    /// Ajoute des éléments tels quels.
    fn poser(&self, items: Vec<Item>) {
        self.magasin
            .modifier(|base| {
                base.extend(items);
                Ok::<_, ErreurMagasin>(())
            })
            .unwrap();
    }

    /// Modifie un élément tel quel (données bricolées).
    fn bricoler(&self, id: &str, f: impl FnOnce(&mut Item)) {
        self.magasin
            .modifier(|base| {
                f(base.iter_mut().find(|i| i.id == id).unwrap());
                Ok::<_, ErreurMagasin>(())
            })
            .unwrap();
    }

    fn dossier(&self, id: &str, parent: Option<&str>) {
        self.poser(vec![Item {
            id: id.into(),
            parent_id: parent.map(str::to_owned),
            genre: ItemType::Folder,
            title: format!("Dossier {id}"),
            ..Item::default()
        }]);
    }

    fn note(&self, id: &str, parent: Option<&str>) {
        self.poser(vec![Item {
            id: id.into(),
            parent_id: parent.map(str::to_owned),
            ..note(&format!("note {id}"))
        }]);
    }

    /// Contenu en clair d'une note, par le trousseau (coffre ouvert exigé).
    fn texte(&self, id: &str) -> String {
        let blocs = self.trousseau.blocs_de(&self.item(id)).expect("contenu lisible");
        blocs
            .iter()
            .map(|b| b.text.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Protège `id` avec un verrou à un seul tour PBKDF2 (rapide), via la vraie opération.
    fn proteger(&self, id: &str, mot_de_passe: &str, sel: u8) -> Cle {
        let (verrou, cle) = verrou(mot_de_passe, sel);
        self.ops().proteger_avec(id, verrou, cle.clone()).unwrap();
        cle
    }
}

/// Verrou inventé à un seul tour PBKDF2, et sa clé.
fn verrou(mot_de_passe: &str, sel: u8) -> (LockInfo, Cle) {
    let sel = [sel; TAILLE_SEL];
    let cle = chiffrement::deriver_cle(mot_de_passe, &sel, 1);
    let verrou = LockInfo {
        salt: en_base64(&sel),
        check: chiffrement::chiffrer_texte(&cle, JETON_CONTROLE).unwrap(),
        biometric: None,
        auto_relock: false,
        iterations: 1,
        extra: Default::default(),
    };
    (verrou, cle)
}

fn attendu(id: &str) -> String {
    format!("Texte de « note {id} ».")
}

fn dechiffre_avec(cle: &Cle, item: &Item) -> Option<Vec<Block>> {
    decoder(cle, item.encrypted.as_deref()?)
}

fn est_refus_indechiffrable(r: Result<impl std::fmt::Debug, ErreurOperation>) -> bool {
    matches!(
        r,
        Err(ErreurOperation::Coffre(ErreurCoffre::CoffreIncoherent {
            raison: Incoherence::Indechiffrable,
            ..
        }))
    )
}

/// Dossier `f` (note `a`, sous-dossier `g` avec la note `b`, sous-coffre `s` à lui avec la note
/// `c`), et la note `libre` à la racine.
fn arbre(banc: &Banc) -> Cle {
    banc.dossier("f", None);
    banc.note("a", Some("f"));
    banc.dossier("g", Some("f"));
    banc.note("b", Some("g"));
    banc.dossier("s", Some("f"));
    banc.note("c", Some("s"));
    banc.note("libre", None);
    banc.proteger("s", AUTRE_MOT_DE_PASSE, 2)
}

// ---------------------------------------------------------------- poser

#[test]
fn proteger_une_note() {
    let banc = Banc::nouveau();
    banc.note("n", None);
    let cle = banc.proteger("n", MOT_DE_PASSE, 1);
    let n = banc.item("n");
    assert!(n.lock.is_some());
    assert_eq!(n.lock_owner_id.as_deref(), Some("n"));
    assert!(n.blocks.is_empty());
    assert_eq!(dechiffre_avec(&cle, &n).unwrap()[0].text, attendu("n"));
    // Le coffre est ouvert, et le texte n'est plus en clair dans le fichier.
    assert!(banc.trousseau.est_ouvert("n"));
    let brut = std::fs::read_to_string(banc.magasin.emplacement().donnees()).unwrap();
    assert!(!brut.contains("Texte de"));
}

#[test]
fn proteger_un_dossier_laisse_les_sous_coffres_intacts() {
    let banc = Banc::nouveau();
    let cle_s = arbre(&banc);
    let c_avant = banc.item("c");
    let s_avant = banc.item("s");
    let cle_f = banc.proteger("f", MOT_DE_PASSE, 1);

    for id in ["f", "a", "g", "b"] {
        assert_eq!(banc.item(id).lock_owner_id.as_deref(), Some("f"), "{id}");
    }
    for id in ["a", "b"] {
        assert_eq!(
            dechiffre_avec(&cle_f, &banc.item(id)).unwrap()[0].text,
            attendu(id)
        );
    }
    assert!(banc.item("g").lock.is_none());
    // Le sous-coffre et sa note : rien n'a bougé.
    assert_eq!(banc.item("s"), s_avant);
    assert_eq!(banc.item("c"), c_avant);
    assert_eq!(
        dechiffre_avec(&cle_s, &banc.item("c")).unwrap()[0].text,
        attendu("c")
    );
    // Hors du dossier : rien non plus.
    assert!(banc.item("libre").lock_owner_id.is_none());
    assert_eq!(banc.texte("a"), attendu("a"));
}

#[test]
fn proteger_refus() {
    let banc = Banc::nouveau();
    arbre(&banc);
    let ops = banc.ops();
    // Porteur de son propre verrou, ou dans un coffre.
    assert!(matches!(
        ops.proteger("s", "x", false),
        Err(ErreurOperation::Protege)
    ));
    assert!(matches!(
        ops.proteger("c", "x", false),
        Err(ErreurOperation::Protege)
    ));
    let (v, c) = verrou("x", 3);
    assert!(matches!(
        ops.proteger_avec("c", v, c),
        Err(ErreurOperation::Protege)
    ));
    assert!(matches!(
        ops.proteger("a", "", false),
        Err(ErreurOperation::MotDePasseVide)
    ));
    assert!(matches!(
        ops.proteger("absent", "x", false),
        Err(ErreurOperation::Introuvable { .. })
    ));
    // Donnée bricolée : note en clair rangée dans le sous-coffre, sans renvoi.
    banc.note("egaree", Some("s"));
    let (v, c) = verrou("x", 3);
    assert!(matches!(
        ops.proteger_avec("egaree", v, c),
        Err(ErreurOperation::Protege)
    ));
}

#[test]
fn proteger_avec_un_vrai_verrou_puis_ouvrir_et_fermer() {
    let banc = Banc::nouveau();
    banc.note("n", None);
    let ops = banc.ops();
    ops.proteger("n", MOT_DE_PASSE, true).unwrap();
    let verrou = banc.item("n").lock.unwrap();
    assert_eq!(verrou.iterations, ITERATIONS as i32);
    assert_eq!(ITERATIONS, 210_000);
    assert!(verrou.auto_relock);
    assert!(verrou.biometric.is_none());
    assert_eq!(banc.texte("n"), attendu("n"));

    ops.fermer("n");
    assert!(banc.trousseau.est_verrouille(&banc.item("n")));
    assert!(matches!(
        ops.ouvrir("n", AUTRE_MOT_DE_PASSE),
        Err(ErreurOperation::Acces(ErreurAcces::MotDePasseIncorrect))
    ));
    assert!(!banc.trousseau.est_ouvert("n"));
    ops.ouvrir("n", MOT_DE_PASSE).unwrap();
    assert_eq!(banc.texte("n"), attendu("n"));
    banc.note("clair", None);
    assert!(matches!(
        ops.ouvrir("clair", "x"),
        Err(ErreurOperation::PasProtege)
    ));

    ops.definir_reverrouillage_auto("n", false).unwrap();
    assert!(!banc.item("n").lock.unwrap().auto_relock);
    assert!(matches!(
        ops.definir_reverrouillage_auto("clair", true),
        Err(ErreurOperation::PasProtege)
    ));
}

#[test]
fn la_biometrie_est_recopiee_telle_quelle() {
    let banc = Banc::nouveau();
    arbre(&banc);
    banc.bricoler("s", |s| {
        if let Some(v) = s.lock.as_mut() {
            v.biometric = Some("charge-biometrique-factice".into());
        }
    });
    banc.proteger("f", MOT_DE_PASSE, 1);
    banc.ops().deplacer("s", None).unwrap();
    banc.ops().deplacer("s", Some("g")).unwrap();
    banc.ops().retirer_protection("f").unwrap();
    assert_eq!(
        banc.item("s").lock.unwrap().biometric.as_deref(),
        Some("charge-biometrique-factice")
    );
}

// ---------------------------------------------------------------- retirer

#[test]
fn retirer_la_protection_remet_en_clair() {
    let banc = Banc::nouveau();
    let cle_s = arbre(&banc);
    banc.proteger("f", MOT_DE_PASSE, 1);
    let c_avant = banc.item("c");
    banc.ops().retirer_protection("f").unwrap();

    for id in ["f", "a", "g", "b"] {
        let item = banc.item(id);
        assert!(
            item.lock.is_none() && item.lock_owner_id.is_none() && item.encrypted.is_none(),
            "{id}"
        );
    }
    assert_eq!(banc.item("a").blocks[0].text, attendu("a"));
    assert_eq!(banc.item("b").blocks[0].text, attendu("b"));
    assert_eq!(banc.item("c"), c_avant);
    assert_eq!(
        dechiffre_avec(&cle_s, &banc.item("c")).unwrap()[0].text,
        attendu("c")
    );
    assert!(!banc.trousseau.est_ouvert("f"));
    assert!(banc.trousseau.est_ouvert("s"));
}

#[test]
fn retirer_la_protection_refus() {
    let banc = Banc::nouveau();
    arbre(&banc);
    banc.proteger("f", MOT_DE_PASSE, 1);
    banc.note("n", None);
    banc.proteger("n", MOT_DE_PASSE, 4);
    let ops = banc.ops();
    ops.fermer("f");
    ops.fermer("n");
    let avant = banc.items();
    assert!(matches!(
        ops.retirer_protection("f"),
        Err(ErreurOperation::DossierVerrouille)
    ));
    assert!(matches!(
        ops.retirer_protection("n"),
        Err(ErreurOperation::Verrouille)
    ));
    assert!(matches!(
        ops.retirer_protection("libre"),
        Err(ErreurOperation::PasProtege)
    ));
    assert!(matches!(
        ops.retirer_protection("a"),
        Err(ErreurOperation::PasProtege)
    ));
    // Une clé périmée (mot de passe changé ailleurs) compte comme un coffre fermé.
    let (_, perimee) = verrou("ancien", 9);
    banc.trousseau.ouvrir("f", perimee);
    assert!(matches!(
        ops.retirer_protection("f"),
        Err(ErreurOperation::DossierVerrouille)
    ));
    assert_eq!(banc.items(), avant);
}

#[test]
fn retirer_un_verrou_range_dans_un_autre_coffre_y_rechiffre() {
    let banc = Banc::nouveau();
    banc.dossier("p", None);
    banc.note("n", None);
    let cle_p = banc.proteger("p", MOT_DE_PASSE, 1);
    banc.proteger("n", AUTRE_MOT_DE_PASSE, 2);
    banc.ops().deplacer("n", Some("p")).unwrap();
    assert_eq!(banc.item("n").lock_owner_id.as_deref(), Some("n"));

    // Coffre englobant fermé : refus, rien d'écrit.
    banc.ops().fermer("p");
    let avant = banc.items();
    assert!(matches!(
        banc.ops().retirer_protection("n"),
        Err(ErreurOperation::Coffre(ErreurCoffre::CoffreFerme { .. }))
    ));
    assert_eq!(banc.items(), avant);

    banc.trousseau.ouvrir("p", cle_p.clone());
    banc.ops().retirer_protection("n").unwrap();
    let n = banc.item("n");
    assert!(n.lock.is_none());
    assert_eq!(n.lock_owner_id.as_deref(), Some("p"));
    assert_eq!(dechiffre_avec(&cle_p, &n).unwrap()[0].text, attendu("n"));
}

// ---------------------------------------------------------------- changer

#[test]
fn changer_le_mot_de_passe_rechiffre_tout() {
    let banc = Banc::nouveau();
    let cle_s = arbre(&banc);
    let ancienne = banc.proteger("f", MOT_DE_PASSE, 1);
    banc.bricoler("f", |f| {
        if let Some(v) = f.lock.as_mut() {
            v.auto_relock = true;
            v.biometric = Some("charge-biometrique-factice".into());
            v.extra.insert("champFutur".into(), serde_json::json!(7));
        }
    });
    let c_avant = banc.item("c");
    let (neuf, nouvelle) = verrou(AUTRE_MOT_DE_PASSE, 5);
    banc.ops()
        .changer_verrou("f", &ancienne, neuf.clone(), nouvelle.clone())
        .unwrap();

    let verrou_f = banc.item("f").lock.unwrap();
    assert_eq!(verrou_f.salt, neuf.salt);
    assert!(verrou_f.auto_relock);
    assert!(verrou_f.biometric.is_none());
    assert_eq!(verrou_f.extra.get("champFutur"), Some(&serde_json::json!(7)));
    for id in ["a", "b"] {
        let item = banc.item(id);
        assert_eq!(item.lock_owner_id.as_deref(), Some("f"));
        assert_eq!(dechiffre_avec(&nouvelle, &item).unwrap()[0].text, attendu(id));
        assert!(dechiffre_avec(&ancienne, &item).is_none());
    }
    assert_eq!(banc.item("g").lock_owner_id.as_deref(), Some("f"));
    assert_eq!(banc.item("c"), c_avant);
    assert!(dechiffre_avec(&cle_s, &banc.item("c")).is_some());
    // Le trousseau tient la nouvelle clé : le contenu se relit.
    assert_eq!(banc.texte("b"), attendu("b"));

    // L'ancienne clé n'ouvre plus rien.
    let (neuf, nouvelle) = verrou("encore", 6);
    assert!(matches!(
        banc.ops().changer_verrou("f", &ancienne, neuf, nouvelle),
        Err(ErreurOperation::Acces(ErreurAcces::MotDePasseIncorrect))
    ));
}

#[test]
fn changer_le_mot_de_passe_par_l_operation_publique() {
    let banc = Banc::nouveau();
    banc.note("n", None);
    banc.proteger("n", MOT_DE_PASSE, 1);
    let ops = banc.ops();
    assert!(matches!(
        ops.changer_mot_de_passe("n", "faux", "nouveau-invente"),
        Err(ErreurOperation::Acces(ErreurAcces::MotDePasseIncorrect))
    ));
    assert!(matches!(
        ops.changer_mot_de_passe("n", MOT_DE_PASSE, ""),
        Err(ErreurOperation::MotDePasseVide)
    ));
    banc.note("clair", None);
    assert!(matches!(
        ops.changer_mot_de_passe("clair", "x", "y"),
        Err(ErreurOperation::PasProtege)
    ));
    // L'ancien mot de passe suffit, même coffre fermé.
    ops.fermer("n");
    ops.changer_mot_de_passe("n", MOT_DE_PASSE, "nouveau-invente")
        .unwrap();
    assert_eq!(banc.item("n").lock.unwrap().iterations, ITERATIONS as i32);
    assert_eq!(banc.texte("n"), attendu("n"));
    ops.fermer("n");
    assert!(ops.ouvrir("n", MOT_DE_PASSE).is_err());
}

// ---------------------------------------------------------------- injection d'erreur

/// Une note au contenu abîmé au milieu du sous-arbre : l'opération entière est refusée et rien
/// n'est écrit, aucune note n'est à moitié convertie.
#[test]
fn un_echec_au_milieu_ne_laisse_rien_a_moitie_converti() {
    let banc = Banc::nouveau();
    arbre(&banc);
    banc.note("z", Some("f"));
    let cle_f = banc.proteger("f", MOT_DE_PASSE, 1);
    // `b` est au milieu : `a` avant lui, `z` après, dans l'ordre du fichier.
    let (_, intruse) = verrou("intrus", 8);
    let charge = encoder_blocs(&intruse, &[]).unwrap();
    banc.bricoler("b", |b| b.encrypted = Some(charge));
    banc.dossier("dehors", None);
    banc.dossier("p", None);
    banc.proteger("p", AUTRE_MOT_DE_PASSE, 3);
    let avant = banc.items();

    assert!(est_refus_indechiffrable(banc.ops().retirer_protection("f")));
    assert_eq!(banc.items(), avant);
    let (neuf, nouvelle) = verrou("neuf", 7);
    assert!(est_refus_indechiffrable(
        banc.ops().changer_verrou("f", &cle_f, neuf, nouvelle)
    ));
    assert_eq!(banc.items(), avant);
    assert!(est_refus_indechiffrable(banc.ops().deplacer("g", Some("dehors"))));
    assert!(est_refus_indechiffrable(banc.ops().deplacer("g", Some("p"))));
    assert_eq!(banc.items(), avant);
    // Le reste du coffre se lit toujours.
    assert_eq!(banc.texte("a"), attendu("a"));
    assert_eq!(banc.texte("z"), attendu("z"));
}

// ---------------------------------------------------------------- déplacer (moveItem)

#[test]
fn deplacer_cas_refuses_et_meme_endroit() {
    let banc = Banc::nouveau();
    arbre(&banc);
    let ops = banc.ops();
    // NOT_FOUND
    assert!(matches!(
        ops.deplacer("absent", None),
        Err(ErreurOperation::Introuvable { .. })
    ));
    // INVALID_TARGET : lui-même, un descendant, pas un dossier, cible absente.
    assert!(matches!(
        ops.deplacer("f", Some("f")),
        Err(ErreurOperation::CibleInvalide)
    ));
    assert!(matches!(
        ops.deplacer("f", Some("g")),
        Err(ErreurOperation::CibleInvalide)
    ));
    assert!(matches!(
        ops.deplacer("libre", Some("a")),
        Err(ErreurOperation::PasUnDossier { .. })
    ));
    assert!(matches!(
        ops.deplacer("libre", Some("absent")),
        Err(ErreurOperation::Introuvable { .. })
    ));
    // SAME_PLACE
    let avant = banc.items();
    assert_eq!(ops.deplacer("a", Some("f")).unwrap(), Deplacement::MemeEndroit);
    assert_eq!(ops.deplacer("libre", None).unwrap(), Deplacement::MemeEndroit);
    assert_eq!(banc.items(), avant);
}

#[test]
fn deplacer_depuis_ou_vers_un_coffre_ferme() {
    let banc = Banc::nouveau();
    arbre(&banc);
    banc.proteger("f", MOT_DE_PASSE, 1);
    banc.dossier("dehors", None);
    banc.note("n", None);
    banc.proteger("n", "note-a-elle", 4);
    let ops = banc.ops();
    ops.fermer("f");
    let avant = banc.items();
    // LOCKED_SOURCE : élément du coffre, et porteur rangé dans un coffre fermé.
    assert!(matches!(
        ops.deplacer("a", None),
        Err(ErreurOperation::SourceVerrouillee)
    ));
    assert!(matches!(
        ops.deplacer("g", Some("dehors")),
        Err(ErreurOperation::SourceVerrouillee)
    ));
    assert!(matches!(
        ops.deplacer("s", None),
        Err(ErreurOperation::SourceVerrouillee)
    ));
    // … même vers un autre dossier du même coffre.
    assert!(matches!(
        ops.deplacer("a", Some("g")),
        Err(ErreurOperation::SourceVerrouillee)
    ));
    // LOCKED_TARGET, pour un élément en clair comme pour un porteur (ouvert ou non).
    assert!(matches!(
        ops.deplacer("libre", Some("g")),
        Err(ErreurOperation::CibleVerrouillee)
    ));
    assert!(matches!(
        ops.deplacer("n", Some("f")),
        Err(ErreurOperation::CibleVerrouillee)
    ));
    assert_eq!(banc.items(), avant);
}

/// FR-056 : une page et ses sous-pages changent de dossier en une seule transaction ; au
/// premier refus, rien n'est écrit (ni la page ni ses sous-pages).
#[test]
fn deplacer_ensemble_tout_ou_rien() {
    let banc = Banc::nouveau();
    arbre(&banc);
    banc.dossier("dehors", None);
    banc.note("p1", Some("dehors"));
    banc.note("p2", Some("dehors"));
    let ops = banc.ops();
    let ids = vec!["p1".to_owned(), "p2".to_owned()];
    assert_eq!(ops.deplacer_ensemble(&ids, Some("g")).unwrap(), Deplacement::Fait);
    assert!(
        ids.iter()
            .all(|id| banc.item(id).parent_id.as_deref() == Some("g"))
    );
    assert_eq!(
        ops.deplacer_ensemble(&ids, Some("g")).unwrap(),
        Deplacement::MemeEndroit
    );
    // Entrée dans le coffre « s » ouvert : les deux chiffrées avec sa clé.
    assert_eq!(ops.deplacer_ensemble(&ids, Some("s")).unwrap(), Deplacement::Fait);
    assert!(ids.iter().all(|id| banc.item(id).encrypted.is_some()));
    // Coffre fermé : refus, rien d'écrit, même pour l'élément qui pouvait partir.
    banc.note("libre2", None);
    ops.fermer("s");
    let avant = banc.items();
    let melange = vec!["libre2".to_owned(), "p1".to_owned()];
    assert!(matches!(
        ops.deplacer_ensemble(&melange, Some("dehors")),
        Err(ErreurOperation::SourceVerrouillee)
    ));
    assert_eq!(banc.items(), avant);
}

#[test]
fn deplacer_dans_le_meme_coffre_ne_rechiffre_rien() {
    let banc = Banc::nouveau();
    arbre(&banc);
    banc.proteger("f", MOT_DE_PASSE, 1);
    let a_avant = banc.item("a");
    assert_eq!(banc.ops().deplacer("a", Some("g")).unwrap(), Deplacement::Fait);
    let a = banc.item("a");
    assert_eq!(a.parent_id.as_deref(), Some("g"));
    assert_eq!(a.encrypted, a_avant.encrypted);
    assert_eq!(a.lock_owner_id.as_deref(), Some("f"));
}

#[test]
fn sortir_d_un_coffre_remet_en_clair() {
    let banc = Banc::nouveau();
    let cle_s = arbre(&banc);
    banc.proteger("f", MOT_DE_PASSE, 1);
    let s_avant = banc.item("s");
    let c_avant = banc.item("c");
    // `s` (porteur) part dans `g`, puis `g` sort à la racine avec `b` et `s`.
    banc.ops().deplacer("s", Some("g")).unwrap();
    banc.ops().deplacer("g", None).unwrap();
    let g = banc.item("g");
    assert!(g.parent_id.is_none() && g.lock_owner_id.is_none());
    let b = banc.item("b");
    assert!(b.lock_owner_id.is_none() && b.encrypted.is_none());
    assert_eq!(b.blocks[0].text, attendu("b"));
    // Le sous-coffre suit, tel quel.
    let s = banc.item("s");
    assert_eq!(s.parent_id.as_deref(), Some("g"));
    assert_eq!(s.lock, s_avant.lock);
    assert_eq!(s.lock_owner_id.as_deref(), Some("s"));
    assert_eq!(banc.item("c"), c_avant);
    assert!(dechiffre_avec(&cle_s, &banc.item("c")).is_some());
}

#[test]
fn entrer_dans_un_coffre_chiffre_avec_sa_cle() {
    let banc = Banc::nouveau();
    banc.dossier("p", None);
    banc.dossier("d", None);
    banc.note("x", Some("d"));
    banc.note("libre", None);
    let cle_p = banc.proteger("p", MOT_DE_PASSE, 1);
    banc.ops().deplacer("d", Some("p")).unwrap();
    banc.ops().deplacer("libre", Some("p")).unwrap();
    assert_eq!(banc.item("d").lock_owner_id.as_deref(), Some("p"));
    for id in ["x", "libre"] {
        let item = banc.item(id);
        assert_eq!(item.lock_owner_id.as_deref(), Some("p"));
        assert!(item.blocks.is_empty());
        assert_eq!(dechiffre_avec(&cle_p, &item).unwrap()[0].text, attendu(id));
    }
    assert_eq!(banc.texte("x"), attendu("x"));
}

#[test]
fn changer_de_coffre_rechiffre_avec_la_cle_d_arrivee() {
    let banc = Banc::nouveau();
    banc.dossier("p", None);
    banc.dossier("q", None);
    banc.dossier("d", Some("p"));
    banc.note("x", Some("d"));
    let cle_p = banc.proteger("p", MOT_DE_PASSE, 1);
    let cle_q = banc.proteger("q", AUTRE_MOT_DE_PASSE, 2);
    banc.ops().deplacer("d", Some("q")).unwrap();
    let x = banc.item("x");
    assert_eq!(x.lock_owner_id.as_deref(), Some("q"));
    assert_eq!(banc.item("d").lock_owner_id.as_deref(), Some("q"));
    assert_eq!(dechiffre_avec(&cle_q, &x).unwrap()[0].text, attendu("x"));
    assert!(dechiffre_avec(&cle_p, &x).is_none());
}

#[test]
fn un_porteur_entre_dans_un_coffre_avec_son_verrou() {
    let banc = Banc::nouveau();
    banc.dossier("p", None);
    banc.note("n", None);
    banc.proteger("p", MOT_DE_PASSE, 1);
    let cle_n = banc.proteger("n", AUTRE_MOT_DE_PASSE, 2);
    let avant = banc.item("n");
    banc.ops().deplacer("n", Some("p")).unwrap();
    let n = banc.item("n");
    assert_eq!(n.parent_id.as_deref(), Some("p"));
    assert_eq!(n.lock, avant.lock);
    assert_eq!(n.lock_owner_id.as_deref(), Some("n"));
    assert_eq!(n.encrypted, avant.encrypted);
    assert_eq!(dechiffre_avec(&cle_n, &n).unwrap()[0].text, attendu("n"));
    // Fermé, il peut tout de même sortir d'un coffre ouvert.
    banc.ops().fermer("n");
    banc.ops().deplacer("n", None).unwrap();
    assert_eq!(banc.item("n").encrypted, avant.encrypted);
}

// ---------------------------------------------------------------- vecteur pour Android

/// `tests/vecteurs/rust/coffre.json` (produit par `examples/vecteurs.rs` avec ces opérations) :
/// chaque coffre s'ouvre avec son mot de passe et chaque note chiffrée redonne ses blocs.
#[test]
fn vecteur_coffre_relu() {
    let vecteur = lire("rust", "coffre.json");
    let document = crate::echange::lire_document(texte(&vecteur, "note36Texte")).unwrap();
    let mots_de_passe = vecteur["motsDePasse"].as_object().unwrap();
    let trousseau = Trousseau::nouveau();
    for (porteur, mot_de_passe) in mots_de_passe {
        let item = document.items.iter().find(|i| &i.id == porteur).unwrap();
        let verrou = item.lock.as_ref().unwrap();
        assert_eq!(verrou.iterations, ITERATIONS as i32);
        let cle = chiffrement::verifier(verrou, mot_de_passe.as_str().unwrap()).unwrap();
        trousseau.ouvrir(porteur.clone(), cle);
    }
    let en_clair = vecteur["blocsEnClair"].as_object().unwrap();
    assert!(en_clair.len() >= 3);
    for (id, blocs) in en_clair {
        let item = document.items.iter().find(|i| &i.id == id).unwrap();
        assert!(item.encrypted.is_some() && item.blocks.is_empty(), "{id}");
        let attendus: Vec<Block> = serde_json::from_value(blocs.clone()).unwrap();
        assert_eq!(trousseau.blocs_de(item).unwrap(), attendus, "{id}");
    }
    // Rien de chiffré n'est laissé hors de la liste, et les règles de D-028 tiennent.
    let chiffres = document.items.iter().filter(|i| i.encrypted.is_some()).count();
    assert_eq!(chiffres, en_clair.len());
    let mut items = document.items.clone();
    coffres::faire_respecter(
        &Releve::de(&items),
        &mut items,
        document.items.iter().map(|i| &i.id),
        &trousseau,
    )
    .unwrap();
    assert_eq!(items, document.items);
    assert!(document.items.iter().any(|i| i.genre == ItemType::Note
        && i.blocks.iter().any(|b| b.genre == BlockType::Text)
        && i.lock_owner_id.is_none()));
}
