//! Validation maison des arguments des outils : le petit sous-ensemble de JSON Schema dont les
//! schémas du connecteur ont besoin (aucune crate de schéma, fiche FR-020).
//!
//! Mots-clés compris : `type` (texte ou liste de textes), `enum`, `properties`, `required`,
//! `additionalProperties` (`false` ou un schéma), `minimum`, `maximum`, `minLength`,
//! `maxLength` (en caractères Unicode, comme JSON Schema), `items`, `minItems`, `maxItems`. Les
//! autres (`description`, `default`, `title`…) sont ignorés.
//!
//! Les messages d'erreur sont en français et nomment le champ fautif ; ils sont montrés à l'IA
//! (résultat `isError`), qui peut corriger son appel.

use serde_json::{Map, Number, Value};

/// Valide `valeur` selon `schema`. Un nombre entier écrit avec une décimale nulle (`3.0`) est
/// accepté pour `type: integer`, comme le veut JSON Schema, et remplacé par l'entier `3` : les
/// outils lisent ensuite les entiers sans cas particulier.
pub fn valider(schema: &Value, valeur: &mut Value) -> Result<(), String> {
    valider_a(schema, valeur, &Chemin::Racine)
}

/// Où se trouve la valeur examinée, pour les messages.
enum Chemin<'a> {
    Racine,
    Champ(&'a Chemin<'a>, &'a str),
    Element(&'a Chemin<'a>, usize),
}

impl Chemin<'_> {
    fn texte(&self) -> String {
        match self {
            Chemin::Racine => String::new(),
            Chemin::Champ(parent, nom) => match **parent {
                Chemin::Racine => (*nom).to_owned(),
                _ => format!("{}.{nom}", parent.texte()),
            },
            Chemin::Element(parent, indice) => format!("{}[{indice}]", parent.texte()),
        }
    }

    /// Début de message : « « champ » : » ou « les arguments : ».
    fn sujet(&self) -> String {
        match self {
            Chemin::Racine => "les arguments".to_owned(),
            _ => format!("« {} »", self.texte()),
        }
    }
}

fn valider_a(schema: &Value, valeur: &mut Value, chemin: &Chemin<'_>) -> Result<(), String> {
    let Some(schema) = schema.as_object() else {
        // `true` ou schéma vide : tout est permis.
        return Ok(());
    };

    if let Some(types) = schema.get("type") {
        verifier_type(types, valeur, chemin)?;
    }

    if let Some(Value::Array(permises)) = schema.get("enum")
        && !permises.contains(valeur)
    {
        let liste = permises
            .iter()
            .map(|p| format!("« {} »", texte_court(p)))
            .collect::<Vec<_>>()
            .join(", ");
        return Err(format!(
            "{} : valeur « {} » non permise (valeurs permises : {liste})",
            chemin.sujet(),
            texte_court(valeur)
        ));
    }

    match valeur {
        Value::String(texte) => verifier_texte(schema, texte, chemin),
        Value::Number(nombre) => verifier_nombre(schema, nombre, chemin),
        Value::Array(elements) => verifier_liste(schema, elements, chemin),
        Value::Object(objet) => verifier_objet(schema, objet, chemin),
        Value::Null | Value::Bool(_) => Ok(()),
    }
}

/// Nom français d'un type JSON Schema.
fn nom_du_type(nom: &str) -> &str {
    match nom {
        "object" => "un objet",
        "string" => "un texte",
        "integer" => "un nombre entier",
        "number" => "un nombre",
        "boolean" => "un booléen (true ou false)",
        "array" => "une liste",
        "null" => "null",
        autre => autre,
    }
}

fn verifier_type(types: &Value, valeur: &mut Value, chemin: &Chemin<'_>) -> Result<(), String> {
    let noms: Vec<&str> = match types {
        Value::String(nom) => vec![nom.as_str()],
        Value::Array(noms) => noms.iter().filter_map(Value::as_str).collect(),
        _ => return Ok(()),
    };
    for nom in &noms {
        if est_du_type(nom, valeur) {
            if *nom == "integer" {
                normaliser_entier(valeur);
            }
            return Ok(());
        }
    }
    let attendus = noms
        .iter()
        .map(|n| nom_du_type(n))
        .collect::<Vec<_>>()
        .join(" ou ");
    Err(format!("{} : {attendus} attendu", chemin.sujet()))
}

fn est_du_type(nom: &str, valeur: &Value) -> bool {
    match (nom, valeur) {
        ("object", Value::Object(_))
        | ("string", Value::String(_))
        | ("number", Value::Number(_))
        | ("boolean", Value::Bool(_))
        | ("array", Value::Array(_))
        | ("null", Value::Null) => true,
        ("integer", Value::Number(n)) => {
            n.is_i64()
                || n.is_u64()
                || n.as_f64()
                    .is_some_and(|f| f.fract() == 0.0 && f.abs() < 9_007_199_254_740_992.0)
        }
        _ => false,
    }
}

/// `3.0` → `3` (la valeur a déjà été reconnue comme entière).
fn normaliser_entier(valeur: &mut Value) {
    if let Value::Number(n) = valeur
        && !n.is_i64()
        && !n.is_u64()
        && let Some(f) = n.as_f64()
    {
        // Exact : |f| < 2^53 et sans partie décimale (voir `est_du_type`).
        let entier = f as i64;
        *valeur = Value::Number(Number::from(entier));
    }
}

fn verifier_texte(schema: &Map<String, Value>, texte: &str, chemin: &Chemin<'_>) -> Result<(), String> {
    let longueur = texte.chars().count() as u64;
    if let Some(max) = schema.get("maxLength").and_then(Value::as_u64)
        && longueur > max
    {
        return Err(format!(
            "{} : texte trop long ({longueur} caractères, au plus {max})",
            chemin.sujet()
        ));
    }
    if let Some(min) = schema.get("minLength").and_then(Value::as_u64)
        && longueur < min
    {
        return Err(format!(
            "{} : texte trop court ({longueur} caractères, au moins {min})",
            chemin.sujet()
        ));
    }
    Ok(())
}

fn verifier_nombre(schema: &Map<String, Value>, nombre: &Number, chemin: &Chemin<'_>) -> Result<(), String> {
    let Some(valeur) = nombre.as_f64() else {
        return Ok(());
    };
    let minimum = schema.get("minimum").and_then(Value::as_f64);
    let maximum = schema.get("maximum").and_then(Value::as_f64);
    let hors_bornes = minimum.is_some_and(|m| valeur < m) || maximum.is_some_and(|m| valeur > m);
    if !hors_bornes {
        return Ok(());
    }
    let bornes = match (schema.get("minimum"), schema.get("maximum")) {
        (Some(min), Some(max)) => format!("de {min} à {max}"),
        (Some(min), None) => format!("au moins {min}"),
        (None, Some(max)) => format!("au plus {max}"),
        (None, None) => String::new(),
    };
    Err(format!("{} : {nombre} hors bornes ({bornes})", chemin.sujet()))
}

fn verifier_liste(
    schema: &Map<String, Value>,
    elements: &mut [Value],
    chemin: &Chemin<'_>,
) -> Result<(), String> {
    let nombre = elements.len() as u64;
    if let Some(max) = schema.get("maxItems").and_then(Value::as_u64)
        && nombre > max
    {
        return Err(format!(
            "{} : liste trop longue ({nombre} éléments, au plus {max})",
            chemin.sujet()
        ));
    }
    if let Some(min) = schema.get("minItems").and_then(Value::as_u64)
        && nombre < min
    {
        return Err(format!(
            "{} : liste trop courte ({nombre} éléments, au moins {min})",
            chemin.sujet()
        ));
    }
    if let Some(schema_element) = schema.get("items") {
        for (indice, element) in elements.iter_mut().enumerate() {
            valider_a(schema_element, element, &Chemin::Element(chemin, indice))?;
        }
    }
    Ok(())
}

fn verifier_objet(
    schema: &Map<String, Value>,
    objet: &mut Map<String, Value>,
    chemin: &Chemin<'_>,
) -> Result<(), String> {
    let proprietes = schema.get("properties").and_then(Value::as_object);
    let supplementaires = schema.get("additionalProperties");

    if supplementaires == Some(&Value::Bool(false)) {
        let connu = |nom: &str| proprietes.is_some_and(|p| p.contains_key(nom));
        if let Some(inconnu) = objet.keys().find(|nom| !connu(nom)) {
            let permis = proprietes
                .map(|p| {
                    p.keys()
                        .map(|k| format!("« {k} »"))
                        .collect::<Vec<_>>()
                        .join(", ")
                })
                .filter(|liste| !liste.is_empty())
                .unwrap_or_else(|| "aucun".to_owned());
            return Err(format!(
                "{} : champ inconnu (champs permis : {permis})",
                Chemin::Champ(chemin, inconnu).sujet()
            ));
        }
    }

    if let Some(Value::Array(obligatoires)) = schema.get("required") {
        for nom in obligatoires.iter().filter_map(Value::as_str) {
            if !objet.contains_key(nom) {
                return Err(format!(
                    "{} : champ obligatoire manquant",
                    Chemin::Champ(chemin, nom).sujet()
                ));
            }
        }
    }

    for (nom, valeur) in objet.iter_mut() {
        let schema_champ = match proprietes.and_then(|p| p.get(nom)) {
            Some(schema_champ) => Some(schema_champ),
            None => supplementaires.filter(|s| s.is_object()),
        };
        if let Some(schema_champ) = schema_champ {
            valider_a(schema_champ, valeur, &Chemin::Champ(chemin, nom))?;
        }
    }
    Ok(())
}

/// Valeur JSON abrégée pour un message (un long texte de l'IA n'est pas recopié en entier).
fn texte_court(valeur: &Value) -> String {
    const LIMITE: usize = 60;
    let texte = match valeur {
        Value::String(s) => s.clone(),
        autre => autre.to_string(),
    };
    if texte.chars().count() <= LIMITE {
        texte
    } else {
        let debut: String = texte.chars().take(LIMITE).collect();
        format!("{debut}…")
    }
}

/// Vérifie qu'un schéma d'outil est **strict** : `type: object`, `additionalProperties: false`,
/// `required` (liste de champs tous décrits dans `properties`), et de même pour chaque objet
/// imbriqué. Sert au registre : un outil au schéma lâche n'est pas enregistré.
pub fn verifier_strict(schema: &Value) -> Result<(), String> {
    verifier_strict_a(schema, "racine")
}

fn verifier_strict_a(schema: &Value, ou: &str) -> Result<(), String> {
    let Some(objet) = schema.as_object() else {
        return Err(format!("{ou} : le schéma doit être un objet"));
    };
    let type_ = objet.get("type").and_then(Value::as_str);
    if ou == "racine" && type_ != Some("object") {
        return Err("racine : « type » doit valoir \"object\"".to_owned());
    }
    if type_ == Some("object") {
        if objet.get("additionalProperties") != Some(&Value::Bool(false)) {
            return Err(format!("{ou} : « additionalProperties » doit valoir false"));
        }
        let Some(Value::Array(obligatoires)) = objet.get("required") else {
            return Err(format!("{ou} : « required » doit être une liste"));
        };
        let proprietes = match objet.get("properties") {
            None => Map::new(),
            Some(Value::Object(p)) => p.clone(),
            Some(_) => return Err(format!("{ou} : « properties » doit être un objet")),
        };
        for nom in obligatoires {
            let Some(nom) = nom.as_str() else {
                return Err(format!("{ou} : « required » ne contient que des textes"));
            };
            if !proprietes.contains_key(nom) {
                return Err(format!("{ou} : champ obligatoire « {nom} » non décrit"));
            }
        }
        for (nom, sous_schema) in &proprietes {
            verifier_strict_a(sous_schema, &format!("{ou}.{nom}"))?;
        }
    }
    if type_ == Some("array")
        && let Some(elements) = objet.get("items")
    {
        verifier_strict_a(elements, &format!("{ou}[]"))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn schema_essai() -> Value {
        json!({
            "type": "object",
            "additionalProperties": false,
            "required": ["texte"],
            "properties": {
                "texte": { "type": "string", "maxLength": 5, "minLength": 1 },
                "profondeur": { "type": "integer", "minimum": 1, "maximum": 20 },
                "seuil": { "type": "number", "minimum": 0 },
                "format": { "type": "string", "enum": ["markdown", "blocs"] },
                "epingle": { "type": "boolean" },
                "ids": { "type": "array", "items": { "type": "string" }, "maxItems": 2 },
                "plage": {
                    "type": "object",
                    "additionalProperties": false,
                    "required": ["debut"],
                    "properties": { "debut": { "type": "integer", "minimum": 0 } }
                }
            }
        })
    }

    fn erreur(arguments: Value) -> String {
        let mut arguments = arguments;
        valider(&schema_essai(), &mut arguments).unwrap_err()
    }

    #[test]
    fn arguments_conformes() {
        let mut arguments = json!({
            "texte": "abc", "profondeur": 3, "seuil": 0.5, "format": "blocs",
            "epingle": true, "ids": ["a", "b"], "plage": { "debut": 0 }
        });
        valider(&schema_essai(), &mut arguments).unwrap();
        // « é » et l'émoji comptent chacun pour un caractère.
        valider(&schema_essai(), &mut json!({ "texte": "été😀!" })).unwrap();
    }

    #[test]
    fn entier_ecrit_avec_decimale_nulle_normalise() {
        let mut arguments = json!({ "texte": "a", "profondeur": 4.0 });
        valider(&schema_essai(), &mut arguments).unwrap();
        assert_eq!(arguments["profondeur"], json!(4));
        assert!(arguments["profondeur"].is_i64());
        assert_eq!(
            erreur(json!({ "texte": "a", "profondeur": 4.5 })),
            "« profondeur » : un nombre entier attendu"
        );
    }

    #[test]
    fn champ_en_trop() {
        assert_eq!(
            erreur(json!({ "texte": "a", "mot_de_passe": "x" })),
            "« mot_de_passe » : champ inconnu (champs permis : « texte », « profondeur », \
             « seuil », « format », « epingle », « ids », « plage »)"
        );
        assert_eq!(
            erreur(json!({ "texte": "a", "plage": { "debut": 1, "fin": 2 } })),
            "« plage.fin » : champ inconnu (champs permis : « debut »)"
        );
    }

    #[test]
    fn champ_obligatoire_manquant() {
        assert_eq!(erreur(json!({})), "« texte » : champ obligatoire manquant");
        assert_eq!(
            erreur(json!({ "texte": "a", "plage": {} })),
            "« plage.debut » : champ obligatoire manquant"
        );
    }

    #[test]
    fn mauvais_types() {
        assert_eq!(erreur(json!({ "texte": 3 })), "« texte » : un texte attendu");
        assert_eq!(
            erreur(json!({ "texte": "a", "epingle": "oui" })),
            "« epingle » : un booléen (true ou false) attendu"
        );
        assert_eq!(
            erreur(json!({ "texte": "a", "ids": ["a", 2] })),
            "« ids[1] » : un texte attendu"
        );
        assert_eq!(erreur(json!("texte")), "les arguments : un objet attendu");
    }

    #[test]
    fn hors_bornes() {
        assert_eq!(
            erreur(json!({ "texte": "a", "profondeur": 21 })),
            "« profondeur » : 21 hors bornes (de 1 à 20)"
        );
        assert_eq!(
            erreur(json!({ "texte": "a", "profondeur": 0 })),
            "« profondeur » : 0 hors bornes (de 1 à 20)"
        );
        assert_eq!(
            erreur(json!({ "texte": "a", "seuil": -0.5 })),
            "« seuil » : -0.5 hors bornes (au moins 0)"
        );
        assert_eq!(
            erreur(json!({ "texte": "abcdef" })),
            "« texte » : texte trop long (6 caractères, au plus 5)"
        );
        assert_eq!(
            erreur(json!({ "texte": "" })),
            "« texte » : texte trop court (0 caractères, au moins 1)"
        );
        assert_eq!(
            erreur(json!({ "texte": "a", "ids": ["a", "b", "c"] })),
            "« ids » : liste trop longue (3 éléments, au plus 2)"
        );
    }

    #[test]
    fn valeur_hors_enumeration() {
        assert_eq!(
            erreur(json!({ "texte": "a", "format": "html" })),
            "« format » : valeur « html » non permise (valeurs permises : « markdown », « blocs »)"
        );
    }

    #[test]
    fn type_multiple() {
        let schema = json!({ "type": ["string", "null"] });
        valider(&schema, &mut json!(null)).unwrap();
        valider(&schema, &mut json!("x")).unwrap();
        assert_eq!(
            valider(&schema, &mut json!(1)).unwrap_err(),
            "les arguments : un texte ou null attendu"
        );
    }

    #[test]
    fn schema_strict() {
        verifier_strict(&schema_essai()).unwrap();
        verifier_strict(&json!({ "type": "object", "additionalProperties": false, "required": [] })).unwrap();
        assert!(verifier_strict(&json!({ "type": "object", "required": [] })).is_err());
        assert!(verifier_strict(&json!({ "type": "object", "additionalProperties": false })).is_err());
        assert!(verifier_strict(&json!({ "type": "string" })).is_err());
        assert!(
            verifier_strict(&json!({
                "type": "object", "additionalProperties": false, "required": ["x"], "properties": {}
            }))
            .is_err()
        );
        // Objet imbriqué lâche.
        assert!(
            verifier_strict(&json!({
                "type": "object", "additionalProperties": false, "required": [],
                "properties": { "p": { "type": "object", "required": [] } }
            }))
            .is_err()
        );
    }
}
