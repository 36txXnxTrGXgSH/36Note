//! Décodage et affichage des images des notes (FR-037), en mode rapide comme en vue complète.
//!
//! - [`taille`] : place de l'image d'après `ImageRef.width`/`height`/`largeurPc`, connue
//!   **avant** le décodage (aucun sursaut quand les pixels arrivent).
//! - [`decodage`] : lecture, déchiffrement (`note36_core::images`, FR-006) et décodage par une
//!   équipe de fils, jamais sur le fil d'interface.
//! - [`Images`] : le cache de textures par (id, version), plafonné à [`BUDGET_OCTETS`] et
//!   libéré par propriétaire (un onglet) ; [`Images::afficher`] est le widget à poser dans la
//!   zone de rédaction (ligne atomique en mode rapide, bloc en vue complète).
//!
//! Afficher une image ne modifie **ni** le fichier `images/<id>.img` **ni** l'`ImageRef` : le
//! widget ne reçoit qu'une référence en lecture.

// Le widget est raccordé par les éditeurs (FR-032/033 en mode rapide, FR-057 en vue complète)
// et la libération par les onglets (FR-030) ; les tests l'exercent en entier.
#![cfg_attr(not(test), allow(dead_code, unused_imports))]

mod decodage;
mod taille;

#[cfg(test)]
mod tests;

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use egui::{
    Align2, FontId, Id, Rect, Response, Sense, Stroke, StrokeKind, TextureHandle, TextureOptions, Ui, pos2,
    vec2,
};
use note36_core::modele::ImageRef;

use crate::theme::{self, Jeton, Theme};

pub use decodage::{
    Echec, MEMOIRE_MAX_PAR_FIL, decoder, dimensions_reduites, lire_et_decoder, memoire_estimee,
};
pub use taille::{
    LARGEUR_PC_MAX, LARGEUR_PC_MIN, Zone, a_la_taille_d_origine, bascule_double_clic, largeur_max_agrandie,
    largeur_origine, taille_affichee, taille_origine,
};

use decodage::{Equipe, Resultat, Travail};

/// Plafond du cache de textures : 256 Mio de pixels RGBA.
pub const BUDGET_OCTETS: usize = 256 * 1024 * 1024;

/// Une image introuvable est recherchée de nouveau après ce délai (la synchronisation peut
/// l'avoir apportée entre-temps).
pub const RELIRE_INTROUVABLE: Duration = Duration::from_secs(5);

/// Plus petit cadre d'échec, pour que son texte reste lisible.
const CADRE_MIN: egui::Vec2 = vec2(200.0, 40.0);

/// Qui retient une image : en pratique l'identifiant d'un onglet. Quand plus personne ne la
/// retient, sa texture est rendue.
pub type Proprietaire = Id;

/// Clé du cache : une rotation augmente `version`, donc change de texture.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct CleImage {
    pub id: String,
    pub version: i32,
}

impl CleImage {
    pub fn de(reference: &ImageRef) -> Self {
        Self {
            id: reference.id.clone(),
            version: reference.version,
        }
    }
}

/// Ce que le cache sait d'une image, vu de l'extérieur.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Etat {
    /// Demandée, en cours de lecture ou de décodage.
    EnAttente,
    /// Texture prête, de ces dimensions en pixels.
    Prete([usize; 2]),
    /// Non affichable.
    Echec(Echec),
}

enum Contenu {
    EnAttente,
    Prete {
        texture: TextureHandle,
        taille: [usize; 2],
    },
    Echec {
        echec: Echec,
        depuis: Instant,
    },
}

impl Contenu {
    fn octets(&self) -> usize {
        match self {
            Contenu::Prete { taille, .. } => taille[0] * taille[1] * 4,
            _ => 0,
        }
    }

    fn etat(&self) -> Etat {
        match self {
            Contenu::EnAttente => Etat::EnAttente,
            Contenu::Prete { taille, .. } => Etat::Prete(*taille),
            Contenu::Echec { echec, .. } => Etat::Echec(*echec),
        }
    }
}

struct Entree {
    contenu: Contenu,
    proprietaires: HashSet<Proprietaire>,
    /// Dernière image d'egui (`cumulative_frame_nr`) où elle a été montrée.
    dernier_usage: u64,
}

/// Les images d'une fenêtre : cache de textures et équipe de décodage.
pub struct Images {
    dossier: PathBuf,
    entrees: HashMap<CleImage, Entree>,
    octets: usize,
    budget: usize,
    equipe: Equipe,
}

impl Images {
    /// Images du dossier des données `dossier` (`Emplacement::racine()`).
    pub fn nouvelles(dossier: PathBuf) -> Self {
        Self::avec_budget(dossier, BUDGET_OCTETS)
    }

    /// Avec un autre plafond (essais).
    pub fn avec_budget(dossier: PathBuf, budget: usize) -> Self {
        Self {
            dossier,
            entrees: HashMap::new(),
            octets: 0,
            budget,
            equipe: Equipe::default(),
        }
    }

    /// Octets de pixels actuellement tenus en textures.
    pub fn octets(&self) -> usize {
        self.octets
    }

    /// Nombre d'images connues du cache (prêtes, en attente ou en échec).
    pub fn nombre(&self) -> usize {
        self.entrees.len()
    }

    /// Fils de décodage en vie (essais).
    #[cfg(test)]
    pub fn fils_vivants(&self) -> usize {
        self.equipe.vivants()
    }

    /// État d'une image dans le cache ; `None` si elle n'y est pas.
    pub fn etat(&self, reference: &ImageRef) -> Option<Etat> {
        self.entrees
            .get(&CleImage::de(reference))
            .map(|e| e.contenu.etat())
    }

    /// Relève les décodages terminés et en fait des textures (fil d'interface, sans attente).
    pub fn relever(&mut self, ctx: &egui::Context) {
        let image_nr = ctx.cumulative_frame_nr();
        for Resultat { cle, issue } in self.equipe.relever() {
            // Libérée entre-temps (onglet fermé) : le résultat est jeté.
            let Some(entree) = self.entrees.get_mut(&cle) else {
                continue;
            };
            if !matches!(entree.contenu, Contenu::EnAttente) {
                continue;
            }
            entree.contenu = match issue {
                Ok(image) => {
                    let taille = image.size;
                    let options = TextureOptions::LINEAR.with_mipmap_mode(Some(egui::TextureFilter::Linear));
                    let texture =
                        ctx.load_texture(format!("image-{}-{}", cle.id, cle.version), image, options);
                    Contenu::Prete { texture, taille }
                }
                Err(echec) => Contenu::Echec {
                    echec,
                    depuis: Instant::now(),
                },
            };
            // Elle vient d'être demandée : elle va être montrée.
            entree.dernier_usage = image_nr;
            self.octets += entree.contenu.octets();
        }
        self.tenir_le_budget(image_nr);
    }

    /// Retient l'image pour `proprietaire` et la fait décoder si besoin. Rend son état.
    pub fn demander(
        &mut self,
        ctx: &egui::Context,
        reference: &ImageRef,
        proprietaire: Proprietaire,
    ) -> Etat {
        let cle = CleImage::de(reference);
        let image_nr = ctx.cumulative_frame_nr();
        // Une autre version de la même image (avant une rotation) n'a plus d'usage — sauf si
        // elle est encore montrée (image en cours ou précédente) : deux blocs peuvent citer le
        // même fichier à deux versions (le document des vecteurs Android le fait). Les retirer
        // l'un l'autre à chaque image faisait redécoder sans fin et ne montrait que le cadre
        // d'attente (FR-118, « rectangle sombre » de la capture de FR-055).
        let anciennes: Vec<CleImage> = self
            .entrees
            .iter()
            .filter(|(c, e)| c.id == cle.id && c.version != cle.version && e.dernier_usage + 1 < image_nr)
            .map(|(c, _)| c.clone())
            .collect();
        for ancienne in anciennes {
            self.retirer(&ancienne);
        }
        let relire = match self.entrees.get(&cle).map(|e| &e.contenu) {
            None => true,
            Some(Contenu::Echec {
                echec: Echec::Introuvable,
                depuis,
            }) => depuis.elapsed() >= RELIRE_INTROUVABLE,
            Some(_) => false,
        };
        let entree = self.entrees.entry(cle.clone()).or_insert_with(|| Entree {
            contenu: Contenu::EnAttente,
            proprietaires: HashSet::new(),
            dernier_usage: image_nr,
        });
        entree.proprietaires.insert(proprietaire);
        entree.dernier_usage = image_nr;
        if relire {
            entree.contenu = Contenu::EnAttente;
            self.equipe.confier(Travail {
                cle,
                dossier: self.dossier.clone(),
                reference: reference.clone(),
                cote_max: ctx.input(|i| i.max_texture_side),
                reveil: ctx.clone(),
            });
        }
        entree.contenu.etat()
    }

    /// Le propriétaire (un onglet) ne montre plus rien : ses images que personne d'autre ne
    /// retient quittent le cache, textures rendues.
    pub fn liberer(&mut self, proprietaire: Proprietaire) {
        let orphelines: Vec<CleImage> = self
            .entrees
            .iter_mut()
            .filter_map(|(cle, entree)| {
                entree.proprietaires.remove(&proprietaire);
                entree.proprietaires.is_empty().then(|| cle.clone())
            })
            .collect();
        for cle in orphelines {
            self.retirer(&cle);
        }
    }

    fn retirer(&mut self, cle: &CleImage) {
        if let Some(entree) = self.entrees.remove(cle) {
            self.octets -= entree.contenu.octets();
        }
    }

    /// Rend les textures les moins récemment montrées jusqu'à repasser sous le plafond ; une
    /// image montrée pendant l'image d'egui en cours ou la précédente n'est jamais rendue (elle
    /// clignoterait : le relevé a lieu avant que les images de la passe soient redemandées).
    fn tenir_le_budget(&mut self, image_nr: u64) {
        while self.octets > self.budget {
            let plus_ancienne = self
                .entrees
                .iter()
                .filter(|(_, e)| e.contenu.octets() > 0 && e.dernier_usage + 1 < image_nr)
                .min_by_key(|(_, e)| e.dernier_usage)
                .map(|(cle, _)| cle.clone());
            match plus_ancienne {
                Some(cle) => self.retirer(&cle),
                None => break,
            }
        }
    }

    /// Le widget : réserve la place de l'image (d'après l'`ImageRef`, avant tout décodage), la
    /// fait décoder si elle est visible, puis la peint — ou un cadre tant qu'elle n'est pas
    /// prête, ou un cadre d'échec (« Image introuvable », « Image non affichable (format) »).
    pub fn afficher(
        &mut self,
        ui: &mut Ui,
        reference: &ImageRef,
        zone: &Zone,
        proprietaire: Proprietaire,
        theme: &Theme,
    ) -> Response {
        self.relever(ui.ctx());
        let connu = self.etat(reference);
        let origine = match connu {
            // Référence sans dimensions (fichier ancien) : celles du décodage.
            Some(Etat::Prete([l, h])) if reference.width <= 0 || reference.height <= 0 => {
                vec2(l as f32, h as f32)
            }
            _ => vec2(reference.width as f32, reference.height as f32),
        };
        let mut taille = taille_affichee(reference.largeur_pc, origine, zone);
        if let Some(Etat::Echec(_)) = connu {
            taille = taille.max(CADRE_MIN.min(vec2(zone.largeur.max(1.0), CADRE_MIN.y)));
        }
        let (rect, reponse) = ui.allocate_exact_size(taille, Sense::click());
        self.peindre_a(ui, reference, rect, Rect::EVERYTHING, proprietaire, theme);
        reponse
    }

    /// Peint l'image `reference` dans `rect` (une image de cellule de tableau, FR-141) : la fait
    /// décoder si `rect` est visible, sinon la garde seulement retenue ; un cadre tant qu'elle
    /// n'est pas prête, un cadre d'échec sinon. Rien n'est réservé dans `ui`. La peinture est
    /// coupée à `coupe` (le cadre d'un tableau large qui défile).
    pub fn peindre_a(
        &mut self,
        ui: &Ui,
        reference: &ImageRef,
        rect: Rect,
        coupe: Rect,
        proprietaire: Proprietaire,
        theme: &Theme,
    ) {
        self.relever(ui.ctx());
        if !ui.is_rect_visible(rect) || !coupe.intersects(rect) {
            // Hors de l'écran : ni décodage ni peinture, mais l'image reste retenue.
            if let Some(entree) = self.entrees.get_mut(&CleImage::de(reference)) {
                entree.proprietaires.insert(proprietaire);
            }
            return;
        }
        let etat = self.demander(ui.ctx(), reference, proprietaire);
        let peintre = ui.painter_at(rect.intersect(coupe));
        match (etat, self.entrees.get(&CleImage::de(reference))) {
            (
                Etat::Prete(_),
                Some(Entree {
                    contenu: Contenu::Prete { texture, .. },
                    ..
                }),
            ) => {
                let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                peintre.image(texture.id(), rect, uv, theme::TEINTE_NEUTRE);
            }
            (Etat::Echec(echec), _) => {
                cadre(&peintre, rect, theme);
                peintre.text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    echec.libelle(),
                    FontId::proportional(13.0),
                    theme[Jeton::TexteSecondaire],
                );
            }
            _ => cadre(&peintre, rect, theme),
        }
    }
}

/// Cadre d'attente ou d'échec : fond de panneau, bordure d'un point.
fn cadre(peintre: &egui::Painter, rect: Rect, theme: &Theme) {
    peintre.rect_filled(rect, 2.0, theme[Jeton::FondPanneau]);
    peintre.rect_stroke(
        rect.shrink(0.5),
        2.0,
        Stroke::new(1.0_f32, theme[Jeton::Bordure]),
        StrokeKind::Inside,
    );
}
