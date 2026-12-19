# FR-054 — Vue complète : bandeau des onglets de sections
- Priorité : P2
- Jalon : M3 · Crates : note36-app · Dépend de : FR-053
- Taille : M

## Besoin
Bandeau d'onglets de sections en couleur au-dessus de la page (cahier § 1.1).

## Critères d'acceptation
- [x] Un onglet par section du portefeuille, bordure haute de 3 px de la couleur de la section
      (`colorIndex`), onglet actif sur fond de l'éditeur et en gras ; passage à la ligne quand ils
      ne tiennent pas (maquette).
- [x] « + » crée une section ; double-clic renomme ; menu contextuel : renommer, couleur, protéger,
      supprimer (corbeille).
- [x] Glisser-déposer pour réordonner (ordre écrit dans `meta-pc.json`, FR-052).
- [x] Groupes de sections (FR-052) : onglet « ▸ nom » ouvrant la liste de ses sections.
- [x] Section et page ouvertes mémorisées par portefeuille (`config.json`).

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-19 Dépile : livrée avec FR-053 (`vue_complete/sections.rs`) — onglets en
  `horizontal_wrapped` (passage à la ligne), bordure haute de 3 points `palette(colorIndex)`,
  actif en gras sur `fondEdition`, autres sur `fondColonne` ; « + » (grisé pour « Non
  classées », qui n'a pas de dossier) crée « Nouvelle section » d'une couleur non neutre et
  ouvre le renommage ; double-clic → Renommer ; menu contextuel commun avec les portefeuilles.
  Deux écarts assumés, à trancher si besoin : (1) l'ordre glissé est écrit dans `Item.position`
  (positions 0, 1, 2…), pas dans `meta-pc.json` : D-009 et `arborescence` (FR-052) classent par
  `position` (partagée avec le tri manuel d'Android), `ordreSections` n'est lu par personne ;
  (2) « groupes de sections » : D-009 n'en connaît pas — un dossier rangé dans une section est
  un **groupe de pages**, affiché « ▸ nom » repliable dans la colonne des pages (FR-055). Une
  page glissée sur un onglet y est déplacée. Section et page ouvertes retenues par portefeuille
  dans `config.json` (`vueComplete.sections`, `vueComplete.pages`).
- 2026-12-19 Review : ACCEPTÉE (commit 4f63f45, rejoué au commit d482fbe, tout vert) — onglets en `horizontal_wrapped`, bordure haute de 3 points, actif en gras sur `fondEdition`, « + » et double-clic → renommer, menu contextuel commun ; ordre glissé écrit dans `Item.position` et « groupes de sections » rendus en groupes de pages : écarts acceptés par D-041. Section et page ouvertes retenues par portefeuille (test `choix_par_defaut_puis_memorise`). Remarque : dans un portefeuille protégé fermé, les noms de ses sections restent affichés (Android masque tout le contenu d'un coffre fermé) ; leurs pages, elles, sont masquées (« Section protégée »).
