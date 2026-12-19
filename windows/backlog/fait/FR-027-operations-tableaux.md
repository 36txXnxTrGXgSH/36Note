# FR-027 — Opérations sur les tableaux (TableData)
- Priorité : P1
- Jalon : M2 · Crates : note36-core · Dépend de : FR-026
- Taille : M

## Besoin
Insérer, supprimer, trier des lignes et colonnes en faisant suivre les mises en forme indexées
« ligne:colonne », exactement comme Android.

## Critères d'acceptation
- [x] Portage de `TableData` : `ajouter_ligne`, `ajouter_colonne`, `inserer_ligne(i)` et
      `inserer_colonne(i)` (indices ramenés dans les bornes), `peut_inserer_au_dessus` (jamais
      au-dessus de l'en-tête), `supprimer_ligne`/`supprimer_colonne` (au moins une gardée),
      `definir_portions_cellule`, `definir_cellule` (portions recalées), `trier_par_colonne`.
- [x] Les `cellSpans` suivent chaque opération (tests pour chaque cas de décalage).
- [x] Tri : en-tête laissé en place ; colonne numérique si toutes les cellules non vides se lisent
      comme nombres (virgule acceptée) ; cellules vides en bas ; sinon ordre alphabétique
      français : casse ignorée, accents départagés seulement à égalité (« Clou » < « Écrou » <
      « Vis ») ; tri stable.
- [x] Tests portés de `MergeAndSortTest` et `TableauPlusTest` (Android).

## Notes techniques
- Référence : `data/Models.kt` (`TableData`), `data/PageWord.kt` (`trier`).
- Collation française sans ICU possible : clé primaire = texte replié (minuscules, sans accents),
  clé secondaire = accents ; ou crate `icu_collator` si Maintien l'accepte.

## Réalisation (Dépile)
- Module `crates/note36-core/src/tableaux.rs` (+ `tableaux/tests.rs`, 31 tests) : méthodes de
  `TableData` en place (`&mut self`) ; noms en français, correspondance Kotlin en commentaire.
- **Écart de la fiche, Android fait foi** : en tri **décroissant**, Android inverse tout le
  comparateur (`comparator.reversed()`), donc les cellules vides **remontent en haut** ; porté
  tel quel et testé. Le critère « cellules vides en bas » vaut pour le tri croissant (seul cas
  testé par Android).
- Collation française maison (`comparer_francais`), sans ICU (D-013) : tests « Clou » < « Écrou »
  < « Vis », « cote » < « coté » < « côte » < « Côté », casse ignorée, `œ` = `oe`, chiffres avant
  lettres. Hors latin courant, ordre par point de code (différence possible avec ICU, sans
  enjeu pour l'instant).
- `lire_nombre` reproduit `replace(',', '.').toDoubleOrNull()` : refuse « inf », accepte
  « NaN » et « Infinity » ; les suffixes `d`/`f` et l'hexadécimal de Java ne sont pas acceptés
  (cellules de tableau, sans enjeu).
- Une clé `cellSpans` négative (« -1:0 ») est abandonnée au premier décalage, alors qu'Android
  la garderait ; une telle clé n'est jamais produite.
- Tests : tous les cas de tableau de `MergeAndSortTest` et `TableauPlusTest` (insertions entre
  lignes, entre colonnes, pas au-dessus de l'en-tête), plus un test par décalage (insertion,
  suppression, tri avec en-tête, texte modifié avec émoji), tri stable, virgule décimale.

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-13 Dépile : livrée — opérations TableData, tri français, 31 tests, commit 7fdd816.
- 2026-12-13 Review : ACCEPTÉE — rejoué sur 007a1a0 (clippy, tests : verts). Écart signalé
  vérifié dans `Models.kt` : `sortByColumn` construit un comparateur où « vide » vaut plus que
  tout (`left.isEmpty() -> 1`) puis l'inverse entier en décroissant
  (`comparator.reversed()`) ; les cellules vides remontent donc bien en tête sur Android en tri
  décroissant : le portage est exact, le critère « vides en bas » ne vaut que pour le
  croissant. Le reste suit `TableData` (indices ramenés, `moveSpans` qui abandonne les clés
  illisibles, `setCell` + `remap`, choix numérique fait une fois pour la colonne, tri stable).
  Écarts sans enjeu : `total_cmp` classe « -NaN » en tête alors que `Double.compare` met tout NaN
  en dernier ; ponctuation comparée par point de code (ICU a sa propre table).
