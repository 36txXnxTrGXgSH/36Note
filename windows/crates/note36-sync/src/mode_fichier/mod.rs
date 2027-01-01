//! Mode fichier (FR-079) : un dossier (OneDrive, Dropbox, clé USB) qui contient un fichier par
//! élément, **tout chiffré par une phrase de synchronisation** (cahier des charges § 3).
//!
//! ```text
//! <dossier>/36note-sync.json            en clair : format, sel, itérations, contrôle, création
//! <dossier>/elements/<id>.36e           chiffré du JSON de l'Item
//! <dossier>/images/<id>.36i             chiffré du fichier images/<id>.img (déjà chiffré)
//! <dossier>/suppressions/<appareil>.36e chiffré des avis de suppression de l'appareil
//! <dossier>/appareils/<appareil>.36e    chiffré du registre de l'appareil
//! <dossier>/conflits/<nom>.36e          copies de conflit du service cloud, rangées (FR-080)
//! <dossier>/manifeste.36e               chiffré de la liste complète des éléments (D-032)
//! ```
//!
//! - Clé = PBKDF2-HMAC-SHA256 de la phrase (UTF-8), sel de 16 octets, 210 000 itérations ;
//!   chiffrement AES-256-GCM, charge base64 — les primitives de `note36_core::chiffrement`
//!   (FR-003). Le contrôle est le chiffré de [`JETON_CONTROLE_SYNC`].
//! - Les noms de fichiers sont des identifiants (lettres, chiffres, `-`, `_`) : ni titre ni texte
//!   n'apparaît en clair dans le dossier. La phrase n'est jamais écrite ; seule la clé dérivée
//!   reste en mémoire (effacée avec le [`DossierSync`]).
//! - Un fichier par élément : deux appareils qui modifient des notes différentes n'écrivent
//!   jamais le même fichier (pas de « copie en conflit » du cloud).
//! - Chaque fichier est écrit atomiquement (temporaire puis renommage, `ecrire_atomique`). Les
//!   temporaires d'une écriture interrompue (`<nom>-<uuid>.tmp`) sont nettoyés à l'ouverture
//!   quand ils ont plus de [`AGE_TEMPORAIRE_PARTAGE`] (FR-101) : un autre appareil peut être en
//!   train d'écrire, et le service de stockage peut livrer un fichier avec retard.
//! - Un élément lu doit porter l'identifiant de son fichier (FR-101) : un fichier recopié sous
//!   un autre nom, ou remis en arrière par le service, est refusé
//!   ([`ErreurSync::IdentiteIncorrecte`]).

mod format;

#[cfg(test)]
mod tests;

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Map;

use note36_core::chiffrement::{
    self, Cle, ErreurChiffrement, ITERATIONS, TAILLE_SEL, chiffrer, chiffrer_texte, dechiffrer, deriver_cle,
};
use note36_core::magasin::{ErreurMagasin, ecrire_atomique, maintenant_ms};
use note36_core::modele::Item;

pub use format::{AvisDeSuppression, AvisSuppression, EnTete, FORMAT, ManifesteDossier, RegistreAppareil};

/// Clair du contrôle de la phrase.
pub const JETON_CONTROLE_SYNC: &str = "36note-sync-check-v1";
/// En-tête en clair du dossier.
pub const FICHIER_EN_TETE: &str = "36note-sync.json";
/// Longueur maximale d'un identifiant utilisé comme nom de fichier.
pub const IDENTIFIANT_MAX: usize = 100;
/// Âge au-delà duquel un temporaire du dossier partagé est un reste d'écriture interrompue.
pub const AGE_TEMPORAIRE_PARTAGE: Duration = Duration::from_secs(24 * 60 * 60);
/// Bornes acceptées pour les itérations lues dans un en-tête (au-delà, l'ouverture prendrait
/// des heures : en-tête abîmé ou malveillant).
const ITERATIONS_LUES: std::ops::RangeInclusive<u32> = 1_000..=10_000_000;

const DOSSIER_ELEMENTS: &str = "elements";
const DOSSIER_IMAGES: &str = "images";
const DOSSIER_SUPPRESSIONS: &str = "suppressions";
const DOSSIER_APPAREILS: &str = "appareils";
/// Copies de conflit d'un service cloud, rangées après la synchro (FR-080).
const DOSSIER_CONFLITS: &str = "conflits";
const EXTENSION_CHIFFRE: &str = "36e";
const FICHIER_MANIFESTE: &str = "manifeste.36e";
const EXTENSION_IMAGE: &str = "36i";

/// Erreurs du mode fichier. Aucune ne cite la phrase, une clé ou un contenu en clair.
#[derive(Debug, thiserror::Error)]
pub enum ErreurSync {
    /// La phrase n'ouvre pas ce dossier. Rien n'a été écrit.
    #[error("phrase de synchronisation incorrecte")]
    PhraseIncorrecte,

    /// Phrase vide (ou faite d'espaces) à la création.
    #[error("la phrase de synchronisation ne peut pas être vide")]
    PhraseVide,

    /// Les deux saisies de la phrase diffèrent à la création.
    #[error("les deux saisies de la phrase de synchronisation diffèrent")]
    PhrasesDifferentes,

    /// Le dossier contient déjà un dossier de synchronisation.
    #[error("ce dossier contient déjà une synchronisation 36Note")]
    DejaInitialise,

    /// Pas de `36note-sync.json` : ce n'est pas un dossier de synchronisation.
    #[error("ce dossier n'est pas un dossier de synchronisation 36Note")]
    PasUnDossierSync,

    /// En-tête illisible ou d'un format inconnu de cette version.
    #[error("en-tête du dossier de synchronisation illisible ou de format inconnu ({0})")]
    EnTete(String),

    /// Identifiant inutilisable comme nom de fichier.
    #[error("identifiant invalide pour le dossier de synchronisation : {0:?}")]
    IdentifiantInvalide(String),

    /// Un fichier du dossier ne se déchiffre pas (abîmé, ou d'un autre dossier).
    #[error("fichier illisible dans le dossier de synchronisation : « {} »", .0.display())]
    FichierIllisible(PathBuf),

    /// Le fichier `elements/<id>.36e` contient un autre élément, ou un fichier
    /// `suppressions/<appareil>.36e` / `appareils/<appareil>.36e` celui d'un autre appareil :
    /// recopié sous un autre nom, ou remis en arrière par le service de stockage. Jamais pris
    /// pour celui demandé.
    #[error("le fichier « {} » contient l'élément {lu:?} au lieu de {attendu:?}", chemin.display())]
    IdentiteIncorrecte {
        chemin: PathBuf,
        attendu: String,
        lu: String,
    },

    #[error("impossible de {action} « {} » : {source}", chemin.display())]
    Io {
        action: &'static str,
        chemin: PathBuf,
        #[source]
        source: io::Error,
    },

    #[error(transparent)]
    Chiffrement(#[from] ErreurChiffrement),

    #[error(transparent)]
    Ecriture(#[from] ErreurMagasin),

    #[error("mise en JSON impossible")]
    Serialisation,
}

/// Résultat du mode fichier.
pub type Resultat<T> = Result<T, ErreurSync>;

fn io<'a>(action: &'static str, chemin: &'a Path) -> impl FnOnce(io::Error) -> ErreurSync + 'a {
    move |source| ErreurSync::Io {
        action,
        chemin: chemin.to_path_buf(),
        source,
    }
}

/// Nom d'un temporaire de `ecrire_atomique` : `<nom>-<uuid>.tmp` (UUID en 8-4-4-4-12 chiffres
/// hexadécimaux), nom non vide.
fn est_temporaire(nom: &str) -> bool {
    let Some(sans_extension) = nom.strip_suffix(".tmp") else {
        return false;
    };
    let Some(debut) = sans_extension.len().checked_sub(36) else {
        return false;
    };
    if debut < 2 || !sans_extension.is_char_boundary(debut) || !sans_extension[..debut].ends_with('-') {
        return false;
    }
    sans_extension[debut..].bytes().enumerate().all(|(i, o)| match i {
        8 | 13 | 18 | 23 => o == b'-',
        _ => o.is_ascii_hexdigit(),
    })
}

/// Un identifiant (élément, image, appareil) sert de nom de fichier : lettres et chiffres ASCII,
/// `-` et `_`, 1 à 100 caractères. Les UUID d'Android et du PC conviennent.
pub fn identifiant_valide(id: &str) -> bool {
    (1..=IDENTIFIANT_MAX).contains(&id.len())
        && id
            .bytes()
            .all(|o| o.is_ascii_alphanumeric() || o == b'-' || o == b'_')
}

fn verifier_identifiant(id: &str) -> Resultat<()> {
    if identifiant_valide(id) {
        Ok(())
    } else {
        Err(ErreurSync::IdentifiantInvalide(id.to_owned()))
    }
}

/// Un fichier de `elements/` : nom sans l'extension, chemin, date et taille.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FichierElement {
    pub nom: String,
    pub chemin: PathBuf,
    pub modifie: SystemTime,
    pub taille: u64,
}

/// Un dossier de synchronisation ouvert : sa racine et la clé dérivée de la phrase.
pub struct DossierSync {
    racine: PathBuf,
    en_tete: EnTete,
    cle: Cle,
}

impl std::fmt::Debug for DossierSync {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DossierSync")
            .field("racine", &self.racine)
            .finish_non_exhaustive()
    }
}

impl DossierSync {
    /// Crée un dossier de synchronisation dans `racine` (créée au besoin). La phrase est
    /// demandée deux fois (`phrase`, `confirmation`) ; si elles diffèrent, ou si la phrase est
    /// vide, rien n'est écrit.
    pub fn creer(racine: impl Into<PathBuf>, phrase: &str, confirmation: &str) -> Resultat<Self> {
        Self::creer_avec(racine.into(), phrase, confirmation, ITERATIONS)
    }

    pub(crate) fn creer_avec(
        racine: PathBuf,
        phrase: &str,
        confirmation: &str,
        iterations: u32,
    ) -> Resultat<Self> {
        if phrase.trim().is_empty() {
            return Err(ErreurSync::PhraseVide);
        }
        if phrase != confirmation {
            return Err(ErreurSync::PhrasesDifferentes);
        }
        let chemin = racine.join(FICHIER_EN_TETE);
        if chemin.exists() {
            return Err(ErreurSync::DejaInitialise);
        }
        // Sel tiré par le générateur du système (celui des clés d'images).
        let hasard = Cle::aleatoire();
        let sel = &hasard.octets()[..TAILLE_SEL];
        let cle = deriver_cle(phrase, sel, iterations);
        let en_tete = EnTete {
            format: FORMAT,
            sel: chiffrement::en_base64(sel),
            iterations,
            check: chiffrer_texte(&cle, JETON_CONTROLE_SYNC)?,
            cree_le: maintenant_ms(),
            extra: Map::new(),
        };
        for sous_dossier in [
            DOSSIER_ELEMENTS,
            DOSSIER_IMAGES,
            DOSSIER_SUPPRESSIONS,
            DOSSIER_APPAREILS,
        ] {
            let dossier = racine.join(sous_dossier);
            fs::create_dir_all(&dossier).map_err(io("créer le dossier", &dossier))?;
        }
        let octets = serde_json::to_vec_pretty(&en_tete).map_err(|_| ErreurSync::Serialisation)?;
        ecrire_atomique(&chemin, &octets)?;
        Ok(Self { racine, en_tete, cle })
    }

    /// Ouvre un dossier existant. Mauvaise phrase → [`ErreurSync::PhraseIncorrecte`], rien
    /// n'est écrit.
    pub fn ouvrir(racine: impl Into<PathBuf>, phrase: &str) -> Resultat<Self> {
        let racine = racine.into();
        let chemin = racine.join(FICHIER_EN_TETE);
        let octets = match fs::read(&chemin) {
            Ok(octets) => octets,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Err(ErreurSync::PasUnDossierSync),
            Err(e) => return Err(io("lire", &chemin)(e)),
        };
        let en_tete: EnTete = serde_json::from_slice(octets.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&octets))
            .map_err(|e| ErreurSync::EnTete(e.to_string()))?;
        if en_tete.format != FORMAT {
            return Err(ErreurSync::EnTete(format!("format {}", en_tete.format)));
        }
        if !ITERATIONS_LUES.contains(&en_tete.iterations) {
            return Err(ErreurSync::EnTete(format!("{} itérations", en_tete.iterations)));
        }
        let sel = chiffrement::depuis_base64(&en_tete.sel).map_err(|_| ErreurSync::EnTete("sel".into()))?;
        let cle = deriver_cle(phrase, &sel, en_tete.iterations);
        let controle_bon =
            dechiffrer(&cle, &en_tete.check).is_ok_and(|clair| clair == JETON_CONTROLE_SYNC.as_bytes());
        if !controle_bon {
            return Err(ErreurSync::PhraseIncorrecte);
        }
        let dossier = Self { racine, en_tete, cle };
        dossier.nettoyer_temporaires(AGE_TEMPORAIRE_PARTAGE);
        Ok(dossier)
    }

    /// Supprime les temporaires `<nom>-<uuid>.tmp` plus vieux que `age`, à la racine et dans
    /// chaque sous-dossier ; rend le nombre supprimé. Rien d'autre n'est jamais touché ; un
    /// fichier qui résiste (ouvert ailleurs) est laissé.
    pub fn nettoyer_temporaires(&self, age: Duration) -> usize {
        let maintenant = SystemTime::now();
        let mut supprimes = 0;
        let sous_dossiers = [
            DOSSIER_ELEMENTS,
            DOSSIER_IMAGES,
            DOSSIER_SUPPRESSIONS,
            DOSSIER_APPAREILS,
        ];
        let dossiers = std::iter::once(self.racine.clone()).chain(sous_dossiers.map(|d| self.racine.join(d)));
        for dossier in dossiers {
            let Ok(entrees) = fs::read_dir(&dossier) else {
                continue;
            };
            for entree in entrees.flatten() {
                if !entree.file_name().to_str().is_some_and(est_temporaire) {
                    continue;
                }
                let vieux = entree
                    .metadata()
                    .ok()
                    .filter(|m| m.is_file())
                    .and_then(|m| m.modified().ok())
                    .is_some_and(|date| maintenant.duration_since(date).is_ok_and(|d| d > age));
                if vieux && fs::remove_file(entree.path()).is_ok() {
                    supprimes += 1;
                }
            }
        }
        supprimes
    }

    /// Racine du dossier.
    pub fn racine(&self) -> &Path {
        &self.racine
    }

    /// En-tête lu ou écrit.
    pub fn en_tete(&self) -> &EnTete {
        &self.en_tete
    }

    fn chemin(&self, sous_dossier: &str, id: &str, extension: &str) -> Resultat<PathBuf> {
        verifier_identifiant(id)?;
        Ok(self.racine.join(sous_dossier).join(format!("{id}.{extension}")))
    }

    /// Chiffre et écrit `octets` (atomiquement).
    fn ecrire_chiffre(&self, chemin: &Path, octets: &[u8]) -> Resultat<()> {
        if let Some(dossier) = chemin.parent() {
            fs::create_dir_all(dossier).map_err(io("créer le dossier", dossier))?;
        }
        let charge = chiffrer(&self.cle, octets)?;
        ecrire_atomique(chemin, charge.as_bytes())?;
        Ok(())
    }

    /// Lit et déchiffre un fichier ; `None` s'il n'existe pas.
    fn lire_chiffre(&self, chemin: &Path) -> Resultat<Option<Vec<u8>>> {
        let charge = match fs::read_to_string(chemin) {
            Ok(charge) => charge,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) if e.kind() == io::ErrorKind::InvalidData => {
                return Err(ErreurSync::FichierIllisible(chemin.to_path_buf()));
            }
            Err(e) => return Err(io("lire", chemin)(e)),
        };
        dechiffrer(&self.cle, &charge)
            .map(Some)
            .map_err(|_| ErreurSync::FichierIllisible(chemin.to_path_buf()))
    }

    fn ecrire_json<T: Serialize>(&self, chemin: &Path, valeur: &T) -> Resultat<()> {
        let json =
            zeroize::Zeroizing::new(serde_json::to_vec(valeur).map_err(|_| ErreurSync::Serialisation)?);
        self.ecrire_chiffre(chemin, &json)
    }

    fn lire_json<T: DeserializeOwned>(&self, chemin: &Path) -> Resultat<Option<T>> {
        let Some(json) = self.lire_chiffre(chemin)? else {
            return Ok(None);
        };
        let json = zeroize::Zeroizing::new(json);
        serde_json::from_slice(&json)
            .map(Some)
            .map_err(|_| ErreurSync::FichierIllisible(chemin.to_path_buf()))
    }

    /// Identifiants des fichiers `<id>.<extension>` d'un sous-dossier, triés.
    fn ids(&self, sous_dossier: &str, extension: &str) -> Resultat<Vec<String>> {
        let dossier = self.racine.join(sous_dossier);
        let entrees = match fs::read_dir(&dossier) {
            Ok(entrees) => entrees,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(io("lister", &dossier)(e)),
        };
        let suffixe = format!(".{extension}");
        let mut ids: Vec<String> = entrees
            .flatten()
            .filter_map(|e| {
                e.file_name()
                    .to_str()
                    .and_then(|n| n.strip_suffix(&suffixe))
                    .map(str::to_owned)
            })
            .filter(|id| identifiant_valide(id))
            .collect();
        ids.sort();
        Ok(ids)
    }

    fn retirer(&self, chemin: &Path) -> Resultat<bool> {
        match fs::remove_file(chemin) {
            Ok(()) => Ok(true),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
            Err(e) => Err(io("supprimer", chemin)(e)),
        }
    }

    // ---------------------------------------------------------------- éléments

    /// Écrit `elements/<id>.36e` : le JSON de l'élément (champs inconnus compris), chiffré. Une
    /// note protégée y reste sous sa forme chiffrée (`encrypted`), chiffrée une seconde fois.
    pub fn ecrire_element(&self, item: &Item) -> Resultat<()> {
        let chemin = self.chemin(DOSSIER_ELEMENTS, &item.id, EXTENSION_CHIFFRE)?;
        self.ecrire_json(&chemin, item)
    }

    /// Lit un élément ; `None` s'il n'est pas dans le dossier.
    ///
    /// L'élément lu doit porter `id` : sinon [`ErreurSync::IdentiteIncorrecte`] (fichier
    /// recopié sous un autre nom, ou remis en arrière par le service de stockage).
    pub fn lire_element(&self, id: &str) -> Resultat<Option<Item>> {
        let chemin = self.chemin(DOSSIER_ELEMENTS, id, EXTENSION_CHIFFRE)?;
        let Some(item) = self.lire_json::<Item>(&chemin)? else {
            return Ok(None);
        };
        if item.id != id {
            return Err(ErreurSync::IdentiteIncorrecte {
                chemin,
                attendu: id.to_owned(),
                lu: item.id,
            });
        }
        Ok(Some(item))
    }

    /// Retire le fichier d'un élément ; `false` s'il n'y était pas.
    pub fn retirer_element(&self, id: &str) -> Resultat<bool> {
        let chemin = self.chemin(DOSSIER_ELEMENTS, id, EXTENSION_CHIFFRE)?;
        self.retirer(&chemin)
    }

    /// Identifiants des éléments présents, triés.
    pub fn ids_elements(&self) -> Resultat<Vec<String>> {
        self.ids(DOSSIER_ELEMENTS, EXTENSION_CHIFFRE)
    }

    /// Tous les fichiers `.36e` de `elements/`, quel que soit leur nom — y compris les copies de
    /// conflit d'un service cloud (`<id> (1).36e`, `<id>-NOM-PC.36e`…) — avec leur date et leur
    /// taille (cache de la synchro, FR-080). Triés par nom.
    pub fn fichiers_elements(&self) -> Resultat<Vec<FichierElement>> {
        Self::fichiers_chiffres(&self.racine.join(DOSSIER_ELEMENTS))
    }

    /// Fichiers `.36e` de `dossier` (pas de ses sous-dossiers), triés par nom.
    fn fichiers_chiffres(dossier: &Path) -> Resultat<Vec<FichierElement>> {
        let entrees = match fs::read_dir(dossier) {
            Ok(entrees) => entrees,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(io("lister", dossier)(e)),
        };
        let suffixe = format!(".{EXTENSION_CHIFFRE}");
        let mut fichiers = Vec::new();
        for entree in entrees.flatten() {
            let Some(nom) = entree
                .file_name()
                .to_str()
                .and_then(|n| n.strip_suffix(&suffixe))
                .map(str::to_owned)
            else {
                continue;
            };
            let Ok(meta) = entree.metadata() else { continue };
            if !meta.is_file() {
                continue;
            }
            fichiers.push(FichierElement {
                nom,
                chemin: entree.path(),
                modifie: meta.modified().unwrap_or(SystemTime::UNIX_EPOCH),
                taille: meta.len(),
            });
        }
        fichiers.sort_by(|a, b| a.nom.cmp(&b.nom));
        Ok(fichiers)
    }

    /// Lit un fichier d'élément par son chemin, **sans** vérifier que son nom est l'identifiant
    /// (sert à reconnaître les copies de conflit). `None` s'il a disparu.
    pub fn lire_fichier_element(&self, fichier: &FichierElement) -> Resultat<Option<Item>> {
        self.lire_json(&fichier.chemin)
    }

    /// Range une copie de conflit dans `conflits/` (même nom, suffixé s'il est déjà pris) : elle
    /// ne sera plus lue, mais rien n'est détruit.
    pub fn ranger_copie(&self, fichier: &FichierElement) -> Resultat<()> {
        let dossier = self.racine.join(DOSSIER_CONFLITS);
        fs::create_dir_all(&dossier).map_err(io("créer le dossier", &dossier))?;
        let mut cible = dossier.join(format!("{}.{EXTENSION_CHIFFRE}", fichier.nom));
        let mut n = 1;
        while cible.exists() {
            cible = dossier.join(format!("{}-{n}.{EXTENSION_CHIFFRE}", fichier.nom));
            n += 1;
        }
        match fs::rename(&fichier.chemin, &cible) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(io("ranger", &fichier.chemin)(e)),
        }
    }

    // ---------------------------------------------------------------- manifeste

    /// Écrit `manifeste.36e` (D-032).
    pub fn ecrire_manifeste(&self, manifeste: &ManifesteDossier) -> Resultat<()> {
        self.ecrire_json(&self.racine.join(FICHIER_MANIFESTE), manifeste)
    }

    /// `manifeste.36e` ; `None` s'il n'existe pas encore.
    pub fn lire_manifeste(&self) -> Resultat<Option<ManifesteDossier>> {
        self.lire_json(&self.racine.join(FICHIER_MANIFESTE))
    }

    /// Manifestes qu'un service cloud a renommés (`manifeste (1).36e`, `manifeste-PC.36e`…) quand
    /// deux appareils l'ont écrit chacun de son côté. Les illisibles sont omis.
    pub fn manifestes_renommes(&self) -> Resultat<Vec<(FichierElement, ManifesteDossier)>> {
        let principal = FICHIER_MANIFESTE.trim_end_matches(".36e");
        let mut manifestes = Vec::new();
        for fichier in Self::fichiers_chiffres(&self.racine)? {
            if fichier.nom != principal
                && fichier.nom.starts_with(principal)
                && let Ok(Some(manifeste)) = self.lire_json(&fichier.chemin)
            {
                manifestes.push((fichier, manifeste));
            }
        }
        Ok(manifestes)
    }

    // ---------------------------------------------------------------- images

    /// Écrit `images/<id>.36i` : le contenu du fichier `images/<id>.img` du magasin (déjà
    /// chiffré par la clé de l'image), chiffré par la phrase.
    pub fn ecrire_image(&self, id: &str, contenu_img: &[u8]) -> Resultat<()> {
        let chemin = self.chemin(DOSSIER_IMAGES, id, EXTENSION_IMAGE)?;
        self.ecrire_chiffre(&chemin, contenu_img)
    }

    /// Contenu `.img` d'une image ; `None` si elle n'est pas dans le dossier.
    pub fn lire_image(&self, id: &str) -> Resultat<Option<Vec<u8>>> {
        let chemin = self.chemin(DOSSIER_IMAGES, id, EXTENSION_IMAGE)?;
        self.lire_chiffre(&chemin)
    }

    /// Retire une image ; `false` si elle n'y était pas.
    pub fn retirer_image(&self, id: &str) -> Resultat<bool> {
        let chemin = self.chemin(DOSSIER_IMAGES, id, EXTENSION_IMAGE)?;
        self.retirer(&chemin)
    }

    /// Identifiants des images présentes, triés.
    pub fn ids_images(&self) -> Resultat<Vec<String>> {
        self.ids(DOSSIER_IMAGES, EXTENSION_IMAGE)
    }

    // ---------------------------------------------------------------- avis de suppression

    /// Écrit les avis de suppression publiés par `appareil`. (L'avis de suppression du PC,
    /// FR-074, et leur échange, FR-080, s'appuieront sur ce fichier.)
    ///
    /// L'appareil est inscrit dans le fichier (`appareil`), quel que soit celui de `avis`.
    pub fn ecrire_suppressions(&self, appareil: &str, avis: &AvisDeSuppression) -> Resultat<()> {
        let chemin = self.chemin(DOSSIER_SUPPRESSIONS, appareil, EXTENSION_CHIFFRE)?;
        let avis = AvisDeSuppression {
            appareil: appareil.to_owned(),
            ..avis.clone()
        };
        self.ecrire_json(&chemin, &avis)
    }

    /// Avis de suppression publiés par `appareil` (vides s'il n'en a publié aucun).
    ///
    /// Un fichier qui inscrit un autre appareil est refusé ([`ErreurSync::IdentiteIncorrecte`]) ;
    /// un fichier ancien, sans appareil inscrit, est accepté.
    pub fn lire_suppressions(&self, appareil: &str) -> Resultat<AvisDeSuppression> {
        let chemin = self.chemin(DOSSIER_SUPPRESSIONS, appareil, EXTENSION_CHIFFRE)?;
        let avis: AvisDeSuppression = self.lire_json(&chemin)?.unwrap_or_default();
        verifier_appareil(chemin, appareil, &avis.appareil)?;
        Ok(avis)
    }

    /// Appareils qui ont publié des avis de suppression.
    pub fn appareils_avec_suppressions(&self) -> Resultat<Vec<String>> {
        self.ids(DOSSIER_SUPPRESSIONS, EXTENSION_CHIFFRE)
    }

    // ---------------------------------------------------------------- registres

    /// Écrit le registre de `appareil` (nom, dernière synchro, empreintes connues).
    /// L'appareil est inscrit dans le fichier (`appareil`), quel que soit celui de `registre`.
    pub fn ecrire_registre(&self, appareil: &str, registre: &RegistreAppareil) -> Resultat<()> {
        let chemin = self.chemin(DOSSIER_APPAREILS, appareil, EXTENSION_CHIFFRE)?;
        let registre = RegistreAppareil {
            appareil: appareil.to_owned(),
            ..registre.clone()
        };
        self.ecrire_json(&chemin, &registre)
    }

    /// Registre de `appareil` ; `None` s'il ne s'est jamais synchronisé avec ce dossier.
    ///
    /// Un fichier qui inscrit un autre appareil est refusé ([`ErreurSync::IdentiteIncorrecte`]) ;
    /// un fichier ancien, sans appareil inscrit, est accepté.
    pub fn lire_registre(&self, appareil: &str) -> Resultat<Option<RegistreAppareil>> {
        let chemin = self.chemin(DOSSIER_APPAREILS, appareil, EXTENSION_CHIFFRE)?;
        let registre: Option<RegistreAppareil> = self.lire_json(&chemin)?;
        if let Some(lu) = &registre {
            verifier_appareil(chemin, appareil, &lu.appareil)?;
        }
        Ok(registre)
    }

    /// Appareils qui ont un registre dans ce dossier.
    pub fn appareils(&self) -> Resultat<Vec<String>> {
        self.ids(DOSSIER_APPAREILS, EXTENSION_CHIFFRE)
    }
}

/// Le fichier d'un appareil doit inscrire cet appareil (ou aucun, s'il est ancien).
fn verifier_appareil(chemin: PathBuf, attendu: &str, lu: &str) -> Resultat<()> {
    if lu.is_empty() || lu == attendu {
        Ok(())
    } else {
        Err(ErreurSync::IdentiteIncorrecte {
            chemin,
            attendu: attendu.to_owned(),
            lu: lu.to_owned(),
        })
    }
}

/// La phrase est-elle celle de ce dossier, sans rien garder (pour un champ de saisie) ?
pub fn phrase_correcte(racine: &Path, phrase: &str) -> bool {
    DossierSync::ouvrir(racine, phrase).is_ok()
}
