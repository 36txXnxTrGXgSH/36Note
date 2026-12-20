# Apparence : thèmes, teintes et contraste

À lire avant de toucher à `crates/note36-app/src/theme/` ou à l'écran « Thème et couleurs »
(`reglage_couleurs/`). Fiches : FR-025 (moteur), FR-090 (écran), FR-125 / D-052 (bandes),
FR-134 (ambiances calculées, sur le modèle de 36Music).

## Le modèle

Chaque interface (vue complète, notes rapides) a **son** thème, rangé dans `config.json` :

```json
"themes": {
  "complete": { "prereglage": "ocean", "teinte": 120, "surcharges": {} },
  "rapide":   { "prereglage": "sombre", "surcharges": { "fond": "#15171c" } }
}
```

- `prereglage` : la clé du thème choisi (liste plus bas).
- `teinte` (degrés, 0 à 359) : seulement pour un thème calculé dont l'utilisateur a choisi la
  teinte ; absente, le thème prend sa teinte par défaut. Valeur mal formée : ignorée et
  réécrite telle quelle, sans rendre illisibles les autres réglages.
- `surcharges` : couleurs choisies une par une (25 jetons, `#rrggbb`), posées **par-dessus**
  le thème, quel qu'il soit.

Changer de thème oublie la teinte de l'ancien ; l'écran « Thème et couleurs » efface aussi les
couleurs personnalisées, après confirmation.

### Deux sortes de thèmes

1. **Les quatre thèmes d'origine** (Sombre, Clair, Nuit bleue, Sépia) : couleurs écrites à la
   main dans `prereglages.rs`, **inchangées** par FR-134 (un test compare chaque octet).
2. **Les ambiances calculées** (`ambiances.rs`) : une ambiance ne porte **aucune couleur**,
   seulement un caractère — famille de fonds (sombre, clair, noir pur, contraste élevé
   sombre ou clair), saturation des accents, saturation des fonds, décalage de clarté de
   l'accent, écart du second accent — combiné à une **teinte** libre. Chaque ambiance a ainsi
   tout le cercle des teintes.

⚠️ Ne pas écrire de nouveaux thèmes à la main : 23 ambiances × 2 interfaces × 25 jetons
feraient plus de mille constantes dont personne ne vérifierait les contrastes.

### Le calcul : viser la luminance, pas la clarté

`teinter(teinte, saturation, luminance)` cherche par dichotomie la clarté TSL qui atteint la
**luminance relative** demandée — celle du calcul de contraste WCAG ; `nuance` fait de même à
partir d'une clarté perceptive CIE L\*. À clarté TSL égale, un jaune éclaire deux fois plus
qu'un bleu : fixer la clarté donnerait des thèmes lisibles pour certaines teintes et illisibles
pour d'autres. En visant la luminance, un « Néon » jaune et un « Néon » bleu ont **les mêmes**
contrastes, par construction.

Les clartés visées sont rassemblées par famille de fonds dans `Cibles` (`SOMBRE`, `CLAIR`,
`NOIR_PUR`, `CONTRASTE_SOMBRE`, `CONTRASTE_CLAIR`) : elles seules décident des contrastes et
des écarts entre bandes. Celles de `SOMBRE` et `CLAIR` reprennent les clartés mesurées des
thèmes Sombre et Clair.

- La **vue complète** prend l'accent sur la teinte choisie, les **notes rapides** sur la teinte
  secondaire (teinte + écart), comme Sombre distingue déjà les deux vues (lavande / ambre).
- Le texte posé sur l'accent suit la lumière de l'accent (sombre sur un accent clair, clair sur
  un accent sombre), jamais celle du thème.
- Les couleurs d'état (succès, avertissement, erreur) gardent des teintes fixes (vert, ambre,
  rouge) : elles gardent leur sens quelle que soit la teinte.
- Noir pur : tous les fonds à `#000000` ; seuls le ruban, le survol et la sélection s'en
  détachent.

## Le garde-fou

`theme/tests_ambiances.rs` mesure **chaque thème × 12 teintes (de 30 en 30°) × 2 interfaces**,
puis reprend les thèmes calculés sur **tout le cercle, degré par degré** (360 teintes × 2
interfaces), où le texte secondaire et les liens sont en plus tenus à 4,5:1 sur toutes les
surfaces, sélection et survol compris (revue, D-059) :

| Contrôle | Seuil |
| --- | --- |
| Texte, texte secondaire, texte atténué, liens, numéros de ligne sur chaque surface où ils se posent (fond, panneaux, page, colonne, ruban, survol, ligne courante, barre d'état…) | 4,5:1 |
| Texte sur la sélection, sur la sélection estompée (50 %), sur le surlignage de recherche (accent à 35 %) | 4,5:1 |
| Texte sur l'accent ; succès, avertissement, erreur sur le fond et la page | 4,5:1 |
| Icônes (texte secondaire) sur la barre de titre et le survol ; texte atténué sur le ruban, la sélection et le survol ; accent sur chaque fond ; couleurs d'état sur les panneaux et la barre d'état | 3:1 |
| Barre de titre / ruban / page (D-052) | 5 de L\* |
| Survol / ruban | 4 de L\* |
| Sélection / page | 8 de L\* |

`theme/tests_lisibilite.rs` complète par des **captures de contrôle par rendu hors écran** : les
vrais écrans (notes rapides, vue complète avec ruban et barre d'état, fenêtres Paramètres,
Corbeille, Nouveautés, Thème et couleurs) sont dessinés par egui sans fenêtre, dans chaque thème,
à sa teinte par défaut et à la teinte opposée ; chaque texte peint est mesuré contre le fond
réellement peint sous lui : 4,5:1 pour le texte et le texte secondaire (et les liens des thèmes
calculés), 3:1 pour le reste (texte atténué, icônes, bouton désactivé qu'egui estompe exprès). Avec `NOTE36_APERCUS=<dossier>`, le même test écrit des captures PNG
(rastériseur logiciel des maillages d'egui) pour un contrôle à l'œil.

Ajouter une ambiance, c'est ajouter une ligne à `Prereglage::genre` et laisser les tests juger.

## L'écran « Thème et couleurs » (Ctrl+Maj+K)

- Onglets « Vue complète » / « Notes rapides » : chaque interface se règle à part.
- **Grille de vignettes** rangée par catégorie : chaque vignette est peinte avec son thème
  (barre de titre, ruban, page, texte, accent), dans l'interface réglée.
- **Barre des teintes** pour un thème calculé : ses bandes sont peintes avec l'accent
  **réellement calculé** pour chaque teinte (une ambiance peu saturée donne une barre presque
  grise : c'est ce qu'on obtiendra). La teinte essayée se voit tout de suite, dans l'écran et
  dans la fenêtre principale, mais n'est **enregistrée qu'à « Valider la teinte »** ;
  « Annuler », un changement d'interface ou la fermeture de l'écran rendent l'ancienne.
- Aperçu de l'interface, puis les 25 couleurs une par une (surcharges), avec les
  avertissements de contraste.

La fenêtre « Paramètres » des notes rapides propose les mêmes thèmes dans une liste rangée par
catégorie (teinte par défaut).

## Les thèmes

| Catégorie | Thème (clé) | Caractère | Teinte par défaut |
| --- | --- | --- | --- |
| Classiques | Sombre (`sombre`) | Gris anthracite, celui de la maquette (défaut) | — |
| | Clair (`clair`) | Blanc et gris très clairs | — |
| | Nuit bleue (`nuitBleue`) | Bleu marine profond | — |
| | Sépia (`sepia`) | Papier ancien, encre brune | — |
| Sombres | Graphite (`graphite`) | Gris neutres, accent discret | 210° |
| | Minuit (`minuit`) | Bleu nuit, accent vif | 228° |
| | Gothique (`gothique`) | Rouge sourd sur noir | 350° |
| | Expresso (`expresso`) | Brun chaud, crème et caramel | 28° |
| Clairs | Papier (`papier`) | Blanc cassé, accent sobre | 40° |
| | Ciel (`ciel`) | Bleu clair et lumineux | 205° |
| | Lin (`lin`) | Toile naturelle, tons chauds | 35° |
| Pastels | Pastel (`pastel`) | Couleurs poudrées | 200° |
| | Dragée (`dragee`) | Rose tendre | 330° |
| | Lavande (`lavande`) | Mauve apaisant | 265° |
| | Menthe (`menthe`) | Vert d'eau | 155° |
| Néons | Néon (`neon`) | Accents électriques sur fond coloré | 185° |
| | Cyberpunk (`cyberpunk`) | Enseignes dans la nuit | 300° |
| | Rétro 80 (`retro80`) | Magenta et cyan des cassettes | 315° |
| | Électrique (`electrique`) | Bleus et violets sous tension | 250° |
| Nature | Forêt (`foret`) | Verts profonds et mousse | 140° |
| | Océan (`ocean`) | Du turquoise au bleu profond | 195° |
| | Sable (`sable`) | Dunes et coquillages | 42° |
| | Prairie (`prairie`) | Herbe tendre au soleil | 95° |
| Contraste élevé | Contraste sombre (`contrasteSombre`) | Blanc sur noir, accent jaune | 55° |
| | Contraste clair (`contrasteClair`) | Noir sur blanc, accent bleu | 230° |
| Noir pur (AMOLED) | Noir pur (`noirPur`) | Fonds noirs, accent sobre | 210° |
| | Noir pur vif (`noirPurVif`) | Fonds noirs, accents néon | 330° |

Une version plus ancienne de 36Note qui lit une clé qu'elle ne connaît pas prend Sombre (avec
un avertissement) et garde le réglage tel quel dans `config.json`.
