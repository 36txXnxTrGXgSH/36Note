# FR-119 — Finitions de la vue complète et relecture typographique
- Priorité : P2 · Jalon : M5 · Crates : note36-app · Dépend de : FR-093, FR-118
- Taille : S

## Critères d'acceptation (reste de FR-093)
- [x] F6 / Maj+F6 passent d'un panneau à l'autre (portefeuilles → sections → pages → page) ;
      mnémoniques des menus de la vue complète ; infobulle sur chaque bouton à icône.
- [x] `vue_complete/pages.rs` (dates relatives) sur `crate::fuseau::du_poste()`.
- [x] Relecture typographique de toutes les chaînes visibles (espaces insécables avant « : ; ! ? »
      et dans « » , apostrophes ’, points de suspension …, majuscules accentuées) ; test qui
      contrôle les chaînes des menus et fenêtres.
- [ ] Échelle 100–200 % et performances : vérifiées par Package sur la compilation release, avec
      captures (D-016) ; essai manuel avec l'utilisateur. *(Laissé à Package et à l'essai manuel :
      Dépile ne compile pas en release, disque plein.)*
- [x] Revue 9 : `reg` par son chemin complet ; `36Note.ancien` supprimé seulement après
      `Assert-HorsDesNotes` ; création de sous-page et réordonnancement en une transaction.

## Journal
- 2026-12-19 Décisionnaire : créée avec le reste de FR-093.
- 2026-12-19 Décisionnaire (revue 9) : ajouter — `reg` appelé par son chemin complet (System32) ; `36Note.ancien` supprimé seulement après `Assert-HorsDesNotes` ; création de sous-page et réordonnancement en une transaction.
- 2026-12-19 Dépile : prise en charge.
- 2026-12-19 Dépile : livrée — commits efaacea et a4b7d25.
  - F6 / Maj+F6 (`vue_complete/panneaux.rs`) : chaque panneau note son rectangle et sa cible
    (portefeuille ouvert, onglet de la section ouverte, page ouverte à défaut le champ de
    recherche, zone d'écriture par `Redaction::demander_focus`) ; panneau courant = celui qui
    contient le widget qui a le focus ; panneaux absents sautés ; une fenêtre ouverte garde le
    clavier. Dans un panneau, flèches et Entrée viennent de la navigation d'egui. Tests
    `voisins_dans_l_ordre_des_panneaux`, `f6_et_maj_f6_passent_d_un_panneau_a_l_autre`.
  - Mnémoniques : Alt+F, Alt+M, Alt+A (comme le mode rapide) et **Alt+E** pour Aide (A est pris)
    ouvrent le menu ☰ directement sur le sous-menu (`MENUS`, `MenuState::open_item`) ; AltGr
    (Ctrl+Alt, « € ») n'ouvre rien ; l'infobulle de ☰ les rappelle. Test
    `alt_lettre_ouvre_les_menus_de_la_vue_complete`. Choix de la lettre d'Aide à confirmer.
  - Infobulles : tous les boutons à icône de la vue en avaient déjà (☰, «, », +, ✕) ; les
    pastilles de la grille des couleurs (portefeuille, section, page) portent maintenant le nom
    de leur teinte. Test `infobulle_sur_chaque_bouton_a_icone` (relit les sources de la vue).
  - Dates relatives sur `fuseau::du_poste()` (test qui relit `pages.rs` : `du_poste()` vaut
    l'heure d'Europe centrale dans les tests, comme `Fuseau::default()`).
  - Typographie : U+00A0 partout (avant « : ; ! ? » et dans « ») — la fine U+202F manque à
    Ubuntu-Light, la police de l'interface (test `glyphes_de_la_police`) ; apostrophe ’, … ;
    157 chaînes corrigées dans 39 fichiers + 3 fichiers vus ensuite (couleurs, synchro, dialogue
    de suppression). Test `typographie::chaines_de_l_application` : relit toutes les chaînes de
    `note36-app/src` hors tests, hors `eprintln!`/`println!` (journal), hors HTML/CSS de
    `redaction/html.rs` ; `menus_et_nouveautes` lit les menus des deux modes et les
    Nouveautés. Non touchés : messages d'erreur de `note36-core` / `note36-sync` (affichés
    après « … impossible : ») et du connecteur IA (protocole, `CONNECTEURS-IA.md`), scripts
    d'installation.
  - `reg.exe` : `fuseau::chemin_reg` → `%SystemRoot%\System32\reg.exe` (repli `C:\Windows`
    si la variable manque ou n'est pas absolue). Test `reg_par_son_chemin_complet`.
  - Installeur : `Assert-HorsDesNotes` sur `.nouveau` et `.ancien` avant la réparation d'une
    mise à jour interrompue et avant toute suppression, redit juste avant de supprimer
    `.ancien`. Essai ajouté (notes placées dans « <destination>.ancien » : refus, rien renommé
    ni supprimé) : `essais-installation.ps1` 69/69.
  - Transactions : `Operations::creer_sous_page` (relation écrite dans `meta-pc.json` sous le
    verrou de la création, juste avant `36note.json`, par `Magasin::modifier_fichier_sous_verrou`
    et `arborescence::relier` ; refus → rien d'écrit) et `Operations::definir_positions` (un
    ordre en une transaction). Tests `sous_page_creee_avec_sa_relation_en_une_transaction`,
    `ordre_ecrit_en_une_transaction`.
  - Vérifications : `cargo fmt --check`, `cargo clippy --workspace --all-targets -D warnings`,
    `cargo test --workspace` verts (note36-app 459, note36-core 535) ; lancement avec un dossier
    de données temporaire.
- 2026-12-19 Review : ACCEPTÉE — rejoué à 235e200 dans un worktree temporaire : `cargo fmt --check`, `clippy --workspace --all-targets -D warnings` verts, `cargo test --workspace` vert trois fois de suite (1 250 tests, aucun instable) ; `essais-installation.ps1` 69/69 (dossier temporaire, après lecture). F6 / Maj+F6 : tour complet dans les deux sens testé sur une vraie image egui, panneaux absents sautés, fenêtre ouverte prioritaire. Alt+F/M/A/E (D-049) ouvrent le seul sous-menu demandé ; AltGr exclu (`cmd_ctrl_matches` refuse un Ctrl en trop, test). Infobulles : test qui relit les sources, pastilles nommées. `pages.rs` sur `fuseau::du_poste()` ; plus aucun `Fuseau::default()` dans l'application. Typographie : seule `note36-app` touchée — aucun message de `note36-core`, `note36-sync`, `note36-ia` (outils MCP, JSON-RPC, `CONNECTEURS-IA.md`), aucune clé JSON, nom de fichier ni texte écrit dans les notes ou relu par Android ; les chaînes changées sont des libellés, infobulles, messages et le journal des paniques (texte lu par l'utilisateur, non analysé). U+00A0 : glyphe présent dans la police de l'interface (test `glyphes_de_la_police`) et epaint 0.32 ne coupe jamais une ligne sur U+00A0 (`text_layout.rs`). `reg.exe` par `%SystemRoot%\System32` (repli si variable absente ou relative, test). Installeur : `Assert-HorsDesNotes` sur `.nouveau` et `.ancien` **avant** la réparation et le nettoyage (l'ancien code supprimait `.nouveau` avant de le contrôler), redit avant la suppression de `.ancien` ; essai ajouté. `creer_sous_page` : relation écrite sous le verrou de la création, refus → rien d'écrit (testé : trois niveaux, mère absente ; une mère déplacée entre la lecture du parent et le verrou est refusée par le contrôle « même endroit » de `relier`) ; `definir_positions` : tout ou rien, même mise à jour de `updatedAt` que `definir_position`. Mineurs non bloquants : (1) Alt+Maj+lettre ouvre aussi le menu et Alt+F6 vaut F6 (`consume_shortcut`/`consume_key` tolèrent Maj et Alt en trop), contrairement à `consommer_exact` du mode rapide (FR-108) ; sans conflit aujourd'hui. (2) Critère « échelle 100–200 % et performances » laissé à l'essai manuel (consigne). README complété par Maintien (F6, Alt+E).
