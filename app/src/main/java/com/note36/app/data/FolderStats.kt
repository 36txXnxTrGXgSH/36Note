package com.note36.app.data

/** Nombre d'éléments contenus dans un dossier (tout niveau confondu). */
data class FolderCount(val notes: Int = 0, val folders: Int = 0) {

    /** Libellé affiché sur la carte du dossier, ex. « 3 notes · 1 dossier ». */
    val label: String
        get() {
            val parts = mutableListOf<String>()
            parts += when (notes) {
                0 -> "aucune note"
                1 -> "1 note"
                else -> "$notes notes"
            }
            if (folders > 0) parts += if (folders == 1) "1 dossier" else "$folders dossiers"
            return parts.joinToString(" · ")
        }
}

object FolderStats {

    /**
     * Compte, pour chaque dossier, les notes et sous-dossiers qu'il contient (récursivement),
     * en un seul parcours de la liste.
     */
    fun countAll(items: List<Item>): Map<String, FolderCount> {
        val childrenByParent = items.groupBy { it.parentId }
        val result = mutableMapOf<String, FolderCount>()

        fun visit(folderId: String, guard: MutableSet<String>): FolderCount {
            result[folderId]?.let { return it }
            if (!guard.add(folderId)) return FolderCount()

            var notes = 0
            var folders = 0
            childrenByParent[folderId].orEmpty().forEach { child ->
                if (child.isNote) {
                    notes++
                } else {
                    folders++
                    val nested = visit(child.id, guard)
                    notes += nested.notes
                    folders += nested.folders
                }
            }
            val count = FolderCount(notes = notes, folders = folders)
            result[folderId] = count
            return count
        }

        items.filter { it.isFolder }.forEach { visit(it.id, mutableSetOf()) }
        return result
    }
}
