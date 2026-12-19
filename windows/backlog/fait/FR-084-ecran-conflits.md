# FR-084 — Écran de synchronisation et de conflits
- Priorité : P2
- Jalon : M4 · Crates : note36-app · Dépend de : FR-078, FR-083
- Taille : M

## Besoin
L'écran de la maquette : compteurs, conflits, et les quatre choix Fusionner / Garder le téléphone /
Garder le PC / Garder les deux (cahier § 3).

## Critères d'acceptation
- [x] En-tête « <portée> ↔ Téléphone » (ou le nom du dossier), « analysé à l'instant » ; quatre
      compteurs : copiées vers le PC, copiées vers le téléphone, supprimées, conflits à résoudre.
- [x] Une carte par conflit : titre, pastille « Modifiée des deux côtés » (ou « Supprimée sur … »),
      « Dernier accord : <date> », deux colonnes (téléphone, ce PC) avec leur date et la mention
      « plus récent » (affichage seulement), différences surlignées, « Fusion proposée : … ».
- [x] Boutons : Fusionner (désactivé s'il reste un point bloquant, qui est alors montré) ; Garder le
      téléphone ; Garder le PC ; Garder les deux (une copie titrée « <titre> (PC) » des deux côtés).
- [x] Note protégée : « Déverrouiller et comparer » ; sans mot de passe, seuls « Garder le
      téléphone / le PC / les deux » sont proposés.
- [x] « Plus tard » n'écrit rien ; « Appliquer la synchronisation » désactivé tant qu'un conflit n'a
      pas de choix ; résumé après application.
- [x] Case « Copier sans demander ce qui n'a changé que d'un côté » (mémorisée).
- [x] (D-037) Un élément changé sur le PC depuis l'analyse n'est jamais écrasé : rien d'écrit,
      « relancez l'analyse », conflit à l'analyse suivante (tests moteur et écran).
- [x] (D-037) `EcranSynchro::fermer` oublie le contexte et ses clés.
- [x] Un onglet ouvert se recharge après une synchro du même processus (test).

## Réalisation (pour la revue)
- `crates/note36-app/src/synchro/` (« Fichier › Synchroniser… » ouvre d'abord l'écran des sources,
  FR-085, dont « Synchroniser » ouvre cet écran) :
  - `modele.rs` : modèle pur, testable sans egui. `Modele::construire(analyse, local, accords,
    bases, trousseau, nom, instant)` : compteurs (`Plan::compteurs`), une `Carte` par conflit,
    suppressions massives (D-035). `Carte::choix_permis` : Fusionner seulement si la fusion est
    complète et la note lisible ; `points_bloquants` montrés sinon. `Modele::peut_appliquer` :
    chaque conflit a un choix permis. `choix_moteur` → `synchro::Choix`.
  - Note protégée : les lignes ne sont lues que par le trousseau (coffre ouvert) ; coffre fermé,
    colonnes « Contenu protégé », ni fusion ni aperçu, seuls les trois « Garder ». « Déverrouiller
    et comparer » demande le mot de passe (`Trousseau::deverrouiller`) dans un trousseau propre à
    l'écran, jeté à la fermeture, puis recompose la carte (`Modele::remplacer_carte`).
  - `execution.rs` : analyse (`synchro::analyser` + dates d'accord et bases du registre) et
    application (`synchro::appliquer` des changements d'un seul côté, puis `resoudre_conflit` par
    carte) sur un fil (`Travail`), la connexion voyageant avec le travail. Avant d'appliquer,
    `distant.etat()` est relu : un dossier partagé reconstruit sa liste, que son manifeste final
    reprend.
  - `mod.rs` : la fenêtre egui (phases Analyse, Revue, Application, Résumé, Erreur). « Plus
    tard » ferme sans écrire ; « Appliquer la synchronisation » désactivé tant que
    `peut_appliquer` est faux ; suppressions massives à cocher avant d'appliquer (sinon retenues,
    dites dans le résumé) ; résumé (copiées, supprimées, conflits résolus, refus → « Relancer
    l'analyse »).
  - « Copier sans demander » : `registre::ReglagesSynchro` dans `sync/reglages.json`
    (`lire_reglages`, `modifier_reglages`). Cochée, une analyse sans conflit ni suppression
    massive s'applique sans revue.
- Tests (`synchro/tests.rs`, côté distant en mémoire, egui sans fenêtre) : compteurs, carte et
  différences, fusion à trois voies permise, fusion bloquée refusée, « Garder les deux », note
  protégée (rien dans le modèle sans déverrouillage, comparaison après), suppressions massives,
  « Plus tard » sans écriture, « Copier sans demander » mémorisé et appliqué ; plus
  `registre::tests::reglages_de_synchro_memorises`.
- Écarts : la colonne s'appelle « Téléphone » ou le nom du dossier ; les différences sont
  surlignées par ligne (bloc), pas par mot.

## Retour de revue
Revue du 2026-12-19 (commits 1d00f92 + ed76a4a ; rejeu : voir le journal). Juste : modèle pur
testable (`modele.rs`), aucune ligne d'une note protégée lue hors du trousseau (colonnes
« Contenu protégé » coffre fermé, ni fusion ni aperçu), « Fusionner » permis seulement pour une
fusion complète et lisible, `peut_appliquer` exige un choix permis par carte (bouton désactivé
sinon), « Plus tard » n'écrit rien, seuil D-035 par `synchro::suppressions_massives` avec les
mêmes acceptés que l'application, analyse et application sur un fil (`execution::Travail`),
« Copier sans demander » mémorisé. ed76a4a ne laisse dans `app.rs` / `menus.rs` que les lignes
de la synchronisation (champ, ouverture, affichage, entrée de menu et son compte).

Défauts :

1. **Majeur — une modification faite sur le PC pendant la revue est écrasée sans trace.**
   L'écran garde l'analyse pendant que l'utilisateur lit les cartes (minutes), la fenêtre n'est
   pas modale, puis `execution::appliquer` → `synchro::appliquer` écrit `*place = item.clone()`
   pour chaque `CopierVersLocal` **sans vérifier** que l'élément local est encore celui de
   l'analyse (de même `SupprimerLocal` supprime l'état courant).
   - Scénario : le téléphone a modifié la note N (seulement lui) ; l'utilisateur ouvre
     « Synchroniser… », l'analyse propose N → PC ; pendant la revue il tape dans N (mode rapide,
     enregistré 400 ms plus tard) ou une IA l'écrit par le connecteur ; « Appliquer » → la
     version du téléphone remplace N : la saisie est perdue, ni conflit ni corbeille.
   - Correction attendue : à l'application, dans la transaction, ne toucher un élément que si son
     empreinte locale est encore celle de l'analyse (sinon en attente, « relancez l'analyse ») ;
     ou relancer l'analyse au clic et revenir à la revue si le plan a changé. Test : modification
     locale entre l'analyse et « Appliquer » → rien d'écrasé.

Mineur — trousseau de l'écran : à 1d00f92 il survivait à la fermeture de l'écran de
synchronisation tant que l'écran des sources restait ouvert (rouvrir montrait les cartes
protégées sans mot de passe) ; bbb801c (FR-109) recrée le trousseau dès que l'écran se ferme, ce
qui corrige le scénario. Reste : `EcranSynchro::fermer` garde `contexte`, donc l'ancien
`Arc<Trousseau>` (clé comprise) jusqu'à la synchro suivante — lâcher `contexte` à la fermeture.

Remarques (à traiter avec FR-109 ou à documenter) : le trousseau de l'écran est distinct de
celui de la session : après application, le cache en clair de la session n'est pas oublié
(`oublier_contenu` porte sur le trousseau de l'écran), et les écritures faites par le même
processus sont ignorées par la surveillance — vérifier qu'un onglet ouvert sur une note changée
par la synchro se recharge et ne la réécrit pas avec l'ancien texte.

## Réponse au retour de revue (D-037, commit a57e032)
1. **Écrasement pendant la revue** — `Analyse::empreintes_locales` garde l'empreinte de chaque
   élément du PC à l'analyse. `synchro::appliquer` écarte d'abord tout élément du plan changé
   depuis (`Rapport::modifies_depuis_analyse`, aussi en `en_attente`), puis recontrôle **sous le
   verrou**, dans la transaction, chaque arrivée et chaque rattachement (une saisie enregistrée
   entre le contrôle et la transaction est donc aussi protégée) ; les images d'un élément écarté
   ne sont pas posées. `SupprimerLocal` est écarté de même (l'écriture IA dans une note supprimée
   de l'autre côté reste). `resoudre_conflit` fait le même contrôle avant et sous le verrou.
   L'écran : ligne « N élément(s) modifié(s) sur ce PC pendant la revue, laissé(s) tel(s)
   quel(s) : relancez l'analyse » et bouton « Relancer l'analyse » ; la tâche de fond les compte
   comme conflits. Tests : `modifie_sur_le_pc_pendant_la_revue_jamais_ecrase` (copie et
   suppression, puis conflits à l'analyse suivante),
   `conflit_tranche_sur_une_version_changee_depuis_l_analyse_rien_ecrit`,
   `modifiee_sur_le_pc_pendant_la_revue_laissee_et_signalee` (écran).
- Mineur trousseau : `fermer` met `contexte = None` ; test : après fermeture, l'`Arc<Trousseau>`
  n'a plus que la référence du banc.
- Remarques : vérifié et testé (`onglet_ouvert_recharge_apres_une_synchro_du_meme_processus`).
  La veille de `36note.json` (`veille.rs`, utilisée par la session rapide et la vue complète)
  compare taille et date, elle **ne filtre pas** les écritures du processus (c'est la
  surveillance FR-009, non utilisée par l'interface, qui les filtre) : une synchro de fond sur le
  même magasin fait relire l'onglet, sans texte en attente → rechargé, avec → fusion ou bandeau
  (FR-039). Le cache en clair est rangé par charge chiffrée (`Trousseau::blocs_de`) : une note
  protégée réécrite par la synchro est redéchiffrée, l'ancien clair n'est jamais repris ; il n'y
  a donc rien à oublier dans le trousseau de la session.
- Vérifié dans un worktree propre à 6141ab0 + les fichiers : fmt, clippy `-D warnings`,
  `cargo test --workspace` verts.

## Journal
- 2026-12-13 Feature request : créée.
- 2026-12-19 Dépile : partie moteur faite — `synchro::Choix::GarderLesDeux` (copie « <titre> (PC) » des deux côtés), en plus de `fusion_conflit`, `resoudre_conflit`, `suppressions_massives` déjà livrés (FR-080/083), commit c7d74ff ; reste l'écran egui dans note36-app et son branchement.
- 2026-12-19 Dépile : livrée — écran egui `note36-app::synchro` (compteurs, cartes, quatre choix, déverrouillage, Plus tard, Appliquer, résumé, « Copier sans demander » mémorisé), commits 1d00f92, ed76a4a.
- 2026-12-19 Review : REFUSÉE — rejoué à bbb801c (worktree propre) : fmt, clippy -D warnings, cargo test --workspace verts (note36-app 297). Une modification locale faite pendant la revue (saisie, connecteur IA) est écrasée sans trace à « Appliquer » (copie vers le PC sans contrôle de l'empreinte locale de l'analyse) ; voir Retour de revue.
- 2026-12-19 Dépile : reprise après revue, corrections D-037.
- 2026-12-19 Dépile : corrections D-037 livrées (a57e032) — contrôle des empreintes locales avant écriture, contexte oublié à la fermeture, rechargement des onglets vérifié ; remise en revue.
- 2026-12-19 Review : ACCEPTÉE — empreintes de l'analyse recontrôlées avant écriture puis sous le verrou dans la transaction (`appliquer`, `resoudre_conflit` ; la tâche de fond passe par le même moteur), scénario « saisie / écriture IA pendant la revue » testé côté moteur et écran ; `fermer` lâche le contexte (compte de références testé) ; onglet ouvert rechargé après une synchro du même processus (test). Corrigé en revue (e0beb51) : la condition « appliquer sans revue » ignorait `appareil_change` → ajoutée, test `autre_telephone_jamais_applique_sans_revue_par_l_ecran` (rouge sans la correction). Mineurs : un conflit changé sur le PC pendant la revue est compté deux fois (résumé : `appliquer` + `resoudre_conflit` ; bilan de fond : conflits + modifiés) ; `SupprimerLocal` n'est recontrôlé qu'avant la transaction (fenêtre de quelques ms, vers la corbeille).
