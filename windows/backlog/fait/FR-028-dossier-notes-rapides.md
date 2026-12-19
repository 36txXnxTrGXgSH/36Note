# FR-028 — Dossier des notes rapides
- Priorité : P1
- Jalon : M2 · Crates : note36-core · Dépend de : FR-010, FR-011
- Taille : S

## Besoin
Un seul dossier ordinaire regroupe toutes les notes rapides (DÉCIDÉ) ; il se synchronise et
apparaît dans la vue complète comme les autres ; son nom est réglable.

## Critères d'acceptation
- [x] `dossier_rapide()` : l'id de `config.dossierRapideId` s'il existe encore ; sinon un dossier
      **racine** nommé `config.nomDossierRapide` (casse ignorée) ; sinon il est créé (« Notes
      rapides ») ; l'id est mémorisé. Deux processus qui l'appellent en même temps ne créent qu'un
      dossier (test, sous verrou).
- [x] `renommer_dossier_rapide(nom)` change le titre de l'`Item` et `config.nomDossierRapide`
      (nom vide refusé).
- [x] `notes_rapides()` : notes enfants directes, plus récemment modifiées d'abord ; les
      sous-dossiers sont ignorés ici (visibles en vue complète).
- [x] `creer_note_rapide(texte)` crée la note dans ce dossier.
- [x] `titre_depuis_texte(texte)` = première ligne, espaces de bord retirés, 200 caractères au plus
      (« » si vide) ; à chaque enregistrement d'une note rapide, `Item.title` reçoit ce titre
      **et la première ligne n'est pas répétée dans `blocks`** (D-001, D-029).
- [x] Les notes vides sont gardées : aucune opération ne supprime une note parce qu'elle est vide
      (test).
- [x] Dossier rapide protégé (protégé depuis le téléphone) : les notes sont listées par titre, leur
      contenu reste verrouillé.

## Notes techniques
- Le titre d'onglet = première ligne est DÉCIDÉ ; ce qui reste à trancher est le contenu du champ
  `title` vu par Android.

## Question au décisionnaire (tranchée : D-001, rappelée par D-029)
`Item.title` = première ligne **et** le corps garde cette première ligne : sur Android, le titre
apparaît alors deux fois (titre de la note puis première ligne du texte). Variante : retirer la
première ligne du corps et la stocker seulement dans `title` (mais une note rapide modifiée sur le
téléphone perdrait alors son lien titre ↔ première ligne). La fiche suivait la première variante. **Réponse : seconde variante** — la première ligne affichée
est `Item.title`, le corps commence à la deuxième ligne.

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-17 Dépile : livrée — module `note36-core::rapide` : `dossier_rapide` (id mémorisé, sinon
  par nom casse ignorée, sinon créé ; une seule transaction, `config.json` écrit sous le même
  verrou), `renommer_dossier_rapide` (nom vide → `NomVide`), `notes_rapides`, `creer_note_rapide`,
  `titre_depuis_texte` / `titre_depuis_blocs`, `ecrire_note_rapide` (contenu + titre ensemble).
  Question : la première variante est appliquée (titre = première ligne, corps inchangé) en
  attendant la réponse. `Operations::creer` devient `pub(crate)` et reçoit le titre définitif.
  11 tests (dont 4 magasins concurrents → un seul dossier, notes vides gardées, dossier protégé).
- 2026-12-18 Dépile : correction selon D-001 / D-029 — `blocs_affiches(titre, corps)` compose le
  texte affiché (ligne de titre sans mise en forme puis corps) ; `separer_titre` le redécoupe
  (première ligne du premier bloc de texte/puce/numéro → titre nettoyé ; reste du bloc, même
  type et alignement, portions recalées → début du corps ; débordement au-delà de 200 unités
  UTF-16 gardé en première ligne du corps, jamais perdu ; tableau ou image en tête → titre vide).
  `creer_note_rapide("")` crée une note sans titre ni bloc ; `ecrire_note_rapide` prend le texte
  affiché. Session (FR-030/031) : `Contenu::depuis` affiche `Item.title` puis `blocks` ;
  `Contenu::titre` et la liste ▾ prennent la première ligne du corps en repli seulement si le
  titre est vide (`titre_depuis_blocs`, rien n'est retiré ni réécrit). Commentaire de
  `images/decodage.rs::traiter` mis à jour (D-029, `panic = "unwind"`). Tests : 6 ajoutés dans
  `rapide` (aller-retour, paragraphe de plusieurs lignes, liste/tableau en tête, titre trop long,
  note du téléphone sans doublon, note vide), 2 adaptés, 1 dans `onglets` (titre puis corps,
  repli). Point ouvert pour l'agent mise en forme : la ligne de titre doit être **rendue en
  gras** en mode rapide (D-001), ce que `redaction/` ne fait pas encore.
- 2026-12-18 Dépile : commit 5554a34 ; remise en revue.
- 2026-12-18 Review : ACCEPTÉE — D-001 appliquée (5554a34) : `separer_titre` / `blocs_affiches`
  font l'aller-retour titre ↔ corps sans doublon (test), le débordement d'un titre de plus de
  200 unités UTF-16 devient la première ligne du corps (jamais perdu), tableau ou image en tête
  → titre vide ; `titre_depuis_blocs` ne sert plus qu'au libellé de repli ; la session affiche
  `Item.title` puis `blocks`. Remarques : la ligne de titre n'est pas encore rendue en gras
  (point ouvert de la fiche) ; comme tout titre, elle perd ses blancs de bord et ses caractères
  de contrôle. clippy propre, 782 tests verts à 1ab0fef.
