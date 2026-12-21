package com.note36.app.data

import java.text.Collator
import java.util.Locale

/**
 * Les opérations de la vue « Word » sur les blocs d'une note : insérer sous la ligne du curseur,
 * convertir des lignes en liste, trier, remplacer.
 *
 * Pures, et identiques en esprit à celles de `word.js` dans le navigateur : la vue Word ne
 * change rien aux données, elle découpe et recolle des blocs. Tout est vérifiable ici, sans
 * écran.
 */
object PageWord {

    /** Une ligne d'un bloc de texte ou de liste, avec ses portions dans son propre repère. */
    data class Ligne(val texte: String, val portions: List<StyleSpan>)

    fun lignes(bloc: Block): List<Ligne> {
        var debut = 0
        return bloc.text.split("\n").map { texte ->
            val ligne = Ligne(texte, portionsEntre(bloc.spans, debut, debut + texte.length))
            debut += texte.length + 1
            ligne
        }
    }

    /** Portions comprises entre [debut] et [fin], ramenées au repère de cet intervalle. */
    fun portionsEntre(spans: List<StyleSpan>, debut: Int, fin: Int): List<StyleSpan> = spans.mapNotNull { s ->
        val de = maxOf(s.start, debut)
        val a = minOf(s.end, fin)
        if (a > de) s.copy(start = de - debut, end = a - debut) else null
    }

    /** Recolle des lignes en un bloc. */
    fun assembler(modele: Block, lignes: List<Ligne>): Block {
        val texte = StringBuilder()
        val portions = mutableListOf<StyleSpan>()
        lignes.forEachIndexed { i, ligne ->
            if (i > 0) texte.append('\n')
            val decalage = texte.length
            ligne.portions.forEach { portions += it.copy(start = it.start + decalage, end = it.end + decalage) }
            texte.append(ligne.texte)
        }
        return modele.copy(text = texte.toString(), spans = TextStyles.normalize(portions))
    }

    /** Numéro (0…) de la ligne qui contient la position [curseur] du texte. */
    fun ligneDe(texte: String, curseur: Int): Int =
        texte.substring(0, curseur.coerceIn(0, texte.length)).count { it == '\n' }

    /**
     * Coupe un bloc avant la ligne [k] : lignes [0, k) et [k, fin). Une moitié vide est `null`.
     * La seconde moitié reçoit un nouvel identifiant, le type, l'alignement et le style de
     * paragraphe du bloc (chapeau, bloc de code : 1.27, comme `couper` sur le PC, D-061).
     *
     * Champs inconnus du bloc (D-040, même règle que `couper` sur le PC) : la première moitié est
     * le bloc d'origine raccourci et les garde ; la seconde est un bloc neuf, sans eux — rien ne
     * dit qu'un attribut de bloc d'une version plus récente vaille pour les deux moitiés, et le
     * dupliquer serait pire que le laisser au bloc qui l'avait. Les portions, elles, gardent
     * chacune les leurs, de part et d'autre de la coupure.
     */
    fun couper(bloc: Block, k: Int): Pair<Block?, Block?> {
        val toutes = lignes(bloc)
        if (k <= 0) return null to bloc
        if (k >= toutes.size) return bloc to null
        return assembler(bloc, toutes.take(k)) to
            assembler(Block(type = bloc.type, alignement = bloc.alignement, style = bloc.style), toutes.drop(k))
    }

    /**
     * Insère [nouveau] juste sous la ligne du curseur : le paragraphe est coupé en deux s'il le
     * faut. Sans curseur connu, le bloc va en fin de note — comme dans la vue blocs.
     */
    fun insererSousLeCurseur(blocs: List<Block>, blocId: String?, curseur: Int, nouveau: Block): List<Block> {
        val i = blocs.indexOfFirst { it.id == blocId }
        if (i < 0) return blocs + nouveau
        val bloc = blocs[i]
        if (bloc.type == BlockType.TABLE || bloc.type == BlockType.IMAGE) {
            return blocs.toMutableList().apply { add(i + 1, nouveau) }
        }
        if (bloc.type != BlockType.TEXT) return blocs.toMutableList().apply { add(i + 1, nouveau) }
        val (avant, apres) = couper(bloc, ligneDe(bloc.text, curseur) + 1)
        return blocs.subList(0, i) + listOfNotNull(avant, nouveau, apres) + blocs.subList(i + 1, blocs.size)
    }

    /**
     * Puces ou numérotation sur les lignes sélectionnées, comme dans Word : du texte devient une
     * liste, une liste du même genre redevient du texte, une liste de l'autre genre change de genre.
     */
    fun basculerListe(blocs: List<Block>, blocId: String?, debut: Int, fin: Int, type: BlockType): List<Block> {
        val i = blocs.indexOfFirst { it.id == blocId }
        if (i < 0) return blocs
        val bloc = blocs[i]
        if (bloc.type == BlockType.TABLE || bloc.type == BlockType.IMAGE) return blocs
        if (bloc.type != BlockType.TEXT && bloc.type != type) {
            return blocs.toMutableList().apply { set(i, bloc.copy(type = type)) }
        }
        val versType = if (bloc.type == type) BlockType.TEXT else type
        val premiere = ligneDe(bloc.text, minOf(debut, fin))
        val derniere = ligneDe(bloc.text, maxOf(debut, fin))
        val (avant, reste) = couper(bloc, premiere)
        val (milieu, apres) = if (reste == null) null to null else couper(reste, derniere - premiere + 1)
        // Le milieu garde l'identifiant du bloc s'il en est le début : le curseur y reste.
        // Une liste n'est pas un bloc de code (D-061) : ce style-là se perd ; un chapeau reste.
        val converti = milieu?.copy(
            type = versType,
            id = if (avant == null) bloc.id else milieu.id,
            style = milieu.style.takeUnless { versType != BlockType.TEXT && it == Block.STYLE_CODE }
        )
        return blocs.subList(0, i) + listOfNotNull(avant, converti, apres) + blocs.subList(i + 1, blocs.size)
    }

    /**
     * Aligne les lignes sélectionnées, comme on aligne un paragraphe dans Word : si le reste du
     * bloc garde son alignement, les lignes visées deviennent un bloc à part.
     */
    fun aligner(blocs: List<Block>, blocId: String?, debut: Int, fin: Int, alignement: Alignement?): List<Block> {
        val i = blocs.indexOfFirst { it.id == blocId }
        if (i < 0) return blocs
        val bloc = blocs[i]
        val valeur = alignement?.name
        if (bloc.type == BlockType.IMAGE) return blocs.toMutableList().apply { set(i, bloc.copy(alignement = valeur)) }
        if (bloc.type == BlockType.TABLE) return blocs
        val premiere = ligneDe(bloc.text, minOf(debut, fin))
        val derniere = ligneDe(bloc.text, maxOf(debut, fin))
        val toutes = bloc.text.count { it == '\n' } + 1
        if (premiere == 0 && derniere >= toutes - 1) {
            return blocs.toMutableList().apply { set(i, bloc.copy(alignement = valeur)) }
        }
        val (avant, reste) = couper(bloc, premiere)
        val (milieu, apres) = if (reste == null) null to null else couper(reste, derniere - premiere + 1)
        val aligne = milieu?.copy(alignement = valeur, id = if (avant == null) bloc.id else milieu.id)
        return blocs.subList(0, i) + listOfNotNull(avant, aligne, apres?.copy(alignement = bloc.alignement)) +
            blocs.subList(i + 1, blocs.size)
    }

    /**
     * Où se trouve le curseur après une conversion qui a coupé un bloc (puces, alignement) ?
     *
     * Les morceaux d'un bloc coupé se suivent et, recollés par des retours à la ligne, redonnent
     * le texte d'origine : il suffit de parcourir les morceaux en décomptant leur longueur.
     * Sans ce suivi, le curseur restait sur la ligne du dessus après avoir retiré une puce.
     */
    fun suivreCurseur(avant: List<Block>, apres: List<Block>, blocId: String, curseur: Int): Pair<String, Int>? {
        val i = avant.indexOfFirst { it.id == blocId }
        if (i < 0) return null
        val morceaux = apres.size - avant.size + 1
        if (morceaux < 1 || i + morceaux > apres.size) return null
        var reste = curseur
        for (k in 0 until morceaux) {
            val morceau = apres[i + k]
            if (reste <= morceau.text.length) return morceau.id to reste
            reste -= morceau.text.length + 1
        }
        return apres[i + morceaux - 1].let { it.id to it.text.length }
    }

    /**
     * Premier numéro de chaque liste numérotée : la numérotation **continue** d'une liste à la
     * suivante dans la note, comme dans Word quand on reprend une liste plus bas (1.17). Une
     * ligne compte pour un élément, même vide — Word lui donne aussi son numéro.
     */
    fun premiersNumeros(blocs: List<Block>): List<Int> {
        var compteur = 0
        return blocs.map { bloc ->
            if (bloc.type == BlockType.NUMBERED) {
                val premier = compteur + 1
                compteur += bloc.text.count { it == '\n' } + 1
                premier
            } else 1
        }
    }

    /**
     * Efface en début de paragraphe, comme dans Word : le paragraphe rejoint la fin de celui du
     * dessus. Un paragraphe vide sous un tableau ou une image disparaît simplement.
     * Retourne les blocs et l'endroit où placer le curseur.
     */
    fun fusionnerAvecPrecedent(blocs: List<Block>, blocId: String): Pair<List<Block>, Pair<String, Int>?> {
        val i = blocs.indexOfFirst { it.id == blocId }
        if (i <= 0) return blocs to null
        val bloc = blocs[i]
        val precedent = blocs[i - 1]
        if (precedent.type == BlockType.TABLE || precedent.type == BlockType.IMAGE) {
            return if (bloc.text.isEmpty()) blocs.filterIndexed { k, _ -> k != i } to null else blocs to null
        }
        val decalage = precedent.text.length
        val fusion = precedent.copy(
            text = precedent.text + bloc.text,
            spans = TextStyles.normalize(precedent.spans + bloc.spans.map { it.copy(start = it.start + decalage, end = it.end + decalage) })
        )
        val resultat = blocs.toMutableList().apply {
            set(i - 1, fusion)
            removeAt(i)
        }
        return resultat to (precedent.id to decalage)
    }

    // ------------------------------------------------------------ styles de paragraphe (1.27)

    /**
     * Lignes (du bloc) visées par un style de paragraphe : celles de la sélection ; sans
     * sélection, la ligne du curseur — ou tout le bloc s'il porte déjà un style : le retirer
     * retire celui de tout le bloc de code, pas d'une seule de ses lignes (règle du PC, D-061).
     */
    fun lignesDuStyle(bloc: Block, debut: Int, fin: Int): IntRange {
        if (debut == fin && bloc.style != null) return 0..bloc.text.count { it == '\n' }
        return ligneDe(bloc.text, minOf(debut, fin))..ligneDe(bloc.text, maxOf(debut, fin))
    }

    /**
     * Le bloc du curseur porte-t-il le style [style] ? (Le menu le montre coché.) Sur le
     * téléphone, une sélection ne dépasse jamais son bloc : c'est tout ce qu'il faut regarder.
     */
    fun portentLeStyle(blocs: List<Block>, blocId: String?, style: String): Boolean {
        val bloc = blocs.firstOrNull { it.id == blocId } ?: return false
        if (bloc.type == BlockType.TABLE || bloc.type == BlockType.IMAGE) return false
        return bloc.style == style
    }

    /**
     * Pose (ou retire, [style] nul) un style de paragraphe sur les lignes visées, comme
     * [aligner] : si le reste du bloc garde le sien, les lignes visées deviennent un bloc à part.
     * Un bloc de code est un paragraphe (une liste visée redevient du texte) et rejoint les blocs
     * de code qui le touchent : une seule bande, un seul bloc ```` ``` ```` à l'export
     * (`definir_style` du PC). Tableaux et images ne changent pas.
     */
    fun definirStyle(blocs: List<Block>, blocId: String?, debut: Int, fin: Int, style: String?): List<Block> {
        val i = blocs.indexOfFirst { it.id == blocId }
        if (i < 0) return blocs
        val bloc = blocs[i]
        if (bloc.type == BlockType.TABLE || bloc.type == BlockType.IMAGE) return blocs
        val lignes = lignesDuStyle(bloc, debut, fin)
        val toutes = bloc.text.count { it == '\n' } + 1
        fun styler(b: Block) = b.copy(style = style, type = if (style == Block.STYLE_CODE) BlockType.TEXT else b.type)
        val remplacement = if (lignes.first <= 0 && lignes.last >= toutes - 1) {
            listOf(styler(bloc))
        } else {
            val (avant, reste) = couper(bloc, lignes.first)
            val (milieu, apres) = if (reste == null) null to null else couper(reste, lignes.last - lignes.first + 1)
            listOfNotNull(avant, milieu?.let { styler(it.copy(id = if (avant == null) bloc.id else it.id)) }, apres)
        }
        val styles = remplacement.filter { it.style == style }.map { it.id }.toSet()
        val resultat = blocs.subList(0, i) + remplacement + blocs.subList(i + 1, blocs.size)
        return if (style == Block.STYLE_CODE) fusionnerCode(resultat, styles) else resultat
    }

    /** Second appui = retire : pose [style] sur les lignes visées, ou l'en retire s'il y est déjà. */
    fun basculerStyle(blocs: List<Block>, blocId: String?, debut: Int, fin: Int, style: String): List<Block> =
        definirStyle(blocs, blocId, debut, fin, style.takeUnless { portentLeStyle(blocs, blocId, style) })

    /** Réunit deux blocs de code voisins dont l'un vient d'être stylé ([styles]). */
    private fun fusionnerCode(blocs: List<Block>, styles: Set<String>): List<Block> {
        val sortie = mutableListOf<Block>()
        val vus = styles.toMutableSet()
        blocs.forEach { bloc ->
            val precedent = sortie.lastOrNull()
            if (precedent != null && precedent.estCode && bloc.estCode && (precedent.id in vus || bloc.id in vus)) {
                val decalage = precedent.text.length + 1
                sortie[sortie.lastIndex] = precedent.copy(
                    text = precedent.text + "\n" + bloc.text,
                    spans = TextStyles.normalize(precedent.spans + bloc.spans.map { it.copy(start = it.start + decalage, end = it.end + decalage) })
                )
                vus += precedent.id
            } else {
                sortie += bloc
            }
        }
        return sortie
    }

    /**
     * Position « globale » du curseur : les textes des blocs mis bout à bout, un saut de ligne
     * entre deux. Couper un bloc à un saut de ligne ou en réunir deux par un saut de ligne ne la
     * change pas — c'est ce qui permet de retrouver le curseur après un style de paragraphe, qui
     * peut faire les deux à la fois.
     */
    fun positionGlobale(blocs: List<Block>, blocId: String, curseur: Int): Int? {
        var total = 0
        blocs.forEach { bloc ->
            if (bloc.id == blocId) return total + curseur.coerceIn(0, bloc.text.length)
            total += bloc.text.length + 1
        }
        return null
    }

    /** Bloc de texte et position correspondant à une [positionGlobale]. */
    fun depuisPositionGlobale(blocs: List<Block>, position: Int): Pair<String, Int>? {
        var reste = position
        blocs.forEach { bloc ->
            if (reste <= bloc.text.length) {
                return if (bloc.type == BlockType.TABLE || bloc.type == BlockType.IMAGE) null else bloc.id to reste
            }
            reste -= bloc.text.length + 1
        }
        return blocs.lastOrNull { it.type != BlockType.TABLE && it.type != BlockType.IMAGE }?.let { it.id to it.text.length }
    }

    /**
     * Entrée tapée en [position] d'un bloc stylé (D-061, comme `entree` du PC). Rend `null` quand
     * Entrée doit simplement ajouter une ligne au bloc, sinon les blocs et l'endroit du curseur :
     * - **bloc de code** : Entrée reste dans le bloc ; sur la dernière ligne **vide**, on en sort —
     *   la ligne vide devient un paragraphe normal placé après lui (un bloc fait de cette seule
     *   ligne vide redevient un paragraphe) ;
     * - **chapeau** : comme un titre, Entrée le coupe ; en fin de ligne, la ligne suivante est un
     *   paragraphe normal ; au milieu, les deux moitiés restent chapeau.
     */
    fun entreeDansStyle(blocs: List<Block>, blocId: String, position: Int): Pair<List<Block>, Pair<String, Int>>? {
        val i = blocs.indexOfFirst { it.id == blocId }
        if (i < 0) return null
        val bloc = blocs[i]
        val p = position.coerceIn(0, bloc.text.length)
        val k = ligneDe(bloc.text, p)
        val lignes = bloc.text.split("\n")
        if (bloc.estCode) {
            if (k < lignes.lastIndex || lignes[k].isNotEmpty()) return null
            if (k == 0) {
                return blocs.toMutableList().apply { set(i, bloc.copy(style = null)) } to (bloc.id to 0)
            }
            val texte = bloc.text.dropLast(1)
            val raccourci = bloc.copy(text = texte, spans = TextStyles.remap(bloc.spans, bloc.text, texte))
            val nouveau = Block(type = BlockType.TEXT)
            return blocs.toMutableList().apply {
                set(i, raccourci)
                add(i + 1, nouveau)
            } to (nouveau.id to 0)
        }
        if (!bloc.estChapeau) return null
        val finDeLigne = lignes.take(k + 1).sumOf { it.length + 1 } - 1
        val auBout = p >= finDeLigne
        val texte = bloc.text.substring(0, p) + "\n" + bloc.text.substring(p)
        val tape = bloc.copy(text = texte, spans = TextStyles.remap(bloc.spans, bloc.text, texte))
        val (avant, apres) = couper(tape, k + 1)
        val suite = apres?.let { if (auBout) it.copy(style = null) else it } ?: return null
        return (blocs.subList(0, i) + listOfNotNull(avant, suite) + blocs.subList(i + 1, blocs.size)) to (suite.id to 0)
    }

    /** Trie les lignes d'un bloc, ordre alphabétique français, nombres compris (« 2 » avant « 10 »). */
    fun trier(bloc: Block): Block {
        val ordre = Collator.getInstance(Locale.FRENCH).apply { strength = Collator.PRIMARY }
        val cle = Regex("\\d+")
        val triees = lignes(bloc).sortedWith { a, b ->
            // Les nombres sont comparés comme des nombres : on les complète à gauche avant de comparer.
            fun normal(t: String) = cle.replace(t) { it.value.padStart(12, '0') }
            ordre.compare(normal(a.texte), normal(b.texte))
        }
        return assembler(bloc, triees)
    }

    /** Remplace toutes les occurrences (sans tenir compte de la casse). Retourne les blocs et le nombre. */
    fun remplacerTout(blocs: List<Block>, cherche: String, par: String): Pair<List<Block>, Int> {
        if (cherche.isEmpty()) return blocs to 0
        var total = 0
        val nouveaux = blocs.map { bloc ->
            if (bloc.type == BlockType.TABLE || bloc.type == BlockType.IMAGE) return@map bloc
            val (texte, portions, n) = remplacerDansTexte(bloc.text, bloc.spans, cherche, par)
            total += n
            if (texte == bloc.text) bloc else bloc.copy(text = texte, spans = portions)
        }
        return nouveaux to total
    }

    /**
     * Toutes les occurrences de [cherche] (sans tenir compte des majuscules) dans [source], en
     * **une passe** : le texte d'arrivée se construit dans un `StringBuilder` au lieu d'être
     * recopié à chaque occurrence (un long texte aux milliers d'occurrences restait sinon des
     * secondes au pont). Les portions suivent chaque remplacement exactement comme
     * [TextStyles.remap] entre le texte d'avant et celui d'après, l'un après l'autre ; la
     * recherche reprend après le texte inséré. Rend le texte, les portions et le nombre.
     */
    internal fun remplacerDansTexte(
        source: String,
        spans: List<StyleSpan>,
        cherche: String,
        par: String,
    ): Triple<String, List<StyleSpan>, Int> {
        if (cherche.isEmpty()) return Triple(source, spans, 0)
        var q = source.indexOf(cherche, 0, ignoreCase = true)
        if (q < 0) return Triple(source, spans, 0)
        val m = cherche.length
        val p = par.length
        val sortie = StringBuilder(source.length)
        var reste = 0
        var portions = spans
        var n = 0
        while (q >= 0) {
            // Texte courant = sortie + source[reste..] ; l'occurrence y commence en i.
            val dejaFait = sortie.length
            val i = dejaFait + (q - reste)
            val avantLong = dejaFait + source.length - reste
            val inchange = m == p && source.regionMatches(q, par, 0, m)
            if (portions.isNotEmpty() && !inchange) {
                val debutReste = reste
                val avant = { x: Int -> if (x < dejaFait) sortie[x] else source[debutReste + x - dejaFait] }
                val apres = { x: Int ->
                    when {
                        x < i -> avant(x)
                        x < i + p -> par[x - i]
                        else -> avant(x - p + m)
                    }
                }
                // Tout ce qui précède l'occurrence et tout ce qui la suit est commun.
                portions = TextStyles.remapPar(
                    portions, avantLong, avantLong - m + p, i, avantLong - (i + m), avant, apres
                )
            }
            sortie.append(source, reste, q).append(par)
            reste = q + m
            n++
            q = source.indexOf(cherche, reste, ignoreCase = true)
        }
        sortie.append(source, reste, source.length)
        return Triple(sortie.toString(), portions, n)
    }

    /** Nombre d'occurrences dans les blocs de texte et de liste. */
    fun compter(blocs: List<Block>, cherche: String): Int {
        if (cherche.isEmpty()) return 0
        return blocs.filter { it.type != BlockType.TABLE && it.type != BlockType.IMAGE }.sumOf { bloc ->
            var n = 0
            var i = bloc.text.indexOf(cherche, ignoreCase = true)
            while (i >= 0) {
                n++
                i = bloc.text.indexOf(cherche, i + cherche.length, ignoreCase = true)
            }
            n
        }
    }
}
