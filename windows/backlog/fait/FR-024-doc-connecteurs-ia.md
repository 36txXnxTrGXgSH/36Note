# FR-024 — Documentation `docs/CONNECTEURS-IA.md`
- Priorité : P1
- Jalon : M1 · Crates : docs · Dépend de : FR-022
- Taille : S

## Besoin
L'utilisateur doit pouvoir brancher LM Studio, Claude Desktop ou tout client MCP sur
`36note-mcp.exe` sans aide.

## Critères d'acceptation
- [x] `docs/CONNECTEURS-IA.md`, en français : à quoi sert le connecteur ; où se trouve
      `36note-mcp.exe` (dossier d'installation ou archive portable, désigné par
      `<dossier de 36Note>`, jamais un chemin du poste de développement).
- [x] Claude Desktop : fichier `claude_desktop_config.json` (emplacement indiqué de façon générique
      : `%APPDATA%\Claude\`), bloc `mcpServers` complet à copier avec `command` et `args`
      (`--cible pc`) et la précision sur les barres obliques inverses doublées en JSON.
- [x] LM Studio : fichier `mcp.json` (même forme `mcpServers`), où le modifier dans l'application,
      et conseil de choisir un modèle qui gère les appels d'outils.
- [x] Autre client MCP (stdio) : commande, arguments, variable `NOTE36_DONNEES` facultative.
- [x] Liste des outils disponibles avec une phrase chacun ; la règle « cette liste est tenue à jour
      par chaque fiche MCP » est écrite en tête de section.
- [x] Sécurité : notes protégées illisibles et non modifiables, `--autoriser-mot-de-passe` (à venir,
      avec ses risques), journal `ia-journal.jsonl`, annulation depuis l'application, corbeille.
- [x] Cible téléphone : section « à venir » (complétée par FR-088).
- [x] Dépannage : `36note-mcp --version`, exemple de session JSON-RPC à coller dans un terminal
      (`initialize` puis `tools/list`) dont la réponse documentée est vérifiée à la main et
      reproduite dans la page.
- [x] `README.md` renvoie vers cette page.

## Notes techniques
- Les noms de fichiers de configuration et menus des clients évoluent : formuler en restant
  général et dater la vérification.

## Notes de livraison
- `docs/CONNECTEURS-IA.md` complet (la liste des outils et des ressources y était déjà, tenue par
  FR-049 et FR-051) ; `README.md` y renvoie.
- Session `initialize` + `notifications/initialized` + `tools/list` jouée à la main le
  2026-12-18 contre `36note-mcp 0.1.0` (dossier de données vide, inventé) ; la réponse à
  `initialize` est reproduite telle quelle (comparée au caractère près), l'ordre des 12 outils
  aussi.
- Menus de Claude Desktop et de LM Studio décrits de façon générale et datés (non vérifiés dans
  ces applications, absentes du poste) ; aucun chemin local, `<dossier de 36Note>` partout.
- Ollama : présenté par un client MCP qui pilote un modèle Ollama (Ollama ne lance pas de
  serveur MCP), avec l'exemple `mcpServers` générique et `NOTE36_DONNEES`.
- `--autoriser-mot-de-passe` présenté comme à venir, désactivé par défaut, avec son risque.

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-18 Dépile : livrée — `docs/CONNECTEURS-IA.md` (Claude Desktop, LM Studio, client stdio et Ollama, outils, ressources, sécurité, cible téléphone à venir, dépannage avec session vérifiée), lien dans `README.md`, commit a1e2b59.
- 2026-12-18 Review : ACCEPTÉE — page en français, aucun chemin du poste (`<dossier de 36Note>`,
  `%APPDATA%`, exemple `C:\Programmes\…` inventé), blocs `mcpServers` génériques, barres
  obliques doublées expliquées, sécurité claire (notes protégées hors de portée même ouvertes,
  option à venir et son risque, journal, annulation, corbeille). Session de dépannage rejouée par
  la revue contre `36note-mcp` compilé à 1ab0fef sur un dossier vide inventé : réponse à
  `initialize` identique à celle de la page, au caractère près, et ordre des 12 outils
  conforme ; aucun fichier créé. Menus de Claude Desktop et de LM Studio non vérifiables ici :
  hors motif, comme convenu.
