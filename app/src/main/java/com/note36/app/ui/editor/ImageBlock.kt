package com.note36.app.ui.editor

import android.graphics.BitmapFactory
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.horizontalScroll
import kotlinx.coroutines.launch
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.DropdownMenu
import androidx.compose.foundation.combinedClickable
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.graphics.Color
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import com.note36.app.data.Block
import com.note36.app.data.ImageRef
import com.note36.app.data.ImageStore
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlin.math.roundToInt

/**
 * Un bloc image dans l'éditeur.
 *
 * ## Le chargement est asynchrone, et la place est réservée d'avance
 * Déchiffrer puis décoder une image prend quelques dizaines de millisecondes — assez pour faire
 * saccader le défilement si c'était fait sur le fil principal. Le décodage part donc sur un fil
 * de calcul, et la hauteur est réservée d'après les dimensions enregistrées dans le bloc. Sans
 * cette réservation, la page sursaute à chaque image qui apparaît, et l'on perd sa place en
 * plein défilement.
 *
 * ## Le redimensionnement ne touche jamais au fichier
 * La poignée change la **largeur d'affichage du téléphone** (`ImageRef.largeurTelephone`, 1.22 —
 * le navigateur a la sienne), pas les octets. Réduire une
 * image dans une note ne doit pas dégrader définitivement la photo : remettre la poignée à
 * droite retrouve la pleine résolution.
 */
@OptIn(androidx.compose.foundation.ExperimentalFoundationApi::class)
@Composable
internal fun ImageBlockView(
    block: Block,
    editing: Boolean,
    onChange: (Block) -> Unit,
    onRequestEdit: () -> Unit
) {
    val context = LocalContext.current
    val reference = block.image
    val chargement = rememberImageDechiffree(reference)
    var menu by remember { mutableStateOf(false) }
    var rotation by remember { mutableStateOf(false) }
    val portee = rememberCoroutineScope()

    /*
     * Largeur en cours de manipulation, en dp (`null` hors du geste).
     *
     * Elle est locale au glissement : écrire dans la note à chaque pixel parcouru réécrirait —
     * et rechiffrerait, dans un coffre — la note entière des dizaines de fois par seconde. On
     * n'enregistre qu'au relâchement du doigt.
     */
    var glissee by remember(reference?.id) { mutableStateOf<Float?>(null) }
    var enCoursDeTaille by remember { mutableStateOf(false) }

    // Le rapport enregistré dans le bloc réserve la place avant même le décodage.
    val rapport = if (reference != null && reference.width > 0 && reference.height > 0) {
        reference.width.toFloat() / reference.height.toFloat()
    } else {
        4f / 3f
    }

    BoxWithConstraints(Modifier.fillMaxWidth()) {
        /*
         * Taille propre au téléphone (1.22) — le navigateur a la sienne. Automatique : l'image
         * entière, adaptée à l'écran sans jamais dépasser sa taille d'origine ; on peut ensuite
         * l'agrandir jusqu'à sa taille d'origine (1.23), l'image défilant alors de côté.
         */
        val disponible = maxWidth.value
        val hauteurMax = androidx.compose.ui.platform.LocalConfiguration.current.screenHeightDp * ImageRef.PART_HAUTEUR
        val densite = androidx.compose.ui.platform.LocalDensity.current.density
        val auto = minOf(disponible, hauteurMax * rapport, reference?.largeurOrigine(densite) ?: disponible)
        val origine = reference?.largeurOrigine(densite)?.takeIf { it.isFinite() } ?: disponible
        val maximum = maxOf(origine, auto)
        val affichee = glissee ?: (reference?.largeurSurTelephone(disponible, hauteurMax, densite) ?: auto)

        Column(
            Modifier
                .fillMaxWidth()
                // Plus large que l'écran (taille d'origine) : l'image défile de côté.
                .then(if (affichee > disponible + 0.5f) Modifier.horizontalScroll(rememberScrollState()) else Modifier),
            // Image à gauche, au centre ou à droite, comme un paragraphe (1.17).
            horizontalAlignment = when (com.note36.app.data.Alignement.depuis(block.alignement)) {
                com.note36.app.data.Alignement.CENTRE -> Alignment.CenterHorizontally
                com.note36.app.data.Alignement.DROITE -> Alignment.End
                else -> Alignment.Start
            }
        ) {
            // Cadre à la largeur de l'image : il porte les poignées d'angle, qui débordent un peu
            // des coins — l'image elle-même, arrondie, est découpée à l'intérieur.
            Box(
                modifier = Modifier
                    .width(affichee.dp)
                    .aspectRatio(rapport)
            ) {
                Box(
                    modifier = Modifier
                        .matchParentSize()
                        .clip(RoundedCornerShape(12.dp))
                        .background(MaterialTheme.colorScheme.surfaceVariant)
                        // Appui long : pivoter ou aligner l'image (1.17).
                        .combinedClickable(onClick = onRequestEdit, onLongClick = { if (reference != null) menu = true }),
                    contentAlignment = Alignment.Center
                ) {
                    val chargee = chargement.image
                    val echec = chargement.echec
                    when {
                        chargee != null -> Image(
                            bitmap = chargee,
                            contentDescription = block.text.ifBlank { "Image de la note" },
                            contentScale = ContentScale.Fit,
                            modifier = Modifier.fillMaxWidth()
                        )

                        echec -> Text(
                            // Cas réel : la sauvegarde a été importée sans son image, ou le fichier
                            // a été perdu. Le dire vaut mieux qu'un rectangle gris inexplicable.
                            "Image introuvable ou illisible",
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.error,
                            modifier = Modifier.padding(12.dp)
                        )

                        else -> Text(
                            "Chargement…",
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant
                        )
                    }
                }

                if (editing && reference != null) {
                    /*
                     * Poignées d'angle (1.16), comme dans Word : un carré blanc sur chaque coin.
                     * Tirer un coin de droite vers la droite agrandit, un coin de gauche vers la
                     * gauche aussi. La zone tactile fait 36 dp autour d'un carré de 14 : en dessous,
                     * on rate la cible une fois sur deux.
                     */
                    listOf(
                        Alignment.TopStart to true, Alignment.TopEnd to false,
                        Alignment.BottomStart to true, Alignment.BottomEnd to false
                    ).forEach { (coin, aGauche) ->
                        Box(
                            contentAlignment = Alignment.Center,
                            modifier = Modifier
                                .align(coin)
                                .size(36.dp)
                                .pointerInput(reference, disponible, hauteurMax, aGauche) {
                                    detectDragGestures(
                                        onDragStart = {
                                            enCoursDeTaille = true
                                            glissee = reference.largeurSurTelephone(disponible, hauteurMax, densite)
                                        },
                                        onDragEnd = {
                                            enCoursDeTaille = false
                                            val largeurDp = glissee ?: return@detectDragGestures
                                            glissee = null
                                            onChange(block.copy(image = reference.copy(largeurTelephone = largeurDp / disponible)))
                                        },
                                        onDragCancel = {
                                            enCoursDeTaille = false
                                            glissee = null
                                        }
                                    ) { _, deplacement ->
                                        if (disponible > 0f) {
                                            val sens = if (aGauche) -1f else 1f
                                            val depart = glissee ?: reference.largeurSurTelephone(disponible, hauteurMax, densite)
                                            glissee = (depart + sens * deplacement.x / densite)
                                                .coerceIn(minOf(ImageRef.FRACTION_MIN * disponible, auto), maximum)
                                        }
                                    }
                                }
                                .semantics { contentDescription = "Redimensionner l'image" }
                        ) {
                            Box(
                                Modifier
                                    .size(14.dp)
                                    .background(Color.White)
                                    .border(1.dp, Color(0xFF3A3F47))
                            )
                        }
                    }
                    if (enCoursDeTaille) {
                        Text(
                            // En pourcentage de la taille d'origine, comme une visionneuse de photos.
                            "${(affichee / origine * 100).roundToInt()} %",
                            style = MaterialTheme.typography.labelMedium,
                            color = Color.White,
                            modifier = Modifier
                                .align(Alignment.TopCenter)
                                .padding(top = 8.dp)
                                .background(Color.Black.copy(alpha = 0.6f), RoundedCornerShape(6.dp))
                                .padding(horizontal = 8.dp, vertical = 2.dp)
                        )
                    }
                }
            }

            // Plus de champ « Légende » (1.17) : une légende déjà saisie reste dans la note,
            // mais n'est plus affichée.
            DropdownMenu(expanded = menu, onDismissRequest = { menu = false }) {
                fun pivoter(quarts: Int) {
                    menu = false
                    val ref = reference ?: return
                    rotation = true
                    portee.launch {
                        val tournee = withContext(Dispatchers.IO) { ImageStore.pivoter(context, ref, quarts) }
                        rotation = false
                        if (tournee != null) onChange(block.copy(image = tournee))
                    }
                }
                DropdownMenuItem(text = { Text("Pivoter à droite ↻") }, onClick = { pivoter(1) })
                DropdownMenuItem(text = { Text("Pivoter à gauche ↺") }, onClick = { pivoter(-1) })
                if (reference != null && reference.largeurTelephone > 0f) {
                    DropdownMenuItem(
                        text = { Text("Taille automatique (adaptée à l'écran)") },
                        onClick = {
                            menu = false
                            onChange(block.copy(image = reference.copy(largeurTelephone = 0f)))
                        }
                    )
                }
                if (reference != null && origine > auto + 0.5f) {
                    // Le doigt ne peut pas tirer un coin au-delà du bord de l'écran : la taille
                    // d'origine, plus large, a donc son entrée de menu (1.23).
                    DropdownMenuItem(
                        text = { Text("Taille d'origine (100 %)") },
                        onClick = {
                            menu = false
                            onChange(block.copy(image = reference.copy(largeurTelephone = origine / disponible)))
                        }
                    )
                }
                HorizontalDivider()
                listOf(
                    "Aligner à gauche" to null,
                    "Centrer" to com.note36.app.data.Alignement.CENTRE.name,
                    "Aligner à droite" to com.note36.app.data.Alignement.DROITE.name
                ).forEach { (nom, valeur) ->
                    DropdownMenuItem(text = { Text(nom) }, onClick = {
                        menu = false
                        onChange(block.copy(alignement = valeur))
                    })
                }
            }
            if (rotation) {
                Text(
                    "Rotation…",
                    style = MaterialTheme.typography.labelSmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant
                )
            }
        }
    }
}

/** Image déchiffrée et décodée, ou l'échec de son chargement. */
internal class ImageChargee(val image: ImageBitmap?, val echec: Boolean)

/**
 * Déchiffre et décode [reference] sur un fil de calcul — partagé par les blocs image et les
 * images des cellules de tableau (1.27, D-064). Clé = identifiant ET version : après une
 * rotation, le fichier change sous le même identifiant.
 */
@Composable
internal fun rememberImageDechiffree(reference: ImageRef?): ImageChargee {
    val context = LocalContext.current
    var image by remember(reference?.id, reference?.version) { mutableStateOf<ImageBitmap?>(null) }
    var echec by remember(reference?.id, reference?.version) { mutableStateOf(false) }
    LaunchedEffect(reference?.id, reference?.version) {
        val ref = reference ?: return@LaunchedEffect
        val decodee = withContext(Dispatchers.Default) {
            val octets = ImageStore.lire(context, ref) ?: return@withContext null
            runCatching {
                // L'original est gardé à sa résolution (1.24). Au-delà de 4096 px de côté, il est
                // décodé sous-échantillonné : un bitmap plus grand ne se dessine plus (plafond
                // du rendu Android, ~100 Mo) et coûterait une mémoire que l'écran n'affiche pas.
                val mesure = BitmapFactory.Options().apply { inJustDecodeBounds = true }
                BitmapFactory.decodeByteArray(octets, 0, octets.size, mesure)
                var echantillon = 1
                while (maxOf(mesure.outWidth, mesure.outHeight) / echantillon > 4096) echantillon *= 2
                BitmapFactory.decodeByteArray(octets, 0, octets.size, BitmapFactory.Options().apply { inSampleSize = echantillon })
            }.getOrNull()
        }
        if (decodee == null) echec = true else image = decodee.asImageBitmap()
    }
    return ImageChargee(image, echec)
}
