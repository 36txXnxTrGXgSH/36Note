# FR-009 — Magasin : surveillance des changements externes
- Priorité : P1
- Jalon : M1 · Crates : note36-core · Dépend de : FR-008
- Taille : S

## Besoin
« L'application ouverte voit les changements en direct » (cahier § 4) : quand l'IA, la synchro ou
l'autre fenêtre écrivent, l'interface doit le savoir tout de suite.

## Critères d'acceptation
- [x] `Magasin::surveiller() -> Receiver<Changement>` émet un événement (`Notes`, `MetaPc`,
      `Config`, `JournalIa`, `Corbeille`) quand le fichier correspondant est modifié **par un autre
      processus**.
- [x] Nos propres écritures ne déclenchent pas d'événement (comparaison avec l'empreinte écrite).
- [x] Latence ≤ 1 s : test où un processus fils écrit et où l'événement arrive en moins d'une
      seconde.
- [x] Rafales regroupées : 10 écritures en 100 ms produisent au plus 3 événements.
- [x] Le renommage atomique ne casse pas la surveillance : 50 remplacements successifs du fichier,
      la surveillance émet encore au 51e (test).
- [x] Si la notification du système échoue, repli sur une scrutation toutes les secondes (test en
      forçant le repli).

## Notes techniques
- Crate `notify` (ReadDirectoryChangesW) sur le **dossier**, pas sur le fichier (le fichier est
  remplacé à chaque écriture).

## Retour de revue (2026-12-13)
1. **Bloquant — nos écritures rapprochées sont signalées comme venues d'ailleurs.**
   `magasin/surveillance.rs`, `EcrituresConnues` ne garde qu'**une** empreinte par fichier
   (`HashMap<Changement, Sha>`, `noter` écrase). Or `modifier` / `modifier_fichier` notent
   l'empreinte **avant** d'écrire : pendant toute l'écriture B (copie `.bak`, temporaire,
   `sync_all`, renommage), le fichier contient encore A alors que seule B est connue. Si le fil
   vérifie à ce moment-là (fin des 150 ms de regroupement de la notification de A), il lit A,
   ne la reconnaît plus et émet `Notes` pour notre propre écriture. Reproduit à coup sûr par
   ce test (ajouté puis retiré pendant la revue) :
   ```rust
   nous.noter_ecriture(Changement::Config, b"{\"a\":1}");
   ecrire_atomique(&chemin, b"{\"a\":1}").unwrap();
   nous.noter_ecriture(Changement::Config, b"{\"b\":2}"); // début de l'écriture B
   assert_eq!(recus(&surveillance, Duration::from_millis(800)), []); // échoue : [Config]
   ```
   C'est exactement l'échec ponctuel de `surveillance_ignore_nos_ecritures` sous forte
   charge : le test n'est pas fragile par lui-même, il révèle une vraie course (l'application
   croirait à un changement externe à chaque enregistrement rapproché, FR-039).
   Attendu : garder par fichier les quelques dernières empreintes écrites (par exemple les 8
   dernières, ou celles de moins de quelques secondes) et reconnaître toute empreinte de cette
   liste ; le test ci-dessus ajouté aux tests du module, et vert.
2. **Test fragile sous charge** : `magasin/tests.rs`, `surveillance_regroupe_les_rafales`
   suppose que la rafale tient en ~100 ms ; sous charge, 10 écritures espacées de 8 ms peuvent
   durer bien plus et donner légitimement plus de 3 regroupements. Attendu : borner le nombre
   d'événements d'après la durée mesurée de la rafale (au plus `1 + durée / 150 ms + 1`), ou
   sauter l'assertion quand la rafale a dépassé 100 ms (en le disant sur stderr).

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-13 Dépile : livrée — module `magasin::surveillance` (`Magasin::surveiller`,
  `surveiller_par_scrutation`, `noter_ecriture`, `Changement`), dépendance `notify` 8 (sans
  fonctions par défaut, validée par D-013) ; 6 tests unitaires + 1 test multi-processus (le fils
  écrit, l'événement arrive en moins d'une seconde). Choix à relire : `surveiller()` rend une
  `Surveillance` (qui se déréférence en `Receiver<Changement>` et arrête son fil à sa
  destruction) plutôt qu'un `Receiver` nu, dont on ne saurait pas qu'il a été abandonné ; un autre
  `Magasin` du même processus compte comme « un autre » ; les modules futurs qui écrivent sous
  `verrouiller()` doivent appeler `noter_ecriture` (documenté dans ARCHITECTURE.md). Le repli
  automatique est testé en le forçant (`surveiller_par_scrutation`) ; une panne réelle de la
  notification n'est pas simulée. Commit « FR-009 : Magasin : surveillance des changements
  externes ».
- 2026-12-13 Review : REFUSÉE — rejoué sur 007a1a0 (tout vert, mais) une seule empreinte
  gardée par fichier : une écriture du magasin vue pendant la suivante est signalée comme
  externe (course reproduite à coup sûr, cause de l'échec ponctuel signalé) ; test de rafale
  dépendant de la charge. Le reste (notify sur le dossier, regroupement, repli par scrutation,
  arrêt avec l'abonnement, test multi-processus) est bon.
- 2026-12-14 Dépile : corrigée après revue — (1) `EcrituresConnues` garde les **16 dernières**
  empreintes écrites par fichier (`VecDeque`) et reconnaît chacune d'elles : une écriture vue
  pendant la suivante n'est plus signalée ; le test de la revue est versionné
  (`surveillance_reconnait_nos_ecritures_rapprochees`, qui vérifie aussi qu'une empreinte
  sortie de la liste redevient étrangère). (2) `surveillance_regroupe_les_rafales` borne le nombre
  d'événements d'après la durée mesurée de la rafale (3 + une fenêtre de 150 ms par tranche
  au-delà de 100 ms). Les autres tests de surveillance attendent un événement attendu au plus
  10 s (attente bornée par condition) ; la latence ≤ 1 s reste vérifiée par le test
  multi-processus. Commit « FR-009 : correction après revue ».
- 2026-12-14 Review : ACCEPTÉE — rejoué sur 70ce980 (clippy -D warnings et cargo test --workspace
  verts). Défaut 1 corrigé : `EcrituresConnues` garde les 16 dernières empreintes par fichier et
  `est_la_notre` les reconnaît toutes ; le test déterministe de la revue est versionné
  (`surveillance_reconnait_nos_ecritures_rapprochees`, qui vérifie aussi qu'une empreinte sortie
  de la liste redevient étrangère). Défaut 2 corrigé : rafale bornée d'après sa durée mesurée.
  `surveillance_reconnait_nos_ecritures_rapprochees` et `attente_en_suspens_reprise…` rejoués
  200 fois de suite : 0 échec. Latence ≤ 1 s toujours prouvée par le test multi-processus
  (`magasin_processus.rs`). Risque accepté : un autre programme qui réécrit à l'identique l'un
  de nos 16 derniers contenus n'est pas signalé (contenu complet identique, `updatedAt` compris :
  improbable).
