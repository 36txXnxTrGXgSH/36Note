# Journal des versions

Tenu par l'agent Package, version par version, en français et du point de vue de l'utilisateur.

Chaque version reprend les lignes de son entrée dans `crates/note36-app/src/nouveautes.rs`
(fenêtre « Nouveautés » de l'application) : les deux sont modifiés ensemble.

## 0.1.1 — 20 décembre 2026

- **Nouveau** : installation par un seul fichier, 36Note-Setup-0.1.1.exe : il pose 36Note, ses
  raccourcis et son entrée dans « Applications installées », d’où il se désinstalle. Une
  installation faite avec l’archive de la version 0.1.0 est mise à jour par-dessus.
- **Nouveau** : version portable en un seul fichier, 36Note-Portable-0.1.1.exe : les notes
  vivent à côté du programme, dans 36Note-donnees ; le code du téléphone et la phrase du
  dossier partagé sont à retaper à chaque lancement.
- **Amélioré** : accueil des notes rapides : la liste des notes est centrée sous le titre.
- **Corrigé** : une source de synchro dont le code du téléphone ou la phrase du dossier manque
  n’est plus en erreur : « Saisir le code… » ou « Saisir la phrase… » les redemande, sans
  retirer la source.

## 0.1.0 — 19 décembre 2026

- **Nouveau** : première version de 36Note pour Windows, compagnon de 36Note sur le téléphone :
  deux raccourcis, « 36Note » pour la vue complète et « 36Note Rapide » pour les notes rapides.
- **Nouveau** : les deux icônes de la barre de titre font passer d'une vue à l'autre ; chacune
  retrouve sa taille et sa place.
- **Nouveau** : chaque vue a son thème de couleurs : Sombre, Clair, Nuit bleue ou Sépia.
- **Nouveau** : synchronisation avec le téléphone (36Note Android 1.26) ou par un dossier
  chiffré ; chaque source porte le nom qu'on lui donne, renommable.
- **Nouveau** : zoom du texte par crans réguliers, de 50 à 300 %, avec une barre de zoom en bas
  de la fenêtre.
- **Nouveau** : dans la vue complète, les images s'agrandissent ou rétrécissent aux poignées et
  se déplacent à la souris.
- **Nouveau** : Fichier > « Dossier des notes… » : vos notes peuvent vivre dans le dossier de
  votre choix.
