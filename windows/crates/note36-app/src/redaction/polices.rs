//! Polices de la zone de rédaction (D-027) : Consolas, chargée au démarrage depuis le dossier des
//! polices de Windows (`%WINDIR%\Fonts`), en normal, gras, italique et gras italique — rien n'est
//! téléchargé ni embarqué. Si l'un des quatre fichiers manque, repli entier sur Hack (police à
//! chasse fixe d'egui) avec gras et italique synthétiques (`mise_en_forme`) : mêler deux polices
//! dont les chasses diffèrent décalerait les colonnes.
//!
//! Le choix fait au démarrage est rangé dans le contexte egui ([`courantes`]) : toute zone de
//! rédaction, quel que soit l'onglet qui la porte, le retrouve sans réglage.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use egui::epaint::text::{FontData, FontDefinitions};
use egui::{Context, FontFamily, Id};

/// Polices en usage.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Polices {
    /// Hack (embarquée par egui), gras et italique synthétiques.
    #[default]
    Hack,
    /// Consolas en quatre styles, lue dans les polices de Windows.
    Consolas,
}

/// Fichiers de Consolas et nom de chaque style dans les définitions egui (normal, gras,
/// italique, gras italique).
const CONSOLAS: [(&str, &str); 4] = [
    ("consola.ttf", "36note-consolas"),
    ("consolab.ttf", "36note-consolas-gras"),
    ("consolai.ttf", "36note-consolas-italique"),
    ("consolaz.ttf", "36note-consolas-gras-italique"),
];

/// Dossier des polices de Windows (`%WINDIR%\Fonts`, à défaut `%SystemRoot%\Fonts`).
pub fn dossier_systeme() -> Option<PathBuf> {
    std::env::var_os("WINDIR")
        .or_else(|| std::env::var_os("SystemRoot"))
        .map(|w| PathBuf::from(w).join("Fonts"))
}

/// Lit les quatre fichiers de Consolas ; `None` si l'un manque, se lit mal, est démesuré ou
/// n'est pas une police qu'egui sait lire (il paniquerait : `WINDIR` peut désigner un autre
/// dossier, FR-135).
pub fn lire(dossier: &Path) -> Option<[Vec<u8>; 4]> {
    use crate::polices_secours::{TAILLE_MAX, face_utilisable, lire_police};
    let lire_un =
        |nom: &str| lire_police(&dossier.join(nom), TAILLE_MAX).filter(|o| face_utilisable(o, 0).is_some());
    Some([
        lire_un(CONSOLAS[0].0)?,
        lire_un(CONSOLAS[1].0)?,
        lire_un(CONSOLAS[2].0)?,
        lire_un(CONSOLAS[3].0)?,
    ])
}

/// Famille egui d'un style de Consolas.
fn famille_consolas(gras: bool, italique: bool) -> FontFamily {
    let i = usize::from(gras) + 2 * usize::from(italique);
    FontFamily::Name(Arc::from(CONSOLAS[i].1))
}

/// Famille de la police du texte pour un style ; avec Hack, toujours la chasse fixe d'egui (le
/// style est alors synthétique).
pub fn famille(polices: Polices, gras: bool, italique: bool) -> FontFamily {
    match polices {
        Polices::Hack => FontFamily::Monospace,
        Polices::Consolas => famille_consolas(gras, italique),
    }
}

/// Définitions egui par défaut, plus une famille par style de Consolas ; les glyphes absents
/// de Consolas (émojis…) viennent des polices de la chasse fixe d'egui.
pub fn definitions(fichiers: [Vec<u8>; 4]) -> FontDefinitions {
    let mut defs = FontDefinitions::default();
    let secours = defs
        .families
        .get(&FontFamily::Monospace)
        .cloned()
        .unwrap_or_default();
    for (i, octets) in fichiers.into_iter().enumerate() {
        let nom = CONSOLAS[i].1;
        defs.font_data
            .insert(nom.to_owned(), Arc::new(FontData::from_owned(octets)));
        let mut liste = vec![nom.to_owned()];
        liste.extend(secours.iter().cloned());
        defs.families.insert(FontFamily::Name(Arc::from(nom)), liste);
    }
    defs
}

fn cle() -> Id {
    Id::new("36note-polices-redaction")
}

/// Installe Consolas si ses quatre fichiers sont dans `dossier` ; rend les polices retenues.
pub fn installer_depuis(ctx: &Context, dossier: Option<&Path>) -> Polices {
    let polices = match dossier.and_then(lire) {
        Some(fichiers) => {
            // Les polices de secours déjà chargées restent à la fin des familles (FR-135).
            crate::polices_secours::poser_base(ctx, definitions(fichiers));
            Polices::Consolas
        }
        None => Polices::Hack,
    };
    ctx.data_mut(|d| d.insert_temp(cle(), polices));
    polices
}

/// Installe les polices au démarrage (dossier des polices de Windows).
pub fn installer(ctx: &Context) -> Polices {
    installer_depuis(ctx, dossier_systeme().as_deref())
}

/// Polices installées dans ce contexte (Hack si rien ne l'a été).
pub fn courantes(ctx: &Context) -> Polices {
    ctx.data(|d| d.get_temp(cle())).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::redaction::mesures::HAUTEUR_LIGNE;
    use crate::redaction::rendu;
    use egui::RawInput;
    use egui::text::{LayoutJob, TextFormat};

    /// Contexte egui dont les polices sont prêtes (elles s'appliquent à l'image suivante).
    fn contexte(dossier: Option<&Path>) -> (Context, Polices) {
        let ctx = Context::default();
        let p = installer_depuis(&ctx, dossier);
        let _ = ctx.run(RawInput::default(), |_| {});
        (ctx, p)
    }

    /// Revue FR-135 : quatre fichiers de Consolas qui ne sont pas des polices (dossier `WINDIR`
    /// détourné) — repli sur Hack ; avant, egui paniquait à l'image suivante.
    #[test]
    fn repli_sur_hack_si_consolas_illisible() {
        let dossier =
            std::env::temp_dir().join(format!("36note-test-consolas-abimee-{}", std::process::id()));
        std::fs::create_dir_all(&dossier).unwrap();
        for (fichier, _) in CONSOLAS {
            std::fs::write(dossier.join(fichier), b"pas une police, mais pas vide").unwrap();
        }
        assert!(lire(&dossier).is_none());
        let (ctx, p) = contexte(Some(&dossier));
        assert_eq!((p, courantes(&ctx)), (Polices::Hack, Polices::Hack));
        let _ = std::fs::remove_dir_all(&dossier);
    }

    #[test]
    fn repli_sur_hack_si_un_fichier_manque() {
        let vide = std::env::temp_dir().join("36note-test-polices-absentes");
        let (ctx, p) = contexte(Some(&vide));
        assert_eq!(p, Polices::Hack);
        assert_eq!(courantes(&ctx), Polices::Hack);
        assert_eq!(famille(p, true, true), FontFamily::Monospace);
        let (ctx, p) = contexte(None);
        assert_eq!((p, courantes(&ctx)), (Polices::Hack, Polices::Hack));
    }

    #[test]
    fn styles_de_consolas() {
        assert_eq!(
            famille(Polices::Consolas, false, false),
            FontFamily::Name(Arc::from("36note-consolas"))
        );
        assert_eq!(
            famille(Polices::Consolas, true, false),
            FontFamily::Name(Arc::from("36note-consolas-gras"))
        );
        assert_eq!(
            famille(Polices::Consolas, false, true),
            FontFamily::Name(Arc::from("36note-consolas-italique"))
        );
        assert_eq!(
            famille(Polices::Consolas, true, true),
            FontFamily::Name(Arc::from("36note-consolas-gras-italique"))
        );
    }

    /// Hauteur de la première rangée d'un texte dans une police.
    fn hauteur(ctx: &Context, police: egui::FontId) -> f32 {
        let mut job = LayoutJob::default();
        let format = TextFormat {
            font_id: police,
            line_height: Some(HAUTEUR_LIGNE),
            valign: egui::Align::Center,
            ..Default::default()
        };
        job.append("Été ŒUVRE 🎉 gjpq", 0.0, format);
        let galley = ctx.fonts(|f| f.layout_job(job));
        galley.rows.first().map_or(0.0, |r| r.rect().height())
    }

    #[test]
    fn rangees_de_22_px_avec_les_deux_polices() {
        let (hack, _) = contexte(None);
        let h = hauteur(&hack, rendu::police(Polices::Hack));
        assert!((h - 22.0).abs() <= 0.5, "Hack : {h}");
        let Some(dossier) = dossier_systeme().filter(|d| lire(d).is_some()) else {
            eprintln!("Consolas absente de ce poste : seul le repli est vérifié");
            return;
        };
        let (ctx, p) = contexte(Some(&dossier));
        assert_eq!(p, Polices::Consolas);
        let mut avances = Vec::new();
        for (gras, italique) in [(false, false), (true, false), (false, true), (true, true)] {
            let police = rendu::police_style(p, gras, italique);
            let h = hauteur(&ctx, police.clone());
            assert!((h - 22.0).abs() <= 0.5, "Consolas {gras}/{italique} : {h}");
            avances.push(ctx.fonts(|f| rendu::avance(f, &police)));
        }
        assert!(
            avances.iter().all(|a| (a - avances[0]).abs() < 0.01),
            "même chasse : {avances:?}"
        );
        // Avances brutes (avant l'arrondi au pixel de la mise en page) : Consolas ≠ Hack.
        let brute = |c: &Context, p: Polices| c.fonts(|f| f.glyph_width(&rendu::police(p), '0'));
        let (consolas, hack_brute) = (brute(&ctx, Polices::Consolas), brute(&hack, Polices::Hack));
        assert!(
            (consolas - hack_brute).abs() > 0.1,
            "Consolas est bien employée : {consolas} / {hack_brute}"
        );
    }
}
