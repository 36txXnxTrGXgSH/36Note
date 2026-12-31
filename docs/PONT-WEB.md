# Pont web de 36Note — note de reprise

Consulter et modifier ses notes depuis le navigateur d'un PC, sur le réseau local ou par une
liaison directe (câble USB, Bluetooth). Introduit en **1.1**.

Le serveur tourne **sur le téléphone** ; le PC n'installe rien. C'est la seule disposition qui
n'implique pas une seconde copie des notes ailleurs.

---

## Ce que ce fichier vous évite de redécouvrir

Le pont est repris de celui de **36Messages**, corrigé sur six versions. Les défenses et les
réglages décrits ici ne sont pas des précautions théoriques : chacun répare une panne observée.
Le document d'origine — `36Messages/docs/NOTE-PROJET.md`, section « Pont web local » — reste la
référence pour l'historique complet. Ce qui suit est ce qu'il faut savoir pour toucher au code de
36Note sans refaire les mêmes erreurs.

---

## Architecture

```
app/src/main/java/com/note36/app/web/
├── HttpServer.kt         HTTP/1.1 écrit à la main sur ServerSocket, sans dépendance
├── Pairing.kt            code à 6 chiffres → jeton de 32 octets (repris tel quel de 36Messages)
├── WebRouter.kt          autorisation : le SEUL chemin vers les notes
├── WebApi.kt             points d'entrée, et la frontière sur les notes protégées
├── WebBridge.kt          état publié, énumération des adresses, journal des requêtes
├── WebBridgeService.kt   service au premier plan, veille, extinction automatique
└── Diagnostic.kt         page de dépannage sans une ligne de JavaScript

app/src/main/assets/web/  index.html · app.css · app.js — la page servie au navigateur
app/src/main/java/com/note36/app/data/NoteAccess.kt   clés et contenu déchiffré, à l'échelle de l'application
```

**Port 8037**, et pas 8036 : 36Messages occupe déjà 8036. Deux serveurs sur la même prise, et le
second échoue au démarrage — panne d'autant plus pénible qu'elle ne frappe que qui utilise les
deux applications.

---

## Le refactor qui a rendu tout cela possible : `NoteAccess`

Avant la 1.1, les clés de déchiffrement et le cache en clair vivaient dans `NotesViewModel`,
c'est-à-dire dans l'activité. Le pont, lui, sert des requêtes depuis un service, y compris quand
l'activité n'existe plus. Deux magasins de clés auraient signifié **deux caches en clair
désaccordés**, et une note enregistrée d'un côté écrasée par l'autre.

`NoteAccess` (porté par `Note36App`) détient donc désormais :

- les clés ouvertes et le contenu déchiffré (jamais écrits sur le disque) ;
- l'ensemble des ids déverrouillés, exposé en `StateFlow` ;
- le **chiffrement en attente** et son écriture (`stageBlocks` / `flushPendingEncrypt`).

Le `NotesViewModel` ne garde que la **minuterie** du chiffrement différé, parce qu'elle seule
dépend de la durée de vie de l'écran : l'éditeur du téléphone regroupe les frappes, le pont web
écrit tout de suite (une requête d'enregistrement est déjà un geste délibéré).

`unlockedIds` reste un état Compose dans le ViewModel, mais ce n'est qu'un reflet, **recopié de
façon synchrone** après chaque changement. Observer le flux ferait arriver la valeur un tour de
boucle trop tard, et un test lisant juste après un déverrouillage verrait l'ancien état.

`NotesRepository.update` est désormais **synchronisé** : lire, transformer, réécrire n'est pas
atomique, et depuis que deux fils écrivent, deux mutations simultanées partiraient du même état.

---

## Les notes protégées : la règle, et pourquoi

**Le navigateur ne voit en clair que ce qui est déjà déverrouillé sur le téléphone.**

- Aucun point d'entrée n'accepte de mot de passe, n'en pose ni n'en retire. La liaison n'est pas
  chiffrée : un mot de passe qui y circulerait serait lisible par toute machine du réseau, et le
  pont deviendrait un second guichet où deviner celui d'un coffre.
- Un élément verrouillé renvoie **423** — en lecture comme en écriture, au renommage comme à
  l'épinglage. Un code à six chiffres deviné ne doit rien pouvoir faire du tout sur un coffre
  fermé : la règle uniforme est plus simple à tenir, et à vérifier, qu'une liste d'exceptions
  bénignes.
- **Ce qui vit à l'intérieur d'un coffre fermé n'est pas listé du tout.** Le coffre lui-même
  apparaît, cadenassé, comme sur le téléphone ; son contenu, non. Un titre est déjà une
  information — « Codes de la banque » se passe de son contenu. Le pont ne doit jamais en dire
  plus que l'application.
- Un dossier **en clair** qui abrite un coffre fermé ne peut pas non plus être supprimé depuis le
  PC : il emporterait le coffre avec lui.
- Reverrouiller sur le téléphone la retire du navigateur au sondage suivant (cinq secondes ; jusqu'à
  une minute dans un onglet caché, où le navigateur espace les minuteries) : l'éditeur, le titre,
  l'historique d'annulation et les images sont vidés, pas seulement masqués. Une saisie pas encore
  enregistrée reste en mémoire dans l'onglet, sans être affichée, et part quand la note est rouverte
  sur le téléphone. Pont injoignable pendant trois sondages : même traitement pour ce qui est protégé.
- Supprimer ou déplacer un élément protégé depuis le PC est refusé. Le déplacement, en
  particulier, exige de re-chiffrer tout un sous-arbre avec une autre clé
  (`NotesViewModel.moveItem`) : refaire ce parcours en double serait la meilleure façon de le
  faire diverger — et une divergence, sur du chiffrement, s'appelle une note illisible.

### ⚠️ La contrepartie, dans `MainActivity.onStop`

`onStop` reverrouillait tout quand on quittait l'application. Consulter depuis un PC suppose
justement de poser le téléphone : la règle telle quelle retirait du navigateur, en une seconde,
toute note protégée qu'on venait d'ouvrir — la fonction était inutilisable pour exactement le
contenu qui justifie qu'on la sécurise.

**Tant que le pont est actif, `onStop` ne reverrouille plus.** La session dure alors le temps du
pont, pas celui de l'écran. Le prix est payé de trois façons :

1. une notification permanente affiche le pont tant qu'il tourne ;
2. le couper (à la main, par la notification, ou par l'extinction automatique au bout de trente
   minutes sans usage) reverrouille tout — `WebBridgeService.refermerLesCoffres` ;
3. l'écran des réglages le dit en toutes lettres.

**« Sans usage »** : la page sonde toutes les cinq secondes, même oubliée dans un onglet. Cachée, ou
sans un geste depuis une minute, elle l'annonce (`X-36-Veille`) et sa requête ne repousse pas
l'extinction. L'instant du dernier usage est gardé hors de la liste des navigateurs : la vider
(« Déconnecter tous les navigateurs ») ne doit pas couper le pont.

⚠️ Android 15 n'accorde que six heures par jour à un service `dataSync`, puis appelle `onTimeout` et
tue l'application s'il ne s'arrête pas dans les secondes qui suivent. Le service s'arrête donc, et la
raison reste affichée dans les réglages ; même chose si Android refuse de le démarrer.

Le réglage « Reverrouiller dès que je quitte la note ou le dossier » continue, lui, de
s'appliquer normalement à la navigation dans l'application.

---

## Les défenses, et ce que chacune protège

| Défense | Ce qu'elle empêche |
|---|---|
| Code à 6 chiffres → jeton de 32 octets | Un voisin qui connaît l'adresse |
| **1 s d'attente par tentative** | L'énumération : de milliers d'essais/seconde à un seul |
| **Plafond de 30 échecs** | L'énumération patiente sur trente minutes |
| Comparaisons à temps constant (`MessageDigest.isEqual`) | Deviner le code à la chronométrie |
| Jetons en mémoire seulement, morts avec le pont | Un PC laissé chez quelqu'un d'autre |
| Jeton dans un **en-tête**, jamais un cookie | La falsification de requête (CSRF) depuis un onglet voisin |
| `Host` doit être une **adresse IP** | Le « DNS rebinding » : un site tiers devenu de même origine |
| **`application/json` exigé** sur tout POST | Un formulaire hébergé ailleurs — il ne sait poser que trois types, jamais celui-là |
| CSP `default-src 'none'; connect-src 'self'`, `no-store`, `nosniff` | L'exfiltration en cas d'injection, et les notes laissées dans le cache du PC |
| Bornes de requête (100 lignes d'en-tête, budget 20 s, corps 4 Mo, file de 16) | Le déni de service avant authentification |
| Gros corps (image 24 Mo, synchronisation 32 Mo) **avec un jeton seulement**, et le temps de passer à 50 Ko/s | La mémoire du téléphone remplie par une machine sans code |
| `catch (Throwable)` autour de chaque requête | Un JSON imbriqué cent mille fois, dont le débordement de pile fermerait 36Note |
| Bornes de contenu (2 000 blocs, 2 Mo de texte, 5 000 lignes de tableau) | Une requête bricolée qui remplirait le téléphone |
| Filtrage de `\r\n` dans les en-têtes écrits | L'injection d'en-tête via un titre de note |
| Réglage « lecture seule » | Un code deviné qui pourrait tout effacer |
| Conflit **409** si `updatedAt` n'est plus celui de l'ouverture (plus récent **ou** plus ancien) | Écraser en silence une modification faite ailleurs |
| **507** tant que le fichier de notes n'est pas écrit | « Enregistré » affiché pour une note que seul la mémoire du téléphone connaît |

### Ce qui n'est **pas** protégé, et qu'il faut dire

**La liaison n'est pas chiffrée.** Choix assumé, identique à celui de 36Messages : un HTTPS
auto-signé impose un avertissement de sécurité à chaque navigateur, et un Chrome géré par une
entreprise peut interdire purement et simplement de passer outre — ce qui tuerait l'accès depuis
un PC d'entreprise, précisément le cas visé. Sur un Wi-Fi partagé, une autre machine peut lire ce
qui circule ; en câble USB ou en Bluetooth, la liaison est point à point et personne d'autre ne
s'y trouve.

Corollaire pratique : `navigator.clipboard` et `crypto.randomUUID` **n'existent pas** dans la page
(ils exigent un contexte sécurisé). D'où le repli par `execCommand` pour la copie, et un
identifiant de bloc tiré de `Math.random` — ce n'est qu'une étiquette, jamais un secret.

### Il n'y a **aucun** contrôle d'`Origin`, et c'est délibéré

Dans 36Messages, ce contrôle a coûté trois versions et deux jours. Écrit d'abord comme un refus
pur (« toute requête portant `Origin` est suspecte ») alors que la spécification Fetch impose cet
en-tête sur **toute** requête non-GET, même de même origine : plus personne ne pouvait s'appairer.
Puis réécrit en comparaison `Origin` == `Host` : correct en théorie, vérifié dans un vrai
Chromium… et refusant malgré tout un utilisateur réel. Un formulaire soumis par un navigateur
envoie d'ailleurs `Origin: null`.

**Une défense redondante qui peut refuser un usage légitime coûte plus qu'elle ne rapporte.** Le
type de contenu, lui, ne dépend que de nous.

---

## Atteindre le téléphone sans être sur le même Wi-Fi

`WebBridge.adressesLocales()` parcourt **toutes les interfaces réseau**, et non le réseau
« actif ». C'est la seule différence de fond avec 36Messages, et elle est essentielle : le partage
de connexion crée une interface (`rndis0`, `bnep0`) qui n'est **pas** le réseau actif — celui-ci
reste le Wi-Fi ou les données mobiles. L'adresse du partage n'apparaissait donc nulle part, et le
pont semblait injoignable alors qu'il écoutait déjà dessus.

Le serveur n'a jamais eu besoin de changer : un `ServerSocket` lié sans adresse écoute sur toutes
les interfaces. Il ne manquait que de savoir quoi taper dans le navigateur.

Les liaisons point à point sont proposées **en premier** (`WebBridge.rang`) parce qu'elles ne
traversent aucun réseau partagé :

1. **Câble USB** — Paramètres Android → Partage de connexion → Via USB. Le plus rapide, le plus sûr.
2. **Bluetooth** — appairer les deux appareils, Partage de connexion → Via Bluetooth, puis
   rejoindre le réseau personnel du téléphone depuis le PC.

Un navigateur ne sait pas parler Bluetooth : il lui faut une adresse IP, et c'est exactement ce
que fournit le réseau personnel Bluetooth (PAN). Aucun code spécifique n'est nécessaire —
seulement l'énumération ci-dessus et son étiquetage.

---

## Ce que la page sait faire depuis la 1.4

- **Liens cliquables.** Le motif de détection est celui de `LinkText.kt`, recopié dans `app.js`.
  ⚠️ Duplication assumée : demander au serveur de repérer les liens imposerait un aller-retour à
  chaque frappe pour un travail qui tient en une expression régulière. Si l'un des deux côtés
  change, l'autre doit suivre — un commentaire le rappelle de part et d'autre.
- **Couleurs et tailles**, par `POST /api/style`. Le navigateur envoie seulement quel bloc,
  quelle sélection, quelle couleur : **le calcul des portions reste en Kotlin**
  (`TextStyles.cible`, `apply`, `clear`), partagé avec l'éditeur du téléphone et le widget. Le
  refaire en JavaScript aurait donné deux implémentations d'une même algèbre, qui divergent au
  premier cas limite — et un désaccord sur les bornes d'une portion se voit tout de suite : la
  couleur tombe sur les mauvais caractères.
- **Images** : `GET /api/image?note=…&bloc=…` pour les lire, `POST /api/image` pour en ajouter,
  `POST /api/image-taille` pour la largeur d'affichage.

### ⚠️ L'envoi passe par du base64 dans du JSON, pas par du multipart
Analyser un corps `multipart/form-data` demanderait un découpeur de frontières dans un serveur
écrit à la main — du code d'analyse nourri directement par le réseau, exactement la surface
qu'on évite en n'embarquant pas de bibliothèque HTTP. Le base64 emprunte le chemin JSON déjà en
place, celui qui exige `application/json` et referme la porte aux formulaires d'un site tiers.

La page réduit l'image **avant** de l'envoyer (canevas, 2048 px, JPEG) : sans cela une photo de
douze mégapixels dépasserait le plafond de corps de requête, et l'envoi échouerait sans que rien
ne l'explique. Les octets reçus repassent malgré tout par `ImageStore`, qui vérifie leur
signature puis les redécode et les réencode — ce qui arrive du réseau n'est pas une image tant
qu'on ne l'a pas décodée.

### ⚠️ Redimensionner modifie la note : il faut le dire à la page
`/api/image-taille` renvoie la nouvelle date de modification, et la page met à jour sa
référence. Sans cela, le contrôle de concurrence de `/api/note` refuse l'enregistrement suivant
en **409** — « cette note a été modifiée sur le téléphone » — alors que c'est la page elle-même
qui venait de la modifier. Le test navigateur a attrapé exactement cela.

⚠️ La réponse porte aussi `avant`, la version que l'opération a trouvée. La page n'adopte la nouvelle
date que si elle connaissait celle-là : sinon elle croirait avoir vu ce qui a été écrit sur le
téléphone entre-temps, et l'effacerait à l'enregistrement suivant.

### ⚠️ Le suivi d'un glissement se fait sur `window`, pas sur la poignée
`setPointerCapture` promet de continuer à livrer les mouvements une fois le doigt sorti de
l'élément. Elle échoue silencieusement dans plusieurs situations, et le geste s'arrête alors au
premier centimètre : la largeur ne bouge pas, et rien ne le signale. Écouter `pointermove` sur
`window` le temps du geste fonctionne partout.

### ⚠️ Une image ne se charge pas par `<img src>`
Un `src` est une requête que le navigateur émet lui-même, **sans nos en-têtes** — donc sans le
jeton, donc refusée par 401. La page récupère les octets par `fetch` (jeton dans l'en-tête) puis
les affiche depuis un objet local, d'où `img-src 'self' blob:` dans la politique de sécurité.
Mettre le jeton dans l'URL aurait été plus simple et l'aurait fait figurer dans les journaux et
l'historique.

### Le rendu et la saisie sont deux états
Un `textarea` n'affiche ni couleur, ni taille, ni lien cliquable. Un bloc s'affiche donc rendu
par défaut, et bascule en champ de saisie au clic. Trois pièges déjà rencontrés :

- un clic sur une **ancre** ne doit pas basculer en édition, sinon le lien ne s'ouvre jamais ;
- la barre de mise en forme neutralise `mousedown`, sinon cliquer dessus fait perdre le focus au
  champ, ce qui déclenche son `blur`, l'enregistrement et le retour en lecture — la sélection a
  disparu avant que le clic ne soit traité, et le bouton paraît sans effet ;
- le retour en lecture arrive **après** une promesse d'enregistrement : la note a pu être
  refermée entre-temps (on quitte un champ en cliquant sur un dossier), d'où une garde sur
  `note` nul. Le test navigateur a attrapé exactement cela, en console.

### ⚠️ Rien de ce qui est tapé ne se perd sans un choix
Règles de `app.js`, éprouvées une à une par `SaisieNavigateurTest` :

- Une seule écriture à la fois (`seul`). Des lettres tapées pendant l'envoi restent « Modifié… » et
  partent ensuite (`revision`).
- « Non enregistré » reste affiché, en rouge, tant que le téléphone n'a pas la saisie. Sans réponse,
  ou téléphone plein (507), la page réessaie toutes les cinq secondes.
- Quitter la note (autre note, dossier, déconnexion) attend l'enregistrement. S'il est refusé, la
  page demande : garder la saisie dans une copie « … (copie du PC) » (note modifiée des deux côtés,
  ou supprimée), l'abandonner, ou rester.
- Une opération faite par le téléphone (style, tableau, image) n'a lieu que si l'enregistrement
  d'avant a réussi (`confier`) ; sinon le bandeau redit pourquoi. Pendant qu'elle dure, la page ne se
  modifie pas : la frappe va dans un champ hors de vue (`tampon`), lettres composées et collage
  compris, puis elle est rendue là où l'on tapait, cellule de tableau comprise. ⚠️ Annuler les
  `beforeinput` ne suffit pas : ceux d'une composition ne s'annulent pas.
- Session expirée ou note reverrouillée : la saisie attend en mémoire (`rangerNote`), rien n'est
  affiché, et elle revient avec la note (`suivreLaNote`). Fermer l'onglet la perd : le navigateur
  prévient d'abord.
- Une réponse perdue en route n'est pas un conflit : chaque page envoie son identifiant (`page`), et
  le téléphone reconnaît sa dernière écriture. Il refuse une requête plus ancienne (`revision`)
  arrivée après elle.
- Téléphone plein, une création, une copie ou une suppression est faite dans sa mémoire : la page
  continue comme si c'était écrit, et le dit (`faitMemePlein`). La refaire la ferait deux fois.

Côté téléphone, `WebApi` ne traite qu'une écriture à la fois et relit la note juste avant d'écrire.
Préparer une photo est long et se fait hors de ce verrou. Un coffre refermé en cours de route donne
423, jamais « ok ».

## Tableaux : la structure passe par le téléphone (1.7)

`POST /api/tableau` — corps `{ id, bloc, operation, index }`, opérations `ajouterLigne`,
`ajouterColonne`, `insererLigne`, `insererColonne` (index = position d'insertion, de 0 à la
taille), `supprimerLigne`, `supprimerColonne`. Réponse : `ok`, `lignes`, `colonnes`, `modifie`.

- Les mises en forme de cellules sont indexées « ligne:colonne ». Insérer ou supprimer sans
  décaler ces clés déplace les couleurs sur la mauvaise cellule — les versions précédentes
  laissaient ainsi des mises en forme orphelines. `TableData.insertRow` / `insertColumn` /
  `removeRow` / `removeColumn` connaissent la règle ; la page demande, le téléphone applique.
- On n'insère pas au-dessus de la ligne de titres (400).
- Comme pour `/api/image-taille`, la réponse porte `modifie` : sans elle, l'enregistrement
  suivant de la page serait refusé en 409.
- La page enregistre la saisie en cours **avant** d'appeler la route.
- **1.8 : des « + » sur les séparations** remplacent les boutons « Ligne ↑ / ↓ », « Colonne ← / → »
  (jugés peu pratiques). Marge de gauche (`td.goutte`) : un « + » à cheval sur le bas de chaque
  ligne, sauf la dernière. Bandeau `tr.outils` : un ✕ par colonne et un « + » sur chaque
  séparation. Positionnés en absolu : le disque déborde et reste cliquable en entier — dans
  l'application au contraire, ce qui déborde du parent ne reçoit pas le toucher, d'où des zones
  de part et d'autre de la séparation qui insèrent au même endroit (`TableEditor.kt`).
- Le test navigateur clique le « + » sous « Alice » (`data-ligne="2"`) puis celui entre les deux
  colonnes (`data-colonne="1"`) et vérifie l'ordre affiché ; `TableauPlusTest` fait de même dans
  le composant Compose et en écrit une capture dans `app/build/captures/`.

## Cellules : couleurs, choix à la souris, collage (1.13)

- **Rendu / saisie**, comme les paragraphes : une cellule s'affiche rendue (`.cellule-rendu`,
  couleurs et liens) et devient un `<input>` au clic. Un `<input>` n'affiche qu'une couleur :
  c'est pourquoi les couleurs posées sur le téléphone n'apparaissaient pas avant. L'`<input>`
  reste dans le DOM (masqué) : le pilote du test navigateur lit toujours les valeurs par là.
- **Choix de cellules** (`choixCellules`) : `mousedown` sur une cellule (neutralisé, pour ne pas
  sélectionner de texte), `mouseenter` pendant le glissement, `mouseup` sur `document`. Un clic
  sans glissement ouvre la cellule. Maj+clic étend le rectangle.
- **`POST /api/style` accepte les tableaux** : `cellules: [{ligne, colonne}]`, `entiere`
  (cellules entières) ou `debut`/`fin` (portion d'une seule cellule). Le calcul reste
  `TextStyles`. La page **enregistre avant** d'envoyer la mise en forme : c'était la cause de
  « Bloc introuvable » (bloc créé dans la page, pas encore connu du téléphone).
- **`POST /api/coller`** : `{ id, bloc, ligne, colonne, cellules: [[{texte, couleur}]] }`. Le
  téléphone agrandit le tableau et pose les couleurs ; une cellule source sans couleur efface
  celle qui était là (format d'origine). Bornes : largeur, hauteur, taille de cellule.
- **Lecture du presse-papiers** : HTML d'abord (`<table>`, couleurs : attribut `style`,
  `<font color>`, classes Excel `.xl65 { color: … }`, cellules fusionnées), sinon texte tabulé
  (guillemets gérés). Une seule cellule copiée = collage ordinaire.
  ⚠️ Les styles sont retirés du HTML **avant** `DOMParser` (attributs renommés `data-36-style`,
  feuille lue par expression régulière) : même inerte, le document tente d'appliquer ses styles
  et la politique `style-src 'self'` remplit la console d'erreurs.
- Couleur → teinte la plus proche de la palette (`indexPalette`, via un canevas pour lire
  n'importe quelle couleur CSS) ; noir, blanc et gris extrêmes = couleur normale, sans teinte.

## Gras, italique, souligné, barré (1.14)

`StyleSpan` porte quatre drapeaux (`bold`, `italic`, `underline`, `strike`, faux par défaut :
anciennes notes et anciennes versions compatibles grâce à `ignoreUnknownKeys`). `POST /api/style`
accepte `basculer: "gras" | "italique" | "souligne" | "barre"`. La décision poser/retirer est
prise par le téléphone (`TextStyles.entierementEn` / `basculer`) ; sur plusieurs cellules, **une
seule** décision pour toutes — basculer cellule par cellule donnerait un damier. La page ajoute
les boutons G/I/S/B et les raccourcis Ctrl+B/I/U (Ctrl+U ouvrirait sinon le code source).

## Vue « Word » (1.15) — `word.js`, `word.css`

Une deuxième présentation de **la même** note : page continue `contenteditable`, ruban, marge de
numéros de ligne, barre d'état. Aucune conversion de données : la page est relue en blocs
(`lirePage`) à chaque enregistrement.

- Correspondance : `<p data-bloc>` = une ligne d'un bloc TEXT ; `<ul|ol data-bloc>` > `<li>` =
  une liste ; `<figure contenteditable=false data-bloc>` = tableau ou image, avec les composants
  de la vue blocs. Mise en forme : `<span class="f" data-c data-t data-g data-i data-s data-b>`,
  à plat (les liens sont des `span.w-lien`, Ctrl+clic pour ouvrir). Tout est construit par le DOM.
- `normaliser()` après chaque frappe : `<div>` → `<p>`, balises étrangères déballées.
- **Portions** : la page les écrit elle-même et l'enregistrement envoie `portionsAJour: true` ;
  le téléphone ne les recale plus (`reporterMiseEnForme` réservé aux pages anciennes). La vue
  blocs recale aussi les siennes dans la page (`remapPortions`, copie de `TextStyles.remap`).
- **Annuler/rétablir** maison (instantanés JSON), la pile du navigateur ignorant les
  modifications faites par script. `beforeinput` refuse les `format*` natifs et toute
  suppression qui engloberait une figure.
- **Coller** : texte brut, ou tableau (`grilleDepuisPressePapiers`) inséré comme bloc TABLE.
- Insérer (tableau, image) coupe le paragraphe sous la ligne du curseur. ⚠️ Pour l'image, la
  page doit être redessinée après la découpe et AVANT l'enregistrement, sinon la relecture de la
  page annule la découpe (piège vu au test : l'image tombait une ligne trop bas).
- Mode nuit/jour : redéfinit `--fond`, `--panneau`… **dans** `#word`, pour que tableaux et champs
  suivent la feuille et non le thème du site.
- Vue par défaut : `vueEdition` de `/api/etat` (réglage du téléphone) ; le bouton de la note ne
  change que la session. Côte à côte : chaque vue redessine l'autre (400 ms), jamais celle qui a
  le focus.

## Formats Word et poignées d'angle (1.16)

- `StyleSpan` gagne `highlight` (surligneur, index de palette), `position` (1 exposant, -1
  indice), `taillePt` (points ; prime sur `sizeStep`, et poser l'un retire l'autre) ; `Block`
  gagne `alignement` (`CENTRE`/`DROITE`/`JUSTIFIE`, chaîne pour tolérer une valeur future).
  ⚠️ Toute nouvelle propriété doit entrer dans `isEmpty` ET `memeStyleQue` (et `memeStyle` /
  `portionVide` côté page).
- `/api/style` : `surligneur`, `retirerSurligneur`, `taillePt`, `basculer: exposant|indice`.
- Rendu commun à la vue blocs et à la vue Word : `appliquerApparence` (app.js).
- Alignement en vue Word : `data-a` sur les `<p>`/listes ; aligner une partie d'un bloc le coupe
  (comme les puces). Sur le téléphone : `PageWord.aligner`.
- Images : `poigneesDAngle` (app.js) — quatre `span.coin` sur un `div.cadre-image` à la largeur de
  l'image ; le coin bas-droit garde la classe `poignee-taille` pour le pilote du test. Suivi sur
  `window`. Double-clic : pleine largeur.
- ⚠️ Le gestionnaire `mousedown` qui oublie les cellules choisies doit exempter `#word .ruban`,
  sinon la couleur du ruban ne trouve plus de cellule (panne de la 1.15).
- Gouttière de la vue Word : `ResizeObserver` sur la page + `load` des images (capture), sinon
  les numéros restent décalés quand une image se charge.

## 1.17 — vue Word seule, images alignées et pivotées

- **Vue blocs retirée** (téléphone et navigateur) : `dessinerBlocs()` ne dessine plus que la vue
  Word ; plus de `#blocs`, `#barre-style`, `basculer-vue`, ni côte à côte ; plus de `vueEdition`
  dans `/api/etat` ni dans les réglages. ⚠️ Le pilote du test navigateur
  (`pilote-navigateur.js`) visait encore la vue blocs : il est à réécrire pour la vue Word le jour
  où Node et Playwright seront réinstallés (le test s'abstient d'ici là).
- **Numérotation continue** : `<ol start>` calculé en cumulant les lignes des listes numérotées
  précédentes (téléphone : `PageWord.premiersNumeros`).
- Liste alignée : `list-style-position: inside` sur `ul/ol[data-a]` ; téléphone : marqueur placé
  à `getHorizontalPosition` du début de ligne.
- Images : `Block.alignement` vaut aussi pour une image (marges auto) ; `POST /api/image-pivoter`
  `{ id, bloc, sens }` → `ImageStore.pivoter` réécrit le fichier **sous le même identifiant et la
  même clé** et incrémente `ImageRef.version` (clé de cache des écrans ; `&v=` dans l'URL).
  Import : orientation EXIF appliquée dans `ImageStore.reduire`.
- Téléphone, effacement en début de ligne : sentinelle `​` en tête de chaque champ (masquée
  par `SansSentinelle`) ; sa disparition déclenche `PageWord.fusionnerAvecPrecedent`.

## 1.27 — menu « Styles » (D-061 de 36Note Windows)

- **Format** : `StyleSpan.code`, `mono`, `majuscules` (écrits seulement à `true`,
  `@EncodeDefault(NEVER)`) et `Block.style` (`chapeau` | `code` ; une valeur inconnue est gardée
  telle quelle). Une note sans ces champs ne change pas d'un octet, empreinte comprise : vecteurs
  écrits par le PC dans `app/src/test/resources/vecteurs-rust/styles-d061.json`.
- **Page du navigateur** : `data-k` (code), `data-m` (machine à écrire), `data-u` (majuscules)
  sur les `span.f`, basculés dans le DOM comme le gras et relus par `lireDonnees` ; `data-st` sur
  les `<p>` / `<ul>` / `<ol>` d'un bloc stylé, relu par `lirePage` (`CLES_BLOC` contient `style`).
  Chapeau et bloc de code passent par `POST /api/style` avec `paragraphe` : c'est
  `PageWord.basculerStyle` qui coupe et réunit, puis la page relit la note.
- Menu « Styles » du ruban (`construireStyles`) ; raccourcis dans `touche()` **avant** Ctrl+H /
  Ctrl+U : Ctrl+Maj+E/M/H/U/P/C d'après la lettre (`e.key`), Ctrl+Maj+, aussi par « < » (QWERTY)
  et « ? » (AZERTY), Ctrl+Espace. ⚠️ Certains navigateurs se réservent des combinaisons
  (Ctrl+Maj+P = fenêtre privée de Firefox, Ctrl+Maj+C = inspecteur) : le menu reste disponible.
- Bloc de code : `white-space: pre`, page en `overflow-x: auto` ; Entrée sur la dernière ligne
  vide en sort (`entreeStylee`), Tab y insère quatre espaces (comme le PC et le téléphone),
  collage en texte brut (jamais un tableau). Majuscules : `text-transform`, et `copier` remet le
  texte enregistré dans le presse-papiers (`texteCopie` : une ligne par paragraphe, les morceaux
  d'une même ligne bout à bout).
- « Effacer les styles » : la mise en forme (dans la page) puis `paragraphe: aucun`, en **une**
  étape d'annulation ; sans sélection, le style est retiré de tout le bloc (lignes et sélection
  lues avant l'effacement, qui sélectionne la ligne).
- Dans une cellule de tableau, le menu est coché d'après les portions de la cellule
  (`plagesDesCellules`, mêmes plages que `styleCellules`) : Surligneur et Petit se retirent au
  second appui. Tout est vérifié dans un vrai Chromium par `StylesNavigateurTest` (pilote CDP
  sans Playwright : `NODE_BIN` = Node 22+ ou Electron, `CHROMIUM` = un Chromium sans tête).
- Limites acceptées : Ctrl+Maj+P / Ctrl+Maj+C peuvent être pris par le navigateur (le menu reste
  là) ; « ß » en majuscules d'affichage devient « SS » dans la page (règle CSS), alors que le
  téléphone et le PC le laissent tel quel.

## 1.27 — images dans les cellules (D-064 de 36Note Windows)

- **Format** : `TableData.cellImages` = `{ "ligne:colonne": [ImageRef…] }` (même clé que
  `cellSpans`, même `ImageRef` qu'un bloc image, champs inconnus gardés), dans l'ordre
  d'affichage, sous le texte. `@EncodeDefault(NEVER)` : écrit seulement s'il y a des images, et
  jamais de liste vide — une note sans image de cellule ne change pas d'un octet ni d'empreinte
  (`Empreinte` : les `ImageRef` des cellules ont les mêmes nombres `Float` que ceux d'un bloc).
  `idsDesImages` : l'ordre de la note, bloc après bloc — l'image d'un bloc image, ou les images
  des cellules d'un tableau, ligne et colonne comparées en nombres (« 10:0 » après « 2:1 »), clé
  illisible ou négative laissée de côté — l'ordre de `images::referencees` du PC,
  vérifié par le vecteur croisé `images-de-cellule` (`EmpreinteTest`). C'est la liste
  `Item.imageIds`, l'export `.36note`, le ménage des orphelins et la synchronisation.
  Dans une `ImageRef` de cellule, `alignement` est un champ inconnu (porté par le bloc sur le
  PC), gardé et réécrit tel quel.
- Structure : `insertRow/Column`, `removeRow/Column`, `sortByColumn` déplacent `cellImages` comme
  `cellSpans` (`TableData.deplacer`). Copie de cellules sur le téléphone : `CopieTableau.extraire`
  les emporte, `derniereCopie` les garde dans le processus (le presse-papiers système ne porte
  que le texte) ; au collage, chaque image est **dupliquée** (`ImageStore.dupliquer` : nouvel
  identifiant, nouvelle clé, octets inchangés). Le navigateur ne copie que le texte.
- **Téléphone** (`TableEditor`, `ImagesCellule.kt`) : bandeau de cellule choisie → « Image »
  (sélecteur de photos) ou « Coller » (image du presse-papiers, si aucun texte ne l'accompagne).
  Largeur : `largeurTelephone` en fraction de la colonne de base (`0` = automatique = taille
  d'origine bornée à la colonne et aux trois quarts de l'écran) ; la colonne s'élargit pour une
  image choisie plus large. Une image retirée garde son fichier jusqu'à la fermeture de la note
  (`NotesViewModel.menageImages`) : l'annulation peut la rendre ; le ménage n'efface jamais une
  image qu'un élément du dépôt cite encore (`imageIds`, en clair même pour une note verrouillée,
  ou ses blocs). Un appui sur l'image choisie (coin, croix) ne compte jamais comme second appui
  d'un double appui (`ZoneImageChoisie`) : la choisir puis attraper un coin aussitôt ne choisit
  plus la cellule.
- **Navigateur** : `dessinerImagesCellule` (app.js) charge chaque image par `fetch`
  (`/api/image?…&image=<id>`, objet `blob:`), largeur automatique en unités de conteneur
  (`.tableau-boite { container-type: inline-size }`, `100cqw` partagé entre les colonnes).
  `poigneesDAngle(…, { image, largeurCss })` → `/api/image-taille` avec `image` ; le bord opposé
  est figé au début du geste (la colonne suit l'image et le faisait glisser). Croix ✕ :
  `retirerImageCellule` → `Word.commande` (une étape d'annulation, enregistrée par `lirePage`,
  qui reprend les objets tableau de `note.blocs`). Ctrl+V d'une image seule dans une cellule
  ouverte (`gererCollage`) ou choisie (`collerDansLeChoix`, appelé par le collage de la page),
  ruban « Image » et bouton « 🖼 Image » du tableau → `envoyerImageCellule` : enregistre la page,
  `POST /api/image` `{bloc, ligne, colonne}`, reprend `modifie` puis relit la note. Le collage
  dans le champ d'une cellule remonte jusqu'à la page Word : `Word.coller` l'ignore quand il vient
  d'une `<figure>` (sinon l'image partait aussi en bloc image sous le curseur, et le texte collé
  dans une cellule était annulé par son `preventDefault`).
- **Sécurité** : `POST /api/note` (et `creer`, `ajouter`) ne garde que les images de cellule que
  la note tient déjà, avec **la référence du téléphone** (`imagesDeCellulesConnues`) — seule
  `largeurPc` vient du client. Une page ne peut donc ni inventer une image ni la faire pointer
  vers le fichier ou la clé d'une autre note. Notes protégées : `cellImages` est dans le contenu
  chiffré ; seuls les identifiants sont dans `imageIds`, comme pour un bloc image.
- **Annulation après l'enregistrement automatique** : la croix (ou Ctrl+Z d'un envoi) retire
  l'image, la page enregistre 0,9 s plus tard, puis Ctrl+Z la rend. `WebApi.retireesParLaPage`
  retient, en mémoire et par note, la référence du téléphone des images de cellule que la page
  a retirées (200 au plus par note) : `/api/note` les reprend et `GET /api/image` les sert. Une
  autre note ne peut pas s'en servir.
- Tests : `ImagesCellulesTest` (format, empreinte, structure, coffre, ménage, copie, exports),
  `ImagesCellulesPontTest` (HTTP), `ImagesCelluleEditeurTest` (Compose),
  `ImagesCellulesNavigateurTest` (vrai Chromium, pilote `pilote-images-cellules-cdp.js`).
- Limites (acceptées) : le pont n'efface jamais un fichier. Une image retirée dans la page et
  jamais rendue, ou un envoi annulé, laisse un fichier chiffré que la note ne cite plus ; **aucun
  ménage ne le ramasse** (`menageImages` ne connaît que les images vues dans l'éditeur du
  téléphone, la suppression d'une note suit `imageIds`). Il est illisible sans sa clé, partie
  avec la référence, et ne coûte que sa place. Copier des cellules dans le navigateur ne porte
  pas leurs images.

## 1.24 — résolution d'origine conservée

Plus de réduction à 2048 px (`COTE_MAX` supprimé, `reduireImage` ne réduit plus). Le fichier est
gardé **tel quel** s'il est JPEG/PNG/WEBP/GIF, ≤ 16 Mo (`ImageStore.OCTETS_MAX`) et sans
redressement EXIF ; un JPEG perd seulement ses segments APP1/APP13 (`sansMetadonnees`, sans
réencodage). Sinon réencodage JPEG 92 à pleine résolution (garde-fou mémoire `COTE_SECURITE` =
8192). `ImageRef.mime` = type réel ; `/api/image` GET renvoie ce type. Plafond de corps relevé à
24 Mo pour `/api/image` seulement (`HttpServer.CORPS_MAX_IMAGE`). Téléphone : décodage
sous-échantillonné au-delà de 4096 px (plafond du rendu).

## 1.23 — jusqu'à la taille d'origine

Automatique : `min(100%, 75vh × rapport, largeur d'origine)` — plus d'étirement d'une petite
image. Taille choisie : de 48 px jusqu'à la largeur d'origine (`ImageRef.width` en px CSS ;
téléphone : `width / densité` dp, `largeurOrigine`), même au-delà de la page : `.image-bloc`
défile de côté (`overflow-x: auto`), la colonne Compose aussi (`horizontalScroll`). Double-clic
sur un coin : origine ↔ automatique ; téléphone : menu de l'appui long.

## 1.22 — une taille d'image par écran

La 1.21 (taille commune en points) ne convenait toujours pas : un écran de PC et un téléphone
n'ont ni la même taille ni les mêmes proportions. Désormais `ImageRef.largeurTelephone`
(fraction de l'écran, téléphone) et `ImageRef.largeurPc` (px CSS, navigateur), 0 = automatique :
l'image **entière**, aussi grande que possible — pleine largeur, plafonnée à 75 % de la hauteur
de l'écran / de la fenêtre (`PART_HAUTEUR`, CSS `min(100%, Xvh[, Npx])`). `scale` et
`largeurPoints` ne sont plus lus. `/api/image-taille` : `{ id, bloc, largeurPc }`.

## 1.21 — même taille d'image des deux côtés (remplacé par la 1.22)

`ImageRef.largeurPoints` : largeur d'affichage en **points** (dp sur le téléphone, px CSS dans le
navigateur), plafonnée à la place disponible ; 0 = jamais réglée → carré de 480 points
(`LARGEUR_DEFAUT`, une photo en hauteur est moins large), et une note plus ancienne garde sa
fraction `scale` appliquée à cette largeur. Même calcul des deux côtés :
`ImageRef.largeurAffichee` / `largeurVoulue` (app.js). `/api/image-taille` reçoit
`largeurPoints` (la fraction reste envoyée pour mémoire).

## 1.20 — coller une image

Ctrl+V dans la page Word : un fichier `image/*` du presse-papiers (`imageDuPressePapiers`) passe
par `insererImage`, comme le bouton « Image », **seulement si le texte collé est vide** — Excel
et Word joignent une image de la sélection copiée, c'est alors le texte qui compte.

## 1.19 — copier des cellules, déplacer tableaux et images

- Copie : texte tabulé (guillemets à la façon d'Excel) + `<table>` HTML (couleur et
  gras/italique/souligné/barré couvrant toute la cellule). Téléphone : `CopieTableau` +
  `ClipData.newHtmlText` ; navigateur : `htmlDesCellules`/`texteTabule` (app.js).
- ⚠️ Navigateur : Ctrl+C sur des cellules choisies est intercepté au `keydown` puis
  `execCommand('copy')` — sans texte sélectionné, un Ctrl+C laissé au navigateur ne déclenche
  pas toujours l'événement `copy`. Le bouton « ⧉ Copier » passe par `copieDemandee`.
  Le `mousedown` qui oublie le choix exempte `.w-objet-outils`.
- Téléphone : choix par double appui lu en passe `Initial` sur la grille (avant les champs),
  cellule retrouvée par `boundsInRoot` ; un texte tabulé collé dans un paragraphe devient un
  tableau (`onCollerTableau` → `insererSousLeCurseur`).
- ▲ ▼ (word.js `deplacerObjet`) : échange avec le voisin en sautant les lignes vides.

## 1.18 — correctif

Téléphone : plantage en tapant dans une liste (`offset(n) is out of bounds`). Les puces se
plaçaient avec la mise en page de l'image précédente, qui décrit l'ancien texte ; les positions
sont désormais bornées à `layoutInput.text.length`. Test : `PageWordRenduTest` (taper puis effacer).

## Synchronisation avec 36Note pour Windows — `/api/sync/…` (`SyncApi.kt`)
Le reste du pont montre des notes **à lire** ; ces adresses échangent les éléments **tels qu'ils
sont stockés** dans `36note.json`, pour que 36Note pour Windows synchronise toute la base
(décisions D-004 à D-006 du dépôt Windows, fiche FR-081). Les décisions se prennent par
**empreinte** (`data/Empreinte.kt`, SHA-256 du JSON canonique sans `openedAt`, mêmes vecteurs que
Rust), jamais par date.

**Qui peut appeler** (`WebRouter`, dans cet ordre) :
1. connexion venue du téléphone lui-même (`HttpRequest.depuisBoucleLocale`, c'est le câble USB
   avec `adb forward tcp:… tcp:…`), **ou** réglage « Autoriser la synchronisation par le Wi-Fi ou
   le Bluetooth » (`Settings.syncReseau`, désactivé par défaut, fenêtre d'avertissement à
   l'activation) — sinon 403, **avant** le contrôle du jeton ;
2. jeton d'appairage (`X-36-Jeton`) — sinon 401 ;
3. pour `appliquer` : réglage « modification depuis le PC » (403) et `application/json` (415).

| Adresse | Réponse |
|---|---|
| `GET /api/sync/etat` | `{api: 1, appareil, version, nombre, empreinteListe, elements: [{id, empreinte, modifie}], imagesAbsentes: [id], suppressions: [{id, supprimeLe, origine}]}` — aucun titre, aucun contenu. `imagesAbsentes` (1.28) : images citées par une note et dont le fichier manque ici ; le PC renvoie la note telle quelle avec elles. `appareil` : UUID tiré une fois (`Settings.identifiantAppareil`). `nombre` et `empreinteListe` (décision D-032) : nombre d'éléments et SHA-256 de `<id>:<empreinte>\n` par identifiant croissant (`Empreinte.deListe`, même calcul que `synchro::empreinte_liste` côté Windows) ; le PC n'applique rien, et surtout aucune suppression, si la liste reçue ne leur correspond pas. |
| `POST /api/sync/lire {ids}` | `{elements: [Item tel que stocké], absents: [ids]}` ; 500 identifiants au plus. Une note protégée part **chiffrée** (`encrypted`, `blocks` vide), même coffre ouvert. |
| `GET /api/sync/image?id=` | le fichier `.img` tel quel (texte base64 chiffré) ; 404 s'il manque. |
| `POST /api/sync/appliquer` | voir ci-dessous. |

`appliquer` reçoit `{ecrire: [{item, empreinteAttendue | null}], supprimer: [{id,
empreinteAttendue}], images: {id: contenu}}` (500 entrées au plus par liste, corps jusqu'à 32 Mo :
`HttpServer.CORPS_MAX_SYNC`, réservé **seulement** aux connexions admises — boucle locale ou
réglage réseau, et jeton valide : `WebRouter.grosCorpsSyncAdmis`, consulté avant de lire le
corps ; 4 Mo sinon) et rend `{ecrits, supprimes, images}`, chacun
`[{id, statut, empreinte?, erreur?}]` (`empreinte` : celle de l'élément sur le téléphone après coup).
- La requête entière est refusée (400) si elle est mal formée : identifiant hors
  `[A-Za-z0-9-]{1,64}`, empreinte qui n'est pas 64 caractères hexadécimaux, même élément deux fois
  ou à la fois écrit et supprimé, suppression sans empreinte attendue.
- Un élément illisible par le sérialiseur du modèle, ou hors des bornes de `WebApi` (titre,
  blocs, tableaux), ou **protégé mais envoyé en clair** (`lockOwnerId` avec des `blocks`) : 400
  pour lui seul. Une borne que l'élément dépasse **déjà** sur le téléphone ne compte pas : né trop
  grand ici, il doit pouvoir être modifié depuis le PC (`SyncApi.horsBornes`).
- Le chiffrement en attente est écrit d'abord (`NoteAccess.flushPendingEncrypt`), puis tout est
  décidé **sous le verrou d'écriture** du dépôt (`NotesRepository.appliquerSynchro`) et appliqué en
  **une** mutation :
  - écriture : 200 si l'élément est déjà dans cet état ; sinon 409 si `empreinteAttendue` est
    `null` et que l'élément existe, ou si l'empreinte actuelle diffère de l'attendue (ou que
    l'élément manque) ; sinon écrite ;
  - suppression : 200 si l'élément est déjà absent ; 409 si l'empreinte diffère ; sinon supprimé,
    avis d'origine `synchro` (`Suppressions.ORIGINE_SYNCHRO` : il ne sera pas renvoyé au PC) ;
  - puis, jusqu'à stabilité : 409 pour un dossier supprimé qui garderait un enfant (le PC doit
    nommer tout le contenu), pour une écriture dont le parent manque ou n'est pas un dossier, et
    pour un cycle ;
  - enfin la **règle des coffres** (D-028), sur l'état final et sous le verrou, par la fonction
    unique `data/Coffres.verifier` — la même que l'import d'une sauvegarde : le porteur d'un
    élément est le plus proche ancêtre (ou lui-même) qui a un `lock` ; s'il y en a un,
    `lockOwnerId` = ce porteur et le contenu d'une note est chiffré ; sinon ni `lockOwnerId` ni
    contenu chiffré ; un `lock` retiré ou changé (autre mot de passe : `Coffres.memeCle`, un simple
    réglage du verrou n'en est pas un) n'est admis que si tous les éléments qui le
    désignaient sont réécrits dans la même requête. Un coffre ouvert dont la requête change le mot de
    passe compte comme **fermé** : sa clé est l'ancienne. Une note (ou un dossier) **en clair** entrée
    dans un coffre **ouvert** sur le téléphone y est **chiffrée** avec sa clé (la réponse porte
    l'empreinte de la forme chiffrée) ; coffre **fermé**, ou écart que le chiffrement ne répare
    pas (verrou retiré avec des notes qui le désignent encore, note protégée sortie de son coffre,
    contenu chiffré par un autre porteur, ou — D-032 — contenu arrivé déjà chiffré qui ne se
    déchiffre pas avec la clé de son coffre **ouvert** ; coffre fermé, il est admis tel quel) :
    **toute l'opération est refusée**, chaque écriture et
    suppression de la requête reçoit 409 « Opération refusée : … » et rien n'est écrit. Seuls les
    éléments que la requête touche sont examinés : un défaut ancien que rien ne touche ne bloque
    pas la synchronisation.
- Après : `forgetContent` des éléments écrits ou chiffrés au passage (le cache déchiffré servirait l'ancien contenu),
  `forget` d'un élément dont le mot de passe a changé et des supprimés ; fichiers d'images que plus
  rien ne cite effacés.
- **507** si le téléphone n'a pas pu écrire son fichier de notes (`NotesRepository.ecrireMaintenant`),
  ici comme pour `etat` : le PC n'enregistre alors aucun accord et recommencera. Les anciennes images
  restent, l'ancien fichier les cite encore ; elles partent à la prochaine requête dont l'écriture
  réussit. Rien n'est réécrit quand le fichier contient déjà cet état.
- Images : acceptées seulement si un élément écrit (ou déjà à jour) de la même requête les cite
  (`imageIds` ou blocs), sinon 409 ; base64 d'au moins 28 octets (IV + étiquette), sinon 400 ;
  posées seulement **après** la mutation admise ; posées si absentes (`reposerChiffre`),
  **remplacées** seulement si le **contenu déchiffré** diffère (`remplacerChiffre`, temporaire
  puis renommage : rotation faite sur le PC). La clé vient du bloc de l'élément (note protégée :
  coffre ouvert) ; clé inconnue, l'empreinte du chiffré décide. Une image illisible avec la clé
  du bloc ne remplace pas une image lisible : 409 pour elle (FR-107 du dépôt Windows).

Ce que ces adresses ne font pas : aucun mot de passe ne circule, aucun contenu n'est déchiffré
par le pont, rien ne se règle depuis le PC.

## Tests

`app/src/test/java/com/note36/app/web/`.

- **`PontWebTest`** (83) : serveur réellement démarré sur une prise, requêtes HTTP réelles.
  Autorisation, DNS rebinding, type de contenu, notes protégées dans les deux sens (y compris le
  fait qu'un coffre fermé ne laisse **pas** lister ce qu'il contient), conflit 409, lecture seule,
  bornes, injection d'en-tête, report de la mise en forme, connexions muettes, en-têtes de
  sécurité, étiquetage des interfaces.
- **`SyncPontTest`** (32) : `/api/sync/…` — refus hors `127.0.0.1` sans le réglage (avant le
  jeton), jeton exigé, lecture et écriture refusées sans JSON ou sans le réglage de modification,
  manifeste sans titre, note protégée jamais déchiffrée, 409 par empreinte, suppressions
  (avis `synchro`, dossier non vidé, parent absent), élément protégé en clair refusé, images
  posées, remplacées et nettoyées, requêtes mal formées ; cohérence des coffres (note en clair
  dans un coffre fermé, verrou retiré ou changé, note sortie du coffre, levée de protection
  partielle puis complète, note chiffrée créée dans le coffre, requête entière refusée par un
  coffre fermé, note en clair chiffrée dans un coffre ouvert) ; corps de 32 Mo réservé aux
  connexions admises. La règle elle-même est éprouvée seule par `data/CoffresTest`, et à l'import
  par `ui/ImportCoffresTest` (FR-104).
- **`PontWebNavigateurTest`** (1) : un **vrai Chromium** piloté par Playwright, contre le vrai
  serveur Kotlin. Appairage, ouverture d'une note, modification, enregistrement, et vérification
  qu'un coffre fermé ne fuit nulle part dans la page. Depuis la 1.4, il vérifie aussi qu'une
  adresse devient une **ancre** et qu'une image est réellement **décodée** par le navigateur
  (`naturalWidth`) — seule preuve que le jeton a voyagé avec la requête, ce qu'un `<img src>` nu
  n'aurait pas fait. Depuis la 1.5, il **envoie** aussi une image par le champ de fichier
  (`setInputFiles`) et **fait glisser** la poignée de redimensionnement avec la souris, qui
  produit de vrais événements de pointeur : c'est le geste qui est éprouvé, pas seulement la
  fonction derrière.

- **`SaisieNavigateurTest`** (33) : la perte de frappe, dans un vrai Chromium piloté par CDP
  (`pilote-saisie-cdp.js`, sans Playwright). Le pilote agit sur la page ; le test joue le téléphone
  (note modifiée ou supprimée, coffre refermé, pont coupé, téléphone plein) à sa demande.
- **`WebBridgeServiceTest`** (2) : ce qu'Android peut refuser ou reprendre au service.

### Les deux leçons de méthode que ces tests appliquent

1. **Un test d'interface doit interroger ce que le navigateur affiche, pas l'état que le code a
   écrit.** Le pilote ne lit jamais `element.hidden` — c'est l'attribut que le code vient de poser
   lui-même, donc une tautologie. Il mesure `getComputedStyle().display` et un rectangle non vide.
   Vérifié dans les deux sens : en retirant le `!important` de `[hidden]` dans `app.css`, le test
   échoue (`RESULTAT: REFUSE`, l'application ne devient jamais visible) ; en le remettant, il
   passe.
2. **Un test qui s'abstient est un test qui ment.** Vérifier `skipped="0"`, pas seulement
   `failures="0"`. Les chemins de Node et Playwright sont cherchés par variables d'environnement
   puis sur le PATH, jamais en supposant un système.

Lancer les tests navigateur sur ce poste :

```bash
JAVA_HOME="/chemin/vers/jdk-21" \
NODE_BIN="/chemin/vers/node" \
PONTWEB_MODULES="/chemin/vers/node_modules" \
./gradlew testDebugUnitTest
```

Les tests pilotés par CDP (`SaisieNavigateurTest`, `StylesNavigateurTest`,
`ImagesCellulesNavigateurTest`) n'ont besoin que de `NODE_BIN` et de `CHROMIUM` (l'exécutable d'un
Chromium).

Node, Chromium et Playwright ne font pas partie du projet : chacun les installe où il veut et
indique leurs chemins. S'ils manquent, ces tests s'abstiennent **en le disant**.

---

## Dépannage

`http://<adresse-du-pont>:8037/diagnostic` — **sans une ligne de JavaScript**. Quand la page
principale « ne fait rien », tout ce qu'on ajoute *dedans* est invisible : si le script est en
cause, il ne peut pas se signaler lui-même. La page montre la version installée, les adresses du
pont, **ce que le navigateur envoie réellement** (`Host`, `Origin`, `Referer`, `Content-Type`,
`User-Agent`), le journal des vingt dernières requêtes servies avec statut et durée, et un
formulaire HTML nu qui vérifie le code sans délivrer de jeton.

Le journal répond à la question qui coupe le problème en deux : **la requête est-elle seulement
arrivée jusqu'au téléphone ?**

---

## Pistes

- Réorganisation par glisser-déposer depuis le navigateur (le modèle porte déjà `position`).
- Édition des couleurs et des tailles de texte depuis le PC (le format les transporte déjà sans
  perte, mais la page ne sait pas les modifier).
- Import d'un `.csv` déposé dans la page, en réutilisant `CsvSupport`.
