# FR-003 — Chiffrement compatible Android
- Priorité : P0
- Jalon : M1 · Crates : note36-core · Dépend de : FR-001, FR-002
- Taille : M

## Besoin
Les notes protégées doivent s'ouvrir indifféremment sur le téléphone et sur le PC : même dérivation
de clé, même chiffrement, même format de charge (cahier § 2.1, DÉCIDÉ).

## Critères d'acceptation
- [x] Module `chiffrement` : `deriver_cle(mot_de_passe: &str, sel: &[u8], iterations: u32) -> Cle`
      (PBKDF2-HMAC-SHA256, mot de passe en UTF-8 sans normalisation, 32 octets).
- [x] `chiffrer(&Cle, clair: &[u8]) -> String` : IV de 12 octets tiré par le générateur du système,
      AES-256-GCM, étiquette 128 bits, résultat `base64_standard_avec_remplissage(iv ‖ chiffré ‖
      étiquette)` sans retour à la ligne ; `chiffrer_texte` pour une chaîne UTF-8.
- [x] `dechiffrer(&Cle, charge: &str) -> Result<Vec<u8>, ErreurChiffrement>` avec erreurs typées :
      base64 invalide, charge trop courte (< 28 octets), authentification échouée ;
      `dechiffrer_texte` (UTF-8 invalide → erreur). Le décodage tolère les blancs ASCII.
- [x] `creer_verrou(mot_de_passe) -> (LockInfo, Cle)` : sel de 16 octets aléatoires, 210 000
      itérations, `check` = chiffré de `36note-unlock-check-v1`, `biometric` null, `autoRelock`
      false. `verifier(&LockInfo, mot_de_passe) -> Option<Cle>` utilise `lock.iterations` ;
      `verifier_cle_brute(&LockInfo, &[u8]) -> Option<Cle>`.
- [x] `Cle` efface sa mémoire à la destruction et son `Debug` affiche `Cle(***)` (test).
- [x] Tests croisés sur `tests/vecteurs/android/` : 100 % des cas de `chiffrement.json` donnent le
      clair attendu **et** la même clé dérivée ; `verrou.json` : bon mot de passe → `Some`, mauvais
      → `None` ; `note-protegee.json` : blocs déchiffrés égaux aux blocs attendus ; `image.json` :
      octets du PNG identiques.
- [x] Vecteurs inverses : un exemple `cargo run -p note36-core --example vecteurs` écrit
      `tests/vecteurs/rust/` au même format (`chiffrement.json`, `verrou.json`,
      `note-protegee.json`, `image.json`) plus `document.json` (le document Android relu puis
      réécrit par Rust, avec un champ inconnu ajouté) ; ces fichiers sont versionnés et consommés
      par FR-004.
- [x] Un aller-retour Rust → Rust (1 000 clairs aléatoires de 0 à 64 Kio) réussit ; une charge
      altérée d'un bit est refusée.
- [x] Aucun mot de passe, clé ou clair dans les messages d'erreur, `Debug` ou journaux.

## Notes techniques
- Référence : `data/Crypto.kt`. Dépendances déjà dans l'espace : `aes-gcm`, `pbkdf2` (hmac),
  `sha2`, `rand`, `base64`. Ajouter `zeroize` (à signaler à Maintien).
- Android exige `raw.size > 12` ; Rust exige au moins IV + étiquette (28 octets).
- La dérivation à 210 000 tours est lente sans optimisation : le profil dev optimise déjà les
  dépendances (`opt-level = 2`).

## Notes de livraison
- `chiffrer`, `chiffrer_texte` et `creer_verrou` rendent un `Result` (erreur `TropLong`) : la
  bibliothèque AES-GCM refuse un clair de plus de 64 Gio, et le dépôt interdit `expect` hors
  tests. Ce cas ne se produit pas en pratique.
- Le décodage base64 tolère aussi l'absence de remplissage (comme le décodeur d'Android).
- Itérations nulles ou négatives dans un `LockInfo` : `verifier` rend `None` (Android lèverait
  une exception, rattrapée en `null`). Aucun plafond sur les itérations (comme Android).
- Dépendances : `zeroize` (D-013) ; `aes` 0.8 en dépendance directe (déjà tirée par `aes-gcm`,
  même version) uniquement pour son option `zeroize`, et l'option `zeroize` d'`aes-gcm`.

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-13 Dépile : livrée — module `chiffrement` (Cle effacée, PBKDF2, AES-256-GCM, verrous), 30 tests (vecteurs Android et Rust), exemple `vecteurs` → `tests/vecteurs/rust/`, commit 24295ff.
- 2026-12-14 Review : ACCEPTÉE — rejoué sur 011260f (worktree) : fmt, clippy `-D warnings` et
  `cargo test --workspace` verts. Comparé à `Crypto.kt` ligne à ligne : PBKDF2-HMAC-SHA256 UTF-8
  sans normalisation, `lock.iterations` (défaut 120 000 du modèle), AES-256-GCM IV 12 o tiré par
  `OsRng`, étiquette 128 bits, base64 standard avec remplissage sans retour, jeton
  `36note-unlock-check-v1`. Vecteurs Android tous vérifiés : 12/12 cas de `chiffrement.json`
  (clé dérivée **et** clair, NFC/NFD distincts), 4/4 verrous dont l'ancien sans `iterations`,
  `note-protegee.json` à l'octet près, `image.json`, coffre et images de `document.json`.
  `Cle` : boîte effacée à la destruction, `Debug` muet, aucun secret dans les erreurs (test).
  Dépendance `aes` **justifiée** : dans aes-gcm 0.10.3, l'option `zeroize` n'efface que la clé
  GHASH locale et n'active pas `aes/zeroize` ; seule la dépendance directe (même 0.8.4, déjà
  dans `Cargo.lock`, aucune caisse nouvelle) fait effacer les sous-clés AES. Restes mineurs,
  acceptés : l'état GHASH (`polyval`, sans son option `zeroize`), l'état HMAC de PBKDF2 et les
  tampons intermédiaires ne sont pas effacés ; `deriver_cle(…, 0)` compte un tour là où Android
  lèverait (inaccessible par `verifier`, qui refuse 0).
