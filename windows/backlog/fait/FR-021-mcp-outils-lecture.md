# FR-021 — Connecteur MCP : outils de lecture (`lister`, `lire_note`, `rechercher`)
- Priorité : P1
- Jalon : M1 · Crates : note36-ia · Dépend de : FR-005, FR-011, FR-012, FR-015, FR-020
- Taille : M

## Besoin
Que l'IA locale puisse parcourir et lire les notes, sans jamais voir le contenu d'une note protégée.

## Critères d'acceptation
- [x] `lister {dossier?: string, profondeur?: 1..20 (défaut 3)}` → arborescence : `id`, `type`
      (« dossier »/« note »), `titre`, `couleur`, `epingle`, `modifie` (ISO 8601), `expire`,
      `protege`, `verrouille`, nombre de dossiers et de notes enfants ; le contenu d'un dossier
      protégé n'est jamais listé (le connecteur n'a pas de clé) ; dossier inconnu → `isError`.
- [x] `lire_note {id, format?: "markdown" | "blocs" (défaut markdown)}` → Markdown enrichi
      (FR-015) ou blocs JSON du modèle ; un dossier → `isError` ; note protégée → `isError`
      « Note protégée : son contenu n'est pas accessible au connecteur » sans aucun contenu, même si
      elle est ouverte dans l'application (autre processus, pas de clé).
- [x] `rechercher {texte, dossier?, limite?: 1..100 (défaut 20)}` → résultats de FR-012.
- [x] Aucun de ces outils n'écrit sur le disque ni dans le journal (test : empreinte des fichiers
      inchangée).
- [x] Tests d'intégration sur des données inventées : arborescence attendue, Markdown attendu,
      refus des notes protégées, schémas refusant un champ en trop.

## Notes techniques
- L'option `--autoriser-mot-de-passe` viendra en FR-071 ; tant qu'elle n'existe pas, aucun
  argument de mot de passe n'apparaît dans les schémas.

## Notes de livraison
- Module `note36-ia::outils_lecture` ; `Registre::standard()` (outils.rs) les enregistre ; le
  test de session de FR-020 (`tests/session.rs`) attend désormais ces descriptions.
- « Protégé » pour le connecteur = verrou sur l'élément ou un ancêtre, ou contenu chiffré ;
  `verrouille` vaut donc toujours `protege` (aucune clé dans ce processus).
- `lire_note` contrôle la protection avant le type : un dossier protégé reçoit le refus de note
  protégée. Un élément d'un coffre fermé est « introuvable » pour `lister`.
- Tri de `lister` : dossiers, épinglés, `position`, titre en minuscules (pas d'ordre Android
  imposé par la fiche).
- `rechercher` : défense en profondeur contre des données incohérentes (note protégée avec des
  blocs en clair) : seul un titre correspondant est rendu, sans extrait.
- Dates `modifie`/`expire` en UTC (`2027-01-15T08:00:00Z`) ; le Markdown garde le fuseau
  d'Europe centrale de l'export Android.

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-17 Dépile : livrée — module `outils_lecture` (lister, lire_note, rechercher ; rien de protégé, rien d'écrit), 7 tests par le serveur complet, commits 7c24199 et fd6a0a0 (le premier, fait par un script écrasé dans le dossier temporaire partagé, était incomplet : module non déclaré ; complété aussitôt).
- 2026-12-18 Review : ACCEPTÉE — `protege()` remonte les ancêtres (lock, lockOwnerId, encrypted) et
  défend donc même des données incohérentes ; contenu d'un dossier protégé jamais listé ;
  `lire_note` refuse avant tout autre contrôle ; `rechercher` réduit un résultat protégé à son
  titre ; aucune écriture de données. Remarque : `Contexte::magasin()` passe par
  `Magasin::ouvrir`, qui peut créer `images\`/`sync\` et effacer des temporaires de plus d'une
  heure (entretien, pas des notes). 696 tests verts.
