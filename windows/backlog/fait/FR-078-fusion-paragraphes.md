# FR-078 — Fusion paragraphe par paragraphe
- Priorité : P2
- Jalon : M4 · Crates : note36-sync · Dépend de : FR-001, FR-026
- Taille : M

## Besoin
« Fusionner (paragraphe par paragraphe, fusion automatique de ce qui ne se chevauche pas) »
(cahier § 3).

## Critères d'acceptation
- [x] `fusionner(base, telephone, pc) -> Fusion {blocs, titre, points_bloquants}` à trois voies :
      d'abord par id de bloc (ajouts des deux côtés gardés, suppression d'un côté gardée si l'autre
      n'a pas touché ce bloc), puis, pour un bloc modifié des deux côtés, par lignes (diff3) ;
      lignes qui se chevauchent → point bloquant avec les deux versions.
- [x] Portions recalées sur le texte fusionné (FR-026) ; tableaux fusionnés cellule par cellule ;
      images par bloc ; titre fusionné si un seul côté l'a changé, sinon point bloquant.
- [x] Test de la maquette : base « Pommes, Farine, Beurre doux, Sucre », téléphone ajoute « Œufs
      (×12) » et « Levure », PC ajoute « Cannelle » et retire « Sucre » → « Pommes, Farine, Œufs
      (×12), Beurre doux, Levure, Cannelle », « Sucre » reste retiré, aucun point bloquant.
- [x] Tests : modifications disjointes, chevauchantes, suppression contre modification, tableaux.

## Réalisation (Dépile)
- Module `crates/note36-core/src/fusion.rs` (+ `fusion/tests.rs`, 22 tests), dans `note36-core`
  et non `note36-sync` comme l'indiquait la fiche, sur instruction du décisionnaire (la fusion ne
  dépend que du modèle, de `styles` et de `lignes`).
- `fusionner(base: Option<&Item>, telephone: &Item, pc: &Item) -> Fusion { blocs, titre,
  points_bloquants }` ; `Fusion::est_complete()`. Seuls le titre et les blocs sont fusionnés.
- Par bloc (identifiant) : ajouts gardés, suppression gardée si l'autre côté n'a pas touché le
  bloc, sinon `PointBloquant::Bloc { raison: SupprimeContreModifie(côté) }` ; ordre des blocs :
  les deux suites entrelacées autour de leurs blocs communs.
- Bloc de texte ou de liste modifié des deux côtés : diff3 par ligne ; une ligne = texte +
  portions dans son repère, donc les mises en forme suivent le texte fusionné. Une insertion
  juste avant ou juste après un changement de l'autre côté ne le chevauche pas ; deux insertions
  différentes au même endroit, si. Changements identiques : pris une fois.
- Type, alignement et champs inconnus du bloc : à trois voies (`Proprietes` si les deux côtés
  diffèrent). Tableaux : par lignes puis cellule par cellule (`PointBloquant::Cellule`) ;
  colonnes changées ou groupes de lignes de tailles différentes : `RaisonBloc::Tableau`.
  Images et blocs inconnus : par bloc entier.
- Titre : à trois voies, sinon `PointBloquant::Titre`.
- Sans ancêtre : l'ancêtre pris est la plus longue sous-suite commune des deux côtés (union : rien
  ne passe pour une suppression).
- **Choix à valider** : là où un point bloquant reste ouvert, le résultat contient la version du
  PC à titre provisoire ; `PointBloquant::Lignes` situe cette version dans le bloc fusionné
  (`ligne`, `nb_lignes`) et donne les trois versions en texte. L'alignement fin est limité à
  4 millions de cases (au-delà, la partie centrale compte comme un seul changement).
- `lignes::Morceau`, `morceaux` et `assembler` passent en `pub(crate)` (réutilisés ici).

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-14 Dépile : livrée — fusion à trois voies par bloc, ligne et cellule, 22 tests (maquette comprise), `cargo test --workspace` vert, commit 122a351 (+ 8a0cb85 : retrait d'une ligne de `lib.rs` d'un autre agent emportée par mégarde).
- 2026-12-14 Review : ACCEPTÉE — rejoué sur 0f21dbd (clippy -D warnings et cargo test --workspace verts). Fusion à trois voies par bloc, diff3 par ligne (portions dans le repère de la ligne), tableaux par ligne puis cellule, images par bloc entier, titre à trois voies ; version du PC provisoire là où un point reste ouvert, conforme à D-020 ; sans ancêtre, union (rien ne passe pour une suppression). Ordre des blocs vérifié à la main : un déplacement fait d'un seul côté est conservé (sous-suite commune). Placement dans `note36-core` : consigne du décisionnaire.
