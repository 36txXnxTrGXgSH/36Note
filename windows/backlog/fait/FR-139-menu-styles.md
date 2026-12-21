# FR-139 — Menu « Styles » (styles en ligne et de paragraphe)
- Priorité : P1 · Jalon : 0.1.4 · Crates : note36-core, note36-app, note36-ia, docs
- Taille : L · Décision : D-061

## Besoin (utilisateur, 2026-12-21, maquettes validées « go »)
Menu « Styles » dans le ruban de la vue complète et dans la barre d'outils des notes rapides :
- Dans la ligne (sélection) : **Code en ligne** (maquette : Ctrl+E ; retenu : **Ctrl+Maj+E**, voir
  « Raccourcis retenus »), **Machine à écrire** (Ctrl+Maj+M ;
  grisé « déjà » dans les notes rapides, toutes en chasse fixe), **Surligneur** (Ctrl+Maj+H,
  jaune), **Petit** (Ctrl+Maj+,), **Majuscules** (Ctrl+Maj+U) ;
- Paragraphe (ligne entière) : **Chapeau** (maquette : Ctrl+Maj+L ; retenu : **Ctrl+Maj+P**),
  **Bloc de code** (Ctrl+Maj+C) ;
- **Effacer les styles** (Ctrl+Espace).
Chaque entrée montre son propre rendu dans le menu ; l'état actif est coché ; un second appui
retire le style. Vérifier qu'aucun raccourci n'entre en conflit avec `menus::TABLE`
(sinon choisir un autre et le noter).

## Rendu attendu
- Vue complète : comme la maquette (code en ligne fond gris arrondi ; bloc de code bande grise
  pleine largeur, préformaté, sans retour à la ligne automatique → défilement horizontal du bloc ;
  chapeau plus grand, couleur secondaire).
- Notes rapides : code en ligne = fond seul ; chapeau = ligne plus haute, numéro aligné ; bloc de
  code = bande grise continue sur ses lignes, numéros visibles ; « Petit » ne change pas la
  hauteur de ligne. Couleurs tirées du thème (27 thèmes, contrastes D-059 : texte du code ≥ 4,5:1
  sur son fond, test).

## Critères d'acceptation
- [x] Format D-061 dans `note36-core` (sérialisation : notes sans ces styles identiques à
      l'octet ; aller-retour avec Android 1.26 simulé par les vecteurs de champs inconnus).
- [x] Saisie : taper dans/après un code en ligne garde le style (règle d'héritage existante) ;
      Entrée dans un bloc de code reste dans le bloc, Entrée sur une ligne vide finale en sort ;
      Tab = 4 espaces dans un bloc de code ; coller dans un bloc de code = texte brut.
- [x] Annuler/Rétablir en une étape ; copier/coller interne garde les styles ; « Coller sans mise
      en forme » les ôte.
- [x] Exports Markdown et HTML, import Markdown (`` ` `` et ```` ``` ````), connecteur IA
      (`mettre_en_forme`, `lire_note` format blocs), recherche (trouve le texte dans les blocs de code).
- [x] Majuscules : affichage seulement ; recherche, copie et export gardent la casse d'origine ?
      → copie et export **gardent le texte d'origine** + style (`text-transform` en HTML).
- [x] Tests par événements egui simulés et par rendu hors écran (PNG d'aperçu dans
      un dossier temporaire hors dépôt, variable `NOTE36_APERCUS`, notes inventées) ; fmt,
      clippy `-D warnings`, `cargo test --workspace` (avec et sans `portable`) verts.

## Raccourcis retenus (conflits trouvés)
Ctrl+E est « Centrer » en page et Ctrl+Maj+L « Supprimer la ligne » (D-029) : **Code en ligne =
Ctrl+Maj+E**, **Chapeau = Ctrl+Maj+P**. Les autres sont ceux de la maquette : Machine à écrire
Ctrl+Maj+M, Surligneur Ctrl+Maj+H, Petit Ctrl+Maj+, (aussi « ? », Maj+, d'AZERTY), Majuscules
Ctrl+Maj+U, Bloc de code Ctrl+Maj+C (egui-winit l'envoie en « copier » : reconnu avec Maj,
comme Ctrl+Maj+X Barré), Effacer les styles Ctrl+Espace. Test `aucun_raccourci_n_est_deja_pris`
(contre `menus::TABLE` et les raccourcis de la page). Noté dans D-061.

## Pour le menu clic droit (FR-137)
Liste réutilisable : `redaction::menu_styles::liste(ui, theme, &etat) -> Option<Style>`, à
appeler dans un sous-menu déjà ouvert (`ui.menu_button("Styles", |ui| …)`). L'état vient de
`Edition::etat_styles(rapide)` (ou `barre::etat(ctx).styles`) ; le style choisi s'applique par
`Redaction::agir(ctx, barre::Action::Style(style), maintenant)` (une étape d'annulation) ou
`barre::demander_action(ctx, barre::Action::Style(style))`. Entrées : `menu_styles::ENTREES`
(libellé, groupe, raccourci).

## Limites
- Mode rapide : copier / coller y reste du texte brut (FR-108) ; le copier / coller interne
  qui garde les styles est celui de la vue complète (HTML).
- Rendu Android (code, chapeau, bloc de code…) : à faire dans Android 1.27 ; d'ici là Android
  1.26 garde ces champs inconnus intacts et montre du texte normal.

## Journal
- 2026-12-21 Dépile : livrée — format D-061 (cœur, Markdown, IA), menu « Styles » (ruban, barre
  du mode rapide), raccourcis, rendu des deux modes, presse-papiers HTML ; aperçus PNG
  (test `apercus_styles_png`, hors dépôt) ; commits cc23649 et bf3fdb0.
- 2026-12-21 Review : ACCEPTÉE — rejoué dans un arbre à part : fmt, clippy `-D warnings` et
  `cargo test --workspace` verts, avec et sans `portable`. **Compatibilité Android 1.26
  vérifiée dans ses sources** (lecture seule) : `code`, `mono`, `majuscules` (portions) et
  `style` (bloc) sont gardés comme champs inconnus à la lecture, à la frappe (`remap`, `copy`),
  à la mise en forme (`apply` garde les `inconnus` du morceau), à « Effacer la mise en forme »
  (D-040), dans le widget et les notes protégées, et réécrits ; seules les parties détachées
  d'un bloc coupé sur le téléphone perdent `style` (règle D-040). Empreintes identiques des deux
  côtés (champs écrits seulement s'ils sont présents). Contrastes mesurés : texte du code ≥ 8,9:1,
  chapeau ≥ 7:1 sur les 27 thèmes × 2 modes. **Corrigé** : (1) la fusion de la synchro
  (`fusion::fusionner_bloc`) perdait le style de paragraphe d'un bloc modifié des deux côtés
  (bloc de code redevenu paragraphe) — `style` y est désormais fusionné à trois voies comme
  l'alignement, test `styles_du_menu_styles` (aussi avec `style` venu d'Android en champ
  inconnu, et deux versions qui ne diffèrent que par des styles en ligne) ; (2) une ligne de
  code qui franchit un tableau (Alt+↑/↓) perdait son style, test
  `ligne_de_code_qui_franchit_un_tableau_reste_du_code` ; (3) test de contraste resserré (4,5:1
  sans échappatoire, chapeau compris) ; chemin du poste retiré de la fiche (règle 3) ; (4) raccourcis et menu « Styles » ajoutés au README ;
  D-061 complétée (revue, consigne pour Android 1.27 : ne pas écrire `"code":false` /
  `"style":null`). Restes mineurs : un `style` de version future est retiré par « Effacer les
  styles » ; une liste venue du téléphone avec `style: code` montre « Bloc de code » coché sans
  bande.
