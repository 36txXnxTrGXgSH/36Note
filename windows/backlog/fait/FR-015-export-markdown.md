# FR-015 — Export Markdown
- Priorité : P1
- Jalon : M1 · Crates : note36-core · Dépend de : FR-001
- Taille : S

## Besoin
Le Markdown sert à l'export, à `lire_note` et aux ressources `note://` du connecteur IA ; il doit
être identique à celui d'Android, avec une variante enrichie pour l'IA.

## Critères d'acceptation
- [x] `blocs_vers_markdown`, `note_vers_markdown(item, blocs, fuseau)` et
      `dossier_vers_markdown(dossier, items, blocs_de)` reproduisent `Exporter.kt` : TEXT + ligne
      vide ; BULLET « - » par ligne ; NUMBERED « 1. » renumérotée par bloc ; TABLE avec `|` échappé,
      cellule vide = espace, ligne `| --- |` après la première ligne ; IMAGE `*(image : légende)*`
      (« Image » si vide) ; en-tête `# titre` (« Note sans titre ») puis `_36Note — jj/MM/aaaa HH:mm_` ;
      dossier : dossiers d'abord puis titre en minuscules, « 📁 » devant les dossiers, niveaux `#`
      plafonnés à 6, note verrouillée « _Note protégée (non exportée)_ » ; fin = texte sans blancs
      finaux + « \n ».
- [x] Tests : sorties identiques caractère pour caractère à `tests/vecteurs/android/markdown.json`
      (FR-002), avec la date et le fuseau du vecteur.
- [x] Option `MiseEnForme::Enrichie` (pour l'IA) : `**gras**`, `*italique*`, `~~barré~~` posés
      d'après les portions ; désactivée par défaut (sortie Android).

## Notes techniques
- Référence : `data/exchange/Exporter.kt` (`blocksToMarkdown`, `noteToMarkdown`,
  `folderToMarkdown`). Les positions des portions sont en unités UTF-16 (voir FR-026).

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-13 Dépile : livrée — modules `markdown` (export Android + variante enrichie) et
  `dates` (calendrier, fuseaux) ; 12 tests (8 Markdown dont les vecteurs Android des 6 notes et
  des 3 dossiers, fermés et ouverts, identiques caractère pour caractère ; 4 dates). Choix à
  relire : le fuseau est un `Fuseau` maison (`Utc`, `Decalage`, `EuropeCentrale` = règle UE
  depuis 1996, défaut) faute de fuseau local dans la bibliothèque standard ; les variantes
  enrichies sont des fonctions `*_en(…, MiseEnForme)` à côté des fonctions Android ; type de
  bloc inconnu exporté comme un paragraphe ; cycle de dossiers protégé (Android bouclerait) ;
  l'enrichi s'applique aussi aux cellules (`cellSpans`) ; le calendrier de `magasin::fichiers` a
  rejoint `dates`. Commit « FR-015 : Export Markdown ».
- 2026-12-13 Review : ACCEPTÉE — rejoué sur 007a1a0 (clippy -D warnings, tests du
  workspace, fmt : verts). Comparé ligne à ligne à `Exporter.kt` (`blocksToMarkdown`,
  `noteToMarkdown`, `folderToMarkdown`) : mêmes séparateurs, même échappement `|`, `colCount` =
  largeur de la première ligne, tri stable dossiers d'abord puis `lowercase()` en UTF-16 ;
  sorties identiques aux 6 notes et 3 dossiers (fermés et ouverts) de `markdown.json`. Écarts
  sans enjeu notés : `char::is_whitespace` (Rust) et `isWhitespace` (Kotlin) diffèrent sur
  U+001C–U+001F et U+0085 (`ifBlank`, `trim`) ; en enrichi, deux marques accolées
  (`**a***b*`) et un `*` littéral ne sont pas échappés — à reprendre si l'IA s'y trompe
  (FR-021).
