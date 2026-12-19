# FR-056 — Vue complète : trier, épingler, colorer, notes temporaires, recherche globale
- Priorité : P2
- Jalon : M3 · Crates : note36-app · Dépend de : FR-013, FR-055
- Taille : M

## Besoin
Les fonctions communes du § 1.4 dans la vue complète : 29 couleurs, épingler, trier, rechercher,
notes temporaires.

## Critères d'acceptation
- [x] Tri des pages : manuel (`position`), alphabétique (collation française), récent
      (`derniere_activite`) ; épinglées en tête dans chaque tri ; choix mémorisé par section.
- [x] Épingler / désépingler ; sélecteur des 29 couleurs (mêmes index qu'Android, pastille bordée
      pour le blanc) pour portefeuilles, sections et pages.
- [x] Note temporaire (même fenêtre que FR-044) ; icône ⏳ dans la liste.
- [→] Titre de la page modifiable en tête de page (28 px) : transféré à FR-118 (D-046).
- [x] Recherche globale (Ctrl+Maj+F) sur toutes les notes (FR-012), clic = ouvrir la page.

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-19 Décisionnaire (revue 7) : ajouter — déplacement d'une page et de ses sous-pages en une seule transaction ; nouvel essai réel d'écriture de config.json après échec (ou corriger le commentaire).
- 2026-12-19 Dépile (vue complète) : prise en charge (déplacement en une transaction et nouvel essai de config.json déjà livrés avec D-042, commit 5843f02).
- 2026-12-19 Dépile (vue complète) : livré en revue, **sauf le titre modifiable** (critère 4, voir l'écart).
  - Tri par section : Manuel / Alphabétique / Récent dans « Tri : … » en tête de la colonne des pages ; épinglées en tête dans chaque tri, à chaque niveau (sous-pages, groupes) ; retenu dans `config.json` (`vueComplete.tris`, clé de la section ; manuel non écrit ; nom inconnu gardé, D-040 ; `TriPages` dans `note36-core::donnees_pc`). Le glisser pour réordonner ne vaut qu'en tri manuel.
  - Menu d'une page : Épingler / Désépingler, Couleur (grille des 29, mêmes index qu'Android, blanc bordé ; déjà présente pour portefeuilles et sections), Note temporaire… (fenêtre de FR-044) ; 📌, ⏳ (infobulle « Expire le … ») et barre de couleur dans la colonne. Écritures par le fil de la vue (`OperationVue::Epingler`, `Expiration`).
  - Recherche globale : Ctrl+Maj+F (pris avant l'éditeur) et ☰ > Fichier > « Rechercher partout… » ; toutes les notes, rien de ce qui est sous un coffre fermé ; un clic ouvre la page dans son portefeuille et sa section.
  - Revue 7 : déplacement d'une page et de ses sous-pages en une transaction et nouvel essai réel de `config.json` livrés avec D-042 (5843f02).
  - Exigence « rendu des seules zones visibles » : la colonne des pages ne dessine que ses lignes visibles (`show_viewport`).
  - Écart, critère 4 (titre modifiable en tête de page, 28 px) : non fait. Le titre est peint par `redaction::vue_page::peindre_en_tete`, code de l'agent rédaction ; il faudrait une API de `EditeurPage` (en-tête éditable qui rend le nouveau titre) que la vue enverrait par `OperationVue::Renommer`. En attendant, le renommage passe par la colonne (double-clic, menu) et l'en-tête suit (`definir_titre`). À décider : nouvelle fiche pour l'agent rédaction, ou autorisation de toucher `vue_page`.
  - Tests (`vue_complete::tests_organisation`) : `tri_des_pages_epinglees_en_tete`, `epingler_colorer_temporaire` (📌 et ⏳ réellement dessinés, glyphes présents), `recherche_globale_ouvre_la_page` (Ctrl+Maj+F simulé, coffre fermé exclu), `colonne_des_pages_dessine_le_visible` (300 pages, moins de 30 lignes dessinées) ; `donnees_pc::tests::tri_des_pages_par_section`.
- 2026-12-19 Review : ACCEPTÉE (rejoué à a947b7e, tout vert) — tri manuel / alphabétique / récent, épinglées en tête à chaque niveau, retenu par section (`vueComplete.tris`, nom inconnu gardé) ; épingler, 29 couleurs (blanc bordé), note temporaire (fenêtre de FR-044, ⏳ dessiné) écrits par le fil de la vue ; recherche globale Ctrl+Maj+F sans rien sous un coffre fermé ; page et ses deux niveaux de sous-pages déplacés en une transaction (`deplacer_ensemble`, `NIVEAUX_MAX` = 3) ; nouvel essai réel de `config.json` (test `memoire_reessayee_apres_un_echec`). Critère 4 (titre modifiable) transféré à FR-118 par D-046, pas un motif de refus. Remarques mineures : `CreerPage` d'une sous-page et `Positions` font plusieurs transactions (une panne au milieu laisse une page au premier niveau ou un ordre partiel, rien de perdu).
- 2026-12-19 Dépile (FR-118) : le titre modifiable en tête de page (critère 4 transféré) est fait dans FR-118.
