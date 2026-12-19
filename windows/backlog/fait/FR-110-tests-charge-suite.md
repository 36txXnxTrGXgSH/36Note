# FR-110 — Tests sensibles à la charge : suite de FR-103
- Priorité : P2 · Jalon : M2 · Crates : note36-core, note36-ia, note36-app · Dépend de : FR-103
- Taille : S

## Critères d'acceptation
- [x] `lignes/tests.rs` (pire de 20 insertions < 50 ms), note36-ia `cinquante_ajouts…` et
      `l_application_voit…`, note36-app `onglets::tests` : plus de borne absolue courte sans
      marge mesurée ; garanties réelles conservées.
- [x] 50 tours en parallèle avec des compilations : 0 échec.

## Journal
- 2026-12-19 Décisionnaire : créée d'après la revue 3.
- 2026-12-19 Dépile : livrée — **correction réelle** dans `magasin/surveillance.rs` : un fichier
  illisible au moment de la vérification (tenu par un autre processus, `Vu::Inconnu`) n'était
  revu qu'à la notification suivante — un changement pouvait rester inaperçu ; il est désormais
  revu au battement suivant (200 ms, `Guetteur::a_revoir`). Test Windows
  `surveillance_revoit_un_fichier_tenu_un_instant` (fichier ouvert sans partage de lecture
  pendant le renommage) : échoue sans la correction, passe avec. Tests : `magasin/tests.rs` —
  attente d'un événement attendu portée de 10 s à `PATIENCE_SOUS_CHARGE` (60 s ; 10 s ont été
  dépassées quand quatre copies tournaient avec des compilations), `huit_fils` ouvre ses
  magasins avant de lancer les fils, `surveillance_regroupe_les_rafales` inchangé depuis FR-103
  (borne haute liée à la durée mesurée de la rafale) ; `lignes/tests.rs` — meilleur des 20
  insertions comparé (× 4) à la reconstruction du document entier mesurée dans le même test (une
  insertion qui recalculerait toute la note la vaudrait) ; note36-ia — `l_application_voit_…`
  (deux tests, renommés sans « en moins d'une seconde ») attendent l'événement jusqu'à 60 s et
  affichent la latence (≤ 1 s prouvée par `tests/magasin_processus.rs`) ;
  `cinquante_ajouts_pendant_que_l_application_ecrit` : le connecteur (attente de 5 s, non
  réglable depuis le test) était affamé par l'application qui reprenait le verrou aussitôt
  rendu ; l'application laisse désormais trois fois la durée mesurée de chaque écriture (30 ms
  au moins) et attend elle-même 60 s ; aucune perte et ordre toujours vérifiés. **À signaler
  (connecteur, hors de mes fichiers)** : l'écriture et sa ligne de journal sont deux
  transactions ; sous charge, la ligne a échoué sur `Occupe` après l'écriture (« écriture
  ajouter_a_la_note sur n faite mais non journalisée ») → écriture faite mais non annulable, et
  le client reçoit -32603 ; un `Occupe` sur l'écriture elle-même donne aussi -32603 au lieu d'un
  refus « réessayer ». Écrire la ligne dans la même transaction (ou réessayer la ligne) et
  traduire `Occupe` en refus réglerait les deux ; note36-app (tests seulement, fichiers de l'agent application) —
  `onglets::tests` : ouverture réessayée sur `Occupe` (ouverture ou première note) dans 60 s,
  plus de borne < 1 s (latence prouvée par la veille et la surveillance), fluidité comparée à la
  durée mesurée du verrou tenu ; `images::tests` : 12 Mpx comparé (× 4) à la durée mesurée du
  décodage, refus d'une image trop grande prouvé par `TropGrande` (borne 1 s). Mesures (50 tours
  en parallèle avec des `cargo build --workspace`) : app `onglets::tests` + `images::tests`,
  3 copies → 0 échec sur 150 ; core `magasin::` (39 tests dont la surveillance), 4 copies → 0 échec sur 200 ; note36-ia
  (`voit`, `cinquante`) et `lignes` (insertion), 3 copies → 0 échec sur 150 + 150. Réserve
  honnête : avant cette dernière série, avec le même code, `cinquante_ajouts` a échoué une fois
  (tour 7 sur 21, sortie non gardée : -32603, très probablement l'attente de 5 s du connecteur
  dépassée, cf. ci-dessus) — sans réglage de cette attente côté connecteur, le test ne peut pas
  être rendu certain sous une charge extrême. Commit « FR-110 : tests sensibles à la
  charge (suite de FR-103) et surveillance revue au battement ».
- 2026-12-19 Décisionnaire : ajouter `rapide::tests::deux_processus_un_seul_dossier` (attente de verrou 5 s) et `synchro::tests::ecran_analyse_revue_plus_tard_sans_rien_ecrire` (20 s).
- 2026-12-19 Dépile : complément livré — `rapide::tests::deux_processus_un_seul_dossier` :
  magasins ouverts par `ouvrir_patient` (ouverture réessayée sur `Occupe`, attente du verrou
  60 s ; un seul dossier créé toujours prouvé) ; `synchro::tests` (fichier de l'agent
  application, seules mes lignes commitées) : les trois bornes de 20 s (`attendre`, ouverture
  de session, écriture vue par la veille) portées à `PATIENCE` (60 s). Commit « FR-110 :
  rapide et synchro, bornes sous charge ».
- 2026-12-19 Review : ACCEPTÉE — rejoué au commit e5c5a2b : suite complète verte, puis sous charge (Gradle Android en cours) trois copies en parallèle de `note36-core magasin::` (40 tests, dont `surveillance_revoit_un_fichier_tenu_un_instant`) et de `note36-ia voit|cinquante` : 0 échec sur 6. Correction réelle relue (`Guetteur::a_revoir` : un fichier `Vu::Inconnu` est revu au battement de 200 ms ; un fichier durablement illisible est relu à chaque battement, coût négligeable). Bornes : plus de borne absolue courte, garanties conservées (insertion comparée à la reconstruction mesurée, latence ≤ 1 s prouvée par `tests/magasin_processus.rs`, aucune perte et ordre dans `cinquante_ajouts`). Signalement retenu pour le décisionnaire : écriture du connecteur et ligne du journal en deux transactions (`Occupe` sur la ligne → écriture faite, non annulable, -32603 au client) — même risque côté téléphone (revue de FR-088).
