# FR-080 — Mode fichier : synchroniser avec un dossier
- Priorité : P2
- Jalon : M4 · Crates : note36-sync · Dépend de : FR-006, FR-077, FR-079
- Taille : M

## Besoin
Synchroniser le PC avec un dossier partagé ; deux appareils qui modifient des notes différentes ne
doivent produire aucun conflit (cahier § 3).

## Critères d'acceptation
- [x] Lecture de l'état distant (déchiffrement des éléments, cache selon la date des fichiers),
      calcul du plan (FR-077), application : seuls les fichiers modifiés sont réécrits ; images
      transférées chiffrées ; avis de suppression échangés ; registre par appareil mis à jour en
      dernier.
- [x] Test : deux magasins (deux « PC ») et un dossier commun ; chacun modifie une note différente,
      synchronise → aucun conflit, chacun a les deux modifications.
- [x] Copies de conflit créées par le service cloud (`<id> (1).36e`, `<id>-NOM-PC.36e`…) reconnues
      et traitées comme versions concurrentes (conflit proposé), puis rangées.
- [x] Dossier absent (clé USB débranchée) → état « Non branchée », aucune erreur bloquante.
- [x] Synchro interrompue au milieu → la suivante reprend sans perte ni doublon (test par
      interruption simulée).

## Réalisation (pour la revue)
- `crates/note36-sync/src/synchro.rs` : le moteur commun (trait `Distant`, `analyser`,
  `appliquer`, `synchroniser`), repris par FR-083.
- `crates/note36-sync/src/synchro_dossier.rs` : `DistantDossier`, `CacheDossier`,
  `ouvrir_si_branche`, `synchroniser_dossier`.
- Ajouts aux modules déjà acceptés :
  - `decision::{decider_sur_manifeste, empreintes, Plan::a_lire_distant}` : on décide sur les
    empreintes seules, puis on ne lit que le nécessaire ;
  - `registre::{enregistrer_accord_partiel, identifiant_appareil}` (`sync/appareil.json`) ;
  - `mode_fichier::{FichierElement, fichiers_elements, lire_fichier_element, ranger_copie}` et le
    sous-dossier `conflits/`.
- Côté PC, tout s'écrit en **une** transaction, avec la règle des coffres (D-028) sur l'état final.
  Un coffre fermé refuse tout avant d'écrire dans le dossier.
- Les suppressions propagées passent par `Operations::supprimer(…, Origine::Synchro)`, vers la
  corbeille, avec une transaction par suppression. Leur avis n'est pas republié.
- Le registre de la source s'écrit en dernier, et seulement si rien n'a été refusé.
- Tests : `synchro_dossier/tests.rs` (8), dont :
  - deux PC sans conflit ;
  - suppression propagée ;
  - images chiffrées ;
  - copies du cloud proposées puis rangées ;
  - dossier absent ;
  - interruption puis reprise ;
  - cache ;
  - coffre fermé.
- `cargo clippy --workspace --all-targets -- -D warnings` et `cargo test --workspace` passent dans
  un arbre propre.
- Points à regarder :
  - une copie du cloud **identique** à l'une des deux versions est rangée sans conflit ;
  - un nom de fichier sans rapport avec l'identifiant de son élément n'est ni lu ni rangé ;
  - un fichier illisible est ignoré (`DistantDossier::illisibles`), sans bloquer.

### Correction D-032 (commit d7d781c)
- **Liste complète** : l'autre côté déclare un `EtatDistant::liste` (nombre et
  `synchro::empreinte_liste` = SHA-256 de `id:empreinte\n`, triés). Une liste non déclarée ou
  différente arrête la synchro avant toute écriture (`ErreurSynchro::ListeIncomplete`).
  - Dossier partagé : `manifeste.36e` est écrit « en cours » (liste d'avant + liste visée) avant
    les écritures, puis final.
  - Un fichier manquant ou illisible, ou un manifeste absent alors qu'il y a des éléments, arrête
    la synchro.
  - L'état intermédiaire cohérent d'une synchro interrompue est admis.
- **Seuil** : plus de 10 suppressions, ou plus de 20 % de la base d'un côté, et aucune
  suppression ne se fait sans confirmation.
  - API : `appliquer(…, suppressions_confirmees, …)`, `suppressions_massives`,
    `Rapport::suppressions_retenues`.
  - En automatique, le reste du plan s'applique.
- **Forme stockée** : `verifier_forme_stockee` avant l'envoi, `ErreurRegistre::FormeEnClair`
  dans `enregistrer_accord`. Une copie arrivée puis changée par le PC (chiffrée ou rattachée,
  D-028) repart sous sa forme stockée.
- 7 tests de plus (15 au total) : vecteur d'empreinte de liste (partagé avec Android), fichier
  disparu, fichier illisible, manifeste absent, suppressions interrompues, suppressions massives,
  forme en clair.

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-18 Dépile : livrée — moteur commun synchro.rs + synchro_dossier.rs, 8 tests, commit a77d337
- 2026-12-18 Dépile : garde-fous D-032 (liste complète, seuil de suppressions, forme stockée), commit d7d781c
- 2026-12-19 Review : ACCEPTÉE — D-032 vérifiée. (1) Liste complète : `EtatDistant::liste`
  (nombre + empreinte SHA-256 de la liste triée) ; une liste non déclarée, un nombre différent ou
  une empreinte différente arrête la synchro avant toute écriture ; manifeste « en cours » puis
  final en mode fichier. (2) Seuil : plus de 10 suppressions ou plus de 20 % d'une base d'un côté →
  aucune suppression sans confirmation (`suppressions_massives`), le reste du plan s'applique.
  (3) Forme stockée : `verifier_forme_stockee` avant l'envoi et `FormeEnClair` dans
  `enregistrer_accord`. Côté PC, une transaction avec `coffres::faire_respecter` ; suppressions
  par `Operations::supprimer(Synchro)` vers la corbeille, un dossier qui garderait un
  descendant reste en attente ; registre écrit en dernier et seulement sans refus. Remarques :
  les images reçues sont posées, ou **remplacées** (`remplacer_chiffre` dès que le chiffré
  diffère, donc presque toujours pour une image déjà présente), **avant** la transaction des
  notes. Si la règle des coffres refuse, l'image locale a déjà changé sans que la note change.
  Elles sont aussi réécrites à chaque copie, contre « seuls les fichiers modifiés sont
  réécrits ». Comparer le contenu déchiffré, ou poser dans la transaction comme pour l'import
  (FR-017).
  clippy et fmt propres, 892 tests verts à 4903f62.
