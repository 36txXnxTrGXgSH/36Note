# FR-040 — Barre d'état du mode rapide
- Priorité : P1
- Jalon : M2 · Crates : note36-app · Dépend de : FR-032, FR-039
- Taille : S

## Besoin
Barre d'état minimale : `Ln x, Col y · n car. · Notes rapides · nb · Enregistré` (cahier § 1.2).

## Critères d'acceptation
- [x] Hauteur 22 px, texte 11 px, couleurs du thème ; disposition de la maquette (position et
      compte à gauche, dossier et état à droite).
- [x] `Ln` et `Col` à partir de 1, sur les lignes logiques ; colonne comptée en caractères (un émoji
      = 1).
- [x] `n car.` = nombre de caractères du texte de la note sans les sauts de ligne ; avec une
      sélection, « (sél. k) » en plus.
- [x] « <nom du dossier rapide> · <nombre de notes> ».
- [x] État : « Enregistré », « Enregistrement… », « Modifié », « Erreur d'enregistrement »,
      « Protégée — verrouillée ».
- [x] Tests unitaires des fonctions de comptage (accents, émojis, sélection sur plusieurs lignes).
- [x] Historique d'annulation remis à zéro (`Edition::historique_efface` levé, par ex. après un
      rechargement depuis le disque) : la barre affiche brièvement « Historique d'annulation
      remis à zéro » puis remet le drapeau à faux (demande de la revue de FR-041 ; test).

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-19 Décisionnaire : critère « historique d'annulation remis à zéro » ajouté (revue de
  FR-041).
- 2026-12-19 Dépile (application) : livrée, commit 6c649cd — `barre_etat.rs` : 22 px
  (`redaction::BARRE_ETAT`), texte 11 px, `fond_barre_etat` et liseré `bordure` ; à gauche
  `Ln x, Col y · n car. (sél. k)` (lignes logiques et colonnes en caractères à partir de 1 ;
  caractères sans sauts de ligne, lignes atomiques non comptées) ; à droite
  `<nom du dossier rapide> · <nombre de notes> · <état>` (Enregistré, Enregistrement… pendant
  l'écriture sur le fil dédié, Modifié, Erreur d'enregistrement en couleur d'erreur,
  Protégée — verrouillée). Nom du dossier relu avec la liste (`SessionRapide::nom_dossier`).
  « Historique d'annulation remis à zéro » 3 s (couleur d'avertissement), drapeau remis à faux.
  Tests : `barre_etat` (accents et émoji, sélection sur plusieurs lignes et à l'envers, états,
  22 px / 11 px), `onglets` (états suivis pendant une écriture verrou tenu, erreur, sans onglet ;
  message d'historique bref). clippy `-D warnings` et tests de `note36-app` verts (copie isolée).
  Note : un émoji composé (séquence ZWJ, drapeau) compte pour plusieurs caractères, comme le
  curseur de l'éditeur (pas de découpage en graphèmes sans dépendance nouvelle).
- 2026-12-19 Review : ACCEPTÉE — rejoué sur 824f0e5 (worktree propre) : fmt, clippy, tests verts. 22 px / 11 px, Ln/Col à partir de 1 en caractères, car. sans sauts de ligne (lignes atomiques à 0), sélection dans les deux sens, cinq états, « Historique d'annulation remis à zéro » 3 s puis drapeau remis à faux (testé ; `suivre_historique` est appelé à chaque image de la zone affichée, le message vient donc dès l'affichage de la note rechargée). Mineurs : le message apparaît même quand l'historique ne contenait rien à annuler (tout changement externe sur une note ouverte — IA, synchro — l'affiche) : le réserver au cas où `peut_annuler` ou `peut_retablir` était vrai ; il ne dit pas quelle note est concernée quand c'est un onglet en arrière-plan ; un émoji composé compte pour plusieurs caractères (assumé, comme le curseur).
