# 36Note pour Windows

Le compagnon de bureau de [36Note](../README.md), le bloc-notes chiffré pour Android :
**les mêmes notes sur le PC**, synchronisées avec le téléphone ou par un dossier cloud, dans une
application **100 % Rust natif** (egui), sans Internet.

L'application Android est à la racine de ce même dépôt ; ce dossier `windows/` contient
36Note pour Windows. La synchronisation avec le téléphone demande **36Note Android 1.26** ou
plus récent.

> 🇫🇷 Application en français uniquement. 🤖 Entièrement réalisée avec Claude.

**Version 0.1.8 du 31 décembre 2026.** L'avancement est suivi dans [`backlog/`](backlog/)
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
  menu « Styles » (code en ligne, machine à écrire, majuscules, chapeau, bloc de code ; aussi
  dans les notes rapides),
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
  Un onglet glissé flotte sous la souris, les autres s'écartent pour lui faire place (Échap
  annule) ; le « + » d'une nouvelle note suit le dernier onglet.
- Écriture automatique 400 ms après la dernière frappe ; rien ne se perd à la fermeture.
- Rechercher / remplacer, atteindre une ligne, dupliquer, monter ou descendre une ligne, date et
  heure (F5), zoom, retour à la ligne automatique, tableaux simples.
- **Notes temporaires**, effacées d'elles-mêmes à l'échéance choisie, comme sur Android.

![Notes rapides : onglets dans la barre de titre et numéros de ligne](docs/captures/notes-rapides.png)

### Dans les deux vues

- **Corbeille** : une note supprimée se restaure tant que la corbeille n'est pas vidée.
- **Thème et couleurs** (Ctrl+Maj+K) : 27 thèmes rangés par catégorie (Classiques, Sombres,
  Clairs, Pastels, Néons, Nature, Contraste élevé, Noir pur), choisis sur une grille
  d'aperçus ; les thèmes calculés prennent la **teinte** de son choix (essayée en direct,
  enregistrée par « Valider la teinte »), et chaque couleur reste réglable par-dessus, pour chaque vue
  séparément. Tous les contrastes sont vérifiés par les tests
  ([docs/APPARENCE.md](docs/APPARENCE.md)).
- **Zoom par crans** de 50 à 300 % (Ctrl+molette, Ctrl++ / Ctrl+−), avec une barre de zoom en
  bas de la fenêtre.
- **Importer / Exporter** : sauvegarde `.36note` (la même que sur le téléphone), Markdown et
  texte.
- **Verrouiller tout** referme d'un coup les notes protégées ouvertes ; elles se referment aussi
  après un temps d'inactivité.
- **Nouveautés** de chaque version, montrées une fois après une mise à jour.

![Thème et couleurs : grille d'aperçus des thèmes rangés par catégorie](docs/captures/theme-et-couleurs.png)

## Télécharger

Dans la page de version **`windows-v0.1.8`** de ce dépôt (rubrique *Releases*), deux fichiers,
au choix :

- **`36Note-Setup-0.1.8.exe`** : l'installeur, conseillé. Un seul fichier qui pose 36Note
  pour votre compte Windows.
- **`36Note-Portable-0.1.8.exe`** : la version portable, sans installation, à poser où vous
  voulez (clé USB).

`SHA256SUMS.txt`, à côté, donne leurs empreintes SHA-256. Il n'y a plus d'archive zip (la
version 0.1.0 était livrée en archive avec `installer.bat`).

## Installer

Lancez `36Note-Setup-0.1.8.exe` : une petite fenêtre montre le dossier d'installation, une case
« Raccourci sur le bureau » (cochée), « Installer », puis « Lancer 36Note ». Aucun droit
d'administrateur, rien de téléchargé.

- Les programmes vont dans `%LOCALAPPDATA%\Programs\36Note` ; les raccourcis « 36Note » (vue
  complète) et « 36Note Rapide » (notes rapides) apparaissent dans le menu Démarrer, et sur le
  bureau si la case est cochée. Sans fenêtre : `36Note-Setup-0.1.8.exe --silencieux
  [--sans-bureau]`.
- **Mettre à jour** : fermez 36Note (et le client IA qui utilise le connecteur), puis lancez le
  `36Note-Setup-<version>.exe` de la nouvelle version, par-dessus l'ancienne. Tant que l'un
  d'eux tourne, la mise à jour est refusée et rien n'est changé ; sinon les programmes sont
  remplacés d'un coup.
- **Installé avec l'archive de la version 0.1.0 ?** Lancez simplement `36Note-Setup-0.1.8.exe` :
  il reprend l'installation faite par `installer.bat` (même dossier), remplace les programmes,
  les raccourcis et l'entrée « Applications installées », et retire les anciens scripts
  (`desinstaller.ps1`, `commun.ps1`). Si vous gardiez l'archive décompressée dans un dossier à
  vous avec `creer-raccourcis.ps1`, retirez d'abord ces raccourcis
  (`creer-raccourcis.ps1 -Retirer`) puis supprimez ce dossier (vos notes sont dans le dossier des notes, pas dans celui des
  programmes).
- **Désinstaller** : Paramètres > Applications > Applications installées > 36Note >
  Désinstaller (ou `desinstaller.exe` du dossier des programmes). Programmes, raccourcis et
  entrée sont retirés.
- **Vos notes** sont dans le dossier choisi (par défaut `%APPDATA%\36Note`) ; ni l'installation,
  ni la mise à jour, ni la désinstallation n'y touchent. Les notes protégées y restent chiffrées.
- **Changer le dossier des notes** : Fichier > « Dossier des notes… » (dans les deux vues).
  Un dossier qui a déjà des notes 36Note est utilisé tel quel ; sinon les notes y sont copiées
  et vérifiées, puis 36Note redémarre dessus. L'ancien dossier n'est jamais effacé : il est
  renommé « …ancien-<date> ». Le connecteur IA suit le même choix.

Le détail est dans le `LISEZ-MOI.txt` posé avec les programmes
([`crates/note36-installeur/ressources/LISEZ-MOI.txt`](crates/note36-installeur/ressources/LISEZ-MOI.txt)).

## Version portable

`36Note-Portable-0.1.8.exe` est un seul fichier, sans installation : posez-le où vous voulez
(clé USB, dossier à vous) et lancez-le.

- Notes, réglages et taille des fenêtres vont dans `36Note-donnees\` à côté de lui (créé au
  premier lancement) ; rien dans le profil Windows, ni registre, ni raccourci. Pour emporter
  vos notes, copiez l'exe avec ce dossier.
- Le jeton du pont et la phrase du dossier partagé de la synchronisation ne sont gardés qu'en
  mémoire, jamais écrits (une clé USB passe d'un PC à l'autre) : **à chaque lancement**, la
  fenêtre des sources redemande le code à 6 chiffres du téléphone ou la phrase du dossier
  (« Saisir le code… », « Saisir la phrase… ») ; les sources restent déclarées.
- Le connecteur IA n'en fait pas partie, et « Dossier des notes… » ne fait qu'expliquer où
  sont les notes.
- Seules traces hors de `36Note-donnees\`, gérées par Windows et non par 36Note : les derniers
  dossiers des boîtes « Ouvrir » / « Enregistrer » (registre de l'utilisateur), et la clé
  d'`adb` dans le profil si vous utilisez « Rediriger le port ».

## Avertissement SmartScreen

36Note n'est **pas signé** : au premier lancement de l'un des deux `.exe`, Windows peut afficher
« Windows a protégé votre ordinateur ». Cliquez sur « Informations complémentaires », puis
« Exécuter quand même », si le fichier vient bien de la page de version `windows-v0.1.8` de ce
dépôt ; vérifiez au besoin son empreinte avec `SHA256SUMS.txt`
(`Get-FileHash .\36Note-Setup-0.1.8.exe` dans PowerShell).

## 36Note et NVIDIA App

Sur un PC équipé d'une carte NVIDIA et de NVIDIA App, la superposition de NVIDIA (l'« overlay »
affiché par-dessus les jeux) peut se manifester quand 36Note est ouvert. 36Note ne lance aucun
programme NVIDIA et ne lui envoie rien : c'est le pilote graphique qui charge son module de
capture (`nvspcap64.dll`) dans les applications qui dessinent avec la carte, comme pour un jeu.
Mesuré sur un poste (FR-132, `installation/essais/mesure-nvidia.ps1`) : ce module est chargé avec
le rendu OpenGL de 36Note et, dans une fenêtre d'essai, avec DirectX 12, Vulkan et même le rendu
logiciel de Windows ; changer de rendu ne l'éviterait donc pas (D-058).

Si elle vous gêne, la superposition se désactive dans les paramètres de NVIDIA App (l'intitulé
et l'emplacement du réglage varient selon la version) ; désactivée, elle ne s'affiche plus non
plus dans les jeux.

## Caractères

36Note affiche le **japonais, le chinois, le coréen**, le grec, le cyrillique, les symboles
(✓ ★ ♪ → ∞) et les émojis, dans les deux vues : texte des notes, titres, onglets, listes,
recherche, saisie par l'éditeur de méthode de saisie (IME) de Windows et collage. Les caractères
que ses polices intégrées n'ont pas sont pris, au moment où ils apparaissent à l'écran, dans les
polices installées avec Windows (Yu Gothic, Microsoft YaHei, Microsoft JhengHei, Malgun Gothic,
Segoe UI Symbol, Segoe UI Emoji, Nirmala UI…). Elles sont **lues sur place**, jamais copiées ni
modifiées, y compris par la version portable. Rien n'est chargé tant qu'une note n'en a pas
besoin ; une police chargée occupe de 1 à 22 Mo de mémoire jusqu'à la fermeture.

Limites connues :

- **Arabe, hébreu** : les lettres s'affichent une à une, **sans liaison** (arabe) et **de gauche
  à droite** (le texte de droite à gauche apparaît à l'envers à l'écran ; le texte enregistré,
  lui, n'est pas modifié).
- **Écritures indiennes (devanagari…), thaï, khmer** : lettres présentes, mais **sans
  ligatures** ni placement fin des voyelles.
- **Émojis** en noir et blanc.
- Une écriture dont Windows n'a aucune police (poste sans police supplémentaire, écriture rare)
  reste en carrés ; aucun plantage. Les sinogrammes communs au japonais et au chinois prennent la
  forme japonaise.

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
| Ctrl+Maj+E / Ctrl+Maj+M / Ctrl+Maj+H | Code en ligne / machine à écrire / surligneur (menu « Styles ») |
| Ctrl+Maj+, / Ctrl+Maj+U | Petit / majuscules (menu « Styles ») |
| Ctrl+Maj+P / Ctrl+Maj+C / Ctrl+Espace | Chapeau / bloc de code / effacer les styles (menu « Styles ») |
| Ctrl++ / Ctrl+− / Ctrl+0 | Zoom avant / arrière / 100 % (aussi Ctrl+molette, un cran à la fois, et le curseur de la barre d'état) |
| Ctrl+Maj+K | Thème et couleurs |
| Alt+F, Alt+M, Alt+A | Menus Fichier, Modifier, Affichage (notes rapides) |
| Alt+F, Alt+M, Alt+A, Alt+E | Menu ☰ ouvert sur Fichier, Modifier, Affichage, Aide (vue complète) |
| F6 / Maj+F6 | Panneau suivant / précédent : portefeuilles, sections, pages, page (vue complète) |

Aucun raccourci n'utilise Ctrl+Alt, qui est AltGr sur un clavier français.

## Synchronisation

Toute la base se synchronise ; rien n'est décidé d'après les dates. Une note modifiée des deux
côtés ouvre l'**écran des conflits** : fusionner passage par passage, garder la version du
téléphone, celle du PC, ou les deux. Une note protégée voyage toujours chiffrée.

Deux notes créées chacune de leur côté avec le même nom, dans le même dossier, posent la même
question au lieu d'être copiées en double ; deux dossiers du même nom ou deux notes identiques sont
réunis d'office. Une version écartée reste dans la corbeille du PC.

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
dépendance à installer. Version portable : `cargo build --release -p note36-app --features
portable` (même `36note.exe`, à renommer `36Note-Portable-<version>.exe`). Installeur :
`NOTE36_BINAIRES=target/release cargo build --release -p note36-installeur` une fois les deux
programmes construits (il les embarque ; à renommer `36Note-Setup-<version>.exe`).

Vérifications du dépôt, vertes à chaque fiche :

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Cinq crates : `note36-core` (format, chiffrement, opérations), `note36-sync`
(synchronisation), `note36-ia` (connecteur MCP), `note36-app` (interface) et
`note36-installeur` (installeur). L'organisation du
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
- **Touche Menu du clavier** : elle n'arrive pas à l'application (la bibliothèque de fenêtres
  ne la transmet pas) ; **Maj+F10** ouvre le menu clic droit au curseur, comme partout sous
  Windows (D-063).
- **Pas de signature de code** : avertissement SmartScreen au premier lancement (voir
  « Avertissement SmartScreen »).
- **Écritures de droite à gauche et mise en forme complexe** (arabe, hébreu, écritures
  indiennes) : lettres affichées une à une, sans liaison ni inversion (voir « Caractères »).

## Licence

**Logiciel propriétaire, tous droits réservés** : voir [LICENSE](../LICENSE), qui vaut pour tout le
dépôt (D-065). Les composants tiers gardent leurs licences : [NOTICE.md](../NOTICE.md).
