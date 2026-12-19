# FR-081 — [Android] Adresses `/api/sync/*` du pont
- Priorité : P2
- Jalon : M4 · Crates : android · Dépend de : FR-073, FR-075
- Taille : L

## Besoin
La synchro avec le téléphone passe par le pont de 36Note Android (cahier § 3) : il lui faut des
adresses qui échangent les éléments **tels qu'ils sont stockés** (chiffrés pour les protégés), les
images chiffrées et les avis de suppression.

## Critères d'acceptation
- [x] Nouveau réglage « Autoriser la synchronisation avec un PC », **désactivé par défaut** ; sans
      lui, toutes les adresses `/api/sync/*` répondent 403 « Synchronisation désactivée dans les
      réglages du téléphone ».
      → selon D-004 : sans le réglage « Autoriser la synchronisation par le Wi-Fi ou le
      Bluetooth » (désactivé par défaut, avertissement à l'activation), seules les connexions
      venues de `127.0.0.1` (câble USB + `adb forward`) sont servies ; les autres reçoivent 403
      « Synchronisation réservée au câble USB… », avant tout contrôle du jeton.
- [x] Jeton obligatoire, `application/json` exigé pour les écritures (règles de `WebRouter` /
      `WebApi.ecriture`).
- [x] `GET /api/sync/etat` → `{api: 1, appareil: <id stable>, version, elements: [{id, empreinte,
      modifie}], suppressions: [{id, supprimeLe}]}` (aucun titre, aucun contenu).
      → plus `origine` dans chaque avis (FR-075).
- [x] `POST /api/sync/lire {ids: [...]}` (500 au plus) → `Item` bruts tels que stockés ; une note
      protégée part **chiffrée**, jamais déchiffrée par le pont.
- [x] `GET /api/sync/image?id=` → contenu `.img` tel quel.
- [x] `POST /api/sync/appliquer {ecrire: [{item, empreinteAttendue | null}], supprimer: [{id,
      empreinteAttendue}], images: {id: contenu}}` → résultat par élément (`ok` ou `409` si
      l'empreinte actuelle ≠ attendue) ; écritures en **une** mutation `NotesRepository.update` ;
      `NoteAccess.forgetContent` pour les notes remplacées ; avis de suppression d'origine
      `synchro` ; images reposées, remplacées quand `ImageRef.version` a augmenté.
      → images remplacées dès que le contenu reçu diffère (cas de la rotation), acceptées
      seulement si un élément écrit de la même requête les cite.
- [x] Validation : JSON d'`Item` relu par le sérialiseur du modèle, bornes de `WebApi`, ids
      contrôlés, corps maximal relevé pour ces seules adresses dans `HttpServer`.
- [x] Tests dans le style de `PontWebTest` pour chaque adresse, chaque refus, le 409.
- [x] `docs/PONT-WEB.md` complété ; commit local, jamais de push.
- [x] (Retour de revue, D-028) Cohérence des coffres sur l'état final, sous le verrou, par la
      fonction unique `data/Coffres.verifier` partagée avec l'import (FR-104) ; coffre ouvert :
      contenu en clair chiffré ; coffre fermé ou écart irréparable : toute la requête en 409.
- [x] (Retour de revue, mineur) Corps de 32 Mo réservé aux connexions admises.
- [ ] Entrée dans `data/Changelog.kt` : reporté à la livraison (D-022).

## Notes techniques
- Fichiers : `web/WebApi.kt`, `web/WebRouter.kt`, `web/HttpServer.kt`, `data/NotesRepository.kt`,
  `data/NoteAccess.kt`, `data/ImageStore.kt` (`remplacerChiffre`), `data/Settings.kt`,
  `ui/settings/WebBridgeSection.kt`, `docs/PONT-WEB.md`, `data/Changelog.kt`.
- Taille L assumée : peut être découpée par Dépile en « lecture » (etat, lire, image) puis
  « écriture » (appliquer).

## Question au décisionnaire
Le pont refuse aujourd'hui toute action sur un coffre fermé (« un code à six chiffres deviné ne doit
rien pouvoir faire du tout sur un coffre fermé »). `/api/sync/appliquer` peut, par construction,
remplacer un élément protégé par une forme chiffrée venue du PC, et `/api/sync/lire` livre les
titres des éléments rangés dans un coffre fermé. De plus la liaison n'est pas chiffrée : en Wi-Fi,
toutes les notes non protégées traversent le réseau en clair. Faut-il : (a) réserver la synchro au
câble USB / `127.0.0.1` ; (b) chiffrer les charges de synchro avec une clé établie à l'appairage ;
(c) accepter tel quel avec le réglage désactivé par défaut ?

## Réalisation (pour la revue)
Dépôt Android, commit 2a62746 « Synchronisation : adresses /api/sync/* du pont » (spécification
détaillée : `docs/PONT-WEB.md`, section « Synchronisation avec 36Note pour Windows »).
- `web/SyncApi.kt` (nouveau) : `etat`, `lire`, `image`, `appliquer`. Corps relus par
  kotlinx.serialization (`Item.serializer()` du dépôt, pas `org.json`) ; identifiants
  `[A-Za-z0-9-]{1,64}` (éléments, parents, blocs, images : aucune traversée de chemin) ;
  empreintes de 64 caractères hexadécimaux ; 500 entrées au plus par liste ; bornes de `WebApi`
  (compagnon passé `internal`) ; un élément **protégé envoyé en clair** (`lockOwnerId` avec des
  `blocks`) est refusé (400).
- `appliquer` : chiffrement en attente écrit d'abord, puis tout est décidé **sous le verrou
  d'écriture** (`NotesRepository.appliquerSynchro`, nouvelle) en une mutation : déjà à jour → 200 ;
  création sur un élément existant, empreinte différente ou élément absent → 409 ; suppression
  d'un élément absent → 200 ; puis, jusqu'à stabilité, 409 pour un dossier supprimé qui garderait
  un enfant, une écriture sans parent (ou dont le parent n'est pas un dossier) et un cycle. Après :
  `forgetContent` des écrits, `forget` si le `lock` a changé et pour les supprimés, images orphelines
  effacées ; `ImageStore.remplacerChiffre` (nouvelle, temporaire puis renommage).
- `web/WebRouter.kt` : `/api/sync/` aiguillé avant le reste de `/api/` (réseau, puis jeton) ;
  `web/HttpServer.kt` : `HttpRequest.distante` / `depuisBoucleLocale`, plafond de corps 32 Mo pour
  `/api/sync/appliquer` seulement ; `data/Settings.kt` : `syncReseau` (clé `sync_reseau`, faux par
  défaut), `identifiantAppareil()` (UUID tiré une fois, clé `appareil_sync`) ;
  `ui/settings/WebBridgeSection.kt` + `NotesViewModel` : interrupteur et fenêtre d'avertissement.
- Tests : `web/SyncPontTest.kt` (14), vraies requêtes HTTP sur `127.0.0.1` (le cas du câble) et
  appels directs du routeur avec une adresse distante `192.168.1.20` pour les refus réseau.
  Suite Android : 333 tests, 0 échec, 7 sautés. Format de `36note.json` inchangé ; ni versionCode,
  ni versionName.
- Points d'attention pour la revue : la liaison USB repose sur `isLoopbackAddress` (le démon adb
  du téléphone se connecte en `127.0.0.1`) — à confirmer sur l'appareil à la livraison (aucune
  installation faite) ; le PC doit nommer tout le contenu d'un dossier qu'il supprime ; un élément
  d'un coffre fermé peut être remplacé par sa forme chiffrée venue du PC (voulu par D-004 : il
  voyage chiffré).

## Retour de revue (2026-12-17)
Refusée : le coffre peut être contourné ou détruit par `/api/sync/appliquer`. Le reste est bon.

**Bloquant 1 — note en clair acceptée dans un coffre fermé.** `defaut()` ne refuse que
`lockOwnerId != null` avec des `blocks` ; `calculer()` ne contrôle que l'existence du parent, son
type et les cycles. Rien ne vérifie que `lockOwnerId` suit l'arborescence. Test sonde (ajouté
dans un worktree temporaire, **non commité**) dans `SyncPontTest`, avec les aides du fichier :
```kotlin
val (_, coffre, secrete) = coffre("secret")          // dossier protégé + note chiffrée, refermés
val intruse = Item(id = "intruse", parentId = coffre.id, title = "Dans le coffre",
    blocks = listOf(Block(id = "b1", text = "en clair")))   // lockOwnerId = null
appliquer(ecrire(intruse, null))
```
Résultat : statut **200**, élément présent, `access.isLocked(intruse) == false`. Une note en
clair vit dans le coffre fermé ; ce que l'utilisateur y tapera sera enregistré en clair alors
qu'il la croit protégée (`NoteAccess.isLocked` ne regarde que `lockOwnerId`).

**Bloquant 2 — verrou retiré, enfants indéchiffrables.** Même test, suite :
```kotlin
val sansVerrou = app.repository.find(coffre.id)!!.copy(lock = null, lockOwnerId = null)
appliquer(ecrire(sansVerrou, Empreinte.de(app.repository.find(coffre.id)!!)))
```
Résultat : **200**, `lock = null`, et la note `secrete` garde `lockOwnerId = <coffre>` : le sel et
le vérificateur du mot de passe ont disparu, son contenu chiffré n'est plus récupérable sur le
téléphone. Même chose si `lock` est remplacé par un autre, ou si une requête partielle (409 sur
un enfant, 500 entrées au plus) n'écrit que le dossier.

**À faire** (sous le verrou, dans la boucle de stabilité de `calculer`, sur l'état final) :
- un élément sans `lockOwnerId` ne peut pas avoir d'ancêtre protégé (`lockOwnerId != null`) ;
- un `lockOwnerId` doit désigner un élément présent qui a un `lock` (lui-même si `lock != null`,
  sinon un ancêtre, ou un élément déjà protégé à part comme le permet `setLock`) ;
- un `lock` modifié ou retiré n'est accepté que si tous les éléments qui le désignent encore
  dans l'état final sont écrits dans la même requête (sinon 409) ;
- tests : les deux scénarios ci-dessus en 409, plus un déplacement hors du coffre qui garde son
  `lockOwnerId`.

**Mineur — 32 Mo avant toute autorisation.** `HttpServer` alloue `ByteArray(taille)` d'après
`Content-Length` **avant** que le routeur refuse (réseau, jeton) : une machine du Wi-Fi, sans
jeton, peut faire réserver 8 × 32 Mo = 256 Mo (8 fils) avec le plafond de
`/api/sync/appliquer`, contre 8 × 24 Mo avant (`/api/image`). Le plafond est bien limité à cette
seule adresse, mais devrait ne s'appliquer qu'aux connexions admises (boucle locale, ou réglage
réseau actif), ou la lecture du corps se faire par morceaux.

Vérifié et bon : refus hors 127.0.0.1 avant le jeton tant que le réglage est désactivé ; jeton
toujours exigé ; `application/json` et réglage de modification pour `appliquer` ; note protégée
jamais envoyée déchiffrée (`flushPendingEncrypt` d'abord) ; élément protégé avec `blocks`
refusé ; identifiants `[A-Za-z0-9-]{1,64}` partout (éléments, parents, blocs, images, requête
`image`) : aucune traversée de chemin ; décisions et écriture en une mutation sous
`verrouEcriture` ; `WebRouter` inchangé pour l'hôte, `OPTIONS`, l'appairage et le diagnostic.
Suite Android rejouée sur 2a62746 : 333 tests + la sonde, 0 échec, 7 sautés.

## Suites du retour de revue (pour la revue)
- **Bloquants 1 et 2** : `calculer()` (SyncApi) vérifie l'arborescence jusqu'à stabilité, puis
  appelle `Coffres.verifier(final, écrits, avant, supprimés, access::keyOf, access::encodeBlocks)`
  (dépôt Android, `app/src/main/java/com/note36/app/data/Coffres.kt`), la règle unique de D-028 :
  porteur = plus proche ancêtre (ou soi) qui a un `lock` ; s'il existe, `lockOwnerId` = porteur et
  note chiffrée (`encrypted`, aucun bloc) ; sinon ni `lockOwnerId` ni contenu chiffré ; `lock`
  retiré ou changé admis seulement si tout ce qui le désignait est réécrit dans la requête.
  Note (ou dossier) en clair dans un coffre **ouvert** sur le téléphone : chiffrée avec sa clé,
  la réponse porte l'empreinte de la forme chiffrée. Coffre **fermé** ou écart irréparable :
  **toute la requête** est refusée (chaque écriture et suppression en 409 « Opération refusée :
  … »), rien n'est écrit. Seuls les éléments que la requête touche (écrits, sous un dossier écrit
  ou supprimé avant ou après, ou désignant un porteur touché) sont examinés : un défaut ancien
  intouché ne bloque pas la synchro.
- **Mineur** : `HttpServer(…, grosCorpsSync)` ; `/api/sync/appliquer` n'obtient 32 Mo que si
  `WebRouter.grosCorpsSyncAdmis` (boucle locale ou `syncReseau`, **et** jeton valide), sinon le
  plafond ordinaire de 4 Mo.
- **Tests** : `SyncPontTest` (22, +8) — note et sous-dossier en clair dans un coffre fermé, verrou
  retiré puis changé, note sortie du coffre, levée partielle (409 des deux) puis complète (200),
  note chiffrée créée dans le coffre, requête entière refusée par un coffre fermé (l'écriture sans
  rapport aussi), note en clair chiffrée dans un coffre ouvert, `grosCorpsSyncAdmis` ;
  `CoffresTest` (9) pour la règle seule. Suite Android complète : 356 tests, 0 échec, 7 sautés.
- Choix à valider : sous D-028 le refus est celui de **toute la requête** ; la forme de réponse
  reste celle par élément (409 partout) pour ne pas changer le contrat du client PC.
- Dépôt Android commit 3f37885 (aussi FR-104).

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-17 Dépile : livrée — `SyncApi.kt` (etat, lire, image, appliquer), accès réservé au câble
  USB sauf réglage (D-004), `SyncPontTest` (14 tests), `docs/PONT-WEB.md` ; suite Android verte
  (333 tests) ; dépôt Android commit 2a62746 ; Changelog reporté (D-022).
- 2026-12-17 Review : REFUSÉE — `/api/sync/appliquer` accepte une note en clair dans un coffre
  fermé et le retrait du verrou d'un dossier dont les enfants restent chiffrés (scénarios
  exacts au « Retour de revue », test sonde non commité) ; mineur : plafond de 32 Mo alloué
  avant le contrôle réseau et jeton.
- 2026-12-18 Dépile : livrée à nouveau — règle des coffres D-028 par `data/Coffres.verifier` (partagée avec l'import, FR-104), requête entière refusée si coffre fermé, chiffrement si ouvert, 32 Mo réservés aux connexions admises ; `SyncPontTest` 22 ; suite Android 356/0/7 ; dépôt Android commit 3f37885.
- 2026-12-18 Review : ACCEPTÉE — les deux trous de la revue précédente sont fermés : `SyncApi`
  applique `Coffres.verifier` sur l'état final, dans `appliquerSynchro` (sous le verrou
  d'écriture). Une note en clair dans un coffre fermé, ou un verrou retiré ou changé alors que des
  éléments non réécrits le désignent, refuse toute la requête (409 partout, rien d'écrit).
  Coffre ouvert : chiffré au passage, l'empreinte rendue est celle de la forme stockée. Le
  message du 409 ne cite que des identifiants. Le corps de 32 Mo n'est réservé qu'aux
  connexions admises (boucle locale ou réglage réseau, **et** jeton valide), décidé avant de
  lire le corps ; `Pairing.autorise` n'a pas d'effet de bord. Suite Android rejouée sur 3f37885
  : 356 tests, 0 échec, 7 sautés. Le refus de toute la requête avec des réponses par élément est
  admis (contrat du client PC inchangé).
