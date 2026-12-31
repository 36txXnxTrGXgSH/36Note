//! Ce que fait l'utilisateur sur un appareil : hasard rejouable, clés des dossiers protégés,
//! gestes sur une liste de notes, et ce qu'un appareil montre (`Vu`).

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};

use note36_core::chiffrement::{self, Cle, JETON_CONTROLE, chiffrer, chiffrer_texte, dechiffrer_texte};
use note36_core::coffres::porteur_de;
use note36_core::images;
use note36_core::modele::{Block, BlockType, ImageRef, Item, ItemType, LockInfo, TableData};
use note36_core::operations::descendants_dans;
use note36_core::trousseau::encoder_blocs;

use crate::synchro::images_de;

/// Générateur SplitMix64 : la même graine donne la même suite, sur toutes les machines.
#[derive(Clone)]
pub(super) struct Hasard(pub u64);

impl Hasard {
    pub fn tirer(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        melanger(self.0)
    }

    pub fn jusqu_a(&mut self, n: usize) -> usize {
        (self.tirer() % n.max(1) as u64) as usize
    }

    pub fn une_fois_sur(&mut self, n: usize) -> bool {
        self.jusqu_a(n) == 0
    }
}

fn melanger(mut z: u64) -> u64 {
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// Nombre tiré d'un nom et d'un tirage : le même choix même si d'autres notes disparaissent, pour
/// qu'une suite raccourcie garde son sens.
pub(super) fn hacher(nom: &str, tirage: u32) -> u64 {
    nom.bytes()
        .fold(melanger(u64::from(tirage) + 1), |h, o| melanger(h ^ u64::from(o)))
}

fn choisir<'a>(parmi: &[&'a Item], tirage: u32) -> Option<&'a Item> {
    (parmi.iter().copied()).min_by_key(|i| (hacher(&i.title, tirage), i.id.as_str()))
}

/// Des noms que deux appareils donnent chacun de leur côté, à la casse et aux espaces près, dont
/// ceux qui ne disent rien.
const NOMS: [&str; 7] = [
    "Courses",
    "courses ",
    " COURSES",
    "Voyage",
    "voyage",
    "Nouvelle note",
    "",
];

/// Deux tirages qui donnent le même nom à [`nom`], à la casse et aux espaces près.
pub(super) fn meme_nom(a: u32, b: u32) -> bool {
    let commun = |tirage| tirage % 3 == 0;
    let simple = |tirage| nom(0, tirage).trim().to_lowercase();
    commun(a) && commun(b) && simple(a) == simple(b)
}

/// Un nom à lui, reconnaissable, ou, une fois sur trois, un nom que d'autres ont aussi.
fn nom(n: u32, tirage: u32) -> String {
    if tirage.is_multiple_of(3) {
        NOMS[(tirage / 3) as usize % NOMS.len()].to_owned()
    } else {
        format!("zq{n}t")
    }
}

pub(super) type Mots = BTreeSet<String>;

/// Chaque texte tapé contient un mot qui n'existe nulle part ailleurs.
fn mots_du_texte(texte: &str, mots: &mut Mots) {
    let trouves = texte.split_whitespace().filter(|m| m.starts_with("zq"));
    mots.extend(trouves.map(str::to_owned));
}

fn mots_des_blocs(blocs: &[Block]) -> Mots {
    let mut mots = Mots::new();
    for bloc in blocs {
        mots_du_texte(&bloc.text, &mut mots);
        for cellule in bloc.table.iter().flat_map(|t| t.rows.iter().flatten()) {
            mots_du_texte(cellule, &mut mots);
        }
    }
    mots
}

/// Toutes les clés créées pendant une suite, par sel de verrou : « le bon mot de passe ». Les clés
/// sont tirées directement, sans la dérivation lente d'un vrai mot de passe.
#[derive(Default)]
pub(super) struct Cles {
    par_sel: BTreeMap<String, Cle>,
    /// Contenus déjà déchiffrés, par charge.
    lus: RefCell<HashMap<String, Option<Vec<Block>>>>,
}

impl Cles {
    pub fn creer(&mut self) -> (LockInfo, Cle) {
        let n = self.par_sel.len() as u64 + 1;
        let octets: Vec<u8> = (0..4).flat_map(|k| melanger(n * 4 + k).to_le_bytes()).collect();
        let cle = Cle::depuis_octets(&octets).unwrap();
        let salt = chiffrement::en_base64(&n.to_le_bytes());
        let verrou: LockInfo = serde_json::from_value(serde_json::json!({
            "salt": salt, "check": chiffrer_texte(&cle, JETON_CONTROLE).unwrap(),
        }))
        .unwrap();
        self.par_sel.insert(salt, cle.clone());
        (verrou, cle)
    }

    pub fn du_verrou(&self, verrou: &LockInfo) -> Option<Cle> {
        self.par_sel.get(&verrou.salt).cloned()
    }

    /// Clé du dossier protégé `porteur` dans `base`.
    pub fn de(&self, base: &[Item], porteur: &str) -> Option<Cle> {
        let porteur = base.iter().find(|i| i.id == porteur)?;
        self.du_verrou(porteur.lock.as_ref()?)
    }

    /// Contenu d'une note avec le mot de passe de son dossier ; `None` : illisible.
    pub fn blocs(&self, base: &[Item], item: &Item) -> Option<Vec<Block>> {
        let Some(charge) = &item.encrypted else {
            return Some(item.blocks.clone());
        };
        let cle = self.de(base, item.lock_owner_id.as_deref()?)?;
        dechiffrer_texte(&cle, charge)
            .ok()
            .and_then(|json| serde_json::from_str(&json).ok())
    }

    /// Contenu d'une note avec n'importe laquelle des clés (corbeille, versions anciennes).
    pub fn blocs_toutes_cles(&self, item: &Item) -> Option<Vec<Block>> {
        let Some(charge) = &item.encrypted else {
            return Some(item.blocks.clone());
        };
        (self.lus.borrow_mut().entry(charge.clone()))
            .or_insert_with(|| {
                let json = (self.par_sel.values()).find_map(|cle| dechiffrer_texte(cle, charge).ok())?;
                serde_json::from_str(&json).ok()
            })
            .clone()
    }

    /// Mots d'un élément, titre compris.
    pub fn mots(&self, item: &Item) -> Mots {
        let mut mots = mots_des_blocs(&self.blocs_toutes_cles(item).unwrap_or_default());
        mots_du_texte(&item.title, &mut mots);
        mots
    }
}

/// Un élément tel que l'utilisateur le voit : sans dates ni forme chiffrée.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Vu {
    pub titre: String,
    pub parent: Option<String>,
    pub dossier: bool,
    pub couleur: i32,
    pub epingle: bool,
    pub verrou: Option<String>,
    pub mots: Mots,
}

pub(super) fn vue(base: &[Item], cles: &Cles) -> BTreeMap<String, Vu> {
    base.iter()
        .map(|i| {
            let vu = Vu {
                titre: i.title.clone(),
                parent: i.parent_id.clone(),
                dossier: i.est_dossier(),
                couleur: i.color_index,
                epingle: i.pinned,
                verrou: i.lock.as_ref().map(|v| v.salt.clone()),
                mots: cles.mots(i),
            };
            (i.id.clone(), vu)
        })
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Geste {
    CreerNote,
    CreerDossier,
    Ecrire,
    Titre,
    Reglage,
    Deplacer,
    Supprimer,
    Restaurer,
    Proteger,
    Deproteger,
    ChangerMotDePasse,
    /// Notes rapides, onglets ouverts, sous-pages : ce qui désigne des notes ailleurs que dans la
    /// base du PC.
    Reference,
    /// Une question « notes en double sur ce PC », tranchée.
    Doubles,
    /// Le fichier d'une photo disparaît de l'appareil ; la note la cite toujours.
    PerdreImage,
}

impl Geste {
    /// Tirés selon leur fréquence d'usage, les dossiers protégés un peu plus qu'en vrai.
    pub fn au_hasard(h: &mut Hasard) -> Self {
        const PARTS: [(usize, Geste); 14] = [
            (16, Geste::CreerNote),
            (8, Geste::CreerDossier),
            (30, Geste::Ecrire),
            (7, Geste::Titre),
            (3, Geste::Reglage),
            (15, Geste::Deplacer),
            (8, Geste::Supprimer),
            (4, Geste::Restaurer),
            (5, Geste::Proteger),
            (2, Geste::Deproteger),
            (4, Geste::ChangerMotDePasse),
            (4, Geste::Reference),
            (3, Geste::Doubles),
            (3, Geste::PerdreImage),
        ];
        let mut rang = h.jusqu_a(PARTS.iter().map(|p| p.0).sum());
        for (part, geste) in PARTS {
            if rang < part {
                return geste;
            }
            rang -= part;
        }
        Geste::Ecrire
    }
}

/// Un geste décidé : sur quel élément, et pour en faire quoi.
#[derive(Clone, Debug)]
pub(super) enum Ordre {
    Creer {
        id: String,
        parent: Option<String>,
        titre: String,
        /// `None` : un dossier.
        blocs: Option<Vec<Block>>,
    },
    Contenu(String, Vec<Block>),
    Titre(String, String),
    Couleur(String, i32),
    Epingle(String, bool),
    Deplacer(String, Option<String>),
    Supprimer(String),
    /// Rang dans la corbeille.
    Restaurer(u32),
    Proteger(String),
    Deproteger(String),
    ChangerMotDePasse(String),
    /// Une note, et le dossier qui la montre.
    Reference(String, Option<String>),
    Doubles(u32),
    PerdreImage(String),
}

/// Au-delà, on ne crée plus : une suite reste rapide et lisible.
const NOTES_MAX: usize = 14;
const DOSSIERS_MAX: usize = 6;

/// Décide du geste d'après ce que l'appareil montre. `n` numérote les mots et les identifiants ;
/// `images` reçoit celles qui sont ajoutées. `None` : rien à faire (aucune note, par exemple).
pub(super) fn decider(
    base: &[Item],
    cles: &Cles,
    geste: Geste,
    (n, a, b): (u32, u32, u32),
    images: &mut BTreeMap<String, String>,
) -> Option<Ordre> {
    let notes: Vec<&Item> = base.iter().filter(|i| i.est_note()).collect();
    let dossiers: Vec<&Item> = base.iter().filter(|i| i.est_dossier()).collect();
    let tous: Vec<&Item> = base.iter().collect();
    // Une fois sur trois à la racine.
    let dossier = |tirage: u32| {
        choisir(&dossiers, tirage)
            .filter(|_| !tirage.is_multiple_of(3))
            .map(|d| d.id.clone())
    };
    let bloc = |texte: String| Block {
        id: format!("b{n}"),
        text: texte,
        ..Block::default()
    };
    Some(match geste {
        Geste::CreerNote if notes.len() < NOTES_MAX => Ordre::Creer {
            id: format!("n{n}"),
            parent: dossier(a),
            titre: nom(n, b),
            blocs: Some(vec![bloc(match b % 8 {
                // Le même contenu que d'autres, en tout ou partie.
                0 | 1 => "pain\nlait".to_owned(),
                2 | 3 => format!("pain\nzq{n}a\nlait"),
                _ => format!("zq{n}a\nzq{n}b"),
            })]),
        },
        Geste::CreerDossier if dossiers.len() < DOSSIERS_MAX => Ordre::Creer {
            id: format!("d{n}"),
            parent: dossier(a),
            titre: nom(n, b),
            blocs: None,
        },
        Geste::CreerNote | Geste::CreerDossier | Geste::Ecrire => {
            let note = choisir(&notes, a)?;
            let blocs = retoucher(cles.blocs(base, note)?, n, b, images);
            Ordre::Contenu(note.id.clone(), blocs)
        }
        Geste::Titre => Ordre::Titre(choisir(&tous, a)?.id.clone(), nom(n, b)),
        Geste::Reglage => {
            let item = choisir(&tous, a)?;
            if b.is_multiple_of(2) {
                Ordre::Couleur(item.id.clone(), (item.color_index + 1) % 5)
            } else {
                Ordre::Epingle(item.id.clone(), !item.pinned)
            }
        }
        Geste::Deplacer => Ordre::Deplacer(choisir(&tous, a)?.id.clone(), dossier(b)),
        Geste::Supprimer => {
            // Un dossier entier une fois sur quatre.
            let parmi = if a.is_multiple_of(4) { &dossiers } else { &notes };
            Ordre::Supprimer(choisir(parmi, b)?.id.clone())
        }
        Geste::Restaurer => Ordre::Restaurer(a),
        Geste::Reference => Ordre::Reference(choisir(&notes, a)?.id.clone(), dossier(b)),
        Geste::Doubles => Ordre::Doubles(a),
        Geste::PerdreImage => {
            let citees: BTreeSet<String> = notes.iter().flat_map(|i| images_de(i)).collect();
            Ordre::PerdreImage(citees.into_iter().min_by_key(|id| hacher(id, a))?)
        }
        Geste::Proteger => {
            let libres: Vec<&Item> = (tous.iter().copied())
                .filter(|i| porteur_de(base, &i.id).is_none())
                .filter(|i| i.est_dossier() || b.is_multiple_of(4))
                .collect();
            Ordre::Proteger(choisir(&libres, a)?.id.clone())
        }
        Geste::Deproteger | Geste::ChangerMotDePasse => {
            let porteurs: Vec<&Item> = tous.iter().copied().filter(|i| i.lock.is_some()).collect();
            let id = choisir(&porteurs, a)?.id.clone();
            match geste {
                Geste::Deproteger => Ordre::Deproteger(id),
                _ => Ordre::ChangerMotDePasse(id),
            }
        }
    })
}

fn image(n: u32, images: &mut BTreeMap<String, String>) -> ImageRef {
    let octets: Vec<u8> = (0..4)
        .flat_map(|k| melanger(u64::from(n) * 7 + k).to_le_bytes())
        .collect();
    let cle = Cle::depuis_octets(&octets).unwrap();
    let id = format!("img-{n}");
    images.insert(
        id.clone(),
        chiffrer(&cle, format!("image {n}").as_bytes()).unwrap(),
    );
    serde_json::from_value(serde_json::json!({ "id": id, "key": cle.en_base64() })).unwrap()
}

/// Une retouche du contenu : ligne changée, ajoutée ou retirée, bloc, tableau, image.
fn retoucher(mut blocs: Vec<Block>, n: u32, b: u32, images: &mut BTreeMap<String, String>) -> Vec<Block> {
    let tirage = (b / 16) as usize;
    let textes: Vec<usize> = (0..blocs.len())
        .filter(|i| blocs[*i].table.is_none() && blocs[*i].image.is_none())
        .collect();
    let nouveau = |texte: String| Block {
        id: format!("b{n}"),
        text: texte,
        ..Block::default()
    };
    let place = tirage % (blocs.len() + 1);
    let Some(rang) = (!textes.is_empty()).then(|| textes[tirage % textes.len()]) else {
        blocs.insert(place, nouveau(format!("zq{n}a")));
        return blocs;
    };
    let mut lignes: Vec<String> = blocs[rang].text.split('\n').map(str::to_owned).collect();
    let ligne = tirage % lignes.len();
    match b % 16 {
        0..=4 => lignes[ligne] = format!("zq{n}a"),
        5..=7 if lignes.len() < 6 => lignes.insert(ligne, format!("zq{n}a")),
        8..=9 if blocs.len() < 8 => {
            blocs.insert(place, nouveau(format!("zq{n}a")));
            return blocs;
        }
        10 if lignes.len() > 1 => {
            lignes.remove(ligne);
        }
        11 if blocs.len() > 1 => {
            blocs.remove(tirage % blocs.len());
            return blocs;
        }
        12 | 13 => {
            if let Some(tableau) = blocs.iter_mut().find_map(|b| b.table.as_mut()) {
                let (l, c) = (tirage % tableau.rows.len(), tirage % tableau.rows[0].len());
                if tirage.is_multiple_of(3) {
                    let vide = tableau.rows[0].iter().map(|_| String::new());
                    let mut neuve: Vec<String> = vide.collect();
                    neuve[c] = format!("zq{n}a");
                    tableau.rows.push(neuve);
                } else {
                    tableau.rows[l][c] = format!("zq{n}a");
                }
            } else {
                let rows = vec![
                    vec![format!("zq{n}a"), format!("zq{n}b")],
                    vec![format!("zq{n}c"), format!("zq{n}d")],
                ];
                let table = TableData {
                    rows,
                    ..TableData::default()
                };
                blocs.insert(
                    place,
                    Block {
                        genre: BlockType::Table,
                        table: Some(table),
                        ..nouveau(String::new())
                    },
                );
            }
            return blocs;
        }
        14 | 15 => {
            let tableau = blocs.iter_mut().find_map(|b| b.table.as_mut());
            match tableau.filter(|_| tirage.is_multiple_of(2)) {
                Some(tableau) => {
                    tableau
                        .cell_images
                        .insert("0:0".to_owned(), vec![image(n, images)]);
                }
                None => blocs.insert(
                    place,
                    Block {
                        genre: BlockType::Image,
                        image: Some(image(n, images)),
                        ..nouveau(format!("zq{n}a"))
                    },
                ),
            }
            return blocs;
        }
        _ => lignes[ligne] = format!("zq{n}a"),
    }
    blocs[rang].text = lignes.join("\n");
    blocs
}

/// Pose `blocs` dans une note, chiffrés si un dossier protégé la tient.
fn poser(item: &mut Item, porteur: Option<(&str, &Cle)>, blocs: Vec<Block>) {
    item.image_ids = images::referencees(&blocs);
    item.lock_owner_id = porteur.map(|(id, _)| id.to_owned());
    match porteur {
        Some((_, cle)) => {
            item.encrypted = Some(encoder_blocs(cle, &blocs).unwrap());
            item.blocks = Vec::new();
        }
        None => {
            item.encrypted = None;
            item.blocks = blocs;
        }
    }
}

/// Exécute un ordre comme le ferait l'application, tous les dossiers protégés ouverts. `Err` : ce
/// qu'elle refuse. Rend la clé créée, s'il y en a une.
pub(super) fn executer(
    base: &mut Vec<Item>,
    ordre: &Ordre,
    date: i64,
    cles: &mut Cles,
) -> Result<Option<Cle>, String> {
    let rang =
        |base: &[Item], id: &str| (base.iter().position(|i| i.id == id)).ok_or(format!("{id} introuvable"));
    // Ce que tient un verrou, l'élément qui le porte compris.
    let tenus = |base: &[Item], porteur: &str| -> Vec<usize> {
        (0..base.len())
            .filter(|i| base[*i].lock_owner_id.as_deref() == Some(porteur))
            .collect()
    };
    match ordre {
        Ordre::Creer {
            id,
            parent,
            titre,
            blocs,
        } => {
            let porteur = (parent.as_deref())
                .and_then(|p| porteur_de(base, p))
                .map(str::to_owned);
            let cle = match &porteur {
                Some(p) => Some(cles.de(base, p).ok_or("clé inconnue")?),
                None => None,
            };
            let mut item = Item {
                id: id.clone(),
                parent_id: parent.clone(),
                title: titre.clone(),
                genre: if blocs.is_some() {
                    ItemType::Note
                } else {
                    ItemType::Folder
                },
                lock_owner_id: porteur.clone(),
                created_at: date,
                updated_at: date,
                ..Item::default()
            };
            if let Some(blocs) = blocs {
                poser(&mut item, porteur.as_deref().zip(cle.as_ref()), blocs.clone());
            }
            base.push(item);
        }
        Ordre::Contenu(id, blocs) => {
            let i = rang(base, id)?;
            let porteur = base[i].lock_owner_id.clone();
            let cle = match &porteur {
                Some(p) => Some(cles.de(base, p).ok_or("clé inconnue")?),
                None => None,
            };
            poser(&mut base[i], porteur.as_deref().zip(cle.as_ref()), blocs.clone());
            base[i].updated_at = date;
        }
        Ordre::Titre(id, titre) => {
            let i = rang(base, id)?;
            base[i].title = titre.clone();
            base[i].updated_at = date;
        }
        Ordre::Couleur(id, couleur) => {
            let i = rang(base, id)?;
            base[i].color_index = *couleur;
            base[i].updated_at = date;
        }
        Ordre::Epingle(id, epingle) => {
            let i = rang(base, id)?;
            base[i].pinned = *epingle;
            base[i].updated_at = date;
        }
        Ordre::Deplacer(id, parent) => {
            let i = rang(base, id)?;
            if let Some(p) = parent
                && (p == id || descendants_dans(base, id).iter().any(|d| &d.id == p))
            {
                return Err("dans lui-même".into());
            }
            let porteur = |parent: Option<&str>| parent.and_then(|p| porteur_de(base, p)).map(str::to_owned);
            let (de, vers) = (porteur(base[i].parent_id.as_deref()), porteur(parent.as_deref()));
            if base[i].lock.is_none() && de != vers {
                let cle = match &vers {
                    Some(p) => Some(cles.de(base, p).ok_or("clé inconnue")?),
                    None => None,
                };
                let suivent: BTreeSet<String> = (descendants_dans(base, id).into_iter())
                    .filter(|d| d.lock.is_none() && d.lock_owner_id == de)
                    .map(|d| d.id.clone())
                    .chain([id.clone()])
                    .collect();
                for k in 0..base.len() {
                    if !suivent.contains(&base[k].id) {
                        continue;
                    }
                    if base[k].est_note() {
                        let blocs = cles.blocs(base, &base[k]).ok_or("contenu illisible")?;
                        poser(&mut base[k], vers.as_deref().zip(cle.as_ref()), blocs);
                    } else {
                        base[k].lock_owner_id = vers.clone();
                    }
                }
            }
            base[i].parent_id = parent.clone();
            base[i].updated_at = date;
        }
        Ordre::Supprimer(id) => {
            rang(base, id)?;
            let partent: BTreeSet<String> = (descendants_dans(base, id).into_iter())
                .map(|d| d.id.clone())
                .chain([id.clone()])
                .collect();
            base.retain(|i| !partent.contains(&i.id));
        }
        Ordre::Restaurer(_) | Ordre::Reference(..) | Ordre::Doubles(_) | Ordre::PerdreImage(_) => {
            return Err("sur le PC seulement".into());
        }
        Ordre::Proteger(id) => {
            let i = rang(base, id)?;
            if porteur_de(base, id).is_some() {
                return Err("déjà protégé".into());
            }
            let (verrou, cle) = cles.creer();
            let proteges: BTreeSet<String> = (descendants_dans(base, id).into_iter())
                .filter(|d| d.lock.is_none() && d.lock_owner_id.is_none())
                .map(|d| d.id.clone())
                .chain([id.clone()])
                .collect();
            for item in base.iter_mut().filter(|i| proteges.contains(&i.id)) {
                if item.est_note() {
                    let blocs = std::mem::take(&mut item.blocks);
                    poser(item, Some((id, &cle)), blocs);
                } else {
                    item.lock_owner_id = Some(id.clone());
                }
            }
            base[i].lock = Some(verrou);
            return Ok(Some(cle));
        }
        Ordre::Deproteger(id) => {
            let i = rang(base, id)?;
            let tenus = tenus(base, id);
            // Rangé dans un autre dossier protégé, il en prend le mot de passe.
            let autour = (base[i].parent_id.as_deref())
                .and_then(|p| porteur_de(base, p))
                .map(str::to_owned);
            let cle = match &autour {
                Some(p) => Some(cles.de(base, p).ok_or("clé inconnue")?),
                None => None,
            };
            for k in tenus {
                if base[k].est_note() {
                    let blocs = cles.blocs(base, &base[k]).ok_or("contenu illisible")?;
                    poser(&mut base[k], autour.as_deref().zip(cle.as_ref()), blocs);
                } else {
                    base[k].lock_owner_id = autour.clone();
                }
            }
            base[i].lock = None;
        }
        Ordre::ChangerMotDePasse(id) => {
            let i = rang(base, id)?;
            let (verrou, cle) = cles.creer();
            for k in tenus(base, id) {
                if base[k].est_note() {
                    let blocs = cles.blocs(base, &base[k]).ok_or("contenu illisible")?;
                    poser(&mut base[k], Some((id, &cle)), blocs);
                }
            }
            base[i].lock = Some(verrou);
            return Ok(Some(cle));
        }
    }
    Ok(None)
}
