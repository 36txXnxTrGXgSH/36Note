# FR-055 — Vue complète : colonne des pages et sous-pages, recherche dans le portefeuille
- Priorité : P2
- Jalon : M3 · Crates : note36-app · Dépend de : FR-012, FR-054
- Taille : M

## Besoin
Colonne des pages et sous-pages (indentées), recherche dans le portefeuille (cahier § 1.1).

## Critères d'acceptation
- [x] Colonne de 230 à 260 px : champ « Rechercher dans <portefeuille>… » (FR-012 limité au
      portefeuille ; résultats à la place de la liste ; Échap efface) ; pages avec titre (gras si
      active) et date relative (« Aujourd'hui 09:42 », « Hier », nom du jour, date).
- [x] Sous-pages indentées de 16 px par niveau.
- [x] « + Nouvelle page » ; menu contextuel : nouvelle sous-page, faire une sous-page / promouvoir
      (aussi Tab / Maj+Tab sur la page choisie), renommer, déplacer vers…, supprimer (corbeille).
- [x] Glisser-déposer : réordonner, ou déposer sur un onglet de section pour déplacer.
- [x] Notes protégées verrouillées : titre et cadenas ; contenu d'une section verrouillée masqué
      (« Section protégée — Déverrouiller »).

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-19 Dépile : livrée avec FR-053 (`vue_complete/pages.rs`, `selection.rs`) — colonne
  `fondColonne` 230–260 points ; « Rechercher dans <portefeuille>… » (`recherche::rechercher`
  limité aux pages du portefeuille, « Non classées » comprise ; résultats à la place de la
  liste ; Échap efface ; un résultat d'une autre section l'ouvre) ; titre (gras si active) et
  date relative (`selection::date_relative` : « Aujourd'hui 09:42 », « Hier », nom du jour sur
  la semaine écoulée, sinon jj/mm/aaaa, dans le fuseau d'Europe centrale) ; sous-pages et
  contenu des groupes en retrait de 16 points par niveau, groupes repliables (triangle dessiné :
  la police n'a ni ▸ ni ▾). « + Nouvelle page » et menu contextuel : Nouvelle sous-page (créée
  dans le dossier de sa mère puis rattachée), Faire une sous-page (Tab) — de la sœur juste
  au-dessus —, Promouvoir (Maj+Tab), Renommer…, Déplacer vers ▸ portefeuille ▸ section (une page
  emmène ses sous-pages), Supprimer… (corbeille). Glisser-déposer : entre sœurs → positions ;
  sur un onglet de section → déplacement. Page fermée à clé : titre + cadenas ; section fermée :
  « Section protégée » et « Déverrouiller » grisé « Bientôt disponible » jusqu'à FR-066 (le
  trousseau de la vue est encore vide : tout élément protégé est fermé).
- 2026-12-19 Décisionnaire : reprendre ici le dernier critère de FR-057 (capture de l'éditeur de page comparée à celle du téléphone sur le document des vecteurs) ; une note protégée ouverte doit être réécrite par `preparer_ecriture` (D-040).
- 2026-12-19 Review : ACCEPTÉE (commit 4f63f45, rejoué au commit d482fbe, tout vert) — recherche limitée au portefeuille (test), Échap efface, dates relatives (test), retrait de 16 points, « + Nouvelle page », sous-page / promotion (Tab, Maj+Tab, test), Déplacer vers (une page emmène ses deux niveaux de sous-pages, trois niveaux au plus dans `arborescence`), glisser-déposer (test de `reordonner`), page fermée : titre + cadenas, section fermée masquée. Déplacement vers un coffre fermé refusé par le cœur (`Operations::deplacer` → `CibleVerrouillee`). Dernier critère (capture de l'éditeur comparée au téléphone, branchement de FR-057/058 avec `preparer_ecriture`, D-040) confié à un autre agent par le décisionnaire : non bloquant ici. Remarque : `deplacer` d'une page et de ses sous-pages se fait en plusieurs transactions ; une panne au milieu laisse des sous-pages dans l'ancien dossier (rien de perdu).
- 2026-12-19 Dépile (vue complète) : éditeur de page branché dans la vue complète (commits 5843f02 puis « Vue complète : images de la page… »). Capture faite dans l'application de développement lancée sur un dossier temporaire (`NOTE36_DONNEES`) rempli avec `tests/vecteurs/android/document.json` (36note.json = `note36Texte`, images/*.img), sans téléphone : section « Recettes », page « Gâteau de démonstration » ouverte dans l'éditeur avec le ruban actif ; titre et ligne de dates, portions (barré, italique, couleurs, surligné, exposant, tailles), paragraphes centré / à droite / justifié, puces, liste numérotée, tableau avec ligne d'en-tête et cellule mise en forme, bloc image avec légende ; onglets « Recettes », « Zèbre (coffre) », « Sans section » ; « Synchroniser » grisé. À signaler à l'agent rédaction : un fragment de légende (« …chantillon de … ») est dessiné coupé à gauche de la marge de la page, au-dessus de l'image ; l'image elle-même apparaît comme un rectangle sombre (contenu du vecteur non vérifié à l'œil).
