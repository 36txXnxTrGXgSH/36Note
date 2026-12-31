package com.note36.app.data

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Test

/** Un titre tapé, collé ou importé tient dans les bornes de la synchronisation. */
class TitresTest {

    @Test
    fun `un titre reste sur une ligne et dans la borne`() {
        assertEquals("Courses du\tsamedi", titreBorne("Courses\ndu\tsamedi"))
        assertEquals(TITRE_MAX, titreBorne("a".repeat(300)).length)
        assertEquals("a".repeat(TITRE_MAX), titreBorne("a".repeat(TITRE_MAX)))
        assertEquals("", titreBorne(""))
    }

    @Test
    fun `un emoji n'est jamais coupe en deux`() {
        val coupe = titreBorne("a".repeat(TITRE_MAX - 1) + "😀 et la suite")
        assertEquals("a".repeat(TITRE_MAX - 1), coupe)
        assertFalse(coupe.last().isSurrogate())
        assertEquals("😀", "😀😀".debut(3))
        assertEquals("😀😀", "😀😀".debut(4))
        assertEquals("", "😀".debut(1))
    }
}
