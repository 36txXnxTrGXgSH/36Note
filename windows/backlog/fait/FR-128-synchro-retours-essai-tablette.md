# FR-128 — Synchronisation : défauts vus à l'essai réel avec la tablette
- Priorité : P1 · Jalon : M5 · Crates : note36-app · Dépend de : FR-081, FR-084, FR-085
- Taille : S

## Contexte
Essai réel le 2026-12-19 : 36Note Windows (build fa95ea3, dossier de test) ↔ tablette Lenovo
(Android 16, 36Note 1.26 neuve) par câble USB. Ce qui marche : appairage par code, PC → tablette
(dossier, notes, titres, gras/italique, listes, tableau), tablette → PC (modification, création,
image), suppression PC propagée, conflit détecté (« Fusion impossible : 1 point à trancher ») et
« Garder les deux » (copie « (PC) » des deux côtés), seconde synchro = 0 partout.

## Défauts à corriger
1. **Nom de la source ignoré** : saisi « Tablette » dans « Ajouter le téléphone », la source
   s'appelle ensuite « Téléphone · câble USB » partout (fenêtre, colonne, barre d'état, titre de
   l'analyse « Toute la base ↔ Téléphone »). Garder le nom saisi (défaut « Téléphone »).
2. **« Synchronisé » avant toute synchro** : juste après l'ajout, la colonne « Sources de
   synchro » affiche « ● Synchronisé » alors que la dernière synchro est « jamais ». Afficher
   « Jamais synchronisé » (ou rien) tant qu'aucune synchro n'a abouti.
3. **Fenêtre « Sources » au-dessus de l'analyse** : lancée depuis la fenêtre « Sources de
   synchronisation », l'analyse « Synchronisation » s'ouvre **dessous** ; les compteurs et
   « Appliquer la synchronisation » sont cachés (seul un bord dépasse). Fermer « Sources »
   referme aussi l'analyse en cours. Attendu : l'analyse passe devant (ou « Sources » se ferme
   quand l'analyse s'ouvre) ; fermer l'une ne ferme pas l'autre.
4. **Bilan inexact après « Garder les deux »** : bilan « 0 copiée(s) vers téléphone » alors que
   la copie « Idées de voyage (PC) » a bien été écrite sur la tablette. Compter les copies créées
   par la résolution des conflits.
5. **Bouton « Synchroniser » de la barre de titre** : il ouvre la fenêtre des sources au lieu de
   synchroniser. Avec une seule source connectée, il doit lancer l'analyse directement (la
   fenêtre des sources reste accessible par le menu et la colonne).

## Critères d'acceptation
- [x] 1 à 5 corrigés, chacun avec un test qui échoue sur l'ancien code (état de l'interface,
      sans appareil réel : faux pont des tests existants).
- [x] `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`,
      `cargo test --workspace` verts.

## Journal
- 2026-12-19 Décisionnaire : créée après l'essai réel avec la tablette.
- 2026-12-19 Dépile : livrée — commit 041498a. (1) `sources::nom_distant` rend le nom saisi
  (« Téléphone » si vide) : libellé, en-tête de l'analyse, barre d'état ; « Garder le
  téléphone » décidé par le type de source (`EcranSynchro::telephone`). (2)
  `fond::Resume::JamaisSynchronise` tant qu'une source n'a pas de date de dernière synchro.
  (3) Cause : egui range les fenêtres de même ordre selon l'ordre mémorisé (persisté par
  eframe) ; quand l'analyse s'ouvre dans la même image qu'un appui sur la fenêtre des sources,
  les deux « veulent être dessus » et l'ordre ancien l'emporte. Fenêtre « Synchronisation » en
  `Order::Foreground` ; `Synchronisation::fermer` ne ferme plus que les sources. (4)
  `resoudre_conflit` remplit `Rapport::compteurs` avec ce qu'il a écrit (PC, envois acceptés
  dont la copie « (PC) », suppressions) ; le bilan l'additionne pour les quatre choix et les
  conflits de suppression. (5) `Synchronisation::synchroniser_maintenant` : la seule source
  connectée (ou seule pas connue débranchée / en erreur) est analysée directement, sinon
  l'écran des sources ; le menu ouvre toujours les sources. Tests `fr128_*` (6, tous rouges
  sur l'ancien code ; faux pont d'appairage local pour le 1) ; fmt, clippy `-D warnings`,
  `cargo test --workspace` verts, `cargo build --release --workspace` fait.
- 2026-12-19 Review : ACCEPTÉE — rejeu à 5fdd8b6 (worktree temporaire) : fmt, clippy
  `-D warnings`, `cargo test --workspace` ×2 (1362 verts), `cargo build --release --workspace`.
  `resoudre_conflit` : seul le compte rendu change (aucune écriture modifiée ; D-035, D-037
  intacts), synchro suivante vide pour les 4 choix et pour « supprimée d'un côté » (assertion
  ajoutée). Corrigé en revue (de4e483) : la fenêtre d'analyse en `Order::Foreground` masquait
  le déverrouillage d'un coffre ouvert après elle → ordre normal + demande de premier plan à
  l'ouverture seulement (`EcranSynchro::passer_devant`) ; nom de source nettoyé et borné à 40
  caractères, dossier sans nom → « Dossier partagé » ; tests « deux sources dont une seule
  connectée » et double clic (une seule analyse). Demande du décisionnaire (056f991) :
  « Renommer » sur chaque carte des sources (Entrée, Échap, vide → « Téléphone », borné ;
  `registre::renommer_source` ne touche ni jeton, ni registre, ni appareil) et `nomAppareil`
  du pont en gris sous le nom. Après corrections : 1368 tests verts ×2, clippy, fmt, release.
  Reste : « Jamais synchronisé » s'affiche dès qu'UNE source n'a jamais abouti, même si
  l'autre est à jour (choix assumé) ; les noms saisis sont mis en minuscules dans certaines
  phrases (« vers tablette »), comme l'étaient déjà les noms de dossier.
