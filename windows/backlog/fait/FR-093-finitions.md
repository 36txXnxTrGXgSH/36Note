# FR-093 — Finitions : clavier, échelle, performances, erreurs
- Priorité : P2
- Jalon : M5 · Crates : note36-app · Dépend de : FR-058, FR-085
- Taille : M

## Besoin
Une application agréable et sûre au quotidien, au clavier comme à la souris, sur tous les écrans.

## Critères d'acceptation
- [x] Navigation au clavier : Tab entre les contrôles, F6 change de panneau (portefeuilles,
      sections, pages, page), mnémoniques des menus ; tous les boutons à icône ont une infobulle.
      *(Fait par FR-119, acceptée.)*
- [ ] Mise à l'échelle Windows 100 à 200 % : rien de flou ni de tronqué (captures jointes).
      *(Essai manuel avec l'utilisateur, comme le critère suivant.)*
- [ ] Performances mesurées en release sur 10 000 notes générées : ouverture < 1,5 s, frappe
      < 16 ms par image, mémoire < 300 Mio avec 20 onglets ouverts (résultats notés).
- [x] Une panique écrit `36note-erreurs.log` dans `%APPDATA%\36Note` (version, message, pile, sans
      aucun contenu de note) avant l'arrêt ; au lancement suivant, un bandeau le signale.
- [ ] Textes relus : typographie française (espace insécable avant « : ; ! ? », guillemets
      « »), aucun anglicisme dans l'interface. *(Typographie faite et testée par FR-119 ;
      « aucun anglicisme » : à relire à l'écran pendant l'essai manuel.)*

## Ajouts du décisionnaire (journal du 19/12)
- [x] Dates (F5, notes temporaires) au fuseau du poste Windows (aussi corbeille, journal IA,
      synchronisation, export Markdown), sans nouvelle dépendance ni `unsafe`.
- [x] Échap des fenêtres Corbeille / Modifications IA seulement quand elles ont le focus.
- [x] Avertissement de corbeille gardé visible à l'ouverture de la fenêtre.
- [x] `suivre_config` teste `reglages_en_attente` avant `a_change`.
- [x] `verifier_nom` compte en unités UTF-16 comme `nettoyer_titre`.
- [x] Boîtes `rfd` avec fenêtre parente.
- [x] Export Markdown d'une note protégée déverrouillée : avertissement « sera écrit en clair ».
- [x] Test de reprise d'écriture d'un onglet de note temporaire repoussée.
- [x] Pastilles ● dessinées (disque peint) au lieu d'un glyphe.
- [x] `desinstaller.ps1` vise par défaut son propre dossier (avec témoin).
- [x] Mise à jour par l'installeur atomique (dossier voisin puis renommage, retour arrière).
- [x] Test de la case « Ligne d'en-tête » ; bornes 5 000 × 100 définies une fois ; NUL final
      CF_HTML.
- [x] Ctrl+C d'une image sélectionnée seule : même fil à part que « Copier l'image » (FR-117).

## Laissé, et pourquoi
- **F6 entre panneaux** (portefeuilles, sections, pages, page) et mnémoniques des menus de la
  vue complète : `vue_complete/`, chantier de l'agent vue complète. Hors vue complète, les
  boutons à icône ont déjà tous une infobulle (onglets, barres, recherche, couleurs, corbeille).
- **Mise à l'échelle 100–200 % (captures)** et **performances en release** (10 000 notes,
  20 onglets) : demandent une compilation `--release` et des captures, rôle de Package
  (D-016 ; Dépile compile en debug, disque plein).
- **Relecture typographique** de tous les textes (espace insécable avant « : ; ! ? ») : passe
  transversale sur des centaines de chaînes (et les tests qui les citent), dont celles de la vue
  complète en cours d'écriture ; à faire en une fois quand la vue complète sera stable.
- **Vue complète sur le fuseau du poste** : `vue_complete/pages.rs` (`Fuseau::default()`) et
  `redaction/vue_page.rs` (en-tête de page, `Fuseau::EuropeCentrale`) restent à brancher sur
  `crate::fuseau::du_poste()` par l'agent vue complète (une ligne chacun).
- Mode rapide : Ctrl+C d'une image seule décode encore sur le fil d'interface (pas de fil
  d'images en mode rapide ; décodage borné à 4 096 px de côté).

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-19 Décisionnaire : ajouter — dates (F5, notes temporaires) au fuseau du poste Windows plutôt qu'en heure de Paris fixe ; Échap des fenêtres Corbeille/Modifications IA seulement quand elles ont le focus ; avertissement de corbeille gardé visible à l'ouverture de la fenêtre.
- 2026-12-19 Décisionnaire (revue 4) : ajouter — `suivre_config` teste `reglages_en_attente` avant
  `a_change` (FR-045) ; `verifier_nom` compte en unités UTF-16 comme `nettoyer_titre` ; boîtes
  `rfd` avec fenêtre parente ; export Markdown d'une note protégée déverrouillée = avertissement
  « sera écrit en clair » ; test de reprise d'écriture d'un onglet de note temporaire repoussée.
- 2026-12-19 Décisionnaire : glyphes ● de `synchro` affichés en carré (police sans ce glyphe) → dessiner les pastilles (cercle peint) au lieu d'un caractère, partout.
- 2026-12-19 Décisionnaire (revue 7) : ajouter — desinstaller.ps1 vise par défaut son propre dossier (avec témoin) ; mise à jour par l'installeur atomique (copie dans un dossier voisin puis renommage, ou retour arrière si interrompue).
- 2026-12-19 Décisionnaire : ajouter — test de la case « Ligne d'en-tête » ; bornes 5 000 × 100 définies une seule fois ; NUL final de l'enveloppe CF_HTML.
- 2026-12-19 Dépile : prise en charge (finitions de la revue et ajouts du décisionnaire).
- 2026-12-19 Dépile : livrée — commits ce40478 (fuseau du poste par la règle TZI du registre,
  `dialogues` rfd avec fenêtre parente, `erreurs` : journal des paniques assaini + bandeau,
  Échap au focus, avertissement de corbeille gardé, `suivre_config`, `verifier_nom` UTF-16,
  avertissement d'export Markdown), 07ddfb1 (pastilles peintes, bornes une fois, NUL CF_HTML,
  tests « Ligne d'en-tête » et reprise d'une note temporaire repoussée), 90a17bf (Ctrl+C d'une
  image hors fil d'interface, installeur atomique, désinstalleur sur son dossier), puis
  ARCHITECTURE et fiche. Tests ajoutés : 22 (dont 3 de `fuseau`, 3 de `erreurs`, 2 de
  `dialogues`, 3 d'Échap / corbeille) ; essais d'installation 66/66. fmt, clippy -D warnings et
  `cargo test --workspace` verts. ARCHITECTURE : paragraphe FR-093 (posé par 79e402a) complété
  (pastilles, focus, tests du fuseau, installeur atomique, désinstalleur).
- 2026-12-19 Review : ACCEPTÉE (commits ce40478, 07ddfb1, 90a17bf, 9fcf87a ; rejoué à 8141a03 dans un worktree : fmt, clippy `-D warnings`, `cargo test --workspace` verts ; essais d'installation 66/66, uniquement dans un faux profil temporaire et `-SansInscription`) — fuseau : `reg query` avec `CREATE_NO_WINDOW`, sans `unsafe` (`unsafe_code = "forbid"`), nom de fuseau filtré, `TZI` vérifiée (88 hexa, bornes), repli Europe centrale sur tout échec, règles testées (Paris, New York, Sydney, sans heure d'été) ; journal des paniques : première ligne seulement, cités masqués, rien après « value: », borné, témoin + bandeau, testé. **Correction de revue** (commit de ce verdict) : `nom_de_code` gardait tout passage cité d'un seul mot ASCII de 40 caractères au plus — une note « Azerty123 » dans une panique de découpe (« out of range of `Azerty123` ») ou un `{:?}` de chaîne aurait été écrite en clair ; ne sont plus gardés que les chemins de code (`::`, `()`) et `Err`/`Ok`/`None`/`Some` (test ajouté). Installeur : préparation dans `36Note.nouveau`, échange par renommage, retour arrière et réparation d'une coupure (essais) ; désinstalleur sur son propre dossier seulement avec le témoin (essai d'une copie dans l'archive : rien retiré). Points laissés transférés à FR-119 (décisionnaire), pas un motif de refus. Remarques mineures : `Command::new("reg")` pourrait viser `%SystemRoot%\System32\reg.exe` (Windows cherche d'abord dans le dossier du programme) ; `Assert-HorsDesNotes` n'est pas appliqué à `36Note.ancien` avant sa suppression.
