//! Ressource de version de `36note-mcp.exe` (FR-091), en français.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let mut ressources = winresource::WindowsResource::new();
    ressources.set_language(0x040c); // français (France)
    ressources.set("ProductName", "36Note");
    ressources.set("FileDescription", "36Note — connecteur MCP pour IA locales");
    ressources.set("InternalName", "36note-mcp");
    ressources.set("OriginalFilename", "36note-mcp.exe");
    ressources.set("LegalCopyright", "Tous droits réservés");
    // En release, un échec arrête la compilation ; en debug, simple avertissement.
    if let Err(erreur) = ressources.compile() {
        if std::env::var("PROFILE").as_deref() == Ok("release") {
            panic!("ressources Windows non compilées : {erreur}");
        }
        println!("cargo:warning=ressource de version non compilée : {erreur}");
    }
}
