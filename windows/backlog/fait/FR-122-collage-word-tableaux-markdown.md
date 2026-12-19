# FR-122 — Collage depuis Word, rendu des tableaux, import Markdown
- Priorité : P1 · Jalon : M5 · Crates : note36-app, note36-core, note36-ia · Dépend de : FR-059, FR-062, FR-067
- Taille : M

## Besoin
Essai à l'écran du 2026-12-19 (release 1438e98, données inventées). Défauts constatés :

1. **Collage depuis Word (vue complète) devenu un tableau** : un document Word (titre en gras,
   phrase avec « italique » en italique et « gras » en gras, liste à puces « Farine », « Sucre »,
   puis « Fin. ») collé par Ctrl+V dans une page donne **un tableau** de 2 colonnes (les
   tabulations de la liste Word ont déclenché le collage « texte tabulé → tableau ») ; gras,
   italique et liste perdus. Le presse-papiers contenait `HTML Format` (CF_HTML), `Rich Text
   Format`, `UnicodeText`. Le contenu exact copié par Word est enregistré pour les tests :
   `<dossier d'essai>\presse-papiers\word-html.txt` (CF_HTML complet) et
   `word-rtf.txt` — à réduire en fixture **sans aucune donnée personnelle** (garder seulement
   le fragment du document d'essai ; vérifier qu'aucun nom de compte, chemin ou métadonnée
   d'auteur n'entre dans le dépôt). Attendu : le HTML de Word est préféré au texte ; titre gras,
   italique, gras gardés ; la liste Word (`mso-list`, `<p class=MsoListParagraph…>` avec puce
   dans un commentaire conditionnel) devient un bloc à puces ; le texte tabulé → tableau ne
   s'applique que quand il n'y a pas de HTML utilisable.
2. **Cellules qui coupent leur texte** : dans ce tableau, « Un texte avec de l'italique et du
   gras. » est coupé à « …et du gr » sans retour à la ligne ni moyen de le voir. Le texte
   d'une cellule doit passer à la ligne (ou la colonne s'élargir jusqu'à une limite puis passer
   à la ligne), comme Android.
3. **Accent des capitales coupé dans les tableaux** : l'en-tête « Étape » s'affiche « Etape »
   (l'accent de É est rogné en haut de la cellule). Vérifier É, À, Ç, Ê et les jambages (g, p)
   en en-tête et en cellule normale, avec Consolas et avec Hack.
4. **Import Markdown (connecteur IA `format: "markdown"`, et import de fichier `.md`)** :
   - `**gras**`, `__gras__`, `*italique*`, `_italique_` dans un **élément de liste** restent
     écrits avec leurs marques (« Préchauffer le four à **200 °C**. ») ;
   - dans un paragraphe, `**…**` est seulement retiré, jamais mis en gras ; `*…*` n'est pas géré ;
   - les sous-titres `## …` deviennent un paragraphe ordinaire, sans mise en forme.
   Attendu : emphase convertie en vraies portions de style (gras, italique) dans les
   paragraphes **et** les listes, sous-titres `##`/`###` en paragraphe tout en gras (comme un
   titre T2/T3 d'Android : voir comment Android représente un titre dans `StyleSpan` et faire
   pareil, pour que la note s'affiche bien sur le téléphone) ; `*` seul en début de ligne reste
   une puce. Mettre à jour `docs/CONNECTEURS-IA.md` pour dire exactement ce qui est interprété.
   L'import Windows peut faire mieux qu'Android (le résultat reste des blocs et portions
   standard) : le noter dans la fiche et dans `docs/ARCHITECTURE.md`.

## Critères d'acceptation
- [x] 1 à 4 corrigés, chacun avec un test qui échoue sur l'ancien code (fixture Word réduite et
      anonymisée pour 1).
- [x] Le collage depuis une page web (HTML simple) reste correct ; le collage de texte tabulé
      sans HTML donne toujours un tableau.
- [x] `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`,
      `cargo test --workspace` verts.

## Journal
- 2026-12-19 Décisionnaire : créée après l'essai à l'écran avec l'utilisateur.
- 2026-12-19 Dépile : livrée — commit f0b8b3d. Causes et corrections :
  1. **Collage Word en tableau** : dans `traiter` (`Event::Paste`), `coller_un_tableau` passait
     **avant** le HTML ; le texte brut de Word (« -\tFarine ») est une grille pour
     `copie_tableau::depuis_texte`, d'où un tableau, et le HTML n'était jamais lu. Corrigé à la
     racine : `coller_un_tableau` refuse quand le presse-papiers porte pour ce texte un HTML
     utilisable **sans `<table>`** (`html::html_sans_tableau`) ; un tableur (HTML avec
     `<table>`) ou un texte tabulé sans HTML donnent toujours un tableau. Même le HTML lu,
     la liste se serait perdue : `importer` gardait la puce « - » comme texte. Les listes
     (`<ul>` / `<ol>`, paragraphes `mso-list` dont la marque est dans `mso-list:Ignore`)
     deviennent des lignes à puces / numérotées (`Collage::genres`, posées par
     `inserer_mis_en_forme` via `basculer_liste`) ; la comparaison avec le texte brut
     (`redonne_le_texte`) compte les lettres et chiffres, marques de Word comprises. Par
     prudence, le HTML est lu en octets bruts (`clipboard-win`, déjà dépendance) : coupé au
     premier NUL, UTF-8 tolérant, fragment repéré par ses commentaires, à défaut par
     l'en-tête (arboard rejetait tout le HTML si la zone mémoire dépassait le NUL). Page web :
     inchangée et couverte (test de `html.rs` et collage en page).
  2. **Cellules coupées** : rangées de hauteur fixe (20 px) et texte jamais replié, coupé au
     bord de la cellule. Le texte se replie dans sa colonne (`job_cellule(…, largeur)`), la
     rangée grandit d'un interligne par ligne repliée (`Grille::hauts`, `rangees_de_texte`
     imite le repli d'egui sur la chasse fixe), saisie multiligne sans saut de ligne.
  3. **Accent rogné** : la mise en page imposait une hauteur de ligne de 20 px ; egui pose
     alors le haut des glyphes au bord haut de la ligne, et l'accent de « É » (Consolas)
     dépassait de la cellule, coupée par son rectangle. Texte mis en page à sa hauteur
     naturelle et centré (`origine_texte`), petite marge de coupe verticale.
  4. **Markdown** : `importer_markdown` (portage d'Android) ne lisait pas l'emphase (`**` /
     `__` seulement retirés des paragraphes) et réduisait `##` à du texte. Nouveau
     `markdown/emphase.rs` (gras, italique, gras italique, barré → portions) appliqué aux
     paragraphes, listes et titres ; `#` / `##` / `###` → `bloc_de_titre` : paragraphe à part
     tout en gras avec `taillePt` 20 / 16 / 14, exactement un titre T1 / T2 / T3 d'Android
     (D-002 ; Android n'a pas de type « titre », son ruban pose `bold` + `taillePt` dans
     `StyleSpan`). Le connecteur IA met son titre de tête en T1. **L'import Windows fait mieux
     qu'Android** (noté dans `ARCHITECTURE.md`) ; `CONNECTEURS-IA.md` dit exactement ce qui est
     interprété.
  Tests : `markdown::emphase` (2), `import::emphase_et_sous_titres_en_vraies_portions`,
  `import::markdown_enrichi_relu_a_l_identique`, `titre_sous_titres_et_emphase` et
  `signature_seulement_en_tete` revus, `outils_ecriture::decoupage_en_blocs` étendu ;
  `html::coller_le_document_word_de_l_essai` (fixture `redaction/essais/word-recette.html`,
  sans chemin ni nom de compte), `coller_depuis_une_page_web` étendu,
  `tableau_page::document_word_colle_par_son_html_et_non_en_tableau` (Word, tableur, page
  web) ; `tableau::repli_du_texte_comme_egui`, `tableau::texte_des_cellules_replie_et_entier`
  (encre de chaque cellule dans son rectangle, Hack et Consolas, zoom 100 % et 150 %, page et
  mode rapide). Vérifié : le test Word échoue sans la correction 1, le test des cellules
  échoue avec l'ancienne hauteur de ligne. fmt, clippy `-D warnings`, tests et
  `cargo build --release --workspace` verts sur mes fichiers (au moment de la livraison, 4
  tests de `vue_complete/tests_saisie.rs`, chantier FR-121 non commité, échouent : hors de
  cette fiche).
  À vérifier à l'écran : coller le document Word d'essai (titre gras, italique, gras, liste à
  puces) ; coller une plage Excel (toujours un tableau) ; une phrase longue dans une cellule
  (repli, rangée plus haute, saisie qui se replie aussi) ; « Étape », « Ça », « Êgjpq » en
  en-tête avec Consolas et Hack ; un `.md` avec `## Titre` et `**gras**` dans une liste,
  puis la note sur le téléphone (titre T2 reconnu par le ruban).
- 2026-12-19 Review : ACCEPTÉE avec corrections (commit 8af94b0) — rejoué à HEAD : fmt, clippy
  `-D warnings`, tests deux fois, build release verts ; f0b8b3d compile et passe ses tests seul.
  Corrigé : (1) le champ de cellule devenu multiligne gardait les sauts de ligne d'un texte collé
  sans tabulation (régression, test qui échoue avant) → espaces, comme l'ancien champ d'une
  ligne ; (2) test de robustesse CF_HTML (décalages faux / à l'envers / au milieu d'un caractère,
  en-tête sans nombres, UTF-8 invalide, 4 Mo) — aucune panique, `str::get` partout ; (3) fixture :
  lien `File-List` (chemin d'un dossier utilisateur fictif) retiré pour que le contrôle vie privée de
  `maintien.md` passe ; aucun nom, compte ni chemin réel dedans ; (4) chemin du poste retiré de
  cette fiche. Vérifié : titres 20 / 16 / 14 pt en gras = D-002 (Android n'a que `bold` +
  `taillePt`) ; repli sans boucle (un seul passage, coupure forcée au caractère), cellules vides
  à une ligne. Limites notées dans ARCHITECTURE : l'export Markdown enrichi perd la taille d'un
  titre (relu en simple gras) et deux styles accolés sans blanc (`**ab*****cd***`) ne se
  relisent pas ; un émoji plus large que la chasse fixe peut sous-estimer la hauteur d'une
  rangée ; un texte tabulé copié d'un logiciel qui pose un HTML sans `<table>` (éditeur de code)
  se colle désormais en texte, comme le veut la fiche.
