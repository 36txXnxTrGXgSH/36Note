# 36Note pour Windows

Le compagnon de bureau de [36Note](../README.md), le bloc-notes chiffré pour Android :
**les mêmes notes sur le PC**, synchronisées avec le téléphone ou par un dossier cloud, dans une
application **100 % Rust natif** (egui), sans Internet.

L'application Android est à la racine de ce même dépôt ; ce dossier `windows/` contient
36Note pour Windows. La synchronisation avec le téléphone demande **36Note Android 1.26** ou
plus récent.

> 🇫🇷 Application en français uniquement. 🤖 Entièrement réalisée avec Claude.

**Version 0.1.0 du 19 décembre 2026.** L'avancement est suivi dans [`backlog/`](backlog/)
(une fiche par fonction) ; les choix sont consignés dans [`docs/DECISIONS.md`](docs/DECISIONS.md),
les versions dans [`CHANGELOG.md`](CHANGELOG.md).

![Vue complète : portefeuille « Maison », section « Cuisine », page « Tarte aux pommes »](docs/captures/vue-complete.png)

## Deux façons d'écrire, les mêmes notes

36Note s'installe avec **deux raccourcis** : « 36Note » ouvre la vue complète, « 36Note Rapide »
les notes rapides. Les deux icônes de la barre de titre font passer de l'une à l'autre ; chacune
retrouve sa taille, sa place et son thème de couleurs.

### Vue complète, façon OneNote

- **Portefeuilles, sections et pages** : les portefeuilles à gauche, les sections en onglets de
  couleur, les pages et sous-pages dans leur colonne (Tab / Maj+Tab pour faire d'une page la
  sous-page de la précédente, ou l'en sortir). Pages triées à la main (glisser), par nom ou par
  date ; épinglées en tête ; 29 couleurs. Ordre et couleurs sont partagés avec le téléphone.
- **Éditeur façon Word**, avec un ruban : gras, italique, souligné, barré, indice et exposant,
  couleur du texte et surligneur, tailles, titres, listes à puces et numérotées, alignements,
  liens cliquables, tableaux (cellules mises en forme d'un coup, ligne d'en-tête, tri par colonne,
  copier-coller de grilles), images (bouton Image, Ctrl+V ou glisser-déposer ; agrandies ou
  rétrécies aux poignées, déplacées à la souris dans le texte, rotation, alignement).
  Copier vers Word ou un courriel garde la mise en forme.
- **Recherche dans toutes les notes** (Ctrl+Maj+F) ; un clic ouvre la page.
- **Protection** d'une page, d'une section ou d'un portefeuille par mot de passe, chiffrée
  exactement comme sur Android (AES-256-GCM) ; un élément rangé dans un portefeuille fermé ne
  montre même pas son nom.

![Éditeur et ruban : page « Lisbonne en 4 jours » avec titres et tableau](docs/captures/editeur-ruban.png)

### Notes rapides, façon Notepad++

- **Onglets dans la barre de titre**, numéros de ligne, interface compacte, sa propre icône.
- Écriture automatique 400 ms après la dernière frappe ; rien ne se perd à la fermeture.
- Rechercher / remplacer, atteindre une ligne, dupliquer, monter ou descendre une ligne, date et
  heure (F5), zoom, retour à la ligne automatique, tableaux simples.
- **Notes temporaires**, effacées d'elles-mêmes à l'échéance choisie, comme sur Android.

![Notes rapides : onglets dans la barre de titre et numéros de ligne](docs/captures/notes-rapides.png)

### Dans les deux vues

- **Corbeille** : une note supprimée se restaure tant que la corbeille n'est pas vidée.
- **Thème et couleurs** (Ctrl+Maj+K) : Sombre, Clair, Nuit bleue ou Sépia, chaque couleur
  réglable, pour chaque vue séparément.
- **Zoom par crans** de 50 à 300 % (Ctrl+molette, Ctrl++ / Ctrl+−), avec une barre de zoom en
  bas de la fenêtre.
- **Importer / Exporter** : sauvegarde `.36note` (la même que sur le téléphone), Markdown et
  texte.
- **Verrouiller tout** referme d'un coup les notes protégées ouvertes ; elles se referment aussi
  après un temps d'inactivité.
- **Nouveautés** de chaque version, montrées une fois après une mise à jour.

## Installer

Téléchargez l'archive `36Note-Windows-0.1.0.zip` dans la page de version `windows-v0.1.0` de
ce dépôt (rubrique *Releases*) : décompressez toute l'archive, puis double-cliquez sur
`installer.bat`. Aucun droit d'administrateur, rien de téléchargé.

- Les programmes vont dans `%LOCALAPPDATA%\Programs\36Note` ; les raccourcis « 36Note » et
  « 36Note Rapide » apparaissent dans le menu Démarrer (`installer.ps1 -Bureau` les met aussi
  sur le bureau).
- **Version portable** : gardez le dossier décompressé où vous voulez et lancez `36note.exe`
  (`creer-raccourcis.ps1` crée les raccourcis vers ce dossier).
- **Mettre à jour** : fermez 36Note, relancez `installer.bat` de la nouvelle archive.
- **Désinstaller** : Paramètres > Applications > Applications installées > 36Note.
- **Vos notes** sont dans le dossier choisi (par défaut `%APPDATA%\36Note`) ; ni la mise à
  jour ni la désinstallation n'y touchent. Les notes protégées y restent chiffrées.
- **Changer le dossier des notes** : Fichier > « Dossier des notes… » (dans les deux vues).
  Un dossier qui a déjà des notes 36Note est utilisé tel quel ; sinon les notes y sont copiées
  et vérifiées, puis 36Note redémarre dessus. L'ancien dossier n'est jamais effacé : il est
  renommé « …ancien-<date> ». Le connecteur IA suit le même choix.
- 36Note n'est **pas signé** : au premier lancement, Windows peut afficher « Windows a protégé
  votre ordinateur » → « Informations complémentaires » → « Exécuter quand même », si l'archive
  vient bien de la page de version (empreintes SHA-256 fournies à côté).

Le détail est dans [`installation/LISEZ-MOI.txt`](installation/LISEZ-MOI.txt), joint à
l'archive.

## Raccourcis clavier

| Raccourci | Action |
|---|---|
| Ctrl+N | Nouvelle note |
| Ctrl+W / Ctrl+Maj+T | Fermer l'onglet / rouvrir l'onglet fermé |
| Ctrl+Tab / Ctrl+Maj+Tab | Onglet suivant / précédent |
| Ctrl+S | Enregistrer maintenant |
| Ctrl+Q | Quitter (attend que tout soit écrit) |
| Ctrl+Z / Ctrl+Y (ou Ctrl+Maj+Z) | Annuler / rétablir |
| Ctrl+X / Ctrl+C / Ctrl+V | Couper / copier / coller |
| Ctrl+Maj+V | Coller sans mise en forme |
| Ctrl+A | Tout sélectionner |
| Ctrl+F / Ctrl+H | Rechercher / remplacer (F3, Maj+F3 : suivant, précédent) |
| Ctrl+Maj+F | Rechercher dans toutes les notes (vue complète) |
| Ctrl+G | Atteindre la ligne |
| F5 | Insérer la date et l'heure |
| Ctrl+D / Ctrl+Maj+L | Dupliquer / supprimer la ligne |
| Alt+↑ / Alt+↓ | Monter / descendre la ligne |
| Ctrl+B / Ctrl+I / Ctrl+Maj+X | Gras / italique / barré |
| Ctrl+U / Ctrl+= / Ctrl+Maj+= | Souligné / indice / exposant (vue complète) |
| Ctrl+L / Ctrl+E / Ctrl+R / Ctrl+J | Aligner à gauche / centrer / à droite / justifier (vue complète) |
| Ctrl+K | Lien |
| Ctrl++ / Ctrl+− / Ctrl+0 | Zoom avant / arrière / 100 % (aussi Ctrl+molette, un cran à la fois, et le curseur de la barre d'état) |
| Ctrl+Maj+K | Thème et couleurs |
| Alt+F, Alt+M, Alt+A | Menus Fichier, Modifier, Affichage (notes rapides) |
| Alt+F, Alt+M, Alt+A, Alt+E | Menu ☰ ouvert sur Fichier, Modifier, Affichage, Aide (vue complète) |
| F6 / Maj+F6 | Panneau suivant / précédent : portefeuilles, sections, pages, page (vue complète) |

Aucun raccourci n'utilise Ctrl+Alt, qui est AltGr sur un clavier français.

## Synchronisation

Toute la base se synchronise ; rien n'est décidé d'après les dates. Une note modifiée des deux
côtés ouvre l'**écran des conflits** : fusionner paragraphe par paragraphe, garder la version du
téléphone, celle du PC, ou les deux. Une note protégée voyage toujours chiffrée.

- **Avec le téléphone**, par le pont de 36Note Android : câble USB (`adb forward`, lancé sur un
  clic si `adb.exe` est trouvé), ou Wi-Fi / Bluetooth si le téléphone l'autorise (réglage
  désactivé par défaut). Appairage par un code à 6 chiffres. Demande **36Note Android 1.26**
  ou plus récent.
- **Par un dossier** (OneDrive, Dropbox, clé USB…) : un fichier par note, tout le dossier
  **chiffré par une phrase de synchronisation** ; deux appareils qui modifient des notes
  différentes ne créent jamais de « copie en conflit » du cloud.

Chaque source de synchro (téléphone, tablette, dossier) porte le nom qu'on lui donne,
renommable ensuite, avec l'état de sa dernière synchronisation dans la colonne « Sources de
synchro ».

La phrase de synchronisation et le jeton du téléphone sont gardés dans le Gestionnaire
d'identification de Windows, effaçables depuis les paramètres.

## Connecteur pour IA locales

`36note-mcp.exe`, livré à côté de l'application, donne à une IA qui tourne sur le PC (Claude
Desktop, LM Studio, un modèle Ollama piloté par un client MCP…) l'accès aux notes par le
**Model Context Protocol** : lister, lire, rechercher, créer, compléter, mettre en forme, ranger,
travailler les tableaux et les notes rapides (19 outils). Le client MCP le lance lui-même ; rien
ne passe par Internet du fait du connecteur.

- Une suppression va toujours à la corbeille ; chaque écriture de l'IA est **journalisée** et
  s'annule depuis « Modifications par l'IA… ».
- Les notes protégées restent fermées à l'IA, sauf option `--autoriser-mot-de-passe`.
- `--cible telephone` sert les notes du téléphone par son pont (sans suppression).

Réglages à coller dans chaque client, options et liste des outils :
[`docs/CONNECTEURS-IA.md`](docs/CONNECTEURS-IA.md) (et `36note-mcp.exe --aide`).

## Compiler

Depuis le dossier `windows/` :

```bash
cargo build --release
```

Donne `target/release/36note.exe` (l'application ; `36note --rapide` ouvre les notes rapides)
et `target/release/36note-mcp.exe` (le connecteur). Il faut Rust stable (édition 2024, voir
`rust-toolchain.toml`) et les outils de compilation MSVC de Visual Studio ; aucune autre
dépendance à installer.

Vérifications du dépôt, vertes à chaque fiche :

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Quatre crates : `note36-core` (format, chiffrement, opérations), `note36-sync`
(synchronisation), `note36-ia` (connecteur MCP) et `note36-app` (interface). L'organisation du
code est décrite dans [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md), les règles de l'équipe
d'agents dans [`docs/AGENTS.md`](docs/AGENTS.md). Les fichiers de 36Note Android sont lus et
écrits à l'identique : des vecteurs de test communs aux deux applications le vérifient
(`tests/vecteurs/`).

## Limites connues

- **Arrêt ou déconnexion de Windows** : la bibliothèque de fenêtres (winit) ne relaie pas la
  demande de fin de session ; l'application n'est donc pas prévenue. Le texte des notes rapides
  est pourtant écrit 400 ms après la dernière frappe, par écriture atomique : au pire, les toutes
  dernières frappes (moins d'une demi-seconde) ou une note en attente d'un choix (modifiée
  ailleurs) peuvent manquer, jamais un fichier abîmé. Fermer l'application normalement (croix,
  Alt+F4, Ctrl+Q) attend toujours que tout soit écrit, ou demande quoi faire (D-033).
- **Synchronisation avec le téléphone** : demande 36Note Android 1.26 ou plus récent. Le
  téléphone n'a pas de corbeille : le connecteur IA n'y propose pas la suppression.
- **Pas de signature de code** : avertissement SmartScreen au premier lancement (voir
  « Installer »).

## Licence

Aucune licence n'est accordée : **tous droits réservés**, code consultable (D-045), comme
36Note Android.
