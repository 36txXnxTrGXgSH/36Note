# FR-036 — Tableau dans les notes rapides
- Priorité : P1
- Jalon : M2 · Crates : note36-app · Dépend de : FR-027, FR-033
- Taille : M

## Besoin
Le bouton Tableau fait partie de la mise en forme minimale (DÉCIDÉ) : insérer et remplir un petit
tableau sans quitter le mode rapide.

## Critères d'acceptation
- [x] Le bouton insère un bloc TABLE de 2 colonnes × 2 lignes avec ligne d'en-tête à la ligne du
      curseur (le bloc TEXT est coupé si le curseur est au milieu).
- [x] Rendu en grille compacte (texte 13 px, lignes de 20 px, bordures `bordure`, en-tête en gras)
      sur une ligne logique numérotée (maquette, ligne 11).
- [x] Clic dans une cellule → saisie dans la cellule (portions existantes affichées et recalées via
      `definir_cellule`) ; Tab → cellule suivante, Tab sur la dernière → nouvelle ligne ; Maj+Tab →
      précédente ; Échap ou ↓ depuis la dernière ligne → sortie sous le tableau.
- [x] Menu contextuel : insérer une ligne au-dessus (refusé au-dessus de l'en-tête) / au-dessous,
      une colonne à gauche / à droite, supprimer la ligne / la colonne, trier la colonne A→Z / Z→A.
- [x] Bornes : 5 000 lignes × 100 colonnes (message au-delà).
- [x] Les mises en forme de cellules (couleurs) venues d'ailleurs sont affichées, non modifiables
      ici, jamais perdues (test).

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-18 Dépile : prise en charge.
- 2026-12-19 Dépile : livrée, en revue (commit c1df6aa).
  - Cœur : `Document::inserer_tableau` (coupe du bloc au curseur, portions suivies ; sur une
    ligne atomique : après elle ; paragraphe vide ajouté si rien d'éditable ne suit) et
    `Document::tableau_mut`.
  - `redaction/tableau.rs` : grille (`Grille`, `peindre`, 13 px / 20 px, bordures `bordure`,
    en-tête en gras sur fond `fond_panneau`), navigation `suivante`, bornes `LIGNES_MAX` /
    `COLONNES_MAX`. `redaction/mod.rs` : saisie par cellule (champ d'une ligne posé sur la
    cellule, portions affichées et recalées), menu contextuel (8 entrées, grisées aux bornes
    ou au-dessus de l'en-tête), message des bornes 4 s, bouton Tableau actif
    (`EtatBarre::tableau`).
  - Choix : une ligne de tableau reste atomique pour le curseur du texte (le saute) ; Échap
    est vu même si egui retire le focus du champ avant nous.
  - Tests : core (coupe au milieu avec gras, fin de document, début de ligne, tableau sur
    tableau, document vide) ; zone (bouton puis Tab / Maj+Tab / Entrée / Tab final / Échap,
    annulation de l'insertion en une étape, grille 13 px et 20 px, numéro sous la grille,
    clic dans une cellule, couleurs gardées à la saisie, au tri et à l'insertion de colonne,
    menu contextuel par clic droit puis clic, borne de 5 000 lignes avec message).
- 2026-12-19 Review : ACCEPTÉE — rejoué sur 3716299 : fmt, clippy et tests verts. Critères couverts par le code et les tests (coupe du bloc au curseur avec portions, 2 × 2 avec en-tête, grille 13 px / 20 px, saisie par cellule et navigation, menu contextuel avec bornes et refus au-dessus de l'en-tête, 5 000 × 100 avec message, couleurs des cellules gardées à la saisie, au tri et à l'insertion de colonne). Mineurs : la moitié de bloc coupée après le tableau ne reprend pas les champs inconnus du bloc d'origine (règle `couper` préexistante) ; une frappe et un clic ailleurs dans la même image perdraient cette seule frappe (`editer_cellule` sort avant de recopier) — improbable.
