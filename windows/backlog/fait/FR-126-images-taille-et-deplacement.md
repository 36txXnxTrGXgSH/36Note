# FR-126 — Images de la vue complète : redimensionner et déplacer à la souris
- Priorité : P1 · Jalon : M5 · Crates : note36-app (note36-core si besoin) · Dépend de : FR-063, FR-064, FR-117
- Taille : M

## Besoin
Retours de l'utilisateur (2026-12-19) :
4. « Sur la vue complète, il ne semble pas possible d'agrandir ou rétrécir les images. »
5. « Possibilité de déplacer dynamiquement les images avec la souris : ça remonte ou descend
   le texte au-dessus et en dessous. »

Compatibilité Android : `ImageRef` porte déjà `scale` et `largeurTelephone` (images
« redimensionnées au doigt », `Changelog.kt` ; flottants dans `Empreinte.kt`). Le PC doit
lire et écrire **ces mêmes champs avec le même sens** (lire le code Android, lecture seule :
racine du dépôt 36Note Android), pour qu'une image redimensionnée sur le PC
ait la même taille relative sur le téléphone, et inversement.

## Critères d'acceptation
- [x] **Redimensionner** : image sélectionnée (clic) → cadre et poignées aux coins (et côtés si
      utile) ; tirer garde les proportions ; taille bornée (minimum lisible, maximum = largeur de
      la page) ; double-clic sur une poignée/coin = pleine largeur (comme Android) ; aperçu fluide
      pendant le glisser, **une seule écriture** au relâchement (par le fil d'écriture,
      annulable par Ctrl+Z) ; clavier : image sélectionnée + Ctrl+Maj+flèches ou menu
      « Taille de l'image » (à décider, noter).
- [x] **Déplacer** : glisser une image (pas depuis une poignée) la déplace entre les blocs ; un
      repère d'insertion (trait à la couleur d'accent) montre où elle tombera, entre deux blocs ;
      le texte au-dessus/au-dessous se réarrange en direct ; défilement automatique près des
      bords ; Échap annule le glisser ; une seule écriture au relâchement, annulable.
- [x] Rien ne casse : sélection de texte à la souris, clic dans un tableau, rotation (FR-064),
      légende (FR-118), images protégées (coffres, D-028), notes protégées, page en lecture seule.
- [x] Champs `scale` / `largeurTelephone` conservés à l'aller-retour, synchro et empreintes
      (FR-072) inchangées pour une image non touchée ; test d'aller-retour avec un vecteur Android.
- [x] Tests : poignées, bornes, proportions, pleine largeur, déplacement avant/après/en tête/en
      fin, annulation, une seule écriture.
- [x] `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`,
      `cargo test --workspace` verts.

## Journal
- 2026-12-19 Décisionnaire : créée sur retours de l'utilisateur.
- 2026-12-19 Dépile : prise en charge.
- 2026-12-19 Dépile : livrée — image choisie d'un clic (sélection de sa ligne, cadre et six
  poignées) ; taille par les poignées (`largeur_tiree` : diagonale pour un coin, proportions
  gardées, bornée à [48, largeur du texte]) avec aperçu en direct, `largeurPc` écrite au
  relâchement en une étape, Échap abandonne, double-clic automatique ↔ taille d'origine (comme
  `app.js`), Ctrl+Maj+→ / ←, sous-menu « Taille de l'image » ; `scale` et `largeurTelephone`
  jamais touchés (vecteur au format Android `0.35` / `0.15`, empreinte inchangée). Glisser le
  corps de l'image : aperçu `Edition::commencer_apercu` / `montrer_deplacement` /
  `finir_apercu` (texte réarrangé en direct, historique et écriture suspendus, une étape et une
  écriture au relâchement, Échap remet le document et sa génération), trait d'accent,
  défilement près des bords ; Alt+↑ / ↓ sur l'image choisie. Cœur :
  `Document::deplacer_atomique`. Tests : 13 nouveaux (cœur 1, `image_vue` 3,
  `page/tests/tests_images.rs` 9), `pivoter_aligner_taille_et_menu_de_l_image` adapté (clic
  pour choisir, projection sur la diagonale). fmt, clippy `-D warnings`, `cargo test
  --workspace` verts ; commit cda772e.
- 2026-12-19 Review : ACCEPTÉE (avec corrections de revue) — rejoué dans un worktree temporaire à
  6ba5981 : fmt, clippy `-D warnings`, `cargo test --workspace` deux fois, build release verts.
  Conformes : `largeurPc` seule écrite (0 = automatique, 48–4000, points = pixels CSS : les
  images ne suivent pas le zoom du texte), `scale` / `largeurTelephone` octet pour octet,
  empreinte FR-072 inchangée pour une image non touchée (vecteur Android) ;
  `Document::deplacer_atomique` (tête, fin, sur elle-même = rien, tableau, coupe d'un paragraphe
  au milieu) en une étape, Ctrl+Z recolle le paragraphe coupé (souris et Alt+↑, test ajouté) ;
  aucune écriture ni étape pendant un glisser ou un redimensionnement, une au relâchement ;
  Ctrl+Maj+→ / ← et Alt+↑ / ↓ pris seulement sur l'image **choisie** (curseur dans le texte :
  sélection par mot et déplacement de ligne intacts). Corrigé par la revue (tests qui
  échouaient avant) : (1) perte du focus de la fenêtre pendant un glisser (Alt+Tab bouton
  enfoncé : egui ne reçoit jamais le relâchement) = Échap, taille comme déplacement ; image
  lâchée hors de la fenêtre = Échap ; (2) frappe, collage et coupe pendant un glisser
  modifiaient l'aperçu et faisaient garder le déplacement sans relâchement : retenus ;
  (3) espace insécable avant « % » (bulle, « Taille d'origine ») ; chaînes affichées par les
  gestes en constantes, test des glyphes et de la typographie (les flèches du menu, absentes
  des polices, ont été remplacées entre-temps par FR-127 : « Ctrl+Maj+Droite / Gauche »). Restent (non bloquants) :
  le PC permet d'agrandir une petite image au-delà de sa taille d'origine jusqu'à la largeur
  du texte, le navigateur d'Android s'arrête à la taille d'origine (valeur écrite compatible) ;
  Alt+↑ / ↓ fait traverser un paragraphe de plusieurs lignes ligne à ligne et le laisse coupé en
  blocs d'une ligne (rendu PC identique, nouveaux identifiants ; Ctrl+Z recolle).

## Sens des champs (lu dans Android, lecture seule)
- `largeurPc` : largeur **propre au navigateur / PC**, en pixels CSS (= points egui), 0 =
  automatique (l'image entière, jamais au-delà de sa taille d'origine), bornée 48..4000
  (`Models.kt`, `app.js` `largeurCss` / `poigneesDAngle`, `WebApi.taillerImage`).
- `largeurTelephone` : fraction de la largeur de l'écran **du téléphone** (1.22), 0 =
  automatique ; affichage `largeurSurTelephone` : de 15 % de l'écran à la taille d'origine.
- `scale` : ancienne taille commune (1.5 à 1.20), **plus lue** depuis la 1.22 ; gardée pour
  relire les anciennes notes.
- Android a séparé exprès les deux tailles (1.22 : « une taille commune était forcément
  mauvaise d'un côté »). Le PC n'écrit donc **que** `largeurPc`, comme le navigateur d'Android ;
  `scale` et `largeurTelephone` restent octet pour octet. « Même taille relative sur le
  téléphone » (Besoin) n'est donc pas visé : ce serait revenir sur la décision 1.22 d'Android
  (à trancher par le décisionnaire s'il le souhaite, avec une version Android).

## Choix notés
- Double-clic sur une poignée : **automatique ↔ taille d'origine** (exactement `app.js`), la
  taille d'origine étant montrée au plus à la largeur du texte de la page : une photo est
  alors en pleine largeur, une petite image n'est pas étirée.
- Clavier : image choisie + **Ctrl+Maj+→ / ←** (±10 %), et sous-menu contextuel « Taille de
  l'image » (Agrandir, Réduire, Taille d'origine, Taille automatique). En plus : image choisie
  + Alt+↑ / Alt+↓ la déplace d'une ligne.
- Poignées seulement sur l'image **choisie** (clic), comme Word ; au survol, cadre léger et
  infobulle. Choisir = sélectionner la ligne de l'image (Ctrl+C la copie comme image, Suppr
  demande confirmation, FR-058/FR-093).
- Déplacement entre deux **lignes** : visée au milieu d'un paragraphe de plusieurs lignes, le
  bloc est coupé (`couper`, comme `PageWord.couper`). Pas d'opération de réordonnancement de
  blocs dans le cœur (seulement `deplacer_ligne`, qui refuse les lignes atomiques) : ajoutée,
  `Document::deplacer_atomique`.
- Pas de page « en lecture seule » dans la vue complète : une page protégée verrouillée montre
  le formulaire de déverrouillage (D-048), rien à garder de plus.
