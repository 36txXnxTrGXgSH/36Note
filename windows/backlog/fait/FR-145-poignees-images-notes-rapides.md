# FR-145 — Réduire / agrandir une image en note rapide
- Priorité : P1 · Jalon : 0.1.5 · Crates : note36-app · Taille : S

## Besoin (utilisateur, 2026-12-22)
« Je ne peux plus réduire / agrandir mon image en note rapide. »

## Critères d'acceptation
- [x] Une image choisie en note rapide montre les **poignées d'angle** de la vue complète
      (FR-126, même composant) : glisser = redimensionner en gardant le rapport, jusqu'à 4 × la
      taille d'origine (D-062) ; double-clic = taille d'origine ↔ automatique ; `largeurPc`
      enregistré, une étape d'annulation.
- [x] Aussi pour une image de cellule (FR-141), bornée/élargissant la colonne. → livré avec
      FR-141 (voir son journal).
- [x] Défilement horizontal quand l'image dépasse ; clic et sélection du texte autour intacts.
- [x] Tests par événements egui simulés ; fmt, clippy, tests verts.

## Journal
- 2026-12-22 Feature request : créée.
- 2026-12-22 Dépile : livrée — `gestes_sur_l_image` (FR-126) sert les deux modes : choisir,
  six poignées (aperçu en direct, `largeurPc` au relâchement en une étape, Échap abandonne,
  borne 4 × l'origine ou la largeur du texte), double-clic origine ↔ automatique, déplacement
  au glisser, Ctrl+Maj+→ / ←, Alt+↑ / ↓ (`touche_image` dans les deux modes). Le titre (D-001)
  reste la première ligne (`deplacer_atomique`, `montrer_deplacement`). Aucune écriture de
  l'onglet pendant un glisser (`Contenu::echeance`). Cause du clic droit muet (FR-146) : le widget
  de l'image (`Images::afficher`, `Sense::click`) prenait le clic avant la zone ; le corps de
  l'image, posé par-dessus, le reçoit. 5 tests par événements egui simulés
  (`onglets/images_rapides/tests.rs`, horloge simulée), qui échouent sans le correctif. Commit
  653982d.
- 2026-12-22 Dépile (FR-141) : poignées des coins aussi sur une image de cellule
  (`redaction/images_cellules.rs`, `GesteCellule`) : même calcul (`largeur_tiree`), mêmes bornes,
  Échap abandonne, `largeurPc` au relâchement en une étape ; une taille choisie élargit la
  colonne (`Grille::avec_images`). Test `poignee_et_menu_d_une_image_de_cellule`.
- 2026-12-22 Review : ACCEPTÉE — même composant que la vue complète, titre jamais dépassé
  (Alt+↑ et glisser), aucune écriture pendant un glisser, clic et sélection du texte autour
  vérifiés par les essais d'événements (`echap_abandonne_et_le_texte_autour_reste_cliquable`).
  Correction de la revue de FR-141 : l'image d'une cellule sans texte ne laisse plus de bande
  vide au-dessus.
