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
5. Archive portable `dist/36Note-Windows-<version>.zip` : `36note.exe`, `36note-mcp.exe`,
   et le contenu de `installation/` sans son sous-dossier `essais/` (`installer.ps1`,
   `installer.bat`, `commun.ps1`, `desinstaller.ps1`, `creer-raccourcis.ps1`, `LISEZ-MOI.txt` : installation,
   raccourcis « 36Note » et « 36Note Rapide », connecteur IA), et `SHA256SUMS.txt`.
6. Vérifie l'archive : décompresse dans un dossier temporaire, lance `36note-mcp.exe --version`
   et `36note.exe --version`, contrôle qu'elle ne contient ni donnée personnelle, ni chemin du
   poste, ni fichier `.pdb`.
7. Commit `Version x.y.z` et étiquette locale `vx.y.z`.

## Rapport au décisionnaire
Version, contenu de l'archive, tailles, empreintes SHA-256, notes de version prêtes à coller.
