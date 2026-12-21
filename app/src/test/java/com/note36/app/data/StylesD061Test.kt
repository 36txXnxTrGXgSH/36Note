package com.note36.app.data

import com.note36.app.data.exchange.Exporter
import com.note36.app.data.exchange.HtmlImporter
import com.note36.app.data.exchange.HtmlSupport
import com.note36.app.data.exchange.MarkdownImporter
import com.note36.app.widget.WidgetContent
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import javax.crypto.spec.SecretKeySpec

/**
 * Menu « Styles » (1.27, D-061 de 36Note Windows) : format, règles des portions et des blocs,
 * exports. Les vecteurs `vecteurs-rust/styles-d061.json` ont été écrits par le PC
 * (`note36-core` 0.1.4) : le téléphone doit en relire chaque élément, le réécrire **au même
 * octet** et en calculer la même forme canonique et la même empreinte. Toutes les données sont
 * inventées.
 */
class StylesD061Test {

    private val lecteur = Json { ignoreUnknownKeys = true }

    private fun vecteur(): JsonObject {
        val texte = checkNotNull(javaClass.classLoader?.getResource("vecteurs-rust/styles-d061.json")) {
            "vecteurs-rust/styles-d061.json absent des ressources de test"
        }.readText(Charsets.UTF_8)
        return Json.parseToJsonElement(texte.removePrefix("\uFEFF")).jsonObject
    }

    private fun JsonObject.texte(cle: String) = getValue(cle).jsonPrimitive.content

    private fun cas(nom: String): JsonObject =
        vecteur().getValue("cas").jsonArray.map { it.jsonObject }.first { it.texte("nom") == nom }

    private fun relu(nom: String): Item = lecteur.decodeFromString(Item.serializer(), cas(nom).texte("entreeTexte"))

    // ------------------------------------------------------------------ format et empreinte

    @Test
    fun `les vecteurs du PC sont relus et reecrits au meme octet, meme empreinte`() {
        val tous = vecteur().getValue("cas").jsonArray.map { it.jsonObject }
        assertEquals(6, tous.size)
        for (c in tous) {
            val nom = c.texte("nom")
            val entree = c.texte("entreeTexte")
            val item = lecteur.decodeFromString(Item.serializer(), entree)
            assertEquals("SHA-256 du cas $nom", c.texte("empreinte"), Empreinte.sha256(c.texte("formeCanonique")))
            assertEquals("forme canonique du cas $nom", c.texte("formeCanonique"), Empreinte.formeCanonique(item))
            assertEquals("empreinte du cas $nom", c.texte("empreinte"), Empreinte.de(item))
            // Réécrit comme le dépôt l'enregistre : les octets du PC (ou leur forme réécrite, pour
            // un fichier tapé à la main qui écrit des `false` et des `null`).
            val attendu = c["reecrit"]?.jsonPrimitive?.content ?: entree
            assertEquals("octets du cas $nom", attendu, Empreinte.json.encodeToString(Item.serializer(), item))
        }
    }

    @Test
    fun `une note sans ces styles ne change pas d'un octet`() {
        val item = relu("sans-style")
        val octets = Empreinte.json.encodeToString(Item.serializer(), item)
        assertEquals(cas("sans-style").texte("entreeTexte"), octets)
        assertFalse(octets.contains("\"code\""))
        assertFalse(octets.contains("\"mono\""))
        assertFalse(octets.contains("\"majuscules\""))
        assertFalse(octets.contains("\"style\""))
        // Les champs connus ne passent plus par les « inconnus » (D-040).
        item.blocks.forEach { b ->
            assertTrue(b.inconnus.isEmpty())
            b.spans.forEach { assertTrue(it.inconnus.isEmpty()) }
        }
    }

    @Test
    fun `champs relus a leur place, style futur garde tel quel`() {
        val portions = relu("portions-code-mono-majuscules").blocks.first().spans
        assertTrue(portions.any { it.code && !it.mono })
        assertTrue(portions.any { it.mono })
        assertTrue(portions.any { it.majuscules && it.bold })
        val blocs = relu("bloc-chapeau-et-bloc-code").blocks
        assertTrue(blocs.any { it.estChapeau })
        assertTrue(blocs.any { it.estCode })
        val futur = relu("style-de-paragraphe-futur").blocks.first { it.style != null }
        assertEquals("encadre", futur.style)
        assertFalse(futur.estCode)
        assertFalse(futur.estChapeau)
        val cellule = relu("cellule-en-code").blocks.first { it.type == BlockType.TABLE }
        assertTrue(cellule.table!!.cellSpans.values.flatten().any { it.code })
    }

    // ------------------------------------------------------------------ portions

    @Test
    fun `memeStyleQue, isEmpty et ecriture seulement a vrai`() {
        val code = StyleSpan(0, 3, code = true)
        assertFalse(code.isEmpty)
        assertFalse(StyleSpan(0, 3, mono = true).isEmpty)
        assertFalse(StyleSpan(0, 3, majuscules = true).isEmpty)
        assertTrue(StyleSpan(0, 3).isEmpty)
        assertFalse(code.memeStyleQue(StyleSpan(3, 5)))
        assertFalse(code.memeStyleQue(StyleSpan(3, 5, mono = true)))
        assertTrue(code.memeStyleQue(StyleSpan(3, 5, code = true)))
        val ecrit = Empreinte.json.encodeToString(StyleSpan.serializer(), StyleSpan(0, 1, bold = true))
        assertFalse(ecrit.contains("code") || ecrit.contains("mono") || ecrit.contains("majuscules"))
        assertTrue(Empreinte.json.encodeToString(StyleSpan.serializer(), code).contains("\"code\":true"))
    }

    @Test
    fun `basculer, frappe, fusion et Effacer la mise en forme`() {
        val texte = "lancer cargo test"
        val pose = TextStyles.basculer(emptyList(), 7, 17, Attribut.CODE)
        assertEquals(listOf(StyleSpan(7, 17, code = true)), pose)
        // Second appui : retiré.
        assertTrue(TextStyles.basculer(pose, 7, 17, Attribut.CODE).isEmpty())
        // Une partie seulement en code : le premier appui pose partout.
        assertTrue(TextStyles.basculer(listOf(StyleSpan(7, 12, code = true)), 7, 17, Attribut.CODE).single().let { it.code && it.start == 7 && it.end == 17 })
        // Frappe devant : la portion suit.
        assertEquals(listOf(StyleSpan(8, 18, code = true)), TextStyles.remap(pose, texte, "L$texte"))
        // Deux portions de code qui se touchent fusionnent.
        assertEquals(listOf(StyleSpan(0, 6, code = true)), TextStyles.normalize(listOf(StyleSpan(0, 3, code = true), StyleSpan(3, 6, code = true))))
        // « Effacer la mise en forme » retire aussi ces styles.
        val tout = listOf(StyleSpan(0, 17, code = true, mono = true, majuscules = true, bold = true))
        assertTrue(TextStyles.clear(tout, 0, 17).isEmpty())
        // Machine à écrire et majuscules se cumulent avec le gras.
        val mono = TextStyles.basculer(listOf(StyleSpan(0, 6, bold = true)), 0, 6, Attribut.MONO)
        assertTrue(mono.single().bold && mono.single().mono)
    }

    @Test
    fun `la recherche et le widget gardent le texte et les styles`() {
        val bloc = Block(id = "b", text = "Lire le journal", spans = listOf(StyleSpan(0, 4, majuscules = true), StyleSpan(8, 15, code = true)), style = Block.STYLE_CHAPEAU)
        // Le texte enregistré garde sa casse : une recherche de « Lire » le trouve, pas « LIRE ».
        assertTrue(bloc.text.contains("Lire"))
        assertEquals("LIRE le journal", MenuStyles.texteAffiche(bloc.text, bloc.spans))
        val apres = WidgetContent.replaceLine(listOf(bloc), "b", 0, "Lire bien le journal").single()
        assertEquals(Block.STYLE_CHAPEAU, apres.style)
        assertEquals(listOf(StyleSpan(0, 4, majuscules = true), StyleSpan(13, 20, code = true)), apres.spans)
    }

    @Test
    fun `majuscules a l'affichage, meme longueur, lettre double gardee`() {
        val tous = listOf(StyleSpan(0, 100, majuscules = true))
        assertEquals("STRAßE ÉTÉ", MenuStyles.texteAffiche("straße été", tous))
        // « ŉ » a une capitale de deux lettres : il reste tel quel.
        assertEquals("ŉA", MenuStyles.texteAffiche("ŉa", tous))
        // Lettre hors du plan de base (paire de substitution) : capitale d'une seule lettre.
        val deseret = "\uD801\uDC28" // DESERET SMALL LETTER LONG I
        assertEquals("\uD801\uDC00", MenuStyles.texteAffiche(deseret, tous))
        assertEquals("abC", MenuStyles.texteAffiche("abc", listOf(StyleSpan(2, 3, majuscules = true))))
        // Sans majuscules, le texte est rendu tel quel.
        assertEquals("abc", MenuStyles.texteAffiche("abc", listOf(StyleSpan(0, 3, code = true))))
    }

    @Test
    fun `Tab dans un bloc de code, quatre espaces comme le PC, un collage garde ses tabulations`() {
        // Tab au bout d'une ligne, puis au milieu : quatre espaces, le curseur après eux.
        assertEquals("if x:\n    " to 10, MenuStyles.tabulationEnEspaces("if x:\n", "if x:\n\t", 7))
        assertEquals("a    b" to 5, MenuStyles.tabulationEnEspaces("ab", "a\tb", 2))
        // Tab sur une sélection (« XYZ ») : elle est remplacée par les espaces.
        assertEquals("ab    cd" to 6, MenuStyles.tabulationEnEspaces("abXYZcd", "ab\tcd", 3))
        // Juste après une tabulation déjà là (collée) : seule la nouvelle change.
        assertEquals("a\t    b" to 6, MenuStyles.tabulationEnEspaces("a\tb", "a\t\tb", 3))
        // Un collage de plusieurs caractères, une autre lettre, un curseur ailleurs : rien.
        assertNull(MenuStyles.tabulationEnEspaces("ab", "a1\t2b", 4))
        assertNull(MenuStyles.tabulationEnEspaces("ab", "axb", 2))
        assertNull(MenuStyles.tabulationEnEspaces("ab", "a\tb", 3))
        assertNull(MenuStyles.tabulationEnEspaces("ab", "a\tb", 0))
    }

    // ------------------------------------------------------------------ menu

    @Test
    fun `etat du menu, coche et entrees permises`() {
        val bloc = Block(id = "b", text = "un deux", spans = listOf(StyleSpan(0, 2, code = true, highlight = MenuStyles.TEINTE_SURLIGNEUR)), style = Block.STYLE_CHAPEAU)
        val surCode = MenuStyles.etat(bloc.text, bloc.spans, 0, 2, bloc)
        assertTrue(surCode.actif(MenuStyles.Style.CODE_EN_LIGNE))
        assertTrue(surCode.actif(MenuStyles.Style.SURLIGNEUR))
        assertFalse(surCode.actif(MenuStyles.Style.MACHINE_A_ECRIRE))
        assertTrue(surCode.actif(MenuStyles.Style.CHAPEAU))
        assertFalse(surCode.actif(MenuStyles.Style.BLOC_DE_CODE))
        assertTrue(surCode.permis(MenuStyles.Style.EFFACER))
        // Sélection plus large que le code : pas coché.
        assertFalse(MenuStyles.etat(bloc.text, bloc.spans, 0, 7, bloc).actif(MenuStyles.Style.CODE_EN_LIGNE))
        // Petit : le cran −1 sans taille en points.
        val petit = MenuStyles.etat("abc", listOf(StyleSpan(0, 3, sizeStep = -1)), 0, 3, null)
        assertTrue(petit.actif(MenuStyles.Style.PETIT))
        assertFalse(MenuStyles.etat("abc", listOf(StyleSpan(0, 3, sizeStep = -1, taillePt = 9)), 0, 3, null).actif(MenuStyles.Style.PETIT))
        // Dans une cellule : pas de style de paragraphe.
        assertFalse(petit.permis(MenuStyles.Style.CHAPEAU))
        assertFalse(petit.permis(MenuStyles.Style.BLOC_DE_CODE))
        // Rien à effacer sur un texte nu.
        assertFalse(MenuStyles.etat("abc", emptyList(), 0, 3, Block(id = "n", text = "abc")).permis(MenuStyles.Style.EFFACER))
        // Mêmes entrées, même ordre que le PC.
        assertEquals(
            listOf("Code en ligne", "Machine à écrire", "Surligneur", "Petit", "Majuscules", "Chapeau", "Bloc de code", "Effacer les styles"),
            MenuStyles.Style.entries.map { it.libelle }
        )
        assertEquals(
            listOf("Ctrl+Maj+E", "Ctrl+Maj+M", "Ctrl+Maj+H", "Ctrl+Maj+,", "Ctrl+Maj+U", "Ctrl+Maj+P", "Ctrl+Maj+C", "Ctrl+Espace"),
            MenuStyles.Style.entries.map { it.raccourci }
        )
    }

    // ------------------------------------------------------------------ styles de paragraphe

    private val troisLignes = Block(id = "p", text = "un\ndeux\ntrois", spans = listOf(StyleSpan(3, 7, bold = true)))

    @Test
    fun `chapeau sur une ligne, le bloc est coupe, second appui le retire`() {
        val apres = PageWord.basculerStyle(listOf(troisLignes), "p", 4, 4, Block.STYLE_CHAPEAU)
        assertEquals(listOf("un", "deux", "trois"), apres.map { it.text })
        assertEquals(listOf(null, Block.STYLE_CHAPEAU, null), apres.map { it.style })
        assertEquals(listOf(StyleSpan(0, 4, bold = true)), apres[1].spans)
        // Second appui, sans sélection : tout le bloc stylé perd son style.
        val retire = PageWord.basculerStyle(apres, apres[1].id, 0, 0, Block.STYLE_CHAPEAU)
        assertTrue(retire.all { it.style == null })
        // Tout le bloc, sélectionné : il garde son identifiant.
        val entier = PageWord.basculerStyle(listOf(troisLignes), "p", 0, troisLignes.text.length, Block.STYLE_CHAPEAU)
        assertEquals(listOf("p"), entier.map { it.id })
        assertEquals(Block.STYLE_CHAPEAU, entier.single().style)
    }

    @Test
    fun `bloc de code, une liste redevient texte, les blocs de code voisins se reunissent`() {
        val liste = Block(id = "l", type = BlockType.BULLET, text = "a\nb")
        val code = PageWord.definirStyle(listOf(liste), "l", 0, 3, Block.STYLE_CODE).single()
        assertEquals(BlockType.TEXT, code.type)
        assertTrue(code.estCode)
        val avant = Block(id = "c1", text = "x = 1", style = Block.STYLE_CODE)
        val milieu = Block(id = "m", text = "y = 2")
        val reunis = PageWord.basculerStyle(listOf(avant, milieu), "m", 0, 0, Block.STYLE_CODE)
        assertEquals(1, reunis.size)
        assertEquals("x = 1\ny = 2", reunis.single().text)
        assertTrue(reunis.single().estCode)
        // Convertir un bloc de code en liste lui retire le style.
        val enListe = PageWord.basculerListe(reunis, reunis.single().id, 0, 0, BlockType.BULLET)
        assertTrue(enListe.none { it.style == Block.STYLE_CODE && it.type == BlockType.BULLET })
        // Tableaux et images ne prennent pas de style.
        val tableau = Block(id = "t", type = BlockType.TABLE, table = TableData(rows = listOf(listOf("a"))))
        assertEquals(listOf(tableau), PageWord.definirStyle(listOf(tableau), "t", 0, 0, Block.STYLE_CHAPEAU))
    }

    @Test
    fun `couper garde le style, la position globale suit coupe et fusion`() {
        val bloc = Block(id = "c", text = "a\nb\nc", style = Block.STYLE_CODE, alignement = null)
        val (haut, bas) = PageWord.couper(bloc, 1)
        assertEquals(Block.STYLE_CODE, haut!!.style)
        assertEquals(Block.STYLE_CODE, bas!!.style)
        val coupe = listOf(haut, bas)
        val p = PageWord.positionGlobale(listOf(bloc), "c", 3)!!
        val (id, decalage) = PageWord.depuisPositionGlobale(coupe, p)!!
        assertEquals(bas.id, id)
        assertEquals(1, decalage)
    }

    @Test
    fun `Entree dans un bloc de code, reste dedans, sort sur la derniere ligne vide`() {
        val code = Block(id = "c", text = "let x = 1;", style = Block.STYLE_CODE)
        // Au milieu ou au bout d'une ligne non vide : simple saut de ligne.
        assertNull(PageWord.entreeDansStyle(listOf(code), "c", 4))
        assertNull(PageWord.entreeDansStyle(listOf(code), "c", code.text.length))
        // Dernière ligne vide : on sort, la ligne vide devient un paragraphe ordinaire après le bloc.
        val avecVide = code.copy(text = "let x = 1;\n")
        val sortie = PageWord.entreeDansStyle(listOf(avecVide), "c", avecVide.text.length)
        assertNotNull(sortie)
        val (blocs, focus) = sortie!!
        assertEquals(listOf("let x = 1;", ""), blocs.map { it.text })
        assertEquals(listOf(Block.STYLE_CODE, null), blocs.map { it.style })
        assertEquals(blocs[1].id to 0, focus)
        // Bloc réduit à une ligne vide : il perd simplement son style.
        val seul = PageWord.entreeDansStyle(listOf(code.copy(text = "")), "c", 0)!!
        assertNull(seul.first.single().style)
    }

    @Test
    fun `Entree dans un chapeau, coupe, et la suite perd le style au bout de la ligne`() {
        val chapeau = Block(id = "h", text = "Une introduction", style = Block.STYLE_CHAPEAU)
        val (auBout, focus) = PageWord.entreeDansStyle(listOf(chapeau), "h", chapeau.text.length)!!
        assertEquals(listOf("Une introduction", ""), auBout.map { it.text })
        assertEquals(listOf(Block.STYLE_CHAPEAU, null), auBout.map { it.style })
        assertEquals(auBout[1].id to 0, focus)
        val (milieu, _) = PageWord.entreeDansStyle(listOf(chapeau), "h", 3)!!
        assertEquals(listOf("Une", " introduction"), milieu.map { it.text })
        assertEquals(listOf(Block.STYLE_CHAPEAU, Block.STYLE_CHAPEAU), milieu.map { it.style })
    }

    // ------------------------------------------------------------------ exports et imports

    private fun blocsMarkdown(): List<Block> {
        val md = vecteur().getValue("markdown").jsonObject
        return lecteur.decodeFromJsonElement(ListSerializer(Block.serializer()), md.getValue("blocs"))
    }

    @Test
    fun `export Markdown identique au PC`() {
        val attendu = vecteur().getValue("markdown").jsonObject.texte("markdown")
        val obtenu = Exporter.blocksToMarkdown(blocsMarkdown())
        assertEquals(attendu.trimEnd(), obtenu.trimEnd())
    }

    @Test
    fun `import Markdown, code en ligne et blocs de code`() {
        val attendu = vecteur().getValue("markdown").jsonObject.texte("markdown")
        val blocs = MarkdownImporter.parse(attendu).blocks
        val code = blocs.first { it.text.startsWith("lancer cargo") }
        assertEquals("lancer cargo test puis relire", code.text)
        assertEquals(listOf(StyleSpan(7, 17, code = true)), code.spans)
        val accent = blocs.first { it.text.startsWith("un ") }
        assertEquals("un `accent` grave", accent.text)
        assertTrue(accent.spans.single().code)
        val blocsCode = blocs.filter { it.estCode }
        assertEquals(listOf("let x = 1;\n```\nfin", "a\nb"), blocsCode.map { it.text })
        val liste = blocs.first { it.type == BlockType.BULLET }
        assertEquals("lancer make\nsans code", liste.text)
        assertEquals(listOf(StyleSpan(7, 11, code = true)), liste.spans)
        // Une suite d'accents graves sans fermante reste écrite.
        assertEquals("a `b", MarkdownImporter.parse("a `b").blocks.single().text)
    }

    @Test
    fun `HTML, aller-retour des styles`() {
        val blocs = listOf(
            Block(id = "1", text = "Pour commencer", style = Block.STYLE_CHAPEAU),
            Block(id = "2", text = "lancer cargo test, LIRE", spans = listOf(StyleSpan(7, 17, code = true), StyleSpan(19, 23, majuscules = true))),
            Block(id = "3", text = "machine <a>", spans = listOf(StyleSpan(0, 7, mono = true))),
            Block(id = "4", text = "fn main() {\n    x < 1;\n}", style = Block.STYLE_CODE)
        )
        val html = HtmlSupport.blocksToHtmlBody(blocs)
        assertTrue(html, html.contains("<code>cargo test</code>"))
        assertTrue(html, html.contains("<tt>machine</tt>"))
        assertTrue(html, html.contains("text-transform:uppercase"))
        assertTrue(html, html.contains("<pre><code>fn main() {\n    x &lt; 1;\n}</code></pre>"))
        assertTrue(html, html.contains("class=\"lead\""))
        val relus = HtmlImporter.parse("<html><body>$html</body></html>").blocks
        assertEquals(blocs.map { it.text }, relus.map { it.text })
        assertEquals(blocs.map { it.style }, relus.map { it.style })
        assertEquals(blocs[1].spans, relus[1].spans)
        assertEquals(blocs[2].spans, relus[2].spans)
        // Collage venu d'ailleurs : kbd, police à chasse fixe.
        val ailleurs = HtmlImporter.parse("<p>Tapez <kbd>Entrée</kbd> puis <span style=\"font-family: Courier New\">ok</span></p>").blocks.single()
        assertEquals("Tapez Entrée puis ok", ailleurs.text)
        assertEquals(listOf(StyleSpan(6, 12, code = true), StyleSpan(18, 20, mono = true)), ailleurs.spans)
    }
}

/** Une note protégée : ses blocs chiffrés gardent les styles (Base64 d'Android, d'où Robolectric). */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [33])
class StylesD061ProtegeesTest {
    @Test
    fun `une note protegee garde ses styles une fois chiffree`() {
        val blocs = listOf(
            Block(id = "h", text = "Introduction", style = Block.STYLE_CHAPEAU),
            Block(id = "c", text = "x = 1", style = Block.STYLE_CODE),
            Block(id = "p", text = "un deux", spans = listOf(StyleSpan(0, 2, code = true), StyleSpan(3, 7, mono = true, majuscules = true)))
        )
        val cle = SecretKeySpec(ByteArray(32) { 3 }, "AES")
        val serie = ListSerializer(Block.serializer())
        val charge = Crypto.encrypt(cle, Empreinte.json.encodeToString(serie, blocs))
        assertEquals(blocs, Empreinte.json.decodeFromString(serie, Crypto.decryptToString(cle, charge)))
    }
}
