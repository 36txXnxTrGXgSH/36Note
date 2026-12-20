# FR-133 — Onglets : déplacement flottant et « + » après le dernier onglet
- Priorité : P2 · Jalon : 0.1.2 · Crates : note36-app
- Taille : S

## Besoin (utilisateur, 2026-12-20)
« ajoute une vue plus dynamique pour le déplacement d'onglet (flottant) + déplace le plus à côté
du dernier onglet ». Capture : barre de titre des notes rapides, onglets à gauche, « + » et « ▾ »
tout à droite près des boutons de fenêtre.

## Critères d'acceptation
- [x] Glisser un onglet (notes rapides **et** sections de la vue complète) : l'onglet saisi
      **flotte** sous la souris (légère ombre/élévation, suit le curseur horizontalement), les
      autres onglets **glissent** en douceur pour lui faire place (animation courte, ≤ 150 ms) ;
      au lâcher il se pose avec une transition ; Échap ou lâcher hors de la barre annule et le
      remet à sa place. L'ordre enregistré ne change qu'au lâcher.
- [x] Notes rapides : le bouton « + » (nouvelle note) est **juste après le dernier onglet** ;
      quand les onglets débordent, il reste visible (collé à la fin de la zone défilante ou au
      bord) ; « ▾ » (liste des notes) reste où il est. Vue complète : vérifier que « + » suit
      déjà le dernier onglet de section, sinon idem.
- [x] La zone de déplacement de la fenêtre (glisser la barre de titre) reste utilisable entre
      « + » et « ▾ » ; double-clic sur le vide = agrandir, comme avant.
- [x] Clavier et accessibilité inchangés (Ctrl+Tab, Ctrl+Maj+PgPréc/PgSuiv s'ils existent).
- [x] Tests (événements egui simulés) : ordre pendant/après glisser, annulation par Échap, position
      du « + » à plusieurs largeurs et avec débordement.
- [x] fmt, clippy `-D warnings`, `cargo test --workspace` (avec et sans `portable`) verts.

## Journal
- 2026-12-20 Dépile : livrée — module commun `onglets::glisser` (aperçu de l'ordre, place visée
  dans le sens de lecture sans oscillation, animation 120 ms par `animate_value_with_time`, calque
  flottant avec l'ombre des menus d'egui, Échap lue dans les événements bruts, lâcher à 8 points
  près). Notes rapides (`onglets/barre.rs`) : onglet flottant borné à la bande, place en rangs
  (un redimensionnement ne fait rien glisser), défilement automatique près des flèches,
  `disposition()` : « + » collé au dernier onglet (après › quand ils défilent), « ▾ » au bout,
  32 points de vide entre les deux (fond de la barre de titre : déplacer, double-clic =
  agrandir). Vue complète (`vue_complete/sections.rs`) : « + » suivait déjà le dernier onglet
  (inchangé) ; glisser flottant sur plusieurs rangées, id fixe par section, ordre déposé montré
  jusqu'à la réponse du fil d'écriture ; les pages se déposent toujours sur un onglet de section.
  Clavier inchangé (Ctrl+Tab, Ctrl+Maj+Tab ; Ctrl+Maj+PgPréc/PgSuiv n'existent pas). Tests :
  4 unitaires (`glisser`), 7 par événements simulés dans la vraie barre de titre (ordre pendant
  et après, retour en arrière, Échap, lâcher dehors, clic bref, « + » à 5 largeurs × 5 nombres
  d'onglets et en débordement, vide entre « + » et « ▾ » : double-clic et glisser de la fenêtre),
  3 pour les sections (lâcher, Échap, lâcher dehors) ; `index_sous` retiré avec son test.
  rustfmt sur mes fichiers, clippy `-D warnings` sans remarque sur mes fichiers ; tests verts
  avec et sans `portable` (dernier passage : tout vert, chantier FR-134 compris) ; commit b81381b.
- 2026-12-20 Review : ACCEPTÉE après corrections de la revue — rejeu à b46de22 (sans FR-134) :
  fmt, clippy `-D warnings` avec et sans `portable`, `cargo test --workspace` deux fois dans
  chaque configuration, vert. Deux défauts de robustesse trouvés par de nouveaux tests (rouges
  avant correction) et corrigés : (1) **Alt+Tab / perte du focus** pendant le glisser ne
  l'annulait pas (egui garde le bouton « enfoncé », l'onglet flottait encore au retour et
  l'autodéfilement redemandait des images en continu) → `glisser::fenetre_quittee`, comme le
  glisser d'une image ; (2) **clic droit** pendant le glisser posait l'onglet (`any_released`),
  le clic du milieu fermait en plus l'onglet survolé, et dans les sections le clic droit ouvrait
  le menu contextuel → lâcher sur le seul bouton principal (`glisser::lache`), autres boutons
  ignorés, pas de menu contextuel pendant un glisser. 9 tests ajoutés : perte du focus (onglets,
  sections), clic droit et du milieu, clic droit dans les sections (glisser continué, aucun
  menu), un puis deux onglets, glisser très rapide au-delà des deux bords, fenêtre rétrécie puis
  élargie pendant le glisser, aucune image redemandée au repos (onglets, sections : `repaint_delay`
  infini après la pose). Vérifié par lecture : clic simple sans réenregistrement, onglet actif
  et inactif, `request_repaint` limité à l'autodéfilement pendant un glisser, animations
  d'`animate_value_with_time` qui s'arrêtent, couleurs prises du thème (fond d'onglet actif,
  ombre des menus d'egui), « + » visible et vide de déplacement de fenêtre testés.
