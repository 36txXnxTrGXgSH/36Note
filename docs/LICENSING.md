# Licence et conformité

> Mis à jour le 28/12/2026. Le texte qui fait foi est [LICENSE](../LICENSE). Ce document aide à rester en
> règle ; ce n'est pas un avis juridique.

## 1. Licence de 36Note

Propriétaire, tous droits réservés, depuis le 28/12/2026.

| | Permis sans demander | Demande un accord écrit |
|---|---|---|
| Versions publiées | les télécharger, les utiliser gratuitement pour soi | les modifier, les redistribuer, les vendre |
| Code source | le lire sur GitHub | le réutiliser, l'adapter, en tirer un autre logiciel |

Le dépôt est public : les conditions de GitHub permettent à ses utilisateurs de le voir et de le dupliquer
(« fork ») sur GitHub. Cela ne leur donne aucun autre droit.

## 2. Historique

| Versions | Licence |
|---|---|
| avant le 28/12/2026 | aucune licence accordée : tous droits réservés par défaut |
| depuis le 28/12/2026 | propriétaire ([LICENSE](../LICENSE)) |

## 3. Composants tiers

Liste complète : [NOTICE.md](../NOTICE.md).

| Licence | Composants | Compatible avec une licence propriétaire ? | À respecter |
|---|---|---|---|
| Apache 2.0 | AndroidX, Kotlin, Guava ; une partie des bibliothèques Rust | oui | fournir le texte de la licence et garder les avis d'origine |
| MIT, BSD, ISC, Zlib, BSL, Unicode, CC0, Unlicense | bibliothèques Rust | oui | reproduire les avis de copyright |
| OFL 1.1, Ubuntu Font Licence | polices d'egui | oui | ne pas vendre les polices seules, garder leur licence |

## 4. Avant chaque version

1. Refaire la liste des bibliothèques : `./gradlew :app:dependencies --configuration releaseRuntimeClasspath`.
2. Côté Windows, depuis `windows/` : `cargo tree -e normal --prefix none --format "{p} {l}"`.
3. Refuser toute nouvelle dépendance GPL ou AGPL ; une bibliothèque LGPL doit rester remplaçable par l'utilisateur.
4. Joindre `LICENSE` et `NOTICE.md` à ce qui est distribué.
