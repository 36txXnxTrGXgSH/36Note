# FR-099 — Corbeille : restauration et vidage sous le verrou
- Priorité : P2 · Jalon : M2 · Crates : note36-core · Dépend de : FR-013
- Taille : S

## Besoin
Dette relevée par la revue de FR-013.

## Critères d'acceptation
- [x] `restaurer` lit l'entrée **sous** le verrou : deux restaurations simultanées
      (application + IA, deux processus) ne donnent jamais de doublon (test à deux processus).
- [x] `vider_si` calcule les images encore citées sous le verrou.
- [x] Une `corbeille.json` illisible remise à zéro lors d'une suppression est **signalée**
      (erreur typée ou événement que l'application affiche), la copie `.illisible-…` restant.
- [x] Nettoyage du titre : même ensemble de blancs que `trim()` de Kotlin (U+0085 conservé),
      test de parité avec `WebApi.kt`.

## Notes de livraison
- `restaurer` : marque `restauration` (ids écrits) posée dans l'entrée sous le verrou des notes,
  avant l'écriture de `36note.json` ; l'entrée est retirée ensuite. Une seconde restauration
  (autre processus, ou reprise après panne) qui trouve un id marqué dans les notes rend ces ids
  sans dupliquer ; une marque dont aucun id n'est présent (panne avant l'écriture) est refaite.
  Test à deux processus : le binaire de test se relance lui-même (`aide_processus_restaurer`,
  ignoré seul), trois tours avec collision d'ids.
- `supprimer` rend désormais `Suppression { id_entree, avertissement: Option<Avertissement> }` ;
  `restaurer` sur une corbeille illisible rend `CorbeilleIllisible` (rien n'est réparé).
- `vider_si` : entrées retirées et images encore citées calculées dans la transaction de
  `corbeille.json` (notes relues par `magasin::charger`, le verrou étant tenu) ; les fichiers
  d'images sont effacés après l'écriture.
- `operations::blanc_kotlin` (public) ; test de parité sur tous les points de code.

## Journal
- 2026-12-17 Décisionnaire : créée d'après la revue groupée (FR-013, FR-011).
- 2026-12-17 Dépile : livrée — restauration et vidage sous le verrou (marque de restauration), remise à zéro signalée, trim de Kotlin, 4 tests, commit edace8b.
- 2026-12-17 Dépile : le commit edace8b porte par erreur le message « FR-017 : Fusion d'une sauvegarde importée » (fichier de message partagé dans le dossier temporaire, écrasé par un autre agent entre l'écriture et `commit-tree`) ; son contenu est bien FR-099 seul (vérifié fichier par fichier), le vrai FR-017 est df651a2. Historique non réécrit (main avait avancé). Désormais un message par commit, à nom unique.
- 2026-12-18 Review : ACCEPTÉE — restauration sous le verrou des notes avec marque `restauration`
  écrite dans `corbeille.json` avant `36note.json` (une panne se répare à la restauration
  suivante), `vider_si` calcule les images orphelines sous le même verrou, `Suppression` porte
  l'avertissement. Code livré dans edace8b (message erroné, voir sa note git) ; le formatage de
  `corbeille.rs` a été corrigé par fd6a0a0 (diff hors blancs vérifié : formatage seul). clippy
  -D warnings et `cargo fmt --check` propres, 696 tests verts à 59ff8e2.
