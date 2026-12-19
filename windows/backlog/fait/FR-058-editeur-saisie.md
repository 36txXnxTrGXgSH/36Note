# FR-058 — Éditeur de page : saisie, blocs, annulation
- Priorité : P2
- Jalon : M3 · Crates : note36-app · Dépend de : FR-041, FR-057
- Taille : M

## Besoin
Écrire dans la page comme dans Word, en restant compatible bloc pour bloc avec Android.

## Critères d'acceptation
- [x] Saisie dans les paragraphes et listes, portions recalées à chaque frappe (FR-026).
- [x] Entrée : nouvel élément de liste, ou nouvelle ligne du paragraphe ; Entrée sur un élément vide
      termine la liste ; Retour arrière en début de bloc fusionne avec le précédent
      (`PageWord.fusionnerAvecPrecedent`) ; flèches passant d'un bloc à l'autre.
- [x] Sélection à travers plusieurs blocs ; couper / supprimer à travers les blocs (images et
      tableaux traversés supprimés seulement avec confirmation).
- [x] Annuler / rétablir (FR-041) ; enregistrement automatique et changements externes (mêmes
      règles que FR-039).
- [x] Tests au niveau du modèle pour chaque geste.

## Notes techniques
- Référence : `data/PageWord.kt`, `ui/editor/NoteEditorScreen.kt`.

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-19 Dépile : prise en charge (sur le widget EditeurPage de FR-057).
- 2026-12-19 Dépile : livrée, en revue, commit 9f78cdd.
  - Gestes (modèle `Edition` / `lignes::Document`, déjà partagés avec les notes rapides) :
    saisie avec portions recalées, Entrée (nouvel élément de liste, nouvelle ligne de
    paragraphe, élément vide → fin de liste), Retour arrière en début de bloc = fusion avec le
    précédent (`fusionnerAvecPrecedent`), flèches et sélection à travers les blocs, suppression
    entre blocs qui rejoint le reste, annuler / rétablir.
  - **Tableaux et images traversés** (vue complète seulement) : frappe, collage, Couper,
    Entrée, Tab, Retour arrière ou Suppr sur une sélection qui les prend ouvre « La sélection
    contient 1 tableau et 1 image : les supprimer aussi ? » ; Supprimer (Entrée) → retirés puis
    geste fait, une étape d'annulation ; Annuler (Échap) → rien. Cœur :
    `Document::retirer_atomique` ; `Edition::atomiques_pris`,
    `retirer_atomiques_de_selection`. Le mode rapide ne change pas (FR-038).
  - **Enregistrement** (règles de FR-039) : cœur `Operations::enregistrer_page` (même
    transaction que `enregistrer_note_rapide`, titre pris dans l'origine : un renommage
    d'ailleurs entre dans la fusion). `EditeurPage` : `a_ecrire` (400 ms de calme, 5 s après
    un échec, `presse` pour la fermeture) → `DemandeEcriture` exécutée par le propriétaire
    (fil d'écriture, ou `ecrire_sur_place`) → `reponse` (écrite / fusionnée affichée /
    conflit avec bandeau Recharger après confirmation – Garder la mienne / échec avec bandeau
    rouge) ; `changement_externe` recharge sans rien en attente, curseur borné ; `etat`,
    `non_ecrite` pour le point et la fermeture.
  - **À brancher par l'agent cœur** avec FR-055 : appeler `a_ecrire` / `reponse` (ou
    `ecrire_sur_place`) à chaque image, `changement_externe` sur la veille du magasin, et
    `non_ecrite` dans la décision de fermeture de la fenêtre (`fermeture::decider`). Le fil
    d'écriture des notes rapides (`onglets::ecrivain`) n'a pas encore de demande pour une
    page : à ajouter au branchement si l'écriture doit quitter le fil de l'interface.
  - Tests : cœur `retirer_une_ligne_atomique`, `page_enregistree_avec_son_titre` (titre non
    « propre » et liste en tête intacts, renommage d'ailleurs fusionné, conflit) ; page :
    saisie et portions, Entrée, fusion, flèches + sélection + annuler, confirmation (Échap,
    Suppr + Entrée, une annulation, rien en mode rapide), frappe sur une image prise,
    écriture à 400 ms et immédiate, changements d'ailleurs (rechargement, fusion, conflit →
    Garder la mienne / Recharger), échec puis nouvel essai à 5 s.
- 2026-12-19 Review : ACCEPTÉE — rejoué au commit d482fbe (fmt, clippy, tests du workspace verts). Gestes couverts par des tests du widget et du modèle (saisie et portions, Entrée dans les listes et paragraphes, fusion en début de bloc, flèches et sélection à travers les blocs, confirmation avant de retirer tableaux et images traversés — Échap ne change rien, une seule étape d'annulation, rien en mode rapide —, écriture à 400 ms, changements faits ailleurs, échec puis nouvel essai à 5 s) ; cœur : `Document::retirer_atomique` (la note garde au moins un paragraphe), `Operations::enregistrer_page` (mêmes règles que les notes rapides, titre pris dans l'origine : un renommage fait ailleurs entre dans la fusion). Le branchement dans la vue complète (`a_ecrire`/`reponse`, veille, `non_ecrite` à la fermeture, réécriture d'une note protégée ouverte par `preparer_ecriture`, D-040) reste à faire avec le dernier critère de FR-055, confié à un autre agent : jusque-là l'éditeur n'écrit rien dans l'application.
