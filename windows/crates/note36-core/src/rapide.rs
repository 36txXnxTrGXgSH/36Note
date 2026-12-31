//! Le dossier des notes rapides (FR-028) : **un dossier ordinaire** à la racine, qui se
//! synchronise et apparaît dans la vue complète comme les autres ; son id et son nom sont rangés
//! dans `config.json` (`dossierRapideId`, `nomDossierRapide`).
//!
//! - [`Operations::dossier_rapide`] le retrouve (id mémorisé, sinon par son nom, casse ignorée)
//!   ou le crée, **sous le verrou** du magasin : deux processus qui le demandent ensemble n'en
//!   créent qu'un.
//! - **Titre et corps (D-001, D-029)** : la première ligne affichée en mode rapide **est**
//!   `Item.title`, en texte simple ; elle n'est **pas** répétée dans `blocks`, dont le contenu
//!   commence à la deuxième ligne. [`blocs_affiches`] compose le texte affiché (titre puis corps),
//!   [`separer_titre`] le redécoupe à l'enregistrement ([`Operations::ecrire_note_rapide`]). Une
//!   note du téléphone s'affiche donc sans doublon, et un aller-retour sans modification rend
//!   le titre et les blocs reçus.
//! - [`titre_depuis_blocs`] ne sert qu'aux notes anciennes ou venues d'ailleurs dont le titre est
//!   vide (libellé d'onglet ou de liste) : il ne retire aucune ligne du corps.
//! - Aucune opération d'ici ne supprime une note, vide ou non.

#[cfg(test)]
mod tests;

use std::io;

use crate::donnees_pc::Config;
use crate::fusion::{apparier_blocs, fusionner};
use crate::lignes::{Morceau, assembler, morceaux};
use crate::magasin::{Changement, Emplacement, ErreurMagasin, ecrire_atomique, maintenant_ms};
use crate::modele::{Block, BlockType, Item, ItemType};
use crate::operations::{
    ErreurOperation, Operations, blanc_kotlin, enfants_dans, nettoyer_titre, trouver, verifier_bornes,
};

/// Titre d'une note rapide d'après son texte : première ligne, caractères de contrôle et blancs
/// de bord retirés, au plus 200 unités UTF-16 (borne `TITRE_MAX` du pont Android, sans couper
/// un caractère) ; « » si la première ligne est vide.
pub fn titre_depuis_texte(texte: &str) -> String {
    let premiere = texte.split('\n').next().unwrap_or("");
    nettoyer_titre(premiere.trim_end_matches('\r'))
}

/// Libellé de repli d'une note dont `Item.title` est vide (note ancienne ou venue d'ailleurs) :
/// la première ligne du premier bloc s'il est du texte (paragraphe, puce, numéro) ; « » si la
/// note commence par un tableau ou une image. Ne retire rien du corps (D-029).
pub fn titre_depuis_blocs(blocs: &[Block]) -> String {
    match blocs.first() {
        Some(b) if matches!(b.genre, BlockType::Text | BlockType::Bullet | BlockType::Numbered) => {
            titre_depuis_texte(&b.text)
        }
        _ => String::new(),
    }
}

/// Paragraphes d'un texte affiché en mode rapide : un par ligne (`\r\n` → `\n`), au moins un.
/// La première ligne est celle du titre (voir [`separer_titre`]).
pub fn blocs_depuis_texte(texte: &str) -> Vec<Block> {
    texte
        .replace("\r\n", "\n")
        .split('\n')
        .map(|ligne| Block {
            genre: BlockType::Text,
            text: ligne.to_owned(),
            ..Block::default()
        })
        .collect()
}

/// Texte affiché en mode rapide (D-001) : la ligne de titre (`Item.title`, paragraphe sans mise
/// en forme) puis les blocs du corps, inchangés.
pub fn blocs_affiches(titre: &str, corps: Vec<Block>) -> Vec<Block> {
    let mut blocs = Vec::with_capacity(corps.len() + 1);
    blocs.push(Block {
        genre: BlockType::Text,
        text: titre.to_owned(),
        ..Block::default()
    });
    blocs.extend(corps);
    blocs
}

/// Redécoupe un texte affiché en mode rapide en `(titre, corps)` (D-001) :
///
/// - le titre est la première ligne du premier bloc s'il est du texte (paragraphe, puce,
///   numéro), nettoyée comme tout titre ([`nettoyer_titre`] : contrôles et blancs de bord
///   retirés, 200 unités UTF-16 au plus) ; sa mise en forme n'est pas gardée (texte simple) ;
/// - le corps commence à la ligne suivante : les autres lignes de ce premier bloc (même type,
///   même alignement, même style) puis les blocs suivants, inchangés ;
/// - ce qu'un titre trop long ne peut pas garder n'est **jamais perdu** : il devient la première
///   ligne du corps ;
/// - une note qui commence par un tableau ou une image a un titre vide et garde tous ses blocs.
///
/// `separer_titre(blocs_affiches(t, corps)) == (t, corps)` pour tout titre déjà nettoyé.
pub fn separer_titre(mut affiches: Vec<Block>) -> (String, Vec<Block>) {
    let titre_possible = affiches
        .first()
        .is_some_and(|b| matches!(b.genre, BlockType::Text | BlockType::Bullet | BlockType::Numbered));
    if !titre_possible {
        return (String::new(), affiches);
    }
    let premier = affiches.remove(0);
    let mut lignes = morceaux(&premier);
    let tete = lignes.remove(0);
    let titre = nettoyer_titre(&tete.texte);
    let debord = debordement_du_titre(&tete.texte, &titre);
    if !debord.is_empty() {
        lignes.insert(
            0,
            Morceau {
                texte: debord,
                portions: Vec::new(),
            },
        );
    }
    let mut corps = Vec::with_capacity(affiches.len() + 1);
    if !lignes.is_empty() {
        let modele = Block {
            id: premier.id.clone(),
            genre: premier.genre.clone(),
            alignement: premier.alignement.clone(),
            style: premier.style.clone(),
            extra: premier.extra.clone(),
            ..Block::default()
        };
        corps.push(assembler(modele, &lignes));
    }
    corps.extend(affiches);
    (titre, corps)
}

/// Partie d'une ligne de titre au-delà de ce que [`nettoyer_titre`] en garde (borne de 200
/// unités UTF-16), blancs de bord retirés ; vide si le titre a tout pris.
fn debordement_du_titre(brut: &str, titre: &str) -> String {
    let filtre: String = brut.chars().filter(|&c| c >= ' ' || c == '\t').collect();
    let entier = filtre.trim_matches(blanc_kotlin);
    entier
        .strip_prefix(titre)
        .unwrap_or("")
        .trim_matches(blanc_kotlin)
        .to_owned()
}

/// Une version d'une note rapide en clair : celle que la session a chargée ou écrite en dernier.
/// C'est le point de départ des modifications locales, donc l'ancêtre commun d'une fusion quand
/// la note a changé ailleurs entre-temps (FR-039).
#[derive(Debug, Clone, PartialEq)]
pub struct VersionRapide {
    pub titre: String,
    pub corps: Vec<Block>,
    /// `updatedAt` de la note dans cette version.
    pub modifie_le: i64,
}

impl VersionRapide {
    /// Version d'une note, déchiffrée par le trousseau ; `None` si elle est verrouillée.
    pub fn de(item: &Item, trousseau: &crate::trousseau::Trousseau) -> Option<Self> {
        Some(Self {
            titre: item.title.clone(),
            corps: trousseau.blocs_de(item)?,
            modifie_le: item.updated_at,
        })
    }

    /// Texte affiché en mode rapide (titre puis corps).
    pub fn affiches(&self) -> Vec<Block> {
        blocs_affiches(&self.titre, self.corps.clone())
    }

    fn meme_contenu(&self, titre: &str, corps: &[Block]) -> bool {
        self.titre == titre && self.corps == corps
    }

    fn en_item(&self) -> Item {
        Item {
            title: self.titre.clone(),
            blocks: self.corps.clone(),
            ..Item::default()
        }
    }
}

/// Issue d'un enregistrement automatique ([`Operations::enregistrer_note_rapide`]).
#[derive(Debug, Clone, PartialEq)]
pub enum Enregistrement {
    /// La version locale est écrite (ou était déjà celle du disque : rien n'a été réécrit).
    Ecrite(VersionRapide),
    /// La note avait changé ailleurs ; les deux versions ont fusionné sans rien laisser à
    /// décider (FR-078) et le résultat est écrit : l'éditeur doit l'afficher.
    Fusionnee(VersionRapide),
    /// La note a changé ailleurs, différemment aux mêmes endroits : **rien n'est écrit**.
    /// `ailleurs` est la version du disque, à proposer (« Recharger » / « Garder la mienne »).
    Conflit { ailleurs: VersionRapide },
}

/// Sortie anticipée d'une transaction : rien n'est écrit.
enum Sortie {
    Erreur(ErreurOperation),
    SansEcriture(Enregistrement),
}

impl From<ErreurMagasin> for Sortie {
    fn from(e: ErreurMagasin) -> Self {
        Sortie::Erreur(e.into())
    }
}

impl From<ErreurOperation> for Sortie {
    fn from(e: ErreurOperation) -> Self {
        Sortie::Erreur(e)
    }
}

/// Porteur du coffre d'un élément d'après l'arborescence (D-028, point 1) : le plus proche
/// ancêtre, ou lui-même, qui a un `lock`.
fn porteur_attendu(base: &[Item], id: &str) -> Option<String> {
    let mut courant = base.iter().find(|i| i.id == id);
    let mut pas = 0;
    while let Some(item) = courant {
        if item.lock.is_some() {
            return Some(item.id.clone());
        }
        pas += 1;
        if pas > base.len() {
            return None; // cycle de parents : données incohérentes, rien à hériter
        }
        courant = item
            .parent_id
            .as_deref()
            .and_then(|p| base.iter().find(|i| i.id == p));
    }
    None
}

/// `config.json` lu sous le verrou déjà tenu. Illisible → réglages par défaut (le fichier
/// illisible a été mis de côté par la lecture préalable, `Magasin::lire_fichier`).
fn config_sous_verrou(emplacement: &Emplacement) -> Result<Config, ErreurMagasin> {
    let chemin = emplacement.config();
    match std::fs::read(&chemin) {
        Ok(octets) => {
            let texte = octets.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&octets);
            Ok(serde_json::from_slice(texte).unwrap_or_default())
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Config::default()),
        Err(e) => Err(ErreurMagasin::io("lire", &chemin, e)),
    }
}

/// Le dossier désigné par la config existe-t-il encore, et est-ce bien un dossier ?
fn dossier_memorise<'b>(base: &'b [Item], config: &Config) -> Option<&'b Item> {
    let id = config.dossier_rapide_id.as_deref()?;
    base.iter().find(|i| i.id == id && i.est_dossier())
}

/// Dossier **racine** portant ce nom, casse ignorée (le plus ancien s'il y en a plusieurs).
fn dossier_par_nom<'b>(base: &'b [Item], nom: &str) -> Option<&'b Item> {
    let nom = nom.trim().to_lowercase();
    base.iter()
        .filter(|i| i.est_dossier() && i.parent_id.is_none() && i.title.trim().to_lowercase() == nom)
        .min_by_key(|i| i.created_at)
}

impl Operations<'_> {
    /// Id du dossier des notes rapides : celui de `config.dossierRapideId` s'il existe encore ;
    /// sinon un dossier racine nommé `config.nomDossierRapide` (casse ignorée) ; sinon il est
    /// créé. L'id est mémorisé dans `config.json`. Tout se décide sous le verrou du magasin.
    pub fn dossier_rapide(&self) -> Result<String, ErreurOperation> {
        // Chemin rapide, sans écriture : l'id mémorisé désigne un dossier vivant.
        let config = self.magasin.lire_fichier::<Config>()?.valeur;
        if let Some(dossier) = dossier_memorise(&self.magasin.lire()?, &config) {
            return Ok(dossier.id.clone());
        }
        let emplacement = self.magasin.emplacement();
        self.magasin.modifier(|base| {
            let mut config = config_sous_verrou(emplacement)?;
            let id = match dossier_memorise(base, &config)
                .or_else(|| dossier_par_nom(base, &config.nom_dossier_rapide))
            {
                Some(dossier) => dossier.id.clone(),
                None => {
                    let nom = match nettoyer_titre(&config.nom_dossier_rapide) {
                        n if n.is_empty() => Config::default().nom_dossier_rapide,
                        n => n,
                    };
                    let maintenant = maintenant_ms();
                    let dossier = Item {
                        genre: ItemType::Folder,
                        title: nom,
                        created_at: maintenant,
                        updated_at: maintenant,
                        ..Item::default()
                    };
                    let id = dossier.id.clone();
                    base.push(dossier);
                    id
                }
            };
            if config.dossier_rapide_id.as_deref() != Some(id.as_str()) {
                config.dossier_rapide_id = Some(id.clone());
                ecrire_config(self, emplacement, &config)?;
            }
            Ok(id)
        })
    }

    /// Renomme le dossier des notes rapides : titre de l'`Item` **et** `config.nomDossierRapide`,
    /// dans la même transaction. Nom vide (après nettoyage) → [`ErreurOperation::NomVide`].
    pub fn renommer_dossier_rapide(&self, nom: &str) -> Result<(), ErreurOperation> {
        let nom = nettoyer_titre(nom);
        if nom.is_empty() {
            return Err(ErreurOperation::NomVide);
        }
        let id = self.dossier_rapide()?;
        let emplacement = self.magasin.emplacement();
        self.magasin.modifier(|base| {
            let dossier = trouver(base, &id)?;
            dossier.title = nom.clone();
            dossier.updated_at = maintenant_ms();
            let mut config = config_sous_verrou(emplacement)?;
            config.nom_dossier_rapide = nom.clone();
            config.dossier_rapide_id = Some(id.clone());
            ecrire_config(self, emplacement, &config)
        })
    }

    /// Notes enfants **directes** du dossier rapide, la plus récemment modifiée d'abord ; les
    /// sous-dossiers sont ignorés (visibles en vue complète). Une note protégée et fermée est
    /// listée par son titre, son contenu reste chiffré.
    pub fn notes_rapides(&self) -> Result<Vec<Item>, ErreurOperation> {
        let dossier = self.dossier_rapide()?;
        let base = self.magasin.lire()?;
        let mut notes: Vec<Item> = enfants_dans(&base, Some(&dossier))
            .into_iter()
            .filter(|i| i.est_note())
            .cloned()
            .collect();
        notes.sort_by(|a, b| b.updated_at.cmp(&a.updated_at).then_with(|| a.id.cmp(&b.id)));
        Ok(notes)
    }

    /// Crée une note rapide dans le dossier rapide d'après ce texte affiché : la première ligne
    /// devient le titre (éventuellement vide), les suivantes le corps, un paragraphe par ligne
    /// (D-001). `""` donne une note sans titre ni bloc. Rend son id.
    pub fn creer_note_rapide(&self, texte: &str) -> Result<String, ErreurOperation> {
        let dossier = self.dossier_rapide()?;
        let (titre, corps) = separer_titre(blocs_depuis_texte(texte));
        verifier_bornes(&corps)?;
        self.creer(ItemType::Note, Some(&dossier), titre, 0, corps)
    }

    /// Enregistre une note rapide d'après son texte **affiché** (titre compris) : la première
    /// ligne va dans `Item.title`, la suite dans le corps ([`separer_titre`]), dans la même
    /// transaction. Note verrouillée → `Verrouille`, rien n'est modifié.
    pub fn ecrire_note_rapide(&self, id: &str, affiches: Vec<Block>) -> Result<(), ErreurOperation> {
        let (titre, blocs) = separer_titre(affiches);
        verifier_bornes(&blocs)?;
        self.magasin.modifier(|base| {
            self.trousseau.fermer_perimes(base);
            let item = trouver(base, id)?;
            if !item.est_note() {
                return Err(ErreurOperation::PasUneNote { id: id.to_owned() });
            }
            let mut ecrit = self.trousseau.preparer_ecriture(item, blocs)?;
            ecrit.title = titre;
            ecrit.updated_at = maintenant_ms();
            *item = ecrit;
            Ok(())
        })
    }

    /// Enregistrement automatique d'une note rapide (FR-039), sous le verrou du magasin :
    ///
    /// - `affiches` est le texte de l'éditeur (titre compris), `origine` la version d'où partent
    ///   les modifications locales ;
    /// - la note n'a pas changé ailleurs depuis `origine` : la version locale est écrite ;
    ///   identique au disque, rien n'est réécrit ;
    /// - `forcer` (« Garder la mienne ») : `origine` est la version d'ailleurs montrée dans le
    ///   bandeau ; si le disque l'est encore, la version locale est écrite sans fusion ; sinon
    ///   (encore plus récente), rien n'est écrit et [`Enregistrement::Conflit`] la rend ;
    /// - elle a changé ailleurs : fusion à trois voies (`origine`, disque, local, FR-078) ;
    ///   complète, le résultat est écrit ([`Enregistrement::Fusionnee`]) ; sinon **rien n'est
    ///   écrit** ([`Enregistrement::Conflit`]) : jamais d'écrasement sans choix ;
    /// - coffres (D-028) : la note suit le coffre de son arborescence lu sous le verrou ; coffre
    ///   ouvert → chiffrée avec sa clé, fermé → `Verrouille` et rien n'est écrit (une note en
    ///   clair n'entre jamais dans un coffre).
    pub fn enregistrer_note_rapide(
        &self,
        id: &str,
        affiches: Vec<Block>,
        origine: &VersionRapide,
        forcer: bool,
    ) -> Result<Enregistrement, ErreurOperation> {
        let (titre, corps) = separer_titre(affiches);
        self.enregistrer_version(id, titre, corps, origine, forcer)
    }

    /// Enregistrement automatique d'une page de la vue complète (FR-058) : mêmes règles que
    /// [`Operations::enregistrer_note_rapide`] (écriture si rien n'a changé ailleurs, fusion à
    /// trois voies, conflit sans rien écrire, coffres), mais `blocs` est le contenu seul — le
    /// titre de la page ne se modifie pas dans l'éditeur : c'est celui d'`origine`, et un
    /// renommage fait ailleurs entre dans la fusion.
    pub fn enregistrer_page(
        &self,
        id: &str,
        blocs: Vec<Block>,
        origine: &VersionRapide,
        forcer: bool,
    ) -> Result<Enregistrement, ErreurOperation> {
        self.enregistrer_version(id, origine.titre.clone(), blocs, origine, forcer)
    }

    fn enregistrer_version(
        &self,
        id: &str,
        titre: String,
        corps: Vec<Block>,
        origine: &VersionRapide,
        forcer: bool,
    ) -> Result<Enregistrement, ErreurOperation> {
        verifier_bornes(&corps)?;
        let issue = self.magasin.modifier(|base| {
            // Réunie à son double pendant la saisie : le texte va à la note sous son nouvel identifiant.
            let actuel = (base.iter().all(|i| i.id != id))
                .then(|| self.magasin.identifiant_actuel(id))
                .flatten();
            let id = actuel.as_deref().unwrap_or(id);
            // Mot de passe changé ailleurs : le coffre se referme, l'éditeur garde son texte et
            // redemande le mot de passe.
            self.trousseau.fermer_perimes(base);
            let porteur = porteur_attendu(base, id);
            let item = trouver(base, id)?;
            if !item.est_note() {
                return Err(ErreurOperation::PasUneNote { id: id.to_owned() }.into());
            }
            let mut cible = item.clone();
            if porteur.is_some() && cible.lock_owner_id != porteur {
                cible.lock_owner_id = porteur;
            }
            let disque = VersionRapide::de(item, self.trousseau).ok_or(ErreurOperation::Verrouille)?;
            // Écrite sur les deux appareils puis réunie : ses paragraphes ont pris les identifiants de
            // l'autre version. Sans les suivre, chacun passerait pour supprimé ici et ajouté ailleurs.
            let suivis = apparier_blocs(&disque.corps, &origine.corps);
            let mut corps = corps;
            for bloc in &mut corps {
                let rang = origine.corps.iter().position(|b| b.id == bloc.id);
                if let Some(suivi) = rang.map(|r| &suivis[r]) {
                    bloc.id.clone_from(&suivi.id);
                }
            }
            // Le texte écrit n'est alors plus tout à fait celui de l'éditeur, qui doit le reprendre.
            let suivie = suivis != origine.corps;
            let origine = VersionRapide {
                corps: suivis,
                ..origine.clone()
            };
            let disque_vu = disque.meme_contenu(&origine.titre, &origine.corps);
            if forcer && !disque_vu {
                // « Garder la mienne » n'écrase que la version montrée : une version encore plus
                // récente est montrée à son tour, rien n'est écrit.
                return Err(Sortie::SansEcriture(Enregistrement::Conflit { ailleurs: disque }));
            }
            let (titre, corps, fusionnee) = if disque_vu {
                (titre, corps, suivie)
            } else {
                let local = Item {
                    title: titre,
                    blocks: corps,
                    ..Item::default()
                };
                let fusion = fusionner(Some(&origine.en_item()), &disque.en_item(), &local);
                if !fusion.est_complete() {
                    return Err(Sortie::SansEcriture(Enregistrement::Conflit { ailleurs: disque }));
                }
                (fusion.titre, fusion.blocs, true)
            };
            if disque.meme_contenu(&titre, &corps) && cible.lock_owner_id == item.lock_owner_id {
                let version = VersionRapide {
                    titre,
                    corps,
                    ..disque
                };
                let issue = if fusionnee {
                    Enregistrement::Fusionnee(version)
                } else {
                    Enregistrement::Ecrite(version)
                };
                return Err(Sortie::SansEcriture(issue));
            }
            verifier_bornes(&corps)?;
            let mut ecrit = self
                .trousseau
                .preparer_ecriture(&cible, corps.clone())
                .map_err(ErreurOperation::from)?;
            ecrit.title = titre.clone();
            ecrit.updated_at = maintenant_ms().max(item.updated_at + 1);
            let version = VersionRapide {
                titre,
                corps,
                modifie_le: ecrit.updated_at,
            };
            *item = ecrit;
            Ok(if fusionnee {
                Enregistrement::Fusionnee(version)
            } else {
                Enregistrement::Ecrite(version)
            })
        });
        match issue {
            Ok(e) | Err(Sortie::SansEcriture(e)) => Ok(e),
            Err(Sortie::Erreur(e)) => Err(e),
        }
    }

    /// Recrée une note rapide d'après un texte affiché (note supprimée ailleurs pendant qu'elle
    /// avait des modifications locales : rien n'est perdu, FR-039). Rend sa version.
    pub fn recreer_note_rapide(
        &self,
        affiches: Vec<Block>,
    ) -> Result<(String, VersionRapide), ErreurOperation> {
        let dossier = self.dossier_rapide()?;
        let (titre, corps) = separer_titre(affiches);
        verifier_bornes(&corps)?;
        let id = self.creer(ItemType::Note, Some(&dossier), titre, 0, corps)?;
        let base = self.magasin.lire()?;
        let item = base
            .iter()
            .find(|i| i.id == id)
            .ok_or_else(|| ErreurOperation::Introuvable { id: id.clone() })?;
        let version = VersionRapide::de(item, self.trousseau).ok_or(ErreurOperation::Verrouille)?;
        Ok((id, version))
    }
}

/// Écrit `config.json` sous le verrou déjà tenu (écriture notée pour la surveillance).
fn ecrire_config(
    ops: &Operations<'_>,
    emplacement: &Emplacement,
    config: &Config,
) -> Result<(), ErreurOperation> {
    let octets = serde_json::to_vec_pretty(config).map_err(ErreurMagasin::Serialisation)?;
    ops.magasin.noter_ecriture(Changement::Config, &octets);
    ecrire_atomique(&emplacement.config(), &octets)?;
    Ok(())
}
