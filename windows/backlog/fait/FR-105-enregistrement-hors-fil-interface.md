# FR-105 — Enregistrement des notes rapides hors du fil d'interface
- Priorité : P1 · Jalon : M2 · Crates : note36-app · Dépend de : FR-039
- Taille : S

## Besoin
FR-039 écrit sur le fil de l'interface : si un autre processus garde le verrou du magasin, la
fenêtre peut se figer jusqu'à 5 s.

## Critères d'acceptation
- [x] Les écritures (délai de 400 ms, fermeture d'onglet, bascule, fermeture de fenêtre) passent
      par un fil dédié ; l'interface reste fluide (< 16 ms par image) même verrou tenu 5 s (test).
- [x] L'ordre des écritures d'une même note est garanti ; aucun texte perdu si une nouvelle
      frappe arrive pendant une écriture en cours (test).
- [x] À la fermeture de la fenêtre, l'application attend la fin des écritures (borne 10 s, puis
      message), sans jamais quitter avec du texte non écrit sans prévenir.
- [ ] Fin de session Windows : vérifiée (la demande de fermeture déclenche bien l'écriture).
      → **Vérifiée : non relayée** (voir « Décision demandée »).

## Décision demandée (critère 4)
winit 0.30.13 ne traite ni `WM_QUERYENDSESSION` ni `WM_ENDSESSION` (aucune occurrence dans ses
sources) et Windows n'envoie pas `WM_CLOSE` à la déconnexion : `close_requested` n'est **pas**
levé, ni `App::save` appelé. Ce qui protège aujourd'hui : l'écriture 400 ms après la dernière
frappe, sur le fil d'écriture, qui tourne tant que Windows n'a pas terminé le processus ; le
risque se limite au texte tapé moins de 400 ms avant la déconnexion (ou à une écriture en échec
à ce moment-là). S'abonner à ces messages demande de sous-classer la fenêtre
(`SetWindowSubclass` sur le HWND de `raw-window-handle`), donc du code `unsafe`, interdit par
`unsafe_code = "forbid"`. Options : (a) accepter et documenter ; (b) autoriser un petit module
`unsafe` isolé (`#![allow(unsafe_code)]` local, lint passé de `forbid` à `deny`) qui répond
`FALSE` + `ShutdownBlockReasonCreate` le temps d'écrire ; (c) attendre une version de winit
qui relaie ces messages.

## Journal
- 2026-12-18 Décisionnaire : créée d'après le rapport de FR-039.
- 2026-12-18 Dépile (application) : livrée avec la correction de FR-039, commit ad7e363 —
  `onglets/ecrivain.rs` : un fil `36note-ecriture`, file `mpsc` ordonnée (texte d'une note,
  onglets de `config.json`, nouvelle note), réponse → `request_repaint` ; magasin et trousseau en
  `Arc`. Une écriture par note à la fois (`Contenu::en_vol`, point `EnCours`) : ordre garanti,
  chaque écriture part de la version rendue par la précédente ; frappe pendant l'écriture
  gardée, la note repart ; après une fusion, le texte envoyé devient l'origine de la suivante.
  Fermeture d'onglet asynchrone (se ferme à la réponse ; échec ou conflit → reste au premier
  plan). Note supprimée ailleurs recréée par le fil. `fermeture.rs` : `CancelClose`, attente
  ≤ 10 s, puis fenêtre « Réessayer » / « Fermer sans enregistrer… » (confirmation) / « Annuler ».
  Tests : `interface_fluide_pendant_que_le_verrou_est_tenu` (2 s d'images à 60/s verrou tenu,
  pire image < 16 ms, Ctrl+S, onglets, Ctrl+N, fermeture compris), `frappe_pendant_une_ecriture_…`,
  `fusion_pendant_une_ecriture_garde_les_frappes`, `le_fil_execute_les_demandes_dans_l_ordre`,
  4 tests de `fermeture`, tests FR-039 adaptés. clippy `-D warnings` et `cargo test --workspace`
  verts (copie isolée HEAD + ces fichiers). Lancement réel (données temporaires, fermeture
  automatique) : onglets écrits par le fil avant la fermeture. Points ouverts : critère 4
  (décision demandée ci-dessus) ; l'ouverture de la session (dossier rapide, première note), la
  purge quotidienne (`entretien`) et l'écriture des thèmes restent sur le fil de l'interface ;
  en vue complète, le bandeau de conflit n'est pas visible (la fenêtre de fermeture liste les
  notes, « Annuler » puis bascule en notes rapides).
- 2026-12-19 Review : ACCEPTÉE (critère 4 renvoyé au décisionnaire) — fil `36note-ecriture` :
  toutes les écritures (note, onglets, création, suppression, zoom) passent par une file
  ordonnée ; une seule écriture en vol par note (jeton), donc ordre garanti. Une frappe pendant
  l'écriture garde le texte : `generation_enregistree` = génération envoyée ; après une fusion,
  le texte envoyé devient l'origine et la prochaine écriture refusionne. Pas de fil : écriture
  directe en secours ; `Drop` attend le fil, sauf abandon confirmé. Critère 4 : winit 0.30 ne
  relaie pas `WM_QUERYENDSESSION`, et le corriger demande de l'`unsafe` (interdit) : décision
  (a/b/c) à prendre par le décisionnaire, hors du pouvoir de l'agent. Remarque : une panique
  dans le fil d'écriture (`panic = "unwind"`) l'arrête sans réponse à la demande en vol. L'onglet
  reste alors « en vol » : le texte est gardé en mémoire et la fermeture le signale, mais il
  n'est plus écrit. Un `catch_unwind` autour d'`executer` (réponse `Erreur`) fermerait ce cas.
  clippy et fmt propres, 892 tests verts à 4903f62.
