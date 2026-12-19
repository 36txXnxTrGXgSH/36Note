# FR-117 — Images de la page : mémoire, copie hors fil d'interface, annulation de rotation
- Priorité : P2 · Jalon : M3 · Crates : note36-app · Dépend de : FR-063, FR-064
- Taille : S

## Critères d'acceptation (revue de FR-063/064)
- [x] Budget mémoire **total** de la préparation (décodage + redressement + réencodage) ≤ 1,5 Gio :
      au-delà, refus avec message, jamais d'échec d'allocation qui arrête le processus ; test.
- [x] « Copier l'image » : lecture, déchiffrement et décodage sur un fil à part (interface jamais figée).
- [x] Annuler / rétablir après une rotation garde des proportions justes (la référence suit le
      fichier réel, ou la rotation n'est pas dans l'historique d'annulation) ; test.
- [x] Bloc supprimé pendant une rotation : pas de fichier tourné orphelin de sa référence ; test.

## Réalisation
- `redaction/image_page.rs` : `memoire_preparation(octets lus, l, h, octets par pixel,
  Traitement)` = fichier lu (gardé tout du long) + le pic des étapes — décodage compté deux
  fois, quart de tour (copie entière), réduction au-delà de 8 192 (tampon flottant RGBA de la
  passe verticale de `imageops::resize` + image réduite), réencodage (copie RGB pour le JPEG +
  sortie bornée à 4 octets par pixel). `dans_le_budget` le vérifie d'après l'en-tête, avant
  tout décodage, dans `preparer` et `pivoter` ; `png_de_rgba` (presse-papiers) borné aussi.
  Au-delà de 1,5 Gio : `RefusImage::TropGrande` (« Cette image est trop grande pour être
  insérée. »).
- `redaction/page/insertion.rs` : « Copier l'image » passe par `lancer` (fil à part, panique
  du décodeur rattrapée) ; les pixels reviennent par `Message::Copie` et le fil d'interface ne
  fait que `copy_image`. Rotation : `a_poser_image` part de la référence **actuelle** du bloc
  (deux rotations de suite s'enchaînent juste) et ne tourne rien si le bloc a disparu ;
  `image_faite` appelle `Edition::suivre_fichier_image`.
- `redaction/edition.rs` : `suivre_fichier_image` met dimensions, type et `version` de chaque
  référence à l'image à jour dans le document **et dans tout l'historique**
  (`note36_core::historique::Historique::modifier_tous`, nouveau), sans étape d'annulation ;
  `largeurPc` / `largeurTelephone` restent. Annuler / rétablir et un bloc supprimé pendant la
  rotation (puis rétabli) suivent donc le fichier réel.
- Tests : `image_page::tests::budget_total_de_la_preparation` (en-tête BMP 20 000 × 9 000 sans
  pixels : accepté par l'ancienne estimation, refusé sans allouer), `page::tests::
  copier_l_image_hors_du_fil_d_interface`, `annuler_apres_une_rotation_garde_les_proportions`,
  `bloc_supprime_pendant_une_rotation`, `historique::tests::modifier_tous_sans_etape`. Avec
  l'ancien `insertion.rs` ou le budget désactivé, ces tests échouent.
- Docs : ARCHITECTURE (images de la vue complète).

## Journal
- 2026-12-19 Décisionnaire : créée d'après la revue de FR-063/064.
- 2026-12-19 Dépile : prise en charge.
- 2026-12-19 Dépile : livrée ; fmt, clippy -D warnings et cargo test --workspace verts ; en revue.
  Hors périmètre, signalé : Ctrl+C d'une image sélectionnée seule (`Redaction::copier`,
  `redaction/mod.rs`) décode encore sur le fil d'interface.
- 2026-12-19 Review : ACCEPTÉE — rejoué sur 6cc054a (verts) ; 5 tests annoncés verts. Budget
  total vérifié d'après l'en-tête avant tout décodage (fichier lu, décodage, quart de tour,
  tampon flottant de la réduction, copie RGB et sortie), octets par pixel réels (16 bits
  compris) ; presse-papiers borné aussi. « Copier l'image » sur un fil à part avec
  `catch_unwind`, l'interface ne fait que `copy_image`. Rotation : part de la référence actuelle
  du bloc, rien n'est tourné si le bloc a disparu ; `suivre_fichier_image` met à jour le
  document et tout l'historique sans étape d'annulation, la page est réécrite par le fil
  d'écriture (génération changée). La correction de revue de FR-064 (`Indisponible` sans
  images branchées) est conservée. Ctrl+C d'une image seule : confié à FR-093 (non bloquant).
