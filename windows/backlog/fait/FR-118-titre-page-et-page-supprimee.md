# FR-118 — Titre modifiable de la page ; page supprimée ailleurs ; défauts de rendu de la capture
- Priorité : P1 · Jalon : M3 · Crates : note36-app · Dépend de : FR-056, FR-057
- Taille : S

## Critères d'acceptation
- [x] Titre modifiable en tête de page (28 px, critère restant de FR-056) : Entrée ou perte du
      focus → `OperationVue::Renommer` par le fil d'écriture ; titre vide refusé ; note protégée
      fermée : rien d'affiché ; test.
- [x] D-046 : page supprimée ailleurs avec texte non écrit → bandeau « Recréer la page » /
      « Abandonner mes modifications », demandé aussi à la fermeture ; aucune perte ; test.
- [x] Capture FR-055 : la légende n'est plus coupée à gauche de la marge ; l'image du document des
      vecteurs s'affiche réellement (pas un rectangle sombre) — trouver la cause (image de vecteur
      factice ? décodage ? texture ?) et corriger ou expliquer ; test ou capture décrite.
- [x] Revue 3 (fondations D-042) : `VueComplete::bloquee()` ne doit être vrai que si chaque page
      non écrite est en échec ou en conflit — pas pendant la préparation ou l'écriture d'une image,
      ni entre la pose du bloc IMAGE et l'envoi de la page ; scénario : déposer une image puis
      fermer aussitôt → la fenêtre doit attendre (`Decision::Attendre`) et se fermer seule ; test
      qui relève `(en_attente, bloquee)` image par image (aucun `(true, true)` avant l'écriture).
- [x] Revue 3 : page protégée quittée au reverrouillage (`suivre_editeur`) : texte effacé de la
      mémoire comme dans le mode rapide (`onglets::protection::effacer_texte`).

## Journal
- 2026-12-19 Décisionnaire : créée d'après le rapport de la vue complète (D-046).
- 2026-12-19 Review : deux critères ajoutés (défauts non bloquants trouvés en revue de FR-111 / D-042).
- 2026-12-19 Décisionnaire : ajouter D-048 — note/page protégée reverrouillée avec texte non écrit : formulaire de déverrouillage par-dessus (les deux modes), texte écrit chiffré au déverrouillage ; test.
- 2026-12-19 Dépile : prise en charge (vue complète).
- 2026-12-19 Dépile : livrée — commit 72ff5d7.
  - Titre : `vue_page::afficher_en_tete` (clic sur le titre → champ d'une ligne de 28 px, gras par
    second passage ; Entrée ou perte du focus valide, Échap abandonne ; titre nettoyé comme
    `nettoyer_titre`, vide refusé, l'ancien reste) ; `EditeurPage::titre_valide` →
    `Action::Renommer` → `OperationVue::Renommer` par le fil. Le titre s'affiche aussitôt ; il
    passe par le renommage, jamais par l'écriture du texte. Coffre fermé : pas d'éditeur, donc pas
    d'en-tête (le nom d'une page posée dans une section fermée reste masqué partout). Tests
    `titre_modifiable_dans_l_en_tete` (clic, frappe, Entrée, Échap, vide), `saisie_du_titre`,
    `titre_valide_ecrit_par_le_fil`, `page_protegee_fermee_rien_d_affiche`.
  - D-046 : page absente des données au rafraîchissement avec du texte non écrit →
    `EditeurPage::noter_suppression` : plus aucune écriture tentée ; son éditeur passe au premier
    plan quelle que soit la page choisie, bandeau « Cette page a été supprimée ailleurs » avec
    « Recréer la page » / « Abandonner mes modifications » (confirmé). Recréation par le fil
    (`OperationVue::Recreer`) : même dossier (racine « Non classées » s'il a disparu et que la page
    n'était pas protégée), même porteur de protection exigé, sinon refus affiché dans le bandeau
    et texte gardé — une page qui portait sa propre protection n'est donc jamais réécrite en clair ;
    dans un coffre ouvert, écrite chiffrée (D-028 par `creer_note`). L'éditeur passe sur la page
    recréée (frappes faites pendant la recréation écrites ensuite) et elle s'ouvre. Fermeture :
    `non_ecrites` nomme « … — supprimée ailleurs : recréer la page ou abandonner les
    modifications », `bloquee` vrai (demande immédiate). Protégée et coffre fermé : ni texte ni
    titre, ruban grisé, bandeau et formulaire du coffre s'il existe encore. Tests
    `page_supprimee_ailleurs_puis_recreee`, `page_supprimee_abandon`, `page_supprimee_protegee`.
  - Capture : légende ramenée entre les bords du texte (`vue_page::rect_legende`, largeur du
    texte et non plus de l'image), test `legende_dans_le_texte`. **Rectangle sombre : cause
    trouvée.** L'image du vecteur est un vrai PNG 2 × 2 (rouge #e63946, sarcelle #2a9d8f, orange
    #f4a261, ardoise #264653 ; déchiffré et décodé dans le test). Les deux blocs IMAGE du document
    citent le **même fichier à deux versions** (0 et 1) ; `Images::demander` retirait toute autre
    version du même id : à chaque image, le bloc 7 chassait la texture du bloc 8 et inversement,
    redécodage sans fin, seul le cadre d'attente (fond de panneau, sombre) était peint. Corrigé :
    une autre version n'est retirée que si elle n'a pas été montrée à l'image en cours ou à la
    précédente (après une rotation, l'ancienne part deux images plus tard). Test
    `image_du_vecteur_reellement_peinte` (textures peintes à 2 × 2 et 120 × 120 points). La
    capture d'écran de la fenêtre n'a pas pu être refaite (fenêtre GPU non capturable par
    PrintWindow, fenêtre derrière d'autres) : vérification par le test, à revoir à l'œil par
    Package.
  - Revue 3 : `EditeurPage::bloquee` (non écrite et en échec, en conflit ou supprimée — jamais
    pendant la préparation ou l'écriture d'une image ni avant l'envoi) ; `VueComplete::bloquee`
    exige que chaque page non écrite le soit. Test `fermeture_attend_l_image_deposee` (états
    relevés image par image, aucun `(true, true)`).
  - Revue 3 / D-048 : page protégée quittée ou reverrouillée, texte écrit : `EditeurPage::effacer`
    (comme `effacer_texte`, origine et envoi compris). Reverrouillée avec du texte non écrit : le
    formulaire recouvre la page (vue complète) ou l'onglet (mode rapide, `recouverte`) ; au
    déverrouillage l'attente de 5 s est levée et le texte s'écrit chiffré. Tests
    `reverrouillee_avec_texte_non_ecrit` (vue) et `reverrouillee_avec_texte_non_ecrit_recouverte`
    (mode rapide).
  - Date de l'en-tête à l'heure du poste (`crate::fuseau::du_poste()`, FR-093).
  - Hors `vue_complete/` touchés : `redaction/{mod,page,vue_page}.rs` (D-046), `images/mod.rs`
    (cause de l'image), `onglets/{protection,session,tests_protection}.rs` (D-048, mode rapide).
  - Points ouverts : la vérification du porteur avant `creer_note` et la création se font en deux
    temps (une protection posée entre les deux par un autre processus serait celle du dossier,
    D-028 restant respecté) ; les images d'une page recréée restent celles de l'ancienne (même
    fichiers) — si la corbeille est vidée entre-temps et purge ces fichiers, l'image devient
    « introuvable ».
- 2026-12-19 Review : ACCEPTÉE (commit 72ff5d7, rejoué à e3a45cf dans un worktree : fmt, clippy `-D warnings`, `cargo test --workspace` verts, 449 tests de l'application avec ceux de la revue) — titre modifiable (Entrée, perte du focus, Échap, vide refusé) écrit par le fil ; D-046 : plus aucune écriture vers la page disparue, bandeau au premier plan, fermeture qui demande, recréation par le fil avec le même porteur exigé (page à protection propre : refus, jamais en clair ; coffre ouvert : chiffrée par `creer_rendu` / `preparer_ecriture`) ; cache d'images : une autre version n'est retirée que si elle n'a été montrée ni à l'image en cours ni à la précédente — pas de redécodage en boucle (deux versions montrées se gardent l'une l'autre), pas de fuite (l'ancienne part deux images après la rotation ; budget inchangé) ; `bloquee()` corrigé (test image par image) ; effacement au reverrouillage et D-048 dans les deux modes testés. **Ajouts de revue** (commit de ce verdict) : test `recreee_garde_ses_images_apres_la_corbeille_videe` — la page recréée porte les `imageIds` de ses blocs (calculés par `preparer_ecriture`), vider la corbeille après la recréation laisse l'image lisible, et elle ne part qu'avec la dernière page qui la cite ; **correction** : un titre en cours de saisie était perdu quand on cliquait directement une autre page dans la colonne (le champ ne voit sa perte de focus qu'à l'image suivante, la page n'est plus affichée et l'éditeur était libéré) → `EditeurPage::terminer_titre` appelé par `VueComplete::quitter`, titre écrit par le fil (test `titre_en_saisie_valide_en_quittant_la_page`, rouge avant). Risques restants : corbeille vidée **avant** la recréation → les fichiers d'images de l'ancienne page sont purgés et la page recréée les cite « introuvables » (texte intact) ; porteur vérifié hors de la transaction de création (D-028 reste garanti par le cœur) ; capture de la fenêtre à refaire à l'œil (Package).
