# FR-090 — Écran de réglage des couleurs
- Priorité : P2
- Jalon : M2 (avancée par D-021) · Crates : note36-app · Dépend de : FR-025
- Taille : M

## Besoin
« Chaque couleur modifiable par un sélecteur de couleur ; « Rétablir le préréglage » ; contraste
minimal 4,5:1 signalé (avertissement, pas interdiction) » (cahier § 1.3).

## Critères d'acceptation
- [x] Fenêtre « Couleurs » avec deux onglets (Vue complète, Notes rapides) : préréglage (4 choix),
      puis chaque jeton du thème avec pastille, libellé français (« Fond », « Panneaux », « Texte »,
      « Texte secondaire », « Accent », « Sélection », « Ligne courante », « Marge des numéros »…),
      sélecteur de couleur et saisie `#rrggbb`.
- [x] Aperçu en direct sur une miniature de l'interface concernée.
- [x] Avertissement « ⚠ Contraste 3,2:1 — sous le minimum conseillé de 4,5:1 » à côté de chaque
      couleur en cause (FR-025) ; l'enregistrement reste permis.
- [x] « Rétablir le préréglage » efface les surcharges de cette interface (confirmation).
- [x] Enregistrement immédiat dans `config.json` ; l'autre fenêtre ouverte l'applique en ≤ 1 s.
- [x] Le lien « Personnaliser les couleurs… » de FR-045 est activé. — **Reporté à FR-045**
      (D-021) : en attendant, bouton Paramètres de la barre d'outils rapide et Ctrl+Maj+K.
      *(FR-045 faite : lien actif dans `onglets/parametres.rs` ; case cochée par Maintien.)*

## Réalisation
- Module `crates/note36-app/src/reglage_couleurs/` (`mod.rs`, `apercu.rs`, `tests.rs`) et
  `barre_outils_rapide.rs` ; engrenage ajouté à `icones.rs` ; `theme::opaque`.
- **Fenêtre** « Couleurs — 36Note » : viewport secondaire d'egui (vraie fenêtre Windows, à
  côté de la fenêtre principale) ; repli sur une fenêtre interne si aucun second viewport.
  Haut : onglets « Vue complète » / « Notes rapides », préréglage (4 choix), miniature, résumé
  des contrastes. Liste des 25 jetons : sélecteur de couleur (pastille), libellé français (en
  gras si personnalisée), saisie `#rrggbb` (une saisie mal formée est abandonnée à la sortie du
  champ), « ↺ » pour reprendre la couleur du préréglage, puis les avertissements de contraste
  de ce jeton. Pied : « Rétablir le préréglage » (confirmation : « … efface N couleurs
  personnalisées de « Notes rapides » ») et « Fermer ».
- **Choix à relire** : changer de préréglage efface les couleurs personnalisées de cette
  interface (elles ont été choisies pour l'ancien), avec la même confirmation ; sans couleur
  personnalisée, le changement est immédiat.
- **Aperçu en direct** : miniature de l'interface réglée (titre, onglets, barre d'outils ou
  ruban, marge et numéros, ligne courante, sélection, lien, colonnes, barre d'état, accent),
  dessinée avec le thème édité ; de plus, la fenêtre principale prend le thème modifié tout
  de suite si c'est l'interface affichée.
- **Enregistrement** : 300 ms après le dernier changement (un glisser du sélecteur n'écrit pas
  à chaque image) et à la fermeture, par `theme::enregistrer` (transaction du magasin) ; l'autre
  fenêtre le relit par la veille de FR-025. Un changement extérieur est repris dans l'écran,
  sauf changement local pas encore écrit.
- **Ouverture** : bouton Paramètres (engrenage) à droite de la barre d'outils des notes
  rapides — barre de 28 px créée ici, réduite à ce bouton jusqu'à FR-034 — et **Ctrl+Maj+K**
  dans les deux vues (infobulle « Paramètres : couleurs (Ctrl+Maj+K) »).
- Tests (+11, 89 dans `note36-app`) : ouverture sur l'interface affichée, changer puis
  rétablir une couleur (l'autre interface intacte, couleur rendue opaque), « Rétablir le
  préréglage » limité à l'interface, changement de préréglage, enregistrement après 300 ms puis
  une seule fois et à la fermeture, rechargement extérieur sauf changement en attente,
  avertissements sur chaque ligne en cause et seulement là, rendu dans un contexte egui (fenêtre
  interne) et clic réel sur « Fermer » qui écrit le changement en attente, raccourci, miniature
  pour les 4 préréglages × 2 interfaces, clic sur l'engrenage.

## À vérifier à la main (Review)
- L'agent n'a pas pu voir ni manipuler la fenêtre (aucun accès à l'écran) : ouvrir 36note
  avec `NOTE36_DONNEES` vers un dossier temporaire, Ctrl+Maj+K ou l'engrenage en mode rapide ;
  la fenêtre « Couleurs » s'ouvre à côté ; changer « Fond » doit recolorer la fenêtre
  principale aussitôt, et une seconde instance (`--rapide`) en moins d'une seconde.

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-14 Dépile : livrée — écran « Couleurs » dans sa propre fenêtre (préréglage, 25 jetons
  avec sélecteur et saisie, aperçu en direct, contrastes visibles, « Rétablir le préréglage »),
  ouvert par l'engrenage de la barre d'outils rapide et Ctrl+Maj+K ; 89 tests dans `note36-app`.
- 2026-12-14 Review : ACCEPTÉE — rejoué sur 0f21dbd (clippy -D warnings et cargo test --workspace verts). Fenêtre « Couleurs » (viewport secondaire, repli interne), deux onglets, préréglage, 25 jetons avec sélecteur et saisie `#rrggbb`, aperçu en direct, avertissement de contraste sur chaque ligne en cause sans interdire, « Rétablir le préréglage » avec confirmation et limité à l'interface, enregistrement 300 ms après le dernier changement et à la fermeture : tous testés. Le critère FR-045 reste ouvert, reporté par D-021. **Vérification à l'écran non faite** (accès à l'écran non accordé pendant la revue) : à refaire à la main selon « À vérifier à la main ».
