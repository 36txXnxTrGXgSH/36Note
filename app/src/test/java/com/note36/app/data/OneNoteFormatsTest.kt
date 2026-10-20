package com.note36.app.data

import com.note36.app.data.exchange.DocxImporter
import com.note36.app.data.exchange.Exporter
import com.note36.app.data.exchange.HtmlImporter
import com.note36.app.data.exchange.HtmlSupport
import com.note36.app.data.exchange.ImportRouter
import java.io.ByteArrayOutputStream
import java.util.zip.ZipEntry
import java.util.zip.ZipOutputStream
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * Passerelles avec Microsoft OneNote : export HTML et import
 * des formats qu'il produit (page web .mht/.html, document Word .docx).
 */
class OneNoteFormatsTest {

    private val blocks = listOf(
        Block(id = "1", type = BlockType.TEXT, text = "Compte rendu de réunion"),
        Block(id = "2", type = BlockType.BULLET, text = "point un\npoint deux"),
        Block(id = "3", type = BlockType.NUMBERED, text = "étape A\nétape B"),
        Block(
            id = "4",
            type = BlockType.TABLE,
            table = TableData(rows = listOf(listOf("Tâche", "Qui"), listOf("Devis", "Marc")), headerRow = true)
        )
    )

    // ------------------------------------------------------------------ export

    @Test
    fun `export html contient les structures attendues`() {
        val html = HtmlSupport.noteToHtml("Réunion", blocks)
        assertTrue(html.contains("<h1>Réunion</h1>"))
        assertTrue(html.contains("<ul>"))
        assertTrue(html.contains("<li>point un</li>"))
        assertTrue(html.contains("<ol>"))
        assertTrue(html.contains("<table"))
        assertTrue(html.contains("<th>Tâche</th>"))
    }

    @Test
    fun `caracteres speciaux echappes a l export`() {
        val html = HtmlSupport.noteToHtml("A & B", listOf(Block(type = BlockType.TEXT, text = "5 < 10 & \"ok\"")))
        assertTrue(html.contains("A &amp; B"))
        assertTrue(html.contains("5 &lt; 10 &amp; &quot;ok&quot;"))
    }

    @Test
    fun `aller-retour html conserve le contenu`() {
        val html = HtmlSupport.noteToHtml("Réunion", blocks)
        val parsed = HtmlImporter.parse(html)

        assertEquals("Réunion", parsed.title)
        assertEquals(
            listOf(BlockType.TEXT, BlockType.BULLET, BlockType.NUMBERED, BlockType.TABLE),
            parsed.blocks.map { it.type }
        )
        assertEquals("point un\npoint deux", parsed.blocks[1].text)
        assertEquals("étape A\nétape B", parsed.blocks[2].text)
        val table = parsed.blocks[3].table
        assertNotNull(table)
        assertEquals(listOf("Tâche", "Qui"), table!!.rows[0])
        assertEquals(listOf("Devis", "Marc"), table.rows[1])
    }

    // ------------------------------------------------------------------ import HTML façon OneNote

    @Test
    fun `import d une page html style onenote`() {
        val onenoteHtml = """
            <html xmlns:o="urn:schemas-microsoft-com:office:office">
            <head><meta charset="utf-8"><style>p{margin:0}</style></head>
            <body>
            <div style="direction:ltr">
            <h1><span style="font-weight:bold">Notes du 12 mars</span></h1>
            <p><span lang="fr">Pr&eacute;parer le dossier&nbsp;client</span></p>
            <ul><li><span>appeler le fournisseur</span></li><li>relancer&nbsp;Marc</li></ul>
            <ol><li>valider le devis</li><li>signer</li></ol>
            <table><tr><td><p>Poste</p></td><td><p>Montant</p></td></tr>
            <tr><td><p>Serveur</p></td><td><p>1 200 &euro;</p></td></tr></table>
            </div>
            </body></html>
        """.trimIndent()

        val parsed = HtmlImporter.parse(onenoteHtml)
        assertEquals("Notes du 12 mars", parsed.title)
        assertEquals(
            listOf(BlockType.TEXT, BlockType.BULLET, BlockType.NUMBERED, BlockType.TABLE),
            parsed.blocks.map { it.type }
        )
        assertEquals("Préparer le dossier client", parsed.blocks[0].text)
        assertEquals("appeler le fournisseur\nrelancer Marc", parsed.blocks[1].text)
        assertEquals("valider le devis\nsigner", parsed.blocks[2].text)
        assertEquals(listOf("Poste", "Montant"), parsed.blocks[3].table!!.rows[0])
        assertEquals("1 200 €", parsed.blocks[3].table!!.rows[1][1])
    }

    @Test
    fun `import d un fichier mht quoted-printable`() {
        val mht = buildString {
            append("MIME-Version: 1.0\n")
            append("Content-Type: multipart/related; boundary=\"----=_NextPart_01\"\n\n")
            append("------=_NextPart_01\n")
            append("Content-Type: text/html; charset=\"utf-8\"\n")
            append("Content-Transfer-Encoding: quoted-printable\n\n")
            append("<html><body><h1>R=C3=A9union</h1><p>Budget valid=C3=A9 =\n")
            append("aujourd'hui</p><ul><li>relire</li></ul></body></html>\n")
            append("------=_NextPart_01--\n")
        }

        val parsed = HtmlImporter.parse(mht)
        assertEquals("Réunion", parsed.title)
        assertEquals("Budget validé aujourd'hui", parsed.blocks[0].text)
        assertEquals(BlockType.BULLET, parsed.blocks[1].type)
        assertEquals("relire", parsed.blocks[1].text)
    }

    // ------------------------------------------------------------------ import Word (.docx)

    private fun buildDocx(): ByteArray {
        val document = """
            <?xml version="1.0" encoding="UTF-8"?>
            <w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>
            <w:p><w:pPr><w:pStyle w:val="Title"/></w:pPr><w:r><w:t>Projet Alpha</w:t></w:r></w:p>
            <w:p><w:r><w:t xml:space="preserve">R&#233;sum&#233; du projet</w:t></w:r></w:p>
            <w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr></w:pPr><w:r><w:t>acheter</w:t></w:r></w:p>
            <w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr></w:pPr><w:r><w:t>installer</w:t></w:r></w:p>
            <w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="2"/></w:numPr></w:pPr><w:r><w:t>premier</w:t></w:r></w:p>
            <w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="2"/></w:numPr></w:pPr><w:r><w:t>second</w:t></w:r></w:p>
            <w:tbl>
              <w:tr><w:tc><w:p><w:r><w:t>Poste</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>Co&#251;t</w:t></w:r></w:p></w:tc></w:tr>
              <w:tr><w:tc><w:p><w:r><w:t>Licence</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>300</w:t></w:r></w:p></w:tc></w:tr>
            </w:tbl>
            </w:body></w:document>
        """.trimIndent()

        val numbering = """
            <?xml version="1.0" encoding="UTF-8"?>
            <w:numbering xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
            <w:abstractNum w:abstractNumId="10"><w:lvl w:ilvl="0"><w:numFmt w:val="bullet"/></w:lvl></w:abstractNum>
            <w:abstractNum w:abstractNumId="20"><w:lvl w:ilvl="0"><w:numFmt w:val="decimal"/></w:lvl></w:abstractNum>
            <w:num w:numId="1"><w:abstractNumId w:val="10"/></w:num>
            <w:num w:numId="2"><w:abstractNumId w:val="20"/></w:num>
            </w:numbering>
        """.trimIndent()

        val output = ByteArrayOutputStream()
        ZipOutputStream(output).use { zip ->
            zip.putNextEntry(ZipEntry("word/document.xml"))
            zip.write(document.toByteArray())
            zip.closeEntry()
            zip.putNextEntry(ZipEntry("word/numbering.xml"))
            zip.write(numbering.toByteArray())
            zip.closeEntry()
        }
        return output.toByteArray()
    }

    @Test
    fun `import d un document word exporte depuis onenote`() {
        val bytes = buildDocx()
        assertTrue(DocxImporter.isDocx(bytes))

        val parsed = DocxImporter.parse(bytes, fallbackTitle = "fichier")
        assertNotNull(parsed)
        assertEquals("Projet Alpha", parsed!!.title)
        assertEquals(
            listOf(BlockType.TEXT, BlockType.BULLET, BlockType.NUMBERED, BlockType.TABLE),
            parsed.blocks.map { it.type }
        )
        assertEquals("Résumé du projet", parsed.blocks[0].text)
        assertEquals("acheter\ninstaller", parsed.blocks[1].text)
        assertEquals("premier\nsecond", parsed.blocks[2].text)
        assertEquals(listOf("Poste", "Coût"), parsed.blocks[3].table!!.rows[0])
        assertEquals(listOf("Licence", "300"), parsed.blocks[3].table!!.rows[1])
    }

    // ------------------------------------------------------------------ routage

    @Test
    fun `le routeur reconnait chaque format`() {
        val docx = ImportRouter.route(buildDocx(), "Projet.docx")
        assertTrue(docx is ImportRouter.Outcome.Note)

        val html = ImportRouter.route(
            HtmlSupport.noteToHtml("Page", blocks).toByteArray(),
            "Page.html"
        )
        assertTrue(html is ImportRouter.Outcome.Note)

        val note36 = ImportRouter.route(
            Exporter.toNote36(listOf(Item(id = "x", type = ItemType.NOTE, title = "Test"))).toByteArray(),
            "sauvegarde.36note"
        )
        assertTrue(note36 is ImportRouter.Outcome.Document)

        val markdown = ImportRouter.route("# Titre\n\n- a\n- b\n".toByteArray(), "note.md")
        assertTrue(markdown is ImportRouter.Outcome.Note)

        val binary = ImportRouter.route(byteArrayOf(1, 0, 2, 0, 3), "photo.raw")
        assertEquals(ImportRouter.Outcome.Empty, binary)
    }

    // ------------------------------------------------------------------ cas limites réels

    @Test
    fun `mht avec encodage declare avant le type de contenu`() {
        val mht = buildString {
            append("MIME-Version: 1.0\n")
            append("Content-Type: multipart/related; boundary=\"----=_NextPart_01\"\n\n")
            append("------=_NextPart_01\n")
            append("Content-Location: file:///C:/page.htm\n")
            append("Content-Transfer-Encoding: quoted-printable\n")
            append("Content-Type: text/html; charset=\"utf-8\"\n\n")
            append("<html><body><h1>R=C3=A9union</h1><p>Budget valid=C3=A9</p></body></html>\n")
            append("------=_NextPart_01--\n")
        }
        val parsed = HtmlImporter.parse(mht)
        assertEquals("Réunion", parsed.title)
        assertEquals("Budget validé", parsed.blocks[0].text)
    }

    @Test
    fun `une ligne commencant par deux tirets ne coupe pas le contenu`() {
        val mht = buildString {
            append("MIME-Version: 1.0\n")
            append("Content-Type: multipart/related; boundary=\"----=_Part_9\"\n\n")
            append("------=_Part_9\n")
            append("Content-Type: text/html\n\n")
            append("<html><head><style>:root{\n--couleur:#fff;\n}</style></head>")
            append("<body><h1>Titre</h1><p>Contenu conservé</p></body></html>\n")
            append("------=_Part_9--\n")
        }
        val parsed = HtmlImporter.parse(mht)
        assertEquals("Titre", parsed.title)
        assertEquals("Contenu conservé", parsed.blocks[0].text)
    }

    @Test
    fun `tableau imbrique ne fait pas perdre les lignes du tableau parent`() {
        val html = """
            <body><table>
              <tr><td>A1</td><td>A2</td></tr>
              <tr><td><table><tr><td>interne</td></tr></table></td><td>B2</td></tr>
              <tr><td>C1</td><td>C2</td></tr>
            </table></body>
        """.trimIndent()

        val tables = HtmlImporter.parse(html).blocks.filter { it.type == BlockType.TABLE }
        val outer = tables.first { table -> table.table!!.rows.any { it.contains("A1") } }
        val rows = outer.table!!.rows.map { row -> row.filter { it.isNotBlank() } }
        assertTrue(rows.any { it.contains("A1") && it.contains("A2") })
        assertTrue(rows.any { it.contains("C1") && it.contains("C2") })
    }

    @Test
    fun `texte final hors liste reste un paragraphe`() {
        val parsed = HtmlImporter.parse("<body><p>Alpha</p><p>Beta</body>")
        assertEquals(listOf(BlockType.TEXT, BlockType.TEXT), parsed.blocks.map { it.type })
    }

    @Test
    fun `un attribut contenant un chevron ne pollue pas le texte`() {
        val parsed = HtmlImporter.parse("""<body><p title="a>b">Bonjour</p></body>""")
        assertEquals("Bonjour", parsed.blocks[0].text)
    }

    @Test
    fun `balise non refermee n explose pas le temps de traitement`() {
        val hostile = "<body>" + "<script ".repeat(5_000) + "<p>Texte</p></body>"
        val started = System.currentTimeMillis()
        HtmlImporter.parse(hostile)
        assertTrue(System.currentTimeMillis() - started < 3_000)
    }

    @Test
    fun `paragraphe word vide ne fait pas disparaitre le tableau suivant`() {
        val document = """
            <w:document xmlns:w="w"><w:body>
            <w:p><w:r><w:t>Intro</w:t></w:r></w:p>
            <w:p w:rsidR="00A" w:rsidRDefault="00A"/>
            <w:tbl><w:tr><w:tc><w:p><w:r><w:t>R1C1</w:t></w:r></w:p></w:tc>
            <w:tc><w:p><w:r><w:t>R1C2</w:t></w:r></w:p></w:tc></w:tr></w:tbl>
            <w:p><w:r><w:t>Fin</w:t></w:r></w:p>
            </w:body></w:document>
        """.trimIndent()

        val output = ByteArrayOutputStream()
        ZipOutputStream(output).use { zip ->
            zip.putNextEntry(ZipEntry("word/document.xml"))
            zip.write(document.toByteArray())
            zip.closeEntry()
        }

        val parsed = DocxImporter.parse(output.toByteArray())
        assertNotNull(parsed)
        assertEquals(
            listOf(BlockType.TEXT, BlockType.TABLE, BlockType.TEXT),
            parsed!!.blocks.map { it.type }
        )
        assertEquals(listOf("R1C1", "R1C2"), parsed.blocks[1].table!!.rows[0])
    }

    @Test
    fun `numId zero ne transforme pas un paragraphe en puce`() {
        val document = """
            <w:document xmlns:w="w"><w:body>
            <w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="0"/></w:numPr></w:pPr>
            <w:r><w:t>Paragraphe normal</w:t></w:r></w:p>
            </w:body></w:document>
        """.trimIndent()

        val output = ByteArrayOutputStream()
        ZipOutputStream(output).use { zip ->
            zip.putNextEntry(ZipEntry("word/document.xml"))
            zip.write(document.toByteArray())
            zip.closeEntry()
        }

        val parsed = DocxImporter.parse(output.toByteArray())
        assertEquals(BlockType.TEXT, parsed!!.blocks[0].type)
    }

    @Test
    fun `archive 36note avec BOM reste reconnue`() {
        val payload = "\uFEFF" + Exporter.toNote36(listOf(Item(id = "a", type = ItemType.NOTE, title = "T")))
        assertTrue(ImportRouter.route(payload.toByteArray(), "sauvegarde.36note") is ImportRouter.Outcome.Document)
    }

    // ------------------------------------------------------------------ compteur de dossiers

    @Test
    fun `comptage des notes par dossier`() {
        val items = listOf(
            Item(id = "racine", type = ItemType.FOLDER, title = "Racine"),
            Item(id = "n1", parentId = "racine", type = ItemType.NOTE),
            Item(id = "sous", parentId = "racine", type = ItemType.FOLDER),
            Item(id = "n2", parentId = "sous", type = ItemType.NOTE),
            Item(id = "n3", parentId = "sous", type = ItemType.NOTE),
            Item(id = "vide", type = ItemType.FOLDER)
        )
        val counts = FolderStats.countAll(items)

        assertEquals(3, counts["racine"]!!.notes)
        assertEquals(1, counts["racine"]!!.folders)
        assertEquals(2, counts["sous"]!!.notes)
        assertEquals(0, counts["vide"]!!.notes)
        assertEquals("3 notes · 1 dossier", counts["racine"]!!.label)
        assertEquals("aucune note", counts["vide"]!!.label)
    }
}
