# Vecteurs de test croisés

Données produites par le **vrai code** de 36Note, pour prouver que la version Windows lit et écrit
les mêmes octets (cahier des charges, section 2.1 : tests croisés obligatoires).

- `android/` : produits par **36Note Android 1.25** (versionCode 27), fiche FR-002. Vérifiés par
  la crate `note36-core` (FR-003).
- `rust/` : produits par la crate `note36-core` (FR-003), relus par ses propres tests et vérifiés
  par Android (FR-004). Voir « Vecteurs produits par Rust » en fin de fichier.

Toutes les notes, tous les mots de passe et toutes les images sont **inventés**.

## Régénérer les vecteurs Android

Depuis le dossier du projet Android (le test est ignoré tant que la variable n'est pas définie) :

```
NOTE36_VECTEURS=build/vecteurs-36note ./gradlew :app:testDebugUnitTest --tests "*VecteursCroisesTest*" --rerun
```

- Test : `app/src/test/java/com/note36/app/data/VecteursCroisesTest.kt` (Robolectric, SDK 33).
- Un chemin relatif part du dossier `app/` : les fichiers sortent dans `app/build/vecteurs-36note/`,
  à recopier ici dans `android/`.
- `--rerun` est nécessaire : Gradle ne tient pas compte de la variable d'environnement pour juger
  le test « à jour ».
- Les IV, les sels de `Crypto.createLock`, les clés et identifiants d'images sont tirés au hasard
  par le code de l'application : deux générations diffèrent, chacune est valable. Les sels de
  `chiffrement.json` sont fixes (graines), les charges non.

## Conventions communes

- Tous les fichiers sont en UTF-8, JSON mis en page. Chacun commence par une entête :
  `format` (1), `producteur`, `versionAndroid`, `versionCode`, `description`, `fournisseursJvm`
  (fournisseurs Java employés sous Robolectric : PBKDF2 = `SunJCE`, AES-GCM = `Conscrypt`).
- Octets : **base64 standard avec remplissage, sans retour à la ligne** (`Base64.NO_WRAP`).
- Charge chiffrée : `base64(iv[12] ‖ texte_chiffré ‖ étiquette[16])`, AES-256-GCM, sans données
  associées.
- Clé : PBKDF2-HMAC-SHA256 du mot de passe **en UTF-8, sans normalisation Unicode**, 32 octets.
- Les champs `…Texte` contiennent la sérialisation **exacte** produite par Android (objet `json`
  de `NotesRepository` : `encodeDefaults = true`, compact ; ou `Exporter` : mis en page). Les
  champs objets voisins sont la même chose déjà analysée, pour la commodité.

## `android/chiffrement.json`

`Crypto.deriveKey` puis `Crypto.encrypt`. `graineClairAleatoire` : graine (`java.util.Random`) du
clair pseudo-aléatoire de 100 Kio (inutile à Rust : le clair est fourni).

`cas[]` (12) : `nom`, `motDePasse` (texte), `sel` (b64, 16 octets), `iterations` (120 000 ou
210 000), `cleDerivee` (b64, 32 octets), `clair` (b64), `clairTexte` (le clair en texte, absent si
ce ne sont pas des octets textuels), `charge`.

Couverture : mots de passe ASCII, accentué (`Éléphant à l'été`), décomposé NFD (`Éléphant`,
autre clé que la forme NFC), émoji hors BMP (`😀🔐 clé`), 200 caractères, espaces et tabulation ;
clairs vide, un octet nul, ASCII, accentué, émojis (dont séquences ZWJ et drapeau), 100 Kio
pseudo-aléatoires.

À vérifier : `pbkdf2(motDePasse, sel, iterations) == cleDerivee` et
`dechiffrer(cleDerivee, charge) == clair`.

## `android/verrou.json`

`jetonControle` : `36note-unlock-check-v1`. `verrous[]` (4) : `nom`, `motDePasse`,
`mauvaisMotDePasse`, `cleDerivee`, `lock` (un `LockInfo`), `lockTexte`.

- Les trois premiers viennent de `Crypto.createLock` (sel aléatoire, `iterations` = 210 000).
- `verrou-ancien-sans-iterations` : verrou d'avant l'enregistrement des itérations ; le champ
  `iterations` est **absent** et doit valoir 120 000 (`LockInfo` d'Android, valeur par défaut).

À vérifier : le bon mot de passe déchiffre `lock.check` en `jetonControle` ; le mauvais échoue
(étiquette GCM invalide) ; le verrou se relit et se réécrit sans perte.

## `android/note-protegee.json`

`motDePasse`, `cleDerivee`, `item` / `itemTexte` (un `Item` porteur de son propre verrou :
`lock` présent, `lockOwnerId` = son `id`, `blocks` vide, `encrypted` =
`NoteAccess.encodeBlocks(clé, blocs)`), `blocsEnClair` / `blocsEnClairTexte`.

À vérifier : `dechiffrer(clé du verrou, item.encrypted)` donne **exactement** la chaîne
`blocsEnClairTexte` (JSON compact de la liste de blocs, valeurs par défaut comprises).

## `android/image.json`

`png` (b64 d'un PNG 2 × 2 RVB fabriqué à la main), `imageRef` / `imageRefTexte` (l'`ImageRef`
rendu par `ImageStore.enregistrerOctets` : `id` UUID, `key` = b64 de 32 octets, `mime`
`image/png`, `width`/`height` 2), `nomFichier` (`<id>.img`), `contenuFichierImg` (contenu texte
exact du fichier `images/<id>.img`).

À vérifier : `dechiffrer(b64decode(imageRef.key), contenuFichierImg) == png` (l'image est gardée
telle quelle, octet pour octet).

## `android/document.json`

- `note36Texte` : texte **exact** d'un fichier `.36note`, produit par
  `Exporter.toNote36(items, Exporter.imagesPour(…))` (`Note36Document` mis en page par
  kotlinx.serialization, indentation de 4 espaces).
- `note36` : le même, analysé.
- `motsDePasse` : `{ id du dossier protégé : mot de passe }`.
- `blocsEnClair` : `{ id de la note chiffrée : liste de blocs attendue }`.

Contenu : dossier racine « Carnet de bord » ; sous-dossier « Recettes » avec une note riche
(TEXT, BULLET, NUMBERED, TABLE avec `cellSpans` et `headerRow` vrai/faux, IMAGE avec et sans
légende) ; portions avec tous les attributs (`bold`, `italic`, `underline`, `strike`,
`colorIndex`, `highlight`, `sizeStep`, `position` 1 et -1, `taillePt`), bornes en **indices
UTF-16** derrière des émojis ; `alignement` CENTRE, DROITE, JUSTIFIE ; note épinglée ; note
temporaire (`expiresAt`) ; note sans titre ; note à la racine (`parentId` null) ; dossier protégé
« Zèbre (coffre) » (`lock` avec `biometric` **factice** et `autoRelock` vrai) contenant une note
chiffrée par sa clé (`lockOwnerId` = le dossier) qui porte une image ; carte `images` (2 fichiers
`.img`, chiffrés).

À vérifier : relecture puis réécriture sans perte (`biometric` conservé tel quel), déchiffrement
de la note du coffre avec le mot de passe du dossier, déchiffrement des deux images avec la clé
de leur bloc.

## `android/markdown.json`

`fuseau` (`Europe/Paris`), `formatDate` (`dd/MM/yyyy HH:mm`, `SimpleDateFormat` en
`Locale.FRANCE`), `localeDate`, `dateReference` (`Item.updatedAt` ; les vecteurs contiennent des
dates d'été et d'hiver).

- `notes[]` : `{ id, markdown }` = `Exporter.noteToMarkdown(note, blocs)` pour chaque note de
  `document.json` (la note du coffre avec ses blocs déchiffrés).
- `dossiers[]` : `{ id, markdownVerrouille, markdownDeverrouille }` =
  `Exporter.folderToMarkdown(dossier, items, blocksOf)` pour la racine, « Recettes » et le coffre,
  le coffre fermé (la note chiffrée donne `_Note protégée (non exportée)_`) puis ouvert.

Pièges couverts : tri des enfants (dossiers d'abord, puis `title.lowercase()` comparé en unités
UTF-16 : un titre vide passe en premier, « Été » après « abricot »), titre vide affiché « Sans
titre » / « Note sans titre », `|` échappé et cellule vide (`" "`) dans les tableaux, légende
d'image vide (`Image`), préfixe `📁 ` des dossiers.

## Vecteurs produits par Rust (`rust/`)

Régénérer depuis la racine du dépôt (debug suffit) :

```
cargo run -p note36-core --example vecteurs
```

Mêmes fichiers et mêmes champs que `android/`, avec une entête `producteur` = `36Note Windows`,
`versionWindows`, `bibliotheques` (au lieu de `versionAndroid`, `versionCode`,
`fournisseursJvm`). Les tests de `note36-core` les vérifient comme ceux d'Android ; Android les
vérifie dans FR-004.

- `chiffrement.json` : les **mêmes** mots de passe, sels, itérations et clairs que les cas
  Android, rechiffrés par Rust (IV neufs) : `cleDerivee` est identique des deux côtés.
- `verrou.json` : trois verrous de `chiffrement::creer_verrou` (210 000 itérations) et un verrou
  ancien (120 000 itérations, champ `iterations` absent de `lockTexte`).
- `note-protegee.json` : note porteuse de son verrou, blocs inventés (portions derrière un émoji,
  listes, tableau avec `cellSpans`, image) ; `blocsEnClairTexte` = JSON compact écrit par Rust,
  tous champs écrits.
- `image.json` : le PNG 2 × 2 d'Android, chiffré avec une clé neuve.
- `document.json` : le `.36note` d'Android relu puis réécrit par Rust (indentation de 4 espaces),
  avec un champ inconnu `champFuturPc` ajouté au document, au premier élément, au premier bloc et
  au verrou du coffre (`champsInconnusAjoutes` les énumère). Lu avec `ignoreUnknownKeys`, ses
  `items` doivent être égaux à ceux du document Android ; `motsDePasse` et `blocsEnClair` sont
  ceux d'Android.
- `export.json` (FR-016) : un **vrai export** `echange::exporter` — les éléments de
  `document.json` d'Android, leurs images posées dans un dossier de données puis relues sur le
  disque (chiffrées). Mêmes champs que `document.json` (`note36Texte`, `note36`, `motsDePasse`,
  `blocsEnClair`). Seule différence de texte possible avec Android : les clés de `cellSpans` et
  `images` écrites triées (D-017). Régénérer seul : `cargo run -p note36-core --example vecteurs
  -- export.json`.

- `coffre.json` (FR-065) : des coffres faits par les **opérations de protection** de Rust sur
  un vrai magasin temporaire, puis `echange::exporter` : dossier protégé par
  `Operations::proteger` (210 000 itérations) avec un sous-dossier, une note entrée après coup
  par `deplacer` (chiffrée avec la clé du coffre), une note porteuse de son propre verrou rangée
  dedans (verrou gardé), mot de passe du dossier changé par `changer_mot_de_passe` (tout
  rechiffré) ; une note en clair à côté. Mêmes champs que `document.json` : Android le vérifie
  dans `VecteursRustTest` (ouvre chaque coffre de `motsDePasse`, compare `blocsEnClair`).
  Régénérer seul : `cargo run -p note36-core --example vecteurs -- coffre.json`.

## `rust/empreintes.json` (FR-072, vérifié par Android en FR-073)

Régénérer : `cargo run -p note36-core --example empreintes` (sortie déterministe). Règle
complète : `docs/ARCHITECTURE.md`, section « Empreinte canonique ».

`cas[]` (32) : `nom`, `description`, `entreeTexte` (l'élément **tel que reçu**, texte JSON : champs
parfois absents ou dans le désordre), `entreeComplete` (l'entrée porte tous les champs à tous les
niveaux), `champsInconnus` (champs ou valeurs d'énumération que l'`Item` d'Android ne garde pas),
`memeEmpreinteQue` (facultatif : nom d'un cas précédent de même empreinte), `formeCanonique`,
`empreinte` (SHA-256 hexadécimal minuscule de `formeCanonique`).

À vérifier :
- `champsInconnus` faux : `entreeTexte` relu en `Item` puis canonisé donne exactement
  `formeCanonique` et `empreinte` ;
- `champsInconnus` vrai (entrées toujours complètes) : l'arbre JSON de `entreeTexte`, privé de
  `openedAt` et canonisé tel quel, donne `formeCanonique` ;
- dans tous les cas, `sha256(formeCanonique) == empreinte`.

Couverture : valeurs par défaut, `openedAt` sans effet, ordre des champs sans effet, accents,
espaces insécables, émojis (ZWJ, drapeau), `"` et `\`, contrôles (U+0000, U+0001, U+000B,
U+001B, U+001F) et U+007F / U+2028 / U+FEFF tels quels, flottants `f32` 0, 0.15, 0.35, 0.5, 1,
1.5, `1.0`, `0.350`, `1.0E-5`, `-0.0`, flottants « quelconques » à écriture la plus courte non
unique (D-023 : fractions d'écran, 0x3F0973B4, 9 chiffres, égalités au pair 0.345703125 et
0.126953125, entrée écrite exprès autrement que la forme canonique), rotation d'image
(`version`), nulls explicites, note
épinglée et temporaire, tous les attributs de portion, alignements, listes, tableaux à
`cellSpans` (clés « 0,1 », et au vrai format d'Android « 0:1 »), dossier protégé, verrou ancien
(120 000), note chiffrée, champs inconnus (nombres `f64` dont quatre à 17 chiffres non uniques
ou à égalité au pair, entiers au-delà de 2^53, tri des clés
U+FF61 avant U+1F600), types inconnus.

## Vecteurs communs (`communs/`)

Écrits à la main : ce ne sont pas des sorties d'un des deux programmes mais des **résultats
attendus**, que 36Note Windows et 36Note Android doivent rendre tous les deux.

### `communs/portions-inconnus.json` (FR-115, D-040)

Champs inconnus des portions (`StyleSpan`) et des blocs coupés. `cas[]` : `nom`, `description`
(facultative), `operation` et ses données :

- `remap` : `portions`, `ancien`, `nouveau` (frappe) ; `normalize` : `portions` ;
- `basculer` : `portions`, `debut`, `fin`, `attribut` (clé : `gras`…) ;
- `apply` : `portions`, `debut`, `fin`, `changement` (`couleur`, `cran`, `surligneur`,
  `taillePt`, chacun facultatif) ; `clear` : `portions`, `debut`, `fin` ;
- `setCell` : `table` (un `TableData`), `ligne`, `colonne`, `valeur` ; `attendu` = portions de
  la cellule après la frappe ;
- `couper` : `bloc`, `ligne` ; `avant` et `apres` (blocs ou `null`) ; `apresIdNeuf` vrai : la
  seconde moitié a un nouvel identifiant (comparée sans lui).

Les autres opérations comparent leur résultat à `attendu` (liste de portions). Les champs
inconnus se comparent comme des objets JSON : l'ordre des clés ne compte pas.

- Rust : `crates/note36-core/tests/portions_inconnus.rs` (`styles::recaler`, `normaliser`,
  `basculer`, `appliquer`, `effacer`, `TableData::definir_cellule`, `lignes::couper`).
- Android : `PortionsInconnusVecteurTest`, sur une copie dans
  `app/src/test/resources/vecteurs-communs/` (`TextStyles`, `TableData.setCell`,
  `PageWord.couper`).
