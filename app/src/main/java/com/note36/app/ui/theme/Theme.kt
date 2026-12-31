package com.note36.app.ui.theme

import android.app.Activity
import android.os.Build
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.dynamicDarkColorScheme
import androidx.compose.material3.dynamicLightColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.SideEffect
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalView
import androidx.core.view.WindowCompat
import com.note36.app.data.ThemeMode

private val Indigo = Color(0xFF5C6BC0)
private val IndigoLight = Color(0xFFB9C0FF)

private val LightColors = lightColorScheme(
    primary = Indigo,
    onPrimary = Color.White,
    primaryContainer = Color(0xFFE0E3FF),
    onPrimaryContainer = Color(0xFF141A4B),
    secondary = Color(0xFF5B5D72),
    tertiary = Color(0xFF77536D),
    background = Color(0xFFFBF8FF),
    onBackground = Color(0xFF1B1B21),
    surface = Color(0xFFFBF8FF),
    onSurface = Color(0xFF1B1B21),
    surfaceVariant = Color(0xFFE3E1EC),
    onSurfaceVariant = Color(0xFF46464F),
    outline = Color(0xFF777680),
    error = Color(0xFFBA1A1A)
)

private val DarkColors = darkColorScheme(
    primary = IndigoLight,
    onPrimary = Color(0xFF23285B),
    primaryContainer = Color(0xFF3A3F73),
    onPrimaryContainer = Color(0xFFE0E3FF),
    secondary = Color(0xFFC4C5DD),
    tertiary = Color(0xFFE6BAD7),
    background = Color(0xFF121318),
    onBackground = Color(0xFFE4E1E9),
    surface = Color(0xFF121318),
    onSurface = Color(0xFFE4E1E9),
    surfaceVariant = Color(0xFF46464F),
    onSurfaceVariant = Color(0xFFC7C5D0),
    outline = Color(0xFF918F9A),
    error = Color(0xFFFFB4AB)
)

/** Palette des couleurs applicables aux dossiers et aux notes. */
object Palette {
    val accents: List<Color> = listOf(
        Color(0xFF8E93A3), // 0 — par défaut (neutre)
        Color(0xFFE57373), // rouge
        Color(0xFFF06292), // rose
        Color(0xFFBA68C8), // violet
        Color(0xFF7986CB), // indigo
        Color(0xFF64B5F6), // bleu
        Color(0xFF4DD0E1), // cyan
        Color(0xFF4DB6AC), // turquoise
        Color(0xFF81C784), // vert
        Color(0xFFDCE775), // citron
        Color(0xFFFFD54F), // jaune
        Color(0xFFFFB74D), // orange
        Color(0xFFA1887F), // brun
        Color(0xFF90A4AE), // ardoise

        // Néons et teintes électriques (ajoutés en fin de liste : les couleurs
        // déjà choisies dans les notes existantes gardent leur index)
        Color(0xFFFF1744), // rouge néon
        Color(0xFFFF00A8), // magenta électrique
        Color(0xFFD500F9), // violet néon
        Color(0xFF7C4DFF), // indigo électrique
        Color(0xFF2979FF), // bleu électrique
        Color(0xFF00E5FF), // cyan néon
        Color(0xFF1DE9B6), // turquoise néon
        Color(0xFF00E676), // vert acidulé
        Color(0xFF76FF03), // vert lime
        Color(0xFFC6FF00), // citron électrique
        Color(0xFFFFEA00), // jaune néon
        Color(0xFFFF9100), // orange vif
        Color(0xFFFF6D00), // orange incandescent
        Color(0xFFFF4081), // rose flashy

        /*
         * Blanc — ajouté en 1.2, en fin de liste comme les précédents : les couleurs déjà
         * choisies dans les notes existantes gardent leur index, et un fichier `.36note` exporté
         * avant cette version reste lisible.
         *
         * ⚠️ Un texte blanc est invisible sur le fond du thème clair. Il est fait pour le thème
         * sombre ; la pastille de la palette porte une bordure, elle reste donc repérable dans le
         * sélecteur même quand la couleur ne se voit pas dans le texte.
         */
        Color(0xFFFFFFFF)  // blanc
    )

    /** Nom de chaque teinte, le même que dans 36Note pour Windows : ce que lit TalkBack. */
    val noms: List<String> = listOf(
        "Gris", "Rouge", "Rose", "Violet", "Indigo", "Bleu", "Cyan", "Turquoise", "Vert", "Citron",
        "Jaune", "Orange", "Brun", "Ardoise", "Rouge néon", "Magenta électrique", "Violet néon",
        "Indigo électrique", "Bleu électrique", "Cyan néon", "Turquoise néon", "Vert acidulé",
        "Vert lime", "Citron électrique", "Jaune néon", "Orange vif", "Orange incandescent",
        "Rose flashy", "Blanc"
    )

    fun accent(index: Int): Color = accents.getOrElse(index) { accents[0] }

    /** Fond de carte lisible en clair comme en sombre. */
    fun container(index: Int, dark: Boolean): Color {
        val base = accent(index)
        return if (dark) base.copy(alpha = 0.22f) else base.copy(alpha = 0.20f)
    }
}

private val Note36Typography = Typography()

/**
 * Couleurs claires ou sombres de 36Note, sans toucher aux barres du système : pour une zone de
 * l'écran qui force son propre mode, comme la page de la vue Word en « mode nuit ».
 */
@Composable
fun Note36Zone(sombre: Boolean, content: @Composable () -> Unit) {
    MaterialTheme(colorScheme = if (sombre) DarkColors else LightColors, typography = Note36Typography, content = content)
}

@Composable
fun Note36Theme(
    themeMode: ThemeMode,
    dynamicColor: Boolean = false,
    content: @Composable () -> Unit
) {
    val darkTheme = when (themeMode) {
        ThemeMode.SYSTEM -> isSystemInDarkTheme()
        ThemeMode.LIGHT -> false
        ThemeMode.DARK -> true
    }

    val context = LocalContext.current
    val colorScheme = when {
        dynamicColor && Build.VERSION.SDK_INT >= Build.VERSION_CODES.S ->
            if (darkTheme) dynamicDarkColorScheme(context) else dynamicLightColorScheme(context)

        darkTheme -> DarkColors
        else -> LightColors
    }

    val view = LocalView.current
    if (!view.isInEditMode) {
        SideEffect {
            val window = (view.context as? Activity)?.window ?: return@SideEffect
            WindowCompat.getInsetsController(window, view).isAppearanceLightStatusBars = !darkTheme
            WindowCompat.getInsetsController(window, view).isAppearanceLightNavigationBars = !darkTheme
        }
    }

    MaterialTheme(
        colorScheme = colorScheme,
        typography = Note36Typography,
        content = content
    )
}

/** Indique si le thème courant est sombre (utile pour choisir les nuances de couleur). */
@Composable
fun isDarkTheme(): Boolean = MaterialTheme.colorScheme.background.luminance() < 0.5f
