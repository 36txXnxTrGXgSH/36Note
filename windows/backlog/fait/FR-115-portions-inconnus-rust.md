# FR-115 — Champs inconnus des portions côté PC (D-040)
- Priorité : P1 · Jalon : M4 · Crates : note36-core, note36-app · Dépend de : FR-089
- Taille : S

## Critères d'acceptation
- [x] `StyleSpan` Rust : une portion qui ne porte qu'un champ inconnu n'est pas vide ; deux
      portions ne fusionnent que si leurs champs inconnus sont égaux (ordre des clés indifférent).
- [x] Mise en forme (barre rapide, ruban, outils IA `mettre_en_forme`) : chaque morceau garde les
      inconnus de la portion d'origine ; « Effacer la mise en forme » les conserve.
- [x] Frappe dans un paragraphe et dans une cellule (rapide et vue complète) : inconnus conservés.
- [x] Bloc coupé : première moitié garde les inconnus du bloc, seconde non (déjà la règle `couper`) — test.
- [x] Vecteur commun avec Android (`PortionsInconnusTest`) : mêmes résultats sur les trois
      scénarios de la revue de FR-089.

## Réalisation (pour la revue)
Le cœur suivait déjà D-040 pour l'essentiel : `est_vide` et `meme_style_que` comptent `extra`
(déstructuration complète, FR-026), `appliquer` reprend l'`extra` de la portion d'origine pour
chaque morceau, et la revue de FR-059 (b24d40d, gardé tel quel) a corrigé `styles::effacer`
(champs inconnus conservés, test `effacer_garde_les_champs_inconnus`). La fiche ajoute les
preuves par les vrais chemins et le vecteur commun ; aucun changement de comportement.
- `lignes::couper` devient public (documenté : première moitié = bloc d'origine raccourci avec
  ses champs inconnus, seconde = bloc neuf sans eux), pour le vecteur commun.
- Chemins vérifiés : barre rapide et ruban (mode rapide et vue complète passent par `Edition`
  → `Document::basculer_attribut`, `appliquer_changement`, `effacer_mise_en_forme`, niveau de
  titre), frappe (`Document::inserer`, `supprimer`, `retour_arriere`, recollage de deux
  paragraphes), cellules (`TableData::definir_cellule`, appelée par la saisie de cellule du mode
  rapide et de `tableau_page`), outil IA (`appliquer_demande`, paragraphe et cellule).
  Rien de changé dans `note36-app` : aucun chemin d'interface ne fabrique de portion neuve
  hors de ces fonctions (seul l'affichage du titre en gras, jamais enregistré).
- **Vecteur commun** `tests/vecteurs/communs/portions-inconnus.json` (21 cas, écrits à la main,
  documentés dans `tests/vecteurs/LISEZ-MOI.md`) : les trois scénarios de la revue de FR-089
  (frappe → portion à champ inconnu seul gardée ; pas de fusion si inconnus différents ou
  absents d'un côté, fusion s'ils sont égaux, ordre des clés indifférent ; « Gras » posé et
  retiré, couleur et taille en points sur une partie), « Effacer » avec et sans champ inconnu,
  héritage de la frappe juste après une portion, effacement entre deux portions, frappe et
  effacement dans une cellule, `couper` au milieu, en tête et après la fin.
  - Rust : `crates/note36-core/tests/portions_inconnus.rs` (12 tests, dont le vecteur) ;
    vérifié rouge en retirant `extra` de `meme_style_que` (5 tests en échec).
  - Android : `PortionsInconnusVecteurTest` sur une copie du vecteur
    (`app/src/test/resources/vecteurs-communs/`), commit local **1386c4c** (aucun push, ni
    versionCode ni Changelog, D-022) : vert sans toucher au code Android.
- `crates/note36-ia/tests/mise_en_forme_inconnus.rs` (2 tests) : `mettre_en_forme` sur un
  paragraphe (gras + couleur sur une partie, puis tout retirer : le champ reste, les morceaux
  refusionnent) et sur une cellule (italique + taille en points).
- Vérifications (arbre temporaire = HEAD f756144 + ces fichiers) : `cargo fmt --all -- --check`,
  `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` verts ;
  Android `:app:testDebugUnitTest --tests "*PortionsInconnus*"` vert (7 + 1).

Points ouverts (hors critères, signalés au décisionnaire) :
- `Document::supprimer` sur plusieurs blocs : le reste du dernier bloc garde son identifiant
  mais repart sans les champs inconnus de ce bloc (sortie de `couper`) ; de même Entrée sur le
  premier élément vide d'une liste (le paragraphe reprend l'id, pas les champs). Conforme à la
  lettre de D-040 (« seconde moitié sans »), mais `word.js` d'Android garde les champs d'un bloc
  qui garde son id : à trancher si l'on veut la règle « même id ⇒ mêmes champs ».
- Collage mis en forme (`Edition::inserer_mis_en_forme`) : le texte collé juste après une
  portion en hérite (règle de frappe), puis « Effacer » y laisse les champs inconnus de cette
  portion (D-040) ; conséquence logique, à confirmer.

## Journal
- 2026-12-19 Décisionnaire : créée (D-040 vaut aussi pour Rust).
- 2026-12-19 Dépile : prise en charge.
- 2026-12-19 Dépile : livrée — D-040 prouvé par les vrais chemins (Document, cellules, outil IA), b24d40d (effacer) intégré, lignes::couper public, vecteur commun tests/vecteurs/communs/portions-inconnus.json vérifié par Rust et Android ; commit cc2514b, commit Android local 1386c4c ; en revue.
- 2026-12-19 Review : ACCEPTÉE — rejoué dans des worktrees : Rust sur cc2514b (fmt, clippy
  -D warnings, test --workspace verts ; `portions_inconnus` 12/12, `mise_en_forme_inconnus` 2/2),
  Android sur 1386c4c (`:app:testDebugUnitTest --offline --rerun` : 391 tests, 0 échec, dont
  `PortionsInconnusVecteurTest`). Vecteur commun identique octet pour octet (hors fins de ligne)
  dans les deux dépôts ; égalité Kotlin fiable (`inconnus` dans le constructeur de la data
  class), égalité Rust indifférente à l'ordre (vérifiée par le cas dédié). Mutation rejouée :
  `extra` retiré de `meme_style_que` → 5 tests rouges, dont le vecteur. Chemins d'interface
  contrôlés : cellules par `definir_cellule` (mode rapide et `tableau_page`), aucune portion
  fabriquée hors du cœur (sauf collage HTML, contenu neuf). Petite correction de revue : le
  commentaire de tête de `portions_inconnus.rs` citait `vecteurs-rust/` au lieu de
  `vecteurs-communs/`. Points ouverts de la fiche (fusion de blocs par `supprimer`, Entrée sur
  une liste vide, collage après une portion) laissés au décisionnaire : conformes à D-040.
