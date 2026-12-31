package com.note36.app.partage

import com.note36.app.data.Block
import com.note36.app.data.BlockType
import com.note36.app.data.ImageRef
import com.note36.app.data.StyleSpan
import com.note36.app.data.TableData
import java.net.InetAddress
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** Partage depuis d'autres applications, aperçus de liens et insertion dans les tableaux. */
class PartageTest {

    // ------------------------------------------------------------------ partage

    @Test
    fun `l'adresse est extraite sans la ponctuation qui la suit`() {
        assertEquals("https://exemple.fr/page", Partage.premiereUrl("Voir https://exemple.fr/page."))
        assertNull(Partage.premiereUrl("aucun lien ici"))
    }

    @Test
    fun `un tweet partage reste entier, diese compris`() {
        val tweet = "#Android c'est super\nhttps://x.com/quelquun/status/123"
        val contenu = Partage.contenuDuTexte(tweet, null)
        assertEquals(tweet, contenu.texte)
        assertEquals("#Android c'est super", contenu.titre)
    }

    @Test
    fun `un lien seul est titre par son site`() {
        assertEquals("lemonde.fr", Partage.contenuDuTexte("https://www.lemonde.fr/article", null).titre)
    }

    @Test
    fun `texte et source tiennent dans un seul paragraphe, sans titre ajoute`() {
        val contenu = Partage.Contenu("Untel (@compte) on X", "à lire")
        val texte = Partage.texteAPoser(contenu, "https://exemple.fr/b")
        assertEquals("à lire\nSource : https://exemple.fr/b", texte)
        val blocs = Partage.poser(emptyList(), null, texte)
        assertEquals(1, blocs.size)
        assertEquals(BlockType.TEXT, blocs.first().type)
    }

    @Test
    fun `la source n'est pas repetee si le texte la contient`() {
        val contenu = Partage.contenuDuTexte("https://exemple.fr/a", "Article")
        assertEquals("https://exemple.fr/a", Partage.texteAPoser(contenu, "https://exemple.fr/a"))
    }

    @Test
    fun `sans apercu, les partages s'ajoutent au dernier paragraphe sans rien effacer`() {
        val span = StyleSpan(0, 4, colorIndex = 2)
        val existants = listOf(Block(type = BlockType.TEXT, text = "déjà là", spans = listOf(span)))
        val une = Partage.poser(existants, null, "lien 1")
        val deux = Partage.poser(une, null, "lien 2")
        assertEquals(1, deux.size)
        assertEquals("déjà là\nlien 1\nlien 2", deux.first().text)
        assertEquals(listOf(span), deux.first().spans)
    }

    @Test
    fun `apres un tableau, le partage ouvre un paragraphe, que les suivants rejoignent`() {
        val existants = listOf(Block(type = BlockType.TABLE, table = TableData()))
        val une = Partage.poser(existants, null, "lien 1")
        val deux = Partage.poser(une, null, "lien 2")
        assertEquals(listOf(BlockType.TABLE, BlockType.TEXT), deux.map { it.type })
        assertEquals("lien 1\nlien 2", deux.last().text)
    }

    @Test
    fun `avec apercu, l'image sans legende precede un paragraphe de texte`() {
        val image = ImageRef(id = "img", key = "k", mime = "image/jpeg", width = 10, height = 10)
        val existants = listOf(Block(type = BlockType.TEXT, text = "déjà là"))
        val blocs = Partage.poser(existants, image, "https://exemple.fr")
        assertEquals(listOf(BlockType.TEXT, BlockType.IMAGE, BlockType.TEXT), blocs.map { it.type })
        // Pas de légende sous l'image partagée.
        assertEquals("", blocs[1].text)
        assertEquals("déjà là", blocs.first().text)
    }

    @Test
    fun `une note neuve et vide est remplie, pas completee`() {
        val vide = listOf(Block(type = BlockType.TEXT, text = ""))
        assertEquals(listOf("partagé"), Partage.poser(vide, null, "partagé").map { it.text })
    }

    // ------------------------------------------------------------------ aperçus

    @Test
    fun `les balises OpenGraph sont lues dans n'importe quel ordre`() {
        val html = """
            <html><head>
            <meta content="https://cdn.exemple.fr/une.jpg" property="og:image">
            <meta property='og:title' content='L&#39;article &amp; son titre'>
            <meta property="og:site_name" content="Exemple">
            <title>Titre de secours</title>
            </head></html>
        """.trimIndent()
        val apercu = ApercuLien.analyser(html, "https://exemple.fr/page")
        assertEquals("https://cdn.exemple.fr/une.jpg", apercu.image)
        assertEquals("L'article & son titre", apercu.titre)
        assertEquals("Exemple", apercu.site)
        assertFalse(apercu.video)
    }

    @Test
    fun `une image relative est rendue absolue, et une video reconnue`() {
        val html = """<meta property="og:image" content="/img/a.png"><meta property="og:type" content="video.other">"""
        val apercu = ApercuLien.analyser(html, "https://exemple.fr/dossier/page")
        assertEquals("https://exemple.fr/img/a.png", apercu.image)
        assertTrue(apercu.video)
        assertTrue(apercu.legende.startsWith("▶ Vidéo"))
    }

    @Test
    fun `pour X, seule une vraie image du message est gardee`() {
        val tweet = "https://x.com/quelquun/status/2100206806861545639"
        fun page(image: String) = """<meta property="og:image" content="$image">"""
        // Une photo du message : gardée (page réelle relevée le 16/09/2026).
        assertEquals(
            "https://pbs.twimg.com/media/HSVu9M3W4AACKVo?format=webp&name=large",
            ApercuLien.analyser(page("https://pbs.twimg.com/media/HSVu9M3W4AACKVo?format=webp&amp;name=large"), tweet).image
        )
        // Tweet sans image : X met la photo de profil. Refus de servir : son logo. Aucune des deux.
        assertNull(ApercuLien.analyser(page("https://pbs.twimg.com/profile_images/1661201415899951105/azNjKOSH_400x400.jpg"), tweet).image)
        assertNull(ApercuLien.analyser(page("https://abs.twimg.com/rweb/ssr/default/v2/og/image.png"), tweet).image)
        assertNull(ApercuLien.analyser(page("https://pbs.twimg.com/profile_images/1/a.jpg"), "https://twitter.com/a/status/1").image)
        // Vignette de vidéo : gardée. Et les autres sites ne sont pas concernés.
        assertTrue(ApercuLien.imagePertinente(tweet, "https://pbs.twimg.com/amplify_video_thumb/1/img/a.jpg"))
        assertTrue(ApercuLien.imagePertinente("https://exemple.fr/a", "https://exemple.fr/profile_images/a.jpg"))
    }

    @Test
    fun `le jeton d'un tweet est celui que calcule X`() {
        // Valeurs de référence calculées par Node (V8), le 17/09/2026.
        mapOf(
            "2100206806861545639" to "539zskwyoo6",
            "2099529737248899108" to "537v7wj7lg",
            "20" to "6dq1a2xwd93",
            "1" to "bhi2ay3f28n",
            "1234567890123456789" to "2zqic77uqyk",
            "2099583623846363366" to "5381baeacid"
        ).forEach { (id, jeton) -> assertEquals(id, jeton, ApercuLien.jetonTweet(id)) }
        assertEquals("539.zskwyoo6", ApercuLien.enBase36((2100206806861545639.0 / 1e15) * Math.PI))
    }

    @Test
    fun `l'identifiant d'un tweet est lu sur x et twitter`() {
        assertEquals("2100206806861545639", ApercuLien.idTweet("https://x.com/compte_exemple/status/2100206806861545639"))
        assertEquals("123", ApercuLien.idTweet("https://twitter.com/a/status/123?s=46&t=abc"))
        assertEquals("123", ApercuLien.idTweet("https://mobile.twitter.com/a/status/123/photo/1"))
        assertNull(ApercuLien.idTweet("https://x.com/compte_exemple"))
        assertNull(ApercuLien.idTweet("https://exemple.fr/a/status/123"))
    }

    @Test
    fun `la notice d'un tweet donne sa photo, et ecarte ce qui est trop petit`() {
        // Extrait réel de la notice du tweet partagé (16/09/2026).
        val json = """{"user":{"name":"Evil"},"mediaDetails":[{"type":"photo",
            "media_url_https":"https://pbs.twimg.com/media/HSVu9M3W4AACKVo.jpg",
            "original_info":{"height":1672,"width":941}}]}"""
        val apercu = ApercuLien.analyserTweet(json)!!
        assertEquals("https://pbs.twimg.com/media/HSVu9M3W4AACKVo.jpg", apercu.image)
        assertEquals(941, apercu.largeur)

        val petite = """{"mediaDetails":[{"type":"photo","media_url_https":"https://pbs.twimg.com/media/a.jpg",
            "original_info":{"height":200,"width":640}}]}"""
        assertNull(ApercuLien.analyserTweet(petite)!!.image)
        // Tweet sans média, ou notice vide : pas d'image.
        assertNull(ApercuLien.analyserTweet("""{"user":{"name":"jack"}}""")!!.image)
        assertNull(ApercuLien.analyserTweet("{}")!!.image)
    }

    @Test
    fun `une image annoncee plus petite que 300 x 300 n'est pas retenue`() {
        assertFalse(ApercuLien.assezGrande(299, 800))
        assertFalse(ApercuLien.assezGrande(800, 200))
        assertTrue(ApercuLien.assezGrande(300, 300))
        val html = """<meta property="og:image" content="https://exemple.fr/logo.png">
            <meta property="og:image:width" content="120"><meta property="og:image:height" content="120">"""
        assertNull(ApercuLien.analyser(html, "https://exemple.fr/article").image)
    }

    @Test
    fun `sans balise, le titre HTML sert de secours`() {
        val apercu = ApercuLien.analyser("<title> Simple </title>", "https://exemple.fr")
        assertEquals("Simple", apercu.titre)
        assertNull(apercu.image)
    }

    @Test
    fun `toutes les formes de lien YouTube donnent l'identifiant`() {
        val id = "dQw4w9WgXcQ"
        listOf(
            "https://youtu.be/$id?si=abc",
            "https://www.youtube.com/watch?v=$id&t=42",
            "https://m.youtube.com/watch?feature=share&v=$id",
            "https://youtube.com/shorts/$id",
            "https://www.youtube.com/embed/$id",
            "https://www.youtube.com/live/$id"
        ).forEach { assertEquals(it, id, ApercuLien.idYoutube(it)) }
        assertNull(ApercuLien.idYoutube("https://exemple.fr/watch?v=$id"))
        assertNull(ApercuLien.idYoutube("https://youtu.be/court"))
    }

    @Test
    fun `le reseau local n'est jamais contacte`() {
        listOf("127.0.0.1", "10.0.0.1", "192.168.1.1", "172.16.0.5", "169.254.1.1", "100.64.0.1", "::1", "fd00::1", "0.0.0.0")
            .forEach { assertTrue(it, ApercuLien.estLocale(InetAddress.getByName(it))) }
        listOf("8.8.8.8", "142.250.1.1", "2001:4860:4860::8888")
            .forEach { assertFalse(it, ApercuLien.estLocale(InetAddress.getByName(it))) }
        assertFalse(ApercuLien.destinationAutorisee("localhost"))
        assertFalse(ApercuLien.destinationAutorisee("192.168.1.1"))
    }

    @Test
    fun `les cibles de partage direct designent une note`() {
        assertEquals("abc", RaccourcisPartage.noteDe(RaccourcisPartage.identifiant("abc")))
        assertNull(RaccourcisPartage.noteDe("autre_chose"))
        assertNull(RaccourcisPartage.noteDe(null))
    }

    // ------------------------------------------------------------------ tableaux

    private val tableau = TableData(
        rows = listOf(listOf("Nom", "Âge"), listOf("Alice", "30"), listOf("Bob", "25")),
        headerRow = true,
        cellSpans = mapOf(
            "2:1" to listOf(StyleSpan(0, 2, colorIndex = 3)),
            "1:0" to listOf(StyleSpan(0, 5, sizeStep = 1))
        )
    )

    @Test
    fun `inserer une ligne entre deux decale les suivantes et leur mise en forme`() {
        val t = tableau.insertRow(2)
        assertEquals(listOf("Nom", "Alice", "", "Bob"), t.rows.map { it[0] })
        assertEquals(3, t.spansAt(3, 1).first().colorIndex)
        assertEquals(1, t.spansAt(1, 0).first().sizeStep)
        assertTrue(t.spansAt(2, 1).isEmpty())
    }

    @Test
    fun `inserer une colonne entre deux decale les suivantes et leur mise en forme`() {
        val t = tableau.insertColumn(1)
        assertEquals(listOf("Nom", "", "Âge"), t.rows[0])
        assertEquals(3, t.colCount)
        assertEquals(3, t.spansAt(2, 2).first().colorIndex)
        assertEquals(1, t.spansAt(1, 0).first().sizeStep)
    }

    @Test
    fun `inserer en fin de tableau fonctionne et les bornes sont respectees`() {
        assertEquals(4, tableau.insertRow(3).rowCount)
        assertEquals(listOf("Bob", "25", ""), tableau.insertColumn(99).rows[2])
        assertFalse(tableau.peutInsererAuDessus(0))
        assertTrue(tableau.peutInsererAuDessus(1))
        assertTrue(tableau.copy(headerRow = false).peutInsererAuDessus(0))
    }

    @Test
    fun `un caractere qui n'existe pas dans le titre d'une page ne fait pas echouer le partage`() {
        val html = "<html><head><title>a&#9999999;b&#xFFFFFFF;c&#233;</title></head></html>"
        val apercu = ApercuLien.analyser(html, "https://exemple.fr/")
        assertEquals("a&#9999999;b&#xFFFFFFF;cé", apercu.titre)
    }

    /** Un octet de temps en temps : chaque lecture aboutit, la page ne finit jamais. */
    @Test(timeout = 10_000)
    fun `une page envoyee au compte-gouttes est abandonnee`() {
        val goutte = object : java.io.InputStream() {
            override fun read(): Int = 'a'.code.also { Thread.sleep(20) }
            override fun read(b: ByteArray, off: Int, len: Int): Int { b[off] = read().toByte(); return 1 }
        }
        val echeance = System.currentTimeMillis() + 300
        val lu = runCatching { ApercuLien.lireBorne(goutte, 512 * 1024, arreterApresHead = true, echeance = echeance) }
        assertTrue("$lu", lu.exceptionOrNull() is java.net.SocketTimeoutException)
    }
}
