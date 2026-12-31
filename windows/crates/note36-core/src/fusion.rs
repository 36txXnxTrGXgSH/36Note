//! Fusion d'une note modifiée des deux côtés (écran de conflits de la synchronisation,
//! cahier des charges § 3 : « Fusionner, paragraphe par paragraphe, fusion automatique de ce qui
//! ne se chevauche pas »).
//!
//! Fusion à trois voies quand l'ancêtre commun (la version de la dernière synchro réussie) est
//! connu, à deux voies sinon :
//!
//! 1. **Par bloc**, selon l'identifiant : un bloc ajouté d'un côté est gardé ; un bloc supprimé
//!    d'un côté disparaît si l'autre ne l'a pas touché, sinon c'est un point bloquant
//!    (suppression contre modification) ; un bloc changé d'un seul côté prend ce côté.
//! 2. **Par ligne** pour un bloc de texte ou de liste modifié des deux côtés (diff3) : ce qui ne
//!    se chevauche pas fusionne seul ; deux changements identiques n'en font qu'un ; deux
//!    changements différents au même endroit sont un point bloquant. Chaque ligne garde ses
//!    portions dans son propre repère : les mises en forme suivent le texte fusionné.
//! 3. **Par ligne puis par cellule** pour un tableau ; **par bloc entier** pour une image ou un
//!    bloc de type inconnu.
//! 4. Le **titre** prend le côté qui l'a changé ; changé des deux côtés, point bloquant.
//!
//! Sans ancêtre, rien ne peut passer pour une suppression : tout ce qu'un seul côté possède est
//! gardé (union), et les lignes différentes au même endroit sont des points bloquants.
//!
//! Là où un point bloquant reste ouvert, le résultat contient **la version du PC**, à titre
//! provisoire ; chaque point bloquant donne les versions des deux côtés pour que l'écran de
//! conflits laisse choisir. [`fusionner_avec`] refait la fusion avec ces choix ([`ChoixPoint`]) :
//! une version, l'autre, ou les deux l'une sous l'autre.

use std::collections::{HashMap, HashSet};
use std::ops::Range;

use crate::doublons::nom_compare;
use crate::images::referencees;
use crate::lignes::{Morceau, assembler, morceaux};
use crate::modele::{
    Block, BlockType, ChampsInconnus, ImageRef, Item, StyleSpan, TableData, longueur_utf16, nouvel_id,
};
use crate::operations::{CELLULE_MAX, TITRE_MAX};

/// Côté d'une synchronisation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Cote {
    Telephone,
    Pc,
}

/// Pourquoi un bloc entier n'a pas pu être fusionné.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RaisonBloc {
    /// Supprimé de ce côté, modifié de l'autre.
    SupprimeContreModifie(Cote),
    /// Image, bloc de type inconnu ou type de bloc changé différemment des deux côtés.
    ModifieDesDeuxCotes,
    /// Alignement, style de paragraphe, champs inconnus ou en-tête de tableau changés
    /// différemment des deux côtés.
    Proprietes,
    /// Tableau dont les colonnes ou des groupes de lignes de tailles différentes ont changé des
    /// deux côtés.
    Tableau,
}

/// Ce que la fusion automatique n'a pas pu décider.
#[derive(Debug, Clone, PartialEq)]
pub enum PointBloquant {
    /// Titre changé différemment des deux côtés.
    Titre {
        base: Option<String>,
        telephone: String,
        pc: String,
    },
    /// Lignes d'un bloc de texte changées différemment au même endroit. `ligne` et `nb_lignes`
    /// situent, dans le bloc fusionné, la version provisoire (celle du PC).
    Lignes {
        bloc_id: String,
        ligne: usize,
        nb_lignes: usize,
        base: Vec<String>,
        telephone: Vec<String>,
        pc: Vec<String>,
    },
    /// Cellule de tableau changée différemment des deux côtés (indices dans le tableau
    /// fusionné).
    Cellule {
        bloc_id: String,
        ligne: usize,
        colonne: usize,
        base: Option<String>,
        telephone: String,
        pc: String,
    },
    /// Bloc entier : versions des deux côtés (`None` : supprimé de ce côté).
    Bloc {
        bloc_id: String,
        raison: RaisonBloc,
        telephone: Option<Box<Block>>,
        pc: Option<Box<Block>>,
    },
}

/// Ce que l'utilisateur garde à un point bloquant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ChoixPoint {
    Telephone,
    Pc,
    /// Celle du téléphone puis celle du PC : rien n'est perdu.
    LesDeux,
}

/// Points bloquants rencontrés, et le choix fait pour chacun, dans l'ordre où la fusion les
/// rencontre. Un choix change le contenu, jamais les points : leur rang reste le même d'un passage
/// à l'autre.
struct Points<'a> {
    liste: Vec<PointBloquant>,
    choix: &'a [ChoixPoint],
}

impl Points<'_> {
    /// Note le point ; rend le choix fait pour lui, `None` s'il reste à faire.
    fn signaler(&mut self, point: PointBloquant) -> Option<ChoixPoint> {
        let choix = self.choix.get(self.liste.len()).copied();
        self.liste.push(point);
        choix
    }
}

/// Résultat d'une fusion.
#[derive(Debug, Clone, PartialEq)]
pub struct Fusion {
    /// Blocs fusionnés (version du PC là où un point bloquant reste ouvert).
    pub blocs: Vec<Block>,
    /// Titre fusionné (celui du PC en cas de point bloquant).
    pub titre: String,
    /// Ce que la fusion n'a pas pu décider seule, tranché ou non ([`fusionner_avec`]).
    pub points_bloquants: Vec<PointBloquant>,
}

impl Fusion {
    /// La fusion s'est-elle faite sans rien laisser à décider ?
    pub fn est_complete(&self) -> bool {
        self.points_bloquants.is_empty()
    }
}

/// Fusionne les versions téléphone et PC d'une note, avec leur ancêtre commun s'il est connu.
/// Seuls le titre et les blocs sont fusionnés ; le reste de l'élément relève de la synchro.
pub fn fusionner(base: Option<&Item>, telephone: &Item, pc: &Item) -> Fusion {
    fusionner_avec(base, telephone, pc, &[])
}

/// [`fusionner`], avec les choix de l'utilisateur pour les points bloquants, dans l'ordre de
/// [`Fusion::points_bloquants`]. Un point sans choix garde la version provisoire.
pub fn fusionner_avec(base: Option<&Item>, telephone: &Item, pc: &Item, choix: &[ChoixPoint]) -> Fusion {
    let mut points = Points {
        liste: Vec::new(),
        choix,
    };
    let titre = match trois_voies(base.map(|b| &b.title), &telephone.title, &pc.title) {
        Some(titre) => titre,
        None => {
            let point = PointBloquant::Titre {
                base: base.map(|b| b.title.clone()),
                telephone: telephone.title.clone(),
                pc: pc.title.clone(),
            };
            match points.signaler(point) {
                Some(ChoixPoint::Telephone) => telephone.title.clone(),
                Some(ChoixPoint::LesDeux) => reunir_titres(&telephone.title, &pc.title),
                Some(ChoixPoint::Pc) | None => pc.title.clone(),
            }
        }
    };
    let blocs = fusionner_blocs(
        base.map(|b| b.blocks.as_slice()),
        &telephone.blocks,
        &pc.blocks,
        &mut points,
    );
    Fusion {
        blocs,
        titre,
        points_bloquants: points.liste,
    }
}

/// Deux titres en un seul ; celui du PC si l'ensemble dépasse ce que le téléphone accepte.
fn reunir_titres(telephone: &str, pc: &str) -> String {
    if telephone.trim().is_empty() || pc.trim().is_empty() {
        return format!("{telephone}{pc}");
    }
    let titre = format!("{telephone}{ENTRE}{pc}");
    if longueur_utf16(&titre) > TITRE_MAX {
        return pc.to_owned();
    }
    titre
}

/// Donne aux blocs du PC l'identifiant du bloc qui leur correspond sur le téléphone, pour deux
/// notes écrites chacune de leur côté : sans aucun bloc commun, [`fusionner`] les mettrait bout à
/// bout, lignes identiques comprises. Correspondent les blocs de même contenu, puis, entre deux
/// d'entre eux, les blocs de texte ou les tableaux de même sorte, dans l'ordre. Une image n'est
/// rapprochée que d'elle-même. Deux versions d'une même note, qui ont déjà un bloc en commun, sont
/// laissées telles quelles.
pub fn apparier_blocs(telephone: &[Block], pc: &[Block]) -> Vec<Block> {
    if pc.iter().any(|b| telephone.iter().any(|t| t.id == b.id)) {
        return pc.to_vec();
    }
    let sans_id = |blocs: &[Block]| -> Vec<Block> {
        let vide = |b: &Block| Block {
            id: String::new(),
            ..b.clone()
        };
        blocs.iter().map(vide).collect()
    };
    let mut paires: Vec<(usize, usize)> = Vec::new();
    let (mut i, mut j) = (0, 0);
    for (a, b) in paires_communes(&sans_id(telephone), &sans_id(pc))
        .into_iter()
        .chain([(telephone.len(), pc.len())])
    {
        // Entre deux blocs de même contenu : ceux de même sorte, dans l'ordre.
        let (rangs_tel, sortes_tel) = sortes(&telephone[i..a]);
        let (rangs_pc, sortes_pc) = sortes(&pc[j..b]);
        for (x, y) in paires_communes(&sortes_tel, &sortes_pc) {
            paires.push((i + rangs_tel[x], j + rangs_pc[y]));
        }
        if a < telephone.len() {
            paires.push((a, b));
        }
        (i, j) = (a + 1, b + 1);
    }
    let mut resultat = pc.to_vec();
    let mut pris: HashSet<&str> = HashSet::new();
    for (a, b) in paires {
        if pris.insert(&telephone[a].id) {
            resultat[b].id = telephone[a].id.clone();
        }
    }
    resultat
}

/// Le titre et le contenu de `version` se retrouvent-ils en entier, dans le même ordre, dans cette
/// fusion ? Une ligne répétée compte autant de fois qu'elle est écrite.
pub fn tout_y_est(version: &Item, titre: &str, blocs: &[Block]) -> bool {
    enum Trace<'a> {
        Ligne(Morceau),
        Cellule(&'a str),
        Image(&'a str, &'a str),
        /// Bloc d'une version plus récente : tout ce qu'il porte.
        Autre(&'a Block),
    }
    fn traces(blocs: &[Block]) -> Vec<Trace<'_>> {
        let mut traces = Vec::new();
        for bloc in blocs {
            if let Some(image) = &bloc.image {
                traces.push(Trace::Image(&image.id, &bloc.text));
            } else if let Some(table) = &bloc.table {
                traces.extend(table.rows.iter().flatten().map(|c| Trace::Cellule(c)));
            } else if est_texte(&bloc.genre) {
                traces.extend(morceaux(bloc).into_iter().map(Trace::Ligne));
            } else {
                traces.push(Trace::Autre(bloc));
            }
        }
        traces
    }
    // « Les deux » réunit deux titres, deux cellules ou deux légendes en une.
    let contient = |garde: &str, texte: &str| {
        texte.trim().is_empty() || garde == texte || garde.split(ENTRE).any(|partie| partie == texte)
    };
    let meme = |gardee: &Trace<'_>, voulue: &Trace<'_>| match (gardee, voulue) {
        (Trace::Ligne(g), Trace::Ligne(v)) => g == v,
        (Trace::Cellule(g), Trace::Cellule(v)) => contient(g, v),
        (Trace::Image(id, g), Trace::Image(voulu, v)) => id == voulu && contient(g, v),
        (Trace::Autre(g), Trace::Autre(v)) => {
            let id = v.id.clone();
            Block { id, ..(*g).clone() } == **v
        }
        _ => false,
    };
    let vide = |trace: &Trace<'_>| match trace {
        Trace::Ligne(m) => m.texte.trim().is_empty(),
        Trace::Cellule(texte) => texte.trim().is_empty(),
        _ => false,
    };
    let gardees = traces(blocs);
    let mut reste = gardees.iter();
    let images = referencees(blocs);
    contient(&nom_compare(titre), &nom_compare(&version.title))
        && referencees(&version.blocks).iter().all(|i| images.contains(i))
        && (traces(&version.blocks).iter())
            .filter(|v| !vide(v))
            .all(|voulue| reste.any(|gardee| meme(gardee, voulue)))
}

/// Entre deux titres, deux cellules ou deux légendes gardés ensemble.
const ENTRE: &str = " / ";

/// Blocs qui se fusionnent (textes, listes, tableaux) : leur rang et leur sorte.
type Sorte<'a> = (&'a BlockType, Option<&'a str>, Option<&'a str>);

fn sortes(blocs: &[Block]) -> (Vec<usize>, Vec<Sorte<'_>>) {
    (blocs.iter().enumerate())
        .filter(|(_, b)| est_texte(&b.genre) || b.genre == BlockType::Table)
        .map(|(rang, b)| (rang, (&b.genre, b.alignement.as_deref(), b.style.as_deref())))
        .unzip()
}

/// Les lignes des deux versions, celles du téléphone d'abord ; une ligne de même texte une seule fois,
/// avec la mise en forme du PC.
fn reunir_lignes(telephone: &[Morceau], pc: &[Morceau]) -> Vec<Morceau> {
    let mut lignes = Vec::with_capacity(telephone.len() + pc.len());
    let textes = |l: &[Morceau]| l.iter().map(|m| m.texte.clone()).collect::<Vec<_>>();
    let (mut i, mut j) = (0, 0);
    for (a, b) in paires_communes(&textes(telephone), &textes(pc))
        .into_iter()
        .chain([(telephone.len(), pc.len())])
    {
        lignes.extend_from_slice(&telephone[i..a]);
        lignes.extend_from_slice(&pc[j..b]);
        lignes.extend(pc.get(b).cloned());
        (i, j) = (a + 1, b + 1);
    }
    lignes
}

/// Fusion à trois voies d'une valeur simple : identique des deux côtés, ou changée d'un seul
/// côté. `None` : changée différemment des deux côtés (ou différente sans ancêtre).
fn trois_voies<T: PartialEq + Clone>(base: Option<&T>, telephone: &T, pc: &T) -> Option<T> {
    if telephone == pc || base == Some(pc) {
        Some(telephone.clone())
    } else if base == Some(telephone) {
        Some(pc.clone())
    } else {
        None
    }
}

// ---------------------------------------------------------------------------------- blocs

/// Fusionne deux listes de blocs, par identifiant.
fn fusionner_blocs(
    base: Option<&[Block]>,
    telephone: &[Block],
    pc: &[Block],
    points: &mut Points<'_>,
) -> Vec<Block> {
    let par_id = |blocs: &[Block]| -> HashMap<String, Block> {
        let mut carte = HashMap::new();
        for bloc in blocs {
            carte.entry(bloc.id.clone()).or_insert_with(|| bloc.clone());
        }
        carte
    };
    let base_ids = base.map(par_id);
    let (tel_ids, pc_ids) = (par_id(telephone), par_id(pc));

    // Contenu de chaque bloc gardé : deux blocs quand l'utilisateur garde les deux versions.
    let mut gardes: HashMap<String, Vec<Block>> = HashMap::new();
    let mut tous: Vec<&str> = telephone.iter().chain(pc).map(|b| b.id.as_str()).collect();
    let mut vus = HashSet::new();
    tous.retain(|id| vus.insert(*id));
    for id in tous {
        let b = base_ids.as_ref().and_then(|carte| carte.get(id));
        match (tel_ids.get(id), pc_ids.get(id)) {
            (Some(t), Some(p)) => {
                gardes.insert(id.to_owned(), fusionner_bloc(b, t, p, points));
            }
            (Some(seul), None) | (None, Some(seul)) => {
                let cote_supprimant = if tel_ids.contains_key(id) {
                    Cote::Pc
                } else {
                    Cote::Telephone
                };
                match b {
                    // Ajouté d'un côté (ou pas d'ancêtre) : gardé.
                    None => {
                        gardes.insert(id.to_owned(), vec![seul.clone()]);
                    }
                    // Supprimé d'un côté, inchangé de l'autre : suppression gardée.
                    Some(ancien) if ancien == seul => {}
                    // Supprimé d'un côté, modifié de l'autre : point bloquant, bloc gardé.
                    Some(_) => {
                        let (telephone, pc) = match cote_supprimant {
                            Cote::Pc => (Some(Box::new(seul.clone())), None),
                            Cote::Telephone => (None, Some(Box::new(seul.clone()))),
                        };
                        let choix = points.signaler(PointBloquant::Bloc {
                            bloc_id: id.to_owned(),
                            raison: RaisonBloc::SupprimeContreModifie(cote_supprimant),
                            telephone,
                            pc,
                        });
                        let suppression = match cote_supprimant {
                            Cote::Telephone => ChoixPoint::Telephone,
                            Cote::Pc => ChoixPoint::Pc,
                        };
                        if choix != Some(suppression) {
                            gardes.insert(id.to_owned(), vec![seul.clone()]);
                        }
                    }
                }
            }
            (None, None) => {}
        }
    }

    // Ordre : celui des deux côtés, entrelacés autour de leurs blocs communs.
    let ids_tel: Vec<&str> = telephone.iter().map(|b| b.id.as_str()).collect();
    let ids_pc: Vec<&str> = pc.iter().map(|b| b.id.as_str()).collect();
    let mut ordre = Vec::new();
    let (mut i, mut j) = (0, 0);
    for (a, b) in paires_communes(&ids_tel, &ids_pc)
        .into_iter()
        .chain([(ids_tel.len(), ids_pc.len())])
    {
        ordre.extend_from_slice(&ids_tel[i..a]);
        ordre.extend_from_slice(&ids_pc[j..b]);
        if a < ids_tel.len() {
            ordre.push(ids_tel[a]);
        }
        (i, j) = (a + 1, b + 1);
    }
    let mut emis = HashSet::new();
    ordre
        .into_iter()
        .filter(|id| emis.insert(*id))
        .filter_map(|id| gardes.remove(id))
        .flatten()
        .collect()
}

fn est_texte(genre: &BlockType) -> bool {
    matches!(genre, BlockType::Text | BlockType::Bullet | BlockType::Numbered)
}

/// Les deux versions d'un bloc entier, celle du téléphone d'abord. Une image ne peut pas être deux
/// fois dans la note : si c'est la même, ses deux légendes sont réunies ; dans une cellule des deux
/// tableaux, elle reste dans le premier.
fn les_deux_blocs(telephone: &Block, pc: &Block) -> Vec<Block> {
    let image = |b: &Block| b.image.as_ref().map(|i| i.id.clone());
    if image(pc).is_some() && image(pc) == image(telephone) {
        let mut bloc = pc.clone();
        if telephone.text != pc.text {
            bloc.text = [&telephone.text, &pc.text]
                .into_iter()
                .filter(|t| !t.trim().is_empty())
                .map(String::as_str)
                .collect::<Vec<_>>()
                .join(ENTRE);
        }
        return vec![bloc];
    }
    let mut second = Block {
        id: nouvel_id(),
        ..pc.clone()
    };
    if let Some(table) = &mut second.table {
        let deja = referencees(std::slice::from_ref(telephone));
        for ligne in 0..table.nb_lignes() {
            for colonne in 0..table.nb_colonnes() {
                let mut images = table.images_a(ligne, colonne).to_vec();
                images.retain(|i| !deja.contains(&i.id));
                if images.len() < table.images_a(ligne, colonne).len() {
                    table.definir_images_cellule(ligne, colonne, images);
                }
            }
        }
    }
    vec![telephone.clone(), second]
}

/// Fusionne un bloc présent des deux côtés ; deux blocs si l'utilisateur garde les deux versions
/// d'un bloc qui ne se fusionne pas.
fn fusionner_bloc(
    base: Option<&Block>,
    telephone: &Block,
    pc: &Block,
    points: &mut Points<'_>,
) -> Vec<Block> {
    if let Some(bloc) = trois_voies(base, telephone, pc) {
        return vec![bloc];
    }
    let tout_le_bloc = |points: &mut Points<'_>, raison| {
        let choix = points.signaler(PointBloquant::Bloc {
            bloc_id: pc.id.clone(),
            raison,
            telephone: Some(Box::new(telephone.clone())),
            pc: Some(Box::new(pc.clone())),
        });
        match choix {
            Some(ChoixPoint::Telephone) => vec![telephone.clone()],
            Some(ChoixPoint::LesDeux) => les_deux_blocs(telephone, pc),
            Some(ChoixPoint::Pc) | None => vec![pc.clone()],
        }
    };
    let Some(genre) = trois_voies(base.map(|b| &b.genre), &telephone.genre, &pc.genre) else {
        return tout_le_bloc(points, RaisonBloc::ModifieDesDeuxCotes);
    };
    let alignement = trois_voies(base.map(|b| &b.alignement), &telephone.alignement, &pc.alignement);
    // Style de paragraphe (chapeau, bloc de code, D-061) : comme l'alignement. Android 1.26 le
    // garde en champ inconnu, relu ici dans `style` des deux côtés.
    let style = trois_voies(base.map(|b| &b.style), &telephone.style, &pc.style);
    let extra = trois_voies(base.map(|b| &b.extra), &telephone.extra, &pc.extra);
    let (Some(alignement), Some(style), Some(extra)) = (alignement, style, extra) else {
        return tout_le_bloc(points, RaisonBloc::Proprietes);
    };
    let modele = Block {
        id: pc.id.clone(),
        genre: genre.clone(),
        alignement,
        style,
        extra,
        ..Block::default()
    };

    if est_texte(&genre) {
        let lignes_base = base.map(morceaux);
        let resultat = fusion3(lignes_base.as_deref(), &morceaux(telephone), &morceaux(pc));
        let mut lignes: Vec<Morceau> = Vec::new();
        for region in resultat {
            match region {
                Region::Resolue(l) => lignes.extend(l),
                Region::Conflit { base, telephone, pc } => {
                    let textes = |l: &[Morceau]| l.iter().map(|m| m.texte.clone()).collect::<Vec<_>>();
                    let choix = points.signaler(PointBloquant::Lignes {
                        bloc_id: modele.id.clone(),
                        ligne: lignes.len(),
                        nb_lignes: pc.len(),
                        base: textes(&base),
                        telephone: textes(&telephone),
                        pc: textes(&pc),
                    });
                    match choix {
                        Some(ChoixPoint::Telephone) => lignes.extend(telephone),
                        Some(ChoixPoint::LesDeux) => lignes.extend(reunir_lignes(&telephone, &pc)),
                        Some(ChoixPoint::Pc) | None => lignes.extend(pc),
                    }
                }
            }
        }
        // Un bloc vide garde une ligne vide (un texte vide reste un texte vide).
        return vec![assembler(modele, &lignes)];
    }
    if genre == BlockType::Table {
        let tables = (
            base.and_then(|b| b.table.as_ref()),
            telephone.table.as_ref(),
            pc.table.as_ref(),
        );
        let texte = trois_voies(base.map(|b| &b.text), &telephone.text, &pc.text);
        if let ((b, Some(t), Some(p)), Some(texte)) = (tables, texte) {
            let avant = points.liste.len();
            if let Some(table) = fusionner_tableau(&modele.id, b, t, p, points) {
                return vec![Block {
                    text: texte,
                    table: Some(table),
                    ..modele
                }];
            }
            points.liste.truncate(avant);
        }
        return tout_le_bloc(points, RaisonBloc::Tableau);
    }
    // Image ou bloc inconnu : par bloc entier.
    tout_le_bloc(points, RaisonBloc::ModifieDesDeuxCotes)
}

// ---------------------------------------------------------------------------------- tableaux

/// Une cellule : texte, portions et images (FR-141, D-064 : fusionnées avec elle, comme ses
/// portions).
type Cellule = (String, Vec<StyleSpan>, Vec<ImageRef>);

fn rangees(table: &TableData) -> Vec<Vec<Cellule>> {
    table
        .rows
        .iter()
        .enumerate()
        .map(|(l, ligne)| {
            ligne
                .iter()
                .enumerate()
                .map(|(c, texte)| {
                    (
                        texte.clone(),
                        table.portions_a(l, c).to_vec(),
                        table.images_a(l, c).to_vec(),
                    )
                })
                .collect()
        })
        .collect()
}

/// Deux versions d'une cellule en une : textes séparés par une barre, mises en forme et images des
/// deux. Celle du PC si l'ensemble dépasse ce qu'une cellule peut contenir.
fn reunir_cellules(telephone: Cellule, pc: Cellule) -> Cellule {
    let (mut texte, mut portions, mut images) = telephone;
    if texte != pc.0 {
        if !texte.is_empty() && !pc.0.is_empty() {
            texte.push_str(ENTRE);
        }
        let decalage = i32::try_from(longueur_utf16(&texte)).unwrap_or(i32::MAX);
        texte.push_str(&pc.0);
        if longueur_utf16(&texte) > CELLULE_MAX {
            return pc;
        }
        portions.extend(pc.1.into_iter().map(|p| StyleSpan {
            start: p.start + decalage,
            end: p.end + decalage,
            ..p
        }));
    }
    for image in pc.2 {
        if images.iter().all(|i| i.id != image.id) {
            images.push(image);
        }
    }
    (texte, portions, images)
}

/// Fusion d'un tableau par lignes, puis cellule par cellule dans les lignes changées des deux
/// côtés. `None` : impossible (colonnes changées, groupes de lignes de tailles différentes).
fn fusionner_tableau(
    bloc_id: &str,
    base: Option<&TableData>,
    telephone: &TableData,
    pc: &TableData,
    points: &mut Points<'_>,
) -> Option<TableData> {
    let colonnes = pc.nb_colonnes();
    if telephone.nb_colonnes() != colonnes || base.is_some_and(|b| b.nb_colonnes() != colonnes) {
        return None;
    }
    let header_row = trois_voies(base.map(|b| &b.header_row), &telephone.header_row, &pc.header_row)?;
    let extra: ChampsInconnus = trois_voies(base.map(|b| &b.extra), &telephone.extra, &pc.extra)?;
    let rangees_base = base.map(rangees);
    let mut resultat: Vec<Vec<Cellule>> = Vec::new();
    for region in fusion3(rangees_base.as_deref(), &rangees(telephone), &rangees(pc)) {
        match region {
            Region::Resolue(r) => resultat.extend(r),
            Region::Conflit { base, telephone, pc } => {
                let meme_taille = telephone.len() == pc.len() && (base.is_empty() || base.len() == pc.len());
                if !meme_taille {
                    return None;
                }
                for (k, (t, p)) in telephone.iter().zip(&pc).enumerate() {
                    let b = base.get(k);
                    let mut ligne = Vec::with_capacity(colonnes);
                    for c in 0..colonnes {
                        let cb = b.and_then(|r| r.get(c));
                        let (Some(ct), Some(cp)) = (t.get(c), p.get(c)) else {
                            return None;
                        };
                        match trois_voies(cb, ct, cp) {
                            Some(cellule) => ligne.push(cellule),
                            None => {
                                let choix = points.signaler(PointBloquant::Cellule {
                                    bloc_id: bloc_id.to_owned(),
                                    ligne: resultat.len(),
                                    colonne: c,
                                    base: cb.map(|x| x.0.clone()),
                                    telephone: ct.0.clone(),
                                    pc: cp.0.clone(),
                                });
                                ligne.push(match choix {
                                    Some(ChoixPoint::Telephone) => ct.clone(),
                                    Some(ChoixPoint::LesDeux) => reunir_cellules(ct.clone(), cp.clone()),
                                    Some(ChoixPoint::Pc) | None => cp.clone(),
                                });
                            }
                        }
                    }
                    resultat.push(ligne);
                }
            }
        }
    }
    let mut table = TableData {
        rows: Vec::new(),
        header_row,
        cell_spans: Default::default(),
        cell_images: Default::default(),
        extra,
    };
    for (l, ligne) in resultat.into_iter().enumerate() {
        let mut textes = Vec::with_capacity(ligne.len());
        for (c, (texte, portions, images)) in ligne.into_iter().enumerate() {
            textes.push(texte);
            table.definir_portions_cellule(l, c, portions);
            table.definir_images_cellule(l, c, images);
        }
        table.rows.push(textes);
    }
    Some(table)
}

// ---------------------------------------------------------------------------------- diff3

/// Une région du résultat d'une fusion de suites.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Region<T> {
    /// Éléments décidés (communs, ou changés d'un seul côté, ou changés à l'identique).
    Resolue(Vec<T>),
    /// Changements différents au même endroit.
    Conflit {
        base: Vec<T>,
        telephone: Vec<T>,
        pc: Vec<T>,
    },
}

/// Au-delà de ce nombre de cases, la partie centrale n'est pas alignée finement (protection
/// contre une note énorme réécrite des deux côtés) : elle compte comme un seul changement.
const CASES_MAX: usize = 4_000_000;

/// Paires d'indices des éléments communs à `a` et `b` (plus longue sous-suite commune), en
/// ordre croissant.
pub fn paires_communes<T: PartialEq>(a: &[T], b: &[T]) -> Vec<(usize, usize)> {
    let debut = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    let fin = a[debut..]
        .iter()
        .rev()
        .zip(b[debut..].iter().rev())
        .take_while(|(x, y)| x == y)
        .count();
    let (ma, mb) = (&a[debut..a.len() - fin], &b[debut..b.len() - fin]);
    let mut paires: Vec<(usize, usize)> = (0..debut).map(|i| (i, i)).collect();
    if !ma.is_empty() && !mb.is_empty() && ma.len().saturating_mul(mb.len()) <= CASES_MAX {
        // Longueurs des plus longues sous-suites communes des suffixes.
        let largeur = mb.len() + 1;
        let mut t = vec![0u32; (ma.len() + 1) * largeur];
        for i in (0..ma.len()).rev() {
            for j in (0..mb.len()).rev() {
                t[i * largeur + j] = if ma[i] == mb[j] {
                    t[(i + 1) * largeur + j + 1] + 1
                } else {
                    t[(i + 1) * largeur + j].max(t[i * largeur + j + 1])
                };
            }
        }
        let (mut i, mut j) = (0, 0);
        while i < ma.len() && j < mb.len() {
            if ma[i] == mb[j] {
                paires.push((debut + i, debut + j));
                i += 1;
                j += 1;
            } else if t[(i + 1) * largeur + j] >= t[i * largeur + j + 1] {
                i += 1;
            } else {
                j += 1;
            }
        }
    }
    paires.extend((0..fin).map(|k| (a.len() - fin + k, b.len() - fin + k)));
    paires
}

/// Un changement d'un côté : `base[ancien]` remplacé par `cote[nouveau]`.
#[derive(Debug, Clone)]
struct Changement {
    ancien: Range<usize>,
    nouveau: Range<usize>,
    cote: Cote,
}

fn changements<T: PartialEq>(base: &[T], cote: &[T], qui: Cote) -> Vec<Changement> {
    let mut resultat = Vec::new();
    let (mut i, mut j) = (0, 0);
    for (a, b) in paires_communes(base, cote)
        .into_iter()
        .chain([(base.len(), cote.len())])
    {
        if a > i || b > j {
            resultat.push(Changement {
                ancien: i..a,
                nouveau: j..b,
                cote: qui,
            });
        }
        (i, j) = (a + 1, b + 1);
    }
    resultat
}

/// Deux changements de côtés différents se chevauchent-ils ? Une insertion juste avant ou juste
/// après un changement de l'autre côté ne le chevauche pas (elle se place avant ou après) ; deux
/// insertions au même endroit, si.
fn chevauchent(x: &Changement, y: &Changement) -> bool {
    match (x.ancien.is_empty(), y.ancien.is_empty()) {
        (false, false) => x.ancien.start < y.ancien.end && y.ancien.start < x.ancien.end,
        (true, false) => y.ancien.start < x.ancien.start && x.ancien.start < y.ancien.end,
        (false, true) => x.ancien.start < y.ancien.start && y.ancien.start < x.ancien.end,
        (true, true) => x.ancien.start == y.ancien.start,
    }
}

/// Fusion à trois voies de deux suites (diff3). Sans ancêtre, l'ancêtre pris est la plus longue
/// sous-suite commune des deux côtés : tout ce qu'un seul côté possède est alors un ajout.
pub(crate) fn fusion3<T: PartialEq + Clone>(base: Option<&[T]>, telephone: &[T], pc: &[T]) -> Vec<Region<T>> {
    let commune: Vec<T>;
    let base = match base {
        Some(b) => b,
        None => {
            commune = paires_communes(telephone, pc)
                .into_iter()
                .map(|(i, _)| telephone[i].clone())
                .collect();
            &commune
        }
    };
    let mut tous = changements(base, telephone, Cote::Telephone);
    tous.extend(changements(base, pc, Cote::Pc));
    // Les insertions avant les remplacements qui commencent au même endroit.
    tous.sort_by_key(|c| (c.ancien.start, !c.ancien.is_empty(), c.ancien.end));

    let version = |c: &Changement| -> &[T] {
        match c.cote {
            Cote::Telephone => &telephone[c.nouveau.clone()],
            Cote::Pc => &pc[c.nouveau.clone()],
        }
    };
    let mut regions: Vec<Region<T>> = Vec::new();
    let ajouter = |regions: &mut Vec<Region<T>>, elements: &[T]| {
        if elements.is_empty() {
            return;
        }
        match regions.last_mut() {
            Some(Region::Resolue(v)) => v.extend_from_slice(elements),
            _ => regions.push(Region::Resolue(elements.to_vec())),
        }
    };

    let mut position = 0;
    let mut k = 0;
    while k < tous.len() {
        // Groupe : les changements reliés par des chevauchements entre côtés.
        let mut groupe = vec![k];
        k += 1;
        while k < tous.len()
            && groupe
                .iter()
                .any(|&g| tous[g].cote != tous[k].cote && chevauchent(&tous[g], &tous[k]))
        {
            groupe.push(k);
            k += 1;
        }
        let debut = groupe
            .iter()
            .map(|&g| tous[g].ancien.start)
            .min()
            .unwrap_or(position);
        let fin = groupe
            .iter()
            .map(|&g| tous[g].ancien.end)
            .max()
            .unwrap_or(position);
        ajouter(&mut regions, &base[position.min(debut)..debut]);
        position = position.max(fin);

        if groupe.len() == 1 {
            ajouter(&mut regions, version(&tous[groupe[0]]));
            continue;
        }
        // Version de chaque côté sur toute l'étendue du groupe.
        let etendue = |qui: Cote| -> Vec<T> {
            let mut v = Vec::new();
            let mut p = debut;
            for &g in groupe.iter().filter(|&&g| tous[g].cote == qui) {
                v.extend_from_slice(&base[p..tous[g].ancien.start]);
                v.extend_from_slice(version(&tous[g]));
                p = tous[g].ancien.end;
            }
            v.extend_from_slice(&base[p..fin]);
            v
        };
        let (t, p) = (etendue(Cote::Telephone), etendue(Cote::Pc));
        if t == p {
            ajouter(&mut regions, &t);
        } else {
            regions.push(Region::Conflit {
                base: base[debut..fin].to_vec(),
                telephone: t,
                pc: p,
            });
        }
    }
    ajouter(&mut regions, &base[position..]);
    regions
}

#[cfg(test)]
mod tests;
