//! Rendu des mises en forme d'une ligne (FR-033) : `LayoutJob` egui construit d'après les
//! `StyleSpan` de la ligne (référence Android : `ui/common/TextStyleUi.kt`, `toSpanStyle`).
//!
//! Le mode rapide est à taille fixe : tailles (`sizeStep`, `taillePt`) et alignement sont
//! conservés dans le document mais rendus à la taille normale (rangées de 22 px) ; un titre
//! T1–T3 (tout le bloc en gras) s'affiche donc en gras. Exposant et indice (FR-143) : 70 % de la
//! taille, sur la même rangée — l'exposant en haut de la boîte du texte, l'indice descendu de
//! [`DESCENTE_INDICE`].
//!
//! Liens (FR-144) : couleur `lien`, **sans** souligné (souligné au survol par la zone, ou si
//! l'utilisateur l'a souligné lui-même).
//!
//! Menu « Styles » (FR-139, D-061) : « Petit » (cran négatif) est plus petit, sur une rangée
//! de même hauteur ; le code en ligne a son fond (peint sous le texte d'après
//! [`LigneMise::decor`]), les majuscules ne sont qu'affichées, le chapeau a un texte de 16 px
//! sur des rangées plus hautes, le bloc de code une bande grise continue.
//!
//! Gras et italique (D-027) : avec Consolas, ses vrais styles (gras, italique, gras italique).
//! Avec Hack, qui n'existe ici qu'en romain, ils sont synthétiques : l'italique est
//! l'inclinaison d'egui (`TextFormat::italics`) ; le gras est un second passage
//! du texte gras décalé de [`DECALAGE_GRAS`] (`LigneMise::gras`), même chasse, donc mêmes
//! retours à la ligne.

use egui::text::{LayoutJob, TextFormat};
use egui::{Align, Color32, Stroke};

use note36_core::lignes::{GenreLigne, LigneVue};
use note36_core::modele::StyleSpan;

use super::liens::{self, Lien};
use super::polices::Polices;
use super::rendu::{Gabarit, format_de_base, libelle_atomique, police_style, retour};
use super::styles_texte::{self, Decor};
use crate::theme::{self, Theme};

/// Décalage horizontal du second passage qui épaissit le texte gras.
pub const DECALAGE_GRAS: f32 = 0.6;
/// Opacité du surligneur (`alpha = 0.85f` d'Android, surligneur franc depuis la 1.17).
const OPACITE_SURLIGNEUR: f32 = 0.85;
/// Indice en note rapide : sa boîte descend d'autant (points à 100 %) sous le haut de la rangée.
pub const DESCENTE_INDICE: f32 = 5.0;

/// Ce qu'il faut pour afficher une ligne.
#[derive(Clone)]
pub struct LigneMise {
    pub job: LayoutJob,
    /// Second passage des parties en gras (le reste y est transparent), s'il y en a.
    pub gras: Option<LayoutJob>,
    /// Puce « • » ou numéro « n. » dessiné en tête de ligne, hors du texte.
    pub marque: Option<String>,
    /// Largeur réservée à la marque devant le texte.
    pub retrait: f32,
    pub liens: Vec<Lien>,
    /// Fonds du code, bande d'un bloc de code, chapeau (FR-139).
    pub decor: Decor,
}

/// Apparence d'un morceau de texte, après toutes les portions qui le couvrent.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Effet {
    pub couleur: Option<Color32>,
    pub fond: Option<Color32>,
    pub gras: bool,
    pub italique: bool,
    pub souligne: bool,
    pub barre: bool,
    /// Tailles et position, rendues seulement par la vue complète (FR-057) : taille en points
    /// (prime sur le cran), cran de taille (-2 … +3), 1 exposant / -1 indice.
    pub taille_pt: Option<i32>,
    pub cran: i32,
    pub position: i32,
    /// Menu « Styles » (FR-139) : code en ligne, machine à écrire, majuscules affichées.
    pub code: bool,
    pub mono: bool,
    pub majuscules: bool,
}

impl Effet {
    /// Applique une portion par-dessus (comme `SpanStyle.merge` : une portion plus loin dans la
    /// liste l'emporte pour ce qu'elle fixe).
    pub fn appliquer(&mut self, s: &StyleSpan) {
        if let Some(c) = s.color_index {
            self.couleur = Some(theme::palette(c));
        } else if s.highlight.is_some() {
            // Texte surligné sans couleur choisie : sombre, comme dans Word (Android).
            self.couleur = Some(theme::TEXTE_SURLIGNE);
        }
        if let Some(h) = s.highlight {
            self.fond = Some(theme::palette(h).gamma_multiply(OPACITE_SURLIGNEUR));
        }
        if s.taille_pt.is_some() {
            self.taille_pt = s.taille_pt;
        }
        if s.size_step != 0 {
            self.cran = s.size_step;
        }
        if s.position != 0 {
            self.position = s.position;
        }
        self.gras |= s.bold;
        self.italique |= s.italic;
        self.code |= s.code;
        self.mono |= s.mono;
        self.majuscules |= s.majuscules;
        if s.underline || s.strike {
            self.souligne = s.underline;
            self.barre = s.strike;
        }
    }

    /// Un lien : couleur `lien` (par-dessus la mise en forme, comme `addLink`), sans souligné
    /// (FR-144) — le souligné que l'utilisateur a posé lui-même reste.
    pub fn lien(&mut self, theme: &Theme) {
        self.couleur = Some(theme.lien);
        self.barre = false;
    }

    /// Exposant / indice en note rapide (FR-143) : 70 % de la taille, rangée inchangée.
    /// L'exposant est posé en haut (`valign` haut : `centrage` garde alors l'arrangement d'egui,
    /// le haut de sa boîte au haut de celle du texte) ; l'indice en bas d'une boîte plus basse de
    /// [`DESCENTE_INDICE`], donc décalé d'autant vers le bas.
    fn positionner(&self, f: &mut TextFormat, p: Gabarit) {
        if self.position == 0 {
            return;
        }
        f.font_id.size *= super::vue_page::FACTEUR_POSITION;
        if self.position > 0 {
            f.valign = Align::TOP;
        } else {
            f.valign = Align::BOTTOM;
            let descente = (DESCENTE_INDICE * p.zoom).round();
            f.line_height = f.line_height.map(|h| (h - descente).max(1.0));
        }
    }

    pub fn format(&self, theme: &Theme, p: impl Into<Gabarit>) -> TextFormat {
        let p = p.into();
        let couleur = self.couleur.unwrap_or(theme.texte);
        let trait_ = |oui: bool| {
            if oui {
                Stroke::new(1.0_f32, couleur)
            } else {
                Stroke::NONE
            }
        };
        let mut police = police_style(p, self.gras, self.italique);
        if self.cran < 0 && self.taille_pt.is_none() {
            // « Petit » (FR-139) : plus petit, sur une rangée de même hauteur.
            police.size *= super::vue_page::facteur_cran(self.cran);
        }
        let mut format = TextFormat {
            color: couleur,
            background: self.fond.unwrap_or(Color32::TRANSPARENT),
            italics: self.italique && p.polices == Polices::Hack,
            underline: trait_(self.souligne),
            strikethrough: trait_(self.barre),
            font_id: police,
            ..format_de_base(theme, p)
        };
        self.positionner(&mut format, p);
        format
    }

    /// Format du second passage : seul le texte gras y est visible.
    fn format_gras(&self, theme: &Theme, p: Gabarit) -> TextFormat {
        let couleur = if self.gras {
            self.couleur.unwrap_or(theme.texte)
        } else {
            Color32::TRANSPARENT
        };
        let mut format = format_de_base(theme, p);
        if self.cran < 0 && self.taille_pt.is_none() {
            format.font_id.size *= super::vue_page::facteur_cran(self.cran);
        }
        // Même mise en page que le premier passage.
        self.positionner(&mut format, p);
        TextFormat {
            color: couleur,
            italics: self.italique,
            ..format
        }
    }
}

/// Texte d'un morceau tel qu'affiché : en majuscules s'il le demande (FR-139).
pub fn texte_affiche<'a>(texte: &'a str, e: &Effet) -> std::borrow::Cow<'a, str> {
    if e.majuscules {
        std::borrow::Cow::Owned(styles_texte::majuscules_affichees(texte))
    } else {
        std::borrow::Cow::Borrowed(texte)
    }
}

/// Plages (en caractères) des morceaux de code en ligne.
pub fn plages_code(texte: &str, morceaux: &[(usize, usize, Effet)]) -> Vec<std::ops::Range<usize>> {
    let mut plages: Vec<std::ops::Range<usize>> = Vec::new();
    for (a, b, _) in morceaux.iter().filter(|(_, _, e)| e.code) {
        let de = texte[..*a].chars().count();
        let n = texte[*a..*b].chars().count();
        match plages.last_mut() {
            Some(p) if p.end == de => p.end += n,
            _ => plages.push(de..de + n),
        }
    }
    plages
}

/// Décor d'une ligne qui ne dépend pas de ses morceaux : bande du bloc de code, chapeau.
pub fn decor_de_ligne(vue: &LigneVue<'_>) -> Decor {
    let bloc = vue.bloc;
    Decor {
        bloc_code: (vue.genre == GenreLigne::Texte && bloc.est_code()).then(|| {
            let derniere = bloc.text.matches('\n').count();
            (vue.ligne_du_bloc == 0, vue.ligne_du_bloc >= derniere)
        }),
        id_bloc: (vue.genre == GenreLigne::Texte && bloc.est_code()).then(|| bloc.id.clone()),
        chapeau: vue.genre != GenreLigne::Atomique && bloc.est_chapeau(),
        codes: Vec::new(),
    }
}

/// Octet du texte pour un indice UTF-16 (borné au texte ; au milieu d'une paire de
/// substitution : début du caractère, ou sa fin avec `vers_la_fin`).
fn octet_utf16(texte: &str, indice: i32, vers_la_fin: bool) -> usize {
    let Ok(cible) = usize::try_from(indice) else {
        return 0;
    };
    let mut unites = 0;
    for (octet, c) in texte.char_indices() {
        let fin = unites + c.len_utf16();
        if cible <= unites {
            return octet;
        }
        if cible < fin {
            return if vers_la_fin { octet + c.len_utf8() } else { octet };
        }
        unites = fin;
    }
    texte.len()
}

/// Morceaux de la ligne et leur apparence : bornes de toutes les portions (ramenées au texte,
/// les vides ignorées) et des liens, puis, pour chaque morceau, les portions qui le couvrent
/// dans l'ordre de la liste.
pub fn morceaux(
    texte: &str,
    portions: &[StyleSpan],
    liens: &[Lien],
    theme: &Theme,
) -> Vec<(usize, usize, Effet)> {
    let bornes: Vec<(usize, usize, &StyleSpan)> = portions
        .iter()
        .map(|s| {
            (
                octet_utf16(texte, s.start, false),
                octet_utf16(texte, s.end, true),
                s,
            )
        })
        .filter(|(a, b, _)| a < b)
        .collect();
    let mut coupes = vec![0, texte.len()];
    for (a, b, _) in &bornes {
        coupes.extend([*a, *b]);
    }
    for l in liens {
        coupes.extend([l.octets.start, l.octets.end]);
    }
    coupes.sort_unstable();
    coupes.dedup();
    coupes
        .windows(2)
        .map(|w| {
            let (a, b) = (w[0], w[1]);
            let mut effet = Effet::default();
            for (_, _, s) in bornes.iter().filter(|(debut, fin, _)| *debut <= a && b <= *fin) {
                effet.appliquer(s);
            }
            if liens.iter().any(|l| l.octets.start <= a && b <= l.octets.end) {
                effet.lien(theme);
            }
            (a, b, effet)
        })
        .collect()
}

/// Marque de tête d'un élément de liste.
pub fn marque(vue: &LigneVue<'_>) -> Option<String> {
    match vue.genre {
        GenreLigne::Puce => Some("• ".to_owned()),
        GenreLigne::Numero => Some(format!("{}. ", vue.numero.unwrap_or(1))),
        _ => None,
    }
}

/// Met une ligne en forme ; `largeur` : largeur du texte (sans retour à la ligne : `None`),
/// `avance` : largeur d'un caractère de la police à chasse fixe, `p` : polices installées.
pub fn mettre_en_forme(
    vue: Option<&LigneVue<'_>>,
    theme: &Theme,
    largeur: Option<f32>,
    avance: f32,
    p: impl Into<Gabarit>,
) -> LigneMise {
    let p = p.into();
    let marque = vue.and_then(marque);
    let retrait = marque.as_ref().map_or(0.0, |m| m.chars().count() as f32 * avance);
    let mut job = LayoutJob {
        wrap: retour(largeur.map(|l| l - retrait)),
        ..Default::default()
    };
    let mut mise = LigneMise {
        job: LayoutJob::default(),
        gras: None,
        marque,
        retrait,
        liens: Vec::new(),
        decor: vue.map(decor_de_ligne).unwrap_or_default(),
    };
    // Chapeau (FR-139) : texte de 16 px sur des rangées plus hautes, couleur secondaire.
    let chapeau = mise.decor.chapeau;
    let ajuster = |mut f: TextFormat, e: &Effet| {
        if chapeau {
            f.font_id.size = styles_texte::TAILLE_CHAPEAU_RAPIDE * p.zoom;
            f.line_height = Some(styles_texte::hauteur_rangee(p, true));
            if e.couleur.is_none() {
                f.color = theme.texte_secondaire;
            }
        }
        f
    };
    match vue {
        Some(v) if v.genre == GenreLigne::Atomique => {
            let format = TextFormat {
                color: theme.texte_attenue,
                ..format_de_base(theme, p)
            };
            job.append(&libelle_atomique(v), 0.0, format);
        }
        Some(v) if !v.texte.is_empty() => {
            let liens = liens::trouver(v.texte);
            let morceaux = morceaux(v.texte, &v.portions, &liens, theme);
            // Second passage du gras : seulement sans vrai gras (Hack).
            if p.polices == Polices::Hack && morceaux.iter().any(|(_, _, e)| e.gras) {
                let mut gras = LayoutJob {
                    wrap: job.wrap.clone(),
                    ..Default::default()
                };
                for (a, b, e) in &morceaux {
                    let f = ajuster(e.format_gras(theme, p), e);
                    let f = if e.gras {
                        f
                    } else {
                        TextFormat {
                            color: Color32::TRANSPARENT,
                            ..f
                        }
                    };
                    gras.append(&texte_affiche(&v.texte[*a..*b], e), 0.0, f);
                }
                mise.gras = Some(gras);
            }
            for (a, b, e) in &morceaux {
                job.append(
                    &texte_affiche(&v.texte[*a..*b], e),
                    0.0,
                    ajuster(e.format(theme, p), e),
                );
            }
            mise.decor.codes = plages_code(v.texte, &morceaux);
            mise.liens = liens;
        }
        _ => job.append("", 0.0, ajuster(format_de_base(theme, p), &Effet::default())),
    }
    mise.job = job;
    mise
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mode::Mode;
    use crate::theme::Prereglage;

    fn theme() -> Theme {
        Prereglage::Sombre.theme(Mode::Rapide)
    }

    fn portion(start: i32, end: i32) -> StyleSpan {
        StyleSpan::nouvelle(start, end)
    }

    /// (texte, effet) de chaque morceau.
    fn decoupe(texte: &str, portions: &[StyleSpan]) -> Vec<(String, Effet)> {
        let t = theme();
        morceaux(texte, portions, &liens::trouver(texte), &t)
            .into_iter()
            .map(|(a, b, e)| (texte[a..b].to_owned(), e))
            .collect()
    }

    #[test]
    fn portions_chevauchantes() {
        let gras = StyleSpan {
            bold: true,
            ..portion(0, 6)
        };
        let rouge = StyleSpan {
            color_index: Some(3),
            underline: true,
            ..portion(3, 9)
        };
        let d = decoupe("abcdefghij", &[gras, rouge]);
        let textes: Vec<&str> = d.iter().map(|(t, _)| t.as_str()).collect();
        assert_eq!(textes, ["abc", "def", "ghi", "j"]);
        assert!(d[0].1.gras && d[0].1.couleur.is_none());
        assert_eq!(
            d[1].1,
            Effet {
                gras: true,
                souligne: true,
                couleur: Some(theme::palette(3)),
                ..Effet::default()
            }
        );
        assert_eq!(
            d[2].1,
            Effet {
                souligne: true,
                couleur: Some(theme::palette(3)),
                ..Effet::default()
            }
        );
        assert_eq!(d[3].1, Effet::default());
    }

    #[test]
    fn la_derniere_portion_l_emporte_pour_ce_qu_elle_fixe() {
        let a = StyleSpan {
            color_index: Some(1),
            strike: true,
            italic: true,
            ..portion(0, 4)
        };
        let b = StyleSpan {
            color_index: Some(2),
            underline: true,
            ..portion(0, 4)
        };
        let d = decoupe("abcd", &[a, b]);
        assert_eq!(
            d[0].1,
            Effet {
                couleur: Some(theme::palette(2)),
                souligne: true,
                barre: false,
                italique: true,
                ..Effet::default()
            }
        );
    }

    #[test]
    fn surligneur_sans_couleur_de_texte_texte_sombre() {
        let s = StyleSpan {
            highlight: Some(5),
            ..portion(0, 3)
        };
        let d = decoupe("abc", &[s]);
        assert_eq!(d[0].1.couleur, Some(theme::TEXTE_SURLIGNE));
        assert_eq!(d[0].1.fond, Some(theme::palette(5).gamma_multiply(0.85)));
        let avec = StyleSpan {
            highlight: Some(5),
            color_index: Some(7),
            ..portion(0, 3)
        };
        assert_eq!(decoupe("abc", &[avec])[0].1.couleur, Some(theme::palette(7)));
    }

    #[test]
    fn portions_hors_bornes_ignorees_ou_ramenees() {
        let d = decoupe(
            "abc",
            &[
                StyleSpan {
                    bold: true,
                    ..portion(5, 9)
                },
                StyleSpan {
                    italic: true,
                    ..portion(2, 2)
                },
                StyleSpan {
                    underline: true,
                    ..portion(-4, -1)
                },
                StyleSpan {
                    strike: true,
                    ..portion(1, 99)
                },
            ],
        );
        let textes: Vec<&str> = d.iter().map(|(t, _)| t.as_str()).collect();
        assert_eq!(textes, ["a", "bc"]);
        assert_eq!(d[0].1, Effet::default());
        assert_eq!(
            d[1].1,
            Effet {
                barre: true,
                ..Effet::default()
            }
        );
    }

    #[test]
    fn indices_utf16_avec_emojis() {
        // « 🎉 » compte deux unités UTF-16 : « gras » commence à l'unité 3.
        let texte = "🎉 gras é";
        let s = StyleSpan {
            bold: true,
            ..portion(3, 7)
        };
        let d = decoupe(texte, &[s]);
        let textes: Vec<&str> = d.iter().map(|(t, _)| t.as_str()).collect();
        assert_eq!(textes, ["🎉 ", "gras", " é"]);
        assert!(d[1].1.gras);
        // Une borne au milieu de l'émoji le prend en entier.
        let moitie = StyleSpan {
            italic: true,
            ..portion(1, 2)
        };
        let d = decoupe(texte, &[moitie]);
        assert_eq!(d[0].0, "🎉");
        assert!(d[0].1.italique);
        assert_eq!(octet_utf16(texte, 1, false), 0);
        assert_eq!(octet_utf16(texte, 1, true), 4);
        assert_eq!(octet_utf16(texte, 100, false), texte.len());
    }

    #[test]
    fn tailles_rendues_a_la_taille_normale() {
        let t = theme();
        let s = StyleSpan {
            size_step: 3,
            taille_pt: Some(20),
            bold: true,
            ..portion(0, 5)
        };
        let d = morceaux("Titre", &[s], &[], &t);
        let format = d[0].2.format(&t, Polices::Hack);
        assert_eq!(format.font_id.size, super::super::mesures::TAILLE_TEXTE);
        assert_eq!(format.line_height, Some(super::super::mesures::HAUTEUR_LIGNE));
        assert!(d[0].2.gras, "un titre s'affiche en gras");
    }

    #[test]
    fn liens_en_couleur_lien_sans_souligne() {
        let t = theme();
        let d = decoupe(
            "voir www.exemple.fr !",
            &[StyleSpan {
                strike: true,
                ..portion(0, 21)
            }],
        );
        let lien = d.iter().find(|(x, _)| x == "www.exemple.fr").map(|(_, e)| *e);
        assert_eq!(
            lien,
            Some(Effet {
                couleur: Some(t.lien),
                ..Effet::default()
            })
        );
        // Souligné par l'utilisateur (Ctrl+U) : il le reste.
        let d = decoupe(
            "voir www.exemple.fr !",
            &[StyleSpan {
                underline: true,
                ..portion(5, 19)
            }],
        );
        let lien = d.iter().find(|(x, _)| x == "www.exemple.fr").map(|(_, e)| *e);
        assert!(lien.is_some_and(|e| e.souligne && e.couleur == Some(t.lien)));
    }

    #[test]
    fn exposant_et_indice_plus_petits_sur_la_meme_rangee() {
        let t = theme();
        let normal = Effet::default().format(&t, Polices::Hack);
        let exposant = Effet {
            position: 1,
            ..Effet::default()
        };
        let indice = Effet {
            position: -1,
            ..Effet::default()
        };
        let (fe, fi) = (
            exposant.format(&t, Polices::Hack),
            indice.format(&t, Polices::Hack),
        );
        let petite = normal.font_id.size * super::super::vue_page::FACTEUR_POSITION;
        assert_eq!((fe.font_id.size, fi.font_id.size), (petite, petite));
        assert_eq!((fe.valign, fi.valign), (Align::TOP, Align::BOTTOM));
        assert_eq!(fe.line_height, normal.line_height);
        assert_eq!(fi.line_height, normal.line_height.map(|h| h - DESCENTE_INDICE));
        // Second passage du gras : même mise en page.
        let gras = Effet { gras: true, ..indice };
        let g = gras.format_gras(&t, Gabarit::from(Polices::Hack));
        assert_eq!(
            (g.font_id.size, g.valign, g.line_height),
            (petite, fi.valign, fi.line_height)
        );
    }
}
