# FR-095 — Suites de la revue : bascule, écriture d'interface, dossier de données unique
- Priorité : P1 · Jalon : M2 · Crates : note36-app · Dépend de : FR-010, FR-019
- Taille : S

## Besoin
Corriger les points mineurs relevés par la revue de FR-018 (voir D-017).

## Critères d'acceptation
- [x] Basculer de mode redimensionne et replace la fenêtre selon la géométrie mémorisée du mode
      d'arrivée (la vue rapide reste compacte, la vue complète reste grande) ; test sur l'état.
- [x] L'écriture du fichier d'interface de l'autre mode utilise un nom temporaire unique
      (identifiant de processus + aléa) ; deux écritures simultanées ne font plus échouer le
      renommage (test).
- [x] `chemins.rs` appelle l'emplacement du magasin de `note36-core` ; `NOTE36_DOSSIER` est
      supprimée au profit de `NOTE36_DONNEES` (code, tests, docs).
- [x] (Ajout du décisionnaire, revue de FR-019) La bande de redimensionnement du haut (5 points)
      ne recouvre pas les boutons de fenêtre : un appui tout en haut de Fermer ferme, il ne
      redimensionne pas (test).

## Réalisation
- Au lancement, la géométrie de l'autre mode est relue dans son fichier d'interface
  (`GeometriesParMode::fixer_relue` : connue et marquée comme déjà écrite). `Etat::basculer`
  rend la géométrie du mode d'arrivée (à défaut, sa taille initiale, position inchangée) ;
  `geometrie::commandes_vers` la traduit en `InnerSize` + `OuterPosition` (pixels physiques →
  points) et `Maximized` (une cible agrandie reçoit d'abord sa taille normale, pour que
  « Restaurer » retrouve la taille de ce mode). Pendant la bascule, `Etat::noter` ne note rien
  jusqu'à ce que la fenêtre ait la taille demandée (à un point près) ou 1 s au plus
  (`DELAI_BASCULE`, si Windows refuse la taille) : la taille de l'ancienne vue n'écrase plus
  celle de la nouvelle.
- Écriture du fichier de l'autre mode : `note36_core::magasin::ecrire_atomique` (temporaire
  `<nom>-<uuid>.tmp` dans le même dossier, `sync_all`, renommage avec 5 reprises). Un UUID v4
  (122 bits d'aléa) remplace « identifiant de processus + aléa » : unicité au moins aussi forte,
  et un seul code d'écriture atomique dans le projet.
- `chemins.rs` appelle `Emplacement::par_defaut()` ; `Lancement` porte un
  `Option<Emplacement>` ; `NOTE36_DOSSIER` disparaît du code et de `docs/ARCHITECTURE.md`
  (les fiches déjà faites gardent leur historique).
- Bande de redimensionnement : `bordures::direction` reçoit la zone des trois boutons
  (`barre_titre::zone_boutons`, 3 × 40 × 32 ou 3 × 46 × 40 en haut à droite) ; dedans, plus de
  bande, sauf le coin extrême de 5 × 5 points (poignée Nord-Est conservée). L'application la
  fixe avant chaque filtrage (`raw_input_hook`).
- Tests (47 dans `note36-app`, 11 nouveaux) : bascule qui prend la géométrie relue puis rend sa grande
  taille à la vue complète, rien de noté pendant la bascule, taille initiale sans mémoire,
  reprise après le délai ; commandes vers une fenêtre normale (échelle 150 %) et agrandie ;
  `atteinte` ; 8 fils × 10 écritures simultanées du même fichier sans échec ni temporaire
  restant ; une seule variable d'environnement ; bande effacée sur les boutons (haut de
  Fermer / Agrandir / Réduire, bord droit le long de Fermer, coin extrême gardé) ; appui
  simulé tout en haut de Fermer, filtré comme par `raw_input_hook`, qui donne `Action::Fermer`
  dans les deux modes.

## À vérifier à la main (Review)
- Bascule réelle à l'écran (non vérifiée par l'agent, faute de pouvoir cliquer dans la fenêtre
  sans déranger le poste) : la fenêtre doit passer de 1200 × 760 à 760 × 520 et revenir.

## Journal
- 2026-12-13 Décisionnaire : créée d'après la revue de FR-018 (D-017).
- 2026-12-13 Dépile : livrée — bascule vers la géométrie mémorisée du mode d'arrivée (sans noter
  la taille de l'ancienne vue pendant la bascule), écriture atomique du magasin pour le fichier
  de l'autre mode, `chemins.rs` sur `Emplacement::par_defaut()` (`NOTE36_DONNEES` seule), bande
  de redimensionnement effacée sur les boutons de fenêtre ; 47 tests dans `note36-app`.
- 2026-12-14 Review : ACCEPTÉE — rejoué sur 0f21dbd (clippy -D warnings et cargo test --workspace verts). Bascule vers la géométrie du mode d'arrivée (rien noté pendant la bascule, délai d'1 s), écriture atomique du magasin pour le fichier de l'autre mode (8 fils × 10 écritures), `NOTE36_DONNEES` seule, bande de redimensionnement effacée sur les boutons : tous testés. **Vérification à l'écran non faite** : l'accès à l'écran n'a pas été accordé pendant la revue (demande restée sans réponse) ; mesure de départ seulement : `36note --rapide` s'ouvre en 760 × 520. À refaire à la main : bascule 1200 × 760 ↔ 760 × 520.
