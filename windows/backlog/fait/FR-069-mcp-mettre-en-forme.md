# FR-069 — Connecteur MCP : `mettre_en_forme`
- Priorité : P2
- Jalon : M3 · Crates : note36-ia · Dépend de : FR-026, FR-049
- Taille : M

## Besoin
« `mettre_en_forme` (gras, italique, souligné, barré, couleur, surligneur, taille, alignement, sur
une plage ou un texte cherché) » (cahier § 4).

## Critères d'acceptation
- [x] Schéma : `{id, bloc?: string, cible: {texte: string, occurrence?: entier ≥ 1 | "toutes"} |
      {debut: entier, fin: entier}, attributs: {gras?, italique?, souligne?, barre?: bool, couleur?:
      0..28 | null, surligneur?: 0..28 | null, taille?: -2..3, taillePt?: valeur de TAILLES_POINTS |
      0, alignement?: "GAUCHE" | "CENTRE" | "DROITE" | "JUSTIFIE"}}`.
- [x] Positions `debut`/`fin` exprimées en caractères Unicode (documenté), converties en UTF-16.
- [x] Algèbre de FR-026 (même résultat qu'Android pour la même demande) ; `null` retire la couleur
      ou le surligneur ; cellules de tableau visées par `bloc` + `{ligne, colonne}`.
- [x] Texte introuvable → `isError` ; note protégée → refus ; journalisé.
- [x] `lire_note` en format `blocs` permet de vérifier le résultat (test d'intégration).
- [x] `docs/CONNECTEURS-IA.md` mis à jour.

## Notes de livraison
- Module `note36-ia::outils_mise_en_forme` (`lire_demande` → `Demande`, `appliquer_demande`
  pure) ; cœur : `Operations::modifier_contenu` (transformation des blocs en une transaction,
  essai à blanc d'abord : refus ou rien à faire → aucun fichier réécrit ; bornes, chiffrement,
  D-028) et `ErreurOperation::Demande` (refus de la transformation, message rendu tel quel).
- Le schéma reçoit aussi `cellule {ligne, colonne}` (depuis 0, avec `bloc`) pour les cellules ;
  le validateur n'ayant pas `oneOf`, `cible` a ses quatre champs facultatifs et la combinaison
  (`texte` [+ `occurrence`] ou `debut` + `fin`) est contrôlée par `lire_demande`.
- Choix : `occurrence` vaut 1 par défaut ; recherche exacte (majuscules comprises), sans
  chevauchement, dans l'ordre des blocs ; sans `bloc`, les cellules ne sont pas cherchées ; une
  plage exige `bloc` ; `taille` et `taillePt` s'excluent ; `alignement` « GAUCHE » retire la
  valeur (comme Android) et est refusé pour une cellule ; exposant et indice ne sont pas dans
  le schéma de la fiche.
- Attributs appliqués un à un par `styles::appliquer` (même algèbre qu'Android) ; test qui
  compare au résultat de l'algèbre appliquée à la main.

### Correction après revue (2026-12-19)
- `Operations::modifier_contenu` rend une `IssueContenu` : `RienAFaire`, `Inchange(r)` (blocs
  identiques après la transformation), `Ecrit(r, modification)`. Plus d'essai à blanc : une
  seule évaluation dans la transaction ; les sorties sans écriture passent par une erreur
  interne (`Interruption`) puisque `Magasin::modifier` réécrit dès que la fonction rend `Ok`
  (plus de course lecture / transaction). `remplacer_texte` passe par lui (« a » remplacé par
  « a » : compté, rien d'écrit).
- `mettre_en_forme` : demande déjà satisfaite → succès `inchange: true`, ni écriture, ni
  `updatedAt` avancé, ni journal. Sans `bloc`, seuls paragraphes et listes sont parcourus ; un
  `bloc` image ou de type inconnu est refusé (sauf avec `cellule` pour un tableau).
- Tests : `demande_sans_effet_rien_d_ecrit_ni_journalise` (octets de `36note.json`, `updatedAt`,
  journal, gras / couleur nulle / alignement déjà en place, image et bloc inconnu) ; cœur :
  `modifier_le_contenu_par_une_transformation` (Inchange, RienAFaire), remplacement par
  lui-même.

## Retour de revue
Rejoué le 2026-12-19 sur 8c2d445 (worktree propre) : fmt, clippy -D warnings et tests verts.
Sécurité des notes protégées correcte (refus avant toute lecture, `Verrouille` dans la
transaction, D-028 sur l'état final, journal en forme stockée), conversion caractères → UTF-16
juste, algèbre de FR-026 appliquée attribut par attribut. Mais :

1. **Demande sans effet : fichier réécrit, `updatedAt` avancé, entrée au journal** (gravité
   haute pour la consigne « aucun fichier réécrit sur refus ou demande sans effet », et pour la
   synchronisation : la note paraît modifiée sur le PC, d'où copies inutiles ou conflits avec le
   téléphone). `appliquer_demande` rend toujours `Some`, donc la voie « rien à faire » de
   `Operations::modifier_contenu` n'est jamais prise, contrairement à ce qu'annoncent la fiche
   et la doc du module.
   - Scénario (vérifié par une sonde dans un worktree jetable) : `mettre_en_forme {id, cible:
     {texte: "Intro"}, attributs: {gras: true}}` deux fois de suite → au second appel les blocs
     sont identiques mais `36note.json` est réécrit, `updatedAt` change et `ia-journal.jsonl`
     reçoit une ligne avant == après. Même chose pour un alignement déjà posé, un `couleur: null`
     sans couleur, etc.
   - Correction attendue, **centrale** (elle corrige aussi `modifier_cellule` de FR-070) : dans
     `Operations::modifier_contenu`, comparer les blocs avant / après la transformation et
     traiter « identiques » comme `Ok(None)` (aucune écriture), à l'essai à blanc **et** dans la
     transaction. Dans la transaction, `Magasin::modifier` réécrit le fichier dès que la
     fermeture rend `Ok` : `Ok(None)` y réécrit donc quand même (course entre l'essai à blanc et
     le verrou) — sortir par une erreur interne dédiée (convertie en `Ok(None)` par
     `modifier_contenu`) ou une variante de `modifier` qui n'écrit pas. Côté outil, `None` → succès
     sans journal (`portions` à 0, `modifie` inchangé, ou un message « rien à changer »), pas une
     erreur interne comme aujourd'hui (`ok_or_else(|| interne(...))`).
   - Tests attendus : demande déjà satisfaite → octets de `36note.json` identiques, `updatedAt`
     inchangé, journal inchangé, réponse non `isError` ; test du cœur sur `modifier_contenu`
     avec une transformation qui ne change rien.

Mineurs :
- Sans `bloc`, la recherche parcourt aussi le texte des blocs IMAGE et des blocs de type inconnu
  (`Zone::Bloc` pour tous les blocs) : poser des portions dans un bloc d'une version plus récente
  est risqué ; limiter aux paragraphes, puces et numéros (et légendes si c'est voulu, à
  documenter). Même remarque pour une plage ou un alignement visant un tel bloc par `bloc`.

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-18 Dépile : livrée — `mettre_en_forme` (texte ou plage en caractères, cellules, couleur et surligneur retirables, alignement), `Operations::modifier_contenu`, 5 tests + 1 du cœur, commit 61d3291.
- 2026-12-19 Review : REFUSÉE — une demande sans effet réécrit 36note.json, avance updatedAt et journalise (appliquer_demande rend toujours Some) ; correction centrale dans Operations::modifier_contenu (voir Retour de revue).
- 2026-12-19 Dépile : corrigée — `IssueContenu` dans `modifier_contenu` (rien d'écrit si blocs identiques, aussi dans la transaction), blocs image et inconnus exclus, 1 test + 2 du cœur, commit 1b23a5c.
- 2026-12-19 Review : ACCEPTÉE — rejoué à bbb801c (worktree propre) : fmt, clippy -D warnings, cargo test --workspace verts. Retour de revue traité au centre : `Operations::modifier_contenu` rend `IssueContenu`, une seule évaluation sous le verrou, blocs identiques → sortie par `Err(Interruption)` donc aucun fichier réécrit ni `updatedAt` avancé (vérifié : `Magasin::modifier` n'écrit que sur `Ok`) ; `mettre_en_forme` répond `inchange: true` sans journal (test `demande_sans_effet_rien_d_ecrit_ni_journalise` : octets du fichier, `updatedAt`, journal) ; `remplacer_texte` passe par la même voie ; mineur traité (paragraphes et listes seulement, image et bloc inconnu refusés).
