# FR-098 — Images : temporaires orphelins et noms réservés de Windows
- Priorité : P2 · Jalon : M2 · Crates : note36-core · Dépend de : FR-006, FR-096
- Taille : S

## Besoin
Relevé par la revue de FR-006/FR-096 : deux cas limites du dossier `images\`.

## Critères d'acceptation
- [x] Les fichiers temporaires orphelins de `images\` (écriture interrompue) sont nettoyés au
      chargement, comme ceux de la racine, sans jamais toucher un `.img` (test).
- [x] Les identifiants d'image égaux à un nom réservé de Windows (`CON`, `PRN`, `AUX`, `NUL`,
      `COM1`…`COM9`, `LPT1`…`LPT9`, insensible à la casse) sont refusés (test).
- [x] Le test de reprise de FR-096 prouve que c'est bien l'attente en suspens qui est reprise.

## Journal
- 2026-12-14 Décisionnaire : créée d'après la revue de FR-006 / FR-096.
- 2026-12-14 Dépile : livrée — `charger_brut` nettoie `images\` avec `nettoyer_temporaires`
  (même règle que la racine : `<nom>-<uuid>.tmp` de plus d'une heure) ; test
  `temporaires_orphelins_des_images_nettoyes` (vieux `.tmp` supprimé, récent et étranger gardés,
  `.img` jamais touché, par `charger` et par `Magasin::ouvrir`). `images::nom_reserve_windows`
  refusé par `id_valide` ; test `noms_reserves_de_windows_refuses` (casse ignorée, voisins
  `COM0`/`COM10`/`NULL` acceptés). `Verrou::fils_lances` : le test de reprise vérifie qu'une
  deuxième demande expirée puis la demande gagnante n'ont lancé **aucun** nouveau fil ;
  commit « FR-098 : Images : temporaires orphelins et noms réservés de Windows ».
- 2026-12-17 Review : ACCEPTÉE — `charger_brut` nettoie `images\` par la même règle que la racine
  (`<nom>-<uuid>.tmp` de plus d'une heure : jamais un `.img`, jamais un fichier étranger) ;
  `nom_reserve_windows` refuse CON/PRN/AUX/NUL/COM1-9/LPT1-9 sans casse, voisins acceptés ;
  `fils_lances` prouve que l'attente en suspens est reprise sans nouveau fil. Tests présents,
  clippy et tests du workspace verts.
