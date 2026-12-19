# FR-018 — Fenêtre eframe : deux modes et bascule
- Priorité : P0
- Jalon : M1 · Crates : note36-app · Dépend de : —
- Taille : M

## Besoin
Deux icônes Windows lancent la même application : `36note.exe` (vue complète) et
`36note.exe --rapide` (notes rapides). Au jalon M1, la fenêtre s'ouvre dans les deux modes et
bascule de l'un à l'autre.

## Critères d'acceptation
- [x] `36note` ouvre la vue complète, `36note --rapide` la vue rapide ; chacune affiche pour
      l'instant un contenu d'attente (« Vue complète — en construction » / « Notes rapides — en
      construction ») ; `--version` affiche `36note <version>` et quitte sans fenêtre ; un argument
      inconnu est ignoré (message sur la sortie d'erreur en debug).
- [x] eframe 0.32 (glow) ; titre de fenêtre « 36Note » ou « 36Note Rapide » selon le mode ; taille
      minimale 480 × 320.
- [x] Le mode est une valeur de l'état (`Mode::Complete` / `Mode::Rapide`) ; `basculer()` change de
      vue sans relancer le processus et sans perte d'état ; le titre de la fenêtre suit.
- [x] Taille et position mémorisées **par mode** et restaurées au lancement suivant (persistance
      eframe ou `config.json`) ; une position hors des écrans actuels est ramenée sur l'écran
      principal.
- [x] Deux processus peuvent tourner en même temps (les deux raccourcis) : chacun ouvre sa fenêtre.
- [x] Tests unitaires sans fenêtre : analyse des arguments, bascule, titre selon le mode.
- [ ] Mesure notée au journal : démarrage à froid jusqu'à la première image < 500 ms en release.

## Notes techniques
- `main.rs` actuel ne gère que `--version`. Garder `windows_subsystem = "windows"` en release.
- La barre de titre personnalisée vient en FR-019, les icônes en FR-091.

## Réalisation (Dépile)
- Modules : `arguments.rs`, `mode.rs`, `etat.rs`, `geometrie.rs`, `chemins.rs`, `couleurs.rs`,
  `app.rs`, `main.rs` (voir `docs/ARCHITECTURE.md`).
- Géométrie par mode : un fichier d'interface eframe par mode (`<données>/interface/<mode>.ron`),
  relu et recalé sur les écrans par eframe ; vérifié à la main : une position (9000, 9000) est
  ramenée sur l'écran principal.
- **Dépendance ajoutée** : `ron = "0.10"` (format des fichiers d'interface d'eframe), déjà tirée
  par eframe avec « persistence », même version : rien de plus à compiler. À trancher par Review
  (D-013).
- **Interface minimale** : `chemins::dossier_donnees()` (`NOTE36_DOSSIER`, sinon
  `%APPDATA%\36Note`) en attendant l'emplacement des données de `note36-core` (FR-010) ; à
  remplacer par l'appel au cœur quand il existera.
- La bascule passe pour l'instant par un bouton du contenu d'attente ; le sélecteur à deux
  icônes de la barre de titre vient en FR-019.
- `--version` : en release (`windows_subsystem = "windows"`), la sortie n'est visible que
  redirigée (`36note --version > version.txt` ou dans un tube) : pas de console attachée sans
  appel Win32 (`unsafe` interdit).
- Variables de test : `NOTE36_FERMER_APRES=<s>` ferme la fenêtre seule, `NOTE36_MESURE=1` écrit
  le temps jusqu'à la première image, `NOTE36_DOSSIER` change le dossier de données.

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-13 Dépile : mesure en **debug** (release interdite ici, disque plein) : première image
  en 419 ms au premier lancement à froid, 184 à 238 ms ensuite. Critère « < 500 ms en release »
  laissé non coché : à mesurer par Package avec `NOTE36_MESURE=1 36note.exe 2> mesure.txt`.
- 2026-12-13 Dépile : livrée — deux modes, bascule sans relance, titre selon le mode, taille
  minimale, géométrie mémorisée par mode et recalée sur les écrans, deux processus simultanés
  vérifiés (« 36Note » et « 36Note Rapide »), 28 tests, commit 557c65d.
- 2026-12-13 Review : ACCEPTÉE — clippy et 28 tests verts. Rejoué : `--version` → `36note 0.1.0`
  sans fenêtre ; vue complète, `--rapide` et argument inconnu (signalé en debug) s'ouvrent et se
  ferment seuls (`NOTE36_FERMER_APRES=3`, code 0), première image en 185 à 316 ms (debug) ;
  géométrie relue par mode (900 × 600 et 640 × 400 restaurés), position (9000, 9000) ramenée sur
  un écran ; deux processus simultanés sur le même dossier : tous deux corrects. Vérifié dans
  eframe 0.32.3 : la clé `window` est relue même avec `persist_window` coupé. `ron` accepté
  (D-016). Critère « < 500 ms en release » laissé à Package (D-016). Remarques non bloquantes :
  une bascule ne redimensionne pas la fenêtre à la géométrie de l'autre mode (celle-ci n'est
  que celle de la fenêtre pendant qu'il est affiché) ; le temporaire `.ron.tmp` a un nom fixe
  (deux processus qui écrivent le même fichier au même instant : un renommage peut échouer, sans
  perte de note) ; la variable `NOTE36_DOSSIER` de l'application diffère de `NOTE36_DONNEES` du
  magasin (FR-007) : à unifier quand `chemins.rs` appellera le cœur (FR-010).
