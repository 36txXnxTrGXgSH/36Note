# FR-012 — Recherche dans les notes
- Priorité : P1
- Jalon : M1 · Crates : note36-core · Dépend de : FR-005, FR-011
- Taille : S

## Besoin
Une recherche commune à l'outil MCP `rechercher`, à la liste des notes rapides et à la vue complète,
qui ne trahit jamais le contenu d'une note protégée fermée.

## Critères d'acceptation
- [x] `rechercher(requete, Options { dans: Option<id_dossier>, limite })` → résultats `{id, titre,
      chemin (titres des dossiers parents), extrait, occurrences}`, extrait ≤ 160 caractères autour
      de la première occurrence.
- [x] Insensible à la casse et aux accents (« ecole » trouve « École », « OEUF » trouve « œuf »).
- [x] Cherche dans le titre, le texte des blocs, les cellules de tableau et les légendes d'image.
- [x] Notes protégées verrouillées : titre seulement, jamais d'extrait de contenu ; rien de ce qui
      est **à l'intérieur** d'un dossier protégé verrouillé n'apparaît (même règle que `visible()`
      du pont Android) — tests.
- [x] Tri : correspondance dans le titre d'abord, puis activité la plus récente.
- [x] Requête vide ou faite seulement d'espaces → erreur `RequeteVide`.
- [x] Mesure (test `#[ignore]`, noté au journal) : 10 000 notes générées en moins de 300 ms en
      release.

## Notes techniques
- Repli des accents : décomposition Unicode (crate `unicode-normalization`) ou table de repli ;
  traiter aussi les ligatures « œ », « æ ».
- Référence de visibilité : `web/WebApi.kt` (`arbre`, `visible`).

## Notes de livraison
- Repli des accents **sans** `unicode-normalization` (refusée par D-013) : réutilise la table de
  `tableaux::replier` (rendue `pub(crate)`, un mot changé dans `tableaux.rs`) et ignore les
  accents combinants, ce qui couvre aussi un texte décomposé (NFD). « ß » = « ss ».
- `rechercher` est une fonction pure sur une liste d'`Item` (l'appelant passe
  `magasin.lire()?`), avec le trousseau pour le contenu protégé ouvert. Seules les notes sont des
  résultats (pas les dossiers). `Options.dans` inconnu → `DossierIntrouvable`.
- Règle `visible()` étendue aux ancêtres : une note en clair rangée par erreur dans un coffre
  fermé reste cachée, et un chemin ne cite jamais un dossier caché.
- Champ en plus : `dans_titre`. Titre seul correspondant : l'extrait est le début du contenu.
- Mesure (`mesure_dix_mille_notes`, `#[ignore]`) en **debug** : 10 000 notes, 8 750 résultats,
  848 ms. La mesure en release (seuil 300 ms) reste à faire par Package (pas de `--release`
  pour Dépile) : `cargo test -p note36-core --release -- --ignored mesure_dix_mille_notes --nocapture`.

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-14 Dépile : livrée — module `recherche` (repli maison, visibilité étendue aux ancêtres, extraits, tri), 10 tests + 1 mesure ignorée (debug : 848 ms pour 10 000 notes), commit cb88b1c.
- 2026-12-17 Review : ACCEPTÉE — rejoué sur ca40b21 (clippy -D warnings, cargo test --workspace et cargo fmt --check verts). Rien n'est lu d'un coffre fermé : une note est écartée si elle-même ou l'un de ses ancêtres dépend d'un verrou fermé (règle `visible()` étendue aux ancêtres, cycles arrêtés), le contenu chiffré n'est lu que par `Trousseau::blocs_de` (coffre ouvert), une note porteuse de son verrou et fermée n'est trouvée que par son titre, sans extrait ; tests `note_protegee_fermee_titre_seulement` et `rien_de_l_interieur_d_un_dossier_ferme`. Repli des accents sans `unicode-normalization` (D-013), NFD compris. **Mesure en release faite par la revue** : 10 000 notes, 8 750 résultats en 150 ms (seuil 300 ms tenu).
