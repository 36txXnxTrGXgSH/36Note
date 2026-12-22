# FR-140 — Texte centré verticalement dans sa ligne (notes rapides)
- Priorité : P1 · Jalon : 0.1.5 · Crates : note36-app
- Taille : S

## Besoin (utilisateur, 2026-12-22, version 0.1.4, capture fournie)
« le texte (lettres) semble être placé en haut de ligne, ce n'est pas centré dans la ligne. »
Capture : note rapide, thème sombre, ligne 36 sélectionnée : la bande de sélection est plus
haute que le texte et les lettres collent au haut de la bande ; le numéro de ligne « 36 » est
aussi à vérifier (aligné sur la ligne de base du texte ?).

## Critères d'acceptation
- [x] Enquête consignée : d'où vient l'écart (hauteur de ligne fixe plus grande que la police —
      interligne, FR-139 « Petit ne change pas la hauteur », chapeau, images — ; `valign` d'egui ;
      polices de secours D-060 qui agrandissent l'ascendant/descendant ; zoom ; échelle 219 %).
- [x] Le texte est centré verticalement dans sa ligne (l'espace en trop réparti au-dessus et
      au-dessous), donc au milieu de la bande de sélection, du surlignage, du fond du code en
      ligne / bloc de code et de la ligne du curseur ; le curseur couvre la même hauteur.
- [x] Le numéro de ligne reste aligné avec le texte de sa ligne (même ligne de base).
- [x] Vérifié à plusieurs zooms, en « Petit », en chapeau, avec un caractère japonais (police de
      secours) sur la ligne, et dans la vue complète si le même défaut y existe.
- [x] Clic, sélection à la souris et curseur tombent toujours sur le bon caractère / la bonne
      ligne (positions inchangées).
- [x] Test de non-régression mesurant la position verticale des glyphes dans la ligne (galley),
      PNG avant/après hors dépôt (dossier indiqué par le décisionnaire) ; fmt, clippy `-D warnings`,
      `cargo test --workspace` (avec et sans `portable`) verts.

## Enquête (Dépile, 2026-12-22)
- **Cause** : dans egui 0.32 (`epaint::text::text_layout::galley_from_rows`), la ligne de base
  d'un glyphe vaut `ascendant + valign × (hauteur de la rangée − line_height du glyphe)`. Tous
  les morceaux d'une ligne ont la même `line_height` (22 px à 100 % en note rapide), donc
  `valign: Center` ne fait **rien** : le haut de la police est posé en haut de la rangée et
  tout l'espace en plus tombe dessous. `valign` ne répartit que l'écart entre des boîtes de
  hauteurs différentes dans une même rangée.
- **Mesures avant** (galeries réellement peintes, boîte ascendant + descendant de la police) :
  Consolas 14 px dans une rangée de 22 px → −0,4 px au-dessus, 6 px au-dessous ; chapeau 0,1 /
  9,1 ; 300 % → −0,2 / 17 ; écran à 219 % → 0,1 / 5,4 ; vue complète (interligne 1,45) → 0,1 /
  4,5. Numéros de la marge (centrés par `Align2::RIGHT_CENTER`) : ligne de base 3 px plus bas
  que celle du texte à 100 %.
- **Pas une régression de la 0.1.4** : `format_de_base` (`line_height` + `valign: Center`) est
  identique dans la 0.1.3 (`1945084`) et depuis FR-032. FR-139 n'a fait qu'ajouter des cas
  (chapeau plus haut, « Petit » sur une rangée de même hauteur, posé par le haut : sa ligne de
  base était ~1,4 px au-dessus de celle du texte normal).
- Polices de secours (D-060) : la hauteur de la famille est celle de la première police ; egui
  centre déjà le glyphe de secours dans cette boîte, ce n'était pas la cause. Zoom et échelle
  219 % : même défaut, proportionnel.

## Correction
- Module `redaction/centrage.rs` : `centrer` appliqué à chaque galerie de ligne (texte et second
  passage du gras de Hack, notes rapides et page). Après la mise en page, les glyphes de chaque
  rangée descendent (positions et quadrilatères du maillage, au pixel physique) pour mettre la
  boîte de leurs polices au milieu de la rangée ; en note rapide (texte tout `Center`) ils sont
  d'abord posés sur une seule ligne de base (« Petit » mêlé au texte normal). En page,
  l'arrangement d'egui entre morceaux (exposant, indice, tailles mêlées) est gardé.
- Rien d'autre ne bouge : rectangles des rangées, abscisses (clic, sélection, curseur), bande de
  sélection, surligneur (toute la rangée), fonds du code (rangée), curseur (rangée) ; le
  souligné reste en bas de la rangée (donc plus près du texte qu'avant), le barré au milieu de
  la rangée (désormais le milieu du texte).
- Numéros de la marge et puces / numéros de liste : posés sur la ligne de base de la première
  rangée de leur ligne (`centrage::ligne_de_base`) ; ligne vide : texte normal (ou chapeau)
  centré.
- Tests `redaction/tests_centrage.rs` : centrage au pixel près des galeries peintes (zooms 50 à
  300 %, écran à 219 %, Consolas et Hack, titre gras, « Petit », chapeau, japonais, code en
  ligne, surligneur, lien ; vue complète), maillage d'accord avec les glyphes, même ligne de base
  par rangée en note rapide, numéros sur la ligne de base du texte (±0,5 px), rangées / clic /
  curseur identiques à ceux d'egui. Échouaient avant la correction (6 px / 3 px d'écart).
  Captures avant/après avec `NOTE36_APERCUS` (hors dépôt).

## Journal
- 2026-12-22 Dépile : livrée — glyphes centrés dans leurs rangées après la mise en page
  (`centrage.rs`), « Petit » sur la ligne de base, numéros et puces sur la ligne de base ;
  6 tests ; fmt, clippy `-D warnings`, `cargo test --workspace` verts avec et sans `portable`,
  commit 0d583fb.
- 2026-12-22 Review : ACCEPTÉE — hypothèse « 4 sommets par glyphe visible, dans l'ordre »
  vérifiée dans epaint 0.32.3 (`tessellate_glyphs` : `add_rect_with_uv` ou 4 sommets en
  italique ; fonds avant, traits après `glyph_vertex_range`) ; galerie d'egui jamais modifiée
  sur place (`Arc::unwrap_or_clone` + `make_mut` sur une galerie tenue par le cache), pas de
  double décalage ; clic, curseur, sélection identiques (test existant) ; numéros et puces sur
  la ligne de base. Corrigé en revue : (1) **coût** — la galerie centrée était refaite à chaque
  image pour chaque ligne visible (copie des rangées et maillages) et, nouvelle à chaque image,
  faisait réexaminer son texte par les polices de secours (D-060 les reconnaît à leur adresse) :
  mémoire par adresse de la galerie d'egui (`centrage::centree`, cache de la mémoire d'egui,
  vidé des galeries non peintes à chaque passe). Mesure (release, note de 5 000 lignes
  accentuées dont 1 sur 7 repliée, 37 lignes visibles, défilement de 3 lignes par image,
  380 images) : 0,178 ms par image sans centrage, 0,342 ms avec la livraison, 0,222 ms après
  correction. (2) **souligné** — resté au bas de la rangée, 8 px sous la ligne de base à 100 %
  (collé à la ligne suivante), et 4 px plus bas encore sous un émoji ou un caractère de police
  de secours (calcul d'egui) : chaque trait (morceau d'un seul tenant du maillage) est recalé,
  souligné au bas de la boîte des polices de la rangée (comme un libellé d'egui), barré au
  milieu de la boîte des glyphes qu'il couvre. Tests `souligne_sous_le_texte_et_barre_au_milieu`
  (rapide et page, 50 à 300 %, écran à 219 %, souligné + barré + italique + émoji) et
  `galerie_centree_gardee_et_cache_d_egui_intact` ; les deux échouent sans la correction.
  Aperçus après revue dans le dossier du décisionnaire (hors dépôt). fmt, clippy `-D warnings`,
  `cargo test --workspace` avec et sans `portable` verts.
