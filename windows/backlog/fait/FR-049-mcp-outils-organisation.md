# FR-049 — Connecteur MCP : organiser (dossiers, renommer, déplacer, couleurs, épingles, corbeille, remplacer)
- Priorité : P1
- Jalon : M2 · Crates : note36-ia · Dépend de : FR-013, FR-022
- Taille : M

## Besoin
Que l'IA puisse **organiser** les notes (cahier § 4) : `creer_dossier`, `renommer`, `deplacer`,
`colorer`, `epingler`, `supprimer`, `remplacer_texte`.

## Critères d'acceptation
- [x] `creer_dossier {titre, parent?, couleur?: 0..28}` → `{id}`.
- [x] `renommer {id, titre}` ; `colorer {id, couleur: 0..28}` ; `epingler {id, valeur: bool}`
      (idempotent).
- [x] `deplacer {id, dossier: string | null}` : éléments protégés refusés (« un élément protégé se
      déplace depuis 36Note »), cycles refusés.
- [x] `supprimer {id}` → corbeille (origine IA) ; réponse « Envoyé à la corbeille de 36Note,
      restaurable » ; élément verrouillé refusé.
- [x] `remplacer_texte {id, chercher, remplacer, tout?: bool (défaut vrai), casse?: bool (défaut
      vrai)}` → nombre de remplacements (0 n'est pas une erreur) ; portions recalées ; cellules
      comprises.
- [x] Toute écriture : verrou, bornes, journal ; élément protégé → refus sans contenu.
- [x] Schémas stricts ; tests d'intégration pour chaque outil et chaque refus.
- [x] `docs/CONNECTEURS-IA.md` mis à jour (liste des outils).

## Notes de livraison
- Module `note36-ia::outils_organisation` ; cœur : `Operations::remplacer_texte`,
  `remplacer_dans_blocs`, `remplacer_dans_texte`.
- `docs/CONNECTEURS-IA.md` créé ici avec la liste des outils (lecture, écriture, organisation) ;
  le reste de la page vient avec FR-024.
- `epingler` déjà dans l'état demandé : réponse `change: false`, ni écriture ni ligne de
  journal.
- `supprimer` d'un dossier non protégé qui contient un coffre : permis (FR-013), le coffre part
  chiffré dans la corbeille.
- `remplacer_texte` : le titre n'est pas concerné ; une portion qui couvrait exactement le texte
  remplacé couvre son remplaçant (règle de `styles::decaler`) ; casse ignorée caractère par
  caractère (« ß » ≠ « ss »).
- D-007 : la cible téléphone n'existe pas encore ; le refus de `supprimer` y sera ajouté avec
  FR-088. D-028 : comme FR-022, `coffres` à brancher dans `Operations` (création, ajout,
  remplacement, et `annuler`) dès qu'il est commité.
- Mineurs de la revue de FR-022 traités ici : l'état « après » de `creer_note` (et de
  `creer_dossier`) vient de la transaction même (`creer_note_rendue`, `creer_dossier_rendu`) ;
  le cas d'une ligne de journal impossible après une écriture réussie est documenté (code,
  ARCHITECTURE, CONNECTEURS-IA).

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-18 Dépile : livrée — module `outils_organisation` (7 outils, refus des éléments protégés, journal), `Operations::remplacer_texte`, 6 tests d'intégration + 2 du cœur, mineurs de FR-022, commit 59c49ec.
- 2026-12-18 Review : ACCEPTÉE — chaque outil refuse un élément protégé (ancêtres compris) avant
  d'écrire, et `Operations` refait les contrôles dans la transaction (`deplacer` : élément,
  source et destination protégés, cycles, `respecter_coffres`) ; suppression vers la corbeille
  avec origine IA ; `remplacer_texte` sans réécriture quand il n'y a aucune occurrence, portions
  recalées de la dernière occurrence à la première, cellules comprises ; journal pour chaque
  écriture ; `epingler` sans changement → ni écriture ni journal. Remarques : `modifier_element`
  relit l'élément « après » hors de la transaction (même remarque mineure que FR-022) ; le
  branchement du module `coffres` (D-028) est revu à part (f22bdd8). 782 tests verts à 1ab0fef.
