# Livraison Android 1.26 — « synchronisation avec 36Note Windows » (D-022)

Une seule version Android porte tout le travail de synchronisation, ses entrées de Nouveautés et
les mesures sur l'appareil (D-022). Ce document prépare cette livraison. Il ne contient ni chemin
de machine ni donnée personnelle ; les commandes utilisent des valeurs d'exemple.

## 1. Commits Android locaux concernés

Dépôt Android public, branche `main`, **en avance de 17 commits sur `origin/main`** au
2026-12-19 ; rien n'est poussé. Du plus ancien au plus récent :

| Commit | Objet | Fiche(s) |
|---|---|---|
| e9ec6d4 | Vecteurs croisés pour 36Note Windows | FR-002 |
| 89ecb34 | Empreinte canonique d'un élément | FR-073 |
| ad7c104 | Avis de suppression | FR-075 |
| 18d6d72 | Vecteurs de 36Note Windows vérifiés par Android | FR-004 |
| 4dbe4b6 | Vecteur d'empreinte aux clés `cellSpans` « 0:1 » | FR-004, FR-075 |
| b14fff3 | Export `.36note` de Windows relu par le téléphone | FR-016 |
| c7adf07 | Écriture canonique des flottants (D-023) | FR-073 |
| 2a62746 | Adresses `/api/sync/*` du pont | FR-081 |
| e0d162e | Avis de suppression écrits de façon atomique | FR-102 |
| 3f37885 | Coffres : règle unique à l'import et à la synchro (D-028) | FR-081, FR-104 |
| d0d0434 | Garde-fous D-032 et images FR-107 | FR-083, FR-104, FR-107 |
| 8badc8e | Coffres faits par Windows relus par le téléphone | FR-065 |
| 59f4e87 | API d'automatisation documentée et versionnée | FR-086 |
| df327c5 | Compléments de l'API pour le connecteur IA | FR-087 |
| 7cd7cf6 | Avertissement de suppression définitive (D-038) | FR-086 |
| 837c3b4 | Deux images illisibles : la locale est gardée (D-037) | FR-083, FR-107 |
| 8d5b8dc | Champs JSON inconnus gardés et réécrits | FR-089 |

Avant de pousser : `git log origin/main..main` pour vérifier qu'aucun commit d'un autre travail ne
s'est ajouté ; `git grep` des chemins locaux et des adresses personnelles sur tout l'arbre ;
identité de commit `noreply` seulement.

## 2. À accepter avant la livraison

- **En revue** : FR-089 (champs inconnus, 8d5b8dc).
- **À faire** : FR-112 (Android : images posées avec la mutation, accord partiel si un élément est
  trop gros), à livrer dans la même version.
- Toutes les autres fiches du tableau sont acceptées (`backlog/fait/`).
- D-039 : valeurs énumérées figées à celles d'Android 1.26 ; le test Rust
  `note36-core/tests/enumerations_android.rs` doit être vert côté PC.
- La suite Android complète (`:app:testDebugUnitTest`) doit être verte sur le commit livré, ainsi
  que `cargo test --workspace` côté Windows.

## 3. Version et Nouveautés

- `app/build.gradle.kts` : `versionCode` 27 → **28**, `versionName` "1.25" → **"1.26"**.
- `data/Changelog.kt` : l'entrée `code = 28`, `nom = "1.26"` existe avec `date = "à paraître"` ;
  y mettre la **date de publication** et compléter les lignes reportées par D-022 :
  - synchronisation avec 36Note pour Windows (FR-081, FR-083) : par câble USB par défaut, réseau
    seulement sur réglage, jeton obligatoire ;
  - avis de suppression et écriture atomique (FR-075, FR-102) ;
  - empreintes et flottants canoniques (FR-073) ;
  - **correction de sécurité** des coffres à l'import et à la synchro (FR-104 l'exige
    explicitement) ;
  - images de synchro décidées sur le contenu déchiffré, deux images illisibles = locale gardée
    (FR-107, D-037) ;
  - champs inconnus conservés (FR-089) ; images posées avec la mutation (FR-112).
- `ChangelogTest` échoue si la version construite n'a pas son entrée : le lancer.
- APK de **release signé** avec la clé habituelle (la même que les versions publiées) ; un APK
  non signé ou signé par une autre clé ne peut pas remplacer l'application installée.

## 4. Sauvegarde AVANT toute mise à jour sur un appareil qui a déjà 36Note

Un appareil d'essai peut porter de **vraies notes**. Règles absolues :

- **jamais** `adb shell pm clear`, **jamais** désinstaller, **jamais** effacer les données de
  l'application ;
- mise à jour **en place** uniquement, avec un APK de release signé par la **même** clé
  (`adb install -r` ou installation du fichier sur l'appareil) ; si l'installation est refusée
  pour une signature différente, **s'arrêter** : ne pas désinstaller pour contourner ;
- aucune mise à jour sans l'accord explicite de l'utilisateur, donné après la sauvegarde.

Sauvegarde, au choix (la première est préférée) :

1. **Par l'utilisateur, dans l'application** : export `.36note` de toute la base (dossiers
   protégés compris : ils restent chiffrés dans l'export), fichier copié hors de l'appareil
   (PC). Vérifier sur le PC que le fichier s'ouvre (import dans 36Note pour Windows vers un
   dossier de test, ou lecture du JSON) et noter le nombre de notes.
2. **Par le pont, s'il est déjà activé par l'utilisateur** (ne pas l'activer à sa place) :
   `adb forward tcp:8037 tcp:8037` (port par défaut du pont), puis lecture de l'état et des éléments avec le jeton
   d'appairage (`GET /api/sync/etat`, `POST /api/sync/lire` par paquets de 500 au plus,
   `GET /api/sync/image?id=…` pour les images) ; garder les réponses telles quelles (les notes
   protégées y sont chiffrées). Vérifier que le nombre lu égale `nombre` de l'état.

Après la mise à jour : ouvrir l'application, vérifier que le nombre de notes et quelques notes (dont
une protégée, après déverrouillage) sont intacts avant tout essai de synchronisation.

## 5. Essais sur l'appareil

Faire d'abord les essais sur un appareil **sans données réelles** si possible ; sinon après la
sauvegarde ci-dessus. Noter pour chaque essai le résultat, la version Windows et l'appareil
(modèle et version d'Android, pas d'identifiant personnel).

1. **Appairage** : pont activé, câble USB, `adb forward` (« Rediriger le port » côté Windows),
   code d'appairage ; jeton rangé par le Gestionnaire d'identification Windows ; mauvais code
   refusé (5 essais, plafond).
2. **Détection du câble (D-026)** : par câble, une requête arrive en boucle locale
   (`isLoopbackAddress`) et `/api/sync/*` répond ; par le Wi-Fi sans le réglage « réseau »,
   **403** avant même le contrôle du jeton ; avec le réglage, réponse normale avec jeton.
3. **Synchro PC → Android** : notes créées sur le PC (texte, liste, tableau, image), présentes et
   identiques sur l'appareil ; une seconde synchro ne fait plus rien.
4. **Synchro Android → PC** : notes créées et modifiées sur l'appareil, arrivées sur le PC, onglet
   ouvert sur le PC rechargé.
5. **Suppressions** dans les deux sens : corbeille des deux côtés ; au-delà du seuil (D-035),
   confirmation demandée sur le PC, rien appliqué en tâche de fond.
6. **Conflit** : même note modifiée des deux côtés ; carte de conflit ; « Fusionner », « Garder le
   PC », « Garder le téléphone », « Garder les deux » ; résultat identique des deux côtés.
7. **Note protégée** : copiée chiffrée dans les deux sens ; conflit comparé seulement après
   déverrouillage ; coffre fermé côté téléphone → refus sans rien écrire.
8. **Modification pendant la revue (D-037 (3))** : analyse faite, puis saisie dans une note du PC
   avant « Appliquer » → la saisie reste, la note ressort en conflit.
9. **Réinstallation simulée (D-037 (2))** : sans toucher à l'appareil réel, utiliser un second
   appareil ou un émulateur appairé sur la **même** source (autre identifiant d'appareil, base
   vide) → avertissement « Ce n'est plus le même téléphone », **aucune** suppression proposée,
   seules des copies ; la synchro suivante est normale.
10. **Gros envoi (D-037 (1))** : sur un appareil de test, une première synchro vers le téléphone
    avec une dizaine de notes portant des photos de plusieurs Mo (corps total > 32 Mio) → plusieurs
    requêtes, tout arrive, aucun 413 ; une photo plus grosse que le plafond seule est signalée
    « trop volumineux pour le pont », le reste passe.
11. **Images** : rotation d'une image sur le PC → remplacée sur l'appareil ; synchro sans
    changement → aucune image réécrite.
12. **Champs inconnus (FR-089)** : un élément portant un champ inconnu (vecteur des tests) survit à
    une modification sur l'appareil puis à une synchro.
13. **Mesures (FR-004, FR-073)** : vecteurs de `VecteursRustTest` vérifiés avec le fournisseur
    cryptographique de l'appareil (déchiffrement des coffres faits par Windows) ; calcul des
    empreintes de 2 000 éléments **< 500 ms** sur l'appareil (mesure notée) ; temps d'une synchro
    complète de 2 000 notes par câble (noté).

Résultats à reporter dans les fiches concernées (critères « reporté à la livraison (D-022) »),
puis la version peut être publiée (tag, release, page) selon la procédure habituelle du dépôt
Android.

- **Image PC → téléphone (FR-063, D-044)** : insérer sur le PC une image (PNG et JPEG avec orientation EXIF), une rotation et une largeur PC ; synchroniser ; vérifier l’affichage sur l’appareil (orientation, taille téléphone inchangée), puis l’inverse.
