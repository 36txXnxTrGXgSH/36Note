# FR-059 — Ruban : presse-papiers et police
- Priorité : P2
- Jalon : M3 · Crates : note36-app · Dépend de : FR-058
- Taille : M

## Besoin
Ruban façon Word, groupes Presse-papiers et Police (cahier § 1.1, maquette).

## Critères d'acceptation
- [x] Presse-papiers : Coller, Couper, Copier, Annuler, Rétablir.
- [x] Police : liste des tailles `TAILLES_POINTS` (et « Automatique »), Gras, Italique, Souligné,
      Barré, Exposant, Indice, Couleur du texte (29 couleurs + « Automatique »), Surligneur
      (29 + « Aucun »), Effacer la mise en forme (règle `cible` : sans sélection, la portion sous le
      curseur seulement).
- [x] État des boutons d'après la sélection (`style_a`, `entierement_en`) ; raccourcis Ctrl+B / I /
      U, Ctrl+Maj+= (exposant), Ctrl+= (indice).
- [x] Copier : texte brut + HTML Windows (CF_HTML) ; coller depuis Word ou une page web : texte avec
      gras, italique, souligné, couleur ramenée à la teinte la plus proche de la palette (analyse
      HTML minimale, référence `data/exchange/HtmlImporter.kt`).
- [x] Le nom de police n'existe pas dans le modèle Android : la police est fixe (indiquée, non
      choisie).

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-19 Dépile : prise en charge.
- 2026-12-19 Dépile : livré avec FR-060 (même ruban, même commit), en revue.
  - **Ruban** `redaction/ruban.rs`, dessiné par `EditeurPage::afficher` au-dessus de la page sur
    `fondRuban` (une rangée qui se replie, comme la maquette). Presse-papiers : Coller, Couper,
    Copier (grisés sans sélection), Annuler, Rétablir (d'après l'historique). Police : nom fixe
    « Ubuntu » indiqué (infobulle : le téléphone n'enregistre pas de police), liste
    « Automatique » + `TAILLES_POINTS`, Gras, Italique, Souligné, Barré, Exposant, Indice,
    couleur du texte (fenêtre des 29 teintes nommées + « Automatique »), surligneur (29 +
    « Aucun »), Effacer la mise en forme. Infobulles avec raccourci ; « — indisponible ici »
    quand un bouton est grisé.
  - **États** : `Redaction::etat_ruban()` — boutons enfoncés si toute la plage les porte
    (`entierement_en`) ; taille, couleur et surligneur lus sur la portion au début de la
    sélection ou qui touche le curseur (`style_a` / `portion_touchant`).
  - **Règles** : couleur, surligneur et taille visent la plage de Gras (sélection, sinon le mot
    sous le curseur) ; Effacer suit `cible` (sans sélection : seulement la portion sous le
    curseur ; grisé s'il n'y a rien). Une action = une étape d'annulation, la sélection reste,
    le focus revient à la page.
  - **Raccourcis** (vue complète seulement ; le mode rapide ne change pas) : Ctrl+U, Ctrl+=
    (indice), Ctrl+Maj+= (exposant ; il arrive en « + » avec Maj et est pris avant le zoom
    Ctrl++, qui reste), Ctrl+B / I déjà en place.
  - **Presse-papiers HTML** `redaction/html.rs` : copier / couper en page posent le texte brut
    et un fragment HTML (CF_HTML par `arboard`, dépendance validée par D-013 et déjà tirée
    par egui-winit dans la même version : aucun code compilé en plus, aucun `unsafe` chez
    nous). Coller en page : analyse HTML minimale et tolérante (balayage manuel comme
    `HtmlImporter.kt` ; commentaires conditionnels de Word, `<style>`, `<script>` sautés ;
    entités courantes), gras, italique, souligné, barré et couleur ramenée à la teinte la plus
    proche de la palette (le noir « windowtext » de Word et les gris ne sont pas gardés : ils
    seraient illisibles sur le fond sombre). Le HTML n'est pris que s'il redonne le texte collé
    aux blancs près ; Ctrl+Maj+V et « Coller sans mise en forme » collent brut. Le collage ne
    garde que les mises en forme du collage (rien d'hérité du texte voisin).
  - **Cœur** : `Document::appliquer_changement`, `effacer_mise_en_forme`, `cible`, `portion_a`
    (et `aligner`, FR-060).
  - Tests : cœur `ruban_appliquer_effacer_cible_et_aligner` ; `html` (Word, page web, balises
    cassées, teintes, copie HTML et aller-retour) ; `ruban` (états, taille / couleur /
    surligneur / effacement + annulation, clic sur Coller et ruban grisé) ; page (raccourcis
    et zoom, collage HTML / brut / texte étranger, copier et couper écrivent le HTML, ruban
    au-dessus de l'en-tête). Les tests n'utilisent jamais le presse-papiers du poste
    (`FAUX_PRESSE_PAPIERS`).
  - Non vérifié à la main : coller réellement depuis Word ou un navigateur (l'éditeur de page
    n'est pas encore branché dans la fenêtre, FR-055) ; à faire au branchement.
- 2026-12-19 Dépile : commit 25d9c64.
- 2026-12-19 Review : ACCEPTÉE (commit 25d9c64) — rejoué au commit f57356f dans un worktree : fmt, clippy -D warnings, tests du workspace verts ; critères vérifiés contre le code et les tests (cochés par la revue). Réutilisation de `redaction/` et des règles du cœur (`styles::appliquer`/`effacer`/`cible`/`style_a`, port de `TextStyles`) ; tailles `TAILLES_POINTS` et « Automatique » = `taille_pt(0)` comme Android ; positions converties en UTF-16 par `Document::plages` ; ruban et raccourcis limités au corps (titre D-001 hors d'atteinte) ; aucune écriture sur le fil d'interface (le ruban ne modifie que l'`Edition`, l'écriture passe par `a_ecrire`) ; `arboard` validé par D-013, tests sans le presse-papiers du poste. **Corrigé par la revue (b24d40d)** : (1) « Effacer la mise en forme » jetait les champs inconnus des portions effacées (`styles::effacer`), contraire à D-040 — ils restent désormais, test `effacer_garde_les_champs_inconnus` (recoupe FR-115) ; (2) panique au collage d'un HTML portant une couleur `#` non ASCII de 6 octets (`couleur_css`, découpe `h[0..2]` au milieu d'un caractère) — refusée, test `couleur_non_ascii_sans_panique`. Reste manuel : coller réellement depuis Word ou un navigateur, au branchement de l'éditeur (FR-055).
