# FR-092 — Installeur et raccourcis « 36Note » / « 36Note Rapide »
- Priorité : P2
- Jalon : M5 · Crates : dist · Dépend de : FR-091
- Taille : M

## Besoin
Installer 36Note proprement, avec ses deux raccourcis (cahier § 1), et le désinstaller sans laisser
de traces hors des données de l'utilisateur.

## Critères d'acceptation
- [x] Installation par utilisateur, sans droits d'administrateur, dans
      `%LOCALAPPDATA%\Programs\36Note` : `36note.exe`, `36note-mcp.exe`, `LISEZ-MOI.txt`.
- [x] Raccourcis du menu Démarrer « 36Note » (`36note.exe`) et « 36Note Rapide »
      (`36note.exe --rapide`, icône index 1) ; raccourcis du bureau en option.
- [x] Entrée dans « Applications installées » ; désinstallation : programmes et raccourcis retirés,
      `%APPDATA%\36Note` **conservé** sauf case cochée « Supprimer aussi mes notes » (avec
      avertissement).
- [x] Mise à jour par-dessus une version précédente sans perte de données.
- [x] L'archive portable de Package gagne un script `creer-raccourcis.ps1` équivalent.
- [ ] Vérification notée sur Windows 10 et Windows 11.

## Question au décisionnaire
Outil d'installation (Inno Setup, WiX / `cargo-wix`, ou simple script PowerShell) et signature de
code (sans signature, SmartScreen avertira à chaque téléchargement).

## Notes de livraison
- Outil : **aucun logiciel externe** — scripts PowerShell 5.1 (présent sur Windows 10 et 11),
  comme le prévoit D-012 ; rien à télécharger, ni pour construire ni pour installer. Les scripts
  sont versionnés dans `installation/` (`/dist/` est ignoré par git) ; Package les copie dans
  l'archive à côté des deux exécutables : `installer.bat`, `installer.ps1`, `desinstaller.ps1`,
  `commun.ps1`, `creer-raccourcis.ps1`, `LISEZ-MOI.txt` (texte prêt, à relire à chaque version).
  Proposition au décisionnaire : ajouter ces fichiers à l'étape 5 de `agents/package.md`.
- `installer.ps1` (double-clic : `installer.bat`) : sans droits d'administrateur, copie dans
  `%LOCALAPPDATA%\Programs\36Note` (`.nouveau` puis remplacement), raccourcis « 36Note » et
  « 36Note Rapide » (`--rapide`, icône 1 de `build.rs`) dans le menu Démarrer, `-Bureau` pour le
  bureau, entrée HKCU `Uninstall\36Note` (version lue dans la ressource de l'exe,
  `UninstallString` et `QuietUninstallString` vers `desinstaller.ps1`). Mise à jour par-dessus :
  même commande ; refusée tant que 36note.exe ou 36note-mcp.exe tournent depuis ce dossier.
- `desinstaller.ps1` : **ne touche jamais aux notes** (consigne du décisionnaire, plus stricte
  que la case « Supprimer aussi mes notes » de la fiche, qui n'est donc pas proposée : le
  message et LISEZ-MOI disent où elles restent et comment les effacer soi-même). Refuse un
  dossier sans le témoin `.36note-installation` ; retire les raccourcis qui visent
  l'installation (pas ceux d'une autre copie), l'entrée, puis la seule liste fermée des
  fichiers posés ; le dossier n'est supprimé que vide. Les deux scripts refusent un dossier des
  programmes qui contient le dossier des notes ou s'y trouve.
- `creer-raccourcis.ps1` : version portable, raccourcis vers le `36note.exe` de son dossier,
  `-Retirer`.
- Nom du raccourci rapide : « 36Note Rapide » (fiche, cahier § 1 et D-012).
- SmartScreen (pas de signature, D-012) : expliqué dans LISEZ-MOI ; les fichiers ne sont pas
  débloqués par le script.
- Essais : `powershell -NoProfile -ExecutionPolicy Bypass -File installation\essais\essais-installation.ps1`
  → 58 vérifications, 0 échec (Windows 11), entièrement dans un dossier temporaire supprimé à
  la fin : chemins redirigés, `-SansInscription` (registre jamais écrit), `%APPDATA%` redirigé
  vers des notes inventées dont l'empreinte SHA-256 est vérifiée après chaque étape ;
  programmes factices = copies de PING.EXE (l'essai « 36Note ouvert » lance l'une d'elles, puis
  l'arrête). Couvre : fichiers posés, raccourcis (cible, arguments, icône, dossier de travail),
  valeurs de l'entrée de désinstallation, mise à jour (remplacement, aucun `.nouveau` laissé,
  raccourcis gardés), refus si ouvert, désinstallation (fichier étranger et raccourci d'une
  autre copie gardés, puis dossier retiré), garde-fous (dossier sans témoin, dossier des notes,
  archive incomplète), version portable, absence de tout accès réseau dans les scripts.
- **Reste à faire à la main** (critère non coché, aucune installation sur ce poste) : sur
  Windows 10 et sur Windows 11, avec l'archive release de Package — double-clic sur
  `installer.bat`, raccourcis et icônes dans le menu Démarrer, 36Note dans « Applications
  installées » (nom, version, icône), désinstallation depuis cet écran, notes conservées,
  réinstallation par-dessus une version précédente.

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-19 Dépile : prise en charge (outil : scripts PowerShell de D-012, aucun logiciel externe).
- 2026-12-19 Dépile : livré en revue (vérification Windows 10/11 à faire à la main, voir Notes) — commit 7508176.
- 2026-12-19 Review : ACCEPTÉE — scripts relus ; essais `installation/essais/essais-installation.ps1` rejoués au commit e5c5a2b (après lecture : tout dans un dossier temporaire, `-SansInscription` partout, aucun registre écrit) : 58 vérifications, 0 échec ; rejoués aussi, copie modifiée par la revue, dans un dossier « Dossier é à ü & co » (archive, programmes, raccourcis et profil avec espaces, accents et `&`) : 58/0 ; `installer.bat` lancé depuis ce dossier vers des dossiers temporaires puis désinstallé : correct. Vérifié : sans droits admin, aucun accès réseau, désinstallation qui refuse un dossier sans témoin, ne retire que sa liste fermée et jamais `%APPDATA%\36Note` (empreinte vérifiée), refus si 36note.exe ou 36note-mcp.exe tournent depuis le dossier, garde-fou dossier des notes, BOM UTF-8 pour PowerShell 5.1, `-LiteralPath` partout, `$ErrorActionPreference = 'Stop'`. Critère « Windows 10 et 11 » laissé à la vérification manuelle (non bloquant, consigne du décisionnaire). Remarques mineures : `UninstallString` ne passe pas `-Destination` et `desinstaller.ps1` vise par défaut `%LOCALAPPDATA%\Programs\36Note` plutôt que son propre dossier (`$PSScriptRoot`) — sans effet pour une installation normale ; une mise à jour interrompue entre deux fichiers peut laisser deux exécutables de versions différentes (aucune perte de notes).
