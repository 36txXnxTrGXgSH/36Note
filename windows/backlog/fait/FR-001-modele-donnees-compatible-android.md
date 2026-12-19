# FR-001 — Modèle de données compatible Android
- Priorité : P0
- Jalon : M1 · Crates : note36-core · Dépend de : —
- Taille : M

## Besoin
Toutes les crates (application, synchro, connecteur IA) manipulent les mêmes structures que
36Note Android : un fichier écrit par l'un doit être relu par l'autre sans rien perdre, y compris
les champs qu'une version future d'Android ajouterait.

## Critères d'acceptation
- [x] Module `modele` dans `note36-core` : `Item`, `ItemType`, `Block`, `BlockType`, `StyleSpan`,
      `TableData`, `ImageRef`, `LockInfo`, `Note36Document`, avec les **noms JSON exacts** de
      `Models.kt` (camelCase : `parentId`, `colorIndex`, `createdAt`, `updatedAt`, `expiresAt`,
      `lockOwnerId`, `openedAt`, `imageIds`, `headerRow`, `cellSpans`, `sizeStep`, `taillePt`,
      `largeurTelephone`, `largeurPc`, `autoRelock`, `exportedAt`…), dans l'ordre de déclaration
      Kotlin.
- [x] Valeurs par défaut identiques à Kotlin quand un champ manque : `Item` (`id` = nouvel UUID v4,
      `parentId` null, `type` NOTE, `title` "", `colorIndex` 0, dates 0, `expiresAt` null,
      `blocks` [], `encrypted` null, `lockOwnerId` null, `lock` null, `pinned` false, `openedAt` 0,
      `position` 0, `imageIds` []) ; `Block` (`id` = nouvel UUID, `type` TEXT, `text` "", `table`
      null, `spans` [], `image` null, `alignement` null) ; `StyleSpan` (`colorIndex` null,
      `sizeStep` 0, quatre drapeaux false, `highlight` null, `position` 0, `taillePt` null) ;
      `TableData` (2 × 2 cellules vides, `headerRow` true, `cellSpans` {}) ; `ImageRef` (`mime`
      "image/jpeg", `width`/`height` 0, `scale` 1.0, `version` 0, `largeurTelephone` 0.0,
      `largeurPc` 0) ; `LockInfo` (`biometric` null, `autoRelock` false, `iterations` 120000) ;
      `Note36Document` (`app` "36Note", `version` 1, `exportedAt` 0, `items` [], `images` {}).
      Un test par structure lit `{}` (ou le minimum requis) et vérifie chaque valeur.
- [x] La sérialisation écrit **tous** les champs, nuls compris (`"parentId":null`), comme
      `encodeDefaults = true` d'Android.
- [x] Chaque structure porte `#[serde(flatten)] extra: serde_json::Map<String, Value>` : un test
      ajoute `"champFutur": {"a": [1, 2.5, "é"]}` à chacune des 9 structures, relit, réécrit, et
      retrouve la valeur identique (comparaison `serde_json::Value`).
- [x] Énumérations écrites en MAJUSCULES (`FOLDER`/`NOTE`, `TEXT`/`BULLET`/`NUMBERED`/`TABLE`/
      `IMAGE`). Une valeur inconnue (`"type": "DESSIN"`) ne fait **pas** échouer la lecture : elle
      est conservée (variante `Inconnu(String)`) et réécrite telle quelle (test).
- [x] `alignement` reste une `Option<String>` (valeur inconnue conservée) ; une aide
      `Alignement::depuis(&str)` reconnaît `CENTRE`, `DROITE`, `JUSTIFIE`.
- [x] Types : `Int` → `i32`, `Long` → `i64`, `Float` → `f32`. Test : `"scale": 0.35` et
      `"largeurTelephone": 0.15` relus puis réécrits donnent `0.35` et `0.15`.
- [x] Aides : `est_dossier`, `est_note`, `est_protege` (`lock` ou `lockOwnerId` présent),
      `derniere_activite` = max(`updatedAt`, `openedAt`, `createdAt`), `TableData::nb_lignes`,
      `nb_colonnes`, `cle_cellule(l, c)` → `"l:c"` et `analyser_cle("3:1")` → `Some((3, 1))`
      (`"x:1"` → `None`).
- [x] Les bornes `start`/`end` des portions sont des indices **UTF-16** (indices de `String`
      Kotlin) : aides `utf16_vers_octet(texte, i)`, `octet_vers_utf16(texte, o)`,
      `longueur_utf16(texte)`, testées sur « é », « œ » et « 😀 » (2 unités) ; un indice au milieu
      d'une paire de substitution est ramené au début du caractère.
- [x] Constantes : `PALETTE_TAILLE = 29`, `TAILLES_POINTS = [8, 9, 10, 11, 12, 14, 16, 18, 20, 24,
      28, 36, 48, 72]`, `LARGEUR_PC_MAX = 4000`, `FRACTION_MIN = 0.15`.
- [x] Test d'aller-retour sur un document d'exemple **inventé** couvrant tous les types (dossier,
      sous-dossier, note à 5 types de blocs, portions avec tous les attributs, cellules mises en
      forme, image, verrou, note chiffrée, note temporaire, note épinglée) : entrée complète →
      lecture → écriture → `Value` identique à l'entrée.
- [x] Le document Android `tests/vecteurs/android/document.json` (FR-002), une fois disponible,
      se relit et se réécrit à l'identique (test activé dès que le fichier existe).

## Notes techniques
- Référence : `com/note36/app/data/Models.kt` du projet Android (chemins Android relatifs à
  `app/src/main/java/`). Le comportement Android fait foi.
- ⚠️ Le fichier de stockage `36note.json` d'Android n'est **pas** une liste nue d'`Item` : c'est un
  `Note36Document` (avec `images` vide), voir `NotesRepository.writeNow`. Le `.36note` a le même
  format, `images` rempli.
- Pièges de `#[serde(flatten)]` : incompatible avec `deny_unknown_fields` ; vérifier que les
  nombres flottants passent sans perte à travers le tampon de `flatten` (test ci-dessus).
  `serde_json` a déjà `preserve_order` : l'ordre des champs inconnus est gardé.
- Aucune donnée propre au PC dans ces structures (cahier, § 2).

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-13 Dépile : livrée — module `modele` (7 structures + 2 énumérations tolérantes, aides,
  indices UTF-16, constantes), 21 tests. Le test du document Android (FR-002) est sauté tant que
  `tests/vecteurs/android/document.json` n'existe pas. Remarques : les énumérations ne portent pas
  d'`extra` (ce sont des chaînes) mais gardent leur valeur inconnue (`Inconnu`) ; `cellSpans` et
  `images` sont réécrits dans l'ordre des clés ; `analyser_cle` rend des `usize` (clé négative →
  `None`) ; les f32 sont écrits par leur plus courte écriture décimale, y compris vers un
  `serde_json::Value`. Commit « FR-001 : Modèle de données compatible Android ».
- 2026-12-13 Review : ACCEPTÉE — clippy et tests verts (jugé sur b7580a8, 28 + 39 tests). Noms
  JSON, ordre Kotlin, valeurs par défaut, `extra` dans les 7 structures, `Inconnu` des
  énumérations : conformes à `Models.kt` (relu). Contre-épreuve de la revue (test jetable, non
  commité) : `itemTexte`, `blocsEnClairTexte`, `imageRefTexte`, `lockTexte` d'Android réécrits
  **octet pour octet** ; `note36Texte` (mis en page à 4 espaces) identique à l'ordre des clés de
  `cellSpans` près (`BTreeMap`) ; portions derrière émojis du vecteur bien recalées par
  `utf16_vers_octet`. Défaut constaté : le test du document Android lisait le vecteur comme un
  `Note36Document` nu ; `cargo test` a été rouge de c059c7f à b7580a8 (corrigé dans le commit
  FR-007, qui lit `note36Texte`). Pistes non bloquantes : garder l'ordre d'origine de
  `cellSpans`/`images` (`IndexMap`) si une comparaison texte est un jour voulue ; activer
  `float_roundtrip` de serde_json pour les flottants des champs inconnus.
