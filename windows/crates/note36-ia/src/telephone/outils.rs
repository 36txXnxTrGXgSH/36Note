//! Les outils de la cible téléphone : mêmes noms, titres, descriptions et schémas que ceux de la
//! cible PC ([`Registre::standard`]), exécutés sur le pont. `supprimer` n'est pas exposé (D-038).

use std::collections::HashSet;
use std::sync::Arc;

use note36_core::modele::{Block, BlockType, Item};
use note36_core::operations::{ErreurOperation, remplacer_dans_blocs, verifier_bornes};
use note36_core::rapide;
use note36_core::trousseau::Trousseau;
use serde_json::{Map, Value, json};

use super::{DOSSIER_RAPIDE, REFUS_REPONSE_PERDUE, REFUS_TELEPHONE_PLEIN, Telephone};
use crate::contexte::Contexte;
use crate::outils::{ErreurOutil, ErreurRegistre, Outil, Registre, ResultatOutil};
use crate::outils_ecriture::{FormatTexte, decouper, interne, refus_operation};
use crate::outils_lecture::{REFUS_DOSSIER_PROTEGE, Vue, iso_8601, lister_dans, rendre_note};
use crate::outils_mise_en_forme::{appliquer_demande, lire_demande};
use crate::outils_organisation::REFUS_ELEMENT_PROTEGE;
use crate::outils_rapides::{REFUS_AUCUNE_NOTE, extrait};
use crate::outils_tableaux::{demande_tableau, inserer_bloc, modifier_cellule, rendre_tableau};

/// Outils de la cible PC non exposés sur le téléphone : `supprimer`, définitive sur le
/// téléphone (pas de corbeille, D-038).
pub const NON_EXPOSES: [&str; 1] = ["supprimer"];

/// Nombre de résultats demandés au pont par `rechercher` (filtrés ensuite).
const RECHERCHE_PONT: u64 = 100;
const LIMITE_RECHERCHE: u64 = 20;
const LIMITE_RAPIDES: u64 = 50;

type Action = fn(&Telephone, &Contexte, &Map<String, Value>) -> Result<ResultatOutil, ErreurOutil>;

/// Un outil de la cible PC (pour son nom et son schéma), exécuté sur le téléphone.
struct SurTelephone {
    modele: Box<dyn Outil>,
    telephone: Arc<Telephone>,
    action: Action,
}

impl Outil for SurTelephone {
    fn nom(&self) -> &'static str {
        self.modele.nom()
    }
    fn titre(&self) -> &'static str {
        self.modele.titre()
    }
    fn description(&self) -> &'static str {
        self.modele.description()
    }
    fn schema(&self) -> Value {
        self.modele.schema()
    }
    fn appeler(
        &self,
        contexte: &Contexte,
        arguments: &Map<String, Value>,
    ) -> Result<ResultatOutil, ErreurOutil> {
        self.telephone.prendre_avertissements();
        let mut resultat = match (self.action)(&self.telephone, contexte, arguments) {
            // L'écriture est faite, ou peut-être faite : le journal doit en garder la trace.
            Err(ErreurOutil::Refus(raison))
                if [REFUS_REPONSE_PERDUE, REFUS_TELEPHONE_PLEIN].contains(&raison.as_str()) =>
            {
                let cible = optionnel(arguments, "id").unwrap_or_default();
                let resume = if raison == REFUS_REPONSE_PERDUE {
                    "issue inconnue : le téléphone n'a pas répondu, l'écriture a peut-être été faite"
                } else {
                    "fait dans la mémoire du téléphone, qui n'a plus de place pour son fichier"
                };
                (self.telephone).journaliser(contexte, self.nom(), cible, resume.to_owned())?;
                return Err(ErreurOutil::Refus(raison));
            }
            autre => autre?,
        };
        // FR-113 : écriture faite sur le téléphone, journal local impossible → succès averti.
        let avertissements = self.telephone.prendre_avertissements();
        if !avertissements.is_empty() {
            let texte = avertissements.join(" ; ");
            if let Some(structure) = resultat.structure.as_mut() {
                structure.insert("avertissement".into(), texte.clone().into());
                resultat = ResultatOutil::structure(structure.clone());
            } else {
                resultat.texte = format!("{}\n{texte}", resultat.texte);
            }
        }
        Ok(resultat)
    }
}

/// Le registre de la cible téléphone : les outils de [`Registre::standard`], dans le même ordre,
/// moins [`NON_EXPOSES`].
pub fn registre(telephone: Arc<Telephone>) -> Result<Registre, ErreurRegistre> {
    let mut registre = Registre::vide();
    for modele in Registre::standard()?.en_outils() {
        let action: Action = match modele.nom() {
            nom if NON_EXPOSES.contains(&nom) => continue,
            "lister" => lister,
            "lire_note" => lire_note,
            "rechercher" => rechercher,
            "creer_note" => creer_note,
            "ajouter_a_la_note" => ajouter_a_la_note,
            "creer_dossier" => creer_dossier,
            "renommer" => renommer,
            "colorer" => colorer,
            "epingler" => epingler,
            "deplacer" => deplacer,
            "remplacer_texte" => remplacer_texte,
            "notes_rapides_lister" => notes_rapides_lister,
            "note_rapide_creer" => note_rapide_creer,
            "note_rapide_ajouter" => note_rapide_ajouter,
            "mettre_en_forme" => mettre_en_forme,
            "inserer_tableau" => inserer_tableau,
            "lire_tableau" => lire_tableau,
            "modifier_cellule" => modifier_cellule_outil,
            // Tout outil ajouté plus tard sans équivalent téléphone.
            _ => continue,
        };
        registre.ajouter(Box::new(SurTelephone {
            modele,
            telephone: Arc::clone(&telephone),
            action,
        }))?;
    }
    Ok(registre)
}

// ---------------------------------------------------------------- utilitaires

fn texte<'a>(arguments: &'a Map<String, Value>, nom: &str) -> &'a str {
    arguments.get(nom).and_then(Value::as_str).unwrap_or_default()
}

fn optionnel<'a>(arguments: &'a Map<String, Value>, nom: &str) -> Option<&'a str> {
    arguments.get(nom).and_then(Value::as_str)
}

fn indice(arguments: &Map<String, Value>, nom: &str) -> Option<usize> {
    arguments
        .get(nom)
        .and_then(Value::as_u64)
        .and_then(|n| usize::try_from(n).ok())
}

fn resultat(champs: Value) -> ResultatOutil {
    match champs {
        Value::Object(structure) => ResultatOutil::structure(structure),
        autre => ResultatOutil::texte(autre.to_string()),
    }
}

fn refus_demande(erreur: ErreurOperation) -> ErreurOutil {
    match erreur {
        ErreurOperation::Demande { raison } => ErreurOutil::Refus(raison),
        autre => refus_operation(autre),
    }
}

/// Élément existant, visible et non protégé (renommer, colorer, épingler, déplacer).
fn element_modifiable(items: &[Item], id: &str) -> Result<Item, ErreurOutil> {
    let vue = Vue::new(items);
    let item = vue
        .element(id)
        .filter(|i| vue.visible(i))
        .ok_or_else(|| ErreurOutil::Refus(format!("Élément introuvable : {id}")))?;
    if vue.protege(item) {
        return Err(ErreurOutil::Refus(REFUS_ELEMENT_PROTEGE.into()));
    }
    Ok(item.clone())
}

/// Dossier de destination : existant, visible, dossier, non protégé.
fn dossier_destination(items: &[Item], id: &str) -> Result<(), ErreurOutil> {
    let vue = Vue::new(items);
    let dossier = vue
        .element(id)
        .filter(|d| vue.visible(d))
        .ok_or_else(|| ErreurOutil::Refus(format!("Dossier introuvable : {id}")))?;
    if !dossier.est_dossier() {
        return Err(ErreurOutil::Refus(format!(
            "« {id} » est une note, pas un dossier"
        )));
    }
    if vue.protege(dossier) {
        return Err(ErreurOutil::Refus(REFUS_DOSSIER_PROTEGE.into()));
    }
    Ok(())
}

/// Les ancêtres de `item` (du parent à la racine), sans boucler.
fn ancetres<'a>(items: &'a [Item], item: &'a Item) -> Vec<&'a Item> {
    let mut vus = HashSet::new();
    let mut liste = Vec::new();
    let mut courant = item.parent_id.as_deref();
    while let Some(id) = courant {
        if !vus.insert(id) {
            break;
        }
        let Some(parent) = items.iter().find(|i| i.id == id) else {
            break;
        };
        liste.push(parent);
        courant = parent.parent_id.as_deref();
    }
    liste
}

/// Écriture de contenu : relit la note, applique `transformation` à ses blocs (la même que la
/// cible PC), n'écrit rien si les blocs sont identiques, sinon les renvoie avec `base` et
/// journalise. Rend le résultat, la date de modification et `true` si la note a changé.
fn modifier<R>(
    telephone: &Telephone,
    contexte: &Contexte,
    outil: &str,
    id: &str,
    resume: impl FnOnce(&R, &str) -> String,
    transformation: impl FnOnce(&mut Vec<Block>) -> Result<R, ErreurOperation>,
) -> Result<(R, Value, bool), ErreurOutil> {
    let note = telephone.note(id)?;
    let mut blocs = note.blocs.clone();
    let r = transformation(&mut blocs).map_err(refus_demande)?;
    if blocs == note.blocs {
        return Ok((r, iso_8601(note.item.updated_at), false));
    }
    verifier_bornes(&blocs).map_err(refus_operation)?;
    let modifie = telephone.ecrire_blocs(&note.item, &blocs)?;
    telephone.journaliser(contexte, outil, id, resume(&r, &note.item.title))?;
    Ok((r, iso_8601(modifie), true))
}

/// Identifiant rendu par `/api/creer`.
fn id_cree(reponse: &Value) -> Result<String, ErreurOutil> {
    reponse
        .get("id")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| interne("réponse de /api/creer sans id"))
}

// ---------------------------------------------------------------- lecture

fn lister(
    telephone: &Telephone,
    _: &Contexte,
    arguments: &Map<String, Value>,
) -> Result<ResultatOutil, ErreurOutil> {
    let items = telephone.items()?;
    lister_dans(&items, &Trousseau::nouveau(), arguments)
}

fn lire_note(
    telephone: &Telephone,
    _: &Contexte,
    arguments: &Map<String, Value>,
) -> Result<ResultatOutil, ErreurOutil> {
    let note = telephone.note(texte(arguments, "id"))?;
    rendre_note(&note.item, &note.blocs, arguments)
}

fn lire_tableau(
    telephone: &Telephone,
    _: &Contexte,
    arguments: &Map<String, Value>,
) -> Result<ResultatOutil, ErreurOutil> {
    let id = texte(arguments, "id");
    let note = telephone.note(id)?;
    rendre_tableau(id, &note.blocs, arguments)
}

fn rechercher(
    telephone: &Telephone,
    _: &Contexte,
    arguments: &Map<String, Value>,
) -> Result<ResultatOutil, ErreurOutil> {
    let cherche = texte(arguments, "texte");
    if cherche.trim().is_empty() {
        return Err(ErreurOutil::Refus(
            "Texte recherché vide (blancs seulement)".into(),
        ));
    }
    let limite = arguments
        .get("limite")
        .and_then(Value::as_u64)
        .unwrap_or(LIMITE_RECHERCHE)
        .clamp(1, RECHERCHE_PONT);
    let items = telephone.items()?;
    let vue = Vue::new(&items);
    let dans = optionnel(arguments, "dossier");
    if let Some(id) = dans {
        match vue.element(id).filter(|d| vue.visible(d)) {
            Some(d) if d.est_dossier() && vue.protege(d) => {
                return Err(ErreurOutil::Refus(REFUS_DOSSIER_PROTEGE.into()));
            }
            Some(d) if !d.est_dossier() => {
                return Err(ErreurOutil::Refus(format!("« {id} » n'est pas un dossier")));
            }
            Some(_) => {}
            None => return Err(ErreurOutil::Refus(format!("Dossier introuvable : {id}"))),
        }
    }
    let reponse = telephone.obtenir(&format!(
        "/api/rechercher?texte={}&limite={RECHERCHE_PONT}",
        super::encoder(cherche)
    ))?;
    let trouves = reponse
        .get("resultats")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut liste = Vec::new();
    for trouve in &trouves {
        let Some(item) = trouve
            .get("id")
            .and_then(Value::as_str)
            .and_then(|id| vue.element(id))
            .filter(|i| vue.visible(i) && i.est_note())
        else {
            continue;
        };
        let parents = ancetres(&items, item);
        if let Some(dossier) = dans
            && !parents.iter().any(|p| p.id == dossier)
        {
            continue;
        }
        let dans_titre = trouve.get("dansTitre").and_then(Value::as_bool).unwrap_or(false);
        // Note protégée : seul son titre a pu correspondre ; ni extrait ni compte de contenu.
        let (extrait, occurrences) = if vue.protege(item) {
            if !dans_titre {
                continue;
            }
            (Value::Null, json!(1))
        } else {
            (
                trouve.get("extrait").cloned().unwrap_or(Value::Null),
                trouve.get("occurrences").cloned().unwrap_or(json!(0)),
            )
        };
        let chemin: Vec<&str> = parents.iter().rev().map(|p| p.title.as_str()).collect();
        liste.push(json!({
            "id": item.id,
            "titre": item.title,
            "chemin": chemin,
            "extrait": extrait,
            "occurrences": occurrences,
            "dansTitre": dans_titre,
        }));
        if liste.len() as u64 >= limite {
            break;
        }
    }
    Ok(resultat(json!({ "nombre": liste.len(), "resultats": liste })))
}

// ---------------------------------------------------------------- création, ajout

fn creer_note(
    telephone: &Telephone,
    contexte: &Contexte,
    arguments: &Map<String, Value>,
) -> Result<ResultatOutil, ErreurOutil> {
    let titre = texte(arguments, "titre");
    let dossier = optionnel(arguments, "dossier");
    if let Some(id) = dossier {
        dossier_destination(&telephone.items()?, id)?;
    }
    let blocs = decouper(texte(arguments, "contenu"), FormatTexte::depuis(arguments));
    verifier_bornes(&blocs).map_err(refus_operation)?;
    let mut corps = json!({ "type": "note", "titre": titre });
    if let Some(objet) = corps.as_object_mut() {
        if let Some(id) = dossier {
            objet.insert("parent".into(), id.into());
        }
        if !blocs.is_empty() {
            objet.insert("blocs".into(), serde_json::to_value(&blocs).map_err(interne)?);
        }
    }
    let id = id_cree(&telephone.envoyer("/api/creer", &corps)?)?;
    telephone.journaliser(
        contexte,
        "creer_note",
        &id,
        format!("création de la note « {titre} »"),
    )?;
    Ok(resultat(json!({ "id": id, "modifie": Value::Null })))
}

fn creer_dossier(
    telephone: &Telephone,
    contexte: &Contexte,
    arguments: &Map<String, Value>,
) -> Result<ResultatOutil, ErreurOutil> {
    let titre = texte(arguments, "titre");
    let parent = optionnel(arguments, "parent");
    if let Some(id) = parent {
        dossier_destination(&telephone.items()?, id)?;
    }
    let mut corps = json!({ "type": "dossier", "titre": titre });
    if let Some(objet) = corps.as_object_mut() {
        if let Some(id) = parent {
            objet.insert("parent".into(), id.into());
        }
        if let Some(couleur) = arguments.get("couleur") {
            objet.insert("couleur".into(), couleur.clone());
        }
    }
    let id = id_cree(&telephone.envoyer("/api/creer", &corps)?)?;
    telephone.journaliser(
        contexte,
        "creer_dossier",
        &id,
        format!("création du dossier « {titre} »"),
    )?;
    Ok(resultat(json!({ "id": id, "titre": titre })))
}

fn ajouter_a_la_note(
    telephone: &Telephone,
    contexte: &Contexte,
    arguments: &Map<String, Value>,
) -> Result<ResultatOutil, ErreurOutil> {
    let id = texte(arguments, "id");
    let blocs = decouper(texte(arguments, "texte"), FormatTexte::depuis(arguments));
    if blocs.is_empty() {
        return Err(ErreurOutil::Refus("Rien à ajouter : le texte est vide".into()));
    }
    // Contrôle d'accès (protection, genre) avant d'envoyer quoi que ce soit.
    let note = telephone.note(id)?;
    let position = if texte(arguments, "position") == "debut" {
        "debut"
    } else {
        "fin"
    };
    let reponse = telephone.envoyer(
        "/api/ajouter",
        &json!({
            "id": id,
            "blocs": serde_json::to_value(&blocs).map_err(interne)?,
            "position": position,
        }),
    )?;
    let nombre = blocs.len();
    telephone.journaliser(
        contexte,
        "ajouter_a_la_note",
        id,
        format!("ajout de {nombre} bloc(s) à la note « {} »", note.item.title),
    )?;
    let modifie = reponse.get("modifie").and_then(Value::as_i64).unwrap_or(0);
    Ok(resultat(
        json!({ "id": id, "modifie": iso_8601(modifie), "blocsAjoutes": nombre }),
    ))
}

// ---------------------------------------------------------------- organisation

fn renommer(
    telephone: &Telephone,
    contexte: &Contexte,
    arguments: &Map<String, Value>,
) -> Result<ResultatOutil, ErreurOutil> {
    let id = texte(arguments, "id");
    let titre = texte(arguments, "titre");
    let avant = element_modifiable(&telephone.items()?, id)?;
    telephone.envoyer("/api/renommer", &json!({ "id": id, "titre": titre }))?;
    telephone.journaliser(
        contexte,
        "renommer",
        id,
        format!("« {} » renommé en « {titre} »", avant.title),
    )?;
    Ok(resultat(
        json!({ "id": id, "titre": titre, "modifie": Value::Null }),
    ))
}

fn colorer(
    telephone: &Telephone,
    contexte: &Contexte,
    arguments: &Map<String, Value>,
) -> Result<ResultatOutil, ErreurOutil> {
    let id = texte(arguments, "id");
    let couleur = arguments.get("couleur").and_then(Value::as_i64).unwrap_or(0);
    let avant = element_modifiable(&telephone.items()?, id)?;
    telephone.envoyer("/api/couleur", &json!({ "id": id, "couleur": couleur }))?;
    telephone.journaliser(
        contexte,
        "colorer",
        id,
        format!("couleur {couleur} pour « {} »", avant.title),
    )?;
    Ok(resultat(json!({ "id": id, "couleur": couleur })))
}

fn epingler(
    telephone: &Telephone,
    contexte: &Contexte,
    arguments: &Map<String, Value>,
) -> Result<ResultatOutil, ErreurOutil> {
    let id = texte(arguments, "id");
    let valeur = arguments.get("valeur").and_then(Value::as_bool).unwrap_or(true);
    let actuel = element_modifiable(&telephone.items()?, id)?;
    if actuel.pinned == valeur {
        return Ok(resultat(json!({ "id": id, "epingle": valeur, "change": false })));
    }
    telephone.envoyer("/api/epingler", &json!({ "id": id, "valeur": valeur }))?;
    telephone.journaliser(
        contexte,
        "epingler",
        id,
        format!(
            "« {} » {}",
            actuel.title,
            if valeur { "épinglé" } else { "désépinglé" }
        ),
    )?;
    Ok(resultat(json!({ "id": id, "epingle": valeur, "change": true })))
}

fn deplacer(
    telephone: &Telephone,
    contexte: &Contexte,
    arguments: &Map<String, Value>,
) -> Result<ResultatOutil, ErreurOutil> {
    let id = texte(arguments, "id");
    let dossier = optionnel(arguments, "dossier");
    let items = telephone.items()?;
    let item = element_modifiable(&items, id)?;
    if let Some(cible) = dossier {
        dossier_destination(&items, cible)?;
        let cible_item = items.iter().find(|i| i.id == cible);
        if cible == id || cible_item.is_some_and(|c| ancetres(&items, c).iter().any(|a| a.id == id)) {
            return Err(ErreurOutil::Refus(
                "Un dossier ne peut pas entrer dans lui-même ni dans l'un des siens".into(),
            ));
        }
    }
    if item.parent_id.as_deref() == dossier {
        return Ok(resultat(json!({ "id": id, "dossier": dossier })));
    }
    telephone.envoyer(
        "/api/deplacer",
        &json!({ "id": id, "parent": dossier.unwrap_or("") }),
    )?;
    let vers = dossier
        .and_then(|d| items.iter().find(|i| i.id == d))
        .map_or_else(|| "la racine".to_owned(), |d| format!("« {} »", d.title));
    telephone.journaliser(
        contexte,
        "deplacer",
        id,
        format!("« {} » déplacé vers {vers}", item.title),
    )?;
    Ok(resultat(json!({ "id": id, "dossier": dossier })))
}

// ---------------------------------------------------------------- contenu

fn remplacer_texte(
    telephone: &Telephone,
    contexte: &Contexte,
    arguments: &Map<String, Value>,
) -> Result<ResultatOutil, ErreurOutil> {
    let id = texte(arguments, "id");
    let chercher = texte(arguments, "chercher");
    let par = texte(arguments, "remplacer");
    let tout = arguments.get("tout").and_then(Value::as_bool).unwrap_or(true);
    let casse = arguments.get("casse").and_then(Value::as_bool).unwrap_or(true);
    let (nombre, _, _) = modifier(
        telephone,
        contexte,
        "remplacer_texte",
        id,
        |n, titre| {
            format!(
                "{n} remplacement{} dans la note « {titre} »",
                if *n > 1 { "s" } else { "" }
            )
        },
        |blocs| {
            Ok(remplacer_dans_blocs(
                blocs,
                chercher,
                par,
                if tout { usize::MAX } else { 1 },
                casse,
            ))
        },
    )?;
    Ok(resultat(json!({ "id": id, "remplacements": nombre })))
}

fn mettre_en_forme(
    telephone: &Telephone,
    contexte: &Contexte,
    arguments: &Map<String, Value>,
) -> Result<ResultatOutil, ErreurOutil> {
    let id = texte(arguments, "id");
    let demande = lire_demande(arguments).map_err(ErreurOutil::Refus)?;
    let (portions, modifie, change) = modifier(
        telephone,
        contexte,
        "mettre_en_forme",
        id,
        |p, titre| format!("mise en forme ({p} portion(s)) dans la note « {titre} »"),
        |blocs| appliquer_demande(blocs, &demande),
    )?;
    Ok(resultat(
        json!({ "id": id, "portions": portions, "modifie": modifie, "inchange": !change }),
    ))
}

fn inserer_tableau(
    telephone: &Telephone,
    contexte: &Contexte,
    arguments: &Map<String, Value>,
) -> Result<ResultatOutil, ErreurOutil> {
    let id = texte(arguments, "id");
    let (position, modele) = demande_tableau(arguments)?;
    let (bloc, modifie, _) = modifier(
        telephone,
        contexte,
        "inserer_tableau",
        id,
        |_, titre| format!("tableau inséré dans la note « {titre} »"),
        |blocs| inserer_bloc(blocs, position, modele),
    )?;
    Ok(resultat(json!({ "id": id, "bloc": bloc, "modifie": modifie })))
}

fn modifier_cellule_outil(
    telephone: &Telephone,
    contexte: &Contexte,
    arguments: &Map<String, Value>,
) -> Result<ResultatOutil, ErreurOutil> {
    let id = texte(arguments, "id");
    let bloc = texte(arguments, "bloc");
    let (Some(ligne), Some(colonne)) = (indice(arguments, "ligne"), indice(arguments, "colonne")) else {
        return Err(ErreurOutil::Refus(
            "« ligne » et « colonne » : des entiers depuis 0".into(),
        ));
    };
    let nouveau = texte(arguments, "texte");
    let agrandir = arguments
        .get("agrandir")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let ((), modifie, change) = modifier(
        telephone,
        contexte,
        "modifier_cellule",
        id,
        |_, titre| format!("cellule ({ligne}, {colonne}) modifiée dans la note « {titre} »"),
        |blocs| modifier_cellule(blocs, bloc, ligne, colonne, nouveau, agrandir),
    )?;
    Ok(resultat(json!({
        "id": id, "bloc": bloc, "ligne": ligne, "colonne": colonne,
        "modifie": modifie, "inchange": !change,
    })))
}

// ---------------------------------------------------------------- notes rapides

/// Le dossier racine « Notes rapides » du téléphone, s'il existe (non protégé).
fn dossier_rapide(items: &[Item]) -> Option<&Item> {
    items
        .iter()
        .filter(|i| {
            i.est_dossier() && i.parent_id.is_none() && i.title == DOSSIER_RAPIDE && i.lock_owner_id.is_none()
        })
        .min_by(|a, b| a.position.cmp(&b.position).then_with(|| a.id.cmp(&b.id)))
}

/// Notes rapides visibles, la plus récente d'abord.
fn notes_rapides(items: &[Item]) -> Vec<&Item> {
    let Some(dossier) = dossier_rapide(items) else {
        return Vec::new();
    };
    let vue = Vue::new(items);
    let mut notes: Vec<&Item> = items
        .iter()
        .filter(|i| i.est_note() && i.parent_id.as_deref() == Some(dossier.id.as_str()) && vue.visible(i))
        .collect();
    notes.sort_by(|a, b| b.updated_at.cmp(&a.updated_at).then_with(|| a.id.cmp(&b.id)));
    notes
}

fn notes_rapides_lister(
    telephone: &Telephone,
    _: &Contexte,
    arguments: &Map<String, Value>,
) -> Result<ResultatOutil, ErreurOutil> {
    let limite = arguments
        .get("limite")
        .and_then(Value::as_u64)
        .and_then(|l| usize::try_from(l).ok())
        .unwrap_or(LIMITE_RAPIDES as usize);
    let items = telephone.items()?;
    let vue = Vue::new(&items);
    let notes = notes_rapides(&items);
    let mut liste = Vec::new();
    for n in notes.iter().take(limite) {
        let protegee = vue.protege(n);
        let mut entree = json!({
            "id": n.id,
            "titre": n.title,
            "modifie": iso_8601(n.updated_at),
            "protegee": protegee,
        });
        if !protegee {
            let lue = telephone.note_dans(&items, &n.id)?;
            let complete = Item {
                blocks: lue.blocs,
                ..lue.item
            };
            if let Some(objet) = entree.as_object_mut() {
                if complete.title.is_empty() {
                    objet.insert(
                        "titre".into(),
                        rapide::titre_depuis_blocs(&complete.blocks).into(),
                    );
                }
                objet.insert("extrait".into(), extrait(&complete).into());
            }
        }
        liste.push(entree);
    }
    Ok(resultat(json!({ "notes": liste, "total": notes.len() })))
}

fn note_rapide_creer(
    telephone: &Telephone,
    contexte: &Contexte,
    arguments: &Map<String, Value>,
) -> Result<ResultatOutil, ErreurOutil> {
    let (titre, corps) = rapide::separer_titre(rapide::blocs_depuis_texte(texte(arguments, "texte")));
    verifier_bornes(&corps).map_err(refus_operation)?;
    let items = telephone.items()?;
    let dossier = match dossier_rapide(&items) {
        Some(d) => d.id.clone(),
        None => {
            let id = id_cree(&telephone.envoyer(
                "/api/creer",
                &json!({ "type": "dossier", "titre": DOSSIER_RAPIDE }),
            )?)?;
            telephone.journaliser(
                contexte,
                "note_rapide_creer",
                &id,
                format!("création du dossier « {DOSSIER_RAPIDE} »"),
            )?;
            id
        }
    };
    let mut demande = json!({ "type": "note", "titre": titre, "parent": dossier });
    if !corps.is_empty()
        && let Some(objet) = demande.as_object_mut()
    {
        objet.insert("blocs".into(), serde_json::to_value(&corps).map_err(interne)?);
    }
    let id = id_cree(&telephone.envoyer("/api/creer", &demande)?)?;
    telephone.journaliser(
        contexte,
        "note_rapide_creer",
        &id,
        format!("création de la note rapide « {titre} »"),
    )?;
    Ok(resultat(json!({ "id": id, "titre": titre })))
}

fn note_rapide_ajouter(
    telephone: &Telephone,
    contexte: &Contexte,
    arguments: &Map<String, Value>,
) -> Result<ResultatOutil, ErreurOutil> {
    let ajout = texte(arguments, "texte").replace("\r\n", "\n");
    let id = match optionnel(arguments, "id") {
        Some(id) => id.to_owned(),
        None => notes_rapides(&telephone.items()?)
            .first()
            .map(|n| n.id.clone())
            .ok_or_else(|| ErreurOutil::Refus(REFUS_AUCUNE_NOTE.into()))?,
    };
    // Même règle que `Operations::ajouter_lignes` : à la suite du dernier paragraphe, sinon
    // un paragraphe neuf.
    let mut titre = String::new();
    let ((), modifie, _) = modifier(
        telephone,
        contexte,
        "note_rapide_ajouter",
        &id,
        |_, t| {
            titre = t.to_owned();
            format!("ajout à la note « {t} »")
        },
        |blocs| {
            match blocs.last_mut() {
                Some(dernier) if dernier.genre == BlockType::Text && dernier.table.is_none() => {
                    dernier.text.push('\n');
                    dernier.text.push_str(&ajout);
                }
                _ => blocs.push(Block {
                    genre: BlockType::Text,
                    text: ajout.clone(),
                    ..Block::default()
                }),
            }
            Ok(())
        },
    )?;
    Ok(resultat(json!({ "id": id, "titre": titre, "modifie": modifie })))
}
