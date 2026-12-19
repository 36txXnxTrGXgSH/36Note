# FR-089 — [Android] Conserver les champs JSON inconnus
- Priorité : P3
- Jalon : M4 · Crates : android · Dépend de : —
- Taille : M

## Besoin
Android perd à la réécriture les champs qu'il ne connaît pas (`ignoreUnknownKeys`). Aujourd'hui
c'est sans conséquence : le PC ne met rien de propre dans les `Item` (cahier § 2). Utile seulement
si une version future (PC ou Android) ajoute des champs et que des appareils de versions différentes
se synchronisent.

## Critères d'acceptation
- [x] `Item`, `Block`, `StyleSpan`, `TableData`, `ImageRef`, `LockInfo` gardent leurs clés
      inconnues (sérialiseur personnalisé ou `JsonObject` d'appoint) et les réécrivent telles
      quelles.
- [x] Test : un `36note.json` avec `"champFutur"` sur chaque structure survit à une modification
      et une réécriture par Android.
- [x] Performances de lecture/écriture inchangées à ± 10 % sur 2 000 notes (mesure notée).
- [x] Commit local, jamais de push. `Changelog.kt` : reporté à la livraison Android unique (D-022).

## Réalisation (pour la revue)
Dépôt Android, commit local 8d5b8dc, aucun push, ni versionCode ni Changelog (D-022).
- `data/ChampsInconnus.kt` : `AvecInconnus<T>`, sérialiseur commun : le sérialiseur généré
  (gardé par `@KeepGeneratedSerializer`) pour les champs connus, les autres clés dans un champ
  `@Transient val inconnus: JsonObject = AUCUN_INCONNU`, relues par l'arbre JSON et réécrites
  telles quelles (une clé connue l'emporte toujours). Hors JSON, délégation simple.
- `data/Models.kt` : `Item`, `Block`, `StyleSpan`, `TableData`, `ImageRef`, `LockInfo` portent
  `inconnus` et `@Serializable(with = X.Serialiseur::class)` ; `copy` les garde, donc toute
  modification par l'application aussi.
- **Performance** : relire tout `36note.json` par l'arbre JSON coûtait +60 à +125 % en lecture
  (mesuré 87 puis 120 ms contre 53 ms). D'où `Json.lireAvecInconnus` : lecture d'abord en flux
  avec la même configuration mais **stricte** (`ignoreUnknownKeys = false` ; `AvecInconnus`
  délègue alors au sérialiseur généré) ; à la première clé inconnue (ou toute erreur), relecture
  par l'arbre, qui les garde. Utilisée par `NotesRepository.decode` et l'import
  (`Exporter.parseNote36`, `installerImages`).
- Mesure (test `mesure lecture et ecriture de 2000 notes`, 2 000 notes × 10 blocs, 6 821 Kio,
  médiane de 15 après 5 tours de chauffe, même machine, même session Gradle) :
  avant (8badc8e) lecture 53 ms, écriture 26–28 ms ; après lecture 42 ms, écriture 19–21 ms.
  Dans la marge (non plus lent). Un fichier qui porte des clés inconnues est lu deux fois
  (strict interrompu, puis arbre) : cas rare, versions mêlées seulement.
- `data/Empreinte.kt` : les champs inconnus entrent dans l'empreinte comme sur le PC ; règle des
  flottants alignée sur `note36-core::empreinte` : seuls `blocks[].image.scale` et
  `largeurTelephone` sont des `Float`, tout autre nombre (champ inconnu compris) un `Double`.
- Tests : `ChampsInconnusTest` (document avec `champFutur` sur les six structures, y compris
  cellules de tableau : survit à une modification et à une réécriture ; écriture inchangée sans
  champ inconnu ; empreinte = celle de l'arbre complet ; chemin rapide = chemin par l'arbre ;
  mesure) ; `EmpreinteTest` : les vecteurs communs à champs inconnus sont désormais aussi relus
  par l'`Item` (29 + n cas).
  `VecteursRustTest` : le document réécrit par Rust porte `champFuturPc` (élément, verrou,
  bloc) ; Android les garde désormais (vérifié), et hors d'eux les éléments sont exactement ceux
  d'Android.
- Suite Android complète (`:app:testDebugUnitTest`) : 376 tests, 0 échec, 7 ignorés.
- Limite connue, inchangée : une valeur d'énumération inconnue (`"type":"CARTE"`, vecteur du PC)
  rend l'élément illisible pour Android (comme avant FR-089) ; à traiter à part si une version
  future ajoute un type de bloc.

## Notes techniques
- Fichiers : `data/Models.kt`, `data/NotesRepository.kt`, `data/exchange/Exporter.kt`.

## Retour de revue
Revue du 2026-12-19, Android à 8d5b8dc (worktree propre) : `:app:testDebugUnitTest` 376 tests,
0 échec, 7 ignorés. Ce qui est juste :
- `AvecInconnus` sur les six structures ;
- lecture stricte d'abord, arbre seulement s'il y a une clé inconnue (`lireAvecInconnus`, même
  résultat par les deux chemins, test) ;
- réécriture identique au fil des écritures ;
- empreinte : seuls `scale` et `largeurTelephone` de `blocks[].image` sont des `Float`, comme
  `note36-core::empreinte` (`corriger_flottants`) ;
- `copy` garde les inconnus.

Défauts :

1. **Moyen — les champs inconnus d'une portion (`StyleSpan`) se perdent ou s'étendent à la
   première frappe ou mise en forme.** `inconnus` est une nouvelle propriété de `StyleSpan` mais
   n'entre ni dans `isEmpty` ni dans `memeStyleQue` (`Models.kt`, le commentaire ⚠️ au-dessus le
   demande pourtant), et `TextStyles.apply` recrée les morceaux de la sélection sans eux.
   - Scénario : une version future ajoute un attribut de portion (ex. `"police":"Mono"`) ; sur un
     téléphone en 1.26, on tape un caractère dans le bloc (`VueWord` → `TextStyles.remap` →
     `normalize`) :
     - une portion qui ne porte que cet attribut est jetée (`isEmpty` vrai) ;
     - deux portions contiguës de même style connu mais d'attribut futur différent fusionnent :
       l'attribut de la première s'étend à la seconde, celui de la seconde disparaît ;
     - « Gras » sur une portion qui le porte le perd (`apply` → `StyleSpan(...)` neuf).
     Même chose dans les cellules de tableau (`TableData.setCell` → `remap`).
   - Prouvé par trois tests jetables, rouges à 8d5b8dc :
     - `TextStyles.remap(listOf(StyleSpan(0,3, inconnus=police)), "abcdef", "abcdefg")` rend `[]` ;
     - `normalize` fusionne `StyleSpan(0,3,bold,police)` et `StyleSpan(3,6,bold)` ;
     - `basculer(…, GRAS)` perd `inconnus`.
   - Correction attendue :
     - `isEmpty` faux si `inconnus` n'est pas vide ;
     - `memeStyleQue` compare aussi `inconnus` ;
     - `TextStyles.apply` : `inconnus = existing?.inconnus ?: AUCUN_INCONNU` pour chaque
       morceau (et un choix documenté pour `clear`) ;
     - même règle côté navigateur (`assets/web/app.js` : `memeStyle`, `portionVide` ignorent les
       clés inconnues) ;
     - tests : les trois scénarios ci-dessus, plus une frappe dans une cellule.
   - Le test actuel « après modification » ne passe que par `copy(text = …)`, pas par le chemin
     réel de l'éditeur (`remap`).

Mineurs :
- **Mesure ±10 %** : rejouée seule sur ce poste, elle est trop instable pour conclure.
  - Avant (837c3b4, même test, `decodeFromString`) : lecture 36 / 54 ms, écriture 26 / 21 ms.
  - Après (8d5b8dc) : lecture 32 / 60 / 47 / 71 ms, écriture 19 / 28 / 20 / 37 ms.
  - Le raisonnement tient : le chemin courant est le même flux, strict au lieu de tolérant.
  - Pour une mesure qui conclue : avant et après dans le même lancement de JVM, en alternance,
    sur plus de tours.
- `PageWord.couper` (`PageWord.kt:60`) : la seconde moitié d'un bloc coupé repart sans les
  inconnus du bloc. À documenter, ou à garder si c'est voulu.

## Reprise après refus (D-040)
Dépôt Android, commit local 1f0f2aa, aucun push, ni versionCode ni Changelog (D-022).
- **Portions** (`data/Models.kt`, `data/TextStyles.kt`) : `StyleSpan.isEmpty` est faux dès qu'il
  y a un champ inconnu ; `memeStyleQue` compare aussi `inconnus` (égalité de `JsonObject`, l'ordre
  des clés ne compte pas) ; `TextStyles.apply` reprend `existing?.inconnus` pour chaque morceau
  (le texte qui n'en portait pas n'en reçoit pas) ; `TextStyles.clear` (« Effacer la mise en
  forme ») les **conserve** : le morceau effacé garde une portion sans attribut connu qui ne
  porte que ses champs inconnus. Le commentaire ⚠️ de `StyleSpan` le dit.
- **Bloc coupé** : `PageWord.couper` documenté (KDoc) — la première moitié est le bloc d'origine
  raccourci et garde ses champs inconnus, la seconde est un bloc neuf sans eux ; les portions
  gardent chacune les leurs de part et d'autre.
- **Navigateur** (`assets/web/app.js`) : `CLES_PORTION`, `champsInconnus`, `memeJson` ;
  `portionVide` faux s'il y a une clé inconnue, `memeStyle` compare les clés inconnues
  (l'ordre ne compte pas). `remapPortions` (frappe dans la vue blocs et dans une cellule) en
  profite.
- **Vue Word du navigateur** (`assets/web/word.js`), même défaut, non signalé par la revue mais
  couvert par D-040 « mêmes règles dans app.js » :
  - un morceau garde ses champs inconnus dans `data-x` (JSON) ; `lireDonnees` les relit (une
    clé connue l'emporte) ; `styleVide` les compte ;
  - « Effacer » ne retire que les attributs connus, donc les conserve ;
  - `assembler` garde les champs inconnus du bloc d'origine (même identifiant), un paragraphe
    né d'une coupure (nouvel identifiant) repart sans eux, comme `PageWord.couper`. Avant, toute
    note réécrite par la vue Word du navigateur perdait les champs inconnus de ses blocs.
- **Tests** (tous rouges sur 8d5b8dc + tests, verts après) :
  - `PortionsInconnusTest` (7) : les trois scénarios de la revue (frappe → portion à champ
    inconnu seul gardée ; pas de fusion si inconnus différents, fusion s'ils sont égaux ;
    `basculer` GRAS les garde, couleur sur une partie) ; « Effacer » les conserve ; frappe
    dans une cellule (`TableData.setCell`) ; `couper` ; réécriture JSON après frappe.
  - `ChampsInconnusEditeurTest` (2, Robolectric + Compose) : par le vrai chemin de l'éditeur,
    une frappe dans `BlocPage` (vue Word : `VueWord` → `remap` → `normalize`) et dans une
    cellule de `TableBlockEditor` (`setCell` → `remap`) ; aucune portion jetée ni fusionnée.
  - `PortionsNavigateurTest` : les fonctions de `app.js` et `word.js` sont extraites des
    fichiers livrés et exécutées par Node (`src/test/resources/portions-navigateur.js`,
    20 vérifications) ; s'abstient en le disant si Node manque, comme `PontWebNavigateurTest`.
    `NODE_BIN` peut désigner une application Electron (lancée avec `ELECTRON_RUN_AS_NODE`).
    Lancé ici avec l'Electron de VS Code déjà présent sur le poste (rien installé).
- **Mesure ±10 %, refaite** (`ChampsInconnusTest`, `mesure … avant et apres`) : avant et après
  dans le même lancement de JVM. « Avant » = les modèles de 837c3b4 recopiés côté test
  (`data/avantfr089/`), lus par `decodeFromString` comme alors ; « après » = modèles actuels
  par `lireAvecInconnus`. 10 tours de chauffe, puis 40 tours alternés, l'ordre avant/après
  s'inversant à chaque tour ; médianes. Le test vérifie aussi que les deux écritures sont
  identiques à l'octet. 2 000 notes × 10 blocs, 6 821 Kio :
  - lecture : avant 31,9 ms, après 29,7 ms (−6,9 %) ;
  - écriture : avant 19,0 ms, après 18,0 ms (−5,5 %) ;
  - deux autres lancements (mêmes réglages) : lecture −2,3 % et −4,4 %, écriture +4,8 % et +2,6 %.
  Dans la marge de ±10 % pour les deux.
- Suite Android complète (`:app:testDebugUnitTest`) : 390 tests, 0 échec, 7 ignorés (copie
  isolée HEAD + mes fichiers). `ChampsInconnusEditeurTest` prend le réglage Robolectric des
  autres tests Compose (`qualifiers`, `GraphicsMode.NATIVE`) : avec le réglage par défaut, il
  passait seul mais tombait en `AppNotIdleException` dans la suite complète.

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-19 Dépile : prise en charge (même livraison Android D-022).
- 2026-12-19 Dépile : suspendue pour D-037 (priorité) ; Item, Block, StyleSpan, TableData, ImageRef et LockInfo gardent déjà leurs champs inconnus dans le travail en cours (hors dépôt, pas encore commité côté Android) ; reste la mesure de référence.
- 2026-12-19 Dépile : livrée — champs inconnus gardés sur les six structures, lecture stricte d'abord (mesure : 42 ms contre 53 en lecture), commit Android local 8d5b8dc ; en revue.
- 2026-12-19 Review : REFUSÉE — Android 8d5b8dc : 376 tests verts ; mais les champs inconnus d'une portion (StyleSpan) sont jetés ou étendus à la première frappe ou mise en forme (isEmpty, memeStyleQue, TextStyles.apply, et app.js), prouvé par trois tests ; mesure ±10 % trop instable pour conclure ; voir Retour de revue.
- 2026-12-19 Dépile : reprise après refus (D-040).
- 2026-12-19 Dépile : reprise livrée — champs inconnus des portions gardés (isEmpty, memeStyleQue, apply, clear conservé), couper documenté, app.js et vue Word du navigateur alignés, tests par l'éditeur et sous Node, mesure alternée dans la même JVM (lecture −6,9 %, écriture −5,5 %) ; commit Android local 1f0f2aa ; en revue.
- 2026-12-19 Review : ACCEPTÉE (reprise, Android 1f0f2aa) — rejoué dans un worktree : `:app:testDebugUnitTest --offline --rerun` avec `NODE_BIN` = l'Electron de VS Code déjà présent (`ELECTRON_RUN_AS_NODE`, rien installé) : 390 tests, 0 échec, 7 ignorés ; `PortionsNavigateurTest` exécuté (non sauté), `PortionsInconnusTest` 7/7, `ChampsInconnusEditeurTest` 2/2 (Compose, vrai chemin `VueWord` et `TableBlockEditor`), `ChampsInconnusTest` 5/5. Retour de revue traité point par point contre D-040 : `isEmpty` faux s'il y a un champ inconnu, `memeStyleQue` compare `inconnus`, `TextStyles.apply` reprend `existing?.inconnus` (rien pour le texte qui n'en portait pas), `clear` les conserve (portion sans attribut connu), `PageWord.couper` documenté (première moitié seule), `app.js` (`portionVide`, `memeStyle`, `memeJson`) et `word.js` (`data-x` posé par `dataset`, sans HTML ; `assembler` garde les champs du bloc d'origine). Mesure dans la même JVM, alternée : rejouée ici lecture −10,1 %, écriture +2,8 % ; écritures identiques à l'octet (test). Même règle `effacer` désormais côté Rust (b24d40d, revue de FR-059) ; le reste du côté Rust de D-040 relève de FR-115.
