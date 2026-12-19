# FR-042 — Rechercher, remplacer, atteindre la ligne
- Priorité : P1
- Jalon : M2 · Crates : note36-app · Dépend de : FR-012, FR-032
- Taille : S

## Besoin
Les fonctions de recherche attendues d'un Notepad++ au quotidien.

## Critères d'acceptation
- [x] Ctrl+F : barre compacte en haut à droite de la zone ; occurrences surlignées ; F3 / Maj+F3 ;
      compteur « 3 / 12 » ; options « Respecter la casse », « Ignorer les accents » (cochée par
      défaut), « Mot entier ».
- [x] Ctrl+H : remplacer / tout remplacer, en une étape d'annulation ; portions recalées ; cellules
      de tableau comprises (`PageWord.remplacerTout`, `compter`).
- [x] Ctrl+G : atteindre la ligne n (bornée).
- [x] Les lignes atomiques image ne sont ni cherchées ni modifiées.
- [x] Recherche dans toutes les notes rapides depuis la liste ▾ (FR-030) par FR-012.
- [x] Tests au niveau du modèle pour remplacer (portions, casse, accents).

## Retour de revue
Rejoué sur 3716299 (+ fe89961 pour le test de la liste ▾) : fmt, clippy -D warnings et tests du
workspace verts. Tous les critères sont couverts (barre Ctrl+F / Ctrl+H, compteur, F3 / Maj+F3,
trois options, « Tout remplacer » en une étape d'annulation avec cellules de tableau, images
intactes, Ctrl+G par FR-108, liste ▾ par FR-012 testée) ; cette partie n'est pas à refaire.
Un seul défaut, mais il altère le texte de l'utilisateur :
- **Remplacement qui déborde d'une ligature** (`note36-core/src/remplacement.rs`,
  `occurrences`, calcul de `a` / `b`) : avec « Ignorer les accents » (coché par défaut), une
  requête qui ne couvre qu'une partie du repli d'un caractère est étendue au caractère entier.
  Scénario vérifié : texte « œuvre », chercher « e », remplacer par « é », Tout remplacer →
  « éuvré » (2 remplacements : le « œ » est devenu « é », le « o » a disparu) ; chercher « o »,
  remplacer par « 0 » → « 0uvre ». Même risque pour tout caractère que `replier` développe
  (« æ », « ß »…). Attendu : une occurrence dont le début ou la fin tombe au milieu du repli
  d'un seul caractère d'origine n'est pas retenue (ni comptée, ni surlignée, ni remplacée) ;
  « oe » et « œ » continuent de se trouver l'un l'autre. Test : ces deux scénarios, texte
  inchangé et compteur à 0.

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-19 Dépile : prise en charge (Ctrl+G déjà livré par FR-108).
- 2026-12-19 Dépile : livrée, en revue, commit 0aedfa4 (sauf la recherche dans toutes les notes depuis la liste ▾).
  - Cœur : `note36_core::remplacement` (`Options` — accents ignorés par défaut —,
    `occurrences`, `remplacer_texte`, `compter`, `remplacer_tout`) ; images et blocs inconnus ni
    cherchés ni modifiés ; cellules de tableau comprises, leurs couleurs gardées.
  - Zone : barre `redaction/recherche.rs` (Ctrl+F, Ctrl+H, compteur, ▲ ▼ ✕, trois options,
    « Remplacer », « Tout remplacer » avec bilan), F3 / Maj+F3 en boucle, Entrée / Maj+Entrée
    dans le champ, Échap ; occurrences du texte surlignées ; sélection d'une ligne reprise
    comme recherche. Menus : Rechercher / Remplacer livrés (`menus.rs`, mes lignes par index
    privé). Ctrl+G : livré par FR-108.
  - Limite : les occurrences dans les cellules de tableau sont comptées à part (« (+2 dans les
    tableaux) ») et remplacées par « Tout remplacer », mais ni surlignées ni parcourues par F3.
  - **Non fait ici** : recherche dans toutes les notes rapides depuis la liste ▾ (FR-030) —
    liste et onglets de l'agent application ; `note36_core::recherche::rechercher` (FR-012)
    est prêt pour elle.
  - Tests : modèle (casse, accents, NFD, ligatures, mot entier, sans chevauchement ; portions
    héritées et décalées, UTF-16 avec émoji, remplacement vide ; note entière avec liste,
    tableau coloré et légende d'image intacte) ; zone (Ctrl+F, compteur, surlignage, Entrée,
    F3 / Maj+F3 en boucle, options, Échap ; Remplacer, Tout remplacer avec cellule et bilan,
    une seule annulation) ; compteur.
- 2026-12-19 Dépile (application) : recherche dans toutes les notes rapides depuis la liste ▾ —
  déjà branchée sur `note36_core::recherche::rechercher` (FR-012) par la liste FR-030
  (`SessionRapide::rafraichir`) ; test ajouté, commit fe89961 : contenu d'une note libre trouvé,
  note protégée fermée trouvée par son titre seulement, son contenu une fois déverrouillée.
- 2026-12-19 Review : REFUSÉE — une occurrence partielle d'une ligature (« e » ou « o » dans « œ ») remplace le caractère entier (« œuvre » → « éuvré ») ; tout le reste conforme, à garder.
- 2026-12-19 Dépile : reprise pour le retour de revue (ligature).
- 2026-12-19 Dépile : retour de revue corrigé, en revue, commit d6c4217.
  - `remplacement::occurrences` : une occurrence n'est retenue que si elle commence au début
    et finit à la fin du repli d'un caractère d'origine ; un caractère qui se replie en
    plusieurs lettres (œ, æ, ß → « ss ») ne correspond que si toutes ses lettres sont dans le
    motif. Plus d'extension de borne : rien n'est compté, surligné ni remplacé à moitié (la
    zone et « Tout remplacer » passent par cette seule fonction).
  - Scénarios de la revue : « œuvre », « e » → « é » donne « œuvré » (1 remplacement : le
    « e » final, le « œ » intact) ; « o » → « 0 » : 0 occurrence, texte inchangé. « oe » et
    « œ » se trouvent toujours l'un l'autre ; « e » + U+0301 est couvert en entier par « e ».
  - Tests : `une_partie_de_ligature_n_est_pas_une_occurrence` (œ, Œ avec casse respectée, æ,
    ß, accent combinant, remplacer_texte) et `ligature_dans_une_cellule_et_mise_en_forme_heritee`
    (paragraphe et cellules de tableau, portions intactes, couleur de cellule et gras hérités).
- 2026-12-19 Review : ACCEPTÉE — reprise d6c4217 rejouée sur 6fc6fe6 (fmt, clippy -D warnings, tests `remplacement` et `redaction` verts ; le reste de la suite était vert sur 41aca15). La condition `entiere` exige que l'occurrence commence au début du repli d'un caractère et finisse à sa fin : « œuvre », « e » → « é » ne touche plus que le « e » final, « o » ne trouve rien, « oe » / « œ » et « ss » / « ß » se trouvent toujours entiers, un accent combinant suit sa lettre ; même fonction pour le compteur, le surlignage et « Tout remplacer », cellules comprises. Le retour de revue est soldé.
