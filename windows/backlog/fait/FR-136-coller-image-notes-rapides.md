# FR-136 — Coller une image dans les notes rapides
- Priorité : P1 · Jalon : 0.1.4 · Crates : note36-app (redaction, onglets)
- Taille : S · Dépend de : FR-138 (taille des images)

## Besoin (utilisateur, 2026-12-21)
« le collage d'image en mode "note rapide" ne fonctionne pas. »

## Critères d'acceptation
- [x] Ctrl+V (et « Coller » du menu clic droit FR-137) d'une image du presse-papiers (capture
      Win+Maj+S, image copiée d'un navigateur ou de Paint, fichier image copié dans l'Explorateur)
      insère l'image dans la note rapide, à la ligne du curseur, comme la vue complète le fait
      (même chiffrement si la note est protégée, mêmes formats, mêmes limites de taille).
- [x] L'image s'affiche dans la note rapide (entre les lignes, numérotation cohérente), se
      sélectionne, se supprime (Retour arrière/Suppr), s'annule (Ctrl+Z) ; copier une sélection
      qui la contient la copie.
- [x] Taille d'affichage selon FR-138 (taille d'origine).
- [x] Glisser-déposer d'un fichier image dans une note rapide : même résultat.
- [x] La note garde le même format partagé avec Android (bloc `IMAGE`) : synchronisée, elle s'affiche
      sur le téléphone.
- [x] Tests (presse-papiers simulé : image RGBA, PNG, chemin de fichier), fmt, clippy `-D warnings`,
      `cargo test --workspace` (avec et sans `portable`) verts.

## Cause
Rien ne recevait les images en note rapide : les sources (Ctrl+V d'une image, fichiers déposés)
et l'écriture du fichier n'existaient que dans l'éditeur de page de la vue complète
(`ImagesPage`, `vue_complete/edition.rs`). En note rapide, le collage d'une image n'émettait
rien (egui n'émet aucun événement quand le presse-papiers ne porte pas de texte) ; une image
synchronisée s'affichait mais faisait proposer la vue complète et ne s'effaçait pas.

## Livré
- `redaction/page/insertion.rs` : `ImagesPage` devient `redaction::InsertionImages`, partagée
  par la page et les notes rapides (sources, préparation hors du fil d'interface, gestes,
  écriture une à la fois, pose à la taille d'origine) ; l'éditeur de page garde ses noms.
- `onglets/images_rapides.rs` : une insertion par onglet ; `Demande::Image` sur le fil
  d'écriture de la session, `Reponse::Image` → bloc IMAGE posé après la ligne du curseur, une
  étape d'annulation, note enregistrée ensuite ; `en_attente` attend les images.
- Note rapide : clic sur une image = sa ligne sélectionnée (cadre d'accent) ; Retour arrière,
  Suppr, Couper (image seule, copiée comme image) l'effacent en une étape, Ctrl+Z la rend ;
  Ctrl+C la copie comme image ; tableaux et blocs inconnus restent protégés (FR-038). Une image
  sans légende ne fait plus proposer la vue complète (`hors_rapide`).
- « Coller » du ruban et du menu (`barre::Action::Coller`) colle aussi une image, comme Ctrl+V.

## Fonctions pour FR-137 (menu clic droit)
- `Redaction::demander_collage_image()` : « Coller » d'une image ; déjà appelé par
  `Action::Coller` (donc par l'entrée « Coller » du menu) — rien à ajouter.
- « Copier l'image » / « Enregistrer l'image sous… » en note rapide : poser
  `self.action_image = Some(ActionImage::Copier(image))` ou `ActionImage::Enregistrer(image)`
  quand `self.gestes_d_images_branches()` est vrai (l'onglet les traite hors du fil d'interface,
  boîte de dialogue comprise), comme en page. Les TODO FR-136 de `menu_contextuel.rs` peuvent
  donc tomber : la condition `self.page.is_some()` devient
  `self.page.is_some() || self.gestes_d_images_branches()`.
- « Taille d'origine » : `Redaction::image_a_la_taille_d_origine(n, ms)` (FR-138), valable aussi
  en note rapide.

## Reste
- Une sélection mêlant texte et image se copie en texte seul (comme la vue complète) ; Couper
  ne l'efface donc pas en note rapide.
- Ni poignées ni glisser d'image en note rapide (redimensionner : vue complète ou « Taille
  d'origine »).
- Copier une image de plus de 4 096 px de côté la réduit (`COTE_COPIE`, inchangé).

## Journal
- 2026-12-21 Feature request : créée.
- 2026-12-21 Dépile : livrée — `InsertionImages` partagée page / notes rapides, `onglets::images_rapides`, choix, effacement et coupe d'une image en note rapide, « Coller » du menu ; 6 tests ajoutés ou réécrits (Ctrl+V d'une capture, fichier déposé, fichier collé, « Coller » du menu, fichier refusé, choix / Suppr / Retour arrière / Ctrl+X / Ctrl+Z / Ctrl+C, note protégée sans clé en clair, `hors_rapide`, couper une image seule) ; note36-app 677 tests verts (1 ignoré), note36-core 559, workspace vert avec et sans `portable`, clippy `-D warnings` vert, fmt vert ; commit 8a23d3b.
- 2026-12-21 Review : ACCEPTÉE — collage, dépôt, « Coller » du menu, choix, effacement en une étape, Ctrl+Z / Ctrl+Y, Ctrl+C hors du fil d'interface, note protégée (clé de l'image seulement dans le contenu chiffré) vérifiés par les tests ; bloc jamais posé avant son fichier. Corrigé en revue : Ctrl+Maj+X (Barré, qu'egui-winit envoie en `Cut`) **coupait** une image choisie seule en note rapide (la vue complète l'excluait déjà) ; garde ajoutée dans `Redaction::traiter`, test `ctrl_maj_x_sur_une_image_choisie_ne_la_coupe_pas` (rouge sans la correction). Risques restants : fichier orphelin (chiffré, clé perdue) quand l'insertion est annulée par Ctrl+Z, l'onglet fermé ou la note reverrouillée avant la réponse — comme en vue complète, aucun ramassage ; Retour arrière au début de la ligne qui suit une image ne fait rien (l'image se choisit d'un clic d'abord).
