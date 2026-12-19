# FR-041 — Annuler / rétablir
- Priorité : P1
- Jalon : M2 · Crates : note36-core, note36-app · Dépend de : FR-029, FR-032
- Taille : M

## Besoin
Annuler et rétablir (cahier § 1.4), mises en forme comprises, avec des étapes naturelles.

## Critères d'acceptation
- [x] `Historique` dans le cœur (réutilisé par la vue complète) : instantanés de blocs + curseur ;
      frappes regroupées tant que l'intervalle reste sous 1,2 s, dans la limite de 6 s par groupe,
      et tant qu'on reste dans le même bloc (valeurs d'`EditorHistory.kt`) ; mise en forme, collage,
      insertion de tableau = une étape chacune ; 120 états au plus.
- [x] Ctrl+Z / Ctrl+Y (et Ctrl+Maj+Z) ; le curseur revient à la position de l'étape.
- [x] Historique propre à chaque onglet, gardé pendant la session si l'onglet est fermé puis rouvert,
      remis à zéro (avec mention dans la barre d'état) quand la note est rechargée suite à un
      changement externe.
- [x] Tests unitaires du regroupement (horloge simulée) et d'un aller-retour annuler/rétablir avec
      portions.

## Notes techniques
- Référence : `ui/editor/EditorHistory.kt`.

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-18 Dépile : prise en charge.
- 2026-12-18 Dépile : livrée, en revue (commit ee31234).
  - `note36-core::historique` : `Historique` / `Instantane` (blocs + curseur), valeurs
    d'`EditorHistory.kt` (1,2 s, 6 s, 120 états, même bloc), horloge passée par l'appelant.
  - `Edition` : une action relevée par événement ; frappes (texte, IME, Entrée, Tab,
    effacements) regroupables, collage / coupe / mise en forme / lien / titre / puces = une étape
    chacune (l'insertion de tableau suivra la même règle dans FR-036). Ctrl+Z, Ctrl+Y,
    Ctrl+Maj+Z ; le curseur revient à la position notée avant l'étape annulée.
  - Par onglet (l'historique vit dans la zone de l'onglet) ; onglet fermé : rangé dans le
    contexte egui sous l'id de la note (`Drop` de `Redaction`), repris à la réouverture pendant
    la session si le texte est le même. Note rechargée après un changement externe
    (`Contenu::recharger`) : historique remis à zéro, `Edition::historique_efface` levé — la
    **mention dans la barre d'état** sera affichée par FR-040 (barre d'état encore vide).
  - Menu Modifier (FR-035, agent application) : `barre::demander_action(ctx,
    Action::Annuler | Action::Retablir)` et `EtatBarre::annuler / retablir` (griser).
  - Tests : regroupement en horloge simulée (frappes rapprochées, pause > 1,2 s, groupe de 6 s,
    autre bloc, étape seule, blocs inchangés, suite effacée après annulation, 120 états), et dans
    la zone : frappes annulées puis rétablies (Ctrl+Y, Ctrl+Maj+Z), curseur restauré, gras puis
    collage annulés et rétablis avec portions identiques, rechargement externe, onglet fermé puis
    rouvert (même texte : repris ; texte changé : neuf), annuler / rétablir par la barre.
- 2026-12-19 Review : ACCEPTÉE — rejoué sur 8c2d445 (worktree propre) : fmt, clippy et tests verts. `Historique` du cœur fidèle à `EditorHistory.kt` (1,2 s, 6 s, même bloc, 120 états, blocs identiques sans étape), annulation qui ne remonte jamais avant un rechargement externe (pas d'écrasement d'un changement venu d'ailleurs), historique gardé à la fermeture d'onglet si le texte est le même. **Réserve** : la « mention dans la barre d'état » du rechargement n'existe pas encore (`Edition::historique_efface` est levé mais lu par personne) ; elle est transférée à FR-040 (en cours), dont la fiche ne la mentionne pas : le décisionnaire doit l'y ajouter. Mineur : `historique_efface` n'est jamais rabaissé (à faire par FR-040 quand la mention est montrée).
