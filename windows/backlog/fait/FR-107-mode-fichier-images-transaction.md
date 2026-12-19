# FR-107 — Synchronisation mode fichier : images posées dans la transaction
- Priorité : P1 · Jalon : M4 · Crates : note36-sync, note36-core · Dépend de : FR-080
- Taille : S

## Besoin
FR-080 pose ou remplace les images reçues **avant** la transaction des notes, et les remplace
dès que le chiffré diffère (donc presque à chaque synchro) : si les coffres refusent
l'opération, l'image locale a changé sans la note.

## Critères d'acceptation
- [x] Images posées/remplacées seulement si la transaction des notes est admise (comme
      l'import FR-017), sinon rien ne change sur le disque (test du refus).
- [x] Remplacement seulement si le **contenu déchiffré** diffère (ou, coffre fermé, si
      l'empreinte de l'image change) ; une synchro sans changement ne réécrit aucune image (test).
- [x] Même règle vérifiée côté pont (FR-083).
- [x] (D-037) Images **nouvelles** posées dans la transaction (après la règle des coffres) et
      effacées si elle échoue, dans `appliquer` et `resoudre_conflit` ; remplacements après le
      commit ; échec de pose simulé → la synchro suivante apporte l'image (test).
- [x] (D-037) Deux images illisibles : la locale est gardée des deux côtés (Rust testé, Android
      aligné et testé, commit Android local 837c3b4).

## Réalisation (pour la revue)
- `synchro.rs` : `image_a_ecrire`, `preparer_images` (avant la transaction, rien n'est écrit) et
  `poser_images` (après la transaction admise). Les deux chemins les utilisent : `appliquer` et
  `resoudre_conflit`.
- Remplacement seulement si le contenu **déchiffré** diffère. La clé vient du bloc (note
  protégée : blocs déchiffrés par le trousseau, coffre ouvert). Sans clé, c'est l'empreinte
  SHA-256 du chiffré qui décide. Une image illisible avec la clé du bloc ne remplace jamais une
  image lisible.
- Côté pont (dépôt Android, même livraison D-022, commit Android local d0d0434) : `SyncApi.poserImages` posait déjà après la
  mutation. Il compare désormais le contenu déchiffré (clé du bloc via `NoteAccess.blocksOf`),
  avec 409 pour une image illisible avec sa clé. Test `SyncPontTest`.
- Tests : `synchro_dossier/tests.rs` :
  - la décision `image_a_ecrire` (absente, identique, rechiffrée, tournée, illisible, sans clé) ;
  - une image rechiffrée n'est pas réécrite, une image changée est remplacée ;
  - images non posées si les coffres refusent.

  Le chemin téléphone passe par le même moteur.

## Retour de revue
Rejoué le 2026-12-19 dans un worktree propre à 0dc9beb (fmt, clippy -D warnings, note36-sync 86
tests verts) et Android à d0d0434 (361 tests, 0 échec). `image_a_ecrire` est juste (absente :
posée ; même contenu rechiffré : gardée ; contenu changé : remplacée ; illisible avec la clé du
bloc : jamais à la place d'une lisible ; sans clé : empreinte du chiffré), testée ; refus des
coffres → aucune image posée (test) ; `SyncApi.poserImages` suit la même règle (test
`SyncPontTest`). Mais :

1. **Moyen — une image posée après le commit peut manquer pour toujours.** `poser_images` est
   appelé après `magasin.modifier` (`appliquer` et `resoudre_conflit`, `synchro.rs`).
   - Scénario : écriture d'image en échec après la transaction admise (disque plein, fichier
     tenu par un antivirus) ou arrêt du programme entre les deux (fin de session, D-033) → la
     note est enregistrée sans son fichier image, la synchro rend une erreur, le registre n'est
     pas écrit. À la synchro suivante la note est identique des deux côtés → `Action::Rien` →
     l'image n'est **plus jamais** demandée. Avant FR-107 l'échec survenait avant la transaction
     et la synchro suivante recommençait. L'import (FR-017), cité par le critère, pose les images
     **dans** la transaction une fois la règle des coffres passée, et les efface
     (`images::effacer(posees)`) si l'écriture des notes échoue.
   - Correction attendue : faire comme FR-017 pour les images **nouvelles** (posées dans la
     fermeture après `faire_respecter`, effacées si la transaction échoue) ; les remplacements
     peuvent rester après le commit (l'ancienne image, lisible, reste en place). Ou bien, à
     l'analyse, redemander les images manquantes des éléments déjà d'accord.
   - Test attendu : échec simulé de la pose d'une image (point d'injection de test) → la synchro
     suivante apporte l'image.

Mineur : les deux images (locale et reçue) illisibles avec la clé du bloc : Rust garde la
locale, Android remplace (`SyncApi.decider` → `REMPLACER`) ; aligner les deux côtés.

## Réponse au retour de revue (D-037, commits a57e032, Android 837c3b4)
1. **Image manquante pour toujours** — `poser_images` remplacé par `poser_nouvelles` (dans la
   fermeture de `magasin.modifier`, après `coffres::faire_respecter`, ids posés notés) et
   `remplacer_images` (après le commit). Si la fermeture échoue (coffre, image, écriture des
   notes), `images::effacer(posees)` : aucune image sans note, aucune note sans image ; la synchro
   suivante recommence. Même chose dans `resoudre_conflit`. Point d'injection de test
   `ECHEC_POSE_IMAGE` (thread-local, `cfg(test)`). Test
   `image_non_posee_rien_ecrit_puis_apportee_a_la_synchro_suivante` : échec simulé → erreur,
   aucune note ni image ; synchro suivante → note et image présentes.
- Mineur alignement : Rust gardait déjà la locale (test ajouté
  `deux_images_illisibles_la_locale_est_gardee_d_037`). Android `SyncApi.decider` : les deux
  illisibles → `GARDER` (200, fichier inchangé) au lieu de `REMPLACER` ; nouveau test
  `SyncPontTest` ; le test des images posées/remplacées chiffre désormais vraiment avec la clé du
  bloc (il remplaçait deux contenus illisibles). `SyncPontTest` 24/24 ; suite Android complète
  rejouée avec FR-089. Pas de versionCode ni de Changelog : livraison Android unique (D-022).

## Journal
- 2026-12-19 Décisionnaire : créée d'après la revue de FR-080.
- 2026-12-19 Dépile : livrée — images posées après la transaction, remplacées sur le contenu déchiffré (Rust + Android), commit 429a30a
- 2026-12-19 Review : REFUSÉE — images posées après le commit : un échec ou un arrêt entre les deux laisse la note sans image, jamais redemandée ; poser les nouvelles dans la transaction comme FR-017 (voir Retour de revue).
- 2026-12-19 Dépile : reprise après revue, corrections D-037.
- 2026-12-19 Dépile : corrections D-037 livrées (a57e032, Android 837c3b4) — images nouvelles dans la transaction, deux illisibles = locale gardée ; remise en revue.
- 2026-12-19 Review : ACCEPTÉE — images nouvelles posées dans la fermeture de `Magasin::modifier` après `coffres::faire_respecter`, effacées si elle échoue (`appliquer` et `resoudre_conflit`), remplacements après le commit ; test d'échec simulé puis image apportée à la synchro suivante ; deux images illisibles = locale gardée (Rust testé, Android 837c3b4, `SyncPontTest` 24/24). Risque signalé au décisionnaire (hors critères) : côté téléphone, `SyncApi.poserImages` pose toujours après la mutation ; un échec d'écriture (500) ou un arrêt de l'appli entre les deux laisse la note du téléphone sans son image, que le PC ne renvoie plus (notes identiques → Rien) ; l'image reste sur le PC.
