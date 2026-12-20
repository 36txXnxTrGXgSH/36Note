# FR-130 — Installeur en un seul `.exe`
- Priorité : P1 · Jalon : 0.1.1 · Crates : nouvelle `note36-installeur`, installation, docs
- Taille : M · Décision : D-056

## Besoin
L'utilisateur veut « simplement un .exe » pour installer 36Note, au lieu d'une archive à décompresser
et d'un `installer.bat`.

## Critères d'acceptation
- [x] `36Note-Setup-<version>.exe` unique, embarquant `36note.exe` et `36note-mcp.exe` (release),
      sans PowerShell ni outil externe, sans `unsafe` ; dépendances nouvelles justifiées dans la
      fiche (ex. raccourcis `.lnk` en Rust pur, registre HKCU par une API sûre).
- [x] Fenêtre egui : dossier d'installation affiché, case « Raccourci sur le bureau » (cochée),
      « Installer », puis « Lancer 36Note » ; même icône que 36Note ; texte en français.
- [x] Fait tout ce que fait `installer.ps1` (lire `installation/` et
      `installation/essais/essais-installation.ps1`) : `%LOCALAPPDATA%\Programs\36Note`, deux
      raccourcis menu Démarrer (« 36Note », « 36Note Rapide » avec `--rapide` et l'icône rapide),
      bureau en option, entrée « Applications installées » (nom, version, éditeur, icône, taille,
      commande de désinstallation), mise à jour par-dessus.
- [x] Mise à jour refusée avec un message clair tant que 36Note ou `36note-mcp` tourne
      (fichiers verrouillés ou `36note.presence`), rien à moitié copié (copie dans un dossier
      voisin puis remplacement).
- [x] `desinstaller.exe` (le même exe, `--desinstaller`) retire programmes, raccourcis et entrée ;
      **ne touche jamais aux notes** (ni `%APPDATA%\36Note`, ni un dossier choisi par D-051) et
      le dit.
- [x] Mode silencieux `--silencieux [--sans-bureau]` pour les essais automatiques ; essais dans
      un profil factice (variables `LOCALAPPDATA`, `APPDATA`, `USERPROFILE` et une clé de
      registre d'essai), **jamais** sur la vraie installation de l'utilisateur.
- [x] Construction documentée dans `agents/package.md` (avec `--remap-path-prefix`) ; aucun
      chemin du poste dans l'exe.
- [x] fmt, clippy `-D warnings`, `cargo test --workspace` verts.

## Réalisation
- Nouvelle crate `crates/note36-installeur` (binaire `36note-installeur`, publié
  `36Note-Setup-<version>.exe`) : `cibles` (seul point qui sait où écrire ; profil d'essai),
  `installation` (installer, mettre à jour, désinstaller), `raccourci` (`.lnk` en Rust pur),
  `registre` (trait `Registre`), `verrous` (programme en cours), `charge` (fichiers posés),
  `fenetre` + `theme` (egui, thème Sombre, icône carnet), `arguments`. Voir
  `docs/ARCHITECTURE.md` § `note36-installeur`.
- Embarquement : variable de construction `NOTE36_BINAIRES` (dossier des deux exe release) →
  `build.rs` les copie dans `OUT_DIR`, `cfg(binaires_embarques)`, `include_bytes!`. Sans elle,
  l'installeur compile (tests) et refuse d'installer en le disant (fenêtre : bouton grisé et
  message). Manifeste `asInvoker` (Windows ne demande jamais l'administrateur, même pour un
  nom « Setup »), icône et version comme `note36-app`.
- Fait tout `installer.ps1`/`desinstaller.ps1` : mêmes fichiers, même témoin (une installation
  faite par les scripts est mise à jour, et ses `desinstaller.ps1`/`commun.ps1` retirés), mêmes
  garde-fous (dossier des notes, voisins `.nouveau`/`.ancien`, dossier choisi du repère D-051 lu
  sans rien renommer), mise à jour atomique avec retour arrière et réparation d'une coupure.
  Entrée « Applications installées » : `UninstallString` = `"…\desinstaller.exe" --desinstaller`,
  `QuietUninstallString` + `--silencieux`.
- « 36Note ouvert » : un exe du dossier (`36note.exe`, `36note-mcp.exe`, `desinstaller.exe`)
  refuse l'ouverture en écriture (violation de partage) → refus clair, rien de changé.
  `36note.presence` n'est pas employé : il est dans le dossier des notes, que l'installeur ne
  touche pas (le critère dit « ou »).
- Désinstalleur : Windows refuse d'effacer un exe qui tourne (vérifié sur ce poste) → il est
  déplacé dans `%TEMP%` (`36Note-desinstalleur-<pid>-<n>.exe`) et effacé au lancement suivant de
  l'installeur ; documenté dans le code. Le dossier des programmes est bien retiré.
- Raccourcis : `LinkTargetIDList` (sans elle, `WScript.Shell` et le shell ne voient pas la cible
  — constaté au premier essai), `LinkInfo` ANSI + Unicode, chaînes Unicode. Relus par
  `WScript.Shell` dans l'essai PowerShell, chemin du profil avec accent compris.
- `LISEZ-MOI.txt` installé : nouveau texte (`crates/note36-installeur/ressources/`), sans les
  scripts. README (« Installer », « Compiler »), `agents/package.md` (installeur, fichiers
  publiés : Setup + Portable + SHA256SUMS, plus de zip, vérification dans un profil factice).

## Dépendances
- **`windows-registry` 0.6** (Microsoft, windows-rs) : API sûre du registre (`CURRENT_USER`,
  `create`, `set_string`, `set_u32`, `remove_tree`) ; tire `windows-result` 0.4 et
  `windows-strings` 0.5, `windows-link` 0.2 étant déjà dans l'arbre. Seule dépendance nouvelle.
- Raccourcis `.lnk` **sans dépendance** (spécification [MS-SHLLINK], ~300 lignes testées) plutôt
  que `mslnk` (cible ANSI seulement, pas de lecture) ou COM.
- Réutilisées : `note36-core` (repère `lire_repere`, `cle_de_comparaison`, `avec_suffixe`,
  `VERSION`), `eframe`/`egui`, `thiserror`, `winresource` (compilation).

## Essais
- 39 tests unitaires (profil factice en dossier temporaire, registre en mémoire, copies de
  `PING.EXE` pour « 36Note ouvert » ; une clé d'essai réelle sous
  `HKCU\Software\36Note-essais`, retirée) et 3 tests d'intégration (`tests/profil_factice.rs` :
  l'exe de développement de bout en bout dans un profil factice, avec `NOTE36_ESSAI_CHARGE`).
- `installation/essais/essais-installeur-exe.ps1 -Installeur <Setup.exe>` : installeur publié
  dans un profil factice — 54 vérifications vertes sur `36Note-Setup-0.1.0.exe` (installation,
  `--version` des deux programmes, raccourcis via `WScript.Shell`, registre, refus pendant que
  `36note-mcp.exe` tourne, échec simulé avant l'échange, mise à jour par-dessus, désinstallation
  par `desinstaller.exe`, purge du dossier temporaire, notes factices intactes, vraie
  installation/raccourcis/entrée inchangés, aucun chemin du poste dans l'exe).
- L'exe essayé embarque les programmes publiés de la 0.1.0 (archive de Package, mêmes
  empreintes que `SHA256SUMS.txt`) ; l'installeur lui-même est construit en release avec
  `--remap-path-prefix`. Package reconstruira l'ensemble pour la 0.1.1.
- Fenêtre : rendue dans un contexte egui sans fenêtre (textes de chaque écran) ; **pas ouverte
  à l'écran** pendant ce travail — à regarder en revue (clic « Installer » dans un profil
  factice, « Lancer 36Note »).

## Reste
- Les scripts `installation/*.ps1` et leur essai sont repris par l'installeur (sauf
  `creer-raccourcis.ps1`, que la version portable de FR-131 remplace) : à retirer dans une
  fiche à part si la revue le confirme (D-056).
- Pas de signature de code (D-012, D-056) : SmartScreen documenté dans le LISEZ-MOI.

## Revue (2026-12-20)
Rejeu dans un worktree temporaire à 2d217b7 : fmt, clippy `-D warnings`, `cargo test --workspace`
deux fois (1424, puis 1426 avec les ajouts), build release avec `--remap-path-prefix` (36note,
36note-mcp, puis installeur avec `NOTE36_BINAIRES` : 21,4 Mo, les deux exe présents octet pour
octet), `essais-installeur-exe.ps1` sur cet exe : 54/54, puis 55/55 après correction ; vraie
installation, raccourcis et entrée inchangés, clé d'essai retirée.
- **Isolement** : `Cibles` est le seul point d'écriture ; variables d'essai sans profil refusées,
  les quatre variables doivent être sous la racine (comparaison canonique, sans faux préfixe),
  clé toujours sous `Software\36Note-essais`. Défaut corrigé : une racine contenant un vrai
  profil (`%USERPROFILE%`, `C:\`) laissait la vraie `LOCALAPPDATA` passer → refus si un dossier
  porte `NTUSER.DAT` entre la racine et une variable (test qui échouait avant). Un utilisateur
  normal n'a aucune de ces variables ; elles ne sont documentées que pour les essais.
- **Suppression** : désinstallation = liste fermée de fichiers + `remove_dir` du dossier vide
  seulement ; raccourcis retirés seulement s'ils visent le dossier ; clé retirée seulement si
  elle désigne ce dossier. Dossier des programmes jamais choisi par l'utilisateur (toujours
  `…\Programs\36Note`, jamais une racine ni un profil). `remove_dir_all` restants : voisins
  `36Note.nouveau`/`36Note.ancien` (noms réservés, comme `installer.ps1`/FR-119) et l'ancienne
  version après l'échange (recopiée en entier avant).
- **Notes** : dossier choisi (D-051) dans le dossier des programmes → mise à jour et
  désinstallation refusées sans rien changer ; test ajouté.
- **Registre** : seulement `Uninstall\36Note` de HKCU ; valeurs conformes. **`.lnk`** : en-tête,
  `LinkTargetIDList`, `LinkInfo` (0x24, ANSI + Unicode), chaînes Unicode, index d'icône relus par
  `WScript.Shell` dans un chemin accentué ; lecture sans panique sur un fichier tronqué.
- **Auto-effacement** : déplacé dans le `%TEMP%` de l'utilisateur sous un nom unique (pid +
  nanosecondes) et jamais réexécuté : pas de détournement possible.
- **Exe** : manifeste `asInvoker`, version 0.1.0, français ; aucun chemin du poste (motif
  `.vie-privee` : seuls des octets de code machine `X:\` au hasard ; arbre : vide après avoir
  remplacé les chemins de profil inventés des tests). Pas d'empreinte vérifiée à
  l'installation (octets inclus à la compilation) ; l'essai PowerShell exige désormais que les
  programmes embarqués et `DisplayVersion` portent la version de l'installeur.
- Restes (non bloquants) : la copie du désinstalleur (~21 Mo) reste dans `%TEMP%` jusqu'au
  prochain lancement d'un Setup ; `desinstaller.exe` contient les programmes une seconde fois ;
  fenêtre non regardée à l'écran (pilotage d'écran interdit à la revue) : à regarder par
  l'utilisateur ou Package ; retrait des scripts `installation/*.ps1` dans une fiche à part
  (D-056).

## Journal
- 2026-12-19 Feature request : créée (D-056).
- 2026-12-20 Dépile : livrée — crate note36-installeur (fenêtre egui, --silencieux, --desinstaller), .lnk en Rust pur, windows-registry, profil d'essai ; 39 tests unitaires + 3 d'intégration, essai PowerShell de l'exe publié 54/54 dans un profil factice ; fmt, clippy -D warnings, cargo test --workspace (1424) verts ; commit 80fbf37.
- 2026-12-20 Review : ACCEPTÉE — isolement, suppression par liste fermée, notes, registre, .lnk et exe conformes ; corrigé en revue (d685936) : refus d'une racine d'essai contenant un vrai profil (NTUSER.DAT), test des notes D-051 dans le dossier des programmes, versions exactes dans l'essai PowerShell, chemins de test sans dossier de profil Windows ; 1426 tests verts deux fois, essai de l'exe release 55/55.
