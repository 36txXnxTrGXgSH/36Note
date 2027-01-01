# Architecture de 36Note pour Windows

Mis à jour par les agents à chaque module ajouté. Les décisions de fond sont dans
`docs/CAHIER-DES-CHARGES.md`.

## Crates

```
note36-app  (binaire 36note)        interface eframe/egui : vue complète + notes rapides, thèmes
   │  └─ dépend de note36-core, note36-sync
note36-ia   (binaire 36note-mcp)    serveur MCP stdio pour IA locales (cible PC ou téléphone)
   │  └─ dépend de note36-core, note36-sync (client du pont, Gestionnaire d'identification)
note36-sync                          empreintes, avis de suppression, conflits, mode fichier, pont
   │  └─ dépend de note36-core
note36-core                          modèle compatible Android, chiffrement, stockage, échanges
note36-installeur (binaire 36note-installeur, publié 36Note-Setup-<version>.exe)
   └─ dépend de note36-core (repère du dossier des notes, version) ; embarque 36note et 36note-mcp
```

## Règles
- `note36-core` ne connaît ni egui, ni le réseau, ni le MCP.
- Toute écriture des données passe par le magasin de `note36-core` (verrou de fichier +
  écriture atomique), que ce soit l'application, la synchro ou le connecteur IA : un seul point
  d'écriture, donc pas de corruption quand l'IA écrit pendant que l'application est ouverte.
- Les données propres au PC ne vont jamais dans les `Item` (Android les effacerait) : elles vont
  dans `meta-pc.json` et `config.json`.

## Modules
(à compléter par les agents : module, rôle, fichier Android de référence)

### `note36-core::modele` (FR-001) — référence Android : `data/Models.kt`
- Structures `Item`, `Block`, `StyleSpan`, `TableData`, `ImageRef`, `LockInfo`,
  `Note36Document` et énumérations `ItemType`, `BlockType` (+ aide `Alignement`). Noms JSON
  exacts (camelCase, ordre de déclaration Kotlin), valeurs par défaut de Kotlin, tous les champs
  écrits (nuls compris). Le champ JSON `type` s'appelle `genre` en Rust.
- Champs inconnus : chaque structure a `#[serde(flatten)] extra` (réécrit tel quel, après les
  champs connus) ; une valeur d'énumération inconnue devient `Inconnu(String)` et se réécrit
  telle quelle.
- `cellSpans` et `images` sont des `BTreeMap` : réécrits dans l'ordre des clés (contenu
  identique).
- Les `f32` (`scale`, `largeurTelephone`) sont écrits par leur plus courte écriture décimale,
  même vers un `serde_json::Value` (0.35 reste 0.35) : utile aux empreintes (FR-072).
- Indices des `StyleSpan` en UTF-16 (D-015) : `utf16_vers_octet`, `octet_vers_utf16`,
  `longueur_utf16`.

### `note36-core::magasin` — stockage (FR-007) — référence Android : `data/NotesRepository.kt`
- `Emplacement` : règle de D-051 (FR-124) — `%NOTE36_DONNEES%` s'il est renseigné, sinon le
  dossier du **repère** `%APPDATA%\36Note\emplacement.json` (`{"dossier": "<chemin absolu>"}`),
  sinon `%APPDATA%\36Note` (erreur `AppDataAbsente`) ; `Emplacement::dans(chemin)` pour les
  tests. Chemins de tous les fichiers (`donnees`, `secours`, `verrou`, `presence`, `images`,
  `sync`, `meta_pc`, `config`, `corbeille`, `journal_ia`) ; `images\` et `sync\` créés au
  premier usage.
- `magasin/repere.rs` (FR-124) : `Emplacement::resoudre(note36_donnees, appdata)` rend une
  `Resolution` (emplacement, `Origine` Variable / Repere / ParDefaut, `Alerte`,
  `dossier_par_defaut`) ; les valeurs des variables sont des **paramètres** (les essais simulent
  `APPDATA`, jamais la vraie variable) ; `resolution_par_defaut()` et `par_defaut()` lisent les
  vraies. Repère illisible (JSON, chemin vide ou relatif) → `Alerte::RepereIllisible` ; dossier
  absent → `Alerte::DossierIntrouvable` ; dans les deux cas l'emplacement est
  `%APPDATA%\36Note` et **rien n'est créé** à la place du dossier manquant (le repère reste,
  le disque peut revenir). `%APPDATA%\36Note` absent avec `36Note.repere` ou `36Note.retour`
  (changement interrompu entre deux renommages) : achevé par un renommage avant la lecture.
  `ecrire_repere` (atomique), `retirer_repere`, `meme_dossier` (canonique, sans la casse).
- `magasin/presence.rs` (FR-124) : `36note.lock` n'est tenu que le temps d'une transaction ; la
  **présence** d'un processus est un verrou **partagé** sur `36note.presence`, tenu tant qu'il
  utilise le dossier (`Presence::annoncer`, qui ne crée jamais le dossier ; refus
  `ChangementEnCours` pendant un changement). `exclusivite()` : verrou exclusif sans attente,
  `None` si un autre processus est présent.
- `charger` : `36note.json` (BOM toléré) ; absent → copie de secours si elle existe (comme
  Android), sinon base vide ; illisible → copié en `36note.json.illisible-<AAAAMMJJ-HHMMSS-mmm>`
  (UTC, jamais deux copies identiques) puis lecture de `36note.json.bak`
  (`Chargement::DepuisSecours`) ; les deux illisibles → `DonneesIllisibles`. Supprime les
  temporaires `<nom>-<uuid>.tmp` de plus d'une heure.
- `enregistrer` : JSON compact sans BOM, `exportedAt` = maintenant, `images` = {}. `modifier`
  réécrit `version` et les champs inconnus de la racine tels que lus (`donnees::Enveloppe`) : une
  copie plus ancienne n'efface pas ce qu'une version plus récente y a mis. Copie de
  l'actuel vers `.bak` **seulement s'il se décode** en `Note36Document` — pas seulement du JSON
  bien formé, `{"items":5}` ne passe pas (FR-096) ; sinon il est gardé à part et la bonne copie
  de secours n'est pas écrasée.
- `ecrire_atomique(chemin, octets)` : temporaire dans le même dossier, `sync_all`, renommage ;
  une première tentative puis 5 reprises après 50, 100, 200, 400 et 800 ms (fichier tenu par un
  antivirus, OneDrive…) ; en cas d'échec, le temporaire est supprimé et l'original intact. Sert à
  tous les fichiers du dossier.

### `note36-core::magasin::Magasin` — verrou et transactions (FR-008)
- **Règle : toute écriture de `36note.json` passe par `Magasin::modifier`** (application,
  connecteur IA, synchronisation). `charger`/`enregistrer` restent pour les outils et les tests.
- Verrou exclusif entre processus sur `36note.lock` (jamais sur le fichier de données), par le
  verrouillage de fichiers de la bibliothèque standard (`File::lock`, stable depuis Rust 1.89 :
  aucune dépendance, aucun `unsafe`). Attente **bloquante** dans un fil auxiliaire (le système
  sert les demandes dans l'ordre ; une attente par essais répétés affamait les autres fils),
  délai 5 s puis `Occupe`. Un processus tué relâche le verrou avec ses fichiers.
  (`magasin/verrou.rs`, FR-096) Une attente expirée est mise **en suspens** et reprise par la
  demande suivante (elle garde sa place dans la file) ; si le verrou arrive quand personne ne
  l'attend, le fil auxiliaire le relâche aussitôt : au plus un fil par appelant simultané, jamais
  un par essai.
- `modifier(|base: &mut Vec<Item>| -> Result<R, E>)`, `E: From<ErreurMagasin>` : verrou → relit
  le fichier si son empreinte (taille, date, SHA-256) a changé → fermeture → écriture atomique →
  relâche. Fermeture en échec : rien n'est écrit. Pas de réentrance : une transaction lancée
  depuis le fil qui tient déjà le verrou du même magasin échoue **aussitôt** en `Occupe`.
- `lire() -> Result<Arc<Vec<Item>>>` : instantané sans verrou ; si taille et date du fichier
  sont celles de l'instantané, rien n'est relu ni haché (chaque écriture renomme le fichier, ce
  qui change sa date). Date ronde de moins de 3 s (clé USB : FAT va de 2 s en 2 s) : relu, deux
  écritures pourraient porter la même (`fichiers::date_fiable`, aussi pour la surveillance).
  `modifier`, lui, relit et hache toujours sous verrou.
- Passage par la copie de secours pendant `lire` ou `modifier` : alerte
  `Changement::DonneesDepuisSecours` envoyée aux surveillances du magasin (jamais silencieux), et
  retenue par `Magasin::reprise_du_secours` (l'ouverture comprise) jusqu'à
  `noter_reprise_signalee` : l'application l'annonce, la synchronisation de fond attend.
- **Un seul verrou pour tout le dossier** : `meta-pc.json`, `config.json`, `corbeille.json`,
  `ia-journal.jsonl` s'écrivent sous `Magasin::verrouiller()` (garde relâchée à sa
  destruction), avec `ecrire_atomique`. Un verrou commun évite tout interblocage entre fichiers.

### `note36-core::donnees_pc` — `meta-pc.json` et `config.json` (FR-010)
- Transactions génériques (`magasin::FichierJson`) : `Magasin::lire_fichier::<T>()` →
  `Lu { valeur, avertissement }` et `Magasin::modifier_fichier(|t: &mut T| …)` → `(R,
  Option<Avertissement>)`, sous le verrou commun ; écrits en JSON indenté, atomiquement. Absent →
  valeurs par défaut ; illisible → valeurs par défaut, copie `<nom>.illisible-<horodatage>`,
  `Avertissement` rendu à l'appelant (à afficher). `Magasin::lire_fichier_sans_attendre::<T>()` :
  lecture pour l'écran, sans le verrou (il peut être tenu plusieurs secondes) ni réparation ;
  `None` si le fichier ne se lit pas, l'écran garde ce qu'il montre.
- `MetaPc` (`meta-pc.json`) : `version` (1), `pagesMeres` (id page → id page mère),
  `ordreSections` (id portefeuille → ids), `ordrePages` (id section → ids) ; `nettoyer(&items)`
  retire ce qui cite un élément disparu (une liste vidée disparaît) ; une base **vide** est
  refusée (rien retiré), c'est presque toujours une base pas chargée ou illisible.
- `Config` (`config.json`) : `version` (1), `dossierRapideId`, `nomDossierRapide` (« Notes
  rapides »), `ongletsOuverts`, `ongletActif`, `themes` (valeur brute, `{}` par défaut, structurée
  par FR-025), `retourLigne` (vrai), `corbeilleJours` (30), `reverrouillageMinutes` (15),
  `versionNouveautesVue` (chaîne de version, nulle par défaut), `vueComplete`
  (`MemoireVueComplete` : portefeuille ouvert, section et page par portefeuille — clé = id du
  dossier, `""` pour « Non classées » —, `largeurPortefeuilles`, `portefeuillesReplies` ; champ
  absent tant qu'il ne retient rien, champs inconnus gardés), FR-053.
- Les deux gardent leurs champs inconnus (`extra`) ; les tables sont des `BTreeMap` (clés
  réécrites dans l'ordre).

### `note36-core::magasin::surveillance` — changements externes (FR-009)
- `Magasin::surveiller() -> Surveillance` (se lit comme un `Receiver<Changement>` ; le fil
  s'arrête quand l'abonnement est détruit) : `Notes`, `MetaPc`, `Config`, `JournalIa`,
  `Corbeille`, quand le fichier est modifié par **un autre processus ou un autre magasin**.
- Crate `notify` (ReadDirectoryChangesW) sur le **dossier**, non récursif. Toute notification
  ouvre une fenêtre de regroupement de 150 ms, puis les cinq fichiers sont vérifiés : taille et
  date, puis SHA-256 si elles ont bougé.
- Nos écritures : le magasin note le SHA-256 du contenu **avant** d'écrire
  (`Magasin::noter_ecriture`, appelé par `modifier` et `modifier_fichier`) ; un fichier dont le
  contenu est l'une des **16 dernières** empreintes notées n'est pas signalé (pendant l'écriture
  B, le fichier contient encore A, qui doit rester reconnu). Une fois B vu sur le disque, A est
  oublié : s'il revient, c'est un autre programme qui a défait notre changement, à signaler.
  **Les futurs modules qui écrivent sous
  `verrouiller()` (corbeille, journal de l'IA) doivent appeler `noter_ecriture`**, ou passer
  par `FichierJson` (`const CHANGEMENT`).
- Repli : notification impossible ou en panne → scrutation toutes les secondes
  (`Surveillance::par_scrutation()`) ; `Magasin::surveiller_par_scrutation()` la force.
- Un fichier illisible au moment de la vérification (tenu par un autre processus) est revu au
  battement suivant (200 ms), sans attendre une nouvelle notification (FR-103).

### `note36-core::markdown` et `note36-core::dates` — export Markdown (FR-015) — référence Android : `data/exchange/Exporter.kt`
- `blocs_vers_markdown`, `note_vers_markdown(item, blocs, fuseau)`,
  `dossier_vers_markdown(dossier, items, blocs_de)` : sortie identique caractère pour caractère
  à `blocksToMarkdown` / `noteToMarkdown` / `folderToMarkdown` (vérifié sur
  `tests/vecteurs/android/markdown.json`). `blocs_de` rend `None` pour une note verrouillée
  (« _Note protégée (non exportée)_ »). Tri des enfants : dossiers d'abord, puis titre en
  minuscules comparé en unités UTF-16, comme Kotlin. Différences voulues : un type de bloc
  inconnu est exporté comme un paragraphe ; un cycle de dossiers ne boucle pas.
- Variantes `*_en(…, MiseEnForme::Enrichie)` pour l'IA : `**gras**`, `*italique*`, `~~barré~~`
  d'après les portions (bornes UTF-16), dans les paragraphes, listes et cellules ; les marques
  ne franchissent ni un saut de ligne ni les espaces de bord. `MiseEnForme::Android` par défaut.
- `dates` : calendrier grégorien (`date_civile`, `jours_depuis_civil`), `Fuseau` (`Utc`,
  `Decalage(minutes)`, `EuropeCentrale` = règle UE d'heure d'été, le `Europe/Paris` des
  vecteurs ; défaut), `DateLocale::jour_et_heure()` = `jj/MM/aaaa HH:mm`. `Windows(RegleWindows)`
  (FR-093) : règle du fuseau du poste (biais, `BasculeWindows` d'heure d'été et d'heure
  standard), lue par l'application (`note36-app::fuseau`).

### `note36-core::markdown` — import Markdown et texte (FR-067) — référence Android : `data/exchange/MarkdownImporter.kt`, `ImportRouter.routeText`
- `importer_markdown(source) -> NoteLue { titre, blocs }` : portage exact de
  `MarkdownImporter.parse` (titre = premier `# …` en tête ; paragraphes ; `-` `*` `•` `·` →
  BULLET ; `1.` `1)` → NUMBERED ; `| … |` → TABLE, séparateur ignoré, lignes complétées, en-tête
  dès deux lignes, `\|` gardé ; signature de notre export non reprise). Expressions régulières
  réécrites à la main avec la sémantique Java (`\s` = blanc ASCII).
- **Au-delà d'Android (FR-122)** — l'import Windows fait mieux qu'Android, avec des blocs et des
  portions standard que le téléphone affiche tels quels : sous-titres `#` (hors titre de tête),
  `##`, `###`… → paragraphe à part en titre T1 / T2 / T3 (`bloc_de_titre` : gras + `taillePt`
  20 / 16 / 14 sur tout le texte, D-002, la représentation du ruban d'Android) ; emphase
  `**` / `__` (gras), `*` / `_` (italique), `***` / `___` (gras italique), `~~` (barré) dans les
  paragraphes, les éléments de liste et les sous-titres → vraies portions (`markdown/emphase.rs` :
  marque ouvrante suivie d'un non-blanc, fermante de même longueur précédée d'un non-blanc,
  jamais vide, `_` pas au milieu d'un mot, pas d'échappement). Android retire `##` et
  `**` / `__` des seuls paragraphes et laisse les marques dans les listes. `* élément` reste une
  puce ; les cellules de tableau restent à la lettre. Ce que le connecteur lit en Markdown
  enrichi se relit avec le même gras, italique et barré ; limites : la taille d'un titre n'est
  pas exportée (il revient en simple gras), et deux styles accolés sans blanc (« **ab*****cd*** »)
  restent écrits avec leurs marques.
- `note_depuis_texte(texte, nom_de_fichier) -> Option<NoteLue>` (`routeText` pour le Markdown et
  le texte brut, `.txt` compris, comme Android) : BOM et bords retirés, `None` si aucun bloc,
  titre = nom du fichier sans extension à défaut de `# …`. Le routage `.36note` / HTML / CSV /
  Word revient à l'appelant (FR-048). Le connecteur (`note36-ia::outils_ecriture::decouper`)
  l'emploie.

### `note36-app` — fenêtre et deux modes (FR-018)
- `main.rs` : arguments (`arguments.rs` : `--rapide`, `--version`, inconnus ignorés) puis
  `eframe::run_native` (glow). Variables de test : `NOTE36_DONNEES` (dossier des données, la
  variable du magasin, seule pour tout le projet — D-017),
  `NOTE36_FERMER_APRES` (fermeture seule après N s), `NOTE36_MESURE` (temps jusqu'à la première
  image sur la sortie d'erreur).
- `mode.rs` : `Mode::Complete` / `Mode::Rapide`, titre de fenêtre (« 36Note », « 36Note
  Rapide »), taille initiale, taille minimale 480 × 320.
- `etat.rs` : `Etat`, indépendant de la fenêtre ; `basculer()` change de vue dans le même
  processus, sans rien perdre ; le titre de la fenêtre suit (`ViewportCommand::Title`).
- `geometrie.rs` : taille et position **par mode**. Un fichier d'interface eframe par mode
  (`<données>/interface/complete.ron`, `rapide.ron`), choisi au lancement par
  `NativeOptions::persistence_path` ; eframe le relit et, sous Windows, ramène une position hors
  des écrans sur l'écran principal. `persist_window` est coupé : l'application écrit elle-même
  la clé `window` (format de `egui_winit::WindowSettings`), dans le stockage eframe pour le mode
  de lancement et directement (`magasin::ecrire_atomique` : temporaire à nom unique
  `<nom>-<uuid>.tmp`, reprises) dans le fichier de l'autre mode après une bascule. Dépendance
  `ron` (déjà tirée par eframe, même version).
- Bascule (FR-095) : la géométrie de l'autre mode est relue dans son fichier au lancement ;
  `Etat::basculer` rend la géométrie du mode d'arrivée (sinon sa taille initiale) et
  `geometrie::commandes_vers` la traduit en `ViewportCommand` (`InnerSize`, `OuterPosition` en
  points, `Maximized`). Tant que la fenêtre ne l'a pas prise (`geometrie::atteinte`, au plus
  1 s), `Etat::noter` ne note rien : la taille de l'ancienne vue n'écrase pas celle de la
  nouvelle.
- `chemins.rs` : valeurs de `NOTE36_DONNEES` et `APPDATA`, passées à la règle du cœur
  (`Emplacement::resoudre`, D-051) par `dossier_notes::Demarrage::lire` ; l'application, le
  connecteur et la synchronisation partagent le même dossier.

### `note36-core::deplacement` et `note36-app::dossier_notes` — dossier des notes au choix (FR-124, D-051)
- Cœur : `analyser(actuel, choisi, defaut, systeme)` → `Choix::Utiliser` (le dossier, ou son
  `36Note`, a `36note.json` ou `.bak`), `Choix::Deplacer` (dossier vide, ou le dossier par
  défaut qui ne porte que le repère ; sinon `choisi\36Note`, absent ou vide). Refus : même
  dossier, dans l'actuel ou l'inverse, dossier du système (Windows, programmes, dossier de
  l'exe), essai d'écriture raté. `dans_le_nuage` (OneDrive, Dropbox, Google Drive, iCloud) :
  avertissement seulement.
- `preparer(magasin, bascule, suivi)` : exclusivité de l'ancien dossier (`Occupe` si un autre
  36Note ou le connecteur y est présent), son verrou `36note.lock` (aucune écriture de ce
  processus non plus), puis `copier_verifie` : tout sauf `36note.lock`, `36note.presence` et
  `emplacement.json`, dans `<cible>.copie-<uuid>` **à côté de la cible** (`sync_all` de chaque
  fichier), vérification (l'original **et** la copie relus, SHA-256 comparés à ceux de la
  copie, nombre de fichiers), renommage en cible ; liens refusés. L'ancien dossier n'est que lu.
  Puis le repère : `emplacement.json` (autre → autre, « Utiliser »), `36Note.repere` (départ du
  dossier par défaut), ou échange `36Note.retour` ↔ `36Note` (retour au défaut). Tout échec,
  ou l'annulation (`suivi` rend faux), efface le temporaire et ne change rien.
- `Pret::fermer(date)`, appelé par `main` **après** la fermeture de la fenêtre (plus aucun
  fichier ouvert dans l'ancien dossier) : relâche verrou et exclusivité, renomme l'ancien
  dossier `<nom>.ancien-AAAA-MM-JJ` (`-2`, `-3`… s'il existe) ; jamais d'effacement. Depuis le
  dossier par défaut : `36Note` → `36Note.ancien-<date>` puis `36Note.repere` → `36Note` ; si
  le premier renommage échoue, rien ne change (le repère préparé est retiré, `Rapport`
  l'explique).
- Rien à migrer : aucun fichier du dossier (registres et bases de synchro, `appareil.json`,
  journal de l'IA, corbeille, réglages) ne contient de chemin absolu du dossier lui-même
  (tests `aucun_chemin_absolu_du_dossier_dans_ses_fichiers`, côté cœur et synchro). Le PC
  garde son identifiant d'appareil (D-037) en déménageant.
- Application : `DossierNotes::ouvrir_magasin` ouvre le magasin, annonce la présence, relit la
  règle (un changement achevé entre-temps → fenêtre « redémarrez ») ; Fichier > « Dossier des
  notes… » (menu du mode rapide, `Commande::DossierNotes` ; menu ☰ > Fichier de la vue
  complète, `SortieBarre::dossier_notes`). Fenêtre modale : dossier actuel et origine,
  « Choisir un autre dossier… » (`rfd`, sur un fil), « Revenir au dossier par défaut »,
  analyse, « Utiliser ces notes » / « Y déplacer mes notes » ; `NOTE36_DONNEES` → changement
  impossible. Avant la copie : écritures des deux vues envoyées et attendues (15 s au plus,
  échec si bloquées) ; copie sur un fil (`36note-dossier-des-notes`), barre de progression,
  « Annuler » ; la présence de ce processus est relâchée sur ce fil et reprise en cas d'échec.
- Redémarrage : `Fin { pret, relancer }` partagé par `Suite` avec `main` ; la fenêtre se ferme
  sans attendre les écritures (abandonnées : tout était écrit avant la copie) et `save` n'écrit
  plus rien (`occupe()`). Après `run_native` (l'application est détruite avant son retour) :
  `terminer` (renommage) puis `relancer` — même exécutable, **mêmes arguments** (`--rapide`),
  bilan JSON dans `NOTE36_BILAN_DOSSIER` (retirée sans bilan), montré au démarrage suivant
  (nouveau dossier, nom de l'ancien à supprimer soi-même, remarque éventuelle).
- Lancement avec une `Alerte` : fenêtre « Dossier des notes introuvable » (Réessayer =
  redémarrage, Choisir le dossier…, Continuer avec le dossier par défaut, Quitter) ; un autre
  36Note en plein changement (exclusivité tenue) : rien n'est ouvert, fenêtre qui le dit.
- Notes impossibles à ouvrir : fenêtre `Avis::Illisible` (raison, Réessayer = redémarrage, Quitter),
  sans « Continuer » : rien de ce qui serait tapé ne serait gardé. Notes reprises de la copie de
  secours, au lancement ou lors d'une relecture : `Avis::Secours` (fichier abîmé gardé, dernières
  modifications peut-être perdues). Dès l'annonce, `synchro::fond::oublier_les_accords` ; à
  « Continuer », `noter_reprise_signalee`.

### `note36-app::portable` — version portable en un seul `.exe` (FR-131, D-056)
- Fonction de compilation `portable` de `note36-app` (`portable::ACTIF`), jamais déduite du nom
  du fichier ; publiée sous le nom `36Note-Portable-<version>.exe`.
- `portable::resoudre(NOTE36_DONNEES, exe)` : la variable garde la priorité ; sinon
  `<dossier de l'exe>\36Note-donnees`, créé au premier lancement, avec un essai d'écriture
  (fichier `.essai-ecriture-<pid>` aussitôt effacé). `APPDATA` n'est pas lu, le repère
  `emplacement.json` (D-051) n'est ni lu ni écrit, `Emplacement::resoudre` n'est jamais appelé
  (il peut achever un changement interrompu dans le profil).
- `dossier_notes::Demarrage::portable` : origine `Variable` ou `ParDefaut`, aucun dossier par
  défaut ni bilan. Dossier inutilisable (CD, dossier protégé) : aucun magasin, fenêtre du
  lancement `Avis::Portable` (« Continuer sans enregistrer » / « Quitter »).
- `Demarrage::dossier_interface` : en portable, l'état des fenêtres d'eframe
  (`NativeOptions::persistence_path`) va **toujours** dans `36Note-donnees`, même inutilisable :
  sans chemin, eframe se rabattrait sur `%APPDATA%\36Note\data`, trouvé par
  `SHGetKnownFolderPath` et non par la variable (un profil factice ne le détournerait pas).
- Fichier > « Dossier des notes… » : explication (`portable::EXPLICATION`) et « Fermer » à la
  place du changement de dossier ; origine « version portable ».
- Secrets de la synchronisation (`portable::secrets`) : `SecretsEnMemoire` pour la séance,
  jamais le Gestionnaire d'identification (D-011 interdit le fichier, D-056 tout écrit hors de
  `36Note-donnees`). Le connecteur IA n'est pas dans la version portable.
- D-057 (revue de FR-131) : la fenêtre « Sources » affiche `portable::AVIS_SECRETS`. Une source
  dont le secret manque (portable relancée, entrée effacée du Gestionnaire) reste déclarée :
  `sources::secret_connu` faux → pastille orange `EtatSource::SecretASaisir` (« Code du
  téléphone à saisir » / « Phrase du dossier à saisir »), tâche de fond `BilanFond::SecretASaisir`
  sans rien tenter, résumé « Code ou phrase à saisir » ; « Saisir le code… » / « Saisir la
  phrase… » sur la carte → `sources::ressaisir` (nouvel appairage, ou phrase vérifiée par
  `DossierSync::ouvrir`), secret rangé sous le **même identifiant** : registre et bases gardés
  (retirer puis rajouter la source les effacerait, FR-076). Le bilan « à saisir » de la tâche
  de fond tombe dès qu'une vérification de la source ne le donne plus.
- « portable » : version des Paramètres (`portable::libelle_version`), barre d'état du mode
  rapide (`barre_etat::mention_portable`), `--version` (« 36note <version> portable »).
- Essai de bout en bout `crates/note36-app/tests/portable.rs` (seulement avec
  `--features note36-app/portable`) : exe copié dans un dossier temporaire, profil factice
  (`APPDATA`, `LOCALAPPDATA`, `USERPROFILE`), deux vues lancées, liste des fichiers créés ;
  dossier en lecture seule ; dossier par défaut d'eframe seulement regardé (date), jamais ouvert.

### `note36-app` — barre de titre personnalisée (FR-019)
- Fenêtre sans cadre (`with_decorations(false)`, D-014). winit garde les styles `WS_CAPTION`,
  `WS_SYSMENU` et `WS_SIZEBOX` et retire seulement la zone non cliente : Alt+F4 et Alt+Espace
  restent traités par Windows.
- `barre_titre.rs` : barre de 32 px (rapide) ou 40 px (complète), sélecteur de mode à deux
  icônes, zone centrale réservée (closure, vide pour l'instant : onglets FR-030, fil d'Ariane
  FR-053), boutons Réduire / Agrandir-Restaurer / Fermer (40 × 32 ou 46 × 40). Renvoie des
  `Action` que l'application traduit en `ViewportCommand` (`StartDrag`, `Maximized`,
  `Minimized`, `Close`) ou en bascule de mode.
- `bordures.rs` : bande de 5 points le long des bords (coins sur 12 points) ; l'appui y est
  retiré des événements bruts (`App::raw_input_hook`) puis lance `ViewportCommand::BeginResize` ;
  curseur de redimensionnement au survol ; rien quand la fenêtre est agrandie.
  La bande s'efface sur les trois boutons de fenêtre (`barre_titre::zone_boutons`), sauf le
  coin extrême de 5 × 5 points : un appui tout en haut de Fermer ferme (FR-095).
- `icones.rs` : icônes dessinées au pinceau (cahier, éclair, glyphes de fenêtre). Croix de
  fermeture (FR-125) : `croix` / `peindre_bouton_croix` / `bouton_croix` (carré de 16 points,
  infobulle obligatoire), deux traits peints, centre au milieu d'un pixel physique et épaisseur
  d'un nombre entier de pixels (nette à 100/150/200 %), `texteSecondaire` au repos, `texte` sur
  `survol` au survol ; le glyphe « ✕ » manque aux polices d'egui (carré à l'écran) et n'est
  plus écrit nulle part (onglets rapides, bandeau, recherche, messages de la vue complète).
  Flèche pleine (FR-127) : `fleche` / `peindre_bouton_fleche` / `bouton_fleche` (`Sens::Haut` /
  `Bas`, triangle peint, centre au milieu d'un pixel, base et pointe sur des bords de pixels),
  au lieu de « ▲ » « ▼ » (Précédente / Suivante de la recherche) et « ▾ » (liste des notes
  rapides), absents eux aussi.

### `note36-app::theme` — moteur de thème (FR-025)
- `Jeton` (25 couleurs nommées, liste figée : clé JSON camelCase `fondPanneau`… et libellé
  français pour FR-090) ; `Theme` = un champ `Color32` par jeton (`theme.fond`), indexable
  (`theme[Jeton::Fond]`). Surfaces de la vue complète (D-019, FR-097) : `fond` (cadre),
  `fondPanneau` (colonne des portefeuilles), `fondColonne` (colonne des pages), `fondEdition`
  (page), `fondRuban` (ruban) ; en notes rapides, `fondEdition` = zone de rédaction et
  `fondRuban` = barre d'outils. `texteAttenue` = `#8b92a3` dans Sombre.
- `Prereglage` : Sombre (maquette, défaut), Clair, Nuit bleue, Sépia, **déclinés par
  interface** (`Prereglage::theme(Mode)` : fond, panneaux et accent diffèrent entre la vue
  complète et les notes rapides). Aucune paire surveillée sous 4,5:1 (test). Notes rapides
  (FR-125) : barre de titre, ruban et zone d'édition sont trois bandes écartées d'au moins
  `ECART_BANDES_MIN` = 5 de clarté CIE L\* (`theme::clarte`) entre voisines, dans les quatre
  préréglages (ruban plus clair que l'édition dans les sombres, plus foncé dans les clairs) ;
  `ongletActif` = `fondRuban` (l'onglet prolonge le ruban), `survol` à au moins
  `ECART_SURVOL_MIN` = 4 du ruban. Vue complète (D-052, FR-127) : même règle, mêmes ruban,
  barre de titre et survol que les notes rapides dans les quatre préréglages (le `#191c22` de
  D-019 est remplacé), l'onglet de section actif garde `fondEdition`. Les surcharges de
  l'utilisateur restent posées par-dessus le préréglage.
- **Thèmes calculés (FR-134, `ambiances.rs`)** : 23 ambiances de plus, rangées par
  `Categorie` (Classiques — les quatre ci-dessus, inchangés —, Sombres, Clairs, Pastels, Néons,
  Nature, Contraste élevé, Noir pur). Une `Ambiance` ne porte aucune couleur (famille de fonds,
  saturations, clarté de l'accent, écart du second accent) ; combinée à une **teinte** (0 à
  359°), `construire` calcule les 25 jetons en visant une **luminance relative** par
  dichotomie (`teinter`, `nuance` en clarté L\*), d'après des clartés visées par famille de
  fonds (`Cibles`). Accent de la vue complète sur la teinte, des notes rapides sur la teinte
  secondaire. `Prereglage::theme_teinte(Mode, Option<u16>)` ; `theme(Mode)` = teinte par
  défaut. Garde-fou : `tests_ambiances.rs` (chaque thème × 12 teintes × 2 interfaces, texte
  ≥ 4,5:1, icônes ≥ 3:1, bandes) et `tests_lisibilite.rs` (rendu hors écran des vrais écrans
  et dialogues, chaque texte peint mesuré sur le fond peint sous lui ; PNG avec
  `NOTE36_APERCUS`). Détails et liste : `docs/APPARENCE.md`.
- `config.json` : `Config::themes` reste une valeur JSON brute dans `note36-core` ;
  `ReglagesThemes` la structure côté application : `{complete|rapide: {prereglage, teinte?,
  surcharges: {jeton: "#rrggbb"}}}` (`teinte` lue dans les champs libres : mal formée, elle est
  ignorée et réécrite ; `ReglageTheme::choisir` change de préréglage et oublie la teinte). Jeton inconnu conservé et ignoré, couleur mal formée ou
  préréglage inconnu ignorés avec avertissement, champs inconnus réécrits. `charger` /
  `enregistrer` passent par `Magasin::lire_fichier` / `modifier_fichier`.
- `appliquer(&Theme, &Context)` : `Visuals` d'egui (fonds, sélection, liens, widgets,
  clair/sombre selon la luminance du fond) et texte de 14 px ; `Themes` garde le thème
  effectif de chaque interface et ne le redonne à egui que s'il change (bascule, réglage).
- `contraste` (WCAG 2.1), `avertissements(&Theme)` sur `PAIRES_VERIFIEES` ; `palette(index)` :
  les 29 couleurs d'Android (`Palette.accents`), hors bornes → 0.
- **Règle** : hors de `theme/`, aucune couleur littérale (`Color32::…` autre que
  `TRANSPARENT`, `from_rgb`, `from_hex`…) ; un test parcourt les sources. Le rouge du bouton
  Fermer survolé (convention Windows) est une constante du module.
- `veille.rs` : un fil regarde la taille et la date de `config.json` toutes les 250 ms et
  réveille l'interface ; un thème changé par l'autre fenêtre s'applique en moins d'une
  seconde (indépendant de la surveillance générale FR-009).
- L'application ouvre le `Magasin` au lancement (thèmes, puis le reste des données) ; sans
  magasin (dossier introuvable ou données illisibles, dites par une fenêtre), thème Sombre.

### `note36-app::nouveautes` — Nouveautés de la version (FR-023) — référence Android : `data/Changelog.kt`, `ui/common/NouveautesDialog.kt`
- `NOUVEAUTES` : entrées `{version, date, lignes: [{genre, texte}]}`, la plus récente en tête ;
  **l'agent Package ajoute l'entrée de chaque version** (un test exige des versions semver
  strictement décroissantes et une tête égale à `CARGO_PKG_VERSION`).
- `au_lancement(versionNouveautesVue, courante)` : comme Android, jamais à la première
  installation (`versionNouveautesVue` nulle → la version courante est notée vue, rien n'est
  montré) ; sinon les entrées plus récentes que la version vue. `EcranNouveautes` : fenêtre
  « Nouveautés de 36Note <version> » aux couleurs du thème (pastilles Nouveau / Amélioré /
  Corrigé, liste qui défile) ; « Fermer », la croix ou Échap notent la version vue
  (`noter_vue`, transaction du magasin sur `config.json`). `Note36App::afficher_nouveautes()`
  la rouvre sur toutes les versions (menus FR-035, FR-053).

### `note36-app::reglage_couleurs` — écran « Thème et couleurs » (FR-090, FR-134, D-021)
- `EcranCouleurs` : état (interface réglée, copie des `ReglagesThemes`, saisies `#rrggbb`,
  confirmation en attente) et logique testée sans fenêtre : `fixer_couleur`,
  `retablir_couleur`, `retablir_prereglage`, `choisir_prereglage` (efface les couleurs
  personnalisées, après confirmation), `avertissements_jeton` (« ⚠ Contraste 3,2:1 — sous le
  minimum conseillé de 4,5:1 (avec « Fond ») » sur chaque ligne en cause).
- Fenêtre propre : `show_viewport_immediate` (titre « Thème et couleurs — 36Note ») ; fenêtre
  interne d'egui si le système n'offre pas de second viewport. `apercu.rs` : miniature de
  l'interface réglée, dessinée au pinceau avec le thème en cours d'édition (chaque jeton y a sa
  place) ; `vignette` (grille des thèmes par catégorie, FR-134) ; `barre_teintes` (bandes
  peintes avec l'accent réellement calculé pour chaque teinte).
- Teinte (FR-134) : `essayer_teinte` la montre partout (`reglages_apercu`, que l'application
  donne à `Themes::mettre_a_jour`) sans rien écrire ; `valider_teinte` l'enregistre ;
  `annuler_teinte`, un changement d'interface ou la fermeture l'abandonnent.
- Chaque changement s'applique tout de suite à la fenêtre principale (`Themes::mettre_a_jour`)
  et s'écrit dans `config.json` après 300 ms de calme (`DELAI_ENREGISTREMENT`) ou à la
  fermeture ; l'autre fenêtre le relit par sa veille (≤ 1 s). Un `config.json` changé ailleurs
  est repris, sauf si un changement fait ici n'est pas encore écrit.
- Ouverture : bouton Paramètres (engrenage) de la barre d'outils des notes rapides
  (`barre_outils_rapide.rs`, 28 px, réduite à ce bouton en attendant FR-034) et **Ctrl+Maj+K**
  dans les deux vues (`reglage_couleurs::RACCOURCI`). FR-045 l'intégrera aux Paramètres.

### `note36-app::polices_secours` — polices de secours du système (FR-135, D-060)
- Branché par `polices_secours::installer` au démarrage (avant `redaction::installer_polices`,
  qui pose sa base par `polices_secours::poser_base` au lieu de `ctx.set_fonts`) : un greffon
  `Context::on_end_pass` parcourt les `Shape::Text` peints de toutes les couches
  (`Memory::layer_ids` + fond), une seule fois par `Galley` (gardée une passe : son adresse ne
  peut pas resservir), et examine chaque caractère non ASCII encore jamais vu.
- Caractère absent des polices embarquées (une `Fonts` d'egui aux définitions d'origine,
  `has_glyph`) → candidats de son écriture (`ordre`, table `familles_pour`) dans `CANDIDATS` ;
  le premier fichier présent qui le couvre est retenu. Catalogue commun au processus
  (`CATALOGUE`, par chemin) : face choisie par nom dans un `.ttc`, couverture en plages de
  points de code (ttf-parser : chaque point des plans 0 à 3 demandé au `cmap` Unicode, glyphe
  non nul — travail borné quel que soit le fichier), octets gardés seulement pour une
  police retenue (`Box::leak` → `FontData::from_static`, sans copie par egui). Lecture par
  `lire_police` : fichier ordinaire de `TAILLE_MAX` (64 Mo) au plus ; `face_utilisable` contrôle
  toute face avant egui (secours et Consolas).
- Police ajoutée : définitions = base + secours **à la fin de chaque famille**, dans l'ordre
  des candidats ; `set_fonts` + `request_discard` (la passe est rejouée avec les polices,
  aucune image avec des carrés) + `request_repaint`.
- Panne : fichier absent/illisible/abîmé → suivant ; aucun → carré, message borné sur la sortie
  d'erreur. `NOTE36_MESURE` écrit le temps de chargement (`polices_secours::mesurer`).
- Tests : `polices_secours/tests.rs` (rendu hors écran à 3 densités × 6 tailles × familles, glyphe
  de remplacement repéré par ses coordonnées dans l'atlas ; absents, abîmés, ordre, nom des
  faces, lecture seule), `polices_secours/tests_ecrans.rs` (vrais écrans des deux vues avec le
  banc de rendu de FR-134, zooms 50/100/300 %, captures PNG avec `NOTE36_APERCUS`),
  `redaction/tests_caracteres.rs` (curseur, sélection, numéros avec caractères larges ;
  double-clic et Ctrl+flèches ; composition IME simulée, annulée, validée, gras et italique,
  dans les deux éditeurs ; collage) ; fichiers piégés et démesurés (`police_minimale`).

### `note36-app::redaction` — zone de rédaction des notes rapides (FR-032)
- **Widget propre** plutôt que `TextEdit` (décision) : le texte édité est un `lignes::Document`
  (FR-029) avec des lignes atomiques (tableau, image) que `TextEdit` ne sait pas représenter, et
  la marge doit numéroter les lignes **logiques** même repliées. Un `Galley` egui par ligne
  logique (`rendu::job_ligne`) ; seules les lignes visibles sont mises en page à chaque image,
  les autres sont placées d'après les rangées déjà mesurées pour le même texte (cache par
  empreinte, vidé quand la largeur change), sinon estimées (chasse fixe). Note de 5 000 lignes :
  ~0,3 ms par image et ~3 à 6 ms par frappe en debug (test `note_de_5000_lignes_seules_les_visibles`).
- Police (D-027, `polices.rs`) : **Consolas** lue au démarrage dans `%WINDIR%\Fonts`
  (`consola`, `consolab`, `consolai`, `consolaz` : vrais gras, italique, gras italique), ni
  téléchargée ni embarquée ; si l'un des quatre fichiers manque, repli entier sur **Hack** (chasse
  fixe d'egui, licence MIT + Bitstream Vera) avec gras et italique synthétiques — jamais un
  mélange, les chasses diffèrent. Le choix est rangé dans le contexte egui
  (`polices::courantes`), donc valable pour toute zone de rédaction. 14 px ; rangées de **22 px**
  avec les deux polices (`TextFormat::line_height`, glyphes centrés par `centrage`, FR-140) ; numéros en 12 px. L'avance d'un caractère est mesurée sur une mise en page
  réelle (`rendu::avance`), `glyph_width` ignorant l'arrondi au pixel.
- `centrage.rs` (FR-140) : egui 0.32 pose le haut de la police en haut de la boîte de
  `line_height` (tout l'espace en plus tombait sous le texte ; `valign` ne répartit que l'écart
  entre boîtes d'une même rangée). `centrage::centrer`, appliqué à chaque galerie de ligne (texte
  et second passage du gras, notes rapides et page), descend après coup les glyphes de chaque
  rangée (positions et quadrilatères du maillage, au pixel physique) pour centrer la boîte de
  ses polices ; texte tout centré (notes rapides) d'abord posé sur une seule ligne de base
  (« Petit »). Rangées, abscisses et fonds inchangés (clic, sélection, curseur) ; souligné
  remonté au bas de la boîte des polices (un seul niveau par rangée, émoji compris), barré au
  milieu du texte. La galerie d'egui (partagée avec son cache) n'est jamais modifiée : la copie
  centrée est gardée par adresse tant qu'elle sert (`centrage::centree`, cache de la mémoire
  d'egui), donc pas de recopie à chaque image ni de nouvel examen par les polices de secours. Numéros de la marge et puces posés sur la ligne de base de la première rangée
  (`centrage::ligne_de_base` ; un glyphe sous 80 % de la plus grande hauteur de police de la
  rangée — un indice — n'y compte pas, « Petit » et la chasse fixe si). Tests : `tests_centrage.rs` (galeries peintes, zooms 50–300 %,
  écran à 219 %, Hack, chapeau, japonais, page ; captures avec `NOTE36_APERCUS`).
- `mesures.rs` : constantes de la maquette (barre d'état 22 px, texte 14/22, numéros 12, marge
  ≥ 40 px élargie dès 4 chiffres, intérieur 12 px à gauche et 6 px en haut) ; le test vérifie
  aussi la barre de titre (32, `barre_titre`) et la barre d'outils (28, `barre_outils_rapide`).
- `edition.rs` : `Edition` (document, curseur, ancre, génération) et tout ce qui ne dépend pas
  de la mise en page : frappe et collage (fins de ligne `\r\n`/`\r` → `\n`, plusieurs lignes
  passent par `entree` pour suivre les règles des listes et des titres), Entrée, Retour arrière,
  Suppr, copier / couper, flèches, Ctrl+flèches (mots), Début / Fin, Ctrl+A, double-clic (mot),
  clic dans la marge (ligne entière). Les flèches haut / bas suivent les **rangées** affichées
  (`Redaction::rangee_voisine`, abscisse visée conservée).
- `mod.rs` : `Redaction::afficher(ui, &Theme)` — `ScrollArea` (défilement horizontal seulement
  sans retour à la ligne, sans animation pour suivre le curseur) ; fond `fondEdition`, ligne du
  curseur `ligneCourante` sur toute la largeur marge comprise, sélection `selection`, marge
  `margeFond` fixée à gauche de la vue avec bordure droite de 1 px `bordure`, numéros alignés à
  droite `margeTexte` / `margeTexteCourant`. Saisie : `Event::Text` (accents, AltGr, touches
  mortes déjà composés ; AltGr = Ctrl+Alt n'est pas pris pour un raccourci), `Paste`, `Copy`,
  `Cut`, IME (`Preedit` affiché au curseur, `Commit`, position transmise par `IMEOutput`).
  Focus pris au démarrage ; Tab et flèches gardés par `EventFilter`.
- Raccordement (`app.rs`) : en mode rapide, barre d'état vide de 22 px (`fondBarreEtat`, contenu
  FR-040) et zone de rédaction sur une note **en mémoire**, en attendant l'ouverture et
  l'enregistrement des notes (FR-028, FR-039). Le retour à la ligne (`config.retourLigne`) sera
  relié par FR-035.
- **Mises en forme (FR-033)** — `mise_en_forme.rs` (référence `ui/common/TextStyleUi.kt`) : chaque
  ligne devient un `LayoutJob` découpé aux bornes des portions (UTF-16 → octets ; bornes ramenées
  au texte, portions vides ignorées, une borne au milieu d'un émoji le prend en entier) et des
  liens ; pour chaque morceau, les portions qui le couvrent s'appliquent dans l'ordre de la liste,
  la dernière l'emportant pour ce qu'elle fixe (`SpanStyle.merge`). Couleur = palette des 29 ;
  surligneur = palette à 85 %, texte `theme::TEXTE_SURLIGNE` (#1B1D21) s'il n'a pas de couleur ;
  souligné, barré. Exposant / indice à 70 % sur la même rangée (exposant en haut, indice en bas,
  `DESCENTE_INDICE`, FR-143). Taille fixe en mode rapide : `sizeStep`, `taillePt` et alignement
  sont conservés mais rendus en 14 / 22 ; un titre T1–T3 (bloc tout en gras) est gras.
  Avec Consolas, vrais styles ; avec Hack (repli), **gras et italique synthétiques** : italique = inclinaison
  d'egui (`TextFormat::italics`), gras = second passage du texte gras décalé de 0,6 px (les autres
  morceaux y sont transparents ; même chasse, donc mêmes retours à la ligne).
- Puces « • » et numéros « n. » (numérotation continue, `LigneVue::numero`) dessinés devant le
  texte, hors du texte : le texte est décalé d'autant (`Affichee::retrait`), le curseur et les
  clics en tiennent compte.
- `liens.rs` : motif de `ui/common/LinkText.kt` (http(s), www., courriel, téléphone strict de la
  1.13) déroulé à la main (pas de crate d'expressions régulières), même ordre d'essai qu'un moteur
  à retour arrière ; `\w` comprend les lettres accentuées (moteur ICU d'Android). Liens en couleur
  `lien`, **sans soulignement** (FR-144) : un trait de 1 px sous la boîte des polices de la
  rangée seulement au survol (`liens::poser_survol` / `survol` / `souligner`, peint après le
  texte, notes rapides et pages) ou si l'utilisateur l'a souligné ; copiés en HTML, ils ne sont
  plus soulignés ; infobulle « Ctrl+clic pour ouvrir » ; Ctrl+clic → `Context::open_url`
  (`normalizeLink` : `https://`, `mailto:`, `tel:`), ouvert par le système (`webbrowser`
  d'egui-winit) : l'application ne se connecte à rien.
- **Vue complète en mode rapide (FR-038)** — rien ne se perd : couleurs, surligneur, souligné,
  exposant / indice affichés (FR-033, FR-143) ; tailles, alignement, cellules, images et blocs inconnus
  gardés tels quels (test `document_android_sans_perte_apres_une_saisie` sur le document des
  vecteurs : autres blocs identiques en JSON, seules les bornes des portions recalées).
  `hors_rapide.rs` dit si une note porte une mise en forme non proposée ici (`sizeStep` autre
  que « Petit », `taillePt` hors titre, alignement, cellules mises en forme — couleur, surligneur,
  souligné et exposant / indice n'en sont plus depuis FR-143 —, légende d'une image, bloc inconnu ; une image seule n'en est plus depuis
  FR-136) → bandeau de 22 px « Cette note contient des mises en forme
  de la vue complète. » + « Ouvrir dans la vue complète » (id de la note posé dans le contexte
  egui : `prendre_demande_vue_complete` fait basculer `app.rs` (FR-018), `note_pour_vue_complete`
  le garde pour la vue complète de M3) + croix peinte (masqué pour cette note jusqu'à la fermeture de
  l'application).
- Lignes atomiques : le curseur les **saute** (`Edition::aller` / `hors_atomique`, dans le sens
  du déplacement), une suppression de plage les garde (`Document::supprimer`) ; effacer une
  sélection qui les prend les retire (FR-147, voir plus bas). Bloc inconnu :
  « [Contenu d'une version plus récente de 36Note] ». Image : `Redaction::afficher_note(ui,
  theme, Some(Note { id, images, proprietaire, dossier }))` (appelé par `onglets::session`) la
  peint par `Images::afficher` (FR-037) sur un nombre entier de rangées de 22 px (taille de
  `taille_affichee`, mode rapide), selon son alignement ; sans `Note`, libellé « [Image] ».
- Copier / couper (FR-038, défaut de FR-032) : `Edition::copie` rend le texte, un tableau
  entièrement sélectionné en **TSV** (rangées par `\n`, cellules par tabulation), les images ;
  une image sélectionnée seule est copiée **comme image** (`lire_et_decoder` puis
  `Context::copy_image`). **Couper** ne retire une ligne atomique que si elle se recolle telle
  quelle (`selection_recollable`) : une image seule et, en vue complète, un tableau seul sans image
  dans ses cellules. Sinon rien n'est retiré et un avis le dit quelques secondes ; en vue complète
  la sélection est quand même copiée.

- **Barre de mise en forme (FR-034)** — `barre.rs`, appelé par `barre_outils_rapide` dans le
  panneau de 28 px : menus Fichier / Modifier / Affichage grisés (« Bientôt disponible »,
  FR-035), « Niveau de titre » (Titre 1 à 3, Texte), Liste à puces, puis **les boutons de police
  du ruban** (FR-143, mêmes icônes `ruban::bouton_icone` en 24 × 22, mêmes palettes
  `ruban::palette` / `teinte`) : Gras « G », Italique « I », Souligné « S », Barré « ab »,
  Exposant, Indice (sans raccourci ici : Ctrl+= zoome), Couleur du texte (A + palette,
  « Automatique »), Surligneur (+ palette, « Aucun »), Effacer la mise en forme (A₀) ; Lien,
  Tableau (**grille 10 × 10 du ruban**, `ruban::grille`, FR-142 : survol, clic, flèches + Entrée,
  case « Ligne d'en-tête »), Styles (D-061), puis à droite la pastille « Pas de synchronisation »
  (jusqu'en M4) et ⚙. **Fenêtre étroite** (revue de FR-143) : le texte de la synchro passe
  d'abord en infobulle, puis les éléments de la fin qui ne tiennent plus (`barre::Element`,
  largeurs calculées avant le dessin, `repartir`) passent, dans l'ordre, dans le menu « » »
  posé en fin de barre : mêmes actions (une étape chacune), raccourcis montrés, Couleur,
  Surligneur, Tableau (grille, case « Ligne d'en-tête », clavier), Styles et Niveau de titre en
  sous-menus (`ruban::contenu_palette`, `ruban::contenu_grille`, `menu_styles::liste`) ; le
  menu défile au lieu de remonter sur la barre. Rien n'est jamais coupé (testé à 400, 600, 760
  et 1200 points, à 100 % et 219 %). Couleur, surligneur, effacement et tableau passent par
  les actions du ruban (`agir_ruban`) : une étape d'annulation chacune. La barre est dessinée avant la zone et ne touche pas au document : la zone
  affichée publie son état (`EtatBarre`, image courante) dans le contexte egui, la barre dépose
  l'action cliquée que la zone prend et applique dans la même image ; sans zone affichée (note
  verrouillée, aucun onglet) tout est grisé. Boutons enfoncés selon `entierementEn`.
- Actions (`edition.rs`) : Gras / Italique / Barré = `TextStyles.basculer` sur la sélection, sinon
  le mot sous le curseur, sinon rien ; à travers les blocs par `Document::basculer_attribut` /
  `entierement_en` (lignes atomiques ignorées). Titre et puces sur les lignes visées
  (`definir_niveau_titre`, `basculer_liste`). Lien (D-003) : fenêtre « Adresse », adresse en
  clair (`https://` ajouté devant un nom de site nu), avec une sélection `sélection (adresse)`.
  Grisé sur une ligne atomique. **Titre d'une note rapide (D-001, `Edition::titre_simple`,
  fixé par la zone d'après `titre_en_gras`)** : aucune mise en forme de caractère ni de
  paragraphe sur la ligne 0 — plage de style et lignes visées bornées à partir de (1, 0),
  boutons grisés (`EtatBarre::possible` faux) et raccourcis sans effet quand seul le titre est
  visé ; Lien reste permis (`EtatBarre::lien`) ; le gras du titre (D-030) n'est qu'un rendu.
  Copie (FR-038) : une sélection étendue vers le bas jusqu'à une ligne atomique la prend en
  entier (le curseur passe au début de la ligne suivante ; dernière ligne : prise aussi).
  Raccourcis : Ctrl+B, Ctrl+I, Ctrl+U, Ctrl+K, Ctrl+Maj+X (qui arrive en
  `Event::Cut` : egui-winit prend tout Ctrl+X pour couper ; Maj tenue → Barré).

- **Annuler / rétablir (FR-041)** — `note36-core::historique` (portage d'`EditorHistory.kt`,
  réutilisable par la vue complète) : instantanés blocs + curseur, frappes du même bloc
  regroupées sous 1,2 s d'intervalle et 6 s par groupe, 120 états au plus, horloge donnée par
  l'appelant (ms). `Edition` relève **une action par événement** (`enregistrer(ms,
  regroupable)`) : texte, saisie composée, Entrée, Tab, effacements se regroupent ; collage,
  coupe, mise en forme, lien, titre, puces font chacun une étape. Une modification que
  l'historique n'a pas relevée (document remplacé par `Contenu::recharger`, FR-039) le remet à
  zéro au début de l'image suivante (`suivre_historique`, indicateur `historique_efface` pour
  la barre d'état FR-040). Ctrl+Z, Ctrl+Y, Ctrl+Maj+Z ; `barre::Action::Annuler / Retablir` et
  `EtatBarre::annuler / retablir` pour le menu Modifier (FR-035). Onglet fermé : `Drop` de
  `Redaction` range l'historique dans le contexte egui sous l'id de la note ; rouverte pendant
  la session avec le même texte, la note le reprend. Note protégée : rien n'est rangé, son texte
  ne survit pas à l'onglet. Mémoire : un instantané = copie des blocs
  (~0,2 Mo pour 5 000 lignes, 120 au plus).

- **Édition et zoom (FR-035, partie D-030)** — titre (ligne 0, `Item.title`) en gras à l'écran
  sans portion enregistrée (`Redaction::titre_en_gras`). Lignes (`Document::dupliquer_ligne`,
  `supprimer_ligne`, `deplacer_ligne`, par `morceaux` / `assembler`, mise en forme suivie ;
  une ligne atomique ne bouge pas et se franchit : la ligne passe de l'autre côté en bloc à
  part) : Ctrl+D, Ctrl+Maj+L (D-029), Alt+↑ / Alt+↓. Zoom du texte seul : `rendu::Gabarit`
  (polices + zoom : texte 14 × z, rangées `round(22 × z)`, numéros 12 × z), zoom commun aux
  onglets dans le contexte egui (`redaction::zoom` / `definir_zoom`, ramené au cran le plus
  proche de `zoom::CRANS`, FR-123) ; Ctrl++ / Ctrl+= / Ctrl+− / Ctrl+0 sont consommés par la
  zone avant le zoom de toute l'interface d'egui ; Ctrl+molette sur la zone
  (`zoom::suivre_molette` : un cran de molette = un cran de zoom). Pour les menus (agent application) :
  `barre::demander_action` avec `Couper` / `Copier` / `Coller` (→ `ViewportCommand::Request*`),
  `ToutSelectionner`, `DupliquerLigne`, `SupprimerLigne`, `MonterLigne`, `DescendreLigne`,
  `ZoomAvant`, `ZoomArriere`, `Zoom100`, `Annuler`, `Retablir`.

- **Tableaux (FR-036, `redaction/tableau.rs`)** — bouton Tableau : `Document::inserer_tableau`
  (2 × 2 avec en-tête à la ligne du curseur ; texte coupé au curseur, portions comprises ;
  paragraphe vide ajouté s'il n'y a pas de texte après), une étape d'annulation. Grille
  compacte sur une ligne logique numérotée qui occupe des rangées entières comme une image
  (`Grille` : colonnes d'après le plus long texte, 48 à 260 px, réduites pour tenir ; texte
  13 px, rangées de 20 px à 100 %, zoom suivi ; seules les rangées visibles sont peintes ;
  grilles en cache par génération, largeur, zoom, mesures de la police). **Repli du texte
  (FR-122)** : le texte d'une cellule passe à la ligne dans sa colonne, comme sur Android ; une
  rangée grandit d'un interligne de la police par ligne repliée (`Grille::hauts`, bords de
  rangée variables ; `rangees_de_texte` imite le repli d'egui — dernier blanc, tiret,
  ponctuation, n'importe où — sur des avances de chasse fixe, sans mise en page de chaque
  cellule) ; le texte est mis en page à sa hauteur de ligne naturelle et centré dans la cellule
  (`job_cellule`, `origine_texte` : une hauteur de rangée imposée posait le haut des glyphes au
  bord, et l'accent de « É » était rogné en Consolas). Saisie : clic → `TextEdit` multiligne
  sans touche de saut de ligne (`return_key(None)`, le texte s'y replie comme dans la cellule ;
  les sauts de ligne d'un texte collé y deviennent des espaces, comme dans l'ancien champ d'une
  ligne ; ceux que la cellule portait déjà restent) posé sur la cellule (`CelluleEnCours`), recopié
  par `definir_cellule` (portions recalées, aussi à l'affichage) ; son identifiant egui est propre à
  la zone et au tableau (`id_cellule`), et egui oublie son état dès que la saisie change de
  cellule : ni curseur ni annulation ne passent d'une note à l'autre ; Tab / Maj+Tab / Entrée / ↑ / ↓ / Échap selon `tableau::suivante` (Tab sur la
  dernière : nouvelle ligne ; Échap ou ↓ en bas : sortie sous le tableau). Menu contextuel :
  lignes, colonnes, tri (`TableData`), chacune une étape d'annulation ; bornes 5 000 × 100
  (entrées grisées, message 4 s). Mises en forme des cellules venues d'ailleurs affichées,
  jamais perdues (elles suivent insertions, suppressions et tris).

- **Actions des menus (FR-108)** — `barre::Action::CollerSansMiseEnForme` (Ctrl+Maj+V, arrive
  en `Event::Paste` : le collage du mode rapide est toujours du texte brut, l'action demande
  `ViewportCommand::RequestPaste`), `AtteindreLigne` (Ctrl+G : fenêtre « Atteindre la ligne »,
  numéro de 1 au nombre de lignes, message hors bornes, ligne atomique sautée),
  `InsererDateHeure` (F5 sans modificateur : `redaction::date_et_heure`, `jj/MM/aaaa HH:mm`
  à l'heure du poste par `fuseau::du_poste` (FR-093), une étape d'annulation), `RetourLigne`
  (commun aux onglets dans le contexte egui : `redaction::retour_ligne` /
  `definir_retour_ligne`, coché dans le menu par `EtatBarre::retour_ligne`). `menus::consommer`
  ne prend un raccourci que si ses touches de modification sont exactement celles de la table
  (`Modifiers::matches_exact`).

- **Rechercher / remplacer (FR-042)** — modèle dans `note36_core::remplacement` (port de
  `PageWord.remplacerTout` / `compter`) : `occurrences` (options casse, accents par le repli
  de `tableaux`, mot entier ; sans chevauchement, bornes d'origine même à travers une ligature
  ou un accent combinant), `remplacer_texte` (le texte remplaçant hérite des portions du
  remplacé, les suivantes sont décalées en UTF-16), `compter` et `remplacer_tout` (paragraphes,
  listes, cellules de tableau avec leurs portions ; images et blocs inconnus jamais touchés).
  Zone : `redaction/recherche.rs`, barre compacte (`egui::Area` en haut à droite) ouverte par
  Ctrl+F / Ctrl+H (`Action::Rechercher` / `Remplacer`), compteur « 3 / 12 » (occurrences des
  tableaux annoncées à part : remplacées, pas surlignées), Entrée / Maj+Entrée, F3 / Maj+F3 en
  boucle, Échap ; occurrences du texte surlignées (cache par génération, requête, options).
  « Remplacer » remplace l'occurrence sélectionnée puis va à la suivante ; « Tout remplacer »
  rebâtit le document (`Edition::remplacer_tout`) en une étape d'annulation.

- **Page de la vue complète (FR-057)** — `page.rs`, `vue_page.rs` : `EditeurPage::ouvrir(&Item,
  &Trousseau)` (`None` si le coffre est fermé) donne un widget autonome que la colonne des pages
  (FR-055) garde pour la page ouverte : `afficher(ui, &Theme, &mut Images, dossier)`,
  `modifiee()`, `blocs()`, `marquer_enregistree(ms)`, `definir_synchro`, `definir_titre`,
  `proprietaire()` (à libérer dans `Images`), `redaction_mut()` (ruban, FR-059 / FR-060).
  C'est la **même** `Redaction` (mêmes gestes, historique, tableaux, recherche) construite par
  `Redaction::en_page(doc, EnTete)` : seul le rendu change. Une page sans aucun bloc (créée vide
  par l'IA, venue d'ailleurs) s'ouvre sur un paragraphe vide où écrire (`document_de_page`,
  FR-121) ; rien n'est écrit tant qu'on n'y a pas tapé. Notes et pages : un clic bref (appui et
  relâchement dans la même image) place le curseur et donne le clavier comme un clic lent
  (`appui_sur`) ; `demander_focus` attend qu'aucune fenêtre modale ne retienne le clavier.
  `vue_page::mettre_en_forme_page`
  reprend les morceaux de `mise_en_forme` (l'`Effet` porte aussi taille en points, cran et
  position) et rend tout : police proportionnelle embarquée par egui (Ubuntu Light, licence
  libre ; italique incliné, gras par second passage comme Hack), crans d'Android 0,75 / 0,87 /
  1 / 1,25 / 1,5 / 1,9 sur 16 px, taille en points (1 pt = 4/3 px à 100 %, prime sur le cran),
  exposant / indice à 70 % (en haut / en bas de la rangée), interligne 1,45, alignements
  gauche / centré / droite / justifié (`LayoutJob::halign` / `justify`, décalage compté dans
  `Affichee::retrait`), puces et numéros (numérotation continue) dans un retrait de 28 px au
  moins. Page **collée à gauche** (FR-125, `vue_page::cadre_page`) : texte à
  `RETRAIT_GAUCHE` = 24 px du bord de la zone d'édition quel que soit le zoom (titre, date,
  tableaux et images compris), largeur de lecture d'au plus `LARGEUR_TEXTE_MAX` = 780 px
  (zoom compris) qui s'étend vers la droite, `RETRAIT_DROIT` = 24 px dans une vue étroite ;
  toujours repliée ; ni marge de numéros ni ligne courante ; fond
  `fondEdition`. En-tête peint au-dessus du premier bloc : titre 28 px gras (« Sans titre »
  atténué si vide) et « 17 décembre 2026 · modifiée à 14:05 · état de synchro » en 12 px
  atténué (date de création, heure de modification, heure de Paris). Espace de 6 px après chaque
  bloc ; images à leur hauteur exacte (zone `Mode::Complete`), légende en italique atténué
  centrée sous l'image ; tableaux : la grille de FR-036. En page, Ctrl+= ne zoome plus
  (réservé à l'indice, FR-059) ; Ctrl++ / Ctrl+− / Ctrl+0 restent.
- **Saisie et enregistrement d'une page (FR-058)** — les gestes sont ceux de `Edition` /
  `lignes::Document` (Entrée : nouvel élément de liste ou nouvelle ligne du paragraphe ; Entrée
  sur un élément vide termine la liste ; Retour arrière en début de bloc : fusion avec le
  précédent ; flèches et sélection à travers les blocs ; suppression entre blocs qui rejoint le
  reste au premier). Dans les deux modes, un geste qui efface une sélection prenant des tableaux
  ou des images (frappe, collage, Entrée, Tab, Retour arrière, Suppr) retire ces lignes sans
  confirmation (FR-147 : `Edition::retirer_atomiques_de_selection`,
  `Document::retirer_atomique`) puis fait le geste, en une étape d'annulation.
  Enregistrement, mêmes règles que FR-039 : `Operations::enregistrer_page(id, blocs, origine,
  forcer)` (cœur, `rapide.rs`, même transaction que `enregistrer_note_rapide` mais le titre
  est celui de l'origine : un renommage d'ailleurs entre dans la fusion). L'éditeur rend une
  `DemandeEcriture` 400 ms après la dernière modification (`a_ecrire`, 5 s après un échec,
  tout de suite si `presse`), une seule à la fois ; le propriétaire l'exécute (fil d'écriture,
  ou `ecrire_sur_place`) et rend l'issue à `reponse` : écrite ; fusionnée (texte fusionné
  affiché, ou, si l'on a tapé pendant l'écriture, nouvelle fusion à la prochaine) ; conflit
  (bandeau « Cette page a été modifiée ailleurs » : Recharger après confirmation / Garder la
  mienne) ; échec (bandeau rouge, nouvel essai à 5 s). `changement_externe(item, trousseau)`
  recharge la page sans rien en attente (curseur, cellule en saisie et gestes suivent leur texte,
  la sélection n'est gardée que si son contenu est le même : `rechargement.rs`, commun aux notes
  rapides), sinon laisse la prochaine écriture
  fusionner. `etat()` / `non_ecrite()` pour le point et la fermeture de la fenêtre.
- **Ruban de la vue complète (FR-059, FR-060)** — `ruban.rs` : dessiné par
  `EditeurPage::afficher` au-dessus de la page, sur `fondRuban`, en une rangée qui se replie
  (maquette). Groupes Presse-papiers (Coller, Couper, Copier, Annuler, Rétablir), Police (nom
  fixe « Ubuntu », indiqué et non choisi ; tailles `TAILLES_POINTS` + « Automatique » ; Gras,
  Italique, Souligné, Barré, Exposant, Indice ; couleur du texte et surligneur : fenêtre des 29
  teintes + « Automatique » / « Aucun » ; Effacer la mise en forme), Paragraphe (puces,
  numérotation, alignements, niveau de titre) et Insertion (Tableau : grille 10 × 10 et case
  « Ligne d'en-tête » ; Image : grisée tant que le propriétaire n'appelle pas `autoriser_images`,
  puis sélecteur de fichiers, FR-063 ; Lien ; Date et heure). Le ruban est sans état :
  `Redaction::etat_ruban()` (états d'après `entierement_en` et la portion sous le curseur) →
  `ruban::afficher` → `ActionRuban` → `Redaction::agir_ruban` (une action = une étape
  d'annulation, focus rendu à la page). `ruban::afficher_grise` pour une page verrouillée.
  Les deux listes déroulantes (taille, titre) passent d'elles-mêmes à la rangée suivante quand
  elles ne tiennent plus (`place_pour_liste`, FR-127) : une `ComboBox` d'egui ne s'enroule
  jamais, elle sortait du ruban et élargissait la page (513 points pour une vue de 500).
  Couleur, surligneur et taille visent la plage de Gras (sélection, sinon le mot) ; Effacer suit
  `cible` (sans sélection : la portion sous le curseur). Raccourcis propres à la page : Ctrl+U,
  Ctrl+= (indice), Ctrl+Maj+= (exposant, pris avant le zoom), Ctrl+L / E / R / J. Cœur :
  `Document::appliquer_changement`, `effacer_mise_en_forme`, `cible`, `portion_a`, `aligner`
  (`PageWord.aligner`).
- **Presse-papiers HTML (FR-059)** — `html.rs` : copier / couper en page posent le texte brut
  **et** un fragment HTML (CF_HTML, voir FR-062) : paragraphes, listes, tableaux, gras,
  italique, souligné, barré, couleur, surligneur, taille, exposant / indice. Coller en page lit
  le HTML du presse-papiers (balayage manuel tolérant : commentaires conditionnels de Word,
  `<style>` / `<script>` sautés, entités) et garde gras, italique, souligné, barré et couleur
  ramenée à la teinte la plus proche (`teinte_proche` ; gris, noir et blanc ignorés) ; seulement
  si le HTML redonne le texte collé (lettres et chiffres comparés, marques de liste de Word
  comprises : `redonne_le_texte`), sinon collage brut. **FR-122** : les listes (`<ul>` / `<ol>`,
  paragraphes `mso-list` de Word dont la puce ou le numéro est dans `mso-list:Ignore`) deviennent
  des lignes à puces ou numérotées (`Collage::genres`, appliqués par `inserer_mis_en_forme` via
  `basculer_liste`) ; un texte tabulé n'est collé en tableau que si le presse-papiers n'a pas de
  HTML utilisable sans `<table>` (`html_sans_tableau` : les tabulations du texte brut de Word
  sont ses puces) — un tableur ou une page avec `<table>` donne toujours un tableau. Le HTML est
  lu en octets bruts par `clipboard-win` (coupé au premier NUL, UTF-8 tolérant), fragment repéré
  par les commentaires `StartFragment` / `EndFragment`, à défaut par les décalages de l'en-tête ;
  fixture réduite et anonymisée d'un vrai collage Word : `redaction/essais/word-recette.html`.
  Ctrl+Maj+V et « Coller sans mise en forme » collent brut. Les tests passent par un presse-papiers simulé
  (`FAUX_PRESSE_PAPIERS`), jamais par celui du poste.
- **Tableaux de la vue complète (FR-061)** — `tableau_page.rs`, par-dessus la grille de FR-036
  et seulement en page : colonnes à leur **largeur naturelle** (`Grille::de` sans largeur
  maximale) ; un tableau plus large que la page défile seul (`defilement_x` par ligne, barre
  sous la grille réservée dans la hauteur de la ligne, Maj+molette ou molette horizontale au
  survol, la saisie ramène sa cellule en vue ; peinture découpée). **Cellules choisies**
  (`SelectionCellules` : ligne, ancre, fin) par glisser d'une cellule à l'autre, Maj+clic,
  Maj+flèches (depuis une saisie : Maj+↑ / ↓, Maj+← / → au bord du texte), Ctrl+A ; Échap,
  flèches (rouvrent la saisie), Suppr (vide, une étape d'annulation), Entrée / F2, frappe
  (remplace la cellule). **Mise en forme** : Gras… (ruban et Ctrl+B / I / U, y compris dans la
  saisie), taille, couleur, surligneur, Effacer vont aux cellules choisies, sinon à la cellule en
  saisie, par `copie_tableau::styler_cellules` (une seule décision) ; l'état du ruban suit
  `cellules_en`. Un clic sur le ruban pendant une saisie laisse la cellule choisie (la saisie se
  ferme, egui retire le focus à l'appui). **Tri** : flèches ▲▼ au bord droit des cellules
  d'en-tête (`ZONE_TRI`), croissant puis décroissant. Menu contextuel : case « Ligne
  d'en-tête ». Le mode rapide est inchangé.
- **Presse-papiers des tableaux (FR-062)** — copier / couper des cellules : texte tabulé
  (`vers_texte`, `\r\n`, guillemets) et `<table>` avec les couleurs de la palette
  (`vers_html`, `css_teinte`). Sous Windows le CF_HTML est écrit par nous
  (`html::envelopper_cf_html` : en-tête `Version:0.9`, décalages en octets sur 10 chiffres,
  testés) puis posé avec le texte par `clipboard-win` (API sûre, déjà tirée par arboard) ;
  `fragment_cf_html` relit un en-tête. Coller dans des cellules ou dans une saisie (texte à
  tabulations) : la grille vient du `<table>` du HTML s'il a la même forme que le texte
  (`importer_tableau` : rangées Excel sans `<table>`, `<br>`, couleur de la cellule ou de son
  contenu → `teinte_proche`), sinon du texte tabulé (`depuis_texte`) ; `copie_tableau::coller`
  agrandit le tableau, une cellule sans couleur efface la couleur, bornes refusées sans rien
  changer (message des bornes). Hors d'un tableau, en page, un texte à tabulations devient un
  tableau sans en-tête à la ligne du curseur (règle de `VueWord`) ; un tableau entier copié ou coupé
  dans 36Note revient tel quel (`DERNIER_TABLEAU`, en mémoire), tant que le texte et le HTML du
  presse-papiers sont encore ceux de cette copie.
- **Images de la vue complète (FR-063, FR-064)** — `image_page.rs` (règles de
  `ImageStore.kt`) : signature vérifiée avant tout décodeur, seul le décodeur du format reconnu
  (JPEG, PNG, GIF, WEBP, BMP ; HEIC / AVIF refusés avec un message) ; JPEG, PNG, GIF, WEBP de
  16 Mio au plus sans orientation EXIF gardés tels quels (JPEG sans métadonnées) ; sinon
  décodé, redressé (`apply_orientation`), côté > 8 192 réduit, JPEG 92. Mémoire bornée
  d'après l'en-tête (`MEMOIRE_MAX`), panique du décodeur rattrapée. `pivoter` : PNG reste PNG,
  le reste JPEG 92 ; `reecrire_pivotee` réécrit le fichier sous le même id et la même clé
  (`remplacer_chiffre`), dimensions échangées, `version` + 1. `page/insertion.rs`
  (`InsertionImages`, la même pour les notes rapides depuis FR-136) : sources
  (bouton Image → `rfd` multi-sélection ; Ctrl+V relâché (`CtrlV`, même si Ctrl est levé avant V)
  ou « Coller » quand le presse-papiers
  porte une image — PNG — ou des fichiers de l'Explorateur et pas de texte, egui n'émettant
  rien dans ce cas ; fichiers déposés sur la page, cadre d'accent au survol) préparées sur un
  fil à part ; écriture par le propriétaire comme le texte : `a_poser_image` →
  `DemandeImage::executer(dossier)` sur le fil d'écriture → `image_faite` (bloc IMAGE à légende
  vide après le bloc du curseur, paragraphe vide ajouté au besoin, une étape d'annulation ;
  rotation : dimensions, type, version mis à jour). Le bloc n'est posé qu'après l'écriture du
  fichier ; `non_ecrite` attend les images ; bandeau « Image : … » 6 s en cas d'échec ;
  `poser_images_sur_place` pour un propriétaire sans fil. `image_vue.rs` : gestes de l'image (les
  deux modes depuis FR-145), menu clic droit : FR-146 ci-dessous ; taille et déplacement à la
  souris : FR-126 ci-dessous ; `largeurTelephone` jamais touchée. `Edition::inserer_image`, `modifier_image`,
  `supprimer_image`, `ligne_de_l_image`. Dépendances : fonctionnalités `bmp` d'`image` et
  `image-data` d'arboard (déjà compilées par egui-winit, verrou inchangé).
  FR-117 : budget **total** de 1,5 Gio (`memoire_preparation` : fichier lu gardé, décodage
  compté deux fois, quart de tour, tampon flottant de la réduction, copie RGB et sortie du
  réencodage ; `dans_le_budget` avant tout décodage, `png_de_rgba` borné aussi) → « trop
  grande », jamais d'allocation qui échoue au milieu. « Copier l'image » : lecture,
  déchiffrement et décodage par `lancer` (fil à part, panique rattrapée), pixels posés par le
  fil d'interface (`Message::Copie`). Rotation : `a_poser_image` part de la référence actuelle
  du bloc (bloc disparu → rien n'est tourné) ; `image_faite` appelle
  `Edition::suivre_fichier_image` (dimensions, type, `version` de chaque référence à l'image,
  dans le document et dans tout l'historique via `Historique::modifier_tous`, sans étape
  d'annulation) : annuler / rétablir et un bloc supprimé pendant la rotation gardent des
  proportions justes.
- **Images : taille et déplacement à la souris (FR-126)** — référence Android : `Models.kt`
  (`ImageRef`), `ImageBlock.kt`, `assets/web/app.js` (`largeurCss`, `poigneesDAngle`),
  `WebApi.taillerImage`. Sens des champs, repris tel quel : `largeurPc` = largeur **propre au
  PC / navigateur** en pixels CSS (= points egui), 0 = automatique (l'image entière, jamais
  au-delà de sa taille d'origine), bornée 48..8000 (D-062) ; `largeurTelephone` = fraction de la largeur
  de l'écran du téléphone, 0 = automatique ; `scale` = ancienne taille commune, plus lue depuis
  Android 1.22. Le PC n'écrit **que** `largeurPc` (Android : « chaque écran garde la sienne ») ;
  `scale` et `largeurTelephone` restent octet pour octet (test au vecteur `0.35` / `0.15`,
  empreinte FR-072 inchangée après un geste abandonné). `image_vue.rs` : un clic **choisit**
  l'image (`choisir_image` : la ligne de l'image est sélectionnée — Ctrl+C, Suppr et la frappe
  suivent les règles de FR-058/FR-093 —, `image_choisie` tant que curseur et ancre n'ont pas
  bougé) ; cadre d'accent et six poignées (coins, côtés gauche et droit, zone sensible 14 pt).
  **Taille** : `largeur_tiree` (coin : projection du déplacement sur la diagonale, proportions
  gardées ; côté : l'horizontale ; image centrée : déplacement compté double), bornée à
  [min(48, max), max] avec max = `largeur_max_agrandie` (FR-138 : 4 × l'origine, au moins le
  texte de la page) ; aperçu en mémoire (`GestesImage::largeur_apercu`
  lu par `taille_image`, référence montrée par `GestesImage::montree`) qui fait couler le texte
  en direct, pourcentage de la taille d'origine affiché ; `largeurPc` écrite au relâchement en
  une étape ; Échap abandonne ; double-clic sur l'image ou une poignée = taille d'origine, puis
  automatique (`images::bascule_double_clic`, FR-138) ; Ctrl+Maj+→ / ← = ±10 % ; sous-menu « Taille de
  l'image » (Agrandir, Réduire, Taille d'origine, Taille automatique). **Déplacement** : glisser
  le corps de l'image ; le pointeur est suivi après la peinture des lignes
  (`suivre_gestes_image`, même image sortie de la vue), frontière désignée = moitié de la ligne
  survolée, ramenée au document d'avant par `ligne_d_arrivee` ; aperçu par
  `Edition::commencer_apercu` / `montrer_deplacement` (toujours recalculé depuis le document
  d'avant : un paragraphe traversé n'est pas coupé pour rien) / `finir_apercu` (une étape
  d'annulation ; Échap remet le document **et** sa génération : rien à écrire) ; pendant
  l'aperçu, `enregistrer`, `suivre_historique`, annuler et rétablir ne font rien, et
  `EditeurPage::a_ecrire` n'écrit pas (`geste_image_en_cours`) ; défilement près des bords
  (40 pt), trait d'accent au-dessus de la place montrée. Revue : perte du focus de la fenêtre
  (`focused`, `WindowFocused(false)`) pendant un glisser = Échap (taille comme déplacement) ;
  image lâchée hors de la fenêtre = Échap ; pendant un glisser, `touche_image` retient tout
  événement (frappe, collage, coupe : ils changeaient l'aperçu) ; raccourcis du menu écrits
  « Ctrl+Maj+Droite / Gauche » par constantes testées (glyphes, typographie). Image
  choisie + Alt+↑ / Alt+↓ : `Edition::deplacer_atomique`. Opération du cœur : `Document::deplacer_atomique(n, avant)` (le
  bloc atomique entier change de place ; visée au milieu d'un paragraphe, `couper` le partage
  comme `PageWord.couper`). Pas de page « en lecture seule » dans la vue complète : une page
  protégée verrouillée montre le formulaire de déverrouillage à la place (D-048).
- **Hauteurs en pixels** (FR-057) : le cache des lignes garde une **hauteur** par ligne logique
  (`Redaction::hauteurs`) au lieu d'un nombre de rangées de 22 px ; en mode rapide c'est
  toujours un multiple de la rangée, en page la hauteur du texte mis en forme (empreinte de
  mesure : texte + portions de taille, alignement, marque, fin de bloc). Seules les lignes
  visibles sont mises en page dans les deux modes (test `seules_les_lignes_visibles_sont_mises_en_page`,
  20 000 lignes).
- **Menu clic droit** (FR-137, `redaction::menu_contextuel`) : un seul menu pour les notes
  rapides et les pages de la vue complète (même widget). Ouvert au clic droit (au pointeur ;
  une sélection reste, sinon le curseur va au point cliqué ; jamais de sélection au glisser du
  bouton droit) ou par Maj+F10 (au curseur) ; `Popup` d'egui de genre menu, id `zone.with("menu-texte")`,
  ancré par `PopupAnchor::Position` (la cible — lien, image — est gardée dans le contexte egui
  à l'ouverture) ; Échap et un clic ailleurs le ferment ; tant qu'il est ouvert, la frappe ne
  va pas au texte. Une cellule de tableau (FR-036) garde son menu. La touche Menu du clavier n'arrive pas à egui (egui-winit 0.32 ne traduit pas
  `NamedKey::ContextMenu`) : Maj+F10 la remplace (D-063). « Effacer la mise en forme » (FR-143,
  libellé `ruban::LIBELLE_EFFACER`) suit le bouton A₀. Les actions déjà connues passent par `Redaction::agir` ; les
  nouvelles (`redaction/edition/operations.rs`, textes purs dans `edition/textes.rs`) : casse
  caractère par caractère, seulement à longueur UTF-16 égale (les portions restent exactes) ;
  tri en ordre français (`tableaux::comparer_francais`, nombres selon leur valeur), doublons, lignes vides, inversion :
  le contenu change de place, chaque ligne garde le type de son bloc, les lignes atomiques et
  le titre d'une note rapide ne bougent pas ; case « ☐/☑ » ; ligne de séparation en tirets
  cadratins « — » (le filet « ─ » manque à la police des pages, D-052) ; Markdown enrichi de la
  plage visée. Note protégée : « Enregistrer l'image sous… » prévient que le fichier sera en
  clair (infobulle et titre de la boîte, `Redaction::signaler_note_protegee`, posé par l'onglet
  ou la page). Cœur : `Document::morceaux_des_lignes` / `remplacer_morceaux`
  (`lignes/contenus.rs`), qui réécrivent des lignes sans changer leur nombre, et
  `supprimer_lignes`. Une note est souvent un seul bloc : ces opérations, le collage
  (`Edition::inserer_lignes`) et « Tout remplacer » lisent un bloc une fois, jamais une fois par
  ligne (`edition/tests_grandes_notes.rs`, 10 000 lignes). Chaque choix = une étape d'annulation. « Rechercher dans toutes les notes » dépose sa requête dans le contexte
  egui (`menu_contextuel::prendre_recherche_partout`), prise par la liste ▾ (`onglets::session`)
  ou la recherche globale (`vue_complete::organisation`).

- **Menu clic droit d'une image (FR-146, `redaction/menu_image.rs`)** — le même dans les notes
  rapides et les pages, dans le `Popup` du menu du texte (FR-137) : clic droit sur l'image (son
  corps, `gestes_sur_l_image`, la choisit et dépose `menu_image_demande`, ouvert par
  `menu_contextuel` à la fin de l'image egui) ou Maj+F10 le curseur sur sa ligne (l'image est
  choisie). `Cible.image` présent → `menu_image::afficher` (`EtatImage` → `ChoixImage`,
  `Redaction::appliquer_choix_image`) au lieu du menu du texte ; `Redaction::menu_image` = image
  du menu ouvert. Contenu : Couper l'image (copie comme image puis bloc retiré), Copier l'image,
  Supprimer l'image · Enregistrer l'image sous… (note protégée : infobulle « en clair ») ·
  Taille › Taille d'origine (100 %), Ajuster à la largeur (texte visible,
  `GestesImage::largeur_visible`), 50 %, 200 % (de la taille d'origine, D-062), Agrandir,
  Réduire, Taille automatique · Faire pivoter › à gauche, à droite (`ActionImage::Pivoter` :
  même id, même clé, `version` + 1, comme `ImageStore.pivoter` ; tous les formats affichables
  s'y prêtent — un GIF garde sa première image et repart en JPEG, comme Android) · Aligner › à
  gauche, au centre, à droite (`Block.alignement`) · Monter / Descendre d'une ligne
  (`Edition::deplacer_atomique`, jamais au-dessus du titre) · Remplacer l'image… (sélecteur
  d'un fichier, `ActionImage::Remplacer` → `page/insertion.rs` : `Destination::Remplacer(id)`
  portée par `TravailImage::Poser` ; une fois le fichier écrit, `Redaction::remplacer_image`
  change la référence du bloc, qui garde id, alignement et légende ; image neuve à sa taille
  d'origine ; l'ancien fichier reste, Ctrl+Z le rend) · pied « 1 920 × 1 080 pixels · PNG ·
  245 Ko » (poids d'après la taille du fichier chiffré, `octets_d_apres_le_fichier`, lu à
  l'ouverture). Chaque choix = une étape d'annulation ; disque et décodage par le propriétaire
  (`InsertionImages::gestes`), entrées grisées sans lui (« Indisponible ici »). Glyphes et
  typographie testés (D-052, FR-119).
- **Images des cellules de tableau (FR-141, D-064, `redaction/images_cellules.rs`)** — modes
  rapide et page. `tableau::Grille::avec_images` (pixels par point dans la clé du cache des
  grilles) : `taille_image_cellule` (automatique = origine bornée à `IMAGE_AUTO_MAX` = 260 ×
  zoom, sinon `largeurPc` × zoom), colonne élargie pour l'image, image réduite avec sa colonne
  quand le tableau est réduit à la zone ; `Grille::images` (rectangles depuis le coin),
  `bande_texte` (le texte d'une cellule à images est centré dans sa bande, en haut ; le champ de
  saisie s'y pose ; **sans texte et hors saisie, pas de bande** : l'image part de la marge du
  haut — la cellule en saisie à images entre dans la clé du cache, `CleGrilles`),
  `image_au_point`. Peinture après la grille (`Images::peindre_a`, coupée au
  cadre d'un tableau large) ; `coins_tableaux` garde le coin (écran) de chaque tableau peint
  pour le pointeur. `souris_images_cellules` (avant `souris_tableaux`) : clic → image choisie
  (cadre, poignées des coins ; la saisie de la cellule se ferme, le clavier va à la zone),
  poignée tirée → `GesteCellule` (`largeur_tiree`, bornes de D-062, Échap abandonne) →
  `largeurPc` au relâchement, une étape ; clic droit → `menu_cellule_demande` → `Cible.
  image_cellule` → `menu_image::afficher` avec `EtatImage.cellule` (sans Ajuster, Aligner,
  Monter / Descendre) → `appliquer_choix_image_cellule`. Clavier (`touche_image_cellule`, avant
  `touche_image`) : Suppr / Retour arrière, Ctrl+C / Ctrl+X (`ActionImage::Copier` par le
  propriétaire), Ctrl+Maj+→ / ←, Échap. Arrivée : `InsertionImages::sources` — Ctrl+V quand la
  zone **ou le champ de la cellule** a le clavier, « Coller l'image » du menu du tableau
  (`collage_cellule`), fichier déposé sur une cellule (`cellule_a_l_ecran`) →
  `Destination::Cellule { bloc, l, c }` → `poser_image_cellule` (automatique, choisie, une
  étape). Rotation et remplacement retrouvent l'image dans les cellules
  (`Edition::image_de_cellule`, `suivre_fichier_image`, `remplacer_image_cellule`). **Copie
  interne de cellules** (revue, comme Android 1.27) : `copier_cellules` met le texte tabulé et
  le HTML (sans images) au presse-papiers et garde l'extrait à images dans `DERNIERE_COPIE`
  (`tableau_page.rs`, `thread_local` du fil d'interface, mémoire seulement) ; un collage
  (cellules choisies, ou grille collée dans une cellule en saisie) dont le texte est celui de
  cette copie devient `ActionImage::CollerCellules` → `InsertionImages` : un
  `TravailImage::Dupliquer` par image sur le fil d'écriture (`image_page::dupliquer` : nouveau
  fichier, identifiant et clé neufs, octets tels quels), puis `coller_cellules_copiees`
  (`copie_tableau::coller_tableau`) d'un coup, une étape ; sans fil d'écriture, texte et
  portions seulement. Essais :
  `onglets/images_rapides/tests.rs` (4, de bout en bout) et `page.rs`
  (`coller_une_image_dans_une_cellule_choisie_de_la_page`).

### `note36-app::images` — décodage et affichage des images (FR-037) — référence Android : `data/Models.kt` (`ImageRef`), `data/ImageStore.kt`
- `taille.rs` : `taille_affichee(largeurPc, origine, Zone)` d'après `ImageRef.width`/`height`,
  **avant** décodage (aucun sursaut). **Taille d'origine** (FR-138, D-062) = un pixel de l'image
  pour un pixel de l'écran (`Zone::pixels_par_point`). `largeurPc > 0` → cette largeur, **même
  plus large que la page** (la zone défile de côté : `Redaction::largeur_images`), exactement
  l'origine à moins d'un point près ; `0` → min(place, origine, 75 % de la hauteur de la zone ×
  rapport — 50 % en mode rapide), jamais agrandie. Taille en pixels d'écran entiers, coin posé
  sur un pixel entier. Dimensions inconnues : 240 × 135 réservés. Fonctions pour les menus
  (FR-137) : `taille_origine(image, ppp)` (la `largeurPc` de l'origine, 0 si inconnue ou
  < 48 points), `a_la_taille_d_origine`, `bascule_double_clic` (origine ↔ automatique),
  `largeur_max_agrandie` (4 × l'origine, au moins la page, au plus 8 000) ; côté zone,
  `Redaction::poser_image_neuve` (image insérée à sa taille d'origine) et
  `Redaction::image_a_la_taille_d_origine(n, ms)` (une étape d'annulation).
- `decodage.rs` : lecture + déchiffrement (`note36_core::images::lire`, FR-006) + décodage par
  une équipe de 2 fils (`Equipe`), jamais sur le fil d'interface. Format reconnu par sa
  signature (`type_conserve`) et **imposé** au décodeur : JPEG, PNG, GIF (première image),
  WEBP ; tout autre (BMP, HEIC…) → `Echec::Format`, fichier intact. Garde contre les bombes
  (`Limits::max_alloc` 512 Mio) ; réduction au-delà du côté de texture maximal ou de 24 Mpx.
  Crate `image` (D-013) sans fonctionnalités par défaut : `jpeg`, `png`, `gif`, `webp`.
- `Images` (`mod.rs`) : cache de textures par (id, version), plafonné à 256 Mio de pixels
  RGBA ; au-delà, la moins récemment montrée est rendue (jamais une montrée à l'image en cours
  ou la précédente). Chaque image est retenue par des propriétaires (onglets, FR-030) :
  `liberer(onglet)` rend celles que plus personne ne montre. Une nouvelle version (rotation)
  remplace l'ancienne ; une image introuvable est recherchée de nouveau après 5 s.
- Widget `Images::afficher(ui, &ImageRef, &Zone, propriétaire, &Theme)` : place réservée, décodage
  demandé seulement si visible, cadre d'attente, puis texture (filtrage linéaire, mipmaps) ;
  cadres « Image introuvable » (fichier absent, clé invalide) et « Image non affichable
  (format) ». Il ne reçoit l'`ImageRef` qu'en lecture : ni le fichier ni le bloc ne changent
  (test d'empreintes). Raccordement : ligne atomique des notes rapides (FR-032/033), bloc de la
  vue complète (FR-057).
- Seule exception au « pas de couleur littérale » : `theme::TEINTE_NEUTRE` (blanc, teinte qui
  peint l'image telle quelle), et la conversion des pixels `ColorImage::from_rgba_unmultiplied`.

### `note36-app::onglets` — onglets des notes rapides (FR-030)
- `Onglets<T>` (`mod.rs`) : liste ordonnée + actif, sans egui ni magasin ; `ouvrir` (après
  l'actif, ou active l'existant), `fermer` (voisin de droite sinon de gauche), `suivant` /
  `precedent` en boucle, `deplacer` (glisser-déposer), `accorder` (ferme les onglets des notes
  disparues, suit titres et protection). Fermer un onglet ne touche jamais la note.
- `barre.rs` : dessin dans la zone centrale de la barre de titre (`barre_titre::afficher`) :
  26 px de haut, 140 px rétrécis jusqu'à 80 px puis flèches ‹ › et molette, coins supérieurs
  de 6 px ; actif sur `ongletActif`, texte `texte` en gras simulé (texte redoublé d'un
  demi-point : la police intégrée n'a pas de graisse) avec la croix peinte
  `icones::peindre_bouton_croix` (infobulle « Fermer l’onglet (Ctrl+W) », FR-125) ; clic du milieu ferme ; point de
  6 px si `etat_enregistrement(id)` le dit (FR-039) ; « Sans titre » en italique, 🔒 devant une
  note protégée ; « + » et liste (flèche peinte, FR-127 ; titre, date, recherche FR-012 limitée
  au dossier rapide).
  Le dessin rend des `ActionOnglet`, la session les applique.
  Disposition (FR-133, `disposition(n, zone)`) : « + » **juste après le dernier onglet** (après
  la flèche › quand ils défilent), « ▾ » au bout de la barre, et toujours au moins
  `ESPACE_DEPLACEMENT` = 32 points de vide entre les deux, où la fenêtre se glisse et s'agrandit
  d'un double-clic (le fond de `barre_titre`).
- `glisser.rs` (FR-133) : glisser flottant commun aux onglets rapides et aux onglets de
  sections de la vue complète. L'onglet saisi est peint sur un calque `Order::Tooltip`, avec une
  ombre et 2 points d'élévation, et suit le pointeur (horizontalement, borné à la bande des
  onglets) ; l'**aperçu** `ordre_apercu(n, de, vers)` range les autres, dont la place est animée
  (`anime`, 120 ms, `animate_value_with_time`) : en rangs pour les onglets rapides (de largeur
  égale ; un redimensionnement ne fait rien glisser), en points autour d'un glisser seulement
  pour les sections (largeurs variables, passage à la ligne : place visée par `place_visee`,
  sens de lecture, sans oscillation). Le rang flottant est noté sans animation pendant le
  glisser : au lâcher, l'onglet se pose en partant de là. L'ordre enregistré ne change qu'au
  lâcher (`ActionOnglet::Deplacer`, `Action::Reordonner`) ; Échap (lue dans les événements bruts :
  le glisser-déposer d'egui la consomme quand un objet est porté) ou un lâcher hors de la barre
  (`lacher_dans`, 8 points de marge) annulent. Sections : état dans la mémoire d'egui, id fixe
  par section (l'ordre affiché change pendant le glisser), ordre déposé montré tant que le fil
  d'écriture ne l'a pas rendu (2 s au plus) ; une page portée sur un onglet de section s'y range
  toujours (glisser-déposer d'egui).
- `session.rs` : `SessionRapide` ouverte à la première vue rapide (dossier rapide FR-028,
  `Trousseau` de la session, cache `Images` libéré par `proprietaire_images(id)` à la
  fermeture d'un onglet). Veille de `36note.json` (≤ 250 ms) → `rafraichir` : onglets des
  notes supprimées ailleurs fermés, notes changées ailleurs et non modifiées ici relues. Sans
  onglet : « Nouvelle note (Ctrl+N) » et la liste des notes rapides, aucune note créée
  d'office. Raccourcis Ctrl+N, Ctrl+Tab, Ctrl+Maj+Tab. Le document affiché est
  `blocs_affiches(Item.title, blocks)` (D-001) ; titre d'onglet = première ligne vivante, et
  seulement si elle est vide, première ligne du corps (`titre_depuis_blocs`, note ancienne ou
  venue d'ailleurs, D-029).
- `enregistrement.rs` (FR-039) : `enregistrer_notes_si_du` à chaque image (les deux modes) note
  les frappes (`Edition::generation`) et écrit 400 ms après la dernière
  (`Operations::enregistrer_note_rapide`, voir `note36-core::rapide`) ; point `EnAttente` tant
  que `generation != generation_enregistree`. Échec → bandeau rouge (`theme.erreur`), nouvel
  essai 5 s après, texte gardé. `Conflit` → bandeau « Cette note a été modifiée ailleurs »
  (Recharger avec confirmation / Garder la mienne = `forcer`). `Fusionnee` ou note relue sans
  texte en attente → `Contenu::recharger` (document remplacé, curseur et ancre bornés). Note
  supprimée ailleurs avec texte en attente → `recreer_note_rapide` (par le fil d'écriture),
  l'onglet suit le nouvel id ; note protégée alors que le dossier rapide n'est dans aucun coffre →
  `IssueNote::ProtectionPerdue`, rien d'écrit (elle le serait en clair), texte gardé et bandeau.
  « Supprimer la note » écrit d'abord le texte en attente, puis supprime à la réponse ; conflit ou
  échec : la note reste. « Garder la mienne » n'écrase que la version montrée : une version
  encore plus récente revient en `Conflit` (`note36-core::rapide`).
  `tout_enregistrer` (Ctrl+S, bascule de mode, fermeture, `App::save`) **envoie** sans
  attendre ; `en_attente`, `bloquee`, `non_ecrites`, `montrer_non_ecrite` servent la fermeture.
- `ecrivain.rs` (FR-105) : **un** fil `36note-ecriture`, une file `mpsc` de `Demande` (texte
  d'une note, onglets de `config.json`, nouvelle note) → `Reponse`, exécutées dans l'ordre par
  `executer` ; chaque réponse réveille l'interface (`request_repaint`). Le magasin et le
  trousseau sont partagés (`Arc<Magasin>`, `Arc<Trousseau>`). Une seule écriture par note à la
  fois (`Contenu::en_vol`, point `EnCours`) : ordre garanti, chaque écriture part de la version
  rendue par la précédente. Frappe pendant l'écriture : gardée, la note reste modifiée et
  repart ; après une `Fusionnee`, le texte envoyé devient l'origine de la prochaine écriture
  (nouvelle fusion, rien de perdu). L'interface ne prend plus le verrou du magasin, sauf à
  l'ouverture de la session (dossier rapide, première note). Destruction : la file est vidée,
  sauf « Fermer sans enregistrer » (`abandonner`).
- Fermer un onglet modifié : `fermeture` + écriture immédiate ; l'onglet se ferme à la réponse,
  reste ouvert et au premier plan sur un échec ou un conflit.

### `note36-app::onglets::images_rapides` — images des notes rapides (FR-136)
- **Même chemin que la vue complète** : chaque onglet garde un `redaction::InsertionImages`
  (`Contenu::images`, celle de `page/insertion.rs`) ; `images_rapides::afficher` l'appelle
  autour de `Redaction::afficher_note` : `sources` (Ctrl+V relâché quand la zone a le focus,
  « Coller » d'un menu ou du ruban via `Redaction::demander_collage_image`, fichiers déposés
  sur la zone, cadre d'accent au survol), puis `gestes` (copie, enregistrement, rotation
  demandés par la zone : `Redaction::brancher_gestes_d_images` fait passer Ctrl+C d'une image
  seule par le fil de préparation, comme en page). Bandeau « Image : … » d'un refus.
- **Écriture** : `SessionRapide::envoyer_images` (à chaque `enregistrer_notes_si_du`) envoie
  `Demande::Image` au fil d'écriture de la session ; `Reponse::Image { page, issue }` →
  `noter_image` → `InsertionImages::faite` : bloc IMAGE posé après la ligne du curseur, à sa
  taille d'origine (`Redaction::poser_image_neuve`, FR-138), une étape d'annulation, puis la
  note s'enregistre comme après une frappe. Onglet fermé ou reverrouillé entre-temps : rien
  n'est posé. `en_attente` de la session attend aussi les images. Note protégée : la clé de
  l'image n'est que dans le bloc, donc dans le contenu chiffré.
- **Dans la zone** (`image_vue.rs`, FR-145) : **le même composant que la vue complète**
  (`gestes_sur_l_image`, FR-126) — un clic choisit l'image (sa ligne est sélectionnée, cadre
  d'accent et six poignées), tirer une poignée la redimensionne (proportions gardées, jusqu'à
  4 × la taille d'origine ou la largeur du texte, D-062 ; aperçu en direct, `largeurPc` écrite
  au relâchement en une étape ; Échap abandonne), double-clic = taille d'origine ↔
  automatique, glisser le corps la déplace entre deux lignes, Ctrl+Maj+→ / ← et Alt+↑ / ↓
  (`touche_image`, désormais dans les deux modes). Le titre (ligne 0, D-001) reste en tête :
  `Edition::deplacer_atomique` et `montrer_deplacement` ne posent jamais une image avant lui
  (`titre_simple`). Pendant un glisser, l'onglet n'écrit rien (`Contenu::echeance` attend la fin,
  comme `EditeurPage::a_ecrire`). Une image plus large que la vue fait défiler la zone de côté
  (`largeur_images`, FR-138). Retour arrière, Suppr, Couper (image seule) l'effacent en une
  étape (`Redaction::traiter` : les tableaux et blocs inconnus restent protégés, FR-038) ;
  Ctrl+Z la rend. Avant FR-145, le clic était lu sans widget et le clic droit sur l'image
  n'ouvrait rien : le widget de l'image (`Images::afficher`, `Sense::click`) le prenait avant la
  zone ; le corps de l'image (`Sense::click_and_drag`, posé par-dessus) le reçoit désormais.
- Tests : `onglets/images_rapides/tests.rs` (presse-papiers simulé par
  `redaction::simuler_presse_papiers`, jamais le vrai).

### `note36-app::onglets::session` — onglets restaurés (FR-031)
- `SessionRapide::ouvrir` rouvre `config.ongletsOuverts` dans l'ordre (ids disparus ignorés),
  `ongletActif` au premier plan ; dossier rapide sans aucune note → une note vide créée et
  ouverte, jamais ensuite.
- `enregistrer_si_du` envoie `ongletsOuverts` / `ongletActif` au fil d'écriture 300 ms
  (`DELAI_ENREGISTREMENT`) après le premier changement non écrit (la fenêtre est réveillée à
  temps) ; `enregistrer_maintenant` tout de suite (Ctrl+S, fermeture). Deux fenêtres rapides : la dernière
  qui écrit l'emporte.
- Une `Redaction` par onglet, dessinée sous `ui.push_id(note)` : curseur, sélection,
  défilement et focus gardés par onglet pendant la session.

### `note36-app::menus` — menus et table centrale des raccourcis (FR-035, D-029, D-030)
- `TABLE` : **seule source** des commandes du mode rapide (menu, groupe, libellé, raccourcis,
  `Porteur::Application` ou `Porteur::Redaction`, fiche livrée). Les menus Fichier / Modifier /
  Affichage (`egui::containers::menu::MenuButton`, raccourci affiché par `shortcut_text`) sont
  dessinés par `barre_outils_rapide` à gauche de la mise en forme (titres à 6 px du bord, marge
  intérieure 8 px, écart 4 px ; cadre au survol seulement, `frame_when_inactive(false)`,
  FR-121) ; Alt+F / Alt+M / Alt+A les ouvrent (`Popup::open_id`). Élément non livré ou pas
  encore branché : grisé, infobulle
  « Bientôt disponible » (`redaction::barre::BIENTOT`).
- `consommer` lit le clavier avant les widgets, pour les seules commandes de l'application, la
  plus spécifique d'abord (egui accepte une touche Maj en trop). `consommer_exact` retire aussi le
  `Text` de la même frappe : sous Windows, egui-winit envoie Alt+F comme `Key { F, Alt }` suivi
  de `Text("f")` (FR-121 : la lettre ne s'écrit plus dans la note ou la page). AltGr arrive sans
  Ctrl ni Alt (winit les retire quand AltGr est enfoncée) : la touche puis « € » s'écrivent
  normalement ; Ctrl+Alt gauches n'apportent aucun texte (egui-winit l'écarte dès que Ctrl est
  enfoncé).
  Les commandes de la zone de
  rédaction gardent leurs touches ; un clic de menu passe par `vers_action` →
  `redaction::barre::demander_action`.
- `app.rs` : `executer` (Ctrl+N, Ctrl+W → `SessionRapide::fermer`, Ctrl+Maj+T →
  `rouvrir_ferme`, Ctrl+S → `tout_enregistrer`, Supprimer la note… → confirmation puis
  `supprimer_note` : écriture en attente, puis `Demande::Supprimer` à sa réponse, Ouvrir dans
  la vue complète / Vue complète → bascule, Ctrl+Q → `ViewportCommand::Close` donc la
  fermeture sans perte, Ctrl+Maj+K → Couleurs, Nouveautés, Ctrl+Tab / Ctrl+Maj+Tab).
- Zoom du texte : `config.zoomRapide` (absent = 100 %), relu à l'ouverture de la session
  (`redaction::definir_zoom`), écrit par le fil d'écriture 0,5 s après le dernier changement
  (`SessionRapide::suivre_zoom`) ; `zoom_with_keyboard` d'egui coupé. Lancée directement en vue
  complète (mode rapide jamais ouvert dans le processus), la vue complète le relit à son
  ouverture et l'écrit elle-même (`VueComplete::suivi_zoom` / `suivre_zoom`, même
  `Demande::Zoom`) ; la session rapide ouverte après coup garde le zoom affiché (FR-123).

### `note36-app::zoom` — crans, molette et curseur de zoom (FR-123)
- Crans `CRANS` : 50, 60, 70, 80, 90, 100, 110, 120, 130, 140, 150, 175, 200, 250, 300 %.
  `cran_proche` (à égale distance, le plus petit ; illisible → 100 %), `cran_suivant`,
  `cran_precedent`, `crans_plus_loin`. Un réglage hors liste écrit par l'ancienne version
  (10 en 10 jusqu'à 300 %, ex. 160 %) est ramené au cran le plus proche (150 %), puis réécrit.
- Molette : winit (Windows) rend un cran en `LineDelta(0, ±1)` (120 unités = 1 ligne) ; egui
  le multiplie par `line_scroll_speed` (40 points) et, Ctrl tenu (`zoom_modifier`), l'étale sur
  plusieurs images (lissage de 0,1 s) en `zoom_delta = exp(scroll_zoom_speed × points)`. Le
  cumul (`CumulMolette`, dans le contexte egui, une lecture par passe) additionne
  `ln(zoom_delta) / (line_scroll_speed × scroll_zoom_speed)` = des fractions de cran ; à ±0,5 un
  cran de zoom est franchi et un cran entier retiré (le reste du même cran ramène à zéro) ; au
  plus un cran par image (`request_repaint` s'il en reste) ; fraction oubliée après 0,5 s sans
  molette. Avec Ctrl, egui ne verse rien dans `smooth_scroll_delta` : la page ne défile pas.
- Curseur (`curseur`) : composant unique des deux barres d'état, posé tout à droite (disposition
  gauche → droite forcée) : « − » (Zoom arrière (Ctrl+−)), curseur aimanté (100 % au
  milieu ; crans de 50 à 100 % réguliers sur la moitié gauche, de 100 à 300 % sur la droite ;
  clic, glisser, ← / → quand il a le focus, sans que les flèches déplacent le focus :
  `set_focus_lock_filter` comme `egui::Slider`), « + » (Zoom avant (Ctrl++)), pourcentage de
  largeur fixe cliquable (Revenir à 100 % (Ctrl+0)). Largeur du curseur : `LARGEUR_VUE_COMPLETE`
  (154 px, 8 px au moins entre deux crans voisins) et `LARGEUR_RAPIDE` (118 px, 6 px : la barre
  du mode rapide n'a pas la place de 8 px à 480 px de large). Les deux barres posent leur droite
  d'abord (zoom, puis l'état ou la synchro et les mots) et la gauche ensuite dans la place qui
  reste, tronquée : rien ne passe sous le réglage, même à la largeur minimale (testé à 480 px). Lit le zoom commun à chaque image : suit le
  clavier et la molette. Couleurs du thème (`survol`, `texte`, `texte_secondaire`, `bordure`,
  `texte_attenue`, `accent`).
- `SuiviZoom` : zoom rangé, écriture en vol, 0,5 s de calme (session rapide et vue complète).

### `note36-app::barre_etat` — barre d'état du mode rapide (FR-040)
- 22 px (`redaction::BARRE_ETAT`), texte 11 px, couleurs du thème. À gauche
  `Ln x, Col y · n car. (sél. k)` (`comptes` : lignes logiques et colonnes en caractères à partir
  de 1, caractères sans sauts de ligne, lignes atomiques non comptées) ; à droite
  `<dossier rapide> · <nombre de notes> · <état>` (`SessionRapide::infos_barre_etat` : Enregistré,
  Enregistrement… = écriture en vol, Modifié, Erreur d'enregistrement en couleur d'erreur,
  Protégée — verrouillée). `Edition::historique_efface` (FR-041) → « Historique d'annulation
  remis à zéro » 3 s, drapeau remis à faux. Tout à droite, le réglage du zoom
  (`zoom::curseur`, FR-123).

### `note36-app::fermeture` — jamais de texte perdu à la fermeture (FR-039, FR-105)
- `close_requested` (croix, Alt+F4, Ctrl+Q) → `tout_enregistrer` ; s'il reste du texte non
  écrit : `ViewportCommand::CancelClose` et attente, au plus `BORNE` (10 s), fermeture dès que
  tout est écrit. Après la borne, ou tout de suite si `bloquee` (échec d'écriture, conflit qui
  attend un choix) : onglet concerné au premier plan et fenêtre modale « Réessayer » /
  « Fermer sans enregistrer… » (confirmation) / « Annuler ». Décision pure : `decider`.
- **Fin de session Windows** : winit 0.30 ne relaie ni `WM_QUERYENDSESSION` ni `WM_ENDSESSION`
  et Windows n'envoie pas `WM_CLOSE` : `close_requested` n'est pas levé. Seule protection :
  l'écriture 400 ms après la frappe sur le fil d'écriture. Un abonnement demanderait du code
  `unsafe` (sous-classement de la fenêtre), interdit : décision demandée (FR-105).

### `note36-app::fuseau`, `dialogues`, `erreurs` — finitions (FR-093)
- `fuseau::du_poste()` : fuseau réglé dans Windows, lu une fois par processus par
  `reg.exe query` appelé par son chemin complet (`fuseau::chemin_reg` : `%SystemRoot%\System32\reg.exe`,
  FR-119 ; `CREATE_NO_WINDOW`, sans `unsafe`) — nom du fuseau et case d'heure d'été dans
  `TimeZoneInformation`, règle `TZI` dans `Time Zones\<nom>` → `Fuseau::Windows` ; repli sur
  `Fuseau::EuropeCentrale`. Sert à F5, aux notes temporaires, à la corbeille, au journal IA, à la
  synchronisation et à l'export Markdown.
- `dialogues::boite()` : boîte `rfd` rattachée à la fenêtre principale (`noter_fenetre` à la
  création de l'application) ; sans parente dans les tests.
- `erreurs` : crochet de panique (`installer`) qui écrit `36note-erreurs.log` dans le dossier des
  données (heure UTC, version, fil, lieu, message assaini par `message_sans_contenu`, pile ;
  aucun contenu de note ; repart de zéro au-delà de 1 Mio) et le témoin
  `36note-erreurs.nouveau` ; au lancement suivant, bandeau (`afficher_bandeau`) jusqu'à « OK ».
- Tests : `fuseau::du_poste()` rend `EuropeCentrale` (dates attendues indépendantes du poste) ;
  la lecture du registre a son propre test. Les règles « Dynamic DST » des années passées ne
  sont pas lues. La vue complète (dates relatives de `vue_complete/pages.rs`, ligne de la page
  de `redaction/vue_page.rs`) suit aussi `fuseau::du_poste()` (FR-119).
- Typographie (FR-119, `typographie.rs`, tests seulement) : toutes les chaînes du code de
  l'application (`src/`, hors tests, hors `eprintln!`/`println!`, hors HTML/CSS de
  `redaction/html.rs`) ont l'espace insécable **U+00A0** avant « : ; ! ? » et dans « », l'apostrophe
  ’ et les points de suspension … ; U+00A0 aussi avant « ; ! ? » car la fine insécable U+202F
  manque à Ubuntu-Light (police de l'interface d'egui). Le test relit les sources et les menus ;
  les messages d'erreur des bibliothèques et du connecteur IA n'y sont pas soumis.
- Glyphes (FR-127, D-052, `typographie/glyphes.rs`, tests seulement) : toute chaîne affichée
  (sources lues en suivant l'arbre des modules depuis `main.rs`, hors éléments `#[cfg(test)]`,
  messages du journal et des assertions, HTML/CSS de `redaction/html.rs`) n'emploie que des
  caractères que `has_glyph` trouve dans toutes les familles chargées (Ubuntu-Light, Hack, émojis
  d'egui ; styles de Consolas quand Windows l'a). Un caractère absent est peint (`icones`) ou
  remplacé : « Alt+Haut » / « Alt+Bas » au lieu de « ↑ » / « ↓ » dans les raccourcis.
- `icones::pastille` / `pastille_et_texte` / `peindre_pastille` : pastilles d'état peintes
  (disque de 8 points) au lieu du caractère « ● », absent de certaines polices.
- `onglets::corbeille::fenetre_a_le_focus` : Échap ne ferme Corbeille et Modifications par
  l'IA que si la fenêtre avait le focus à la fin de l'image précédente (egui retire le clavier
  dès le début de l'image où Échap est pressé) ; le focus leur est donné à l'ouverture.

### `note36-app::entretien` — corbeille et `meta-pc.json` (D-024)
- `Entretien::au_demarrage` dans `Note36App::new`, donc **avant le premier affichage** et dans
  les deux modes : `purger_corbeille_selon_config` puis `nettoyer_meta_pc` ; `si_du` refait
  l'entretien toutes les 24 h tant que la fenêtre reste ouverte (réveil demandé à l'échéance).
- `nettoyer_meta_pc` : `MetaPc::nettoyer` avec les ids vivants, fichier réécrit seulement si
  quelque chose est retiré ; à appeler aussi après chaque suppression faite par l'application
  (écran de la corbeille, FR-046). Erreurs signalées sur la sortie d'erreur, jamais bloquantes.

### `note36-app::onglets::corbeille` — fenêtre « Corbeille » (FR-046)
- Fichier > Corbeille… (`Commande::Corbeille`) → `SessionRapide::ouvrir_corbeille` : fenêtre
  `EcranCorbeille` (liste antéchronologique : titre, date, origine « Vous » / « IA » /
  « Synchronisation », nombre d'éléments ; élément protégé = titre seul avec 🔒,
  `ResumeEntree::protege`). « Restaurer », « Supprimer définitivement » (confirmation
  « Cette action est définitive. »), « Vider la corbeille » (confirmation avec le nombre).
- Tout passe par le fil d'écriture (`Demande::ListerCorbeille`, `Restaurer`, `Vider`) : la
  lecture de `corbeille.json` prend le verrou. Après `supprimer` : `entretien::nettoyer_meta_pc`
  et `Suppression::avertissement` remonté (bandeau + fenêtre) ; après `restaurer` :
  `MetaPc::oublier` des ids revenus (réécrit seulement s'il les citait). Refus D-031 rendu tel
  quel (« Restaurez d'abord le dossier protégé d'origine »), l'entrée reste.
- Une note rapide restaurée se rouvre en onglet. Une veille de `corbeille.json` (vivante tant
  que la fenêtre est ouverte) relance la lecture : suppression par l'IA vue en direct.

### `note36-app::onglets::modifications_ia` — « Modifications par l'IA » (FR-047)
- Affichage > Modifications par l'IA… : `EcranModificationsIa` (liste antéchronologique : date,
  client, outil, élément, résumé ; filtre « cette note seulement » ; détail ; cases à cocher et
  « Annuler la sélection », de la plus récente à la plus ancienne).
- Le journal est lu **hors du fil d'interface et hors du fil d'écriture** (fil
  `36note-lecture-journal`, `lire_journal` : `JournalIa::lister(500)` sans verrou), puis résumé
  (`resumer` → `ResumeLigne`) : un élément protégé (avant, après ou aujourd'hui) n'a que son
  titre, aucun extrait ; l'interface ne reçoit jamais d'`Item`. Veille de `ia-journal.jsonl` pendant toute
  la session : relu à chaque écriture de l'IA.
- Annulation : `Demande::AnnulerIa { ids }` sur le fil d'écriture (`Operations::annuler`, arrêt
  à la première impossible) ; refus en clair (`raison_annulation` : « Cette note a été modifiée
  depuis : annulation impossible sans perdre ces changements », déjà annulée, coffre fermé,
  D-031). Les onglets sans texte en attente sont relus.
- Barre d'état : `mention_ia` → « modifiée par l'IA il y a 2 min » si la dernière ligne qui
  concerne la note active est une écriture d'une IA non annulée et que rien n'a été écrit
  depuis (`updatedAt` ≤ horodatage + 2 s) ; clic → fenêtre ouverte sur la ligne, filtre posé.

### `note36-app::onglets::protection` — notes protégées en mode rapide (FR-043)
- Onglet d'une note verrouillée : cadenas, titre du porteur (`porteur_de` : la note si elle a
  un `lock`, sinon son `lockOwnerId`), champ mot de passe masqué, « Déverrouiller » / Entrée.
  `SessionRapide::deverrouiller` lance `Trousseau::deverrouiller` (PBKDF2 compatible Android)
  sur un fil `36note-deverrouillage` (indicateur d'attente) ; « Mot de passe incorrect ».
- Saisie dans un `Zeroizing<String>`, effacée dès l'envoi (et en changeant d'onglet) ; l'état
  egui du champ (`TextEditState`) est retiré. Clé seulement dans le trousseau de session
  (`Arc<Trousseau>` partagé avec le fil d'écriture : les écritures de la note sont chiffrées).
  Rien n'est écrit du verrou (`LockInfo.biometric` intact).
- Reverrouillage : `Demande::Verrouiller { porteur }` passe **après** les écritures en file
  (`tout_enregistrer` d'abord) ; à la réponse, les onglets protégés sans texte en attente
  redeviennent verrouillés. Déclencheurs : Fichier > Verrouiller tout (sans raccourci, D-030),
  inactivité `config.reverrouillageMinutes` (0 = jamais ; activité = tout événement d'entrée,
  `noter_activite`, sauf si le délai est déjà dépassé : le geste qui réveille le PC ne le relance
  pas), quitter l'onglet d'un coffre `autoRelock`, fermeture de l'application.

### `note36-app::onglets::parametres` — fenêtre « Paramètres » (FR-045)
- Bouton ⚙ de la barre d'outils → `EcranParametres` (sans session : écran Couleurs). Nom du
  dossier rapide (`verifier_nom` : vide refusé, 200 caractères au plus →
  `Demande::RenommerDossierRapide`, `Operations::renommer_dossier_rapide`), préréglage de thème
  par interface (aperçu immédiat : `Themes::mettre_a_jour`), retour à la ligne, corbeille
  7/30/90 jours, reverrouillage 5/15/60 min/jamais (0) ; liens « Personnaliser les couleurs… »
  (FR-090) et « Nouveautés » (FR-023), version.
- L'écran dessine des `ValeursParametres` relues à chaque image et rend des
  `ActionParametres` ; l'application les applique et la session les écrit par le fil
  d'écriture (`Demande::Reglage(Reglage)`). L'écran Couleurs écrit aussi par ce fil quand la
  session existe.
- Retour à la ligne (FR-108) : rendu à `redaction::definir_retour_ligne` à l'ouverture de la
  session et à chaque relecture ; une bascule du menu Affichage est écrite
  (`suivre_retour_ligne`). Relecture de `config.json` (veille) : `relire_reglages`, sautée tant
  qu'un réglage est en vol (`reglages_en_attente`) pour ne pas revenir à une valeur périmée.

### `note36-app::onglets::temporaires` — notes temporaires (FR-044)
- Purge : `SessionRapide::suivre_temporaires` (appelé par l'application à chaque image) envoie
  `Demande::PurgerExpirees` au lancement puis toutes les 60 s (`INTERVALLE_PURGE`) ;
  `Operations::purger_expirees`, définitif (D-010). Avant l'envoi, les onglets dont la note est
  échue passent `supprimee` (plus d'écriture : un texte en attente recréerait la note, FR-039) ;
  à la réponse `Reponse::Purgees((ids, notes))`, leurs onglets se ferment sans entrer dans
  « Rouvrir » et le bandeau dit « N notes temporaires ont expiré. ».
- `Onglet.expire` (relu par `rafraichir`) : ⏳ devant le titre, infobulle « Expire le … à … » ;
  bandeau 5 min avant l'échéance d'une note ouverte.
- Fichier > Note temporaire… (`EcranTemporaire`) : 1 heure, 1 jour, 1 semaine, 1 mois (même jour
  du mois suivant, borné à sa fin), date choisie `jj/mm/aaaa hh:mm`, « Rendre permanente » →
  `Demande::Expiration` (`definir_expiration`). Dates à l'heure du poste
  (`fuseau::du_poste`, FR-093), comme F5.

### `note36-app::onglets::echanges` — importer et exporter (FR-048)
- Fichier > Exporter… : fenêtre (note active en `.md`, note active ou dossier rapide en
  `.36note`), puis boîte de dialogue `rfd` sur un fil à part (`36note-dialogue-fichier`, réveil
  partagé de la session), nom proposé par `echange::nom_de_fichier_sur`. Le chemin choisi part
  au fil d'écriture (`Demande::Exporter`, après `tout_enregistrer`) : `exporter_vers` →
  `markdown::note_vers_markdown` (clair, refus si verrouillée) ou `echange::exporter` sur
  `sous_arbre` (contenu protégé chiffré), `magasin::ecrire_atomique`. Bandeau « Exporté : … » /
  « Exportation impossible : … ».
- Fichier > Importer… : boîte de dialogue, puis `Demande::Importer` → `importer_depuis` :
  `echange::lire_fichier` (vide, binaire, > 16 Mio refusés ; 128 Mio pour un `.36note`) ; `.36note` →
  `fusion::importer_sauvegarde` vers le dossier rapide (`IssueImport::ChoixRequis` → fenêtre des
  trois stratégies avec la destination, relance avec la stratégie ; `Sauvegarde` → résumé) ;
  autre extension → `markdown::note_depuis_texte` + `creer_note` dans le dossier rapide, ouverte
  en onglet. Refus de coffre (D-028) affichés « Importation impossible : … ».

### `note36-app::coffres_ui` — coffres côté interface, communs aux deux modes (D-042)
- **Un seul trousseau par processus** : `Note36App` le crée (`coffres_ui::nouveau_trousseau`)
  et le donne à `SessionRapide::ouvrir_avec` comme à `VueComplete::ouvrir` (et à leurs fils
  d'écriture). Un coffre ouvert dans un mode l'est dans l'autre ; un coffre refermé par l'un
  (l'ensemble des ids ouverts rétrécit) fait reverrouiller ce que montre l'autre
  (`Note36App::suivre_coffres`) ; « Verrouiller tout » passe par les deux fils.
- `fenetre` : `EcranCoffre` (ci-dessous, `EcranCoffre::pour(base, genre, id, ouvert)`,
  `noter_reponse`), `OperationCoffre`, `executer_coffre`, `Secret`.
- `deverrouillage` : `Deverrouillage` (`lancer` : dérivation sur un fil à part ; `suivre` ;
  `formulaire(ui, theme, id, phrase)`), `porteur_de`, `porteur_dans`, `phrase`.
- `reverrouillage_du`, `reste_avant_reverrouillage` (`config.reverrouillageMinutes`).
- `onglets::coffre` et `onglets::protection` ne gardent que le branchement sur la session.

### `note36-app::onglets::coffre` — poser, changer, retirer un mot de passe (FR-066)
- `EcranCoffre` : « Protéger par mot de passe » (deux saisies identiques, `AVERTISSEMENT_PERTE`,
  « Reverrouiller dès qu'on quitte » = `autoRelock`), « Changer le mot de passe » (actuel +
  nouveau deux fois), « Retirer la protection » (confirmation ; mot de passe si le coffre est
  fermé). Saisies `Zeroizing<String>`, vidées à l'envoi avec l'état egui des champs ;
  transport dans `Secret` (`Debug` muet).
- `SessionRapide::demander_coffre(magasin, Genre, id)` ouvre la fenêtre pour une note ou un
  dossier ; `envoyer_coffre` → `Demande::Coffre(OperationCoffre)` après `tout_enregistrer` ;
  `executer_coffre` (fil d'écriture : dérivation PBKDF2) → `Operations::proteger`,
  `changer_mot_de_passe`, `ouvrir` + `retirer_protection` ; `Reponse::Coffre` → onglets relus
  ou refus montré (« Mot de passe incorrect », « déjà protégé »…).
- Entrée en mode rapide : Paramètres > Notes protégées, pour le dossier rapide
  (`ProtectionDossier`, relu par `rafraichir` dans `LockDossier`). La vue complète a la même
  fenêtre (`coffres_ui::fenetre`) pour ses portefeuilles, sections et pages (FR-111).
- `protection::effacer_texte` : au reverrouillage ou à la fermeture d'un onglet protégé, les
  blocs déchiffrés du document sont repris et leur texte mis à zéro (au mieux : historique
  d'annulation et caches d'egui hors d'atteinte sans `unsafe`).

### `note36-app::images::decodage` — robustesse du décodage (FR-100)
- Dimensions et format de pixel lus dans l'en-tête (`ImageReader::into_decoder`) **avant** de
  décoder ; `memoire_estimee` (tampon décodé + image réduite + RGBA + `ColorImage`) au-delà de
  `MEMOIRE_MAX_PAR_FIL` (600 Mio) → `Echec::TropGrande` (« Image non affichable (trop
  grande) »), sans rien allouer. La réduction se fait avant la conversion RGBA.
- Chaque travail passe par `catch_unwind` : une panique du décodeur → `Echec::Illisible`, le fil
  continue. ⚠️ Inopérant avec `panic = "abort"` (profil `release` actuel) : décision attendue.
- `Equipe` garde la file des demandes elle-même ; un compteur de fils vivants (décrémenté par un
  garde `Drop`, panique comprise) fait relancer les fils manquants à chaque demande et à chaque
  relevé. Plus aucun décodage de repli sur le fil d'interface : si aucun fil ne peut être
  lancé, la demande attend dans la file.

### `note36-core::styles` (FR-026) — référence Android : `data/TextStyles.kt`
- Portage exact de `TextStyles` : `appliquer` (paramètres nommés de Kotlin regroupés dans
  `Changement`), `entierement_en`, `basculer`, `effacer`, `recaler` (remap), `normaliser`,
  `style_a`, `portion_touchant`, `cible` (renvoie `Range<i32>`, fin exclue).
- `Attribut` (`gras`, `italique`, `souligne`, `barre`, `exposant`, `indice`) et, sur
  `StyleSpan`, `est_vide`, `meme_style_que`, `a(attribut)` : déstructuration complète, donc un
  champ ajouté à `StyleSpan` sans y être traité ne compile pas. Les champs inconnus (`extra`)
  comptent comme un attribut (une portion qui ne porte qu'eux est gardée, deux `extra` différents
  ne fusionnent pas) et suivent les morceaux découpés.
- D-040 (FR-115) : « Effacer » (`effacer`) laisse sur la partie effacée une portion qui ne porte
  que les champs inconnus ; vecteur commun avec Android :
  `tests/vecteurs/communs/portions-inconnus.json` (`crates/note36-core/tests/portions_inconnus.rs`).
- Positions en unités UTF-16 ; `recaler` compare les textes unité UTF-16 par unité, comme
  Kotlin (une borne peut donc, comme sur Android, tomber entre les deux moitiés d'un émoji
  remplacé par un autre ; les conversions de `modele::utf16` la ramènent au début du caractère).

### `note36-core::tableaux` (FR-027) — référence Android : `data/Models.kt` (`TableData`)
- Méthodes ajoutées à `TableData` (en place, Kotlin renvoie une copie) : `de_taille`,
  `portions_a`, `ajouter_ligne`, `ajouter_colonne`, `inserer_ligne`, `inserer_colonne` (indices
  ramenés dans les bornes), `peut_inserer_au_dessus`, `supprimer_ligne`, `supprimer_colonne` (une
  ligne et une colonne toujours gardées), `definir_portions_cellule`, `definir_cellule` (portions
  recalées par `styles::recaler`), `trier_par_colonne`. Les `cellSpans` suivent chaque opération ;
  une clé illisible est abandonnée au premier décalage, comme sur Android.
- **Images des cellules (FR-141, D-064)** : `TableData.cell_images` (`cellImages`, « l:c » →
  `Vec<ImageRef>`, `skip_serializing_if` vide : une note sans image de cellule ne change pas
  d'un octet), `images_a`, `definir_images_cellule` (liste vide = entrée retirée),
  `ajouter_image_cellule`, `images_des_cellules` (ordre de `imageIds` : ligne puis colonne en
  nombres). Insertions, suppressions et tri les déplacent avec les portions
  (`deplacer_portions` → `deplacer`). Elles entrent dans `images::referencees` (ordre de la
  note, bloc après bloc : l'image d'un bloc IMAGE ou les images des cellules d'un tableau —
  `idsDesImages` d'Android 1.27), donc dans `imageIds`, l'export `.36note`, le
  ménage des orphelins et la synchro (`images_de`, `cles_images`) ; leurs clés sont effacées
  par le trousseau ; la fusion (`fusion::fusionner_tableau`) compare une cellule par texte,
  portions et images ; exports : `*(image : Image)*` (Markdown), `<em>[image]</em>` (HTML,
  `copie_tableau::marqueurs_images`). Essais : `tableaux/tests_images.rs` (vecteur d'Android
  relu et réécrit à l'octet près, vecteur croisé `images-de-cellule`).
- Tri : en-tête en place, colonne numérique si toutes les cellules non vides se lisent comme des
  nombres (`lire_nombre` : virgule acceptée, mêmes formes que `toDoubleOrNull`), cellules vides
  en bas en tri croissant et en haut en tri décroissant (`comparator.reversed()` d'Android), tri
  stable.
- `comparer_francais` : collation française maison (D-013, sans ICU) équivalente au `Collator`
  d'Android en force SECONDARY pour le français courant : lettres repliées (minuscules, sans
  accents, `œ` = `oe`, `æ` = `ae`, `ß` = `ss`), ponctuation < chiffres < lettres, puis accents
  de gauche à droite dans l'ordre DUCET (aigu < grave < … < cédille). Les écritures non latines
  sont comparées par point de code.

- `note36-core::copie_tableau` (FR-061, FR-062 ; `data/CopieTableau.kt`, `WebApi.coller` /
  `styleCellules`) : `Rectangle`, `extraire`, `vers_texte`, `vers_html`, `depuis_texte`,
  `completer` (lignes de même largeur, sauf hors des bornes : quelques Ko de presse-papiers
  peuvent décrire des millions de cases), `coller` (`RefusCollage` : 5 000 lignes, 100 colonnes, 10 000 caractères par cellule,
  2 000 000 en tout ; couleur posée sur toute la cellule, absence de couleur = couleur retirée),
  `styler_cellules` (une seule décision pour toutes, 20 000 cellules au plus), `cellules_en`.

### `note36-core::chiffrement` (FR-003) — référence Android : `data/Crypto.kt`
- Octet pour octet comme Android (cahier § 2.1) : `deriver_cle` (PBKDF2-HMAC-SHA256, mot de
  passe en UTF-8 sans normalisation, 32 octets), `chiffrer` / `chiffrer_texte` (IV de 12 octets
  par `OsRng`, AES-256-GCM, charge `base64(iv ‖ chiffré ‖ étiquette)` standard, avec remplissage,
  sans retour à la ligne), `dechiffrer` / `dechiffrer_texte` (blancs ASCII et remplissage absent
  tolérés ; erreurs `Base64`, `ChargeTropCourte` (< 28 octets), `Authentification`, `Utf8`).
- Verrous : `creer_verrou` (sel de 16 octets, 210 000 itérations, `check` = chiffré de
  `36note-unlock-check-v1`), `verifier` (itérations lues dans le `LockInfo`, 120 000 par défaut
  pour un ancien verrou), `verifier_cle_brute`.
- `Cle` : 32 octets dans une boîte, effacés à la destruction (`zeroize`, D-013), `Debug` =
  `Cle(***)`, pas de `==`. `aes` et `aes-gcm` avec leur option `zeroize` (sous-clés AES et clé
  GHASH effacées). Aucune erreur ne cite un secret.
- `chiffrer` rend un `Result` (AES-GCM refuse au-delà de 64 Gio) : aucun `expect` en production.
- Vecteurs croisés : `tests/vecteurs/android/` vérifiés par les tests du module ;
  `cargo run -p note36-core --example vecteurs` écrit `tests/vecteurs/rust/` (vérifiés par les
  mêmes tests, puis par Android, FR-004). Les tests analysent le JSON, jamais les octets bruts.

### `note36-ia` — connecteur MCP : transport stdio, `initialize`, `tools/list` (FR-020)
- `bin/36note-mcp.rs` + `options.rs` : `--cible pc|telephone`, `--adresse`, `--donnees`,
  `--version`, `--aide` ; option inconnue, répétée ou sans valeur → message sur stderr, code 2 ;
  `--cible telephone` refusée (code 2) jusqu'à FR-088. Dossier : `--donnees`, sinon la règle
  de D-051 (`NOTE36_DONNEES`, repère du dossier choisi, `%APPDATA%\36Note`), **relue à
  l'ouverture du magasin** (`Contexte::suivre_le_repere`) ; repère vers un dossier introuvable
  → avertissement au démarrage et outils refusés (`ErreurMagasin::DossierDesNotes` →
  `ErreurOutil::Refus`), rien n'est écrit ailleurs. Magasin ouvert → présence annoncée dans le
  dossier (FR-124) ; `ChangementEnCours` → « occupé » (-32001). Codes de sortie :
  0 fin de stdin, 1 panne, 2 ligne de commande.
- `lecture.rs` : un message par ligne (`\r` final et BOM tolérés) ; au-delà de 10 Mio la ligne
  est jetée sans être gardée en mémoire (→ -32600) et le serveur continue.
- `jsonrpc.rs` : JSON-RPC 2.0 à la main (serde_json) ; -32700 / -32600 (lot, identifiant ni
  texte ni entier, `jsonrpc` ≠ "2.0") / -32601 / -32602 / -32603 sans détail ; une
  notification ne reçoit jamais de réponse, une réponse du client est ignorée.
- `serveur.rs` : session ; versions `2025-06-18`, `2025-03-26`, `2024-11-05` (inconnue →
  `2025-06-18`) ; avant `initialize`, seul `ping` est servi (sinon -32600 « Session non
  initialisée ») ; `tools/call` valide les arguments (non conformes → `isError: true`, message
  français) et n'envoie `structuredContent` qu'en `2025-06-18`. Une réponse par ligne, vidée
  aussitôt ; **rien d'autre sur stdout**.
- `schema.rs` : validation maison (`type`, `enum`, `properties`, `required`,
  `additionalProperties`, bornes, longueurs en caractères, `items`) ; `3.0` accepté et normalisé
  en `3` pour un entier ; `verifier_strict` impose aux schémas d'outils `type: object`,
  `additionalProperties: false` et `required`, récursivement.
- `outils.rs` : trait `Outil` (nom, titre, description en français, schéma, `appeler`),
  `ResultatOutil` (texte + structure), `ErreurOutil::Refus` (→ `isError`) / `Interne`
  (→ -32603) ; `Registre::standard()` (vide en FR-020, rempli par FR-021 et suivantes) refuse
  les noms en double et les schémas lâches. `tools/list` porte les `annotations`
  `readOnlyHint` (`LECTURE_SEULE`) et `destructiveHint` (`DESTRUCTEURS`).
- `contexte.rs` : `Contexte` = emplacement + `Magasin` ouvert **à la demande** (une session
  sans appel d'outil ne touche pas au disque).
- `journal.rs` : `journal!` → stderr uniquement.

### `note36-core::lignes` (FR-029) — référence Android : `data/PageWord.kt`
- `Document` : projection blocs ↔ lignes du mode rapide. Les blocs restent la seule vérité,
  indexés par ligne (début de chaque ligne en octets et en unités UTF-16) ; sans modification,
  `vers_blocs()` rend les blocs reçus à l'identique (testé sur `tests/vecteurs/android/document.json`).
- `TEXT` : une ligne par segment coupé sur `\n` ; `BULLET` / `NUMBERED` : une ligne par élément
  (numérotation continue, `premiers_numeros`) ; `TABLE`, `IMAGE` et types inconnus : une ligne
  atomique, jamais modifiée ni supprimée par l'édition.
- `Position` (ligne, colonne en caractères) ↔ `PositionBloc` (id de bloc, indice UTF-16).
- Opérations : `inserer` (chemin rapide sans réindexation complète, portions décalées par
  `styles::decaler`), `supprimer` (plusieurs lignes et blocs ; fusion des deux bouts sans ligne
  atomique entre eux), `entree`, `retour_arriere` (`fusionnerAvecPrecedent`), `basculer_liste`
  (`basculerListe`, bloc par bloc), `definir_niveau_titre` / `niveau_titre` (D-002 : gras +
  20 / 16 / 14 pt sur tout le bloc).
- `couper` (public, `PageWord.couper`) : coupe un bloc avant sa ligne `k` ; la première moitié
  garde l'identifiant et les champs inconnus du bloc, la seconde est un bloc neuf sans eux
  (D-040) ; les portions gardent les leurs de part et d'autre.
- `styles::decaler` : le `move` de `TextStyles.remap` avec la zone modifiée connue (même
  résultat que `recaler`, sans comparer tout le texte, et sans l'ambiguïté d'une lettre doublée).
- Accès rapides pour l'éditeur (FR-032) : `texte(n)` (texte et genre d'une ligne, sans portions),
  `premiers_numeros()`, `bloc_de_ligne(n)`.

### `note36-core::trousseau` (FR-005) — référence Android : `data/NoteAccess.kt`
- `Trousseau` (`Mutex` unique, partageable par `Arc`) : clés ouvertes par **porteur** du verrou
  et contenu déchiffré par note, **uniquement en mémoire**. `ouvrir`, `deverrouiller` (mot de
  passe en `Zeroizing<String>`, dérivation hors du verrou), `fermer` (retire la clé et le contenu
  de toutes les notes du porteur), `tout_fermer`, `oublier`, `oublier_contenu`,
  `est_verrouille`, `cle_pour`, `cle_de`, `ids_ouverts`.
- `fermer_perimes(items)` : referme les coffres dont la clé ouverte n'ouvre plus le verrou de
  `items` (mot de passe changé ailleurs). Appelé dans la transaction de toute création ou
  réécriture (`Operations`) et par le connecteur à chaque appel d'outil : une clé périmée ne lit
  ni n'écrit plus rien, sinon la note serait illisible avec tous les mots de passe.
- `blocs_de` : en clair → `blocks` ; chiffrée et ouverte → blocs déchiffrés, gardés en cache
  **avec la charge dont ils viennent** (une charge changée par la synchro ou un import est
  redéchiffrée, sans `oublier_contenu` obligatoire) ; fermée ou illisible → `None`.
- `preparer_ecriture` : rend l'élément à enregistrer (en clair : `blocks` ; protégé : `blocks`
  vide + `encrypted`), `imageIds` recalculé, `updatedAt` = maintenant ; fermé → `Verrouille`.
  Pas de chiffrement différé (`pendingEncrypt`) : l'application regroupe ses écritures (FR-039).
- `encoder_blocs` : JSON compact, tous champs écrits, puis `chiffrer_texte` — identique au
  texte chiffré par Android (vecteur `note-protegee.json`).
- Le texte en cache est effacé (`zeroize`) quand il quitte le trousseau ; `Debug` n'affiche que
  des nombres.

### Empreinte canonique (FR-072) — `note36-core::empreinte`
Spécification commune au PC et à Android (D-005, FR-073) ; vecteurs :
`tests/vecteurs/rust/empreintes.json` (`cargo run -p note36-core --example empreintes`).

**Empreinte** = SHA-256 des octets UTF-8 de la **forme canonique** de l'élément, écrite en
hexadécimal minuscule (64 caractères). API : `empreinte(&Item) -> String`,
`forme_canonique(&Item)`, `forme_canonique_valeur(&Value)` (arbre JSON quelconque),
`empreinte_texte(&str)`.

**Contenu.** L'objet JSON de l'élément tel que `36note.json` l'écrit (`encodeDefaults = true`) :
tous les champs connus, **valeurs par défaut comprises** (un champ absent à la lecture est
écrit avec sa valeur par défaut, `null` compris), plus les champs inconnus gardés par le PC, à
tous les niveaux. Seul le champ **`openedAt` de l'élément** est retiré (il change à chaque
ouverture). Les octets des images n'en font pas partie : `ImageRef.version` (rotation) et
`ImageRef.key` suffisent. La carte `images` du `.36note` n'appartient pas à l'élément.

**Écriture** (inspirée de RFC 8785 / JCS, sauf les nombres) :
1. Aucun espace, aucun saut de ligne : `{`, `}`, `[`, `]`, `:` et `,` seuls entre les valeurs.
2. Clés d'objet triées par **points de code Unicode** croissants (comparaison de leurs suites
   de points de code ; équivaut à l'ordre des octets UTF-8), à tous les niveaux, cartes
   `cellSpans` comprises. ⚠️ Pas l'ordre des unités UTF-16 (`String.compareTo` de Kotlin) :
   U+FF61 passe **avant** U+1F600. Les éléments d'une liste gardent leur ordre.
3. Chaînes entre `"` : `"` → `\"`, `\` → `\\` ; U+0008 → `\b`, U+000C → `\f`, U+000A → `\n`,
   U+000D → `\r`, U+0009 → `\t` ; tout autre caractère < U+0020 → `\u00xx` (4 chiffres
   hexadécimaux **minuscules**) ; tout le reste tel quel en UTF-8 (non-ASCII, U+007F, U+2028,
   U+FEFF, `/` : jamais échappés). Clés écrites de la même façon.
4. `null`, `true`, `false` tels quels.
5. Nombres entiers (tous les champs `Int`/`Long` du modèle, et dans les champs inconnus tout
   littéral sans `.` ni exposant qui tient dans un entier 64 bits signé ou non signé) : en
   décimal, `-` éventuel, sans zéro initial ni `+`.
6. `ImageRef.scale` et `ImageRef.largeurTelephone` (des `Float` Kotlin, `f32`) — l'image d'un
   bloc comme celles des cellules (`table.cellImages`, FR-141, D-064) — **D-023** :
   pour n = 1, 2, … 9, arrondir la **valeur binaire exacte** du `f32` à n chiffres
   significatifs, **au plus proche, égalité au chiffre pair** (HALF_EVEN) ; retenir le
   **premier n** dont le décimal obtenu se relit (arrondi correct) en le même `f32`. L'écrire en
   notation positionnelle **sans exposant**, sans zéro final après la virgule, sans point final ;
   `-0` s'écrit `0`. Une seule écriture possible : à longueur minimale, plusieurs suites se
   relisent souvent en la même valeur (le `f32` 0x3F0973B4 a six écritures de 8 chiffres,
   `0.53692171` … `0.53692176`) ; la règle désigne la plus proche de la valeur exacte
   (`0.53692174`), et en cas d'égalité parfaite le chiffre final pair (0.345703125 exactement →
   `0.34570312`, là où `Display` de Rust écrit `0.34570313`). Exemples : `0` → `0`, `0.15` →
   `0.15`, `0.35` → `0.35` (jamais `0.3499999940395355`), `1.0` → `1`, `1.5` → `1.5`,
   `1.0E-5` → `0.00001`, `611f/1080f` → `0.56574076`, 0x3DCCCCD3 → `0.100000046`.
7. Tout autre nombre (champs inconnus : littéral décimal ou à exposant, ou entier hors 64
   bits) : sa valeur `f64` la plus proche, écrite par la règle 6 pour un `f64` (n de 1 à 17) :
   `2.50` → `2.5`, `1e2` → `100`, `-0.0` → `0`, `0.30000000000000003` →
   `0.30000000000000004`, `1125899906842624.25` → `1125899906842624.2` (égalité, chiffre
   pair). Une valeur non finie (impossible en JSON) s'écrirait `null`.

Rust (`ecrire_f32`, `ecrire_f64`) : `format!("{:.*e}", n - 1, x)` (arrondi exact, égalité au
pair) puis relecture par `str::parse`, et réécriture positionnelle ; recoupé hors Rust (Python,
`decimal` exact) sur 300 000 valeurs tirées au hasard, sans écart.

**Pour Android (FR-073)** : partir de `json.encodeToJsonElement(item)` (le `json` du dépôt,
`encodeDefaults = true`), retirer `openedAt`, trier les clés par points de code (pas par
`String.compareTo`), écrire les chaînes selon 3. Nombres : relire le contenu du `JsonPrimitive`
(`Float.toString()` pour un `Float`) en `Float` (champs `scale`, `largeurTelephone`) ou en
`Double`, puis pour n = 1.. : `BigDecimal(x.toDouble()).round(MathContext(n,
RoundingMode.HALF_EVEN))`, premier n qui se relit en `x`, puis
`stripTrailingZeros().toPlainString()` (`0` pour une valeur nulle). **Jamais** l'écriture de
`Float.toString()` elle-même : elle n'est ni garantie minimale (avant le JDK 19, et dans ART) ni
garantie la plus proche. L'`Item` d'Android ne garde pas les champs inconnus ni les types
inconnus : les cas `champsInconnus: true` des vecteurs se vérifient sur l'arbre `JsonElement` de
`entreeTexte` (entrées complètes), pas sur un `Item`.

### `note36-core::images` (FR-006) — référence Android : `data/ImageStore.kt`
- `images/<id>.img` dans le dossier des données (`Emplacement::racine()`) = texte base64 de la
  charge chiffrée ; une clé de 32 octets par image, rangée dans le bloc (`ImageRef.key`).
  Identifiant obligatoirement `[A-Za-z0-9-]{1,64}` (`IdInvalide` sinon : pas de `../`).
- `enregistrer_octets` (≤ `OCTETS_MAX` = 16 Mio, signature d'image exigée, UUID v4, écriture
  atomique du magasin) garde les octets **tels quels** : la préparation (`sans_metadonnees_jpeg`,
  redressement, réencodage) est faite avant par l'application (FR-063).
- `lire`, `lire_chiffre` (`Ok(None)` si absent), `reposer_chiffre` (n'écrase **jamais** un
  fichier existant), `remplacer_chiffre` (rotation reçue par synchro), `effacer`, `referencees`.
- `ressemble_a_une_image`, `type_conserve`, `sans_metadonnees_jpeg` : portages exacts (mêmes
  signatures ; APP1 et APP13 retirés, APP2 gardé, fichier mal formé rendu intact).

### `note36-core::fusion` (FR-078) — écran de conflits (cahier § 3)
- `fusionner(base, telephone, pc) -> Fusion { blocs, titre, points_bloquants }` : trois voies
  avec l'ancêtre de la dernière synchro, deux voies sinon (ancêtre = plus longue sous-suite
  commune : union des ajouts).
- Par identifiant de bloc, puis diff3 par ligne (texte + portions de la ligne : la mise en forme
  suit), par ligne puis cellule pour un tableau, par bloc entier pour une image ou un bloc
  inconnu ; titre à trois voies. Ce qui reste à décider : `PointBloquant` (titre, lignes,
  cellule, bloc), avec la version du PC posée à titre provisoire dans le résultat.

### `note36-core::operations` (FR-011) — référence Android : `ui/NotesViewModel.kt`, `data/NotesRepository.kt`
- `Operations::new(&Magasin, &Trousseau)` ; chaque écriture est **une** transaction
  `Magasin::modifier` (élément relu sous verrou). Erreurs `ErreurOperation` : `Introuvable`,
  `PasUnDossier`, `PasUneNote`, `DossierVerrouille`, `Verrouille`, `Protege` (déjà protégé),
  `PasProtege`, `MotDePasseVide`, `SourceVerrouillee`, `CibleVerrouillee`, `CibleInvalide`,
  `CouleurInvalide`, `TropVolumineux`, `Demande`, `Coffre`, `Magasin`, `Acces`.
- `creer_dossier` / `creer_note` : UUID v4, dates à maintenant, `lockOwnerId` hérité du parent
  (qui doit exister, être un dossier, et être ouvert s'il est protégé) ; titres par défaut
  « Nouveau dossier » / « Nouvelle note » ; note sans blocs → un paragraphe vide ; dans un coffre
  ouvert, la note naît chiffrée (`Trousseau::preparer_ecriture`).
- `renommer`, `colorer` (0..=28), `epingler`, `definir_expiration`, `definir_position` :
  `updatedAt` = maintenant (`updateItem`). `ecrire_blocs` passe par le trousseau.
- `deplacer` : voir « Protection par mot de passe » ci-dessous (FR-065).
- `enfants_dans` / `descendants_dans` (purs, sur une liste) et `enfants` / `descendants` (sur
  l'instantané) : parcours en largeur avec ensemble des visités, un cycle ne boucle pas.
- `purger_expirees(maintenant)` : définitif (D-010), descendants des dossiers expirés compris ;
  le trousseau oublie les ids, les fichiers d'images que plus aucun élément ne cite sont effacés.
- Bornes du pont Android (`WebApi.kt`) en unités UTF-16 : `nettoyer_titre` (contrôles sous
  U+0020 hors tabulation retirés, 200 unités sans couper un caractère), `verifier_bornes`
  (2 000 blocs, 200 000 par bloc, 5 000 × 100, 10 000 par cellule, 2 000 000 au total).

### `note36-core::operations::protection` (FR-065) — référence Android : `ui/NotesViewModel.kt`
Protection par mot de passe : `setLock`, `removeLock`, `moveItem`, `unlock`, `relock`,
`setAutoRelock` portés sur `Operations`.
- **Une transaction par opération** : tout le sous-arbre est converti sur la copie de
  `Magasin::modifier`, puis `coffres::faire_respecter` vérifie l'état final (D-028). Un contenu
  indéchiffrable, un coffre fermé ou une panne de chiffrement font tout refuser : aucune note à
  moitié convertie. Le trousseau n'est touché qu'après l'écriture.
- `proteger(id, mot_de_passe, reverrouillage_auto)` : `chiffrement::creer_verrou` (sel neuf,
  **210 000 itérations**), dérivation hors du verrou du magasin. Une note est chiffrée ; un
  dossier devient porteur : ses descendants sans porteur (`lockOwnerId` nul) reçoivent
  `lockOwnerId = id` et leurs notes sont chiffrées ; un sous-coffre et son contenu restent
  intacts. Refus : élément déjà protégé ou dans un coffre (`Protege`), mot de passe vide.
- `retirer_protection(id)` (coffre ouvert, clé vérifiée contre le verrou en place) : tout ce que
  porte le verrou (`lockOwnerId == id`) redevient en clair ; rangé dans un autre coffre, le
  contenu y est rechiffré par `faire_respecter` (ce coffre doit être ouvert). Le trousseau oublie
  la clé et les contenus.
- `changer_mot_de_passe(id, ancien, nouveau)` : l'ancien vérifié (hors verrou, puis la clé
  revérifiée dans la transaction), nouveau verrou à 210 000 itérations, toutes les notes portées
  rechiffrées (règle 4 de D-028) ; `autoRelock` et champs inconnus gardés, `biometric` effacé
  (il chiffre l'ancienne clé). Le coffre reste ouvert avec la nouvelle clé.
- `ouvrir(id, mot_de_passe)`, `fermer(id)`, `definir_reverrouillage_auto(id, bool)`.
- `deplacer_ensemble(ids, parent)` : plusieurs `deplacer` dans **une seule transaction** (une
  page et ses sous-pages, FR-056) ; au premier refus, rien n'est écrit.
- `creer_sous_page(mere, titre)` (FR-119) : la page naît dans le dossier de sa mère et sa
  relation `pagesMeres` est écrite dans `meta-pc.json` **sous le même verrou**, juste avant
  `36note.json` (`Magasin::modifier_fichier_sous_verrou`, contrôles d'`arborescence::relier`) ;
  refus → rien n'est écrit ; une panne entre les deux fichiers laisse au pire une relation vers
  une page absente, oubliée par `MetaPc::nettoyer`. `definir_positions(&[(id, rang)])` : tout un
  ordre en une transaction.
- `deplacer(id, parent) -> Deplacement::{Fait, MemeEndroit}` : coffre d'origine = porteur du
  dossier qui contient l'élément, coffre d'arrivée = porteur du dossier cible. Refus :
  `Introuvable`, `PasUnDossier`, `CibleInvalide` (soi-même, un descendant),
  `SourceVerrouillee` (y compris un porteur rangé dans un coffre fermé), `CibleVerrouillee`.
  Même porteur des deux côtés, ou élément porteur de son propre verrou : seul `parentId` change.
  Sinon l'élément et ses descendants du même porteur sont déchiffrés (clé d'origine) puis
  chiffrés pour l'arrivée, ou laissés en clair hors coffre (la vue complète le fait confirmer
  d'abord : `Dialogue::SortirDuCoffre`). Les clés ouvertes sont vérifiées
  contre le verrou en place : une clé périmée compte comme un coffre fermé.
- `LockInfo.biometric` recopié tel quel partout (sauf changement de mot de passe) ; comme
  Android, `updatedAt` n'avance pas (sauf pour l'élément déplacé) : la synchronisation décide
  par empreinte.
- Vecteur croisé `tests/vecteurs/rust/coffre.json`, fait par ces opérations et relu par
  `VecteursRustTest` d'Android (FR-004).

### `note36-sync::mode_fichier` — dossier de synchronisation chiffré (FR-079)
- Disposition : `36note-sync.json` en clair (`format` 1, `sel` base64 de 16 octets,
  `iterations` 210 000, `check` = chiffré de `36note-sync-check-v1`, `creeLe`) ;
  `elements/<id>.36e` (JSON de l'`Item`, champs inconnus compris ; une note protégée y garde sa
  forme chiffrée, chiffrée une seconde fois) ; `images/<id>.36i` (contenu du `.img`, déjà
  chiffré) ; `suppressions/<appareil>.36e` (`AvisDeSuppression` : `format`, `avis[{id,
  supprimeLe, empreinte?}]` ; `empreinte` = version supprimée) ; `appareils/<appareil>.36e` (`RegistreAppareil` : `format`, `nom`,
  `derniereSynchro`, `empreintes` par id). Tous gardent leurs champs inconnus.
- Clé = PBKDF2-HMAC-SHA256 de la phrase (primitives de `note36_core::chiffrement`) ; chaque
  `.36e`/`.36i` = charge AES-256-GCM base64. Les noms de fichiers sont des identifiants seuls
  (`[A-Za-z0-9_-]`, 1 à 100 caractères, sinon `IdentifiantInvalide`) : aucun titre ni texte en
  clair. Écriture fichier par fichier par `magasin::ecrire_atomique`.
- `DossierSync::creer(racine, phrase, confirmation)` (phrase vide, saisies différentes ou dossier
  déjà initialisé → refus sans rien écrire) ; `DossierSync::ouvrir(racine, phrase)` (mauvaise
  phrase → `PhraseIncorrecte`, rien d'écrit ; itérations lues bornées à 1 000..=10 000 000).
  La phrase n'est jamais écrite ; seule la clé dérivée reste en mémoire (effacée avec le
  `DossierSync`). Sa mémorisation dans le Gestionnaire d'identification (D-011, `keyring`) et
  l'échange des avis de suppression (FR-074) relèvent de FR-080 / FR-085.

### `note36-app` — icônes et ressources Windows (FR-091)
- `ressources/dessin_icones.rs` : dessin des deux icônes par le code (aucune image tierce) —
  formes en distance signée (rectangle arrondi, polygone, contour élargi, intersection),
  suréchantillonnage 6×6. Carnet `#aab8ff` (dos `#7d8ee8`, trois lignes) pour 36Note, éclair
  `#f2c96b` pour 36Note Rapide, contour `#2b303b`. `rgba(icone, côté)` et `ico(icone)` : `.ico`
  à images BMP 32 bits (alpha) en 16, 24, 32, 48 et 256 px. Le même fichier est inclus par
  `build.rs` et par `src/icone_fenetre.rs` (`#[path]`), donc l'exe et la fenêtre ont le même dessin.
- `crates/note36-app/build.rs` (cible Windows seulement) : écrit `36note.ico` et
  `36note-rapide.ico` dans `OUT_DIR`, puis `winresource` (dépendance de compilation, D-013)
  embarque l'icône 1 (carnet, index 0) et l'icône 2 (éclair, index 1 — pour le raccourci
  « 36Note Rapide ») et une ressource de version en français (produit, description, version de
  l'espace de travail). `crates/note36-ia/build.rs` : ressource de version seule pour
  `36note-mcp.exe`. Échec du compilateur de ressources : erreur en `release`, avertissement en
  `debug` (poste sans SDK Windows).
- `icone_fenetre::pour(Mode)` : `IconData` 64 px pour `ViewportBuilder::with_icon` et
  `ViewportCommand::Icon` (fenêtre et barre des tâches suivent le mode, FR-018).

### `installation/` — installation par utilisateur et raccourcis (FR-092, D-012)
- Scripts PowerShell 5.1 (UTF-8 avec BOM, CRLF), à mettre dans l'archive portable à côté des
  deux exécutables ; aucun accès réseau, aucun droit d'administrateur, aucun outil externe.
- `commun.ps1` : liste fermée des fichiers posés (`36note.exe`, `36note-mcp.exe`,
  `LISEZ-MOI.txt`, plus `desinstaller.ps1`, `commun.ps1` et le témoin `.36note-installation`) ;
  raccourcis par `WScript.Shell` (« 36Note » : icône 0 ; « 36Note Rapide » : `--rapide`, icône
  1 de `build.rs`) ; `Assert-HorsDesNotes` (refus d'un dossier des programmes qui contient
  `%APPDATA%\36Note` / `NOTE36_DONNEES` / le dossier choisi du repère `emplacement.json`, lu
  par `Get-DossierChoisi`, ou s'y trouve) ; `Assert-Ferme` (36note.exe ou
  36note-mcp.exe lancés depuis ce dossier) ; `Get-EntreeDesinstallation` (clé `Uninstall\36Note`
  de HKCU : version lue dans la ressource de l'exe, `UninstallString` vers `desinstaller.ps1`).
- `installer.ps1` (`installer.bat` pour le double-clic) : copie dans
  `%LOCALAPPDATA%\Programs\36Note`, raccourcis du menu Démarrer (`-Bureau` : bureau aussi),
  entrée de désinstallation. Mise à jour **atomique** (FR-093) : dossier voisin `36Note.nouveau`
  préparé en entier (copie de l'installation, fichiers de l'utilisateur compris, puis les
  nouveaux fichiers), puis échange par deux renommages (`36Note` → `36Note.ancien`,
  `.nouveau` → `36Note`) ; retour arrière si le second échoue ; un `36Note.ancien` sans
  `36Note` (coupure entre les deux) est remis en place au lancement suivant.
- `desinstaller.ps1` : vise par défaut **son propre dossier** (FR-093) ; refuse un dossier sans
  témoin (une copie restée dans l'archive ne désinstalle rien) ; retire les raccourcis qui visent
  l'installation (pas ceux d'une autre copie), l'entrée, puis les seuls fichiers de la liste ; le
  dossier seulement s'il est vide. **Ne touche jamais aux notes** (aucune option pour les
  effacer : message qui dit où elles restent — le dossier choisi, par défaut
  `%APPDATA%\36Note`, `Get-DossierDesNotesActuel`).
- `creer-raccourcis.ps1` (version portable) : les deux raccourcis vers le `36note.exe` de son
  dossier ; `-Retirer`.
- Les chemins (programmes, menu, bureau, clé) sont des paramètres pour les essais ;
  `essais/essais-installation.ps1` installe, met à jour et désinstalle dans un dossier
  temporaire (`-SansInscription`, `%APPDATA%` redirigé vers des notes inventées dont l'empreinte
  est vérifiée à chaque étape).

### `note36-installeur` — installeur en un seul `.exe` (FR-130, D-056)
- Binaire `36note-installeur`, publié `36Note-Setup-<version>.exe`, copié dans le dossier
  installé en `desinstaller.exe` (le même exe, `--desinstaller`). Reprend tout `installer.ps1`
  et `desinstaller.ps1` (mêmes garde-fous, même témoin `.36note-installation`, qui reconnaît
  aussi une installation faite par les scripts ; à la mise à jour, leurs `desinstaller.ps1` et
  `commun.ps1` sont retirés). Sans `unsafe`, sans PowerShell ni COM.
- `build.rs` : variable de construction `NOTE36_BINAIRES` (dossier des deux exe release) →
  copie dans `OUT_DIR` et `cfg(binaires_embarques)` ; `charge.rs` les inclut par
  `include_bytes!`. Sans elle (développement, `cargo test`), l'installeur compile et refuse
  d'installer en le disant. Ressources : l'icône carnet (`note36-app/ressources/dessin_icones.rs`,
  inclus par `#[path]`, comme l'application), version en français, manifeste `asInvoker`.
  Comme celui de l'application, il fait chercher les bibliothèques liées au programme dans le seul
  dossier système (`/DEPENDENTLOADFLAG:0x800`), jamais à côté de l'exécutable.
- `cibles.rs` : **seul point** qui sait où écrire — `Cibles { programmes, menu_demarrer,
  bureau, temporaire, cle_registre, notes, essai }`. Réel : `%LOCALAPPDATA%\Programs\36Note`,
  menu et bureau lus dans `User Shell Folders` (développés), clé
  `HKCU\…\Uninstall\36Note`. **Profil d'essai** (`NOTE36_ESSAI_PROFIL=<racine>`) :
  `LOCALAPPDATA`, `APPDATA`, `USERPROFILE`, `TEMP` obligatoirement sous la racine, menu et
  bureau à leur place par défaut dans ce profil, clé `HKCU\Software\36Note-essais\<NOTE36_ESSAI_REGISTRE>\…`,
  `NOTE36_ESSAI_CHARGE` (programmes d'un dossier), `NOTE36_ESSAI_ECHEC_AVANT_ECHANGE` ; une
  variable d'essai sans profil est refusée. Dossiers des notes protégés : `%APPDATA%\36Note`,
  `NOTE36_DONNEES`, dossier du repère (`lire_repere` du cœur, lecture seule : jamais
  `Emplacement::resoudre`, qui peut renommer).
- `installation.rs` : `installer` (refus si un dossier touche aux notes, `.nouveau`/`.ancien`
  compris ; refus si un programme du dossier tourne ; `36Note.nouveau` préparé en entier puis
  échange par deux renommages, retour arrière, réparation d'une coupure ; entrée ; raccourcis, dont
  un refus n'arrête rien : `BilanInstallation::manque`) ; chaque fichier posé est poussé sur le
  disque (`sync_all`) avant l'échange ;
  `desinstaller` (témoin exigé, raccourcis qui visent le dossier seulement, entrée si elle
  désigne ce dossier, fichiers de la liste, dossier s'il est vide ; le désinstalleur qui tourne
  ne peut pas s'effacer : il est déplacé dans le dossier temporaire, ou à côté du dossier installé
  si celui-là est sur un autre disque, et `purger_temporaires` l'efface au lancement suivant).
  Bilans en phrases françaises (fenêtre et mode silencieux).
- `verrous.rs` : un programme tourne si son exe refuse l'ouverture en écriture (violation de
  partage 32/33) ; rien n'est écrit. `36note.presence` (D-053) n'est pas employé : il vit dans
  le dossier des notes.
- `raccourci.rs` : `.lnk` en Rust pur d'après [MS-SHLLINK] — `LinkTargetIDList` (poste de
  travail, volume, éléments de fichier avec bloc `0xBEEF0004` v3 portant le nom Unicode : c'est
  d'elle que le shell tire la cible), `LinkInfo` ANSI + Unicode, chaînes Unicode, index d'icône
  dans l'en-tête ; relecture de la cible, y compris des raccourcis de `WScript.Shell`.
- `registre.rs` : trait `Registre` (`RegistreWindows` par `windows-registry`, API sûre ;
  `RegistreMemoire` pour les tests) ; `Entree::pour` (nom, version, éditeur, emplacement,
  icône, `UninstallString`/`QuietUninstallString` vers `desinstaller.exe`, `NoModify`,
  `NoRepair`, `EstimatedSize`).
- `fenetre.rs` (eframe, thème Sombre de `theme.rs`, rien de mémorisé : `persist_window`
  faux, mémoire d'egui non gardée, `persistence_path` jamais écrit ; fermeture refusée pendant le
  travail) ; `arguments.rs`
  (`--silencieux`, `--sans-bureau`, `--desinstaller`, `--version`, `--aide` ; inconnu → code 2).
- Essais : unitaires (profil factice, registre en mémoire, copies de `PING.EXE` pour « 36Note
  ouvert ») ; `tests/profil_factice.rs` lance l'exe de développement dans un profil factice
  avec une clé d'essai retirée à la fin ; `installation/essais/essais-installeur-exe.ps1`
  essaie l'installeur publié (raccourcis relus par `WScript.Shell`, vraie installation vérifiée
  inchangée).

### `note36-core::rapide` — dossier des notes rapides (FR-028)
- Un **dossier ordinaire** à la racine ; `config.json` garde son id (`dossierRapideId`) et son
  nom (`nomDossierRapide`). `Operations::dossier_rapide` : id mémorisé s'il désigne encore un
  dossier, sinon dossier racine du même nom (casse ignorée, le plus ancien), sinon création ;
  décidé **dans une seule transaction** `Magasin::modifier`, `config.json` réécrit sous le même
  verrou (écriture notée pour la surveillance) : deux processus n'en créent qu'un.
- `renommer_dossier_rapide` : titre de l'`Item` et `nomDossierRapide` ensemble ; nom vide →
  `ErreurOperation::NomVide`. `notes_rapides` : notes enfants directes, plus récente d'abord.
- **Titre et corps (D-001, D-029)** : la première ligne affichée **est** `Item.title` et n'est
  pas répétée dans `blocks`. `blocs_affiches(titre, corps)` compose le texte affiché (ligne de
  titre sans mise en forme, puis le corps inchangé) ; `separer_titre` le redécoupe : première
  ligne du premier bloc texte/puce/numéro → titre (`nettoyer_titre`), reste de ce bloc (même
  id, type, alignement, style, portions recalées par `lignes::morceaux`/`assembler`) → début du corps ;
  débordement au-delà de 200 unités UTF-16 → première ligne du corps (rien n'est perdu) ;
  tableau ou image en tête → titre vide. `creer_note_rapide("")` : ni titre ni bloc.
  `titre_depuis_blocs` ne sert qu'au libellé de repli d'une note au titre vide.
- **Enregistrement automatique (FR-039)** : `enregistrer_note_rapide(id, affiches, origine:
  &VersionRapide, forcer)` dans une seule transaction ; disque identique à `origine` (ou
  `forcer`) → version locale écrite (rien si identique au disque) ; sinon fusion à trois voies
  (`fusion::fusionner`, FR-078) écrite si complète (`Enregistrement::Fusionnee`), sinon
  `Conflit { ailleurs }` et rien d'écrit ; sortie anticipée sans écriture par une erreur interne
  (`Sortie`). Coffres (D-028) : porteur = plus proche ancêtre avec `lock`, lu sous le verrou ;
  ouvert → chiffrée, fermé → `Verrouille`. `updatedAt` strictement croissant.
  `recreer_note_rapide` : note supprimée ailleurs, texte gardé. Une note rapide peut avoir un titre vide :
  `Operations::creer` (désormais `pub(crate)`) reçoit le titre définitif, « Nouvelle note » /
  « Nouveau dossier » restent l'affaire de `creer_note` / `creer_dossier`.
- Rien ici ne supprime une note, vide ou non.

### `note36-core::recherche` (FR-012) — référence Android : `web/WebApi.kt` (`visible`)
- `rechercher(items, &Trousseau, requete, &Options { dans, limite })` → `Resultat { id, titre,
  chemin, extrait, occurrences, dans_titre }` ; notes seulement. Erreurs `RequeteVide`,
  `DossierIntrouvable`.
- Repli : minuscules, accents et ligatures par `tableaux::replier` (même table que le tri
  français), accents combinants (U+0300–U+036F) ignorés ; aucune dépendance (D-013). Le texte
  replié garde la correspondance vers les octets d'origine pour l'extrait.
- Champs : titre, texte des blocs (légendes d'images comprises), cellules des tableaux.
- Visibilité : règle `visible()` du pont Android **étendue aux ancêtres** — rien de l'intérieur
  d'un dossier protégé fermé (ni titre, ni chemin) ; une note porteuse de son verrou et fermée ne
  se trouve que par son titre, sans extrait. Contenu protégé lu par `Trousseau::blocs_de`.
- Extrait ≤ 160 caractères autour de la première occurrence du contenu (« … » aux bords coupés,
  retours à la ligne en espaces), sinon début du contenu. Tri : titre d'abord, puis
  `derniere_activite` décroissante, puis titre. `limite` 0 = sans limite (défaut 50).

### `note36-core::images` et `magasin` — compléments de FR-098
- `images::nom_reserve_windows` : `CON`, `PRN`, `AUX`, `NUL`, `COM1`…`COM9`, `LPT1`…`LPT9`, sans
  distinction de casse, sont refusés par `id_valide` (`IdInvalide`) : `NUL.img` serait le
  périphérique, pas un fichier. `COM0`, `COM10`, `NULL`… restent valides.
- Le chargement (`charger`, `Magasin::ouvrir`) nettoie aussi les temporaires orphelins de
  `images\` (`<id>-<uuid>.tmp` de plus d'une heure), jamais un `.img`.
- `Verrou` compte les fils d'attente lancés (`fils_lances`, tests) : le test de reprise prouve
  que la demande suivante reprend l'attente en suspens au lieu d'en lancer une autre.

### `note36-core::corbeille` (FR-013) — pas d'équivalent Android
- `corbeille.json` (`Corbeille { version, entrees }`, `FichierJson`, `Changement::Corbeille`) :
  `Entree { idEntree, supprimeLe, origine ("application" | "ia" | "synchro"), racine,
  parentIdOrigine, items }`, items tels quels (chiffrés compris). Hors des `Item` : ni exportée
  dans un `.36note`, ni synchronisée.
- Méthodes d'`Operations` : `supprimer(id, origine)` → `Suppression { id_entree, avertissement }`
  (l'élément et ses descendants ; l'IA ne supprime pas un élément lui-même verrouillé, un dossier
  contenant un coffre fermé peut partir),
  `restaurer(id_entree)` (placement D-031 : élément en clair, ou racine qui porte son verrou →
  parent d'origine s'il existe, est un dossier et n'est dans aucun coffre, sinon racine ;
  élément chiffré pour un coffre P qui l'englobait → P doit exister avec le même verrou que
  celui noté à la suppression dans `Entree::verrou_porteur` (sel + jeton), puis parent
  d'origine s'il est toujours dans P, sinon directement dans P ; P disparu ou changé →
  `ErreurCorbeille::PorteurAbsent` « Restaurez d'abord le dossier protégé d'origine », rien
  d'écrit, l'entrée reste ; entrée ancienne sans verrou noté : P présent admis. Puis
  `coffres::faire_respecter` sur l'état final avant toute écriture (refus
  `ErreurCorbeille::Coffre`). Un id repris entre-temps → nouveaux ids pour toute la copie,
  `parentId` et `lockOwnerId` internes remappés), `vider`, `vider_tout`, `purger_corbeille(maintenant, jours)`,
  `purger_corbeille_selon_config` (`corbeilleJours` ; `config.json` illisible : aucune purge, le
  délai choisi est inconnu ; réécrit ensuite, il prend le plus long, `CORBEILLE_JOURS_MAX` = 90,
  par `FichierJson::si_illisible`), `lister_corbeille` (récentes d'abord). Une note temporaire déjà échue
  revient sans échéance : la purge des notes échues l'effacerait aussitôt.
- Ordre des écritures, pour ne jamais rien perdre (au pire un doublon) : `supprimer` écrit la
  corbeille puis `36note.json` dans la **même** transaction `Magasin::modifier` (corbeille lue
  strictement et écrite par `ecrire_atomique` + `noter_ecriture`, le verrou commun étant déjà
  tenu). `restaurer` (FR-099) lit l'entrée **sous** le verrou des notes, y note la marque
  `restauration` (ids écrits) dans `corbeille.json`, écrit `36note.json`, puis retire l'entrée ;
  une restauration qui trouve **tous** les ids marqués dans les notes rend ces ids sans rien
  dupliquer (deux processus, ou panne avant le retrait) ; une partie seulement : tout est
  restauré avec de nouveaux ids. Corbeille illisible au moment de
  supprimer : mise de côté (`.illisible-…`), recommencée vide, une fois, et **signalée**
  (`Suppression::avertissement`, à afficher) ; `restaurer` rend alors `CorbeilleIllisible`.
- Images : gardées tant qu'une entrée ou un élément vivant les cite (`imageIds`) ; `vider*`,
  `purger_corbeille` et `Operations::purger_expirees` n'effacent que les orphelines. `vider*`
  calcule les images encore citées sous le verrou (`36note.json` relu par `magasin::charger`)
  et les efface après l'écriture de la corbeille.
- `operations::nettoyer_titre` : blancs de bord de `trim()` de Kotlin (`blanc_kotlin` : U+0085
  conservé, espaces insécables retirés).

### `note36-core::echange` — export et import `.36note` (FR-016) — référence Android : `data/exchange/Exporter.kt`
- `sous_arbre(&Item, &[Item])` (`subtree`) : l'élément détaché, puis ses descendants en largeur ;
  porteur de la protection inclus (détaché) quand elle vient d'un parent.
- `exporter(dossier_donnees, items)` : `Note36Document` mis en page (4 espaces, sans fin de
  ligne, comme `prettyPrint`), `exportedAt` = maintenant, `images` = fichiers `.img` **chiffrés**
  des `imageIds` (`images_pour` : absente ou illisible → omise). `document_36note(items, images,
  date)` pour une date donnée. Rien n'est jamais déchiffré. Plus de 128 Mio
  (`OCTETS_MAX_SAUVEGARDE`, même plafond sur Android) : `ExportTropGros`, rien n'est écrit, car
  le fichier ne pourrait pas être relu.
- Lecture d'un fichier reçu : `lire_fichier` / `texte_importe` refusent vide (`Vide`), > 16 Mio
  (`TropGros`) ou > 128 Mio pour un `.36note` (`SauvegardeTropGrosse`), sans jamais lire plus que
  le plafond + 1 octet, et octet nul dans les 4 premiers Kio (`PasUneNote`) ; BOM retiré, UTF-8
  invalide remplacé.
- Import : `lire_document`, `renumeroter(items, parent_cible)` / `analyser_36note` (`parseNote36` :
  UUID neufs, `parentId` remappé sinon cible, `lockOwnerId` remappé sinon l'élément lui-même,
  dates et champs inconnus gardés) ; `installer_images` repose les images sans écraser
  (`ImagesInstallees { posees, deja_presentes, refusees }`, une refusée n'arrête pas les autres).
- `nom_de_fichier_sur(titre, extension)` (`safeFileName`) ; lettres = `char::is_alphabetic`,
  60 unités UTF-16 sans couper un caractère, nom réservé de Windows suffixé `_`.
- Texte identique à celui d'Android aux clés près de `cellSpans` / `images` (triées, D-017) ;
  vecteur `tests/vecteurs/rust/export.json` relu par Android (`VecteursRustTest`).

### `note36-core::suppressions` (FR-074) — référence Android : `data/Suppressions.kt`
- `sync/suppressions.json` : liste JSON d'`AvisSuppression { id, supprimeLe, origine }` (champs
  inconnus gardés), **même format que `suppressions.json` d'Android** ; origines du PC `pc`,
  `ia`, `expiration`, `synchro` (`origine_de(corbeille::Origine)`), celles d'Android relues
  telles quelles (`telephone`, `pont`…). Hors des `Item` : ni dans `36note.json`, ni exporté dans
  un `.36note`.
- Écrit **dans la même transaction** que le retrait (`noter_sous_verrou`, verrou commun tenu,
  après la corbeille et avant `36note.json`) : `Operations::supprimer` (élément et descendants,
  une date commune = `Entree::supprime_le` ; une suppression appliquée par une synchro passe par
  l'origine `Synchro`) et `Operations::purger_expirees` (`expiration`, date = `maintenant`). Une
  panne entre les deux laisse au pire un avis pour un élément encore présent.
- `Operations::restaurer` retire les avis des ids remis (`retirer_sous_verrou`) ; restaurés sous
  de nouveaux ids, les anciens gardent leur avis.
- `Operations::purger_avis_suppression(maintenant)`, **à appeler au lancement** : oublie les avis
  de plus de 180 jours (`CONSERVATION_MS`) et ceux des éléments de nouveau présents.
- Lecture : `suppressions::lire(&Magasin)` (sous verrou) ; principal illisible → gardé en
  `suppressions.json.illisible-<ms>` et copie de secours `suppressions.json.bak` relue (elle
  reçoit l'ancien contenu lisible à chaque écriture atomique).

### `note36-core::journal_ia` (FR-014) — pas d'équivalent Android
- `ia-journal.jsonl` : une ligne JSON par écriture de l'IA, `Ligne { id, horodatage, client,
  outil, cible, resume, avant, apres, idEntreeCorbeille?, annule? }`. `avant`/`apres` = l'`Item`
  **tel que stocké** (chiffré pour une note protégée) ; `null` pour une
  création (`avant`) ou une suppression (`apres`, avec `idEntreeCorbeille`). `client` nettoyé,
  40 caractères au plus (`inconnu` si vide) ; `resume` sur une ligne, 200 au plus, rédigé par
  l'appelant **sans le contenu** (titre et nature de l'écriture). Local : ni synchronisé, ni
  exporté.
- `JournalIa::new(&Magasin)` : `noter(Ecriture)` (ajout d'une ligne complète sous le verrou
  commun, `noter_ecriture` avec le contenu complet, `flush` + `sync_data` ; une dernière ligne
  tronquée est ignorée à la lecture et l'ajout suivant repart sur une ligne neuve),
  `oublier_contenus(ids)` (retire le texte en clair de ces éléments, archives comprises, et marque
  la ligne `contenuEfface` : elle reste lisible mais ne s'annule plus),
  `lister(limite, avant)` (antéchronologique, archives comprises ; `avant` = horodatage strict
  pour la page suivante ; 0 = sans limite), `trouver(id)`.
- D-041 / FR-113 — `noter_pendant(decrire, operation)` : la ligne s'écrit **dans la
  transaction** qu'elle décrit. `Magasin` porte, par fil et par magasin, une « suite de
  transaction » (`magasin::SuiteTransaction`, installée par `avec_suite`, `thread_local`) que
  `Magasin::modifier` appelle sous le verrou après la modification et avant `36note.json`
  (`suite_en_avance`), puis `terminer(réussie)` ; la corbeille l'appelle plus tôt, avant
  `corbeille.json` et les avis de suppression. `decrire(&Transaction)` reconnaît l'écriture dans
  l'état avant / après (`avant`, `apres`, `modifie`, `cree`, `crees`, `entree_corbeille`) ;
  `None` = transaction non concernée. Ligne impossible → transaction abandonnée, rien d'écrit ;
  `36note.json` impossible après la ligne → ligne retirée (`tronquer`). Une ligne par
  transaction concernée (le dossier rapide créé avant la note a la sienne).
  FR-116 : `modifier` appelle `SuiteTransaction::debut` au début de chaque transaction (`en_cours`
  remis à zéro) et `terminer` par une garde (`FinSuite`, `Drop`) même si la modification panique
  et que la panique est rattrapée plus haut : aucune ligne fantôme, la suivante est journalisée.
- Rotation au-delà de 20 Mio : `ia-journal-AAAAMMJJ-HHMMSS[-n].jsonl` (UTC, toujours trié après
  les archives existantes), 3 archives au plus.
- `Operations::annuler(id_ligne)` : seulement si l'élément est toujours égal à `apres`
  (`openedAt` mis à part) — modification → `avant` remis (parent disparu → racine) ; création →
  corbeille (origine `application`, via `supprimer_si`, vérifié dans la transaction) ;
  suppression → `restaurer_si(idEntreeCorbeille, élément absent)` (FR-116 : ligne fantôme dont
  l'élément est toujours là → `ModifieDepuis`, rien restauré en double). Sinon `ModifieDepuis`,
  rien ne change ni n'est journalisé. L'annulation est journalisée (client `36Note`, outil
  `annuler`, `annule` = id) **dans la transaction qui remet l'état** (FR-116,
  `noter_pendant_avec`) : ligne impossible → rien remis ; elle s'annule de même ; `DejaAnnulee`
  pour une seconde annulation.

### `note36-core::traces` — ancien texte d'une note protégée après coup
- `effacer(&Magasin)`, après la transaction qui protège : pour toutes les notes aujourd'hui
  protégées, retire leur texte en clair du journal de l'IA (`oublier_proteges` : une archive déjà
  nettoyée pour ces mêmes notes n'est pas relue, `ia-journal-nettoye.json` en garde la taille et
  une empreinte des identifiants), de la copie de
  secours (remplacée par l'état protégé seulement si elle en contient) et des bases de
  synchronisation (`sync/<source>/base/<id>.json`, effacées : pas d'ancêtre commun à la prochaine
  fusion). Appelée par `proteger`, `deplacer` / `deplacer_ensemble` (entrée dans un coffre),
  `restaurer`, l'import et la synchronisation quand du contenu vient d'être chiffré. Un échec est
  signalé sur la sortie d'erreur sans remettre la protection en cause ; repris à l'appel suivant.
- Suppression définitive (`vider`, `vider_tout`, purges) : `oublier_contenus` des éléments
  disparus.

### `note36-core::echange::fusion` — fusion d'une sauvegarde importée (FR-017) — référence Android : `data/exchange/DocumentMerge.kt`
- `Strategie` (`PlusRecente`, `Remplacer`, `GarderLesMiennes`, libellés et détails de
  `MergeStrategy`). `fusionner(importes, existants, destination, porteur_destination,
  strategie) -> Resultat { inseres, remplaces, ignores, rejoints, conflits }` ; clé de chemin =
  (parent final, nature, nom sans bords ni suffixes « (importé) », en minuscules), dossiers
  d'abord : un dossier est reconnu par son identifiant (il garde alors le nom et la place qu'il a
  ici), sinon par son chemin complet ; une note est reconnue à la première de ces marques, parmi celles
  en place que rien n'a prises : même identifiant (elle garde sa place), sinon même clé et contenu
  identique, sinon même clé et même date de création (connue, sans ambiguïté), sinon même clé si
  elle n'y désigne qu'une note de chaque côté ; sinon **ajoutée**. Interchangeabilité des protégés
  (sel + jeton, ou même porteur compatible), copie « (importé) » sinon, échéance reprise seulement
  si future (ajout compris), verrou de l'appareil gardé, renvois `lockOwnerId` remappés.
  `PlusRecente` compare `updatedAt`. Un élément ajouté garde l'identifiant du fichier s'il est
  libre et a la forme d'un UUID. `fusionner_avec` : heure et identifiants donnés (tests).
- `importer_sauvegarde(magasin, trousseau, contenu, dossier_ouvert, strategie)` :
  identifiants du fichier gardés jusqu'à la fusion, avis de suppression des éléments ajoutés
  retirés, destination par `destination_d_import` (note seule → dossier ouvert ;
  sauvegarde → accueil, refusée depuis un dossier protégé), fusion **et** application dans une
  seule transaction `Magasin::modifier`, où `coffres::faire_respecter` vérifie l'état final
  (D-028) : ce qui entre dans un coffre ouvert y est chiffré, ce qui entrerait en clair dans un
  coffre fermé fait refuser tout l'import (`ErreurImport::Coffre`). Images posées dans la
  transaction une fois l'import admis (seulement celles que désigne l'état final), effacées si
  l'écriture des notes échoue. Sans stratégie et avec des conflits : `Issue::ChoixRequis`, rien
  d'écrit ni posé ; rien à changer : aucun fichier de notes réécrit. Coffre d'accueil fermé :
  `DossierVerrouille`.

### `note36-core::coffres` — règle unique de cohérence des coffres (D-028, retour de revue de FR-017)
- `porteur_de(items, id)` : le plus proche ancêtre (ou lui-même) qui a un `lock` (`None` hors
  coffre ou dans un cycle de parents).
- `Releve::de(items)` (verrous avant l'opération) puis, sur l'état final, dans la transaction,
  `faire_respecter(&releve, items, ecrits, trousseau) -> Result<Bilan, ErreurCoffre>` : examine
  les éléments écrits, leurs descendants (porteur peut-être changé) et ceux qui désignent un
  verrou retiré, changé ou ajouté. Répare sans clé un renvoi `lockOwnerId` sans contenu en jeu
  (dossier, élément en clair hors coffre) ; chiffre une note en clair entrant dans un coffre
  ouvert ; rattache (même sel + jeton) ou rechiffre (deux coffres ouverts) une note chiffrée pour
  un autre porteur. Sinon refus, `items` intact : `CoffreFerme { porteur, element }` (clé absente,
  ou ouverte avant un changement de mot de passe : vérifiée contre le verrou final) ou
  `CoffreIncoherent { element, raison }` (`ChiffreHorsCoffre`, `ClairEtChiffre`, `VerrouChange` =
  règle 4, `PorteurInconnu`, `Indechiffrable`). `Bilan { chiffres, rattaches, verrous_changes }`.
- Contenu chiffré entrant vérifié (D-032, point 4) : un élément écrit par l'opération et déjà
  chiffré pour son porteur (ou rattaché à lui) doit se déchiffrer avec sa clé quand le coffre est
  ouvert, sinon `CoffreIncoherent { raison: Indechiffrable }` ; coffre fermé : admis tel quel ;
  chiffré avec une clé ouverte que le verrou n'accepte plus : `CoffreFerme`.
- Appelée par `echange::fusion` ; à appeler par la synchronisation (FR-077/080/083) et les
  outils d'écriture de `note36-ia`. Une incohérence ancienne hors des éléments touchés n'est pas
  examinée.

### `note36-sync::mode_fichier` — compléments de FR-101
- `lire_element(id)` refuse un fichier dont l'élément porte un autre `id`
  (`ErreurSync::IdentiteIncorrecte { chemin, attendu, lu }`) : copie sous un autre nom, ou
  fichier remis en arrière par le service de stockage.
- `DossierSync::ouvrir`, phrase vérifiée, supprime les temporaires `<nom>-<uuid>.tmp` de plus de
  `AGE_TEMPORAIRE_PARTAGE` (24 h) à la racine et dans `elements`, `images`, `suppressions`,
  `appareils` (`nettoyer_temporaires(age)` ; rien d'autre n'est touché). 24 h et non une heure :
  un autre appareil peut écrire, et le service livre parfois avec retard.

### `note36-ia::outils_lecture` — outils de lecture (FR-021) — référence Android : `web/WebApi.kt` (`arbre`, `visible`)
- Le connecteur n'a **aucune clé** (autre processus que l'application) : tout élément protégé
  (verrou sur lui ou un ancêtre, ou contenu chiffré) est verrouillé pour lui, même ouvert dans
  l'application. Son titre peut apparaître (règle `visible` d'Android : seul le porteur du
  verrou), jamais son contenu ni ses enfants. Aucun outil de lecture n'écrit (ni données, ni
  journal de l'IA) : vérifié par comparaison du contenu de tous les fichiers du dossier.
- `lister {dossier?, profondeur? 1..20, défaut 3}` → `{profondeur, elements: [{id, type
  ("dossier" | "note"), titre, couleur, epingle, modifie (ISO 8601 UTC, `null` si 0), expire,
  protege, verrouille, dossiers?, notes?, enfants?}], dossier?}`. Tri : dossiers, épinglés,
  `position`, titre en minuscules. Dossier protégé : `dossiers`/`notes` à `null`, jamais
  d'`enfants`. Parent absent → racine ; un cycle ne boucle pas. Refus : dossier inconnu (un
  élément d'un coffre fermé l'est aussi), note, dossier protégé.
- `lire_note {id, format? "markdown" | "blocs"}` → Markdown enrichi
  (`note_vers_markdown_en(…, Fuseau::EuropeCentrale, MiseEnForme::Enrichie)`, aussi en texte)
  ou blocs du modèle. Refus, contrôlé **avant** le type : « Note protégée : son contenu n'est
  pas accessible au connecteur » ; puis dossier, inconnue.
- `rechercher {texte, dossier?, limite? 1..100, défaut 20}` → `{nombre, resultats: [{id,
  titre, chemin, extrait, occurrences, dansTitre}]}` par `recherche::rechercher` avec un
  trousseau vide ; défense en plus : d'une note protégée, seul un titre correspondant est
  rendu, sans extrait (`occurrences` = 1). Dossier protégé → refus.
- `Registre::standard()` enregistre ces trois outils ; aucun argument de mot de passe dans les
  schémas (FR-071).

### `note36-core::arborescence` — portefeuilles, sections, pages (FR-052, D-009)
- `Arborescence::calculer(items, &MetaPc)` → `portefeuilles[] { id, titre, couleur, sections[]
  { id, titre, couleur, entrees[] } }`, `Entree::Page(Page { id, titre, niveau, sous_pages })` ou
  `Entree::Groupe(Groupe { …, entrees })`. Portefeuille = dossier racine, section = dossier
  enfant, page = note ; dossier dans une section → groupe de pages imbriqué ; notes posées dans
  un portefeuille → section automatique « Sans section » (`id` None) ; notes à la racine (ou au
  parent disparu) → portefeuille automatique « Non classées » (`id` None). Aucun `Item` modifié.
- Ordre : `Item.position`, puis titre (`tableaux::comparer_francais`), puis id ; couleur =
  `colorIndex`. `ordreSections` / `ordrePages` de `meta-pc.json` ne servent plus (D-009).
- Sous-pages : `pagesMeres` ; relation valable entre deux notes distinctes de même parent, sans
  cycle, 3 niveaux au plus (au-delà : rattachée au dernier niveau permis). `faire_sous_page` /
  `promouvoir` n'écrivent que `meta-pc.json` (refus typés `ErreurArborescence`).
  `MetaPc::nettoyer` retire aussi les relations devenues impossibles ; `MetaPc::oublier(ids)`
  rend des métadonnées par défaut à un élément restauré (D-024, à appeler après
  `Operations::restaurer`).

### `note36-sync::registre` — sources et registre de synchronisation (FR-076)
- `sync/sources.json` : liste JSON `[Source { id (UUID, nom du dossier), type "telephone" |
  "dossier", nom, adresse? (pont), chemin? (dossier partagé), portee (défaut "base", D-006) }]`,
  champs inconnus gardés. `lire_sources`, `ajouter_source` (identifiant de nom de fichier, type
  connu, pas de doublon), `retirer_source` (efface `sync/<source>/` **puis** retire la source :
  un effacement raté laisse la source déclarée, on peut réessayer).
- `sync/<source>/registre.json` : `{format: 1, elements: {id: {empreinte, accordLe}}}` ;
  `sync/<source>/base/<id>.json` : l'`Item` tel qu'au dernier accord, forme stockée (chiffrée
  s'il est protégé). `lire_registre` (vide avant la première synchro ; illisible → erreur, jamais
  écrasé), `lire_base(source, id)`.
- `enregistrer_accord(source, accordes, maintenant)`, **après** une synchro entièrement réussie :
  `accordes` = état convenu complet, le registre est remplacé (un élément absent sort avec sa
  base) ; `accordLe` gardé si l'empreinte n'a pas changé. Ordre : bases (atomiques, une base déjà
  juste n'est pas réécrite), puis `registre.json` (atomique, **point de validation**), puis ménage
  des bases inutiles. Interrompu avant le registre : l'ancien registre reste. Une base qui ne
  correspond plus au registre (id ou empreinte, ou fichier abîmé) n'est jamais servie :
  `lire_base` rend `None`, la fusion se fait sans ancêtre commun (conflit montré).
- Tout sous le verrou commun du magasin. Remarque de revue de FR-101 traitée ici :
  `DossierSync::ecrire_registre` / `ecrire_suppressions` inscrivent l'appareil (`appareil`) dans
  le fichier, `lire_registre` / `lire_suppressions` refusent celui d'un autre appareil
  (`ErreurSync::IdentiteIncorrecte`) ; un fichier ancien sans appareil inscrit reste accepté.

### `note36-sync::decision` — moteur de décision par élément (FR-077)
- `decider(local, distant, &Registre, avis_locaux, avis_distants) -> Plan` : local = PC
  (`36note.json`, sans la corbeille), distant = la source ; avis = identifiants supprimés de
  chaque côté (FR-074 / FR-075). « Inchangé » = empreinte (FR-072) égale à celle du registre
  (FR-076) ; **aucune date** n'est lue. Table complète en tête du module : copie d'un seul côté,
  suppression propagée (le registre suffit à dire « supprimé »), conflits
  `ModifieDesDeuxCotes`, `SupprimeIciModifieLaBas`, `ModifieIciSupprimeLaBas`,
  `CreeDesDeuxCotesDifferent` ; deux côtés arrivés au même contenu → `Rien` (accord). Sans
  registre (première synchro) : identiques → accord, différents → conflit, d'un seul côté →
  copie, sauf avis de suppression de l'autre côté → conflit (ni suppression ni résurrection
  silencieuses).
- `Decision { action, a_la_racine, protege }` : `a_la_racine` = copie dont le parent n'existera
  pas de l'autre côté (supprimé, absent, en conflit) — l'application du plan (FR-080) la rattache
  à la racine des deux côtés avant de supprimer l'ancien parent ; `protege` = conflit sur un
  élément d'un coffre (`coffres::porteur_de`).
- `Plan` : `action(id)`, `compteurs()` (`vers_pc`, `vers_source`, `supprimees`, `conflits`),
  `automatiques(copier_sans_demander)` / `a_revoir(copier_sans_demander)` (option « Copier sans
  demander ce qui n'a changé que d'un côté » ; sans elle tout passe en revue),
  `copies_ordonnees(vers_distant)` (parents d'abord).
- `fusion_proposee(conflit, base, pc, distant) -> Option<Fusion>` : `fusion::fusionner` pour une
  note en clair modifiée (ou créée) des deux côtés ; `None` pour une suppression, un dossier ou un
  contenu chiffré. Provisoire (D-020). Le plan n'écrit rien ; FR-080 l'appliquera en passant par
  `coffres::faire_respecter` (D-028).
- Seuls des `Item` entrent : `meta-pc.json`, `config.json`, la corbeille et le journal de l'IA ne
  sont jamais synchronisés (test : un élément mis à la corbeille donne `SupprimerDistant`).

### `note36-sync::synchro` — moteur commun de synchronisation (FR-080, FR-083)
- L'autre côté est un `trait Distant { etat, lire(ids), lire_image(id), appliquer(&Envoi) -> Retour, conclure(&Conclusion), concurrente_tranchee(empreinte) -> bool, sous_dossiers_exiges() }`.
  `EtatDistant{empreintes, avis, concurrentes}` ne porte que des empreintes (FR-072) et des
  identifiants. `Envoi{ecrire: [(Item, empreinte attendue | None)], supprimer: [(id, attendue)],
  images: {id: contenu .img chiffré}}`. `Retour{refuses}` correspond aux 409 élément par élément.
- `analyser(magasin, source, distant) -> Analyse{plan, etat_distant, distants, anciens, retenus, concurrentes}` :
  un premier `decision::decider_sur_manifeste` sur les seules empreintes donne la liste à lire
  (`Plan::a_lire_distant`). Seuls ces éléments sont lus, puis le plan est recalculé. `anciens` :
  version de l'autre côté de ce qui n'a changé qu'ici, prise dans la base du dernier accord.
- Versions concurrentes (copies d'un service cloud) différentes de celle de l'autre côté :
  - égale à la version du PC (le service a renommé la nôtre) : `Conflit(ModifieDesDeuxCotes)`,
    même si l'accord dit que seul l'autre côté a changé ;
  - troisième version d'une note : nouvelle note « … (copie) », prévue dans le plan comme une
    copie vers le PC (`Analyse::concurrentes`), puis envoyée de l'autre côté. Identifiant tiré de
    l'identifiant et de l'empreinte d'origine : jamais deux fois la même, sur aucun PC. Chacune
    dans sa transaction : un coffre fermé n'en retient qu'elle. Une version chiffrée n'est ajoutée
    que si la clé ouverte de son dossier la déchiffre (un autre PC a pu la chiffrer avec l'ancien
    mot de passe) et si ce dossier a le même verrou des deux côtés ; sinon elle attend, son fichier
    en place ;
  - `Conclusion::concurrentes_reprises` et `concurrente_tranchee` disent lesquelles peuvent être
    mises de côté : jamais avant que leur contenu soit dans les notes ou le conflit tranché. Un
    fichier tenu par un autre programme est rangé à une synchro suivante ; pour un conflit tranché,
    la version est notée dans les avis de suppression, pour ne pas revenir en « (copie) ».
- `appliquer(magasin, trousseau, &analyse, acceptes, distant, maintenant) -> Rapport`, dans cet ordre :
  1. `groupes::tenir` met de côté ce qui laisserait une note protégée illisible, ou ferait refuser
     toute la demande ; images vers le PC pour le reste ;
  2. notes supprimées de l'autre côté : à la corbeille (avec le verrou qui les ouvre) avant qu'un
     nouveau verrou arrive sur leur dossier ;
  3. **une** transaction `Magasin::modifier` (copies et rattachements à la racine), puis
     `coffres::faire_respecter` sur l'état final (D-028) ;
  4. dossiers supprimés de l'autre côté, les parents d'abord ; un dossier qui garderait un
     descendant non supprimé reste en attente. Pour toute suppression
     (`Operations::supprimer_si(id, Origine::Synchro, …)`), l'élément et tout ce qu'il emporterait
     sont comparés à l'analyse sous le verrou : changé entre-temps = gardé
     (`modifies_depuis_analyse`) ;
  5. envoi ;
  6. `conclure` ;
  7. `registre::enregistrer_accord_partiel` **en dernier** et **seulement sans refus**.

  L'accord porte sur la version désormais présente de l'autre côté. Les conflits, les changements
  non acceptés, les refus et les éléments en attente gardent leur ancien accord. Un élément qui
  n'est pas parti, ou que l'autre côté n'accepte pas pour lui-même (400 : titre trop long…), va
  dans `Retour::non_envoyes` et n'empêche pas d'enregistrer l'accord des autres.
- Titres « … (copie) » et « … (PC) » (`en_copie`) : le titre d'origine est raccourci pour que
  l'ensemble tienne dans `TITRE_MAX`, la limite du téléphone.
- Une note en clair arrivée protégée (ou chiffrée en entrant dans un coffre) : `traces::effacer`
  aussitôt après la transaction.
- `synchroniser(…, copier_sans_demander, maintenant)` = `analyser` + `appliquer(plan.automatiques(…))`.
- **D-032** :
  - `EtatDistant::liste` (`ListeDeclaree{nombre, empreinte}`, `empreinte_liste` = SHA-256 de
    `id:empreinte\n` triés) est vérifiée par `analyser`, sinon `ListeIncomplete` ;
  - `suppressions_massives` (plus de 10 suppressions ou plus de 20 % d'une base) retient toutes
    les suppressions sauf `suppressions_confirmees` ;
  - `verifier_forme_stockee` refuse un élément de coffre avec des blocs en clair, avant l'envoi
    et dans `registre::enregistrer_accord`.
  Le dossier partagé tient `manifeste.36e` (`ManifesteDossier{nombre, empreinteListe, elements,
  precedent?}`), écrit « en cours » avant les écritures puis final. Une liste lue doit être
  celle du manifeste ou un état intermédiaire cohérent. `EtatDistant::hors_liste` : éléments qui
  s'en écartent parce qu'un autre appareil écrit en même temps ; `analyser` les admet s'ils sont
  nouveaux pour ce PC, et attend (`ListeIncomplete`) s'ils sont tels que son dernier accord les
  connaît : c'est peut-être la suite (retrait, version neuve) qui n'est pas encore livrée.
  `EtatDistant::faits_ici` : ceux que ce PC a changés lui-même (son propre manifeste, renommé par le
  service cloud, le dit). Pas d'attente si la liste en donne un état qu'il a connu avant
  (`Accord::avant`), ou une version déjà livrée sous un autre nom.
- Dossiers protégés (`groupes`) : le contenu d'une note protégée est chiffré avec le verrou de son
  dossier, l'un sans l'autre rend la note illisible. `groupes::tenir` calcule l'état qu'auraient les
  deux côtés et met de côté, jusqu'à ce que le reste soit cohérent, ce qui y laisserait un contenu
  chiffré avec un autre verrou que celui de son dossier, un contenu en clair dans un dossier protégé
  fermé (l'autre côté est toujours pris pour fermé), ou un élément sans son dossier parent.
  - Deux passages : à l'analyse, tout étant accepté et ouvert (`Analyse::retenus`, plus aucune action
    dans le plan, ancien accord gardé), puis dans `appliquer`, avec ce qui est accepté et ouvert.
  - Chaque dossier retenu a sa raison dans `Rapport::refuses` (`Retenu::message`) : mot de passe
    changé d'un côté et contenu de l'autre (le retirer des deux côtés, synchroniser, le remettre),
    dossier fermé où une note entre, ou dont elle sort (l'ouvrir), dossier supprimé d'un côté (le supprimer
    aussi, ou retirer son mot de passe). Le reste se synchronise.
  - Mot de passe changé d'un côté et contenu de l'autre : les sous-dossiers modifiés attendent aussi
    (`Cotes::sous_dossiers`), sinon ils auraient changé des deux côtés une fois le mot de passe retiré.
    Ceux qu'on sort du dossier passent.
  - `Registre::illisibles` (`Illisible{empreinte, dossier, sel}`) : notes de l'autre côté que le mot de
    passe de leur dossier, ouvert ici, n'ouvre pas (écrites sur un PC avec l'ancien pendant qu'il
    changeait ailleurs). Chacune attend seule et n'empêche ni le reste, ni de retirer ce mot de passe.
    Oubliée dès que sa version, ou le mot de passe, change.
  - `Envoi::temoins` : dossiers protégés des notes chiffrées qui partent, joints sans être écrits. Si leur
    mot de passe a changé de l'autre côté depuis l'analyse, ces notes sont refusées : elles y seraient
    illisibles pour toujours. Un dossier seulement renommé ne refuse rien.
  - Un sous-dossier n'a pas de contenu : recevoir ou perdre le mot de passe de son dossier n'est pas
    compté comme un changement (`inchanges_sauf_protection`).
  - Un conflit sur une note qu'un côté n'a plus reste au choix de l'utilisateur : elle n'y laisse
    rien à l'ancien mot de passe. `resoudre_conflit` ramène avec elle ses dossiers disparus, et
    refuse une version chiffrée si le verrou de son dossier diffère des deux côtés, ou si plus aucun
    dossier connu ne l'ouvre (`dossier_qui_ouvre`) : écartée, elle serait perdue.
  - Un dossier dont le verrou change de l'autre côté part avec tout ce qui en dépend et tout ce qui y
    est rangé (`Envoi::groupes`), ou pas du tout. Le téléphone (`Distant::sous_dossiers_exiges`)
    refuse un nouveau verrou sans les sous-dossiers qu'il protège : inchangés, leur date avance
    d'une milliseconde et ils partent avec lui.
- Reprise après interruption : ce qui a déjà été copié est identique des deux côtés et revient en
  `Rien` (accord sans réécriture) ; l'ancien registre est intact puisqu'il est écrit en dernier.
- **D-037** :
  - `Analyse::empreintes_locales` : chaque élément du plan est comparé à son empreinte de
    l'analyse au début d'`appliquer`, puis encore sous le verrou dans la transaction (arrivées,
    rattachements) ; changé = rien d'écrit, `Rapport::modifies_depuis_analyse` (et `en_attente`),
    conflit à l'analyse suivante. Même contrôle dans `resoudre_conflit`.
  - `EtatDistant::appareil` / `Registre::appareil` (`registre::enregistrer_appareil` après
    l'accord) : un autre appareil que celui du registre → registre ignoré pour cette synchro
    (`Analyse::appareil_change`), aucune absence ne vaut suppression, aucun ancien accord gardé.
  - Images **nouvelles** posées dans la transaction après `faire_respecter`, effacées
    (`images::effacer`) si elle échoue, comme l'import (FR-017) ; remplacements après le commit.
    Point d'injection de test `ECHEC_POSE_IMAGE`.
  - `Envoi::parents` : parent connu (base du registre) de chaque suppression, pour découper par
    sous-arbres.

### `note36-sync::synchro_dossier` — dossier partagé comme `Distant` (FR-080)
- `DistantDossier::new(&DossierSync, appareil, nom, &mut CacheDossier)`. `CacheDossier` garde les
  éléments déchiffrés par nom de fichier, et un fichier n'est relu que si sa date ou sa taille
  change. Le compteur `dechiffres` sert au diagnostic.
- Un fichier `elements/<nom>.36e` dont l'élément porte l'identifiant `nom` est la version
  principale. Si son identifiant commence le nom sans l'égaler (`<id> (1)`, `<id>-PC`…), c'est une
  copie de conflit d'un service cloud. Elle est rangée dans `conflits/`
  (`DossierSync::ranger_copie`), jamais détruite, une fois son contenu identique à la version
  principale, repris dans les notes ou tranché ; sinon elle reste où elle est (`conflits/` n'est
  jamais relu). Les autres noms sont ignorés.
- Les avis distants sont l'union des `suppressions/<appareil>.36e` des **autres** appareils.
  La conclusion publie les avis du PC (hors origine « synchro ») puis `appareils/<pc>.36e`.
- `appliquer` **relit** chaque fichier et vérifie son empreinte contre celle attendue juste avant
  d'écrire (sinon refus, comme le 409 du pont). Il refuse de supprimer un dossier encore désigné
  comme parent, et tout un groupe `Envoi::groupes` dès qu'un de ses éléments est refusé. Il écrit
  les images si elles sont absentes ou différentes. Seuls les fichiers des éléments touchés sont
  réécrits.
- Plusieurs PC en même temps : `ecrire_manifeste` relit le manifeste du dossier et reprend tel quel
  ce qu'un autre y a changé depuis `etat`, sauf pour les éléments que cette synchro écrit ; rien
  n'est réécrit si rien ne change. Un manifeste renommé par le service cloud
  (`DossierSync::manifestes_renommes`) sert à reconnaître les changements de son auteur (l'autre
  appareil, ou ce PC) ; coupé avant la fin, son état `precedent` compte aussi. Il va dans `conflits/`
  quand tout ce qu'il décrit est arrivé : le service peut le livrer avant les notes. Un élément manquant n'est une suppression que si un
  manifeste renommé ne l'a plus **et** qu'un avis de suppression est publié ; sinon la synchro
  s'arrête.
- Un avis dit la version supprimée (`AvisSuppression::empreinte`, absente avant la 0.1.8). Une liste qui
  cite encore cette version, livrée avant le retrait, est alors expliquée ; une autre version de la même
  note a été écrite depuis, et n'attend aucun retrait.
- Une nouvelle note livrée avant son dossier attend (`ListeIncomplete`), un jour au plus
  (`ATTENTE_D_UN_DOSSIER`) ; ensuite elle va à la racine.
- Les avis de suppression sont publiés **avant** de retirer les fichiers : une synchro coupée entre les
  deux laisserait une absence que rien n'explique, et plus aucun PC ne se synchroniserait.
- `EtatDistant::images_absentes` : images citées sans fichier dans `images/`, renvoyées par le PC qui
  les a (D-067).
- Un fichier d'avis illisible, ou recopié sous un autre nom, est ignoré.
- `ouvrir_si_branche(racine, phrase) -> Option<DossierSync>` (`None` = « Non branchée ») ;
  `synchroniser_dossier(magasin, trousseau, source, Option<&DossierSync>, cache, copier, maintenant)
  -> EtatDossier::{NonBranche, Synchronise}`.
- `registre::identifiant_appareil(magasin)` : identifiant de ce PC, tiré une fois et rangé dans
  `sync/appareil.json`.
- `mode_fichier` : `FichierElement`, `DossierSync::{fichiers_elements, lire_fichier_element, ranger_copie}`.

### `note36-sync::pont` — client du pont du téléphone (FR-082)
- `AdressePont::analyser(texte)` accepte une IPv4 décimale ou une IPv6 littérale (entre crochets
  avec port), ou `localhost` (connexion à `127.0.0.1`, `Host: localhost:port`), avec le port 8037
  par défaut. Toute autre forme est refusée **avant** connexion, sans aucune résolution de nom.
- `ClientPont::{new, avec_jeton, appairer(code), etat_sync, lire_sync(ids), image_sync(id),
  appliquer_sync(&DemandeSync), obtenir_json(chemin), envoyer_json(chemin, &corps)}`.
  `lire_sync` découpe en paquets de 500. `image_sync` rend `None` sur un 404. `obtenir_json` et
  `envoyer_json` servent le connecteur (FR-087).
- Chaque requête ouvre une connexion : `Host`, `Connection: close`, `X-36-Jeton`, et
  `Content-Type: application/json` + `Content-Length` quand il y a un corps. Délais de 15 s.
  La réponse est lue par `Content-Length`, `chunked` ou jusqu'à la fermeture, plafonnée à 32 Mio.
  Les chemins avec espace ou caractère de contrôle sont refusés.
- `ErreurPont::{AdresseInvalide, Injoignable, NonAppaire, JetonExpire (401), Refuse (403),
  Introuvable (404), Conflit (409), TropGros (413), TypeRefuse (415), Verrouille (423), Statut,
  ReponseIllisible, ReponseTropGrande, ReponsePerdue}` (`ReponsePerdue` : un `POST` parti en entier
  dont la réponse manque ; il a pu être exécuté). Le message `{"erreur": …}` du pont est relayé tel quel.
  Le jeton est gardé dans un `Zeroizing` et absent du `Debug`.
- `trouver_adb(chemin réglé)` cherche `adb.exe` dans le chemin réglé, sinon dans le `PATH`.
  `lancer_adb_forward(adb, port)` lance un `Command` sans interpréteur, **sur un clic seulement**
  (D-011).
- Tests contre un faux pont local (`pont/faux_pont.rs`, `TcpListener` sur `127.0.0.1:0`).

### `note36-sync::secrets` — Gestionnaire d'identification de Windows (D-011)
- `trait Secrets { lire, ecrire, effacer }` a deux implémentations : `GestionnaireWindows` (crate
  `keyring` 3.6, magasin natif de Windows seulement, service « 36Note ») et `SecretsEnMemoire`
  (tests).
- Clés : `cle_jeton(source)` = `pont:<id>`, `cle_phrase(source)` = `dossier:<id>`.
  `effacer_source` est appelé au retrait de la source et par le bouton des paramètres.

### `note36-sync::synchro_telephone` — le téléphone comme `Distant` (FR-083)
- `DistantTelephone::new(&ClientPont)`.
  - `etat` lit `/api/sync/etat` : empreintes, avis, et la liste déclarée `nombre` +
    `empreinteListe` (D-032). Un identifiant en double donne `ListeIncomplete`.
  - `lire` appelle `/api/sync/lire`, et seulement pour les éléments du plan à copier ou à comparer.
    Les notes protégées arrivent chiffrées.
  - `lire_image` appelle `/api/sync/image`.
  - `appliquer` appelle `/api/sync/appliquer` en paquets bornés par les **deux** plafonds du
    pont (D-037) : `PAQUET_MAX` = 500 entrées par liste (écritures, suppressions, images) et
    `CORPS_MAX` = 24 Mio de corps (marge sous les 32 Mio), images comprises. Une écriture et ses
    images sont indivisibles ; trop grosse seule, elle est refusée pour elle seule (raison
    explicite). Les suppressions partent par sous-arbres, enfants avant le dossier. Un dossier
    dont le verrou change et ce qu'il protège tiennent dans une seule requête, sinon tout le
    groupe est refusé et rien n'en part. De même si l'un d'eux a changé sur le téléphone depuis
    l'analyse (relu juste avant l'envoi) : le téléphone ne refuserait que celui-là.
    `entrees_max` / `corps_max` sont réglables pour les tests. Un statut autre que 200 pour un
    élément (ou une image) est un refus : le registre n'est pas mis à jour et une nouvelle
    analyse est à proposer.
  - `etat` rend l'`appareil` du téléphone au moteur (registre, D-037), et `images_absentes` : les
    images que le téléphone cite sans en avoir le fichier (D-067). `None` avant la 1.28.
- `synchroniser_telephone(magasin, trousseau, source, &ClientPont, copier, maintenant)`.
- Conflits, communs aux deux sources (`synchro`) :
  - `versions_du_conflit(trousseau, type, base, pc, distant)` : une note protégée n'est comparée que si
    son coffre est ouvert (blocs déchiffrés par le trousseau, jamais écrits). Sinon `None`, c'est
    le choix sans comparaison.
  - `resoudre_conflit(…, id, Choix::{GarderPc, GarderDistant, Fusion{titre, blocs}}, distant, …)` :
    1. écrit la version retenue sur le PC en une transaction avec la règle des coffres
       (`Fusion` est rechiffrée par `Trousseau::preparer_ecriture` avec la même clé) ;
    2. l'envoie de l'autre côté avec l'empreinte attendue ;
    3. met à jour l'accord de cet élément seul, s'il n'y a pas de refus.
    `Rapport::compteurs` dit ce que la résolution a réellement écrit (version copiée sur le PC,
    envois acceptés de l'autre côté dont la copie « (PC) », suppressions) : le bilan de l'écran
    l'additionne (FR-128).
    Un 409 à l'étape 2 laisse la version tranchée sur le PC, registre inchangé : le conflit
    revient à l'analyse suivante, sans perte (test `conflit_refuse_409_apres_ecriture_du_pc…`).
    Garder la suppression d'un dossier qui n'est pas vide ici : refusé, il n'emporte pas une note
    gardée ou qui attend un choix.
- Images reçues (FR-107) : `image_a_ecrire(dossier, id, reçu, clé)` décide pour chaque image, en
  rendant `None`, `Some(false)` (poser) ou `Some(true)` (remplacer).
  - Le remplacement n'a lieu que si le contenu **déchiffré** diffère. La clé est lue dans le bloc,
    déchiffré par le trousseau quand la note est protégée.
  - Si la clé est inconnue, c'est l'empreinte SHA-256 du chiffré qui décide.
  - Une image illisible avec la clé du bloc ne remplace jamais une image lisible ; les deux
    illisibles : la locale reste, des deux côtés (Android `SyncApi.decider`, D-037).
  - Les images sont préparées avant la transaction des notes ; les nouvelles sont posées dedans,
    les remplacements après (D-037).
- Tests : `synchro_telephone/tests.rs`, contre un faux téléphone (faux pont qui imite
  `SyncApi.kt`, avec 409 élément par élément).

### `note36-app::synchro` — écran de synchronisation et sources (FR-084, FR-085)
- « Fichier › Synchroniser… » ouvre `sources::Synchronisation`, qui porte l'écran des sources et
  `EcranSynchro`. Secrets par `Arc<dyn Secrets + Send + Sync>` (`GestionnaireWindows`).
- `modele` : modèle pur de l'écran (cartes, choix permis, `peut_appliquer`, `choix_moteur`).
  Une note protégée n'est lue que par le trousseau de l'écran (coffre ouvert par « Déverrouiller
  et comparer », jeté à la fermeture) ; sinon aucune ligne, aucune fusion.
- `execution` : `Connexion::{Dossier, Telephone}` possède l'autre côté et voyage avec le travail
  (`Travail::ouvrir_puis`, un fil par analyse ou application). L'application relit
  `distant.etat()`, puis `synchro::appliquer` (changements d'un seul côté) et `resoudre_conflit`
  par carte : un dossier avant son contenu, sauf pour une suppression (`dans_l_ordre`).
- La revue nomme par leur titre les suppressions à confirmer (`Modele::lignes_suppressions`) et
  montre les dossiers protégés retenus. Le résumé dit la raison de chaque refus, regroupées.
- `sources` : ajout (appairage du pont, dossier créé ou rejoint), vérification (pastille), retrait,
  `rediriger_port` (`adb forward`, au clic seulement).
- `note36-sync::registre::ReglagesSynchro` (`sync/reglages.json`) : « Copier sans demander » et
  dernière synchro par source.
- FR-128 (essai avec la tablette) :
  - le nom saisi à l'ajout du téléphone est gardé (`sources::nom_distant`, « Téléphone » s'il
    est vide) : libellé « <nom> · câble USB », en-tête de l'analyse, barre d'état ; les boutons
    disent toujours « Garder le téléphone » (`EcranSynchro::telephone`). Nom nettoyé à la saisie
    (`sources::nom_ou` : caractères de contrôle ôtés, bords rognés, `LONGUEUR_NOM` = 40
    caractères, champ borné de même) ; dossier sans nom → « Dossier partagé » ;
  - « Renommer » sur chaque carte de « Sources de synchronisation » (sources enregistrées avant
    FR-128 dont le nom saisi avait été perdu) : champ en place, Entrée ou « Valider » enregistre,
    Échap ou « Annuler » abandonne ; nom nettoyé par `nom_ou` (vide → « Téléphone »).
    `registre::renommer_source` ne change que `nom` dans `sources.json` (adresse, chemin, champs
    inconnus, registre et appareil intacts ; jeton et phrase au Gestionnaire non touchés) ;
  - deux sources de même nom se distinguent : la vérification d'un téléphone joint le
    `nomAppareil` de `/api/etat` (`sources::verifier_avec_appareil`, nettoyé et borné, non
    enregistré), affiché en gris sous le nom de la carte quand le téléphone répond ;
  - `fond::Resume::JamaisSynchronise` (« Jamais synchronisé ») tant qu'une source n'a pas de
    date de dernière synchro ;
  - la fenêtre « Synchronisation » reste de l'ordre normal (`Middle`) : en `Foreground`, elle
    masquait ce qui s'ouvre après elle (déverrouillage d'un coffre, centré comme elle). À son
    ouverture, `EcranSynchro::passer_devant` demande le premier plan aux images suivantes tant
    qu'elle n'est pas dessus (au plus 3 images) : egui range les fenêtres qui veulent être
    dessus dans la même image selon leur ordre mémorisé (persisté par eframe), si bien qu'ouverte
    par un appui sur « Sources de synchronisation » elle restait dessous. Ce qui s'ouvre ensuite
    (déverrouillage, boîte modale, menu) passe devant elle ; `Synchronisation::fermer` ne ferme
    que l'écran des sources, l'analyse continue ;
  - « Synchroniser » de la barre de titre : `Synchronisation::synchroniser_maintenant` lance
    l'analyse de la seule source connectée (ou seule pas connue débranchée ou en erreur),
    sinon ouvre l'écran des sources ; le menu « Fichier › Synchroniser… » ouvre toujours
    l'écran des sources.
- D-037 : `EcranSynchro::fermer` lâche le contexte (trousseau de l'écran, clés). Le résumé compte
  `modifies_depuis_analyse` (« relancez l'analyse ») ; la revue avertit si l'appareil a changé.
  Un onglet ouvert se recharge après une synchro du même processus : la veille de `36note.json`
  compare taille et date (elle ne filtre pas les écritures du processus) et le cache en clair du
  trousseau suit la charge.

### `note36-app::synchro::fond` — synchronisation en tâche de fond (FR-109)
- `Fond::suivre`, à chaque image : passage au lancement puis toutes les
  `ReglagesSynchro::intervalle_minutes` (5 par défaut, 0 = jamais), un seul à la fois, sur un fil,
  reporté tant qu'un écran de synchronisation est ouvert.
- `BilanFond::en_attente` compte aussi les refus et les versions en double qui attendent un dossier
  protégé fermé : « Synchronisé » veut dire que tout est passé.
- `passer` n'écrit rien sans « Copier sans demander » ; avec, il n'applique que
  `Plan::automatiques(true)` avec `suppressions_confirmees = false` : jamais un conflit, jamais
  une suppression au-delà du seuil (D-032, D-035). Trousseau neuf : coffres fermés. Appareil
  changé (D-037) : rien d'appliqué, tout à revoir à l'écran ; les éléments changés sur le PC
  depuis l'analyse comptent comme conflits. Notes reprises de la copie de secours : en pause jusqu'à
  la réponse de l'utilisateur, et les accords sont vidés (`oublier_les_accords`, D-037) : ce qui
  manque ici est repris de l'autre côté, jamais supprimé en face.
- `synchro::indicateur` : état publié dans le contexte egui, lu par la barre d'outils du mode
  rapide (`redaction::barre`), qui y dépose le clic ; `Synchronisation::colonne` le montre dans
  la vue complète.

### `note36-ia::outils_ecriture` — `creer_note`, `ajouter_a_la_note` (FR-022)
- `creer_note {titre, contenu?, dossier?}` → `{id, modifie}` ; `ajouter_a_la_note {id, texte,
  position? "fin" | "debut"}` → `{id, modifie, blocsAjoutes}`. Découpage (`decouper`) par
  l'import Markdown de FR-067 et FR-122 (`markdown::importer_markdown` : emphase en portions,
  sous-titres en titres T2 / T3) ; un titre `# …` de tête y reste le premier paragraphe, en
  titre T1 (`markdown::bloc_de_titre`).
- Écritures par `Operations` (trousseau vide : rien dans un élément protégé ; dossier protégé →
  « Dossier protégé : … », note protégée → « Note protégée : … », élément d'un coffre fermé →
  introuvable), bornes de FR-011 (refus `isError`). `ajouter_a_la_note` passe par
  `Operations::ajouter_blocs(id, blocs, au_debut) -> Modification { avant, apres }` : lecture,
  ajout et écriture dans **une seule** transaction `Magasin::modifier` (aucun ajout concurrent
  perdu, test de 50 + 50 écritures).
- Puis une ligne au journal de l'IA (`JournalIa::noter`) : client = `clientInfo.name` de
  `initialize` (retenu par `Contexte::definir_client`, `inconnu` sinon), `avant`/`apres` tels
  que stockés, résumé = nature de l'écriture et titre, jamais le contenu. Échec du journal après
  l'écriture → -32603 et diagnostic sur stderr.
- L'application (autre magasin sur le dossier) reçoit `Changement::Notes` en moins d'une
  seconde ; `Operations::annuler` sur la ligne d'un `creer_note` envoie la note à la corbeille.

### `note36-ia::outils_organisation` — organiser (FR-049)
- `creer_dossier {titre, parent?, couleur? 0..28}` → `{id, titre}` ; `renommer {id, titre}` ;
  `colorer {id, couleur}` ; `epingler {id, valeur}` (idempotent : déjà dans l'état demandé →
  `change: false`, rien d'écrit ni de journalisé) ; `deplacer {id, dossier: string | null}` ;
  `supprimer {id}` → corbeille, origine `ia`, texte « Envoyé à la corbeille de 36Note,
  restaurable » et `entreeCorbeille` ; `remplacer_texte {id, chercher, remplacer, tout? (vrai),
  casse? (vrai)}` → `{remplacements}` (0 n'est pas une erreur, rien d'écrit).
- Contrôle commun avant l'écriture (`element_modifiable`) : un élément protégé (lui ou un ancêtre
  verrouillé, contenu chiffré) est refusé sans rien en dire (« Élément protégé : … » ; pour
  `deplacer` : « Un élément protégé se déplace depuis 36Note ») ; un élément d'un coffre fermé est
  introuvable ; destination protégée refusée ; cycle refusé avant l'écriture. Puis `Operations`
  et une ligne au journal de l'IA (avant et après tels que stockés ; résumé sans contenu, ni le
  texte cherché).
- Cœur : `Operations::remplacer_texte` (lecture sans écriture d'abord, puis une transaction ;
  bornes de FR-011) et les fonctions pures `remplacer_dans_blocs` / `remplacer_dans_texte`
  (occurrences sans chevauchement, de gauche à droite ; casse ignorée caractère par caractère ;
  portions recalées par `styles::decaler`, de la dernière occurrence à la première ; cellules et
  `cellSpans` compris).
- D-007 : `supprimer` sera refusé en cible téléphone (cible pas encore disponible, FR-088).
  D-028 : rien n'entre dans un coffre ni n'en sort par ces outils ; en plus, `Operations`
  (`creer_rendu`, `ajouter_blocs`, `remplacer_texte`, `deplacer`) et `Operations::annuler` (cas
  modification) appellent `coffres::faire_respecter` sur l'état final, dans la transaction
  (`Releve::de` avant l'écriture) : réparé si le coffre est ouvert, sinon refus
  `ErreurOperation::Coffre` / `ErreurJournal::Coffre`, rien d'écrit. L'« après » rendu (journal)
  est l'état écrit. La restauration depuis la corbeille (et donc `annuler` d'une suppression)
  suit D-031 (voir `corbeille`).
- `docs/CONNECTEURS-IA.md` : liste des outils (tenue à jour par chaque fiche MCP).
- FR-022 (mineurs de revue) : `creer_note` et `creer_dossier` prennent l'élément « après » dans
  la transaction même (`Operations::creer_note_rendue` / `creer_dossier_rendu`, `creer_rendu`) ;
  FR-113 (D-041) remplace `journaliser` par `outils_ecriture::ecrire_journalise(contexte,
  magasin, outil, Visee, resume, operation)` : écriture et ligne dans la même transaction pour
  tous les outils d'écriture et d'organisation (`Visee::Element` / `Creation` / `NoteCreee`) ;
  ligne impossible → rien d'écrit, -32603. Magasin occupé (`ErreurMagasin::Occupe`, par
  `From<ErreurMagasin> for ErreurOutil`) → `ErreurOutil::Occupe` → erreur JSON-RPC
  `DONNEES_OCCUPEES` (-32001, « réessayez dans un instant »), jamais -32603. Attente du verrou :
  `--attente-verrou <s>` (1 à 600) ou `NOTE36_ATTENTE_VERROU` → `Contexte::avec_attente_verrou`.
  Cible téléphone : l'écriture est faite sur le pont avant la ligne locale ; ligne impossible →
  succès avec `avertissement` (`telephone::AVERTISSEMENT_NON_JOURNALISE`), jamais -32603 ;
  `notes_rapides_lister` lit l'arbre une fois (`Telephone::note_dans`).
  FR-116 : `ecrire_journalise_detaille` rend aussi les lignes écrites en cas d'échec ;
  `note_rapide_creer` dont le dossier rapide a été créé (et journalisé) mais pas la note répond
  par un refus exact (`outils_rapides::echec_apres_dossier` : dossier nommé, cause — occupé,
  écriture impossible sans détail interne, ou le refus —, « le dossier sera réutilisé »).

### `note36-ia::acces_proteges` — `--autoriser-mot-de-passe` (FR-071)
- Option de `options::analyser` (`Commande::Servir { autoriser_mot_de_passe }`, sans valeur,
  répétition refusée). Le binaire choisit alors `Registre::standard_avec_mots_de_passe()` et
  `Contexte::avec_mots_de_passe(emplacement, OUBLI_DES_CLES)` (15 min), écrit un avertissement
  sur stderr, et `initialize` rend `INSTRUCTIONS_MOTS_DE_PASSE`.
- `Contexte` : un `Trousseau` de session et la date du dernier usage de chaque clé
  (`Arc<Coffres>`). `trousseau()` purge d'abord les clés trop vieilles et celles dont le mot de
  passe a changé depuis (`fermer_perimes`) ; un fil de veille
  (`Weak`, s'arrête avec le contexte) purge aussi sans requête. `ouvrir_coffre` (refusé sans
  l'option), `utiliser_coffre` (repousse l'oubli). Sans l'option, le trousseau reste vide :
  comportement de FR-021/022 inchangé.
- `AvecMotDePasse(Box<dyn Outil>)` enveloppe les 10 outils de `OUTILS_AVEC_MOT_DE_PASSE` :
  schéma + `mot_de_passe` facultatif (1 à 1024 caractères) ; à l'appel, le retire des
  arguments, l'essaie (`chiffrement::verifier`) sur `Vue::verrous` de `id` puis `dossier`,
  ouvre ceux qu'il déverrouille (aucun → `REFUS_MOT_DE_PASSE`, sans écho), note l'usage des
  verrous visés, puis appelle l'outil sans le mot de passe.
- `Vue::ouverte(items, trousseau)` : `visible` et `protege` tiennent compte des coffres ouverts
  (porteur = verrou le plus proche, D-028 ; un renvoi `lockOwnerId` vers un autre coffre fermé
  reste protégé ; sans verrou au-dessus, un renvoi ou un contenu chiffré reste protégé).
  `note_lisible(items, id, trousseau)` ; `lire_note` et `lire_tableau` lisent
  `trousseau.blocs_de` ; les écritures de contenu passent `contexte.trousseau()` à `Operations`
  (chiffrement par `preparer_ecriture`) et `organisation::element_accessible`. Organisation,
  notes rapides et ressources gardent `Vue::new` (fermés).

### `note36-ia::telephone` — cible téléphone (FR-088) — référence Android : `web/WebApi.kt`, `docs/API-AUTOMATISATION.md`
- `options` : `Cible::Telephone { adresse, code }` ; `--code` (sinon `NOTE36_CODE`, lu par le
  binaire) et `--adresse` refusés hors cible téléphone, `--autoriser-mot-de-passe` refusé en
  cible téléphone. Adresse par `note36_sync::pont::AdressePont::analyser` (IP ou `localhost`,
  `localhost:8037` par défaut ; refus = code de sortie 2).
- `Telephone::demarrer(adresse, code, Arc<dyn Secrets>)` : avec code, `ClientPont::appairer` et
  jeton écrit dans les secrets (`GestionnaireWindows`, clé `cle_jeton("mcp-<hôte:port>")`) ;
  sans, jeton relu. Pas de client → chaque outil rend `APPAIRAGE_REQUIS` (ou le refus
  d'appairage) sans requête. 401 → client et jeton gardé effacés, `REAPPAIRAGE_REQUIS`.
  Traduction : 403 « Refusé par le téléphone : … », 409 `REFUS_CONFLIT`, 423
  `REFUS_NOTE_PROTEGEE`, 404 (message du pont, ou « mettez à jour » pour une adresse inconnue),
  413, injoignable. `ErreurPont::ReponsePerdue` (la demande est partie, pas de réponse) :
  `REFUS_REPONSE_PERDUE` et une ligne « issue inconnue » au journal. 507 (téléphone plein,
  l'écriture est dans sa mémoire et pas dans son fichier) : `REFUS_TELEPHONE_PLEIN`, qui dit de ne
  pas recommencer, et une ligne au journal.
- `items_depuis_arbre` : `/api/arbre` en `Item` sans contenu ; un élément `protege` dont le
  parent ne l'est pas porte un `LockInfo` factice et `lockOwnerId` = lui-même, ses descendants
  protégés renvoient à lui : `Vue::new` (aucune clé) applique telles quelles les règles de la
  cible PC (contenu des coffres invisible, notes protégées refusées), quel que soit l'état du
  coffre sur le téléphone. `Telephone::note(id)` ne demande `/api/note` qu'après ce contrôle
  (et refuse encore si la réponse dit `protege`) ; `modifie` de l'arbre (dernière activité)
  n'est jamais pris pour `base`, seule la date de `/api/note` l'est.
- `outils::registre` : les outils de `Registre::standard()` (`Registre::en_outils`) enveloppés
  (`SurTelephone` : nom, titre, description, schéma délégués), dans le même ordre, moins
  `NON_EXPOSES` (`supprimer`, D-038). Lecture : `outils_lecture::lister_dans` et `rendre_note`,
  `outils_tableaux::rendre_tableau` sur les données du pont. Contenu : relire, transformer par
  les mêmes fonctions que la cible PC (`remplacer_dans_blocs`, `appliquer_demande`,
  `demande_tableau` + `inserer_bloc`, `modifier_cellule`, règle d'`ajouter_lignes`), ne rien
  écrire si les blocs sont égaux, sinon `verifier_bornes` puis `POST /api/note {base,
  portionsAJour: true}`. Ajout : `decouper` + `/api/ajouter` ; création : `/api/creer` (avec
  `blocs`) ; organisation : `/api/renommer`, `/api/couleur`, `/api/epingler {valeur}`,
  `/api/deplacer {parent: ""}` pour la racine ; notes rapides : dossier racine « Notes
  rapides » (créé à la première). `rechercher` : `/api/rechercher`, puis filtre par `Vue`
  (protégée : titre seul, sans extrait ; dans un coffre : rien) et par `dossier` (ancêtres).
- Journal : `JournalIa::noter_avec(ecriture, extra)` (cœur, additif : `noter` inchangé), avec
  `appareil: "telephone"` et `adresse`, sans `avant` ni `apres` (`PasAnnulable`). Le magasin
  local n'est ouvert (et le dossier créé) qu'à la première écriture.
- `Contexte::pour_telephone` (`est_telephone`) : `initialize` rend `INSTRUCTIONS_TELEPHONE` et
  n'annonce pas `resources` ; `resources/*` → méthode inconnue.
- Tests : `telephone/faux_pont.rs` imite les adresses du pont sur un arbre en mémoire (jeton,
  401, 403, 409 par écriture concurrente, 423) ; `tests/session.rs` vérifie le binaire sans
  appairage (aucune connexion, aucun dossier créé) et que le code n'est jamais écrit.

### `note36-ia::ressources` — ressources `note://<id>` (FR-051)
- `initialize` annonce `capabilities.resources = {subscribe: false, listChanged: false}`.
- `resources/list {cursor?}` : notes visibles et non protégées (règles de `Vue`), triées par id,
  `PAR_PAGE` = 100 ; `nextCursor` = id de la dernière note de la page, la page suivante prend
  les ids strictement plus grands (stable si des notes sont créées ou supprimées entre deux
  pages ; curseur inconnu accepté, curseur non texte → -32602). Entrée : `{uri, name: titre,
  mimeType: "text/markdown"}`.
- `resources/templates/list` : `note://{id}`.
- `resources/read {uri}` : `contents: [{uri, mimeType, text}]`, Markdown enrichi (FR-015, même
  rendu que `lire_note`). `note://` suivi d'un id non vide sans `/ ? #` ; sinon, id inconnu ou
  dossier → -32002 « Ressource introuvable » ; protégé (élément ou ancêtre) → -32002 avec le refus
  de `lire_note`, vérifié avant le genre ; `uri` absente ou non texte → -32602.

### `note36-ia::outils_rapides` — notes rapides (FR-050)
- `notes_rapides_lister {limite? 1..200 (50)}` → `{notes: [{id, titre, modifie, protegee,
  extrait?}], total}` : enfants notes directs du dossier rapide, plus récente d'abord ; sans
  écriture (dossier cherché comme `Operations::dossier_rapide` — id de `config.json`, sinon nom
  à la racine, casse ignorée — mais jamais créé) ; protégée : pas d'extrait (80 caractères du
  corps, cellules comprises, blancs resserrés).
- `note_rapide_creer {texte}` → `{id, titre}` par `Operations::creer_note_rapide_rendue` (D-001 :
  première ligne = `Item.title`, suite = `blocks` ; dossier rapide créé au besoin ; note rendue
  par la transaction).
- `note_rapide_ajouter {id?, texte}` → `{id, titre, modifie}` par `Operations::ajouter_lignes`
  (dernier bloc paragraphe prolongé par `\n`, sinon nouveau paragraphe ; bornes ; D-028) ;
  sans `id`, la note rapide visible la plus récente ; protégée → refus de `lire_note`.
- Journal de l'IA pour les deux écritures (résumé sans contenu).

### `note36-ia::outils_mise_en_forme` — `mettre_en_forme` (FR-069)
- `{id, bloc?, cellule? {ligne, colonne}, cible {texte, occurrence? (1 | n | "toutes")} |
  {debut, fin}, attributs {gras?, italique?, souligne?, barre?, couleur? 0..28|null,
  surligneur? 0..28|null, taille? -2..3, taillePt? 0|TAILLES_POINTS, alignement?}}` →
  `{id, portions, modifie}`.
- `lire_demande` contrôle la combinaison (pas de `oneOf` dans le validateur) ; `appliquer_demande`
  (pure) : zones = bloc, cellule (`bloc` + `cellule`, depuis 0) ou, sans `bloc`, le texte de tous
  les blocs ; occurrences exactes sans chevauchement ; plage en caractères Unicode convertie en
  UTF-16 ; chaque attribut par `styles::appliquer` (algèbre de FR-026) ; `couleur`/`surligneur`
  `null` → `effacer_couleur`/`retirer_surligneur` ; alignement sur le bloc (`GAUCHE` → `None`),
  refusé pour une cellule. Refus → `ErreurOperation::Demande`, rendu tel quel en `isError`.
- Cœur : `Operations::modifier_contenu(id, Fn(&mut Vec<Block>) -> Result<Option<R>, _>)`, une
  transaction (essai à blanc sur une lecture d'abord : `None` ou refus → aucun fichier réécrit ;
  puis bornes, `preparer_ecriture`, D-028) ; servira aussi aux tableaux (FR-070).

### `note36-ia::outils_tableaux` — tableaux (FR-070)
- `inserer_tableau {id, lignes, entete? (vrai), position? ("fin" | index de bloc depuis 0)}` →
  `{id, bloc, modifie}` : `bloc_tableau` complète les lignes courtes ; insertion par
  `Operations::modifier_contenu` (position au-delà du nombre de blocs → refus `Demande`).
- `lire_tableau {id, bloc? | index? (depuis 1, défaut 1)}` → `{id, bloc, entete, lignes,
  misesEnForme, images}` (`cellSpans` tels que stockés ; `images` : nombre d'images par cellule
  « ligne:colonne », FR-141, jamais leurs clés) ; sans écriture.
- `modifier_cellule {id, bloc, ligne, colonne, texte, agrandir?}` : portions de la cellule
  recalées par `styles::recaler` ; hors du tableau → refus, ou extension de cellules vides avec
  `agrandir` (bornes 5 000 × 100).
- Bornes dans le schéma puis `verifier_bornes` ; note protégée refusée ; écritures journalisées.

### `note36-app::vue_complete` — vue complète façon OneNote (FR-053, FR-054, FR-055, D-009, D-019)
- `VueComplete::ouvrir(magasin, trousseau, reveil)` (à la première image de la vue complète,
  `app.rs` ; `trousseau` = celui du processus, D-042) ;
  `barre_titre(ui, theme)` remplit la zone centrale de la barre de titre (fil d'Ariane,
  « Synchroniser » grisé jusqu'en M4, menu ☰ → `SortieBarre` : Nouveautés, Couleurs, Quitter) ;
  `afficher(ctx, theme, sources)` dessine, dans cet ordre, la colonne des portefeuilles
  (`portefeuilles.rs`, `fondPanneau`, 210–230 points, repliable), le bandeau des onglets de
  sections (`sections.rs`, `fond`), la colonne des pages (`pages.rs`, `fondColonne`, 230–260
  points) et la page (`fondEdition`, `edition.rs`). Fenêtre étroite (FR-127) : la page garde au
  moins `pages::LARGEUR_PAGE_MIN` = 200 points ; la colonne des portefeuilles se replie
  d'elle-même faute de place (`portefeuilles::repli_impose`, bouton « Déplier » grisé, choix
  enregistré inchangé) et celle des pages se resserre (`pages::largeurs_permises`) : à
  480 points, 34 + 245 + 201. Aucune zone ne dépasse de la fenêtre ni de son panneau (test). `sources` dessine l'état des sources en bas
  de la colonne (`Synchronisation::etat_des_sources`).
- Données : `Arborescence::calculer` (FR-052) sur `Magasin::lire()` et `meta-pc.json`, refait
  quand l'un des deux change (deux `Veille` propres à la vue) et après chaque action.
- L'interface ne modifie rien pendant qu'elle dessine : elle empile des `Action` (choisir,
  créer, renommer, colorer, supprimer → corbeille, sous-page / promotion, déplacer, réordonner),
  appliquées en fin d'image. **Aucune écriture sur le fil d'interface (D-042)** : celles qui
  modifient les données partent au fil d'écriture **propre à la vue** (`onglets::ecrivain`,
  `Demande::Vue { jeton, OperationVue }`, `ecriture.rs` → `Operations` (sous-page créée :
  `creer_sous_page` ; ordre : `definir_positions`, une transaction chacune, FR-119),
  `arborescence::{faire_sous_page, promouvoir}`) ; les réponses sont lues au début de chaque
  image (`Reponse::Vue`) : section ou page créée → ouverte et proposée au renommage ; refus →
  bandeau d'erreur en tête de la page. Petites fenêtres (`afficher_dialogue`, `egui::Modal`) :
  à l'ouverture, le champ a le clavier et tout son texte choisi (`dialogue_vu`) ; Entrée valide,
  Échap annule ; à la fermeture d'un « Renommer » de la page ouverte, le clavier revient à la
  page (`demander_focus`), comme après « Recréer la page » (D-046) (FR-121).
  Une suppression nettoie `meta-pc.json` (D-024).
- Ordre glissé (onglets, pages sœurs) écrit dans `Item.position` (0, 1, 2…), comme le tri
  manuel d'Android (D-009) ; une page déplacée emmène ses sous-pages **dans la même
  transaction** (`Operations::deplacer_ensemble`, FR-056).
- Page (`edition.rs`) : `EditeurPage` (FR-057 à FR-060, ruban compris) pour la page choisie dès
  que son contenu est lisible ; page protégée fermée → `ruban::afficher_grise` + formulaire de
  `coffres_ui::deverrouillage` (rien n'est déchiffré avant). Enregistrement : `a_ecrire`
  (400 ms de calme, 5 s après un échec) → `Demande::Page(DemandeEcriture)` →
  `Operations::enregistrer_page` (note protégée chiffrée par le trousseau partagé) →
  `Reponse::Page` → `EditeurPage::reponse`. Images (FR-063, FR-064) : `autoriser_images(true)` à
  l'ouverture ; `a_poser_image` → `Demande::Image(DemandeImage)` (`DemandeImage::executer` sur le
  fil, avant le texte) → `Reponse::Image` → `image_faite` (le bloc n'est posé qu'après
  l'écriture du fichier ; `non_ecrite` attend aussi les images). Une page quittée avec du texte non écrit reste dans
  `quittees` jusqu'à ce qu'il le soit (y revenir la reprend, conflit ou échec compris). Données
  changées ailleurs → `changement_externe` de chaque éditeur. `tout_enregistrer`, `en_attente`,
  `bloquee`, `non_ecrites`, `montrer_non_ecrite`, `abandonner_ecritures` nourrissent
  `fermeture` avec ceux du mode rapide (`fermeture::combiner`). Reverrouillage : Fichier >
  Verrouiller tout (☰), inactivité, page quittée d'un verrou `autoRelock` ; la fermeture du
  coffre suit les écritures de la page dans la même file.
- Barre d'état (`etat.rs`, FR-068) : 28 px sur toute la largeur (panneau du bas posé avant les
  colonnes) ; « Portefeuille « Travail » · 4 sections · 27 pages » (pages au nom visible
  seulement) ; à droite « Dernière synchro : … » (`Synchronisation::dernieres_synchros`, donné
  par `app.rs` dans `derniere_synchro` ; « Aucune synchronisation » sans source) et les mots de
  la page (`compter_mots`, comme Word : apostrophe et trait d'union entre deux lettres ne coupent
  pas ; blocs et cellules ; recalculés quand la génération de l'édition change). Tout à droite,
  le réglage du zoom (`zoom::curseur`, le même qu'en mode rapide, FR-123).
- Organisation (`organisation.rs`, FR-056) : tri des pages par section (manuel `Item.position`,
  alphabétique à la française, récent `derniere_activite`), épinglées en tête dans chaque tri
  (`selection::trier`, appliqué à chaque `rafraichir`), retenu dans `config.json`
  (`vueComplete.tris`, `TriPages` ; manuel non écrit ; nom inconnu gardé, D-040) ; glisser pour
  réordonner seulement en tri manuel. Menu d'une page : Épingler, Couleur (29, blanc bordé),
  Note temporaire… (`EcranTemporaire` de FR-044) → `OperationVue::Epingler` / `Colorer` /
  `Expiration` ; 📌, ⏳ et barre de couleur dans la colonne. Recherche globale (Ctrl+Maj+F, ☰ >
  Fichier) : `recherche::rechercher` sur toutes les notes sauf ce qui est sous un coffre fermé ;
  clic → `ouvrir_page_partout` (portefeuille et section de la page). Colonne des pages :
  `show_viewport`, seules les lignes visibles sont dessinées.
- Protection (`protection.rs`, FR-111) : Protéger / Changer / Retirer dans les menus des
  portefeuilles, sections et pages (`Action::Coffre` → `EcranCoffre::pour` →
  `envoyer_coffre`) ; cadenas sur les lignes et les onglets ; un élément rangé dans un dossier
  verrouillé n'a pas de nom à l'écran (`nom_masque` : onglet « • • • » sans menu, fil d'Ariane,
  résultats de recherche) ; section ou portefeuille fermé → formulaire de son coffre dans la
  page, colonne des pages vide ; déplacement vers ou depuis un coffre fermé refusé avant tout
  envoi (`deplacement_permis`). « Synchroniser » de la barre de titre → `SortieBarre::synchroniser`
  → `Commande::Synchroniser`.
- `selection.rs`, sans interface : clés de mémoire, `choisir` (ce qui a disparu → premier
  disponible), pages à plat, sœur précédente (Tab), `reordonner`, `date_relative`.
- Ce qui est ouvert est retenu dans `config.json` (`vueComplete`), écrit par le fil
  (`OperationVue::Memoire`) seulement s'il change, jamais pendant un glisser, une écriture à la
  fois ; après un échec, nouvel essai réel une seconde plus tard. Tab / Maj+Tab sur la page choisie quand aucun champ n'a le
  clavier.
- Clavier (`panneaux.rs`, FR-119) : F6 / Maj+F6 font le tour portefeuilles → sections → pages →
  page ; chaque panneau note à chaque image son rectangle et sa cible (élément ouvert, à défaut
  le premier ou le champ de recherche ; la page : `Redaction::demander_focus`) ; le panneau
  courant est celui qui contient le widget qui a le focus ; une fenêtre ouverte garde le
  clavier. Repère du focus (FR-121, `peindre_repere_du_focus`) : l'élément qui a le clavier
  (ligne d'une colonne, onglet, bouton du ruban ou de la barre) est entouré d'un trait de 2 px à
  la couleur d'accent ; rien autour d'un champ de saisie ni de la page qui a le clavier (leur
  curseur suffit).
  Menu ☰ : Alt+F, Alt+M, Alt+A (comme le mode rapide) et Alt+E (Aide) l'ouvrent sur
  le sous-menu (`MENUS`, `MenuState::open_item`) ; AltGr (Ctrl+Alt) n'ouvre rien. Chaque bouton à
  icône a une infobulle (test `infobulle_sur_chaque_bouton_a_icone`) ; les pastilles de couleur
  portent le nom de leur teinte (`ruban::NOMS_TEINTES`).

### Menu « Styles » (FR-139, D-061) — `note36-core::lignes`, `note36-app::redaction::menu_styles`
- Format : `StyleSpan.code / mono / majuscules` (écrits seulement s'ils sont vrais) et
  `Block.style` (`chapeau`, `code`, valeur future gardée) ; `Block::est_code`, `est_chapeau`.
  `styles::Attribut::{Code, Mono, Majuscules}` (`Attribut::STYLES`, hors `TOUS` qui reste
  l'ordre de Kotlin) : basculer, effacer et l'héritage à la frappe (`recaler`) valent pour eux.
- `Document::definir_style` (lignes visées → bloc à part, comme `aligner` ; un bloc de code est
  un paragraphe et rejoint ses voisins de code), `style_de_ligne`, `dans_le_code`. `couper`
  garde le style. Entrée : dans un bloc de code, nouvelle ligne du bloc, et sur sa dernière ligne
  vide on en sort (`entree_dans_le_code`) ; un chapeau se coupe comme un titre.
- Édition (`redaction/edition/styles.rs`) : `etat_styles` (cases cochées), `appliquer_style`
  (une étape d'annulation, posée par `Redaction::agir`) ; dans un bloc de code, `inserer`
  entre le texte tel quel, Tab met quatre espaces, un collage est brut.
- Menu (`menu_styles.rs`) : `Style`, `ENTREES` (libellé, raccourci), `EtatStyles`,
  **`liste(ui, theme, &etat) -> Option<Style>`** à appeler dans un menu déjà ouvert — réutilisable
  par le menu clic droit (FR-137) : le style choisi se demande par
  `barre::demander_action(ctx, Action::Style(style))` (ou `Redaction::agir`) ; `bouton` dessine
  « Styles » et son menu (barre du mode rapide, ruban). `raccourci(touche, modificateurs)` ;
  Ctrl+Maj+C arrive en `Event::Copy` avec Maj (comme Ctrl+Maj+X Barré).
- Rendu (`styles_texte.rs`, `mise_en_forme.rs`, `vue_page.rs`) : `Decor` (plages du code en
  ligne, bande du bloc de code, chapeau) porté par `LigneMise` / `Affichee` et peint sous le
  texte par `Redaction::peindre_styles` ; `fond_code` = fond d'édition teinté vers le texte, texte
  ≥ 4,5:1 (27 thèmes × 2 modes, test). Mode rapide : rangées de 28 px pour un chapeau (cache des
  rangées par `cle_rapide`, numéro au milieu de la première rangée), « Petit » plus petit sur la
  même rangée. Page : chapeau 14 pt couleur secondaire, chasse fixe (`FontFamily::Monospace`)
  pour code et machine à écrire, bloc de code sans retour à la ligne, coupé à sa bande, décalage
  horizontal par bloc dans la mémoire egui (`defiler` : Maj+molette, suivi du curseur, via
  `Affichee.retrait`). Majuscules : `majuscules_affichees`, caractère pour caractère.
- Échanges : Markdown (core, `` `code` `` aussi dans l'export Android, clôtures ```` ``` ````,
  import des deux) ; presse-papiers HTML (`<code>`, `<tt>`, `<small>`, `text-transform`,
  `<pre><code>`, `<p class="lead">`, et leur import, `Collage.styles`) ; IA `mettre_en_forme`
  (`code`, `mono`, `majuscules`, `style`). `hors_rapide` ignore le surligneur jaune et « Petit ».
