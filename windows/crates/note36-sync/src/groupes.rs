//! Dossiers protégés : ce qui peut se synchroniser, et ce qui attend.
//!
//! Le contenu d'une note protégée est chiffré avec le verrou (sel et contrôle) du dossier qui la
//! protège. Quand ce verrou change d'un côté, ou qu'un élément entre dans un dossier protégé, une
//! copie faite sans les autres rendrait des notes illisibles, et l'autre côté refuserait **toute**
//! la demande.
//!
//! [`tenir`] part de ce qu'on voudrait appliquer, calcule l'état qu'auraient les deux côtés, et met
//! de côté ce qui y laisserait :
//! - un contenu chiffré avec un autre verrou que celui de son dossier, ou hors de tout dossier
//!   protégé ;
//! - un contenu en clair dans un dossier protégé fermé (le téléphone et le dossier partagé sont
//!   toujours pris pour fermés) ;
//! - un élément dont le dossier parent n'arrive pas, un dossier supprimé qui n'est pas vide ;
//!
//! puis recommence, jusqu'à ce que le reste soit cohérent. Ce qui est mis de côté reste tel quel
//! des deux côtés, avec la raison pour l'utilisateur ([`Retenu::message`]) ; le reste passe.
//!
//! Le même calcul sert deux fois : à l'analyse, où tout est accepté et tout dossier que le PC peut
//! ouvrir est supposé ouvert (ce qui attend alors ne peut pas passer, et n'est pas proposé), puis à
//! l'application, avec ce qui est vraiment accepté et ouvert.

use std::collections::{BTreeMap, BTreeSet};

use note36_core::modele::{Item, LockInfo};

use crate::decision::{Action, Plan};

/// Pourquoi un dossier protégé attend, de la raison la plus passagère à la plus sérieuse.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Raison {
    /// Une partie de ses changements n'est pas appliquée cette fois (suppressions à confirmer,
    /// élément modifié depuis l'analyse…) : le reste attend avec elle.
    Incomplet,
    /// Une note y entre, ou en sort vers un autre dossier protégé : il faut l'ouvrir ici.
    Ferme,
    /// Supprimé d'un côté, alors qu'un élément protégé y a été ajouté ou modifié de l'autre.
    Supprime,
    /// Mot de passe changé d'un côté, dossier ou contenu changé de l'autre.
    DeuxCotes,
}

/// Dossier protégé laissé tel quel des deux côtés, avec ce qui en dépend.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Retenu {
    pub titre: String,
    pub raison: Raison,
    /// Identifiants des éléments, dossier compris.
    pub membres: BTreeSet<String>,
}

impl Retenu {
    /// Ce que l'utilisateur lit, et comment en sortir. `None` : ce qui manque est déjà signalé
    /// ailleurs (suppressions à confirmer, élément modifié depuis l'analyse).
    pub fn message(&self) -> Option<String> {
        let titre = &self.titre;
        match self.raison {
            Raison::Incomplet => None,
            Raison::Ferme => Some(format!(
                "« {titre} » est protégé et fermé, et une note doit y entrer ou en sortir : rien n'y est \
                 synchronisé. Pour qu'elle soit chiffrée comme il faut, ouvrez-le, puis synchronisez"
            )),
            Raison::Supprime => Some(format!(
                "Le dossier protégé « {titre} » a été supprimé d'un côté, et son contenu a changé de \
                 l'autre : ce contenu y reste, sans être synchronisé. Supprimez-le aussi, ou retirez \
                 son mot de passe pour le garder"
            )),
            Raison::DeuxCotes => Some(format!(
                "Le mot de passe de « {titre} » a changé d'un côté et ce dossier ou son contenu de \
                 l'autre : rien n'y est synchronisé. Retirez son mot de passe partout où il en a un, \
                 synchronisez, puis remettez-le. Si ce message revient quand même, sortez-en les notes \
                 et les sous-dossiers sur chaque appareil, et synchronisez"
            )),
        }
    }
}

/// Les éléments d'un côté, par identifiant.
type Cote<'a> = BTreeMap<&'a str, &'a Item>;

/// Les deux côtés avant d'appliquer quoi que ce soit.
pub(crate) struct Cotes<'a> {
    plan: &'a Plan,
    ici: Cote<'a>,
    la_bas: Cote<'a>,
    /// Identiques des deux côtés.
    identiques: BTreeSet<&'a str>,
    /// L'autre côté refuse un verrou changé sans les sous-dossiers qui le désignent.
    sous_dossiers_exiges: bool,
    /// Notes de l'autre côté que le verrou de leur dossier n'ouvre pas.
    illisibles: BTreeSet<String>,
}

/// Ce que [`tenir`] laisse passer, et ce qu'il met de côté.
#[derive(Debug, Default)]
pub(crate) struct Tenue {
    pub passent: BTreeSet<String>,
    /// Par identifiant du dossier protégé, ou de la note qui attend seule si lui passe.
    pub retenus: BTreeMap<String, Retenu>,
    /// Dossiers supprimés ici qui ne seraient pas vides de l'autre côté : ils y restent.
    pub pas_vides: BTreeSet<String>,
    /// Inchangés, mais à renvoyer avec le dossier dont le verrou change.
    pub a_renvoyer: BTreeSet<String>,
    /// À envoyer dans une seule demande, ou pas du tout.
    pub ensembles: Vec<BTreeSet<String>>,
    /// Dossiers dont le verrou diffère encore d'un côté à l'autre après cette synchro.
    pub desaccords: BTreeSet<String>,
}

/// Un élément dans l'état qu'aurait un côté.
#[derive(Clone, Copy)]
struct Place<'a> {
    item: &'a Item,
    parent: Option<&'a str>,
    /// `lockOwnerId`.
    porteur: Option<&'a str>,
    contenu: Contenu<'a>,
    /// Écrit par cette synchronisation.
    ecrit: bool,
}

#[derive(Clone, Copy)]
enum Contenu<'a> {
    /// Note en clair, ou dossier.
    Clair,
    /// Chiffré avec ce verrou (`None` : introuvable du côté d'où vient l'élément).
    Chiffre(Option<&'a LockInfo>),
}

type Etat<'a> = BTreeMap<&'a str, Place<'a>>;

/// Un élément qui ne peut pas rester ainsi.
struct Ecart<'a> {
    id: &'a str,
    ici: bool,
    /// Dossier protégé en cause.
    porteur: Option<&'a str>,
    /// Celui que l'élément désigne (`lockOwnerId`).
    designe: Option<&'a str>,
    raison: Raison,
}

/// États des deux côtés si `passent` s'appliquait.
struct Apres<'a> {
    ici: Etat<'a>,
    la_bas: Etat<'a>,
    ecarts: Vec<Ecart<'a>>,
    pas_vides: Vec<&'a str>,
    a_renvoyer: BTreeSet<&'a str>,
}

pub(crate) fn meme_verrou(a: Option<&LockInfo>, b: Option<&LockInfo>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => a.salt == b.salt && a.check == b.check,
        (a, b) => a.is_none() && b.is_none(),
    }
}

fn verrou<'a>(etat: &Etat<'a>, id: &str) -> Option<&'a LockInfo> {
    etat.get(id).and_then(|p| p.item.lock.as_ref())
}

/// L'élément puis ses dossiers, du plus proche au plus lointain (borné : pas de boucle infinie).
fn lignee<'a>(etat: &Etat<'a>, id: &'a str) -> Vec<&'a str> {
    let mut lignee = Vec::new();
    let mut courant = Some(id);
    while let Some((id, place)) = courant.and_then(|id| etat.get_key_value(id)) {
        if lignee.contains(id) {
            break;
        }
        lignee.push(*id);
        courant = place.parent;
    }
    lignee
}

/// Dossier (ou note) dont le verrou protège `id` : le plus proche qui en a un.
fn protecteur<'a>(etat: &Etat<'a>, id: &'a str) -> Option<(&'a str, &'a LockInfo)> {
    (lignee(etat, id).into_iter()).find_map(|id| verrou(etat, id).map(|v| (id, v)))
}

/// Retire `partants`, sauf les dossiers où il reste quelque chose, qui sont rendus.
fn retirer<'a>(etat: &mut Etat<'a>, partants: Vec<&'a str>) -> Vec<&'a str> {
    let mut retires: BTreeSet<&str> = partants.into_iter().collect();
    let mut gardes = Vec::new();
    loop {
        let occupes: BTreeSet<&str> = (etat.iter())
            .filter(|(id, _)| !retires.contains(*id))
            .filter_map(|(_, p)| p.parent)
            .filter(|p| retires.contains(p))
            .collect();
        if occupes.is_empty() {
            break;
        }
        retires.retain(|id| !occupes.contains(id));
        gardes.extend(occupes);
    }
    etat.retain(|id, _| !retires.contains(id));
    gardes
}

/// Ce que la règle des coffres examinera : les éléments écrits ou retirés, ce qu'ils contiennent
/// (avant ou après) et ce qui les désigne.
fn concernes<'a>(avant: &Etat<'a>, apres: &Etat<'a>) -> Vec<&'a str> {
    let touche = |id: &str| match apres.get(id) {
        Some(place) => place.ecrit,
        None => avant.contains_key(id),
    };
    (apres.iter())
        .filter(|(id, place)| {
            place.porteur.is_some_and(touche)
                || (lignee(apres, id).into_iter().chain(lignee(avant, id))).any(touche)
        })
        .map(|(id, _)| *id)
        .collect()
}

impl<'a> Cotes<'a> {
    /// `lus` et `anciens` : version de l'autre côté des éléments qui n'y sont pas comme ici.
    pub fn new(
        plan: &'a Plan,
        ici: &'a [Item],
        empreintes: (&BTreeMap<String, String>, &'a BTreeMap<String, String>),
        lus: &'a BTreeMap<String, Item>,
        anciens: &'a BTreeMap<String, Item>,
        sous_dossiers_exiges: bool,
    ) -> Self {
        let ici: Cote = ici.iter().map(|i| (i.id.as_str(), i)).collect();
        let mut la_bas = Cote::new();
        let mut identiques = BTreeSet::new();
        for (id, empreinte) in empreintes.1 {
            let pareil = (ici.get(id.as_str())).filter(|_| empreintes.0.get(id) == Some(empreinte));
            if pareil.is_some() {
                identiques.insert(id.as_str());
            }
            if let Some(item) = pareil.copied().or(lus.get(id)).or(anciens.get(id)) {
                la_bas.insert(id, item);
            }
        }
        Self {
            plan,
            ici,
            la_bas,
            identiques,
            sous_dossiers_exiges,
            illisibles: BTreeSet::new(),
        }
    }

    /// Notes de l'autre côté que le verrou de leur dossier n'ouvre pas : elles n'arrivent pas ici, et
    /// n'empêchent pas de changer ce verrou là-bas, où elles étaient déjà illisibles.
    pub fn avec_illisibles(mut self, illisibles: BTreeSet<String>) -> Self {
        self.illisibles = illisibles;
        self
    }

    /// Un élément tel qu'il est d'un côté. Ce qui est identique des deux côtés est chiffré avec le
    /// verrou du PC : ses notes et ses verrous changent toujours ensemble.
    fn place(&self, item: &'a Item, vient_d_ici: bool) -> Place<'a> {
        let cote = if vient_d_ici || self.identiques.contains(item.id.as_str()) {
            &self.ici
        } else {
            &self.la_bas
        };
        let porteur = item.lock_owner_id.as_deref();
        let verrou = (porteur.and_then(|p| cote.get(p)))
            .and_then(|p| p.lock.as_ref())
            .filter(|_| vient_d_ici || !self.illisibles.contains(&item.id));
        Place {
            item,
            parent: item.parent_id.as_deref(),
            porteur,
            contenu: match item.encrypted {
                Some(_) => Contenu::Chiffre(verrou),
                None => Contenu::Clair,
            },
            ecrit: false,
        }
    }

    /// Ce verrou est-il déjà celui du dossier sur le PC ? Lui seul peut y être ouvert.
    pub fn verrou_connu(&self, dossier: &str, verrou: &LockInfo) -> bool {
        meme_verrou(self.ici.get(dossier).and_then(|i| i.lock.as_ref()), Some(verrou))
    }

    pub fn titre(&self, id: &str) -> String {
        let item = self.ici.get(id).or(self.la_bas.get(id));
        item.map(|i| i.title.clone()).unwrap_or_default()
    }

    /// Parmi `dossiers`, ceux dont le verrou rend impossible de copier `id` d'un côté à l'autre. Un
    /// sous-dossier n'a pas de contenu : protégé des deux côtés, ou sorti ici sans qu'il y reste de note
    /// chiffrée là-bas, il n'en dépend pas. Cachée, sa question retiendrait le dossier pour toujours.
    pub fn dependances<'d>(&self, id: &str, dossiers: &'d BTreeSet<String>) -> Vec<&'d str> {
        let (ici, la_bas) = (self.ici.get(id), self.la_bas.get(id));
        let porteur = |item: Option<&&Item>| item.and_then(|i| i.lock_owner_id.clone());
        let sans_contenu =
            ici.is_some_and(|i| i.est_dossier()) && la_bas.is_some() && porteur(ici) == porteur(la_bas);
        (dossiers.iter())
            .filter(|dossier| {
                if *dossier == id {
                    return (self.ici.values().chain(self.la_bas.values()))
                        .any(|i| i.id != id && i.lock_owner_id.as_deref() == Some(id));
                }
                let en_depend = |item| porteur(item).as_ref() == Some(*dossier);
                !sans_contenu && (en_depend(ici) || en_depend(la_bas)) && !self.sorti_vide(id, dossier)
            })
            .map(String::as_str)
            .collect()
    }

    /// Sous-dossier présent des deux côtés, sorti ici de `dossier`, et sans note chiffrée là-bas ?
    fn sorti_vide(&self, id: &str, dossier: &str) -> bool {
        let dedans = |cote: &Cote<'a>, id: &str, dossier: &str| {
            let mut courant = cote.get(id).and_then(|i| i.parent_id.as_deref());
            let mut pas = 0;
            while let Some(parent) = courant.filter(|p| *p != dossier && pas < cote.len()) {
                courant = cote.get(parent).and_then(|i| i.parent_id.as_deref());
                pas += 1;
            }
            courant.is_some()
        };
        [&self.ici, &self.la_bas]
            .iter()
            .all(|cote| cote.get(id).is_some_and(|i| i.est_dossier()))
            && !dedans(&self.ici, id, dossier)
            && !(self.la_bas.iter()).any(|(n, i)| i.encrypted.is_some() && dedans(&self.la_bas, n, id))
    }

    /// Sous-dossiers que protège `dossier`, de chaque côté où ils sont : ceux qu'on en sort passent.
    pub fn sous_dossiers(&self, dossier: &str) -> BTreeSet<&'a str> {
        let protege = |i: &Item| i.est_dossier() && i.lock_owner_id.as_deref() == Some(dossier);
        (self.ici.keys().chain(self.la_bas.keys()).copied())
            .filter(|id| *id != dossier)
            .filter(|id| {
                [&self.ici, &self.la_bas]
                    .iter()
                    .all(|c| c.get(id).is_none_or(|i| protege(i)))
            })
            .collect()
    }

    fn avant(&self) -> (Etat<'a>, Etat<'a>) {
        let etat = |cote: &Cote<'a>, ici| -> Etat<'a> {
            (cote.iter())
                .map(|(id, item)| (*id, self.place(item, ici)))
                .collect()
        };
        (etat(&self.ici, true), etat(&self.la_bas, false))
    }

    /// `ouvre(dossier, verrou)` : le PC a-t-il la clé de ce verrou ?
    fn apres(
        &self,
        avant: &(Etat<'a>, Etat<'a>),
        passent: &BTreeSet<&'a str>,
        ouvre: &dyn Fn(&str, &LockInfo) -> bool,
    ) -> Apres<'a> {
        let mut ecarts = Vec::new();
        let decisions = || {
            (passent.iter())
                .filter_map(|id| self.plan.decisions.get(*id).map(|d| (*id, d)))
                .map(|(id, d)| (id, d.action, d.a_la_racine))
        };

        // Sur le PC.
        let mut ici = avant.0.clone();
        let mut partants = Vec::new();
        for (id, action, a_la_racine) in decisions() {
            match action {
                Action::CopierVersLocal => {
                    let Some(item) = self.la_bas.get(id) else { continue };
                    let mut place = self.place(item, false);
                    place.ecrit = true;
                    place.parent = place.parent.filter(|_| !a_la_racine);
                    ici.insert(id, place);
                }
                Action::CopierVersDistant if a_la_racine => {
                    if let Some(place) = ici.get_mut(id) {
                        place.ecrit = true;
                        place.parent = None;
                    }
                }
                Action::SupprimerLocal => partants.push(id),
                _ => {}
            }
        }
        retirer(&mut ici, partants);
        for id in concernes(&avant.0, &ici) {
            match self.ranger(&ici, id, ouvre) {
                Ok(place) => {
                    ici.insert(id, place);
                }
                Err(ecart) => ecarts.push(ecart),
            }
        }

        // De l'autre côté : ce qui part, et ce qui y retourne parce que le PC l'a changé.
        let mut la_bas = avant.1.clone();
        let mut partants = Vec::new();
        for (id, action, _) in decisions() {
            let place = ici.get(id).copied();
            match (action, place) {
                (Action::SupprimerDistant, _) => partants.push(id),
                (Action::CopierVersDistant, Some(place)) => {
                    la_bas.insert(id, Place { ecrit: true, ..place });
                }
                (Action::CopierVersLocal, Some(place)) => {
                    let change = avant.1.get(id).is_none_or(|avant| {
                        let clair = |p: &Place| matches!(p.contenu, Contenu::Clair);
                        (avant.parent, avant.porteur) != (place.parent, place.porteur)
                            || clair(avant) != clair(&place)
                    });
                    if change {
                        la_bas.insert(id, Place { ecrit: true, ..place });
                    }
                }
                _ => {}
            }
        }
        let pas_vides = retirer(&mut la_bas, partants);
        let a_renvoyer = self.accompagner(&avant.1, &ici, &mut la_bas, passent, &mut ecarts);
        for id in concernes(&avant.1, &la_bas) {
            ecarts.extend(self.ecart_la_bas(&la_bas, id));
        }
        Apres {
            ici,
            la_bas,
            ecarts,
            pas_vides,
            a_renvoyer,
        }
    }

    /// La forme que la règle des coffres du PC donnera à `id` (`note36_core::coffres`).
    fn ranger(
        &self,
        ici: &Etat<'a>,
        id: &'a str,
        ouvre: &dyn Fn(&str, &LockInfo) -> bool,
    ) -> Result<Place<'a>, Ecart<'a>> {
        let place = ici[id];
        let ecart = |porteur, raison| Ecart {
            id,
            ici: true,
            porteur,
            designe: place.porteur,
            raison,
        };
        if place.ecrit && place.parent.is_some_and(|p| !ici.contains_key(p)) {
            return Err(ecart(place.parent, Raison::Incomplet));
        }
        let Some((protecteur, verrou)) = protecteur(ici, id) else {
            return match place.contenu {
                Contenu::Clair => Ok(Place {
                    porteur: None,
                    ..place
                }),
                Contenu::Chiffre(_) => Err(ecart(place.porteur, self.sans_dossier(ici, place.porteur))),
            };
        };
        let rangee = Place {
            porteur: Some(protecteur),
            ..place
        };
        let chiffree = Place {
            contenu: Contenu::Chiffre(Some(verrou)),
            ..rangee
        };
        let ferme = if self.verrou_connu(protecteur, verrou) {
            Raison::Ferme
        } else {
            Raison::DeuxCotes
        };
        match place.contenu {
            Contenu::Clair if place.item.est_dossier() => Ok(rangee),
            Contenu::Clair if ouvre(protecteur, verrou) => Ok(chiffree),
            Contenu::Clair => Err(ecart(Some(protecteur), ferme)),
            Contenu::Chiffre(cle) if meme_verrou(cle, Some(verrou)) => Ok(rangee),
            // Passé d'un dossier protégé à un autre : rechiffré si les deux sont ouverts.
            Contenu::Chiffre(Some(cle)) if place.porteur != Some(protecteur) => {
                let ancien = place.porteur.unwrap_or_default();
                if !ouvre(ancien, cle) && !self.verrou_connu(ancien, cle) {
                    // Ce mot de passe n'existe plus ici : ouvrir un dossier n'y changerait rien.
                    Err(ecart(Some(ancien), self.sans_dossier(ici, Some(ancien))))
                } else if !ouvre(protecteur, verrou) {
                    Err(ecart(Some(protecteur), ferme))
                } else if !ouvre(ancien, cle) {
                    Err(ecart(Some(ancien), Raison::Ferme))
                } else {
                    Ok(chiffree)
                }
            }
            Contenu::Chiffre(_) => Err(ecart(Some(protecteur), Raison::DeuxCotes)),
        }
    }

    /// Contenu chiffré sans dossier protégé au-dessus de lui : pourquoi ?
    fn sans_dossier(&self, etat: &Etat<'a>, porteur: Option<&str>) -> Raison {
        let des_deux_cotes = porteur.is_some_and(|p| self.ici.contains_key(p) && self.la_bas.contains_key(p));
        if des_deux_cotes && porteur.is_some_and(|p| etat.contains_key(p)) {
            Raison::DeuxCotes
        } else {
            Raison::Supprime
        }
    }

    /// Règle des coffres de l'autre côté, tous fermés.
    fn ecart_la_bas(&self, la_bas: &Etat<'a>, id: &'a str) -> Option<Ecart<'a>> {
        let place = la_bas[id];
        if !place.ecrit && self.illisibles.contains(id) {
            return None;
        }
        let ecart = |porteur, raison| {
            Some(Ecart {
                id,
                ici: false,
                porteur,
                designe: place.porteur,
                raison,
            })
        };
        if place.ecrit && place.parent.is_some_and(|p| !la_bas.contains_key(p)) {
            return ecart(place.parent, Raison::Incomplet);
        }
        let Some((protecteur, verrou)) = protecteur(la_bas, id) else {
            return place
                .porteur
                .and_then(|p| ecart(Some(p), self.sans_dossier(la_bas, Some(p))));
        };
        let conforme = place.porteur == Some(protecteur)
            && match place.contenu {
                Contenu::Clair => place.item.est_dossier(),
                Contenu::Chiffre(cle) => meme_verrou(cle, Some(verrou)),
            };
        if conforme {
            None
        } else {
            ecart(Some(protecteur), Raison::DeuxCotes)
        }
    }

    /// Les éléments que l'autre côté exige avec un verrou qui y change, et qui ne partaient pas :
    /// ils sont renvoyés s'ils sont ici comme là-bas (ou en arrivent), sinon le dossier attend.
    fn accompagner(
        &self,
        avant: &Etat<'a>,
        ici: &Etat<'a>,
        la_bas: &mut Etat<'a>,
        passent: &BTreeSet<&'a str>,
        ecarts: &mut Vec<Ecart<'a>>,
    ) -> BTreeSet<&'a str> {
        let mut a_renvoyer = BTreeSet::new();
        if !self.sous_dossiers_exiges {
            return a_renvoyer;
        }
        for (id, place) in avant {
            let Some(porteur) = place.porteur.filter(|p| p != id) else {
                continue;
            };
            let (ancien, nouveau) = (verrou(avant, porteur), verrou(la_bas, porteur));
            let oublie = la_bas.get(id).is_some_and(|p| !p.ecrit);
            if !oublie || ancien.is_none() || nouveau.is_none() || meme_verrou(ancien, nouveau) {
                continue;
            }
            let pareil = self.identiques.contains(id) || passent.contains(id);
            match ici.get(id).filter(|_| pareil) {
                Some(place) => {
                    la_bas.insert(
                        id,
                        Place {
                            ecrit: true,
                            ..*place
                        },
                    );
                    a_renvoyer.insert(*id);
                }
                None => ecarts.push(Ecart {
                    id,
                    ici: false,
                    porteur: Some(porteur),
                    designe: Some(porteur),
                    raison: Raison::DeuxCotes,
                }),
            }
        }
        a_renvoyer
    }
}

/// Met de côté, parmi `acceptes`, ce qui laisserait un des deux côtés incohérent (voir le module).
pub(crate) fn tenir(
    cotes: &Cotes<'_>,
    acceptes: &BTreeSet<String>,
    ouvre: &dyn Fn(&str, &LockInfo) -> bool,
) -> Tenue {
    let avant = cotes.avant();
    let mut passent: BTreeSet<&str> = (cotes.plan.decisions.iter())
        .filter(|(id, d)| d.est_d_un_seul_cote() && acceptes.contains(*id))
        .map(|(id, _)| id.as_str())
        .collect();
    // Ce qui est mis de côté : dossier protégé en cause, et raison.
    let mut raisons: BTreeMap<&str, (Option<&str>, Raison)> = BTreeMap::new();
    let mut pas_vides: BTreeSet<&str> = BTreeSet::new();
    let apres = loop {
        let apres = cotes.apres(&avant, &passent, ouvre);
        let encore = passent.len();
        for id in &apres.pas_vides {
            passent.remove(id);
            pas_vides.insert(*id);
        }
        for ecart in &apres.ecarts {
            let raison = raison_de(cotes.plan, ecart, &apres, acceptes, &raisons);
            for id in fautifs(ecart, &avant, &apres, &passent) {
                passent.remove(id);
                raisons.insert(id, raison);
            }
        }
        if passent.len() == encore {
            break apres;
        }
    };

    let mut retenus: BTreeMap<String, Retenu> = BTreeMap::new();
    for (id, (porteur, raison)) in &raisons {
        let porteur = porteur.unwrap_or(id);
        // Le dossier passe, une note que son mot de passe n'ouvre pas attend seule. Supprimé là-bas, il
        // attend avec son contenu : c'est lui que le message nomme.
        let seule = passent.contains(porteur) && cotes.illisibles.contains(*id);
        let attend = if seule { id } else { porteur };
        let retenu = (retenus.entry(attend.to_owned())).or_insert_with(|| Retenu {
            titre: cotes.titre(porteur),
            raison: *raison,
            membres: BTreeSet::from([attend.to_owned()]),
        });
        retenu.raison = retenu.raison.max(*raison);
        retenu.membres.insert((*id).to_owned());
    }
    let textes = |ids: &BTreeSet<&str>| ids.iter().map(|id| (*id).to_owned()).collect();
    Tenue {
        passent: textes(&passent),
        retenus,
        pas_vides: textes(&pas_vides),
        a_renvoyer: textes(&apres.a_renvoyer),
        ensembles: ensembles(&avant.1, &apres.la_bas),
        desaccords: (apres.ici.keys())
            .filter(|id| apres.la_bas.contains_key(*id))
            .filter(|id| !meme_verrou(verrou(&apres.ici, id), verrou(&apres.la_bas, id)))
            .map(|id| (*id).to_owned())
            .collect(),
    }
}

/// Dossier protégé et raison à retenir pour ce qu'un écart met de côté.
fn raison_de<'a>(
    plan: &Plan,
    ecart: &Ecart<'a>,
    apres: &Apres<'a>,
    acceptes: &BTreeSet<String>,
    raisons: &BTreeMap<&'a str, (Option<&'a str>, Raison)>,
) -> (Option<&'a str>, Raison) {
    // Lui-même, ou ce dont il dépend (un de ses dossiers), attend déjà : même raison.
    let etat = if ecart.ici { &apres.ici } else { &apres.la_bas };
    let deja = [Some(ecart.id), ecart.porteur, ecart.designe]
        .into_iter()
        .flatten();
    let deja = deja.chain(lignee(etat, ecart.id));
    if let Some((porteur, raison)) = deja.filter_map(|id| raisons.get(id)).next() {
        return (porteur.or(ecart.porteur), *raison);
    }
    let pas_accepte = !acceptes.contains(ecart.id)
        && plan
            .decisions
            .get(ecart.id)
            .is_some_and(|d| d.est_d_un_seul_cote());
    if pas_accepte {
        return (ecart.porteur, Raison::Incomplet);
    }
    (ecart.porteur, ecart.raison)
}

/// Les changements à mettre de côté pour qu'un écart disparaisse : celui de l'élément s'il est
/// écrit de ce côté, sinon ceux qui changent le verrou ou la place d'un dossier dont il dépend.
fn fautifs<'a>(
    ecart: &Ecart<'a>,
    avant: &(Etat<'a>, Etat<'a>),
    apres: &Apres<'a>,
    passent: &BTreeSet<&'a str>,
) -> Vec<&'a str> {
    let (avant, apres) = if ecart.ici {
        (&avant.0, &apres.ici)
    } else {
        (&avant.1, &apres.la_bas)
    };
    let ecrit = |id: &str| apres.get(id).is_some_and(|p| p.ecrit) && passent.contains(id);
    if ecrit(ecart.id) {
        return vec![ecart.id];
    }
    let mut lies = lignee(apres, ecart.id);
    lies.extend(lignee(avant, ecart.id));
    lies.extend(apres.get(ecart.id).and_then(|p| p.porteur));
    let supprime = |id: &str| !apres.contains_key(id) && passent.contains(id);
    if lies.iter().any(|id| ecrit(id)) {
        lies.retain(|id| ecrit(id));
    } else {
        lies.retain(|id| supprime(id));
    }
    let deplaces: Vec<&str> = (lies.iter().copied())
        .filter(|id| {
            let place = |etat: &Etat<'a>| etat.get(id).map(|p| p.parent);
            place(avant) != place(apres) || !meme_verrou(verrou(avant, id), verrou(apres, id))
        })
        .collect();
    if deplaces.is_empty() { lies } else { deplaces }
}

/// Ce qui doit partir ensemble : un dossier dont le verrou change de l'autre côté, tout ce qui en
/// dépend et tout ce qui y est rangé, avant ou après.
fn ensembles(avant: &Etat<'_>, apres: &Etat<'_>) -> Vec<BTreeSet<String>> {
    let changes: BTreeSet<&str> = (apres.keys().copied())
        .filter(|id| avant.contains_key(id) && !meme_verrou(verrou(avant, id), verrou(apres, id)))
        .collect();
    let mut ensembles: Vec<BTreeSet<String>> = Vec::new();
    if changes.is_empty() {
        return ensembles;
    }
    let ids: BTreeSet<&str> = avant.keys().chain(apres.keys()).copied().collect();
    for id in ids {
        if apres.get(id).is_some_and(|p| !p.ecrit) {
            continue;
        }
        // Un élément passé d'un de ces dossiers à un autre réunit leurs ensembles.
        let mut reuni: BTreeSet<String> = [avant, apres]
            .into_iter()
            .flat_map(|etat| {
                let porteur = etat.get(id).and_then(|p| p.porteur);
                lignee(etat, id).into_iter().chain(porteur)
            })
            .filter(|p| changes.contains(p))
            .map(str::to_owned)
            .collect();
        if reuni.is_empty() {
            continue;
        }
        reuni.insert(id.to_owned());
        ensembles.retain_mut(|e| {
            let separe = e.is_disjoint(&reuni);
            if !separe {
                reuni.append(e);
            }
            separe
        });
        ensembles.push(reuni);
    }
    ensembles
}
