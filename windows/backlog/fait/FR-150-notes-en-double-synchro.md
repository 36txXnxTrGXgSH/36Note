# FR-150 — Notes en double entre appareils : choisir dans la fenêtre de synchronisation
- Priorité : P1 · Jalon : 0.1.8 · Crates : note36-core, note36-sync, note36-app · Taille : L

## Besoin (utilisateur, 2026-12-31)
« Ajoute dans la fenêtre de synchro un moyen de choisir les notes si en double entre appareils. Je
peux garder l'un ou l'autre, ou les 2 en fusionnant. »

Jusque-là, une note « Courses » créée sur le PC et une autre créée sur le téléphone étaient copiées
de part et d'autre : deux « Courses » partout, et deux dossiers « Maison » si le dossier aussi avait
été créé des deux côtés.

## Critères d'acceptation
- [x] Même nom, même dossier, jamais synchronisées : une seule carte « En double », les deux
      versions côte à côte, et quatre choix : Fusionner, Garder le téléphone, Garder le PC, Garder
      les deux. Rien n'est copié tant que rien n'est choisi, même en arrière-plan.
- [x] Fusionner : chaque passage écrit différemment se choisit (les deux, téléphone, PC) ; le
      résultat s'affiche avant d'appliquer. Vaut aussi pour les autres conflits.
- [x] La version écartée reste dans la corbeille du PC, avec ses images.
- [x] Dossiers du même nom et notes identiques : réunis sans question.
- [x] Notes déjà en double sur le PC : une ligne les compte, « Choisir lesquelles garder » les trie
      dans la même fenêtre, puis la synchronisation reprend.
- [x] Un même choix pour toutes les cartes qui n'en ont pas.
- [x] Dossier protégé fermé : le contenu ne se lit pas, les choix sans fusion restent possibles, sauf
      garder la version protégée contre une version en clair (mot de passe demandé d'abord).
- [x] Un onglet ou une page ouverts restent ouverts, le texte en cours aussi.

## Journal
- 2026-12-31 Décision D-066. Moteur : `note36_core::doublons`, `fusion::fusionner_avec`,
  `synchro::{rapprocher, reunir, versions_du_conflit}`. Fenêtre : `synchro/{mod,modele,execution}.rs`.
  Essais : `doublons/tests.rs`, `synchro_telephone/tests/doublons.rs` (dont 60 arborescences au
  hasard), `synchro/tests.rs` ; captures par `NOTE36_APERCUS` (`apercus_doubles_png`).
