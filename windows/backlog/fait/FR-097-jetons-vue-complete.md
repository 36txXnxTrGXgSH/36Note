# FR-097 — Jetons de thème de la vue complète (fondEdition, fondColonne, fondRuban)
- Priorité : P1 · Jalon : M2 · Crates : note36-app · Dépend de : FR-025
- Taille : S

## Besoin
Le thème de la vue complète n'a pas assez de surfaces pour reproduire la maquette (D-019).

## Critères d'acceptation
- [x] Jetons `fondEdition`, `fondColonne`, `fondRuban` ajoutés au thème de la vue complète, avec
      leurs valeurs pour les quatre préréglages (Sombre : `#1c1f26`, `#1a1d24`, `#191c22`) ;
      contrastes du texte vérifiés comme les autres jetons (test).
- [x] Persistés dans `config.json` comme les autres ; un ancien `config.json` sans ces jetons
      prend les valeurs du préréglage (test).
- [x] `#8b92a3` exposé comme « texte atténué » (D-019).
- [x] La dérogation `#![allow(unused_imports)]` du module de thème est retirée ou rendue
      conditionnelle.

## Réalisation
- `Jeton::FondEdition`, `FondColonne`, `FondRuban` (clés `fondEdition`, `fondColonne`,
  `fondRuban` ; libellés « Zone d'édition », « Colonne des pages », « Ruban ») insérés après
  `fondPanneau` dans la liste figée (25 jetons) et champs `fond_edition`, `fond_colonne`,
  `fond_ruban` de `Theme`. Le thème étant commun aux deux interfaces, les notes rapides ont aussi
  ces jetons : zone de rédaction = fond, colonne = panneaux, barre d'outils = fond (maquette).
- Valeurs (vue complète / notes rapides) — Sombre : `#1c1f26`, `#1a1d24`, `#191c22` /
  `#1c1f26`, `#1a1d24`, `#1c1f26` ; Clair : `#ffffff`, `#f1f2f5`, `#f9fafb` / `#ffffff`,
  `#f3f4f7`, `#ffffff` ; Nuit bleue : `#0f1a2e`, `#0d1729`, `#0e182b` / `#0f1a2e`, `#13203a`,
  `#0f1a2e` ; Sépia : `#f4ecd8`, `#ece2c9`, `#f1e8d1` / `#f4ecd8`, `#ece2c9`, `#f4ecd8`.
- Contraste : `PAIRES_VERIFIEES` passe de 6 à 10 paires (texte sur zone d'édition, colonne et
  ruban ; texte secondaire sur la colonne, où la maquette écrit les dates) ; les 4 × 2
  préréglages restent sans avertissement.
- `config.json` : rien à migrer — un jeton absent des surcharges prend la valeur du
  préréglage ; une surcharge des nouveaux jetons est lue et réécrite comme les autres (test).
- `#8b92a3` = `texteAttenue` (« Texte atténué ») dans Sombre, `#a7adbb` = texte secondaire
  (test).
- Dérogation : `#![cfg_attr(not(test), allow(dead_code, unused_imports))]` (plus rien
  d'inconditionnel) ; le réexport inutilisé `AvertissementContraste` est retiré.
- Tests : +2 (surfaces D-019 et texte atténué, ancien `config.json`), liste figée et message
  de contraste mis à jour ; 78 dans `note36-app`.

## Journal
- 2026-12-14 Décisionnaire : créée d'après la revue de FR-025 (D-019).
- 2026-12-14 Dépile : livrée — jetons `fondEdition`, `fondColonne`, `fondRuban` (4 préréglages ×
  2 interfaces), 10 paires de contraste surveillées, ancien `config.json` compatible, dérogation
  `unused_imports` rendue conditionnelle ; 78 tests dans `note36-app`.
- 2026-12-14 Review : ACCEPTÉE — rejoué sur 0f21dbd (clippy -D warnings et cargo test --workspace verts). `fondEdition` / `fondColonne` / `fondRuban` aux valeurs de D-019 pour Sombre, persistés par clé (un ancien `config.json` prend le préréglage, testé), 10 paires de contraste sans avertissement sur les 4 × 2 préréglages, `#8b92a3` exposé en « texte atténué », dérogation rendue conditionnelle.
