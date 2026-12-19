# FR-116 — Durcissement du journal IA et de l'annulation (D-043)
- Priorité : P2 · Jalon : M2 · Crates : note36-core, note36-ia · Dépend de : FR-113
- Taille : S

## Critères d'acceptation
- [x] `en_cours` de la suite de transaction remis à zéro au début de chaque transaction (test :
      panique rattrapée dans l'opération → pas de ligne fantôme, transaction suivante journalisée).
- [x] Annuler une ligne du journal IA refuse si l'état actuel n'est pas l'« après » enregistré
      (test : ligne fantôme d'une suppression → aucune restauration en double).
- [x] `Operations::annuler` en une seule transaction.
- [x] `note_rapide_creer` : message exact quand le dossier rapide a été créé mais pas la note.

## Réalisation
- `magasin/base.rs` : `SuiteTransaction::debut` (défaut vide) appelée par `Magasin::modifier`
  au début de chaque transaction ; `terminer` passe par une garde `FinSuite` (`Drop`) : une
  panique dans la modification, rattrapée plus haut, termine quand même la suite (ligne écrite
  en avance retirée). `SuiteJournal::debut` remet `en_cours` à `None`.
- `journal_ia.rs` : `Operations::annuler` vérifie la ligne puis remet l'état **dans la
  transaction qui écrit la ligne d'annulation** (`noter_pendant_avec`, `annule` posé par la
  suite) : modification par `modifier` (égalité à `apres` vérifiée sous verrou), création par
  `supprimer_si`, suppression par `corbeille::restaurer_si(id_entree, élément absent)`. Journal
  impossible → rien remis ; élément d'une suppression toujours présent (ligne fantôme) →
  `ModifieDepuis`, rien restauré, entrée de corbeille intacte.
- `corbeille.rs` : `restaurer` délègue à `restaurer_si` (condition évaluée sous le verrou ;
  la suite est appelée en avance, avant `corbeille.json`).
- `note36-ia` : `ecrire_journalise_detaille` rend aussi les lignes écrites quand l'opération
  échoue ; `note_rapide_creer` dont le dossier a été créé (et journalisé) mais pas la note
  répond « Le dossier des notes rapides « … » a été créé (modification journalisée), mais pas
  la note : <cause>. Réessayez dans un instant : le dossier sera réutilisé. » — cause : données
  occupées, « son écriture a échoué » (détail sur la sortie d'erreur seulement) ou le refus.
- Tests : `journal_ia/tests.rs` (panique rattrapée, `debut` sans fin, ligne fantôme de
  suppression, annulation journalisée dans la même transaction, journal en lecture seule →
  rien remis pour les trois cas puis annulables), `outils_rapides/tests.rs` (dossier créé mais
  note trop grande → message exact, causes). Les quatre tests cœur échouent sans le correctif.
- Docs : ARCHITECTURE (journal IA, note36-ia), CONNECTEURS-IA (note rapide à moitié faite).

## Journal
- 2026-12-19 Décisionnaire : créée d'après la revue de FR-113 (D-043).
- 2026-12-19 Dépile : prise en charge.
- 2026-12-19 Dépile : livrée ; fmt, clippy -D warnings et cargo test --workspace verts ; en revue.
- 2026-12-19 Review : ACCEPTÉE — rejoué dans un worktree sur 6cc054a (contient 51085bb) : fmt,
  clippy -D warnings, test --workspace verts ; 7 tests annoncés verts. Garde `FinSuite` déclarée
  après la garde du verrou (lâchée avant lui) : une erreur ou une panique, même rattrapée par
  l'appelant, termine la suite en échec sous le verrou ; `debut` remet `en_cours` à zéro sans
  rien tronquer. Mutations rejouées : `Drop` de la garde vidé et `debut` sans effet → 3 tests
  rouges (dont `panique_rattrapee_dans_l_operation_pas_de_ligne_fantome`). Annulation en une
  transaction (ligne écrite en avance avant `corbeille.json` dans `restaurer_si`) ; une ligne
  fantôme de suppression est refusée (`ModifieDepuis`) quand l'élément est présent, rien n'est
  restauré en double (test). `note_rapide_creer` : message exact quand seul le dossier a été
  créé (rendu en refus explicite, plus en -32001 : choix cohérent, le dossier sera réutilisé).
