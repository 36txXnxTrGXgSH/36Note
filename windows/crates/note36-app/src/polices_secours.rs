//! Polices de secours du système (FR-135, D-060) : japonais, chinois, coréen, écritures
//! indiennes, thaï, symboles, émojis… que les polices embarquées d'egui (Ubuntu-Light, Hack,
//! Noto Emoji) ne couvrent pas, et qu'egui dessinerait en carrés vides.
//!
//! - **Lecture seule, à l'exécution** : les fichiers sont lus dans le dossier des polices de
//!   Windows (`%WINDIR%\Fonts`, [`polices::dossier_systeme`]) ; rien n'est copié, écrit ni
//!   embarqué dans l'exe (licences), y compris dans la version portable.
//! - **À la demande** : à la fin de chaque passe d'egui, les textes réellement peints (toutes
//!   les couches : éditeur, titres, onglets, listes, recherche, barre d'état, fenêtres, saisie
//!   IME, collage) sont parcourus ; un caractère qu'aucune police embarquée ne couvre fait
//!   chercher, dans l'ordre de [`CANDIDATS`] (restreint à l'écriture du caractère, [`ordre`]),
//!   la première police présente qui le contient. Elle est alors ajoutée **à la fin** de toutes
//!   les familles d'egui (proportionnelle, chasse fixe, styles de Consolas) : un caractère déjà
//!   couvert garde son rendu. La passe est rejouée aussitôt (`request_discard`) avec les
//!   nouvelles polices : pas d'image avec des carrés, et l'état des champs (saisie, composition
//!   IME en cours) n'est pas touché.
//! - **Mémoire** : un fichier lu pour rien (il ne contient pas le caractère) est relâché, seule
//!   sa couverture (plages de points de code) est gardée ; une police retenue est gardée pour
//!   toute la vie du processus (fuite volontaire de ses octets, `&'static [u8]` : egui les lit
//!   alors sans copie, au lieu d'une copie par reconstruction des polices).
//! - **Panne** : fichier absent, illisible ou abîmé → candidat suivant, puis carré de
//!   remplacement ; message dans le journal (sortie d'erreur) seulement, borné, jamais de
//!   plantage (un fichier qu'egui ne saurait pas lire n'est jamais confié à egui, qui
//!   paniquerait).
//! - Les glyphes de **l'interface** ne dépendent jamais de ces polices (D-052, test global
//!   `typographie::glyphes`).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use egui::epaint::text::{FontData, FontDefinitions, Fonts};
use egui::{Context, FontId, Galley, Id, LayerId, Shape};

use crate::redaction::polices;

/// Une police de secours possible : un ou plusieurs noms de fichier (selon la version de
/// Windows), le nom de famille de la face voulue (choisit l'index d'un `.ttc`).
#[derive(Debug, Clone, Copy)]
pub struct Candidat {
    pub fichiers: &'static [&'static str],
    /// Nom de famille (table `name`, identifiant 1 ou 16) de la face voulue.
    pub famille: &'static str,
}

const fn candidat(fichiers: &'static [&'static str], famille: &'static str) -> Candidat {
    Candidat { fichiers, famille }
}

/// Polices de secours, dans l'ordre où elles s'ajoutent aux familles d'egui (D-060). Les
/// sinogrammes communs au japonais, au chinois et au coréen prennent la forme de la première
/// police chargée qui les contient : japonais, puis chinois simplifié, chinois traditionnel,
/// coréen. Les variantes « UI » ont des hauteurs de ligne resserrées, plus proches de celles
/// d'Ubuntu-Light : leurs glyphes ne paraissent pas rapetissés.
pub const CANDIDATS: [Candidat; 22] = [
    // Latin étendu, hébreu, arabe, arménien, géorgien, alphabet phonétique…
    candidat(&["segoeui.ttf"], "Segoe UI"),
    // Japonais.
    candidat(&["YuGothR.ttc"], "Yu Gothic UI"),
    candidat(&["meiryo.ttc"], "Meiryo UI"),
    candidat(&["msgothic.ttc"], "MS UI Gothic"),
    // Chinois simplifié.
    candidat(&["msyh.ttc"], "Microsoft YaHei UI"),
    candidat(&["simsun.ttc"], "SimSun"),
    // Chinois traditionnel.
    candidat(&["msjh.ttc"], "Microsoft JhengHei UI"),
    candidat(&["mingliu.ttc"], "PMingLiU"),
    // Coréen.
    candidat(&["malgun.ttf"], "Malgun Gothic"),
    candidat(&["gulim.ttc"], "Gulim"),
    // Écritures indiennes (Windows 11 : .ttc ; Windows 10 : .ttf).
    candidat(&["Nirmala.ttc", "Nirmala.ttf"], "Nirmala UI"),
    // Thaï, lao, khmer.
    candidat(&["LeelawUI.ttf"], "Leelawadee UI"),
    // Éthiopien, N'Ko, tifinagh, vaï…
    candidat(&["ebrima.ttf"], "Ebrima"),
    candidat(&["mmrtext.ttf"], "Myanmar Text"),
    // Cherokee, syllabaires autochtones canadiens.
    candidat(&["gadugi.ttf"], "Gadugi"),
    candidat(&["himalaya.ttf"], "Microsoft Himalaya"),
    candidat(&["monbaiti.ttf"], "Mongolian Baiti"),
    candidat(&["msyi.ttf"], "Microsoft Yi Baiti"),
    candidat(&["seguihis.ttf"], "Segoe UI Historic"),
    // Symboles, flèches, mathématiques, braille ; émojis (contours monochromes).
    candidat(&["seguisym.ttf"], "Segoe UI Symbol"),
    candidat(&["seguiemj.ttf"], "Segoe UI Emoji"),
    // Sinogrammes rares (plan 2).
    candidat(&["simsunb.ttf"], "SimSun-ExtB"),
];

/// Familles à essayer pour un caractère, selon son écriture (premier trouvé, premier pris) ;
/// `None` : écriture non répertoriée, tous les candidats dans l'ordre. Un caractère d'usage
/// privé, de non-caractère ou d'étiquette n'est cherché nulle part (`Some(&[])`).
fn familles_pour(c: char) -> Option<&'static [&'static str]> {
    const SINOGRAMMES: &[&str] = &[
        "Yu Gothic UI",
        "Meiryo UI",
        "MS UI Gothic",
        "Microsoft YaHei UI",
        "SimSun",
        "Microsoft JhengHei UI",
        "PMingLiU",
        "Malgun Gothic",
        "Gulim",
        "SimSun-ExtB",
    ];
    const KANA: &[&str] = &[
        "Yu Gothic UI",
        "Meiryo UI",
        "MS UI Gothic",
        "Microsoft YaHei UI",
        "SimSun",
    ];
    const HANGEUL: &[&str] = &["Malgun Gothic", "Gulim"];
    const BOPOMOFO: &[&str] = &[
        "Microsoft JhengHei UI",
        "PMingLiU",
        "Microsoft YaHei UI",
        "SimSun",
    ];
    const SYMBOLES: &[&str] = &[
        "Segoe UI Symbol",
        "Segoe UI",
        "Segoe UI Emoji",
        "Segoe UI Historic",
    ];
    const EMOJIS: &[&str] = &["Segoe UI Emoji", "Segoe UI Symbol"];
    const ALPHABETS: &[&str] = &["Segoe UI", "Segoe UI Symbol", "Segoe UI Historic", "Ebrima"];
    let n = u32::from(c);
    Some(match n {
        // Usage privé, non-caractères, étiquettes, sélecteurs de variante supplémentaires.
        0xE000..=0xF8FF | 0xFDD0..=0xFDEF | 0xE0000..=0xE01EF | 0xF0000.. => &[],
        _ if n & 0xFFFE == 0xFFFE => &[],
        0x1100..=0x11FF | 0x3130..=0x318F | 0xA960..=0xA97F | 0xAC00..=0xD7FF | 0xFFA0..=0xFFDC => HANGEUL,
        0x3040..=0x30FF | 0x31F0..=0x31FF | 0xFF65..=0xFF9F | 0x1B000..=0x1B16F => KANA,
        0x3100..=0x312F | 0x31A0..=0x31BF => BOPOMOFO,
        0x2E80..=0x2FFF
        | 0x3000..=0x303F
        | 0x3190..=0x319F
        | 0x31C0..=0x31EF
        | 0x3200..=0x33FF
        | 0x3400..=0x4DBF
        | 0x4E00..=0x9FFF
        | 0xF900..=0xFAFF
        | 0xFE30..=0xFE4F
        | 0xFF00..=0xFFEF
        | 0x20000..=0x3FFFF => SINOGRAMMES,
        0x0900..=0x0DFF | 0x1CD0..=0x1CFF | 0xA830..=0xA83F | 0xA8E0..=0xA8FF | 0x11000..=0x111FF => {
            &["Nirmala UI"]
        }
        0x0E00..=0x0EFF | 0x1780..=0x17FF | 0x19E0..=0x19FF => &["Leelawadee UI"],
        0x1000..=0x109F | 0xA9E0..=0xA9FF | 0xAA60..=0xAA7F => &["Myanmar Text"],
        0x0F00..=0x0FFF => &["Microsoft Himalaya"],
        0x1800..=0x18AF => &["Mongolian Baiti"],
        0xA000..=0xA4CF => &["Microsoft Yi Baiti"],
        0x13A0..=0x13FF | 0x1400..=0x167F | 0x18B0..=0x18FF | 0xAB70..=0xABBF => &["Gadugi", "Ebrima"],
        0x07C0..=0x07FF | 0x1200..=0x139F | 0x2D30..=0x2DDF | 0xA500..=0xA63F | 0xAB00..=0xAB2F => {
            &["Ebrima"]
        }
        0x1F000..=0x1FAFF => EMOJIS,
        0x2000..=0x2BFF | 0x1D400..=0x1D7FF => SYMBOLES,
        0x0000..=0x08FF | 0x10A0..=0x10FF | 0x1E00..=0x1FFF | 0xFB00..=0xFDFF | 0xFE70..=0xFEFF => ALPHABETS,
        0x10000..=0x1FFFF => &["Segoe UI Historic", "Segoe UI Symbol"],
        _ => return None,
    })
}

/// Indices des candidats à essayer pour `c`, dans l'ordre.
pub fn ordre(c: char, candidats: &[Candidat]) -> Vec<usize> {
    match familles_pour(c) {
        Some(familles) => familles
            .iter()
            .filter_map(|f| candidats.iter().position(|k| k.famille == *f))
            .collect(),
        None => (0..candidats.len()).collect(),
    }
}

// --- Catalogue des fichiers lus (tout le processus) ---

/// Une police retenue : octets gardés pour la vie du processus, face du fichier.
#[derive(Clone)]
struct Retenue {
    donnee: Arc<FontData>,
}

/// Ce qu'on sait d'un fichier de police.
enum Fiche {
    /// Absent, illisible, abîmé, ou sans face utilisable.
    Inutilisable,
    /// Lu : face choisie et couverture ; octets gardés seulement si la police a servi.
    Lue {
        index: u32,
        plages: Vec<(u32, u32)>,
        retenue: Option<Retenue>,
    },
}

/// Fichiers déjà examinés, par chemin complet (commun à tous les contextes egui).
static CATALOGUE: Mutex<BTreeMap<PathBuf, Fiche>> = Mutex::new(BTreeMap::new());

fn verrou<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Dernier point de code dont la couverture est relevée : plans 0 à 3. Au-delà, rien n'est
/// attribué, sauf les étiquettes et l'usage privé, jamais cherchés ([`familles_pour`]).
const DERNIER_POINT: u32 = 0x3_FFFF;

/// Plages de points de code couverts par une face (sous-tables Unicode du `cmap`, glyphe non
/// nul seulement, comme egui).
///
/// Chaque point de code des plans 0 à 3 est demandé à la face, comme egui le fera : au plus
/// 256 Ki demandes, quel que soit le fichier. `Subtable::codepoints` parcourrait les plages que
/// le fichier **déclare** : un fichier piégé (format 12, plage 0 – 2³² répétée) ferait tourner
/// sans fin et remplirait la mémoire.
fn couverture(face: &ttf_parser::Face<'_>) -> Vec<(u32, u32)> {
    // Même règle que `Face::glyph_index` (ab_glyph, donc egui) : première sous-table Unicode
    // qui répond.
    let sous_tables: Vec<ttf_parser::cmap::Subtable<'_>> = face
        .tables()
        .cmap
        .map(|cmap| cmap.subtables.into_iter().filter(|s| s.is_unicode()).collect())
        .unwrap_or_default();
    let mut plages: Vec<(u32, u32)> = Vec::new();
    for p in 0..=DERNIER_POINT {
        let glyphe = sous_tables.iter().find_map(|s| s.glyph_index(p));
        if glyphe.is_none_or(|g| g.0 == 0) || char::from_u32(p).is_none() {
            continue;
        }
        match plages.last_mut() {
            Some((_, fin)) if *fin + 1 == p => *fin = p,
            _ => plages.push((p, p)),
        }
    }
    plages
}

/// Taille au-delà de laquelle un fichier n'est pas lu : les plus grosses polices de Windows
/// (SimSun-ExtB, Microsoft JhengHei) font une vingtaine de Mo.
pub const TAILLE_MAX: u64 = 64 * 1024 * 1024;

/// Lit un fichier de police de `max` octets au plus (dossier `WINDIR` détourné, fichier
/// énorme ou qui grossit) ; `None` sinon, ou s'il ne se lit pas.
pub fn lire_police(chemin: &Path, max: u64) -> Option<Vec<u8>> {
    use std::io::Read;
    let fichier = std::fs::File::open(chemin).ok()?;
    let meta = fichier.metadata().ok()?;
    if !meta.is_file() || meta.len() > max {
        return None;
    }
    let mut octets = Vec::with_capacity(usize::try_from(meta.len()).ok()?);
    // `take` : jamais plus de `max` + 1 octets, même si le fichier grossit pendant la lecture.
    fichier.take(max + 1).read_to_end(&mut octets).ok()?;
    (octets.len() as u64 <= max && !octets.is_empty()).then_some(octets)
}

fn couvre(plages: &[(u32, u32)], c: char) -> bool {
    let n = u32::from(c);
    plages
        .binary_search_by(|&(debut, fin)| {
            if fin < n {
                std::cmp::Ordering::Less
            } else if debut > n {
                std::cmp::Ordering::Greater
            } else {
                std::cmp::Ordering::Equal
            }
        })
        .is_ok()
}

/// Noms de famille d'une face (identifiants 1 et 16).
fn noms(face: &ttf_parser::Face<'_>) -> Vec<String> {
    face.names()
        .into_iter()
        .filter(|n| {
            matches!(
                n.name_id,
                ttf_parser::name_id::FAMILY | ttf_parser::name_id::TYPOGRAPHIC_FAMILY
            )
        })
        .filter_map(|n| n.to_string())
        .collect()
}

/// Face `index` du fichier si egui sait la lire : egui (ab_glyph) panique sur une face que
/// ttf-parser refuse, on ne la lui confie donc jamais (polices de secours et Consolas, D-027).
pub fn face_utilisable(octets: &[u8], index: u32) -> Option<ttf_parser::Face<'_>> {
    ttf_parser::Face::parse(octets, index)
        .ok()
        .filter(|f| f.height() > 0 && f.units_per_em() > 0)
}

/// Face à prendre dans un fichier (`.ttc` : celle dont la famille est `famille`, sinon la
/// première lisible) : index et couverture ; `None` si aucune face n'est utilisable par egui.
pub fn examiner(octets: &[u8], famille: &str) -> Option<(u32, Vec<(u32, u32)>)> {
    let n = ttf_parser::fonts_in_collection(octets).unwrap_or(1);
    let utilisable = |i: u32| face_utilisable(octets, i);
    let mut premiere = None;
    for i in 0..n.min(64) {
        let Some(face) = utilisable(i) else { continue };
        if noms(&face).iter().any(|nom| nom.eq_ignore_ascii_case(famille)) {
            return Some((i, couverture(&face)));
        }
        if premiere.is_none() {
            premiere = Some(i);
        }
    }
    let i = premiere?;
    utilisable(i).map(|face| (i, couverture(&face)))
}

/// Lit (une fois par processus) un fichier de police ; la fiche reste au catalogue.
fn fiche<'a>(catalogue: &'a mut BTreeMap<PathBuf, Fiche>, chemin: &Path, famille: &str) -> &'a Fiche {
    catalogue.entry(chemin.to_owned()).or_insert_with(|| {
        let Some(octets) = lire_police(chemin, TAILLE_MAX) else {
            return Fiche::Inutilisable;
        };
        match examiner(&octets, famille) {
            Some((index, plages)) => Fiche::Lue {
                index,
                plages,
                retenue: None,
            },
            None => {
                eprintln!(
                    "36note : police de secours illisible, ignorée : {}",
                    chemin.file_name().unwrap_or_default().to_string_lossy()
                );
                Fiche::Inutilisable
            }
        }
    })
}

/// Police d'un candidat qui couvre `c`, octets chargés (relus si la couverture était seule
/// gardée) ; `None` si aucun de ses fichiers ne l'a ou ne se lit.
fn retenir(dossier: &Path, candidat: &Candidat, c: char) -> Option<Retenue> {
    let mut catalogue = verrou(&CATALOGUE);
    for nom in candidat.fichiers {
        let chemin = dossier.join(nom);
        let Fiche::Lue { index, plages, .. } = fiche(&mut catalogue, &chemin, candidat.famille) else {
            continue;
        };
        if !couvre(plages, c) {
            // La première face lisible du candidat fait foi : un autre fichier du même
            // candidat est une autre version de Windows, pas une autre couverture.
            return None;
        }
        let index = *index;
        if let Some(Fiche::Lue { retenue: Some(r), .. }) = catalogue.get(&chemin) {
            return Some(r.clone());
        }
        // Relue : la couverture seule avait été gardée.
        let octets = lire_police(&chemin, TAILLE_MAX)?;
        if examiner(&octets, candidat.famille).is_none_or(|(i, _)| i != index) {
            catalogue.insert(chemin, Fiche::Inutilisable);
            return None;
        }
        // Fuite volontaire : la police sert jusqu'à la fin du processus, egui la lit sans copie.
        let octets: &'static [u8] = Box::leak(octets.into_boxed_slice());
        let retenue = Retenue {
            donnee: Arc::new(FontData {
                index,
                ..FontData::from_static(octets)
            }),
        };
        if let Some(Fiche::Lue { retenue: r, .. }) = catalogue.get_mut(&chemin) {
            *r = Some(retenue.clone());
        }
        return Some(retenue);
    }
    None
}

/// Le candidat couvre-t-il `c` ? (sa couverture est lue au besoin, sans garder les octets)
fn couvre_deja(dossier: &Path, candidat: &Candidat, c: char) -> bool {
    let mut catalogue = verrou(&CATALOGUE);
    candidat
        .fichiers
        .iter()
        .find_map(
            |nom| match fiche(&mut catalogue, &dossier.join(nom), candidat.famille) {
                Fiche::Lue { plages, .. } => Some(couvre(plages, c)),
                Fiche::Inutilisable => None,
            },
        )
        .unwrap_or(false)
}

/// Polices embarquées d'egui seules, pour savoir si un caractère s'affiche sans secours (même
/// règle qu'egui : caractères invisibles, espaces fines, caractères ignorés compris).
fn embarquees_couvrent(c: char) -> bool {
    static EMBARQUEES: OnceLock<Fonts> = OnceLock::new();
    let fonts = EMBARQUEES.get_or_init(|| {
        Fonts::new(
            1.0,
            2048,
            egui::epaint::AlphaFromCoverage::default(),
            FontDefinitions::default(),
        )
    });
    // La proportionnelle (Ubuntu-Light et émojis) est contenue dans toutes les autres familles.
    fonts.has_glyph(&FontId::proportional(14.0), c)
}

// --- État par contexte egui ---

/// Messages « aucun caractère de secours » au plus, par contexte (le reste est compté).
const MESSAGES_MAX: usize = 10;

struct EtatSecours {
    dossier: Option<PathBuf>,
    candidats: &'static [Candidat],
    /// Définitions sans secours (celles d'egui, plus Consolas : D-027).
    base: Arc<FontDefinitions>,
    /// Polices de secours chargées dans ce contexte, par rang de candidat.
    chargees: BTreeMap<usize, Retenue>,
    /// Caractères déjà examinés.
    vus: HashSet<char>,
    /// Textes examinés à la passe précédente (gardés : leur adresse ne peut pas resservir).
    galleys: HashMap<usize, Arc<Galley>>,
    /// Caractères sans police, signalés ou comptés.
    sans_police: usize,
}

impl EtatSecours {
    /// Examine les textes peints ; rend les nouvelles définitions si une police s'ajoute.
    fn examiner_textes(&mut self, peints: Vec<Arc<Galley>>) -> Option<FontDefinitions> {
        let mut nouveaux = Vec::new();
        let mut memo = HashMap::with_capacity(peints.len());
        for g in peints {
            let cle = Arc::as_ptr(&g) as usize;
            if !self.galleys.contains_key(&cle) && !g.job.text.is_ascii() {
                for c in g.job.text.chars() {
                    if !c.is_ascii() && !c.is_control() && self.vus.insert(c) {
                        nouveaux.push(c);
                    }
                }
            }
            memo.insert(cle, g);
        }
        self.galleys = memo;
        let avant = self.chargees.len();
        for c in nouveaux {
            self.resoudre(c);
        }
        (self.chargees.len() != avant).then(|| self.definitions())
    }

    /// Cherche une police pour `c` si les polices embarquées ne l'ont pas.
    fn resoudre(&mut self, c: char) {
        if embarquees_couvrent(c) {
            return;
        }
        let rangs = ordre(c, self.candidats);
        if rangs.is_empty() {
            return; // usage privé, non-caractère : jamais cherché
        }
        if let Some(dossier) = self.dossier.clone() {
            for rang in rangs {
                let candidat = &self.candidats[rang];
                if self.chargees.contains_key(&rang) {
                    if couvre_deja(&dossier, candidat, c) {
                        return;
                    }
                    continue;
                }
                if let Some(r) = retenir(&dossier, candidat, c) {
                    self.chargees.insert(rang, r);
                    return;
                }
            }
        }
        self.sans_police += 1;
        if self.sans_police <= MESSAGES_MAX {
            eprintln!(
                "36note : aucune police du système ne contient U+{:04X} (carré de remplacement)",
                u32::from(c)
            );
        } else if self.sans_police == MESSAGES_MAX + 1 {
            eprintln!("36note : d’autres caractères sans police ne sont plus signalés");
        }
    }

    /// Base, plus les polices de secours à la fin de chaque famille, dans l'ordre des
    /// candidats.
    fn definitions(&self) -> FontDefinitions {
        composer(&self.base, &self.chargees, self.candidats)
    }
}

/// Nom d'une police de secours dans les définitions egui.
fn nom_egui(candidat: &Candidat) -> String {
    format!("36note-secours-{}", candidat.famille)
}

fn composer(
    base: &FontDefinitions,
    chargees: &BTreeMap<usize, Retenue>,
    candidats: &[Candidat],
) -> FontDefinitions {
    let mut defs = base.clone();
    for (rang, r) in chargees {
        defs.font_data
            .insert(nom_egui(&candidats[*rang]), r.donnee.clone());
    }
    for liste in defs.families.values_mut() {
        liste.extend(chargees.keys().map(|rang| nom_egui(&candidats[*rang])));
    }
    defs
}

type Partage = Arc<Mutex<EtatSecours>>;

/// `NOTE36_MESURE` : le temps de chargement des polices de secours est écrit sur la sortie
/// d'erreur.
static MESURE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Active l'écriture des temps de chargement (`NOTE36_MESURE`).
pub fn mesurer(oui: bool) {
    MESURE.store(oui, std::sync::atomic::Ordering::Relaxed);
}

fn cle_etat() -> Id {
    Id::new("36note-polices-secours")
}

fn cle_base() -> Id {
    Id::new("36note-polices-base")
}

/// Pose les définitions de base (egui + Consolas, D-027) ; les polices de secours déjà chargées
/// leur restent ajoutées. Remplace `ctx.set_fonts` pour toute l'application.
pub fn poser_base(ctx: &Context, base: FontDefinitions) {
    let base = Arc::new(base);
    ctx.data_mut(|d| d.insert_temp(cle_base(), base.clone()));
    let defs = match ctx.data(|d| d.get_temp::<Partage>(cle_etat())) {
        Some(etat) => {
            let mut e = verrou(&etat);
            e.base = base;
            e.definitions()
        }
        None => (*base).clone(),
    };
    ctx.set_fonts(defs);
}

/// Branche les polices de secours sur le contexte (une fois) : dossier des polices de Windows.
pub fn installer(ctx: &Context) {
    installer_depuis(ctx, polices::dossier_systeme(), &CANDIDATS);
}

/// Comme [`installer`], avec un dossier et une liste de candidats donnés (essais).
pub fn installer_depuis(ctx: &Context, dossier: Option<PathBuf>, candidats: &'static [Candidat]) {
    if let Some(etat) = ctx.data(|d| d.get_temp::<Partage>(cle_etat())) {
        let mut e = verrou(&etat);
        e.dossier = dossier;
        e.candidats = candidats;
        return;
    }
    let base = ctx
        .data(|d| d.get_temp::<Arc<FontDefinitions>>(cle_base()))
        .unwrap_or_default();
    let etat: Partage = Arc::new(Mutex::new(EtatSecours {
        dossier,
        candidats,
        base,
        chargees: BTreeMap::new(),
        vus: HashSet::new(),
        galleys: HashMap::new(),
        sans_police: 0,
    }));
    ctx.data_mut(|d| d.insert_temp(cle_etat(), etat.clone()));
    ctx.on_end_pass(
        "36note-polices-secours",
        Arc::new(move |ctx: &Context| fin_de_passe(ctx, &etat)),
    );
}

/// Noms des polices de secours chargées dans ce contexte (essais).
#[cfg(test)]
pub fn chargees(ctx: &Context) -> Vec<&'static str> {
    ctx.data(|d| d.get_temp::<Partage>(cle_etat()))
        .map(|etat| {
            let e = verrou(&etat);
            e.chargees.keys().map(|r| e.candidats[*r].famille).collect()
        })
        .unwrap_or_default()
}

/// Textes d'une forme (formes imbriquées comprises).
fn recueillir(forme: &Shape, sortie: &mut Vec<Arc<Galley>>) {
    match forme {
        Shape::Text(t) => sortie.push(t.galley.clone()),
        Shape::Vec(formes) => formes.iter().for_each(|f| recueillir(f, sortie)),
        _ => {}
    }
}

/// Fin de passe : textes peints de toutes les couches, polices ajoutées au besoin et passe
/// rejouée.
fn fin_de_passe(ctx: &Context, etat: &Partage) {
    let mut calques: Vec<LayerId> = ctx.memory(|m| m.layer_ids().collect());
    calques.push(LayerId::background());
    let mut peints = Vec::new();
    ctx.graphics(|g| {
        for calque in &calques {
            if let Some(liste) = g.get(*calque) {
                for forme in liste.all_entries() {
                    recueillir(&forme.shape, &mut peints);
                }
            }
        }
    });
    let debut = std::time::Instant::now();
    let mut e = verrou(etat);
    let defs = e.examiner_textes(peints);
    if let Some(defs) = defs {
        if MESURE.load(std::sync::atomic::Ordering::Relaxed) {
            let noms: Vec<&str> = e.chargees.keys().map(|r| e.candidats[*r].famille).collect();
            eprintln!(
                "36note : polices de secours {noms:?} prêtes en {} ms",
                debut.elapsed().as_millis()
            );
        }
        drop(e);
        ctx.set_fonts(defs);
        ctx.request_discard("polices de secours (FR-135)");
        ctx.request_repaint();
    }
}

/// Famille egui (pour les essais) : sert à vérifier qu'une police est bien en fin de liste.
#[cfg(test)]
pub fn nom_de_secours(famille: &str) -> String {
    format!("36note-secours-{famille}")
}

#[cfg(test)]
pub(crate) mod tests;
#[cfg(test)]
mod tests_ecrans;
