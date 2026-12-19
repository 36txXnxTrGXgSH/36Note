# FR-108 — Actions de la zone de rédaction encore grisées dans les menus
- Priorité : P1 · Jalon : M2 · Crates : note36-app · Dépend de : FR-035
- Taille : S

## Critères d'acceptation (voir « Retour de revue » de FR-035)
- [x] Coller sans mise en forme (Ctrl+Maj+V).
- [x] Atteindre la ligne (Ctrl+G), avec saisie du numéro et bornes.
- [x] Insérer la date et l'heure (F5), format français.
- [x] Bascule « Retour à la ligne automatique » dans le menu Affichage, mémorisée dans la config.
      *(Mémorisation branchée par 68730fd, voir le journal du décisionnaire ; case cochée par Maintien.)*
- [x] Un raccourci n'accepte plus de modificateur en trop (Ctrl+Maj+N ne fait pas Ctrl+N) — test.
- [x] Une ligne par action dans `menus::vers_action`, entrées livrées dans `menus::TABLE`.

## Journal
- 2026-12-19 Décisionnaire : créée en scindant FR-035 après sa revue.
- 2026-12-19 Dépile : prise en charge.
- 2026-12-19 Dépile : livrée, en revue, commit 4af6147 (sauf la mémorisation du retour à la ligne, ci-dessous).
  - `redaction/` : actions `CollerSansMiseEnForme`, `AtteindreLigne` (fenêtre, bornes 1 à N,
    message « Entrez un nombre entre 1 et N. », Échap annule), `InsererDateHeure` (F5,
    « 19/12/2026 14:05 », heure de Paris), `RetourLigne` (bascule commune aux onglets,
    `EtatBarre::retour_ligne` pour la coche). Raccourcis lus par la zone : Ctrl+G, F5 ;
    Ctrl+Maj+V arrive en `Event::Paste` (déjà du texte brut en mode rapide).
  - `menus.rs` (mes lignes seulement, index privé) : quatre lignes dans `vers_action`, coche de
    « Retour à la ligne automatique » (`Button::selected`), `consommer_exact` (modificateurs
    exacts : Ctrl+Maj+N ne fait plus Ctrl+N), deux tests.
  - **Reste pour l'agent application** (fichiers `onglets/`, `app.rs`, `donnees_pc` — les
    siens, en cours) : mémoriser le réglage dans `config.json` comme le zoom
    (`zoom_rapide`) : lire `redaction::retour_ligne(ctx)` après un changement, et au démarrage
    appeler `redaction::definir_retour_ligne(ctx, valeur)`. Critère 4 coché côté menu, pas
    côté mémorisation.
  - Tests : fenêtre Atteindre (Ctrl+G, hors bornes, Entrée, Échap), F5 (format, heure d'hiver
    et d'été, Maj+F5 sans effet, annulation), retour à la ligne commun aux deux zones et
    coche publiée, Coller sans mise en forme → `RequestPaste` ; `menus` : modificateur en trop
    sans effet, quatre actions branchées.
- 2026-12-19 Dépile (application) : mémorisation du retour à la ligne livrée avec FR-045,
  commit 68730fd — `config.retourLigne` rendu par `redaction::definir_retour_ligne` à
  l'ouverture de la session et à chaque relecture de `config.json` ; une bascule du menu
  Affichage (lue par `redaction::retour_ligne`) est écrite par le fil d'écriture
  (`suivre_retour_ligne`) ; aussi réglable dans Paramètres. Test
  `retour_ligne_memorise_et_relu`.
- 2026-12-19 Review : ACCEPTÉE — rejoué sur 3716299 : fmt, clippy et tests verts. Coller sans mise en forme, Atteindre la ligne (bornes, message, Échap), F5 (format français, heure d'été et d'hiver), bascule cochée dans Affichage, `consommer_exact` (Ctrl+Maj+N ne fait plus Ctrl+N, test). Critère 4 partiel : la mémorisation dans `config.json` (`Config::retour_ligne` existe, mais rien n'appelle `definir_retour_ligne` au démarrage ni ne l'écrit au changement) est confiée à l'agent application par le décisionnaire, pas un motif de refus. Note : F5 donne l'heure de Paris quel que soit le fuseau du poste (choix documenté dans `date_et_heure`).
- 2026-12-19 Décisionnaire : mémorisation du retour à la ligne branchée par 68730fd (app.rs, appels à `definir_retour_ligne` au démarrage et à la relecture de config.json), arrivée après le rejeu de la revue. Critère rempli.
