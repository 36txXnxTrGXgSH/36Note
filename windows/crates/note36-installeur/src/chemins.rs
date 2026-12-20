//! Comparaison de chemins sans tenir compte de la casse (règle de `note36-core`,
//! `cle_de_comparaison`), y compris pour un chemin qui n'existe pas encore : son plus proche
//! parent existant est rendu canonique, le reste est ajouté tel quel.

use std::path::{Path, PathBuf};

use note36_core::magasin::cle_de_comparaison;

/// Clé de comparaison de `chemin` : minuscules, sans `\\?\`, sans `\` final, parent existant
/// rendu canonique (lien, jonction, nom court).
pub fn cle(chemin: &Path) -> String {
    let mut existant: PathBuf = chemin.to_path_buf();
    let mut reste: Vec<std::ffi::OsString> = Vec::new();
    while !existant.exists() {
        let (Some(nom), Some(parent)) = (existant.file_name(), existant.parent()) else {
            break;
        };
        reste.push(nom.to_owned());
        existant = parent.to_path_buf();
    }
    let mut cle = cle_de_comparaison(&existant);
    for nom in reste.iter().rev() {
        cle.push('\\');
        cle.push_str(&nom.to_string_lossy().to_lowercase());
    }
    cle
}

/// Vrai si `chemin` est `dossier` ou se trouve dedans.
pub fn dedans(chemin: &Path, dossier: &Path) -> bool {
    let c = cle(chemin);
    let d = cle(dossier);
    c == d || c.starts_with(&format!("{}\\", d.trim_end_matches('\\')))
}

/// Vrai si l'un des deux dossiers contient l'autre (ou s'ils sont le même).
pub fn se_touchent(a: &Path, b: &Path) -> bool {
    dedans(a, b) || dedans(b, a)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dedans_sans_casse_et_sans_faux_prefixe() {
        let racine = std::env::temp_dir();
        let a = racine.join("Essai-Chemins").join("36Note");
        assert!(dedans(&a.join("36note.exe"), &a));
        assert!(dedans(&a, &a));
        let majuscules = PathBuf::from(a.to_string_lossy().to_uppercase());
        assert!(dedans(&majuscules, &a));
        // « 36Note.ancien » n'est pas dans « 36Note ».
        assert!(!dedans(&racine.join("Essai-Chemins").join("36Note.ancien"), &a));
        assert!(se_touchent(&a, &racine.join("Essai-Chemins")));
        assert!(!se_touchent(&a, &racine.join("Autre")));
    }

    #[test]
    fn chemin_inexistant_sous_un_parent_existant() {
        let racine = std::env::temp_dir();
        let inexistant = racine.join("n-existe-pas-36note").join("Programmes");
        assert!(cle(&inexistant).ends_with(r"\n-existe-pas-36note\programmes"));
        assert!(dedans(&inexistant, &racine));
    }
}
