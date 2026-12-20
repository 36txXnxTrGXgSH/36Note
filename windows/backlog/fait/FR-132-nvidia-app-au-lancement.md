# FR-132 — NVIDIA App se lance avec 36Note
- Priorité : P2 · Jalon : 0.1.2 · Crates : note36-app (rendu), docs
- Taille : S (enquête mesurée puis décision)

## Besoin
L'utilisateur (PC avec carte NVIDIA et NVIDIA App installée) voit « NVIDIA App » (5 processus,
≈ 200 Mo) démarrer quand il lance 36Note. Constat du décisionnaire le 2026-12-20 : non reproduit
en 15 s, mais le processus 36note charge `nvoglv64.dll` (pilote OpenGL) **et `nvspcap64.dll`**
(capture ShadowPlay/overlay injectée par NVIDIA dans les applications 3D) : eframe dessine en
OpenGL (`glow`), donc NVIDIA traite 36Note comme un jeu.

## Critères d'acceptation
- [x] Mesure reproductible (script dans `tests/` ou `installation/essais/`, données
      `NOTE36_DONNEES` temporaires) : modules NVIDIA chargés par le processus et processus NVIDIA
      démarrés pendant 30 s, pour le rendu actuel (`glow`) et pour `wgpu` (back-end DX12 puis
      DX11/« low power ») — au minimum ; le résultat chiffré est consigné dans la fiche.
- [x] Décision consignée dans `docs/DECISIONS.md` : garder `glow`, passer à `wgpu`, ou autre
      (préférence `PowerPreference::LowPower`, etc.) selon ce qui évite l'injection
      `nvspcap64.dll` / la détection comme jeu **sans** dégrader l'affichage (netteté, latence de
      frappe, démarrage < 1 s, poids de l'exe : mesurés avant/après).
- [x] Si rien côté code ne l'évite : section « 36Note et NVIDIA App » dans le README (comment
      exclure 36note.exe de l'overlay dans NVIDIA App) et le dire.
- [x] Version portable et installeur inchangés dans leur comportement ; fmt, clippy
      `-D warnings`, `cargo test --workspace` (avec et sans `portable`) verts.

## Résultat de la mesure (2026-12-20)
`installation/essais/mesure-nvidia.ps1`, 30 s par essai, `NOTE36_DONNEES` temporaire ; RTX 3080
seule (plus un écran virtuel Parsec), pilote 621.14 ; la superposition NVIDIA (5 processus
« NVIDIA Overlay » + `nvsphelper64`) tournait déjà depuis l'ouverture de session. Sonde :
`installation/essais/sonde-rendu/` (fenêtre egui minimale, même eframe 0.32.3).

| Essai | Première image (debug) | Modules `nv*` chargés | `nvspcap64.dll` | Processus NVIDIA apparus |
|---|---|---|---|---|
| 36note, glow (actuel) | 366 ms | 3 : nvoglv64, nvgpucomp64, nvspcap64 | oui | 0 |
| sonde glow | 246 ms | 3 (mêmes) | oui | 0 |
| sonde wgpu DX12 | 640 ms | 6 : nvldumdx, nvwgf2umx, nvgpucomp64, nvmemmapstoragex, nvppex, nvspcap64 | oui | 0 |
| sonde wgpu DX12 « low power » | 410 ms | 6 (même carte : une seule) | oui | 0 |
| sonde wgpu Vulkan | 952 ms | 10 (dont nvapi64, nvoglv64, nvrtum64) | oui | 0 |
| sonde wgpu GL | 276 ms | 3 | oui | 0 |
| sonde wgpu DX12 sur WARP (logiciel) | 350 ms | 6 (l'énumération des cartes charge le pilote) | oui | 0 |

DX11 : wgpu 25 n'a plus ce back-end. Aucun rendu n'évite l'injection : **glow gardé** (D-058),
section « 36Note et NVIDIA App » dans le README. Limite : la superposition tournant déjà, son
**démarrage** provoqué par 36Note n'a pas pu être observé sans arrêter des processus NVIDIA
(exclu) ; 36Note ne lance ni n'appelle rien de NVIDIA (aucune API NVIDIA dans le code).

## Journal
- 2026-12-20 Dépile : livrée — script de mesure (modules du seul processus lancé, processus
  NVIDIA apparus, première image ; observation seulement, rien de NVIDIA arrêté ni modifié) et
  sonde de rendu autonome hors espace de travail ; 7 essais chiffrés ci-dessus : `nvspcap64.dll`
  injecté avec glow, wgpu DX12 (dont low power et WARP), Vulkan et GL. Décision D-058 : glow
  gardé, aucun changement de rendu (donc rien à mesurer avant/après ; portable et installeur
  inchangés) ; README « 36Note et NVIDIA App ». Aucun code de l'application modifié ; tests
  `--workspace` avec et sans `portable` : tout vert ; commit afe2ef9. À vérifier par la revue : le libellé exact de
  l'interrupteur de la superposition dans la version française de NVIDIA App (écrit
  « NVIDIA Overlay », sans chemin de menu), et l'absence d'exclusion par programme dans NVIDIA App
  (non vérifiable ici sans toucher aux réglages NVIDIA).
- 2026-12-20 Review : ACCEPTÉE après corrections de la revue — script rejoué deux fois (debug,
  6 et 4 s) : mêmes 3 modules (`nvoglv64`, `nvgpucomp64`, `nvspcap64`), première image 324 et
  352 ms, aucun processus NVIDIA apparu, 12 processus NVIDIA avant et après, aucun dossier
  temporaire restant ; seul le processus lancé est arrêté. Corrigé : (1) le dossier temporaire
  restait si le lancement échouait (exe introuvable) → `try/finally`, vérifié ; (2) README
  rendu prudent : plus de libellé « NVIDIA Overlay » ni d'Alt+Z non vérifiés, plus de « toute
  application », mesure « sur un poste » et « dans une fenêtre d'essai » pour les autres rendus,
  réglage décrit génériquement (intitulé variable selon la version) ; (3) la sonde ignore son
  `target/` (le `/target/` de la racine ne la couvre pas) ; « 8 essais » → 7 (le tableau en
  compte 7). Sonde : paquet autonome (`[workspace]` vide, `publish = false`), hors des membres
  de l'espace de travail, donc sans effet sur `cargo test --workspace` ; rustfmt propre ; aucun
  chemin du poste (contrôle vie privée vide sur ses fichiers) : elle peut être publiée avec
  `installation/essais/`. Rejeu fmt/clippy/tests avec et sans `portable` vert.
