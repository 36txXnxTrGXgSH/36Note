# FR-060 — Ruban : paragraphe et insertion
- Priorité : P2
- Jalon : M3 · Crates : note36-app · Dépend de : FR-027, FR-059
- Taille : M

## Besoin
Groupes Paragraphe et Insertion du ruban (cahier § 1.1).

## Critères d'acceptation
- [x] Paragraphe : puces, numérotation (`PageWord.basculerListe`), alignement gauche / centre /
      droite / justifié (`PageWord.aligner`), niveau de titre T1–T3 (conventions de FR-029).
- [x] Insertion : Tableau (grille de choix jusqu'à 10 × 10, case « Ligne d'en-tête »), Image
      (FR-063), Lien (même règle que FR-034), Date et heure.
- [x] Boutons grisés sur une note verrouillée ; tous avec infobulle et raccourci éventuel.

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-19 Dépile : prise en charge (avec FR-059, même ruban).
- 2026-12-19 Dépile : livré avec FR-059 (même ruban `redaction/ruban.rs`, même commit), en revue.
  - **Paragraphe** : Puces (règle de FR-029), Numérotation (`Edition::basculer_numeros`,
    `PageWord.basculerListe`), alignements gauche / centre / droite / justifié (cœur
    `Document::aligner`, port de `PageWord.aligner` : bloc entier → alignement changé, sinon
    les lignes visées deviennent un bloc à part et le reste garde le sien ; une image prend
    l'alignement, un tableau l'ignore), niveau de titre Texte / Titre 1–3. Raccourcis de Word
    en page : Ctrl+L / E / R / J (pas de raccourci pour les titres : Ctrl+Alt+chiffre est
    AltGr sur un clavier français).
  - **Insertion** : Tableau (grille 10 × 10, la taille survolée s'affiche, case « Ligne
    d'en-tête » retenue d'une fois sur l'autre ; `Edition::inserer_tableau_de`, la première
    cellule s'ouvre comme en mode rapide), Image (grisée « bientôt disponible » tant que FR-063
    n'appelle pas `EditeurPage::autoriser_images(true)` ; le clic se lit par
    `prendre_demande_image`), Lien (Ctrl+K, règle de FR-034), Date et heure (F5).
  - **Grisé** : sur une ligne de tableau ou d'image (mise en forme impossible) ; page
    verrouillée ou aucune page : `ruban::afficher_grise` (à appeler par FR-055 à la place de
    l'éditeur quand l'écran de déverrouillage s'affiche). Toutes les commandes ont une
    infobulle, avec le raccourci quand il existe.
  - Tests : cœur `ruban_appliquer_effacer_cible_et_aligner` ; `ruban`
    `paragraphe_numeros_alignement_et_tableau` (numérotation, alignement et retour à gauche,
    tableau 3 × 4 sans en-tête, ruban grisé sur la ligne du tableau) ; page
    `raccourcis_de_la_vue_complete` (Ctrl+E / J / L).
- 2026-12-19 Dépile : commit 25d9c64.
- 2026-12-19 Review : ACCEPTÉE (commit 25d9c64, rejoué au commit f57356f, tout vert ; critères cochés par la revue) — puces, numérotation (`basculer_liste`), alignements par `Document::aligner` (port de `PageWord.aligner` : bloc entier changé, sinon lignes isolées en bloc ; image alignée, tableau ignoré ; règle `couper` de D-040 pour les champs inconnus), titres T1–T3 (FR-029) ; Tableau (grille 10 × 10, en-tête), Image grisée jusqu'à FR-063, Lien (Ctrl+K, FR-034), Date et heure (F5) ; ruban grisé sur une ligne de tableau ou d'image et `afficher_grise` pour une page verrouillée (à appeler au branchement FR-055) ; infobulles avec raccourcis, aucun Ctrl+Alt (D-029). Tests cœur et ruban (`paragraphe_numeros_alignement_et_tableau`, raccourcis Ctrl+E/J/L).
