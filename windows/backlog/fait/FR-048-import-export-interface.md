# FR-048 — Importer et exporter depuis l'application
- Priorité : P1
- Jalon : M2 · Crates : note36-app · Dépend de : FR-015, FR-016, FR-017, FR-035
- Taille : M

## Besoin
Import / export `.36note` et Markdown (cahier § 1.4) depuis le menu Fichier.

## Critères d'acceptation
- [x] Sélecteurs de fichiers natifs Windows (crate `rfd`, sans `unsafe` dans notre code).
- [x] Exporter la note en Markdown (`.md`), le dossier rapide ou une sélection en `.36note` ; nom
      proposé par `nom_de_fichier_sur` ; écriture atomique ; échec signalé (« Exportation
      impossible : … »), jamais tu.
- [x] Importer un `.36note` : fenêtre des trois stratégies (libellés et détails Android), dossier
      de destination, puis résumé « n ajoutés, n remplacés, n ignorés, n conflits ».
- [x] Importer un `.md` ou `.txt` → nouvelle note rapide (texte brut ; le Markdown complet viendra
      avec FR-067).
- [x] Fichier vide, binaire ou > 16 Mio refusé avec un message clair.

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-19 Dépile (application) : livrée, commit b91de98 — module `onglets::echanges`.
  Boîtes de dialogue `rfd` (D-013, D-036) ouvertes sur un fil à part ; lecture, fusion et
  écriture atomique sur le fil d'écriture (rien sur le fil d'interface), l'export après les
  écritures en attente. Exporter : note active en `.md` (refusé si verrouillée), note active
  ou tout le dossier rapide en `.36note` (contenu protégé gardé chiffré) ; la « sélection » du
  mode rapide est la note active (pas de sélection multiple dans ce mode). Importer : `.36note`
  vers le dossier rapide (une vraie sauvegarde garde ses dossiers, depuis l'accueil, règle
  `destination_d_import`) ; la destination est **affichée** dans la fenêtre des stratégies, pas
  choisie (le mode rapide ne connaît que son dossier) ; résumé « n ajoutés, n remplacés,
  n ignorés, n conflits ». Texte : `markdown::note_depuis_texte` (Markdown déjà interprété,
  plutôt que du texte brut), titre `#` ou nom du fichier. Refus clairs : vide, binaire,
  « dépasse 16 Mio », sauvegarde illisible, coffre fermé (D-028). 6 tests
  (`tests_echanges.rs`) ; les boîtes de dialogue elles-mêmes ne sont pas testées
  automatiquement.
- 2026-12-19 Review : ACCEPTÉE — rejoué sur e81b545 (worktree propre) : fmt, clippy -D warnings et tests verts (`rapide::tests::deux_processus_un_seul_dossier` a échoué une fois sous charge, attente du verrou de 5 s, puis vert seul et dans la suite : FR-110). Boîtes `rfd` sur un fil à part (aucun `unsafe`), lecture, fusion, création de note et écriture atomique de l'export sur le fil d'écriture (rien sur le fil d'interface), export après `tout_enregistrer` ; `.md` refusé pour une note verrouillée, `.36note` garde le contenu protégé chiffré ; stratégies avec libellés et détails d'Android, destination affichée, résumé « n ajoutés, n remplacés, n ignorés, n conflits » ; vide, binaire, > 16 Mio refusés en clair ; refus de coffre D-028 montré « Importation impossible : … », rien n'entre en clair (test). Écarts assumés et documentés : destination affichée, pas choisie (le mode rapide ne connaît que son dossier) ; « sélection » = note active ; texte importé interprété en Markdown (`note_depuis_texte`) plutôt qu'en brut. Mineurs : les boîtes de dialogue n'ont pas de fenêtre parente (peuvent s'ouvrir derrière) et ne sont pas testées ; un export Markdown d'une note protégée déverrouillée écrit son contenu en clair sans avertissement (geste volontaire) ; Échap ferme les fenêtres même quand le focus est ailleurs.
