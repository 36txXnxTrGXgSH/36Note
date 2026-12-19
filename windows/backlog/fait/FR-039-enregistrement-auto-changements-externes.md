# FR-039 — Enregistrement automatique et changements externes en direct
- Priorité : P1
- Jalon : M2 · Crates : note36-app · Dépend de : FR-009, FR-030, FR-032
- Taille : M

## Besoin
Pas de bouton « Enregistrer » à penser : la note s'écrit seule ; et ce que l'IA, la synchro ou
l'autre fenêtre écrivent apparaît en direct, sans jamais écraser un travail en cours.

## Critères d'acceptation
- [x] Écriture 400 ms après la dernière frappe (comme Android) par `Magasin::modifier` ; le titre
      (première ligne, FR-028) suit ; point sur l'onglet pendant l'attente et l'écriture ;
      « Enregistré » ensuite.
- [x] Fermeture d'onglet, bascule de mode, Ctrl+Q, croix, Alt+F4 et fin de session Windows :
      écriture immédiate de ce qui est en attente avant de fermer (test : modification puis
      fermeture en moins de 400 ms → présente sur le disque).
- [x] Échec d'écriture (disque plein, verrou occupé) : bandeau rouge « Enregistrement impossible :
      <raison> », nouvel essai toutes les 5 s, modifications gardées en mémoire, point maintenu ;
      jamais de perte silencieuse.
- [x] Note ouverte modifiée ailleurs, **sans** modification locale en attente : rechargée en ≤ 1 s,
      curseur gardé au plus près (même ligne et colonne, bornées).
- [x] Note ouverte modifiée ailleurs **avec** modification locale en attente : bandeau « Cette note
      a été modifiée ailleurs » — « Recharger » (abandonne la modification locale après
      confirmation) ou « Garder la mienne » (écrit la version locale ; si l'autre version venait de
      l'IA, elle reste dans le journal) ; rien n'est écrasé sans choix (test).
- [x] Notes ajoutées, renommées ou supprimées ailleurs : onglets et liste à jour en ≤ 1 s.
- [x] Test d'intégration : le connecteur MCP ajoute un paragraphe à la note ouverte → visible dans
      l'état de l'éditeur en ≤ 1 s.

## Retour de revue (2026-12-18)
Refusée pour une perte de texte silencieuse à la fermeture de la fenêtre (critère « jamais de
perte silencieuse », priorité « aucune perte de texte »). Le reste est conforme et testé : écriture
400 ms après la frappe, fusion ou conflit sans rien écraser, cohérence des coffres vérifiée dans
la transaction (`porteur_attendu`, refus si le coffre est fermé, chiffré s'il est ouvert), note
supprimée ailleurs recréée, onglet jamais fermé avant une écriture réussie.

**Défaut bloquant.** Dans `app.rs`, `update` appelle `enregistrer_notes_maintenant()` quand
`close_requested()` est vrai, mais **ignore le résultat** de `tout_enregistrer` et n'envoie jamais
`ViewportCommand::CancelClose`. `save()` fait de même. Scénarios exacts :
1. Une note rapide est modifiée, puis un autre processus tient le verrou du magasin (ou le disque
   est plein). L'écriture échoue et le bandeau rouge s'affiche. L'utilisateur clique sur la croix
   (ou Alt+F4, Ctrl+Q) : `tout_enregistrer` rend `false`, la fenêtre se ferme quand même, et le
   texte est perdu sans avertissement.
2. Une note est modifiée ici et ailleurs, sans fusion possible : le bandeau « modifiée ailleurs »
   s'affiche. `tout_enregistrer` saute les onglets en conflit (le test
   `modifiee_ailleurs_avec_attente_fusion_ou_bandeau` vérifie même qu'il rend `false`). La
   fermeture de la fenêtre se fait sans choix, et la version locale est perdue.

**À faire.** Si `tout_enregistrer` rend `false` à la fermeture : `CancelClose`, onglet concerné au
premier plan, et une demande explicite (« Réessayer », « Fermer sans enregistrer »), avec un test
au niveau de l'application (ou d'une fonction `peut_fermer`) qui couvre les deux scénarios.
Vérifier aussi que la fin de session Windows passe bien par `close_requested` : winit ne relaie
pas forcément `WM_QUERYENDSESSION`. Sinon, le documenter.

Mineur (non bloquant) : « Garder la mienne » écrit avec `forcer` sans relire le disque. Si la note
a encore changé ailleurs depuis l'affichage du bandeau, cette nouvelle version est écrasée sans
être montrée. Le journal de l'IA la garde si elle venait du connecteur, mais pas si elle venait
de la synchro.

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-18 Dépile : livrée — cœur : `Operations::enregistrer_note_rapide(id, texte affiché,
  origine, forcer)` dans **une** transaction `Magasin::modifier` : titre et corps séparés (D-001) ;
  note inchangée ailleurs depuis `origine` (comparaison du contenu en clair) → version locale
  écrite, rien de réécrit si identique ; changée ailleurs → fusion à trois voies FR-078
  (`origine`, disque, local) écrite si complète (`Fusionnee`), sinon **rien n'est écrit**
  (`Conflit { ailleurs }`) ; D-028 : la note suit le coffre de son arborescence lu sous le
  verrou (ouvert → chiffrée, fermé → `Verrouille`, rien d'écrit). `recreer_note_rapide` pour une
  note supprimée ailleurs. Application : `onglets/enregistrement.rs` (écriture 400 ms après la
  dernière frappe, point `EnAttente`, bandeau rouge « Enregistrement impossible : … » et nouvel
  essai toutes les 5 s, bandeau « Cette note a été modifiée ailleurs » — Recharger avec
  confirmation / Garder la mienne ; note supprimée ailleurs avec texte en attente → recréée,
  message) ; `session.rs` : relecture en place curseur borné, onglet fermé seulement après
  écriture réussie ; `app.rs` : écriture immédiate à la bascule de mode, à « Ouvrir dans la vue
  complète », sur `close_requested` (croix, Alt+F4) et dans `save`. Tests : 5 dans `rapide`
  (écriture puis rien à réécrire, fusion, conflit puis « garder la mienne », coffre fermé/ouvert,
  recréation) et 6 dans `onglets` (délai 400 ms et point, fermeture < 400 ms, verrou tenu → échec
  puis nouvel essai à 5 s, relecture ≤ 1 s par la veille après `ajouter_blocs` — la fonction de
  l'outil MCP `ajouter_a_la_note` — curseur gardé, fusion / conflit / recharger, note supprimée
  recréée). Lancement réel vérifié (données temporaires). Points pour la revue : Ctrl+Q relève de
  FR-035 (il passera par `tout_enregistrer`) ; « Enregistré » en toutes lettres relève de la barre
  d'état (FR-040) ; la fin de session Windows suppose que winit transmet `CloseRequested`
  (non vérifiable ici) ; l'écriture est synchrone sur le fil de l'interface (verrou tenu par un
  autre processus : jusqu'à 5 s d'attente, `ATTENTE_VERROU`) ; la vérification D-028 est locale
  à `rapide.rs` en attendant le module `coffres` (FR-017, pas encore commité).
- 2026-12-18 Dépile : commit a56d8a2 ; remise en revue.
- 2026-12-18 Review : REFUSÉE — fermeture de la fenêtre (croix, Alt+F4, Ctrl+Q) après un échec
  d'écriture ou avec un conflit en attente : le résultat de `tout_enregistrer` est ignoré, pas de
  `CancelClose`, le texte local est perdu sans avertissement (voir le retour de revue). Le reste
  est conforme et testé.
- 2026-12-18 Dépile (application) : retour de revue traité, commit ad7e363 (avec FR-105).
  **Bloquant** : la demande de fermeture (croix, Alt+F4, Ctrl+Q) appelle `tout_enregistrer` ;
  s'il reste du texte non écrit → `ViewportCommand::CancelClose`, attente des écritures (≤ 10 s,
  fermeture dès que tout est écrit) ; échec d'écriture ou conflit (`SessionRapide::bloquee`) →
  tout de suite l'onglet concerné au premier plan et la fenêtre « Réessayer » / « Fermer sans
  enregistrer… » (confirmation « Le texte non enregistré sera perdu ») / « Annuler »
  (`fermeture.rs`, décision pure `decider`). `save()` n'écrit plus rien en silence (il envoie
  au fil d'écriture). Tests des deux scénarios : `echec_d_ecriture_garde_le_texte_et_reessaie`
  (verrou tenu → `en_attente` et `bloquee`, `decider` = `Demander`, liste « … — écriture
  impossible pour l'instant ») et `modifiee_ailleurs_avec_attente_fusion_ou_bandeau` (conflit →
  `Demander`), plus 4 tests de `fermeture`. **Fin de session Windows** : vérifiée dans les
  sources, winit 0.30 ne relaie pas `WM_QUERYENDSESSION`/`WM_ENDSESSION` → documenté
  (`fermeture.rs`, ARCHITECTURE) et décision demandée dans FR-105. **Mineur** : « Garder la
  mienne » relit le disque dans la transaction ; une version encore plus récente que celle
  montrée revient en `Conflit` et s'affiche (test cœur `conflit_rien_n_est_ecrase` et test
  application). Remise en revue.
- 2026-12-19 Review : ACCEPTÉE — le défaut bloquant est corrigé (ad7e363). À la demande de
  fermeture (croix, Alt+F4, Ctrl+Q, et `Close` envoyé par l'application, qui repasse par
  `close_requested`) : s'il reste du texte non écrit → `CancelClose`, attente des écritures
  (au plus 10 s, fermeture dès que tout est écrit) ; échec ou conflit → onglet au premier plan
  et fenêtre « Réessayer / Fermer sans enregistrer… (confirmé) / Annuler ». `decider` pur et
  testé, deux scénarios de la revue couverts. « Garder la mienne » relit le disque : une
  version plus récente revient en conflit (test). Fin de session Windows non relayée par winit :
  documentée, décision demandée dans FR-105.
  clippy et fmt propres, 892 tests verts à 4903f62.
