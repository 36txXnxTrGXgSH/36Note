# FR-146 — Menu clic droit d'une image en note rapide
- Priorité : P1 · Jalon : 0.1.5 · Crates : note36-app · Taille : S

## Besoin (utilisateur, 2026-12-22)
« En note rapide, aucun menu clic droit sur l'image n'existe. Trouve des fonctionnalités. »
(Enquête : FR-137 prévoyait des entrées image ; comprendre pourquoi le clic droit sur l'image
elle-même n'ouvre rien.)

## Contenu décidé
Couper · Copier l'image · Supprimer — Enregistrer l'image sous… (avertissement « en clair » d'une
note protégée, FR-137) — **Taille** › Taille d'origine, Ajuster à la largeur, 50 %, 200 % —
**Faire pivoter** à gauche / à droite (si le format le permet : rotation du fichier comme
Android `ImageStore.pivoter`, même id, `ImageRef.version` changée ; sinon ne pas proposer et le
noter) — **Aligner** à gauche / au centre / à droite (`alignement`, partagé avec Android) —
Monter / Descendre (déplacer l'image d'une ligne) — Remplacer l'image… — pied : dimensions en
pixels, format, poids du fichier. Même menu dans la vue complète (aligner avec l'existant) et
dans une cellule (FR-141).

## Critères d'acceptation
- [x] Clic droit sur l'image : la choisit et ouvre ce menu ; Maj+F10 quand elle est choisie.
- [x] Chaque action en une étape d'annulation ; notes protégées : rien en clair sans le dire.
- [x] Glyphes présents (D-052). Tests ; fmt, clippy, tests verts.

## Journal
- 2026-12-22 Feature request : créée.
- 2026-12-22 Dépile : livrée — **cause** : en note rapide, le clic sur l'image était lu sans
  widget et le widget de l'image (`Images::afficher`, `Sense::click`) prenait le clic droit avant
  la zone : le menu de FR-137 ne le voyait jamais (corrigé par FR-145 : le corps de l'image,
  posé par-dessus, reçoit le clic). Nouveau `redaction/menu_image.rs`, un seul menu pour les
  deux modes, dans le `Popup` du menu du texte (clic droit sur l'image : choisie puis menu ;
  Maj+F10 le curseur sur sa ligne). Contenu : Couper l'image, Copier l'image, Supprimer l'image ·
  Enregistrer l'image sous… (infobulle « en clair » d'une note protégée) · Taille › Taille
  d'origine (100 %), Ajuster à la largeur, 50 %, 200 %, Agrandir, Réduire, Taille automatique
  (l'existant de la vue complète gardé) · Faire pivoter › À gauche, À droite (tous formats : le
  fichier est réécrit sous le même id et la même clé, `version` + 1, comme
  `ImageStore.pivoter` ; un GIF garde sa première image et repart en JPEG, comme Android) ·
  Aligner › À gauche, Au centre, À droite · Monter / Descendre d'une ligne (jamais au-dessus du
  titre) · Remplacer l'image… (sélecteur d'un fichier ; même bloc, alignement et légende gardés,
  image neuve à sa taille d'origine, ancien fichier gardé pour Ctrl+Z) · pied « 1 920 × 1 080
  pixels · PNG · 245 Ko ». L'ancien menu de la page (`menu_de_l_image`) et l'ancienne section
  image du menu du texte sont remplacés. Dans une cellule (FR-141) : voir sa fiche. Tests :
  `menu_contextuel/tests.rs` (3), `menu_image.rs` (2), `onglets/images_rapides/tests.rs` (3, de
  bout en bout : poids du fichier, remplacer, pivoter). Commit c31af54.
- 2026-12-22 Review : ACCEPTÉE — cause du clic droit muet confirmée (widget de l'image
  `Sense::click` posé par-dessus la zone) ; un seul menu pour les deux modes et les cellules ;
  rotation sans réduction (D-062 : `reduction: false`), GIF en JPEG comme Android, même id et
  clé, `version` + 1, références de l'historique suivies ; « Remplacer l'image » retrouve
  aussi une image de cellule ; « Enregistrer l'image sous… » signalé en clair pour une note
  protégée ; libellés vérifiés dans les polices (D-052).
