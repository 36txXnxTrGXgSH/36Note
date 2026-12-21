# FR-138 — Images collées à leur taille d'origine, agrandissables au-delà de la page
- Priorité : P1 · Jalon : 0.1.4 · Crates : note36-app (images, redaction), docs
- Taille : S

## Besoin (utilisateur, 2026-12-21)
« la dimension des images collées ne correspond pas à ce qui est importé dans la note. Ex : si je
fais une capture et que je la mets dans une note, elle est réduite. Il faut être fidèle à la
résolution d'origine. Voire on peut même agrandir, et ce même si ça dépasse. »

## Critères d'acceptation
- [x] Enquête consignée : où l'image est réduite (fichier enregistré ? décodage `cote_max` de
      `images/decodage.rs` ? largeur d'affichage bornée à la page ? échelle d'écran — poste à
      ≈ 219 %), avec mesures sur une capture de 1920 × 1080 et de 3440 × 1440.
- [x] Le **fichier enregistré** garde la résolution d'origine (aucune réduction ni recompression
      avec perte à l'import ; vérifié octet/pixel). Synchro et Android inchangés.
- [x] Par défaut, une image collée s'affiche à sa **taille d'origine en pixels physiques** (une
      capture d'écran se revoit exactement à la même taille qu'à l'écran), réduite seulement si elle
      dépasse la largeur disponible ? → **non** : décision du décisionnaire, taille d'origine même
      si elle dépasse ; la zone de rédaction défile horizontalement quand une image déborde.
- [x] Les poignées (FR-126) permettent d'**agrandir au-delà** de la largeur de la page (borne
      raisonnable, ex. 4 × l'original ou 8000 px) ; double-clic sur l'image ou menu « Taille
      d'origine » y revient. `largeurPc` (D-054) garde la taille choisie ; décision écrite si la
      borne 48–4000 change.
- [x] La texture affichée garde assez de définition pour la taille affichée (pas d'image floue
      parce que décodée trop petite) ; mémoire bornée (mesure).
- [x] Notes rapides (FR-136) et vue complète suivent la même règle.
- [x] Tests ; fmt, clippy `-D warnings`, `cargo test --workspace` (avec et sans `portable`) verts.

## Enquête (Dépile, 2026-12-21)
Mesures prises sur la règle de taille (`images::taille`, test
`captures_a_219_pour_cent_a_leur_taille_d_origine`) et par une capture collée dans une page à
219 % (`redaction/page/tests/tests_taille_origine.rs`), fenêtre de 1 000 × 700 points ou
1 571 × 657 points (écran 3 440 × 1 440), page de 780 points, zone de ≈ 560 points de haut.
- **Fichier enregistré : pas réduit.** La capture du presse-papiers devient un PNG sans perte,
  gardé octet pour octet (≤ 16 Mio) : 1 920 × 1 080 et 3 440 × 1 440 relus pixel pour pixel.
  Seule perte possible : au-delà de 16 Mio (`OCTETS_MAX`, règle d'Android), réencodage JPEG 92
  à pleine résolution ; une capture opaque est désormais écrite en RGB (−25 %) pour l'éviter.
- **Décodage : pas réduit.** `cote_max` = côté de texture maximal (≥ 8 192) et 24 Mpx : 2,1 et
  5,0 Mpx passent entiers (texture 3 440 × 1 440 vérifiée ; mémoire de décodage ≈ 54 Mo, texture
  19,8 Mo, cache plafonné à 256 Mio inchangé).
- **Cause : la largeur d'affichage.** (1) « Un pixel d'image = un point » : à 219 % l'origine
  d'une capture de 1 920 pixels était comptée 1 920 points (4 205 pixels d'écran), donc jamais
  atteinte ; (2) l'automatique bornait à 75 % de la hauteur de la zone (50 % en mode rapide) et à
  la largeur de la page ; (3) même une largeur choisie était bornée à la page (et à 50 % de la
  hauteur en mode rapide), « Taille d'origine » compris. Résultat : 1 920 × 1 080 montrée sur
  746 × 420 points = 1 634 pixels en page (−15 %) et 497 × 280 points = 1 088 pixels en mode
  rapide (−43 %) ; 3 440 × 1 440 sur 780 points = 1 708 pixels en page (−50 %).
- **Correction (D-062)** : taille d'origine = pixels d'écran ; image insérée sur le PC posée à
  sa taille d'origine (`largeurPc` = 877 et 1 571 points à 219 %), montrée pixel pour pixel (coin
  sur un pixel entier), même plus large que la page avec défilement horizontal ; poignées jusqu'à
  4 × l'origine (`largeurPc` ≤ 8 000) ; double-clic sur l'image ou une poignée et « Taille
  d'origine » y reviennent. Mode rapide : même règle (`taille_affichee` commune) ; l'insertion
  d'images y arrive avec FR-136.

## Fonctions pour FR-137 (menu clic droit des notes rapides)
- `crate::images::taille_origine(&ImageRef, ppp) -> i32` : `largeurPc` de la taille d'origine.
- `crate::images::a_la_taille_d_origine(&ImageRef, ppp) -> bool` (griser l'entrée).
- `Redaction::image_a_la_taille_d_origine(n, ms) -> bool` : « Taille d'origine » sur l'image de la
  ligne `n`, une étape d'annulation (`Redaction::pixels_par_point()` donne l'échelle).
- `Redaction::poser_image_neuve(ImageRef) -> usize` : pose une image neuve à sa taille d'origine.

## Journal
- 2026-12-21 Feature request : créée.
- 2026-12-21 Dépile : livrée — taille d'origine = pixels d'écran (D-062), image insérée posée à sa taille d'origine, montrée pixel pour pixel, défilement horizontal, `largeurPc` ≤ 8 000, poignées jusqu'à 4 × l'origine, double-clic et « Taille d'origine » ; 9 tests ajoutés ou réécrits (taille, double-clic, presse-papiers sans perte, capture collée à 219 %, texture) ; note36-app 644 tests verts avec et sans `portable`, clippy `-D warnings` vert ; commit b07c268.
- 2026-12-21 Review : ACCEPTÉE — taille d'origine = pixels physiques (`largeur ÷ pixels par point`, vérifiée à 219 % : 877 et 1 571 points, pixel pour pixel, coin sur un pixel entier) ; échelle relue à chaque image egui (zoom du texte sans effet sur `pixels_per_point`) ; texture à la définition du fichier quelle que soit la taille affichée (bornée par `max_texture_side` et 24 Mpx, cache 256 Mio) ; PNG sans perte vérifié ; Android 1.26 lit `largeurPc` sans borne (`Models.kt`, seul `WebApi.taillerImage` borne à 4 000 à l'écriture ; `app.js` l'affiche tel quel) : format compatible. Corrigé en revue : « Taille d'origine » restait active (sans effet) sur une petite image en automatique (origine < 48 points, déjà montrée à l'origine) — `a_la_taille_d_origine` vraie dans ce cas, test `petite_image_automatique_deja_a_la_taille_d_origine`. Risque restant : `largeurPc` est la taille d'origine **de l'écran d'insertion** (D-062) ; sur un écran à 100 % la même image paraît 2,19 fois plus petite que son origine (« Taille d'origine » la rétablit).
