# 36Note

**Vos notes, chiffrées, sur le téléphone et sur le PC.** Un bloc-notes complet pour Android :
dossiers en couleurs, éditeur façon Word, tableaux, images en pleine qualité, notes protégées par
mot de passe — et vos notes ouvertes dans le navigateur de votre PC, sans rien installer dessus.
Et désormais **36Note pour Windows**, une vraie application pour le PC qui se synchronise avec le
téléphone.

**[⬇ Télécharger l'APK (Android)](https://github.com/36txXnxTrGXgSH/36Note/releases/latest)** · **[⬇ Télécharger pour Windows](https://github.com/36txXnxTrGXgSH/36Note/releases/tag/windows-v0.1.8)** · **[Page de présentation](https://36txXnxTrGXgSH.github.io/36Note/)**

Ce dépôt contient les deux applications :

| Dossier | Application | Détail |
|---|---|---|
| racine | **36Note pour Android** (Kotlin, Jetpack Compose) | ce README |
| [`windows/`](windows/) | **36Note pour Windows** (100 % Rust natif) | [`windows/README.md`](windows/README.md) |

> 🔒 **Vos notes restent sur votre téléphone** — aucun compte, aucune publicité, aucune sauvegarde
> dans le cloud. Seule connexion vers internet : l'aperçu d'un lien que vous partagez vers 36Note,
> désactivable dans les réglages.
>
> 🇫🇷 **Application en français uniquement** — menus, messages et documentation n'existent qu'en
> français.
>
> 🤖 **Entièrement réalisée avec Claude**, l'intelligence artificielle d'Anthropic : conception,
> code, tests, captures et documentation.

<table>
  <tr>
    <td align="center"><img src="docs/images/01-accueil.png" width="220" alt="Accueil : dossiers et notes en couleurs"><br><sub>Dossiers et notes en couleurs</sub></td>
    <td align="center"><img src="docs/images/03-edition.png" width="220" alt="Éditeur avec le ruban façon Word"><br><sub>Éditeur façon Word</sub></td>
    <td align="center"><img src="docs/images/04-tableau.png" width="220" alt="Tableau avec cellules choisies"><br><sub>Tableaux, copier-coller de cellules</sub></td>
  </tr>
  <tr>
    <td align="center"><img src="docs/images/05-image.png" width="220" alt="Note avec une image"><br><sub>Images en pleine qualité</sub></td>
    <td align="center"><img src="docs/images/07-protection.png" width="220" alt="Déverrouillage d'un dossier protégé"><br><sub>Notes chiffrées (AES-256)</sub></td>
    <td align="center"><img src="docs/images/06-reglages-pc.png" width="220" alt="Réglage de consultation depuis un PC"><br><sub>Consultation depuis un PC</sub></td>
  </tr>
</table>

<p align="center"><img src="docs/images/08-navigateur-pc.png" width="760" alt="L'interface web de 36Note dans le navigateur d'un PC"><br><sub>Les mêmes notes dans le navigateur du PC</sub></p>

<sub>Les notes, dossiers et images des captures sont fictifs ; les captures sont dessinées depuis
le code (`CapturesPresentationTest`).</sub>

## 36Note pour Windows

<p align="center"><img src="windows/docs/captures/vue-complete.png" width="760" alt="36Note pour Windows : portefeuille Maison, sections Cuisine, Travaux et Voyages, page Tarte aux pommes"><br><sub>36Note pour Windows : la vue complète (notes fictives)</sub></p>

Une application Windows écrite entièrement en Rust, sans navigateur ni serveur :

- **deux vues** : la vue complète (portefeuilles, sections, pages, ruban façon Word, tableaux,
  images redimensionnables) et les **notes rapides** en onglets, façon bloc-notes ;
- **synchronisation avec le téléphone** (Android **1.26** ou plus récent) : toute la base, dans les
  deux sens, par câble USB par défaut ; les notes protégées restent chiffrées pendant le transfert ;
  les conflits se tranchent à l'écran ;
- **connecteur IA local** (MCP) pour que vos assistants IA lisent et écrivent vos notes, avec
  journal et annulation ;
- 27 thèmes rangés par catégorie, avec une teinte au choix ; zoom par crans ; dossier des notes
  au choix ; onglets qu'on déplace à la souris.

Installation : téléchargez `36Note-Setup-0.1.8.exe` depuis la
[page de version `windows-v0.1.8`](https://github.com/36txXnxTrGXgSH/36Note/releases/tag/windows-v0.1.8)
et lancez-le ; ou prenez `36Note-Portable-0.1.8.exe`, la version portable en un seul fichier,
qui garde vos notes à côté d'elle (clé USB). Tout le détail : [`windows/README.md`](windows/README.md).

## Installer

1. Téléchargez l'APK depuis la [dernière version publiée](https://github.com/36txXnxTrGXgSH/36Note/releases/latest).
2. Ouvrez-le sur votre téléphone (Android 8.0 ou plus récent) ; Android demande d'autoriser
   l'installation depuis cette source.
3. Pour mettre à jour, installez la nouvelle version par-dessus : vos notes sont conservées.

L'APK publié est signé par le certificat suivant ; une mise à jour signée par un autre certificat
serait refusée par Android :

```
SHA-256 : b5:aa:37:21:13:13:ce:c3:47:ea:1c:18:bb:ee:fd:aa:71:b6:0e:b8:06:1d:cb:d9:8c:ea:66:92:a7:ca:66:19
```

Vérification : `apksigner verify --print-certs 36Note-X.Y.apk`.

Projet **36Note** · package `com.note36.app` · Kotlin + Jetpack Compose (Material 3) · aucune
bibliothèque réseau, aucun traceur.

---

## Fonctionnalités

| Demande | Réalisation |
|---|---|
| Bloc-notes | Écran d'accueil listant dossiers et notes, éditeur de note complet |
| Dossiers de notes | Dossiers imbriqués à volonté, fil d'Ariane pour naviguer |
| Ajouter / supprimer | Bouton « Créer » (dossier, note, versions temporaires) ; suppression par appui long → *Supprimer* |
| Changer la couleur | 29 couleurs applicables à chaque dossier, chaque note et chaque portion de texte — teintes douces, néons, et le **blanc** pour le thème sombre |
| Mot de passe optionnel | Protection par élément : contenu chiffré **AES-256-GCM**, clé dérivée du mot de passe (PBKDF2-HMAC-SHA256, 120 000 itérations) ; déverrouillage biométrique optionnel via le Keystore matériel |
| Reconnaissance et ouverture des liens | URL, `www.`, e-mails et numéros de téléphone détectés automatiquement et cliquables en mode lecture ; la section « Liens détectés » ne liste que les adresses web. Numéro = chiffres séparés au plus par un espace, point ou tiret, 9 chiffres minimum, jamais collé à « / » (les périodes « 2018 - 01/2024 » ne sont pas des numéros) |
| Mode sombre | Clair / Sombre / Système, plus couleurs dynamiques Android 12+ |
| Listes à puces et numérotées | Blocs dédiés : une ligne = un élément |
| Tableaux | Choix du nombre de lignes/colonnes à la création ; **toucher une cellule ouvre l'édition** ; en édition, un **« + » sur chaque séparation** insère une ligne (marge de gauche) ou une colonne (bandeau du haut) à cet endroit, un ✕ supprime — sur le téléphone comme dans le navigateur du PC |
| Note dans le même espace que les dossiers | Notes et dossiers cohabitent dans chaque niveau |
| Notes temporaires | Durée personnalisable en heures, jours ou mois ; suppression automatique à l'expiration |
| Partage multi-appareils | **Markdown (.md)** universel (Windows, macOS, Linux, Android), **Google Keep** (texte mis en forme : puces, numérotation, tableaux alignés) et **.36note** (JSON complet : arborescence, couleurs, tableaux, notes chiffrées) réimportable dans 36Note |
| Déplacer un élément | Appui long → « Déplacer vers un dossier », avec re-chiffrement automatique selon la destination |
| Contenu d'un dossier | Chaque carte de dossier affiche le nombre de notes et de sous-dossiers qu'il contient |
| Annuler / rétablir | Historique d'édition par note, les frappes rapprochées formant une seule étape |
| Couleur et taille du texte | Barre de mise en forme en bas de l'éditeur — couleurs, tailles et, depuis la 1.14, **gras, italique, souligné, barré** (bascule « traitement de texte » : appliqué si la portion ne l'est pas entièrement, retiré sinon ; Ctrl+B/I/U dans le navigateur) — appliquée à la sélection — dans les paragraphes, les listes **et les cellules de tableau**. Sans sélection, une couleur s'applique au bloc entier, tandis qu'« Effacer le style » ne retire que la mise en forme sous le curseur |
| Organisation | Tri récent / ancien / alphabétique / manuel ; dossiers toujours en premier |
| CSV | Import d'un `.csv` transformé en tableau, export `.csv` proposé dès qu'une note contient un tableau |
| Sauvegarde et transfert | Export de toute la base ou d'une sélection vers un fichier, import avec choix de ce que l'on ajoute ; à chemin identique, la version la plus récente l'emporte et les dossiers fusionnent |
| Formats Word (1.16) | Surligneur, exposant/indice, taille en points, alignement des paragraphes ; images redimensionnées par leurs quatre coins dans toutes les vues |
| **Vue « Word »** (1.15, téléphone et navigateur) | Téléphone : ruban défilant, page sans cadres avec marge de numéros de ligne, puces dans la marge, ligne du curseur surlignée, barre d'état, page sombre / chasse fixe, tableaux et images insérés sous la ligne du curseur (`PageWord.kt`, `VueWord.kt`). Navigateur : page continue avec ruban (presse-papiers, police, paragraphe, édition, insertion, affichage), numéros de ligne et barre d'état façon Notepad, mode nuit, chasse fixe. **Seule vue d'édition depuis la 1.17** (vue blocs retirée). Voir `docs/PONT-WEB.md` |
| **Résolution d'origine** (1.24) | Images gardées telles quelles (JPEG/PNG/WEBP/GIF ≤ 16 Mo), métadonnées EXIF retirées d'un JPEG sans réencodage ; plus de réduction à 2048 px |
| **Images entières, une taille par écran** (1.22, 1.23) | Automatique : image entière, pleine largeur plafonnée à 75 % de la hauteur de l'écran et à la taille d'origine. Taille choisie propre au téléphone (`largeurTelephone`) et au navigateur (`largeurPc`), jusqu'à la taille d'origine (défilement de côté) |
| **Coller une image** (1.20) | Navigateur : Ctrl+V d'une capture ou d'une image copiée l'insère sous la ligne du curseur (sauf si du texte l'accompagne) |
| **Copier des cellules** (1.19) | Téléphone : double appui sur une cellule puis glisser, bandeau Copier / Coller / Tout. Navigateur : Ctrl+C / Ctrl+A / « ⧉ Copier ». Texte tabulé + `<table>` HTML (`CopieTableau.kt`) ; recollé dans une note, redevient un tableau. Navigateur : ▲ ▼ pour déplacer tableaux et images |
| **Images alignées et pivotées** (1.17) | Image à gauche, au centre ou à droite ; rotation d'un quart de tour (appui long sur le téléphone, ↺ ↻ dans le navigateur, `POST /api/image-pivoter`) ; orientation EXIF appliquée à l'import ; plus de légende. Listes : numérotation continue, puce qui suit l'alignement ; effacer en début de ligne remonte (`PageWord.fusionnerAvecPrecedent`) |
| Tableaux dans le navigateur (1.13) | Glisser la souris choisit plusieurs cellules (Maj+clic étend) ; couleur/taille sur les cellules entières, ou sur une portion du texte d'une cellule ouverte. Coller depuis Excel ou une page web garde la forme (une cellule par cellule, tableau agrandi au besoin) et la couleur du texte, ramenée à la teinte la plus proche de la palette |
| Tri d'un tableau | Appui sur un titre de colonne : tri alphabétique français ou numérique, croissant puis décroissant |
| Grands tableaux | Au-delà de 20 lignes, seules les lignes visibles sont construites : un CSV de plusieurs centaines de lignes reste fluide |
| Réorganisation au doigt | Bouton de la barre du haut : maintenir une ligne appuyée et la faire glisser |
| Rappel avant expiration | Notification 1 h avant la disparition d'une note temporaire (option) |
| **Accès depuis un PC** | Interface web servie par le téléphone : lire, modifier, créer, supprimer depuis le navigateur d'un PC, sur le Wi-Fi **ou par câble USB / Bluetooth**. Liens cliquables, couleurs et tailles de texte, images — comme dans l'application. Appairage par code à 6 chiffres, jeton de session, extinction automatique. Voir `docs/PONT-WEB.md` |
| **Synchronisation avec 36Note pour Windows** (1.26) | Toute la base échangée avec le PC, élément par élément selon son empreinte ; notes protégées toujours transmises chiffrées. Par câble USB par défaut, Wi-Fi ou Bluetooth seulement sur réglage, jeton d'appairage obligatoire. Voir `docs/PONT-WEB.md` |
| **Menu « Styles »** (1.27) | Dans le ruban de la page, sur le téléphone comme dans le navigateur, avec les mêmes entrées que 36Note pour Windows : code en ligne, machine à écrire, surligneur, petit, majuscules (à l'affichage seulement), chapeau, bloc de code (chasse fixe, sans retour à la ligne, défilement de côté) et « Effacer les styles ». Entrées dessinées dans leur style, cochées quand il est posé, second appui pour le retirer ; raccourcis Ctrl+Maj+E/M/H/,/U/P/C et Ctrl+Espace dans le navigateur. Export/import Markdown (`` `code` ``, blocs ```` ``` ````) et HTML (`<code>`, `<tt>`, `<pre>`) |
| **Images dans les cellules** (1.27) | Une ou plusieurs images sous le texte d'une cellule de tableau, comme 36Note pour Windows (décision D-064, champ `cellImages`). Téléphone : choisir la cellule (double appui), « Image » (galerie, fichiers) ou « Coller » si le presse-papiers tient une image ; toucher l'image la choisit, ses coins la redimensionnent, sa croix la supprime, appui long pour pivoter ou revenir à la taille automatique. Navigateur : Ctrl+V d'une image dans une cellule ouverte ou choisie, bouton « 🖼 Image » du tableau, coins et croix, Ctrl+Z. Taille automatique = taille d'origine bornée à la largeur de la colonne ; fichier chiffré avec sa propre clé, jamais réduit. Les images suivent leur cellule (insertion, suppression, tri, copie de cellules sur le téléphone) |
| **Nouveautés à la mise à jour** | Une fenêtre au premier lancement d'une version fraîchement installée récapitule ce qui a changé. Jamais à la première installation ; rouvrable depuis les réglages, qui déroulent tout l'historique |
| **Images** | Bloc **Image** au même titre que Paragraphe, Liste et Tableau. Ajoutables depuis le téléphone **comme depuis le navigateur**, redimensionnables au doigt des deux côtés. Chiffrées avec leur propre clé, transportées par l'export `.36note` |
| **Partager vers 36Note** | Depuis n'importe quelle application (article, vidéo YouTube, tweet, image…) : 36Note demande **dans quelle note ajouter**, et pose le contenu **à la suite** sans rien effacer — ou crée une note. Aperçu du lien (image, titre, site, « ▶ Vidéo ») et adresse source. Les notes utilisées apparaissent directement dans le menu de partage (Android 10+), jamais les notes protégées |
| **Widget de bureau** | Une note affichée sur l'écran d'accueil, redimensionnable de 3×3 à 5×8 cases, mise à jour en direct. Toucher une ligne ouvre une fenêtre d'édition posée par-dessus le bureau |
| Microsoft OneNote | Export **HTML** (titres, listes, tableaux conservés) et import des exports OneNote : `.docx`, `.mht` / `.mhtml`, `.html` |

Bonus : recherche, épinglage, affichage grille ou liste, sauvegarde locale automatique.

## Recevoir une note `.36note`

Trois chemins possibles côté destinataire (36Note doit être installé) :

1. **Ouvrir la pièce jointe** reçue par mail ou messagerie : Android propose « Ouvrir dans 36Note ».
2. **Partager vers 36Note** depuis l'application qui contient le fichier : l'écran de partage
   reconnaît une sauvegarde ou un document et le transmet à l'import.
3. **Bouton d'import** dans la barre du haut de 36Note, puis choisir le fichier.

Les fichiers `.md`, `.txt`, `.html`, `.mht` (page web OneNote), `.docx` (Word / export OneNote)
et le texte copié depuis Google Keep sont également reconnus : titres, paragraphes, puces,
listes numérotées et tableaux sont reconstitués.

## Échanger avec Microsoft OneNote

**Vers OneNote** : appui long sur une note ou un dossier → *Exporter vers OneNote (.html)*
(également dans le menu de partage de l'éditeur). Ouvrez le fichier dans OneNote pour Windows
ou le navigateur, puis copiez-collez la page : titres, listes et tableaux sont conservés.

**Depuis OneNote** : dans OneNote pour Windows, *Fichier → Exporter* la page ou la section
au format **Document Word (.docx)** ou **Page web à fichier unique (.mht)**, puis ouvrez ou
partagez ce fichier vers 36Note. Le texte, les listes à puces, les listes numérotées et les
tableaux sont convertis en blocs 36Note.

---

## Partager vers 36Note depuis une autre application

Bouton *Partager* d'un article, d'une vidéo, d'un tweet, d'une image → **36Note** :

1. l'écran **« Ajouter à une note »** montre ce qui va être ajouté, puis la liste des notes
   (épinglées et récentes d'abord, recherche par titre) et **Nouvelle note** en tête ;
2. le contenu est ajouté **à la suite** de la note choisie : rien n'est remplacé, sauf une note
   neuve qui ne contenait qu'une ligne vide ;
3. tout le texte (titre utile, texte partagé, `Source : adresse` si elle n'y figurait pas) tient
   dans **un seul paragraphe**. Sans aperçu, il rejoint le **dernier paragraphe** de la note
   s'il la termine : les partages s'y accumulent, une ligne chacun ;
4. une fois la note choisie — ou directement pour une cible de partage directe — une **fenêtre
   demande « Ajouter l'aperçu du lien ? »**, à chaque partage de lien. Oui : l'image de l'article
   ou la vignette de la vidéo vient en bloc Image, **sans légende**, suivie du paragraphe de
   texte. Non : texte et lien seulement, aucune connexion. *Réglages → Proposer l'aperçu*
   désactivé : plus de question, jamais d'aperçu.

**Notes protégées (1.12)** : elles se choisissent comme les autres. L'écran demande le mot de
passe de la note — ou du dossier protégé qui la contient — ou l'empreinte si elle est configurée
pour elle ; le contenu est ajouté chiffré, puis le coffre est **aussitôt refermé** (et aussi si
l'on quitte l'écran). Un coffre déjà ouvert dans 36Note avant le partage reste ouvert.

### Ce qu'une application ne peut pas faire
**Se placer d'office dans les favoris du menu de partage.** Ce rang appartient à l'utilisateur et
au système. Deux leviers réels :
- *appui long sur 36Note dans le menu de partage → Épingler* : 36Note reste en tête partout ;
- les **cibles de partage directes** (Android 10+) : chaque note où l'on a partagé apparaît dans la
  rangée du haut (« 36Note · Liens »), et un appui y dépose le contenu sans passer par la liste.
  Les notes protégées n'y figurent jamais — leur titre serait lisible hors de 36Note — et en sont
  retirées dès qu'elles le deviennent ou sont supprimées.

### ⚠️ L'aperçu est la seule connexion sortante de 36Note
Récupérer l'image d'un lien oblige à interroger le site : il apprend que la page a été consultée.
L'interrupteur est dans l'écran de partage et dans *Réglages → Partage*, retenu d'une fois sur
l'autre. Garde-fous (`ApercuLien.kt`) : seul le site du lien et l'hébergeur de son image sont
contactés, jamais un service d'aperçus tiers ; adresses locales / privées refusées **à chaque
redirection** ; page lue jusqu'à `</head>` (512 Ko max), image 10 Mo max, délais courts ;
identité honnête (« 36Note »). **X (Twitter) refuse souvent ses aperçus** aux robots non
approuvés : un tweet donne alors le texte et le lien sans image. Et quand il répond, un tweet
sans photo annonce la **photo de profil** de l'auteur (ou le logo de X) : pour X, seules les images
de message de `pbs.twimg.com` (`/media/`, vignettes de vidéo, cartes) sont retenues
(`ApercuLien.imagePertinente`). Aucun titre de page n'est ajouté au texte (1.10).

**Depuis la 1.11, un tweet passe d'abord par `cdn.syndication.twimg.com/tweet-result`** — le
service d'X qu'utilisent les tweets intégrés : du JSON qui nomme les photos (`mediaDetails`,
`original_info`) et les cartes. Sans le paramètre `token`, il répond parfois `{}` ; le jeton est
`((id / 1e15) × π).toString(36)` sans zéros ni point, recalculé à l'identique de V8
(`ApercuLien.enBase36`, vérifié contre Node). La page du tweet ne sert plus que de secours.
**Toute image d'aperçu de moins de 300 × 300 px est écartée** (dimensions réelles lues après
téléchargement, dimensions annoncées vérifiées avant). Journal : `adb logcat -s 36NoteApercu`. YouTube a un secours : sa
vignette publique.

## Les images dans les notes

Dans l'éditeur, le bouton **+** propose désormais **Image** à côté de Paragraphe, Liste et
Tableau. Le sélecteur de photos du système s'ouvre — il **ne demande aucune permission** :
36Note ne reçoit que l'image choisie, jamais l'accès à la galerie. Une légende facultative
peut l'accompagner.

Depuis le navigateur, le bouton **Image +** fait la même chose. Le navigateur réduit la photo
avant de l'envoyer : une photo de téléphone dépasserait sinon la taille de requête acceptée par
le pont.

### Redimensionner

Une **poignée** sous l'image se fait glisser au doigt, de 15 % à 100 % de la largeur, sur le
téléphone comme dans le navigateur. Un bouton *Pleine largeur* remet tout d'un geste.

C'est une **taille d'affichage**, pas un redimensionnement du fichier : réduire une image ne
dégrade jamais la photo, et remettre la poignée à droite retrouve la pleine résolution. La
valeur voyage dans le `.36note` et se retrouve identique après restauration.

Les photos sont réduites à 2048 pixels de côté et réencodées en JPEG : une photo de téléphone
pèse couramment plusieurs mégaoctets, et la garder telle quelle rendrait les sauvegardes
intransportables pour un affichage qui ne dépassera jamais la largeur d'un écran.

### Où elles vivent, et comment elles sont protégées

Chaque image est un fichier à part, dans le stockage privé de l'application, **chiffré en
AES-256 avec une clé qui lui est propre**. Cette clé est rangée dans le bloc de la note — donc
elle-même chiffrée quand la note est protégée. Trois conséquences :

- une note protégée protège ses images sans traitement particulier ;
- déplacer une note d'un coffre à un autre ne rechiffre aucune image ;
- l'export `.36note` transporte les fichiers **tels quels, chiffrés** : la sauvegarde d'un
  coffre reste illisible sans le mot de passe, images comprises.

### Exports

| Format | Images |
|---|---|
| `.36note` | **Transportées** — c'est le format de sauvegarde complet |
| Markdown, Google Keep, HTML/OneNote | Un marqueur avec la légende. Ces formats ne transportent pas de fichiers, et un lien vers une image absente donnerait une image cassée chez le lecteur |

## Une note sur le bureau : le widget

Appui long sur le bureau → **Widgets** → 36Note → poser « Note 36Note ». L'application demande
alors **quelle note afficher** ; on peut en poser autant qu'on veut, chacune sur une note
différente.

Le widget se **redimensionne** en le maintenant appuyé puis en tirant ses poignées : de 3×3 à 5×8
cases. Android ne permet pas de proposer une liste de formats fixes — il déclare un minimum, un
maximum, et laisse étirer entre les deux — ce qui couvre d'un coup 3×3, 3×4 … 5×8 et s'adapte aux
lanceurs dont la grille n'a pas le même nombre de colonnes. Le contenu **défile** quand la note
dépasse la hauteur posée.

### Éditer depuis le bureau

**Un widget Android ne peut pas contenir de champ de saisie.** Les widgets sont dessinés par le
lanceur à travers des `RemoteViews`, qui n'acceptent qu'une liste fermée de vues — `EditText`
n'en fait pas partie. C'est une limite de la plateforme, pas de 36Note, et rien ne la contourne.

Ce que fait 36Note à la place :

- **Toucher une ligne** ouvre une petite fenêtre d'édition **posée par-dessus le bureau**, qui
  reste visible derrière. On corrige, ça s'enregistre au fil de la frappe, on ferme d'un geste.
- **Le bouton +** ajoute une ligne à la fin. Dans une liste à puces, elle devient une puce de
  plus ; le champ se vide après chaque validation, pour enchaîner « pain », « lait », « café »
  sans quitter l'écran d'accueil.
- **Le titre, ou l'icône ↗**, ouvrent 36Note sur la note — pour tout ce que le bureau ne sait pas
  faire : tableaux, couleurs, tailles de texte, déverrouillage.

### Temps réel

Le widget se met à jour dès que la note change, **quelle que soit la provenance** : l'éditeur du
téléphone, la fenêtre d'édition du bureau, ou le navigateur d'un PC par le pont web. En écrivant
depuis la fenêtre du bureau, on voit le widget se mettre à jour derrière elle.

### Notes protégées

Même règle que pour le pont web, et pour la même raison — le bureau est dessiné par le lanceur,
c'est-à-dire par une autre application : **une note protégée et verrouillée n'affiche pas une
seule ligne**. Le widget montre un cadenas et renvoie vers 36Note. Elle redevient lisible dès
qu'on l'ouvre sur le téléphone, et disparaît du bureau dès qu'on la referme. Après un
redémarrage du téléphone, aucune clé n'est en mémoire : tout ce qui est protégé est donc
refermé d'office.

Une **ligne de tableau** ne s'édite pas depuis le bureau : deviner un découpage en colonnes à
partir de texte libre détruirait le tableau. Le clic ouvre l'application.

## Consulter ses notes depuis un PC

**Réglages → Consulter depuis un PC → Ouvrir l'accès depuis un PC.** Le téléphone affiche une ou
plusieurs adresses et un code à six chiffres ; on tape l'adresse dans le navigateur du PC, puis le
code. Rien à installer sur le PC, et aucune note ne part vers Internet : le serveur tourne sur le
téléphone, et il n'établit jamais de connexion — il en reçoit.

Depuis le navigateur : parcourir les dossiers, ouvrir et modifier une note (paragraphes, listes à
puces, listes numérotées, tableaux), créer, renommer, supprimer, rechercher, copier une note en
Markdown. La mise en forme posée sur le téléphone — couleurs, tailles — traverse l'aller-retour
sans perte, même quand on corrige le texte depuis le PC.

### Ce que le navigateur affiche comme l'application

- **Liens cliquables** : adresses web, `www.`, e-mails et numéros de téléphone sont repérés dans
  le texte et deviennent des liens, comme sur le téléphone.
- **Couleurs et tailles** : une barre de mise en forme applique la couleur ou la taille à la
  sélection. Le calcul des portions reste sur le téléphone — c'est le même code que l'éditeur
  mobile, donc le même résultat aux mêmes caractères.
- **Images** : affichées, ajoutables (**Image +**), redimensionnables à la poignée, avec leur
  légende modifiable.

Un bloc s'affiche **rendu** par défaut et devient un champ de saisie au clic : un champ de texte
ne sait afficher ni couleur, ni lien cliquable, et montrer le rendu par défaut donne les deux.

### Depuis un PC qui n'est pas sur le même Wi-Fi

Le pont écoute sur **toutes** les liaisons du téléphone, et les adresses correspondantes sont
listées à l'écran, étiquetées. Deux façons d'atteindre un PC d'entreprise :

1. **Câble USB** — Paramètres Android → Partage de connexion → *Via USB*. L'adresse « Câble USB »
   apparaît alors dans 36Note. Le plus rapide, et le plus sûr : la liaison est point à point.
2. **Bluetooth** — appairer les deux appareils, Partage de connexion → *Via Bluetooth*, puis, sur
   le PC, rejoindre le réseau personnel du téléphone. L'adresse « Bluetooth » apparaît dans
   36Note. Le débit suffit largement à du texte.

Un navigateur ne sait pas parler Bluetooth directement : il lui faut une adresse IP, et c'est
exactement ce que fournit le partage de connexion Bluetooth (réseau personnel, ou *PAN*). Certains
PC d'entreprise interdisent l'un comme l'autre — cela se règle dans leur politique, pas dans
36Note.

### Ce qu'il faut savoir avant d'ouvrir le pont

- **La liaison n'est pas chiffrée.** Sur un Wi-Fi partagé, une autre machine du réseau peut lire
  ce qui circule. En câble USB ou en Bluetooth, personne d'autre ne se trouve sur la liaison.
  Le choix est assumé : un HTTPS auto-signé impose un avertissement à chaque navigateur, et un
  Chrome géré par une entreprise peut interdire de passer outre — ce qui condamnerait justement
  l'accès depuis un PC d'entreprise.
- **Les notes protégées n'apparaissent en clair que si elles sont déjà ouvertes sur le
  téléphone.** Le mot de passe ne traverse jamais le réseau, et le PC ne peut ni le saisir, ni
  poser un verrou, ni en retirer un. Une note verrouillée montre son titre et rien d'autre.
- **Tant que le pont est ouvert, quitter l'application ne reverrouille plus** les éléments
  protégés : sinon poser le téléphone couperait aussitôt le PC. Couper le pont referme tout, et
  une notification permanente signale qu'il est ouvert.
- Le pont **ne démarre jamais tout seul** — ni au démarrage du téléphone, ni à l'ouverture de
  l'application — et **s'éteint après trente minutes** sans requête. Les autorisations accordées
  aux navigateurs meurent avec lui.
- Un réglage sépare la lecture de l'écriture : « Autoriser la modification depuis le PC ».
- En cas de problème : `http://<adresse>:8037/diagnostic` affiche, sans une ligne de JavaScript,
  ce que le téléphone reçoit réellement.

Le pont écoute sur le **port 8037** (36Messages occupe déjà 8036 : deux serveurs sur la même prise
et le second échoue).

Les adresses du pont forment aussi une **API d'automatisation** versionnée (jeton en en-tête,
JSON), utilisée par le connecteur IA de 36Note pour Windows : voir
[`docs/API-AUTOMATISATION.md`](docs/API-AUTOMATISATION.md).

## Sauvegarder sur le téléphone

**Réglages → Sauvegarde et transfert** propose deux gestes distincts :

- **Partager** — ouvre le sélecteur de partage (messagerie, cloud, e-mail) ;
- **Enregistrer dans un dossier…** — ouvre le sélecteur du système, où l'on choisit
  l'emplacement **et** le nom du fichier : Documents, Téléchargements, une carte SD, un dossier
  synchronisé.

Chacun fonctionne sur **toute la base** ou sur une **sélection**. Aucune permission de stockage
n'est demandée : le système remet à l'application une autorisation d'écriture pour ce fichier-là
seulement, et 36Note n'obtient aucun droit permanent sur le disque.

## Ouvrir le projet

1. Android Studio (Ladybug ou plus récent) → **Open** → dossier du projet.
2. Laisser Gradle se synchroniser. **JDK 17 ou 21 requis** : Gradle 8.9 et AGP 8.7 ne savent
   pas encore compiler avec un JDK 25, que livrent les versions récentes d'Android Studio
   (*Settings → Build → Build Tools → Gradle → Gradle JDK*).
3. **Run ▶** sur un appareil ou un émulateur Android 8.0 (API 26) ou plus récent.

En ligne de commande :

```bash
export ANDROID_HOME=/chemin/vers/Android/Sdk
./gradlew assembleDebug        # APK dans app/build/outputs/apk/debug/
./gradlew installDebug         # installe sur l'appareil connecté
./gradlew testDebugUnitTest    # 288 tests (Robolectric)
```

Le test de bout en bout du pont web pilote un vrai Chromium par Playwright. Node et Playwright ne
sont pas des dépendances du projet : sans eux, ce test **s'abstient en le disant**. Pour le faire
tourner, indiquer où ils se trouvent :

```bash
NODE_BIN=/chemin/vers/node PONTWEB_MODULES=/chemin/vers/node_modules ./gradlew testDebugUnitTest
```

### Version signée

`app/build.gradle.kts` lit la clé de signature dans un fichier `keystore.properties` placé à la
racine du projet :

```properties
storeFile=keystore/36note-release.jks
storePassword=…
keyAlias=36note
keyPassword=…
```

Le chemin est résolu depuis la racine du projet ; un chemin absolu fonctionne aussi. Ce fichier
et le keystore sont exclus du dépôt (`.gitignore`) et des archives de sources. **En leur absence,
la compilation fonctionne toujours** : `assembleRelease` produit alors un APK non signé, donc non
installable.

Créer la clé, une fois pour toutes :

```bash
keytool -genkeypair -v -keystore keystore/36note-release.jks -storetype PKCS12 -alias 36note -keyalg RSA -keysize 4096 -validity 10000 -dname "CN=36Note, O=36Note, C=FR"
```

Puis `./gradlew assembleRelease` produit `app/build/outputs/apk/release/app-release.apk`,
signé et prêt à installer. Vérification :

```bash
apksigner verify --print-certs app/build/outputs/apk/release/app-release.apk
```

**Gardez une copie du keystore hors de votre poste** : sans lui, plus aucune mise à jour ne
s'installe par-dessus l'application déjà installée.

---

## ⚠️ À faire à chaque livraison

Trois gestes, dans cet ordre, et le troisième est vérifié par les tests :

1. incrémenter **`versionCode` et `versionName`** dans `app/build.gradle.kts` ;
2. mettre à jour ce README si le comportement change ;
3. **ajouter une entrée dans `data/Changelog.kt`** — c'est elle que l'application affiche au
   premier lancement de la nouvelle version.

`ChangelogTest` échoue si la version construite n'a pas son entrée. C'est volontaire : l'oubli
ne produirait sinon aucune erreur, l'application se contenterait de n'annoncer aucune nouveauté,
et personne ne s'en apercevrait avant que l'utilisateur ne le signale.

## Architecture

```
app/src/main/java/com/note36/app/
├── Note36App.kt              Application : dépôt + préférences
├── MainActivity.kt           Activité unique (FragmentActivity, requis par la biométrie)
├── data/
│   ├── Models.kt             Item (dossier|note), Block, TableData, LockInfo, format .36note
│   ├── NotesRepository.kt    Stockage JSON privé, écriture différée, purge des expirés
│   ├── Crypto.kt             PBKDF2 + AES/GCM + enveloppe Keystore biométrique
│   ├── Settings.kt           Thème, couleurs dynamiques, grille/liste
│   ├── TextStyles.kt         Couleurs et tailles suivant le texte modifié
│   ├── ImageStore.kt         Images : un fichier chiffré par image, une clé par image
│   ├── Changelog.kt          Ce qui a changé, version par version — À TENIR À JOUR
│   ├── NoteAccess.kt         Clés ouvertes et contenu déchiffré, à l'échelle de l'application
│   ├── Coffres.kt            Règle unique des coffres (import et synchro) : rien en clair dans un coffre
│   ├── FolderStats.kt        Comptage des notes par dossier
│   └── exchange/             Formats d'échange, isolés du modèle
│       ├── Exporter.kt       Markdown, Google Keep, .36note, partage via FileProvider
│       ├── ImportRouter.kt   Choix du lecteur selon le contenu reçu
│       ├── DocumentMerge.kt  Fusion d'une sauvegarde avec les notes présentes
│       ├── HtmlSupport.kt    Export HTML et extraction des fichiers .mht
│       ├── HtmlImporter.kt   Pages HTML / OneNote vers blocs
│       ├── DocxImporter.kt   Documents Word (export OneNote)
│       ├── MarkdownImporter.kt
│       └── CsvSupport.kt
├── widget/                   Widget de bureau (voir docs/WIDGET.md)
│   ├── WidgetContent.kt      Projection d'une note en lignes, et réécriture — logique pure
│   ├── NoteWidgetProvider.kt Construction du RemoteViews, clics, gabarit de la liste
│   ├── NoteWidgetService.kt  Alimente la liste défilante
│   ├── WidgetConfigActivity.kt  Choix de la note à la pose
│   ├── QuickEditActivity.kt  Fenêtre d'édition posée par-dessus le bureau
│   ├── WidgetPrefs.kt        Quelle note pour quel widget, et le ménage
│   └── WidgetUpdater.kt      Rafraîchissement
├── web/                      Pont web — consultation depuis un PC (voir docs/PONT-WEB.md)
│   ├── HttpServer.kt         HTTP/1.1 écrit à la main, sans dépendance
│   ├── Pairing.kt            Code à 6 chiffres → jeton de 32 octets
│   ├── WebRouter.kt          Autorisation : le seul chemin vers les notes
│   ├── WebApi.kt             Points d'entrée, et la frontière sur les notes protégées
│   ├── WebBridge.kt          État publié, adresses (Wi-Fi / USB / Bluetooth), journal
│   ├── WebBridgeService.kt   Service au premier plan, veille, extinction automatique
│   └── Diagnostic.kt         Page de dépannage sans JavaScript
├── ui/
│   ├── NotesViewModel.kt     Navigation, opérations CRUD
│   ├── theme/Theme.kt        Thèmes clair/sombre + palette des couleurs
│   ├── common/               Dialogues, liens cliquables, parcours biométrique
│   ├── browser/              Explorateur : écran, tuiles, menu d'actions, réorganisation
│   ├── editor/               Éditeur : écran, blocs, barre de mise en forme, tableau
│   └── settings/             Écran de réglages, dont la section « Consulter depuis un PC »
└── util/                     Biométrie, durées de vie, rappels d'expiration
```

**Stockage** : un unique fichier JSON dans le stockage privé de l'application
(`filesDir/36note.json`, inaccessible aux autres applications), avec copie de secours.
Les notes protégées y figurent uniquement sous forme chiffrée.

---

## Notes de sécurité

- Les notes ne partent **jamais** dans une sauvegarde automatique : `allowBackup` est désactivé,
  et les règles de sauvegarde comme de transfert d'appareil excluent tout. Le fichier local
  contient les notes non protégées en clair ; le transfert vers un autre téléphone se fait
  explicitement, par l'export `.36note`.
- Le mot de passe fait au moins 8 caractères et n'est **jamais** enregistré : seul un jeton de
  contrôle chiffré permet de le vérifier. Un mot de passe perdu rend le contenu définitivement
  illisible.
- Protéger un dossier chiffre toutes les notes qu'il contient avec la même clé.
- La biométrie enveloppe la clé dans une clé du Keystore exigeant une authentification forte ;
  l'ajout d'une nouvelle empreinte invalide cette enveloppe (le mot de passe reste utilisable).
- Trois façons de refermer un élément protégé :
  1. le bouton *Réglages → Reverrouiller tous les éléments protégés* ;
  2. la fermeture de l'application (automatique) ;
  3. l'option *Réglages → Reverrouiller dès que je quitte la note ou le dossier*, qui s'applique
     à tous les éléments protégés.
  Un élément peut aussi être réglé individuellement (appui long → *Mode de reverrouillage*) ;
  l'option globale des réglages prend le dessus lorsqu'elle est active.
- Ouvrir un lien, un sélecteur de fichiers ou un menu de partage ne déclenche pas le reverrouillage.
- *Réglages → Supprimer toutes les notes et dossiers* efface aussi la copie de secours locale.
- Le nombre d'itérations PBKDF2 est enregistré avec chaque verrou : il peut être relevé pour les
  nouveaux mots de passe sans rendre illisibles les notes déjà protégées (verrous d'origine :
  120 000 itérations ; nouveaux verrous : 210 000).
- Depuis la 1.1, 36Note déclare la permission `INTERNET` : Android l'exige pour **ouvrir une prise
  d'écoute**, même purement locale, sans distinguer « écouter sur le réseau local » de « appeler un
  serveur distant ». Le pont attend des connexions, il n'en établit aucune, et il ne tourne que
  lorsqu'on l'allume à la main. **Depuis la 1.7**, une seule connexion sortante existe : l'aperçu
  d'un lien partagé vers 36Note, désactivable (voir « Partager vers 36Note »).
- Le widget de bureau est dessiné par le lanceur, donc par une autre application : il ne reçoit
  jamais le contenu d'une note verrouillée, et le service qui l'alimente exige la permission
  système `BIND_REMOTEVIEWS`, sans quoi n'importe quelle application pourrait s'y lier. La
  fenêtre d'édition rapide est exclue des applications récentes, où le contenu d'une note
  s'afficherait sinon en aperçu.
- Le pont web ne délivre jamais le contenu d'une note verrouillée et n'accepte aucun mot de passe.
  Tant qu'il est ouvert, les éléments déverrouillés le restent même écran éteint : c'est un
  contournement assumé du reverrouillage automatique, signalé par une notification permanente et
  annulé dès que le pont se coupe. Détail complet dans `docs/PONT-WEB.md`.
- L'APK de test fourni est signé en *debug*, donc **déboguable** : avec un câble USB, les notes
  non protégées y sont lisibles. Pour un usage réel, produisez un APK de release signé
  (`./gradlew assembleRelease`), minifié par R8 — environ 2 Mo au lieu de 18.

## Licence

**Logiciel propriétaire, tous droits réservés** : voir [LICENSE](LICENSE). L'utilisation personnelle et
gratuite des versions publiées est autorisée ; modifier, redistribuer ou vendre l'application ou son code
demande l'accord écrit de l'auteur. Les composants tiers gardent leurs licences : [NOTICE.md](NOTICE.md).

La licence vaut pour les deux applications, Android et Windows (dossier `windows/`).
