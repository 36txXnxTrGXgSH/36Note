# FR-034 — Barre unique : mise en forme minimale, état de synchro, paramètres
- Priorité : P1
- Jalon : M2 · Crates : note36-app · Dépend de : FR-033
- Taille : M

## Besoin
« Une seule barre sous le titre : Fichier / Modifier / Affichage + mise en forme minimale (niveau
de titre, liste, gras, italique, barré, lien, tableau) + état de synchro + paramètres » (DÉCIDÉ).

## Critères d'acceptation
- [x] Barre de 28 px : menus Fichier, Modifier, Affichage (FR-035), séparateur, « Niveau de titre »
      (liste T1, T2, T3, Texte), Liste à puces, Gras (Ctrl+B), Italique (Ctrl+I), Barré
      (Ctrl+Maj+X), Lien (Ctrl+K), Tableau (FR-036) ; à droite l'état de synchro (pastille + texte,
      « Pas de synchronisation » jusqu'en M4) et ⚙ Paramètres (FR-045).
- [x] Gras, italique, barré suivent la règle des traitements de texte (`TextStyles.basculer`) sur
      la sélection ; sans sélection, sur le mot sous le curseur ; rien sous le curseur → sans effet.
      Bouton enfoncé quand toute la sélection porte l'attribut (`entierementEn`).
- [x] Liste à puces bascule les lignes choisies entre TEXT et BULLET (FR-029).
- [x] Lien : petite fenêtre « Adresse » ; insère l'adresse dans le texte (détectée automatiquement,
      FR-033) ; avec une sélection, insère « sélection (adresse) ». Voir Question.
- [x] Boutons grisés sur une ligne atomique ou une note verrouillée ; chaque bouton a une
      infobulle française avec son raccourci.
- [x] Tests au niveau du modèle pour chaque action (avant/après sur des blocs).

## Question au décisionnaire
Le modèle Android n'a pas de portion « lien » : les liens sont détectés dans le texte. La fiche
insère donc l'adresse en clair. Faut-il plutôt une syntaxe `[texte](adresse)` (qui s'afficherait
telle quelle sur le téléphone) ?

## Retour de revue
Rejoué le 2026-12-19 sur 8c2d445 (worktree propre) : `cargo fmt --check`, `cargo clippy
--workspace --all-targets -- -D warnings` et `cargo test --workspace` verts. Les critères sont
couverts, mais un défaut contredit **D-001** (antérieure à la fiche) :

1. **Mise en forme sur la ligne de titre perdue sans avertissement** (gravité moyenne).
   D-001 : la première ligne affichée en mode rapide est `Item.title`, « en texte simple (pas de
   mise en forme stockée) ». Or `Edition::mise_en_forme_possible` (`redaction/edition.rs`) et
   `Redaction::etat_barre` / `agir` (`redaction/mod.rs`) ne tiennent pas compte de la ligne 0 :
   Gras, Italique, Barré, « Niveau de titre » et Liste à puces s'y appliquent.
   - Scénario : nouvelle note rapide « Courses », curseur sur la première ligne, clic sur
     « Titre 1 » (ou Ctrl+I) → la ligne grossit (ou passe en italique) à l'écran ; à
     l'enregistrement `rapide::separer_titre` ne garde que le texte du titre ; à la
     réouverture la mise en forme a disparu. Même chose pour une puce posée sur la ligne 0.
     Le bouton « G » n'est jamais enfoncé sur le titre (affiché en gras par D-030 sans portion),
     et le cliquer pose des portions invisibles, perdues aussi.
   - Correction attendue : quand la zone affiche une note rapide (`titre_en_gras`), la ligne 0
     est exclue des mises en forme de caractère et de paragraphe : boutons grisés (infobulle
     « — indisponible sur le titre » ou équivalent) et raccourcis sans effet quand seule la
     ligne 0 est visée ; une sélection qui couvre le titre et le corps ne met en forme que la
     partie corps (lignes visées et plage de style bornées à partir de la ligne 1). « Lien »
     reste permis (texte en clair, D-003). La vue complète (`titre_en_gras` faux) n'est pas
     concernée.
   - Tests attendus : sur une note rapide, Gras / Titre 1 / Puces sur la ligne 0 → blocs
     inchangés et état publié `possible == false` ; sélection lignes 0 à 2 + Gras → seules les
     lignes 1 et 2 portent le gras ; `separer_titre(vers_blocs())` rend le même titre et un corps
     sans perte.

Mineur (à corriger au passage) : `#[allow(dead_code)]` sur les variantes d'`Action` désormais
branchées par FR-035 (menus) — à retirer si elles sont toutes utilisées.

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-18 Dépile : prise en charge.
- 2026-12-18 Dépile : livrée, en revue (commit fd4d8a3).
  - `redaction/barre.rs` dans la barre de 28 px (`barre_outils_rapide`, une ligne) : menus
    Fichier / Modifier / Affichage **grisés** « Bientôt disponible » (contenu : FR-035),
    séparateur, « Niveau de titre » (Titre 1, 2, 3, Texte), Liste à puces, Gras « G », Italique
    « I », Barré « S », Lien, Tableau (grisé jusqu'à FR-036) ; à droite pastille + « Pas de
    synchronisation » puis ⚙. Infobulles françaises avec raccourci ; « — indisponible ici » quand
    grisé.
  - La barre ne touche pas au document : la zone affichée publie son état dans le contexte egui
    (`EtatBarre`), la barre y dépose l'action, la zone l'applique dans la même image ; note
    verrouillée ou sans onglet → tout grisé (aucun état publié).
  - Modèle : `Document::basculer_attribut` / `entierement_en` à travers les blocs (note36-core,
    lignes atomiques ignorées), `niveau_titre_de_ligne` ; `Edition::basculer`, `porte`,
    `definir_titre`, `basculer_puces`, `inserer_lien` (D-003 : adresse en clair, `https://` ajouté
    devant un nom de site nu ; avec une sélection, ` (adresse)` ajouté après elle, sa mise en
    forme gardée), `mise_en_forme_possible`.
  - Raccourcis : Ctrl+B, Ctrl+I, Ctrl+K, Ctrl+Maj+X. Ce dernier arrive en `Event::Cut`
    (egui-winit prend tout Ctrl+X pour couper) : Maj tenue → Barré, rien n'est coupé. AltGr
    (Ctrl+Alt) n'est pas pris pour Ctrl.
  - Réponse à la question : tranchée par D-003 (pas de Markdown).
  - Limite : une adresse ajoutée juste au bout d'un mot en gras prolonge le gras (règle
    `decaler` d'Android, comme toute frappe au bout d'une portion).
  - Tests : modèle (gras sur sélection puis retiré, sélection en partie en gras, mot sous le
    curseur, rien sous le curseur sans effet, à travers paragraphe / tableau / liste, titres,
    puces, lignes atomiques, liens et adresses), raccourcis (dont Ctrl+Maj+X en `Cut` et AltGr),
    fenêtre « Lien » (Entrée insère, Échap annule, la touche n'est pas retapée dans la note),
    barre (état publié, clic sur « G » enfonce puis relève, titre, puces, tout grisé sur un
    tableau et sans zone affichée, boutons dans les 28 px à gauche de l'état de synchro).
  - Lancement : `NOTE36_DONNEES=$(mktemp -d -p …) NOTE36_FERMER_APRES=3 36note.exe --rapide` → 0.
- 2026-12-19 Review : REFUSÉE — la ligne de titre d'une note rapide (D-001, texte simple) accepte Gras / Italique / Barré / Titre / Puces, perdus à l'enregistrement ; griser ou borner les mises en forme à partir de la ligne 1 (voir Retour de revue).
- 2026-12-19 Dépile : reprise après revue.
- 2026-12-19 Dépile : corrigée, remise en revue (commit c457705).
  - D-001 : `Edition::titre_simple` (fixé par la zone d'après `titre_en_gras`) ; sous un titre
    simple, `plage_de_style` et `lignes_visees` partent de la ligne 1, `mise_en_forme_possible`
    est faux quand seul le titre est visé (boutons grisés, Ctrl+B / Ctrl+I / Ctrl+Maj+X et
    actions des menus sans effet, Tableau aussi), `niveau_titre` / `en_liste` ne montrent rien
    sur le titre. Lien reste permis (`lien_possible`, `EtatBarre::lien`). Le gras du titre
    (D-030) reste un rendu, sans portion.
  - `#[allow(dead_code)]` retirés de `barre::Action` (toutes branchées par `menus.rs`).
  - Mineur FR-038 : une sélection étendue vers le bas jusqu'à un tableau ou une image le prend
    en entier (curseur au début de la ligne suivante ; en dernière ligne : pris aussi) ; couper
    reste refusé (`selection_atomique` suit la même règle, `prend_atomique`).
  - Tests : titre d'une note rapide (curseur sur le titre → `possible` faux, `lien` vrai, Ctrl+B,
    Ctrl+I, Titre 1, Puces, Barré, Tableau sans effet, blocs inchangés ; sélection lignes 0 à 2
    + Gras / Puces → lignes 1 et 2 seulement ; `separer_titre` rend « Courses » et le corps
    sans perte ; Lien ouvre sa fenêtre) ; copie d'une sélection qui finit sur un tableau (au
    milieu et en dernière ligne). Les anciens tests de mise en forme sur la ligne 0 tournent
    en zone sans titre (`titre_en_gras = false`).
- 2026-12-19 Review : ACCEPTÉE — rejoué sur 3716299 (worktree propre) : fmt, clippy -D warnings et tests verts. Retour de revue traité : sous un titre simple (D-001), `mise_en_forme_possible`, `plage_de_style` et `lignes_visees` partent de la ligne 1 ; boutons grisés, Ctrl+B / Ctrl+I / Ctrl+Maj+X, Titre, Puces et Tableau sans effet sur le seul titre ; sélection titre + corps bornée au corps ; Lien permis (`lien_possible`) ; `separer_titre` rend le titre et le corps sans perte (test `aucune_mise_en_forme_sur_le_titre_d_une_note_rapide`). `allow(dead_code)` retirés. Reste connu, mineur : Retour arrière au début de la ligne 1 fusionne une ligne mise en forme dans le titre ; le texte est gardé, ses portions sont abandonnées à l'enregistrement (texte simple, D-001).
