# FR-014 — Journal des écritures de l'IA et annulation
- Priorité : P1
- Jalon : M1 · Crates : note36-core · Dépend de : FR-011, FR-013
- Taille : M

## Besoin
« Toute écriture est journalisée (`ia-journal.jsonl`) et annulable depuis l'application »
(cahier § 4). Le cœur fournit le journal et l'annulation ; l'écran vient en FR-047.

## Critères d'acceptation
- [x] `ia-journal.jsonl` : une ligne JSON par écriture `{id, horodatage, client, outil, cible,
      resume, avant, apres}` ; `avant`/`apres` = l'`Item` tel que stocké (ou `null` pour une
      création / une suppression, avec l'`idEntree` de corbeille) ; `resume` ≤ 200 caractères ;
      `client` = nom annoncé par le client MCP, nettoyé, ≤ 40 caractères.
- [x] Ajout d'une ligne complète sous verrou, `flush` ; une dernière ligne tronquée (plantage) est
      ignorée à la lecture (test).
- [x] `annuler(id_entree)` : si l'élément actuel est égal à `apres` (comparaison sans `openedAt`),
      restaure `avant` (création annulée → corbeille, suppression annulée → restauration) et
      journalise l'annulation ; sinon `ModifieDepuis` sans rien changer (tests des trois cas).
- [x] Note protégée : le journal ne contient jamais de clair — test : une écriture IA dans une note
      protégée ouverte, puis recherche du texte en clair dans le journal → absent ; `resume` ne
      reprend pas le contenu.
- [x] Rotation au-delà de 20 Mio : `ia-journal-<date>.jsonl`, 3 archives au plus.
- [x] `lister(limite, avant: Option<horodatage>)` antéchronologique.

## Notes techniques
- Le journal est local, jamais synchronisé ni exporté.

## Notes de livraison
- Module `note36-core::journal_ia` ; `annuler` est une méthode d'`Operations`.
- Le journal ne fait pas l'écriture : le connecteur (FR-022) appelle l'opération, relit l'élément
  et appelle `JournalIa::noter` avec l'avant et l'après stockés, et un résumé sans contenu.
- Champs en plus de la fiche : `idEntreeCorbeille` (suppression) et `annule` (id de la ligne
  annulée) ; une annulation s'annule comme une autre ligne, une ligne ne s'annule qu'une fois.
- Chaque ajout relit le fichier (au plus 20 Mio) pour `noter_ecriture` : la surveillance
  reconnaît alors l'écriture comme nôtre.
- Corbeille : `supprimer_si` (interne) vérifie l'égalité dans la même transaction que la
  suppression.

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-17 Dépile : livrée — module `journal_ia` (ajout sous verrou, ligne tronquée ignorée, rotation, lister, annuler en trois cas avec `ModifieDepuis`), 11 tests, commit 0f93b40.
- 2026-12-18 Review : ACCEPTÉE — journal en ajout synchronisé sous le verrou commun, dernière ligne
  tronquée tolérée, rotation 20 Mio / 3 archives, liste antichronologique, annulation des trois
  cas avec contrôle « modifié depuis » et « déjà annulée ». Remarque (D-028) : `annuler` remet
  l'état `avant` sans vérifier la cohérence des coffres ; à brancher sur `note36-core::coffres`
  dès son commit (un `avant` peut citer un coffre dont le verrou a changé). 696 tests verts.
- 2026-12-18 Dépile : D-028 branché (module `coffres`, 0bc6447) — `annuler` (cas modification) relève les verrous puis appelle `coffres::faire_respecter` sur l'état remis : chiffré si le coffre est ouvert, refusé sinon (`ErreurJournal::Coffre`, rien d'annulé ni journalisé) ; l'`apres` de la ligne d'annulation est l'état écrit. La restauration depuis la corbeille (cas suppression) n'est pas branchée : sa règle stricte (D-024) peut remettre à la racine une racine protégée, que `faire_respecter` refuserait — à trancher. Commit f22bdd8.
- 2026-12-18 Dépile : D-031 — `annuler` d'une suppression passe par `restaurer`, donc par la règle D-031 : coffre d'origine parti ou changé → `ErreurJournal::Corbeille(PorteurAbsent)`, rien d'annulé, l'entrée reste ; réussit une fois le coffre restauré (test). Point « à trancher » de la ligne précédente : tranché. Commit e3e3bf0.
