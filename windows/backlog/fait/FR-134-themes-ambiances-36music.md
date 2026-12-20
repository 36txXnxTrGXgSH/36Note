# FR-134 — Plus de thèmes, sur le modèle de 36Music
- Priorité : P2 · Jalon : 0.1.2 · Crates : note36-app (theme), docs
- Taille : M

## Besoin (utilisateur, 2026-12-20)
« ajoute d'autres thèmes, inspire-toi de ce qui a été fait avec 36Music ». Aujourd'hui quatre
préréglages (Sombre, Clair, Nuit bleue, Sépia) par vue, plus des couleurs réglables.

## Modèle 36Music (à lire, sans copier de code Kotlin)
le dépôt 36Music, `docs/APPARENCE.md` et `data/Modeles.kt`
(`ThemeCouleur`, `CategoriePalette`), `ui/Theme.kt` : des **ambiances** rangées en catégories, qui
ne portent pas de couleur mais des paramètres (saturations, clarté de l'accent, écart du
secondaire), combinées à une **teinte** libre ; les couleurs sont **calculées** en visant une
**luminance relative** (pas une clarté HSL fixe), et un test mesure les contrastes de toutes les
ambiances sur tout le tour du cercle des teintes, en clair et en sombre.

## Critères d'acceptation
- [x] Les quatre préréglages actuels restent identiques (mêmes couleurs, réglages des
      utilisateurs repris sans changement).
- [x] Nouveaux thèmes : une quinzaine au moins, rangés en catégories lisibles (ex. Sombres,
      Clairs, Pastels, Néons, Nature, Contraste élevé, AMOLED noir pur), chacun en français, et
      une **teinte** au choix pour les thèmes qui s'y prêtent (barre de teintes, aperçu en direct,
      enregistré seulement à la validation).
- [x] Couleurs calculées par luminance visée ; **test** de contraste (WCAG : texte ≥ 4,5:1,
      texte secondaire et icônes ≥ 3:1, sélection et surlignage lisibles) pour chaque thème × 12
      teintes, dans les deux vues ; aucun thème livré n'échoue.
- [x] Écran « Thème et couleurs » : grille d'aperçus (vignette par thème montrant fond, ruban,
      texte, accent), par vue (complète / rapide) comme aujourd'hui ; les couleurs personnalisées
      existantes restent applicables par-dessus.
- [x] Notes rapides et vue complète, ruban (D-052), barre d'état, fenêtres de dialogue : tous
      lisibles dans chaque thème (captures de contrôle par rendu hors écran dans les tests).
- [x] `docs/` : section Apparence (modèle, liste des thèmes) ; README mis à jour.
- [x] fmt, clippy `-D warnings`, `cargo test --workspace` (avec et sans `portable`) verts.

## Journal
- 2026-12-20 Feature request : créée (demande de l'utilisateur).
- 2026-12-20 Dépile : prise en charge.
- 2026-12-20 Dépile : livrée — 23 thèmes calculés (ambiance + teinte, luminance visée,
  `theme/ambiances.rs`) en 7 catégories + les 4 d'origine inchangés à l'octet (27 au total) ;
  écran « Thème et couleurs » : grille de vignettes par catégorie et par vue, barre des teintes
  peinte avec l'accent calculé, teinte essayée en direct (fenêtre principale comprise) et
  écrite seulement à « Valider la teinte » ; Paramètres : liste par catégorie ; teinte dans
  `themes.<vue>.teinte` (champs libres, mal formée = ignorée et réécrite), oubliée au
  changement de thème. Tests : `tests_ambiances` (7 : octets des 4 d'origine, catégories,
  luminance visée, chaque thème × 12 teintes × 2 vues — 648 jeux, texte 4,5:1, icônes 3:1,
  sélection, surlignage, bandes), `tests_lisibilite` (4 : rendu hors écran de 6 écrans —
  notes rapides, vue complète, Paramètres, Corbeille, Nouveautés, Thème et couleurs — dans
  chaque thème à deux teintes, chaque texte peint mesuré sur le fond peint sous lui ;
  rastériseur logiciel, PNG avec `NOTE36_APERCUS`), écran (5). 599 tests de l'application,
  verts avec et sans `portable` ; clippy `-D warnings` vert. `docs/APPARENCE.md`, README,
  ARCHITECTURE. Commit f5d0dd5.
  Points d'attention : accent des notes rapides pris sur la teinte secondaire (teinte + écart),
  comme Sombre distingue déjà les deux vues ; le titre de l'écran devient « Thème et couleurs
  — 36Note » et le lien des Paramètres « Thème et couleurs… » ; rendu hors écran : seuil 4,5:1
  pour le texte principal, 3:1 pour le reste (les 4 d'origine ont déjà du texte atténué à
  ~3,7–4,3:1 sur la sélection et le ruban).
- 2026-12-20 Review : ACCEPTÉE — rejeu à 7f6afa3 (fmt, clippy `-D warnings` avec et sans
  `portable`, `cargo test --workspace` deux fois dans chaque configuration : 599 tests de
  l'application verts). Vérifié : réglages d'avant FR-134 repris à l'octet ; `config.json` écrit
  par FR-134 relu par la 0.1.1 (même lecture : `prereglage` gardé brut, `teinte` dans `extra`) →
  Sombre et un avertissement, nom et teinte réécrits tels quels ; `config.json` hors synchro
  (seuls les `Item` voyagent) ; teinte écrite seulement à « Valider ». Mesuré sur les 360
  teintes × 2 vues : aucun défaut ; texte secondaire ≥ 4,77:1 et liens ≥ 5,15:1 sur toutes les
  surfaces (sélection comprise), texte atténué ≥ 3,47:1 sur sélection et survol, curseur (couleur
  du texte) ≥ 12:1 sur la ligne courante — tous au moins égaux aux thèmes d'origine. Corrigé par
  la revue (tests échouant avant) : teinte non finie → 0° (NaN donnait du magenta illisible) ;
  relecture de `config.json` pendant un essai : l'aperçu reste montré, et l'essai est abandonné
  si le thème a changé ailleurs (sinon « Valider » l'aurait écrit pour le nouveau thème) ;
  vignettes en cache par vue (23 thèmes = ~2 ms par image en version optimisée). Durci : seuil
  4,5:1 pour le texte secondaire (et les liens des thèmes calculés) dans le rendu hors écran et
  sur les 360 teintes ; nouveaux tests : 360 teintes, dichotomie au demi-degré, valeurs absurdes,
  teinte mal formée, thème inconnu. 606 tests de l'application. D-059 écrite ; chemin du poste
  retiré de la fiche (motif `.vie-privee` vide sur l'arbre suivi). Restes : barre des teintes
  recalculée à chaque image (72 accents, ~0,2 ms) ; « Amélioré » des Nouveautés à 4,3:1 en
  Clair et Sépia (thèmes d'origine, antérieur) ; pastilles aux 29 couleurs Android non
  garanties sur chaque fond (choix de l'utilisateur, comme avant).
