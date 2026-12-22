# FR-148 — Tableaux : Entrée, curseur à droite, effacer ou vider des lignes
- Priorité : P1 · Jalon : 0.1.6 · Crates : note36-app · Taille : M

## Besoin (utilisateur, 2026-12-22, capture : tableaux en fin de page)
« Je ne peux pas me placer sous un tableau, ni avec Entrée dans la dernière cellule, ni avec un
curseur à droite du tableau. » Fonctions classiques demandées :
- Entrée dans une cellule de la dernière colonne (pas forcément la dernière ligne) : une ligne
  ajoutée juste dessous, curseur dans sa première cellule ;
- un curseur hors du tableau, à sa droite : Entrée y revient à la ligne sous le tableau ;
- toute une ligne choisie + Retour arrière : la ligne est supprimée ;
- toute une ligne choisie + Suppr : le texte de chaque cellule est effacé.

## Critères d'acceptation
- [x] Entrée, dernière colonne : `inserer_ligne(l + 1)` (mises en forme et images décalées),
      saisie en (l + 1, 0) ; autres colonnes : la cellule du dessous, inchangé.
- [x] Curseur à droite du tableau : clic à droite du tableau (à sa hauteur), ou → au bout du
      texte de la dernière cellule. Barre dessinée à droite de la dernière rangée. Entrée ou la
      frappe ouvrent un paragraphe sous le tableau (une étape d'annulation) ; ← / ↑ : dernière
      cellule ; → / ↓ / Échap : ligne suivante ; Retour arrière : choisit le tableau entier.
- [x] Sortie sous le tableau (Échap, ↓ ou Entrée de la dernière ligne) quand rien n'est dessous
      (fin de note, ou une image juste après) : un paragraphe s'ouvre au lieu de rester bloqué.
- [x] Cellules choisies + Retour arrière : lignes entières supprimées, colonnes entières aussi,
      tableau entier supprimé s'il est tout pris ; autre sélection : vidée comme avec Suppr.
- [x] Suppr : vide le texte des cellules choisies (inchangé).

## Journal
- 2026-12-22 Fait directement par le décisionnaire (pas d'agent). `Suite::Droite`,
  `Redaction::apres_tableau`, `touche_apres_tableau`, `supprimer_rangees_choisies`,
  `Edition::ouvrir_paragraphe_apres` / `supprimer_tableau`. Tests :
  `entree_derniere_colonne_insere_une_ligne_et_echap_sort_dessous`, `curseur_a_droite_du_tableau`,
  `retour_arriere_supprime_les_lignes_choisies_et_suppr_les_vide`, `suivante` mis à jour.
  1636 tests, clippy propre. Le dessin du curseur à droite n'est pas couvert par un test.
