//! Algèbre des portions mises en forme : portage exact de `data/TextStyles.kt` (Android).
//!
//! Une portion ([`StyleSpan`]) couvre l'intervalle `[start, end)` d'un texte, en **unités UTF-16**
//! comme les `String` Kotlin (D-015). Ces fonctions ne regardent jamais le texte, sauf
//! [`recaler`], qui compare l'ancien et le nouveau texte unité UTF-16 par unité UTF-16, comme
//! Kotlin compare des `Char`.
//!
//! Les mêmes règles servent à l'éditeur rapide, à l'éditeur complet, au connecteur IA et à la
//! synchronisation : une mise en forme appliquée sur le PC se comporte comme sur le téléphone.

use std::ops::Range;

use crate::modele::StyleSpan;

/// Attributs de texte qui s'activent et se désactivent d'un bouton (`Attribut` de Kotlin).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Attribut {
    Gras,
    Italique,
    Souligne,
    Barre,
    Exposant,
    Indice,
    /// Code en ligne (menu « Styles », D-061) : inconnu d'Android 1.26, qui le garde.
    Code,
    /// Machine à écrire (D-061).
    Mono,
    /// Majuscules, à l'affichage seulement (D-061).
    Majuscules,
}

impl Attribut {
    /// Attributs du menu « Styles » (D-061), propres au PC pour l'instant.
    pub const STYLES: [Attribut; 3] = [Attribut::Code, Attribut::Mono, Attribut::Majuscules];

    /// Tous les attributs de Kotlin, dans son ordre (sans ceux de [`Attribut::STYLES`]).
    pub const TOUS: [Attribut; 6] = [
        Attribut::Gras,
        Attribut::Italique,
        Attribut::Souligne,
        Attribut::Barre,
        Attribut::Exposant,
        Attribut::Indice,
    ];

    /// Clé texte (`Attribut.cle`), employée par le connecteur IA et l'API du téléphone.
    pub fn cle(self) -> &'static str {
        match self {
            Attribut::Gras => "gras",
            Attribut::Italique => "italique",
            Attribut::Souligne => "souligne",
            Attribut::Barre => "barre",
            Attribut::Exposant => "exposant",
            Attribut::Indice => "indice",
            Attribut::Code => "code",
            Attribut::Mono => "mono",
            Attribut::Majuscules => "majuscules",
        }
    }

    /// Attribut d'après sa clé (`Attribut.depuis`, plus ceux du menu « Styles ») ; `None` si
    /// elle est inconnue.
    pub fn depuis(cle: &str) -> Option<Attribut> {
        Attribut::TOUS
            .into_iter()
            .chain(Attribut::STYLES)
            .find(|a| a.cle() == cle)
    }
}

impl StyleSpan {
    /// `isEmpty` : la portion ne couvre rien, ou ne porte aucun attribut.
    ///
    /// ⚠️ Toute nouvelle propriété doit entrer ici **et** dans [`StyleSpan::meme_style_que`] ; la
    /// déstructuration complète ci-dessous refuse de compiler tant que ce n'est pas fait. Les
    /// champs inconnus (`extra`, venus d'une version future d'Android) comptent comme un
    /// attribut : une portion qui ne porte qu'eux n'est pas jetée.
    pub fn est_vide(&self) -> bool {
        let StyleSpan {
            start,
            end,
            color_index,
            size_step,
            bold,
            italic,
            underline,
            strike,
            highlight,
            position,
            taille_pt,
            code,
            mono,
            majuscules,
            extra,
        } = self;
        end <= start
            || (color_index.is_none()
                && *size_step == 0
                && !bold
                && !italic
                && !underline
                && !strike
                && highlight.is_none()
                && *position == 0
                && taille_pt.is_none()
                && !code
                && !mono
                && !majuscules
                && extra.is_empty())
    }

    /// `memeStyleQue` : mêmes attributs, quelles que soient les bornes (deux portions qui se
    /// touchent et ont le même style fusionnent).
    pub fn meme_style_que(&self, autre: &StyleSpan) -> bool {
        let StyleSpan {
            start: _,
            end: _,
            color_index,
            size_step,
            bold,
            italic,
            underline,
            strike,
            highlight,
            position,
            taille_pt,
            code,
            mono,
            majuscules,
            extra,
        } = self;
        *color_index == autre.color_index
            && *size_step == autre.size_step
            && *bold == autre.bold
            && *italic == autre.italic
            && *underline == autre.underline
            && *strike == autre.strike
            && *highlight == autre.highlight
            && *position == autre.position
            && *taille_pt == autre.taille_pt
            && *code == autre.code
            && *mono == autre.mono
            && *majuscules == autre.majuscules
            && *extra == autre.extra
    }

    /// `a(attribut)` : la portion porte-t-elle cet attribut ?
    pub fn a(&self, attribut: Attribut) -> bool {
        match attribut {
            Attribut::Gras => self.bold,
            Attribut::Italique => self.italic,
            Attribut::Souligne => self.underline,
            Attribut::Barre => self.strike,
            Attribut::Exposant => self.position == 1,
            Attribut::Indice => self.position == -1,
            Attribut::Code => self.code,
            Attribut::Mono => self.mono,
            Attribut::Majuscules => self.majuscules,
        }
    }
}

/// Ce que [`appliquer`] change sur l'intervalle ; les champs à `None` / `false` ne changent rien
/// (paramètres nommés de `TextStyles.apply`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Changement {
    /// Couleur de la palette à poser (`colorIndex`).
    pub couleur: Option<i32>,
    /// Cran de taille à poser (`sizeStep`) ; retire la taille en points.
    pub cran: Option<i32>,
    /// Remettre la couleur par défaut (`resetColor`) ; prime sur `couleur`.
    pub effacer_couleur: bool,
    /// Attribut à poser (`true`) ou à retirer (`false`).
    pub attribut: Option<(Attribut, bool)>,
    /// Surligneur à poser.
    pub surligneur: Option<i32>,
    /// Retirer le surligneur ; prime sur `surligneur`.
    pub retirer_surligneur: bool,
    /// Taille en points à poser ; 0 la retire ; dans les deux cas le cran revient à 0.
    pub taille_pt: Option<i32>,
}

impl Changement {
    /// Pose une couleur.
    pub fn couleur(indice: i32) -> Self {
        Changement {
            couleur: Some(indice),
            ..Default::default()
        }
    }

    /// Pose un cran de taille.
    pub fn cran(cran: i32) -> Self {
        Changement {
            cran: Some(cran),
            ..Default::default()
        }
    }

    /// Pose (`true`) ou retire (`false`) un attribut.
    pub fn attribut(attribut: Attribut, valeur: bool) -> Self {
        Changement {
            attribut: Some((attribut, valeur)),
            ..Default::default()
        }
    }

    /// Pose une taille en points (0 la retire).
    pub fn taille_pt(points: i32) -> Self {
        Changement {
            taille_pt: Some(points),
            ..Default::default()
        }
    }
}

/// Garde ce qui dépasse de `[start, end)` et retire le reste (début commun à `apply` et `clear`).
fn hors_intervalle(spans: &[StyleSpan], start: i32, end: i32) -> Vec<StyleSpan> {
    let mut resultat = Vec::with_capacity(spans.len() + 2);
    for span in spans {
        if span.end <= start || span.start >= end {
            resultat.push(span.clone());
        } else {
            if span.start < start {
                resultat.push(StyleSpan {
                    end: start,
                    ..span.clone()
                });
            }
            if span.end > end {
                resultat.push(StyleSpan {
                    start: end,
                    ..span.clone()
                });
            }
        }
    }
    resultat
}

/// `apply` : applique un changement à `[start, end)` en découpant les portions existantes ;
/// chaque morceau garde ses propres attributs quand on ne change que la couleur ou la taille.
pub fn appliquer(spans: &[StyleSpan], start: i32, end: i32, changement: &Changement) -> Vec<StyleSpan> {
    if end <= start {
        return spans.to_vec();
    }
    let mut resultat = hors_intervalle(spans, start, end);

    // Découpe de la sélection aux frontières des portions existantes.
    let mut points: Vec<i32> = [start, end]
        .into_iter()
        .chain(spans.iter().flat_map(|s| [s.start, s.end]))
        .filter(|p| (start..=end).contains(p))
        .collect();
    points.sort_unstable();
    points.dedup();

    for paire in points.windows(2) {
        let (de, a) = (paire[0], paire[1]);
        if a <= de {
            continue;
        }
        let existante = spans.iter().find(|s| s.start <= de && s.end >= a);
        let mut morceau = StyleSpan::nouvelle(de, a);
        if let Some(e) = existante {
            morceau.extra = e.extra.clone();
        }
        morceau.color_index = if changement.effacer_couleur {
            None
        } else {
            changement
                .couleur
                .or_else(|| existante.and_then(|e| e.color_index))
        };
        // Une taille en points et un cran ne se cumulent pas : poser l'un retire l'autre.
        morceau.size_step = if changement.taille_pt.is_some() {
            0
        } else {
            changement
                .cran
                .or_else(|| existante.map(|e| e.size_step))
                .unwrap_or(0)
        };
        morceau.taille_pt = match (changement.taille_pt, changement.cran) {
            (Some(points), _) => Some(points).filter(|p| *p > 0),
            (None, Some(_)) => None,
            (None, None) => existante.and_then(|e| e.taille_pt),
        };
        let attribut = |a: Attribut, actuel: Option<bool>| match changement.attribut {
            Some((cible, valeur)) if cible == a => valeur,
            _ => actuel.unwrap_or(false),
        };
        morceau.bold = attribut(Attribut::Gras, existante.map(|e| e.bold));
        morceau.italic = attribut(Attribut::Italique, existante.map(|e| e.italic));
        morceau.underline = attribut(Attribut::Souligne, existante.map(|e| e.underline));
        morceau.strike = attribut(Attribut::Barre, existante.map(|e| e.strike));
        morceau.code = attribut(Attribut::Code, existante.map(|e| e.code));
        morceau.mono = attribut(Attribut::Mono, existante.map(|e| e.mono));
        morceau.majuscules = attribut(Attribut::Majuscules, existante.map(|e| e.majuscules));
        morceau.position = match changement.attribut {
            Some((Attribut::Exposant, valeur)) => i32::from(valeur),
            Some((Attribut::Indice, valeur)) => -i32::from(valeur),
            _ => existante.map_or(0, |e| e.position),
        };
        morceau.highlight = if changement.retirer_surligneur {
            None
        } else {
            changement
                .surligneur
                .or_else(|| existante.and_then(|e| e.highlight))
        };
        if !morceau.est_vide() {
            resultat.push(morceau);
        }
    }
    normaliser(resultat)
}

/// `entierementEn` : tout `[start, end)` porte-t-il déjà cet attribut ? Un intervalle vide ne
/// porte rien. C'est la règle des traitements de texte : « Gras » met en gras une sélection qui
/// ne l'est pas ou seulement en partie, et le retire d'une sélection entièrement en gras.
pub fn entierement_en(spans: &[StyleSpan], start: i32, end: i32, attribut: Attribut) -> bool {
    if end <= start {
        return false;
    }
    let mut concernees: Vec<&StyleSpan> = spans
        .iter()
        .filter(|s| s.a(attribut) && s.end > start && s.start < end)
        .collect();
    concernees.sort_by_key(|s| s.start);
    let mut position = start;
    for span in concernees {
        if span.start > position {
            return false;
        }
        position = position.max(span.end);
    }
    position >= end
}

/// `basculer` : active ou désactive l'attribut, selon que l'intervalle le porte déjà en entier.
pub fn basculer(spans: &[StyleSpan], start: i32, end: i32, attribut: Attribut) -> Vec<StyleSpan> {
    let valeur = !entierement_en(spans, start, end, attribut);
    appliquer(spans, start, end, &Changement::attribut(attribut, valeur))
}

/// `clear` : retire toute mise en forme visible de `[start, end)`, styles du menu « Styles »
/// compris (code, machine à écrire, majuscules, D-061) ; les champs inconnus des portions y
/// restent (D-040).
pub fn effacer(spans: &[StyleSpan], start: i32, end: i32) -> Vec<StyleSpan> {
    if end <= start {
        return spans.to_vec();
    }
    let mut resultat = hors_intervalle(spans, start, end);
    // D-040 : on n'efface que ce que l'utilisateur voit ; les champs inconnus d'une portion
    // (version future d'Android) restent sur la partie effacée.
    for span in spans {
        if !span.extra.is_empty() && span.start < end && span.end > start {
            resultat.push(StyleSpan {
                extra: span.extra.clone(),
                ..StyleSpan::nouvelle(span.start.max(start), span.end.min(end))
            });
        }
    }
    normaliser(resultat)
}

/// `remap` : décale les portions après une modification du texte.
///
/// La zone modifiée est située par le préfixe et le suffixe communs, calculés en unités UTF-16
/// comme en Kotlin. Convention d'éditeur : le texte tapé juste **après** une portion en hérite
/// (la couleur continue sous le curseur), le texte tapé juste **avant** reste neutre. Une portion
/// entièrement comprise dans le texte remplacé disparaît.
pub fn recaler(spans: &[StyleSpan], ancien: &str, nouveau: &str) -> Vec<StyleSpan> {
    if spans.is_empty() || ancien == nouveau {
        return spans.to_vec();
    }
    let ancien: Vec<u16> = ancien.encode_utf16().collect();
    let nouveau: Vec<u16> = nouveau.encode_utf16().collect();
    let longueur_min = ancien.len().min(nouveau.len());

    let prefixe = ancien.iter().zip(&nouveau).take_while(|(a, n)| a == n).count();
    let suffixe = ancien[prefixe..]
        .iter()
        .rev()
        .zip(nouveau[prefixe..].iter().rev())
        .take(longueur_min - prefixe)
        .take_while(|(a, n)| a == n)
        .count();

    let retires = ancien.len() - suffixe - prefixe;
    let inseres = nouveau.len() - suffixe - prefixe;
    decaler(spans, prefixe, retires, inseres, nouveau.len())
}

/// Décale les portions pour une modification **connue** : `retires` unités UTF-16 remplacées par
/// `inseres` unités à la position `debut`, le nouveau texte faisant `nouvelle_longueur` unités.
///
/// C'est le cœur de [`recaler`] (`move` de Kotlin), avec la zone modifiée donnée au lieu d'être
/// devinée : un éditeur qui sait où l'on a tapé évite ainsi de comparer tout le texte, et lève
/// l'ambiguïté d'une lettre doublée (« aa » → « aaa »). Mêmes règles d'héritage.
pub fn decaler(
    spans: &[StyleSpan],
    debut: usize,
    retires: usize,
    inseres: usize,
    nouvelle_longueur: usize,
) -> Vec<StyleSpan> {
    if spans.is_empty() {
        return Vec::new();
    }
    let vers_i64 = |v: usize| i64::try_from(v).unwrap_or(i64::MAX);
    let prefixe = vers_i64(debut);
    let fin_supprimee = prefixe.saturating_add(vers_i64(retires));
    let ecart = vers_i64(inseres) - vers_i64(retires);
    let longueur = vers_i64(nouvelle_longueur);
    let deplacer = |position: i32| -> i32 {
        let position = i64::from(position);
        let deplacee = if position < prefixe {
            position
        } else if position >= fin_supprimee {
            position + ecart
        } else {
            prefixe
        };
        // Les positions restent dans [0, longueur] : la conversion ne peut déborder que pour un
        // texte de plus de 2 Go.
        i32::try_from(deplacee.clamp(0, longueur)).unwrap_or(i32::MAX)
    };

    normaliser(
        spans
            .iter()
            .filter_map(|span| {
                let start = deplacer(span.start);
                let end = deplacer(span.end);
                (end > start).then(|| StyleSpan {
                    start,
                    end,
                    ..span.clone()
                })
            })
            .collect(),
    )
}

/// `normalize` : trie, retire les portions vides et fusionne celles qui se touchent à
/// l'identique.
pub fn normaliser(spans: Vec<StyleSpan>) -> Vec<StyleSpan> {
    let mut triees: Vec<StyleSpan> = spans.into_iter().filter(|s| !s.est_vide()).collect();
    // Tri stable, comme `sortedBy` de Kotlin.
    triees.sort_by_key(|s| s.start);
    let mut fusionnees: Vec<StyleSpan> = Vec::with_capacity(triees.len());
    for span in triees {
        match fusionnees.last_mut() {
            Some(precedente) if precedente.end == span.start && precedente.meme_style_que(&span) => {
                precedente.end = span.end;
            }
            _ => fusionnees.push(span),
        }
    }
    fusionnees
}

/// `styleAt` : portion qui couvre `position` (état de la barre de mise en forme).
pub fn style_a(spans: &[StyleSpan], position: i32) -> Option<&StyleSpan> {
    spans.iter().find(|s| position >= s.start && position < s.end)
}

/// `spanTouching` : portion que le curseur touche ; la position juste **après** une portion
/// compte aussi (un curseur posé à la fin d'un mot coloré est encore « dans » ce mot).
pub fn portion_touchant(spans: &[StyleSpan], position: i32) -> Option<&StyleSpan> {
    style_a(spans, position).or_else(|| spans.iter().find(|s| s.end == position))
}

/// `cible` : intervalle `[début, fin)` visé par la barre de mise en forme dans un texte de
/// `longueur` unités UTF-16.
///
/// - une sélection (`debut < fin`) : elle seule, ramenée dans le texte ;
/// - pas de sélection, on applique : tout le bloc ;
/// - pas de sélection, on efface : seulement la portion sous le curseur (effacer tout le bloc
///   détruirait toutes les couleurs du paragraphe).
///
/// `None` quand il n'y a rien à faire (le bouton se grise).
pub fn cible(longueur: i32, debut: i32, fin: i32, spans: &[StyleSpan], effacer: bool) -> Option<Range<i32>> {
    let longueur = longueur.max(0);
    let curseur = debut.clamp(0, longueur);
    if fin > debut {
        let borne = fin.clamp(curseur, longueur);
        return (borne > curseur).then_some(curseur..borne);
    }
    if !effacer {
        return (longueur != 0).then_some(0..longueur);
    }
    let portion = portion_touchant(spans, curseur)?;
    let gauche = portion.start.clamp(0, longueur);
    let droite = portion.end.clamp(gauche, longueur);
    (droite > gauche).then_some(gauche..droite)
}

#[cfg(test)]
mod tests;
