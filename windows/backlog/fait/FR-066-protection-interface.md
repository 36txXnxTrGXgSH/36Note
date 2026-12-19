# FR-066 — Protection : interface de la vue complète
- Priorité : P2
- Jalon : M3 · Crates : note36-app · Dépend de : FR-043, FR-055, FR-065
- Taille : S

## Besoin
Protéger, déverrouiller et retirer la protection d'un portefeuille, d'une section ou d'une page.

## Critères d'acceptation
- [x] « Protéger par mot de passe » : deux saisies identiques exigées, avertissement « Sans ce mot
      de passe, le contenu est irrécupérable, sur le PC comme sur le téléphone », case
      « Reverrouiller dès qu'on quitte ».
- [ ] « Retirer la protection » (élément déverrouillé, confirmation) ; « Déverrouiller » (même
      fenêtre que FR-043) ; « Verrouiller tout ».
- [ ] Cadenas fermé / ouvert dans les colonnes et onglets ; contenu d'un élément verrouillé masqué.
- [ ] Déplacer vers ou depuis un coffre fermé : message explicite (FR-065).

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-19 Dépile (application) : livrée en partie, commit f66c37c — module `onglets::coffre`
  sur le cœur de FR-065.
  - Fait : fenêtre « Protéger par mot de passe » (deux saisies identiques exigées,
    avertissement exact, « Reverrouiller dès qu'on quitte »), « Changer le mot de passe »
    (actuel, puis nouveau deux fois ; `biometric` effacé par le cœur, D-038), « Retirer la
    protection » (confirmation, mot de passe demandé si le coffre est fermé). Saisies en
    `Zeroizing`, vidées dès l'envoi avec l'état egui des champs (historique d'annulation
    compris), transport dans `Secret` au `Debug` muet ; dérivation sur le fil d'écriture après
    les écritures en attente ; refus du cœur montrés (« Mot de passe incorrect », « déjà
    protégé »). « Déverrouiller » (formulaire de FR-043) et « Verrouiller tout » existent déjà
    en mode rapide.
  - Point d'entrée **en mode rapide** : Paramètres > Notes protégées, pour le dossier des
    notes rapides (état 🔒 / 🔓, boutons selon l'état). API pour la vue complète :
    `SessionRapide::demander_coffre(magasin, Genre, id)` (note ou dossier).
  - **Reste, côté vue complète** (FR-053 à FR-055, pas encore livrées ; `vue_complete/` est
    l'arbre d'un autre agent) : menus des colonnes qui appellent `demander_coffre`, cadenas
    fermé / ouvert dans les colonnes et onglets, contenu masqué, messages de déplacement
    vers / depuis un coffre fermé (`SourceVerrouillee`, `CibleVerrouillee` déjà en clair dans
    le cœur). Critères 2 à 4 laissés ouverts pour cela.
  - Mise à zéro au mieux du texte déchiffré (demande du coordinateur, limite de FR-043) :
    `protection::effacer_texte` reprend les blocs du document d'un onglet qui se reverrouille
    ou d'un onglet protégé fermé et écrase leur texte ; l'historique d'annulation (privé à
    `redaction`) et les caches d'egui restent libérés sans mise à zéro (impossible sans
    `unsafe`).
  - 3 tests (`tests_coffre.rs`) : saisies vérifiées et jamais dans un `Debug`, cycle complet
    sur le dossier rapide (contenu chiffré sur le disque, mauvais mot de passe actuel, nouveau
    mot de passe accepté ailleurs, retrait coffre fermé, de nouveau en clair), note avec
    `autoRelock`.
- 2026-12-19 Review : ACCEPTÉE (partie mode rapide et fenêtres de protection ; critères 2 à 4 transférés à FR-111) — rejoué sur e81b545 : fmt, clippy et tests verts (seul `rapide::tests::deux_processus_un_seul_dossier` a échoué une fois sous charge, attente du verrou de 5 s ; vert trois fois seul, fiche FR-110). Deux saisies identiques exigées (vide refusé), avertissement exact de perte, « Reverrouiller dès qu'on quitte » (`autoRelock` écrit, test) ; saisies en `Zeroizing`, effacées dès l'envoi avec l'état egui des champs (`saisies_vides` testé) et jamais dans un `Debug` (`Secret(…)`, `EcranCoffre` sans les champs, test) ; dérivation PBKDF2 sur le fil d'écriture après `tout_enregistrer`, fenêtre grisée « Calcul de la clé… » ; contenu chiffré sur le disque après protection, de nouveau en clair après retrait coffre fermé (test). Un texte tapé pendant le calcul est écrit ensuite par `preparer_ecriture`, chiffré avec la clé ouverte (jamais en clair). Mineurs : egui peut réallouer le tampon d'une saisie pendant la frappe (anciens octets libérés sans mise à zéro) et garde des mises en page en cache — limite « au mieux » sans `unsafe`, déjà documentée ; le cas « texte en attente pendant la protection » n'a pas de test dédié.
