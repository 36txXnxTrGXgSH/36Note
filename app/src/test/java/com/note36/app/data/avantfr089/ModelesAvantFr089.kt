package com.note36.app.data.avantfr089

import com.note36.app.data.BlockType
import com.note36.app.data.Crypto
import com.note36.app.data.ItemType
import kotlinx.serialization.Serializable

/*
 * Les modèles tels qu'ils étaient avant FR-089 (Android 837c3b4) : mêmes champs, sérialiseurs
 * générés, sans champs inconnus. Ils ne servent qu'à la mesure de `ChampsInconnusTest`, pour
 * comparer « avant » et « après » dans le même lancement de la JVM. Méthodes retirées : seule la
 * forme sérialisée compte.
 */

@Serializable
data class ImageRef(
    val id: String,
    val key: String,
    val mime: String = "image/jpeg",
    val width: Int = 0,
    val height: Int = 0,
    val scale: Float = 1f,
    val version: Int = 0,
    val largeurTelephone: Float = 0f,
    val largeurPc: Int = 0,
)

@Serializable
data class TableData(
    val rows: List<List<String>> = listOf(listOf("", ""), listOf("", "")),
    val headerRow: Boolean = true,
    val cellSpans: Map<String, List<StyleSpan>> = emptyMap(),
)

@Serializable
data class StyleSpan(
    val start: Int,
    val end: Int,
    val colorIndex: Int? = null,
    val sizeStep: Int = 0,
    val bold: Boolean = false,
    val italic: Boolean = false,
    val underline: Boolean = false,
    val strike: Boolean = false,
    val highlight: Int? = null,
    val position: Int = 0,
    val taillePt: Int? = null,
)

@Serializable
data class Block(
    val id: String = "",
    val type: BlockType = BlockType.TEXT,
    val text: String = "",
    val table: TableData? = null,
    val spans: List<StyleSpan> = emptyList(),
    val image: ImageRef? = null,
    val alignement: String? = null,
)

@Serializable
data class LockInfo(
    val salt: String,
    val check: String,
    val biometric: String? = null,
    val autoRelock: Boolean = false,
    val iterations: Int = Crypto.LEGACY_PBKDF2_ITERATIONS,
)

@Serializable
data class Item(
    val id: String = "",
    val parentId: String? = null,
    val type: ItemType = ItemType.NOTE,
    val title: String = "",
    val colorIndex: Int = 0,
    val createdAt: Long = 0L,
    val updatedAt: Long = 0L,
    val expiresAt: Long? = null,
    val blocks: List<Block> = emptyList(),
    val encrypted: String? = null,
    val lockOwnerId: String? = null,
    val lock: LockInfo? = null,
    val pinned: Boolean = false,
    val openedAt: Long = 0L,
    val position: Int = 0,
    val imageIds: List<String> = emptyList(),
)

@Serializable
data class Note36Document(
    val app: String = "36Note",
    val version: Int = 1,
    val exportedAt: Long = 0L,
    val items: List<Item> = emptyList(),
    val images: Map<String, String> = emptyMap(),
)
