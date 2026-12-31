//! Ressources Windows de `36note.exe` (FR-091) : les deux icônes, dessinées par
//! `ressources/dessin_icones.rs` (index 0 : 36Note, index 1 : 36Note Rapide, pour le raccourci
//! rapide), et la ressource de version en français.

#[path = "ressources/dessin_icones.rs"]
mod dessin_icones;

use std::path::PathBuf;

use dessin_icones::{Icone, ico};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    // Bibliothèques liées au programme : cherchées dans le seul dossier système de Windows
    // (LOAD_LIBRARY_SEARCH_SYSTEM32), jamais à côté de l'exécutable (dossier des téléchargements,
    // clé USB).
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rustc-link-arg-bins=/DEPENDENTLOADFLAG:0x800");
    }
    println!("cargo:rerun-if-changed=ressources/dessin_icones.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let Some(sortie) = std::env::var_os("OUT_DIR").map(PathBuf::from) else {
        panic!("OUT_DIR absent : script lancé hors de Cargo");
    };
    let complete = sortie.join("36note.ico");
    let rapide = sortie.join("36note-rapide.ico");
    for (chemin, icone) in [(&complete, Icone::Complete), (&rapide, Icone::Rapide)] {
        if let Err(erreur) = std::fs::write(chemin, ico(icone)) {
            panic!("écriture de {} impossible : {erreur}", chemin.display());
        }
    }

    let mut ressources = winresource::WindowsResource::new();
    // Identifiants 1 et 2 : l'Explorateur les numérote 0 et 1 (« 36note.exe,1 » pour le mode
    // rapide).
    ressources.set_icon_with_id(&complete.to_string_lossy(), "1");
    ressources.set_icon_with_id(&rapide.to_string_lossy(), "2");
    ressources.set_language(0x040c); // français (France)
    ressources.set("ProductName", "36Note");
    ressources.set(
        "FileDescription",
        "36Note — notes chiffrées, vue complète et notes rapides",
    );
    ressources.set("InternalName", "36note");
    ressources.set("OriginalFilename", "36note.exe");
    ressources.set("LegalCopyright", "Tous droits réservés");
    compiler(&ressources);
}

/// Compile les ressources. En release, un échec arrête la compilation (un exécutable publié
/// sans icône ni version) ; en debug, il n'est qu'un avertissement (poste sans kit Windows).
fn compiler(ressources: &winresource::WindowsResource) {
    if let Err(erreur) = ressources.compile() {
        if std::env::var("PROFILE").as_deref() == Ok("release") {
            panic!("ressources Windows non compilées : {erreur}");
        }
        println!("cargo:warning=ressources Windows non compilées (icônes, version) : {erreur}");
    }
}
