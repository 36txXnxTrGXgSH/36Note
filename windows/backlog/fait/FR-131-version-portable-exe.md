# FR-131 — Version portable en un seul `.exe`
- Priorité : P1 · Jalon : 0.1.1 · Crates : note36-app, docs
- Taille : S · Décision : D-056

## Besoin
L'utilisateur veut une version portable : un `.exe` qu'on pose où on veut (clé USB) et qui garde
tout à côté de lui.

## Critères d'acceptation
- [x] Fonction de compilation `portable` de `note36-app` ; binaire publié
      `36Note-Portable-<version>.exe`.
- [x] Données dans `36Note-donnees\` à côté de l'exe (créé au premier lancement) : notes,
      réglages, thème, journaux, état et taille des fenêtres eframe, présence D-053. Rien dans
      `%APPDATA%`, `%LOCALAPPDATA%`, le registre ni les raccourcis — test qui le vérifie (profil
      factice, liste des fichiers créés).
- [x] `NOTE36_DONNEES` garde la priorité. Le marqueur `emplacement.json` (D-051) n'est ni lu ni
      écrit ; « Dossier des notes… » affiche une explication (« version portable : les notes
      sont dans 36Note-donnees à côté du programme »).
- [x] Dossier à côté de l'exe en lecture seule (CD, dossier protégé) : message clair, rien n'est
      écrit ailleurs.
- [x] Les deux vues accessibles (icônes de la barre de titre) ; `--rapide` fonctionne.
- [x] À propos / barre d'état indiquent « portable ».
- [x] La version normale ne change pas de comportement (tests existants verts).
- [x] fmt, clippy `-D warnings`, `cargo test --workspace` verts (avec et sans `--features portable`).

## Journal
- 2026-12-19 Décisionnaire : créée (D-056).
- 2026-12-20 Dépile : livrée — module `portable` (fonction `portable` de note36-app),
  `Demarrage::portable` / `dossier_interface`, explication dans « Dossier des notes… », avis au
  lancement si le dossier est en lecture seule, secrets de synchro en mémoire, « portable »
  dans Paramètres / barre d'état / `--version` ; 16 tests (13 unitaires, 3 de bout en bout
  avec profil factice), commit 3457522. Essai du binaire release
  `36Note-Portable-0.1.0.exe` (13,6 Mo, aucun chemin du poste) dans un dossier temporaire avec
  profil factice : tout dans `36Note-donnees\` (36note.json, .bak, config.json,
  corbeille.json, 36note.lock, 36note.presence, interface\complete.ron, images\, sync\) ;
  profil vide ; dossier par défaut d'eframe du vrai profil absent avant et après.
  Points pour la revue : (1) jeton du pont et phrase du dossier partagé non retenus après
  fermeture en portable (à confirmer par le décisionnaire : D-011 interdit le fichier, D-056
  le Gestionnaire d'identification) ; (2) les sélecteurs de fichiers natifs (rfd) laissent
  Windows noter ses « derniers dossiers » dans le registre (ComDlg32), hors de notre portée ;
  (3) `installation/LISEZ-MOI.txt` parle encore de l'ancienne « version portable » du zip
  (à reprendre avec FR-130 / Package).
- 2026-12-20 Review : ACCEPTÉE — rejeu vert à b43ebd8 puis à cc3a7fd (fmt ; clippy
  `-D warnings` avec et sans `portable` ; `cargo test --workspace` deux fois avec et sans
  `portable` ; release des deux). Lecture : rien ne s'écrit hors de `36Note-donnees\` (aucun
  `dirs`/`directories`/known folder ; `APPDATA` lu seulement par la règle D-051, jamais appelée
  en portable ; état d'eframe toujours dirigé ; journal des paniques et images dans les données ;
  aucun fichier temporaire nommé). Essais du release portable : lancé depuis un dossier « Clé
  USB été\Dossier à moi » (espaces, accents), profil factice, deux vues : tout dans
  `36Note-donnees\`, profil vide, dossier par défaut d'eframe du vrai profil absent avant et
  après ; dossier réellement en lecture seule (refus d'écriture par ACL) : rien d'écrit, sortie
  propre. Lecteur réseau (raisonné) : chemin UNC ou lettre gérés tels quels, verrous et
  renommage atomique valables sur SMB. Connecteur IA : aucune commande vers `36note-mcp`
  proposée en portable (seule mention dans le déplacement de dossier, inaccessible). Version
  normale inchangée (tests existants verts ; `dossier_interface` rend la même chose qu'avant).
  Corrigé par la revue (commit 0a538f8, D-057) : la fenêtre « Sources » portable n'avait pas
  l'avis, et au relancement une source sans secret était une erreur (phrase absente : « retirez
  puis ajoutez de nouveau le dossier », ce qui efface ses bases) — désormais pastille « Code du
  téléphone / Phrase du dossier à saisir », tâche de fond sans tentative, résumé « Code ou
  phrase à saisir », « Saisir le code… / la phrase… » sous le même identifiant (registre et
  bases gardés) ; 4 tests (dont un qui échouait avant) ; README : traces gérées par Windows
  (boîtes Ouvrir/Enregistrer, clé d'`adb`). Même amélioration dans la version normale si
  l'entrée du Gestionnaire a été effacée. Test du port fermé de note36-sync rendu stable (échec
  intermittent vu au rejeu). Reste hors fiche : `installation/LISEZ-MOI.txt` décrit encore
  l'ancienne version portable (zip + `creer-raccourcis.ps1`) ; il n'est plus lié par le README
  (FR-130) : à retirer ou reprendre par Package.
