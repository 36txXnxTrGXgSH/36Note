//! Mesures de l'interface compacte des notes rapides (cahier des charges § 1.2, DÉCIDÉ ;
//! maquette).

/// Hauteur de la barre d'état (FR-040).
pub const BARRE_ETAT: f32 = 22.0;

/// Taille du texte de la zone de rédaction (police à chasse fixe).
pub const TAILLE_TEXTE: f32 = 14.0;
/// Hauteur d'une ligne (rangée affichée) de la zone de rédaction.
pub const HAUTEUR_LIGNE: f32 = 22.0;
/// Taille des numéros de ligne.
pub const TAILLE_NUMEROS: f32 = 12.0;

/// Largeur minimale de la marge des numéros.
pub const MARGE_MIN: f32 = 40.0;
/// Espace de chaque côté des numéros dans la marge.
pub const MARGE_NUMEROS_BORD: f32 = 8.0;
/// Bordure droite de la marge.
pub const MARGE_BORDURE: f32 = 1.0;
/// Marge intérieure à gauche du texte.
pub const INTERIEUR_GAUCHE: f32 = 12.0;
/// Marge intérieure en haut du texte.
pub const INTERIEUR_HAUT: f32 = 6.0;
/// Marge intérieure à droite et en bas (le texte ne colle pas au bord).
pub const INTERIEUR_DROITE: f32 = 12.0;

/// Nombre de chiffres du plus grand numéro de ligne (au moins 1).
pub fn chiffres(nb_lignes: usize) -> usize {
    nb_lignes.max(1).to_string().len()
}

/// Largeur de la marge des numéros : 40 px au minimum, élargie dès que les numéros ont 4
/// chiffres (`largeur_chiffre` : avance d'un chiffre à 12 px dans la police à chasse fixe).
pub fn largeur_marge(nb_lignes: usize, largeur_chiffre: f32) -> f32 {
    let necessaire = chiffres(nb_lignes).max(3) as f32 * largeur_chiffre + 2.0 * MARGE_NUMEROS_BORD;
    necessaire.max(MARGE_MIN).ceil()
}

/// Nombre de rangées estimé d'une ligne de `caracteres` caractères, avant toute mise en page :
/// sert à placer les lignes hors de la vue (seules les lignes visibles sont mises en page).
pub fn rangees_estimees(caracteres: usize, largeur_caractere: f32, largeur_texte: Option<f32>) -> usize {
    match largeur_texte {
        Some(largeur) if largeur > largeur_caractere && largeur_caractere > 0.0 => {
            let par_rangee = (largeur / largeur_caractere).floor().max(1.0) as usize;
            caracteres.div_ceil(par_rangee).max(1)
        }
        _ => 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mesures_de_la_maquette() {
        // Barres de titre et d'outils : constantes de leurs modules (FR-019, FR-090).
        let titre = crate::barre_titre::dimensions(crate::mode::Mode::Rapide).hauteur;
        let outils = crate::barre_outils_rapide::HAUTEUR;
        assert_eq!((titre, outils, BARRE_ETAT), (32.0, 28.0, 22.0));
        assert_eq!((TAILLE_TEXTE, HAUTEUR_LIGNE, TAILLE_NUMEROS), (14.0, 22.0, 12.0));
        assert_eq!((INTERIEUR_GAUCHE, INTERIEUR_HAUT), (12.0, 6.0));
    }

    #[test]
    fn marge_elargie_des_4_chiffres() {
        // Hack à 12 px : environ 7,2 px par chiffre.
        let chiffre = 7.2;
        assert_eq!(largeur_marge(1, chiffre), 40.0);
        assert_eq!(largeur_marge(999, chiffre), 40.0);
        assert!(largeur_marge(1000, chiffre) > 40.0);
        assert!(largeur_marge(10_000, chiffre) > largeur_marge(1000, chiffre));
        assert_eq!(chiffres(0), 1);
        assert_eq!(chiffres(5000), 4);
    }

    #[test]
    fn estimation_des_rangees() {
        assert_eq!(rangees_estimees(0, 8.0, Some(80.0)), 1);
        assert_eq!(rangees_estimees(10, 8.0, Some(80.0)), 1);
        assert_eq!(rangees_estimees(11, 8.0, Some(80.0)), 2);
        assert_eq!(
            rangees_estimees(500, 8.0, None),
            1,
            "sans retour à la ligne : une rangée"
        );
    }
}
