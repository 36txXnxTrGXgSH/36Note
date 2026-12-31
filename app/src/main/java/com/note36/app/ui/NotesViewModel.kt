package com.note36.app.ui

import android.app.Application
import android.net.Uri
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import com.note36.app.Note36App
import com.note36.app.data.Block
import com.note36.app.data.BlockType
import com.note36.app.data.Coffres
import com.note36.app.data.Crypto
import com.note36.app.data.FolderCount
import com.note36.app.data.FolderStats
import com.note36.app.data.ImageStore
import com.note36.app.data.Item
import com.note36.app.data.ItemType
import com.note36.app.data.LockInfo
import com.note36.app.data.SortMode
import com.note36.app.data.ThemeMode
import com.note36.app.data.debut
import com.note36.app.data.titreBorne
import com.note36.app.data.exchange.DocumentMerge
import com.note36.app.data.exchange.Exporter
import com.note36.app.data.exchange.HtmlSupport
import com.note36.app.data.exchange.ImagesRecues
import com.note36.app.data.idsDesImages
import com.note36.app.data.exchange.ImportRouter
import com.note36.app.data.exchange.MergeStrategy
import com.note36.app.util.ExpiryNotifier
import java.io.OutputStream
import javax.crypto.SecretKey
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import kotlinx.serialization.builtins.ListSerializer

/** Import en attente d'une décision de l'utilisateur. */
const val PENDING_IMPORT = -1

/** Import refusé en entier (coffre fermé, D-028) : [NotesViewModel.importMessage] dit pourquoi. */
const val IMPORT_REFUSE = -2

/** Rien à changer : tout ce que contient le fichier est déjà là. */
const val DEJA_A_JOUR = -3

/** Notes déjà là, mais des photos manquaient : elles viennent d'être remises. */
const val PHOTOS_REMISES = -4

/** Ce qu'il faut dire d'un import, ou `null` si une boîte de dialogue s'en charge déjà. */
fun messageImport(compte: Int): String? = when {
    compte == PENDING_IMPORT || compte == IMPORT_REFUSE -> null
    compte == DEJA_A_JOUR -> "Vos notes étaient déjà à jour : rien n'a été modifié."
    compte == PHOTOS_REMISES -> "Vos notes étaient déjà à jour. Les photos qui manquaient ont été remises."
    compte == 1 -> "1 élément ajouté ou mis à jour."
    compte > 1 -> "$compte éléments ajoutés ou mis à jour."
    else -> "Import impossible : fichier illisible ou dossier verrouillé."
}

/** Résultat d'un déplacement d'élément. */
enum class MoveResult {
    OK,
    SAME_PLACE,
    NOT_FOUND,
    INVALID_TARGET,
    LOCKED_SOURCE,
    LOCKED_TARGET,
    ILLISIBLE;

    val message: String
        get() = when (this) {
            OK -> "Élément déplacé"
            SAME_PLACE -> "L'élément est déjà dans ce dossier"
            NOT_FOUND -> "Élément introuvable"
            INVALID_TARGET -> "Destination impossible (un dossier ne peut pas entrer dans lui-même)"
            LOCKED_SOURCE -> "Déverrouillez d'abord le dossier d'origine"
            LOCKED_TARGET -> "Déverrouillez d'abord le dossier de destination"
            ILLISIBLE -> "Une note protégée est illisible avec cette version : rien n'a été déplacé"
        }
}

/** État global de l'application : navigation, verrous ouverts, opérations sur les éléments. */
class NotesViewModel(application: Application) : AndroidViewModel(application) {

    private val app = application as Note36App
    private val repo = app.repository
    private val settings = app.settings
    private val access = app.access
    private val json = repo.json
    private val blockListSerializer = ListSerializer(Block.serializer())

    /** Fil d'exécution des traitements lourds (analyse d'import, fusion, chiffrement). */
    internal var computeDispatcher: CoroutineDispatcher = Dispatchers.Default

    val items: StateFlow<List<Item>> = repo.items
    val themeMode: StateFlow<ThemeMode> = settings.themeMode
    val dynamicColor: StateFlow<Boolean> = settings.dynamicColor
    val gridView: StateFlow<Boolean> = settings.gridView
    val immediateRelock: StateFlow<Boolean> = settings.immediateRelock
    val sortMode: StateFlow<SortMode> = settings.sortMode
    val blinkTemporary: StateFlow<Boolean> = settings.blinkTemporary
    val notifyBeforeExpiry: StateFlow<Boolean> = settings.notifyBeforeExpiry

    /** Le pont web a-t-il le droit d'écrire, ou seulement de lire ? */
    val webEdit: StateFlow<Boolean> = settings.webEdit

    /** La synchronisation avec 36Note pour Windows répond-elle au-delà du câble USB (D-004) ? */
    val syncReseau: StateFlow<Boolean> = settings.syncReseau
    val apercuLiens: StateFlow<Boolean> = settings.apercuLiens
    val wordMono: StateFlow<Boolean> = settings.wordMono
    val wordNuit: StateFlow<Boolean?> = settings.wordNuit
    fun setWordMono(actif: Boolean) = settings.setWordMono(actif)
    fun setWordNuit(nuit: Boolean?) = settings.setWordNuit(nuit)

    fun setApercuLiens(enabled: Boolean) = settings.setApercuLiens(enabled)

    // ------------------------------------------------------------------ navigation

    var currentFolderId by mutableStateOf<String?>(null)
        private set
    var openNoteId by mutableStateOf<String?>(null)
        private set
    var showSettings by mutableStateOf(false)
    var query by mutableStateOf("")

    fun openFolder(id: String?) {
        currentFolderId = id
        query = ""
        if (id != null) markOpened(id)
        enforceAutoRelock()
    }

    fun openNote(id: String) {
        openNoteId = id
        markOpened(id)
    }

    /** Mémorise la consultation, utilisée par le tri « récent d'abord ». */
    private fun markOpened(id: String) {
        val now = System.currentTimeMillis()
        repo.update { list ->
            list.map { if (it.id == id) it.copy(openedAt = now) else it }
        }
    }

    fun closeNote() {
        val fermee = openNoteId
        openNoteId = null
        flushPendingEncrypt()
        // Avant le reverrouillage : une note protégée doit encore être lisible pour son ménage.
        fermee?.let { menageImages(it) }
        repo.flush()
        enforceAutoRelock()
    }

    /**
     * Images vues dans chaque note pendant qu'on l'éditait sur ce téléphone (1.27).
     *
     * Retirer une image (bloc, cellule de tableau, ligne ou colonne supprimée) n'efface plus son
     * fichier sur-le-champ : l'annulation doit pouvoir la rendre. Le ménage se fait à la fermeture
     * de la note ([menageImages]) : les images vues ici et que la note ne cite plus.
     */
    private val imagesVues = mutableMapOf<String, MutableSet<String>>()

    /**
     * Efface les fichiers des images vues pendant l'édition de [noteId] que la note ne cite plus.
     * Rien si la note est illisible (verrouillée) : mieux vaut un fichier orphelin qu'une image
     * effacée à tort (voir `ImageStore.effacer`).
     */
    private fun menageImages(noteId: String) {
        val vues = imagesVues.remove(noteId) ?: return
        val item = repo.find(noteId) ?: return
        val blocs = access.blocksOf(item) ?: return
        var orphelines = vues - ImageStore.referencees(blocs).toSet() - item.imageIds.toSet()
        if (orphelines.isEmpty()) return
        // Et jamais une image qu'un autre élément cite encore (imageIds, en clair même pour une
        // note protégée et verrouillée, et les blocs en clair) : un fichier orphelin de trop ne
        // coûte rien, une image effacée à tort est perdue.
        orphelines = orphelines - repo.items.value.flatMap { it.imageIds + com.note36.app.data.idsDesImages(it.blocks) }.toSet()
        if (orphelines.isNotEmpty()) ImageStore.effacer(getApplication(), orphelines)
    }

    /** Remonte d'un niveau. Retourne false s'il n'y a plus de niveau au-dessus. */
    fun navigateUp(): Boolean {
        if (openNoteId != null) {
            closeNote()
            return true
        }
        if (showSettings) {
            showSettings = false
            return true
        }
        val current = repo.find(currentFolderId) ?: return false
        currentFolderId = current.parentId
        enforceAutoRelock()
        return true
    }

    // ------------------------------------------------------------------ verrous

    /**
     * Ids déverrouillés pour la session en cours (état observable par Compose).
     *
     * Ce n'est qu'un reflet de [NoteAccess] : la source de vérité est portée par l'application,
     * parce que le pont web lit les mêmes notes depuis un service. La copie est recalculée
     * **de façon synchrone** après chaque changement — observer un flux ferait arriver la
     * nouvelle valeur un tour de boucle trop tard, et un test lisant juste après un
     * déverrouillage verrait encore l'ancien état.
     *
     * Le flux est **aussi** observé : le pont web et la synchronisation ferment des coffres sans
     * passer par cet écran. Il les croirait ouverts, montrerait des notes vides, et ce qu'on y
     * taperait serait refusé sans un mot.
     */
    var unlockedIds by mutableStateOf(access.unlockedIds)
        private set

    init {
        viewModelScope.launch { access.unlockedIdsFlow.collect { syncUnlocked() } }
    }

    /** Recopie l'état des verrous depuis l'application vers l'état observable par Compose. */
    private fun syncUnlocked() {
        unlockedIds = access.unlockedIds
    }

    fun isLocked(item: Item): Boolean {
        val owner = item.lockOwnerId ?: return false
        return owner !in unlockedIds
    }

    /** Contenu de la note, ou null si elle est protégée et verrouillée. */
    fun blocksOf(item: Item): List<Block>? = access.blocksOf(item)

    private fun encodeBlocks(key: SecretKey, blocks: List<Block>): String =
        access.encodeBlocks(key, blocks)

    /**
     * Reverrouille les éléments réglés en « verrouillage immédiat » dès qu'on quitte
     * la note ou le dossier concerné.
     */
    private fun enforceAutoRelock() {
        if (unlockedIds.isEmpty()) return
        val globalImmediate = settings.immediateRelock.value
        unlockedIds.toList().forEach { ownerId ->
            val lock = repo.find(ownerId)?.lock ?: return@forEach
            if ((globalImmediate || lock.autoRelock) && !isContextInside(ownerId)) relock(ownerId)
        }
    }

    /** Vrai si la note ouverte ou le dossier courant dépend encore de ce verrou. */
    private fun isContextInside(ownerId: String): Boolean {
        repo.find(openNoteId)?.let { note ->
            if (note.id == ownerId || note.lockOwnerId == ownerId) return true
        }
        var cursor = repo.find(currentFolderId)
        while (cursor != null) {
            if (cursor.id == ownerId || cursor.lockOwnerId == ownerId) return true
            cursor = repo.find(cursor.parentId)
        }
        return false
    }

    /** Change le mode de reverrouillage d'un élément protégé. */
    fun setAutoRelock(id: String, autoRelock: Boolean) {
        repo.updateItem(id) { item ->
            val lock = item.lock ?: return@updateItem item
            item.copy(lock = lock.copy(autoRelock = autoRelock))
        }
    }

    /**
     * Protège un élément (note ou dossier entier) par un mot de passe.
     *
     * La clé se calcule hors du fil d'affichage : c'est volontairement lent, l'écran se figerait
     * près d'une seconde. Si 36Note est quittée pendant ce temps, l'élément est protégé et refermé.
     */
    suspend fun setLock(id: String, password: String, autoRelock: Boolean = false): Boolean {
        if (repo.find(id)?.lockOwnerId != null) return false
        val fermetures = access.fermetures
        val (baseInfo, key) = withContext(computeDispatcher) { Crypto.createLock(password) }
        // Relu : l'élément a pu changer pendant le calcul (pont web).
        val item = repo.find(id) ?: return false
        if (item.lockOwnerId != null) return false
        flushPendingEncrypt()
        val info = baseInfo.copy(autoRelock = autoRelock)

        access.open(id, key)
        syncUnlocked()

        repo.update { list ->
            // Les éléments déjà protégés par leur propre mot de passe (et tout ce qu'ils contiennent)
            // sont laissés intacts : les rechiffrer détruirait leur contenu.
            val targetIds = if (item.isFolder) {
                repo.descendants(id).filter { it.lockOwnerId == null }.map { it.id }.toSet()
            } else {
                emptySet()
            }
            list.map { current ->
                when {
                    current.id == id -> when {
                        current.isNote -> {
                            access.cache(current.id, current.blocks)
                            current.copy(
                                lock = info,
                                lockOwnerId = id,
                                blocks = emptyList(),
                                encrypted = encodeBlocks(key, current.blocks)
                            )
                        }

                        else -> current.copy(lock = info, lockOwnerId = id)
                    }

                    current.id in targetIds -> when {
                        current.isNote -> {
                            access.cache(current.id, current.blocks)
                            current.copy(
                                lockOwnerId = id,
                                blocks = emptyList(),
                                encrypted = encodeBlocks(key, current.blocks)
                            )
                        }

                        else -> current.copy(lockOwnerId = id)
                    }

                    else -> current
                }
            }
        }
        if (access.fermetures != fermetures) relock(id)
        return true
    }

    /**
     * Vérifie le mot de passe et ouvre l'accès pour la session. Le calcul se fait hors du fil
     * d'affichage, comme dans [setLock].
     *
     * `null` : tout a été refermé pendant le calcul (36Note quittée). Ouvrir maintenant laisserait
     * le contenu lisible sans que personne soit devant.
     */
    suspend fun unlock(id: String, password: String): Boolean? {
        val lock = repo.find(id)?.lock ?: return false
        val fermetures = access.fermetures
        val key = withContext(computeDispatcher) { Crypto.verify(lock, password) } ?: return false
        if (access.fermetures != fermetures) return null
        if (repo.find(id)?.lock?.check != lock.check) return false // mot de passe changé entre-temps
        access.open(id, key)
        syncUnlocked()
        return true
    }

    /** Ouvre l'accès à partir d'une clé restituée par la biométrie. */
    fun unlockWithKeyBytes(id: String, keyBytes: ByteArray): Boolean {
        val lock = repo.find(id)?.lock ?: return false
        val key = Crypto.verifyKeyBytes(lock, keyBytes) ?: return false
        access.open(id, key)
        syncUnlocked()
        return true
    }

    fun relock(id: String) {
        // La clé disparaît juste après : ce qui reste à chiffrer doit l'être maintenant.
        access.close(id)
        syncUnlocked()
    }

    fun relockAll(resetNavigation: Boolean = true) {
        val ouvert = access.closeAll()
        syncUnlocked()
        if (!ouvert) return
        if (resetNavigation) {
            openNoteId = null
            currentFolderId = null
        }
    }

    /** Le dossier protégé dont [id] dépendrait encore sans son propre mot de passe, s'il y en a un. */
    fun protectionAuDessus(id: String): Item? = repo.find(inheritedOwner(repo.find(id)?.parentId))

    /**
     * Le dossier dont [item] tient sa protection, s'il n'a pas la sienne. Retirer celle-ci mettrait en
     * clair tout ce que ce dossier contient : cela ne se propose que sur le dossier lui-même.
     */
    fun protegePar(item: Item): Item? = item.lockOwnerId?.takeIf { it != item.id }?.let { repo.find(it) }

    /**
     * Retire la protection : le contenu redevient lisible en clair, **sauf** dans un dossier
     * lui-même protégé, dont il prend alors la protection. `false`, sans rien changer, si ce
     * dossier est fermé ou si une des notes est illisible : la retirer effacerait son contenu.
     */
    fun removeLock(id: String): Boolean {
        if (!access.hasKey(id)) return false
        flushPendingEncrypt()
        var liberes = emptyList<String>()
        val retiree = repo.updateSi { list ->
            val dessus = protectionAuDessus(id)?.id
            val cleDessus = dessus?.let { access.keyOf(it) }
            if (dessus != null && cleDessus == null) return@updateSi null
            val owned = list.filter { it.lockOwnerId == id }
            if (owned.any { it.encrypted != null && blocksOf(it) == null }) return@updateSi null
            liberes = owned.map { it.id }
            list.map { current ->
                if (current.lockOwnerId != id) return@map current
                val blocs = blocksOf(current) ?: current.blocks
                if (cleDessus != null && current.isNote) current.copy(
                    lock = null,
                    lockOwnerId = dessus,
                    encrypted = encodeBlocks(cleDessus, blocs),
                    blocks = emptyList()
                ) else current.copy(lock = null, lockOwnerId = dessus, encrypted = null, blocks = blocs)
            }
        }
        if (!retiree) return false
        access.dropKey(id, liberes)
        syncUnlocked()
        return true
    }

    /** Pourquoi [removeLock] a refusé, et quoi faire. */
    fun raisonDuRefus(id: String): String {
        val dessus = protectionAuDessus(id)
        return when {
            !access.hasKey(id) -> "Déverrouillez d'abord l'élément"
            dessus != null && !access.hasKey(dessus.id) ->
                "Ouvrez d'abord le dossier protégé « ${dessus.title.ifBlank { "Sans titre" }} », qui contient cet élément"
            else -> "Protection gardée : 36Note ne sait pas lire tout ce contenu, la retirer l'effacerait"
        }
    }

    fun rawKeyOf(id: String): ByteArray? = access.rawKeyOf(id)

    fun biometricPayload(id: String): String? = repo.find(id)?.lock?.biometric

    fun saveBiometricPayload(id: String, payload: String) {
        repo.updateItem(id) { item ->
            val lock: LockInfo = item.lock ?: return@updateItem item
            item.copy(lock = lock.copy(biometric = payload))
        }
    }

    fun clearBiometricPayload(id: String) {
        repo.updateItem(id) { item ->
            val lock: LockInfo = item.lock ?: return@updateItem item
            item.copy(lock = lock.copy(biometric = null))
        }
    }

    // ------------------------------------------------------------------ création / édition

    private fun inheritedOwner(parentId: String?): String? = repo.find(parentId)?.lockOwnerId

    /** Vrai si le dossier de destination est protégé et non déverrouillé pour cette session. */
    private fun parentIsLocked(parentId: String?): Boolean {
        val owner = inheritedOwner(parentId) ?: return false
        return !access.hasKey(owner)
    }

    /** Retourne l'id créé, ou null si le dossier parent est verrouillé. */
    fun createFolder(parentId: String?, title: String, colorIndex: Int = 0, expiresAt: Long? = null): String? {
        @Suppress("NAME_SHADOWING")
        val parentId = existingFolderOrRoot(parentId)
        if (parentIsLocked(parentId)) return null
        val now = System.currentTimeMillis()
        val item = Item(
            parentId = parentId,
            type = ItemType.FOLDER,
            title = titreBorne(title).ifBlank { "Nouveau dossier" },
            colorIndex = colorIndex,
            createdAt = now,
            updatedAt = now,
            expiresAt = expiresAt,
            lockOwnerId = inheritedOwner(parentId)
        )
        repo.upsert(item)
        return item.id
    }

    /** Retourne l'id créé, ou null si le dossier parent est verrouillé. */
    fun createNote(parentId: String?, title: String, colorIndex: Int = 0, expiresAt: Long? = null): String? {
        @Suppress("NAME_SHADOWING")
        val parentId = existingFolderOrRoot(parentId)
        if (parentIsLocked(parentId)) return null
        val now = System.currentTimeMillis()
        val owner = inheritedOwner(parentId)
        val starter = listOf(Block(type = BlockType.TEXT, text = ""))
        var item = Item(
            parentId = parentId,
            type = ItemType.NOTE,
            title = titreBorne(title).ifBlank { "Nouvelle note" },
            colorIndex = colorIndex,
            createdAt = now,
            updatedAt = now,
            expiresAt = expiresAt,
            blocks = starter,
            lockOwnerId = owner
        )
        val key = owner?.let { access.keyOf(it) }
        if (owner != null && key != null) {
            access.cache(item.id, starter)
            item = item.copy(blocks = emptyList(), encrypted = encodeBlocks(key, starter))
        }
        repo.upsert(item)
        return item.id
    }

    fun rename(id: String, title: String) = repo.updateItem(id) { it.copy(title = titreBorne(title)) }

    fun setColor(id: String, colorIndex: Int) = repo.updateItem(id) { it.copy(colorIndex = colorIndex) }

    fun setExpiry(id: String, expiresAt: Long?) {
        repo.updateItem(id) { it.copy(expiresAt = expiresAt) }
        rescheduleExpiryReminders()
    }

    fun togglePinned(id: String) = repo.updateItem(id) { it.copy(pinned = !it.pinned) }

    fun delete(id: String) {
        flushPendingEncrypt()
        if (openNoteId == id) openNoteId = null
        // Les rappels programmés doivent partir avec la note, sinon l'alerte
        // arriverait pour un élément qui n'existe plus.
        repo.find(id)?.let { ExpiryNotifier.cancel(getApplication(), it) }
        ExpiryNotifier.cancelAll(getApplication(), repo.descendants(id))
        access.forget(listOf(id) + repo.descendants(id).map { it.id })
        syncUnlocked()
        repo.delete(id)
    }

    /**
     * Minuterie du chiffrement différé.
     *
     * Le contenu en attente, lui, est détenu par [NoteAccess] : le pont web enregistre les mêmes
     * notes, et deux files d'attente séparées se seraient écrasées l'une l'autre. Il ne reste
     * ici que la minuterie, parce qu'elle seule dépend de la durée de vie de l'écran.
     */
    private var pendingEncryptJob: Job? = null

    fun updateBlocks(noteId: String, blocks: List<Block>) {
        // Images d'avant et d'après : celles qui partent seront effacées à la fermeture.
        val vues = imagesVues.getOrPut(noteId) { mutableSetOf() }
        repo.find(noteId)?.let { item -> access.blocksOf(item)?.let { vues += ImageStore.referencees(it) } }
        vues += ImageStore.referencees(blocks)
        // Sérialiser puis chiffrer toute la note à chaque frappe coûte cher sur une note longue :
        // on regroupe les frappes rapprochées. Le cache en clair reste la source affichée, et
        // tout point de sortie (fermeture, verrouillage, déplacement…) force l'écriture avant
        // d'agir. `stageBlocks` renvoie false pour une note en clair — déjà écrite — comme pour
        // une note verrouillée, qu'il ne faut surtout pas toucher.
        if (!access.stageBlocks(noteId, blocks)) return
        pendingEncryptJob?.cancel()
        pendingEncryptJob = viewModelScope.launch {
            delay(ENCRYPT_DEBOUNCE_MS)
            access.flushPendingEncrypt()
        }
    }

    /**
     * Écrit sans attendre le chiffrement mis en attente. Sans effet s'il n'y en a pas.
     *
     * La minuterie est annulée en même temps : une minuterie qu'on laisse courir après avoir
     * invalidé son objet est un bogue en attente.
     */
    private fun flushPendingEncrypt() {
        pendingEncryptJob?.cancel()
        pendingEncryptJob = null
        access.flushPendingEncrypt()
    }

    /**
     * Déplace un élément (note ou dossier avec tout son contenu) vers un autre dossier.
     *
     * Le chiffrement est recalculé : ce qui sort d'un dossier protégé redevient lisible,
     * ce qui entre dans un dossier protégé est chiffré avec la clé de ce dossier.
     * Un élément qui porte son propre mot de passe conserve sa protection.
     */
    fun moveItem(id: String, targetParentId: String?): MoveResult {
        // Le re-chiffrement qui suit part du contenu enregistré : rien ne doit rester en attente.
        flushPendingEncrypt()
        val item = repo.find(id) ?: return MoveResult.NOT_FOUND
        if (id == targetParentId) return MoveResult.INVALID_TARGET
        if (item.parentId == targetParentId) return MoveResult.SAME_PLACE

        val target = repo.find(targetParentId)
        if (targetParentId != null) {
            if (target == null || !target.isFolder) return MoveResult.INVALID_TARGET
            if (repo.descendants(id).any { it.id == targetParentId }) return MoveResult.INVALID_TARGET
        }

        // Verrou hérité d'un dossier parent (un verrou propre à l'élément est conservé tel quel).
        val sourceOwner = item.lockOwnerId?.takeIf { it != id }
        if (sourceOwner != null && !access.hasKey(sourceOwner)) return MoveResult.LOCKED_SOURCE
        // Un élément protégé par son propre mot de passe ne doit pas pouvoir sortir
        // d'un dossier protégé encore verrouillé.
        if (parentIsLocked(item.parentId)) return MoveResult.LOCKED_SOURCE

        val targetOwner = target?.lockOwnerId
        if (targetOwner != null && !access.hasKey(targetOwner)) return MoveResult.LOCKED_TARGET

        if (sourceOwner == targetOwner) {
            repo.updateItem(id) { it.copy(parentId = targetParentId) }
            return MoveResult.OK
        }

        val targetKey = targetOwner?.let { access.keyOf(it) }
        if (targetOwner != null && targetKey == null) return MoveResult.LOCKED_TARGET

        val deplace = repo.updateSi { list ->
            val moved = (listOf(item) + repo.descendants(id)).filter { it.lockOwnerId == sourceOwner }
            val movedIds = moved.map { it.id }.toSet()

            // Contenu en clair avant re-chiffrement (nécessite la clé source, déjà vérifiée). Une
            // note illisible arrête tout : la déplacer remplacerait son contenu par du vide.
            val plain = moved.filter { it.isNote }
                .associate { it.id to (blocksOf(repo.find(it.id) ?: it) ?: return@updateSi null) }

            list.map { current ->
                when {
                    // Élément protégé par son propre mot de passe : rien à re-chiffrer,
                    // seul son emplacement change.
                    current.id !in movedIds ->
                        if (current.id == id) current.copy(parentId = targetParentId) else current

                    current.isNote -> {
                        val blocks = plain[current.id].orEmpty()
                        access.cache(current.id, blocks)
                        if (targetOwner != null && targetKey != null) {
                            current.copy(
                                parentId = if (current.id == id) targetParentId else current.parentId,
                                lockOwnerId = targetOwner,
                                blocks = emptyList(),
                                encrypted = encodeBlocks(targetKey, blocks)
                            )
                        } else {
                            current.copy(
                                parentId = if (current.id == id) targetParentId else current.parentId,
                                lockOwnerId = null,
                                blocks = blocks,
                                encrypted = null
                            )
                        }
                    }

                    else -> current.copy(
                        parentId = if (current.id == id) targetParentId else current.parentId,
                        lockOwnerId = targetOwner
                    )
                }
            }
        }
        return if (deplace) MoveResult.OK else MoveResult.ILLISIBLE
    }

    /** Dossiers présentés à plat avec leur profondeur, pour le sélecteur de destination. */
    fun folderTree(excludeSubtreeOf: String? = null): List<Pair<Item, Int>> {
        val all = repo.items.value
        val excluded = excludeSubtreeOf?.let { id ->
            (repo.descendants(id).map { it.id } + id).toSet()
        }.orEmpty()

        val result = mutableListOf<Pair<Item, Int>>()
        fun walk(parentId: String?, depth: Int) {
            all.asSequence()
                .filter { it.isFolder && it.parentId == parentId && it.id !in excluded }
                .sortedBy { it.title.lowercase() }
                .forEach { folder ->
                    result += folder to depth
                    walk(folder.id, depth + 1)
                }
        }
        walk(null, 0)
        return result
    }

    // ------------------------------------------------------------------ divers

    fun purgeExpired() {
        if (repo.purgeExpired() > 0) rescheduleExpiryReminders()
    }

    fun flush() {
        flushPendingEncrypt()
        repo.flush()
    }

    fun find(id: String?): Item? = repo.find(id)

    fun descendants(id: String): List<Item> = repo.descendants(id)

    fun setThemeMode(mode: ThemeMode) = settings.setThemeMode(mode)

    fun setDynamicColor(enabled: Boolean) = settings.setDynamicColor(enabled)

    fun setGridView(enabled: Boolean) = settings.setGridView(enabled)

    fun setSortMode(mode: SortMode) {
        // Le classement manuel n'est initialisé qu'au premier passage : le refaire
        // écraserait l'ordre patiemment construit à coups de flèches.
        if (mode == SortMode.MANUAL && settings.sortMode.value != SortMode.MANUAL) {
            initializeManualOrder()
        }
        settings.setSortMode(mode)
    }

    fun setBlinkTemporary(enabled: Boolean) = settings.setBlinkTemporary(enabled)

    fun setNotifyBeforeExpiry(enabled: Boolean) {
        settings.setNotifyBeforeExpiry(enabled)
        rescheduleExpiryReminders()
    }

    fun rescheduleExpiryReminders() {
        ExpiryNotifier.reschedule(
            context = getApplication(),
            items = repo.items.value,
            enabled = settings.notifyBeforeExpiry.value
        )
    }

    // ------------------------------------------------------------------ tri et classement

    /**
     * Ordre d'affichage : les dossiers passent toujours avant les notes, les éléments
     * épinglés en tête de leur groupe, puis le critère choisi dans les réglages.
     */
    fun sorted(items: List<Item>, mode: SortMode = settings.sortMode.value): List<Item> {
        val comparator = when (mode) {
            SortMode.RECENT -> compareByDescending<Item> { it.lastActivity }
            SortMode.OLDEST -> compareBy { it.lastActivity }
            SortMode.NAME -> compareBy { it.title.lowercase() }
            SortMode.MANUAL -> compareBy<Item> { it.position }.thenBy { it.title.lowercase() }
        }
        return items.sortedWith(
            compareByDescending<Item> { it.isFolder }
                .thenByDescending { it.pinned }
                .then(comparator)
        )
    }

    /** Donne un rang initial à chaque élément lors du passage au classement manuel. */
    private fun initializeManualOrder() {
        val ranked = mutableMapOf<String, Int>()
        repo.items.value.groupBy { it.parentId to it.isFolder }.forEach { (_, group) ->
            sorted(group, SortMode.RECENT).forEachIndexed { index, item -> ranked[item.id] = index }
        }
        repo.update { list -> list.map { item -> ranked[item.id]?.let { item.copy(position = it) } ?: item } }
    }

    /**
     * Enregistre l'ordre choisi au doigt : les identifiants sont donnés dans l'ordre voulu,
     * les dossiers et les notes gardant leurs groupes respectifs.
     */
    fun applyManualOrder(orderedIds: List<String>) {
        if (orderedIds.isEmpty()) return
        val byId = repo.items.value.associateBy { it.id }
        val positions = mutableMapOf<String, Int>()

        orderedIds.mapNotNull { byId[it] }
            .groupBy { it.parentId to it.isFolder }
            .forEach { (_, group) ->
                group.forEachIndexed { index, item -> positions[item.id] = index }
            }

        repo.update { list ->
            list.map { current -> positions[current.id]?.let { current.copy(position = it) } ?: current }
        }
    }

    /**
     * Réglage global : tout élément protégé se referme dès qu'on le quitte.
     * L'activer referme immédiatement ce qui n'est plus consulté.
     */
    fun setWebEdit(enabled: Boolean) = settings.setWebEdit(enabled)

    fun setSyncReseau(enabled: Boolean) = settings.setSyncReseau(enabled)

    fun setImmediateRelock(enabled: Boolean) {
        settings.setImmediateRelock(enabled)
        if (enabled) enforceAutoRelock()
    }

    /** Aperçu textuel affiché sur la carte d'une note. */
    fun preview(item: Item): String {
        if (isLocked(item)) return "🔒 Contenu protégé"
        val blocks = blocksOf(item) ?: return "🔒 Contenu protégé"
        return blocks.firstNotNullOfOrNull { block ->
            when (block.type) {
                BlockType.TABLE -> block.table?.rows?.firstOrNull()
                    ?.filter { it.isNotBlank() }
                    ?.joinToString(" · ")
                    ?.ifBlank { null }

                else -> block.text.trim().ifBlank { null }
            }
        }?.replace("\n", " ")?.debut(120).orEmpty()
    }

    /** Supprime toutes les notes et tous les dossiers. */
    fun deleteEverything() {
        pendingEncryptJob?.cancel()
        access.discardPending()
        ExpiryNotifier.cancelAll(getApplication(), repo.items.value)
        openNoteId = null
        currentFolderId = null
        access.closeAll()
        syncUnlocked()
        ImageStore.toutEffacer(getApplication())
        repo.wipe()
    }

    /**
     * Importe un contenu reçu : fichier `.36note` complet, ou texte / Markdown
     * transformé en une nouvelle note. Retourne le nombre d'éléments ajoutés.
     */
    suspend fun importContent(
        content: String,
        suggestedTitle: String? = null,
        targetFolderId: String? = currentFolderId
    ): Int {
        // L'analyse (HTML, Word, Markdown) peut être longue : jamais sur le fil d'affichage.
        val outcome = withContext(computeDispatcher) {
            ImportRouter.routeText(content, suggestedTitle, null)
        }
        return applyRoutedImport(outcome, suggestedTitle, targetFolderId)
    }

    /** Import d'un fichier (sauvegarde `.36note`, Word .docx, HTML, .mht, Markdown). */
    suspend fun importUri(
        uri: Uri,
        fileName: String? = null,
        targetFolderId: String? = currentFolderId
    ): Int {
        val outcome = lireFichier(uri, fileName)
        val cleanName = fileName?.substringBeforeLast('.')?.takeIf { it.isNotBlank() }
        return applyRoutedImport(outcome, cleanName, targetFolderId)
    }

    /** Lit un fichier reçu sans rien importer : sert aussi à proposer une sélection. */
    suspend fun lireFichier(uri: Uri, fileName: String? = null): ImportRouter.Outcome {
        val outcome = withContext(computeDispatcher) { ImportRouter.routeUri(getApplication(), uri, fileName) }
        if (outcome is ImportRouter.Outcome.TropGros) {
            importMessage = "Ce fichier est trop gros pour être lu par 36Note : rien n'a été importé."
        }
        return outcome
    }

    /**
     * Choisit où atterrit le contenu importé.
     *
     * Une sauvegarde `.36note` porte sa propre arborescence : elle se fusionne toujours depuis
     * la racine, sinon elle recréerait une copie complète de la base à chaque import lancé
     * depuis un dossier. Un document isolé (Markdown, CSV, Word…) rejoint le dossier ouvert.
     */
    private suspend fun applyRoutedImport(
        outcome: ImportRouter.Outcome,
        suggestedTitle: String?,
        targetFolderId: String?
    ): Int = finir((outcome as? ImportRouter.Outcome.Document)?.images) {
        placerImport(outcome, suggestedTitle, targetFolderId)
    }

    /** Le fichier reçu s'efface dès que l'import est terminé, sauf s'il attend un choix. */
    private suspend fun finir(images: ImagesRecues?, importer: suspend () -> Int): Int {
        var enAttente = false
        try {
            return importer().also { enAttente = it == PENDING_IMPORT }
        } finally {
            if (!enAttente) images?.oublier()
        }
    }

    private suspend fun placerImport(
        outcome: ImportRouter.Outcome,
        suggestedTitle: String?,
        targetFolderId: String?
    ): Int {
        val openFolder = existingFolderOrRoot(targetFolderId)

        val destination = when {
            outcome !is ImportRouter.Outcome.Document -> openFolder

            // Une note partagée seule n'apporte pas d'arborescence : elle rejoint
            // le dossier ouvert, et s'y fusionne avec la version qui s'y trouve déjà.
            outcome.items.none { it.isFolder } && outcome.items.count { it.parentId == null } == 1 ->
                openFolder

            // Une vraie sauvegarde porte ses propres chemins : elle se fusionne depuis l'accueil.
            else -> null
        }

        if (destination == null && openFolder != null && inheritedOwner(openFolder) != null) {
            // Refuser plutôt que de déposer en clair, à la racine, ce que l'utilisateur
            // croyait ranger dans un dossier protégé.
            importMessage = "Une sauvegarde se fusionne depuis l'accueil : " +
                "quittez le dossier protégé avant de l'importer."
            return IMPORT_REFUSE
        }

        if (parentIsLocked(destination)) return 0
        return applyImport(outcome, suggestedTitle, destination)
    }

    /**
     * Le dossier demandé s'il existe encore, sinon la racine (null). Supprimé depuis le PC ou arrivé
     * à échéance pendant qu'il était ouvert, il rangerait la note là où aucun écran ne la montre.
     */
    private fun existingFolderOrRoot(targetFolderId: String?): String? =
        targetFolderId?.takeIf { repo.find(it)?.isFolder == true }

    private suspend fun applyImport(
        outcome: ImportRouter.Outcome,
        suggestedTitle: String?,
        destination: String?
    ): Int =
        when (outcome) {
            is ImportRouter.Outcome.Document -> mergeDocument(outcome.items, destination, images = outcome.images)

            is ImportRouter.Outcome.Note -> {
                val noteId = createNote(
                    parentId = destination,
                    title = titreBorne(outcome.parsed.title ?: suggestedTitle ?: "Note importée")
                )
                if (noteId == null) {
                    0
                } else {
                    updateBlocks(noteId, outcome.parsed.blocks)
                    repo.flush()
                    1
                }
            }

            ImportRouter.Outcome.Empty -> 0
            ImportRouter.Outcome.TropGros -> IMPORT_REFUSE
        }

    fun exportedMarkdown(item: Item): String =
        if (item.isFolder) Exporter.folderToMarkdown(item, repo.items.value) { blocksOf(it) }
        else Exporter.noteToMarkdown(item, blocksOf(item).orEmpty())

    /** Un élément, et son contenu si c'est un dossier, en `.36note`. À appeler hors du fil d'affichage. */
    fun ecrireDocument(flux: OutputStream, item: Item) {
        access.flushPendingEncrypt()
        val actuel = repo.find(item.id) ?: item
        Exporter.ecrireNote36(getApplication(), flux, Exporter.subtree(actuel, repo.items.value))
    }

    // ------------------------------------------------------------------ import en attente

    /** Import suspendu tant que l'utilisateur n'a pas choisi quelle version conserver. */
    data class PendingImport(
        val items: List<Item>,
        val destination: String?,
        val conflicts: Int,
        val newItems: Int,
        val images: ImagesRecues? = null
    )

    var pendingImport by mutableStateOf<PendingImport?>(null)
        private set

    /** Message à afficher après un import (résultat ou échec). */
    var importMessage by mutableStateOf<String?>(null)

    /** Résultat à dire en passant, sans rien demander. */
    var annonce by mutableStateOf<String?>(null)

    /** Une sauvegarde ratée, ou qui ne se relira pas : à lire. */
    var sauvegardeMessage by mutableStateOf<String?>(null)

    /** Ce qui est en train de se faire (« Import en cours… »), ou `null`. */
    var travailEnCours by mutableStateOf<String?>(null)
        private set

    private val unALaFois = Mutex()

    /** Fait un travail long en le montrant à l'écran, un seul à la fois. */
    suspend fun <T> occupe(quoi: String, travail: suspend () -> T): T = unALaFois.withLock {
        travailEnCours = quoi
        try { travail() } finally { travailEnCours = null }
    }

    /*
     * Imports et sauvegardes appartiennent à 36Note, pas à l'écran qui les a demandés : avec des
     * photos ils durent, et changer d'écran ou plier le téléphone les abandonnerait sans un mot.
     */

    /**
     * Importe un fichier. [nom] peut interroger son fournisseur, il est donc lu à part.
     * [fermerLaNote] : le fichier vient d'une autre application, on montre ce qui est arrivé.
     */
    fun lancerImport(
        uri: Uri, dossier: String? = currentFolderId, fermerLaNote: Boolean = false, nom: () -> String? = { null }
    ) = importer(fermerLaNote) { importUri(uri, withContext(Dispatchers.IO) { nom() }, dossier) }

    /** Importe un texte partagé par une autre application. */
    fun lancerImport(texte: String, titre: String?) = importer(fermerLaNote = true) { importContent(texte, titre) }

    /** Importe les éléments choisis d'une sauvegarde lue par [lireFichier]. */
    fun lancerImport(sauvegarde: ImportRouter.Outcome.Document, choisis: Set<String>) =
        importer(fermerLaNote = false) { importParsed(sauvegarde, choisis) }

    private fun importer(fermerLaNote: Boolean, import: suspend () -> Int) {
        viewModelScope.launch {
            val compte = occupe("Import en cours…", import)
            if (compte > 0 && fermerLaNote) closeNote()
            messageImport(compte)?.let { annonce = it }
        }
    }

    /** Écrit une sauvegarde à l'emplacement choisi ([choisis] à `null` : toute la base). */
    fun enregistrerSauvegarde(uri: Uri, choisis: Set<String>?) {
        viewModelScope.launch {
            val octets = occupe("Enregistrement de la sauvegarde…") {
                withContext(Dispatchers.IO) { Exporter.writeToUri(getApplication(), uri) { ecrireSauvegarde(it, choisis) } }
            }
            // Un échec doit se dire : une sauvegarde qu'on croit faite est pire qu'une sauvegarde ratée.
            sauvegardeMessage = if (octets == null) "Enregistrement impossible à cet emplacement."
            else Exporter.avisDeTaille(octets)
            if (octets != null && sauvegardeMessage == null) annonce = "Sauvegarde enregistrée."
        }
    }

    fun cancelPendingImport() {
        pendingImport?.images?.oublier()
        pendingImport = null
        importMessage = "Import annulé."
    }

    /**
     * Termine l'import mis en attente. Le travail se poursuit même si l'écran change,
     * et la destination est revérifiée : elle a pu être supprimée ou reverrouillée
     * pendant que la question était posée.
     */
    fun confirmPendingImport(strategy: MergeStrategy) {
        val pending = pendingImport ?: return
        pendingImport = null

        viewModelScope.launch {
            val destination = existingFolderOrRoot(pending.destination)
            if (parentIsLocked(destination)) {
                pending.images?.oublier()
                importMessage = "Déverrouillez le dossier de destination, puis relancez l'import."
                return@launch
            }
            val count = finir(pending.images) { mergeDocument(pending.items, destination, strategy, pending.images) }
            messageImport(count)?.let { importMessage = it }
        }
    }

    // ------------------------------------------------------------------ sauvegardes

    /**
     * Sauvegarde complète, ou des seuls éléments [choisis], accompagnés de leurs parents pour que
     * l'arborescence reste cohérente à l'arrivée. À appeler hors du fil d'affichage.
     */
    fun ecrireSauvegarde(flux: OutputStream, choisis: Set<String>? = null) {
        access.flushPendingEncrypt()
        val all = repo.items.value
        val byId = all.associateBy { it.id }
        val kept = mutableSetOf<String>()

        // Seuls les éléments cochés partent : un élément décoché à l'intérieur d'un dossier
        // coché ne doit pas se retrouver dans le fichier partagé.
        choisis?.forEach { id ->
            var cursor: Item? = byId[id]
            // Chaîne des parents, pour ne pas perdre le contexte
            while (cursor != null && kept.add(cursor.id)) {
                cursor = byId[cursor.parentId]
            }
        }
        Exporter.ecrireNote36(getApplication(), flux, if (choisis == null) all else all.filter { it.id in kept })
    }

    /** Fusionne les éléments choisis d'une sauvegarde lue par [lireFichier], photos comprises. */
    suspend fun importParsed(
        sauvegarde: ImportRouter.Outcome.Document,
        selectedIds: Set<String>,
        targetFolderId: String? = null
    ): Int = finir(sauvegarde.images) { importerChoix(sauvegarde, selectedIds, targetFolderId) }

    private suspend fun importerChoix(
        sauvegarde: ImportRouter.Outcome.Document,
        selectedIds: Set<String>,
        targetFolderId: String?
    ): Int {
        val items = sauvegarde.items
        val destination = existingFolderOrRoot(targetFolderId)
        if (parentIsLocked(destination)) return 0

        val byId = items.associateBy { it.id }
        val kept = mutableSetOf<String>()
        // Comme à l'export : on respecte exactement les cases cochées, en ajoutant
        // seulement les dossiers parents nécessaires à la cohérence de l'arborescence.
        selectedIds.forEach { id ->
            var cursor: Item? = byId[id]
            while (cursor != null && kept.add(cursor.id)) {
                cursor = byId[cursor.parentId]
            }
        }

        val selection = items.filter { it.id in kept }
        if (selection.isEmpty()) return 0

        // Les éléments racine de la sélection atterrissent dans le dossier de destination
        val prepared = selection.map { item ->
            if (item.parentId == null || item.parentId !in kept) item.copy(parentId = destination) else item
        }
        return applyImport(sauvegarde.copy(items = prepared), null, destination)
    }

    /**
     * Fusionne une sauvegarde dans la base : les doublons de même chemin sont réunis et ce qui
     * entre dans un dossier protégé est chiffré. Si des éléments existent déjà, la décision
     * revient à l'utilisateur : la demande est mise en attente et [confirmPendingImport]
     * la termine. Retourne le nombre d'éléments ajoutés ou mis à jour.
     */
    private suspend fun mergeDocument(
        items: List<Item>,
        destination: String?,
        strategy: MergeStrategy? = null,
        images: ImagesRecues? = null
    ): Int {
        flushPendingEncrypt()
        // Comparaison, chiffrement : tout cela peut être long sur une grosse sauvegarde
        val existing = repo.items.value
        val owner = inheritedOwner(destination)
        val key = owner?.let { access.keyOf(it) }
        val ownerWithKey = owner?.takeIf { key != null }

        val result = withContext(computeDispatcher) {
            DocumentMerge.merge(
                imported = items,
                existing = existing,
                destination = destination,
                // Le dossier d'accueil adopte les éléments importés : la fusion doit le savoir
                destinationOwner = ownerWithKey,
                strategy = strategy ?: MergeStrategy.NEWEST
            )
        }

        if (strategy == null && result.conflicts > 0) {
            if (pendingImport != null) {
                importMessage = "Un import attend déjà votre choix."
                return IMPORT_REFUSE
            }
            pendingImport = PendingImport(
                items = items,
                destination = destination,
                conflicts = result.conflicts,
                newItems = result.inserted.size,
                images = images
            )
            return PENDING_IMPORT
        }

        // Règle des coffres (D-028), sur l'état final et sous le verrou d'écriture : ce qui entre
        // en clair dans un coffre ouvert y est chiffré ; un coffre fermé refuse tout l'import.
        val inserted = result.inserted
        val replaced = result.replaced

        // Les photos sont posées AVANT les éléments : une note qui apparaît à l'écran avec une image
        // encore absente afficherait « image introuvable » le temps que l'écriture se termine.
        // Celles des notes déjà là aussi : réimporter est le seul moyen de rendre une photo perdue.
        val photos = withContext(computeDispatcher) {
            val citees = (existing.map { replaced[it.id] ?: it } + inserted)
                .flatMapTo(HashSet()) { it.imageIds + idsDesImages(it.blocks) }
            images?.poser(getApplication(), citees)
        }
        val posees = photos?.nouvelles.orEmpty()
        if (photos?.toutes == false) {
            importMessage = "Des photos n'ont pas pu être enregistrées : la place manque peut-être sur le " +
                "téléphone. Libérez-en, puis refaites l'import : elles seront remises."
        }
        if (result.changeCount == 0) return if (posees.isEmpty()) DEJA_A_JOUR else PHOTOS_REMISES

        var verdict: Coffres.Verdict? = null
        val applique = repo.updateSi { list ->
            // Une note a changé pendant le calcul (saisie, pont web, synchronisation) : on recommence
            // sur l'état du moment, sinon la fusion écraserait ce changement.
            if (list !== existing) return@updateSi null
            val final = list.map { current -> replaced[current.id] ?: current } + inserted
            val ecrits = replaced.keys + inserted.map { it.id }
            when (val v = Coffres.verifier(final, ecrits, list.associateBy { it.id }, emptySet(), access::keyOf, access::encodeBlocks)) {
                is Coffres.Conforme -> v.elements.also { verdict = v }
                is Coffres.Refus -> null.also { verdict = v }
            }
        }
        if (!applique) ImageStore.effacer(getApplication(), posees)
        if (!applique && verdict == null) return mergeDocument(items, destination, strategy, images)
        val refus = verdict as? Coffres.Refus
        if (refus != null) {
            importMessage = if (refus.ferme) {
                val noms = refus.porteurs.mapNotNull { repo.find(it)?.title }
                "Ouvrez d'abord le dossier protégé" +
                    (if (noms.isEmpty()) "" else " « ${noms.joinToString("», «")} »") +
                    ", puis relancez l'import : rien n'a été importé."
            } else {
                "Sauvegarde refusée (${refus.raison.lowercase()}) : rien n'a été importé."
            }
            return IMPORT_REFUSE
        }
        val chiffres = (verdict as? Coffres.Conforme)?.chiffres.orEmpty()

        // Le contenu de ces éléments vient de changer : le cache en clair est périmé,
        // sinon l'éditeur afficherait l'ancienne version et l'écrirait par-dessus la fusion.
        access.forgetContent(replaced.keys + chiffres)
        if (openNoteId in replaced.keys || openNoteId in chiffres) openNoteId = null
        repo.flush()
        rescheduleExpiryReminders()
        return result.changeCount
    }

    /** Document HTML fidèle, pour OneNote (ou tout autre éditeur qui colle du HTML). */
    fun exportedHtml(item: Item): String =
        if (item.isFolder) HtmlSupport.folderToHtml(item, repo.items.value) { blocksOf(it) }
        else HtmlSupport.noteToHtml(item.title, blocksOf(item).orEmpty())

    /**
     * Contenu direct du dossier [parentId]. L'accueil montre aussi ce dont le dossier a disparu :
     * une note rangée dans un dossier supprimé ailleurs ne serait sinon visible nulle part.
     */
    fun contenu(parentId: String?, items: List<Item>): List<Item> {
        if (parentId != null) return items.filter { it.parentId == parentId }
        val dossiers = items.filter { it.isFolder }.mapTo(HashSet()) { it.id }
        return items.filter { it.parentId == null || it.parentId !in dossiers }
    }

    /** Nombre de notes et de sous-dossiers contenus dans chaque dossier. */
    fun folderCounts(items: List<Item>): Map<String, FolderCount> = FolderStats.countAll(items)

    /** Texte mis en forme, prêt à être envoyé dans Google Keep. */
    fun exportedKeepText(item: Item): String =
        if (item.isFolder) Exporter.folderToKeepText(item, repo.items.value) { blocksOf(it) }
        else Exporter.noteToKeepText(item, blocksOf(item).orEmpty())

    private companion object {
        /**
         * Délai de regroupement des frappes avant de rechiffrer une note protégée.
         * Assez court pour qu'un arrêt brutal ne fasse presque rien perdre, assez long
         * pour qu'une saisie continue ne relance pas le chiffrement à chaque caractère.
         */
        const val ENCRYPT_DEBOUNCE_MS = 300L
    }
}
