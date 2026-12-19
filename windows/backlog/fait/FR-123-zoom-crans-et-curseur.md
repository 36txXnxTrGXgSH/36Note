# FR-123 — Zoom du texte : crans réguliers et curseur dans la barre d'état
- Priorité : P1 · Jalon : M5 · Crates : note36-app · Dépend de : FR-035, FR-068
- Taille : S

## Besoin
Retour de l'utilisateur (2026-12-19, essai à l'écran) : « le zoom en mode normal est trop
agressif (avec la molette). Manque des crans de zoom. Voir une barre dans la zone en bas de
fenêtre pour régler le zoom. »

Cause relevée par le décisionnaire : `Redaction::zoomer` (`redaction/mod.rs`) ajoute un pas
de 10 % **à chaque image** où `zoom_delta()` est différent de 1 ; un cran de molette (ou un
pavé tactile, une molette à défilement libre) s'étale sur plusieurs images → sauts de 20 à
40 % par cran.

## Critères d'acceptation
- [x] **Un cran de molette = un cran de zoom**, quelle que soit la cadence d'images : cumuler
      le facteur de zoom (ou le défilement brut avec Ctrl) et ne franchir un cran que quand le
      cumul atteint l'équivalent d'un cran de molette (120 unités Windows / `zoom_delta` d'un
      cran) ; un pavé tactile avance progressivement, sans sauter plusieurs crans d'un coup.
- [x] **Crans plus fins, façon Word** : 50, 60, 70, 80, 90, 100, 110, 120, 130, 150, 175, 200,
      250, 300 % (ou une liste équivalente, à décider et noter) ; Ctrl++ / Ctrl+− / Ctrl+molette
      passent au cran suivant/précédent ; Ctrl+0 = 100 %. `definir_zoom` ne doit plus arrondir à
      10 % si la liste a 175 %.
- [x] **Barre d'état de la vue complète** (FR-068), à droite : bouton « − », curseur de zoom
      (50–300 %, aimanté sur les crans, 100 % au milieu visuel comme dans Word), bouton « + »,
      et le pourcentage cliquable (clic = 100 %). Infobulles (« Zoom arrière (Ctrl+−) »,
      « Zoom avant (Ctrl++) », « Revenir à 100 % (Ctrl+0) »). Le même réglage en **mode
      rapide** dans sa barre d'état (le zoom est commun, FR-035).
- [x] Le zoom reste mémorisé (`config.json`, FR-035) et commun aux deux vues ; le curseur suit
      un zoom changé au clavier ou à la molette.
- [x] Textes en français typographié (U+00A0 avant « % »), couleurs du thème seulement.
- [x] Tests : cumul de plusieurs petits `zoom_delta` = un seul cran ; un cran par cran de
      molette à 30 et à 144 images/s ; crans aux bornes ; curseur ↔ zoom ; clic sur le
      pourcentage = 100 %.
- [x] `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`,
      `cargo test --workspace` verts.

## Journal
- 2026-12-19 Décisionnaire : créée sur demande de l'utilisateur.
- 2026-12-19 Dépile : livrée — commit b6a6899.
  - **Cause confirmée dans egui 0.32** : sous Windows, winit rend un cran en `LineDelta(0, ±1)`
    (120 unités = 1 ligne), egui le multiplie par `line_scroll_speed` (40 points) et, Ctrl tenu,
    l'étale sur une dizaine d'images (`unprocessed_scroll_delta_for_zoom`, lissage de 0,1 s) en
    facteurs `zoom_delta` dont le produit vaut `exp(40 / 200)` ; l'ancien code ajoutait 10 % à
    chaque image où le facteur différait de 1.
  - **Correction** (`src/zoom.rs`) : cumul de `ln(zoom_delta) / (line_scroll_speed ×
    scroll_zoom_speed)` = fractions de cran de molette ; à ±0,5 un cran de zoom est franchi et un
    cran entier retiré (le reste du cran ramène le cumul à 0) ; au plus un cran par image ;
    fraction oubliée après 0,5 s sans molette ; une seule lecture par passe egui. Avec Ctrl, egui
    ne verse rien dans `smooth_scroll_delta` : la page ne défile pas (vérifié par le test).
  - **Crans retenus** : 50, 60, 70, 80, 90, 100, 110, 120, 130, **140**, 150, 175, 200, 250,
    300 %. 140 % gardé (la liste de la fiche l'omettait) pour que les crans restent de 10 en 10
    jusqu'à 150 % et qu'un 140 % mémorisé ne bouge pas. Une valeur de l'ancienne liste hors
    crans (160, 170, 180, 190, 210…) est ramenée au cran le plus proche (à égale distance, le
    plus petit) puis réécrite dans `config.json` 0,5 s après.
  - **Curseur** : composant unique `zoom::curseur`, tout à droite des deux barres d'état ;
    100 px, 100 % au milieu, crans réguliers sur chaque moitié (5 à gauche, 9 à droite),
    aimanté (clic, glisser, ← / → au focus) ; « − », « + », pourcentage de largeur fixe
    (clic = 100 %) ; infobulles demandées ; couleurs du thème.
  - **Mémoire commune** : lancée directement en vue complète (sans session rapide dans le
    processus), la vue ne relisait ni n'écrivait le zoom ; elle le relit maintenant à l'ouverture
    et l'écrit (`SuiviZoom`, même `Demande::Zoom`). La session rapide ouverte ensuite garde le
    zoom affiché. `SuiviZoom` remplace les trois champs de `SessionRapide`.
  - Tests : 11 nouveaux (crans, bornes, ancien réglage ramené, curseur ↔ zoom, clics « − »,
    « + », pourcentage = 100 %, glisser, cumul du lissage d'egui à 30/60/144/240 images/s,
    pavé tactile, molette lancée, `molette_ctrl` de bout en bout dans la zone à 30, 60 et
    144 images/s sans défilement, vue complète qui range le zoom). fmt, clippy `-D warnings`,
    `cargo test --workspace` verts ; `cargo build --release -p note36-app` fait, lancement
    sur données inventées sans erreur.
  - À regarder à l'écran : un cran de molette avec Ctrl = un cran (100 → 110 %) dans les deux
    vues ; la page ne défile pas ; le curseur en bas à droite des deux barres d'état
    (22 px en rapide, 28 px en vue complète), sa poignée qui suit Ctrl++ / Ctrl+molette ; le
    pavé tactile (pincement) avance cran par cran.
- 2026-12-19 Review : ACCEPTÉE — rejoué sur f6b91bd : fmt, clippy `-D warnings`,
  `cargo test --workspace` deux fois, verts. Vérifié : un cran de molette = un cran à 30, 60,
  144 et 240 images/s ; fraction oubliée après 0,5 s ; pas de défilement avec Ctrl ; Ctrl++ /
  Ctrl+− / Ctrl+0 inchangés, Ctrl+= reste l'indice en page (FR-059) ; 160 % ramené à 150 % et
  réécrit une fois ; une seule écriture du zoom à la fois (la session rapide si elle existe,
  sinon la vue complète) ; couleurs du thème, U+00A0, infobulles. Décisions du décisionnaire :
  cran 140 % accepté ; curseur élargi par la revue.
  - **Corrigé par la revue** (`zoom.rs`, `barre_etat.rs`, `vue_complete/etat.rs`) :
    - Curseur trop serré (5 px entre crans de 100 à 300 %) : `LARGEUR_VUE_COMPLETE` = 154 px
      (8 px au moins entre deux crans voisins), `LARGEUR_RAPIDE` = 118 px (6 px ; la barre du
      mode rapide n'a pas la place de 8 px à 480 px). Test `crans_voisins_assez_espaces_sur_le_curseur`
      (mesuré sur la poignée dessinée).
    - ← / → au focus ne marchaient qu'une fois : egui déplaçait aussi le focus vers « + » à la
      même image. `set_focus_lock_filter` (horizontal_arrows), comme `egui::Slider`. Test
      `fleches_au_focus_sans_perdre_le_focus`.
    - Barres d'état : la gauche était posée d'abord, non tronquée (mode rapide) ou tronquée à
      toute la largeur (vue complète) : à 480 px elle passait sous le réglage du zoom. La droite
      est maintenant posée d'abord, la gauche prend la place qui reste, tronquée. Tests
      `largeur_minimale_le_zoom_ne_chevauche_rien` (deux barres, 480 px à 100 et 300 %, et
      1000 px où la gauche est entière). La barre de la vue complète est dessinée par
      `dessiner_etat` (fonction libre, pour le test).
  - Risque restant, mineur : à 480 px la partie gauche des barres (position, portefeuille) est
    tronquée, voire masquée dans la vue complète ; si la session rapide s'ouvre pendant une
    écriture du zoom par la vue complète, la même valeur peut être écrite deux fois (sans effet).
  - À regarder à l'écran : curseur plus long (vue complète 154 px, rapide 118 px) ; Tab jusqu'au
    curseur puis → / ← plusieurs fois.
