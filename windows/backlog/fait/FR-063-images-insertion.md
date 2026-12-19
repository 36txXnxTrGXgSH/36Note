# FR-063 — Images : insertion (fichier, presse-papiers, glisser-déposer)
- Priorité : P2
- Jalon : M3 · Crates : note36-core, note36-app · Dépend de : FR-006, FR-037, FR-058
- Taille : M

## Besoin
Insérer des images en gardant leur résolution d'origine (cahier § 1.4), avec les mêmes règles
qu'Android 1.24.

## Critères d'acceptation
- [x] Insertion depuis un fichier (sélecteur), depuis le presse-papiers (capture d'écran → PNG) et
      par glisser-déposer d'un fichier sur la page.
- [x] Signature vérifiée (FR-006) avant tout décodage.
- [x] JPEG, PNG, GIF, WEBP de 16 Mio au plus et sans orientation EXIF : **fichier d'origine gardé
      tel quel** (JPEG débarrassé de ses métadonnées, FR-006).
- [x] Orientation EXIF ≠ 1 : image redressée et réencodée en JPEG qualité 92, pleine résolution ;
      autre format (BMP, HEIC si décodable) ou fichier > 16 Mio : réencodé ; côté > 8 192 px réduit.
- [x] `ImageRef` complet (`mime`, `width`, `height`) ; bloc IMAGE inséré après le bloc courant,
      légende vide.
- [x] Dans une note protégée, la clé de l'image naît dans le contenu chiffré (test : la clé
      n'apparaît pas en clair dans `36note.json`).
- [ ] Une image insérée sur le PC s'affiche sur le téléphone (vecteur Rust `image.json` de FR-003,
      plus vérification manuelle notée au journal).

## Notes techniques
- Référence : `data/ImageStore.kt` (`preparer`, `reencoder`, `redressement`, `echantillon`,
  `COTE_SECURITE`, `QUALITE`).

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-19 Dépile : prise en charge.
- 2026-12-19 Dépile : livrée (sauf la vérification manuelle sur le téléphone, voir plus bas).
  `redaction/image_page.rs` : `preparer` (signature puis décodeur du seul format reconnu ;
  origine gardée si JPEG / PNG / GIF / WEBP ≤ 16 Mio sans orientation EXIF, JPEG sans
  métadonnées ; sinon redressée, côté > 8 192 réduit, JPEG 92 ; BMP réencodé ; HEIC / AVIF
  refusés avec un message ; mémoire bornée d'après l'en-tête, panique rattrapée),
  `png_de_rgba` (capture d'écran), `enregistrer` (`images::enregistrer_octets`).
  `redaction/page/insertion.rs` : bouton Image → sélecteur `rfd` (plusieurs fichiers),
  Ctrl+V / « Coller » d'une image ou de fichiers de l'Explorateur quand le presse-papiers n'a
  pas de texte (egui n'émet alors aucun événement : la touche V relâchée avec Ctrl est
  guettée, zone ayant le focus), fichiers déposés sur la page ; préparation sur un fil à part ;
  écriture **par le fil d'écriture du propriétaire** comme le texte (`a_poser_image` →
  `DemandeImage::executer` → `image_faite`), le bloc IMAGE (légende vide, après le bloc du
  curseur, une étape d'annulation) n'est posé qu'une fois le fichier écrit ;
  `poser_images_sur_place` sinon. Le branchement (appel de `autoriser_images` et exécution des
  demandes) revient à la vue complète (agent « vue complète »).
  Dépendances : fonctionnalités `bmp` d'`image` et `image-data` d'arboard, déjà compilées par
  egui-winit (Cargo.lock inchangé).
  Tests : `image_page::tests` (5 : origine gardée / redressée, BMP, refus sans panique, côté
  réduit, rotation, PNG du presse-papiers), `page::tests::inserer_une_image_choisie_puis_l_ecrire`,
  `image_d_une_note_protegee_cle_jamais_en_clair` (la clé n'apparaît pas dans `36note.json`),
  `ctrl_v_d_une_capture_et_fichiers_deposes`. Format du fichier : même chemin que le vecteur
  `tests/vecteurs/rust/image.json` (`images::enregistrer_octets`), relu par Android en FR-004.
  **Reste** : la vérification manuelle « une image insérée sur le PC s'affiche sur le
  téléphone » ne peut se faire qu'une fois l'éditeur de page branché dans la vue complète et
  la synchronisation en place ; à noter ici par celui qui la fera.
- 2026-12-19 Dépile : commit 3b3c2c0.
- 2026-12-19 Review : ACCEPTÉE — rejoué dans un worktree sur 3b3c2c0 : fmt, clippy -D warnings,
  test --workspace verts ; 9 tests annoncés présents et verts. Vérifié : signature
  (`ressemble_a_une_image`) puis décodeur du seul format reconnu ; HEIC / AVIF → « format non
  pris en charge » sans panique (test HEIC) ; décodage sous `Limits::max_alloc` et estimation
  d'après l'en-tête avant d'allouer, `catch_unwind` (FR-100) ; JPEG gardé sans métadonnées
  (`sans_metadonnees_jpeg`, test) ; préparation sur un fil à part, écriture par
  `DemandeImage::executer` et bloc IMAGE posé seulement dans `image_faite` (après le fichier) ;
  clé d'une image de note protégée absente de `36note.json` (test) ; `Debug` d'`ImagePreparee`
  sans les octets, aucun journal ne formate une `ImageRef`. Critère manuel « affichage sur le
  téléphone » reporté par D-044 (non bloquant). **À vérifier à la revue de la vue complète** :
  à HEAD, `autoriser_images` n'est appelé par aucun propriétaire réel (bouton Image, Ctrl+V et
  dépôt restent inactifs dans l'application tant que la vue complète n'exécute pas
  `a_poser_image` sur son fil d'écriture et n'attend pas `images_en_attente` à la fermeture).
  Mineurs : `MEMOIRE_MAX` = 1,5 Gio pour le seul décodage, plus les copies (redressement,
  `to_rgb8`) : un pic proche de 3 Gio reste possible sur une très grande image redressée, et un
  échec d'allocation arrête le processus ; un PNG / WEBP gardé tel quel conserve ses métadonnées
  (seul le JPEG est nettoyé, conforme à FR-006) ; « Copier l'image » lit, déchiffre et décode sur
  le fil d'interface (lecture seulement, mais gel possible sur une grande image).
