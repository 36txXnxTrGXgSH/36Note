# API d'automatisation du pont web — version 1

Le pont web (`app/src/main/java/com/note36/app/web/`) sert la page du navigateur **et** une API
HTTP + JSON que d'autres programmes peuvent appeler : le connecteur IA de 36Note pour Windows
(`36note-mcp --cible telephone`), un script, une automatisation. Cette page la décrit telle que
le téléphone la sert. La note de reprise `docs/PONT-WEB.md` explique le pourquoi de chaque règle.

- Adresse : `http://<adresse IP du téléphone>:8037` (constante `PORT` de `WebBridge.kt`), affichée par
  36Note quand le pont est ouvert. Aucun HTTPS (voir « Sécurité »).
- Toutes les réponses sont en JSON UTF-8 (sauf les octets d'une image), avec
  `Cache-Control: no-store`. Une erreur rend `{"erreur": "<message en français>"}`.
- Les identifiants sont ceux du fichier `36note.json` (UUID). Les dates sont des millisecondes
  depuis 1970 (UTC).
- Les blocs sont ceux du modèle (`data/Models.kt`, classe `Block`), sérialisés comme dans
  `36note.json` : `{id, type, text, spans, image, table, …}` ; `type` vaut `TEXT`, `BULLET`,
  `NUMBERED`, `IMAGE`, `TABLE`… Un champ absent prend sa valeur par défaut.

## Version et compatibilité

`GET /api/etat` rend `api` : la version de cette API (**1**). Règle :

- **Toute modification incompatible** d'une adresse existante (adresse retirée ou renommée, champ
  obligatoire ajouté, champ retiré ou de sens changé, code de réponse changé pour un même cas)
  **incrémente `api`**, avec une entrée dans `Changelog.kt` et une section « Changements » ici.
- Un ajout compatible (adresse nouvelle, champ facultatif, champ de réponse en plus) ne la change
  pas. Un client doit donc ignorer les champs qu'il ne connaît pas.
- Un client vérifie `api` avant tout et refuse de travailler s'il ne connaît pas la valeur.

Les adresses de synchronisation `/api/sync/*` ont leur propre `api` (dans `/api/sync/etat`),
tenue de la même façon.

## Sécurité

Ces règles valent pour toutes les adresses, dans cet ordre. Les règles 1 et 2 sont appliquées
par `WebRouter` avant tout appel à `WebApi` ; les règles 3 et 4 par `WebApi.ecriture` pour
chaque écriture (`WebRouter.appairer` pour le type de l'appairage, `SyncApi` pour
`/api/sync/appliquer`) ; la règle 5 par chaque adresse de `WebApi`.

1. **`Host`** : une adresse IP (IPv4, IPv6 entre crochets) ou `localhost`, port facultatif. Un nom
   de domaine est refusé en **403** « Hôte refusé » (défense contre le *DNS rebinding*).
2. **Jeton** : chaque adresse `/api/…` (sauf `/api/appairer`) exige l'en-tête
   **`X-36-Jeton: <jeton>`**, sinon **401** « Jeton absent ou invalide ». Jamais de cookie : un
   cookie serait renvoyé par le navigateur sur une requête forgée par un autre site.
3. **`Content-Type: application/json`** pour toute écriture (`POST`) et pour l'appairage, sinon
   **415** (un formulaire HTML d'un autre site ne sait pas poser ce type).
4. **Réglage « Autoriser la modification depuis le PC »** (réglages du téléphone,
   `Settings.webEdit`) : désactivé, toute écriture rend **403** « Modification désactivée dans
   les réglages du téléphone ». `GET /api/etat` le dit (`modifiable`).
5. **Notes protégées** : le pont ne connaît aucun mot de passe et n'en transporte aucun. Un élément
   dont le coffre est **fermé sur le téléphone** rend **423** (lecture comme écriture) ; ouvert
   sur le téléphone, il se lit et s'écrit, et l'écriture est chiffrée par le téléphone. Ce qui
   est *dans* un coffre fermé n'apparaît pas dans `/api/arbre`. Poser, retirer ou changer un mot
   de passe, déplacer un élément protégé : jamais par le pont.
6. **Durée de vie du jeton** : il vit en mémoire du téléphone tant que le pont est ouvert. Il meurt
   quand le pont est coupé (bouton, notification), quand le téléphone révoque les navigateurs, et
   à l'extinction automatique du pont après **30 minutes sans requête**
   (`WebBridgeService.INACTIVITE_MAX_MS`). Chaque requête acceptée repousse cette extinction, sauf
   si elle porte l'en-tête **`X-36-Veille`** : à mettre sur un sondage automatique, pour qu'il ne
   garde pas le pont, et les coffres ouverts, sans fin.
7. **Appairage** : un code à 6 chiffres affiché sur le téléphone s'échange contre un jeton.
   Chaque essai attend **1 seconde** (`Pairing.DELAI_MS`) ; le code change après **5** échecs ;
   après **30** échecs depuis l'ouverture du pont (`ECHECS_ABSOLUS`), plus aucun appairage
   jusqu'à sa réouverture (403 « Trop de codes erronés… »).
8. **Taille des requêtes** : corps au plus 4 Mio (`HttpServer.CORPS_MAX`), 24 Mio pour
   `POST /api/image` avec un jeton valide, 32 Mio pour `/api/sync/appliquer` admis ; en-têtes 8 Kio
   par ligne, 100 lignes ; 20 s par requête, plus le temps de faire passer le corps à 50 Ko/s avec un
   jeton valide. Au-delà : **400** « Requête illisible ». Huit requêtes servies de
   front.
9. **La liaison n'est pas chiffrée** : sur un Wi-Fi partagé, une autre machine peut lire ce qui
   circule, jeton compris. Préférer le câble USB (partage de connexion, ou `adb forward`) ou le
   Bluetooth.

Le pont ne fait aucune requête sortante et n'ajoute aucune permission réseau : le manifeste ne
déclare que `INTERNET` (écoute du serveur), déjà présent avant cette API (vérifié pour la
version 1).

## Codes de réponse

| Code | Sens |
|---|---|
| 200 | Fait (ou rien à faire). |
| 400 | Requête mal formée : JSON illisible, champ invalide, élément du mauvais genre (dossier au lieu de note), corps trop gros. |
| 401 | Jeton absent ou invalide. |
| 403 | Hôte refusé ; modification désactivée sur le téléphone ; code d'appairage faux ou saturé ; déplacement d'un élément protégé. |
| 404 | Adresse, élément, bloc ou image introuvable. |
| 405 | Méthode refusée (`GET` sur une écriture…). |
| 409 | `POST /api/note` : la note a changé depuis `base` (relire avant d'écrire). |
| 413 | Bornes dépassées (voir « Bornes »). |
| 415 | `Content-Type` n'est pas `application/json`. |
| 423 | Élément protégé dont le coffre est fermé sur le téléphone. |
| 500 | Erreur interne (rotation d'une image illisible…). |
| 507 | Écriture faite dans la mémoire du téléphone mais **pas dans son fichier** (plus de place) : elle serait perdue si 36Note s'arrêtait. Le corps est celui d'une réponse 200, plus `erreur` ; `modifie` sert de `base` au nouvel essai. Refaire telle quelle la même demande `creer` ou `ajouter` dans les dix minutes n'ajoute rien une seconde fois : elle rend la première réponse, en 200 une fois le fichier écrit. **Sans** `ok` ni `id` dans le corps : rien n'a été fait. |

## Bornes

Reprises de `WebApi` (compagnon) ; dépassées, **413** :

| Borne | Valeur |
|---|---|
| `BLOCS_MAX` | 2 000 blocs par note |
| `TEXTE_MAX` | 200 000 caractères par bloc |
| `LIGNES_MAX` | 5 000 lignes par tableau |
| `COLONNES_MAX` | 100 colonnes par tableau |
| `CELLULE_MAX` | 10 000 caractères par cellule |
| `TOTAL_MAX` | 2 000 000 caractères par note (ou par collage) |
| `CELLULES_STYLE_MAX` | 20 000 cellules par mise en forme (et cellules portant des images, par tableau) |
| `IMAGES_PAR_CELLULE_MAX` | 50 images par cellule (1.27) ; images de la note, blocs et cellules ensemble : `BLOCS_MAX` |
| `TITRE_MAX` | 200 caractères (titre tronqué, caractères de contrôle retirés — pas d'erreur) |

## Appairage

### `POST /api/appairer`

Corps `{"code": "123456", "nom": "PC du bureau"}` (`nom` facultatif, indicatif, affiché dans la
liste des navigateurs du téléphone). Réponse `{"jeton": "<43 caractères base64url>"}` (32 octets aléatoires).
Erreurs : 405, 415, 400 (JSON illisible), 403 « Code incorrect » ou « Trop de codes erronés :
demandez un nouveau code sur le téléphone ». Pas de jeton requis.

## Lecture

### `GET /api/etat`

`{api: 1, nomAppareil, dossiers, notes, modifiable, verrouilles}` : version de l'API, nom du
téléphone (celui réglé dans Android, sinon fabricant et modèle ; indicatif), nombres de dossiers et
de notes, réglage « modification depuis le PC », nombre d'éléments verrouillés.

### `GET /api/arbre`

`{items: [{id, parent, type: "dossier"|"note", titre, couleur, epingle, position, modifie,
expire, protege, verrouille, dossiers, notes}]}` — **aucun contenu**. `parent` `null` à la racine ;
`modifie` : dernière activité ; `expire` : date d'expiration ou `null` ; `protege` : sous un
mot de passe ; `verrouille` : coffre fermé sur le téléphone ; `dossiers`/`notes` : nombres
d'enfants directs. Un élément *dans* un coffre fermé n'est pas listé (le coffre, lui, l'est,
cadenassé).

### `GET /api/rechercher?texte=<texte>&limite=<n>`

Cherche `texte` (encodé dans l'URL, 1 000 caractères au plus) dans les titres et le contenu des
notes, **sans tenir compte des majuscules ni des accents**. `limite` : 20 par défaut, de 1 à 100.
Réponse `{total, resultats: [{id, titre, parent, dansTitre, occurrences, extrait}]}` : `total`
compte toutes les notes trouvées, `resultats` les `limite` premières — titre correspondant
d'abord, puis le plus d'occurrences, puis la plus récente. `occurrences` : dans le contenu
(paragraphes, listes, légendes, cellules) ; `extrait` : **au plus 160 caractères** autour de la
première occurrence du contenu, sur une ligne, `…` aux coupures, `null` si seul le titre
correspond. Mêmes règles de visibilité que `/api/arbre` : rien de ce qui est dans un coffre
fermé n'est examiné, pas même le titre. Une note protégée, ou rangée sous un dossier protégé,
n'est cherchée que par son titre, **même ouverte sur le téléphone** : `occurrences` 0,
`extrait` `null`, son contenu ne quitte jamais le téléphone par cette route.
400 (texte vide), 413 (texte trop long), 405 (autre que `GET`).

### `GET /api/note?id=<id>`

`{id, titre, couleur, protege, modifiable, modifie, blocs: [Block]}`. `modifie` sert de `base`
pour l'écriture. 404 (introuvable), 400 (dossier), 423 (verrouillée).

### `GET /api/markdown?id=<id>`

`{markdown}` : la note, ou le dossier et tout son contenu, en Markdown (export de l'application).
404, 423.

### `GET /api/image?note=<id>&bloc=<id>[&image=<id>]`

Les octets de l'image du bloc, déchiffrés, avec leur type réel (`image/png`, `image/jpeg`…).
`image` (1.27) : une image d'une cellule du tableau `bloc` (son `ImageRef.id`, lu dans
`table.cellImages`). 404 (note, bloc, image ou fichier introuvable, ou bloc qui n'est pas une
image), 423.

## Écriture

Toutes en `POST` avec `Content-Type: application/json` et le réglage « modification depuis le
PC » actif ; un élément verrouillé rend 423.

### `POST /api/note`

Remplace le contenu d'une note : `{id, blocs: [Block], titre?, base?, portionsAJour?}`.
- `base` : la date `modifie` lue avec la note ; si celle de la note est différente, **409** et rien
  n'est écrit. `0` ou absent : pas de contrôle.
- `page` : un identifiant choisi par le client. Si la réponse se perd en route, renvoyer la même
  `base` et la même `page` n'est pas un conflit tant que rien d'autre n'a changé la note.
- `revision` : avec `page`, un nombre qui augmente à chaque modification. Une requête abandonnée qui
  arrive après une plus récente est refusée (**409**). Absent : pas de contrôle.
- `titre` : renomme en même temps.
- `portionsAJour` : `true` si le client a lui-même recalé les portions de mise en forme
  (`spans`) sur le texte modifié ; sinon le téléphone les recale (`TextStyles.remap`).
- Images de cellule (`table.cellImages`, 1.27) : **seules celles que la note tient déjà** (ou
  qu'un enregistrement précédent de la page lui a retirées pendant que le pont tourne : annulation)
  sont gardées, avec leur référence du téléphone (clé, dimensions, version) ; du client, seule
  `largeurPc` est reprise. Une image inconnue est ignorée sans erreur ; en ajouter une passe par
  `POST /api/image` avec `ligne` / `colonne`. Une cellule sans image n'a pas d'entrée.
Réponse `{ok: true, modifie}`. 404, 400 (dossier, blocs illisibles), 413 (bornes).

### `POST /api/creer`

`{type: "note"|"dossier", titre, parent?, couleur?, blocs?, copieDe?}` → `{id}`. `blocs` : contenu
initial d'une note (sinon un paragraphe vide), sans images de cellule, sauf celles de la note
`copieDe` (jamais d'un coffre vers l'extérieur), dont chaque image est recopiée dans un nouveau
fichier (**507** sans `id`, et rien de créé, si la place manque) ; refusé pour un dossier (400) ; bornes comme
`/api/note` (413). Dans un dossier protégé ouvert, la note naît chiffrée ; fermé, 423. 404
(parent), 400 (parent qui n'est pas un dossier, blocs illisibles).

### `POST /api/renommer`

`{id, titre}` → `{ok: true}`. 404, 423.

### `POST /api/couleur`

`{id, couleur}` (indice de la palette, borné) → `{ok: true}`. 404, 423.

### `POST /api/epingler`

`{id, valeur?}` → `{ok: true, epingle}`. `valeur` (booléen) fixe l'état : idempotent, rien n'est
écrit si l'élément est déjà dans cet état. Sans `valeur`, bascule (comportement d'origine).
`epingle` : l'état final. 400 (`valeur` non booléenne), 404, 423.

### `POST /api/deplacer`

`{id, parent}` (`parent` vide ou absent : racine) → `{ok: true}`. 404, 400 (cible qui n'est pas
un dossier, dossier dans lui-même ou dans l'un des siens), 403 (élément ou cible protégé : la clé
devrait changer, cela se fait sur le téléphone).

### `POST /api/supprimer`

> ⚠️ **Suppression définitive.** Le téléphone n'a pas de corbeille : l'élément et tout ce qu'il
> contient disparaissent sans retour (seul un avis de suppression reste pour la synchronisation).
> Un automate doit demander confirmation à l'utilisateur avant d'appeler cette adresse ; le
> connecteur IA de 36Note pour Windows ne l'expose pas (décision D-038).

`{id}` → `{ok: true}`. **Définitif** sur le téléphone (pas de corbeille) ; un avis de suppression
d'origine « pont » est laissé pour la synchronisation. 404, 423 (élément verrouillé, ou dossier
qui contient un élément verrouillé).

### `POST /api/ajouter`

Ajoute des blocs sans renvoyer toute la note (donc sans risque de 409) :
`{id, blocs: [Block], position?: "fin"|"debut"}` (`fin` par défaut) →
`{ok: true, ajoutes, modifie}`. Un identifiant de bloc déjà présent dans la note est remplacé par
un neuf. 400 (dossier, `blocs` vide ou illisible, `position` inconnue), 404, 413 (bornes de la
note entière), 423. Dans un coffre ouvert, le contenu reste chiffré.

### `POST /api/remplacer`

`{id, chercher, remplacer, tout?}` → `{ok: true, remplacements, modifie}`. Remplace `chercher`
(non vide, sans tenir compte des majuscules) par `remplacer` (peut être vide) dans les
paragraphes et listes — ni dans les tableaux, ni dans les légendes d'image —, toutes les occurrences (`tout`, vrai
par défaut) ou la première. Les mises en forme sont recalées sur le nouveau texte (même calcul
que la recherche de la vue Word, `PageWord.remplacerTout`). Rien n'est écrit (ni la date
changée) s'il n'y a rien à remplacer ou si le texte reste identique. 400 (`chercher` vide,
`remplacer` absent, dossier), 404, 413, 423.

### `POST /api/image`

Ajoute une image à la fin d'une note : `{id, donnees: "<base64>", legende?}` →
`{ok: true, bloc, modifie}`. Le téléphone vérifie la signature (PNG, JPEG, WEBP, GIF) et retire les
métadonnées. 400 (dossier, base64 illisible, image vide ou format non reconnu), 413 (note
pleine), 423.

Dans une cellule (1.27) : `{id, bloc, ligne, colonne, donnees}` (`bloc` = un tableau) →
`{ok: true, bloc, image, ligne, colonne, modifie}` ; l'image va **à la fin** des images de la
cellule, sous son texte. La cellule est vérifiée avant que le fichier soit posé : 404 (bloc
introuvable), 400 (bloc qui n'est pas un tableau, cellule hors du tableau), 413 (cellule ou
note pleine).

### `POST /api/style`

Met en forme une portion d'un bloc : `{id, bloc, debut, fin, couleur?, taille?, surligneur?,
retirerSurligneur?, taillePt?, basculer?, effacer?, paragraphe?}`.
- `couleur`, `surligneur` : indice de palette ; `taille` : cran de -2 à 3 ; `taillePt` : 0 à 96 ;
  `basculer` : `gras`, `italique`, `souligne`, `barre`, `indice`, `exposant`, et depuis la 1.27
  `code` (code en ligne), `mono` (machine à écrire), `majuscules` (à l'affichage seulement) ;
  `effacer` : retire la mise en forme (ces styles compris).
- `paragraphe` (1.27) : `chapeau` ou `code` (bloc de code) bascule le style de paragraphe des
  lignes visées par `debut`/`fin` (sans sélection : la ligne, ou tout le bloc s'il le porte déjà) ;
  `aucun` le retire. Un bloc de code devient un paragraphe et rejoint les blocs de code voisins.
  Pas sur un tableau (400).
- Sur un tableau : `cellules: [{ligne, colonne}]` et `entiere?` (cellules entières).
Réponse `{ok: true, change}` (+ `modifie` pour un tableau). 404 (bloc), 400 (image, cellule hors
du tableau), 413 (trop de cellules), 423.

### `POST /api/tableau`

`{id, bloc, operation, index?}` ; `operation` : `ajouterLigne`, `ajouterColonne`, `insererLigne`,
`insererColonne`, `supprimerLigne`, `supprimerColonne` → `{ok: true, lignes, colonnes, modifie}`.
400 (opération inconnue, index hors du tableau), 413, 423.

### `POST /api/coller`

Colle une grille dans un tableau à partir d'une cellule : `{id, bloc, ligne, colonne, cellules:
[[{texte, couleur?}]]}` → `{ok: true, lignes, colonnes, modifie}`. Le tableau s'agrandit au
besoin ; sa largeur est celle de sa plus longue ligne (un tableau irrégulier ne perd aucune
cellule, ses lignes plus courtes sont complétées de cellules vides). 400, 413, 423.

### `POST /api/image-taille`

`{id, bloc, largeurPc, image?}` (pixels CSS, 0 = automatique, bornée) →
`{ok: true, largeurPc, avant, modifie}`. `avant` : la date de la note juste avant ; si ce n'est pas
celle que le client connaît, la note a changé entre-temps et doit être relue.
`image` (1.27) : une image de cellule du tableau `bloc` ; 404 si le tableau ne la tient pas.

### `POST /api/image-pivoter`

`{id, bloc, sens?, image?}` (`-1` : quart de tour à gauche, sinon à droite) → `{ok: true, modifie}`.
`image` (1.27) : une image de cellule, comme pour `/api/image-taille`. 500 si l'image est illisible.

## Synchronisation : `/api/sync/*`

Réservées à 36Note pour Windows ; décrites dans `docs/PONT-WEB.md` (section « Synchronisation »).
En plus des règles ci-dessus, elles ne répondent qu'au téléphone lui-même (câble USB avec
`adb forward`), sauf réglage « Autoriser la synchronisation par le Wi-Fi ou le Bluetooth » —
sinon 403, avant le contrôle du jeton.

| Adresse | Rôle |
|---|---|
| `GET /api/sync/etat` | `{api, appareil, version, nombre, empreinteListe, elements, imagesAbsentes, suppressions}`, sans titre ni contenu |
| `POST /api/sync/lire {ids}` | éléments tels que stockés (une note protégée part chiffrée) |
| `GET /api/sync/image?id=` | fichier d'image tel quel (chiffré) |
| `POST /api/sync/appliquer` | écritures et suppressions conditionnées par empreinte, en une mutation |

## Exemples `curl`

Remplacer `192.168.1.50` par l'adresse affichée sur le téléphone, et `123456` par le code.

Appairer (le jeton rendu sert ensuite partout) :

```sh
curl -s -X POST http://192.168.1.50:8037/api/appairer \
  -H "Content-Type: application/json" \
  -d '{"code":"123456","nom":"Script"}'
# {"jeton":"q3Zt…"}
```

Lire l'état et l'arbre :

```sh
JETON=q3Zt…
curl -s http://192.168.1.50:8037/api/etat -H "X-36-Jeton: $JETON"
curl -s http://192.168.1.50:8037/api/arbre -H "X-36-Jeton: $JETON"
```

Créer une note puis l'écrire :

```sh
curl -s -X POST http://192.168.1.50:8037/api/creer \
  -H "X-36-Jeton: $JETON" -H "Content-Type: application/json" \
  -d '{"type":"note","titre":"Courses"}'
# {"id":"8b0e…"}
curl -s -X POST http://192.168.1.50:8037/api/note \
  -H "X-36-Jeton: $JETON" -H "Content-Type: application/json" \
  -d '{"id":"8b0e…","blocs":[{"type":"TEXT","text":"Pain"},{"type":"BULLET","text":"Lait"}]}'
# {"ok":true,"modifie":1766150000000}
```

Sous Windows (`cmd`), remplacer les apostrophes du corps par des guillemets échappés
(`-d "{\"code\":\"123456\"}"`), ou écrire le corps dans un fichier et passer `-d @corps.json`.
