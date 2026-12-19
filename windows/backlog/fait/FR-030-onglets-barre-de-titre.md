# FR-030 — Onglets des notes rapides dans la barre de titre
- Priorité : P1
- Jalon : M2 · Crates : note36-app · Dépend de : FR-019, FR-025, FR-028
- Taille : M

## Besoin
Onglets dans la barre de titre (on gagne une ligne), titre = première ligne, croix seulement sur
l'onglet actif, « + » crée une note (cahier § 1.2, DÉCIDÉ ; maquette).

## Critères d'acceptation
- [x] Onglets de 26 px de haut, 140 px de large (rétrécissent jusqu'à 80 px, puis défilement par
      flèches ‹ › et molette), coins supérieurs arrondis de 6 px, dans la zone centrale de la barre
      de 32 px.
- [x] Titre = première ligne de la note, coupée par « … » ; note sans première ligne → « Sans
      titre » en italique ; infobulle = titre complet.
- [x] Onglet actif : fond de l'éditeur, texte en gras (jeton `ongletActif`), croix ✕ ; les autres
      sans croix. Clic du milieu ferme un onglet.
- [x] Point de 6 px affiché quand la note a une écriture en attente ou en cours (état fourni par
      FR-039 ; ici une interface `etat_enregistrement(id)`).
- [x] « + » crée une note rapide vide dans le dossier rapide et l'ouvre au premier plan.
- [x] Fermer un onglet ne supprime jamais la note (test sur le magasin). Fermer le dernier onglet
      laisse une zone vide « Nouvelle note (Ctrl+N) » et la liste des notes rapides (proposition :
      ne pas créer de note vide automatiquement, sinon elles s'accumulent).
- [x] Bouton ▾ au bout des onglets : liste de toutes les notes rapides (titre, date), champ de
      recherche (FR-012 limité au dossier rapide), clic = ouvrir ou activer l'onglet.
- [x] Ctrl+Tab / Ctrl+Maj+Tab : onglet suivant / précédent ; glisser-déposer pour réordonner.
- [x] Une note supprimée ailleurs (IA, synchro, autre fenêtre) voit son onglet se fermer en ≤ 1 s ;
      une note renommée ailleurs voit son titre mis à jour.
- [x] Onglet d'une note protégée : 🔒 devant le titre.

## Notes techniques
- Maquette : interne, non publiée (écran « notes rapides »).

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-17 Dépile : livrée — module `note36-app::onglets` (`Onglets<T>`, `barre.rs`, `session.rs`),
  raccordé à `barre_titre::afficher` (zone centrale) et à la zone d'édition rapide. Mesures de la
  maquette en constantes ; gras de l'onglet actif simulé (police sans graisse) ; point
  d'écriture branché sur `session::etat_enregistrement`, toujours « enregistré » en attendant
  FR-039 (le contenu tapé n'est pas encore écrit). Suivi des changements faits ailleurs par la
  veille de `36note.json` (250 ms). Fermeture d'onglet → `Images::liberer` (D-025).
  14 tests (modèle, largeurs, libellés, session sur un vrai magasin : fermer ne supprime rien,
  note supprimée / réécrite ailleurs, liste et recherche). Lancements réels des deux modes avec
  `NOTE36_DONNEES` temporaire : code 0. Rendu à vérifier à l'œil (pas d'accès à l'écran).
- 2026-12-18 Review : ACCEPTÉE — critères couverts par `onglets/{mod,barre,session}.rs` et 13 tests
  (largeurs puis défilement, voisin à la fermeture, fermer ne supprime jamais, note supprimée ou
  renommée ailleurs via `rafraichir` sur l'événement de surveillance, liste et recherche limitées
  au dossier rapide, 🔒). Le texte tapé n'est pas encore enregistré (FR-039) : hors fiche.
  Remarque : la correction de FR-028 selon D-001 (titre = `Item.title`, hors des blocs) devra
  aussi toucher `Contenu::depuis` et `Contenu::titre`, qui lisent la première ligne des blocs.
