# FR-038 — Mises en forme non prises en charge en mode rapide : intactes, et « Ouvrir dans la vue complète »
- Priorité : P1
- Jalon : M2 · Crates : note36-app · Dépend de : FR-033, FR-037
- Taille : M

## Besoin
Une note portant une couleur, un surligneur ou une image s'ouvre en mode rapide **sans rien
perdre** : affiché et intact, non modifiable ici, avec un accès « Ouvrir dans la vue complète »
(DÉCIDÉ).

## Critères d'acceptation
- [x] Couleurs, surligneur et souligné affichés ; tailles, exposant/indice, alignement, mises en
      forme de cellules et images conservés.
- [x] Test de non-perte : le document Android des vecteurs est ouvert, du texte est modifié dans
      un bloc, la note est enregistrée → tous les autres blocs sont identiques (`Value`), et dans le
      bloc modifié seules les bornes des portions ont été recalées.
- [x] Ligne atomique (image, bloc de type inconnu) : non éditable, le curseur la saute ; une
      suppression de plage qui la traverse la garde.
- [x] Bloc de type inconnu affiché « [Contenu d'une version plus récente de 36Note] ».
- [x] Bandeau de 22 px en tête de la note quand elle contient une mise en forme non proposée ici :
      « Cette note contient des mises en forme de la vue complète. » + bouton « Ouvrir dans la vue
      complète » (bascule FR-018 en transmettant l'id de la note, qui s'ouvrira quand la vue
      complète existera — M3) ; masquable par note pour la session.

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-17 Dépile : prise en charge (avec le défaut de FR-032 relevé en revue : copier / couper une ligne atomique).
- 2026-12-18 Dépile : livrée, en revue (commit 85c10f8).
  - `redaction/hors_rapide.rs` : une note porte-t-elle une mise en forme de la vue complète
    (couleur, surligneur, souligné, `sizeStep`, `taillePt` hors titre, exposant / indice,
    alignement, cellules mises en forme, image, bloc inconnu) ? → bandeau de 22 px en tête de la
    zone, « Ouvrir dans la vue complète » (bascule FR-018 dans `app.rs`, id de la note gardé par
    `redaction::note_pour_vue_complete` pour M3) et ✕ (masqué pour cette note pendant la session,
    clé par id dans le contexte egui).
  - Curseur qui saute les lignes atomiques (`Edition::aller` → `hors_atomique`, dans le sens du
    déplacement ; Retour arrière qui efface le paragraphe vide après une image ne s'y pose pas).
  - Bloc inconnu : « [Contenu d'une version plus récente de 36Note] ».
  - Ligne d'image : `Redaction::afficher_note(…, Some(Note { id, images, proprietaire, dossier }))`
    appelé par `onglets::session` ; l'image est peinte par `Images::afficher` (module FR-037 non
    modifié, API suffisante) sur un nombre entier de rangées de 22 px, d'après
    `taille_affichee` en mode rapide (≤ 50 % de la hauteur), alignée (CENTRE / DROITE),
    voilée de la couleur de sélection quand elle est sélectionnée.
  - Défaut de FR-032 relevé en revue (perte possible) : `Edition::copie` → tableau entièrement
    sélectionné copié en TSV avec le texte, image seule copiée comme image (`lire_et_decoder` +
    `Context::copy_image`) ; **couper refusé** dès que la sélection traverse une ligne atomique
    (rien copié, rien supprimé). Image mêlée à du texte : seul le texte est copié (egui ne pose
    qu'un format à la fois dans le presse-papiers).
  - Tests : non-perte sur `tests/vecteurs/android/document.json` (chaque note : un « é » tapé
    au milieu d'une ligne, autres blocs identiques en `Value`, bloc modifié identique hors texte
    et bornes des portions), saut des lignes atomiques au clavier et au clic, Retour arrière après
    une image, image sur 7 rangées (400 × 300 dans une zone de 300 px), libellé du bloc inconnu,
    bandeau (absent sur une note simple, décalage de 22 px, bouton → demande avec l'id, prise une
    seule fois, ✕ valable pour la note rouverte, pas pour une autre), copier un tableau (TSV),
    copier une image seule (commande `CopyImage` 3 × 2), couper refusé (tableau, image), Suppr
    qui garde le tableau, `hors_rapide` (ce qui déclenche ou non le bandeau).
  - Lancement : `NOTE36_DONNEES=$(mktemp -d) NOTE36_FERMER_APRES=3 36note.exe --rapide` → code 0.
- 2026-12-19 Review : ACCEPTÉE — rejoué sur 8c2d445 (worktree propre) : fmt, clippy -D warnings et test --workspace verts. Lignes atomiques jamais perdues : `Document::supprimer` garde tout bloc atomique (bornes et milieu), Retour arrière / Suppr / Ctrl+Maj+L / Alt+↑↓ / Ctrl+D ne les touchent pas, couper refusé dès que la sélection traverse une ligne atomique, copier n'efface rien ; image peinte par `Images::afficher` (D-025) ; test de non-perte sur le document Android des vecteurs. Mineurs, sans perte : une sélection qui **finit** sur une ligne atomique (Ctrl+A dans une note terminée par un tableau) ne copie pas ce tableau ; image mêlée à du texte → seul le texte est copié (documenté) ; un bloc de type inconnu dans la note entière n'est pas signalé à la copie.
