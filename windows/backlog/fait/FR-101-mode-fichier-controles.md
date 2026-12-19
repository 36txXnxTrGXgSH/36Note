# FR-101 — Mode fichier : identité des éléments et temporaires
- Priorité : P2 · Jalon : M4 · Crates : note36-sync · Dépend de : FR-079
- Taille : S

## Critères d'acceptation
- [x] `lire_element` vérifie que l'élément déchiffré porte l'identifiant demandé ; sinon erreur
      typée (fichier recopié ou remis en arrière par le service de stockage) — test.
- [x] Les temporaires d'une écriture interrompue dans le dossier partagé sont nettoyés quand
      ils ont plus de 24 h (jamais ceux d'un autre appareil en cours d'écriture) — test.

## Journal
- 2026-12-17 Décisionnaire : créée d'après la revue de FR-079.
- 2026-12-17 Dépile : livrée — `lire_element` refuse un élément dont l'`id` n'est pas celui du
  fichier (`ErreurSync::IdentiteIncorrecte { chemin, attendu, lu }`) ; `DossierSync::ouvrir`
  appelle `nettoyer_temporaires(AGE_TEMPORAIRE_PARTAGE)` (24 h) **après** la vérification de la
  phrase : seuls les `<nom>-<uuid>.tmp` de la racine et des quatre sous-dossiers sont visés.
  Tests `element_lu_sous_un_autre_nom_refuse`, `temporaires_de_plus_de_24_heures_nettoyes`
  (vieux supprimés partout ; 23 h, étrangers, `.36e` vieux de 48 h gardés ; mauvaise phrase :
  rien touché), `reconnait_les_temporaires`. Une remise en arrière qui garde le même `id`
  n'est pas détectable ici (affaire des empreintes de la synchro, FR-072/FR-080).
  Commit « FR-101 : Mode fichier : identité des éléments et temporaires ».
- 2026-12-17 Review : ACCEPTÉE — `lire_element` refuse un élément dont l'`id` diffère du fichier
  (`IdentiteIncorrecte`, aucun contenu dans l'erreur) ; nettoyage des seuls `<nom>-<uuid>.tmp` de
  plus de 24 h, après la vérification de la phrase, à la racine et dans les quatre sous-dossiers,
  fichiers ordinaires seulement. Tests présents ; clippy et tests du workspace verts. Remarque :
  `lire_suppressions` / `lire_registre` ne vérifient pas l'appareil inscrit dans le fichier
  (même cas de recopie, hors fiche).
