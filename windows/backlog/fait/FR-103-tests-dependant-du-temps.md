# FR-103 — Tests dépendant du temps : robustes sous forte charge
- Priorité : P2 · Jalon : M2 · Crates : note36-core · Dépend de : FR-009, FR-096
- Taille : S

## Besoin
Avec 6 agents qui compilent en parallèle, `verrou_occupe` et
`surveillance_regroupe_les_rafales` échouent par intermittence (délai de 200 ms dépassé).

## Critères d'acceptation
- [x] Aucun test ne compare une durée absolue courte (< 1 s) sans marge liée à une mesure faite
      dans le test même (comme le test de rafale de FR-009).
- [x] Les tests du magasin et de la surveillance passent 50 fois de suite pendant qu'une
      compilation `cargo build --workspace` tourne en parallèle.
- [x] Les garanties réelles (latence ≤ 1 s de FR-009, attente du verrou) restent prouvées.

## Journal
- 2026-12-17 Décisionnaire : créée d'après le rapport de FR-016/017.
- 2026-12-19 Dépile : livrée — `magasin/tests.rs` : `PATIENCE_SOUS_CHARGE` (60 s) pour tout
  résultat certain dont l'instant dépend de la charge ; `verrou_occupe` réessaie après la
  libération au lieu d'exiger le verrou en 200 ms (le refus après ≥ 200 ms reste prouvé) ;
  `huit_fils_cent_modifications_aucune_perdue` et le fils de `deux_processus_quatre_cents_notes`
  attendent le verrou sans borne courte (aucune perte prouvée, plus d'`Occupe` sous charge) ;
  `surveillance_regroupe_les_rafales` attend le premier événement 10 s puis compte 8 fenêtres
  de regroupement (borne haute inchangée, liée à la durée mesurée de la rafale) ;
  `transaction_imbriquee_echoue_sans_bloquer` prouvé sans chronomètre (`Occupe { attente: 0 }`) ;
  `attente_en_suspens_reprise_par_la_demande_suivante` : course réelle trouvée sous charge (le
  verrou rendu après un `sleep(100 ms)` arrivait parfois avant la reprise, et l'attente sans
  personne le relâchait comme prévu → nouveau fil) ; le verrou n'est plus rendu qu'une fois la
  reprise constatée (`Verrou::attente_en_suspens`, `cfg(test)`, lu sous le verrou de la
  reprise). Garanties réelles gardées : latence ≤ 1 s et verrou libéré en < 1 s après la mort
  d'un processus (`tests/magasin_processus.rs`, inchangés). Mesure : 50 tours × 3 copies
  parallèles des 39 tests `magasin::` (150 exécutions), avec des `cargo build --workspace`
  relancés en parallèle : 0 échec (avant la correction de la course : 1 échec sur 150, deux
  fois). Restent hors périmètre (note36-app, autres agents) : `images/tests.rs` (refus en
  < 150 ms et < 200 ms), `onglets/tests.rs` (< 1 s). Commit « FR-103 : Tests dépendant du temps
  robustes sous charge ».
- 2026-12-19 Review : ACCEPTÉE — rejoué à 0dc9beb (worktree propre) : fmt et clippy -D warnings verts, note36-core 481 tests verts ; `magasin::` 15 fois de suite sous forte charge réelle (Gradle et compilations d'autres agents en parallèle) : 0 échec. Plus de borne courte sans marge mesurée dans le magasin et la surveillance (`PATIENCE_SOUS_CHARGE` 60 s pour les seuls résultats certains, borne basse ≥ 200 ms gardée, refus immédiat prouvé par `Occupe { attente: 0 }`, rafale comptée sur 8 fenêtres). Course de `attente_en_suspens_reprise_par_la_demande_suivante` bien corrigée : `take` et `reprendre` se font sous le même verrou `en_suspens` (temporaire vivant jusqu'à la fin de l'instruction), donc `attente_en_suspens() == false` garantit la reprise avant que le verrou soit rendu. Garanties réelles inchangées (latence ≤ 1 s et verrou rendu < 1 s, `tests/magasin_processus.rs`). Restent (hors périmètre, à reprendre dans une fiche) : `lignes/tests.rs` (pire de 20 insertions < 50 ms, note36-core), et sous charge ont échoué une fois chacun puis passé seuls : note36-ia `cinquante_ajouts_pendant_que_l_application_ecrit` (attente du verrou de 5 s par défaut, même motif que `huit_fils`) et `l_application_voit_la_note_en_moins_d_une_seconde`, note36-app `onglets::tests::echec_d_ecriture_garde_le_texte_et_reessaie` (`Occupe { attente: 50ms }`, 1 échec sur 3 seul sous charge).
