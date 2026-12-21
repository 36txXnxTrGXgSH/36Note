package com.note36.app.data

/**
 * Menu « Styles » (1.27) : le même que celui de 36Note pour Windows 0.1.4 (décision D-061,
 * `menu_styles.rs`), dans le ruban de la page du téléphone et dans celui du navigateur.
 *
 * - **Styles en ligne** (code en ligne, machine à écrire, surligneur jaune, petit, majuscules) :
 *   sur la même portion que le gras — la sélection, sinon tout le paragraphe ; cochés quand toute
 *   la portion les porte, un second appui les retire.
 * - **Styles de paragraphe** (chapeau, bloc de code) : sur les lignes visées, comme l'alignement
 *   ([PageWord.definirStyle]).
 * - **Effacer les styles** : toute la mise en forme de caractère (règle de « Effacer la mise en
 *   forme », [TextStyles.cible]) et le style de paragraphe.
 *
 * Surligneur et Petit ne sont que des raccourcis vers ce qui existait déjà : le surligneur de la
 * teinte [TEINTE_SURLIGNEUR] et le cran de taille [CRAN_PETIT].
 *
 * Tout est pur et testé ici ; l'écran ne fait qu'afficher [EtatStyles] et appeler l'action.
 */
object MenuStyles {

    /** Teinte de la palette du Surligneur (« jaune », comme le surligneur du ruban du PC). */
    const val TEINTE_SURLIGNEUR = 10

    /** Cran de taille de « Petit ». */
    const val CRAN_PETIT = -1

    /** Groupes du menu, séparés par un trait. */
    enum class Groupe { EN_LIGNE, PARAGRAPHE, EFFACER }

    /**
     * Les entrées, dans l'ordre du menu. [raccourci] : celui du PC et de la page du navigateur
     * (D-061, choisis pour ne rien écraser de ce qui était déjà pris).
     */
    enum class Style(val libelle: String, val groupe: Groupe, val raccourci: String, val aide: String) {
        CODE_EN_LIGNE("Code en ligne", Groupe.EN_LIGNE, "Ctrl+Maj+E", "Chasse fixe sur un fond gris"),
        MACHINE_A_ECRIRE("Machine à écrire", Groupe.EN_LIGNE, "Ctrl+Maj+M", "Chasse fixe, sans fond"),
        SURLIGNEUR("Surligneur", Groupe.EN_LIGNE, "Ctrl+Maj+H", "Surligneur jaune"),
        PETIT("Petit", Groupe.EN_LIGNE, "Ctrl+Maj+,", "Texte plus petit"),
        MAJUSCULES("Majuscules", Groupe.EN_LIGNE, "Ctrl+Maj+U", "Affiché en majuscules (le texte enregistré ne change pas)"),
        CHAPEAU("Chapeau", Groupe.PARAGRAPHE, "Ctrl+Maj+P", "Paragraphe d'introduction, un peu plus grand"),
        BLOC_DE_CODE("Bloc de code", Groupe.PARAGRAPHE, "Ctrl+Maj+C", "Lignes préformatées sur une bande grise"),
        EFFACER("Effacer les styles", Groupe.EFFACER, "Ctrl+Espace", "Retire les styles et la mise en forme")
    }

    /** Ce que le menu montre à l'endroit du curseur ou de la sélection. */
    data class EtatStyles(
        /** Une mise en forme est possible (sinon tout est grisé). */
        val possible: Boolean = false,
        /** Un style de paragraphe est possible (pas dans une cellule de tableau). */
        val paragraphe: Boolean = false,
        val code: Boolean = false,
        val mono: Boolean = false,
        val surligneur: Boolean = false,
        val petit: Boolean = false,
        val majuscules: Boolean = false,
        val chapeau: Boolean = false,
        val blocCode: Boolean = false,
        /** Il y a quelque chose à effacer. */
        val effacer: Boolean = false,
    ) {
        fun actif(style: Style): Boolean = when (style) {
            Style.CODE_EN_LIGNE -> code
            Style.MACHINE_A_ECRIRE -> mono
            Style.SURLIGNEUR -> surligneur
            Style.PETIT -> petit
            Style.MAJUSCULES -> majuscules
            Style.CHAPEAU -> chapeau
            Style.BLOC_DE_CODE -> blocCode
            Style.EFFACER -> false
        }

        fun permis(style: Style): Boolean = when (style) {
            Style.CHAPEAU, Style.BLOC_DE_CODE -> possible && paragraphe
            Style.EFFACER -> possible && effacer
            else -> possible
        }
    }

    /** Portion du Surligneur du menu. */
    fun surlignee(s: StyleSpan): Boolean = s.highlight == TEINTE_SURLIGNEUR

    /** Portion de « Petit ». */
    fun petite(s: StyleSpan): Boolean = s.sizeStep == CRAN_PETIT && s.taillePt == null

    /**
     * État du menu pour un texte [texte] et ses [portions], la sélection allant de [debut] à
     * [fin] ; [bloc] : le paragraphe ou la liste (null dans une cellule de tableau, où un style de
     * paragraphe n'a pas de sens).
     */
    fun etat(texte: String, portions: List<StyleSpan>, debut: Int, fin: Int, bloc: Block?): EtatStyles {
        val plage = TextStyles.cible(texte.length, debut, fin, portions, effacer = false)
        fun couvert(critere: (StyleSpan) -> Boolean) =
            plage != null && TextStyles.couvert(portions, plage.first, plage.last, critere)
        val aEffacer = TextStyles.cible(texte.length, debut, fin, portions, effacer = true)
            ?.let { r -> portions.any { it.end > r.first && it.start < r.last && !it.copy(inconnus = AUCUN_INCONNU).isEmpty } } == true
        return EtatStyles(
            possible = true,
            paragraphe = bloc != null,
            code = couvert { it.code },
            mono = couvert { it.mono },
            surligneur = couvert(::surlignee),
            petit = couvert(::petite),
            majuscules = couvert { it.majuscules },
            chapeau = bloc?.estChapeau == true,
            blocCode = bloc?.estCode == true,
            effacer = aEffacer || bloc?.style != null,
        )
    }

    /** Ce que Tab insère dans un bloc de code : quatre espaces, comme le PC (`dans_le_code`). */
    const val ESPACES_TAB = "    "

    /**
     * Tab tapée dans un bloc de code (clavier physique, ou touche Tab d'un clavier à l'écran) : le
     * champ a reçu une tabulation seule, juste avant le curseur [curseur] de [apres]. Rend le texte
     * où elle est remplacée par [ESPACES_TAB] et le nouveau curseur ; `null` pour toute autre
     * saisie — un texte collé garde ses tabulations (texte brut ; seule une tabulation collée
     * toute seule, impossible à distinguer de la touche, devient des espaces).
     */
    fun tabulationEnEspaces(avant: String, apres: String, curseur: Int): Pair<String, Int>? {
        val p = curseur - 1
        if (p !in apres.indices || apres[p] != '\t') return null
        val sans = apres.removeRange(p, p + 1)
        // Simple frappe : le reste est inchangé. Frappe sur une sélection : elle l'a remplacée.
        val frappe = sans == avant || (
            apres.length <= avant.length &&
                avant.startsWith(apres.substring(0, p)) && avant.endsWith(apres.substring(p + 1))
            )
        if (!frappe) return null
        return (apres.substring(0, p) + ESPACES_TAB + apres.substring(p + 1)) to (p + ESPACES_TAB.length)
    }

    /**
     * Texte tel qu'il s'affiche : en majuscules sur les portions [StyleSpan.majuscules], caractère
     * pour caractère. Un caractère dont la capitale fait plusieurs lettres (« ß » → « SS ») reste
     * tel quel, comme sur le PC : le texte affiché garde exactement la longueur du texte enregistré,
     * donc les positions du curseur, des portions et des liens ne bougent pas. Le texte enregistré,
     * copié, cherché garde sa casse d'origine.
     */
    fun texteAffiche(texte: String, portions: List<StyleSpan>): String {
        if (portions.none { it.majuscules }) return texte
        val sortie = StringBuilder(texte)
        portions.filter { it.majuscules }.forEach { p ->
            var i = p.start.coerceIn(0, texte.length)
            val fin = p.end.coerceIn(i, texte.length)
            while (i < fin) {
                val point = texte.codePointAt(i)
                val largeur = Character.charCount(point)
                if (i + largeur > fin) break
                val original = texte.substring(i, i + largeur)
                val capitale = original.uppercase(java.util.Locale.ROOT)
                // Une seule lettre, de même longueur : sinon on garde l'original (« ß », « ŉ »…).
                if (capitale.length == largeur && capitale.codePointCount(0, capitale.length) == 1) {
                    sortie.replace(i, i + largeur, capitale)
                }
                i += largeur
            }
        }
        return sortie.toString()
    }
}
