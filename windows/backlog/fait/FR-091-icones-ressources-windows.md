# FR-091 — Icônes et ressources Windows
- Priorité : P2
- Jalon : M5 · Crates : note36-app, note36-ia · Dépend de : FR-018
- Taille : S

## Besoin
Deux raccourcis, deux icônes reconnaissables (« 36Note » et « 36Note Rapide »), et des exécutables
qui disent ce qu'ils sont.

## Critères d'acceptation
- [x] Deux icônes `.ico` créées pour le projet (aucune image tierce) : carnet bleu (`#aab8ff`) pour
      36Note, éclair jaune (`#f2c96b`) pour 36Note Rapide ; tailles 16, 24, 32, 48 et 256 px.
- [x] `36note.exe` embarque les deux icônes (index 0 et 1, pour que le raccourci rapide pointe sur
      l'index 1) et une ressource de version (nom du produit, description française, version de
      l'espace de travail) via `winresource` en dépendance de compilation.
- [x] Icône de la fenêtre et de la barre des tâches selon le mode (FR-018).
- [x] `36note-mcp.exe` porte une ressource de version.
- [x] Vérification notée : propriétés du fichier dans l'Explorateur, icônes nettes à 100 % et 200 %.

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-14 Dépile : livrée — icônes dessinées par le code (`crates/note36-app/ressources/dessin_icones.rs`,
  distance signée, 16/24/32/48/256 px, BMP 32 bits avec alpha) et générées à chaque compilation
  par `build.rs` ; `winresource` 0.1.34 en dépendance de compilation (`note36-app`, `note36-ia`) ;
  icône de fenêtre selon le mode (`icone_fenetre::pour`, `with_icon` + `ViewportCommand::Icon`) ;
  3 tests (couleurs de la maquette, fond transparent, `.ico` bien formé). Vérification sur
  `target/debug` : `VersionInfo` de `36note.exe` = « 36Note — notes chiffrées, vue complète et
  notes rapides », 0.1.0, Français (France) ; `36note-mcp.exe` = « 36Note — connecteur MCP pour IA
  locales », 0.1.0 ; `ExtractIconEx` : 2 icônes dans `36note.exe` (0 carnet, 1 éclair), aucune
  dans `36note-mcp.exe` (version seule, voulu) ; rendus Windows (`LoadImage`) 16, 32, 48 et 256 px
  nets. Reste à regarder à la main : onglet Détails des Propriétés dans l'Explorateur et
  affichage à 200 % (la taille 256 et 48 couvrent les grandes icônes) ;
  commit « FR-091 : Icônes et ressources Windows ».
- 2026-12-14 Review : ACCEPTÉE — rejoué sur 0f21dbd (clippy -D warnings et cargo test --workspace verts) ; le commit 7bd2657 compile seul (`cargo check --workspace --all-targets`). Icônes dessinées par le code (`ressources/dessin_icones.rs`, distance signée, aucun fichier image lu), générées dans `OUT_DIR` ; ids 1 et 2 → index 0 et 1 ; ressource de version française (0x040c, version du paquet) pour `36note.exe` et `36note-mcp.exe` ; échec de `winresource` bloquant seulement quand `PROFILE` = release (avertissement en debug) ; `winresource` validée par D-013. Restent manuels (non bloquants, consigne) : onglet Détails de l'Explorateur, affichage à 200 %.
