# FR-067 — Import Markdown et texte
- Priorité : P2
- Jalon : M3 · Crates : note36-core · Dépend de : FR-001, FR-011
- Taille : S

## Besoin
Importer un `.md` ou un `.txt` en note structurée, comme Android.

## Critères d'acceptation
- [x] Portage de `data/exchange/MarkdownImporter.kt` : titre, paragraphes, puces, numéros, tableaux,
      selon les mêmes règles ; `.txt` → paragraphes.
- [x] Le découpage de FR-022 (connecteur) est remplacé par celui-ci (même résultat pour les cas
      simples, tests conservés).
- [x] Tests portés des cas Markdown de `ExchangeFormatsTest` (Android).
- [x] L'import de FR-048 l'utilise. (FR-048 pas encore faite : point d'entrée prêt,
      `markdown::note_depuis_texte`.) *(FR-048 faite : `onglets/echanges.rs` appelle
      `markdown::note_depuis_texte` ; case cochée par Maintien.)*

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-18 Dépile : livrée — `note36-core::markdown::{importer_markdown, note_depuis_texte,
  NoteLue}` (module `markdown/import.rs`) : portage exact de `MarkdownImporter.parse`
  (expressions régulières réécrites avec la sémantique Java) et de la partie texte de
  `ImportRouter.routeText` (BOM, titre tiré du nom de fichier). `.txt` : mêmes règles
  qu'Android (texte sans marques → paragraphes). `note36-ia::outils_ecriture::decouper` s'appuie
  dessus (titre `# …` de tête gardé en paragraphe), test de FR-022 conservé et complété. 11
  tests (cas Markdown d'`ExchangeFormatsTest` : aller-retour, Google Keep collé, texte vide ;
  plus chaque règle). Dernier critère (FR-048) laissé à FR-048. Commit « FR-067 : Import
  Markdown et texte ».
- 2026-12-19 Review : ACCEPTÉE — rejoué sur d9183c8 (worktree propre) : fmt, clippy et tests verts. Comparaison ligne à ligne avec `MarkdownImporter.kt` et `ImportRouter.routeText` (dépôt Android, lecture seule) : même ordre des cas (ligne vide, signature en tête, titre `# ` tant qu'aucun bloc, tableau, puce, numéro, paragraphe), mêmes fermetures de blocs, `\s`/`\d`/`.` de Java fidèles (blancs ASCII, fins de ligne `\u{85}`/`\u{2028}`/`\u{2029}`), découpe des cellules sur `|` non échappé avec cellules vides de queue gardées (`Regex.split` de Kotlin), en-tête dès deux lignes, `^#{1,6}\s+` et `**`/`__` retirés, filtre final des paragraphes vides ; BOM, texte vide → rien, aucun bloc → rien, titre de repli = nom sans dernière extension. Dernier critère (FR-048) : transféré, FR-048 renvoie déjà à FR-067. Mineurs : les `trim` de Kotlin (`isWhitespace`) et de Rust (White_Space Unicode) diffèrent sur U+001C–U+001F et U+0085 — le commentaire du module dit le contraire alors que `operations::blanc_kotlin` existe ; `decouper` du connecteur (`creer_note`, `ajouter_a_la_note`) retire désormais `**`, `__`, les `#` de tête et l'indentation du texte de l'IA (`__init__` → `init`) sans que `docs/CONNECTEURS-IA.md` le dise (tableaux non plus) — à documenter.
- 2026-12-19 Dépile : à-côté de revue — l'import Markdown retire les blancs avec
  `operations::blanc_kotlin` (`Char.isWhitespace` : U+001C–U+001F compris, U+0085 exclu) au lieu
  de `str::trim` ; test de parité `blancs_comme_kotlin`. Livré avec le commit de FR-103.
