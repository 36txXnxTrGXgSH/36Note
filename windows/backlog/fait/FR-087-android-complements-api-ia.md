# FR-087 — [Android] Compléments d'API pour le connecteur IA
- Priorité : P2
- Jalon : M4 · Crates : android · Dépend de : FR-086
- Taille : M

## Besoin
Les outils MCP doivent fonctionner à l'identique sur le téléphone ; quelques adresses manquent ou
ne conviennent pas à une IA.

## Critères d'acceptation
- [x] `GET /api/rechercher?texte=&limite=` : mêmes règles de visibilité que `/api/arbre` (rien de
      l'intérieur d'un coffre fermé), extraits ≤ 160 caractères.
- [x] `/api/epingler` accepte un booléen `valeur` facultatif (idempotent) ; sans lui, bascule comme
      avant (rétrocompatible, test).
- [x] `POST /api/ajouter {id, blocs, position: "fin" | "debut"}` : ajoute sans renvoyer toute la
      note (pas de 409 inutile).
- [x] `POST /api/remplacer {id, chercher, remplacer, tout}` avec recalage des portions
      (`PageWord.remplacerTout`).
- [x] `/api/creer` accepte des `blocs` initiaux.
- [x] `/api/etat` ajoute `nomAppareil`.
- [x] Tests dans `PontWebTest` ; `docs/API-AUTOMATISATION.md` à jour ; `Changelog.kt` ; commit
      local, jamais de push.

## Question au décisionnaire
Sur le téléphone, supprimer est **définitif** (pas de corbeille) alors que le connecteur promet
« vers une corbeille, jamais définitif ». La fiche FR-088 fait refuser `supprimer` en cible
téléphone. Préférez-vous une corbeille côté Android (fiche supplémentaire) ?

## Notes de livraison
- Dépôt Android (commit local, aucun push), `web/WebApi.kt` :
  - `GET /api/rechercher?texte=&limite=` : notes visibles selon la règle de `/api/arbre`
    (`visible`), contenu lu par `NoteAccess.blocksOf` (note fermée : titre seul), comparaison
    sans majuscules ni accents (pliage caractère par caractère, positions gardées pour
    l'extrait), extrait ≤ 160 caractères, `limite` 20 par défaut, 100 au plus, `total` ; titre
    d'abord, puis occurrences, puis date.
  - `/api/epingler` : `valeur` booléen facultatif, idempotent (rien d'écrit si déjà dans cet
    état) ; sans lui, bascule ; réponse `epingle` (ajout compatible).
  - `POST /api/ajouter {id, blocs, position}` : bornes vérifiées sur la note entière
    (`verifierBlocs`, extrait de `lireBlocs`) ; identifiant de bloc déjà pris remplacé.
  - `POST /api/remplacer {id, chercher, remplacer, tout}` : `PageWord.remplacerTout` (portions
    recalées par `TextStyles.remap`), première occurrence seule si `tout: false` ; rien d'écrit
    sans changement (leçon de FR-069/070).
  - `/api/creer` : `blocs` initiaux (refusés pour un dossier), chiffrés dans un coffre ouvert.
  - `/api/etat` : `nomAppareil` (`Settings.Global` « device_name », sinon fabricant + modèle).
- `api` reste à 1 : tout est ajout compatible. `docs/API-AUTOMATISATION.md` à jour ;
  `Changelog.kt` : ligne ajoutée à l'entrée 1.26.
- Tests `PontWebTest` (8) : visibilité de la recherche (coffre fermé puis ouvert), extrait et
  limite, épingle idempotente et bascule, ajout fin/début et identifiants, ajout dans un coffre
  (423 puis chiffré), remplacement avec portions recalées et sans réécriture inutile, création
  avec blocs (et dans un coffre ouvert), nom de l'appareil.
- Question au décisionnaire (corbeille Android) : sans réponse, rien n'a changé — `supprimer`
  reste définitif côté téléphone (FR-088 le fait refuser en cible téléphone).

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-19 Dépile : prise en charge.
- 2026-12-19 Dépile : livrée en revue ; commit Android df327c5 (dépôt 36Note Android, local).
- 2026-12-19 Review : ACCEPTÉE — commit Android df327c5 relu ; `PontWebTest` rejoué au vert sur 837c3b4 (65 tests, dont les 8 de la fiche ; JDK 21, hors ligne). Recherche : seules les notes `visible` (rien de l'intérieur d'un coffre fermé, note fermée cherchée par son titre seul), extrait ≤ 160 ; épingle idempotente et bascule gardée ; ajout et remplacement : 423 sur coffre fermé, écriture par `stageBlocks` + `flushPendingEncrypt` (chiffrée dans un coffre ouvert), bornes vérifiées sur la note entière, rien d'écrit sans changement ; création avec blocs chiffrés dans un coffre ouvert ; `api` reste 1 (ajouts compatibles), doc et `Changelog.kt` à jour. Question de la fiche tranchée par D-038 (pas de corbeille Android, suppression non exposée par le connecteur). Remarque pour FR-088 : `/api/remplacer` ignore les tableaux et les légendes, alors que `remplacer_texte` du connecteur PC les traite — l'écart doit être dit dans la description de l'outil en cible téléphone (ou aligné).
