# FR-075 — [Android] Avis de suppression
- Priorité : P2
- Jalon : M4 · Crates : android · Dépend de : —
- Taille : M

## Besoin
Le téléphone doit lui aussi se souvenir de ce qu'il a supprimé, pour que la synchro propage la
suppression au lieu de recopier l'élément.

## Critères d'acceptation
- [x] Nouveau `data/Suppressions.kt` : fichier `suppressions.json` dans le stockage privé, liste
      `{id, supprimeLe, origine}`, écriture atomique (même schéma que `NotesRepository`).
- [x] Avis enregistrés pour : `NotesRepository.delete` (élément et descendants), `purgeExpired`,
      la suppression depuis le pont (`WebApi.supprimer`), et « Tout supprimer »
      (`NotesViewModel.deleteEverything`, un avis par élément) ; origine `synchro` pour les
      suppressions appliquées par FR-081 (pas de renvoi en boucle).
- [x] Conservation 180 jours, purge au démarrage ; fichier effacé par `wipe` seulement après
      écriture des avis de « Tout supprimer ».
- [x] Tests Robolectric pour chaque chemin.
- [x] Tests verts (suite Android : 317 tests, 0 échec, 7 sautés habituels) ; commit local, jamais
      de push.
- [ ] Entrée dans `data/Changelog.kt` : **reportée** à la prochaine livraison (consigne du
      décisionnaire : ni versionCode, ni versionName, ni Changelog maintenant).

## Notes techniques
- Fichiers : `data/NotesRepository.kt`, `ui/NotesViewModel.kt`, `web/WebApi.kt`,
  `data/Changelog.kt`.

## Réalisation (pour la revue)
- Dépôt Android, commit ad7c104 « Synchronisation : avis de suppression » :
  `data/Suppressions.kt` (nouveau), `data/NotesRepository.kt`, `web/WebApi.kt`,
  `test/.../data/SuppressionsTest.kt` (12 tests), `test/.../web/PontWebTest.kt` (+2 tests).
- Format de `suppressions.json` : liste JSON `[{"id","supprimeLe","origine"}]`, à côté de
  `36note.json`, jamais dedans ni dans un `.36note` (test : clés du document `36note.json`
  inchangées). Origines : `telephone`, `pont`, `expiration`, `synchro`.
- `NotesRepository.delete(id, origine = telephone)` note l'élément et ses descendants (seuls les
  éléments réellement présents) ; `purgeExpired` → `expiration` ; `WebApi.supprimer` → `pont`
  (une suppression refusée, coffre fermé, ne laisse aucun avis) ; `wipe` (appelé par
  `deleteEverything`) note un avis par élément **avant** d'effacer, et n'efface pas
  `suppressions.json` (identifiants et dates seulement, aucun contenu).
- Écriture **immédiate** des avis (petit fichier), avant l'écriture différée de `36note.json` :
  un arrêt brutal laisse au pire un avis pour un élément encore présent, retiré au démarrage.
- Choix ajouté : un élément qui réapparaît sous le **même identifiant** (synchro, `upsert`) perd
  son avis (contrôle dans `NotesRepository.update`, sans allocation tant qu'aucun avis n'est
  concerné). L'import `.36note` donne toujours de **nouveaux** identifiants (`DocumentMerge`) :
  il fonctionne comme avant et les avis des anciens identifiants restent (testé).
- Pas de suppression « vers une corbeille » sur Android (D-007) : rien à restaurer côté avis.

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-14 Dépile : livrée — `Suppressions.kt`, avis sur les quatre chemins de suppression,
  14 tests, dépôt Android commit ad7c104 ; suite Android verte (317 tests).
- 2026-12-14 Review : ACCEPTÉE — suite Android rejouée sur 4dbe4b6 : 318 tests, 0 échec (SuppressionsTest 12, PontWebTest 56). Avis notés sur les quatre chemins (avant l'écriture différée de `36note.json`, sauf `purgeExpired` où l'ordre est indifférent puisque l'écriture de la base est différée), purge à 180 jours et retrait des avis d'éléments présents au démarrage, `suppressions.json` hors de `36note.json` et des exports, jamais effacé par `wipe`. Entrée `Changelog.kt` reportée (D-022, pas un motif de refus). Remarque mineure : le repli `writeText` quand `renameTo` échoue n'est pas atomique (rare sur Android).
