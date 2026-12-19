# FR-057 — Éditeur de page : rendu des blocs façon Word
- Priorité : P2
- Jalon : M3 · Crates : note36-app · Dépend de : FR-026, FR-037, FR-055
- Taille : M

## Besoin
« Page : éditeur façon Word » (cahier § 1.1) : afficher fidèlement tout ce que la note porte.

## Critères d'acceptation
- [x] En-tête de page : titre 28 px, ligne « date · modifiée à HH:mm · état de synchro ».
- [x] Blocs : paragraphe, puces, numéros (numérotation continue, `PageWord.premiersNumeros`),
      tableau, image ; police proportionnelle intégrée (licence libre).
- [x] Portions : gras, italique, souligné, barré, couleur, surligneur (fond franc comme Android),
      cran de taille (facteurs d'Android : 0,75 / 0,87 / 1 / 1,25 / 1,5 / 1,9), taille en points
      (1 pt = 4/3 px à 100 %), exposant / indice (70 %, ligne de base décalée).
- [x] Alignement gauche, centré, droite, justifié (`alignement`).
- [x] Largeur de page 860 px au plus, centrée.
- [ ] (Reporté au branchement, FR-055, à acter par le décisionnaire) Le document des vecteurs Android s'affiche avec tout son contenu (capture jointe au journal,
      comparée à celle du téléphone).

## Notes techniques
- Références : `ui/common/TextStyleUi.kt`, `ui/editor/VueWord.kt`, `data/PageWord.kt`.

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-19 Dépile : prise en charge (widget d'éditeur autonome, branché ensuite par l'agent cœur avec FR-055).
- 2026-12-19 Dépile : livrée, en revue, commit 24374a1.
  - Widget autonome `redaction::EditeurPage` (`page.rs`) : `ouvrir(&Item, &Trousseau)` (`None`
    coffre fermé), `afficher(ui, &Theme, &mut Images, dossier)`, `modifiee`, `blocs`,
    `marquer_enregistree`, `definir_synchro`, `definir_titre`, `proprietaire`, `redaction_mut`.
    **À brancher par l'agent cœur** dans la colonne des pages (FR-055) ; rien n'est encore
    visible dans l'application.
  - Même `Redaction` que les notes rapides (`Redaction::en_page`), seul le rendu change
    (`vue_page.rs`) : police proportionnelle embarquée par egui (Ubuntu Light, licence Ubuntu
    Font Licence ; italique incliné, gras par second passage), crans d'Android sur 16 px, taille
    en points (4/3 px), exposant / indice à 70 % en haut / en bas de la rangée, surligneur franc
    (celui de FR-033), alignements (`halign` / `justify`), puces et numéros continus, page de
    860 px au plus centrée (marges 40 px), en-tête titre 28 px gras + « 17 décembre 2026 ·
    modifiée à 14:05 · état », légende des images sous l'image, tableaux de FR-036, fond
    `fondEdition`.
  - Performance (FR-032) : le cache garde maintenant une hauteur en pixels par ligne (un
    multiple de 22 px en mode rapide) ; seules les lignes visibles sont mises en page (test sur
    20 000 lignes).
  - Tests : `vue_page` (tailles d'Android, points, exposant / indice, alignement, date) et
    `page` (en-tête et page centrée / fenêtre étroite, tailles variables et numérotation
    continue, lignes visibles seules, tableau + image + légende, **document Android des
    vecteurs entièrement affiché** : texte, listes, cellules, légendes).
  - **Non fait** : la capture comparée à celle du téléphone (dernier critère) demande le
    branchement de FR-055 ; à joindre une fois la page visible dans l'application.
  - Au passage : `#[cfg_attr(not(test), allow(dead_code))]` retiré de `redaction::retour_ligne`
    (utilisée par l'application depuis 68730fd).
- 2026-12-19 Review : ACCEPTÉE — rejoué à ab37aa2 (worktree propre) : fmt, clippy -D warnings, `cargo test --workspace` verts (note36-app 336, note36-core 505, note36-sync 95, note36-ia 94). Même `Redaction` que les notes rapides (`en_page`), seul le rendu change (`vue_page.rs`) ; mode rapide inchangé (hauteurs en pixels, mêmes tests passés à `rangees()`) ; seules les lignes visibles sont mises en page (test sur 20 000 lignes) ; images par `Images::afficher` (D-025), légende sous l'image ; tailles d'Android, points, exposant / indice, alignements, page de 860 px centrée et en-tête testés ; document Android des vecteurs entièrement affiché (test). Ajouté en revue : test `note_protegee_coffre_ferme_jamais_ouverte` (`ouvrir` rend `None` coffre fermé). Dernier critère (capture comparée à celle du téléphone) non fait : il demande le branchement de FR-055, à y reporter par le décisionnaire. Pour le branchement : `blocs()` rend le contenu en clair d'une note protégée, à réécrire par `Trousseau::preparer_ecriture` (FR-058 s'en charge par `VersionRapide`).
