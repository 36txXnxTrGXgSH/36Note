# Widget de bureau — note de reprise

Une note de 36Note affichée sur l'écran d'accueil, mise à jour en direct, et corrigeable sans
ouvrir l'application. Introduit en **1.3**.

---

## ⚠️ Ce qu'il faut savoir avant de toucher à ce dossier

**Un widget Android ne peut pas contenir de champ de saisie.** Un widget est dessiné par le
processus du **lanceur**, à partir d'un objet `RemoteViews` que nous lui envoyons ; `RemoteViews`
n'accepte qu'une liste fermée de classes de vues, et `EditText` n'en fait pas partie. Ce n'est pas
une limite de 36Note et aucune astuce ne la contourne — ni un `FrameLayout` porteur, ni une vue
personnalisée, ni un `RemoteViews` fabriqué à la main.

Toute l'architecture de ce dossier découle de là :

| Ce qu'on voudrait | Ce qui est possible | Comment |
|---|---|---|
| Taper dans le widget | Taper **par-dessus** le widget | `QuickEditActivity`, fenêtre translucide |
| Contenu long | Contenu **défilant** | `ListView` + `RemoteViewsService` |
| Un clic par ligne | Un **gabarit** + des données par ligne | `setPendingIntentTemplate` / `setOnClickFillInIntent` |
| Le thème de l'application | Des couleurs à part | `values/widget_colors.xml` et `values-night` |

---

## Architecture

```
app/src/main/java/com/note36/app/widget/
├── WidgetContent.kt          projection d'une note en lignes, et réécriture — LOGIQUE PURE
├── NoteWidgetProvider.kt     construction du RemoteViews, clics, gabarit de la liste
├── NoteWidgetService.kt      RemoteViewsService + fabrique : alimente la liste défilante
├── WidgetConfigActivity.kt   choix de la note, à la pose du widget
├── QuickEditActivity.kt      la fenêtre d'édition posée par-dessus le bureau
├── WidgetPrefs.kt            quelle note pour quel widget, et le ménage
└── WidgetUpdater.kt          rafraîchissement

app/src/main/res/layout/      widget_note.xml · widget_ligne.xml
app/src/main/res/xml/         note_widget_info.xml — les tailles
app/src/main/res/values*/     widget_colors.xml — jeu clair et jeu sombre
```

---

## Les tailles

Android ne permet pas de déclarer un **choix** de formats : il déclare une taille par défaut, des
bornes, et laisse l'utilisateur étirer entre les deux. `resizeMode="horizontal|vertical"` couvre
donc d'un coup 3×3, 3×4 … 5×8 — et s'adapte aux lanceurs dont la grille n'a pas le même nombre de
colonnes, ce qu'une liste figée n'aurait pas su faire.

Le **plancher** se calcule par `70 × cases − 30`, qui donne la taille minimale d'une case : 3
cases = 180dp. D'où `minWidth`/`minHeight`/`minResize*` à 180dp — on ne peut pas rétrécir sous
3×3.

Il n'y a **aucun plafond**, et c'est délibéré : voir le piège `maxResize*` plus bas. Le widget
s'étire jusqu'à ce que le lanceur autorise. `targetCellWidth`/`targetCellHeight` (Android 12+)
fixent seulement la taille posée par défaut, 4×4 ; les versions antérieures les ignorent et s'en
tiennent au minimum et au mode de redimensionnement, ce qui suffit.

---

## Les pièges d'un widget, et comment ils sont évités ici

### ⚠️ Une seule vue interdite, et le widget entier ne s'affiche plus
`RemoteViews` n'inflate que les classes annotées `@RemoteView` : LinearLayout, RelativeLayout,
FrameLayout, GridLayout, TextView, ImageView, Button, ImageButton, ProgressBar, ListView,
GridView, ViewFlipper, Chronometer, AnalogClock… **`android.view.View` n'en fait pas partie.**

La 1.3 est sortie avec un `<View>` nu servant de liseré de couleur dans l'en-tête. Résultat sur
le téléphone : un rectangle noir, « Impossible de charger le widget », et rien d'autre —
l'inflation échoue en bloc, un seul élément interdit condamne toute la mise en page. Le message
du lanceur ne nomme pas le coupable ; c'est `InflateException: Error inflating class
android.view.View` dans le journal système. Corrigé en 1.3.1 par un `ImageView`.

`WidgetInflationTest` inflate désormais la mise en page pour de vrai (`RemoteViews.apply`), ce
qui applique le même filtre que le lanceur. Vérifié dans les deux sens : remettre le `<View>`
fait échouer le test.

### ⚠️ `maxResize*` ne se calcule pas avec la formule des tailles minimales
`70 × cases − 30` donne la taille **minimale** d'une case. S'en servir pour poser un plafond
(`maxResizeWidth="320dp"` pour « 5 colonnes ») sous-estime les grilles réelles : sur un téléphone
dont les colonnes font 78dp, cinq colonnes occupent près de 400dp, et le widget refusait de
s'étendre jusqu'au bord — il restait court d'une colonne quoi qu'on fasse. Aucun plafond n'est
donc déclaré depuis la 1.3.1 ; seul le plancher de 3×3 subsiste.

### ⚠️ Distinguer « aucun widget » de « impossible de savoir »
`WidgetPrefs.widgetsVivants` renvoyait un tableau **vide** quand l'interrogation du système
échouait. `nettoyer` efface les entrées sans widget vivant : une interrogation en échec traduite
en « aucun » effaçait donc la configuration de **tous** les widgets d'un coup. Elle renvoie
désormais `null` en cas d'échec, et `nettoyer` s'abstient.

Le ménage a lieu dans `onUpdate`, pas au démarrage de l'application : à cet instant la liste
donnée par le système est fiable, et il n'y a plus de course avec l'écriture d'une configuration.

### `setRemoteAdapter` et les intentions jugées identiques
Android compare les intentions de service par leur action, leurs données et leur type — **pas par
leurs extras**. Deux widgets pointant deux notes différentes recevraient donc la même fabrique, et
afficheraient la même note. D'où l'URI `36note://widget/<id>` posée sur l'intention du service.

### Le gabarit de clic doit être `FLAG_MUTABLE`
Les vues d'une collection ne portent pas de `PendingIntent` propre. On pose un gabarit sur la
liste, chaque ligne y ajoute ses données. Un gabarit déclaré immuable donne un widget dont les
lignes **ne réagissent pas**, sans le moindre message d'erreur. C'est la seule intention mutable
du dossier ; toutes les autres sont `FLAG_IMMUTABLE`.

### `setEmptyView`, sinon une note vide ressemble à une panne
Sans vue de repli, une note vide donne un widget entièrement blanc, indiscernable d'un widget
cassé. La vue de repli dit *pourquoi* c'est vide : note absente, note vide, ou note protégée.

### La configuration doit poser `RESULT_CANCELED` en premier
Un retour arrière pendant le choix de la note laisserait sinon un widget posé sans note associée :
une case morte. Et le résultat doit reporter `EXTRA_APPWIDGET_ID`, faute de quoi le lanceur annule
la pose alors que la configuration a réussi. `WidgetConfigActivity` redessine aussi le widget
elle-même : le premier `onUpdate` après une configuration réussie n'est pas garanti sur toutes les
versions d'Android.

### `onDeleted` n'arrive pas toujours
Lanceur remplacé, restauration de sauvegarde, plantage : l'entrée reste. `WidgetPrefs.nettoyer`
retire ce qui ne correspond plus à un widget vivant — depuis `onUpdate`, pour les raisons dites
plus haut.

### La fenêtre d'édition est exclue des applications récentes
`excludeFromRecents` et `noHistory` : sans eux, le contenu d'une note s'afficherait en aperçu dans
la liste des applications récentes.

---

## Le temps réel, en un seul endroit

`Note36App.suivreLesWidgets` observe **deux** flux et rien d'autre :

- `repository.items` — toute écriture d'une note y aboutit ;
- `access.unlockedIdsFlow` — tout verrouillage y aboutit.

Cela couvre les quatre chemins d'écriture (éditeur du téléphone, fenêtre du bureau, pont web,
purge des notes temporaires) sans que chacun ait à penser aux widgets. Brancher chaque chemin
séparément aurait garanti d'en oublier un.

Le second flux compte autant que le premier : **reverrouiller un coffre doit retirer son contenu
du bureau à l'instant**, pas au prochain changement de texte.

`drop(1)` écarte la valeur initiale que tout `StateFlow` émet à l'abonnement — sans lui, chaque
démarrage du processus redessinerait les widgets pour rien. Le regroupement de 150 ms évite de
redessiner à chaque frappe.

---

## Les notes protégées

La même règle que le pont web, et pour la même raison : le bureau est dessiné par **une autre
application**.

- Une note protégée et verrouillée ne laisse pas passer **une seule ligne**. Le widget montre un
  cadenas et renvoie vers 36Note.
- Elle redevient lisible dès qu'on l'ouvre sur le téléphone, et disparaît du bureau dès qu'on la
  referme — même magasin de clés (`NoteAccess`).
- Après un redémarrage du processus, aucune clé n'est en mémoire : tout ce qui est protégé est
  refermé d'office. Il n'y a rien à programmer pour cela, c'est une conséquence du modèle.
- Le bouton `+` disparaît sur une note verrouillée : il écrirait à l'aveugle dans un contenu
  chiffré.

---

## Ce que le widget refuse d'écrire

- **Une ligne de tableau.** Deviner un découpage en colonnes à partir d'une ligne de texte libre
  détruirait le tableau. Le clic ouvre l'application. `WidgetContent.replaceLine` retourne la
  liste inchangée pour un bloc `TABLE`, en défense de profondeur.
- **Une ligne disparue.** La note a pu changer entre l'affichage du widget et le clic ; plutôt que
  d'écrire au hasard, on ouvre l'application.
- **Une note protégée fermée.** `NoteAccess.stageBlocks` refuse sans clé, comme pour le pont web.

L'identité d'une ligne est le couple **(bloc, rang)**, jamais son texte : deux éléments identiques
dans une liste de courses ne sont pas rares, et se repérer au texte écraserait le mauvais.

La mise en forme suit le texte corrigé (`TextStyles.remap`), exactement comme dans l'éditeur du
téléphone et dans le pont web — un mot coloré depuis l'application ne se retrouve pas décalé
parce qu'on a corrigé une faute depuis le bureau.

---

## Tests

`app/src/test/java/com/note36/app/widget/` — 31 tests.

- **`WidgetContentTest`** (16) : la projection et la réécriture, en logique pure. Affichage des
  puces et des numéros, listes vides, tableaux intacts, bornes, report de la mise en forme, et
  l'identité (bloc, rang) qui permet de corriger le bon élément parmi deux identiques.
- **`WidgetInflationTest`** (4) : la mise en page est-elle **affichable** ? Elle est inflatée par
  `RemoteViews.apply`, comme le ferait le lanceur, et la déclaration de tailles est relue dans la
  ressource. C'est le test qui manquait : les vingt-sept autres vérifiaient ce que le widget
  contient, jamais qu'il peut être affiché.
- **`WidgetSurLeBureauTest`** (11) : la fabrique réellement interrogée sous Robolectric, avec le
  vrai dépôt. Ce qu'elle sert, ce qu'elle refuse de servir, l'écriture chiffrée depuis le bureau,
  et le ménage des widgets retirés.

Ce qu'aucun test JVM ne couvre, et qu'il faut regarder sur le téléphone : le rendu réel dans un
lanceur, le redimensionnement aux différentes tailles, et le clavier de la fenêtre d'édition.

---

## Pistes

- Cocher un élément de liste directement depuis le widget (Android 12+ sait afficher des cases à
  cocher dans un `RemoteViews`).
- Un widget de **création** : un bouton qui ouvre la fenêtre rapide sur une note neuve.
- Choisir la taille du texte du widget dans sa configuration.
