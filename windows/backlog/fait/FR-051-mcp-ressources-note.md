# FR-051 — Connecteur MCP : ressources `note://<id>` en Markdown
- Priorité : P1
- Jalon : M2 · Crates : note36-ia · Dépend de : FR-021
- Taille : S

## Besoin
« Ressources MCP : chaque note en Markdown (`note://<id>`) » (cahier § 4) : le client peut joindre
une note au contexte sans appel d'outil.

## Critères d'acceptation
- [x] `capabilities.resources = {subscribe: false, listChanged: false}` dans `initialize`.
- [x] `resources/list` : chaque note lisible (non protégée) → `{uri: "note://<id>", name: titre,
      mimeType: "text/markdown"}` ; pagination par `cursor` (100 par page, `nextCursor`).
- [x] `resources/templates/list` → modèle `note://{id}`.
- [x] `resources/read {uri}` → `contents: [{uri, mimeType: "text/markdown", text}]` (Markdown
      enrichi, FR-015) ; uri mal formée ou inconnue → erreur -32002 « Ressource introuvable » ;
      note protégée → erreur, aucun contenu.
- [x] Tests d'intégration (liste paginée sur 250 notes inventées, lecture, refus).
- [x] `docs/CONNECTEURS-IA.md` mis à jour.

## Notes de livraison
- Module `note36-ia::ressources`, branché dans `serveur.rs` (`resources/list`,
  `resources/templates/list`, `resources/read`).
- Curseur = id de la dernière note de la page (tri par id) : pas de décalage si la base change
  entre deux pages.
- Note protégée : -32002 avec le message de `lire_note` (« Note protégée : … ») plutôt que
  « Ressource introuvable », pour que l'IA sache pourquoi ; jamais de contenu.
- Les tests de session (`serveur/tests.rs`, `tests/session.rs`) prennent désormais
  `prompts/list` comme méthode inconnue, et attendent la capacité `resources`.

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-18 Dépile : livrée — module `ressources` (liste paginée par id, modèle, lecture Markdown, refus -32002), 3 tests sur 250 notes inventées, commit 806369c (ARCHITECTURE rétablie en 83db686).
- 2026-12-18 Review : ACCEPTÉE — capacité `resources` annoncée ; `resources/list` ne donne que des
  notes visibles et non protégées (règles de `Vue`), triées par id, 100 par page, curseur = dernier
  id (stable si la base change) ; modèle `note://{id}` ; `resources/read` refuse une note protégée
  (élément ou ancêtre) avant tout autre contrôle et sans contenu (-32002), uri mal formée,
  inconnue ou dossier → -32002 « Ressource introuvable ». La réparation 83db686 d'ARCHITECTURE
  n'ajoute que la section FR-051 (rien de perdu par rapport à 806369c~1). clippy propre,
  784 tests verts à 179b2cf.
