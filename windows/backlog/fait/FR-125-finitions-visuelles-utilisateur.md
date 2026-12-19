# FR-125 — Finitions visuelles demandées par l'utilisateur
- Priorité : P1 · Jalon : M5 · Crates : note36-app · Dépend de : FR-121
- Taille : S

## Besoin
Retours de l'utilisateur après essai (2026-12-19) :
1. **Mode rapide** : le bouton de fermeture d'un onglet montre un **carré** au lieu d'une
   **croix** (vu aussi sur la capture : « ▫ » à droite du titre de l'onglet).
2. **Mode rapide** : avec le préréglage par défaut (Sombre), la couleur du **ruban** (barre
   d'outils/menus sous la barre de titre) est trop proche de celle de la **zone d'édition** et
   de la **barre de titre** : on ne distingue pas les trois bandes.
3. **Vue complète** : la page est centrée avec une grande marge vide à gauche où l'on ne peut
   rien écrire ; quand on zoome/dézoome, la colonne reste centrée. Attendu : la zone d'édition
   est **collée à gauche** (petite marge fixe, alignée sur la colonne des pages), quel que soit
   le zoom ; la largeur utile s'étend vers la droite (une largeur de lecture maximale reste
   possible, mais à partir de la gauche, pas centrée).

## Critères d'acceptation
- [x] 1 : croix dessinée (deux traits peints, nets à 100/150/200 %, couleur du thème, survol
      visible), même dessin partout où une croix de fermeture apparaît (onglets rapides, vue
      complète si applicable) ; infobulle « Fermer l'onglet (Ctrl+W) » si le raccourci existe.
- [x] 2 : nouvelles valeurs du préréglage Sombre (et vérifier Clair, Nuit bleue, Sépia) pour
      que barre de titre, ruban et zone d'édition se distinguent (écart de luminance mesuré
      dans un test, seuil à choisir et noter) ; les couleurs personnalisées déjà enregistrées par
      l'utilisateur ne sont pas écrasées.
- [x] 3 : page alignée à gauche à tous les zooms (50–300 %, crans de FR-123), image, tableaux,
      titre et date compris ; test de géométrie (bord gauche du texte constant quand le zoom
      change, à largeur de fenêtre fixe).
- [x] `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`,
      `cargo test --workspace` verts.

## Journal
- 2026-12-19 Décisionnaire : créée sur retours de l'utilisateur.
- 2026-12-19 Dépile : livrée — (1) croix peinte `icones::croix` / `peindre_bouton_croix` /
  `bouton_croix` (deux traits, centre au milieu d'un pixel physique, épaisseur d'un nombre
  entier de pixels ; `texteSecondaire`, `texte` sur `survol` au survol) dans les onglets rapides
  (infobulle « Fermer l’onglet (Ctrl+W) »), le bandeau « mises en forme de la vue complète », la
  barre de recherche et les messages de la vue complète ; plus aucun « ✕ » écrit (le glyphe
  manque à la police : test `has_glyph`). (2) Notes rapides seulement (la vue complète garde
  D-019) : ruban `#2a2f3a` / `#eceff3` / `#1a2a48` / `#e8dcc0` (Sombre, Clair, Nuit bleue, Sépia),
  barre de titre plus foncée dans Clair (`#dadee6`) et Sépia (`#d6c7a3`), `ongletActif` = ruban,
  `survol` décalé ; seuil noté `theme::ECART_BANDES_MIN` = 5 de clarté CIE L* entre bandes
  voisines (survol : 4 du ruban), testé sur les quatre préréglages ; surcharges enregistrées
  intactes (test). (3) `vue_page::cadre_page` : texte à `RETRAIT_GAUCHE` = 24 px fixe, largeur
  d'au plus 780 px × zoom vers la droite ; test de géométrie sur les 15 crans (titre, date,
  texte, tableau, image). 9 tests nouveaux ou modifiés ; fmt, clippy `-D warnings` et
  `cargo test --workspace` verts (arbre HEAD + FR-125 isolé), `cargo build --release -p
  note36-app` fait. Commit 671d623.
  Points pour la revue : la vue complète garde le ruban `#191c22` de D-019 (écart faible avec
  l'édition ; à trancher si l'utilisateur le demande) ; sondé avec `has_glyph` : « ▲ », « ▼ »
  (recherche) et « ▾ » (liste des onglets) **manquent aussi** à la police et doivent s'afficher
  en carrés (hors de cette fiche : nouvelle fiche à prévoir) ; ‹ › ☰ « » ⏳ 🔒 existent ; à 500 px de large la zone de la page mesure un peu plus que la fenêtre
  (ruban à marges, comportement antérieur), d'où un critère de largeur relâché dans le test.
- 2026-12-19 Review : ACCEPTÉE — rejoué dans un worktree temporaire à 82b937a : fmt, clippy
  `-D warnings`, `cargo test --workspace` deux fois, build release verts. Croix peinte nette à
  100/150/200 % (centre au milieu d'un pixel, trait d'un nombre entier de pixels, testé), plus
  aucun « ✕ » dans les sources ; écart de clarté L* ≥ 5 entre barre de titre, ruban et édition
  des notes rapides dans les quatre préréglages, contrastes du texte inchangés
  (`aucun_avertissement_dans_les_prereglages`), surcharges enregistrées intactes ; page collée à
  gauche par une seule fonction (`vue_page::cadre_page`) qui sert aussi aux clics et à la
  sélection, bord gauche constant aux 15 crans pour titre, date, texte, tableau et image. La vue
  complète a depuis son propre ruban distinct (D-052, FR-127). À regarder à l'écran : la croix
  des onglets rapides et le nouveau ruban Sombre (#2a2f3a).
