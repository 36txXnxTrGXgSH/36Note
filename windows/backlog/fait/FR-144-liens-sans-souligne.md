# FR-144 — Liens sans soulignement par défaut
- Priorité : P2 · Jalon : 0.1.5 · Crates : note36-app · Taille : XS

## Besoin (utilisateur, 2026-12-22)
« Les liens URL ne doivent pas être soulignés par défaut, le reste ok. »

## Critères d'acceptation
- [x] Un lien détecté s'affiche dans sa couleur de lien, **sans soulignement**, dans les notes
      rapides et la vue complète ; souligné seulement au survol (curseur main), ou si
      l'utilisateur l'a souligné lui-même (Ctrl+U).
- [x] Le reste du comportement des liens inchangé (Ctrl+clic / clic, menu clic droit).
- [x] Tests ; fmt, clippy, tests verts.

## Journal
- 2026-12-22 Dépile : livrée — `Effet::lien` ne souligne plus (garde le souligné de
  l'utilisateur) ; au survol, la zone note le lien sous le pointeur (`liens::poser_survol`,
  curseur main inchangé) et `liens::souligner` trace un trait de 1 px de la couleur du lien
  sous la boîte des polices de la rangée, pour chaque rangée du lien (notes rapides et pages ;
  oublié pendant un glisser de tableau). Ctrl+clic, clic en page, infobulle et menu clic droit
  inchangés. Effet de bord : un lien copié en HTML n'est plus souligné. Tests :
  `liens_en_couleur_lien_sans_souligne` (`mise_en_forme.rs`),
  `lien_en_couleur_lien_souligne_au_survol_seulement` (`tests.rs`),
  `lien_souligne_au_survol_dans_une_page` (`tests_barre_rapide.rs`). Commit 988339f.
- 2026-12-22 Review : ACCEPTÉE — lien en couleur de lien sans souligné, souligné au survol
  seulement (notes rapides et pages, testé), souligné de l'utilisateur gardé (testé, et dans la
  copie HTML, qui suit le même découpage), Ctrl+clic et menu clic droit inchangés.
