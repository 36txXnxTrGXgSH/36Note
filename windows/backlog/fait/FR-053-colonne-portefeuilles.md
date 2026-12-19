# FR-053 — Vue complète : colonne des portefeuilles et barre de titre
- Priorité : P2
- Jalon : M3 · Crates : note36-app · Dépend de : FR-019, FR-025, FR-052
- Taille : M

## Besoin
Colonne de gauche : portefeuilles en couleur, nouveau portefeuille, sources de synchronisation et
leur état (cahier § 1.1, maquette).

## Critères d'acceptation
- [x] Colonne de 210 à 230 px, redimensionnable et repliable ; titre « PORTEFEUILLES ».
- [x] Chaque portefeuille : pastille 22 × 26 px de sa couleur (palette, `colorIndex`), nom, icône
      cadenas s'il est protégé ; sélection surlignée ; le portefeuille ouvert est mémorisé.
- [x] « Nouveau portefeuille » : nom + couleur. Menu contextuel : renommer, couleur, protéger
      (FR-066), supprimer (corbeille).
- [x] Bas de colonne « SOURCES DE SYNCHRO » : « Aucune source » jusqu'à FR-085.
- [x] Barre de titre (40 px) : fil d'Ariane « Portefeuille › Section › Page », sélecteur de mode,
      bouton « Synchroniser » (grisé jusqu'en M4), boutons de fenêtre ; menus de la vue complète
      (Fichier, Modifier, Affichage, Aide → Nouveautés) dans un bouton ☰.
- [x] Toutes les couleurs viennent du thème « complète » (FR-025).

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-19 Dépile : livrée — nouveau module `note36-app::vue_complete` (FR-053 à FR-055
  ensemble) : `portefeuilles.rs` (colonne `fondPanneau`, 210–230 points, largeur et repli
  retenus, pastille 22 × 26 de `palette(colorIndex)`, cadenas si `est_protege`, « Non classées »
  sans menu), menu contextuel commun aux dossiers (Renommer…, Couleur ▸ grille des 29 couleurs,
  Protéger… grisé « Bientôt disponible » jusqu'à FR-066, Supprimer… → corbeille après
  confirmation), « Nouveau portefeuille » (nom + couleur, une couleur non neutre proposée). Bas
  de colonne « SOURCES DE SYNCHRO » : FR-085/FR-109 étant livrées, c'est l'état réel des sources
  (`Synchronisation::etat_des_sources`, tiré de `colonne` sans rien changer à son contenu ; la
  colonne séparée de FR-109 ne s'affiche plus qu'en repli sans magasin). Barre de titre : fil
  d'Ariane « Portefeuille › Section › Page », « Synchroniser » grisé, menu ☰ (Fichier : Nouvelle
  page, Nouvelle section, Nouveau portefeuille…, Quitter ; Modifier : Renommer / Supprimer la
  page… ; Affichage : Replier les portefeuilles, Couleurs… ; Aide : Nouveautés). Mémoire dans
  `config.json` (`vueComplete` : portefeuille, section et page par portefeuille, largeur, repli ;
  `donnees_pc::MemoireVueComplete`, champs inconnus gardés, absente tant qu'elle ne retient rien).
  La page elle-même n'est qu'un aperçu en lecture (titre et texte des blocs) en attendant
  l'éditeur (FR-057). Tests : `vue_complete::tests` (11) + `donnees_pc` (1) ; note36-app entier (357 tests) vert sur HEAD + ce commit, dans un arbre de travail séparé ; vérifié à l'écran
  avec des notes inventées (`NOTE36_DONNEES`). Commit « FR-053, FR-054, FR-055 : vue complète —
  portefeuilles, onglets de sections, colonne des pages ».
- 2026-12-19 Review : ACCEPTÉE (avec FR-054 et FR-055, commit 4f63f45) — rejoué au commit d482fbe dans un worktree : fmt, clippy -D warnings, tests du workspace verts (`vue_complete::tests` 11, `donnees_pc` 1). Vérifié : largeurs 210–230 et repli retenus, pastille 22 × 26 de `palette(colorIndex)`, cadenas, mémoire `vueComplete` dans `config.json` (champs inconnus gardés), « Nouveau portefeuille » (nom + couleur), menu contextuel (Supprimer → corbeille après confirmation, Protéger grisé jusqu'à FR-066), état réel des sources en bas de colonne, fil d'Ariane et menu ☰, aucune couleur codée en dur. Remarques non bloquantes : « Synchroniser » reste grisé « Bientôt disponible » alors que la synchro de M4 existe (à brancher) ; `retenir` : après un échec d'écriture de `config.json`, le commentaire promet un nouvel essai qui n'a lieu qu'au prochain changement de la mémoire.
