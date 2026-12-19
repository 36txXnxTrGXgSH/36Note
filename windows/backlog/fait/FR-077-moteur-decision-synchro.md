# FR-077 — Moteur de décision par élément
- Priorité : P2
- Jalon : M4 · Crates : note36-sync · Dépend de : FR-074, FR-076
- Taille : M

## Besoin
« Inchangé / modifié d'un seul côté → copié sans question / modifié des deux côtés → conflit /
supprimé d'un côté et inchangé de l'autre → suppression propagée. Les dates servent à l'affichage,
jamais à décider » (cahier § 3, DÉCIDÉ).

## Critères d'acceptation
- [x] `decider(local, distant, registre, avis_locaux, avis_distants) -> Plan` : pour chaque id,
      une action parmi `Rien`, `CopierVersDistant`, `CopierVersLocal`, `SupprimerLocal`,
      `SupprimerDistant`, `Conflit(ModifieDesDeuxCotes | SupprimeIciModifieLaBas |
      ModifieIciSupprimeLaBas | CreeDesDeuxCotesDifferent)`.
- [x] Table complète testée (présent / absent / avis × inchangé / modifié par rapport au registre,
      des deux côtés), un test par case.
- [x] Les dates n'interviennent jamais : test où les dates sont inversées et le plan identique.
- [x] Première synchro (registre vide) : identiques → accord ; différents → conflit ; présents d'un
      seul côté → copiés.
- [x] Un élément copié dont le parent manque de l'autre côté : le parent est copié d'abord, ou
      l'élément rattaché à la racine s'il est supprimé (test).
- [x] `Plan` fournit les compteurs de l'écran (copiées vers le PC, vers le téléphone, supprimées,
      conflits) et l'option « Copier sans demander ce qui n'a changé que d'un côté » (sinon tout
      passe en revue).
- [x] `meta-pc.json`, `config.json`, corbeille et journal ne sont jamais synchronisés.

## Réalisation (pour la revue)
- Nouveau module `crates/note36-sync/src/decision.rs` (+ `decision/tests.rs`, 25 tests) ;
  section « `note36-sync::decision` » dans `docs/ARCHITECTURE.md`.
- `decider(local: &[Item], distant: &[Item], &Registre, avis_locaux, avis_distants:
  &BTreeSet<String>) -> Plan` ; `Action::{Rien, CopierVersDistant, CopierVersLocal,
  SupprimerLocal, SupprimerDistant, Conflit(TypeConflit)}` avec les quatre conflits demandés.
  Local = PC, distant = la source. « Inchangé » = empreinte égale à celle du registre (FR-076).
- Table (en tête du module), un test par case : registre connu × {inchangé, modifié, absent} des
  deux côtés (10 tests, dont suppression propagée avec ou sans avis) ; sans registre ×
  {présent, absent, avis} (7 tests). Choix à valider : avec le registre, l'**absence** suffit à
  dire « supprimé » (un avis peut avoir été purgé après 180 jours) ; sans registre, un élément
  présent d'un côté et **avisé supprimé** de l'autre est un **conflit** (rien ne prouve que le
  côté présent est inchangé). Deux côtés modifiés à l'identique → `Rien` (accord).
- Dates : test `les_dates_n_interviennent_jamais` (dates inversées et antérieures à l'accord,
  plan identique) ; le code ne lit aucune date.
- Première synchro : test `premiere_synchro` (identiques → accord, différents → conflit, d'un
  seul côté → copiés).
- Parents : `Decision::a_la_racine` quand le parent n'existera pas de l'autre côté après le plan
  (supprimé, absent, en conflit) — FR-080 rattache alors l'élément à la racine des deux côtés
  avant de supprimer le parent (le pont exige que le PC nomme tout le contenu d'un dossier
  supprimé, D-026) ; sinon `Plan::copies_ordonnees` donne les parents d'abord. Tests
  `parent_copie_d_abord`, `parent_supprime_l_element_copie_est_rattache_a_la_racine` (dans les
  deux sens).
- `Plan::compteurs()` (`vers_pc`, `vers_source`, `supprimees`, `conflits`),
  `automatiques(copier_sans_demander)` / `a_revoir(copier_sans_demander)`.
- Coffres et fusion : `Decision::protege` (conflit sur un élément d'un coffre,
  `note36_core::coffres::porteur_de`) ; `fusion_proposee(conflit, base, pc, distant)` appelle
  `note36_core::fusion::fusionner` pour une note en clair (base chiffrée ignorée), `None` pour une
  suppression, un dossier ou un contenu chiffré ; résultat provisoire (D-020). L'application du
  plan (FR-080) devra passer par `coffres::faire_respecter` (D-028) : rien n'est écrit ici.
- Jamais synchronisés : test `corbeille_et_fichiers_du_pc_jamais_synchronises` (vrai magasin,
  élément mis à la corbeille → `SupprimerDistant`, `meta-pc.json` présent, le plan ne contient
  que les deux éléments).
- Vérifié dans un arbre propre (HEAD + ces fichiers ; l'arbre partagé contient un fichier en
  cours d'un autre agent qui ne passe pas clippy) : clippy `-D warnings` vert, `cargo test
  --workspace` vert (note36-sync 46 tests). Commit 60e2d12 (il emporte aussi le reformatage
  rustfmt d'une ligne de `registre/tests.rs`, FR-076).

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-18 Dépile : livrée — `note36-sync::decision` (decider, Plan, compteurs, option « copier sans demander », parents, conflit protégé, fusion proposée), 25 tests ; clippy et tests du workspace verts ; commit 60e2d12.
- 2026-12-18 Review : ACCEPTÉE — décisions par empreintes seules (aucune date lue, test des dates
  inversées) ; table complète conforme au module, un test par case ; première synchro ; parents
  copiés d'abord ou élément rattaché à la racine si le parent ne survit pas ; compteurs et
  option « copier sans demander » ; conflit marqué protégé via `porteur_de` ; fusion proposée
  seulement pour deux notes en clair (base chiffrée ignorée) ; aucun fichier du PC hors `Item`.
  Remarque (risque pour FR-080) : avec un registre, l'**absence** vaut suppression ; une liste
  distante incomplète (portée, lecture tronquée) produirait une vague de `SupprimerLocal`.
  FR-080 doit garantir une liste complète ou demander confirmation au-delà d'un seuil de
  suppressions. 819 tests verts à 4fdaade.
