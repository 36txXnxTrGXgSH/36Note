//! Rendu d'une ligne dans la page de la vue complète, façon Word (FR-057 ; références Android
//! `ui/common/TextStyleUi.kt`, `ui/editor/VueWord.kt`).
//!
//! Même découpage en morceaux que le mode rapide ([`mise_en_forme::morceaux`]), mais tout ce que
//! la note porte est rendu : police proportionnelle, cran de taille (facteurs d'Android), taille
//! en points (1 pt = 4/3 px à 100 %), exposant / indice (70 %, ligne de base décalée), surligneur
//! franc, alignement (gauche, centré, droite, justifié).
//!
//! Police : la proportionnelle embarquée par egui (Ubuntu Light, licence libre Ubuntu Font
//! Licence). Comme Hack en mode rapide, elle n'existe qu'en romain : l'italique est
//! l'inclinaison d'egui, le gras un second passage décalé de [`DECALAGE_GRAS`] — mêmes tailles,
//! donc mêmes retours à la ligne.
//!
//! Menu « Styles » (FR-139, D-061) : code en ligne et machine à écrire à chasse fixe (le code sur
//! un fond arrondi peint sous le texte), majuscules affichées, chapeau à 14 pt dans la couleur
//! secondaire, bloc de code à chasse fixe sans retour à la ligne, sur une bande arrondie qui
//! défile de côté.
//!
//! [`mise_en_forme::morceaux`]: super::mise_en_forme::morceaux

use std::hash::{DefaultHasher, Hash, Hasher};

use egui::text::{LayoutJob, TextFormat};
use egui::{Align, Align2, Color32, FontId, Painter, Pos2, Rect, Stroke, Ui, pos2, vec2};

use note36_core::lignes::{GenreLigne, LigneVue};

use super::liens;
use super::mise_en_forme::{Effet, LigneMise, decor_de_ligne, marque, morceaux, plages_code, texte_affiche};
use super::rendu::{libelle_atomique, retour};
use super::styles_texte;
use crate::theme::Theme;

pub use super::mise_en_forme::DECALAGE_GRAS;

/// Taille du texte normal à 100 % : 16 px (12 pt).
pub const TAILLE_BASE: f32 = 16.0;
/// Interligne (hauteur d'une rangée / taille du texte).
pub const INTERLIGNE: f32 = 1.45;
/// Facteurs des crans de taille d'Android, de -2 à +3.
pub const FACTEURS: [f32; 6] = [0.75, 0.87, 1.0, 1.25, 1.5, 1.9];
/// Exposant et indice : 70 % de la taille.
pub const FACTEUR_POSITION: f32 = 0.7;
/// Largeur de référence de la page à 100 % (texte et marges intérieures) : la largeur de
/// lecture maximale du texte en découle ([`LARGEUR_TEXTE_MAX`]).
pub const LARGEUR_PAGE: f32 = 860.0;
/// Marge intérieure de référence de la page, de chaque côté du texte.
pub const MARGE_PAGE: f32 = 40.0;
/// Largeur de lecture maximale du texte à 100 % (780 px), qui suit le zoom.
pub const LARGEUR_TEXTE_MAX: f32 = LARGEUR_PAGE - 2.0 * MARGE_PAGE;
/// Retrait fixe du texte depuis le bord gauche de la zone d'édition (FR-125) : la page est
/// collée à gauche, contre la colonne des pages, et ce retrait ne suit pas le zoom.
pub const RETRAIT_GAUCHE: f32 = 24.0;
/// Marge laissée à droite du texte quand la vue est plus étroite que la largeur de lecture.
pub const RETRAIT_DROIT: f32 = 24.0;
/// Marge au-dessus du titre de la page.
pub const MARGE_HAUT: f32 = 28.0;
/// Espace après le dernier élément d'un bloc (entre deux paragraphes).
pub const ESPACE_PARAGRAPHE: f32 = 6.0;
/// Titre de la page.
pub const TAILLE_TITRE: f32 = 28.0;
/// Ligne « date · modifiée à HH:mm · état de synchro » sous le titre.
pub const TAILLE_INFO: f32 = 12.0;
/// Espace entre l'en-tête de la page et le premier bloc.
pub const ESPACE_EN_TETE: f32 = 18.0;
/// Largeur réservée devant un élément de liste (puce ou numéro), à 100 %.
pub const RETRAIT_LISTE: f32 = 28.0;
/// Légende d'une image : taille du texte et espace au-dessus.
pub const TAILLE_LEGENDE: f32 = 13.0;
const ESPACE_LEGENDE: f32 = 4.0;
/// Chasse moyenne de la police proportionnelle (fraction de la taille) : sert à estimer la
/// hauteur des lignes jamais mises en page.
pub const CHASSE_MOYENNE: f32 = 0.5;

/// En-tête de la page : son titre et la ligne « date · modifiée à HH:mm · état de synchro ».
///
/// Le titre est modifiable sur place (FR-118) : un clic ouvre la saisie (`saisie`), Entrée ou la
/// perte du focus la valide, Échap l'abandonne. Un titre validé, non vide et différent est rangé
/// dans `valide`, que le propriétaire de la page relève pour le faire écrire par son fil
/// (`OperationVue::Renommer` en vue complète) ; un titre vide est refusé (l'ancien reste).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EnTete {
    pub titre: String,
    pub info: String,
    /// Titre en cours de saisie ; `None` hors saisie.
    pub saisie: Option<String>,
    /// Titre validé, à relever par le propriétaire de la page.
    pub valide: Option<String>,
}

/// Texte d'aide du champ de titre (un titre vide est refusé).
pub const AIDE_TITRE: &str = "Titre de la page (obligatoire)";

impl EnTete {
    /// Ouvre la saisie du titre (clic sur le titre).
    pub fn commencer_saisie(&mut self) {
        if self.saisie.is_none() {
            self.saisie = Some(self.titre.clone());
        }
    }

    /// Termine la saisie : `garder` faux (Échap) l'abandonne ; sinon le titre nettoyé est retenu
    /// s'il n'est pas vide et qu'il change. Rend le titre validé (aussi rangé dans `valide`).
    pub fn finir_saisie(&mut self, garder: bool) -> Option<String> {
        let saisi = self.saisie.take()?;
        if !garder {
            return None;
        }
        let titre = note36_core::operations::nettoyer_titre(&saisi);
        if titre.is_empty() || titre == self.titre {
            // Titre vide : refusé, l'ancien reste affiché et rien n'est écrit.
            return None;
        }
        self.titre = titre.clone();
        self.valide = Some(titre.clone());
        Some(titre)
    }
}

/// Rectangle du titre dans l'en-tête (`coin` : haut gauche du texte de la page).
pub fn rect_titre(coin: Pos2, largeur: f32, zoom: f32) -> Rect {
    Rect::from_min_size(
        pos2(coin.x, coin.y + MARGE_HAUT * zoom),
        vec2(largeur, TAILLE_TITRE * 1.3 * zoom),
    )
}

/// Hauteur de l'en-tête (marge du haut comprise) : ordonnée de la première ligne de la page.
pub fn hauteur_en_tete(zoom: f32) -> f32 {
    ((MARGE_HAUT + TAILLE_TITRE * 1.3 + TAILLE_INFO * 1.6 + ESPACE_EN_TETE) * zoom).round()
}

/// Bord gauche du texte et largeur du texte de la page dans une vue de largeur `disponible`
/// (FR-125) : texte collé à gauche, à [`RETRAIT_GAUCHE`] du bord quel que soit le zoom ; la
/// largeur s'étend vers la droite jusqu'à la largeur de lecture [`LARGEUR_TEXTE_MAX`] (zoom
/// compris), sans dépasser la vue (moins [`RETRAIT_DROIT`]). Plus de page centrée ni de vide
/// à gauche où l'on ne peut rien écrire.
pub fn cadre_page(disponible: f32, zoom: f32) -> (f32, f32) {
    let place = disponible - RETRAIT_GAUCHE - RETRAIT_DROIT;
    (RETRAIT_GAUCHE, place.min(LARGEUR_TEXTE_MAX * zoom).max(40.0))
}

/// La ligne est-elle la dernière de son bloc ? (l'espace entre paragraphes la suit)
pub fn fin_de_bloc(vue: &LigneVue<'_>) -> bool {
    vue.genre == GenreLigne::Atomique || vue.ligne_du_bloc >= vue.bloc.text.matches('\n').count()
}

/// Empreinte d'une ligne pour le cache des hauteurs mesurées : texte, genre, ce qui change la
/// taille (portions de taille, gras, position), l'alignement, la marque et la fin de bloc.
pub fn empreinte(vue: &LigneVue<'_>) -> u64 {
    let mut h = DefaultHasher::new();
    vue.texte.hash(&mut h);
    (vue.genre == GenreLigne::Atomique).hash(&mut h);
    vue.bloc.alignement.hash(&mut h);
    marque(vue).hash(&mut h);
    fin_de_bloc(vue).hash(&mut h);
    vue.bloc.style.hash(&mut h);
    for p in &vue.portions {
        (p.start, p.end, p.size_step, p.taille_pt, p.position, p.bold).hash(&mut h);
        (p.code, p.mono, p.majuscules).hash(&mut h);
    }
    h.finish()
}

/// Hauteur de la légende sous une image.
pub fn hauteur_legende(zoom: f32) -> f32 {
    ((TAILLE_LEGENDE * 1.4 + ESPACE_LEGENDE) * zoom).round()
}

/// En-tête modifiable : peint l'en-tête ([`peindre_en_tete`]) hors saisie, et le titre devient
/// un champ d'une ligne (28 px, sans cadre, gras par second passage) pendant la saisie. Un clic
/// sur le titre ouvre la saisie ; Entrée ou la perte du focus la valide ([`EnTete::finir_saisie`]),
/// Échap l'abandonne. `id` : identifiant du champ (un par page).
#[allow(clippy::too_many_arguments)]
pub fn afficher_en_tete(
    ui: &mut Ui,
    peintre: &Painter,
    en_tete: &mut EnTete,
    coin: Pos2,
    largeur: f32,
    zoom: f32,
    theme: &Theme,
    id: egui::Id,
) {
    let rect = rect_titre(coin, largeur, zoom);
    let Some(saisie) = en_tete.saisie.as_mut() else {
        peindre_en_tete(ui, peintre, en_tete, coin, largeur, zoom, theme);
        let reponse = ui
            .interact(rect, id.with("clic"), egui::Sense::click())
            .on_hover_cursor(egui::CursorIcon::Text)
            .on_hover_text("Cliquer pour renommer la page");
        if reponse.clicked() {
            en_tete.commencer_saisie();
            ui.memory_mut(|m| m.request_focus(id));
        }
        return;
    };
    let champ = egui::TextEdit::singleline(saisie)
        .id(id)
        .frame(false)
        .margin(egui::Margin::ZERO)
        .font(FontId::proportional(TAILLE_TITRE * zoom))
        .text_color(theme.texte)
        .hint_text(AIDE_TITRE)
        .desired_width(largeur);
    let sortie = ui
        .scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| champ.show(ui))
        .inner;
    // Gras : second passage décalé, comme le texte de la page.
    peintre.galley(
        sortie.galley_pos + vec2(DECALAGE_GRAS * 1.5, 0.0),
        sortie.galley.clone(),
        theme.texte,
    );
    peindre_info(ui, peintre, en_tete, coin, largeur, zoom, theme);
    if sortie.response.lost_focus() {
        let echap = ui.input(|i| i.key_pressed(egui::Key::Escape));
        en_tete.finir_saisie(!echap);
    } else if !sortie.response.has_focus() {
        // Le focus demandé au clic arrive à l'image suivante : la saisie reste ouverte jusque-là.
        ui.memory_mut(|m| m.request_focus(id));
    }
}

/// Ligne d'information sous le titre.
fn peindre_info(
    ui: &Ui,
    peintre: &Painter,
    en_tete: &EnTete,
    coin: Pos2,
    largeur: f32,
    zoom: f32,
    theme: &Theme,
) {
    let mut job = LayoutJob::simple_singleline(
        en_tete.info.clone(),
        FontId::proportional(TAILLE_INFO * zoom),
        theme.texte_attenue,
    );
    job.wrap.max_width = largeur;
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    let galley = ui.fonts(|f| f.layout_job(job));
    let y = coin.y + MARGE_HAUT * zoom + TAILLE_TITRE * 1.3 * zoom;
    peintre.galley(pos2(coin.x, y), galley, theme.texte_attenue);
}

/// Peint l'en-tête : titre (28 px, gras) puis ligne d'information atténuée ; `coin` : haut
/// gauche du texte de la page.
pub fn peindre_en_tete(
    ui: &Ui,
    peintre: &Painter,
    en_tete: &EnTete,
    coin: Pos2,
    largeur: f32,
    zoom: f32,
    theme: &Theme,
) {
    let titre = if en_tete.titre.trim().is_empty() {
        ("Sans titre", theme.texte_attenue)
    } else {
        (en_tete.titre.as_str(), theme.texte)
    };
    let job = |texte: &str, taille: f32, couleur: Color32| {
        let mut job =
            LayoutJob::simple_singleline(texte.to_owned(), FontId::proportional(taille * zoom), couleur);
        job.wrap.max_width = largeur;
        job.wrap.max_rows = 1;
        job.wrap.break_anywhere = true;
        job
    };
    let galley_titre = ui.fonts(|f| f.layout_job(job(titre.0, TAILLE_TITRE, titre.1)));
    let ou_titre = pos2(coin.x, coin.y + MARGE_HAUT * zoom);
    peintre.galley(ou_titre, galley_titre.clone(), titre.1);
    // Gras : second passage décalé, comme le texte.
    peintre.galley(ou_titre + vec2(DECALAGE_GRAS * 1.5, 0.0), galley_titre, titre.1);
    peindre_info(ui, peintre, en_tete, coin, largeur, zoom, theme);
}

/// Peint la légende d'une image, centrée sous elle (`image` : rectangle de l'image) ;
/// `texte_x` : bords gauche et droit du texte de la page. La légende peut être plus large que
/// l'image (une petite image) : elle s'étend alors sur la largeur du texte, sans jamais en
/// sortir (FR-118 : elle débordait dans la marge, coupée à gauche).
pub fn peindre_legende(ui: &Ui, texte: &str, image: Rect, texte_x: (f32, f32), zoom: f32, theme: &Theme) {
    let format = TextFormat {
        font_id: FontId::proportional(TAILLE_LEGENDE * zoom),
        color: theme.texte_attenue,
        italics: true,
        ..Default::default()
    };
    let mut job = LayoutJob::single_section(texte.to_owned(), format);
    job.wrap.max_width = (texte_x.1 - texte_x.0).max(image.width()).max(20.0);
    job.wrap.max_rows = 1;
    let galley = ui.fonts(|f| f.layout_job(job));
    let rect = rect_legende(image, galley.size(), texte_x, zoom);
    ui.painter().galley(rect.min, galley, theme.texte_attenue);
}

/// Place de la légende de taille `taille` : centrée sous l'image, ramenée entre les bords du
/// texte `texte_x` (le bord gauche l'emporte si elle est plus large que le texte).
pub fn rect_legende(image: Rect, taille: egui::Vec2, texte_x: (f32, f32), zoom: f32) -> Rect {
    let haut = pos2(image.center().x, image.max.y + ESPACE_LEGENDE * zoom);
    let rect = Align2::CENTER_TOP.anchor_size(haut, taille);
    let decalage = if rect.max.x > texte_x.1 {
        texte_x.1 - rect.max.x
    } else {
        0.0
    };
    let rect = rect.translate(vec2(decalage, 0.0));
    if rect.min.x < texte_x.0 {
        rect.translate(vec2(texte_x.0 - rect.min.x, 0.0))
    } else {
        rect
    }
}

/// Facteur d'un cran de taille (borné aux crans d'Android).
pub fn facteur_cran(cran: i32) -> f32 {
    let i = usize::try_from((cran + 2).clamp(0, 5)).unwrap_or(2);
    FACTEURS[i]
}

/// Pixels à 100 % pour une taille en points.
pub fn px_de_points(points: i32) -> f32 {
    points as f32 * 4.0 / 3.0
}

/// Taille d'un morceau à 100 %, sans l'exposant / indice : taille en points, sinon cran.
fn taille_pleine(e: &Effet) -> f32 {
    let taille = e
        .taille_pt
        .map_or(TAILLE_BASE * facteur_cran(e.cran), px_de_points);
    // Chasse fixe (code, machine à écrire, FR-139) : un peu plus petite, elle paraît plus grande.
    if e.code || e.mono {
        taille * styles_texte::TAILLE_CODE_PAGE / TAILLE_BASE
    } else {
        taille
    }
}

/// Taille en pixels d'un morceau : taille en points, sinon cran, puis exposant / indice.
pub fn taille_effet(e: &Effet, zoom: f32) -> f32 {
    let base = taille_pleine(e);
    let base = if e.position != 0 {
        base * FACTEUR_POSITION
    } else {
        base
    };
    base * zoom
}

/// Hauteur d'une rangée de texte normal (estimation avant mise en page).
pub fn hauteur_normale(zoom: f32) -> f32 {
    (TAILLE_BASE * INTERLIGNE * zoom).round()
}

/// Format d'un morceau ; `visible` faux : le morceau garde sa place mais n'est pas peint (second
/// passage du gras).
fn format_texte(e: &Effet, theme: &Theme, zoom: f32, visible: bool) -> TextFormat {
    let couleur = e.couleur.unwrap_or(theme.texte);
    let trait_ = |oui: bool| {
        if oui && visible {
            Stroke::new(1.0_f32, couleur)
        } else {
            Stroke::NONE
        }
    };
    // L'exposant monte en haut de la rangée ; l'indice descend en bas (une rangée prend la
    // hauteur de la taille pleine, la position décale la ligne de base du texte réduit).
    let valign = if e.position > 0 { Align::TOP } else { Align::BOTTOM };
    let famille = if e.code || e.mono {
        egui::FontFamily::Monospace
    } else {
        egui::FontFamily::Proportional
    };
    TextFormat {
        font_id: FontId::new(taille_effet(e, zoom), famille),
        color: if visible { couleur } else { Color32::TRANSPARENT },
        background: match e.fond {
            Some(f) if visible => f,
            _ => Color32::TRANSPARENT,
        },
        italics: e.italique,
        underline: trait_(e.souligne),
        strikethrough: trait_(e.barre),
        valign,
        line_height: Some((taille_pleine(e) * zoom * INTERLIGNE).round()),
        ..Default::default()
    }
}

/// Alignement d'un bloc (`alignement` du modèle Android).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Alignement {
    #[default]
    Gauche,
    Centre,
    Droite,
    Justifie,
}

impl Alignement {
    /// D'après la valeur du modèle ; une valeur inconnue (version plus récente) : à gauche.
    pub fn de(valeur: Option<&str>) -> Self {
        match valeur {
            Some("CENTRE") => Self::Centre,
            Some("DROITE") => Self::Droite,
            Some("JUSTIFIE") => Self::Justifie,
            _ => Self::Gauche,
        }
    }
}

/// Met une ligne de la page en forme. `largeur` : largeur du texte de la page ; `zoom` : zoom du
/// texte. Le décalage dû à l'alignement (centré, à droite) est compté dans `retrait`, comme la
/// place de la puce : le galley se pose toujours à `retrait` du début de la ligne.
pub fn mettre_en_forme_page(vue: Option<&LigneVue<'_>>, theme: &Theme, largeur: f32, zoom: f32) -> LigneMise {
    let marque = vue.and_then(marque).map(|m| m.trim_end().to_owned());
    // Place de la puce ou du numéro ; élargie pour les grands numéros (« 100. »).
    let retrait_liste = marque.as_ref().map_or(0.0, |m| {
        (m.chars().count() as f32 * TAILLE_BASE * 0.6 + 8.0).max(RETRAIT_LISTE) * zoom
    });
    let decor = vue.map(decor_de_ligne).unwrap_or_default();
    // Bloc de code (FR-139) : à gauche, sans retour à la ligne, dans la marge de sa bande.
    let code = decor.bloc_code.is_some();
    let marge_code = if code {
        styles_texte::MARGE_CODE * zoom
    } else {
        0.0
    };
    let largeur_texte = (largeur - retrait_liste).max(20.0);
    let alignement = if code {
        Alignement::Gauche
    } else {
        Alignement::de(vue.and_then(|v| v.bloc.alignement.as_deref()))
    };
    let (halign, decalage) = match alignement {
        Alignement::Centre => (Align::Center, largeur_texte / 2.0),
        Alignement::Droite => (Align::RIGHT, largeur_texte),
        Alignement::Gauche | Alignement::Justifie => (Align::LEFT, 0.0),
    };
    let nouveau_job = || LayoutJob {
        wrap: retour((!code).then_some(largeur_texte)),
        halign,
        justify: alignement == Alignement::Justifie,
        ..Default::default()
    };
    let mut job = nouveau_job();
    let mut mise = LigneMise {
        job: LayoutJob::default(),
        gras: None,
        marque,
        retrait: retrait_liste + decalage + marge_code,
        liens: Vec::new(),
        decor,
    };
    // Chapeau : 14 pt dans la couleur secondaire, sauf taille ou couleur choisies. Bloc de
    // code : chasse fixe.
    let chapeau = mise.decor.chapeau;
    let styler = |mut e: Effet| {
        if chapeau && e.taille_pt.is_none() && e.cran == 0 {
            e.taille_pt = Some(styles_texte::POINTS_CHAPEAU);
        }
        if chapeau && e.couleur.is_none() {
            e.couleur = Some(theme.texte_secondaire);
        }
        if code {
            e.mono = true;
        }
        e
    };
    match vue {
        Some(v) if v.genre == GenreLigne::Atomique => {
            let e = Effet {
                couleur: Some(theme.texte_attenue),
                ..Effet::default()
            };
            job.append(&libelle_atomique(v), 0.0, format_texte(&e, theme, zoom, true));
        }
        Some(v) if !v.texte.is_empty() => {
            let liens = liens::trouver(v.texte);
            let morceaux: Vec<(usize, usize, Effet)> = morceaux(v.texte, &v.portions, &liens, theme)
                .into_iter()
                .map(|(a, b, e)| (a, b, styler(e)))
                .collect();
            if morceaux.iter().any(|(_, _, e)| e.gras) {
                // Second passage : mêmes tailles, seul le gras est peint.
                let mut gras = nouveau_job();
                for (a, b, e) in &morceaux {
                    gras.append(
                        &texte_affiche(&v.texte[*a..*b], e),
                        0.0,
                        format_texte(e, theme, zoom, e.gras),
                    );
                }
                mise.gras = Some(gras);
            }
            for (a, b, e) in &morceaux {
                job.append(
                    &texte_affiche(&v.texte[*a..*b], e),
                    0.0,
                    format_texte(e, theme, zoom, true),
                );
            }
            mise.decor.codes = plages_code(v.texte, &morceaux);
            mise.liens = liens;
        }
        Some(v) => {
            // Ligne vide : la taille de sa première portion (un titre vide garde sa hauteur).
            let mut e = Effet::default();
            if let Some(s) = v.portions.first() {
                e.appliquer(s);
            }
            job.append("", 0.0, format_texte(&styler(e), theme, zoom, true));
        }
        None => job.append("", 0.0, format_texte(&Effet::default(), theme, zoom, true)),
    }
    mise.job = job;
    mise
}

/// Police de la puce ou du numéro d'un élément de liste.
pub fn police_marque(zoom: f32) -> FontId {
    FontId::proportional(TAILLE_BASE * zoom)
}

/// Nom français d'un mois (1 à 12).
pub fn nom_du_mois(mois: u32) -> &'static str {
    const MOIS: [&str; 12] = [
        "janvier",
        "février",
        "mars",
        "avril",
        "mai",
        "juin",
        "juillet",
        "août",
        "septembre",
        "octobre",
        "novembre",
        "décembre",
    ];
    MOIS[usize::try_from(mois.clamp(1, 12) - 1).unwrap_or(0)]
}

/// Ligne sous le titre : « 17 décembre 2026 · modifiée à 14:05 · état de synchro ». La date est
/// celle de la création de la page, l'heure celle de sa dernière modification, à l'heure du poste
/// (`fuseau::du_poste`, FR-093 ; heure d'Europe centrale dans les tests).
pub fn ligne_info(cree_ms: i64, modifie_ms: i64, synchro: &str) -> String {
    use note36_core::dates::DateLocale;
    let fuseau = crate::fuseau::du_poste();
    let cree = DateLocale::depuis_epoch_ms(cree_ms, fuseau);
    let modifie = DateLocale::depuis_epoch_ms(modifie_ms, fuseau);
    let mut ligne = format!(
        "{} {} {} · modifiée à {:02}:{:02}",
        cree.jour,
        nom_du_mois(cree.mois),
        cree.annee,
        modifie.heure,
        modifie.minute
    );
    if !synchro.is_empty() {
        ligne.push_str(" · ");
        ligne.push_str(synchro);
    }
    ligne
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mode::Mode;
    use crate::theme::Prereglage;
    use note36_core::lignes::Document;
    use note36_core::modele::{Block, StyleSpan};

    fn theme() -> Theme {
        Prereglage::Sombre.theme(Mode::Complete)
    }

    /// FR-125 : le cadre de la page part toujours du même bord gauche, quel que soit le zoom ou
    /// la largeur de la vue ; la largeur s'étend à droite jusqu'à la largeur de lecture.
    #[test]
    fn cadre_colle_a_gauche() {
        for disponible in [300.0_f32, 900.0, 1400.0, 3000.0] {
            for z in crate::zoom::CRANS {
                let (gauche, largeur) = cadre_page(disponible, z);
                assert_eq!(gauche, RETRAIT_GAUCHE, "{disponible} à {z}");
                let attendue = (disponible - RETRAIT_GAUCHE - RETRAIT_DROIT).min(LARGEUR_TEXTE_MAX * z);
                assert_eq!(largeur, attendue, "{disponible} à {z}");
                assert!(gauche + largeur <= disponible - RETRAIT_DROIT + 0.01);
            }
        }
        assert_eq!(LARGEUR_TEXTE_MAX, 780.0);
        // Vue minuscule : une largeur de texte reste utilisable.
        assert_eq!(cadre_page(10.0, 1.0), (RETRAIT_GAUCHE, 40.0));
    }

    #[test]
    fn tailles_d_android() {
        let e = |cran, taille_pt, position| Effet {
            cran,
            taille_pt,
            position,
            ..Effet::default()
        };
        assert_eq!(taille_effet(&e(0, None, 0), 1.0), 16.0);
        assert_eq!(taille_effet(&e(-2, None, 0), 1.0), 12.0);
        assert!((taille_effet(&e(-1, None, 0), 1.0) - 13.92).abs() < 0.01);
        assert_eq!(taille_effet(&e(1, None, 0), 1.0), 20.0);
        assert_eq!(taille_effet(&e(2, None, 0), 1.0), 24.0);
        assert!((taille_effet(&e(3, None, 0), 1.0) - 30.4).abs() < 0.01);
        assert_eq!(
            taille_effet(&e(9, None, 0), 1.0),
            taille_effet(&e(3, None, 0), 1.0)
        );
        // Taille en points : prime sur le cran ; 1 pt = 4/3 px.
        assert_eq!(taille_effet(&e(2, Some(12), 0), 1.0), 16.0);
        assert_eq!(taille_effet(&e(0, Some(24), 0), 2.0), 64.0);
        // Exposant / indice : 70 %.
        assert!((taille_effet(&e(0, None, 1), 1.0) - 11.2).abs() < 0.01);
        assert!((taille_effet(&e(0, None, -1), 1.0) - 11.2).abs() < 0.01);
    }

    #[test]
    fn ligne_mise_en_forme_et_alignement() {
        let mut s = StyleSpan::nouvelle(0, 4);
        s.bold = true;
        s.taille_pt = Some(20);
        let mut indice = StyleSpan::nouvelle(5, 6);
        indice.position = -1;
        let doc = Document::depuis_blocs(vec![Block {
            text: "Gros 2".into(),
            spans: vec![s, indice],
            alignement: Some("CENTRE".into()),
            ..Block::default()
        }]);
        let vue = doc.ligne(0);
        let t = theme();
        let mise = mettre_en_forme_page(vue.as_ref(), &t, 400.0, 1.0);
        let tailles: Vec<f32> = mise.job.sections.iter().map(|s| s.format.font_id.size).collect();
        assert!((tailles[0] - 26.666).abs() < 0.01, "20 pt");
        assert_eq!(tailles[1], 16.0);
        assert!((tailles[2] - 11.2).abs() < 0.01, "indice");
        assert_eq!(mise.job.halign, Align::Center);
        assert_eq!(
            mise.retrait, 200.0,
            "centré : décalage de la moitié de la largeur"
        );
        assert!(mise.gras.is_some(), "second passage du gras");
        assert!(
            mise.job
                .sections
                .iter()
                .all(|s| s.format.font_id.family == egui::FontFamily::Proportional)
        );
        assert_eq!(Alignement::de(Some("JUSTIFIE")), Alignement::Justifie);
        assert_eq!(Alignement::de(Some("AUTRE")), Alignement::Gauche);
    }

    #[test]
    fn saisie_du_titre() {
        let mut e = EnTete {
            titre: "Ancien".into(),
            ..EnTete::default()
        };
        e.commencer_saisie();
        e.saisie = Some("  Nouveau\u{7}  ".into());
        assert_eq!(e.finir_saisie(true).as_deref(), Some("Nouveau"), "nettoyé");
        assert_eq!(
            (e.titre.as_str(), e.valide.as_deref()),
            ("Nouveau", Some("Nouveau"))
        );
        e.valide = None;
        e.commencer_saisie();
        e.saisie = Some(" ".into());
        assert_eq!(e.finir_saisie(true), None, "vide : refusé");
        e.commencer_saisie();
        e.saisie = Some("Autre".into());
        assert_eq!(e.finir_saisie(false), None, "Échap");
        e.commencer_saisie();
        assert_eq!(e.finir_saisie(true), None, "inchangé : rien à écrire");
        assert_eq!(
            (e.titre.as_str(), e.valide.as_ref(), e.saisie.as_ref()),
            ("Nouveau", None, None)
        );
    }

    /// FR-118 : la légende d'une petite image au bord gauche du texte ne sort pas du texte.
    #[test]
    fn legende_dans_le_texte() {
        let texte_x = (100.0, 700.0);
        // Image de 2 × 2 au bord gauche, légende de 150 px.
        let image = Rect::from_min_size(pos2(100.0, 50.0), vec2(2.0, 2.0));
        let r = rect_legende(image, vec2(150.0, 18.0), texte_x, 1.0);
        assert_eq!(r.min.x, 100.0);
        assert!(r.min.y > image.max.y);
        // Image au bord droit : ramenée à gauche du bord droit.
        let image = Rect::from_min_size(pos2(698.0, 50.0), vec2(2.0, 2.0));
        assert_eq!(rect_legende(image, vec2(150.0, 18.0), texte_x, 1.0).max.x, 700.0);
        // Grande image : centrée sous elle.
        let image = Rect::from_min_size(pos2(200.0, 50.0), vec2(400.0, 300.0));
        assert_eq!(
            rect_legende(image, vec2(100.0, 18.0), texte_x, 1.0).center().x,
            400.0
        );
        // Plus large que le texte : le bord gauche l'emporte.
        let image = Rect::from_min_size(pos2(100.0, 50.0), vec2(10.0, 10.0));
        assert_eq!(rect_legende(image, vec2(900.0, 18.0), texte_x, 1.0).min.x, 100.0);
    }

    #[test]
    fn date_de_la_page() {
        // 17/12/2026 08:00 UTC (création) et 19/12/2026 13:05 UTC (modification, 14:05 à Paris).
        let cree = 1_797_494_400_000;
        let ligne = ligne_info(cree, 1_797_685_500_000, "Synchronisée");
        assert_eq!(ligne, "17 décembre 2026 · modifiée à 14:05 · Synchronisée");
        assert_eq!(ligne_info(cree, cree, ""), "17 décembre 2026 · modifiée à 09:00");
    }
}
