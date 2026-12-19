# FR-085 — Sources de synchronisation : ajout, état, déclenchement
- Priorité : P2
- Jalon : M4 · Crates : note36-app · Dépend de : FR-040, FR-053, FR-080, FR-083
- Taille : M

## Besoin
Déclarer le téléphone et les dossiers, voir leur état partout où la maquette le montre.

## Critères d'acceptation
- [x] « Ajouter une source » → Téléphone : adresse (préremplie `127.0.0.1:8037` pour le câble USB,
      saisie libre pour le Wi-Fi ou le Bluetooth), code à 6 chiffres, « Tester la connexion »,
      aide pas à pas pour `adb forward` ; Dossier : sélecteur, phrase de synchronisation (deux fois
      à la création, avertissement de perte), nom affiché.
- [ ] Colonne des portefeuilles : chaque source avec pastille (verte connectée / grise non branchée
      / rouge erreur) et libellé (« Téléphone · câble USB », « Dossier cloud · OneDrive »).
- [ ] Barre du mode rapide : « Synchronisé », « Synchronisation… », « Conflits (2) », « Hors
      ligne » ; clic → écran FR-084.
- [ ] Barre d'état de la vue complète : « Dernière synchro : téléphone 09:40 · OneDrive 09:41 ».
- [ ] Bouton « Synchroniser » ; dossiers synchronisés au lancement puis toutes les 5 minutes
      (réglable) ; téléphone à la demande (proposition).
- [x] Retirer une source (confirmation ; FR-076 efface son registre).

## Question au décisionnaire
La maquette montre « Synchroniser « Personnel » avec » et un portefeuille « lié au téléphone » :
la synchro se règle-t-elle **par portefeuille** ou pour toute la base ? La fiche prévoit un champ
`portee` (FR-076) mais l'interface « toute la base » par défaut.

## Réalisation (pour la revue)
Périmètre fixé par le coordinateur : l'écran des sources (dossier partagé, téléphone par câble
avec « adb forward », état, dernière synchro). Les critères 2 à 5 (colonne des portefeuilles,
barre du mode rapide, barre d'état de la vue complète, synchro au lancement et toutes les
5 minutes) **restent à faire** : l'état et la date sont déjà disponibles
(`sources::verifier`, `ReglagesSynchro::dernieres`) pour les afficher ailleurs.
- `crates/note36-app/src/synchro/sources.rs`, « Fichier › Synchroniser… » :
  - liste des sources avec pastille (verte connectée, grise non branchée, rouge erreur, vérifiée
    sur un fil à l'ouverture et par « Vérifier »), libellé (« Téléphone · câble USB »,
    « Téléphone · Wi-Fi », « Dossier · <nom> »), « Dernière synchro : jj/mm/aaaa hh:mm »
    (mémorisée à chaque synchro réussie), « Synchroniser », « Retirer » avec confirmation
    (registre et bases FR-076, secrets, date) ;
  - « Ajouter le téléphone » : nom, adresse préremplie `127.0.0.1:8037`, code à six chiffres,
    aide pas à pas, bouton « Rediriger le port (adb forward) » (`pont::trouver_adb` +
    `lancer_adb_forward`, au clic seulement, D-011), « Tester la connexion et ajouter »
    (appairage ; le jeton va au Gestionnaire d'identification, la source n'est déclarée qu'après) ;
  - « Ajouter un dossier partagé » : chemin (champ texte, pas de sélecteur : aucune dépendance de
    dialogue dans le projet), nom affiché, phrase deux fois avec avertissement de perte ; un
    dossier neuf est créé (`DossierSync::creer`), un dossier existant est rejoint avec sa phrase ;
    la phrase va au Gestionnaire.
  - `sources::connexion` ouvre l'autre côté (sur le fil de l'analyse) ; un dossier absent donne
    « … rien n'a été fait ».
- Secrets : `GestionnaireWindows` dans l'application, `SecretsEnMemoire` dans les tests.
- Tests : dossier ajouté, phrases différentes refusées, autre phrase refusée, synchronisé par
  l'écran puis seconde analyse vide (manifeste cohérent), date mémorisée, retrait complet ;
  dossier débranché ; code et adresse du téléphone vérifiés, port fermé → rien de déclaré.
- Question au décisionnaire (portée par portefeuille) : non tranchée, l'écran montre « Toute la
  base ».

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-19 Dépile : prise en charge (écran des sources : dossier partagé, téléphone par câble avec « adb forward », état, dernière synchro).
- 2026-12-19 Dépile : livrée en partie — écran des sources (ajout téléphone/dossier, adb forward, état, dernière synchro, Synchroniser, Retirer), commits 1d00f92, ed76a4a ; critères 2 à 5 restants.
- 2026-12-19 Review : ACCEPTÉE (écran des sources seulement, D-036 : critères 2 à 5 → FR-109) — rejoué à bbb801c (worktree propre) : fmt, clippy -D warnings, cargo test --workspace verts. Jeton et phrase au Gestionnaire d'identification, jamais en fichier, effacés au retrait avec registre et bases ; source déclarée après l'appairage seulement ; `adb forward` au clic seulement, sur un fil ; vérifications, appairage et dérivation de la phrase hors du fil d'interface ; ed76a4a ne laisse dans app.rs / menus.rs que les lignes de la synchro. Critère 1 : le sélecteur `rfd` exigé par D-036 manquait à 1d00f92, il est arrivé avec bbb801c (FR-109, « Parcourir… », champ texte en repli). Remarque : `EcranSynchro::fermer` garde `contexte` (ancien trousseau en mémoire jusqu'à la synchro suivante), noté dans FR-084.
