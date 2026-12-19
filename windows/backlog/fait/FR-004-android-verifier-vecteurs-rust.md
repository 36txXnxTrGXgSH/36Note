# FR-004 — [Android] Vérifier côté Android les vecteurs produits par Rust
- Priorité : P1
- Jalon : M1 · Crates : android · Dépend de : FR-003
- Taille : S

## Besoin
Le sens inverse du test croisé : ce que le PC chiffre ou écrit doit s'ouvrir sur le téléphone.

## Critères d'acceptation
- [x] Les fichiers de `tests/vecteurs/rust/` (dépôt Windows) sont copiés dans
      `app/src/test/resources/vecteurs-rust/` du projet Android.
- [x] Nouveau test `app/src/test/java/com/note36/app/data/VecteursRustTest.kt` :
  - [x] chaque cas de `chiffrement.json` : `Crypto.deriveKey` donne la même clé et
        `Crypto.decryptToString` le clair attendu ;
  - [x] `verrou.json` : `Crypto.verify` accepte le bon mot de passe, refuse le mauvais ;
  - [x] `note-protegee.json` : le contenu chiffré par Rust se décode en liste de `Block` avec le
        `json` du dépôt, égale à la liste attendue ;
  - [x] `image.json` : `Crypto.decrypt` du contenu `.img` redonne les octets du PNG ;
  - [x] `document.json` (réécrit par Rust, champ inconnu compris) se relit avec le lecteur
        `ignoreUnknownKeys` de `NotesRepository` et `Exporter`, et ses `items` sont égaux à ceux du
        document d'origine d'Android.
- [x] `./gradlew testDebugUnitTest` vert ; aucun code de production modifié ; commit local, jamais
      de push.

## Notes techniques
- Fichiers Android : `data/Crypto.kt`, `data/NotesRepository.kt`, `data/exchange/Exporter.kt`.
- Si un appareil est disponible, la même vérification en `androidTest` lève le doute sur le
  fournisseur cryptographique (voir FR-002).
- Le test doit être écrit pour lire **tous** les fichiers présents dans `vecteurs-rust/` selon leur
  type : FR-016 (`export.json`) et FR-065 (note protégée par Rust) en ajouteront plus tard ; il
  suffira alors de recopier les vecteurs et de relancer le test.

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-14 Dépile : livrée (dépôt Android, commit local 18d6d72, aucun code de production
  modifié) — `chiffrement`, `verrou`, `note-protegee`, `image` et `document` de
  `tests/vecteurs/rust/` copiés dans `app/src/test/resources/vecteurs-rust/` (plus
  `origine-android/document.json`, le document d'Android dont Rust est parti, pour comparer les
  éléments) ; `VecteursRustTest` lit **tous** les fichiers du dossier et les reconnaît à leur
  contenu (`empreintes.json` est laissé à `EmpreinteTest` ; un type inconnu fait échouer le
  test) : `Crypto.deriveKey` / `decrypt` / `decryptToString` sur les 12 cas, `Crypto.verify`
  (bon et mauvais mot de passe, ancien verrou à 120 000 itérations), note protégée par
  `NoteAccess.open` + `blocksOf`, image par `ImageStore.fichier` + `ImageStore.lire`, document par
  `NotesRepository.readItems` (le vrai lecteur de `36note.json`) et `Exporter.parseNote36`,
  éléments égaux à ceux d'Android, coffre ouvert avec son mot de passe. Suite Android complète
  verte : 318 tests, 7 ignorés (vecteurs à la demande), 0 échec. Reste à faire : la même
  vérification sur un appareil réel (`androidTest`, fournisseur cryptographique du téléphone),
  non faite (consigne : ne rien installer sur le téléphone branché).
- 2026-12-14 Review : ACCEPTÉE — suite Android rejouée sur 4dbe4b6 (worktree temporaire) : 318 tests, 0 échec, 7 sautés habituels ; `VecteursRustTest` vert. Les six fichiers copiés sont identiques à ceux du dépôt Windows (`tests/vecteurs/rust/` et `android/document.json` pour l'origine) ; aucun code de production touché par 18d6d72. Reste, hors fiche : la même vérification sur l'appareil (fournisseur cryptographique du téléphone), à faire à la livraison Android (D-022).
