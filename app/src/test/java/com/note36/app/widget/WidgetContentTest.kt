package com.note36.app.widget

import com.note36.app.data.Block
import com.note36.app.data.BlockType
import com.note36.app.data.StyleSpan
import com.note36.app.data.TableData
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * La projection d'une note en lignes de bureau, et le retour.
 *
 * ## Ce que ces tests protègent
 * Le widget est le seul endroit de 36Note où l'on écrit dans une note **sans voir le reste**.
 * Une erreur de découpage n'y produit pas un affichage de travers : elle écrase la mauvaise
 * ligne, ou détruit un tableau, dans un fichier que l'utilisateur croit intact. D'où une logique
 * pure, sans Android, et vérifiée dans les deux sens — ce qu'on affiche et ce qu'on réécrit.
 */
class WidgetContentTest {

    private fun texte(id: String, contenu: String) =
        Block(id = id, type = BlockType.TEXT, text = contenu)

    private fun puces(id: String, vararg elements: String) =
        Block(id = id, type = BlockType.BULLET, text = elements.joinToString("\n"))

    // ---------------------------------------------------------------- affichage

    @Test
    fun `un paragraphe donne une ligne, une liste en donne une par element`() {
        val blocs = listOf(texte("p", "Rendez-vous jeudi"), puces("l", "pain", "lait", "café"))
        val lignes = WidgetContent.lines(blocs)

        assertEquals(4, lignes.size)
        assertEquals("Rendez-vous jeudi", lignes[0].affiche)
        assertEquals("•  pain", lignes[1].affiche)
        assertEquals("•  café", lignes[3].affiche)
        // Le texte proposé à l'édition est nu : la puce est un ornement d'affichage.
        assertEquals("pain", lignes[1].brut)
    }

    @Test
    fun `une liste numerotee affiche ses numeros`() {
        val bloc = Block(id = "n", type = BlockType.NUMBERED, text = "premier\ndeuxième")
        val lignes = WidgetContent.lines(listOf(bloc))
        assertEquals("1.  premier", lignes[0].affiche)
        assertEquals("2.  deuxième", lignes[1].affiche)
    }

    @Test
    fun `une liste vide ne fabrique pas de puce fantome`() {
        // `split` sur une chaîne vide renvoie un élément vide : sans garde, une liste qu'on vient
        // de créer afficherait une puce seule sur le bureau.
        assertTrue(WidgetContent.lines(listOf(puces("l", ""))).isEmpty())
    }

    @Test
    fun `un tableau s'affiche ligne par ligne et n'est pas editable`() {
        val bloc = Block(
            id = "t",
            type = BlockType.TABLE,
            table = TableData(rows = listOf(listOf("Article", "Prix"), listOf("Vis", "3")))
        )
        val lignes = WidgetContent.lines(listOf(bloc))

        assertEquals(2, lignes.size)
        assertEquals("Article  ·  Prix", lignes[0].affiche)
        assertFalse(
            "Une cellule ne s'édite pas dans un champ d'une ligne : le clic doit ouvrir 36Note",
            lignes[0].editable
        )
    }

    @Test
    fun `les paragraphes vides ne prennent pas de place, sauf sur une note toute neuve`() {
        val avecContenu = listOf(texte("a", "utile"), texte("b", "   "))
        assertEquals(1, WidgetContent.lines(avecContenu).size)

        // Une note créée à l'instant n'a qu'un bloc vide : la masquer donnerait un widget vide
        // au lieu d'une note prête à recevoir du texte.
        assertEquals(1, WidgetContent.lines(listOf(texte("seul", ""))).size)
    }

    @Test
    fun `le nombre de lignes est borne`() {
        val enorme = Block(
            id = "l",
            type = BlockType.BULLET,
            text = (1..2_000).joinToString("\n") { "élément $it" }
        )
        assertEquals(WidgetContent.LIGNES_MAX, WidgetContent.lines(listOf(enorme)).size)
    }

    // ---------------------------------------------------------------- réécriture

    @Test
    fun `corriger un element de liste ne touche pas aux autres`() {
        val blocs = listOf(puces("l", "pain", "lait", "café"))
        val apres = WidgetContent.replaceLine(blocs, "l", 1, "lait entier")
        assertEquals("pain\nlait entier\ncafé", apres.first().text)
    }

    @Test
    fun `la frappe continue sur une ligne ne la dedouble pas`() {
        var blocs = listOf(puces("a", "x", "pain", "z"))
        blocs = WidgetContent.replaceLine(blocs, "a", 1, "pain\nlait", ancien = "pain")
        blocs = WidgetContent.replaceLine(blocs, "a", 1, "pain\nlait frais", ancien = "pain\nlait")
        assertEquals("x\npain\nlait frais\nz", blocs.first().text)
    }

    @Test
    fun `une ligne qui n'est plus a sa place n'est pas ecrasee`() {
        val blocs = listOf(puces("a", "pain", "vis")) // « x », au-dessus, vient d'être retirée par le PC
        assertEquals(blocs, WidgetContent.replaceLine(blocs, "a", 1, "pain complet", ancien = "pain"))
        val paragraphe = listOf(texte("p", "écrit par le PC"))
        assertEquals(paragraphe, WidgetContent.replaceLine(paragraphe, "p", 0, "mon texte", ancien = "avant"))
    }

    @Test
    fun `vider l'unique ligne puis taper autre chose garde ce qui est tape`() {
        var blocs = listOf(puces("a", "pain"))
        blocs = WidgetContent.replaceLine(blocs, "a", 0, "", ancien = "pain")
        blocs = WidgetContent.replaceLine(blocs, "a", 0, "lait", ancien = "")
        assertEquals("lait", blocs.first().text)
    }

    @Test
    fun `corriger un paragraphe remplace son texte`() {
        val apres = WidgetContent.replaceLine(listOf(texte("p", "avant")), "p", 0, "après")
        assertEquals("après", apres.first().text)
    }

    @Test
    fun `la mise en forme suit le texte corrige depuis le bureau`() {
        // « bonjour » en couleur 3 ; on insère un mot devant depuis le widget.
        val bloc = texte("p", "bonjour").copy(
            spans = listOf(StyleSpan(start = 0, end = 7, colorIndex = 3))
        )
        val apres = WidgetContent.replaceLine(listOf(bloc), "p", 0, "eh bonjour").first()

        assertEquals("eh bonjour", apres.text)
        val portion = apres.spans.single()
        assertEquals("La couleur doit suivre le mot, pas rester sur les positions d'origine", 3, portion.colorIndex)
        assertEquals(10, portion.end)
    }

    @Test
    fun `un tableau n'est jamais reecrit depuis le bureau`() {
        val table = TableData(rows = listOf(listOf("Article", "Prix"), listOf("Vis", "3")))
        val blocs = listOf(Block(id = "t", type = BlockType.TABLE, table = table))
        val apres = WidgetContent.replaceLine(blocs, "t", 1, "n'importe quoi")
        assertEquals("Le tableau doit être rigoureusement intact", table, apres.first().table)
    }

    @Test
    fun `une ligne disparue laisse la note intacte`() {
        // La note a pu changer entre l'affichage du widget et le clic.
        val blocs = listOf(puces("l", "pain"))
        assertEquals(blocs, WidgetContent.replaceLine(blocs, "l", 7, "trop loin"))
        assertEquals(blocs, WidgetContent.replaceLine(blocs, "bloc-inconnu", 0, "ailleurs"))
    }

    // ---------------------------------------------------------------- ajout

    @Test
    fun `ajouter a la suite d'une liste donne une puce de plus`() {
        val blocs = listOf(puces("l", "pain", "lait"))
        val apres = WidgetContent.append(blocs, "café") { "neuf" }

        assertEquals("Le geste attendu est d'allonger la liste, pas d'y coller un paragraphe", 1, apres.size)
        assertEquals("pain\nlait\ncafé", apres.first().text)
    }

    @Test
    fun `ajouter a la suite d'un paragraphe cree un nouveau bloc`() {
        val apres = WidgetContent.append(listOf(texte("p", "déjà là")), "et ceci") { "neuf" }
        assertEquals(2, apres.size)
        assertEquals("et ceci", apres[1].text)
        assertEquals(BlockType.TEXT, apres[1].type)
        assertEquals("neuf", apres[1].id)
    }

    @Test
    fun `ajouter dans une note neuve remplit son bloc vide`() {
        // Sinon la première ligne écrite depuis le bureau s'afficherait sous une ligne blanche.
        val apres = WidgetContent.append(listOf(texte("seul", "")), "première ligne") { "neuf" }
        assertEquals(1, apres.size)
        assertEquals("première ligne", apres.first().text)
    }

    @Test
    fun `ajouter du vide ne fait rien`() {
        val blocs = listOf(texte("p", "intact"))
        assertEquals(blocs, WidgetContent.append(blocs, "   ") { "neuf" })
        assertEquals(blocs, WidgetContent.append(blocs, "") { "neuf" })
    }

    @Test
    fun `l'identite d'une ligne permet de la retrouver apres coup`() {
        // Deux éléments identiques dans une liste de courses ne sont pas rares : se repérer au
        // texte affiché écraserait le mauvais.
        val blocs = listOf(puces("l", "pain", "pain"))
        val lignes = WidgetContent.lines(blocs)
        val seconde = lignes.last()
        assertNotNull(seconde)

        val apres = WidgetContent.replaceLine(blocs, seconde.blockId, seconde.rang, "pain complet")
        assertEquals("pain\npain complet", apres.first().text)
    }
}
