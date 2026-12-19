# FR-073 — [Android] Empreinte canonique côté téléphone
- Priorité : P2
- Jalon : M4 · Crates : android · Dépend de : FR-072
- Taille : S

## Besoin
Le pont doit annoncer l'empreinte de chaque élément pour que le PC n'échange que ce qui a changé.

## Critères d'acceptation
- [x] Nouveau `app/src/main/java/com/note36/app/data/Empreinte.kt` : même forme canonique que
      FR-072 (arbre `JsonElement` produit par le `json` du dépôt avec `encodeDefaults`, `openedAt`
      retiré, clés triées, règle des flottants), SHA-256 en hexadécimal minuscule.
- [x] Test JVM `EmpreinteTest.kt` : 100 % des cas de `vecteurs-rust/empreintes.json` (copiés depuis
      le dépôt Windows) donnent la même forme canonique et la même empreinte.
- [ ] Calcul de 2 000 éléments < 500 ms sur le téléphone de référence (mesure notée).
      → mesuré sur la JVM des tests seulement : 65 ms (test `deux mille elements…`, seuil
      500 ms) ; pas d'installation sur le téléphone (consigne du décisionnaire), mesure à faire
      à la prochaine livraison.
- [x] `./gradlew testDebugUnitTest` vert (303 tests, 0 échec, 7 sautés : les 5 de
      `VecteursCroisesTest` sans `NOTE36_VECTEURS`, captures, navigateur) ; commit local, jamais
      de push.
- [ ] Entrée dans `data/Changelog.kt` : **reportée** à la prochaine livraison (consigne du
      décisionnaire : ni versionCode, ni versionName, ni Changelog maintenant).

## Notes techniques
- Attention à `Float.toString()` de Kotlin (`1.0E-5`, `1.0`) : normaliser selon la règle FR-072.

## Réalisation (pour la revue)
- Dépôt Android, commit 89ecb34 « Synchronisation : empreinte canonique d'un élément » :
  `data/Empreinte.kt`, `test/.../data/EmpreinteTest.kt`, ressource
  `app/src/test/resources/vecteurs-rust/empreintes.json` (copie exacte du fichier Windows).
- `Empreinte.de(item)`, `formeCanonique(item)` (arbre `encodeToJsonElement` avec le réglage de
  `NotesRepository.json`, vérifié par un test), `formeCanonique(JsonElement)` pour les arbres à
  champs inconnus, `sha256`, `plusCourt(Float|Double)`.
- Plus courte écriture **calculée** (BigDecimal à p chiffres croissants + relecture
  `toFloat`/`toDouble`, voisines comprises près des puissances de deux) au lieu de
  `Float.toString()`, qui n'est garantie la plus courte que depuis Java 19 : le téléphone a sa
  propre bibliothèque. Test : identique à Java 21 sur 20 000 `Float` et 20 000 `Double` tirés au
  hasard et sur k/1000.
- Vecteurs : les 24 cas sans champ inconnu sont reproduits par le chemin réel (`Item` relu puis
  canonisé) ; les 2 cas à champs inconnus (que l'`Item` d'Android perd) et toutes les entrées
  complètes sont reproduits sur l'arbre JSON.
- Remarque : les vecteurs Rust utilisent des clés `cellSpans` « 0,1 » alors qu'Android écrit
  « 0:1 » (`TableData.parseKey`) ; sans effet sur l'algorithme, mais un vecteur au vrai format
  serait plus parlant (suite possible de FR-072).

## Alignement sur D-023 (suite du refus de FR-072)
- `Empreinte.plusCourt(Float|Double)` suit D-023 : pour n = 1.. (9 ou 17),
  `BigDecimal(x.toDouble()).round(MathContext(n, HALF_EVEN))`, premier n qui se relit, puis
  `stripTrailingZeros().toPlainString()`. Plus de voisines ni de « plus proche » à choisir, et
  jamais `Float.toString()`.
- La relecture est faite en arithmétique exacte (le décimal doit tomber strictement entre les
  milieux qui séparent la valeur de ses voisins, ou sur l'un d'eux si la mantisse est paire) :
  c'est la lecture correctement arrondie, sans dépendre de `String.toFloat()` du téléphone.
- Tests : `flottants quelconques selon D-023` (mêmes valeurs que `ecrire_f32_selon_d023` et
  `ecrire_f64_selon_d023` côté Rust, littéraux d'entrée des vecteurs compris) ; le test
  « identique à Java 21 » est remplacé par `relecture exacte identique a la lecture de Java 21`
  (D-023 avec `toFloat`/`toDouble` de la JVM contre la relecture exacte, 20 000 `Float`,
  20 000 `Double`, k/1000).
- Vecteurs recopiés : 32 cas, tous reproduits (29 par le chemin réel `Item`, les autres sur
  l'arbre JSON).

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-14 Dépile : livrée — `Empreinte.kt` + `EmpreinteTest` (10 tests, 26 vecteurs reproduits),
  dépôt Android commit 89ecb34 ; suite Android verte (303 tests).
- 2026-12-17 Dépile : alignée sur D-023 — `plusCourt` par arrondi HALF_EVEN de la valeur exacte
  et relecture exacte, 32 vecteurs reproduits ; suite Android verte (319 tests, 0 échec, 7 sautés) ; dépôt Android
  commit c7adf07.
- 2026-12-17 Review : ACCEPTÉE — `Empreinte.plusCourt` suit D-023 (BigDecimal de la valeur exacte,
  HALF_EVEN, premier n qui se relit, relecture exacte par les milieux, voisins asymétriques aux
  puissances de deux, plus grand fini sans voisin) ; aucun usage de l'écriture de
  `Float.toString()`. Vecteurs Android identiques à ceux de Windows (32 cas). Suite Android
  rejouée sur c7adf07 dans un worktree temporaire : 319 tests, 0 échec, 7 sautés
  (EmpreinteTest : 11). Mesure sur le téléphone et Changelog reportées (D-022).
