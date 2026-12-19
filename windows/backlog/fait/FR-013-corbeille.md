# FR-013 — Corbeille
- Priorité : P1
- Jalon : M1 · Crates : note36-core · Dépend de : FR-006, FR-011
- Taille : M

## Besoin
Supprimer ne doit jamais être définitif par accident, en particulier depuis l'IA (« vers une
corbeille, jamais définitif », cahier § 4). Android n'a pas de corbeille : elle vit hors des `Item`.

## Critères d'acceptation
- [x] `supprimer(id, origine)` (origine : `Application`, `Ia`, `Synchro`) retire l'élément et ses
      descendants de `36note.json` et les range dans `corbeille.json` : entrée `{idEntree,
      supprimeLe, origine, racine, parentIdOrigine, items}` — items tels quels, chiffrés compris.
      Les fichiers d'images sont conservés tant que l'entrée existe.
- [x] Un dossier contenant un élément protégé verrouillé peut aller à la corbeille (rien n'est
      détruit) ; refus seulement pour l'origine `Ia` quand l'élément visé est lui-même verrouillé.
- [x] `restaurer(idEntree)` remet les éléments ; parent d'origine disparu → racine ; un élément du
      même id réapparu entre-temps → la copie restaurée reçoit de nouveaux ids (lockOwnerId
      remappé) ; images de nouveau lisibles (test).
- [x] `vider(idEntree)` et `vider_tout()` : suppression définitive ; les fichiers d'images dont plus
      aucun élément vivant ni aucune entrée ne se sert (via `imageIds`) sont effacés.
- [x] `purger_corbeille(maintenant, jours)` retire les entrées plus vieilles que
      `config.corbeilleJours` (défaut 30), appelée au lancement de l'application.
- [x] `lister_corbeille()` (titre de la racine, date, origine, nombre d'éléments).
- [x] La corbeille n'est ni exportée dans un `.36note` ni synchronisée (test sur l'export).
- [x] Test : supprimer puis restaurer redonne des `Item` identiques (comparaison `Value`).

## Notes techniques
- Le pont Android, lui, refuse de supprimer un dossier qui contient un coffre fermé, parce que
  sa suppression est définitive ; ici rien n'est détruit, d'où la règle plus souple.
- FR-074 (M4) ajoutera l'avis de suppression au moment du `supprimer`.

## Notes de livraison
- Les opérations sont des méthodes d'`Operations` (module `corbeille`) ; `Operations` a désormais
  ses champs `pub(crate)`.
- Origine écrite en minuscules (`"application"`, `"ia"`, `"synchro"`).
- `restaurer` : si un seul id de l'entrée est déjà repris, **toute** la copie reçoit de
  nouveaux ids (sous-arbre cohérent) ; le parent d'origine n'est repris que s'il existe, est un
  dossier et a le même `lockOwnerId` hérité que l'élément (sinon une note en clair finirait dans
  un coffre, ou l'inverse) ; sinon racine. Rend les ids restaurés.
- Pas de module d'export `.36note` encore (FR-016) : le test vérifie que `36note.json`, que
  l'export et la synchro lisent, ne contient rien de la corbeille. FR-016 devra lire
  `36note.json` seulement.
- `meta-pc.json` n'est pas nettoyé à la suppression (`MetaPc::nettoyer` existe, à l'appelant).
- `purger_expirees` (FR-011) garde désormais les images citées par la corbeille.

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-14 Dépile : livrée — module `corbeille` (supprimer/restaurer/vider/purger/lister, ordre d'écriture sans perte, images orphelines seulement), 15 tests, commit 4a5c05a.
- 2026-12-17 Review : ACCEPTÉE — rejoué sur ca40b21 (clippy, tests, fmt verts) ; D-024 appliquée (restauration stricte, purge au lancement et `meta-pc.json` à la charge de l'application). Ordre des écritures sans perte vérifié : `supprimer` écrit `corbeille.json` puis `36note.json` dans la même transaction sous le verrou commun (une panne laisse au pire un doublon) ; `restaurer` écrit `36note.json` puis retire l'entrée. Images : seules sont effacées celles que ni un élément vivant (`imageIds`, tenu hors du chiffré) ni une autre entrée ne cite ; `purger_expirees` garde désormais celles de la corbeille. Défauts mineurs à reprendre (fiche de dette) : (1) `restaurer` lit l'entrée **hors** du verrou, puis écrit en deux transactions : deux restaurations simultanées de la même entrée (application et IA) la restaureraient deux fois (la seconde avec de nouveaux ids) — lire l'entrée sous le verrou de `modifier` (`lire_sous_verrou`) ; (2) `vider_si` relit les éléments vivants **après** avoir relâché le verrou : une restauration concurrente de la même entrée pourrait voir ses images effacées — calculer les images servies sous le même verrou ; (3) si `corbeille.json` est illisible, `supprimer` la remet à zéro en silence (copie `.illisible-…` gardée, donc sans perte, mais l'interface devrait le signaler).
- 2026-12-18 Dépile : D-031 — `restaurer` place un élément chiffré dans son coffre d'origine P (parent d'origine s'il est encore dans P, sinon P), exige le même verrou que celui noté à la suppression (`Entree::verrou_porteur`, nouveau champ facultatif `verrouPorteur`), refuse sinon (`PorteurAbsent` « Restaurez d'abord le dossier protégé d'origine », entrée gardée) et vérifie l'état final par `coffres::faire_respecter` avant toute écriture ; un élément en clair ne revient plus dans un dossier devenu coffre (racine). 4 tests. Commit e3e3bf0.
