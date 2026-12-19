//! Les jetons de couleur d'un thème et la structure [`Theme`].

use std::ops::{Index, IndexMut};

use egui::Color32;

/// Une couleur nommée du thème. La liste est figée : l'écran de réglage (FR-090) et
/// `config.json` la parcourent dans cet ordre.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Jeton {
    Fond,
    FondPanneau,
    FondEdition,
    FondColonne,
    FondRuban,
    FondBarreTitre,
    FondBarreEtat,
    Texte,
    TexteSecondaire,
    TexteAttenue,
    Accent,
    AccentTexte,
    Selection,
    LigneCourante,
    MargeFond,
    MargeTexte,
    MargeTexteCourant,
    Bordure,
    Survol,
    OngletActif,
    OngletInactifTexte,
    Lien,
    Succes,
    Avertissement,
    Erreur,
}

impl Jeton {
    /// Tous les jetons, dans l'ordre de l'écran de réglage.
    pub const TOUS: [Jeton; 25] = [
        Jeton::Fond,
        Jeton::FondPanneau,
        Jeton::FondEdition,
        Jeton::FondColonne,
        Jeton::FondRuban,
        Jeton::FondBarreTitre,
        Jeton::FondBarreEtat,
        Jeton::Texte,
        Jeton::TexteSecondaire,
        Jeton::TexteAttenue,
        Jeton::Accent,
        Jeton::AccentTexte,
        Jeton::Selection,
        Jeton::LigneCourante,
        Jeton::MargeFond,
        Jeton::MargeTexte,
        Jeton::MargeTexteCourant,
        Jeton::Bordure,
        Jeton::Survol,
        Jeton::OngletActif,
        Jeton::OngletInactifTexte,
        Jeton::Lien,
        Jeton::Succes,
        Jeton::Avertissement,
        Jeton::Erreur,
    ];

    /// Nom dans `config.json` (`themes.<interface>.surcharges`).
    pub fn cle(self) -> &'static str {
        match self {
            Jeton::Fond => "fond",
            Jeton::FondPanneau => "fondPanneau",
            Jeton::FondEdition => "fondEdition",
            Jeton::FondColonne => "fondColonne",
            Jeton::FondRuban => "fondRuban",
            Jeton::FondBarreTitre => "fondBarreTitre",
            Jeton::FondBarreEtat => "fondBarreEtat",
            Jeton::Texte => "texte",
            Jeton::TexteSecondaire => "texteSecondaire",
            Jeton::TexteAttenue => "texteAttenue",
            Jeton::Accent => "accent",
            Jeton::AccentTexte => "accentTexte",
            Jeton::Selection => "selection",
            Jeton::LigneCourante => "ligneCourante",
            Jeton::MargeFond => "margeFond",
            Jeton::MargeTexte => "margeTexte",
            Jeton::MargeTexteCourant => "margeTexteCourant",
            Jeton::Bordure => "bordure",
            Jeton::Survol => "survol",
            Jeton::OngletActif => "ongletActif",
            Jeton::OngletInactifTexte => "ongletInactifTexte",
            Jeton::Lien => "lien",
            Jeton::Succes => "succes",
            Jeton::Avertissement => "avertissement",
            Jeton::Erreur => "erreur",
        }
    }

    /// Jeton d'après son nom dans `config.json` (`None` : jeton inconnu, conservé mais ignoré).
    pub fn depuis_cle(cle: &str) -> Option<Jeton> {
        Jeton::TOUS.into_iter().find(|j| j.cle() == cle)
    }

    /// Libellé français (écran « Couleurs », messages de contraste).
    pub fn libelle(self) -> &'static str {
        match self {
            Jeton::Fond => "Fond",
            Jeton::FondPanneau => "Panneaux",
            Jeton::FondEdition => "Zone d’édition",
            Jeton::FondColonne => "Colonne des pages",
            Jeton::FondRuban => "Ruban",
            Jeton::FondBarreTitre => "Barre de titre",
            Jeton::FondBarreEtat => "Barre d’état",
            Jeton::Texte => "Texte",
            Jeton::TexteSecondaire => "Texte secondaire",
            Jeton::TexteAttenue => "Texte atténué",
            Jeton::Accent => "Accent",
            Jeton::AccentTexte => "Texte sur l’accent",
            Jeton::Selection => "Sélection",
            Jeton::LigneCourante => "Ligne courante",
            Jeton::MargeFond => "Marge des numéros",
            Jeton::MargeTexte => "Numéros de ligne",
            Jeton::MargeTexteCourant => "Numéro de la ligne courante",
            Jeton::Bordure => "Bordures",
            Jeton::Survol => "Survol",
            Jeton::OngletActif => "Onglet actif",
            Jeton::OngletInactifTexte => "Texte des onglets inactifs",
            Jeton::Lien => "Liens",
            Jeton::Succes => "Succès",
            Jeton::Avertissement => "Avertissement",
            Jeton::Erreur => "Erreur",
        }
    }
}

/// Un thème : une couleur par [`Jeton`]. Les écrans lisent les champs directement
/// (`theme.fond`) ; l'écran de réglage et la configuration passent par l'indexation
/// (`theme[Jeton::Fond]`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Theme {
    pub fond: Color32,
    /// Colonne des portefeuilles (vue complète), menus et fenêtres.
    pub fond_panneau: Color32,
    /// Page en cours d'édition (vue complète) ; zone de rédaction (notes rapides).
    pub fond_edition: Color32,
    /// Colonne des pages (vue complète).
    pub fond_colonne: Color32,
    /// Ruban de mise en forme (vue complète) ; barre d'outils (notes rapides).
    pub fond_ruban: Color32,
    pub fond_barre_titre: Color32,
    pub fond_barre_etat: Color32,
    pub texte: Color32,
    pub texte_secondaire: Color32,
    pub texte_attenue: Color32,
    pub accent: Color32,
    pub accent_texte: Color32,
    pub selection: Color32,
    pub ligne_courante: Color32,
    pub marge_fond: Color32,
    pub marge_texte: Color32,
    pub marge_texte_courant: Color32,
    pub bordure: Color32,
    pub survol: Color32,
    pub onglet_actif: Color32,
    pub onglet_inactif_texte: Color32,
    pub lien: Color32,
    pub succes: Color32,
    pub avertissement: Color32,
    pub erreur: Color32,
}

impl Index<Jeton> for Theme {
    type Output = Color32;

    fn index(&self, jeton: Jeton) -> &Color32 {
        match jeton {
            Jeton::Fond => &self.fond,
            Jeton::FondPanneau => &self.fond_panneau,
            Jeton::FondEdition => &self.fond_edition,
            Jeton::FondColonne => &self.fond_colonne,
            Jeton::FondRuban => &self.fond_ruban,
            Jeton::FondBarreTitre => &self.fond_barre_titre,
            Jeton::FondBarreEtat => &self.fond_barre_etat,
            Jeton::Texte => &self.texte,
            Jeton::TexteSecondaire => &self.texte_secondaire,
            Jeton::TexteAttenue => &self.texte_attenue,
            Jeton::Accent => &self.accent,
            Jeton::AccentTexte => &self.accent_texte,
            Jeton::Selection => &self.selection,
            Jeton::LigneCourante => &self.ligne_courante,
            Jeton::MargeFond => &self.marge_fond,
            Jeton::MargeTexte => &self.marge_texte,
            Jeton::MargeTexteCourant => &self.marge_texte_courant,
            Jeton::Bordure => &self.bordure,
            Jeton::Survol => &self.survol,
            Jeton::OngletActif => &self.onglet_actif,
            Jeton::OngletInactifTexte => &self.onglet_inactif_texte,
            Jeton::Lien => &self.lien,
            Jeton::Succes => &self.succes,
            Jeton::Avertissement => &self.avertissement,
            Jeton::Erreur => &self.erreur,
        }
    }
}

impl IndexMut<Jeton> for Theme {
    fn index_mut(&mut self, jeton: Jeton) -> &mut Color32 {
        match jeton {
            Jeton::Fond => &mut self.fond,
            Jeton::FondPanneau => &mut self.fond_panneau,
            Jeton::FondEdition => &mut self.fond_edition,
            Jeton::FondColonne => &mut self.fond_colonne,
            Jeton::FondRuban => &mut self.fond_ruban,
            Jeton::FondBarreTitre => &mut self.fond_barre_titre,
            Jeton::FondBarreEtat => &mut self.fond_barre_etat,
            Jeton::Texte => &mut self.texte,
            Jeton::TexteSecondaire => &mut self.texte_secondaire,
            Jeton::TexteAttenue => &mut self.texte_attenue,
            Jeton::Accent => &mut self.accent,
            Jeton::AccentTexte => &mut self.accent_texte,
            Jeton::Selection => &mut self.selection,
            Jeton::LigneCourante => &mut self.ligne_courante,
            Jeton::MargeFond => &mut self.marge_fond,
            Jeton::MargeTexte => &mut self.marge_texte,
            Jeton::MargeTexteCourant => &mut self.marge_texte_courant,
            Jeton::Bordure => &mut self.bordure,
            Jeton::Survol => &mut self.survol,
            Jeton::OngletActif => &mut self.onglet_actif,
            Jeton::OngletInactifTexte => &mut self.onglet_inactif_texte,
            Jeton::Lien => &mut self.lien,
            Jeton::Succes => &mut self.succes,
            Jeton::Avertissement => &mut self.avertissement,
            Jeton::Erreur => &mut self.erreur,
        }
    }
}

/// Lit une couleur `#rrggbb` (majuscules ou minuscules). Toute autre écriture est refusée.
pub fn couleur_depuis_hex(texte: &str) -> Option<Color32> {
    let chiffres = texte.strip_prefix('#')?;
    if chiffres.len() != 6 || !chiffres.bytes().all(|o| o.is_ascii_hexdigit()) {
        return None;
    }
    let valeur = u32::from_str_radix(chiffres, 16).ok()?;
    let [_, r, g, b] = valeur.to_be_bytes();
    Some(Color32::from_rgb(r, g, b))
}

/// Écrit une couleur en `#rrggbb` minuscules (l'opacité est ignorée).
pub fn couleur_en_hex(couleur: Color32) -> String {
    format!("#{:02x}{:02x}{:02x}", couleur.r(), couleur.g(), couleur.b())
}

/// La même couleur, opaque (le thème n'a pas de transparence).
pub fn opaque(couleur: Color32) -> Color32 {
    Color32::from_rgb(couleur.r(), couleur.g(), couleur.b())
}
