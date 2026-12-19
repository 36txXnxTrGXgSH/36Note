# FR-113 — Connecteur IA : écriture et journal atomiques, « occupé » distinct
- Priorité : P1 · Jalon : M2 · Crates : note36-ia, note36-core · Dépend de : FR-021, FR-047
- Taille : S

## Besoin (constaté sous charge par FR-110)
`outils_ecriture` écrit puis journalise en deux transactions : sous charge, « écriture … faite
mais non journalisée » → modification faite mais impossible à annuler, et le client reçoit -32603.

## Critères d'acceptation
- [x] Écriture + ligne de journal IA dans une seule transaction (D-041), pour tous les outils
      d'écriture et d'organisation ; si le journal ne peut pas s'écrire, rien n'est écrit.
- [x] Magasin occupé → erreur dédiée (code et message « occupé, réessayez dans un instant »),
      jamais -32603 ; documentée dans CONNECTEURS-IA.md.
- [x] Délai d'attente du verrou réglable (option/variable) pour rendre `cinquante_ajouts` sûr ;
      test sous charge (50 tours parallèles avec builds : 0 échec).

## Journal
- 2026-12-19 Décisionnaire : créée d'après le rapport de FR-110.
- 2026-12-19 Décisionnaire (revue 7) : étendre à la cible téléphone (FR-088) — écriture faite sur le téléphone puis journal local impossible → **succès** avec avertissement « écrit, non journalisé » (jamais -32603 après une écriture faite, pour éviter les doublons au nouvel essai) ; `notes_rapides_lister` en une seule lecture de l'arbre.
- 2026-12-19 Dépile : livrée — `JournalIa::noter_pendant` (note36-core) : la ligne s'écrit sous
  le verrou, dans la transaction de `Magasin::modifier`, juste avant `36note.json` (« suite de
  transaction » par fil, `magasin::SuiteTransaction` ; la corbeille l'appelle avant
  `corbeille.json` et les avis de suppression) ; ligne impossible → rien d'écrit ; `36note.json`
  impossible ensuite → ligne retirée. `outils_ecriture::ecrire_journalise` pour les 12 outils
  d'écriture et d'organisation (avant/après pris dans la transaction ; le dossier rapide créé
  avant une note rapide a sa propre ligne). Occupé → `ErreurOutil::Occupe` → JSON-RPC -32001
  « … rien n'a été écrit, réessayez dans un instant ». `--attente-verrou <s>` (1–600) /
  `NOTE36_ATTENTE_VERROU`. Revue 7 : cible téléphone, journal impossible après l'écriture →
  succès + `avertissement` ; `notes_rapides_lister` lit l'arbre une fois (`note_dans`).
  CONNECTEURS-IA.md et ARCHITECTURE.md à jour. Tests : core `ecriture_et_ligne_dans_la_meme_
  transaction`, `journal_impossible_rien_n_est_ecrit`, `ligne_retiree_si_les_notes_ne_s_ecrivent_
  pas` ; IA `journal_impossible_aucun_outil_n_ecrit` (13 outils, -32603, fichier intact),
  `magasin_occupe_erreur_dediee_rien_d_ecrit`, `attente_du_verrou_reglable`, téléphone
  `ecrit_sur_le_telephone_journal_impossible_succes_averti`,
  `notes_rapides_lister_une_seule_lecture_de_l_arbre` ; `cinquante_ajouts` avec attente 60 s et
  contrôle de chaque ligne. Charge : 50 tours (5 files parallèles × 10) pendant un
  `cargo build --workspace --all-targets` : 50/50 verts (35 à 49 s par tour). fmt, clippy
  -D warnings, test --workspace verts sur 55190f3. Écart : `Operations::annuler` (côté
  application) garde ses deux temps (hors périmètre des outils de l'IA).
- 2026-12-19 Review : ACCEPTÉE — rejoué dans un worktree sur 406ea65 : fmt, clippy -D warnings,
  test --workspace verts (core 515, IA 372…). Suite de transaction relue : `thread_local` par
  magasin (adresse de l'`Arc` partagé du contexte), retirée par garde `Drop` même sur panique,
  `terminer` appelé sur tous les chemins d'erreur de `modifier` (modification, encodage, ligne,
  `36note.json`), aucun `unsafe` ; renommage final dernier pas d'`ecrire_atomique_avec_secours`
  (pas d'erreur après écriture faite). 13 outils couverts, `modifier_cellule` par le même
  `outils_tableaux::ecrire` que `inserer_tableau`. Tests de revue ajoutés (core) :
  `suite_retiree_apres_succes_erreur_et_panique` (aucune ligne pour une écriture hors connecteur
  après succès, erreur ou panique) et `corbeille_impossible_ligne_retiree_puis_transaction_
  suivante_journalisee` (ligne écrite en avance retirée, transaction suivante journalisée).
  Mineurs (non bloquants) : (1) panique **rattrapée à l'intérieur** de l'opération après la
  ligne écrite en avance : `en_cours` reste posé, la ligne fantôme reste et la transaction
  suivante du même appel n'est pas journalisée (prouvé par un essai de revue) ; aucun chemin ne
  rattrape de panique dans un outil aujourd'hui (le serveur MCP ne le fait pas) — à durcir si
  cela change (remettre `en_cours` à zéro au début de chaque transaction, sans tronquer).
  (2) `note_rapide_creer` : dossier rapide créé puis « occupé » ou journal impossible sur la
  note → le message « rien n'a été écrit » est inexact pour le dossier (journalisé, réutilisé au
  nouvel essai). (3) Panique du processus entre la ligne et `36note.json` : ligne fantôme
  (annuler répond « modifié depuis » ; pour une suppression dont l'entrée de corbeille est déjà
  écrite, l'annuler restaurerait une copie).
