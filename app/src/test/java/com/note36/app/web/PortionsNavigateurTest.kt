package com.note36.app.web

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Test
import java.io.File
import java.util.concurrent.TimeUnit

/**
 * Champs inconnus des portions dans le navigateur (D-040) : `memeStyle`, `portionVide`,
 * `remapPortions` de `app.js`, la relecture des morceaux et des blocs de `word.js`.
 *
 * Les fonctions sont extraites des fichiers livrés et exécutées par Node
 * (`src/test/resources/portions-navigateur.js`) : pas de navigateur ni de Playwright, seulement
 * Node. Comme [PontWebNavigateurTest], le test s'abstient — en le disant — quand Node manque.
 * `NODE_BIN` peut aussi désigner une application Electron : elle est lancée en mode Node
 * (`ELECTRON_RUN_AS_NODE`).
 */
class PortionsNavigateurTest {

    @Test
    fun `app js et word js gardent les champs inconnus des portions et des blocs`() {
        val script = File("src/test/resources/portions-navigateur.js")
        assumeTrue("Script absent : ${script.path}", script.isFile)
        val node = trouverNode()
        assumeTrue("Node absent (NODE_BIN non défini et introuvable sur le PATH)", node != null)
        val processus = ProcessBuilder(
            node!!.absolutePath,
            script.absolutePath,
            File("src/main/assets/web/app.js").absolutePath,
            File("src/main/assets/web/word.js").absolutePath
        )
            .redirectErrorStream(true)
            .also { it.environment()["ELECTRON_RUN_AS_NODE"] = "1" }
            .start()
        val sortie = processus.inputStream.bufferedReader().readText()
        assertTrue("Node n'a pas fini à temps", processus.waitFor(60, TimeUnit.SECONDS))
        println(sortie)
        assertEquals(sortie, 0, processus.exitValue())
        assertTrue(sortie, sortie.trim().startsWith("OK "))
    }

    private fun trouverNode(): File? {
        System.getenv("NODE_BIN")?.let { declare ->
            val fichier = File(declare)
            if (fichier.isFile) return fichier
        }
        val windows = System.getProperty("os.name").orEmpty().startsWith("Windows", true)
        val noms = if (windows) listOf("node.exe", "node.cmd") else listOf("node")
        for (dossier in (System.getenv("PATH") ?: "").split(File.pathSeparatorChar)) {
            if (dossier.isBlank()) continue
            for (nom in noms) {
                val candidat = File(dossier, nom)
                if (candidat.isFile) return candidat
            }
        }
        return listOf("/usr/bin/node", "/usr/local/bin/node").map(::File).firstOrNull { it.isFile }
    }
}
