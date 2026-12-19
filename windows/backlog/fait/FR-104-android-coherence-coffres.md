# FR-104 — Android : cohérence des coffres à l'import et à la synchro (D-028)
- Priorité : P0 · Jalon : M4 · Crates : — (dépôt Android) · Dépend de : FR-081
- Taille : S

## Besoin
`mergeDocument` (import `.36note`, version 1.25 publiée) peut faire entrer une note en clair
dans un coffre existant si le fichier contient un dossier de même chemin et de même `LockInfo`.
Même règle que la synchro (FR-081) : une seule fonction, D-028.

## Critères d'acceptation
- [x] Fonction unique d'invariant des coffres dans `data/`, appelée par `SyncApi.appliquer` et
      par le parcours d'import, sur l'état final, sous le verrou d'écriture.
- [x] Coffre ouvert : les éléments en clair entrants sont chiffrés ; coffre fermé : refus,
      rien n'est écrit, message clair à l'utilisateur (« Ouvrez d'abord le dossier protégé »).
- [x] Tests : sauvegarde ancienne d'un coffre + note en clair (ouvert / fermé), note remplacée
      dans un coffre, lock retiré.
- [ ] Entrée `Changelog.kt` à la livraison (D-022) mentionnant la correction de sécurité :
      reporté à la livraison (D-022).

## Réalisation (pour la revue)
- `data/Coffres.kt` (dépôt Android) : `Coffres.verifier(final, ecrits, avant, retires, cle,
  chiffrer)` rend `Conforme(elements, chiffres)` ou `Refus(ferme, raison, elements, porteurs)`.
  Règles 1 à 4 de D-028 ; seuls les éléments touchés par l'opération sont examinés.
- Synchro : `SyncApi.calculer` l'appelle sur l'état final, sous `verrouEcriture` (voir FR-081).
- Import : `NotesViewModel.mergeDocument` écrit désormais par `NotesRepository.updateSi { … }`
  (nouveau : `update` qui peut renoncer, sous le même verrou) ; l'état final = base actuelle +
  remplacés + insérés est vérifié dans la transaction. Coffre ouvert : le contenu en clair est
  chiffré (remplace l'ancienne fonction `protect`, limitée au dossier d'accueil) ; coffre fermé :
  rien n'est écrit, `importMessage` = « Ouvrez d'abord le dossier protégé « <nom> », puis relancez
  l'import : rien n'a été importé. », retour `IMPORT_REFUSE` (-2) ; `MainActivity`,
  `BrowserScreen`, `SettingsScreen` et `confirmPendingImport` n'affichent alors pas de second
  message contradictoire. Écart irréparable : « Sauvegarde refusée (…) : rien n'a été importé. »
- Tests : `ui/ImportCoffresTest` (5, parcours réel du ViewModel) — ancienne sauvegarde du coffre
  + note en clair, coffre ouvert (chiffrée, lisible) / fermé (refus, base identique, message) ;
  note remplacée dans le coffre (même `LockInfo`, stratégie « remplacer ») ouvert / fermé ;
  sauvegarde sans le verrou (le coffre garde verrou et note chiffrée, copie « (importé) » à
  côté). `data/CoffresTest` (9) : la règle seule (dont dossier déplacé dans un coffre, contenu
  chiffré par un autre porteur, verrou propre dans un coffre, défaut ancien intouché).
- Suite Android complète : 356 tests, 0 échec, 7 sautés. Dépôt Android commit 3f37885.
  `README.md` (arbre) mentionne `Coffres.kt`.
- Changelog : reporté à la livraison (D-022).

## Journal
- 2026-12-17 Décisionnaire : créée d'après la revue de FR-017.
- 2026-12-18 Dépile : livrée — `data/Coffres.verifier` appelée par `SyncApi.appliquer` et `mergeDocument` (via `NotesRepository.updateSi`), coffre ouvert chiffré, fermé refusé (« Ouvrez d'abord le dossier protégé »), `ImportCoffresTest` 5 + `CoffresTest` 9 ; suite Android 356/0/7 ; dépôt Android commit 3f37885 ; Changelog reporté (D-022).
- 2026-12-18 Review : ACCEPTÉE — fonction unique `data/Coffres.verifier` appelée par la synchro et
  par `mergeDocument`, qui écrit désormais par `NotesRepository.updateSi` : état final vérifié
  sous le verrou d'écriture, rien d'écrit sur refus. Coffre fermé → « Ouvrez d'abord le dossier
  protégé « <titre> », puis relancez l'import : rien n'a été importé. » (seul le titre du
  dossier, en clair par conception, apparaît ; aucun contenu) ; coffre ouvert → contenu en clair
  chiffré, caches oubliés, note ouverte fermée si elle a été remplacée ou chiffrée. Tests :
  `CoffresTest` (9) et `ImportCoffresTest` (5, parcours réel du ViewModel), dont le verrou retiré.
  Suite Android : 356 tests, 0 échec, 7 sautés. Changelog reporté (D-022). Remarque commune à
  FR-017 : un élément écrit déjà chiffré pour son porteur n'est pas vérifié déchiffrable.
- 2026-12-19 Dépile : suite D-032 (4) côté Android — `Coffres.verifier` refuse un contenu arrivé déjà chiffré qui ne se déchiffre pas avec la clé de son coffre ouvert (coffre fermé : admis tel quel), 3 tests ; commit Android local d0d0434 (même livraison D-022, suite complète 361 tests, 0 échec)
