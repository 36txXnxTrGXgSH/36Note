# FR-100 — Images : décodage robuste (panique, mémoire)
- Priorité : P2 · Jalon : M2 · Crates : note36-app · Dépend de : FR-037
- Taille : S

## Critères d'acceptation
- [x] Une panique du décodeur est rattrapée (`std::panic::catch_unwind` sur la tâche) : le
      cadre « Image non affichable » s'affiche, le fil est remplacé, l'application continue.
      Fait et testé en débogage ; **bloqué en publication** : `[profile.release] panic = "abort"`
      (Cargo.toml racine) rend `catch_unwind` inopérant — passer à `panic = "unwind"` ou
      l'accepter relève d'une décision (hors de mes fichiers).
      *(Levé par D-029 : `panic = "unwind"` dans `[profile.release]` ; case cochée par Maintien.)*
- [x] Le décodage ne se fait **jamais** sur le fil d'interface, même si les fils de décodage
      sont tombés (ils sont relancés).
- [x] Les dimensions sont lues **avant** décodage ; l'image trop grande est décodée réduite ou
      refusée, de sorte qu'un fil ne dépasse jamais ~600 Mio au total (mesure en test).

## Journal
- 2026-12-17 Décisionnaire : créée d'après la revue de FR-037.
- 2026-12-17 Dépile : livrée — `decodage.rs` : en-tête lu avant décodage, `memoire_estimee` ≤ 600 Mio
  par fil sinon `Echec::TropGrande` (réduction avant conversion RGBA) ; `catch_unwind` par travail
  (panique → « contenu illisible ») ; file gardée par l'équipe, compteur de fils vivants (garde
  `Drop`), fils relancés à chaque demande et relevé, plus de décodage de repli sur le fil
  d'interface. « Mesure » : faute d'allocateur de comptage (il exigerait `unsafe`, interdit), le
  test vérifie la borne calculée et le refus immédiat d'après l'en-tête. 4 tests nouveaux (dont
  panique rattrapée, fil tombé remplacé).
- 2026-12-18 Review : ACCEPTÉE — dimensions lues dans l'en-tête avant décodage, refus
  `TropGrande` si `memoire_estimee` dépasse 600 Mio, réduction avant la conversion RGBA ;
  `catch_unwind` par travail (panique → « illisible ») ; file gardée par l'équipe et compteur de
  fils vivants (garde `Drop`), fils relancés à la demande et au relevé, plus aucun décodage sur
  le fil d'interface. Le critère `catch_unwind` en publication est levé par D-029 (`panic =
  "unwind"` dans `[profile.release]`, vérifié). Remarque : le commentaire de `traiter`
  (decodage.rs) parle encore d'un profil « abort » actuel, à corriger au prochain passage.
  696 tests verts.
