# FR-135 — Afficher tous les caractères (japonais, chinois, coréen, etc.)
- Priorité : P1 · Jalon : 0.1.3 · Crates : note36-app (polices), docs
- Taille : M

## Besoin (utilisateur, 2026-12-21)
« les caractères japonais et autres ne sont pas reconnus. Est-il possible de reconnaître tous les
caractères ? » Capture : une note rapide dont la ligne 1 « ジャン » s'affiche en carrés vides
(tofu). Les polices embarquées (`redaction/polices.rs`, + celles d'egui) ne couvrent ni le
japonais, ni le chinois, ni le coréen, ni bien d'autres écritures ; le texte lui-même est intact
(stockage, synchro, Android l'affichent).

## Approche retenue (décisionnaire)
**Polices de secours du système**, chargées à la demande, en lecture seule, depuis le dossier
des polices de Windows (chemin obtenu proprement, jamais écrit en dur à une lettre de lecteur),
ajoutées **à la fin** des familles proportionnelle **et** monospace (notes rapides) d'egui, sans
changer le rendu des caractères déjà couverts :
- japonais : Yu Gothic (`.ttc`, index), sinon Meiryo, sinon MS Gothic ;
- chinois simplifié / traditionnel : Microsoft YaHei / Microsoft JhengHei ;
- coréen : Malgun Gothic ;
- symboles et autres écritures : Segoe UI Symbol, Segoe UI (cyrillique, grec, hébreu, arabe…),
  Nirmala UI (écritures indiennes), Segoe UI Emoji (contours monochromes) ;
- ordre et choix justifiés dans une décision `D-0xx`.
**À la demande** : une police n'est lue que lorsqu'un caractère qu'aucune police déjà chargée ne
couvre est réellement à afficher (texte d'une note, titre, recherche, saisie, collage), pour ne pas
alourdir le démarrage ni la mémoire (mesurer : démarrage, mémoire avant/après, avec et sans
caractères CJK). Rechargement des polices d'egui sans clignotement ni perte de la saisie en cours.

## Critères d'acceptation
- [x] « ジャン », « 中文 », « 한국어 », « Ελληνικά », « Русский », « ✓ ★ ♪ → ∞ », emoji simples
      s'affichent dans les deux vues (éditeur, titres, onglets, liste, recherche, barre d'état),
      à tous les zooms : test par rendu hors écran qui vérifie l'absence de glyphe de
      remplacement.
- [x] Saisie par l'IME japonais de Windows (composition) : le texte composé s'affiche et
      s'insère correctement (au moins par événements egui `Ime` simulés ; signaler si un
      défaut d'egui empêche la fenêtre de composition).
- [x] Monospace des notes rapides : les caractères larges (CJK) ne cassent ni le curseur, ni la
      sélection, ni les numéros de ligne.
- [x] Police système absente (Windows sans pack de langue, poste réduit) : on passe à la
      suivante, puis carré de remplacement ; jamais de plantage ; message dans le journal
      seulement.
- [x] Version portable : lecture seule des polices système, rien n'est copié ni écrit.
- [x] Limites connues documentées honnêtement (README, section Caractères) : egui ne fait pas la
      mise en forme complexe — **arabe** (liaison des lettres), **hébreu/arabe de droite à
      gauche**, **écritures indiennes** (ligatures) s'affichent lettre par lettre, sans liaison ni
      inversion ; le dire, avec ce qui marche bien (CJK, cyrillique, grec, symboles).
- [x] Le test global de D-052 (glyphes de l'interface présents dans les polices **embarquées**)
      reste vrai : l'interface ne doit pas dépendre des polices système.
- [x] fmt, clippy `-D warnings`, `cargo test --workspace` (avec et sans `portable`) verts.

## Livraison (Dépile)
- Module `note36-app::polices_secours` (greffon `on_end_pass` : textes peints de toutes les
  couches → caractère absent des polices embarquées → candidat de son écriture → police ajoutée
  en fin de toutes les familles, passe rejouée par `request_discard`). `redaction::polices` pose
  sa base par `poser_base`. Dépendance `ttf-parser` 0.25 (déjà dans l'arbre par ab_glyph).
- **Polices retenues sur ce poste** pour les textes de la fiche : Yu Gothic UI (kana, kanji, 中文),
  Microsoft YaHei UI (simplifié propre : 记, 简), Malgun Gothic (hangeul), Segoe UI Symbol
  (✓ → …). Grec, russe, ★ ♪ ∞, émojis simples : déjà dans les polices embarquées, rien de chargé.
- **Échec avant** : `aucun_carre_de_remplacement_a_tous_les_zooms` lancé avec le greffon
  débranché → « à 1 pixel(s) par point : [('ジ', … 7 px Proportional), ('ャ', …), ('ン', …),
  ('中', …), ('文', …), ('한', …), ('국', …), ('어', …), ('✓', …), ('→', …), ('日', …) … ] ».
- **Mesures** (debug, `NOTE36_DONNEES` temporaire, `NOTE36_MESURE`, 3 lancements chacun,
  mémoire lue 5 s après le lancement) :
  | Données | Vue | Première image | Mémoire privée | Polices de secours |
  |---|---|---|---|---|
  | français seul | complète | 279–312 ms | 87 Mo | aucune lue |
  | français seul | rapide | 289–300 ms | 82–83 Mo | aucune lue |
  | + japonais, chinois, coréen | complète | 280–290 ms | 131–132 Mo | 3 prêtes en 248–272 ms |
  | + japonais (onglet) | rapide | 284–291 ms | 95–96 Mo | Yu Gothic UI en 44–53 ms |
  La « première image » est notée avant la fin de passe ; le chargement des polices s'y ajoute
  une fois (passe rejouée). Sans caractère hors des polices embarquées : aucun fichier lu, aucun
  coût (la vérification d'un caractère nouveau passe par une `Fonts` d'origine, une fois par
  caractère).
- **Tests** (16 nouveaux, + 1 ignoré) : `polices_secours::tests` (11 : rendu hors écran 3 densités × 6
  tailles × familles proportionnelle/chasse fixe/Consolas, image sans carrés dès la passe où le
  caractère apparaît, contrôle qui voit les carrés, ordre des familles, absent/abîmé/coupé puis
  suivant, sans dossier, rien chargé sans besoin, ordre par écriture, plages, face choisie par
  nom, lecture seule) ; `polices_secours::tests_ecrans` (vrais écrans des deux vues —
  éditeur, onglets, liste des notes avec recherche, colonne des pages, recherche de la vue
  complète, fil d'Ariane, barre d'état — à 50/100/300 %, + captures PNG, + préparation des
  mesures ignorée) ; `redaction::tests_caracteres` (curseur, Maj+Début, flèche, numéros et
  rangées de 22 px avec caractères larges ; composition IME simulée « じゃん » → « ジャン » ;
  collage coréen) ; `tableau` : repli avec caractères larges.
- **Aperçus** (hors dépôt) : `fr135-*.png` dans le dossier de travail de l'agent (rapide,
  liste + recherche, vue complète, recherche ; Sombre et Clair à 100 %, Sombre à 200 %).

## Points d'attention pour la revue
- **IME réel** : seule la composition simulée par événements egui est vérifiée (pas de pilotage
  d'écran) ; la position du curseur est transmise à Windows (`IMEOutput`, test existant). À
  confirmer au vrai clavier japonais.
- **Chasse fixe** : un caractère large mesure ~1,8 avance de Consolas, pas 2 : les colonnes ne
  restent pas alignées sur une grille entre lignes latines et lignes CJK (curseur, sélection et
  numéros, eux, suivent la vraie mise en page).
- **Formes des sinogrammes** : japonaises d'abord ; un caractère propre au chinois simplifié
  vient de YaHei, un peu plus gras (visible sur « 中文笔记 », capture).
- Couches : les textes d'une fenêtre ouverte pour la première fois sont vus à la passe suivante
  (`Memory::layer_ids` est celui de l'image précédente) : au pire une image avec des carrés à la
  première ouverture d'une fenêtre contenant un caractère encore jamais vu.
- Arabe, hébreu, devanagari, thaï : lettres présentes mais sans liaison, inversion ni ligatures
  (capture, README).

## Revue (2026-12-21)
- **Rejeu** à a93200d (worktree temporaire) : fmt, clippy `-D warnings` (avec et sans
  `portable`), `cargo test --workspace` deux fois sans et deux fois avec `portable` : verts ;
  `NOTE36_DONNEES` temporaire resté vide.
- **Défauts corrigés par la revue** (commit a93200d, tests qui échouaient avant) :
  1. *Grave* — `couverture` parcourait les plages **déclarées** par le `cmap`
     (`Subtable::codepoints`) : un fichier piégé dans un `WINDIR` détourné (format 12, groupe
     0 – 2³², répété) bouclait sans fin et remplissait la mémoire (mesuré : un seul groupe de
     2²⁵ points = 134 Mo et 0,33 s ; 2³² = ~17 Go). Désormais chaque point des plans 0 à 3 est
     demandé à la face (même règle qu'ab_glyph) : couverture identique, point pour point, pour
     les 19 polices candidates du poste ; 1–6 ms par police en version optimisée.
  2. *Moyen* — lecture non bornée : fichiers de police lus par `lire_police` (fichier ordinaire,
     64 Mo au plus, lecture limitée même s'il grossit).
  3. *Moyen, antérieur (D-027) mais dans le périmètre* — quatre faux `consola*.ttf` faisaient
     paniquer egui à la première image ; ils passent maintenant le contrôle `face_utilisable`
     (repli sur Hack).
- **Performance** (version optimisée, zone des notes rapides, 1 Mo) : au repos, coût identique
  avec et sans secours (la galley inchangée n'est pas relue) ; frappe sur 1 Mo en lignes :
  ~4 ms par image des deux côtés ; 1 Mo de japonais sur **une seule ligne** : ~92 → ~98 ms
  par frappe (la mise en page d'egui domine). Un caractère introuvable partout n'est cherché
  qu'une fois (test).
- **Rendu / saisie** vérifiés par tests ajoutés : double-clic sur un mot japonais (« ジャン »,
  « 中文 »), Ctrl+flèches, composition IME annulée puis validée, gras et italique sur du
  japonais, dans les notes rapides **et** l'éditeur des pages ; aperçus examinés.
- **Risques restants** : IME réel non essayé (événements simulés) ; un `WINDIR` sur lecteur
  réseau lent bloque l'image le temps de la lecture (taille bornée) ; une image avec des carrés
  possible à la première ouverture d'une fenêtre ; colonnes CJK à ~1,8 avance en chasse fixe.

## Journal
- 2026-12-21 Feature request : créée (demande de l'utilisateur, capture « ジャン » en carrés).
- 2026-12-21 Dépile : livrée — polices de secours du système à la demande (D-060), largeur des
  colonnes de tableau pour les caractères larges, README « Caractères » ; fmt, clippy
  `-D warnings` et `cargo test --workspace` verts avec et sans `portable` (app : 631 réussis,
  1 ignoré), commit 4213e5a.
- 2026-12-21 Review : ACCEPTÉE — après corrections de revue (a93200d) : couverture des polices
  en temps et mémoire bornés (cmap piégé), lecture bornée à 64 Mo, Consolas contrôlée avant egui ;
  6 tests ajoutés ; rejeu vert avec et sans `portable`.
