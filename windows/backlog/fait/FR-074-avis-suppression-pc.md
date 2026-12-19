# FR-074 — Avis de suppression côté PC
- Priorité : P2
- Jalon : M4 · Crates : note36-core · Dépend de : FR-011, FR-013
- Taille : S

## Besoin
« Avis de suppression (identifiant + date) » (cahier § 3) : sans eux, une note supprimée sur le PC
reviendrait du téléphone à la synchro suivante.

## Critères d'acceptation
- [x] `sync/suppressions.json` : `{id, supprimeLe, origine}` ajouté dans la **même transaction**
      que chaque retrait d'un élément de `36note.json` (corbeille, expiration, suppression appliquée
      par une synchro), descendants compris.
- [x] Restaurer depuis la corbeille retire l'avis correspondant.
- [x] Avis de plus de 180 jours purgés au lancement.
      → `Operations::purger_avis_suppression(maintenant)` (oublie aussi les avis d'éléments
      présents) ; l'appel au lancement de l'application reste à brancher par l'interface, à côté
      de `purger_corbeille_selon_config`.
- [x] Jamais dans un `Item` ; jamais exportés dans un `.36note`.
- [x] Tests pour chaque chemin de suppression et pour la restauration.

## Réalisation (pour la revue)
- Module `note36-core::suppressions` (spécification : `docs/ARCHITECTURE.md`, section
  « `note36-core::suppressions` »). Liste JSON `{id, supprimeLe, origine}` comme Android (champs
  inconnus gardés, origine absente → `pc`) ; origines du PC `pc`, `ia`, `synchro`, `expiration`.
- Même transaction : `noter_sous_verrou` est appelé dans `Magasin::modifier`, après l'écriture de
  la corbeille et avant `36note.json` (`corbeille.rs`, `supprimer_une_fois`) ; dans
  `purger_expirees` (`operations.rs`). Une panne entre les deux laisse un avis pour un élément
  présent, oublié par `purger_avis_suppression` — jamais une suppression oubliée.
- `restaurer` retire les avis des ids remis (sous le même verrou) ; l'annulation d'une
  suppression par le journal IA passe par `restaurer`.
- Écriture atomique avec `.bak` (ancien contenu lisible) ; principal illisible gardé en
  `.illisible-<ms>`, copie relue. Le fichier est dans `sync/`, hors de `36note.json` et de
  l'export `.36note`.
- Tests `suppressions::tests` (10) : descendants, une date commune, origines IA/synchro, format
  Android (dans les deux sens), restauration, restauration sous nouveaux ids, expiration, purge à
  180 jours, export, copie de secours. clippy et `cargo test --workspace` verts.

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-17 Dépile : livrée — `note36-core::suppressions`, branché sur la corbeille, la
  restauration et l'expiration ; 10 tests ; commit 500bd26.
- 2026-12-18 Review : ACCEPTÉE avec petite correction — `{id, supprimeLe, origine}` comme Android
  (encodeDefaults côté Android : origine toujours écrite ; inconnus gardés), noté sous le même
  verrou avant `36note.json` pour la corbeille et l'expiration, retiré à la restauration, `.bak`
  et `.illisible-<ms>`, hors des `Item` et du `.36note`. La purge « au lancement » n'était pas
  branchée : la revue l'ajoute dans `note36-app::entretien::entretenir` (démarrage puis toutes
  les 24 h, à côté de la purge de la corbeille) avec le test
  `avis_de_suppression_purges_au_demarrage`. 696 tests verts, clippy et fmt propres.
