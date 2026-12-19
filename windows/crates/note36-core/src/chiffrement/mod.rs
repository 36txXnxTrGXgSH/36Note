//! Chiffrement compatible avec 36Note Android, octet pour octet (`data/Crypto.kt`, cahier des
//! charges § 2.1).
//!
//! - Clé : PBKDF2-HMAC-SHA256 du mot de passe **en UTF-8, sans normalisation Unicode**, sel de
//!   16 octets, nombre d'itérations lu dans le [`LockInfo`] (120 000 pour les anciens verrous,
//!   210 000 pour les nouveaux), 32 octets.
//! - Chiffré : AES-256-GCM, IV de 12 octets tiré par le générateur du système, étiquette de
//!   128 bits, sans données associées ; charge = `base64(iv ‖ texte_chiffré ‖ étiquette)`,
//!   alphabet standard avec remplissage, sans retour à la ligne (`Base64.NO_WRAP`).
//! - Verrou : [`LockInfo::check`] = chiffré de [`JETON_CONTROLE`] ; le mot de passe n'est jamais
//!   conservé.
//!
//! Les clés vivent dans une [`Cle`], effacée de la mémoire à sa destruction et muette dans
//! `Debug`. Aucune erreur ne cite un mot de passe, une clé ou un clair.

#[cfg(test)]
mod tests;
#[cfg(test)]
pub(crate) mod vecteurs;

use std::fmt;

use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::Engine;
use base64::alphabet;
use base64::engine::general_purpose::{GeneralPurpose, GeneralPurposeConfig};
use base64::engine::{DecodePaddingMode, general_purpose::STANDARD};
use rand::RngCore;
use rand::rngs::OsRng;
use sha2::Sha256;
use zeroize::{Zeroize, ZeroizeOnDrop};

pub use zeroize::Zeroizing;

use crate::modele::{ITERATIONS_ANCIENNES, LockInfo};

/// Texte chiffré dans [`LockInfo::check`] (`Crypto.CHECK_TOKEN`).
pub const JETON_CONTROLE: &str = "36note-unlock-check-v1";

/// Itérations PBKDF2 de tout nouveau verrou (`Crypto.PBKDF2_ITERATIONS`).
pub const ITERATIONS: u32 = 210_000;

/// Itérations des verrous d'avant leur enregistrement (`Crypto.LEGACY_PBKDF2_ITERATIONS`) :
/// valeur de [`LockInfo::iterations`] quand le champ manque.
pub const ITERATIONS_ANCIEN_VERROU: u32 = ITERATIONS_ANCIENNES.unsigned_abs();

/// Longueur d'une clé AES-256.
pub const TAILLE_CLE: usize = 32;

/// Longueur du sel d'un verrou (`Crypto.newSalt`).
pub const TAILLE_SEL: usize = 16;

/// Longueur de l'IV d'une charge.
pub const TAILLE_IV: usize = 12;

/// Longueur de l'étiquette GCM (128 bits).
pub const TAILLE_ETIQUETTE: usize = 16;

/// Plus petite charge décodée possible : IV + étiquette (clair vide). Android n'exige que
/// « plus de 12 octets » et laisse GCM refuser le reste ; le refus est ici explicite.
pub const CHARGE_MIN: usize = TAILLE_IV + TAILLE_ETIQUETTE;

/// Décodeur base64 tolérant : alphabet standard, remplissage facultatif (comme le décodeur
/// d'Android). Les blancs ASCII sont retirés avant le décodage par [`depuis_base64`].
const BASE64_TOLERANT: GeneralPurpose = GeneralPurpose::new(
    &alphabet::STANDARD,
    GeneralPurposeConfig::new().with_decode_padding_mode(DecodePaddingMode::Indifferent),
);

/// Erreurs du chiffrement. Aucune ne contient de mot de passe, de clé ni de clair.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ErreurChiffrement {
    /// La charge (ou la clé, le sel) n'est pas du base64 valide.
    #[error("donnée chiffrée illisible : base64 invalide")]
    Base64,

    /// La charge décodée ne peut pas contenir un IV et une étiquette.
    #[error("charge chiffrée trop courte : {longueur} octets, au moins {CHARGE_MIN} attendus")]
    ChargeTropCourte { longueur: usize },

    /// Étiquette GCM invalide : mauvaise clé, ou charge altérée.
    #[error("déchiffrement refusé : clé incorrecte ou contenu altéré")]
    Authentification,

    /// Le clair déchiffré n'est pas du texte UTF-8.
    #[error("le contenu déchiffré n'est pas du texte UTF-8 valide")]
    Utf8,

    /// Une clé brute n'a pas la bonne longueur.
    #[error("clé de {longueur} octets : {TAILLE_CLE} attendus")]
    LongueurCle { longueur: usize },

    /// Clair trop long pour AES-GCM (plus de 64 Gio : ne se produit pas en pratique).
    #[error("contenu trop long pour être chiffré")]
    TropLong,
}

/// Clé AES-256 : dérivée d'un mot de passe, tirée au hasard (images) ou fournie brute.
///
/// Les octets vivent dans une boîte (un déplacement de la `Cle` ne laisse pas de copie sur la
/// pile) et sont effacés à la destruction. `Debug` affiche `Cle(***)`. Pas de comparaison
/// `==` : elle ne serait pas à temps constant.
#[derive(Clone)]
pub struct Cle(Box<[u8; TAILLE_CLE]>);

impl Cle {
    /// Clé tirée par le générateur du système (clé d'une image).
    pub fn aleatoire() -> Self {
        let mut cle = Self(Box::new([0; TAILLE_CLE]));
        OsRng.fill_bytes(&mut cle.0[..]);
        cle
    }

    /// Clé brute (`Crypto.keyFromBytes`), qui doit faire 32 octets.
    pub fn depuis_octets(octets: &[u8]) -> Result<Self, ErreurChiffrement> {
        if octets.len() != TAILLE_CLE {
            return Err(ErreurChiffrement::LongueurCle {
                longueur: octets.len(),
            });
        }
        let mut cle = Self(Box::new([0; TAILLE_CLE]));
        cle.0.copy_from_slice(octets);
        Ok(cle)
    }

    /// Clé écrite en base64 (`ImageRef.key`).
    pub fn depuis_base64(texte: &str) -> Result<Self, ErreurChiffrement> {
        let octets = Zeroizing::new(depuis_base64(texte)?);
        Self::depuis_octets(&octets)
    }

    /// Les 32 octets de la clé.
    pub fn octets(&self) -> &[u8; TAILLE_CLE] {
        &self.0
    }

    /// La clé en base64 standard (`ImageRef.key`).
    pub fn en_base64(&self) -> String {
        en_base64(&self.0[..])
    }

    fn chiffreur(&self) -> Aes256Gcm {
        Aes256Gcm::new((&*self.0).into())
    }
}

impl Zeroize for Cle {
    fn zeroize(&mut self) {
        self.0.zeroize();
    }
}

impl Drop for Cle {
    fn drop(&mut self) {
        self.zeroize();
    }
}

impl ZeroizeOnDrop for Cle {}

impl fmt::Debug for Cle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Cle(***)")
    }
}

/// Base64 standard avec remplissage, sans retour à la ligne (`Crypto.b64`).
pub fn en_base64(octets: &[u8]) -> String {
    STANDARD.encode(octets)
}

/// Décode du base64 standard (`Crypto.unb64`), en tolérant les blancs ASCII (retours à la
/// ligne d'un fichier, espaces) et l'absence de remplissage.
pub fn depuis_base64(texte: &str) -> Result<Vec<u8>, ErreurChiffrement> {
    let resultat = if texte.bytes().any(|o| o.is_ascii_whitespace()) {
        let compact: Vec<u8> = texte.bytes().filter(|o| !o.is_ascii_whitespace()).collect();
        BASE64_TOLERANT.decode(compact)
    } else {
        BASE64_TOLERANT.decode(texte)
    };
    resultat.map_err(|_| ErreurChiffrement::Base64)
}

/// Dérive la clé d'un mot de passe (`Crypto.deriveKey`) : PBKDF2-HMAC-SHA256, mot de passe en
/// UTF-8 tel quel (« É » composé et « É » décomposé donnent deux clés différentes, comme sur
/// Android), 32 octets. Zéro itération compte pour une.
pub fn deriver_cle(mot_de_passe: &str, sel: &[u8], iterations: u32) -> Cle {
    let mut cle = Cle(Box::new([0; TAILLE_CLE]));
    pbkdf2::pbkdf2_hmac::<Sha256>(mot_de_passe.as_bytes(), sel, iterations.max(1), &mut cle.0[..]);
    cle
}

/// Chiffre des octets (`Crypto.encrypt`) : IV aléatoire de 12 octets, AES-256-GCM, charge en
/// base64 de `iv ‖ chiffré ‖ étiquette`.
pub fn chiffrer(cle: &Cle, clair: &[u8]) -> Result<String, ErreurChiffrement> {
    let mut iv = [0u8; TAILLE_IV];
    OsRng.fill_bytes(&mut iv);
    let chiffre = cle
        .chiffreur()
        .encrypt(Nonce::from_slice(&iv), clair)
        .map_err(|_| ErreurChiffrement::TropLong)?;
    let mut brut = Vec::with_capacity(TAILLE_IV + chiffre.len());
    brut.extend_from_slice(&iv);
    brut.extend_from_slice(&chiffre);
    Ok(en_base64(&brut))
}

/// Chiffre une chaîne en UTF-8 (`Crypto.encrypt(key, String)`).
pub fn chiffrer_texte(cle: &Cle, clair: &str) -> Result<String, ErreurChiffrement> {
    chiffrer(cle, clair.as_bytes())
}

/// Déchiffre une charge (`Crypto.decrypt`). Les blancs ASCII de la charge sont ignorés.
pub fn dechiffrer(cle: &Cle, charge: &str) -> Result<Vec<u8>, ErreurChiffrement> {
    let brut = depuis_base64(charge)?;
    if brut.len() < CHARGE_MIN {
        return Err(ErreurChiffrement::ChargeTropCourte { longueur: brut.len() });
    }
    let (iv, chiffre) = brut.split_at(TAILLE_IV);
    cle.chiffreur()
        .decrypt(Nonce::from_slice(iv), chiffre)
        .map_err(|_| ErreurChiffrement::Authentification)
}

/// Déchiffre une charge en texte UTF-8 (`Crypto.decryptToString`). Contrairement à Kotlin, qui
/// remplacerait les séquences invalides, un clair qui n'est pas de l'UTF-8 est une erreur.
pub fn dechiffrer_texte(cle: &Cle, charge: &str) -> Result<String, ErreurChiffrement> {
    String::from_utf8(dechiffrer(cle, charge)?).map_err(|erreur| {
        // Le clair refusé ne doit pas traîner en mémoire.
        let mut octets = erreur.into_bytes();
        octets.zeroize();
        ErreurChiffrement::Utf8
    })
}

/// Pose un verrou (`Crypto.createLock`) : sel aléatoire de 16 octets, 210 000 itérations,
/// `check` = chiffré de [`JETON_CONTROLE`], `biometric` absent, `autoRelock` faux. Rend aussi la
/// clé, pour chiffrer aussitôt le contenu.
pub fn creer_verrou(mot_de_passe: &str) -> Result<(LockInfo, Cle), ErreurChiffrement> {
    let mut sel = [0u8; TAILLE_SEL];
    OsRng.fill_bytes(&mut sel);
    let cle = deriver_cle(mot_de_passe, &sel, ITERATIONS);
    let check = chiffrer_texte(&cle, JETON_CONTROLE)?;
    let verrou = LockInfo {
        salt: en_base64(&sel),
        check,
        biometric: None,
        auto_relock: false,
        iterations: ITERATIONS as i32,
        extra: Default::default(),
    };
    Ok((verrou, cle))
}

/// Rend la clé si le mot de passe ouvre ce verrou (`Crypto.verify`), `None` sinon — y compris
/// pour un verrou abîmé (sel illisible, itérations nulles ou négatives).
pub fn verifier(verrou: &LockInfo, mot_de_passe: &str) -> Option<Cle> {
    let sel = depuis_base64(&verrou.salt).ok()?;
    let iterations = u32::try_from(verrou.iterations).ok().filter(|&n| n > 0)?;
    let cle = deriver_cle(mot_de_passe, &sel, iterations);
    controle_valide(verrou, &cle).then_some(cle)
}

/// Rend la clé si ces octets ouvrent le verrou (`Crypto.verifyKeyBytes`, clé déjà dérivée).
pub fn verifier_cle_brute(verrou: &LockInfo, octets: &[u8]) -> Option<Cle> {
    let cle = Cle::depuis_octets(octets).ok()?;
    controle_valide(verrou, &cle).then_some(cle)
}

fn controle_valide(verrou: &LockInfo, cle: &Cle) -> bool {
    dechiffrer(cle, &verrou.check).is_ok_and(|clair| clair == JETON_CONTROLE.as_bytes())
}
