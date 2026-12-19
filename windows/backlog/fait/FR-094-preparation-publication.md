# FR-094 — Préparation de la publication
- Priorité : P2
- Jalon : M5 · Crates : docs · Dépend de : FR-090, FR-092, FR-093
- Taille : S

## Besoin
Rendre le dépôt et les livrables prêts à publier ; la publication elle-même reste décidée par le
décisionnaire (aucun push par les agents).

## Critères d'acceptation
- [x] `README.md` complet : fonctions, captures faites sur des notes **inventées**, installation,
      raccourcis, connecteur IA, synchronisation, compilation. *(Trois captures : vue complète,
      éditeur et ruban, notes rapides ; conflits, IA et couleurs non faites, retirées.)*
- [x] `docs/CONNECTEURS-IA.md` et `docs/ARCHITECTURE.md` à jour avec le code.
- [x] Vérification vie privée de `agents/maintien.md` (point 6) sans résultat hors des fichiers qui
      définissent le motif lui-même — y compris `docs/CAHIER-DES-CHARGES.md`, qui cite
      aujourd'hui un chemin du poste ; aucun binaire ni donnée réelle dans l'historique
      (`git log --stat` contrôlé). *(Arbre suivi fait ; historique : décision attendue, voir
      Réalisation ; D-047/D-055 : l'historique reste privé, publication par un seul commit.)*
- [x] `CHANGELOG.md` et `nouveautes.rs` cohérents.
- [x] Licence : décision du décisionnaire appliquée (fichier présent ou absence assumée).

## Réalisation
- `README.md` réécrit : les deux vues (vue complète, notes rapides, ce qui est commun), installation
  (archive, portable, mise à jour, désinstallation, emplacement des notes, SmartScreen),
  tableau des raccourcis (d'après `menus::TABLE` et les touches de `redaction`), synchronisation
  (téléphone : câble, Wi-Fi / Bluetooth autorisé sur le téléphone, code à 6 chiffres, Android
  1.26 ; dossier chiffré par une phrase), connecteur IA (19 outils, journal et annulation,
  notes protégées, cible téléphone), compilation (deux exécutables, vérifications, crates),
  « Limites connues » (fin de session D-033 gardée ; Android 1.26 ; pas de signature),
  « Licence » (D-045 : aucune licence, tous droits réservés, code consultable). Emplacements des
  captures en commentaires HTML (`docs/captures/*.png`), rien d'affiché tant qu'elles manquent.
- `docs/CONNECTEURS-IA.md` comparé au code : les 19 outils de `Registre::standard`, les options
  de `options.rs` (`--cible`, `--adresse`, `--code`, `--donnees`, `--attente-verrou`,
  `--autoriser-mot-de-passe`, `--aide`, `--version`) et les variables `NOTE36_DONNEES`,
  `NOTE36_CODE`, `NOTE36_ATTENTE_VERROU` y sont ; rien à changer.
- `docs/ARCHITECTURE.md` (base HEAD) : chemins `.rs` cités et sections `crate::module` tous
  présents dans le code ; ajouté les modules de FR-093 commités sans doc (`fuseau`,
  `dialogues`, `erreurs`) et `dates::Fuseau::Windows` ; F5 et notes temporaires à l'heure du
  poste au lieu de « heure d'Europe centrale » (deux lignes périmées).
- `CHANGELOG.md` : entrée 0.1.0 = les trois lignes de `nouveautes.rs`, et la règle « les deux se
  modifient ensemble ».
- Vie privée, arbre suivi (motif du coordinateur : lecteurs C et D, profil utilisateur, adresse
  et nom du compte, hors `agents/` et `.claude/` qui définissent le motif) :
  `docs/CAHIER-DES-CHARGES.md` (lettre et place libre du disque du poste) et `docs/AGENTS.md`
  règle 12 (dossier temporaire sur le disque du poste) neutralisés. Restent trois chemins
  **inventés** dans des tests (`note36-ia/src/options.rs`, `note36-sync/src/registre/tests.rs` :
  dossiers « essai » et « Partage » sur un lecteur D), non touchés (code), sans donnée du
  poste ; le motif du point 6 de `maintien.md` ne les relève pas.
- Historique (479 commits, signalé, **non réécrit**) :
  - auteur et validateur partout `36txXnxTrGXgSH <…@users.noreply.github.com>` ;
  - aucun binaire (`git log --numstat` : aucun fichier binaire), plus gros objet 280 Kio
    (vecteurs de chiffrement inventés) ;
  - le chemin local complet du dépôt Android sur le poste figure dans 466e006 (ajouté) et
    749b7d1 (retiré) ; le dossier temporaire des agents sur le disque du poste depuis 781bd6a
    (AGENTS.md, retiré ici) ; des exemples de motif (profil et dossier de travail abrégés par
    « … ») dans des versions passées des règles ;
  - une note git (`refs/notes/commits`) sur un commit au message erroné, sans donnée.
  - Liens privés de la maquette (artefact) dans le cahier et FR-025 / FR-030 : lien
    privé, à garder ou retirer selon le décisionnaire.

## Captures à faire (avec l'utilisateur, sur des notes inventées)
Lancer 36Note sur un dossier de données jetable (`NOTE36_DONNEES=<dossier vide>`), jamais sur
les vraies notes ; thème Sombre, fenêtre 1280 × 800, échelle 100 %. Fichiers dans
`docs/captures/` puis décommenter les lignes du README.
1. `vue-complete.png` : portefeuille « Maison », sections « Cuisine », « Travaux », « Voyages » ;
   page « Tarte aux pommes » (titre, liste des ingrédients, étapes numérotées, une image
   inventée).
2. `editeur-ruban.png` : page « Lisbonne en 4 jours » avec titres, gras, couleur, surligneur et
   un tableau (jour, quartier, à voir) avec ligne d'en-tête.
3. `notes-rapides.png` : onglets « Courses », « Idées de cadeaux », « À faire » ; numéros de
   ligne visibles.
4. `conflits.png` : écran des conflits sur « Courses » modifiée des deux côtés (dossier de
   synchronisation jetable, deux dossiers de données jetables).
5. Facultatives : `modifications-ia.png` (après deux écritures du connecteur sur ces notes),
   `couleurs.png` (Thème et couleurs).

## Reste à faire (FR-093 pas finie)
- FR-093 (autre agent) : critères encore ouverts — navigation au clavier (Tab, F6,
  mnémoniques, infobulles), échelle 100–200 % (captures), performances sur 10 000 notes,
  journal des paniques (fait dans ce40478 / doc ajoutée ici, critère à cocher par l'agent),
  typographie française des textes. Repéré en passant : l'en-tête de page
  (`redaction/vue_page.rs`) affiche encore la date « heure de Paris » (`Fuseau::EuropeCentrale`)
  et non l'heure du poste.
- Après FR-093 : relire README (raccourcis, F6) et ARCHITECTURE pour ce qu'elle aura ajouté ;
  captures ; décision du décisionnaire sur l'historique ; `nouveautes.rs` et `CHANGELOG.md` :
  l'entrée 0.1.0 (3 lignes, datée du 13 décembre) sera à compléter et à dater à la publication
  par l'agent Package (code de l'application, non touché ici).

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-19 Dépile : prise en charge (D-045 : pas de fichier de licence).
- 2026-12-19 Dépile : README, ARCHITECTURE, CAHIER, AGENTS (règle 12), CHANGELOG ; vérification
  vie privée de l'arbre et de l'historique (rien réécrit) ; reste en cours tant que FR-093
  n'est pas finie (voir « Reste à faire »).
- 2026-12-19 Dépile : liens privés de la maquette retirés du cahier, de FR-025 et de FR-030
  (« maquette interne, non publiée », D-047) ; fiche toujours en cours.
- 2026-12-19 Décisionnaire : vérifications à l'écran faites avec l'utilisateur sur la release (données inventées) — échelle 100/150/200 % nette, rien de coupé ; saisie française au vrai clavier (€ @ # ê ï) ; barre de titre (glisser, aimantation, Win+↑/↓, double-clic, bords et coins, Alt+Espace) ; Couleurs (préréglages appliqués aussitôt) ; bascule des vues ; collage Word ; démarrage 258–348 ms ; 10 000 notes : 400 ms, 145 Mo. Défauts trouvés → FR-121, FR-122 (faits), FR-123 (zoom, en cours).
- 2026-12-19 Package : version 0.1.0 datée du 19 décembre 2026 (`nouveautes.rs` et
  `CHANGELOG.md`, quatre lignes ajoutées : synchronisation et sources nommées, zoom par crans,
  images redimensionnables et déplaçables, dossier des notes) ; README prêt pour `windows/` du
  dépôt public (D-055 : lien `../README.md` vers Android, Android 1.26 requis, archive
  `36Note-Windows-0.1.0.zip` dans la page `windows-v0.1.0`), trois captures dans
  `docs/captures/` ; chemins inventés des tests sur E: et F: ; motif du contrôle vie privée
  sorti du dépôt (`.vie-privee`, ignoré) ; exécutables construits avec `--remap-path-prefix`
  (aucun chemin du poste dedans). fmt, clippy `-D warnings`, 1368 tests (7 ignorés), build
  release : verts. Archive vérifiée (`--version` des deux exécutables, SHA256SUMS conformes,
  aucun `.pdb`) ; arbre public exporté par `git archive` sans `.claude/`, contrôle vie privée
  vide. Seul reste hors export : `.claude/agents/maintien.md` (copie ancienne du motif, non
  modifiée : configuration des agents). → fait.
