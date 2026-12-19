# FR-109 — Sources de synchronisation : intégration dans les deux modes
- Priorité : P1 · Jalon : M4 · Crates : note36-app · Dépend de : FR-084, FR-085
- Taille : M

## Critères d'acceptation (critères 2 à 5 de FR-085)
- [x] Vue complète : état des sources dans la colonne des portefeuilles (pastille + dernière
      synchro), clic = écran des sources.
- [x] Mode rapide : bouton de synchronisation dans la barre d'outils, état dans la barre d'état.
- [x] Synchro au lancement puis toutes les 5 minutes pour les sources branchées, en tâche de
      fond, jamais de suppression massive ni de conflit appliqué sans l'utilisateur (D-032/D-035).
- [x] Sélecteur de dossier natif par `rfd` (D-036), champ texte en repli.
- [x] Test manuel du vrai Gestionnaire d'identification Windows (test ignoré) documenté.

## Réalisation (pour la revue)
- `crates/note36-app/src/synchro/fond.rs` :
  - `passer(magasin, trousseau, source, distant, copier)` : analyse ; sans « Copier sans
    demander », rien n'est écrit (`BilanFond::Faite { a_revoir, conflits }`) ; avec, seuls
    `Plan::automatiques(true)` sont appliqués, `suppressions_confirmees` **toujours faux** (le
    moteur retient les suppressions au-delà du seuil D-035), les conflits ne sont jamais
    appliqués ; date de dernière synchro écrite si l'accord est enregistré.
  - `passer_source` : source non branchée (dossier absent, téléphone injoignable) → rien ;
    trousseau neuf (coffres fermés, les notes protégées voyagent chiffrées).
  - `Fond::suivre`, appelé à chaque image : premier passage au lancement, puis toutes les
    `ReglagesSynchro::intervalle_minutes` (5 par défaut, réglable dans l'écran des sources,
    0 = jamais) ; un seul passage à la fois, sur un fil ; reporté tant qu'un écran de
    synchronisation est ouvert ; `request_repaint_after` pour se réveiller sans événement.
  - `Resume` : « Pas de synchronisation », « Synchronisation… », « Synchronisé »,
    « Conflits (n) », « À revoir (n) », « Hors ligne », « Erreur de synchronisation ».
- Mode rapide : l'état de la barre d'outils (`redaction::barre::synchro`, FR-034, qui affichait
  « Pas de synchronisation ») est publié par `synchro::indicateur` dans le contexte egui et devient
  le bouton : clic = écran des conflits de la première source qui attend l'utilisateur, sinon
  écran des sources ; infobulle « Dernière synchro : téléphone 09:40 · partage 09:41 ».
  **Écart** : l'état est dans la barre d'outils (place de la maquette et de FR-034), pas dans la
  barre d'état, alors modifiée par FR-047 ; à déplacer ou dupliquer si la revue le demande.
- Vue complète : `Synchronisation::colonne`, colonne à gauche (pastille et dernière synchro de
  chaque source, résumé cliquable). La colonne des portefeuilles n'existe pas encore (vue
  complète « en construction ») : à fondre dedans quand elle arrivera.
- Sélecteur de dossier : bouton « Parcourir… » (`rfd::FileDialog::pick_folder`, sur un fil),
  champ texte gardé ; `rfd` ajouté au workspace (D-013, D-036).
- « Synchroniser » est grisé pendant un passage de fond ; un écran fini efface le bilan de sa
  source.
- Tests (`synchro/tests.rs`) : fond sans « Copier sans demander » n'écrit rien ; fond applique
  d'un seul côté et laisse le conflit intact des deux côtés ; fond ne confirme jamais les
  suppressions massives ; résumé ; indicateur publié, lu, clic pris une fois ; heure ;
  `registre::tests` : intervalle par défaut et fichier ancien sans intervalle.
- Test manuel du vrai Gestionnaire d'identification : `cargo test -p note36-sync --
  --ignored gestionnaire_windows` lancé le 2026-12-19 sur Windows 11 : **réussi** (écriture,
  lecture, effacement, effacement d'une clé absente) ; aucune entrée `test:` laissée
  (`cmdkey /list`).
- Note : `redaction/barre.rs` avec le nouvel état avait été emporté par 4af6147 (FR-108, copie
  de travail partagée) avant que le module `indicateur` soit commité ; HEAD ne compilait plus
  entre 4af6147 et ce commit.

## Journal
- 2026-12-19 Décisionnaire : créée en scindant FR-085 (D-036).
- 2026-12-19 Dépile : prise en charge.
- 2026-12-19 Dépile : livrée — tâche de fond, état dans la barre d'outils et la colonne de la vue complète, rfd, test manuel du Gestionnaire réussi, commit bbb801c.
- 2026-12-19 Review : ACCEPTÉE — rejoué sur 8550eb6 puis 3716299 (fmt, clippy -D warnings, tests du workspace verts). Tâche de fond : sans « Copier sans demander » rien n'est écrit ; avec, seuls les changements d'un seul côté, `suppressions_confirmees` toujours faux (seuil D-035 retenu par le moteur, testé), conflits jamais appliqués (testé des deux côtés) ; trousseau neuf, coffres fermés ; reportée tant qu'un écran de synchro est ouvert, « Synchroniser » grisé pendant un passage. État : barre d'outils du mode rapide (conforme au cahier § 1.2, « une seule barre … + état de synchro ») et colonne provisoire de la vue complète ; `rfd` sur un fil, champ texte gardé ; test manuel du Gestionnaire documenté. Correction mineure de la revue : chaque passage de source est protégé par `catch_unwind` (`fond.rs`) — sans cela, une panique (release en `unwind`, D-029) laissait le passage « en cours » et « Synchroniser » grisé jusqu'au redémarrage. Risque restant, hors périmètre : la comparaison d'empreinte juste avant d'appliquer (D-037, FR-083) protège aussi le passage de fond ; tant qu'elle manque, une note modifiée entre l'analyse et l'application peut être écrasée quand « Copier sans demander » est coché (désactivé par défaut). Remarques : la colonne et la ligne « Dernière synchro » rejoindront la colonne des portefeuilles et la barre d'état de la vue complète (FR-053) ; le réglage d'intervalle s'écrit à chaque cran du glisser.
