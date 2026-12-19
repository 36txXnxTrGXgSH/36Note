# FR-035 — Menus Fichier / Modifier / Affichage et raccourcis du mode rapide
- Priorité : P1
- Jalon : M2 · Crates : note36-app · Dépend de : FR-030, FR-032
- Taille : M

## Besoin
Les gestes habituels d'un Bloc-notes / Notepad++, au clavier comme à la souris.

## Critères d'acceptation
- [x] **Fichier** : Nouvelle note (Ctrl+N), Fermer l'onglet (Ctrl+W), Rouvrir l'onglet fermé
      (Ctrl+Maj+T), Enregistrer maintenant (Ctrl+S, force l'écriture), Note temporaire… (FR-044),
      Importer… / Exporter… (FR-048), Supprimer la note (confirmation, vers la corbeille),
      Corbeille… (FR-046), Verrouiller tout (Ctrl+Maj+L, FR-043), Ouvrir dans la vue complète,
      Quitter (Ctrl+Q).
- [ ] **Modifier** : Annuler (Ctrl+Z), Rétablir (Ctrl+Y et Ctrl+Maj+Z), Couper / Copier / Coller
      (Ctrl+X/C/V), Coller sans mise en forme (Ctrl+Maj+V), Tout sélectionner (Ctrl+A), Rechercher
      (Ctrl+F), Remplacer (Ctrl+H), Atteindre la ligne (Ctrl+G), Insérer la date et l'heure (F5,
      « 13/12/2026 14:05 »), Dupliquer la ligne (Ctrl+D), Supprimer la ligne (Ctrl+Maj+K), Monter /
      descendre la ligne (Alt+↑ / Alt+↓).
- [ ] **Affichage** : Retour à la ligne automatique, Zoom avant / arrière / 100 % (Ctrl+molette,
      Ctrl++, Ctrl+−, Ctrl+0 ; 50 à 300 %, mémorisé), Modifications par l'IA… (FR-047), Thème
      (préréglages, FR-025), Vue complète, Nouveautés (FR-023).
- [x] Un élément dont la fiche n'est pas encore livrée est grisé avec l'infobulle « Bientôt
      disponible » (aucun élément muet).
- [ ] Copier depuis l'éditeur : texte brut (puces rendues « • », numéros « 1. ») ; coller : texte
      brut, tabulations conservées.
- [x] Test unitaire : la table des raccourcis n'a aucun doublon et chaque raccourci a une action.
- [x] Alt+F / Alt+M / Alt+A ouvrent les menus.

## Retour de revue
Rejoué le 2026-12-19 sur 824f0e5 (worktree propre) : `cargo fmt --check`, `cargo clippy
--workspace --all-targets -- -D warnings` et `cargo test --workspace` verts.

**Partie application (commit 864556b) : conforme, rien à reprendre.**
- `menus::TABLE` est la seule source des raccourcis (tests : aucun doublon, aucune
  combinaison Ctrl+Alt).
- Ctrl+S, Ctrl+W et Ctrl+Q passent par `tout_enregistrer` : écriture puis fermeture, et la
  fermeture sans perte de FR-105.
- Ctrl+Maj+L = Supprimer la ligne, Ctrl+Maj+K = Couleurs (D-029) ; « Verrouiller tout » est
  grisé et sans raccourci (D-030).
- Le zoom est mémorisé dans `config.zoomRapide` ; Alt+F / Alt+M / Alt+A ouvrent les menus ;
  les éléments des fiches non livrées sont grisés « Bientôt disponible ».

**Partie zone de rédaction (agent mise en forme, D-030) : incomplète.** La fiche ne peut pas
passer en `fait/`, car quatre éléments n'ont **aucune autre fiche** qui les reprendrait. Ils
sont aujourd'hui grisés (marqués `livree: true` dans `TABLE`, mais `vers_action` rend `None`)
et leurs touches ne font rien dans la zone (`Redaction::touche` ne lit ni Ctrl+G, ni F5) :
1. **Coller sans mise en forme (Ctrl+Maj+V)** : en mode rapide, tout collage est déjà du texte
   brut. Brancher la commande sur `Action::Coller` (`RequestPaste`) suffit ; vérifier
   qu'egui-winit envoie bien `Event::Paste` pour Ctrl+Maj+V et le tester.
2. **Atteindre la ligne… (Ctrl+G)** : une petite fenêtre « Ligne » ; le numéro est borné au
   document et le curseur ne se pose pas sur une ligne atomique (`hors_atomique`). Test.
3. **Insérer la date et l'heure (F5)** : « 19/12/2026 14:05 » (heure locale) inséré au
   curseur, en une étape d'annulation. Test avec une horloge injectée.
4. **Retour à la ligne automatique** (Affichage) : la zone sait déjà afficher sans retour à
   la ligne (largeur `None`, test `sans_retour_a_la_ligne`). Il manque la bascule du menu,
   cochée, et sa mémorisation dans `config.json` (champ facultatif, comme `zoomRapide`).
   Test : la bascule est relue au démarrage.
Pour chacun : une ligne dans `menus::vers_action`, la touche lue par la zone de rédaction,
et l'état de la commande donné par `EtatBarre` pour griser au bon moment.

Restent bien en dehors de cette fiche : Rechercher / Remplacer (FR-042), Modifications par
l'IA (FR-047), Note temporaire (FR-044), Importer / Exporter (FR-048), Corbeille (FR-046),
Verrouiller tout (FR-043).

À cocher une fois ces points faits : le critère « Copier depuis l'éditeur : texte brut… » est
déjà rempli et testé (`copier_rend_puces_et_numeros_en_texte_brut`), mais pas coché.

Mineur : `consommer` accepte une touche Maj en trop (`consume_shortcut` d'egui). Ctrl+Maj+N,
Ctrl+Maj+W, Ctrl+Maj+S et Ctrl+Maj+Q déclenchent donc Nouvelle note, Fermer, Enregistrer et
Quitter. Sans danger aujourd'hui ; à garder en tête pour un futur raccourci Ctrl+Maj.

Si le décisionnaire préfère, la fiche peut être scindée : partie application acceptée, et une
fiche « FR-035b » avec les quatre points ci-dessus.

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-18 Dépile (partie édition et zoom, D-030) : livrée, à relire avec le reste de la fiche.
  - `redaction/` + `lignes.rs` : Ctrl+D (dupliquer la ligne, mise en forme comprise), Ctrl+Maj+L
    (supprimer la ligne), Alt+↑ / Alt+↓ (monter / descendre, une ligne atomique est franchie),
    chacun une étape d'annulation ; zoom du texte seul 50 à 300 % par 10 % (Ctrl++, Ctrl+=,
    Ctrl+−, Ctrl+0, Ctrl+molette), commun aux onglets.
  - API pour les menus : `redaction::barre::demander_action(ctx, Action::…)` — `Couper`,
    `Copier`, `Coller` (envoient `ViewportCommand::RequestCut / RequestCopy / RequestPaste`),
    `ToutSelectionner`, `DupliquerLigne`, `SupprimerLigne`, `MonterLigne`, `DescendreLigne`,
    `ZoomAvant`, `ZoomArriere`, `Zoom100`, `Annuler`, `Retablir` ; état pour griser :
    `barre::etat(ctx)` (`annuler`, `retablir`, `possible`…).
  - **À brancher par l'agent application** : mémoriser le zoom dans `config.json`
    (`redaction::zoom(ctx)` à l'écriture, `redaction::definir_zoom(ctx, z)` au démarrage —
    aucun champ n'existe encore dans `Config`) ; `ctx.options_mut(|o| o.zoom_with_keyboard =
    false)` pour qu'aucun Ctrl+± ne zoome toute l'interface quand aucune zone n'est affichée.
  - Copier en texte brut : puces « • » et numéros « 1. » ajoutés quand la ligne est copiée
    depuis son début ; coller : texte brut, tabulations gardées.
  - Tests : lignes (core : duplication avec gras, suppression, dernier paragraphe, échange
    dans un bloc et entre blocs, tableau franchi, bords), clavier et barre, commandes
    `Request*` émises, copie avec puces et numéros, zoom (rangées 26 px à 120 %, texte 16,8 px, interface d'egui intacte,
    bornes, Ctrl+0).
- 2026-12-19 Dépile (application, D-030) : livrée, commit 864556b.
  - `menus.rs` : **table centrale** `TABLE` (commande, menu, groupe, libellé, raccourcis,
    porteur application / zone de rédaction, fiche livrée), seule source des raccourcis, affichés
    dans les menus (`shortcut_text`, en français : « Ctrl+Maj+T », « Alt+↑ », « Ctrl++, Ctrl+= ») ;
    `consommer` lit les raccourcis de l'application avant les widgets, le plus spécifique d'abord
    (egui accepte une touche Maj en trop : Ctrl+Maj+Tab avant Ctrl+Tab) ; menus dessinés à gauche
    de la barre par `barre_outils_rapide` ; Alt+F / Alt+M / Alt+A ouvrent les menus.
  - **Fichier** : Nouvelle note (Ctrl+N), Fermer l'onglet (Ctrl+W, écriture puis fermeture),
    Rouvrir l'onglet fermé (Ctrl+Maj+T, pile de 20, notes disparues sautées), Enregistrer
    maintenant (Ctrl+S = `tout_enregistrer`), Supprimer la note… (confirmation ; texte en attente
    écrit puis corbeille, dans la même file du fil d'écriture), Ouvrir dans la vue complète,
    Quitter (Ctrl+Q → fermeture sans perte de FR-105). Grisés « Bientôt disponible » : Note
    temporaire (FR-044), Importer / Exporter (FR-048), Corbeille (FR-046), Verrouiller tout
    (FR-043, **sans raccourci**, D-030).
  - **Modifier / Affichage** : actions de l'agent mise en forme branchées par `vers_action` →
    `demander_action` (Annuler, Rétablir — grisés selon `EtatBarre` —, Couper, Copier, Coller,
    Tout sélectionner, Dupliquer / Supprimer (Ctrl+Maj+L, D-029) / Monter / Descendre la ligne,
    Zoom avant / arrière / 100 %). « Thème et couleurs… » (Ctrl+Maj+K, D-029) ouvre l'écran
    Couleurs (préréglages et couleurs), Vue complète, Nouveautés. Zoom **mémorisé** :
    `config.zoomRapide` (nouveau champ facultatif de `Config`), relu à l'ouverture, écrit par le
    fil d'écriture 0,5 s après le dernier changement ; `zoom_with_keyboard` d'egui coupé.
  - Tests : `menus` (aucun doublon, chaque raccourci a une commande, jamais Ctrl+Alt, D-029 /
    D-030, contenu des trois menus, priorité du plus spécifique, Alt+F ouvre Fichier) ;
    `onglets` (rouvrir l'onglet fermé, supprimer = écrire puis corbeille, zoom mémorisé et relu).
    clippy `-D warnings` et `cargo test --workspace` verts (copie isolée HEAD + ces fichiers).
  - **Reste (grisé « Bientôt disponible »)**, côté zone de rédaction (agent mise en forme,
    une ligne à ajouter dans `menus::vers_action` par action) : Coller sans mise en forme
    (Ctrl+Maj+V), Atteindre la ligne (Ctrl+G), Insérer la date et l'heure (F5), Retour à la ligne
    automatique (`config.retourLigne`) ; Rechercher / Remplacer relèvent de FR-042, Modifications
    par l'IA de FR-047. Les libellés de la fiche « Verrouiller tout (Ctrl+Maj+L) » et
    « Supprimer la ligne (Ctrl+Maj+K) » sont remplacés par D-029 / D-030.
- 2026-12-19 Review : REFUSÉE — partie application conforme ; partie zone de rédaction incomplète : Coller sans mise en forme, Atteindre la ligne, Insérer la date et l'heure, Retour à la ligne automatique sont grisés sans autre fiche pour les reprendre (voir Retour de revue).
- 2026-12-19 Décisionnaire : fiche **scindée** comme le propose la revue. Partie application
  (864556b) acceptée ; les quatre actions de la zone de rédaction (Coller sans mise en forme,
  Atteindre la ligne, Insérer la date, bascule Retour à la ligne) passent à FR-108 ; le mineur
  « Maj en trop » est repris dans FR-108. Fiche close.
