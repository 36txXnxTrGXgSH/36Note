# FR-114 — [Android] Recherche du pont sans extrait des notes protégées ; test d'échec de mutation
- Priorité : P2 · Jalon : M4 · Crates : Android · Livraison Android unique (D-022)
- Taille : XS

## Critères d'acceptation
- [x] `/api/rechercher` ne calcule ni n'envoie d'extrait pour un élément protégé (ou rangé sous
      un dossier protégé), même ouvert sur le téléphone : titre seul ; test.
- [x] Test FR-112 « mutation en échec » : images nouvelles effacées, aucune orpheline.
- [x] (D-043) `WebApi.coller` prend la largeur de la plus longue ligne ; test « tableau
      irrégulier, aucune cellule perdue ».

## Réalisation (pour la revue)
Dépôt Android, commit local **602df1c**, aucun push, ni versionCode ni Changelog (D-022).
- `WebApi.rechercher` : `protegeOuDansUnCoffre` (l'élément ou l'un de ses parents porte `lock`
  ou `lockOwnerId`, remontée bornée contre un cycle) ; pour lui le contenu n'est **pas lu**
  (`blocksOf` n'est même pas appelé) : trouvé par son titre seul, `occurrences` 0, `extrait`
  null, ouvert ou non sur le téléphone. KDoc et `docs/API-AUTOMATISATION.md` à jour.
- `WebApi.coller` : largeur du tableau = sa plus longue ligne (contrôle « cellule hors du
  tableau » et nombre de colonnes du résultat), comme `copie_tableau::coller` côté PC ; les
  lignes plus courtes sont complétées de cellules vides. Doc de `/api/coller` à jour.
- Tests (`PontWebTest`, `SyncPontTest`) :
  - `la recherche suit les regles de visibilite de l'arbre` : sa fin disait l'inverse (contenu
    d'un coffre ouvert cherché) ; désormais la note du coffre ouvert n'est pas trouvée par son
    contenu et rien n'en est cité.
  - `la recherche ne cite jamais le contenu d'un element protege, meme ouvert` : note d'un
    coffre ouvert trouvée par son titre (0 occurrence, extrait null, aucun mot du contenu dans
    la réponse) ; note porteuse de son propre verrou, ouverte : idem ; note en clair rangée sous
    un dossier protégé sans `lockOwnerId` (remontée des parents) : contenu non cherché ; témoin
    hors coffre : trouvé avec extrait.
  - `mutation en echec, les images nouvelles sont effacees` : exception levée **pendant** la
    mutation (coffre « ouvert » avec une clé AES invalide : chiffrer la note en clair qui y
    arrive échoue sous le verrou, après la pose de l'image nouvelle) → 500, dépôt inchangé,
    image effacée, dossier des images identique à avant (aucun fichier temporaire) ; témoin :
    avec la vraie clé, la même requête passe et l'image reste.
  - `coller dans un tableau irregulier ne perd aucune cellule` : « x » en A1 de
    [[a],[b,c,d]] → [[x,"",""],[b,c,d]] (même résultat que le PC) ; coller en (1, 2), hors de
    la première ligne mais dans la plus longue, n'est plus refusé.
  - Les trois nouveaux tests et la fin modifiée sont rouges sur le code d'avant (vérifié en
    remettant l'ancien `WebApi.kt`, l'ancien `colCount`, et en retirant `effacerSansElement`
    du `catch` de `SyncApi`).
- Suite Android complète (`:app:testDebugUnitTest`, arbre temporaire = 1386c4c + ces fichiers,
  avec `NODE_BIN` = Electron de VS Code) : 394 tests, 0 échec, 7 ignorés.

## Journal
- 2026-12-19 Décisionnaire : créée d'après la revue 7 (FR-088, FR-112).
- 2026-12-19 Dépile : prise en charge.
- 2026-12-19 Décisionnaire (D-043) : ajouter — `WebApi.coller` prend la largeur de la plus longue ligne (pas le colCount de la première) ; test « tableau irrégulier, aucune cellule perdue » (même cas que le PC : coller « x » en A1 de [[a],[b,c,d]] → [[x],[b,c,d]]).
- 2026-12-19 Dépile : livrée — recherche du pont : titre seul pour un élément protégé ou sous un dossier protégé, même ouvert ; test de mutation en échec (image nouvelle effacée, aucune orpheline) ; collage dans un tableau irrégulier (D-043) ; commit Android local 602df1c ; suite Android 394 tests verts ; en revue.
- 2026-12-19 Review : ACCEPTÉE — rejoué dans un worktree Android sur 602df1c :
  `:app:testDebugUnitTest --offline --rerun` (Node = Electron de VS Code) : 394 tests, 0 échec,
  7 ignorés. Contenu d'un élément protégé ou rangé sous un dossier protégé jamais lu
  (`blocksOf` non appelé), titre seul, `extrait` null, même ouvert ; remontée des parents bornée
  contre un cycle ; les champs rendus (id, titre, parent, dansTitre, occurrences, extrait) ne
  portent rien d'autre. Mutations rejouées : recherche qui relit le contenu protégé → 2 tests
  rouges ; `colCount` de la première ligne remis dans `/api/coller` → test du tableau irrégulier
  rouge. Collage aligné sur le PC ([[a],[b,c,d]] → [[x,"",""],[b,c,d]]). Rien poussé, ni
  versionCode ni Changelog (D-022).
