# FR-050 — Connecteur MCP : outils des notes rapides
- Priorité : P1
- Jalon : M2 · Crates : note36-ia · Dépend de : FR-022, FR-028
- Taille : S

## Besoin
`notes_rapides_lister`, `note_rapide_creer`, `note_rapide_ajouter` (cahier § 4) : l'IA prend des
notes dans le même dossier que l'utilisateur, visibles aussitôt dans les onglets.

## Critères d'acceptation
- [x] `notes_rapides_lister {limite?: 1..200 (défaut 50)}` → `{id, titre (première ligne),
      modifie, extrait (80 caractères)}` ; notes protégées : titre seulement.
- [x] `note_rapide_creer {texte}` → crée la note dans le dossier rapide (créé si besoin, FR-028) ;
      renvoie `{id, titre}`.
- [x] `note_rapide_ajouter {id?, texte}` → ajoute à la fin de la note (défaut : la note rapide
      modifiée le plus récemment), en lignes supplémentaires du dernier bloc TEXT ou dans un
      nouveau bloc ; note protégée → refus.
- [x] Journal, verrou, bornes ; test : l'application (magasin surveillé) voit la note en ≤ 1 s.
- [x] `docs/CONNECTEURS-IA.md` mis à jour.

## Notes de livraison
- Module `note36-ia::outils_rapides` ; cœur : `Operations::creer_note_rapide_rendue` (même règle
  D-001 que `creer_note_rapide`, la note rendue est celle écrite dans la transaction) et
  `Operations::ajouter_lignes` (une transaction, bornes, coffres D-028). `rapide.rs` n'est pas
  modifié.
- `notes_rapides_lister` n'écrit rien : sans dossier rapide, liste vide (même recherche que
  `dossier_rapide`, sans création) ; réponse `{notes, total}`, chaque note avec `protegee` ;
  titre de repli `titre_depuis_blocs` pour une note sans titre non protégée.
- `note_rapide_creer` crée le dossier rapide s'il manque (comme l'application) ; seule la note
  est journalisée (l'annulation l'envoie à la corbeille, le dossier reste).
- `note_rapide_ajouter` sans `id` : la note rapide visible la plus récente ; protégée → refus
  (pas de repli sur une autre) ; avec `id` : toute note non protégée. Le texte prolonge le
  dernier paragraphe (`\n`), sinon un nouveau paragraphe.
- Test de visibilité : un magasin « application » abonné (`surveiller`) reçoit
  `Changement::Notes` moins d'une seconde après `note_rapide_creer`.

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-18 Dépile : livrée — module `outils_rapides` (3 outils journalisés), `creer_note_rapide_rendue`, `ajouter_lignes`, 5 tests d'intégration + 2 du cœur, commit a88bc2e.
- 2026-12-19 Review : ACCEPTÉE — rejoué sur 8c2d445 (worktree propre) : fmt, clippy et tests verts. Sécurité : note protégée (ou sous un coffre) jamais lue ni modifiée (`element_modifiable` avant, `blocs_de` → `Verrouille` puis `coffres::faire_respecter` sur l'état final dans la transaction) ; dossier rapide dans un coffre fermé → refus (`DossierVerrouille` / D-028) ; lister n'écrit rien ; journal = forme stockée. D-001 respectée par `creer_note_rapide_rendue`. Mineurs : `total` de `notes_rapides_lister` compte aussi les notes invisibles (sous un coffre fermé), ce qui en révèle le nombre — compter après le filtre `visible` ; `note_rapide_ajouter` sur une note rapide au titre vide laisse le titre vide (le texte va dans le corps), à reconsidérer avec D-001.
- 2026-12-19 Dépile : mineur traité — `total` compté après le filtre `visible` (test `le_total_ne_compte_pas_les_notes_cachees`), commit 1b23a5c. Le titre vide de `note_rapide_ajouter` reste tel quel (D-001 : le texte ajouté va au corps).
