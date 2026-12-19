# FR-061 — Tableaux dans la vue complète
- Priorité : P2
- Jalon : M3 · Crates : note36-app · Dépend de : FR-027, FR-060
- Taille : M

## Besoin
Tableaux : insertion, tri, sélection et mise en forme de cellules (cahier § 1.4).

## Critères d'acceptation
- [x] Grille éditable ; sélection de cellules à la souris (rectangle, Maj+clic) et au clavier
      (Maj+flèches).
- [x] Mise en forme des cellules choisies : une seule décision pour toutes (règle de
      `WebApi.styleCellules` : si toutes sont déjà en gras, on retire, sinon on pose partout).
- [x] Insérer / supprimer lignes et colonnes ; tri par colonne (clic sur l'en-tête, ▲▼) ; ligne
      d'en-tête activable.
- [x] Largeur des colonnes automatique ; défilement horizontal pour un tableau large.
- [x] Bornes 5 000 × 100.

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-19 Dépile : prise en charge.
- 2026-12-19 Dépile : livrée. `redaction/tableau_page.rs` (sélection de cellules à la souris :
  glisser, Maj+clic ; au clavier : Maj+flèches, Ctrl+A ; Suppr, frappe, Entrée / F2), mise en
  forme des cellules choisies ou de la cellule en saisie (ruban, Ctrl+B / I / U) par
  `copie_tableau::styler_cellules` (une seule décision, règle de `WebApi.styleCellules`), tri
  par les flèches ▲▼ de l'en-tête (croissant puis décroissant), case « Ligne d'en-tête » au
  menu contextuel (insérer / supprimer lignes et colonnes : menu de FR-036), colonnes à leur
  largeur naturelle et défilement horizontal propre aux tableaux larges (barre, Maj+molette,
  la saisie suit sa cellule), bornes 5 000 × 100 (`copie_tableau`, `tableau::LIGNES_MAX`).
  Le mode rapide est inchangé. Tests : `tableau_page::tests` (4), `page::tests::
  glisser_choisit_des_cellules_et_maj_clic_etend` (glisser, Maj+clic, Ctrl+C, clic de tri),
  `ruban_met_en_forme_la_cellule_en_saisie`, `ruban::tests::paragraphe_numeros_alignement_et_tableau`.
  Clippy du workspace et `cargo test --workspace` verts ; application lancée trois secondes sur
  un dossier jetable.
- 2026-12-19 Dépile : commit a872189.
- 2026-12-19 Review : ACCEPTÉE — rejoué dans un worktree sur a872189 : fmt, clippy -D warnings,
  test --workspace verts ; tests annoncés présents et verts (`tableau_page::tests` 4,
  `glisser_choisit_des_cellules_et_maj_clic_etend`, `ruban_met_en_forme_la_cellule_en_saisie`,
  `copie_tableau::tests` 5). Une seule décision pour toutes les cellules (règle de
  `WebApi.styleCellules`) prouvée ; sélection hors bornes après annulation sans panique
  (`tableau(n)` relu, `extraire` borné) ; aucune écriture de fichier sur le fil d'interface
  (le document en mémoire, l'enregistrement par le fil d'écriture de D-042). Mineurs : la case
  « Ligne d'en-tête » (une affectation) n'a pas de test ; bornes 5 000 × 100 définies trois fois
  (`operations`, `copie_tableau`, `redaction::tableau`) au lieu d'une.
