# FR-072 — Empreinte canonique d'un élément
- Priorité : P2
- Jalon : M4 · Crates : note36-sync · Dépend de : FR-001
- Taille : M

## Besoin
La synchro décide par empreinte de contenu, jamais par date (cahier § 3) : « SHA-256 du JSON
canonique de l'élément, sans `openedAt` ». La forme canonique doit être définie au caractère près
pour être calculée à l'identique par Android (FR-073).

## Critères d'acceptation
- [x] `empreinte(&Item) -> String` = SHA-256 en hexadécimal minuscule de la forme canonique :
  - [x] tous les champs connus, valeurs par défaut écrites, plus les champs `extra` ; `openedAt`
        retiré ;
  - [x] clés d'objet triées par points de code Unicode, à tous les niveaux ; aucun espace ;
  - [x] chaînes : `"` et `\` échappés, caractères de contrôle < 0x20 en `\u00xx` (minuscules) sauf
        `\b \f \n \r \t` ; tout le reste tel quel en UTF-8 (pas d'échappement des non-ASCII) ;
  - [x] entiers en décimal sans zéro initial ; nombres `f32` (`scale`, `largeurTelephone`) par la
        plus courte écriture décimale qui se relit en le même `f32`, sans exposant, sans zéro final
        ni point final (`1.0` → `1`, `0.35` → `0.35`) ; `null`, `true`, `false`.
  - [x] (D-023) écriture **unique** : valeur exacte arrondie HALF_EVEN à n = 1, 2… chiffres,
        premier n qui se relit en le même flottant.
- [x] Ordre des champs du JSON d'entrée sans effet sur l'empreinte (test).
- [x] Les octets des images ne font pas partie de l'empreinte (`ImageRef.version` suffit à signaler
      une rotation).
- [x] Vecteurs `tests/vecteurs/rust/empreintes.json` : au moins 20 éléments variés (accents, émojis,
      échappements, contrôles, flottants 0, 0.15, 0.35, 1, 1.5, champs inconnus, nulls, note
      chiffrée) avec leur forme canonique **et** leur empreinte.
- [x] La spécification est écrite dans `docs/ARCHITECTURE.md` (section « Empreinte canonique »).

## Notes techniques
- S'inspirer de RFC 8785 (JCS) mais avec la règle des `f32` ci-dessus : la double précision de
  JCS donnerait `0.3499999940395355` pour un `0.35f`, que Kotlin n'écrit pas.

## Question au décisionnaire
Android doit-il calculer l'empreinte lui-même (FR-073, permet de n'échanger que ce qui a changé),
ou le PC se contente-t-il de recevoir tous les éléments à chaque synchro et de calculer seul ?
La fiche FR-081 suppose la première solution.

## Choix de réalisation (pour la revue)
- Module `note36-core::empreinte` (et non `note36-sync`) sur consigne du décisionnaire : le cœur
  en a besoin pour le registre (FR-076) et `note36-sync` en dépend déjà. Aucune dépendance
  ajoutée (`sha2` y était déjà).
- La forme canonique part de `serde_json::to_value(item)` (même sérialisation que
  `36note.json`), retire `openedAt`, trie les clés (`BTreeMap`) et réécrit les nombres. Les deux
  `f32` (`scale`, `largeurTelephone`) sont repris du `ImageRef` typé et écrits par `Display` de
  `f32` (plus courte écriture, jamais d'exposant) : on ne dépend pas de l'élargissement `f64` de
  `ecrire_flottant`. Les autres nombres non entiers (champs inconnus) suivent la même règle en
  `f64`.
- `empreinte(&Item) -> String` reste infaillible comme le demande la fiche : `to_value` d'un
  `Item` ne peut pas échouer (clés de tables toutes en chaînes) ; le cas est traité sans panique.
- Règle des nombres des champs inconnus ajoutée à la spécification (la fiche ne la donnait
  pas) : valeur `f64` la plus proche, même écriture que les `f32` ; entiers 64 bits exacts.
- Vecteurs : 26 cas ; chaque cas dit si l'entrée est complète et si elle porte des champs
  inconnus, pour qu'Android vérifie ces derniers sur l'arbre `JsonElement` (son `Item` les perd).
  Le test `empreinte::tests::vecteurs_rust` revérifie le fichier à chaque `cargo test`.
- Le D-005 répond à la « Question au décisionnaire » : Android calcule l'empreinte lui-même.

## Retour de revue (2026-12-14)
Rejoué sur 70ce980 : clippy et tests verts ; `cargo run -p note36-core --example empreintes`
régénère `empreintes.json` à l'octet près ; les 26 `sha256(formeCanonique) == empreinte`
revérifiés hors Rust (Python) ; jeu de champs de la forme canonique identique à `Models.kt`
(`Item`, `Block`, `ImageRef` dont `largeurPc`, `LockInfo`) ; tri par points de code, échappements,
entiers 64 bits et placement dans `note36-core` (consigne du décisionnaire) : bons.

1. **Bloquant — la règle des flottants n'est pas univoque.** `docs/ARCHITECTURE.md`, section
   « Empreinte canonique », règles 6 et 7 : « la plus courte suite de chiffres significatifs qui
   se relit en le même `f32` ». Pour un `f32` quelconque, **plusieurs** écritures de cette
   longueur minimale se relisent souvent en la même valeur (mesuré : 41 % de 200 000 `f32` tirés
   dans [0,125 ; 2[). Exemple : le `f32` 0x3F0973B4 (≈ 0,5369217396) n'a aucune écriture à
   7 chiffres, et six à 8 chiffres : `0.53692171` … `0.53692176`. Rust (`Display`) écrit
   `0.53692174`, la **plus proche** de la valeur exacte ; la spécification ne le dit pas, et
   Android peut légitimement en écrire une autre. Or `largeurTelephone` est une fraction libre
   (redimensionnement au doigt) : l'empreinte divergerait sur une image sur deux environ, donc
   faux changements et faux conflits en synchro (FR-076/078/081).
   Attendu : ajouter « et, à longueur égale, celle qui est la plus proche de la valeur exacte du
   `f32` (resp. `f64`) » (dire aussi le cas d'égalité, par exemple chiffre final pair, même s'il
   ne se présente pas en pratique).
2. **Bloquant — la méthode proposée à Android ne garantit pas la règle.** Même section,
   « Pour Android » : `BigDecimal(Float.toString())` suppose que `Float.toString()` rend la plus
   courte écriture et la plus proche ; ce n'est garanti que depuis le JDK 19 (avant, et dans
   l'implémentation d'ART, des écritures non minimales existent). Attendu : une méthode qui ne
   dépend pas de `Float.toString()`, par exemple pour `p` de 1 à 9 :
   `BigDecimal(x.toDouble()).round(MathContext(p, RoundingMode.HALF_EVEN))`, s'arrêter au premier
   dont `.toFloat() == x`, puis `stripTrailingZeros().toPlainString()` (`0` pour une valeur nulle)
   — ce qui donne exactement la plus courte puis la plus proche, comme Rust.
3. **Vecteurs insuffisants pour attraper ce défaut** : `tests/vecteurs/rust/empreintes.json` ne
   contient que des flottants « ronds » (0, 0.15, 0.35, 0.5, 1, 1.5, 0.00001), pour lesquels toutes
   les méthodes s'accordent. Attendu : au moins 3 cas d'images à `scale` / `largeurTelephone`
   quelconques dont l'écriture la plus courte n'est pas unique (par exemple
   `f32::from_bits(0x3F0973B4)` → `0.53692174`, une fraction issue d'une division du type
   largeur / largeur d'écran, choisie pour que l'écriture minimale ne soit pas unique —
   `317f / 1080f` ne convient pas, elle l'est —, et une valeur à 9 chiffres significatifs), plus un test unitaire de
   `ecrire_f32` sur ces valeurs, et un cas analogue en `f64` dans un champ inconnu.

## Suites du retour de revue (D-023)
1. Règle univoque : `ecrire_f32` / `ecrire_f64` arrondissent la valeur exacte à n = 1, 2… (9 ou
   17) chiffres par `format!("{:.*e}", n - 1, x)` (arrondi exact, égalité au pair — vérifié :
   `0.25` → `2e-1`, `0.375` → `3.8e-1`), gardent le premier n qui se relit par `str::parse`, puis
   réécrivent en positionnel (`positionnelle`). Recoupé par une implémentation Python
   indépendante (`decimal` exact, intervalle d'arrondi exact) sur 298 801 `f32`/`f64` tirés au
   hasard : 0 écart. ⚠️ D-023 diffère de `Display` de Rust dans les égalités parfaites (`Display`
   arrondit « au-dessus ») : 112 `f32` sur 2^25 dans [0,125 ; 2[, par exemple 0.345703125 →
   `0.34570312` (D-023) contre `0.34570313` (`Display`). Le cas est dans les vecteurs.
2. `docs/ARCHITECTURE.md`, règles 6 et 7 et « Pour Android » : D-023 au caractère près ; méthode
   Android par `BigDecimal(x.toDouble()).round(MathContext(n, HALF_EVEN))`, jamais
   `Float.toString()`.
3. Vecteurs : 32 cas (5 nouveaux) — `image-fraction-quelconque` (0x3F0973B4 écrit `0.53692171`
   → `0.53692174` ; 611/1080), `image-fractions-ecran` (907/1080, 1013/1920),
   `image-neuf-chiffres` (0x3DCCCCD3 → `0.100000046` ; 287/1080), `image-egalite-au-pair`
   (0.345703125, 0.126953125), `champs-inconnus-f64` (`0.30000000000000003`,
   `0.38461538461538461`, `0.14285714285714284`, `1125899906842624.25` → `…624.2`). Chaque entrée
   est écrite exprès par une autre écriture que la canonique. Le cas `tableau-cles-android`
   (`cellSpans` « 0:1 ») est gardé. Tests `ecrire_f32_selon_d023` (12 valeurs, dont sous-normal
   et `f32::MAX`, plus la vérification des littéraux d'entrée via serde_json) et
   `ecrire_f64_selon_d023`.

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-13 Dépile : livrée — `note36-core::empreinte` (forme canonique, SHA-256), spécification
  dans `docs/ARCHITECTURE.md`, 26 vecteurs `tests/vecteurs/rust/empreintes.json` ; 14 tests,
  commit 668bb54.
- 2026-12-14 Review : REFUSÉE — règle des flottants ambiguë (plusieurs écritures les plus
  courtes possibles, 41 % des `f32` quelconques ; Rust prend la plus proche sans que la
  spécification le dise), méthode Android fondée sur `Float.toString()`, vecteurs sans flottant
  « quelconque ». Le reste (forme canonique, tri, échappements, entiers, déterminisme, vecteurs
  régénérés à l'identique) est bon.
- 2026-12-17 Dépile : livrée à nouveau — écriture des flottants selon D-023, spécification et
  32 vecteurs, tests `ecrire_f32_selon_d023` / `ecrire_f64_selon_d023` ; commit 42124ed, rétabli
  par c76f287 (le commit 2221098 l'avait repris par un index périmé).
- 2026-12-17 Review : ACCEPTÉE — D-023 respectée au caractère près : `ecrire_f32`/`ecrire_f64`
  recoupés par une référence indépendante (Python, `decimal` exact, relecture f32 exacte) sur
  60 000 valeurs dont 166 égalités parfaites : 0 écart ; 0x3F0973B4 → `0.53692174`, 0x3EB10000 →
  `0.34570312`. Vecteurs « quelconques » (écriture la plus courte non unique), égalités au pair,
  `champs-inconnus-f64` et `cellSpans` « 0:1 » présents ; 32 vecteurs régénérés à l'identique ;
  ARCHITECTURE.md conforme (Android : BigDecimal HALF_EVEN, jamais `Float.toString()`).
  Clippy et tests du workspace verts. Remarque hors fiche : la lecture serde d'un `f32` passe par
  un `f64` (double arrondi) ; sur les 2^31 `f32` positifs, un seul (0x15AE43FD, ≈ 7,04e-26) se
  relit en son voisin depuis son écriture D-023 : sans effet pratique pour `scale`.
