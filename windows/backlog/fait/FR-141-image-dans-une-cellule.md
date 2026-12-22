# FR-141 — Coller une image dans une cellule de tableau
- Priorité : P1 · Jalon : 0.1.5 · Crates : note36-core, note36-app, note36-ia, docs · Taille : M
- Décision à écrire : D-064 (format partagé avec Android)

## Besoin (utilisateur, 2026-12-22)
« J'ai une image dans mon presse-papiers, je ne peux pas la coller dans une cellule de tableau en
note rapide. »

## Décision du décisionnaire
Les cellules ne portent aujourd'hui que du texte (`TableData.rows: Vec<Vec<String>>`). On ajoute
des **images de cellule** au format partagé : `TableData.cellImages` = table « ligne:colonne » →
liste d'`ImageRef` (même clé que `cellSpans`, même chiffrement par image, mêmes fichiers), écrite
seulement si non vide (aucune note existante ne change d'un octet). Les identifiants entrent dans
`Item.imageIds` (export `.36note` complet, ménage des orphelins). Insertion/suppression de
lignes/colonnes, copie de cellules, fusion de synchro (trois voies comme `cellSpans`) les
déplacent. Vérifier en lecture seule dans le dépôt Android
(dépôt public Android, chemin donné par le décisionnaire) qu'Android 1.27 garde ce champ inconnu
de `TableData` intact (D-040) ; l'écrire dans D-064 (rendu Android à faire ensuite).

## Critères d'acceptation
- [x] Ctrl+V / « Coller » / glisser-déposer d'une image dans une cellule (note rapide **et** vue
      complète) l'y insère, à sa taille d'origine bornée à la largeur de la cellule par défaut
      (la colonne s'élargit si l'utilisateur agrandit l'image) ; une cellule peut avoir du texte
      et une ou plusieurs images.
- [x] Sélection d'un clic, Suppr/Retour arrière, Ctrl+Z en une étape, copier l'image ; menu
      clic droit image (FR-146) dans la cellule.
- [x] Notes protégées : chiffrement, aucune clé en clair (test). Export Markdown/HTML de la cellule.
- [x] Tests (format, aller-retour octets, fusion, insertion de lignes/colonnes), fmt, clippy
      `-D warnings`, `cargo test --workspace` (avec et sans `portable`) verts.

## Journal
- 2026-12-22 Feature request : créée.
- 2026-12-22 Dépile : livrée. **Format (D-064, écrite telle que décidée)** :
  `TableData.cellImages` (« ligne:colonne » → `[ImageRef]`, absent si vide, jamais de liste
  vide) ; `imageIds` = images des blocs puis des cellules (ligne, colonne en nombres, ordre de
  la cellule), comme Android 1.27 ; empreinte : règle `Float` des `ImageRef` de cellule ;
  insertions, suppressions **et tri** déplacent les images avec `cellSpans` ; fusion à trois
  voies par cellule (texte, portions, images) ; clés effacées par le trousseau ; clés lues par
  la synchro ; exports Markdown `*(image : Image)*` et HTML `<em>[image]</em>` comme Android.
  Vecteur croisé `images-de-cellule` dans `tests/vecteurs/rust/empreintes.json` ; la note
  d'essai d'Android 1.27 (`ImagesCellulesTest`) relue et réécrite à l'octet près.
  **Écart à signaler** : `alignement` n'est pas un champ d'`ImageRef` (il est sur le bloc) ;
  dans une image de cellule il reste un champ inconnu gardé, des deux côtés (Android fait de
  même). **Application** (`redaction/images_cellules.rs`) : rendu sous le texte de la cellule
  (automatique = origine bornée à 260 points × zoom ; taille choisie = colonne élargie ;
  réduite avec la colonne en note rapide), arrivée par Ctrl+V (cellule en saisie, image de
  cellule choisie, cellules choisies de la page), « Coller l'image » du menu du tableau, fichier
  déposé sur la cellule ; clic = choisie (cadre, poignées des coins, FR-145) ; Suppr / Retour
  arrière, Ctrl+C / Ctrl+X, Ctrl+Maj+→ / ←, Échap ; menu clic droit et Maj+F10 (FR-146) sans
  Ajuster, Aligner, Monter / Descendre ; rotation et remplacement retrouvent l'image dans la
  cellule ; une étape d'annulation par geste. `lire_tableau` (MCP) rend le nombre d'images par
  cellule, jamais leurs clés. **Pas fait** : la copie de cellules par le presse-papiers (texte
  tabulé / HTML) n'emporte pas les images (Android, lui, les recopie sous une clé neuve).
  Essais : `note36-core/src/tableaux/tests_images.rs` (9 : format, octets, ordre, décalages et
  tri, empreinte, fusion, note protégée, vecteur croisé, exports), 4 tests de bout en bout en
  note rapide (`onglets/images_rapides/tests.rs`), 1 en vue complète (`page.rs`), et
  `apercus_images_cellules_png` (captures, `NOTE36_APERCUS`). Commits 23472e3, 168c87a.
- 2026-12-22 Review : ACCEPTÉE après corrections. (1) **Compatibilité Android 1.27** :
  `imageIds` n'était pas dans l'ordre d'Android (`idsDesImages` = ordre de la note, bloc après
  bloc ; le PC mettait toutes les images de blocs avant celles des cellules) : une note dont un
  tableau à images précède une image aurait changé d'`imageIds` et d'empreinte à chaque
  enregistrement de l'autre côté. `images::references_des_blocs` suit désormais l'ordre de la
  note ; D-064 corrigée, test refait (et son inverse), vecteur `images-de-cellule` régénéré
  (seul cas changé, les 32 autres identiques ; empreintes recalculées indépendamment). (2)
  **Bande vide** : une cellule à images sans texte réservait une ligne de texte au-dessus
  d'elles ; la bande n'existe plus que s'il y a du texte ou pendant la saisie
  (`Grille::avec_images(…, saisie)`, clé des grilles `CleGrilles`) ; tests
  `bande_de_texte_seulement_si_texte_ou_saisie` et assertion de bout en bout. (3) **Copie
  interne de cellules** (décision du décisionnaire) : implémentée comme Android —
  `DERNIERE_COPIE`, `ActionImage::CollerCellules`, `TravailImage::Dupliquer` sur le fil
  d'écriture (`image_page::dupliquer` : nouveau fichier, identifiant et clé), collage d'un coup
  en une étape (`copie_tableau::coller_tableau`) ; le HTML copié ne porte pas de marqueur
  d'image ; limite du presse-papiers système documentée dans D-064. Tests
  `copier_coller_des_cellules_emporte_leurs_images_en_copies`,
  `extraire_et_coller_des_cellules_avec_leurs_images`. Vérifié : mêmes octets que la note
  d'essai d'Android, `alignement` champ inconnu des deux côtés, fusion par cellule, décalages
  et tri, clés jamais en clair (note protégée), clés effacées par le trousseau. Reste :
  Android doit recopier `tests/vecteurs/rust/empreintes.json` (sa copie non commitée est
  l'ancienne) ; l'ordre des clés de `cellImages` réécrit par le PC est trié (comme
  `cellSpans`), sans effet sur l'empreinte.
