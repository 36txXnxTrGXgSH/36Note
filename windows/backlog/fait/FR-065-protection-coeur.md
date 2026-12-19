# FR-065 — Protection par mot de passe : poser, retirer, déplacer entre coffres
- Priorité : P2
- Jalon : M3 · Crates : note36-core · Dépend de : FR-005, FR-011
- Taille : M

## Besoin
« Protection par mot de passe (chiffrement réel, compatible Android) » (cahier § 1.4) : les
opérations de `NotesViewModel` qui chiffrent et rechiffrent des sous-arbres.

## Critères d'acceptation
- [x] `proteger(id, mot_de_passe, reverrouillage_auto)` (portage de `setLock`) : une note est
      chiffrée ; un dossier devient porteur, ses descendants **non déjà protégés par leur propre
      verrou** reçoivent `lockOwnerId = id` et leurs notes sont chiffrées ; refus si l'élément a déjà
      un `lockOwnerId`.
- [x] `retirer_protection(id)` (clé ouverte requise, portage de `removeLock`) : tout ce que porte ce
      verrou redevient en clair.
- [x] `deplacer` entre coffres (portage de `moveItem`) : sortie d'un coffre → en clair ; entrée →
      chiffré avec la clé du coffre cible ; élément porteur de son propre verrou conservé tel quel ;
      résultats `Verrouille(source|cible)`, `MemeEndroit`, `CibleInvalide`.
- [x] Chaque opération est **une** transaction : un échec au milieu ne laisse aucune note à moitié
      convertie (test par injection d'erreur).
- [x] `LockInfo.biometric` recopié tel quel, jamais modifié.
- [x] Une note protégée par Rust s'ouvre sur Android (vecteur ajouté à `tests/vecteurs/rust/` et
      relu par le test de FR-004).
- [x] Tests de tous les cas de `moveItem`.

## Notes techniques
- Référence : `ui/NotesViewModel.kt` (`setLock`, `removeLock`, `moveItem`, `unlock`).

## Notes de livraison
- Module `note36-core::operations::protection` (`operations/protection.rs`), méthodes de
  `Operations` : `proteger` (+ `proteger_avec` interne), `retirer_protection`,
  `changer_mot_de_passe` (+ `changer_verrou`), `ouvrir`, `fermer`,
  `definir_reverrouillage_auto`, `deplacer` (remplace l'ancien, qui refusait tout élément
  protégé) → `Deplacement::{Fait, MemeEndroit}`.
- Erreurs : `Protege` (désormais « déjà protégé »), `PasProtege`, `MotDePasseVide`,
  `SourceVerrouillee`, `CibleVerrouillee` (les `Verrouille(source|cible)` de la fiche) ; cible
  absente → `Introuvable`, pas un dossier → `PasUnDossier` (comme avant, le connecteur s'en
  sert) ; soi-même ou un descendant → `CibleInvalide`.
- Chaque opération : conversion du sous-arbre sur la copie de `Magasin::modifier`, puis
  `coffres::faire_respecter` sur l'état final ; trousseau mis à jour seulement après
  l'écriture. Clés ouvertes vérifiées contre le verrou en place (clé périmée = coffre fermé).
  Dérivations PBKDF2 hors du verrou du magasin.
- Choix à valider : `changer_mot_de_passe` (demandé par le coordinateur, absent d'Android) efface
  `biometric`, qui chiffre l'ancienne clé ; partout ailleurs il est recopié tel quel. Comme
  Android, `updatedAt` n'avance pas (sauf l'élément déplacé, comme avant). `retirer_protection`
  d'un porteur rangé dans un autre coffre rechiffre son contenu pour ce coffre (D-028) au lieu de
  le laisser en clair comme Android.
- Vecteur `tests/vecteurs/rust/coffre.json` (exemple `vecteurs`, vraies opérations, 210 000
  itérations) relu par `vecteur_coffre_relu` et, côté Android, par `VecteursRustTest`
  (commit local 8badc8e du dépôt Android : fichier copié dans `vecteurs-rust/`, test vert).
- 20 tests (`operations/protection/tests.rs`) : poser (note, dossier avec sous-coffre, refus,
  vrai verrou + ouvrir / fermer), biométrie recopiée, retirer (+ refus, clé périmée, porteur
  dans un autre coffre ouvert / fermé), changer (privé et public), injection d'erreur (note
  indéchiffrable au milieu : retirer, changer, sortir, changer de coffre → rien d'écrit), et tous
  les cas de `moveItem` (introuvable, cibles invalides, même endroit, sources et cibles
  fermées, même coffre, sortie, entrée, d'un coffre à l'autre, porteur entrant avec son verrou).
- Connecteur : `deplacer` rend `Deplacement` (`.map(drop)`), `SourceVerrouillee` /
  `CibleVerrouillee` → refus « dossier protégé ».

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-19 Dépile : prise en charge.
- 2026-12-19 Dépile : livrée — module `protection` (poser, retirer, changer, ouvrir, fermer, déplacer entre coffres), 20 tests, vecteur `coffre.json` relu par Android, commit c49fc9b.
- 2026-12-19 Review : ACCEPTÉE — rejoué sur 8550eb6 puis 3716299 (fmt, clippy -D warnings, tests du workspace verts). Portage fidèle de `setLock` / `removeLock` / `moveItem` (cibles, porteur conservé, `LOCKED_SOURCE` pour un porteur rangé dans un coffre fermé) ; une transaction par opération sur la copie de `Magasin::modifier`, `faire_respecter` sur l'état final, clés revérifiées contre le verrou en place, trousseau touché après l'écriture ; 210 000 itérations, sel 16, `Cle` effacée à la destruction ; aucun journal ni contenu en clair dans les erreurs. Vecteur `coffre.json` identique (hors fins de ligne) à celui du commit Android 8badc8e (test Android non rejoué ici). Choix validés : `biometric` effacé par le seul changement de mot de passe ; rechiffrement pour le coffre englobant au retrait d'un sous-coffre (D-028). Le connecteur garde son trousseau vide : `deplacer` par l'IA ne peut ni sortir ni entrer dans un coffre. Correction mineure de la revue : la doc du module dit aussi que `definir_reverrouillage_auto` avance `updatedAt` (comme `updateItem` d'Android).
