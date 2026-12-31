# FR-147 — Effacer mots et tableaux d'un coup, sans confirmation
- Priorité : P1 · Jalon : 0.1.6 · Crates : note36-app · Taille : S

## Besoin (utilisateur, 2026-12-22, captures : sélection de mots et de tableaux, fenêtre « Supprimer »)
« Quand je sélectionne des mots et des tableaux en note rapide et que j'efface au clavier, ça
n'efface pas. Et quand j'efface dans la vue complète, arrête de me demander une confirmation. »

## Critères d'acceptation
- [x] Notes rapides : Retour arrière, Suppr ou la frappe sur une sélection qui prend des tableaux
      (ou des images, des blocs inconnus) les efface avec le texte, en une étape (Ctrl+Z rend tout).
- [x] Vue complète : plus de fenêtre « La sélection contient … : les supprimer aussi ? » ; même
      effacement direct, une étape d'annulation. « Supprimer » du clic droit fait de même.
- [x] Couper en note rapide n'emporte un tableau que si l'on peut le recoller : seule une image
      seule part avec Ctrl+X ; sinon Couper est refusé, rien n'est retiré ni copié, et un avis le dit
      (le presse-papiers n'y porte que du texte).
- [x] Ctrl+Maj+X (Barré) n'efface toujours rien.

## Journal
- 2026-12-22 Fait directement par le décisionnaire (pas d'agent, petite correction) : remplace
  FR-058 (confirmation) et la règle FR-038 « jamais effacé en mode rapide ». Fenêtre, champ
  `confirmation` et `message_suppression` retirés ; `supprimer_confirme` → `effacer_avec_atomiques`.
  Tests : `effacer_tableaux_et_images_sans_confirmation`,
  `effacer_une_selection_de_mots_et_de_tableau_en_note_rapide`, test FR-038 du TSV mis à jour.
  1633 tests, clippy propre.
