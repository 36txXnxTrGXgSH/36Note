# FR-082 — Client du pont (HTTP minimal, appairage)
- Priorité : P2
- Jalon : M4 · Crates : note36-sync · Dépend de : FR-081
- Taille : M

## Besoin
Parler au pont du téléphone (Wi-Fi, câble USB via `adb forward` → `127.0.0.1:8037`, Bluetooth), et
à lui seul : « Réseau : uniquement le pont du téléphone choisi par l'utilisateur » (cahier § 5).

## Critères d'acceptation
- [x] Client HTTP/1.1 écrit à la main sur `TcpStream` : `Host` = ip:port, `X-36-Jeton`,
      `Content-Type: application/json`, `Content-Length`, délais de 15 s, réponse > 32 Mio refusée ;
      aucune crate réseau, aucune résolution DNS.
- [x] Adresse : IPv4 ou IPv6 littérale ou `localhost` (le pont refuse les noms), port 8037 par
      défaut ; toute autre forme refusée avant connexion (test).
- [x] Appairage : `POST /api/appairer {code, nom: "36Note Windows"}` → jeton gardé dans le
      Gestionnaire d'identification (D-011) ; messages du pont relayés tels quels (« Code incorrect », « Trop de codes
      erronés… »).
- [x] Erreurs typées : 401 → `JetonExpire` (réappairer), 403, 404, 409, 413, 415, 423, réseau
      injoignable, réponse illisible.
- [x] Méthodes pour toutes les adresses de FR-081 et celles utiles au connecteur (FR-087).
- [x] Tests avec un faux pont local (`TcpListener` dans le test).

## Question au décisionnaire
Les jetons meurent avec le pont : faut-il les garder seulement en mémoire (réappairer à chaque
lancement) ou sur disque (protégés par DPAPI) ? Et l'application peut-elle lancer elle-même
`adb forward tcp:8037 tcp:8037` quand `adb.exe` est trouvé (sur demande explicite de l'utilisateur) ?

## Réalisation (pour la revue)
- `crates/note36-sync/src/pont.rs` : `AdressePont`, `ClientPont`, `ErreurPont`, types de
  `/api/sync/*` (`EtatSync`, `LectureSync`, `DemandeSync`, `ReponseSync`…), `trouver_adb`,
  `lancer_adb_forward`.
- `crates/note36-sync/src/secrets.rs` : trait `Secrets`, `GestionnaireWindows` (`keyring` 3.6,
  `windows-native` seulement, D-011/D-013 ; seule nouvelle dépendance, avec `windows-sys` et
  `byteorder`), `SecretsEnMemoire`.
- La question est tranchée par D-011 : jeton dans le Gestionnaire d'identification, et
  `adb forward` lancé seulement sur un clic.
- Tests : `pont/tests.rs` (11) contre un faux pont `TcpListener`, avec un test pour chacun de ces
  cas :
  - adresses acceptées et refusées ;
  - appairage et en-têtes ;
  - erreurs par statut ;
  - injoignable et illisible ;
  - réponse trop grande ;
  - délai dépassé ;
  - réponses `chunked` et sans longueur ;
  - lire, appliquer et image ;
  - chemins douteux ;
  - `adb`.

  `secrets.rs` a 1 test, plus 1 test ignoré qui touche le vrai gestionnaire et se lance à la main.
- Clippy et `cargo test --workspace` passent dans un arbre propre.
- Points à regarder :
  - le test réel du Gestionnaire d'identification n'a pas été lancé (il écrit dans le
    gestionnaire de la session) : `cargo test -p note36-sync -- --ignored gestionnaire_windows` ;
  - l'interface (champ adresse, bouton « adb forward », effacement) reste à brancher dans
    note36-app.

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-18 Dépile : livrée — pont.rs + secrets.rs, 12 tests (+1 ignoré), commit d00095d
- 2026-12-19 Review : ACCEPTÉE — client HTTP/1.1 sur `TcpStream`, sans crate réseau ni DNS :
  adresse IPv4/IPv6 littérale ou `localhost` (→ 127.0.0.1 sans résolution, `Host: localhost:port`
  accepté par `WebRouter.hoteAcceptable`), toute autre forme refusée avant connexion ; délais de
  15 s ; réponse plafonnée à 32 Mio (`Content-Length`, `chunked` ou jusqu'à la fermeture) ;
  erreurs typées. Jeton dans le Gestionnaire d'identification (`keyring` 3.6, `windows-native`
  seulement, D-011/D-013), `Zeroizing`. `adb forward` uniquement par `lancer_adb_forward`
  (à appeler sur un clic, l'interface reste à brancher). Les adresses non locales sont
  admises par le client ; c'est le pont qui ne les ouvre qu'avec son réglage (D-004).
  clippy et fmt propres, 892 tests verts à 4903f62.
