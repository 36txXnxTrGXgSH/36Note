# FR-023 — Nouveautés de la version
- Priorité : P1
- Jalon : M1 · Crates : note36-app · Dépend de : FR-010, FR-018
- Taille : S

## Besoin
L'agent Package ajoute à chaque version une entrée dans `crates/note36-app/src/nouveautes.rs`
(`agents/package.md`) : ce fichier et son affichage doivent exister dès la première version.

## Critères d'acceptation
- [x] `nouveautes.rs` : liste ordonnée (plus récente en tête) d'entrées `{version, date, lignes}`,
      avec l'entrée de la 0.1.0.
- [x] Test : versions strictement décroissantes (semver) et version de tête égale à
      `CARGO_PKG_VERSION`.
- [x] Au lancement, si `config.versionNouveautesVue` est antérieure à la version courante, une
      fenêtre « Nouveautés de 36Note <version> » liste les entrées non vues ; « Fermer » mémorise
      la version vue.
- [x] Fonction `afficher_nouveautes()` appelable depuis un menu (raccordée en FR-035 et FR-053).

## Notes techniques
- Équivalent Android : `data/Changelog.kt`, `ui/common/NouveautesDialog.kt`.

## Réalisation
- `crates/note36-app/src/nouveautes.rs` : `NOUVEAUTES` (entrée 0.1.0), `Version` (semver
  `x.y.z` sans suffixe), `au_lancement` (décision pure, testée), `au_demarrage` (lit
  `config.json` par le magasin), `noter_vue`, `EcranNouveautes` (fenêtre egui centrée, aux
  couleurs du thème de l'interface affichée). Chaque ligne a un **genre** (Nouveau, Amélioré,
  Corrigé) affiché en pastille avec le mot, comme Android.
- **Écart à relire** : `versionNouveautesVue` nulle (première installation) n'ouvre **pas** la
  fenêtre et note la version courante comme vue — comportement d'Android
  (`NouveautesDialog.kt` : « jamais à la première installation »). La fenêtre s'ouvre ensuite
  à chaque version plus récente que celle vue, et liste toutes les entrées non vues. Une valeur
  illisible montre la version courante seulement ; une version vue plus récente (retour
  arrière) ne montre rien.
- Titre toujours « Nouveautés de 36Note <version> » (fiche) ; avec plusieurs versions, chaque
  bloc a son en-tête « Version x.y.z · date ». « Fermer », la croix ou Échap ferment et notent la
  version ; une fenêtre restée ouverte à la fermeture de l'application ne note rien (elle
  reviendra).
- `Note36App::afficher_nouveautes()` rouvre la fenêtre sur toutes les versions ; pas encore
  appelée (menus FR-035 / FR-053), d'où un `allow(dead_code)` commenté.
- Essai réel : premier lancement avec un dossier neuf → `versionNouveautesVue` = « 0.1.0 »,
  pas de fenêtre ; avec « 0.0.1 », la fenêtre s'ouvre (fermeture automatique du test : la
  version vue reste « 0.0.1 »).
- Tests (+11, 76 dans `note36-app`) : versions strictement décroissantes et tête = version du
  paquet, lecture semver, première installation, version déjà vue / plus récente, entrées non
  vues seulement, valeur illisible, vraie liste, clic réel sur « Fermer » (contexte egui sans
  fenêtre), Échap après réouverture par le menu, première installation notée dans
  `config.json`, mise à jour montrée puis mémorisée sans perdre les autres réglages, sans
  magasin.

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-14 Dépile : livrée — `nouveautes.rs` (entrée 0.1.0, règle d'Android : jamais à la
  première installation), fenêtre « Nouveautés de 36Note <version> », version vue notée à la
  fermeture, `afficher_nouveautes()` pour les menus ; 76 tests dans `note36-app`.
- 2026-12-14 Review : ACCEPTÉE — rejoué sur 0f21dbd (clippy -D warnings et cargo test --workspace verts). Entrée 0.1.0, versions strictement décroissantes et tête = `CARGO_PKG_VERSION` (test), première installation sans fenêtre conformément à D-021, version vue notée à la fermeture (clic réel et Échap testés), `afficher_nouveautes()` prête pour les menus (dérogation `dead_code` commentée).
