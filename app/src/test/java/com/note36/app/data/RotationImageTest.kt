package com.note36.app.data

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Color
import androidx.test.core.app.ApplicationProvider
import com.note36.app.Note36App
import java.io.ByteArrayOutputStream
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** Rotation d'une image d'une note (1.17) : décodage réel, d'où le mode graphique natif. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [33])
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class RotationImageTest {

    private val app = ApplicationProvider.getApplicationContext<Note36App>()

    private fun imagePaysage(): ImageRef {
        val bitmap = Bitmap.createBitmap(40, 20, Bitmap.Config.ARGB_8888).apply { eraseColor(Color.RED) }
        val sortie = ByteArrayOutputStream()
        bitmap.compress(Bitmap.CompressFormat.JPEG, 90, sortie)
        return ImageStore.enregistrerOctets(app, sortie.toByteArray())!!
    }

    @Test
    fun `pivoter d'un quart de tour echange largeur et hauteur, sous le meme identifiant`() {
        val depart = imagePaysage()
        assertEquals(40 to 20, depart.width to depart.height)

        val tournee = ImageStore.pivoter(app, depart, 1)!!
        assertEquals(depart.id, tournee.id)
        assertEquals(depart.key, tournee.key)
        assertEquals(20 to 40, tournee.width to tournee.height)
        assertEquals(1, tournee.version)

        // Le fichier réécrit se relit avec la même clé, et l'image est bien en portrait.
        val octets = ImageStore.lire(app, tournee)
        assertNotNull(octets)
        val relue = BitmapFactory.decodeByteArray(octets, 0, octets!!.size)
        assertEquals(20 to 40, relue.width to relue.height)
    }

    @Test
    fun `deux rotations inverses ramenent l'orientation d'origine`() {
        val depart = imagePaysage()
        val retour = ImageStore.pivoter(app, ImageStore.pivoter(app, depart, 1)!!, -1)!!
        assertEquals(40 to 20, retour.width to retour.height)
        assertEquals(2, retour.version)
    }
}
