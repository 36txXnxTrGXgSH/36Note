package com.note36.app.widget

import android.widget.FrameLayout
import androidx.test.core.app.ApplicationProvider
import com.note36.app.Note36App
import com.note36.app.R
import com.note36.app.data.Block
import com.note36.app.data.Item
import com.note36.app.data.ItemType
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/**
 * Le widget s'inflate-t-il réellement ?
 *
 * ## Le test qui manquait
 * La 1.3 est sortie avec un widget que le lanceur refusait d'afficher : rectangle noir,
 * « Impossible de charger le widget », rien d'autre. La cause tenait à un `<View>` nu dans la
 * mise en page. `RemoteViews` n'inflate que les classes annotées `@RemoteView` — LinearLayout,
 * TextView, ImageView, ListView, quelques autres — et `android.view.View` n'en fait pas partie.
 * Une seule vue interdite fait échouer l'inflation **entière**.
 *
 * Vingt-sept tests passaient au vert : aucun n'inflatait la mise en page. Ils vérifiaient ce que
 * le widget **contient**, jamais qu'il peut être **affiché**. C'est exactement le travers déjà
 * rencontré sur le pont web — un test qui interroge l'intention du code plutôt que le résultat.
 *
 * `RemoteViews.apply` fait ici le vrai travail : il applique le même filtre d'inflation que le
 * lanceur. Remettre un `<View>` dans `widget_note.xml` fait échouer ce test.
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [33])
class WidgetInflationTest {

    private lateinit var app: Note36App
    private val widgetId = 7

    @Before
    fun setUp() {
        app = ApplicationProvider.getApplicationContext()
    }

    /** Inflate pour de vrai, comme le ferait le lanceur. Lève si une vue est interdite. */
    private fun inflater(): android.view.View {
        val vues = NoteWidgetProvider.construire(app, widgetId)
        return vues.apply(app, FrameLayout(app))
    }

    @Test
    fun `la mise en page du widget est inflatable par un lanceur`() {
        val note = Item(
            type = ItemType.NOTE,
            title = "Courses",
            blocks = listOf(Block(id = "b", text = "pain"))
        )
        app.repository.upsert(note)
        WidgetPrefs.setNoteId(app, widgetId, note.id)

        val racine = inflater()
        assertNotNull("La mise en page doit s'inflater sans lever", racine)
        // Les vues auxquelles le provider s'adresse doivent exister après inflation : un
        // identifiant renommé ou disparu rendrait les `setTextViewText` silencieusement inertes.
        assertNotNull(racine.findViewById(R.id.widget_titre))
        assertNotNull(racine.findViewById(R.id.widget_couleur))
        assertNotNull(racine.findViewById(R.id.widget_liste))
        assertNotNull(racine.findViewById(R.id.widget_vide))
        assertNotNull(racine.findViewById(R.id.widget_ajouter))
        assertNotNull(racine.findViewById(R.id.widget_ouvrir))
    }

    @Test
    fun `elle s'inflate aussi quand aucune note n'est configuree`() {
        // Le cas d'un widget dont la note a été supprimée : il doit rester affichable pour
        // pouvoir dire pourquoi il est vide.
        WidgetPrefs.oublier(app, intArrayOf(widgetId))
        assertNotNull(inflater())
    }

    @Test
    fun `une ligne de la liste s'inflate aussi`() {
        val note = Item(
            type = ItemType.NOTE,
            title = "Liste",
            blocks = listOf(Block(id = "b", text = "une ligne"))
        )
        app.repository.upsert(note)
        WidgetPrefs.setNoteId(app, widgetId, note.id)

        val fabrique = NoteWidgetFactory(app, widgetId).also { it.onDataSetChanged() }
        val ligne = fabrique.getViewAt(0)
        assertNotNull(ligne.apply(app, FrameLayout(app)))
    }

    @Test
    fun `le widget n'est plafonne ni en largeur ni en hauteur`() {
        // `maxResizeWidth` avait été calculé avec la formule des tailles MINIMALES de case
        // (70 × n − 30). Sur un téléphone aux colonnes plus larges, ce plafond empêchait le
        // widget d'atteindre le bord de l'écran, quoi qu'on fasse en l'étirant.
        //
        // La déclaration est lue dans la ressource elle-même : `AppWidgetManager` de Robolectric
        // n'énumère pas les widgets du manifeste, et un test qui interroge un objet vide
        // n'aurait rien prouvé.
        val declares = attributsDuWidget()

        assertFalse(
            "Un plafond de largeur empêche d'occuper toute la largeur du bureau",
            declares.containsKey("maxResizeWidth")
        )
        assertFalse(declares.containsKey("maxResizeHeight"))

        // Le plancher, lui, doit rester : 3 cases = 70 × 3 − 30 = 180dp.
        assertTrue("Le minimum de 3×3 doit être déclaré", declares.containsKey("minWidth"))
        assertTrue(declares.containsKey("minResizeWidth"))
        assertEquals("horizontal|vertical attendu", true, declares.containsKey("resizeMode"))
    }

    /** Attributs réellement déclarés dans `res/xml/note_widget_info.xml`. */
    private fun attributsDuWidget(): Map<String, String> {
        val parseur = app.resources.getXml(R.xml.note_widget_info)
        var evenement = parseur.next()
        while (evenement != org.xmlpull.v1.XmlPullParser.END_DOCUMENT) {
            if (evenement == org.xmlpull.v1.XmlPullParser.START_TAG &&
                parseur.name == "appwidget-provider"
            ) {
                return (0 until parseur.attributeCount).associate { index ->
                    parseur.getAttributeName(index) to parseur.getAttributeValue(index)
                }
            }
            evenement = parseur.next()
        }
        throw AssertionError("Déclaration appwidget-provider introuvable")
    }
}
