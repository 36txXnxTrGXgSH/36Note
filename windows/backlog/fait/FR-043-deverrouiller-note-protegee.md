# FR-043 — Notes protégées : déverrouiller pour la session, reverrouiller
- Priorité : P1
- Jalon : M2 · Crates : note36-app · Dépend de : FR-005, FR-030, FR-032
- Taille : S

## Besoin
Une note protégée (créée sur le téléphone, par exemple) doit pouvoir s'ouvrir sur le PC avec son
mot de passe, et se refermer sûrement.

## Critères d'acceptation
- [x] Onglet d'une note verrouillée : cadenas, titre du porteur du verrou (la note ou son dossier),
      champ mot de passe masqué, « Déverrouiller » (Entrée) ; mauvais mot de passe → « Mot de passe
      incorrect » ; dérivation hors du fil d'interface (indicateur d'attente).
- [x] Déverrouillée : note éditable ; ses écritures sont chiffrées (test : le texte tapé n'apparaît
      pas dans `36note.json`).
- [x] Clés en mémoire uniquement ; « Verrouiller tout » (Ctrl+Maj+L) ; tout est reverrouillé à la
      fermeture de l'application et après `config.reverrouillageMinutes` (défaut 15) sans activité ;
      `autoRelock = true` → reverrouillé dès qu'on quitte l'onglet.
- [x] Le mot de passe saisi est effacé de la mémoire après usage.
- [x] `LockInfo.biometric` n'est jamais touché (test).

## Notes techniques
- Poser ou retirer une protection relève de la vue complète (FR-065, FR-066).

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-19 Dépile (application) : livrée — module `onglets::protection` : formulaire de
  l'onglet verrouillé (cadenas, porteur du verrou = la note ou son dossier, mot de passe masqué,
  Déverrouiller / Entrée), dérivation `Trousseau::deverrouiller` sur un fil à part avec
  indicateur, « Mot de passe incorrect » ; saisie en `Zeroizing<String>` effacée après usage et
  état egui du champ retiré ; clé dans le seul trousseau de session, écritures chiffrées par le
  fil d'écriture (test : le texte tapé n'est pas dans `36note.json`) ; `LockInfo` jamais
  réécrit (test : `biometric` inchangé). Reverrouillage par `Demande::Verrouiller`, toujours
  **après** les écritures en file : Fichier > Verrouiller tout, inactivité
  `reverrouillageMinutes` (0 = jamais, valeur que FR-045 écrira pour « jamais »), `autoRelock`
  en quittant l'onglet, fermeture (rien n'est gardé). « Verrouiller tout » est **sans
  raccourci** : D-030 remplace le Ctrl+Maj+L de la fiche (= Supprimer la ligne, D-029).
  4 tests (`tests_protection.rs`), commit 0b2e6ff. Limite : le texte déchiffré d'une note
  refermée quitte la zone de rédaction sans mise à zéro des tampons d'egui (le trousseau, lui,
  efface son cache).
- 2026-12-19 Review : ACCEPTÉE — rejoué sur 3716299 (fmt, clippy -D warnings, tests du workspace verts ; `onglets::tests::echec_d_ecriture_garde_le_texte_et_reessaie` a échoué une fois sous charge puis passé seul : FR-110, sans rapport). Dérivation sur un fil (`Trousseau::deverrouiller`, compatible Android), « Mot de passe incorrect », saisie en `Zeroizing` et état egui du champ retiré à la validation ; écritures chiffrées par le trousseau partagé du fil d'écriture (testé sur `36note.json`) ; `LockInfo` jamais réécrit (testé) ; reverrouillage après les écritures en file (Verrouiller tout, inactivité, `autoRelock`), rien de gardé à la fermeture. « Verrouiller tout » sans raccourci : conforme à D-030. Remarques non bloquantes : un mot de passe tapé puis abandonné (changement d'onglet sans valider) laisse l'historique d'annulation du champ egui en mémoire jusqu'à la fermeture (`effacer_saisie` ne retire pas le `TextEditState`) ; le texte déchiffré quitte les tampons d'egui sans mise à zéro (limite déjà notée).
- 2026-12-19 Dépile (application) : limite des tampons traitée au mieux (commit f66c37c, avec
  FR-066) — au reverrouillage et à la fermeture d'un onglet protégé, `protection::effacer_texte`
  reprend les blocs du document et met leur texte à zéro ; la saisie du mot de passe l'était
  déjà (`Zeroizing`, état egui du champ retiré). Restent libérés sans mise à zéro, faute de
  pouvoir le faire sans `unsafe` : l'historique d'annulation de la zone de rédaction et les
  mises en page gardées en cache par egui.
