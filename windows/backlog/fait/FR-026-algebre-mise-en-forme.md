# FR-026 — Mise en forme du texte : algèbre des portions (TextStyles)
- Priorité : P1
- Jalon : M2 · Crates : note36-core · Dépend de : FR-001
- Taille : M

## Besoin
Le gras, la couleur ou le surligneur doivent rester sur les bons caractères quand on tape ; la
même algèbre sert à l'éditeur rapide, à l'éditeur complet, au connecteur IA et à la synchro.

## Critères d'acceptation
- [x] Module `styles`, portage exact de `TextStyles.kt` : `appliquer` (couleur, cran de taille,
      attribut posé ou retiré, surligneur, taille en points qui annule le cran et inversement,
      remise à zéro de la couleur), `entierement_en`, `basculer`, `effacer`, `recaler` (remap),
      `normaliser`, `style_a`, `portion_touchant`, `cible`.
- [x] `StyleSpan::est_vide` et `meme_style_que` couvrent **tous** les attributs (test qui échoue si
      un attribut est ajouté sans eux).
- [x] Positions en **unités UTF-16**, comme Kotlin : `recaler` calcule préfixe et suffixe communs
      sur des unités UTF-16 ; tests avec « é », « œ », « 😀 » et un texte mêlé.
- [x] Règle d'héritage : un texte tapé juste après une portion en hérite, juste avant reste neutre
      (test).
- [x] Tests portés des tests Android (`MiseEnFormeTest`, `GrasItaliqueTest`, `EditingFeaturesTest`)
      pour les cas de portions : découpe, fusion de portions identiques qui se touchent, effacement
      sous le curseur sans sélection, application au bloc entier sans sélection.

## Notes techniques
- Références : `data/TextStyles.kt`, `data/Models.kt` (`StyleSpan`, `Attribut`).

## Réalisation (Dépile)
- Module `crates/note36-core/src/styles.rs` (+ `styles/tests.rs`, 42 tests). Noms Rust :
  `appliquer`, `entierement_en`, `basculer`, `effacer`, `recaler`, `normaliser`, `style_a`,
  `portion_touchant`, `cible` ; `Attribut` ; `StyleSpan::est_vide`, `meme_style_que`, `a`.
- `appliquer` prend un `Changement` (couleur, cran, effacer_couleur, attribut + valeur,
  surligneur, retirer_surligneur, taille_pt) à la place des paramètres nommés de Kotlin.
- `cible` renvoie `Option<Range<i32>>` (fin exclue), là où Kotlin renvoie un `IntRange` dont
  `last` est utilisé comme fin exclue.
- Différence voulue : les champs inconnus `extra` d'une portion comptent comme un attribut
  (gardés, non fusionnés avec une portion sans eux) et suivent la découpe.
- Tests : tous les cas de portions de `GrasItaliqueTest`, `MiseEnFormeTest` (hors palette, qui
  est de l'interface) et `EditingFeaturesTest` (hors historique et CSV, d'autres fiches), plus
  héritage avant/après, exposant/indice, points/cran, surligneur, UTF-16 (« é », « œ », « 😀 »,
  texte mêlé).

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-13 Dépile : livrée — portage de TextStyles en UTF-16, 42 tests, commit 53a6643.
- 2026-12-13 Review : ACCEPTÉE — rejoué sur 007a1a0 (clippy, tests : verts). Comparé
  fonction par fonction à `TextStyles.kt` : `apply` (cran/points exclusifs, `resetColor` et
  `retirerSurligneur` prioritaires, exposant/indice sur `position`), `entierementEn`, `clear`,
  `remap` (préfixe/suffixe en unités UTF-16, `move`, bornes ramenées dans le texte),
  `normalize` (tri stable), `styleAt`, `spanTouching`, `cible` (aucune panique possible : la
  longueur est ramenée à ≥ 0 avant les `clamp`). `est_vide` / `meme_style_que` par
  déstructuration complète : un champ ajouté sans eux ne compile pas. Écart voulu et sain :
  `extra` compte comme un attribut et suit la découpe.
