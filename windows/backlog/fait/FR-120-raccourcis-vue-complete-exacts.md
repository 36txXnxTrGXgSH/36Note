# FR-120 — Raccourcis de la vue complète sans modificateur en trop
- Priorité : P3 · Jalon : M5 · Crates : note36-app · Dépend de : FR-119
- Taille : S

## Besoin
Le mode rapide n'accepte plus de modificateur en trop (`menus::consommer_exact`, FR-108 :
Ctrl+Maj+N ne fait pas Ctrl+N). La vue complète lit ses touches de FR-119 avec
`consume_shortcut` / `consume_key` d'egui, qui tolèrent Maj et Alt en trop : Alt+Maj+F ouvre
le menu Fichier, Alt+F6 vaut F6. Sans conflit aujourd'hui, mais la règle doit être la même
dans les deux vues avant qu'un autre raccourci n'utilise ces combinaisons.

## Critères d'acceptation
- [x] Alt+F/M/A/E (`vue_complete::MENUS`) et F6 / Maj+F6 (`vue_complete/panneaux.rs`) lus avec
      la règle exacte de `consommer_exact` (ou équivalent partagé).
- [x] Test : Alt+Maj+F n'ouvre aucun menu ; Alt+F6 et Ctrl+F6 ne changent pas de panneau ;
      les tests de FR-119 restent verts.

## Journal
- 2026-12-19 Review (FR-119) : créée, remarque mineure de la revue de FR-119.
- 2026-12-19 Dépile : livrée — Alt+lettre (`vue_complete/mod.rs`) et F6 / Maj+F6 (`panneaux.rs`) lus par `menus::consommer_exact` (rendu `pub(crate)`) ; tests `alt_maj_lettre_n_ouvre_aucun_menu` et `f6_avec_une_touche_en_trop_ne_change_pas_de_panneau` (en échec sur l'ancien code), commit 0d51ca0. `cargo fmt --check` et `clippy -D warnings` verts ; `cargo test --workspace` : 1252 réussis, 0 échec, 3 ignorés.
- 2026-12-19 Dépile : revue allégée par le décisionnaire (P3) — fiche passée directement dans fait/.
- 2026-12-19 Décisionnaire : même règle appliquée aux menus Alt+lettre du mode rapide (`menus.rs`, `consommer_exact`) ; fmt, clippy note36-app et 461 tests note36-app verts.
