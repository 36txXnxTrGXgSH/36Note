# FR-068 — Barre d'état de la vue complète
- Priorité : P2
- Jalon : M3 · Crates : note36-app · Dépend de : FR-055, FR-058
- Taille : S

## Besoin
« Barre d'état : portefeuille, nombre de sections et de pages, dernière synchro, mots » (cahier
§ 1.1).

## Critères d'acceptation
- [x] 28 px : « Portefeuille « Travail » · 4 sections · 27 pages » à gauche ; « Dernière synchro :
      … » (« Aucune synchronisation » jusqu'en M4) et « 142 mots » à droite.
- [x] Compte de mots de la page : texte des blocs et cellules, mots séparés par les espaces et la
      ponctuation Unicode, une apostrophe ou un trait d'union entre deux lettres ne coupant pas
      (« l'été » = 1 mot, « porte-monnaie » = 1 mot, comme Word) ; mis à jour à la frappe.
- [x] Tests des fonctions de comptage.

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-19 Dépile (vue complète) : prise en charge.
- 2026-12-19 Dépile (vue complète) : livré, en revue.
  - `vue_complete::etat` : barre de 28 px sur toute la largeur ; « Portefeuille « Travail » · 2 sections · 27 pages » (singulier à 0 et 1 ; pages au nom visible seulement, rien sous un coffre fermé) ; à droite « Dernière synchro : téléphone 09:40 · … » (`Synchronisation::dernieres_synchros`, relu à chaque image par `app.rs`) ou « Aucune synchronisation » sans source, puis « 142 mots ».
  - `compter_mots` : lettres et chiffres de toutes les écritures, accents combinants gardés, apostrophe (' ’) et trait d'union (- ‐ ‑) entre deux lettres ou chiffres ne coupent pas ; émojis seuls non comptés. `mots_de_la_page` : blocs et cellules. Recalcul seulement quand la génération de l'édition change (à la frappe), page verrouillée : pas de compte.
  - Tests : `etat::tests::{mots_comme_word, mots_des_blocs_et_des_cellules, singulier_et_pluriel}`, `tests_organisation::barre_d_etat_et_mots_a_la_frappe` (texte réellement dessiné, compte mis à jour après une frappe).
  - Vérifications : fmt, clippy `-D warnings`, `cargo test --workspace` verts.
- 2026-12-19 Review : ACCEPTÉE (commit 573892b, rejoué à a947b7e, tout vert) — barre de 28 px, texte réellement dessiné et compte mis à jour à la frappe (test), pages sous un coffre fermé non comptées, page verrouillée sans compte ; `compter_mots` testé (apostrophes, traits d'union, accents combinants, écritures non latines, émojis) ; `dernieres_synchros` lu en mémoire (aucun disque sur le fil d'interface). Remarque : le repli « Aucune synchronisation » repose sur la forme du texte (`ends_with(':')`) ; une méthode « aucune source » serait plus sûre.
