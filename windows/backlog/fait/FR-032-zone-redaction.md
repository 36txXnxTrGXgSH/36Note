# FR-032 — Zone de rédaction : marge des numéros, ligne courante, mesures compactes
- Priorité : P1
- Jalon : M2 · Crates : note36-app · Dépend de : FR-018, FR-025, FR-029
- Taille : M

## Besoin
Zone de rédaction façon Notepad++ : marge de numéros de ligne, ligne du curseur surlignée, police à
chasse fixe, interface compacte (DÉCIDÉ, maquette).

## Critères d'acceptation
- [x] Édition du `Document` (FR-029) dans un widget egui ; police à chasse fixe intégrée à
      l'exécutable (licence libre, notée dans ARCHITECTURE.md), 14 px, lignes de **22 px** (test sur
      la hauteur de ligne mesurée : 22 ± 0,5 px).
- [x] Marge des numéros : 40 px minimum, élargie dès 4 chiffres, numéros alignés à droite en 12 px,
      fond `margeFond`, bordure droite de 1 px ; numéro de la ligne courante en `margeTexteCourant`.
- [x] Numérotation des lignes **logiques** : une ligne repliée par le retour automatique ne prend
      pas de nouveau numéro ; une ligne atomique (tableau, image) porte un numéro.
- [x] Ligne du curseur surlignée sur toute la largeur (`ligneCourante`), marge comprise.
- [x] Retour à la ligne automatique activé par défaut (`config.retourLigne`), désactivable
      (Affichage, FR-035) ; sans lui, défilement horizontal.
- [x] Marge intérieure de 12 px à gauche du texte, 6 px en haut.
- [x] Barre de titre 32 px, barre d'outils 28 px, barre d'état 22 px (constantes testées, capture
      jointe au journal).
- [x] Note de 5 000 lignes : seules les lignes visibles sont mises en page ; mesure notée au journal
      (< 8 ms par image en release).
- [ ] Saisie française vérifiée à la main et notée : accents, AltGr, touches mortes (^ puis e = ê),
      IME Windows, collage de texte brut (`\r\n` → `\n`).

## Notes techniques
- Le `TextEdit` d'egui gère mal une marge synchronisée et des lignes atomiques ; un widget propre
  fondé sur `Galley` par ligne est probablement nécessaire. Décision à consigner dans
  ARCHITECTURE.md.

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-17 Dépile : livré pour revue (commit b8c0947).
  - Widget propre `note36-app::redaction` (décision et détails dans ARCHITECTURE.md) : un `Galley`
    par ligne logique, seules les lignes visibles mises en page, rangées mesurées gardées en cache
    par empreinte du texte. `Edition` (sans affichage) porte frappe, collage, Entrée, Retour
    arrière, Suppr, copier / couper, flèches, mots, Début / Fin, Ctrl+A, double-clic, clic dans la
    marge ; ↑ / ↓ suivent les rangées affichées.
  - Police : Hack (chasse fixe d'egui, embarquée, licence MIT + Bitstream Vera), 14 px, rangées
    de 22 px (test `hauteur_de_ligne_mesuree_22_px` : 22 ± 0,5 px, y compris emoji et repli).
    Question pour la coordination : préfère-t-on JetBrains Mono (OFL) ? Il faudrait l'embarquer
    (quelques centaines de Kio) ; rien d'autre ne change.
  - Mesures : marge ≥ 40 px élargie dès 1 000 lignes, numéros 12 px à droite, bordure 1 px,
    intérieur 12 px / 6 px (testés sur les formes peintes) ; constantes 32 / 28 / 22 testées
    (`mesures_de_la_maquette`).
  - Note de 5 000 lignes (test `note_de_5000_lignes_seules_les_visibles`, 800 × 600) : 28 lignes
    mises en page, **~0,3 ms par image** (mise en page + peinture + triangles) et ~3 à 6 ms pour
    une frappe en **debug**. Mesure en release laissée au paquetage (pas de `--release` ici, disque).
  - Saisie : testée sans fenêtre (événements egui) pour accents, AltGr (Ctrl+Alt non pris pour un
    raccourci), touche morte composée, IME (pré-édition, validation, position transmise), collage
    `\r\n` / `\r`. Lancement réel vérifié (`--rapide`, dossier de données temporaire, fermeture
    après 3 s, aucune erreur). **Reste à faire à la main** (aucun clavier physique ni IME pour un
    agent) : frappe au clavier AZERTY (^ puis e, AltGr+E), IME Windows, et la capture d'écran
    pour ce journal.
  - En attendant FR-028 / FR-039, la zone édite une note en mémoire ; barre d'état vide de 22 px
    (FR-040) ; retour à la ligne actif, à relier à `config.retourLigne` par FR-035.
  - Ajouts à `note36-core::lignes` : `Document::texte`, `premiers_numeros`, `bloc_de_ligne`.
- 2026-12-17 Review : ACCEPTÉE — widget propre conforme (Galley par ligne logique, lignes
  visibles seules mises en page, marge ≥ 40 px élargie dès 4 chiffres, ligne courante marge
  comprise, 22 ± 0,5 px testé, intérieur 12/6, barres 32/28/22). Mesure en release faite par la
  revue (`cargo test --release … note_de_5000`) : 0,20 ms par image, 0,77 ms par frappe en fin de
  note de 5 000 lignes (< 8 ms). L'écart `cargo fmt` d'`app.rs` (barre d'état) a été corrigé
  depuis par 694f35e (FR-030).
  La saisie à la main (AZERTY, touches mortes, IME) reste à vérifier à l'écran avec
  l'utilisateur (coordination). Mineur : copier/couper une ligne atomique (tableau, image) donne
  une ligne vide, couper la supprime donc sans la garder au presse-papiers.
