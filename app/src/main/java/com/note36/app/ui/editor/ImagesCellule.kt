package com.note36.app.ui.editor

import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Close
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.boundsInRoot
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import com.note36.app.data.ImageRef
import kotlin.math.roundToInt

/*
 * Images dans les cellules d'un tableau (1.27, décision D-064 partagée avec 36Note pour Windows).
 *
 * Une cellule affiche ses images **sous son texte**, dans l'ordre. Chacune a le même modèle qu'un
 * bloc image — son fichier chiffré, sa clé, ses deux largeurs — et les mêmes gestes : toucher la
 * choisit (en édition), les coins la redimensionnent, l'appui long ouvre son menu.
 *
 * ## La largeur, dans une cellule
 * - **Automatique** : la taille d'origine, bornée à la largeur de la colonne (et à 75 % de la
 *   hauteur de l'écran, comme un bloc image).
 * - **Choisie** (`largeurTelephone`) : une fraction de la largeur de base de la colonne, jusqu'à la
 *   taille d'origine. Plus large que la colonne, l'image l'élargit — le tableau défile déjà de côté.
 */

/** Marge intérieure d'une cellule, de chaque côté (voir `TableRow`). */
internal val MARGE_CELLULE = 8.dp

/**
 * Une image de cellule, à [largeur] dp (déjà calculée par le tableau, geste en cours compris).
 *
 * [base] : largeur de base de la colonne, sans ses marges, en dp — celle à laquelle se rapporte
 * `largeurTelephone`. [hauteurMax] : hauteur utile de l'écran, en dp.
 */
@OptIn(ExperimentalFoundationApi::class)
@Composable
internal fun ImageCellule(
    reference: ImageRef,
    largeur: Float,
    base: Float,
    hauteurMax: Float,
    editing: Boolean,
    choisie: Boolean,
    accent: Color,
    onToucher: () -> Unit,
    /** Largeur pendant le glissement d'un coin, en dp ; `null` au relâchement ou à l'abandon. */
    onGlisser: (Float?) -> Unit,
    /** Nouvelle largeur choisie, en fraction de [base] (0 = automatique). */
    onTaille: (Float) -> Unit,
    onPivoter: (Int) -> Unit,
    onSupprimer: () -> Unit,
    /** Bornes de l'image dans la racine, signalées tant qu'elle est choisie (en édition). */
    onBornes: (androidx.compose.ui.geometry.Rect) -> Unit = {}
) {
    val chargement = rememberImageDechiffree(reference)
    val densite = LocalDensity.current.density
    var menu by remember { mutableStateOf(false) }
    var enCours by remember { mutableStateOf<Float?>(null) }
    val largeurActuelle by rememberUpdatedState(largeur)
    val origine = reference.largeurOrigine(densite).takeIf { it.isFinite() } ?: base
    val auto = minOf(base, hauteurMax * reference.rapport, reference.largeurOrigine(densite)).coerceAtLeast(1f)
    val maximum = maxOf(origine, auto)
    val minimum = minOf(ImageRef.FRACTION_MIN * base, auto)

    Box(
        modifier = Modifier
            .padding(top = 4.dp)
            .width(largeur.dp)
            .aspectRatio(reference.rapport)
            .then(
                if (editing && choisie) Modifier.onGloballyPositioned { onBornes(it.boundsInRoot()) }
                else Modifier
            )
    ) {
        Box(
            modifier = Modifier
                .matchParentSize()
                .clip(RoundedCornerShape(6.dp))
                .background(MaterialTheme.colorScheme.surfaceVariant)
                .then(if (choisie) Modifier.border(2.dp, accent, RoundedCornerShape(6.dp)) else Modifier)
                .combinedClickable(onClick = onToucher, onLongClick = { if (editing) menu = true })
                .semantics { contentDescription = "Image de la cellule" },
            contentAlignment = Alignment.Center
        ) {
            val image = chargement.image
            when {
                image != null -> Image(
                    bitmap = image,
                    contentDescription = null,
                    contentScale = ContentScale.Fit,
                    modifier = Modifier.fillMaxWidth()
                )

                chargement.echec -> Text(
                    "Image introuvable",
                    style = MaterialTheme.typography.labelSmall,
                    color = MaterialTheme.colorScheme.error,
                    modifier = Modifier.padding(4.dp)
                )

                else -> Text("…", style = MaterialTheme.typography.labelSmall)
            }
        }

        if (editing && choisie) {
            // Les quatre coins, comme un bloc image : un coin de droite tiré vers la droite
            // agrandit, un coin de gauche tiré vers la gauche aussi.
            listOf(
                Alignment.TopStart to true, Alignment.TopEnd to false,
                Alignment.BottomStart to true, Alignment.BottomEnd to false
            ).forEach { (coin, aGauche) ->
                Box(
                    contentAlignment = Alignment.Center,
                    modifier = Modifier
                        .align(coin)
                        .size(32.dp)
                        .pointerInput(reference.id, base, aGauche) {
                            detectDragGestures(
                                onDragStart = { enCours = largeurActuelle },
                                onDragEnd = {
                                    val fin = enCours
                                    enCours = null
                                    onGlisser(null)
                                    if (fin != null && base > 0f) onTaille(fin / base)
                                },
                                onDragCancel = {
                                    enCours = null
                                    onGlisser(null)
                                }
                            ) { _, deplacement ->
                                val depart = enCours ?: largeurActuelle
                                val sens = if (aGauche) -1f else 1f
                                val nouvelle = (depart + sens * deplacement.x / densite).coerceIn(minimum, maximum)
                                enCours = nouvelle
                                onGlisser(nouvelle)
                            }
                        }
                        .semantics { contentDescription = "Redimensionner l'image de la cellule" }
                ) {
                    Box(
                        Modifier
                            .size(12.dp)
                            .background(Color.White)
                            .border(1.dp, Color(0xFF3A3F47))
                    )
                }
            }
            IconButton(
                onClick = onSupprimer,
                modifier = Modifier
                    .align(Alignment.TopCenter)
                    .size(28.dp)
                    .padding(2.dp)
                    .background(Color.Black.copy(alpha = 0.55f), CircleShape)
            ) {
                Icon(Icons.Default.Close, contentDescription = "Supprimer l'image de la cellule", tint = Color.White, modifier = Modifier.size(14.dp))
            }
            if (enCours != null) {
                Text(
                    "${(largeur / origine * 100).roundToInt()} %",
                    style = MaterialTheme.typography.labelSmall,
                    color = Color.White,
                    modifier = Modifier
                        .align(Alignment.BottomCenter)
                        .padding(bottom = 4.dp)
                        .background(Color.Black.copy(alpha = 0.6f), RoundedCornerShape(4.dp))
                        .padding(horizontal = 6.dp, vertical = 1.dp)
                )
            }
        }

        DropdownMenu(expanded = menu, onDismissRequest = { menu = false }) {
            DropdownMenuItem(text = { Text("Pivoter à droite ↻") }, onClick = { menu = false; onPivoter(1) })
            DropdownMenuItem(text = { Text("Pivoter à gauche ↺") }, onClick = { menu = false; onPivoter(-1) })
            if (reference.largeurTelephone > 0f) {
                DropdownMenuItem(
                    text = { Text("Taille automatique (adaptée à la cellule)") },
                    onClick = { menu = false; onTaille(0f) }
                )
            }
            if (origine > auto + 0.5f && base > 0f) {
                DropdownMenuItem(
                    text = { Text("Taille d'origine (100 %)") },
                    onClick = { menu = false; onTaille(origine / base) }
                )
            }
            HorizontalDivider()
            DropdownMenuItem(text = { Text("Supprimer l'image") }, onClick = { menu = false; onSupprimer() })
        }
    }
}
