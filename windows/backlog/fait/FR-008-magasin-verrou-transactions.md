# FR-008 — Magasin : verrou entre processus et transactions
- Priorité : P0
- Jalon : M1 · Crates : note36-core · Dépend de : FR-007
- Taille : M

## Besoin
L'application (deux fenêtres possibles), le connecteur IA et la synchronisation écrivent les mêmes
données : un seul point d'écriture, et jamais une modification qui en efface une autre
(ARCHITECTURE.md, « Règles »).

## Critères d'acceptation
- [x] Verrou exclusif entre processus sur un fichier dédié `36note.lock` (jamais sur le fichier de
      données), par une crate éprouvée (`fs4` ou `fd-lock`) : aucun `unsafe` dans notre code.
- [x] `Magasin::modifier(|base: &mut Vec<Item>| -> Result<R, E>) -> Result<R, ErreurMagasin>` :
      prend le verrou (attente au plus 5 s, sinon `Occupe`), **relit** le fichier si son empreinte
      (taille, date, SHA-256) a changé depuis la dernière lecture, applique la fermeture, écrit
      atomiquement (FR-007), relâche le verrou. Si la fermeture échoue, rien n'est écrit.
- [x] `Magasin::lire() -> Arc<Vec<Item>>` : instantané sans verrou exclusif (le renommage atomique
      garantit un fichier complet).
- [x] Test multi-processus : deux processus fils font chacun 200 `modifier` qui ajoutent une note
      → 400 notes à la fin, fichier valide.
- [x] Test multi-fils : 8 fils × 100 modifications → aucune perdue.
- [x] Un processus tué en tenant le verrou ne bloque pas les autres : le verrou du système est
      libéré, l'autre processus l'obtient en moins d'une seconde (test).
- [x] `modifier` écrit toujours avant de rendre la main ; le regroupement des frappes est la
      responsabilité de l'appelant (FR-039).
- [x] Les mêmes transactions servent à `meta-pc.json`, `config.json`, `corbeille.json`,
      `ia-journal.jsonl` (verrou commun ou un par fichier, documenté dans ARCHITECTURE.md).

## Notes techniques
- Nouvelle dépendance à déclarer dans `[workspace.dependencies]` (Maintien informé).
- Documenter dans `docs/ARCHITECTURE.md` le module `magasin` et la règle « toute écriture passe
  par `modifier` ».

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-13 Dépile : livrée — `Magasin` (`ouvrir`, `verrouiller`, `lire`, `modifier`), 7 tests
  unitaires + 2 tests multi-processus (`tests/magasin_processus.rs` : le binaire de test se
  relance lui-même ; 2 × 200 modifications → 400 notes ; fils tué en tenant le verrou → verrou
  obtenu en moins d'une seconde). Écarts à relire : (1) verrou par la **bibliothèque standard**
  (`File::lock`, stable depuis Rust 1.89) plutôt que `fs4`/`fd-lock` : même appel système
  (`LockFileEx`), aucune dépendance ni `unsafe` ; (2) `modifier` rend `Result<R, E>` avec
  `E: From<ErreurMagasin>` (avec `E = ErreurMagasin`, c'est la signature de la fiche) pour que
  l'appelant garde son erreur typée ; (3) `lire()` rend un `Result` (données illisibles) ;
  (4) attente du verrou bloquante dans un fil auxiliaire : la première version, par essais
  répétés, affamait des fils (8 × 100 → `Occupe`) ; (5) un seul verrou `36note.lock` pour tous
  les fichiers du dossier (documenté dans ARCHITECTURE.md), les transactions sur les autres
  fichiers arrivent avec FR-010 (`meta-pc.json`, `config.json`), FR-013 et FR-014. Commit
  « FR-008 : Magasin : verrou entre processus et transactions ».
- 2026-12-13 Review : ACCEPTÉE — commit 4831455 rejoué sur ce08319 (fmt, clippy, tests verts,
  dont 2 × 200 modifications entre processus et 8 fils × 100). `File::lock` validé par D-018.
  Vérifié par Review (essai non versionné) : une transaction imbriquée (`modifier` ou
  `modifier_fichier` dans `modifier`) finit en `Occupe` après le délai, sans blocage indéfini, et
  la suivante passe. Remarques non bloquantes : (1) chaque attente expirée laisse un fil bloqué
  dans `LockFileEx` jusqu'à la libération du verrou (il le relâche aussitôt) : si un processus
  figé garde le verrou, les essais répétés accumulent des fils ; (2) `lire()` relit et hache tout
  le fichier à chaque appel : ne pas l'appeler à chaque image, comparer taille et date avant de
  lire (avec FR-009) ; (3) un repli sur le `.bak` après l'ouverture (fichier abîmé de l'extérieur,
  vu par `lire`/`modifier`) est silencieux : seul `ouvrir` rend le `Chargement` — FR-009 devra le
  signaler ; (4) le test « processus tué » attend 100 ms après `kill` alors que le critère donne
  une seconde : risque d'échec intermittent sur un poste chargé (passé ici sous charge) ; (5)
  ajouter un test de la transaction imbriquée documentée dans ARCHITECTURE.md.
