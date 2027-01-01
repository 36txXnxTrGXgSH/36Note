# Journal des versions

Tenu par l'agent Package, version par version, en français et du point de vue de l'utilisateur.

Chaque version reprend les lignes de son entrée dans `crates/note36-app/src/nouveautes.rs`
(fenêtre « Nouveautés » de l'application) : les deux sont modifiés ensemble.

## 0.1.8 — 31 décembre 2026

- **Nouveau** : synchronisation : une note créée sur le téléphone et sur le PC avec le même nom
  n’est plus copiée en double. Choisissez : garder l’une, l’autre, les deux, ou les fusionner
  passage par passage, avec le résultat sous les yeux.
- **Nouveau** : synchronisation : les notes déjà en double sur le PC se trient dans la même
  fenêtre. Une version écartée reste dans la corbeille du PC.
- **Corrigé** : synchronisation : quand le téléphone a coupé puis rouvert son accès PC, le bouton
  « Saisir le code… » s’affiche. Plus besoin de retirer la source.
- **Corrigé** : une note protégée n’est plus lisible ailleurs : ni dans la copie de secours, ni
  dans le journal de l’IA, ni dans l’historique d’annulation.
- **Corrigé** : mot de passe changé sur un autre appareil : le dossier se referme, puis s’ouvre
  avec le nouveau mot de passe, sans rien rendre illisible.
- **Corrigé** : notes impossibles à lire ou à enregistrer : 36Note vous prévient et garde le texte
  tapé.
- **Corrigé** : import d’une sauvegarde : les notes de même titre reviennent toutes, et la version
  la plus récemment modifiée est gardée. Les grandes sauvegardes se relisent.
- **Corrigé** : synchronisation par un dossier partagé : la version mise de côté par votre cloud
  est reprise au lieu de disparaître, et deux PC ne se bloquent plus.
- **Corrigé** : synchronisation d’un dossier protégé dont le mot de passe vient de changer : une
  note qui ne s’ouvre plus attend seule, avec la marche à suivre, sans arrêter le reste.
- **Corrigé** : synchronisation coupée en route, note avec beaucoup de photos, dossiers déplacés
  l’un dans l’autre : elle reprend toute seule, et une photo manquante d’un côté revient de l’autre.
- **Amélioré** : synchronisation avec le téléphone : ce qui n’a pas pu passer est montré. Mettez
  aussi à jour 36Note sur le téléphone (1.28).
- **Corrigé** : tableaux : tout ce que vous tapez va dans la case ouverte, les retours à la ligne
  restent, et un tableau coupé se recolle tel quel.
- **Corrigé** : images : une seule copie au collage, et la page ne se ferme plus avant qu’elles
  soient enregistrées.
- **Amélioré** : grands collages, tris et longues notes : la fenêtre ne reste plus figée.
- **Corrigé** : note temporaire sortie de la corbeille : elle revient pour de bon.
- **Amélioré** : installation : fermer la fenêtre pendant le travail ne le coupe plus, et la mise
  à jour garde l’ancienne version jusqu’à ce que la nouvelle soit en place.

## 0.1.7 — 22 décembre 2026

- **Nouveau** : vue complète : clic droit sur un dossier, une section ou un groupe de pages,
  « Déplacer vers » : une section devient un dossier de la colonne de gauche, un dossier devient
  la section d’un autre, ou un groupe de pages dans une section. Tout son contenu suit.
- **Nouveau** : vue complète : « Nouveau groupe de pages » dans le clic droit d’une section ou
  d’un groupe. Les groupes se replient dans la colonne des pages et peuvent contenir d’autres
  groupes, sans limite de niveaux.
- **Nouveau** : les groupes de pages ont leur clic droit : renommer, couleur, déplacer,
  protéger, supprimer.

## 0.1.6 — 22 décembre 2026

- **Nouveau** : tableaux : Entrée dans la dernière colonne ajoute une ligne juste dessous et
  place le curseur dans sa première cellule.
- **Nouveau** : tableaux : un curseur se pose à droite du tableau (clic à sa droite, ou la flèche droite au
  bout de la dernière cellule) ; Entrée y ouvre une ligne sous le tableau.
- **Nouveau** : tableaux : des lignes entières choisies se suppriment avec Retour arrière (des
  colonnes entières aussi) ; Suppr efface seulement le texte des cellules choisies.
- **Corrigé** : on peut toujours écrire sous un tableau, même placé en fin de note.
- **Corrigé** : notes rapides : une sélection de mots et de tableaux s’efface d’un coup (Retour
  arrière ou Suppr) ; Ctrl+Z rend le texte et les tableaux.
- **Amélioré** : vue complète : effacer une sélection qui prend des tableaux ou des images ne
  demande plus de confirmation ; Ctrl+Z rattrape tout en une fois.

## 0.1.5 — 22 décembre 2026

- **Nouveau** : une image se colle dans une cellule de tableau (Ctrl+V, « Coller » ou
  glisser-déposer), en note rapide comme dans la vue complète. Une cellule peut garder son texte
  et plusieurs images ; les poignées les agrandissent et la colonne s’élargit. Même format que
  36Note Android 1.27.
- **Nouveau** : notes rapides : le bouton « Tableau » ouvre la même grille que la vue complète.
  Survolez pour choisir « Tableau de L × C », cliquez pour l’insérer ; case « Ligne d’en-tête ».
  La grille se règle aussi au clavier (flèches, Entrée, Échap).
- **Nouveau** : notes rapides : souligné (Ctrl+U), couleur du texte, surlignage et « Effacer la
  mise en forme » dans la barre ; « Effacer la mise en forme » aussi dans le clic droit.
- **Nouveau** : clic droit sur une image : couper, copier, supprimer, enregistrer sous…, taille
  (d’origine, ajuster à la largeur, 50 %, 200 %), faire pivoter, aligner, monter ou descendre
  d’une ligne, remplacer l’image. Le bas du menu donne ses dimensions, son format et son poids.
  Maj+F10 l’ouvre au clavier quand l’image est choisie.
- **Amélioré** : les liens s’affichent dans leur couleur, sans soulignement ; ils se soulignent
  seulement au passage de la souris (ou si vous les avez soulignés vous-même).
- **Corrigé** : notes rapides : les poignées d’une image la réduisent ou l’agrandissent de
  nouveau ; un double-clic la remet à sa taille d’origine.
- **Corrigé** : le texte est centré en hauteur dans sa ligne, au milieu de la bande de
  sélection ; les numéros de ligne restent alignés sur le texte.

## 0.1.4 — 21 décembre 2026

- **Nouveau** : menu « Styles », dans le ruban et dans la barre des notes rapides : code en
  ligne, machine à écrire, surligneur, petit, majuscules, chapeau et bloc de code. Un second
  appui retire le style ; « Effacer les styles » (Ctrl+Espace) les retire tous.
- **Nouveau** : clic droit dans une note (notes rapides et vue complète) : Annuler, Couper,
  Copier, Coller, Coller sans mise en forme, et les sous-menus Casse, Lignes (dupliquer, monter,
  descendre, trier, retirer les doublons) et Insérer (date, case à cocher, séparation). Maj+F10
  l’ouvre au clavier.
- **Corrigé** : notes rapides : une image se colle (Ctrl+V) ou se dépose dans la note ; elle se
  sélectionne d’un clic, se copie et s’efface.
- **Corrigé** : une image collée garde sa taille d’origine : une capture d’écran se revoit à la
  même taille qu’à l’écran, même plus large que la page. Les poignées l’agrandissent jusqu’à
  quatre fois ; un double-clic ou « Taille d’origine » la remet comme avant.

## 0.1.3 — 21 décembre 2026

- **Nouveau** : les caractères japonais, chinois, coréens, grecs et russes, les symboles et les
  émojis (en noir et blanc) s’affichent : 36Note emprunte à la demande les polices de Windows,
  sans rien copier. L’arabe et l’hébreu restent sans liaison des lettres ni sens de droite à
  gauche.

## 0.1.2 — 20 décembre 2026

- **Nouveau** : 27 thèmes rangés par catégorie (Classiques, Sombres, Clairs, Pastels, Néons,
  Nature, Contraste élevé, Noir pur), choisis sur une grille d’aperçus dans « Thème et
  couleurs » (Ctrl+Maj+K), pour chaque vue.
- **Nouveau** : les nouveaux thèmes prennent la teinte de votre choix : elle s’essaie en direct
  et n’est enregistrée qu’à « Valider la teinte ». Les quatre thèmes d’origine et vos couleurs
  personnalisées ne changent pas.
- **Amélioré** : un onglet que l’on glisse flotte sous la souris et les autres s’écartent pour
  lui faire place (notes rapides et sections de la vue complète) ; Échap le remet à sa place.
- **Amélioré** : notes rapides : le bouton « + » est juste après le dernier onglet.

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
