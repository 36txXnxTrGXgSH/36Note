//! Journal des paniques (FR-093) : `36note-erreurs.log` dans le dossier des données
//! (`%APPDATA%\36Note`, ou `NOTE36_DONNEES`), et bandeau au lancement suivant.
//!
//! - Le crochet de panique écrit, **avant** le crochet par défaut (sortie d'erreur) puis l'arrêt
//!   ou le `catch_unwind` qui la rattrape : l'heure (UTC), la version, le fil, le lieu dans le
//!   code, le message et la pile d'appels.
//! - **Aucun contenu de note** : un message de panique peut citer une donnée (découpe d'une
//!   chaîne : « inside 'é' of `texte` », valeur d'un `unwrap`, opérandes d'une assertion). Seule
//!   la première ligne est gardée, tout passage entre guillemets ou accents graves qui n'est pas
//!   un simple nom de code est masqué, ce qui suit « value: » aussi, et le tout est borné.
//! - Un témoin `36note-erreurs.nouveau` est posé avec le journal ; au lancement suivant, il fait
//!   afficher un bandeau, et « OK » l'efface (le journal reste, pour un signalement).
//! - Le journal repart de zéro au-delà de 1 Mio.

use std::fmt::Write as _;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use egui::{Align2, Frame, Id, RichText, Vec2};

use crate::theme::Theme;

/// Nom du journal, dans le dossier des données.
pub const FICHIER: &str = "36note-erreurs.log";
/// Témoin « panique pas encore signalée ».
const TEMOIN: &str = "36note-erreurs.nouveau";
/// Taille au-delà de laquelle le journal repart de zéro.
const TAILLE_MAX: u64 = 1024 * 1024;
/// Longueur maximale d'un message gardé.
const MESSAGE_MAX: usize = 300;

/// Dossier des données, noté au lancement.
static DOSSIER: OnceLock<PathBuf> = OnceLock::new();
/// Bandeau à montrer (panique lors d'une utilisation précédente).
static AVIS: Mutex<Option<PathBuf>> = Mutex::new(None);

/// Installe le crochet de panique et lit le témoin du lancement précédent.
pub fn installer(dossier: Option<&Path>) {
    if let Some(d) = dossier {
        let _ = DOSSIER.set(d.to_owned());
        if let (Some(avis), Ok(mut a)) = (avis_au_lancement(d), AVIS.lock()) {
            *a = Some(avis);
        }
    }
    let precedent = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if let Some(d) = DOSSIER.get() {
            let message = info
                .payload()
                .downcast_ref::<&str>()
                .map(|s| (*s).to_owned())
                .or_else(|| info.payload().downcast_ref::<String>().cloned())
                .unwrap_or_default();
            let lieu = info
                .location()
                .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
                .unwrap_or_default();
            let fil = std::thread::current().name().unwrap_or("sans nom").to_owned();
            let pile = std::backtrace::Backtrace::force_capture().to_string();
            let _ = ecrire_rapport(
                d,
                &Rapport {
                    maintenant_ms: note36_core::magasin::maintenant_ms(),
                    fil: &fil,
                    lieu: &lieu,
                    message: &message,
                    pile: &pile,
                },
            );
        }
        precedent(info);
    }));
}

/// Ce qu'on écrit d'une panique.
pub struct Rapport<'a> {
    pub maintenant_ms: i64,
    pub fil: &'a str,
    pub lieu: &'a str,
    /// Message brut : il est assaini par [`message_sans_contenu`] avant d'être écrit.
    pub message: &'a str,
    pub pile: &'a str,
}

/// Ajoute `rapport` au journal de `dossier` et pose le témoin.
pub fn ecrire_rapport(dossier: &Path, rapport: &Rapport<'_>) -> std::io::Result<()> {
    std::fs::create_dir_all(dossier)?;
    let chemin = dossier.join(FICHIER);
    let trop_gros = std::fs::metadata(&chemin).is_ok_and(|m| m.len() > TAILLE_MAX);
    let mut texte = String::new();
    let date = note36_core::dates::DateLocale::depuis_epoch_ms(
        rapport.maintenant_ms,
        note36_core::dates::Fuseau::Utc,
    );
    let _ = writeln!(
        texte,
        "=== {} UTC — 36Note {} ===",
        date.jour_et_heure(),
        note36_core::VERSION
    );
    let _ = writeln!(texte, "Fil : {}", rapport.fil);
    let _ = writeln!(texte, "Lieu : {}", rapport.lieu);
    let _ = writeln!(texte, "Message : {}", message_sans_contenu(rapport.message));
    let _ = writeln!(texte, "Pile d’appels :\n{}\n", rapport.pile.trim_end());
    let mut fichier = std::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .append(!trop_gros)
        .truncate(trop_gros)
        .open(&chemin)?;
    fichier.write_all(texte.as_bytes())?;
    fichier.sync_all()?;
    std::fs::write(dossier.join(TEMOIN), b"")?;
    Ok(())
}

/// Un passage cité qui n'est qu'un nom de code (`Result::unwrap()`, `Err`, `None`) : gardé.
/// Un simple mot (« Azerty123 ») peut être le texte d'une note : seuls les chemins de code
/// (`::` ou `()`) et les variantes de `Result` / `Option` sont gardés (revue de FR-093).
fn nom_de_code(cite: &str) -> bool {
    let chemin = (cite.contains("::") || cite.contains("()"))
        && cite.len() <= 40
        && cite
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "_:()<>&[].".contains(c));
    chemin || matches!(cite, "Err" | "Ok" | "None" | "Some")
}

/// Message de panique sans donnée : première ligne, passages cités masqués sauf les noms de
/// code, rien après « value: », au plus [`MESSAGE_MAX`] caractères.
pub fn message_sans_contenu(message: &str) -> String {
    let premiere = message.lines().next().unwrap_or_default();
    let (premiere, coupe) = match premiere.find("value:") {
        Some(i) => (&premiere[..i + "value:".len()], true),
        None => (premiere, false),
    };
    // La bibliothèque standard cite en dernier la chaîne mal découpée, telle quelle : elle peut
    // contenir elle-même un accent grave, tout ce qui suit est donc du contenu.
    let (premiere, chaine_citee) = match premiere.find(" of `") {
        Some(i) => (&premiere[..i], true),
        None => (premiere, false),
    };
    let mut sortie = String::new();
    let mut reste = premiere;
    while let Some(debut) = reste.find(['`', '\'', '"']) {
        let guillemet = reste[debut..].chars().next().unwrap_or('`');
        sortie.push_str(&reste[..=debut]);
        let apres = &reste[debut + 1..];
        match apres.find(guillemet) {
            Some(fin) => {
                let cite = &apres[..fin];
                sortie.push_str(if nom_de_code(cite) { cite } else { "[masqué]" });
                sortie.push(guillemet);
                reste = &apres[fin + 1..];
            }
            None => {
                sortie.push_str("[masqué]");
                reste = "";
            }
        }
    }
    sortie.push_str(reste);
    if chaine_citee {
        sortie.push_str(" of `[masqué]`");
    } else if coupe {
        sortie.push_str(" [masqué]");
    }
    if sortie.chars().count() > MESSAGE_MAX {
        sortie = sortie.chars().take(MESSAGE_MAX).collect();
        sortie.push('…');
    }
    sortie
}

/// Chemin du journal si une panique d'une utilisation précédente n'a pas encore été signalée.
pub fn avis_au_lancement(dossier: &Path) -> Option<PathBuf> {
    dossier.join(TEMOIN).exists().then(|| dossier.join(FICHIER))
}

/// « OK » sur le bandeau : le témoin est effacé (le journal reste).
pub fn noter_avis_vu(dossier: &Path) {
    let _ = std::fs::remove_file(dossier.join(TEMOIN));
}

/// Texte du bandeau.
pub fn texte_avis(journal: &Path) -> String {
    format!(
        "36Note a rencontré une erreur interne lors de sa dernière utilisation. Le détail (sans \
         aucun contenu de note) est dans « {} ».",
        journal.display()
    )
}

/// Bandeau du lancement suivant une panique, dans les deux modes.
pub fn afficher_bandeau(ctx: &egui::Context, theme: &Theme) {
    let Some(journal) = AVIS.lock().ok().and_then(|a| a.clone()) else {
        return;
    };
    let mut vu = false;
    egui::Window::new("Erreur lors de la dernière utilisation")
        .id(Id::new("36note-erreurs-avis"))
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_TOP, Vec2::new(0.0, 48.0))
        .frame(
            Frame::window(&ctx.style())
                .fill(theme.fond_panneau)
                .stroke(egui::Stroke::new(1.0_f32, theme.avertissement)),
        )
        .show(ctx, |ui| {
            ui.set_max_width(440.0);
            ui.label(RichText::new(texte_avis(&journal)).color(theme.texte));
            ui.add_space(6.0);
            vu = ui.button("OK").clicked();
        });
    if vu {
        if let Some(d) = DOSSIER.get() {
            noter_avis_vu(d);
        }
        if let Ok(mut a) = AVIS.lock() {
            *a = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Dossier(PathBuf);

    impl Drop for Dossier {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn dossier(nom: &str) -> Dossier {
        let chemin = std::env::temp_dir().join(format!("36note-test-erreurs-{nom}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&chemin);
        std::fs::create_dir_all(&chemin).unwrap();
        Dossier(chemin)
    }

    #[test]
    fn messages_sans_aucun_contenu_de_note() {
        // Découpe d'une chaîne : std cite le texte.
        let m = message_sans_contenu(
            "byte index 9 is not a char boundary; it is inside 'é' (bytes 8..10) of `Liste secrète du marché`",
        );
        assert!(!m.contains("secrète") && !m.contains("'é'"), "{m}");
        assert!(m.starts_with("byte index 9 is not a char boundary"), "{m}");
        // unwrap : le type reste, la valeur part.
        let m = message_sans_contenu(
            "called `Result::unwrap()` on an `Err` value: Os { code: 5, message: \"Accès refusé\" }",
        );
        assert_eq!(m, "called `Result::unwrap()` on an `Err` value: [masqué]");
        // Assertion : les opérandes sont sur les lignes suivantes.
        let m =
            message_sans_contenu("assertion `left == right` failed\n  left: \"mot de passe\"\n right: \"x\"");
        assert_eq!(m, "assertion `[masqué]` failed");
        let m = message_sans_contenu("index out of bounds: the len is 3 but the index is 5");
        assert_eq!(m, "index out of bounds: the len is 3 but the index is 5");
        // Guillemet non fermé et longueur bornée.
        assert_eq!(
            message_sans_contenu("début \"Courses du samedi"),
            "début \"[masqué]"
        );
        assert!(message_sans_contenu(&"a".repeat(5000)).chars().count() <= MESSAGE_MAX + 1);
        // Une note d'un seul mot ASCII n'est pas un nom de code (revue de FR-093).
        let m = message_sans_contenu("byte index 20 is out of range of `Azerty123`");
        assert_eq!(m, "byte index 20 is out of range of `[masqué]`");
        let m = message_sans_contenu("valeur inattendue \"MotDePasse_2026\"");
        assert!(!m.contains("MotDePasse"), "{m}");
        // La note citée contient elle-même un accent grave ou une apostrophe.
        for message in [
            "byte index 40 is out of bounds of `Portail ` code 4521`",
            "byte index 9 is not a char boundary; it is inside 'é' (bytes 8..10) of `Clé' ` code 4521`",
        ] {
            let m = message_sans_contenu(message);
            assert!(!m.contains("4521") && m.starts_with("byte index"), "{m}");
        }
    }

    #[test]
    fn rapport_ecrit_puis_bandeau_une_fois() {
        let d = dossier("rapport");
        assert_eq!(avis_au_lancement(&d.0), None, "rien sans panique");
        let rapport = Rapport {
            maintenant_ms: 1_797_685_500_000,
            fil: "main",
            lieu: "crates/note36-app/src/exemple.rs:12:5",
            message: "slice of `Rendez-vous chez le notaire`",
            pile: "   0: note36::exemple\n   1: std::rt::lang_start",
        };
        ecrire_rapport(&d.0, &rapport).unwrap();
        ecrire_rapport(&d.0, &rapport).unwrap();
        let texte = std::fs::read_to_string(d.0.join(FICHIER)).unwrap();
        assert!(texte.starts_with(&format!(
            "=== 19/12/2026 13:05 UTC — 36Note {} ===",
            note36_core::VERSION
        )));
        for attendu in [
            "Fil : main",
            "Lieu : crates/note36-app/src/exemple.rs:12:5",
            "Pile d’appels :",
            "0: note36::exemple",
        ] {
            assert!(texte.contains(attendu), "{attendu}");
        }
        assert!(!texte.contains("notaire"), "aucun contenu de note");
        assert_eq!(texte.matches("=== ").count(), 2, "les rapports s'ajoutent");
        // Lancement suivant : bandeau, puis « OK » l'efface ; le journal reste.
        assert_eq!(avis_au_lancement(&d.0), Some(d.0.join(FICHIER)));
        assert!(texte_avis(&d.0.join(FICHIER)).contains(FICHIER));
        noter_avis_vu(&d.0);
        assert_eq!(avis_au_lancement(&d.0), None);
        assert!(d.0.join(FICHIER).exists());
    }

    #[test]
    fn journal_borne() {
        let d = dossier("borne");
        std::fs::write(d.0.join(FICHIER), vec![b'x'; (TAILLE_MAX + 1) as usize]).unwrap();
        let rapport = Rapport {
            maintenant_ms: 0,
            fil: "36note-ecriture",
            lieu: "",
            message: "",
            pile: "",
        };
        ecrire_rapport(&d.0, &rapport).unwrap();
        let taille = std::fs::metadata(d.0.join(FICHIER)).unwrap().len();
        assert!(taille < 1000, "repart de zéro au-delà de 1 Mio");
    }
}
