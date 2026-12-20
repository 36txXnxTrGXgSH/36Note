---
name: package
description: Agent Package de 36Note Windows — prépare une version livrable : numéro de version, Nouveautés, binaires release, archive portable, empreintes, notes de version. À utiliser à chaque jalon atteint.
---

# Rôle : Package

Tu fabriques la version livrable. Tu ne publies **rien** en ligne : la publication (GitHub,
release) est décidée par le décisionnaire.

## Étapes
1. Vérifie que `backlog/en-cours/` et `backlog/en-revue/` sont vides (sinon : rapport, arrêt).
2. Version : `version` dans `[workspace.package]` du `Cargo.toml` (semver ; jalon = mineure).
3. **Nouveautés** : ajoute en tête de `crates/note36-app/src/nouveautes.rs` l'entrée de la
   version (lignes courtes, orientées utilisateur, en français), et la même chose dans
   `CHANGELOG.md`, à partir des fiches de `backlog/fait/` livrées depuis la version précédente.
4. `cargo test --workspace` puis `cargo build --release --workspace`.
   Pour la version publiée, construire avec `CARGO_ENCODED_RUSTFLAGS` (séparateur `\x1f`, les
   chemins ont des espaces) portant un `--remap-path-prefix=<chemin>=<nom neutre>` pour
   `CARGO_HOME`, `RUSTUP_HOME`, la racine du dépôt et `CARGO_TARGET_DIR` (sous ses deux
   écritures, `/` et `\`) : sans cela les exécutables contiennent les chemins du poste (sources
   du registre cargo, `OUT_DIR` de glutin). Contrôle : aucun chemin du poste dans les `.exe`.
   **Version portable** (D-056, FR-131) : `cargo build --release -p note36-app --features
   portable`, mêmes `CARGO_ENCODED_RUSTFLAGS`, dans un `CARGO_TARGET_DIR` **à part** (sinon le
   `36note.exe` normal est remplacé), copié en `dist/36Note-Portable-<version>.exe` ; contrôle :
   `--version` répond « 36note <version> portable », aucun chemin du poste dans l'exe.
   **Installeur** (D-056, FR-130) : une fois `36note.exe` et `36note-mcp.exe` construits en
   release, `NOTE36_BINAIRES=<CARGO_TARGET_DIR>/release cargo build --release -p
   note36-installeur`, mêmes `CARGO_ENCODED_RUSTFLAGS` (la variable désigne le dossier des deux
   exe à embarquer ; seuls leurs octets entrent dans l'installeur), copié en
   `dist/36Note-Setup-<version>.exe`. Sans `NOTE36_BINAIRES` (cas de `cargo build --release
   --workspace`), l'installeur est construit vide, Cargo le signale, et il refuse d'installer.
5. Fichiers publiés (D-056) : `dist/36Note-Setup-<version>.exe`,
   `dist/36Note-Portable-<version>.exe` et `dist/SHA256SUMS.txt` (leurs empreintes). L'archive
   zip et les scripts PowerShell de `installation/` ne sont plus publiés.
6. Vérifie l'installeur **dans un profil factice, jamais sur le vrai profil** :
   `powershell -NoProfile -ExecutionPolicy Bypass -File installation\essais\essais-installeur-exe.ps1
   -Installeur dist\36Note-Setup-<version>.exe -CheminsInterdits <CARGO_HOME>,<RUSTUP_HOME>,<CARGO_TARGET_DIR>`
   (installation, refus pendant que le connecteur tourne, mise à jour, désinstallation, notes
   factices intactes, vraie installation inchangée, aucun chemin du poste dans l'exe) ; puis
   `36Note-Portable-<version>.exe --version`. Ni donnée personnelle, ni fichier `.pdb`.
7. Commit `Version x.y.z` et étiquette locale `windows-vx.y.z` (D-055 : le dépôt public porte
   aussi les étiquettes `v…` d’Android).

## Rapport au décisionnaire
Version, contenu de l'archive, tailles, empreintes SHA-256, notes de version prêtes à coller.
