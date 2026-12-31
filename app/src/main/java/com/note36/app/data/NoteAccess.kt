package com.note36.app.data

import javax.crypto.SecretKey
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.serialization.builtins.ListSerializer

/**
 * Les clés ouvertes et le contenu déchiffré, à l'échelle de l'application.
 *
 * ## Pourquoi ce n'est plus le ViewModel qui les détient
 * Jusqu'au pont web, une seule chose lisait les notes : l'écran. Un `NotesViewModel` lié à
 * l'activité suffisait donc à porter les clés. Le pont, lui, tourne dans un service et sert des
 * requêtes depuis ses propres fils, y compris quand l'activité n'existe plus — deux magasins de
 * clés auraient signifié deux caches en clair désaccordés, et une note enregistrée d'un côté
 * écrasée par l'autre.
 *
 * Tout passe donc ici : le téléphone et le navigateur lisent le même contenu déchiffré, écrivent
 * par le même chemin, et un reverrouillage retire la note des deux à la fois.
 *
 * ## Ce qui n'est jamais écrit sur le disque
 * Les clés et le cache en clair vivent uniquement en mémoire. Le fichier de notes ne contient que
 * la forme chiffrée. Fermer l'application, couper le pont ou éteindre le téléphone les efface.
 *
 * ## Sûreté entre fils
 * Toutes les méthodes publiques sont synchronisées sur un même verrou. Le serveur web sert
 * jusqu'à huit connexions de front pendant que l'interface écrit : sans cela, deux `HashMap`
 * modifiées en même temps peuvent boucler indéfiniment à la lecture.
 */
class NoteAccess(private val repo: NotesRepository) {

    private val json = repo.json
    private val blockListSerializer = ListSerializer(Block.serializer())

    private val verrou = Any()

    /** Clé de chiffrement par élément porteur du mot de passe. */
    private val keys = mutableMapOf<String, SecretKey>()

    /** Contenu déchiffré, par note. Évite de refaire le travail à chaque affichage. */
    private val decrypted = mutableMapOf<String, List<Block>>()

    /**
     * Changé seulement sous [verrou], avec [keys] : l'écran, le pont et la synchronisation ouvrent
     * et ferment depuis des fils différents. Sinon, un élément refermé pourrait redevenir « ouvert ».
     */
    private val _unlockedIds = MutableStateFlow<Set<String>>(emptySet())

    /** Ids actuellement déverrouillés, observable par le pont comme par l'interface. */
    val unlockedIdsFlow: StateFlow<Set<String>> = _unlockedIds.asStateFlow()

    val unlockedIds: Set<String> get() = _unlockedIds.value

    // ---------------------------------------------------------------- lecture

    /** L'élément est-il protégé et encore fermé ? */
    fun isLocked(item: Item): Boolean {
        val owner = item.lockOwnerId ?: return false
        return owner !in _unlockedIds.value
    }

    fun keyFor(item: Item): SecretKey? = synchronized(verrou) {
        item.lockOwnerId?.let { keys[it] }
    }

    fun keyOf(id: String): SecretKey? = synchronized(verrou) { keys[id] }

    fun rawKeyOf(id: String): ByteArray? = synchronized(verrou) { keys[id]?.encoded }

    fun hasKey(id: String): Boolean = synchronized(verrou) { keys[id] != null }

    /** Contenu de la note, ou `null` si elle est protégée et verrouillée. */
    fun blocksOf(item: Item): List<Block>? = synchronized(verrou) {
        if (item.encrypted == null) return item.blocks
        decrypted[item.id]?.let { return it }
        val key = item.lockOwnerId?.let { keys[it] } ?: return null
        return runCatching {
            json.decodeFromString(blockListSerializer, Crypto.decryptToString(key, item.encrypted))
        }.getOrNull()?.also { decrypted[item.id] = it }
    }

    fun encodeBlocks(key: SecretKey, blocks: List<Block>): String =
        Crypto.encrypt(key, json.encodeToString(blockListSerializer, blocks))

    // ---------------------------------------------------------------- verrous

    /**
     * Nombre de « tout refermer » demandés. Vérifier un mot de passe prend du temps : un calcul
     * commencé avant une fermeture ne doit rien ouvrir après elle.
     */
    @Volatile
    var fermetures = 0
        private set

    /** Enregistre une clé ouverte pour la session en cours. */
    fun open(id: String, key: SecretKey) {
        synchronized(verrou) {
            keys[id] = key
            _unlockedIds.value += id
        }
    }

    /** Mémorise un contenu en clair déjà connu (au moment où l'on pose un mot de passe). */
    fun cache(noteId: String, blocks: List<Block>) {
        synchronized(verrou) { decrypted[noteId] = blocks }
    }

    /**
     * Referme un élément protégé.
     *
     * Le chiffrement en attente est écrit d'abord : la clé disparaît juste après, et ce qui
     * n'aurait pas été chiffré serait perdu.
     */
    fun close(id: String) {
        flushPendingEncrypt()
        val owned = repo.items.value.filter { it.lockOwnerId == id }.map { it.id }
        synchronized(verrou) {
            keys.remove(id)
            owned.forEach { decrypted.remove(it) }
            _unlockedIds.value -= id
        }
        CopieTableau.oublierLesProtegees()
    }

    /** Referme tout. Retourne false s'il n'y avait rien d'ouvert. */
    fun closeAll(): Boolean {
        synchronized(verrou) { fermetures++ }
        if (_unlockedIds.value.isEmpty()) return false
        flushPendingEncrypt()
        synchronized(verrou) {
            keys.clear()
            decrypted.clear()
            _unlockedIds.value = emptySet()
        }
        CopieTableau.oublierLesProtegees()
        return true
    }

    /** Oublie tout ce qui concerne des éléments supprimés. */
    fun forget(ids: Collection<String>) {
        synchronized(verrou) {
            ids.forEach {
                keys.remove(it)
                decrypted.remove(it)
            }
            _unlockedIds.value -= ids.toSet()
        }
    }

    /**
     * Oublie le contenu déchiffré de ces notes, sans toucher aux clés.
     *
     * Employé quand une note est remplacée par une version importée : le cache retiendrait
     * sinon l'ancien contenu et l'afficherait à la place du nouveau.
     */
    fun forgetContent(ids: Collection<String>) {
        synchronized(verrou) { ids.forEach { decrypted.remove(it) } }
    }

    /** Retire la clé sans toucher au cache : utilisé quand la protection est levée. */
    fun dropKey(id: String, alsoForgetContent: Collection<String>) {
        synchronized(verrou) {
            keys.remove(id)
            alsoForgetContent.forEach { decrypted.remove(it) }
            _unlockedIds.value -= id
        }
    }

    // ---------------------------------------------------------------- écriture

    /** Chiffrement en attente : note visée et contenu en clair le plus récent. */
    private var pendingEncrypt: Pair<String, List<Block>>? = null

    /**
     * Enregistre le nouveau contenu d'une note.
     *
     * Retourne `true` si un chiffrement reste à écrire — l'appelant décide alors s'il attend
     * (l'éditeur du téléphone regroupe les frappes) ou s'il force l'écriture tout de suite
     * (le pont web, dont chaque requête est déjà un enregistrement délibéré).
     *
     * Une note protégée mais verrouillée n'est **pas** touchée : sans la clé, écrire dans le
     * cache en clair ferait ensuite écran au contenu réellement enregistré.
     */
    fun stageBlocks(noteId: String, blocks: List<Block>): Boolean {
        val item = repo.find(noteId) ?: return false
        val owner = item.lockOwnerId

        // Fermée, abîmée, ou écrite par une version plus récente : ce qu'on ne sait pas lire ne
        // se remplace pas. L'écran montrerait une note vide, et une lettre effacerait tout.
        if (item.encrypted != null && blocksOf(item) == null) return false

        // La liste des images est recalculée à chaque écriture : c'est le seul endroit par où
        // passe tout changement de contenu, donc le seul où elle ne peut pas se désynchroniser.
        val images = idsDesImages(blocks)

        if (owner == null) {
            // Relue sous le verrou du dépôt : son dossier a pu être protégé à l'instant.
            repo.updateItem(noteId) { poser(it, blocks).copy(imageIds = images) }
            if (repo.find(noteId)?.lockOwnerId?.let(::hasKey) == true) cache(noteId, blocks)
            return false
        }

        synchronized(verrou) {
            if (keys[owner] == null) return false
            decrypted[noteId] = blocks
        }

        // Un chiffrement en attente sur une AUTRE note doit partir avant : le champ n'en retient
        // qu'un seul, et le remplacer perdrait le précédent.
        val autre = synchronized(verrou) { pendingEncrypt?.first?.let { it != noteId } == true }
        if (autre) flushPendingEncrypt()
        repo.updateItem(noteId) { it.copy(imageIds = images) }
        synchronized(verrou) { pendingEncrypt = noteId to blocks }
        return true
    }

    /**
     * Jette le chiffrement en attente **sans l'écrire**.
     *
     * Réservé à la suppression de tout le contenu : écrire ce qui restait recréerait la note
     * que l'on vient d'effacer.
     */
    fun discardPending() {
        synchronized(verrou) { pendingEncrypt = null }
    }

    /** Écrit sans attendre le chiffrement mis en attente. Sans effet s'il n'y en a pas. */
    fun flushPendingEncrypt() {
        if (synchronized(verrou) { pendingEncrypt } == null) return
        repo.updateSi { list ->
            // Pris sous le verrou du dépôt : pris avant, un coffre qui se ferme à cet instant n'y
            // verrait plus rien à écrire et jetterait la clé dont ce contenu a encore besoin.
            val (noteId, blocks) = synchronized(verrou) { pendingEncrypt.also { pendingEncrypt = null } }
                ?: return@updateSi null
            if (list.none { it.id == noteId }) return@updateSi null
            list.map {
                if (it.id == noteId) poser(it, blocks).copy(updatedAt = System.currentTimeMillis()) else it
            }
        }
    }

    /**
     * Le contenu [blocks] dans la note [courante], en clair ou chiffré selon sa protection **du
     * moment**. À appeler dans une transformation du dépôt : décider avant, c'est laisser le temps
     * à un autre écran de poser ou de retirer la protection, et enregistrer en clair dans un
     * dossier protégé, ou avec une clé qui n'ouvre plus rien. Inchangée si elle est fermée.
     */
    private fun poser(courante: Item, blocks: List<Block>): Item {
        val porteur = courante.lockOwnerId ?: return courante.copy(blocks = blocks, encrypted = null)
        val cle = keyOf(porteur) ?: return courante
        return courante.copy(blocks = emptyList(), encrypted = encodeBlocks(cle, blocks))
    }
}
