package com.note36.app.data

import com.note36.app.ui.theme.Palette
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * La barre de mise en forme : quelle portion de texte chaque action vise.
 *
 * ## Le défaut corrigé en 1.2
 * « Effacer le style » sans rien sélectionner effaçait la mise en forme du **bloc entier**. Poser
 * le curseur dans un mot coloré pour le décolorer emportait toutes les couleurs du paragraphe —
 * un travail à refaire, sans avertissement et sans annulation évidente.
 *
 * La décision vit désormais dans [TextStyles.cible], une fonction pure : c'est précisément ce qui
 * la rend vérifiable ici. Enfermée dans le composable de l'éditeur, elle ne l'était pas.
 */
class MiseEnFormeTest {

    private val texte = "bonjour le monde"

    /** « bonjour » en couleur 3, le reste neutre. */
    private val spans = listOf(StyleSpan(start = 0, end = 7, colorIndex = 3))

    // ---------------------------------------------------------------- sélection explicite

    @Test
    fun `une selection est visee telle quelle, en appliquant comme en effacant`() {
        assertEquals(4..9, TextStyles.cible(texte.length, 4, 9, spans, effacer = false))
        assertEquals(4..9, TextStyles.cible(texte.length, 4, 9, spans, effacer = true))
    }

    @Test
    fun `une selection qui deborde du texte est ramenee dans ses bornes`() {
        assertEquals(2..texte.length, TextStyles.cible(texte.length, 2, 500, spans, effacer = false))
    }

    // ---------------------------------------------------------------- sans sélection

    @Test
    fun `sans selection, appliquer une couleur vise tout le bloc`() {
        // Commodité assumée : « colorer ce paragraphe » est le geste courant.
        assertEquals(0..texte.length, TextStyles.cible(texte.length, 5, 5, spans, effacer = false))
    }

    @Test
    fun `sans selection, effacer ne vise que la portion sous le curseur`() {
        val cible = TextStyles.cible(texte.length, 3, 3, spans, effacer = true)
        assertEquals(
            "Le curseur est dans « bonjour » : seul « bonjour » doit être visé, pas le paragraphe",
            0..7,
            cible
        )
    }

    @Test
    fun `le curseur pose juste apres un mot colore compte encore comme dedans`() {
        // C'est ce que la barre d'outils affiche déjà : elle doit dire la vérité sur ce que le
        // bouton va faire.
        assertEquals(0..7, TextStyles.cible(texte.length, 7, 7, spans, effacer = true))
    }

    @Test
    fun `sans selection et hors de toute portion, il n'y a rien a effacer`() {
        assertNull(
            "Rien sous le curseur : le bouton doit être grisé plutôt que d'effacer le paragraphe",
            TextStyles.cible(texte.length, 12, 12, spans, effacer = true)
        )
    }

    @Test
    fun `un bloc vide n'offre rien a mettre en forme`() {
        assertNull(TextStyles.cible(0, 0, 0, emptyList(), effacer = false))
        assertNull(TextStyles.cible(0, 0, 0, emptyList(), effacer = true))
    }

    // ---------------------------------------------------------------- effet réel

    @Test
    fun `effacer un mot colore laisse intactes les autres couleurs du paragraphe`() {
        // « bonjour » en 3, « monde » en 5.
        val deux = listOf(
            StyleSpan(start = 0, end = 7, colorIndex = 3),
            StyleSpan(start = 11, end = 16, colorIndex = 5)
        )
        val cible = TextStyles.cible(texte.length, 2, 2, deux, effacer = true)!!
        val apres = TextStyles.clear(deux, cible.first, cible.last)

        assertEquals("Une seule portion doit subsister", 1, apres.size)
        assertEquals(5, apres.first().colorIndex)
        assertEquals(11, apres.first().start)
        assertEquals(16, apres.first().end)
    }

    @Test
    fun `effacer ne touche jamais au texte lui-meme`() {
        val bloc = Block(id = "b", type = BlockType.TEXT, text = texte, spans = spans)
        val cible = TextStyles.cible(bloc.text.length, 3, 3, bloc.spans, effacer = true)!!
        val apres = bloc.copy(spans = TextStyles.clear(bloc.spans, cible.first, cible.last))

        assertEquals("Le texte doit être rigoureusement inchangé", texte, apres.text)
        assertTrue(apres.spans.isEmpty())
    }

    // ---------------------------------------------------------------- palette

    @Test
    fun `le blanc est disponible et ajoute en fin de palette`() {
        val blanc = androidx.compose.ui.graphics.Color(0xFFFFFFFF)
        assertEquals(
            "Le blanc doit être la dernière couleur : ajouté ailleurs, il décalerait les index " +
                "déjà enregistrés dans les notes et dans les fichiers .36note exportés",
            blanc,
            Palette.accents.last()
        )
        assertEquals(blanc, Palette.accent(Palette.accents.lastIndex))
    }

    @Test
    fun `les couleurs historiques gardent leur index`() {
        // Un fichier .36note exporté avant l'ajout du blanc doit se relire à l'identique.
        assertEquals(androidx.compose.ui.graphics.Color(0xFF8E93A3), Palette.accent(0))
        assertEquals(androidx.compose.ui.graphics.Color(0xFFE57373), Palette.accent(1))
        assertEquals(androidx.compose.ui.graphics.Color(0xFF90A4AE), Palette.accent(13))
        assertEquals(androidx.compose.ui.graphics.Color(0xFFFF4081), Palette.accent(27))
    }

    @Test
    fun `un index inconnu retombe sur la couleur neutre plutot que de planter`() {
        assertEquals(Palette.accents[0], Palette.accent(9_999))
        assertEquals(Palette.accents[0], Palette.accent(-1))
    }
}
