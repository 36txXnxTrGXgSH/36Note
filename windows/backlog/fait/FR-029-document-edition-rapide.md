# FR-029 — Document d'édition des notes rapides (projection blocs ↔ lignes)
- Priorité : P1
- Jalon : M2 · Crates : note36-core · Dépend de : FR-001, FR-026
- Taille : M

## Besoin
Le mode rapide édite une suite de lignes façon Bloc-notes, alors que la note est une liste de blocs
Android. Il faut une projection exacte, sans perte, testable hors de l'interface.

## Critères d'acceptation
- [x] `Document::depuis_blocs(blocs)` : chaque bloc TEXT donne ses lignes (texte coupé sur `\n`) ;
      BULLET et NUMBERED donnent une ligne par élément, marquée « puce » ou « numéro » (le préfixe
      n'est pas dans le texte) ; TABLE, IMAGE et tout bloc de type inconnu donnent **une** ligne
      atomique. (Maquette : ligne 1 titre, lignes 2 à 6 puces, ligne 11 tableau.)
- [x] `Document::vers_blocs()` sans modification redonne des blocs **identiques** (ids, portions,
      tableaux, images, `alignement`, `extra`) — test sur `tests/vecteurs/android/document.json`.
- [x] Conversions de position (ligne, colonne en caractères) ↔ (id de bloc, indice UTF-16), testées
      avec émojis et accents.
- [x] Opérations : insérer du texte, supprimer une plage (sur plusieurs lignes et blocs), Entrée
      (nouvelle ligne dans le bloc ; dans une liste, nouvel élément ; Entrée sur un élément vide
      termine la liste par un bloc TEXT), Retour arrière en début de bloc (fusion avec le
      précédent, comme `PageWord.fusionnerAvecPrecedent`), basculer en liste les lignes choisies
      (`PageWord.basculerListe`). Les portions du bloc touché sont recalées (FR-026), les autres
      blocs ne changent pas (test).
- [x] Une ligne atomique n'est jamais modifiée ni supprimée par une suppression de plage qui la
      traverse (DÉCIDÉ : images et contenus non pris en charge restent intacts) — test.
- [x] Niveau de titre (proposition, voir Question) : T1 = gras + 20 pt, T2 = gras + 16 pt, T3 = gras
      + 14 pt, posés par une portion couvrant tout le bloc ; `niveau_titre(bloc)` les reconnaît ;
      `definir_niveau_titre(ligne, niveau)` isole la ligne dans son propre bloc TEXT.
- [x] Mesure notée au journal : insertion d'un caractère dans une note de 5 000 lignes < 2 ms.

## Notes techniques
- Références : `data/PageWord.kt` (`lignes`, `assembler`, `couper`, `basculerListe`,
  `fusionnerAvecPrecedent`, `premiersNumeros`), `data/TextStyles.kt`.
- Numérotation continue entre listes numérotées successives : `PageWord.premiersNumeros`.

## Question au décisionnaire
Le modèle Android n'a pas de « niveau de titre ». Proposition : gras + taille en points sur tout le
bloc (lisible tel quel sur Android et dans la vue Word du navigateur). À confirmer, ainsi que les
tailles 20/16/14 pt.

## Réalisation (Dépile)
- Module `crates/note36-core/src/lignes.rs` (+ `lignes/tests.rs`, 32 tests) et
  `styles::decaler` (+ 1 test) : décalage des portions pour une modification connue, cœur
  partagé avec `recaler`.
- Niveaux de titre : la question est tranchée par D-002 (gras + 20 / 16 / 14 pt sur tout le
  paragraphe) ; c'est ce qui est codé.
- Choix d'édition à valider en revue :
  - taper sur une ligne atomique (tableau, image) crée un paragraphe juste après elle ; Entrée
    aussi ;
  - une suppression d'un paragraphe à un autre recolle les deux bouts (comme Word) sauf si une
    ligne atomique les sépare ; les paragraphes entièrement couverts disparaissent, les lignes
    atomiques restent ;
  - Retour arrière efface un caractère (`char`, pas une graphie composée) ;
  - `basculer_liste` sur plusieurs blocs applique la règle d'Android bloc par bloc ;
  - un titre posé sur un élément de liste sort la ligne de la liste (bloc `TEXT` à part).
- La moitié d'un bloc coupé reçoit un nouvel id, le type et l'alignement, mais pas les champs
  inconnus `extra` (comme `couper` d'Android, qui n'en a pas) : ils restent sur la première
  moitié.
- La ligne de titre de la note (`Item.title`, D-001) n'est pas dans le document : il ne
  projette que les blocs.

## Retour de revue (2026-12-13)
Contenu jugé : `crates/note36-core/src/lignes.rs`, `lignes/tests.rs`, `styles::decaler` (+ son
test), arrivés par le commit 5706d2d ; l'incident de commit n'est pas un motif de refus. La
projection, l'identité de `vers_blocs` sur `document.json`, les conversions de positions
(émojis, accents), l'insertion rapide (mesure tenue), Entrée dans une liste, Retour arrière
(`fusionnerAvecPrecedent`) et l'intangibilité des lignes atomiques sont bons. Constats vérifiés
par des tests de revue (ajoutés puis retirés) :

1. **Suppression d'une plage qui finit dans une liste : la liste perd ses puces.**
   `Document::supprimer` (`lignes.rs`, appel final à `fusionner_suivant(ia)`) recolle **tout**
   le reste du dernier bloc au premier. Paragraphe « début » + puces « un / deux / trois »,
   suppression de (0,3) à (1,1) → `["débn", "deux", "trois"]`, **trois lignes `Texte`** : « deux »
   et « trois » ne sont plus des puces. Même chose à l'inverse (d'une liste vers un paragraphe
   de plusieurs lignes : les lignes suivantes deviennent des puces). Attendu (Word) : seule la
   **ligne** où finit la suppression rejoint le premier bloc ; le reste du dernier bloc reste un
   bloc à part, de son genre (couper le dernier bloc après sa première ligne avant de fusionner).
   Test : les deux sens, genres et textes vérifiés.
2. **`basculer_liste` sur plusieurs blocs inverse chaque bloc.** Paragraphe « a » + puce « b »,
   puces sur les deux lignes → `[Puce, Texte]` : « b » perd sa puce. La règle d'Android ne
   porte que sur **un** bloc (`basculerListe(blocId, …)`) ; pour plusieurs, décision de revue :
   **règle de Word** — si toutes les lignes non atomiques visées sont déjà du genre demandé, elles
   redeviennent du texte ; sinon toutes prennent ce genre (lignes de texte isolées en bloc de
   liste, liste de l'autre genre convertie en entier comme sur Android, liste du même genre
   inchangée). Le cas d'un seul bloc garde exactement la règle d'Android. Test.
3. **« Normal » (niveau `None`) sur une ligne qui n'est pas un titre la dénature.**
   `isoler_titre` coupe le bloc, force `TEXT` et retire **tout** gras de la ligne, même quand
   elle n'avait pas de niveau : un élément de liste « un **mot** » sort de la liste et perd son
   gras. Attendu : `definir_niveau_titre(l, None)` ne change rien si `niveau_titre` de la ligne
   (isolée) est déjà `None` ; retirer un vrai titre garde le reste tel quel. Test.
4. **Entrée après un titre prolonge le titre.** Titre T1 « Titre », Entrée en fin de ligne puis
   « corps » → un seul bloc « Titre\ncorps », toujours T1 (le corps est en gras 20 pt). D-002
   définit le titre comme un paragraphe ; décision de revue : Entrée dans un bloc reconnu
   comme titre **coupe le bloc** ; en fin de ligne, la nouvelle ligne est un paragraphe `TEXT`
   **sans portion** (comme Word) ; au milieu, les deux moitiés restent des titres du même niveau.
   Test.

Décisions sur les « choix à valider » :
- Taper ou Entrée sur une ligne atomique → paragraphe juste après : **validé** (même règle que
  `PageWord.insererSousLeCurseur`). Manque, non bloquant ici : aucun moyen de créer un paragraphe
  **avant** un tableau ou une image placé en tête de note ; prévoir une opération (par exemple
  `inserer_paragraphe_avant(ligne)`) pour Entrée en fin de ligne de titre de la note (D-001,
  FR-028 / FR-032).
- Suppression d'un paragraphe à un autre : **validé** (recoller sauf ligne atomique entre),
  avec la correction du point 1.
- Retour arrière par caractère (`char`) : **validé** (Notepad++ et `TextEdit` d'egui font de
  même ; une graphie composée demande plusieurs appuis).
- `basculer_liste` bloc par bloc : **refusé** pour plusieurs blocs, voir point 2.
- Titre posé sur un élément de liste → la ligne sort de la liste : **validé** (D-002 : un titre
  est un paragraphe) ; mais pas pour « Normal », voir point 3.
- Moitié coupée sans `extra` : **validé** (comme `couper` d'Android).
- Remarque, sans changement demandé : Retour arrière en tête d'une liste recolle **toute** la
  liste au paragraphe du dessus (ses puces disparaissent), comme `fusionnerAvecPrecedent`
  d'Android : parité gardée ; à revoir des deux côtés si l'usage le demande.

## Corrections après revue (Dépile, 2026-12-14)
1. `supprimer` : quand la plage finit dans un autre bloc, seule la **ligne** où elle finit
   rejoint le premier bloc ; le reste du dernier bloc reste un bloc à part, de son genre, avec
   son identifiant d'origine. Tests dans les deux sens (paragraphe → liste, liste → paragraphe
   de plusieurs lignes), genres, textes, portions et ids vérifiés ; l'ancien test qui figeait le
   défaut est corrigé.
2. `basculer_liste` : un seul bloc touché → règle d'Android inchangée ; plusieurs → règle de
   Word (toutes déjà du genre → texte ; sinon toutes prennent le genre, liste de l'autre genre
   convertie en entier, liste du même genre inchangée, lignes atomiques intactes). Test.
3. `definir_niveau_titre(l, None)` ne fait rien si la ligne (prise isolément) n'est pas un
   titre ; retirer un vrai titre ne retire que le gras et la taille (la couleur reste). Test.
4. `entree` dans un bloc reconnu comme titre coupe le bloc : en fin de ligne, la nouvelle ligne
   est un paragraphe `TEXT` sans portion ; au milieu, les deux moitiés restent des titres du même
   niveau. Test.
5. Ajout demandé en remarque : `inserer_paragraphe_avant(ligne)` (paragraphe vide avant un
   tableau ou une image en tête de note ; ligne vide au milieu d'un bloc). Test.

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-13 Dépile : mesure — insertion d'un caractère dans une note de 5 000 lignes (un bloc
  de 190 000 caractères, 500 portions) : 0,21 ms au pire de 20 essais, **en debug** (critère
  < 2 ms tenu sans optimisation).
- 2026-12-13 Dépile : livrée — projection blocs ↔ lignes, positions UTF-16, insertion,
  suppression, Entrée, Retour arrière, listes, titres ; 32 tests ; contenu entré par mégarde dans le commit 5706d2d (FR-020, index partagé), commit 19e7cc0 resté vide.
- 2026-12-13 Review : REFUSÉE — rejoué sur 007a1a0 (tout vert, mais) une suppression qui finit
  dans une liste en retire les puces des éléments suivants ; `basculer_liste` sur plusieurs
  blocs inverse chaque bloc (décision : règle de Word) ; « Normal » sur une ligne sans titre la
  sort de sa liste et retire son gras ; Entrée après un titre prolonge le titre (décision : la
  ligne suivante est un paragraphe normal). Choix d'édition tranchés dans le retour de revue.
- 2026-12-14 Dépile : corrections de la revue (4 points + `inserer_paragraphe_avant`), 38 tests du module, `cargo test --workspace` vert ; remise en revue, commit 0804451.
- 2026-12-14 Review : ACCEPTÉE — rejoué sur 0f21dbd (clippy -D warnings et cargo test --workspace verts). Les quatre points du retour de revue sont corrigés et chacun a son test (suppression jusque dans une liste dans les deux sens avec ids et portions, bascule multi-blocs selon Word, « Normal » sans effet hors titre, Entrée dans un titre) ; `inserer_paragraphe_avant` ajouté et testé. Petite correction faite par la revue : `cargo fmt` n'était pas passé sur `lignes/tests.rs` (ligne 307, assertion sur une ligne de 130 colonnes) ; reformaté.
