//! « Nouveautés » : ce qui a changé, version par version (FR-023), et la fenêtre qui le montre.
//!
//! ## ⚠️ À tenir à jour à CHAQUE version (agent Package)
//! Ajouter **en tête** de [`NOUVEAUTES`] l'entrée de la version en même temps que l'on change
//! `version` dans `[workspace.package]` du `Cargo.toml` racine. Un test échoue si la version en
//! cours de construction n'a pas son entrée, ou si les versions ne sont pas strictement
//! décroissantes.
//!
//! ## Ce qu'on écrit ici
//! Ce que l'utilisateur constate, pas ce que le code fait : une ligne par changement, au présent,
//! sans jargon (même règle que `data/Changelog.kt` d'Android).
//!
//! ## Quand la fenêtre s'ouvre
//! Comme sur Android (`NouveautesDialog.kt`) : une fois par version, **jamais à la première
//! installation** (rien à annoncer ; la version courante est seulement notée comme vue), et à
//! la demande depuis un menu ([`EcranNouveautes::tout_afficher`], raccordé en FR-035 et
//! FR-053). La dernière version vue est `versionNouveautesVue` dans `config.json`.

use std::cmp::Ordering;

use egui::{Align2, Color32, CornerRadius, Frame, Margin, RichText, ScrollArea, Vec2};
use note36_core::donnees_pc::Config;
use note36_core::magasin::{ErreurMagasin, Magasin};

use crate::theme::Theme;

/// Nature d'une ligne : elle décide de la pastille affichée.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Genre {
    Nouveau,
    Ameliore,
    Corrige,
}

impl Genre {
    /// Mot de la pastille (la couleur seule ne dirait rien à qui distingue mal les couleurs).
    pub fn libelle(self) -> &'static str {
        match self {
            Genre::Nouveau => "Nouveau",
            Genre::Ameliore => "Amélioré",
            Genre::Corrige => "Corrigé",
        }
    }

    fn teinte(self, theme: &Theme) -> Color32 {
        match self {
            Genre::Nouveau => theme.accent,
            Genre::Ameliore => theme.lien,
            Genre::Corrige => theme.erreur,
        }
    }
}

/// Une ligne de nouveautés.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ligne {
    pub genre: Genre,
    pub texte: &'static str,
}

/// Ce qui a changé dans une version.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entree {
    /// Version semver (`x.y.z`), celle de `[workspace.package]`.
    pub version: &'static str,
    /// Date de publication, en toutes lettres.
    pub date: &'static str,
    pub lignes: &'static [Ligne],
}

/// Toutes les versions, **la plus récente en tête** (ordre d'affichage).
pub const NOUVEAUTES: &[Entree] = &[
    Entree {
        version: "0.1.8",
        date: "31 décembre 2026",
        lignes: &[
            Ligne {
                genre: Genre::Nouveau,
                texte: "Synchronisation : une note créée sur le téléphone et sur le PC avec le \
                        même nom n’est plus copiée en double. Choisissez : garder l’une, \
                        l’autre, les deux, ou les fusionner passage par passage, avec le \
                        résultat sous les yeux.",
            },
            Ligne {
                genre: Genre::Nouveau,
                texte: "Synchronisation : les notes déjà en double sur le PC se trient dans la \
                        même fenêtre. Une version écartée reste dans la corbeille du PC.",
            },
            Ligne {
                genre: Genre::Corrige,
                texte: "Synchronisation : quand le téléphone a coupé puis rouvert son accès PC, \
                        le bouton « Saisir le code… » s’affiche. \
                        Plus besoin de retirer la source.",
            },
            Ligne {
                genre: Genre::Corrige,
                texte: "Une note protégée n’est plus lisible ailleurs : ni dans la copie de \
                        secours, ni dans le journal de l’IA, ni dans l’historique \
                        d’annulation.",
            },
            Ligne {
                genre: Genre::Corrige,
                texte: "Mot de passe changé sur un autre appareil : le dossier se referme, \
                        puis s’ouvre avec le nouveau mot de passe, sans rien rendre \
                        illisible.",
            },
            Ligne {
                genre: Genre::Corrige,
                texte: "Notes impossibles à lire ou à enregistrer : 36Note vous prévient et \
                        garde le texte tapé.",
            },
            Ligne {
                genre: Genre::Corrige,
                texte: "Import d’une sauvegarde : les notes de même titre reviennent toutes, \
                        et la version la plus récemment modifiée est gardée. Les grandes \
                        sauvegardes se relisent.",
            },
            Ligne {
                genre: Genre::Corrige,
                texte: "Synchronisation par un dossier partagé : la version mise de côté par \
                        votre cloud est reprise au lieu de disparaître, et deux PC ne se \
                        bloquent plus.",
            },
            Ligne {
                genre: Genre::Corrige,
                texte: "Synchronisation d’un dossier protégé dont le mot de passe vient de changer : \
                        une note qui ne s’ouvre plus attend seule, avec la marche à suivre, sans \
                        arrêter le reste.",
            },
            Ligne {
                genre: Genre::Corrige,
                texte: "Synchronisation coupée en route, note avec beaucoup de photos, dossiers \
                        déplacés l’un dans l’autre : elle reprend toute seule, et une photo \
                        manquante d’un côté revient de l’autre.",
            },
            Ligne {
                genre: Genre::Ameliore,
                texte: "Synchronisation avec le téléphone : ce qui n’a pas pu passer est \
                        montré. Mettez aussi à jour 36Note sur le téléphone (1.28).",
            },
            Ligne {
                genre: Genre::Corrige,
                texte: "Tableaux : tout ce que vous tapez va dans la case ouverte, les \
                        retours à la ligne restent, et un tableau coupé se recolle tel quel.",
            },
            Ligne {
                genre: Genre::Corrige,
                texte: "Images : une seule copie au collage, et la page ne se ferme plus \
                        avant qu’elles soient enregistrées.",
            },
            Ligne {
                genre: Genre::Ameliore,
                texte: "Grands collages, tris et longues notes : la fenêtre ne reste plus \
                        figée.",
            },
            Ligne {
                genre: Genre::Corrige,
                texte: "Note temporaire sortie de la corbeille : elle revient pour de bon.",
            },
            Ligne {
                genre: Genre::Ameliore,
                texte: "Installation : fermer la fenêtre pendant le travail ne le coupe plus, \
                        et la mise à jour garde l’ancienne version jusqu’à ce que la nouvelle \
                        soit en place.",
            },
        ],
    },
    Entree {
        version: "0.1.7",
        date: "22 décembre 2026",
        lignes: &[
            Ligne {
                genre: Genre::Nouveau,
                texte: "Vue complète : clic droit sur un dossier, une section ou un groupe de \
                        pages, « Déplacer vers » : une section devient un dossier de la \
                        colonne de gauche, un dossier devient la section d’un autre, ou un groupe \
                        de pages dans une section. Tout son contenu suit.",
            },
            Ligne {
                genre: Genre::Nouveau,
                texte: "Vue complète : « Nouveau groupe de pages » dans le clic droit \
                        d’une section ou d’un groupe. Les groupes se replient dans la colonne des \
                        pages et peuvent contenir d’autres groupes, sans limite de niveaux.",
            },
            Ligne {
                genre: Genre::Nouveau,
                texte: "Les groupes de pages ont leur clic droit : renommer, couleur, \
                        déplacer, protéger, supprimer.",
            },
        ],
    },
    Entree {
        version: "0.1.6",
        date: "22 décembre 2026",
        lignes: &[
            Ligne {
                genre: Genre::Nouveau,
                texte: "Tableaux : Entrée dans la dernière colonne ajoute une ligne juste \
                        dessous et place le curseur dans sa première cellule.",
            },
            Ligne {
                genre: Genre::Nouveau,
                texte: "Tableaux : un curseur se pose à droite du tableau (clic à sa droite, \
                        ou la flèche droite au bout de la dernière cellule) ; Entrée y ouvre une ligne sous \
                        le tableau.",
            },
            Ligne {
                genre: Genre::Nouveau,
                texte: "Tableaux : des lignes entières choisies se suppriment avec Retour \
                        arrière (des colonnes entières aussi) ; Suppr efface seulement le \
                        texte des cellules choisies.",
            },
            Ligne {
                genre: Genre::Corrige,
                texte: "On peut toujours écrire sous un tableau, même placé en fin de note.",
            },
            Ligne {
                genre: Genre::Corrige,
                texte: "Notes rapides : une sélection de mots et de tableaux s’efface d’un coup \
                        (Retour arrière ou Suppr) ; Ctrl+Z rend le texte et les tableaux.",
            },
            Ligne {
                genre: Genre::Ameliore,
                texte: "Vue complète : effacer une sélection qui prend des tableaux ou des images \
                        ne demande plus de confirmation ; Ctrl+Z rattrape tout en une fois.",
            },
        ],
    },
    Entree {
        version: "0.1.5",
        date: "22 décembre 2026",
        lignes: &[
            Ligne {
                genre: Genre::Nouveau,
                texte: "Une image se colle dans une cellule de tableau (Ctrl+V, « Coller » ou \
                        glisser-déposer), en note rapide comme dans la vue complète. Une cellule \
                        peut garder son texte et plusieurs images ; les poignées les agrandissent \
                        et la colonne s’élargit. Même format que 36Note Android 1.27.",
            },
            Ligne {
                genre: Genre::Nouveau,
                texte: "Notes rapides : le bouton « Tableau » ouvre la même grille que la vue \
                        complète. Survolez pour choisir « Tableau de L × C », cliquez pour \
                        l’insérer ; case « Ligne d’en-tête ». La grille se règle aussi au clavier \
                        (flèches, Entrée, Échap).",
            },
            Ligne {
                genre: Genre::Nouveau,
                texte: "Notes rapides : souligné (Ctrl+U), couleur du texte, surlignage et \
                        « Effacer la mise en forme » dans la barre ; « Effacer la mise en forme » \
                        aussi dans le clic droit.",
            },
            Ligne {
                genre: Genre::Nouveau,
                texte: "Clic droit sur une image : couper, copier, supprimer, enregistrer sous…, \
                        taille (d’origine, ajuster à la largeur, 50 %, 200 %), faire pivoter, \
                        aligner, monter ou descendre d’une ligne, remplacer l’image. Le bas du \
                        menu donne ses dimensions, son format et son poids. Maj+F10 l’ouvre au \
                        clavier quand l’image est choisie.",
            },
            Ligne {
                genre: Genre::Ameliore,
                texte: "Les liens s’affichent dans leur couleur, sans soulignement ; ils se \
                        soulignent seulement au passage de la souris (ou si vous les avez \
                        soulignés vous-même).",
            },
            Ligne {
                genre: Genre::Corrige,
                texte: "Notes rapides : les poignées d’une image la réduisent ou l’agrandissent de \
                        nouveau ; un double-clic la remet à sa taille d’origine.",
            },
            Ligne {
                genre: Genre::Corrige,
                texte: "Le texte est centré en hauteur dans sa ligne, au milieu de la bande de \
                        sélection ; les numéros de ligne restent alignés sur le texte.",
            },
        ],
    },
    Entree {
        version: "0.1.4",
        date: "21 décembre 2026",
        lignes: &[
            Ligne {
                genre: Genre::Nouveau,
                texte: "Menu « Styles », dans le ruban et dans la barre des notes rapides : code en \
                        ligne, machine à écrire, surligneur, petit, majuscules, chapeau et bloc de \
                        code. Un second appui retire le style ; « Effacer les styles » (Ctrl+Espace) \
                        les retire tous.",
            },
            Ligne {
                genre: Genre::Nouveau,
                texte: "Clic droit dans une note (notes rapides et vue complète) : Annuler, Couper, \
                        Copier, Coller, Coller sans mise en forme, et les sous-menus Casse, Lignes \
                        (dupliquer, monter, descendre, trier, retirer les doublons) et Insérer \
                        (date, case à cocher, séparation). Maj+F10 l’ouvre au clavier.",
            },
            Ligne {
                genre: Genre::Corrige,
                texte: "Notes rapides : une image se colle (Ctrl+V) ou se dépose dans la note ; \
                        elle se sélectionne d’un clic, se copie et s’efface.",
            },
            Ligne {
                genre: Genre::Corrige,
                texte: "Une image collée garde sa taille d’origine : une capture d’écran se revoit \
                        à la même taille qu’à l’écran, même plus large que la page. Les poignées \
                        l’agrandissent jusqu’à quatre fois ; un double-clic ou « Taille \
                        d’origine » la remet comme avant.",
            },
        ],
    },
    Entree {
        version: "0.1.3",
        date: "21 décembre 2026",
        lignes: &[Ligne {
            genre: Genre::Nouveau,
            texte: "Les caractères japonais, chinois, coréens, grecs et russes, les symboles et les \
                    émojis (en noir et blanc) s’affichent : 36Note emprunte à la demande les \
                    polices de Windows, sans rien copier. L’arabe et l’hébreu restent sans \
                    liaison des lettres ni sens de droite à gauche.",
        }],
    },
    Entree {
        version: "0.1.2",
        date: "20 décembre 2026",
        lignes: &[
            Ligne {
                genre: Genre::Nouveau,
                texte: "27 thèmes rangés par catégorie (Classiques, Sombres, Clairs, Pastels, Néons, \
                        Nature, Contraste élevé, Noir pur), choisis sur une grille d’aperçus dans \
                        « Thème et couleurs » (Ctrl+Maj+K), pour chaque vue.",
            },
            Ligne {
                genre: Genre::Nouveau,
                texte: "Les nouveaux thèmes prennent la teinte de votre choix : elle s’essaie en \
                        direct et n’est enregistrée qu’à « Valider la teinte ». Les quatre thèmes \
                        d’origine et vos couleurs personnalisées ne changent pas.",
            },
            Ligne {
                genre: Genre::Ameliore,
                texte: "Un onglet que l’on glisse flotte sous la souris et les autres s’écartent \
                        pour lui faire place (notes rapides et sections de la vue complète) ; \
                        Échap le remet à sa place.",
            },
            Ligne {
                genre: Genre::Ameliore,
                texte: "Notes rapides : le bouton « + » est juste après le dernier onglet.",
            },
        ],
    },
    Entree {
        version: "0.1.1",
        date: "20 décembre 2026",
        lignes: &[
            Ligne {
                genre: Genre::Nouveau,
                texte: "Installation par un seul fichier, 36Note-Setup-0.1.1.exe : il pose 36Note, \
                        ses raccourcis et son entrée dans « Applications installées », d’où il se \
                        désinstalle. Une installation faite avec l’archive de la version 0.1.0 est \
                        mise à jour par-dessus.",
            },
            Ligne {
                genre: Genre::Nouveau,
                texte: "Version portable en un seul fichier, 36Note-Portable-0.1.1.exe : les notes \
                        vivent à côté du programme, dans 36Note-donnees ; le code du téléphone et la \
                        phrase du dossier partagé sont à retaper à chaque lancement.",
            },
            Ligne {
                genre: Genre::Ameliore,
                texte: "Accueil des notes rapides : la liste des notes est centrée sous le titre.",
            },
            Ligne {
                genre: Genre::Corrige,
                texte: "Une source de synchro dont le code du téléphone ou la phrase du dossier \
                        manque n’est plus en erreur : « Saisir le code… » ou « Saisir la phrase… » \
                        les redemande, sans retirer la source.",
            },
        ],
    },
    Entree {
        version: "0.1.0",
        date: "19 décembre 2026",
        lignes: &[
            Ligne {
                genre: Genre::Nouveau,
                texte: "Première version de 36Note pour Windows, compagnon de 36Note sur le téléphone : \
                    deux raccourcis, « 36Note » pour la vue complète et « 36Note Rapide » pour les \
                    notes rapides.",
            },
            Ligne {
                genre: Genre::Nouveau,
                texte: "Les deux icônes de la barre de titre font passer d’une vue à l’autre ; chacune \
                    retrouve sa taille et sa place.",
            },
            Ligne {
                genre: Genre::Nouveau,
                texte: "Chaque vue a son thème de couleurs : Sombre, Clair, Nuit bleue ou Sépia.",
            },
            Ligne {
                genre: Genre::Nouveau,
                texte: "Synchronisation avec le téléphone (36Note Android 1.26) ou par un dossier \
                    chiffré ; chaque source porte le nom qu’on lui donne, renommable.",
            },
            Ligne {
                genre: Genre::Nouveau,
                texte: "Zoom du texte par crans réguliers, de 50 à 300 %, avec une barre de zoom en \
                    bas de la fenêtre.",
            },
            Ligne {
                genre: Genre::Nouveau,
                texte: "Dans la vue complète, les images s’agrandissent ou rétrécissent aux poignées \
                    et se déplacent à la souris.",
            },
            Ligne {
                genre: Genre::Nouveau,
                texte: "Fichier > « Dossier des notes… » : vos notes peuvent vivre dans le dossier de \
                    votre choix.",
            },
        ],
    },
];

/// Version de l'application en cours.
pub const VERSION_COURANTE: &str = env!("CARGO_PKG_VERSION");

/// Version semver réduite à ses trois nombres (`1.2.3`) ; un suffixe (`-beta`, `+build`) est
/// refusé : les versions publiées n'en ont pas.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(pub u64, pub u64, pub u64);

impl Version {
    /// Lit `x.y.z` ; `None` sinon.
    pub fn lire(texte: &str) -> Option<Version> {
        let mut parties = texte.trim().split('.');
        let mut nombre = || -> Option<u64> {
            let p = parties.next()?;
            if p.is_empty() || !p.bytes().all(|o| o.is_ascii_digit()) || (p.len() > 1 && p.starts_with('0')) {
                return None;
            }
            p.parse().ok()
        };
        let v = Version(nombre()?, nombre()?, nombre()?);
        parties.next().is_none().then_some(v)
    }
}

/// Ce qu'il faut faire au lancement d'après la dernière version vue.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AuLancement {
    /// Rien à montrer, rien à noter.
    Rien,
    /// Première installation : noter la version courante comme vue, sans rien montrer.
    NoterSansMontrer,
    /// Montrer ces entrées (non vues, la plus récente en tête).
    Montrer(Vec<Entree>),
}

/// Décision au lancement : `vue` est `config.versionNouveautesVue`, `courante` la version de
/// l'application, `entrees` la liste [`NOUVEAUTES`].
pub fn au_lancement(vue: Option<&str>, courante: &str, entrees: &[Entree]) -> AuLancement {
    let Some(courante_v) = Version::lire(courante) else {
        return AuLancement::Rien;
    };
    let Some(vue) = vue else {
        return AuLancement::NoterSansMontrer;
    };
    // Une valeur illisible (écrite à la main ?) : on montre la version courante seulement.
    let vue_v = Version::lire(vue);
    if vue_v.is_some_and(|v| v >= courante_v) {
        return AuLancement::Rien;
    }
    let a_montrer: Vec<Entree> = entrees
        .iter()
        .filter(|e| {
            Version::lire(e.version).is_some_and(|v| {
                v <= courante_v
                    && match vue_v {
                        Some(vue_v) => v.cmp(&vue_v) == Ordering::Greater,
                        None => v == courante_v,
                    }
            })
        })
        .copied()
        .collect();
    if a_montrer.is_empty() {
        // Version sans entrée (ne devrait pas arriver, un test l'interdit) : on la note vue.
        AuLancement::NoterSansMontrer
    } else {
        AuLancement::Montrer(a_montrer)
    }
}

/// Fenêtre à ouvrir au lancement d'après `config.json` ; à la première installation, la version
/// courante y est notée comme vue. Sans magasin : rien.
pub fn au_demarrage(magasin: Option<&Magasin>) -> EcranNouveautes {
    let Some(magasin) = magasin else {
        return EcranNouveautes::default();
    };
    let vue = match magasin.lire_fichier::<Config>() {
        Ok(lu) => lu.valeur.version_nouveautes_vue,
        Err(erreur) => {
            eprintln!("36note : nouveautés : {erreur}");
            return EcranNouveautes::default();
        }
    };
    match au_lancement(vue.as_deref(), VERSION_COURANTE, NOUVEAUTES) {
        AuLancement::Rien => EcranNouveautes::default(),
        AuLancement::NoterSansMontrer => {
            if let Err(erreur) = noter_vue(magasin) {
                eprintln!("36note : nouveautés : {erreur}");
            }
            EcranNouveautes::default()
        }
        AuLancement::Montrer(entrees) => EcranNouveautes::avec(entrees),
    }
}

/// Note la version courante comme vue (`versionNouveautesVue` de `config.json`), dans une
/// transaction du magasin : les autres réglages sont gardés.
pub fn noter_vue(magasin: &Magasin) -> Result<(), ErreurMagasin> {
    magasin
        .modifier_fichier(|config: &mut Config| {
            config.version_nouveautes_vue = Some(VERSION_COURANTE.to_owned());
            Ok::<_, ErreurMagasin>(())
        })
        .map(|_| ())
}

/// Fenêtre « Nouveautés de 36Note <version> ».
#[derive(Clone, Debug, Default)]
pub struct EcranNouveautes {
    entrees: Vec<Entree>,
    /// Zone du bouton Fermer à la dernière image (sert aux tests de clic).
    rect_fermer: Option<egui::Rect>,
}

impl EcranNouveautes {
    /// Fenêtre ouverte sur ces entrées.
    pub fn avec(entrees: Vec<Entree>) -> Self {
        EcranNouveautes {
            entrees,
            rect_fermer: None,
        }
    }

    /// Ouvre la fenêtre sur toutes les versions (menu « Nouveautés », FR-035 et FR-053).
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn tout_afficher(&mut self) {
        self.entrees = NOUVEAUTES.to_vec();
    }

    /// Vrai si la fenêtre est ouverte.
    pub fn ouverte(&self) -> bool {
        !self.entrees.is_empty()
    }

    /// Titre de la fenêtre.
    pub fn titre(&self) -> String {
        format!("Nouveautés de 36Note {VERSION_COURANTE}")
    }

    /// Dessine la fenêtre si elle est ouverte. Rend vrai à l'image où l'utilisateur la ferme
    /// (bouton « Fermer », croix ou Échap) : l'appelant note alors la version comme vue.
    pub fn afficher(&mut self, ctx: &egui::Context, theme: &Theme) -> bool {
        if !self.ouverte() {
            return false;
        }
        let mut ouverte = true;
        let mut fermer = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        let plusieurs = self.entrees.len() > 1;
        let fenetre = egui::Window::new(self.titre())
            .id(egui::Id::new("nouveautes"))
            .open(&mut ouverte)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .default_width(460.0)
            .frame(
                Frame::window(&ctx.style())
                    .fill(theme.fond_panneau)
                    .stroke(egui::Stroke::new(1.0_f32, theme.bordure)),
            );
        let entrees = &self.entrees;
        let mut rect_fermer = None;
        fenetre.show(ctx, |ui| {
            ui.set_max_width(460.0);
            ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
                for (i, entree) in entrees.iter().enumerate() {
                    if i > 0 {
                        ui.add_space(14.0);
                    }
                    // L'en-tête de version n'est utile que s'il y en a plusieurs : sur une seule,
                    // le titre le dit déjà.
                    if plusieurs {
                        ui.label(
                            RichText::new(format!("Version {} · {}", entree.version, entree.date))
                                .strong()
                                .color(theme.accent),
                        );
                        ui.add_space(4.0);
                    }
                    for ligne in entree.lignes {
                        ui.horizontal_top(|ui| {
                            pastille(ui, ligne.genre, theme);
                            ui.add(egui::Label::new(RichText::new(ligne.texte).color(theme.texte)).wrap());
                        });
                        ui.add_space(6.0);
                    }
                }
            });
            ui.add_space(8.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let bouton = ui.button("Fermer");
                rect_fermer = Some(bouton.rect);
                if bouton.clicked() {
                    fermer = true;
                }
            });
        });
        self.rect_fermer = rect_fermer;
        if fermer || !ouverte {
            self.entrees.clear();
            return true;
        }
        false
    }
}

fn pastille(ui: &mut egui::Ui, genre: Genre, theme: &Theme) {
    let teinte = genre.teinte(theme);
    Frame::NONE
        .fill(teinte.gamma_multiply(0.16))
        .corner_radius(CornerRadius::same(5))
        .inner_margin(Margin::symmetric(6, 1))
        .show(ui, |ui| {
            ui.label(RichText::new(genre.libelle()).size(11.0).strong().color(teinte));
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mode::Mode;
    use crate::theme::Prereglage;

    const ESSAI: &[Entree] = &[
        Entree {
            version: "1.10.0",
            date: "un jour",
            lignes: &[],
        },
        Entree {
            version: "1.2.0",
            date: "avant",
            lignes: &[],
        },
        Entree {
            version: "0.9.3",
            date: "bien avant",
            lignes: &[],
        },
    ];

    fn versions(a: AuLancement) -> Vec<&'static str> {
        match a {
            AuLancement::Montrer(e) => e.iter().map(|e| e.version).collect(),
            autre => panic!("attendu Montrer, reçu {autre:?}"),
        }
    }

    #[test]
    fn versions_strictement_decroissantes_et_tete_courante() {
        assert!(!NOUVEAUTES.is_empty());
        assert_eq!(
            NOUVEAUTES[0].version, VERSION_COURANTE,
            "ajouter l'entrée de la version en tête"
        );
        let lues: Vec<Version> = NOUVEAUTES
            .iter()
            .map(|e| Version::lire(e.version).unwrap_or_else(|| panic!("version illisible : {}", e.version)))
            .collect();
        for paire in lues.windows(2) {
            assert!(
                paire[0] > paire[1],
                "{:?} doit être plus récente que {:?}",
                paire[0],
                paire[1]
            );
        }
        for e in NOUVEAUTES {
            assert!(!e.date.is_empty() && !e.lignes.is_empty(), "{}", e.version);
            assert!(e.lignes.iter().all(|l| !l.texte.trim().is_empty()));
        }
    }

    #[test]
    fn lecture_semver() {
        assert_eq!(Version::lire("0.1.0"), Some(Version(0, 1, 0)));
        assert_eq!(Version::lire("1.10.2"), Some(Version(1, 10, 2)));
        assert!(Version::lire("1.10.0") > Version::lire("1.9.9"));
        for mauvais in [
            "",
            "1",
            "1.2",
            "1.2.3.4",
            "1.2.x",
            "01.2.3",
            "1.2.3-beta",
            "v1.2.3",
        ] {
            assert_eq!(Version::lire(mauvais), None, "{mauvais}");
        }
    }

    #[test]
    fn premiere_installation_ne_montre_rien() {
        assert_eq!(au_lancement(None, "1.10.0", ESSAI), AuLancement::NoterSansMontrer);
    }

    #[test]
    fn version_deja_vue() {
        assert_eq!(au_lancement(Some("1.10.0"), "1.10.0", ESSAI), AuLancement::Rien);
        // Retour à une version plus ancienne : rien non plus.
        assert_eq!(au_lancement(Some("2.0.0"), "1.10.0", ESSAI), AuLancement::Rien);
    }

    #[test]
    fn entrees_non_vues_seulement() {
        assert_eq!(versions(au_lancement(Some("1.2.0"), "1.10.0", ESSAI)), ["1.10.0"]);
        assert_eq!(
            versions(au_lancement(Some("0.1.0"), "1.10.0", ESSAI)),
            ["1.10.0", "1.2.0", "0.9.3"]
        );
        // Pas d'entrée plus récente que l'application elle-même.
        assert_eq!(versions(au_lancement(Some("0.9.3"), "1.2.0", ESSAI)), ["1.2.0"]);
        // Valeur illisible : la version courante seulement.
        assert_eq!(
            versions(au_lancement(Some("n'importe quoi"), "1.10.0", ESSAI)),
            ["1.10.0"]
        );
    }

    #[test]
    fn la_vraie_liste_au_lancement() {
        assert_eq!(
            au_lancement(None, VERSION_COURANTE, NOUVEAUTES),
            AuLancement::NoterSansMontrer
        );
        assert_eq!(
            au_lancement(Some(VERSION_COURANTE), VERSION_COURANTE, NOUVEAUTES),
            AuLancement::Rien
        );
        assert_eq!(
            versions(au_lancement(Some("0.0.1"), VERSION_COURANTE, NOUVEAUTES))[0],
            VERSION_COURANTE
        );
    }

    fn image(ctx: &egui::Context, ecran: &mut EcranNouveautes, evenements: Vec<egui::Event>) -> bool {
        let entree = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1000.0, 700.0),
            )),
            events: evenements,
            ..Default::default()
        };
        let theme = Prereglage::Sombre.theme(Mode::Rapide);
        let mut ferme = false;
        let _ = ctx.run(entree, |ctx| ferme = ecran.afficher(ctx, &theme));
        ferme
    }

    #[test]
    fn fermer_ferme_la_fenetre() {
        let ctx = egui::Context::default();
        let mut ecran = EcranNouveautes::avec(NOUVEAUTES.to_vec());
        assert!(ecran.ouverte());
        assert_eq!(ecran.titre(), format!("Nouveautés de 36Note {VERSION_COURANTE}"));
        assert!(!image(&ctx, &mut ecran, vec![]));
        assert!(!image(&ctx, &mut ecran, vec![]));
        let centre = ecran.rect_fermer.expect("bouton Fermer dessiné").center();
        let clic = vec![
            egui::Event::PointerMoved(centre),
            egui::Event::PointerButton {
                pos: centre,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
            egui::Event::PointerButton {
                pos: centre,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            },
        ];
        assert!(image(&ctx, &mut ecran, clic));
        assert!(!ecran.ouverte());
        // Fermée : elle ne dessine plus rien et ne signale plus rien.
        assert!(!image(&ctx, &mut ecran, vec![]));
    }

    #[test]
    fn rouvrable_depuis_un_menu() {
        let ctx = egui::Context::default();
        let mut ecran = EcranNouveautes::default();
        assert!(!ecran.ouverte());
        assert!(!image(&ctx, &mut ecran, vec![]));
        ecran.tout_afficher();
        assert!(ecran.ouverte());
        assert!(!image(&ctx, &mut ecran, vec![]));
        let echap = egui::Event::Key {
            key: egui::Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        assert!(image(&ctx, &mut ecran, vec![echap]));
    }

    fn magasin_de_test(nom: &str) -> (Magasin, std::path::PathBuf) {
        let dossier =
            std::env::temp_dir().join(format!("36note-test-nouveautes-{nom}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dossier);
        let (magasin, _) = Magasin::ouvrir(note36_core::magasin::Emplacement::dans(&dossier)).unwrap();
        (magasin, dossier)
    }

    fn version_vue(magasin: &Magasin) -> Option<String> {
        magasin
            .lire_fichier::<Config>()
            .unwrap()
            .valeur
            .version_nouveautes_vue
    }

    #[test]
    fn premiere_installation_note_la_version_sans_rien_montrer() {
        let (magasin, dossier) = magasin_de_test("premiere");
        assert_eq!(version_vue(&magasin), None);
        assert!(!au_demarrage(Some(&magasin)).ouverte());
        assert_eq!(version_vue(&magasin).as_deref(), Some(VERSION_COURANTE));
        // Lancement suivant : rien.
        assert!(!au_demarrage(Some(&magasin)).ouverte());
        drop(magasin);
        let _ = std::fs::remove_dir_all(&dossier);
    }

    #[test]
    fn mise_a_jour_montre_puis_fermer_memorise() {
        let (magasin, dossier) = magasin_de_test("mise-a-jour");
        magasin
            .modifier_fichier(|c: &mut Config| {
                c.version_nouveautes_vue = Some("0.0.1".to_owned());
                c.corbeille_jours = 12;
                Ok::<_, ErreurMagasin>(())
            })
            .unwrap();
        let ecran = au_demarrage(Some(&magasin));
        assert!(ecran.ouverte());
        assert_eq!(ecran.entrees[0].version, VERSION_COURANTE);
        // Rien n'est noté tant que la fenêtre n'est pas fermée.
        assert_eq!(version_vue(&magasin).as_deref(), Some("0.0.1"));
        noter_vue(&magasin).unwrap();
        assert_eq!(version_vue(&magasin).as_deref(), Some(VERSION_COURANTE));
        assert_eq!(
            magasin.lire_fichier::<Config>().unwrap().valeur.corbeille_jours,
            12
        );
        assert!(!au_demarrage(Some(&magasin)).ouverte());
        drop(magasin);
        let _ = std::fs::remove_dir_all(&dossier);
    }

    #[test]
    fn sans_magasin_rien() {
        assert!(!au_demarrage(None).ouverte());
    }
}
