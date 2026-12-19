# FR-102 — Android : écriture des avis de suppression toujours atomique
- Priorité : P2 · Jalon : M4 · Crates : — (dépôt Android) · Dépend de : FR-075
- Taille : XS

## Critères d'acceptation
- [x] Le repli utilisé quand le renommage échoue dans `Suppressions.kt` reste atomique (copie de
      secours écrite d'abord, puis remplacement ; relecture de la copie si le principal est
      abîmé) — test.
- [ ] Entrée `Changelog.kt` : reporté à la livraison (D-022).

## Réalisation (pour la revue)
Dépôt Android, commit e0d162e. `data/Suppressions.kt` : si le renommage du temporaire échoue, la
copie de secours `.bak` reçoit d'abord le **nouvel** état, puis le principal est effacé et remplacé
(renommage retenté, sinon écriture directe). À tout instant un fichier est entier : l'ancien
principal pendant l'écriture de la copie, la copie pendant le remplacement ; `lire` relit déjà la
copie quand le principal est illisible ou absent. Le renommage est injectable (paramètre
`renommer`, placé avant `horloge` pour garder les appels `Suppressions(f) { horloge }`).
Test `renommage impossible, la copie de secours recoit le nouvel etat d abord` (état de la copie
observé au moment du remplacement, principal tronqué puis absent). Suite Android : 334 tests,
0 échec, 7 sautés.

## Journal
- 2026-12-17 Décisionnaire : créée d'après la revue de FR-075.
- 2026-12-17 Dépile : livrée — repli atomique dans `Suppressions.kt`, test ; suite Android verte
  (334 tests) ; dépôt Android commit e0d162e ; Changelog reporté (D-022).
- 2026-12-18 Review : ACCEPTÉE — si le renommage échoue : copie de secours écrite, ancien fichier
  retiré puis renommage retenté, à défaut écriture directe ; `renommer` injectable pour le test.
  Suite Android sur e0d162e : 334 tests, 0 échec, 7 sautés. Remarque mineure : le temporaire
  reste si l'écriture de la copie de secours lève une exception (sans perte de données).
