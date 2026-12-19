# FR-096 — Dette du magasin relevée par la revue (FR-007, FR-008, FR-010)
- Priorité : P2 · Jalon : M2 · Crates : note36-core · Dépend de : FR-009
- Taille : M

## Besoin
Solder les défauts mineurs relevés par la revue du magasin (aucune perte de données possible
aujourd'hui, mais des cas limites à durcir avant l'usage quotidien).

## Critères d'acceptation
- [x] Avant d'écrire, le fichier principal est jugé sur son **décodage** (Note36Document) et non
      sur sa seule syntaxe JSON : un `36note.json` bien formé mais indécodable n'est plus copié
      sur le `.bak` (test avec `{"items":5}`).
- [x] Une attente de verrou expirée ne laisse pas de fil bloqué indéfiniment ; des essais répétés
      face à un verrou tenu n'accumulent pas de fils (test : 20 essais expirés, nombre de fils
      borné).
- [x] `lire()` évite de relire et hacher tout le fichier si taille et date n'ont pas changé
      (test de non-relecture).
- [x] Un passage sur le `.bak` pendant `lire`/`modifier` est signalé (événement de surveillance
      FR-009 ou avertissement retourné), jamais silencieux (test).
- [x] Le test « processus tué » attend jusqu'à 1 s (le critère) au lieu de 100 ms.
- [x] Test versionné de la transaction imbriquée : elle échoue en `Occupe` sans bloquer, la
      suivante passe.
- [x] `MetaPc::nettoyer` refuse d'agir sur une base vide (ou l'appelant documenté s'en garde) —
      test.

## Notes techniques
Le nettoyage des fichiers temporaires de `images\` relève de FR-006.

## Journal
- 2026-12-13 Décisionnaire : créée d'après la revue de FR-007/008/010.
- 2026-12-14 Dépile : livrée — tous les critères :
  - copie de secours : le fichier actuel est jugé sur son **décodage** (`Secours { sain }` dans
    `fichiers.rs` ; `enregistrer` décode, `modifier` réutilise le résultat de sa relecture sous
    verrou, sans second décodage) ; test `{"items":5}` par `enregistrer` et par le magasin ;
  - verrou (`magasin/verrou.rs`, nouveau) : attente expirée mise en suspens et reprise par la
    demande suivante, relâchée aussitôt si le verrou arrive quand personne n'attend ; tests :
    20 essais expirés → au plus 1 fil, le fil disparaît quand le verrou est libéré, la demande
    suivante passe ; reprise d'une attente en suspens ;
  - `lire()` : rien n'est relu ni haché si taille et date sont celles de l'instantané (test par
    compteur de relectures) ; `modifier` relit toujours sous verrou ;
  - passage par le `.bak` pendant `lire` / `modifier` : alerte `Changement::DonneesDepuisSecours`
    envoyée aux surveillances du magasin (`Changement::chemin` rend désormais une `Option`) ;
    tests pour `lire` et pour `modifier` ;
  - test « processus tué » : le magasin attend jusqu'à 1 s (une sonde à 100 ms constate d'abord
    que le verrou est tenu) ;
  - transaction imbriquée (même fil, même magasin) : `Occupe` immédiat, versionné
    (`transaction_imbriquee_echoue_sans_bloquer`), la suivante passe ;
  - `MetaPc::nettoyer` refuse une base vide (rend 0, ne touche à rien) ; test.
  Test instable signalé (`surveillance_ignore_nos_ecritures`) : la cause était le défaut de
  FR-009 (une seule empreinte gardée), corrigé et remis en revue à part (commit 41e6e64) ; les
  attentes d'événements sont bornées par condition (10 s au plus). 8 tests ajoutés. Commit
  « FR-096 : Dette du magasin relevée par la revue ».
- 2026-12-14 Review : ACCEPTÉE — rejoué sur 70ce980 (clippy et tests verts). Chaque critère est
  couvert par un test : `{"items":5}` jamais copié sur le `.bak` (par `enregistrer` et par le
  magasin, `Secours { sain }` jugé sur le décodage) ; 20 attentes expirées → au plus 1 fil, fil
  relâché quand le verrou se libère (`verrou.rs` relu : abandon, reprise et relâchement sans
  fuite de verrou) ; `lire()` sans relecture (compteur) ; `DonneesDepuisSecours` envoyé par
  `lire` et `modifier` ; processus tué à 1 s ; transaction imbriquée `Occupe` immédiat ;
  `MetaPc::nettoyer` sur base vide → 0. Petite correction faite par la revue :
  `attente_en_suspens_reprise_par_la_demande_suivante` lisait `fils_vivants() == 0` aussitôt,
  alors que le fil se décompte **après** avoir signalé le verrou obtenu (course sous charge) :
  remplacé par une attente bornée (10 s), comme le test voisin. Défaut mineur restant : ce test ne
  prouve pas que c'est l'attente en suspens qui est reprise (un nouveau fil donnerait le même
  résultat) ; à durcir à l'occasion (`fils_vivants() <= 1` pendant la seconde demande). Risque
  restant : le raccourci de `lire()` (taille + date) peut manquer deux écritures externes de même
  taille dans le même tic d'horloge du système de fichiers (≈ 15 ms sur NTFS, 2 s sur FAT/exFAT
  si le mode fichier vise une clé USB) ; `modifier` relit toujours sous verrou par SHA-256 : aucun
  risque de perte, seulement un affichage en retard jusqu'au changement suivant. Le nettoyage des
  temporaires de `images\` renvoyé à FR-006 n'y est pas fait (relevé dans FR-006).
