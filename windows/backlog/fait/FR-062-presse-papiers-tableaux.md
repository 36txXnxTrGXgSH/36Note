# FR-062 — Copier-coller de cellules : texte tabulé et HTML Windows
- Priorité : P2
- Jalon : M3 · Crates : note36-app · Dépend de : FR-061
- Taille : M

## Besoin
« Copier-coller de cellules, texte tabulé + HTML Windows dans le presse-papiers » (cahier § 1.4),
pour échanger avec Excel, LibreOffice et les pages web.

## Critères d'acceptation
- [x] Copier une sélection de cellules : texte tabulé (`\t`, `\r\n`, guillemets pour les cellules
      à retour à la ligne) **et** CF_HTML (en-tête `Version`, `StartHTML`, `EndHTML`,
      `StartFragment`, `EndFragment` aux décalages exacts) contenant un `<table>` avec les couleurs.
- [x] Coller dans un tableau : grille posée à partir de la cellule visée, tableau agrandi au besoin,
      couleur de chaque cellule source ramenée à la teinte la plus proche de la palette, cellule
      source sans couleur efface la couleur existante (règles de `WebApi.coller`) ; bornes.
- [x] Coller un tableau hors d'un tableau → nouveau bloc TABLE.
- [x] Tests : décalages CF_HTML vérifiés, analyse d'un fragment Excel **inventé**, texte tabulé avec
      guillemets et retours.
- [x] Presse-papiers par une crate sans `unsafe` dans notre code (`arboard` ou `clipboard-win`).

## Notes techniques
- Références : `data/CopieTableau.kt`, `data/exchange/CsvSupport.kt`, `data/exchange/HtmlSupport.kt`,
  `web/WebApi.kt` (`coller`).

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-19 Dépile : prise en charge.
- 2026-12-19 Dépile : livrée. Cœur : `note36-core::copie_tableau` (portage de
  `CopieTableau.kt` et de `WebApi.coller` : `extraire`, `vers_texte`, `vers_html`,
  `depuis_texte`, `coller` avec `RefusCollage`, `styler_cellules`) et ses tests (5).
  Application : copier / couper des cellules → texte tabulé `\r\n` + CF_HTML ; l'enveloppe est
  écrite par nous (`html::envelopper_cf_html`, décalages en octets sur 10 chiffres) et posée par
  `clipboard-win` 5.5 (dépendance directe nouvelle, citée par la fiche, déjà présente dans le
  verrou par arboard, Windows seulement, aucun `unsafe` chez nous) : arboard calcule sa propre
  enveloppe, qu'on ne pouvait pas vérifier. Coller : `<table>` du HTML (`importer_tableau` :
  rangées Excel sans `<table>`, `<br>`, couleur → `teinte_proche`) s'il a la forme du texte,
  sinon texte tabulé ; grille posée depuis la cellule visée (cellules choisies ou saisie),
  tableau agrandi, cellule sans couleur = couleur retirée, bornes refusées avec le message des
  bornes ; hors d'un tableau, un texte à tabulations devient un tableau sans en-tête (règle de
  `VueWord`). Tests : `html::tests::enveloppe_cf_html_aux_decalages_exacts`,
  `tableau_colle_depuis_un_tableur` (fragment Excel inventé + aller-retour),
  `copie_tableau::tests::texte_tabule_avec_guillemets_et_retours`,
  `tableau_page::tests::copier_coller_des_cellules`, `grille_collee_hors_d_un_tableau_devient_un_tableau`.
- 2026-12-19 Dépile : commit a872189.
- 2026-12-19 Review : ACCEPTÉE avec une correction de revue — rejoué sur a872189 (fmt, clippy,
  test --workspace verts). CF_HTML : décalages en octets sur 10 chiffres vérifiés par le test
  (« é » compté deux fois), relecture par `str::get` (jamais de panique sur un décalage hors
  frontière) ; `clipboard-win` déjà dans le verrou (aucune version en double), aucun `unsafe`
  chez nous ; HTML collé confronté à la forme du texte avant d'être cru. **Défaut corrigé**
  (perte de données) : `copie_tableau::coller` lisait la largeur sur la première ligne et
  `resize` raccourcissait les lignes plus longues d'un tableau irrégulier (fichier d'une autre
  version ou retouché) : coller « x » en A1 de [[a],[b,c,d]] donnait [[x],[b]]. Largeur prise
  sur la plus longue ligne + test `coller_dans_un_tableau_irregulier_ne_perd_aucune_cellule`.
  Le même défaut existe côté Android (`WebApi.coller`, `colCount` de la première ligne) : à
  signaler au décisionnaire (aucun tableau irrégulier n'est fabriqué par les deux applications).
  Mineur : l'enveloppe CF_HTML est posée sans NUL final (Excel et LibreOffice s'en passent).
