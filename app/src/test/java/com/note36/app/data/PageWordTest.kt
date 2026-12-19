package com.note36.app.data

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** Les opérations de la vue Word sur les blocs (téléphone). */
class PageWordTest {

    private val paragraphe = Block(
        id = "p", type = BlockType.TEXT,
        text = "titre\nligne deux\nligne trois",
        spans = listOf(StyleSpan(0, 5, bold = true), StyleSpan(12, 15, colorIndex = 3))
    )

    @Test
    fun `inserer un tableau coupe le paragraphe sous la ligne du curseur`() {
        val tableau = Block(id = "t", type = BlockType.TABLE, table = TableData())
        // Curseur dans « ligne deux » (position 8).
        val blocs = PageWord.insererSousLeCurseur(listOf(paragraphe), "p", 8, tableau)
        assertEquals(listOf("titre\nligne deux", "", "ligne trois"), blocs.map { it.text })
        assertEquals(listOf(BlockType.TEXT, BlockType.TABLE, BlockType.TEXT), blocs.map { it.type })
        assertEquals(listOf(StyleSpan(0, 5, bold = true), StyleSpan(12, 15, colorIndex = 3)), blocs[0].spans)
        assertEquals("p", blocs[0].id)
    }

    @Test
    fun `sur la derniere ligne, le tableau vient simplement apres`() {
        val tableau = Block(id = "t", type = BlockType.TABLE, table = TableData())
        val blocs = PageWord.insererSousLeCurseur(listOf(paragraphe), "p", paragraphe.text.length, tableau)
        assertEquals(listOf(BlockType.TEXT, BlockType.TABLE), blocs.map { it.type })
    }

    @Test
    fun `sans curseur connu, le bloc va en fin de note`() {
        val image = Block(id = "i", type = BlockType.IMAGE)
        assertEquals(listOf("p", "i"), PageWord.insererSousLeCurseur(listOf(paragraphe), null, 0, image).map { it.id })
    }

    @Test
    fun `des lignes deviennent une liste, puis redeviennent du texte`() {
        // Sélection de « ligne deux » à « ligne trois ».
        val liste = PageWord.basculerListe(listOf(paragraphe), "p", 7, 20, BlockType.BULLET)
        assertEquals(listOf(BlockType.TEXT, BlockType.BULLET), liste.map { it.type })
        assertEquals("ligne deux\nligne trois", liste[1].text)
        assertEquals(listOf(StyleSpan(6, 9, colorIndex = 3)), liste[1].spans)

        val texte = PageWord.basculerListe(liste, liste[1].id, 0, 0, BlockType.BULLET)
        assertEquals(listOf(BlockType.TEXT, BlockType.TEXT, BlockType.BULLET), texte.map { it.type })
        assertEquals("ligne deux", texte[1].text)
    }

    @Test
    fun `une liste a puces devient numerotee d'un coup`() {
        val puces = Block(id = "l", type = BlockType.BULLET, text = "a\nb")
        assertEquals(BlockType.NUMBERED, PageWord.basculerListe(listOf(puces), "l", 0, 0, BlockType.NUMBERED).single().type)
    }

    @Test
    fun `trier garde les portions avec leur ligne et range les nombres comme des nombres`() {
        val bloc = Block(type = BlockType.TEXT, text = "lot 10\nÉcrou\nlot 2\nclou", spans = listOf(StyleSpan(7, 12, bold = true)))
        val trie = PageWord.trier(bloc)
        assertEquals("clou\nÉcrou\nlot 2\nlot 10", trie.text)
        assertEquals(listOf(StyleSpan(5, 10, bold = true)), trie.spans)
    }

    @Test
    fun `remplacer tout compte et recale les portions`() {
        val (blocs, n) = PageWord.remplacerTout(listOf(paragraphe), "LIGNE", "L")
        assertEquals(2, n)
        assertEquals("titre\nL deux\nL trois", blocs.single().text)
        assertEquals(listOf(StyleSpan(0, 5, bold = true), StyleSpan(8, 11, colorIndex = 3)), blocs.single().spans)
        assertEquals(2, PageWord.compter(listOf(paragraphe), "ligne"))
    }

    @Test
    fun `couper aux bords ne cree pas de moitie vide`() {
        assertNull(PageWord.couper(paragraphe, 0).first)
        assertNull(PageWord.couper(paragraphe, 3).second)
    }

    @Test
    fun `la numerotation continue d'une liste numerotee a la suivante`() {
        val blocs = listOf(
            Block(type = BlockType.NUMBERED, text = "un\ndeux"),
            Block(type = BlockType.TEXT, text = "paragraphe"),
            Block(type = BlockType.BULLET, text = "puce"),
            Block(type = BlockType.NUMBERED, text = "trois\n\ncinq")
        )
        assertEquals(listOf(1, 1, 1, 3), PageWord.premiersNumeros(blocs))
    }

    @Test
    fun `effacer en debut de paragraphe le recolle a celui du dessus`() {
        val a = Block(id = "a", type = BlockType.BULLET, text = "jefjkdsf", spans = listOf(StyleSpan(0, 3, bold = true)))
        val b = Block(id = "b", type = BlockType.TEXT, text = "suite", spans = listOf(StyleSpan(0, 5, italic = true)))
        val (blocs, curseur) = PageWord.fusionnerAvecPrecedent(listOf(a, b), "b")
        assertEquals(listOf("jefjkdsfsuite"), blocs.map { it.text })
        assertEquals(BlockType.BULLET, blocs.single().type)
        assertEquals(listOf(StyleSpan(0, 3, bold = true), StyleSpan(8, 13, italic = true)), blocs.single().spans)
        assertEquals("a" to 8, curseur)
    }

    @Test
    fun `un paragraphe vide sous une image disparait a l'effacement`() {
        val image = Block(id = "i", type = BlockType.IMAGE)
        val vide = Block(id = "v", type = BlockType.TEXT, text = "")
        assertEquals(listOf("i"), PageWord.fusionnerAvecPrecedent(listOf(image, vide), "v").first.map { it.id })
        // Un paragraphe non vide sous une image reste en place.
        val plein = vide.copy(text = "texte")
        assertEquals(listOf("i", "v"), PageWord.fusionnerAvecPrecedent(listOf(image, plein), "v").first.map { it.id })
    }

    @Test
    fun `retirer la puce d'une ligne vide garde le curseur sur cette ligne`() {
        val liste = Block(id = "l", type = BlockType.NUMBERED, text = "jefjkdsf\n")
        val avant = listOf(liste)
        // Curseur sur la 2e ligne, vide (position 9).
        val apres = PageWord.basculerListe(avant, "l", 9, 9, BlockType.NUMBERED)
        assertEquals(listOf(BlockType.NUMBERED, BlockType.TEXT), apres.map { it.type })
        val (bloc, position) = PageWord.suivreCurseur(avant, apres, "l", 9)!!
        assertEquals(apres[1].id, bloc)
        assertEquals(0, position)
    }

    @Test
    fun `une image s'aligne au centre ou a droite`() {
        val image = Block(id = "i", type = BlockType.IMAGE)
        assertEquals("CENTRE", PageWord.aligner(listOf(image), "i", 0, 0, Alignement.CENTRE).single().alignement)
    }

    /** L'ancien calcul, occurrence par occurrence (texte recopié et portions recalées à chaque fois). */
    private fun remplacerReference(texte0: String, spans0: List<StyleSpan>, cherche: String, par: String): Pair<String, List<StyleSpan>> {
        var texte = texte0
        var portions = spans0
        var i = texte.indexOf(cherche, ignoreCase = true)
        while (i >= 0) {
            val nouveau = texte.substring(0, i) + par + texte.substring(i + cherche.length)
            portions = TextStyles.remap(portions, texte, nouveau)
            texte = nouveau
            i = texte.indexOf(cherche, i + par.length, ignoreCase = true)
        }
        return texte to portions
    }

    @Test
    fun `remplacer en une passe donne exactement l'ancien calcul, portions comprises`() {
        val textes = listOf(
            "bonjour Bonjour BONJOUR", "aaaa aaaa", "abab abba", "Être été ÊTRE", "ab", "xabcabcx", "ligne\nLIGNE\nligne",
        )
        val remplacements = listOf(
            "bonjour" to "bonsoir", "a" to "aa", "aa" to "a", "ab" to "", "ab" to "ba", "été" to "ÉTÉ",
            "abc" to "abcabc", "ligne" to "L", "x" to "x", "Bonjour" to "bonjour",
        )
        val portions = { t: String ->
            listOf(
                listOf(StyleSpan(0, minOf(3, t.length), bold = true)),
                listOf(StyleSpan(1, minOf(5, t.length), italic = true), StyleSpan(minOf(6, t.length), t.length, colorIndex = 2)),
                (0 until t.length step 2).map { StyleSpan(it, minOf(it + 1, t.length), underline = true) },
                emptyList(),
            )
        }
        var cas = 0
        for (texte in textes) for ((cherche, par) in remplacements) for (spans in portions(texte)) {
            val (attendu, attendues) = remplacerReference(texte, spans, cherche, par)
            val (obtenu, obtenues, _) = PageWord.remplacerDansTexte(texte, spans, cherche, par)
            assertEquals("« $texte » : $cherche → $par", attendu, obtenu)
            assertEquals("portions de « $texte » : $cherche → $par, $spans", attendues, obtenues)
            cas++
        }
        assertEquals(textes.size * remplacements.size * 4, cas)
    }

    @Test
    fun `remplacer dans un long texte aux milliers d'occurrences reste rapide`() {
        val texte = "un mot, ".repeat(25_000) // 200 000 caractères, 25 000 occurrences
        val bloc = Block(type = BlockType.TEXT, text = texte, spans = listOf(StyleSpan(0, 2, bold = true), StyleSpan(texte.length - 4, texte.length, italic = true)))
        val debut = System.nanoTime()
        val (blocs, n) = PageWord.remplacerTout(listOf(bloc), "mot", "terme")
        val millisecondes = (System.nanoTime() - debut) / 1_000_000
        assertEquals(25_000, n)
        assertEquals("un terme, ".repeat(25_000), blocs.single().text)
        assertEquals(StyleSpan(0, 2, bold = true), blocs.single().spans.first())
        assertEquals(blocs.single().text.length, blocs.single().spans.last().end)
        assertTrue("$millisecondes ms", millisecondes < 2_000)
    }
}
