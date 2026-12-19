# FR-002 — [Android] Vecteurs de test croisés produits par Android
- Priorité : P0
- Jalon : M1 · Crates : android · Dépend de : —
- Taille : S

## Besoin
Le cahier exige des tests croisés : la compatibilité « octet pour octet » ne se prouve qu'avec des
données produites par le **vrai** code Kotlin de 36Note (chiffrement, images, document, Markdown).

## Critères d'acceptation
- [x] Nouveau test JVM `app/src/test/java/com/note36/app/data/VecteursCroisesTest.kt`
      (Robolectric si `android.util.Base64` l'exige) qui écrit dans `app/build/vecteurs-36note/` :
  - [x] `chiffrement.json` : au moins 10 cas `{motDePasse, sel, iterations, cleDerivee, clair,
        charge}` (base64 pour les octets) produits par `Crypto.deriveKey` et `Crypto.encrypt` :
        mots de passe ASCII, accentués (`Éléphant à l'été`), avec émoji hors BMP (`😀🔐 clé`), de
        200 caractères ; itérations 120 000 **et** 210 000 ; clairs vide, ASCII, accentué, émoji,
        100 Kio pseudo-aléatoires (graine fixe).
  - [x] `verrou.json` : 3 `LockInfo` issus de `Crypto.createLock`, avec le bon mot de passe et un
        mauvais.
  - [x] `note-protegee.json` : un `Item` protégé dont `encrypted` est produit par
        `NoteAccess.encodeBlocks` (ou la même sérialisation `repo.json`), son mot de passe et la
        liste de blocs attendue en clair.
  - [x] `image.json` : un PNG 2 × 2 inventé (base64), l'`ImageRef` et le contenu du fichier `.img`
        produits par `ImageStore.enregistrerOctets`.
  - [x] `document.json` : un `Note36Document` produit par `Exporter.toNote36` couvrant dossier
        racine, sous-dossier, note TEXT/BULLET/NUMBERED/TABLE (avec `cellSpans`)/IMAGE, portions
        avec tous les attributs, `alignement` CENTRE, note épinglée, note temporaire, dossier
        protégé avec un enfant chiffré, `LockInfo.biometric` factice, et la carte `images`.
  - [x] `markdown.json` : sorties de `Exporter.noteToMarkdown` et `Exporter.folderToMarkdown` sur ce
        document, avec la date de référence et le fuseau employés.
- [x] Toutes les données sont **inventées** (aucune note réelle).
- [x] `./gradlew testDebugUnitTest --tests "*VecteursCroisesTest*"` vert.
- [x] Les fichiers sont copiés dans le dépôt Windows sous `tests/vecteurs/android/`, avec
      `tests/vecteurs/LISEZ-MOI.md` décrivant le format de chaque fichier et la version Android
      (1.25) qui les a produits. Les noms choisis ne tombent sous aucune règle du `.gitignore`
      Windows (`*.36note`, `36note.json`, `*password*`, `*mot-de-passe*`, `config.json`…) : vérifié
      par `git check-ignore`.
- [x] Aucun code de production Android modifié (test seulement : pas d'entrée `Changelog.kt`).
      Commit local dans le dépôt Android, **jamais de push**.

## Notes techniques
- Fichiers Android : `data/Crypto.kt`, `data/NoteAccess.kt`, `data/ImageStore.kt`,
  `data/exchange/Exporter.kt`, `data/NotesRepository.kt` (objet `json`).
- `Crypto.encrypt` tire son IV au hasard : ce n'est pas gênant, le vecteur enregistre la charge
  produite et Rust doit la déchiffrer.
- ⚠️ Sous Robolectric, le fournisseur cryptographique est celui de la JVM (SunJCE), pas celui
  d'Android (Conscrypt / BouncyCastle). L'encodage du mot de passe en UTF-8 par PBKDF2 est le même
  en principe, mais si un téléphone ou un émulateur est disponible, faire aussi tourner la
  vérification en test instrumenté (`androidTest`) ; sinon le noter dans le journal de la fiche.

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-13 Dépile : livrée — test Android `VecteursCroisesTest` (5 tests Robolectric SDK 33,
  ignorés sans `NOTE36_VECTEURS`, vérifié : 5 ignorés dans la suite ordinaire, 5 verts avec la
  variable), commit Android `e9ec6d4` (local, non poussé, test seulement, pas d'entrée
  `Changelog.kt`). Six fichiers copiés dans `tests/vecteurs/android/` + `tests/vecteurs/LISEZ-MOI.md`
  (format, régénération avec `--rerun`) ; `git check-ignore` : aucun fichier exclu. Contre-vérifiés
  hors Kotlin (Python `hashlib` + `cryptography`/OpenSSL) : 12 dérivations et déchiffrements, 4
  verrous, note protégée, image, images du document. Écarts à la fiche : `chiffrement.json` a 12
  cas (dont NFD et un octet nul), `verrou.json` un 4ᵉ verrou ancien sans `iterations` ; le
  contenu exact du `.36note` est rangé en chaîne (`note36Texte`) dans `document.json`, avec mots de
  passe et blocs attendus à côté. Fournisseurs sous Robolectric : PBKDF2 = SunJCE, AES-GCM =
  Conscrypt.
- 2026-12-13 Dépile : **reste à faire sur appareil** — la vérification en test instrumenté
  (`androidTest`) demande d'installer un APK de test sur le téléphone : non faite (consigne : ne
  rien installer). La dérivation PBKDF2 du fournisseur Android (BouncyCastle/Conscrypt) n'est donc
  pas encore confrontée à ces vecteurs ; à faire avec FR-004 ou sur un émulateur.
- 2026-12-13 Review : ACCEPTÉE — commit Android e9ec6d4 : un seul fichier de test, aucun code de
  production, non poussé (main en avance de 1). Sans `NOTE36_VECTEURS` : `Assume` dans `@Before`,
  rejoué : 5 tests ignorés, 0 échec, arbre Android inchangé. Vecteurs recontrôlés
  indépendamment (Python `hashlib` + `cryptography`) : 12 dérivations/déchiffrements (120 000 et
  210 000 itérations), 4 verrous (bon mot de passe accepté, mauvais refusé), note protégée
  (texte exact), image (PNG octet pour octet), note du coffre de `document.json`. Données
  inventées, aucun chemin du poste ni adresse ; `git check-ignore` : rien d'exclu. Défaut : à
  la livraison, `cargo test --workspace` est devenu rouge (test FR-001 sur `document.json`),
  corrigé depuis par b7580a8. Reste ouvert (non bloquant) : confrontation au fournisseur
  cryptographique d'un vrai appareil, reportée à FR-004.
