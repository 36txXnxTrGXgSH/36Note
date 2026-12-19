# FR-037 — Décodage et affichage des images
- Priorité : P1
- Jalon : M2 · Crates : note36-app · Dépend de : FR-006, FR-018
- Taille : M

## Besoin
Une note qui contient des images doit les montrer, en mode rapide comme en vue complète, à leur
taille propre au PC (`ImageRef.largeurPc`), sans jamais modifier le fichier.

## Critères d'acceptation
- [x] Décodage JPEG, PNG, GIF (première image) et WEBP (crate `image` limitée à ces formats) ;
      autre format (HEIC, BMP…) → cadre « Image non affichable (format) » sans perte.
- [x] Déchiffrement (FR-006) et décodage **hors du fil d'interface** (une photo de 12 Mpx ne fige
      pas la fenêtre) ; place réservée d'après `width`/`height` avant décodage (pas de sursaut).
- [x] Cache de textures par (id, version), plafonné à 256 Mio, libéré à la fermeture des onglets.
- [x] Taille : `largeurPc > 0` → cette largeur en pixels logiques, bornée à la largeur disponible ;
      `0` → automatique = min(largeur disponible, largeur d'origine, 75 % de la hauteur de la zone ×
      rapport) — jamais agrandie au-delà de l'origine (comme `ImageRef.largeurSurTelephone`).
- [ ] Mode rapide : image sur une ligne atomique, hauteur limitée à 50 % de la zone.
      Hauteur ≤ 50 % faite et testée (`taille_affichee`) ; **pose sur la ligne atomique reportée au
      raccordement** dans `redaction/rendu.rs` (FR-032/033, autre agent), qui appelle `Images::afficher`.
- [x] Fichier absent ou clé invalide → cadre « Image introuvable ».
- [x] Afficher une image ne modifie ni le fichier ni l'`ImageRef` (test : empreinte du fichier et du
      bloc inchangées).

## Notes techniques
- Références : `data/Models.kt` (`ImageRef`), `data/ImageStore.kt`.

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-17 Dépile : livrée — module `note36-app::images` : `taille_affichee` (largeurPc, automatique
  75 %, mode rapide 50 %, jamais agrandie), décodage JPEG/PNG/GIF (1re image)/WEBP par 2 fils
  (format imposé d'après la signature, garde anti-bombe 512 Mio, réduction au côté de texture
  maximal / 24 Mpx), cache de textures par (id, version) plafonné à 256 Mio avec libération par
  propriétaire (`liberer(onglet)`, FR-030), widget `Images::afficher` (place réservée avant
  décodage, cadres « Image introuvable » / « Image non affichable (format) »). Crate `image`
  (D-013) sans fonctionnalités par défaut. 26 tests (dont 12 Mpx sans figer l'interface,
  empreintes du fichier et du bloc inchangées). Raccordement aux éditeurs (FR-032/033, FR-057)
  et aux onglets (FR-030) à faire par ces fiches : aucune image n'est encore visible dans la
  fenêtre, faute d'éditeur. Contrôles faits dans une copie isolée (HEAD + mes changements).
- 2026-12-17 Review : ACCEPTÉE — rejoué sur 8862010 (clippy -D warnings, tests de `note36-app` : 118, fmt verts) ; D-025 appliquée (1 pixel = 1 point logique, critère « ligne atomique » transféré à FR-038). Décodage par deux fils hors de l'interface (repli sur place seulement si aucun fil ne démarre), format imposé d'après `type_conserve` avant tout décodeur (`ImageReader::with_format`), `image` sans fonctionnalités par défaut, garde `Limits::max_alloc` 512 Mio puis réduction au côté de texture maximal / 24 Mpx, cache par (id, version) plafonné à 256 Mio (rien de montré dans les deux dernières images n'est rendu), aucun accès en écriture au fichier ni à l'`ImageRef` (test d'empreintes). Défauts mineurs : (1) aucune protection contre une **panique** du décodeur (`catch_unwind` dans `traiter`) : un fil tombé laisse l'image « en attente » pour toujours, et si les deux tombent le repli décode sur le fil d'interface, où une panique fermerait l'application ; (2) la garde ne borne que les allocations du décodeur : `into_rgba8` et la réduction en ajoutent autant, soit environ 1 Gio par fil au pire — lire d'abord les dimensions (`into_dimensions`) et refuser au-delà d'un plafond de pixels.
