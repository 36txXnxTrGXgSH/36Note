package com.note36.app.data

import org.junit.Assert.assertEquals
import org.junit.Test

/**
 * Taille d'affichage des images sur le téléphone : automatique = l'image entière adaptée à
 * l'écran sans dépasser sa taille d'origine (1.22, 1.23) ; agrandissable jusqu'à l'origine.
 */
class TailleImageTest {

    // Écran de téléphone courant : 511 dp de large, densité 2,39 ; 0,75 × 1135 dp de haut pour l'image.
    private val largeur = 511f
    private val hauteurMax = 851f
    private val densite = 2.39f

    private fun surTelephone(image: ImageRef) = image.largeurSurTelephone(largeur, hauteurMax, densite)

    @Test
    fun `automatique, une grande image en largeur occupe toute la largeur`() {
        assertEquals(511f, surTelephone(ImageRef(id = "a", key = "", width = 1920, height = 1080)))
    }

    @Test
    fun `automatique, une image tres haute est plafonnee pour rester visible en entier`() {
        // Capture 1 × 3 : la largeur suit la hauteur disponible (851 / 3).
        assertEquals(851f / 3f, surTelephone(ImageRef(id = "b", key = "", width = 1000, height = 3000)), 0.01f)
    }

    @Test
    fun `automatique, une petite image n'est pas etiree au-dela de sa taille d'origine`() {
        assertEquals(300f / densite, surTelephone(ImageRef(id = "c", key = "", width = 300, height = 200)), 0.01f)
    }

    @Test
    fun `on peut agrandir jusqu'a la taille d'origine, meme plus large que l'ecran, pas au-dela`() {
        val photo = ImageRef(id = "a", key = "", width = 1920, height = 1080)
        val origine = 1920f / densite
        assertEquals(origine, surTelephone(photo.copy(largeurTelephone = origine / largeur)), 0.01f)
        assertEquals(origine, surTelephone(photo.copy(largeurTelephone = 9f)), 0.01f)
    }

    @Test
    fun `la taille choisie sur le telephone ne depend pas de celle du navigateur`() {
        val reduite = ImageRef(id = "a", key = "", width = 1920, height = 1080, largeurTelephone = 0.5f, largeurPc = 300)
        assertEquals(255.5f, surTelephone(reduite))
        // Réduite dans le navigateur seulement : toujours adaptée à l'écran sur le téléphone.
        assertEquals(511f, surTelephone(ImageRef(id = "a", key = "", width = 1920, height = 1080, largeurPc = 200)))
    }

    @Test
    fun `l'ancienne fraction commune n'est plus appliquee`() {
        assertEquals(511f, surTelephone(ImageRef(id = "a", key = "", width = 1920, height = 1080, scale = 0.5f)))
    }
}
