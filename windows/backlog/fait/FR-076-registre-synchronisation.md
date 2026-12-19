# FR-076 — Registre de synchronisation par source
- Priorité : P2
- Jalon : M4 · Crates : note36-sync · Dépend de : FR-072, FR-074
- Taille : S

## Besoin
« Empreinte de contenu mémorisée par source à chaque synchro réussie » (cahier § 3), plus la copie
de base nécessaire à la fusion paragraphe par paragraphe.

## Critères d'acceptation
- [x] `sync/sources.json` : liste des sources `{id (UUID), type: "telephone" | "dossier", nom,
      adresse ou chemin, portee}`.
- [x] `sync/<source>/registre.json` : par élément `{empreinte, accordLe}` au dernier accord ;
      `sync/<source>/base/<id>.json` : l'`Item` tel qu'il était au dernier accord (chiffré s'il est
      protégé).
- [x] Registre et bases écrits **après** une synchro entièrement réussie, atomiquement ; une
      synchro interrompue laisse l'ancien registre (test).
- [x] Retirer une source efface son dossier `sync/<source>/`.
- [x] (Ajout du coordinateur, remarque de revue de FR-101) Mode fichier : `lire_registre` /
      `lire_suppressions` vérifient l'appareil inscrit dans le fichier (test).

## Réalisation (pour la revue)
- Nouveau module `crates/note36-sync/src/registre.rs` (+ `registre/tests.rs`, 8 tests) :
  `Source { id, genre (« type »), nom, adresse?, chemin?, portee = "base" (D-006), extra }`,
  `lire_sources`, `ajouter_source` (identifiant de nom de fichier, type connu, pas de doublon),
  `retirer_source` (efface `sync/<source>/` puis retire la source ; un effacement raté la laisse
  déclarée) ; `Registre { format, elements: {id: Accord { empreinte, accordLe }}, extra }`,
  `lire_registre`, `lire_base`, `enregistrer_accord(magasin, source, accordes, maintenant)`.
- Atomicité : plusieurs fichiers ne s'écrivent pas d'un coup ; le **point de validation** est
  `registre.json`, écrit atomiquement **en dernier**, après les bases (chacune atomique). Une
  synchro interrompue laisse donc l'ancien registre (test : base rendue impossible à écrire, le
  registre relu est l'ancien). Les bases déjà réécrites ne correspondent plus à l'ancien registre :
  `lire_base` vérifie identifiant **et** empreinte (FR-072) et rend `None` (fusion sans ancêtre,
  conflit montré), jamais une base fausse ; même chose pour une base recopiée ou abîmée.
- `enregistrer_accord` reçoit l'état convenu **complet** et remplace le registre (un élément
  absent sort, sa base est effacée après validation) ; `accordLe` est gardé si l'empreinte n'a pas
  changé. Refusé pour une source non déclarée ; registre illisible → erreur, jamais écrasé.
  Tout sous le verrou commun du magasin ; champs inconnus gardés (sources et registre).
- Remarque de FR-101 : `RegistreAppareil` et `AvisDeSuppression` ont un champ `appareil`
  (absent des fichiers anciens) ; `ecrire_registre` / `ecrire_suppressions` l'inscrivent,
  `lire_registre` / `lire_suppressions` refusent celui d'un autre appareil
  (`ErreurSync::IdentiteIncorrecte`), acceptent un fichier ancien sans appareil. Test
  `registre_et_avis_d_un_autre_appareil_refuses` ; `images_registres_et_suppressions` adapté.
- `docs/ARCHITECTURE.md` : section « `note36-sync::registre` ».
- Vérifié dans un arbre propre (HEAD + ces fichiers, l'arbre partagé contenant un fichier en
  cours d'un autre agent, `markdown/import.rs`, qui ne passe pas clippy) : clippy `-D warnings`
  vert, `cargo test --workspace` vert (note36-sync 21 tests).
- Points pour la revue : les bases sont écrites en clair JSON dans `sync/` comme `36note.json`
  (une note protégée y reste chiffrée) ; l'appelant (FR-080) doit passer l'état convenu complet.

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-18 Dépile : livrée — `note36-sync::registre` (sources, registre, bases, accord validé par l'écriture du registre en dernier, retrait d'une source), appareil vérifié en mode fichier (remarque de FR-101), 9 tests ; clippy et tests du workspace verts ; commit 9890d52.
- 2026-12-18 Review : ACCEPTÉE — `registre.json` écrit atomiquement en dernier, après les bases :
  une synchro interrompue laisse l'ancien registre, et `lire_base` rejette une base dont l'id ou
  l'empreinte ne correspond pas (jamais une base fausse) ; `accordLe` gardé si l'empreinte ne
  change pas ; tout sous le verrou commun ; source inconnue refusée ; `retirer_source` efface
  `sync/<source>/` ; appareil vérifié en mode fichier (test). Le formatage de `registre/tests.rs`
  a été corrigé par 60e2d12. Remarque : `enregistrer_accord` écrit les `Item` tels qu'on les lui
  donne ; il faudra que FR-080 passe la forme stockée (chiffrée), sinon un contenu protégé finira
  en clair dans `sync/`. Une assertion défensive (refuser un élément à `lockOwnerId` avec des
  blocs en clair) serait peu coûteuse. 819 tests verts à 4fdaade.
