//! Diagnostics du connecteur, **uniquement sur la sortie d'erreur** : la sortie standard est
//! réservée aux messages JSON-RPC (un client MCP lirait n'importe quelle autre ligne comme un
//! message et abandonnerait la session).

use std::fmt;

/// Écrit `36note-mcp : <message>` sur la sortie d'erreur. Une sortie d'erreur fermée n'est pas
/// une faute : le message est perdu, le serveur continue.
pub fn ecrire(message: fmt::Arguments<'_>) {
    // Sous `cargo test`, `eprintln!` est capturé par le banc d'essai (sortie lisible).
    #[cfg(test)]
    {
        eprintln!("{} : {message}", crate::NOM_SERVEUR);
    }
    #[cfg(not(test))]
    {
        use std::io::Write;
        let mut sortie = std::io::stderr().lock();
        let _ = writeln!(sortie, "{} : {message}", crate::NOM_SERVEUR);
    }
}

/// `journal!("format", arguments…)` : diagnostic sur la sortie d'erreur (voir [`ecrire`]).
#[macro_export]
macro_rules! journal {
    ($($argument:tt)*) => {
        $crate::journal::ecrire(format_args!($($argument)*))
    };
}
