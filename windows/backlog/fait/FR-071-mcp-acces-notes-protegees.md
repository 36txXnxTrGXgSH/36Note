# FR-071 — Connecteur MCP : option `--autoriser-mot-de-passe`
- Priorité : P2
- Jalon : M3 · Crates : note36-ia · Dépend de : FR-049, FR-065
- Taille : S

## Besoin
« Le connecteur n'accepte jamais de mot de passe par défaut (option `--autoriser-mot-de-passe`) »
(cahier § 4).

## Critères d'acceptation
- [x] Sans l'option : aucun schéma n'a de champ `mot_de_passe` (un appel qui en fournit un est
      refusé par la validation) — test.
- [x] Avec l'option : les outils de lecture et d'écriture acceptent `mot_de_passe` pour une note ou
      un dossier protégé ; la clé reste en mémoire du processus et est oubliée après 15 minutes
      sans usage ; les écritures restent chiffrées.
- [x] Le mot de passe n'apparaît jamais sur stderr, dans le journal, ni dans un message d'erreur
      (test par recherche de la chaîne).
- [x] `docs/CONNECTEURS-IA.md` : section dédiée expliquant le risque (le mot de passe passe par
      l'IA et son client, et peut rester dans leur historique).

## Notes de livraison
- `note36-ia::acces_proteges` : `AvecMotDePasse` enveloppe les 10 outils de lecture et
  d'écriture du contenu (`OUTILS_AVEC_MOT_DE_PASSE`) ; `Registre::standard_avec_mots_de_passe`.
  Le mot de passe est essayé sur les verrous au-dessus de `id` / `dossier`, retiré des arguments
  avant l'outil ; refus « Mot de passe incorrect pour cet élément protégé » sans écho.
- `Contexte::avec_mots_de_passe` : trousseau de session + dernier usage par clé ; oubli après
  15 min sans usage (`OUBLI_DES_CLES`), à chaque requête et par un fil de veille. `Vue::ouverte`
  fait voir et lire le contenu d'un coffre ouvert ; les écritures passent ce trousseau à
  `Operations` (chiffrement, D-028 vérifié par `faire_respecter`).
- Option `--autoriser-mot-de-passe` (aide, avertissement stderr au démarrage, `instructions`
  d'`initialize` adaptées). Sans elle, rien ne change : trousseau toujours vide, aucun schéma
  avec `mot_de_passe`.
- Choix à valider : organisation (renommer, déplacer, supprimer…), notes rapides et ressources
  `note://` restent fermés même coffre ouvert ; le mot de passe n'est pas effacé de la mémoire
  (il arrive dans la ligne JSON reçue, hors de portée) — seule la clé dérivée l'est (D-013).
- Tests : 5 unitaires (`acces_proteges::tests` : schémas avec/sans l'option, lecture, recherche,
  5 écritures chiffrées sur le disque, aucun mot de passe ni texte clair dans les fichiers,
  coffres distincts, organisation fermée, oubli après le délai avec usage qui repousse), 1 test
  d'options, 1 test du binaire réel (`session::mot_de_passe_jamais_ecrit` : stderr, stdout et
  disque sans le mot de passe juste ni faux, avertissement présent).
- Docs : `docs/CONNECTEURS-IA.md` (section dédiée au risque), `docs/ARCHITECTURE.md`.

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-19 Dépile : prise en charge.
- 2026-12-19 Dépile : livrée en revue ; commit 7e642c6.
- 2026-12-19 Review : ACCEPTÉE — rejoué sur 3716299 (fmt, clippy -D warnings, tests du workspace verts, dont `acces_proteges` et `session::mot_de_passe_jamais_ecrit`). Sans l'option : registre standard, trousseau toujours vide, `mot_de_passe` refusé par la validation (« champ inconnu », sans écho de la valeur). Avec : le champ est retiré des arguments avant l'outil ; refus sans écho ; les messages de validation (type, longueur) ne recopient jamais la valeur ; journal de l'IA = forme stockée (chiffrée) ; outils d'organisation et notes rapides sur trousseau neuf (ni déplacement hors d'un coffre, ni renommage, ni suppression) ; oubli à 15 min par requête et par fil de veille. Choix validés (organisation fermée, mot de passe non effaçable de la ligne JSON reçue). Remarque non bloquante : aucune limite au nombre d'essais de mot de passe (chaque essai coûte une dérivation de 210 000 itérations) ; à envisager si le connecteur sert un jour à distance.
