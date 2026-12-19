# FR-020 — Connecteur MCP : transport stdio, `initialize`, `tools/list`
- Priorité : P0
- Jalon : M1 · Crates : note36-ia · Dépend de : FR-007
- Taille : M

## Besoin
`36note-mcp.exe` doit parler le Model Context Protocol sur l'entrée/sortie standard, en JSON-RPC
2.0 implémenté à la main, sans aucune dépendance réseau (cahier § 4, DÉCIDÉ).

## Critères d'acceptation
- [x] Lecture de stdin ligne par ligne (un message JSON-RPC par ligne, UTF-8), réponses sur stdout
      une par ligne terminée par `\n`, vidée à chaque message ; **rien d'autre** sur stdout ;
      diagnostics sur stderr.
- [x] Erreurs JSON-RPC : JSON illisible → -32700 (id null) ; requête invalide ou lot (tableau) →
      -32600 ; méthode inconnue → -32601 ; paramètres invalides → -32602 ; erreur interne → -32603
      sans détail sensible. Une notification (sans id) ne reçoit jamais de réponse.
- [x] `initialize` : `protocolVersion` = celle demandée si elle est dans `2025-06-18`,
      `2025-03-26`, `2024-11-05`, sinon `2025-06-18` ; `capabilities.tools.listChanged = false` ;
      `serverInfo {name: "36note-mcp", version}` ; `instructions` : court texte français (notes,
      dossiers, notes protégées illisibles, suppression vers la corbeille).
- [x] `notifications/initialized` acceptée ; `ping` → `{}` ; toute autre requête avant
      `initialize` → erreur -32600 « Session non initialisée ».
- [x] `tools/list` : outils fournis par un registre ; chaque outil a `name`, `title`, `description`
      en français et un `inputSchema` strict (`type: object`, `additionalProperties: false`,
      `required`).
- [x] `tools/call` : outil inconnu → -32602 ; arguments non conformes (champ en trop, mauvais type,
      valeur hors bornes) → résultat `isError: true` avec un message français ; succès →
      `content: [{type: "text", text}]` et `structuredContent` quand la version négociée est
      `2025-06-18`.
- [x] Options : `--cible pc` (défaut) ; `--cible telephone --adresse h:p` → « cible téléphone pas
      encore disponible » sur stderr, code de sortie 2 (jusqu'à FR-088) ; `--donnees <dossier>` ;
      `--version` ; `--aide` (en français).
- [x] Fin de stdin → sortie propre, code 0. Ligne de plus de 10 Mio → -32600, ligne ignorée, le
      serveur continue.
- [x] Tests d'intégration : le binaire est lancé, une session scriptée (initialize, initialized,
      tools/list, ping, erreurs) donne exactement les réponses attendues.

## Notes techniques
- Validation de schéma minimale maison (types, `required`, `additionalProperties`, `enum`,
  `minimum`/`maximum`, `maxLength`) : pas de crate de schéma.
- Documentation utilisateur : FR-024.

## Choix de réalisation (pour la revue)
- Aucune nouvelle dépendance : `serde_json` et `thiserror` seulement ; le `Cargo.toml` racine
  n'est pas touché.
- Registre **vide** en FR-020 (`Registre::standard()`) : `tools/list` répond `{"tools": []}` ;
  les outils arrivent avec FR-021 et suivantes. `tools/call` est testé avec un outil d'essai
  (tests unitaires de `serveur`). `Registre::ajouter` refuse un nom en double et un schéma non
  strict (`schema::verifier_strict`, récursif).
- Le magasin (FR-007/008) est ouvert **à la demande** (`Contexte::magasin`) : une session
  `initialize` / `tools/list` / `ping` ne touche pas au disque (vérifié par le test
  d'intégration : le dossier `--donnees` n'est pas créé).
- `ping` est servi aussi avant `initialize` (MCP le permet) ; un second `initialize` →
  -32600 « Session déjà initialisée ». Les requêtes sont acceptées dès la réponse à `initialize`,
  sans attendre `notifications/initialized`.
- Identifiant : texte ou entier (MCP) ; `null`, décimal, booléen → -32600 d'identifiant `null`.
  Une réponse envoyée par le client (`result`/`error` sans `method`) est ignorée.
- `params` non objet pour nos méthodes → -32602 ; `params` scalaire → -32600 (JSON-RPC).
  `tools/list` avec un `cursor` → -32602 (aucune pagination).
- Succès de `tools/call` : `isError: false` écrit explicitement ; `structuredContent` seulement
  en `2025-06-18`. Une erreur `ErreurOutil::Interne` → -32603 « Erreur interne du connecteur »,
  le détail sur stderr seulement.
- Validation maison : en plus de la liste de la fiche, `minLength`, `items`, `minItems`,
  `maxItems`, `type` multiple ; un entier écrit `3.0` est accepté (JSON Schema) et normalisé en
  `3`. Longueurs en caractères Unicode.
- Ligne de commande stricte : option inconnue, valeur manquante, option répétée, `--adresse`
  sans `--cible telephone` → message sur stderr, code 2 ; `--aide` (alias `--help`, `-h`, `/?`)
  l'emporte sur tout. Codes de sortie : 0 normal, 1 panne (dossier introuvable, sortie
  fermée), 2 ligne de commande ou cible téléphone.
- BOM UTF-8 en tête de ligne et `\r` final tolérés ; lignes vides ignorées. Une ligne trop
  longue n'est jamais gardée en mémoire (octets jetés jusqu'au `\n`).
- Sous `cargo test`, le journal passe par `eprintln!` (capturé par le banc d'essai).
- `cargo fmt` n'a été lancé que sur `note36-ia` (`cargo fmt -p note36-ia`) : `--all` aurait
  reformaté les fichiers en chantier des autres agents.

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-13 Dépile : livrée — serveur MCP stdio (JSON-RPC 2.0 à la main, initialize avec
  négociation de version, ping, tools/list sur un registre, tools/call avec validation de
  schéma maison), options de 36note-mcp ; 45 tests unitaires + 9 tests d'intégration (binaire
  lancé), commit 5706d2d.
- 2026-12-13 Dépile : incident de commit — le commit 5706d2d a emporté par erreur les fichiers
  que l'agent de FR-029 avait déjà indexés (`crates/note36-core/src/lignes*`, `styles*`,
  `lib.rs`, fiche FR-029) : course entre deux agents sur l'index commun. Rien n'est perdu
  (contenu identique à leur travail), seul le message de commit est trompeur ; historique non
  réécrit (d'autres agents commitaient au même moment). Section FR-029 de `ARCHITECTURE.md`
  apparue en double dans 19e7cc0 : doublon retiré.
- 2026-12-13 Review : ACCEPTÉE — rejoué sur 007a1a0 (clippy, 45 tests unitaires + 9
  d'intégration, binaire lancé : verts). Chaque critère est couvert par un test (codes
  -32700…-32603, notifications sans réponse, négociation des trois versions, `ping` avant
  `initialize`, `structuredContent` seulement en 2025-06-18, ligne de 10 Mio + 1 jetée sans
  être gardée, codes de sortie 0/1/2). Rien n'écrit sur stdout hors des réponses ; aucune
  dépendance ajoutée ; profondeur de validation bornée par la limite de récursion de
  serde_json. Remarques mineures : le journal de démarrage cite le dossier des données sur
  stderr (local, acceptable) ; le test d'intégration lit stdout puis stderr à la suite (blocage
  possible si stderr dépassait 64 Kio, pas le cas aujourd'hui). L'incident de commit (contenu
  de FR-029 dans 5706d2d) est jugé avec FR-029.
