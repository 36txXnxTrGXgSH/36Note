# FR-121 — Défauts vus à l'écran : page neuve, clavier, dialogues, onglet
- Priorité : P1 · Jalon : M5 · Crates : note36-app · Dépend de : FR-119, FR-120
- Taille : M

## Besoin
Essai à l'écran du 2026-12-19 (version release au commit 1438e98, données inventées dans un
dossier temporaire, clavier et souris simulés par SendInput — comme un vrai clavier pour
Windows). Défauts constatés :

1. **Page neuve inutilisable (bloquant)** : vue complète, « + Nouvelle page », renommer,
   puis clic dans la zone d'écriture (sous la date, au milieu, n'importe où) et frappe ou
   Ctrl+V : rien ne s'écrit, aucun curseur, « 0 mot ». Une page qui a déjà du texte, elle,
   s'édite. Une page sans bloc doit offrir un paragraphe vide où écrire (comme Android).
2. **Alt+lettre écrit la lettre** : vue complète, curseur dans la page, Alt+F ouvre bien le
   menu Fichier mais « f » est aussi inséré dans le texte. Même règle à vérifier pour Alt+M,
   Alt+A, Alt+E, et dans le mode rapide. Le texte de l'événement doit être consommé avec le
   raccourci.
3. **AltGr ne donne rien** : AltGr+E (envoyé comme Ctrl+Alt+E, ce que fait Windows pour AltGr)
   n'écrit pas « € » dans la page. Vérifier comment egui-winit filtre le texte quand Ctrl est
   enfoncé, et laisser passer le texte quand Ctrl **et** Alt sont enfoncés (AltGr) — sans
   rouvrir de raccourci Ctrl+Alt. Tester aussi « @ » (AltGr+à), « # », « { ».
4. **Entrée ne valide pas les petites fenêtres à un champ** : « Renommer » (nouvelle page) —
   Entrée fait seulement perdre le focus au champ, il faut cliquer « Renommer ». Même chose à
   vérifier pour « Nouveau portefeuille », « Nouvelle section », renommer une section, et
   toute fenêtre à un champ des deux vues : Entrée valide, Échap annule.
5. **Onglet sans titre en mode rapide** : une note rapide ouverte (« Idée cadeau ») a un onglet
   vide (seul le carré de fermeture est visible).
6. **Aucun repère du focus clavier** : après F6, le panneau actif et l'élément qui a le focus
   ne se voient pas (Bas/Entrée marchent pourtant). Ajouter un contour visible (couleur
   d'accent du thème) sur l'élément qui a le focus clavier, dans les colonnes de la vue
   complète et les boutons du ruban.
7. **Menus du mode rapide collés** : « Fichier Modifier Affichage » sans espacement entre les
   titres et collés au bord gauche (x ≈ 4 px).

## Critères d'acceptation
- [ ] 1 à 7 corrigés, chacun avec un test qui échoue sur l'ancien code (simulation d'entrée
      egui : événements `Key` + `Text` comme les envoie egui-winit sous Windows).
      → 1, 2, 4, 5, 6, 7 : oui. 3 : non, voir le journal (la vraie touche AltGr marche déjà ;
      Ctrl+Alt gauches demandent une décision).
- [x] Une page neuve accepte la frappe, le collage et le clic, et s'enregistre.
- [x] `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`,
      `cargo test --workspace` verts.

## Journal
- 2026-12-19 Décisionnaire : créée après l'essai à l'écran avec l'utilisateur.
- 2026-12-19 Dépile : prise en charge.
- 2026-12-19 Dépile : livré au commit 411242f, en revue. Causes et corrections :
  1. Page neuve. Deux causes. (a) Un clic bref, où l'appui et le relâchement arrivent dans la
     même image (SendInput, clic rapide, image lente), fait retomber `is_pointer_button_down_on`
     avant la fin de l'image. `Redaction::souris` et `souris_tableaux` l'exigeaient, donc le clic
     ne plaçait aucun curseur et ne donnait pas le clavier, dans les deux vues. Les pages déjà
     écrites « marchaient » seulement parce qu'elles prennent le clavier à l'ouverture.
     (b) Une page neuve est ouverte derrière la fenêtre « Renommer » : sa demande de focus
     était servie sous la fenêtre modale, et egui la reprenait aussitôt. À la fermeture, la page
     n'avait donc pas le clavier.
     Corrections : `appui_sur` accepte aussi un clic ; `demander_focus` attend qu'aucune fenêtre
     modale ne retienne le clavier ; le clavier revient à la page après « Renommer » et après
     « Recréer la page » (D-046) ; une page sans bloc (créée vide par l'IA) s'ouvre sur un
     paragraphe vide (`document_de_page`). La sous-page passe par le même chemin.
     Tests : `vue_complete::tests_saisie::{page_neuve_clic_frappe_collage_et_enregistrement,
     page_neuve_et_sous_page_prennent_le_clavier_apres_le_renommage,
     page_sans_bloc_offre_un_paragraphe_vide, page_recreee_reprend_le_clavier}` et
     `redaction::tests_saisie::clic_bref_place_le_curseur_et_donne_le_clavier`.
  2. Alt+lettre. Sous Windows, egui-winit envoie `Key { F, Alt }` puis `Text("f")`, et
     `menus::consommer_exact` ne retirait que la touche. Il retire maintenant aussi le `Text` de
     la même frappe. Cela vaut pour la vue complète (MENUS) et le mode rapide.
     Tests : `vue_complete::tests_saisie::alt_lettre_ouvre_le_menu_sans_ecrire_la_lettre`,
     `barre_outils_rapide::tests::alt_lettre_n_ecrit_pas_dans_la_note`,
     `menus::tests::consommer_exact_retire_le_texte_de_la_frappe`.
  3. AltGr. Aucun défaut de l'application pour la vraie touche AltGr. Quand AltGr est enfoncée
     (VK_RMENU), winit 0.30 retire Ctrl et Alt des modificateurs, et egui-winit envoie
     `Key { E }` sans modificateur puis `Text("€")`, qui s'écrit. L'essai à l'écran envoyait
     Ctrl gauche + Alt gauche : winit transmet alors Ctrl+Alt, et egui-winit écarte le texte dès
     que Ctrl est enfoncé, avant que l'application ne voie l'événement (`raw_input_hook` arrive
     après). Pour laisser passer ce cas, il faudrait soit modifier egui-winit (fork ou patch),
     soit une table de caractères par disposition de clavier : cela demande une décision, rien
     n'a été changé ici.
     Tests (ils passent déjà sur l'ancien code) :
     `vue_complete::tests_saisie::altgr_ecrit_euro_arobase_diese_accolade` et
     `redaction::tests_saisie::altgr_dans_une_note_rapide` (€ @ # { écrits ; Ctrl+Alt+E n'écrit
     rien et n'ouvre pas Aide). À revérifier à l'écran avec la vraie touche AltGr (ou SendInput
     VK_RMENU avec le drapeau « étendue »).
  4. Entrée dans les fenêtres de la vue complète. `afficher_dialogue` redemandait le focus au
     champ avant de lire `lost_focus()`, donc Entrée ne validait jamais. Correction :
     `champ_du_dialogue` lit Entrée d'abord. Échap annule, et tout le texte est choisi à
     l'ouverture (`dialogue_vu`). Les fenêtres à un champ du mode rapide (lien, atteindre,
     temporaires, coffres, paramètres, synchro) suivaient déjà le bon ordre ; elles ont été
     relues, sans test nouveau.
     Test : `vue_complete::tests_saisie::entree_valide_et_echap_annule_les_petites_fenetres`
     (nouveau portefeuille, renommer la page, nouvelle section).
  5. Onglet sans titre. Le titre de l'onglet actif était peint avec `onglet_actif`, la couleur
     du fond de l'onglet. Il est maintenant peint en `texte`, sur le fond `onglet_actif`.
     Test : `onglets::barre::tests_fr121::titre_de_l_onglet_actif_visible` (4 préréglages,
     contraste ≥ 4,5).
  6. Repère du focus. `panneaux::peindre_repere_du_focus` trace un contour de 2 px à la couleur
     d'accent autour du widget qui a le clavier (lignes des colonnes, onglets, ruban, barre). Il
     n'y en a pas autour d'un champ de saisie ni de la page, où le curseur suffit.
     Tests : `vue_complete::tests_saisie::{repere_du_focus_apres_f6,
     repere_sur_un_bouton_pas_sur_un_champ}`.
  7. Menus collés. `frame(false)` retirait aussi la marge intérieure des boutons de menu.
     Correction : `frame_when_inactive(false)`, et la zone des menus commence à 6 px du bord
     (marge 8 px, écart 4 px).
     Test : `barre_outils_rapide::tests::titres_des_menus_espaces`.
  Les tests ont été lancés sur une copie de l'ancien code (HEAD 2e93c17 sans les corrections) :
  13 des 15 tests échouent. Les 2 tests AltGr passent, comme attendu.
  À vérifier à l'écran : clic bref dans une page neuve après « Renommer » ; Alt+F sans « f » ;
  AltGr+E avec la vraie touche ; Entrée et Échap dans les fenêtres ; titre de l'onglet rapide ;
  contour après F6 ; espacement des menus rapides.
- 2026-12-19 Review : ACCEPTÉE — rejoué à HEAD dans un worktree : fmt, clippy `-D warnings`,
  tests deux fois (verts), build release vert. Relu : `appui_sur` ne sert qu'aux deux appuis de
  `souris` / `souris_tableaux` (glisser, double et triple clic inchangés : un appui lent reste
  vu par `is_pointer_button_down_on`, le relâchement d'un clic lent n'a pas `any_pressed`) ;
  `demander_focus` n'attend que derrière une `egui::Modal` (la recherche globale est une
  `Window` : rien ne change pour elle) ; `consommer_exact` ne retire que le `Text` qui suit
  immédiatement la touche et redonne sa lettre (ordre `Key` puis `Text` vérifié dans
  egui-winit 0.32.3) ; repère du focus absent des champs (`TextEditState`) et de la page ;
  titre de l'onglet actif en `texte` sur `ongletActif`, cohérent avec l'aperçu de l'écran
  Couleurs. Point 3 (AltGr) tranché par D-050. À vérifier à l'écran : clic bref dans une page
  neuve après « Renommer », Alt+F sans « f », la vraie touche AltGr (€ @ # {), Entrée / Échap
  des petites fenêtres, titre de l'onglet rapide, contour après F6 (et pas après un clic de
  souris sur un bouton), espacement des menus.
