//! Markdown : export identique à celui d'Android (`data/exchange/Exporter.kt` :
//! `blocksToMarkdown`, `noteToMarkdown`, `folderToMarkdown`), plus une variante enrichie pour
//! le connecteur IA ; import d'un texte Markdown ou brut (`MarkdownImporter.kt`, FR-067).

mod emphase;
mod enrichi;
mod export;
mod import;

#[cfg(test)]
mod tests;

pub use export::{
    MiseEnForme, blocs_vers_markdown, blocs_vers_markdown_en, dossier_vers_markdown,
    dossier_vers_markdown_en, note_vers_markdown, note_vers_markdown_en,
};
pub use import::{NoteLue, bloc_de_titre, importer_markdown, note_depuis_texte};
