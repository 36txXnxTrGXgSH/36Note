package com.note36.app.ui.browser

import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.detectDragGesturesAfterLongPress
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Description
import androidx.compose.material.icons.filled.DragHandle
import androidx.compose.material.icons.filled.Folder
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.note36.app.data.Item
import com.note36.app.ui.theme.Palette as ColorPalette
import kotlin.math.roundToInt

private val ROW_HEIGHT = 64.dp

/** Espace entre deux lignes : le calcul du glissement doit utiliser le pas complet. */
private val ROW_GAP = 8.dp
private val ROW_PITCH = ROW_HEIGHT + ROW_GAP

/**
 * Liste réorganisable au doigt : on maintient une ligne appuyée puis on la fait glisser.
 *
 * Les dossiers et les notes forment deux groupes distincts ; une ligne ne peut être déplacée
 * qu'à l'intérieur de son groupe, ce qui garde les dossiers avant les notes.
 */
@Composable
fun ReorderList(
    items: List<Item>,
    dark: Boolean,
    modifier: Modifier = Modifier,
    onOrderChanged: (List<String>) -> Unit
) {
    val density = LocalDensity.current
    val rowPitchPx = with(density) { ROW_PITCH.toPx() }

    // Ordre affiché pendant la manipulation ; la base n'est mise à jour qu'au relâchement.
    // Toutes les variables du glissement partagent la même clé : si la liste change
    // (une note temporaire expire, par exemple), le geste repart proprement.
    var order by remember(items) { mutableStateOf(items) }
    var draggedId by remember(items) { mutableStateOf<String?>(null) }
    var dragOffset by remember(items) { mutableStateOf(0f) }
    var dragIndex by remember(items) { mutableIntStateOf(-1) }

    LazyColumn(
        modifier = modifier.fillMaxSize(),
        contentPadding = PaddingValues(12.dp, 4.dp, 12.dp, 96.dp)
    ) {
        items(count = order.size, key = { order[it].id }) { index ->
            val item = order[index]
            val dragging = item.id == draggedId
            val accent = ColorPalette.accent(item.colorIndex)

            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .height(ROW_HEIGHT)
                    .graphicsLayer {
                        if (dragging) {
                            translationY = dragOffset
                            scaleX = 1.02f
                            scaleY = 1.02f
                        }
                    }
                    .then(if (dragging) Modifier.shadow(8.dp, RoundedCornerShape(14.dp)) else Modifier)
                    .background(
                        ColorPalette.container(item.colorIndex, dark),
                        RoundedCornerShape(14.dp)
                    )
                    .pointerInput(item.id, order.size) {
                        detectDragGesturesAfterLongPress(
                            onDragStart = {
                                draggedId = item.id
                                dragIndex = order.indexOfFirst { it.id == item.id }
                                dragOffset = 0f
                            },
                            onDrag = { change, amount ->
                                change.consume()
                                dragOffset += amount.y

                                // Une ligne franchie : on échange avec la voisine du même groupe
                                val steps = (dragOffset / rowPitchPx).roundToInt()
                                if (steps != 0 && dragIndex in order.indices) {
                                    val target = dragIndex + steps
                                    val current = order[dragIndex]
                                    if (target in order.indices &&
                                        order[target].isFolder == current.isFolder &&
                                        // Les épinglés restent en tête : franchir cette
                                        // frontière n'aurait aucun effet visible
                                        order[target].pinned == current.pinned
                                    ) {
                                        val updated = order.toMutableList()
                                        updated.add(target, updated.removeAt(dragIndex))
                                        order = updated
                                        dragOffset -= steps * rowPitchPx
                                        dragIndex = target
                                    }
                                }
                            },
                            onDragEnd = {
                                draggedId = null
                                dragOffset = 0f
                                dragIndex = -1
                                onOrderChanged(order.map { it.id })
                            },
                            onDragCancel = {
                                draggedId = null
                                dragOffset = 0f
                                dragIndex = -1
                            }
                        )
                    }
                    .padding(horizontal = 14.dp),
                contentAlignment = Alignment.CenterStart
            ) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Icon(
                        if (item.isFolder) Icons.Default.Folder else Icons.Default.Description,
                        contentDescription = null,
                        tint = accent,
                        modifier = Modifier.size(20.dp)
                    )
                    Spacer(Modifier.size(10.dp))
                    Column(Modifier.weight(1f)) {
                        Text(
                            item.title.ifBlank { "Sans titre" },
                            style = MaterialTheme.typography.titleSmall,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis
                        )
                        Text(
                            if (item.isFolder) "Dossier" else "Note",
                            style = MaterialTheme.typography.labelSmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant
                        )
                    }
                    Icon(
                        Icons.Default.DragHandle,
                        contentDescription = "Maintenir puis glisser",
                        tint = MaterialTheme.colorScheme.onSurfaceVariant
                    )
                }
            }
            Spacer(Modifier.height(ROW_GAP))
        }
    }
}
