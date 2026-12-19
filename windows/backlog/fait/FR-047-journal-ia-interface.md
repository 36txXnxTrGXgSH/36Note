# FR-047 — Modifications par l'IA : consulter et annuler
- Priorité : P1
- Jalon : M2 · Crates : note36-app · Dépend de : FR-014, FR-035, FR-039
- Taille : S

## Besoin
« Toute écriture est journalisée et annulable depuis l'application » (cahier § 4).

## Critères d'acceptation
- [x] Fenêtre « Modifications par l'IA » (Affichage) : liste antéchronologique (date, client,
      outil, élément, résumé), filtre « cette note seulement ».
- [x] « Annuler » par entrée (FR-014) ; si l'élément a changé depuis : « Cette note a été modifiée
      depuis : annulation impossible sans perdre ces changements » et rien n'est fait.
- [x] Sélection multiple et « Annuler la sélection » (de la plus récente à la plus ancienne ;
      s'arrête à la première impossible et le dit).
- [x] Note ouverte modifiée par l'IA : mention « modifiée par l'IA il y a 2 min » dans la barre
      d'état, cliquable vers l'entrée du journal.
- [x] Rafraîchie en direct (FR-009).

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-19 Dépile (application) : livrée — fenêtre `onglets::modifications_ia` (Affichage >
  Modifications par l'IA…) : liste antéchronologique, filtre « cette note seulement », détail ;
  l'interface ne reçoit que des `ResumeLigne` (élément protégé = titre seul, aucun extrait) ;
  journal lu sur un fil à part (`lire_journal`, sans verrou, 500 lignes les plus récentes) et
  relu à chaque changement (veille de `ia-journal.jsonl` pendant toute la session) ;
  `Demande::AnnulerIa` sur le fil d'écriture, par ligne ou pour la sélection (plus récente
  d'abord, arrêt à la première impossible, raison affichée : texte exact de la fiche pour
  `ModifieDepuis`, « déjà annulée », coffre fermé, D-031) ; mention « modifiée par l'IA il y a
  2 min » dans la barre d'état (dernière ligne de la note = écriture d'une IA non annulée, rien
  écrit depuis), cliquable vers la ligne (filtre posé). 8 tests (`tests_modifications_ia.rs`),
  commit 090f31e. Note : un élément créé par l'IA dans un coffre fermé s'annule quand même
  (rangé tel quel dans la corbeille, comportement de `Operations::annuler`). HEAD 79db215 ne
  compilait pas seul (`redaction/barre.rs` cite `synchro::indicateur`, pas encore commité) :
  vérifié avec un bouchon local de ce module, non commité.
- 2026-12-19 Review : ACCEPTÉE — rejoué sur 3716299 : fmt, clippy et tests verts. L'interface ne reçoit que des `ResumeLigne` : élément protégé (ou chiffré) avant ou après = titre seul, aucun extrait, même la version en clair d'avant (test) ; journal lu sur un fil à part, annulations par le fil d'écriture, de la plus récente à la plus ancienne, arrêt à la première impossible avec le texte exact de la fiche (test) ; note ouverte avec texte en attente non écrasée (fusion à la prochaine écriture) ; mention « modifiée par l'IA il y a… » cliquable ; relecture en direct. Mineur : Échap ferme la fenêtre même si le focus est ailleurs.
