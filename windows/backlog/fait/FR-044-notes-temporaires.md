# FR-044 — Notes temporaires
- Priorité : P1
- Jalon : M2 · Crates : note36-app · Dépend de : FR-011, FR-039
- Taille : S

## Besoin
« Notes temporaires (expiration appliquée au lancement et toutes les minutes) » (cahier § 1.4).

## Critères d'acceptation
- [x] `purger_expirees` (FR-011) appelée au lancement puis toutes les 60 s ; les onglets des notes
      purgées se ferment ; bandeau « 2 notes temporaires ont expiré ».
- [x] Fichier → Note temporaire… : 1 heure, 1 jour, 1 semaine, 1 mois, date et heure choisies,
      « Rendre permanente ».
- [x] Onglet d'une note temporaire : ⏳ et infobulle « Expire le 14/12/2026 à 09:00 » ; bandeau
      d'avertissement 5 minutes avant l'expiration d'une note ouverte.
- [x] L'expiration supprime définitivement, comme sur Android (pas de corbeille) — voir Question.
- [x] Test avec horloge simulée : note expirée retirée, note non expirée gardée, dossier expiré
      emporte ses descendants.

## Question au décisionnaire
Expiration définitive (comportement Android, la note est faite pour disparaître) ou passage par la
corbeille (plus sûr, mais la note « temporaire » survit 30 jours de plus) ? La fiche suit Android.

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-19 Dépile (application) : livrée, commit c59ef50 — module `onglets::temporaires`.
  Purge par le fil d'écriture (`Demande::PurgerExpirees`) au lancement puis toutes les 60 s,
  déclenchée par l'application (pas par la boucle d'écriture, pour ne pas fausser ses tests) ;
  définitive (D-010, la Question est tranchée). Un onglet dont la note est échue cesse d'écrire
  dès la demande, sinon son texte en attente recréerait la note (FR-039) ; ses onglets se ferment
  sans entrer dans « Rouvrir ». Bandeau « N notes temporaires ont expiré. » (les notes parmi les
  éléments retirés, descendants d'un dossier compris). Fichier > Note temporaire… : 1 heure,
  1 jour, 1 semaine, 1 mois (même jour du mois suivant, borné à la fin du mois), date
  `jj/mm/aaaa hh:mm`, « Rendre permanente » ; dates en heure d'Europe centrale, comme F5.
  ⏳ et infobulle sur l'onglet ; bandeau 5 min avant l'échéance (précision : la minute, au
  rythme de la purge). 4 tests (`tests_temporaires.rs`) dont la purge à horloge simulée.
- 2026-12-19 Review : ACCEPTÉE — rejoué sur 6fc6fe6 (worktree propre) : fmt, clippy -D warnings et tests verts. Purge par le fil d'écriture au lancement puis toutes les 60 s, définitive (D-010) ; onglets des éléments retirés fermés sans « Rouvrir » ; bandeau « N notes temporaires ont expiré. » ; fenêtre Note temporaire (1 h, 1 jour, 1 semaine, 1 mois borné à la fin du mois, date `jj/mm/aaaa hh:mm` validée — 31/02 refusé —, « Rendre permanente ») ; ⏳ et infobulle ; avertissement 5 min avant. Test à horloge simulée (note expirée retirée, gardée, dossier et descendants). Le gel d'écriture d'un onglet échu (`supprimee`) n'efface pas son texte : il est levé si la purge ne retire pas la note (échéance repoussée ailleurs, échec) — chemin non testé. Assumé par D-010 : un texte tapé dans une note temporaire et non écrit à l'échéance disparaît avec elle (bandeau 5 min avant). Mineurs : si l'autre fenêtre purge pendant qu'un onglet d'ici a du texte en attente, la note est recréée par FR-039 (rien de perdu) ; heure d'Europe centrale quel que soit le fuseau du poste ; Échap ferme la fenêtre même quand le focus est ailleurs.
