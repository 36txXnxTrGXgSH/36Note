package com.note36.app.ui.editor

import android.app.Application
import android.content.ComponentName
import android.content.Intent
import android.content.IntentFilter
import androidx.activity.ComponentActivity
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.test.hasSetTextAction
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTextInput
import androidx.test.core.app.ApplicationProvider
import com.note36.app.data.Block
import com.note36.app.data.BlockType
import com.note36.app.data.StyleSpan
import com.note36.app.data.TableData
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.ExternalResource
import org.junit.rules.RuleChain
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/**
 * Champs inconnus des portions (D-040) par le vrai chemin de l'éditeur : une frappe dans la vue
 * Word (`VueWord` → `TextStyles.remap` → `normalize`) et dans une cellule de tableau
 * (`TableData.setCell` → `remap`). Avant D-040, une portion qui ne portait qu'un champ inconnu
 * était jetée, et deux portions de même style connu fusionnaient en perdant le champ de la seconde.
 */
@RunWith(RobolectricTestRunner::class)
// Même réglage que PageWordRenduTest et TableauPlusTest : avec le réglage par défaut, le bac à sable
// partagé avec les tests du pont restait occupé (AppNotIdleException dans la suite complète).
@Config(sdk = [33], qualifiers = "w411dp-h891dp-xxhdpi")
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class ChampsInconnusEditeurTest {

    private val compose = createAndroidComposeRule<ComponentActivity>()

    private val activiteDeTest = object : ExternalResource() {
        override fun before() {
            val app = ApplicationProvider.getApplicationContext<Application>()
            val composant = ComponentName(app, ComponentActivity::class.java)
            val paquets = shadowOf(app.packageManager)
            paquets.addActivityIfNotPresent(composant)
            paquets.addIntentFilterForActivity(
                composant,
                IntentFilter(Intent.ACTION_MAIN).apply { addCategory(Intent.CATEGORY_LAUNCHER) }
            )
        }
    }

    @get:Rule
    val regles: RuleChain = RuleChain.outerRule(activiteDeTest).around(compose)

    private fun police(nom: String) = JsonObject(mapOf("police" to JsonPrimitive(nom)))

    /** Trois portions : un champ inconnu seul, puis deux gras qui ne diffèrent que par lui. */
    private val portions = listOf(
        StyleSpan(0, 3, inconnus = police("Mono")),
        StyleSpan(3, 6, bold = true, inconnus = police("Serif")),
        StyleSpan(6, 9, bold = true),
    )

    @Test
    fun `une frappe dans la vue Word garde les champs inconnus des portions`() {
        var bloc by mutableStateOf(Block(id = "p", type = BlockType.TEXT, text = "abcdefghi", spans = portions))
        compose.setContent {
            MaterialTheme {
                Surface {
                    BlocPage(
                        bloc, 1, editing = true, mono = false, couleurs = couleursPage(Color(0xFF26A69A)),
                        onChange = { bloc = it }, onDelete = {}, onMove = {}, onRequestEdit = {},
                        onSelectionChange = { _, _, _ -> }
                    )
                }
            }
        }
        compose.waitForIdle()
        val champ = compose.onNode(hasSetTextAction())
        champ.performClick()
        champ.performTextInput("z")
        compose.waitForIdle()

        assertTrue(bloc.text, bloc.text.length == 10 && 'z' in bloc.text)
        // Où que le curseur soit tombé, aucune portion n'est jetée ni fusionnée : seules leurs
        // bornes bougent, et chacune garde son champ inconnu.
        assertEquals(bloc.spans.toString(), portions.map { it.inconnus }, bloc.spans.map { it.inconnus })
        assertEquals(portions.map { it.bold }, bloc.spans.map { it.bold })
        // 10 caractères couverts, ou 9 si le « z » est tombé tout au début (texte tapé avant une
        // portion : neutre).
        assertTrue(bloc.spans.toString(), bloc.spans.sumOf { it.end - it.start } in 9..10)
    }

    @Test
    fun `une frappe dans une cellule garde les champs inconnus des portions`() {
        var table by mutableStateOf(
            TableData(rows = listOf(listOf("abcdefghi", "x")), headerRow = false, cellSpans = mapOf("0:0" to portions))
        )
        compose.setContent {
            MaterialTheme {
                Surface {
                    TableBlockEditor(table = table, editing = true, accent = Color(0xFF26A69A), onChange = { table = it })
                }
            }
        }
        compose.waitForIdle()
        val cellule = compose.onNode(hasSetTextAction() and hasText("abcdefghi"))
        cellule.performClick()
        cellule.performTextInput("z")
        compose.waitForIdle()

        assertEquals("abcdefghiz", table.rows[0][0])
        // Curseur en fin de cellule : le « z » prolonge la dernière portion.
        assertEquals(
            listOf(
                StyleSpan(0, 3, inconnus = police("Mono")),
                StyleSpan(3, 6, bold = true, inconnus = police("Serif")),
                StyleSpan(6, 10, bold = true),
            ),
            table.spansAt(0, 0),
        )
    }
}
