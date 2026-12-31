package com.note36.app.data

/** Nature d'une ligne de nouveautés : elle décide de la pastille affichée. */
enum class GenreNote { NOUVEAU, AMELIORE, CORRIGE }

/** Une ligne de la liste des nouveautés. */
data class LigneNote(val genre: GenreNote, val texte: String)

/** Ce qui a changé dans une version. */
data class VersionNote(
    val code: Int,
    val nom: String,
    val date: String,
    val lignes: List<LigneNote>
)

/**
 * Ce qui a changé, version par version.
 *
 * ## ⚠️ À tenir à jour à CHAQUE livraison
 * Une entrée doit être ajoutée ici en même temps que l'on incrémente `versionCode` dans
 * `app/build.gradle.kts`. Oublier ne casse rien de visible à la compilation — l'application se
 * contentera de n'afficher aucune nouveauté — ce qui est précisément ce qui rend l'oubli facile.
 * `ChangelogTest` échoue si la version en cours de construction n'a pas son entrée.
 *
 * ## Ce qu'on écrit ici
 * Ce que l'utilisateur constate, pas ce que le code fait. « Les images peuvent être
 * redimensionnées au doigt », pas « ajout du champ `scale` à `ImageRef` ». Une ligne par
 * changement, à l'infinitif ou au présent, sans jargon.
 */
object Changelog {

    /** De la plus récente à la plus ancienne : c'est l'ordre d'affichage. */
    val versions: List<VersionNote> = listOf(
        VersionNote(
            code = 30,
            nom = "1.28",
            date = "31 décembre 2026",
            lignes = listOf(
                LigneNote(
                    GenreNote.CORRIGE,
                    "Vos notes sont mieux gardées : un fichier abîmé ou un téléphone plein ne fait plus rien " +
                        "perdre, et l'application vous prévient."
                ),
                LigneNote(
                    GenreNote.CORRIGE,
                    "Une note modifiée depuis le PC pendant que vous l'écrivez sur le téléphone n'est plus " +
                        "écrasée : les deux versions sont gardées."
                ),
                LigneNote(
                    GenreNote.CORRIGE,
                    "Notes protégées : elles se referment toujours quand vous quittez l'application, ne se " +
                        "voient plus dans les applications récentes, et leur ancien texte disparaît aussitôt de " +
                        "la copie de secours."
                ),
                LigneNote(
                    GenreNote.AMELIORE,
                    "La protection d'un dossier se retire depuis ce dossier, et plus depuis une de ses notes : " +
                        "le menu de la note dit lequel la protège."
                ),
                LigneNote(
                    GenreNote.CORRIGE,
                    "Import d'une sauvegarde : les photos reviennent, les notes de même titre aussi, et la " +
                        "version la plus récemment modifiée est gardée. Refaire l'import remet les photos qui " +
                        "manquent."
                ),
                LigneNote(
                    GenreNote.AMELIORE,
                    "Les grandes sauvegardes, avec beaucoup de photos, s'enregistrent et se relisent. Vous " +
                        "pouvez continuer à utiliser 36Note pendant ce temps."
                ),
                LigneNote(
                    GenreNote.CORRIGE,
                    "Dans le navigateur du PC : aucun texte perdu si la connexion se coupe, si la session " +
                        "expire ou si vous tapez pendant l'envoi d'une photo."
                ),
                LigneNote(
                    GenreNote.AMELIORE,
                    "Synchronisation avec le PC : un dossier protégé passe en entier, même après un " +
                        "changement de mot de passe, et une photo manquante revient du PC. Mettez aussi " +
                        "à jour 36Note sur le PC (0.1.8)."
                ),
                LigneNote(
                    GenreNote.CORRIGE,
                    "Widget : dernières lettres tapées toujours enregistrées, plus de lignes en double."
                ),
                LigneNote(
                    GenreNote.AMELIORE,
                    "Lecteur d'écran : couleurs, interrupteurs et choix sont lus avec leur nom. Sur un petit " +
                        "écran, le clavier ne cache plus le bouton « Protéger »."
                )
            )
        ),
        VersionNote(
            code = 29,
            nom = "1.27",
            date = "22 décembre 2026",
            lignes = listOf(
                LigneNote(
                    GenreNote.NOUVEAU,
                    "Menu « Styles » dans le ruban de la page, comme sur 36Note pour Windows : code en ligne, " +
                        "machine à écrire, surligneur, petit, majuscules, chapeau, bloc de code et « Effacer les " +
                        "styles ». Chaque entrée est dessinée dans son style et cochée quand il est posé ; un " +
                        "second appui le retire."
                ),
                LigneNote(
                    GenreNote.NOUVEAU,
                    "Bloc de code : une bande grise en chasse fixe, sans retour à la ligne automatique, qui " +
                        "défile de côté. Entrée y ajoute une ligne ; sur la dernière ligne vide, elle en fait " +
                        "sortir ; Tab y met quatre espaces. Ce qu'on y colle reste du texte brut."
                ),
                LigneNote(
                    GenreNote.NOUVEAU,
                    "Majuscules à l'affichage seulement : le texte enregistré, la copie et la recherche gardent " +
                        "les lettres telles qu'elles ont été tapées."
                ),
                LigneNote(
                    GenreNote.NOUVEAU,
                    "Images dans les cellules d'un tableau, sous le texte de la cellule : « Image » ou « Coller » " +
                        "dans le bandeau d'une cellule choisie sur le téléphone, Ctrl+V d'une capture dans une " +
                        "cellule depuis le PC. Elles se redimensionnent par leurs coins, se suppriment par leur " +
                        "croix, suivent leur cellule quand on insère ou trie, et passent par la synchronisation " +
                        "avec 36Note pour Windows."
                ),
                LigneNote(
                    GenreNote.NOUVEAU,
                    "Les mêmes styles dans l'accès depuis un PC, avec les raccourcis de Windows : Ctrl+Maj+E, " +
                        "Ctrl+Maj+M, Ctrl+Maj+H, Ctrl+Maj+virgule, Ctrl+Maj+U, Ctrl+Maj+P, Ctrl+Maj+C et Ctrl+Espace."
                ),
                LigneNote(
                    GenreNote.AMELIORE,
                    "Export et import Markdown et HTML : le code en ligne, les blocs de code, la machine à " +
                        "écrire, les majuscules et le chapeau passent d'une application à l'autre."
                ),
                LigneNote(
                    GenreNote.AMELIORE,
                    "Une note mise en forme sur le PC garde ses styles sur le téléphone, et la synchronisation " +
                        "les transmet sans rien changer aux autres notes."
                ),
                LigneNote(
                    GenreNote.CORRIGE,
                    "Avec un clavier physique, Tab dans un paragraphe ajoute une tabulation au lieu d'insérer un " +
                        "tableau vide."
                )
            )
        ),
        VersionNote(
            code = 28,
            nom = "1.26",
            date = "19 décembre 2026",
            lignes = listOf(
                LigneNote(
                    GenreNote.NOUVEAU,
                    "Synchronisation avec 36Note pour Windows : le PC et le téléphone échangent toute la base " +
                        "(dossiers, notes, images) et ne se transmettent que ce qui a changé. Elle passe par " +
                        "l'accès depuis un PC, ouvert sur le téléphone et appairé avec son code ; le PC ne peut " +
                        "rien modifier sans « Autoriser la modification depuis le PC »."
                ),
                LigneNote(
                    GenreNote.NOUVEAU,
                    "Par défaut, la synchronisation ne passe que par le câble USB. Le Wi-Fi ou le Bluetooth " +
                        "ne sont admis qu'après avoir activé « Autoriser la synchronisation par le Wi-Fi ou le " +
                        "Bluetooth », qui prévient que la liaison n'est pas chiffrée. Dans tous les cas, le PC " +
                        "doit présenter le jeton obtenu avec le code d'appairage."
                ),
                LigneNote(
                    GenreNote.NOUVEAU,
                    "Les notes protégées voyagent toujours chiffrées : le téléphone ne les déchiffre jamais " +
                        "pour les envoyer au PC, même quand leur dossier est ouvert."
                ),
                LigneNote(
                    GenreNote.CORRIGE,
                    "Correction de sécurité : un import .36note pouvait, dans certains cas, laisser une note en " +
                        "clair à l'intérieur d'un dossier protégé (défaut présent jusqu'à la 1.25). Désormais, ce " +
                        "qui arrive dans un dossier protégé ouvert y est chiffré ; s'il est fermé, l'import est " +
                        "refusé en entier et rien n'est écrit (« Ouvrez d'abord le dossier protégé »). La " +
                        "synchronisation suit la même règle."
                ),
                LigneNote(
                    GenreNote.AMELIORE,
                    "Suppressions : le téléphone garde pendant 180 jours la trace des éléments supprimés, pour " +
                        "qu'une suppression soit reportée sur le PC au lieu que l'élément y réapparaisse. Cette " +
                        "liste est écrite de façon sûre, même si le téléphone s'éteint pendant l'écriture. Un " +
                        "élément supprimé sur le PC l'est définitivement sur le téléphone à la synchronisation."
                ),
                LigneNote(
                    GenreNote.AMELIORE,
                    "Le PC et le téléphone calculent exactement la même empreinte de chaque élément, nombres à " +
                        "virgule compris : une note identique des deux côtés n'est jamais prise pour une note " +
                        "modifiée ni renvoyée pour rien."
                ),
                LigneNote(
                    GenreNote.CORRIGE,
                    "Synchronisation avec le PC : une image n'est remplacée que si son contenu a vraiment changé ; " +
                        "si l'image reçue et celle du téléphone sont toutes deux illisibles, celle du téléphone " +
                        "est gardée."
                ),
                LigneNote(
                    GenreNote.CORRIGE,
                    "Synchronisation avec le PC : une image arrivée avec une note est écrite avant la note ; " +
                        "si elle ne peut pas l'être, la note attend la synchronisation suivante au lieu " +
                        "d'arriver sans son image."
                ),
                LigneNote(
                    GenreNote.AMELIORE,
                    "Ce qu'une version plus récente de 36Note (téléphone ou PC) ajoute à une note est conservé " +
                        "tel quel, même quand vous modifiez ou mettez en forme cette note avec cette version."
                ),
                LigneNote(
                    GenreNote.NOUVEAU,
                    "Pont web : ses adresses sont décrites comme une API d'automatisation, version 1 " +
                        "(docs/API-AUTOMATISATION.md), annoncée par l'état du pont, pour les scripts et " +
                        "le connecteur IA de 36Note pour Windows."
                ),
                LigneNote(
                    GenreNote.NOUVEAU,
                    "Pont web : recherche dans les notes (sans majuscules ni accents ; rien d'un coffre fermé, " +
                        "et seulement le titre d'une note protégée, même ouverte), ajout et remplacement de " +
                        "texte sans renvoyer toute la note, note créée avec son contenu, épingle posée ou " +
                        "retirée explicitement, nom du téléphone dans l'état du pont."
                ),
                LigneNote(
                    GenreNote.CORRIGE,
                    "Pont web : coller des cellules dans un tableau dont les lignes n'ont pas toutes la même " +
                        "longueur ne fait plus perdre de cellules."
                )
            )
        ),
        VersionNote(
            code = 27,
            nom = "1.25",
            date = "20 octobre 2026",
            lignes = listOf(
                LigneNote(
                    GenreNote.NOUVEAU,
                    "36Note est publiée : code source, téléchargement et page de présentation sur " +
                        "github.com/36txXnxTrGXgSH/36Note."
                ),
                LigneNote(
                    GenreNote.AMELIORE,
                    "Discrétion : le journal système du téléphone ne garde plus la trace des sites dont vous " +
                        "partagez des liens vers 36Note."
                )
            )
        ),
        VersionNote(
            code = 26,
            nom = "1.24",
            date = "18 octobre 2026",
            lignes = listOf(
                LigneNote(
                    GenreNote.CORRIGE,
                    "Les images gardent leur résolution d'origine : elles ne sont plus réduites à 2048 " +
                        "pixels à l'import (téléphone, navigateur, partage). Une capture de 3440 × 1440 reste en " +
                        "3440 × 1440, et « 100 % » est bien sa taille réelle. L'affichage, lui, s'adapte toujours à l'écran."
                ),
                LigneNote(
                    GenreNote.AMELIORE,
                    "Le fichier est gardé tel quel (JPEG, PNG, WEBP, GIF) ; les informations cachées d'une photo " +
                        "(position GPS, appareil, date) en sont retirées sans toucher à l'image."
                ),
                LigneNote(
                    GenreNote.AMELIORE,
                    "Les images ajoutées avant cette version ont déjà été réduites : pour retrouver leur pleine " +
                        "résolution, il faut les ajouter de nouveau."
                )
            )
        ),
        VersionNote(
            code = 25,
            nom = "1.23",
            date = "18 octobre 2026",
            lignes = listOf(
                LigneNote(
                    GenreNote.AMELIORE,
                    "Images : la taille automatique s'adapte à l'écran sans jamais dépasser la taille " +
                        "d'origine de l'image — une petite image n'est plus étirée."
                ),
                LigneNote(
                    GenreNote.NOUVEAU,
                    "Une image peut être agrandie jusqu'à sa taille d'origine, même plus large que l'écran " +
                        "(elle défile alors de côté). Navigateur : tirer un coin, ou double-clic pour passer de " +
                        "la taille d'origine à la taille adaptée. Téléphone : appui long → « Taille d'origine " +
                        "(100 %) » ou « Taille automatique ». Le pourcentage affiché est celui de l'original."
                )
            )
        ),
        VersionNote(
            code = 24,
            nom = "1.22",
            date = "18 octobre 2026",
            lignes = listOf(
                LigneNote(
                    GenreNote.CORRIGE,
                    "Images : par défaut, chaque image s'affiche en entier et aussi grande que possible — " +
                        "toute la largeur du téléphone, et dans le navigateur toute la page sans dépasser " +
                        "la hauteur de la fenêtre. Une image très haute est réduite pour rester visible."
                ),
                LigneNote(
                    GenreNote.AMELIORE,
                    "Le téléphone et le navigateur ont chacun leur taille d'image : réduire une image sur " +
                        "le PC ne la rapetisse plus sur le téléphone, et inversement. Tirer un coin jusqu'au " +
                        "bout (ou double-clic dans le navigateur, « Taille automatique » par appui long sur " +
                        "le téléphone) revient à l'image entière."
                )
            )
        ),
        VersionNote(
            code = 23,
            nom = "1.21",
            date = "18 octobre 2026",
            lignes = listOf(
                LigneNote(
                    GenreNote.CORRIGE,
                    "Les images ont désormais la même taille sur le téléphone et sur le PC : une image " +
                        "n'est plus énorme dans le navigateur, ni minuscule sur le téléphone après avoir été " +
                        "réduite sur le PC. Seule limite : elle ne dépasse jamais la largeur de l'écran."
                ),
                LigneNote(
                    GenreNote.AMELIORE,
                    "Une image jamais redimensionnée tient dans un carré moyen (pleine largeur sur le " +
                        "téléphone, demi-page sur le PC) ; une photo en hauteur est un peu moins large."
                )
            )
        ),
        VersionNote(
            code = 22,
            nom = "1.20",
            date = "18 octobre 2026",
            lignes = listOf(
                LigneNote(
                    GenreNote.NOUVEAU,
                    "Navigateur : Ctrl+V colle une image du presse-papiers (capture d'écran, « Copier " +
                        "l'image ») sous la ligne du curseur. Du texte copié avec une image, depuis Excel " +
                        "ou Word, reste collé comme du texte."
                )
            )
        ),
        VersionNote(
            code = 21,
            nom = "1.19",
            date = "18 octobre 2026",
            lignes = listOf(
                LigneNote(
                    GenreNote.NOUVEAU,
                    "Téléphone : deux appuis rapides sur une cellule la choisissent ; glissez le doigt " +
                        "(ou touchez une autre cellule) pour en choisir plusieurs. Un bandeau propose " +
                        "Copier, Coller et Tout (tout le tableau)."
                ),
                LigneNote(
                    GenreNote.NOUVEAU,
                    "Navigateur : Ctrl+C copie les cellules choisies à la souris, Ctrl+A choisit tout le " +
                        "tableau, et le bouton « ⧉ Copier » copie le choix ou le tableau entier."
                ),
                LigneNote(
                    GenreNote.NOUVEAU,
                    "Les cellules copiées se collent ailleurs : dans une autre note (elles redeviennent " +
                        "un tableau, sur le téléphone comme dans le navigateur), dans Excel ou dans Word, " +
                        "couleurs et gras compris."
                ),
                LigneNote(
                    GenreNote.NOUVEAU,
                    "Navigateur : boutons ▲ ▼ sur les tableaux et les images pour les monter ou les " +
                        "descendre par-dessus le tableau, l'image ou le paragraphe voisin."
                )
            )
        ),
        VersionNote(
            code = 20,
            nom = "1.18",
            date = "18 octobre 2026",
            lignes = listOf(
                LigneNote(
                    GenreNote.CORRIGE,
                    "Téléphone : taper ou effacer du texte dans une liste à puces ou numérotée " +
                        "fermait l'application. C'est réparé."
                )
            )
        ),
        VersionNote(
            code = 19,
            nom = "1.17",
            date = "18 octobre 2026",
            lignes = listOf(
                LigneNote(
                    GenreNote.AMELIORE,
                    "La vue « Word » devient la seule vue d'édition, sur le téléphone comme dans le " +
                        "navigateur : la vue par blocs, son réglage et le côte à côte sont retirés."
                ),
                LigneNote(
                    GenreNote.NOUVEAU,
                    "Images : alignement à gauche, au centre ou à droite, et rotation d'un quart de " +
                        "tour — appui long sur l'image sur le téléphone, boutons ↺ ↻ dans le navigateur. " +
                        "Les photos sont désormais redressées d'après l'orientation de l'appareil photo."
                ),
                LigneNote(
                    GenreNote.AMELIORE,
                    "Plus de champ « Légende » sous les images."
                ),
                LigneNote(
                    GenreNote.CORRIGE,
                    "Listes numérotées : une liste reprise plus loin dans la note continue la " +
                        "numérotation (3, 4…) au lieu de repartir à 1."
                ),
                LigneNote(
                    GenreNote.CORRIGE,
                    "Liste centrée ou alignée à droite : la puce ou le numéro suit le texte."
                ),
                LigneNote(
                    GenreNote.CORRIGE,
                    "Téléphone : effacer au début d'une ligne remonte sur la ligne du dessus et recolle " +
                        "le texte, comme dans Word."
                ),
                LigneNote(
                    GenreNote.CORRIGE,
                    "Téléphone : le bouton de liste s'affiche actif dans une liste, et le réappuyer sur " +
                        "une ligne vide la sort de la liste en gardant le curseur sur cette ligne."
                ),
                LigneNote(
                    GenreNote.AMELIORE,
                    "Surligneur plus franc, et texte surligné en sombre pour rester lisible en thème sombre."
                )
            )
        ),
        VersionNote(
            code = 18,
            nom = "1.16",
            date = "18 octobre 2026",
            lignes = listOf(
                LigneNote(
                    GenreNote.NOUVEAU,
                    "Ruban Word, sur le téléphone et dans le navigateur : surligneur, exposant et " +
                        "indice, taille en points (8 à 72), et alignement des paragraphes (gauche, " +
                        "centré, droite, justifié)."
                ),
                LigneNote(
                    GenreNote.NOUVEAU,
                    "Images : redimensionnement par des carrés sur les quatre coins, comme dans Word, " +
                        "dans les deux vues et sur les deux écrans. Dans le navigateur, un double-clic " +
                        "sur un coin remet l'image en pleine largeur."
                ),
                LigneNote(
                    GenreNote.AMELIORE,
                    "Vue Word sur le téléphone : plus de numéros de ligne, la page gagne en largeur. " +
                        "La barre du bas compte les caractères et les mots."
                ),
                LigneNote(
                    GenreNote.CORRIGE,
                    "Vue Word du navigateur : la couleur du texte de cellules choisies à la souris " +
                        "s'applique de nouveau (le clic sur le ruban oubliait les cellules)."
                ),
                LigneNote(
                    GenreNote.CORRIGE,
                    "Vue Word du navigateur : les numéros de ligne restent alignés quand une image " +
                        "se charge ou change de taille."
                )
            )
        ),
        VersionNote(
            code = 17,
            nom = "1.15",
            date = "18 octobre 2026",
            lignes = listOf(
                LigneNote(
                    GenreNote.NOUVEAU,
                    "Nouvelle vue d'édition « Word », sur le téléphone comme dans le navigateur du " +
                        "PC : la note devient une page continue, avec un ruban d'outils en haut, des " +
                        "numéros de ligne comme dans Notepad et une barre d'état (ligne, colonne)."
                ),
                LigneNote(
                    GenreNote.NOUVEAU,
                    "Téléphone : ruban Word (gras, italique, souligné, barré, couleur, taille, puces, " +
                        "numérotation, tri, tableau, image, rechercher et remplacer, page sombre, chasse " +
                        "fixe). Tableaux et images s'insèrent sous la ligne du curseur."
                ),
                LigneNote(
                    GenreNote.NOUVEAU,
                    "Navigateur du PC : la page Word est d'un seul tenant (une sélection peut " +
                        "traverser plusieurs paragraphes), avec un ruban façon Word : presse-papiers, " +
                        "police, paragraphe, édition, insertion, affichage."
                ),
                LigneNote(
                    GenreNote.NOUVEAU,
                    "Vue Word : gras, italique, souligné, barré, couleurs, tailles, puces et " +
                        "numérotation, tri des lignes, rechercher et remplacer, annuler et rétablir, " +
                        "insertion de tableaux, d'images et de liens à l'endroit du curseur. Un tableau " +
                        "collé depuis Excel devient un vrai tableau."
                ),
                LigneNote(
                    GenreNote.NOUVEAU,
                    "Vue Word : mode nuit ou jour de la page, police à chasse fixe (Notepad) ou " +
                        "normale (Word), et affichage côte à côte avec la vue blocs."
                ),
                LigneNote(
                    GenreNote.NOUVEAU,
                    "Réglages → Apparence → « Vue d'édition des notes » : Blocs ou Word par défaut. " +
                        "Le bouton de vue dans chaque note (téléphone et PC) passe de l'une à l'autre."
                )
            )
        ),
        VersionNote(
            code = 16,
            nom = "1.14",
            date = "18 octobre 2026",
            lignes = listOf(
                LigneNote(
                    GenreNote.NOUVEAU,
                    "Gras, italique, souligné et barré dans la barre de mise en forme, sur le " +
                        "téléphone comme dans le navigateur du PC — dans les paragraphes, les listes " +
                        "et les cellules de tableau."
                ),
                LigneNote(
                    GenreNote.NOUVEAU,
                    "Comme dans un traitement de texte : un appui met en gras ce qui ne l'est pas " +
                        "encore, un second appui retire le gras. Sur plusieurs cellules choisies, " +
                        "elles passent toutes ensemble."
                ),
                LigneNote(
                    GenreNote.NOUVEAU,
                    "Navigateur du PC : raccourcis Ctrl+B (gras), Ctrl+I (italique) et Ctrl+U " +
                        "(souligné)."
                )
            )
        ),
        VersionNote(
            code = 15,
            nom = "1.13",
            date = "18 octobre 2026",
            lignes = listOf(
                LigneNote(
                    GenreNote.NOUVEAU,
                    "Navigateur du PC : glissez la souris sur un tableau pour choisir plusieurs " +
                        "cellules (Maj+clic pour étendre), puis choisissez une couleur ou une taille : " +
                        "elle s'applique à tout leur texte."
                ),
                LigneNote(
                    GenreNote.NOUVEAU,
                    "Navigateur du PC : dans une cellule ouverte, sélectionnez une partie du texte " +
                        "pour ne colorer que celle-ci. Les couleurs des cellules s'affichent désormais " +
                        "dans le navigateur comme sur le téléphone."
                ),
                LigneNote(
                    GenreNote.NOUVEAU,
                    "Navigateur du PC : coller un tableau copié depuis Excel ou une page web garde sa " +
                        "forme — une cellule par cellule, le tableau s'agrandit si besoin — et la " +
                        "couleur du texte de chaque cellule."
                ),
                LigneNote(
                    GenreNote.CORRIGE,
                    "Navigateur du PC : « Bloc introuvable » ne s'affiche plus en mettant en forme un " +
                        "bloc ajouté juste avant (il est enregistré d'abord)."
                ),
                LigneNote(
                    GenreNote.CORRIGE,
                    "« Liens détectés » ne liste plus que des adresses web. Les dates comme " +
                        "« 2018 - 01/2024 » ne sont plus prises pour des numéros de téléphone."
                )
            )
        ),
        VersionNote(
            code = 14,
            nom = "1.12",
            date = "19 septembre 2026",
            lignes = listOf(
                LigneNote(
                    GenreNote.NOUVEAU,
                    "Partage vers une note protégée : elle peut désormais être choisie. Son mot de " +
                        "passe est demandé (ou l'empreinte, si elle est configurée pour cette note), " +
                        "le contenu est ajouté chiffré, puis la note est aussitôt refermée."
                ),
                LigneNote(
                    GenreNote.AMELIORE,
                    "Les notes protégées restent absentes de la rangée de raccourcis du menu de " +
                        "partage : leur titre y serait visible hors de 36Note."
                )
            )
        ),
        VersionNote(
            code = 13,
            nom = "1.11",
            date = "17 septembre 2026",
            lignes = listOf(
                LigneNote(
                    GenreNote.CORRIGE,
                    "Partage depuis X (Twitter) : l'image du tweet est de nouveau ajoutée. 36Note la " +
                        "demande désormais au service d'X utilisé par les tweets intégrés aux sites, " +
                        "qui indique précisément la photo ou la vignette de la vidéo du message."
                ),
                LigneNote(
                    GenreNote.AMELIORE,
                    "Aperçu des liens, pour tous les sites : une image de moins de 300 × 300 pixels " +
                        "n'est plus ajoutée. Ce sont presque toujours des logos ou des icônes, pas le " +
                        "contenu partagé."
                )
            )
        ),
        VersionNote(
            code = 12,
            nom = "1.10",
            date = "16 septembre 2026",
            lignes = listOf(
                LigneNote(
                    GenreNote.CORRIGE,
                    "Partage : le titre de la page (par exemple « Untel (@compte) on X ») n'est plus " +
                        "ajouté au-dessus du lien. Seuls le texte partagé et le lien sont posés."
                ),
                LigneNote(
                    GenreNote.CORRIGE,
                    "Partage depuis X (Twitter) : l'aperçu ne montre plus la photo de profil de " +
                        "l'auteur ni le logo de X à la place de l'image du message. Un tweet sans " +
                        "photo ni vidéo est ajouté sans image."
                )
            )
        ),
        VersionNote(
            code = 11,
            nom = "1.9",
            date = "16 septembre 2026",
            lignes = listOf(
                LigneNote(
                    GenreNote.AMELIORE,
                    "Partage d'un lien : une fenêtre demande désormais « Ajouter l'aperçu du lien ? » " +
                        "après le choix de la note — Oui (image ou vignette de la vidéo) ou Non " +
                        "(texte et lien seulement). Elle est posée à chaque partage, y compris quand " +
                        "on partage directement vers une note depuis le haut du menu de partage."
                ),
                LigneNote(
                    GenreNote.AMELIORE,
                    "Partage : plus de légende sous l'image ajoutée."
                ),
                LigneNote(
                    GenreNote.AMELIORE,
                    "Réglages → « Proposer l'aperçu des liens partagés » : désactivé, la question " +
                        "n'est plus posée et aucun aperçu n'est récupéré."
                )
            )
        ),
        VersionNote(
            code = 10,
            nom = "1.8",
            date = "16 septembre 2026",
            lignes = listOf(
                LigneNote(
                    GenreNote.AMELIORE,
                    "Tableaux : les boutons d'insertion sont remplacés par des « + » posés sur les " +
                        "séparations. Un « + » à gauche entre deux lignes insère une ligne à cet " +
                        "endroit ; un « + » en haut entre deux colonnes insère une colonne. Les ✕ " +
                        "suppriment une ligne ou une colonne. Pareil dans le navigateur du PC."
                ),
                LigneNote(
                    GenreNote.AMELIORE,
                    "Partage : tout le texte partagé va dans un seul paragraphe. Sans aperçu, les " +
                        "partages successifs s'ajoutent à la suite du dernier paragraphe de la note, " +
                        "une ligne chacun."
                ),
                LigneNote(
                    GenreNote.AMELIORE,
                    "Partage : l'écran demande clairement « Ajouter un aperçu du lien ? » — Oui " +
                        "(image et titre) ou Non (texte et lien seulement, sans connexion). Le " +
                        "choix est retenu pour la fois suivante."
                )
            )
        ),
        VersionNote(
            code = 9,
            nom = "1.7",
            date = "16 septembre 2026",
            lignes = listOf(
                LigneNote(
                    GenreNote.NOUVEAU,
                    "Partager vers 36Note depuis n'importe quelle application (article, vidéo, " +
                        "tweet, image…) demande désormais dans quelle note ajouter. Le contenu " +
                        "s'ajoute à la suite, sans rien effacer — ou dans une nouvelle note."
                ),
                LigneNote(
                    GenreNote.NOUVEAU,
                    "Aperçu des liens partagés : image, titre et site, avec l'adresse source. " +
                        "Une vidéo apparaît avec sa vignette marquée « ▶ Vidéo ». Désactivable " +
                        "dans l'écran de partage ou les réglages : c'est la seule connexion que " +
                        "36Note établit vers Internet."
                ),
                LigneNote(
                    GenreNote.NOUVEAU,
                    "Les notes où vous partagez souvent apparaissent directement dans le menu de " +
                        "partage (Android 10 et plus), sauf les notes protégées. Pour mettre 36Note " +
                        "en tête : appui long sur 36Note dans ce menu, puis « Épingler »."
                ),
                LigneNote(
                    GenreNote.NOUVEAU,
                    "Tableaux : toucher une cellule ouvre directement l'édition, plus besoin du crayon."
                ),
                LigneNote(
                    GenreNote.NOUVEAU,
                    "Tableaux : insérer une ligne au-dessus ou en dessous, une colonne à gauche ou à " +
                        "droite de la cellule choisie — sur le téléphone comme dans le navigateur du PC."
                ),
                LigneNote(
                    GenreNote.CORRIGE,
                    "Navigateur du PC : supprimer une ligne ou une colonne d'un tableau ne laisse " +
                        "plus de couleurs orphelines sur les autres cellules."
                ),
                LigneNote(
                    GenreNote.CORRIGE,
                    "Une note ouverte sur le téléphone se met à jour quand elle reçoit du contenu " +
                        "d'ailleurs (partage, PC), au lieu d'afficher l'ancienne version."
                )
            )
        ),
        VersionNote(
            code = 8,
            nom = "1.6",
            date = "12 septembre 2026",
            lignes = listOf(
                LigneNote(
                    GenreNote.NOUVEAU,
                    "Cette fenêtre : à chaque mise à jour, 36Note annonce ce qui a changé. " +
                        "Elle ne s'affiche qu'une fois par version, et jamais à la première " +
                        "installation."
                ),
                LigneNote(
                    GenreNote.NOUVEAU,
                    "Réglages → « Nouveautés de cette version » permet de la rouvrir quand on veut, " +
                        "et de relire l'historique des versions précédentes."
                )
            )
        ),
        VersionNote(
            code = 7,
            nom = "1.5",
            date = "10 septembre 2026",
            lignes = listOf(
                LigneNote(
                    GenreNote.NOUVEAU,
                    "Ajouter des images depuis le navigateur d'un PC, avec le bouton « Image + »."
                ),
                LigneNote(
                    GenreNote.NOUVEAU,
                    "Redimensionner une image au doigt, sur le téléphone comme dans le " +
                        "navigateur. La photo d'origine n'est jamais dégradée : seule sa taille " +
                        "d'affichage change."
                )
            )
        ),
        VersionNote(
            code = 6,
            nom = "1.4",
            date = "10 septembre 2026",
            lignes = listOf(
                LigneNote(
                    GenreNote.NOUVEAU,
                    "Les images entrent dans les notes : un bloc « Image » au même titre que " +
                        "Paragraphe, Liste et Tableau. Elles sont chiffrées comme le reste et " +
                        "voyagent dans les sauvegardes .36note."
                ),
                LigneNote(
                    GenreNote.NOUVEAU,
                    "Dans le navigateur : liens cliquables, couleurs et tailles de texte — comme " +
                        "dans l'application."
                ),
                LigneNote(
                    GenreNote.NOUVEAU,
                    "Enregistrer une sauvegarde directement dans le dossier de votre choix, en " +
                        "plus du partage."
                ),
                LigneNote(
                    GenreNote.NOUVEAU,
                    "Un bouton « Serveur 36Note » dans la barre du haut : ouvrir ou couper " +
                        "l'accès depuis un PC sans passer par les réglages."
                )
            )
        ),
        VersionNote(
            code = 5,
            nom = "1.3.1",
            date = "9 septembre 2026",
            lignes = listOf(
                LigneNote(
                    GenreNote.CORRIGE,
                    "Le widget affichait « Impossible de charger le widget » sur fond noir. " +
                        "Il s'affiche, et s'étire désormais jusqu'au bord de l'écran."
                )
            )
        ),
        VersionNote(
            code = 4,
            nom = "1.3",
            date = "9 septembre 2026",
            lignes = listOf(
                LigneNote(
                    GenreNote.NOUVEAU,
                    "Un widget d'écran d'accueil : une note affichée sur le bureau, de 3×3 à 5×8 " +
                        "cases, mise à jour en direct. Toucher une ligne ouvre une fenêtre " +
                        "d'édition posée par-dessus le bureau."
                )
            )
        ),
        VersionNote(
            code = 3,
            nom = "1.2",
            date = "5 septembre 2026",
            lignes = listOf(
                LigneNote(GenreNote.NOUVEAU, "Le blanc rejoint la palette des couleurs de texte."),
                LigneNote(
                    GenreNote.CORRIGE,
                    "« Effacer le style » sans rien sélectionner vidait la mise en forme du bloc " +
                        "entier. Il n'efface plus que la portion sous le curseur."
                )
            )
        ),
        VersionNote(
            code = 2,
            nom = "1.1",
            date = "4 septembre 2026",
            lignes = listOf(
                LigneNote(
                    GenreNote.NOUVEAU,
                    "Consulter et modifier ses notes depuis le navigateur d'un PC, sur le Wi-Fi " +
                        "ou par câble USB / Bluetooth. Appairage par code à six chiffres."
                )
            )
        )
    )

    /** L'entrée correspondant à une version, s'il y en a une. */
    fun pour(code: Int): VersionNote? = versions.firstOrNull { it.code == code }

    /**
     * Que faut-il annoncer au démarrage ?
     *
     * Fonction **pure** : toute la décision tient ici, et rien de ce qui la compose ne dépend
     * d'Android. C'est ce qui la rend vérifiable, alors que la même logique dispersée dans
     * l'activité ne le serait pas.
     *
     * Trois règles, chacune pour une raison :
     *
     * 1. **Rien à la première installation.** Annoncer des « nouveautés » à qui découvre
     *    l'application n'a aucun sens : tout y est nouveau. On enregistre la version en silence.
     * 2. **Rien si la version a déjà été vue.** La fenêtre s'affiche une fois, pas à chaque
     *    lancement.
     * 3. **Tout ce qui a été sauté est annoncé.** Passer de la 1.3 à la 1.6 d'un coup montre les
     *    trois versions intermédiaires — sinon les nouveautés d'une version sautée ne seraient
     *    jamais annoncées à personne.
     *
     * Le cas particulier : [derniereVue] à zéro sur une application **déjà installée** désigne
     * quelqu'un qui vient d'une version antérieure à cette fenêtre. On ne sait pas d'où il
     * vient, et dérouler tout l'historique au premier lancement serait un mur de texte : on
     * n'annonce alors que la version en cours.
     */
    fun aAnnoncer(
        versionActuelle: Int,
        derniereVue: Int,
        premiereInstallation: Boolean
    ): List<VersionNote> = when {
        premiereInstallation -> emptyList()
        derniereVue >= versionActuelle -> emptyList()
        derniereVue <= 0 -> listOfNotNull(pour(versionActuelle))
        else -> versions.filter { it.code in (derniereVue + 1)..versionActuelle }
    }
}
