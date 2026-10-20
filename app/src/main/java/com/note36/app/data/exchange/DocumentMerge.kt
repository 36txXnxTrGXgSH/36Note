package com.note36.app.data.exchange

import com.note36.app.data.Item
import java.util.UUID

/** Que faire quand un élément importé existe déjà au même endroit ? */
enum class MergeStrategy(val label: String, val detail: String) {
    NEWEST(
        "Garder la version la plus récente",
        "Compare les dates de modification, élément par élément."
    ),
    REPLACE(
        "Remplacer par le fichier importé",
        "La sauvegarde écrase les versions présentes sur cet appareil."
    ),
    KEEP_MINE(
        "Garder mes notes actuelles",
        "Seuls les éléments absents de cet appareil sont ajoutés."
    )
}

/**
 * Fusion d'une sauvegarde importée avec les notes déjà présentes.
 *
 * Deux éléments sont considérés comme le même dès qu'ils occupent le **même chemin complet**
 * (même chaîne de dossiers et même nom). Les dossiers de même chemin fusionnent, et la version
 * conservée dépend de la stratégie choisie.
 */
object DocumentMerge {

    private const val IMPORTED_SUFFIX = " (importé)"

    data class Result(
        /** Nouveaux éléments à ajouter. */
        val inserted: List<Item> = emptyList(),
        /** Éléments existants remplacés, indexés par leur id. */
        val replaced: Map<String, Item> = emptyMap(),
        /** Éléments déjà présents et conservés tels quels. */
        val skipped: Int = 0,
        /** Dossiers rejoints sans modification. */
        val merged: Int = 0,
        /**
         * Notes du fichier dont le contenu existait déjà : ce sont les seuls cas où le choix
         * de l'utilisateur change quelque chose. Un dossier simplement rejoint n'est pas un conflit.
         */
        val conflicts: Int = 0
    ) {
        val changeCount: Int get() = inserted.size + replaced.size
    }

    private data class PathKey(val parentId: String?, val isFolder: Boolean, val name: String)

    private fun normalizeName(title: String): String {
        var name = title.trim()
        while (name.endsWith(IMPORTED_SUFFIX, ignoreCase = true)) {
            name = name.dropLast(IMPORTED_SUFFIX.length).trim()
        }
        return name.lowercase()
    }

    private fun keyOf(parentId: String?, item: Item) =
        PathKey(parentId, item.isFolder, normalizeName(item.title))

    /**
     * @param destinationOwner détenteur du mot de passe protégeant le dossier d'accueil.
     * Les éléments importés y sont adoptés : sans cette information, ils seraient pris pour
     * des éléments différents à chaque import et dupliqués sans fin.
     */
    fun merge(
        imported: List<Item>,
        existing: List<Item>,
        destination: String? = null,
        destinationOwner: String? = null,
        strategy: MergeStrategy = MergeStrategy.NEWEST,
        newId: () -> String = { UUID.randomUUID().toString() }
    ): Result {
        if (imported.isEmpty()) return Result()

        val importedById = imported.associateBy { it.id }

        // Parents avant enfants : le chemin d'un élément dépend de celui de son parent
        val ordered = mutableListOf<Item>()
        val visited = mutableSetOf<String>()
        fun visit(item: Item) {
            if (!visited.add(item.id)) return
            item.parentId?.let { importedById[it] }?.let { visit(it) }
            ordered += item
        }
        imported.forEach { visit(it) }

        // Index des éléments en place, tenu à jour au fil de la fusion
        val index = HashMap<PathKey, Item>(existing.size * 2)
        existing.forEach { index[keyOf(it.parentId, it)] = it }

        val insertedList = mutableListOf<Item>()
        val insertedPositions = mutableMapOf<String, Int>()
        val replaced = mutableMapOf<String, Item>()
        val idMap = mutableMapOf<String, String>()

        /**
         * Détenteurs de mot de passe dont la clé est la même des deux côtés : le contenu
         * chiffré venant du fichier peut alors être déchiffré avec le mot de passe déjà connu.
         */
        val compatibleOwners = mutableSetOf<String>()
        destinationOwner?.let { compatibleOwners += it }

        var skipped = 0
        var merged = 0
        var contentConflicts = 0

        fun insert(item: Item, parentFinal: String?, suffixed: Boolean) {
            val fresh = item.copy(
                id = newId(),
                parentId = parentFinal,
                title = if (suffixed) item.title + IMPORTED_SUFFIX else item.title
            )
            insertedPositions[fresh.id] = insertedList.size
            insertedList += fresh
            index[keyOf(parentFinal, fresh)] = fresh
            idMap[item.id] = fresh.id
            // Un élément arrivé avec son propre verrou reste cohérent avec son contenu
            if (item.lock != null) compatibleOwners += fresh.id
        }

        /** Un élément ajouté plus tôt dans cette même fusion est corrigé sur place. */
        fun replace(match: Item, updated: Item, parentFinal: String?) {
            val position = insertedPositions[match.id]
            if (position != null) insertedList[position] = updated else replaced[match.id] = updated
            index[keyOf(parentFinal, updated)] = updated
        }

        /** La version importée doit-elle l'emporter sur celle déjà présente ? */
        fun importedWins(item: Item, match: Item): Boolean = when (strategy) {
            MergeStrategy.REPLACE -> true
            MergeStrategy.KEEP_MINE -> false
            MergeStrategy.NEWEST -> item.lastActivity > match.lastActivity
        }

        ordered.forEach { item ->
            val parentFinal = item.parentId?.let { idMap[it] } ?: destination
            val match = index[keyOf(parentFinal, item)]

            if (match == null) {
                insert(item, parentFinal, suffixed = false)
                return@forEach
            }

            // Le contenu chiffré ne peut être repris que si les deux côtés partagent la même clé.
            // Un élément importé sans protection qui atterrit dans un dossier protégé sera
            // adopté par celui-ci : c'est donc bien le même élément.
            val ownerFinal = item.lockOwnerId?.let { idMap[it] } ?: destinationOwner
            val interchangeable = when {
                !item.isProtected && !match.isProtected -> true

                // Verrou propre : même sel et même jeton = même mot de passe
                item.lock != null || match.lock != null ->
                    item.lock?.salt != null &&
                        item.lock?.salt == match.lock?.salt &&
                        item.lock?.check == match.lock?.check

                // Protection héritée d'un dossier : le dossier doit être le même des deux côtés
                else -> ownerFinal != null &&
                    ownerFinal == match.lockOwnerId &&
                    ownerFinal in compatibleOwners
            }

            when {
                !interchangeable -> {
                    // On ne touche pas au contenu protégé existant : la version importée
                    // est ajoutée à côté plutôt que perdue.
                    insert(item, parentFinal, suffixed = true)
                }

                item.isFolder -> {
                    idMap[item.id] = match.id
                    if (match.lock != null || item.lock != null) compatibleOwners += match.id
                    if (importedWins(item, match)) {
                        val updated = match.copy(
                            colorIndex = item.colorIndex,
                            expiresAt = futureExpiry(item.expiresAt, match.expiresAt),
                            updatedAt = item.updatedAt,
                            openedAt = maxOf(match.openedAt, item.openedAt)
                        )
                        replace(match, updated, parentFinal)
                    } else {
                        merged++
                    }
                }

                importedWins(item, match) -> {
                    val updated = item.copy(
                        id = match.id,
                        parentId = parentFinal,
                        position = match.position,
                        pinned = match.pinned,
                        // Le verrou reste celui de l'appareil : lui seul connaît l'empreinte
                        // biométrique enregistrée ici et le mode de reverrouillage choisi.
                        lock = match.lock ?: item.lock,
                        lockOwnerId = match.lockOwnerId ?: item.lockOwnerId?.let { idMap[it] },
                        // Une échéance déjà passée effacerait le contenu quelques secondes plus tard
                        expiresAt = futureExpiry(item.expiresAt, match.expiresAt)
                    )
                    replace(match, updated, parentFinal)
                    idMap[item.id] = match.id
                    contentConflicts++
                }

                else -> {
                    idMap[item.id] = match.id
                    skipped++
                    contentConflicts++
                }
            }
        }

        // Les identifiants ayant changé, les renvois au détenteur du mot de passe suivent
        fun remapOwner(item: Item): Item {
            val owner = item.lockOwnerId ?: return item
            val mapped = idMap[owner] ?: return item
            return if (mapped == owner) item else item.copy(lockOwnerId = mapped)
        }

        return Result(
            inserted = insertedList.map(::remapOwner),
            replaced = replaced.mapValues { (_, item) -> remapOwner(item) },
            skipped = skipped,
            merged = merged,
            conflicts = contentConflicts
        )
    }

    /** Une échéance venue du fichier n'est reprise que si elle est encore dans le futur. */
    private fun futureExpiry(imported: Long?, current: Long?): Long? =
        imported?.takeIf { it > System.currentTimeMillis() } ?: current
}
