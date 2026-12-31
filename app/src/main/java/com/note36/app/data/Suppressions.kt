package com.note36.app.data

import android.util.Log
import java.io.File
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.json.Json

/**
 * Un avis de suppression : l'élément [id] a été supprimé de ce téléphone à la date [supprimeLe]
 * (epoch ms), pour la raison [origine].
 */
@Serializable
data class AvisSuppression(
    val id: String,
    val supprimeLe: Long,
    val origine: String = Suppressions.ORIGINE_TELEPHONE
)

/**
 * Avis de suppression : la mémoire de ce que le téléphone a supprimé.
 *
 * ## Pourquoi
 * La synchronisation avec 36Note pour Windows compare deux listes d'éléments. Sans avis, une note
 * supprimée ici et encore présente sur le PC ressemblerait à une note **créée** sur le PC : la
 * synchronisation suivante la recopierait, et la suppression ne servirait à rien. L'avis dit au
 * contraire « supprimée ici, le … » et permet de propager la suppression.
 *
 * ## Ce qui est gardé
 * Rien du contenu : l'identifiant (un UUID tiré au hasard), la date et l'origine. Le fichier
 * `suppressions.json` vit dans le stockage privé, **à côté** de `36note.json` et jamais dedans :
 * une version antérieure de 36Note relit donc `36note.json` sans rien voir de nouveau, et un
 * `.36note` exporté ne transporte aucun avis.
 *
 * Un avis tombe de lui-même après [CONSERVATION_MS] (180 jours, purge au démarrage), et dès qu'un
 * élément de même identifiant réapparaît (import d'une sauvegarde, synchronisation) : un élément
 * présent n'est pas supprimé.
 *
 * Les écritures sont **immédiates** (le fichier est petit) et atomiques : fichier temporaire puis
 * renommage, copie de secours `.bak`, comme `NotesRepository` ; si le renommage échoue, la copie
 * de secours reçoit d'abord le nouvel état avant que le principal ne soit remplacé. L'avis est écrit avant que la
 * suppression elle-même n'atteigne `36note.json` : un arrêt brutal entre les deux laisse au pire un
 * avis pour un élément encore présent, qui sera retiré au prochain démarrage — jamais une
 * suppression oubliée.
 */
class Suppressions(
    private val fichier: File,
    /** Renommage d'un fichier ; remplaçable par les tests pour simuler son échec. */
    private val renommer: (File, File) -> Boolean = { source, cible -> source.renameTo(cible) },
    private val horloge: () -> Long = System::currentTimeMillis
) {
    private val secours = File(fichier.parentFile, fichier.name + ".bak")
    private val verrou = Any()
    private var avis: Map<String, AvisSuppression> = lire()

    /** Tous les avis, du plus ancien au plus récent. */
    fun tous(): List<AvisSuppression> = synchronized(verrou) { avis.values.sortedBy { it.supprimeLe } }

    /** L'avis de [id], s'il existe. */
    fun avisDe(id: String): AvisSuppression? = synchronized(verrou) { avis[id] }

    /** Aucun avis ? (permet d'éviter tout calcul dans le chemin ordinaire des modifications). */
    fun estVide(): Boolean = synchronized(verrou) { avis.isEmpty() }

    /**
     * Note la suppression des éléments [ids] (origine [origine]), maintenant. Un avis déjà présent
     * est remplacé : la date retenue est celle de la dernière suppression.
     */
    fun noter(ids: Collection<String>, origine: String) {
        if (ids.isEmpty()) return
        synchronized(verrou) {
            val maintenant = horloge()
            avis = avis + ids.associateWith { AvisSuppression(it, maintenant, origine) }
            ecrire()
        }
    }

    /**
     * Retire les avis des éléments [presents] qui en ont un : ils existent de nouveau. Appelé à
     * chaque modification de la base : sans avis concerné, rien n'est alloué ni écrit.
     */
    fun retirer(presents: Iterable<String>) {
        synchronized(verrou) {
            if (avis.isEmpty()) return
            val revenus = presents.filterTo(HashSet()) { it in avis }
            if (revenus.isEmpty()) return
            avis = avis - revenus
            ecrire()
        }
    }

    /** Oublie les avis de plus de [CONSERVATION_MS]. Retourne le nombre d'avis oubliés. */
    fun purger(): Int = synchronized(verrou) {
        val limite = horloge() - CONSERVATION_MS
        val gardes = avis.filterValues { it.supprimeLe >= limite }
        val oublies = avis.size - gardes.size
        if (oublies > 0) {
            avis = gardes
            ecrire()
        }
        oublies
    }

    // ---------------------------------------------------------------- fichier

    private fun lire(): Map<String, AvisSuppression> {
        for (source in listOf(fichier, secours)) {
            if (!source.exists()) continue
            try {
                return json.decodeFromString(serialiseur, source.readText())
                    .associateBy { it.id }
            } catch (t: Throwable) {
                Log.e(TAG, "Lecture impossible depuis ${source.name}", t)
            }
        }
        return emptyMap()
    }

    private fun ecrire() {
        try {
            val dossier = fichier.parentFile ?: return
            dossier.mkdirs()
            val contenu = json.encodeToString(serialiseur, avis.values.sortedBy { it.supprimeLe })
            val temporaire = File.createTempFile("suppressions", ".tmp", dossier)
            temporaire.ecrireSurLeSupport(contenu)
            if (fichier.exists()) fichier.copyTo(secours, overwrite = true)
            if (renommer(temporaire, fichier)) return
            /*
             * Repli, quand le renommage échoue : le fichier principal n'est jamais réécrit sur
             * place tant qu'une copie **complète du nouvel état** n'existe pas ailleurs. La copie
             * de secours la reçoit d'abord ; si l'écriture du principal est ensuite interrompue,
             * `lire` le trouve illisible (ou absent) et relit cette copie. À tout instant l'un des
             * deux fichiers est entier : l'ancien principal pendant l'écriture de la copie, la
             * copie pendant le remplacement du principal.
             */
            secours.writeText(contenu)
            fichier.delete()
            if (!renommer(temporaire, fichier)) fichier.writeText(contenu)
            temporaire.delete()
        } catch (t: Throwable) {
            Log.e(TAG, "Écriture impossible", t)
        }
    }

    companion object {
        private const val TAG = "Suppressions"

        /** Nom du fichier, dans le stockage privé de l'application. */
        const val NOM_FICHIER = "suppressions.json"

        /** Durée de conservation d'un avis : 180 jours. */
        const val CONSERVATION_MS = 180L * 24 * 60 * 60 * 1000

        /** Supprimé sur le téléphone par l'utilisateur (explorateur, éditeur, « Tout supprimer »). */
        const val ORIGINE_TELEPHONE = "telephone"

        /** Supprimé depuis le navigateur du PC, par le pont. */
        const val ORIGINE_PONT = "pont"

        /** Note temporaire arrivée à expiration. */
        const val ORIGINE_EXPIRATION = "expiration"

        /** Suppression reçue d'une synchronisation : elle ne doit pas être renvoyée. */
        const val ORIGINE_SYNCHRO = "synchro"

        private val serialiseur = ListSerializer(AvisSuppression.serializer())
        private val json = Json { ignoreUnknownKeys = true; encodeDefaults = true; prettyPrint = false }
    }
}
