//! Modèle de données compatible avec 36Note Android (`com/note36/app/data/Models.kt`).
//!
//! Chaque structure reprend **exactement** les noms JSON de Kotlin (camelCase), dans l'ordre de
//! déclaration Kotlin, avec les mêmes valeurs par défaut quand un champ manque. La sérialisation
//! écrit tous les champs, nuls compris, comme `encodeDefaults = true` d'Android.
//!
//! Différence voulue avec Android : chaque structure garde les champs qu'elle ne connaît pas
//! (`extra`) et les réécrit tels quels, et une valeur d'énumération inconnue est conservée au
//! lieu de faire échouer la lecture. Une version future d'Android peut donc ajouter des champs
//! sans que le PC les efface. L'inverse n'est pas vrai (Android perd les champs inconnus) : rien
//! de propre au PC ne doit donc être rangé ici (cahier des charges, § 2).
//!
//! Les tables associatives (`cellSpans`, `images`) sont des `BTreeMap` : elles sont réécrites
//! dans l'ordre des clés, ce qui ne change pas leur contenu.

mod enumerations;
mod utf16;

#[cfg(test)]
mod tests;

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

pub use enumerations::{Alignement, BlockType, ItemType};
pub use utf16::{longueur_utf16, octet_vers_utf16, utf16_vers_octet};

/// Champs inconnus d'une structure, gardés dans leur ordre d'arrivée et réécrits tels quels.
pub type ChampsInconnus = Map<String, Value>;

/// Nombre de couleurs de la palette Android (index 0 à 28).
pub const PALETTE_TAILLE: usize = 29;

/// Tailles proposées par le ruban, en points, comme dans Word (`TAILLES_POINTS` de Kotlin).
pub const TAILLES_POINTS: [i32; 14] = [8, 9, 10, 11, 12, 14, 16, 18, 20, 24, 28, 36, 48, 72];

/// Plafond d'une largeur PC venue du réseau (`ImageRef.LARGEUR_PC_MAX`).
pub const LARGEUR_PC_MAX: i32 = 4000;

/// En dessous de 15 % de l'écran, l'image ne se ressaisit plus au doigt (`ImageRef.FRACTION_MIN`).
pub const FRACTION_MIN: f32 = 0.15;

/// Itérations PBKDF2 des anciens verrous, valeur par défaut de `LockInfo.iterations`
/// (`Crypto.LEGACY_PBKDF2_ITERATIONS`).
pub const ITERATIONS_ANCIENNES: i32 = 120_000;

/// Nouvel identifiant aléatoire, comme `UUID.randomUUID().toString()`.
pub fn nouvel_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

fn mime_par_defaut() -> String {
    "image/jpeg".to_owned()
}

fn un() -> f32 {
    1.0
}

fn iterations_par_defaut() -> i32 {
    ITERATIONS_ANCIENNES
}

/// Écrit un `f32` (`Float` Kotlin) par sa plus courte écriture décimale, convertie en `f64`.
///
/// Sans cela, `serde_json::to_value` élargit 0.35f32 en 0.3499999940395355 : la valeur écrite en
/// texte serait juste (« 0.35 »), mais une comparaison ou une empreinte calculée sur un
/// `serde_json::Value` ne le serait pas.
fn ecrire_flottant<S: serde::Serializer>(valeur: &f32, serialiseur: S) -> Result<S::Ok, S::Error> {
    if !valeur.is_finite() {
        return serialiseur.serialize_f32(*valeur);
    }
    match valeur.to_string().parse::<f64>() {
        Ok(elargi) => serialiseur.serialize_f64(elargi),
        Err(_) => serialiseur.serialize_f32(*valeur),
    }
}

/// Une image insérée dans une note (`ImageRef`). Les octets vivent dans `images/<id>.img`,
/// chiffrés avec [`ImageRef::key`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImageRef {
    pub id: String,
    /// Clé AES de l'image, en base64 (32 octets).
    pub key: String,
    #[serde(default = "mime_par_defaut")]
    pub mime: String,
    #[serde(default)]
    pub width: i32,
    #[serde(default)]
    pub height: i32,
    /// Ancienne largeur d'affichage, plus lue par Android depuis la 1.22 ; gardée telle quelle.
    #[serde(default = "un", serialize_with = "ecrire_flottant")]
    pub scale: f32,
    /// Augmente à chaque rotation.
    #[serde(default)]
    pub version: i32,
    /// Largeur sur le téléphone, en fraction de l'écran ; 0 = automatique.
    #[serde(default, serialize_with = "ecrire_flottant")]
    pub largeur_telephone: f32,
    /// Largeur sur le PC, en pixels ; 0 = automatique.
    #[serde(default)]
    pub largeur_pc: i32,
    #[serde(flatten)]
    pub extra: ChampsInconnus,
}

impl ImageRef {
    /// Nouvelle référence avec les valeurs par défaut de Kotlin.
    pub fn nouvelle(id: impl Into<String>, key: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            key: key.into(),
            mime: mime_par_defaut(),
            width: 0,
            height: 0,
            scale: 1.0,
            version: 0,
            largeur_telephone: 0.0,
            largeur_pc: 0,
            extra: ChampsInconnus::new(),
        }
    }
}

/// Mise en forme d'une portion de texte (`StyleSpan`).
///
/// ⚠️ `start` et `end` sont des indices **UTF-16** (indices de `String` Kotlin), pas des indices
/// d'octets Rust : convertir avec [`utf16_vers_octet`] et [`octet_vers_utf16`] (D-015).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StyleSpan {
    pub start: i32,
    pub end: i32,
    /// Couleur de la palette ; `None` = couleur par défaut.
    #[serde(default)]
    pub color_index: Option<i32>,
    /// Cran de taille : -2 très petit … 0 normal … +3 très grand.
    #[serde(default)]
    pub size_step: i32,
    #[serde(default)]
    pub bold: bool,
    #[serde(default)]
    pub italic: bool,
    #[serde(default)]
    pub underline: bool,
    #[serde(default)]
    pub strike: bool,
    /// Surligneur : une teinte de la palette.
    #[serde(default)]
    pub highlight: Option<i32>,
    /// 1 exposant, -1 indice, 0 normal.
    #[serde(default)]
    pub position: i32,
    /// Taille en points choisie dans le ruban ; prime sur `size_step`.
    #[serde(default)]
    pub taille_pt: Option<i32>,
    /// Code en ligne (menu « Styles », D-061) : chasse fixe sur un fond. Écrit seulement s'il
    /// est vrai : une note sans ce style ne change pas d'un octet. Android 1.26 le garde comme
    /// champ inconnu (D-040).
    #[serde(default, skip_serializing_if = "est_faux")]
    pub code: bool,
    /// Machine à écrire (D-061) : chasse fixe, sans fond. Écrit seulement s'il est vrai.
    #[serde(default, skip_serializing_if = "est_faux")]
    pub mono: bool,
    /// Majuscules (D-061) : affiché en capitales, le texte enregistré ne change pas. Écrit
    /// seulement s'il est vrai.
    #[serde(default, skip_serializing_if = "est_faux")]
    pub majuscules: bool,
    #[serde(flatten)]
    pub extra: ChampsInconnus,
}

/// Pour `skip_serializing_if` : un attribut faux n'est pas écrit.
fn est_faux(valeur: &bool) -> bool {
    !*valeur
}

impl StyleSpan {
    /// Portion sans aucun attribut, de `start` à `end` (indices UTF-16).
    pub fn nouvelle(start: i32, end: i32) -> Self {
        Self {
            start,
            end,
            color_index: None,
            size_step: 0,
            bold: false,
            italic: false,
            underline: false,
            strike: false,
            highlight: None,
            position: 0,
            taille_pt: None,
            code: false,
            mono: false,
            majuscules: false,
            extra: ChampsInconnus::new(),
        }
    }
}

/// Style de paragraphe « Chapeau » (paragraphe d'introduction, D-061), valeur de [`Block::style`].
pub const STYLE_CHAPEAU: &str = "chapeau";
/// Style de paragraphe « Bloc de code » (D-061), valeur de [`Block::style`].
pub const STYLE_CODE: &str = "code";

fn lignes_par_defaut() -> Vec<Vec<String>> {
    vec![
        vec![String::new(), String::new()],
        vec![String::new(), String::new()],
    ]
}

fn vrai() -> bool {
    true
}

/// Contenu d'un tableau (`TableData`) : lignes de cellules.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TableData {
    #[serde(default = "lignes_par_defaut")]
    pub rows: Vec<Vec<String>>,
    #[serde(default = "vrai")]
    pub header_row: bool,
    /// Mises en forme des cellules, indexées « ligne:colonne » (voir [`TableData::cle_cellule`]).
    #[serde(default)]
    pub cell_spans: BTreeMap<String, Vec<StyleSpan>>,
    /// Images des cellules (FR-141, D-064), indexées « ligne:colonne » comme `cellSpans`, dans
    /// l'ordre d'affichage (sous le texte de la cellule) ; chacune est un `ImageRef` complet,
    /// comme celui d'un bloc IMAGE. Écrit seulement s'il n'est pas vide (une note sans image de
    /// cellule ne change pas d'un octet) ; une cellule sans image n'a pas d'entrée.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub cell_images: BTreeMap<String, Vec<ImageRef>>,
    #[serde(flatten)]
    pub extra: ChampsInconnus,
}

impl Default for TableData {
    fn default() -> Self {
        Self {
            rows: lignes_par_defaut(),
            header_row: true,
            cell_spans: BTreeMap::new(),
            cell_images: BTreeMap::new(),
            extra: ChampsInconnus::new(),
        }
    }
}

impl TableData {
    /// Nombre de lignes (`rowCount`).
    pub fn nb_lignes(&self) -> usize {
        self.rows.len()
    }

    /// Nombre de colonnes, lu sur la première ligne (`colCount`).
    pub fn nb_colonnes(&self) -> usize {
        self.rows.first().map_or(0, Vec::len)
    }

    /// Clé d'une cellule dans `cellSpans` : `"ligne:colonne"` (`cellKey`).
    pub fn cle_cellule(ligne: usize, colonne: usize) -> String {
        format!("{ligne}:{colonne}")
    }

    /// Analyse une clé `"ligne:colonne"` (`parseKey`). Comme Kotlin, ce qui suit la deuxième
    /// partie est ignoré ; une partie non numérique (ou négative) donne `None`.
    pub fn analyser_cle(cle: &str) -> Option<(usize, usize)> {
        let mut parties = cle.split(':');
        let ligne = parties.next()?.parse().ok()?;
        let colonne = parties.next()?.parse().ok()?;
        Some((ligne, colonne))
    }
}

/// Bloc élémentaire d'une note (`Block`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Block {
    pub id: String,
    /// Champ JSON `type`.
    #[serde(rename = "type")]
    pub genre: BlockType,
    /// Texte du bloc ; pour un bloc `IMAGE`, sa légende.
    pub text: String,
    pub table: Option<TableData>,
    pub spans: Vec<StyleSpan>,
    /// Renseigné uniquement pour les blocs `IMAGE`.
    pub image: Option<ImageRef>,
    /// `None` = à gauche ; sinon une valeur lue par [`Alignement::depuis`]. Une chaîne, pour
    /// garder une valeur inconnue venue d'une version future.
    pub alignement: Option<String>,
    /// Style de paragraphe (D-061) : [`STYLE_CHAPEAU`], [`STYLE_CODE`], ou une valeur d'une
    /// version future gardée et réécrite telle quelle. Écrit seulement s'il est présent : une
    /// note sans style ne change pas d'un octet. Android 1.26 le garde comme champ inconnu.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub style: Option<String>,
    #[serde(flatten)]
    pub extra: ChampsInconnus,
}

impl Default for Block {
    fn default() -> Self {
        Self {
            id: nouvel_id(),
            genre: BlockType::Text,
            text: String::new(),
            table: None,
            spans: Vec::new(),
            image: None,
            alignement: None,
            style: None,
            extra: ChampsInconnus::new(),
        }
    }
}

impl Block {
    /// Le bloc est-il un bloc de code (style [`STYLE_CODE`] sur un paragraphe) ?
    pub fn est_code(&self) -> bool {
        self.genre == BlockType::Text && self.style.as_deref() == Some(STYLE_CODE)
    }

    /// Le bloc est-il un chapeau (style [`STYLE_CHAPEAU`], paragraphe ou liste) ?
    pub fn est_chapeau(&self) -> bool {
        self.style.as_deref() == Some(STYLE_CHAPEAU)
    }
}

/// Informations de verrouillage (`LockInfo`), portées par l'élément qui détient le mot de passe.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LockInfo {
    /// Sel PBKDF2, en base64.
    pub salt: String,
    /// Chiffré de `36note-unlock-check-v1`.
    pub check: String,
    /// Clé propre au téléphone (Keystore Android) : conservée telle quelle, jamais modifiée.
    #[serde(default)]
    pub biometric: Option<String>,
    #[serde(default)]
    pub auto_relock: bool,
    #[serde(default = "iterations_par_defaut")]
    pub iterations: i32,
    #[serde(flatten)]
    pub extra: ChampsInconnus,
}

/// Dossier ou note (`Item`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Item {
    pub id: String,
    pub parent_id: Option<String>,
    /// Champ JSON `type`.
    #[serde(rename = "type")]
    pub genre: ItemType,
    pub title: String,
    pub color_index: i32,
    pub created_at: i64,
    pub updated_at: i64,
    /// Expiration d'une note temporaire (epoch ms) ; `None` = permanente.
    pub expires_at: Option<i64>,
    /// Contenu en clair (vide quand l'élément est chiffré).
    pub blocks: Vec<Block>,
    /// Contenu chiffré (base64 de iv ‖ chiffré ‖ étiquette) quand l'élément est protégé.
    pub encrypted: Option<String>,
    /// Élément qui détient la clé (lui-même ou un dossier parent verrouillé).
    pub lock_owner_id: Option<String>,
    /// Présent uniquement sur l'élément qui porte le mot de passe.
    pub lock: Option<LockInfo>,
    pub pinned: bool,
    /// Dernière consultation.
    pub opened_at: i64,
    /// Rang dans le classement manuel ; les plus petits d'abord.
    pub position: i32,
    /// Identifiants des images de la note, tenus hors du contenu chiffré.
    pub image_ids: Vec<String>,
    #[serde(flatten)]
    pub extra: ChampsInconnus,
}

impl Default for Item {
    fn default() -> Self {
        Self {
            id: nouvel_id(),
            parent_id: None,
            genre: ItemType::Note,
            title: String::new(),
            color_index: 0,
            created_at: 0,
            updated_at: 0,
            expires_at: None,
            blocks: Vec::new(),
            encrypted: None,
            lock_owner_id: None,
            lock: None,
            pinned: false,
            opened_at: 0,
            position: 0,
            image_ids: Vec::new(),
            extra: ChampsInconnus::new(),
        }
    }
}

impl Item {
    /// `isFolder`.
    pub fn est_dossier(&self) -> bool {
        self.genre == ItemType::Folder
    }

    /// `isNote`.
    pub fn est_note(&self) -> bool {
        self.genre == ItemType::Note
    }

    /// `isProtected` : l'élément porte un verrou ou dépend d'un verrou.
    pub fn est_protege(&self) -> bool {
        self.lock.is_some() || self.lock_owner_id.is_some()
    }

    /// `lastActivity` : date utilisée pour le tri « récent ».
    pub fn derniere_activite(&self) -> i64 {
        self.updated_at.max(self.opened_at).max(self.created_at)
    }
}

fn nom_application() -> String {
    "36Note".to_owned()
}

/// Enveloppe d'un fichier `.36note` et du fichier de stockage `36note.json` (D-015).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Note36Document {
    pub app: String,
    pub version: i32,
    pub exported_at: i64,
    pub items: Vec<Item>,
    /// Images chiffrées par identifiant (vide dans `36note.json`, rempli dans un `.36note`).
    pub images: BTreeMap<String, String>,
    #[serde(flatten)]
    pub extra: ChampsInconnus,
}

impl Default for Note36Document {
    fn default() -> Self {
        Self {
            app: nom_application(),
            version: 1,
            exported_at: 0,
            items: Vec::new(),
            images: BTreeMap::new(),
            extra: ChampsInconnus::new(),
        }
    }
}
