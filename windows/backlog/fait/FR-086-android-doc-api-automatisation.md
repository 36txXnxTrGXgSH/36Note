# FR-086 — [Android] Documenter l'API du pont comme API d'automatisation
- Priorité : P2
- Jalon : M4 · Crates : android · Dépend de : FR-081
- Taille : M

## Besoin
Le pont devient une API d'automatisation que le connecteur IA (cible téléphone) utilise (cahier
§ 4) : elle doit être décrite et versionnée, sans nouvelle permission réseau sortante.

## Critères d'acceptation
- [x] `docs/API-AUTOMATISATION.md` dans le projet Android : pour chaque adresse (`/api/etat`,
      `/api/arbre`, `/api/note` GET/POST, `/api/markdown`, `/api/image` GET/POST, `/api/style`,
      `/api/image-taille`, `/api/tableau`, `/api/coller`, `/api/image-pivoter`, `/api/creer`,
      `/api/renommer`, `/api/couleur`, `/api/epingler`, `/api/deplacer`, `/api/supprimer`,
      `/api/sync/*`) : méthode, corps JSON, réponse, codes (401, 403, 404, 405, 409, 413, 415, 423),
      bornes (`BLOCS_MAX`…).
- [x] Règles de sécurité : jeton en en-tête `X-36-Jeton`, `Host` adresse IP seulement,
      `application/json`, réglage « modification depuis le PC », notes verrouillées, durée de vie
      du jeton, appairage (délai, plafond de 30 échecs).
- [x] `/api/etat` renvoie `api: 1` ; la règle « toute modification incompatible incrémente `api` »
      est écrite.
- [x] Exemples `curl` pour l'appairage, la lecture de l'arbre et l'écriture d'une note.
- [x] `AndroidManifest.xml` sans nouvelle permission (vérifié et noté) ; README Android renvoie vers
      la page ; entrée `Changelog.kt` si `/api/etat` change ; commit local, jamais de push.

## Notes techniques
- Fichiers : `web/WebApi.kt`, `web/WebRouter.kt`, `web/Pairing.kt`, `web/HttpServer.kt`,
  `docs/PONT-WEB.md`, `README.md`.

## Notes de livraison
- Dépôt Android (commit local, aucun push) : `docs/API-AUTOMATISATION.md` — chaque adresse de
  `WebApi` (méthode, corps, réponse, codes), table des codes 400 à 500, bornes de `WebApi`
  (`BLOCS_MAX`…) et de `HttpServer`, règles de sécurité (`Host` IP seulement, `X-36-Jeton`,
  `application/json`, réglage « modification depuis le PC », 423 pour un coffre fermé, durée de
  vie du jeton : jusqu'à la coupure ou 30 min sans requête, appairage : 1 s par essai, code changé
  après 5 échecs, plafond de 30), `/api/sync/*` résumées (détail dans `docs/PONT-WEB.md`),
  exemples `curl` (appairage, état et arbre, création puis écriture d'une note).
- `/api/etat` rend `api: 1` (`WebApi.VERSION_API`) ; règle écrite : toute modification
  incompatible d'une adresse existante incrémente `api` (avec entrée `Changelog.kt` et section
  « Changements ») ; un ajout compatible ne la change pas, le client ignore l'inconnu.
- Manifeste vérifié : aucune permission ajoutée (`INTERNET` seule pour le réseau, déjà là) ; noté
  dans la page. README : renvoi vers la page (section du pont).
- `Changelog.kt` : entrée 1.26 (code 28, date « à paraître ») — `versionCode` non modifié
  (consigne) ; à dater à la prochaine livraison Android.
- Test : `PontWebTest` « l'etat annonce la version de l'API d'automatisation ».

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-19 Dépile : prise en charge.
- 2026-12-19 Dépile : livrée en revue ; commit Android 59f4e87 (dépôt 36Note Android, local).
- 2026-12-19 Review : ACCEPTÉE — commit Android 59f4e87 relu ; `PontWebTest` (65 tests, dont « l'etat annonce la version de l'API ») et `VecteursRustTest` rejoués au vert (JDK 21, hors ligne). Page confrontée au code : toutes les adresses de `WebApi` / `WebRouter` décrites (y compris `/api/rechercher`, `/api/ajouter`, `/api/remplacer`, absentes de la liste de la fiche) ; bornes (`BLOCS_MAX`… `CELLULES_STYLE_MAX`, corps 4 / 24 / 32 Mio), appairage (1 s, 5 essais, plafond 30), extinction après 30 min, ordre des contrôles de `/api/sync/*` (403 avant le jeton, D-004) exacts. Manifeste inchangé (`INTERNET` seule pour le réseau). Exemples `curl` avec une adresse et un jeton fictifs. `Changelog.kt` : entrée 1.26 « à paraître », à dater à la livraison Android (D-022). Avertissement « Suppression définitive » de `/api/supprimer` (7cd7cf6, D-038) présent.
