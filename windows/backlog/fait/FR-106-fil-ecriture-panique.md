# FR-106 — Fil d'écriture des notes rapides : panique rattrapée
- Priorité : P2 · Jalon : M2 · Crates : note36-app · Dépend de : FR-105
- Taille : XS

## Critères d'acceptation
- [x] `catch_unwind` autour de l'exécution d'une écriture : une panique libère la note « en vol »,
      signale l'échec (bandeau rouge, nouvel essai à 5 s) et le fil continue (test).
- [x] README : section « Limites connues » avec la fin de session Windows (D-033).

## Journal
- 2026-12-19 Décisionnaire : créée d'après la revue de FR-105.
- 2026-12-19 Dépile (application) : livrée, commit 07f3d62 — `onglets/ecrivain.rs` : chaque
  demande passe par `executer_sans_panique` (`catch_unwind`) ; la réponse d'échec est préparée
  avant l'exécution (`reponse_de_panique`) : note → `IssueNote::Panique` (note libérée,
  `echec` posé → nouvel essai 5 s après, bandeau rouge « erreur interne pendant l'écriture »,
  point maintenu, onglet en cours de fermeture gardé ouvert) ; onglets, zoom, création,
  suppression → `Err`. Le fil continue. Aussi appliqué au repli « fil non lancé ». Test
  `une_panique_libere_la_note_et_le_fil_continue` (demande de test `Paniquer`, puis écriture
  suivante réussie). README : section « Limites connues » (fin de session Windows, D-033).
  clippy `-D warnings` et tests de `note36-app` verts (copie isolée).
- 2026-12-19 Review : ACCEPTÉE — rejoué sur 0539e80 (worktree propre) : fmt et clippy -D warnings verts ; test `une_panique_libere_la_note_et_le_fil_continue` vert. `catch_unwind` sur chaque demande (fil et repli « fil non lancé »), réponse d'échec préparée avant l'exécution, `panic = "unwind"` en release (D-029), verrous internes tolérants à l'empoisonnement (`PoisonError::into_inner` partout dans magasin et trousseau), verrou de fichier rendu au déroulement ; README « Limites connues » conforme à D-033. Hors fiche : `cargo test --workspace` complet rouge par intermittence sous charge — `magasin::tests::surveillance_*` (note36-core) et `onglets::tests::echec_d_ecriture_garde_le_texte_et_reessaie` / `modifiee_ailleurs_sans_attente_relue_curseur_garde` (`SessionRapide::ouvrir` → `Occupe { attente: 50ms }`), verts seuls et à la plupart des passages : tests dépendant du temps, relevant de FR-103 (en cours), à signaler à son agent.
