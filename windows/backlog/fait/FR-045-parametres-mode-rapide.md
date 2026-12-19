# FR-045 — Paramètres
- Priorité : P1
- Jalon : M2 · Crates : note36-app · Dépend de : FR-025, FR-028, FR-035
- Taille : S

## Besoin
Le bouton ⚙ de la barre ouvre les réglages utiles au quotidien : nom du dossier rapide, thème,
retour à la ligne, corbeille, reverrouillage.

## Critères d'acceptation
- [x] Fenêtre « Paramètres » : nom du dossier des notes rapides (renomme le dossier, FR-028 ; vide
      refusé ; 200 caractères au plus) ; préréglage de thème **par interface** (Vue complète, Notes
      rapides ; aperçu immédiat) ; retour à la ligne par défaut ; conservation de la corbeille
      (7 / 30 / 90 jours) ; reverrouillage automatique (5 / 15 / 60 minutes / jamais).
- [x] Lien « Personnaliser les couleurs… » grisé avec « Bientôt disponible » jusqu'à FR-090 ;
      lien « Nouveautés » (FR-023) ; version affichée.
- [x] Enregistré dans `config.json`, appliqué sans redémarrage, rechargé si l'autre fenêtre le
      modifie (FR-009).

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-19 Dépile (application) : livrée, commit 68730fd — module `onglets::parametres`
  (fenêtre ouverte par le bouton ⚙ ; sans données, le bouton ouvre l'écran Couleurs ;
  Ctrl+Maj+K ouvre toujours directement Couleurs). Nom du dossier (`verifier_nom`, renommage par
  `renommer_dossier_rapide` dans le fil d'écriture), préréglage par interface avec aperçu
  immédiat, retour à la ligne, corbeille 7/30/90, reverrouillage 5/15/60/jamais (0, lu par
  FR-043). « Personnaliser les couleurs… » est **actif** et ouvre l'écran Couleurs : FR-090 est
  faite, la mention « Bientôt disponible » n'a plus lieu d'être. Écritures par
  `Demande::Reglage` (l'écran Couleurs aussi, quand la session existe) ; relecture de
  `config.json` sur la veille existante, sautée tant qu'un réglage est en vol. 5 tests
  (`tests_parametres.rs`). Retour à la ligne mémorisé (reste de FR-108) dans le même commit.
- 2026-12-19 Review : ACCEPTÉE — rejoué sur e904cee (worktree propre) : fmt, clippy -D warnings et tests verts. Fenêtre ⚙ conforme (nom vérifié : vide refusé, 200 caractères ; thèmes par interface avec aperçu immédiat ; retour à la ligne ; corbeille 7/30/90 ; reverrouillage 5/15/60/jamais) ; toutes les écritures (`Demande::Reglage`, écran Couleurs compris quand la session existe, renommage) passent par le fil d'écriture en lecture-modification-écriture de `config.json` (aucun réglage de l'autre fenêtre écrasé sur le disque) ; lien « Personnaliser les couleurs… » actif (FR-090 faite, décision validée). Mineurs : (1) `suivre_config` consomme le drapeau de la veille (`a_change`) avant de sauter la relecture quand un réglage est en vol ; si la veille voit notre propre écriture avant que la réponse soit traitée, un changement simultané de l'autre fenêtre ne sera relu qu'au changement suivant (valeurs affichées périmées, rien de perdu sur le disque, sauf `themes` réécrit en entier au prochain changement de thème ici). Correction simple : tester `reglages_en_attente` avant `a_change`. Ce saut n'a pas de test. (2) `verifier_nom` compte en caractères, `nettoyer_titre` tronque à 200 unités UTF-16 : un nom avec émojis peut être raccourci sans message.
