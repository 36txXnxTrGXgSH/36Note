# FR-124 — Choisir le dossier des notes
- Priorité : P1 · Jalon : M5 · Crates : note36-core, note36-app, note36-ia · Dépend de : D-051
- Taille : M

## Besoin
L'utilisateur demande (2026-12-19) : « on pourra changer ou choisir le dossier de note par
défaut ? ». Aujourd'hui seul `%APPDATA%\36Note` est possible (ou la variable d'essai
`NOTE36_DONNEES`). Règles complètes : **D-051**.

## Critères d'acceptation
- [x] Cœur : `Emplacement::par_defaut()` lit le repère `%APPDATA%\36Note\emplacement.json`
      (ordre D-051) ; repère illisible ou dossier absent → message clair au démarrage et
      repli sur `%APPDATA%\36Note` **sans rien écrire** dans le dossier absent (pas de
      création silencieuse d'un dossier vide à la place d'un disque débranché : demander).
- [x] Application : Fichier > « Dossier des notes… » dans les deux vues ; fenêtre conforme à
      D-051 (utiliser des notes existantes, y déplacer mes notes, revenir au dossier par
      défaut) ; copie vérifiée, ancien dossier renommé seulement après réussite, jamais effacé ;
      redémarrage automatique ; refus si un autre processus tient le verrou ; avertissement
      dossier synchronisé dans le nuage.
- [x] Connecteur IA : sans `--donnees`, il suit le repère (test) ; `CONNECTEURS-IA.md` à jour.
- [x] Synchronisation : registres et sources suivent le dossier (rien de stocké avec un
      chemin absolu de l'ancien dossier ; sinon, migrer).
- [x] `installation/LISEZ-MOI.txt`, `desinstaller.ps1` (message final), README : « vos notes
      sont dans le dossier choisi (par défaut %APPDATA%\36Note) ».
- [x] Tests : ordre de priorité ; copie + vérification + renommage ; échec au milieu de la
      copie → rien ne change (repère non écrit, ancien dossier intact) ; dossier déjà 36Note →
      « utiliser » sans copie ; verrou tenu → refus ; dossier dans l'ancien → refus.
- [x] Jamais les vraies notes de l'utilisateur dans les essais (dossiers temporaires, `APPDATA`
      simulé par paramètre, pas par la vraie variable).
- [x] `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`,
      `cargo test --workspace` verts.

## Journal
- 2026-12-19 Décisionnaire : créée sur demande de l'utilisateur, règles D-051.
- 2026-12-19 Dépile : livrée — repère D-051 dans le cœur (`magasin/repere.rs`, alerte et repli sans rien créer, changement interrompu achevé à la lecture), présence `36note.presence` (verrou partagé ; exclusivité exigée pour changer), module `deplacement` (analyse, refus, nuage, copie vérifiée SHA-256 dans un temporaire voisin, ancien dossier renommé `.ancien-<date>` après la fermeture), fenêtre Fichier > « Dossier des notes… » dans les deux vues avec redémarrage automatique (mêmes arguments, bilan par `NOTE36_BILAN_DOSSIER`), connecteur qui suit le repère, installation qui protège et cite le dossier choisi ; aucun chemin absolu du dossier dans la synchro ni le journal IA (tests), rien à migrer ; fmt, clippy, tests, essais-installation (73) et build release verts, commit a0cda1d.
- 2026-12-19 Review : ACCEPTÉE (après trois corrections de la revue, commit séparé) — rejoué
  dans un worktree temporaire à 82b937a : fmt, clippy `-D warnings`, `cargo test --workspace`
  deux fois (1325 tests, 1328 avec les corrections), `essais-installation.ps1` (73) et `cargo build --release --workspace`
  verts. Éprouvé en plus : copie avec accents, émojis, chemin de plus de 300 caractères et
  400 images (identique octet pour octet, ancien dossier gardé) ; fichier tenu sans partage par
  un autre processus (refus, temporaire effacé, repère non écrit, ancien intact) ; présence tenue
  par un autre processus puis tué (verrou rendu par le système) ; connecteur réel ouvert
  (présence tenue, rendue à sa mort, `APPDATA` simulé intact) ; dossier non-36Note non vide
  (sous-dossier `36Note`, refus s'il est occupé) ; racine d'un disque et partage UNC (parent
  absent → sous-dossier). Défauts trouvés et corrigés (test qui échouait avant) :
  (1) le même dossier sous un autre nom (`\\localhost\C$\…`, lecteur réseau et son chemin UNC)
  n'était pas reconnu : les notes pouvaient être copiées dans leur propre dossier puis emportées
  par son renommage, et 36Note redémarrait sur un dossier introuvable → contrôle par témoin dans
  `deplacement::analyser` (`meme_dossier_sous_un_autre_nom_refuse`) ; (2) une deuxième fenêtre
  lancée pendant un changement attendait le verrou d'écriture 5 s puis s'ouvrait sans données ni
  explication (l'avis « changement en cours » était inatteignable en vrai) → présence annoncée
  avant l'ouverture du magasin (`deuxieme_fenetre_pendant_un_changement_reel`) ; (3) après
  l'alerte « dossier introuvable », « Revenir au dossier par défaut » était refusé (« déjà le
  dossier des notes ») → il oublie désormais le repère, sans copie ni création
  (`revenir_au_defaut_depuis_l_alerte_oublie_le_repere`). Risques restants, mineurs : un
  plantage entre la copie et le repère laisse une copie complète que « Utiliser ces notes »
  proposerait ensuite (l'original reste intact) ; disque plein non simulé (même chemin d'erreur
  que le fichier tenu) ; parcours complet à l'écran non piloté (à regarder par l'utilisateur).
