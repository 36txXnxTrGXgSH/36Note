# FR-070 — Connecteur MCP : `inserer_tableau`, `lire_tableau`, `modifier_cellule`
- Priorité : P2
- Jalon : M3 · Crates : note36-ia · Dépend de : FR-027, FR-049
- Taille : M

## Besoin
Que l'IA puisse créer et tenir des tableaux (cahier § 4).

## Critères d'acceptation
- [x] `inserer_tableau {id, lignes: [[string]], entete?: bool (défaut vrai), position?: "fin" |
      entier (index de bloc)}` → `{bloc}` ; lignes de longueurs inégales complétées par des cellules
      vides.
- [x] `lire_tableau {id, bloc?: string, index?: entier (n-ième tableau, défaut 1)}` → `{bloc,
      entete, lignes, misesEnForme}`.
- [x] `modifier_cellule {id, bloc, ligne, colonne, texte, agrandir?: bool}` → portions de la
      cellule recalées ; hors bornes → `isError` sauf `agrandir`.
- [x] Bornes 5 000 × 100 et 10 000 caractères par cellule ; note protégée → refus ; journalisé.
- [x] Tests d'intégration ; `docs/CONNECTEURS-IA.md` mis à jour.

## Notes de livraison
- Module `note36-ia::outils_tableaux` (`bloc_tableau` et `modifier_cellule` purs) ; écritures par
  `Operations::modifier_contenu` (FR-069 : une transaction, essai à blanc, bornes, D-028),
  journalisées ; `lire_tableau` n'écrit rien.
- Indices : `position`, `ligne`, `colonne` depuis 0 ; `index` (n-ième tableau) depuis 1, comme
  `occurrence` de `mettre_en_forme`. `position` égale au nombre de blocs = fin ; au-delà : refus.
- `modifier_cellule` recale les portions de la cellule par `styles::recaler` (comme l'éditeur) ;
  `agrandir` étend lignes et colonnes de cellules vides (toutes les lignes à la même largeur),
  dans les bornes 5 000 × 100.
- `lire_tableau` rend `misesEnForme` telles que stockées (`cellSpans`, positions en UTF-16).
- Réponses : `inserer_tableau` → `{id, bloc, modifie}` ; `modifier_cellule` → `{id, bloc,
  ligne, colonne, modifie}`.

### Correction après revue (2026-12-19)
- Par la correction centrale de FR-069 (`IssueContenu`) : `modifier_cellule` avec le texte déjà
  présent → succès `inchange: true`, fichier et journal intacts, `modifie` = date en place.
- `lire_tableau` passe par `note_lisible` (`outils_lecture.rs`), la vérification d'accès en
  lecture partagée avec `lire_note`, et non plus par `element_modifiable`.
- Test : `cellule_reecrite_a_l_identique_rien_d_ecrit`.

## Retour de revue
Rejoué le 2026-12-19 sur 8c2d445 (worktree propre) : fmt, clippy -D warnings et tests verts.
Refus des notes protégées, bornes 5 000 × 100 / 10 000, D-028 (par `modifier_contenu`) et
recalage des portions corrects ; `lire_tableau` n'écrit rien. Mais :

1. **`modifier_cellule` avec le texte déjà présent : fichier réécrit, `updatedAt` avancé,
   entrée au journal** (gravité haute au regard de la consigne « aucun fichier réécrit sur
   demande sans effet » ; effet sur la synchro : note vue comme modifiée).
   - Scénario (vérifié par une sonde) : `modifier_cellule {id, bloc, ligne: 0, colonne: 0,
     texte: "a"}` sur une cellule qui contient déjà « a » → `36note.json` réécrit et une ligne de
     journal avant == après.
   - Correction attendue : celle de FR-069 (comparaison avant / après dans
     `Operations::modifier_contenu`, sans écriture dans la transaction) suffit si elle est faite
     là ; sinon `modifier_cellule` rend `Ok(None)` quand ni le texte ni la taille du tableau ne
     changent. L'outil répond alors un succès sans journal (pas `interne("écriture sans
     résultat")`).
   - Test attendu : cellule réécrite à l'identique → octets du fichier et journal inchangés,
     réponse non `isError`.

Mineur : `lire_tableau` passe par `element_modifiable` (nom trompeur pour une lecture : refus
correct, mais un futur assouplissement de l'écriture l'assouplirait aussi) — un
`element_lisible` partagé avec `lire_note` serait plus sûr.

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-18 Dépile : livrée — `inserer_tableau`, `lire_tableau`, `modifier_cellule` (portions recalées, agrandir), 4 tests, commit 075b9d3.
- 2026-12-19 Review : REFUSÉE — modifier_cellule avec le texte déjà présent réécrit le fichier et journalise ; à corriger avec FR-069 (modifier_contenu), test à ajouter (voir Retour de revue).
- 2026-12-19 Dépile : corrigée — cellule réécrite à l'identique : rien d'écrit ni journalisé (`IssueContenu`), `lire_tableau` par `note_lisible`, 1 test, commit 1b23a5c.
- 2026-12-19 Review : ACCEPTÉE — rejoué à bbb801c (worktree propre) : fmt, clippy -D warnings, cargo test --workspace verts. `modifier_cellule` à l'identique : `IssueContenu::Inchange`, fichier et journal intacts, `modifie` = date en place (test `cellule_reecrite_a_l_identique_rien_d_ecrit`) ; mineur traité (`lire_tableau` par `note_lisible`, la vérification de `lire_note`).
