# FR-046 — Corbeille : consulter, restaurer, vider
- Priorité : P1
- Jalon : M2 · Crates : note36-app · Dépend de : FR-013, FR-035
- Taille : S

## Besoin
Rendre visible et réversible ce que l'utilisateur, l'IA ou la synchro ont supprimé.

## Critères d'acceptation
- [x] Fenêtre « Corbeille » : liste antéchronologique (titre, date, origine « Vous » / « IA » /
      « Synchronisation », nombre d'éléments) ; « Restaurer », « Supprimer définitivement »
      (confirmation « Cette action est définitive. »), « Vider la corbeille » (confirmation avec le
      nombre d'éléments).
- [x] Éléments protégés : titre seulement.
- [x] Restaurer une note rapide la rouvre en onglet.
- [x] Liste rafraîchie en direct si l'IA supprime pendant que la fenêtre est ouverte.

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-17 Dépile : côté application de D-024 fait — `entretien::Entretien` purge la corbeille
  (`purger_corbeille_selon_config`) au démarrage des deux modes puis chaque jour ; l'écran de la
  corbeille devra appeler `entretien::nettoyer_meta_pc` après chaque suppression.
- 2026-12-18 Décisionnaire : `Operations::supprimer` rend `Suppression { id_entree, avertissement }` (FR-099) : l'interface doit afficher `avertissement` (corbeille illisible remise à zéro, copie gardée).
- 2026-12-19 Décisionnaire : après une restauration, appeler `MetaPc::oublier` pour les ids restaurés (métadonnées PC par défaut), demandé par la revue de FR-052.
- 2026-12-19 Dépile (application) : livrée — fenêtre `onglets::corbeille` (Fichier > Corbeille…) :
  liste antéchronologique (titre, date, origine, nombre ; protégé = titre seul 🔒 via
  `ResumeEntree::protege`), Restaurer, Supprimer définitivement et Vider avec confirmation ; tout
  par le fil d'écriture (`Demande::ListerCorbeille` / `Restaurer` / `Vider`) ; `nettoyer_meta_pc`
  après suppression, `MetaPc::oublier` après restauration ; `Suppression.avertissement` affiché
  (bandeau + fenêtre) ; refus D-031 affiché tel quel ; note rapide restaurée rouverte en onglet ;
  veille de `corbeille.json` pendant que la fenêtre est ouverte. 8 tests (`tests_corbeille.rs`),
  commit cb242af. Note : sous forte charge (plusieurs agents qui compilent), des tests de
  minutage existants (`echec_d_ecriture_garde_le_texte_et_reessaie`, `photo_de_12_mpx…`,
  `surveillance_regroupe_les_rafales`) échouent parfois en parallèle et passent seuls ou avec
  `--test-threads=4`.
- 2026-12-19 Review : ACCEPTÉE — rejoué sur 3716299 : fmt, clippy et tests verts. Liste, restauration et suppression définitive passent par le fil d'écriture ; confirmations « Cette action est définitive. » et nombre d'éléments ; protégé = titre seul (`ResumeEntree::protege`) ; refus D-031 affiché tel quel, entrée gardée (test) ; `MetaPc::oublier` après restauration et `nettoyer_meta_pc` après suppression (test) ; `Suppression.avertissement` remonté au bandeau ; note rapide restaurée rouverte (déchiffrée seulement si son coffre est ouvert, `Contenu::depuis`) ; liste relue en direct. Le chemin `Ok(Some(avertissement))` (corbeille.json illisible) vérifié par un test temporaire non commité : suppression faite, message clair avec la copie gardée. Mineurs : ce chemin mériterait un test permanent au niveau application ; ouvrir la fenêtre efface l'avertissement déjà reçu (il reste dans le bandeau) ; Échap ferme la fenêtre même quand la saisie a le focus ailleurs.
