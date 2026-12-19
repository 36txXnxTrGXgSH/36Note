# FR-112 — [Android] Images posées avec la mutation ; accord partiel si un élément est trop gros
- Priorité : P1 · Jalon : M4 · Crates : Android (SyncApi), note36-sync · Dépend de : FR-083, FR-107
- Taille : S · Livraison Android unique (D-022)

## Besoin (revue 6 de FR-083/107)
`SyncApi.poserImages` pose les images après la mutation : si l'écriture d'une image échoue ou si
l'appli s'arrête entre les deux, la note du téléphone reste sans image et le PC ne la renvoie
jamais (notes identiques ensuite).

## Critères d'acceptation
- [x] Android, comme le PC (FR-107) : images nouvelles écrites **avant/avec** la mutation, effacées
      si l'élément est refusé ou si la mutation échoue ; remplacements après la mutation.
- [x] Test : échec simulé d'écriture d'image → ni note ni image ; la synchro suivante apporte les deux.
- [x] PC : un élément refusé « trop volumineux » n'empêche pas d'enregistrer l'accord des autres
      (`enregistrer_accord_partiel`) ; test.
- [x] Un conflit modifié pendant la revue n'est compté qu'une fois (écran et bilan de fond).

## Notes de livraison
- Android (`web/SyncApi.kt`) : `poserNouvelles` écrit **avant** la mutation, par écriture
  atomique (`ImageStore.remplacerChiffre`), les images reçues absentes du téléphone et citées
  par un élément à écrire. Une image qui ne s'écrit pas : 500 pour elle, et les éléments qui la
  citent sont retirés de la mutation et refusés (500, « réessayez ») — ni note sans image, ni
  image sans note ; le PC, qui compte tout statut autre que 200 comme un refus, les renvoie à la
  synchro suivante. Après la mutation : images nouvelles dont aucun élément n'a été accepté
  effacées (409 « citée par aucun élément écrit ») ; mutation en exception : effacées aussi.
  Remplacements (image déjà présente) inchangés, après la mutation (`poserImages`). Seules sont
  effacées les images qu'aucun élément du dépôt ne cite.
- Tests Android (`SyncPontTest`) : échec d'écriture simulé (dossier des images remplacé par un
  fichier) → note refusée, image absente, l'élément voisin sans image écrit ; la même requête
  rejouée apporte la note et l'image. Création refusée (409) avec image nouvelle → fichier
  retiré. Changelog 1.26 : une ligne « Corrigé ».
- PC : `Retour::non_envoyes` (note36-sync) marque les éléments refusés **avant envoi** (trop
  volumineux) ; `synchro::appliquer` enregistre l'accord partiel quand tous les refus sont de
  ce genre (leur accord précédent reste dans `conserves`). Un 409 garde le registre tel quel,
  même mêlé à un trop volumineux. Tests : le test D-037 du découpage vérifie désormais l'accord
  des 7 autres et que seule « enorme » reste à envoyer ; nouveau test trop gros + 409.
- Ajouts demandés au journal (même livraison Android) :
  - `docs/API-AUTOMATISATION.md` : règles 1-2 attribuées à `WebRouter`, 3-4 à `WebApi.ecriture`
    (`WebRouter.appairer` pour l'appairage, `SyncApi` pour la synchro), 5 à chaque adresse.
  - `/api/remplacer` (et le « Remplacer tout » de la vue Word, même fonction) en une passe :
    `PageWord.remplacerDansTexte` construit le texte dans un `StringBuilder` ; les portions
    suivent chaque occurrence par `TextStyles.remapPar`, le calcul de `remap` sans recopier les
    textes (préfixe et suffixe déjà connus communs) — résultat identique à l'ancien, vérifié
    contre lui sur 280 cas (textes, remplacements plus courts, plus longs, vides, identiques,
    accents, portions variées) ; 200 000 caractères et 25 000 occurrences en moins de 2 s
    (l'ancien calcul y passait des dizaines de secondes).
- Comptage : à l'écran (`execution::appliquer`), les « modifiés pendant la revue » de
  l'application et des résolutions sont réunis en un ensemble ; en tâche de fond
  (`fond::passer`), un modifié déjà compté comme conflit par le plan n'est pas ajouté une
  seconde fois. Deux tests (écran, fond avec saisie simulée pendant le passage).

## Journal
- 2026-12-19 Décisionnaire : créée d'après la revue 6 ; option « Android pose avec la mutation »
  retenue (symétrie avec le PC).
- 2026-12-19 Décisionnaire : à glisser dans la même livraison — API-AUTOMATISATION.md attribue à tort les règles 3 à 5 à `WebRouter` (c'est `WebApi.ecriture`) ; `/api/remplacer` en une passe (StringBuilder) pour les longs textes.
- 2026-12-19 Dépile : prise en charge (avant FR-092, à la demande du décisionnaire).
- 2026-12-19 Dépile : livré en revue — Android commit dc716b2, Windows commit 9b52779.
- 2026-12-19 Review : ACCEPTÉE — rejoué : Windows au commit e5c5a2b (fmt, clippy, tests verts) ; Android au commit dc716b2 dans un worktree (`testDebugUnitTest --offline --rerun` : 380 tests, 0 échec). Vérifié : `poserNouvelles` écrit les images nouvelles avant la mutation (écriture atomique) ; un échec retire de la mutation les éléments qui les citent (500, compté comme refus par le PC qui n'enregistre alors pas le registre et renvoie à la synchro suivante) ; images d'un élément refusé (409) effacées aussitôt, et seulement celles qu'aucun élément du dépôt ne cite ; remplacements inchangés après la mutation. PC : `Retour::non_envoyes` → `enregistrer_accord_partiel` quand tous les refus sont « trop volumineux » (accord précédent gardé dans `conserves`, registre inchangé si un 409 s'y mêle) ; conflit modifié pendant la revue compté une fois (écran : ensemble ; fond : filtre sur `Action::Conflit`) ; tests pour chacun. `/api/remplacer` en une passe vérifié contre l'ancien calcul (280 cas) ; doc API-AUTOMATISATION corrigée ; Changelog 1.26 complété. Réserve mineure : le chemin « mutation en exception → images nouvelles effacées » n'a pas de test (trois lignes, au pire une image orpheline sur le téléphone, aucune perte).
