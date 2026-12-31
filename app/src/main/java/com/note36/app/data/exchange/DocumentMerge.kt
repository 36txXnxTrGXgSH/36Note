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
 * Fusion d'une sauvegarde importée avec les notes déjà présentes. Mêmes règles que 36Note pour
 * Windows (`echange/fusion.rs`), pour qu'un même fichier donne le même résultat des deux côtés.
 *
 * Un dossier est reconnu par son identifiant (il garde alors le nom et la place qu'il a ici), sinon
 * par son chemin complet (même chaîne de dossiers, même nom). Une note du fichier est reconnue, parmi celles en place qu'aucune autre n'a déjà prises, à la première
 * de ces marques :
 * 1. même identifiant (elle reste alors où elle est, même rangée ailleurs depuis) ;
 * 2. même dossier, même titre, contenu identique ;
 * 3. même dossier, même titre, même date de création ;
 * 4. même dossier et même titre, si le titre n'y désigne qu'une note de chaque côté ;
 * 5. sinon elle est **ajoutée** : deux « Nouvelle note » ne se remplacent jamais au hasard.
 *
 * La version gardée d'une note reconnue dépend de la stratégie choisie. Un élément ajouté garde
 * l'identifiant du fichier s'il est libre : avec un nouveau, la synchronisation suivante le
 * doublerait des deux côtés.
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

    /** Même contenu, identifiants des blocs mis à part (ils ne se voient pas). */
    private fun sameContent(a: Item, b: Item): Boolean =
        a.encrypted == b.encrypted && a.blocks.map { it.copy(id = "") } == b.blocks.map { it.copy(id = "") }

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
        // Dossiers d'abord : la place d'une note, et le nombre de ses homonymes, en dépendent
        val (folders, notes) = ordered.partition { it.isFolder }

        // Index des dossiers en place, tenu à jour au fil de la fusion
        val folderIndex = HashMap<PathKey, Item>()
        existing.filter { it.isFolder }.forEach { folderIndex[keyOf(it.parentId, it)] = it }
        val usedIds = existing.mapTo(HashSet()) { it.id }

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
                id = item.id.takeIf { it !in usedIds && isUuid(it) } ?: newId(),
                parentId = parentFinal,
                title = if (suffixed) item.title + IMPORTED_SUFFIX else item.title,
                expiresAt = futureExpiry(item.expiresAt, null)
            )
            usedIds += fresh.id
            insertedPositions[fresh.id] = insertedList.size
            insertedList += fresh
            if (fresh.isFolder) folderIndex[keyOf(parentFinal, fresh)] = fresh
            idMap[item.id] = fresh.id
            // Un élément arrivé avec son propre verrou reste cohérent avec son contenu
            if (item.lock != null) compatibleOwners += fresh.id
        }

        /** La version importée doit-elle l'emporter sur celle déjà présente ? */
        fun importedWins(item: Item, match: Item): Boolean = when (strategy) {
            MergeStrategy.REPLACE -> true
            MergeStrategy.KEEP_MINE -> false
            // La date de modification seule : une vieille version rouverte hier reste vieille
            MergeStrategy.NEWEST -> item.updatedAt > match.updatedAt
        }

        /**
         * Le contenu chiffré ne peut être repris que si les deux côtés partagent la même clé.
         * Un élément importé sans protection qui atterrit dans un dossier protégé sera
         * adopté par celui-ci : c'est donc bien le même élément.
         */
        fun interchangeable(item: Item, match: Item): Boolean = when {
            !item.isProtected && !match.isProtected -> true

            // Verrou propre : même sel et même jeton = même mot de passe
            item.lock != null || match.lock != null ->
                item.lock?.salt != null &&
                    item.lock?.salt == match.lock?.salt &&
                    item.lock?.check == match.lock?.check

            // Protection héritée d'un dossier : le dossier doit être le même des deux côtés
            else -> (item.lockOwnerId?.let { idMap[it] } ?: destinationOwner).let {
                it != null && it == match.lockOwnerId && it in compatibleOwners
            }
        }

        val foldersInPlace = existing.filter { it.isFolder }.associateBy { it.id }
        folders.forEach { item ->
            val parentFinal = item.parentId?.let { idMap[it] } ?: destination
            val match = foldersInPlace[item.id]?.takeIf { interchangeable(item, it) }?.let { replaced[it.id] ?: it }
                ?: folderIndex[keyOf(parentFinal, item)]
            if (match == null || !interchangeable(item, match)) {
                // On ne touche pas au contenu protégé existant : la version importée
                // est ajoutée à côté plutôt que perdue.
                insert(item, parentFinal, suffixed = match != null)
                return@forEach
            }

            idMap[item.id] = match.id
            if (match.lock != null || item.lock != null) compatibleOwners += match.id
            if (!importedWins(item, match)) {
                merged++
                return@forEach
            }
            val updated = match.copy(
                colorIndex = item.colorIndex,
                expiresAt = futureExpiry(item.expiresAt, match.expiresAt),
                updatedAt = item.updatedAt,
                openedAt = maxOf(match.openedAt, item.openedAt)
            )
            // Un dossier ajouté plus tôt dans cette même fusion est corrigé sur place
            val position = insertedPositions[match.id]
            if (position != null) insertedList[position] = updated else replaced[match.id] = updated
            folderIndex[keyOf(updated.parentId, updated)] = updated
        }

        val notesInPlace = existing.filter { it.isNote }
        val inPlaceById = notesInPlace.associateBy { it.id }
        val inPlaceByPath = notesInPlace.groupBy { keyOf(it.parentId, it) }
        // Une note que le fichier désigne par son identifiant est réservée à celle-là
        val fileIds = notes.mapTo(HashSet()) { it.id }
        val taken = mutableSetOf<String>()
        val placed = notes.map { it to (it.parentId?.let { parent -> idMap[parent] } ?: destination) }
        val fileByPath = placed.groupBy({ (item, parent) -> keyOf(parent, item) }, { it.first })

        placed.forEach { (item, parentFinal) ->
            val path = keyOf(parentFinal, item)
            val sameTitle = inPlaceByPath[path].orEmpty()
            val sameTitleInFile = fileByPath.getValue(path)
            val sameId = inPlaceById[item.id]
            val free = sameTitle.filter { it.id !in taken && it.id !in fileIds && interchangeable(item, it) }
            fun sameCreation(other: Item) = item.createdAt > 0 && other.createdAt == item.createdAt

            val match = sameId?.takeIf { interchangeable(item, it) }
                ?: free.firstOrNull { sameContent(it, item) }
                ?: free.filter(::sameCreation).singleOrNull()?.takeIf { sameTitleInFile.count(::sameCreation) == 1 }
                ?: free.firstOrNull()?.takeIf { sameTitle.size == 1 && sameTitleInFile.size == 1 }

            if (match == null) {
                // À côté d'un contenu protégé non repris : nommée « (importé) »
                insert(item, parentFinal, suffixed = (sameTitle + listOfNotNull(sameId)).any { !interchangeable(item, it) })
                return@forEach
            }

            taken += match.id
            idMap[item.id] = match.id
            contentConflicts++
            if (!importedWins(item, match)) {
                skipped++
                return@forEach
            }
            replaced[match.id] = item.copy(
                id = match.id,
                // Sa place reste celle de l'appareil : dossier, rang, épingle
                parentId = match.parentId,
                position = match.position,
                pinned = match.pinned,
                // Le verrou reste celui de l'appareil : lui seul connaît l'empreinte
                // biométrique enregistrée ici et le mode de reverrouillage choisi.
                lock = match.lock ?: item.lock,
                lockOwnerId = match.lockOwnerId ?: item.lockOwnerId?.let { idMap[it] },
                // Une échéance déjà passée effacerait le contenu quelques secondes plus tard
                expiresAt = futureExpiry(item.expiresAt, match.expiresAt)
            )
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

    /** Identifiant tel que 36Note en tire : un autre, venu d'un fichier retouché, serait refusé par la synchronisation. */
    internal fun isUuid(id: String): Boolean =
        id.length == 36 && runCatching { UUID.fromString(id).toString().equals(id, ignoreCase = true) }.getOrDefault(false)

    /** Une échéance venue du fichier n'est reprise que si elle est encore dans le futur. */
    private fun futureExpiry(imported: Long?, current: Long?): Long? =
        imported?.takeIf { it > System.currentTimeMillis() } ?: current
}
