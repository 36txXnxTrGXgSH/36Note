# FR-064 — Images : rotation, alignement, taille propre au PC
- Priorité : P2
- Jalon : M3 · Crates : note36-core, note36-app · Dépend de : FR-063
- Taille : M

## Besoin
« Images (résolution d'origine, rotation, alignement, taille propre au PC = `ImageRef.largeurPc`) »
(cahier § 1.4).

## Critères d'acceptation
- [x] Rotation d'un quart de tour à gauche / à droite : fichier réécrit **sous le même id et avec la
      même clé**, PNG reste PNG, le reste en JPEG 92 ; `width`/`height` échangés, `version` + 1
      (comme `ImageStore.pivoter`) ; test.
- [x] Alignement gauche / centre / droite dans `Block.alignement` (comme `ui/editor/ImageBlock.kt`).
- [x] Poignée de redimensionnement au coin : `largeurPc` bornée à 48..4000, écrite **au relâchement
      seulement** ; double-clic sur la poignée = « Taille automatique » (`largeurPc = 0`) ;
      `largeurTelephone` jamais modifiée (test).
- [x] Menu contextuel : Copier l'image, Enregistrer l'image sous… (octets déchiffrés), Pivoter,
      Aligner, Taille automatique, Supprimer.

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-19 Dépile : prise en charge.
- 2026-12-19 Dépile : livrée. `image_page::reecrire_pivotee` (même id, même clé,
  `remplacer_chiffre` ; PNG reste PNG, le reste JPEG 92 ; dimensions échangées, `version` + 1 ;
  `largeurPc` et `largeurTelephone` gardées), passée par le fil d'écriture du propriétaire
  (`TravailImage::Pivoter`). `redaction/image_vue.rs` : menu contextuel du widget de l'image
  (Copier l'image, Enregistrer l'image sous… — octets déchiffrés écrits par un fil à part —,
  Pivoter à gauche / à droite, Aligner à gauche / Centrer / Aligner à droite dans
  `Block.alignement`, Taille automatique, Supprimer l'image) ; poignée au coin bas droit :
  aperçu pendant le glisser, `largeurPc` bornée à 48..4000 écrite au relâchement seulement,
  double-clic = automatique (`largeurPc = 0`), `largeurTelephone` jamais modifiée.
  Tests : `image_page::tests::rotation_meme_id_meme_cle`,
  `page::tests::pivoter_aligner_taille_et_menu_de_l_image` (clic droit, glisser de la poignée,
  double-clic, centrer, pivoter, enregistrer sous, supprimer).
- 2026-12-19 Dépile : commit 3b3c2c0.
- 2026-12-19 Review : ACCEPTÉE avec une correction de revue — rejoué sur 3b3c2c0 (verts).
  Vérifié : rotation sous le même id et la même clé (`remplacer_chiffre`), PNG reste PNG, le
  reste JPEG 92, dimensions échangées, `version` + 1, `largeurPc` et `largeurTelephone` gardées
  (test) ; poignée bornée 48..4000 écrite au relâchement seulement, double-clic = automatique,
  `largeurTelephone` intacte (test). **Défaut corrigé** (moyen, interface bloquée) : « Pivoter »
  restait proposé quand l'insertion d'images n'est pas branchée (cas de la vue complète à HEAD) ;
  la rotation entrait dans une file que personne n'exécute et la page restait « non écrite »
  pour toujours (point permanent, avertissement à chaque fermeture, rechargement externe
  refusé). Prouvé par un essai, corrigé dans `gestes_d_images` (rotation refusée avec le message
  `RefusImage::Indisponible`) + test `pivoter_sans_images_branchees_ne_bloque_pas_la_page`.
  Mineurs : annuler après une rotation remet l'ancienne référence (dimensions, `version`) alors
  que le fichier reste tourné (proportions fausses jusqu'à une nouvelle rotation) ; si le bloc
  est supprimé pendant la rotation, le fichier est tourné sans référence mise à jour.
