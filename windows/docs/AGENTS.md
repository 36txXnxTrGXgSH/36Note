# L'équipe d'agents de 36Note

Le projet est construit en **codage agentique** : cinq rôles, une file de fiches, un
décisionnaire. Chaque agent est une session d'IA qui lit son rôle dans `agents/<rôle>.md`, puis
le cahier des charges (`docs/CAHIER-DES-CHARGES.md`) et l'architecture (`docs/ARCHITECTURE.md`).

```
 idée / demande ──► [Feature request] ──► backlog/a-faire/FR-xxx.md
                                              │
                         [Dépile] prend la fiche prête la plus prioritaire
                                              │  code + tests + doc
                                              ▼
                                     backlog/en-revue/FR-xxx.md
                                              │
                         [Review] relit, teste, tranche
                          ├─ refus motivé ──► backlog/a-faire (avec remarques)
                          └─ accepté ──────► backlog/fait/FR-xxx.md
                                              │
          [Maintien] en continu : dépendances, dette, compatibilité Android, disque
          [Package]  à chaque jalon : version, Nouveautés, binaires, archive, empreintes
```

| Rôle | Fichier | Écrit dans |
|---|---|---|
| Feature request | `agents/feature-request.md` | `backlog/a-faire/` uniquement |
| Dépile | `agents/depile.md` | code, tests, doc ; déplace la fiche vers `en-revue/` |
| Review | `agents/review.md` | `backlog/` (verdict dans la fiche) ; corrections mineures seulement |
| Maintien | `agents/maintien.md` | dépendances, outillage, `backlog/a-faire/` (fiches de dette) |
| Package | `agents/package.md` | `CHANGELOG.md`, `crates/note36-app/src/nouveautes.rs`, `dist/` |

## Le décisionnaire
Claude (la session principale) orchestre : il lance les agents, arbitre les désaccords, tranche
les questions d'architecture et fusionne. **L'utilisateur n'est consulté qu'en cas de gros
blocage** (choix irréversible, coût, donnée personnelle, publication publique).

## Règles communes à tous les agents
1. Lire `docs/CAHIER-DES-CHARGES.md` avant toute chose ; les décisions « DÉCIDÉ » sont fermes.
2. Français partout : interface, commentaires, documentation, messages de commit.
3. Jamais de donnée personnelle : notes de test **inventées** ; jamais de chemin du poste
   (dossier utilisateur, disque de développement) dans le code ou la doc publique ; jamais de clé
   ni de mot de passe.
4. `cargo fmt`, `cargo clippy --workspace --all-targets -- -D warnings` et
   `cargo test --workspace` verts avant de rendre une fiche.
5. Un seul `target/` (disque presque plein) ; ne jamais copier le dépôt.
6. Commits locaux uniquement, identité du dépôt ; **jamais de `git push`** : la publication est
   décidée par le décisionnaire.
7. Une fiche = un commit (ou quelques-uns), message `FR-xxx : <titre>`.
8. **Commits par chemins uniquement** : `git commit -m "…" -- <tes fichiers>`. Jamais
   `git add` suivi d'un `git commit` sans chemins : plusieurs agents partagent l'index, et un
   commit sans chemins emporte les fichiers indexés par les autres (incident de FR-020/FR-029).
   Pour un fichier partagé modifié aussi par un autre agent, ne commiter que ses propres lignes.
9. `cargo fmt -p <ta crate>` plutôt que `--all` quand d'autres agents ont un chantier en cours.
10. **Fichier partagé modifié aussi par un autre agent** (`lib.rs`, `ARCHITECTURE.md`,
    `Cargo.toml`) : `git commit -- <chemin>` emporterait ses lignes. Construire le commit dans un
    **index privé** contenant HEAD + tes seules lignes :
    ```bash
    ANCIEN=$(git rev-parse HEAD)
    export GIT_INDEX_FILE=.git/index-$$; git read-tree "$ANCIEN"
    T=$(mktemp); M=$(mktemp)   # fichiers temporaires À NOM UNIQUE, jamais /tmp/lib.rs ni message.txt partagés
    git show "$ANCIEN":crates/note36-core/src/lib.rs > "$T"   # puis y ajouter TES lignes
    git update-index --add --cacheinfo 100644,$(git hash-object -w "$T"),crates/note36-core/src/lib.rs
    git add <tes fichiers propres>   # dans l'index privé
    NOUVEAU=$(git commit-tree $(git write-tree) -p "$ANCIEN" -F "$M")   # message écrit dans "$M"
    git update-ref refs/heads/main "$NOUVEAU" "$ANCIEN"   # REFUSE si main a bougé entre-temps
    rm -f "$GIT_INDEX_FILE" "$T" "$M"; unset GIT_INDEX_FILE   # supprimer SEULEMENT ses propres fichiers
    git reset -q -- <tes chemins>   # remettre l'index partagé d'accord sur tes seuls chemins
    ```
    Si `update-ref` refuse, **recommencer depuis le nouveau HEAD** (jamais forcer) : un index
    privé construit sur un HEAD périmé effacerait le commit d'un autre agent (incident
    FR-004/FR-072). Vérifier ensuite que HEAD compile seul (`git stash` interdit : il toucherait
    le travail des autres) — au minimum, que tout module déclaré dans le commit y est présent.
11. **Même règle pour un simple changement de fiche ou de journal** fait par index privé : toujours
    `commit-tree` + `update-ref` avec l'ancienne valeur. `git commit -- <chemins>` sur l'index
    partagé reste permis pour des fichiers que toi seul modifies.
12. **Un dossier temporaire par agent** (ex. `<travail>/tmp-36note/<ton-nom>/` ou ton scratchpad),
    créé au démarrage : scripts, messages de commit et fichiers intermédiaires y vivent, avec des
    noms uniques (`mktemp -p`). **Ne jamais exécuter ni modifier le script d'un autre agent**,
    ni réutiliser un fichier de `/tmp` que tu n'as pas créé dans la même commande (incidents
    edace8b et 7c24199).

## Format d'une fiche (`backlog/<état>/FR-xxx-titre-court.md`)
```markdown
# FR-012 — Titre court
- Priorité : P1 (P0 bloquant · P1 jalon courant · P2 ensuite · P3 un jour)
- Jalon : M1 · Crates : note36-core · Dépend de : FR-003, FR-007
- Taille : S / M / L

## Besoin
Pourquoi, pour qui, en une ou deux phrases.

## Critères d'acceptation
- [ ] vérifiable, testable, sans ambiguïté
- [ ] …

## Notes techniques
Pistes, pièges connus, références (fichiers Android à lire…).

## Journal
- 2026-12-13 Feature request : créée.
- … Dépile : livrée, commit abc1234, tests ajoutés.
- … Review : ACCEPTÉE / REFUSÉE — motifs.
```

## Jalons
- **M1 — Socle** : modèle, chiffrement compatible, stockage, connecteur MCP minimal, fenêtre
  vide qui s'ouvre dans les deux modes.
- **M2 — Notes rapides** utilisables au quotidien.
- **M3 — Vue complète** (portefeuilles, sections, pages, éditeur riche, tableaux, images).
- **M4 — Synchronisation** (fichier, puis téléphone) et écran de conflits.
- **M5 — Thèmes, finitions, installeur, publication.**
