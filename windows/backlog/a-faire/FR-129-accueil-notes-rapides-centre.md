# FR-129 — Accueil des notes rapides : liste décentrée
- Priorité : P3 · Jalon : après 0.1.0 · Crates : note36-app
- Taille : XS

## Besoin
Vu pendant les captures du README (2026-12-19, fenêtre 900 × 600) : sur l'écran d'accueil des
notes rapides (aucun onglet ouvert), « Nouvelle note (Ctrl+N) » et le titre « Notes rapides »
sont centrés, mais la liste des notes (« À faire — 19/12/2026 »…) est centrée autour de
x ≈ 210 au lieu du milieu de la fenêtre.

## Critères d'acceptation
- [ ] Liste centrée sous le titre à toute largeur (480 → 2400 points), test de géométrie.
- [ ] `cargo fmt --check`, clippy `-D warnings`, `cargo test --workspace` verts.

## Journal
- 2026-12-19 Décisionnaire : créée (vue à l'écran).
