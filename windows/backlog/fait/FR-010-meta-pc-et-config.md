# FR-010 — Données propres au PC : `meta-pc.json` et `config.json`
- Priorité : P1
- Jalon : M1 · Crates : note36-core · Dépend de : FR-007, FR-008
- Taille : S

## Besoin
Android efface les champs qu'il ne connaît pas : tout ce qui est propre au PC (sous-pages, ordre
des onglets, thèmes, dossier rapide, onglets ouverts) vit hors des `Item` (cahier § 2).

## Critères d'acceptation
- [x] `MetaPc` (fichier `meta-pc.json`, `version: 1`) : `pagesMeres` (id page → id page mère),
      `ordreSections` (id portefeuille → liste d'ids), `ordrePages` (id section → liste d'ids),
      plus `extra` conservé ; `nettoyer(&items)` retire les entrées dont l'élément n'existe plus.
- [x] `Config` (fichier `config.json`, `version: 1`) : `dossierRapideId`, `nomDossierRapide`
      (défaut « Notes rapides »), `ongletsOuverts`, `ongletActif`, `themes` (valeur brute,
      structurée par FR-025), `retourLigne` (défaut vrai), `corbeilleJours` (défaut 30),
      `reverrouillageMinutes` (défaut 15), `versionNouveautesVue`, plus `extra` conservé.
- [x] Fichier absent → valeurs par défaut ; illisible → valeurs par défaut, copie
      `<nom>.illisible-<horodatage>` gardée, avertissement renvoyé à l'appelant.
- [x] Lecture et écriture atomiques sous verrou (FR-007, FR-008) ; un champ inconnu est conservé à
      la réécriture (test).
- [x] Test : après une série d'opérations sur `MetaPc` et `Config`, `36note.json` est inchangé
      octet pour octet.

## Notes techniques
- Les noms de champs JSON de ces deux fichiers sont en camelCase français, à documenter dans
  `docs/ARCHITECTURE.md`.

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-13 Dépile : livrée — module `donnees_pc` (`MetaPc`, `Config`) et transactions
  génériques `Magasin::lire_fichier` / `Magasin::modifier_fichier` (`magasin::FichierJson`), sous
  le verrou commun `36note.lock` ; 8 tests. Choix à relire : l'avertissement d'un fichier
  illisible est rendu par `lire_fichier` (`Lu::avertissement`) et par `modifier_fichier` (second
  élément du résultat) ; `themes` vaut `{}` par défaut ; `versionNouveautesVue` est une chaîne
  (version de l'application) ; `corbeilleJours` et `reverrouillageMinutes` en `u32` ; fichiers
  écrits en JSON indenté (lisibles à la main) ; `nettoyer` rend le nombre d'identifiants retirés
  et supprime les listes devenues vides. Commit « FR-010 : Données propres au PC : meta-pc.json
  et config.json ».
- 2026-12-13 Review : ACCEPTÉE — commit dbe5141 rejoué sur ce08319 (fmt, clippy, tests verts).
  Chaque critère couvert par un test (valeurs par défaut, noms JSON, absent, illisible + copie
  unique + avertissement, champs inconnus conservés, `nettoyer`, `36note.json` et `.bak`
  inchangés octet pour octet) ; aucune donnée PC dans les `Item`. Choix du journal acceptés
  (JSON indenté, `themes` = `{}`, `u32`). À garder en tête : un champ connu de mauvais type rend
  tout le fichier illisible (valeurs par défaut, copie gardée) ; `nettoyer` appelé avec une base
  vide (premier lancement, `Chargement::Vide`) vide `meta-pc.json` — l'appelant (FR-052) ne doit
  l'appeler qu'avec une base réellement chargée.
