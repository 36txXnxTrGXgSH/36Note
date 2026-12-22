# FR-142 — Insérer un tableau en note rapide avec la grille de la vue complète
- Priorité : P1 · Jalon : 0.1.5 · Crates : note36-app · Taille : S

## Besoin (utilisateur, 2026-12-22, capture de la grille « Tableau de 5 × 5 » + « Ligne d'en-tête »)
« Quand je crée un tableau en note rapide, je veux le même système que dans la vue complète. »

## Critères d'acceptation
- [x] Le bouton « Tableau » des notes rapides ouvre **la même grille** que le ruban de la vue
      complète (survol = taille « Tableau de L × C », clic = insertion, case « Ligne d'en-tête »,
      même rendu, mêmes limites, clavier), en réutilisant le même composant (pas de copie).
- [x] Insertion à la ligne du curseur, une étape d'annulation ; le curseur va dans la première cellule.
- [x] Tests par événements egui simulés ; fmt, clippy, tests verts (avec et sans `portable`).

## Journal
- 2026-12-22 Dépile : livrée — le bouton Tableau de la barre ouvre `ruban::grille` (même
  composant que le ruban, rendu partagé `ruban::bouton_icone`) : survol « Tableau de L × C »,
  clic, case « Ligne d'en-tête » gardée ; **clavier ajouté à la grille pour les deux vues**
  (première flèche = 1 × 1, flèches bornées à 10 × 10, Entrée insère, Échap ferme ; rouverte,
  elle repart sans taille). Insertion par `ActionRuban::Tableau` (`inserer_tableau_de`) : une
  étape d'annulation, curseur dans la première cellule. L'ancien 2 × 2 direct
  (`Action::Tableau`, `Edition::inserer_tableau`) est supprimé. Tests :
  `tests_barre_rapide.rs` (`grille_du_ruban_au_pointeur`, `grille_au_clavier`). Commit 988339f.
- 2026-12-22 Review : ACCEPTÉE — même composant que le ruban (`ruban::grille`, contenu partagé
  `ruban::contenu_grille` depuis la revue), une étape d'annulation, curseur dans la première
  cellule, clavier testé. Revue : la grille reste joignable quand la barre déborde (sous-menu
  « Tableau » du menu « » », case « Ligne d'en-tête » qui ne ferme rien, flèches + Entrée),
  test `le_menu_de_debordement_agit_comme_la_barre`.
