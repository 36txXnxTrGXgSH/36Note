# FR-007 — Magasin : emplacement, lecture avec secours, écriture atomique
- Priorité : P0
- Jalon : M1 · Crates : note36-core · Dépend de : FR-001
- Taille : M

## Besoin
Un plantage, une coupure de courant ou un fichier corrompu ne doivent jamais faire perdre les
notes : écriture atomique et copie de secours, comme `NotesRepository` d'Android.

## Critères d'acceptation
- [x] `Emplacement::par_defaut()` = `%APPDATA%\36Note` (erreur claire si `APPDATA` est absente),
      surchargeable par la variable `NOTE36_DONNEES` et par `Emplacement::dans(chemin)` (les tests
      utilisent un dossier temporaire, jamais le vrai dossier).
- [x] Création au premier usage de `images\` et `sync\`.
- [x] `charger()` lit `36note.json` (un `Note36Document`) : absent → base vide ; illisible →
      essaie `36note.json.bak` et l'indique (`Chargement::DepuisSecours`) ; les deux illisibles →
      erreur `DonneesIllisibles`. Dans tous les cas un fichier illisible est d'abord copié en
      `36note.json.illisible-<horodatage>` et n'est jamais écrasé sans cette copie (test).
- [x] `enregistrer(&[Item])` : écrit un temporaire `36note-<uuid>.tmp` dans le même dossier,
      `sync_all`, copie l'actuel vers `36note.json.bak`, renomme le temporaire sur `36note.json` ;
      `exportedAt` = maintenant, `images` = {} ; JSON compact (comme Android), UTF-8 sans BOM (un
      BOM en entrée est toléré).
- [x] Renommage refusé (fichier tenu par un autre programme) : 5 tentatives espacées de 50 ms à
      800 ms, puis erreur ; le fichier d'origine reste intact (test avec un fichier ouvert sans
      partage de suppression).
- [x] Plantage simulé (temporaire écrit, jamais renommé) : le chargement suivant lit le fichier
      intact ; les `36note-*.tmp` de plus d'une heure sont supprimés au chargement.
- [x] Fonction générique `ecrire_atomique(chemin, octets)` réutilisée pour `meta-pc.json`,
      `config.json`, images, corbeille.
- [x] Mesure (test `#[ignore]`, résultat noté dans le journal) : 10 000 notes générées chargées et
      écrites en moins d'une seconde chacune en release.

## Notes techniques
- Référence : `data/NotesRepository.kt` (`writeNow`, `decode`).
- `std::fs::rename` sous Windows remplace la destination (MoveFileEx) mais échoue si un autre
  programme la tient ouverte sans partage de suppression (antivirus, OneDrive) : d'où les reprises.
- Le verrou entre processus et les transactions viennent en FR-008.

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-13 Dépile : livrée — module `magasin` (`Emplacement`, `charger`, `enregistrer`,
  `ecrire_atomique`), 19 tests dont la mesure ignorée (dont 2 propres à Windows : fichier tenu sans partage de
  suppression). Choix à relire : « 5 tentatives de 50 à 800 ms » = une première tentative puis
  5 reprises après 50, 100, 200, 400, 800 ms (1,55 s au plus) ; `36note.json` absent mais `.bak`
  présent → lu depuis le `.bak` (comme `NotesRepository.decode`) ; un `36note.json` illisible
  n'est jamais copié sur le `.bak` (il est gardé en `.illisible-*`). Mesure (debug, crate non
  optimisée, dépendances en opt-level 2) : 10 000 notes (4,8 Mo) écrites en 179 ms, chargées en
  79 ms ; la mesure en release reste à faire par Package (`cargo test --release -p note36-core
  -- --ignored mesure`). Commit « FR-007 : Magasin : emplacement, lecture avec secours, écriture
  atomique ».
- 2026-12-13 Review : ACCEPTÉE — commit b7580a8 rejoué sur ce08319 (fmt, clippy -D warnings,
  `cargo test --workspace` verts). Comportement conforme à `NotesRepository` (principal puis
  `.bak`, `.bak` = version précédente) et plus prudent (deux illisibles → erreur au lieu d'une
  base vide, illisible gardé en `.illisible-*`, jamais copié sur le `.bak`). Mesure **en release**
  faite par Review : 10 000 notes (4,8 Mo) écrites en 33 ms, chargées en 29 ms. Remarques non
  bloquantes : (1) `garder_l_actuel` juge le fichier actuel sur la seule syntaxe JSON
  (`json_valide`) : un `36note.json` bien formé mais non décodable (ex. `{"items":5}`, format
  futur) est copié sur le bon `.bak` à l'écriture suivante — aucune perte (contenu gardé en
  `.illisible-*`, éléments du `.bak` repris dans le nouveau principal), mais le `.bak` est
  inutilisable une génération ; tester le décodage plutôt que la syntaxe ; (2) les temporaires
  orphelins de `images\` ne seront pas nettoyés (ménage limité à la racine) : à traiter avec FR-006.
