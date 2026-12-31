//! Compilation de `36note-installeur` (FR-130, D-056).
//!
//! 1. **Programmes embarqués** : si la variable de construction `NOTE36_BINAIRES` désigne un
//!    dossier contenant `36note.exe` et `36note-mcp.exe` (les versions release, construites
//!    avant), ils sont copiés dans `OUT_DIR` et la configuration `binaires_embarques` est posée :
//!    `src/charge.rs` les inclut alors par `include_bytes!`. Sans elle (construction de
//!    développement, `cargo test`), l'installeur compile sans eux et refuse d'installer en le
//!    disant. Aucun chemin du poste n'entre dans l'exécutable : seuls les octets sont inclus.
//! 2. **Ressources Windows** : l'icône de 36Note (le carnet, dessiné par
//!    `note36-app/ressources/dessin_icones.rs`, le même fichier que l'application), la
//!    ressource de version en français et un manifeste `asInvoker` (jamais de demande de droits
//!    d'administrateur, même si Windows devine un installeur d'après le nom « Setup »).

#[path = "../note36-app/ressources/dessin_icones.rs"]
mod dessin_icones;

use std::path::{Path, PathBuf};

use dessin_icones::{Icone, ico};

/// Variable de construction : dossier des deux programmes release à embarquer.
const VARIABLE_BINAIRES: &str = "NOTE36_BINAIRES";

/// Les deux programmes embarqués, sous leur nom installé.
const PROGRAMMES: [&str; 2] = ["36note.exe", "36note-mcp.exe"];

const MANIFESTE: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3">
    <security>
      <requestedPrivileges>
        <requestedExecutionLevel level="asInvoker" uiAccess="false"/>
      </requestedPrivileges>
    </security>
  </trustInfo>
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1">
    <application>
      <supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/>
    </application>
  </compatibility>
</assembly>
"#;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    // Bibliothèques liées au programme : cherchées dans le seul dossier système de Windows
    // (LOAD_LIBRARY_SEARCH_SYSTEM32), jamais à côté de l'exécutable (dossier des téléchargements,
    // clé USB).
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rustc-link-arg-bins=/DEPENDENTLOADFLAG:0x800");
    }
    println!("cargo:rerun-if-changed=../note36-app/ressources/dessin_icones.rs");
    println!("cargo:rerun-if-env-changed={VARIABLE_BINAIRES}");
    println!("cargo::rustc-check-cfg=cfg(binaires_embarques)");
    let Some(sortie) = std::env::var_os("OUT_DIR").map(PathBuf::from) else {
        panic!("OUT_DIR absent : script lancé hors de Cargo");
    };
    embarquer(&sortie);
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        ressources(&sortie);
    }
}

/// Copie les deux programmes de `NOTE36_BINAIRES` dans `OUT_DIR` et pose `binaires_embarques`.
fn embarquer(sortie: &Path) {
    let Some(dossier) = std::env::var_os(VARIABLE_BINAIRES).filter(|v| !v.is_empty()) else {
        if std::env::var("PROFILE").as_deref() == Ok("release") {
            println!(
                "cargo:warning={VARIABLE_BINAIRES} absente : installeur construit sans les programmes (il refusera d'installer)"
            );
        }
        return;
    };
    let dossier = PathBuf::from(dossier);
    for nom in PROGRAMMES {
        let source = dossier.join(nom);
        println!("cargo:rerun-if-changed={}", source.display());
        if let Err(erreur) = std::fs::copy(&source, sortie.join(nom)) {
            panic!(
                "{VARIABLE_BINAIRES} : « {nom} » illisible dans le dossier indiqué ({erreur}) ; construisez d'abord 36note et 36note-mcp en release"
            );
        }
    }
    println!("cargo::rustc-cfg=binaires_embarques");
}

/// Icône, version et manifeste de l'exécutable.
fn ressources(sortie: &Path) {
    let icone = sortie.join("36note-installeur.ico");
    if let Err(erreur) = std::fs::write(&icone, ico(Icone::Complete)) {
        panic!("écriture de {} impossible : {erreur}", icone.display());
    }
    let mut ressources = winresource::WindowsResource::new();
    ressources.set_icon_with_id(&icone.to_string_lossy(), "1");
    ressources.set_language(0x040c); // français (France)
    ressources.set("ProductName", "36Note");
    ressources.set("FileDescription", "Installation de 36Note");
    ressources.set("InternalName", "36note-installeur");
    ressources.set("OriginalFilename", "36Note-Setup.exe");
    ressources.set("LegalCopyright", "Tous droits réservés");
    ressources.set_manifest(MANIFESTE);
    // En release, un échec arrête la compilation (un installeur publié sans icône ni manifeste) ;
    // en debug, simple avertissement (poste sans kit Windows).
    if let Err(erreur) = ressources.compile() {
        if std::env::var("PROFILE").as_deref() == Ok("release") {
            panic!("ressources Windows non compilées : {erreur}");
        }
        println!("cargo:warning=ressources Windows non compilées (icône, version, manifeste) : {erreur}");
    }
}
