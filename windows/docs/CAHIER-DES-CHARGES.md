# 36Note pour Windows — cahier des charges

Document de référence de tous les agents. **Les décisions marquées « DÉCIDÉ » ne se rediscutent
pas** ; un agent qui pense qu'une décision bloque le projet le signale dans sa fiche, il ne la
contourne pas.

Application en **français uniquement**, entièrement réalisée avec Claude. Interface **100 % Rust
natif** : pas de WebView, pas de Tauri, pas de HTML (DÉCIDÉ).

---

## 1. Ce que fait l'application

36Note pour Windows est le compagnon de bureau de 36Note Android (dépôt public
github.com/36txXnxTrGXgSH/36Note ; chemin local communiqué aux agents par le décisionnaire).
Mêmes notes, même format, même chiffrement. Les réponses aux questions des agents sont dans
`docs/DECISIONS.md`, qui fait foi au même titre que ce document.

Deux interfaces sur **les mêmes données**, chacune lancée par sa propre icône Windows
(`36note.exe` et `36note.exe --rapide`, deux raccourcis), et un sélecteur à deux icônes dans la
barre de titre pour basculer de l'une à l'autre :

### 1.1 Vue complète « portefeuilles » (façon OneNote)
- Colonne de gauche : **portefeuilles** (carnets) en couleur, nouveau portefeuille, sources de
  synchronisation et leur état.
- Bandeau d'**onglets de sections** en couleur au-dessus de la page.
- Colonne des **pages** et **sous-pages** (indentées), recherche dans le portefeuille.
- **Page** : éditeur façon Word avec ruban (presse-papiers, police, paragraphe, insertion).
- Barre d'état : portefeuille, nombre de sections et de pages, dernière synchro, mots.

### 1.2 Vue « notes rapides » (façon Bloc-notes / Notepad++)
- **Onglets dans la barre de titre** (on gagne une ligne). Titre d'onglet = **première ligne**
  de la note (DÉCIDÉ). Point sur l'onglet = enregistrement en cours ; croix seulement sur
  l'onglet actif ; « + » crée une note. Les onglets ouverts reviennent au lancement.
- **Une seule barre** sous le titre : Fichier / Modifier / Affichage + mise en forme minimale
  (niveau de titre, liste, gras, italique, barré, lien, tableau) + état de synchro + paramètres.
- Zone de rédaction **avec marge de numéros de ligne façon Notepad++** et ligne du curseur
  surlignée (DÉCIDÉ). Police à chasse fixe.
- Barre d'état minimale : `Ln x, Col y · n car. · Notes rapides · nb · Enregistré`.
- **Un seul dossier** de notes rapides, nom réglable (« Notes rapides » par défaut), qui
  regroupe toutes les notes rapides (DÉCIDÉ). C'est un dossier ordinaire : il apparaît aussi dans
  la vue complète et se synchronise comme le reste.
- Les **notes vides sont gardées** (DÉCIDÉ). Fermer un onglet ne supprime pas la note.
- Une note portant une mise en forme que ce mode ne propose pas (couleur, surligneur, image)
  s'ouvre **sans rien perdre** : ces mises en forme restent affichées et intactes, non
  modifiables ici, avec un accès « Ouvrir dans la vue complète » (DÉCIDÉ).
- **Interface compacte au maximum** : barre de titre 32 px, barre d'outils 28 px, barre d'état
  22 px, texte 14 px / lignes de 22 px (DÉCIDÉ — voir la maquette).

### 1.3 Couleurs personnalisables
Chaque interface (complète, rapide) a son **thème** : préréglages (Sombre — défaut, Clair, Nuit
bleue, Sépia) et **chaque couleur modifiable** (fond, panneaux, texte, texte secondaire, accent,
sélection, ligne courante, marge des numéros…) par un sélecteur de couleur. Enregistré dans la
configuration ; « Rétablir le préréglage ». Contraste minimal 4,5:1 signalé si une couleur de
texte le casse (avertissement, pas interdiction).

### 1.4 Fonctions communes
Dossiers / notes, 29 couleurs (mêmes index que la palette Android), épingler, trier, rechercher,
notes temporaires (expiration appliquée au lancement et toutes les minutes), protection par mot
de passe (chiffrement réel, compatible Android), annuler / rétablir, tableaux (insertion, tri,
copier-coller de cellules, texte tabulé + HTML Windows dans le presse-papiers), images (résolution
d'origine, rotation, alignement, taille propre au PC = `ImageRef.largeurPc`), import / export
`.36note`, Markdown.

---

## 2. Données — compatibilité Android (DÉCIDÉ)

- **Format** : identique au `36note.json` d'Android (enveloppe `Note36Document` contenant les `Item`, voir D-015). Référence : `Models.kt`
  dans le projet Android. Noms de champs **exacts** (camelCase : `parentId`, `colorIndex`,
  `updatedAt`, `lockOwnerId`, `cellSpans`, `largeurPc`, `largeurTelephone`…), énumérations en
  MAJUSCULES (`FOLDER`/`NOTE`, `TEXT`/`BULLET`/`NUMBERED`/`TABLE`/`IMAGE`).
- **Champs inconnus conservés** : chaque structure Rust garde les champs qu'elle ne connaît pas
  (`#[serde(flatten)] extra: serde_json::Map`) et les réécrit tels quels. Android, lui, les perd
  à la réécriture : **toute donnée propre au PC vit donc hors des `Item`**, dans
  `meta-pc.json` (sous-pages, ordre des onglets, couleur des onglets de section…), indexée par
  identifiant d'élément.
- **Emplacement** : `%APPDATA%\36Note\` → `36note.json` (+ `.bak`), `images\<id>.img`,
  `meta-pc.json`, `config.json` (thèmes, dossier rapide, onglets ouverts), `sync\`.
  Écriture atomique (fichier temporaire puis renommage) et copie de secours.
- **Correspondance OneNote ↔ Android** : portefeuille = dossier racine ; section = sous-dossier
  d'un portefeuille ; page = note ; sous-page = note dont `meta-pc.json` indique la page mère.

### 2.1 Chiffrement (DÉCIDÉ — octet pour octet comme Android, `Crypto.kt`)
- Clé : PBKDF2-HMAC-SHA256, mot de passe en UTF-8, sel de 16 octets (`LockInfo.salt`, base64),
  `LockInfo.iterations` (120 000 pour les anciens verrous, 210 000 pour les nouveaux), 256 bits.
- Chiffré : AES-256-GCM, IV de 12 octets aléatoire, étiquette 128 bits ; charge =
  `base64_standard_sans_retour(iv ‖ texte_chiffré ‖ étiquette)`.
- Vérification : `LockInfo.check` = chiffré de la chaîne `36note-unlock-check-v1`.
- Note protégée : `Item.encrypted` = chiffré du JSON de la liste de blocs ; `blocks` vide ;
  `lockOwnerId` = l'élément qui porte le verrou (`lock`).
- Images : fichier `images/<id>.img` = texte base64 du chiffré des octets de l'image, clé =
  `ImageRef.key` (base64 de 32 octets). L'image est gardée **telle quelle** (résolution
  d'origine).
- `LockInfo.biometric` est propre au téléphone : **conservé tel quel, jamais modifié**.
- **Tests croisés obligatoires** : vecteurs produits par le code Kotlin d'Android
  (`tests/vecteurs/`), déchiffrés par Rust, et l'inverse.

---

## 3. Synchronisation (DÉCIDÉ)

- **Avis de suppression** (identifiant + date) et **empreinte de contenu** (SHA-256 du JSON
  canonique de l'élément, sans `openedAt`) mémorisée par source à chaque synchro réussie.
- Décision par élément : inchangé / modifié d'un seul côté → copié sans question / modifié des
  deux côtés → **conflit** / supprimé d'un côté et inchangé de l'autre → suppression propagée.
  Les dates servent à l'affichage (« plus récent »), jamais à décider.
- Créés des deux côtés avec le même nom dans le même dossier (D-066) : dossiers et notes identiques
  réunis d'office ; notes différentes → **conflit** « En double », jamais deux copies.
- Écran de conflits : Fusionner (fusion automatique de ce qui ne se chevauche pas, choix passage par
  passage du reste, résultat affiché), Garder le téléphone, Garder le PC, Garder les deux (copie « (PC) »). Une note
  protégée modifiée des deux côtés demande son mot de passe pour être comparée ; sinon elle se
  copie chiffrée, sans être déchiffrée.
- Sources :
  1. **Téléphone** par le pont de 36Note Android (Wi-Fi, câble USB via `adb forward` →
     `127.0.0.1:8037`, Bluetooth), appairage par code à 6 chiffres. Nécessite côté Android des
     adresses de synchro (`/api/sync/...`) et les avis de suppression : fiches Android dédiées.
  2. **Mode fichier** : un dossier (OneDrive, Dropbox, clé USB) contenant un fichier par élément,
     les images, les avis de suppression et un registre par appareil ; **tout le dossier chiffré
     par une phrase de synchronisation** (sinon les notes non protégées seraient en clair dans le
     cloud). Fichier par élément = pas de « copie en conflit » du cloud quand deux appareils
     modifient des notes différentes.

---

## 4. Connecteurs pour IA locales (DÉCIDÉ)

But : qu'une IA locale (LM Studio, Ollama + client MCP, Claude Desktop…) puisse **lire, écrire,
mettre en forme, organiser** les notes.

- **Protocole : MCP** (Model Context Protocol), transport **stdio**, JSON-RPC 2.0, implémenté à la
  main (pas de dépendance réseau). Exécutable `36note-mcp.exe`.
- **Cibles** : `--cible pc` (les données de l'application Windows, défaut) ou `--cible telephone
  --adresse 127.0.0.1:8037` (36Note Android par son pont, appairage par code). Les mêmes outils
  dans les deux cas.
- **Outils** (noms en français, schémas JSON stricts) : `lister` (arborescence), `lire_note`,
  `rechercher`, `creer_note`, `creer_dossier`, `remplacer_texte`, `ajouter_a_la_note`,
  `mettre_en_forme` (gras, italique, souligné, barré, couleur, surligneur, taille, alignement,
  sur une plage ou un texte cherché), `inserer_tableau`, `lire_tableau`, `modifier_cellule`,
  `deplacer`, `renommer`, `colorer`, `epingler`, `supprimer` (vers une **corbeille**, jamais
  définitif), `notes_rapides_lister`, `note_rapide_creer`, `note_rapide_ajouter`.
  Ressources MCP : chaque note en Markdown (`note://<id>`).
- **Sécurité** : notes protégées **illisibles et non modifiables** sans mot de passe ; le
  connecteur n'accepte jamais de mot de passe par défaut (option `--autoriser-mot-de-passe`). Toute
  écriture est journalisée (`ia-journal.jsonl`) et annulable depuis l'application. L'application
  ouverte voit les changements en direct (surveillance du fichier).
- Android : fiche dédiée — documenter l'API du pont comme API d'automatisation et l'exposer au
  connecteur ; aucune nouvelle permission réseau sortante.

---

## 5. Contraintes techniques (DÉCIDÉ)

- Rust 1.99, édition 2024, espace de travail Cargo :
  `crates/note36-core` (modèle, chiffrement, stockage, import/export),
  `crates/note36-sync` (moteur de synchro, mode fichier, client du pont),
  `crates/note36-ia` (serveur MCP + binaire `36note-mcp`),
  `crates/note36-app` (interface **eframe / egui 0.32**, binaire `36note`).
- Éditeur : blocs comme Android (paragraphe, puces, numéros, tableau, image) ; texte rendu par le
  `layouter` d'egui à partir des `StyleSpan` (gras, italique, souligné, barré, couleur,
  surligneur, taille) ; portions recalées à chaque frappe comme `TextStyles.remap` d'Android.
- `unsafe` **interdit** ; pas d'`unwrap()`/`expect()` hors tests ; `cargo clippy -D warnings`
  et `cargo test` verts à chaque fiche.
- Aucune connexion Internet sortante. Réseau : uniquement le pont du téléphone choisi par
  l'utilisateur.
- Aucune donnée personnelle dans le dépôt : notes de test **inventées**. Jamais de chemin du
  poste de développement dans le code ni la doc publique.
- Place disque comptée sur le poste de développement : un seul répertoire `target/`,
  `cargo clean -p` des crates lourdes si besoin, jamais de copie du dépôt.

## 6. Maquette de référence
maquette interne, non publiée — trois écrans : vue complète, synchronisation,
notes rapides compactes.
