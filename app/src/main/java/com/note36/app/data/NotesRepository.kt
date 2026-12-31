package com.note36.app.data

import android.content.Context
import android.util.Log
import java.io.File
import java.io.OutputStream
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.serialization.ExperimentalSerializationApi
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.encodeToStream

/**
 * Stockage local de 36Note.
 *
 * Les données sont conservées dans un unique fichier JSON du stockage privé de l'application
 * (inaccessible aux autres applications). Le contenu des notes protégées y est déjà chiffré.
 */
class NotesRepository(context: Context, private val delaiReessaiMs: Long = 30_000) {

    private val appContext = context.applicationContext
    private val file = File(appContext.filesDir, FILE_NAME)
    private val backupFile = File(appContext.filesDir, "$FILE_NAME.bak")
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    private var saveJob: Job? = null
    private var reessaiJob: Job? = null
    private val writeMutex = Mutex()

    private val _echecEcriture = MutableStateFlow(false)

    /** Vrai tant que les notes affichées n'arrivent pas à s'écrire sur le téléphone. */
    val echecEcriture: StateFlow<Boolean> = _echecEcriture.asStateFlow()

    /** Vrai si un fichier de notes illisible a été mis de côté à ce démarrage. */
    var fichierIllisible = false
        private set

    /** L'état que contient le fichier ; `null` tant qu'on n'en est pas sûr. */
    @Volatile
    private var dejaEcrit: List<Item>? = null

    /** Notes lisibles sans mot de passe dans le fichier enregistré. */
    private var ecritsEnClair: Set<String> = emptySet()

    /** Sérialise les mutations : l'interface et le pont web écrivent depuis des fils différents. */
    private val verrouEcriture = Any()

    val json = Json {
        ignoreUnknownKeys = true
        encodeDefaults = true
        prettyPrint = false
    }

    private val _items = MutableStateFlow<List<Item>>(emptyList())
    val items: StateFlow<List<Item>> = _items.asStateFlow()

    /**
     * Avis de suppression (`suppressions.json`, à côté de `36note.json`) : ce que ce téléphone a
     * supprimé, pour que la synchronisation avec le PC propage la suppression au lieu de recopier
     * l'élément. Voir [Suppressions].
     */
    val suppressions = Suppressions(File(appContext.filesDir, Suppressions.NOM_FICHIER))

    init {
        _items.value = load()
        // Lu dans la copie de secours, il reste à écrire.
        if (file.exists() && !fichierIllisible) dejaEcrit = _items.value
        ecritsEnClair = lisibles(_items.value)
        suppressions.purger()
        // Un arrêt brutal entre l'écriture d'un avis et celle de 36note.json laisse un avis pour
        // un élément encore là : il n'est pas supprimé.
        suppressions.retirer(_items.value.map { it.id })
        purgeExpired()
    }

    // ---------------------------------------------------------------- persistance

    /**
     * Le fichier principal, puis la copie de secours.
     *
     * Un fichier illisible est **mis de côté**, jamais laissé en place : la première écriture le
     * recopierait sur la bonne copie de secours, la deuxième effacerait la dernière trace de notes
     * qu'un fichier seulement tronqué contient encore presque toutes.
     */
    private fun load(): List<Item> {
        // Restes d'écritures interrompues : ils prendraient la place qui manque déjà.
        temporaires().forEach { it.delete() }
        for (source in listOf(file, backupFile)) {
            if (!source.exists()) continue
            try {
                return lireDocument(source)
            } catch (e: Exception) {
                // Une mémoire insuffisante (`Error`) remonte : le fichier, lui, n'y est pour rien.
                Log.e(TAG, "Lecture impossible depuis ${source.name}", e)
                source.renameTo(File(source.parentFile, "${source.name}$MIS_DE_COTE${System.currentTimeMillis()}"))
                fichierIllisible = true
            }
        }
        return emptyList()
    }

    private fun temporaires() = appContext.filesDir.listFiles().orEmpty()
        .filter { it.name.startsWith("36note") && it.name.endsWith(".tmp") }

    /**
     * Écrit l'état **actuel**, lu une fois le tour venu : deux enregistrements rapprochés
     * n'arrivent pas toujours dans l'ordre, et l'ancien état ne doit pas passer après le nouveau.
     */
    @OptIn(ExperimentalSerializationApi::class)
    private suspend fun writeNow(): Boolean = writeMutex.withLock {
        var tmp: File? = null
        try {
            val etat = _items.value
            val document = Note36Document(exportedAt = System.currentTimeMillis(), items = etat)
            // Au fil de l'eau : tout le texte d'un coup remplirait la mémoire avec de très longues notes.
            val ecrire = { sortie: OutputStream ->
                json.encodeToStream(Note36Document.serializer(), document, sortie)
            }
            tmp = File.createTempFile("36note", ".tmp", appContext.filesDir)
            tmp.ecrireSurLeSupport(ecrire)
            if (file.exists()) file.copyTo(backupFile, overwrite = true)
            if (!tmp.renameTo(file)) {
                file.ecrireSurLeSupport(ecrire)
                tmp.delete()
            }
            // La copie de secours est l'état d'avant : ce qui vient d'être protégé s'y lit encore.
            if (etat.any { it.encrypted != null && it.id in ecritsEnClair }) file.copyTo(backupFile, overwrite = true)
            ecritsEnClair = lisibles(etat)
            dejaEcrit = etat
            _echecEcriture.value = false
            true
        } catch (t: Throwable) {
            Log.e(TAG, "Écriture impossible", t)
            tmp?.delete()
            dejaEcrit = null
            _echecEcriture.value = true
            reessayer()
            false
        }
    }

    private fun lisibles(items: List<Item>) = items.filter { it.blocks.isNotEmpty() }.mapTo(HashSet()) { it.id }

    /** Le téléphone est sans doute plein : de la place peut se libérer sans qu'on touche à une note. */
    private fun reessayer() {
        if (reessaiJob?.isActive == true) return
        reessaiJob = scope.launch {
            while (_echecEcriture.value) {
                delay(delaiReessaiMs)
                if (_echecEcriture.value) writeNow()
            }
        }
    }

    /**
     * Écrit tout de suite et attend le résultat : `false` si le téléphone a refusé. Rien n'est
     * réécrit si le fichier contient déjà cet état : chaque synchronisation le demande.
     *
     * Pour qui doit pouvoir **affirmer** que les notes sont enregistrées, comme la synchronisation
     * avec le PC. Jamais depuis le fil de l'écran.
     */
    fun ecrireMaintenant(): Boolean {
        if (_items.value === dejaEcrit) return true
        saveJob?.cancel()
        return runBlocking { writeNow() }
    }

    /**
     * Efface réellement toutes les données, y compris la copie de secours.
     *
     * Un avis de suppression est d'abord écrit pour chaque élément (sinon la synchronisation
     * suivante recopierait tout depuis le PC) ; `suppressions.json`, qui ne contient que des
     * identifiants et des dates, n'est pas effacé.
     */
    fun wipe() {
        saveJob?.cancel()
        synchronized(verrouEcriture) {
            suppressions.noter(_items.value.map { it.id }, Suppressions.ORIGINE_TELEPHONE)
        }
        _items.value = emptyList()
        scope.launch {
            writeMutex.withLock {
                runCatching {
                    file.delete()
                    backupFile.delete()
                    temporaires().forEach { it.delete() }
                    appContext.filesDir.listFiles().orEmpty()
                        .filter { MIS_DE_COTE in it.name }
                        .forEach { it.delete() }
                }
            }
        }
    }

    private fun scheduleSave() {
        saveJob?.cancel()
        saveJob = scope.launch {
            delay(400)
            writeNow()
        }
    }

    /** Force l'écriture immédiate (appelée quand l'application passe en arrière-plan). */
    fun flush() {
        saveJob?.cancel()
        scope.launch { writeNow() }
    }

    // ---------------------------------------------------------------- mutations

    /**
     * Applique une transformation à la liste complète.
     *
     * **Synchronisé** : lire `_items.value`, transformer, puis réécrire n'est pas une opération
     * atomique. Depuis que le pont web écrit depuis ses propres fils pendant que l'interface
     * écrit depuis le sien, deux mutations simultanées partiraient du même état et la seconde
     * effacerait la première — une note modifiée sur le PC disparaîtrait au profit d'une frappe
     * faite sur le téléphone au même instant, sans le moindre message.
     */
    fun update(transform: (List<Item>) -> List<Item>) = synchronized(verrouEcriture) {
        _items.value = transform(_items.value)
        // Un élément revenu (import d'une sauvegarde, synchronisation) n'est plus supprimé.
        if (!suppressions.estVide()) suppressions.retirer(_items.value.map { it.id })
        scheduleSave()
    }

    /**
     * Comme [update], mais [calcul] peut renoncer en rendant `null` : rien n'est alors écrit.
     * Sert aux écritures qui se vérifient sur l'état final, sous le verrou (import, D-028).
     */
    fun updateSi(calcul: (List<Item>) -> List<Item>?): Boolean = synchronized(verrouEcriture) {
        val nouvelle = calcul(_items.value) ?: return false
        update { nouvelle }
        true
    }

    fun upsert(item: Item) = update { list ->
        val index = list.indexOfFirst { it.id == item.id }
        if (index >= 0) list.toMutableList().also { it[index] = item }
        else list + item
    }

    fun updateItem(id: String, transform: (Item) -> Item) = update { list ->
        list.map { if (it.id == id) transform(it).copy(updatedAt = System.currentTimeMillis()) else it }
    }

    fun find(id: String?): Item? = id?.let { key -> _items.value.firstOrNull { it.id == key } }

    fun children(parentId: String?): List<Item> = _items.value.filter { it.parentId == parentId }

    /** Tous les descendants (dossiers et notes) d'un dossier. */
    fun descendants(id: String): List<Item> {
        val all = _items.value
        val result = mutableListOf<Item>()
        val queue = ArrayDeque<String>()
        // Un fichier .36note bricolé à la main pourrait contenir un cycle : on garde une trace
        // des dossiers déjà visités pour ne jamais boucler indéfiniment.
        val visited = mutableSetOf(id)
        queue.add(id)
        while (queue.isNotEmpty()) {
            val current = queue.removeFirst()
            all.filter { it.parentId == current }.forEach {
                if (visited.add(it.id)) {
                    result += it
                    if (it.isFolder) queue.add(it.id)
                }
            }
        }
        return result
    }

    /**
     * Supprime l'élément [id] et ses descendants, et note un avis de suppression pour chacun
     * ([origine] : [Suppressions.ORIGINE_TELEPHONE], [Suppressions.ORIGINE_PONT], ou
     * [Suppressions.ORIGINE_SYNCHRO] pour une suppression reçue du PC, qui ne doit pas lui être
     * renvoyée).
     */
    fun delete(id: String, origine: String = Suppressions.ORIGINE_TELEPHONE) = synchronized(verrouEcriture) {
        val toRemove = descendants(id).map { it.id }.toMutableSet()
        toRemove += id
        retirer(toRemove, origine)
    }

    /**
     * Retire ces éléments, leurs fichiers d'images, et note l'avis de suppression. Sous le verrou.
     *
     * Les images se lisent dans `imageIds`, tenu hors du contenu chiffré : une note protégée et
     * fermée ne livre pas ses blocs. On garde celles qu'un élément restant cite encore : une
     * sauvegarde `.36note` importée deux fois garde les mêmes identifiants d'images.
     */
    private fun retirer(ids: Set<String>, origine: String) {
        val (partis, restants) = _items.value.partition { it.id in ids }
        update { list -> list.filterNot { it.id in ids } }
        suppressions.noter(partis.map { it.id }, origine)
        val images = partis.flatMapTo(HashSet()) { it.imageIds }
        if (images.isEmpty()) return
        images -= restants.flatMapTo(HashSet()) { it.imageIds + idsDesImages(it.blocks) }
        ImageStore.effacer(appContext, images)
    }

    /**
     * Mutation demandée par la synchronisation avec le PC (`/api/sync/appliquer`).
     *
     * [calcul] reçoit la base **sous le verrou d'écriture** — les contrôles d'empreinte et la
     * mutation forment donc un tout, sans fenêtre où l'écran ou le pont écriraient entre les deux —
     * et rend la nouvelle base et les identifiants supprimés. Une seule mutation, un seul
     * enregistrement ; un avis d'origine [Suppressions.ORIGINE_SYNCHRO] par élément supprimé, pour
     * qu'il ne soit pas renvoyé au PC.
     */
    fun appliquerSynchro(calcul: (List<Item>) -> Pair<List<Item>, Set<String>>): Set<String> =
        synchronized(verrouEcriture) {
            var supprimes = emptySet<String>()
            update { base ->
                val (nouvelle, retires) = calcul(base)
                supprimes = retires
                nouvelle
            }
            suppressions.noter(supprimes, Suppressions.ORIGINE_SYNCHRO)
            supprimes
        }

    /** Supprime les notes temporaires arrivées à expiration. Retourne le nombre supprimé. */
    fun purgeExpired(): Int {
        val now = System.currentTimeMillis()
        val expired = _items.value.filter { it.expiresAt != null && it.expiresAt <= now }
        if (expired.isEmpty()) return 0
        val ids = mutableSetOf<String>()
        expired.forEach { item ->
            ids += item.id
            if (item.isFolder) ids += descendants(item.id).map { it.id }
        }
        synchronized(verrouEcriture) { retirer(ids, Suppressions.ORIGINE_EXPIRATION) }
        return expired.size
    }

    companion object {
        private const val TAG = "NotesRepository"
        private const val FILE_NAME = "36note.json"

        /** Suite du nom d'un fichier illisible mis de côté, avant la date. */
        private const val MIS_DE_COTE = ".illisible-"

        private val readerJson = Json { ignoreUnknownKeys = true }

        private fun lireDocument(source: File): List<Item> =
            readerJson.lireAvecInconnus(Note36Document.serializer(), source.readText()).items

        /** On tente le fichier principal puis, en cas de corruption, la copie de secours. */
        private fun decode(vararg sources: File): List<Item> {
            sources.filter { it.exists() }.forEach { source ->
                try {
                    return lireDocument(source)
                } catch (t: Throwable) {
                    Log.e(TAG, "Lecture impossible depuis ${source.name}", t)
                }
            }
            return emptyList()
        }

        /**
         * Lecture seule des éléments enregistrés, sans créer de dépôt.
         *
         * Instancier un [NotesRepository] déclenche une purge et une écriture différée :
         * inutile et risqué depuis un receveur de diffusion, dont le processus peut être
         * arrêté avant la fin de l'écriture.
         */
        fun readItems(context: Context): List<Item> {
            val dir = context.applicationContext.filesDir
            return decode(File(dir, FILE_NAME), File(dir, "$FILE_NAME.bak"))
        }
    }
}
