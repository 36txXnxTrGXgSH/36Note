# FR-011 — Opérations sur les éléments
- Priorité : P0
- Jalon : M1 · Crates : note36-core · Dépend de : FR-005, FR-008
- Taille : M

## Besoin
Les gestes de base communs à l'application, au connecteur IA et à la synchro : créer, renommer,
colorer, épingler, déplacer, écrire le contenu, avec les règles d'Android.

## Critères d'acceptation
- [x] Toutes les opérations passent par `Magasin::modifier` et renvoient des erreurs typées
      (élément introuvable, pas un dossier, verrouillé…) ; aucune panique sur un id inconnu.
- [x] `creer_dossier(parent, titre, couleur)` et `creer_note(parent, titre, couleur, blocs)` : id
      UUID v4, `createdAt` = `updatedAt` = maintenant (ms), `lockOwnerId` hérité du parent ; titre
      vide → « Nouveau dossier » / « Nouvelle note » ; note neuve sans blocs → un bloc TEXT vide.
- [x] Dans un dossier protégé verrouillé → `DossierVerrouille` ; ouvert → la note naît chiffrée
      (test : le texte n'apparaît pas dans le fichier brut).
- [x] `renommer`, `colorer` (index borné 0..=28), `epingler(id, bool)`,
      `definir_expiration(id, Option<i64>)`, `definir_position(id, i32)` ; chacune met `updatedAt`
      à maintenant (comme `updateItem`).
- [x] `ecrire_blocs(id, blocs)` via le trousseau (FR-005) : `imageIds` recalculé, verrouillée →
      refus sans modification.
- [x] `deplacer(id, parent)` limité aux éléments **non protégés**, de et vers des dossiers non
      protégés (le rechiffrement vient en FR-065) ; refus : cible absente ou non dossier, élément
      dans lui-même ou dans un de ses descendants.
- [x] `enfants(parent)` et `descendants(id)` ; un cycle bricolé dans le fichier ne fait pas boucler
      (test).
- [x] `purger_expirees(maintenant) -> Vec<String>` : retire les éléments dont `expiresAt <=
      maintenant` et les descendants d'un dossier expiré ; renvoie les ids retirés.
- [x] Bornes du pont Android (`WebApi.kt`) : titre nettoyé des caractères de contrôle et limité à
      200 caractères ; au plus 2 000 blocs, 200 000 caractères par bloc, tableau de 5 000 lignes ×
      100 colonnes, 10 000 caractères par cellule, 2 000 000 au total → `TropVolumineux`.
- [x] Un test par opération et par refus.

## Notes techniques
- Références : `data/NotesRepository.kt`, `ui/NotesViewModel.kt` (`createFolder`, `createNote`,
  `rename`, `setColor`, `togglePinned`, `setExpiry`, `purgeExpired`), `web/WebApi.kt` (bornes,
  `nettoyerTitre`).
- La suppression est l'objet de FR-013 (corbeille).

## Notes de livraison
- API : `Operations::new(&magasin, &trousseau)` puis les méthodes de la fiche ; `enfants_dans` et
  `descendants_dans` existent aussi en fonctions pures sur une liste d'`Item`.
- `nettoyer_titre` reprend exactement `WebApi.nettoyerTitre` : seuls les caractères sous U+0020
  (hors tabulation) sont retirés ; DEL et les contrôles C1 restent, comme sur Android. Limite de
  200 unités UTF-16 sans couper un émoji. Un renommage peut laisser un titre vide.
- Les bornes s'appliquent à `creer_note` et `ecrire_blocs`, quelle que soit l'origine.
- `deplacer` vers le dossier actuel : rien n'est écrit (Android rend `SAME_PLACE`).
- `purger_expirees` efface aussi les fichiers d'images que plus aucun élément ne cite (Android
  les laisse sur le disque) ; FR-013 y ajoutera les entrées de la corbeille.

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-14 Dépile : livrée — module `operations` (création, modifications, contenu par le trousseau, déplacement non protégé, parcours sans boucle, purge des expirées, bornes du pont), 17 tests, commit bda8aac.
- 2026-12-14 Review : ACCEPTÉE — rejoué sur 0f21dbd (clippy -D warnings et cargo test --workspace verts). Chaque opération passe par `Magasin::modifier`, erreurs typées, aucun `unwrap` sur un identifiant ; bornes et `nettoyerTitre` identiques à `WebApi.kt` (filtre < U+0020 hors tabulation, 200 unités UTF-16 sans couper un émoji : écart voulu et documenté) ; note née chiffrée dans un coffre ouvert (texte absent du fichier brut, testé) ; parcours protégé des cycles ; `purger_expirees` n'efface que les images que plus aucun élément ne cite (`imageIds`, tenu hors du chiffré comme sur Android). Remarque sans suite : `str::trim` de Rust retire aussi U+0085 en bord de titre, `trim()` de Kotlin non (sans conséquence pratique).
