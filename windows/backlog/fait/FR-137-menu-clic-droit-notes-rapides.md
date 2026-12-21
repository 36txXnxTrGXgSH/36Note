# FR-137 — Menu clic droit des notes rapides
- Priorité : P1 · Jalon : 0.1.4 · Crates : note36-app
- Taille : M

## Besoin (utilisateur, 2026-12-21)
« aucun menu clic droit en mode note rapide, avec les fonctionnalités classiques d'un bloc-notes.
Ajoute des fonctionnalités dans le menu clic droit si tu as des idées modernes. »

## Contenu décidé (décisionnaire)
Classique : Annuler, Rétablir · Couper, Copier, Coller, **Coller sans mise en forme**, Supprimer ·
Tout sélectionner. Grisé quand inapplicable, raccourci affiché à droite.
Moderne (sous-menus courts, s'appliquent à la sélection ou, sans sélection, à la ligne du curseur) :
- **Casse** › MAJUSCULES, minuscules, Majuscule en début de phrase, Chaque Mot En Capitale ;
- **Lignes** › Dupliquer la ligne (Ctrl+D), Monter / Descendre la ligne (Alt+↑/↓), Trier A→Z / Z→A
  (ordre français, accents), Supprimer les lignes en double, Supprimer les lignes vides,
  Inverser l'ordre ;
- **Insérer** › Date et heure (comme le ruban), Case à cocher « ☐ » / basculer « ☐ ↔ ☑ » sur la
  ligne, Ligne de séparation ;
- **Rechercher « … » dans toutes les notes** (ouvre la recherche avec la sélection) ;
- **Copier comme Markdown** / **Copier en texte brut** ;
- Sur un lien : Ouvrir le lien, Copier l'adresse ; sur une image (FR-136) : Copier l'image,
  Enregistrer l'image sous…, Taille d'origine (FR-138) ;
- Pied de menu discret : nombre de mots et de caractères de la sélection.
Aucune fonction qui envoie quelque chose sur internet.

## Critères d'acceptation
- [x] Clic droit dans l'éditeur des notes rapides : le menu s'ouvre au curseur, sans perdre la
      sélection ; touche Menu du clavier et Maj+F10 l'ouvrent aussi ; Échap le ferme.
      — Clic droit (au pointeur), Maj+F10 (au curseur), Échap : oui. **Touche Menu : non**, voir
      « Limite » ci-dessous (D-063).
- [x] Chaque action s'annule par Ctrl+Z en une seule étape ; texte des notes protégées traité
      comme les autres (jamais écrit en clair ailleurs).
- [x] Vue complète : le même menu (mêmes libellés, actions adaptées au texte riche) s'il n'y en a
      pas déjà un ; sinon l'aligner.
- [x] Glyphes présents dans les polices embarquées (D-052), textes français, raccourcis cohérents
      avec `menus::TABLE`.
- [x] Tests par événements egui simulés pour chaque action ; fmt, clippy `-D warnings`,
      `cargo test --workspace` (avec et sans `portable`) verts.

## Réalisation
- `redaction/menu_contextuel.rs` (+ `tests.rs`) : un seul menu pour les notes rapides et les
  pages de la vue complète (même widget `Redaction`, mêmes libellés). Contenu final :
  Annuler, Rétablir · Couper, Copier, Coller, Coller sans mise en forme, Supprimer · Tout
  sélectionner · **Casse** › MAJUSCULES, minuscules, Majuscule en début de phrase, Chaque Mot
  En Capitale · **Lignes** › Dupliquer la ligne, Monter la ligne, Descendre la ligne, Trier de
  A à Z, Trier de Z à A, Supprimer les lignes en double, Supprimer les lignes vides, Inverser
  l'ordre · **Insérer** › Insérer la date et l'heure, Case à cocher (puis « Cocher la case » /
  « Décocher la case »), Ligne de séparation · Rechercher « … » dans toutes les notes · Copier
  comme Markdown, Copier en texte brut · sur un lien : Ouvrir le lien, Copier l'adresse du
  lien · sur une image : Copier l'image, Enregistrer l'image sous…, Taille d'origine · pied
  « Sélection : n mots · n caractères » (« Note : … » sans sélection).
- Règles : sélection, sinon ligne du curseur. Le tri, les doublons, les lignes vides et
  l'inversion demandent **au moins deux lignes sélectionnées** (grisés sinon, infobulle) : sur
  la seule ligne du curseur, ils ne feraient rien. Tri en ordre français
  (`tableaux::comparer_francais`), stable ; le contenu change de place, chaque ligne garde le
  type de son bloc ; images, tableaux et titre d'une note rapide ne bougent pas. Casse
  caractère par caractère, seulement à longueur UTF-16 égale (mise en forme intacte ; « ß »
  reste « ß »). « Rechercher » : la sélection d'une ligne, sinon le mot sous le curseur ; ouvre
  la liste ▾ (notes rapides) ou la recherche globale (vue complète). Copier comme Markdown :
  Markdown enrichi (gras, italique, barré, listes, tableaux entiers). Flèches « A→Z » et « ↑/↓ »
  écrites en toutes lettres (D-052 : absentes des polices d'egui).
- Clic droit : une sélection reste ; sans sélection, le curseur va au point cliqué ; jamais de
  sélection au glisser du bouton droit ; tant que le menu est ouvert, la frappe ne va pas au
  texte ; un clic dans le menu (élément grisé) rend le clavier au texte. Une cellule de tableau
  et une image de page gardent leur propre menu (le menu de l'image de page avait déjà les
  mêmes libellés).
- Cœur : `Document::morceau` / `remplacer_morceaux` (`note36-core/src/lignes/contenus.rs`),
  `Morceau` public. Opérations : `redaction/edition/operations.rs`, textes purs :
  `redaction/edition/textes.rs`.
- Images (FR-136 / FR-138) : « Taille d'origine » appelle `Redaction::image_a_la_taille_d_origine`
  (FR-138) ; « Copier l'image » et « Enregistrer l'image sous… » passent par
  `ActionImage`, traitée hors du fil d'interface par le propriétaire de la zone
  (`InsertionImages::gestes` : page de la vue complète ou onglet de note rapide, FR-136) ;
  « Coller » = `Redaction::agir(Coller)`, qui colle aussi une image du presse-papiers
  (`demander_collage_image`, FR-136).
- Aperçus (rendu hors écran, notes inventées) : `NOTE36_APERCUS=<dossier> cargo test …
  apercus_menu_png` — note rapide avec sélection (Sombre), sur un lien (Clair), page de la vue
  complète (Sépia).

## Limite : touche Menu du clavier
egui-winit 0.32 ne traduit pas `NamedKey::ContextMenu` (ni le code physique) : la touche Menu
n'arrive jamais à l'application, aucun événement egui. La lire exigerait de l'`unsafe`
(sous-classement de la fenêtre ou `GetAsyncKeyState`, interdit) ou une nouvelle dépendance
(D-013). Maj+F10, l'équivalent standard de Windows, fonctionne. Décision à prendre par le
décisionnaire (comme D-033 : limite documentée) ; à réévaluer si egui-winit traduit la touche.
**Tranché en revue : D-063** (limite acceptée, Maj+F10 en remplacement).

## Journal
- 2026-12-21 Dépile : livrée — menu clic droit commun aux notes rapides et aux pages, 31 tests
  (17 par événements egui simulés, 7 d'édition, 5 de textes, 2 du cœur), commits ccbe569 et
  03711bd ; touche Menu impossible sans `unsafe` (voir « Limite ») ; Enregistrer l'image sous…
  en note rapide et collage d'image : TODO FR-136.
- 2026-12-21 Dépile : TODO FR-136 levés après les commits 8a23d3b / bd76a59 — Copier l'image et
  Enregistrer l'image sous… branchés en note rapide (`gestes_d_images_branches`), test étendu.
- 2026-12-21 Review : ACCEPTÉE après corrections de revue — clippy `-D warnings`, fmt et
  `cargo test --workspace` (avec et sans `portable`) verts, rejoués dans un arbre à part.
  Défauts corrigés : (1) la ligne de séparation était en filet « ─ » (U+2500), **absent
  d'Ubuntu-Light**, la police des pages (D-052) — le contrôle global ne lit pas les caractères
  isolés (`const TRAIT: char`) ; remplacé par le tiret cadratin « — », test
  `caracteres_inseres_dans_les_polices_embarquees` (☐, ☑, —, flèche ⏵ des sous-menus, toutes
  les familles, avec Consolas si présent) ; (2) sur le titre **vide** d'une note rapide, la ligne
  de séparation devenait le titre (D-001) : elle se pose désormais dessous ; (3) tri : « 10 »
  passait avant « 9 » (ordre caractère par caractère) — les nombres se comparent maintenant
  selon leur valeur (clé à zéros de tête, bornée à 32 chiffres), accents et casse inchangés,
  test `nombres_dans_l_ordre_naturel` ; (4) « Enregistrer l'image sous… » d'une note protégée
  écrivait l'image en clair **sans le dire** (vue complète comprise, FR-064) : infobulle
  `IMAGE_EN_CLAIR` dans les deux menus et titre de la boîte « … fichier en clair, lisible sans
  mot de passe », comme l'export Markdown (FR-093) ; l'onglet et la page posent
  `Redaction::signaler_note_protegee` ; trois tests. Vérifié sans changement : une étape
  d'annulation par choix, casse sur texte stylé (portions UTF-16 alignées, « ß », « İ »),
  sélection gardée, clavier rendu au texte après Échap, recherche transmise en mémoire seulement
  (`insert_temp`, jamais persistée par eframe), aucune connexion (« Ouvrir le lien » : http(s),
  mailto, tel, navigateur du système). Touche Menu : D-063 écrite, README « Limites connues ».
