# FR-149 — Déplacer un dossier d'un niveau à l'autre (vue complète)
- Priorité : P1 · Jalon : 0.1.7 · Crates : note36-app · Taille : S

## Besoin (utilisateur, 2026-12-22)
« Dans la vue complète, pouvoir déplacer un dossier dans un autre dossier (il devient une section
de ce dossier), et l'inverse : une section devient un dossier, ou passe dans un autre dossier. »
Question : « Seulement 3 niveaux sur PC ? Android en a beaucoup plus. »

## Réponse sur les niveaux
Le modèle (D-009) n'a pas de limite : portefeuille → section → pages, puis chaque dossier rangé
dans une section s'affiche comme un **groupe de pages** repliable dans la colonne des pages, lui-
même pouvant contenir des groupes, sans limite de profondeur (même arbre qu'Android). Ce qui
manquait : un moyen, sur PC, de faire descendre ou remonter un dossier de niveau.

## Critères d'acceptation
- [x] Clic droit sur un portefeuille, une section ou un groupe de pages : « Déplacer vers » ›
      « Portefeuille (colonne de gauche) » (racine), ou un portefeuille › « Section de … », ou une
      de ses sections (le dossier y devient un groupe de pages).
- [x] Ni le dossier lui-même ni ce qu'il contient ne sont proposés ; la place actuelle est grisée.
- [x] Tout le contenu suit ; protections et chiffrement suivent (règles de `Operations::deplacer`,
      refus si un coffre d'origine ou d'arrivée est fermé).
- [x] « Nouveau groupe de pages » dans le clic droit d'une section ou d'un groupe : un dossier
      créé dedans, proposé au renommage (refusé si le dossier est verrouillé).
- [x] Les groupes de pages ont maintenant un menu clic droit (renommer, couleur, déplacer,
      protéger, supprimer).

## Journal
- 2026-12-22 Fait directement par le décisionnaire (pas d'agent). `portefeuilles::menu_deplacer_dossier`,
  `destinations_de_dossier`, menu des groupes dans `pages::ligne_de_groupe`. Test :
  `deplacer_des_dossiers_entre_niveaux`.
- 2026-12-22 « Nouveau groupe de pages » ajouté (`Action::NouveauGroupe`, `OperationVue::CreerGroupe`,
  `IssueVue::GroupeCree`). Test : `nouveau_groupe_de_pages_dans_une_section_puis_dans_un_groupe`.
  1638 tests.
