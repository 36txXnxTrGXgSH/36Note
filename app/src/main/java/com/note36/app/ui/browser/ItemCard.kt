package com.note36.app.ui.browser

import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Description
import androidx.compose.material.icons.filled.Folder
import androidx.compose.material.icons.filled.Lock
import androidx.compose.material.icons.filled.LockOpen
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material.icons.filled.PushPin
import androidx.compose.material.icons.filled.Timer
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.note36.app.data.FolderCount
import com.note36.app.data.Item
import com.note36.app.ui.NotesViewModel
import com.note36.app.ui.theme.Palette as ColorPalette
import com.note36.app.util.Expiry

/** Tuile d'un dossier ou d'une note dans l'explorateur. */
@Composable
@OptIn(ExperimentalFoundationApi::class)
internal fun ItemCard(
    item: Item,
    viewModel: NotesViewModel,
    dark: Boolean,
    compact: Boolean,
    count: FolderCount?,
    preview: String,
    blink: Boolean,
    onOpen: () -> Unit,
    onMenu: () -> Unit
) {
    val locked = viewModel.isLocked(item)
    val baseContainer = ColorPalette.container(item.colorIndex, dark)
    val accent = ColorPalette.accent(item.colorIndex)

    // L'animation n'est créée que si la tuile doit clignoter : une animation infinie
    // par carte réveillerait l'écran en permanence pour rien.
    val container = if (blink) baseContainer.copy(alpha = baseContainer.alpha * blinkAlpha()) else baseContainer

    Card(
        colors = CardDefaults.cardColors(containerColor = container),
        shape = RoundedCornerShape(18.dp),
        modifier = Modifier
            .fillMaxWidth()
            .heightIn(min = if (compact) 72.dp else 132.dp)
            .combinedClickable(onClick = onOpen, onLongClick = onMenu)
    ) {
        Column(Modifier.padding(14.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Icon(
                    imageVector = if (item.isFolder) Icons.Default.Folder else Icons.Default.Description,
                    contentDescription = null,
                    tint = accent,
                    modifier = Modifier.size(20.dp)
                )
                Spacer(Modifier.size(8.dp))
                Text(
                    item.title.ifBlank { "Sans titre" },
                    style = MaterialTheme.typography.titleSmall,
                    fontWeight = FontWeight.SemiBold,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f)
                )
                IconButton(onClick = onMenu, modifier = Modifier.size(24.dp)) {
                    Icon(Icons.Default.MoreVert, contentDescription = "Options", modifier = Modifier.size(18.dp))
                }
            }

            if (item.isNote) {
                Spacer(Modifier.size(6.dp))
                Text(
                    if (locked) "🔒 Contenu protégé" else preview,
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = if (compact) 1 else 4,
                    overflow = TextOverflow.Ellipsis
                )
            } else {
                Spacer(Modifier.size(6.dp))
                Text(
                    (count ?: FolderCount()).label,
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis
                )
            }

            Spacer(Modifier.weight(1f))

            Row(verticalAlignment = Alignment.CenterVertically) {
                if (item.isProtected) {
                    Icon(
                        if (locked) Icons.Default.Lock else Icons.Default.LockOpen,
                        contentDescription = null,
                        tint = accent,
                        modifier = Modifier.size(14.dp)
                    )
                    Spacer(Modifier.size(6.dp))
                }
                if (item.pinned) {
                    Icon(
                        Icons.Default.PushPin,
                        contentDescription = null,
                        tint = accent,
                        modifier = Modifier.size(14.dp)
                    )
                    Spacer(Modifier.size(6.dp))
                }
                item.expiresAt?.let { expiry ->
                    Icon(
                        Icons.Default.Timer,
                        contentDescription = null,
                        tint = accent,
                        modifier = Modifier.size(14.dp)
                    )
                    Spacer(Modifier.size(4.dp))
                    Text(
                        Expiry.remainingLabel(expiry),
                        style = MaterialTheme.typography.labelSmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant
                    )
                }
            }
        }
    }
}

/** Respiration très lente d'une tuile de note temporaire. */
@Composable
private fun blinkAlpha(): Float {
    val transition = rememberInfiniteTransition(label = "clignotement")
    val pulse by transition.animateFloat(
        initialValue = 1f,
        targetValue = 0.35f,
        animationSpec = infiniteRepeatable(
            animation = tween(durationMillis = 2600, easing = LinearEasing),
            repeatMode = RepeatMode.Reverse
        ),
        label = "alpha"
    )
    return pulse
}
