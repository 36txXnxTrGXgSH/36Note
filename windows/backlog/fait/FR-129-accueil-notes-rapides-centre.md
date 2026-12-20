# FR-129 — Accueil des notes rapides : liste décentrée
- Priorité : P3 · Jalon : après 0.1.0 · Crates : note36-app
- Taille : XS

## Besoin
Vu pendant les captures du README (2026-12-19, fenêtre 900 × 600) : sur l'écran d'accueil des
notes rapides (aucun onglet ouvert), « Nouvelle note (Ctrl+N) » et le titre « Notes rapides »
sont centrés, mais la liste des notes (« À faire — 19/12/2026 »…) est centrée autour de
x ≈ 210 au lieu du milieu de la fenêtre.

## Critères d'acceptation
- [x] Liste centrée sous le titre à toute largeur (480 → 2400 points), test de géométrie.
- [x] `cargo fmt --check`, clippy `-D warnings`, `cargo test --workspace` verts.

## Journal
- 2026-12-19 Décisionnaire : créée (vue à l'écran).
- 2026-12-20 Dépile : livrée — la `ScrollArea` (max 420 points) se plaçait à gauche de la
  mise en page centrée ; elle reçoit une bande centrée (`scope_builder`, mise en page centrée).
  Test `accueil_liste_centree_sous_le_titre_a_toute_largeur` (480, 900, 1600, 2400 points :
  titre et notes centrés à 2 points près ; échouait avant, 217,5 au lieu de 240 à 480 points),
  commit b528573.
- 2026-12-20 Review : ACCEPTÉE — rejeu vert ; le test échoue bien sans le correctif (217,5 au
  lieu de 240 à 480 points). Le zoom du texte (50–300 %) n'agit que sur la rédaction, pas sur
  l'accueil ; le test couvre maintenant les quatre thèmes × zoom 50/100/300 % × quatre largeurs
  (commit cc3a7fd, avec la constante replacée après les `use`).
