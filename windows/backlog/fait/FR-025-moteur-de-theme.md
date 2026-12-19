# FR-025 — Moteur de thème (couleurs par interface)
- Priorité : P1
- Jalon : M2 · Crates : note36-app · Dépend de : FR-010, FR-018
- Taille : M

## Besoin
Chaque interface (complète, rapide) a son thème, à préréglages et à couleurs modifiables (cahier
§ 1.3). Le moteur vient **tôt** pour que tous les écrans prennent leurs couleurs du thème dès le
départ ; l'écran de réglage viendra en M5 (FR-090).

## Critères d'acceptation
- [x] Module `theme` : structure `Theme` de jetons nommés, chacun une couleur : `fond`,
      `fondPanneau`, `fondBarreTitre`, `fondBarreEtat`, `texte`, `texteSecondaire`, `texteAttenue`,
      `accent`, `accentTexte`, `selection`, `ligneCourante`, `margeFond`, `margeTexte`,
      `margeTexteCourant`, `bordure`, `survol`, `ongletActif`, `ongletInactifTexte`, `lien`,
      `succes`, `avertissement`, `erreur` (liste figée dans le code, libellés français prévus pour
      FR-090).
- [x] Quatre préréglages : **Sombre** (défaut, valeurs de la maquette : fond `#1c1f26`, barre de
      titre `#101217`, marge `#181b21`, bordure `#2b303b`, texte `#e8eaf0`, secondaire `#8b92a3`,
      ligne courante `#232836`, numéros `#7f8798`, accent vue complète `#aab8ff`, accent notes
      rapides `#f2c96b`, lien `#90caf9`, succès `#81c784`), **Clair**, **Nuit bleue**, **Sépia**.
- [x] Configuration dans `config.json` : `themes.complete` et `themes.rapide` = `{prereglage,
      surcharges: {jeton: "#rrggbb"}}` ; jeton inconnu conservé mais ignoré ; couleur mal formée
      ignorée avec avertissement.
- [x] `theme_effectif(interface)` = préréglage + surcharges ; `appliquer(&Theme, &egui::Context)`
      règle les `Visuals` d'egui (fonds, sélection, liens, widgets).
- [x] Les écrans lisent leurs couleurs **uniquement** du thème : en dehors du module `theme`, aucune
      couleur littérale (`Color32::from_rgb`, `from_hex`…) — vérifié par un test qui parcourt les
      sources de `note36-app` (exception : la palette des 29 couleurs).
- [x] `contraste(a, b)` selon WCAG 2.1 : test noir/blanc = 21,0 ± 0,01 ; `#777777` sur blanc ≈ 4,48.
      `avertissements(&Theme)` liste les paires sous 4,5:1 (texte/fond, texteSecondaire/fond,
      texte/selection, margeTexte/margeFond, lien/fond, texte/fondPanneau).
- [x] Test : les quatre préréglages n'ont aucun avertissement sur ces paires.
- [x] Changer de thème s'applique à l'image suivante, sans redémarrage ; un `config.json` modifié
      par l'autre fenêtre (FR-009) recharge le thème en ≤ 1 s.
- [x] Palette des 29 couleurs des notes (`ui/theme/Theme.kt`, `Palette.accents`, mêmes index)
      exposée par `palette(index)` (hors bornes → index 0).

## Notes techniques
- Les valeurs exactes de Clair, Nuit bleue et Sépia sont à proposer par Dépile (contrastes
  vérifiés par le test) ; maquette interne, non publiée.
- Reprendre les couleurs codées en dur de FR-019.

## Réalisation
- Module `crates/note36-app/src/theme/` : `jetons.rs` (`Jeton`, `Theme`, `#rrggbb`),
  `prereglages.rs`, `reglages.rs` (`config.json`), `appliquer.rs` (`Visuals`), `contraste.rs`,
  `palette.rs`, `courant.rs` (`Themes` : thème effectif par interface, appliqué seulement s'il
  change), `tests.rs` ; `veille.rs` (veille de `config.json`). `couleurs.rs` supprimé : la barre
  de titre, le liseré, le fond et la vue prennent leurs couleurs du thème de l'interface
  affichée ; une bascule change de thème à l'image suivante.
- `config.json` : **aucune modification de `note36-core`** — `Config::themes` (valeur JSON
  brute, prévue par FR-010) est structurée côté application par `ReglagesThemes`
  (`#[serde(default)]`, champs inconnus gardés). Les surcharges sont gardées en valeurs JSON
  brutes : une couleur mal formée ou un jeton inconnu sont réécrits tels quels.
- Valeurs : Sombre = maquette, déclinée par interface (fond `#15171c` / `#1c1f26`, panneaux
  `#12141a` / `#1a1d24`, accent `#aab8ff` / `#f2c96b`, barre d'état `#101217` / `#181b21`).
  **Écart avec la fiche** : texte secondaire `#a7adbb` (valeur du décisionnaire et de la
  maquette pour les icônes et les états) ; `#8b92a3` de la fiche devient `texteAttenue`.
  Clair, Nuit bleue, Sépia proposés par Dépile (tous les contrastes surveillés ≥ 4,5:1, et
  aussi texte atténué, texte sur l'accent, onglets inactifs sur la barre de titre).
- Rechargement ≤ 1 s : fil de veille (taille + date, toutes les 250 ms) qui réveille egui ;
  indépendant de FR-009 (qui pourra le remplacer). L'application ouvre désormais le `Magasin`
  au lancement ; sans magasin, thème Sombre.
- Avertissements (préréglage inconnu, couleur mal formée, contraste) écrits sur la sortie
  d'erreur en attendant l'écran de réglage (FR-090) ; libellés français prêts
  (« ⚠ Contraste 2,3:1 — sous le minimum conseillé de 4,5:1 (Texte secondaire sur fond) »).
- Le module garde `#![cfg_attr(not(test), allow(dead_code))]` : palette, contraste et
  surcharges ne sont pas encore tous raccordés (FR-036, FR-053, FR-090) ; les tests les
  couvrent.
- Tests (+18, 65 dans `note36-app`) : liste figée des jetons, indexation, `#rrggbb`, valeurs
  de la maquette, contraste noir/blanc 21,0 et `#777777`/blanc 4,48, aucun avertissement dans
  les 4 × 2 préréglages, message d'avertissement, configuration par interface (surcharge,
  jeton inconnu, couleur mal formée, champs inconnus réécrits), configuration absente ou
  illisible, persistance dans `config.json` par le magasin (autres réglages gardés),
  `appliquer` d'un thème puis d'un autre à l'image suivante, palette (29, index, hors bornes),
  aucune couleur littérale hors du module, veille vue en < 1 s, thème changé par un autre
  magasin et relu en < 1 s.

## À vérifier à la main (Review)
- Aspect des quatre préréglages à l'écran (l'agent n'a pas pu capturer la fenêtre) : écrire
  par exemple `{"themes":{"rapide":{"prereglage":"sepia"}}}` dans le `config.json` d'un dossier
  `NOTE36_DONNEES` de test, la fenêtre ouverte change de couleurs en moins d'une seconde.

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-13 Dépile : livrée — module `theme` (22 jetons, 4 préréglages déclinés par interface,
  `config.json` via `Config::themes` sans toucher au cœur, `appliquer`, contraste WCAG, palette
  des 29 couleurs), veille de `config.json` (≤ 1 s), plus aucune couleur littérale hors du
  module (test) ; 65 tests dans `note36-app`.
- 2026-12-14 Review : ACCEPTÉE — rejoué sur 011260f (worktree) : fmt, clippy et tests verts
  (65 dans `note36-app`). Jetons, quatre préréglages × deux interfaces sans avertissement,
  contraste WCAG (21,0 et 4,48), `config.json` via `Config::themes` et le magasin (champs
  inconnus, jeton inconnu et couleur mal formée réécrits tels quels), application à l'image
  suivante, rechargement ≤ 1 s, palette des 29 couleurs identique à `Theme.kt` (index et repli
  sur 0), barre de titre, liseré, fond et vue de FR-019 entièrement passés au thème (test de
  parcours des sources ; seules exceptions : `TRANSPARENT` et le rouge Fermer de Windows, dans
  le module). Points pour le décisionnaire ci-dessous ; contrôle visuel à l'écran non fait par
  la revue (comme D-016 : à refaire par Package).

## Notes de revue (à ratifier par le décisionnaire)
- **Deux valeurs diffèrent du texte de la fiche**, toutes deux plus fidèles à la maquette, que la
  fiche désigne comme source : `texteSecondaire` = `#a7adbb` (icônes au repos, onglets
  inactifs, états dans la maquette ; valeur déjà acceptée en FR-019) et `#8b92a3` en
  `texteAttenue` (dates, libellés) ; fond de la vue complète = `#15171c` (cadre de la maquette
  « portefeuilles »), `#1c1f26` restant le fond des notes rapides.
- **Jeton manquant pour la vue complète** : dans la maquette, la zone d'édition est `#1c1f26`,
  la colonne des pages `#1a1d24` et le ruban `#191c22`, alors que le thème complet n'a que
  `fond` (`#15171c`) et `fondPanneau` (`#12141a`). À trancher avant FR-055/FR-057 : ajouter un
  jeton (`fondEdition`…) à la liste figée, ou décider que `fond` complet vaut `#1c1f26`.
- Écarts infimes avec la maquette complète, laissés aux valeurs de la fiche : barre de titre et
  barre d'état `#0f1115` (thème `#101217`), bordures `#262a33` (thème `#2b303b`).
- Mineur : `#![allow(unused_imports)]` du module est inconditionnel (seul `dead_code` est limité
  hors tests) ; à resserrer quand FR-090 raccordera le reste.
