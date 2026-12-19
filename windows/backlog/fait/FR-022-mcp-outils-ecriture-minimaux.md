# FR-022 — Connecteur MCP : `creer_note` et `ajouter_a_la_note`, journalisés
- Priorité : P1
- Jalon : M1 · Crates : note36-ia · Dépend de : FR-014, FR-021
- Taille : M

## Besoin
Les deux écritures les plus utiles à une IA locale, sûres (verrou, journal, annulation) et visibles
en direct par l'application ouverte.

## Critères d'acceptation
- [x] `creer_note {titre, contenu?: string, dossier?: string}` → `{id, modifie}` ; le contenu texte
      est découpé en blocs : paragraphes séparés par une ligne vide → TEXT ; lignes « - » ou « * »
      consécutives → un bloc BULLET ; lignes « 1. » → NUMBERED ; dossier protégé ou introuvable →
      `isError`.
- [x] `ajouter_a_la_note {id, texte, position?: "fin" | "debut" (défaut fin)}` → ajoute les blocs
      obtenus par le même découpage ; note protégée, dossier ou id inconnu → `isError`.
- [x] Chaque écriture passe par `Magasin::modifier` (FR-008), applique les bornes de FR-011 et
      ajoute une entrée au journal (FR-014) avec le nom du client reçu dans `initialize`.
- [x] Test : un second magasin ouvert sur le même dossier (simulant l'application) reçoit
      l'événement de surveillance (FR-009) en moins d'une seconde après l'écriture.
- [x] Test : `annuler` (FR-014) sur l'entrée d'un `creer_note` envoie la note à la corbeille.
- [x] Test de concurrence : 50 `ajouter_a_la_note` du connecteur pendant que le test écrit la même
      note par un autre magasin → aucune écriture perdue.

## Notes techniques
- Le découpage Markdown complet (tableaux, titres) viendra avec FR-067 ; ici le minimum.

## Notes de livraison
- Module `note36-ia::outils_ecriture` ; nouveau `Operations::ajouter_blocs` dans le cœur (une
  transaction, rend `Modification { avant, apres }` pour le journal).
- `Contexte::definir_client` / `client()` ; `serveur.rs` retient `clientInfo.name` dans
  `initialize`. Le journal nettoie le nom (une ligne, 40 caractères).
- Le contrôle de protection se fait avant l'écriture (message clair) et le cœur refuse de
  toute façon (trousseau vide).
- Une ligne seule « 10. texte » forme une liste numérotée d'un élément ; « -mot » et « 1.5 »
  restent du texte.
- Pas de couleur ni d'autre champ dans `creer_note` (fiche minimale).
- **D-028** : le module `note36-core::coffres` n'est pas encore commité. L'invariant est tenu
  sans lui (destination protégée refusée avant écriture, ancêtres compris ; porteur hérité du
  parent par `Operations::creer` ; `ajouter_blocs` passe par `preparer_ecriture`, qui chiffre
  pour le porteur ou refuse). **À faire** dès qu'il existe : appeler sa vérification de l'état
  final dans les transactions de `Operations::creer` et `Operations::ajouter_blocs` (les deux
  chemins des outils MCP) et mapper `CoffreIncoherent` / `CoffreFerme` vers un refus
  `isError` dans `refus_operation`.

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-17 Dépile : livrée — module `outils_ecriture` (creer_note, ajouter_a_la_note, journalisés avec le nom du client), `Operations::ajouter_blocs`, 9 tests, commit 59ff8e2.
- 2026-12-18 Review : ACCEPTÉE — destination protégée refusée avant écriture (ancêtres compris),
  porteur hérité par `Operations::creer`, `ajouter_blocs` en une transaction par
  `preparer_ecriture` (trousseau vide : refus) ; l'invariant D-028 tient sans le module (son
  branchement reste à faire, noté dans la fiche). Journal avec le nom du client, jamais de clair
  protégé (rien de protégé ne s'écrit) ; annulation d'une création testée ; 50 ajouts concurrents
  sans perte. Remarques mineures : la ligne du journal s'écrit après la transaction (si elle
  échoue, l'écriture est faite mais le client reçoit une erreur — tracée) ; `creer_note` relit
  l'`apres` après coup (une écriture concurrente entre les deux y serait prise, l'annulation
  refuserait alors « modifié depuis »). 696 tests verts.
- 2026-12-18 Dépile : D-028 branché (module `coffres`, 0bc6447) — `coffres::faire_respecter` appelé sur l'état final dans les transactions de `Operations::creer` (`creer_rendu`), `ajouter_blocs`, `remplacer_texte`, `deplacer` et `annuler` ; refus `ErreurOperation::Coffre` → `isError` « Écriture refusée : … » (message sans contenu) par `refus_operation` ; l'« après » rendu est l'état écrit (réparations comprises). Mineurs traités avec FR-049 : après de `creer_note` pris dans la transaction (`creer_note_rendue`), échec du journal documenté. Commit f22bdd8.
- 2026-12-19 Dépile : D-034 appliquée — texte de l'IA pris à la lettre par défaut (découpage de FR-022 rétabli), `format: "markdown"` pour l'import de FR-067, 2 tests (`__init__`, code indenté), commit 1b23a5c.
