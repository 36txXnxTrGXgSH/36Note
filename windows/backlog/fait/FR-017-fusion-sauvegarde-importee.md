# FR-017 — Fusion d'une sauvegarde importée
- Priorité : P1
- Jalon : M1 · Crates : note36-core · Dépend de : FR-016
- Taille : M

## Besoin
Réimporter une sauvegarde ne doit créer ni doublon ni perte : même algorithme que `DocumentMerge`
d'Android, mêmes trois choix proposés à l'utilisateur.

## Critères d'acceptation
- [x] `Strategie` : `PlusRecente` (« Garder la version la plus récente »), `Remplacer`
      (« Remplacer par le fichier importé »), `GarderLesMiennes` (« Garder mes notes actuelles »),
      avec les mêmes libellés et détails que `MergeStrategy`.
- [x] `fusionner(importes, existants, destination, porteur_destination, strategie) -> Resultat
      {inseres, remplaces, ignores, rejoints, conflits}` : portage exact (clé de chemin complet,
      nom normalisé en minuscules sans suffixes « (importé) », parents avant enfants, règles
      d'interchangeabilité des éléments protégés par sel + jeton, copie suffixée « (importé) »
      quand le contenu protégé n'est pas interchangeable, échéance reprise seulement si future,
      verrou de l'appareil conservé, renvois `lockOwnerId` remappés).
- [x] Application du résultat en **une** transaction `Magasin::modifier` + installation des images.
- [x] Tests portés des scénarios Android : réimporter sa propre sauvegarde ne crée aucun doublon ;
      deux imports successifs restent stables ; importer dans un dossier protégé ne duplique pas ;
      contenu protégé non interchangeable → copie « (importé) » ; chaque stratégie sur une note
      modifiée des deux côtés.
- [x] Retour de revue (D-028) : rien en clair dans un coffre — règle vérifiée sur l'état final
      dans la transaction par `note36-core::coffres::faire_respecter` (coffre ouvert → chiffré ;
      coffre fermé → refus de tout l'import, rien d'écrit) ; images posées dans la transaction
      ou effacées si elle échoue. Tests : coffre fermé / ouvert, note remplacée, mot de passe
      changé, images.

## Notes techniques
- Références : `data/exchange/DocumentMerge.kt`, tests Android `BackupRoundTripTest.kt`,
  `MergeAndSortTest.kt`, `ui/ImportFlowTest.kt`.
- Ici les dates **servent** à décider (stratégie « plus récente ») : c'est l'import de fichier, pas
  la synchronisation (§ 3), qui elle ne décide jamais sur les dates.

## Retour de revue (2026-12-17)
Refusée : une sauvegarde peut déposer une note **en clair dans un coffre existant**. Le reste
(portage de `DocumentMerge`, une transaction, aucun écrasement de contenu protégé non
interchangeable) est bon.

**Bloquant — rien en clair dans un coffre.** `proteger` ne chiffre que si la *destination*
d'import est protégée ; une sauvegarde complète arrive à l'accueil (`destination` = `None`), mais
ses dossiers peuvent **rejoindre** un coffre existant (même chemin, même sel + jeton), et leurs
enfants y entrent tels que le fichier les donne. Test sonde (ajouté dans un worktree temporaire,
non commité) dans `echange/fusion/tests.rs`, avec les aides du fichier :
```rust
// Magasin : dossier « Coffre » protégé (lock = mot_de_passe().0, lockOwnerId = lui-même).
// Fichier : dossier « Coffre » avec le même LockInfo (celui de n'importe quelle ancienne
// sauvegarde de ce coffre), et dedans note("n", "Intruse", Some("v"), 9_000, "en clair")
// sans lockOwnerId.
importer_sauvegarde(&magasin, &Trousseau::nouveau(), &texte, None, Some(Strategie::PlusRecente))
```
Résultat : `Appliquee`, la note « Intruse » est rangée dans le coffre (`parentId` = coffre),
`lockOwnerId` = `None`, 1 bloc en clair, `encrypted` = `None` — alors que le coffre est fermé
(trousseau vide). Même chose pour une note **remplacée** dans le coffre (`..item.clone()` reprend
`blocks`/`encrypted` du fichier) si le fichier la donne en clair. Android a le même trou
(`mergeDocument` ne protège que pour la destination) : la règle de la revue reste « rien en clair
dans un coffre ».

**À faire** : sur l'état final, sous la transaction, tout élément inséré ou remplacé dont un
ancêtre final est protégé doit être protégé par ce porteur (`lockOwnerId`), contenu chiffré et
`blocks` vides ; s'il ne l'est pas : le chiffrer si la clé du porteur est ouverte, sinon abandonner
(`DossierVerrouille`) ou l'insérer à côté hors du coffre — jamais en clair dedans. Un élément
protégé dont `lockOwnerId` ne désigne aucun porteur présent est refusé de même. Tests : le
scénario ci-dessus (coffre fermé → refus ; coffre ouvert → chiffré), et le cas « remplacé ».

**Mineur** : `installer_images` pose les images **avant** la transaction, y compris quand elle
est abandonnée (`ChoixRequis`, `DossierVerrouille`, erreur) : des `.img` sans élément restent sur
le disque. Les poser après, ou nettoyer les orphelines en cas d'abandon (hors `ChoixRequis`).

Vérifié et bon : ordre parents avant enfants, clé de chemin et nom normalisé, interchangeabilité
(sel + jeton ; porteur hérité compatible), copie « (importé) », échéance future, verrou de
l'appareil conservé, renvois `lockOwnerId` ; coffre de destination fermé → refus (plus sûr
qu'Android) ; sauvegarde complète refusée dans un dossier protégé ; une seule transaction
`Magasin::modifier`, rien d'écrit sur `ChoixRequis` ni quand rien ne change ; cache des remplacés
oublié. Clippy et 665 tests du workspace verts. NB : edace8b (message FR-017) contient FR-099,
non revu ici.

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-17 Dépile : livrée — module `note36-core::echange::fusion` : `Strategie`, `fusionner` /
  `fusionner_avec` (portage ligne à ligne de `DocumentMerge.merge`), `destination_d_import`
  (`applyRoutedImport`) et `importer_sauvegarde` (une seule transaction ; protection des éléments
  entrant dans un coffre ouvert ; `ChoixRequis` sans écriture ; aucune réécriture quand rien ne
  change). 25 tests : tous les scénarios de fusion de `BackupRoundTripTest` et `MergeAndSortTest`,
  chaque stratégie sur une note modifiée des deux côtés, contenu protégé non interchangeable →
  « (importé) », verrou de l'appareil conservé, et le parcours d'`ImportFlowTest` sur un vrai
  magasin (réimport ×3 pour chaque stratégie, note restituée, import depuis un dossier, note
  partagée seule, coffre fermé / ouvert, images). Commit « FR-017 : Fusion d'une sauvegarde
  importée ».
- 2026-12-17 Review : REFUSÉE — une sauvegarde dont un dossier rejoint un coffre existant y
  dépose ses enfants en clair, coffre fermé compris (scénario exact au « Retour de revue », test
  sonde non commité) ; mineur : images posées avant la transaction même si elle est abandonnée.
- 2026-12-18 Dépile : livrée (correction) — nouveau module `note36-core::coffres` (D-028) :
  `porteur_de`, `Releve`, `faire_respecter` → `Bilan` ou `ErreurCoffre::{CoffreFerme,
  CoffreIncoherent}`, réutilisable par la synchro et `note36-ia` ; `importer_sauvegarde`
  l'appelle sur l'état final dans la transaction (remplace `proteger`), nouvelle variante
  `ErreurImport::Coffre` (`Acces` retirée) ; images posées dans la transaction une fois l'import
  admis (seulement celles que désigne l'état final), effacées si l'écriture échoue,
  `Issue::ChoixRequis` sans images. 12 tests `coffres` + 4 tests d'import (scénario de la revue
  coffre fermé/ouvert, note remplacée, mot de passe changé, images). Commit « FR-017 : Règle des
  coffres (D-028) et images dans la transaction ».
- 2026-12-18 Review : ACCEPTÉE — module `note36-core::coffres` revu en entier. Règles 1 à 4 sur
  l'état final, dans la transaction, avec le relevé des verrous pris avant l'écriture : porteur =
  ancêtre ou soi avec `lock` (cycle borné) ; note en clair dans un coffre ouvert chiffrée avec la
  clé vérifiée contre le `LockInfo` final, coffre fermé ou clé périmée → `CoffreFerme`, rien
  d'écrit ; chiffré hors coffre, clair et chiffré, porteur inconnu, verrou changé sans réécriture
  → `CoffreIncoherent` ; examen limité aux éléments écrits, à leurs descendants et à ce qui
  désigne un verrou changé. Les messages ne citent que des identifiants dans les champs, jamais
  de contenu. Import : relevé avant le remplacement, `faire_respecter` sur tout l'écrit, clés
  des verrous changés oubliées ; images posées seulement une fois l'import admis, effacées si
  l'écriture échoue, aucune sur `ChoixRequis` ni sur refus (test). Remarques : (1) un élément
  écrit, chiffré et désignant déjà son porteur est admis sans vérifier qu'il se déchiffre avec la
  clé de ce porteur, même quand le coffre est ouvert ; ce contenu deviendrait illisible, sans
  être exposé. Cela vaut aussi côté Android. À ajouter quand la clé est disponible (avant FR-080).
  (2) Écarts assumés avec Android : en Rust, un dossier est rattaché sans clé et un contenu
  chiffré pour un autre porteur est rechiffré (les deux ouverts) ; Android refuse ces deux cas.
  Les deux sont sûrs. clippy propre, `cargo fmt --check` propre, 819 tests verts à 4fdaade.
- 2026-12-18 Dépile : suite (D-032, point 4) — `coffres::faire_respecter` vérifie le contenu
  chiffré entrant : un élément écrit par l'opération, déjà chiffré pour son porteur (ou rattaché
  à un porteur de même mot de passe), doit se déchiffrer avec la clé de ce porteur quand le
  coffre est ouvert, sinon `CoffreIncoherent { raison: Indechiffrable }` (message sans contenu),
  rien de modifié ; coffre fermé (ou clé ouverte avant un changement de mot de passe) : admis
  tel quel. Les éléments que l'opération ne touche pas ne sont pas examinés. Test
  `charge_entrante_verifiee_coffre_ouvert`. Commit « FR-017 : vérification du contenu chiffré
  entrant (D-032) ».
