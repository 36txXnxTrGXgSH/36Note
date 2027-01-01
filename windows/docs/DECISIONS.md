# Décisions du décisionnaire

Réponses fermes aux questions des agents. Elles complètent `docs/CAHIER-DES-CHARGES.md` et
s'imposent comme lui. Numérotées dans l'ordre où elles ont été prises.

## D-001 à D-014 (2026-12-13) — questions du découpage initial

**D-001 — Titre des notes rapides (FR-028).** La première ligne affichée en mode rapide **est**
`Item.title` ; elle n'est **pas** répétée dans les blocs. Le corps (`blocks`) commence à la
deuxième ligne. Sur Android, la note s'affiche donc sans doublon (titre puis corps). La ligne de
titre est en texte simple (pas de mise en forme stockée), rendue en gras en mode rapide.

**D-002 — Niveaux de titre (FR-029).** Validé : un « titre » est un paragraphe en gras avec
`taillePt` 20 (T1), 16 (T2) ou 14 (T3) sur tout le paragraphe. Aucun nouveau champ.

**D-003 — Liens (FR-034).** Pas de syntaxe Markdown. Le bouton Lien insère l'adresse en clair
(`https://…`) ; avec un texte sélectionné, il produit `texte (https://…)`. Les adresses sont
détectées et cliquables des deux côtés, comme sur Android.

**D-004 — Sécurité de la synchro (FR-081).** Les adresses `/api/sync/*` du pont ne répondent
**par défaut qu'en `127.0.0.1`** (câble USB + `adb forward`). Un réglage Android « Autoriser la
synchronisation par le Wi-Fi ou le Bluetooth », **désactivé par défaut**, l'ouvre aux autres
liaisons, avec un avertissement. Jeton d'appairage obligatoire dans tous les cas. Un élément
protégé voyage toujours sous sa forme chiffrée.

**D-005 — Empreintes (FR-072/073).** Android calcule lui-même l'empreinte canonique de chaque
élément ; le manifeste de synchro ne transporte que identifiants + empreintes + dates. Les deux
implémentations partagent des vecteurs de test (même JSON canonique → même SHA-256).

**D-006 — Portée de la synchro.** **Toute la base**, pas un portefeuille isolé (le téléphone ne
connaît pas les portefeuilles). La maquette « Synchroniser « Personnel » avec » devient
« Synchroniser avec ».

**D-007 — Supprimer côté téléphone (FR-087/088).** Le connecteur **refuse** `supprimer` en cible
téléphone (erreur explicite « suppression non disponible sur le téléphone »). Une corbeille
Android fera l'objet d'une fiche P3 ultérieure.

**D-008 — Architecture.** Validé : `note36-ia` peut dépendre de `note36-sync` (client du pont).

**D-009 — Organisation de la vue complète (FR-052).** Portefeuille = dossier racine ; section =
dossier enfant d'un portefeuille ; page = note. Un dossier **dans une section** s'affiche comme
un **groupe de pages** repliable dans la colonne des pages (niveaux suivants imbriqués). Les
notes posées directement dans un portefeuille apparaissent dans une section automatique « Sans
section ». **Ordre** des sections et des pages = `Item.position` (partagé avec le tri manuel
d'Android) ; **couleur** des onglets = `Item.colorIndex` (partagée). `meta-pc.json` ne garde que
ce qu'Android ne sait pas représenter : la relation page → sous-page et l'état d'interface.

**D-010 — Expiration des notes temporaires (FR-044).** Définitive, comme sur Android (pas de
corbeille), pour rester cohérent avec la synchro.

**D-011 — Secrets de synchro (FR-079/082).** Phrase de synchronisation et jeton du pont
mémorisés dans le **Gestionnaire d'identification de Windows** (crate `keyring`), effaçables
depuis les paramètres. L'application peut lancer `adb forward tcp:8037 tcp:8037` **sur un clic**
de l'utilisateur si `adb.exe` est trouvé (PATH ou chemin réglé) ; jamais automatiquement.

**D-012 — Installeur, signature, licence (FR-092/094).** Livraison **portable** (archive zip) +
script PowerShell `installer.ps1` qui copie dans `%LOCALAPPDATA%\Programs\36Note` et crée les
deux raccourcis du menu Démarrer (« 36Note », « 36Note Rapide »). Pas d'outil d'installeur
externe. **Pas de signature de code** (avertissement SmartScreen documenté). **Sans licence**
(tous droits réservés), comme 36Note Android et 36Music.

**D-013 — Dépendances validées.** `fs4` (verrou de fichier), `notify` (surveillance), `zeroize`
(clés en mémoire), `image` (PNG, JPEG, WebP, GIF : décodage seulement), `rfd` (boîtes de
dialogue fichier), `arboard` (presse-papiers, HTML compris), `winresource` (icône, dépendance de
compilation), `keyring`. **Refusées** : `icu_collator` (trop lourde — tri à la française par
repli des accents maison, aligné sur Android), `unicode-normalization` sauf besoin démontré.
Toute autre dépendance : la justifier dans la fiche, Review tranche.

**D-014 — Barre de titre sans cadre (FR-019).** Accepté. Le déplacement passe par
`ViewportCommand::StartDrag` (glisser natif de Windows, qui garde l'aimantation et Win+flèches)
et le redimensionnement par les bords natifs. Vérifier l'aimantation à la main ; si elle ne
marche pas, ce n'est pas bloquant.

## D-015 — Corrections du cahier des charges (2026-12-13)
- `36note.json` est un `Note36Document` (enveloppe Android), pas une liste nue d'`Item` : FR-001
  et FR-007 font foi.
- Les bornes des `StyleSpan` sont des **indices UTF-16** (comme Kotlin) : conversion obligatoire
  avec les indices d'octets / de caractères de Rust, testée avec des émojis.
- Le contrôle vie privée de Maintien exclut ses propres fichiers de règles (voir
  `agents/maintien.md`).

## D-016 (2026-12-13) — dépendance `ron` et limites assumées de FR-018/019
- `ron` 0.10 **accepté** : c'est le format des fichiers d'interface d'eframe, déjà compilé par
  eframe dans la même version ; aucun coût supplémentaire.
- `--version` en release n'écrit que si la sortie est redirigée (`windows_subsystem`) : accepté,
  attacher une console exigerait de l'`unsafe`.
- Le menu système au clic droit sur la barre de titre n'existe pas (egui ne l'expose pas) :
  accepté ; Alt+Espace reste disponible.
- Échelles 150 % / 200 % et temps de démarrage en release : à vérifier par Package (M5), pas un
  motif de refus avant.

## D-017 (2026-12-13) — suites de la revue de FR-001 / FR-018
- **Une seule variable** pour le dossier de données dans les tests : `NOTE36_DONNEES` (celle du
  magasin). `NOTE36_DOSSIER` de l'application disparaît quand `chemins.rs` appellera
  l'emplacement du cœur (fiche FR-095).
- `cellSpans` / `images` en `BTreeMap` : **accepté**. L'égalité au texte près avec Android n'est
  pas un objectif ; les empreintes de synchro (FR-072) utilisent de toute façon un JSON canonique
  à clés triées.
- `serde_json` avec `float_roundtrip` : **adopté** (un flottant d'un champ inconnu ne doit pas
  bouger d'un ULP en passant par le PC).
- Bascule de mode : elle doit **prendre la géométrie mémorisée de l'autre mode** (le mode rapide
  est petit, la vue complète grande) ; fichier temporaire d'écriture à **nom unique** (fiche
  FR-095).
- Rappel à tous les Dépile : `cargo test --workspace` **complet** avant de rendre une fiche
  (règle 4), y compris quand on n'a touché qu'aux vecteurs.

## D-018 (2026-12-13) — verrou de fichier et langue des rapports
- Verrou entre processus : `std::fs::File::lock` (stable depuis Rust 1.89) **remplace `fs4`**
  prévu par D-013 : même appel système, aucune dépendance, aucun `unsafe`.
- Les rapports des agents au décisionnaire sont **en français**, comme tout le reste.

## D-019 (2026-12-14) — couleurs de la vue complète, mot de passe vide
- **Ratifié** : texte secondaire `#a7adbb` ; `#8b92a3` devient le « texte atténué ». Fond de la
  vue complète `#15171c` (cadre), fond des notes rapides `#1c1f26`.
- **Trois jetons ajoutés** au thème de la vue complète, pour suivre la maquette : `fondEdition`
  (zone d'édition, `#1c1f26`), `fondColonne` (colonne des pages, `#1a1d24`), `fondRuban` (ruban,
  `#191c22`) ; la colonne des portefeuilles reste `fondPanneau` (`#12141a`). Fiche FR-097.
- Barres de titre `#101217` et bordures `#2b303b` **identiques dans les deux interfaces**
  (cohérence) : les `#0f1115` / `#262a33` de la maquette complète ne sont pas repris.
- Un **mot de passe vide est refusé** pour poser une protection (FR-065/066 ; et le connecteur
  IA ne pose jamais de protection).

## D-020 (2026-12-14) — fusion : résultat provisoire
Tant qu'un point bloquant de fusion n'est pas tranché, le résultat contient **la version du PC à
titre provisoire** (FR-078) ; chaque point bloquant porte les deux versions (et l'ancêtre) pour
l'écran de conflits (FR-084). Rien n'est enregistré tant que l'utilisateur n'a pas validé
l'écran.

## D-021 (2026-12-14) — Nouveautés et écran des couleurs
- À la **première installation**, l'écran Nouveautés ne s'ouvre pas ; la version est seulement
  enregistrée comme vue (comme Android, `NouveautesDialog.kt`).
- **FR-090 (écran de réglage des couleurs) est avancé** : il ne dépend plus de FR-045. Il
  s'ouvre dans sa propre fenêtre (bouton Paramètres de la barre d'outils rapide et, plus tard,
  menu Affichage de la vue complète) ; FR-045 l'intégrera aux Paramètres.

## D-022 (2026-12-14) — côté Android : entrées Nouveautés et mesures sur appareil
Les fiches Android de la synchro (FR-073, FR-075, FR-081, FR-086, FR-087, FR-004) sont
développées **sans livraison intermédiaire** : leurs entrées `Changelog.kt`, le changement de
version et les mesures sur le vrai téléphone sont faits **ensemble, à la livraison Android
« synchronisation avec 36Note Windows »** (une seule version, après la revue de FR-081). Ces
critères restent ouverts dans les fiches, marqués « reporté à la livraison (D-022) », et ne sont
pas un motif de refus.

## D-023 (2026-12-14) — écriture canonique des flottants (empreintes, FR-072/073)
Un `f32` (et un flottant non entier de champ inconnu, pris comme `f64`) s'écrit ainsi, de façon
**unique** des deux côtés :
1. pour n = 1, 2, … (jusqu'à 9 pour un `f32`, 17 pour un `f64`) : arrondir la **valeur binaire
   exacte** à n chiffres significatifs, **arrondi au plus proche, égalité au pair** (HALF_EVEN) ;
2. retenir le premier n dont le résultat se relit en le **même** flottant ;
3. écrire ce décimal sans exposant, sans zéros inutiles (`1.0` → `1`, `-0` → `0`).
Rust : formatage `{:.(n-1)e}` (arrondi exact) puis relecture. Android : `BigDecimal(x.toDouble())`
(valeur exacte) `.round(MathContext(n, HALF_EVEN))` puis relecture ; **jamais
`Float.toString()`**. Vecteurs obligatoires avec des flottants « quelconques » dont l'écriture
la plus courte n'est pas unique.

## D-024 (2026-12-17) — corbeille : suites de FR-013
- **Restauration stricte acceptée** : le parent d'origine est refusé si sa protection
  (`lockOwnerId` hérité) a changé ; l'élément revient alors à la racine. Jamais de note en clair
  rangée dans un coffre, ni l'inverse.
- **Purge au lancement** : l'application appelle `purger_corbeille_selon_config` à chaque
  démarrage (les deux modes), avant le premier affichage, puis une fois par jour si elle reste
  ouverte. À la charge de l'agent application (rattaché à FR-046).
- **`meta-pc.json`** : nettoyé par l'application au chargement et après chaque suppression
  (`MetaPc::nettoyer` avec les ids vivants) ; un id restauré retrouve des métadonnées par
  défaut. Rattaché à FR-052.
- `tableaux::replier` en `pub(crate)` : accepté (repli partagé par la recherche).

## D-025 (2026-12-17) — images : unité d'affichage et branchements (FR-037)
- **1 pixel d'image = 1 point logique egui** (comme 1 px CSS dans la vue navigateur
  d'Android, où `largeurPc` est définie) : à 150 % une image « taille d'origine » occupe
  donc 1,5 × ses pixels à l'écran, comme dans un navigateur ; bornée par la place disponible.
- Le cadre supplémentaire « Image non affichable (contenu illisible) » est accepté.
- Branchements : le mode rapide (FR-033/FR-038, agent mise en forme) et la vue complète
  (FR-057) appellent `Images::afficher` ; les onglets (FR-030) appellent `liberer` à la
  fermeture. Le critère « ligne atomique » de FR-037 est transféré à FR-038.

## D-026 (2026-12-17) — écarts de FR-081 (Android `/api/sync/*`) validés
- Le premier critère s'applique selon D-004 : par défaut seul 127.0.0.1 (câble + `adb forward`)
  est servi, 403 avant le contrôle du jeton ; le réglage Wi-Fi/Bluetooth lève cette limite.
- Une image est remplacée dès que son contenu chiffré reçu diffère (pas seulement si `version`
  augmente) : c'est l'empreinte qui fait foi, comme pour les éléments.
- Le PC nomme **tout** le contenu d'un dossier qu'il supprime (409 sinon) : jamais de
  suppression implicite de descendants côté téléphone.
- Détection du câble par `isLoopbackAddress` : à confirmer sur le téléphone à la livraison
  (D-022).
- Égalités parfaites : D-023 fait foi même quand `Display` de Rust diffère (ex. 0.345703125 →
  `0.34570312`).

## D-027 (2026-12-17) — polices du mode rapide (FR-033)
Aucune police téléchargée ni embarquée en plus : au démarrage, l'application **charge depuis
`%WINDIR%\Fonts`** Consolas (`consola`, `consolab`, `consolai`, `consolaz` : normal, gras,
italique, gras italique), présente sur tout Windows, sans la redistribuer. Si un fichier manque,
repli sur Hack (police d'egui) avec gras/italique synthétiques actuels. Taille 14, rangée 22
inchangées (le test des 22 ± 0,5 px doit passer avec les deux polices).

## D-028 (2026-12-17) — une seule règle de cohérence des coffres (import, synchro, IA)
Trou trouvé deux fois (FR-081 synchro Android, FR-017 import PC ; `mergeDocument` d'Android
l'a aussi, donc la 1.25 publiée) : une note en clair pouvait entrer dans un coffre.
**Invariant**, vérifié sur l'**état final**, dans la transaction, par tout chemin qui écrit des
éléments venus de l'extérieur (import `.36note`, synchro téléphone et mode fichier, outils MCP) :
1. le porteur d'un élément = le plus proche ancêtre (ou lui-même) qui a un `lock` ;
2. s'il y a un porteur : `lockOwnerId` = ce porteur, contenu **chiffré** (`encrypted`
   présent, blocs/cellules en clair vides) ;
3. s'il n'y en a pas : `lockOwnerId` absent ;
4. un `lock` retiré ou changé n'est admis que si tous les éléments qui le désignent sont
   réécrits de façon cohérente dans la même opération.
**En cas d'écart** : coffre ouvert → les éléments en clair sont chiffrés avec sa clé ;
coffre fermé → **refus de toute l'opération** (Rust : erreur typée `CoffreIncoherent` /
`CoffreFerme` ; pont : 409), rien n'est écrit. Rust : une seule fonction dans `note36-core`
(module `coffres`), appelée par `echange`, la synchro et `note36-ia`. Android : une seule
fonction dans `data/`, appelée par `SyncApi.appliquer` et par l'import (`mergeDocument`),
livrée avec la version Android de synchronisation (D-022, fiche FR-104).
Les images d'un import sont posées **dans** la transaction, ou effacées si elle est abandonnée.

## D-029 (2026-12-18) — panique en release, raccourci, titre des notes rapides
- **`[profile.release] panic = "unwind"`** (au lieu de `abort`) : une panique d'un décodeur
  d'image ou d'une bibliothèque ne doit jamais fermer l'application avec du texte non
  enregistré ; `catch_unwind` de FR-100 doit fonctionner dans la version publiée. Le léger
  surcoût de taille est accepté.
- **Raccourcis** : « Supprimer la ligne » = **Ctrl+Maj+L** (convention Notepad++) ;
  Ctrl+Maj+K reste à l'écran Couleurs (FR-090). Jamais de raccourci Ctrl+Alt+… (= AltGr sur
  clavier français).
- **Titre des notes rapides : D-001 s'applique** (la question de FR-028 était déjà tranchée) :
  la première ligne affichée en mode rapide **est** `Item.title`, elle n'est **pas** répétée
  dans `blocks` ; le corps commence à la deuxième ligne. FR-028 doit être corrigée en ce sens
  (`ecrire_note_rapide` sépare titre et corps ; `titre_depuis_blocs` ne sert qu'aux notes
  anciennes ou venues d'ailleurs, sans retirer de ligne).

## D-030 (2026-12-18) — FR-035 partagée, « Verrouiller tout », écriture hors du fil d'interface
- « Verrouiller tout » : **sans raccourci** (Ctrl+Maj+L = Supprimer la ligne, D-029).
- FR-035 est découpée : menu **Fichier** + table centrale des raccourcis + Ctrl+S/Ctrl+W/Ctrl+Q
  (via `tout_enregistrer`) → agent application ; actions d'**édition** (couper/copier/coller
  par `ViewportCommand::Request*`, dupliquer/déplacer/supprimer la ligne) et **zoom** → agent
  mise en forme, dans `redaction/` et `lignes.rs`.
- Le titre (première ligne) est rendu **en gras** en mode rapide (D-001) : agent mise en forme.
- L'enregistrement ne doit jamais figer la fenêtre : écriture sur un fil dédié (fiche FR-105).

## D-031 (2026-12-18) — restauration depuis la corbeille et cohérence des coffres
La restauration (`restaurer`, et `annuler` d'une suppression) passe aussi par
`coffres::faire_respecter`, avec cette règle de placement, plus fine que D-024 :
1. éléments sans protection, ou dont la racine restaurée porte elle-même son `lock` : placement
   D-024 inchangé (parent d'origine sinon racine) ;
2. éléments chiffrés pour un porteur P qui n'est pas leur racine : si P existe encore avec le
   **même `LockInfo`**, ils reviennent sous leur parent d'origine s'il est toujours sous P,
   sinon **directement dans P** ;
3. si P n'existe plus (ou a changé de `LockInfo`) : **refus explicite**, l'entrée reste dans la
   corbeille, message « Restaurez d'abord le dossier protégé d'origine » (s'il est lui-même dans
   la corbeille) — jamais de note chiffrée orpheline, jamais de perte.
Écart assumé avec Android (qui restaure à la racine sans contrôle) ; FR-104 alignera Android.

## D-032 (2026-12-18) — garde-fous de l'application d'un plan de synchronisation (FR-080/083)
- **Liste complète obligatoire** : un manifeste distant (pont ou mode fichier) porte le nombre
  d'éléments et une empreinte de la liste ; s'il est incomplet, illisible ou tronqué, la
  synchro s'arrête **sans rien supprimer**.
- **Seuil de suppressions** : si un plan supprime plus de **10 éléments ou plus de 20 %** de la
  base d'un côté, l'application demande confirmation en montrant la liste ; sans réponse
  (synchro automatique), rien n'est supprimé et le reste du plan s'applique.
- **Forme stockée seulement** : `enregistrer_accord` et les copies reçoivent la forme stockée ;
  une assertion refuse les blocs en clair d'un élément protégé.
- **Contenu chiffré entrant vérifié** (coffres, Rust et Android) : quand le coffre est ouvert,
  un élément arrivé déjà chiffré pour son porteur doit se déchiffrer avec la clé de ce porteur,
  sinon refus (évite un contenu devenu illisible). Coffre fermé : admis tel quel (vérification
  impossible), comme aujourd'hui.

## D-033 (2026-12-19) — fin de session Windows (FR-105, critère 4)
Option (a) retenue : **risque accepté et documenté**, pas de module `unsafe`. winit ne relaie
pas `WM_QUERYENDSESSION` ; mais le texte est écrit 400 ms après la dernière frappe, par
écriture atomique : à l'arrêt de Windows, on peut perdre au plus les toutes dernières frappes
(< 0,5 s) ou un conflit en attente de choix, jamais un fichier abîmé. À documenter dans le
README (section « Limites connues ») et à réévaluer si winit relaie un jour l'arrêt de session.

## D-034 (2026-12-19) — texte envoyé par une IA : pris à la lettre par défaut
Depuis FR-067, `creer_note` / `ajouter_a_la_note` passent le texte de l'IA par l'import
Markdown, qui retire `**`, `__`, les `#` et l'indentation (`__init__` devient `init`) : c'est une
**altération des données**. Règle : par défaut le texte est pris **à la lettre** (découpage en
paragraphes et listes « - » / « 1. » seulement, comme FR-022) ; un paramètre explicite
`format: "markdown"` active l'import Markdown (titres, gras, tableaux). `docs/CONNECTEURS-IA.md`
documente les deux modes. Même règle pour FR-050 (notes rapides).

## D-035 (2026-12-19) — seuil de suppressions de D-032 précisé
Confirmation demandée si un plan supprime **plus de 10 éléments**, ou **plus de 20 % d'une
base avec au moins 3 suppressions** (une seule suppression sur une base de 4 éléments ne
demande donc rien). `resoudre_conflit` peut laisser l'étape de conclusion à la synchro
suivante (avis de suppression envoyés alors) : accepté. Suppressions venues de l'autre côté :
une transaction par suppression acceptée tant qu'elles passent par la corbeille.

## D-036 (2026-12-19) — FR-085 scindée ; sélecteur de dossier ; portée
- FR-085 est revue pour l'**écran des sources** seulement ; ses critères 2 à 5 (colonne des
  portefeuilles, barre du mode rapide, barre d'état, synchro au lancement puis toutes les
  5 minutes) passent à **FR-109**.
- Sélecteur de dossier : **`rfd`** (déjà accepté par D-013), boîte de dialogue native
  Windows ; le champ texte reste en repli.
- Portée : **toute la base** (D-006). Pas de portée par portefeuille pour cette version.
- `docs/ARCHITECTURE.md` : la copie de travail partagée n'est **pas** une référence ; toute
  modification se fait par index privé sur `git show HEAD:docs/ARCHITECTURE.md` (règle 10).

## D-037 (2026-12-19) — corrections de la synchro téléphone (revue de FR-083/084/107)
- **Envoi borné** : le client découpe ses envois au pont sous **les deux** plafonds (≤ 500
  entrées par liste et corps ≤ 24 Mio, marge sur les 32 Mio du pont), images comprises ; une
  image seule trop grosse est signalée sans bloquer le reste ; suppressions découpées par
  sous-arbres entiers.
- **Appareil reconnu** : l'identifiant d'appareil du téléphone est inscrit dans le registre de
  la source ; s'il change (réinstallation, autre téléphone), le registre est **ignoré** pour
  cette synchro (première synchro : aucune absence ne vaut suppression, D-032), et l'écran
  le signale.
- **Pas d'écrasement silencieux** : juste avant d'appliquer, chaque élément local du plan est
  comparé à son empreinte au moment de l'analyse ; s'il a changé, il ressort en conflit
  (rien n'est écrit pour lui).
- **Images dans la transaction** (synchro et `resoudre_conflit`), comme l'import FR-017 ; deux
  images illisibles : on garde la locale, des deux côtés (Android aligné).
- L'écran de synchro oublie son contexte et ses clés à la fermeture.

## D-038 (2026-12-19) — choix de FR-065 / FR-071 ; suppression côté téléphone
- FR-065 validé : changer le mot de passe efface `biometric` (l'empreinte doit être réactivée
  sur le téléphone) ; `updatedAt` avancé sur la seule racine déplacée ; retirer un porteur
  situé dans un autre coffre rechiffre son contenu pour le coffre parent (D-028).
- FR-071 validé : même avec `--autoriser-mot-de-passe`, organisation, notes rapides et
  ressources `note://` restent fermées aux éléments protégés (moindre privilège) ; la chaîne
  du mot de passe reçue en JSON n'est pas effaçable sans unsafe : risque documenté, seule la
  clé dérivée est remise à zéro.
- Téléphone : pas de corbeille Android dans cette version. `/api/supprimer` reste définitif et
  la doc le dit en tête ; le connecteur MCP vers le téléphone (FR-088) **n'expose pas** la
  suppression. L'entrée Changelog 1.26 « à paraître » sera datée à la livraison unique (D-022).

## D-039 (2026-12-19) — types énumérés figés pour cette version
Les valeurs énumérées partagées (type de bloc, alignement, etc.) sont **figées** à celles
d'Android 1.26 : le PC n'en écrit jamais d'autre (test qui le garantit côté Rust). Ajouter un
type plus tard demandera d'abord une version Android qui conserve un bloc de type inconnu
comme bloc opaque (affiché « contenu non pris en charge », réécrit tel quel).

## D-040 (2026-12-19) — champs inconnus : portions et blocs coupés
- Portion (`StyleSpan`) : ses champs inconnus font partie de son style — une portion qui ne porte
  qu'un champ inconnu n'est pas vide ; deux portions ne fusionnent que si leurs champs inconnus
  sont égaux ; une mise en forme appliquée garde ceux de la portion d'origine ; « Effacer la mise
  en forme » les **conserve** (on n'efface que ce que l'utilisateur voit). Mêmes règles en Rust,
  Kotlin et `app.js`.
- Bloc coupé en deux (Entrée, insertion de tableau…) : la première moitié garde les champs
  inconnus du bloc, la seconde n'en a pas (règle `couper` du PC, alignée sur Android), documenté.
- FR-057 : le critère « capture comparée au téléphone » est reporté au branchement de FR-055.

## D-041 (2026-12-19) — écarts de FR-054 ; journal IA dans la même transaction
- Ordre des sections et pages glissées : écrit dans `Item.position` (synchronisé avec Android),
  pas dans `meta-pc.json` : accepté. Les « groupes de sections » du cahier deviennent des
  groupes de pages dans la colonne des pages (D-009 n'a pas de groupe de sections) : accepté.
- Connecteur IA : une écriture et sa ligne de journal se font dans **la même transaction** ; un
  magasin occupé rend une erreur « occupé, réessayez » distincte de -32603 (FR-113).

## D-042 (2026-12-19) — vue complète : fil d'écriture et coffres partagés
- La vue complète n'écrit **jamais** sur le fil d'interface : elle reçoit son propre fil
  d'écriture en réutilisant `onglets::ecrivain` (mêmes garanties : file, réessai, catch_unwind
  FR-106, fermeture sans perte FR-105). `VueComplete::appliquer` envoie des demandes.
- La partie coffres de `SessionRapide` (trousseau, `demander_coffre`, fenêtres de protection,
  reverrouillage) est extraite dans un module commun `note36-app::coffres_ui` avec **un seul
  trousseau par processus**, partagé par les deux modes ; `SessionRapide` l'utilise.
- FR-056 suit sa fiche (tri, épinglage, couleurs, temporaires, titre, recherche globale) plus
  les ajouts de la revue 7 ; le glisser-déposer des sections est déjà dans FR-054.

## D-043 (2026-12-19) — points ouverts de FR-115 et FR-113 ; collage Android
- FR-115 accepté tel quel : fusion de deux blocs → le bloc fusionné garde les champs inconnus du
  premier (symétrique de `couper`) ; Entrée sur un élément de liste vide → même règle ; texte
  tapé ou collé juste après une portion hérite de son style, champs inconnus compris (D-040 :
  ils font partie du style).
- FR-113 durci (FR-116) : `en_cours` remis à zéro au début de chaque transaction ; annuler une
  ligne du journal IA refuse si l'état actuel de l'élément n'est pas l'« après » enregistré
  (évite une restauration en double après une ligne fantôme) ; `Operations::annuler` en une
  transaction ; message exact pour `note_rapide_creer` quand seul le dossier a été créé.
- Android `WebApi.coller` : largeur = la plus longue ligne (même perte de cellules que le défaut
  corrigé côté PC) → FR-114, livraison unique D-022.

## D-044 (2026-12-19) — clipboard-win ; vérification image PC → téléphone
- `clipboard-win` 5.5 devient une dépendance directe de note36-app (Windows seulement, déjà dans
  le verrou par arboard) pour poser une enveloppe CF_HTML calculée et testée par nous : accepté.
- L'essai « image insérée sur le PC affichée sur le téléphone » (FR-063) se fait pendant la
  livraison Android 1.26 : ajouté à `docs/LIVRAISON-ANDROID-1.26.md`.

## D-045 (2026-12-19) — licence et publication
- Pas de fichier de licence, comme les dépôts publics 36Note Android et 36Music : absence
  assumée, dite dans le README (« tous droits réservés, code consultable »).
- La publication (création du dépôt public, push, release) reste une décision du décisionnaire,
  prise avec l'utilisateur ; aucun agent ne pousse.

## D-046 (2026-12-19) — titre de page ; page supprimée ailleurs pendant l'édition
- Le titre modifiable en tête de page (28 px) est fait dans `redaction::vue_page` par l'agent de
  la vue complète (l'agent rédaction a fini) : l'en-tête rend le nouveau titre, la vue l'envoie
  par `OperationVue::Renommer` via le fil d'écriture (FR-118).
- Page supprimée ailleurs pendant qu'on l'édite, avec du texte non écrit : jamais de perte
  silencieuse — bandeau « Cette page a été supprimée ailleurs » avec « Recréer la page » (nouvelle
  page dans la même section, contenu de l'éditeur) ou « Abandonner mes modifications » ; la
  fermeture de l'application le demande aussi. Note temporaire échue : règle de FR-044 (D-010),
  inchangée.

## D-047 (2026-12-19) — historique et publication
- L'historique local complet (≈ 480 commits, avec des chemins du poste dans d'anciennes versions)
  reste **privé** et n'est jamais poussé. La publication se fera depuis un **commit orphelin**
  contenant l'arbre nettoyé de la version publiée (même pratique que 36Note Android, dont
  l'ancien historique est gardé à part), puis les versions suivantes au-dessus.
- Avant ce commit : retirer les liens privés vers la maquette interne (cahier, FR-025, FR-030) et
  repasser le contrôle vie privée de `agents/maintien.md` point 6 sur l'arbre entier.

## D-048 (2026-12-19) — verrouillage avec texte non écrit
Une note ou page protégée qui se reverrouille alors que du texte n'a pas pu être écrit n'est
**plus affichée** : le formulaire de déverrouillage la recouvre (deux modes). Le texte reste en
mémoire et s'écrit (chiffré) dès le déverrouillage ; à la fermeture de l'application, la demande
habituelle « non enregistré » s'applique. Une page quittée au reverrouillage est effacée de la
mémoire comme en mode rapide (`effacer_texte`).

## D-049 (2026-12-19) — Alt+E pour le menu Aide de la vue complète
Alt+F Fichier, Alt+M Modifier, Alt+A Affichage, **Alt+E Aide** (A est pris) ; AltGr n'ouvre
aucun menu. Accepté.

## D-050 (2026-12-19) — AltGr simulé par Ctrl gauche + Alt gauche
La vraie touche AltGr écrit déjà « € @ # { » (FR-121, tests). Le cas Ctrl gauche + Alt gauche
envoyé par l'essai automatique est jeté par egui-winit avant l'application : **pas de
correctif** (ni modification d'egui-winit, ni table de caractères par clavier). À confirmer
au vrai clavier par l'utilisateur ; si la vraie touche échoue, nouvelle fiche.

## D-051 (2026-12-19) — dossier des notes au choix de l'utilisateur (FR-124)
Demande de l'utilisateur : pouvoir choisir le dossier des notes.
- **Un seul point de vérité, dans le cœur** : `Emplacement::par_defaut()` lit, dans l'ordre,
  `NOTE36_DONNEES` (essais), puis le fichier repère `%APPDATA%\36Note\emplacement.json`
  (`{"dossier": "<chemin absolu>"}`), puis `%APPDATA%\36Note`. L'application, le connecteur IA
  (sans `--donnees`) et la synchronisation suivent donc le même dossier sans rien de plus.
  `--donnees` du connecteur garde la priorité qu'il a.
- **Changer de dossier** : Fichier > « Dossier des notes… » (deux vues). Fenêtre : dossier
  actuel ; « Choisir un autre dossier… » (sélecteur `rfd`) ; si le dossier choisi contient
  déjà des notes 36Note → « Utiliser ces notes » ; sinon → « Y déplacer mes notes » (copie de
  tout le dossier de données, vérification octet par octet, écriture du repère, **l'ancien
  dossier n'est jamais effacé** : il est renommé `…\36Note.ancien-<date>` seulement après
  réussite, et l'utilisateur le supprime lui-même). « Revenir au dossier par défaut » retire
  le repère (même règle de copie). Le changement prend effet par **redémarrage automatique** de
  l'application (un seul processus ; refusé tant qu'un autre 36Note ou le connecteur tient le
  verrou `36note.lock`).
- Refus : dossier non accessible en écriture, dossier à l'intérieur de l'ancien (ou l'inverse),
  dossier système. Avertissement (pas un refus) si le dossier est dans OneDrive/Dropbox/Google
  Drive : « un même dossier ouvert par deux PC à la fois n'est pas pris en charge ; pour
  partager entre PC, utilisez la synchronisation par dossier partagé ».
- La désinstallation ne touche jamais ni l'un ni l'autre dossier ; `LISEZ-MOI.txt`, README et
  la page « Où sont mes notes ? » le disent.

## D-052 (2026-12-19) — ruban de la vue complète distinct aussi (remplace la couleur de D-019)
Même règle que FR-125 pour la vue complète : barre de titre, ruban et zone d'édition séparés
d'au moins 5 de clarté CIE L* dans les quatre préréglages (`theme::ECART_BANDES_MIN`). La
couleur `#191c22` du ruban fixée par D-019 est remplacée ; couleurs personnalisées intactes.
Tout glyphe affiché doit exister dans les polices d'egui (sinon dessin peint) : test global.

## D-053 (2026-12-19) — `36note.presence` (complément de D-051)
Accepté : fichier `36note.presence` verrouillé en lecture partagée tant qu'un processus
(application, connecteur) utilise le dossier ; changer de dossier exige de l'avoir seul.
`36note.lock` reste le verrou d'écriture. Bilan du déplacement passé au redémarrage par
`NOTE36_BILAN_DOSSIER` : accepté (variable interne, jamais documentée comme réglage).

## D-054 (2026-12-19) — taille des images : le PC a la sienne (FR-126)
On garde le choix d'Android 1.22 : la taille sur PC (`largeurPc`, pixels CSS, 0 = automatique,
48–4000) est **indépendante** de celle du téléphone (`largeurTelephone`) ; `scale` (ancien) et
`largeurTelephone` sont conservés octet pour octet. Une image redimensionnée sur le PC ne change
donc pas de taille sur le téléphone (écrans trop différents) ; le critère « même taille relative »
de FR-126 est abandonné. Double-clic sur une poignée = bascule automatique ↔ taille d'origine,
comme le navigateur d'Android : accepté.

## D-055 (2026-12-19) — un seul dépôt public pour Android et Windows (remplace la forme de D-047)
Demande de l'utilisateur : un seul dépôt, avec le détail des deux applications.
- Dépôt public existant `36Note` (Android à la racine, inchangé : Gradle, `docs/` des Pages,
  historique public). 36Note pour Windows y entre dans le dossier **`windows/`**, par **un seul
  commit** contenant l'arbre nettoyé (l'historique local Windows reste privé, comme D-047).
- README racine : présentation des deux applications, synchronisation entre elles, liens vers
  `windows/README.md` ; page GitHub Pages complétée d'une section Windows.
- Versions : tags `v1.26` (APK Android) et `windows-v0.1.0` (archive Windows), chacun sa page de
  version.
- Licence : aucune (D-045, comme Android) ; décision de l'utilisateur, ajoutable plus tard.
- Avant le commit : liens privés retirés, `target/` exclu, contrôle vie privée sur l'arbre
  entier (motif de `agents/maintien.md` point 6 : chemins du poste, nom et adresse du compte ;
  résultat vide).

## D-056 (2026-12-19) — un installeur `.exe` et une version portable `.exe` (remplace la forme de D-012)
Demande de l'utilisateur : « simplement un .exe et une version portable ».
- **`36Note-Setup-<version>.exe`** : installeur d'un seul fichier, écrit en Rust (nouvelle crate
  `note36-installeur`, `unsafe` toujours interdit), qui embarque `36note.exe` et `36note-mcp.exe`.
  Il fait ce que fait `installer.ps1` aujourd'hui, sans PowerShell : copie dans
  `%LOCALAPPDATA%\Programs\36Note` sans droits d'administrateur, raccourcis « 36Note » et
  « 36Note Rapide » (menu Démarrer, bureau en option cochée), entrée dans « Applications
  installées » (HKCU), désinstallation par le même exe copié en `desinstaller.exe`. Mise à jour
  par-dessus : refuse tant que 36Note ou le connecteur tourne (message clair). Jamais touche aux
  notes, ni à l'installation, ni à la désinstallation. Petite fenêtre egui, mêmes thème et
  icône.
- **`36Note-Portable-<version>.exe`** : un seul fichier, construit avec la fonction de
  compilation `portable` de `note36-app` (pas de détection par le nom du fichier). Les notes,
  réglages, journaux et état des fenêtres vivent dans `36Note-donnees\` **à côté de l'exe** ;
  rien n'est écrit ailleurs (ni `%APPDATA%`, ni registre, ni raccourci), hors dossier temporaire.
  `NOTE36_DONNEES` garde la priorité (essais). « Dossier des notes… » y est remplacé par une
  explication. Le connecteur IA n'est pas dans la version portable (documenté).
- Les pages de version portent ces deux `.exe` et leurs empreintes ; l'archive zip et les
  scripts PowerShell ne sont plus publiés (les scripts restent dans le dépôt tant que
  l'installeur `.exe` n'a pas repris tous leurs essais, puis sont retirés).
- Toujours pas de signature de code : SmartScreen documenté.

## D-057 (2026-12-20) — version portable : secrets en mémoire seulement
En portable, le jeton d'appairage du pont et la phrase du dossier partagé restent **en mémoire**
pour la session : à retaper (code à 6 chiffres, phrase) après chaque lancement. Une clé USB passe
d'un PC à l'autre ; un secret dans un fichier à côté de l'exe serait lisible partout (D-011), et
le Gestionnaire d'identification écrirait sur le PC hôte (D-056). Documenté dans le README et
affiché dans la fenêtre « Sources » de la version portable. Les derniers dossiers des sélecteurs
de fichiers natifs (registre, géré par Windows) sont une limite connue, documentée.

## D-058 (2026-12-20) — rendu : glow gardé ; NVIDIA App expliquée dans le README (FR-132)
Mesure (`installation/essais/mesure-nvidia.ps1`, 30 s par essai, `NOTE36_DONNEES` temporaire ;
RTX 3080, pilote 621.14, NVIDIA App avec sa superposition déjà lancée à l'ouverture de session) :
le module de capture `nvspcap64.dll` est chargé **dans tous les cas** — 36note (glow, OpenGL) et,
avec une fenêtre egui minimale (`installation/essais/sonde-rendu/`), glow, wgpu DX12, wgpu DX12
« low power » (une seule carte : même adaptateur), wgpu Vulkan, wgpu GL, et même wgpu DX12 sur
l'adaptateur logiciel WARP (l'énumération des cartes charge déjà le pilote NVIDIA). wgpu n'a plus
de back-end DX11. Aucun processus NVIDIA nouveau en 30 s (ceux de la superposition tournaient
déjà ; les arrêter pour observer leur démarrage est exclu). Première image (debug) : 36note glow
366 ms ; sonde glow 246, DX12 640, DX12 low 410, Vulkan 952, GL 276, WARP 350 ms. Modules du
pilote chargés : 3 en glow (`nvoglv64`, `nvgpucomp64`, `nvspcap64`), 6 en DX12 et WARP, 10 en
Vulkan.
- **glow est gardé** : aucun rendu n'évite l'injection ; wgpu démarre plus lentement, charge plus
  de modules du pilote et alourdirait l'exe (wgpu, naga). Pas de préférence « basse
  consommation » (sans effet avec une seule carte). Aucun changement de rendu, donc rien à
  mesurer avant/après (netteté, frappe, poids) ; portable et installeur inchangés.
- README : section « 36Note et NVIDIA App » (36Note ne lance rien de NVIDIA ; désactiver la
  superposition dans les paramètres de NVIDIA App). À refaire avec le script après un changement
  de pilote ou d'eframe.

## D-059 (2026-12-20) — thèmes calculés : ambiances, teinte, seuils (FR-134)
- **Modèle** (sur celui de 36Music, sans son code) : une *ambiance* ne porte aucune couleur
  (famille de fonds, saturations, lumière de l'accent, écart du second accent) ; combinée à une
  **teinte** (0 à 359°), elle calcule les 25 jetons en visant une **clarté CIE L\*** (luminance
  relative WCAG) par dichotomie bornée (40 pas) sur la clarté TSL. Une teinte non finie vaut 0°.
  Les quatre thèmes d'origine restent écrits à la main, inchangés à l'octet ; 23 thèmes calculés
  en 7 catégories. Noms français, sans marque ni œuvre (« Cyberpunk », « Rétro 80 » : genres).
- **Teinte** : `themes.<vue>.teinte` dans `config.json` (champ libre, entier 0–359 ; autre
  valeur ignorée et réécrite telle quelle), oubliée au changement de thème. Essayée en direct
  (écran et fenêtre principale, y compris après une relecture de `config.json`), écrite
  **seulement** à « Valider la teinte » ; Annuler, la fermeture, le changement de vue ou un
  changement du thème fait ailleurs l'abandonnent. `config.json` ne voyage pas (synchro =
  `Item` seulement) ; une version qui ignore le thème (0.1.1) affiche Sombre avec un
  avertissement et réécrit nom et teinte tels quels.
- **Seuils** (tests) : texte 4,5:1 sur chaque surface ; pour les thèmes calculés, texte
  secondaire et liens aussi à 4,5:1 sur toutes les surfaces (sélection et survol compris), sur
  les 360 teintes × 2 vues ; texte atténué, icônes, accent et couleurs d'état 3:1 ; bandes
  D-052. Rendu hors écran : 4,5:1 pour le texte et le texte secondaire (liens des thèmes
  calculés compris), 3:1 pour le reste — les liens des thèmes d'origine restent à 3:1
  (« Amélioré » des Nouveautés sur son fond : 4,3:1 en Clair et Sépia, couleurs figées).
- **Hors seuil, assumé** : bordures décoratives (~1,2:1, comme les thèmes d'origine) ; les 29
  couleurs de notes et de dossiers d'Android sont choisies par l'utilisateur et ne dépendent pas
  du thème (sur les panneaux, au plus 9 des 28 couleurs sous 1,5:1 dans un thème calculé,
  contre 11 en Sépia).
- **Coût** : les vignettes de la grille sont calculées une fois par vue (cache), pas à chaque
  image (~2 ms en version optimisée pour 23 thèmes).

## D-060 (2026-12-21) — tous les caractères : polices de secours du système, à la demande (FR-135)
Demande de l'utilisateur : « ジャン » s'affichait en carrés. Les polices embarquées d'egui
(Ubuntu-Light, Hack, Noto Emoji) couvrent le latin, le grec, le cyrillique et beaucoup
d'émojis, pas le japonais, le chinois, le coréen ni la plupart des autres écritures.
- **Source** : polices de Windows lues **à l'exécution**, en lecture seule, dans
  `%WINDIR%\Fonts` (variable `WINDIR`, à défaut `SystemRoot` : même règle que Consolas, D-027 ;
  aucune lettre de lecteur, aucun appel système maison). Rien n'est copié ni embarqué (licences),
  rien n'est écrit : la version portable fait de même (D-056).
- **À la demande** (module `polices_secours`) : à la fin de chaque passe d'egui, les textes
  réellement peints de toutes les couches sont parcourus (une fois par texte inchangé) ; un
  caractère qu'aucune police embarquée n'a (règle d'egui lui-même : polices d'origine
  consultées par `Fonts::has_glyph`) fait chercher une police. La passe est **rejouée** aussitôt
  (`request_discard`) avec la police ajoutée : aucune image avec des carrés, aucune perte de
  saisie ni de composition IME. Une police retenue reste chargée jusqu'à la fermeture.
- **Ordre** (= ordre dans les familles d'egui, toujours **après** les polices embarquées et
  Consolas, ajoutées aux familles proportionnelle, chasse fixe et styles de Consolas) : Segoe UI
  (hébreu, arabe, arménien, géorgien…) ; japonais Yu Gothic UI, Meiryo UI, MS UI Gothic ; chinois
  simplifié Microsoft YaHei UI, SimSun ; chinois traditionnel Microsoft JhengHei UI, PMingLiU ;
  coréen Malgun Gothic, Gulim ; Nirmala UI (écritures indiennes) ; Leelawadee UI (thaï, lao,
  khmer) ; Ebrima, Myanmar Text, Gadugi, Microsoft Himalaya, Mongolian Baiti, Microsoft Yi Baiti,
  Segoe UI Historic ; Segoe UI Symbol ; Segoe UI Emoji (contours monochromes) ; SimSun-ExtB
  (sinogrammes rares). Les **sinogrammes** communs prennent la forme **japonaise** (demande de
  l'utilisateur : du japonais), puis chinoise simplifiée, traditionnelle, coréenne ; un caractère
  propre au chinois simplifié (« 记 », « 简 ») vient de YaHei, un peu plus gras que Yu Gothic :
  assumé. Variantes « UI » : hauteurs de ligne resserrées, glyphes à la taille d'Ubuntu-Light.
- **Recherche par écriture** : seuls les candidats de l'écriture du caractère sont lus (kana →
  polices japonaises ; hangeul → coréennes ; sinogrammes → les quatre langues ; symboles →
  Segoe UI Symbol d'abord, etc.) ; écriture non répertoriée : tous dans l'ordre. Usage privé,
  non-caractères, étiquettes : jamais cherchés (carré). Un fichier lu pour rien est relâché, sa
  couverture seule est gardée (pas de seconde lecture).
- **Panne** : fichier absent, illisible ou abîmé → candidat suivant, puis carré ; message borné
  (10) sur la sortie d'erreur, jamais de plantage ; un fichier que ttf-parser refuse n'est jamais
  confié à egui (ab_glyph panique sur une police illisible). Une face d'un `.ttc` est choisie par
  son nom de famille (table `name`).
- **Dossier détourné** (`WINDIR` modifié, lecteur réseau, fichiers piégés ; revue) : seuls les
  noms de fichier attendus sont ouverts, fichiers ordinaires de 64 Mo au plus (`TAILLE_MAX`,
  lecture bornée même si le fichier grossit) ; la couverture est relevée en demandant à la face
  chaque point de code des plans 0 à 3 (au plus 256 Ki demandes, 1–6 ms par police en version
  optimisée), jamais en parcourant les plages que le `cmap` déclare (un format 12 piégé en
  déclare 2³² par groupe : boucle sans fin, dizaines de Go). Les quatre fichiers de Consolas
  (D-027) passent le même contrôle : illisibles, repli sur Hack au lieu de la panique d'egui.
- **Dépendance** : `ttf-parser` 0.25 (déjà compilée pour egui par ab_glyph, même version, sans
  `unsafe`), seulement pour le nom des faces, la couverture et le contrôle des fichiers.
- **Mémoire** : les octets d'une police retenue sont gardés pour la vie du processus (fuite
  volontaire, `&'static [u8]`) : egui les lit sans les copier à chaque reconstruction des
  polices. Mesures (debug, `NOTE36_MESURE`, 3 lancements chacun) : sans caractère hors des
  polices embarquées, aucune police lue, première image ~280–310 ms, mémoire privée 82–87 Mo ;
  note japonaise seule en mode rapide : Yu Gothic UI prête en 44–53 ms, +13 Mo ; vue complète
  avec titres japonais, chinois et coréens : trois polices prêtes en 250–270 ms (debug), +45 Mo.
- **Interface** : ses glyphes restent garantis par les polices **embarquées** seules (D-052,
  test global inchangé) ; les secours ne servent qu'au contenu des utilisateurs.
- **Notes rapides** : les caractères larges suivent la mise en page d'egui (curseur, sélection,
  rangées de 22 px, numéros inchangés) ; la largeur estimée des colonnes de tableau compte deux
  colonnes par caractère large (`tableau::colonnes`).
- **Limites** (README, section Caractères) : egui ne fait pas la mise en forme complexe — arabe
  sans liaison des lettres, hébreu et arabe affichés de gauche à droite, écritures indiennes et
  thaï sans ligatures ni placement fin des voyelles ; émojis en noir et blanc. Bien rendus : CJK,
  grec, cyrillique, symboles, latin étendu.

## D-061 (2026-12-21) — menu « Styles » : format partagé
Demande de l'utilisateur, maquettes validées (vue complète et notes rapides) : un menu « Styles ».
- **Déjà présents, simples raccourcis** : Surligneur (= `highlight`, teinte jaune de la palette),
  Petit (= `sizeStep` −1).
- **Nouveaux attributs de portion** (`StyleSpan`, champs JSON camelCase, écrits seulement s'ils
  sont vrais, pour que les notes existantes ne changent pas d'un octet) : `code` (code en ligne :
  chasse fixe + fond), `mono` (machine à écrire : chasse fixe), `majuscules` (affichage en
  capitales, le texte enregistré ne change pas).
- **Nouveau style de paragraphe** (`Block`, champ `style`) : `"chapeau"` (paragraphe
  d'introduction, ≈ +2 pt, couleur secondaire) et `"code"` (bloc de code : chasse fixe, fond,
  texte préformaté, Entrée reste dans le bloc, Tab insère des espaces). Valeur inconnue gardée et
  réécrite telle quelle.
- **Android 1.26** garde ces champs inconnus intacts (D-040, portions et blocs) et les affiche en
  texte normal ; rendu Android prévu dans une livraison Android ultérieure (1.27).
- Exports : Markdown (`` `code` ``, bloc ```` ``` ````, chapeau = paragraphe), HTML/OneNote
  (`<code>`, `<tt>`, `<pre><code>`, `text-transform`, `<p class=lead>` en style en ligne) ;
  connecteur IA : clés `code`, `mono`, `majuscules`, style de paragraphe.
- « Effacer les styles » retire ces attributs et le style de paragraphe (règle D-040 inchangée
  pour les champs inconnus d'autres versions).
- **Raccourcis retenus** (FR-139, aucun conflit avec `menus::TABLE` ni la page, test
  `aucun_raccourci_n_est_deja_pris`) : Code en ligne **Ctrl+Maj+E** (Ctrl+E centre en page),
  Machine à écrire Ctrl+Maj+M, Surligneur Ctrl+Maj+H, Petit Ctrl+Maj+, (aussi « ? » d'AZERTY),
  Majuscules Ctrl+Maj+U, Chapeau **Ctrl+Maj+P** (Ctrl+Maj+L supprime la ligne, D-029), Bloc de
  code Ctrl+Maj+C (reçu comme « copier » avec Maj), Effacer les styles Ctrl+Espace.
- Sans sélection, un style de paragraphe se pose sur la ligne du curseur et se retire de tout
  son bloc ; deux blocs de code voisins n'en font qu'un. Majuscules : un caractère dont la
  capitale fait deux lettres (« ß ») reste tel quel à l'écran (colonnes du curseur inchangées).
- **Revue (2026-12-21)** : la fusion de la synchro traite `style` comme l'alignement (trois
  voies ; deux styles différents = point bloquant « Propriétés ») ; une ligne de code qui
  franchit un tableau (Alt+↑/↓) reste du code. Android 1.26 vérifié dans ses sources : les
  champs inconnus de portion et de bloc survivent à la frappe, à la mise en forme, à « Effacer
  la mise en forme », au widget et aux notes protégées ; seules les parties détachées d'un bloc
  coupé sur le téléphone (tableau ou image insérés au milieu, liste ou alignement sur une partie
  du bloc) perdent le style de paragraphe (règle D-040), le début du bloc le garde.
- **Pour Android 1.27** (rendu de ces styles) : écrire `code`, `mono`, `majuscules` et `style`
  **seulement s'ils sont présents** (`@EncodeDefault(NEVER)` ou équivalent) — avec
  `encodeDefaults = true`, un `"code":false` ou `"style":null` écrit partout changerait les
  octets des notes et l'empreinte de synchro (le PC ne les écrit pas).

## D-062 (2026-12-21) — taille d’origine des images (FR-138, complète D-054)
Demande de l'utilisateur : une capture collée était réduite ; « être fidèle à la résolution
d'origine », pouvoir agrandir « même si ça dépasse ».
- **Taille d'origine = un pixel de l'image pour un pixel de l'écran** (`largeur ÷ pixels par
  point`), comme `ImageRef.largeurOrigine(densite)` d'Android. Remplace « un pixel d'image = un
  point » de FR-037 : à 219 %, une capture de 1 920 pixels fait 877 points (et non 1 920).
- Une image **insérée sur le PC** (collée, déposée, choisie ; vue complète et notes rapides)
  reçoit `largeurPc` = sa taille d'origine pour l'écran du moment ; elle s'affiche **même plus
  large que la page**, la zone de rédaction défilant alors de côté. Une image venue du téléphone
  (`largeurPc` = 0) garde l'automatique : adaptée à la page et à 75 % de la hauteur (50 % en mode
  rapide), jamais au-delà de sa taille d'origine (en pixels d'écran désormais).
- Une largeur choisie est gardée telle quelle en mode rapide comme en vue complète (plus de
  borne à 50 % de la hauteur ni à la largeur de la page) ; à moins d'un point de l'origine, elle
  est montrée exactement à l'origine, et le coin de l'image est posé sur un pixel entier (net).
- `largeurPc` : **48–8 000** (au lieu de 4 000) ; poignées et « Agrandir » jusqu'à 4 × la taille
  d'origine (au moins la largeur de la page). Android 1.26 lit la valeur telle quelle (`Int`,
  aucune borne à la lecture ; seul `WebApi.taillerImage` borne à 4 000 ce qu'écrit son
  navigateur) et le téléphone ne s'en sert pas (`largeurTelephone`) : format inchangé.
- Double-clic sur l'image ou une poignée, et menu « Taille d'origine » : taille d'origine ;
  depuis la taille d'origine, le double-clic passe en automatique.
- Fichier : la capture est gardée en PNG sans perte (RGB si opaque) ; au-delà de 16 Mio
  (`OCTETS_MAX`, règle d'Android) elle est réencodée en JPEG 92 à pleine résolution — seule perte
  possible ; aucune réduction sous 8 192 pixels de côté (inchangé).

## D-063 (2026-12-21) — touche Menu du clavier : Maj+F10 en remplacement (FR-137)
La fiche demandait que la touche Menu ouvre le menu clic droit. egui-winit 0.32 ne traduit pas
`NamedKey::ContextMenu` (ni son code physique) et `egui::Key` n'a pas de touche Menu : elle
n'arrive jamais à l'application. La lire exigerait de l'`unsafe` (sous-classement de la fenêtre
pour `WM_CONTEXTMENU`, `GetAsyncKeyState`), interdit, ou une nouvelle dépendance (D-013).
**Limite acceptée et documentée** (comme D-033) : **Maj+F10**, le raccourci standard de Windows
pour le menu contextuel, l'ouvre au curseur ; le clic droit, au pointeur. À réévaluer quand
egui-winit traduira la touche Menu (aucun autre code à changer que `menu_contextuel::maj_f10`).

## D-064 (2026-12-22) — images dans les cellules d'un tableau : format partagé (FR-141)
Demande de l'utilisateur : coller une image du presse-papiers dans une cellule de tableau.
Décision du décisionnaire, telle quelle :
- champ `cellImages` de `TableData` (JSON camelCase), objet « ligne:colonne » (même clé que
  `cellSpans`, `TableData::cle_cellule`) → tableau d'`ImageRef` (exactement la même structure
  que l'`ImageRef` d'un bloc IMAGE : id, clé, version, largeurPc, largeurTelephone, alignement,
  champs inconnus gardés), dans l'ordre d'affichage ;
- les images s'affichent sous le texte de la cellule ;
- champ écrit seulement s'il est non vide, entrée de cellule absente plutôt que tableau vide ;
- identifiants ajoutés à `Item.imageIds` ;
- insertion/suppression de lignes/colonnes décale les clés comme `cellSpans` ;
- fusion de synchro en trois voies par cellule comme `cellSpans` ;
- taille automatique dans une cellule = taille d'origine bornée à la largeur de la colonne.

Précisions, communes au PC et à Android 1.27 (pour que les empreintes de synchro concordent) :
- **`Item.imageIds`** : dans l'**ordre de la note**, bloc après bloc — l'image d'un bloc IMAGE,
  ou les images des cellules d'un tableau, par ligne et par colonne **en nombres** (« 10:0 »
  après « 2:1 »), puis dans l'ordre de la cellule ; une clé illisible est laissée de côté
  (`images::referencees`, `TableData::images_des_cellules` ; `idsDesImages` = `Block.images` /
  `TableData.toutesLesImages` d'Android). *Revue (2026-12-22)* : la première rédaction
  (« blocs IMAGE d'abord, puis cellules ») ne disait pas ce que fait Android 1.27 ; une note
  dont un tableau à images précède une image aurait changé d'`imageIds` (et d'empreinte) à
  chaque enregistrement de l'autre côté. Le PC suit Android ; vecteur `images-de-cellule`
  refait (tableau d'abord : `["img-2-1-a","img-2-1-b","img-10-0","img-bloc"]`).
- **Empreinte** (FR-072) : une `ImageRef` de cellule suit la règle de celle d'un bloc —
  `scale` et `largeurTelephone` écrits comme des `Float` (D-023). Vecteur croisé
  `images-de-cellule` dans `tests/vecteurs/rust/empreintes.json`.
- **`alignement`** : l'alignement d'une image est porté par son **bloc** (`Block.alignement`),
  pas par l'`ImageRef` ; dans une `ImageRef` de cellule, une clé `alignement` est donc un champ
  inconnu, gardé et réécrit tel quel, des deux côtés. Une image de cellule est toujours à gauche
  de sa cellule ; son menu n'a ni « Aligner », ni « Monter / Descendre », ni « Ajuster ».
- **Le tri** et la suppression d'une ligne ou d'une colonne font suivre (ou partir) les images
  avec leur cellule ; la fusion compare une cellule par son texte, ses portions **et** ses images.
- **Taille automatique** (`largeurPc` 0) sur le PC : la taille d'origine (D-062) bornée à
  260 points × zoom, la largeur la plus grande d'une colonne de texte ; une taille choisie
  (poignées, menu « Taille ») élargit la colonne ; en note rapide, le tableau réduit à la
  largeur de la zone réduit l'image avec sa colonne. Une image posée dans une cellule part en
  automatique. `largeurTelephone` n'est jamais touché par le PC (D-054).
- Note protégée : la clé de l'image est dans le contenu chiffré, comme pour un bloc IMAGE ;
  `imageIds` (en clair, comme toujours) en porte l'identifiant.
- Exports : Markdown, la cellule suivie de `*(image : Image)*` par image ; HTML,
  `<em>[image]</em>` par image ; le texte tabulé n'en dit rien.
- **Copie de cellules** (décision du décisionnaire, revue) : la copie **interne** (copier puis
  coller dans 36Note) emporte les images, **en copies** — nouveau fichier, nouvel identifiant,
  nouvelle clé, octets tels quels, `version` 0 —, collées d'un coup avec texte et portions (une
  étape d'annulation), comme Android 1.27 (`CopieTableau.derniereCopie`, `ImageStore.dupliquer`,
  `collerTableau`). Le presse-papiers du système ne porte que le texte tabulé et le HTML (sans
  marqueur d'image, pour qu'un recollage n'en fasse pas du texte) : **limite documentée**, les
  images ne passent ni vers une autre application, ni d'une session de 36Note à l'autre, ni du
  PC au téléphone. La copie gardée (fil d'interface, mémoire seulement, jamais écrite) contient
  les clés des images copiées, y compris d'une note protégée, jusqu'à la copie suivante — comme
  sur Android. Sur le PC, elle n'existe qu'en vue complète (seule à choisir des cellules).
- **Rendu** : une cellule à images **sans texte** ne réserve pas de ligne de texte au-dessus de
  ses images, sauf pendant sa saisie (revue).

**Android** (vérifié en lecture seule) : jusqu'à la 1.26, `TableData` garde un champ inconnu
intact (`inconnus`, D-040, `copy()` le conserve) mais ne décale pas ses clés et ne met pas ces
identifiants dans `imageIds`. **Android 1.27 lit, affiche et écrit `cellImages`** selon cette
décision (`TableData.cellImages`, `@EncodeDefault(NEVER)`, clés déplacées par
`TableData.deplacer`, `idsDesImages`, empreinte au niveau `Float`), et relit à l'octet près une
note écrite par le PC (son essai `ImagesCellulesTest`).

## D-065 (2026-12-28) — licence propriétaire
- Décision de l'utilisateur, qui remplace la partie « sans licence » de D-012 et D-045 : 36Note passe
  sous **licence propriétaire**, Android et Windows. Le texte est le `LICENSE` à la racine du dépôt
  public ; il vaut aussi pour ce dossier.
- Usage personnel et gratuit des versions publiées permis ; modifier, redistribuer ou vendre demande
  l'accord écrit de l'auteur. Les composants tiers gardent leurs licences (`NOTICE.md`).

## D-066 (2026-12-31) — notes et dossiers créés des deux côtés avec le même nom
Demande de l'utilisateur (FR-150). Complète la décision par élément : deux identifiants différents
peuvent être la même note.

- **Ce qui est « en double »** : même nom (sans casse ni espaces autour), même dossier, et aucun des
  deux n'a jamais été vu de l'autre côté. Un nom vide ou donné d'office (« Sans titre », « Nouvelle
  note ») ne rapproche que deux notes identiques et non vides. Une note temporaire n'est jamais prise
  pour une note qui reste ; un dossier protégé n'est réuni à rien.
- **L'identifiant du téléphone gagne**, toujours : le téléphone n'a pas de corbeille, et n'a donc
  jamais rien à supprimer pour réunir deux notes. L'analyse travaille sur une vue des notes du PC où
  l'identifiant est déjà changé ; tout le reste (conflits, registre, dossiers protégés) est inchangé.
  Le changement réel n'est écrit qu'à l'application (`Operations::reunir`).
- **Sans question** : dossiers du même nom, notes identiques. **Avec question** : tout le reste, comme
  un conflit « créée des deux côtés ». La synchronisation en arrière-plan laisse la question en
  attente et ne copie pas.
- **Rien n'est perdu** : la version écartée par un choix, quel que soit le conflit, va dans la
  corbeille du PC avec ses images. Écartée au profit d'une version protégée, elle y va chiffrée comme
  elle : si le dossier est fermé, le choix demande d'abord le mot de passe. Une copie en clair plus
  ancienne est chiffrée à la première ouverture du dossier (`traces::proteger_corbeille`).
- **Fusion** : un passage écrit différemment ne la bloque plus. D'office, les deux versions sont
  gardées l'une sous l'autre (une seule si seule la mise en forme ou la casse du nom diffère) ;
  l'utilisateur peut n'en garder qu'une, passage par passage. Trop longue pour une note, elle est
  refusée avant d'écrire où que ce soit.
- **Une réunion n'est pas une suppression** : pour le dossier partagé et les autres PC, l'ancien
  identifiant disparaît et un élément du même nom arrive à la même place. Il ne compte pas dans le
  seuil de D-032 (`Analyse::remplaces`).
- **Notes déjà copiées en double** par une ancienne version : la synchronisation ne peut plus les
  reconnaître, elles existent des deux côtés. Elles se trient sur le PC, puis le résultat part comme
  n'importe quel changement.
- **Limite** : deux notes sans rapport qui portent le même nom dans le même dossier posent la
  question une fois ; « Garder les deux » renomme celle du PC « (PC) », ou « (PC 2) » si ce nom est
  pris, et la question ne revient pas. Un dossier renommé des deux côtés n'a que son nom à choisir :
  « Garder les deux » n'y est pas proposé.

## D-067 (2026-12-31) — photo dont le fichier manque d'un seul côté
Une note égale des deux côtés passe pour synchronisée, même si le fichier d'une de ses photos manque
d'un côté (envoi coupé, sauvegarde réimportée ensuite). La photo n'arrivait que le jour où la note
changeait.

- `/api/sync/etat` ajoute `imagesAbsentes` : identifiants des images citées sans fichier. Champ
  facultatif, le numéro de l'API ne change pas : un PC plus ancien l'ignore, un téléphone plus ancien
  ne l'envoie pas (le PC ne l'interroge alors que pour les notes d'une synchronisation coupée).
- Le PC renvoie la note telle quelle avec ces images, et redemande celles qui lui manquent
  (`recuperer_images`), dossier partagé compris. Une image introuvable des deux côtés ne bloque rien.
- Écarté : redemander seulement ce qui manque au PC. Le téléphone serait resté sans ses photos.

## D-068 (2026-12-31) — un défaut d'une note n'arrête plus toute la synchronisation
Des milliers de synchronisations au hasard (coupures, services cloud qui renomment ou livrent dans le
désordre, mots de passe changés en même temps) ont montré des arrêts sans fin et quelques pertes.

- **Une note en cause attend seule** : illisible avec le mot de passe de son dossier, ou choix refusé.
  Le reste passe, et le message dit quoi faire. Avant, une seule arrêtait toutes les notes du PC.
- **Une version que plus rien n'ouvre n'est ni gardée ni écartée** : le choix est refusé tant que son
  mot de passe n'a pas été retiré partout.
- **Un manifeste renommé reste en place** tant que ce qu'il décrit n'est pas livré. Écarté : l'ignorer,
  car les notes arrivées ensuite ne seraient expliquées par rien.
- **Version en clair écartée, mot de passe pas encore sur ce PC** : elle attend en clair dans la
  corbeille du PC jusqu'à la première ouverture du dossier. Écarté : refuser le choix, puisqu'il n'y a
  encore rien à ouvrir.
- **Une note ne part pas vers un dossier dont le mot de passe vient de changer** : elle attend la
  synchronisation suivante. Écarté : l'envoyer et réparer après, car plus rien ne l'ouvrirait.
- **Une nouvelle note attend son dossier**, un jour au plus, quand le service cloud la livre avant lui.
  Écarté : la mettre à la racine tout de suite, ce rangement partait alors chez tous les autres.
- **Limite** : mot de passe mis sur deux PC à la fois et note changée des deux côtés. Le retirer partout
  peut ne pas suffire ; sortir les notes et les sous-dossiers suffit, le message le dit.
- **Une note n'arrive pas dans un dossier supprimé ici pendant la réception** : elle reste où elle est,
  la synchronisation suivante décide. Écarté : l'y ranger, personne ne la verrait.
- **Ce qui vient d'arriver est un accord avant l'envoi** : une synchronisation coupée ensuite se
  poursuit comme une synchronisation finie. Écarté : attendre la fin, car un mot de passe retiré sur
  le téléphone entre les deux revenait.
- **Un sous-dossier sorti d'un dossier protégé qui attend ne dépend plus de lui** : sa question se
  pose. Cachée avec le dossier, elle le retenait pour toujours.
- **Limite connue, sans perte de texte** : un dossier renommé et protégé sur deux PC à la fois, par un
  service cloud, peut reprendre son ancien nom.
