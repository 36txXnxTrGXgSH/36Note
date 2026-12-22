# FR-143 — Souligné, couleurs, surlignage et « Effacer la mise en forme » en note rapide
- Priorité : P1 · Jalon : 0.1.5 · Crates : note36-app · Taille : S

## Besoin (utilisateur, 2026-12-22, capture de la barre G I S ab x² x₂ A surligneur A₀)
« Il manque souligné, les couleurs de texte et de surlignage en note rapide, et effacer la mise
en forme du texte sélectionné. »

## Critères d'acceptation
- [x] La barre des notes rapides propose, comme la vue complète et avec les mêmes composants
      (palette, dernier choix mémorisé, raccourcis de `menus::TABLE`) : **Souligné** (Ctrl+U),
      **Couleur du texte** (A + palette), **Surlignage** (surligneur + palette, aucun = retirer),
      **Effacer la mise en forme** (A₀ : retire gras, italique, souligné, barré, couleurs,
      surlignage, tailles, exposant/indice et styles D-061 de la sélection ; règle D-040 pour les
      champs inconnus). Exposant/indice aussi si la vue complète les a et qu'ils manquent.
- [x] Rendu en note rapide (souligné, couleur, surlignage) lisible dans les 27 thèmes (contraste
      D-059) ; numérotation et centrage FR-140 inchangés.
- [x] Même entrée dans le menu clic droit (FR-137) si absente. Une étape d'annulation par action.
- [x] Tests ; fmt, clippy, tests verts (avec et sans `portable`).

## Journal
- 2026-12-22 Dépile : livrée — barre des notes rapides : Niveau de titre, Puces | G, I,
  S (souligné), ab (barré), x², x₂, A (couleur, palette « Automatique »), surligneur (palette,
  « Aucun »), A₀ (Effacer la mise en forme) | Lien, Tableau | Styles ; icônes et palettes du
  ruban (`ruban::bouton_icone`, `palette`, `teinte`, rendues `pub(super)`), boutons 24 × 22.
  Couleur, surligneur et effacement passent par `agir_ruban` (une étape chacun ; D-040 : champs
  inconnus gardés, testé). Ctrl+U en note rapide (`menus::TABLE`, entrée « Souligné »). Menu
  clic droit : « Effacer la mise en forme » (libellé partagé `ruban::LIBELLE_EFFACER`). Rendu :
  exposant / indice à 70 % en haut / en bas de la rangée de 22 px (`DESCENTE_INDICE`), numéros
  de la marge sur la ligne du texte (`centrage::ligne_de_base` ne compte que la plus grande
  police) ; `hors_rapide` ne signale plus souligné, couleur, surligneur, exposant / indice.
  Contraste mesuré dans les 27 thèmes : jaune par défaut ≥ 4,5:1 partout ; les 29 teintes
  (choix de l'utilisateur, D-059 : texte sombre #1B1D21 comme la vue complète et Android)
  descendent à 2,7:1 (indigo électrique sur Noir pur). **Écarts** : pas de « dernier choix
  mémorisé » (la vue complète n'en a pas non plus : la barre du bouton montre la couleur au
  curseur, comme le ruban) ; exposant / indice sans raccourci en note rapide (Ctrl+= et Ctrl++
  y zooment) ; une rangée qui ne contient qu'un indice est un peu plus basse ; fenêtre étroite
  (< 900 points) : l'état de synchronisation n'est plus que sa pastille (texte en infobulle),
  et sous 760 points la fin de la barre (Styles, puis Tableau…) est coupée. Tests :
  `tests_barre_rapide.rs` (11 dont rendu dans les 27 thèmes et la largeur de la barre),
  `mise_en_forme.rs`, `hors_rapide.rs`. Commit 988339f.
- 2026-12-22 Review : ACCEPTÉE après corrections — composants du ruban réellement partagés,
  une étape par action, D-040 et styles D-061 effacés (testé), Ctrl+U sans conflit
  (`menus::TABLE`), aucun raccourci trompeur (exposant / indice sans raccourci ici), contraste
  des 27 thèmes testé. **Corrigé** : (1) barre coupée sous 760 points (inacceptable : la fenêtre
  des notes rapides est souvent étroite) → les éléments qui ne tiennent plus passent, dans
  l'ordre, dans un menu « » » en fin de barre (`barre::Element`, `repartir`), sans rien perdre :
  actions, raccourcis, palettes, grille, Styles et Niveau de titre en sous-menus ; testé à 400,
  600, 760 et 1200 points à 100 % et 219 % (`la_barre_deborde_dans_un_menu_sans_rien_perdre`,
  `le_menu_de_debordement_agit_comme_la_barre`) ; le menu défile au lieu de remonter sur son
  bouton (sinon il ne se rouvrait plus après un choix). (2) `centrage::ligne_de_base` ne gardait
  que la plus grande hauteur de police : la chasse fixe ou « Petit » mêlés au texte étaient
  écartés (changement du comportement accepté de FR-140) → seuil relatif de 80 % : l'indice
  (70 %) est écarté, « Petit » (87 %) et l'autre famille comptent (test
  `ligne_de_base_sans_l_indice_avec_les_autres_polices`, numéro sur la ligne du texte vérifié
  avec un indice). Aperçus de revue dans le dossier d'aperçus de FR-143.
