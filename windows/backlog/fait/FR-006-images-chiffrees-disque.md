# FR-006 — Images chiffrées sur disque
- Priorité : P1
- Jalon : M1 · Crates : note36-core · Dépend de : FR-003
- Taille : M

## Besoin
Les images vivent dans `images/<id>.img`, chiffrées avec leur propre clé rangée dans le bloc,
exactement comme `ImageStore` d'Android ; l'export `.36note` et la synchro les transportent telles
quelles. Le décodage des pixels est l'affaire de l'application (FR-037, FR-063).

## Critères d'acceptation
- [x] Module `images` : `fichier(dossier_donnees, id)` → `images/<id>.img` ; un identifiant hors
      `[A-Za-z0-9-]{1,64}` est refusé (test avec `../x` et `a\b`).
- [x] `enregistrer_octets(dossier, octets, mime, largeur, hauteur) -> Result<ImageRef>` : clé de 32
      octets aléatoires, id UUID v4, fichier = texte base64 du chiffré, écriture atomique ;
      `ImageRef.key` = base64 de la clé.
- [x] `ressemble_a_une_image(octets)` et `type_conserve(octets)` reconnaissent exactement les mêmes
      signatures que `ImageStore.kt` (JPEG, PNG, GIF8, RIFF…WEBP, BM, `ftyp` à l'octet 4 ; moins de
      12 octets → non) : un test par signature et des contre-exemples.
- [x] `lire(dossier, &ImageRef) -> Result<Vec<u8>>`, `lire_chiffre(id) -> Option<String>`,
      `reposer_chiffre(id, contenu)` qui **n'écrase jamais** un fichier existant (test),
      `remplacer_chiffre(id, contenu)` (pour une rotation reçue par synchro), `effacer(ids)`.
- [x] Refus au-delà de `OCTETS_MAX = 16 Mio`.
- [x] `sans_metadonnees_jpeg(octets)` : portage exact de `sansMetadonnees` (APP1 et APP13 retirés,
      APP2 gardé, octets de remplissage, fichier mal formé rendu intact) ; tests sur des JPEG
      fabriqués octet par octet.
- [x] Le vecteur Android `image.json` se lit (octets du PNG identiques), et une image écrite par
      Rust est dans le vecteur `tests/vecteurs/rust/image.json` (FR-003).

## Notes techniques
- Référence : `data/ImageStore.kt`. Le redressement EXIF, la rotation et le réencodage viennent
  en FR-063/FR-064 (ils exigent un décodeur d'images, côté application).
- Les images d'une note protégée sont protégées par construction : leur clé est dans le bloc
  chiffré.

## Notes de livraison
- Les fonctions prennent le dossier des données (`Emplacement::racine()`), y compris
  `lire_chiffre`, `reposer_chiffre`, `remplacer_chiffre` et `effacer`.
- `lire_chiffre` rend `Result<Option<String>>` : `None` = fichier absent, une erreur d'accès
  n'est pas confondue avec une absence. `reposer_chiffre` rend `true` s'il a écrit.
- `enregistrer_octets` exige une signature d'image (`PasUneImage`), comme Android, et garde les
  octets tels quels (pas de retrait EXIF implicite : c'est l'appelant, FR-063).
- `OCTETS_MAX` ne s'applique qu'à `enregistrer_octets` : un fichier déjà chiffré reçu par
  import ou synchro n'est jamais refusé pour sa taille (Android peut en produire de plus gros
  après réencodage).
- `effacer` ignore les fichiers absents et les identifiants invalides, rend le nombre effacé.
- Le trousseau (FR-005) recalcule désormais `imageIds` par `images::referencees`. L'exemple
  `vecteurs` écrit `image.json` par `enregistrer_octets`.

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-14 Dépile : livrée — module `images` (fichiers .img chiffrés, signatures, JPEG sans métadonnées, réinstallation sans écrasement), 21 tests, commit 59119c7.
- 2026-12-14 Review : ACCEPTÉE — rejoué sur 70ce980 (clippy -D warnings et cargo test --workspace
  verts). Portage fidèle de `ImageStore.kt` : signatures de `ressembleAUneImage` / `typeConserve`
  identiques (moins de 12 octets → non), `sansMetadonnees` recopié branche par branche (APP1 et
  APP13 retirés, APP2 gardé, remplissage, mal formé rendu intact), image gardée telle quelle,
  `reposer_chiffre` n'écrase jamais (test), identifiants `[A-Za-z0-9-]{1,64}` vérifiés par toutes
  les fonctions (`..`, `\`, `/`, `:`, NUL refusés, tests), vecteurs Android et Rust relus ;
  `trousseau.rs` délègue `imageIds` à `images::referencees` sans changement de comportement.
  Défauts mineurs à reporter (fiche à créer) : (1) les temporaires orphelins de `images\`
  (`<id>-<uuid>.tmp` laissés par un plantage pendant `ecrire_atomique`) ne sont jamais nettoyés :
  `charger_brut` (`magasin/donnees.rs`) n'appelle `nettoyer_temporaires` que sur la racine — FR-096
  renvoyait ce point à FR-006, il n'est fait par aucune des deux ; (2) les noms réservés de
  Windows (`CON`, `NUL`, `AUX`, `COM1`…) passent `id_valide` : sans effet sur Windows 11 (essai :
  `NUL.img` est un fichier ordinaire) et jamais produits par un UUID, mais à refuser si Windows 10
  reste visé (identifiant reçu d'une sauvegarde ou d'une synchro).
