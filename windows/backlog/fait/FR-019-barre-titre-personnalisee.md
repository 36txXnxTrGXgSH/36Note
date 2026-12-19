# FR-019 — Barre de titre personnalisée et sélecteur de mode
- Priorité : P1
- Jalon : M1 · Crates : note36-app · Dépend de : FR-018
- Taille : M

## Besoin
La maquette place les onglets (mode rapide) et le fil d'Ariane (vue complète) **dans** la barre de
titre, avec le sélecteur à deux icônes : la fenêtre dessine donc sa propre barre.

## Critères d'acceptation
- [x] Fenêtre sans cadre système ; barre de titre dessinée : 32 px de haut en mode rapide, 40 px en
      vue complète (maquette).
- [x] Zone de déplacement (glisser la barre déplace la fenêtre) ; double-clic = agrandir /
      restaurer.
- [x] Boutons Réduire, Agrandir/Restaurer, Fermer à droite (40 × 32 en mode rapide, 46 × 40 en vue
      complète) ; Fermer survolé sur fond rouge ; infobulles « Réduire », « Agrandir »,
      « Restaurer », « Fermer ».
- [x] Redimensionnement par les bords (bande de 5 px) et les coins.
- [x] Sélecteur de mode à deux icônes (carnet = « Vue complète (portefeuilles) », éclair = « Notes
      rapides »), l'actif surligné ; un clic bascule (FR-018).
- [x] Zone centrale réservée : onglets en mode rapide (FR-030), fil d'Ariane en vue complète
      (FR-053) — vide pour l'instant.
- [x] Alt+F4 ferme ; Alt+Espace ouvre le menu de déplacement si possible, sinon ignoré.
- [ ] Vérification manuelle notée au journal à 100 %, 150 % et 200 % d'échelle Windows.
      (100 % vu par Dépile ; 150 % et 200 % reportés à Package, jalon M5 — D-016.)

## Notes techniques
- egui : `ViewportBuilder::with_decorations(false)`, `ViewportCommand::StartDrag`,
  `BeginResize`, `Maximized`, `Minimized`.
- L'aimantation Windows (glisser contre un bord) n'est pas garantie sans cadre : le noter si elle
  manque (voir questions au décisionnaire dans le rapport de découpage).
- Couleurs provisoires codées en dur ici ; elles passeront par le moteur de thème (FR-025).

## Réalisation (Dépile)
- Modules : `barre_titre.rs` (barre, sélecteur, boutons, actions), `bordures.rs`
  (redimensionnement par les bords), `icones.rs` (icônes au pinceau) ; intégration dans `app.rs`
  (`with_decorations(false)`, `raw_input_hook`, curseurs, liseré d'un point autour de la fenêtre
  restaurée). Couleurs provisoires dans `couleurs.rs` (rouge Fermer `#c42b1c`).
- Déplacement : `ViewportCommand::StartDrag` sur le fond de la barre (D-014) ; double-clic :
  `Maximized(!agrandie)`.
- Redimensionnement : la fenêtre sans cadre de winit n'a plus de zone non cliente, donc pas de
  bord natif ; bande de 5 points (coins sur 12) gérée par l'application, qui lance
  `ViewportCommand::BeginResize` (redimensionnement natif de Windows ensuite). L'appui dans la
  bande est retiré des événements d'egui : aucun bouton dessous ne réagit.
- Alt+F4 / Alt+Espace : winit garde `WS_SYSMENU` et passe `WM_SYSKEYDOWN` à Windows, qui ferme
  la fenêtre (Alt+F4) et ouvre le menu de la fenêtre (Alt+Espace) ; filet de sécurité côté egui
  pour Alt+F4. Le clic droit sur la barre n'ouvre pas le menu système (pas de commande egui pour
  cela).
- Le bouton provisoire « Passer à… » de FR-018 est retiré : le sélecteur le remplace.
- Tests (10 de plus, 38 au total) : mesures de la maquette, infobulles, commandes de fenêtre,
  clics simulés sur un contexte egui sans fenêtre (éclair → bascule, cahier actif → rien,
  Fermer, Réduire), directions de redimensionnement (bords, coins, intérieur, extérieur),
  retrait de l'appui dans la bande, fenêtre agrandie.
- Vérifié à l'écran (capture locale, 100 %) : barres de 32 et 40 px, sélecteur avec l'icône
  active surlignée à l'accent du mode, glyphes Réduire / Agrandir / Fermer ; les deux modes
  s'ouvrent et se ferment seuls (`NOTE36_FERMER_APRES`).

## À vérifier à la main (Review)
- Glisser la barre, aimantation contre un bord, Win+flèches (D-014 : non bloquant si absente).
- Double-clic sur la barre ; survol de Fermer en rouge ; infobulles.
- Redimensionnement par les quatre bords et les quatre coins ; curseurs.
- Alt+F4, Alt+Espace.
- Échelles Windows 150 % et 200 % (seule l'échelle 100 % du poste a pu être vue) : critère
  laissé non coché.

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-13 Dépile : livrée — fenêtre sans cadre, barre de titre dessinée (32/40 px),
  sélecteur de mode, boutons de fenêtre, déplacement natif, redimensionnement par les bords ;
  vérification à 150 % et 200 % restant à faire à la main ; commit 9ad456d.
- 2026-12-13 Review : ACCEPTÉE — commits 9ad456d et 749dddc rejoués sur ce08319 (fmt, clippy,
  tests verts). `36note.exe` et `36note.exe --rapide` lancés avec `NOTE36_FERMER_APRES=3` et un
  dossier de données temporaire : première image en ~205 ms, fermeture seule, code 0, seuls
  `interface\complete.ron` et `interface\rapide.ron` écrits. Manque comblé par Review : aucun test
  ne prouvait que le **fond** de la barre produit `AgrandirRestaurer` au double-clic et `Deplacer`
  au glisser (seule la traduction en commande était testée) — test
  `double_clic_et_glisser_sur_le_fond` ajouté dans `barre_titre.rs` (avec le bouton Agrandir).
  Le critère 150 %/200 % reste non coché : à faire par Package (D-016). À vérifier à la main par
  l'utilisateur : glisser la barre, aimantation contre un bord et Win+flèches (D-014, non
  bloquant), double-clic, survol rouge de Fermer, infobulles, redimensionnement par les 4 bords et
  les 4 coins avec les bons curseurs (la bande haute de 5 points recouvre le haut des boutons de
  fenêtre : appuyer tout en haut de Fermer redimensionne, comme sous Windows), Alt+F4,
  Alt+Espace, échelles 150 % et 200 %.
