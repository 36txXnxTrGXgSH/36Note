# FR-033 — Rendu des mises en forme dans la zone de rédaction
- Priorité : P1
- Jalon : M2 · Crates : note36-app · Dépend de : FR-026, FR-032
- Taille : M

## Besoin
Le texte est rendu par le `layouter` d'egui à partir des `StyleSpan` (cahier § 5), recalé à chaque
frappe comme `TextStyles.remap`.

## Critères d'acceptation
- [x] Chaque ligne devient un `LayoutJob` : gras, italique (police italique intégrée), souligné,
      barré, couleur (palette des 29), surligneur (fond, couleur de texte sombre `#1B1D21` quand le
      surligneur n'a pas de couleur de texte, comme Android).
- [x] Mode rapide = taille fixe : tailles (`sizeStep`, `taillePt`), exposant/indice et alignement
      sont **conservés** mais rendus à la taille normale (lignes de 22 px) ; un titre T1–T3 s'affiche
      en gras (maquette, ligne 1).
- [x] Puces « • » et numéros « n. » dessinés en tête de ligne (numérotation continue,
      `PageWord.premiersNumeros`), hors du texte.
- [x] À chaque frappe les portions du bloc sont recalées : test « taper un mot devant un mot en gras
      laisse le mot en gras et le nouveau mot normal ».
- [x] Liens détectés avec le motif de `ui/common/LinkText.kt` (http(s), www., courriel, téléphone
      strict) : soulignés en couleur `lien` ; Ctrl+clic ouvre l'adresse dans le navigateur par
      défaut (l'application elle-même ne se connecte à rien) ; infobulle « Ctrl+clic pour ouvrir ».
- [x] Tests sur la construction des `LayoutJob` : portions chevauchantes, portions hors bornes
      ignorées, conversion UTF-16 avec émojis.

## Notes techniques
- Références : `ui/common/TextStyleUi.kt` (`toSpanStyle`, `sizeScaleFor`), `ui/common/LinkText.kt`.

## Retour de revue (2026-12-17)
Refusée sur un seul point : **D-027** (décidée après la livraison, rattachée à cette fiche) n'est
pas appliquée par a4f4da7 — gras et italique restent synthétiques (inclinaison d'egui, second
passage décalé de 0,6 px) au lieu de Consolas chargée depuis `%WINDIR%\Fonts` (`consola`,
`consolab`, `consolai`, `consolaz`) avec repli sur Hack si un fichier manque, et le test des
22 ± 0,5 px doit passer avec les deux polices. Un travail en cours sur
`redaction/polices.rs` (non commité) semble le faire : à livrer avec ses tests (chargement,
repli, hauteur de rangée avec chaque police).

Le reste est bon et n'est pas à refaire : `LayoutJob` par ligne d'après les `StyleSpan` (ordre
de `SpanStyle.merge`, couleur sombre `#1B1D21` du surligneur sans couleur, souligné/barré),
taille fixe en mode rapide, puces et numéros hors du texte, recalage à la frappe testé, bornes
UTF-16 avec émojis (paire coupée) et portions hors bornes ignorées, liens au motif de
`LinkText.kt` (retour arrière du moteur reproduit pour web, courriel, téléphone strict), Ctrl+clic
limité à `https://`, `http://`, `mailto:`, `tel:`. Clippy et tests du workspace verts.

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-17 Dépile : prise en charge.
- 2026-12-17 Dépile : livré pour revue (commit a4f4da7).
  - `redaction/mise_en_forme.rs` : `LayoutJob` par ligne d'après les `StyleSpan` (portions
    appliquées dans l'ordre, la dernière l'emporte pour ce qu'elle fixe, comme `SpanStyle.merge`) ;
    couleur (palette des 29), surligneur (palette à 85 %, texte `#1B1D21` = nouvelle constante
    `theme::TEXTE_SURLIGNE` quand il n'a pas de couleur), souligné, barré. Tailles, exposant /
    indice, alignement conservés, rendus à la taille normale ; titre T1–T3 en gras.
  - **Italique et gras synthétiques**, faute de fichiers de police : italique = inclinaison
    d'egui, gras = second passage décalé de 0,6 px. Le critère dit « police italique intégrée » :
    à trancher par la coordination — embarquer Hack Italic / Bold (MIT, à télécharger, je ne l'ai
    pas fait sans accord) ou JetBrains Mono (OFL), sinon accepter le synthétique.
  - Puces « • » et numéros « n. » dessinés devant le texte, hors du texte (numérotation continue).
  - Recalage à la frappe : par `lignes::Document` (`styles::decaler`, FR-029) ; test
    `taper_un_mot_devant_un_mot_en_gras` (portions et passage gras à l'écran).
  - `redaction/liens.rs` : motif de `LinkText.kt` déroulé à la main (pas de crate regex) ;
    soulignés en couleur `lien`, infobulle « Ctrl+clic pour ouvrir », Ctrl+clic →
    `Context::open_url` (`https://` / `mailto:` / `tel:`), le système ouvre l'adresse.
  - Tests : portions chevauchantes, ordre des portions, surligneur, portions hors bornes et vides,
    UTF-16 avec émojis (dont une borne au milieu d'un émoji), tailles rendues en 14 / 22, liens
    (web, courriel, téléphone strict, dates refusées), Ctrl+clic, puces et numéros.
  - Non testé sans fenêtre : l'apparition de l'infobulle (délai d'egui).
- 2026-12-17 Review : REFUSÉE — D-027 non appliquée (polices Consolas de Windows avec repli sur
  Hack) ; le reste est conforme et testé.
- 2026-12-17 Dépile : D-027 appliquée, de nouveau en revue. `redaction/polices.rs` charge Consolas
  (`consola`, `consolab`, `consolai`, `consolaz`) depuis `%WINDIR%\Fonts` au démarrage (rien de
  téléchargé ni d'embarqué) ; vrais gras, italique et gras italique, plus de second passage ni
  d'inclinaison. Si un des quatre fichiers manque : repli entier sur Hack + synthétique (jamais de
  mélange, les chasses diffèrent). Choix rangé dans le contexte egui, valable pour toute zone de
  rédaction (onglets FR-030 compris). Tests : rangée de 22 ± 0,5 px avec Hack et avec les quatre
  styles de Consolas, même chasse dans les quatre styles, Consolas bien employée, repli si
  absente, rendu du gras italique sans passage synthétique. Démarrage (debug) : première image
  en 260 à 350 ms avec Consolas, 235 à 260 ms sans.
- 2026-12-18 Review : ACCEPTÉE — D-027 appliquée : `redaction/polices.rs` lit consola, consolab,
  consolai, consolaz dans `%WINDIR%\Fonts` (à défaut `%SystemRoot%`), rien d'embarqué ni de
  téléchargé, aucun chemin du poste ; un fichier manque → repli entier sur Hack ; rangée de
  22 ± 0,5 px vérifiée avec Hack et les quatre styles de Consolas (test exécuté ici, Consolas
  présente), même chasse dans les quatre styles. 696 tests verts.
