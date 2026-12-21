//! Outil `mettre_en_forme` (FR-069) : gras, italique, souligné, barré, couleur, surligneur,
//! taille, alignement, sur une plage ou sur un texte cherché, par l'algèbre des portions de
//! FR-026 ([`styles::appliquer`], portage exact de `TextStyles.kt`) : même résultat qu'Android
//! pour la même demande.
//!
//! - Zone visée : un paragraphe ou une liste (`bloc`, son id), une cellule de tableau (`bloc` +
//!   `cellule`), ou sans `bloc` le texte de tous les paragraphes et listes, dans l'ordre (ni
//!   cellules, ni légendes d'images, ni blocs d'un type inconnu).
//! - Demande déjà satisfaite (blocs identiques après application) : rien n'est écrit ni
//!   journalisé, la réponse dit `inchange: true`.
//! - Cible : `{texte, occurrence?}` (recherche exacte, majuscules comprises, sans chevauchement ;
//!   occurrence 1 par défaut, ou `"toutes"`) ou `{debut, fin}` en **caractères Unicode** (pas en
//!   unités UTF-16), comptés depuis 0 dans le texte de la zone, `fin` exclue ; convertis en
//!   UTF-16 (D-015) avant d'appliquer.
//! - Attributs appliqués un par un, comme les boutons du ruban ; `couleur` / `surligneur` à
//!   `null` les retirent ; `taille` (cran) et `taillePt` s'excluent ; `alignement` vaut pour le
//!   paragraphe entier (pas pour une cellule).
//! - Une seule transaction ([`Operations::modifier_contenu`]) ; note protégée refusée ;
//!   journalisé.

use note36_core::modele::{
    Alignement, Block, BlockType, PALETTE_TAILLE, STYLE_CHAPEAU, STYLE_CODE, StyleSpan, TAILLES_POINTS,
    TableData,
};
use note36_core::operations::{ErreurOperation, IssueContenu, Operations};
use note36_core::styles::{self, Attribut, Changement};
use serde_json::{Map, Value, json};

use crate::contexte::Contexte;
use crate::outils::{ErreurOutil, Outil, ResultatOutil};
use crate::outils_ecriture::{Visee, ecrire_journalise, interne, refus_operation};
use crate::outils_lecture::{REFUS_NOTE_PROTEGEE, iso_8601};
use crate::outils_organisation::element_accessible;

/// Longueur maximale d'un identifiant reçu.
const ID_MAX: u64 = 200;
/// Longueur maximale d'un texte cherché.
const CHERCHE_MAX: u64 = 10_000;
/// Positions et indices reçus : au plus ce nombre.
const POSITION_MAX: u64 = 10_000_000;

/// Les attributs booléens, avec leur clé dans le schéma (ceux du menu « Styles », D-061 :
/// `code`, `mono`, `majuscules`).
const BASCULES: [(&str, Attribut); 7] = [
    ("gras", Attribut::Gras),
    ("italique", Attribut::Italique),
    ("souligne", Attribut::Souligne),
    ("barre", Attribut::Barre),
    ("code", Attribut::Code),
    ("mono", Attribut::Mono),
    ("majuscules", Attribut::Majuscules),
];

/// Styles de paragraphe acceptés par `attributs.style` (D-061).
const STYLES_PARAGRAPHE: [&str; 2] = [STYLE_CHAPEAU, STYLE_CODE];

/// Combien d'occurrences viser.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Occurrence {
    /// La n-ième (à partir de 1).
    Rang(usize),
    Toutes,
}

/// Ce qui est visé dans la zone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cible {
    Texte {
        texte: String,
        occurrence: Occurrence,
    },
    /// En caractères Unicode, `fin` exclue.
    Plage {
        debut: usize,
        fin: usize,
    },
}

/// Une demande de mise en forme, analysée.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Demande {
    pub bloc: Option<String>,
    /// `(ligne, colonne)`, depuis 0.
    pub cellule: Option<(usize, usize)>,
    pub cible: Cible,
    pub changements: Vec<Changement>,
    /// `Some(None)` : à gauche (valeur retirée) ; `Some(Some(nom))` : `CENTRE`…
    pub alignement: Option<Option<String>>,
    /// Style de paragraphe (D-061) : `Some(None)` le retire ; `Some(Some("chapeau" | "code"))`.
    pub style: Option<Option<String>>,
}

/// Où se trouve un texte : le texte d'un bloc, ou une cellule.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Zone {
    Bloc(usize),
    Cellule(usize, usize, usize),
}

fn demande(raison: impl Into<String>) -> ErreurOperation {
    ErreurOperation::Demande {
        raison: raison.into(),
    }
}

/// Unités UTF-16 avant le caractère d'indice `n` (`None` au-delà du texte).
fn utf16_du_caractere(texte: &str, n: usize) -> Option<i32> {
    let mut unites = 0usize;
    let mut caracteres = texte.chars();
    for _ in 0..n {
        unites += caracteres.next()?.len_utf16();
    }
    i32::try_from(unites).ok()
}

/// Occurrences de `aiguille` (sans chevauchement), en unités UTF-16.
fn occurrences(texte: &str, aiguille: &str) -> Vec<(i32, i32)> {
    let mut trouvees = Vec::new();
    let longueur = aiguille.encode_utf16().count();
    let mut depart = 0;
    while let Some(position) = texte[depart..].find(aiguille) {
        let debut = depart + position;
        let avant = texte[..debut].encode_utf16().count();
        if let (Ok(a), Ok(b)) = (i32::try_from(avant), i32::try_from(avant + longueur)) {
            trouvees.push((a, b));
        }
        depart = debut + aiguille.len().max(1);
        if depart > texte.len() {
            break;
        }
    }
    trouvees
}

/// Bloc dont le texte se met en forme : paragraphe, puce ou numéro.
fn est_texte(genre: &BlockType) -> bool {
    matches!(genre, BlockType::Text | BlockType::Bullet | BlockType::Numbered)
}

fn texte_de(blocs: &[Block], zone: Zone) -> &str {
    match zone {
        Zone::Bloc(i) => &blocs[i].text,
        Zone::Cellule(i, l, c) => blocs[i]
            .table
            .as_ref()
            .and_then(|t| t.rows.get(l))
            .and_then(|ligne| ligne.get(c))
            .map_or("", String::as_str),
    }
}

/// Applique une demande aux blocs d'une note ; rend le nombre d'intervalles mis en forme.
pub fn appliquer_demande(blocs: &mut [Block], demande_: &Demande) -> Result<usize, ErreurOperation> {
    if demande_.changements.is_empty() && demande_.alignement.is_none() && demande_.style.is_none() {
        return Err(demande("Aucun attribut demandé"));
    }
    // Zones.
    let zones: Vec<Zone> = match (&demande_.bloc, demande_.cellule) {
        (None, Some(_)) => return Err(demande("« cellule » demande aussi « bloc »")),
        // Sans `bloc` : paragraphes et listes seulement (ni image, ni bloc d'un type inconnu
        // d'une version plus récente, dont le texte n'a pas forcément le même sens).
        (None, None) => (0..blocs.len())
            .filter(|&i| est_texte(&blocs[i].genre))
            .map(Zone::Bloc)
            .collect(),
        (Some(id), cellule) => {
            let index = blocs
                .iter()
                .position(|b| b.id == *id)
                .ok_or_else(|| demande(format!("Bloc introuvable : {id}")))?;
            match cellule {
                None if !est_texte(&blocs[index].genre) => {
                    return Err(demande(format!(
                        "Le bloc {id} n'est ni un paragraphe ni une liste : seuls ceux-là se mettent en forme \
                         (pour une cellule de tableau, donner « cellule »)"
                    )));
                }
                None => vec![Zone::Bloc(index)],
                Some((ligne, colonne)) => {
                    let table = blocs[index]
                        .table
                        .as_ref()
                        .ok_or_else(|| demande(format!("Le bloc {id} n'est pas un tableau")))?;
                    if table.rows.get(ligne).and_then(|l| l.get(colonne)).is_none() {
                        return Err(demande(format!(
                            "Cellule ({ligne}, {colonne}) hors du tableau (lignes et colonnes comptées depuis 0)"
                        )));
                    }
                    vec![Zone::Cellule(index, ligne, colonne)]
                }
            }
        }
    };
    if demande_.alignement.is_some() && zones.iter().any(|z| matches!(z, Zone::Cellule(..))) {
        return Err(demande(
            "L'alignement s'applique à un paragraphe, pas à une cellule",
        ));
    }
    if demande_.style.is_some() && zones.iter().any(|z| matches!(z, Zone::Cellule(..))) {
        return Err(demande(
            "Le style de paragraphe s'applique à un paragraphe, pas à une cellule",
        ));
    }

    // Intervalles visés.
    let mut visees: Vec<(Zone, i32, i32)> = Vec::new();
    match &demande_.cible {
        Cible::Plage { debut, fin } => {
            if demande_.bloc.is_none() {
                return Err(demande("Une plage « debut » / « fin » demande « bloc »"));
            }
            if debut >= fin {
                return Err(demande("« debut » doit être plus petit que « fin »"));
            }
            let zone = zones[0];
            let texte = texte_de(blocs, zone);
            let (Some(a), Some(b)) = (utf16_du_caractere(texte, *debut), utf16_du_caractere(texte, *fin))
            else {
                return Err(demande(format!(
                    "Plage hors du texte ({} caractères)",
                    texte.chars().count()
                )));
            };
            visees.push((zone, a, b));
        }
        Cible::Texte { texte, occurrence } => {
            let mut toutes: Vec<(Zone, i32, i32)> = Vec::new();
            for &zone in &zones {
                toutes.extend(
                    occurrences(texte_de(blocs, zone), texte)
                        .into_iter()
                        .map(|(a, b)| (zone, a, b)),
                );
            }
            if toutes.is_empty() {
                return Err(demande("Texte introuvable dans la note"));
            }
            match occurrence {
                Occurrence::Toutes => visees = toutes,
                Occurrence::Rang(n) => {
                    let trouvee = n
                        .checked_sub(1)
                        .and_then(|i| toutes.get(i))
                        .copied()
                        .ok_or_else(|| {
                            demande(format!("Occurrence {n} absente ({} trouvée(s))", toutes.len()))
                        })?;
                    visees.push(trouvee);
                }
            }
        }
    }

    // Application.
    let appliquer = |spans: &[StyleSpan], a: i32, b: i32| {
        demande_
            .changements
            .iter()
            .fold(spans.to_vec(), |portions, changement| {
                styles::appliquer(&portions, a, b, changement)
            })
    };
    for &(zone, a, b) in &visees {
        match zone {
            Zone::Bloc(i) => {
                let bloc = &mut blocs[i];
                bloc.spans = appliquer(&bloc.spans, a, b);
                if let Some(alignement) = &demande_.alignement {
                    bloc.alignement = alignement.clone();
                }
                if let Some(style) = &demande_.style {
                    bloc.style = style.clone();
                    // Un bloc de code est un paragraphe (D-061), comme dans l'éditeur.
                    if bloc.style.as_deref() == Some(STYLE_CODE) {
                        bloc.genre = BlockType::Text;
                    }
                }
            }
            Zone::Cellule(i, ligne, colonne) => {
                if let Some(table) = blocs[i].table.as_mut() {
                    let cle = TableData::cle_cellule(ligne, colonne);
                    let actuelles = table.cell_spans.get(&cle).cloned().unwrap_or_default();
                    let nouvelles = appliquer(&actuelles, a, b);
                    if nouvelles.is_empty() {
                        table.cell_spans.remove(&cle);
                    } else {
                        table.cell_spans.insert(cle, nouvelles);
                    }
                }
            }
        }
    }
    Ok(visees.len())
}

/// Analyse les arguments (déjà conformes au schéma) en [`Demande`].
pub fn lire_demande(arguments: &Map<String, Value>) -> Result<Demande, String> {
    let indice = |v: Option<&Value>| v.and_then(Value::as_u64).and_then(|n| usize::try_from(n).ok());
    let bloc = arguments.get("bloc").and_then(Value::as_str).map(str::to_owned);
    let cellule = match arguments.get("cellule") {
        Some(c) => Some((
            indice(c.get("ligne")).ok_or("« cellule.ligne » manquant")?,
            indice(c.get("colonne")).ok_or("« cellule.colonne » manquant")?,
        )),
        None => None,
    };
    let cible = arguments.get("cible").cloned().unwrap_or_default();
    let texte = cible.get("texte").and_then(Value::as_str);
    let (debut, fin) = (indice(cible.get("debut")), indice(cible.get("fin")));
    let cible = match (texte, debut, fin) {
        (Some(texte), None, None) => {
            let occurrence = match cible.get("occurrence") {
                None => Occurrence::Rang(1),
                Some(Value::String(s)) if s == "toutes" => Occurrence::Toutes,
                Some(v) => match indice(Some(v)) {
                    Some(n) if n >= 1 => Occurrence::Rang(n),
                    _ => return Err("« occurrence » : un entier à partir de 1, ou \"toutes\"".into()),
                },
            };
            Cible::Texte {
                texte: texte.to_owned(),
                occurrence,
            }
        }
        (None, Some(debut), Some(fin)) => {
            if cible.get("occurrence").is_some() {
                return Err("« occurrence » ne va qu'avec « texte »".into());
            }
            Cible::Plage { debut, fin }
        }
        _ => return Err("« cible » : soit « texte » (et « occurrence »), soit « debut » et « fin »".into()),
    };

    let attributs = arguments.get("attributs").cloned().unwrap_or_default();
    let mut changements = Vec::new();
    for (cle, attribut) in BASCULES {
        if let Some(valeur) = attributs.get(cle).and_then(Value::as_bool) {
            changements.push(Changement::attribut(attribut, valeur));
        }
    }
    let couleur = |v: &Value| v.as_i64().and_then(|n| i32::try_from(n).ok());
    match attributs.get("couleur") {
        Some(Value::Null) => changements.push(Changement {
            effacer_couleur: true,
            ..Changement::default()
        }),
        Some(v) => changements.push(Changement::couleur(couleur(v).ok_or("« couleur » invalide")?)),
        None => {}
    }
    match attributs.get("surligneur") {
        Some(Value::Null) => changements.push(Changement {
            retirer_surligneur: true,
            ..Changement::default()
        }),
        Some(v) => changements.push(Changement {
            surligneur: Some(couleur(v).ok_or("« surligneur » invalide")?),
            ..Changement::default()
        }),
        None => {}
    }
    match (attributs.get("taille"), attributs.get("taillePt")) {
        (Some(_), Some(_)) => return Err("« taille » et « taillePt » s'excluent".into()),
        (Some(v), None) => changements.push(Changement::cran(couleur(v).ok_or("« taille » invalide")?)),
        (None, Some(v)) => {
            changements.push(Changement::taille_pt(couleur(v).ok_or("« taillePt » invalide")?))
        }
        (None, None) => {}
    }
    let alignement = attributs.get("alignement").and_then(Value::as_str).map(|nom| {
        // `GAUCHE` (ou toute valeur non reconnue) : valeur retirée, comme Android.
        Alignement::depuis(nom).map(|a| a.nom().to_owned())
    });
    let style = match attributs.get("style") {
        None => None,
        Some(Value::Null) => Some(None),
        Some(Value::String(nom)) if STYLES_PARAGRAPHE.contains(&nom.as_str()) => Some(Some(nom.clone())),
        Some(_) => return Err("« style » : \"chapeau\", \"code\" ou null".into()),
    };
    Ok(Demande {
        bloc,
        cellule,
        cible,
        changements,
        alignement,
        style,
    })
}

/// `mettre_en_forme {id, bloc?, cellule?, cible, attributs}`.
pub struct MettreEnForme;

impl Outil for MettreEnForme {
    fn nom(&self) -> &'static str {
        "mettre_en_forme"
    }
    fn titre(&self) -> &'static str {
        "Mettre en forme du texte"
    }
    fn description(&self) -> &'static str {
        "Met en forme du texte d'une note (gras, italique, souligné, barré, code en ligne, \
         machine à écrire, majuscules affichées, couleur, surligneur, taille ; alignement et style \
         du paragraphe : « chapeau » pour un paragraphe d'introduction, « code » pour un bloc de \
         code, null pour le retirer). Cible : « texte » cherché (occurrence 1 par défaut, \
         ou un rang, ou \"toutes\") ou une plage « debut » / « fin » en caractères comptés depuis 0 \
         dans le bloc « bloc » (fin exclue). Sans « bloc », le texte est cherché dans tous les \
         paragraphes ; « bloc » + « cellule » vise une cellule de tableau (ligne et colonne depuis \
         0). « couleur » ou « surligneur » à null les retirent ; couleurs de 0 à 28. Les ids des \
         blocs se lisent avec « lire_note » au format « blocs ». Impossible pour une note protégée."
    }
    fn schema(&self) -> Value {
        let indice = json!({ "type": "integer", "minimum": 0, "maximum": POSITION_MAX });
        let couleur = json!({ "type": ["integer", "null"], "minimum": 0, "maximum": PALETTE_TAILLE - 1 });
        let mut tailles: Vec<i32> = vec![0];
        tailles.extend(TAILLES_POINTS);
        json!({
            "type": "object", "additionalProperties": false, "required": ["id", "cible", "attributs"],
            "properties": {
                "id": { "type": "string", "minLength": 1, "maxLength": ID_MAX, "description": "Id de la note." },
                "bloc": { "type": "string", "minLength": 1, "maxLength": ID_MAX,
                          "description": "Id du bloc visé (voir lire_note, format blocs)." },
                "cellule": {
                    "type": "object", "additionalProperties": false, "required": ["ligne", "colonne"],
                    "description": "Cellule du tableau « bloc », comptée depuis 0.",
                    "properties": { "ligne": indice, "colonne": indice },
                },
                "cible": {
                    "type": "object", "additionalProperties": false, "required": [],
                    "description": "Soit « texte » (et « occurrence »), soit « debut » et « fin ».",
                    "properties": {
                        "texte": { "type": "string", "minLength": 1, "maxLength": CHERCHE_MAX },
                        "occurrence": { "type": ["integer", "string"], "minimum": 1, "maxLength": 10,
                                        "description": "Rang à partir de 1, ou \"toutes\" ; 1 par défaut." },
                        "debut": indice,
                        "fin": indice,
                    }
                },
                "attributs": {
                    "type": "object", "additionalProperties": false, "required": [],
                    "properties": {
                        "gras": { "type": "boolean" },
                        "italique": { "type": "boolean" },
                        "souligne": { "type": "boolean" },
                        "barre": { "type": "boolean" },
                        "code": { "type": "boolean", "description": "Code en ligne (chasse fixe sur un fond)." },
                        "mono": { "type": "boolean", "description": "Machine à écrire (chasse fixe)." },
                        "majuscules": { "type": "boolean",
                                        "description": "Affiché en capitales ; le texte enregistré ne change pas." },
                        "couleur": couleur,
                        "surligneur": couleur,
                        "taille": { "type": "integer", "minimum": -2, "maximum": 3,
                                    "description": "Cran de taille, de -2 (très petit) à 3 (très grand)." },
                        "taillePt": { "type": "integer", "enum": tailles,
                                      "description": "Taille en points (0 la retire)." },
                        "alignement": { "type": "string", "enum": ["GAUCHE", "CENTRE", "DROITE", "JUSTIFIE"] },
                        "style": { "type": ["string", "null"], "enum": ["chapeau", "code", null],
                                   "description": "Style du paragraphe entier : chapeau (introduction), code (bloc de code), null le retire." },
                    }
                },
            }
        })
    }
    fn appeler(
        &self,
        contexte: &Contexte,
        arguments: &Map<String, Value>,
    ) -> Result<ResultatOutil, ErreurOutil> {
        let id = arguments.get("id").and_then(Value::as_str).unwrap_or_default();
        let demande_ = lire_demande(arguments).map_err(ErreurOutil::Refus)?;
        let magasin = contexte.magasin()?;
        let item = element_accessible(contexte, &magasin, id, REFUS_NOTE_PROTEGEE)?;
        if item.est_dossier() {
            return Err(ErreurOutil::Refus(format!(
                "« {id} » est un dossier, pas une note"
            )));
        }
        let compte = std::rc::Rc::new(std::cell::Cell::new(0_usize));
        let compte_resume = std::rc::Rc::clone(&compte);
        let operations = Operations::new(&magasin, contexte.trousseau());
        let (issue, _) = ecrire_journalise(
            contexte,
            &magasin,
            self.nom(),
            Visee::Element(id.to_owned()),
            move |avant, apres| {
                format!(
                    "mise en forme ({} portion(s)) dans la note « {} »",
                    compte_resume.get(),
                    apres.or(avant).map(|i| i.title.as_str()).unwrap_or_default()
                )
            },
            || {
                operations.modifier_contenu(id, |blocs| {
                    let portions = appliquer_demande(blocs, &demande_)?;
                    compte.set(portions);
                    Ok(Some(portions))
                })
            },
        )
        .map_err(|e| match e {
            ErreurOperation::Demande { raison } => ErreurOutil::Refus(raison),
            autre => refus_operation(autre),
        })?;
        let (portions, modifie, inchange) = match issue {
            IssueContenu::Ecrit(portions, modification) => {
                (portions, iso_8601(modification.apres.updated_at), false)
            }
            // Déjà ainsi : rien d'écrit, rien au journal, `modifie` reste la date en place.
            IssueContenu::Inchange(portions) => (portions, iso_8601(item.updated_at), true),
            IssueContenu::RienAFaire => return Err(interne("mise en forme sans résultat")),
        };
        let mut structure = Map::new();
        structure.insert("id".into(), id.into());
        structure.insert("portions".into(), portions.into());
        structure.insert("modifie".into(), modifie);
        structure.insert("inchange".into(), inchange.into());
        Ok(ResultatOutil::structure(structure))
    }
}

#[cfg(test)]
mod tests;
