# FR-083 — Synchronisation avec le téléphone
- Priorité : P2
- Jalon : M4 · Crates : note36-sync · Dépend de : FR-005, FR-077, FR-082
- Taille : M

## Besoin
Appliquer le moteur de décision à la source « téléphone » : copier, supprimer, signaler les
conflits, sans jamais déchiffrer une note protégée sans son mot de passe (cahier § 3).

## Critères d'acceptation
- [x] Analyse : `/api/sync/etat` + état local → plan (FR-077) ; seuls les éléments à copier ou à
      comparer sont lus (`/api/sync/lire`).
- [x] Application : côté PC en une transaction `Magasin::modifier` ; côté téléphone par
      `/api/sync/appliquer` avec les empreintes attendues ; 409 → nouvelle analyse proposée, rien
      d'écrit côté PC pour ces éléments ; registre mis à jour seulement si tout a réussi.
- [x] Images transférées dans les deux sens (chiffrées).
- [x] Notes protégées copiées chiffrées ; conflit sur une note protégée : comparaison seulement
      après saisie du mot de passe (fusion FR-078 sur le contenu déchiffré, rechiffré avec la même
      clé), sinon choix sans comparaison.
- [x] Test bout en bout avec un faux pont : copies dans les deux sens, suppression propagée,
      conflit, 409.
- [x] (D-037) Envoi au pont découpé sous les deux plafonds : ≤ 500 entrées par liste, corps
      ≤ 24 Mio images comprises ; élément trop gros seul refusé pour lui seul ; suppressions par
      sous-arbres (tests `envoi_decoupe_sous_les_deux_plafonds…`, `suppressions_par_sous_arbres…`).
- [x] (D-037) Identifiant d'appareil du téléphone inscrit dans le registre ; s'il change, registre
      ignoré pour cette synchro, aucune suppression, écran averti (test
      `telephone_reinstalle_registre_ignore_aucune_suppression`).
- [x] (D-037) Cas 409 après l'écriture PC de `resoudre_conflit` documenté (module, ARCHITECTURE)
      et testé.

## Réalisation (pour la revue)
- `crates/note36-sync/src/synchro_telephone.rs` : `DistantTelephone` (trait `Distant` du moteur
  commun de FR-080) et `synchroniser_telephone`.
- `synchro.rs` :
  - `fusion_conflit` : une note protégée n'est comparée qu'avec son coffre ouvert ;
  - `Choix` et `resoudre_conflit` : version retenue écrite sur le PC en une transaction (règle des
    coffres), puis envoyée avec l'empreinte attendue, puis accord de l'élément seul.
- Garde-fous D-032 appliqués :
  - liste déclarée par le téléphone (`nombre`, `empreinteListe`), ajoutée côté Android dans la
    même livraison D-022 (commit Android local d0d0434) ;
  - seuil de suppressions ;
  - forme stockée seulement.
- Un 409 est un refus élément par élément : rien n'est écrit sur le PC pour ces éléments (les
  écritures vers le téléphone partent du PC), et le registre est inchangé
  (`Rapport::refuses`, nouvelle analyse proposée).
- Images dans les deux sens, chiffrées telles quelles, avec la règle de FR-107.
- Tests : `synchro_telephone/tests.rs` (8), contre un faux téléphone qui imite `SyncApi.kt` :
  - copies et images dans les deux sens, puis plus rien à lire ni à envoyer ;
  - suppressions propagées dans les deux sens ;
  - conflit signalé puis fusionné ;
  - 409, avec le registre inchangé puis la nouvelle analyse ;
  - liste tronquée ;
  - jeton expiré ;
  - note protégée copiée chiffrée, fusionnée seulement coffre ouvert et rechiffrée avec la même
    clé ;
  - choix sans comparaison.
- Clippy et `cargo test --workspace` passent dans un arbre propre.
- Points à regarder :
  - `resoudre_conflit` n'appelle pas `Distant::conclure` : le dossier partagé tient son manifeste
    dans `appliquer`, et les avis du PC partent à la synchro suivante ;
  - l'écran des conflits et le bouton de synchronisation restent à brancher dans note36-app.

## Retour de revue
Rejoué le 2026-12-19 dans un worktree propre à 0dc9beb : `cargo fmt --check`, `cargo clippy
--workspace --all-targets -- -D warnings` verts ; `cargo test --workspace` : note36-sync 86 verts,
note36-core 481 verts (échecs intermittents sous charge dans note36-app `onglets::tests` et
note36-ia, hors de cette fiche, verts relancés seuls). Android à d0d0434 (worktree propre) :
`:app:testDebugUnitTest` 361 tests, 0 échec, 7 ignorés.

Ce qui est juste : API des fiches acceptées utilisée comme prévu (`appliquer` +
`suppressions_confirmees`, `decider_sur_manifeste`, `enregistrer_accord_partiel`,
`verifier_forme_stockee` avant tout envoi, `FormeEnClair` du registre) ; D-032 : `nombre` +
`empreinteListe` vérifiés avant toute écriture, identifiant en double = liste incomplète, même
calcul des deux côtés (vecteur commun `b315bc33…` dans `synchro_dossier/tests.rs` et
`EmpreinteTest`) ; notes protégées lues et envoyées chiffrées, fusion seulement coffre ouvert,
rechiffrée par `preparer_ecriture` ; 409 = refus élément par élément, registre inchangé ;
seuil D-035 déjà en place (7adc9f2). Android : `Coffres.verifier` refuse un contenu déjà chiffré
illisible avec la clé du coffre ouvert (vrai AES-GCM, test Robolectric), `poserImages` après la
mutation, sur le contenu déchiffré.

Défauts :

1. **Majeur — envoi au téléphone non borné en taille.** `DistantTelephone::appliquer`
   (`synchro_telephone.rs`) met jusqu'à 500 écritures **et toutes leurs images** dans un seul
   `POST /api/sync/appliquer`. Or le pont plafonne le corps à 32 Mo (`HttpServer.CORPS_MAX_SYNC`,
   connexions admises) et chaque liste à 500 entrées (`SyncApi.LISTE_MAX`, images comprises).
   - Scénario : première synchro d'un PC dont une dizaine de notes portent une photo de 4 Mo
     (≈ 5,4 Mo en base64 chacune) → corps > 32 Mo → 413 → `ErreurPont::TropGros` remonte par `?` :
     les copies vers le PC sont faites, rien n'arrive au téléphone, le registre n'est pas écrit ;
     la synchro suivante recalcule le même envoi → **bloquée pour toujours**. Même chose avec plus
     de 500 images dans un paquet (400 pour toute la requête).
   - Correction attendue : paquets bornés aussi par la taille sérialisée cumulée (marge sous
     32 Mo) et par le nombre d'images (≤ 500) ; un élément dont les images dépassent seules le
     plafond est refusé **pour lui seul** (`Retour::refuses`, raison explicite), le reste part.
   - Test attendu : faux pont avec un plafond de corps réglable → plusieurs requêtes, tout
     appliqué ; élément trop gros seul → refusé, les autres appliqués.

2. **Moyen — le téléphone n'est pas reconnu.** `DistantTelephone::appareil` est lu « pour
   vérifier qu'on parle au même » mais rien ne le vérifie, et la source ne le garde pas.
   - Scénario : l'application est réinstallée sur le téléphone (nouvel `identifiantAppareil`,
     base vide) puis réappairée sur la même source → chaque élément du registre est « connu,
     inchangé sur le PC, absent du téléphone » → `SupprimerLocal` pour **toute** la base : sous
     3 éléments, supprimés sans rien demander ; au-delà, l'écran de confirmation propose de tout
     supprimer. Le mode fichier a déjà cette garde (`ErreurSync::IdentiteIncorrecte`).
   - Correction attendue : mémoriser l'`appareil` du téléphone dans la source au premier accord ;
     s'il change, arrêter avant toute écriture avec une erreur explicite (ou repartir sans
     registre : copies dans les deux sens, aucune suppression). Test avec le faux téléphone.

3. **Moyen — images posées après la transaction** (`resoudre_conflit` comme `appliquer`) : même
   défaut que FR-107, corrigé par la correction attendue là-bas.

Mineurs (à corriger ou à documenter dans le module) :
- Les suppressions sont coupées en paquets de 500 sans tenir compte des sous-arbres : un dossier
  et son contenu dans deux paquets → 409 sur le dossier (D-026) ; rattrapé à la synchro suivante.
- `resoudre_conflit` écrit le PC avant le téléphone : un 409 laisse la version tranchée sur le
  PC, registre inchangé, et le conflit revient à l'analyse suivante (sans perte) — le dire dans la
  doc, la fiche annonçant « rien d'écrit côté PC » pour un 409.

## Réponse au retour de revue (D-037, commit a57e032)
1. **Envoi non borné** — `DistantTelephone::appliquer` forme des parts indivisibles (une écriture
   avec ses images ; un sous-arbre de suppressions) puis des paquets sous `PAQUET_MAX` = 500
   entrées par liste (images comprises) et `CORPS_MAX` = 24 Mio de JSON sérialisé (marge sous les
   32 Mio de `CORPS_MAX_SYNC`). Une écriture dont la taille avec ses images dépasse seule le
   plafond est mise dans `Retour::refuses` avec « trop volumineux pour le pont (N Mio …) :
   réduisez ou retirez ses images » ; le reste part. Test : faux téléphone à plafonds réglables
   (413 au-delà du corps, 400 au-delà de 3 entrées) → au moins 3 requêtes, 7 notes et 7 images
   appliquées, l'élément de 20 Ko refusé seul, registre non écrit (refus = nouvelle analyse).
2. **Téléphone non reconnu** — `EtatDistant::appareil` (rempli par `DistantTelephone::etat`,
   `None` pour un dossier) et `Registre::appareil` (serde par défaut : registres anciens lus).
   `analyser` remplace le registre par un registre vide si l'appareil inscrit diffère
   (`Analyse::appareil_change`) : première synchro, copies dans les deux sens, **aucune**
   suppression. À l'accord, les anciens accords ne sont pas gardés et le nouvel appareil est
   inscrit (`registre::enregistrer_appareil`). L'écran le signale en tête de la revue ; la tâche
   de fond n'applique rien dans ce cas. Test : réinstallation (base vide, nouvel identifiant) →
   0 suppression, 5 notes recopiées vers le téléphone, appareil mis à jour, synchro suivante
   normale.
3. **Images après la transaction** — corrigé avec FR-107 (nouvelles images posées dans la
   transaction, `appliquer` et `resoudre_conflit`).
- Mineur sous-arbres : `Envoi::parents` (base du registre) ; un sous-arbre part d'un bloc, les
  enfants avant le dossier ; plus grand qu'un paquet, il est coupé dans cet ordre (test : 4
  enfants + dossier, listes de 2 → dossier reçu en dernier, aucun refus).
- Mineur 409 : documenté dans la doc de `resoudre_conflit` et ARCHITECTURE ; test
  `conflit_refuse_409_apres_ecriture_du_pc_revient_a_l_analyse` (version tranchée gardée sur le
  PC, registre inchangé, conflit revenu avec la nouvelle version du téléphone).
- Vérifié dans un worktree propre à 6141ab0 + les fichiers : `cargo fmt --all --check`, clippy
  `-D warnings`, `cargo test --workspace` verts (note36-sync 95 + 1 ignoré, note36-app 313,
  note36-core 503).

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-19 Dépile : livrée — synchro_telephone.rs, fusion et résolution des conflits, 8 tests bout en bout, commit c14a97c
- 2026-12-19 Review : REFUSÉE — envoi au téléphone non borné en taille (413 au-delà de 32 Mo : synchro bloquée pour toujours), téléphone non reconnu (réinstallé → toute la base proposée à la suppression), images posées après la transaction (voir FR-107) ; voir Retour de revue.
- 2026-12-19 Dépile : reprise après revue, corrections D-037.
- 2026-12-19 Dépile : corrections D-037 livrées (a57e032) — envoi borné, appareil reconnu, 409 documenté ; remise en revue.
- 2026-12-19 Review : ACCEPTÉE — rejoué à 124bb6b (worktree propre) : fmt, clippy -D warnings, `cargo test --workspace` verts (note36-sync 95 + 1 ignoré, note36-app 323, note36-core 505, note36-ia 94) ; Android à 837c3b4 : 371 tests, 0 échec, 7 ignorés. Envoi découpé sous 500 entrées par liste et 24 Mio (images comptées, élément trop gros refusé seul avec sa raison), sous-arbres de suppressions entiers et enfants d'abord, appareil inscrit au registre et registre ignoré s'il change (aucune suppression), 409 après l'écriture PC de `resoudre_conflit` documenté et testé ; D-032 (liste vérifiée, forme stockée) et D-035 intacts. Corrigé en revue (e0beb51, écran FR-084) : avec « Copier sans demander », un autre téléphone était appliqué sans revue, donc sans l'avertissement. Reste (mineur) : un élément trop gros, refusé à chaque synchro, empêche d'écrire le registre tant qu'il existe (bases périmées : conflits ou recopies au lieu de copies automatiques, sans perte).
