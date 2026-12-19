# FR-031 — Onglets ouverts restaurés au lancement
- Priorité : P1
- Jalon : M2 · Crates : note36-app · Dépend de : FR-010, FR-030
- Taille : S

## Besoin
« Les onglets ouverts reviennent au lancement » (cahier § 1.2).

## Critères d'acceptation
- [x] Ordre des onglets et onglet actif enregistrés dans `config.json` (`ongletsOuverts`,
      `ongletActif`) au plus une seconde après chaque changement.
- [x] Au lancement de `36note --rapide`, les onglets sont rouverts dans le même ordre, l'actif au
      premier plan ; les ids disparus sont ignorés sans erreur (test).
- [x] Tout premier lancement (dossier rapide sans aucune note) : une note vide est créée et ouverte ;
      aux lancements suivants, aucune note n'est créée automatiquement.
- [x] Position du curseur et défilement mémorisés par onglet pendant la session.
- [x] Deux fenêtres rapides ouvertes : la dernière qui écrit l'emporte (comportement documenté).

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-17 Dépile : livrée — `SessionRapide` : restauration (ordre, actif, ids disparus ignorés),
  note vide créée seulement au tout premier lancement, écriture de `ongletsOuverts` /
  `ongletActif` 300 ms après un changement et à la fermeture, une zone de rédaction par onglet
  sous un identifiant egui propre (curseur et défilement gardés). Deux fenêtres : la dernière qui
  écrit l'emporte (documenté dans ARCHITECTURE.md). 4 tests nouveaux (+ 3 de FR-030 adaptés au
  premier lancement). Deux lancements réels `--rapide` avec `NOTE36_DONNEES` temporaire : une
  seule note créée, son onglet rouvert.
- 2026-12-18 Review : ACCEPTÉE — `ongletsOuverts`/`ongletActif` écrits par `modifier_fichier` 300 ms
  après un changement (et à la fermeture), ids disparus ignorés, actif restauré, note vide créée
  seulement si le dossier rapide est vide ; curseur et défilement gardés par onglet (ids egui
  propres à la note). Tests dédiés verts (696 au total).
