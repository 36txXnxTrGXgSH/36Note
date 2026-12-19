# FR-005 — Trousseau de session et contenu des notes protégées
- Priorité : P1
- Jalon : M1 · Crates : note36-core · Dépend de : FR-003
- Taille : M

## Besoin
Équivalent de `NoteAccess` : les clés ouvertes et le contenu déchiffré vivent **uniquement en
mémoire** ; toute lecture ou écriture d'une note protégée passe par là.

## Critères d'acceptation
- [x] `Trousseau` (partageable entre fils) : `ouvrir(id_porteur, Cle)`, `fermer(id)`,
      `tout_fermer() -> bool`, `oublier(ids)`, `est_verrouille(&Item)` (`lockOwnerId` présent et
      porteur non ouvert), `cle_pour(&Item)`, `ids_ouverts()`.
- [x] `deverrouiller(&Item porteur, mot_de_passe) -> Result<(), ErreurAcces>` : mauvais mot de
      passe → `MotDePasseIncorrect`, aucune clé conservée.
- [x] `blocs_de(&Item) -> Option<Vec<Block>>` : note en clair → `blocks` ; chiffrée avec clé →
      déchiffre le JSON de la liste de blocs (mis en cache) ; sans clé → `None`.
- [x] `preparer_ecriture(&Item, blocs) -> Result<Item, ErreurAcces>` : note en clair → `blocks`
      remplacés, `encrypted` null ; protégée et ouverte → `blocks` vide, `encrypted` = nouvelle
      charge ; dans les deux cas `imageIds` recalculé depuis les blocs ; verrouillée → `Verrouille`
      et l'élément n'est pas modifié.
- [x] Le JSON chiffré est compact, tous champs écrits (comme `repo.json` d'Android) ; il est
      relisible par Android (couvert par le vecteur `note-protegee.json` de FR-003/FR-004).
- [x] `fermer(id)` efface du cache le contenu de toutes les notes que ce porteur protège (test).
- [x] 4 fils × 1 000 lectures concurrentes sans panique ni interblocage (test).
- [x] Aucune clé ni clair dans `Debug`, erreurs ou journaux (test sur le `Debug` du trousseau).

## Notes techniques
- Référence : `data/NoteAccess.kt` (le chiffrement différé `pendingEncrypt` d'Android n'est pas
  nécessaire ici : l'application regroupe elle-même ses écritures, FR-039).
- Le mot de passe saisi doit être effacé de la mémoire après dérivation (`zeroize`).

## Notes de livraison
- `deverrouiller` prend le mot de passe en `Zeroizing<String>` (effacé au retour) ; erreur
  `PasDeVerrou` si l'élément ne porte pas de verrou.
- Le cache garde la charge dont il vient : une note dont `encrypted` a changé (synchro, import)
  est redéchiffrée. `oublier` retire aussi le contenu des notes d'un porteur supprimé (Android ne
  le fait pas, mais son interface teste `isLocked` d'abord).
- `preparer_ecriture` met `updatedAt` à maintenant, comme `NotesRepository.updateItem`.
- En plus : `oublier_contenu` (`forgetContent`), `cle_de` (`keyOf`), `est_ouvert`,
  `encoder_blocs` (`encodeBlocks`). L'exemple `vecteurs` écrit désormais `note-protegee.json`
  par `preparer_ecriture`.

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-13 Dépile : livrée — module `trousseau` (clés et cache par porteur, cache validé par la charge, écriture chiffrée immédiate), 15 tests, commit e205188.
- 2026-12-14 Review : ACCEPTÉE — rejoué sur 011260f (worktree) : fmt, clippy et tests verts.
  Comportement conforme à `NoteAccess.kt` (`isLocked`, `keyFor`, `blocksOf`, `open`, `close`,
  `closeAll`, `forget`, `forgetContent`, `stageBlocks` + `flushPendingEncrypt`) ; écarts
  assumés et plus sûrs : cache validé par la charge, `oublier` retire aussi le contenu des notes
  d'un porteur supprimé, chiffrement immédiat au lieu de `pendingEncrypt`. Note verrouillée :
  ni lue (`None`) ni écrasée (`Verrouille`, élément intact, rien en cache), testé ; fermeture
  pendant un déchiffrement ou un chiffrement : rien remis en cache, écriture refusée. Reverrouiller
  détruit la `Cle` (effacée à sa destruction) et efface le texte, les cellules et les clés
  d'images en cache ; le trousseau n'écrit rien sur disque ; JSON chiffré compact, tous champs,
  égal à l'octet près à celui d'Android sur le vecteur. Mineur, non bloquant : les blocs rendus
  à l'appelant, les champs inconnus des blocs et les tampons de serde_json ne sont pas effacés
  (documenté). Restent à faire ailleurs : `cache`, `dropKey`, `rawKeyOf` d'Android (pose et
  retrait d'un mot de passe, FR-065 ; biométrie sans objet sur PC). La refactorisation de
  `ids_images` par FR-006 (commit 59119c7) relève de la revue de FR-006.
