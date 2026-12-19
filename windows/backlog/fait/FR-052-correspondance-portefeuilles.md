# FR-052 — Correspondance portefeuilles / sections / pages / sous-pages
- Priorité : P2
- Jalon : M3 · Crates : note36-core · Dépend de : FR-010, FR-011
- Taille : M

## Besoin
La vue complète présente l'arborescence Android façon OneNote : portefeuille = dossier racine,
section = sous-dossier d'un portefeuille, page = note, sous-page = note dont `meta-pc.json` indique
la page mère (cahier § 2).

## Critères d'acceptation
- [x] `Arborescence::calculer(items, meta_pc)` : portefeuilles (dossiers racine), sections
      (sous-dossiers directs), pages (notes d'une section), sous-pages (d'après `pagesMeres`, 3
      niveaux au plus comme OneNote).
- [x] Cas hors du modèle OneNote (propositions, voir Question) : dossier sous une section →
      « groupe de sections » ; note directement dans un portefeuille → section virtuelle « Pages » ;
      note à la racine → portefeuille virtuel « Non classées ». Aucun de ces cas ne modifie les
      `Item`.
- [x] Le dossier des notes rapides est un portefeuille ordinaire.
- [x] Ordres : sections selon `meta-pc.ordreSections` (puis titre) ; pages selon `Item.position`
      (classement manuel partagé avec Android), puis `meta-pc.ordrePages` pour les pages sans
      position — voir Question.
- [x] `faire_sous_page(page, mere)` / `promouvoir(page)` ne touchent que `meta-pc.json` (test :
      `36note.json` inchangé) ; une sous-page dont la mère a disparu ou changé de section redevient
      page (nettoyage).
- [x] Tests de chaque cas.

## Question au décisionnaire
1. Les niveaux plus profonds qu'Android permet (dossier dans une section) deviennent-ils des
   « groupes de sections » ? 2. L'ordre des pages doit-il suivre `Item.position` (partagé avec le
   téléphone) ou seulement `meta-pc.json` (comme le cahier le laisse entendre) ? 3. La « couleur
   des onglets de section » citée au § 2 comme donnée PC : la fiche FR-054 utilise plutôt
   `Item.colorIndex`, déjà partagé avec Android. À confirmer.

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-17 Dépile : côté application de D-024 fait — `meta-pc.json` nettoyé
  (`entretien::nettoyer_meta_pc`, `MetaPc::nettoyer`) au chargement et chaque jour ; réécrit
  seulement si quelque chose est retiré.
- 2026-12-17 Dépile : livrée — module `note36-core::arborescence` selon D-009 : groupes de pages
  pour un dossier dans une section, section « Sans section », portefeuille « Non classées »,
  ordre `Item.position` puis titre (le critère « ordreSections / ordrePages » est remplacé par
  D-009), couleur `colorIndex`, sous-pages sur 3 niveaux, `faire_sous_page` / `promouvoir`
  (`36note.json` inchangé, testé). `MetaPc::nettoyer` retire aussi les relations impossibles
  (mère disparue, plus une note, autre section) ; `MetaPc::oublier(ids)` pour un élément
  restauré (D-024) — l'appel après `Operations::restaurer` reste à brancher par l'écran de la
  corbeille (FR-046 ; `corbeille.rs` est en cours chez un autre agent). 11 tests. Commit
  « FR-052 : Correspondance portefeuilles, sections et pages ».
- 2026-12-19 Review : ACCEPTÉE — rejoué sur d9183c8 (worktree propre) : fmt, clippy -D warnings et test --workspace verts. D-009 respectée (portefeuille = dossier racine, section = dossier enfant, dossier dans une section = groupe de pages imbriqué, « Sans section », « Non classées », ordre `Item.position` puis titre à la française, couleur `colorIndex`) ; aucune écriture dans les `Item` (`faire_sous_page` / `promouvoir` n'écrivent que `meta-pc.json`, testé) ; sous-pages sans cycle, 3 niveaux bornés à l'affichage comme à l'écriture. D-024 : `MetaPc::nettoyer` au démarrage des deux modes avant le premier affichage (`Entretien::au_demarrage`) puis chaque jour, base vide refusée, fichier réécrit seulement si quelque chose est retiré. Mineurs : `MetaPc::oublier` n'est appelé nulle part — la fiche FR-046 cite `nettoyer_meta_pc` après suppression mais pas `oublier` après restauration (à ajouter à FR-046) ; `nettoyer_meta_pc` lit les éléments hors du verrou de `meta-pc.json` (relation fraîche d'un autre processus retirable de justesse, sans perte de note) ; des dossiers en cycle de `parentId` (fichier abîmé) disparaissent de la vue sans signalement ; `ordreSections` / `ordrePages` ne servent plus à l'ordre (D-009) mais restent dans `MetaPc`.
