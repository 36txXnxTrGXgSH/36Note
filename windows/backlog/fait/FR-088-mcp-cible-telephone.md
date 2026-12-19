# FR-088 — Connecteur MCP : cible téléphone
- Priorité : P2
- Jalon : M4 · Crates : note36-ia, note36-sync · Dépend de : FR-049, FR-050, FR-069, FR-070, FR-082, FR-087
- Taille : M

## Besoin
`36note-mcp --cible telephone --adresse 127.0.0.1:8037` : les **mêmes outils** que la cible PC,
servis par le pont de 36Note Android (cahier § 4).

## Critères d'acceptation
- [x] Appairage au démarrage avec `--code 123456` ou la variable `NOTE36_CODE` ; sans code, chaque
      outil renvoie `isError` « Appairage requis : relancez avec --code (affiché sur le téléphone) ».
- [x] Mêmes noms d'outils et mêmes schémas que la cible PC ; correspondance : `lister` →
      `/api/arbre`, `lire_note` → `/api/note` ou `/api/markdown`, `rechercher` → `/api/rechercher`,
      `creer_note` / `creer_dossier` → `/api/creer`, `ajouter_a_la_note` → `/api/ajouter`,
      `remplacer_texte` → `/api/remplacer`, `mettre_en_forme` → `/api/style`, tableaux →
      `/api/tableau`, `/api/coller`, `/api/note`, `deplacer` / `renommer` / `colorer` / `epingler` →
      adresses du même nom, notes rapides → dossier racine « Notes rapides » du téléphone.
- [x] `supprimer` refusé en cible téléphone (« Sur le téléphone, la suppression est définitive :
      faites-la depuis 36Note Android ») — sauf décision contraire (FR-087).
- [x] Codes 403 / 409 / 423 traduits en messages français ; 401 → réappairage demandé.
- [x] Écritures journalisées localement (`cible: "telephone"`) ; l'annulation n'est pas proposée
      pour cette cible (indiqué dans le journal et la doc).
- [x] `note36-ia` dépend désormais de `note36-sync` (client du pont) : `docs/ARCHITECTURE.md` mis
      à jour (voir Question).
- [x] Tests d'intégration avec le faux pont de FR-082 ; `docs/CONNECTEURS-IA.md` section
      « Téléphone » complétée.

## Question au décisionnaire
ARCHITECTURE.md fait dépendre `note36-ia` du seul `note36-core`, et interdit le réseau à
`note36-core`. Le client du pont vit dans `note36-sync` : valider la dépendance
`note36-ia → note36-sync`.

## Notes de livraison
- `36note-mcp --cible telephone [--adresse <ip:port>|localhost] [--code <code>]` (module
  `note36-ia::telephone`). Adresse IP ou `localhost` seulement (`AdressePont` de note36-sync,
  `localhost:8037` par défaut) ; jeton dans le Gestionnaire d'identification (clé
  `pont:mcp-<hôte:port>`), repris aux lancements suivants ; 401 → jeton effacé, réappairage
  demandé. Code et jeton jamais écrits (test du binaire).
- `supprimer` **non exposé** (D-038) : absent de `tools/list`, un appel est « outil inconnu ».
  Pas de ressources `note://` en cible téléphone. `--autoriser-mot-de-passe` refusé en cible
  téléphone.
- Notes protégées jamais lues en clair, même ouvertes sur le téléphone : l'arbre est converti en
  éléments avec renvois de coffre et passe par la même `Vue` que la cible PC ; `/api/note`
  n'est demandé qu'après ce contrôle (test : aucune requête de contenu pour une note protégée).
- Écarts assumés à la correspondance de la fiche :
  - `remplacer_texte`, `mettre_en_forme`, `inserer_tableau`, `modifier_cellule` et l'ajout à une
    note rapide relisent `/api/note`, appliquent **les mêmes fonctions que la cible PC** puis
    renvoient les blocs avec `base` (409 si le téléphone a écrit entre-temps) au lieu de
    `/api/remplacer`, `/api/style`, `/api/tableau` : mêmes résultats au caractère près sur les
    deux cibles (`casse`, cibles de mise en forme, agrandissement des tableaux…), rien d'écrit
    quand rien ne change. `lire_note` : `/api/note` rendu par le code PC (Markdown identique).
  - Journal : champ `appareil: "telephone"` (et `adresse`) plutôt que `cible`, déjà pris par
    l'id de l'élément dans `Ligne`. Méthode additive du cœur `JournalIa::noter_avec` ; lignes
    sans avant/après → non annulables (`PasAnnulable`), dit dans le résumé (« téléphone : »)
    et dans CONNECTEURS-IA.
  - Faux pont : celui de FR-082 est privé aux tests de note36-sync ; `telephone/faux_pont.rs`
    reprend la même technique et imite les adresses utilisées sur un arbre en mémoire (jeton,
    401, 403, 409, 423).
- Refactorisations sans changement de comportement : `outils_lecture::{lister_dans,
  rendre_note}`, `outils_tableaux::{demande_tableau, inserer_bloc, rendre_tableau}`,
  `outils_rapides::extrait` en `pub(crate)`, `Registre::en_outils`.
- Tests : 25 tests `telephone::tests`, 1 test cœur (`noter_avec`), 3 tests du binaire
  (`tests/session.rs`), tests d'options.

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-19 Dépile : prise en charge (D-038 : supprimer non exposé ; dépendance note36-ia → note36-sync).
- 2026-12-19 Dépile : livré en revue — commit 30f4119.
- 2026-12-19 Review : ACCEPTÉE — rejoué au commit e5c5a2b (worktree) : fmt, clippy -D warnings, tests du workspace verts. Vérifié : adresse IP ou localhost seulement (`AdressePont::analyser`) ; jeton dans le Gestionnaire d'identification (`Zeroizing`, `Debug` sans jeton), jamais écrit ni journalisé (messages de `demarrer` et `journal!` relus) ; 401 → jeton effacé et plus aucune requête ; `supprimer` absent de `tools/list` (D-038 l'emporte sur D-007) ; `--autoriser-mot-de-passe` refusé ; notes protégées : drapeau `protege` d'Android (`isProtected` = `lock` ou `lockOwnerId`, descendants compris), renvois de coffre, même `Vue` que le PC, seule `/api/arbre` demandée pour elles (test), contrôle `protege == false` sur la réponse de `/api/note` ; erreurs 403/409/423/404/injoignable traduites ; journal `appareil: "telephone"`, non annulable (test). Écarts jugés acceptables : relecture + mêmes fonctions que le PC + `base` (409 d'Android si le téléphone a écrit, comparaison sur `updatedAt`) plutôt que `/api/remplacer`/`/api/style`/`/api/tableau` (résultats identiques sur les deux cibles, `casse` respecté) ; `appareil` plutôt que `cible` (champ déjà pris). Points à suivre, non bloquants : (1) l'écriture sur le téléphone puis la ligne du journal local sont deux étapes : si le journal échoue (magasin `Occupe` tenu par l'application, dossier illisible), l'IA reçoit -32603 alors que l'écriture est faite, et un nouvel essai crée un doublon (`creer_note`, `ajouter_a_la_note`, `note_rapide_creer`) — rendre plutôt le succès avec un avertissement (même remarque que FR-110 pour la cible PC) ; (2) `notes_rapides_lister` relit l'arbre pour chaque note (jusqu'à 2 × 50 requêtes) ; (3) `rechercher` : Android calcule et envoie les extraits des notes protégées ouvertes sur le téléphone ; le connecteur les écarte (jamais rendus à l'IA), mais ils transitent sur la liaison et occupent les 100 places demandées.
