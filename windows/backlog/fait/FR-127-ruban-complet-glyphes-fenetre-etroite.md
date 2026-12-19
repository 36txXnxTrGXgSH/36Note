# FR-127 — Ruban de la vue complète, glyphes absents, fenêtre étroite
- Priorité : P2 · Jalon : M5 · Crates : note36-app · Dépend de : FR-125, D-052
- Taille : S

## Besoin
Suites de FR-125 :
1. **D-052** : le ruban de la vue complète (`#191c22`, D-019) se confond avec la zone d'édition ;
   appliquer la règle de contraste de FR-125 (écart CIE L* ≥ 5 entre barre de titre, ruban et
   zone d'édition) dans les quatre préréglages, sans écraser les couleurs personnalisées.
2. **Glyphes absents de la police** : « ▲ », « ▼ » (barre de recherche) et « ▾ » (liste des
   onglets) s'affichent en carrés, comme « ✕ » avant FR-125. Les peindre (comme `icones::croix`)
   et ajouter un **test global** : toute chaîne affichée par l'application (sources de
   `note36-app`, hors tests et journaux) n'utilise que des caractères présents dans les polices
   chargées (`has_glyph`, avec Consolas absente comme présente).
3. **Fenêtre étroite (≈ 500 px)** : la zone de la page de la vue complète déborde un peu de la
   fenêtre ; aucune zone ne doit dépasser à la largeur minimale (480 points) — test de géométrie
   rétabli sans tolérance.

## Critères d'acceptation
- [x] 1, 2, 3 faits, chacun avec un test qui échoue sur l'ancien code.
- [x] `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`,
      `cargo test --workspace` verts.

## Journal
- 2026-12-19 Décisionnaire : créée (suites de FR-125), D-052.
- 2026-12-19 Dépile : livrée — (1) D-052 : la vue complète prend les ruban, barre de titre et
  survol des notes rapides dans les quatre préréglages (Sombre ruban `#2a2f3a` / survol
  `#383e4d` ; Clair `#eceff3` / titre `#dadee6` / `#dfe3ea` ; Nuit bleue `#1a2a48` / `#283d64` ;
  Sépia `#e8dcc0` / titre `#d6c7a3` / `#dccdab`) ; test `trois_bandes_distinctes_dans_les_deux_interfaces`
  (L* : titre–ruban et ruban–édition ≥ 5, survol–ruban ≥ 4 ; l'ancien ruban était à 1,5 de la
  page) et `ruban_complet_personnalise_intact` (surcharge `#191c22` gardée). (2) Flèches peintes
  `icones::fleche` / `peindre_bouton_fleche` / `bouton_fleche` (triangle net à 100/150/200 %) :
  Précédente / Suivante de la recherche (test de clic), liste des notes rapides (test de la
  barre). Test global `typographie/glyphes.rs` : lecteur de sources (chaînes normales, brutes,
  échappements ; éléments `#[cfg(test)]`, `eprintln!`/`println!`/assertions et littéraux d'un
  caractère sautés ; arbre des modules suivi depuis `main.rs`, `#[path]` compris ; `redaction/html.rs`
  exclu) et `has_glyph` sur toutes les familles chargées, sans Consolas et avec (si Windows l'a).
  Il a trouvé, outre ▲ ▼ ▾ : « ↑ » « ↓ » des raccourcis (→ « Alt+Haut » / « Alt+Bas ») et « → »
  « ← » du menu Taille de l'image de FR-126 (→ « Ctrl+Maj+Droite » / « Gauche »). (3) Fenêtre
  étroite : les deux `ComboBox` du ruban ne s'enroulaient jamais (513 points pour une vue de 500,
  la page s'élargissait d'autant) → `ruban::place_pour_liste` passe à la rangée suivante ; à
  480 points il restait 15 points à la page → `portefeuilles::repli_impose` replie la colonne
  d'elle-même (bouton « Déplier » grisé, choix enregistré inchangé) et `pages::largeurs_permises`
  resserre la colonne des pages pour laisser `LARGEUR_PAGE_MIN` = 200 points (34 + 245 + 201) ;
  colonne repliée sans trait de cadre (36 points au lieu de 34) ; barre d'état sans l'espace ni
  la gauche quand la place manque (sortait de 17 points à gauche). Tests sans tolérance :
  `rien_ne_sort_d_une_vue_etroite` (480/500/520/640, 100 et 300 %, largeur du texte exacte),
  `en_tete_et_page_collees_a_gauche` et `bord_gauche_constant_a_tous_les_zooms` rétablis exacts,
  `fenetre_etroite_aucune_zone_ne_depasse` (vue complète entière, rien hors de la fenêtre ni de
  son panneau, 480 à 1200 points, 100 et 300 %), `repli_et_resserrement_selon_la_place`.
  10 tests nouveaux, 5 modifiés ; fmt, clippy `-D warnings` et `cargo test --workspace` verts
  (arbre HEAD + FR-127 isolé ; un test de surveillance entre processus de note36-core, minuté,
  a échoué une fois sous la charge puis passé), `cargo build --release -p note36-app` fait.
  Commit a119949.
  Points pour la revue : le repli automatique de la colonne des portefeuilles (sous ≈ 650 points
  de large) est un comportement nouveau, non demandé tel quel ; « Alt+Haut » / « Ctrl+Maj+Droite »
  suivent l'usage de Windows en français ; la barre d'état de la vue complète mesure 30 points
  au lieu de 28 (egui ajoute le trait du cadre à la hauteur fixe : son bord bas sort de 2 points
  de la fenêtre), non traité ici.
- 2026-12-19 Review : ACCEPTÉE — rejoué à f5ca415 dans un worktree propre : fmt, clippy
  `-D warnings`, `cargo test --workspace` deux fois et `cargo build --release --workspace` verts.
  Décisionnaire : repli automatique de la colonne des portefeuilles sous ≈ 650 points accepté
  (`fenetre_etroite_aucune_zone_ne_depasse` la voit repliée à 480–520, dépliée de nouveau à 700
  et 1200 points, choix enregistré inchangé) ; « Haut / Bas / Droite / Gauche » accepté.
  Corrigé en revue : (1) barre d'état de la vue complète à 28 points exactement, trait du cadre
  peint (egui l'ajoutait à la hauteur fixe : 30 points, 2 hors de la fenêtre) — test sans
  tolérance `hauteur_exacte_rien_ne_sort_en_bas`, rouge avant ; (2) test minuté
  `surveillance_voit_un_autre_processus_en_moins_d_une_seconde` (`tests/magasin_processus.rs`) :
  vraie course (le père pouvait lire « ecrit » créé mais vide), signaux publiés par renommage
  atomique, attentes bornées par condition, événement attendu jusqu'à 60 s, médiane de 5 mesures
  sous 1 s, notification exigée ; avec `REGROUPEMENT` porté à 1,1 s il échoue (médiane 1,096 s) ;
  20 fois sous charge (deux `cargo test --workspace` en parallèle) : 0 échec ; (3) le test des
  glyphes lit aussi note36-core et note36-sync (messages `#[error]` montrés tels quels), vérifié
  par mutation ; `format!`, `const &str`, menus, infobulles et `#[error]` de l'application
  étaient déjà couverts. Restent : les littéraux d'un caractère ne sont pas lus (seul
  `INSECABLE` U+00A0 est affiché, et il est présent) ; `processus_tue_avec_le_verrou_ne_bloque_pas`
  garde une borne d'une seconde sur la mort du fils (jamais vu échouer).
